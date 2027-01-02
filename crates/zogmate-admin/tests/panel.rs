//! Le panel devant un vrai registre : qui peut faire quoi.

use std::io::{Read, Write};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::net::TcpListener;
use zogmate_admin::access::Access;
use zogmate_admin::panel::{Panel, Settings};
use zogmate_registre::http::{self, Service};
use zogmate_registre::ledger::Ledger;
use zogmate_registre::rules::{Catalogue, Topic};
use zogmate_registre::signed::{Action, Seal};

const ORIGIN: &str = "https://admin.exemple.org";
const SAME: &str = "Origin: https://admin.exemple.org\r\n";

struct Site {
    registre: std::net::SocketAddr,
    dir: PathBuf,
    at: SocketAddr,
    access: Access,
    key: String,
    runtime: tokio::runtime::Runtime,
}

impl Drop for Site {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn site(registre_key: &str) -> Site {
    let dir = std::env::temp_dir().join(zogmate_registre::random_code(20));
    std::fs::create_dir_all(&dir).unwrap();
    let mut ledger = Ledger::open(&dir.join("comptes.jsonl"), Catalogue::builtin()).unwrap();
    ledger
        .act("ab12", Action::Open, zogmate_registre::now())
        .unwrap();
    let feedback = Action::Feedback {
        topic: Topic::Idea,
        text: "Un thème violet".into(),
        version: "0.30.0".into(),
        name: "Zoé".into(),
        picture: Some(zogmate_registre::feedback::pack(b"\xFF\xD8\xFFcapture")),
    };
    ledger
        .act("ab12", feedback, zogmate_registre::now())
        .unwrap();
    let seal = Seal::load_or_generate(&dir).unwrap();
    let service = Arc::new(Service::new(ledger, seal, "bonne".into()));
    let (access, key) = Access::generate();
    access.save(&dir).unwrap();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let listen = || {
        let listener = runtime.block_on(TcpListener::bind("127.0.0.1:0")).unwrap();
        (listener.local_addr().unwrap(), listener)
    };
    let (registre, listener) = listen();
    runtime.spawn(http::serve(listener, service));
    let panel = Panel::new(Settings {
        dir: dir.clone(),
        origin: ORIGIN.into(),
        registre,
        registre_key: registre_key.into(),
        services: vec![("Registre".into(), registre.port())],
        offers: dir.join("offrir.sock"),
    });
    let panel = Arc::new(panel.unwrap());
    let (at, listener) = listen();
    runtime.spawn(http::listen(listener, move |r, peer| {
        panel.clone().handle(r, peer)
    }));
    Site {
        registre,
        dir,
        at,
        access,
        key,
        runtime,
    }
}

impl Site {
    fn send(&self, first: &str, headers: &str, body: &str) -> (u16, String) {
        let mut stream = std::net::TcpStream::connect(self.at).unwrap();
        let host = if headers.contains("Host:") {
            ""
        } else {
            "Host: admin.exemple.org\r\n"
        };
        write!(
            stream,
            "{first} HTTP/1.1\r\n{host}{headers}Content-Length: {}\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).unwrap();
        (answer[9..12].parse().unwrap(), answer)
    }

    fn enter(&self) -> String {
        let code = self.access.code_at(zogmate_registre::now());
        let body = format!(r#"{{"key":"{}","code":"{code}"}}"#, self.key);
        let (status, answer) = self.send("POST /api/entrer", SAME, &body);
        assert_eq!(status, 200, "{answer}");
        let cookie = answer
            .lines()
            .find_map(|l| l.strip_prefix("Set-Cookie: "))
            .unwrap();
        for word in ["__Host-", "Secure", "HttpOnly", "SameSite=Strict", "Path=/"] {
            assert!(cookie.contains(word), "{word}");
        }
        format!("{SAME}Cookie: {}\r\n", cookie.split(';').next().unwrap())
    }

    fn order(&self, headers: &str, body: &str) -> (u16, String) {
        self.send("POST /api/registre", headers, body)
    }
}

#[test]
fn nothing_works_from_outside() {
    let s = site("bonne");
    let (status, page) = s.send("GET /", "", "");
    assert_eq!(status, 200);
    assert!(page.contains("default-src 'none'") && page.contains("nosniff"));
    assert_eq!(s.send("GET /acces.json", "", "").0, 404);
    assert_eq!(s.send("GET /../acces.json", "", "").0, 404);
    assert_eq!(s.send("GET /", "Host: autre.exemple.org\r\n", "").0, 421);
    for path in [
        "registre",
        "securite",
        "historique",
        "services",
        "offerts",
        "offerts/accepter",
        "confirmer",
        "courrier",
        "courrier/lire",
        "courrier/piece",
        "courrier/ranger",
        "courrier/repondre",
        "sortir",
    ] {
        let path = format!("POST /api/{path}");
        assert_eq!(s.send(&path, SAME, "{}").0, 401, "{path}");
    }
    let signed = s.enter();
    let list = r#""list""#;
    assert_eq!(s.order(&signed, list).0, 200);
    // Même avec le cookie, une autre page ne peut rien demander.
    let elsewhere = signed.replace("admin.exemple", "piege.exemple");
    assert_eq!(s.order(&elsewhere, list).0, 403);
    assert_eq!(s.order(&signed.replace(SAME, ""), list).0, 403);
    assert_eq!(s.send("POST /api/sortir", &signed, "").0, 200);
    assert_eq!(s.order(&signed, list).0, 401);
}

#[test]
fn orders_reach_the_registry_and_the_journal() {
    let s = site("bonne");
    let signed = s.enter();
    let (_, answer) = s.order(
        &signed,
        r#"{"make":{"tier":"vip","uses":1,"until":null,"note":"Tim"}}"#,
    );
    let code = answer.split(r#""code":""#).nth(1).unwrap()[..19].to_string();
    let gift = r#"{"make_gift":{"amount":750,"uses":3,"until":null,"note":"Concours"}}"#;
    assert_eq!(s.order(&signed, gift).0, 200);
    let adjusted = s.order(&signed, r#"{"adjust":{"id":"ab12","change":50,"note":""}}"#);
    assert!(adjusted.1.contains(r#""balance":50"#), "{}", adjusted.1);
    // Refusé par le registre : rien au journal.
    let missing = r#"{"adjust":{"id":"inconnu","change":51,"note":""}}"#;
    assert_eq!(s.order(&signed, missing).0, 422);
    for bad in [
        r#"{"make":{"tier":"admin","uses":2,"until":null,"note":""}}"#,
        r#"{"make":{"tier":"vip","uses":0,"until":null,"note":""}}"#,
        r#"{"make":{"tier":"vip","uses":1,"until":5,"note":""}}"#,
        r#"{"make_gift":{"amount":0,"uses":1,"until":null,"note":""}}"#,
        r#"{"make_gift":{"amount":100001,"uses":1,"until":null,"note":""}}"#,
        r#"{"make_gift":{"amount":5,"uses":0,"until":null,"note":""}}"#,
        r#""inconnu""#,
    ] {
        assert_eq!(s.order(&signed, bad).0, 400, "{bad}");
    }
    let (_, seen) = s.send("POST /api/historique", &signed, "");
    assert!(seen.contains("Code VIP créé") && seen.contains("+50 Sparks"));
    assert!(seen.contains("Code de 750 Sparks créé, 3 utilisation(s) (Concours)"));
    assert!(!seen.contains(&code) && !seen.contains("51 Sparks"));
    assert!(seen.contains(r#""kind":"sparks""#) && !seen.contains("Connexion"));
    let (_, doors) = s.send("POST /api/securite", &signed, "");
    assert!(doors.contains("Connexion depuis") && !doors.contains("Sparks"));
    let (_, services) = s.send("POST /api/services", &signed, "");
    assert!(services.contains(r#""up":true"#));
}

/// Tout ce qui s'offre porte un nom : aucun « n° 33 » dans la liste ni au journal.
#[test]
fn every_item_for_sale_has_a_name() {
    let s = site("bonne");
    let (status, page) = s.send("GET /objets.json", "", "");
    assert_eq!(status, 200);
    let body = page.split_once("\r\n\r\n").unwrap().1;
    let mut all: serde_json::Value = serde_json::from_str(body).unwrap();
    let goods: Vec<((u8, u8), String, String)> =
        serde_json::from_value(all["items"].take()).unwrap();
    let packs: Vec<(String, Vec<(u8, u8)>)> = serde_json::from_value(all["packs"].take()).unwrap();
    // Les packs portent ici le numéro que le registre leur donne.
    for (n, (name, items)) in (1..).zip(&packs) {
        assert_eq!(Catalogue::builtin().pack(n), Some(&items[..]), "{name}");
    }
    for (item, _) in Catalogue::builtin().prices() {
        let found = goods.iter().find(|g| g.0 == item);
        assert!(found.is_some_and(|g| !g.1.is_empty()), "{item:?}");
    }
    let signed = s.enter();
    let give = r#"{"give":{"id":"ab12","item":[0,28]}}"#;
    assert_eq!(s.order(&signed, give).0, 200);
    let (_, seen) = s.send("POST /api/historique", &signed, "");
    assert!(seen.contains("Yeux « Manga » donné"), "{seen}");
    let give = r#"{"give_pack":{"id":"ab12","pack":3}}"#;
    let (status, sheet) = s.order(&signed, give);
    assert!(status == 200 && sheet.contains("[3,16]"), "{sheet}");
    assert_eq!(s.order(&signed, give).0, 422);
    let (_, seen) = s.send("POST /api/historique", &signed, "");
    assert!(seen.contains("Pack « Viking » donné"), "{seen}");
}

#[test]
fn feedbacks_are_read_and_judged() {
    let s = site("bonne");
    assert_eq!(s.order(SAME, r#"{"feedbacks":"new"}"#).0, 401);
    let signed = s.enter();
    let (_, new) = s.order(&signed, r#"{"feedbacks":"new"}"#);
    assert!(new.contains("Un thème violet") && new.contains(r#""counts":{"new":1}"#));
    assert!(new.contains(r#""top":[{"#) && new.contains(r#""sent":1"#));
    // La capture ne voyage que si on la demande.
    assert!(new.contains(r#""picture":true"#) && !new.contains("/9j/"));
    assert_eq!(s.order(SAME, r#"{"picture":1}"#).0, 401);
    let (_, picture) = s.order(&signed, r#"{"picture":1}"#);
    assert!(picture.contains(r#"{"jpeg":"/9j/"#), "{picture}");
    let missing = s.order(&signed, r#"{"picture":9}"#);
    assert!(missing.1.contains("unknown_picture"), "{}", missing.1);
    let (_, judged) = s.order(&signed, r#"{"judge":{"n":1,"status":"accepted"}}"#);
    assert!(judged.contains(r#""paid":50"#), "{judged}");
    let twice = s.order(&signed, r#"{"judge":{"n":1,"status":"accepted"}}"#);
    assert_eq!(twice.0, 400);
    let missing = s.order(&signed, r#"{"judge":{"n":9,"status":"done"}}"#);
    assert!(missing.1.contains("unknown_feedback"), "{}", missing.1);
    let (_, account) = s.order(&signed, r#"{"find":"ab12"}"#);
    assert!(account.contains(r#""balance":50"#), "{account}");
    let (_, seen) = s.send("POST /api/historique", &signed, "");
    assert!(seen.contains("Feedback n° 1 accepté") && !seen.contains("violet"));
}

#[test]
fn a_panel_without_a_mailbox_says_so() {
    let s = site("bonne");
    let signed = s.enter();
    let (status, answer) = s.send("POST /api/courrier", &signed, r#"{"folder":"inbox"}"#);
    assert_eq!(status, 502);
    assert!(answer.contains("no_mail"), "{answer}");
    let empty = r#"{"folder":"inbox","uid":1,"text":" "}"#;
    let (status, answer) = s.send("POST /api/courrier/repondre", &signed, empty);
    assert!(status == 400 && answer.contains("bad_reply"), "{answer}");
}

/// Un faux `zogmate-offrir` : il note ce qu'il reçoit et refuse « pris ».
#[cfg(unix)]
#[test]
fn offered_servers_go_through_their_tool() {
    use std::io::BufRead;
    let s = site("bonne");
    let signed = s.enter();
    let ask = |headers: &str, body: &str| s.send("POST /api/offerts", headers, body);
    let (status, answer) = ask(&signed, r#""list""#);
    assert!(status == 502 && answer.contains("no_offers"), "{answer}");

    let socket = std::os::unix::net::UnixListener::bind(s.dir.join("offrir.sock")).unwrap();
    let tool = std::thread::spawn(move || {
        let mut got = vec![];
        for _ in 0..4 {
            let (mut stream, _) = socket.accept().unwrap();
            let lines = std::io::BufReader::new(&stream).lines();
            let lines: Vec<String> = lines
                .map(Result::unwrap)
                .take_while(|l| !l.is_empty())
                .collect();
            let answer = match lines[0].as_str() {
                "etat" => "potes\tLes potes\t10110\tactive\t8\t12\t1024\t40\nFIN 0\n",
                _ if lines[1] == "pris" => "« pris » existe déjà.\nFIN 1\n",
                _ => "    Clé administrateur : abcdef\nFIN 0\n",
            };
            stream.write_all(answer.as_bytes()).unwrap();
            got.push(lines);
        }
        got
    });
    let (_, list) = ask(&signed, r#""list""#);
    assert!(list.contains(r#""name":"Les potes""#), "{list}");
    let create = |id: &str| {
        format!(
            r#"{{"create":{{"id":"{id}","name":"Les potes","places":8,"file_mb":25,"disk_mb":1024,"rate_mbps":50}}}}"#
        )
    };
    let (_, made) = ask(&signed, &create("potes"));
    assert!(made.contains("abcdef"), "{made}");
    let (status, taken) = ask(&signed, &create("pris"));
    assert!(status == 422 && taken.contains("existe déjà"), "{taken}");
    let more = r#"{"places":{"id":"potes","places":40}}"#;
    assert_eq!(ask(&signed, more).0, 200);
    let got = tool.join().unwrap();
    assert_eq!(got[3], ["places", "potes", "40"]);
    assert_eq!(got[1][..3], ["creer", "potes", "Les potes"]);
    // Un nom sur deux lignes ne part même pas vers l'outil.
    assert_eq!(ask(&signed, r#"{"stop":"potes\nautre"}"#).0, 422);
    assert_eq!(ask(&signed, r#"{"export":"potes"}"#).0, 400);

    let (_, seen) = s.send("POST /api/historique", &signed, "");
    assert!(seen.contains("Serveur offert potes créé") && seen.contains(r#""kind":"servers""#));
    assert!(!seen.contains("abcdef") && !seen.contains("pris"), "{seen}");
}

/// D'une demande dans l'application au serveur donné, puis à la place rendue.
#[cfg(unix)]
#[test]
fn a_wish_gets_its_server() {
    use std::io::BufRead;
    use zogmate_registre::offers::Wish;
    use zogmate_registre::signed::Request;
    let s = site("bonne");
    let signed = s.enter();
    let identity = rcgen::generate_simple_self_signed(vec!["zogmate".into()]).unwrap();
    let app = |action: Action| {
        let (cert, key) = (identity.cert.der(), identity.signing_key.serialize_der());
        let request = Request::sign(cert, &key, zogmate_registre::now(), action).unwrap();
        let body = serde_json::to_string(&request).unwrap();
        let mut stream = std::net::TcpStream::connect(s.registre).unwrap();
        let len = body.len();
        write!(
            stream,
            "POST /sparks/v1 HTTP/1.1\r\nContent-Length: {len}\r\n\r\n{body}"
        )
        .unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).unwrap();
        answer
    };
    let wish = || {
        Action::AskServer(Wish {
            name: "Les potes".into(),
            people: 8,
            about: "On joue ensemble le soir.".into(),
            nickname: "Zoé".into(),
        })
    };
    assert!(app(Action::Offer).contains(r#""open":false"#));
    assert!(app(wish()).contains("offer_full"));
    assert_eq!(s.order(&signed, r#"{"set_places":1}"#).0, 200);
    assert!(app(wish()).contains("waiting"));
    let (_, desk) = s.order(&signed, r#""offers""#);
    assert!(desk.contains("On joue ensemble le soir."), "{desk}");

    let socket = std::os::unix::net::UnixListener::bind(s.dir.join("offrir.sock")).unwrap();
    let tool = std::thread::spawn(move || {
        for _ in 0..2 {
            let (mut stream, _) = socket.accept().unwrap();
            let lines = std::io::BufReader::new(&stream).lines();
            let count = lines
                .take_while(|l| !l.as_ref().unwrap().is_empty())
                .count();
            assert!(count > 1);
            let answer = "    Serveur            : Les-potes#K7QF2M9XTB\n    Clé administrateur : abcdef\nFIN 0\n";
            stream.write_all(answer.as_bytes()).unwrap();
        }
    });
    let accept = |n: u32| {
        let body = format!(
            r#"{{"n":{n},"create":{{"create":{{"id":"potes","name":"Les potes","places":8,"file_mb":25,"disk_mb":1024,"rate_mbps":50}}}}}}"#
        );
        s.send("POST /api/offerts/accepter", &signed, &body)
    };
    // Une demande inconnue ne crée aucun serveur.
    assert!(accept(9).1.contains("unknown_offer"));
    let (_, done) = accept(1);
    assert!(done.contains(r#""told":true"#), "{done}");
    assert!(accept(1).1.contains("unknown_offer"));
    let mine = app(Action::Offer);
    assert!(
        mine.contains("Les-potes#K7QF2M9XTB") && mine.contains("abcdef"),
        "{mine}"
    );
    assert!(!app(Action::TookServer).contains("abcdef"));
    let (_, seen) = s.send("POST /api/historique", &signed, "");
    assert!(
        seen.contains("donné à la demande n° 1") && !seen.contains("abcdef"),
        "{seen}"
    );

    assert_eq!(
        s.send("POST /api/offerts", &signed, r#"{"delete":"potes"}"#)
            .0,
        200
    );
    tool.join().unwrap();
    assert!(app(Action::Offer).contains(r#""left":1,"mine":null"#));
}

#[test]
fn sending_limits_are_read_and_changed() {
    let s = site("bonne");
    let signed = s.enter();
    let (_, now) = s.order(&signed, r#""limits""#);
    assert!(now.contains(r#"{"receive":100000,"send":500}"#), "{now}");
    let set = r#"{"set_limits":{"send":800,"receive":2000}}"#;
    assert_eq!(s.order(&signed, set).0, 200);
    let one = r#"{"set_send_limit":{"id":"ab12","limit":5000}}"#;
    let (_, sheet) = s.order(&signed, one);
    assert!(sheet.contains(r#""send_limit":5000"#), "{sheet}");
    let back = r#"{"set_send_limit":{"id":"ab12","limit":null}}"#;
    assert!(s.order(&signed, back).1.contains(r#""send_limit":null"#));
    for bad in [
        r#"{"set_limits":{"send":100001,"receive":1}}"#,
        r#"{"set_send_limit":{"id":"ab12","limit":-1}}"#,
    ] {
        assert_eq!(s.order(&signed, bad).0, 400, "{bad}");
    }
    let (_, seen) = s.send("POST /api/historique", &signed, "");
    assert!(seen.contains("Limites de dons par jour : 800 envoyés au départ, 2000 reçus"));
    assert!(seen.contains("envoi plafonné à 5000 Sparks par jour"));
}

#[test]
fn a_wrong_registry_key_is_explained() {
    let s = site("fausse");
    let (status, answer) = s.order(&s.enter(), r#""overview""#);
    assert_eq!(status, 502);
    assert!(answer.contains("registre_key"));
    let _ = &s.runtime;
}

#[test]
fn running_servers_are_counted() {
    let s = site("bonne");
    let tell = |body: &str| {
        let mut stream = std::net::TcpStream::connect(s.registre).unwrap();
        write!(
            stream,
            "POST /sparks/serveurs HTTP/1.1\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).unwrap();
        answer[9..12].parse::<u16>().unwrap()
    };
    let [a, b] = ["ab", "cd"].map(|n| n.repeat(16));
    assert_eq!(tell(&format!(r#"{{"id":"{a}","place":"pc"}}"#)), 200);
    assert_eq!(tell(&format!(r#"{{"id":"{a}","place":"pc"}}"#)), 200);
    assert_eq!(tell(&format!(r#"{{"id":"{b}","place":"vps"}}"#)), 200);
    assert_eq!(tell(r#"{"id":"trop court","place":"vps"}"#), 400);
    let (status, answer) = s.order(&s.enter(), r#""overview""#);
    assert_eq!(status, 200);
    assert!(answer.contains(r#""servers":{"pc":1,"vps":1}"#), "{answer}");
}

#[test]
fn the_panel_installs_like_an_app() {
    let s = site("bonne");
    let (status, page) = s.send("GET /", "", "");
    assert_eq!(status, 200);
    assert!(page.contains("manifest-src 'self'"));
    assert!(page.contains(r#"rel="manifest" href="/manifest.webmanifest""#));
    let (status, answer) = s.send("GET /manifest.webmanifest", "", "");
    assert_eq!(status, 200);
    assert!(answer.contains("Content-Type: application/manifest+json"));
    let (_, body) = answer.split_once("\r\n\r\n").unwrap();
    let manifest: serde_json::Value = serde_json::from_str(body).unwrap();
    assert_eq!(manifest["display"], "standalone");
    // Chaque icône annoncée est servie, à la taille dite.
    let icons = manifest["icons"].as_array().unwrap().iter();
    let icons = icons.map(|i| (i["src"].as_str().unwrap(), i["sizes"].as_str().unwrap()));
    for (path, sizes) in icons.chain([("/icone-180.png", "180x180")]) {
        let mut stream = std::net::TcpStream::connect(s.at).unwrap();
        write!(
            stream,
            "GET {path} HTTP/1.1\r\nHost: admin.exemple.org\r\nContent-Length: 0\r\n\r\n"
        )
        .unwrap();
        let mut answer = vec![];
        stream.read_to_end(&mut answer).unwrap();
        let start = answer.windows(4).position(|w| w == b"\x89PNG");
        let png = &answer[start.unwrap_or_else(|| panic!("{path}"))..];
        let side = |at: usize| u32::from_be_bytes(png[at..at + 4].try_into().unwrap());
        assert_eq!(format!("{}x{}", side(16), side(20)), sizes, "{path}");
    }
}
