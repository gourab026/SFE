// SPDX-License-Identifier: MIT

//! Sends chosen files to a phone on the same network. A share serves a page
//! at a secret address on this computer's private network address; the
//! phone opens it from a QR code and downloads the files. The share ends when
//! stopped, after [`LIFETIME`], or when it is dropped. A chosen folder is
//! sent as one zip; the phone never browses folders and never uploads.

mod folder;
mod http;
mod network;

use std::{
    fs::File,
    io::Write,
    net::{IpAddr, Ipv4Addr, Shutdown, TcpListener, TcpStream},
    os::unix::fs::FileExt,
    path::{Path, PathBuf},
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
const MAX_CONNECTIONS: usize = 16;
/// Keeps one device from taking every connection.
const MAX_CONNECTIONS_PER_PEER: usize = 4;
const HEAD_TIMEOUT: Duration = Duration::from_secs(10);
const WRITE_TIMEOUT: Duration = Duration::from_secs(15);
const CHUNK: usize = 64 * 1024;

#[derive(Debug, PartialEq, Eq)]
pub enum ShareError {
    /// No Wi-Fi or wired connection on a private network.
    NoNetwork,
    /// None of the chosen items is a file or folder that can be read.
    NothingToSend,
    /// A chosen folder holds more than [`MAX_FOLDER_BYTES`] or [`MAX_FOLDER_ENTRIES`].
    FolderTooLarge,
    /// The cache drive has no room to pack a chosen folder.
    NoSpace,
    /// Stopped while a folder was being packed.
    Cancelled,
    /// A chosen folder could not be packed.
    Folder(String),
    Network(String),
}

pub use folder::{MAX_BYTES as MAX_FOLDER_BYTES, MAX_ENTRIES as MAX_FOLDER_ENTRIES};

/// Where and for how long a share runs, and the flag that abandons packing.
pub(crate) struct Setup<'a> {
    pub(crate) address: Ipv4Addr,
    pub(crate) lifetime: Duration,
    pub(crate) peer_allowed: fn(IpAddr) -> bool,
    /// The folder that holds packed folders' unnamed zips.
    pub(crate) scratch: PathBuf,
    pub(crate) cancel: &'a AtomicBool,
}

static NEVER_CANCELLED: AtomicBool = AtomicBool::new(false);

fn scratch_dir() -> PathBuf {
    glib::user_cache_dir().join("sfe").join("phone-share")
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
    /// Setting `cancel` abandons a folder that is still being packed.
    pub fn start(paths: &[PathBuf], cancel: &AtomicBool) -> Result<Self, ShareError> {
        let address = private_address().ok_or(ShareError::NoNetwork)?;
        Self::start_with(
            paths,
            Setup {
                address,
                lifetime: LIFETIME,
                peer_allowed: network::is_private_peer,
                scratch: scratch_dir(),
                cancel,
            },
        )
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
        let setup = Setup {
            address,
            lifetime,
            peer_allowed,
            scratch: scratch_dir(),
            cancel: &NEVER_CANCELLED,
        };
        Self::start_with(paths, setup)
    }

    pub(crate) fn start_with(paths: &[PathBuf], setup: Setup<'_>) -> Result<Self, ShareError> {
        let Setup {
            address,
            lifetime,
            peer_allowed,
            ..
        } = setup;
        let files = offered(paths, &setup.scratch, setup.cancel)?;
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

/// The chosen files, each opened now, and each chosen folder packed as a zip.
fn offered(
    paths: &[PathBuf],
    scratch: &Path,
    cancel: &AtomicBool,
) -> Result<Vec<Offered>, ShareError> {
    let mut offered = Vec::new();
    for path in paths {
        let Some(file) = open_chosen(path) else {
            continue;
        };
        let Ok(metadata) = file.metadata() else {
            continue;
        };
        if metadata.is_file() {
            let Some(name) = path.file_name() else {
                continue;
            };
            let name = name.to_string_lossy().into_owned();
            offered.push(Offered { name, file });
        } else if metadata.is_dir() {
            let file = folder::pack(path, scratch, cancel).map_err(|error| match error {
                folder::PackError::TooLarge => ShareError::FolderTooLarge,
                folder::PackError::NoSpace => ShareError::NoSpace,
                folder::PackError::Cancelled => ShareError::Cancelled,
                folder::PackError::Io(reason) => ShareError::Folder(reason),
            })?;
            offered.push(Offered {
                name: folder::zip_name(path),
                file,
            });
        }
    }
    Ok(offered)
}

/// Opens what the user chose, following a link they picked, but never
/// waiting on a pipe or device.
fn open_chosen(path: &Path) -> Option<File> {
    use rustix::fs::{Mode, OFlags};
    let flags = OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NONBLOCK;
    rustix::fs::open(path, flags, Mode::empty())
        .ok()
        .map(File::from)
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
    let mut handlers: Vec<(IpAddr, JoinHandle<()>)> = Vec::new();
    while !served.stop.load(Ordering::SeqCst) && Instant::now() < expires {
        handlers.retain(|(_, handler)| !handler.is_finished());
        match listener.accept() {
            Ok((stream, peer))
                if peer_allowed(peer.ip())
                    && has_room(handlers.iter().map(|(open, _)| *open), peer.ip()) =>
            {
                let served = served.clone();
                if let Ok(handler) = std::thread::Builder::new()
                    .name("sfe-phone-share-request".into())
                    .spawn(move || serve(stream, &served))
                {
                    handlers.push((peer.ip(), handler));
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
    for (_, handler) in handlers {
        let _ = handler.join();
    }
    let _ = served.events.send(Event::Ended(reason));
    tracing::info!("phone share ended");
}

fn has_room(open: impl Iterator<Item = IpAddr>, peer: IpAddr) -> bool {
    let (total, own) = open.fold((0, 0), |(total, own), other| {
        (total + 1, own + usize::from(other == peer))
    });
    total < MAX_CONNECTIONS && own < MAX_CONNECTIONS_PER_PEER
}

fn serve(mut stream: TcpStream, served: &Served) {
    if stream.set_nonblocking(false).is_err()
        || stream.set_write_timeout(Some(WRITE_TIMEOUT)).is_err()
    {
        return;
    }
    let id = served.next_connection.fetch_add(1, Ordering::SeqCst);
    if let (Ok(mut open), Ok(copy)) = (served.open.lock(), stream.try_clone()) {
        open.push((id, copy));
    }
    // Stop shuts down the connections listed so far, which may not have included this one.
    if served.stop.load(Ordering::SeqCst) {
        let _ = stream.shutdown(Shutdown::Both);
        return;
    }
    answer(&mut stream, served);
    // The copy kept for Stop would hold the connection open; close it for the phone.
    let _ = stream.shutdown(Shutdown::Both);
    if let Ok(mut open) = served.open.lock() {
        open.retain(|(open_id, _)| *open_id != id);
    }
}

fn answer(stream: &mut TcpStream, served: &Served) {
    let Some(head) = http::read_head(stream, Instant::now() + HEAD_TIMEOUT) else {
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
