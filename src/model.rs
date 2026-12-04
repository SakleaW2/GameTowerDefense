use eframe::egui::Color32;
use serde::{Deserialize, Serialize};

use crate::theme::VisualTheme;

pub const MAX_PLAYERS: usize = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PlayerId(pub u8);

impl PlayerId {
    pub const P1: PlayerId = PlayerId(0);
    pub const P2: PlayerId = PlayerId(1);

    pub fn index(self) -> usize {
        self.0 as usize
    }

    pub fn tug_side(self) -> usize {
        (self.0 as usize) % 2
    }

    pub fn color(self) -> Color32 {
        const COLORS: [Color32; MAX_PLAYERS] = [
            Color32::from_rgb(34, 211, 238),  // 0: Neon Cyan
            Color32::from_rgb(244, 63, 94),   // 1: Neon Rose
            Color32::from_rgb(74, 222, 128),  // 2: Neon Green
            Color32::from_rgb(250, 204, 21),  // 3: Neon Amber
            Color32::from_rgb(168, 85, 247),  // 4: Neon Purple
            Color32::from_rgb(249, 115, 22),  // 5: Neon Orange
            Color32::from_rgb(96, 165, 250),  // 6: Neon Sky
            Color32::from_rgb(236, 72, 153),  // 7: Neon Magenta
            Color32::from_rgb(163, 230, 53),  // 8: Neon Lime
            Color32::from_rgb(45, 212, 191),  // 9: Neon Teal
        ];
        COLORS[self.index() % MAX_PLAYERS]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GameMode {
    PvpSend,
    RaceSurvival,
    TugOfWar,
}

impl GameMode {
    pub const ALL: [GameMode; 3] = [
        GameMode::PvpSend,
        GameMode::RaceSurvival,
        GameMode::TugOfWar,
    ];

    pub fn display_name(self) -> &'static str {
        match self {
            GameMode::PvpSend => "PvP: Отправка волн",
            GameMode::RaceSurvival => "Выживание наперегонки",
            GameMode::TugOfWar => "Встречный штурм (2 линии)",
        }
    }

    pub fn short_desc(self) -> &'static str {
        match self {
            GameMode::PvpSend => {
                "Два поля рядом: строй башни и отправляй врагов сопернику, повышая свой доход!"
            }
            GameMode::RaceSurvival => {
                "Одинаковые нарастающие волны для обоих игроков — победит лучшая защита!"
            }
            GameMode::TugOfWar => {
                "Общая карта с 2 линиями: башни защищают базу, а твои отряды бьются и ломают цитадель врага!"
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BotDifficulty {
    Easy,
    Medium,
    Hard,
}

impl BotDifficulty {
    pub const ALL: [BotDifficulty; 3] = [
        BotDifficulty::Easy,
        BotDifficulty::Medium,
        BotDifficulty::Hard,
    ];

    pub fn display_name(self) -> &'static str {
        match self {
            BotDifficulty::Easy => "Лёгкий",
            BotDifficulty::Medium => "Средний",
            BotDifficulty::Hard => "Сложный",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TowerKind {
    Rapid,
    Splash,
    Slow,
    Sniper,
}

impl TowerKind {
    pub const ALL: [TowerKind; 4] = [
        TowerKind::Rapid,
        TowerKind::Splash,
        TowerKind::Slow,
        TowerKind::Sniper,
    ];

    pub fn index(self) -> usize {
        match self {
            TowerKind::Rapid => 0,
            TowerKind::Splash => 1,
            TowerKind::Slow => 2,
            TowerKind::Sniper => 3,
        }
    }

    pub fn hotkey(self) -> &'static str {
        match self {
            TowerKind::Rapid => "1",
            TowerKind::Splash => "2",
            TowerKind::Slow => "3",
            TowerKind::Sniper => "4",
        }
    }

    pub fn role_tag(self) -> &'static str {
        match self {
            TowerKind::Rapid => "Быстрая",
            TowerKind::Splash => "Сплеш",
            TowerKind::Slow => "Замедление",
            TowerKind::Sniper => "Бронебой",
        }
    }

    pub fn build_cost(self) -> i32 {
        match self {
            TowerKind::Rapid => 60,
            TowerKind::Splash => 100,
            TowerKind::Slow => 85,
            TowerKind::Sniper => 135,
        }
    }

    pub fn stats(self, level: u8) -> TowerStats {
        let lvl = level.clamp(1, 3);
        match (self, lvl) {
            (TowerKind::Rapid, 1) => TowerStats {
                range: 2.55,
                fire_interval: 0.42,
                damage: 17.0,
                splash_radius: 0.0,
                slow_factor: 0.0,
                slow_duration: 0.0,
                armor_pierce: false,
            },
            (TowerKind::Rapid, 2) => TowerStats {
                range: 2.75,
                fire_interval: 0.34,
                damage: 29.0,
                splash_radius: 0.0,
                slow_factor: 0.0,
                slow_duration: 0.0,
                armor_pierce: false,
            },
            (TowerKind::Rapid, _) => TowerStats {
                range: 3.00,
                fire_interval: 0.26,
                damage: 48.0,
                splash_radius: 0.0,
                slow_factor: 0.0,
                slow_duration: 0.0,
                armor_pierce: false,
            },

            (TowerKind::Splash, 1) => TowerStats {
                range: 2.70,
                fire_interval: 1.25,
                damage: 36.0,
                splash_radius: 1.00,
                slow_factor: 0.0,
                slow_duration: 0.0,
                armor_pierce: false,
            },
            (TowerKind::Splash, 2) => TowerStats {
                range: 2.90,
                fire_interval: 1.10,
                damage: 62.0,
                splash_radius: 1.15,
                slow_factor: 0.0,
                slow_duration: 0.0,
                armor_pierce: false,
            },
            (TowerKind::Splash, _) => TowerStats {
                range: 3.15,
                fire_interval: 0.95,
                damage: 105.0,
                splash_radius: 1.35,
                slow_factor: 0.0,
                slow_duration: 0.0,
                armor_pierce: false,
            },

            (TowerKind::Slow, 1) => TowerStats {
                range: 2.45,
                fire_interval: 0.90,
                damage: 14.0,
                splash_radius: 0.90,
                slow_factor: 0.35,
                slow_duration: 2.3,
                armor_pierce: true,
            },
            (TowerKind::Slow, 2) => TowerStats {
                range: 2.70,
                fire_interval: 0.80,
                damage: 24.0,
                splash_radius: 1.05,
                slow_factor: 0.48,
                slow_duration: 2.7,
                armor_pierce: true,
            },
            (TowerKind::Slow, _) => TowerStats {
                range: 2.95,
                fire_interval: 0.72,
                damage: 40.0,
                splash_radius: 1.25,
                slow_factor: 0.60,
                slow_duration: 3.2,
                armor_pierce: true,
            },

            (TowerKind::Sniper, 1) => TowerStats {
                range: 4.35,
                fire_interval: 1.70,
                damage: 78.0,
                splash_radius: 0.0,
                slow_factor: 0.0,
                slow_duration: 0.0,
                armor_pierce: true,
            },
            (TowerKind::Sniper, 2) => TowerStats {
                range: 4.75,
                fire_interval: 1.45,
                damage: 140.0,
                splash_radius: 0.0,
                slow_factor: 0.0,
                slow_duration: 0.0,
                armor_pierce: true,
            },
            (TowerKind::Sniper, _) => TowerStats {
                range: 5.25,
                fire_interval: 1.20,
                damage: 245.0,
                splash_radius: 0.0,
                slow_factor: 0.0,
                slow_duration: 0.0,
                armor_pierce: true,
            },
        }
    }

    pub fn upgrade_cost(self, current_level: u8) -> Option<i32> {
        match (self, current_level) {
            (TowerKind::Rapid, 1) => Some(75),
            (TowerKind::Rapid, 2) => Some(130),
            (TowerKind::Splash, 1) => Some(115),
            (TowerKind::Splash, 2) => Some(195),
            (TowerKind::Slow, 1) => Some(95),
            (TowerKind::Slow, 2) => Some(160),
            (TowerKind::Sniper, 1) => Some(150),
            (TowerKind::Sniper, 2) => Some(245),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct TowerStats {
    pub range: f32,
    pub fire_interval: f32,
    pub damage: f32,
    pub splash_radius: f32,
    pub slow_factor: f32,
    pub slow_duration: f32,
    pub armor_pierce: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TargetPriority {
    First,
    Strongest,
    Closest,
}

impl TargetPriority {
    pub fn next(self) -> Self {
        match self {
            TargetPriority::First => TargetPriority::Strongest,
            TargetPriority::Strongest => TargetPriority::Closest,
            TargetPriority::Closest => TargetPriority::First,
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            TargetPriority::First => "Первый к базе",
            TargetPriority::Strongest => "Самый крепкий",
            TargetPriority::Closest => "Ближайший",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum UnitKind {
    Scout,
    Soldier,
    Tank,
    Swarm,
    Boss,
}

impl UnitKind {
    pub const ALL: [UnitKind; 5] = [
        UnitKind::Scout,
        UnitKind::Soldier,
        UnitKind::Tank,
        UnitKind::Swarm,
        UnitKind::Boss,
    ];

    pub fn index(self) -> usize {
        match self {
            UnitKind::Scout => 0,
            UnitKind::Soldier => 1,
            UnitKind::Tank => 2,
            UnitKind::Swarm => 3,
            UnitKind::Boss => 4,
        }
    }

    pub fn hotkey(self) -> &'static str {
        match self {
            UnitKind::Scout => "Q",
            UnitKind::Soldier => "W",
            UnitKind::Tank => "E",
            UnitKind::Swarm => "R",
            UnitKind::Boss => "F",
        }
    }

    pub fn send_cost(self) -> i32 {
        match self {
            UnitKind::Scout => 35,
            UnitKind::Soldier => 55,
            UnitKind::Tank => 95,
            UnitKind::Swarm => 80,
            UnitKind::Boss => 220,
        }
    }

    pub fn income_bonus(self) -> i32 {
        match self {
            UnitKind::Scout => 4,
            UnitKind::Soldier => 7,
            UnitKind::Tank => 12,
            UnitKind::Swarm => 10,
            UnitKind::Boss => 28,
        }
    }

    pub fn spawn_count(self) -> usize {
        match self {
            UnitKind::Swarm => 3,
            _ => 1,
        }
    }

    pub fn base_stats(self) -> UnitStats {
        match self {
            UnitKind::Scout => UnitStats {
                max_hp: 75.0,
                speed: 1.85,
                armor: 0.0,
                kill_reward: 9,
                base_damage: 1,
                citadel_damage: 45,
                melee_dps: 16.0,
                radius: 0.22,
            },
            UnitKind::Soldier => UnitStats {
                max_hp: 155.0,
                speed: 1.25,
                armor: 2.0,
                kill_reward: 14,
                base_damage: 1,
                citadel_damage: 75,
                melee_dps: 26.0,
                radius: 0.26,
            },
            UnitKind::Tank => UnitStats {
                max_hp: 340.0,
                speed: 0.85,
                armor: 8.0,
                kill_reward: 24,
                base_damage: 2,
                citadel_damage: 135,
                melee_dps: 38.0,
                radius: 0.33,
            },
            UnitKind::Swarm => UnitStats {
                max_hp: 62.0,
                speed: 1.65,
                armor: 0.0,
                kill_reward: 7,
                base_damage: 1,
                citadel_damage: 32,
                melee_dps: 14.0,
                radius: 0.18,
            },
            UnitKind::Boss => UnitStats {
                max_hp: 960.0,
                speed: 0.65,
                armor: 14.0,
                kill_reward: 70,
                base_damage: 4,
                citadel_damage: 290,
                melee_dps: 72.0,
                radius: 0.41,
            },
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct UnitStats {
    pub max_hp: f32,
    pub speed: f32,
    pub armor: f32,
    pub kill_reward: i32,
    pub base_damage: i32,
    pub citadel_damage: i32,
    pub melee_dps: f32,
    pub radius: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Tower {
    pub id: u32,
    pub owner: PlayerId,
    pub kind: TowerKind,
    pub level: u8,
    pub x: f32,
    pub y: f32,
    pub angle: f32,
    pub cooldown: f32,
    pub priority: TargetPriority,
    pub invested_gold: i32,
    pub kills: u32,
    pub muzzle_flash: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnemyUnit {
    pub id: u32,
    /// In PvpSend/RaceSurvival: whose arena this unit is attacking (`P1` or `P2`).
    /// In TugOfWar: `defending_arena` is `lane` target (`P2` when spawned by P1 marching right, `P1` when spawned by P2 marching left).
    pub target_player: PlayerId,
    /// Who sent this unit (None if wave/auto-battalion).
    pub sent_by: Option<PlayerId>,
    pub kind: UnitKind,
    pub lane: u8,
    pub x: f32,
    pub y: f32,
    pub path_dist: f32,
    pub hp: f32,
    pub max_hp: f32,
    pub speed: f32,
    pub armor: f32,
    pub kill_reward: i32,
    pub base_damage: i32,
    pub citadel_damage: i32,
    pub melee_dps: f32,
    pub radius: f32,
    pub slow_timer: f32,
    pub slow_factor: f32,
    pub hit_flash: f32,
    pub in_combat: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Projectile {
    pub id: u32,
    pub owner: PlayerId,
    pub kind: TowerKind,
    pub target_arena: PlayerId,
    pub target_id: u32,
    pub x: f32,
    pub y: f32,
    pub last_tx: f32,
    pub last_ty: f32,
    pub speed: f32,
    pub damage: f32,
    pub splash_radius: f32,
    pub slow_factor: f32,
    pub slow_duration: f32,
    pub armor_pierce: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum EffectKind {
    Beam {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        arena: PlayerId,
    },
    Explosion {
        x: f32,
        y: f32,
        radius: f32,
        arena: PlayerId,
    },
    FrostRing {
        x: f32,
        y: f32,
        radius: f32,
        arena: PlayerId,
    },
    ClashSpark {
        x: f32,
        y: f32,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VisualEffect {
    pub kind: EffectKind,
    pub color_idx: u8,
    pub ttl: f32,
    pub max_ttl: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FloatingText {
    pub arena: PlayerId,
    pub x: f32,
    pub y: f32,
    pub text: String,
    pub kind: FloatingKind,
    pub ttl: f32,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub enum FloatingKind {
    Gold,
    Damage,
    Info,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlayerState {
    pub id: PlayerId,
    pub name: String,
    pub gold: i32,
    pub income: i32,
    pub hp: i32,
    pub max_hp: i32,
    pub eliminated: bool,
    pub towers_built: u32,
    pub units_sent: u32,
    pub enemies_killed: u32,
    pub total_damage_dealt: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MatchConfig {
    pub mode: GameMode,
    pub theme: VisualTheme,
    pub player_names: Vec<String>,
    pub starting_gold: i32,
    pub starting_hp: i32,
}

impl Default for MatchConfig {
    fn default() -> Self {
        Self {
            mode: GameMode::PvpSend,
            theme: VisualTheme::SciFi,
            player_names: vec!["Игрок 1".to_string(), "Игрок 2".to_string()],
            starting_gold: 220,
            starting_hp: 20,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum PlayerAction {
    BuildTower {
        x: f32,
        y: f32,
        kind: TowerKind,
    },
    UpgradeTower {
        tower_id: u32,
    },
    SellTower {
        tower_id: u32,
    },
    SetTargeting {
        tower_id: u32,
        priority: TargetPriority,
    },
    SendUnit {
        kind: UnitKind,
        target: Option<PlayerId>,
        lane: u8,
    },
    CallNextWave,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SimSnapshot {
    pub mode: GameMode,
    pub theme: VisualTheme,
    pub elapsed: f32,
    pub wave: u32,
    pub wave_timer: f32,
    pub income_timer: f32,
    pub players: Vec<PlayerState>,
    pub towers: Vec<Tower>,
    pub units: Vec<EnemyUnit>,
    pub projectiles: Vec<Projectile>,
    pub effects: Vec<VisualEffect>,
    pub floating_texts: Vec<FloatingText>,
    pub winner: Option<PlayerId>,
    pub paused_by: Option<String>,
    pub tick: u64,
}
