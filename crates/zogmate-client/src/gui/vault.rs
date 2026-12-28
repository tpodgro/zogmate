//! Coffre des messages privés gardés sur ce PC : tout ce qui y entre est chiffré.
//!
//! La clé est tirée au hasard, une fois. Sous Windows, elle est elle-même
//! protégée par la session de l'utilisateur (DPAPI) : copié ailleurs, ou lu
//! depuis un autre compte, le dossier ne dit rien. Sur les autres systèmes, elle
//! est dans un fichier que seul l'utilisateur peut lire.

use super::pictures::{Picture, Source};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::io::{Error, ErrorKind, Read, Result, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use zogmate_server::names;

/// Côté le plus long d'une image réduite.
const SMALL_SIDE: u32 = 480;
/// En dessous de ce poids, réduire une image ne gagnerait rien.
const LIGHT: u64 = 64 * 1024;
/// Images entières, et images réduites.
const WHOLE: &str = "img";
const SMALL: &str = "mini";

pub struct Vault {
    dir: PathBuf,
    key: [u8; 32],
}

/// Ce qu'il faut savoir d'une image sans la déchiffrer en entier.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Head {
    pub width: f32,
    pub height: f32,
    pub animated: bool,
    /// Image réduite : l'originale n'est plus là.
    #[serde(default)]
    pub reduced: bool,
}

fn broken(why: impl std::fmt::Display) -> Error {
    Error::new(ErrorKind::InvalidData, why.to_string())
}

/// Écrit d'un coup : une coupure ne laisse pas de moitié.
fn replace(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut part = path.as_os_str().to_owned();
    part.push(".part");
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut f = options.open(&part)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    drop(f);
    std::fs::rename(&part, path)
}

impl Vault {
    /// Ouvre le coffre de ce dossier, ou en crée un.
    pub fn open(dir: &Path) -> Result<Arc<Self>> {
        let path = dir.join("cle");
        let key = match std::fs::read(&path) {
            Ok(kept) => match unprotect(&kept).and_then(|k| k.try_into().ok()) {
                Some(key) => Some(key),
                // Dossier venu d'un autre PC ou d'une autre session : illisible
                // ici. On le met de côté plutôt que d'écrire par-dessus.
                None => {
                    let aside = dir.with_file_name("prives-illisibles");
                    let _ = std::fs::remove_dir_all(&aside);
                    std::fs::rename(dir, &aside)?;
                    tracing::error!("clé des messages privés illisible : dossier mis de côté");
                    None
                }
            },
            Err(e) if e.kind() == ErrorKind::NotFound => None,
            // Lecture empêchée pour l'instant : surtout ne pas changer de clé.
            Err(e) => return Err(e),
        };
        std::fs::create_dir_all(dir.join("images"))?;
        let key = match key {
            Some(key) => key,
            None => {
                let mut key = [0u8; 32];
                getrandom::fill(&mut key).map_err(broken)?;
                replace(&path, &protect(&key)?)?;
                key
            }
        };
        let dir = dir.to_path_buf();
        Ok(Arc::new(Self { dir, key }))
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn write(&self, path: &Path, plain: &[u8]) -> Result<()> {
        replace(path, &names::seal(&self.key, plain).map_err(broken)?)
    }

    pub fn read(&self, path: &Path) -> Result<Vec<u8>> {
        self.unseal(&std::fs::read(path)?)
    }

    fn unseal(&self, sealed: &[u8]) -> Result<Vec<u8>> {
        names::open(&self.key, sealed).ok_or_else(|| broken("illisible avec cette clé"))
    }

    // ---- Images : une en-tête, puis l'image, chiffrées à part ----

    fn image_path(&self, id: &str, kind: &str) -> Option<PathBuf> {
        zogmate_proto::valid_file_id(id)
            .then(|| self.dir.join("images").join(format!("{id}.{kind}")))
    }

    /// L'image entière si elle est encore là, sinon sa version réduite.
    fn find(&self, id: &str) -> Option<PathBuf> {
        let paths = [WHOLE, SMALL].map(|kind| self.image_path(id, kind));
        paths.into_iter().flatten().find(|p| p.exists())
    }

    pub fn has_image(&self, id: &str) -> bool {
        self.find(id).is_some()
    }

    pub fn head(&self, id: &str) -> Option<Head> {
        let mut f = std::fs::File::open(self.find(id)?).ok()?;
        let mut len = [0u8; 2];
        f.read_exact(&mut len).ok()?;
        let mut head = vec![0u8; usize::from(u16::from_le_bytes(len))];
        f.read_exact(&mut head).ok()?;
        serde_json::from_slice(&self.unseal(&head).ok()?).ok()
    }

    pub fn image(&self, id: &str) -> Result<Vec<u8>> {
        let path = self.find(id).ok_or(ErrorKind::NotFound)?;
        let all = std::fs::read(path)?;
        let (len, rest) = all.split_at_checked(2).ok_or_else(|| broken("vide"))?;
        let len = usize::from(u16::from_le_bytes([len[0], len[1]]));
        self.unseal(rest.get(len..).ok_or_else(|| broken("coupée"))?)
    }

    pub fn put_image(&self, id: &str, bytes: &[u8]) -> Result<()> {
        self.put(id, bytes, false)
    }

    fn put(&self, id: &str, bytes: &[u8], reduced: bool) -> Result<()> {
        let kind = if reduced { SMALL } else { WHOLE };
        let path = self
            .image_path(id, kind)
            .ok_or_else(|| broken("identifiant"))?;
        let picture = Picture::from_bytes(bytes.into()).ok_or_else(|| broken("pas une image"))?;
        let head = Head {
            width: picture.size.x,
            height: picture.size.y,
            animated: picture.animated(),
            reduced,
        };
        let head = names::seal(&self.key, &serde_json::to_vec(&head)?).map_err(broken)?;
        let mut out = (head.len() as u16).to_le_bytes().to_vec();
        out.extend(head);
        out.extend(names::seal(&self.key, bytes).map_err(broken)?);
        replace(&path, &out)
    }

    pub fn drop_image(&self, id: &str) {
        for path in [WHOLE, SMALL].map(|kind| self.image_path(id, kind)) {
            let _ = path.map(std::fs::remove_file);
        }
    }

    /// Ne garde d'une image que de quoi la reconnaître. Un GIF n'est plus
    /// qu'une image fixe.
    pub fn reduce(&self, id: &str) {
        let Some(whole) = self.image_path(id, WHOLE) else {
            return;
        };
        if !std::fs::metadata(&whole).is_ok_and(|m| m.len() > LIGHT) {
            return;
        }
        let done = self.image(id).and_then(|bytes| {
            let small = shrink(&bytes).ok_or_else(|| broken("image illisible"))?;
            let small = if small.len() < bytes.len() {
                small
            } else {
                bytes
            };
            // Effacée pendant ce temps, elle ne revient pas.
            if !whole.exists() {
                return Ok(());
            }
            self.put(id, &small, true)?;
            std::fs::remove_file(&whole)
        });
        if let Err(e) = done {
            tracing::warn!("image privée non réduite : {e}");
        }
    }

    /// Efface les images dont aucun message gardé ne parle, et les restes d'une
    /// écriture interrompue.
    pub fn sweep(&self, known: &HashSet<&str>) {
        let Ok(entries) = std::fs::read_dir(self.dir.join("images")) else {
            return;
        };
        for path in entries.flatten().map(|e| e.path()) {
            let id = path.file_stem().and_then(|s| s.to_str());
            if !id.is_some_and(|id| known.contains(id)) {
                let _ = std::fs::remove_file(path);
            }
        }
    }
}

fn shrink(bytes: &[u8]) -> Option<Vec<u8>> {
    let img = super::pictures::reduced(&Source::Bytes(bytes.into()), SMALL_SIDE)?;
    let mut out = std::io::Cursor::new(Vec::new());
    // Le JPEG ne garde pas la transparence : ces images-là restent en PNG.
    if img.color().has_alpha() && img.to_rgba8().pixels().any(|p| p[3] < 255) {
        img.write_to(&mut out, image::ImageFormat::Png).ok()?;
    } else {
        let jpeg = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 78);
        img.to_rgb8().write_with_encoder(jpeg).ok()?;
    }
    Some(out.into_inner())
}

#[cfg(windows)]
fn dpapi(data: &[u8], close: bool) -> Option<Vec<u8>> {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
    };
    let input = CRYPT_INTEGER_BLOB {
        cbData: data.len() as u32,
        pbData: data.as_ptr() as *mut u8,
    };
    let mut out = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };
    let (none, quiet) = (std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN);
    // SAFETY : `input` et `out` vivent pendant l'appel ; Windows alloue la
    // réponse, qu'on copie avant de la lui rendre.
    unsafe {
        let ok = if close {
            CryptProtectData(
                &input,
                none,
                none.cast(),
                none.cast(),
                none.cast(),
                quiet,
                &mut out,
            )
        } else {
            let name = std::ptr::null_mut();
            CryptUnprotectData(
                &input,
                name,
                none.cast(),
                none.cast(),
                none.cast(),
                quiet,
                &mut out,
            )
        };
        if ok == 0 || out.pbData.is_null() {
            return None;
        }
        let bytes = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        LocalFree(out.pbData.cast());
        Some(bytes)
    }
}

#[cfg(windows)]
fn protect(key: &[u8]) -> Result<Vec<u8>> {
    dpapi(key, true).ok_or_else(Error::last_os_error)
}

#[cfg(windows)]
fn unprotect(kept: &[u8]) -> Option<Vec<u8>> {
    dpapi(kept, false)
}

#[cfg(not(windows))]
fn protect(key: &[u8]) -> Result<Vec<u8>> {
    Ok(key.to_vec())
}

#[cfg(not(windows))]
fn unprotect(kept: &[u8]) -> Option<Vec<u8>> {
    Some(kept.to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let name = format!("zogmate-coffre-{}-{name}", std::process::id());
        let d = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&d);
        d.join("prives")
    }

    /// Une photo de `side` points de côté, trop bruitée pour être légère.
    fn photo(side: u32) -> Vec<u8> {
        let img = image::RgbImage::from_fn(side, side / 2, |x, y| {
            let n = x.wrapping_mul(2_654_435_761) ^ y.wrapping_mul(40_503).rotate_left(x % 31);
            image::Rgb([n as u8, (n >> 8) as u8, (n >> 16) as u8])
        });
        let mut out = std::io::Cursor::new(Vec::new());
        img.write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    }

    #[test]
    fn the_key_stays_and_opens_only_its_own_vault() {
        let dir = folder("cle");
        let v = Vault::open(&dir).unwrap();
        let path = dir.join("essai");
        v.write(&path, b"rendez-vous a 20 h").unwrap();
        let raw = std::fs::read(&path).unwrap();
        assert!(!raw.windows(6).any(|w| w == b"rendez"));
        let again = Vault::open(&dir).unwrap();
        assert_eq!(again.read(&path).unwrap(), b"rendez-vous a 20 h");
        let other = Vault::open(&folder("autre")).unwrap();
        assert!(other.read(&path).is_err());
        #[cfg(windows)]
        assert_ne!(std::fs::read(dir.join("cle")).unwrap(), v.key);

        // Clé illisible : rien n'est écrasé, un coffre neuf prend la place.
        std::fs::write(dir.join("cle"), b"abimee").unwrap();
        let new = Vault::open(&dir).unwrap();
        assert!(!path.exists() && new.key != v.key);
        assert!(
            dir.with_file_name("prives-illisibles")
                .join("essai")
                .exists()
        );
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    #[test]
    fn an_old_picture_becomes_small() {
        let dir = folder("images");
        let v = Vault::open(&dir).unwrap();
        let (id, light) = ("a".repeat(32), "b".repeat(32));
        let bytes = photo(1200);
        v.put_image(&id, &bytes).unwrap();
        assert_eq!(v.image(&id).unwrap(), bytes);
        let head = v.head(&id).unwrap();
        assert_eq!(
            (head.width, head.height, head.reduced),
            (1200.0, 600.0, false)
        );
        let raw = std::fs::read(dir.join("images").join(format!("{id}.img"))).unwrap();
        // Une suite assez longue : quatre octets chiffrés tombent parfois juste par hasard.
        assert!(
            !raw.windows(16).any(|w| w == &bytes[..16]),
            "image en clair"
        );

        v.put_image(&light, &photo(40)).unwrap();
        v.reduce(&id);
        v.reduce(&light);
        let head = v.head(&id).unwrap();
        assert_eq!(
            (head.width, head.height, head.reduced),
            (480.0, 240.0, true)
        );
        assert!(v.image(&id).unwrap().len() < bytes.len() / 5);
        assert!(!dir.join("images").join(format!("{id}.img")).exists());
        assert!(!v.head(&light).unwrap().reduced, "déjà légère");

        v.sweep(&HashSet::from([light.as_str()]));
        assert!(!v.has_image(&id) && v.has_image(&light));
        v.drop_image(&light);
        assert!(!v.has_image(&light));
        assert!(v.put_image("../dehors", &bytes).is_err());
        assert!(v.put_image(&id, b"<html>").is_err());
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }
}
