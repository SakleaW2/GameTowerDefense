use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::model::{
    BiomeKind, BotDifficulty, GameMode, MapLayout, PlayerAction, SimSnapshot, SkinId, MAX_PLAYERS,
};
use crate::theme::VisualTheme;

/// Collapses stale queued `Snapshot` packets into only the newest snapshot while keeping control packets ordered.
fn coalesce_outgoing_batch(first: NetPacket, rx: &mpsc::Receiver<NetPacket>) -> Vec<NetPacket> {
    let mut before: Vec<NetPacket> = Vec::new();
    let mut latest_snap: Option<NetPacket> = None;
    let mut after: Vec<NetPacket> = Vec::new();

    let mut push_pkt = |pkt: NetPacket| match pkt {
        snap @ NetPacket::Snapshot(_) => {
            if !after.is_empty() {
                before.append(&mut after);
            }
            latest_snap = Some(snap);
        }
        other => {
            if matches!(
                other,
                NetPacket::MatchStarted { .. }
                    | NetPacket::HostClosed
                    | NetPacket::ReturnToLobby(_)
            ) {
                latest_snap = None;
            }
            if latest_snap.is_some() {
                after.push(other);
            } else {
                before.push(other);
            }
        }
    };

    push_pkt(first);
    while let Ok(next) = rx.try_recv() {
        push_pkt(next);
    }
    if let Some(s) = latest_snap {
        before.push(s);
    }
    before.extend(after);
    before
}

fn write_packet_line(w: &mut BufWriter<TcpStream>, pkt: &NetPacket) -> std::io::Result<()> {
    let mut line = serde_json::to_string(pkt)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    line.push('\n');
    w.write_all(line.as_bytes())
}

pub const DISCOVERY_PORT_START: u16 = 41234;
pub const DISCOVERY_PORT_END: u16 = 41238;
pub const DEFAULT_TCP_PORT: u16 = 41235;
const DISCOVER_MAGIC: &[u8] = b"BASTION_TD_DISCOVER_V1";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LobbyPlayerInfo {
    pub slot: u8,
    pub name: String,
    pub is_host: bool,
    pub is_bot: bool,
    pub bot_difficulty: BotDifficulty,
    pub ready: bool,
    #[serde(default)]
    pub skin: SkinId,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LobbyStateView {
    pub lobby_name: String,
    pub players: Vec<LobbyPlayerInfo>,
    pub max_players: u8,
    pub mode: GameMode,
    pub theme: VisualTheme,
    #[serde(default)]
    pub layout: MapLayout,
    #[serde(default)]
    pub biome: BiomeKind,
    pub starting_gold: i32,
    pub starting_hp: i32,
    #[serde(default)]
    pub time_limit: crate::model::MatchTimeLimit,
    pub in_match: bool,
    pub chat: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoveredLobby {
    pub lobby_name: String,
    pub host_name: String,
    pub tcp_port: u16,
    pub mode: GameMode,
    pub theme: VisualTheme,
    #[serde(default)]
    pub layout: MapLayout,
    #[serde(default)]
    pub biome: BiomeKind,
    pub player_count: u8,
    pub max_players: u8,
    pub in_match: bool,
}

#[derive(Debug, Clone)]
pub struct DiscoveredLobbyEntry {
    pub addr_ip: String,
    pub info: DiscoveredLobby,
    pub ping_ms: Option<u32>,
    discovery_addr: SocketAddr,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum NetPacket {
    JoinRequest {
        player_name: String,
        #[serde(default)]
        skin: SkinId,
    },
    SetReady { ready: bool },
    SetSkin { skin: SkinId },
    Chat { text: String },
    Action(PlayerAction),
    TogglePause,
    SetPause { paused: bool },
    Ping { nonce: u64 },
    Pong { nonce: u64 },
    Leave,

    Welcome { assigned_slot: u8, lobby: LobbyStateView },
    JoinRejected { reason: String },
    LobbyState(LobbyStateView),
    MatchStarted { your_slot: u8, snapshot: SimSnapshot },
    Snapshot(SimSnapshot),
    ActionRejected { reason: String },
    ReturnToLobby(LobbyStateView),
    HostClosed,
}

pub enum HostNetEvent {
    GuestJoined { client_id: u32, name: String, skin: SkinId },
    GuestLeft { client_id: u32 },
    Packet { client_id: u32, packet: NetPacket },
}

pub enum ClientNetEvent {
    Connected,
    ConnectFailed(String),
    Packet(NetPacket),
    Disconnected(String),
}

pub fn detect_local_ip() -> String {
    let probes = ["192.168.1.1:80", "10.0.0.1:80", "172.16.0.1:80", "8.8.8.8:80"];
    for target in probes {
        if let Ok(sock) = UdpSocket::bind("0.0.0.0:0") {
            if sock.connect(target).is_ok() {
                if let Ok(addr) = sock.local_addr() {
                    if let IpAddr::V4(v4) = addr.ip() {
                        if !v4.is_loopback() && !v4.is_unspecified() {
                            return v4.to_string();
                        }
                    }
                }
            }
        }
    }
    "127.0.0.1".to_string()
}

pub fn spawn_lan_scan() -> mpsc::Receiver<Vec<DiscoveredLobbyEntry>> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut results = Vec::new();
        let mut seen: HashSet<(String, u16)> = HashSet::new();

        if let Ok(sock) = UdpSocket::bind("0.0.0.0:0") {
            let _ = sock.set_broadcast(true);
            let _ = sock.set_read_timeout(Some(Duration::from_millis(80)));

            let mut targets: Vec<Ipv4Addr> = vec![Ipv4Addr::BROADCAST, Ipv4Addr::LOCALHOST];
            if let Ok(local_v4) = detect_local_ip().parse::<Ipv4Addr>() {
                let oct = local_v4.octets();
                targets.push(Ipv4Addr::new(oct[0], oct[1], oct[2], 255));
            }

            let send_probes = |s: &UdpSocket, list: &[Ipv4Addr]| {
                for &ip in list {
                    for port in DISCOVERY_PORT_START..=DISCOVERY_PORT_END {
                        let addr = SocketAddr::new(IpAddr::V4(ip), port);
                        let _ = s.send_to(DISCOVER_MAGIC, addr);
                    }
                }
            };

            send_probes(&sock, &targets);
            let mut resent = false;
            let start_t = Instant::now();
            let deadline = start_t + Duration::from_millis(520);
            let mut buf = [0u8; 2048];
            while Instant::now() < deadline {
                if !resent && start_t.elapsed() >= Duration::from_millis(160) {
                    send_probes(&sock, &targets);
                    resent = true;
                }
                match sock.recv_from(&mut buf) {
                    Ok((len, src)) => {
                        if let Ok(info) = serde_json::from_slice::<DiscoveredLobby>(&buf[..len]) {
                            let ip_str = src.ip().to_string();
                            if seen.insert((ip_str.clone(), info.tcp_port)) {
                                results.push(DiscoveredLobbyEntry {
                                    addr_ip: ip_str,
                                    info,
                                    ping_ms: None,
                                    discovery_addr: src,
                                });
                            }
                        }
                    }
                    Err(_) => {}
                }
            }
        }

        // Measure each lobby on a fresh unicast socket so broadcast replies are not
        // confused with latency measurements. The scan remains off the UI thread.
        for entry in &mut results {
            if let Ok(probe) = UdpSocket::bind("0.0.0.0:0") {
                let _ = probe.set_read_timeout(Some(Duration::from_millis(150)));
                if probe.connect(entry.discovery_addr).is_ok() {
                    let start = Instant::now();
                    let mut buf = [0u8; 2048];
                    if probe.send(DISCOVER_MAGIC).is_ok() {
                        if let Ok(len) = probe.recv(&mut buf) {
                            if serde_json::from_slice::<DiscoveredLobby>(&buf[..len]).is_ok() {
                                entry.ping_ms = Some(start.elapsed().as_millis().min(u32::MAX as u128) as u32);
                            }
                        }
                    }
                }
            }
        }

        let _ = tx.send(results);
    });
    rx
}

pub struct HostNet {
    pub tcp_port: u16,
    pub local_ip: String,
    stop: Arc<AtomicBool>,
    banner: Arc<Mutex<DiscoveredLobby>>,
    guests: Arc<Mutex<HashMap<u32, mpsc::Sender<NetPacket>>>>,
    events_rx: mpsc::Receiver<HostNetEvent>,
}

impl HostNet {
    pub fn start(initial_banner: DiscoveredLobby) -> Result<Self, String> {
        let mut bound_listener = None;
        let mut chosen_port = DEFAULT_TCP_PORT;
        for port in DEFAULT_TCP_PORT..=(DEFAULT_TCP_PORT + 15) {
            if let Ok(l) = TcpListener::bind(("0.0.0.0", port)) {
                chosen_port = port;
                bound_listener = Some(l);
                break;
            }
        }
        let listener = bound_listener.ok_or_else(|| {
            "Не удалось открыть TCP-порт для лобби (заняты порты 41235..41250)".to_string()
        })?;
        let _ = listener.set_nonblocking(true);

        let mut banner_val = initial_banner;
        banner_val.tcp_port = chosen_port;

        let stop = Arc::new(AtomicBool::new(false));
        let banner = Arc::new(Mutex::new(banner_val));
        let guests: Arc<Mutex<HashMap<u32, mpsc::Sender<NetPacket>>>> =
            Arc::new(Mutex::new(HashMap::new()));
        let next_client_id = Arc::new(AtomicU32::new(1));
        let (ev_tx, ev_rx) = mpsc::channel();

        // Bind UDP discovery socket synchronously before returning so scans immediately succeed
        let mut udp_sock = None;
        for port in DISCOVERY_PORT_START..=DISCOVERY_PORT_END {
            if let Ok(s) = UdpSocket::bind(("0.0.0.0", port)) {
                let _ = s.set_read_timeout(Some(Duration::from_millis(120)));
                udp_sock = Some(s);
                break;
            }
        }
        if let Some(sock) = udp_sock {
            let stop_udp = Arc::clone(&stop);
            let banner_udp = Arc::clone(&banner);
            thread::spawn(move || {
                let mut buf = [0u8; 512];
                while !stop_udp.load(Ordering::Relaxed) {
                    if let Ok((len, src)) = sock.recv_from(&mut buf) {
                        if &buf[..len] == DISCOVER_MAGIC {
                            if let Ok(guard) = banner_udp.lock() {
                                if let Ok(payload) = serde_json::to_vec(&*guard) {
                                    let _ = sock.send_to(&payload, src);
                                }
                            }
                        }
                    }
                }
            });
        }

        // TCP accept loop thread (supports up to MAX_PLAYERS - 1 simultaneous guests)
        {
            let stop_tcp = Arc::clone(&stop);
            let guests_ref = Arc::clone(&guests);
            let next_id_ref = Arc::clone(&next_client_id);
            let ev_tx_tcp = ev_tx.clone();
            thread::spawn(move || {
                while !stop_tcp.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((stream, _addr)) => {
                            let active_conns =
                                guests_ref.lock().map(|g| g.len()).unwrap_or(MAX_PLAYERS * 2);
                            if active_conns >= MAX_PLAYERS * 2 {
                                drop(stream);
                                continue;
                            }
                            let client_id = next_id_ref.fetch_add(1, Ordering::Relaxed);
                            Self::handle_guest_stream(
                                client_id,
                                stream,
                                Arc::clone(&stop_tcp),
                                Arc::clone(&guests_ref),
                                ev_tx_tcp.clone(),
                            );
                        }
                        Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(35));
                        }
                        Err(_) => {
                            thread::sleep(Duration::from_millis(80));
                        }
                    }
                }
            });
        }

        Ok(Self {
            tcp_port: chosen_port,
            local_ip: detect_local_ip(),
            stop,
            banner,
            guests,
            events_rx: ev_rx,
        })
    }

    fn handle_guest_stream(
        client_id: u32,
        stream: TcpStream,
        stop: Arc<AtomicBool>,
        guests_map: Arc<Mutex<HashMap<u32, mpsc::Sender<NetPacket>>>>,
        ev_tx: mpsc::Sender<HostNetEvent>,
    ) {
        let _ = stream.set_nonblocking(false);
        let _ = stream.set_nodelay(true);
        let _ = stream.set_read_timeout(Some(Duration::from_millis(200)));

        let Ok(writer_stream) = stream.try_clone() else {
            return;
        };
        let (out_tx, out_rx) = mpsc::channel::<NetPacket>();
        if let Ok(mut map) = guests_map.lock() {
            map.insert(client_id, out_tx);
        }

        let stop_write = Arc::clone(&stop);
        let conn_alive = Arc::new(AtomicBool::new(true));
        let conn_alive_w = Arc::clone(&conn_alive);

        // Writer thread (BufWriter + snapshot coalescing for 50-60 FPS zero-backlog streaming)
        thread::spawn(move || {
            let mut w = BufWriter::with_capacity(64 * 1024, writer_stream);
            while !stop_write.load(Ordering::Relaxed) && conn_alive_w.load(Ordering::Relaxed) {
                match out_rx.recv_timeout(Duration::from_millis(80)) {
                    Ok(first) => {
                        let batch = coalesce_outgoing_batch(first, &out_rx);
                        let mut failed = false;
                        for pkt in &batch {
                            if write_packet_line(&mut w, pkt).is_err() {
                                failed = true;
                                break;
                            }
                        }
                        if failed || w.flush().is_err() {
                            break;
                        }
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }
            }
            conn_alive_w.store(false, Ordering::Relaxed);
        });

        // Reader thread
        thread::spawn(move || {
            let mut reader = BufReader::new(stream);
            let mut line = String::new();
            let mut joined = false;
            while !stop.load(Ordering::Relaxed) && conn_alive.load(Ordering::Relaxed) {
                line.clear();
                match reader.read_line(&mut line) {
                    Ok(0) => break,
                    Ok(_) => {
                        let trimmed = line.trim();
                        if trimmed.is_empty() {
                            continue;
                        }
                        if let Ok(pkt) = serde_json::from_str::<NetPacket>(trimmed) {
                            match &pkt {
                                NetPacket::JoinRequest { player_name, skin } if !joined => {
                                    joined = true;
                                    let _ = ev_tx.send(HostNetEvent::GuestJoined {
                                        client_id,
                                        name: player_name.clone(),
                                        skin: *skin,
                                    });
                                }
                                NetPacket::Leave => break,
                                _ if joined => {
                                    let _ = ev_tx.send(HostNetEvent::Packet {
                                        client_id,
                                        packet: pkt,
                                    });
                                }
                                _ => {}
                            }
                        }
                    }
                    Err(ref e)
                        if e.kind() == std::io::ErrorKind::WouldBlock
                            || e.kind() == std::io::ErrorKind::TimedOut => {}
                    Err(_) => break,
                }
            }

            conn_alive.store(false, Ordering::Relaxed);
            if let Ok(mut map) = guests_map.lock() {
                map.remove(&client_id);
            }
            if joined {
                let _ = ev_tx.send(HostNetEvent::GuestLeft { client_id });
            }
        });
    }

    pub fn update_banner(&self, updated: DiscoveredLobby) {
        if let Ok(mut g) = self.banner.lock() {
            let port = g.tcp_port;
            *g = updated;
            g.tcp_port = port;
        }
    }

    pub fn send_to_guest(&self, client_id: u32, pkt: NetPacket) {
        if let Ok(map) = self.guests.lock() {
            if let Some(tx) = map.get(&client_id) {
                let _ = tx.send(pkt);
            }
        }
    }

    pub fn broadcast(&self, pkt: NetPacket) {
        if let Ok(map) = self.guests.lock() {
            for tx in map.values() {
                let _ = tx.send(pkt.clone());
            }
        }
    }

    pub fn kick_guest(&self, client_id: u32, reason: String) {
        if let Ok(mut map) = self.guests.lock() {
            if let Some(tx) = map.remove(&client_id) {
                let _ = tx.send(NetPacket::JoinRejected { reason });
            }
        }
    }

    pub fn poll_events(&self) -> Vec<HostNetEvent> {
        let mut out = Vec::new();
        while let Ok(ev) = self.events_rx.try_recv() {
            out.push(ev);
        }
        out
    }

    pub fn shutdown(&self) {
        if let Ok(mut map) = self.guests.lock() {
            for (_, tx) in map.drain() {
                let _ = tx.send(NetPacket::HostClosed);
            }
        }
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Drop for HostNet {
    fn drop(&mut self) {
        self.shutdown();
    }
}

pub struct ClientNet {
    stop: Arc<AtomicBool>,
    out_tx: mpsc::Sender<NetPacket>,
    events_rx: mpsc::Receiver<ClientNetEvent>,
}

impl ClientNet {
    pub fn connect(addr_str: String, player_name: String, skin: SkinId) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let (out_tx, out_rx) = mpsc::channel::<NetPacket>();
        let (ev_tx, ev_rx) = mpsc::channel::<ClientNetEvent>();
        let pong_tx = out_tx.clone();

        let stop_bg = Arc::clone(&stop);
        thread::spawn(move || {
            let parsed: Result<SocketAddr, _> = addr_str.parse();
            let stream_res = match parsed {
                Ok(sa) => TcpStream::connect_timeout(&sa, Duration::from_secs(3)),
                Err(_) => TcpStream::connect(&addr_str),
            };
            let stream = match stream_res {
                Ok(s) => s,
                Err(e) => {
                    let _ = ev_tx.send(ClientNetEvent::ConnectFailed(format!(
                        "Ошибка подключения: {}",
                        e
                    )));
                    return;
                }
            };

            let _ = stream.set_nodelay(true);
            let _ = stream.set_read_timeout(Some(Duration::from_millis(200)));
            let Ok(mut write_stream) = stream.try_clone() else {
                let _ = ev_tx.send(ClientNetEvent::ConnectFailed(
                    "Не удалось клонировать TCP-поток".to_string(),
                ));
                return;
            };

            // Send initial JoinRequest
            if let Ok(mut init_line) =
                serde_json::to_string(&NetPacket::JoinRequest { player_name, skin })
            {
                init_line.push('\n');
                if write_stream.write_all(init_line.as_bytes()).is_err() {
                    let _ = ev_tx.send(ClientNetEvent::ConnectFailed(
                        "Не удалось отправить запрос входа".to_string(),
                    ));
                    return;
                }
            }

            let _ = ev_tx.send(ClientNetEvent::Connected);

            let alive = Arc::new(AtomicBool::new(true));
            let alive_w = Arc::clone(&alive);
            let stop_w = Arc::clone(&stop_bg);

            thread::spawn(move || {
                let mut w = BufWriter::new(write_stream);
                while !stop_w.load(Ordering::Relaxed) && alive_w.load(Ordering::Relaxed) {
                    match out_rx.recv_timeout(Duration::from_millis(80)) {
                        Ok(first) => {
                            let batch = coalesce_outgoing_batch(first, &out_rx);
                            let mut failed = false;
                            for pkt in &batch {
                                if write_packet_line(&mut w, pkt).is_err() {
                                    failed = true;
                                    break;
                                }
                            }
                            if failed || w.flush().is_err() {
                                break;
                            }
                        }
                        Err(mpsc::RecvTimeoutError::Timeout) => {}
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    }
                }
                alive_w.store(false, Ordering::Relaxed);
            });

            let mut reader = BufReader::new(stream);
            let mut line = String::new();
            let mut reason = "Соединение с хостом разорвано".to_string();
            while !stop_bg.load(Ordering::Relaxed) && alive.load(Ordering::Relaxed) {
                line.clear();
                match reader.read_line(&mut line) {
                    Ok(0) => break,
                    Ok(_) => {
                        let trimmed = line.trim();
                        if trimmed.is_empty() {
                            continue;
                        }
                        if let Ok(pkt) = serde_json::from_str::<NetPacket>(trimmed) {
                            match &pkt {
                                NetPacket::Ping { nonce } => {
                                    let _ = pong_tx.send(NetPacket::Pong { nonce: *nonce });
                                }
                                NetPacket::HostClosed => {
                                    reason = "Хост закрыл лобби".to_string();
                                    let _ = ev_tx.send(ClientNetEvent::Packet(pkt));
                                    break;
                                }
                                NetPacket::JoinRejected { reason: rej } => {
                                    reason = rej.clone();
                                    let _ = ev_tx.send(ClientNetEvent::Packet(pkt));
                                    break;
                                }
                                _ => {
                                    let _ = ev_tx.send(ClientNetEvent::Packet(pkt));
                                }
                            }
                        }
                    }
                    Err(ref e)
                        if e.kind() == std::io::ErrorKind::WouldBlock
                            || e.kind() == std::io::ErrorKind::TimedOut => {}
                    Err(_) => break,
                }
            }
            alive.store(false, Ordering::Relaxed);
            if !stop_bg.load(Ordering::Relaxed) {
                let _ = ev_tx.send(ClientNetEvent::Disconnected(reason));
            }
        });

        Self {
            stop,
            out_tx,
            events_rx: ev_rx,
        }
    }

    pub fn send(&self, pkt: NetPacket) {
        let _ = self.out_tx.send(pkt);
    }

    pub fn poll_events(&self) -> Vec<ClientNetEvent> {
        let mut out = Vec::new();
        while let Ok(ev) = self.events_rx.try_recv() {
            out.push(ev);
        }
        out
    }

    pub fn disconnect(&self) {
        let _ = self.out_tx.send(NetPacket::Leave);
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Drop for ClientNet {
    fn drop(&mut self) {
        self.disconnect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{PlayerAction, TowerKind};
    use crate::theme::VisualTheme;

    #[test]
    fn test_host_discovery_and_tcp_join() {
        let host = HostNet::start(DiscoveredLobby {
            lobby_name: "College Test Lobby".to_string(),
            host_name: "HostPC".to_string(),
            tcp_port: DEFAULT_TCP_PORT,
            mode: GameMode::TugOfWar,
            theme: VisualTheme::Fantasy,
            layout: MapLayout::Snake,
            biome: BiomeKind::Forest,
            player_count: 1,
            max_players: MAX_PLAYERS as u8,
            in_match: false,
        })
        .expect("HostNet::start should succeed");

        // 1. Verify LAN discovery finds the host on localhost
        let rx = spawn_lan_scan();
        let found = rx
            .recv_timeout(Duration::from_secs(3))
            .expect("scan should return");
        assert!(
            found
                .iter()
                .any(|e| e.info.lobby_name == "College Test Lobby" && e.info.tcp_port == host.tcp_port),
            "Expected lobby in LAN scan results: {:?}",
            found.iter().map(|e| &e.info.lobby_name).collect::<Vec<_>>()
        );
        assert!(found.iter().any(|e| e.info.tcp_port == host.tcp_port && e.ping_ms.is_some()), "LAN latency probe should receive a response");

        // 2. Connect 2 Clients concurrently over TCP and exchange lobby/action packets
        let client1 = ClientNet::connect(
            format!("127.0.0.1:{}", host.tcp_port),
            "GuestPC_1".to_string(),
            SkinId::SilverChrome,
        );
        let client2 = ClientNet::connect(
            format!("127.0.0.1:{}", host.tcp_port),
            "GuestPC_2".to_string(),
            SkinId::GoldImperial,
        );

        let mut joined_names: Vec<String> = Vec::new();
        let mut joined_ids = Vec::new();
        let deadline = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline && joined_names.len() < 2 {
            for ev in host.poll_events() {
                if let HostNetEvent::GuestJoined { client_id, name, .. } = ev {
                    joined_names.push(name);
                    joined_ids.push(client_id);
                }
            }
            thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(joined_names.len(), 2, "Host should accept both concurrent guests");

        for id in &joined_ids { host.send_to_guest(*id, NetPacket::Ping { nonce: 42 }); }
        let mut pong_ids = HashSet::new();
        let deadline = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline && pong_ids.len() < 2 {
            for ev in host.poll_events() {
                if let HostNetEvent::Packet { client_id, packet: NetPacket::Pong { nonce: 42 } } = ev {
                    pong_ids.insert(client_id);
                }
            }
            thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(pong_ids.len(), 2, "Both clients must reply to the host's latency probe");

        client1.send(NetPacket::Action(PlayerAction::BuildTower {
            x: 12.5,
            y: 4.5,
            kind: TowerKind::Rapid,
        }));
        client2.send(NetPacket::Action(PlayerAction::BuildTower {
            x: 6.5,
            y: 3.5,
            kind: TowerKind::Splash,
        }));

        let mut got_actions = 0usize;
        let deadline2 = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline2 && got_actions < 2 {
            for ev in host.poll_events() {
                if let HostNetEvent::Packet {
                    packet: NetPacket::Action(PlayerAction::BuildTower { .. }),
                    ..
                } = ev
                {
                    got_actions += 1;
                }
            }
            thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(got_actions, 2, "Host should receive BuildTower actions from both clients");
    }

    #[test]
    fn snapshot_coalescing_keeps_only_newest_snapshot_and_preserves_controls() {
        let (tx, rx) = mpsc::channel();
        let sim = crate::sim::GameSim::new(crate::model::MatchConfig::default());
        let make_snap = |tick: u64| {
            let mut s = sim.snapshot();
            s.tick = tick;
            NetPacket::Snapshot(s)
        };
        let first = make_snap(1);
        tx.send(make_snap(2)).unwrap();
        tx.send(NetPacket::ActionRejected {
            reason: "limit".to_string(),
        })
        .unwrap();
        tx.send(make_snap(3)).unwrap();
        tx.send(make_snap(4)).unwrap();

        let batch = coalesce_outgoing_batch(first, &rx);
        assert_eq!(batch.len(), 2);
        assert!(matches!(batch[0], NetPacket::ActionRejected { .. }));
        match &batch[1] {
            NetPacket::Snapshot(s) => assert_eq!(s.tick, 4),
            other => panic!("expected newest snapshot, got {:?}", other),
        }
    }
}
