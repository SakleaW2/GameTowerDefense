use std::sync::mpsc;
use std::time::Duration;

use eframe::egui::{
    self, Align, Color32, FontData, FontDefinitions, FontFamily, Key, Layout, RichText, Stroke,
    Vec2,
};

use crate::assets::GameAssets;
use crate::bot::BotController;
use crate::model::{
    BotDifficulty, GameMode, MatchConfig, PlayerAction, PlayerId, SimSnapshot, TowerKind, UnitKind,
};
use crate::neon_ui::{
    draw_animated_neon_backdrop, draw_radar_scanner, neon_button, neon_card, NEON_AMBER,
    NEON_BLUE, NEON_CYAN, NEON_GREEN, NEON_MAGENTA, NEON_PURPLE,
};
use crate::net::{
    default_player_name, detect_local_ip, spawn_lan_scan, ClientNet, ClientNetEvent,
    DiscoveredLobby, DiscoveredLobbyEntry, HostNet, HostNetEvent, LobbyStateView, NetPacket,
    DEFAULT_TCP_PORT,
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
        bot: BotController,
        speed: f32,
    },
    LanHost {
        sim: GameSim,
        net: HostNet,
        lobby: LobbyStateView,
        snap_accum_ticks: u32,
    },
    LanGuest {
        net: ClientNet,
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
    draft_difficulty: BotDifficulty,
    draft_starting_gold: i32,

    // LAN Browser
    scan_rx: Option<mpsc::Receiver<Vec<DiscoveredLobbyEntry>>>,
    discovered_lobbies: Vec<DiscoveredLobbyEntry>,
    manual_ip: String,
    status_msg: Option<(String, bool)>, // (text, is_error)

    // Active Lobby (pre-match)
    host_net: Option<HostNet>,
    client_net: Option<ClientNet>,
    lobby_state: Option<LobbyStateView>,
    chat_input: String,

    // Active Match
    match_driver: Option<MatchDriver>,
    sim_accum: f32,
    ui_time: f32,
    selected_build: Option<TowerKind>,
    dragging_build: Option<TowerKind>,
    selected_tower_id: Option<u32>,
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
            draft_lobby_name: format!("Арена {}", default_name),
            draft_mode: GameMode::PvpSend,
            draft_theme: VisualTheme::SciFi,
            draft_difficulty: BotDifficulty::Medium,
            draft_starting_gold: 220,
            scan_rx: None,
            discovered_lobbies: Vec::new(),
            manual_ip: format!("{}:{}", local_ip, DEFAULT_TCP_PORT),
            status_msg: None,
            host_net: None,
            client_net: None,
            lobby_state: None,
            chat_input: String::new(),
            match_driver: None,
            sim_accum: 0.0,
            ui_time: 0.0,
            selected_build: None,
            dragging_build: None,
            selected_tower_id: None,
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
        self.lobby_state = None;
        self.match_driver = None;
        self.show_help = false;
    }

    fn start_solo_match(&mut self) {
        self.cleanup_network();
        let p1 = if self.player_name.trim().is_empty() {
            "Игрок 1".to_string()
        } else {
            self.player_name.trim().to_string()
        };
        let cfg = MatchConfig {
            mode: self.draft_mode,
            theme: self.draft_theme,
            p1_name: p1,
            p2_name: format!("Бот ({})", self.draft_difficulty.display_name()),
            starting_gold: self.draft_starting_gold,
            starting_hp: 20,
        };
        let sim = GameSim::new(cfg);
        let bot = BotController::new(PlayerId::P2, self.draft_difficulty);
        self.match_driver = Some(MatchDriver::Solo {
            sim,
            bot,
            speed: 1.0,
        });
        self.sim_accum = 0.0;
        self.selected_build = None;
        self.dragging_build = None;
        self.selected_tower_id = None;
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
            player_count: 1,
            in_match: false,
        };
        match HostNet::start(banner) {
            Ok(net) => {
                self.lobby_state = Some(LobbyStateView {
                    lobby_name,
                    host_name,
                    guest_name: None,
                    host_ready: true,
                    guest_ready: false,
                    mode: self.draft_mode,
                    theme: self.draft_theme,
                    starting_gold: self.draft_starting_gold,
                    starting_hp: 20,
                    in_match: false,
                    chat: vec!["Лобби создано. Выберите режим и стиль!".to_string()],
                });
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

    fn sync_host_lobby_to_guest(&self) {
        if let (Some(net), Some(lobby)) = (&self.host_net, &self.lobby_state) {
            net.update_banner(DiscoveredLobby {
                lobby_name: lobby.lobby_name.clone(),
                host_name: lobby.host_name.clone(),
                tcp_port: net.tcp_port,
                mode: lobby.mode,
                theme: lobby.theme,
                player_count: if lobby.guest_name.is_some() { 2 } else { 1 },
                in_match: lobby.in_match,
            });
            net.send_to_guest(NetPacket::LobbyState(lobby.clone()));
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
        let p2_name = lobby
            .guest_name
            .clone()
            .unwrap_or_else(|| "Соперник".to_string());
        lobby.in_match = true;
        net.update_banner(DiscoveredLobby {
            lobby_name: lobby.lobby_name.clone(),
            host_name: lobby.host_name.clone(),
            tcp_port: net.tcp_port,
            mode: lobby.mode,
            theme: lobby.theme,
            player_count: 2,
            in_match: true,
        });

        let cfg = MatchConfig {
            mode: lobby.mode,
            theme: lobby.theme,
            p1_name: lobby.host_name.clone(),
            p2_name,
            starting_gold: lobby.starting_gold,
            starting_hp: lobby.starting_hp,
        };
        let sim = GameSim::new(cfg);
        let snap = sim.snapshot();
        net.send_to_guest(NetPacket::MatchStarted(snap));

        self.match_driver = Some(MatchDriver::LanHost {
            sim,
            net,
            lobby,
            snap_accum_ticks: 0,
        });
        self.sim_accum = 0.0;
        self.selected_build = None;
        self.dragging_build = None;
        self.selected_tower_id = None;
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
            if let Some(lobby) = &mut self.lobby_state {
                for ev in events {
                    match ev {
                        HostNetEvent::GuestJoined { name } => {
                            lobby.guest_name = Some(name.clone());
                            lobby.guest_ready = false;
                            lobby.chat.push(format!("+ {} подключился к лобби", name));
                            changed = true;
                        }
                        HostNetEvent::GuestLeft => {
                            if let Some(old) = lobby.guest_name.take() {
                                lobby.chat.push(format!("- {} вышел из лобби", old));
                            }
                            lobby.guest_ready = false;
                            changed = true;
                        }
                        HostNetEvent::Packet(pkt) => match pkt {
                            NetPacket::SetReady { ready } => {
                                lobby.guest_ready = ready;
                                changed = true;
                            }
                            NetPacket::Chat { text } => {
                                let gname = lobby
                                    .guest_name
                                    .clone()
                                    .unwrap_or_else(|| "Гость".to_string());
                                let clean = text.trim();
                                if !clean.is_empty() {
                                    lobby.chat.push(format!("{}: {}", gname, clean));
                                    if lobby.chat.len() > 40 {
                                        lobby.chat.remove(0);
                                    }
                                    changed = true;
                                }
                            }
                            _ => {}
                        },
                    }
                }
            }
            if changed {
                self.sync_host_lobby_to_guest();
            }
            ctx.request_repaint_after(Duration::from_millis(50));
        }

        // 3. Poll pre-match ClientNet
        if let Some(cnet) = &self.client_net {
            let events = cnet.poll_events();
            let mut move_to_guest_lobby = false;
            let mut start_guest_match: Option<SimSnapshot> = None;
            let mut disconnect_msg: Option<String> = None;

            for ev in events {
                match ev {
                    ClientNetEvent::Connected => {
                        self.status_msg = Some(("Подключено! Ожидание данных лобби...".to_string(), false));
                    }
                    ClientNetEvent::ConnectFailed(err) => {
                        disconnect_msg = Some(err);
                    }
                    ClientNetEvent::Disconnected(reason) => {
                        disconnect_msg = Some(reason);
                    }
                    ClientNetEvent::Packet(pkt) => match pkt {
                        NetPacket::LobbyState(st) | NetPacket::ReturnToLobby(st) => {
                            self.lobby_state = Some(st);
                            move_to_guest_lobby = true;
                        }
                        NetPacket::MatchStarted(snap) => {
                            start_guest_match = Some(snap);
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
            } else if let Some(snap) = start_guest_match {
                let net = self.client_net.take().unwrap();
                let lobby = self.lobby_state.take().unwrap_or(LobbyStateView {
                    lobby_name: "Лобби".to_string(),
                    host_name: snap.players[0].name.clone(),
                    guest_name: Some(snap.players[1].name.clone()),
                    host_ready: true,
                    guest_ready: true,
                    mode: snap.mode,
                    theme: snap.theme,
                    starting_gold: 220,
                    starting_hp: 20,
                    in_match: true,
                    chat: Vec::new(),
                });
                self.match_driver = Some(MatchDriver::LanGuest {
                    net,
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
        let mut return_host_to_lobby = false;
        let mut return_guest_to_lobby: Option<LobbyStateView> = None;
        let mut guest_disconnected: Option<String> = None;
        let mut toast_to_set: Option<String> = None;

        if let Some(driver) = &mut self.match_driver {
            match driver {
                MatchDriver::Solo { sim, bot, speed } => {
                    if sim.paused_by.is_none() {
                        let clamped = frame_dt.min(0.1) * *speed;
                        self.sim_accum += clamped;
                        while self.sim_accum >= FIXED_DT {
                            self.sim_accum -= FIXED_DT;
                            bot.update(sim, FIXED_DT);
                            sim.step(FIXED_DT);
                        }
                    }
                }
                MatchDriver::LanHost {
                    sim,
                    net,
                    lobby,
                    snap_accum_ticks,
                } => {
                    let mut force_snap = false;
                    for ev in net.poll_events() {
                        match ev {
                            HostNetEvent::GuestLeft => {
                                sim.paused_by = None;
                                if sim.winner.is_none() {
                                    sim.winner = Some(PlayerId::P1);
                                }
                                lobby.guest_name = None;
                                lobby.guest_ready = false;
                                toast_to_set = Some("Соперник отключился — победа засчитана!".to_string());
                                force_snap = true;
                            }
                            HostNetEvent::Packet(NetPacket::TogglePause) => {
                                let gname = lobby
                                    .guest_name
                                    .clone()
                                    .unwrap_or_else(|| "Соперник".to_string());
                                sim.toggle_pause(&gname);
                                force_snap = true;
                            }
                            HostNetEvent::Packet(NetPacket::Action(act)) => {
                                if let Err(reason) = sim.apply_action(PlayerId::P2, act) {
                                    net.send_to_guest(NetPacket::ActionRejected {
                                        reason: reason.to_string(),
                                    });
                                }
                            }
                            _ => {}
                        }
                    }

                    if sim.paused_by.is_none() {
                        let clamped = frame_dt.min(0.1);
                        self.sim_accum += clamped;
                        while self.sim_accum >= FIXED_DT {
                            self.sim_accum -= FIXED_DT;
                            sim.step(FIXED_DT);
                            *snap_accum_ticks += 1;
                            if *snap_accum_ticks >= 3 {
                                *snap_accum_ticks = 0;
                                force_snap = true;
                            }
                        }
                    }
                    if force_snap || (sim.winner.is_some() && *snap_accum_ticks > 0) {
                        *snap_accum_ticks = 0;
                        net.send_to_guest(NetPacket::Snapshot(sim.snapshot()));
                    }
                }
                MatchDriver::LanGuest {
                    net,
                    snapshot,
                    lobby,
                } => {
                    for ev in net.poll_events() {
                        match ev {
                            ClientNetEvent::Disconnected(reason) => {
                                guest_disconnected = Some(reason);
                            }
                            ClientNetEvent::Packet(pkt) => match pkt {
                                NetPacket::Snapshot(s) | NetPacket::MatchStarted(s) => {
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
            if let Some(MatchDriver::LanGuest { net, .. }) = self.match_driver.take() {
                self.client_net = Some(net);
                self.lobby_state = Some(st);
                self.screen = AppScreen::GuestLobby;
            }
        }

        let _ = &mut return_host_to_lobby;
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
                sim.toggle_pause(&lobby.host_name);
                net.send_to_guest(NetPacket::Snapshot(sim.snapshot()));
            }
            MatchDriver::LanGuest { net, .. } => {
                net.send(NetPacket::TogglePause);
            }
        }
    }

    fn return_host_match_to_lobby(&mut self) {
        if let Some(MatchDriver::LanHost { net, mut lobby, .. }) = self.match_driver.take() {
            lobby.in_match = false;
            lobby.guest_ready = false;
            net.update_banner(DiscoveredLobby {
                lobby_name: lobby.lobby_name.clone(),
                host_name: lobby.host_name.clone(),
                tcp_port: net.tcp_port,
                mode: lobby.mode,
                theme: lobby.theme,
                player_count: if lobby.guest_name.is_some() { 2 } else { 1 },
                in_match: false,
            });
            net.send_to_guest(NetPacket::ReturnToLobby(lobby.clone()));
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
                                                        RichText::new("3 режима • 3 стиля • Drag & Drop")
                                                            .size(12.0)
                                                            .color(NEON_CYAN),
                                                    );
                                                });
                                            });
                                            ui.label(
                                                RichText::new("BASTION CLASH 1v1")
                                                    .size(30.0)
                                                    .strong()
                                                    .color(Color32::WHITE),
                                            );
                                            ui.add_space(6.0);

                                            let img_w = (left_w - 40.0).min(640.0);
                                            let img_h = (img_w * 0.42).min(245.0);
                                            egui::Frame::none()
                                                .stroke(Stroke::new(1.5_f32, NEON_CYAN))
                                                .rounding(8.0)
                                                .show(ui, |ui| {
                                                    ui.add(
                                                        egui::Image::new(&self.assets.menu_banner)
                                                            .fit_to_exact_size(Vec2::new(img_w, img_h))
                                                            .rounding(8.0),
                                                    );
                                                });

                                            ui.add_space(12.0);
                                            let btn_w = (left_w - 40.0).max(300.0);

                                            if neon_button(
                                                ui,
                                                t,
                                                "▶   ИГРАТЬ 1 НА 1 ПРОТИВ ИИ",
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
                                                    "★  СОЗДАТЬ ЛОББИ (LAN)",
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
                                            ui.set_min_height(438.0);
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
                                    RichText::new("НАСТРОЙКА МАТЧА 1 НА 1 ПРОТИВ ИИ")
                                        .size(25.0)
                                        .strong()
                                        .color(NEON_CYAN),
                                );
                            });
                            ui.add_space(14.0);

                            self.ui_mode_and_theme_picker(ui, true);

                            ui.add_space(12.0);
                            neon_card(ui, t, NEON_CYAN, false, 14.0, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("Сложность ИИ:").size(14.5).strong());
                                    for diff in BotDifficulty::ALL {
                                        ui.selectable_value(
                                            &mut self.draft_difficulty,
                                            diff,
                                            diff.display_name(),
                                        );
                                    }
                                    ui.add_space(28.0);
                                    ui.label(RichText::new("Стартовое золото:").size(14.5).strong());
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
                                });
                            });

                            ui.add_space(16.0);
                            if neon_button(
                                ui,
                                t,
                                "▶   НАЧАТЬ БОЙ 1 НА 1",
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
                                                        let full = entry.info.player_count >= 2
                                                            || entry.info.in_match;
                                                        if neon_button(
                                                            ui,
                                                            t,
                                                            if full {
                                                                "Занято (2/2)"
                                                            } else {
                                                                "Войти (1/2)"
                                                            },
                                                            NEON_GREEN,
                                                            Vec2::new(135.0, 38.0),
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
        let mut kick_clicked = false;
        let mut settings_changed = false;
        let t = self.ui_time;

        let (ip_port, lobby_name_title) = match (&self.host_net, &self.lobby_state) {
            (Some(n), Some(l)) => (format!("{}:{}", n.local_ip, n.tcp_port), l.lobby_name.clone()),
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
                            ui.set_max_width(940.0);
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

                            // Mode & Visual Style Picker (after lobby launch!)
                            let lobby_snapshot_vals = self.lobby_state.as_ref().map(|l| {
                                (l.mode, l.theme, l.starting_gold, l.lobby_name.clone())
                            });
                            if let Some((prev_mode, prev_theme, prev_gold, mut edit_name)) =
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
                                self.ui_mode_and_theme_picker(ui, true);

                                if let Some(lobby) = &mut self.lobby_state {
                                    lobby.mode = self.draft_mode;
                                    lobby.theme = self.draft_theme;
                                    if lobby.mode != prev_mode || lobby.theme != prev_theme {
                                        settings_changed = true;
                                    }
                                }
                            }

                            ui.add_space(12.0);

                            let guest_present = self
                                .lobby_state
                                .as_ref()
                                .and_then(|l| l.guest_name.as_ref())
                                .is_some();
                            let guest_ready = self
                                .lobby_state
                                .as_ref()
                                .map(|l| l.guest_ready)
                                .unwrap_or(false);

                            ui.columns(2, |cols| {
                                neon_card(&mut cols[0], t, NEON_BLUE, false, 12.0, |ui| {
                                    ui.set_min_height(150.0);
                                    ui.label(RichText::new("Игроки (1 на 1)").size(16.0).strong());
                                    ui.separator();
                                    if let Some(lobby) = &self.lobby_state {
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new(format!("1. {} (Хост)", lobby.host_name))
                                                    .color(NEON_CYAN)
                                                    .strong(),
                                            );
                                            ui.label(RichText::new("[Готов]").color(NEON_GREEN));
                                        });
                                        ui.add_space(8.0);
                                        if let Some(g) = &lobby.guest_name {
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    RichText::new(format!("2. {} (Гость)", g))
                                                        .color(NEON_MAGENTA)
                                                        .strong(),
                                                );
                                                if lobby.guest_ready {
                                                    ui.label(RichText::new("[Готов]").color(NEON_GREEN));
                                                } else {
                                                    ui.label(RichText::new("[Выбирает...]").color(NEON_AMBER));
                                                }
                                                if ui.small_button("Кик").clicked() {
                                                    kick_clicked = true;
                                                }
                                            });
                                        } else {
                                            ui.label(
                                                RichText::new("2. Ожидание подключения второго игрока по LAN...")
                                                    .color(Color32::from_rgb(148, 163, 184)),
                                            );
                                        }
                                    }
                                });

                                neon_card(&mut cols[1], t, NEON_CYAN, false, 12.0, |ui| {
                                    ui.set_min_height(150.0);
                                    ui.label(RichText::new("Чат лобби").size(16.0).strong());
                                    ui.separator();
                                    egui::ScrollArea::vertical()
                                        .max_height(84.0)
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
                                                .hint_text("Сообщение сопернику..."),
                                        );
                                        let enter = resp.lost_focus()
                                            && ui.input(|i| i.key_pressed(Key::Enter));
                                        if (ui.button("Отпр.").clicked() || enter)
                                            && !self.chat_input.trim().is_empty()
                                        {
                                            if let Some(lobby) = &mut self.lobby_state {
                                                let msg = format!(
                                                    "{}: {}",
                                                    lobby.host_name,
                                                    self.chat_input.trim()
                                                );
                                                lobby.chat.push(msg);
                                                if lobby.chat.len() > 40 {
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
                            let btn_text = if !guest_present {
                                "Ожидание второго игрока..."
                            } else if !guest_ready {
                                "▶  ЗАПУСТИТЬ (соперник ещё не нажал Готов)"
                            } else {
                                "▶   ЗАПУСТИТЬ ИГРУ 1 НА 1"
                            };
                            if neon_button(
                                ui,
                                t,
                                btn_text,
                                NEON_GREEN,
                                Vec2::new(380.0, 48.0),
                                guest_present,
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
        if kick_clicked {
            if let Some(net) = &self.host_net {
                net.kick_guest();
            }
            if let Some(lobby) = &mut self.lobby_state {
                lobby.guest_name = None;
                lobby.guest_ready = false;
                lobby.chat.push("Гость отключён хостом.".to_string());
            }
            settings_changed = true;
        }
        if settings_changed {
            self.sync_host_lobby_to_guest();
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
                            ui.set_max_width(940.0);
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
                            self.ui_mode_and_theme_picker(ui, false);

                            ui.add_space(12.0);
                            ui.columns(2, |cols| {
                                neon_card(&mut cols[0], t, NEON_BLUE, false, 12.0, |ui| {
                                    ui.set_min_height(145.0);
                                    ui.label(RichText::new("Участники").size(16.0).strong());
                                    ui.separator();
                                    ui.label(
                                        RichText::new(format!("1. {} (Хост) — [Готов]", lobby.host_name))
                                            .color(NEON_CYAN),
                                    );
                                    ui.add_space(6.0);
                                    let g_name = lobby.guest_name.as_deref().unwrap_or("Вы");
                                    let ready_str = if lobby.guest_ready {
                                        "[ГОТОВ]"
                                    } else {
                                        "[Не готов]"
                                    };
                                    ui.label(
                                        RichText::new(format!("2. {} (Вы) — {}", g_name, ready_str))
                                            .color(NEON_MAGENTA)
                                            .strong(),
                                    );
                                    ui.add_space(6.0);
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
                                    ui.set_min_height(145.0);
                                    ui.label(RichText::new("Чат лобби").size(16.0).strong());
                                    ui.separator();
                                    egui::ScrollArea::vertical()
                                        .max_height(82.0)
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
                                                .hint_text("Написать хосту..."),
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
                            let next_ready = !lobby.guest_ready;
                            let btn_label = if lobby.guest_ready {
                                "✓  ВЫ ГОТОВЫ (ОЖИДАНИЕ ХОСТА)"
                            } else {
                                "▶   НАЖАТЬ «ГОТОВ»"
                            };
                            let btn_col = if lobby.guest_ready {
                                NEON_GREEN
                            } else {
                                NEON_CYAN
                            };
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
        // 1. Game Mode (all 3)
        neon_card(ui, t, NEON_CYAN, false, 12.0, |ui| {
            ui.label(RichText::new("Режим игры (1 на 1):").size(15.5).strong());
            ui.add_space(6.0);
            ui.columns(3, |cols| {
                for (idx, mode) in GameMode::ALL.iter().enumerate() {
                    let selected = self.draft_mode == *mode;
                    let fill = if selected {
                        Color32::from_rgb(12, 68, 108)
                    } else {
                        Color32::from_rgb(18, 26, 44)
                    };
                    let stroke = if selected {
                        Stroke::new(2.2_f32, NEON_CYAN)
                    } else {
                        Stroke::new(1.0_f32, Color32::from_rgb(45, 65, 96))
                    };
                    let resp = egui::Frame::none()
                        .fill(fill)
                        .stroke(stroke)
                        .rounding(8.0)
                        .inner_margin(10.0)
                        .show(&mut cols[idx], |ui| {
                            ui.set_min_height(78.0);
                            ui.label(RichText::new(mode.display_name()).size(14.0).strong());
                            ui.add_space(4.0);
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
        });
    }

    fn ui_in_game(&mut self, ctx: &egui::Context) {
        let Some(driver) = &self.match_driver else {
            return;
        };

        let (snap, local_player, is_solo, solo_speed) = match driver {
            MatchDriver::Solo { sim, speed, .. } => (sim.snapshot(), PlayerId::P1, true, *speed),
            MatchDriver::LanHost { sim, .. } => (sim.snapshot(), PlayerId::P1, false, 1.0),
            MatchDriver::LanGuest { snapshot, .. } => {
                (snapshot.clone(), PlayerId::P2, false, 1.0)
            }
        };
        let is_paused = snap.paused_by.is_some();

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
                            lane: self.selected_lane,
                        });
                    } else if i.key_pressed(Key::W) {
                        pending_actions.push(PlayerAction::SendUnit {
                            kind: UnitKind::Soldier,
                            lane: self.selected_lane,
                        });
                    } else if i.key_pressed(Key::E) {
                        pending_actions.push(PlayerAction::SendUnit {
                            kind: UnitKind::Tank,
                            lane: self.selected_lane,
                        });
                    } else if i.key_pressed(Key::R) {
                        pending_actions.push(PlayerAction::SendUnit {
                            kind: UnitKind::Swarm,
                            lane: self.selected_lane,
                        });
                    } else if i.key_pressed(Key::F) {
                        pending_actions.push(PlayerAction::SendUnit {
                            kind: UnitKind::Boss,
                            lane: self.selected_lane,
                        });
                    }
                } else if i.key_pressed(Key::Space) {
                    pending_actions.push(PlayerAction::CallNextWave);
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
        let mut exit_to_menu = false;
        let mut rematch_solo = false;
        let mut host_to_lobby = false;
        let mut toggle_speed = false;

        // TOP HUD BAR (Tactical Player Cards + Wave Progress)
        egui::TopBottomPanel::top("hud_top")
            .frame(
                egui::Frame::none()
                    .fill(pal.panel_bg)
                    .stroke(Stroke::new(1.2_f32, pal.panel_border))
                    .inner_margin(egui::Margin::symmetric(12.0, 7.0)),
            )
            .show(ctx, |ui| {
                let p1 = &snap.players[0];
                let p2 = &snap.players[1];
                let total_w = ui.available_width();
                let side_w = (total_w * 0.30).clamp(270.0, 390.0);
                let mid_w = (total_w - side_w * 2.0 - 16.0).max(260.0);

                ui.horizontal(|ui| {
                    // P1 Card
                    ui.allocate_ui_with_layout(
                        Vec2::new(side_w, 44.0),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            draw_player_hud_card(ui, p1, pal.p1_accent, pal.gold_color, local_player == PlayerId::P1);
                        },
                    );

                    // Center Match & Timers Card
                    ui.allocate_ui_with_layout(
                        Vec2::new(mid_w, 44.0),
                        Layout::centered_and_justified(egui::Direction::TopDown),
                        |ui| {
                            egui::Frame::none()
                                .fill(Color32::from_rgb(20, 29, 48))
                                .stroke(Stroke::new(1.0_f32, pal.panel_border))
                                .rounding(8.0)
                                .inner_margin(egui::Margin::symmetric(10.0, 4.0))
                                .show(ui, |ui| {
                                    ui.vertical_centered(|ui| {
                                        ui.label(
                                            RichText::new(format!(
                                                "ВОЛНА {}   •   {}   •   {}",
                                                snap.wave,
                                                snap.mode.display_name(),
                                                snap.theme.display_name()
                                            ))
                                            .size(12.5)
                                            .strong()
                                            .color(Color32::from_rgb(241, 245, 249)),
                                        );
                                        ui.horizontal(|ui| {
                                            let wave_period = match snap.mode {
                                                GameMode::TugOfWar => 14.0,
                                                GameMode::RaceSurvival => 19.0,
                                                GameMode::PvpSend => 20.0,
                                            };
                                            let w_frac = (1.0 - (snap.wave_timer / wave_period)).clamp(0.0, 1.0);
                                            let i_frac = (1.0 - (snap.income_timer / 6.0)).clamp(0.0, 1.0);
                                            draw_mini_progress(
                                                ui,
                                                format!("Волна: {:.0}с", snap.wave_timer.max(0.0)),
                                                w_frac,
                                                Color32::from_rgb(249, 115, 22),
                                                (mid_w * 0.44).max(100.0),
                                            );
                                            draw_mini_progress(
                                                ui,
                                                format!("Доход: {:.0}с", snap.income_timer.max(0.0)),
                                                i_frac,
                                                pal.gold_color,
                                                (mid_w * 0.44).max(100.0),
                                            );
                                        });
                                    });
                                });
                        },
                    );

                    // P2 Card + Quick Buttons
                    ui.allocate_ui_with_layout(
                        Vec2::new(side_w, 44.0),
                        Layout::right_to_left(Align::Center),
                        |ui| {
                            if ui
                                .add(
                                    egui::Button::new(RichText::new("Выход").size(12.0))
                                        .fill(Color32::from_rgb(69, 26, 36)),
                                )
                                .clicked()
                            {
                                exit_to_menu = true;
                            }
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new(if is_paused { "▶" } else { "⏸" }).size(13.0),
                                    )
                                    .fill(if is_paused {
                                        Color32::from_rgb(21, 128, 61)
                                    } else {
                                        Color32::from_rgb(30, 41, 59)
                                    }),
                                )
                                .on_hover_text("Пауза / Продолжить [P или Esc]")
                                .clicked()
                            {
                                toggle_pause = true;
                            }
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("? Справка").size(12.0).strong(),
                                    )
                                    .fill(Color32::from_rgb(18, 56, 88)),
                                )
                                .on_hover_text("Башни, юниты и горячие клавиши")
                                .clicked()
                            {
                                self.show_help = !self.show_help;
                            }
                            if is_solo {
                                if ui
                                    .button(
                                        RichText::new(if solo_speed > 1.5 { "2x" } else { "1x" })
                                            .size(12.5)
                                            .strong(),
                                    )
                                    .on_hover_text("Скорость игры")
                                    .clicked()
                                {
                                    toggle_speed = true;
                                }
                            }
                            draw_player_hud_card(ui, p2, pal.p2_accent, pal.gold_color, local_player == PlayerId::P2);
                        },
                    );
                });
            });

        // BOTTOM COMMAND DOCK (Tower Cards + Live Inspector + Unit Send Cards)
        egui::TopBottomPanel::bottom("hud_bottom")
            .frame(
                egui::Frame::none()
                    .fill(pal.panel_bg)
                    .stroke(Stroke::new(1.2_f32, pal.panel_border))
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
                        Vec2::new(left_w, 114.0),
                        Layout::top_down(Align::LEFT),
                        |ui| {
                            ui.label(
                                RichText::new("СТРОИТЬ БАШНИ [1-4]  (Клик или перетащите на карту)")
                                    .size(11.5)
                                    .strong()
                                    .color(Color32::from_rgb(148, 163, 184)),
                            );
                            ui.add_space(4.0);
                            let card_w = ((left_w - 18.0) / 4.0).floor().max(76.0);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 5.0;
                                for kind in TowerKind::ALL {
                                    let cost = kind.build_cost();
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
                                                ui.label(
                                                    RichText::new(snap.theme.tower_name(kind))
                                                        .size(10.5)
                                                        .strong()
                                                        .color(if can_afford {
                                                            Color32::from_rgb(241, 245, 249)
                                                        } else {
                                                            Color32::from_rgb(148, 163, 184)
                                                        }),
                                                );
                                                ui.label(
                                                    RichText::new(format!("{} зол.", cost))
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
                                        .on_hover_text(format!(
                                            "{} ({})\nЦена: {} золота\nУрон: {:.0} | Интервал: {:.2}с | Дальность: {:.1}\nПеретащите на карту или выберите кликом!",
                                            snap.theme.tower_name(kind),
                                            kind.role_tag(),
                                            cost,
                                            st.damage,
                                            st.fire_interval,
                                            st.range
                                        ));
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

                    // ZONE 2: INSPECTOR OR TACTICAL SUMMARY
                    ui.allocate_ui_with_layout(
                        Vec2::new(mid_w, 114.0),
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
                                    .fill(Color32::from_rgb(20, 29, 46))
                                    .stroke(Stroke::new(1.0_f32, pal.tower_colors[t.kind.index()]))
                                    .rounding(7.0)
                                    .inner_margin(8.0)
                                    .show(ui, |ui| {
                                        ui.set_min_size(Vec2::new(mid_w - 16.0, 96.0));
                                        ui.horizontal(|ui| {
                                            ui.add(
                                                egui::Image::new(self.assets.tower_icon(snap.theme, t.kind))
                                                    .fit_to_exact_size(Vec2::splat(56.0)),
                                            );
                                            ui.add_space(6.0);
                                            ui.vertical(|ui| {
                                                let stars = match t.level {
                                                    1 => "★☆☆",
                                                    2 => "★★☆",
                                                    _ => "★★★",
                                                };
                                                ui.label(
                                                    RichText::new(format!(
                                                        "{}  {} (Ур.{})  •  Убийств: {}",
                                                        snap.theme.tower_name(t.kind),
                                                        stars,
                                                        t.level,
                                                        t.kills
                                                    ))
                                                    .size(13.0)
                                                    .strong(),
                                                );
                                                ui.label(
                                                    RichText::new(format!(
                                                        "Урон: {:.0}  |  Перезарядка: {:.2}с  |  Дальн.: {:.1}  |  {}",
                                                        st.damage,
                                                        st.fire_interval,
                                                        st.range,
                                                        t.priority.display_name()
                                                    ))
                                                    .size(11.5)
                                                    .color(Color32::from_rgb(203, 213, 225)),
                                                );
                                                ui.add_space(4.0);
                                                ui.horizontal(|ui| {
                                                    if let Some(up_cost) = t.kind.upgrade_cost(t.level) {
                                                        if ui
                                                            .add_enabled(
                                                                my_gold >= up_cost,
                                                                egui::Button::new(
                                                                    RichText::new(format!("[U] Улучшить ({})", up_cost))
                                                                        .size(11.5)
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
                                                            RichText::new("МАКС. УР.")
                                                                .size(11.5)
                                                                .strong()
                                                                .color(pal.gold_color),
                                                        );
                                                    }
                                                    if ui.button(RichText::new("[T] Цель").size(11.5)).clicked() {
                                                        pending_actions.push(PlayerAction::SetTargeting {
                                                            tower_id: t.id,
                                                            priority: t.priority.next(),
                                                        });
                                                    }
                                                    let refund = (t.invested_gold * 70) / 100;
                                                    if ui
                                                        .button(RichText::new(format!("[X] Продать +{}", refund)).size(11.5))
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
                                    .fill(Color32::from_rgb(18, 26, 42))
                                    .stroke(Stroke::new(1.0_f32, pal.panel_border))
                                    .rounding(7.0)
                                    .inner_margin(8.0)
                                    .show(ui, |ui| {
                                        ui.set_min_size(Vec2::new(mid_w - 16.0, 96.0));
                                        let me = &snap.players[local_player.index()];
                                        let opp = &snap.players[local_player.other().index()];
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new("СВОДКА БОЯ")
                                                    .size(11.5)
                                                    .strong()
                                                    .color(Color32::from_rgb(148, 163, 184)),
                                            );
                                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                ui.label(
                                                    RichText::new(format!(
                                                        "Башни: {} vs {}  •  Убито: {} vs {}",
                                                        me.towers_built, opp.towers_built, me.enemies_killed, opp.enemies_killed
                                                    ))
                                                    .size(11.0)
                                                    .color(Color32::from_rgb(148, 163, 184)),
                                                );
                                            });
                                        });
                                        ui.add_space(4.0);

                                        // Preview next wave units
                                        let next_w = snap.wave + 1;
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new(format!("Волна #{}:", next_w))
                                                    .size(12.0)
                                                    .strong()
                                                    .color(Color32::from_rgb(226, 232, 240)),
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
                                                        .fit_to_exact_size(Vec2::splat(22.0)),
                                                );
                                            }
                                        });

                                        ui.add_space(4.0);
                                        if let Some((msg, _)) = &self.toast_msg {
                                            ui.label(
                                                RichText::new(msg)
                                                    .size(12.0)
                                                    .strong()
                                                    .color(Color32::from_rgb(248, 113, 113)),
                                            );
                                        } else if snap.mode == GameMode::RaceSurvival {
                                            if ui
                                                .add(
                                                    egui::Button::new(
                                                        RichText::new("[Space] Вызвать волну досрочно (+бонус)")
                                                            .size(12.0)
                                                            .strong(),
                                                    )
                                                    .fill(Color32::from_rgb(30, 64, 175)),
                                                )
                                                .clicked()
                                            {
                                                pending_actions.push(PlayerAction::CallNextWave);
                                            }
                                        } else {
                                            ui.label(
                                                RichText::new("Кликните по клетке чтобы построить башню, или по башне — для улучшения.")
                                                    .size(11.0)
                                                    .color(Color32::from_rgb(148, 163, 184)),
                                            );
                                        }
                                    });
                            }
                        },
                    );

                    ui.separator();

                    // ZONE 3: SEND UNITS (5 sleek cards on 1 row)
                    ui.allocate_ui_with_layout(
                        Vec2::new(right_w, 114.0),
                        Layout::top_down(Align::LEFT),
                        |ui| {
                            if snap.mode == GameMode::RaceSurvival {
                                ui.label(
                                    RichText::new("РЕЖИМ ВЫЖИВАНИЯ")
                                        .size(11.5)
                                        .strong()
                                        .color(Color32::from_rgb(148, 163, 184)),
                                );
                                ui.add_space(4.0);
                                egui::Frame::none()
                                    .fill(Color32::from_rgb(20, 29, 46))
                                    .stroke(Stroke::new(1.0_f32, pal.panel_border))
                                    .rounding(7.0)
                                    .inner_margin(8.0)
                                    .show(ui, |ui| {
                                        ui.set_min_size(Vec2::new(right_w - 16.0, 82.0));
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
                                            .color(Color32::from_rgb(148, 163, 184)),
                                    );
                                    if snap.mode == GameMode::TugOfWar {
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            ui.selectable_value(&mut self.selected_lane, 1, "▼ Низ");
                                            ui.selectable_value(&mut self.selected_lane, 0, "▲ Верх");
                                        });
                                    }
                                });
                                ui.add_space(4.0);
                                let card_w = ((right_w - 22.0) / 5.0).floor().max(68.0);
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 4.0;
                                    for kind in UnitKind::ALL {
                                        let cost = kind.send_cost();
                                        let inc = kind.income_bonus();
                                        let can_afford = my_gold >= cost;
                                        let st = kind.base_stats();
                                        let card_resp = egui::Frame::none()
                                            .fill(if can_afford {
                                                Color32::from_rgb(44, 24, 42)
                                            } else {
                                                Color32::from_rgb(26, 22, 30)
                                            })
                                            .stroke(Stroke::new(
                                                1.0_f32,
                                                if can_afford {
                                                    Color32::from_rgb(168, 72, 118)
                                                } else {
                                                    Color32::from_rgb(70, 54, 68)
                                                },
                                            ))
                                            .rounding(7.0)
                                            .inner_margin(egui::Margin::symmetric(4.0, 5.0))
                                            .show(ui, |ui| {
                                                ui.set_min_size(Vec2::new(card_w - 10.0, 82.0));
                                                ui.set_max_width(card_w - 10.0);
                                                ui.vertical_centered(|ui| {
                                                    ui.horizontal(|ui| {
                                                        ui.label(
                                                            RichText::new(format!("[{}]", kind.hotkey()))
                                                                .size(10.0)
                                                                .strong()
                                                                .color(Color32::from_rgb(244, 114, 182)),
                                                        );
                                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                            ui.label(
                                                                RichText::new(format!("+{}", inc))
                                                                    .size(10.0)
                                                                    .strong()
                                                                    .color(Color32::from_rgb(74, 222, 128)),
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
                                                lane: self.selected_lane,
                                            });
                                        }
                                    }
                                });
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
                let my_gold = snap.players[local_player.index()].gold;
                let canvas_out = draw_battlefield(
                    ui,
                    &snap,
                    &self.assets,
                    &CanvasInput {
                        local_player,
                        active_build: if is_paused { None } else { active_build },
                        selected_tower_id: self.selected_tower_id,
                        local_gold: my_gold,
                        pointer_pos,
                        ui_time: self.ui_time,
                    },
                );

                // Floating icon while dragging over bottom HUD before entering battlefield
                if !is_paused {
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
                    if let Some(tid) = canvas_out.clicked_tower_id {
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

                    egui::Grid::new("stats_grid")
                        .striped(true)
                        .min_col_width(120.0)
                        .show(ui, |ui| {
                            ui.label(RichText::new("Показатель").strong());
                            ui.label(RichText::new(&snap.players[0].name).strong());
                            ui.label(RichText::new(&snap.players[1].name).strong());
                            ui.end_row();

                            ui.label("Осталось HP");
                            ui.label(format!("{}", snap.players[0].hp));
                            ui.label(format!("{}", snap.players[1].hp));
                            ui.end_row();

                            ui.label("Построено башен");
                            ui.label(format!("{}", snap.players[0].towers_built));
                            ui.label(format!("{}", snap.players[1].towers_built));
                            ui.end_row();

                            ui.label("Отправлено юнитов");
                            ui.label(format!("{}", snap.players[0].units_sent));
                            ui.label(format!("{}", snap.players[1].units_sent));
                            ui.end_row();

                            ui.label("Убито врагов");
                            ui.label(format!("{}", snap.players[0].enemies_killed));
                            ui.label(format!("{}", snap.players[1].enemies_killed));
                            ui.end_row();

                            ui.label("Нанесено урона");
                            ui.label(format!("{}", snap.players[0].total_damage_dealt));
                            ui.label(format!("{}", snap.players[1].total_damage_dealt));
                            ui.end_row();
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
                *speed = if *speed > 1.5 { 1.0 } else { 2.0 };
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
                ui.label(RichText::new("Горячие клавиши и управление:").strong().size(14.5));
                ui.label("• Перетащите карточку башни мышкой на карту (или [1]–[4] + ЛКМ).");
                ui.label("• Нельзя строить на дороге, другой башне или чужой территории.");
                ui.label("• [Q] [W] [E] [R] [F] — отправка юнитов  |  [Tab] — смена линии (Встречный штурм)");
                ui.label("• [U] — улучшить, [T] — приоритет цели, [X] — продать (70%)");
                ui.label("• [P] или [Esc] — Пауза  |  [Space] — досрочная волна (Выживание)");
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
) {
    egui::Frame::none()
        .fill(Color32::from_rgb(18, 27, 44))
        .stroke(Stroke::new(if is_local { 1.8_f32 } else { 1.0_f32 }, accent))
        .rounding(7.0)
        .inner_margin(egui::Margin::symmetric(8.0, 4.0))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new(if is_local {
                            format!("▶ {} (ВЫ)", p.name)
                        } else {
                            p.name.clone()
                        })
                        .size(12.5)
                        .strong()
                        .color(accent),
                    );
                    let frac = (p.hp.max(0) as f32 / p.max_hp.max(1) as f32).clamp(0.0, 1.0);
                    let (bar_rect, _) = ui.allocate_exact_size(Vec2::new(112.0, 14.0), egui::Sense::hover());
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
                    ui.label(
                        RichText::new(format!("{} зол.", p.gold))
                            .size(13.5)
                            .strong()
                            .color(gold_color),
                    );
                    ui.label(
                        RichText::new(format!("+{}/6с", p.income))
                            .size(11.0)
                            .color(Color32::from_rgb(74, 222, 128)),
                    );
                });
            });
        });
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
