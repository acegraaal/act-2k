fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    println!("cargo:rerun-if-env-changed=ACCT_REPO");
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico");
        res.set("ProductName", "AC Car Tuner");
        res.set("FileDescription", "AC Car Tuner");
        let _ = res.compile();
    }
    // build.rs tourne sur la machine qui compile : en compilation croisee (Linux -> Windows) on passe par CARGO_CFG_TARGET_OS
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") && !cfg!(windows) {
        let out = std::env::var("OUT_DIR").unwrap();
        let rc = format!("{out}/app.rc");
        let ico = std::path::Path::new("assets/icon.ico").canonicalize().unwrap();
        std::fs::write(&rc, format!("1 ICON \"{}\"\n", ico.display().to_string().replace('\\', "/"))).unwrap();
        let obj = format!("{out}/app_res.o");
        let ok = std::process::Command::new("x86_64-w64-mingw32-windres").args([&rc, "-O", "coff", "-o", &obj]).status();
        if matches!(ok, Ok(s) if s.success()) {
            println!("cargo:rustc-link-arg-bins={obj}");
        }
    }
}
