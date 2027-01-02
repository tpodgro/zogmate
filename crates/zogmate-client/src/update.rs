//! Mises à jour : l'application demande à GitHub quelle est la dernière
//! version publiée, la télécharge, puis lance l'installeur qui remplace
//! l'application et la relance. Tout se fait au lancement, ou pendant que
//! l'application est ouverte après un court avertissement, sauf si
//! l'utilisateur a coupé ce réglage.
//!
//! Rien n'est envoyé à part la requête elle-même (pas d'identifiant, pas de
//! statistiques). La vérification se coupe dans les réglages.

use crate::saver::Brake;
use crate::traffic::{self, Use};
use anyhow::{Context, Result, bail};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::time::Duration;

/// Mises à jour de la version du Microsoft Store.
#[cfg(windows)]
pub mod store {
    use super::{CURRENT, newer};
    use anyhow::{Context, Result, bail};
    use std::ffi::c_void;
    use std::sync::mpsc::{self, RecvTimeoutError};
    use std::time::Duration;
    use windows::Services::Store::{
        StoreContext, StorePackageUpdate, StorePackageUpdateResult, StorePackageUpdateState,
        StorePackageUpdateStatus,
    };
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::Shell::IInitializeWithWindow;
    use windows::core::{AgileReference, Interface, Ref};
    use windows_collections::IVectorView;
    use windows_future::{AsyncOperationProgressHandler, AsyncStatus};

    /// Un téléchargement qui n'avance plus depuis ce temps est abandonné.
    const STALLED: Duration = Duration::from_secs(2 * 60);

    /// Une nouvelle version, telle que le Store la propose.
    pub struct Offer {
        /// Vide si le Store ne donne pas le numéro de la nouvelle version.
        pub version: String,
        updates: AgileReference<IVectorView<StorePackageUpdate>>,
    }

    pub enum Found {
        Nothing,
        /// Téléchargée, prête à installer.
        Downloaded(Offer),
        /// Il faut l'accord de l'utilisateur, dans une fenêtre de Windows.
        Waiting(Offer),
    }

    /// Cherche une nouvelle version. Avec `silent`, la télécharge aussi si le
    /// Store le permet : pas quand ses mises à jour automatiques sont coupées,
    /// ni sur une connexion limitée. `progress` reçoit la part téléchargée, de 0 à 1.
    pub fn look(silent: bool, progress: impl Fn(f64) + Send + 'static) -> Result<Found> {
        let store = StoreContext::GetDefault()?;
        let updates = store.GetAppAndOptionalStorePackageUpdatesAsync()?.join()?;
        if updates.Size()? == 0 {
            tracing::info!("Microsoft Store : rien de plus récent que la {CURRENT}");
            return Ok(Found::Nothing);
        }
        // Souvent la version installée, pas la nouvelle : `newer` fait le tri.
        let v = updates.GetAt(0)?.Package()?.Id()?.Version()?;
        let version = format!("{}.{}.{}", v.Major, v.Minor, v.Build);
        tracing::info!("Microsoft Store : mise à jour proposée ({version})");
        let offer = Offer {
            version: Some(version)
                .filter(|v| newer(CURRENT, v))
                .unwrap_or_default(),
            updates: AgileReference::new(&updates)?,
        };
        if !silent {
            tracing::info!("Microsoft Store : pas de téléchargement automatique pour l'instant");
            return Ok(Found::Waiting(offer));
        }
        if !store.CanSilentlyDownloadStorePackageUpdates()? {
            tracing::info!("Microsoft Store : téléchargement automatique refusé par Windows");
            return Ok(Found::Waiting(offer));
        }
        Ok(match fetch(&store, &updates, progress) {
            Ok(StorePackageUpdateState::Completed) => {
                tracing::info!("Microsoft Store : mise à jour téléchargée");
                Found::Downloaded(offer)
            }
            other => {
                tracing::warn!("Microsoft Store : téléchargement automatique : {other:?}");
                Found::Waiting(offer)
            }
        })
    }

    /// Télécharge sans rien demander. Le Store peut rester muet sans jamais
    /// finir : on n'attend que tant que ça avance.
    fn fetch(
        store: &StoreContext,
        updates: &IVectorView<StorePackageUpdate>,
        progress: impl Fn(f64) + Send + 'static,
    ) -> Result<StorePackageUpdateState> {
        let wait = store.TrySilentDownloadStorePackageUpdatesAsync(updates)?;
        let (tx, rx) = mpsc::channel();
        let moved = tx.clone();
        wait.SetProgress(&AsyncOperationProgressHandler::new(
            move |_, status: Ref<StorePackageUpdateStatus>| {
                let _ = moved.send(Some(status.TotalDownloadProgress));
                Ok(())
            },
        ))?;
        wait.when(move |_| {
            let _ = tx.send(None);
        })?;
        let mut best = 0.0;
        let mut until = std::time::Instant::now() + STALLED;
        loop {
            let left = until.saturating_duration_since(std::time::Instant::now());
            match rx.recv_timeout(left) {
                Ok(Some(part)) if part > best => {
                    best = part;
                    until = std::time::Instant::now() + STALLED;
                    progress(part);
                }
                Ok(Some(_)) => {}
                Err(RecvTimeoutError::Timeout) if wait.Status()? == AsyncStatus::Started => {
                    let _ = wait.Cancel();
                    bail!("le téléchargement n'avance plus");
                }
                _ => return Ok(wait.GetResults()?.OverallState()?),
            }
        }
    }

    /// Vrai si c'est installé, faux si l'utilisateur a refusé.
    fn outcome(done: &StorePackageUpdateResult) -> Result<bool> {
        match done.OverallState()? {
            StorePackageUpdateState::Completed => Ok(true),
            StorePackageUpdateState::Canceled => {
                tracing::info!("Microsoft Store : installation refusée ou annulée");
                Ok(false)
            }
            state => {
                tracing::warn!("Microsoft Store : installation : {state:?}");
                bail!("le Microsoft Store n'a pas installé la mise à jour")
            }
        }
    }

    impl Offer {
        /// Installe ce qui a été téléchargé. Windows ferme l'application, puis
        /// la rouvre : on ne revient ici qu'en cas d'échec.
        pub fn install(&self) -> Result<bool> {
            let updates = self.updates.resolve()?;
            let done = StoreContext::GetDefault()?
                .TrySilentDownloadAndInstallStorePackageUpdatesAsync(&updates)?
                .join()
                .context("le Microsoft Store n'a pas installé la mise à jour")?;
            outcome(&done)
        }

        /// Télécharge et installe, avec les fenêtres de Windows qui demandent
        /// l'accord. À appeler sur le fil de `window` ; `done` reçoit la suite
        /// sur un autre fil.
        pub fn ask(
            &self,
            window: isize,
            done: impl FnOnce(Result<bool>) + Send + 'static,
        ) -> Result<()> {
            let store = StoreContext::GetDefault()?;
            // SAFETY : la fenêtre de l'application, sur son propre fil.
            unsafe {
                store
                    .cast::<IInitializeWithWindow>()?
                    .Initialize(HWND(window as *mut c_void))?;
            }
            let updates = self.updates.resolve()?;
            store
                .RequestDownloadAndInstallStorePackageUpdatesAsync(&updates)?
                .when(move |result| {
                    let result = result
                        .context("le Microsoft Store n'a pas installé la mise à jour")
                        .and_then(|r| outcome(&r));
                    done(result);
                })?;
            Ok(())
        }
    }

    /// Demande à Windows de rouvrir l'application s'il la ferme pour la mettre
    /// à jour, même quand la mise à jour est lancée depuis le Store.
    pub fn reopen_after_update() {
        use windows_sys::Win32::System::Recovery::{
            RESTART_NO_CRASH, RESTART_NO_HANG, RESTART_NO_REBOOT, RegisterApplicationRestart,
        };
        // SAFETY: sans argument de ligne de commande.
        unsafe {
            RegisterApplicationRestart(
                std::ptr::null(),
                RESTART_NO_CRASH | RESTART_NO_HANG | RESTART_NO_REBOOT,
            );
        }
    }

    /// Le contraire : on vient de quitter, Zogmate doit rester fermé.
    pub fn stay_closed() {
        use windows_sys::Win32::System::Recovery::UnregisterApplicationRestart;
        // SAFETY : sans argument.
        unsafe { UnregisterApplicationRestart() };
    }
}

/// Ailleurs que sous Windows, il n'y a pas de Store. En développement,
/// `ZOGMATE_FAKE_STORE` (« pret », « lent » ou « accord ») montre ce qu'on y verrait ;
/// l'installation échoue toujours.
#[cfg(not(windows))]
pub mod store {
    use anyhow::{Result, bail};

    pub struct Offer {
        pub version: String,
    }

    pub enum Found {
        Nothing,
        Downloaded(Offer),
        Waiting(Offer),
    }

    pub fn look(_silent: bool, _progress: impl Fn(f64) + Send + 'static) -> Result<Found> {
        #[cfg(debug_assertions)]
        if let Ok(fake) = std::env::var("ZOGMATE_FAKE_STORE") {
            let offer = Offer {
                version: "9.9.9".into(),
            };
            return Ok(match fake.as_str() {
                "pret" if _silent => Found::Downloaded(offer),
                "lent" if _silent => {
                    for n in 1..=100 {
                        _progress(f64::from(n) / 100.0);
                        std::thread::sleep(std::time::Duration::from_millis(200));
                    }
                    Found::Downloaded(offer)
                }
                _ => Found::Waiting(offer),
            });
        }
        Ok(Found::Nothing)
    }

    impl Offer {
        pub fn install(&self) -> Result<bool> {
            bail!("le Microsoft Store n'a pas installé la mise à jour")
        }

        pub fn ask(
            &self,
            _window: isize,
            done: impl FnOnce(Result<bool>) + Send + 'static,
        ) -> Result<()> {
            done(self.install());
            Ok(())
        }
    }

    pub fn reopen_after_update() {}
    pub fn stay_closed() {}
}

/// La fiche de Zogmate, ouverte directement dans l'application du Store.
pub const STORE_PAGE: &str = "ms-windows-store://pdp/?ProductId=9PPCV5705M6T";

/// Dernière version publiée du projet.
const LATEST: &str = "https://api.github.com/repos/tpodgro/zogmate/releases/latest";
/// Page des versions, pour ceux qui mettent à jour à la main.
pub const RELEASES_PAGE: &str = "https://github.com/tpodgro/zogmate/releases/latest";
/// Seule origine acceptée pour un fichier à installer.
const DOWNLOAD_PREFIX: &str = "https://github.com/tpodgro/zogmate/releases/download/";
const INSTALLER_NAME: &str = "Zogmate-Setup.exe";
/// Garde-fou : un installeur fait une dizaine de Mo.
const MAX_SIZE: u64 = 200 * 1024 * 1024;
/// Attentes avant de redemander, quand GitHub a une panne passagère.
const RETRY_AFTER: [Duration; 2] = [Duration::from_secs(1), Duration::from_secs(3)];

/// Version de cette application.
pub const CURRENT: &str = env!("CARGO_PKG_VERSION");

/// Une version plus récente que celle qui tourne.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    /// Numéro sans le « v » (« 0.9.0 »).
    pub version: String,
    /// Page de la version (notes, fichiers).
    pub page: String,
    /// Adresse de l'installeur Windows, s'il est joint à la version.
    pub installer: Option<String>,
    /// Taille de l'installeur en octets.
    pub size: u64,
    /// Empreinte SHA-256 du fichier annoncée par GitHub, en hexadécimal.
    pub sha256: Option<String>,
}

/// Comment cette copie de l'application a été installée.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Par l'installeur Windows : la mise à jour se fait toute seule.
    Installed,
    /// Par le Microsoft Store, qui s'occupe des mises à jour.
    Store,
    /// Sans installeur (Linux, macOS) : on indique où télécharger.
    Manual,
}

/// Devine le type d'installation d'après l'emplacement de l'exécutable.
pub fn kind() -> Kind {
    #[cfg(debug_assertions)]
    if std::env::var_os("ZOGMATE_UPDATE_URL").is_some() {
        return Kind::Installed;
    }
    #[cfg(debug_assertions)]
    if std::env::var_os("ZOGMATE_FAKE_STORE").is_some() {
        return Kind::Store;
    }
    let Ok(exe) = std::env::current_exe() else {
        return Kind::Manual;
    };
    if exe
        .components()
        .any(|c| c.as_os_str().eq_ignore_ascii_case("WindowsApps"))
    {
        return Kind::Store;
    }
    let installed = cfg!(windows)
        && exe
            .parent()
            .is_some_and(|dir| dir.join("Desinstaller.exe").exists());
    if installed {
        Kind::Installed
    } else {
        Kind::Manual
    }
}

/// Découpe « 0.10.2 » (ou « v0.10.2 », « 0.10.2-beta ») en nombres.
fn parse(version: &str) -> Option<[u64; 3]> {
    let core = version.trim().trim_start_matches('v');
    let core = core.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let mut out = [0u64; 3];
    for slot in &mut out {
        *slot = parts.next()?.parse().ok()?;
    }
    parts.next().is_none().then_some(out)
}

/// Vrai si `candidate` est une version plus récente que `current`.
pub fn newer(current: &str, candidate: &str) -> bool {
    match (parse(current), parse(candidate)) {
        (Some(a), Some(b)) => b > a,
        _ => false,
    }
}

/// Adresse interrogée. En développement, un faux GitHub peut la remplacer.
fn latest() -> String {
    #[cfg(debug_assertions)]
    if let Ok(url) = std::env::var("ZOGMATE_UPDATE_URL") {
        return url;
    }
    LATEST.to_string()
}

fn trusted(url: &str) -> bool {
    #[cfg(debug_assertions)]
    if std::env::var_os("ZOGMATE_UPDATE_URL").is_some() {
        return url.starts_with("http://127.0.0.1:");
    }
    url.starts_with(DOWNLOAD_PREFIX)
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_recv_response(Some(Duration::from_secs(20)))
        .user_agent(concat!("Zogmate/", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

/// Lit la réponse de GitHub. Séparé du réseau pour être testé.
fn read_release(json: &str, current: &str) -> Result<Option<Release>> {
    let value: serde_json::Value =
        serde_json::from_str(json).context("réponse de GitHub illisible")?;
    if value["draft"].as_bool().unwrap_or(false) || value["prerelease"].as_bool().unwrap_or(false) {
        return Ok(None);
    }
    let tag = value["tag_name"]
        .as_str()
        .context("réponse de GitHub illisible")?;
    if !newer(current, tag) {
        return Ok(None);
    }
    let mut release = Release {
        version: tag.trim_start_matches('v').to_string(),
        page: RELEASES_PAGE.to_string(),
        installer: None,
        size: 0,
        sha256: None,
    };
    for asset in value["assets"].as_array().into_iter().flatten() {
        let url = asset["browser_download_url"].as_str().unwrap_or_default();
        if asset["name"].as_str() == Some(INSTALLER_NAME) && trusted(url) {
            release.installer = Some(url.to_string());
            release.size = asset["size"].as_u64().unwrap_or(0);
            release.sha256 = asset["digest"]
                .as_str()
                .and_then(|d| d.strip_prefix("sha256:"))
                .map(str::to_ascii_lowercase);
        }
    }
    Ok(Some(release))
}

/// Demande à GitHub s'il existe une version plus récente.
pub fn check() -> Result<Option<Release>> {
    let body = ask(&latest(), &RETRY_AFTER)?;
    read_release(&body, CURRENT)
}

/// Interroge GitHub. Une erreur 5xx vient de ses serveurs et passe souvent
/// toute seule : on redemande après chaque attente de `pauses`.
fn ask(url: &str, pauses: &[Duration]) -> Result<String> {
    let mut pauses = pauses.iter();
    loop {
        let answer = agent()
            .get(url)
            .header("Accept", "application/vnd.github+json")
            .call();
        match answer {
            Err(ureq::Error::StatusCode(code @ 500..=599)) => {
                tracing::warn!("mises à jour : GitHub répond {code}");
                match pauses.next() {
                    Some(pause) => std::thread::sleep(*pause),
                    None => bail!("GitHub a un souci passager, réessaie dans quelques minutes"),
                }
            }
            answer => {
                return answer
                    .context("vérification des mises à jour impossible")?
                    .body_mut()
                    .read_to_string()
                    .context("vérification des mises à jour impossible");
            }
        }
    }
}

/// Télécharge l'installeur dans le dossier temporaire. `progress` reçoit le
/// nombre d'octets reçus. `rate` dit à quelle allure, en octets par seconde
/// (zéro : aussi vite que possible), et peut changer d'avis en route.
pub fn download(
    release: &Release,
    rate: impl Fn() -> u64,
    progress: impl Fn(u64),
) -> Result<PathBuf> {
    let url = release
        .installer
        .as_deref()
        .context("cette version n'a pas d'installeur")?;
    if !trusted(url) {
        bail!("adresse de téléchargement inattendue");
    }
    let mut response = agent()
        .get(url)
        .config()
        .timeout_recv_body(Some(Duration::from_secs(2 * 3600)))
        .build()
        .call()
        .context("téléchargement de la mise à jour impossible")?;
    let path = std::env::temp_dir().join(format!("Zogmate-Setup-{}.exe", release.version));
    let mut file = std::fs::File::create(&path).context("écriture de la mise à jour impossible")?;
    let mut reader = response.body_mut().as_reader();
    let mut buffer = vec![0u8; 64 * 1024];
    let mut received = 0u64;
    let mut brake = Brake::default();
    let mut hash = Sha256::new();
    loop {
        // Petit morceau par petit morceau : une allure douce reste régulière.
        let size = if rate() == 0 { 64 * 1024 } else { 8 * 1024 };
        let n = reader
            .read(&mut buffer[..size])
            .context("téléchargement de la mise à jour interrompu")?;
        if n == 0 {
            break;
        }
        received += n as u64;
        traffic::received(Use::Update, n);
        if received > MAX_SIZE {
            bail!("mise à jour trop volumineuse");
        }
        hash.update(&buffer[..n]);
        file.write_all(&buffer[..n])
            .context("écriture de la mise à jour impossible")?;
        progress(received);
        std::thread::sleep(brake.wait(n, rate()));
    }
    file.flush().ok();
    if release.size > 0 && received != release.size {
        bail!("téléchargement de la mise à jour incomplet");
    }
    if let Some(expected) = &release.sha256 {
        let found: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
        if found != *expected {
            let _ = std::fs::remove_file(&path);
            bail!("fichier de mise à jour abîmé");
        }
    }
    Ok(path)
}

/// Lance l'installeur en mode silencieux : il attend que l'application se
/// ferme, la remplace puis la relance. Il s'installe dans le dossier de
/// l'utilisateur, Windows ne demande donc rien. L'appelant doit
/// fermer l'application juste après.
#[cfg(windows)]
pub fn launch_installer(path: &std::path::Path) -> Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let wide = |s: &std::ffi::OsStr| -> Vec<u16> { s.encode_wide().chain(Some(0)).collect() };
    let file = wide(path.as_os_str());
    let verb = wide("open".as_ref());
    let args = wide("/S /RELANCER".as_ref());
    // SAFETY: chaînes UTF-16 terminées par zéro, valides pendant l'appel.
    let code = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            args.as_ptr(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    // D'après la documentation, une valeur supérieure à 32 signale un succès.
    if code as usize > 32 {
        Ok(())
    } else {
        bail!("lancement de la mise à jour refusé")
    }
}

#[cfg(not(windows))]
pub fn launch_installer(_path: &std::path::Path) -> Result<()> {
    bail!("mise à jour automatique disponible sous Windows uniquement")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_by_number() {
        assert!(newer("0.8.0", "0.9.0"));
        assert!(newer("0.9.0", "v0.10.0"));
        assert!(newer("0.8.0", "0.8.1"));
        assert!(newer("0.8.9", "1.0.0"));
        assert!(!newer("0.8.0", "0.8.0"));
        assert!(!newer("0.8.0", "v0.7.9"));
        assert!(!newer("0.8.0", "n'importe quoi"));
        assert!(!newer("0.8.0", "0.9"));
    }

    #[test]
    fn reads_a_github_release() {
        let json = r#"{"tag_name":"v0.9.0","draft":false,"prerelease":false,"assets":[
            {"name":"zogmate-server-linux-x86_64.tar.gz","size":1,"browser_download_url":"https://github.com/tpodgro/zogmate/releases/download/v0.9.0/zogmate-server-linux-x86_64.tar.gz"},
            {"name":"Zogmate-Setup.exe","size":7800000,"digest":"sha256:ABCD","browser_download_url":"https://github.com/tpodgro/zogmate/releases/download/v0.9.0/Zogmate-Setup.exe"}]}"#;
        let release = read_release(json, "0.8.0").unwrap().unwrap();
        assert_eq!(release.version, "0.9.0");
        assert_eq!(release.size, 7_800_000);
        assert_eq!(release.sha256.as_deref(), Some("abcd"));
        assert!(
            release
                .installer
                .unwrap()
                .ends_with("/v0.9.0/Zogmate-Setup.exe")
        );
        // Déjà à jour, ou version d'essai : rien à proposer.
        assert!(read_release(json, "0.9.0").unwrap().is_none());
        let beta = json.replace(r#""prerelease":false"#, r#""prerelease":true"#);
        assert!(read_release(&beta, "0.8.0").unwrap().is_none());
    }

    /// Faux GitHub : une réponse par code, puis plus rien. Renvoie le résultat
    /// et le nombre de demandes reçues.
    fn ask_fake(codes: &'static [u16]) -> (Result<String>, usize) {
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", server.local_addr().unwrap());
        let served = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let count = served.clone();
        std::thread::spawn(move || {
            for code in codes {
                let (mut stream, _) = server.accept().unwrap();
                count.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                let mut request = Vec::new();
                let mut buffer = [0u8; 1024];
                while !request.ends_with(b"\r\n\r\n") {
                    let n = stream.read(&mut buffer).unwrap();
                    request.extend_from_slice(&buffer[..n]);
                }
                write!(
                    stream,
                    "HTTP/1.1 {code} X\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok"
                )
                .unwrap();
            }
        });
        let result = ask(&url, &[Duration::ZERO; 2]);
        (result, served.load(std::sync::atomic::Ordering::SeqCst))
    }

    #[test]
    fn asks_again_when_github_stumbles() {
        let (result, served) = ask_fake(&[504, 502, 200]);
        assert_eq!(result.unwrap(), "ok");
        assert_eq!(served, 3);
    }

    #[test]
    fn a_lasting_outage_is_told_plainly() {
        let (result, served) = ask_fake(&[504, 504, 504]);
        assert_eq!(
            result.unwrap_err().to_string(),
            "GitHub a un souci passager, réessaie dans quelques minutes"
        );
        assert_eq!(served, 3);
    }

    #[test]
    fn other_errors_are_not_retried() {
        let (result, served) = ask_fake(&[404]);
        assert!(result.is_err());
        assert_eq!(served, 1);
    }

    #[test]
    fn refuses_an_installer_from_elsewhere() {
        let json = r#"{"tag_name":"v0.9.0","assets":[
            {"name":"Zogmate-Setup.exe","size":5,"browser_download_url":"https://exemple.org/Zogmate-Setup.exe"}]}"#;
        let release = read_release(json, "0.8.0").unwrap().unwrap();
        assert!(release.installer.is_none());
    }
}
