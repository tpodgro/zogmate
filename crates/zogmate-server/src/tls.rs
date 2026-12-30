use anyhow::{Context, Result};
use rustls::client::danger::HandshakeSignatureValid;
use rustls::crypto::{CryptoProvider, verify_tls12_signature, verify_tls13_signature};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, UnixTime};
use rustls::server::danger::{ClientCertVerified, ClientCertVerifier};
use rustls::{DigitallySignedStruct, DistinguishedName, SignatureScheme};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

/// Charge (ou génère au premier lancement) le certificat auto-signé du serveur.
/// Il est conservé sur disque pour que son empreinte reste stable : les
/// clients l'épinglent à la première connexion, comme les identités TeamSpeak.
pub fn load_or_generate(dir: &Path) -> Result<(CertificateDer<'static>, PrivateKeyDer<'static>)> {
    std::fs::create_dir_all(dir).with_context(|| format!("création de {}", dir.display()))?;
    let cert_path = dir.join("server-cert.der");
    let key_path = dir.join("server-key.der");

    if cert_path.exists() && key_path.exists() {
        let cert = std::fs::read(&cert_path)?;
        let key = std::fs::read(&key_path)?;
        return Ok((
            CertificateDer::from(cert),
            PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key)),
        ));
    }

    tracing::info!("génération d'un nouveau certificat serveur");
    let ck = rcgen::generate_simple_self_signed(vec!["zogmate".to_string()])?;
    let cert = ck.cert.der().to_vec();
    let key = ck.signing_key.serialize_der();
    std::fs::write(&cert_path, &cert)?;
    write_private(&key_path, &key)?;
    Ok((
        CertificateDer::from(cert),
        PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key)),
    ))
}

#[cfg(unix)]
fn write_private(path: &Path, data: &[u8]) -> Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(path)?;
    f.write_all(data)?;
    Ok(())
}

#[cfg(not(unix))]
fn write_private(path: &Path, data: &[u8]) -> Result<()> {
    std::fs::write(path, data)?;
    Ok(())
}

/// Accepte n'importe quel certificat client : il ne sert pas à *autoriser*
/// mais à *identifier* (son empreinte est l'identité stable de l'utilisateur,
/// à laquelle sont attachés rôles et bannissements). La preuve de possession
/// de la clé privée est vérifiée par TLS.
#[derive(Debug)]
struct AnyClientCert {
    provider: Arc<CryptoProvider>,
}

impl ClientCertVerifier for AnyClientCert {
    fn root_hint_subjects(&self) -> &[DistinguishedName] {
        &[]
    }
    fn verify_client_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _now: UnixTime,
    ) -> Result<ClientCertVerified, rustls::Error> {
        Ok(ClientCertVerified::assertion())
    }
    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls12_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }
    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls13_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }
    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider
            .signature_verification_algorithms
            .supported_schemes()
    }
}

pub fn server_config(
    cert: CertificateDer<'static>,
    key: PrivateKeyDer<'static>,
) -> Result<quinn::ServerConfig> {
    #[allow(deprecated)] // ring : compile partout sans CMake/NASM
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let mut tls = rustls::ServerConfig::builder_with_provider(provider.clone())
        .with_protocol_versions(&[&rustls::version::TLS13])?
        .with_client_cert_verifier(Arc::new(AnyClientCert { provider }))
        .with_single_cert(vec![cert], key)?;
    tls.alpn_protocols = vec![zogmate_proto::ALPN.to_vec()];

    let crypto = quinn::crypto::rustls::QuicServerConfig::try_from(tls)?;
    let mut cfg = quinn::ServerConfig::with_crypto(Arc::new(crypto));

    let mut transport = quinn::TransportConfig::default();
    transport
        .max_idle_timeout(Some(Duration::from_secs(30).try_into()?))
        .keep_alive_interval(Some(Duration::from_secs(5)))
        // Contrôle + quelques transferts de fichiers + partage d'écran.
        .max_concurrent_bidi_streams(8u32.into())
        .max_concurrent_uni_streams(0u32.into())
        .datagram_receive_buffer_size(Some(64 * 1024))
        .datagram_send_buffer_size(64 * 1024)
        .ack_frequency_config(Some(fewer_acks()));
    cfg.transport_config(Arc::new(transport));
    Ok(cfg)
}

/// Combien d'accusés de réception l'autre côté doit renvoyer : un pour dix paquets
/// au lieu d'un pour deux, et sans attendre plus de 25 ms. Regarder un partage
/// d'écran coûte ainsi bien moins d'envoi, ce qui manque le plus sur l'ADSL.
pub fn fewer_acks() -> quinn::AckFrequencyConfig {
    let mut config = quinn::AckFrequencyConfig::default();
    config.ack_eliciting_threshold(10u32.into());
    config
}

/// Identité (empreinte du certificat) du client connecté.
pub fn peer_identity(conn: &quinn::Connection) -> Option<String> {
    let any = conn.peer_identity()?;
    let certs = any.downcast::<Vec<CertificateDer<'static>>>().ok()?;
    certs.first().map(|c| zogmate_proto::identity_of(c))
}

/// Configuration TLS du client web (HTTPS). Utilise le certificat fourni
/// dans la configuration, sinon le certificat auto-signé du serveur.
pub fn web_config(
    cert: CertificateDer<'static>,
    key: PrivateKeyDer<'static>,
    pem: Option<(&Path, &Path)>,
) -> Result<rustls::ServerConfig> {
    use rustls::pki_types::pem::PemObject;
    let (chain, key) = match pem {
        Some((cert_path, key_path)) => {
            let chain: Vec<CertificateDer<'static>> = CertificateDer::pem_file_iter(cert_path)
                .with_context(|| format!("lecture de {}", cert_path.display()))?
                .collect::<Result<_, _>>()
                .with_context(|| format!("certificat invalide : {}", cert_path.display()))?;
            if chain.is_empty() {
                anyhow::bail!("aucun certificat dans {}", cert_path.display());
            }
            let key = PrivateKeyDer::from_pem_file(key_path)
                .with_context(|| format!("clé invalide : {}", key_path.display()))?;
            (chain, key)
        }
        None => (vec![cert], key),
    };
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let mut cfg = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()?
        .with_no_client_auth()
        .with_single_cert(chain, key)?;
    cfg.alpn_protocols = vec![b"http/1.1".to_vec()];
    Ok(cfg)
}
