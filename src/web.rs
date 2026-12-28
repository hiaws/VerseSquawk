//! How a client reaches a server: as a WebSocket, over HTTP or HTTPS. So the server can stand behind
//! a service such as Cloudflare, which passes on only what looks like the web.
//!
//! Such a service ends the HTTPS connection itself and could read what is in it. So the server's
//! own TLS runs inside the WebSocket, from the client to the server, and the client checks the
//! server's own certificate there, see `link`. Whoever stands between sees who connects, when, and
//! how much is sent. They do not see groups or ids, and cannot put themselves in the server's place.
use crate::codes::{Address, Key};
use crate::relay::{fingerprint, provider};
use futures_util::{future::ready, SinkExt, StreamExt};
use std::io::{Error, ErrorKind, Result};
use std::net::IpAddr;
use std::sync::Arc;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio_rustls::rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use tokio_rustls::rustls::client::WebPkiServerVerifier;
use tokio_rustls::rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use tokio_rustls::rustls::{self, DigitallySignedStruct, SignatureScheme};
use tokio_rustls::{TlsAcceptor, TlsConnector};
use tokio_tungstenite::tungstenite::handshake::derive_accept_key;
use tokio_tungstenite::tungstenite::protocol::{Role, WebSocketConfig};
use tokio_tungstenite::tungstenite::{Bytes, Message};
use tokio_tungstenite::{client_async_with_config, WebSocketStream};
use tokio_util::io::{CopyToBytes, SinkWriter, StreamReader};

const PATH: &str = "/link";
const MAX_HEAD: usize = 8192;
/// Cloudflare names the visitor in this header, and replaces one that the visitor sends.
const VISITOR: &str = "cf-connecting-ip";
/// Where Cloudflare connects from: https://www.cloudflare.com/ips, read on 2026-12-28.
const CLOUDFLARE: [&str; 22] = [
    "173.245.48.0/20", "103.21.244.0/22", "103.22.200.0/22", "103.31.4.0/22", "141.101.64.0/18", "108.162.192.0/18", "190.93.240.0/20", "188.114.96.0/20",
    "197.234.240.0/22", "198.41.128.0/17", "162.158.0.0/15", "104.16.0.0/13", "104.24.0.0/14", "172.64.0.0/13", "131.0.72.0/22",
    "2400:cb00::/32", "2606:4700::/32", "2803:f800::/32", "2405:b500::/32", "2405:8100::/32", "2a06:98c0::/29", "2c0f:f248::/32",
];
const PAGE: &str = "This is a VerseSquawk server. Paste its server code into the program VerseSquawk.\n";

pub trait Stream: AsyncRead + AsyncWrite + Send + Unpin {}
impl<T: AsyncRead + AsyncWrite + Send + Unpin> Stream for T {}

fn limits() -> WebSocketConfig {
    WebSocketConfig::default().max_message_size(Some(1 << 16)).max_frame_size(Some(1 << 16))
}

/// The bytes inside the WebSocket's messages, without the messages.
fn bytes(socket: WebSocketStream<Box<dyn Stream>>) -> Box<dyn Stream> {
    let (to, from) = socket.split();
    let from = from.filter_map(|message| ready(match message {
        Ok(Message::Binary(bytes)) => Some(Ok(bytes)),
        Ok(Message::Text(_)) => Some(Err(Error::from(ErrorKind::InvalidData))),
        Ok(_) => None, // pings and the like
        Err(e) => Some(Err(Error::other(e))),
    }));
    let to = to.with(|bytes: Bytes| ready(Ok::<_, tokio_tungstenite::tungstenite::Error>(Message::Binary(bytes)))).sink_map_err(Error::other);
    // The buffer takes several TLS records at once. Without it, the last one of a refusal, which says why, got lost.
    Box::new(tokio::io::join(StreamReader::new(from), tokio::io::BufWriter::new(SinkWriter::new(CopyToBytes::new(to)))))
}

// ---- the server's side

/// Whether a connection from here comes through Cloudflare. Its tunnel runs on the same computer.
pub fn is_cloudflare(address: IpAddr) -> bool {
    let address = address.to_canonical();
    let bits = |address: IpAddr| match address { IpAddr::V4(v4) => (u128::from(v4.to_bits()) << 96, 32), IpAddr::V6(v6) => (v6.to_bits(), 128) };
    let within = |range: &&str| {
        let (net, length) = range.split_once('/')?;
        let (net, length): (IpAddr, u32) = (net.parse().ok()?, length.parse().ok()?);
        let ((net, kind), (address, ours)) = (bits(net), bits(address));
        Some(kind == ours && (net ^ address) >> (128 - length) == 0)
    };
    address.is_loopback() || CLOUDFLARE.iter().any(|range| within(range) == Some(true))
}

/// Takes HTTP and HTTPS on the same port. Returns the stream inside, and with `cloudflare` the
/// visitor's address. Everybody else gets a short answer and an error.
pub async fn accept(socket: TcpStream, tls: &TlsAcceptor, cloudflare: bool) -> Result<(Box<dyn Stream>, Option<IpAddr>)> {
    const TLS_BEGINS: u8 = 22;
    let mut first = [0];
    socket.peek(&mut first).await?;
    let mut stream: Box<dyn Stream> = match first[0] {
        TLS_BEGINS => Box::new(tls.accept(socket).await?),
        _ => Box::new(socket),
    };
    let head = read_head(&mut stream).await?;
    match judge(&head, cloudflare) {
        Ok((key, visitor)) => {
            let answer = format!("HTTP/1.1 101 Switching Protocols\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Accept: {}\r\n\r\n", derive_accept_key(key.as_bytes()));
            stream.write_all(answer.as_bytes()).await?;
            stream.flush().await?;
            Ok((bytes(WebSocketStream::from_raw_socket(stream, Role::Server, Some(limits())).await), visitor))
        }
        Err((status, text)) => {
            let answer = format!("HTTP/1.1 {status}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nX-Content-Type-Options: nosniff\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{text}", text.len());
            stream.write_all(answer.as_bytes()).await?;
            stream.shutdown().await?;
            Err(ErrorKind::InvalidData.into())
        }
    }
}

/// Up to the empty line. Nothing may follow it, because the client has to wait for the answer.
async fn read_head(stream: &mut (impl AsyncRead + Unpin)) -> Result<Vec<u8>> {
    let mut head = Vec::new();
    loop {
        let mut part = [0; 1024];
        let count = stream.read(&mut part).await?;
        head.extend(&part[..count]);
        if head.ends_with(b"\r\n\r\n") {
            return Ok(head);
        }
        if count == 0 || head.len() > MAX_HEAD {
            return Err(ErrorKind::InvalidData.into());
        }
    }
}

type Refusal = (&'static str, &'static str);

/// The WebSocket's key and the visitor, or what to answer instead.
fn judge(head: &[u8], cloudflare: bool) -> std::result::Result<(String, Option<IpAddr>), Refusal> {
    const BAD: Refusal = ("400 Bad Request", "This request cannot be understood.\n");
    let mut headers = [httparse::EMPTY_HEADER; 64];
    let mut request = httparse::Request::new(&mut headers);
    if !request.parse(head).is_ok_and(|parsed| parsed.is_complete()) {
        return Err(BAD);
    }
    let get = |name: &str| request.headers.iter().find(|h| h.name.eq_ignore_ascii_case(name)).and_then(|h| std::str::from_utf8(h.value).ok()).map(str::trim);
    match (request.method, request.path) {
        (Some("GET"), Some(PATH)) => {}
        (Some("GET"), Some("/")) => return Err(("200 OK", PAGE)),
        _ => return Err(("404 Not Found", "There is nothing here.\n")),
    }
    // A browser always names the website that connects. No website has a reason to.
    if get("origin").is_some() {
        return Err(("403 Forbidden", "Websites cannot use this server.\n"));
    }
    let is = |name: &str, wanted: &str| get(name).is_some_and(|value| value.split(',').any(|part| part.trim().eq_ignore_ascii_case(wanted)));
    if !is("upgrade", "websocket") || !is("connection", "upgrade") || get("sec-websocket-version") != Some("13") {
        return Err(("426 Upgrade Required", "This needs a WebSocket.\n"));
    }
    let key = get("sec-websocket-key").ok_or(BAD)?.to_string();
    let visitor = match cloudflare {
        true => Some(get(VISITOR).and_then(|v| v.parse().ok()).ok_or(("403 Forbidden", "This server can only be reached through Cloudflare.\n"))?),
        false => None,
    };
    Ok((key, visitor))
}

// ---- the client's side

/// Accepts the server's own certificate, or one that the web trusts for this name, such as
/// Cloudflare's. It decides about the outside only. The inside takes nothing but the server's own.
#[derive(Debug)]
struct Outside {
    own: Key,
    web: Arc<WebPkiServerVerifier>,
}

impl ServerCertVerifier for Outside {
    fn verify_server_cert(&self, certificate: &CertificateDer<'_>, more: &[CertificateDer<'_>], name: &ServerName<'_>, ocsp: &[u8], now: UnixTime) -> std::result::Result<ServerCertVerified, rustls::Error> {
        if fingerprint(certificate) == self.own {
            return Ok(ServerCertVerified::assertion());
        }
        self.web.verify_server_cert(certificate, more, name, ocsp, now)
    }

    fn verify_tls12_signature(&self, message: &[u8], certificate: &CertificateDer<'_>, signature: &DigitallySignedStruct) -> std::result::Result<HandshakeSignatureValid, rustls::Error> {
        self.web.verify_tls12_signature(message, certificate, signature)
    }

    fn verify_tls13_signature(&self, message: &[u8], certificate: &CertificateDer<'_>, signature: &DigitallySignedStruct) -> std::result::Result<HandshakeSignatureValid, rustls::Error> {
        self.web.verify_tls13_signature(message, certificate, signature)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.web.supported_verify_schemes()
    }
}

/// An error of the kind `PermissionDenied` means that the outside had a wrong certificate.
pub async fn connect(address: &Address<'_>, own: Key) -> Result<Box<dyn Stream>> {
    let socket = TcpStream::connect((address.host, address.port)).await?;
    socket.set_nodelay(true)?;
    let stream: Box<dyn Stream> = if address.secure {
        let roots = rustls::RootCertStore { roots: webpki_roots::TLS_SERVER_ROOTS.to_vec() };
        let web = WebPkiServerVerifier::builder_with_provider(Arc::new(roots), provider()).build().map_err(Error::other)?;
        let mut config = rustls::ClientConfig::builder_with_provider(provider())
            .with_protocol_versions(&[&rustls::version::TLS13])
            .map_err(Error::other)?
            .dangerous() // the name of the function: we accept one certificate more than usual, our server's
            .with_custom_certificate_verifier(Arc::new(Outside { own, web }))
            .with_no_client_auth();
        config.alpn_protocols = vec![b"http/1.1".to_vec()];
        config.resumption = rustls::client::Resumption::disabled();
        let name = ServerName::try_from(address.host.to_string()).map_err(Error::other)?;
        let tls = TlsConnector::from(Arc::new(config)).connect(name, socket).await.map_err(|e| {
            let wrong = matches!(e.get_ref().and_then(|e| e.downcast_ref()), Some(rustls::Error::InvalidCertificate(_)));
            if wrong { ErrorKind::PermissionDenied.into() } else { e }
        })?;
        Box::new(tls)
    } else {
        Box::new(socket)
    };
    let host = if address.host.contains(':') { format!("[{}]", address.host) } else { address.host.to_string() };
    let request = tokio_tungstenite::tungstenite::http::Request::builder()
        .uri(format!("ws://{host}:{}{PATH}", address.port))
        .header("Host", if address.port == if address.secure { 443 } else { 80 } { host } else { format!("{host}:{}", address.port) })
        .header("Connection", "Upgrade")
        .header("Upgrade", "websocket")
        .header("Sec-WebSocket-Version", "13")
        .header("Sec-WebSocket-Key", tokio_tungstenite::tungstenite::handshake::client::generate_key())
        .header("User-Agent", "VerseSquawk")
        .body(())
        .map_err(Error::other)?;
    let (socket, _) = client_async_with_config(request, stream, Some(limits())).await.map_err(Error::other)?;
    Ok(bytes(socket))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(path: &str, more: &str) -> Vec<u8> {
        format!("GET {path} HTTP/1.1\r\nHost: x\r\n{more}\r\n").into_bytes()
    }

    #[test]
    fn only_cloudflare_may_name_the_visitor() {
        for (address, yes) in [("127.0.0.1", true), ("::1", true), ("173.245.48.1", true), ("173.245.63.255", true), ("173.245.64.0", false), ("104.23.1.1", true), ("104.28.0.1", false), ("::ffff:172.64.0.9", true), ("2606:4700::7", true), ("2606:4701::7", false), ("203.0.113.7", false)] {
            assert_eq!(is_cloudflare(address.parse().unwrap()), yes, "{address}");
        }
    }

    const UPGRADE: &str = "Connection: keep-alive, Upgrade\r\nupgrade: WebSocket\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: abc\r\n";

    #[test]
    fn only_a_client_gets_in() {
        assert_eq!(judge(&ask(PATH, UPGRADE), false), Ok(("abc".into(), None)));
        let status = |head: &[u8], cloudflare| judge(head, cloudflare).unwrap_err().0;
        assert_eq!(status(&ask("/", ""), false), "200 OK");
        assert_eq!(status(&ask("/other", UPGRADE), false), "404 Not Found");
        assert_eq!(status(&ask(PATH, ""), false), "426 Upgrade Required");
        assert_eq!(status(&ask(PATH, &format!("{UPGRADE}Origin: https://example.org\r\n")), false), "403 Forbidden");
        assert_eq!(status(b"nonsense\r\n\r\n", false), "400 Bad Request");
        assert_eq!(status(&ask(PATH, UPGRADE), true), "403 Forbidden");
        assert_eq!(judge(&ask(PATH, &format!("{UPGRADE}CF-Connecting-IP: 2001:db8::7\r\n")), true), Ok(("abc".into(), Some("2001:db8::7".parse().unwrap()))));
    }
}
