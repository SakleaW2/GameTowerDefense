use std::collections::HashMap;
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

use eframe::egui::{
    self, Align, Color32, FontData, FontDefinitions, FontFamily, Key, Layout, RichText, Stroke,
    Vec2,
};

use crate::assets::GameAssets;
use crate::bot::BotController;
use crate::math3d::Camera3D;
use crate::model::{
    base_repair_cost, econ_upgrade_cost, wave_armor_bonus, wave_hp_multiplier, AbilityKind,
    BotDifficulty, ChaosEvent, GameMode, MapLayout, MatchConfig, PlayerAction, PlayerId,
    SimSnapshot, TowerKind, UnitKind, MAX_PLAYERS,
};
use crate::neon_ui::{
    draw_animated_neon_backdrop, draw_corner_brackets, draw_perimeter_comet, draw_radar_scanner,
    neon_button, neon_card, NEON_AMBER, NEON_BLUE, NEON_CYAN, NEON_GREEN, NEON_MAGENTA,
    NEON_PURPLE,
};
use crate::net::{
    default_player_name, detect_local_ip, spawn_lan_scan, ClientNet, ClientNetEvent,
    DiscoveredLobby, DiscoveredLobbyEntry, HostNet, HostNetEvent, LobbyPlayerInfo,
    LobbyStateView, NetPacket, DEFAULT_TCP_PORT,
};
use crate::render::{draw_battlefield, CanvasInput};
use crate::render3d::GlRenderer3D;
use crate::sim::GameSim;
use crate::theme::VisualTheme;

const FIXED_DT: f32 = 1.0 / 60.0;

enum AppScreen {
    MainMenu,
    SoloSetup,
    LobbyBrowser,
    HostLobby,
    GuestLobby,
    InGame,
}

enum MatchDriver {
    Solo {
        sim: GameSim,
        bots: Vec<BotController>,
        speed: f32,
    },
    LanHost {
        sim: GameSim,
        net: HostNet,
        lobby: LobbyStateView,
        bots: Vec<BotController>,
        client_to_player: HashMap<u32, PlayerId>,
        snap_accum_ticks: u32,
    },
    LanGuest {
        net: ClientNet,
        local_player: PlayerId,
        snapshot: SimSnapshot,
        lobby: LobbyStateView,
    },
}

pub struct BastionApp {
    assets: GameAssets,
    screen: AppScreen,
    player_name: String,
    show_help: bool,

    // Setup / Lobby creation drafts
    draft_lobby_name: String,
    draft_mode: GameMode,
    draft_theme: VisualTheme,
    draft_layout: MapLayout,
    draft_difficulty: BotDifficulty,
    draft_starting_gold: i32,
    draft_player_count: usize,

    // LAN Browser
    scan_rx: Option<mpsc::Receiver<Vec<DiscoveredLobbyEntry>>>,
    discovered_lobbies: Vec<DiscoveredLobbyEntry>,
    manual_ip: String,
    status_msg: Option<(String, bool)>, // (text, is_error)

    // Active Lobby (pre-match)
    host_net: Option<HostNet>,
    host_slot_clients: Vec<Option<u32>>, // parallel to lobby_state.players
    client_net: Option<ClientNet>,
    local_guest_slot: u8,
    lobby_state: Option<LobbyStateView>,
    chat_input: String,

    // Active Match
    match_driver: Option<MatchDriver>,
    gl_renderer: Option<Arc<Mutex<GlRenderer3D>>>,
    camera: Camera3D,
    sim_accum: f32,
    ui_time: f32,
    selected_build: Option<TowerKind>,
    dragging_build: Option<TowerKind>,
    selected_tower_id: Option<u32>,
    target_opponent: Option<PlayerId>,
    selected_lane: u8,
    toast_msg: Option<(String, f32)>,
}

impl BastionApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        configure_fonts(&cc.egui_ctx);
        configure_visuals(&cc.egui_ctx);

        let assets = GameAssets::load(&cc.egui_ctx);
        let local_ip = detect_local_ip();
        let default_name = default_player_name();
        let gl_renderer = cc
            .gl
            .as_ref()
            .and_then(|gl| GlRenderer3D::new(gl).ok())
            .map(|r| Arc::new(Mutex::new(r)));
        Self {
            assets,
            gl_renderer,
            camera: Camera3D::default_dual(),
            screen: AppScreen::MainMenu,
            player_name: default_name.clone(),
            show_help: false,
            draft_lobby_name: format!("Арена {}", default_name),
            draft_mode: GameMode::PvpSend,
            draft_theme: VisualTheme::SciFi,
            draft_layout: MapLayout::Snake,
            draft_difficulty: BotDifficulty::Medium,
            draft_starting_gold: 220,
            draft_player_count: 2,
            scan_rx: None,
            discovered_lobbies: Vec::new(),
            manual_ip: format!("{}:{}", local_ip, DEFAULT_TCP_PORT),
            status_msg: None,
            host_net: None,
            host_slot_clients: Vec::new(),
            client_net: None,
            local_guest_slot: 1,
            lobby_state: None,
            chat_input: String::new(),
            match_driver: None,
            sim_accum: 0.0,
            ui_time: 0.0,
            selected_build: None,
            dragging_build: None,
            selected_tower_id: None,
            target_opponent: None,
            selected_lane: 0,
            toast_msg: None,
        }
    }

    fn set_toast(&mut self, msg: impl Into<String>) {
        self.toast_msg = Some((msg.into(), 2.4));
    }

    fn cleanup_network(&mut self) {
        if let Some(h) = self.host_net.take() {
            h.shutdown();
        }
        if let Some(c) = self.client_net.take() {
            c.disconnect();
        }
        self.host_slot_clients.clear();
        self.local_guest_slot = 1;
        self.lobby_state = None;
        self.match_driver = None;
        self.target_opponent = None;
        self.show_help = false;
    }

    fn start_solo_match(&mut self) {
        self.cleanup_network();
        let p1 = if self.player_name.trim().is_empty() {
            "Игрок 1".to_string()
        } else {
            self.player_name.trim().to_string()
        };
        let count = self.draft_player_count.clamp(2, MAX_PLAYERS);
        let mut player_names = Vec::with_capacity(count);
        player_names.push(p1);
        for i in 1..count {
            if count == 2 {
                player_names.push(format!("Бот ({})", self.draft_difficulty.display_name()));
            } else {
                player_names.push(format!(
                    "Бот {} ({})",
                    i + 1,
                    self.draft_difficulty.display_name()
                ));
            }
        }
        let cfg = MatchConfig {
            mode: self.draft_mode,
            theme: self.draft_theme,
            layout: self.draft_layout,
            player_names,
            starting_gold: self.draft_starting_gold,
            starting_hp: 20,
        };
        let mut sim = GameSim::new(cfg);
        sim.allow_early_wave = true;
        let bots = (1..count)
            .map(|i| BotController::new(PlayerId(i as u8), self.draft_difficulty))
            .collect();
        self.match_driver = Some(MatchDriver::Solo {
            sim,
            bots,
            speed: 1.0,
        });
        self.sim_accum = 0.0;
        self.camera.reset(self.draft_mode == GameMode::TugOfWar);
        self.selected_build = None;
        self.dragging_build = None;
        self.selected_tower_id = None;
        self.target_opponent = Some(PlayerId(1));
        self.selected_lane = 0;
        self.screen = AppScreen::InGame;
    }

    fn start_hosting_lobby(&mut self) {
        self.cleanup_network();
        let host_name = if self.player_name.trim().is_empty() {
            "Хост".to_string()
        } else {
            self.player_name.trim().to_string()
        };
        let lobby_name = if self.draft_lobby_name.trim().is_empty() {
            format!("Лобби {}", host_name)
        } else {
            self.draft_lobby_name.trim().to_string()
        };
        let banner = DiscoveredLobby {
            lobby_name: lobby_name.clone(),
            host_name: host_name.clone(),
            tcp_port: DEFAULT_TCP_PORT,
            mode: self.draft_mode,
            theme: self.draft_theme,
            layout: self.draft_layout,
            player_count: 1,
            max_players: MAX_PLAYERS as u8,
            in_match: false,
        };
        match HostNet::start(banner) {
            Ok(net) => {
                self.lobby_state = Some(LobbyStateView {
                    lobby_name,
                    players: vec![LobbyPlayerInfo {
                        slot: 0,
                        name: host_name,
                        is_host: true,
                        is_bot: false,
                        bot_difficulty: self.draft_difficulty,
                        ready: true,
                    }],
                    max_players: MAX_PLAYERS as u8,
                    mode: self.draft_mode,
                    theme: self.draft_theme,
                    layout: self.draft_layout,
                    starting_gold: self.draft_starting_gold,
                    starting_hp: 20,
                    in_match: false,
                    chat: vec!["Лобби открыто (до 10 игроков). Пригласите друзей по LAN или добавьте ботов!".to_string()],
                });
                self.host_slot_clients = vec![None];
                self.host_net = Some(net);
                self.status_msg = None;
                self.screen = AppScreen::HostLobby;
            }
            Err(e) => {
                self.status_msg = Some((e, true));
            }
        }
    }

    fn connect_to_lobby(&mut self, addr: String) {
        self.cleanup_network();
        let pname = if self.player_name.trim().is_empty() {
            "Гость".to_string()
        } else {
            self.player_name.trim().to_string()
        };
        let cnet = ClientNet::connect(addr, pname);
        self.client_net = Some(cnet);
        self.status_msg = Some(("Подключение к лобби...".to_string(), false));
    }

    fn sync_host_lobby_to_guests(&mut self) {
        let (Some(net), Some(lobby)) = (&self.host_net, &mut self.lobby_state) else {
            return;
        };
        for (i, p) in lobby.players.iter_mut().enumerate() {
            p.slot = i as u8;
        }
        let host_name = lobby
            .players
            .first()
            .map(|p| p.name.clone())
            .unwrap_or_else(|| "Хост".to_string());
        net.update_banner(DiscoveredLobby {
            lobby_name: lobby.lobby_name.clone(),
            host_name,
            tcp_port: net.tcp_port,
            mode: lobby.mode,
            theme: lobby.theme,
            layout: lobby.layout,
            player_count: lobby.players.len() as u8,
            max_players: MAX_PLAYERS as u8,
            in_match: lobby.in_match,
        });
        for (i, cid_opt) in self.host_slot_clients.iter().enumerate() {
            if let Some(cid) = cid_opt {
                net.send_to_guest(
                    *cid,
                    NetPacket::Welcome {
                        assigned_slot: i as u8,
                        lobby: lobby.clone(),
                    },
                );
            }
        }
    }

    fn launch_lan_match(&mut self) {
        let Some(net) = self.host_net.take() else {
            return;
        };
        let Some(mut lobby) = self.lobby_state.take() else {
            self.host_net = Some(net);
            return;
        };
        if lobby.players.len() < 2 {
            self.lobby_state = Some(lobby);
            self.host_net = Some(net);
            return;
        }
        for (i, p) in lobby.players.iter_mut().enumerate() {
            p.slot = i as u8;
        }
        lobby.in_match = true;
        let host_name = lobby
            .players
            .first()
            .map(|p| p.name.clone())
            .unwrap_or_else(|| "Хост".to_string());
        net.update_banner(DiscoveredLobby {
            lobby_name: lobby.lobby_name.clone(),
            host_name,
            tcp_port: net.tcp_port,
            mode: lobby.mode,
            theme: lobby.theme,
            layout: lobby.layout,
            player_count: lobby.players.len() as u8,
            max_players: MAX_PLAYERS as u8,
            in_match: true,
        });

        let player_names: Vec<String> = lobby.players.iter().map(|p| p.name.clone()).collect();
        let cfg = MatchConfig {
            mode: lobby.mode,
            theme: lobby.theme,
            layout: lobby.layout,
            player_names,
            starting_gold: lobby.starting_gold,
            starting_hp: lobby.starting_hp,
        };
        let mut sim = GameSim::new(cfg);
        sim.allow_early_wave =
            lobby.mode == GameMode::RaceSurvival || lobby.players.iter().filter(|p| !p.is_bot).count() <= 1;
        let snap = sim.snapshot();

        let mut client_to_player = HashMap::new();
        for (slot_idx, cid_opt) in self.host_slot_clients.iter().enumerate() {
            if let Some(cid) = cid_opt {
                let pid = PlayerId(slot_idx as u8);
                client_to_player.insert(*cid, pid);
                net.send_to_guest(
                    *cid,
                    NetPacket::MatchStarted {
                        your_slot: slot_idx as u8,
                        snapshot: snap.clone(),
                    },
                );
            }
        }

        let bots = lobby
            .players
            .iter()
            .enumerate()
            .filter(|(_, p)| p.is_bot)
            .map(|(i, p)| BotController::new(PlayerId(i as u8), p.bot_difficulty))
            .collect();

        self.match_driver = Some(MatchDriver::LanHost {
            sim,
            net,
            lobby,
            bots,
            client_to_player,
            snap_accum_ticks: 0,
        });
        self.sim_accum = 0.0;
        self.camera.reset(self.draft_mode == GameMode::TugOfWar);
        self.selected_build = None;
        self.dragging_build = None;
        self.selected_tower_id = None;
        self.target_opponent = Some(PlayerId(1));
        self.selected_lane = 0;
        self.screen = AppScreen::InGame;
    }

    fn poll_network_and_step(&mut self, ctx: &egui::Context, frame_dt: f32) {
        if let Some((_, ttl)) = &mut self.toast_msg {
            *ttl -= frame_dt;
            if *ttl <= 0.0 {
                self.toast_msg = None;
            }
        }

        // 1. Poll LAN scanner
        if let Some(rx) = &self.scan_rx {
            if let Ok(list) = rx.try_recv() {
                self.discovered_lobbies = list;
                self.scan_rx = None;
            } else {
                ctx.request_repaint_after(Duration::from_millis(50));
            }
        }

        // 2. Poll pre-match HostNet
        if let Some(net) = &self.host_net {
            let events = net.poll_events();
            let mut changed = false;
            let mut to_kick: Vec<(u32, String)> = Vec::new();
            if let Some(lobby) = &mut self.lobby_state {
                for ev in events {
                    match ev {
                        HostNetEvent::GuestJoined { client_id, name } => {
                            if lobby.in_match {
                                to_kick.push((client_id, "Матч уже начался".to_string()));
                            } else if lobby.players.len() >= MAX_PLAYERS {
                                to_kick.push((
                                    client_id,
                                    format!("Комната заполнена ({}/{})", MAX_PLAYERS, MAX_PLAYERS),
                                ));
                            } else {
                                let slot = lobby.players.len() as u8;
                                lobby.players.push(LobbyPlayerInfo {
                                    slot,
                                    name: name.clone(),
                                    is_host: false,
                                    is_bot: false,
                                    bot_difficulty: self.draft_difficulty,
                                    ready: false,
                                });
                                self.host_slot_clients.push(Some(client_id));
                                lobby.chat.push(format!(
                                    "+ {} подключился ({}/{})",
                                    name,
                                    lobby.players.len(),
                                    MAX_PLAYERS
                                ));
                                if lobby.chat.len() > 50 {
                                    lobby.chat.remove(0);
                                }
                                changed = true;
                            }
                        }
                        HostNetEvent::GuestLeft { client_id } => {
                            if let Some(pos) =
                                self.host_slot_clients.iter().position(|c| *c == Some(client_id))
                            {
                                self.host_slot_clients.remove(pos);
                                let old = lobby.players.remove(pos);
                                lobby.chat.push(format!(
                                    "- {} вышел из лобби ({}/{})",
                                    old.name,
                                    lobby.players.len(),
                                    MAX_PLAYERS
                                ));
                                if lobby.chat.len() > 50 {
                                    lobby.chat.remove(0);
                                }
                                changed = true;
                            }
                        }
                        HostNetEvent::Packet { client_id, packet } => {
                            if let Some(pos) =
                                self.host_slot_clients.iter().position(|c| *c == Some(client_id))
                            {
                                match packet {
                                    NetPacket::SetReady { ready } => {
                                        if let Some(p) = lobby.players.get_mut(pos) {
                                            p.ready = ready;
                                            changed = true;
                                        }
                                    }
                                    NetPacket::Chat { text } => {
                                        let gname = lobby
                                            .players
                                            .get(pos)
                                            .map(|p| p.name.clone())
                                            .unwrap_or_else(|| "Гость".to_string());
                                        let clean = text.trim();
                                        if !clean.is_empty() {
                                            lobby.chat.push(format!("{}: {}", gname, clean));
                                            if lobby.chat.len() > 50 {
                                                lobby.chat.remove(0);
                                            }
                                            changed = true;
                                        }
                                    }
                                    _ => {}
                                }
                            }
                        }
                    }
                }
            }
            for (cid, reason) in to_kick {
                net.kick_guest(cid, reason);
            }
            if changed {
                self.sync_host_lobby_to_guests();
            }
            ctx.request_repaint_after(Duration::from_millis(50));
        }

        // 3. Poll pre-match ClientNet
        if let Some(cnet) = &self.client_net {
            let events = cnet.poll_events();
            let mut move_to_guest_lobby = false;
            let mut start_guest_match: Option<(u8, SimSnapshot)> = None;
            let mut disconnect_msg: Option<String> = None;

            for ev in events {
                match ev {
                    ClientNetEvent::Connected => {
                        self.status_msg =
                            Some(("Подключено! Ожидание данных лобби...".to_string(), false));
                    }
                    ClientNetEvent::ConnectFailed(err) => {
                        disconnect_msg = Some(err);
                    }
                    ClientNetEvent::Disconnected(reason) => {
                        disconnect_msg = Some(reason);
                    }
                    ClientNetEvent::Packet(pkt) => match pkt {
                        NetPacket::Welcome {
                            assigned_slot,
                            lobby,
                        } => {
                            self.local_guest_slot = assigned_slot;
                            self.lobby_state = Some(lobby);
                            move_to_guest_lobby = true;
                        }
                        NetPacket::LobbyState(st) | NetPacket::ReturnToLobby(st) => {
                            self.lobby_state = Some(st);
                            move_to_guest_lobby = true;
                        }
                        NetPacket::JoinRejected { reason } => {
                            disconnect_msg = Some(reason);
                        }
                        NetPacket::MatchStarted {
                            your_slot,
                            snapshot,
                        } => {
                            start_guest_match = Some((your_slot, snapshot));
                        }
                        NetPacket::HostClosed => {
                            disconnect_msg = Some("Хост закрыл лобби".to_string());
                        }
                        _ => {}
                    },
                }
            }

            if let Some(err) = disconnect_msg {
                self.client_net = None;
                self.lobby_state = None;
                self.status_msg = Some((err, true));
                self.screen = AppScreen::LobbyBrowser;
            } else if let Some((your_slot, snap)) = start_guest_match {
                self.local_guest_slot = your_slot;
                let net = self.client_net.take().unwrap();
                let lobby = self.lobby_state.take().unwrap_or_else(|| LobbyStateView {
                    lobby_name: "Лобби".to_string(),
                    players: snap
                        .players
                        .iter()
                        .enumerate()
                        .map(|(i, p)| LobbyPlayerInfo {
                            slot: i as u8,
                            name: p.name.clone(),
                            is_host: i == 0,
                            is_bot: false,
                            bot_difficulty: BotDifficulty::Medium,
                            ready: true,
                        })
                        .collect(),
                    max_players: MAX_PLAYERS as u8,
                    mode: snap.mode,
                    theme: snap.theme,
                    layout: snap.layout,
                    starting_gold: 220,
                    starting_hp: 20,
                    in_match: true,
                    chat: Vec::new(),
                });
                let local_p = PlayerId(your_slot);
                let first_opp = snap
                    .players
                    .iter()
                    .find(|p| p.id != local_p && !p.eliminated)
                    .map(|p| p.id);
                self.target_opponent = first_opp;
                self.camera.reset(snap.mode == GameMode::TugOfWar);
                self.match_driver = Some(MatchDriver::LanGuest {
                    net,
                    local_player: local_p,
                    snapshot: snap,
                    lobby,
                });
                self.selected_build = None;
                self.dragging_build = None;
                self.selected_tower_id = None;
                self.selected_lane = 0;
                self.screen = AppScreen::InGame;
            } else if move_to_guest_lobby {
                self.status_msg = None;
                self.screen = AppScreen::GuestLobby;
            }
            ctx.request_repaint_after(Duration::from_millis(50));
        }

        // 4. Step Active Match
        let mut return_guest_to_lobby: Option<LobbyStateView> = None;
        let mut guest_disconnected: Option<String> = None;
        let mut toast_to_set: Option<String> = None;

        if let Some(driver) = &mut self.match_driver {
            match driver {
                MatchDriver::Solo { sim, bots, speed } => {
                    if sim.paused_by.is_none() {
                        let clamped = frame_dt.min(0.1) * *speed;
                        self.sim_accum += clamped;
                        while self.sim_accum >= FIXED_DT {
                            self.sim_accum -= FIXED_DT;
                            for b in bots.iter_mut() {
                                b.update(sim, FIXED_DT);
                            }
                            sim.step(FIXED_DT);
                        }
                    }
                }
                MatchDriver::LanHost {
                    sim,
                    net,
                    lobby: _,
                    bots,
                    client_to_player,
                    snap_accum_ticks,
                } => {
                    let mut force_snap = false;
                    for ev in net.poll_events() {
                        match ev {
                            HostNetEvent::GuestJoined { client_id, .. } => {
                                net.kick_guest(client_id, "Матч уже идёт".to_string());
                            }
                            HostNetEvent::GuestLeft { client_id } => {
                                if let Some(pid) = client_to_player.remove(&client_id) {
                                    if let Some(p) = sim.players.get_mut(pid.index()) {
                                        if sim.paused_by.as_deref() == Some(p.name.as_str()) {
                                            sim.paused_by = None;
                                        }
                                        toast_to_set =
                                            Some(format!("Игрок {} отключился!", p.name));
                                        p.eliminated = true;
                                        p.hp = 0;
                                    }
                                    if sim.winner.is_none() {
                                        if sim.config.mode == GameMode::TugOfWar {
                                            let s0_alive = sim
                                                .players
                                                .iter()
                                                .any(|p| p.id.tug_side() == 0 && !p.eliminated);
                                            let s1_alive = sim
                                                .players
                                                .iter()
                                                .any(|p| p.id.tug_side() == 1 && !p.eliminated);
                                            if !s0_alive && s1_alive {
                                                sim.winner = sim
                                                    .players
                                                    .iter()
                                                    .find(|p| p.id.tug_side() == 1 && !p.eliminated)
                                                    .map(|p| p.id);
                                            } else if !s1_alive && s0_alive {
                                                sim.winner = sim
                                                    .players
                                                    .iter()
                                                    .find(|p| p.id.tug_side() == 0 && !p.eliminated)
                                                    .map(|p| p.id);
                                            }
                                        } else {
                                            let alive: Vec<PlayerId> = sim
                                                .players
                                                .iter()
                                                .filter(|p| !p.eliminated)
                                                .map(|p| p.id)
                                                .collect();
                                            if alive.len() == 1 {
                                                sim.winner = Some(alive[0]);
                                            }
                                        }
                                    }
                                    force_snap = true;
                                }
                            }
                            HostNetEvent::Packet { client_id, packet } => {
                                if let Some(&pid) = client_to_player.get(&client_id) {
                                    match packet {
                                        NetPacket::TogglePause => {
                                            let pname = sim
                                                .players
                                                .get(pid.index())
                                                .map(|p| p.name.clone())
                                                .unwrap_or_else(|| "Игрок".to_string());
                                            sim.toggle_pause(&pname);
                                            force_snap = true;
                                        }
                                        NetPacket::Action(act) => {
                                            if let Err(reason) = sim.apply_action(pid, act) {
                                                net.send_to_guest(
                                                    client_id,
                                                    NetPacket::ActionRejected {
                                                        reason: reason.to_string(),
                                                    },
                                                );
                                            }
                                        }
                                        _ => {}
                                    }
                                }
                            }
                        }
                    }

                    if sim.paused_by.is_none() {
                        let clamped = frame_dt.min(0.1);
                        self.sim_accum += clamped;
                        while self.sim_accum >= FIXED_DT {
                            self.sim_accum -= FIXED_DT;
                            for b in bots.iter_mut() {
                                b.update(sim, FIXED_DT);
                            }
                            sim.step(FIXED_DT);
                            *snap_accum_ticks += 1;
                            if *snap_accum_ticks >= 4 {
                                *snap_accum_ticks = 0;
                                force_snap = true;
                            }
                        }
                    }
                    if force_snap || (sim.winner.is_some() && *snap_accum_ticks > 0) {
                        *snap_accum_ticks = 0;
                        net.broadcast(NetPacket::Snapshot(sim.snapshot()));
                    }
                }
                MatchDriver::LanGuest {
                    net,
                    local_player,
                    snapshot,
                    lobby,
                } => {
                    for ev in net.poll_events() {
                        match ev {
                            ClientNetEvent::Disconnected(reason) => {
                                guest_disconnected = Some(reason);
                            }
                            ClientNetEvent::Packet(pkt) => match pkt {
                                NetPacket::Welcome {
                                    assigned_slot,
                                    lobby: st,
                                } => {
                                    *local_player = PlayerId(assigned_slot);
                                    *lobby = st;
                                }
                                NetPacket::MatchStarted {
                                    your_slot,
                                    snapshot: s,
                                } => {
                                    *local_player = PlayerId(your_slot);
                                    *snapshot = s;
                                }
                                NetPacket::Snapshot(s) => {
                                    *snapshot = s;
                                }
                                NetPacket::ActionRejected { reason } => {
                                    toast_to_set = Some(reason);
                                }
                                NetPacket::ReturnToLobby(st) => {
                                    *lobby = st.clone();
                                    return_guest_to_lobby = Some(st);
                                }
                                NetPacket::HostClosed => {
                                    guest_disconnected = Some("Хост завершил сессию".to_string());
                                }
                                _ => {}
                            },
                            _ => {}
                        }
                    }
                }
            }
            ctx.request_repaint();
        }

        if let Some(t) = toast_to_set {
            self.set_toast(t);
        }

        if let Some(err) = guest_disconnected {
            self.cleanup_network();
            self.status_msg = Some((err, true));
            self.screen = AppScreen::LobbyBrowser;
        } else if let Some(st) = return_guest_to_lobby {
            if let Some(MatchDriver::LanGuest {
                net, local_player, ..
            }) = self.match_driver.take()
            {
                self.local_guest_slot = local_player.0;
                self.client_net = Some(net);
                self.lobby_state = Some(st);
                self.screen = AppScreen::GuestLobby;
            }
        }
    }

    fn dispatch_local_action(&mut self, action: PlayerAction) {
        let Some(driver) = &mut self.match_driver else {
            return;
        };
        let mut toast: Option<String> = None;
        match driver {
            MatchDriver::Solo { sim, .. } | MatchDriver::LanHost { sim, .. } => {
                if let Err(err) = sim.apply_action(PlayerId::P1, action) {
                    toast = Some(err.to_string());
                }
            }
            MatchDriver::LanGuest { net, .. } => {
                net.send(NetPacket::Action(action));
            }
        }
        if let Some(t) = toast {
            self.set_toast(t);
        }
    }

    fn toggle_local_pause(&mut self) {
        let Some(driver) = &mut self.match_driver else {
            return;
        };
        match driver {
            MatchDriver::Solo { sim, .. } => {
                let name = sim.players[0].name.clone();
                sim.toggle_pause(&name);
            }
            MatchDriver::LanHost { sim, net, lobby, .. } => {
                let host_name = lobby
                    .players
                    .first()
                    .map(|p| p.name.as_str())
                    .unwrap_or("Хост");
                sim.toggle_pause(host_name);
                net.broadcast(NetPacket::Snapshot(sim.snapshot()));
            }
            MatchDriver::LanGuest { net, .. } => {
                net.send(NetPacket::TogglePause);
            }
        }
    }

    fn return_host_match_to_lobby(&mut self) {
        if let Some(MatchDriver::LanHost {
            net,
            mut lobby,
            client_to_player,
            ..
        }) = self.match_driver.take()
        {
            // Keep host, active connected guests, and AI bots
            let mut next_players = Vec::new();
            let mut next_slot_clients = Vec::new();
            for (slot_idx, p) in lobby.players.drain(..).enumerate() {
                let cid_opt = self.host_slot_clients.get(slot_idx).copied().flatten();
                let still_connected = p.is_host
                    || p.is_bot
                    || cid_opt.map_or(false, |cid| client_to_player.contains_key(&cid));
                if still_connected {
                    let mut updated = p;
                    updated.slot = next_players.len() as u8;
                    updated.ready = updated.is_host || updated.is_bot;
                    next_players.push(updated);
                    next_slot_clients.push(cid_opt);
                }
            }
            lobby.players = next_players;
            lobby.in_match = false;
            self.host_slot_clients = next_slot_clients;

            let host_name = lobby
                .players
                .first()
                .map(|p| p.name.clone())
                .unwrap_or_else(|| "Хост".to_string());
            net.update_banner(DiscoveredLobby {
                lobby_name: lobby.lobby_name.clone(),
                host_name,
                tcp_port: net.tcp_port,
                mode: lobby.mode,
                theme: lobby.theme,
                layout: lobby.layout,
                player_count: lobby.players.len() as u8,
                max_players: MAX_PLAYERS as u8,
                in_match: false,
            });
            for (slot_idx, cid_opt) in self.host_slot_clients.iter().enumerate() {
                if let Some(cid) = cid_opt {
                    net.send_to_guest(
                        *cid,
                        NetPacket::Welcome {
                            assigned_slot: slot_idx as u8,
                            lobby: lobby.clone(),
                        },
                    );
                    net.send_to_guest(*cid, NetPacket::ReturnToLobby(lobby.clone()));
                }
            }
            self.host_net = Some(net);
            self.lobby_state = Some(lobby);
            self.screen = AppScreen::HostLobby;
        }
    }
}

impl eframe::App for BastionApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let dt = ctx.input(|i| i.unstable_dt).clamp(0.001, 0.05);
        self.ui_time += dt;
        self.poll_network_and_step(ctx, dt);

        match self.screen {
            AppScreen::MainMenu => self.ui_main_menu(ctx),
            AppScreen::SoloSetup => self.ui_solo_setup(ctx),
            AppScreen::LobbyBrowser => self.ui_lobby_browser(ctx),
            AppScreen::HostLobby => self.ui_host_lobby(ctx),
            AppScreen::GuestLobby => self.ui_guest_lobby(ctx),
            AppScreen::InGame => self.ui_in_game(ctx),
        }

        if self.show_help && matches!(self.screen, AppScreen::InGame) {
            self.ui_help_modal(ctx);
        }

        // Smooth 60 FPS neon animation across all screens
        ctx.request_repaint();
    }

    fn on_exit(&mut self, gl: Option<&eframe::glow::Context>) {
        if let (Some(gl), Some(rc)) = (gl, self.gl_renderer.take()) {
            if let Ok(r) = rc.lock() {
                r.destroy(gl);
            }
        }
    }
}

impl BastionApp {
    fn ui_main_menu(&mut self, ctx: &egui::Context) {
        let t = self.ui_time;
        egui::CentralPanel::default()
            .frame(egui::Frame::none().inner_margin(24.0))
            .show(ctx, |ui| {
                draw_animated_neon_backdrop(
                    ui.painter(),
                    ctx.screen_rect(),
                    t,
                    NEON_CYAN,
                    NEON_MAGENTA,
                );

                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.vertical_centered(|ui| {
                            ui.set_max_width(1080.0);

                            // Top Hub Header Card
                            neon_card(ui, t, NEON_CYAN, false, 14.0, |ui| {
                                ui.horizontal(|ui| {
                                    ui.vertical(|ui| {
                                        ui.label(
                                            RichText::new("NEXUS LAN ARCADE")
                                                .size(26.0)
                                                .strong()
                                                .color(NEON_CYAN),
                                        );
                                        ui.label(
                                            RichText::new("Игровой хаб для локальной сети колледжа  •  Выберите игру")
                                                .size(13.0)
                                                .color(Color32::from_rgb(148, 163, 184)),
                                        );
                                    });
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        ui.label(
                                            RichText::new(format!("LAN IP: {}", detect_local_ip()))
                                                .size(13.5)
                                                .strong()
                                                .color(NEON_AMBER),
                                        );
                                        ui.separator();
                                        ui.add(
                                            egui::TextEdit::singleline(&mut self.player_name)
                                                .desired_width(190.0)
                                                .char_limit(18),
                                        );
                                        ui.label(RichText::new("Позывной:").size(14.5).strong());
                                    });
                                });
                            });

                            ui.add_space(16.0);

                            // Main Game Hub (Card 1: Tower Defense 1v1 + Card 2: Future Game Slot)
                            let avail_w = ui.available_width().min(1080.0);
                            let left_w = (avail_w * 0.65).max(520.0);
                            let right_w = (avail_w - left_w - 18.0).max(260.0);

                            ui.horizontal_top(|ui| {
                                // GAME 1: BASTION CLASH 1v1 (TOWER DEFENSE)
                                ui.allocate_ui_with_layout(
                                    Vec2::new(left_w, 460.0),
                                    Layout::top_down(Align::LEFT),
                                    |ui| {
                                        neon_card(ui, t, NEON_CYAN, true, 18.0, |ui| {
                                            ui.set_min_width(left_w - 36.0);
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    RichText::new("ИГРА #1  •  TOWER DEFENSE 1v1")
                                                        .size(12.5)
                                                        .strong()
                                                        .color(NEON_GREEN),
                                                );
                                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                    ui.label(
                                                        RichText::new("3D Арена • 2–10 игроков • 4 режима • 3 карты")
                                                            .size(12.0)
                                                            .color(NEON_CYAN),
                                                    );
                                                });
                                            });
                                            ui.label(
                                                RichText::new("BASTION CLASH")
                                                    .size(30.0)
                                                    .strong()
                                                    .color(Color32::WHITE),
                                            );
                                            ui.add_space(6.0);

                                            let card_inner_w = (left_w - 38.0).max(320.0);
                                            let img_w = card_inner_w;
                                            let img_h = (img_w * (520.0 / 1170.0)).round();
                                            let img_frame = egui::Frame::none()
                                                .fill(Color32::from_rgb(8, 12, 24))
                                                .stroke(Stroke::new(1.8_f32, NEON_CYAN))
                                                .rounding(10.0)
                                                .show(ui, |ui| {
                                                    ui.add(
                                                        egui::Image::new(&self.assets.menu_banner)
                                                            .fit_to_exact_size(Vec2::new(img_w, img_h))
                                                            .rounding(9.0),
                                                    );
                                                });
                                            let b_rect = img_frame.response.rect;
                                            draw_perimeter_comet(
                                                ui.painter(),
                                                b_rect,
                                                (t * 0.16) % 1.0,
                                                NEON_CYAN,
                                            );
                                            draw_corner_brackets(
                                                ui.painter(),
                                                b_rect,
                                                14.0,
                                                NEON_MAGENTA,
                                            );

                                            ui.add_space(12.0);
                                            let btn_w = card_inner_w;

                                            if neon_button(
                                                ui,
                                                t,
                                                "▶   ИГРАТЬ ПРОТИВ ИИ (2–10 ИГРОКОВ)",
                                                NEON_CYAN,
                                                Vec2::new(btn_w, 48.0),
                                                true,
                                            )
                                            .clicked()
                                            {
                                                self.screen = AppScreen::SoloSetup;
                                            }
                                            ui.add_space(8.0);

                                            ui.horizontal(|ui| {
                                                let half_w = (btn_w - 10.0) * 0.5;
                                                if neon_button(
                                                    ui,
                                                    t,
                                                    "★  СОЗДАТЬ ЛОББИ (LAN 2–10)",
                                                    NEON_BLUE,
                                                    Vec2::new(half_w, 48.0),
                                                    true,
                                                )
                                                .clicked()
                                                {
                                                    self.start_hosting_lobby();
                                                }
                                                if neon_button(
                                                    ui,
                                                    t,
                                                    "🔍  ПОИСК ЛОББИ (LAN)",
                                                    NEON_MAGENTA,
                                                    Vec2::new(half_w, 48.0),
                                                    true,
                                                )
                                                .clicked()
                                                {
                                                    self.status_msg = None;
                                                    self.scan_rx = Some(spawn_lan_scan());
                                                    self.screen = AppScreen::LobbyBrowser;
                                                }
                                            });
                                        });
                                    },
                                );

                                ui.add_space(10.0);

                                // GAME 2: FUTURE GAME SLOT
                                ui.allocate_ui_with_layout(
                                    Vec2::new(right_w, 460.0),
                                    Layout::top_down(Align::LEFT),
                                    |ui| {
                                        neon_card(ui, t, NEON_PURPLE, false, 18.0, |ui| {
                                            ui.set_min_width(right_w - 36.0);
                                            ui.set_min_height(492.0);
                                            ui.label(
                                                RichText::new("ИГРА #2  •  МОДУЛЬ РАСШИРЕНИЯ")
                                                    .size(12.0)
                                                    .strong()
                                                    .color(NEON_PURPLE),
                                            );
                                            ui.label(
                                                RichText::new("НОВАЯ ИГРА")
                                                    .size(26.0)
                                                    .strong()
                                                    .color(Color32::from_rgb(226, 232, 240)),
                                            );
                                            ui.add_space(16.0);

                                            // Animated glowing Cyber Core icon
                                            let core_sz = Vec2::new(right_w - 40.0, 170.0);
                                            let (core_rect, _) =
                                                ui.allocate_exact_size(core_sz, egui::Sense::hover());
                                            let cp = ui.painter_at(core_rect);
                                            let cc = core_rect.center();
                                            cp.rect_filled(
                                                core_rect,
                                                8.0_f32,
                                                Color32::from_rgba_unmultiplied(15, 18, 36, 200),
                                            );
                                            cp.rect_stroke(
                                                core_rect,
                                                8.0_f32,
                                                Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(168, 85, 247, 90)),
                                            );
                                            let pulse = 0.7 + 0.3 * (t * 2.5).sin();
                                            cp.circle_stroke(
                                                cc,
                                                52.0 * pulse,
                                                Stroke::new(2.0_f32, Color32::from_rgba_unmultiplied(168, 85, 247, 130)),
                                            );
                                            cp.circle_stroke(
                                                cc,
                                                36.0,
                                                Stroke::new(2.2_f32, NEON_CYAN),
                                            );
                                            for i in 0..4 {
                                                let a = t * 1.4 + (i as f32) * std::f32::consts::FRAC_PI_2;
                                                let op = cc + Vec2::new(a.cos(), a.sin()) * 46.0;
                                                cp.circle_filled(op, 4.0, NEON_MAGENTA);
                                            }
                                            cp.text(
                                                cc,
                                                egui::Align2::CENTER_CENTER,
                                                "+",
                                                egui::FontId::proportional(34.0),
                                                Color32::WHITE,
                                            );

                                            ui.add_space(16.0);
                                            ui.label(
                                                RichText::new(
                                                    "Слот главного меню для следующей LAN-игры.\n\
                                                     Сюда легко подключить вторую игру для запуска в одной программе.",
                                                )
                                                .size(13.5)
                                                .color(Color32::from_rgb(148, 163, 184)),
                                            );
                                            ui.add_space(22.0);
                                            let _ = neon_button(
                                                ui,
                                                t,
                                                "СКОРО  •  СЛЕДУЮЩИЙ ПРОЕКТ",
                                                NEON_PURPLE,
                                                Vec2::new(right_w - 40.0, 44.0),
                                                false,
                                            );
                                        });
                                    },
                                );
                            });

                            if let Some((msg, is_err)) = &self.status_msg {
                                ui.add_space(12.0);
                                let col = if *is_err {
                                    Color32::from_rgb(248, 113, 113)
                                } else {
                                    NEON_CYAN
                                };
                                ui.label(RichText::new(msg).color(col).size(14.0).strong());
                            }
                        });
                    });
            });
    }

    fn ui_solo_setup(&mut self, ctx: &egui::Context) {
        let t = self.ui_time;
        egui::CentralPanel::default()
            .frame(egui::Frame::none().inner_margin(24.0))
            .show(ctx, |ui| {
                draw_animated_neon_backdrop(
                    ui.painter(),
                    ctx.screen_rect(),
                    t,
                    NEON_CYAN,
                    NEON_BLUE,
                );
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.vertical_centered(|ui| {
                            ui.set_max_width(920.0);
                            ui.horizontal(|ui| {
                                if neon_button(
                                    ui,
                                    t,
                                    "← Назад",
                                    NEON_CYAN,
                                    Vec2::new(112.0, 36.0),
                                    true,
                                )
                                .clicked()
                                {
                                    self.screen = AppScreen::MainMenu;
                                }
                                ui.add_space(14.0);
                                ui.label(
                                    RichText::new("НАСТРОЙКА МАТЧА ПРОТИВ ИИ (ДО 10 ИГРОКОВ)")
                                        .size(24.0)
                                        .strong()
                                        .color(NEON_CYAN),
                                );
                            });
                            ui.add_space(14.0);

                            self.ui_mode_and_theme_picker(ui, true);

                            ui.add_space(12.0);
                            neon_card(ui, t, NEON_CYAN, false, 14.0, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("Игроков:").size(14.5).strong());
                                    egui::ComboBox::from_id_source("solo_player_cnt")
                                        .selected_text(format!(
                                            "{} ({})",
                                            self.draft_player_count,
                                            if self.draft_player_count == 2 {
                                                "1 на 1".to_string()
                                            } else {
                                                format!("Вы + {} ИИ", self.draft_player_count - 1)
                                            }
                                        ))
                                        .width(165.0)
                                        .show_ui(ui, |ui| {
                                            for n in 2..=MAX_PLAYERS {
                                                let desc = if n == 2 {
                                                    "2 игрока (1 на 1)".to_string()
                                                } else {
                                                    format!("{} игроков (Вы + {} ИИ)", n, n - 1)
                                                };
                                                ui.selectable_value(
                                                    &mut self.draft_player_count,
                                                    n,
                                                    desc,
                                                );
                                            }
                                        });

                                    ui.add_space(18.0);
                                    ui.label(RichText::new("Сложность ИИ:").size(14.5).strong());
                                    egui::ComboBox::from_id_source("solo_bot_diff")
                                        .selected_text(self.draft_difficulty.display_name())
                                        .width(135.0)
                                        .show_ui(ui, |ui| {
                                            for diff in BotDifficulty::ALL {
                                                ui.selectable_value(
                                                    &mut self.draft_difficulty,
                                                    diff,
                                                    diff.display_name(),
                                                );
                                            }
                                        });

                                    ui.add_space(18.0);
                                    ui.label(RichText::new("Золото:").size(14.5).strong());
                                    let gold_lbl = match self.draft_starting_gold {
                                        360 => "360 (Быстрый старт)",
                                        600 => "600 (Поздняя игра)",
                                        _ => "220 (Стандарт)",
                                    };
                                    egui::ComboBox::from_id_source("solo_start_gold")
                                        .selected_text(gold_lbl)
                                        .width(165.0)
                                        .show_ui(ui, |ui| {
                                            ui.selectable_value(
                                                &mut self.draft_starting_gold,
                                                220,
                                                "220 (Стандарт)",
                                            );
                                            ui.selectable_value(
                                                &mut self.draft_starting_gold,
                                                360,
                                                "360 (Быстрый старт)",
                                            );
                                            ui.selectable_value(
                                                &mut self.draft_starting_gold,
                                                600,
                                                "600 (Поздняя игра)",
                                            );
                                        });
                                });
                            });

                            ui.add_space(16.0);
                            if neon_button(
                                ui,
                                t,
                                &format!("▶   НАЧАТЬ БОЙ ({} ИГР.)", self.draft_player_count),
                                NEON_GREEN,
                                Vec2::new(340.0, 50.0),
                                true,
                            )
                            .clicked()
                            {
                                self.start_solo_match();
                            }
                        });
                    });
            });
    }

    fn ui_lobby_browser(&mut self, ctx: &egui::Context) {
        let t = self.ui_time;
        egui::CentralPanel::default()
            .frame(egui::Frame::none().inner_margin(24.0))
            .show(ctx, |ui| {
                draw_animated_neon_backdrop(
                    ui.painter(),
                    ctx.screen_rect(),
                    t,
                    NEON_MAGENTA,
                    NEON_CYAN,
                );
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.vertical_centered(|ui| {
                            ui.set_max_width(880.0);
                            ui.horizontal(|ui| {
                                if neon_button(
                                    ui,
                                    t,
                                    "← Назад",
                                    NEON_CYAN,
                                    Vec2::new(112.0, 36.0),
                                    true,
                                )
                                .clicked()
                                {
                                    self.cleanup_network();
                                    self.screen = AppScreen::MainMenu;
                                }
                                ui.add_space(14.0);
                                ui.label(
                                    RichText::new("ПОИСК ЛОББИ В ЛОКАЛЬНОЙ СЕТИ (LAN)")
                                        .size(24.0)
                                        .strong()
                                        .color(NEON_CYAN),
                                );
                            });
                            ui.add_space(14.0);

                            // Controls + Live Radar
                            neon_card(ui, t, NEON_CYAN, false, 14.0, |ui| {
                                let scanning = self.scan_rx.is_some();
                                ui.horizontal(|ui| {
                                    draw_radar_scanner(
                                        ui,
                                        t,
                                        scanning,
                                        self.discovered_lobbies.len(),
                                    );
                                    ui.add_space(10.0);
                                    ui.vertical(|ui| {
                                        ui.horizontal(|ui| {
                                            if neon_button(
                                                ui,
                                                t,
                                                if scanning {
                                                    "Сканирование..."
                                                } else {
                                                    "⟳  Обновить поиск LAN"
                                                },
                                                NEON_CYAN,
                                                Vec2::new(205.0, 36.0),
                                                !scanning,
                                            )
                                            .clicked()
                                            {
                                                self.scan_rx = Some(spawn_lan_scan());
                                            }
                                            ui.add_space(12.0);
                                            ui.label(
                                                RichText::new("Прямое подключение (IP:Порт):")
                                                    .size(13.5),
                                            );
                                            ui.add(
                                                egui::TextEdit::singleline(&mut self.manual_ip)
                                                    .desired_width(175.0),
                                            );
                                            if neon_button(
                                                ui,
                                                t,
                                                "Подключиться",
                                                NEON_GREEN,
                                                Vec2::new(135.0, 36.0),
                                                true,
                                            )
                                            .clicked()
                                            {
                                                let target = self.manual_ip.trim().to_string();
                                                if !target.is_empty() {
                                                    let with_port = if target.contains(':') {
                                                        target
                                                    } else {
                                                        format!("{}:{}", target, DEFAULT_TCP_PORT)
                                                    };
                                                    self.connect_to_lobby(with_port);
                                                }
                                            }
                                        });
                                        ui.add_space(4.0);
                                        ui.label(
                                            RichText::new(if scanning {
                                                "Отправка UDP-сигналов по сети (порты 41234–41238)..."
                                            } else {
                                                "Автопоиск ищет открытые комнаты по локальной сети или в соседнем окне."
                                            })
                                            .size(12.0)
                                            .color(Color32::from_rgb(148, 163, 184)),
                                        );
                                    });
                                });
                            });

                            if let Some((msg, is_err)) = &self.status_msg {
                                ui.add_space(8.0);
                                let col = if *is_err {
                                    Color32::from_rgb(248, 113, 113)
                                } else {
                                    NEON_CYAN
                                };
                                ui.label(RichText::new(msg).color(col).size(14.0).strong());
                            }

                            ui.add_space(14.0);

                            // Lobby list
                            let mut join_addr: Option<String> = None;
                            let lobbies = self.discovered_lobbies.clone();
                            neon_card(ui, t, NEON_BLUE, true, 16.0, |ui| {
                                ui.set_min_height(280.0);
                                ui.set_min_width(840.0);
                                if lobbies.is_empty() {
                                    ui.centered_and_justified(|ui| {
                                        ui.label(
                                            RichText::new(
                                                "Открытых лобби пока не найдено.\n\
                                                 Запустите «Создать лобби (LAN)» на другом ПК в сети (или во втором окне) и нажмите «Обновить поиск LAN».",
                                            )
                                            .color(Color32::from_rgb(148, 163, 184))
                                            .size(14.5),
                                        );
                                    });
                                } else {
                                    for entry in &lobbies {
                                        neon_card(ui, t, NEON_CYAN, false, 12.0, |ui| {
                                            ui.horizontal(|ui| {
                                                ui.vertical(|ui| {
                                                    ui.label(
                                                        RichText::new(&entry.info.lobby_name)
                                                            .size(16.5)
                                                            .strong()
                                                            .color(Color32::WHITE),
                                                    );
                                                    ui.label(
                                                        RichText::new(format!(
                                                            "Хост: {}  |  {}  |  {}  |  {}:{}",
                                                            entry.info.host_name,
                                                            entry.info.mode.display_name(),
                                                            entry.info.theme.display_name(),
                                                            entry.addr_ip,
                                                            entry.info.tcp_port
                                                        ))
                                                        .size(12.5)
                                                        .color(Color32::from_rgb(148, 163, 184)),
                                                    );
                                                });
                                                ui.with_layout(
                                                    Layout::right_to_left(Align::Center),
                                                    |ui| {
                                                        let full = entry.info.player_count
                                                            >= entry.info.max_players
                                                            || entry.info.in_match;
                                                        let btn_label = if entry.info.in_match {
                                                            format!(
                                                                "В бою ({}/{})",
                                                                entry.info.player_count,
                                                                entry.info.max_players
                                                            )
                                                        } else if full {
                                                            format!(
                                                                "Занято ({}/{})",
                                                                entry.info.player_count,
                                                                entry.info.max_players
                                                            )
                                                        } else {
                                                            format!(
                                                                "Войти ({}/{})",
                                                                entry.info.player_count,
                                                                entry.info.max_players
                                                            )
                                                        };
                                                        if neon_button(
                                                            ui,
                                                            t,
                                                            &btn_label,
                                                            NEON_GREEN,
                                                            Vec2::new(145.0, 38.0),
                                                            !full,
                                                        )
                                                        .clicked()
                                                        {
                                                            join_addr = Some(format!(
                                                                "{}:{}",
                                                                entry.addr_ip, entry.info.tcp_port
                                                            ));
                                                        }
                                                    },
                                                );
                                            });
                                        });
                                        ui.add_space(8.0);
                                    }
                                }
                            });

                            if let Some(addr) = join_addr {
                                self.connect_to_lobby(addr);
                            }
                        });
                    });
            });
    }

    fn ui_host_lobby(&mut self, ctx: &egui::Context) {
        let mut launch_clicked = false;
        let mut close_clicked = false;
        let mut add_bot_clicked = false;
        let mut remove_slot: Option<usize> = None;
        let mut settings_changed = false;
        let t = self.ui_time;

        let (ip_port, lobby_name_title, host_display_name) =
            match (&self.host_net, &self.lobby_state) {
                (Some(n), Some(l)) => (
                    format!("{}:{}", n.local_ip, n.tcp_port),
                    l.lobby_name.clone(),
                    l.players
                        .first()
                        .map(|p| p.name.clone())
                        .unwrap_or_else(|| "Хост".to_string()),
                ),
                _ => return,
            };

        egui::CentralPanel::default()
            .frame(egui::Frame::none().inner_margin(20.0))
            .show(ctx, |ui| {
                draw_animated_neon_backdrop(
                    ui.painter(),
                    ctx.screen_rect(),
                    t,
                    NEON_BLUE,
                    NEON_CYAN,
                );
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.vertical_centered(|ui| {
                            ui.set_max_width(960.0);
                            ui.horizontal(|ui| {
                                if neon_button(
                                    ui,
                                    t,
                                    "← Закрыть",
                                    NEON_MAGENTA,
                                    Vec2::new(124.0, 36.0),
                                    true,
                                )
                                .clicked()
                                {
                                    close_clicked = true;
                                }
                                ui.add_space(12.0);
                                ui.label(
                                    RichText::new(format!("ЛОББИ: {}", lobby_name_title))
                                        .size(24.0)
                                        .strong()
                                        .color(NEON_CYAN),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.label(
                                        RichText::new(format!("IP для подключения: {}", ip_port))
                                            .size(14.5)
                                            .strong()
                                            .color(NEON_AMBER),
                                    );
                                });
                            });
                            ui.add_space(12.0);

                            // Mode, Visual Style & Map Layout Picker (after lobby launch!)
                            let lobby_snapshot_vals = self.lobby_state.as_ref().map(|l| {
                                (
                                    l.mode,
                                    l.theme,
                                    l.layout,
                                    l.starting_gold,
                                    l.lobby_name.clone(),
                                )
                            });
                            if let Some((prev_mode, prev_theme, prev_layout, prev_gold, mut edit_name)) =
                                lobby_snapshot_vals
                            {
                                neon_card(ui, t, NEON_CYAN, false, 10.0, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.label(RichText::new("Название комнаты:").strong());
                                        let r = ui.add(
                                            egui::TextEdit::singleline(&mut edit_name)
                                                .desired_width(240.0)
                                                .char_limit(24),
                                        );
                                        if r.changed() {
                                            if let Some(lobby) = &mut self.lobby_state {
                                                lobby.lobby_name = edit_name;
                                                settings_changed = true;
                                            }
                                        }
                                        ui.add_space(20.0);
                                        let mut new_gold = prev_gold;
                                        ui.label(RichText::new("Стартовое золото:").strong());
                                        ui.selectable_value(&mut new_gold, 220, "220 (Стандарт)");
                                        ui.selectable_value(&mut new_gold, 360, "360 (Ускоренный)");
                                        if let Some(lobby) = &mut self.lobby_state {
                                            if lobby.starting_gold != new_gold {
                                                lobby.starting_gold = new_gold;
                                                settings_changed = true;
                                            }
                                        }
                                    });
                                });
                                ui.add_space(10.0);

                                self.draft_mode = prev_mode;
                                self.draft_theme = prev_theme;
                                self.draft_layout = prev_layout;
                                self.ui_mode_and_theme_picker(ui, true);

                                if let Some(lobby) = &mut self.lobby_state {
                                    lobby.mode = self.draft_mode;
                                    lobby.theme = self.draft_theme;
                                    lobby.layout = self.draft_layout;
                                    if lobby.mode != prev_mode
                                        || lobby.theme != prev_theme
                                        || lobby.layout != prev_layout
                                    {
                                        settings_changed = true;
                                    }
                                }
                            }

                            ui.add_space(12.0);

                            let player_count = self
                                .lobby_state
                                .as_ref()
                                .map(|l| l.players.len())
                                .unwrap_or(1);
                            let all_ready = self
                                .lobby_state
                                .as_ref()
                                .map(|l| l.players.iter().all(|p| p.ready))
                                .unwrap_or(false);

                            ui.columns(2, |cols| {
                                neon_card(&mut cols[0], t, NEON_BLUE, false, 12.0, |ui| {
                                    ui.set_min_height(185.0);
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(format!(
                                                "Участники ({}/{})",
                                                player_count, MAX_PLAYERS
                                            ))
                                            .size(16.0)
                                            .strong(),
                                        );
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            if ui
                                                .add_enabled(
                                                    player_count < MAX_PLAYERS,
                                                    egui::Button::new("+ Добавить бота"),
                                                )
                                                .clicked()
                                            {
                                                add_bot_clicked = true;
                                            }
                                            egui::ComboBox::from_id_source("host_bot_diff")
                                                .selected_text(self.draft_difficulty.display_name())
                                                .width(105.0)
                                                .show_ui(ui, |ui| {
                                                    for diff in BotDifficulty::ALL {
                                                        ui.selectable_value(
                                                            &mut self.draft_difficulty,
                                                            diff,
                                                            diff.display_name(),
                                                        );
                                                    }
                                                });
                                        });
                                    });
                                    ui.separator();
                                    egui::ScrollArea::vertical()
                                        .max_height(132.0)
                                        .show(ui, |ui| {
                                            if let Some(lobby) = &self.lobby_state {
                                                for (idx, p) in lobby.players.iter().enumerate() {
                                                    let col = PlayerId(idx as u8).color();
                                                    ui.horizontal(|ui| {
                                                        ui.colored_label(col, "●");
                                                        let role = if p.is_host {
                                                            "Хост"
                                                        } else if p.is_bot {
                                                            "ИИ"
                                                        } else {
                                                            "LAN"
                                                        };
                                                        ui.label(
                                                            RichText::new(format!(
                                                                "{}. {} ({})",
                                                                idx + 1,
                                                                p.name,
                                                                role
                                                            ))
                                                            .color(col)
                                                            .strong(),
                                                        );
                                                        if p.ready {
                                                            ui.label(
                                                                RichText::new("[Готов]")
                                                                    .color(NEON_GREEN)
                                                                    .size(12.0),
                                                            );
                                                        } else {
                                                            ui.label(
                                                                RichText::new("[Выбирает...]")
                                                                    .color(NEON_AMBER)
                                                                    .size(12.0),
                                                            );
                                                        }
                                                        if idx >= 1 {
                                                            ui.with_layout(
                                                                Layout::right_to_left(Align::Center),
                                                                |ui| {
                                                                    if ui
                                                                        .small_button(if p.is_bot {
                                                                            "Убрать"
                                                                        } else {
                                                                            "Кик"
                                                                        })
                                                                        .clicked()
                                                                    {
                                                                        remove_slot = Some(idx);
                                                                    }
                                                                },
                                                            );
                                                        }
                                                    });
                                                }
                                                if lobby.players.len() < MAX_PLAYERS {
                                                    ui.add_space(4.0);
                                                    ui.label(
                                                        RichText::new(
                                                            "Друзья из локальной сети могут подключаться (до 10 игроков)...",
                                                        )
                                                        .size(12.0)
                                                        .color(Color32::from_rgb(148, 163, 184)),
                                                    );
                                                }
                                            }
                                        });
                                });

                                neon_card(&mut cols[1], t, NEON_CYAN, false, 12.0, |ui| {
                                    ui.set_min_height(185.0);
                                    ui.label(RichText::new("Чат лобби").size(16.0).strong());
                                    ui.separator();
                                    egui::ScrollArea::vertical()
                                        .max_height(114.0)
                                        .stick_to_bottom(true)
                                        .show(ui, |ui| {
                                            if let Some(lobby) = &self.lobby_state {
                                                for line in &lobby.chat {
                                                    ui.label(RichText::new(line).size(12.5));
                                                }
                                            }
                                        });
                                    ui.horizontal(|ui| {
                                        let resp = ui.add(
                                            egui::TextEdit::singleline(&mut self.chat_input)
                                                .desired_width(300.0)
                                                .hint_text("Сообщение в комнату..."),
                                        );
                                        let enter = resp.lost_focus()
                                            && ui.input(|i| i.key_pressed(Key::Enter));
                                        if (ui.button("Отпр.").clicked() || enter)
                                            && !self.chat_input.trim().is_empty()
                                        {
                                            if let Some(lobby) = &mut self.lobby_state {
                                                let msg = format!(
                                                    "{}: {}",
                                                    host_display_name,
                                                    self.chat_input.trim()
                                                );
                                                lobby.chat.push(msg);
                                                if lobby.chat.len() > 50 {
                                                    lobby.chat.remove(0);
                                                }
                                                self.chat_input.clear();
                                                settings_changed = true;
                                            }
                                        }
                                    });
                                });
                            });

                            ui.add_space(16.0);
                            let can_start = player_count >= 2;
                            let btn_text = if !can_start {
                                "Добавьте бота или дождитесь 2-го игрока...".to_string()
                            } else if !all_ready {
                                format!(
                                    "▶  ЗАПУСТИТЬ ({} чел. • не все нажали Готов)",
                                    player_count
                                )
                            } else {
                                format!("▶   ЗАПУСТИТЬ БОЙ ({} ИГРОКОВ)", player_count)
                            };
                            if neon_button(
                                ui,
                                t,
                                &btn_text,
                                NEON_GREEN,
                                Vec2::new(410.0, 48.0),
                                can_start,
                            )
                            .clicked()
                            {
                                launch_clicked = true;
                            }
                        });
                    });
            });

        if close_clicked {
            self.cleanup_network();
            self.screen = AppScreen::MainMenu;
            return;
        }
        if add_bot_clicked {
            if let Some(lobby) = &mut self.lobby_state {
                if lobby.players.len() < MAX_PLAYERS {
                    let slot = lobby.players.len() as u8;
                    let bname = format!(
                        "Бот {} ({})",
                        slot + 1,
                        self.draft_difficulty.display_name()
                    );
                    lobby.players.push(LobbyPlayerInfo {
                        slot,
                        name: bname.clone(),
                        is_host: false,
                        is_bot: true,
                        bot_difficulty: self.draft_difficulty,
                        ready: true,
                    });
                    self.host_slot_clients.push(None);
                    lobby.chat.push(format!("+ Добавлен {}", bname));
                    settings_changed = true;
                }
            }
        }
        if let Some(slot) = remove_slot {
            if slot >= 1 && slot < self.host_slot_clients.len() {
                if let Some(cid) = self.host_slot_clients.remove(slot) {
                    if let Some(net) = &self.host_net {
                        net.kick_guest(cid, "Вы были исключены хостом".to_string());
                    }
                }
                if let Some(lobby) = &mut self.lobby_state {
                    if slot < lobby.players.len() {
                        let old = lobby.players.remove(slot);
                        lobby.chat.push(format!("- {} удалён из комнаты", old.name));
                    }
                }
                settings_changed = true;
            }
        }
        if settings_changed {
            self.sync_host_lobby_to_guests();
        }
        if launch_clicked {
            self.launch_lan_match();
        }
    }

    fn ui_guest_lobby(&mut self, ctx: &egui::Context) {
        let mut leave_clicked = false;
        let mut ready_toggle: Option<bool> = None;
        let mut chat_to_send: Option<String> = None;
        let t = self.ui_time;

        let Some(lobby) = self.lobby_state.clone() else {
            return;
        };
        let my_slot = self.local_guest_slot as usize;
        let my_ready = lobby
            .players
            .get(my_slot)
            .map(|p| p.ready)
            .unwrap_or(false);

        egui::CentralPanel::default()
            .frame(egui::Frame::none().inner_margin(20.0))
            .show(ctx, |ui| {
                draw_animated_neon_backdrop(
                    ui.painter(),
                    ctx.screen_rect(),
                    t,
                    NEON_CYAN,
                    NEON_PURPLE,
                );
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.vertical_centered(|ui| {
                            ui.set_max_width(960.0);
                            ui.horizontal(|ui| {
                                if neon_button(
                                    ui,
                                    t,
                                    "← Выйти",
                                    NEON_MAGENTA,
                                    Vec2::new(112.0, 36.0),
                                    true,
                                )
                                .clicked()
                                {
                                    leave_clicked = true;
                                }
                                ui.add_space(12.0);
                                ui.label(
                                    RichText::new(format!("ЛОББИ: {}", lobby.lobby_name))
                                        .size(24.0)
                                        .strong()
                                        .color(NEON_CYAN),
                                );
                            });
                            ui.add_space(12.0);

                            self.draft_mode = lobby.mode;
                            self.draft_theme = lobby.theme;
                            self.draft_layout = lobby.layout;
                            self.ui_mode_and_theme_picker(ui, false);

                            ui.add_space(12.0);
                            ui.columns(2, |cols| {
                                neon_card(&mut cols[0], t, NEON_BLUE, false, 12.0, |ui| {
                                    ui.set_min_height(175.0);
                                    ui.label(
                                        RichText::new(format!(
                                            "Участники ({}/{})",
                                            lobby.players.len(),
                                            lobby.max_players
                                        ))
                                        .size(16.0)
                                        .strong(),
                                    );
                                    ui.separator();
                                    egui::ScrollArea::vertical()
                                        .max_height(114.0)
                                        .show(ui, |ui| {
                                            for (idx, p) in lobby.players.iter().enumerate() {
                                                let col = PlayerId(idx as u8).color();
                                                let is_me = idx == my_slot;
                                                let role = if p.is_host {
                                                    "Хост"
                                                } else if p.is_bot {
                                                    "ИИ"
                                                } else if is_me {
                                                    "ВЫ"
                                                } else {
                                                    "LAN"
                                                };
                                                let ready_str = if p.ready {
                                                    "[ГОТОВ]"
                                                } else {
                                                    "[Не готов]"
                                                };
                                                ui.horizontal(|ui| {
                                                    ui.colored_label(col, "●");
                                                    ui.label(
                                                        RichText::new(format!(
                                                            "{}. {} ({})",
                                                            idx + 1,
                                                            p.name,
                                                            role
                                                        ))
                                                        .color(col)
                                                        .strong(),
                                                    );
                                                    ui.label(
                                                        RichText::new(ready_str)
                                                            .color(if p.ready {
                                                                NEON_GREEN
                                                            } else {
                                                                NEON_AMBER
                                                            })
                                                            .size(12.0),
                                                    );
                                                });
                                            }
                                        });
                                    ui.add_space(4.0);
                                    ui.label(
                                        RichText::new(format!(
                                            "Стартовое золото: {}",
                                            lobby.starting_gold
                                        ))
                                        .size(12.5)
                                        .color(Color32::from_rgb(148, 163, 184)),
                                    );
                                });

                                neon_card(&mut cols[1], t, NEON_CYAN, false, 12.0, |ui| {
                                    ui.set_min_height(175.0);
                                    ui.label(RichText::new("Чат лобби").size(16.0).strong());
                                    ui.separator();
                                    egui::ScrollArea::vertical()
                                        .max_height(110.0)
                                        .stick_to_bottom(true)
                                        .show(ui, |ui| {
                                            for line in &lobby.chat {
                                                ui.label(RichText::new(line).size(12.5));
                                            }
                                        });
                                    ui.horizontal(|ui| {
                                        let resp = ui.add(
                                            egui::TextEdit::singleline(&mut self.chat_input)
                                                .desired_width(300.0)
                                                .hint_text("Написать в комнату..."),
                                        );
                                        let enter = resp.lost_focus()
                                            && ui.input(|i| i.key_pressed(Key::Enter));
                                        if (ui.button("Отпр.").clicked() || enter)
                                            && !self.chat_input.trim().is_empty()
                                        {
                                            chat_to_send = Some(self.chat_input.trim().to_string());
                                            self.chat_input.clear();
                                        }
                                    });
                                });
                            });

                            ui.add_space(16.0);
                            let next_ready = !my_ready;
                            let btn_label = if my_ready {
                                "✓  ВЫ ГОТОВЫ (ОЖИДАНИЕ ХОСТА)"
                            } else {
                                "▶   НАЖАТЬ «ГОТОВ»"
                            };
                            let btn_col = if my_ready { NEON_GREEN } else { NEON_CYAN };
                            if neon_button(
                                ui,
                                t,
                                btn_label,
                                btn_col,
                                Vec2::new(360.0, 48.0),
                                true,
                            )
                            .clicked()
                            {
                                ready_toggle = Some(next_ready);
                            }
                        });
                    });
            });

        if leave_clicked {
            self.cleanup_network();
            self.screen = AppScreen::MainMenu;
            return;
        }
        if let Some(r) = ready_toggle {
            if let Some(cnet) = &self.client_net {
                cnet.send(NetPacket::SetReady { ready: r });
            }
        }
        if let Some(txt) = chat_to_send {
            if let Some(cnet) = &self.client_net {
                cnet.send(NetPacket::Chat { text: txt });
            }
        }
    }

    fn ui_mode_and_theme_picker(&mut self, ui: &mut egui::Ui, editable: bool) {
        let t = self.ui_time;
        // 1. Game Mode (all 4 in a 2x2 grid)
        neon_card(ui, t, NEON_CYAN, false, 12.0, |ui| {
            ui.label(RichText::new("Режим игры (4 режима):").size(15.5).strong());
            ui.add_space(6.0);
            for (r_idx, chunk) in GameMode::ALL.chunks(2).enumerate() {
                if r_idx > 0 {
                    ui.add_space(6.0);
                }
                ui.columns(2, |cols| {
                    for (idx, mode) in chunk.iter().enumerate() {
                        let selected = self.draft_mode == *mode;
                        let accent = if *mode == GameMode::ChaosRandom {
                            NEON_MAGENTA
                        } else {
                            NEON_CYAN
                        };
                        let fill = if selected {
                            if *mode == GameMode::ChaosRandom {
                                Color32::from_rgb(56, 20, 74)
                            } else {
                                Color32::from_rgb(12, 68, 108)
                            }
                        } else {
                            Color32::from_rgb(18, 26, 44)
                        };
                        let stroke = if selected {
                            Stroke::new(2.2_f32, accent)
                        } else {
                            Stroke::new(1.0_f32, Color32::from_rgb(45, 65, 96))
                        };
                        let resp = egui::Frame::none()
                            .fill(fill)
                            .stroke(stroke)
                            .rounding(8.0)
                            .inner_margin(10.0)
                            .show(&mut cols[idx], |ui| {
                                ui.set_min_height(66.0);
                                ui.label(RichText::new(mode.display_name()).size(14.0).strong());
                                ui.add_space(3.0);
                                ui.label(
                                    RichText::new(mode.short_desc())
                                        .size(12.0)
                                        .color(Color32::from_rgb(203, 213, 225)),
                                );
                            })
                            .response;
                        if editable && resp.interact(egui::Sense::click()).clicked() {
                            self.draft_mode = *mode;
                        }
                    }
                });
            }
        });

        ui.add_space(10.0);

        // 2. Visual Theme (all 3)
        neon_card(ui, t, NEON_BLUE, false, 12.0, |ui| {
            ui.label(
                RichText::new("Визуальный стиль карты, башен и юнитов:")
                    .size(15.5)
                    .strong(),
            );
            ui.add_space(6.0);
            ui.columns(3, |cols| {
                for (idx, theme) in VisualTheme::ALL.iter().enumerate() {
                    let selected = self.draft_theme == *theme;
                    let pal = theme.palette();
                    let stroke = if selected {
                        Stroke::new(2.4_f32, pal.p1_accent)
                    } else {
                        Stroke::new(1.0_f32, Color32::from_rgb(45, 65, 96))
                    };
                    let resp = egui::Frame::none()
                        .fill(pal.board_bg)
                        .stroke(stroke)
                        .rounding(8.0)
                        .inner_margin(10.0)
                        .show(&mut cols[idx], |ui| {
                            ui.set_min_height(146.0);
                            draw_theme_mini_preview(&self.assets, ui, *theme);
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                ui.colored_label(pal.p1_accent, "■");
                                ui.colored_label(pal.tower_colors[1], "■");
                                ui.colored_label(pal.p2_accent, "■");
                                ui.label(RichText::new(theme.display_name()).size(14.0).strong());
                            });
                            ui.add_space(3.0);
                            ui.label(
                                RichText::new(theme.short_desc())
                                    .size(12.0)
                                    .color(Color32::from_rgb(203, 213, 225)),
                            );
                        })
                        .response;
                    if editable && resp.interact(egui::Sense::click()).clicked() {
                        self.draft_theme = *theme;
                    }
                }
            });

            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Маршрут дороги:")
                        .size(13.5)
                        .strong()
                        .color(Color32::from_rgb(203, 213, 225)),
                );
                ui.add_space(6.0);
                for layout in MapLayout::ALL {
                    let selected = self.draft_layout == layout;
                    let fill = if selected {
                        Color32::from_rgb(20, 74, 118)
                    } else {
                        Color32::from_rgb(18, 26, 44)
                    };
                    let stroke = if selected {
                        Stroke::new(1.8_f32, NEON_CYAN)
                    } else {
                        Stroke::new(1.0_f32, Color32::from_rgb(52, 72, 106))
                    };
                    let btn = egui::Button::new(
                        RichText::new(layout.display_name())
                            .size(12.5)
                            .strong()
                            .color(if selected {
                                Color32::WHITE
                            } else {
                                Color32::from_rgb(186, 200, 220)
                            }),
                    )
                    .fill(fill)
                    .stroke(stroke);
                    if ui.add_enabled(editable, btn).clicked() {
                        self.draft_layout = layout;
                    }
                }
            });
        });
    }

    fn ui_in_game(&mut self, ctx: &egui::Context) {
        let Some(driver) = &self.match_driver else {
            return;
        };

        let (snap, local_player, is_solo, solo_speed) = match driver {
            MatchDriver::Solo { sim, speed, .. } => (sim.snapshot(), PlayerId::P1, true, *speed),
            MatchDriver::LanHost { sim, .. } => (sim.snapshot(), PlayerId::P1, false, 1.0),
            MatchDriver::LanGuest {
                local_player,
                snapshot,
                ..
            } => (snapshot.clone(), *local_player, false, 1.0),
        };
        let is_paused = snap.paused_by.is_some();

        // Keep selected attack target valid & alive
        if snap.players.len() >= 2 {
            let valid = self.target_opponent.map_or(false, |tid| {
                tid != local_player
                    && snap
                        .players
                        .get(tid.index())
                        .map_or(false, |p| !p.eliminated)
            });
            if !valid {
                self.target_opponent = snap
                    .players
                    .iter()
                    .find(|p| p.id != local_player && !p.eliminated)
                    .or_else(|| snap.players.iter().find(|p| p.id != local_player))
                    .map(|p| p.id);
            }
        }

        let mut toggle_pause = false;

        // Handle Keyboard Hotkeys
        if !ctx.wants_keyboard_input() && snap.winner.is_none() {
            ctx.input(|i| {
                if i.key_pressed(Key::P) {
                    toggle_pause = true;
                } else if i.key_pressed(Key::Escape) {
                    if self.show_help {
                        self.show_help = false;
                    } else if self.selected_build.is_some()
                        || self.dragging_build.is_some()
                        || self.selected_tower_id.is_some()
                    {
                        self.selected_build = None;
                        self.dragging_build = None;
                        self.selected_tower_id = None;
                    } else {
                        toggle_pause = true;
                    }
                } else if !is_paused {
                    if i.key_pressed(Key::Num1) {
                        self.selected_build = Some(TowerKind::Rapid);
                    } else if i.key_pressed(Key::Num2) {
                        self.selected_build = Some(TowerKind::Splash);
                    } else if i.key_pressed(Key::Num3) {
                        self.selected_build = Some(TowerKind::Slow);
                    } else if i.key_pressed(Key::Num4) {
                        self.selected_build = Some(TowerKind::Sniper);
                    } else if i.key_pressed(Key::Tab) && snap.mode == GameMode::TugOfWar {
                        self.selected_lane = 1 - self.selected_lane;
                    }
                }
            });
        }

        let mut pending_actions: Vec<PlayerAction> = Vec::new();
        if !ctx.wants_keyboard_input() && snap.winner.is_none() && !is_paused {
            ctx.input(|i| {
                if snap.mode != GameMode::RaceSurvival {
                    if i.key_pressed(Key::Q) {
                        pending_actions.push(PlayerAction::SendUnit {
                            kind: UnitKind::Scout,
                            target: self.target_opponent,
                            lane: self.selected_lane,
                        });
                    } else if i.key_pressed(Key::W) {
                        pending_actions.push(PlayerAction::SendUnit {
                            kind: UnitKind::Soldier,
                            target: self.target_opponent,
                            lane: self.selected_lane,
                        });
                    } else if i.key_pressed(Key::E) {
                        pending_actions.push(PlayerAction::SendUnit {
                            kind: UnitKind::Tank,
                            target: self.target_opponent,
                            lane: self.selected_lane,
                        });
                    } else if i.key_pressed(Key::R) {
                        pending_actions.push(PlayerAction::SendUnit {
                            kind: UnitKind::Swarm,
                            target: self.target_opponent,
                            lane: self.selected_lane,
                        });
                    } else if i.key_pressed(Key::F) {
                        pending_actions.push(PlayerAction::SendUnit {
                            kind: UnitKind::Boss,
                            target: self.target_opponent,
                            lane: self.selected_lane,
                        });
                    }
                }
                if (is_solo || snap.mode == GameMode::RaceSurvival) && i.key_pressed(Key::Space) {
                    pending_actions.push(PlayerAction::CallNextWave);
                }

                if i.key_pressed(Key::Z) {
                    pending_actions.push(PlayerAction::UseAbility(AbilityKind::OrbitalStrike));
                } else if i.key_pressed(Key::C) {
                    pending_actions.push(PlayerAction::UseAbility(AbilityKind::CryoStorm));
                } else if i.key_pressed(Key::V) {
                    pending_actions.push(PlayerAction::UseAbility(AbilityKind::TowerOverdrive));
                } else if i.key_pressed(Key::G) {
                    pending_actions.push(PlayerAction::UpgradeEconomy);
                } else if i.key_pressed(Key::H) {
                    pending_actions.push(PlayerAction::RepairBase);
                }

                if let Some(tid) = self.selected_tower_id {
                    if i.key_pressed(Key::U) {
                        pending_actions.push(PlayerAction::UpgradeTower { tower_id: tid });
                    } else if i.key_pressed(Key::X) || i.key_pressed(Key::Delete) {
                        pending_actions.push(PlayerAction::SellTower { tower_id: tid });
                    } else if i.key_pressed(Key::T) {
                        if let Some(t) = snap.towers.iter().find(|t| t.id == tid) {
                            pending_actions.push(PlayerAction::SetTargeting {
                                tower_id: tid,
                                priority: t.priority.next(),
                            });
                        }
                    }
                }
            });
        }

        let pal = snap.theme.palette();
        let t_ui = self.ui_time;
        let local_col = local_player.color();
        let mut exit_to_menu = false;
        let mut rematch_solo = false;
        let mut host_to_lobby = false;
        let mut toggle_speed = false;

        // TOP HUD BAR (Clean High-Contrast Tactical Header)
        egui::TopBottomPanel::top("hud_top")
            .frame(
                egui::Frame::none()
                    .fill(Color32::from_rgb(9, 14, 26))
                    .stroke(Stroke::new(1.0_f32, Color32::from_rgb(38, 56, 86)))
                    .inner_margin(egui::Margin::symmetric(12.0, 6.0)),
            )
            .show(ctx, |ui| {
                let me = &snap.players[local_player.index()];
                let opp_opt = self
                    .target_opponent
                    .and_then(|id| snap.players.get(id.index()))
                    .or_else(|| snap.players.iter().find(|p| p.id != local_player));
                let alive_count = snap.players.iter().filter(|p| !p.eliminated).count();

                let total_w = ui.available_width();
                let card_w = (total_w * 0.21).clamp(210.0, 255.0);
                let btns_w = if is_solo { 338.0 } else { 284.0 };
                let mid_w = (total_w - card_w * 2.0 - btns_w - 28.0).max(250.0);

                ui.horizontal(|ui| {
                    // 1. Local Player Card
                    ui.allocate_ui_with_layout(
                        Vec2::new(card_w, 46.0),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            draw_player_hud_card(
                                ui,
                                me,
                                local_col,
                                pal.gold_color,
                                true,
                                false,
                                t_ui,
                            );
                        },
                    );

                    // 2. Center Wave, Timers & Early Call UX
                    ui.allocate_ui_with_layout(
                        Vec2::new(mid_w, 46.0),
                        Layout::centered_and_justified(egui::Direction::TopDown),
                        |ui| {
                            let is_boss_wave = snap.wave > 0 && snap.wave % 5 == 0;
                            let border_col = if me.overdrive_timer > 0.0 {
                                NEON_CYAN
                            } else if is_boss_wave {
                                NEON_AMBER
                            } else {
                                Color32::from_rgb(48, 72, 108)
                            };
                            egui::Frame::none()
                                .fill(Color32::from_rgb(14, 21, 38))
                                .stroke(Stroke::new(1.1_f32, border_col))
                                .rounding(7.0)
                                .inner_margin(egui::Margin::symmetric(10.0, 4.0))
                                .show(ui, |ui| {
                                    ui.vertical_centered(|ui| {
                                        ui.horizontal(|ui| {
                                            let wave_tag = if snap.wave > 0 && snap.wave % 10 == 0 {
                                                format!("ВОЛНА {} 🔥x10", snap.wave)
                                            } else if is_boss_wave {
                                                format!("ВОЛНА {} ⚠ БОСС", snap.wave)
                                            } else {
                                                format!("ВОЛНА {}", snap.wave)
                                            };
                                            ui.label(
                                                RichText::new(format!(
                                                    "{}  •  Живых: {}/{}",
                                                    wave_tag,
                                                    alive_count,
                                                    snap.players.len()
                                                ))
                                                .size(12.0)
                                                .strong()
                                                .color(if is_boss_wave {
                                                    NEON_AMBER
                                                } else {
                                                    Color32::from_rgb(241, 245, 249)
                                                }),
                                            );
                                            if me.overdrive_timer > 0.0 {
                                                ui.label(
                                                    RichText::new(format!(
                                                        "⚡ ФОРСАЖ {:.1}с",
                                                        me.overdrive_timer
                                                    ))
                                                    .size(11.5)
                                                    .strong()
                                                    .color(NEON_CYAN),
                                                );
                                            }
                                            if snap.mode == GameMode::ChaosRandom
                                                && snap.chaos_event != ChaosEvent::None
                                            {
                                                ui.label(
                                                    RichText::new(snap.chaos_event.display_name())
                                                        .size(11.0)
                                                        .strong()
                                                        .color(NEON_MAGENTA),
                                                );
                                            }
                                            if (is_solo || snap.mode == GameMode::RaceSurvival)
                                                && snap.wave_timer > 1.8
                                                && !is_paused
                                            {
                                                ui.with_layout(
                                                    Layout::right_to_left(Align::Center),
                                                    |ui| {
                                                        if ui
                                                            .add(
                                                                egui::Button::new(
                                                                    RichText::new("⏩ Волна")
                                                                        .size(10.5)
                                                                        .strong(),
                                                                )
                                                                .fill(Color32::from_rgb(24, 78, 128)),
                                                            )
                                                            .on_hover_text(
                                                                "Вызвать следующую волну досрочно (+золото) [Space]",
                                                            )
                                                            .clicked()
                                                        {
                                                            pending_actions
                                                                .push(PlayerAction::CallNextWave);
                                                        }
                                                    },
                                                );
                                            }
                                        });
                                        ui.horizontal(|ui| {
                                            let wave_period = match snap.mode {
                                                GameMode::TugOfWar => 14.0,
                                                GameMode::RaceSurvival => 19.0,
                                                GameMode::ChaosRandom => 18.0,
                                                GameMode::PvpSend => 20.0,
                                            };
                                            let w_frac =
                                                (1.0 - (snap.wave_timer / wave_period)).clamp(0.0, 1.0);
                                            let i_frac = (1.0 - (snap.income_timer / 6.0)).clamp(0.0, 1.0);
                                            draw_mini_progress(
                                                ui,
                                                format!("Волна: {:.0}с", snap.wave_timer.max(0.0)),
                                                w_frac,
                                                NEON_AMBER,
                                                (mid_w * 0.43).max(95.0),
                                            );
                                            draw_mini_progress(
                                                ui,
                                                format!("Доход: {:.0}с", snap.income_timer.max(0.0)),
                                                i_frac,
                                                pal.gold_color,
                                                (mid_w * 0.43).max(95.0),
                                            );
                                        });
                                    });
                                });
                        },
                    );

                    // 3. Target / Opponent Card (clickable to cycle targets when >2 players)
                    ui.allocate_ui_with_layout(
                        Vec2::new(card_w, 46.0),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            if let Some(opp) = opp_opt {
                                draw_player_hud_card(
                                    ui,
                                    opp,
                                    opp.id.color(),
                                    pal.gold_color,
                                    false,
                                    matches!(snap.mode, GameMode::PvpSend | GameMode::ChaosRandom)
                                        && snap.players.len() > 2,
                                    t_ui,
                                );
                            }
                        },
                    );

                    // 4. Clean High-Contrast Right Control Buttons
                    ui.allocate_ui_with_layout(
                        Vec2::new(btns_w, 46.0),
                        Layout::right_to_left(Align::Center),
                        |ui| {
                            if ui
                                .add_sized(
                                    Vec2::new(66.0, 32.0),
                                    egui::Button::new(RichText::new("Выход").size(12.0).strong())
                                        .fill(Color32::from_rgb(76, 28, 42))
                                        .stroke(Stroke::new(1.0_f32, NEON_MAGENTA)),
                                )
                                .clicked()
                            {
                                exit_to_menu = true;
                            }
                            if ui
                                .add_sized(
                                    Vec2::new(72.0, 32.0),
                                    egui::Button::new(
                                        RichText::new(if is_paused { "▶ Игр." } else { "⏸ Пауза" })
                                            .size(12.0)
                                            .strong(),
                                    )
                                    .fill(if is_paused {
                                        Color32::from_rgb(20, 108, 62)
                                    } else {
                                        Color32::from_rgb(24, 36, 60)
                                    })
                                    .stroke(Stroke::new(
                                        1.0_f32,
                                        if is_paused { NEON_GREEN } else { NEON_CYAN },
                                    )),
                                )
                                .on_hover_text("Пауза / Продолжить [P или Esc]")
                                .clicked()
                            {
                                toggle_pause = true;
                            }
                            if ui
                                .add_sized(
                                    Vec2::new(72.0, 32.0),
                                    egui::Button::new(
                                        RichText::new("? Помощь").size(11.5).strong(),
                                    )
                                    .fill(Color32::from_rgb(20, 44, 74))
                                    .stroke(Stroke::new(1.0_f32, NEON_BLUE)),
                                )
                                .on_hover_text("Башни, юниты, навыки и клавиши")
                                .clicked()
                            {
                                self.show_help = !self.show_help;
                            }
                            if ui
                                .add_sized(
                                    Vec2::new(46.0, 32.0),
                                    egui::Button::new(RichText::new("🎥").size(14.0).strong())
                                        .fill(Color32::from_rgb(20, 34, 58))
                                        .stroke(Stroke::new(1.0_f32, NEON_CYAN)),
                                )
                                .on_hover_text("Сбросить ракурс 3D-камеры\n(ПКМ-драг: вращать • Колесо: зум)")
                                .clicked()
                            {
                                self.camera.reset(snap.mode == GameMode::TugOfWar);
                            }
                            if is_solo {
                                let spd_lbl = if solo_speed > 2.5 {
                                    "⏩ 3x"
                                } else if solo_speed > 1.5 {
                                    "⏩ 2x"
                                } else {
                                    "▶ 1x"
                                };
                                if ui
                                    .add_sized(
                                        Vec2::new(48.0, 32.0),
                                        egui::Button::new(RichText::new(spd_lbl).size(12.0).strong())
                                            .fill(if solo_speed > 1.5 {
                                                Color32::from_rgb(76, 52, 18)
                                            } else {
                                                Color32::from_rgb(24, 36, 60)
                                            })
                                            .stroke(Stroke::new(
                                                1.0_f32,
                                                if solo_speed > 1.5 { NEON_AMBER } else { NEON_CYAN },
                                            )),
                                    )
                                    .on_hover_text("Переключить скорость: 1x → 2x → 3x")
                                    .clicked()
                                {
                                    toggle_speed = true;
                                }
                            }
                        },
                    );
                });
            });

        // BOTTOM COMMAND DOCK (Living Neon Tower Cards + Inspector + Unit Send Cards)
        egui::TopBottomPanel::bottom("hud_bottom")
            .frame(
                egui::Frame::none()
                    .fill(Color32::from_rgb(8, 13, 25))
                    .stroke(Stroke::new(
                        1.4_f32,
                        Color32::from_rgba_unmultiplied(NEON_CYAN.r(), NEON_CYAN.g(), NEON_CYAN.b(), 145),
                    ))
                    .inner_margin(egui::Margin::symmetric(12.0, 8.0)),
            )
            .show(ctx, |ui| {
                let my_gold = snap.players[local_player.index()].gold;
                let avail_w = ui.available_width();
                let left_w = (avail_w * 0.34).clamp(340.0, 460.0);
                let right_w = if snap.mode == GameMode::RaceSurvival {
                    (avail_w * 0.25).clamp(240.0, 320.0)
                } else {
                    (avail_w * 0.38).clamp(380.0, 500.0)
                };
                let mid_w = (avail_w - left_w - right_w - 20.0).max(250.0);

                ui.horizontal(|ui| {
                    // ZONE 1: BUILD TOWERS (4 unique sprite cards with Click + Drag & Drop!)
                    ui.allocate_ui_with_layout(
                        Vec2::new(left_w, 146.0),
                        Layout::top_down(Align::LEFT),
                        |ui| {
                            let owned_count = snap.towers.iter().filter(|t| t.owner == local_player).count();
                            let cur_w = snap.wave.max(1);
                            let is_chaos = snap.mode == GameMode::ChaosRandom;
                            let chaos_cost = TowerKind::chaos_roll_cost(owned_count, cur_w);
                            ui.label(
                                RichText::new(if is_chaos {
                                    format!(
                                        "🎲 ХАОС-РУЛЕТКА [1-4]: случайная башня ({} зол.)",
                                        chaos_cost
                                    )
                                } else {
                                    "СТРОИТЬ БАШНИ [1-4]  (Клик или перетащите на карту)"
                                        .to_string()
                                })
                                .size(11.5)
                                .strong()
                                .color(if is_chaos { NEON_MAGENTA } else { NEON_CYAN }),
                            );
                            ui.add_space(4.0);
                            let card_w = ((left_w - 18.0) / 4.0).floor().max(76.0);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 5.0;
                                for kind in TowerKind::ALL {
                                    let cost = if is_chaos {
                                        chaos_cost
                                    } else {
                                        kind.dynamic_build_cost(owned_count, cur_w)
                                    };
                                    let selected = self.selected_build == Some(kind) || self.dragging_build == Some(kind);
                                    let can_afford = my_gold >= cost;
                                    let tcol = pal.tower_colors[kind.index()];
                                    let st = kind.stats(1);
                                    let card_resp = egui::Frame::none()
                                        .fill(if selected {
                                            Color32::from_rgb(28, 48, 82)
                                        } else {
                                            Color32::from_rgb(20, 29, 46)
                                        })
                                        .stroke(if selected {
                                            Stroke::new(2.0_f32, tcol)
                                        } else {
                                            Stroke::new(1.0_f32, pal.panel_border)
                                        })
                                        .rounding(7.0)
                                        .inner_margin(egui::Margin::symmetric(5.0, 5.0))
                                        .show(ui, |ui| {
                                            ui.set_min_size(Vec2::new(card_w - 12.0, 82.0));
                                            ui.set_max_width(card_w - 12.0);
                                            ui.vertical_centered(|ui| {
                                                ui.horizontal(|ui| {
                                                    ui.label(
                                                        RichText::new(format!("[{}]", kind.hotkey()))
                                                            .size(10.5)
                                                            .strong()
                                                            .color(tcol),
                                                    );
                                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                        ui.label(
                                                            RichText::new(kind.role_tag())
                                                                .size(9.5)
                                                                .color(Color32::from_rgb(148, 163, 184)),
                                                        );
                                                    });
                                                });
                                                let tint = if can_afford {
                                                    Color32::WHITE
                                                } else {
                                                    Color32::from_rgba_unmultiplied(180, 180, 180, 130)
                                                };
                                                ui.add(
                                                    egui::Image::new(self.assets.tower_icon(snap.theme, kind))
                                                        .fit_to_exact_size(Vec2::splat(38.0))
                                                        .tint(tint),
                                                );
                                                let title_lbl = if is_chaos {
                                                    "🎲 Случайная"
                                                } else {
                                                    snap.theme.tower_name(kind)
                                                };
                                                let cost_lbl = if is_chaos {
                                                    format!("🎲 {} зол.", cost)
                                                } else {
                                                    format!("{} зол.", cost)
                                                };
                                                ui.label(
                                                    RichText::new(title_lbl)
                                                        .size(10.5)
                                                        .strong()
                                                        .color(if can_afford {
                                                            Color32::from_rgb(241, 245, 249)
                                                        } else {
                                                            Color32::from_rgb(148, 163, 184)
                                                        }),
                                                );
                                                ui.label(
                                                    RichText::new(cost_lbl)
                                                        .size(11.0)
                                                        .strong()
                                                        .color(if can_afford {
                                                            pal.gold_color
                                                        } else {
                                                            Color32::from_rgb(248, 113, 113)
                                                        }),
                                                );
                                            });
                                        })
                                        .response
                                        .interact(egui::Sense::click_and_drag())
                                        .on_hover_text(if is_chaos {
                                            format!(
                                                "🎲 Хаос-рулетка — {} золота\nПостроит СЛУЧАЙНЫЙ тип башни с шансом на Ур.2 (23%) или Ур.3 (9%)!\nПеретащите на карту или выберите кликом.",
                                                cost
                                            )
                                        } else {
                                            format!(
                                                "{} ({})\nЦена: {} золота\nУрон: {:.0} | Интервал: {:.2}с | Дальность: {:.1}\nПеретащите на карту или выберите кликом!",
                                                snap.theme.tower_name(kind),
                                                kind.role_tag(),
                                                cost,
                                                st.damage,
                                                st.fire_interval,
                                                st.range
                                            )
                                        });
                                    if card_resp.drag_started() {
                                        self.dragging_build = Some(kind);
                                        self.selected_tower_id = None;
                                    } else if card_resp.clicked() {
                                        self.selected_build = if self.selected_build == Some(kind) {
                                            None
                                        } else {
                                            Some(kind)
                                        };
                                    }
                                }
                            });
                        },
                    );

                    ui.separator();

                    // ZONE 2: INSPECTOR / TACTICAL SUMMARY + COMMANDER ABILITIES [Z/C/V] + [G/H]
                    ui.allocate_ui_with_layout(
                        Vec2::new(mid_w, 146.0),
                        Layout::top_down(Align::LEFT),
                        |ui| {
                            let sel_tower = self.selected_tower_id.and_then(|id| {
                                snap.towers
                                    .iter()
                                    .find(|t| t.id == id && t.owner == local_player)
                            });
                            if let Some(t) = sel_tower {
                                let st = t.kind.stats(t.level);
                                egui::Frame::none()
                                    .fill(Color32::from_rgb(16, 24, 40))
                                    .stroke(Stroke::new(1.1_f32, pal.tower_colors[t.kind.index()]))
                                    .rounding(7.0)
                                    .inner_margin(egui::Margin::symmetric(8.0, 5.0))
                                    .show(ui, |ui| {
                                        ui.set_min_size(Vec2::new(mid_w - 16.0, 64.0));
                                        ui.horizontal(|ui| {
                                            ui.add(
                                                egui::Image::new(self.assets.tower_icon(snap.theme, t.kind))
                                                    .fit_to_exact_size(Vec2::splat(46.0)),
                                            );
                                            ui.add_space(6.0);
                                            ui.vertical(|ui| {
                                                let stars = match t.level {
                                                    1 => "★☆☆☆☆",
                                                    2 => "★★☆☆☆",
                                                    3 => "★★★☆☆",
                                                    4 => "★★★★☆",
                                                    _ => "★★★★★",
                                                };
                                                ui.label(
                                                    RichText::new(format!(
                                                        "{}  {} (Ур.{})  •  Уб.: {}",
                                                        snap.theme.tower_name(t.kind),
                                                        stars,
                                                        t.level,
                                                        t.kills
                                                    ))
                                                    .size(12.5)
                                                    .strong(),
                                                );
                                                ui.label(
                                                    RichText::new(format!(
                                                        "Урон: {:.0} | Скор.: {:.2}с | Дальн.: {:.1} | {}",
                                                        st.damage,
                                                        st.fire_interval,
                                                        st.range,
                                                        t.priority.display_name()
                                                    ))
                                                    .size(11.0)
                                                    .color(Color32::from_rgb(203, 213, 225)),
                                                );
                                                ui.add_space(2.0);
                                                ui.horizontal(|ui| {
                                                    if let Some(up_cost) = t.kind.upgrade_cost(t.level) {
                                                        if ui
                                                            .add_enabled(
                                                                my_gold >= up_cost,
                                                                egui::Button::new(
                                                                    RichText::new(format!("[U] Улучш. ({})", up_cost))
                                                                        .size(11.0)
                                                                        .strong(),
                                                                )
                                                                .fill(Color32::from_rgb(21, 128, 61)),
                                                            )
                                                            .clicked()
                                                        {
                                                            pending_actions.push(PlayerAction::UpgradeTower {
                                                                tower_id: t.id,
                                                            });
                                                        }
                                                    } else {
                                                        ui.label(
                                                            RichText::new("МАКС. УР. 5")
                                                                .size(11.0)
                                                                .strong()
                                                                .color(pal.gold_color),
                                                        );
                                                    }
                                                    if ui.button(RichText::new("[T] Цель").size(11.0)).clicked() {
                                                        pending_actions.push(PlayerAction::SetTargeting {
                                                            tower_id: t.id,
                                                            priority: t.priority.next(),
                                                        });
                                                    }
                                                    let refund = (t.invested_gold * 70) / 100;
                                                    if ui
                                                        .button(RichText::new(format!("[X] Продать +{}", refund)).size(11.0))
                                                        .clicked()
                                                    {
                                                        pending_actions.push(PlayerAction::SellTower {
                                                            tower_id: t.id,
                                                        });
                                                        self.selected_tower_id = None;
                                                    }
                                                });
                                            });
                                        });
                                    });
                            } else {
                                egui::Frame::none()
                                    .fill(Color32::from_rgb(14, 21, 38))
                                    .stroke(Stroke::new(1.0_f32, Color32::from_rgb(44, 68, 102)))
                                    .rounding(7.0)
                                    .inner_margin(egui::Margin::symmetric(8.0, 5.0))
                                    .show(ui, |ui| {
                                        ui.set_min_size(Vec2::new(mid_w - 16.0, 64.0));
                                        let me = &snap.players[local_player.index()];
                                        let opp_opt = self
                                            .target_opponent
                                            .and_then(|id| snap.players.get(id.index()))
                                            .or_else(|| {
                                                snap.players.iter().find(|p| p.id != local_player)
                                            });
                                        let alive_n =
                                            snap.players.iter().filter(|p| !p.eliminated).count();
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new("СВОДКА БОЯ")
                                                    .size(11.5)
                                                    .strong()
                                                    .color(NEON_CYAN),
                                            );
                                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                let summary_str = if snap.players.len() == 2 {
                                                    if let Some(opp) = opp_opt {
                                                        format!(
                                                            "Башни: {} vs {}  •  Убито: {} vs {}",
                                                            me.towers_built,
                                                            opp.towers_built,
                                                            me.enemies_killed,
                                                            opp.enemies_killed
                                                        )
                                                    } else {
                                                        format!(
                                                            "Башни: {}  •  Убито: {}",
                                                            me.towers_built, me.enemies_killed
                                                        )
                                                    }
                                                } else {
                                                    format!(
                                                        "Живых: {}/{}  •  Башни: {}  •  Убито: {}",
                                                        alive_n,
                                                        snap.players.len(),
                                                        me.towers_built,
                                                        me.enemies_killed
                                                    )
                                                };
                                                ui.label(
                                                    RichText::new(summary_str)
                                                        .size(11.0)
                                                        .color(Color32::from_rgb(186, 200, 220)),
                                                );
                                            });
                                        });

                                        let next_w = snap.wave + 1;
                                        let next_hp_mult = wave_hp_multiplier(
                                            next_w,
                                            snap.mode == GameMode::RaceSurvival,
                                        );
                                        let next_armor = wave_armor_bonus(next_w);
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new(format!(
                                                    "Волна #{} (HP x{:.2} • +{} брон.):",
                                                    next_w,
                                                    next_hp_mult,
                                                    next_armor.round() as i32
                                                ))
                                                .size(11.5)
                                                .strong()
                                                .color(if next_w % 10 == 0 {
                                                    NEON_AMBER
                                                } else {
                                                    Color32::from_rgb(226, 232, 240)
                                                }),
                                            );
                                            let preview_kinds = if next_w % 5 == 0 {
                                                vec![UnitKind::Soldier, UnitKind::Tank, UnitKind::Boss]
                                            } else if next_w >= 4 {
                                                vec![UnitKind::Scout, UnitKind::Soldier, UnitKind::Tank]
                                            } else if next_w >= 2 {
                                                vec![UnitKind::Scout, UnitKind::Soldier]
                                            } else {
                                                vec![UnitKind::Scout]
                                            };
                                            for uk in preview_kinds {
                                                ui.add(
                                                    egui::Image::new(self.assets.unit_sprite(snap.theme, uk))
                                                        .fit_to_exact_size(Vec2::splat(20.0)),
                                                );
                                            }
                                        });

                                        if let Some((msg, _)) = &self.toast_msg {
                                            ui.label(
                                                RichText::new(msg)
                                                    .size(11.5)
                                                    .strong()
                                                    .color(Color32::from_rgb(248, 113, 113)),
                                            );
                                        } else {
                                            ui.label(
                                                RichText::new("Перетащите башню [1–4] на карту или кликните по башне для меню улучшений.")
                                                    .size(10.5)
                                                    .color(Color32::from_rgb(148, 163, 184)),
                                            );
                                        }
                                    });
                            }

                            ui.add_space(4.0);
                            // Fixed Commander Abilities Strip [Z] [C] [V]
                            let me_st = &snap.players[local_player.index()];
                            let cur_w = snap.wave.max(1);
                            let ab_w = ((mid_w - 16.0) / 3.0).floor().max(80.0);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 5.0;
                                for ab in AbilityKind::ALL {
                                    let cd = me_st.ability_cd[ab.index()];
                                    let cost = ab.cost(cur_w);
                                    let can_cast = cd <= 0.0 && my_gold >= cost && !is_paused;
                                    let (ab_col, icon) = match ab {
                                        AbilityKind::OrbitalStrike => (NEON_AMBER, "💥"),
                                        AbilityKind::CryoStorm => (NEON_CYAN, "❄"),
                                        AbilityKind::TowerOverdrive => (NEON_MAGENTA, "⚡"),
                                    };
                                    let lbl = if cd > 0.0 {
                                        format!("[{}] {} ({:.0}с)", ab.hotkey(), icon, cd.ceil())
                                    } else {
                                        format!("[{}] {} {} ({})", ab.hotkey(), icon, ab.display_name(), cost)
                                    };
                                    let btn = egui::Button::new(
                                        RichText::new(lbl)
                                            .size(10.5)
                                            .strong()
                                            .color(if can_cast {
                                                Color32::WHITE
                                            } else {
                                                Color32::from_rgb(148, 163, 184)
                                            }),
                                    )
                                    .fill(if can_cast {
                                        Color32::from_rgb(22, 38, 66)
                                    } else {
                                        Color32::from_rgb(18, 22, 32)
                                    })
                                    .stroke(Stroke::new(
                                        1.1_f32,
                                        if can_cast {
                                            ab_col
                                        } else {
                                            Color32::from_rgb(52, 62, 84)
                                        },
                                    ));
                                    if ui
                                        .add_sized(Vec2::new(ab_w, 25.0), btn)
                                        .on_hover_text(format!(
                                            "{} [{}]\nЦена: {} зол. | Перезарядка: {:.0}с\n{}",
                                            ab.display_name(),
                                            ab.hotkey(),
                                            cost,
                                            ab.cooldown(),
                                            ab.short_desc()
                                        ))
                                        .clicked()
                                    {
                                        pending_actions.push(PlayerAction::UseAbility(ab));
                                    }
                                }
                            });

                            ui.add_space(4.0);
                            // Economy & Citadel Shield Row [G] [H]
                            let econ_cost = econ_upgrade_cost(me_st.econ_level);
                            let can_econ = my_gold >= econ_cost && !is_paused;
                            let rep_cost = base_repair_cost(cur_w);
                            let rep_cap = if snap.mode == GameMode::TugOfWar {
                                me_st.max_hp + 150
                            } else {
                                me_st.max_hp + 5
                            };
                            let rep_gain = if snap.mode == GameMode::TugOfWar { 60 } else { 2 };
                            let can_repair = me_st.repair_cd <= 0.0
                                && me_st.hp < rep_cap
                                && my_gold >= rep_cost
                                && !is_paused;
                            let half_w = ((mid_w - 12.0) / 2.0).floor().max(115.0);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 5.0;
                                let g_btn = egui::Button::new(
                                    RichText::new(format!(
                                        "[G] 📈 +5 дох. (ур.{} • {}з.)",
                                        me_st.econ_level, econ_cost
                                    ))
                                    .size(10.5)
                                    .strong()
                                    .color(if can_econ {
                                        Color32::WHITE
                                    } else {
                                        Color32::from_rgb(148, 163, 184)
                                    }),
                                )
                                .fill(if can_econ {
                                    Color32::from_rgb(18, 56, 44)
                                } else {
                                    Color32::from_rgb(18, 22, 32)
                                })
                                .stroke(Stroke::new(
                                    1.0_f32,
                                    if can_econ { NEON_GREEN } else { Color32::from_rgb(52, 62, 84) },
                                ));
                                if ui
                                    .add_sized(Vec2::new(half_w, 23.0), g_btn)
                                    .on_hover_text(format!(
                                        "Инвестиция в экономику [G]\nНавсегда повышает пассивный доход на +5 зол./6с (без отправки врагов).\nТекущий уровень инвестиций: {}",
                                        me_st.econ_level
                                    ))
                                    .clicked()
                                {
                                    pending_actions.push(PlayerAction::UpgradeEconomy);
                                }

                                let rep_lbl = if me_st.repair_cd > 0.0 {
                                    format!("[H] 🛡 КД ({:.0}с)", me_st.repair_cd.ceil())
                                } else if me_st.hp >= rep_cap {
                                    "[H] 🛡 Макс. щит".to_string()
                                } else {
                                    format!("[H] 🛡 +{} HP ({}з.)", rep_gain, rep_cost)
                                };
                                let h_btn = egui::Button::new(
                                    RichText::new(rep_lbl).size(10.5).strong().color(if can_repair {
                                        Color32::WHITE
                                    } else {
                                        Color32::from_rgb(148, 163, 184)
                                    }),
                                )
                                .fill(if can_repair {
                                    Color32::from_rgb(20, 48, 86)
                                } else {
                                    Color32::from_rgb(18, 22, 32)
                                })
                                .stroke(Stroke::new(
                                    1.0_f32,
                                    if can_repair { NEON_BLUE } else { Color32::from_rgb(52, 62, 84) },
                                ));
                                if ui
                                    .add_sized(Vec2::new(half_w, 23.0), h_btn)
                                    .on_hover_text(format!(
                                        "Укрепление и ремонт Цитадели [H]\nВосстанавливает +{} HP (до {} макс. с щитом). Перезарядка 22с.",
                                        rep_gain, rep_cap
                                    ))
                                    .clicked()
                                {
                                    pending_actions.push(PlayerAction::RepairBase);
                                }
                            });
                        },
                    );

                    ui.separator();

                    // ZONE 3: SEND UNITS (5 sleek neon cards on 1 row + target selector)
                    ui.allocate_ui_with_layout(
                        Vec2::new(right_w, 146.0),
                        Layout::top_down(Align::LEFT),
                        |ui| {
                            if snap.mode == GameMode::RaceSurvival {
                                ui.label(
                                    RichText::new("РЕЖИМ ВЫЖИВАНИЯ")
                                        .size(11.5)
                                        .strong()
                                        .color(NEON_CYAN),
                                );
                                ui.add_space(4.0);
                                egui::Frame::none()
                                    .fill(Color32::from_rgba_unmultiplied(13, 20, 38, 240))
                                    .stroke(Stroke::new(
                                        1.2_f32,
                                        Color32::from_rgba_unmultiplied(
                                            NEON_CYAN.r(),
                                            NEON_CYAN.g(),
                                            NEON_CYAN.b(),
                                            135,
                                        ),
                                    ))
                                    .rounding(7.0)
                                    .inner_margin(8.0)
                                    .show(ui, |ui| {
                                        ui.set_min_size(Vec2::new(right_w - 16.0, 86.0));
                                        ui.label(
                                            RichText::new("Обороняйтесь от общих волн! Комбинируйте Замедление + Сплеш, а против Боссов ставьте Снайпера.")
                                                .size(12.0)
                                                .color(Color32::from_rgb(203, 213, 225)),
                                        );
                                    });
                            } else {
                                ui.horizontal(|ui| {
                                    let title = if snap.mode == GameMode::TugOfWar {
                                        "ОТПРАВИТЬ ОТРЯД [Q-F]"
                                    } else {
                                        "ОТПРАВИТЬ ВРАГОВ [Q-F]"
                                    };
                                    ui.label(
                                        RichText::new(title)
                                            .size(11.5)
                                            .strong()
                                            .color(NEON_MAGENTA),
                                    );
                                    if snap.mode == GameMode::TugOfWar {
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            ui.selectable_value(&mut self.selected_lane, 1, "▼ Низ");
                                            ui.selectable_value(&mut self.selected_lane, 0, "▲ Верх");
                                        });
                                    } else if snap.players.len() > 2 {
                                        if let Some(tid) = self.target_opponent {
                                            if let Some(tp) = snap.players.get(tid.index()) {
                                                ui.colored_label(
                                                    NEON_AMBER,
                                                    RichText::new(format!("🎯 {}", tp.name))
                                                        .size(11.0)
                                                        .strong(),
                                                );
                                            }
                                        }
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            for p in snap.players.iter().rev() {
                                                if p.id != local_player && !p.eliminated {
                                                    let is_t = self.target_opponent == Some(p.id);
                                                    let lbl = RichText::new(format!("{}", p.id.0 + 1))
                                                        .size(10.5)
                                                        .strong()
                                                        .color(if is_t {
                                                            NEON_AMBER
                                                        } else {
                                                            p.id.color()
                                                        });
                                                    if ui
                                                        .selectable_label(is_t, lbl)
                                                        .on_hover_text(format!(
                                                            "Выбрать цель: {} (♥{}/{})",
                                                            p.name, p.hp, p.max_hp
                                                        ))
                                                        .clicked()
                                                    {
                                                        self.target_opponent = Some(p.id);
                                                    }
                                                }
                                            }
                                        });
                                    }
                                });
                                ui.add_space(4.0);
                                let card_w = ((right_w - 22.0) / 5.0).floor().max(68.0);
                                let cur_w = snap.wave.max(1);
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 4.0;
                                    for kind in UnitKind::ALL {
                                        let cost = kind.dynamic_send_cost(cur_w);
                                        let inc = kind.dynamic_income_bonus(cur_w);
                                        let can_afford = my_gold >= cost;
                                        let st = kind.base_stats();
                                        let card_resp = egui::Frame::none()
                                            .fill(if can_afford {
                                                Color32::from_rgb(38, 18, 42)
                                            } else {
                                                Color32::from_rgb(20, 18, 28)
                                            })
                                            .stroke(Stroke::new(
                                                if can_afford { 1.4_f32 } else { 1.0_f32 },
                                                if can_afford {
                                                    NEON_MAGENTA
                                                } else {
                                                    Color32::from_rgb(70, 54, 68)
                                                },
                                            ))
                                            .rounding(7.0)
                                            .inner_margin(egui::Margin::symmetric(4.0, 5.0))
                                            .show(ui, |ui| {
                                                ui.set_min_size(Vec2::new(card_w - 10.0, 84.0));
                                                ui.set_max_width(card_w - 10.0);
                                                ui.vertical_centered(|ui| {
                                                    ui.horizontal(|ui| {
                                                        ui.label(
                                                            RichText::new(format!("[{}]", kind.hotkey()))
                                                                .size(10.0)
                                                                .strong()
                                                                .color(NEON_MAGENTA),
                                                        );
                                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                            ui.label(
                                                                RichText::new(format!("+{}", inc))
                                                                    .size(10.0)
                                                                    .strong()
                                                                    .color(NEON_GREEN),
                                                            );
                                                        });
                                                    });
                                                    let tint = if can_afford {
                                                        Color32::WHITE
                                                    } else {
                                                        Color32::from_rgba_unmultiplied(180, 180, 180, 125)
                                                    };
                                                    ui.add(
                                                        egui::Image::new(self.assets.unit_sprite(snap.theme, kind))
                                                            .fit_to_exact_size(Vec2::splat(30.0))
                                                            .tint(tint),
                                                    );
                                                    ui.label(
                                                        RichText::new(snap.theme.unit_name(kind))
                                                            .size(9.5)
                                                            .color(if can_afford {
                                                                Color32::from_rgb(241, 245, 249)
                                                            } else {
                                                                Color32::from_rgb(148, 163, 184)
                                                            }),
                                                    );
                                                    ui.label(
                                                        RichText::new(format!("{} зол.", cost))
                                                            .size(10.5)
                                                            .strong()
                                                            .color(if can_afford {
                                                                pal.gold_color
                                                            } else {
                                                                Color32::from_rgb(248, 113, 113)
                                                            }),
                                                    );
                                                });
                                            })
                                            .response
                                            .interact(egui::Sense::click())
                                            .on_hover_text(format!(
                                                "{}\nЦена: {} | Доход: +{}/6с\nHP: {:.0} | Скорость: {:.1} | Броня: {:.0}",
                                                snap.theme.unit_name(kind),
                                                cost,
                                                inc,
                                                st.max_hp,
                                                st.speed,
                                                st.armor
                                            ));
                                        if card_resp.clicked() {
                                            pending_actions.push(PlayerAction::SendUnit {
                                                kind,
                                                target: self.target_opponent,
                                                lane: self.selected_lane,
                                            });
                                        }
                                    }
                                });
                            }
                        },
                    );
                });

                let bot_frame = ui.clip_rect().shrink2(Vec2::new(3.0, 2.0));
                draw_perimeter_comet(
                    ui.painter(),
                    bot_frame,
                    (t_ui * 0.14 + 0.5) % 1.0,
                    NEON_MAGENTA,
                );
                draw_corner_brackets(ui.painter(), bot_frame, 10.0, NEON_CYAN);
            });

        // CENTER BATTLEFIELD CANVAS
        let pointer_pos = ctx.pointer_latest_pos();
        let active_build = self.dragging_build.or(self.selected_build);
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(pal.bg_outer))
            .show(ctx, |ui| {
                let canvas_rect = ui.max_rect();
                let my_gold = snap.players[local_player.index()].gold;
                let canvas_out = draw_battlefield(
                    ui,
                    &snap,
                    &self.assets,
                    &CanvasInput {
                        local_player,
                        target_opponent: self.target_opponent,
                        active_build: if is_paused { None } else { active_build },
                        selected_tower_id: self.selected_tower_id,
                        local_gold: my_gold,
                        pointer_pos,
                        ui_time: self.ui_time,
                        camera: self.camera,
                        gl_renderer: self.gl_renderer.clone(),
                    },
                );

                if canvas_out.orbit_delta.length_sq() > 0.0 {
                    self.camera
                        .orbit(canvas_out.orbit_delta.x, canvas_out.orbit_delta.y);
                }
                if canvas_out.zoom_delta.abs() > 0.01 {
                    self.camera.zoom(canvas_out.zoom_delta);
                }

                if !is_paused {
                    if let Some(opp_id) = canvas_out.clicked_opponent {
                        self.target_opponent = Some(opp_id);
                    }
                    // Floating icon while dragging over bottom HUD before entering battlefield
                    if let (Some(drag_kind), Some(ppos)) = (self.dragging_build, pointer_pos) {
                        if canvas_out.hovered_world.is_none() {
                            let painter = ctx.layer_painter(egui::LayerId::new(
                                egui::Order::Tooltip,
                                egui::Id::new("drag_ghost"),
                            ));
                            let rect = egui::Rect::from_center_size(ppos, Vec2::splat(46.0));
                            let uv = egui::Rect::from_min_max(
                                egui::Pos2::ZERO,
                                egui::Pos2::new(1.0, 1.0),
                            );
                            painter.image(
                                self.assets.tower_icon(snap.theme, drag_kind).id(),
                                rect,
                                uv,
                                Color32::from_rgba_unmultiplied(255, 255, 255, 210),
                            );
                        }
                    }

                    // Handle Drop from Drag & Drop
                    if let Some(drag_kind) = self.dragging_build {
                        if ctx.input(|i| i.pointer.any_released()) {
                            if let Some((owner, wx, wy)) = canvas_out.hovered_world {
                                if owner == local_player {
                                    pending_actions.push(PlayerAction::BuildTower {
                                        x: wx,
                                        y: wy,
                                        kind: drag_kind,
                                    });
                                    self.selected_tower_id = None;
                                } else {
                                    self.set_toast("Нельзя строить на территории соперника!");
                                }
                            }
                            self.dragging_build = None;
                        }
                    }

                    if canvas_out.right_clicked {
                        self.selected_build = None;
                        self.dragging_build = None;
                        self.selected_tower_id = None;
                    }
                    if let Some(did) = canvas_out.clicked_drop_id {
                        pending_actions.push(PlayerAction::CollectDrop { drop_id: did });
                        self.dragging_build = None;
                    } else if let Some(tid) = canvas_out.clicked_tower_id {
                        self.selected_tower_id = Some(tid);
                    } else if let Some((owner, wx, wy)) = canvas_out.clicked_world {
                        if owner == local_player {
                            if let Some(kind) = self.selected_build {
                                pending_actions.push(PlayerAction::BuildTower {
                                    x: wx,
                                    y: wy,
                                    kind,
                                });
                                self.selected_tower_id = None;
                            } else {
                                self.selected_tower_id = None;
                            }
                        } else {
                            self.set_toast("Строить можно только на своей территории!");
                        }
                    }

                    // Floating Quick-Action Pill right above selected tower (Zero mouse travel!)
                    if snap.winner.is_none() && self.dragging_build.is_none() {
                        if let (Some((t_pos, t_tile)), Some(sel_id)) =
                            (canvas_out.selected_tower_screen, self.selected_tower_id)
                        {
                            if let Some(t) = snap
                                .towers
                                .iter()
                                .find(|t| t.id == sel_id && t.owner == local_player)
                            {
                                let above_y = t_pos.y - t_tile * 0.56 - 34.0;
                                let popup_y = if above_y < canvas_rect.top() + 8.0 {
                                    t_pos.y + t_tile * 0.62 + 8.0
                                } else {
                                    above_y
                                };
                                let popup_x = t_pos
                                    .x
                                    .clamp(canvas_rect.left() + 125.0, canvas_rect.right() - 125.0);
                                egui::Area::new(egui::Id::new("tower_quick_menu"))
                                    .fixed_pos(egui::Pos2::new(popup_x - 115.0, popup_y))
                                    .order(egui::Order::Foreground)
                                    .show(ctx, |ui| {
                                        egui::Frame::none()
                                            .fill(Color32::from_rgba_unmultiplied(10, 16, 32, 238))
                                            .stroke(Stroke::new(
                                                1.3_f32,
                                                pal.tower_colors[t.kind.index()],
                                            ))
                                            .rounding(7.0)
                                            .inner_margin(egui::Margin::symmetric(6.0, 4.0))
                                            .show(ui, |ui| {
                                                ui.horizontal(|ui| {
                                                    ui.spacing_mut().item_spacing.x = 4.0;
                                                    if let Some(up_cost) = t.kind.upgrade_cost(t.level) {
                                                        if ui
                                                            .add_enabled(
                                                                my_gold >= up_cost,
                                                                egui::Button::new(
                                                                    RichText::new(format!(
                                                                        "⬆ Ур.{} ({})",
                                                                        t.level + 1,
                                                                        up_cost
                                                                    ))
                                                                    .size(11.0)
                                                                    .strong(),
                                                                )
                                                                .fill(Color32::from_rgb(20, 108, 62)),
                                                            )
                                                            .on_hover_text("Улучшить башню [U]")
                                                            .clicked()
                                                        {
                                                            pending_actions.push(
                                                                PlayerAction::UpgradeTower {
                                                                    tower_id: t.id,
                                                                },
                                                            );
                                                        }
                                                    } else {
                                                        ui.label(
                                                            RichText::new("★ УР.5")
                                                                .size(11.0)
                                                                .strong()
                                                                .color(pal.gold_color),
                                                        );
                                                    }

                                                    if ui
                                                        .button(RichText::new("🎯 Цель").size(11.0))
                                                        .on_hover_text(format!(
                                                            "Приоритет: {} [T]",
                                                            t.priority.display_name()
                                                        ))
                                                        .clicked()
                                                    {
                                                        pending_actions.push(
                                                            PlayerAction::SetTargeting {
                                                                tower_id: t.id,
                                                                priority: t.priority.next(),
                                                            },
                                                        );
                                                    }

                                                    let refund = (t.invested_gold * 70) / 100;
                                                    if ui
                                                        .add(
                                                            egui::Button::new(
                                                                RichText::new(format!("💰 +{}", refund))
                                                                    .size(11.0),
                                                            )
                                                            .fill(Color32::from_rgb(76, 30, 38)),
                                                        )
                                                        .on_hover_text("Продать башню [X]")
                                                        .clicked()
                                                    {
                                                        pending_actions.push(
                                                            PlayerAction::SellTower {
                                                                tower_id: t.id,
                                                            },
                                                        );
                                                        self.selected_tower_id = None;
                                                    }
                                                });
                                            });
                                    });
                            }
                        }
                    }
                }
            });

        // PAUSE OVERLAY (Works in Solo & LAN!)
        if let Some(paused_name) = &snap.paused_by {
            if snap.winner.is_none() && !self.show_help {
                let screen_rect = ctx.screen_rect();
                ctx.layer_painter(egui::LayerId::new(
                    egui::Order::Middle,
                    egui::Id::new("pause_dim"),
                ))
                .rect_filled(screen_rect, 0.0_f32, Color32::from_rgba_unmultiplied(4, 8, 16, 175));

                let t = self.ui_time;
                egui::Area::new(egui::Id::new("pause_overlay"))
                    .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                    .order(egui::Order::Foreground)
                    .show(ctx, |ui| {
                        neon_card(ui, t, NEON_CYAN, true, 24.0, |ui| {
                            ui.set_min_width(360.0);
                            ui.vertical_centered(|ui| {
                                ui.label(
                                    RichText::new("⏸   ИГРА НА ПАУЗЕ")
                                        .size(26.0)
                                        .strong()
                                        .color(NEON_CYAN),
                                );
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new(format!("Пауза поставлена: {}", paused_name))
                                        .size(13.5)
                                        .color(Color32::from_rgb(148, 163, 184)),
                                );
                                ui.add_space(16.0);

                                if neon_button(
                                    ui,
                                    t,
                                    "▶   ПРОДОЛЖИТЬ БОЙ",
                                    NEON_GREEN,
                                    Vec2::new(320.0, 44.0),
                                    true,
                                )
                                .clicked()
                                {
                                    toggle_pause = true;
                                }
                                ui.add_space(8.0);

                                if neon_button(
                                    ui,
                                    t,
                                    "?   БАШНИ, ЮНИТЫ И КЛАВИШИ",
                                    NEON_CYAN,
                                    Vec2::new(320.0, 44.0),
                                    true,
                                )
                                .clicked()
                                {
                                    self.show_help = true;
                                }
                                ui.add_space(8.0);

                                if is_solo {
                                    if neon_button(
                                        ui,
                                        t,
                                        "↻   НАЧАТЬ ЗАНОВО",
                                        NEON_AMBER,
                                        Vec2::new(320.0, 42.0),
                                        true,
                                    )
                                    .clicked()
                                    {
                                        rematch_solo = true;
                                    }
                                    ui.add_space(8.0);
                                }

                                if neon_button(
                                    ui,
                                    t,
                                    "ВЫЙТИ В ГЛАВНОЕ МЕНЮ",
                                    NEON_MAGENTA,
                                    Vec2::new(320.0, 42.0),
                                    true,
                                )
                                .clicked()
                                {
                                    exit_to_menu = true;
                                }
                            });
                        });
                    });
            }
        }

        // POST-MATCH OVERLAY
        if let Some(winner) = snap.winner {
            let you_won = winner == local_player;
            egui::Window::new("Итоги боя")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.set_min_width(420.0);
                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new(if you_won { "ПОБЕДА!" } else { "ПОРАЖЕНИЕ" })
                                .size(32.0)
                                .strong()
                                .color(if you_won {
                                    Color32::from_rgb(74, 222, 128)
                                } else {
                                    Color32::from_rgb(248, 113, 113)
                                }),
                        );
                        ui.label(
                            RichText::new(format!(
                                "Победитель: {}  |  Длительность: {:.0}с  |  Волна: {}",
                                snap.players[winner.index()].name,
                                snap.elapsed,
                                snap.wave
                            ))
                            .size(14.5),
                        );
                        ui.add_space(12.0);
                    });

                    let mut ranked: Vec<&crate::model::PlayerState> =
                        snap.players.iter().collect();
                    ranked.sort_by(|a, b| {
                        (b.id == winner)
                            .cmp(&(a.id == winner))
                            .then((!b.eliminated).cmp(&!a.eliminated))
                            .then(b.hp.cmp(&a.hp))
                            .then(b.enemies_killed.cmp(&a.enemies_killed))
                            .then(b.total_damage_dealt.cmp(&a.total_damage_dealt))
                    });

                    egui::ScrollArea::vertical()
                        .max_height(260.0)
                        .show(ui, |ui| {
                            egui::Grid::new("stats_grid")
                                .striped(true)
                                .min_col_width(68.0)
                                .show(ui, |ui| {
                                    ui.label(RichText::new("Место / Игрок").strong());
                                    ui.label(RichText::new("Статус").strong());
                                    ui.label(RichText::new("HP").strong());
                                    ui.label(RichText::new("Башни").strong());
                                    ui.label(RichText::new("Отправл.").strong());
                                    ui.label(RichText::new("Убито").strong());
                                    ui.label(RichText::new("Урон").strong());
                                    ui.end_row();

                                    for (place, p) in ranked.iter().enumerate() {
                                        let col = p.id.color();
                                        let name_lbl = if p.id == local_player {
                                            format!("{}. ▶ {} (ВЫ)", place + 1, p.name)
                                        } else {
                                            format!("{}. {}", place + 1, p.name)
                                        };
                                        ui.label(RichText::new(name_lbl).strong().color(col));
                                        ui.label(if p.id == winner {
                                            RichText::new("ПОБЕДА").color(NEON_GREEN).strong()
                                        } else if p.eliminated {
                                            RichText::new("ВЫБЫЛ")
                                                .color(Color32::from_rgb(248, 113, 113))
                                        } else {
                                            RichText::new("ЖИВ")
                                                .color(Color32::from_rgb(203, 213, 225))
                                        });
                                        ui.label(format!("{}", p.hp));
                                        ui.label(format!("{}", p.towers_built));
                                        ui.label(format!("{}", p.units_sent));
                                        ui.label(format!("{}", p.enemies_killed));
                                        ui.label(format!("{}", p.total_damage_dealt));
                                        ui.end_row();
                                    }
                                });
                        });

                    ui.add_space(14.0);
                    ui.horizontal(|ui| {
                        if is_solo {
                            if ui
                                .button(RichText::new("▶ Сыграть ещё раз").strong())
                                .clicked()
                            {
                                rematch_solo = true;
                            }
                        } else if local_player == PlayerId::P1 {
                            if ui
                                .button(RichText::new("▶ Вернуться в лобби (Реванш)").strong())
                                .clicked()
                            {
                                host_to_lobby = true;
                            }
                        } else {
                            ui.label(
                                RichText::new("Ожидаем возврата в лобби от хоста...")
                                    .color(Color32::from_rgb(148, 163, 184)),
                            );
                        }
                        if ui.button("В главное меню").clicked() {
                            exit_to_menu = true;
                        }
                    });
                });
        }

        // Apply deferred actions & UI state transitions
        for act in pending_actions {
            self.dispatch_local_action(act);
        }

        if toggle_pause {
            self.toggle_local_pause();
        }
        if let Some(MatchDriver::Solo { speed, .. }) = &mut self.match_driver {
            if toggle_speed {
                *speed = if *speed < 1.5 {
                    2.0
                } else if *speed < 2.5 {
                    3.0
                } else {
                    1.0
                };
            }
        }

        if rematch_solo {
            self.start_solo_match();
        } else if host_to_lobby {
            self.return_host_match_to_lobby();
        } else if exit_to_menu {
            self.cleanup_network();
            self.screen = AppScreen::MainMenu;
        }
    }

    fn ui_help_modal(&mut self, ctx: &egui::Context) {
        let active_theme = match &self.match_driver {
            Some(MatchDriver::Solo { sim, .. }) | Some(MatchDriver::LanHost { sim, .. }) => {
                sim.config.theme
            }
            Some(MatchDriver::LanGuest { snapshot, .. }) => snapshot.theme,
            None => self.draft_theme,
        };
        let mut open = self.show_help;
        egui::Window::new("Справка: Башни, Юниты и Управление")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_max_width(580.0);
                ui.label(
                    RichText::new(format!("Башни стиля «{}»:", active_theme.display_name()))
                        .strong()
                        .size(14.5)
                        .color(NEON_CYAN),
                );
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    for kind in TowerKind::ALL {
                        egui::Frame::none()
                            .fill(Color32::from_rgb(16, 24, 42))
                            .stroke(Stroke::new(1.0_f32, Color32::from_rgb(56, 189, 248)))
                            .rounding(6.0)
                            .inner_margin(6.0)
                            .show(ui, |ui| {
                                ui.set_min_width(130.0);
                                ui.vertical_centered(|ui| {
                                    ui.add(
                                        egui::Image::new(self.assets.tower_icon(active_theme, kind))
                                            .fit_to_exact_size(Vec2::splat(42.0)),
                                    );
                                    ui.label(
                                        RichText::new(active_theme.tower_name(kind))
                                            .size(11.5)
                                            .strong(),
                                    );
                                    ui.label(
                                        RichText::new(format!(
                                            "{} • {} зол.",
                                            kind.role_tag(),
                                            kind.build_cost()
                                        ))
                                        .size(10.5)
                                        .color(NEON_AMBER),
                                    );
                                });
                            });
                    }
                });
                ui.add_space(8.0);
                ui.label(
                    RichText::new(format!("Юниты стиля «{}»:", active_theme.display_name()))
                        .strong()
                        .size(14.5)
                        .color(NEON_MAGENTA),
                );
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    for kind in UnitKind::ALL {
                        egui::Frame::none()
                            .fill(Color32::from_rgb(28, 18, 36))
                            .stroke(Stroke::new(1.0_f32, Color32::from_rgb(168, 85, 247)))
                            .rounding(6.0)
                            .inner_margin(5.0)
                            .show(ui, |ui| {
                                ui.set_min_width(102.0);
                                ui.vertical_centered(|ui| {
                                    ui.add(
                                        egui::Image::new(self.assets.unit_sprite(active_theme, kind))
                                            .fit_to_exact_size(Vec2::splat(30.0)),
                                    );
                                    ui.label(
                                        RichText::new(active_theme.unit_name(kind))
                                            .size(10.5)
                                            .strong(),
                                    );
                                    ui.label(
                                        RichText::new(format!(
                                            "{} зол. (+{})",
                                            kind.send_cost(),
                                            kind.income_bonus()
                                        ))
                                        .size(10.0)
                                        .color(NEON_GREEN),
                                    );
                                });
                            });
                    }
                });
                ui.add_space(8.0);
                ui.label(RichText::new("Управление, навыки командира и экономика:").strong().size(14.5));
                ui.label("• Перетащите башню на карту (или [1]–[4] + ЛКМ). При строительстве видны запретные зоны у дороги и башен.");
                ui.label("• Кликните по башне для быстрого меню прямо над ней (или [U] улучшить до Ур. 5, [T] цель, [X] продать 70%).");
                ui.label("• Навыки командира: [Z] Орбитальный удар, [C] Крио-импульс (-68% скор.), [V] Форсаж башен (2x скорострельность).");
                ui.label("• [Q] [W] [E] [R] [F] — отправка юнитов  |  [Space] / «⏩ Волна» — досрочный вызов волны (+бонус золота).");
                ui.label("• [P] / [Esc] — Пауза  |  [1x/2x/3x] — ускорение в Соло  |  Каждая новая башня удорожает следующую (+9%).");
                ui.label("• Режим «🎲 Хаос-Рулетка»: случайные дешёвые башни (шанс Ур.2–3), −35% к КД навыков и хаос-события каждой волны.");
                ui.label("• Бонус-сферы (Аирдропы) на поле: кликните по светящемуся ромбу 🎁 для клада золота, +дохода, Форсажа или +1 HP.");
                ui.label("• [G] Прокачка дохода (+5 зол./6с)  |  [H] Ремонт/щит Цитадели (+2 HP)  |  3 маршрута карт на выбор в меню/лобби.");
                ui.label("• 3D-камера арены: зажмите ПКМ или среднюю кнопку для вращения, колесо мыши для приближения, «🎥» для сброса.");
            });
        self.show_help = open;
    }
}

fn configure_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let candidates = [
        "C:\\Windows\\Fonts\\segoeui.ttf",
        "C:\\Windows\\Fonts\\arial.ttf",
        "C:\\Windows\\Fonts\\tahoma.ttf",
    ];
    for path in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert("win_cyrillic".to_owned(), FontData::from_owned(bytes));
            if let Some(fam) = fonts.families.get_mut(&FontFamily::Proportional) {
                fam.insert(0, "win_cyrillic".to_owned());
            }
            if let Some(fam) = fonts.families.get_mut(&FontFamily::Monospace) {
                fam.insert(0, "win_cyrillic".to_owned());
            }
            break;
        }
    }
    ctx.set_fonts(fonts);
}

fn configure_visuals(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.window_rounding = 8.0.into();
    visuals.widgets.inactive.rounding = 5.0.into();
    visuals.widgets.hovered.rounding = 5.0.into();
    visuals.widgets.active.rounding = 5.0.into();
    ctx.set_visuals(visuals);
}

fn draw_player_hud_card(
    ui: &mut egui::Ui,
    p: &crate::model::PlayerState,
    accent: Color32,
    gold_color: Color32,
    is_local: bool,
    is_target: bool,
    ui_time: f32,
) {
    let pulse = 0.65 + 0.35 * (ui_time * 2.6).sin();
    let frame_col = if is_target { NEON_AMBER } else { accent };
    let res = egui::Frame::none()
        .fill(Color32::from_rgba_unmultiplied(13, 20, 38, 240))
        .stroke(Stroke::new(
            if is_local || is_target { 1.8_f32 } else { 1.1_f32 },
            Color32::from_rgba_unmultiplied(
                frame_col.r(),
                frame_col.g(),
                frame_col.b(),
                (140.0 + 75.0 * pulse) as u8,
            ),
        ))
        .rounding(7.0)
        .inner_margin(egui::Margin::symmetric(8.0, 4.0))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    let title = if is_local {
                        format!("▶ {} (ВЫ)", p.name)
                    } else if is_target {
                        format!("🎯 {}", p.name)
                    } else {
                        p.name.clone()
                    };
                    ui.add(
                        egui::Label::new(
                            RichText::new(title)
                                .size(12.0)
                                .strong()
                                .color(frame_col),
                        )
                        .wrap(false),
                    );
                    let frac = (p.hp.max(0) as f32 / p.max_hp.max(1) as f32).clamp(0.0, 1.0);
                    let (bar_rect, _) =
                        ui.allocate_exact_size(Vec2::new(112.0, 14.0), egui::Sense::hover());
                    let painter = ui.painter_at(bar_rect);
                    painter.rect_filled(bar_rect, 3.0, Color32::from_rgb(10, 14, 22));
                    painter.rect_filled(
                        egui::Rect::from_min_size(
                            bar_rect.min + Vec2::splat(1.5),
                            Vec2::new((bar_rect.width() - 3.0) * frac, bar_rect.height() - 3.0),
                        ),
                        2.0,
                        accent,
                    );
                    painter.text(
                        bar_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        format!("♥ {}/{}", p.hp, p.max_hp),
                        egui::FontId::proportional(10.5),
                        Color32::WHITE,
                    );
                });
                ui.add_space(6.0);
                ui.vertical(|ui| {
                    ui.add(
                        egui::Label::new(
                            RichText::new(format!("{} зол.", p.gold))
                                .size(13.0)
                                .strong()
                                .color(gold_color),
                        )
                        .wrap(false),
                    );
                    ui.add(
                        egui::Label::new(
                            RichText::new(format!("+{}/6с", p.income))
                                .size(11.0)
                                .color(NEON_GREEN),
                        )
                        .wrap(false),
                    );
                });
            });
        });
    let r = res.response.rect;
    ui.painter().rect_stroke(
        r.expand(2.0),
        9.0_f32,
        Stroke::new(
            2.2_f32,
            Color32::from_rgba_unmultiplied(
                frame_col.r(),
                frame_col.g(),
                frame_col.b(),
                (28.0 * pulse) as u8,
            ),
        ),
    );
}

fn draw_mini_progress(
    ui: &mut egui::Ui,
    label: String,
    frac: f32,
    fill_col: Color32,
    width: f32,
) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 13.0), egui::Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 3.0, Color32::from_rgb(10, 14, 22));
    p.rect_filled(
        egui::Rect::from_min_size(
            rect.min + Vec2::splat(1.5),
            Vec2::new((rect.width() - 3.0) * frac.clamp(0.0, 1.0), rect.height() - 3.0),
        ),
        2.0,
        Color32::from_rgba_unmultiplied(fill_col.r(), fill_col.g(), fill_col.b(), 190),
    );
    p.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(9.8),
        Color32::WHITE,
    );
}

fn draw_theme_mini_preview(assets: &GameAssets, ui: &mut egui::Ui, theme: VisualTheme) {
    let pal = theme.palette();
    let desired = Vec2::new(ui.available_width().max(180.0), 66.0);
    let (rect, _) = ui.allocate_exact_size(desired, egui::Sense::hover());
    let p = ui.painter_at(rect);

    p.rect_filled(rect, 6.0_f32, pal.tile_even);
    p.circle_filled(
        egui::Pos2::new(rect.left() + rect.width() * 0.25, rect.top() + 18.0),
        22.0,
        Color32::from_rgba_unmultiplied(pal.tile_odd.r(), pal.tile_odd.g(), pal.tile_odd.b(), 140),
    );
    p.circle_filled(
        egui::Pos2::new(rect.right() - rect.width() * 0.24, rect.bottom() - 16.0),
        24.0,
        Color32::from_rgba_unmultiplied(pal.tile_odd.r(), pal.tile_odd.g(), pal.tile_odd.b(), 140),
    );

    let pts = vec![
        egui::Pos2::new(rect.left() + 6.0, rect.center().y),
        egui::Pos2::new(rect.right() - 6.0, rect.center().y),
    ];
    p.add(egui::Shape::line(pts.clone(), Stroke::new(16.0_f32, pal.road_outer)));
    p.add(egui::Shape::line(pts, Stroke::new(10.0_f32, pal.road_inner)));

    let uv = egui::Rect::from_min_max(egui::Pos2::ZERO, egui::Pos2::new(1.0, 1.0));
    let span = rect.width();
    for (idx, kind) in TowerKind::ALL.iter().enumerate() {
        let tx = rect.left() + span * (0.14 + idx as f32 * 0.23);
        let ty = if idx % 2 == 0 {
            rect.top() + 17.0
        } else {
            rect.bottom() - 17.0
        };
        let t_rect = egui::Rect::from_center_size(egui::Pos2::new(tx, ty), Vec2::splat(28.0));
        p.image(assets.tower_icon(theme, *kind).id(), t_rect, uv, Color32::WHITE);
    }

    // Two unit sprites walking along the mini road
    let u1_rect = egui::Rect::from_center_size(
        egui::Pos2::new(rect.left() + span * 0.36, rect.center().y),
        Vec2::splat(16.0),
    );
    let u2_rect = egui::Rect::from_center_size(
        egui::Pos2::new(rect.left() + span * 0.72, rect.center().y),
        Vec2::splat(20.0),
    );
    p.image(assets.unit_sprite(theme, UnitKind::Scout).id(), u1_rect, uv, Color32::WHITE);
    p.image(assets.unit_sprite(theme, UnitKind::Boss).id(), u2_rect, uv, Color32::WHITE);
}
