//! Who this computer is to the others of its group: a key of its own, made once.
//!
//! They know it by the fingerprint of the public half, and the ID of a computer
//! is the beginning of that: nobody can come with the ID of another one. There
//! are no certificates (RFC 7250), so nothing runs out.

use crate::home::Home;
use crate::remote::devices::write_private;
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use ring::rand::SystemRandom;
use ring::signature::Ed25519KeyPair;
use std::io::{Error, ErrorKind};
use std::net::Ipv4Addr;
use std::sync::Arc;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio_rustls::rustls::client::danger::{
    HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier,
};
use tokio_rustls::rustls::client::{AlwaysResolvesClientRawPublicKeys, Resumption};
use tokio_rustls::rustls::crypto::{
    ring as provider, verify_tls13_signature_with_raw_key, CryptoProvider,
};
use tokio_rustls::rustls::pki_types::{
    CertificateDer, PrivatePkcs8KeyDer, ServerName, SubjectPublicKeyInfoDer, UnixTime,
};
use tokio_rustls::rustls::server::danger::{ClientCertVerified, ClientCertVerifier};
use tokio_rustls::rustls::server::AlwaysResolvesServerRawPublicKeys;
use tokio_rustls::rustls::sign::CertifiedKey;
use tokio_rustls::rustls::version::TLS13;
use tokio_rustls::rustls::{
    self, ClientConfig, DigitallySignedStruct, DistinguishedName, ServerConfig, SignatureScheme,
};
use tokio_rustls::{TlsAcceptor, TlsConnector, TlsStream};

/// The ID of the computer with this fingerprint.
pub fn node_of(fingerprint: &str) -> String {
    fingerprint.chars().take(16).collect()
}

fn fingerprint_of(public: &[u8]) -> String {
    let hash = ring::digest::digest(&ring::digest::SHA256, public);
    hash.as_ref().iter().map(|b| format!("{b:02x}")).collect()
}

pub struct Key {
    pub fingerprint: String,
    client: Arc<ClientConfig>,
    server: Arc<ServerConfig>,
}

impl Key {
    /// The key of the engine in `home`: made up once, and then the same for good.
    pub fn of(home: &Home) -> Result<Key, Error> {
        let path = home.key();
        let kept = match std::fs::read_to_string(&path) {
            Ok(text) => B64.decode(text.trim()).ok().and_then(|der| Key::new(&der)),
            Err(e) if e.kind() != ErrorKind::NotFound => return Err(e),
            Err(_) => None,
        };
        if let Some(key) = kept {
            return Ok(key);
        }
        let der = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new());
        let der = der.map_err(|_| Error::other("no random numbers"))?;
        write_private(&path, &format!("{}\n", B64.encode(&der)))?;
        Key::new(der.as_ref()).ok_or(Error::other("no key"))
    }

    pub fn node(&self) -> String {
        node_of(&self.fingerprint)
    }

    fn new(der: &[u8]) -> Option<Key> {
        let der = PrivatePkcs8KeyDer::from(der.to_vec());
        let key = provider::sign::any_eddsa_type(&der).ok()?;
        let public = key.public_key()?.to_vec();
        let fingerprint = fingerprint_of(&public);
        let own = Arc::new(CertifiedKey::new(vec![CertificateDer::from(public)], key));
        let (rules, anyone) = (Arc::new(rules()), Arc::new(Anyone));
        let mut client = ClientConfig::builder_with_provider(rules.clone())
            .with_protocol_versions(&[&TLS13])
            .ok()?
            .dangerous()
            .with_custom_certificate_verifier(anyone.clone())
            .with_client_cert_resolver(Arc::new(AlwaysResolvesClientRawPublicKeys::new(
                own.clone(),
            )));
        let mut server = ServerConfig::builder_with_provider(rules)
            .with_protocol_versions(&[&TLS13])
            .ok()?
            .with_client_cert_verifier(anyone)
            .with_cert_resolver(Arc::new(AlwaysResolvesServerRawPublicKeys::new(own)));
        // Every connection shows both keys.
        client.resumption = Resumption::disabled();
        server.send_tls13_tickets = 0;
        Some(Key {
            fingerprint,
            client: Arc::new(client),
            server: Arc::new(server),
        })
    }

    /// Encrypt a connection that this computer made. With the fingerprint of
    /// who is at the other end, which is for the caller to look at.
    pub async fn connect<S>(&self, stream: S) -> Result<(TlsStream<S>, String), Error>
    where
        S: AsyncRead + AsyncWrite + Unpin,
    {
        // Not looked at, and not sent.
        let name = ServerName::from(std::net::IpAddr::from(Ipv4Addr::LOCALHOST));
        let tls = TlsConnector::from(self.client.clone());
        with_fingerprint(tls.connect(name, stream).await?.into())
    }

    /// The same for one that came in.
    pub async fn accept<S>(&self, stream: S) -> Result<(TlsStream<S>, String), Error>
    where
        S: AsyncRead + AsyncWrite + Unpin,
    {
        let tls = TlsAcceptor::from(self.server.clone());
        with_fingerprint(tls.accept(stream).await?.into())
    }
}

/// What TLS is made with. rustls calls this one deprecated because it has no key
/// exchange that withstands a quantum computer. The one that has (aws-lc-rs) is
/// another large library, for connections that are inside Tailscale already.
#[allow(deprecated)]
fn rules() -> CryptoProvider {
    provider::default_provider()
}

fn with_fingerprint<S>(tls: TlsStream<S>) -> Result<(TlsStream<S>, String), Error> {
    let public = tls.get_ref().1.peer_certificates().and_then(<[_]>::first);
    let fingerprint = fingerprint_of(public.ok_or(ErrorKind::PermissionDenied)?);
    Ok((tls, fingerprint))
}

/// Takes any key, once the other side has proven that it is its own. Whose key
/// it is decides what comes next, not whether there is a connection.
#[derive(Debug)]
struct Anyone;

impl Anyone {
    fn check(
        message: &[u8],
        key: &CertificateDer<'_>,
        signed: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        let known = rules().signature_verification_algorithms;
        let key = SubjectPublicKeyInfoDer::from(key.as_ref());
        verify_tls13_signature_with_raw_key(message, &key, signed, &known)
    }

    fn never<T>() -> Result<T, rustls::Error> {
        Err(rustls::Error::General("only TLS 1.3 is spoken here".into()))
    }
}

impl ServerCertVerifier for Anyone {
    fn verify_server_cert(
        &self,
        _: &CertificateDer<'_>,
        _: &[CertificateDer<'_>],
        _: &ServerName<'_>,
        _: &[u8],
        _: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        Ok(ServerCertVerified::assertion())
    }
    fn verify_tls12_signature(
        &self,
        _: &[u8],
        _: &CertificateDer<'_>,
        _: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Anyone::never()
    }
    fn verify_tls13_signature(
        &self,
        message: &[u8],
        key: &CertificateDer<'_>,
        signed: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Anyone::check(message, key, signed)
    }
    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        vec![SignatureScheme::ED25519]
    }
    fn requires_raw_public_keys(&self) -> bool {
        true
    }
}

impl ClientCertVerifier for Anyone {
    fn root_hint_subjects(&self) -> &[DistinguishedName] {
        &[]
    }
    fn verify_client_cert(
        &self,
        _: &CertificateDer<'_>,
        _: &[CertificateDer<'_>],
        _: UnixTime,
    ) -> Result<ClientCertVerified, rustls::Error> {
        Ok(ClientCertVerified::assertion())
    }
    fn verify_tls12_signature(
        &self,
        _: &[u8],
        _: &CertificateDer<'_>,
        _: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Anyone::never()
    }
    fn verify_tls13_signature(
        &self,
        message: &[u8],
        key: &CertificateDer<'_>,
        signed: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Anyone::check(message, key, signed)
    }
    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        vec![SignatureScheme::ED25519]
    }
    fn requires_raw_public_keys(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    fn key(name: &str) -> (Home, Key) {
        let dir = crate::home::of_a_test(name);
        let home = Home::choose(Some(dir), None, false).unwrap();
        let key = Key::of(&home).unwrap();
        (home, key)
    }

    #[test]
    fn a_computer_keeps_its_key() {
        let (home, key) = key("key-kept");
        assert_eq!(key.node().len(), 16);
        assert_eq!(Key::of(&home).unwrap().fingerprint, key.fingerprint);
        std::fs::write(home.key(), "half").unwrap();
        assert_ne!(Key::of(&home).unwrap().fingerprint, key.fingerprint);
    }

    #[tokio::test]
    async fn both_ends_know_who_the_other_is() {
        let ((_, one), (_, two)) = (key("key-one"), key("key-two"));
        let (near, far) = tokio::io::duplex(4096);
        let (out, inn) = tokio::join!(one.connect(near), two.accept(far));
        let ((mut out, its), (mut inn, ours)) = (out.unwrap(), inn.unwrap());
        assert_eq!((its, ours), (two.fingerprint, one.fingerprint));
        out.write_all(b"hello").await.unwrap();
        let mut heard = [0; 5];
        inn.read_exact(&mut heard).await.unwrap();
        assert_eq!(&heard, b"hello");
    }

    /// Someone who shows the key of another computer, and does not have it.
    #[tokio::test]
    async fn a_key_has_to_be_proven() {
        let ((_, one), (_, two)) = (key("key-real"), key("key-thief"));
        let real = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new()).unwrap();
        let real = PrivatePkcs8KeyDer::from(real.as_ref().to_vec());
        let shown = provider::sign::any_eddsa_type(&real).unwrap();
        let shown = shown.public_key().unwrap().to_vec();
        let own = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new()).unwrap();
        let own = PrivatePkcs8KeyDer::from(own.as_ref().to_vec());
        let own = provider::sign::any_eddsa_type(&own).unwrap();
        let thief = Arc::new(CertifiedKey::new(vec![CertificateDer::from(shown)], own));
        let mut config = (*two.client).clone();
        config.client_auth_cert_resolver = Arc::new(AlwaysResolvesClientRawPublicKeys::new(thief));
        let two = Key {
            client: Arc::new(config),
            ..two
        };
        let (near, far) = tokio::io::duplex(4096);
        let (_, inn) = tokio::join!(two.connect(near), one.accept(far));
        assert!(inn.is_err());
    }
}
