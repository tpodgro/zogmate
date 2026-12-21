//! Annuaire d'essai local : un petit réseau DHT privé pour essayer les noms
//! de serveur et les appels directs sans toucher au réseau public.
//! Lancer, puis donner aux applications la variable affichée.

fn main() -> std::io::Result<()> {
    let testnet = mainline::Testnet::new(8)?;
    println!("ZOGMATE_DHT_BOOTSTRAP={}", testnet.bootstrap.join(","));
    loop {
        std::thread::sleep(std::time::Duration::from_secs(3600));
    }
}
