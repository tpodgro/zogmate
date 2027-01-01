//! Ce qu'un clip pourrait reprendre d'un partage, rangé sur le disque plutôt qu'en
//! mémoire : 90 secondes de 1080p pèsent plus de 100 Mo.
//!
//! Les fichiers se suivent, et chacun disparaît dès que plus rien ne s'en sert. Le
//! système les efface lui-même, même si l'application s'arrête d'un coup.

use bytes::Bytes;
use std::fs::{File, OpenOptions};
use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

/// Au-delà, on passe au fichier suivant.
const FULL: u64 = 16 << 20;

/// Des octets gardés, en mémoire ou sur le disque.
#[derive(Clone)]
pub enum Kept {
    Memory(Bytes),
    Disk {
        file: Arc<File>,
        at: u64,
        len: usize,
    },
}

impl From<Bytes> for Kept {
    fn from(bytes: Bytes) -> Self {
        Self::Memory(bytes)
    }
}

impl Kept {
    pub fn len(&self) -> usize {
        match self {
            Self::Memory(bytes) => bytes.len(),
            Self::Disk { len, .. } => *len,
        }
    }

    /// Ce qu'il prend en mémoire.
    pub fn held(&self) -> usize {
        match self {
            Self::Memory(bytes) => bytes.len(),
            Self::Disk { .. } => 0,
        }
    }

    pub fn read(&self) -> io::Result<Bytes> {
        match self {
            Self::Memory(bytes) => Ok(bytes.clone()),
            Self::Disk { file, at, len } => {
                let mut out = vec![0; *len];
                read_at(file, &mut out, *at)?;
                Ok(out.into())
            }
        }
    }
}

/// Là où l'on range, l'un après l'autre.
#[derive(Default)]
pub struct Shelf {
    /// Le fichier en cours, et ce qu'il contient déjà.
    file: Option<(Arc<File>, u64)>,
    /// Le disque a refusé : tout reste en mémoire.
    broken: bool,
}

impl Shelf {
    /// Range ces octets. Si le disque n'en veut pas, ils restent en mémoire.
    pub fn put(&mut self, bytes: Bytes) -> Kept {
        if self.broken {
            return bytes.into();
        }
        match self.write(&bytes) {
            Ok(kept) => kept,
            Err(e) => {
                tracing::warn!("clips gardés en mémoire, le disque refuse : {e}");
                self.broken = true;
                self.file = None;
                bytes.into()
            }
        }
    }

    fn write(&mut self, bytes: &[u8]) -> io::Result<Kept> {
        let (file, at) = match self.file.take().filter(|(_, at)| *at < FULL) {
            Some(open) => open,
            None => (Arc::new(create()?), 0),
        };
        write_at(&file, bytes, at)?;
        self.file = Some((file.clone(), at + bytes.len() as u64));
        let len = bytes.len();
        Ok(Kept::Disk { file, at, len })
    }
}

/// Un fichier à nous seuls, que le système efface dès qu'on le lâche.
fn create() -> io::Result<File> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let mut options = OpenOptions::new();
    options.read(true).write(true).create_new(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::{
            FILE_ATTRIBUTE_TEMPORARY, FILE_FLAG_DELETE_ON_CLOSE,
        };
        options
            .share_mode(0)
            .attributes(FILE_ATTRIBUTE_TEMPORARY)
            .custom_flags(FILE_FLAG_DELETE_ON_CLOSE);
    }
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    loop {
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("zogmate-{}-{n}.tmp", std::process::id());
        let path = folder().join(name);
        match options.open(&path) {
            Ok(file) => {
                #[cfg(unix)]
                std::fs::remove_file(&path)?;
                return Ok(file);
            }
            // Reste d'un autre programme du même numéro.
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists && n < 10_000 => {}
            Err(e) => return Err(e),
        }
    }
}

fn folder() -> PathBuf {
    // Sous Linux, `/tmp` est souvent en mémoire : on n'y gagnerait rien.
    let disk = PathBuf::from("/var/tmp");
    if cfg!(target_os = "linux") && disk.is_dir() {
        disk
    } else {
        std::env::temp_dir()
    }
}

#[cfg(unix)]
fn read_at(file: &File, out: &mut [u8], at: u64) -> io::Result<()> {
    std::os::unix::fs::FileExt::read_exact_at(file, out, at)
}

#[cfg(unix)]
fn write_at(file: &File, bytes: &[u8], at: u64) -> io::Result<()> {
    std::os::unix::fs::FileExt::write_all_at(file, bytes, at)
}

#[cfg(windows)]
fn read_at(file: &File, mut out: &mut [u8], mut at: u64) -> io::Result<()> {
    while !out.is_empty() {
        match std::os::windows::fs::FileExt::seek_read(file, out, at)? {
            0 => return Err(io::ErrorKind::UnexpectedEof.into()),
            n => {
                out = &mut out[n..];
                at += n as u64;
            }
        }
    }
    Ok(())
}

#[cfg(windows)]
fn write_at(file: &File, mut bytes: &[u8], mut at: u64) -> io::Result<()> {
    while !bytes.is_empty() {
        match std::os::windows::fs::FileExt::seek_write(file, bytes, at)? {
            0 => return Err(io::ErrorKind::WriteZero.into()),
            n => {
                bytes = &bytes[n..];
                at += n as u64;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_put_comes_back_and_files_follow_each_other() {
        let mut shelf = Shelf::default();
        let part = |n: u8| Bytes::from(vec![n; 5 << 20]);
        let kept: Vec<_> = (0..8).map(|n| shelf.put(part(n))).collect();
        let mut files = Vec::new();
        for (n, kept) in kept.iter().enumerate() {
            assert_eq!(kept.read().unwrap(), part(n as u8));
            let Kept::Disk { file, .. } = kept else {
                panic!("resté en mémoire")
            };
            files.push(Arc::as_ptr(file));
        }
        files.dedup();
        assert_eq!(files.len(), 2, "quatre morceaux par fichier");
        // Lâché, le premier fichier n'a plus personne pour le tenir.
        let Kept::Disk { file, .. } = &kept[0] else {
            unreachable!()
        };
        let file = Arc::downgrade(file);
        drop(kept);
        assert!(file.upgrade().is_none());
    }

    #[test]
    fn a_refusing_disk_leaves_everything_in_memory() {
        let mut shelf = Shelf {
            broken: true,
            ..Default::default()
        };
        let kept = shelf.put(Bytes::from_static(b"image"));
        assert!(matches!(kept, Kept::Memory(_)));
        assert_eq!((kept.len(), &kept.read().unwrap()[..]), (5, &b"image"[..]));
    }
}
