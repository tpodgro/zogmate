// Icône et informations de version de l'exécutable Windows.
fn main() {
    println!("cargo:rerun-if-changed=../../assets/zogmate.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../../assets/zogmate.ico");
        res.set("ProductName", "Zogmate");
        res.set("FileDescription", env!("CARGO_PKG_DESCRIPTION"));
        res.set(
            "LegalCopyright",
            "Copyright (C) 2026 TOMAZKI, licence PolyForm Strict 1.0.0",
        );
        if let Err(e) = res.compile() {
            println!("cargo:warning=icône non intégrée : {e}");
        }
    }
}
