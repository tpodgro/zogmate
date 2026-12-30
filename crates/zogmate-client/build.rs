// Icône et informations de version de l'exécutable Windows, et notes de version.
use std::path::Path;

/// Les versions gardées dans l'application. Les autres sont sur GitHub.
const KEPT: usize = 8;

/// Range dans `notes.rs` les notes écrites en français et en anglais, de la plus
/// récente à la plus ancienne (voir `src/gui/news.rs`).
fn notes() {
    let dir =
        Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../installer/notes");
    println!("cargo:rerun-if-changed={}", dir.display());
    let mut found: Vec<(Vec<u64>, String)> = std::fs::read_dir(dir.join("en"))
        .expect("installer/notes/en")
        .filter_map(|entry| {
            let name = entry.ok()?.file_name().into_string().ok()?;
            let version = name.strip_suffix(".md")?;
            let number = version
                .split('.')
                .map(|n| n.parse().ok())
                .collect::<Option<_>>()?;
            dir.join(&name)
                .exists()
                .then(|| (number, version.to_string()))
        })
        .collect();
    found.sort();
    let mut out = String::from("const NOTES: &[(&str, &str, &str)] = &[\n");
    for (_, version) in found.iter().rev().take(KEPT) {
        let read = |path: std::path::PathBuf| std::fs::read_to_string(path).unwrap();
        let fr = read(dir.join(format!("{version}.md")));
        let en = read(dir.join("en").join(format!("{version}.md")));
        out.push_str(&format!("({version:?}, {fr:?}, {en:?}),\n"));
    }
    out.push_str("];\n");
    let to = Path::new(&std::env::var("OUT_DIR").unwrap()).join("notes.rs");
    std::fs::write(to, out).unwrap();
}

fn main() {
    notes();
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
