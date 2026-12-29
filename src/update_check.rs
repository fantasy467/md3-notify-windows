//! 轻量更新检查：通过 Windows 自带 WinHTTP 请求 GitHub Releases latest API，
//! 与当前版本做语义化版本比较，不下载、不自动安装。

use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LatestRelease {
    /// 规范化后的版本号（去掉前缀 v，例如 `2.12.0`）
    pub version: String,
    /// GitHub Release 页面地址
    pub html_url: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CheckOutcome {
    UpToDate { current: String, latest: String },
    UpdateAvailable(LatestRelease),
}

/// 检查 GitHub 上最新的正式 Release，并与当前版本比较。
pub fn check_for_update(current_version: &str) -> Result<CheckOutcome, String> {
    let body = fetch_latest_release_json()?;
    parse_release_payload(&body, current_version)
}

/// 解析 GitHub Releases latest API 返回的 JSON（拆出便于单元测试）。
pub fn parse_release_payload(body: &str, current_version: &str) -> Result<CheckOutcome, String> {
    let value: Value =
        serde_json::from_str(body).map_err(|err| format!("无法解析更新信息：{err}"))?;
    parse_release_value(&value, current_version)
}

fn parse_release_value(value: &Value, current_version: &str) -> Result<CheckOutcome, String> {
    if value.get("draft").and_then(Value::as_bool).unwrap_or(false) {
        return Err("GitHub 返回的是草稿版本，已忽略".to_string());
    }
    if value.get("prerelease").and_then(Value::as_bool).unwrap_or(false) {
        return Err("GitHub 返回的是预发布版本，已忽略".to_string());
    }
    let tag = value
        .get("tag_name")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    if tag.is_empty() {
        return Err("GitHub 返回的版本信息缺少 tag_name".to_string());
    }
    let html_url = value
        .get("html_url")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    if !html_url.starts_with("https://") {
        return Err("GitHub 返回的 Release 地址无效".to_string());
    }

    let latest_version = normalize_version(tag)
        .ok_or_else(|| format!("无法解析最新版本号：{tag}"))?;
    let current = normalize_version(current_version)
        .ok_or_else(|| format!("无法解析当前版本号：{current_version}"))?;

    if is_newer_version(&latest_version, &current) {
        Ok(CheckOutcome::UpdateAvailable(LatestRelease {
            version: latest_version,
            html_url: html_url.to_string(),
        }))
    } else {
        Ok(CheckOutcome::UpToDate {
            current,
            latest: latest_version,
        })
    }
}

fn normalize_version(raw: &str) -> Option<String> {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    if parse_version_parts(trimmed).is_none() {
        return None;
    }
    Some(trimmed.to_string())
}

fn parse_version_parts(version: &str) -> Option<Vec<u64>> {
    let core = version
        .trim()
        .trim_start_matches(['v', 'V'])
        .split(['-', '+'])
        .next()
        .unwrap_or("");
    if core.is_empty() {
        return None;
    }
    let mut parts = Vec::new();
    for part in core.split('.') {
        if part.is_empty() {
            return None;
        }
        parts.push(part.parse::<u64>().ok()?);
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts)
    }
}

/// 判断 candidate 是否比 current 更新（数字段逐段比较，缺失段按 0 处理）。
pub fn is_newer_version(candidate: &str, current: &str) -> bool {
    let (Some(a), Some(b)) = (parse_version_parts(candidate), parse_version_parts(current)) else {
        return false;
    };
    let len = a.len().max(b.len());
    for idx in 0..len {
        let x = a.get(idx).copied().unwrap_or(0);
        let y = b.get(idx).copied().unwrap_or(0);
        if x != y {
            return x > y;
        }
    }
    false
}

fn format_http_error(status: u16, body: &str) -> String {
    let api_message = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|value| {
            value
                .get("message")
                .and_then(Value::as_str)
                .map(str::to_string)
        })
        .unwrap_or_default();
    match status {
        403 | 429 => {
            if api_message.to_ascii_lowercase().contains("rate limit") {
                "GitHub 接口请求过于频繁，请稍后重试".to_string()
            } else {
                format!("GitHub 拒绝请求（HTTP {status}）")
            }
        }
        404 => "未找到可用的正式版本".to_string(),
        _ => format!("GitHub 返回 HTTP {status}"),
    }
}

#[cfg(windows)]
fn fetch_latest_release_json() -> Result<String, String> {
    use std::ffi::c_void;
    use windows::core::{w, HSTRING, PCWSTR};
    use windows::Win32::Foundation::GetLastError;
    use windows::Win32::Networking::WinHttp::*;

    fn last_error(context: &str) -> String {
        let code = unsafe { GetLastError().0 };
        match code {
            12002 => format!("{context}：连接超时，请检查网络或代理"),
            12007 => format!("{context}：无法解析 api.github.com，请检查网络或 DNS"),
            12029 => format!("{context}：无法连接 GitHub，请检查网络或代理"),
            12030 | 12031 => format!("{context}：与 GitHub 的连接已中断"),
            12175 => format!("{context}：HTTPS 安全连接失败"),
            0 => context.to_string(),
            other => format!("{context}（WinHTTP 错误 {other}）"),
        }
    }

    unsafe {
        let agent = HSTRING::from(format!("MD3Notify/{}", env!("CARGO_PKG_VERSION")));
        let mut session = WinHttpOpen(
            &agent,
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        );
        if session.is_null() {
            session = WinHttpOpen(
                &agent,
                WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
                PCWSTR::null(),
                PCWSTR::null(),
                0,
            );
        }
        if session.is_null() {
            return Err(last_error("初始化网络会话失败"));
        }
        let result = (|| -> Result<String, String> {
            let _ = WinHttpSetTimeouts(session, 5000, 5000, 5000, 8000);
            let connect = WinHttpConnect(
                session,
                w!("api.github.com"),
                INTERNET_DEFAULT_HTTPS_PORT,
                0,
            );
            if connect.is_null() {
                return Err(last_error("连接 api.github.com 失败"));
            }
            let request = WinHttpOpenRequest(
                connect,
                w!("GET"),
                w!("/repos/fantasy467/md3-notify-windows/releases/latest"),
                PCWSTR::null(),
                PCWSTR::null(),
                std::ptr::null(),
                WINHTTP_FLAG_SECURE,
            );
            let result = if request.is_null() {
                Err(last_error("创建更新请求失败"))
            } else {
                (|| -> Result<String, String> {
                    let headers: Vec<u16> =
                        "Accept: application/vnd.github+json\r\nX-GitHub-Api-Version: 2022-11-28\r\n"
                            .encode_utf16()
                            .collect();
                    if WinHttpSendRequest(request, Some(&headers), None, 0, 0, 0).is_err() {
                        return Err(last_error("发送更新请求失败"));
                    }
                    if WinHttpReceiveResponse(request, std::ptr::null_mut()).is_err() {
                        return Err(last_error("读取 GitHub 响应失败"));
                    }

                    let mut status: u32 = 0;
                    let mut status_len = std::mem::size_of::<u32>() as u32;
                    if WinHttpQueryHeaders(
                        request,
                        WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                        PCWSTR(1 as *const u16),
                        Some(&mut status as *mut u32 as *mut c_void),
                        &mut status_len,
                        std::ptr::null_mut(),
                    )
                    .is_err()
                    {
                        return Err(last_error("读取 HTTP 状态码失败"));
                    }

                    let mut body: Vec<u8> = Vec::new();
                    loop {
                        let mut available: u32 = 0;
                        if WinHttpQueryDataAvailable(request, &mut available).is_err() {
                            return Err(last_error("读取更新信息失败"));
                        }
                        if available == 0 {
                            break;
                        }
                        let want = available.min(8192);
                        let mut chunk = vec![0u8; want as usize];
                        let mut read: u32 = 0;
                        if WinHttpReadData(
                            request,
                            chunk.as_mut_ptr() as *mut c_void,
                            want,
                            &mut read,
                        )
                        .is_err()
                        {
                            return Err(last_error("读取更新信息失败"));
                        }
                        if read == 0 {
                            break;
                        }
                        body.extend_from_slice(&chunk[..read as usize]);
                        if body.len() > 512 * 1024 {
                            return Err("更新信息响应过大".to_string());
                        }
                    }

                    let text = String::from_utf8_lossy(&body).into_owned();
                    if status != 200 {
                        return Err(format_http_error(status as u16, &text));
                    }
                    Ok(text)
                })()
            };
            if !request.is_null() {
                let _ = WinHttpCloseHandle(request);
            }
            let _ = WinHttpCloseHandle(connect);
            result
        })();
        let _ = WinHttpCloseHandle(session);
        result
    }
}

#[cfg(not(windows))]
fn fetch_latest_release_json() -> Result<String, String> {
    Err("当前平台不支持检查更新".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_versions_numerically() {
        assert!(is_newer_version("2.12.0", "2.11.0"));
        assert!(is_newer_version("2.10.0", "2.9.9"));
        assert!(is_newer_version("v2.12.1", "2.12.0"));
        assert!(!is_newer_version("2.12.0", "2.12.0"));
        assert!(!is_newer_version("2.9.9", "2.10.0"));
        assert!(is_newer_version("2.12", "2.11.9"));
        assert!(!is_newer_version("not-a-version", "2.11.0"));
    }

    #[test]
    fn parses_update_available_release() {
        let body = r#"{
            "tag_name": "v2.13.0",
            "html_url": "https://github.com/fantasy467/md3-notify-windows/releases/tag/v2.13.0",
            "draft": false,
            "prerelease": false
        }"#;
        assert_eq!(
            parse_release_payload(body, "2.12.0").unwrap(),
            CheckOutcome::UpdateAvailable(LatestRelease {
                version: "2.13.0".to_string(),
                html_url: "https://github.com/fantasy467/md3-notify-windows/releases/tag/v2.13.0"
                    .to_string(),
            })
        );
    }

    #[test]
    fn reports_up_to_date() {
        let body = r#"{
            "tag_name": "v2.12.0",
            "html_url": "https://github.com/fantasy467/md3-notify-windows/releases/tag/v2.12.0",
            "draft": false,
            "prerelease": false
        }"#;
        assert_eq!(
            parse_release_payload(body, "2.12.0").unwrap(),
            CheckOutcome::UpToDate {
                current: "2.12.0".to_string(),
                latest: "2.12.0".to_string(),
            }
        );
    }

    #[test]
    fn rejects_invalid_or_draft_payload() {
        assert!(parse_release_payload("not json", "2.12.0").is_err());
        assert!(parse_release_payload(
            r#"{"tag_name":"v9.0.0","html_url":"https://example.com","draft":true}"#,
            "2.12.0"
        )
        .is_err());
        assert!(parse_release_payload(
            r#"{"tag_name":"v9.0.0","html_url":"http://insecure.example"}"#,
            "2.12.0"
        )
        .is_err());
    }
}
