//! Pure-Rust LAN Nearby Quick Share discovery & consent-gated TCP file transfer engine.
//!
//! Architecture:
//! - Background UDP LAN beacon (`48720`) advertises `{ device_id, device_name, tcp_port }` every 3s
//!   only while Quick Share visibility is enabled.
//! - Ephemeral TCP listener receives incoming file transfer offers, surfaces a 4-digit PIN
//!   `IncomingShareOffer` for explicit user Accept / Decline consent, and sanitizes filenames
//!   with `Path::file_name()` before saving to the target directory.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tracing::{info, warn};

use crate::error::ServiceError;

/// Default UDP LAN discovery port for Halcyon Nearby Quick Share.
pub const QUICK_SHARE_UDP_PORT: u16 = 48720;

const MAX_SHARE_FILE_BYTES: u64 = 512 * 1024 * 1024; // 512 MiB safety cap

/// Discovered LAN Halcyon peer ready to receive files or clipboard beams.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuickSharePeer {
    pub device_id: String,
    pub device_name: String,
    pub ip: String,
    pub tcp_port: u16,
}

/// Incoming LAN transfer awaiting explicit user Accept / Decline confirmation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IncomingShareOffer {
    pub offer_id: u64,
    pub sender_name: String,
    pub file_name: String,
    pub file_size: u64,
    pub pin_code: String,
}

/// Live or completed Quick Share transfer status displayed in the Utilities drawer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuickShareTransferStatus {
    pub offer_id: u64,
    pub file_name: String,
    pub bytes_transferred: u64,
    pub total_bytes: u64,
    pub saved_path: Option<PathBuf>,
    pub error: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct UdpBeaconPacket {
    magic: String,
    device_id: String,
    device_name: String,
    tcp_port: u16,
}

#[derive(Debug, Serialize, Deserialize)]
struct TcpOfferHeader {
    sender_name: String,
    file_name: String,
    file_size: u64,
    pin_code: String,
}

struct PeerRecord {
    peer: QuickSharePeer,
    last_seen: Instant,
}

struct PendingOfferSlot {
    offer: IncomingShareOffer,
    responder: mpsc::Sender<bool>,
}

struct SharedQuickShareState {
    peers: Mutex<BTreeMap<String, PeerRecord>>,
    pending_offers: Mutex<BTreeMap<u64, PendingOfferSlot>>,
    transfers: Mutex<Vec<QuickShareTransferStatus>>,
    next_offer_id: AtomicU64,
}

/// Running LAN Nearby Quick Share daemon (UDP peer discovery + consent-gated TCP receiver).
pub struct QuickShareService {
    device_name: String,
    tcp_port: u16,
    enabled: Arc<AtomicBool>,
    running: Arc<AtomicBool>,
    shared: Arc<SharedQuickShareState>,
    tcp_handle: Option<JoinHandle<()>>,
    udp_handle: Option<JoinHandle<()>>,
}

impl QuickShareService {
    /// Spawns background TCP receiver & UDP LAN discovery threads.
    #[must_use]
    pub fn spawn(device_name: String, dest_dir: PathBuf, enabled: bool) -> Self {
        let shared = Arc::new(SharedQuickShareState {
            peers: Mutex::new(BTreeMap::new()),
            pending_offers: Mutex::new(BTreeMap::new()),
            transfers: Mutex::new(Vec::new()),
            next_offer_id: AtomicU64::new(1),
        });
        let enabled_flag = Arc::new(AtomicBool::new(enabled));
        let running = Arc::new(AtomicBool::new(true));

        let listener = TcpListener::bind("0.0.0.0:0").ok();
        let tcp_port = listener
            .as_ref()
            .and_then(|l| l.local_addr().ok())
            .map(|a| a.port())
            .unwrap_or(0);

        let tcp_handle = listener.map(|l| {
            let _ = l.set_nonblocking(true);
            let st = Arc::clone(&shared);
            let en = Arc::clone(&enabled_flag);
            let run = Arc::clone(&running);
            let dir = dest_dir.clone();
            thread::spawn(move || run_tcp_receiver(l, dir, st, en, run))
        });

        let device_id = format!("halcyon-{:04x}-{}", tcp_port, std::process::id());
        let udp_handle = if tcp_port != 0 {
            let st = Arc::clone(&shared);
            let en = Arc::clone(&enabled_flag);
            let run = Arc::clone(&running);
            let name = device_name.clone();
            Some(thread::spawn(move || {
                run_udp_discovery(device_id, name, tcp_port, st, en, run);
            }))
        } else {
            None
        };

        Self {
            device_name,
            tcp_port,
            enabled: enabled_flag,
            running,
            shared,
            tcp_handle,
            udp_handle,
        }
    }

    /// Local ephemeral TCP port listening for incoming Quick Share transfers (`0` if unavailable).
    #[must_use]
    pub const fn tcp_port(&self) -> u16 {
        self.tcp_port
    }

    /// Configured local device display name.
    #[must_use]
    pub fn device_name(&self) -> &str {
        &self.device_name
    }

    /// Enables or disables LAN visibility and incoming transfer acceptance.
    pub fn set_enabled(&self, enabled: bool) {
        self.enabled.store(enabled, Ordering::SeqCst);
    }

    /// Returns whether Quick Share visibility is currently enabled.
    #[must_use]
    pub fn is_enabled(&self) -> bool {
        self.enabled.load(Ordering::SeqCst)
    }

    /// Returns recently seen LAN peers (pruning stale beacons older than 12s).
    #[must_use]
    pub fn peers(&self) -> Vec<QuickSharePeer> {
        let now = Instant::now();
        if let Ok(mut guard) = self.shared.peers.lock() {
            guard.retain(|_, rec| {
                now.saturating_duration_since(rec.last_seen) < Duration::from_secs(12)
            });
            guard.values().map(|r| r.peer.clone()).collect()
        } else {
            Vec::new()
        }
    }

    /// Returns pending incoming file offers awaiting explicit user Accept / Decline.
    #[must_use]
    pub fn pending_offers(&self) -> Vec<IncomingShareOffer> {
        self.shared
            .pending_offers
            .lock()
            .map(|g| g.values().map(|s| s.offer.clone()).collect())
            .unwrap_or_default()
    }

    /// Returns recent transfer progress / completion records.
    #[must_use]
    pub fn active_transfers(&self) -> Vec<QuickShareTransferStatus> {
        self.shared
            .transfers
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    /// Approves (`accept = true`) or rejects (`accept = false`) a pending incoming offer.
    pub fn respond_to_offer(&self, offer_id: u64, accept: bool) -> bool {
        if let Ok(mut guard) = self.shared.pending_offers.lock() {
            if let Some(slot) = guard.remove(&offer_id) {
                let _ = slot.responder.send(accept);
                return true;
            }
        }
        false
    }

    /// Sends an in-memory payload (file or clipboard snippet) to a target LAN peer.
    /// Returns the 4-digit verification PIN on acceptance.
    pub fn send_bytes_to_peer(
        target: SocketAddr,
        sender_name: &str,
        file_name: &str,
        payload: &[u8],
    ) -> Result<String, ServiceError> {
        let clean_name = sanitize_filename(file_name);
        let pin_code = compute_pin_code(sender_name, &clean_name, payload.len() as u64);
        let mut stream =
            TcpStream::connect_timeout(&target, Duration::from_secs(5)).map_err(|e| {
                ServiceError::Io {
                    path: PathBuf::from(target.to_string()),
                    source: e,
                }
            })?;
        let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
        let _ = stream.set_write_timeout(Some(Duration::from_secs(30)));

        let header = TcpOfferHeader {
            sender_name: sender_name.to_string(),
            file_name: clean_name,
            file_size: payload.len() as u64,
            pin_code: pin_code.clone(),
        };
        let mut line = serde_json::to_string(&header)?;
        line.push('\n');
        stream
            .write_all(line.as_bytes())
            .map_err(|source| ServiceError::Io {
                path: PathBuf::from("quick-share-header"),
                source,
            })?;

        let mut ack = String::new();
        let mut reader = BufReader::new(stream.try_clone().map_err(|source| ServiceError::Io {
            path: PathBuf::from("quick-share-clone"),
            source,
        })?);
        reader
            .read_line(&mut ack)
            .map_err(|source| ServiceError::Io {
                path: PathBuf::from("quick-share-ack"),
                source,
            })?;

        if ack.trim() != "ACCEPT" {
            return Err(ServiceError::InvalidResponse(
                "peer declined Quick Share transfer".into(),
            ));
        }

        stream
            .write_all(payload)
            .map_err(|source| ServiceError::Io {
                path: PathBuf::from("quick-share-payload"),
                source,
            })?;
        let _ = stream.flush();
        Ok(pin_code)
    }
}

impl Drop for QuickShareService {
    fn drop(&mut self) {
        self.running.store(false, Ordering::SeqCst);
        if let Some(h) = self.tcp_handle.take() {
            let _ = h.join();
        }
        if let Some(h) = self.udp_handle.take() {
            let _ = h.join();
        }
    }
}

fn sanitize_filename(raw: &str) -> String {
    let base = Path::new(raw)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("shared-file.bin");
    let cleaned: String = base
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ' ') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = cleaned.trim().trim_matches('.');
    if trimmed.is_empty() {
        "shared-file.bin".to_string()
    } else {
        trimmed.to_string()
    }
}

fn compute_pin_code(sender: &str, file: &str, size: u64) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for b in sender.bytes().chain(file.bytes()).chain(size.to_le_bytes()) {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{:04}", hash % 10_000)
}

fn run_udp_discovery(
    device_id: String,
    device_name: String,
    tcp_port: u16,
    shared: Arc<SharedQuickShareState>,
    enabled: Arc<AtomicBool>,
    running: Arc<AtomicBool>,
) {
    let socket = UdpSocket::bind(("0.0.0.0", QUICK_SHARE_UDP_PORT))
        .or_else(|_| UdpSocket::bind("0.0.0.0:0"));
    let Ok(sock) = socket else {
        warn!("Quick Share UDP socket unavailable");
        return;
    };
    let _ = sock.set_broadcast(true);
    let _ = sock.set_read_timeout(Some(Duration::from_millis(250)));

    let beacon = UdpBeaconPacket {
        magic: "HALCYON_QS_V1".into(),
        device_id: device_id.clone(),
        device_name,
        tcp_port,
    };
    let beacon_bytes = serde_json::to_vec(&beacon).unwrap_or_default();
    let mut last_broadcast = Instant::now() - Duration::from_secs(5);
    let mut buf = [0u8; 1024];

    while running.load(Ordering::SeqCst) {
        if enabled.load(Ordering::SeqCst)
            && Instant::now().saturating_duration_since(last_broadcast) >= Duration::from_secs(3)
        {
            last_broadcast = Instant::now();
            let _ = sock.send_to(&beacon_bytes, ("255.255.255.255", QUICK_SHARE_UDP_PORT));
        }

        if let Ok((len, src)) = sock.recv_from(&mut buf) {
            if let Ok(pkt) = serde_json::from_slice::<UdpBeaconPacket>(&buf[..len]) {
                if pkt.magic == "HALCYON_QS_V1" && pkt.device_id != device_id && pkt.tcp_port > 0 {
                    if let Ok(mut guard) = shared.peers.lock() {
                        guard.insert(
                            pkt.device_id.clone(),
                            PeerRecord {
                                peer: QuickSharePeer {
                                    device_id: pkt.device_id,
                                    device_name: pkt.device_name,
                                    ip: src.ip().to_string(),
                                    tcp_port: pkt.tcp_port,
                                },
                                last_seen: Instant::now(),
                            },
                        );
                    }
                }
            }
        }
    }
}

fn run_tcp_receiver(
    listener: TcpListener,
    dest_dir: PathBuf,
    shared: Arc<SharedQuickShareState>,
    enabled: Arc<AtomicBool>,
    running: Arc<AtomicBool>,
) {
    while running.load(Ordering::SeqCst) {
        match listener.accept() {
            Ok((stream, _peer)) => {
                if !enabled.load(Ordering::SeqCst) {
                    continue;
                }
                let st = Arc::clone(&shared);
                let dir = dest_dir.clone();
                thread::spawn(move || handle_incoming_connection(stream, dir, st));
            }
            Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(60));
            }
            Err(_) => {
                thread::sleep(Duration::from_millis(120));
            }
        }
    }
}

fn handle_incoming_connection(
    mut stream: TcpStream,
    dest_dir: PathBuf,
    shared: Arc<SharedQuickShareState>,
) {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(30)));

    let Ok(read_clone) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(read_clone);
    let mut header_line = String::new();
    if reader.read_line(&mut header_line).is_err() {
        return;
    }

    let Ok(header) = serde_json::from_str::<TcpOfferHeader>(header_line.trim()) else {
        return;
    };
    if header.file_size > MAX_SHARE_FILE_BYTES {
        let _ = stream.write_all(b"DECLINE\n");
        return;
    }

    let safe_name = sanitize_filename(&header.file_name);
    let offer_id = shared.next_offer_id.fetch_add(1, Ordering::SeqCst);
    let (tx, rx) = mpsc::channel::<bool>();

    let offer = IncomingShareOffer {
        offer_id,
        sender_name: header.sender_name,
        file_name: safe_name.clone(),
        file_size: header.file_size,
        pin_code: header.pin_code,
    };

    if let Ok(mut guard) = shared.pending_offers.lock() {
        guard.insert(
            offer_id,
            PendingOfferSlot {
                offer,
                responder: tx,
            },
        );
    }

    // Wait up to 45s for explicit user Accept / Decline decision.
    let accepted = rx.recv_timeout(Duration::from_secs(45)).unwrap_or(false);
    if let Ok(mut guard) = shared.pending_offers.lock() {
        guard.remove(&offer_id);
    }

    if !accepted {
        let _ = stream.write_all(b"DECLINE\n");
        return;
    }

    if stream.write_all(b"ACCEPT\n").is_err() {
        return;
    }
    let _ = stream.flush();

    if let Ok(mut tr) = shared.transfers.lock() {
        tr.push(QuickShareTransferStatus {
            offer_id,
            file_name: safe_name.clone(),
            bytes_transferred: 0,
            total_bytes: header.file_size,
            saved_path: None,
            error: None,
        });
        if tr.len() > 8 {
            tr.remove(0);
        }
    }

    let _ = std::fs::create_dir_all(&dest_dir);
    let target_path = dest_dir.join(&safe_name);
    let mut out_file = match std::fs::File::create(&target_path) {
        Ok(f) => f,
        Err(err) => {
            update_transfer_error(&shared, offer_id, err.to_string());
            return;
        }
    };

    let mut remaining = header.file_size;
    let mut written: u64 = 0;
    let mut chunk = [0u8; 16384];
    while remaining > 0 {
        let to_read = remaining.min(chunk.len() as u64) as usize;
        match reader.read(&mut chunk[..to_read]) {
            Ok(0) => break,
            Ok(n) => {
                if let Err(err) = out_file.write_all(&chunk[..n]) {
                    update_transfer_error(&shared, offer_id, err.to_string());
                    return;
                }
                written += n as u64;
                remaining = remaining.saturating_sub(n as u64);
                if let Ok(mut tr) = shared.transfers.lock() {
                    if let Some(item) = tr.iter_mut().find(|t| t.offer_id == offer_id) {
                        item.bytes_transferred = written;
                    }
                }
            }
            Err(err) => {
                update_transfer_error(&shared, offer_id, err.to_string());
                return;
            }
        }
    }
    let _ = out_file.flush();
    if let Ok(mut tr) = shared.transfers.lock() {
        if let Some(item) = tr.iter_mut().find(|t| t.offer_id == offer_id) {
            item.bytes_transferred = written;
            item.saved_path = Some(target_path.clone());
        }
    }
    info!(path = %target_path.display(), bytes = written, "Quick Share transfer saved");
}

fn update_transfer_error(shared: &Arc<SharedQuickShareState>, offer_id: u64, err: String) {
    if let Ok(mut tr) = shared.transfers.lock() {
        if let Some(item) = tr.iter_mut().find(|t| t.offer_id == offer_id) {
            item.error = Some(err);
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn sanitizes_traversal_filenames_and_transfers_after_explicit_accept() {
        assert_eq!(sanitize_filename("../../evil.exe"), "evil.exe");
        let tmp = tempfile::tempdir().unwrap();
        let svc = QuickShareService::spawn("TestPC".into(), tmp.path().to_path_buf(), true);
        let port = svc.tcp_port();
        assert!(port > 0);

        let payload = b"Halcyon Liquid Quartz Quick Share test payload!";
        let target: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();
        let sender = thread::spawn(move || {
            QuickShareService::send_bytes_to_peer(target, "Laptop", "../notes.txt", payload)
        });

        let mut offer_id = None;
        for _ in 0..40 {
            let offers = svc.pending_offers();
            if let Some(first) = offers.first() {
                assert_eq!(first.file_name, "notes.txt");
                offer_id = Some(first.offer_id);
                break;
            }
            thread::sleep(Duration::from_millis(25));
        }
        let id = offer_id.expect("incoming offer arrived");
        assert!(svc.respond_to_offer(id, true));

        let pin = sender.join().unwrap().unwrap();
        assert_eq!(pin.len(), 4);

        // Wait briefly for receiver thread to flush file to disk.
        let expected = tmp.path().join("notes.txt");
        for _ in 0..30 {
            if expected.exists() {
                break;
            }
            thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(std::fs::read(&expected).unwrap(), payload);
    }
}
