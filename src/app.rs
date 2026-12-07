use std::collections::HashMap;
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

use eframe::egui::{
    self, vec2, Align, Align2, Color32, FontData, FontDefinitions, FontFamily, FontId, Key, Layout,
    Pos2, Rect, RichText, Stroke, Vec2,
};

use crate::assets::GameAssets;
use crate::bot::BotController;
use crate::model::{
    base_repair_cost, econ_upgrade_cost, format_compact_hp, format_gold_i64, format_spaced_i64,
    AbilityKind, ActiveTechResearch, BiomeKind, BotDifficulty, ChaosEvent, Farm, GameMode,
    MapLayout, MatchConfig, MatchTimeLimit, PlayerAction, PlayerId, SandboxCmd, SimSnapshot, SkinId, TechBranch,
    TowerKind, UnitKind, FARM_INCOME_INTERVAL, MAX_ACTIVE_SENT_BOSS, MAX_ACTIVE_SENT_MINIBOSS,
    MAX_ACTIVE_SENT_TOTAL, MAX_PLAYERS, MAX_TOWERS_PER_PLAYER, RESEARCH_TREE,
};
use crate::ui_sandbox::{
    format_speed, show_sandbox_workbench, tool_to_tile_prop, SandboxTool, SandboxUiState,
    SANDBOX_SPEEDS,
};
use crate::ui_kit::{
    draw_chamfer_panel, draw_icon, draw_radial_glow, draw_scifi_button_visual, draw_section_title,
    font_bold, font_medium, tactical_button, UiIcon, ACCENT_BLUE, ACCENT_CYAN, ACCENT_GOLD,
    ACCENT_GREEN, ACCENT_RED, ACCENT_SLATE, BG_INSET, BG_PANEL, BORDER_STRONG, BORDER_SUBTLE,
    TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY,
};
use crate::net::{
    detect_local_ip, spawn_lan_scan, ClientNet, ClientNetEvent, DiscoveredLobby,
    DiscoveredLobbyEntry, HostNet, HostNetEvent, LobbyPlayerInfo, LobbyStateView, NetPacket,
    DEFAULT_TCP_PORT, DISCOVERY_PORT_END, DISCOVERY_PORT_START,
};
use crate::profile::{GraphicsQuality, MatchOutcomeStats, PlayerProfile, UserSettings};
use crate::render::{draw_battlefield, CanvasInput};
use crate::sim::GameSim;
use crate::theme::VisualTheme;

const FIXED_DT: f32 = 1.0 / 60.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SettingsTab {
    Graphics,
    Audio,
    Controls,
}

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
        snapshot: Arc<SimSnapshot>,
        last_snap_age: f32,
        lobby: LobbyStateView,
    },
}

pub struct BastionApp {
    assets: GameAssets,
    screen: AppScreen,
    profile: PlayerProfile,
    editing_player_name: bool,
    epoch_focus: [f32; 3],
    epoch_arrow_flash: f32,
    local_ip_cached: String,
    show_help: bool,
    help_tab: usize,
    show_research: bool,
    selected_research_node: Option<u8>,
    research_tab_bonus: bool,
    research_tab: u8,
    selected_tech_branch: crate::model::TechBranch,
    selected_skill_node: usize,
    research_tree_pan: Vec2,
    research_tree_zoom: f32,
    research_search: String,
    research_quick_buy: bool,
    show_settings: bool,
    settings_tab: SettingsTab,
    settings_draft: UserSettings,
    show_profile_modal: bool,
    profile_name_draft: String,
    show_messages_modal: bool,
    show_currency_modal: bool,
    show_skin_shop: bool,
    show_network_modal: bool,
    sandbox_ui: SandboxUiState,
    match_reward_recorded: bool,

    // Setup / Lobby creation drafts
    draft_lobby_name: String,
    draft_mode: GameMode,
    draft_theme: VisualTheme,
    draft_layout: MapLayout,
    draft_biome: BiomeKind,
    draft_difficulty: BotDifficulty,
    draft_starting_gold: i32,
    draft_starting_hp: i32,
    draft_time_limit: MatchTimeLimit,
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
    selected_farm_build: bool,
    dragging_farm: bool,
    selected_tower_id: Option<u32>,
    hovered_tower_id: Option<u32>,
    selected_farm_id: Option<u32>,
    hovered_farm_id: Option<u32>,
    target_opponent: Option<PlayerId>,
    inspect_opponent: Option<PlayerId>,
    selected_lane: u8,
    camera_zoom: f32,
    camera_pan: Vec2,
    toast_msg: Option<(String, f32)>,
    fps_ewma: f32,
    last_frame_start: Instant,
    shot_path: Option<String>,
    shot_delay: f32,
    shot_requested: bool,
}

impl BastionApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        configure_fonts(&cc.egui_ctx);
        configure_visuals(&cc.egui_ctx);

        let assets = GameAssets::load(&cc.egui_ctx);
        let local_ip = detect_local_ip();
        let mut profile = PlayerProfile::load_default();
        if let Ok(env_name) = std::env::var("BASTION_PLAYER") {
            if !env_name.trim().is_empty() {
                profile.name = env_name.trim().chars().take(18).collect();
            }
        }
        let default_theme = profile.preferred_theme;
        let mut initial_focus = [0.0_f32; 3];
        initial_focus[default_theme.epoch_index()] = 1.0;

        let mut app = Self {
            assets,
            screen: AppScreen::MainMenu,
            draft_lobby_name: format!("Арена {}", profile.name),
            profile_name_draft: profile.name.clone(),
            settings_draft: profile.settings.clone(),
            profile,
            editing_player_name: false,
            epoch_focus: initial_focus,
            epoch_arrow_flash: 0.0,
            local_ip_cached: local_ip.clone(),
            show_help: false,
            help_tab: 0,
            show_research: false,
            selected_research_node: None,
            research_tab_bonus: false,
            research_tab: 0,
            selected_tech_branch: crate::model::TechBranch::Economy,
            selected_skill_node: 0,
            research_tree_pan: Vec2::ZERO,
            research_tree_zoom: 1.0,
            research_search: String::new(),
            research_quick_buy: false,
            show_settings: false,
            settings_tab: SettingsTab::Graphics,
            show_profile_modal: false,
            show_messages_modal: false,
            show_currency_modal: false,
            show_skin_shop: false,
            show_network_modal: false,
            sandbox_ui: SandboxUiState::default(),
            match_reward_recorded: false,
            draft_mode: GameMode::PvpSend,
            draft_theme: default_theme,
            draft_layout: MapLayout::Snake,
            draft_biome: BiomeKind::default_for_theme(default_theme),
            draft_difficulty: BotDifficulty::Medium,
            draft_starting_gold: 260,
            draft_starting_hp: 20,
            draft_time_limit: MatchTimeLimit::None,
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
            selected_farm_build: false,
            dragging_farm: false,
            selected_tower_id: None,
            hovered_tower_id: None,
            selected_farm_id: None,
            hovered_farm_id: None,
            target_opponent: None,
            inspect_opponent: None,
            selected_lane: 0,
            camera_zoom: 1.02,
            camera_pan: Vec2::ZERO,
            toast_msg: None,
            fps_ewma: 60.0,
            last_frame_start: Instant::now(),
            shot_path: std::env::var("BASTION_SHOT_PATH").ok().filter(|s| !s.is_empty()),
            shot_delay: std::env::var("BASTION_SHOT_DELAY").ok().and_then(|s| s.parse().ok()).unwrap_or(3.0),
            shot_requested: false,
        };
        if let Ok(theme_env) = std::env::var("BASTION_THEME") {
            let t_opt = match theme_env.trim().to_ascii_lowercase().as_str() {
                "scifi" | "sci-fi" => Some(VisualTheme::SciFi),
                "fantasy" => Some(VisualTheme::Fantasy),
                "military" => Some(VisualTheme::Military),
                _ => None,
            };
            if let Some(t) = t_opt {
                app.draft_theme = t;
                app.draft_biome = BiomeKind::default_for_theme(t);
                app.epoch_focus = [0.0; 3];
                app.epoch_focus[t.epoch_index()] = 1.0;
            }
        }
        if let Ok(biome_env) = std::env::var("BASTION_BIOME") {
            app.draft_biome = match biome_env.trim().to_ascii_lowercase().as_str() {
                "plains" => BiomeKind::Plains,
                "forest" => BiomeKind::Forest,
                "desert" => BiomeKind::Desert,
                "snow" => BiomeKind::Snow,
                "mountains" => BiomeKind::Mountains,
                "industrial" => BiomeKind::Industrial,
                "ruined" | "ruinedcity" => BiomeKind::RuinedCity,
                "metropolis" => BiomeKind::Metropolis,
                "islands" => BiomeKind::Islands,
                _ => app.draft_biome,
            };
        }
        if let Ok(mode_env) = std::env::var("BASTION_MODE") {
            match mode_env.trim().to_ascii_lowercase().as_str() {
                "pvp" | "pvpsend" => app.draft_mode = GameMode::PvpSend,
                "race" | "survival" => app.draft_mode = GameMode::RaceSurvival,
                "tug" | "tugofwar" => app.draft_mode = GameMode::TugOfWar,
                "chaos" => app.draft_mode = GameMode::ChaosRandom,
                "tri" | "triumvirate" => app.draft_mode = GameMode::Triumvirate,
                "coop" | "coopvsai" => app.draft_mode = GameMode::CoopVsAi,
                "sandbox" | "sb" => app.draft_mode = GameMode::Sandbox,
                _ => {}
            }
            app.draft_time_limit = MatchTimeLimit::default_for_mode(app.draft_mode);
        }
        if let Ok(p_env) = std::env::var("BASTION_PLAYERS") {
            if let Ok(n) = p_env.trim().parse::<usize>() {
                app.draft_player_count = n;
            }
        }
        if let Ok(skin_env) = std::env::var("BASTION_SKIN") {
            let target_skin = match skin_env.trim().to_ascii_lowercase().as_str() {
                "silver" | "silver_chrome" => Some(SkinId::SilverChrome),
                "silver2" | "valkyrie" | "platinum" => Some(SkinId::SilverValkyrie),
                "gold" | "gold_imperial" => Some(SkinId::GoldImperial),
                "gold2" | "solaris" | "aurum" => Some(SkinId::GoldSolaris),
                "standard" | "default" => Some(SkinId::Standard2077),
                _ => None,
            };
            if let Some(s) = target_skin {
                if !app.profile.owns_skin(s) {
                    app.profile.owned_skins.push(s);
                }
                app.profile.equipped_scifi_skin = s;
            }
        }
        if let Ok(screen_env) = std::env::var("BASTION_SCREEN") {
            match screen_env.trim().to_ascii_lowercase().as_str() {
                "menu" => app.screen = AppScreen::MainMenu,
                "setup" => app.screen = AppScreen::SoloSetup,
                "lan" => {
                    app.scan_rx = Some(spawn_lan_scan());
                    app.screen = AppScreen::LobbyBrowser;
                }
                "host" => app.start_hosting_lobby(),
                "game" => {
                    if std::env::var_os("BASTION_PLAYERS").is_none() {
                        app.draft_player_count = 4;
                    }
                    app.draft_starting_gold = 600;
                    app.start_solo_match();
                    if std::env::var("BASTION_DEMO_AUTOPLAY").as_deref() == Ok("1") {
                        if let Some(MatchDriver::Solo { sim, bots, speed }) = &mut app.match_driver {
                            if sim.config.mode == GameMode::Sandbox {
                                let _ = sim.apply_action(PlayerId::P1, PlayerAction::Sandbox(SandboxCmd::UnlockAllTech));
                                let _ = sim.apply_action(PlayerId::P1, PlayerAction::BuildTower { x: 5.0, y: 3.8, kind: TowerKind::Rapid });
                                let _ = sim.apply_action(PlayerId::P1, PlayerAction::BuildTower { x: 7.0, y: 3.8, kind: TowerKind::Tesla });
                                let _ = sim.apply_action(PlayerId::P1, PlayerAction::Sandbox(SandboxCmd::UpgradeAllTowersMax));
                                let _ = sim.apply_action(PlayerId::P1, PlayerAction::BuildFarm { x: 6.0, y: 7.8 });
                                let _ = sim.apply_action(PlayerId::P1, PlayerAction::Sandbox(SandboxCmd::PaintTile { x: 8.5, y: 7.5, kind: crate::model::SandboxTileProp::Obstacle }));
                                let _ = sim.apply_action(PlayerId::P1, PlayerAction::Sandbox(SandboxCmd::PaintTile { x: 4.5, y: 7.5, kind: crate::model::SandboxTileProp::SnowTile }));
                                let _ = sim.apply_action(PlayerId::P1, PlayerAction::Sandbox(SandboxCmd::SpawnWave(3)));
                                for _ in 0..160 {
                                    sim.step(1.0 / 60.0);
                                }
                            } else {
                                bots.insert(0, BotController::new(PlayerId::P1, BotDifficulty::Hard));
                                *speed = 2.0;
                            }
                        }
                        if std::env::var("BASTION_OPEN_RESEARCH").as_deref() == Ok("1") {
                            app.show_research = true;
                        }
                        if std::env::var("BASTION_SELECT_TOWER").as_deref() == Ok("1") {
                            if let Some(MatchDriver::Solo { sim, .. }) = &app.match_driver {
                                app.selected_tower_id = sim
                                    .towers
                                    .iter()
                                    .find(|t| t.owner == PlayerId::P1)
                                    .map(|t| t.id);
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        app
    }

    fn persist_profile(&self) {
        if self.shot_path.is_none() || std::env::var_os("BASTION_PROFILE_PATH").is_some() {
            self.profile.save_default();
        }
    }

    fn sync_equipped_skin_to_network(&mut self) {
        let skin = self.profile.equipped_scifi_skin;
        if self.host_net.is_some() {
            if let Some(lobby) = &mut self.lobby_state {
                if let Some(host_p) = lobby.players.first_mut() {
                    host_p.skin = skin;
                }
            }
            self.sync_host_lobby_to_guests();
        } else if let Some(cnet) = &self.client_net {
            cnet.send(NetPacket::SetSkin { skin });
        }
    }

    fn set_epoch_theme(&mut self, theme: VisualTheme) {
        self.draft_theme = theme;
        self.draft_biome = BiomeKind::default_for_theme(theme);
        self.profile.preferred_theme = theme;
        self.epoch_arrow_flash = 1.0;
        self.persist_profile();
    }

    fn apply_settings(&mut self, ctx: &egui::Context, next: UserSettings) {
        let mut clean = next;
        clean.sanitize();
        let res_changed = clean.resolution_w != self.profile.settings.resolution_w
            || clean.resolution_h != self.profile.settings.resolution_h;
        let fs_changed = clean.fullscreen != self.profile.settings.fullscreen;
        self.profile.settings = clean.clone();
        self.settings_draft = clean.clone();
        if fs_changed {
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(clean.fullscreen));
        }
        if !clean.fullscreen && (res_changed || fs_changed) {
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(Vec2::new(
                clean.resolution_w as f32,
                clean.resolution_h as f32,
            )));
        }
        self.persist_profile();
    }

    fn lan_connection_state(&self) -> (bool, String) {
        if let Some(net) = &self.host_net {
            let count = self.lobby_state.as_ref().map(|l| l.players.len()).unwrap_or(1);
            return (
                true,
                format!("Хост активен ({}:{}, игроков: {})", net.local_ip, net.tcp_port, count),
            );
        }
        if self.client_net.is_some() {
            return (true, "Подключено к комнате по LAN".to_string());
        }
        match &self.match_driver {
            Some(MatchDriver::LanHost { net, .. }) => {
                (true, format!("Сетевой бой · Хост ({}:{})", net.local_ip, net.tcp_port))
            }
            Some(MatchDriver::LanGuest { .. }) => {
                (true, "Сетевой бой · Гость подключён".to_string())
            }
            _ => {
                let online = !self.local_ip_cached.starts_with("127.");
                if online {
                    (true, format!("LAN сеть доступна ({})", self.local_ip_cached))
                } else {
                    (false, "Локальная сеть не обнаружена (доступен только localhost / ИИ)".to_string())
                }
            }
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
        let p1 = if self.profile.name.trim().is_empty() {
            "BogdanPlay".to_string()
        } else {
            self.profile.name.trim().to_string()
        };
        let (min_players, max_players) = match self.draft_mode {
            GameMode::RaceSurvival => (1, MAX_PLAYERS),
            GameMode::Triumvirate => (3, 3),
            GameMode::CoopVsAi => (2, 5),
            GameMode::Sandbox => (1, 1),
            _ => (2, MAX_PLAYERS),
        };
        let count = self.draft_player_count.clamp(min_players, max_players);
        let mut player_names = Vec::with_capacity(count);
        let mut player_skins = Vec::with_capacity(count);
        for i in 0..count {
            if i == 0 {
                player_names.push(p1.clone());
                player_skins.push(self.profile.equipped_scifi_skin);
            } else if count == 2 {
                player_names.push(format!("Бот ({})", self.draft_difficulty.display_name()));
                player_skins.push(SkinId::Standard2077);
            } else {
                player_names.push(format!(
                    "Бот {} ({})",
                    i + 1,
                    self.draft_difficulty.display_name()
                ));
                player_skins.push(SkinId::Standard2077);
            }
        }
        let cfg = MatchConfig {
            mode: self.draft_mode,
            theme: self.draft_theme,
            layout: self.draft_layout,
            biome: self.draft_biome,
            player_names,
            starting_gold: self.draft_starting_gold,
            starting_hp: self.draft_starting_hp,
            time_limit: self.draft_time_limit,
            player_skins,
        };
        let mut sim = GameSim::new(cfg);
        sim.allow_early_wave = true;
        for i in 1..count {
            if let Some(p) = sim.players.get_mut(i) {
                p.is_bot = true;
            }
        }
        let bots = (1..count)
            .map(|i| BotController::new(PlayerId(i as u8), self.draft_difficulty))
            .collect();
        self.match_driver = Some(MatchDriver::Solo {
            sim,
            bots,
            speed: 1.0,
        });
        self.sim_accum = 0.0;
        self.match_reward_recorded = false;
        self.show_help = false;
        self.show_research = false;
        self.selected_build = None;
        self.dragging_build = None;
        self.selected_farm_build = false;
        self.dragging_farm = false;
        self.selected_tower_id = None;
        self.hovered_tower_id = None;
        self.selected_farm_id = None;
        self.hovered_farm_id = None;
        self.target_opponent = (count > 1).then_some(PlayerId(1));
        self.inspect_opponent = None;
        self.selected_lane = 0;
        self.camera_zoom = 1.02;
        self.camera_pan = Vec2::ZERO;
        self.sandbox_ui = SandboxUiState::default();
        self.screen = AppScreen::InGame;
    }

    fn start_hosting_lobby(&mut self) {
        self.cleanup_network();
        let host_name = if self.profile.name.trim().is_empty() {
            "BogdanPlay".to_string()
        } else {
            self.profile.name.trim().to_string()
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
            biome: self.draft_biome,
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
                        skin: self.profile.equipped_scifi_skin,
                    }],
                    max_players: MAX_PLAYERS as u8,
                    mode: self.draft_mode,
                    theme: self.draft_theme,
                    layout: self.draft_layout,
            biome: self.draft_biome,
                    starting_gold: self.draft_starting_gold,
                    starting_hp: self.draft_starting_hp,
                    time_limit: self.draft_time_limit,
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
        let pname = if self.profile.name.trim().is_empty() {
            "BogdanPlay".to_string()
        } else {
            self.profile.name.trim().to_string()
        };
        let cnet = ClientNet::connect(addr, pname, self.profile.equipped_scifi_skin);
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
            biome: lobby.biome,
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
        let valid_count = match lobby.mode {
            GameMode::Triumvirate => lobby.players.len() == 3,
            GameMode::CoopVsAi => (2..=5).contains(&lobby.players.len()),
            _ => lobby.players.len() >= 2,
        };
        if !valid_count {
            let msg = match lobby.mode {
                GameMode::Triumvirate => "В Триумвирате нужно ровно 3 участника (1v1v1)",
                GameMode::CoopVsAi => "В Кооперации нужно от 2 до 5 участников",
                _ => "Добавьте бота или дождитесь второго участника",
            };
            self.toast_msg = Some((msg.to_string(), 3.0));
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
            biome: lobby.biome,
            player_count: lobby.players.len() as u8,
            max_players: match lobby.mode {
                GameMode::Triumvirate => 3,
                GameMode::CoopVsAi => 5,
                _ => MAX_PLAYERS as u8,
            },
            in_match: true,
        });

        let player_names: Vec<String> = lobby.players.iter().map(|p| p.name.clone()).collect();
        let player_skins: Vec<SkinId> = lobby.players.iter().map(|p| p.skin).collect();
        let cfg = MatchConfig {
            mode: lobby.mode,
            theme: lobby.theme,
            layout: lobby.layout,
            biome: lobby.biome,
            player_names,
            starting_gold: lobby.starting_gold,
            starting_hp: lobby.starting_hp,
            time_limit: lobby.time_limit,
            player_skins,
        };
        let mut sim = GameSim::new(cfg);
        sim.allow_early_wave = matches!(lobby.mode, GameMode::RaceSurvival | GameMode::CoopVsAi)
            || lobby.players.iter().filter(|p| !p.is_bot).count() <= 1;
        for (i, lp) in lobby.players.iter().enumerate() {
            if let Some(p) = sim.players.get_mut(i) {
                p.is_bot = lp.is_bot;
            }
        }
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
        self.match_reward_recorded = false;
        self.show_help = false;
        self.show_research = false;
        self.selected_build = None;
        self.dragging_build = None;
        self.selected_farm_build = false;
        self.dragging_farm = false;
        self.selected_tower_id = None;
        self.selected_farm_id = None;
        self.hovered_farm_id = None;
        self.target_opponent = Some(PlayerId(1));
        self.selected_lane = 0;
        self.screen = AppScreen::InGame;
    }

    fn poll_network_and_step(&mut self, ctx: &egui::Context, frame_dt: f32) {
        let target_idx = self.draft_theme.epoch_index();
        let step_k = (frame_dt * 9.0).clamp(0.0, 1.0);
        for i in 0..3 {
            let target = if i == target_idx { 1.0_f32 } else { 0.0_f32 };
            self.epoch_focus[i] += (target - self.epoch_focus[i]) * step_k;
        }
        if self.epoch_arrow_flash > 0.0 {
            self.epoch_arrow_flash = (self.epoch_arrow_flash - frame_dt * 3.0).max(0.0);
        }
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
                        HostNetEvent::GuestJoined { client_id, name, skin } => {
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
                                    skin,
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
                                    NetPacket::SetSkin { skin } => {
                                        if let Some(p) = lobby.players.get_mut(pos) {
                                            p.skin = skin;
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
                            skin: p.skin,
                        })
                        .collect(),
                    max_players: MAX_PLAYERS as u8,
                    mode: snap.mode,
                    theme: snap.theme,
                    layout: snap.layout,
                    biome: snap.biome,
                    starting_gold: 220,
                    starting_hp: 20,
                    time_limit: snap.time_limit,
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
                    snapshot: Arc::new(snap),
                    last_snap_age: 0.0,
                    lobby,
                });
                self.match_reward_recorded = false;
                self.show_help = false;
                self.show_research = false;
                self.selected_build = None;
                self.dragging_build = None;
                self.selected_farm_build = false;
                self.dragging_farm = false;
                self.selected_tower_id = None;
                self.selected_farm_id = None;
                self.hovered_farm_id = None;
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
                    if !sim.is_paused() {
                        if sim.config.mode == GameMode::Sandbox {
                            let sb_bot = sim.sandbox.as_ref().map(|s| (s.bot_enabled, s.bot_difficulty));
                            if let Some((true, diff)) = sb_bot {
                                if bots.len() != 1 || bots[0].difficulty != diff {
                                    *bots = vec![BotController::new(PlayerId::P2, diff)];
                                }
                            } else if !bots.is_empty() {
                                bots.clear();
                            }
                        }
                        let clamped = frame_dt.min(0.1) * *speed;
                        self.sim_accum += clamped;
                        let mut substeps = 0;
                        while self.sim_accum >= FIXED_DT && substeps < 24 {
                            self.sim_accum -= FIXED_DT;
                            for b in bots.iter_mut() {
                                b.update(sim, FIXED_DT);
                            }
                            sim.step(FIXED_DT);
                            substeps += 1;
                        }
                        if substeps >= 24 {
                            self.sim_accum = 0.0;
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
                                    let is_coop = sim.config.mode == GameMode::CoopVsAi;
                                    if let Some(p) = sim.players.get_mut(pid.index()) {
                                        p.disconnected = true;
                                        toast_to_set =
                                            Some(format!("Игрок {} отключился!", p.name));
                                        if !is_coop {
                                            p.eliminated = true;
                                            p.hp = 0;
                                        }
                                    }
                                    // Clear ONLY the disconnected player's own pause lock
                                    sim.clear_pause_for(pid);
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
                                        } else if is_coop {
                                            if sim.players.iter().all(|p| p.disconnected) {
                                                for p in &mut sim.players {
                                                    p.hp = 0;
                                                    p.eliminated = true;
                                                }
                                                sim.winner = Some(PlayerId::P1);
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
                                            if let Err(reason) = sim.toggle_pause_for(pid) {
                                                net.send_to_guest(
                                                    client_id,
                                                    NetPacket::ActionRejected {
                                                        reason: reason.to_string(),
                                                    },
                                                );
                                            }
                                            force_snap = true;
                                        }
                                        NetPacket::SetPause { paused } => {
                                            if let Err(reason) = sim.set_pause_for(pid, paused) {
                                                net.send_to_guest(
                                                    client_id,
                                                    NetPacket::ActionRejected {
                                                        reason: reason.to_string(),
                                                    },
                                                );
                                            }
                                            force_snap = true;
                                        }
                                        NetPacket::Action(act) => {
                                            match sim.apply_action(pid, act) {
                                                Ok(()) => {
                                                    force_snap = true;
                                                }
                                                Err(reason) => {
                                                    net.send_to_guest(
                                                        client_id,
                                                        NetPacket::ActionRejected {
                                                            reason: reason.to_string(),
                                                        },
                                                    );
                                                }
                                            }
                                        }
                                        _ => {}
                                    }
                                }
                            }
                        }
                    }

                    if !sim.is_paused() {
                        let clamped = frame_dt.min(0.1);
                        self.sim_accum += clamped;
                        let mut substeps = 0usize;
                        while self.sim_accum >= FIXED_DT && substeps < 8 {
                            self.sim_accum -= FIXED_DT;
                            for b in bots.iter_mut() {
                                b.update(sim, FIXED_DT);
                            }
                            sim.step(FIXED_DT);
                            *snap_accum_ticks += 1;
                            if *snap_accum_ticks >= 2 {
                                *snap_accum_ticks = 0;
                                force_snap = true;
                            }
                            substeps += 1;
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
                    last_snap_age,
                    lobby,
                } => {
                    let mut latest_snap: Option<SimSnapshot> = None;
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
                                    latest_snap = Some(s);
                                    self.match_reward_recorded = false;
                                }
                                NetPacket::Snapshot(s) => {
                                    latest_snap = Some(s);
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
                    if let Some(fresh) = latest_snap {
                        *snapshot = Arc::new(fresh);
                        *last_snap_age = 0.0;
                    } else if *last_snap_age < 0.35 {
                        let pred_dt = frame_dt.clamp(0.0, 0.04);
                        GameSim::advance_snapshot_visuals(Arc::make_mut(snapshot), pred_dt);
                        *last_snap_age += frame_dt;
                    }
                }
            }
            ctx.request_repaint();
        }

        if !self.match_reward_recorded {
            let outcome_opt: Option<MatchOutcomeStats> = match &self.match_driver {
                Some(MatchDriver::Solo { sim, .. }) | Some(MatchDriver::LanHost { sim, .. }) => {
                    if sim.config.mode == GameMode::Sandbox {
                        None
                    } else {
                        sim.winner.map(|winner| {
                            let solo_defeat = sim.players.len() == 1 && sim.players[0].eliminated;
                            let me = &sim.players[0];
                            let won = if sim.config.mode == GameMode::CoopVsAi {
                                !me.eliminated
                            } else if sim.config.mode == GameMode::TugOfWar {
                                winner.tug_side() == PlayerId::P1.tug_side() && !solo_defeat
                            } else {
                                winner == PlayerId::P1 && !solo_defeat
                            };
                            MatchOutcomeStats {
                                won,
                                wave: sim.wave,
                                kills: me.enemies_killed,
                                towers_built: me.towers_built,
                                units_sent: me.units_sent,
                                research_tier: me.research_tier,
                                theme: sim.config.theme,
                            }
                        })
                    }
                }
                Some(MatchDriver::LanGuest {
                    local_player,
                    snapshot,
                    ..
                }) => {
                    if snapshot.mode == GameMode::Sandbox {
                        None
                    } else {
                        snapshot.winner.map(|winner| {
                            let me = &snapshot.players[local_player.index().min(snapshot.players.len().saturating_sub(1))];
                            let won = if snapshot.mode == GameMode::CoopVsAi {
                                !me.eliminated
                            } else if snapshot.mode == GameMode::TugOfWar {
                                winner.tug_side() == local_player.tug_side()
                            } else {
                                winner == *local_player
                            };
                            MatchOutcomeStats {
                                won,
                                wave: snapshot.wave,
                                kills: me.enemies_killed,
                                towers_built: me.towers_built,
                                units_sent: me.units_sent,
                                research_tier: me.research_tier,
                                theme: snapshot.theme,
                            }
                        })
                    }
                }
                None => None,
            };
            if let Some(outcome) = outcome_opt {
                self.match_reward_recorded = true;
                self.profile.record_match(outcome);
                self.persist_profile();
            }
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
        let mut toast: Option<String> = None;
        match driver {
            MatchDriver::Solo { sim, .. } => {
                if let Err(err) = sim.toggle_pause_for(PlayerId::P1) {
                    toast = Some(err.to_string());
                }
            }
            MatchDriver::LanHost { sim, net, .. } => {
                if !sim.paused_players.is_empty() && !sim.paused_players.contains(&PlayerId::P1) {
                    toast = Some("Паузу поставил другой игрок — снять её может только он".to_string());
                } else {
                    match sim.toggle_pause_for(PlayerId::P1) {
                        Ok(()) => net.broadcast(NetPacket::Snapshot(sim.snapshot())),
                        Err(err) => toast = Some(err.to_string()),
                    }
                }
            }
            MatchDriver::LanGuest {
                net,
                local_player,
                snapshot,
                ..
            } => {
                let i_paused = snapshot.paused_players.contains(local_player);
                if !snapshot.paused_players.is_empty() && !i_paused {
                    toast = Some("Паузу поставил другой игрок — снять её может только он".to_string());
                } else {
                    net.send(NetPacket::SetPause { paused: !i_paused });
                }
            }
        }
        if let Some(t) = toast {
            self.set_toast(t);
        }
    }

    fn set_local_pause(&mut self, paused: bool) {
        let Some(driver) = &mut self.match_driver else {
            return;
        };
        let mut toast: Option<String> = None;
        match driver {
            MatchDriver::Solo { sim, .. } => {
                if let Err(err) = sim.set_pause_for(PlayerId::P1, paused) {
                    toast = Some(err.to_string());
                }
            }
            MatchDriver::LanHost { sim, net, .. } => {
                match sim.set_pause_for(PlayerId::P1, paused) {
                    Ok(()) => net.broadcast(NetPacket::Snapshot(sim.snapshot())),
                    Err(err) => toast = Some(err.to_string()),
                }
            }
            MatchDriver::LanGuest { net, .. } => {
                net.send(NetPacket::SetPause { paused });
            }
        }
        if let Some(t) = toast {
            self.set_toast(t);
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
            biome: lobby.biome,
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
        let raw_dt = ctx.input(|i| i.unstable_dt).max(0.0005);
        let inst_fps = (1.0 / raw_dt).clamp(1.0, 240.0);
        if self.ui_time > 0.25 && raw_dt < 0.25 {
            self.fps_ewma = self.fps_ewma * 0.88 + inst_fps * 0.12;
        }
        let dt = raw_dt.clamp(0.001, 0.05);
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
        if self.show_settings {
            self.ui_settings_modal(ctx);
        }
        if self.show_profile_modal {
            self.ui_profile_modal(ctx);
        }
        if self.show_messages_modal {
            self.ui_messages_modal(ctx);
        }
        if self.show_currency_modal {
            self.ui_currency_modal(ctx);
        }
        if self.show_skin_shop {
            let act = crate::ui_shop::show_skin_shop_modal(
                ctx,
                &mut self.show_skin_shop,
                &self.profile,
                &self.assets,
                self.ui_time,
            );
            match act {
                crate::ui_shop::ShopAction::BuyAndEquip(skin) => {
                    match self.profile.purchase_skin(skin) {
                        Ok(()) => {
                            self.persist_profile();
                            self.sync_equipped_skin_to_network();
                            self.set_toast(format!("Куплен и надет скин: {}", skin.display_name()));
                        }
                        Err(err) => self.set_toast(err),
                    }
                }
                crate::ui_shop::ShopAction::Equip(skin) => {
                    if self.profile.equip_skin(skin) {
                        self.persist_profile();
                        self.sync_equipped_skin_to_network();
                        self.set_toast(format!("Надет скин 2077: {}", skin.display_name()));
                    }
                }
                crate::ui_shop::ShopAction::OpenCurrencyExchange => {
                    self.show_skin_shop = false;
                    self.show_currency_modal = true;
                }
                crate::ui_shop::ShopAction::None => {}
            }
        }
        if self.show_network_modal {
            self.ui_network_modal(ctx);
        }
        if !matches!(self.screen, AppScreen::InGame) {
            if let Some((msg, _)) = &self.toast_msg {
                let scr = ctx.screen_rect();
                let ui_s = (scr.width() / 1920.0).clamp(0.75, 1.25);
                let pill_r = Rect::from_center_size(
                    Pos2::new(scr.center().x, scr.top() + 104.0 * ui_s),
                    Vec2::new(460.0 * ui_s, 36.0 * ui_s),
                );
                let tp = ctx.layer_painter(egui::LayerId::new(
                    egui::Order::Tooltip,
                    egui::Id::new("menu_toast_pill"),
                ));
                draw_chamfer_panel(
                    &tp,
                    pill_r,
                    8.0 * ui_s,
                    Color32::from_rgba_unmultiplied(10, 26, 46, 236),
                    ACCENT_CYAN,
                    false,
                );
                tp.text(
                    pill_r.center(),
                    Align2::CENTER_CENTER,
                    msg,
                    FontId::proportional(14.5 * ui_s),
                    TEXT_PRIMARY,
                );
            }
        }

        // Optional automated screenshot overlay trigger (BASTION_OVERLAY=research|tower|pause|victory|settings|help)
        if self.shot_path.is_some() && !self.shot_requested && self.ui_time >= (self.shot_delay - 0.35).max(0.2) {
            if let Ok(ov) = std::env::var("BASTION_OVERLAY") {
                match ov.trim().to_ascii_lowercase().as_str() {
                    "research" => {
                        if let Some(MatchDriver::Solo { sim, .. }) = &mut self.match_driver {
                            sim.players[0].branch_levels = [2, 1, 1, 1, 1, 0, 1, 0, 0, 0];
                            sim.players[0].unlocked_techs = [true, true, false, false, false, false];
                            sim.players[0].tech_damage_bonus[0] = 2;
                            sim.players[0].tech_damage_bonus[1] = 1;
                            sim.players[0].research_tier = 2;
                            for nid in [1usize, 5, 6, 7, 8, 9, 67, 68, 69, 82, 83, 84, 86, 89, 90] {
                                sim.players[0].constellation_unlocked[nid] = true;
                            }
                            sim.players[0].gold = 19_450_000_000;
                            sim.players[0].active_tech = Some(ActiveTechResearch {
                                branch: TechBranch::Robotics,
                                target_level: 1,
                                remaining_sec: 3.4,
                                total_sec: 6.0,
                            });
                        }
                        self.selected_tech_branch = TechBranch::Robotics;
                        self.research_tab = 0;
                        self.selected_skill_node = 30;
                        self.selected_research_node = Some(4);
                        self.research_tab_bonus = false;
                        self.show_research = true;
                    }
                    "superweapon" => {
                        if let Some(MatchDriver::Solo { sim, .. }) = &mut self.match_driver {
                            sim.players[0].gold = 1_100_000;
                            let _ = sim.apply_action(
                                PlayerId::P1,
                                PlayerAction::SendUnit {
                                    kind: UnitKind::Tank,
                                    target: Some(PlayerId::P2),
                                    lane: 0,
                                },
                            );
                            let _ = sim.apply_action(
                                PlayerId::P1,
                                PlayerAction::LaunchSuperweapon {
                                    target: Some(PlayerId::P2),
                                },
                            );
                            sim.step(1.2);
                            // Preview mid-flight descent on P2 + detonation effect on P1 citadel center for crisp inspection
                            let (bx, by) = crate::map::dual_waypoints(sim.config.layout, PlayerId::P1)
                                .last()
                                .copied()
                                .unwrap_or((6.0, 6.0));
                            sim.effects.push(crate::model::VisualEffect {
                                kind: crate::model::EffectKind::SuperweaponImpact {
                                    x: bx,
                                    y: by,
                                    radius: 5.5,
                                    arena: PlayerId::P1,
                                    theme: sim.config.theme,
                                },
                                color_idx: sim.config.theme.epoch_index() as u8,
                                ttl: 1.0,
                                max_ttl: 1.5,
                            });
                            sim.players[0].gold = 1_050_000;
                            sim.players[0].superweapon_cd = 0.0;
                        }
                    }
                    "tower" => {
                        if let Some(MatchDriver::Solo { sim, .. }) = &mut self.match_driver {
                            sim.players[0].unlocked_techs = [true, true, true, false, false, false];
                            sim.players[0].tech_damage_bonus[1] = 1;
                            sim.players[0].research_tier = 3;
                            sim.players[0].gold = 620;
                            if let Some(t) = sim.towers.iter().find(|t| t.owner == PlayerId::P1) {
                                self.selected_tower_id = Some(t.id);
                            }
                        }
                    }
                    "farm" => {
                        if let Some(MatchDriver::Solo { sim, .. }) = &mut self.match_driver {
                            sim.players[0].gold = 15_000;
                            let candidates = crate::map::bot_candidate_spots_with_players(
                                sim.config.mode,
                                sim.config.layout,
                                sim.players.len(),
                                PlayerId::P1,
                            );
                            let mut built = 0;
                            for (fx, fy) in candidates {
                                if built >= 5 {
                                    break;
                                }
                                if (fx - 6.0).abs() + (fy - 6.0).abs() > 0.0 {
                                    let too_close = sim.farms.iter().any(|f| (f.x - fx).hypot(f.y - fy) < 1.35);
                                    if too_close {
                                        continue;
                                    }
                                    if sim.apply_action(PlayerId::P1, PlayerAction::BuildFarm { x: fx, y: fy }).is_ok() {
                                        if let Some(last_id) = sim.farms.last().map(|f| f.id) {
                                            for _ in 0..built {
                                                let _ = sim.apply_action(PlayerId::P1, PlayerAction::UpgradeFarm { farm_id: last_id });
                                            }
                                        }
                                        built += 1;
                                    }
                                }
                            }
                            if let Some(f) = sim.farms.iter().find(|f| f.owner == PlayerId::P1 && f.level == 4).or_else(|| sim.farms.last()) {
                                self.selected_farm_id = Some(f.id);
                                self.selected_tower_id = None;
                            }
                        }
                    }
                    "pause" => {
                        if let Some(MatchDriver::Solo { sim, .. }) = &mut self.match_driver {
                            let _ = sim.set_pause_for(PlayerId::P1, true);
                        }
                    }
                    "victory" => {
                        if let Some(MatchDriver::Solo { sim, .. }) = &mut self.match_driver {
                            sim.winner = Some(PlayerId::P1);
                            sim.players[0].enemies_killed = sim.players[0].enemies_killed.max(48);
                            sim.players[0].units_sent = sim.players[0].units_sent.max(14);
                        }
                    }
                    "settings" => {
                        self.settings_draft = self.profile.settings.clone();
                        self.show_settings = true;
                    }
                    "help" => {
                        self.show_help = true;
                    }
                    "profile" => {
                        self.profile_name_draft = self.profile.name.clone();
                        self.show_profile_modal = true;
                    }
                    "messages" => {
                        self.profile.mark_all_read();
                        self.show_messages_modal = true;
                    }
                    "currency" => {
                        self.show_currency_modal = true;
                    }
                    "shop" => {
                        self.show_skin_shop = true;
                    }
                    "showcase2077" => {
                        if let Some(MatchDriver::Solo { sim, .. }) = &mut self.match_driver {
                            let _ = sim.apply_action(
                                PlayerId::P1,
                                PlayerAction::Sandbox(SandboxCmd::SpawnUpgradeShowcase),
                            );
                            if let Some(apex) = sim.towers.iter().find(|t| t.kind == TowerKind::Rapid && t.level == 5) {
                                self.selected_tower_id = Some(apex.id);
                            }
                        }
                    }
                    "showcase1500" => {
                        if let Some(MatchDriver::Solo { sim, .. }) = &mut self.match_driver {
                            let _ = sim.apply_action(
                                PlayerId::P1,
                                PlayerAction::Sandbox(SandboxCmd::SpawnUpgradeShowcaseTheme(VisualTheme::Fantasy)),
                            );
                        }
                    }
                    "showcase2026" => {
                        if let Some(MatchDriver::Solo { sim, .. }) = &mut self.match_driver {
                            let _ = sim.apply_action(
                                PlayerId::P1,
                                PlayerAction::Sandbox(SandboxCmd::SpawnUpgradeShowcaseTheme(VisualTheme::Military)),
                            );
                        }
                    }
                    "inspect" => {
                        if let Some(MatchDriver::Solo { sim, .. }) = &mut self.match_driver {
                            if let Some(p2) = sim.players.get_mut(1) {
                                p2.gold = 950;
                            }
                            for (bx, by, k, lv) in [
                                (4.5, 3.8, TowerKind::Rapid, 3),
                                (6.8, 4.2, TowerKind::Splash, 4),
                                (9.2, 8.2, TowerKind::Sniper, 2),
                                (11.5, 4.2, TowerKind::Slow, 2),
                            ] {
                                let _ = sim.apply_action(PlayerId::P2, PlayerAction::BuildTower { x: bx, y: by, kind: k });
                                if let Some(tid) = sim.towers.last().map(|t| t.id) {
                                    for _ in 1..lv {
                                        let _ = sim.apply_action(PlayerId::P2, PlayerAction::UpgradeTower { tower_id: tid });
                                    }
                                }
                            }
                            self.target_opponent = Some(PlayerId::P2);
                            self.inspect_opponent = Some(PlayerId::P2);
                        }
                    }
                    "overlord" => {
                        if let Some(MatchDriver::Solo { sim, .. }) = &mut self.match_driver {
                            for p in &mut sim.players {
                                p.hp = 50_000;
                                p.max_hp = 50_000;
                            }
                            sim.players[0].gold = 6_500;
                            sim.wave = 9;
                            let _ = sim.apply_action(PlayerId::P1, PlayerAction::BuildTower { x: 4.5, y: 2.2, kind: TowerKind::Rapid });
                            let _ = sim.apply_action(PlayerId::P1, PlayerAction::BuildTower { x: 7.2, y: 4.2, kind: TowerKind::Sniper });
                            let _ = sim.apply_action(PlayerId::P1, PlayerAction::CallNextWave);
                            for _ in 0..1080 {
                                sim.step(1.0 / 60.0);
                            }
                        }
                    }
                    "triumvirate" => {
                        if let Some(MatchDriver::Solo { sim, .. }) = &mut self.match_driver {
                            for pid in [PlayerId::P1, PlayerId::P2, PlayerId::P3] {
                                sim.players[pid.index()].gold = 2_400;
                                let spots = crate::map::bot_candidate_spots_with_players(
                                    sim.config.mode,
                                    sim.config.layout,
                                    sim.players.len(),
                                    pid,
                                );
                                for (i, &(bx, by)) in spots.iter().step_by(spots.len().max(1) / 5).take(4).enumerate() {
                                    let k = TowerKind::ALL[i % 3];
                                    let _ = sim.apply_action(pid, PlayerAction::BuildTower { x: bx, y: by, kind: k });
                                }
                            }
                            let _ = sim.apply_action(PlayerId::P1, PlayerAction::SendUnit { kind: UnitKind::Tank, target: Some(PlayerId::P2), lane: 0 });
                            let _ = sim.apply_action(PlayerId::P2, PlayerAction::SendUnit { kind: UnitKind::Soldier, target: Some(PlayerId::P1), lane: 0 });
                            let _ = sim.apply_action(PlayerId::P3, PlayerAction::SendUnit { kind: UnitKind::Runner, target: Some(PlayerId::P1), lane: 0 });
                            for _ in 0..180 {
                                sim.step(1.0 / 60.0);
                            }
                            self.target_opponent = Some(PlayerId::P2);
                        }
                    }
                    "tug_zoom_left" => {
                        if let Some(MatchDriver::Solo { sim, .. }) = &mut self.match_driver {
                            sim.players[0].gold = 2_400;
                            sim.players[2].gold = 2_400;
                            for &(bx, by, k) in &[
                                (4.6, 3.6, TowerKind::Rapid),
                                (6.6, 5.2, TowerKind::Slow),
                                (8.6, 5.4, TowerKind::Splash),
                            ] {
                                let _ = sim.apply_action(PlayerId::P1, PlayerAction::BuildTower { x: bx, y: by, kind: k });
                            }
                            let _ = sim.apply_action(PlayerId::P1, PlayerAction::SendUnit { kind: UnitKind::Tank, target: Some(PlayerId::P2), lane: 0 });
                            let _ = sim.apply_action(PlayerId::P2, PlayerAction::SendUnit { kind: UnitKind::Soldier, target: Some(PlayerId::P1), lane: 0 });
                            for _ in 0..180 {
                                sim.step(1.0 / 60.0);
                            }
                            self.camera_zoom = 1.65;
                            self.camera_pan = Vec2::new(-280.0, 20.0);
                        }
                    }
                    "tri_280_tower" => {
                        if let Some(MatchDriver::Solo { sim, .. }) = &mut self.match_driver {
                            sim.players[0].gold = 2_400;
                            let mut spots = crate::map::bot_candidate_spots_with_players(
                                sim.config.mode,
                                sim.config.layout,
                                sim.players.len(),
                                PlayerId::P1,
                            );
                            spots.sort_by(|a, b| (a.0 + a.1).total_cmp(&(b.0 + b.1)));
                            for (i, &(bx, by)) in spots.iter().take(3).enumerate() {
                                let k = TowerKind::ALL[i % 2];
                                let _ = sim.apply_action(PlayerId::P1, PlayerAction::BuildTower { x: bx, y: by, kind: k });
                            }
                            if let Some(t) = sim.towers.iter().find(|t| t.owner == PlayerId::P1) {
                                self.selected_tower_id = Some(t.id);
                            }
                            self.camera_zoom = 2.80;
                            self.camera_pan = Vec2::new(0.0, 260.0);
                        }
                    }
                    "network" => {
                        self.show_network_modal = true;
                    }
                    _ => {}
                }
            }
        }

        if let Some(shot_path) = self.shot_path.clone() {
            let captured = ctx.input(|i| {
                i.raw.events.iter().find_map(|ev| match ev {
                    egui::Event::Screenshot { image, .. } => Some(image.clone()),
                    _ => None,
                })
            });
            if let Some(img) = captured {
                let bytes: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_array()).collect();
                if let Some(rgba) = image::RgbaImage::from_raw(img.size[0] as u32, img.size[1] as u32, bytes) {
                    let _ = rgba.save(&shot_path);
                }
                self.shot_path = None;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            } else if !self.shot_requested && self.ui_time >= self.shot_delay {
                self.shot_requested = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot);
            }
        }

        if matches!(self.screen, AppScreen::InGame) || self.shot_path.is_some() {
            // Precise ~60 FPS frame pacing (prevents driver VSync locking guests to 10-20 FPS and caps runaway 240 FPS)
            let target = Duration::from_micros(16_500);
            let spent = self.last_frame_start.elapsed();
            if spent < target {
                let remain = target - spent;
                if remain > Duration::from_millis(2) {
                    std::thread::sleep(remain - Duration::from_millis(2));
                }
                while self.last_frame_start.elapsed() < target {
                    std::hint::spin_loop();
                }
            }
            ctx.request_repaint();
        } else if matches!(self.screen, AppScreen::MainMenu) {
            let ms = match self.profile.settings.graphics {
                GraphicsQuality::High => 16,
                GraphicsQuality::Medium => 22,
                GraphicsQuality::Low => 40,
            };
            ctx.request_repaint_after(Duration::from_millis(ms));
        } else {
            ctx.request_repaint_after(Duration::from_millis(60));
        }
        self.last_frame_start = Instant::now();
    }
}

impl BastionApp {
    /// Единый космический каркас экранов 1–4: фон космоса, верхняя панель (профиль, ресурсы, иконки) и нижний рельс.
    fn draw_space_shell_chrome(
        &mut self,
        ui: &mut egui::Ui,
        sub_screen_title: Option<&str>,
    ) -> (f32, Rect, Rect, bool) {
        let screen = ui.max_rect();
        let painter = ui.painter();
        painter.rect_filled(screen, 0.0, Color32::from_rgb(3, 8, 20));

        // Cover-fit cosmic space backdrop with curved planet & stations
        let bg = &self.assets.bg_menu_space;
        let bg_sz = bg.size_vec2();
        let scr_ratio = screen.width() / screen.height().max(1.0);
        let bg_ratio = bg_sz.x / bg_sz.y.max(1.0);
        let uv = if bg_ratio > scr_ratio {
            let uvw = (scr_ratio / bg_ratio).clamp(0.05, 1.0);
            let pad = (1.0 - uvw) * 0.5;
            Rect::from_min_max(Pos2::new(pad, 0.0), Pos2::new(1.0 - pad, 1.0))
        } else {
            let uvh = (bg_ratio / scr_ratio).clamp(0.05, 1.0);
            let pad = (1.0 - uvh) * 0.5;
            Rect::from_min_max(Pos2::new(0.0, pad), Pos2::new(1.0, 1.0 - pad))
        };
        painter.image(bg.id(), screen, uv, Color32::WHITE);

        if sub_screen_title.is_some() {
            painter.rect_filled(screen, 0.0, Color32::from_rgba_unmultiplied(4, 10, 22, 118));
        }
        painter.rect_filled(
            Rect::from_min_max(screen.min, Pos2::new(screen.right(), screen.top() + screen.height() * 0.13)),
            0.0,
            Color32::from_rgba_unmultiplied(3, 9, 20, 120),
        );
        painter.rect_filled(
            Rect::from_min_max(Pos2::new(screen.left(), screen.bottom() - screen.height() * 0.18), screen.max),
            0.0,
            Color32::from_rgba_unmultiplied(3, 9, 20, 128),
        );

        let s = (screen.width() / 1920.0).min(screen.height() / 1080.0);
        let canvas = Rect::from_center_size(screen.center(), Vec2::new(1920.0, 1080.0) * s);
        let r1080 = |x: f32, y: f32, w: f32, h: f32| -> Rect {
            Rect::from_min_size(canvas.min + Vec2::new(x * s, y * s), Vec2::new(w * s, h * s))
        };
        let p1080 = |x: f32, y: f32| -> Pos2 { canvas.min + Vec2::new(x * s, y * s) };

        let cyan_edge = Color32::from_rgb(56, 178, 245);
        let cyan_bright = Color32::from_rgb(76, 224, 255);
        let panel_dark = Color32::from_rgba_unmultiplied(8, 21, 38, 224);

        // 1. Top-Left Octagonal Profile Bar
        let prof_card = r1080(96.0, 18.0, 348.0, 84.0);
        let prof_hit_r = Rect::from_min_max(p1080(24.0, 14.0), Pos2::new(prof_card.right(), prof_card.bottom()));
        let prof_resp = ui
            .interact(prof_hit_r, egui::Id::new("top_profile_open"), egui::Sense::click())
            .on_hover_text("Профиль игрока, уровень и статистика");
        if prof_resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }

        draw_menu_frame_panel(
            ui.painter(),
            prof_card,
            14.0 * s,
            panel_dark,
            if prof_resp.hovered() { cyan_bright } else { cyan_edge },
            false,
        );
        ui.painter().line_segment(
            [p1080(148.0, 102.0), p1080(426.0, 102.0)],
            Stroke::new(2.0 * s, Color32::from_rgba_unmultiplied(74, 205, 255, 195)),
        );

        let av_outer = r1080(24.0, 14.0, 118.0, 118.0);
        draw_menu_frame_panel(
            ui.painter(),
            av_outer,
            22.0 * s,
            Color32::from_rgb(10, 24, 42),
            if prof_resp.hovered() { cyan_bright } else { Color32::from_rgb(82, 196, 255) },
            true,
        );
        let av_img_r = av_outer.shrink(7.0 * s);
        ui.painter().image(
            self.assets.avatar.id(),
            av_img_r,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
        let cmask = 18.0 * s;
        let mask_col = Color32::from_rgb(10, 24, 42);
        for (c0, c1, c2) in [
            (av_img_r.left_top(), Pos2::new(av_img_r.left() + cmask, av_img_r.top()), Pos2::new(av_img_r.left(), av_img_r.top() + cmask)),
            (av_img_r.right_top(), Pos2::new(av_img_r.right() - cmask, av_img_r.top()), Pos2::new(av_img_r.right(), av_img_r.top() + cmask)),
            (av_img_r.right_bottom(), Pos2::new(av_img_r.right() - cmask, av_img_r.bottom()), Pos2::new(av_img_r.right(), av_img_r.bottom() - cmask)),
            (av_img_r.left_bottom(), Pos2::new(av_img_r.left() + cmask, av_img_r.bottom()), Pos2::new(av_img_r.left(), av_img_r.bottom() - cmask)),
        ] {
            ui.painter().add(egui::Shape::convex_polygon(vec![c0, c1, c2], mask_col, Stroke::NONE));
        }
        ui.painter().add(egui::Shape::closed_line(
            crate::ui_kit::chamfer_points(av_img_r, 17.0 * s),
            Stroke::new(1.6 * s, cyan_bright),
        ));

        let name_rect = r1080(164.0, 27.0, 260.0, 32.0);
        if self.editing_player_name {
            let edit_res = ui.put(
                name_rect,
                egui::TextEdit::singleline(&mut self.profile.name)
                    .font(FontId::proportional(21.0 * s))
                    .char_limit(18),
            );
            if edit_res.lost_focus() || ui.input(|i| i.key_pressed(Key::Enter)) {
                self.profile.sanitize();
                self.persist_profile();
                self.editing_player_name = false;
            }
        } else {
            ui.painter().text(
                Pos2::new(name_rect.left(), name_rect.center().y),
                Align2::LEFT_CENTER,
                &self.profile.name,
                FontId::proportional(23.5 * s),
                if prof_resp.hovered() { cyan_bright } else { Color32::from_rgb(236, 244, 255) },
            );
        }
        if prof_resp.clicked() && !self.editing_player_name {
            self.profile_name_draft = self.profile.name.clone();
            self.show_profile_modal = true;
        }

        ui.painter().text(
            p1080(164.0, 77.0),
            Align2::LEFT_CENTER,
            format!("Lv.{}", self.profile.level),
            FontId::proportional(19.0 * s),
            Color32::from_rgb(176, 202, 228),
        );
        let xp_bg = r1080(232.0, 72.0, 182.0, 11.0);
        ui.painter().rect_filled(xp_bg, 3.0 * s, Color32::from_rgb(12, 32, 54));
        ui.painter().rect_stroke(xp_bg, 3.0 * s, Stroke::new(1.0 * s, Color32::from_rgb(38, 108, 162)));
        let fill_frac = if self.profile.xp == 0 && self.profile.level == 1 {
            0.44
        } else {
            self.profile.xp_progress().max(0.06)
        };
        let xp_fill = Rect::from_min_size(
            xp_bg.min + Vec2::splat(1.5 * s),
            Vec2::new((xp_bg.width() - 3.0 * s) * fill_frac, xp_bg.height() - 3.0 * s),
        );
        ui.painter().rect_filled(xp_fill, 2.0 * s, Color32::from_rgb(56, 196, 255));

        // Optional sub-screen navigation: [‹ Назад] + Title plate in center-left top bar
        let mut back_clicked = false;
        if let Some(title) = sub_screen_title {
            let back_r = r1080(462.0, 18.0, 136.0, 66.0);
            let br = ui.interact(back_r, egui::Id::new("sub_back_btn"), egui::Sense::click());
            if br.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            draw_menu_frame_panel(
                ui.painter(),
                back_r,
                14.0 * s,
                if br.hovered() { Color32::from_rgb(18, 52, 88) } else { panel_dark },
                if br.hovered() { cyan_bright } else { cyan_edge },
                false,
            );
            ui.painter().text(
                back_r.center(),
                Align2::CENTER_CENTER,
                "‹  Назад",
                FontId::proportional(20.0 * s),
                Color32::from_rgb(232, 244, 255),
            );
            if br.clicked() {
                back_clicked = true;
            }

            let title_r = r1080(612.0, 18.0, 336.0, 66.0);
            draw_menu_frame_panel(ui.painter(), title_r, 14.0 * s, panel_dark, cyan_edge, false);
            ui.painter().line_segment(
                [Pos2::new(title_r.left() + 24.0 * s, title_r.top() + 2.0 * s), Pos2::new(title_r.right() - 24.0 * s, title_r.top() + 2.0 * s)],
                Stroke::new(2.0 * s, Color32::from_rgba_unmultiplied(120, 224, 255, 160)),
            );
            let fit_sz = (title_r.width() * 0.88 / (title.chars().count().max(1) as f32 * 0.60)).clamp(15.0 * s, 23.0 * s);
            ui.painter().text(
                title_r.center(),
                Align2::CENTER_CENTER,
                title,
                font_bold(fit_sz),
                Color32::from_rgb(232, 244, 255),
            );
        }

        // 2. Top-Center Resources: Gold & Crystals with interactive "+" buttons
        let mut open_currency = false;
        let gold_val = format_gold(self.profile.gold);
        let crys_val = format_gold(self.profile.crystals);
        let mut draw_res_pill = |rect: Rect, is_crystal: bool, val: &str, id_salt: &str| {
            draw_menu_frame_panel(ui.painter(), rect, 15.0 * s, panel_dark, cyan_edge, false);
            let ic_center = Pos2::new(rect.left() + 48.0 * s, rect.center().y);
            if is_crystal {
                draw_crystal_gem_icon(ui.painter(), ic_center, 22.5 * s);
            } else {
                draw_gold_hex_coin_icon(ui.painter(), ic_center, 22.5 * s);
            }
            ui.painter().text(
                Pos2::new(rect.right() - 72.0 * s, rect.center().y),
                Align2::RIGHT_CENTER,
                val,
                font_bold(29.5 * s),
                Color32::from_rgb(236, 245, 255),
            );
            let plus_r = Rect::from_center_size(Pos2::new(rect.right() - 32.0 * s, rect.center().y), Vec2::splat(36.0 * s));
            let pr = ui
                .interact(plus_r, egui::Id::new(id_salt), egui::Sense::click())
                .on_hover_text("Открыть обмен и бонусы ресурсов");
            if pr.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            let p_col = if pr.hovered() { cyan_bright } else { Color32::from_rgb(92, 186, 248) };
            let plen = 11.0 * s;
            ui.painter().line_segment(
                [plus_r.center() - Vec2::new(plen, 0.0), plus_r.center() + Vec2::new(plen, 0.0)],
                Stroke::new(3.0 * s, p_col),
            );
            ui.painter().line_segment(
                [plus_r.center() - Vec2::new(0.0, plen), plus_r.center() + Vec2::new(0.0, plen)],
                Stroke::new(3.0 * s, p_col),
            );
            if pr.clicked() {
                open_currency = true;
            }
        };
        draw_res_pill(r1080(962.0, 18.0, 274.0, 66.0), false, &gold_val, "res_gold_plus");
        draw_res_pill(r1080(1250.0, 18.0, 282.0, 66.0), true, &crys_val, "res_crystal_plus");
        if open_currency {
            self.show_currency_modal = true;
        }

        // 3. Top-Right System Strip (Friends/LAN, Messages with dynamic badge, Settings, Live Connection)
        let sys_r = r1080(1552.0, 16.0, 344.0, 70.0);
        draw_menu_frame_panel(ui.painter(), sys_r, 15.0 * s, panel_dark, cyan_edge, false);
        for div_x in [1648.0, 1732.0, 1814.0] {
            ui.painter().line_segment(
                [p1080(div_x, 28.0), p1080(div_x, 74.0)],
                Stroke::new(1.0 * s, Color32::from_rgba_unmultiplied(64, 158, 224, 55)),
            );
        }
        let icon_blue = Color32::from_rgb(84, 186, 255);
        let slot_centers = [1606.0_f32, 1690.0, 1773.0, 1854.0];

        let r_friends = ui
            .interact(
                Rect::from_center_size(p1080(slot_centers[0], 51.0), Vec2::splat(64.0 * s)),
                egui::Id::new("sys_friends"),
                egui::Sense::click(),
            )
            .on_hover_text("Комнаты и игроки по локальной сети");
        if r_friends.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        draw_icon(
            ui.painter(),
            p1080(slot_centers[0], 51.0),
            35.0 * s,
            UiIcon::Users,
            if r_friends.hovered() { cyan_bright } else { icon_blue },
        );
        if r_friends.clicked() {
            self.cleanup_network();
            self.status_msg = None;
            self.scan_rx = Some(spawn_lan_scan());
            self.screen = AppScreen::LobbyBrowser;
        }

        let unread = self.profile.unread_count() > 0;
        let r_mail = ui
            .interact(
                Rect::from_center_size(p1080(slot_centers[1], 51.0), Vec2::splat(64.0 * s)),
                egui::Id::new("sys_mail"),
                egui::Sense::click(),
            )
            .on_hover_text("Уведомления и награды");
        if r_mail.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        draw_envelope_icon(
            ui.painter(),
            p1080(slot_centers[1], 51.0),
            34.0 * s,
            if r_mail.hovered() { cyan_bright } else { icon_blue },
            unread,
        );
        if r_mail.clicked() {
            self.profile.mark_all_read();
            self.persist_profile();
            self.show_messages_modal = true;
        }

        let r_gear = ui
            .interact(
                Rect::from_center_size(p1080(slot_centers[2], 51.0), Vec2::splat(64.0 * s)),
                egui::Id::new("sys_settings"),
                egui::Sense::click(),
            )
            .on_hover_text("Настройки графики, звука и управления");
        if r_gear.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        draw_icon(
            ui.painter(),
            p1080(slot_centers[2], 51.0),
            34.0 * s,
            UiIcon::Gear,
            if r_gear.hovered() { cyan_bright } else { icon_blue },
        );
        if r_gear.clicked() {
            self.settings_draft = self.profile.settings.clone();
            self.show_settings = true;
        }

        let (lan_online, lan_desc) = self.lan_connection_state();
        let wifi_col = if lan_online {
            Color32::from_rgb(72, 232, 92)
        } else {
            Color32::from_rgb(239, 83, 80)
        };
        let r_wifi = ui
            .interact(
                Rect::from_center_size(p1080(slot_centers[3], 51.0), Vec2::splat(64.0 * s)),
                egui::Id::new("sys_conn"),
                egui::Sense::click(),
            )
            .on_hover_text(lan_desc);
        if r_wifi.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        draw_wifi_signal_icon(ui.painter(), p1080(slot_centers[3], 52.0), 34.0 * s, wifi_col);
        if !lan_online {
            let wc = p1080(slot_centers[3], 51.0);
            ui.painter().line_segment(
                [wc - Vec2::splat(11.0 * s), wc + Vec2::splat(11.0 * s)],
                Stroke::new(2.2 * s, ACCENT_RED),
            );
        }
        if r_wifi.clicked() {
            self.local_ip_cached = detect_local_ip();
            self.show_network_modal = true;
        }

        // 4. Bottom continuous cyber rail line + version footer
        let rail = vec![
            p1080(0.0, 978.0),
            p1080(340.0, 978.0),
            p1080(386.0, 1006.0),
            p1080(548.0, 1006.0),
            p1080(588.0, 1038.0),
            p1080(1332.0, 1038.0),
            p1080(1372.0, 1006.0),
            p1080(1534.0, 1006.0),
            p1080(1580.0, 978.0),
            p1080(1920.0, 978.0),
        ];
        ui.painter().add(egui::Shape::line(rail.clone(), Stroke::new(4.5 * s, Color32::from_rgba_unmultiplied(48, 168, 236, 40))));
        ui.painter().add(egui::Shape::line(rail, Stroke::new(1.5 * s, Color32::from_rgba_unmultiplied(78, 184, 245, 170))));
        ui.painter().line_segment([p1080(0.0, 990.0), p1080(328.0, 990.0)], Stroke::new(1.0 * s, Color32::from_rgba_unmultiplied(56, 146, 206, 85)));
        ui.painter().line_segment([p1080(1592.0, 990.0), p1080(1920.0, 990.0)], Stroke::new(1.0 * s, Color32::from_rgba_unmultiplied(56, 146, 206, 85)));

        ui.painter().text(
            p1080(28.0, 1026.0),
            Align2::LEFT_CENTER,
            concat!("v", env!("CARGO_PKG_VERSION"), " • LAN 2–10"),
            FontId::proportional(19.5 * s),
            Color32::from_rgb(154, 184, 214),
        );

        let content_region = Rect::from_min_max(p1080(20.0, 114.0), p1080(1900.0, 968.0));
        (s, canvas, content_region, back_clicked)
    }

    fn ui_main_menu_redesigned(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| {
            let (s, canvas, _, _) = self.draw_space_shell_chrome(ui, None);
            let r1080 = |x: f32, y: f32, w: f32, h: f32| -> Rect {
                Rect::from_min_size(canvas.min + Vec2::new(x * s, y * s), Vec2::new(w * s, h * s))
            };
            let p1080 = |x: f32, y: f32| -> Pos2 { canvas.min + Vec2::new(x * s, y * s) };
            let cyan_bright = Color32::from_rgb(76, 224, 255);
            let high_fx = self.profile.settings.graphics != GraphicsQuality::Low;

            // TOP-LEFT LOGO: Metallic Fortress Crest + BASTION CLASH
            let crest_r = r1080(30.0, 128.0, 146.0, 146.0);
            ui.painter().image(
                self.assets.logo_crest.id(),
                crest_r,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
            let draw_metallic_title = |txt: &str, pos: Pos2, align: Align2, sz: f32, main_col: Color32| {
                ui.painter().text(
                    pos + Vec2::new(0.0, 3.0 * s),
                    align,
                    txt,
                    font_bold(sz),
                    Color32::from_rgba_unmultiplied(3, 10, 22, 225),
                );
                ui.painter().text(pos, align, txt, font_bold(sz), main_col);
            };
            draw_metallic_title("BASTION", p1080(196.0, 174.0), Align2::LEFT_CENTER, 56.0 * s, Color32::from_rgb(236, 246, 255));
            draw_metallic_title("CLASH", p1080(332.0, 228.0), Align2::CENTER_CENTER, 54.0 * s, Color32::from_rgb(206, 228, 250));

            // HEADER BAR: «Выберите эпоху»
            let hd_y = 152.0_f32;
            ui.painter().line_segment([p1080(498.0, hd_y), p1080(728.0, hd_y)], Stroke::new(1.2 * s, Color32::from_rgba_unmultiplied(72, 168, 228, 120)));
            ui.painter().line_segment([p1080(1192.0, hd_y), p1080(1422.0, hd_y)], Stroke::new(1.2 * s, Color32::from_rgba_unmultiplied(72, 168, 228, 120)));
            let hdr_r = r1080(724.0, 148.0, 472.0, 52.0);
            draw_menu_frame_panel(
                ui.painter(),
                hdr_r,
                16.0 * s,
                Color32::from_rgba_unmultiplied(8, 22, 40, 200),
                Color32::from_rgba_unmultiplied(84, 198, 255, 195),
                false,
            );
            ui.painter().line_segment(
                [Pos2::new(hdr_r.left() + 42.0 * s, hdr_r.top() + 1.5 * s), Pos2::new(hdr_r.right() - 42.0 * s, hdr_r.top() + 1.5 * s)],
                Stroke::new(2.2 * s, Color32::from_rgb(132, 232, 255)),
            );
            ui.painter().text(
                hdr_r.center(),
                Align2::CENTER_CENTER,
                "Выберите эпоху",
                font_medium(24.0 * s),
                Color32::from_rgb(218, 236, 255),
            );

            // THREE EPOCH WORLD SPHERES (1500 Fantasy / 2026 Military / 2077 SciFi) WITH SMOOTH ANIMATIONS
            struct EpochSpec {
                theme: VisualTheme,
                cx: f32,
                cy: f32,
                radius: f32,
                plate: [f32; 4],
                year: &'static str,
                sub: &'static str,
            }
            const EPOCHS: [EpochSpec; 3] = [
                EpochSpec {
                    theme: VisualTheme::Fantasy,
                    cx: 392.0,
                    cy: 464.0,
                    radius: 164.0,
                    plate: [228.0, 608.0, 328.0, 92.0],
                    year: "1500 год",
                    sub: "Эпоха королей и замков",
                },
                EpochSpec {
                    theme: VisualTheme::Military,
                    cx: 960.0,
                    cy: 444.0,
                    radius: 196.0,
                    plate: [748.0, 594.0, 424.0, 110.0],
                    year: "2026 год",
                    sub: "Современный мир",
                },
                EpochSpec {
                    theme: VisualTheme::SciFi,
                    cx: 1528.0,
                    cy: 464.0,
                    radius: 164.0,
                    plate: [1364.0, 608.0, 328.0, 92.0],
                    year: "2077 год",
                    sub: "Эра технологий",
                },
            ];

            let mut clicked_theme: Option<VisualTheme> = None;
            let breath = if high_fx { 0.90 + 0.10 * (self.ui_time * 2.2).sin() } else { 1.0 };

            for (idx, ep) in EPOCHS.iter().enumerate() {
                let is_sel = self.draft_theme == ep.theme;
                let focus = self.epoch_focus[idx];
                let center = p1080(ep.cx, ep.cy);
                let rad = ep.radius * s * (1.0 + 0.03 * focus);
                let plate_r = r1080(ep.plate[0], ep.plate[1], ep.plate[2], ep.plate[3]);

                let orb_hit = ui.interact(
                    Rect::from_center_size(center, Vec2::splat(rad * 2.08)),
                    egui::Id::new(("epoch_orb_hit", idx)),
                    egui::Sense::click(),
                );
                let plate_hit = ui.interact(
                    plate_r,
                    egui::Id::new(("epoch_plate_hit", idx)),
                    egui::Sense::click(),
                );
                let hovered = orb_hit.hovered() || plate_hit.hovered();
                if hovered {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }

                // Gentle pulsing atmospheric aura (intensified smoothly when selected)
                let aura_alpha = ((42.0 + 70.0 * focus + if hovered { 24.0 } else { 0.0 }) * breath).min(145.0) as u8;
                draw_radial_glow(
                    ui.painter(),
                    center,
                    rad * (1.22 + 0.16 * focus),
                    Color32::from_rgb(56, 206, 255),
                    aura_alpha,
                );

                // Smooth continuously revolving 3D equatorial orbital rings
                let p1 = if high_fx { self.ui_time * 0.34 + idx as f32 * 1.1 } else { 0.3 + idx as f32 };
                let p2 = if high_fx { -self.ui_time * 0.21 + idx as f32 * 0.8 } else { -0.4 + idx as f32 };
                let bright_ring = is_sel || focus > 0.45;
                draw_orbital_ring_arc(ui.painter(), center, rad * 1.28, rad * 0.23, -0.10, true, bright_ring, p1, s);
                if high_fx {
                    draw_orbital_ring_arc(ui.painter(), center, rad * 1.16, rad * 0.29, 0.16, true, bright_ring, p2, s);
                }

                // 3D Diorama Sphere Image
                let orb_rect = Rect::from_center_size(center, Vec2::splat(rad * 2.04));
                ui.painter().image(
                    self.assets.epoch_orbs[idx].id(),
                    orb_rect,
                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                    Color32::WHITE,
                );
                let rim_alpha = (170.0 + 60.0 * focus).min(245.0) as u8;
                ui.painter().circle_stroke(
                    center,
                    rad * 0.99,
                    Stroke::new(
                        (2.1 + 1.2 * focus) * s,
                        Color32::from_rgba_unmultiplied(110, 224, 255, rim_alpha),
                    ),
                );
                ui.painter().circle_stroke(
                    center,
                    rad * 1.01,
                    Stroke::new(4.5 * s, Color32::from_rgba_unmultiplied(64, 198, 255, (34.0 + 38.0 * focus) as u8)),
                );

                // Front orbital rings sweeping over front of globe
                draw_orbital_ring_arc(ui.painter(), center, rad * 1.28, rad * 0.23, -0.10, false, bright_ring, p1, s);
                if high_fx {
                    draw_orbital_ring_arc(ui.painter(), center, rad * 1.16, rad * 0.29, 0.16, false, bright_ring, p2, s);
                }

                // Hexagonal Epoch Label Plate
                draw_epoch_hex_plate(ui.painter(), plate_r, focus, hovered, s);

                let year_y = plate_r.top() + plate_r.height() * 0.38;
                let sub_y = plate_r.top() + plate_r.height() * 0.72;
                let year_sz = if idx == 1 { 34.0 * s } else { 29.0 * s };
                let sub_sz = if idx == 1 { 18.0 * s } else { 15.5 * s };
                let grp_offset = if idx == 1 { 88.0 * s } else { 70.0 * s };
                let icon_pos = Pos2::new(plate_r.center().x - grp_offset, year_y);

                match idx {
                    0 => draw_icon(ui.painter(), icon_pos, 26.0 * s, UiIcon::Crown, Color32::from_rgb(218, 174, 88)),
                    1 => draw_winged_crest_icon(ui.painter(), icon_pos, 32.0 * s, cyan_bright),
                    _ => draw_icon(ui.painter(), icon_pos, 27.0 * s, UiIcon::Tech, cyan_bright),
                }

                ui.painter().text(
                    Pos2::new(plate_r.center().x - grp_offset + 28.0 * s, year_y),
                    Align2::LEFT_CENTER,
                    ep.year,
                    font_bold(year_sz),
                    if is_sel { Color32::WHITE } else { Color32::from_rgb(220, 234, 250) },
                );
                ui.painter().text(
                    Pos2::new(plate_r.center().x, sub_y),
                    Align2::CENTER_CENTER,
                    ep.sub,
                    font_medium(sub_sz),
                    if is_sel { Color32::from_rgb(186, 232, 255) } else { Color32::from_rgb(142, 176, 210) },
                );

                if orb_hit.clicked() || plate_hit.clicked() {
                    clicked_theme = Some(ep.theme);
                }
            }

            if let Some(theme) = clicked_theme {
                self.set_epoch_theme(theme);
            }

            // BOTTOM BAR: Создать комнату | Найти игру | < ► Играть > | Руководство
            if draw_menu_action_btn(ui, r1080(28.0, 846.0, 326.0, 76.0), "Создать комнату", UiIcon::Users, false, s).clicked() {
                self.start_hosting_lobby();
            }
            if draw_menu_action_btn(ui, r1080(378.0, 846.0, 260.0, 76.0), "Найти игру", UiIcon::Search, false, s).clicked() {
                self.status_msg = None;
                self.scan_rx = Some(spawn_lan_scan());
                self.screen = AppScreen::LobbyBrowser;
            }

            // Animated Chevrons flanking "Играть"
            let flash = self.epoch_arrow_flash;
            let draw_chevron = |ui: &mut egui::Ui, rect: Rect, right_dir: bool, id: &str| -> bool {
                let resp = ui.interact(rect, egui::Id::new(id), egui::Sense::click())
                    .on_hover_text(if right_dir { "Следующая эпоха" } else { "Предыдущая эпоха" });
                if resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                let col = if resp.hovered() || flash > 0.1 {
                    Color32::from_rgb(164, 246, 255)
                } else {
                    cyan_bright
                };
                let cx = rect.center().x + if right_dir { flash * 3.0 * s } else { -flash * 3.0 * s };
                let cy = rect.center().y;
                let dx = if right_dir { 9.0 * s } else { -9.0 * s };
                let dy = 15.0 * s;
                let pts = [
                    Pos2::new(cx - dx, cy - dy),
                    Pos2::new(cx + dx, cy),
                    Pos2::new(cx - dx, cy + dy),
                ];
                ui.painter().line_segment([pts[0], pts[1]], Stroke::new((6.5 + 3.0 * flash) * s, col.gamma_multiply(0.32)));
                ui.painter().line_segment([pts[1], pts[2]], Stroke::new((6.5 + 3.0 * flash) * s, col.gamma_multiply(0.32)));
                ui.painter().line_segment([pts[0], pts[1]], Stroke::new(3.6 * s, col));
                ui.painter().line_segment([pts[1], pts[2]], Stroke::new(3.6 * s, col));
                resp.clicked()
            };
            let prev_clicked = draw_chevron(ui, r1080(694.0, 860.0, 34.0, 48.0), false, "epoch_prev");
            let next_clicked = draw_chevron(ui, r1080(1192.0, 860.0, 34.0, 48.0), true, "epoch_next");
            if prev_clicked {
                let next_idx = (self.draft_theme.epoch_index() + 2) % 3;
                self.set_epoch_theme(VisualTheme::from_epoch_index(next_idx));
            }
            if next_clicked {
                let next_idx = (self.draft_theme.epoch_index() + 1) % 3;
                self.set_epoch_theme(VisualTheme::from_epoch_index(next_idx));
            }

            if draw_hero_play_btn(ui, r1080(746.0, 814.0, 428.0, 134.0), s).clicked() {
                self.screen = AppScreen::SoloSetup;
            }

            if draw_menu_action_btn(ui, r1080(1312.0, 846.0, 288.0, 76.0), "Скины 2077", UiIcon::Crown, false, s).clicked() {
                self.show_skin_shop = true;
            }

            if draw_menu_action_btn(ui, r1080(1624.0, 846.0, 268.0, 76.0), "Руководство", UiIcon::Help, true, s).clicked() {
                self.show_help = true;
            }
        });
    }
    fn ui_solo_setup(&mut self, ctx: &egui::Context) {
        use crate::menu_layout::{MenuLayout, CYAN, MUTED, PALE, PANEL_SOLID};
        let mut go_back = false;
        egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| {
            let (_, _, content_r, back_clicked) = self.draw_space_shell_chrome(ui, Some("Игра против ИИ"));
            go_back = back_clicked;
            let layout = MenuLayout::in_region(content_r, 104.0, 906.0);

            // Section 1: Game Mode cards (6 modes in 2x3 tactical grid)
            layout.section_panel(ui, [42.0, 108.0, 1588.0, 304.0], "Выберите режим игры", CYAN);
            for (index, (mode, name, description, icon)) in [
                (GameMode::PvpSend, "Отправка волн", "Защищайте базу и атакуйте соперников", UiIcon::Crosshair),
                (GameMode::RaceSurvival, "Выживание наперегонки", "Кто дольше продержится?", UiIcon::Shield),
                (GameMode::TugOfWar, "Встречный штурм", "Атакуйте и защищайтесь на двух линиях", UiIcon::Bolt),
                (GameMode::ChaosRandom, "Хаос-рулетка", "Случайные башни и события", UiIcon::Tech),
                (GameMode::Triumvirate, "Триумвират", "Каждый за себя: 3 равных фронта (1v1v1)", UiIcon::Crown),
                (GameMode::CoopVsAi, "Кооперация ИИ", "2–5 союзников · до 5 фронтов · 20 волн", UiIcon::Users),
            ].into_iter().enumerate() {
                let col = index % 3;
                let row = index / 3;
                let x = 60.0 + col as f32 * 524.0;
                let y = 156.0 + row as f32 * 124.0;
                let w = 506.0;
                let h = 114.0;
                let selected = self.draft_mode == mode;
                if layout.card(ui, [x, y, w, h], name, selected).clicked() {
                    if self.draft_mode != mode {
                        self.draft_time_limit = crate::model::MatchTimeLimit::default_for_mode(mode);
                    }
                    self.draft_mode = mode;
                    match mode {
                        GameMode::Triumvirate => self.draft_player_count = 3,
                        GameMode::CoopVsAi => {
                            self.draft_player_count = self.draft_player_count.clamp(2, 5);
                        }
                        GameMode::RaceSurvival => {}
                        _ => {
                            self.draft_player_count = self.draft_player_count.max(2);
                        }
                    }
                }
                layout.image(ui, &self.assets.art_modes[index], [x + 8.0, y + 8.0, 178.0, h - 16.0], Some(BORDER_SUBTLE));
                draw_icon(ui.painter(), layout.rect([x + 196.0, y + 12.0, 32.0, 32.0]).center(), 26.0 * layout.scale, icon, CYAN);
                layout.text(ui, [x + 234.0, y + 10.0, w - 274.0, 34.0], name, 20.0, PALE, false);
                layout.text(ui, [x + 196.0, y + 48.0, w - 210.0, 56.0], description, 15.0, MUTED, false);
                if selected {
                    layout.fill(ui, [x + w - 34.0, y + 8.0, 26.0, 26.0], CYAN);
                    draw_icon(ui.painter(), layout.rect([x + w - 34.0, y + 8.0, 26.0, 26.0]).center(), 18.0 * layout.scale, UiIcon::Check, PANEL_SOLID);
                }
            }

            // Section 2 left: Live 2.5D Isometric Map Preview (Epoch is chosen in Main Menu)
            layout.section_panel(ui, [42.0, 426.0, 766.0, 258.0], "Выберите карту", CYAN);
            draw_route_preview(&layout, ui, [62.0, 474.0, 446.0, 152.0], &self.assets, self.ui_time, self.draft_mode, self.draft_theme, self.draft_layout, self.draft_biome, self.draft_player_count);
            let route = map_name(self.draft_mode, self.draft_layout, self.draft_player_count);
            let route_index = MapLayout::ALL.iter().position(|item| *item == self.draft_layout).unwrap_or(0);
            let variable_route = !matches!(self.draft_mode, GameMode::TugOfWar | GameMode::CoopVsAi);
            let step = layout.step(ui, [62.0, 634.0, 214.0, 38.0], &route, variable_route, variable_route);
            self.draft_layout = rotate(&MapLayout::ALL, route_index, step);

            let biome_idx = BiomeKind::ALL.iter().position(|b| *b == self.draft_biome).unwrap_or(0);
            let b_step = layout.step(ui, [286.0, 634.0, 222.0, 38.0], self.draft_biome.display_name(), true, true);
            self.draft_biome = rotate(&BiomeKind::ALL, biome_idx, b_step);

            // Active Epoch summary strip from Main Menu inside Map panel
            layout.card(ui, [524.0, 474.0, 268.0, 198.0], "Эпоха боя", true);
            let orb_r = layout.rect([540.0, 492.0, 46.0, 46.0]);
            ui.painter().image(self.assets.epoch_orb(self.draft_theme).id(), orb_r, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
            ui.painter().circle_stroke(orb_r.center(), orb_r.width() * 0.49, Stroke::new(1.5 * layout.scale, CYAN));
            layout.text(ui, [594.0, 490.0, 192.0, 22.0], "Активная эпоха", 15.0, MUTED, false);
            layout.text(ui, [594.0, 514.0, 194.0, 26.0], self.draft_theme.epoch_label(), 15.2, CYAN, false);
            ui.allocate_ui_at_rect(layout.rect([540.0, 550.0, 238.0, 68.0]), |ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new(self.draft_theme.short_desc()).size(14.5 * layout.scale).color(PALE));
                });
            });
            if self.draft_theme == VisualTheme::SciFi {
                let skin_lbl = format!("Скины 2077: {}", self.profile.equipped_scifi_skin.display_name());
                if layout.button(ui, [540.0, 624.0, 236.0, 36.0], &skin_lbl, Some(UiIcon::Crown), false, true).clicked() {
                    self.show_skin_shop = true;
                }
            } else {
                layout.text(ui, [540.0, 626.0, 236.0, 30.0], "Эпоха задаётся в меню", 14.0, MUTED, false);
            }

            // Section 2 right: Expanded Battle Settings (2 clean columns)
            layout.section_panel(ui, [826.0, 426.0, 804.0, 258.0], "Боевые настройки", CYAN);
            let (min_players, max_players) = match self.draft_mode {
                GameMode::RaceSurvival => (1, MAX_PLAYERS),
                GameMode::Triumvirate => (3, 3),
                GameMode::CoopVsAi => (2, 5),
                _ => (2, MAX_PLAYERS),
            };
            self.draft_player_count = self.draft_player_count.clamp(min_players, max_players);
            layout.text(ui, [850.0, 478.0, 356.0, 26.0], "Количество игроков", 18.0, MUTED, false);
            let players = match self.draft_mode {
                GameMode::Triumvirate => "3  (ровно 1v1v1)".to_string(),
                GameMode::CoopVsAi => {
                    let (cw, ch) = crate::map::coop_dimensions(self.draft_player_count);
                    format!("{}  (2–5 · {}×{})", self.draft_player_count, cw, ch)
                }
                _ => format!("{}  ({}–10)", self.draft_player_count, min_players),
            };
            let step = layout.step(ui, [850.0, 508.0, 356.0, 42.0], &players, self.draft_player_count > min_players, self.draft_player_count < max_players);
            self.draft_player_count = self.draft_player_count.saturating_add_signed(step).clamp(min_players, max_players);
            layout.text(ui, [850.0, 568.0, 356.0, 26.0], "Сложность ботов", 18.0, MUTED, false);
            bot_difficulty(&layout, ui, [850.0, 598.0, 356.0, 42.0], &mut self.draft_difficulty, self.draft_player_count > 1);

            layout.text(ui, [1238.0, 478.0, 366.0, 26.0], "Стартовое золото", 18.0, MUTED, false);
            starting_gold(&layout, ui, [1238.0, 508.0, 366.0, 42.0], &mut self.draft_starting_gold);
            layout.text(ui, [1238.0, 568.0, 178.0, 26.0], "Здоровье базы", 18.0, MUTED, false);
            base_hp(&layout, ui, [1238.0, 598.0, 178.0, 42.0], self.draft_mode, self.draft_player_count, &mut self.draft_starting_hp);
            layout.text(ui, [1426.0, 568.0, 178.0, 26.0], "Лимит матча", 18.0, MUTED, false);
            time_limit_step(&layout, ui, [1426.0, 598.0, 178.0, 42.0], &mut self.draft_time_limit);

            // Bottom row: description + honest match parameters + direct clean Start Battle CTA
            layout.section_panel(ui, [42.0, 704.0, 1070.0, 190.0], "Описание режима и параметры матча", BORDER_STRONG);
            let description = self.draft_mode.short_desc();
            ui.allocate_ui_at_rect(layout.rect([64.0, 756.0, 590.0, 122.0]), |ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new(description).size(19.5 * layout.scale).color(PALE));
                    ui.add_space(10.0 * layout.scale);
                    ui.label(RichText::new("Лимит: 20 башен на игрока · На старте башни Ур.1 · Развитие через Древо технологий [B]").size(16.0 * layout.scale).color(MUTED));
                });
            });
            let summary = format!(
                "{}  ·  {}  ·  {} игр.",
                mode_name(self.draft_mode),
                map_name(self.draft_mode, self.draft_layout, self.draft_player_count),
                self.draft_player_count
            );
            layout.card(ui, [676.0, 754.0, 416.0, 122.0], "match_sum", false);
            layout.text(ui, [694.0, 766.0, 380.0, 32.0], &summary, 18.0, CYAN, false);
            let hp_shown = effective_starting_hp(self.draft_mode, self.draft_player_count, self.draft_starting_hp);
            layout.text(ui, [694.0, 804.0, 380.0, 28.0], &format!("База: {} HP · Золото: {} · Лимит: {}", hp_shown, self.draft_starting_gold, self.draft_time_limit.short_label()), 16.0, PALE, false);
            layout.text(ui, [694.0, 838.0, 380.0, 26.0], &format!("{} · {} · ИИ: {}", self.draft_theme.epoch_label(), self.draft_biome.display_name(), self.draft_difficulty.display_name()), 15.0, MUTED, false);

            if layout.button(ui, [1132.0, 714.0, 498.0, 96.0], "Начать бой", Some(UiIcon::Play), true, true).clicked() {
                if self.draft_mode == GameMode::Sandbox {
                    self.draft_mode = GameMode::PvpSend;
                }
                self.start_solo_match();
            }
            if layout.button(ui, [1132.0, 822.0, 498.0, 62.0], "Песочница (Автономный полигон)", Some(UiIcon::Tech), false, true).clicked() {
                self.draft_mode = GameMode::Sandbox;
                self.start_solo_match();
            }
        });
        if go_back {
            self.screen = AppScreen::MainMenu;
        }
    }

    fn ui_lobby_browser(&mut self, ctx: &egui::Context) {
        use crate::menu_layout::{MenuLayout, CYAN, GREEN, MUTED, PALE};
        let mut join = None;
        let mut back = false;
        let scanning = self.scan_rx.is_some();
        let connecting = self.client_net.is_some();
        egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| {
            let (_, _, content_r, back_clicked) = self.draw_space_shell_chrome(ui, Some("Поиск игры по LAN"));
            back = back_clicked;
            let layout = MenuLayout::in_region(content_r, 104.0, 906.0);

            // Left radar card
            layout.section_panel(ui, [42.0, 114.0, 382.0, 560.0], "Локальная сеть", CYAN);
            layout.text(
                ui,
                [60.0, 158.0, 346.0, 28.0],
                if scanning { "Поиск доступных лобби…" } else { "Поиск завершён" },
                18.5,
                MUTED,
                true,
            );
            layout.radar(ui, [62.0, 198.0, 340.0, 340.0], ctx.input(|input| input.time), scanning, self.discovered_lobbies.len());
            if scanning {
                ctx.request_repaint_after(Duration::from_millis(16));
            }
            layout.panel(ui, [62.0, 552.0, 342.0, 102.0], BORDER_STRONG);
            layout.text(ui, [80.0, 566.0, 306.0, 28.0], if scanning { "Сканирование сети…" } else { "Локальная сеть" }, 20.0, PALE, true);
            layout.text(ui, [80.0, 602.0, 306.0, 26.0], &format!("Найдено комнат: {}", self.discovered_lobbies.len()), 18.0, CYAN, true);

            // Right table card
            layout.section_panel(ui, [444.0, 114.0, 1186.0, 560.0], "Доступные комнаты (UDP 41234–41238)", CYAN);
            let columns = [
                (464.0, 249.0, "Название лобби"),
                (721.0, 216.0, "Режим"),
                (944.0, 285.0, "Эпоха / Карта"),
                (1236.0, 112.0, "Игроки"),
                (1354.0, 152.0, "Статус"),
                (1511.0, 100.0, "Пинг"),
            ];
            layout.fill(ui, [454.0, 162.0, 1166.0, 44.0], Color32::from_rgba_unmultiplied(15, 34, 56, 235));
            for (x, width, title) in columns {
                layout.text(ui, [x, 164.0, width, 40.0], title, 19.5, PALE, x >= 1236.0);
            }
            let entries = self.discovered_lobbies.as_slice();
            if entries.is_empty() {
                let empty_title = if scanning { "Ищем комнаты…" } else { "Лобби не найдено — нажмите Обновить" };
                layout.text(ui, [460.0, 346.0, 1150.0, 44.0], empty_title, 26.0, MUTED, true);
                if !scanning {
                    layout.text(ui, [460.0, 398.0, 1150.0, 36.0], "Проверьте подключение к локальной сети или введите IP комнаты вручную.", 19.0, MUTED, true);
                }
            } else {
                ui.allocate_ui_at_rect(layout.rect([454.0, 214.0, 1166.0, 444.0]), |ui| {
                    egui::ScrollArea::vertical().id_source("lan_results").max_height(444.0 * layout.scale).show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 4.0 * layout.scale;
                        for entry in entries {
                            let key = (entry.addr_ip.clone(), entry.info.tcp_port);
                            let selected = self.selected_lobby.as_ref() == Some(&key);
                            let (row, response) = ui.allocate_exact_size(vec2(1154.0, 68.0) * layout.scale, egui::Sense::click());
                            if response.clicked() {
                                self.selected_lobby = Some(key);
                            }
                            ui.painter().rect_filled(row, 4.0, if selected { Color32::from_rgb(13, 61, 93) } else { Color32::from_rgb(10, 33, 54) });
                            ui.painter().rect_stroke(row, 4.0, Stroke::new(layout.scale, if selected || response.hovered() { CYAN } else { BORDER_SUBTLE }));
                            let info = &entry.info;
                            let (status, color) = if info.in_match { ("Идёт игра", ACCENT_GOLD) } else if info.player_count >= info.max_players { ("Заполнена", ACCENT_RED) } else { ("Открыта", GREEN) };
                            let map_epoch = format!("{} · {}", theme_name(info.theme), map_name(info.mode, info.layout, info.player_count as usize));
                            let cells = [
                                (info.lobby_name.as_str(), PALE),
                                (mode_name(info.mode), PALE),
                                (map_epoch.as_str(), PALE),
                                ("", PALE), (status, color), ("", PALE),
                            ];
                            for (index, ((x, width, _), (value, color))) in columns.iter().zip(cells).enumerate() {
                                let cell = Rect::from_min_size(Pos2::new(layout.rect([*x, 0.0, 0.0, 0.0]).min.x, row.top()), vec2(*width * layout.scale, row.height()));
                                let painter = ui.painter().with_clip_rect(cell);
                                if index < 3 {
                                    painter.text(cell.left_center(), Align2::LEFT_CENTER, value, FontId::proportional(17.0 * layout.scale), color);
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

            // Bottom bar: Direct IP connect + Refresh + Join + compact status note
            layout.section_panel(ui, [444.0, 694.0, 532.0, 124.0], "Прямое подключение по IP", BORDER_STRONG);
            let input = layout.edit(ui, [462.0, 748.0, 410.0, 50.0], &mut self.manual_ip, "192.168.1.10:41235", 100);
            let direct = layout.button(ui, [884.0, 748.0, 74.0, 50.0], "›", None, false, !connecting && !self.manual_ip.trim().is_empty());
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

            if layout.button(ui, [994.0, 710.0, 256.0, 96.0], "Обновить", Some(UiIcon::Search), false, !scanning && !connecting).clicked() {
                self.scan_rx = Some(spawn_lan_scan());
            }
            let selected = self.selected_lobby.as_ref().and_then(|key| entries.iter().find(|entry| entry.addr_ip == key.0 && entry.info.tcp_port == key.1));
            let open = selected.filter(|entry| !entry.info.in_match && entry.info.player_count < entry.info.max_players);
            if layout.button(ui, [1268.0, 710.0, 362.0, 96.0], "Подключиться", Some(UiIcon::Play), true, open.is_some() && !connecting).clicked() {
                if let Some(entry) = open {
                    join = Some(format!("{}:{}", entry.addr_ip, entry.info.tcp_port));
                }
            }

            // Status note card balanced nicely below radar & direct IP without duplicating bottom rail
            layout.panel(ui, [42.0, 842.0, 1588.0, 52.0], BORDER_STRONG);
            if let Some((message, error)) = &self.status_msg {
                layout.text(ui, [64.0, 847.0, 1544.0, 42.0], message, 18.5, if *error { ACCENT_RED } else { PALE }, false);
            } else {
                layout.text(
                    ui,
                    [64.0, 847.0, 1544.0, 42.0],
                    "Убедитесь, что все участники находятся в одной локальной сети (UDP 41234–41238, TCP 41235).",
                    17.5,
                    MUTED,
                    false,
                );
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
        use crate::menu_layout::{MenuLayout, CYAN, GREEN, MUTED, PALE, PANEL_SOLID};
        let mut launch = false;
        let mut leave = false;
        let mut add_bot = false;
        let mut remove_slot = None;
        let mut changed = false;
        let Some(address) = self.host_net.as_ref().map(|net| format!("{}:{}", net.local_ip, net.tcp_port)) else {
            return;
        };
        let Some(mut lobby) = self.lobby_state.take() else {
            return;
        };
        let mut synced_theme: Option<VisualTheme> = None;

        egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| {
            let title = format!("Лобби · {}", lobby.lobby_name);
            let (_, _, content_r, back_clicked) = self.draw_space_shell_chrome(ui, Some(&title));
            leave = back_clicked;
            let layout = MenuLayout::in_region(content_r, 102.0, 914.0);

            // Top-left: Illustrated Room Settings with visual Epoch & Mode thumbnails
            layout.section_panel(ui, [30.0, 108.0, 934.0, 266.0], "Настройки комнаты", CYAN);
            layout.text(ui, [48.0, 152.0, 110.0, 34.0], "Комната:", 16.5, MUTED, false);
            changed |= layout.edit(ui, [160.0, 150.0, 274.0, 36.0], &mut lobby.lobby_name, "Название комнаты", 24).changed();
            layout.text(ui, [452.0, 152.0, 80.0, 34.0], "Золото:", 16.5, MUTED, false);
            changed |= starting_gold(&layout, ui, [534.0, 150.0, 158.0, 36.0], &mut lobby.starting_gold);
            layout.text(ui, [706.0, 152.0, 64.0, 34.0], "База:", 16.5, MUTED, false);
            changed |= base_hp(&layout, ui, [772.0, 150.0, 174.0, 36.0], lobby.mode, lobby.players.len().max(2), &mut lobby.starting_hp);

            // Visual Epoch selector cards with theme artwork + epoch orb
            for (ei, &theme) in VisualTheme::ALL.iter().enumerate() {
                let ex = 48.0 + ei as f32 * 176.0;
                let card = [ex, 198.0, 166.0, 162.0];
                let selected = lobby.theme == theme;
                if layout.card(ui, card, theme.epoch_label(), selected).clicked() && !selected {
                    lobby.theme = theme;
                    changed = true;
                    synced_theme = Some(theme);
                }
                layout.image(ui, self.assets.theme_art(theme), [ex + 6.0, 204.0, 154.0, 102.0], Some(BORDER_SUBTLE));
                let orb_r = layout.rect([ex + 12.0, 209.0, 32.0, 32.0]);
                ui.painter().image(self.assets.epoch_orb(theme).id(), orb_r, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                ui.painter().circle_stroke(orb_r.center(), orb_r.width() * 0.49, Stroke::new(1.3 * layout.scale, if selected { CYAN } else { BORDER_STRONG }));
                if selected {
                    layout.fill(ui, [ex + 134.0, 210.0, 22.0, 22.0], CYAN);
                    draw_icon(ui.painter(), layout.rect([ex + 134.0, 210.0, 22.0, 22.0]).center(), 15.0 * layout.scale, UiIcon::Check, PANEL_SOLID);
                }
                let ep_year = match theme {
                    VisualTheme::Fantasy => "1500",
                    VisualTheme::Military => "2026",
                    VisualTheme::SciFi => "2077",
                };
                let ep_sub = match theme {
                    VisualTheme::Fantasy => "Замки",
                    VisualTheme::Military => "Современный мир",
                    VisualTheme::SciFi => "Эра технологий",
                };
                layout.text(ui, [ex + 4.0, 308.0, 158.0, 22.0], ep_year, 15.5, if selected { CYAN } else { PALE }, true);
                layout.text(ui, [ex + 4.0, 330.0, 158.0, 20.0], ep_sub, 12.5, if selected { PALE } else { MUTED }, true);
            }

            // Visual Mode artwork + Map + Time Limit selector column on right inside Room Settings
            let mode_idx = GameMode::ALL.iter().position(|v| *v == lobby.mode).unwrap_or(0);
            layout.image(ui, &self.assets.art_modes[mode_idx], [582.0, 196.0, 364.0, 54.0], Some(BORDER_STRONG));
            let step = layout.step(ui, [582.0, 254.0, 364.0, 34.0], mode_name(lobby.mode), true, true);
            if step != 0 {
                let next_mode = rotate(&GameMode::ALL, mode_idx, step);
                if next_mode != lobby.mode {
                    lobby.mode = next_mode;
                    lobby.time_limit = crate::model::MatchTimeLimit::default_for_mode(next_mode);
                    changed = true;
                }
            }
            let map_idx = MapLayout::ALL.iter().position(|v| *v == lobby.layout).unwrap_or(0);
            let variable_map = !matches!(lobby.mode, GameMode::TugOfWar | GameMode::CoopVsAi);
            let step = layout.step(ui, [582.0, 292.0, 178.0, 34.0], &map_name(lobby.mode, lobby.layout, lobby.players.len().max(2)), variable_map, variable_map);
            lobby.layout = rotate(&MapLayout::ALL, map_idx, step);
            changed |= step != 0;
            let biome_idx = BiomeKind::ALL.iter().position(|b| *b == lobby.biome).unwrap_or(0);
            let b_step = layout.step(ui, [766.0, 292.0, 180.0, 34.0], lobby.biome.display_name(), true, true);
            lobby.biome = rotate(&BiomeKind::ALL, biome_idx, b_step);
            changed |= b_step != 0;
            layout.text(ui, [582.0, 331.0, 160.0, 32.0], "Лимит матча:", 16.5, MUTED, false);
            changed |= time_limit_step(&layout, ui, [748.0, 330.0, 198.0, 34.0], &mut lobby.time_limit);

            // Mid-left: Participants table + real actions
            let max_lobby_p = match lobby.mode {
                GameMode::Triumvirate => 3,
                GameMode::CoopVsAi => 5,
                _ => MAX_PLAYERS,
            };
            layout.section_panel(ui, [30.0, 388.0, 934.0, 332.0], &format!("Участники ({} / {})", lobby.players.len(), max_lobby_p), CYAN);
            layout.fill(ui, [40.0, 434.0, 914.0, 32.0], Color32::from_rgba_unmultiplied(15, 34, 56, 235));
            layout.text(ui, [90.0, 434.0, 290.0, 32.0], "Игрок", 17.5, MUTED, false);
            layout.text(ui, [392.0, 434.0, 170.0, 32.0], "Готовность", 17.5, MUTED, false);
            layout.text(ui, [576.0, 434.0, 96.0, 32.0], "Команда", 17.5, MUTED, true);
            layout.text(ui, [712.0, 434.0, 100.0, 32.0], "Пинг", 17.5, MUTED, true);
            layout.text(ui, [844.0, 434.0, 92.0, 32.0], "Действие", 17.5, MUTED, true);

            ui.allocate_ui_at_rect(layout.rect([40.0, 470.0, 914.0, 186.0]), |ui| {
                egui::ScrollArea::vertical().id_source("host_players").max_height(186.0 * layout.scale).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 3.0 * layout.scale;
                    for (slot, player) in lobby.players.iter().enumerate() {
                        let (row, _) = ui.allocate_exact_size(vec2(900.0, 36.0) * layout.scale, egui::Sense::hover());
                        ui.painter().rect_filled(row, 3.0, if player.is_host { Color32::from_rgb(13, 53, 80) } else { Color32::from_rgb(12, 34, 56) });
                        let local_y = (row.top() - layout.rect([0.0, 0.0, 0.0, 0.0]).top()) / layout.scale;
                        let role = if player.is_bot { UiIcon::Bot } else if player.is_host { UiIcon::Crown } else { UiIcon::Users };
                        draw_icon(ui.painter(), layout.rect([48.0, local_y, 34.0, 36.0]).center(), 21.0 * layout.scale, role, if player.is_host { ACCENT_GOLD } else { PALE });
                        layout.text(ui, [90.0, local_y, 292.0, 36.0], &player.name, 19.0, PALE, false);
                        layout.text(ui, [392.0, local_y, 170.0, 36.0], if player.ready { "✓ Готов" } else { "Не готов" }, 17.5, if player.ready { GREEN } else { MUTED }, false);
                        let team = match lobby.mode {
                            GameMode::TugOfWar => if PlayerId(slot as u8).tug_side() == 0 { "1" } else { "2" },
                            GameMode::Triumvirate => "Соло",
                            GameMode::CoopVsAi => "Союз",
                            _ => "—",
                        };
                        layout.text(ui, [576.0, local_y, 96.0, 36.0], team, 17.5, PALE, true);
                        let ping = if player.is_host { Some(0) } else {
                            self.host_slot_clients.get(slot).copied().flatten().and_then(|id| self.lobby_ping_ms.get(&id)).copied()
                        };
                        draw_signal(ui, layout.rect([712.0, local_y, 100.0, 36.0]), layout.scale, ping);
                        if slot > 0 && layout.button(ui, [848.0, local_y + 2.0, 82.0, 30.0], "Убрать", None, false, true).clicked() {
                            remove_slot = Some(slot);
                        }
                    }
                });
            });

            add_bot = layout.button(ui, [44.0, 666.0, 240.0, 42.0], "Добавить бота", Some(UiIcon::Bot), false, lobby.players.len() < max_lobby_p).clicked();
            bot_difficulty(&layout, ui, [302.0, 666.0, 248.0, 42.0], &mut self.draft_difficulty, true);
            if layout.button(ui, [568.0, 666.0, 210.0, 42.0], "Копировать IP", Some(UiIcon::Users), false, true).clicked() {
                ui.output_mut(|output| output.copied_text = address.clone());
                self.toast_msg = Some(("Адрес комнаты скопирован".to_string(), 3.0));
            }
            let ready_count = lobby.players.iter().filter(|p| p.ready).count();
            layout.text(ui, [786.0, 666.0, 168.0, 42.0], &format!("Готовы: {}/{}", ready_count, lobby.players.len()), 17.5, GREEN, true);

            // Right column: Chat
            layout.section_panel(ui, [984.0, 108.0, 658.0, 612.0], "Чат комнаты", CYAN);
            ui.allocate_ui_at_rect(layout.rect([1004.0, 158.0, 618.0, 480.0]), |ui| {
                egui::ScrollArea::vertical().id_source("host_chat").max_height(480.0 * layout.scale).stick_to_bottom(true).show(ui, |ui| {
                    for message in &lobby.chat {
                        ui.label(RichText::new(message).size(19.5 * layout.scale).color(PALE));
                    }
                });
            });
            let response = layout.edit(ui, [1002.0, 652.0, 560.0, 48.0], &mut self.chat_input, "Введите сообщение…", 300);
            if (layout.button(ui, [1572.0, 652.0, 54.0, 48.0], "›", None, false, !self.chat_input.trim().is_empty()).clicked()
                || response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))) && !self.chat_input.trim().is_empty() {
                let name = lobby.players.first().map(|player| player.name.as_str()).unwrap_or("Хост");
                lobby.chat.push(format!("{}: {}", name, self.chat_input.trim()));
                self.chat_input.clear();
                changed = true;
            }

            // Bottom row: Match info + Launch + Leave
            layout.section_panel(ui, [30.0, 738.0, 722.0, 172.0], "Информация о матче", BORDER_STRONG);
            draw_route_preview(&layout, ui, [48.0, 788.0, 248.0, 106.0], &self.assets, self.ui_time, lobby.mode, lobby.theme, lobby.layout, lobby.biome, lobby.players.len().max(2));
            layout.text(ui, [316.0, 790.0, 416.0, 30.0], &format!("Режим:   {}", mode_name(lobby.mode)), 19.5, PALE, false);
            layout.text(ui, [316.0, 824.0, 416.0, 30.0], &format!("{}  ·  {}", theme_name(lobby.theme), lobby.biome.display_name()), 18.0, PALE, false);
            let address_label = self.toast_msg.as_ref().map(|(message, _)| message.as_str()).unwrap_or(&address);
            layout.text(ui, [316.0, 858.0, 416.0, 30.0], &format!("Адрес:   {address_label}"), 18.5, CYAN, false);

            let can_launch = match lobby.mode {
                GameMode::Triumvirate => lobby.players.len() == 3,
                GameMode::CoopVsAi => (2..=5).contains(&lobby.players.len()),
                _ => lobby.players.len() >= 2,
            };
            let launch_hint = if !can_launch {
                match lobby.mode {
                    GameMode::Triumvirate => "В Триумвирате нужно ровно 3 участника (1v1v1)",
                    GameMode::CoopVsAi => "В Кооперации нужно от 2 до 5 участников",
                    _ => "Добавьте бота или дождитесь второго участника",
                }
            } else if lobby.players.iter().all(|player| player.ready) {
                "Начать игру"
            } else {
                "Некоторые участники ещё не готовы"
            };
            launch = layout.button(ui, [772.0, 752.0, 558.0, 144.0], "Запустить матч", Some(UiIcon::Play), true, can_launch)
                .on_hover_text(launch_hint).clicked();
            leave |= layout.button_variant(ui, [1350.0, 774.0, 292.0, 100.0], "Покинуть лобби", Some(UiIcon::Exit), ACCENT_RED, false, true).clicked();
        });

        self.lobby_state = Some(lobby);
        if let Some(t) = synced_theme {
            self.set_epoch_theme(t);
        }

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
                    lobby.players.push(LobbyPlayerInfo { slot, name: name.clone(), is_host: false, is_bot: true, bot_difficulty: self.draft_difficulty, ready: true, skin: SkinId::Standard2077 });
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
        use crate::menu_layout::{MenuLayout, CYAN, GREEN, MUTED, PALE};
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

        egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| {
            let title = format!("Лобби · {}", lobby.lobby_name);
            let (_, _, content_r, back_clicked) = self.draw_space_shell_chrome(ui, Some(&title));
            leave_clicked = back_clicked;
            let layout = MenuLayout::in_region(content_r, 102.0, 914.0);

            // Top-left: Read-only Room Settings summary
            layout.section_panel(ui, [30.0, 108.0, 934.0, 180.0], "Настройки комнаты (хост)", CYAN);
            let hp_val = effective_starting_hp(lobby.mode, lobby.players.len().max(2), lobby.starting_hp);
            for (x, y, label, value) in [
                (50.0, 160.0, "Режим:", mode_name(lobby.mode).to_string()),
                (50.0, 200.0, "Карта:", map_name(lobby.mode, lobby.layout, lobby.players.len().max(2))),
                (50.0, 240.0, "Эпоха:", theme_name(lobby.theme).to_string()),
                (510.0, 160.0, "Старт. золото:", format!("{} зол.", lobby.starting_gold)),
                (510.0, 200.0, "HP базы:", format!("{}  (башен: {})", hp_val, MAX_TOWERS_PER_PLAYER)),
                (510.0, 240.0, "Лимит матча:", lobby.time_limit.label().to_string()),
            ] {
                layout.text(ui, [x, y, 180.0, 32.0], label, 18.5, MUTED, false);
                layout.text(ui, [x + 185.0, y, 260.0, 32.0], &value, 19.5, PALE, false);
            }

            // Mid-left: Participants table
            layout.section_panel(ui, [30.0, 304.0, 934.0, 414.0], &format!("Участники ({} / {})", lobby.players.len(), lobby.max_players), CYAN);
            layout.fill(ui, [40.0, 352.0, 914.0, 34.0], Color32::from_rgba_unmultiplied(15, 34, 56, 235));
            layout.text(ui, [90.0, 353.0, 310.0, 32.0], "Игрок", 17.5, MUTED, false);
            layout.text(ui, [410.0, 353.0, 150.0, 32.0], "Роль", 17.5, MUTED, false);
            layout.text(ui, [576.0, 353.0, 110.0, 32.0], "Команда", 17.5, MUTED, true);
            layout.text(ui, [710.0, 353.0, 220.0, 32.0], "Готовность", 17.5, MUTED, false);

            ui.allocate_ui_at_rect(layout.rect([40.0, 392.0, 914.0, 310.0]), |ui| {
                egui::ScrollArea::vertical().id_source("guest_players").max_height(310.0 * layout.scale).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 3.0 * layout.scale;
                    for (idx, p) in lobby.players.iter().enumerate() {
                        let is_me = idx == my_slot;
                        let (row, _) = ui.allocate_exact_size(vec2(900.0, 38.0) * layout.scale, egui::Sense::hover());
                        ui.painter().rect_filled(row, 3.0, if is_me { Color32::from_rgb(13, 61, 93) } else { Color32::from_rgb(12, 34, 56) });
                        let local_y = (row.top() - layout.rect([0.0, 0.0, 0.0, 0.0]).top()) / layout.scale;
                        let icon = if p.is_bot { UiIcon::Bot } else if p.is_host { UiIcon::Crown } else { UiIcon::Users };
                        draw_icon(ui.painter(), layout.rect([48.0, local_y, 34.0, 38.0]).center(), 22.0 * layout.scale, icon, if p.is_host { ACCENT_GOLD } else { PALE });
                        layout.text(ui, [90.0, local_y, 310.0, 38.0], &p.name, 19.5, if is_me { CYAN } else { PALE }, false);
                        let role = if p.is_host { "Хост" } else if p.is_bot { "ИИ-бот" } else if is_me { "Вы" } else { "LAN" };
                        layout.text(ui, [410.0, local_y, 150.0, 38.0], role, 18.0, MUTED, false);
                        let team = match lobby.mode {
                            GameMode::TugOfWar => if PlayerId(idx as u8).tug_side() == 0 { "1" } else { "2" },
                            GameMode::Triumvirate => "Соло",
                            GameMode::CoopVsAi => "Союз",
                            _ => "—",
                        };
                        layout.text(ui, [576.0, local_y, 110.0, 38.0], team, 18.0, PALE, true);
                        layout.text(ui, [710.0, local_y, 220.0, 38.0], if p.ready { "✓ Готов" } else { "Ожидание" }, 18.0, if p.ready { GREEN } else { ACCENT_GOLD }, false);
                    }
                });
            });

            // Right: Lobby chat
            layout.section_panel(ui, [984.0, 108.0, 658.0, 610.0], "Чат лобби", CYAN);
            ui.allocate_ui_at_rect(layout.rect([1004.0, 158.0, 618.0, 480.0]), |ui| {
                egui::ScrollArea::vertical().id_source("guest_chat").max_height(480.0 * layout.scale).stick_to_bottom(true).show(ui, |ui| {
                    for line in &lobby.chat {
                        ui.label(RichText::new(line).size(19.5 * layout.scale).color(PALE));
                    }
                });
            });
            let resp = layout.edit(ui, [1002.0, 652.0, 560.0, 48.0], &mut self.chat_input, "Написать в комнату…", 300);
            let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            if (layout.button(ui, [1572.0, 652.0, 54.0, 48.0], "›", None, false, !self.chat_input.trim().is_empty()).clicked() || enter)
                && !self.chat_input.trim().is_empty()
            {
                chat_to_send = Some(self.chat_input.trim().to_string());
                self.chat_input.clear();
            }

            // Bottom: Match info + Ready button + Leave
            layout.section_panel(ui, [30.0, 738.0, 722.0, 172.0], "Информация о матче", BORDER_STRONG);
            draw_route_preview(&layout, ui, [48.0, 788.0, 248.0, 106.0], &self.assets, self.ui_time, lobby.mode, lobby.theme, lobby.layout, lobby.biome, lobby.players.len().max(2));
            layout.text(ui, [316.0, 796.0, 416.0, 30.0], &format!("Режим:   {}", mode_name(lobby.mode)), 19.5, PALE, false);
            layout.text(ui, [316.0, 832.0, 416.0, 30.0], &format!("{}  ·  {}", theme_name(lobby.theme), lobby.biome.display_name()), 18.0, PALE, false);
            layout.text(ui, [316.0, 868.0, 416.0, 28.0], "Ожидаем запуска матча от хоста", 18.0, MUTED, false);

            let btn_label = if my_ready { "Вы готовы (ожидание хоста)" } else { "Подтвердить готовность" };
            if layout.button(ui, [772.0, 752.0, 558.0, 144.0], btn_label, Some(if my_ready { UiIcon::Check } else { UiIcon::Play }), !my_ready, true).clicked() {
                ready_toggle = Some(!my_ready);
            }
            leave_clicked |= layout.button_variant(ui, [1350.0, 774.0, 292.0, 100.0], "Покинуть лобби", Some(UiIcon::Exit), ACCENT_RED, false, true).clicked();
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

    fn ui_in_game(&mut self, ctx: &egui::Context) {
        let Some(driver) = &self.match_driver else {
            return;
        };

        let (snap, local_player, is_solo, solo_speed) = match driver {
            MatchDriver::Solo { sim, speed, .. } => (Arc::new(sim.snapshot()), PlayerId::P1, true, *speed),
            MatchDriver::LanHost { sim, .. } => (Arc::new(sim.snapshot()), PlayerId::P1, false, 1.0),
            MatchDriver::LanGuest {
                local_player,
                snapshot,
                ..
            } => (Arc::clone(snapshot), *local_player, false, 1.0),
        };
        let is_paused = snap.paused_by.is_some() || !snap.paused_players.is_empty();
        let mut set_pause_req: Option<bool> = None;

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

        // Handle Keyboard Hotkeys (EN & RU layouts via physical/logical + Cyrillic mapping)
        let me_player = &snap.players[local_player.index()];
        let me_r_tier = me_player.research_tier;
        let is_chaos_mode = snap.mode == GameMode::ChaosRandom;
        let is_sandbox_free = snap.mode == GameMode::Sandbox
            && snap.sandbox.as_ref().is_some_and(|s| s.free_instant_build);
        let max_allowed_lv = if is_sandbox_free {
            TowerKind::MAX_LEVEL
        } else {
            me_player.max_tower_level()
        };
        let mut new_sandbox_speed: Option<f32> = None;
        let mut locked_tower_hint: Option<TowerKind> = None;
        let mut locked_upgrade_hint: Option<(u8, u8)> = None;
        let mut missing_tower_hint = false;

        let hotkey = |i: &egui::InputState, key: Key, rus_chars: &[char]| -> bool {
            if i.key_pressed(key) {
                return true;
            }
            i.events.iter().any(|ev| match ev {
                egui::Event::Key {
                    key: k,
                    physical_key: pk,
                    pressed: true,
                    repeat: false,
                    ..
                } => *k == key || *pk == Some(key),
                egui::Event::Text(txt) => txt.chars().any(|ch| {
                    let lc = ch.to_lowercase().next().unwrap_or(ch);
                    rus_chars.contains(&lc)
                }),
                _ => false,
            })
        };

        if !ctx.wants_keyboard_input() && snap.winner.is_none() {
            ctx.input(|i| {
                if hotkey(i, Key::P, &['p', 'з']) {
                    toggle_pause = true;
                } else if hotkey(i, Key::B, &['b', 'и']) {
                    self.show_research = !self.show_research;
                } else if i.key_pressed(Key::Escape) {
                    if self.show_help {
                        self.show_help = false;
                    } else if self.show_research {
                        self.show_research = false;
                    } else if self.selected_build.is_some()
                        || self.dragging_build.is_some()
                        || self.selected_farm_build
                        || self.dragging_farm
                        || self.selected_tower_id.is_some()
                        || self.selected_farm_id.is_some()
                    {
                        self.selected_build = None;
                        self.dragging_build = None;
                        self.selected_farm_build = false;
                        self.dragging_farm = false;
                        self.selected_tower_id = None;
                        self.selected_farm_id = None;
                    } else {
                        toggle_pause = true;
                    }
                } else if !is_paused && !self.show_research {
                    let key_map = [
                        (Key::Num1, '1', TowerKind::Rapid),
                        (Key::Num2, '2', TowerKind::Slow),
                        (Key::Num3, '3', TowerKind::Splash),
                        (Key::Num4, '4', TowerKind::Tesla),
                        (Key::Num5, '5', TowerKind::Sniper),
                        (Key::Num6, '6', TowerKind::Venom),
                    ];
                    for (k, ch, kind) in key_map {
                        if hotkey(i, k, &[ch]) {
                            self.selected_farm_build = false;
                            if !is_chaos_mode && !is_sandbox_free && !me_player.is_tower_unlocked(kind) {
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
                    if hotkey(i, Key::Num7, &['7']) {
                        self.selected_build = None;
                        self.selected_tower_id = None;
                        self.selected_farm_id = None;
                        self.selected_farm_build = !self.selected_farm_build;
                    }
                    if i.key_pressed(Key::Tab) {
                        if snap.mode == GameMode::TugOfWar {
                            self.selected_lane = 1 - self.selected_lane;
                        } else if snap.mode.allows_sending() {
                            let living: Vec<PlayerId> = snap
                                .players
                                .iter()
                                .filter(|p| p.id != local_player && !p.eliminated)
                                .map(|p| p.id)
                                .collect();
                            if !living.is_empty() {
                                let next = self
                                    .target_opponent
                                    .and_then(|cur| living.iter().position(|id| *id == cur))
                                    .map_or(0, |idx| (idx + 1) % living.len());
                                self.target_opponent = Some(living[next]);
                            }
                        }
                    }
                }
            });
        }

        let mut pending_actions: Vec<PlayerAction> = Vec::new();
        if !ctx.wants_keyboard_input() && snap.winner.is_none() && !is_paused {
            ctx.input(|i| {
                if snap.mode.allows_sending() || snap.mode == GameMode::Sandbox {
                    let unit_keys = [
                        (Key::Q, 'q', 'й', UnitKind::Scout),
                        (Key::W, 'w', 'ц', UnitKind::Soldier),
                        (Key::E, 'e', 'у', UnitKind::Swarm),
                        (Key::R, 'r', 'к', UnitKind::Runner),
                        (Key::A, 'a', 'ф', UnitKind::Tank),
                        (Key::S, 's', 'ы', UnitKind::Healer),
                        (Key::D, 'd', 'в', UnitKind::Specter),
                        (Key::F, 'f', 'а', UnitKind::Boss),
                        (Key::V, 'v', 'м', UnitKind::Overlord),
                    ];
                    for (k, ch_en, ch_ru, kind) in unit_keys {
                        if hotkey(i, k, &[ch_en, ch_ru]) {
                            if snap.mode == GameMode::Sandbox {
                                let (sx, sy) = snap
                                    .sandbox
                                    .as_ref()
                                    .and_then(|s| s.custom_waypoints.first().copied())
                                    .unwrap_or((0.5, 2.0));
                                pending_actions.push(PlayerAction::Sandbox(SandboxCmd::SpawnUnitAt {
                                    kind,
                                    x: sx,
                                    y: sy,
                                    target: PlayerId::P1,
                                }));
                            } else {
                                pending_actions.push(PlayerAction::SendUnit {
                                    kind,
                                    target: self.target_opponent,
                                    lane: self.selected_lane,
                                });
                            }
                            break;
                        }
                    }
                }
                if (is_solo || matches!(snap.mode, GameMode::RaceSurvival | GameMode::CoopVsAi))
                    && i.key_pressed(Key::Space)
                {
                    pending_actions.push(PlayerAction::CallNextWave);
                }

                if hotkey(i, Key::Z, &['z', 'я']) {
                    pending_actions.push(PlayerAction::UseAbility(AbilityKind::OrbitalStrike));
                } else if hotkey(i, Key::C, &['c', 'с']) {
                    pending_actions.push(PlayerAction::UseAbility(AbilityKind::CryoStorm));
                } else if hotkey(i, Key::V, &['v', 'м']) {
                    pending_actions.push(PlayerAction::UseAbility(AbilityKind::TowerOverdrive));
                } else if hotkey(i, Key::G, &['g', 'п']) {
                    pending_actions.push(PlayerAction::UpgradeEconomy);
                } else if hotkey(i, Key::H, &['h', 'р']) {
                    pending_actions.push(PlayerAction::RepairBase);
                } else if hotkey(i, Key::K, &['k', 'л']) {
                    pending_actions.push(PlayerAction::LaunchSuperweapon {
                        target: self.target_opponent,
                    });
                }

                let action_tid = self.selected_tower_id.or(self.hovered_tower_id);
                let action_fid = self.selected_farm_id.or(self.hovered_farm_id);
                if hotkey(i, Key::U, &['u', 'г']) {
                    if let Some(tid) = action_tid {
                        if let Some(t) = snap.towers.iter().find(|t| t.id == tid && t.owner == local_player) {
                            if t.kind.upgrade_cost(t.level).is_some() && t.level >= max_allowed_lv {
                                locked_upgrade_hint = Some((t.level + 1, me_r_tier));
                            } else {
                                pending_actions.push(PlayerAction::UpgradeTower { tower_id: tid });
                            }
                        }
                    } else if let Some(fid) = action_fid {
                        pending_actions.push(PlayerAction::UpgradeFarm { farm_id: fid });
                    } else {
                        missing_tower_hint = true;
                    }
                } else if hotkey(i, Key::X, &['x', 'ч']) || i.key_pressed(Key::Delete) {
                    if let Some(tid) = action_tid {
                        pending_actions.push(PlayerAction::SellTower { tower_id: tid });
                        if self.selected_tower_id == Some(tid) {
                            self.selected_tower_id = None;
                        }
                    } else if let Some(fid) = action_fid {
                        pending_actions.push(PlayerAction::SellFarm { farm_id: fid });
                        if self.selected_farm_id == Some(fid) {
                            self.selected_farm_id = None;
                        }
                    } else {
                        missing_tower_hint = true;
                    }
                } else if hotkey(i, Key::T, &['t', 'е']) {
                    if let Some(tid) = action_tid {
                        if let Some(t) = snap.towers.iter().find(|t| t.id == tid && t.owner == local_player) {
                            pending_actions.push(PlayerAction::SetTargeting {
                                tower_id: tid,
                                priority: t.priority.next(),
                            });
                        }
                    } else {
                        missing_tower_hint = true;
                    }
                }
            });
        }
        if let Some(lk) = locked_tower_hint {
            self.selected_research_node = Some(lk.required_research_tier());
            self.research_tab_bonus = false;
            if let Some(b) = crate::ui_research::tower_unlock_branch(lk) {
                self.selected_tech_branch = b;
                self.research_tab = 0;
            } else {
                self.research_tab = 1;
            }
            self.show_research = true;
            self.set_toast(format!(
                "Откройте «{}» в Древе исследований [B] (Тир {})!",
                snap.theme.tower_name(lk),
                lk.required_research_tier()
            ));
        } else if let Some((next_lv, cur_t)) = locked_upgrade_hint {
            self.show_research = true;
            self.set_toast(format!(
                "Для улучшения до Ур.{} изучите ветку технологий в Древе [B] (открыто {}/6)!",
                next_lv, cur_t
            ));
        } else if missing_tower_hint {
            self.set_toast("Кликните или наведите курсор на свою башню");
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
            .frame(egui::Frame::none().fill(Color32::from_rgb(8, 17, 30)))
            .show(ctx, |ui| {
                let hud = MenuLayout::strip(ui);
                let pct = ((me.hp.max(0) as f32 / me.max_hp.max(1) as f32) * 100.0).round() as i32;
                let health = (me.hp as f32 / me.max_hp.max(1) as f32).clamp(0.0, 1.0);
                hud.panel(ui, [12.0, 7.0, 360.0, 76.0], CYAN);
                hud.image(ui, &self.assets.avatar, [22.0, 13.0, 64.0, 64.0], Some(CYAN));
                hud.text(ui, [98.0, 12.0, 262.0, 27.0], &me.name, 22.0, PALE, false);
                hud.text(ui, [98.0, 39.0, 262.0, 22.0], &format!("Здоровье базы: {pct}% ({}/{})", format_compact_hp(me.hp.max(0) as f32), format_compact_hp(me.max_hp as f32)), 16.5, MUTED, false);
                hud.fill(ui, [98.0, 67.0, 256.0, 8.0], Color32::from_rgb(18, 46, 56));
                hud.fill(ui, [98.0, 67.0, 256.0 * health, 8.0], if health > 0.35 { GREEN } else { ACCENT_RED });

                hud.panel(ui, [384.0, 7.0, 238.0, 76.0], BORDER_STRONG);
                draw_icon(ui.painter(), hud.rect([398.0, 21.0, 44.0, 44.0]).center(), 36.0 * hud.scale, UiIcon::Coin, pal.gold_color);
                hud.text(ui, [454.0, 12.0, 156.0, 38.0], &format_gold(me.gold), 32.0, pal.gold_color, false);
                let eff_inc = me.effective_income_rate();
                hud.text(ui, [454.0, 50.0, 156.0, 24.0], &format!("+{} / 6 с", format_gold(eff_inc)), 17.5, MUTED, false);
                if me.gold >= 10_000 {
                    ui.interact(hud.rect([384.0, 7.0, 238.0, 76.0]), egui::Id::new("hud_gold_exact_tip"), egui::Sense::hover())
                        .on_hover_text(format!("Точно в казне: {} зол.", format_spaced_i64(me.gold)));
                }

                hud.panel(ui, [634.0, 7.0, 356.0, 76.0], CYAN);
                draw_icon(ui.painter(), hud.rect([648.0, 14.0, 38.0, 38.0]).center(), 28.0 * hud.scale, UiIcon::Skull, PALE);
                let has_next_wave_btn = is_solo || matches!(snap.mode, GameMode::RaceSurvival | GameMode::CoopVsAi);
                let info_w: f32 = if has_next_wave_btn { 242.0 } else { 294.0 };
                let show_clock = snap.time_limit.seconds().is_some() || snap.mode == GameMode::TugOfWar;
                if show_clock {
                    hud.text(ui, [688.0, 11.0, 122.0, 32.0], &format!("Волна {}", snap.wave), 24.5, PALE, false);
                    let (clock_txt, clock_col) = if let Some(limit_secs) = snap.time_limit.seconds() {
                        let rem = (limit_secs - snap.elapsed).max(0.0).ceil() as u32;
                        let col = if rem <= 60 {
                            ACCENT_RED
                        } else if rem <= 180 {
                            ACCENT_GOLD
                        } else {
                            CYAN
                        };
                        (format!("⏳ {:02}:{:02}", rem / 60, rem % 60), col)
                    } else {
                        let el = snap.elapsed.max(0.0) as u32;
                        (format!("⏱ {:02}:{:02}", el / 60, el % 60), MUTED)
                    };
                    hud.text(ui, [804.0, 13.0, (info_w - 116.0).max(96.0), 28.0], &clock_txt, 20.0, clock_col, false);
                } else {
                    hud.text(ui, [688.0, 11.0, info_w, 34.0], &format!("Волна {}", snap.wave), 27.0, PALE, true);
                }
                let seconds = snap.wave_timer.max(0.0).ceil() as u32;
                if snap.mode == GameMode::TugOfWar {
                    let siege = crate::model::tug_siege_status(snap.elapsed, snap.time_limit);
                    hud.text(ui, [688.0, 45.0, 82.0, 30.0], &format!("{:02}:{:02}", seconds / 60, seconds % 60), 22.0, CYAN, false);
                    let heal_pct = (siege.heal_mult * 100.0).round() as i32;
                    let badge_txt = format!("Хил {}% · x{:.1}", heal_pct, siege.breach_mult);
                    let badge_col = if siege.phase >= 4 {
                        ACCENT_RED
                    } else if siege.phase >= 2 {
                        ACCENT_GOLD
                    } else {
                        MUTED
                    };
                    hud.text(ui, [770.0, 47.0, (info_w - 82.0).max(120.0), 26.0], &badge_txt, 15.5, badge_col, false);
                    let tip_rect = hud.rect([634.0, 7.0, 294.0, 76.0]);
                    if ui.rect_contains_pointer(tip_rect) {
                        egui::show_tooltip_text(
                            ui.ctx(),
                            egui::Id::new("hud_tug_siege_tip"),
                            format!(
                                "Встречный штурм — Фаза {}: {}
• Интервал волн: {:.1}с
• Урон по цитадели: x{:.2} (отправка ещё x1.4)
• Эффективность лечения: {}%
• Лимит матча: {}",
                                siege.phase + 1,
                                siege.label,
                                siege.wave_interval,
                                siege.breach_mult,
                                heal_pct,
                                snap.time_limit.label()
                            ),
                        );
                    }
                } else {
                    hud.text(ui, [688.0, 45.0, info_w, 32.0], &format!("{:02}:{:02}", seconds / 60, seconds % 60), 25.0, CYAN, true);
                }
                if has_next_wave_btn
                    && hud.button(ui, [934.0, 22.0, 46.0, 46.0], "»", None, false, can_act)
                        .on_hover_text("Следующая волна [Пробел]")
                        .clicked()
                {
                    pending_actions.push(PlayerAction::CallNextWave);
                }

                let farm_rate: i64 = snap
                    .farms
                    .iter()
                    .filter(|f| f.owner == local_player)
                    .map(|f| me.effective_farm_income(f.level))
                    .sum();
                hud.panel(ui, [1002.0, 7.0, 266.0, 76.0], BORDER_STRONG);
                let inc_header = if farm_rate > 0 {
                    format!("Доход · Фермы +{} / 12 с", format_gold(farm_rate))
                } else {
                    "Доход:".to_string()
                };
                hud.text(ui, [1018.0, 12.0, 236.0, 22.0], &inc_header, 15.0, if farm_rate > 0 { ACCENT_GOLD } else { MUTED }, false);
                draw_icon(ui.painter(), hud.rect([1018.0, 39.0, 28.0, 28.0]).center(), 24.0 * hud.scale, UiIcon::Coin, ACCENT_GOLD);
                hud.text(ui, [1052.0, 36.0, 204.0, 34.0], &format!("+{} · через {} с", format_gold(eff_inc), snap.income_timer.max(0.0).ceil() as u32), 20.0, ACCENT_GOLD, false);

                // Right System Controls cluster (unified height & baseline inside top HUD)
                let fps_val = self.fps_ewma.round() as i32;
                let fps_col = if fps_val >= 48 {
                    GREEN
                } else if fps_val >= 30 {
                    ACCENT_GOLD
                } else {
                    ACCENT_RED
                };
                let fps_txt = format!("{fps_val} FPS");
                if snap.chaos_event != ChaosEvent::None {
                    hud.panel(ui, [1276.0, 7.0, 128.0, 76.0], ACCENT_GOLD);
                    hud.text(ui, [1282.0, 12.0, 116.0, 66.0], snap.chaos_event.display_name(), 14.5, ACCENT_GOLD, true);
                    if is_solo {
                        if hud.button(ui, [1412.0, 15.0, 56.0, 42.0], &format!("{solo_speed:.0}×"), None, false, true)
                            .on_hover_text("Скорость игры").clicked()
                        {
                            toggle_speed = true;
                        }
                        hud.text(ui, [1412.0, 58.0, 56.0, 17.0], &fps_txt, 11.0, fps_col, true);
                    } else {
                        hud.panel(ui, [1412.0, 15.0, 56.0, 60.0], BORDER_SUBTLE);
                        let lan_dot = hud.rect([1418.0, 26.0, 10.0, 10.0]).center();
                        ui.painter().circle_filled(lan_dot, 3.6 * hud.scale, GREEN);
                        hud.text(ui, [1428.0, 19.0, 36.0, 22.0], "LAN", 13.5, CYAN, true);
                        hud.text(ui, [1414.0, 45.0, 52.0, 20.0], &fps_txt, 11.5, fps_col, true);
                    }
                    if hud.button(ui, [1474.0, 15.0, 58.0, 60.0], "", Some(UiIcon::Help), false, true)
                        .on_hover_text("Руководство и клавиши").clicked()
                    {
                        self.show_help = !self.show_help;
                    }
                    if hud.button(ui, [1538.0, 15.0, 58.0, 60.0], "", Some(if is_paused { UiIcon::Play } else { UiIcon::Pause }), false, true)
                        .on_hover_text("Пауза / продолжить [P]").clicked()
                    {
                        toggle_pause = true;
                    }
                    if hud.button_variant(ui, [1602.0, 15.0, 58.0, 60.0], "", Some(UiIcon::Exit), ACCENT_RED, false, true)
                        .on_hover_text("Выйти в меню").clicked()
                    {
                        exit_to_menu = true;
                    }
                } else {
                    hud.panel(ui, [1280.0, 7.0, 380.0, 76.0], BORDER_STRONG);
                    if is_solo {
                        if hud.button(ui, [1292.0, 16.0, 82.0, 41.0], &format_speed(solo_speed), None, false, true)
                            .on_hover_text("Скорость игры").clicked()
                        {
                            toggle_speed = true;
                        }
                        hud.text(ui, [1292.0, 58.0, 82.0, 18.0], &fps_txt, 11.5, fps_col, true);
                    } else {
                        hud.panel(ui, [1292.0, 16.0, 82.0, 58.0], BORDER_SUBTLE);
                        let lan_dot = hud.rect([1304.0, 27.0, 10.0, 10.0]).center();
                        ui.painter().circle_filled(lan_dot, 4.0 * hud.scale, GREEN);
                        hud.text(ui, [1316.0, 20.0, 48.0, 24.0], "LAN", 16.5, CYAN, true);
                        hud.text(ui, [1296.0, 46.0, 74.0, 20.0], &fps_txt, 12.5, fps_col, true);
                    }
                    if hud.button(ui, [1384.0, 16.0, 82.0, 58.0], "", Some(UiIcon::Help), false, true)
                        .on_hover_text("Руководство и клавиши").clicked()
                    {
                        self.show_help = !self.show_help;
                    }
                    if hud.button(ui, [1476.0, 16.0, 82.0, 58.0], "", Some(if is_paused { UiIcon::Play } else { UiIcon::Pause }), false, true)
                        .on_hover_text("Пауза / продолжить [P]").clicked()
                    {
                        toggle_pause = true;
                    }
                    if hud.button_variant(ui, [1568.0, 16.0, 82.0, 58.0], "", Some(UiIcon::Exit), ACCENT_RED, false, true)
                        .on_hover_text("Выйти в меню").clicked()
                    {
                        exit_to_menu = true;
                    }
                }
            });

        egui::TopBottomPanel::bottom("hud_bottom")
            .exact_height(176.0 * hud_height)
            .frame(egui::Frame::none().fill(Color32::from_rgb(8, 17, 30)))
            .show(ctx, |ui| {
                let hud = MenuLayout::strip(ui);
                let owned = snap.towers.iter().filter(|tower| tower.owner == local_player).count();
                let owned_farms = snap.farms.iter().filter(|f| f.owner == local_player).count();
                let max_t_hud = me.max_towers_limit(snap.mode);
                let max_f_hud = me.max_farms_limit(snap.mode);
                hud.panel(ui, [10.0, 6.0, 144.0, 162.0], BORDER_STRONG);
                draw_icon(ui.painter(), hud.rect([42.0, 14.0, 80.0, 44.0]).center(), 38.0 * hud.scale, UiIcon::TowerEmblem, PALE);
                hud.text(ui, [16.0, 62.0, 132.0, 30.0], &format!("{owned} / {max_t_hud}"), 24.0, PALE, true);
                hud.text(ui, [16.0, 92.0, 132.0, 22.0], "Башен", 15.5, MUTED, true);
                hud.text(ui, [16.0, 118.0, 132.0, 28.0], &format!("{owned_farms} / {max_f_hud}"), 21.0, ACCENT_GOLD, true);
                hud.text(ui, [16.0, 144.0, 132.0, 18.0], "Ферм", 14.5, MUTED, true);

                hud.panel(ui, [162.0, 6.0, 240.0, 162.0], BORDER_STRONG);
                let res_lbl = if let Some(act) = &me.active_tech {
                    format!("Изучение {:.0} с", act.remaining_sec.max(0.0).ceil())
                } else {
                    "Дерево технологий".to_string()
                };
                if hud.button(ui, [170.0, 14.0, 224.0, 44.0], &res_lbl, Some(UiIcon::Tech), me.active_tech.is_some(), true)
                    .on_hover_text(format!("Дерево исследований [B] · Созвездие {}/{} · Ветви {}/30", me.unlocked_skill_count(), crate::skill_tree::NUM_SKILL_NODES, me.total_branch_levels())).clicked()
                {
                    self.show_research = !self.show_research;
                }
                if let Some(act) = &me.active_tech {
                    let frac = (1.0 - act.remaining_sec / act.total_sec.max(0.1)).clamp(0.0, 1.0);
                    let r = hud.rect([174.0, 53.0, 216.0, 4.0]);
                    ui.painter().rect_filled(r, 2.0, Color32::from_rgb(16, 32, 50));
                    ui.painter().rect_filled(
                        Rect::from_min_size(r.min, Vec2::new(r.width() * frac, r.height())),
                        2.0,
                        ACCENT_CYAN,
                    );
                }
                hud.text(ui, [174.0, 63.0, 216.0, 22.0], "Способности командира", 16.5, ACCENT_GOLD, true);
                for (index, ability) in AbilityKind::ALL.into_iter().enumerate() {
                    let (label, icon) = match ability {
                        AbilityKind::OrbitalStrike => ("Удар", UiIcon::Crosshair),
                        AbilityKind::CryoStorm => ("Крио", UiIcon::Frost),
                        AbilityKind::TowerOverdrive => ("Форс.", UiIcon::Bolt),
                    };
                    let cost = ability.cost(wave);
                    let cooldown = me.ability_cd[ability.index()];
                    let title = if cooldown > 0.0 { format!("{:.0}с", cooldown.ceil()) } else { label.to_string() };
                    let enabled = can_act && me.gold >= cost as i64 && cooldown <= 0.0;
                    if hud.button(ui, [170.0 + index as f32 * 74.0, 92.0, 70.0, 32.0], &title, Some(icon), false, enabled)
                        .on_hover_text(format!("{} [{}] · {} зол.\n{}", ability.display_name(), ability.hotkey(), format_gold(cost as i64), ability.short_desc())).clicked()
                    {
                        pending_actions.push(PlayerAction::UseAbility(ability));
                    }
                }
                let invest = me.effective_econ_cost(econ_upgrade_cost(me.econ_level));
                if hud.button(ui, [170.0, 130.0, 108.0, 30.0], &format!("Дох. {}", format_gold(invest as i64)), None, false, can_act && me.gold >= invest as i64)
                    .on_hover_text("Инвестиция в доход [G]").clicked()
                {
                    pending_actions.push(PlayerAction::UpgradeEconomy);
                }
                let repair = base_repair_cost(wave);
                let hp_cap = me.max_hp
                    + match snap.mode {
                        GameMode::TugOfWar => 150,
                        GameMode::CoopVsAi => 15,
                        _ => 5,
                    };
                if hud.button(ui, [282.0, 130.0, 108.0, 30.0], &format!("Рем. {}", format_gold(repair as i64)), None, false,
                    can_act && me.gold >= repair as i64 && me.repair_cd <= 0.0 && me.hp < hp_cap)
                    .on_hover_text("Ремонт и укрепление базы [H]").clicked()
                {
                    pending_actions.push(PlayerAction::RepairBase);
                }

                for (index, kind) in TowerKind::ALL.into_iter().enumerate() {
                    let x = 408.0 + index as f32 * 96.0;
                    let unlocked = is_chaos_mode || is_sandbox_free || me.is_tower_unlocked(kind);
                    let selected = self.selected_build == Some(kind) || self.dragging_build == Some(kind);
                    let name = if is_chaos_mode { "Случайная" } else { snap.theme.tower_name(kind) };
                    let raw_cost = if is_chaos_mode { TowerKind::chaos_roll_cost(owned, wave) } else { kind.dynamic_build_cost(owned, wave) };
                    let cost = if is_sandbox_free { 0 } else { me.effective_tower_cost(raw_cost) };
                    let affordable = unlocked && owned < max_t_hud && me.gold >= cost as i64;
                    let card = [x, 10.0, 90.0, 154.0];
                    hud.panel(ui, card, if selected { CYAN } else if unlocked { BORDER_STRONG } else { Color32::from_rgb(44, 62, 82) });
                    let response = ui.interact(hud.rect(card), ui.make_persistent_id(("build", kind)), egui::Sense::click_and_drag());
                    let tint = if unlocked { Color32::WHITE } else { Color32::from_rgba_unmultiplied(150, 165, 185, 190) };
                    hud.sprite(ui, self.assets.tower_icon(snap.theme, kind), [x + 11.0, 20.0, 68.0, 64.0], tint);
                    hud.text(ui, [x + 6.0, 14.0, 22.0, 19.0], kind.hotkey(), 14.5, if unlocked { CYAN } else { MUTED }, true);
                    if !unlocked {
                        draw_icon(ui.painter(), hud.rect([x + 64.0, 14.0, 20.0, 20.0]).center(), 15.0 * hud.scale, UiIcon::Lock, ACCENT_GOLD);
                    }
                    ui.allocate_ui_at_rect(hud.rect([x + 3.0, 88.0, 84.0, 38.0]), |ui| {
                        ui.vertical_centered(|ui| {
                            ui.label(RichText::new(name).size(12.2 * hud.scale).color(if unlocked { PALE } else { Color32::from_rgb(174, 192, 212) }));
                        });
                    });
                    draw_icon(ui.painter(), hud.rect([x + 10.0, 132.0, 20.0, 22.0]).center(), 15.5 * hud.scale, UiIcon::Coin, if affordable { ACCENT_GOLD } else { MUTED });
                    hud.text(ui, [x + 28.0, 130.0, 56.0, 25.0], &format_gold(cost as i64), 19.0, if affordable { ACCENT_GOLD } else { Color32::from_rgb(186, 174, 128) }, true);
                    let state = if !unlocked { format!("Требуется уровень исследований {}", kind.required_research_tier()) } else if owned >= max_t_hud { "Достигнут лимит башен".to_string() } else { "Выберите карту или перетащите башню".to_string() };
                    let st1 = kind.stats(1);
                    let (_, atk_sum) = kind.attack_type_summary(1, me.splash_radius_mult(), me.skill_summary().extra_tesla_bounces as usize);
                    let tip_dmg = (st1.damage * me.effective_tower_damage_mult(kind)).round() as i64;
                    let response = response.on_hover_text(format!(
                        "{name} [{}] · {} зол.\nУрон: {} · Дальность: {:.1} · Сплеш: {}\n{state}",
                        kind.hotkey(),
                        format_gold(cost as i64),
                        format_gold(tip_dmg),
                        st1.range * me.effective_range_mult(),
                        atk_sum,
                    ));
                    if response.clicked() && can_act && !unlocked {
                        self.show_research = true;
                    } else if can_act && unlocked && owned < max_t_hud {
                        if response.drag_started() {
                            self.selected_build = None;
                            self.selected_farm_build = false;
                            self.dragging_farm = false;
                            self.dragging_build = Some(kind);
                            self.selected_tower_id = None;
                            self.selected_farm_id = None;
                        } else if response.clicked() {
                            self.selected_farm_build = false;
                            self.selected_build = (!selected).then_some(kind);
                            self.selected_tower_id = None;
                            self.selected_farm_id = None;
                        }
                    }
                }

                // Economic Building card [7]: Farm Lv I-V (+100 / 12s)
                {
                    let fx = 408.0 + 6.0 * 96.0;
                    let farm_selected = self.selected_farm_build || self.dragging_farm;
                    let farm_cost = if is_sandbox_free { 0 } else { me.effective_econ_cost(Farm::build_cost()) };
                    let farm_affordable = owned_farms < max_f_hud && me.gold >= farm_cost as i64;
                    let fcard = [fx, 10.0, 96.0, 154.0];
                    hud.panel(ui, fcard, if farm_selected { CYAN } else { ACCENT_GOLD });
                    let f_resp = ui.interact(hud.rect(fcard), ui.make_persistent_id("build_farm_card"), egui::Sense::click_and_drag());
                    hud.sprite_uv(
                        ui,
                        self.assets.farm_sheet(snap.theme),
                        [fx + 14.0, 20.0, 68.0, 64.0],
                        GameAssets::farm_uv(1),
                        vec2(160.0, 160.0),
                        if owned_farms < max_f_hud { Color32::WHITE } else { Color32::from_gray(165) },
                    );
                    hud.text(ui, [fx + 7.0, 14.0, 22.0, 19.0], "7", 14.5, ACCENT_GOLD, true);
                    hud.text(ui, [fx + 32.0, 14.0, 58.0, 18.0], &format!("{owned_farms}/{max_f_hud}"), 12.5, ACCENT_GREEN, true);
                    ui.allocate_ui_at_rect(hud.rect([fx + 3.0, 88.0, 90.0, 38.0]), |ui| {
                        ui.vertical_centered(|ui| {
                            ui.label(RichText::new(snap.theme.farm_name()).size(12.2 * hud.scale).color(ACCENT_GOLD));
                        });
                    });
                    draw_icon(ui.painter(), hud.rect([fx + 12.0, 132.0, 20.0, 22.0]).center(), 15.5 * hud.scale, UiIcon::Coin, if farm_affordable { ACCENT_GOLD } else { MUTED });
                    hud.text(ui, [fx + 30.0, 130.0, 58.0, 25.0], &format_gold(farm_cost as i64), 19.0, if farm_affordable { ACCENT_GOLD } else { Color32::from_rgb(186, 174, 128) }, true);
                    let f_tip = format!(
                        "{} [7] · {} зол.\nБазовый доход: +{} зол. / 12 с\nУровни I–V: 200 / 500 / 750 / 1 250 / 2 000\nПостроено: {}/{} · Перетащите на поле",
                        snap.theme.farm_name(),
                        format_gold(farm_cost as i64),
                        Farm::base_income(1),
                        owned_farms,
                        max_f_hud
                    );
                    let f_resp = f_resp.on_hover_text(f_tip);
                    if can_act && owned_farms < max_f_hud {
                        if f_resp.drag_started() {
                            self.selected_build = None;
                            self.dragging_build = None;
                            self.selected_farm_build = false;
                            self.dragging_farm = true;
                            self.selected_tower_id = None;
                            self.selected_farm_id = None;
                        } else if f_resp.clicked() {
                            self.selected_build = None;
                            self.dragging_build = None;
                            self.selected_farm_build = !farm_selected;
                            self.selected_tower_id = None;
                            self.selected_farm_id = None;
                        }
                    }
                }

                hud.panel(ui, [1093.0, 6.0, 569.0, 162.0], BORDER_STRONG);
                if snap.mode == GameMode::CoopVsAi {
                    let n_coop = snap.players.len().max(2);
                    let (cw, ch) = crate::map::coop_dimensions(n_coop);
                    let lanes = crate::map::coop_lane_count(n_coop);
                    hud.text(
                        ui,
                        [1107.0, 12.0, 340.0, 26.0],
                        "ШТАБ КООПЕРАЦИИ",
                        20.0,
                        ACCENT_GREEN,
                        false,
                    );
                    hud.text(
                        ui,
                        [1440.0, 14.0, 208.0, 24.0],
                        &format!("Волна {}/{} · {} фронтов ({}×{})", snap.wave, GameMode::COOP_MAX_WAVES, lanes, cw, ch),
                        14.5,
                        ACCENT_CYAN,
                        false,
                    );
                    hud.text(
                        ui,
                        [1107.0, 35.0, 540.0, 18.0],
                        "Передайте золото союзнику для совместной обороны",
                        13.5,
                        MUTED,
                        false,
                    );
                    let allies: Vec<&crate::model::PlayerState> = snap
                        .players
                        .iter()
                        .filter(|p| p.id != local_player && !p.eliminated)
                        .take(4)
                        .collect();
                    let use_grid = allies.len() > 2;
                    for (idx, ally) in allies.iter().enumerate() {
                        let (cx, cy, cw_card, ch_card) = if use_grid {
                            let col = idx % 2;
                            let row = idx / 2;
                            (
                                1104.0 + col as f32 * 276.0,
                                56.0 + row as f32 * 52.0,
                                268.0,
                                46.0,
                            )
                        } else {
                            (1104.0, 56.0 + idx as f32 * 52.0, 546.0, 46.0)
                        };
                        hud.panel(ui, [cx, cy, cw_card, ch_card], BORDER_STRONG);
                        if use_grid {
                            hud.text(
                                ui,
                                [cx + 8.0, cy + 4.0, 142.0, 18.0],
                                &ally.name,
                                13.5,
                                PALE,
                                false,
                            );
                            hud.text(
                                ui,
                                [cx + 150.0, cy + 4.0, 110.0, 18.0],
                                &format!("{} зол.", format_gold(ally.gold)),
                                13.0,
                                ACCENT_GOLD,
                                false,
                            );
                            if hud
                                .button(ui, [cx + 8.0, cy + 23.0, 122.0, 19.0], "+50 зол.", None, false, can_act && me.gold >= 50)
                                .clicked()
                            {
                                pending_actions.push(PlayerAction::TransferGold { target: ally.id, amount: 50 });
                            }
                            if hud
                                .button(ui, [cx + 138.0, cy + 23.0, 122.0, 19.0], "+150 зол.", None, false, can_act && me.gold >= 150)
                                .clicked()
                            {
                                pending_actions.push(PlayerAction::TransferGold { target: ally.id, amount: 150 });
                            }
                        } else {
                            let towers_n = snap.towers.iter().filter(|t| t.owner == ally.id).count();
                            let farms_n = snap.farms.iter().filter(|f| f.owner == ally.id).count();
                            hud.text(
                                ui,
                                [cx + 10.0, cy + 6.0, 290.0, 18.0],
                                &format!("{}  (Баш: {} · Ферм: {})", ally.name, towers_n, farms_n),
                                15.0,
                                PALE,
                                false,
                            );
                            hud.text(
                                ui,
                                [cx + 10.0, cy + 24.0, 280.0, 18.0],
                                &format!("Казна: {} зол.", format_gold(ally.gold)),
                                14.0,
                                ACCENT_GOLD,
                                false,
                            );
                            if hud
                                .button(ui, [cx + 318.0, cy + 8.0, 106.0, 30.0], "+50 зол.", None, false, can_act && me.gold >= 50)
                                .clicked()
                            {
                                pending_actions.push(PlayerAction::TransferGold { target: ally.id, amount: 50 });
                            }
                            if hud
                                .button(ui, [cx + 432.0, cy + 8.0, 106.0, 30.0], "+150 зол.", None, false, can_act && me.gold >= 150)
                                .clicked()
                            {
                                pending_actions.push(PlayerAction::TransferGold { target: ally.id, amount: 150 });
                            }
                        }
                    }
                } else {
                let is_sb = snap.mode == GameMode::Sandbox;
                let sending = snap.mode.allows_sending() || is_sb;
                let target = self.target_opponent.and_then(|id| snap.players.get(id.index())).filter(|player| !player.eliminated);
                let (sent_total, sent_mini, sent_boss) = snap.active_sent_counts(local_player);
                let label = if is_sb {
                    "Быстрый спавн врагов на карту [Q..V]".to_string()
                } else if snap.mode == GameMode::TugOfWar {
                    let lane = if self.selected_lane == 0 { "Верхняя" } else { "Нижняя" };
                    format!("Отправка ({sent_total}/{MAX_ACTIVE_SENT_TOTAL}) · {lane} [Tab]")
                } else if snap.mode == GameMode::Triumvirate {
                    let t_name = target.map(|t| t.name.as_str()).unwrap_or("—");
                    format!("Цель: {t_name} ({sent_total}/{MAX_ACTIVE_SENT_TOTAL}) [Tab]")
                } else if let Some(target) = target.filter(|_| snap.mode.allows_sending()) {
                    format!("Отправка · {} ({sent_total}/{MAX_ACTIVE_SENT_TOTAL}) [Tab]", target.name)
                } else {
                    "Отправка врагов".to_string()
                };
                hud.text(ui, [1104.0, 14.0, 358.0, 26.0], &label, 17.0, if sent_total >= MAX_ACTIVE_SENT_TOTAL && !is_sb { ACCENT_RED } else { PALE }, false);
                if snap.mode == GameMode::TugOfWar && hud.button(ui, [1545.0, 15.0, 108.0, 26.0], "Линия", None, false, can_act).clicked() {
                    self.selected_lane = 1 - self.selected_lane;
                } else if snap.mode == GameMode::Triumvirate {
                    let l_txt = if self.selected_lane == 1 { "Нексус" } else { "Фронт" };
                    if hud.button(ui, [1468.0, 15.0, 88.0, 26.0], l_txt, None, false, can_act)
                        .on_hover_text("Маршрут: прямая дорога фронта или центральный Нексус").clicked()
                    {
                        self.selected_lane = if self.selected_lane == 1 { 0 } else { 1 };
                    }
                    if let Some(t) = target {
                        if hud.button(ui, [1562.0, 15.0, 92.0, 26.0], "Обзор", None, false, true)
                            .on_hover_text("Открыть полную карту выбранного соперника").clicked()
                        {
                            self.inspect_opponent = Some(t.id);
                        }
                    }
                } else if snap.mode.allows_sending() {
                    if let Some(t) = target {
                        if hud.button(ui, [1554.0, 15.0, 100.0, 26.0], "Обзор", None, false, true)
                            .on_hover_text("Открыть полную карту базы соперника").clicked()
                        {
                            self.inspect_opponent = Some(t.id);
                        }
                    }
                }
                for (index, kind) in UnitKind::ALL.into_iter().enumerate() {
                    let x = 1102.0 + index as f32 * 62.0;
                    let cost = if is_sb { 0 } else { kind.dynamic_send_cost(wave) };
                    let under_limit = is_sb || snap.can_send_within_limit(local_player, kind);
                    let enabled = sending && can_act && under_limit && (is_sb || (me.gold >= cost as i64 && (target.is_some() || snap.mode == GameMode::TugOfWar)));
                    let card = [x, 49.0, 58.0, 108.0];
                    let response = ui.interact(hud.rect(card), ui.make_persistent_id(("send", kind)),
                        if enabled { egui::Sense::click() } else { egui::Sense::hover() });
                    let card_border = if response.hovered() && enabled {
                        CYAN
                    } else if !under_limit {
                        Color32::from_rgb(138, 52, 62)
                    } else if kind == UnitKind::Overlord {
                        Color32::from_rgb(244, 63, 94)
                    } else {
                        BORDER_STRONG
                    };
                    hud.panel(ui, card, card_border);
                    if !is_sb && kind == UnitKind::Overlord {
                        hud.text(ui, [x + 5.0, 52.0, 18.0, 18.0], kind.hotkey(), 14.0, Color32::from_rgb(254, 202, 202), false);
                        hud.text(ui, [x + 28.0, 52.0, 26.0, 18.0], &format!("{sent_boss}/{MAX_ACTIVE_SENT_BOSS}"), 12.0, if sent_boss >= MAX_ACTIVE_SENT_BOSS { ACCENT_RED } else { ACCENT_GOLD }, false);
                    } else if !is_sb && kind == UnitKind::Boss {
                        hud.text(ui, [x + 5.0, 52.0, 18.0, 18.0], kind.hotkey(), 14.0, MUTED, false);
                        hud.text(ui, [x + 28.0, 52.0, 26.0, 18.0], &format!("{sent_mini}/{MAX_ACTIVE_SENT_MINIBOSS}"), 12.0, if sent_mini >= MAX_ACTIVE_SENT_MINIBOSS { ACCENT_RED } else { ACCENT_GOLD }, false);
                    } else {
                        hud.text(ui, [x + 2.0, 52.0, 54.0, 19.0], kind.hotkey(), 15.5, if kind == UnitKind::Overlord { Color32::from_rgb(254, 202, 202) } else { MUTED }, true);
                    }
                    hud.sprite_uv(
                        ui,
                        self.assets.unit_sprite(snap.theme, kind),
                        [x + 4.0, 72.0, 50.0, 48.0],
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(0.5, 1.0)),
                        vec2(176.0, 176.0),
                        if enabled { Color32::WHITE } else { Color32::from_gray(172) },
                    );
                    hud.text(
                        ui,
                        [x + 2.0, 127.0, 54.0, 25.0],
                        if is_sb { "ТЕСТ" } else { "" },
                        13.5,
                        if is_sb { ACCENT_CYAN } else { ACCENT_GOLD },
                        true,
                    );
                    if !is_sb {
                        hud.text(ui, [x + 2.0, 127.0, 54.0, 25.0], &format_gold(cost as i64), 19.5, if enabled { ACCENT_GOLD } else { MUTED }, true);
                    }
                    let limit_line = format!(
                        "\nЛимит: Босс {sent_boss}/{MAX_ACTIVE_SENT_BOSS} · Мини {sent_mini}/{MAX_ACTIVE_SENT_MINIBOSS} · Всего {sent_total}/{MAX_ACTIVE_SENT_TOTAL}"
                    );
                    let tooltip = if is_sb {
                        format!("{} [{}] · Спавн на вход карты", snap.theme.unit_name(kind), kind.hotkey())
                    } else if !under_limit {
                        format!(
                            "{} [{}] — ЛИМИТ ИСЧЕРПАН{limit_line}\nДождитесь гибели отправленных врагов.",
                            snap.theme.unit_name(kind),
                            kind.hotkey()
                        )
                    } else if snap.mode.allows_sending() {
                        format!(
                            "{} [{}] · {} зол.\nHP {} · Награда +{} · Прорыв +{}{limit_line}",
                            snap.theme.unit_name(kind),
                            kind.hotkey(),
                            format_gold(cost as i64),
                            format_compact_hp(kind.base_stats().max_hp),
                            kind.base_stats().kill_reward,
                            kind.breach_bounty(wave)
                        )
                    } else {
                        "В выживании действуют общие волны".to_string()
                    };
                    if response.on_hover_text(tooltip).clicked() {
                        if is_sb {
                            let (sx, sy) = snap
                                .sandbox
                                .as_ref()
                                .and_then(|s| s.custom_waypoints.first().copied())
                                .unwrap_or((0.5, 2.0));
                            pending_actions.push(PlayerAction::Sandbox(SandboxCmd::SpawnUnitAt {
                                kind,
                                x: sx,
                                y: sy,
                                target: PlayerId::P1,
                            }));
                        } else {
                            pending_actions.push(PlayerAction::SendUnit { kind, target: self.target_opponent, lane: self.selected_lane });
                        }
                    }
                }
                }
            });

        // SANDBOX LEFT WORKBENCH DOCK (docked cleanly before CentralPanel so map auto-fits!)
        if snap.mode == GameMode::Sandbox {
            let mut sb_sp = solo_speed;
            let mut sb_toast: Option<String> = None;
            show_sandbox_workbench(
                ctx,
                &mut self.sandbox_ui,
                &snap,
                self.selected_tower_id,
                &mut sb_sp,
                &mut pending_actions,
                &mut sb_toast,
            );
            if (sb_sp - solo_speed).abs() > 0.01 {
                new_sandbox_speed = Some(sb_sp);
            }
            if let Some(t) = sb_toast {
                self.set_toast(t);
            }
        }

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
                        active_build_farm: !is_paused && (self.dragging_farm || self.selected_farm_build),
                        selected_tower_id: self.selected_tower_id,
                        selected_farm_id: self.selected_farm_id,
                        local_gold: my_gold,
                        pointer_pos,
                        ui_time: self.ui_time,
                        camera_zoom: self.camera_zoom,
                        camera_pan: self.camera_pan,
                    },
                );
                self.hovered_tower_id = canvas_out.hovered_tower_id;
                self.hovered_farm_id = canvas_out.hovered_farm_id;

                if !self.show_research
                    && !self.show_help
                    && !self.show_settings
                    && self.inspect_opponent.is_none()
                {
                    if canvas_out.reset_camera {
                        self.camera_zoom = 1.02;
                        self.camera_pan = Vec2::ZERO;
                    } else {
                        if canvas_out.zoom_delta.abs() > 0.1 {
                            let factor = (1.0 + canvas_out.zoom_delta * 0.0016).clamp(0.80, 1.25);
                            self.camera_zoom = (self.camera_zoom * factor).clamp(0.55, 2.80);
                        }
                        if canvas_out.pan_delta.length_sq() > 0.01 {
                            self.camera_pan += canvas_out.pan_delta;
                            let max_pan = Vec2::new(canvas_rect.width() * 0.48, canvas_rect.height() * 0.48) * self.camera_zoom.max(1.0);
                            self.camera_pan = self.camera_pan.clamp(-max_pan, max_pan);
                        }
                    }
                }

                // Miniature sleek floating camera zoom pill + Overlord Boss banner (no modal overlap)
                let no_modals = !self.show_research
                    && !self.show_help
                    && !self.show_settings
                    && self.inspect_opponent.is_none();
                if snap.winner.is_none() && no_modals {
                    let z_s = (ctx.screen_rect().width() / 1600.0).clamp(0.85, 1.15);
                    let zw = 184.0 * z_s;
                    let zh = 32.0 * z_s;
                    let z_rect = Rect::from_min_size(
                        Pos2::new(canvas_rect.right() - zw - 12.0 * z_s, canvas_rect.top() + 14.0 * z_s),
                        Vec2::new(zw, zh),
                    );
                    egui::Area::new(egui::Id::new("battlefield_zoom_bar"))
                        .fixed_pos(z_rect.min)
                        .order(egui::Order::Middle)
                        .show(ctx, |ui| {
                            draw_chamfer_panel(
                                ui.painter(),
                                z_rect,
                                7.0 * z_s,
                                Color32::from_rgba_unmultiplied(10, 22, 36, 232),
                                BORDER_STRONG,
                                false,
                            );
                            let in_r = z_rect.shrink2(Vec2::new(6.0 * z_s, 4.0 * z_s));
                            let b_h = in_r.height();
                            let minus_r = Rect::from_min_size(in_r.min, Vec2::new(28.0 * z_s, b_h));
                            let pct_r = Rect::from_min_size(Pos2::new(minus_r.right() + 4.0 * z_s, in_r.top()), Vec2::new(56.0 * z_s, b_h));
                            let plus_r = Rect::from_min_size(Pos2::new(pct_r.right() + 4.0 * z_s, in_r.top()), Vec2::new(28.0 * z_s, b_h));
                            let rst_r = Rect::from_min_size(Pos2::new(plus_r.right() + 6.0 * z_s, in_r.top()), Vec2::new(34.0 * z_s, b_h));

                            for (id_s, r, lbl, tip) in [
                                ("zoom_out", minus_r, "−", "Отдалить камеру"),
                                ("zoom_in", plus_r, "+", "Приблизить камеру"),
                                ("zoom_rst", rst_r, "1:1", "Сбросить масштаб (СКМ / Колесо мыши)"),
                            ] {
                                let resp = ui.interact(r, egui::Id::new(id_s), egui::Sense::click()).on_hover_text(tip);
                                draw_chamfer_panel(
                                    ui.painter(),
                                    r,
                                    4.0 * z_s,
                                    if resp.hovered() { Color32::from_rgb(24, 52, 82) } else { Color32::from_rgb(14, 30, 48) },
                                    if resp.hovered() { ACCENT_CYAN } else { BORDER_SUBTLE },
                                    false,
                                );
                                ui.painter().text(
                                    r.center(),
                                    Align2::CENTER_CENTER,
                                    lbl,
                                    font_bold(if id_s == "zoom_rst" { 10.5 * z_s } else { 15.0 * z_s }),
                                    if resp.hovered() { Color32::WHITE } else { ACCENT_CYAN },
                                );
                                if resp.clicked() {
                                    match id_s {
                                        "zoom_out" => self.camera_zoom = (self.camera_zoom * 0.88).clamp(0.55, 2.80),
                                        "zoom_in" => self.camera_zoom = (self.camera_zoom * 1.14).clamp(0.55, 2.80),
                                        _ => {
                                            self.camera_zoom = 1.02;
                                            self.camera_pan = Vec2::ZERO;
                                        }
                                    }
                                }
                            }
                            ui.painter().text(
                                pct_r.center(),
                                Align2::CENTER_CENTER,
                                format!("{}%", (self.camera_zoom * 100.0).round() as i32),
                                font_bold(12.2 * z_s),
                                Color32::WHITE,
                            );
                        });

                    // Live Overlord Mega-Boss HP HUD Banner
                    if let Some(boss) = snap
                        .units
                        .iter()
                        .filter(|u| u.kind == UnitKind::Overlord && (u.target_player == local_player || snap.mode.is_shared_board()))
                        .max_by(|a, b| a.hp.total_cmp(&b.hp))
                    {
                        let bw = 420.0 * z_s;
                        let bh = 52.0 * z_s;
                        let br = Rect::from_min_size(
                            Pos2::new(canvas_rect.center().x - bw * 0.5, canvas_rect.top() + 14.0 * z_s),
                            Vec2::new(bw, bh),
                        );
                        egui::Area::new(egui::Id::new("overlord_boss_hud"))
                            .fixed_pos(br.min)
                            .order(egui::Order::Middle)
                            .show(ctx, |ui| {
                                let boss_red = Color32::from_rgb(244, 63, 94);
                                draw_chamfer_panel(
                                    ui.painter(),
                                    br,
                                    8.0 * z_s,
                                    Color32::from_rgba_unmultiplied(30, 10, 18, 236),
                                    boss_red,
                                    true,
                                );
                                ui.painter().text(
                                    Pos2::new(br.left() + 14.0 * z_s, br.top() + 16.0 * z_s),
                                    Align2::LEFT_CENTER,
                                    format!("БОСС: {} · ВОЛНА {}", snap.theme.unit_name(UnitKind::Overlord), snap.wave),
                                    font_bold(12.5 * z_s),
                                    Color32::from_rgb(254, 202, 202),
                                );
                                ui.painter().text(
                                    Pos2::new(br.right() - 14.0 * z_s, br.top() + 16.0 * z_s),
                                    Align2::RIGHT_CENTER,
                                    format!("{} / {} HP", format_compact_hp(boss.hp), format_compact_hp(boss.max_hp)),
                                    font_bold(12.5 * z_s),
                                    ACCENT_GOLD,
                                );
                                let frac = (boss.hp / boss.max_hp.max(1.0)).clamp(0.0, 1.0);
                                let bar_r = Rect::from_min_size(
                                    Pos2::new(br.left() + 14.0 * z_s, br.bottom() - 16.0 * z_s),
                                    Vec2::new(br.width() - 28.0 * z_s, 7.5 * z_s),
                                );
                                ui.painter().rect_filled(bar_r, 3.0, Color32::from_rgb(44, 14, 22));
                                ui.painter().rect_filled(
                                    Rect::from_min_size(bar_r.min, Vec2::new(bar_r.width() * frac, bar_r.height())),
                                    3.0,
                                    boss_red,
                                );
                            });
                    }

                    // Floating Epoch Superweapon Tactical Silo Card (Unlocked strictly at 150,000 gold, launch cost 100,000)
                    if self.selected_tower_id.is_none() && self.selected_farm_id.is_none() {
                        let me_sw = &snap.players[local_player.index()];
                        let sw_unlocked = me_sw.superweapon_unlocked();
                        let sw_name = snap.theme.superweapon_name();
                        let sw_w = 236.0 * z_s;
                        let sw_h = 88.0 * z_s;
                        let sw_rect = Rect::from_min_size(
                            Pos2::new(canvas_rect.right() - sw_w - 12.0 * z_s, z_rect.bottom() + 8.0 * z_s),
                            Vec2::new(sw_w, sw_h),
                        );
                        let sw_border = if sw_unlocked && me_sw.superweapon_cd <= 0.0 {
                            ACCENT_RED
                        } else if sw_unlocked {
                            ACCENT_GOLD
                        } else {
                            BORDER_SUBTLE
                        };
                        egui::Area::new(egui::Id::new("superweapon_silo_card"))
                            .fixed_pos(sw_rect.min)
                            .order(egui::Order::Middle)
                            .show(ctx, |ui| {
                                draw_chamfer_panel(
                                    ui.painter(),
                                    sw_rect,
                                    8.0 * z_s,
                                    Color32::from_rgba_unmultiplied(12, 20, 34, 224),
                                    sw_border,
                                    sw_unlocked,
                                );
                                ui.allocate_ui_at_rect(sw_rect.shrink2(Vec2::new(10.0 * z_s, 7.0 * z_s)), |ui| {
                                    ui.vertical(|ui| {
                                        ui.horizontal(|ui| {
                                            ui.label(RichText::new(sw_name).size(12.2 * z_s).strong().color(if sw_unlocked { ACCENT_GOLD } else { Color32::WHITE }));
                                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                ui.label(RichText::new("[K]").size(11.0 * z_s).color(ACCENT_CYAN));
                                            });
                                        });
                                        if me_sw.econ_penalty_timer > 0.0 {
                                            ui.label(
                                                RichText::new(format!("Штраф экономики -60%: {:.0} с", me_sw.econ_penalty_timer))
                                                    .size(10.4 * z_s)
                                                    .color(ACCENT_RED),
                                            );
                                        } else {
                                            let prog = (me_sw.gold.max(0) as f64 / crate::model::SUPERWEAPON_UNLOCK_GOLD as f64).clamp(0.0, 1.0) as f32;
                                            ui.label(
                                                RichText::new(format!("{} / {} зол.", format_gold(me_sw.gold), format_gold(crate::model::SUPERWEAPON_UNLOCK_GOLD)))
                                                    .size(10.4 * z_s)
                                                    .color(if sw_unlocked { ACCENT_GREEN } else { TEXT_SECONDARY }),
                                            );
                                            let (bar_r, _) = ui.allocate_exact_size(Vec2::new(sw_w - 22.0 * z_s, 4.0 * z_s), egui::Sense::hover());
                                            ui.painter().rect_filled(bar_r, 2.0, Color32::from_rgb(18, 30, 48));
                                            ui.painter().rect_filled(
                                                Rect::from_min_size(bar_r.min, Vec2::new(bar_r.width() * prog, bar_r.height())),
                                                2.0,
                                                if sw_unlocked { ACCENT_GOLD } else { ACCENT_CYAN },
                                            );
                                        }
                                        ui.add_space(3.0 * z_s);
                                        let sw_cost = me_sw.superweapon_launch_cost();
                                        let ready = sw_unlocked && me_sw.superweapon_cd <= 0.0 && me_sw.gold >= sw_cost && !is_paused;
                                        let btn_lbl = if me_sw.superweapon_cd > 0.0 {
                                            format!("Откат: {:.0} с", me_sw.superweapon_cd)
                                        } else if !sw_unlocked {
                                            format!("Нужно {} зол.", format_gold(crate::model::SUPERWEAPON_UNLOCK_GOLD))
                                        } else {
                                            format!("Активировать (-{})", format_gold(sw_cost))
                                        };
                                        if tactical_button(
                                            ui,
                                            &btn_lbl,
                                            if ready { ACCENT_RED } else { ACCENT_GOLD },
                                            Vec2::new(sw_w - 22.0 * z_s, 27.0 * z_s),
                                            ready,
                                            Some(UiIcon::Bolt),
                                            None,
                                        )
                                        .on_hover_text(format!("{}\nОткрывается при {} золота на счету!\nСписывает {} зол. и снижает доход на 60% на 35 с.", snap.theme.superweapon_desc(), format_gold(crate::model::SUPERWEAPON_UNLOCK_GOLD), format_gold(sw_cost)))
                                        .clicked()
                                        {
                                            pending_actions.push(PlayerAction::LaunchSuperweapon {
                                                target: self.target_opponent,
                                            });
                                        }
                                    });
                                });
                            });
                    }

                    // Global Warning Alert Banner when any Epoch Superweapon is in flight!
                    if let Some(sw) = snap.active_superweapons.first() {
                        let pulse = 0.72 + 0.28 * (self.ui_time * 9.0).sin().abs();
                        let alert_col = Color32::from_rgba_unmultiplied(239, 68, 68, (255.0 * pulse) as u8);
                        let bw = (660.0 * z_s).min(canvas_rect.width() - 420.0);
                        let bh = 56.0 * z_s;
                        let b_rect = Rect::from_min_size(
                            Pos2::new(canvas_rect.center().x - bw * 0.5, canvas_rect.top() + 10.0 * z_s),
                            Vec2::new(bw, bh),
                        );
                        let att_name = snap.players.get(sw.attacker.index()).map_or("Командир", |p| p.name.as_str());
                        let tgt_name = sw
                            .target
                            .and_then(|tid| snap.players.get(tid.index()))
                            .map_or("сектор врага", |p| p.name.as_str());
                        egui::Area::new(egui::Id::new("superweapon_global_alert"))
                            .fixed_pos(b_rect.min)
                            .order(egui::Order::Foreground)
                            .show(ctx, |ui| {
                                draw_chamfer_panel(
                                    ui.painter(),
                                    b_rect,
                                    10.0 * z_s,
                                    Color32::from_rgba_unmultiplied(54, 12, 18, 244),
                                    alert_col,
                                    true,
                                );
                                ui.painter().text(
                                    Pos2::new(b_rect.center().x, b_rect.top() + 18.0 * z_s),
                                    Align2::CENTER_CENTER,
                                    format!(
                                        "ТРЕВОГА: {} -> {}: «{}» ({:.1} с)",
                                        att_name,
                                        tgt_name,
                                        sw.theme.superweapon_name(),
                                        sw.windup_remaining.max(0.0)
                                    ),
                                    font_bold(15.0 * z_s),
                                    Color32::from_rgb(255, 226, 226),
                                );
                                let fuse_frac = (1.0 - sw.windup_remaining / sw.total_windup.max(0.1)).clamp(0.0, 1.0);
                                let fr = Rect::from_min_size(
                                    Pos2::new(b_rect.left() + 16.0 * z_s, b_rect.bottom() - 15.0 * z_s),
                                    Vec2::new(b_rect.width() - 32.0 * z_s, 6.0 * z_s),
                                );
                                ui.painter().rect_filled(fr, 3.0, Color32::from_rgb(38, 12, 16));
                                ui.painter().rect_filled(
                                    Rect::from_min_size(fr.min, Vec2::new(fr.width() * fuse_frac, fr.height())),
                                    3.0,
                                    ACCENT_GOLD,
                                );
                            });
                    }
                }

                if let Some(insp_id) = canvas_out.inspect_opponent {
                    self.inspect_opponent = Some(insp_id);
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
                                    self.selected_farm_id = None;
                                } else {
                                    self.set_toast("Нельзя строить на территории соперника!");
                                }
                            }
                            self.dragging_build = None;
                        }
                    }
                    if self.dragging_farm {
                        if let Some(ppos) = pointer_pos {
                            if canvas_out.hovered_world.is_none() {
                                let painter = ctx.layer_painter(egui::LayerId::new(
                                    egui::Order::Tooltip,
                                    egui::Id::new("drag_farm_ghost"),
                                ));
                                let rect = egui::Rect::from_center_size(ppos, Vec2::splat(48.0));
                                painter.image(
                                    self.assets.farm_sheet(snap.theme).id(),
                                    rect,
                                    GameAssets::farm_uv(1),
                                    Color32::from_rgba_unmultiplied(255, 255, 255, 215),
                                );
                            }
                        }
                        if ctx.input(|i| i.pointer.any_released()) {
                            if let Some((owner, wx, wy)) = canvas_out.hovered_world {
                                if owner == local_player {
                                    pending_actions.push(PlayerAction::BuildFarm { x: wx, y: wy });
                                    self.selected_tower_id = None;
                                    self.selected_farm_id = None;
                                } else {
                                    self.set_toast("Нельзя строить на территории соперника!");
                                }
                            }
                            self.dragging_farm = false;
                        }
                    }

                    if canvas_out.right_clicked {
                        self.selected_build = None;
                        self.dragging_build = None;
                        self.selected_farm_build = false;
                        self.dragging_farm = false;
                        self.selected_tower_id = None;
                        self.selected_farm_id = None;
                    }
                    if let Some(did) = canvas_out.clicked_drop_id {
                        pending_actions.push(PlayerAction::CollectDrop { drop_id: did });
                        self.dragging_build = None;
                        self.dragging_farm = false;
                    } else if let Some(tid) = canvas_out.clicked_tower_id {
                        self.selected_tower_id = Some(tid);
                        self.selected_farm_id = None;
                        self.selected_build = None;
                        self.dragging_build = None;
                        self.selected_farm_build = false;
                        self.dragging_farm = false;
                    } else if let Some(fid) = canvas_out.clicked_farm_id {
                        self.selected_farm_id = Some(fid);
                        self.selected_tower_id = None;
                        self.selected_build = None;
                        self.dragging_build = None;
                        self.selected_farm_build = false;
                        self.dragging_farm = false;
                    } else if let Some((owner, wx, wy)) = canvas_out.clicked_world {
                        if snap.mode == GameMode::Sandbox && self.sandbox_ui.tool != SandboxTool::Normal {
                            match self.sandbox_ui.tool {
                                SandboxTool::EraseTile => {
                                    pending_actions.push(PlayerAction::Sandbox(SandboxCmd::RemoveTileAt { x: wx, y: wy }));
                                }
                                SandboxTool::SpawnUnit(kind) => {
                                    pending_actions.push(PlayerAction::Sandbox(SandboxCmd::SpawnUnitAt {
                                        kind,
                                        x: wx,
                                        y: wy,
                                        target: owner,
                                    }));
                                }
                                SandboxTool::AddWaypoint => {
                                    if owner == local_player {
                                        pending_actions.push(PlayerAction::Sandbox(SandboxCmd::AddWaypoint { x: wx, y: wy }));
                                    }
                                }
                                SandboxTool::AddPortal => {
                                    if owner == local_player {
                                        pending_actions.push(PlayerAction::Sandbox(SandboxCmd::AddExtraPortal { x: wx, y: wy }));
                                    }
                                }
                                _ => {
                                    if let Some(kind) = tool_to_tile_prop(self.sandbox_ui.tool) {
                                        pending_actions.push(PlayerAction::Sandbox(SandboxCmd::PaintTile {
                                            x: wx,
                                            y: wy,
                                            kind,
                                        }));
                                    }
                                }
                            }
                        } else if owner == local_player {
                            if let Some(kind) = self.selected_build {
                                pending_actions.push(PlayerAction::BuildTower {
                                    x: wx,
                                    y: wy,
                                    kind,
                                });
                                self.selected_tower_id = None;
                                self.selected_farm_id = None;
                            } else if self.selected_farm_build {
                                pending_actions.push(PlayerAction::BuildFarm { x: wx, y: wy });
                                self.selected_tower_id = None;
                                self.selected_farm_id = None;
                            } else {
                                self.selected_tower_id = None;
                                self.selected_farm_id = None;
                            }
                        } else {
                            self.set_toast("Строить можно только на своей территории!");
                        }
                    }

                    // Screen 7: Right-Side Contextual Selected Tower Panel (non-overlapping, 16:9 scaled)
                    if snap.winner.is_none()
                        && self.dragging_build.is_none()
                        && !self.show_research
                        && !self.show_help
                        && !self.show_settings
                        && self.inspect_opponent.is_none()
                        && !is_paused
                    {
                        if let Some(sel_id) = self.selected_tower_id {
                            if let Some(t) = snap
                                .towers
                                .iter()
                                .find(|t| t.id == sel_id && t.owner == local_player)
                            {
                                let ui_s = (ctx.screen_rect().width() / 1600.0).clamp(0.88, 1.22);
                                let panel_w = 306.0 * ui_s;
                                let panel_h = 428.0 * ui_s;
                                let px = (canvas_rect.right() - panel_w - 16.0 * ui_s).max(canvas_rect.left() + 8.0);
                                let py = (canvas_rect.center().y - panel_h * 0.5)
                                    .clamp(canvas_rect.top() + 10.0, (canvas_rect.bottom() - panel_h - 10.0).max(canvas_rect.top() + 10.0));
                                let panel_rect = Rect::from_min_size(Pos2::new(px, py), Vec2::new(panel_w, panel_h));

                                let owner_p = &snap.players[local_player.index()];
                                let dmg_mult = owner_p.effective_tower_damage_mult(t.kind);
                                let spd_mult = owner_p.effective_speed_mult();
                                let rng_mult = owner_p.effective_range_mult();
                                let cur_s = t.kind.stats(t.level);
                                let next_s = if t.level < 5 { Some(t.kind.stats(t.level + 1)) } else { None };
                                let cur_dmg = (cur_s.damage * dmg_mult).round() as i32;
                                let next_dmg = next_s.map(|s| (s.damage * dmg_mult).round() as i32);
                                let cur_rng = cur_s.range * rng_mult;
                                let next_rng = next_s.map(|s| s.range * rng_mult);
                                let cur_cd = cur_s.fire_interval / spd_mult;
                                let next_cd = next_s.map(|s| s.fire_interval / spd_mult);

                                let accent = ACCENT_CYAN;
                                let t_desc = match t.kind {
                                    TowerKind::Rapid => "Высокая скорострельность по одиночным целям.",
                                    TowerKind::Slow => "Замедляет группы врагов крио- или ЭМИ-волной.",
                                    TowerKind::Splash => "Мощный урон по площади по скоплениям врагов.",
                                    TowerKind::Tesla => "Цепная молния поражает сразу несколько врагов.",
                                    TowerKind::Sniper => "Сверхдальние бронебойные выстрелы огромной силы.",
                                    TowerKind::Venom => "Накладывает кислотный яд и снижает броню.",
                                };

                                egui::Area::new(egui::Id::new("selected_tower_side_panel"))
                                    .fixed_pos(panel_rect.min)
                                    .order(egui::Order::Foreground)
                                    .show(ctx, |ui| {
                                        draw_chamfer_panel(
                                            ui.painter(),
                                            panel_rect,
                                            13.0 * ui_s,
                                            Color32::from_rgba_unmultiplied(10, 22, 38, 244),
                                            accent,
                                            true,
                                        );
                                        let close_r = Rect::from_min_size(
                                            Pos2::new(panel_rect.right() - 34.0 * ui_s, panel_rect.top() + 10.0 * ui_s),
                                            Vec2::splat(24.0 * ui_s),
                                        );
                                        let cr = ui.interact(close_r, egui::Id::new("tower_panel_close"), egui::Sense::click());
                                        draw_chamfer_panel(
                                            ui.painter(),
                                            close_r,
                                            4.0 * ui_s,
                                            if cr.hovered() { Color32::from_rgb(36, 56, 82) } else { BG_INSET },
                                            if cr.hovered() { Color32::WHITE } else { accent },
                                            false,
                                        );
                                        ui.painter().text(
                                            close_r.center(),
                                            Align2::CENTER_CENTER,
                                            "✕",
                                            FontId::proportional(12.5 * ui_s),
                                            Color32::WHITE,
                                        );
                                        if cr.clicked() {
                                            self.selected_tower_id = None;
                                        }

                                        ui.allocate_ui_at_rect(panel_rect.shrink(14.0 * ui_s), |ui| {
                                            ui.horizontal(|ui| {
                                                let (icon_r, _) = ui.allocate_exact_size(Vec2::splat(82.0 * ui_s), egui::Sense::hover());
                                                draw_chamfer_panel(
                                                    ui.painter(),
                                                    icon_r,
                                                    8.0 * ui_s,
                                                    Color32::from_rgb(13, 30, 50),
                                                    accent,
                                                    false,
                                                );
                                                let tex = self.assets.tower_icon_for_level(snap.theme, t.kind, t.level);
                                                ui.painter().image(
                                                    tex.id(),
                                                    icon_r.shrink(4.0 * ui_s),
                                                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                                    Color32::WHITE,
                                                );
                                                ui.add_space(6.0 * ui_s);
                                                let text_w = panel_w - 82.0 * ui_s - 60.0 * ui_s;
                                                ui.allocate_ui(Vec2::new(text_w, 84.0 * ui_s), |ui| {
                                                    ui.vertical(|ui| {
                                                        ui.label(
                                                            RichText::new(snap.theme.tower_name(t.kind))
                                                                .size(15.5 * ui_s)
                                                                .strong()
                                                                .color(Color32::WHITE),
                                                        );
                                                        ui.label(
                                                            RichText::new(format!("Уровень {} / 5", t.level))
                                                                .size(12.0 * ui_s)
                                                                .color(accent),
                                                        );
                                                        ui.add_space(3.0 * ui_s);
                                                        let (bar_r, _) = ui.allocate_exact_size(Vec2::new(text_w - 4.0, 6.0 * ui_s), egui::Sense::hover());
                                                        ui.painter().rect_filled(bar_r, 3.0, Color32::from_rgb(16, 32, 50));
                                                        ui.painter().rect_filled(
                                                            Rect::from_min_size(
                                                                bar_r.min,
                                                                Vec2::new(bar_r.width() * (t.level as f32 / 5.0), bar_r.height()),
                                                            ),
                                                            3.0,
                                                            accent,
                                                        );
                                                        ui.add_space(4.0 * ui_s);
                                                        ui.label(
                                                            RichText::new(t_desc)
                                                                .size(11.0 * ui_s)
                                                                .color(TEXT_SECONDARY),
                                                        );
                                                    });
                                                });
                                            });

                                            ui.add_space(10.0 * ui_s);
                                            let sep_y = ui.cursor().top();
                                            ui.painter().line_segment(
                                                [Pos2::new(panel_rect.left() + 14.0 * ui_s, sep_y), Pos2::new(panel_rect.right() - 14.0 * ui_s, sep_y)],
                                                Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(63, 212, 255, 75)),
                                            );
                                            ui.add_space(10.0 * ui_s);

                                            let row_stat = |ui: &mut egui::Ui, icon: UiIcon, label: &str, cur_txt: String, next_txt: Option<String>| {
                                                ui.horizontal(|ui| {
                                                    ui_vector_icon(ui, 16.0 * ui_s, icon, accent);
                                                    ui.label(RichText::new(label).size(13.0 * ui_s).color(TEXT_SECONDARY));
                                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                        if let Some(nt) = next_txt {
                                                            ui.label(RichText::new(nt).size(13.5 * ui_s).strong().color(ACCENT_GREEN));
                                                            ui.label(RichText::new("→").size(13.0 * ui_s).color(ACCENT_GREEN));
                                                        }
                                                        ui.label(RichText::new(cur_txt).size(13.5 * ui_s).strong().color(Color32::WHITE));
                                                    });
                                                });
                                                ui.add_space(5.0 * ui_s);
                                            };

                                            row_stat(
                                                ui,
                                                UiIcon::Bolt,
                                                "Урон",
                                                format_gold(cur_dmg as i64),
                                                next_dmg.filter(|&n| n != cur_dmg).map(|n| format_gold(n as i64)),
                                            );
                                            let extra_chains = owner_p.skill_summary().extra_tesla_bounces as usize;
                                            let (is_splash_atk, cur_atk) = t.kind.attack_type_summary(
                                                t.level,
                                                owner_p.splash_radius_mult(),
                                                extra_chains,
                                            );
                                            let next_atk = next_s.and_then(|ns| {
                                                if ns.splash_radius > 0.0 && (ns.splash_radius - cur_s.splash_radius).abs() > 0.04 {
                                                    Some(format!("R {:.1}", ns.splash_radius * owner_p.splash_radius_mult()))
                                                } else if ns.chain_targets > cur_s.chain_targets {
                                                    Some(format!("{} ц.", ns.chain_targets as usize + extra_chains))
                                                } else {
                                                    None
                                                }
                                            });
                                            row_stat(
                                                ui,
                                                if is_splash_atk { UiIcon::Bolt } else { UiIcon::Crosshair },
                                                "Сплеш",
                                                cur_atk,
                                                next_atk,
                                            );
                                            row_stat(
                                                ui,
                                                UiIcon::Crosshair,
                                                "Дальность",
                                                format!("{:.1}", cur_rng),
                                                next_rng.filter(|&n| (n - cur_rng).abs() > 0.04).map(|n| format!("{:.1}", n)),
                                            );
                                            ui.horizontal(|ui| {
                                                ui_vector_icon(ui, 16.0 * ui_s, UiIcon::Crosshair, ACCENT_GOLD);
                                                ui.label(RichText::new("Приоритет цели").size(13.0 * ui_s).color(TEXT_SECONDARY));
                                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                    if tactical_button(
                                                        ui,
                                                        t.priority.display_name(),
                                                        ACCENT_BLUE,
                                                        Vec2::new(124.0 * ui_s, 25.0 * ui_s),
                                                        true,
                                                        None,
                                                        None,
                                                    )
                                                    .on_hover_text("Сменить приоритет цели [T]")
                                                    .clicked()
                                                    {
                                                        pending_actions.push(PlayerAction::SetTargeting {
                                                            tower_id: t.id,
                                                            priority: t.priority.next(),
                                                        });
                                                    }
                                                });
                                            });
                                            ui.add_space(5.0 * ui_s);
                                            let next_cd_opt = next_cd.filter(|&n| (cur_cd - n).abs() > 0.015);
                                            row_stat(
                                                ui,
                                                UiIcon::FastForward,
                                                "Скорость атаки",
                                                if next_cd_opt.is_some() {
                                                    format!("{:.2}", cur_cd)
                                                } else {
                                                    format!("{:.2} сек.", cur_cd)
                                                },
                                                next_cd_opt.map(|n| format!("{:.2} сек.", n)),
                                            );

                                            ui.add_space(12.0 * ui_s);

                                            let full_w = panel_w - 28.0 * ui_s;
                                            if let Some(up_cost) = t.kind.upgrade_cost(t.level).map(|c| if is_sandbox_free { 0 } else { owner_p.effective_tower_cost(c) }) {
                                                if t.level >= max_allowed_lv {
                                                    let req_t = match t.level + 1 {
                                                        2 => 1,
                                                        3 => 3,
                                                        4 => 4,
                                                        _ => 5,
                                                    };
                                                    if tactical_button(
                                                        ui,
                                                        &format!("Нужен Тир {} (Открыть)", req_t),
                                                        ACCENT_GOLD,
                                                        Vec2::new(full_w, 44.0 * ui_s),
                                                        true,
                                                        Some(UiIcon::Lock),
                                                        Some("B"),
                                                    )
                                                    .clicked()
                                                    {
                                                        self.selected_research_node = Some(req_t);
                                                        self.selected_tech_branch = match t.level + 1 {
                                                            2 => TechBranch::Defense,
                                                            3 => TechBranch::Energy,
                                                            4 => TechBranch::Artillery,
                                                            _ => TechBranch::Robotics,
                                                        };
                                                        self.research_tab = 1;
                                                        self.show_research = true;
                                                    }
                                                } else if tactical_button(
                                                    ui,
                                                    &format!("Улучшение   {} зол.", format_gold(up_cost as i64)),
                                                    ACCENT_GREEN,
                                                    Vec2::new(full_w, 44.0 * ui_s),
                                                    my_gold >= up_cost as i64,
                                                    Some(UiIcon::ArrowUp),
                                                    Some("U"),
                                                )
                                                .clicked()
                                                {
                                                    pending_actions.push(PlayerAction::UpgradeTower { tower_id: t.id });
                                                }
                                            } else {
                                                let (max_r, _) = ui.allocate_exact_size(Vec2::new(full_w, 42.0 * ui_s), egui::Sense::hover());
                                                draw_chamfer_panel(
                                                    ui.painter(),
                                                    max_r,
                                                    8.0 * ui_s,
                                                    Color32::from_rgba_unmultiplied(64, 48, 14, 210),
                                                    ACCENT_GOLD,
                                                    false,
                                                );
                                                ui.painter().text(
                                                    max_r.center(),
                                                    Align2::CENTER_CENTER,
                                                    "МАКСИМАЛЬНЫЙ УРОВЕНЬ (5/5)",
                                                    FontId::proportional(13.0 * ui_s),
                                                    ACCENT_GOLD,
                                                );
                                            }

                                            ui.add_space(9.0 * ui_s);

                                            let refund = ((t.invested_gold as i64) * (owner_p.sell_refund_pct() as i64)) / 100;
                                            if tactical_button(
                                                ui,
                                                &format!("Продать   +{} зол.", format_gold(refund)),
                                                ACCENT_RED,
                                                Vec2::new(full_w, 38.0 * ui_s),
                                                true,
                                                Some(UiIcon::Coin),
                                                Some("X"),
                                            )
                                            .clicked()
                                            {
                                                pending_actions.push(PlayerAction::SellTower { tower_id: t.id });
                                                self.selected_tower_id = None;
                                            }
                                        });
                                    });
                            }
                        } else if let Some(sel_fid) = self.selected_farm_id {
                            if let Some(f) = snap
                                .farms
                                .iter()
                                .find(|f| f.id == sel_fid && f.owner == local_player)
                            {
                                let ui_s = (ctx.screen_rect().width() / 1600.0).clamp(0.88, 1.22);
                                let panel_w = 306.0 * ui_s;
                                let panel_h = 380.0 * ui_s;
                                let px = (canvas_rect.right() - panel_w - 16.0 * ui_s).max(canvas_rect.left() + 8.0);
                                let py = (canvas_rect.center().y - panel_h * 0.5)
                                    .clamp(canvas_rect.top() + 10.0, (canvas_rect.bottom() - panel_h - 10.0).max(canvas_rect.top() + 10.0));
                                let panel_rect = Rect::from_min_size(Pos2::new(px, py), Vec2::new(panel_w, panel_h));

                                let owner_p = &snap.players[local_player.index()];
                                let my_gold = owner_p.gold;
                                let cur_inc = owner_p.effective_farm_income(f.level);
                                let next_inc = (f.level < Farm::MAX_LEVEL).then(|| owner_p.effective_farm_income(f.level + 1));
                                let up_cost = Farm::upgrade_cost(f.level).map(|c| if is_sandbox_free { 0 } else { owner_p.effective_econ_cost(c) });
                                let accent = ACCENT_GOLD;

                                egui::Area::new(egui::Id::new("selected_farm_card"))
                                    .fixed_pos(panel_rect.min)
                                    .order(egui::Order::Foreground)
                                    .show(ctx, |ui| {
                                        draw_chamfer_panel(
                                            ui.painter(),
                                            panel_rect,
                                            13.0 * ui_s,
                                            Color32::from_rgba_unmultiplied(10, 22, 38, 244),
                                            accent,
                                            true,
                                        );
                                        let close_r = Rect::from_min_size(
                                            Pos2::new(panel_rect.right() - 34.0 * ui_s, panel_rect.top() + 10.0 * ui_s),
                                            Vec2::splat(24.0 * ui_s),
                                        );
                                        let cr = ui.interact(close_r, egui::Id::new("farm_panel_close"), egui::Sense::click());
                                        draw_chamfer_panel(
                                            ui.painter(),
                                            close_r,
                                            4.0 * ui_s,
                                            if cr.hovered() { Color32::from_rgb(36, 56, 82) } else { BG_INSET },
                                            if cr.hovered() { Color32::WHITE } else { accent },
                                            false,
                                        );
                                        ui.painter().text(close_r.center(), Align2::CENTER_CENTER, "✕", FontId::proportional(12.5 * ui_s), Color32::WHITE);
                                        if cr.clicked() {
                                            self.selected_farm_id = None;
                                        }

                                        ui.allocate_ui_at_rect(panel_rect.shrink(14.0 * ui_s), |ui| {
                                            ui.horizontal(|ui| {
                                                let (icon_r, _) = ui.allocate_exact_size(Vec2::splat(82.0 * ui_s), egui::Sense::hover());
                                                draw_chamfer_panel(ui.painter(), icon_r, 8.0 * ui_s, Color32::from_rgb(18, 28, 42), accent, false);
                                                ui.painter().image(
                                                    self.assets.farm_sheet(snap.theme).id(),
                                                    icon_r.shrink(4.0 * ui_s),
                                                    GameAssets::farm_uv(f.level),
                                                    Color32::WHITE,
                                                );
                                                ui.add_space(6.0 * ui_s);
                                                let text_w = panel_w - 82.0 * ui_s - 60.0 * ui_s;
                                                ui.allocate_ui(Vec2::new(text_w, 84.0 * ui_s), |ui| {
                                                    ui.vertical(|ui| {
                                                        ui.label(RichText::new(snap.theme.farm_name()).size(15.5 * ui_s).strong().color(Color32::WHITE));
                                                        ui.label(RichText::new(format!("Уровень {} / V · {}", Farm::roman_level(f.level), snap.theme.farm_level_title(f.level))).size(11.6 * ui_s).color(accent));
                                                        ui.add_space(4.0 * ui_s);
                                                        let (bar_r, _) = ui.allocate_exact_size(Vec2::new(text_w - 4.0, 6.0 * ui_s), egui::Sense::hover());
                                                        ui.painter().rect_filled(bar_r, 3.0, Color32::from_rgb(16, 32, 50));
                                                        ui.painter().rect_filled(
                                                            Rect::from_min_size(bar_r.min, Vec2::new(bar_r.width() * (f.level as f32 / 5.0), bar_r.height())),
                                                            3.0,
                                                            accent,
                                                        );
                                                        ui.add_space(4.0 * ui_s);
                                                        ui.label(RichText::new(format!("Цикл сбора: {:.0} с", FARM_INCOME_INTERVAL)).size(11.0 * ui_s).color(TEXT_SECONDARY));
                                                    });
                                                });
                                            });

                                            ui.add_space(10.0 * ui_s);
                                            let sep_y = ui.cursor().top();
                                            ui.painter().line_segment(
                                                [Pos2::new(panel_rect.left() + 14.0 * ui_s, sep_y), Pos2::new(panel_rect.right() - 14.0 * ui_s, sep_y)],
                                                Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(250, 204, 21, 75)),
                                            );
                                            ui.add_space(10.0 * ui_s);

                                            ui.horizontal(|ui| {
                                                ui.label(RichText::new("Доход за сбор:").size(13.0 * ui_s).color(TEXT_SECONDARY));
                                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                    if let Some(ni) = next_inc {
                                                        ui.label(RichText::new(format!("→ +{}", format_gold(ni))).size(13.5 * ui_s).strong().color(ACCENT_GREEN));
                                                    }
                                                    ui.label(RichText::new(format!("+{} зол.", format_gold(cur_inc))).size(14.0 * ui_s).strong().color(ACCENT_GOLD));
                                                });
                                            });
                                            ui.add_space(4.0 * ui_s);
                                            ui.horizontal(|ui| {
                                                ui.label(RichText::new("Следующий сбор:").size(13.0 * ui_s).color(TEXT_SECONDARY));
                                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                    ui.label(RichText::new(format!("{:.1} с", f.harvest_timer.max(0.0))).size(13.5 * ui_s).strong().color(ACCENT_CYAN));
                                                });
                                            });
                                            ui.add_space(4.0 * ui_s);
                                            ui.horizontal(|ui| {
                                                ui.label(RichText::new("Всего добыто:").size(13.0 * ui_s).color(TEXT_SECONDARY));
                                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                    ui.label(RichText::new(format!("{} зол.", format_gold(f.total_generated))).size(13.5 * ui_s).strong().color(Color32::WHITE));
                                                });
                                            });
                                            if owner_p.econ_level > 0 {
                                                ui.add_space(3.0 * ui_s);
                                                ui.label(RichText::new(format!("Бонус экономики [G]: +{}%", owner_p.econ_level.min(7) * 5)).size(11.2 * ui_s).color(ACCENT_GREEN));
                                            }

                                            ui.add_space(14.0 * ui_s);
                                            let full_w = panel_w - 28.0 * ui_s;
                                            if let Some(cost) = up_cost {
                                                if tactical_button(
                                                    ui,
                                                    &format!("Улучшить до {}   {} зол.", Farm::roman_level(f.level + 1), format_gold(cost as i64)),
                                                    ACCENT_GREEN,
                                                    Vec2::new(full_w, 44.0 * ui_s),
                                                    my_gold >= cost as i64,
                                                    Some(UiIcon::ArrowUp),
                                                    Some("U"),
                                                )
                                                .clicked()
                                                {
                                                    pending_actions.push(PlayerAction::UpgradeFarm { farm_id: f.id });
                                                }
                                            } else {
                                                let (max_r, _) = ui.allocate_exact_size(Vec2::new(full_w, 42.0 * ui_s), egui::Sense::hover());
                                                draw_chamfer_panel(ui.painter(), max_r, 8.0 * ui_s, Color32::from_rgba_unmultiplied(64, 48, 14, 210), ACCENT_GOLD, false);
                                                ui.painter().text(max_r.center(), Align2::CENTER_CENTER, "МАКСИМАЛЬНЫЙ УРОВЕНЬ (V/V)", FontId::proportional(13.0 * ui_s), ACCENT_GOLD);
                                            }
                                            ui.add_space(9.0 * ui_s);
                                            let refund = ((f.invested_gold as i64) * (owner_p.sell_refund_pct() as i64)) / 100;
                                            if tactical_button(
                                                ui,
                                                &format!("Продать   +{} зол.", format_gold(refund)),
                                                ACCENT_RED,
                                                Vec2::new(full_w, 38.0 * ui_s),
                                                true,
                                                Some(UiIcon::Coin),
                                                Some("X"),
                                            )
                                            .clicked()
                                            {
                                                pending_actions.push(PlayerAction::SellFarm { farm_id: f.id });
                                                self.selected_farm_id = None;
                                            }
                                        });
                                    });
                            }
                        }
                    }
                }
            });

        // Screen 8A: PAUSE OVERLAY (16:9 scaled, centered header, per-player pause ownership)
        if is_paused {
            if snap.winner.is_none() && !self.show_help && !self.show_research && !self.show_settings {
                let paused_name = snap
                    .paused_by
                    .clone()
                    .unwrap_or_else(|| "Игрок".to_string());
                let paused_by_me = snap.paused_players.is_empty()
                    || snap.paused_players.contains(&local_player);
                let screen_rect = ctx.screen_rect();
                let ui_s = (screen_rect.width() / 1600.0).clamp(0.88, 1.22);
                ctx.layer_painter(egui::LayerId::new(
                    egui::Order::Middle,
                    egui::Id::new("pause_dim"),
                ))
                .rect_filled(screen_rect, 0.0_f32, Color32::from_rgba_unmultiplied(6, 12, 22, 200));

                let cyan = ACCENT_CYAN;
                let panel_w = 446.0 * ui_s;
                let panel_h = if !is_solo && !paused_by_me { 500.0 } else { 446.0 } * ui_s;
                let panel_rect = Rect::from_center_size(screen_rect.center(), Vec2::new(panel_w, panel_h));

                egui::Area::new(egui::Id::new("pause_overlay"))
                    .fixed_pos(panel_rect.min)
                    .order(egui::Order::Foreground)
                    .show(ctx, |ui| {
                        let logo_rect = Rect::from_center_size(
                            Pos2::new(panel_rect.center().x, panel_rect.top() - 4.0 * ui_s),
                            Vec2::new(272.0 * ui_s, 58.0 * ui_s),
                        );
                        draw_chamfer_panel(
                            ui.painter(),
                            panel_rect,
                            16.0 * ui_s,
                            Color32::from_rgba_unmultiplied(10, 22, 38, 246),
                            cyan,
                            true,
                        );
                        draw_chamfer_panel(
                            ui.painter(),
                            logo_rect,
                            12.0 * ui_s,
                            Color32::from_rgb(13, 30, 52),
                            cyan,
                            true,
                        );
                        ui.painter().text(
                            Pos2::new(logo_rect.center().x, logo_rect.center().y - 9.0 * ui_s),
                            Align2::CENTER_CENTER,
                            "BASTION",
                            FontId::proportional(20.0 * ui_s),
                            Color32::WHITE,
                        );
                        ui.painter().text(
                            Pos2::new(logo_rect.center().x, logo_rect.center().y + 11.0 * ui_s),
                            Align2::CENTER_CENTER,
                            "CLASH",
                            FontId::proportional(15.0 * ui_s),
                            cyan,
                        );

                        // Exact pixel-centered Pause icon + Title
                        let title_y = panel_rect.top() + 56.0 * ui_s;
                        draw_icon(
                            ui.painter(),
                            Pos2::new(panel_rect.center().x - 52.0 * ui_s, title_y),
                            24.0 * ui_s,
                            UiIcon::Pause,
                            cyan,
                        );
                        ui.painter().text(
                            Pos2::new(panel_rect.center().x + 14.0 * ui_s, title_y),
                            Align2::CENTER_CENTER,
                            "Пауза",
                            FontId::proportional(27.0 * ui_s),
                            Color32::WHITE,
                        );
                        let sub = if is_solo {
                            "Игра приостановлена".to_string()
                        } else {
                            format!("Паузу поставили: {}", paused_name)
                        };
                        ui.painter().text(
                            Pos2::new(panel_rect.center().x, title_y + 24.0 * ui_s),
                            Align2::CENTER_CENTER,
                            sub,
                            FontId::proportional(13.0 * ui_s),
                            if paused_by_me { TEXT_SECONDARY } else { ACCENT_GOLD },
                        );

                        let inner = Rect::from_min_max(
                            Pos2::new(panel_rect.left() + 28.0 * ui_s, panel_rect.top() + 104.0 * ui_s),
                            Pos2::new(panel_rect.right() - 28.0 * ui_s, panel_rect.bottom() - 18.0 * ui_s),
                        );
                        ui.allocate_ui_at_rect(inner, |ui| {
                            ui.vertical_centered(|ui| {
                                let bw = inner.width();
                                let resume_lbl = if paused_by_me {
                                    "Продолжить"
                                } else {
                                    "Ждёт владельца паузы"
                                };
                                if tactical_button(
                                    ui,
                                    resume_lbl,
                                    ACCENT_GREEN,
                                    Vec2::new(bw, 50.0 * ui_s),
                                    paused_by_me,
                                    Some(UiIcon::Play),
                                    Some("P"),
                                )
                                .on_hover_text(if paused_by_me {
                                    "Снять вашу паузу [P]"
                                } else {
                                    "Снять паузу может только игрок, который её установил"
                                })
                                .clicked()
                                {
                                    set_pause_req = Some(false);
                                }
                                if !is_solo && !paused_by_me {
                                    ui.add_space(8.0 * ui_s);
                                    if tactical_button(
                                        ui,
                                        "Поставить свою паузу",
                                        ACCENT_GOLD,
                                        Vec2::new(bw, 42.0 * ui_s),
                                        true,
                                        Some(UiIcon::Pause),
                                        None,
                                    )
                                    .on_hover_text("Каждый игрок управляет только своей паузой")
                                    .clicked()
                                    {
                                        set_pause_req = Some(true);
                                    }
                                }
                                ui.add_space(10.0 * ui_s);

                                if tactical_button(
                                    ui,
                                    "Руководство",
                                    ACCENT_CYAN,
                                    Vec2::new(bw, 44.0 * ui_s),
                                    true,
                                    Some(UiIcon::Help),
                                    None,
                                )
                                .clicked()
                                {
                                    self.show_help = true;
                                }
                                ui.add_space(10.0 * ui_s);

                                if tactical_button(
                                    ui,
                                    "Настройки",
                                    ACCENT_CYAN,
                                    Vec2::new(bw, 44.0 * ui_s),
                                    true,
                                    Some(UiIcon::Gear),
                                    None,
                                )
                                .clicked()
                                {
                                    self.settings_draft = self.profile.settings.clone();
                                    self.show_settings = true;
                                }
                                ui.add_space(10.0 * ui_s);

                                if tactical_button(
                                    ui,
                                    "Выйти в меню",
                                    ACCENT_SLATE,
                                    Vec2::new(bw, 44.0 * ui_s),
                                    true,
                                    Some(UiIcon::Exit),
                                    None,
                                )
                                .clicked()
                                {
                                    exit_to_menu = true;
                                }

                                ui.add_space(16.0 * ui_s);
                                let (info_r, _) = ui.allocate_exact_size(Vec2::new(bw, 34.0 * ui_s), egui::Sense::hover());
                                draw_chamfer_panel(
                                    ui.painter(),
                                    info_r,
                                    6.0 * ui_s,
                                    Color32::from_rgba_unmultiplied(12, 28, 48, 210),
                                    Color32::from_rgba_unmultiplied(63, 212, 255, 115),
                                    false,
                                );
                                draw_icon(ui.painter(), Pos2::new(info_r.left() + 18.0 * ui_s, info_r.center().y), 14.0 * ui_s, UiIcon::Help, cyan);
                                ui.painter().text(
                                    Pos2::new(info_r.left() + 36.0 * ui_s, info_r.center().y),
                                    Align2::LEFT_CENTER,
                                    "Игру можно продолжить в любой момент.",
                                    FontId::proportional(11.8 * ui_s),
                                    Color32::from_rgb(176, 204, 232),
                                );
                            });
                        });
                    });
            }
        }

        // Screen 8B: POST-MATCH RESULTS OVERLAY (Smooth radial glow + wing chevrons + scaled table + 3 cards)
        if let Some(winner) = snap.winner {
            let solo_defeat = snap.players.len() == 1 && snap.players[0].eliminated;
            let coop_won =
                snap.mode == GameMode::CoopVsAi && !snap.players.first().map_or(true, |p| p.eliminated);
            let coop_defeat = snap.mode == GameMode::CoopVsAi && !coop_won;
            let tug_won = snap.mode == GameMode::TugOfWar
                && snap.players[winner.index()].id.tug_side() == local_player.tug_side()
                && !snap.players[winner.index()].eliminated;
            let you_won = if snap.mode == GameMode::CoopVsAi {
                coop_won
            } else if snap.mode == GameMode::TugOfWar {
                tug_won
            } else {
                winner == local_player && !solo_defeat
            };
            let screen_rect = ctx.screen_rect();
            let ui_s = (screen_rect.width() / 1600.0).clamp(0.86, 1.20);
            ctx.layer_painter(egui::LayerId::new(
                egui::Order::Middle,
                egui::Id::new("results_dim"),
            ))
            .rect_filled(screen_rect, 0.0_f32, Color32::from_rgba_unmultiplied(5, 11, 20, 214));

            let cyan = ACCENT_CYAN;
            let header_accent = if you_won { ACCENT_GOLD } else { ACCENT_RED };
            let panel_w = (740.0 * ui_s).min(screen_rect.width() - 40.0);
            let panel_h = (576.0 * ui_s).min(screen_rect.height() - 40.0);
            let panel_rect = Rect::from_center_size(screen_rect.center(), Vec2::new(panel_w, panel_h));

            let mut ranked: Vec<&crate::model::PlayerState> = snap.players.iter().collect();
            ranked.sort_by(|a, b| {
                (b.id == winner)
                    .cmp(&(a.id == winner))
                    .then((!b.eliminated).cmp(&!a.eliminated))
                    .then(b.hp.cmp(&a.hp))
                    .then(b.enemies_killed.cmp(&a.enemies_killed))
                    .then(b.total_damage_dealt.cmp(&a.total_damage_dealt))
            });

            let my_state = &snap.players[local_player.index()];

            egui::Area::new(egui::Id::new("match_results_overlay"))
                .fixed_pos(panel_rect.min)
                .order(egui::Order::Foreground)
                .show(ctx, |ui| {
                    draw_chamfer_panel(
                        ui.painter(),
                        panel_rect,
                        18.0 * ui_s,
                        Color32::from_rgba_unmultiplied(9, 20, 36, 248),
                        header_accent,
                        true,
                    );

                    let aura_c = Pos2::new(panel_rect.center().x, panel_rect.top() + 58.0 * ui_s);
                    draw_radial_glow(ui.painter(), aura_c, 125.0 * ui_s, header_accent, 52);

                    let inner = panel_rect.shrink(22.0 * ui_s);
                    let content_w = inner.width();

                    // 1. Header crest (Crown + Geometric Sci-Fi Wings + ПОБЕДА! / ПОРАЖЕНИЕ)
                    let crest_r = Rect::from_min_size(inner.min, Vec2::new(content_w, 94.0 * ui_s));
                    draw_icon(
                        ui.painter(),
                        Pos2::new(crest_r.center().x, crest_r.top() + 18.0 * ui_s),
                        30.0 * ui_s,
                        if you_won { UiIcon::Crown } else { UiIcon::Shield },
                        header_accent,
                    );
                    for sgn in [-1.0_f32, 1.0_f32] {
                        let y_mid = crest_r.top() + 48.0 * ui_s;
                        ui.painter().line_segment(
                            [Pos2::new(crest_r.center().x + sgn * 108.0 * ui_s, y_mid), Pos2::new(crest_r.center().x + sgn * 210.0 * ui_s, y_mid)],
                            Stroke::new(2.0 * ui_s, header_accent.gamma_multiply(0.85)),
                        );
                        ui.painter().line_segment(
                            [Pos2::new(crest_r.center().x + sgn * 108.0 * ui_s, y_mid - 7.0 * ui_s), Pos2::new(crest_r.center().x + sgn * 165.0 * ui_s, y_mid - 7.0 * ui_s)],
                            Stroke::new(1.3 * ui_s, header_accent.gamma_multiply(0.45)),
                        );
                    }
                    ui.painter().text(
                        Pos2::new(crest_r.center().x, crest_r.top() + 52.0 * ui_s),
                        Align2::CENTER_CENTER,
                        if coop_won {
                            "ПОБЕДА КОМАНДЫ!"
                        } else if you_won {
                            "ПОБЕДА!"
                        } else if coop_defeat {
                            "БАСТИОН ПАЛ"
                        } else {
                            "ПОРАЖЕНИЕ"
                        },
                        font_bold(34.0 * ui_s),
                        header_accent,
                    );
                    let timed_out = snap
                        .time_limit
                        .seconds()
                        .is_some_and(|lim| snap.elapsed >= lim - 0.5);
                    let subtitle = if coop_won {
                        format!("Отбиты все {} волн ИИ!  •  {:.0}с", GameMode::COOP_MAX_WAVES, snap.elapsed)
                    } else if coop_defeat {
                        format!(
                            "Команда не удержала рубеж  •  Волна {}/{}  •  {:.0}с",
                            snap.wave, GameMode::COOP_MAX_WAVES, snap.elapsed
                        )
                    } else if timed_out && snap.mode == GameMode::TugOfWar {
                        format!(
                            "Время истекло — перевес по HP цитадели!  •  Победитель: {}  •  Волна {}",
                            snap.players[winner.index()].name, snap.wave
                        )
                    } else if timed_out && snap.players.len() == 1 && !solo_defeat {
                        format!("Вы продержались весь лимит времени!  •  Волна {}  •  {:.0}с", snap.wave, snap.elapsed)
                    } else if you_won {
                        format!("Вы успешно защитили свою базу!  •  Волна {}  •  {:.0}с", snap.wave, snap.elapsed)
                    } else if solo_defeat {
                        format!("База разрушена  •  Волна {}  •  {:.0}с", snap.wave, snap.elapsed)
                    } else {
                        format!("Победитель: {}  •  Волна {}  •  {:.0}с", snap.players[winner.index()].name, snap.wave, snap.elapsed)
                    };
                    ui.painter().text(
                        Pos2::new(crest_r.center().x, crest_r.top() + 82.0 * ui_s),
                        Align2::CENTER_CENTER,
                        subtitle,
                        FontId::proportional(13.5 * ui_s),
                        Color32::from_rgb(206, 226, 246),
                    );

                    // 2. Framed Player Leaderboard Table
                    let table_r = Rect::from_min_size(
                        Pos2::new(inner.left(), crest_r.bottom() + 10.0 * ui_s),
                        Vec2::new(content_w, 228.0 * ui_s),
                    );
                    draw_chamfer_panel(
                        ui.painter(),
                        table_r,
                        10.0 * ui_s,
                        Color32::from_rgba_unmultiplied(11, 26, 44, 236),
                        Color32::from_rgba_unmultiplied(63, 212, 255, 130),
                        false,
                    );
                    {
                        let col_x = [
                            table_r.left() + 26.0 * ui_s,
                            table_r.left() + 88.0 * ui_s,
                            table_r.left() + 292.0 * ui_s,
                            table_r.left() + 436.0 * ui_s,
                            table_r.left() + 536.0 * ui_s,
                            table_r.left() + 636.0 * ui_s,
                        ];
                        let hdr_y = table_r.top() + 22.0 * ui_s;
                        for (x, lbl, align) in [
                            (col_x[1], "Игрок", Align2::LEFT_CENTER),
                            (col_x[2], "База", Align2::LEFT_CENTER),
                            (col_x[3], "Башни", Align2::CENTER_CENTER),
                            (col_x[4], "Уничтожено", Align2::CENTER_CENTER),
                            (col_x[5], "Отправлено", Align2::CENTER_CENTER),
                        ] {
                            ui.painter().text(
                                Pos2::new(x, hdr_y),
                                align,
                                lbl,
                                FontId::proportional(12.0 * ui_s),
                                TEXT_SECONDARY,
                            );
                        }
                        ui.painter().line_segment(
                            [Pos2::new(table_r.left() + 12.0 * ui_s, hdr_y + 14.0 * ui_s), Pos2::new(table_r.right() - 12.0 * ui_s, hdr_y + 14.0 * ui_s)],
                            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(63, 212, 255, 65)),
                        );

                        let row_h = 35.0 * ui_s;
                        for (place, p) in ranked.iter().take(5).enumerate() {
                            let ry = hdr_y + 34.0 * ui_s + place as f32 * row_h;
                            let row_rect = Rect::from_min_size(
                                Pos2::new(table_r.left() + 10.0 * ui_s, ry - row_h * 0.45),
                                Vec2::new(table_r.width() - 20.0 * ui_s, row_h - 4.0 * ui_s),
                            );
                            if p.id == local_player {
                                ui.painter().rect_filled(row_rect, 5.0 * ui_s, Color32::from_rgba_unmultiplied(32, 92, 146, 95));
                                ui.painter().rect_stroke(row_rect, 5.0 * ui_s, Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(63, 212, 255, 140)));
                            } else if place % 2 == 1 {
                                ui.painter().rect_filled(row_rect, 4.0 * ui_s, Color32::from_rgba_unmultiplied(16, 36, 58, 95));
                            }

                            let rank_c = Pos2::new(col_x[0] + 6.0 * ui_s, ry);
                            let medal_col = match place {
                                0 => Color32::from_rgb(250, 204, 21),
                                1 => Color32::from_rgb(203, 213, 225),
                                2 => Color32::from_rgb(217, 119, 6),
                                _ => Color32::from_rgb(100, 120, 145),
                            };
                            if place < 3 {
                                ui.painter().circle_filled(rank_c, 11.0 * ui_s, Color32::from_rgba_unmultiplied(medal_col.r(), medal_col.g(), medal_col.b(), 44));
                                ui.painter().circle_stroke(rank_c, 11.0 * ui_s, Stroke::new(1.5_f32, medal_col));
                            }
                            ui.painter().text(rank_c, Align2::CENTER_CENTER, format!("{}", place + 1), FontId::proportional(13.0 * ui_s), medal_col);

                            let av_rect = Rect::from_center_size(Pos2::new(col_x[0] + 38.0 * ui_s, ry), Vec2::splat(24.0 * ui_s));
                            ui.painter().image(
                                self.assets.avatar.id(),
                                av_rect,
                                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                Color32::WHITE,
                            );
                            ui.painter().rect_stroke(av_rect, 3.0 * ui_s, Stroke::new(1.1_f32, p.id.color()));
                            let name_str = if p.id == local_player {
                                format!("{} ★", p.name)
                            } else {
                                p.name.clone()
                            };
                            ui.painter().text(
                                Pos2::new(col_x[1], ry),
                                Align2::LEFT_CENTER,
                                name_str,
                                FontId::proportional(13.5 * ui_s),
                                if p.id == local_player { Color32::WHITE } else { Color32::from_rgb(214, 228, 244) },
                            );

                            if p.eliminated || p.hp <= 0 {
                                ui.painter().text(Pos2::new(col_x[2], ry), Align2::LEFT_CENTER, "—", FontId::proportional(13.5 * ui_s), TEXT_MUTED);
                            } else {
                                let pct = ((p.hp as f32 / p.max_hp.max(1) as f32) * 100.0).round() as i32;
                                ui.painter().text(Pos2::new(col_x[2], ry), Align2::LEFT_CENTER, format!("{pct}%"), FontId::proportional(12.0 * ui_s), Color32::WHITE);
                                let br = Rect::from_min_size(Pos2::new(col_x[2] + 42.0 * ui_s, ry - 3.0 * ui_s), Vec2::new(66.0 * ui_s, 6.0 * ui_s));
                                ui.painter().rect_filled(br, 3.0, Color32::from_rgb(16, 32, 48));
                                let frac = (p.hp as f32 / p.max_hp.max(1) as f32).clamp(0.0, 1.0);
                                ui.painter().rect_filled(Rect::from_min_size(br.min, Vec2::new(br.width() * frac, br.height())), 3.0, cyan);
                            }

                            ui.painter().text(Pos2::new(col_x[3], ry), Align2::CENTER_CENTER, format!("{}", p.towers_built), FontId::proportional(13.5 * ui_s), Color32::WHITE);
                            ui.painter().text(Pos2::new(col_x[4], ry), Align2::CENTER_CENTER, format!("{}", p.enemies_killed), FontId::proportional(13.5 * ui_s), Color32::WHITE);
                            ui.painter().text(Pos2::new(col_x[5], ry), Align2::CENTER_CENTER, format!("{}", p.units_sent), FontId::proportional(13.5 * ui_s), Color32::WHITE);
                        }
                    }

                    // 3. Three Summary Stat Cards
                    let card_gap = 12.0 * ui_s;
                    let card_w = (content_w - card_gap * 2.0) / 3.0;
                    let card_h = 84.0 * ui_s;
                    let cards_y = table_r.bottom() + 14.0 * ui_s;
                    for (idx, (icon, title, val, col)) in [
                        (UiIcon::Shield, "Построено башен", my_state.towers_built, cyan),
                        (UiIcon::Crosshair, "Уничтожено врагов", my_state.enemies_killed, ACCENT_GOLD),
                        (UiIcon::Bolt, "Отправлено отрядов", my_state.units_sent, ACCENT_GREEN),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        let cr = Rect::from_min_size(
                            Pos2::new(inner.left() + idx as f32 * (card_w + card_gap), cards_y),
                            Vec2::new(card_w, card_h),
                        );
                        draw_chamfer_panel(
                            ui.painter(),
                            cr,
                            10.0 * ui_s,
                            Color32::from_rgba_unmultiplied(12, 28, 48, 240),
                            Color32::from_rgba_unmultiplied(63, 212, 255, 115),
                            false,
                        );
                        draw_icon(ui.painter(), Pos2::new(cr.left() + 34.0 * ui_s, cr.center().y), 26.0 * ui_s, icon, col);
                        ui.painter().text(
                            Pos2::new(cr.left() + 62.0 * ui_s, cr.top() + 26.0 * ui_s),
                            Align2::LEFT_CENTER,
                            title,
                            FontId::proportional(12.2 * ui_s),
                            TEXT_SECONDARY,
                        );
                        ui.painter().text(
                            Pos2::new(cr.left() + 62.0 * ui_s, cr.top() + 55.0 * ui_s),
                            Align2::LEFT_CENTER,
                            format!("{}", val),
                            FontId::proportional(26.0 * ui_s),
                            Color32::WHITE,
                        );
                    }

                    // 4. Bottom Action Buttons
                    let btns_y = cards_y + card_h + 18.0 * ui_s;
                    let btn_w = (content_w - 16.0 * ui_s) * 0.5;
                    let btn_h = 48.0 * ui_s;
                    let left_btn_r = Rect::from_min_size(Pos2::new(inner.left(), btns_y), Vec2::new(btn_w, btn_h));
                    let right_btn_r = Rect::from_min_size(Pos2::new(inner.left() + btn_w + 16.0 * ui_s, btns_y), Vec2::new(btn_w, btn_h));
                    ui.allocate_ui_at_rect(left_btn_r, |ui| {
                        if is_solo {
                            if tactical_button(
                                ui,
                                "Реванш",
                                ACCENT_GREEN,
                                Vec2::new(btn_w, btn_h),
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
                                "Реванш (в лобби)",
                                ACCENT_GREEN,
                                Vec2::new(btn_w, btn_h),
                                true,
                                Some(UiIcon::Play),
                                None,
                            )
                            .clicked()
                            {
                                host_to_lobby = true;
                            }
                        } else {
                            ui.painter().text(
                                left_btn_r.center(),
                                Align2::CENTER_CENTER,
                                "Ожидаем возврата в лобби от хоста...",
                                FontId::proportional(13.0 * ui_s),
                                TEXT_SECONDARY,
                            );
                        }
                    });
                    ui.allocate_ui_at_rect(right_btn_r, |ui| {
                        if tactical_button(
                            ui,
                            "Вернуться в лобби",
                            ACCENT_CYAN,
                            Vec2::new(btn_w, btn_h),
                            true,
                            Some(UiIcon::Shield),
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
        } else if let Some(insp_opp) = self.inspect_opponent {
            if snap.winner.is_none() {
                self.ui_inspect_opponent_modal(ctx, &snap, local_player, insp_opp);
            } else {
                self.inspect_opponent = None;
            }
        }

        // Apply deferred actions & UI state transitions
        for act in pending_actions {
            self.dispatch_local_action(act);
        }

        if let Some(p_req) = set_pause_req {
            self.set_local_pause(p_req);
        } else if toggle_pause {
            self.toggle_local_pause();
        }
        if let Some(MatchDriver::Solo { sim, speed, .. }) = &mut self.match_driver {
            if let Some(sp) = new_sandbox_speed {
                *speed = sp;
            } else if toggle_speed {
                if sim.config.mode == GameMode::Sandbox {
                    let cur = *speed;
                    let next_idx = SANDBOX_SPEEDS
                        .iter()
                        .position(|&s| (s - cur).abs() < 0.04)
                        .map_or(3, |idx| (idx + 1) % SANDBOX_SPEEDS.len());
                    *speed = SANDBOX_SPEEDS[next_idx];
                } else {
                    *speed = if *speed < 1.5 {
                        2.0
                    } else if *speed < 2.5 {
                        3.0
                    } else {
                        1.0
                    };
                }
            }
        }

        if rematch_solo {
            self.inspect_opponent = None;
            self.start_solo_match();
        } else if host_to_lobby {
            self.inspect_opponent = None;
            self.return_host_match_to_lobby();
        } else if exit_to_menu {
            self.inspect_opponent = None;
            self.cleanup_network();
            self.screen = AppScreen::MainMenu;
        }
    }

    fn ui_inspect_opponent_modal(
        &mut self,
        ctx: &egui::Context,
        snap: &SimSnapshot,
        local_player: PlayerId,
        opp_id: PlayerId,
    ) {
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.inspect_opponent = None;
            return;
        }
        let sr = ctx.screen_rect();
        let ui_s = (sr.width() / 1600.0).clamp(0.76, 1.15);
        let modal_w = (1120.0 * ui_s).min(sr.width() - 32.0);
        let modal_h = (700.0 * ui_s).min(sr.height() - 32.0);
        let modal_r = Rect::from_center_size(sr.center(), Vec2::new(modal_w, modal_h));

        // Single Foreground Area guarantees backdrop never draws over or blocks modal widgets!
        egui::Area::new(egui::Id::new("inspect_opponent_modal"))
            .fixed_pos(sr.min)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                ui.set_min_size(sr.size());
                ui.painter().rect_filled(sr, 0.0, Color32::from_rgba_unmultiplied(4, 10, 18, 178));

                // Click anywhere outside modal_r to close & block bleed-through clicks to canvas
                let outer_strips = [
                    Rect::from_min_max(sr.min, Pos2::new(sr.right(), modal_r.top())),
                    Rect::from_min_max(Pos2::new(sr.left(), modal_r.bottom()), sr.max),
                    Rect::from_min_max(Pos2::new(sr.left(), modal_r.top()), Pos2::new(modal_r.left(), modal_r.bottom())),
                    Rect::from_min_max(Pos2::new(modal_r.right(), modal_r.top()), Pos2::new(sr.right(), modal_r.bottom())),
                ];
                for (si, r) in outer_strips.into_iter().enumerate() {
                    if r.width() > 1.0 && r.height() > 1.0
                        && ui.interact(r, egui::Id::new(("inspect_outer_close", si)), egui::Sense::click()).clicked()
                    {
                        self.inspect_opponent = None;
                    }
                }

                draw_chamfer_panel(
                    ui.painter(),
                    modal_r,
                    14.0 * ui_s,
                    Color32::from_rgb(12, 26, 44),
                    ACCENT_CYAN,
                    true,
                );
                let inner = modal_r.shrink(16.0 * ui_s);
                ui.allocate_ui_at_rect(inner, |ui| {
                    ui.vertical(|ui| {
                        // Row 1: Title + pinned action/close buttons (never clipped even in 10p matches!)
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("РАЗВЕДКА БАЗЫ СОПЕРНИКА")
                                    .size(18.0 * ui_s)
                                    .strong()
                                    .color(Color32::WHITE),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if tactical_button(
                                    ui,
                                    "Закрыть [Esc]",
                                    ACCENT_RED,
                                    Vec2::new(132.0 * ui_s, 32.0 * ui_s),
                                    true,
                                    None,
                                    None,
                                )
                                .clicked()
                                {
                                    self.inspect_opponent = None;
                                }
                                if snap.mode.allows_sending()
                                    && opp_id != local_player
                                    && snap.players.get(opp_id.index()).is_some_and(|p| !p.eliminated)
                                {
                                    let is_cur_target = self.target_opponent == Some(opp_id);
                                    if tactical_button(
                                        ui,
                                        if is_cur_target { "Цель выбрана ✓" } else { "Выбрать целью" },
                                        if is_cur_target { ACCENT_GOLD } else { ACCENT_GREEN },
                                        Vec2::new(144.0 * ui_s, 32.0 * ui_s),
                                        true,
                                        None,
                                        None,
                                    )
                                    .clicked()
                                    {
                                        self.target_opponent = Some(opp_id);
                                    }
                                }
                            });
                        });
                        ui.add_space(6.0 * ui_s);

                        // Row 2: Wrapped opponent switcher pills (clean 1-2 rows for all 2..10 players)
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(6.0 * ui_s, 4.0 * ui_s);
                            for p in &snap.players {
                                if p.id == local_player {
                                    continue;
                                }
                                let active = p.id == opp_id;
                                let col = if active { ACCENT_GOLD } else { ACCENT_BLUE };
                                let lbl = if p.eliminated {
                                    format!("{} ✕", p.name)
                                } else {
                                    p.name.clone()
                                };
                                if tactical_button(
                                    ui,
                                    &lbl,
                                    col,
                                    Vec2::new(106.0 * ui_s, 26.0 * ui_s),
                                    true,
                                    None,
                                    None,
                                )
                                .clicked()
                                {
                                    self.inspect_opponent = Some(p.id);
                                }
                            }
                        });
                        ui.add_space(6.0 * ui_s);

                        if let Some(op) = snap.players.get(opp_id.index()) {
                            let towers_n = snap.towers.iter().filter(|t| t.owner == opp_id).count();
                            let farms_n = snap.farms.iter().filter(|f| f.owner == opp_id).count();
                            let max_lv = snap
                                .towers
                                .iter()
                                .filter(|t| t.owner == opp_id)
                                .map(|t| t.level)
                                .max()
                                .unwrap_or(0);
                            let pct = ((op.hp.max(0) as f32 / op.max_hp.max(1) as f32) * 100.0).round() as i32;
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(format!(
                                        "{}  |  Цитадель: {}/{} ({}%)  |  Казна: {} зол. (+{}/6с)  |  Башен: {} (макс Ур.{})  |  Ферм: {}  |  Убийств: {}",
                                        op.name,
                                        op.hp.max(0),
                                        op.max_hp,
                                        pct,
                                        op.gold,
                                        op.income,
                                        towers_n,
                                        max_lv,
                                        farms_n,
                                        op.enemies_killed
                                    ))
                                    .size(13.5 * ui_s)
                                    .color(Color32::from_rgb(214, 236, 255)),
                                );
                            });
                        }
                        ui.add_space(6.0 * ui_s);
                        let map_h = (inner.bottom() - ui.cursor().top() - 4.0).max(260.0);
                        ui.allocate_ui(Vec2::new(inner.width(), map_h), |ui| {
                            crate::render::draw_opponent_inspect_view(
                                ui,
                                snap,
                                opp_id,
                                &self.assets,
                                self.ui_time,
                            );
                        });
                    });
                });
            });
    }

    fn ui_research_modal(
        &mut self,
        ctx: &egui::Context,
        snap: &SimSnapshot,
        local_player: PlayerId,
        _pal: &crate::theme::ThemePalette,
        is_paused: bool,
        pending_actions: &mut Vec<PlayerAction>,
    ) {
        crate::ui_research::draw_research_modal(
            ctx,
            crate::ui_research::ResearchModalInput {
                snap,
                local_player,
                player_name: &self.profile.name,
                assets: &self.assets,
                ui_time: self.ui_time,
                is_paused,
            },
            crate::ui_research::ResearchModalState {
                show: &mut self.show_research,
                tab: &mut self.research_tab,
                selected_branch: &mut self.selected_tech_branch,
                selected_tier: &mut self.selected_research_node,
                tab_bonus: &mut self.research_tab_bonus,
                selected_skill: &mut self.selected_skill_node,
                tree_pan: &mut self.research_tree_pan,
                tree_zoom: &mut self.research_tree_zoom,
                search_query: &mut self.research_search,
                quick_buy: &mut self.research_quick_buy,
            },
            pending_actions,
        );
    }

    fn ui_settings_modal(&mut self, ctx: &egui::Context) {
        let mut draft = self.settings_draft.clone();
        let mut tab = self.settings_tab;
        let solo_speed_cur = match &self.match_driver {
            Some(MatchDriver::Solo { speed, .. }) => Some(*speed),
            _ => None,
        };
        let mut new_solo_speed: Option<f32> = None;
        let mut apply_now = false;
        let mut reset_now = false;

        let closed = show_scifi_modal(
            ctx,
            "settings_modal",
            "НАСТРОЙКИ ИГРЫ",
            UiIcon::Gear,
            ACCENT_CYAN,
            780.0,
            574.0,
            None,
            |ui, inner, ui_s, close_flag| {
                let foot_h = 46.0 * ui_s;
                let tabs_h = 38.0 * ui_s;
                let tabs_r = Rect::from_min_size(inner.min, Vec2::new(inner.width(), tabs_h));
                ui.allocate_ui_at_rect(tabs_r, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0 * ui_s;
                        let tw = (inner.width() - 16.0 * ui_s) / 3.0;
                        for (t, label, icon) in [
                            (SettingsTab::Graphics, "Графика и экран", UiIcon::TowerEmblem),
                            (SettingsTab::Audio, "Звук", UiIcon::Bolt),
                            (SettingsTab::Controls, "Управление", UiIcon::Help),
                        ] {
                            let active = tab == t;
                            if tactical_button(
                                ui,
                                label,
                                if active { ACCENT_CYAN } else { ACCENT_SLATE },
                                Vec2::new(tw, tabs_h),
                                true,
                                Some(icon),
                                None,
                            )
                            .clicked()
                            {
                                tab = t;
                            }
                        }
                    });
                });

                let content_r = Rect::from_min_max(
                    Pos2::new(inner.left(), tabs_r.bottom() + 12.0 * ui_s),
                    Pos2::new(inner.right(), inner.bottom() - foot_h - 12.0 * ui_s),
                );
                draw_chamfer_panel(
                    ui.painter(),
                    content_r,
                    12.0 * ui_s,
                    BG_INSET,
                    BORDER_STRONG,
                    false,
                );

                ui.allocate_ui_at_rect(content_r.shrink(16.0 * ui_s), |ui| {
                    let cw = content_r.width() - 32.0 * ui_s;
                    match tab {
                        SettingsTab::Graphics => {
                            draw_section_title(ui, "КАЧЕСТВО ГРАФИКИ И ЭФФЕКТОВ", ACCENT_CYAN, 13.5 * ui_s);
                            ui.add_space(6.0 * ui_s);
                            let bw3 = (cw - 16.0 * ui_s) / 3.0;
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 8.0 * ui_s;
                                for q in GraphicsQuality::ALL {
                                    let active = draft.graphics == q;
                                    if tactical_button(
                                        ui,
                                        q.display_name(),
                                        if active { ACCENT_GREEN } else { ACCENT_SLATE },
                                        Vec2::new(bw3, 40.0 * ui_s),
                                        true,
                                        if active { Some(UiIcon::Check) } else { None },
                                        None,
                                    )
                                    .clicked()
                                    {
                                        draft.graphics = q;
                                    }
                                }
                            });
                            ui.add_space(4.0 * ui_s);
                            let q_desc = match draft.graphics {
                                GraphicsQuality::Low => "Низкое: сниженная частота перерисовки меню (40 мс) и отключение вспомогательных аур.",
                                GraphicsQuality::Medium => "Среднее: сбалансированная плавность орбитальных эффектов (~45 FPS в меню).",
                                GraphicsQuality::High => "Высокое: полная плавность эффектов (60 FPS) и свечение энергетических колец.",
                            };
                            ui.label(RichText::new(q_desc).size(11.8 * ui_s).color(TEXT_SECONDARY));

                            ui.add_space(14.0 * ui_s);
                            draw_section_title(ui, "РАЗРЕШЕНИЕ ОКНА", ACCENT_BLUE, 13.5 * ui_s);
                            ui.add_space(6.0 * ui_s);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 8.0 * ui_s;
                                for (rw, rh, lbl) in [
                                    (1280_u32, 720_u32, "1280 × 720 (HD)"),
                                    (1600, 900, "1600 × 900 (HD+)"),
                                    (1920, 1080, "1920 × 1080 (Full HD)"),
                                ] {
                                    let active = draft.resolution_w == rw && draft.resolution_h == rh;
                                    if tactical_button(
                                        ui,
                                        lbl,
                                        if active { ACCENT_CYAN } else { ACCENT_SLATE },
                                        Vec2::new(bw3, 40.0 * ui_s),
                                        true,
                                        if active { Some(UiIcon::Check) } else { None },
                                        None,
                                    )
                                    .clicked()
                                    {
                                        draft.resolution_w = rw;
                                        draft.resolution_h = rh;
                                    }
                                }
                            });

                            ui.add_space(14.0 * ui_s);
                            draw_section_title(ui, "РЕЖИМ ЭКРАНА", ACCENT_GOLD, 13.5 * ui_s);
                            ui.add_space(6.0 * ui_s);
                            let bw2 = (cw - 8.0 * ui_s) / 2.0;
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 8.0 * ui_s;
                                for (fs, lbl) in [
                                    (false, "Оконный режим"),
                                    (true, "На весь экран"),
                                ] {
                                    let active = draft.fullscreen == fs;
                                    if tactical_button(
                                        ui,
                                        lbl,
                                        if active { ACCENT_GOLD } else { ACCENT_SLATE },
                                        Vec2::new(bw2, 40.0 * ui_s),
                                        true,
                                        if active { Some(UiIcon::Check) } else { None },
                                        None,
                                    )
                                    .clicked()
                                    {
                                        draft.fullscreen = fs;
                                    }
                                }
                            });

                            if let Some(cur_speed) = solo_speed_cur {
                                ui.add_space(14.0 * ui_s);
                                draw_section_title(ui, "СКОРОСТЬ ОДИНОЧНОГО БОЯ", ACCENT_GREEN, 13.5 * ui_s);
                                ui.add_space(6.0 * ui_s);
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 8.0 * ui_s;
                                    for sp in [1.0_f32, 2.0, 3.0] {
                                        let active = (cur_speed - sp).abs() < 0.1;
                                        if tactical_button(
                                            ui,
                                            &format!("{}x", sp as u32),
                                            if active { ACCENT_GREEN } else { ACCENT_SLATE },
                                            Vec2::new(bw3, 36.0 * ui_s),
                                            true,
                                            None,
                                            None,
                                        )
                                        .clicked()
                                        {
                                            new_solo_speed = Some(sp);
                                        }
                                    }
                                });
                            }
                        }
                        SettingsTab::Audio => {
                            draw_section_title(ui, "ЗВУКОВЫЕ ЭФФЕКТЫ (SFX)", ACCENT_CYAN, 13.5 * ui_s);
                            ui.add_space(8.0 * ui_s);
                            let bw2 = (cw - 8.0 * ui_s) / 2.0;
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 8.0 * ui_s;
                                for (en, lbl) in [
                                    (true, "Звуковые эффекты: ВКЛ"),
                                    (false, "Звуковые эффекты: ВЫКЛ"),
                                ] {
                                    let active = draft.sfx_enabled == en;
                                    let col = if active && en {
                                        ACCENT_GREEN
                                    } else if active {
                                        ACCENT_RED
                                    } else {
                                        ACCENT_SLATE
                                    };
                                    if tactical_button(
                                        ui,
                                        lbl,
                                        col,
                                        Vec2::new(bw2, 42.0 * ui_s),
                                        true,
                                        if active { Some(UiIcon::Check) } else { None },
                                        None,
                                    )
                                    .clicked()
                                    {
                                        draft.sfx_enabled = en;
                                    }
                                }
                            });

                            ui.add_space(16.0 * ui_s);
                            draw_section_title(ui, "ОБЩАЯ ГРОМКОСТЬ", ACCENT_GOLD, 13.5 * ui_s);
                            ui.add_space(8.0 * ui_s);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 8.0 * ui_s;
                                if tactical_button(
                                    ui,
                                    "-10%",
                                    ACCENT_CYAN,
                                    Vec2::new(66.0 * ui_s, 36.0 * ui_s),
                                    draft.master_volume > 0,
                                    None,
                                    None,
                                )
                                .clicked()
                                {
                                    draft.master_volume = draft.master_volume.saturating_sub(10);
                                }
                                crate::ui_kit::tactical_progress_bar(
                                    ui,
                                    &format!("Громкость: {}%", draft.master_volume),
                                    draft.master_volume as f32 / 100.0,
                                    if draft.sfx_enabled { ACCENT_CYAN } else { ACCENT_SLATE },
                                    cw - 148.0 * ui_s,
                                    32.0 * ui_s,
                                );
                                if tactical_button(
                                    ui,
                                    "+10%",
                                    ACCENT_CYAN,
                                    Vec2::new(66.0 * ui_s, 36.0 * ui_s),
                                    draft.master_volume < 100,
                                    None,
                                    None,
                                )
                                .clicked()
                                {
                                    draft.master_volume = (draft.master_volume + 10).min(100);
                                }
                            });
                            ui.add_space(6.0 * ui_s);
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Точная настройка:").size(12.2 * ui_s).color(TEXT_SECONDARY));
                                ui.add(
                                    egui::Slider::new(&mut draft.master_volume, 0..=100)
                                        .show_value(true)
                                        .suffix("%"),
                                );
                            });

                            ui.add_space(16.0 * ui_s);
                            let (note_r, _) = ui.allocate_exact_size(Vec2::new(cw, 74.0 * ui_s), egui::Sense::hover());
                            draw_chamfer_panel(
                                ui.painter(),
                                note_r,
                                8.0 * ui_s,
                                BG_PANEL,
                                Color32::from_rgba_unmultiplied(63, 212, 255, 95),
                                false,
                            );
                            ui.allocate_ui_at_rect(note_r.shrink(12.0 * ui_s), |ui| {
                                ui.label(
                                    RichText::new("Примечание о сохранении звука")
                                        .size(12.8 * ui_s)
                                        .strong()
                                        .color(ACCENT_CYAN),
                                );
                                ui.add(
                                    egui::Label::new(
                                        RichText::new("Уровень громкости и флаг SFX сохраняются в профиль (%APPDATA%\\BastionClash\\profile.json) и применяются между сессиями без внешних аудио-библиотек.")
                                            .size(11.4 * ui_s)
                                            .color(TEXT_SECONDARY),
                                    )
                                    .wrap(true),
                                );
                            });
                        }
                        SettingsTab::Controls => {
                            draw_section_title(ui, "ГОРЯЧИЕ КЛАВИШИ В БОЮ", ACCENT_CYAN, 13.5 * ui_s);
                            ui.add_space(8.0 * ui_s);
                            let bindings = [
                                ("1 – 6", "Выбор башни для строительства (+ ЛКМ по полю)"),
                                ("Q W E R / A S D F", "Отправка отрядов противника по его маршруту"),
                                ("B", "Открыть / закрыть древо технологий (Тир 1–6)"),
                                ("U / T / X", "Выбранная башня: улучшить / сменить цель / продать"),
                                ("Z / C / V", "Навыки командира: Удар, Крио-импульс, Форсаж"),
                                ("G / H", "Улучшить экономику (+доход) / Починить Цитадель"),
                                ("Space", "Вызвать следующую волну досрочно (+бонус)"),
                                ("P / Esc", "Пауза в игре / Закрыть активное окно"),
                            ];
                            let col_w = (cw - 10.0 * ui_s) * 0.5;
                            let row_h = 62.0 * ui_s;
                            for chunk in bindings.chunks(2) {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 10.0 * ui_s;
                                    for &(key, desc) in chunk {
                                        let (kr, _) = ui.allocate_exact_size(Vec2::new(col_w, row_h), egui::Sense::hover());
                                        draw_chamfer_panel(
                                            ui.painter(),
                                            kr,
                                            7.0 * ui_s,
                                            BG_PANEL,
                                            Color32::from_rgba_unmultiplied(63, 212, 255, 85),
                                            false,
                                        );
                                        ui.allocate_ui_at_rect(kr.shrink2(Vec2::new(10.0 * ui_s, 7.0 * ui_s)), |ui| {
                                            ui.vertical(|ui| {
                                                ui.spacing_mut().item_spacing.y = 2.0 * ui_s;
                                                ui.label(RichText::new(format!("[{key}]")).size(12.8 * ui_s).strong().color(ACCENT_GOLD));
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(desc).size(11.3 * ui_s).color(TEXT_SECONDARY),
                                                    )
                                                    .wrap(true),
                                                );
                                            });
                                        });
                                    }
                                });
                                ui.add_space(8.0 * ui_s);
                            }
                        }
                    }
                });

                let foot_r = Rect::from_min_size(
                    Pos2::new(inner.left(), inner.bottom() - foot_h),
                    Vec2::new(inner.width(), foot_h),
                );
                ui.allocate_ui_at_rect(foot_r, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 10.0 * ui_s;
                        if tactical_button(
                            ui,
                            "Сбросить",
                            ACCENT_SLATE,
                            Vec2::new(146.0 * ui_s, 42.0 * ui_s),
                            true,
                            None,
                            None,
                        )
                        .clicked()
                        {
                            reset_now = true;
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 10.0 * ui_s;
                            if tactical_button(
                                ui,
                                "Закрыть",
                                ACCENT_CYAN,
                                Vec2::new(142.0 * ui_s, 42.0 * ui_s),
                                true,
                                None,
                                Some("Esc"),
                            )
                            .clicked()
                            {
                                *close_flag = true;
                            }
                            if tactical_button(
                                ui,
                                "Применить и сохранить",
                                ACCENT_GREEN,
                                Vec2::new(236.0 * ui_s, 42.0 * ui_s),
                                true,
                                Some(UiIcon::Check),
                                None,
                            )
                            .clicked()
                            {
                                apply_now = true;
                            }
                        });
                    });
                });
            },
        );

        self.settings_tab = tab;
        if let Some(sp) = new_solo_speed {
            if let Some(MatchDriver::Solo { speed, .. }) = &mut self.match_driver {
                *speed = sp;
            }
        }
        if reset_now {
            self.settings_draft = UserSettings::default();
        } else {
            self.settings_draft = draft;
        }
        if apply_now {
            self.apply_settings(ctx, self.settings_draft.clone());
            self.set_toast("Настройки применены и сохранены");
            self.show_settings = false;
        } else if closed {
            self.show_settings = false;
        }
    }

    fn ui_profile_modal(&mut self, ctx: &egui::Context) {
        let mut draft_name = self.profile_name_draft.clone();
        let prof = &self.profile;
        let avatar_tex = &self.assets.avatar;
        let mut save_name = false;

        let closed = show_scifi_modal(
            ctx,
            "profile_modal",
            "ПРОФИЛЬ КОМАНДИРА",
            UiIcon::Users,
            ACCENT_CYAN,
            760.0,
            530.0,
            Some((&format!("Уровень Lv.{}", prof.level), ACCENT_GOLD)),
            |ui, inner, ui_s, close_flag| {
                let foot_h = 46.0 * ui_s;
                let body_r = Rect::from_min_max(
                    inner.min,
                    Pos2::new(inner.right(), inner.bottom() - foot_h - 10.0 * ui_s),
                );
                let bw = body_r.width();

                ui.allocate_ui_at_rect(body_r, |ui| {
                    let top_h = 114.0 * ui_s;
                    let (top_r, _) = ui.allocate_exact_size(Vec2::new(bw, top_h), egui::Sense::hover());
                    draw_chamfer_panel(
                        ui.painter(),
                        top_r,
                        12.0 * ui_s,
                        BG_INSET,
                        ACCENT_CYAN,
                        false,
                    );
                    let av_r = Rect::from_min_size(
                        top_r.min + Vec2::new(14.0 * ui_s, (top_h - 86.0 * ui_s) * 0.5),
                        Vec2::splat(86.0 * ui_s),
                    );
                    draw_chamfer_panel(
                        ui.painter(),
                        av_r,
                        8.0 * ui_s,
                        BG_PANEL,
                        ACCENT_CYAN,
                        false,
                    );
                    ui.painter().image(
                        avatar_tex.id(),
                        av_r.shrink(3.0 * ui_s),
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );

                    let right_top_r = Rect::from_min_max(
                        Pos2::new(av_r.right() + 14.0 * ui_s, top_r.top() + 12.0 * ui_s),
                        Pos2::new(top_r.right() - 14.0 * ui_s, top_r.bottom() - 12.0 * ui_s),
                    );
                    ui.allocate_ui_at_rect(right_top_r, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0 * ui_s;
                            ui.label(RichText::new("Позывной:").size(13.0 * ui_s).color(TEXT_SECONDARY));
                            let edit_w = (right_top_r.width() - 256.0 * ui_s).max(160.0 * ui_s);
                            let te = egui::TextEdit::singleline(&mut draft_name)
                                .char_limit(18)
                                .desired_width(edit_w)
                                .font(FontId::proportional(15.5 * ui_s));
                            let resp = ui.add(te);
                            if resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                                save_name = true;
                            }
                            if tactical_button(
                                ui,
                                "Сохранить имя",
                                ACCENT_GREEN,
                                Vec2::new(164.0 * ui_s, 34.0 * ui_s),
                                !draft_name.trim().is_empty(),
                                Some(UiIcon::Check),
                                None,
                            )
                            .clicked()
                            {
                                save_name = true;
                            }
                        });
                        ui.add_space(10.0 * ui_s);
                        let req_xp = PlayerProfile::xp_for_next_level(prof.level);
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!("Lv.{}", prof.level))
                                    .size(16.0 * ui_s)
                                    .strong()
                                    .color(ACCENT_GOLD),
                            );
                            ui.add_space(6.0 * ui_s);
                            crate::ui_kit::tactical_progress_bar(
                                ui,
                                &format!("Опыт: {} / {} XP", prof.xp, req_xp),
                                prof.xp_progress(),
                                ACCENT_CYAN,
                                (right_top_r.width() - 78.0 * ui_s).max(180.0 * ui_s),
                                24.0 * ui_s,
                            );
                        });
                    });

                    ui.add_space(12.0 * ui_s);
                    let bal_h = 52.0 * ui_s;
                    let (bal_r, _) = ui.allocate_exact_size(Vec2::new(bw, bal_h), egui::Sense::hover());
                    draw_chamfer_panel(
                        ui.painter(),
                        bal_r,
                        10.0 * ui_s,
                        BG_INSET,
                        BORDER_STRONG,
                        false,
                    );
                    draw_gold_hex_coin_icon(
                        ui.painter(),
                        Pos2::new(bal_r.left() + 26.0 * ui_s, bal_r.center().y),
                        12.0 * ui_s,
                    );
                    ui.painter().text(
                        Pos2::new(bal_r.left() + 46.0 * ui_s, bal_r.center().y),
                        Align2::LEFT_CENTER,
                        format!("{} золота", format_gold(prof.gold)),
                        FontId::proportional(15.0 * ui_s),
                        ACCENT_GOLD,
                    );
                    draw_crystal_gem_icon(
                        ui.painter(),
                        Pos2::new(bal_r.left() + 228.0 * ui_s, bal_r.center().y),
                        12.0 * ui_s,
                    );
                    ui.painter().text(
                        Pos2::new(bal_r.left() + 248.0 * ui_s, bal_r.center().y),
                        Align2::LEFT_CENTER,
                        format!("{} кристаллов", format_gold(prof.crystals)),
                        FontId::proportional(15.0 * ui_s),
                        ACCENT_CYAN,
                    );
                    ui.painter().text(
                        Pos2::new(bal_r.right() - 16.0 * ui_s, bal_r.center().y),
                        Align2::RIGHT_CENTER,
                        format!("Выбранная эпоха: {}", prof.preferred_theme.epoch_label()),
                        FontId::proportional(13.0 * ui_s),
                        TEXT_SECONDARY,
                    );

                    ui.add_space(12.0 * ui_s);
                    draw_section_title(ui, "БОЕВАЯ СТАТИСТИКА КОМАНДИРА", ACCENT_CYAN, 13.5 * ui_s);
                    ui.add_space(8.0 * ui_s);

                    let winrate = if prof.matches_played == 0 {
                        "—".to_string()
                    } else {
                        format!("{}%", (prof.wins * 100) / prof.matches_played)
                    };
                    let stats = [
                        ("Всего матчей", format!("{}", prof.matches_played), ACCENT_CYAN),
                        ("Победы / Пораж.", format!("{} / {}", prof.wins, prof.losses), ACCENT_GREEN),
                        ("Процент побед", winrate, ACCENT_GOLD),
                        ("Убито врагов", format!("{}", prof.total_kills), ACCENT_RED),
                        ("Построено башен", format!("{}", prof.total_towers_built), ACCENT_BLUE),
                        ("Отправлено волн", format!("{}", prof.total_units_sent), ACCENT_CYAN),
                    ];
                    let card_gap = 10.0 * ui_s;
                    let card_w = (bw - 2.0 * card_gap) / 3.0;
                    let card_h = 84.0 * ui_s;
                    for chunk in stats.chunks(3) {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = card_gap;
                            for (lbl, val, col) in chunk {
                                let (sr, _) = ui.allocate_exact_size(Vec2::new(card_w, card_h), egui::Sense::hover());
                                draw_chamfer_panel(
                                    ui.painter(),
                                    sr,
                                    10.0 * ui_s,
                                    BG_INSET,
                                    Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 145),
                                    false,
                                );
                                ui.painter().text(
                                    Pos2::new(sr.center().x, sr.top() + 24.0 * ui_s),
                                    Align2::CENTER_CENTER,
                                    *lbl,
                                    FontId::proportional(12.2 * ui_s),
                                    TEXT_SECONDARY,
                                );
                                ui.painter().text(
                                    Pos2::new(sr.center().x, sr.top() + 56.0 * ui_s),
                                    Align2::CENTER_CENTER,
                                    val,
                                    FontId::proportional(22.0 * ui_s),
                                    *col,
                                );
                            }
                        });
                        ui.add_space(card_gap);
                    }
                });

                let foot_r = Rect::from_min_size(
                    Pos2::new(inner.left(), inner.bottom() - foot_h),
                    Vec2::new(inner.width(), foot_h),
                );
                ui.painter().text(
                    Pos2::new(foot_r.left() + 2.0, foot_r.center().y),
                    Align2::LEFT_CENTER,
                    "Прогресс сохраняется локально в profile.json",
                    FontId::proportional(11.8 * ui_s),
                    TEXT_MUTED,
                );
                ui.allocate_ui_at_rect(
                    Rect::from_min_size(
                        Pos2::new(foot_r.right() - 166.0 * ui_s, foot_r.top() + 2.0 * ui_s),
                        Vec2::new(166.0 * ui_s, 42.0 * ui_s),
                    ),
                    |ui| {
                        if tactical_button(
                            ui,
                            "Закрыть",
                            ACCENT_CYAN,
                            Vec2::new(166.0 * ui_s, 42.0 * ui_s),
                            true,
                            None,
                            Some("Esc"),
                        )
                        .clicked()
                        {
                            *close_flag = true;
                        }
                    },
                );
            },
        );

        self.profile_name_draft = draft_name;
        if save_name {
            let trimmed = self.profile_name_draft.trim();
            if !trimmed.is_empty() {
                self.profile.name = trimmed.chars().take(18).collect();
                self.profile.sanitize();
                self.profile_name_draft = self.profile.name.clone();
                self.draft_lobby_name = format!("Арена {}", self.profile.name);
                self.persist_profile();
                self.set_toast(format!("Имя командира: {}", self.profile.name));
            }
        }
        if closed {
            self.show_profile_modal = false;
        }
    }

    fn ui_messages_modal(&mut self, ctx: &egui::Context) {
        let notices = self.profile.notifications.clone();
        let mut clear_all = false;

        let closed = show_scifi_modal(
            ctx,
            "messages_modal",
            "УВЕДОМЛЕНИЯ И НАГРАДЫ",
            UiIcon::Help,
            ACCENT_CYAN,
            720.0,
            490.0,
            Some((&format!("Записей: {}", notices.len()), ACCENT_CYAN)),
            |ui, inner, ui_s, close_flag| {
                let foot_h = 46.0 * ui_s;
                let body_r = Rect::from_min_max(
                    inner.min,
                    Pos2::new(inner.right(), inner.bottom() - foot_h - 10.0 * ui_s),
                );
                let scroll_w = (body_r.width() - 12.0 * ui_s).max(200.0);

                ui.allocate_ui_at_rect(body_r, |ui| {
                    egui::ScrollArea::vertical().max_height(body_r.height()).show(ui, |ui| {
                        ui.set_width(scroll_w);
                        if notices.is_empty() {
                            let (er, _) = ui.allocate_exact_size(Vec2::new(scroll_w, 120.0 * ui_s), egui::Sense::hover());
                            draw_chamfer_panel(
                                ui.painter(),
                                er,
                                10.0 * ui_s,
                                BG_INSET,
                                BORDER_STRONG,
                                false,
                            );
                            ui.painter().text(
                                er.center() - Vec2::new(0.0, 12.0 * ui_s),
                                Align2::CENTER_CENTER,
                                "Список уведомлений пуст",
                                FontId::proportional(16.0 * ui_s),
                                TEXT_PRIMARY,
                            );
                            ui.painter().text(
                                er.center() + Vec2::new(0.0, 14.0 * ui_s),
                                Align2::CENTER_CENTER,
                                "Результаты матчей, повышения уровня и бонусы будут отображаться здесь.",
                                FontId::proportional(12.2 * ui_s),
                                TEXT_SECONDARY,
                            );
                        } else {
                            for note in &notices {
                                let accent = if note.is_reward { ACCENT_GOLD } else { ACCENT_CYAN };
                                let (nr, _) = ui.allocate_exact_size(Vec2::new(scroll_w, 72.0 * ui_s), egui::Sense::hover());
                                draw_chamfer_panel(
                                    ui.painter(),
                                    nr,
                                    9.0 * ui_s,
                                    BG_INSET,
                                    Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 155),
                                    false,
                                );
                                let ic_pos = Pos2::new(nr.left() + 26.0 * ui_s, nr.center().y);
                                if note.is_reward {
                                    draw_gold_hex_coin_icon(ui.painter(), ic_pos, 13.0 * ui_s);
                                } else {
                                    draw_envelope_icon(ui.painter(), ic_pos, 22.0 * ui_s, ACCENT_CYAN, false);
                                }
                                let tx_r = Rect::from_min_max(
                                    Pos2::new(nr.left() + 50.0 * ui_s, nr.top() + 9.0 * ui_s),
                                    Pos2::new(nr.right() - 14.0 * ui_s, nr.bottom() - 8.0 * ui_s),
                                );
                                ui.allocate_ui_at_rect(tx_r, |ui| {
                                    ui.spacing_mut().item_spacing.y = 3.0 * ui_s;
                                    ui.label(RichText::new(&note.title).size(13.8 * ui_s).strong().color(accent));
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&note.detail).size(11.8 * ui_s).color(TEXT_SECONDARY),
                                        )
                                        .wrap(true),
                                    );
                                });
                                ui.add_space(8.0 * ui_s);
                            }
                        }
                    });
                });

                let foot_r = Rect::from_min_size(
                    Pos2::new(inner.left(), inner.bottom() - foot_h),
                    Vec2::new(inner.width(), foot_h),
                );
                ui.allocate_ui_at_rect(foot_r, |ui| {
                    ui.horizontal(|ui| {
                        if tactical_button(
                            ui,
                            "Очистить историю",
                            ACCENT_SLATE,
                            Vec2::new(190.0 * ui_s, 42.0 * ui_s),
                            !notices.is_empty(),
                            None,
                            None,
                        )
                        .clicked()
                        {
                            clear_all = true;
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if tactical_button(
                                ui,
                                "Закрыть",
                                ACCENT_CYAN,
                                Vec2::new(166.0 * ui_s, 42.0 * ui_s),
                                true,
                                None,
                                Some("Esc"),
                            )
                            .clicked()
                            {
                                *close_flag = true;
                            }
                        });
                    });
                });
            },
        );

        if clear_all {
            self.profile.mark_all_read();
            self.profile.clear_read_notices();
            self.persist_profile();
            self.set_toast("Уведомления очищены");
        }
        if closed {
            self.show_messages_modal = false;
        }
    }

    fn ui_currency_modal(&mut self, ctx: &egui::Context) {
        let gold = self.profile.gold;
        let crystals = self.profile.crystals;
        let starter_claimed = self.profile.starter_grant_claimed;
        let mut claim_starter = false;
        let mut exch_c2g = false;
        let mut exch_g2c = false;
        let mut open_shop = false;

        let closed = show_scifi_modal(
            ctx,
            "currency_modal",
            "РЕСУРСЫ И ОБМЕН СНАБЖЕНИЯ",
            UiIcon::Coin,
            ACCENT_GOLD,
            720.0,
            574.0,
            None,
            |ui, inner, ui_s, close_flag| {
                let foot_h = 46.0 * ui_s;
                let body_r = Rect::from_min_max(
                    inner.min,
                    Pos2::new(inner.right(), inner.bottom() - foot_h - 10.0 * ui_s),
                );
                let bw = body_r.width();

                ui.allocate_ui_at_rect(body_r, |ui| {
                    let top_gap = 12.0 * ui_s;
                    let half_w = (bw - top_gap) * 0.5;
                    let bal_h = 70.0 * ui_s;
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = top_gap;
                        let (gr, _) = ui.allocate_exact_size(Vec2::new(half_w, bal_h), egui::Sense::hover());
                        draw_chamfer_panel(ui.painter(), gr, 10.0 * ui_s, BG_INSET, ACCENT_GOLD, false);
                        draw_gold_hex_coin_icon(ui.painter(), Pos2::new(gr.left() + 34.0 * ui_s, gr.center().y), 17.0 * ui_s);
                        ui.painter().text(
                            Pos2::new(gr.left() + 62.0 * ui_s, gr.top() + 22.0 * ui_s),
                            Align2::LEFT_CENTER,
                            "Золото командира",
                            FontId::proportional(12.2 * ui_s),
                            TEXT_SECONDARY,
                        );
                        ui.painter().text(
                            Pos2::new(gr.left() + 62.0 * ui_s, gr.top() + 47.0 * ui_s),
                            Align2::LEFT_CENTER,
                            format_gold(gold),
                            FontId::proportional(24.0 * ui_s),
                            ACCENT_GOLD,
                        );

                        let (cr, _) = ui.allocate_exact_size(Vec2::new(half_w, bal_h), egui::Sense::hover());
                        draw_chamfer_panel(ui.painter(), cr, 10.0 * ui_s, BG_INSET, ACCENT_CYAN, false);
                        draw_crystal_gem_icon(ui.painter(), Pos2::new(cr.left() + 34.0 * ui_s, cr.center().y), 17.0 * ui_s);
                        ui.painter().text(
                            Pos2::new(cr.left() + 62.0 * ui_s, cr.top() + 22.0 * ui_s),
                            Align2::LEFT_CENTER,
                            "Кристаллы энергии",
                            FontId::proportional(12.2 * ui_s),
                            TEXT_SECONDARY,
                        );
                        ui.painter().text(
                            Pos2::new(cr.left() + 62.0 * ui_s, cr.top() + 47.0 * ui_s),
                            Align2::LEFT_CENTER,
                            format_gold(crystals),
                            FontId::proportional(24.0 * ui_s),
                            ACCENT_CYAN,
                        );
                    });

                    ui.add_space(12.0 * ui_s);
                    let grant_h = 84.0 * ui_s;
                    let (grant_r, _) = ui.allocate_exact_size(Vec2::new(bw, grant_h), egui::Sense::hover());
                    draw_chamfer_panel(
                        ui.painter(),
                        grant_r,
                        10.0 * ui_s,
                        BG_INSET,
                        if starter_claimed { BORDER_STRONG } else { ACCENT_GREEN },
                        !starter_claimed,
                    );
                    ui.painter().text(
                        Pos2::new(grant_r.left() + 16.0 * ui_s, grant_r.top() + 26.0 * ui_s),
                        Align2::LEFT_CENTER,
                        "Стартовый комплект снабжения",
                        FontId::proportional(15.5 * ui_s),
                        TEXT_PRIMARY,
                    );
                    ui.painter().text(
                        Pos2::new(grant_r.left() + 16.0 * ui_s, grant_r.top() + 54.0 * ui_s),
                        Align2::LEFT_CENTER,
                        "+150 золота и +15 кристаллов (однократный игровой бонус профиля)",
                        FontId::proportional(12.2 * ui_s),
                        TEXT_SECONDARY,
                    );
                    let grant_btn_r = Rect::from_min_size(
                        Pos2::new(grant_r.right() - 210.0 * ui_s, grant_r.center().y - 21.0 * ui_s),
                        Vec2::new(194.0 * ui_s, 42.0 * ui_s),
                    );
                    ui.allocate_ui_at_rect(grant_btn_r, |ui| {
                        if starter_claimed {
                            if tactical_button(
                                ui,
                                "✓ Получено",
                                ACCENT_SLATE,
                                grant_btn_r.size(),
                                false,
                                Some(UiIcon::Check),
                                None,
                            )
                            .clicked()
                            {}
                        } else if tactical_button(
                            ui,
                            "Получить бонус",
                            ACCENT_GREEN,
                            grant_btn_r.size(),
                            true,
                            Some(UiIcon::Coin),
                            None,
                        )
                        .clicked()
                        {
                            claim_starter = true;
                        }
                    });

                    ui.add_space(12.0 * ui_s);
                    draw_section_title(ui, "ОБМЕН РЕСУРСОВ ПРОФИЛЯ", ACCENT_CYAN, 13.5 * ui_s);
                    ui.add_space(8.0 * ui_s);

                    for (title, sub, ok, btn_lbl, btn_col, flag) in [
                        (
                            "Конвертация кристаллов в золото",
                            "10 кристаллов → +100 золота на счёт командира",
                            crystals >= 10,
                            "10 крист. → 100 зол.",
                            ACCENT_GOLD,
                            &mut exch_c2g,
                        ),
                        (
                            "Синтез кристаллов из золота",
                            "150 золота → +10 кристаллов энергии",
                            gold >= 150,
                            "150 зол. → 10 крист.",
                            ACCENT_CYAN,
                            &mut exch_g2c,
                        ),
                    ] {
                        let (er, _) = ui.allocate_exact_size(Vec2::new(bw, 66.0 * ui_s), egui::Sense::hover());
                        draw_chamfer_panel(ui.painter(), er, 9.0 * ui_s, BG_INSET, BORDER_STRONG, false);
                        ui.painter().text(
                            Pos2::new(er.left() + 16.0 * ui_s, er.top() + 21.0 * ui_s),
                            Align2::LEFT_CENTER,
                            title,
                            FontId::proportional(14.0 * ui_s),
                            TEXT_PRIMARY,
                        );
                        ui.painter().text(
                            Pos2::new(er.left() + 16.0 * ui_s, er.top() + 44.0 * ui_s),
                            Align2::LEFT_CENTER,
                            sub,
                            FontId::proportional(11.8 * ui_s),
                            TEXT_SECONDARY,
                        );
                        let br = Rect::from_min_size(
                            Pos2::new(er.right() - 210.0 * ui_s, er.center().y - 19.0 * ui_s),
                            Vec2::new(194.0 * ui_s, 38.0 * ui_s),
                        );
                        ui.allocate_ui_at_rect(br, |ui| {
                            if tactical_button(
                                ui,
                                btn_lbl,
                                btn_col,
                                br.size(),
                                ok,
                                None,
                                None,
                            )
                            .clicked()
                            {
                                *flag = true;
                            }
                        });
                        ui.add_space(8.0 * ui_s);
                    }

                    let (rule_r, _) = ui.allocate_exact_size(Vec2::new(bw, 56.0 * ui_s), egui::Sense::hover());
                    draw_chamfer_panel(
                        ui.painter(),
                        rule_r,
                        8.0 * ui_s,
                        BG_PANEL,
                        Color32::from_rgba_unmultiplied(63, 212, 255, 85),
                        false,
                    );
                    ui.allocate_ui_at_rect(rule_r.shrink(10.0 * ui_s), |ui| {
                        ui.add(
                            egui::Label::new(
                                RichText::new("Заработок в боях: завершение матчей и победы автоматически начисляют золото, кристаллы и опыт (XP) пропорционально волнам и исследованиям.")
                                    .size(11.4 * ui_s)
                                    .color(TEXT_SECONDARY),
                            )
                            .wrap(true),
                        );
                    });
                });

                let foot_r = Rect::from_min_size(
                    Pos2::new(inner.left(), inner.bottom() - foot_h),
                    Vec2::new(inner.width(), foot_h),
                );
                ui.allocate_ui_at_rect(
                    Rect::from_min_size(
                        Pos2::new(foot_r.left(), foot_r.top() + 2.0 * ui_s),
                        Vec2::new(236.0 * ui_s, 42.0 * ui_s),
                    ),
                    |ui| {
                        if tactical_button(
                            ui,
                            "Магазин скинов 2077",
                            ACCENT_GOLD,
                            Vec2::new(236.0 * ui_s, 42.0 * ui_s),
                            true,
                            Some(UiIcon::Crown),
                            None,
                        )
                        .clicked()
                        {
                            *close_flag = true;
                            open_shop = true;
                        }
                    },
                );
                ui.allocate_ui_at_rect(
                    Rect::from_min_size(
                        Pos2::new(foot_r.right() - 166.0 * ui_s, foot_r.top() + 2.0 * ui_s),
                        Vec2::new(166.0 * ui_s, 42.0 * ui_s),
                    ),
                    |ui| {
                        if tactical_button(
                            ui,
                            "Закрыть",
                            ACCENT_CYAN,
                            Vec2::new(166.0 * ui_s, 42.0 * ui_s),
                            true,
                            None,
                            Some("Esc"),
                        )
                        .clicked()
                        {
                            *close_flag = true;
                        }
                    },
                );
            },
        );

        if claim_starter && self.profile.claim_starter_grant() {
            self.persist_profile();
            self.set_toast("Получено: +150 золота и +15 кристаллов");
        }
        if exch_c2g && self.profile.exchange_crystals_to_gold(10, 100) {
            self.persist_profile();
            self.set_toast("Обмен: -10 крист. → +100 зол.");
        }
        if exch_g2c && self.profile.exchange_gold_to_crystals(150, 10) {
            self.persist_profile();
            self.set_toast("Обмен: -150 зол. → +10 крист.");
        }
        if closed {
            self.show_currency_modal = false;
        }
        if open_shop {
            self.show_currency_modal = false;
            self.show_skin_shop = true;
        }
    }

    fn ui_network_modal(&mut self, ctx: &egui::Context) {
        let (lan_online, lan_text) = self.lan_connection_state();
        let local_ip = self.local_ip_cached.clone();
        let mut refresh_ip = false;
        let mut open_host = false;
        let mut open_browser = false;

        let closed = show_scifi_modal(
            ctx,
            "network_modal",
            "СЕТЕВОЕ СОЕДИНЕНИЕ (LAN)",
            UiIcon::Users,
            if lan_online { ACCENT_GREEN } else { ACCENT_GOLD },
            750.0,
            458.0,
            None,
            |ui, inner, ui_s, close_flag| {
                let foot_h = 46.0 * ui_s;
                let body_r = Rect::from_min_max(
                    inner.min,
                    Pos2::new(inner.right(), inner.bottom() - foot_h - 10.0 * ui_s),
                );
                let bw = body_r.width();
                let st_col = if lan_online { ACCENT_GREEN } else { ACCENT_GOLD };

                ui.allocate_ui_at_rect(body_r, |ui| {
                    let (st_r, _) = ui.allocate_exact_size(Vec2::new(bw, 88.0 * ui_s), egui::Sense::hover());
                    draw_chamfer_panel(ui.painter(), st_r, 11.0 * ui_s, BG_INSET, st_col, true);
                    draw_wifi_signal_icon(
                        ui.painter(),
                        Pos2::new(st_r.left() + 40.0 * ui_s, st_r.center().y),
                        34.0 * ui_s,
                        st_col,
                    );
                    ui.painter().text(
                        Pos2::new(st_r.left() + 76.0 * ui_s, st_r.top() + 28.0 * ui_s),
                        Align2::LEFT_CENTER,
                        if lan_online { "Состояние сети: ГОТОВО К LAN" } else { "Состояние сети: ТОЛЬКО LOCALHOST / ОФЛАЙН" },
                        FontId::proportional(15.5 * ui_s),
                        st_col,
                    );
                    ui.painter().text(
                        Pos2::new(st_r.left() + 76.0 * ui_s, st_r.top() + 56.0 * ui_s),
                        Align2::LEFT_CENTER,
                        &lan_text,
                        FontId::proportional(13.0 * ui_s),
                        TEXT_PRIMARY,
                    );

                    ui.add_space(12.0 * ui_s);
                    let (info_r, _) = ui.allocate_exact_size(Vec2::new(bw, 114.0 * ui_s), egui::Sense::hover());
                    draw_chamfer_panel(ui.painter(), info_r, 10.0 * ui_s, BG_INSET, BORDER_STRONG, false);
                    ui.allocate_ui_at_rect(info_r.shrink(14.0 * ui_s), |ui| {
                        ui.spacing_mut().item_spacing.y = 6.0 * ui_s;
                        for (k, v) in [
                            ("Локальный IPv4:", local_ip.as_str()),
                            ("Порт комнаты (TCP):", &format!("{DEFAULT_TCP_PORT}")),
                            ("Автопоиск LAN (UDP):", &format!("{DISCOVERY_PORT_START}–{DISCOVERY_PORT_END}")),
                        ] {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(k).size(13.0 * ui_s).color(TEXT_SECONDARY));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.label(RichText::new(v).size(13.5 * ui_s).strong().color(ACCENT_CYAN));
                                });
                            });
                        }
                    });

                    ui.add_space(10.0 * ui_s);
                    let (tip_r, _) = ui.allocate_exact_size(Vec2::new(bw, 66.0 * ui_s), egui::Sense::hover());
                    draw_chamfer_panel(
                        ui.painter(),
                        tip_r,
                        8.0 * ui_s,
                        BG_PANEL,
                        Color32::from_rgba_unmultiplied(63, 212, 255, 80),
                        false,
                    );
                    ui.allocate_ui_at_rect(tip_r.shrink(10.0 * ui_s), |ui| {
                        ui.add(
                            egui::Label::new(
                                RichText::new("Для игры по локальной сети откройте комнату или запустите поиск LAN. Игроки в одной Wi-Fi / Ethernet сети могут войти автоматически или по IP:порту.")
                                    .size(11.8 * ui_s)
                                    .color(TEXT_SECONDARY),
                            )
                            .wrap(true),
                        );
                    });
                });

                let foot_r = Rect::from_min_size(
                    Pos2::new(inner.left(), inner.bottom() - foot_h),
                    Vec2::new(inner.width(), foot_h),
                );
                ui.allocate_ui_at_rect(foot_r, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0 * ui_s;
                        if tactical_button(
                            ui,
                            "Обновить IP",
                            ACCENT_SLATE,
                            Vec2::new(136.0 * ui_s, 42.0 * ui_s),
                            true,
                            None,
                            None,
                        )
                        .clicked()
                        {
                            refresh_ip = true;
                        }
                        if tactical_button(
                            ui,
                            "Создать комнату",
                            ACCENT_GREEN,
                            Vec2::new(172.0 * ui_s, 42.0 * ui_s),
                            true,
                            Some(UiIcon::Users),
                            None,
                        )
                        .clicked()
                        {
                            open_host = true;
                        }
                        if tactical_button(
                            ui,
                            "Найти игру",
                            ACCENT_BLUE,
                            Vec2::new(152.0 * ui_s, 42.0 * ui_s),
                            true,
                            Some(UiIcon::Search),
                            None,
                        )
                        .clicked()
                        {
                            open_browser = true;
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if tactical_button(
                                ui,
                                "Закрыть",
                                ACCENT_CYAN,
                                Vec2::new(130.0 * ui_s, 42.0 * ui_s),
                                true,
                                None,
                                Some("Esc"),
                            )
                            .clicked()
                            {
                                *close_flag = true;
                            }
                        });
                    });
                });
            },
        );

        if refresh_ip {
            self.local_ip_cached = detect_local_ip();
            self.set_toast(format!("IP обновлён: {}", self.local_ip_cached));
        }
        if open_host {
            self.show_network_modal = false;
            self.start_hosting_lobby();
        } else if open_browser {
            self.show_network_modal = false;
            self.scan_rx = Some(spawn_lan_scan());
            self.screen = AppScreen::LobbyBrowser;
        } else if closed {
            self.show_network_modal = false;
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
        let pal = active_theme.palette();
        let mut tab = self.help_tab.min(5);
        let badge_text = format!("Эпоха: {}", active_theme.display_name());
        let assets = &self.assets;

        let closed = show_scifi_modal(
            ctx,
            "help_modal_panel",
            "РУКОВОДСТВО КОМАНДИРА",
            UiIcon::Help,
            ACCENT_CYAN,
            960.0,
            664.0,
            Some((&badge_text, ACCENT_CYAN)),
            |ui, inner, ui_s, close_flag| {
                let foot_h = 46.0 * ui_s;
                let tabs_h = 36.0 * ui_s;
                let tabs_r = Rect::from_min_size(inner.min, Vec2::new(inner.width(), tabs_h));
                let tab_labels = [
                    "Основы игры",
                    "Башни (6)",
                    "Улучшения",
                    "Исследования",
                    "Враги и навыки",
                    "LAN сеть",
                ];
                ui.allocate_ui_at_rect(tabs_r, |ui| {
                    ui.horizontal(|ui| {
                        let gap = 6.0 * ui_s;
                        ui.spacing_mut().item_spacing.x = gap;
                        let tw = (inner.width() - gap * (tab_labels.len() as f32 - 1.0)) / tab_labels.len() as f32;
                        for (idx, lbl) in tab_labels.iter().enumerate() {
                            let active = tab == idx;
                            if tactical_button(
                                ui,
                                lbl,
                                if active { ACCENT_CYAN } else { ACCENT_SLATE },
                                Vec2::new(tw, tabs_h),
                                true,
                                None,
                                None,
                            )
                            .clicked()
                            {
                                tab = idx;
                            }
                        }
                    });
                });

                let body_r = Rect::from_min_max(
                    Pos2::new(inner.left(), tabs_r.bottom() + 10.0 * ui_s),
                    Pos2::new(inner.right(), inner.bottom() - foot_h - 10.0 * ui_s),
                );
                let scroll_w = (body_r.width() - 12.0 * ui_s).max(200.0);

                ui.allocate_ui_at_rect(body_r, |ui| {
                    egui::ScrollArea::vertical().max_height(body_r.height()).show(ui, |ui| {
                        ui.set_width(scroll_w);
                        match tab {
                            0 => {
                                draw_section_title(ui, "ОСНОВНЫЕ ПРАВИЛА И ЦЕЛЬ БОЯ", ACCENT_CYAN, 13.8 * ui_s);
                                ui.add_space(6.0 * ui_s);
                                let basics = [
                                    (
                                        "1. Защита Цитадели и Режимы",
                                        "Удерживайте волны до Цитадели. Режимы: Отправка волн, Выживание, Встречный штурм, Хаос-рулетка, Триумвират (1v1v1), Кооперация ИИ (2–5 союзников, 20 волн) и автономная Песочница.",
                                        ACCENT_CYAN,
                                    ),
                                    (
                                        "2. Экономика, Ферма [7] и лимиты",
                                        "Ферма (Ур. I–V: 200 / 500 / 750 / 1250 / 2000 зол.) даёт +100..+2400 зол./12 с. Отправка врагов не даёт пассивный доход, ограничена 1 Боссом, 5 Мини-боссами и 10 всего одновременно; каждый убитый враг даёт 100% монет.",
                                        ACCENT_GOLD,
                                    ),
                                    (
                                        "3. Супероружие [K] (от 150 000 зол.)",
                                        "При накоплении 150 000 зол. открывается удар эпохи (запуск 100 000 зол., КД 90 с): за 4 с до удара звенит общая тревога, после удара доход снижается на 60% на 35 с.",
                                        ACCENT_RED,
                                    ),
                                    (
                                        "4. Профиль, Биомы и Скины 2077",
                                        "9 выбираемых биомов, награды XP/золота/кристаллов за матчи (кроме Песочницы) и косметические коллекции Silver & Gold для 2077 (0 игровых бонусов).",
                                        ACCENT_GREEN,
                                    ),
                                ];
                                let gap = 10.0 * ui_s;
                                let cw = (scroll_w - gap) * 0.5;
                                for chunk in basics.chunks(2) {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = gap;
                                        for (t, desc, col) in chunk {
                                            let (cr, _) = ui.allocate_exact_size(Vec2::new(cw, 92.0 * ui_s), egui::Sense::hover());
                                            draw_chamfer_panel(ui.painter(), cr, 9.0 * ui_s, BG_INSET, *col, false);
                                            ui.allocate_ui_at_rect(cr.shrink(11.0 * ui_s), |ui| {
                                                ui.vertical(|ui| {
                                                    ui.spacing_mut().item_spacing.y = 4.0 * ui_s;
                                                    ui.label(RichText::new(*t).size(13.8 * ui_s).strong().color(*col));
                                                    ui.add(egui::Label::new(RichText::new(*desc).size(11.4 * ui_s).color(TEXT_SECONDARY)).wrap(true));
                                                });
                                            });
                                        }
                                    });
                                    ui.add_space(gap);
                                }

                                ui.add_space(6.0 * ui_s);
                                draw_section_title(ui, &format!("БАЗОВЫЙ АРСЕНАЛ ЭПОХИ «{}»", active_theme.display_name()), ACCENT_GOLD, 13.5 * ui_s);
                                ui.add_space(6.0 * ui_s);
                                let tc_w = (scroll_w - 5.0 * 8.0 * ui_s) / 6.0;
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 8.0 * ui_s;
                                    for kind in TowerKind::ALL {
                                        let (tr, _) = ui.allocate_exact_size(Vec2::new(tc_w, 128.0 * ui_s), egui::Sense::hover());
                                        let t_col = pal.tower_colors[kind.index()];
                                        draw_chamfer_panel(ui.painter(), tr, 8.0 * ui_s, BG_INSET, t_col, false);
                                        let ic = Rect::from_center_size(Pos2::new(tr.center().x, tr.top() + 36.0 * ui_s), Vec2::splat(52.0 * ui_s));
                                        ui.painter().image(assets.tower_icon(active_theme, kind).id(), ic, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                                        ui.painter().text(Pos2::new(tr.center().x, tr.top() + 74.0 * ui_s), Align2::CENTER_CENTER, active_theme.tower_name(kind), FontId::proportional(11.4 * ui_s), TEXT_PRIMARY);
                                        ui.painter().text(Pos2::new(tr.center().x, tr.top() + 92.0 * ui_s), Align2::CENTER_CENTER, format!("[{}] Тир {}", kind.hotkey(), kind.required_research_tier()), FontId::proportional(10.8 * ui_s), TEXT_SECONDARY);
                                        ui.painter().text(Pos2::new(tr.center().x, tr.top() + 110.0 * ui_s), Align2::CENTER_CENTER, format!("{} зол.", kind.build_cost()), FontId::proportional(11.4 * ui_s), ACCENT_GOLD);
                                    }
                                });
                            }
                            1 => {
                                draw_section_title(ui, &format!("СТРОИТЕЛЬСТВО БАШЕН («{}»)", active_theme.display_name()), ACCENT_CYAN, 13.8 * ui_s);
                                ui.add_space(6.0 * ui_s);
                                let gap = 10.0 * ui_s;
                                let card_w = (scroll_w - 2.0 * gap) / 3.0;
                                let card_h = 98.0 * ui_s;
                                for row in TowerKind::ALL.chunks(3) {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = gap;
                                        for &kind in row {
                                            let (cr, _) = ui.allocate_exact_size(Vec2::new(card_w, card_h), egui::Sense::hover());
                                            let t_col = pal.tower_colors[kind.index()];
                                            draw_chamfer_panel(ui.painter(), cr, 8.0 * ui_s, BG_INSET, Color32::from_rgba_unmultiplied(t_col.r(), t_col.g(), t_col.b(), 185), false);
                                            let ic_r = Rect::from_min_size(cr.min + Vec2::new(10.0 * ui_s, (card_h - 60.0 * ui_s) * 0.5), Vec2::splat(60.0 * ui_s));
                                            draw_chamfer_panel(ui.painter(), ic_r, 6.0 * ui_s, BG_PANEL, t_col.gamma_multiply(0.65), false);
                                            ui.painter().image(assets.tower_icon(active_theme, kind).id(), ic_r.shrink(3.0 * ui_s), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                                            let tx = ic_r.right() + 10.0 * ui_s;
                                            ui.painter().text(Pos2::new(tx, cr.top() + 26.0 * ui_s), Align2::LEFT_CENTER, format!("[{}] {}", kind.hotkey(), active_theme.tower_name(kind)), FontId::proportional(13.4 * ui_s), TEXT_PRIMARY);
                                            ui.painter().text(Pos2::new(tx, cr.top() + 50.0 * ui_s), Align2::LEFT_CENTER, kind.role_tag(), FontId::proportional(11.4 * ui_s), TEXT_SECONDARY);
                                            ui.painter().text(Pos2::new(tx, cr.top() + 73.0 * ui_s), Align2::LEFT_CENTER, format!("{} зол.  •  Треб. Тир {}", kind.build_cost(), kind.required_research_tier()), FontId::proportional(11.8 * ui_s), ACCENT_GOLD);
                                        }
                                    });
                                    ui.add_space(gap);
                                }
                                ui.add_space(6.0 * ui_s);
                                let (note_r, _) = ui.allocate_exact_size(Vec2::new(scroll_w, 84.0 * ui_s), egui::Sense::hover());
                                draw_chamfer_panel(ui.painter(), note_r, 8.0 * ui_s, BG_INSET, BORDER_STRONG, false);
                                ui.allocate_ui_at_rect(note_r.shrink(12.0 * ui_s), |ui| {
                                    ui.label(RichText::new("• Как строить: перетащите карточку башни на зелёную ячейку карты или нажмите [1]–[6] и кликните ЛКМ.").size(12.0 * ui_s).color(TEXT_SECONDARY));
                                    ui.label(RichText::new("• Синяя подсказка показывает маршрут и дальность выбранной башни до подтверждения постройки.").size(12.0 * ui_s).color(TEXT_SECONDARY));
                                });
                            }
                            2 => {
                                draw_section_title(ui, "УЛУЧШЕНИЕ СООРУЖЕНИЙ И УПРАВЛЕНИЕ БАЗОЙ", ACCENT_GREEN, 13.8 * ui_s);
                                ui.add_space(8.0 * ui_s);
                                for (title, body, col) in [
                                    ("Улучшение башен [U] (Уровни 1–5)", "Кликните по установленной башне на арене — справа откроется инспектор характеристик (Урон, Дальность, Скорость атаки). Максимальный уровень башни растёт вместе с вашим Тиром исследований: Тир 0 → Ур.1, Тир 1–2 → Ур.2, Тир 3 → Ур.3, Тир 4 → Ур.4, Тир 5–6 → Ур.5.", ACCENT_GREEN),
                                    ("Приоритет цели [T]", "Переключайте режим наведения башни: «Первый у цели», «Ближайший» или «Сильнейший» (с максимальным текущим HP).", ACCENT_CYAN),
                                    ("Демонтаж и возврат золота [X]", "Продажа выбранной башни мгновенно возвращает 70% вложенных средств и освобождает ячейку под новую застройку.", ACCENT_RED),
                                    ("Экономика [G] и Ремонт Цитадели [H]", "Кнопка экономики [G] повышает регулярный пассивный доход. Ремонт [H] восстанавливает часть прочности вашей базы (имеет перезарядку).", ACCENT_GOLD),
                                ] {
                                    let (rr, _) = ui.allocate_exact_size(Vec2::new(scroll_w, 76.0 * ui_s), egui::Sense::hover());
                                    draw_chamfer_panel(ui.painter(), rr, 9.0 * ui_s, BG_INSET, col, false);
                                    ui.allocate_ui_at_rect(rr.shrink(12.0 * ui_s), |ui| {
                                        ui.label(RichText::new(title).size(13.5 * ui_s).strong().color(col));
                                        ui.add(egui::Label::new(RichText::new(body).size(11.6 * ui_s).color(TEXT_SECONDARY)).wrap(true));
                                    });
                                    ui.add_space(8.0 * ui_s);
                                }
                            }
                            3 => {
                                draw_section_title(ui, "СОЗВЕЗДИЕ ИССЛЕДОВАНИЙ (127 УЗЛОВ) И 10 ВЕТОК [B]", ACCENT_CYAN, 13.8 * ui_s);
                                ui.add_space(6.0 * ui_s);
                                let (top_box, _) = ui.allocate_exact_size(Vec2::new(scroll_w, 108.0 * ui_s), egui::Sense::hover());
                                draw_chamfer_panel(ui.painter(), top_box, 9.0 * ui_s, BG_INSET, ACCENT_CYAN, false);
                                ui.allocate_ui_at_rect(top_box.shrink(11.0 * ui_s), |ui| {
                                    ui.label(RichText::new("• Созвездие (127 узлов): радиальная сеть в 6 секторах с малыми, значимыми узлами и Ключевыми камнями — мгновенные апгрейды за золото (зум колёсиком, перетаскивание мышью, поиск).").size(11.5 * ui_s).color(TEXT_PRIMARY));
                                    ui.label(RichText::new("• 10 ветвей эпохи по 3 уровня + 6 тиров: открывают башни [2]–[6], автономных дронов, авиаудары и ульты (супероружие: 150K разбл. / 100K запуск).").size(11.4 * ui_s).color(ACCENT_GREEN));
                                });
                                ui.add_space(8.0 * ui_s);
                                draw_section_title(ui, "КЛАССИЧЕСКИЕ ТИРЫ ОТКРЫТИЯ БАШЕН (1–6)", ACCENT_GOLD, 12.8 * ui_s);
                                ui.add_space(6.0 * ui_s);
                                for node in RESEARCH_TREE {
                                    let accent = if node.tier == 6 { ACCENT_GOLD } else { ACCENT_CYAN };
                                    let (nr, _) = ui.allocate_exact_size(Vec2::new(scroll_w, 54.0 * ui_s), egui::Sense::hover());
                                    draw_chamfer_panel(ui.painter(), nr, 8.0 * ui_s, BG_INSET, accent, false);
                                    ui.painter().text(Pos2::new(nr.left() + 16.0 * ui_s, nr.center().y - 9.0 * ui_s), Align2::LEFT_CENTER, format!("Тир {} — {}", node.tier, node.title), FontId::proportional(13.4 * ui_s), accent);
                                    ui.painter().text(Pos2::new(nr.left() + 16.0 * ui_s, nr.center().y + 10.0 * ui_s), Align2::LEFT_CENTER, node.subtitle, FontId::proportional(11.2 * ui_s), TEXT_SECONDARY);
                                    ui.painter().text(Pos2::new(nr.right() - 18.0 * ui_s, nr.center().y), Align2::RIGHT_CENTER, format!("{} зол.", node.cost), FontId::proportional(14.0 * ui_s), ACCENT_GOLD);
                                    ui.add_space(5.0 * ui_s);
                                }
                            }
                            4 => {
                                draw_section_title(ui, &format!("ОТРЯДЫ ПРОТИВНИКОВ («{}», [Q–R / A–F])", active_theme.display_name()), ACCENT_RED, 13.8 * ui_s);
                                ui.add_space(6.0 * ui_s);
                                let gap = 10.0 * ui_s;
                                let ucard_w = (scroll_w - 3.0 * gap) / 4.0;
                                let ucard_h = 62.0 * ui_s;
                                for row in UnitKind::ALL.chunks(4) {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = gap;
                                        for &kind in row {
                                            let (ur, _) = ui.allocate_exact_size(Vec2::new(ucard_w, ucard_h), egui::Sense::hover());
                                            draw_chamfer_panel(ui.painter(), ur, 7.0 * ui_s, BG_INSET, BORDER_STRONG, false);
                                            let u_ic = Rect::from_min_size(ur.min + Vec2::new(8.0 * ui_s, (ucard_h - 38.0 * ui_s) * 0.5), Vec2::splat(38.0 * ui_s));
                                            ui.painter().image(assets.unit_sprite(active_theme, kind).id(), u_ic, Rect::from_min_max(Pos2::ZERO, Pos2::new(0.5, 1.0)), Color32::WHITE);
                                            let utx = u_ic.right() + 8.0 * ui_s;
                                            ui.painter().text(Pos2::new(utx, ur.top() + 20.0 * ui_s), Align2::LEFT_CENTER, format!("[{}] {}", kind.hotkey(), active_theme.unit_name(kind)), FontId::proportional(12.2 * ui_s), TEXT_PRIMARY);
                                            ui.painter().text(Pos2::new(utx, ur.top() + 41.0 * ui_s), Align2::LEFT_CENTER, format!("{}з. • HP {:.0} • +{} прорыв", kind.send_cost(), kind.base_stats().max_hp, kind.breach_bounty(1)), FontId::proportional(10.4 * ui_s), ACCENT_GOLD);
                                        }
                                    });
                                    ui.add_space(gap);
                                }
                                ui.add_space(6.0 * ui_s);
                                draw_section_title(ui, "СПОСОБНОСТИ КОМАНДИРА", ACCENT_GOLD, 13.5 * ui_s);
                                ui.add_space(6.0 * ui_s);
                                let ab_w = (scroll_w - 2.0 * gap) / 3.0;
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = gap;
                                    for ab in AbilityKind::ALL {
                                        let (ar, _) = ui.allocate_exact_size(Vec2::new(ab_w, 96.0 * ui_s), egui::Sense::hover());
                                        draw_chamfer_panel(ui.painter(), ar, 8.0 * ui_s, BG_INSET, ACCENT_GOLD, false);
                                        ui.allocate_ui_at_rect(ar.shrink(10.0 * ui_s), |ui| {
                                            ui.label(RichText::new(format!("[{}] {}", ab.hotkey(), ab.display_name())).size(13.0 * ui_s).strong().color(ACCENT_GOLD));
                                            ui.add(egui::Label::new(RichText::new(ab.short_desc()).size(11.0 * ui_s).color(TEXT_SECONDARY)).wrap(true));
                                            ui.label(RichText::new(format!("Старт {} зол. • КД {:.0}с", ab.cost(1), ab.cooldown())).size(10.8 * ui_s).color(ACCENT_CYAN));
                                        });
                                    }
                                });
                            }
                            _ => {
                                draw_section_title(ui, "МНОГОПОЛЬЗОВАТЕЛЬСКИЙ РЕЖИМ ПО LAN (2–10 ИГРОКОВ)", ACCENT_CYAN, 13.8 * ui_s);
                                ui.add_space(8.0 * ui_s);
                                for (t, desc, col) in [
                                    ("1. Создание комнаты (Хост)", format!("Нажмите «Создать комнату» в главном меню или в окне сети. Хост выбирает эпоху (1500 / 2026 / 2077), режим, карту и может добавить ИИ-ботов. Сервер слушает TCP-порт {DEFAULT_TCP_PORT}."), ACCENT_GREEN),
                                    ("2. Поиск игры (LAN-радар)", format!("Войдите в «Найти игру»: клиент сканирует локальную сеть по UDP ({DISCOVERY_PORT_START}–{DISCOVERY_PORT_END}) и отображает найденные комнаты с пингом и эпохой. Также поддерживается прямой вход по IP:порту."), ACCENT_CYAN),
                                    ("3. Синхронизация и команды", "Гости подтверждают готовность и распределяются по командам. Выбранная хостом эпоха автоматически синхронизируется со всеми участниками перед началом боя.".to_string(), ACCENT_GOLD),
                                ] {
                                    let (lr, _) = ui.allocate_exact_size(Vec2::new(scroll_w, 82.0 * ui_s), egui::Sense::hover());
                                    draw_chamfer_panel(ui.painter(), lr, 9.0 * ui_s, BG_INSET, col, false);
                                    ui.allocate_ui_at_rect(lr.shrink(12.0 * ui_s), |ui| {
                                        ui.label(RichText::new(t).size(13.8 * ui_s).strong().color(col));
                                        ui.add(egui::Label::new(RichText::new(desc).size(11.6 * ui_s).color(TEXT_SECONDARY)).wrap(true));
                                    });
                                    ui.add_space(8.0 * ui_s);
                                }
                            }
                        }
                    });
                });

                let foot_r = Rect::from_min_size(
                    Pos2::new(inner.left(), inner.bottom() - foot_h),
                    Vec2::new(inner.width(), foot_h),
                );
                ui.painter().text(
                    Pos2::new(foot_r.left() + 4.0, foot_r.center().y),
                    Align2::LEFT_CENTER,
                    "Подробные характеристики также видны в инспекторах башен и на древе исследований.",
                    FontId::proportional(11.5 * ui_s),
                    TEXT_MUTED,
                );
                ui.allocate_ui_at_rect(
                    Rect::from_min_size(
                        Pos2::new(foot_r.right() - 180.0 * ui_s, foot_r.top() + 2.0 * ui_s),
                        Vec2::new(180.0 * ui_s, 42.0 * ui_s),
                    ),
                    |ui| {
                        if tactical_button(
                            ui,
                            "← Закрыть",
                            ACCENT_CYAN,
                            Vec2::new(180.0 * ui_s, 42.0 * ui_s),
                            true,
                            None,
                            Some("Esc"),
                        )
                        .clicked()
                        {
                            *close_flag = true;
                        }
                    },
                );
            },
        );

        self.help_tab = tab;
        if closed {
            self.show_help = false;
        }
    }
}

pub(crate) fn show_scifi_modal(
    ctx: &egui::Context,
    id: &str,
    title: &str,
    icon: UiIcon,
    accent: Color32,
    base_w: f32,
    base_h: f32,
    badge: Option<(&str, Color32)>,
    body: impl FnOnce(&mut egui::Ui, Rect, f32, &mut bool),
) -> bool {
    let screen = ctx.screen_rect();
    let ui_s = (screen.width() / 1600.0).clamp(0.84, 1.24);
    egui::Area::new(egui::Id::new((id, "dim_blocker")))
        .fixed_pos(screen.min)
        .order(egui::Order::Middle)
        .show(ctx, |ui| {
            ui.painter().rect_filled(screen, 0.0_f32, Color32::from_rgba_unmultiplied(5, 11, 20, 214));
            ui.allocate_exact_size(screen.size(), egui::Sense::click());
        });

    let modal_w = (base_w * ui_s).min(screen.width() - 40.0);
    let modal_h = (base_h * ui_s).min(screen.height() - 40.0);
    let modal_rect = Rect::from_center_size(screen.center(), Vec2::new(modal_w, modal_h));
    let mut close_clicked = ctx.input(|i| i.key_pressed(Key::Escape));

    egui::Area::new(egui::Id::new(id))
        .fixed_pos(modal_rect.min)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            draw_chamfer_panel(
                ui.painter(),
                modal_rect,
                18.0 * ui_s,
                Color32::from_rgba_unmultiplied(8, 18, 32, 248),
                accent,
                true,
            );

            let inner = modal_rect.shrink(20.0 * ui_s);
            let header_h = 46.0 * ui_s;
            let header_r = Rect::from_min_size(inner.min, Vec2::new(inner.width(), header_h));

            draw_icon(
                ui.painter(),
                Pos2::new(header_r.left() + 18.0 * ui_s, header_r.center().y),
                22.0 * ui_s,
                icon,
                accent,
            );
            ui.painter().text(
                Pos2::new(header_r.left() + 42.0 * ui_s, header_r.center().y),
                Align2::LEFT_CENTER,
                title,
                font_bold(19.0 * ui_s),
                TEXT_PRIMARY,
            );

            if let Some((badge_txt, badge_col)) = badge {
                let badge_w = ((badge_txt.chars().count() as f32 * 7.8) + 34.0).clamp(130.0, 260.0) * ui_s;
                let badge_r = Rect::from_min_size(
                    Pos2::new(header_r.right() - badge_w - 52.0 * ui_s, header_r.top() + 5.0 * ui_s),
                    Vec2::new(badge_w, 36.0 * ui_s),
                );
                draw_chamfer_panel(
                    ui.painter(),
                    badge_r,
                    7.0 * ui_s,
                    BG_INSET,
                    Color32::from_rgba_unmultiplied(badge_col.r(), badge_col.g(), badge_col.b(), 140),
                    false,
                );
                ui.painter().text(
                    badge_r.center(),
                    Align2::CENTER_CENTER,
                    badge_txt,
                    FontId::proportional(12.2 * ui_s),
                    badge_col,
                );
            }

            let close_r = Rect::from_min_size(
                Pos2::new(header_r.right() - 40.0 * ui_s, header_r.top() + 3.0 * ui_s),
                Vec2::splat(40.0 * ui_s),
            );
            let ctr = ui.interact(close_r, egui::Id::new((id, "close_top")), egui::Sense::click());
            draw_scifi_button_visual(
                ui.painter(),
                close_r,
                ACCENT_RED,
                true,
                ctr.hovered(),
                ctr.is_pointer_button_down_on(),
                false,
            );
            ui.painter().text(
                close_r.center(),
                Align2::CENTER_CENTER,
                "✕",
                FontId::proportional(15.5 * ui_s),
                Color32::WHITE,
            );
            if ctr.clicked() {
                close_clicked = true;
            }

            let div_y = header_r.bottom() + 8.0 * ui_s;
            ui.painter().line_segment(
                [Pos2::new(inner.left(), div_y), Pos2::new(inner.right(), div_y)],
                Stroke::new(1.0 * ui_s, Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 80)),
            );

            let content_inner = Rect::from_min_max(
                Pos2::new(inner.left(), div_y + 12.0 * ui_s),
                inner.max,
            );
            body(ui, content_inner, ui_s, &mut close_clicked);
        });

    close_clicked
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

fn effective_starting_hp(mode: GameMode, player_count: usize, hp: i32) -> i32 {
    match mode {
        GameMode::TugOfWar => hp * 50,
        GameMode::CoopVsAi => hp * 2 + (player_count.clamp(2, 5) as i32) * 8,
        _ => hp,
    }
}

fn base_hp(layout: &crate::menu_layout::MenuLayout, ui: &mut egui::Ui, bounds: [f32; 4], mode: GameMode, player_count: usize, hp: &mut i32) -> bool {
    let effective_hp = effective_starting_hp(mode, player_count, *hp);
    let step = layout.step(ui, bounds, &effective_hp.to_string(), *hp > 10, *hp < 100);
    *hp = (*hp + 5 * step as i32).clamp(10, 100);
    step != 0
}

fn time_limit_step(
    layout: &crate::menu_layout::MenuLayout,
    ui: &mut egui::Ui,
    bounds: [f32; 4],
    limit: &mut crate::model::MatchTimeLimit,
) -> bool {
    let step = layout.step(ui, bounds, limit.short_label(), true, true);
    if step > 0 {
        *limit = limit.next();
    } else if step < 0 {
        *limit = limit.prev();
    }
    let r = layout.rect(bounds);
    if ui.rect_contains_pointer(r) {
        egui::show_tooltip_text(
            ui.ctx(),
            ui.make_persistent_id(("time_limit_tip", bounds[0] as i32, bounds[1] as i32)),
            format!(
                "Ограничение времени матча: {}\n• Без лимита: бой идёт до падения цитадели (встречный штурм всё равно ускоряется и режет лечение на 8–16 мин).\n• 10 / 15 / 20 мин: по таймеру побеждает сторона с большим % HP цитадели.",
                limit.label()
            ),
        );
    }
    step != 0
}

fn mode_name(mode: GameMode) -> &'static str {
    match mode {
        GameMode::PvpSend => "Отправка волн",
        GameMode::RaceSurvival => "Выживание",
        GameMode::TugOfWar => "Встречный штурм",
        GameMode::ChaosRandom => "Хаос-рулетка",
        GameMode::Triumvirate => "Триумвират",
        GameMode::CoopVsAi => "Кооперация ИИ",
        GameMode::Sandbox => "Песочница",
    }
}

fn theme_name(theme: VisualTheme) -> &'static str {
    theme.epoch_label()
}

fn map_name(mode: GameMode, map: MapLayout, player_count: usize) -> String {
    if mode == GameMode::TugOfWar {
        return "Две линии".to_string();
    }
    if mode == GameMode::Triumvirate {
        return "Три фронта 26×26".to_string();
    }
    if mode == GameMode::CoopVsAi {
        let (cw, ch) = crate::map::coop_dimensions(player_count);
        let lanes = crate::map::coop_lane_count(player_count);
        return format!("{cw}×{ch} ({lanes} л.)");
    }
    match map {
        MapLayout::Snake => "S-Змейка",
        MapLayout::Spiral => "Спираль",
        MapLayout::Zigzag => "Острый зигзаг",
    }
    .to_string()
}

fn draw_route_preview(
    layout: &crate::menu_layout::MenuLayout,
    ui: &egui::Ui,
    bounds: [f32; 4],
    assets: &GameAssets,
    ui_time: f32,
    mode: GameMode,
    theme: VisualTheme,
    route: MapLayout,
    biome: BiomeKind,
    player_count: usize,
) {
    let rect = layout.rect(bounds);
    crate::render::draw_map_preview(
        ui.painter(),
        rect,
        mode,
        theme,
        route,
        biome,
        player_count,
        assets,
        ui_time,
    );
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

fn format_gold(v: i64) -> String {
    format_gold_i64(v)
}

fn configure_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    // Оригинальное игровое семейство Bastion Sans (Regular / Medium / Bold)
    fonts.font_data.insert(
        "bastion_regular".to_owned(),
        FontData::from_static(include_bytes!("../assets/fonts/BastionSans-Regular.ttf")),
    );
    fonts.font_data.insert(
        "bastion_medium".to_owned(),
        FontData::from_static(include_bytes!("../assets/fonts/BastionSans-Medium.ttf")),
    );
    fonts.font_data.insert(
        "bastion_bold".to_owned(),
        FontData::from_static(include_bytes!("../assets/fonts/BastionSans-Bold.ttf")),
    );

    let mut fallback_chain = Vec::new();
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
            fallback_chain.push("win_cyrillic".to_owned());
            break;
        }
    }
    if let Ok(emoji_bytes) = std::fs::read("C:\\Windows\\Fonts\\seguiemj.ttf") {
        fonts
            .font_data
            .insert("win_emoji".to_owned(), FontData::from_owned(emoji_bytes));
        fallback_chain.push("win_emoji".to_owned());
    }

    if let Some(fam) = fonts.families.get_mut(&FontFamily::Proportional) {
        fam.insert(0, "bastion_regular".to_owned());
        for fb in &fallback_chain {
            fam.push(fb.clone());
        }
    }
    if let Some(fam) = fonts.families.get_mut(&FontFamily::Monospace) {
        fam.insert(0, "bastion_regular".to_owned());
        for fb in &fallback_chain {
            fam.push(fb.clone());
        }
    }

    let mut med_chain = vec!["bastion_medium".to_owned(), "bastion_regular".to_owned()];
    med_chain.extend(fallback_chain.clone());
    fonts
        .families
        .insert(FontFamily::Name("medium".into()), med_chain);

    let mut bold_chain = vec![
        "bastion_bold".to_owned(),
        "bastion_medium".to_owned(),
        "bastion_regular".to_owned(),
    ];
    bold_chain.extend(fallback_chain);
    fonts
        .families
        .insert(FontFamily::Name("bold".into()), bold_chain);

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

fn draw_menu_frame_panel(
    painter: &egui::Painter,
    rect: Rect,
    cut: f32,
    fill: Color32,
    border: Color32,
    glow: bool,
) {
    let pts = crate::ui_kit::chamfer_points(rect, cut);
    if glow {
        painter.add(egui::Shape::convex_polygon(
            crate::ui_kit::chamfer_points(rect.expand(3.0), cut + 2.0),
            Color32::from_rgba_unmultiplied(border.r(), border.g(), border.b(), 26),
            Stroke::NONE,
        ));
    }
    painter.add(egui::Shape::convex_polygon(pts, fill, Stroke::new(1.5_f32, border)));
    let in_c = (cut - 3.0).max(2.0);
    if rect.width() > 32.0 && rect.height() > 24.0 {
        painter.add(egui::Shape::closed_line(
            crate::ui_kit::chamfer_points(rect.shrink(3.0), in_c),
            Stroke::new(0.8_f32, Color32::from_rgba_unmultiplied(border.r(), border.g(), border.b(), 58)),
        ));
    }
}

fn hex_plate_points(rect: Rect, tip_w: f32) -> Vec<Pos2> {
    let tw = tip_w.min(rect.width() * 0.22);
    let cy = rect.center().y;
    vec![
        Pos2::new(rect.left() + tw, rect.top()),
        Pos2::new(rect.right() - tw, rect.top()),
        Pos2::new(rect.right(), cy),
        Pos2::new(rect.right() - tw, rect.bottom()),
        Pos2::new(rect.left() + tw, rect.bottom()),
        Pos2::new(rect.left(), cy),
    ]
}

fn draw_epoch_hex_plate(
    painter: &egui::Painter,
    rect: Rect,
    focus: f32,
    hovered: bool,
    s: f32,
) {
    let f = focus.clamp(0.0, 1.0);
    let highlighted = f > 0.45;
    let tw = (24.0 + 6.0 * f) * s;
    let pts = hex_plate_points(rect, tw);

    if f > 0.04 {
        draw_radial_glow(
            painter,
            rect.center(),
            rect.width() * (0.50 + 0.08 * f),
            Color32::from_rgb(54, 198, 255),
            (66.0 * f).round() as u8,
        );
        for (spread, alpha) in [(6.0 * s, (30.0 * f).round() as u8), (2.5 * s, (76.0 * f).round() as u8)] {
            painter.add(egui::Shape::closed_line(
                hex_plate_points(rect.expand(spread), tw + spread * 0.35),
                Stroke::new((3.0 + 1.0 * f) * s, Color32::from_rgba_unmultiplied(72, 218, 255, alpha)),
            ));
        }
    } else if hovered {
        painter.add(egui::Shape::closed_line(
            hex_plate_points(rect.expand(2.5 * s), tw),
            Stroke::new(3.0 * s, Color32::from_rgba_unmultiplied(76, 196, 255, 48)),
        ));
    }

    let lerp_u8 = |a: u8, b: u8| -> u8 { (a as f32 + (b as f32 - a as f32) * f).round() as u8 };
    let top_c = Color32::from_rgba_unmultiplied(lerp_u8(10, 15), lerp_u8(27, 58), lerp_u8(48, 102), lerp_u8(224, 238));
    let bot_c = Color32::from_rgba_unmultiplied(lerp_u8(6, 7), lerp_u8(16, 29), lerp_u8(30, 58), lerp_u8(228, 242));
    let mid_c = Color32::from_rgba_unmultiplied(lerp_u8(8, 11), lerp_u8(21, 44), lerp_u8(38, 80), lerp_u8(226, 240));

    let mut mesh = egui::epaint::Mesh::default();
    mesh.colored_vertex(rect.center(), mid_c);
    for (idx, &p) in pts.iter().enumerate() {
        let vc = if idx <= 1 { top_c } else if matches!(idx, 3 | 4) { bot_c } else { mid_c };
        mesh.colored_vertex(p, vc);
        mesh.add_triangle(0, idx as u32 + 1, ((idx + 1) % pts.len()) as u32 + 1);
    }
    painter.add(egui::Shape::mesh(mesh));

    let border_col = if hovered && f < 0.35 {
        Color32::from_rgb(76, 184, 245)
    } else {
        Color32::from_rgba_unmultiplied(
            lerp_u8(54, 102),
            lerp_u8(134, 232),
            lerp_u8(198, 255),
            lerp_u8(175, 255),
        )
    };
    painter.add(egui::Shape::closed_line(pts, Stroke::new((1.4 + 1.0 * f) * s, border_col)));

    let inset_x = tw + 14.0 * s;
    let bar_col = Color32::from_rgba_unmultiplied(
        lerp_u8(72, 184),
        lerp_u8(162, 246),
        lerp_u8(228, 255),
        lerp_u8(120, 255),
    );
    painter.line_segment(
        [Pos2::new(rect.left() + inset_x, rect.top() + 1.5 * s), Pos2::new(rect.right() - inset_x, rect.top() + 1.5 * s)],
        Stroke::new((1.4 + 1.8 * f) * s, bar_col),
    );
    if highlighted {
        painter.line_segment(
            [Pos2::new(rect.left() + inset_x + 28.0 * s, rect.bottom() - 2.0 * s), Pos2::new(rect.right() - inset_x - 28.0 * s, rect.bottom() - 2.0 * s)],
            Stroke::new(2.2 * s, Color32::from_rgba_unmultiplied(138, 234, 255, (255.0 * f).round() as u8)),
        );
    }
}

fn draw_orbital_ring_arc(
    painter: &egui::Painter,
    center: Pos2,
    rx: f32,
    ry: f32,
    tilt_rad: f32,
    back_half: bool,
    bright: bool,
    phase: f32,
    s: f32,
) {
    let steps = 42_usize;
    let cos_t = tilt_rad.cos();
    let sin_t = tilt_rad.sin();
    let a_start = if back_half { std::f32::consts::PI } else { 0.0 };
    let a_end = if back_half { std::f32::consts::TAU } else { std::f32::consts::PI };
    let ring_pt = |a: f32| -> Pos2 {
        let lx = a.cos() * rx;
        let ly = a.sin() * ry;
        Pos2::new(
            center.x + lx * cos_t - ly * sin_t,
            center.y + lx * sin_t + ly * cos_t,
        )
    };
    let mut pts = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let a = a_start + (a_end - a_start) * (i as f32 / steps as f32);
        pts.push(ring_pt(a));
    }
    let glow_a = if back_half { if bright { 26 } else { 12 } } else if bright { 52 } else { 28 };
    let line_a = if back_half { if bright { 90 } else { 42 } } else if bright { 215 } else { 135 };
    painter.add(egui::Shape::line(
        pts,
        Stroke::new(4.8 * s, Color32::from_rgba_unmultiplied(64, 206, 255, glow_a)),
    ));
    let mut core_pts = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let a = a_start + (a_end - a_start) * (i as f32 / steps as f32);
        core_pts.push(ring_pt(a));
    }
    painter.add(egui::Shape::line(
        core_pts,
        Stroke::new(1.5 * s, Color32::from_rgba_unmultiplied(158, 240, 255, line_a)),
    ));
    for base_ang in [0.78_f32, 2.38_f32] {
        let a = (base_ang + phase).rem_euclid(std::f32::consts::TAU);
        let in_half = if back_half { a >= std::f32::consts::PI } else { a < std::f32::consts::PI };
        if in_half {
            let dot = ring_pt(a);
            let alpha = if back_half {
                if bright { 96 } else { 48 }
            } else if bright {
                235
            } else {
                155
            };
            painter.circle_filled(
                dot,
                if bright { 5.2 * s } else { 3.6 * s },
                Color32::from_rgba_unmultiplied(72, 214, 255, alpha / 3),
            );
            painter.circle_filled(
                dot,
                if bright { 2.6 * s } else { 2.0 * s },
                Color32::from_rgba_unmultiplied(196, 250, 255, alpha),
            );
        }
    }
}

fn draw_menu_action_btn(
    ui: &mut egui::Ui,
    rect: Rect,
    label: &str,
    icon: UiIcon,
    use_open_book: bool,
    s: f32,
) -> egui::Response {
    let resp = ui.interact(rect, ui.make_persistent_id(("menu_btn", label)), egui::Sense::click());
    let hovered = resp.hovered() || resp.has_focus();
    let down = resp.is_pointer_button_down_on();
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    let pts = crate::ui_kit::chamfer_points(rect, 17.0 * s);
    let painter = ui.painter();
    if hovered {
        painter.add(egui::Shape::closed_line(
            crate::ui_kit::chamfer_points(rect.expand(3.0 * s), 19.0 * s),
            Stroke::new(3.5 * s, Color32::from_rgba_unmultiplied(72, 198, 255, 42)),
        ));
    }

    let (top, mid, edge) = if down {
        (Color32::from_rgb(16, 46, 78), Color32::from_rgb(8, 22, 40), Color32::from_rgb(112, 228, 255))
    } else if hovered {
        (Color32::from_rgb(20, 56, 94), Color32::from_rgb(10, 28, 50), Color32::from_rgb(98, 218, 255))
    } else {
        (Color32::from_rgb(14, 38, 66), Color32::from_rgb(7, 19, 36), Color32::from_rgb(56, 156, 228))
    };

    let mut mesh = egui::epaint::Mesh::default();
    mesh.colored_vertex(rect.center(), mid);
    for (idx, &p) in pts.iter().enumerate() {
        let vc = if matches!(idx, 0 | 1 | 2 | 7) { top } else { mid };
        mesh.colored_vertex(p, vc);
        mesh.add_triangle(0, idx as u32 + 1, ((idx + 1) % pts.len()) as u32 + 1);
    }
    painter.add(egui::Shape::mesh(mesh));
    painter.add(egui::Shape::closed_line(pts, Stroke::new(1.8 * s, edge)));
    painter.line_segment(
        [Pos2::new(rect.left() + 26.0 * s, rect.top() + 2.0 * s), Pos2::new(rect.right() - 26.0 * s, rect.top() + 2.0 * s)],
        Stroke::new(1.5 * s, Color32::from_rgba_unmultiplied(128, 224, 255, if hovered { 150 } else { 80 })),
    );

    let ic_col = Color32::from_rgb(92, 196, 255);
    let ic_pos = Pos2::new(rect.left() + 48.0 * s, rect.center().y);
    if use_open_book {
        draw_open_book_icon(painter, ic_pos, 32.0 * s, ic_col);
    } else {
        draw_icon(painter, ic_pos, 30.0 * s, icon, ic_col);
    }
    painter.text(
        Pos2::new(rect.center().x + 18.0 * s, rect.center().y),
        Align2::CENTER_CENTER,
        label,
        font_medium(21.0 * s),
        Color32::from_rgb(226, 240, 255),
    );
    resp
}

fn draw_hero_play_btn(ui: &mut egui::Ui, rect: Rect, s: f32) -> egui::Response {
    let resp = ui.interact(rect, egui::Id::new("menu_hero_play_btn"), egui::Sense::click());
    let hovered = resp.hovered() || resp.has_focus();
    let down = resp.is_pointer_button_down_on();
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    let painter = ui.painter();
    draw_radial_glow(
        painter,
        rect.center(),
        rect.width() * 0.56,
        Color32::from_rgb(48, 245, 118),
        if hovered { 92 } else { 64 },
    );

    // Outer metallic dark cradle + glowing green chamfered octagon body
    let outer_pts = crate::ui_kit::chamfer_points(rect, 34.0 * s);
    painter.add(egui::Shape::convex_polygon(
        outer_pts,
        Color32::from_rgba_unmultiplied(6, 24, 28, 236),
        Stroke::new(1.7 * s, Color32::from_rgb(66, 212, 146)),
    ));

    let inner_r = rect.shrink2(Vec2::new(14.0 * s, 9.0 * s));
    let inner_pts = crate::ui_kit::chamfer_points(inner_r, 28.0 * s);
    let (top_g, mid_g, rim_g) = if down {
        (Color32::from_rgb(24, 142, 62), Color32::from_rgb(10, 72, 32), Color32::from_rgb(120, 255, 156))
    } else if hovered {
        (Color32::from_rgb(58, 224, 96), Color32::from_rgb(18, 128, 52), Color32::from_rgb(154, 255, 180))
    } else {
        (Color32::from_rgb(38, 194, 78), Color32::from_rgb(12, 98, 42), Color32::from_rgb(98, 248, 134))
    };

    let mut mesh = egui::epaint::Mesh::default();
    mesh.colored_vertex(inner_r.center(), mid_g);
    for (idx, &p) in inner_pts.iter().enumerate() {
        let c = if matches!(idx, 0 | 1 | 2 | 7) { top_g } else { mid_g };
        mesh.colored_vertex(p, c);
        mesh.add_triangle(0, idx as u32 + 1, ((idx + 1) % inner_pts.len()) as u32 + 1);
    }
    painter.add(egui::Shape::mesh(mesh));
    painter.add(egui::Shape::closed_line(inner_pts, Stroke::new(2.2 * s, rim_g)));

    let hbar = inner_r.width() * 0.24;
    painter.line_segment(
        [Pos2::new(inner_r.center().x - hbar, inner_r.top() + 1.5 * s), Pos2::new(inner_r.center().x + hbar, inner_r.top() + 1.5 * s)],
        Stroke::new(3.0 * s, Color32::from_rgb(174, 255, 198)),
    );
    painter.line_segment(
        [Pos2::new(inner_r.center().x - hbar, inner_r.bottom() - 1.5 * s), Pos2::new(inner_r.center().x + hbar, inner_r.bottom() - 1.5 * s)],
        Stroke::new(3.0 * s, Color32::from_rgb(142, 255, 174)),
    );

    for side_x in [rect.left() + 8.0 * s, rect.right() - 8.0 * s] {
        painter.circle_filled(Pos2::new(side_x, rect.center().y), 3.0 * s, Color32::from_rgb(104, 232, 168));
    }

    let play_c = Pos2::new(inner_r.center().x - 76.0 * s, inner_r.center().y);
    draw_icon(painter, play_c, 48.0 * s, UiIcon::Play, Color32::from_rgb(206, 255, 220));
    painter.text(
        Pos2::new(inner_r.center().x + 28.0 * s, inner_r.center().y - 1.0 * s),
        Align2::CENTER_CENTER,
        "Играть",
        font_bold(38.0 * s),
        Color32::from_rgb(242, 255, 246),
    );
    resp
}

pub(crate) fn draw_gold_hex_coin_icon(painter: &egui::Painter, center: Pos2, r: f32) {
    let mut outer = Vec::with_capacity(6);
    let mut inner = Vec::with_capacity(6);
    for i in 0..6 {
        let a = std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::TAU / 6.0;
        outer.push(center + Vec2::new(a.cos(), a.sin()) * r);
        inner.push(center + Vec2::new(a.cos(), a.sin()) * (r * 0.72));
    }
    painter.add(egui::Shape::convex_polygon(
        outer,
        Color32::from_rgb(224, 146, 22),
        Stroke::new(1.5_f32, Color32::from_rgb(254, 224, 96)),
    ));
    painter.add(egui::Shape::convex_polygon(
        inner,
        Color32::from_rgb(252, 202, 46),
        Stroke::new(1.2_f32, Color32::from_rgb(255, 240, 148)),
    ));
    painter.circle_filled(center, r * 0.28, Color32::from_rgb(255, 236, 132));
}

pub(crate) fn draw_crystal_gem_icon(painter: &egui::Painter, center: Pos2, r: f32) {
    let top = center + Vec2::new(0.0, -r * 0.96);
    let ur = center + Vec2::new(r * 0.80, -r * 0.34);
    let lr = center + Vec2::new(r * 0.80, r * 0.34);
    let bot = center + Vec2::new(0.0, r * 0.96);
    let ll = center + Vec2::new(-r * 0.80, r * 0.34);
    let ul = center + Vec2::new(-r * 0.80, -r * 0.34);
    let pts = vec![top, ur, lr, bot, ll, ul];
    painter.add(egui::Shape::convex_polygon(
        pts,
        Color32::from_rgb(36, 166, 248),
        Stroke::new(1.4_f32, Color32::from_rgb(138, 236, 255)),
    ));
    painter.add(egui::Shape::convex_polygon(
        vec![top, ur, center, ul],
        Color32::from_rgb(104, 222, 255),
        Stroke::NONE,
    ));
    painter.add(egui::Shape::convex_polygon(
        vec![center, lr, bot, ll],
        Color32::from_rgb(18, 108, 208),
        Stroke::NONE,
    ));
    painter.add(egui::Shape::convex_polygon(
        vec![center, ur, lr],
        Color32::from_rgb(54, 186, 255),
        Stroke::NONE,
    ));
}

fn draw_envelope_icon(painter: &egui::Painter, center: Pos2, size: f32, color: Color32, unread: bool) {
    let w = size * 1.12;
    let h = size * 0.78;
    let r = Rect::from_center_size(center, Vec2::new(w, h));
    painter.rect_filled(r, size * 0.10, Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 36));
    painter.rect_stroke(r, size * 0.10, Stroke::new((size * 0.08).max(1.8), color));
    let mid = Pos2::new(center.x, center.y + h * 0.08);
    painter.line_segment([r.left_top() + Vec2::new(2.0, 2.0), mid], Stroke::new((size * 0.075).max(1.6), color));
    painter.line_segment([r.right_top() + Vec2::new(-2.0, 2.0), mid], Stroke::new((size * 0.075).max(1.6), color));
    if unread {
        let dot_c = Pos2::new(r.right() - 1.0, r.top() + 1.0);
        painter.circle_filled(dot_c, (size * 0.18).max(4.0), Color32::from_rgb(239, 68, 68));
        painter.circle_stroke(dot_c, (size * 0.18).max(4.0), Stroke::new(1.2_f32, Color32::from_rgb(254, 202, 202)));
    }
}

fn draw_wifi_signal_icon(painter: &egui::Painter, center: Pos2, size: f32, color: Color32) {
    let base = Pos2::new(center.x, center.y + size * 0.34);
    draw_radial_glow(painter, center, size * 0.85, color, 44);
    painter.circle_filled(base, (size * 0.11).max(2.6), color);
    for (ring_idx, rad) in [(1, size * 0.30), (2, size * 0.50), (3, size * 0.70)] {
        let segs = 16_usize;
        let a0 = -std::f32::consts::FRAC_PI_2 - 0.62;
        let a1 = -std::f32::consts::FRAC_PI_2 + 0.62;
        let mut pts = Vec::with_capacity(segs + 1);
        for i in 0..=segs {
            let a = a0 + (a1 - a0) * (i as f32 / segs as f32);
            pts.push(base + Vec2::new(a.cos(), a.sin()) * rad);
        }
        let w = (size * 0.095).max(2.2) * (1.0 - ring_idx as f32 * 0.05);
        painter.add(egui::Shape::line(pts, Stroke::new(w, color)));
    }
}

fn draw_winged_crest_icon(painter: &egui::Painter, center: Pos2, size: f32, color: Color32) {
    let r = size * 0.50;
    let hi = Color32::from_rgb(194, 248, 255);
    let left_wing = vec![
        Pos2::new(center.x - r, center.y - r * 0.44),
        Pos2::new(center.x - r * 0.24, center.y - r * 0.14),
        Pos2::new(center.x - r * 0.24, center.y + r * 0.22),
        Pos2::new(center.x - r * 0.68, center.y + r * 0.04),
    ];
    let right_wing = vec![
        Pos2::new(center.x + r, center.y - r * 0.44),
        Pos2::new(center.x + r * 0.68, center.y + r * 0.04),
        Pos2::new(center.x + r * 0.24, center.y + r * 0.22),
        Pos2::new(center.x + r * 0.24, center.y - r * 0.14),
    ];
    let core = vec![
        Pos2::new(center.x, center.y - r * 0.52),
        Pos2::new(center.x + r * 0.24, center.y - r * 0.08),
        Pos2::new(center.x, center.y + r * 0.58),
        Pos2::new(center.x - r * 0.24, center.y - r * 0.08),
    ];
    let edge = Stroke::new((size * 0.045).max(1.0), hi);
    painter.add(egui::Shape::convex_polygon(left_wing, color.gamma_multiply(0.85), edge));
    painter.add(egui::Shape::convex_polygon(right_wing, color.gamma_multiply(0.85), edge));
    painter.add(egui::Shape::convex_polygon(core, hi, edge));
}

fn draw_open_book_icon(painter: &egui::Painter, center: Pos2, size: f32, color: Color32) {
    let w = size * 0.46;
    let h = size * 0.34;
    let left_page = vec![
        Pos2::new(center.x - w, center.y - h),
        Pos2::new(center.x - 1.5, center.y - h * 0.72),
        Pos2::new(center.x - 1.5, center.y + h),
        Pos2::new(center.x - w, center.y + h * 0.72),
    ];
    let right_page = vec![
        Pos2::new(center.x + 1.5, center.y - h * 0.72),
        Pos2::new(center.x + w, center.y - h),
        Pos2::new(center.x + w, center.y + h * 0.72),
        Pos2::new(center.x + 1.5, center.y + h),
    ];
    let fill = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 195);
    painter.add(egui::Shape::convex_polygon(left_page, fill, Stroke::new(1.3_f32, color)));
    painter.add(egui::Shape::convex_polygon(right_page, fill, Stroke::new(1.3_f32, color)));
}
