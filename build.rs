use std::path::PathBuf;

fn main() {
    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let out_dir = PathBuf::from(std::env::var("OUT_DIR").unwrap());

    let targets = [
        ("toast_ui.rs", "ui/toast.slint"),
        ("history_ui.rs", "ui/history.slint"),
        ("settings_ui.rs", "ui/settings.slint"),
        ("shutdown_pill_ui.rs", "ui/shutdown_pill.slint"),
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
    println!("cargo:rerun-if-changed=build.rs");
}