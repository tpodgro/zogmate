//! Le solde qui se met à jour en direct : un vrai registre, et l'écoute de
//! l'application.

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use zogmate_client::{follow::Follow, net};
use zogmate_registre::http::{self, Admin, Answer, Service, order};
use zogmate_registre::ledger::Ledger;
use zogmate_registre::rules::Catalogue;
use zogmate_registre::signed::{Action, Request, Seal};

struct Registry {
    at: SocketAddr,
    service: Arc<Service>,
    home: PathBuf,
    _runtime: tokio::runtime::Runtime,
}

impl Registry {
    fn new() -> Self {
        let home = std::env::temp_dir().join(zogmate_registre::random_code(20));
        std::fs::create_dir_all(&home).unwrap();
        let ledger = Ledger::open(&home.join("journal"), Catalogue::builtin()).unwrap();
        let seal = Seal::load_or_generate(&home).unwrap();
        let service = Arc::new(Service::new(ledger, seal, "cle".into()));
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let listener = runtime
            .block_on(tokio::net::TcpListener::bind("127.0.0.1:0"))
            .unwrap();
        let at = listener.local_addr().unwrap();
        runtime.spawn(http::serve(listener, service.clone()));
        Self {
            at,
            service,
            home,
            _runtime: runtime,
        }
    }

    /// Le dossier d'une personne, et son identité.
    fn person(&self, name: &str) -> (PathBuf, String) {
        let home = self.home.join(name);
        let (cert, _) = net::load_or_create_identity(&home).unwrap();
        self.ask(&home, Action::Open);
        (home, zogmate_proto::identity_of(cert.as_ref()))
    }

    fn ask(&self, home: &Path, action: Action) -> Answer {
        let (cert, key) = net::load_or_create_identity(home).unwrap();
        let now = zogmate_registre::now();
        let request = Request::sign(cert.as_ref(), key.secret_der(), now, action).unwrap();
        let body = serde_json::to_vec(&request).unwrap();
        let (status, answer) = self.service.ask(&body, self.at.ip(), now);
        assert_eq!(status, 200, "{answer}");
        serde_json::from_value(answer).unwrap()
    }

    fn follow(&self, home: &Path) -> Follow {
        let url = format!("http://{}/sparks/v1", self.at);
        let line = Follow::start(&url, home.to_path_buf(), || {});
        assert!(heard(&line, 5_000), "la connexion ne s'ouvre pas");
        line
    }

    fn add(&self, id: &str, change: i64) {
        let id = id.to_string();
        let note = String::new();
        let (status, _) = order(self.at, "cle", &Admin::Adjust { id, change, note }).unwrap();
        assert_eq!(status, 200);
    }
}

impl Drop for Registry {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.home);
    }
}

fn heard(line: &Follow, ms: u64) -> bool {
    let end = Instant::now() + Duration::from_millis(ms);
    while Instant::now() < end {
        if line.changed() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    false
}

#[test]
fn sparks_added_by_the_admin_arrive_at_once() {
    let r = Registry::new();
    let (tim, tim_id) = r.person("tim");
    let (eve, _) = r.person("eve");
    let (first, second, other) = (r.follow(&tim), r.follow(&tim), r.follow(&eve));

    r.add(&tim_id, 1_000);
    // Sur tous ses appareils, et chez personne d'autre.
    assert!(heard(&first, 2_000) && heard(&second, 2_000));
    assert!(!heard(&other, 300));
    assert_eq!(r.ask(&tim, Action::Open).state.balance, 1_000);
    // Redemander son solde ne change rien : pas de boucle.
    assert!(!heard(&first, 300));
}

#[test]
fn a_given_item_warns_only_its_owner() {
    let r = Registry::new();
    let (tim, _) = r.person("tim");
    let (eve, eve_id) = r.person("eve");
    let (his, hers) = (r.follow(&tim), r.follow(&eve));
    let item = (zogmate_proto::voices::FAMILY, 1);
    let give = Admin::Give { id: eve_id, item };
    assert_eq!(order(r.at, "cle", &give).unwrap().0, 200);
    assert!(heard(&hers, 2_000) && !heard(&his, 200));
}

#[test]
fn an_erased_account_is_no_longer_followed() {
    let r = Registry::new();
    let (tim, _) = r.person("tim");
    let line = r.follow(&tim);
    r.ask(&tim, Action::Erase);
    // La connexion se ferme, et rien ne rouvre le compte.
    assert!(!heard(&line, 500));
    let (cert, _) = net::load_or_create_identity(&tim).unwrap();
    let find = Admin::Find(zogmate_proto::identity_of(cert.as_ref()));
    let (_, found) = order(r.at, "cle", &find).unwrap();
    assert_eq!(found.as_array().map(Vec::len), Some(0), "{found}");
}
