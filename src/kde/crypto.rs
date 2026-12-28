//! KDE Connect 内置实现所需的证书生成、加载与 TLS 证书校验。

use rcgen::{CertificateParams, DistinguishedName, DnType, IsCa, KeyPair};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{verify_tls12_signature, verify_tls13_signature, WebPkiSupportedAlgorithms};
use rustls::pki_types::{
    CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName, UnixTime,
};
use rustls::server::danger::{ClientCertVerified, ClientCertVerifier};
use rustls::{DigitallySignedStruct, Error, SignatureScheme};
use std::fs;
use std::path::Path;
use std::sync::Arc;
use x509_cert::der::Decode;
use x509_cert::Certificate as X509Certificate;

pub type TlsClientStream =
    rustls::StreamOwned<rustls::ClientConnection, std::net::TcpStream>;
pub type TlsServerStream =
    rustls::StreamOwned<rustls::ServerConnection, std::net::TcpStream>;

#[derive(Debug, Clone)]
pub struct Identity {
    pub device_id: String,
    pub device_name: String,
    pub cert_der: Vec<u8>,
    pub key_der: Vec<u8>,
}

#[allow(deprecated)]
fn ring_provider() -> rustls::crypto::CryptoProvider {
    rustls::crypto::ring::default_provider()
}

fn provider() -> Arc<rustls::crypto::CryptoProvider> {
    Arc::new(ring_provider())
}

/// 从 DER 证书中提取 Subject CN（KDE Connect 把 deviceId 放进 CN）。
pub fn certificate_common_name(cert_der: &[u8]) -> Option<String> {
    let cert = X509Certificate::from_der(cert_der).ok()?;
    cert.tbs_certificate
        .subject
        .0
        .iter()
        .find_map(|name| name.to_string().strip_prefix("CN=").map(ToString::to_string))
}

fn random_device_id() -> Result<String, String> {
    let mut bytes = [0u8; 16];
    let provider = ring_provider();
    provider
        .secure_random
        .fill(&mut bytes)
        .map_err(|e| format!("生成随机 deviceId 失败：{e:?}"))?;
    let mut id = String::with_capacity(32);
    for b in bytes {
        id.push_str(&format!("{b:02x}"));
    }
    Ok(id)
}

fn generate_identity(device_name: &str) -> Result<Identity, String> {
    let device_id = random_device_id()?;
    let mut params = CertificateParams::default();
    params.is_ca = IsCa::ExplicitNoCa;
    let mut dn = DistinguishedName::new();
    dn.push(DnType::CommonName, device_id.clone());
    dn.push(DnType::OrganizationName, "KDE");
    dn.push(DnType::OrganizationalUnitName, "KDE Connect");
    params.distinguished_name = dn;
    let key_pair = KeyPair::generate().map_err(|e| format!("生成 TLS 密钥失败：{e}"))?;
    let cert = params
        .self_signed(&key_pair)
        .map_err(|e| format!("生成自签证书失败：{e}"))?;
    Ok(Identity {
        device_id,
        device_name: device_name.to_string(),
        cert_der: cert.der().as_ref().to_vec(),
        key_der: key_pair.serialize_der(),
    })
}

pub fn load_or_generate_identity(data_dir: &Path, device_name: &str) -> Result<Identity, String> {
    fs::create_dir_all(data_dir).map_err(|e| format!("创建数据目录失败：{e}"))?;
    let id_path = data_dir.join("device_id.txt");
    let cert_path = data_dir.join("cert.der");
    let key_path = data_dir.join("key.der");
    if id_path.exists() && cert_path.exists() && key_path.exists() {
        let device_id = fs::read_to_string(&id_path)
            .map_err(|e| format!("读取 device_id 失败：{e}"))?
            .trim()
            .to_string();
        let cert_der = fs::read(&cert_path).map_err(|e| format!("读取证书失败：{e}"))?;
        let key_der = fs::read(&key_path).map_err(|e| format!("读取私钥失败：{e}"))?;
        let cert_cn = certificate_common_name(&cert_der);
        if !device_id.is_empty() && cert_cn.as_deref() == Some(device_id.as_str()) && !key_der.is_empty() {
            return Ok(Identity {
                device_id,
                device_name: device_name.to_string(),
                cert_der,
                key_der,
            });
        }
    }
    let identity = generate_identity(device_name)?;
    fs::write(&id_path, &identity.device_id).map_err(|e| format!("写入 device_id 失败：{e}"))?;
    fs::write(&cert_path, &identity.cert_der).map_err(|e| format!("写入证书失败：{e}"))?;
    fs::write(&key_path, &identity.key_der).map_err(|e| format!("写入私钥失败：{e}"))?;
    Ok(identity)
}

/// 仅校验“证书是否与已配对时保存的证书一致”：
/// - 已配对设备：必须字节级匹配保存的证书；
/// - 未配对设备：接受自签证书，由上层在配对完成后保存证书，并在 TLS 建立后校验 CN 与 identity 的 deviceId 一致。
#[derive(Debug)]
struct PinnedCertVerifier {
    pinned: Option<Vec<u8>>,
    algs: WebPkiSupportedAlgorithms,
}

impl PinnedCertVerifier {
    fn new(pinned: Option<Vec<u8>>) -> Self {
        Self {
            pinned,
            algs: provider().signature_verification_algorithms,
        }
    }

    fn check_pin(&self, end_entity: &CertificateDer<'_>) -> Result<(), Error> {
        if let Some(pinned) = &self.pinned {
            if pinned.as_slice() != end_entity.as_ref() {
                return Err(Error::General(
                    "对端证书与已配对保存的证书不一致，已拒绝连接".to_string(),
                ));
            }
        }
        Ok(())
    }
}

impl ServerCertVerifier for PinnedCertVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, Error> {
        self.check_pin(end_entity)?;
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        verify_tls12_signature(message, cert, dss, &self.algs)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        verify_tls13_signature(message, cert, dss, &self.algs)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.algs.supported_schemes()
    }
}

impl ClientCertVerifier for PinnedCertVerifier {
    fn offer_client_auth(&self) -> bool {
        true
    }

    fn client_auth_mandatory(&self) -> bool {
        true
    }

    fn root_hint_subjects(&self) -> &[rustls::DistinguishedName] {
        &[]
    }

    fn verify_client_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _now: UnixTime,
    ) -> Result<ClientCertVerified, Error> {
        self.check_pin(end_entity)?;
        Ok(ClientCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        verify_tls12_signature(message, cert, dss, &self.algs)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        verify_tls13_signature(message, cert, dss, &self.algs)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.algs.supported_schemes()
    }
}

fn private_key(key_der: Vec<u8>) -> PrivateKeyDer<'static> {
    PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key_der))
}

pub fn make_client_config(
    cert_der: &[u8],
    key_der: &[u8],
    pinned_peer_cert: Option<Vec<u8>>,
) -> rustls::ClientConfig {
    let verifier = Arc::new(PinnedCertVerifier::new(pinned_peer_cert));
    rustls::ClientConfig::builder_with_provider(provider())
        .with_safe_default_protocol_versions()
        .expect("ring provider supports default protocol versions")
        .dangerous()
        .with_custom_certificate_verifier(verifier)
        .with_client_auth_cert(
            vec![CertificateDer::from(cert_der.to_vec())],
            private_key(key_der.to_vec()),
        )
        .expect("valid client certificate and key")
}

pub fn make_server_config(
    cert_der: &[u8],
    key_der: &[u8],
    pinned_peer_cert: Option<Vec<u8>>,
) -> rustls::ServerConfig {
    let verifier = Arc::new(PinnedCertVerifier::new(pinned_peer_cert));
    rustls::ServerConfig::builder_with_provider(provider())
        .with_safe_default_protocol_versions()
        .expect("ring provider supports default protocol versions")
        .with_client_cert_verifier(verifier)
        .with_single_cert(
            vec![CertificateDer::from(cert_der.to_vec())],
            private_key(key_der.to_vec()),
        )
        .expect("valid server certificate and key")
}