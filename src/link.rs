//! The client's connection to a server. It talks only to a server with the one certificate that
//! the player trusts. No authority and no name can stand in for it.
use crate::codes::{Address, Key, Server};
use crate::crypto::Session;
use crate::fit::{self, About, Fit};
use crate::relay::{fingerprint, frame, kind, provider, read_frame, show_pass, ALPN, ONLY_BACK, PRIVATE};
use crate::web;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncWriteExt, ReadHalf, WriteHalf};
use tokio::sync::mpsc;
use tokio::time::timeout;
use tokio_rustls::client::TlsStream;
use tokio_rustls::rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use tokio_rustls::rustls::crypto::{verify_tls13_signature, CryptoProvider};
use tokio_rustls::rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use tokio_rustls::rustls::{self, CertificateError, DigitallySignedStruct, SignatureScheme};
use tokio_rustls::TlsConnector;

/// Sent instead of the real name, so that nobody on the way learns it from us.
pub const SERVER_NAME: &str = "transponder.invalid";
const PATIENCE: Duration = Duration::from_secs(10);

#[derive(Debug)]
struct Pinned {
    fingerprint: Key,
    provider: Arc<CryptoProvider>,
    /// Set if the server showed another certificate.
    mismatch: Arc<Mutex<bool>>,
}

impl ServerCertVerifier for Pinned {
    fn verify_server_cert(&self, certificate: &CertificateDer<'_>, _: &[CertificateDer<'_>], _: &ServerName<'_>, _: &[u8], _: UnixTime) -> Result<ServerCertVerified, rustls::Error> {
        if fingerprint(certificate) == self.fingerprint {
            return Ok(ServerCertVerified::assertion());
        }
        if let Ok(mut mismatch) = self.mismatch.lock() {
            *mismatch = true;
        }
        Err(CertificateError::ApplicationVerificationFailure.into())
    }

    fn verify_tls12_signature(&self, _: &[u8], _: &CertificateDer<'_>, _: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, rustls::Error> {
        Err(rustls::Error::General("only TLS 1.3 is used".into()))
    }

    /// Shows that the server also has the key to the certificate, and not just a copy of it.
    fn verify_tls13_signature(&self, message: &[u8], certificate: &CertificateDer<'_>, signature: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls13_signature(message, certificate, signature, &self.provider.signature_verification_algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider.signature_verification_algorithms.supported_schemes()
    }
}

#[derive(Debug)]
pub enum Failure {
    /// The certificate is not the one that the player trusts. Trying again is no use.
    NotTrusted,
    /// One of the two is too old for the other. None if the server does not say what it is.
    OtherVersion(Option<About>),
    /// It is private, and we have no pass for it or an old one.
    Private,
    /// It has no place for us at the moment.
    Full,
    Unreachable,
}

type Stream = TlsStream<Box<dyn web::Stream>>;

/// A connection. It is in no group until it joins one.
pub struct Link {
    to: WriteHalf<Stream>,
    server: Key,
    challenge: Key,
    /// Frames from the server. None when the connection has ended.
    pub from: mpsc::Receiver<(u8, Vec<u8>)>,
    /// When we last sent anything.
    pub wrote: Instant,
    /// The server is full, and takes only those who come back to their squad.
    pub only_back: bool,
    /// What the server says about itself. One before 0.8.0 says nothing.
    pub about: Option<About>,
}

impl Link {
    pub async fn open(server: &Server) -> Result<Link, Failure> {
        Link::open_as(server, ALPN).await
    }

    /// As a client of another version would. Only tests need that.
    #[doc(hidden)]
    pub async fn open_as(server: &Server, protocol: &[u8]) -> Result<Link, Failure> {
        match timeout(PATIENCE, connect(server, protocol)).await.unwrap_or(Err(Failure::Unreachable)) {
            Err(Failure::OtherVersion(None)) => Err(Failure::OtherVersion(ask(server).await)),
            done => done,
        }
    }

    /// Into a room: JOIN, TUNE, FOUND, KNOCK or RESUME.
    pub async fn enter(&mut self, kind: u8, session: &Session, room: &Key, more: &[u8]) -> std::io::Result<()> {
        let signature = session.join(&self.server, &self.challenge, room);
        self.write(kind, &[room, &session.id(), &signature, more]).await
    }

    pub async fn send(&mut self, sealed: &[u8]) -> std::io::Result<()> {
        self.write(kind::MESSAGE, &[sealed]).await
    }

    /// Asks for a change of the squad's key, and lets `newcomer` in with it. Without one, `way_in` is
    /// the ids of those who are out from then on.
    pub async fn change(&mut self, number: u64, newcomer: Option<&Key>, change: &[u8], way_in: &[u8]) -> std::io::Result<()> {
        self.write(kind::CHANGE, &[&number.to_be_bytes(), newcomer.unwrap_or(&[0; 32]), &(change.len() as u32).to_be_bytes(), change, way_in]).await
    }

    pub async fn leave(&mut self) -> std::io::Result<()> {
        self.write(kind::LEAVE, &[]).await
    }

    /// Leaves for good, and returns when the server has read it. If a connection is closed while something from
    /// the server is still unread, the system may throw away what we said last, and our place would stay.
    pub async fn part(&mut self, within: Duration) {
        let _ = timeout(within, async {
            self.leave().await?;
            self.to.shutdown().await?;
            while self.from.recv().await.is_some() {}
            Ok::<_, std::io::Error>(())
        })
        .await;
    }

    /// Tells the server that we are still here.
    pub async fn wait(&mut self) -> std::io::Result<()> {
        self.write(kind::WAIT, &[]).await
    }

    pub async fn write(&mut self, kind: u8, parts: &[&[u8]]) -> std::io::Result<()> {
        self.wrote = Instant::now();
        timeout(PATIENCE, async {
            self.to.write_all(&frame(kind, parts)).await?;
            self.to.flush().await
        })
        .await?
    }
}

/// What a server is that does not speak our protocol.
async fn ask(server: &Server) -> Option<About> {
    let asked = timeout(PATIENCE, async {
        let mut tls = secure(server, fit::ASK).await.ok()?;
        read_frame(&mut tls).await.ok()
    });
    asked.await.ok()?.filter(|(kind, _)| *kind == kind::ABOUT).and_then(|(_, said)| About::read(&said))
}

async fn connect(server: &Server, protocol: &[u8]) -> Result<Link, Failure> {
    let gone = |_: std::io::Error| Failure::Unreachable;
    let (mut from, mut to) = tokio::io::split(secure(server, protocol).await?);
    let (first, body) = read_frame(&mut from).await.map_err(gone)?;
    let (challenge, says, about) = match (first, body.split_first_chunk::<32>()) {
        (kind::CHALLENGE, Some((challenge, says))) => (*challenge, says.first().copied().unwrap_or(0), says.get(1..).and_then(About::read)),
        (kind::FULL, _) => return Err(Failure::Full),
        _ => return Err(Failure::Unreachable),
    };
    let me = About::client();
    if about.is_some_and(|about| me.fits(&about) != Fit::Good) { return Err(Failure::OtherVersion(about)) }
    let mut only_back = says & ONLY_BACK != 0;
    if says & PRIVATE != 0 {
        let pass = server.pass.as_ref().ok_or(Failure::Private)?;
        to.write_all(&frame(kind::PASS, &[&show_pass(pass, &server.fingerprint, &challenge)])).await.map_err(gone)?;
        to.flush().await.map_err(gone)?;
        match read_frame(&mut from).await.map_err(gone)? {
            (kind::PASS, trial) => only_back = trial == [1],
            (kind::FULL, _) => return Err(Failure::Full),
            _ => return Err(Failure::Private),
        }
    }
    // An older server would take this for nonsense and hang up.
    if about.is_some() {
        to.write_all(&frame(kind::ABOUT, &[&me.write()])).await.map_err(gone)?;
        to.flush().await.map_err(gone)?;
    }
    let (pass_on, frames) = mpsc::channel(64);
    tokio::spawn(receive(from, pass_on));
    Ok(Link { to, server: server.fingerprint, challenge, from: frames, wrote: Instant::now(), only_back, about })
}

/// The server's own TLS, with the one certificate that the player trusts.
async fn secure(server: &Server, protocol: &[u8]) -> Result<Stream, Failure> {
    let address = Address::read(&server.address).map_err(|_| Failure::Unreachable)?;
    let outside = web::connect(&address, server.fingerprint).await.map_err(|e| match e.kind() {
        std::io::ErrorKind::PermissionDenied => Failure::NotTrusted,
        _ => Failure::Unreachable,
    })?;
    let provider = provider();
    let mismatch = Arc::new(Mutex::new(false));
    let pinned = Pinned { fingerprint: server.fingerprint, provider: provider.clone(), mismatch: mismatch.clone() };
    let mut config = rustls::ClientConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&rustls::version::TLS13])
        .map_err(|_| Failure::Unreachable)?
        .dangerous() // the name of the function: we check the certificate ourselves, more strictly
        .with_custom_certificate_verifier(Arc::new(pinned))
        .with_no_client_auth();
    config.alpn_protocols = vec![protocol.to_vec()];
    config.resumption = rustls::client::Resumption::disabled();
    let name = ServerName::try_from(SERVER_NAME).map_err(|_| Failure::Unreachable)?;
    let tls = TlsConnector::from(Arc::new(config)).connect(name, outside).await;
    tls.map_err(|e| match e.get_ref().and_then(|e| e.downcast_ref()) {
        _ if mismatch.lock().is_ok_and(|m| *m) => Failure::NotTrusted,
        Some(rustls::Error::AlertReceived(rustls::AlertDescription::NoApplicationProtocol)) => Failure::OtherVersion(None),
        _ => Failure::Unreachable,
    })
}

async fn receive(mut from: ReadHalf<Stream>, pass_on: mpsc::Sender<(u8, Vec<u8>)>) {
    loop {
        tokio::select! {
            frame = read_frame(&mut from) => match frame {
                Ok(frame) => if pass_on.send(frame).await.is_err() { return },
                Err(_) => return,
            },
            () = pass_on.closed() => return,
        }
    }
}
