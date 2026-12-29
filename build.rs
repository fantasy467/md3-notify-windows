use std::path::PathBuf;

fn main() {
    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let out_dir = PathBuf::from(std::env::var("OUT_DIR").unwrap());

    let targets = [
        ("toast_ui.rs", "ui/toast.slint"),
        ("history_ui.rs", "ui/history.slint"),
        ("settings_ui.rs", "ui/settings.slint"),
        ("shutdown_pill_ui.rs", "ui/shutdown_pill.slint"),
        ("editor_ui.rs", "ui/editor.slint"),
        ("reply_ui.rs", "ui/reply.slint"),
    ];
    for (output_name, input_rel) in targets {
        let input = manifest_dir.join(input_rel);
        let output = out_dir.join(output_name);
        let deps = slint_build::compile_with_output_path(
            &input,
            &output,
            slint_build::CompilerConfiguration::new(),
        )
        .unwrap_or_else(|err| panic!("failed to compile {}: {err:?}", input.display()));
        println!("cargo:rerun-if-changed={}", input.display());
        for dep in deps {
            println!("cargo:rerun-if-changed={}", dep.display());
        }
    }
    println!("cargo:rerun-if-changed=ui/theme");
    println!("cargo:rerun-if-changed=ui/components");
    println!("cargo:rerun-if-changed=assets/app_icon.ico");
    println!("cargo:rerun-if-changed=assets/about");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=app.manifest");

    // Windows 可执行文件图标资源：任务管理器 / Argus / 设置与历史窗口任务栏图标
    if cfg!(windows) && std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let icon = manifest_dir.join("assets").join("app_icon.ico");
        let rc_path = out_dir.join("app_icon.rc");
        let manifest = manifest_dir.join("app.manifest");
        let rc = format!(
            "1 ICON \"{}\"\n1 24 \"{}\"\n",
            icon.to_string_lossy().replace('\\', "/"),
            manifest.to_string_lossy().replace('\\', "/")
        );
        std::fs::write(&rc_path, rc).expect("failed to write app_icon.rc");
        embed_resource::compile(&rc_path, embed_resource::NONE)
            .manifest_optional()
            .expect("failed to embed assets/app_icon.ico");
    }
}
