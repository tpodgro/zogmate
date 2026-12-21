// Icône et informations de version de l'exécutable Windows.
fn main() {
    println!("cargo:rerun-if-changed=../../assets/zogspeak.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../../assets/zogspeak.ico");
        res.set("ProductName", "ZOGSPEAK");
        res.set("FileDescription", env!("CARGO_PKG_DESCRIPTION"));
        res.set(
            "LegalCopyright",
            "Logiciel libre, licence MIT ou Apache-2.0",
        );
        if let Err(e) = res.compile() {
            println!("cargo:warning=icône non intégrée : {e}");
        }
    }
}
