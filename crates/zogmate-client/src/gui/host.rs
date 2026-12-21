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
    /// Nom à partager à la place de l'adresse IP, et état de sa publication.
    pub name: Option<(String, Arc<Mutex<zogmate_server::names::Published>>)>,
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
    /// Journal d'activité affiché dans l'onglet (heure, texte).
    pub journal: Vec<(String, String)>,
    known: Vec<(String, String)>,
}

fn clock() -> String {
    chrono::Local::now().format("%H:%M").to_string()
}

impl Hosting {
    pub fn new(nickname: &str) -> Self {
        let cfg_path = zogmate_client::net::config_dir()
            .join("serveur")
            .join("zogmate-server.toml");
        let cfg = if cfg_path.exists() {
            Config::load_or_create(&cfg_path).unwrap_or_default()
        } else {
            // Premier serveur : canaux de départ dans la langue de l'interface.
            let mut cfg = Config {
                name: tf!("Serveur de {}", nickname.trim()),
                motd: tr("Bienvenue !").into(),
                ..Config::default()
            };
            for channel in &mut cfg.channels {
                channel.name = crate::i18n::td(&channel.name);
                channel.parent = channel.parent.as_deref().map(crate::i18n::td);
            }
            cfg
        };
        Self {
            state: Arc::new(Mutex::new(HostState::Stopped)),
            stop: None,
            thread: None,
            cfg,
            cfg_path,
            journal: Vec::new(),
            known: Vec::new(),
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
        let port = self.cfg.bind.port();
        if port == zogmate_proto::DEFAULT_PORT {
            "127.0.0.1".into()
        } else {
            format!("127.0.0.1:{port}")
        }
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
            rt.block_on(async {
                let running = match zogmate_server::start(&cfg, &data_dir) {
                    Ok(r) => r,
                    Err(e) => {
                        set(&state, HostState::Failed(format!("{e:#}")));
                        repaint.request_repaint();
                        return;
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
                    name: zogmate_server::host::announce(&cfg, &running),
                });
                set(&state, HostState::Running(run.clone()));
                repaint.request_repaint();
                let reach = zogmate_server::host::open(&cfg, &running, true).await;
                if let Ok(mut g) = run.reach.lock() {
                    *g = Some(reach.clone());
                }
                repaint.request_repaint();
                let _ = stop_rx.await;
                zogmate_server::host::close(&running, &reach).await;
            });
            // Les tâches de fond (renouvellement du port) s'arrêtent avec le runtime.
            rt.shutdown_timeout(std::time::Duration::from_millis(500));
            set(&state, HostState::Stopped);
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
    }
}

impl Drop for Hosting {
    fn drop(&mut self) {
        // Retire la redirection de port avant de quitter.
        if let Some(tx) = self.stop.take() {
            let _ = tx.send(());
        }
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}
