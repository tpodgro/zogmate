//! Connecter un PC avec son téléphone, à travers un annuaire d'essai.

use std::time::Duration;
use zogmate_client::account::{self, Bundle};
use zogmate_client::scan::{self, Door};

fn bundle() -> Bundle {
    Bundle {
        cert: "00ff".into(),
        key: "a1b2".into(),
        // Assez long pour être découpé en plusieurs morceaux.
        settings: (0..60)
            .map(|i| format!("serveur{i} = \"Les-copains#{i:010}\"\n"))
            .collect(),
        updated: 7,
    }
}

#[test]
fn the_phone_gives_its_account_to_the_pc() {
    let testnet = mainline::Testnet::new(8).unwrap();
    // Adresses de la boucle locale : Windows et macOS n'envoient pas vers 0.0.0.0.
    let nodes: Vec<String> = testnet
        .bootstrap
        .iter()
        .map(|n| n.replace("0.0.0.0", "127.0.0.1"))
        .collect();
    unsafe { std::env::set_var("ZOGMATE_DHT_BOOTSTRAP", nodes.join(",")) };
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let patience = Duration::from_secs(90);
    rt.block_on(async {
        let door = Door::new().unwrap();
        let (link, mine) = (door.link(), bundle());
        let (came, gave) = tokio::join!(
            door.wait(patience, || false),
            scan::give(&link, &mine, patience)
        );
        assert_eq!(came.unwrap(), Some(bundle()));
        gave.unwrap();

        // Le PC n'attend plus : rien n'arrive, et le téléphone le dit.
        let door = Door::new().unwrap();
        let link = door.link();
        assert_eq!(door.wait(patience, || true).await.unwrap(), None);
        let err = scan::give(&link, &mine, Duration::from_secs(3)).await;
        let err = format!("{:#}", err.unwrap_err());
        assert!(err.contains("n'a pas répondu"), "{err}");

        // Un code d'appairage n'est pas le QR code d'un PC.
        let wrong = account::pair_link(&account::new_code());
        assert!(scan::give(&wrong, &mine, patience).await.is_err());
    });
}
