use std::collections::HashSet;
use std::io::{BufRead, BufReader, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::model::{GameMode, PlayerAction, SimSnapshot};
use crate::theme::VisualTheme;

pub const DISCOVERY_PORT_START: u16 = 41234;
pub const DISCOVERY_PORT_END: u16 = 41238;
pub const DEFAULT_TCP_PORT: u16 = 41235;
const DISCOVER_MAGIC: &[u8] = b"BASTION_TD_DISCOVER_V1";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LobbyStateView {
    pub lobby_name: String,
    pub host_name: String,
    pub guest_name: Option<String>,
    pub host_ready: bool,
    pub guest_ready: bool,
    pub mode: GameMode,
    pub theme: VisualTheme,
    pub starting_gold: i32,
    pub starting_hp: i32,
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
    pub player_count: u8,
    pub in_match: bool,
}

#[derive(Debug, Clone)]
pub struct DiscoveredLobbyEntry {
    pub addr_ip: String,
    pub info: DiscoveredLobby,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum NetPacket {
    JoinRequest { player_name: String },
    SetReady { ready: bool },
    Chat { text: String },
    Action(PlayerAction),
    TogglePause,
    Leave,

    LobbyState(LobbyStateView),
    MatchStarted(SimSnapshot),
    Snapshot(SimSnapshot),
    ActionRejected { reason: String },
    ReturnToLobby(LobbyStateView),
    HostClosed,
}

pub enum HostNetEvent {
    GuestJoined { name: String },
    GuestLeft,
    Packet(NetPacket),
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

pub fn default_player_name() -> String {
    std::env::var("USERNAME")
        .or_else(|_| std::env::var("USER"))
        .unwrap_or_else(|_| "Игрок".to_string())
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

            for ip in targets {
                for port in DISCOVERY_PORT_START..=DISCOVERY_PORT_END {
                    let addr = SocketAddr::new(IpAddr::V4(ip), port);
                    let _ = sock.send_to(DISCOVER_MAGIC, addr);
                }
            }

            let deadline = Instant::now() + Duration::from_millis(480);
            let mut buf = [0u8; 2048];
            while Instant::now() < deadline {
                match sock.recv_from(&mut buf) {
                    Ok((len, src)) => {
                        if let Ok(info) = serde_json::from_slice::<DiscoveredLobby>(&buf[..len]) {
                            let ip_str = src.ip().to_string();
                            if seen.insert((ip_str.clone(), info.tcp_port)) {
                                results.push(DiscoveredLobbyEntry {
                                    addr_ip: ip_str,
                                    info,
                                });
                            }
                        }
                    }
                    Err(_) => {}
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
    guest_tx: Arc<Mutex<Option<mpsc::Sender<NetPacket>>>>,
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
        let guest_tx: Arc<Mutex<Option<mpsc::Sender<NetPacket>>>> = Arc::new(Mutex::new(None));
        let (ev_tx, ev_rx) = mpsc::channel();

        // UDP discovery responder thread
        {
            let stop_udp = Arc::clone(&stop);
            let banner_udp = Arc::clone(&banner);
            thread::spawn(move || {
                let mut udp_sock = None;
                for port in DISCOVERY_PORT_START..=DISCOVERY_PORT_END {
                    if let Ok(s) = UdpSocket::bind(("0.0.0.0", port)) {
                        let _ = s.set_read_timeout(Some(Duration::from_millis(120)));
                        udp_sock = Some(s);
                        break;
                    }
                }
                let Some(sock) = udp_sock else {
                    return;
                };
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

        // TCP accept loop thread
        {
            let stop_tcp = Arc::clone(&stop);
            let guest_tx_ref = Arc::clone(&guest_tx);
            let ev_tx_tcp = ev_tx.clone();
            thread::spawn(move || {
                while !stop_tcp.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((stream, _addr)) => {
                            // Only 1 guest allowed
                            let already_connected = guest_tx_ref
                                .lock()
                                .map(|g| g.is_some())
                                .unwrap_or(true);
                            if already_connected {
                                drop(stream);
                                continue;
                            }
                            Self::handle_guest_stream(
                                stream,
                                Arc::clone(&stop_tcp),
                                Arc::clone(&guest_tx_ref),
                                ev_tx_tcp.clone(),
                            );
                        }
                        Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(40));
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
            guest_tx,
            events_rx: ev_rx,
        })
    }

    fn handle_guest_stream(
        stream: TcpStream,
        stop: Arc<AtomicBool>,
        guest_tx_slot: Arc<Mutex<Option<mpsc::Sender<NetPacket>>>>,
        ev_tx: mpsc::Sender<HostNetEvent>,
    ) {
        let _ = stream.set_nonblocking(false);
        let _ = stream.set_nodelay(true);
        let _ = stream.set_read_timeout(Some(Duration::from_millis(200)));

        let Ok(writer_stream) = stream.try_clone() else {
            return;
        };
        let (out_tx, out_rx) = mpsc::channel::<NetPacket>();
        if let Ok(mut slot) = guest_tx_slot.lock() {
            *slot = Some(out_tx);
        }

        let stop_write = Arc::clone(&stop);
        let conn_alive = Arc::new(AtomicBool::new(true));
        let conn_alive_w = Arc::clone(&conn_alive);

        // Writer thread
        thread::spawn(move || {
            let mut w = writer_stream;
            while !stop_write.load(Ordering::Relaxed) && conn_alive_w.load(Ordering::Relaxed) {
                match out_rx.recv_timeout(Duration::from_millis(80)) {
                    Ok(pkt) => {
                        if let Ok(mut line) = serde_json::to_string(&pkt) {
                            line.push('\n');
                            if w.write_all(line.as_bytes()).is_err() {
                                break;
                            }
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
                                NetPacket::JoinRequest { player_name } if !joined => {
                                    joined = true;
                                    let _ = ev_tx.send(HostNetEvent::GuestJoined {
                                        name: player_name.clone(),
                                    });
                                }
                                NetPacket::Leave => break,
                                _ => {
                                    let _ = ev_tx.send(HostNetEvent::Packet(pkt));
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

            conn_alive.store(false, Ordering::Relaxed);
            if let Ok(mut slot) = guest_tx_slot.lock() {
                *slot = None;
            }
            if joined {
                let _ = ev_tx.send(HostNetEvent::GuestLeft);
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

    pub fn send_to_guest(&self, pkt: NetPacket) {
        if let Ok(guard) = self.guest_tx.lock() {
            if let Some(tx) = &*guard {
                let _ = tx.send(pkt);
            }
        }
    }

    pub fn kick_guest(&self) {
        self.send_to_guest(NetPacket::HostClosed);
        if let Ok(mut guard) = self.guest_tx.lock() {
            *guard = None;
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
        self.send_to_guest(NetPacket::HostClosed);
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
    pub fn connect(addr_str: String, player_name: String) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let (out_tx, out_rx) = mpsc::channel::<NetPacket>();
        let (ev_tx, ev_rx) = mpsc::channel::<ClientNetEvent>();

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
                serde_json::to_string(&NetPacket::JoinRequest { player_name })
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
                while !stop_w.load(Ordering::Relaxed) && alive_w.load(Ordering::Relaxed) {
                    match out_rx.recv_timeout(Duration::from_millis(80)) {
                        Ok(pkt) => {
                            if let Ok(mut line) = serde_json::to_string(&pkt) {
                                line.push('\n');
                                if write_stream.write_all(line.as_bytes()).is_err() {
                                    break;
                                }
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
                            if matches!(pkt, NetPacket::HostClosed) {
                                reason = "Хост закрыл лобби".to_string();
                                let _ = ev_tx.send(ClientNetEvent::Packet(pkt));
                                break;
                            }
                            let _ = ev_tx.send(ClientNetEvent::Packet(pkt));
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
            player_count: 1,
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

        // 2. Connect Client over TCP and exchange lobby/action packets
        let client = ClientNet::connect(
            format!("127.0.0.1:{}", host.tcp_port),
            "GuestPC".to_string(),
        );

        let mut guest_joined = false;
        let deadline = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline && !guest_joined {
            for ev in host.poll_events() {
                if let HostNetEvent::GuestJoined { name } = ev {
                    assert_eq!(name, "GuestPC");
                    guest_joined = true;
                }
            }
            thread::sleep(Duration::from_millis(20));
        }
        assert!(guest_joined, "Host should receive GuestJoined");

        client.send(NetPacket::Action(PlayerAction::BuildTower {
            x: 12.5,
            y: 4.5,
            kind: TowerKind::Rapid,
        }));

        let mut got_action = false;
        let deadline2 = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline2 && !got_action {
            for ev in host.poll_events() {
                if let HostNetEvent::Packet(NetPacket::Action(PlayerAction::BuildTower {
                    x,
                    y,
                    kind: TowerKind::Rapid,
                })) = ev
                {
                    if (x - 12.5).abs() < 0.01 && (y - 4.5).abs() < 0.01 {
                        got_action = true;
                    }
                }
            }
            thread::sleep(Duration::from_millis(20));
        }
        assert!(got_action, "Host should receive BuildTower action from client");
    }
}
