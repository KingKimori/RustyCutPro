fn main() {
    #[cfg(target_os = "windows")]
    {
        use std::env;
        use std::fs;
        use std::path::PathBuf;
        use std::process::Command;

        println!("cargo:rerun-if-changed=assets/icon.ico");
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
            let compiled = Command::new("rc.exe")
                .args(["/fo", res_path.to_str().unwrap(), rc_path.to_str().unwrap()])
                .status()
                .map(|s| s.success())
                .unwrap_or(false)
                || Command::new("windres")
                    .args([rc_path.to_str().unwrap(), "-O", "coff", "-o", res_path.to_str().unwrap()])
                    .status()
                    .map(|s| s.success())
                    .unwrap_or(false);
            if compiled && res_path.exists() {
                println!("cargo:rustc-link-arg-bins={}", res_path.display());
            }
        }
    }
}
