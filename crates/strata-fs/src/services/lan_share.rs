// SPDX-License-Identifier: MIT

//! Sends chosen files to a phone on the same network. A share serves a page
//! at a secret address on this computer's private network address; the
//! phone opens it from a QR code and downloads the files. The share ends when
//! stopped, after [`LIFETIME`], or when it is dropped. It never lists folders
//! and never accepts files.

mod http;
mod network;

use std::{
    fs::File,
    io::Write,
    net::{IpAddr, Ipv4Addr, Shutdown, TcpListener, TcpStream},
    os::unix::fs::FileExt,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

pub use network::{is_private, private_address};

/// How long a share stays open.
pub const LIFETIME: Duration = Duration::from_secs(10 * 60);
const MAX_CONNECTIONS: usize = 4;
const IO_TIMEOUT: Duration = Duration::from_secs(15);
const CHUNK: usize = 64 * 1024;

#[derive(Debug, PartialEq, Eq)]
pub enum ShareError {
    /// No Wi-Fi or wired connection on a private network.
    NoNetwork,
    /// None of the chosen items is a file that can be read.
    NothingToSend,
    Network(String),
}

#[derive(Debug, PartialEq, Eq)]
pub enum Event {
    /// A phone downloaded this file completely.
    Sent(String),
    Ended(EndReason),
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum EndReason {
    Stopped,
    Expired,
}

struct Offered {
    name: String,
    file: File,
}

struct Served {
    token: String,
    files: Vec<Offered>,
    stop: Arc<AtomicBool>,
    events: Sender<Event>,
    /// Connections being answered, so Stop can cut a slow download short.
    open: Mutex<Vec<(u64, TcpStream)>>,
    next_connection: AtomicU64,
}

pub struct Share {
    url: String,
    names: Vec<String>,
    expires: Instant,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
    events: Receiver<Event>,
}

impl Share {
    /// Shares the readable files among `paths` on this computer's private address.
    pub fn start(paths: &[PathBuf]) -> Result<Self, ShareError> {
        let address = private_address().ok_or(ShareError::NoNetwork)?;
        Self::start_at(paths, address, LIFETIME)
    }

    /// Shares on an address the caller picked, for `lifetime`; only private
    /// network peers are answered.
    pub fn start_at(
        paths: &[PathBuf],
        address: Ipv4Addr,
        lifetime: Duration,
    ) -> Result<Self, ShareError> {
        Self::start_on(paths, address, lifetime, network::is_private_peer)
    }

    pub(crate) fn start_on(
        paths: &[PathBuf],
        address: Ipv4Addr,
        lifetime: Duration,
        peer_allowed: fn(IpAddr) -> bool,
    ) -> Result<Self, ShareError> {
        let files = offered(paths);
        if files.is_empty() {
            return Err(ShareError::NothingToSend);
        }
        let listener = TcpListener::bind((address, 0))
            .and_then(|listener| listener.set_nonblocking(true).map(|()| listener))
            .map_err(|error| ShareError::Network(error.to_string()))?;
        let port = listener
            .local_addr()
            .map_err(|error| ShareError::Network(error.to_string()))?
            .port();
        let token = new_token().ok_or_else(|| ShareError::Network("no randomness".into()))?;
        let url = format!("http://{address}:{port}/{token}/");
        let names = files.iter().map(|file| file.name.clone()).collect();
        let stop = Arc::new(AtomicBool::new(false));
        let (sender, events) = mpsc::channel();
        let served = Arc::new(Served {
            token,
            files,
            stop: stop.clone(),
            events: sender,
            open: Mutex::new(Vec::new()),
            next_connection: AtomicU64::new(0),
        });
        let expires = Instant::now() + lifetime;
        let worker = std::thread::Builder::new()
            .name("sfe-phone-share".into())
            .spawn(move || accept_until(&listener, &served, expires, peer_allowed))
            .map_err(|error| ShareError::Network(error.to_string()))?;
        tracing::info!(port, "phone share started");
        Ok(Self {
            url,
            names,
            expires,
            stop,
            worker: Some(worker),
            events,
        })
    }

    /// The secret address; anyone who has it can download the files until the share ends.
    pub fn url(&self) -> &str {
        &self.url
    }

    pub fn file_names(&self) -> &[String] {
        &self.names
    }

    pub fn expires(&self) -> Instant {
        self.expires
    }

    pub fn next_event(&self) -> Option<Event> {
        self.events.try_recv().ok()
    }

    /// Closes the address and any download in progress, and waits for the server to end.
    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }

    pub fn is_running(&self) -> bool {
        self.worker
            .as_ref()
            .is_some_and(|worker| !worker.is_finished())
    }
}

impl Drop for Share {
    fn drop(&mut self) {
        self.stop();
    }
}

fn offered(paths: &[PathBuf]) -> Vec<Offered> {
    paths
        .iter()
        .filter_map(|path| {
            let file = File::open(path).ok()?;
            if !file.metadata().ok()?.is_file() {
                return None;
            }
            let name = path.file_name()?.to_string_lossy().into_owned();
            Some(Offered { name, file })
        })
        .collect()
}

/// 128 random bits, written as 32 hex digits.
fn new_token() -> Option<String> {
    use ring::rand::SecureRandom;
    let mut bytes = [0u8; 16];
    ring::rand::SystemRandom::new().fill(&mut bytes).ok()?;
    Some(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

fn accept_until(
    listener: &TcpListener,
    served: &Arc<Served>,
    expires: Instant,
    peer_allowed: fn(IpAddr) -> bool,
) {
    let mut handlers: Vec<JoinHandle<()>> = Vec::new();
    while !served.stop.load(Ordering::SeqCst) && Instant::now() < expires {
        handlers.retain(|handler| !handler.is_finished());
        match listener.accept() {
            Ok((stream, peer)) if peer_allowed(peer.ip()) && handlers.len() < MAX_CONNECTIONS => {
                let served = served.clone();
                if let Ok(handler) = std::thread::Builder::new()
                    .name("sfe-phone-share-request".into())
                    .spawn(move || serve(stream, &served))
                {
                    handlers.push(handler);
                }
            }
            Ok(_) => {}
            Err(_) => std::thread::sleep(Duration::from_millis(50)),
        }
    }
    let reason = if served.stop.swap(true, Ordering::SeqCst) {
        EndReason::Stopped
    } else {
        EndReason::Expired
    };
    // Unblocks downloads waiting on a slow phone, so the share ends at once.
    let open = served
        .open
        .lock()
        .map(|mut open| std::mem::take(&mut *open));
    for (_, stream) in open.unwrap_or_default() {
        let _ = stream.shutdown(Shutdown::Both);
    }
    for handler in handlers {
        let _ = handler.join();
    }
    let _ = served.events.send(Event::Ended(reason));
    tracing::info!("phone share ended");
}

fn serve(mut stream: TcpStream, served: &Served) {
    if stream.set_nonblocking(false).is_err()
        || stream.set_read_timeout(Some(IO_TIMEOUT)).is_err()
        || stream.set_write_timeout(Some(IO_TIMEOUT)).is_err()
    {
        return;
    }
    let id = served.next_connection.fetch_add(1, Ordering::SeqCst);
    if let (Ok(mut open), Ok(copy)) = (served.open.lock(), stream.try_clone()) {
        open.push((id, copy));
    }
    answer(&mut stream, served);
    // The copy kept for Stop would hold the connection open; close it for the phone.
    let _ = stream.shutdown(Shutdown::Both);
    if let Ok(mut open) = served.open.lock() {
        open.retain(|(open_id, _)| *open_id != id);
    }
}

fn answer(stream: &mut TcpStream, served: &Served) {
    let Some(head) = http::read_head(stream) else {
        return;
    };
    let (method, target) = match http::parse(&head) {
        http::Request::Valid { method, target } => (method, target),
        http::Request::Unsupported => return reply(stream, "405 Method Not Allowed"),
        http::Request::Malformed => return reply(stream, "400 Bad Request"),
    };
    match http::route(&target, &served.token, served.files.len()) {
        http::Route::Index => send_index(stream, served, &method),
        http::Route::File(index) => send_file(stream, served, index, &method),
        http::Route::NotFound => reply(stream, "404 Not Found"),
    }
}

fn reply(stream: &mut TcpStream, status: &str) {
    let body = status.as_bytes();
    let head = http::response_head(status, "text/plain; charset=utf-8", body.len() as u64, &[]);
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(body);
}

fn send_index(stream: &mut TcpStream, served: &Served, method: &http::Method) {
    let files: Vec<(String, u64)> = served
        .files
        .iter()
        .map(|offered| {
            let size = offered.file.metadata().map(|metadata| metadata.len());
            (offered.name.clone(), size.unwrap_or(0))
        })
        .collect();
    let page = http::index_page(&served.token, &files);
    let head = http::response_head(
        "200 OK",
        "text/html; charset=utf-8",
        page.len() as u64,
        &[http::PAGE_POLICY.to_owned()],
    );
    if stream.write_all(head.as_bytes()).is_ok() && *method == http::Method::Get {
        let _ = stream.write_all(page.as_bytes());
    }
}

fn send_file(stream: &mut TcpStream, served: &Served, index: usize, method: &http::Method) {
    let offered = &served.files[index];
    let Ok(length) = offered.file.metadata().map(|metadata| metadata.len()) else {
        return reply(stream, "404 Not Found");
    };
    let head = http::response_head(
        "200 OK",
        "application/octet-stream",
        length,
        &[http::disposition(&offered.name)],
    );
    if stream.write_all(head.as_bytes()).is_err() || *method == http::Method::Head {
        return;
    }
    let mut buffer = vec![0u8; CHUNK];
    let mut sent = 0u64;
    while sent < length {
        if served.stop.load(Ordering::SeqCst) {
            return;
        }
        let want = usize::try_from(length - sent).map_or(CHUNK, |left| left.min(CHUNK));
        let read = match offered.file.read_at(&mut buffer[..want], sent) {
            Ok(0) | Err(_) => return,
            Ok(read) => read,
        };
        if stream.write_all(&buffer[..read]).is_err() {
            return;
        }
        sent += read as u64;
    }
    let _ = served.events.send(Event::Sent(offered.name.clone()));
}

#[cfg(test)]
mod tests;
