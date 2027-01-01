//! Hébergement d'un serveur directement dans l'application : le serveur
//! tourne dans ce processus, sans terminal ni second programme.

use super::i18n::tr;
use eframe::egui;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use zogmate_server::config::Config;
use zogmate_server::host::Reach;
use zogmate_server::state::Server;

/// Serveur en cours d'exécution.
pub struct HostRun {
    pub server: Arc<Server>,
    pub port: u16,
    pub web_port: Option<u16>,
    /// Accessibilité depuis Internet, connue quelques secondes après le démarrage.
    pub reach: Mutex<Option<Reach>>,
    pub fingerprint: String,
    /// État de la publication dans l'annuaire ; `None` si l'option est désactivée.
    pub published: Option<Arc<Mutex<zogmate_server::names::Published>>>,
}

impl HostRun {
    /// Nom à partager à la place de l'adresse IP, s'il est annoncé. Il suit
    /// les renommages.
    pub fn share_name(&self) -> Option<String> {
        self.published.as_ref()?;
        let name = self.server.settings().name;
        Some(zogmate_server::names::share_name(&name, &self.fingerprint))
    }
}

/// L'adresse `Nom#CODE` d'un serveur, avec le nom qu'il porte aujourd'hui.
/// Une autre adresse reste telle quelle.
pub fn renamed(address: &str, name: &str, fingerprint: &str) -> String {
    use zogmate_server::names;
    if names::parse_code(address) == Some(names::code_of(fingerprint)) {
        names::share_name(name, fingerprint)
    } else {
        address.into()
    }
}

#[derive(Clone)]
pub enum HostState {
    Stopped,
    Starting,
    Running(Arc<HostRun>),
    Failed(String),
}

pub struct Hosting {
    state: Arc<Mutex<HostState>>,
    stop: Option<tokio::sync::oneshot::Sender<()>>,
    thread: Option<std::thread::JoinHandle<()>>,
    pub cfg: Config,
    pub cfg_path: PathBuf,
    /// Dossier du serveur (configuration et données).
    dir: PathBuf,
    /// Journal d'activité affiché dans l'onglet (heure, texte).
    pub journal: Vec<(String, String)>,
    known: Vec<(String, String)>,
}

/// Adresse locale d'un serveur hébergé sur ce port.
pub fn local_address(port: u16) -> String {
    if port == zogmate_proto::DEFAULT_PORT {
        "127.0.0.1".into()
    } else {
        format!("127.0.0.1:{port}")
    }
}

fn clock() -> String {
    chrono::Local::now().format("%H:%M").to_string()
}

/// Fichier de configuration d'un serveur hébergé, dans son dossier.
const CONFIG_FILE: &str = "zogmate-server.toml";

/// Numéro d'un dossier de serveur hébergé : « serveur » (1), « serveur-2 »…
fn dir_number(name: &str) -> Option<u32> {
    if name == "serveur" {
        return Some(1);
    }
    name.strip_prefix("serveur-")?
        .parse()
        .ok()
        .filter(|n| *n > 1)
}

fn dir_for(number: u32) -> PathBuf {
    let base = zogmate_client::net::config_dir();
    if number <= 1 {
        base.join("serveur")
    } else {
        base.join(format!("serveur-{number}"))
    }
}

fn default_name(nickname: &str) -> String {
    match nickname.trim() {
        "" => tr("Mon serveur").into(),
        nick => tf!("Serveur de {}", nick),
    }
}

/// À quoi va servir un nouveau serveur : ses canaux de départ en dépendent.
#[derive(Clone, Copy, PartialEq, Default)]
pub enum Kind {
    #[default]
    Friends,
    Teams,
    Community,
}

impl Kind {
    pub const ALL: [Self; 3] = [Self::Friends, Self::Teams, Self::Community];

    /// (nom, sous quel canal, textuel).
    fn plan(self) -> &'static [(&'static str, Option<&'static str>, bool)] {
        match self {
            Self::Friends => &[
                ("Accueil", None, false),
                ("Jeux", None, false),
                ("clips", None, true),
                ("AFK", None, false),
            ],
            Self::Teams => &[
                ("Accueil", None, false),
                ("Escouade 1", None, false),
                ("Escouade 2", None, false),
                ("Escouade 3", None, false),
                ("stratégie", None, true),
                ("AFK", None, false),
            ],
            Self::Community => &[
                ("Accueil", None, false),
                ("annonces", None, true),
                ("Jeux", None, false),
                ("Salon 1", Some("Jeux"), false),
                ("Salon 2", Some("Jeux"), false),
                ("Discussion", None, false),
                ("AFK", None, false),
            ],
        }
    }

    pub fn channels(self) -> Vec<zogmate_server::config::ChannelConfig> {
        let name = crate::i18n::td;
        self.plan()
            .iter()
            .map(|(n, parent, text)| {
                let parent = parent.map(name);
                let mut c = zogmate_server::config::ChannelConfig::new(&name(n), parent.as_deref());
                c.text_only = *text;
                c
            })
            .collect()
    }
}

impl Hosting {
    /// Un serveur qui n'a encore jamais été enregistré.
    pub fn is_draft(&self) -> bool {
        !self.cfg_path.exists()
    }

    /// Les serveurs hébergés sur ce PC, chacun dans son dossier. Sans aucun
    /// serveur, un brouillon (enregistré au premier démarrage).
    pub fn load_all(nickname: &str) -> Vec<Hosting> {
        let mut found: Vec<(u32, PathBuf)> = std::fs::read_dir(zogmate_client::net::config_dir())
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                let n = dir_number(&e.file_name().to_string_lossy())?;
                let path = e.path();
                path.join(CONFIG_FILE).is_file().then_some((n, path))
            })
            .collect();
        found.sort();
        let mut all: Vec<Hosting> = found
            .into_iter()
            .map(|(_, dir)| Self::open(dir, nickname))
            .collect();
        if all.is_empty() {
            all.push(Self::fresh(nickname));
        }
        all
    }

    /// Premier serveur, pas encore enregistré.
    pub fn fresh(nickname: &str) -> Self {
        Self::draft(dir_for(1), nickname, zogmate_proto::DEFAULT_PORT, 1)
    }

    /// Un nouveau serveur, à côté des autres : dossier, port et nom libres.
    pub fn create(existing: &[Hosting], nickname: &str) -> Hosting {
        let number = existing.iter().map(|h| h.number()).max().unwrap_or(0) + 1;
        let used: Vec<u16> = existing.iter().map(|h| h.cfg.bind.port()).collect();
        let port = (zogmate_proto::DEFAULT_PORT..u16::MAX)
            .find(|p| !used.contains(p))
            .unwrap_or(zogmate_proto::DEFAULT_PORT);
        let mut h = Self::draft(dir_for(number), nickname, port, existing.len() + 1);
        h.save_config();
        h
    }

    fn open(dir: PathBuf, nickname: &str) -> Self {
        let cfg = Config::load_or_create(&dir.join(CONFIG_FILE)).unwrap_or_default();
        let mut h = Self::draft(dir, nickname, cfg.bind.port(), 1);
        h.cfg = cfg;
        h
    }

    /// Serveur pas encore enregistré : canaux de départ dans la langue de
    /// l'interface.
    fn draft(dir: PathBuf, nickname: &str, port: u16, rank: usize) -> Self {
        let mut name = default_name(nickname);
        if rank > 1 {
            name = format!("{name} {rank}");
        }
        let mut cfg = Config {
            name,
            motd: tr("Bienvenue !").into(),
            ..Config::default()
        };
        cfg.bind.set_port(port);
        for channel in &mut cfg.channels {
            channel.name = crate::i18n::td(&channel.name);
            channel.parent = channel.parent.as_deref().map(crate::i18n::td);
        }
        Self {
            state: Arc::new(Mutex::new(HostState::Stopped)),
            stop: None,
            thread: None,
            cfg,
            cfg_path: dir.join(CONFIG_FILE),
            dir,
            journal: Vec::new(),
            known: Vec::new(),
        }
    }

    /// Au premier lancement, le brouillon est créé avant que le pseudo ne soit
    /// choisi : il le prend ensuite.
    pub fn rename_draft(&mut self, nickname: &str) {
        if !self.cfg_path.exists() {
            self.cfg.name = default_name(nickname);
        }
    }

    fn number(&self) -> u32 {
        self.dir
            .file_name()
            .and_then(|n| dir_number(&n.to_string_lossy()))
            .unwrap_or(1)
    }

    /// Arrête le serveur puis efface son dossier : configuration, identité,
    /// historique et fichiers.
    pub fn delete(mut self) -> std::io::Result<()> {
        self.shutdown();
        // Seulement un dossier de serveur hébergé, jamais autre chose.
        let ours = self
            .dir
            .file_name()
            .is_some_and(|n| dir_number(&n.to_string_lossy()).is_some());
        if ours && self.dir.exists() {
            std::fs::remove_dir_all(&self.dir)?;
        }
        Ok(())
    }

    /// Attend la fin du serveur (et la fermeture du port sur la box).
    fn shutdown(&mut self) {
        if let Some(tx) = self.stop.take() {
            let _ = tx.send(());
        }
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }

    pub fn state(&self) -> HostState {
        self.state
            .lock()
            .map(|s| s.clone())
            .unwrap_or(HostState::Stopped)
    }

    pub fn running(&self) -> Option<Arc<HostRun>> {
        match self.state() {
            HostState::Running(r) => Some(r),
            _ => None,
        }
    }

    pub fn active(&self) -> bool {
        matches!(self.state(), HostState::Starting | HostState::Running(_))
    }

    /// Adresse pour s'y connecter depuis ce PC.
    pub fn local_address(&self) -> String {
        local_address(self.cfg.bind.port())
    }

    pub fn log(&mut self, text: impl Into<String>) {
        self.journal.push((clock(), text.into()));
        if self.journal.len() > 200 {
            self.journal.remove(0);
        }
    }

    pub fn save_config(&mut self) {
        if let Err(e) = self.cfg.save(&self.cfg_path) {
            self.log(tf!("Configuration non enregistrée : {}", format!("{e:#}")));
        }
    }

    /// Démarre le serveur. `owner` (identité, pseudo) devient administrateur.
    pub fn start(&mut self, owner: (String, String), repaint: egui::Context) {
        if self.active() {
            return;
        }
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        self.save_config();
        self.known.clear();
        self.log(tr("Démarrage du serveur…"));
        let cfg = self.cfg.clone();
        let data_dir = cfg.data_path(&self.cfg_path);
        let state = self.state.clone();
        let (stop_tx, stop_rx) = tokio::sync::oneshot::channel::<()>();
        self.stop = Some(stop_tx);
        let set = move |state: &Arc<Mutex<HostState>>, s: HostState| {
            if let Ok(mut g) = state.lock() {
                *g = s;
            }
        };
        set(&state, HostState::Starting);
        self.thread = Some(std::thread::spawn(move || {
            let rt = match tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build()
            {
                Ok(rt) => rt,
                Err(e) => {
                    set(&state, HostState::Failed(format!("{e}")));
                    return;
                }
            };
            let failed = rt.block_on(async {
                let running = match zogmate_server::start(&cfg, &data_dir) {
                    Ok(r) => r,
                    Err(e) => {
                        set(&state, HostState::Failed(format!("{e:#}")));
                        return true;
                    }
                };
                // Le formulaire d'hébergement fait foi pour ces trois réglages.
                let mut s = running.server.settings();
                s.name = cfg.name.clone();
                s.password = cfg.password.clone();
                s.max_clients = cfg.max_clients;
                if s != running.server.settings() {
                    running.server.apply_settings(s);
                }
                running.server.set_owner(&owner.0, &owner.1);
                let run = Arc::new(HostRun {
                    server: running.server.clone(),
                    port: running.addr.port(),
                    web_port: running.web_port,
                    reach: Mutex::new(None),
                    fingerprint: running.fingerprint.clone(),
                    published: zogmate_server::host::announce(&cfg, &running)
                        .map(|(_, status)| status),
                });
                zogmate_server::badge::start(&cfg, &running, &data_dir, false);
                zogmate_server::census::start(&cfg, zogmate_server::census::Place::Pc);
                set(&state, HostState::Running(run.clone()));
                repaint.request_repaint();
                let reach = zogmate_server::host::open(&cfg, &running, true).await;
                if let Ok(mut g) = run.reach.lock() {
                    *g = Some(reach.clone());
                }
                repaint.request_repaint();
                let _ = stop_rx.await;
                zogmate_server::host::close(&running, &reach).await;
                false
            });
            // Les tâches de fond (renouvellement du port) s'arrêtent avec le runtime.
            rt.shutdown_timeout(std::time::Duration::from_millis(500));
            // Un échec reste affiché : sans lui, on ne verrait que « Arrêté ».
            if !failed {
                set(&state, HostState::Stopped);
            }
            repaint.request_repaint();
        }));
    }

    pub fn stop(&mut self) {
        if let Some(tx) = self.stop.take() {
            let _ = tx.send(());
            self.log(tr("Serveur arrêté."));
        }
        if matches!(self.state(), HostState::Failed(_))
            && let Ok(mut g) = self.state.lock()
        {
            *g = HostState::Stopped;
        }
    }

    /// Met à jour le journal (arrivées, départs) et reprend les réglages
    /// modifiés à chaud par un administrateur. À appeler régulièrement.
    pub fn poll(&mut self) {
        let Some(run) = self.running() else { return };
        let mut now: Vec<(String, String)> = run
            .server
            .snapshot()
            .into_iter()
            .map(|(c, _)| (c.identity, c.nickname))
            .collect();
        now.sort();
        let joined: Vec<String> = now
            .iter()
            .filter(|c| !self.known.contains(c))
            .map(|c| c.1.clone())
            .collect();
        let left: Vec<String> = self
            .known
            .iter()
            .filter(|c| !now.contains(c))
            .map(|c| c.1.clone())
            .collect();
        for n in joined {
            self.log(tf!("{} s'est connecté", n));
        }
        for n in left {
            self.log(tf!("{} s'est déconnecté", n));
        }
        self.known = now;
        let s = run.server.settings();
        if s.name != self.cfg.name
            || s.password != self.cfg.password
            || s.max_clients != self.cfg.max_clients
        {
            self.cfg.name = s.name;
            self.cfg.password = s.password;
            self.cfg.max_clients = s.max_clients;
            self.save_config();
        }
        let alias = run.server.alias();
        if alias.able && alias.name != zogmate_server::badge::asked(&self.cfg) {
            self.cfg.alias = alias.name;
            self.save_config();
        }
    }
}

impl Drop for Hosting {
    fn drop(&mut self) {
        // Retire la redirection de port avant de quitter.
        self.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shared_name_follows_a_rename() {
        let dir = std::env::temp_dir().join(format!("zogmate-renomme-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let cfg = Config {
            name: "Les Potes".into(),
            bind: "127.0.0.1:0".parse().unwrap(),
            upnp: false,
            ..Default::default()
        };
        let rt = tokio::runtime::Runtime::new().unwrap();
        let running = rt
            .block_on(async { zogmate_server::start(&cfg, &dir) })
            .unwrap();
        let code = zogmate_server::names::code_of(&running.fingerprint);
        let mut run = HostRun {
            server: running.server.clone(),
            port: running.addr.port(),
            web_port: None,
            reach: Mutex::new(None),
            fingerprint: running.fingerprint.clone(),
            published: Some(Default::default()),
        };
        let before = run.share_name().unwrap();
        assert_eq!(before, format!("Les-Potes#{code}"));

        let mut s = run.server.settings();
        s.name = "La Bande".into();
        run.server.apply_settings(s);
        let after = format!("La-Bande#{code}");
        assert_eq!(run.share_name().unwrap(), after);

        // Chez un membre entré avec l'ancien nom.
        let fp = &running.fingerprint;
        assert_eq!(renamed(&before, "La Bande", fp), after);
        assert_eq!(
            renamed("zogmate.com:9988", "La Bande", fp),
            "zogmate.com:9988"
        );
        assert_eq!(renamed("AMI#0123456789", "La Bande", fp), "AMI#0123456789");

        // Annonce désactivée : pas de nom à partager.
        run.published = None;
        assert_eq!(run.share_name(), None);
        drop(rt);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
