// Icone et nom du programme dans le .exe Windows.
fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    println!("cargo:rerun-if-env-changed=ACCT_REPO");
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico");
        res.set("ProductName", "AC Car Tuner");
        res.set("FileDescription", "AC Car Tuner");
        res.compile().expect("ressources Windows");
    }
}
