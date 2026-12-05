use std::collections::HashMap;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use eframe::egui::{
    self, vec2, Align, Align2, Color32, FontData, FontDefinitions, FontFamily, FontId, Key, Layout,
    Pos2, Rect, RichText, Stroke, Vec2,
};

use crate::assets::GameAssets;
use crate::bot::BotController;
use crate::model::{
    base_repair_cost, econ_upgrade_cost, max_tower_level_for_tier, research_cd_mult,
    research_damage_mult, research_node_cost, research_range_mult, research_speed_mult,
    AbilityKind, BotDifficulty, ChaosEvent, GameMode,
    MapLayout, MatchConfig, PlayerAction, PlayerId, SimSnapshot, TowerKind, UnitKind,
    MAX_PLAYERS, MAX_TOWERS_PER_PLAYER, RESEARCH_TREE,
};
use crate::ui_kit::{
    draw_app_backdrop, draw_icon, draw_pill_badge,
    draw_section_title, tactical_button, tactical_card, tactical_progress_bar, UiIcon, ACCENT_BLUE,
    ACCENT_GOLD, ACCENT_GREEN, ACCENT_RED, ACCENT_SLATE, ACCENT_TEAL, BG_INSET, BG_PANEL,
    BORDER_STRONG, BORDER_SUBTLE, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY,
};
use crate::net::{
    default_player_name, detect_local_ip, spawn_lan_scan, ClientNet, ClientNetEvent,
    DiscoveredLobby, DiscoveredLobbyEntry, HostNet, HostNetEvent, LobbyPlayerInfo,
    LobbyStateView, NetPacket, DEFAULT_TCP_PORT,
};
use crate::render::{draw_battlefield, CanvasInput};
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

#[derive(Clone, Copy)]
enum MenuDialog {
    Achievements,
    Statistics,
    Settings,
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
    show_research: bool,
    selected_research_node: Option<u8>,
    menu_dialog: Option<MenuDialog>,
    menu_fullscreen: bool,

    // Setup / Lobby creation drafts
    draft_lobby_name: String,
    draft_mode: GameMode,
    draft_theme: VisualTheme,
    draft_layout: MapLayout,
    draft_difficulty: BotDifficulty,
    draft_starting_gold: i32,
    draft_starting_hp: i32,
    draft_player_count: usize,

    // LAN Browser
    scan_rx: Option<mpsc::Receiver<Vec<DiscoveredLobbyEntry>>>,
    discovered_lobbies: Vec<DiscoveredLobbyEntry>,
    selected_lobby: Option<(String, u16)>,
    manual_ip: String,
    status_msg: Option<(String, bool)>, // (text, is_error)

    // Active Lobby (pre-match)
    host_net: Option<HostNet>,
    host_slot_clients: Vec<Option<u32>>, // parallel to lobby_state.players
    lobby_ping_timer: f32,
    lobby_ping_nonce: u64,
    lobby_ping_pending: HashMap<u32, (u64, Instant)>,
    lobby_ping_ms: HashMap<u32, u32>,
    client_net: Option<ClientNet>,
    local_guest_slot: u8,
    lobby_state: Option<LobbyStateView>,
    chat_input: String,

    // Active Match
    match_driver: Option<MatchDriver>,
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
        Self {
            assets,
            screen: AppScreen::MainMenu,
            player_name: default_name.clone(),
            show_help: false,
            show_research: false,
            selected_research_node: None,
            menu_dialog: None,
            menu_fullscreen: false,
            draft_lobby_name: format!("Арена {}", default_name),
            draft_mode: GameMode::PvpSend,
            draft_theme: VisualTheme::SciFi,
            draft_layout: MapLayout::Snake,
            draft_difficulty: BotDifficulty::Medium,
            draft_starting_gold: 220,
            draft_starting_hp: 20,
            draft_player_count: 2,
            scan_rx: None,
            discovered_lobbies: Vec::new(),
            selected_lobby: None,
            manual_ip: format!("{}:{}", local_ip, DEFAULT_TCP_PORT),
            status_msg: None,
            host_net: None,
            host_slot_clients: Vec::new(),
            lobby_ping_timer: 0.0,
            lobby_ping_nonce: 0,
            lobby_ping_pending: HashMap::new(),
            lobby_ping_ms: HashMap::new(),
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
        self.lobby_ping_pending.clear();
        self.lobby_ping_ms.clear();
        self.lobby_ping_timer = 0.0;
        self.local_guest_slot = 1;
        self.lobby_state = None;
        self.match_driver = None;
        self.target_opponent = None;
        self.show_help = false;
        self.show_research = false;
        self.selected_research_node = None;
    }

    fn start_solo_match(&mut self) {
        self.cleanup_network();
        let p1 = if self.player_name.trim().is_empty() {
            "Игрок 1".to_string()
        } else {
            self.player_name.trim().to_string()
        };
        let min_players = if self.draft_mode == GameMode::RaceSurvival { 1 } else { 2 };
        let count = self.draft_player_count.clamp(min_players, MAX_PLAYERS);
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
            starting_hp: self.draft_starting_hp,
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
        self.show_help = false;
        self.show_research = false;
        self.selected_build = None;
        self.dragging_build = None;
        self.selected_tower_id = None;
        self.target_opponent = (count > 1).then_some(PlayerId(1));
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
        self.show_help = false;
        self.show_research = false;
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
                            self.lobby_ping_pending.remove(&client_id);
                            self.lobby_ping_ms.remove(&client_id);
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
                                    NetPacket::Pong { nonce } => {
                                        if let Some((expected, sent)) = self.lobby_ping_pending.get(&client_id) {
                                            if *expected == nonce {
                                                self.lobby_ping_ms.insert(client_id, sent.elapsed().as_millis().min(u32::MAX as u128) as u32);
                                                self.lobby_ping_pending.remove(&client_id);
                                            }
                                        }
                                    }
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
            self.lobby_ping_timer -= frame_dt;
            if self.lobby_ping_timer <= 0.0 {
                self.lobby_ping_timer = 3.0;
                self.lobby_ping_nonce = self.lobby_ping_nonce.wrapping_add(1);
                for cid in self.host_slot_clients.iter().flatten() {
                    self.lobby_ping_pending.insert(*cid, (self.lobby_ping_nonce, Instant::now()));
                    net.send_to_guest(*cid, NetPacket::Ping { nonce: self.lobby_ping_nonce });
                }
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
                self.match_driver = Some(MatchDriver::LanGuest {
                    net,
                    local_player: local_p,
                    snapshot: snap,
                    lobby,
                });
                self.show_help = false;
                self.show_research = false;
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
            AppScreen::MainMenu => self.ui_main_menu_redesigned(ctx),
            AppScreen::SoloSetup => self.ui_solo_setup(ctx),
            AppScreen::LobbyBrowser => self.ui_lobby_browser(ctx),
            AppScreen::HostLobby => self.ui_host_lobby(ctx),
            AppScreen::GuestLobby => self.ui_guest_lobby(ctx),
            AppScreen::InGame => self.ui_in_game(ctx),
        }

        if self.show_help {
            self.ui_help_modal(ctx);
        }

        if matches!(self.screen, AppScreen::InGame) {
            ctx.request_repaint();
        } else {
            ctx.request_repaint_after(Duration::from_millis(80));
        }
    }
}

impl BastionApp {
    fn ui_main_menu_redesigned(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| {
            let screen = ui.max_rect();
            let size = Vec2::new(1672.0, 941.0);
            let scale = (screen.width() / size.x).min(screen.height() / size.y);
            let canvas = Rect::from_center_size(screen.center(), size * scale);
            let rect = |x: f32, y: f32, w: f32, h: f32| {
                Rect::from_min_size(canvas.min + Vec2::new(x, y) * scale, Vec2::new(w, h) * scale)
            };
            ui.painter().rect_filled(screen, 0.0, Color32::from_rgb(5, 12, 23));
            ui.painter().image(self.assets.menu_reference.id(), canvas, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);

            // The reference is artwork; the profile and currencies in it are fictional.
            let profile = rect(132.0, 22.0, 276.0, 76.0);
            ui.painter().rect_filled(profile, 0.0, Color32::from_rgb(9, 22, 39));
            ui.painter().text(rect(147.0, 25.0, 240.0, 19.0).left_center(), Align2::LEFT_CENTER,
                "ПРОФИЛЬ ИГРОКА", FontId::proportional(13.0 * scale), TEXT_SECONDARY);
            ui.put(rect(146.0, 48.0, 230.0, 31.0), egui::TextEdit::singleline(&mut self.player_name)
                .char_limit(18).font(FontId::proportional(20.0 * scale)));

            let resources = rect(1024.0, 0.0, 447.0, 88.0);
            ui.painter().rect_filled(resources, 0.0, Color32::from_rgb(12, 27, 46));
            ui.painter().text(resources.center(), Align2::CENTER_CENTER, "ЛОКАЛЬНАЯ ИГРА  •  2–10 ИГРОКОВ",
                FontId::proportional(17.0 * scale), Color32::from_rgb(189, 221, 245));
            let version = rect(23.0, 900.0, 90.0, 29.0);
            ui.painter().rect_filled(version, 0.0, Color32::from_rgb(7, 17, 30));
            ui.painter().text(version.left_center(), Align2::LEFT_CENTER, concat!("v", env!("CARGO_PKG_VERSION")),
                FontId::proportional(16.0 * scale), TEXT_SECONDARY);

            let hit = |area: Rect, id: &str| {
                let response = ui.interact(area, ui.make_persistent_id(id), egui::Sense::click());
                if response.hovered() {
                    ui.painter().rect_stroke(area.shrink(3.0 * scale), 4.0, Stroke::new(2.0_f32, Color32::from_white_alpha(140)));
                }
                response
            };
            if hit(rect(40.0, 440.0, 510.0, 90.0), "play_ai").clicked() {
                self.screen = AppScreen::SoloSetup;
            }
            if hit(rect(40.0, 544.0, 500.0, 82.0), "host").clicked() {
                self.start_hosting_lobby();
            }
            if hit(rect(40.0, 638.0, 500.0, 84.0), "find").clicked() {
                self.status_msg = None;
                self.scan_rx = Some(spawn_lan_scan());
                self.screen = AppScreen::LobbyBrowser;
            }
            if hit(rect(1313.0, 650.0, 320.0, 65.0), "help").clicked() {
                self.show_help = true;
            }
            for (x, width, id, dialog) in [
                (28.0, 222.0, "achievements", MenuDialog::Achievements),
                (275.0, 201.0, "statistics", MenuDialog::Statistics),
                (500.0, 198.0, "settings", MenuDialog::Settings),
                (1490.0, 72.0, "settings_top", MenuDialog::Settings),
            ] {
                if hit(rect(x, if id == "settings_top" { 16.0 } else { 819.0 }, width, if id == "settings_top" { 65.0 } else { 63.0 }), id).clicked() {
                    self.menu_dialog = Some(dialog);
                }
            }
            if hit(rect(1582.0, 16.0, 72.0, 65.0), "exit_game").clicked() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            if let Some((msg, is_err)) = &self.status_msg {
                ui.painter().text(rect(45.0, 735.0, 800.0, 32.0).left_center(), Align2::LEFT_CENTER, msg,
                    FontId::proportional(17.0 * scale), if *is_err { ACCENT_RED } else { TEXT_PRIMARY });
            }
        });

        if let Some(dialog) = self.menu_dialog {
            let title = match dialog { MenuDialog::Achievements => "Достижения", MenuDialog::Statistics => "Статистика", MenuDialog::Settings => "Настройки" };
            let mut open = true;
            egui::Window::new(title).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, Vec2::ZERO).open(&mut open).show(ctx, |ui| {
                ui.set_min_width(300.0);
                match dialog {
                    MenuDialog::Achievements => { ui.label("Достижения пока недоступны."); }
                    MenuDialog::Statistics => { ui.label("Общая статистика матчей пока недоступна."); }
                    MenuDialog::Settings => {
                        ui.label("Режим отображения");
                        if ui.checkbox(&mut self.menu_fullscreen, "Полноэкранный режим").changed() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.menu_fullscreen));
                        }
                    }
                }
            });
            if !open { self.menu_dialog = None; }
        }
    }
    fn ui_solo_setup(&mut self, ctx: &egui::Context) {
        use crate::menu_layout::{MenuLayout, CYAN, MUTED, PALE, PANEL};
        egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| {
            let reference = &self.assets.setup_reference;
            let layout = MenuLayout::new(ui, reference);
            if setup_header(&layout, ui, &self.player_name, "Игра против ИИ", &mut self.menu_fullscreen) {
                self.screen = AppScreen::MainMenu;
            }

            layout.fill(ui, [46.0, 158.0, 1574.0, 251.0], PANEL);
            for (index, (mode, name, description, icon)) in [
                (GameMode::PvpSend, "Отправка волн", "Защищайте базу и атакуйте соперников", UiIcon::Crosshair),
                (GameMode::RaceSurvival, "Выживание наперегонки", "Кто дольше продержится?", UiIcon::Shield),
                (GameMode::TugOfWar, "Встречный штурм", "Атакуйте и защищайтесь на двух линиях", UiIcon::Bolt),
                (GameMode::ChaosRandom, "Хаос-рулетка", "Случайные башни и события", UiIcon::Tech),
            ].into_iter().enumerate() {
                let [x, w] = [[61.0, 379.0], [466.0, 358.0], [849.0, 357.0], [1231.0, 375.0]][index];
                let selected = self.draft_mode == mode;
                if layout.card(ui, [x, 167.0, w, 230.0], name, selected).clicked() {
                    self.draft_mode = mode;
                    if mode != GameMode::RaceSurvival {
                        self.draft_player_count = self.draft_player_count.max(2);
                    }
                }
                let source = [[69.0, 176.0, 326.0, 119.0], [474.0, 175.0, 342.0, 122.0],
                    [858.0, 175.0, 339.0, 122.0], [1240.0, 175.0, 357.0, 122.0]][index];
                layout.art(ui, reference, [x + 6.0, 174.0, w - 12.0, 126.0], source);
                draw_icon(ui.painter(), layout.rect([x + 19.0, 312.0, 45.0, 45.0]).center(), 37.0 * layout.scale, icon, CYAN);
                layout.text(ui, [x + 72.0, 308.0, w - 79.0, 36.0], name, 22.0, PALE, false);
                layout.text(ui, [x + 14.0, 352.0, w - 24.0, 28.0], description, 16.0, MUTED, false);
                if selected {
                    layout.fill(ui, [x + w - 43.0, 179.0, 30.0, 28.0], CYAN);
                    draw_icon(ui.painter(), layout.rect([x + w - 43.0, 179.0, 30.0, 28.0]).center(), 21.0 * layout.scale, UiIcon::Check, PANEL);
                }
            }

            layout.fill(ui, [42.0, 480.0, 761.0, 203.0], PANEL);
            for (index, (theme, name, source)) in [
                (VisualTheme::SciFi, "Хай-тек", [58.0, 491.0, 224.0, 124.0]),
                (VisualTheme::Fantasy, "Фэнтези", [316.0, 491.0, 221.0, 124.0]),
                (VisualTheme::Military, "Военная", [570.0, 491.0, 218.0, 124.0]),
            ].into_iter().enumerate() {
                let x = 52.0 + index as f32 * 254.0;
                let selected = self.draft_theme == theme;
                if layout.card(ui, [x, 485.0, 237.0, 191.0], name, selected).clicked() {
                    self.draft_theme = theme;
                }
                layout.art(ui, reference, [x + 5.0, 491.0, 227.0, 128.0], source);
                layout.text(ui, [x + 8.0, 623.0, 221.0, 47.0], name, 23.0, if selected { CYAN } else { PALE }, true);
            }

            layout.fill(ui, [841.0, 480.0, 471.0, 205.0], PANEL);
            draw_route_preview(&layout, ui, [899.0, 487.0, 356.0, 151.0], self.draft_mode, self.draft_theme, self.draft_layout);
            let route = map_name(self.draft_mode, self.draft_layout);
            let route_index = MapLayout::ALL.iter().position(|item| *item == self.draft_layout).unwrap_or(0);
            let variable_route = self.draft_mode != GameMode::TugOfWar;
            let step = layout.step(ui, [846.0, 643.0, 465.0, 35.0], route, variable_route, variable_route);
            self.draft_layout = rotate(&MapLayout::ALL, route_index, step);

            layout.fill(ui, [1353.0, 452.0, 278.0, 234.0], PANEL);
            let min_players = if self.draft_mode == GameMode::RaceSurvival { 1 } else { 2 };
            self.draft_player_count = self.draft_player_count.clamp(min_players, MAX_PLAYERS);
            layout.text(ui, [1365.0, 455.0, 253.0, 30.0], "Количество игроков", 22.0, PALE, false);
            let players = format!("{}   ({}–10)", self.draft_player_count, min_players);
            let step = layout.step(ui, [1365.0, 488.0, 255.0, 38.0], &players, self.draft_player_count > min_players, self.draft_player_count < MAX_PLAYERS);
            self.draft_player_count = self.draft_player_count.saturating_add_signed(step).clamp(min_players, MAX_PLAYERS);
            layout.text(ui, [1365.0, 535.0, 253.0, 30.0], "Сложность ботов", 22.0, PALE, false);
            bot_difficulty(&layout, ui, [1365.0, 568.0, 255.0, 38.0], &mut self.draft_difficulty, self.draft_player_count > 1);
            layout.text(ui, [1365.0, 615.0, 253.0, 30.0], "Стартовое золото", 22.0, PALE, false);
            starting_gold(&layout, ui, [1365.0, 648.0, 255.0, 34.0], &mut self.draft_starting_gold);

            layout.fill(ui, [43.0, 760.0, 607.0, 94.0], PANEL);
            let description = self.draft_mode.short_desc();
            ui.allocate_ui_at_rect(layout.rect([66.0, 766.0, 558.0, 78.0]), |ui| {
                ui.label(RichText::new(description).size(20.0 * layout.scale).color(PALE));
            });
            layout.fill(ui, [702.0, 759.0, 390.0, 93.0], PANEL);
            layout.text(ui, [717.0, 768.0, 215.0, 28.0], "Здоровье базы", 20.0, PALE, false);
            base_hp(&layout, ui, [900.0, 765.0, 177.0, 35.0], self.draft_mode, &mut self.draft_starting_hp);
            layout.text(ui, [717.0, 815.0, 340.0, 28.0], "Лимит — 20 башен на игрока", 18.0, MUTED, false);
            layout.fill(ui, [1133.0, 734.0, 514.0, 120.0], PANEL);
            if layout.button(ui, [1141.0, 744.0, 495.0, 104.0], "Начать бой", Some(UiIcon::Play), true, true).clicked() {
                self.start_solo_match();
            }
        });
    }

    fn ui_lobby_browser(&mut self, ctx: &egui::Context) {
        use crate::menu_layout::{MenuLayout, CYAN, GREEN, MUTED, PALE, PANEL};
        let mut join = None;
        let mut back = false;
        let scanning = self.scan_rx.is_some();
        let connecting = self.client_net.is_some();
        egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| {
            let layout = MenuLayout::new(ui, &self.assets.lan_reference);
            back = setup_header(&layout, ui, &self.player_name, "Поиск игры по локальной сети", &mut self.menu_fullscreen);
            layout.fill(ui, [80.0, 175.0, 296.0, 28.0], PANEL);
            layout.text(ui, [131.0, 175.0, 245.0, 28.0], if scanning { "Поиск доступных лобби…" } else { "Поиск завершён" }, 19.0, MUTED, false);
            layout.radar(ui, [60.0, 225.0, 344.0, 340.0], ctx.input(|input| input.time), scanning, self.discovered_lobbies.len());
            if scanning {
                ctx.request_repaint_after(Duration::from_millis(16));
            }
            layout.fill(ui, [125.0, 570.0, 251.0, 55.0], PANEL);
            layout.text(ui, [128.0, 572.0, 246.0, 25.0], if scanning { "Сканирование сети…" } else { "Локальная сеть" }, 20.0, PALE, false);
            layout.text(ui, [128.0, 600.0, 246.0, 22.0], &format!("Найдено комнат: {}", self.discovered_lobbies.len()), 17.0, MUTED, false);

            layout.fill(ui, [451.0, 203.0, 1177.0, 425.0], PANEL);
            let columns = [
                (470.0, 249.0, "Название лобби"),
                (727.0, 216.0, "Режим"),
                (950.0, 285.0, "Карта"),
                (1242.0, 112.0, "Игроки"),
                (1360.0, 152.0, "Статус"),
                (1517.0, 100.0, "Пинг"),
            ];
            for (x, width, title) in columns {
                layout.text(ui, [x, 207.0, width, 42.0], title, 20.0, PALE, x >= 1242.0);
            }
            let entries = self.discovered_lobbies.as_slice();
            if entries.is_empty() {
                layout.text(ui, [460.0, 368.0, 1151.0, 40.0], if scanning { "Ищем комнаты…" } else { "Комнаты не найдены" }, 27.0, MUTED, true);
                if !scanning {
                    layout.text(ui, [460.0, 414.0, 1151.0, 36.0], "Проверьте подключение к локальной сети или введите IP комнаты.", 19.0, MUTED, true);
                }
            } else {
                ui.allocate_ui_at_rect(layout.rect([456.0, 254.0, 1168.0, 371.0]), |ui| {
                    egui::ScrollArea::vertical().id_source("lan_results").max_height(371.0 * layout.scale).show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 3.0 * layout.scale;
                        for entry in entries {
                            let key = (entry.addr_ip.clone(), entry.info.tcp_port);
                            let selected = self.selected_lobby.as_ref() == Some(&key);
                            let (row, response) = ui.allocate_exact_size(vec2(1156.0, 69.0) * layout.scale, egui::Sense::click());
                            if response.clicked() {
                                self.selected_lobby = Some(key);
                            }
                            ui.painter().rect_filled(row, 4.0, if selected { Color32::from_rgb(13, 61, 93) } else { Color32::from_rgb(10, 33, 54) });
                            ui.painter().rect_stroke(row, 4.0, Stroke::new(layout.scale, if selected || response.hovered() { CYAN } else { BORDER_SUBTLE }));
                            let info = &entry.info;
                            let (status, color) = if info.in_match { ("Идёт игра", ACCENT_GOLD) } else if info.player_count >= info.max_players { ("Заполнена", ACCENT_RED) } else { ("Открыта", GREEN) };
                            let cells = [
                                (info.lobby_name.as_str(), PALE),
                                (mode_name(info.mode), PALE),
                                (map_name(info.mode, info.layout), PALE),
                                ("", PALE), (status, color), ("", PALE),
                            ];
                            for (index, ((x, width, _), (value, color))) in columns.iter().zip(cells).enumerate() {
                                let cell = Rect::from_min_size(Pos2::new(layout.rect([*x, 0.0, 0.0, 0.0]).min.x, row.top()), vec2(*width * layout.scale, row.height()));
                                let painter = ui.painter().with_clip_rect(cell);
                                if index < 3 {
                                    painter.text(cell.left_center(), Align2::LEFT_CENTER, value, FontId::proportional(18.0 * layout.scale), color);
                                } else if index == 3 {
                                    painter.text(cell.center(), Align2::CENTER_CENTER, format!("{} / {}", info.player_count, info.max_players), FontId::proportional(20.0 * layout.scale), color);
                                } else if index == 4 {
                                    painter.text(cell.center(), Align2::CENTER_CENTER, value, FontId::proportional(18.0 * layout.scale), color);
                                } else {
                                    draw_signal(ui, cell, layout.scale, entry.ping_ms);
                                }
                            }
                        }
                    });
                });
            }

            layout.fill(ui, [512.0, 737.0, 525.0, 60.0], PANEL);
            let input = layout.edit(ui, [520.0, 743.0, 412.0, 48.0], &mut self.manual_ip, "192.168.1.10:41235", 100);
            let direct = layout.button(ui, [956.0, 741.0, 74.0, 49.0], "›", None, false, !connecting && !self.manual_ip.trim().is_empty());
            if !connecting && (direct.clicked() || (input.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)))) {
                let address = self.manual_ip.trim();
                if !address.is_empty() {
                    join = Some(if address.starts_with('[') && address.ends_with(']') {
                        format!("{address}:{DEFAULT_TCP_PORT}")
                    } else if address.parse::<std::net::Ipv6Addr>().is_ok() {
                        format!("[{address}]:{DEFAULT_TCP_PORT}")
                    } else if address.contains(':') {
                        address.to_string()
                    } else {
                        format!("{address}:{DEFAULT_TCP_PORT}")
                    });
                }
            }
            if layout.button(ui, [1073.0, 710.0, 225.0, 79.0], "Обновить", Some(UiIcon::Search), false, !scanning && !connecting).clicked() {
                self.scan_rx = Some(spawn_lan_scan());
            }
            let selected = self.selected_lobby.as_ref().and_then(|key| entries.iter().find(|entry| entry.addr_ip == key.0 && entry.info.tcp_port == key.1));
            let open = selected.filter(|entry| !entry.info.in_match && entry.info.player_count < entry.info.max_players);
            if layout.button(ui, [1328.0, 710.0, 292.0, 79.0], "Подключиться", Some(UiIcon::Play), true, open.is_some() && !connecting).clicked() {
                if let Some(entry) = open {
                    join = Some(format!("{}:{}", entry.addr_ip, entry.info.tcp_port));
                }
            }
            if let Some((message, error)) = &self.status_msg {
                layout.fill(ui, [85.0, 871.0, 765.0, 42.0], PANEL);
                layout.text(ui, [94.0, 873.0, 745.0, 38.0], message, 18.0, if *error { ACCENT_RED } else { PALE }, false);
            }
        });
        if back {
            self.cleanup_network();
            self.scan_rx = None;
            self.screen = AppScreen::MainMenu;
        } else if let Some(address) = join {
            self.connect_to_lobby(address);
        }
    }

    fn ui_host_lobby(&mut self, ctx: &egui::Context) {
        use crate::menu_layout::{MenuLayout, GREEN, MUTED, PALE, PANEL};
        let mut launch = false;
        let mut leave = false;
        let mut add_bot = false;
        let mut remove_slot = None;
        let mut changed = false;
        let Some(net) = &self.host_net else { return; };
        let address = format!("{}:{}", net.local_ip, net.tcp_port);
        let Some(lobby) = &mut self.lobby_state else { return; };
        egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| {
            let layout = MenuLayout::new(ui, &self.assets.host_reference);
            let title = format!("Лобби · {}", lobby.lobby_name);
            leave = setup_header(&layout, ui, &self.player_name, &title, &mut self.menu_fullscreen);
            layout.fill(ui, [26.0, 172.0, 929.0, 154.0], PANEL);
            for (x, y, name) in [(39.0, 180.0, "Название комнаты"), (39.0, 230.0, "Режим"), (39.0, 280.0, "Карта"), (519.0, 180.0, "Визуальная тема"), (519.0, 230.0, "Стартовое золото"), (519.0, 280.0, "Здоровье базы")] {
                layout.text(ui, [x, y, 175.0, 38.0], name, 19.0, PALE, false);
            }
            changed |= layout.edit(ui, [217.0, 180.0, 265.0, 38.0], &mut lobby.lobby_name, "Название комнаты", 24).changed();
            let index = GameMode::ALL.iter().position(|value| *value == lobby.mode).unwrap_or(0);
            let step = layout.step(ui, [217.0, 230.0, 265.0, 38.0], mode_name(lobby.mode), true, true);
            lobby.mode = rotate(&GameMode::ALL, index, step);
            changed |= step != 0;
            let index = MapLayout::ALL.iter().position(|value| *value == lobby.layout).unwrap_or(0);
            let variable_map = lobby.mode != GameMode::TugOfWar;
            let step = layout.step(ui, [217.0, 280.0, 265.0, 38.0], map_name(lobby.mode, lobby.layout), variable_map, variable_map);
            lobby.layout = rotate(&MapLayout::ALL, index, step);
            changed |= step != 0;
            let index = VisualTheme::ALL.iter().position(|value| *value == lobby.theme).unwrap_or(0);
            let step = layout.step(ui, [696.0, 180.0, 238.0, 38.0], theme_name(lobby.theme), true, true);
            lobby.theme = rotate(&VisualTheme::ALL, index, step);
            changed |= step != 0;
            changed |= starting_gold(&layout, ui, [696.0, 230.0, 238.0, 38.0], &mut lobby.starting_gold);
            changed |= base_hp(&layout, ui, [696.0, 280.0, 238.0, 38.0], lobby.mode, &mut lobby.starting_hp);

            layout.fill(ui, [76.0, 355.0, 806.0, 36.0], PANEL);
            layout.text(ui, [80.0, 357.0, 790.0, 32.0], &format!("Участники ({} / {})", lobby.players.len(), MAX_PLAYERS), 25.0, PALE, false);
            layout.fill(ui, [28.0, 428.0, 923.0, 235.0], PANEL);
            ui.allocate_ui_at_rect(layout.rect([29.0, 430.0, 918.0, 231.0]), |ui| {
                egui::ScrollArea::vertical().id_source("host_players").max_height(231.0 * layout.scale).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = layout.scale;
                    for (slot, player) in lobby.players.iter().enumerate() {
                        let (row, _) = ui.allocate_exact_size(vec2(902.0, 38.0) * layout.scale, egui::Sense::hover());
                        ui.painter().rect_filled(row, 3.0, if player.is_host { Color32::from_rgb(13, 53, 80) } else { Color32::from_rgb(12, 34, 56) });
                        let local_y = (row.top() - layout.rect([0.0, 0.0, 0.0, 0.0]).top()) / layout.scale;
                        let role = if player.is_bot { UiIcon::Bot } else if player.is_host { UiIcon::Crown } else { UiIcon::Users };
                        draw_icon(ui.painter(), layout.rect([38.0, local_y, 37.0, 38.0]).center(), 23.0 * layout.scale, role, if player.is_host { ACCENT_GOLD } else { PALE });
                        layout.text(ui, [86.0, local_y, 295.0, 38.0], &player.name, 20.0, PALE, false);
                        layout.text(ui, [389.0, local_y, 172.0, 38.0], if player.ready { "✓ Готов" } else { "Не готов" }, 18.0, if player.ready { GREEN } else { MUTED }, false);
                        let team = if lobby.mode == GameMode::TugOfWar { if PlayerId(slot as u8).tug_side() == 0 { "1" } else { "2" } } else { "—" };
                        layout.text(ui, [575.0, local_y, 90.0, 38.0], team, 18.0, PALE, true);
                        let ping = if player.is_host { Some(0) } else {
                            self.host_slot_clients.get(slot).copied().flatten().and_then(|id| self.lobby_ping_ms.get(&id)).copied()
                        };
                        draw_signal(ui, layout.rect([709.0, local_y, 101.0, 38.0]), layout.scale, ping);
                        if slot > 0 && layout.button(ui, [854.0, local_y + 3.0, 73.0, 32.0], "Убрать", None, false, true).clicked() {
                            remove_slot = Some(slot);
                        }
                    }
                });
            });

            layout.fill(ui, [36.0, 671.0, 914.0, 55.0], PANEL);
            if layout.button(ui, [39.0, 672.0, 249.0, 47.0], "Пригласить друзей", Some(UiIcon::Users), false, true).clicked() {
                ui.output_mut(|output| output.copied_text = address.clone());
                self.toast_msg = Some(("Адрес комнаты скопирован".to_string(), 3.0));
            }
            add_bot = layout.button(ui, [315.0, 672.0, 242.0, 47.0], "Добавить бота", Some(UiIcon::Bot), false, lobby.players.len() < MAX_PLAYERS).clicked();
            bot_difficulty(&layout, ui, [600.0, 672.0, 249.0, 47.0], &mut self.draft_difficulty, true);
            layout.fill(ui, [1005.0, 254.0, 636.0, 461.0], PANEL);
            ui.allocate_ui_at_rect(layout.rect([1018.0, 268.0, 605.0, 375.0]), |ui| {
                egui::ScrollArea::vertical().id_source("host_chat").max_height(375.0 * layout.scale).stick_to_bottom(true).show(ui, |ui| {
                    for message in &lobby.chat {
                        ui.label(RichText::new(message).size(20.0 * layout.scale).color(PALE));
                    }
                });
            });
            let response = layout.edit(ui, [1013.0, 662.0, 562.0, 45.0], &mut self.chat_input, "Введите сообщение…", 300);
            if (layout.button(ui, [1586.0, 662.0, 49.0, 45.0], "›", None, false, !self.chat_input.trim().is_empty()).clicked()
                || response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))) && !self.chat_input.trim().is_empty() {
                let name = lobby.players.first().map(|player| player.name.as_str()).unwrap_or("Хост");
                lobby.chat.push(format!("{}: {}", name, self.chat_input.trim()));
                self.chat_input.clear();
                changed = true;
            }
            layout.fill(ui, [35.0, 799.0, 685.0, 105.0], PANEL);
            draw_route_preview(&layout, ui, [39.0, 802.0, 248.0, 94.0], lobby.mode, lobby.theme, lobby.layout);
            layout.text(ui, [311.0, 802.0, 401.0, 27.0], &format!("Режим   {}", mode_name(lobby.mode)), 20.0, PALE, false);
            layout.text(ui, [311.0, 833.0, 401.0, 26.0], &format!("Карта    {}", map_name(lobby.mode, lobby.layout)), 20.0, PALE, false);
            let address_label = self.toast_msg.as_ref().map(|(message, _)| message.as_str()).unwrap_or(&address);
            layout.text(ui, [311.0, 865.0, 401.0, 26.0], address_label, 19.0, MUTED, false);
            layout.fill(ui, [775.0, 768.0, 549.0, 139.0], PANEL);
            launch = layout.button(ui, [783.0, 777.0, 533.0, 117.0], "Запустить матч", Some(UiIcon::Play), true, lobby.players.len() >= 2)
                .on_hover_text(if lobby.players.len() < 2 { "Добавьте бота или дождитесь второго участника" } else if lobby.players.iter().all(|player| player.ready) { "Начать игру" } else { "Некоторые участники ещё не готовы" }).clicked();
            leave |= layout.button(ui, [1364.0, 790.0, 279.0, 89.0], "Покинуть лобби", Some(UiIcon::Exit), false, true).clicked();
        });

        if leave {
            self.cleanup_network();
            self.screen = AppScreen::MainMenu;
            return;
        }
        if add_bot {
            if let Some(lobby) = &mut self.lobby_state {
                if lobby.players.len() < MAX_PLAYERS {
                    let slot = lobby.players.len() as u8;
                    let name = format!("Бот {} ({})", slot + 1, self.draft_difficulty.display_name());
                    lobby.players.push(LobbyPlayerInfo { slot, name: name.clone(), is_host: false, is_bot: true, bot_difficulty: self.draft_difficulty, ready: true });
                    self.host_slot_clients.push(None);
                    lobby.chat.push(format!("+ Добавлен {}", name));
                    changed = true;
                }
            }
        }
        if let Some(slot) = remove_slot {
            if slot >= 1 && slot < self.host_slot_clients.len() {
                if let Some(cid) = self.host_slot_clients.remove(slot) {
                    if let Some(net) = &self.host_net { net.kick_guest(cid, "Вы были исключены хостом".to_string()); }
                    self.lobby_ping_ms.remove(&cid);
                    self.lobby_ping_pending.remove(&cid);
                }
                if let Some(lobby) = &mut self.lobby_state {
                    if slot < lobby.players.len() {
                        let old = lobby.players.remove(slot);
                        lobby.chat.push(format!("- {} удалён из комнаты", old.name));
                    }
                }
                changed = true;
            }
        }
        if changed {
            if let Some(lobby) = &mut self.lobby_state {
                let overflow = lobby.chat.len().saturating_sub(50);
                lobby.chat.drain(..overflow);
            }
            self.sync_host_lobby_to_guests();
        }
        if launch { self.launch_lan_match(); }
    }
    fn ui_guest_lobby(&mut self, ctx: &egui::Context) {
        let mut leave_clicked = false;
        let mut ready_toggle: Option<bool> = None;
        let mut chat_to_send: Option<String> = None;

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
                draw_app_backdrop(ui.painter(), ctx.screen_rect());
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.vertical_centered(|ui| {
                            ui.set_max_width(980.0);
                            tactical_card(ui, ACCENT_BLUE, true, 12.0, |ui| {
                                ui.horizontal(|ui| {
                                    if tactical_button(
                                        ui,
                                        "Выйти",
                                        ACCENT_RED,
                                        Vec2::new(104.0, 34.0),
                                        true,
                                        Some(UiIcon::Exit),
                                        None,
                                    )
                                    .clicked()
                                    {
                                        leave_clicked = true;
                                    }
                                    ui.add_space(12.0);
                                    ui_vector_icon(ui, 22.0, UiIcon::Users, ACCENT_BLUE);
                                    ui.label(
                                        RichText::new(format!("ЛОББИ: {}", lobby.lobby_name))
                                            .size(20.0)
                                            .strong()
                                            .color(TEXT_PRIMARY),
                                    );
                                });
                            });
                            ui.add_space(12.0);

                            self.draft_mode = lobby.mode;
                            self.draft_theme = lobby.theme;
                            self.draft_layout = lobby.layout;
                            self.ui_mode_and_theme_picker(ui, false);

                            ui.add_space(10.0);
                            ui.columns(2, |cols| {
                                tactical_card(&mut cols[0], ACCENT_BLUE, false, 12.0, |ui| {
                                    ui.set_min_height(180.0);
                                    draw_section_title(
                                        ui,
                                        &format!("УЧАСТНИКИ ({}/{})", lobby.players.len(), lobby.max_players),
                                        ACCENT_BLUE,
                                        13.0,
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
                                                ui.horizontal(|ui| {
                                                    ui_vector_icon(
                                                        ui,
                                                        14.0,
                                                        if p.is_bot { UiIcon::Bot } else { UiIcon::Users },
                                                        col,
                                                    );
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
                                                    draw_pill_badge(
                                                        ui,
                                                        if p.ready { "Готов" } else { "Не готов" },
                                                        if p.ready { ACCENT_GREEN } else { ACCENT_GOLD },
                                                        BG_INSET,
                                                        BORDER_SUBTLE,
                                                        10.5,
                                                    );
                                                });
                                            }
                                        });
                                    ui.add_space(4.0);
                                    ui.label(
                                        RichText::new(format!(
                                            "Стартовое золото: {}  •  HP базы: {}",
                                            lobby.starting_gold,
                                            if lobby.mode == GameMode::TugOfWar { lobby.starting_hp * 50 } else { lobby.starting_hp }
                                        ))
                                        .size(12.5)
                                        .color(TEXT_SECONDARY),
                                    );
                                });

                                tactical_card(&mut cols[1], ACCENT_TEAL, false, 12.0, |ui| {
                                    ui.set_min_height(180.0);
                                    draw_section_title(ui, "ЧАТ ЛОББИ", ACCENT_TEAL, 13.0);
                                    ui.separator();
                                    egui::ScrollArea::vertical()
                                        .max_height(110.0)
                                        .stick_to_bottom(true)
                                        .show(ui, |ui| {
                                            for line in &lobby.chat {
                                                ui.label(RichText::new(line).size(12.5).color(TEXT_PRIMARY));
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

                            ui.add_space(14.0);
                            let next_ready = !my_ready;
                            let btn_label = if my_ready {
                                "ВЫ ГОТОВЫ (ОЖИДАНИЕ ХОСТА)"
                            } else {
                                "ПОДТВЕРДИТЬ ГОТОВНОСТЬ"
                            };
                            let btn_col = if my_ready { ACCENT_GREEN } else { ACCENT_BLUE };
                            if tactical_button(
                                ui,
                                btn_label,
                                btn_col,
                                Vec2::new(360.0, 48.0),
                                true,
                                Some(if my_ready { UiIcon::Check } else { UiIcon::Play }),
                                None,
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
        // 1. Режим игры (2x2 карточки с тегами)
        tactical_card(ui, ACCENT_BLUE, false, 12.0, |ui| {
            draw_section_title(ui, "1. РЕЖИМ ИГРЫ (4 ВАРИАНТА)", ACCENT_BLUE, 13.5);
            ui.add_space(8.0);
            for (r_idx, chunk) in GameMode::ALL.chunks(2).enumerate() {
                if r_idx > 0 {
                    ui.add_space(6.0);
                }
                ui.columns(2, |cols| {
                    for (idx, mode) in chunk.iter().enumerate() {
                        let selected = self.draft_mode == *mode;
                        let (accent, tag) = match mode {
                            GameMode::PvpSend => (ACCENT_BLUE, "PvP • Отправка волн"),
                            GameMode::RaceSurvival => (ACCENT_GREEN, "Общие волны"),
                            GameMode::TugOfWar => (ACCENT_GOLD, "Штурм 2 линий"),
                            GameMode::ChaosRandom => (ACCENT_RED, "Случайности • −35% КД"),
                        };
                        let fill = if selected {
                            Color32::from_rgb(42, 54, 74)
                        } else {
                            BG_INSET
                        };
                        let stroke = if selected {
                            Stroke::new(2.0_f32, accent)
                        } else {
                            Stroke::new(1.0_f32, BORDER_SUBTLE)
                        };
                        let resp = egui::Frame::none()
                            .fill(fill)
                            .stroke(stroke)
                            .rounding(7.0)
                            .inner_margin(10.0)
                            .show(&mut cols[idx], |ui| {
                                ui.set_min_height(68.0);
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(mode.display_name().trim_start_matches("🎲 "))
                                            .size(14.0)
                                            .strong()
                                            .color(TEXT_PRIMARY),
                                    );
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        draw_pill_badge(
                                            ui,
                                            tag,
                                            accent,
                                            BG_PANEL,
                                            if selected { accent } else { BORDER_SUBTLE },
                                            10.5,
                                        );
                                    });
                                });
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new(mode.short_desc())
                                        .size(12.0)
                                        .color(TEXT_SECONDARY),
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

        // 2. Визуальный стиль и маршрут карты
        tactical_card(ui, ACCENT_TEAL, false, 12.0, |ui| {
            draw_section_title(ui, "2. КАРТА, СТИЛЬ ОФОРМЛЕНИЯ И МАРШРУТ", ACCENT_TEAL, 13.5);
            ui.add_space(8.0);
            ui.columns(3, |cols| {
                for (idx, theme) in VisualTheme::ALL.iter().enumerate() {
                    let selected = self.draft_theme == *theme;
                    let pal = theme.palette();
                    let stroke = if selected {
                        Stroke::new(2.2_f32, pal.p1_accent)
                    } else {
                        Stroke::new(1.0_f32, BORDER_SUBTLE)
                    };
                    let resp = egui::Frame::none()
                        .fill(pal.board_bg)
                        .stroke(stroke)
                        .rounding(7.0)
                        .inner_margin(10.0)
                        .show(&mut cols[idx], |ui| {
                            ui.set_min_height(142.0);
                            draw_theme_mini_preview(&self.assets, ui, *theme);
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(theme.display_name()).size(14.0).strong().color(TEXT_PRIMARY));
                                if selected {
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        draw_pill_badge(ui, "Выбрано", ACCENT_GREEN, BG_INSET, ACCENT_GREEN, 10.0);
                                    });
                                }
                            });
                            ui.add_space(3.0);
                            ui.label(
                                RichText::new(theme.short_desc())
                                    .size(12.0)
                                    .color(TEXT_SECONDARY),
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
                        .color(TEXT_PRIMARY),
                );
                ui.add_space(6.0);
                for layout in MapLayout::ALL {
                    let selected = self.draft_layout == layout;
                    let fill = if selected {
                        Color32::from_rgb(44, 72, 108)
                    } else {
                        BG_INSET
                    };
                    let stroke = if selected {
                        Stroke::new(1.6_f32, ACCENT_BLUE)
                    } else {
                        Stroke::new(1.0_f32, BORDER_SUBTLE)
                    };
                    let btn = egui::Button::new(
                        RichText::new(layout.display_name())
                            .size(12.5)
                            .strong()
                            .color(if selected { Color32::WHITE } else { TEXT_SECONDARY }),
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
        let me_r_tier = snap.players[local_player.index()].research_tier;
        let is_chaos_mode = snap.mode == GameMode::ChaosRandom;
        let max_allowed_lv = max_tower_level_for_tier(me_r_tier);
        let mut locked_tower_hint: Option<TowerKind> = None;
        let mut locked_upgrade_hint: Option<(u8, u8)> = None;

        if !ctx.wants_keyboard_input() && snap.winner.is_none() {
            ctx.input(|i| {
                if i.key_pressed(Key::P) {
                    toggle_pause = true;
                } else if i.key_pressed(Key::B) {
                    self.show_research = !self.show_research;
                } else if i.key_pressed(Key::Escape) {
                    if self.show_help {
                        self.show_help = false;
                    } else if self.show_research {
                        self.show_research = false;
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
                    let key_map = [
                        (Key::Num1, TowerKind::Rapid),
                        (Key::Num2, TowerKind::Slow),
                        (Key::Num3, TowerKind::Splash),
                        (Key::Num4, TowerKind::Tesla),
                        (Key::Num5, TowerKind::Sniper),
                        (Key::Num6, TowerKind::Venom),
                    ];
                    for (k, kind) in key_map {
                        if i.key_pressed(k) {
                            if !is_chaos_mode && !kind.is_unlocked_at(me_r_tier) {
                                locked_tower_hint = Some(kind);
                            } else {
                                self.selected_build = if self.selected_build == Some(kind) {
                                    None
                                } else {
                                    Some(kind)
                                };
                            }
                        }
                    }
                    if i.key_pressed(Key::Tab) && snap.mode == GameMode::TugOfWar {
                        self.selected_lane = 1 - self.selected_lane;
                    }
                }
            });
        }

        let mut pending_actions: Vec<PlayerAction> = Vec::new();
        if !ctx.wants_keyboard_input() && snap.winner.is_none() && !is_paused {
            ctx.input(|i| {
                if snap.mode != GameMode::RaceSurvival {
                    let unit_keys = [
                        (Key::Q, UnitKind::Scout),
                        (Key::W, UnitKind::Soldier),
                        (Key::E, UnitKind::Swarm),
                        (Key::R, UnitKind::Runner),
                        (Key::A, UnitKind::Tank),
                        (Key::S, UnitKind::Healer),
                        (Key::D, UnitKind::Specter),
                        (Key::F, UnitKind::Boss),
                    ];
                    for (k, kind) in unit_keys {
                        if i.key_pressed(k) {
                            pending_actions.push(PlayerAction::SendUnit {
                                kind,
                                target: self.target_opponent,
                                lane: self.selected_lane,
                            });
                            break;
                        }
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
                        if let Some(t) = snap.towers.iter().find(|t| t.id == tid) {
                            if t.kind.upgrade_cost(t.level).is_some() && t.level >= max_allowed_lv {
                                locked_upgrade_hint = Some((t.level + 1, me_r_tier));
                            } else {
                                pending_actions.push(PlayerAction::UpgradeTower { tower_id: tid });
                            }
                        }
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
        if let Some(lk) = locked_tower_hint {
            self.show_research = true;
            self.set_toast(format!(
                "Откройте «{}» в Древе исследований [B] (Тир {})!",
                snap.theme.tower_name(lk),
                lk.required_research_tier()
            ));
        } else if let Some((next_lv, cur_t)) = locked_upgrade_hint {
            self.show_research = true;
            self.set_toast(format!(
                "Для улучшения до Ур.{} изучите следующий Тир в Древе [B] (сейчас Тир {}/6)!",
                next_lv, cur_t
            ));
        }

        let pal = snap.theme.palette();
        let mut exit_to_menu = false;
        let mut rematch_solo = false;
        let mut host_to_lobby = false;
        let mut toggle_speed = false;
        let me = &snap.players[local_player.index()];
        let wave = snap.wave.max(1);
        let can_act = !is_paused && snap.winner.is_none() && !me.eliminated;
        let hud_height = ctx.screen_rect().width() / 1672.0;
        use crate::menu_layout::{MenuLayout, CYAN, GREEN, MUTED, PALE};

        egui::TopBottomPanel::top("hud_top")
            .exact_height(90.0 * hud_height)
            .frame(egui::Frame::none().fill(Color32::from_rgb(10, 19, 32)))
            .show(ctx, |ui| {
                let hud = MenuLayout::strip(ui);
                hud.panel(ui, [12.0, 7.0, 350.0, 76.0], CYAN);
                hud.art(ui, &self.assets.menu_reference, [22.0, 12.0, 65.0, 65.0], [27.0, 16.0, 89.0, 84.0]);
                hud.text(ui, [98.0, 13.0, 255.0, 27.0], &me.name, 23.0, PALE, false);
                hud.text(ui, [98.0, 40.0, 255.0, 23.0], &format!("Здоровье базы   {} / {}", me.hp.max(0), me.max_hp), 18.0, MUTED, false);
                let health = (me.hp as f32 / me.max_hp.max(1) as f32).clamp(0.0, 1.0);
                hud.fill(ui, [100.0, 69.0, 229.0, 7.0], Color32::from_rgb(20, 51, 61));
                hud.fill(ui, [100.0, 69.0, 229.0 * health, 7.0], GREEN);

                hud.panel(ui, [374.0, 7.0, 245.0, 76.0], BORDER_STRONG);
                draw_icon(ui.painter(), hud.rect([389.0, 21.0, 45.0, 45.0]).center(), 38.0 * hud.scale, UiIcon::Coin, pal.gold_color);
                hud.text(ui, [449.0, 12.0, 155.0, 42.0], &format_gold(me.gold), 34.0, pal.gold_color, false);
                hud.text(ui, [449.0, 53.0, 155.0, 23.0], "Золото", 18.0, MUTED, false);

                hud.panel(ui, [631.0, 7.0, 354.0, 76.0], CYAN);
                hud.text(ui, [641.0, 11.0, 334.0, 32.0], &format!("Волна {}", snap.wave), 28.0, PALE, true);
                let seconds = snap.wave_timer.max(0.0).ceil() as u32;
                hud.text(ui, [641.0, 45.0, 334.0, 35.0], &format!("{:02}:{:02}", seconds / 60, seconds % 60), 28.0, CYAN, true);
                if (is_solo || snap.mode == GameMode::RaceSurvival) && hud.button(ui, [924.0, 46.0, 49.0, 30.0], "»", None, false, can_act)
                    .on_hover_text("Следующая волна [Пробел]").clicked()
                {
                    pending_actions.push(PlayerAction::CallNextWave);
                }

                hud.panel(ui, [997.0, 7.0, 216.0, 76.0], BORDER_STRONG);
                hud.text(ui, [1013.0, 12.0, 185.0, 37.0], &format!("+{} / 6 с", me.income), 27.0, ACCENT_GOLD, false);
                hud.text(ui, [1013.0, 51.0, 185.0, 24.0], &format!("Доход через {} с", snap.income_timer.max(0.0).ceil() as u32), 17.0, MUTED, false);
                if snap.chaos_event != ChaosEvent::None {
                    hud.text(ui, [1223.0, 13.0, 154.0, 35.0], snap.chaos_event.display_name(), 16.0, ACCENT_GOLD, true);
                }
                if is_solo && hud.button(ui, [1291.0, 42.0, 82.0, 36.0], &format!("{solo_speed:.0}×"), None, false, true)
                    .on_hover_text("Скорость игры").clicked()
                {
                    toggle_speed = true;
                }
                if hud.button(ui, [1385.0, 16.0, 78.0, 59.0], "?", None, false, true).on_hover_text("Справка").clicked() {
                    self.show_help = !self.show_help;
                }
                if hud.button(ui, [1474.0, 16.0, 78.0, 59.0], if is_paused { "▶" } else { "Ⅱ" }, None, false, true)
                    .on_hover_text("Пауза / продолжить [P]").clicked()
                {
                    toggle_pause = true;
                }
                if hud.button(ui, [1563.0, 16.0, 97.0, 59.0], "Выход", None, false, true).clicked() {
                    exit_to_menu = true;
                }
            });

        egui::TopBottomPanel::bottom("hud_bottom")
            .exact_height(176.0 * hud_height)
            .frame(egui::Frame::none().fill(Color32::from_rgb(10, 19, 32)))
            .show(ctx, |ui| {
                let hud = MenuLayout::strip(ui);
                let owned = snap.towers.iter().filter(|tower| tower.owner == local_player).count();
                hud.panel(ui, [10.0, 6.0, 386.0, 162.0], BORDER_STRONG);
                hud.text(ui, [22.0, 13.0, 154.0, 32.0], &format!("{owned} / {MAX_TOWERS_PER_PLAYER}"), 29.0, PALE, true);
                hud.text(ui, [22.0, 46.0, 154.0, 21.0], "Башен", 19.0, MUTED, true);
                if hud.button(ui, [178.0, 15.0, 202.0, 53.0], "Дерево [B]", Some(UiIcon::Tech), false, true)
                    .on_hover_text(format!("Дерево технологий · уровень {me_r_tier}/6")).clicked()
                {
                    self.show_research = !self.show_research;
                }
                hud.text(ui, [30.0, 72.0, 345.0, 24.0], "Способности командира", 19.0, ACCENT_GOLD, false);
                for (index, ability) in AbilityKind::ALL.into_iter().enumerate() {
                    let (label, icon) = match ability {
                        AbilityKind::OrbitalStrike => ("Удар", UiIcon::Crosshair),
                        AbilityKind::CryoStorm => ("Крио", UiIcon::Frost),
                        AbilityKind::TowerOverdrive => ("Форсаж", UiIcon::Bolt),
                    };
                    let cost = ability.cost(wave);
                    let cooldown = me.ability_cd[ability.index()];
                    let title = if cooldown > 0.0 { format!("{label} {:.0}с", cooldown.ceil()) } else { label.to_string() };
                    let enabled = can_act && me.gold >= cost && cooldown <= 0.0;
                    if hud.button(ui, [23.0 + index as f32 * 122.0, 99.0, 113.0, 29.0], &title, Some(icon), false, enabled)
                        .on_hover_text(format!("{} [{}] · {} зол.\n{}", ability.display_name(), ability.hotkey(), cost, ability.short_desc())).clicked()
                    {
                        pending_actions.push(PlayerAction::UseAbility(ability));
                    }
                }
                let invest = econ_upgrade_cost(me.econ_level);
                if hud.button(ui, [23.0, 133.0, 177.0, 28.0], &format!("Доход · {invest}"), None, false, can_act && me.gold >= invest)
                    .on_hover_text("Инвестиция в доход [G]").clicked()
                {
                    pending_actions.push(PlayerAction::UpgradeEconomy);
                }
                let repair = base_repair_cost(wave);
                let hp_cap = me.max_hp + if snap.mode == GameMode::TugOfWar { 150 } else { 5 };
                if hud.button(ui, [210.0, 133.0, 170.0, 28.0], &format!("Ремонт · {repair}"), None, false,
                    can_act && me.gold >= repair && me.repair_cd <= 0.0 && me.hp < hp_cap)
                    .on_hover_text("Ремонт и укрепление базы [H]").clicked()
                {
                    pending_actions.push(PlayerAction::RepairBase);
                }

                for (index, kind) in TowerKind::ALL.into_iter().enumerate() {
                    let x = 411.0 + index as f32 * 113.0;
                    let unlocked = is_chaos_mode || kind.is_unlocked_at(me_r_tier);
                    let selected = self.selected_build == Some(kind) || self.dragging_build == Some(kind);
                    let name = if is_chaos_mode { "Случайная башня" } else { snap.theme.tower_name(kind) };
                    let cost = if is_chaos_mode { TowerKind::chaos_roll_cost(owned, wave) } else { kind.dynamic_build_cost(owned, wave) };
                    let card = [x, 12.0, 106.0, 151.0];
                    hud.panel(ui, card, if selected { CYAN } else { BORDER_STRONG });
                    let response = ui.interact(hud.rect(card), ui.make_persistent_id(("build", kind)), egui::Sense::click_and_drag());
                    let tint = if unlocked { Color32::WHITE } else { Color32::from_gray(125) };
                    hud.sprite(ui, self.assets.tower_icon(snap.theme, kind), [x + 12.0, 22.0, 82.0, 73.0], tint);
                    hud.text(ui, [x + 9.0, 17.0, 22.0, 19.0], kind.hotkey(), 16.0, MUTED, true);
                    ui.allocate_ui_at_rect(hud.rect([x + 3.0, 95.0, 100.0, 34.0]), |ui| {
                        ui.vertical_centered(|ui| {
                            ui.label(RichText::new(name).size(15.0 * hud.scale).color(PALE));
                        });
                    });
                    hud.text(ui, [x + 4.0, 132.0, 98.0, 25.0], &cost.to_string(), 23.0, if unlocked && owned < MAX_TOWERS_PER_PLAYER && me.gold >= cost { ACCENT_GOLD } else { MUTED }, true);
                    let state = if !unlocked { format!("Требуется уровень исследований {}", kind.required_research_tier()) } else if owned >= MAX_TOWERS_PER_PLAYER { "Достигнут лимит башен".to_string() } else { "Выберите карту или перетащите башню".to_string() };
                    let response = response.on_hover_text(format!("{name} [{}] · {cost} зол.\n{state}", kind.hotkey()));
                    if response.clicked() && can_act && !unlocked {
                        self.show_research = true;
                    } else if can_act && unlocked && owned < MAX_TOWERS_PER_PLAYER {
                        if response.drag_started() {
                            self.selected_build = None;
                            self.dragging_build = Some(kind);
                            self.selected_tower_id = None;
                        } else if response.clicked() {
                            self.selected_build = (!selected).then_some(kind);
                            self.selected_tower_id = None;
                        }
                    }
                }

                hud.panel(ui, [1093.0, 6.0, 569.0, 162.0], BORDER_STRONG);
                let sending = snap.mode != GameMode::RaceSurvival;
                let target = self.target_opponent.and_then(|id| snap.players.get(id.index())).filter(|player| !player.eliminated);
                let label = if snap.mode == GameMode::TugOfWar {
                    let lane = if self.selected_lane == 0 { "Верхняя" } else { "Нижняя" };
                    format!("Отправка врагов · {lane} линия [Tab]")
                } else if let Some(target) = target.filter(|_| sending) {
                    format!("Отправка врагов · {}", target.name)
                } else {
                    "Отправка врагов".to_string()
                };
                hud.text(ui, [1107.0, 13.0, 420.0, 30.0], &label, 22.0, PALE, false);
                if snap.mode == GameMode::TugOfWar && hud.button(ui, [1545.0, 15.0, 105.0, 26.0], "Линия", None, false, can_act).clicked() {
                    self.selected_lane = 1 - self.selected_lane;
                }
                for (index, kind) in UnitKind::ALL.into_iter().enumerate() {
                    let x = 1104.0 + index as f32 * 68.8;
                    let cost = kind.dynamic_send_cost(wave);
                    let enabled = sending && can_act && me.gold >= cost && (target.is_some() || snap.mode == GameMode::TugOfWar);
                    let card = [x, 49.0, 64.0, 108.0];
                    let response = ui.interact(hud.rect(card), ui.make_persistent_id(("send", kind)),
                        if enabled { egui::Sense::click() } else { egui::Sense::hover() });
                    hud.panel(ui, card, if response.hovered() && enabled { CYAN } else { BORDER_STRONG });
                    hud.text(ui, [x + 3.0, 52.0, 58.0, 19.0], kind.hotkey(), 16.0, MUTED, true);
                    hud.sprite(ui, self.assets.unit_sprite(snap.theme, kind), [x + 5.0, 73.0, 54.0, 49.0],
                        if enabled { Color32::WHITE } else { Color32::from_gray(130) });
                    hud.text(ui, [x + 3.0, 127.0, 58.0, 25.0], &cost.to_string(), 21.0, if enabled { ACCENT_GOLD } else { MUTED }, true);
                    let tooltip = if sending {
                        format!("{} [{}] · {} зол.\nДоход +{}/6 с", snap.theme.unit_name(kind), kind.hotkey(), cost, kind.income_bonus())
                    } else {
                        "В выживании действуют общие волны".to_string()
                    };
                    if response.on_hover_text(tooltip).clicked() {
                        pending_actions.push(PlayerAction::SendUnit { kind, target: self.target_opponent, lane: self.selected_lane });
                    }
                }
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
                    },
                );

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
                                            .fill(Color32::from_rgba_unmultiplied(32, 39, 50, 244))
                                            .stroke(Stroke::new(
                                                1.2_f32,
                                                Color32::from_rgb(84, 98, 120),
                                            ))
                                            .rounding(6.0)
                                            .inner_margin(egui::Margin::symmetric(6.0, 4.0))
                                            .show(ui, |ui| {
                                                ui.horizontal(|ui| {
                                                    ui.spacing_mut().item_spacing.x = 4.0;
                                                    if let Some(up_cost) = t.kind.upgrade_cost(t.level) {
                                                        if t.level >= max_allowed_lv {
                                                            let req_t = match t.level + 1 {
                                                                2 => 1,
                                                                3 => 3,
                                                                4 => 4,
                                                                _ => 5,
                                                            };
                                                            if tactical_button(
                                                                ui,
                                                                &format!("Тир {}", req_t),
                                                                ACCENT_GOLD,
                                                                Vec2::new(82.0, 24.0),
                                                                true,
                                                                Some(UiIcon::Lock),
                                                                None,
                                                            )
                                                            .on_hover_text(format!(
                                                                "Откройте Тир {} в Древе исследований [B]",
                                                                req_t
                                                            ))
                                                            .clicked()
                                                            {
                                                                self.show_research = true;
                                                            }
                                                        } else if tactical_button(
                                                            ui,
                                                            &format!("Ур.{} ({})", t.level + 1, up_cost),
                                                            ACCENT_GREEN,
                                                            Vec2::new(98.0, 24.0),
                                                            my_gold >= up_cost,
                                                            Some(UiIcon::ArrowUp),
                                                            None,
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
                                                        draw_pill_badge(
                                                            ui,
                                                            "УР. 5",
                                                            ACCENT_GOLD,
                                                            BG_INSET,
                                                            ACCENT_GOLD,
                                                            10.5,
                                                        );
                                                    }

                                                    if tactical_button(
                                                        ui,
                                                        "Цель",
                                                        ACCENT_BLUE,
                                                        Vec2::new(58.0, 24.0),
                                                        true,
                                                        Some(UiIcon::Crosshair),
                                                        None,
                                                    )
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
                                                    if tactical_button(
                                                        ui,
                                                        &format!("+{}", refund),
                                                        ACCENT_RED,
                                                        Vec2::new(64.0, 24.0),
                                                        true,
                                                        Some(UiIcon::Coin),
                                                        None,
                                                    )
                                                    .on_hover_text("Продать башню (возврат 70%) [X]")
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
            if snap.winner.is_none() && !self.show_help && !self.show_research {
                let screen_rect = ctx.screen_rect();
                ctx.layer_painter(egui::LayerId::new(
                    egui::Order::Middle,
                    egui::Id::new("pause_dim"),
                ))
                .rect_filled(screen_rect, 0.0_f32, Color32::from_rgba_unmultiplied(12, 16, 22, 175));

                egui::Area::new(egui::Id::new("pause_overlay"))
                    .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                    .order(egui::Order::Foreground)
                    .show(ctx, |ui| {
                        tactical_card(ui, ACCENT_BLUE, true, 24.0, |ui| {
                            ui.set_min_width(360.0);
                            ui.vertical_centered(|ui| {
                                ui.horizontal(|ui| {
                                    ui_vector_icon(ui, 24.0, UiIcon::Pause, ACCENT_BLUE);
                                    ui.label(
                                        RichText::new("ИГРА НА ПАУЗЕ")
                                            .size(23.0)
                                            .strong()
                                            .color(TEXT_PRIMARY),
                                    );
                                });
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new(format!("Пауза поставлена: {}", paused_name))
                                        .size(13.0)
                                        .color(TEXT_SECONDARY),
                                );
                                ui.add_space(16.0);

                                if tactical_button(
                                    ui,
                                    "ПРОДОЛЖИТЬ БОЙ",
                                    ACCENT_GREEN,
                                    Vec2::new(320.0, 44.0),
                                    true,
                                    Some(UiIcon::Play),
                                    Some("P"),
                                )
                                .clicked()
                                {
                                    toggle_pause = true;
                                }
                                ui.add_space(8.0);

                                if tactical_button(
                                    ui,
                                    "ДРЕВО ИССЛЕДОВАНИЙ",
                                    ACCENT_TEAL,
                                    Vec2::new(320.0, 40.0),
                                    true,
                                    Some(UiIcon::Tech),
                                    Some("B"),
                                )
                                .clicked()
                                {
                                    self.show_research = true;
                                }
                                ui.add_space(8.0);

                                if tactical_button(
                                    ui,
                                    "БАШНИ, ЮНИТЫ И КЛАВИШИ",
                                    ACCENT_BLUE,
                                    Vec2::new(320.0, 40.0),
                                    true,
                                    Some(UiIcon::Help),
                                    None,
                                )
                                .clicked()
                                {
                                    self.show_help = true;
                                }
                                ui.add_space(8.0);

                                if is_solo {
                                    if tactical_button(
                                        ui,
                                        "НАЧАТЬ БОЙ ЗАНОВО",
                                        ACCENT_GOLD,
                                        Vec2::new(320.0, 40.0),
                                        true,
                                        Some(UiIcon::FastForward),
                                        None,
                                    )
                                    .clicked()
                                    {
                                        rematch_solo = true;
                                    }
                                    ui.add_space(8.0);
                                }

                                if tactical_button(
                                    ui,
                                    "ВЫЙТИ В ГЛАВНОЕ МЕНЮ",
                                    ACCENT_RED,
                                    Vec2::new(320.0, 40.0),
                                    true,
                                    Some(UiIcon::Exit),
                                    None,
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
            let solo_defeat = snap.players.len() == 1 && snap.players[0].eliminated;
            let you_won = winner == local_player && !solo_defeat;
            egui::Window::new("Итоги боя")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.set_min_width(470.0);
                    ui.vertical_centered(|ui| {
                        ui.horizontal(|ui| {
                            ui_vector_icon(
                                ui,
                                28.0,
                                if you_won { UiIcon::Crown } else { UiIcon::Shield },
                                if you_won { ACCENT_GOLD } else { ACCENT_RED },
                            );
                            ui.label(
                                RichText::new(if you_won { "ПОБЕДА!" } else { "ПОРАЖЕНИЕ" })
                                    .size(30.0)
                                    .strong()
                                    .color(if you_won { ACCENT_GREEN } else { ACCENT_RED }),
                            );
                        });
                        ui.label(
                            RichText::new(format!(
                                "{}  •  Время: {:.0}с  •  Волна: {}",
                                if solo_defeat { "Оборона завершена".to_string() } else { format!("Победитель: {}", snap.players[winner.index()].name) },
                                snap.elapsed,
                                snap.wave
                            ))
                            .size(14.0)
                            .color(TEXT_SECONDARY),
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
                                    ui.label(RichText::new("Игрок").strong());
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
                                            format!("{}. {} (ВЫ)", place + 1, p.name)
                                        } else {
                                            format!("{}. {}", place + 1, p.name)
                                        };
                                        ui.label(RichText::new(name_lbl).strong().color(col));
                                        ui.label(if p.id == winner && !solo_defeat {
                                            RichText::new("ПОБЕДА").color(ACCENT_GREEN).strong()
                                        } else if p.eliminated {
                                            RichText::new("ВЫБЫЛ").color(ACCENT_RED)
                                        } else {
                                            RichText::new("ЖИВ").color(TEXT_PRIMARY)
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
                            if tactical_button(
                                ui,
                                "Сыграть ещё раз",
                                ACCENT_GREEN,
                                Vec2::new(190.0, 38.0),
                                true,
                                Some(UiIcon::Play),
                                None,
                            )
                            .clicked()
                            {
                                rematch_solo = true;
                            }
                        } else if local_player == PlayerId::P1 {
                            if tactical_button(
                                ui,
                                "В лобби (Реванш)",
                                ACCENT_GREEN,
                                Vec2::new(210.0, 38.0),
                                true,
                                Some(UiIcon::Play),
                                None,
                            )
                            .clicked()
                            {
                                host_to_lobby = true;
                            }
                        } else {
                            ui.label(
                                RichText::new("Ожидаем возврата в лобби от хоста...")
                                    .color(TEXT_SECONDARY),
                            );
                        }
                        if tactical_button(
                            ui,
                            "В главное меню",
                            ACCENT_SLATE,
                            Vec2::new(165.0, 38.0),
                            true,
                            Some(UiIcon::Exit),
                            None,
                        )
                        .clicked()
                        {
                            exit_to_menu = true;
                        }
                    });
                });
        }

        if self.show_research && snap.winner.is_none() {
            self.ui_research_modal(ctx, &snap, local_player, &pal, is_paused, &mut pending_actions);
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

    fn ui_research_modal(
        &mut self,
        ctx: &egui::Context,
        snap: &SimSnapshot,
        local_player: PlayerId,
        pal: &crate::theme::ThemePalette,
        is_paused: bool,
        pending_actions: &mut Vec<PlayerAction>,
    ) {
        let me = &snap.players[local_player.index()];
        let tier = me.research_tier;
        let max_lv = max_tower_level_for_tier(tier);
        let dmg_pct = ((research_damage_mult(tier) - 1.0) * 100.0).round() as i32;
        let spd_pct = ((research_speed_mult(tier) - 1.0) * 100.0).round() as i32;
        let rng_pct = ((research_range_mult(tier) - 1.0) * 100.0).round() as i32;
        let cd_pct = ((1.0 - research_cd_mult(tier, snap.mode)) * 100.0).round() as i32;

        let mut open = self.show_research;
        let mut close_clicked = false;
        let t_ui = self.ui_time;
        let next_avail_tier = (tier + 1).min(6);
        let inspect_tier = self
            .selected_research_node
            .filter(|&v| (1..=6).contains(&v))
            .unwrap_or(next_avail_tier);

        egui::Window::new("Древо исследований [B]")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .fixed_size(Vec2::new(832.0, 540.0))
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                // Верхняя сводка прогресса, лимита башен и суммарных бонусов
                egui::Frame::none()
                    .fill(BG_INSET)
                    .stroke(Stroke::new(1.0_f32, BORDER_STRONG))
                    .rounding(7.0)
                    .inner_margin(egui::Margin::symmetric(12.0, 8.0))
                    .show(ui, |ui| {
                        ui.set_min_width(780.0);
                        ui.horizontal(|ui| {
                            ui_vector_icon(ui, 20.0, UiIcon::Tech, ACCENT_BLUE);
                            ui.label(
                                RichText::new(format!("Тир {}/6", tier))
                                    .size(14.0)
                                    .strong()
                                    .color(TEXT_PRIMARY),
                            );
                            tactical_progress_bar(
                                ui,
                                &format!("Изучено {} из 6", tier),
                                tier as f32 / 6.0,
                                ACCENT_GREEN,
                                155.0,
                                18.0,
                            );
                            ui.separator();
                            draw_pill_badge(
                                ui,
                                &format!("Лимит башен: Ур.{}", max_lv),
                                ACCENT_GOLD,
                                BG_PANEL,
                                ACCENT_GOLD,
                                11.5,
                            );
                            ui.separator();
                            ui.label(
                                RichText::new(format!(
                                    "Урон +{}%  •  Скор. +{}%  •  Дальн. +{}%  •  КД −{}%",
                                    dmg_pct, spd_pct, rng_pct, cd_pct
                                ))
                                .size(11.5)
                                .color(ACCENT_GREEN),
                            );
                        });
                    });
                ui.add_space(10.0);

                ui.horizontal_top(|ui| {
                    // ЛЕВАЯ ЧАСТЬ: НАСТОЯЩЕЕ ВЕТВИСТОЕ ДЕРЕВО (от Корня снизу вверх к Кроне)
                    let tree_size = Vec2::new(480.0, 422.0);
                    let (tree_rect, tree_resp) =
                        ui.allocate_exact_size(tree_size, egui::Sense::click());
                    let pointer_hover = tree_resp.hover_pos();
                    let p = ui.painter_at(tree_rect);

                    // Глубокий фон поля дерева с тонкой рамкой и сеткой высот
                    p.rect_filled(tree_rect, 8.0, Color32::from_rgb(17, 22, 31));
                    p.rect_stroke(tree_rect, 8.0, Stroke::new(1.2_f32, BORDER_STRONG));

                    let pt = |nx: f32, ny: f32| -> egui::Pos2 {
                        egui::Pos2::new(
                            tree_rect.left() + nx * tree_rect.width(),
                            tree_rect.top() + ny * tree_rect.height(),
                        )
                    };

                    // Координаты узлов настоящего дерева (снизу от Корня к Кроне)
                    let root_pos = pt(0.50, 0.89);
                    let node_pos: [egui::Pos2; 6] = [
                        pt(0.27, 0.74), // Тир 1: левая нижняя ветвь
                        pt(0.71, 0.61), // Тир 2: правая ветвь
                        pt(0.25, 0.47), // Тир 3: левая средняя ветвь
                        pt(0.73, 0.34), // Тир 4: правая верхняя ветвь
                        pt(0.35, 0.21), // Тир 5: верхняя левая ветвь
                        pt(0.54, 0.09), // Тир 6: вершина кроны (Корона)
                    ];

                    // Горизонтальные ориентиры тиров
                    for idx in 0..6 {
                        let y = node_pos[idx].y;
                        p.line_segment(
                            [
                                egui::Pos2::new(tree_rect.left() + 10.0, y),
                                egui::Pos2::new(tree_rect.right() - 10.0, y),
                            ],
                            Stroke::new(
                                1.0_f32,
                                Color32::from_rgba_unmultiplied(80, 96, 124, 24),
                            ),
                        );
                    }

                    // Декоративные корни внизу
                    for (dx1, dx2) in [(-46.0, -76.0), (-18.0, -30.0), (20.0, 34.0), (48.0, 82.0)] {
                        let c1 = root_pos + Vec2::new(dx1 * 0.5, 16.0);
                        let e1 = egui::Pos2::new(root_pos.x + dx2, tree_rect.bottom() - 4.0);
                        let mut prev = root_pos;
                        for s in 1..=8 {
                            let ft = s as f32 / 8.0;
                            let inv = 1.0 - ft;
                            let q = egui::Pos2::new(
                                inv * inv * root_pos.x + 2.0 * inv * ft * c1.x + ft * ft * e1.x,
                                inv * inv * root_pos.y + 2.0 * inv * ft * c1.y + ft * ft * e1.y,
                            );
                            p.line_segment(
                                [prev, q],
                                Stroke::new(
                                    (4.5 - ft * 2.5).max(1.2),
                                    Color32::from_rgba_unmultiplied(64, 148, 108, 120),
                                ),
                            );
                            prev = q;
                        }
                    }

                    // Отрисовка плавных изогнутых ветвей ствола (Root -> 1 -> 2 -> 3 -> 4 -> 5 -> 6)
                    let mut chain_pts = Vec::with_capacity(7);
                    chain_pts.push(root_pos);
                    chain_pts.extend_from_slice(&node_pos);

                    let pulse = 0.5 + 0.5 * (t_ui * 3.8).sin();
                    let sample_cubic = |a: egui::Pos2, b: egui::Pos2, step_idx: usize| -> [egui::Pos2; 19] {
                        let mid = egui::Pos2::new((a.x + b.x) * 0.5, (a.y + b.y) * 0.5);
                        let sway = if step_idx % 2 == 0 { -22.0 } else { 22.0 };
                        let c1 = egui::Pos2::new(a.x + sway, mid.y + 12.0);
                        let c2 = egui::Pos2::new(b.x - sway * 0.5, mid.y - 12.0);
                        let mut out = [a; 19];
                        for i in 0..=18 {
                            let ft = i as f32 / 18.0;
                            let u = 1.0 - ft;
                            out[i] = egui::Pos2::new(
                                u * u * u * a.x
                                    + 3.0 * u * u * ft * c1.x
                                    + 3.0 * u * ft * ft * c2.x
                                    + ft * ft * ft * b.x,
                                u * u * u * a.y
                                    + 3.0 * u * u * ft * c1.y
                                    + 3.0 * u * ft * ft * c2.y
                                    + ft * ft * ft * b.y,
                            );
                        }
                        out
                    };

                    for seg_idx in 0..6 {
                        let a = chain_pts[seg_idx];
                        let b = chain_pts[seg_idx + 1];
                        let target_tier = (seg_idx + 1) as u8;
                        let curve = sample_cubic(a, b, seg_idx);
                        let done = tier >= target_tier;
                        let is_active_branch = tier + 1 == target_tier;

                        if done {
                            for w in curve.windows(2) {
                                p.line_segment(
                                    [w[0], w[1]],
                                    Stroke::new(4.2_f32, Color32::from_rgb(46, 146, 98)),
                                );
                                p.line_segment(
                                    [w[0], w[1]],
                                    Stroke::new(1.5_f32, ACCENT_GREEN),
                                );
                            }
                        } else if is_active_branch {
                            let branch_glow = Color32::from_rgba_unmultiplied(
                                ACCENT_GOLD.r(),
                                ACCENT_GOLD.g(),
                                ACCENT_GOLD.b(),
                                (55.0 + 65.0 * pulse) as u8,
                            );
                            for w in curve.windows(2) {
                                p.line_segment([w[0], w[1]], Stroke::new(8.5_f32, branch_glow));
                                p.line_segment([w[0], w[1]], Stroke::new(3.2_f32, ACCENT_GOLD));
                            }
                            // Бегущая искра по активной ветви к светящемуся узлу
                            let spark_t = (t_ui * 0.85) % 1.0;
                            let si = ((spark_t * 17.99) as usize).min(17);
                            let sub_f = spark_t * 17.99 - si as f32;
                            let sp = curve[si].lerp(curve[si + 1], sub_f);
                            p.circle_filled(
                                sp,
                                5.5,
                                Color32::from_rgba_unmultiplied(255, 232, 130, 120),
                            );
                            p.circle_filled(sp, 2.8, Color32::WHITE);
                        } else {
                            for w in curve.windows(2) {
                                p.line_segment(
                                    [w[0], w[1]],
                                    Stroke::new(2.2_f32, Color32::from_rgb(56, 65, 82)),
                                );
                            }
                        }
                    }

                    // Декоративные боковые листочки-ответвления бонусов на узлах
                    let leaf_offsets: [(f32, f32, &str); 6] = [
                        (-68.0, -14.0, "Ур.2"),
                        (66.0, -14.0, "+10% ур."),
                        (-66.0, -14.0, "Ур.3"),
                        (66.0, -14.0, "Ур.4"),
                        (-68.0, -14.0, "Ур.5"),
                        (72.0, 2.0, "+12 дох."),
                    ];
                    for (idx, (ox, oy, lbl)) in leaf_offsets.iter().enumerate() {
                        let base_p = node_pos[idx];
                        let leaf_p = egui::Pos2::new(base_p.x + ox, base_p.y + oy);
                        let target_t = (idx + 1) as u8;
                        let done = tier >= target_t;
                        let active = tier + 1 == target_t;
                        let line_col = if done {
                            ACCENT_GREEN
                        } else if active {
                            ACCENT_GOLD
                        } else {
                            Color32::from_rgb(54, 62, 76)
                        };
                        p.line_segment(
                            [base_p, leaf_p],
                            Stroke::new(1.5_f32, Color32::from_rgba_unmultiplied(line_col.r(), line_col.g(), line_col.b(), 155)),
                        );
                        let leaf_r = 12.0_f32;
                        p.circle_filled(leaf_p, leaf_r, Color32::from_rgb(24, 30, 40));
                        p.circle_stroke(leaf_p, leaf_r, Stroke::new(1.2_f32, line_col));
                        p.text(
                            leaf_p,
                            egui::Align2::CENTER_CENTER,
                            *lbl,
                            egui::FontId::proportional(9.5),
                            if done || active { TEXT_PRIMARY } else { TEXT_MUTED },
                        );
                    }

                    // Корневой узел (Тир 0: Стартовая турель [1])
                    let root_r = 21.0_f32;
                    p.circle_filled(root_pos, root_r, Color32::from_rgb(28, 50, 42));
                    p.circle_stroke(root_pos, root_r, Stroke::new(2.0_f32, ACCENT_GREEN));
                    let root_img_r =
                        egui::Rect::from_center_size(root_pos, Vec2::splat(26.0));
                    let uv = egui::Rect::from_min_max(egui::Pos2::ZERO, egui::Pos2::new(1.0, 1.0));
                    p.image(
                        self.assets.tower_icon(snap.theme, TowerKind::Rapid).id(),
                        root_img_r,
                        uv,
                        Color32::WHITE,
                    );
                    p.text(
                        root_pos + Vec2::new(0.0, root_r + 10.0),
                        egui::Align2::CENTER_CENTER,
                        "СТАРТ: [1] Турель (Ур.1)",
                        egui::FontId::proportional(10.5),
                        ACCENT_GREEN,
                    );

                    // Основные 6 узлов-медальонов Древа
                    let mut hovered_node: Option<u8> = None;
                    for (idx, node) in RESEARCH_TREE.iter().enumerate() {
                        let pos = node_pos[idx];
                        let done = tier >= node.tier;
                        let is_next = tier + 1 == node.tier;
                        let is_locked = node.tier > tier + 1;
                        let cost = research_node_cost(node.tier, snap.mode).unwrap_or(node.cost);
                        let can_buy = is_next && me.gold >= cost && !is_paused;
                        let is_selected = inspect_tier == node.tier;

                        let base_r = if is_next { 27.0_f32 } else { 23.0_f32 };
                        let is_hov = pointer_hover
                            .map_or(false, |hp| hp.distance(pos) <= base_r + 6.0);
                        if is_hov {
                            hovered_node = Some(node.tier);
                        }
                        let r = if is_hov { base_r + 2.5 } else { base_r };

                        if is_next {
                            // Яркое живое свечение вокруг узла, который нужно открыть!
                            let glow_col = if can_buy { ACCENT_GREEN } else { ACCENT_GOLD };
                            for (mult, base_a) in [(1.80, 26.0), (1.48, 52.0), (1.22, 95.0)] {
                                let a = (base_a * (0.65 + 0.55 * pulse)).clamp(0.0, 255.0) as u8;
                                p.circle_filled(
                                    pos,
                                    r * mult,
                                    Color32::from_rgba_unmultiplied(
                                        glow_col.r(),
                                        glow_col.g(),
                                        glow_col.b(),
                                        a,
                                    ),
                                );
                            }
                            p.circle_stroke(
                                pos,
                                r * (1.20 + 0.08 * pulse),
                                Stroke::new(1.6_f32, glow_col),
                            );
                            p.circle_filled(pos, r, Color32::from_rgb(32, 48, 62));
                            p.circle_stroke(pos, r, Stroke::new(2.6_f32, glow_col));
                        } else if done {
                            p.circle_filled(pos, r, Color32::from_rgb(28, 52, 44));
                            p.circle_stroke(
                                pos,
                                r,
                                Stroke::new(
                                    if is_selected { 2.6_f32 } else { 2.0_f32 },
                                    if is_selected { ACCENT_GOLD } else { ACCENT_GREEN },
                                ),
                            );
                        } else {
                            // Закрытый будущий узел (с замочком!)
                            p.circle_filled(pos, r, Color32::from_rgb(24, 28, 37));
                            p.circle_stroke(
                                pos,
                                r,
                                Stroke::new(
                                    if is_selected { 2.0_f32 } else { 1.3_f32 },
                                    if is_selected { ACCENT_BLUE } else { Color32::from_rgb(66, 76, 94) },
                                ),
                            );
                        }

                        // Спрайт башни или корона внутри узла
                        if let Some(tk) = node.unlocks_tower {
                            let img_tint = if is_locked {
                                Color32::from_rgba_unmultiplied(120, 130, 148, 58)
                            } else {
                                Color32::WHITE
                            };
                            let img_r = egui::Rect::from_center_size(pos, Vec2::splat(r * 1.25));
                            p.image(
                                self.assets.tower_icon(snap.theme, tk).id(),
                                img_r,
                                uv,
                                img_tint,
                            );
                        } else {
                            draw_icon(
                                &p,
                                pos,
                                r * 1.05,
                                UiIcon::Crown,
                                if is_locked {
                                    Color32::from_rgba_unmultiplied(150, 160, 178, 70)
                                } else {
                                    ACCENT_GOLD
                                },
                            );
                        }

                        // Поверх закрытых узлов — чёткий ЗНАЧОК ЗАМКА!
                        if is_locked {
                            let lock_bg = pos;
                            p.circle_filled(
                                lock_bg,
                                11.5,
                                Color32::from_rgba_unmultiplied(18, 22, 30, 215),
                            );
                            p.circle_stroke(
                                lock_bg,
                                11.5,
                                Stroke::new(1.1_f32, Color32::from_rgb(92, 106, 132)),
                            );
                            draw_icon(&p, lock_bg, 16.0, UiIcon::Lock, Color32::from_rgb(194, 206, 226));
                        } else if done {
                            // Зелёная галочка в углу изученного узла
                            let chk_pos = pos + Vec2::new(r * 0.68, r * 0.68);
                            p.circle_filled(chk_pos, 8.5, Color32::from_rgb(24, 96, 62));
                            p.circle_stroke(chk_pos, 8.5, Stroke::new(1.2_f32, ACCENT_GREEN));
                            draw_icon(&p, chk_pos, 12.0, UiIcon::Check, Color32::WHITE);
                        }

                        // Подписи к узлам
                        if is_next {
                            let badge_p = pos - Vec2::new(0.0, r + 11.0);
                            let tag_col = if can_buy { ACCENT_GREEN } else { ACCENT_GOLD };
                            let badge_rect =
                                egui::Rect::from_center_size(badge_p, Vec2::new(72.0, 15.0));
                            p.rect_filled(badge_rect, 4.0, Color32::from_rgb(22, 34, 42));
                            p.rect_stroke(badge_rect, 4.0, Stroke::new(1.0_f32, tag_col));
                            p.text(
                                badge_p,
                                egui::Align2::CENTER_CENTER,
                                if can_buy { "ОТКРЫТЬ!" } else { "СЛЕДУЮЩИЙ" },
                                egui::FontId::proportional(9.5),
                                tag_col,
                            );

                            p.text(
                                pos + Vec2::new(0.0, r + 10.0),
                                egui::Align2::CENTER_CENTER,
                                format!("Т.{} • {} зол.", node.tier, cost),
                                egui::FontId::proportional(11.0),
                                tag_col,
                            );
                        } else {
                            let short_name = if let Some(tk) = node.unlocks_tower {
                                format!("Т.{} [{}]", node.tier, tk.hotkey())
                            } else {
                                format!("Т.{} Финал", node.tier)
                            };
                            p.text(
                                pos + Vec2::new(0.0, r + 9.0),
                                egui::Align2::CENTER_CENTER,
                                short_name,
                                egui::FontId::proportional(10.0),
                                if done { ACCENT_GREEN } else { TEXT_MUTED },
                            );
                        }
                    }

                    if hovered_node.is_some() {
                        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if tree_resp.clicked() {
                        if let Some(clicked_t) = hovered_node {
                            self.selected_research_node = Some(clicked_t);
                            if clicked_t == tier + 1 {
                                let cost = research_node_cost(clicked_t, snap.mode).unwrap_or(9999);
                                if me.gold >= cost && !is_paused {
                                    pending_actions.push(PlayerAction::UnlockResearch);
                                    self.selected_research_node = None;
                                }
                            }
                        }
                    }

                    ui.add_space(10.0);

                    // ПРАВАЯ ПАНЕЛЬ: ПОДРОБНЫЙ ИНСПЕКТОР ВЫБРАННОГО / СЛЕДУЮЩЕГО УЗЛА
                    let node_idx = (inspect_tier as usize).saturating_sub(1).min(5);
                    let sel_node = &RESEARCH_TREE[node_idx];
                    let sel_done = tier >= sel_node.tier;
                    let sel_next = tier + 1 == sel_node.tier;
                    let sel_cost = research_node_cost(sel_node.tier, snap.mode).unwrap_or(sel_node.cost);
                    let sel_can_buy = sel_next && me.gold >= sel_cost && !is_paused;
                    let card_accent = if sel_done {
                        ACCENT_GREEN
                    } else if sel_next {
                        ACCENT_GOLD
                    } else {
                        ACCENT_SLATE
                    };
                    let clean_title = sel_node
                        .title
                        .trim_start_matches(|c: char| !c.is_alphanumeric() && c != ' ')
                        .trim();

                    ui.allocate_ui_with_layout(
                        Vec2::new(312.0, 422.0),
                        Layout::top_down(Align::LEFT),
                        |ui| {
                            ui.set_min_width(312.0);
                            ui.set_max_width(312.0);
                            tactical_card(ui, card_accent, sel_next || sel_done, 12.0, |ui| {
                                ui.set_min_size(Vec2::new(286.0, 396.0));
                                ui.set_max_size(Vec2::new(286.0, 396.0));

                                ui.horizontal(|ui| {
                                    draw_pill_badge(
                                        ui,
                                        &format!("ТИР {} / 6", sel_node.tier),
                                        card_accent,
                                        BG_INSET,
                                        card_accent,
                                        11.0,
                                    );
                                    ui.add_space(8.0);
                                    let st_lbl = if sel_done {
                                        "Изучено"
                                    } else if sel_next {
                                        "Доступен сейчас"
                                    } else {
                                        "На замке"
                                    };
                                    draw_pill_badge(
                                        ui,
                                        st_lbl,
                                        card_accent,
                                        BG_INSET,
                                        BORDER_SUBTLE,
                                        10.5,
                                    );
                                });
                                ui.add_space(6.0);

                                ui.label(
                                    RichText::new(clean_title)
                                        .size(17.5)
                                        .strong()
                                        .color(TEXT_PRIMARY),
                                );
                                ui.add_space(8.0);

                                if let Some(tk) = sel_node.unlocks_tower {
                                    let st = tk.stats(1);
                                    egui::Frame::none()
                                        .fill(BG_INSET)
                                        .stroke(Stroke::new(1.0_f32, pal.tower_colors[tk.index()]))
                                        .rounding(7.0)
                                        .inner_margin(10.0)
                                        .show(ui, |ui| {
                                            ui.set_min_width(254.0);
                                            ui.horizontal(|ui| {
                                                ui.add(
                                                    egui::Image::new(self.assets.tower_icon(snap.theme, tk))
                                                        .fit_to_exact_size(Vec2::splat(46.0)),
                                                );
                                                ui.add_space(6.0);
                                                ui.vertical(|ui| {
                                                    ui.set_min_width(190.0);
                                                    ui.label(
                                                        RichText::new(format!(
                                                            "[{}] {}",
                                                            tk.hotkey(),
                                                            snap.theme.tower_name(tk)
                                                        ))
                                                        .size(13.5)
                                                        .strong()
                                                        .color(pal.tower_colors[tk.index()]),
                                                    );
                                                    ui.label(
                                                        RichText::new(format!(
                                                            "{} • Постройка: {} зол.",
                                                            tk.role_tag(),
                                                            tk.build_cost()
                                                        ))
                                                        .size(11.0)
                                                        .color(ACCENT_GOLD),
                                                    );
                                                    ui.label(
                                                        RichText::new(format!(
                                                            "Урон {:.0} | Скор. {:.2}с | Дальн. {:.1}",
                                                            st.damage, st.fire_interval, st.range
                                                        ))
                                                        .size(10.5)
                                                        .color(TEXT_SECONDARY),
                                                    );
                                                });
                                            });
                                        });
                                    ui.add_space(8.0);
                                } else {
                                    egui::Frame::none()
                                        .fill(BG_INSET)
                                        .stroke(Stroke::new(1.0_f32, ACCENT_GOLD))
                                        .rounding(7.0)
                                        .inner_margin(10.0)
                                        .show(ui, |ui| {
                                            ui.set_min_width(254.0);
                                            ui.horizontal(|ui| {
                                                ui_vector_icon(ui, 36.0, UiIcon::Crown, ACCENT_GOLD);
                                                ui.add_space(6.0);
                                                ui.vertical(|ui| {
                                                    ui.set_min_width(196.0);
                                                    ui.label(
                                                        RichText::new("Вершина Древа технологий")
                                                            .size(13.0)
                                                            .strong()
                                                            .color(ACCENT_GOLD),
                                                    );
                                                    ui.label(
                                                        RichText::new("Максимальное усиление всех башен и навыков командира")
                                                            .size(11.0)
                                                            .color(TEXT_SECONDARY),
                                                    );
                                                });
                                            });
                                        });
                                    ui.add_space(8.0);
                                }

                                draw_section_title(ui, "ЭФФЕКТЫ ТЕХНОЛОГИИ", card_accent, 11.5);
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new(sel_node.subtitle)
                                        .size(12.0)
                                        .color(TEXT_PRIMARY),
                                );
                                ui.add_space(6.0);
                                if let Some(lv) = sel_node.unlocks_max_level {
                                    ui.horizontal(|ui| {
                                        ui_vector_icon(ui, 14.0, UiIcon::ArrowUp, ACCENT_GOLD);
                                        ui.label(
                                            RichText::new(format!("Апгрейды башен открыты до Ур.{}", lv))
                                                .size(11.5)
                                                .color(ACCENT_GOLD),
                                        );
                                    });
                                }
                                if sel_node.income_bonus > 0 {
                                    ui.horizontal(|ui| {
                                        ui_vector_icon(ui, 14.0, UiIcon::TrendUp, ACCENT_GREEN);
                                        ui.label(
                                            RichText::new(format!("Пассивный доход: +{} зол. / 6с", sel_node.income_bonus))
                                                .size(11.5)
                                                .color(ACCENT_GREEN),
                                        );
                                    });
                                }

                                ui.add_space(14.0);

                                if sel_done {
                                    ui.horizontal(|ui| {
                                        ui_vector_icon(ui, 18.0, UiIcon::Check, ACCENT_GREEN);
                                        ui.label(
                                            RichText::new("Технология уже изучена")
                                                .size(13.5)
                                                .strong()
                                                .color(ACCENT_GREEN),
                                        );
                                    });
                                } else if sel_next {
                                    let btn_lbl = if is_paused {
                                        format!("Игра на паузе ({} зол.)", sel_cost)
                                    } else if sel_can_buy {
                                        format!("ИЗУЧИТЬ ({} зол.)", sel_cost)
                                    } else {
                                        format!("Нужно {} зол. (не хв. {})", sel_cost, sel_cost - me.gold)
                                    };
                                    if tactical_button(
                                        ui,
                                        &btn_lbl,
                                        if sel_can_buy { ACCENT_GREEN } else { ACCENT_GOLD },
                                        Vec2::new(272.0, 42.0),
                                        sel_can_buy,
                                        Some(UiIcon::Tech),
                                        None,
                                    )
                                    .clicked()
                                    {
                                        pending_actions.push(PlayerAction::UnlockResearch);
                                        self.selected_research_node = None;
                                    }
                                    ui.add_space(4.0);
                                    ui.label(
                                        RichText::new("Совет: можно кликать прямо по светящемуся узлу на Древе!")
                                            .size(10.5)
                                            .color(TEXT_SECONDARY),
                                    );
                                } else {
                                    egui::Frame::none()
                                        .fill(BG_INSET)
                                        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                                        .rounding(6.0)
                                        .inner_margin(8.0)
                                        .show(ui, |ui| {
                                            ui.set_min_width(256.0);
                                            ui.horizontal(|ui| {
                                                ui_vector_icon(ui, 16.0, UiIcon::Lock, TEXT_MUTED);
                                                ui.label(
                                                    RichText::new(format!("Сначала откройте Тир {}", sel_node.tier - 1))
                                                        .size(12.0)
                                                        .strong()
                                                        .color(TEXT_SECONDARY),
                                                );
                                            });
                                        });
                                    if tier < 6 {
                                        ui.add_space(8.0);
                                        if tactical_button(
                                            ui,
                                            &format!("Перейти к доступному Тир {}", next_avail_tier),
                                            ACCENT_BLUE,
                                            Vec2::new(272.0, 32.0),
                                            true,
                                            None,
                                            None,
                                        )
                                        .clicked()
                                        {
                                            self.selected_research_node = Some(next_avail_tier);
                                        }
                                    }
                                }
                            });
                        },
                    );
                });

                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.allocate_ui_with_layout(
                        Vec2::new(660.0, 28.0),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            ui.label(
                                RichText::new("Кликните по любому узлу Древа для просмотра или по светящемуся для открытия.")
                                    .size(11.5)
                                    .color(TEXT_SECONDARY),
                            );
                        },
                    );
                    ui.add_space(6.0);
                    if tactical_button(
                        ui,
                        "Закрыть",
                        ACCENT_SLATE,
                        Vec2::new(124.0, 28.0),
                        true,
                        None,
                        Some("B"),
                    )
                    .clicked()
                    {
                        close_clicked = true;
                    }
                });
            });
        if close_clicked {
            open = false;
        }
        self.show_research = open;
    }

    fn ui_help_modal(&mut self, ctx: &egui::Context) {
        let active_theme = match &self.match_driver {
            Some(MatchDriver::Solo { sim, .. }) | Some(MatchDriver::LanHost { sim, .. }) => {
                sim.config.theme
            }
            Some(MatchDriver::LanGuest { snapshot, .. }) => snapshot.theme,
            None => self.draft_theme,
        };
        let pal = active_theme.palette();
        let mut open = self.show_help;
        egui::Window::new("Руководство: Башни, Юниты и Управление")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .fixed_size(Vec2::new(796.0, 504.0))
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().max_height(470.0).show(ui, |ui| {
                ui.set_width(750.0);
                draw_section_title(
                    ui,
                    &format!("БАШНИ СТИЛЯ «{}» (ОТКРЫВАЮТСЯ В ДРЕВЕ [B]):", active_theme.display_name()),
                    ACCENT_BLUE,
                    13.5,
                );
                ui.add_space(5.0);
                for row in TowerKind::ALL.chunks(3) {
                    ui.horizontal(|ui| {
                    for &kind in row {
                        egui::Frame::none()
                            .fill(BG_INSET)
                            .stroke(Stroke::new(1.0_f32, pal.tower_colors[kind.index()]))
                            .rounding(6.0)
                            .inner_margin(6.0)
                            .show(ui, |ui| {
                                ui.set_width(230.0);
                                ui.vertical_centered(|ui| {
                                    ui.add(
                                        egui::Image::new(self.assets.tower_icon(active_theme, kind))
                                            .fit_to_exact_size(Vec2::splat(38.0)),
                                    );
                                    ui.label(
                                        RichText::new(format!("[{}] {}", kind.hotkey(), active_theme.tower_name(kind)))
                                            .size(10.5)
                                            .strong()
                                            .color(TEXT_PRIMARY),
                                    );
                                    ui.label(
                                        RichText::new(format!(
                                            "{} • {}з. • Т.{}",
                                            kind.role_tag(),
                                            kind.build_cost(),
                                            kind.required_research_tier()
                                        ))
                                        .size(9.5)
                                        .color(ACCENT_GOLD),
                                    );
                                });
                            });
                    }
                    });
                    ui.add_space(3.0);
                }
                ui.add_space(10.0);
                draw_section_title(
                    ui,
                    &format!("ЮНИТЫ СТИЛЯ «{}» (8 ТИПОВ, [Q–R / A–F]):", active_theme.display_name()),
                    ACCENT_RED,
                    13.5,
                );
                ui.add_space(5.0);
                for row in UnitKind::ALL.chunks(4) {
                    ui.horizontal(|ui| {
                        for &kind in row {
                            egui::Frame::none()
                                .fill(BG_INSET)
                                .stroke(Stroke::new(1.0_f32, BORDER_STRONG))
                                .rounding(6.0)
                                .inner_margin(6.0)
                                .show(ui, |ui| {
                                    ui.set_min_width(174.0);
                                    ui.horizontal(|ui| {
                                        ui.add(
                                            egui::Image::new(self.assets.unit_sprite(active_theme, kind))
                                                .fit_to_exact_size(Vec2::splat(30.0)),
                                        );
                                        ui.vertical(|ui| {
                                            ui.label(
                                                RichText::new(format!("[{}] {}", kind.hotkey(), active_theme.unit_name(kind)))
                                                    .size(10.5)
                                                    .strong()
                                                    .color(TEXT_PRIMARY),
                                            );
                                            ui.label(
                                                RichText::new(format!(
                                                    "{} зол. (+{}) • HP {:.0}",
                                                    kind.send_cost(),
                                                    kind.income_bonus(),
                                                    kind.base_stats().max_hp
                                                ))
                                                .size(9.5)
                                                .color(ACCENT_GREEN),
                                            );
                                        });
                                    });
                                });
                        }
                    });
                    ui.add_space(3.0);
                }
                ui.add_space(8.0);
                draw_section_title(ui, "УПРАВЛЕНИЕ, ДРЕВО И ТАКТИКА", ACCENT_GOLD, 13.5);
                ui.add_space(4.0);
                ui.label("• Старт: у всех доступна только башня [1] Ур.1. Нажмите [B] (кнопка «Древо») и изучайте Тир 1–6 для открытия [2]–[6] и Ур.2–5.");
                ui.label("• Постройка: перетащите карточку на карту или [1]–[6] + ЛКМ. [4] Тесла бьёт цепью (+35% по щитам), [6] Яд срезает броню.");
                ui.label("• Инспектор башни: кликните по своей башне ([U] улучшить, [T] цель, [X] продать за 70%).");
                ui.label("• Навыки: [Z] Орбитальный удар, [C] Крио-импульс, [V] Форсаж башен  |  [G] +5 дохода, [H] ремонт Цитадели.");
                ui.label("• Враги [Q][W][E][R] / [A][S][D][F]: Бегун (x2), Целитель (лечит союзников), Фантом-щит (уязвим к Тесле).");
                ui.label("• [Space] — досрочная волна (+бонус)  |  [P] / [Esc] — Пауза  |  [1x/2x/3x] в Соло  |  Клик по ромбу снабжения даёт бонус.");
                });
            });
        self.show_help = open;
    }
}

fn setup_header(
    layout: &crate::menu_layout::MenuLayout,
    ui: &mut egui::Ui,
    player: &str,
    title: &str,
    fullscreen: &mut bool,
) -> bool {
    use crate::menu_layout::{MUTED, PALE, PANEL};
    layout.fill(ui, [296.0, 19.0, 195.0, 68.0], PANEL);
    layout.text(ui, [308.0, 21.0, 176.0, 36.0], player, 23.0, PALE, false);
    layout.text(ui, [308.0, 58.0, 176.0, 22.0], "Профиль игрока", 16.0, MUTED, false);
    layout.fill(ui, [594.0, 17.0, 492.0, 57.0], PANEL);
    layout.text(ui, [596.0, 18.0, 488.0, 55.0], title, 31.0, PALE, true);
    layout.fill(ui, [1156.0, 14.0, 506.0, 56.0], PANEL);
    layout.text(ui, [1166.0, 16.0, 353.0, 51.0], "BASTION CLASH", 21.0, MUTED, true);
    if layout.button(ui, [1537.0, 17.0, 55.0, 49.0], if *fullscreen { "↙" } else { "↗" }, None, false, true)
        .on_hover_text("Полноэкранный режим").clicked()
    {
        *fullscreen = !*fullscreen;
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Fullscreen(*fullscreen));
    }
    if layout.button(ui, [1605.0, 17.0, 49.0, 49.0], "×", None, false, true)
        .on_hover_text("Выйти из игры").clicked()
    {
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
    }
    layout.button(ui, [25.0, 18.0, 160.0, 49.0], "‹  Назад", None, false, true).clicked()
}

fn rotate<T: Copy>(items: &[T], index: usize, step: isize) -> T {
    items[(index as isize + step).rem_euclid(items.len() as isize) as usize]
}

fn bot_difficulty(layout: &crate::menu_layout::MenuLayout, ui: &mut egui::Ui, bounds: [f32; 4], difficulty: &mut BotDifficulty, enabled: bool) {
    let index = BotDifficulty::ALL.iter().position(|value| value == difficulty).unwrap_or(0);
    let step = layout.step(ui, bounds, difficulty.display_name(), enabled, enabled);
    *difficulty = rotate(&BotDifficulty::ALL, index, step);
}

fn starting_gold(layout: &crate::menu_layout::MenuLayout, ui: &mut egui::Ui, bounds: [f32; 4], gold: &mut i32) -> bool {
    let values = [220, 360, 600];
    let index = values.iter().position(|value| value == gold).unwrap_or(0);
    let step = layout.step(ui, bounds, &gold.to_string(), true, true);
    if step != 0 {
        *gold = rotate(&values, index, step);
    }
    step != 0
}

fn base_hp(layout: &crate::menu_layout::MenuLayout, ui: &mut egui::Ui, bounds: [f32; 4], mode: GameMode, hp: &mut i32) -> bool {
    let effective_hp = if mode == GameMode::TugOfWar { *hp * 50 } else { *hp };
    let step = layout.step(ui, bounds, &effective_hp.to_string(), *hp > 10, *hp < 100);
    *hp = (*hp + 5 * step as i32).clamp(10, 100);
    step != 0
}

fn mode_name(mode: GameMode) -> &'static str {
    match mode {
        GameMode::PvpSend => "Отправка волн",
        GameMode::RaceSurvival => "Выживание",
        GameMode::TugOfWar => "Встречный штурм",
        GameMode::ChaosRandom => "Хаос-рулетка",
    }
}

fn theme_name(theme: VisualTheme) -> &'static str {
    match theme {
        VisualTheme::SciFi => "Хай-тек",
        VisualTheme::Fantasy => "Фэнтези",
        VisualTheme::Military => "Военная",
    }
}

fn map_name(mode: GameMode, map: MapLayout) -> &'static str {
    if mode == GameMode::TugOfWar {
        return "Две линии";
    }
    match map {
        MapLayout::Snake => "S-Змейка",
        MapLayout::Spiral => "Спираль",
        MapLayout::Zigzag => "Острый зигзаг",
    }
}

fn draw_route_preview(layout: &crate::menu_layout::MenuLayout, ui: &egui::Ui, bounds: [f32; 4], mode: GameMode, theme: VisualTheme, route: MapLayout) {
    let rect = layout.rect(bounds);
    let palette = theme.palette();
    let painter = ui.painter().with_clip_rect(rect);
    painter.rect_filled(rect, 2.0, palette.board_bg);
    let (paths, width) = if mode == GameMode::TugOfWar {
        (vec![crate::map::tug_waypoints(0, PlayerId::P2), crate::map::tug_waypoints(1, PlayerId::P2)], 18.0)
    } else {
        (vec![crate::map::dual_waypoints(route, PlayerId::P1)], 10.0)
    };
    let inner = rect.shrink(12.0 * layout.scale);
    for path in paths {
        let points: Vec<_> = path.iter().map(|&(x, y)| inner.min + vec2(inner.width() * x / width, inner.height() * y / 10.0)).collect();
        painter.add(egui::Shape::line(points.clone(), Stroke::new(12.0 * layout.scale, palette.road_outer)));
        painter.add(egui::Shape::line(points.clone(), Stroke::new(6.0 * layout.scale, palette.road_marking)));
        if let Some(&finish) = points.last() {
            painter.circle_filled(finish, 6.0 * layout.scale, palette.p1_accent);
        }
    }
    painter.rect_stroke(rect, 2.0, Stroke::new(layout.scale, palette.p1_accent));
}

fn draw_signal(ui: &egui::Ui, rect: Rect, scale: f32, ping: Option<u32>) {
    use crate::menu_layout::{GREEN, MUTED, PALE};
    let painter = ui.painter().with_clip_rect(rect);
    let Some(ping) = ping else {
        painter.text(rect.center(), Align2::CENTER_CENTER, "—", FontId::proportional(18.0 * scale), MUTED);
        return;
    };
    let (bars, color) = match ping {
        0..=30 => (4, GREEN),
        31..=80 => (3, GREEN),
        81..=150 => (2, ACCENT_GOLD),
        _ => (1, ACCENT_RED),
    };
    painter.text(rect.left_center(), Align2::LEFT_CENTER, format!("{ping} мс"), FontId::proportional(17.0 * scale), PALE);
    for bar in 0..4 {
        let height = (5.0 + bar as f32 * 4.0) * scale;
        let bottom = rect.center().y + 9.0 * scale;
        let x = rect.right() - (28.0 - bar as f32 * 6.0) * scale;
        painter.rect_filled(Rect::from_min_size(Pos2::new(x, bottom - height), vec2(4.0 * scale, height)), 0.0, if bar < bars { color } else { MUTED.gamma_multiply(0.25) });
    }
}

fn ui_vector_icon(ui: &mut egui::Ui, size: f32, kind: UiIcon, color: Color32) {
    let (r, _) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
    draw_icon(ui.painter(), r.center(), size, kind, color);
}

fn format_gold(v: i32) -> String {
    let abs = v.abs().to_string();
    let mut out = String::with_capacity(abs.len() + 4);
    for (idx, ch) in abs.chars().rev().enumerate() {
        if idx > 0 && idx % 3 == 0 {
            out.push(' ');
        }
        out.push(ch);
    }
    if v < 0 {
        out.push('-');
    }
    out.chars().rev().collect()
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
    if let Ok(emoji_bytes) = std::fs::read("C:\\Windows\\Fonts\\seguiemj.ttf") {
        fonts
            .font_data
            .insert("win_emoji".to_owned(), FontData::from_owned(emoji_bytes));
        if let Some(fam) = fonts.families.get_mut(&FontFamily::Proportional) {
            fam.push("win_emoji".to_owned());
        }
    }
    ctx.set_fonts(fonts);
}

fn configure_visuals(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.window_fill = BG_PANEL;
    visuals.panel_fill = BG_PANEL;
    visuals.extreme_bg_color = BG_INSET;
    visuals.faint_bg_color = Color32::from_rgb(38, 45, 58);
    visuals.window_stroke = Stroke::new(1.0_f32, BORDER_STRONG);
    visuals.widgets.noninteractive.bg_fill = Color32::from_rgb(35, 42, 54);
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    visuals.widgets.inactive.bg_fill = Color32::from_rgb(44, 52, 66);
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    visuals.widgets.hovered.bg_fill = Color32::from_rgb(58, 69, 86);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ACCENT_BLUE);
    visuals.widgets.active.bg_fill = Color32::from_rgb(48, 82, 124);
    visuals.window_rounding = 7.0.into();
    visuals.widgets.inactive.rounding = 5.0.into();
    visuals.widgets.hovered.rounding = 5.0.into();
    visuals.widgets.active.rounding = 5.0.into();
    ctx.set_visuals(visuals);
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
        let tx = rect.left() + span * (0.10 + idx as f32 * 0.16);
        let ty = if idx % 2 == 0 {
            rect.top() + 17.0
        } else {
            rect.bottom() - 17.0
        };
        let t_rect = egui::Rect::from_center_size(egui::Pos2::new(tx, ty), Vec2::splat(25.0));
        p.image(assets.tower_icon(theme, *kind).id(), t_rect, uv, Color32::WHITE);
    }

    // Unit sprites walking along the mini road
    let u1_rect = egui::Rect::from_center_size(
        egui::Pos2::new(rect.left() + span * 0.24, rect.center().y),
        Vec2::splat(15.0),
    );
    let u2_rect = egui::Rect::from_center_size(
        egui::Pos2::new(rect.left() + span * 0.52, rect.center().y),
        Vec2::splat(17.0),
    );
    let u3_rect = egui::Rect::from_center_size(
        egui::Pos2::new(rect.left() + span * 0.78, rect.center().y),
        Vec2::splat(20.0),
    );
    p.image(assets.unit_sprite(theme, UnitKind::Scout).id(), u1_rect, uv, Color32::WHITE);
    p.image(assets.unit_sprite(theme, UnitKind::Specter).id(), u2_rect, uv, Color32::WHITE);
    p.image(assets.unit_sprite(theme, UnitKind::Boss).id(), u3_rect, uv, Color32::WHITE);
}
