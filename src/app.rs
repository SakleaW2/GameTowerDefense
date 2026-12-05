use std::collections::HashMap;
use std::sync::mpsc;
use std::time::Duration;

use eframe::egui::{
    self, Align, Color32, FontData, FontDefinitions, FontFamily, Key, Layout, RichText, Stroke,
    Vec2,
};

use crate::assets::GameAssets;
use crate::bot::BotController;
use crate::model::{
    base_repair_cost, econ_upgrade_cost, max_tower_level_for_tier, research_cd_mult,
    research_damage_mult, research_node_cost, research_range_mult, research_speed_mult,
    wave_armor_bonus, wave_hp_multiplier, AbilityKind, BotDifficulty, ChaosEvent, GameMode,
    MapLayout, MatchConfig, PlayerAction, PlayerId, SimSnapshot, TowerKind, UnitKind,
    MAX_PLAYERS, RESEARCH_TREE,
};
use crate::ui_kit::{
    draw_app_backdrop, draw_icon, draw_keycap, draw_pill_badge, draw_radar_scanner,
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
        self.show_help = false;
        self.show_research = false;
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
            AppScreen::MainMenu => self.ui_main_menu(ctx),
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
    fn ui_main_menu(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default()
            .frame(egui::Frame::none().inner_margin(22.0))
            .show(ctx, |ui| {
                draw_app_backdrop(ui.painter(), ctx.screen_rect());

                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.vertical_centered(|ui| {
                            ui.set_max_width(1100.0);

                            // 1. Шапка лаунчера с эмблемой и профилем игрока
                            tactical_card(ui, ACCENT_BLUE, true, 14.0, |ui| {
                                ui.horizontal(|ui| {
                                    ui_vector_icon(ui, 36.0, UiIcon::TowerEmblem, ACCENT_GOLD);
                                    ui.add_space(6.0);
                                    ui.vertical(|ui| {
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new("BASTION CLASH")
                                                    .size(23.0)
                                                    .strong()
                                                    .color(TEXT_PRIMARY),
                                            );
                                            draw_pill_badge(
                                                ui,
                                                "v1.8",
                                                ACCENT_GOLD,
                                                Color32::from_rgb(56, 48, 28),
                                                ACCENT_GOLD,
                                                11.0,
                                            );
                                        });
                                        ui.label(
                                            RichText::new("Тактическая Tower Defense стратегия (2–10 игроков • Против ИИ и по локальной сети)")
                                                .size(12.5)
                                                .color(TEXT_SECONDARY),
                                        );
                                    });
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        draw_pill_badge(
                                            ui,
                                            &format!("LAN IP: {}", detect_local_ip()),
                                            ACCENT_GOLD,
                                            BG_INSET,
                                            BORDER_SUBTLE,
                                            12.0,
                                        );
                                        ui.add_space(8.0);
                                        ui.add(
                                            egui::TextEdit::singleline(&mut self.player_name)
                                                .desired_width(175.0)
                                                .char_limit(18),
                                        );
                                        ui.label(
                                            RichText::new("Позывной:")
                                                .size(13.5)
                                                .strong()
                                                .color(TEXT_SECONDARY),
                                        );
                                    });
                                });
                            });

                            ui.add_space(16.0);

                            // 2. Главная рабочая область: Слева — запуск игры, Справа — брифинг и инструменты
                            let avail_w = ui.available_width().min(1100.0);
                            let left_w = (avail_w * 0.62).max(520.0);
                            let right_w = (avail_w - left_w - 16.0).max(280.0);

                            ui.horizontal_top(|ui| {
                                // Левая основная панель игры
                                ui.allocate_ui_with_layout(
                                    Vec2::new(left_w, 490.0),
                                    Layout::top_down(Align::LEFT),
                                    |ui| {
                                        tactical_card(ui, ACCENT_BLUE, false, 16.0, |ui| {
                                            ui.set_min_width(left_w - 34.0);
                                            ui.horizontal(|ui| {
                                                draw_section_title(ui, "ВЫБОР РЕЖИМА ЗАПУСКА", ACCENT_GREEN, 13.0);
                                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                    draw_pill_badge(
                                                        ui,
                                                        "4 режима • 3 карты",
                                                        TEXT_PRIMARY,
                                                        BG_INSET,
                                                        BORDER_SUBTLE,
                                                        11.0,
                                                    );
                                                    draw_pill_badge(
                                                        ui,
                                                        "6 башен • 8 врагов",
                                                        ACCENT_BLUE,
                                                        BG_INSET,
                                                        BORDER_SUBTLE,
                                                        11.0,
                                                    );
                                                });
                                            });
                                            ui.add_space(8.0);

                                            let card_inner_w = (left_w - 36.0).max(320.0);
                                            let img_w = card_inner_w;
                                            let img_h = (img_w * (480.0 / 1170.0)).round();
                                            egui::Frame::none()
                                                .fill(BG_INSET)
                                                .stroke(Stroke::new(1.2_f32, BORDER_STRONG))
                                                .rounding(8.0)
                                                .show(ui, |ui| {
                                                    ui.add(
                                                        egui::Image::new(&self.assets.menu_banner)
                                                            .fit_to_exact_size(Vec2::new(img_w, img_h))
                                                            .rounding(7.0),
                                                    );
                                                });

                                            ui.add_space(12.0);
                                            let btn_w = card_inner_w;

                                            if tactical_button(
                                                ui,
                                                "ИГРАТЬ ПРОТИВ ИИ  (2–10 ИГРОКОВ)",
                                                ACCENT_GREEN,
                                                Vec2::new(btn_w, 48.0),
                                                true,
                                                Some(UiIcon::Play),
                                                None,
                                            )
                                            .clicked()
                                            {
                                                self.screen = AppScreen::SoloSetup;
                                            }
                                            ui.add_space(8.0);

                                            ui.horizontal(|ui| {
                                                let half_w = (btn_w - 8.0) * 0.5;
                                                if tactical_button(
                                                    ui,
                                                    "Создать комнату (LAN)",
                                                    ACCENT_BLUE,
                                                    Vec2::new(half_w, 44.0),
                                                    true,
                                                    Some(UiIcon::Crown),
                                                    None,
                                                )
                                                .clicked()
                                                {
                                                    self.start_hosting_lobby();
                                                }
                                                if tactical_button(
                                                    ui,
                                                    "Найти игру (LAN)",
                                                    ACCENT_TEAL,
                                                    Vec2::new(half_w, 44.0),
                                                    true,
                                                    Some(UiIcon::Search),
                                                    None,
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

                                // Правая панель: Справочник + Памятка командира + Слот расширения
                                ui.allocate_ui_with_layout(
                                    Vec2::new(right_w, 490.0),
                                    Layout::top_down(Align::LEFT),
                                    |ui| {
                                        tactical_card(ui, ACCENT_GOLD, false, 16.0, |ui| {
                                            ui.set_min_width(right_w - 34.0);
                                            draw_section_title(ui, "КОМАНДНЫЙ БРИФИНГ", ACCENT_GOLD, 13.0);
                                            ui.add_space(10.0);

                                            if tactical_button(
                                                ui,
                                                "Руководство: Башни и Юниты",
                                                ACCENT_BLUE,
                                                Vec2::new(right_w - 36.0, 44.0),
                                                true,
                                                Some(UiIcon::Help),
                                                None,
                                            )
                                            .clicked()
                                            {
                                                self.show_help = true;
                                            }
                                            ui.add_space(10.0);

                                            let tips = [
                                                (
                                                    UiIcon::Tech,
                                                    ACCENT_GREEN,
                                                    "Древо технологий [B]",
                                                    "Старт с турелью [1] Ур.1. Изучайте Тир 1–6 для новых башен и Ур.2–5.",
                                                ),
                                                (
                                                    UiIcon::Bolt,
                                                    ACCENT_BLUE,
                                                    "Тактика и Drag & Drop",
                                                    "Перетаскивайте башни прямо на поле. Тесла [4] бьёт щиты, Яд [6] плавит броню.",
                                                ),
                                                (
                                                    UiIcon::TrendUp,
                                                    ACCENT_GOLD,
                                                    "Экономика [Q–R / A–F]",
                                                    "Отправка отрядов врагу навсегда повышает доход каждые 6 сек. Собирайте бонусы на карте!",
                                                ),
                                            ];
                                            for (ic, col, head, body) in tips {
                                                egui::Frame::none()
                                                    .fill(BG_INSET)
                                                    .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                                                    .rounding(6.0)
                                                    .inner_margin(9.0)
                                                    .show(ui, |ui| {
                                                        ui.set_min_width(right_w - 54.0);
                                                        ui.horizontal(|ui| {
                                                            ui_vector_icon(ui, 18.0, ic, col);
                                                            ui.label(
                                                                RichText::new(head)
                                                                    .size(12.5)
                                                                    .strong()
                                                                    .color(TEXT_PRIMARY),
                                                            );
                                                        });
                                                        ui.add_space(2.0);
                                                        ui.label(
                                                            RichText::new(body)
                                                                .size(11.5)
                                                                .color(TEXT_SECONDARY),
                                                        );
                                                    });
                                                ui.add_space(6.0);
                                            }

                                            ui.add_space(4.0);
                                            egui::Frame::none()
                                                .fill(BG_INSET)
                                                .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                                                .rounding(6.0)
                                                .inner_margin(10.0)
                                                .show(ui, |ui| {
                                                    ui.set_min_width(right_w - 56.0);
                                                    ui.horizontal(|ui| {
                                                        ui.label(
                                                            RichText::new("Игра #2  •  Модуль расширения")
                                                                .size(12.0)
                                                                .strong()
                                                                .color(TEXT_SECONDARY),
                                                        );
                                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                            draw_pill_badge(
                                                                ui,
                                                                "Скоро",
                                                                TEXT_MUTED,
                                                                BG_PANEL,
                                                                BORDER_SUBTLE,
                                                                10.0,
                                                            );
                                                        });
                                                    });
                                                });
                                        });
                                    },
                                );
                            });

                            if let Some((msg, is_err)) = &self.status_msg {
                                ui.add_space(12.0);
                                let col = if *is_err { ACCENT_RED } else { ACCENT_BLUE };
                                ui.label(RichText::new(msg).color(col).size(14.0).strong());
                            }
                        });
                    });
            });
    }

    fn ui_solo_setup(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default()
            .frame(egui::Frame::none().inner_margin(22.0))
            .show(ctx, |ui| {
                draw_app_backdrop(ui.painter(), ctx.screen_rect());
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.vertical_centered(|ui| {
                            ui.set_max_width(960.0);
                            tactical_card(ui, ACCENT_BLUE, true, 12.0, |ui| {
                                ui.horizontal(|ui| {
                                    if tactical_button(
                                        ui,
                                        "В меню",
                                        ACCENT_SLATE,
                                        Vec2::new(104.0, 34.0),
                                        true,
                                        None,
                                        None,
                                    )
                                    .clicked()
                                    {
                                        self.screen = AppScreen::MainMenu;
                                    }
                                    ui.add_space(12.0);
                                    ui_vector_icon(ui, 22.0, UiIcon::Bot, ACCENT_BLUE);
                                    ui.label(
                                        RichText::new("НАСТРОЙКА СХВАТКИ ПРОТИВ ИИ (2–10 ИГРОКОВ)")
                                            .size(20.0)
                                            .strong()
                                            .color(TEXT_PRIMARY),
                                    );
                                });
                            });
                            ui.add_space(12.0);

                            self.ui_mode_and_theme_picker(ui, true);

                            ui.add_space(10.0);
                            tactical_card(ui, ACCENT_GREEN, false, 14.0, |ui| {
                                draw_section_title(ui, "3. УЧАСТНИКИ, СЛОЖНОСТЬ И СТАРТ", ACCENT_GREEN, 13.5);
                                ui.add_space(8.0);
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("Игроков:").size(14.0).strong().color(TEXT_PRIMARY));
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
                                        .width(170.0)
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
                                    ui.label(RichText::new("Сложность ИИ:").size(14.0).strong().color(TEXT_PRIMARY));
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
                                    ui.label(RichText::new("Стартовое золото:").size(14.0).strong().color(TEXT_PRIMARY));
                                    let gold_lbl = match self.draft_starting_gold {
                                        360 => "360 (Быстрый старт)",
                                        600 => "600 (Поздняя игра)",
                                        _ => "220 (Стандарт)",
                                    };
                                    egui::ComboBox::from_id_source("solo_start_gold")
                                        .selected_text(gold_lbl)
                                        .width(170.0)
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

                            ui.add_space(14.0);
                            if tactical_button(
                                ui,
                                &format!("НАЧАТЬ БОЙ  ({} ИГРОКОВ)", self.draft_player_count),
                                ACCENT_GREEN,
                                Vec2::new(360.0, 50.0),
                                true,
                                Some(UiIcon::Play),
                                None,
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
            .frame(egui::Frame::none().inner_margin(22.0))
            .show(ctx, |ui| {
                draw_app_backdrop(ui.painter(), ctx.screen_rect());
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.vertical_centered(|ui| {
                            ui.set_max_width(960.0);
                            tactical_card(ui, ACCENT_BLUE, true, 12.0, |ui| {
                                ui.horizontal(|ui| {
                                    if tactical_button(
                                        ui,
                                        "В меню",
                                        ACCENT_SLATE,
                                        Vec2::new(104.0, 34.0),
                                        true,
                                        None,
                                        None,
                                    )
                                    .clicked()
                                    {
                                        self.cleanup_network();
                                        self.screen = AppScreen::MainMenu;
                                    }
                                    ui.add_space(12.0);
                                    ui_vector_icon(ui, 22.0, UiIcon::Search, ACCENT_BLUE);
                                    ui.label(
                                        RichText::new("ПОИСК ЛОББИ В ЛОКАЛЬНОЙ СЕТИ (LAN)")
                                            .size(20.0)
                                            .strong()
                                            .color(TEXT_PRIMARY),
                                    );
                                });
                            });
                            ui.add_space(12.0);

                            // Панель поиска + прямое подключение
                            tactical_card(ui, ACCENT_TEAL, false, 14.0, |ui| {
                                let scanning = self.scan_rx.is_some();
                                ui.horizontal(|ui| {
                                    draw_radar_scanner(
                                        ui,
                                        t,
                                        scanning,
                                        self.discovered_lobbies.len(),
                                    );
                                    ui.add_space(12.0);
                                    ui.vertical(|ui| {
                                        ui.horizontal(|ui| {
                                            if tactical_button(
                                                ui,
                                                if scanning {
                                                    "Сканирование..."
                                                } else {
                                                    "Обновить поиск"
                                                },
                                                ACCENT_BLUE,
                                                Vec2::new(185.0, 36.0),
                                                !scanning,
                                                Some(UiIcon::Search),
                                                None,
                                            )
                                            .clicked()
                                            {
                                                self.scan_rx = Some(spawn_lan_scan());
                                            }
                                            ui.add_space(14.0);
                                            ui.label(
                                                RichText::new("Прямой IP:")
                                                    .size(13.5)
                                                    .strong()
                                                    .color(TEXT_SECONDARY),
                                            );
                                            ui.add(
                                                egui::TextEdit::singleline(&mut self.manual_ip)
                                                    .desired_width(175.0),
                                            );
                                            if tactical_button(
                                                ui,
                                                "Подключиться",
                                                ACCENT_GREEN,
                                                Vec2::new(145.0, 36.0),
                                                true,
                                                Some(UiIcon::Play),
                                                None,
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
                                                "Отправка UDP-сигналов по локальной сети (порты 41234–41238)..."
                                            } else {
                                                "Автопоиск находит все открытые комнаты в локальной сети или в соседнем окне."
                                            })
                                            .size(12.0)
                                            .color(TEXT_SECONDARY),
                                        );
                                    });
                                });
                            });

                            if let Some((msg, is_err)) = &self.status_msg {
                                ui.add_space(8.0);
                                let col = if *is_err { ACCENT_RED } else { ACCENT_BLUE };
                                ui.label(RichText::new(msg).color(col).size(14.0).strong());
                            }

                            ui.add_space(12.0);

                            // Список лобби
                            let mut join_addr: Option<String> = None;
                            let lobbies = self.discovered_lobbies.clone();
                            tactical_card(ui, ACCENT_BLUE, false, 16.0, |ui| {
                                ui.set_min_height(280.0);
                                ui.set_min_width(900.0);
                                draw_section_title(
                                    ui,
                                    &format!("НАЙДЕННЫЕ КОМНАТЫ ({})", lobbies.len()),
                                    ACCENT_BLUE,
                                    13.0,
                                );
                                ui.add_space(8.0);
                                if lobbies.is_empty() {
                                    ui.add_space(60.0);
                                    ui.vertical_centered(|ui| {
                                        ui_vector_icon(ui, 32.0, UiIcon::Users, TEXT_MUTED);
                                        ui.add_space(8.0);
                                        ui.label(
                                            RichText::new(
                                                "Открытых комнат пока не найдено.\n\
                                                 Создайте комнату на другом ПК в сети (или во втором окне) и нажмите «Обновить поиск».",
                                            )
                                            .color(TEXT_SECONDARY)
                                            .size(14.0),
                                        );
                                    });
                                } else {
                                    for entry in &lobbies {
                                        egui::Frame::none()
                                            .fill(BG_INSET)
                                            .stroke(Stroke::new(1.0_f32, BORDER_STRONG))
                                            .rounding(7.0)
                                            .inner_margin(12.0)
                                            .show(ui, |ui| {
                                                ui.horizontal(|ui| {
                                                    ui.vertical(|ui| {
                                                        ui.horizontal(|ui| {
                                                            ui.label(
                                                                RichText::new(&entry.info.lobby_name)
                                                                    .size(16.0)
                                                                    .strong()
                                                                    .color(TEXT_PRIMARY),
                                                            );
                                                            draw_pill_badge(
                                                                ui,
                                                                &format!("{}/{} игр.", entry.info.player_count, entry.info.max_players),
                                                                ACCENT_BLUE,
                                                                BG_PANEL,
                                                                BORDER_SUBTLE,
                                                                11.0,
                                                            );
                                                        });
                                                        ui.label(
                                                            RichText::new(format!(
                                                                "Хост: {}  •  {}  •  {}  •  {}:{}",
                                                                entry.info.host_name,
                                                                entry.info.mode.display_name(),
                                                                entry.info.theme.display_name(),
                                                                entry.addr_ip,
                                                                entry.info.tcp_port
                                                            ))
                                                            .size(12.5)
                                                            .color(TEXT_SECONDARY),
                                                        );
                                                    });
                                                    ui.with_layout(
                                                        Layout::right_to_left(Align::Center),
                                                        |ui| {
                                                            let full = entry.info.player_count
                                                                >= entry.info.max_players
                                                                || entry.info.in_match;
                                                            let btn_label = if entry.info.in_match {
                                                                "Идёт бой"
                                                            } else if full {
                                                                "Мест нет"
                                                            } else {
                                                                "Войти в лобби"
                                                            };
                                                            if tactical_button(
                                                                ui,
                                                                btn_label,
                                                                ACCENT_GREEN,
                                                                Vec2::new(150.0, 38.0),
                                                                !full,
                                                                Some(UiIcon::Play),
                                                                None,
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
                                        "Закрыть",
                                        ACCENT_RED,
                                        Vec2::new(108.0, 34.0),
                                        true,
                                        Some(UiIcon::Exit),
                                        None,
                                    )
                                    .clicked()
                                    {
                                        close_clicked = true;
                                    }
                                    ui.add_space(12.0);
                                    ui_vector_icon(ui, 22.0, UiIcon::Crown, ACCENT_GOLD);
                                    ui.label(
                                        RichText::new(format!("ЛОББИ ХОСТА: {}", lobby_name_title))
                                            .size(20.0)
                                            .strong()
                                            .color(TEXT_PRIMARY),
                                    );
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        draw_pill_badge(
                                            ui,
                                            &format!("IP: {}", ip_port),
                                            ACCENT_GOLD,
                                            BG_INSET,
                                            BORDER_STRONG,
                                            13.0,
                                        );
                                    });
                                });
                            });
                            ui.add_space(12.0);

                            // Настройка комнаты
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
                                tactical_card(ui, ACCENT_TEAL, false, 12.0, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.label(RichText::new("Название комнаты:").strong().color(TEXT_PRIMARY));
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
                                        ui.label(RichText::new("Стартовое золото:").strong().color(TEXT_PRIMARY));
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

                            ui.add_space(10.0);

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
                                tactical_card(&mut cols[0], ACCENT_BLUE, false, 12.0, |ui| {
                                    ui.set_min_height(190.0);
                                    ui.horizontal(|ui| {
                                        draw_section_title(
                                            ui,
                                            &format!("УЧАСТНИКИ ({}/{})", player_count, MAX_PLAYERS),
                                            ACCENT_BLUE,
                                            13.0,
                                        );
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            if ui
                                                .add_enabled(
                                                    player_count < MAX_PLAYERS,
                                                    egui::Button::new("+ Бот"),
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
                                                        ui_vector_icon(
                                                            ui,
                                                            14.0,
                                                            if p.is_bot { UiIcon::Bot } else { UiIcon::Users },
                                                            col,
                                                        );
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
                                                        draw_pill_badge(
                                                            ui,
                                                            if p.ready { "Готов" } else { "Выбирает" },
                                                            if p.ready { ACCENT_GREEN } else { ACCENT_GOLD },
                                                            BG_INSET,
                                                            BORDER_SUBTLE,
                                                            10.5,
                                                        );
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
                                                        .color(TEXT_SECONDARY),
                                                    );
                                                }
                                            }
                                        });
                                });

                                tactical_card(&mut cols[1], ACCENT_TEAL, false, 12.0, |ui| {
                                    ui.set_min_height(190.0);
                                    draw_section_title(ui, "ЧАТ КОМНАТЫ", ACCENT_TEAL, 13.0);
                                    ui.separator();
                                    egui::ScrollArea::vertical()
                                        .max_height(114.0)
                                        .stick_to_bottom(true)
                                        .show(ui, |ui| {
                                            if let Some(lobby) = &self.lobby_state {
                                                for line in &lobby.chat {
                                                    ui.label(RichText::new(line).size(12.5).color(TEXT_PRIMARY));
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

                            ui.add_space(14.0);
                            let can_start = player_count >= 2;
                            let btn_text = if !can_start {
                                "Добавьте бота или дождитесь 2-го игрока...".to_string()
                            } else if !all_ready {
                                format!(
                                    "ЗАПУСТИТЬ  ({} чел. • не все готовы)",
                                    player_count
                                )
                            } else {
                                format!("ЗАПУСТИТЬ БОЙ  ({} ИГРОКОВ)", player_count)
                            };
                            if tactical_button(
                                ui,
                                &btn_text,
                                ACCENT_GREEN,
                                Vec2::new(410.0, 48.0),
                                can_start,
                                Some(UiIcon::Play),
                                None,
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
                                            "Стартовое золото: {}",
                                            lobby.starting_gold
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
        let t_ui = self.ui_time;
        let local_col = local_player.color();
        let mut exit_to_menu = false;
        let mut rematch_solo = false;
        let mut host_to_lobby = false;
        let mut toggle_speed = false;

        // TOP HUD BAR (Clear Tactical Status + Tools)
        egui::TopBottomPanel::top("hud_top")
            .frame(
                egui::Frame::none()
                    .fill(BG_PANEL)
                    .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                    .inner_margin(egui::Margin::symmetric(10.0, 6.0)),
            )
            .show(ctx, |ui| {
                let me = &snap.players[local_player.index()];
                let opp_opt = self
                    .target_opponent
                    .and_then(|id| snap.players.get(id.index()))
                    .or_else(|| snap.players.iter().find(|p| p.id != local_player));
                let alive_count = snap.players.iter().filter(|p| !p.eliminated).count();

                let total_w = ui.available_width();
                let card_w = (total_w * 0.195).clamp(196.0, 240.0);
                let btns_w = if is_solo { 392.0 } else { 334.0 };
                let mid_w = (total_w - card_w * 2.0 - btns_w - 28.0).max(240.0);

                ui.horizontal(|ui| {
                    // 1. Local Player Card
                    ui.allocate_ui_with_layout(
                        Vec2::new(card_w, 50.0),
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
                        Vec2::new(mid_w, 50.0),
                        Layout::centered_and_justified(egui::Direction::TopDown),
                        |ui| {
                            let is_boss_wave = snap.wave > 0 && snap.wave % 5 == 0;
                            let border_col = if me.overdrive_timer > 0.0 {
                                ACCENT_BLUE
                            } else if is_boss_wave {
                                ACCENT_GOLD
                            } else {
                                BORDER_SUBTLE
                            };
                            egui::Frame::none()
                                .fill(BG_INSET)
                                .stroke(Stroke::new(1.0_f32, border_col))
                                .rounding(6.0)
                                .inner_margin(egui::Margin::symmetric(10.0, 4.0))
                                .show(ui, |ui| {
                                    ui.vertical_centered(|ui| {
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new(format!("ВОЛНА {}", snap.wave))
                                                    .size(13.0)
                                                    .strong()
                                                    .color(if is_boss_wave { ACCENT_GOLD } else { TEXT_PRIMARY }),
                                            );
                                            if snap.wave > 0 && snap.wave % 10 == 0 {
                                                draw_pill_badge(ui, "ВОЛНА x10", ACCENT_GOLD, Color32::from_rgb(56, 44, 22), ACCENT_GOLD, 10.0);
                                            } else if is_boss_wave {
                                                draw_pill_badge(ui, "БОСС", ACCENT_RED, Color32::from_rgb(58, 28, 30), ACCENT_RED, 10.0);
                                            }
                                            ui.label(
                                                RichText::new(format!("• Живых: {}/{}", alive_count, snap.players.len()))
                                                    .size(11.5)
                                                    .color(TEXT_SECONDARY),
                                            );
                                            if me.overdrive_timer > 0.0 {
                                                draw_pill_badge(
                                                    ui,
                                                    &format!("ФОРСАЖ {:.1}с", me.overdrive_timer),
                                                    ACCENT_BLUE,
                                                    Color32::from_rgb(28, 46, 68),
                                                    ACCENT_BLUE,
                                                    10.0,
                                                );
                                            }
                                            if snap.mode == GameMode::ChaosRandom
                                                && snap.chaos_event != ChaosEvent::None
                                            {
                                                draw_pill_badge(
                                                    ui,
                                                    snap.chaos_event.display_name(),
                                                    ACCENT_GOLD,
                                                    BG_PANEL,
                                                    BORDER_SUBTLE,
                                                    10.0,
                                                );
                                            }
                                            if (is_solo || snap.mode == GameMode::RaceSurvival)
                                                && snap.wave_timer > 1.8
                                                && !is_paused
                                            {
                                                ui.with_layout(
                                                    Layout::right_to_left(Align::Center),
                                                    |ui| {
                                                        if tactical_button(
                                                            ui,
                                                            "Волна",
                                                            ACCENT_BLUE,
                                                            Vec2::new(82.0, 21.0),
                                                            true,
                                                            Some(UiIcon::FastForward),
                                                            None,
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
                                        ui.add_space(2.0);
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
                                            tactical_progress_bar(
                                                ui,
                                                &format!("Волна: {:.0}с", snap.wave_timer.max(0.0)),
                                                w_frac,
                                                Color32::from_rgb(206, 134, 42),
                                                (mid_w * 0.44).max(105.0),
                                                17.0,
                                            );
                                            tactical_progress_bar(
                                                ui,
                                                &format!("Доход: {:.0}с", snap.income_timer.max(0.0)),
                                                i_frac,
                                                Color32::from_rgb(54, 162, 108),
                                                (mid_w * 0.44).max(105.0),
                                                17.0,
                                            );
                                        });
                                    });
                                });
                        },
                    );

                    // 3. Target / Opponent Card
                    ui.allocate_ui_with_layout(
                        Vec2::new(card_w, 50.0),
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

                    // 4. Right Tool Bar with Vector Icons
                    ui.allocate_ui_with_layout(
                        Vec2::new(btns_w, 50.0),
                        Layout::right_to_left(Align::Center),
                        |ui| {
                            ui.spacing_mut().item_spacing.x = 5.0;
                            if tactical_button(
                                ui,
                                "Выход",
                                ACCENT_RED,
                                Vec2::new(72.0, 34.0),
                                true,
                                Some(UiIcon::Exit),
                                None,
                            )
                            .clicked()
                            {
                                exit_to_menu = true;
                            }
                            if tactical_button(
                                ui,
                                if is_paused { "Игр." } else { "Пауза" },
                                if is_paused { ACCENT_GREEN } else { ACCENT_SLATE },
                                Vec2::new(76.0, 34.0),
                                true,
                                Some(if is_paused { UiIcon::Play } else { UiIcon::Pause }),
                                None,
                            )
                            .on_hover_text("Пауза / Продолжить [P или Esc]")
                            .clicked()
                            {
                                toggle_pause = true;
                            }
                            if tactical_button(
                                ui,
                                "Справка",
                                ACCENT_BLUE,
                                Vec2::new(78.0, 34.0),
                                true,
                                Some(UiIcon::Help),
                                None,
                            )
                            .on_hover_text("Башни, юниты, навыки и клавиши")
                            .clicked()
                            {
                                self.show_help = !self.show_help;
                            }
                            let next_r_cost = research_node_cost(me.research_tier + 1, snap.mode);
                            let can_research_now =
                                next_r_cost.map_or(false, |c| me.gold >= c) && !is_paused;
                            let r_accent = if self.show_research {
                                ACCENT_BLUE
                            } else if can_research_now {
                                ACCENT_GREEN
                            } else {
                                ACCENT_SLATE
                            };
                            if tactical_button(
                                ui,
                                &format!("Древо {}/6", me.research_tier),
                                r_accent,
                                Vec2::new(96.0, 34.0),
                                true,
                                Some(UiIcon::Tech),
                                None,
                            )
                            .on_hover_text(
                                "Древо исследований [B]\nОткрывайте башни [2]–[6] и повышайте максимальный уровень улучшений!",
                            )
                            .clicked()
                            {
                                self.show_research = !self.show_research;
                            }
                            if is_solo {
                                let spd_lbl = if solo_speed > 2.5 {
                                    "3x"
                                } else if solo_speed > 1.5 {
                                    "2x"
                                } else {
                                    "1x"
                                };
                                if tactical_button(
                                    ui,
                                    spd_lbl,
                                    if solo_speed > 1.5 { ACCENT_GOLD } else { ACCENT_SLATE },
                                    Vec2::new(50.0, 34.0),
                                    true,
                                    Some(UiIcon::FastForward),
                                    None,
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

        // BOTTOM COMMAND DOCK (Balanced 3-Zone Strategy Panel, Zero Right-Edge Clipping!)
        egui::TopBottomPanel::bottom("hud_bottom")
            .frame(
                egui::Frame::none()
                    .fill(BG_PANEL)
                    .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                    .inner_margin(egui::Margin::symmetric(10.0, 8.0)),
            )
            .show(ctx, |ui| {
                let my_gold = snap.players[local_player.index()].gold;
                let dock_w = ui.available_width();
                // Строгий математический расчёт ширин (2 разделителя + 4 отступа = 32px)
                let col_overhead = 32.0;
                let usable_w = (dock_w - col_overhead).max(760.0);
                let left_w = (usable_w * 0.335).floor();
                let right_w = if snap.mode == GameMode::RaceSurvival {
                    (usable_w * 0.23).floor()
                } else {
                    (usable_w * 0.375).floor()
                };
                let mid_w = (usable_w - left_w - right_w).max(220.0);

                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;

                    // ZONE 1: BUILD TOWERS (6 towers in 2x3 grid + Research Tree button [B])
                    ui.allocate_ui_with_layout(
                        Vec2::new(left_w, 162.0),
                        Layout::top_down(Align::LEFT),
                        |ui| {
                            ui.set_max_width(left_w);
                            let owned_count = snap.towers.iter().filter(|t| t.owner == local_player).count();
                            let cur_w = snap.wave.max(1);
                            let is_chaos = snap.mode == GameMode::ChaosRandom;
                            let chaos_cost = TowerKind::chaos_roll_cost(owned_count, cur_w);
                            let next_r_cost = research_node_cost(me_r_tier + 1, snap.mode);
                            let can_res = next_r_cost.map_or(false, |c| my_gold >= c) && !is_paused;

                            ui.horizontal(|ui| {
                                draw_section_title(
                                    ui,
                                    &if is_chaos {
                                        format!("РУЛЕТКА [1–6] ({}з.)", chaos_cost)
                                    } else {
                                        "БАШНИ [1–6]".to_string()
                                    },
                                    if is_chaos { ACCENT_RED } else { ACCENT_BLUE },
                                    11.5,
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    let btn_lbl = if let Some(rc) = next_r_cost {
                                        format!("Древо {}/6 ({}з.)", me_r_tier, rc)
                                    } else {
                                        format!("Древо {}/6 (Макс.)", me_r_tier)
                                    };
                                    if tactical_button(
                                        ui,
                                        &btn_lbl,
                                        if can_res { ACCENT_GREEN } else { ACCENT_BLUE },
                                        Vec2::new(152.0, 22.0),
                                        true,
                                        Some(UiIcon::Tech),
                                        Some("B"),
                                    )
                                    .on_hover_text("Открыть Древо исследований [B]")
                                    .clicked()
                                    {
                                        self.show_research = !self.show_research;
                                    }
                                });
                            });
                            ui.add_space(4.0);
                            let gap_x = 5.0_f32;
                            let card_outer_w = ((left_w - gap_x * 2.0) / 3.0).floor().max(84.0);
                            // Frame inner_margin (4*2=8) + stroke (2) = 10px
                            let card_inner_w = (card_outer_w - 10.0).max(74.0);
                            for row in TowerKind::ALL.chunks(3) {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = gap_x;
                                    for &kind in row {
                                        let locked = !is_chaos && !kind.is_unlocked_at(me_r_tier);
                                        let cost = if is_chaos {
                                            chaos_cost
                                        } else {
                                            kind.dynamic_build_cost(owned_count, cur_w)
                                        };
                                        let selected = !locked
                                            && (self.selected_build == Some(kind)
                                                || self.dragging_build == Some(kind));
                                        let can_afford = !locked && my_gold >= cost;
                                        let tcol = pal.tower_colors[kind.index()];
                                        let st = kind.stats(1);
                                        let req_tier = kind.required_research_tier();

                                        let frame_fill = if locked {
                                            Color32::from_rgb(24, 29, 38)
                                        } else if selected {
                                            Color32::from_rgb(44, 62, 90)
                                        } else {
                                            Color32::from_rgb(35, 43, 57)
                                        };
                                        let frame_stroke = if locked {
                                            Stroke::new(1.0_f32, Color32::from_rgb(52, 60, 74))
                                        } else if selected {
                                            Stroke::new(1.8_f32, tcol)
                                        } else {
                                            Stroke::new(1.0_f32, BORDER_SUBTLE)
                                        };

                                        let hover_txt = if locked {
                                            format!(
                                                "{} ({}) — ЗАКРЫТО\nОткройте Тир {} в Древе исследований [B]!\nБазовая цена: {} зол. | Урон: {:.0} | Дальность: {:.1}",
                                                snap.theme.tower_name(kind),
                                                kind.role_tag(),
                                                req_tier,
                                                cost,
                                                st.damage,
                                                st.range
                                            )
                                        } else if is_chaos {
                                            format!(
                                                "Хаос-рулетка — {} золота\nПостроит СЛУЧАЙНЫЙ тип башни (включая Теслу/Яд) с шансом на Ур.2 (23%) или Ур.3 (9%)!",
                                                cost
                                            )
                                        } else {
                                            let trait_line = if st.chain_targets > 0 {
                                                format!("\n• Цепь до {} целей (+35% по щитам)", st.chain_targets)
                                            } else if st.poison_dps > 0.0 {
                                                format!(
                                                    "\n• Яд {:.0}/с + срез {:.0}% брони",
                                                    st.poison_dps,
                                                    st.armor_shred * 100.0
                                                )
                                            } else if st.slow_factor < 0.99 {
                                                format!("\n• Замедляет на {:.0}%", (1.0 - st.slow_factor) * 100.0)
                                            } else if st.splash_radius > 0.0 {
                                                format!("\n• Взрыв радиусом {:.1}", st.splash_radius)
                                            } else if st.armor_pierce {
                                                "\n• Полное пробитие брони".to_string()
                                            } else {
                                                String::new()
                                            };
                                            format!(
                                                "{} ({})\nЦена: {} золота\nУрон: {:.0} | Интервал: {:.2}с | Дальность: {:.1}{}\nПеретащите на карту или выберите кликом!",
                                                snap.theme.tower_name(kind),
                                                kind.role_tag(),
                                                cost,
                                                st.damage,
                                                st.fire_interval,
                                                st.range,
                                                trait_line
                                            )
                                        };

                                        let card_resp = egui::Frame::none()
                                            .fill(frame_fill)
                                            .stroke(frame_stroke)
                                            .rounding(6.0)
                                            .inner_margin(egui::Margin::symmetric(4.0, 4.0))
                                            .show(ui, |ui| {
                                                ui.set_min_size(Vec2::new(card_inner_w, 55.0));
                                                ui.set_max_size(Vec2::new(card_inner_w, 55.0));
                                                ui.vertical(|ui| {
                                                    ui.horizontal(|ui| {
                                                        let (kc_r, _) = ui.allocate_exact_size(Vec2::new(20.0, 16.0), egui::Sense::hover());
                                                        draw_keycap(
                                                            ui.painter(),
                                                            kc_r.center(),
                                                            kind.hotkey(),
                                                            if locked { TEXT_MUTED } else { tcol },
                                                        );
                                                        let title_lbl = if is_chaos {
                                                            "Случайная"
                                                        } else {
                                                            snap.theme.tower_name(kind)
                                                        };
                                                        ui.add(
                                                            egui::Label::new(
                                                                RichText::new(title_lbl)
                                                                    .size(10.5)
                                                                    .strong()
                                                                    .color(if locked {
                                                                        TEXT_MUTED
                                                                    } else if can_afford {
                                                                        TEXT_PRIMARY
                                                                    } else {
                                                                        TEXT_SECONDARY
                                                                    }),
                                                            )
                                                            .truncate(true),
                                                        );
                                                    });
                                                    ui.add_space(2.0);
                                                    ui.horizontal(|ui| {
                                                        let tint = if locked {
                                                            Color32::from_rgba_unmultiplied(120, 130, 150, 90)
                                                        } else if can_afford {
                                                            Color32::WHITE
                                                        } else {
                                                            Color32::from_rgba_unmultiplied(180, 180, 180, 135)
                                                        };
                                                        ui.add(
                                                            egui::Image::new(self.assets.tower_icon(snap.theme, kind))
                                                                .fit_to_exact_size(Vec2::splat(30.0))
                                                                .tint(tint),
                                                        );
                                                        ui.vertical(|ui| {
                                                            ui.add(
                                                                egui::Label::new(
                                                                    RichText::new(kind.role_tag())
                                                                        .size(9.5)
                                                                        .color(TEXT_SECONDARY),
                                                                )
                                                                .truncate(true),
                                                            );
                                                            if locked {
                                                                ui.horizontal(|ui| {
                                                                    ui.spacing_mut().item_spacing.x = 3.0;
                                                                    ui_vector_icon(ui, 11.0, UiIcon::Lock, ACCENT_GOLD);
                                                                    ui.label(
                                                                        RichText::new(format!("Тир {}", req_tier))
                                                                            .size(10.5)
                                                                            .strong()
                                                                            .color(ACCENT_GOLD),
                                                                    );
                                                                });
                                                            } else {
                                                                let cost_lbl = format!("{} зол.", cost);
                                                                ui.label(
                                                                    RichText::new(cost_lbl)
                                                                        .size(11.0)
                                                                        .strong()
                                                                        .color(if can_afford {
                                                                            pal.gold_color
                                                                        } else {
                                                                            ACCENT_RED
                                                                        }),
                                                                );
                                                            }
                                                        });
                                                    });
                                                });
                                            })
                                            .response
                                            .interact(egui::Sense::click_and_drag())
                                            .on_hover_text(hover_txt);

                                        if locked {
                                            if card_resp.clicked() {
                                                self.show_research = true;
                                            }
                                        } else if card_resp.drag_started() {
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
                                ui.add_space(4.0);
                            }
                        },
                    );

                    ui.separator();

                    // ZONE 2: INSPECTOR / WAVE SUMMARY + ABILITIES [Z/C/V] + ECONOMY [G/H]
                    ui.allocate_ui_with_layout(
                        Vec2::new(mid_w, 162.0),
                        Layout::top_down(Align::LEFT),
                        |ui| {
                            ui.set_max_width(mid_w);
                            let sel_tower = self.selected_tower_id.and_then(|id| {
                                snap.towers
                                    .iter()
                                    .find(|t| t.id == id && t.owner == local_player)
                            });
                            if let Some(t) = sel_tower {
                                let st = t.kind.stats(t.level);
                                let eff_dmg = st.damage * research_damage_mult(me_r_tier);
                                let eff_iv = st.fire_interval / research_speed_mult(me_r_tier);
                                let eff_rng = st.range * research_range_mult(me_r_tier);
                                egui::Frame::none()
                                    .fill(BG_INSET)
                                    .stroke(Stroke::new(1.2_f32, pal.tower_colors[t.kind.index()]))
                                    .rounding(6.0)
                                    .inner_margin(egui::Margin::symmetric(8.0, 5.0))
                                    .show(ui, |ui| {
                                        ui.set_min_size(Vec2::new(mid_w - 18.0, 74.0));
                                        ui.horizontal(|ui| {
                                            ui.add(
                                                egui::Image::new(self.assets.tower_icon(snap.theme, t.kind))
                                                    .fit_to_exact_size(Vec2::splat(46.0)),
                                            );
                                            ui.add_space(6.0);
                                            ui.vertical(|ui| {
                                                ui.horizontal(|ui| {
                                                    ui.label(
                                                        RichText::new(snap.theme.tower_name(t.kind))
                                                            .size(13.0)
                                                            .strong()
                                                            .color(TEXT_PRIMARY),
                                                    );
                                                    draw_pill_badge(
                                                        ui,
                                                        &format!("Ур.{}/{}", t.level, max_allowed_lv),
                                                        ACCENT_GOLD,
                                                        BG_PANEL,
                                                        BORDER_SUBTLE,
                                                        10.0,
                                                    );
                                                    ui.label(
                                                        RichText::new(format!("Уб.: {}", t.kills))
                                                            .size(11.0)
                                                            .color(TEXT_SECONDARY),
                                                    );
                                                });
                                                ui.label(
                                                    RichText::new(format!(
                                                        "Урон: {:.0} | Скор.: {:.2}с | Дальн.: {:.1} | Цель: {}",
                                                        eff_dmg,
                                                        eff_iv,
                                                        eff_rng,
                                                        t.priority.display_name()
                                                    ))
                                                    .size(11.0)
                                                    .color(TEXT_SECONDARY),
                                                );
                                                ui.add_space(3.0);
                                                ui.horizontal(|ui| {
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
                                                                &format!("Откр. Тир {}", req_t),
                                                                ACCENT_GOLD,
                                                                Vec2::new(124.0, 24.0),
                                                                true,
                                                                Some(UiIcon::Lock),
                                                                Some("B"),
                                                            )
                                                            .on_hover_text(format!(
                                                                "Улучшение до Ур.{} требует Тир {} в Древе исследований [B]",
                                                                t.level + 1,
                                                                req_t
                                                            ))
                                                            .clicked()
                                                            {
                                                                self.show_research = true;
                                                            }
                                                        } else if tactical_button(
                                                            ui,
                                                            &format!("Улучш. ({})", up_cost),
                                                            ACCENT_GREEN,
                                                            Vec2::new(124.0, 24.0),
                                                            my_gold >= up_cost,
                                                            Some(UiIcon::ArrowUp),
                                                            Some("U"),
                                                        )
                                                        .clicked()
                                                        {
                                                            pending_actions.push(PlayerAction::UpgradeTower {
                                                                tower_id: t.id,
                                                            });
                                                        }
                                                    } else {
                                                        draw_pill_badge(
                                                            ui,
                                                            "МАКС. УР. 5",
                                                            ACCENT_GOLD,
                                                            BG_PANEL,
                                                            ACCENT_GOLD,
                                                            10.5,
                                                        );
                                                    }
                                                    if tactical_button(
                                                        ui,
                                                        "Цель",
                                                        ACCENT_BLUE,
                                                        Vec2::new(74.0, 24.0),
                                                        true,
                                                        Some(UiIcon::Crosshair),
                                                        Some("T"),
                                                    )
                                                    .clicked()
                                                    {
                                                        pending_actions.push(PlayerAction::SetTargeting {
                                                            tower_id: t.id,
                                                            priority: t.priority.next(),
                                                        });
                                                    }
                                                    let refund = (t.invested_gold * 70) / 100;
                                                    if tactical_button(
                                                        ui,
                                                        &format!("+{}", refund),
                                                        ACCENT_RED,
                                                        Vec2::new(76.0, 24.0),
                                                        true,
                                                        Some(UiIcon::Coin),
                                                        Some("X"),
                                                    )
                                                    .on_hover_text("Продать башню (возврат 70%) [X]")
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
                                    .fill(BG_INSET)
                                    .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                                    .rounding(6.0)
                                    .inner_margin(egui::Margin::symmetric(8.0, 5.0))
                                    .show(ui, |ui| {
                                        ui.set_min_size(Vec2::new(mid_w - 18.0, 74.0));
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
                                            draw_section_title(ui, "СВОДКА БОЯ", ACCENT_BLUE, 11.5);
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
                                                        .color(TEXT_SECONDARY),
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
                                                    "След. волна #{}  (HP x{:.2} • +{} брон.):",
                                                    next_w,
                                                    next_hp_mult,
                                                    next_armor.round() as i32
                                                ))
                                                .size(11.5)
                                                .strong()
                                                .color(if next_w % 10 == 0 {
                                                    ACCENT_GOLD
                                                } else {
                                                    TEXT_PRIMARY
                                                }),
                                            );
                                            let preview_kinds = if next_w % 5 == 0 {
                                                vec![
                                                    UnitKind::Soldier,
                                                    UnitKind::Healer,
                                                    UnitKind::Specter,
                                                    UnitKind::Boss,
                                                ]
                                            } else if next_w >= 4 {
                                                vec![
                                                    UnitKind::Runner,
                                                    UnitKind::Tank,
                                                    UnitKind::Healer,
                                                    UnitKind::Specter,
                                                ]
                                            } else if next_w >= 2 {
                                                vec![UnitKind::Scout, UnitKind::Soldier, UnitKind::Runner]
                                            } else {
                                                vec![UnitKind::Scout]
                                            };
                                            for uk in preview_kinds {
                                                ui.add(
                                                    egui::Image::new(self.assets.unit_sprite(snap.theme, uk))
                                                        .fit_to_exact_size(Vec2::splat(22.0)),
                                                );
                                            }
                                        });

                                        if let Some((msg, _)) = &self.toast_msg {
                                            ui.label(
                                                RichText::new(msg)
                                                    .size(11.5)
                                                    .strong()
                                                    .color(ACCENT_RED),
                                            );
                                        } else {
                                            ui.label(
                                                RichText::new(format!(
                                                    "Технологии [B]: Тир {}/6 (макс. Ур.{})  •  Клик по башне — улучшения",
                                                    me_r_tier, max_allowed_lv
                                                ))
                                                .size(10.5)
                                                .color(TEXT_SECONDARY),
                                            );
                                        }
                                    });
                            }

                            ui.add_space(4.0);
                            // Навыки командира [Z] [C] [V]
                            let me_st = &snap.players[local_player.index()];
                            let cur_w = snap.wave.max(1);
                            let ab_w = ((mid_w - 10.0) / 3.0).floor().max(72.0);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 5.0;
                                for ab in AbilityKind::ALL {
                                    let cd = me_st.ability_cd[ab.index()];
                                    let cost = ab.cost(cur_w);
                                    let can_cast = cd <= 0.0 && my_gold >= cost && !is_paused;
                                    let (ab_col, icon) = match ab {
                                        AbilityKind::OrbitalStrike => (ACCENT_RED, UiIcon::Crosshair),
                                        AbilityKind::CryoStorm => (ACCENT_BLUE, UiIcon::Frost),
                                        AbilityKind::TowerOverdrive => (ACCENT_GOLD, UiIcon::Bolt),
                                    };
                                    let short_n = match ab {
                                        AbilityKind::OrbitalStrike => "Удар",
                                        AbilityKind::CryoStorm => "Крио",
                                        AbilityKind::TowerOverdrive => "Форсаж",
                                    };
                                    let lbl = if cd > 0.0 {
                                        format!("КД {:.0}с", cd.ceil())
                                    } else {
                                        format!("{} ({})", short_n, cost)
                                    };
                                    if tactical_button(
                                        ui,
                                        &lbl,
                                        ab_col,
                                        Vec2::new(ab_w, 27.0),
                                        can_cast,
                                        Some(icon),
                                        Some(ab.hotkey()),
                                    )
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
                            // Инвестиции и Ремонт Цитадели [G] [H]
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
                            let half_w = ((mid_w - 5.0) / 2.0).floor().max(106.0);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 5.0;
                                if tactical_button(
                                    ui,
                                    &format!("+5 доход ({}з.)", econ_cost),
                                    ACCENT_GREEN,
                                    Vec2::new(half_w, 26.0),
                                    can_econ,
                                    Some(UiIcon::TrendUp),
                                    Some("G"),
                                )
                                .on_hover_text(format!(
                                    "Инвестиция в экономику [G]\nНавсегда повышает доход на +5 зол./6с.\nУровень инвестиций: {}",
                                    me_st.econ_level
                                ))
                                .clicked()
                                {
                                    pending_actions.push(PlayerAction::UpgradeEconomy);
                                }

                                let rep_lbl = if me_st.repair_cd > 0.0 {
                                    format!("КД ({:.0}с)", me_st.repair_cd.ceil())
                                } else if me_st.hp >= rep_cap {
                                    "Щит макс.".to_string()
                                } else {
                                    format!("+{} HP ({}з.)", rep_gain, rep_cost)
                                };
                                if tactical_button(
                                    ui,
                                    &rep_lbl,
                                    ACCENT_BLUE,
                                    Vec2::new(half_w, 26.0),
                                    can_repair,
                                    Some(UiIcon::Shield),
                                    Some("H"),
                                )
                                .on_hover_text(format!(
                                    "Ремонт и укрепление Цитадели [H]\nВосстанавливает +{} HP (до {} макс. с щитом). КД 22с.",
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

                    // ZONE 3: SEND UNITS (8 cards in 2x4 grid [Q-R / A-F] — exact fit, zero overflow!)
                    ui.allocate_ui_with_layout(
                        Vec2::new(right_w, 162.0),
                        Layout::top_down(Align::LEFT),
                        |ui| {
                            ui.set_max_width(right_w);
                            if snap.mode == GameMode::RaceSurvival {
                                draw_section_title(ui, "РЕЖИМ ВЫЖИВАНИЯ", ACCENT_GREEN, 11.5);
                                ui.add_space(6.0);
                                egui::Frame::none()
                                    .fill(BG_INSET)
                                    .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                                    .rounding(6.0)
                                    .inner_margin(10.0)
                                    .show(ui, |ui| {
                                        ui.set_min_size(Vec2::new(right_w - 22.0, 108.0));
                                        ui.label(
                                            RichText::new("Совместная оборона от общих волн!")
                                                .size(12.5)
                                                .strong()
                                                .color(TEXT_PRIMARY),
                                        );
                                        ui.add_space(4.0);
                                        ui.label(
                                            RichText::new("Открывайте новые башни и Ур.2–5 в Древе [B]: Крио [2] тормозит врагов, Тесла [4] пробивает щиты, Яд [6] сжигает броню.")
                                                .size(11.5)
                                                .color(TEXT_SECONDARY),
                                        );
                                    });
                            } else {
                                ui.horizontal(|ui| {
                                    draw_section_title(
                                        ui,
                                        if snap.mode == GameMode::TugOfWar {
                                            "ОТРЯДЫ [Q–F]"
                                        } else {
                                            "ОТПРАВКА ВРАГОВ [Q–F]"
                                        },
                                        ACCENT_RED,
                                        11.5,
                                    );
                                    if snap.mode == GameMode::TugOfWar {
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            ui.selectable_value(&mut self.selected_lane, 1, "Низ");
                                            ui.selectable_value(&mut self.selected_lane, 0, "Верх");
                                        });
                                    } else if snap.players.len() > 2 {
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            for p in snap.players.iter().rev() {
                                                if p.id != local_player && !p.eliminated {
                                                    let is_t = self.target_opponent == Some(p.id);
                                                    let lbl = RichText::new(format!("{}", p.id.0 + 1))
                                                        .size(10.5)
                                                        .strong()
                                                        .color(if is_t { ACCENT_GOLD } else { p.id.color() });
                                                    if ui
                                                        .selectable_label(is_t, lbl)
                                                        .on_hover_text(format!(
                                                            "Выбрать цель: {} (HP {}/{})",
                                                            p.name, p.hp, p.max_hp
                                                        ))
                                                        .clicked()
                                                    {
                                                        self.target_opponent = Some(p.id);
                                                    }
                                                }
                                            }
                                            if let Some(tid) = self.target_opponent {
                                                if let Some(tp) = snap.players.get(tid.index()) {
                                                    ui.label(
                                                        RichText::new(format!("Цель: {}", tp.name))
                                                            .size(10.5)
                                                            .strong()
                                                            .color(ACCENT_GOLD),
                                                    );
                                                }
                                            }
                                        });
                                    }
                                });
                                ui.add_space(4.0);
                                let gap_x = 4.0_f32;
                                let card_outer_w = ((right_w - gap_x * 3.0) / 4.0).floor().max(64.0);
                                // Frame inner_margin (4*2=8) + stroke (2) = 10px
                                let card_inner_w = (card_outer_w - 10.0).max(54.0);
                                let cur_w = snap.wave.max(1);
                                for row in UnitKind::ALL.chunks(4) {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = gap_x;
                                        for &kind in row {
                                            let cost = kind.dynamic_send_cost(cur_w);
                                            let inc = kind.dynamic_income_bonus(cur_w);
                                            let can_afford = my_gold >= cost;
                                            let st = kind.base_stats();
                                            let special = match kind {
                                                UnitKind::Swarm => "\n• Отряд x3 юнита",
                                                UnitKind::Runner => "\n• Отряд x2 сверхбыстрых бегуна",
                                                UnitKind::Healer => "\n• Лечит союзников рядом (+8% HP каждые 2.5с)",
                                                UnitKind::Specter => "\n• Энергощит: -40% от замедления, броня 10 (уязвим к Тесле +35%)",
                                                UnitKind::Boss => "\n• Босс: огромный запас HP и урон цитадели",
                                                _ => "",
                                            };
                                            let card_resp = egui::Frame::none()
                                                .fill(if can_afford {
                                                    Color32::from_rgb(41, 38, 49)
                                                } else {
                                                    Color32::from_rgb(25, 29, 38)
                                                })
                                                .stroke(Stroke::new(
                                                    1.0_f32,
                                                    if can_afford {
                                                        Color32::from_rgb(108, 82, 92)
                                                    } else {
                                                        Color32::from_rgb(52, 58, 70)
                                                    },
                                                ))
                                                .rounding(6.0)
                                                .inner_margin(egui::Margin::symmetric(4.0, 4.0))
                                                .show(ui, |ui| {
                                                    ui.set_min_size(Vec2::new(card_inner_w, 55.0));
                                                    ui.set_max_size(Vec2::new(card_inner_w, 55.0));
                                                    ui.vertical(|ui| {
                                                        ui.horizontal(|ui| {
                                                            let (kc_r, _) = ui.allocate_exact_size(Vec2::new(20.0, 15.0), egui::Sense::hover());
                                                            draw_keycap(
                                                                ui.painter(),
                                                                kc_r.center(),
                                                                kind.hotkey(),
                                                                if can_afford { ACCENT_RED } else { TEXT_MUTED },
                                                            );
                                                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                                ui.label(
                                                                    RichText::new(format!("+{}", inc))
                                                                        .size(10.5)
                                                                        .strong()
                                                                        .color(ACCENT_GREEN),
                                                                );
                                                            });
                                                        });
                                                        ui.add_space(2.0);
                                                        ui.horizontal(|ui| {
                                                            let tint = if can_afford {
                                                                Color32::WHITE
                                                            } else {
                                                                Color32::from_rgba_unmultiplied(180, 180, 180, 125)
                                                            };
                                                            ui.add(
                                                                egui::Image::new(self.assets.unit_sprite(snap.theme, kind))
                                                                    .fit_to_exact_size(Vec2::splat(26.0))
                                                                    .tint(tint),
                                                            );
                                                            ui.vertical(|ui| {
                                                                ui.add(
                                                                    egui::Label::new(
                                                                        RichText::new(snap.theme.unit_name(kind))
                                                                            .size(9.5)
                                                                            .strong()
                                                                            .color(if can_afford {
                                                                                TEXT_PRIMARY
                                                                            } else {
                                                                                TEXT_SECONDARY
                                                                            }),
                                                                    )
                                                                    .truncate(true),
                                                                );
                                                                ui.label(
                                                                    RichText::new(format!("{} зол.", cost))
                                                                        .size(10.5)
                                                                        .strong()
                                                                        .color(if can_afford {
                                                                            pal.gold_color
                                                                        } else {
                                                                            ACCENT_RED
                                                                        }),
                                                                );
                                                            });
                                                        });
                                                    });
                                                })
                                                .response
                                                .interact(egui::Sense::click())
                                                .on_hover_text(format!(
                                                    "{}\nЦена: {} | Доход: +{}/6с\nHP: {:.0} | Скорость: {:.1} | Броня: {:.0}{}",
                                                    snap.theme.unit_name(kind),
                                                    cost,
                                                    inc,
                                                    st.max_hp,
                                                    st.speed,
                                                    st.armor,
                                                    special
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
                                    ui.add_space(4.0);
                                }
                            }
                        },
                    );
                });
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
            let you_won = winner == local_player;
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
                                "Победитель: {}  •  Время: {:.0}с  •  Волна: {}",
                                snap.players[winner.index()].name,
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
                                        ui.label(if p.id == winner {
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
                ui.set_min_width(776.0);
                draw_section_title(
                    ui,
                    &format!("БАШНИ СТИЛЯ «{}» (ОТКРЫВАЮТСЯ В ДРЕВЕ [B]):", active_theme.display_name()),
                    ACCENT_BLUE,
                    13.5,
                );
                ui.add_space(5.0);
                ui.horizontal(|ui| {
                    for kind in TowerKind::ALL {
                        egui::Frame::none()
                            .fill(BG_INSET)
                            .stroke(Stroke::new(1.0_f32, pal.tower_colors[kind.index()]))
                            .rounding(6.0)
                            .inner_margin(6.0)
                            .show(ui, |ui| {
                                ui.set_min_width(114.0);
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
        self.show_help = open;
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

fn draw_player_hud_card(
    ui: &mut egui::Ui,
    p: &crate::model::PlayerState,
    accent: Color32,
    gold_color: Color32,
    is_local: bool,
    is_target: bool,
    _ui_time: f32,
) {
    let frame_col = if is_target { ACCENT_GOLD } else { accent };
    let border_col = if is_local || is_target {
        Color32::from_rgba_unmultiplied(frame_col.r(), frame_col.g(), frame_col.b(), 200)
    } else {
        BORDER_SUBTLE
    };
    let res = egui::Frame::none()
        .fill(BG_INSET)
        .stroke(Stroke::new(
            if is_local || is_target { 1.5_f32 } else { 1.0_f32 },
            border_col,
        ))
        .rounding(6.0)
        .inner_margin(egui::Margin::symmetric(8.0, 4.0))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    let title = if is_local {
                        format!("ВЫ: {}", p.name)
                    } else if is_target {
                        format!("ЦЕЛЬ: {}", p.name)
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
                    tactical_progress_bar(
                        ui,
                        &format!("HP {}/{}", p.hp, p.max_hp),
                        frac,
                        accent,
                        114.0,
                        15.0,
                    );
                });
                ui.add_space(6.0);
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        ui_vector_icon(ui, 13.0, UiIcon::Coin, gold_color);
                        ui.add(
                            egui::Label::new(
                                RichText::new(format_gold(p.gold))
                                    .size(13.0)
                                    .strong()
                                    .color(gold_color),
                            )
                            .wrap(false),
                        );
                    });
                    ui.add(
                        egui::Label::new(
                            RichText::new(format!("+{}/6с", p.income))
                                .size(11.0)
                                .strong()
                                .color(ACCENT_GREEN),
                        )
                        .wrap(false),
                    );
                });
            });
        });
    let _ = res;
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
