//! A local proxy that notes what goes through it, and the checks of
//! `common.outbound_proxy`: every call of a provider leaves the way the
//! configuration says.

use std::net::SocketAddr;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use tokio::io::{AsyncReadExt, AsyncWriteExt, copy_bidirectional};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;
use url::Url;

use super::case::{SttCase, TtsCase};
use super::checks;
use super::frames::{load_frames, replay_session};
use super::harness::{replay_from, test_context};
use super::recording::load;
use crate::outbound::Clients;
use crate::speech::{ProviderContext, SttProvider, TtsProvider};

/// The host the kit's proxied calls name. No name server knows it, so a call
/// arrives only when the proxy looks it up.
pub const PROXIED_HOST: &str = "provider.invalid";

/// Which kind of proxy a [`ProxyServer`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProxyScheme {
    /// `http://`: `CONNECT` for an `https://` address, and whole requests for
    /// an `http://` one.
    Http,
    /// `socks5://`.
    Socks5,
}

/// A proxy that sends whatever comes to one server, whatever host was asked
/// for, and remembers each host it was asked for. It stops when dropped.
#[derive(Debug)]
pub struct ProxyServer {
    addr: SocketAddr,
    scheme: ProxyScheme,
    asked: Arc<Mutex<Vec<String>>>,
    task: JoinHandle<()>,
}

/// What each connection to a proxy needs.
#[derive(Clone)]
struct Proxy {
    server: SocketAddr,
    user: Option<(String, String)>,
    asked: Arc<Mutex<Vec<String>>>,
}

impl ProxyServer {
    /// Starts a proxy in front of `server`, the host and port of a local
    /// server's address. With `user`, a user name and a password, it refuses
    /// a client that does not send exactly these.
    ///
    /// # Panics
    ///
    /// Panics when the proxy cannot start or `server` is not a local address.
    pub async fn start(scheme: ProxyScheme, server: &Url, user: Option<(&str, &str)>) -> Self {
        let server = server
            .socket_addrs(|| None)
            .ok()
            .and_then(|found| found.first().copied())
            .expect("the server has an address");
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("a local port can be bound");
        let addr = listener.local_addr().expect("a bound port has an address");
        let asked = Arc::new(Mutex::new(Vec::new()));
        let proxy = Proxy {
            server,
            user: user.map(|(name, password)| (name.to_owned(), password.to_owned())),
            asked: Arc::clone(&asked),
        };
        let task = tokio::spawn(async move {
            while let Ok((client, _)) = listener.accept().await {
                let proxy = proxy.clone();
                tokio::spawn(async move {
                    match scheme {
                        ProxyScheme::Http => proxy.http(client).await,
                        ProxyScheme::Socks5 => proxy.socks5(client).await,
                    }
                });
            }
        });
        Self {
            addr,
            scheme,
            asked,
            task,
        }
    }

    /// The address of the proxy, as `url` of `[proxies.<name>]` writes it.
    #[must_use]
    pub fn url(&self) -> String {
        let scheme = match self.scheme {
            ProxyScheme::Http => "http",
            ProxyScheme::Socks5 => "socks5",
        };
        format!("{scheme}://{}", self.addr)
    }

    /// Every host and port the proxy was asked for, in order, as
    /// `host:port`, and `refused` for each client whose user name or password
    /// was wrong.
    #[must_use]
    pub fn asked(&self) -> Vec<String> {
        lock(&self.asked).clone()
    }
}

impl Drop for ProxyServer {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl Proxy {
    fn note(&self, asked: &str) {
        lock(&self.asked).push(asked.to_owned());
    }

    /// One connection of a client of an HTTP proxy.
    async fn http(self, mut client: TcpStream) {
        let Some((head, rest)) = read_head(&mut client).await else {
            return;
        };
        let expected = self
            .user
            .as_ref()
            .map(|(name, password)| format!("Basic {}", basic(&format!("{name}:{password}"))));
        let sent = expected.is_none_or(|expected| {
            head.lines()
                .filter_map(|line| line.split_once(": "))
                .any(|(name, value)| {
                    name.eq_ignore_ascii_case("proxy-authorization") && value == expected
                })
        });
        if !sent {
            self.note("refused");
            let _ = client
                .write_all(
                    b"HTTP/1.1 407 Proxy Authentication Required\r\ncontent-length: 0\r\n\
                      proxy-authenticate: Basic\r\nconnection: close\r\n\r\n",
                )
                .await;
            return;
        }
        let mut line = head.lines().next().unwrap_or_default().split(' ');
        let (method, target) = (line.next(), line.next().unwrap_or_default());
        let Ok(mut server) = TcpStream::connect(self.server).await else {
            return;
        };
        if method == Some("CONNECT") {
            self.note(target);
            let answered = client
                .write_all(b"HTTP/1.1 200 Connection established\r\n\r\n")
                .await;
            if answered.is_err() || server.write_all(&rest).await.is_err() {
                return;
            }
        } else {
            let Ok(url) = Url::parse(target) else { return };
            let port = url.port_or_known_default().unwrap_or_default();
            self.note(&format!("{}:{port}", url.host_str().unwrap_or_default()));
            // One request a connection, so that each is seen and noted.
            // A live session keeps its connection.
            let live = head.to_ascii_lowercase().contains("\nupgrade: websocket");
            let head: String = head
                .lines()
                .filter(|line| {
                    let line = line.to_ascii_lowercase();
                    !line.starts_with("proxy-") && !line.starts_with("connection:")
                })
                .fold(String::new(), |head, line| head + line + "\r\n");
            let connection = if live { "upgrade" } else { "close" };
            let head = format!("{head}connection: {connection}\r\n\r\n");
            if server.write_all(head.as_bytes()).await.is_err()
                || server.write_all(&rest).await.is_err()
            {
                return;
            }
        }
        let _ = copy_bidirectional(&mut client, &mut server).await;
    }

    /// One connection of a client of a SOCKS5 proxy (RFC 1928 and 1929).
    async fn socks5(self, mut client: TcpStream) {
        let _ = self.socks5_or_end(&mut client).await;
    }

    async fn socks5_or_end(self, client: &mut TcpStream) -> std::io::Result<()> {
        let _version = client.read_u8().await?;
        let methods = read_sized(client).await?;
        if let Some((name, password)) = &self.user {
            if !methods.contains(&2) {
                self.note("refused");
                return client.write_all(&[5, 0xff]).await;
            }
            client.write_all(&[5, 2]).await?;
            let _version = client.read_u8().await?;
            let sent = (read_sized(client).await?, read_sized(client).await?);
            if (sent.0.as_slice(), sent.1.as_slice()) != (name.as_bytes(), password.as_bytes()) {
                self.note("refused");
                return client.write_all(&[1, 1]).await;
            }
            client.write_all(&[1, 0]).await?;
        } else {
            client.write_all(&[5, 0]).await?;
        }
        let mut request = [0_u8; 4];
        client.read_exact(&mut request).await?;
        let host = match request[3] {
            // A name, which the client left for the proxy to look up.
            3 => String::from_utf8_lossy(&read_sized(client).await?).into_owned(),
            1 => {
                let mut address = [0_u8; 4];
                client.read_exact(&mut address).await?;
                std::net::Ipv4Addr::from(address).to_string()
            }
            _ => return Ok(()),
        };
        let port = client.read_u16().await?;
        self.note(&format!("{host}:{port}"));
        let mut server = TcpStream::connect(self.server).await?;
        client.write_all(&[5, 0, 0, 1, 0, 0, 0, 0, 0, 0]).await?;
        copy_bidirectional(client, &mut server).await.map(|_| ())
    }
}

/// The context of the kit's provider whose every call goes through `proxy`,
/// with the placeholder credential of [`test_context`](super::test_context),
/// and the base URL to build it with: that of `server`, with
/// [`PROXIED_HOST`] in place of its host, so that a call around the proxy
/// cannot arrive.
///
/// # Panics
///
/// Panics when the client cannot be built.
#[must_use]
pub fn proxied(proxy: &ProxyServer, server: &Url) -> (Url, ProviderContext) {
    let text = format!(
        "[proxies.kit]\nurl = \"{}\"\n[network]\nproxy = \"kit\"\n",
        proxy.url()
    );
    let config = crate::config::load(&text, "kit.toml").expect("the kit's settings load");
    let clients = Clients::build(&config, &std::collections::BTreeMap::new())
        .expect("the kit's clients build");
    let client = clients
        .get(config.route_to(None))
        .expect("the kit's proxy has a client");
    let mut base_url = server.clone();
    base_url
        .set_host(Some(PROXIED_HOST))
        .expect("the host can be set");
    let credential = test_context().credential;
    (base_url, ProviderContext::new(client.clone(), credential))
}

/// `common.outbound_proxy` for speech to text: a plain transcription of
/// `case`, and a live session, go through an HTTP proxy, and through a SOCKS5
/// one, and nothing goes around it. It replays `stt_sync` from `dir`, and the
/// session `stt_live` when the folder has it.
///
/// # Panics
///
/// Panics when the contract is broken or the recording cannot be loaded.
pub async fn transcribes_through_proxies<P: SttProvider>(
    dir: impl AsRef<Path>,
    build: impl Fn(Url, ProviderContext) -> P,
    case: &SttCase,
) {
    for scheme in [ProxyScheme::Http, ProxyScheme::Socks5] {
        let server = replay_from(&dir, "stt_sync").await;
        let proxy = ProxyServer::start(scheme, &server.url(), None).await;
        let (base_url, context) = proxied(&proxy, &server.url());
        checks::stt_sync(&build(base_url, context), case).await;
        assert_went_through(&proxy, &server.url());
        if load_frames(dir.as_ref(), "stt_live").is_ok() {
            let server = replay_session(&dir, "stt_live").await;
            let proxy = ProxyServer::start(scheme, &server.url(), None).await;
            let (base_url, context) = proxied(&proxy, &server.url());
            checks::stt_live(&build(base_url, context), case).await;
            assert_went_through(&proxy, &server.url());
        }
    }
}

/// `common.outbound_proxy` for text to speech: a synthesis of `case`, whole
/// and streamed, goes through an HTTP proxy, and through a SOCKS5 one, and
/// nothing goes around it. It replays `tts_synthesis` from `dir`, and
/// `tts_stream` when the folder has it.
///
/// # Panics
///
/// Panics when the contract is broken or a recording cannot be loaded.
pub async fn speaks_through_proxies<P: TtsProvider>(
    dir: impl AsRef<Path>,
    build: impl Fn(Url, ProviderContext) -> P,
    case: &TtsCase,
) {
    let streams = load(dir.as_ref(), "tts_stream").is_ok();
    for scheme in [ProxyScheme::Http, ProxyScheme::Socks5] {
        for streamed in [false, true] {
            let name = if streamed && streams {
                "tts_stream"
            } else {
                "tts_synthesis"
            };
            let server = replay_from(&dir, name).await;
            let proxy = ProxyServer::start(scheme, &server.url(), None).await;
            let (base_url, context) = proxied(&proxy, &server.url());
            let provider = build(base_url, context);
            if streamed {
                let (_, _, length) =
                    checks::streamed("common.outbound_proxy", &provider, case).await;
                assert!(length > 0, "common.outbound_proxy: the audio is empty");
            } else {
                checks::tts_synthesis(&provider, case).await;
            }
            assert_went_through(&proxy, &server.url());
        }
    }
}

/// Checks that `proxy` was asked for the provider's host and for nothing
/// else.
fn assert_went_through(proxy: &ProxyServer, server: &Url) {
    let host = format!("{PROXIED_HOST}:{}", server.port().unwrap_or_default());
    let asked = proxy.asked();
    assert!(
        !asked.is_empty() && asked.iter().all(|asked| *asked == host),
        "common.outbound_proxy: the proxy was asked for {asked:?}, not for {host} alone"
    );
}

/// The head of a request without the empty line that ends it, and what came
/// after it. `None` when the client leaves first.
async fn read_head(client: &mut TcpStream) -> Option<(String, Vec<u8>)> {
    let mut read = Vec::new();
    loop {
        let mut buffer = [0_u8; 4_096];
        let count = client.read(&mut buffer).await.ok().filter(|&n| n > 0)?;
        read.extend_from_slice(&buffer[..count]);
        if let Some(end) = read.windows(4).position(|four| four == b"\r\n\r\n") {
            let rest = read.split_off(end + 4);
            read.truncate(end);
            return Some((String::from_utf8_lossy(&read).into_owned(), rest));
        }
    }
}

/// One byte that says how many follow, and those.
async fn read_sized(client: &mut TcpStream) -> std::io::Result<Vec<u8>> {
    let mut bytes = vec![0; usize::from(client.read_u8().await?)];
    client.read_exact(&mut bytes).await?;
    Ok(bytes)
}

/// `text` in base64, for the one header the proxy compares.
fn basic(text: &str) -> String {
    const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    text.as_bytes()
        .chunks(3)
        .flat_map(|three| {
            let bits = (0..3).fold(0_usize, |bits, at| {
                bits << 8 | usize::from(three.get(at).copied().unwrap_or(0))
            });
            (0..4).map(move |at| {
                if at > three.len() {
                    '='
                } else {
                    char::from(DIGITS[bits >> (18 - 6 * at) & 63])
                }
            })
        })
        .collect()
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
