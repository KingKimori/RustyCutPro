fn main() {
    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os == "windows" {
        use std::env;
        use std::fs;
        use std::path::PathBuf;
        use std::process::Command;

        println!("cargo:rerun-if-changed=assets/icon.ico");
        let target_arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();
        let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
        let rc_path = out_dir.join("rusty_cut_pro.rc");
        let res_path = out_dir.join("rusty_cut_pro.res");
        let icon_abs = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap())
            .join("assets")
            .join("icon.ico");
        let rc_content = format!(
            "1 ICON \"{}\"\n",
            icon_abs.display().to_string().replace('\\', "/")
        );
        if fs::write(&rc_path, rc_content).is_ok() {
            // rc.exe produces an architecture-neutral .res file that MSVC link.exe converts
            // for x86, x64, and arm64.
            let mut compiled = Command::new("rc.exe")
                .args([
                    "/nologo",
                    "/fo",
                    res_path.to_str().unwrap(),
                    rc_path.to_str().unwrap(),
                ])
                .status()
                .map(|s| s.success())
                .unwrap_or(false);

            // Fallback to windres ONLY with an explicit matching COFF target format so we
            // never link an x64 .res object into an x86 or arm64 binary (fixes LNK1112).
            if !compiled {
                let windres_target = match target_arch.as_str() {
                    "x86" => Some("pe-i386"),
                    "x86_64" => Some("pe-x86-64"),
                    _ => None,
                };
                if let Some(fmt) = windres_target {
                    compiled = Command::new("windres")
                        .args([
                            rc_path.to_str().unwrap(),
                            "-O",
                            "coff",
                            "-F",
                            fmt,
                            "-o",
                            res_path.to_str().unwrap(),
                        ])
                        .status()
                        .map(|s| s.success())
                        .unwrap_or(false);
                }
            }

            if compiled && res_path.exists() {
                println!("cargo:rustc-link-arg-bins={}", res_path.display());
            }
        }
    }
}
