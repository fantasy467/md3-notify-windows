//! Phase 1 最小验证程序：内置 Rust KDE Connect 协议探测。
//!
//! 在 Windows 控制台运行，与手机官方 KDE Connect App 进行：
//! UDP 发现 → TCP/TLS 配对 → 通知/剪贴板接收 → 双向文件传输。

#[path = "../kde/mod.rs"]
mod kde;

use kde::{run_probe, ProbeOptions};
use std::path::PathBuf;

fn default_data_dir() -> PathBuf {
    #[cfg(windows)]
    {
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            return PathBuf::from(local).join("MD3Notify").join("kde-probe");
        }
    }
    if let Some(home) = std::env::var_os("HOME") {
        return PathBuf::from(home).join(".local").join("share").join("md3-notify").join("kde-probe");
    }
    std::env::temp_dir().join("md3-kde-probe")
}

fn main() {
    let mut opts = ProbeOptions {
        data_dir: default_data_dir(),
        device_name: "MD3 Notify".to_string(),
        auto_accept: false,
        auto_pair: true,
        receive_dir: None,
        runcommand_enabled: false,
        runcommand_commands: Vec::new(),
    };
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--data-dir" => {
                if let Some(dir) = args.next() {
                    opts.data_dir = PathBuf::from(dir);
                }
            }
            "--name" => {
                if let Some(name) = args.next() {
                    opts.device_name = name;
                }
            }
            "--auto-accept" => opts.auto_accept = true,
            "--no-auto-pair" => opts.auto_pair = false,
            "--self-test" => {
                match kde::self_test() {
                    Ok(()) => {
                        println!("kde-probe self-test OK");
                        return;
                    }
                    Err(e) => {
                        eprintln!("kde-probe self-test failed: {e}");
                        std::process::exit(1);
                    }
                }
            }
            "--help" | "-h" => {
                println!("用法：kde-probe [--data-dir <目录>] [--name <设备名>] [--auto-accept] [--no-auto-pair] [--self-test]");
                println!("  --data-dir      保存证书、信任设备、日志和接收文件的位置（默认 %LOCALAPPDATA%\\MD3Notify\\kde-probe）");
                println!("  --name          电脑在手机 KDE Connect 里显示的名称（默认 MD3 Notify）");
                println!("  --auto-accept   自动接受手机发起的配对请求（仅用于本机测试）");
                println!("  --no-auto-pair  连接后不自动向手机发起配对请求");
                return;
            }
            other => {
                eprintln!("未知参数：{other}");
                std::process::exit(2);
            }
        }
    }
    if let Err(e) = run_probe(opts) {
        eprintln!("kde-probe 启动失败：{e}");
        std::process::exit(1);
    }
}