use eframe::egui::Color32;
use serde::{Deserialize, Serialize};

use crate::theme::VisualTheme;

pub const MAX_PLAYERS: usize = 10;
pub const MAX_TOWERS_PER_PLAYER: usize = 20;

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
    ChaosRandom,
}

impl GameMode {
    pub const ALL: [GameMode; 4] = [
        GameMode::PvpSend,
        GameMode::RaceSurvival,
        GameMode::TugOfWar,
        GameMode::ChaosRandom,
    ];

    #[allow(dead_code)]
    pub fn display_name(self) -> &'static str {
        match self {
            GameMode::PvpSend => "PvP: Отправка волн",
            GameMode::RaceSurvival => "Выживание наперегонки",
            GameMode::TugOfWar => "Встречный штурм (2 линии)",
            GameMode::ChaosRandom => "Хаос-Рулетка",
        }
    }

    pub fn short_desc(self) -> &'static str {
        match self {
            GameMode::PvpSend => {
                "Два поля рядом: строй башни и отправляй врагов сопернику, повышая свой доход!"
            }
            GameMode::RaceSurvival => {
                "Одинаковые нарастающие волны для всех игроков — победит лучшая защита!"
            }
            GameMode::TugOfWar => {
                "Общая карта с 2 линиями: башни защищают базу, а отряды бьются в центре и атакуют цитадель!"
            }
            GameMode::ChaosRandom => {
                "Случайные башни со скидкой (шанс сразу Ур.2–3!), безумные мутации волн и PvP-атаки до 10 игроков!"
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum MapLayout {
    #[default]
    Snake,
    Spiral,
    Zigzag,
}

impl MapLayout {
    pub const ALL: [MapLayout; 3] = [MapLayout::Snake, MapLayout::Spiral, MapLayout::Zigzag];

    #[allow(dead_code)]
    pub fn display_name(self) -> &'static str {
        match self {
            MapLayout::Snake => "S-Змейка (Классика)",
            MapLayout::Spiral => "Спираль (Обход)",
            MapLayout::Zigzag => "Острый Зигзаг",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DropKind {
    GoldChest,
    IncomeBoost,
    BattleFrenzy,
    CitadelShield,
}

impl DropKind {
    pub const ALL: [DropKind; 4] = [
        DropKind::GoldChest,
        DropKind::IncomeBoost,
        DropKind::BattleFrenzy,
        DropKind::CitadelShield,
    ];

    pub fn label(self) -> &'static str {
        match self {
            DropKind::GoldChest => "Клад золота",
            DropKind::IncomeBoost => "+4 доход",
            DropKind::BattleFrenzy => "Импульс башен",
            DropKind::CitadelShield => "Щит базы",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SupplyDrop {
    pub id: u32,
    pub arena: PlayerId,
    pub kind: DropKind,
    pub x: f32,
    pub y: f32,
    pub ttl: f32,
    pub max_ttl: f32,
}

pub fn econ_upgrade_cost(econ_level: u32) -> i32 {
    60 + (econ_level as i32) * 35
}

pub fn base_repair_cost(wave: u32) -> i32 {
    95 + (wave.min(40) as i32) * 3
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResearchNode {
    pub tier: u8,
    pub title: &'static str,
    pub subtitle: &'static str,
    pub cost: i32,
    pub prereqs: &'static [u8],
    pub unlocks_tower: Option<TowerKind>,
    pub unlocks_max_level: Option<u8>,
    pub income_bonus: i32,
}

pub const RESEARCH_TREE: [ResearchNode; 6] = [
    ResearchNode {
        tier: 1,
        title: "❄ Крио-контур",
        subtitle: "Открывает Крио/Лёд/ЭМИ [2] + Апгрейды до Ур.2 + +3 дохода",
        cost: 95,
        prereqs: &[],
        unlocks_tower: Some(TowerKind::Slow),
        unlocks_max_level: Some(2),
        income_bonus: 3,
    },
    ResearchNode {
        tier: 2,
        title: "💥 Плазменный заряд",
        subtitle: "Открывает Сплеш-пушку [3] + +10% к урону всех башен",
        cost: 145,
        prereqs: &[1],
        unlocks_tower: Some(TowerKind::Splash),
        unlocks_max_level: None,
        income_bonus: 0,
    },
    ResearchNode {
        tier: 3,
        title: "⚡ Дуговой генератор",
        subtitle: "Открывает Тесла-башню [4] + Апгрейды до Ур.3 + +8% скор.",
        cost: 215,
        prereqs: &[2],
        unlocks_tower: Some(TowerKind::Tesla),
        unlocks_max_level: Some(3),
        income_bonus: 0,
    },
    ResearchNode {
        tier: 4,
        title: "🎯 Тяжёлая баллистика",
        subtitle: "Открывает Снайпер/САУ [5] + Апгрейды до Ур.4 + +10% дальн.",
        cost: 260,
        prereqs: &[1],
        unlocks_tower: Some(TowerKind::Sniper),
        unlocks_max_level: Some(4),
        income_bonus: 0,
    },
    ResearchNode {
        tier: 5,
        title: "☣ Термитный синтез",
        subtitle: "Открывает Био-отравитель [6] + Апгрейды до Ур.5 + +6 дох.",
        cost: 360,
        prereqs: &[4],
        unlocks_tower: Some(TowerKind::Venom),
        unlocks_max_level: Some(5),
        income_bonus: 6,
    },
    ResearchNode {
        tier: 6,
        title: "👑 Доктрина Оверлорд",
        subtitle: "+18% урон и скорость всех башен, −20% КД навыков, +12 дохода",
        cost: 540,
        prereqs: &[3, 5],
        unlocks_tower: None,
        unlocks_max_level: None,
        income_bonus: 12,
    },
];

pub fn research_node_cost(tier: u8, mode: GameMode) -> Option<i32> {
    let idx = tier.checked_sub(1)? as usize;
    let base = RESEARCH_TREE.get(idx)?.cost;
    if mode == GameMode::ChaosRandom {
        Some((((base as f32 * 0.82) / 5.0).round() as i32 * 5).max(50))
    } else {
        Some(base)
    }
}

/// Cost for upgrading a node's dedicated "+10% / +20% / +30%" Damage Bonus sub-branch (`cur_level`: 0..3).
pub fn tech_bonus_cost(tier: u8, cur_level: u8, mode: GameMode) -> Option<i32> {
    if !(1..=6).contains(&tier) || cur_level >= 3 {
        return None;
    }
    let idx = (tier - 1) as i32;
    let base = 75 + idx * 25 + if tier == 6 { 10 } else { 0 };
    let lv_mult = match cur_level {
        0 => 1.0,
        1 => 1.75,
        _ => 2.65,
    };
    let raw = ((base as f32 * lv_mult) / 5.0).round() as i32 * 5;
    if mode == GameMode::ChaosRandom {
        Some((((raw as f32 * 0.82) / 5.0).round() as i32 * 5).max(40))
    } else {
        Some(raw)
    }
}

#[allow(dead_code)]
pub fn max_tower_level_for_tier(research_tier: u8) -> u8 {
    match research_tier {
        0 => 1,
        1 | 2 => 2,
        3 => 3,
        4 => 4,
        _ => 5,
    }
}

#[allow(dead_code)]
pub fn research_damage_mult(research_tier: u8) -> f32 {
    1.0 + (if research_tier >= 2 { 0.10 } else { 0.0 })
        + (if research_tier >= 6 { 0.18 } else { 0.0 })
}

#[allow(dead_code)]
pub fn research_speed_mult(research_tier: u8) -> f32 {
    1.0 + (if research_tier >= 3 { 0.08 } else { 0.0 })
        + (if research_tier >= 6 { 0.18 } else { 0.0 })
}

pub fn research_range_mult(research_tier: u8) -> f32 {
    1.0 + (if research_tier >= 4 { 0.10 } else { 0.0 })
        + (if research_tier >= 6 { 0.06 } else { 0.0 })
}

#[allow(dead_code)]
pub fn research_cd_mult(research_tier: u8, mode: GameMode) -> f32 {
    let base = if mode == GameMode::ChaosRandom { 0.65 } else { 1.0 };
    if research_tier >= 6 {
        base * 0.80
    } else {
        base
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ChaosEvent {
    None,
    TurboGold,
    GoldenRain,
    TurretFrenzy,
    SwarmInvasion,
    FreeUpgrade,
    HeavyMetal,
}

impl ChaosEvent {
    pub const ACTIVE: [ChaosEvent; 6] = [
        ChaosEvent::TurboGold,
        ChaosEvent::GoldenRain,
        ChaosEvent::TurretFrenzy,
        ChaosEvent::SwarmInvasion,
        ChaosEvent::FreeUpgrade,
        ChaosEvent::HeavyMetal,
    ];

    pub fn display_name(self) -> &'static str {
        match self {
            ChaosEvent::None => "Подготовка...",
            ChaosEvent::TurboGold => "⚡ Турбо-волны (2x золото)",
            ChaosEvent::GoldenRain => "💰 Золотой дождь (+110 зол.)",
            ChaosEvent::TurretFrenzy => "🔥 Безумие турелей (2x скор.)",
            ChaosEvent::SwarmInvasion => "👾 Рой-вторжение (+60% врагов)",
            ChaosEvent::FreeUpgrade => "🎲 Бесплатный апгрейд башен!",
            ChaosEvent::HeavyMetal => "🛡 Броне-раш (2.5x награда)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BotDifficulty {
    Easy,
    Medium,
    Hard,
    Expert,
}

impl BotDifficulty {
    pub const ALL: [BotDifficulty; 4] = [
        BotDifficulty::Easy,
        BotDifficulty::Medium,
        BotDifficulty::Hard,
        BotDifficulty::Expert,
    ];

    pub fn display_name(self) -> &'static str {
        match self {
            BotDifficulty::Easy => "Лёгкий",
            BotDifficulty::Medium => "Средний",
            BotDifficulty::Hard => "Сложный",
            BotDifficulty::Expert => "Эксперт",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TowerKind {
    Rapid,
    Slow,
    Splash,
    Tesla,
    Sniper,
    Venom,
}

impl TowerKind {
    pub const ALL: [TowerKind; 6] = [
        TowerKind::Rapid,
        TowerKind::Slow,
        TowerKind::Splash,
        TowerKind::Tesla,
        TowerKind::Sniper,
        TowerKind::Venom,
    ];

    pub fn index(self) -> usize {
        match self {
            TowerKind::Rapid => 0,
            TowerKind::Slow => 1,
            TowerKind::Splash => 2,
            TowerKind::Tesla => 3,
            TowerKind::Sniper => 4,
            TowerKind::Venom => 5,
        }
    }

    pub fn required_research_tier(self) -> u8 {
        match self {
            TowerKind::Rapid => 0,
            TowerKind::Slow => 1,
            TowerKind::Splash => 2,
            TowerKind::Tesla => 3,
            TowerKind::Sniper => 4,
            TowerKind::Venom => 5,
        }
    }

    #[allow(dead_code)]
    pub fn is_unlocked_at(self, research_tier: u8) -> bool {
        research_tier >= self.required_research_tier()
    }

    pub fn hotkey(self) -> &'static str {
        match self {
            TowerKind::Rapid => "1",
            TowerKind::Slow => "2",
            TowerKind::Splash => "3",
            TowerKind::Tesla => "4",
            TowerKind::Sniper => "5",
            TowerKind::Venom => "6",
        }
    }

    pub fn role_tag(self) -> &'static str {
        match self {
            TowerKind::Rapid => "Базовая",
            TowerKind::Slow => "Замедление",
            TowerKind::Splash => "Сплеш",
            TowerKind::Tesla => "Цепь-молния",
            TowerKind::Sniper => "Бронебой",
            TowerKind::Venom => "Яд/Кислота",
        }
    }

    pub const MAX_LEVEL: u8 = 5;

    pub fn build_cost(self) -> i32 {
        match self {
            TowerKind::Rapid => 60,
            TowerKind::Slow => 85,
            TowerKind::Splash => 100,
            TowerKind::Tesla => 125,
            TowerKind::Sniper => 140,
            TowerKind::Venom => 165,
        }
    }

    pub fn dynamic_build_cost(self, owned_towers: usize, wave: u32) -> i32 {
        let base = self.build_cost() as f32;
        let count_mult = 1.0 + (owned_towers as f32) * 0.09;
        let wave_mult = 1.0 + ((wave.saturating_sub(1) as f32) * 0.01).min(0.45);
        let raw = base * count_mult * wave_mult;
        (((raw / 5.0).round() as i32) * 5).max(self.build_cost())
    }

    pub fn chaos_roll_cost(owned_towers: usize, wave: u32) -> i32 {
        let base = 45.0_f32;
        let count_mult = 1.0 + (owned_towers as f32) * 0.07;
        let wave_mult = 1.0 + ((wave.saturating_sub(1) as f32) * 0.01).min(0.40);
        let raw = base * count_mult * wave_mult;
        (((raw / 5.0).round() as i32) * 5).max(45)
    }

    pub fn stats(self, level: u8) -> TowerStats {
        let lvl = level.clamp(1, Self::MAX_LEVEL);
        match (self, lvl) {
            (TowerKind::Rapid, 1) => TowerStats {
                range: 2.55,
                fire_interval: 0.42,
                damage: 17.0,
                splash_radius: 0.0,
                slow_factor: 0.0,
                slow_duration: 0.0,
                armor_pierce: false,
                chain_targets: 0,
                poison_dps: 0.0,
                armor_shred: 0.0,
            },
            (TowerKind::Rapid, 2) => TowerStats {
                range: 2.75,
                fire_interval: 0.34,
                damage: 30.0,
                splash_radius: 0.0,
                slow_factor: 0.0,
                slow_duration: 0.0,
                armor_pierce: false,
                chain_targets: 0,
                poison_dps: 0.0,
                armor_shred: 0.0,
            },
            (TowerKind::Rapid, 3) => TowerStats {
                range: 3.00,
                fire_interval: 0.27,
                damage: 54.0,
                splash_radius: 0.0,
                slow_factor: 0.0,
                slow_duration: 0.0,
                armor_pierce: false,
                chain_targets: 0,
                poison_dps: 0.0,
                armor_shred: 0.0,
            },
            (TowerKind::Rapid, 4) => TowerStats {
                range: 3.25,
                fire_interval: 0.21,
                damage: 98.0,
                splash_radius: 0.0,
                slow_factor: 0.0,
                slow_duration: 0.0,
                armor_pierce: false,
                chain_targets: 0,
                poison_dps: 0.0,
                armor_shred: 0.0,
            },
            (TowerKind::Rapid, _) => TowerStats {
                range: 3.55,
                fire_interval: 0.16,
                damage: 185.0,
                splash_radius: 0.0,
                slow_factor: 0.0,
                slow_duration: 0.0,
                armor_pierce: false,
                chain_targets: 0,
                poison_dps: 0.0,
                armor_shred: 0.0,
            },

            (TowerKind::Splash, 1) => TowerStats {
                range: 2.70,
                fire_interval: 1.25,
                damage: 36.0,
                splash_radius: 1.00,
                slow_factor: 0.0,
                slow_duration: 0.0,
                armor_pierce: false,
                chain_targets: 0,
                poison_dps: 0.0,
                armor_shred: 0.0,
            },
            (TowerKind::Splash, 2) => TowerStats {
                range: 2.90,
                fire_interval: 1.10,
                damage: 65.0,
                splash_radius: 1.15,
                slow_factor: 0.0,
                slow_duration: 0.0,
                armor_pierce: false,
                chain_targets: 0,
                poison_dps: 0.0,
                armor_shred: 0.0,
            },
            (TowerKind::Splash, 3) => TowerStats {
                range: 3.15,
                fire_interval: 0.95,
                damage: 122.0,
                splash_radius: 1.35,
                slow_factor: 0.0,
                slow_duration: 0.0,
                armor_pierce: false,
                chain_targets: 0,
                poison_dps: 0.0,
                armor_shred: 0.0,
            },
            (TowerKind::Splash, 4) => TowerStats {
                range: 3.40,
                fire_interval: 0.82,
                damage: 225.0,
                splash_radius: 1.55,
                slow_factor: 0.0,
                slow_duration: 0.0,
                armor_pierce: false,
                chain_targets: 0,
                poison_dps: 0.0,
                armor_shred: 0.0,
            },
            (TowerKind::Splash, _) => TowerStats {
                range: 3.70,
                fire_interval: 0.70,
                damage: 420.0,
                splash_radius: 1.78,
                slow_factor: 0.0,
                slow_duration: 0.0,
                armor_pierce: false,
                chain_targets: 0,
                poison_dps: 0.0,
                armor_shred: 0.0,
            },

            (TowerKind::Slow, 1) => TowerStats {
                range: 2.45,
                fire_interval: 0.90,
                damage: 14.0,
                splash_radius: 0.90,
                slow_factor: 0.35,
                slow_duration: 2.3,
                armor_pierce: true,
                chain_targets: 0,
                poison_dps: 0.0,
                armor_shred: 0.0,
            },
            (TowerKind::Slow, 2) => TowerStats {
                range: 2.70,
                fire_interval: 0.80,
                damage: 26.0,
                splash_radius: 1.05,
                slow_factor: 0.46,
                slow_duration: 2.7,
                armor_pierce: true,
                chain_targets: 0,
                poison_dps: 0.0,
                armor_shred: 0.0,
            },
            (TowerKind::Slow, 3) => TowerStats {
                range: 2.95,
                fire_interval: 0.70,
                damage: 48.0,
                splash_radius: 1.25,
                slow_factor: 0.56,
                slow_duration: 3.2,
                armor_pierce: true,
                chain_targets: 0,
                poison_dps: 0.0,
                armor_shred: 0.0,
            },
            (TowerKind::Slow, 4) => TowerStats {
                range: 3.20,
                fire_interval: 0.62,
                damage: 90.0,
                splash_radius: 1.45,
                slow_factor: 0.64,
                slow_duration: 3.6,
                armor_pierce: true,
                chain_targets: 0,
                poison_dps: 0.0,
                armor_shred: 0.0,
            },
            (TowerKind::Slow, _) => TowerStats {
                range: 3.50,
                fire_interval: 0.54,
                damage: 170.0,
                splash_radius: 1.65,
                slow_factor: 0.72,
                slow_duration: 4.0,
                armor_pierce: true,
                chain_targets: 0,
                poison_dps: 0.0,
                armor_shred: 0.0,
            },

            (TowerKind::Tesla, 1) => TowerStats {
                range: 2.85,
                fire_interval: 0.88,
                damage: 34.0,
                splash_radius: 0.0,
                slow_factor: 0.0,
                slow_duration: 0.0,
                armor_pierce: true,
                chain_targets: 3,
                poison_dps: 0.0,
                armor_shred: 0.0,
            },
            (TowerKind::Tesla, 2) => TowerStats {
                range: 3.10,
                fire_interval: 0.78,
                damage: 60.0,
                splash_radius: 0.0,
                slow_factor: 0.0,
                slow_duration: 0.0,
                armor_pierce: true,
                chain_targets: 4,
                poison_dps: 0.0,
                armor_shred: 0.0,
            },
            (TowerKind::Tesla, 3) => TowerStats {
                range: 3.35,
                fire_interval: 0.68,
                damage: 108.0,
                splash_radius: 0.0,
                slow_factor: 0.0,
                slow_duration: 0.0,
                armor_pierce: true,
                chain_targets: 4,
                poison_dps: 0.0,
                armor_shred: 0.0,
            },
            (TowerKind::Tesla, 4) => TowerStats {
                range: 3.60,
                fire_interval: 0.58,
                damage: 195.0,
                splash_radius: 0.0,
                slow_factor: 0.0,
                slow_duration: 0.0,
                armor_pierce: true,
                chain_targets: 5,
                poison_dps: 0.0,
                armor_shred: 0.0,
            },
            (TowerKind::Tesla, _) => TowerStats {
                range: 3.90,
                fire_interval: 0.48,
                damage: 355.0,
                splash_radius: 0.0,
                slow_factor: 0.0,
                slow_duration: 0.0,
                armor_pierce: true,
                chain_targets: 5,
                poison_dps: 0.0,
                armor_shred: 0.0,
            },

            (TowerKind::Sniper, 1) => TowerStats {
                range: 4.35,
                fire_interval: 1.70,
                damage: 78.0,
                splash_radius: 0.0,
                slow_factor: 0.0,
                slow_duration: 0.0,
                armor_pierce: true,
                chain_targets: 0,
                poison_dps: 0.0,
                armor_shred: 0.0,
            },
            (TowerKind::Sniper, 2) => TowerStats {
                range: 4.75,
                fire_interval: 1.45,
                damage: 145.0,
                splash_radius: 0.0,
                slow_factor: 0.0,
                slow_duration: 0.0,
                armor_pierce: true,
                chain_targets: 0,
                poison_dps: 0.0,
                armor_shred: 0.0,
            },
            (TowerKind::Sniper, 3) => TowerStats {
                range: 5.20,
                fire_interval: 1.20,
                damage: 280.0,
                splash_radius: 0.0,
                slow_factor: 0.0,
                slow_duration: 0.0,
                armor_pierce: true,
                chain_targets: 0,
                poison_dps: 0.0,
                armor_shred: 0.0,
            },
            (TowerKind::Sniper, 4) => TowerStats {
                range: 5.65,
                fire_interval: 0.98,
                damage: 540.0,
                splash_radius: 0.0,
                slow_factor: 0.0,
                slow_duration: 0.0,
                armor_pierce: true,
                chain_targets: 0,
                poison_dps: 0.0,
                armor_shred: 0.0,
            },
            (TowerKind::Sniper, _) => TowerStats {
                range: 6.20,
                fire_interval: 0.78,
                damage: 1050.0,
                splash_radius: 0.0,
                slow_factor: 0.0,
                slow_duration: 0.0,
                armor_pierce: true,
                chain_targets: 0,
                poison_dps: 0.0,
                armor_shred: 0.0,
            },

            (TowerKind::Venom, 1) => TowerStats {
                range: 3.00,
                fire_interval: 1.05,
                damage: 28.0,
                splash_radius: 1.05,
                slow_factor: 0.0,
                slow_duration: 0.0,
                armor_pierce: true,
                chain_targets: 0,
                poison_dps: 18.0,
                armor_shred: 0.25,
            },
            (TowerKind::Venom, 2) => TowerStats {
                range: 3.20,
                fire_interval: 0.95,
                damage: 52.0,
                splash_radius: 1.15,
                slow_factor: 0.0,
                slow_duration: 0.0,
                armor_pierce: true,
                chain_targets: 0,
                poison_dps: 34.0,
                armor_shred: 0.30,
            },
            (TowerKind::Venom, 3) => TowerStats {
                range: 3.45,
                fire_interval: 0.85,
                damage: 95.0,
                splash_radius: 1.28,
                slow_factor: 0.0,
                slow_duration: 0.0,
                armor_pierce: true,
                chain_targets: 0,
                poison_dps: 64.0,
                armor_shred: 0.36,
            },
            (TowerKind::Venom, 4) => TowerStats {
                range: 3.65,
                fire_interval: 0.76,
                damage: 175.0,
                splash_radius: 1.40,
                slow_factor: 0.0,
                slow_duration: 0.0,
                armor_pierce: true,
                chain_targets: 0,
                poison_dps: 118.0,
                armor_shred: 0.43,
            },
            (TowerKind::Venom, _) => TowerStats {
                range: 3.90,
                fire_interval: 0.68,
                damage: 310.0,
                splash_radius: 1.55,
                slow_factor: 0.0,
                slow_duration: 0.0,
                armor_pierce: true,
                chain_targets: 0,
                poison_dps: 215.0,
                armor_shred: 0.50,
            },
        }
    }

    pub fn upgrade_cost(self, current_level: u8) -> Option<i32> {
        match (self, current_level) {
            (TowerKind::Rapid, 1) => Some(80),
            (TowerKind::Rapid, 2) => Some(150),
            (TowerKind::Rapid, 3) => Some(290),
            (TowerKind::Rapid, 4) => Some(560),
            (TowerKind::Slow, 1) => Some(100),
            (TowerKind::Slow, 2) => Some(180),
            (TowerKind::Slow, 3) => Some(330),
            (TowerKind::Slow, 4) => Some(620),
            (TowerKind::Splash, 1) => Some(120),
            (TowerKind::Splash, 2) => Some(220),
            (TowerKind::Splash, 3) => Some(410),
            (TowerKind::Splash, 4) => Some(780),
            (TowerKind::Tesla, 1) => Some(150),
            (TowerKind::Tesla, 2) => Some(270),
            (TowerKind::Tesla, 3) => Some(500),
            (TowerKind::Tesla, 4) => Some(920),
            (TowerKind::Sniper, 1) => Some(160),
            (TowerKind::Sniper, 2) => Some(280),
            (TowerKind::Sniper, 3) => Some(520),
            (TowerKind::Sniper, 4) => Some(980),
            (TowerKind::Venom, 1) => Some(190),
            (TowerKind::Venom, 2) => Some(340),
            (TowerKind::Venom, 3) => Some(620),
            (TowerKind::Venom, 4) => Some(1120),
            _ => None,
        }
    }
}

/// Wave 1 is the baseline. Each following wave gains 5%, with additional
/// multiplicative bonuses of 10% every fifth and 25% every tenth wave.
pub fn wave_hp_multiplier(wave: u32, _intense: bool) -> f32 {
    let w = wave.max(1);
    let m = 1.05_f64.powf((w - 1) as f64)
        * 1.10_f64.powf((w / 5) as f64)
        * 1.25_f64.powf((w / 10) as f64);
    m as f32
}

pub fn wave_armor_bonus(wave: u32) -> f32 {
    ((wave.saturating_sub(4) as f32) * 0.65).min(55.0)
}

pub fn wave_speed_multiplier(wave: u32) -> f32 {
    1.0 + ((wave.saturating_sub(1) as f32) * 0.0065).min(0.45)
}

/// Diminishing kill gold scaling (caps at 1.85x base bounty) so income & strategic upgrades matter.
pub fn wave_reward_multiplier(wave: u32) -> f32 {
    1.0 + ((wave.saturating_sub(1) as f32) * 0.020).min(0.85)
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
    pub chain_targets: u8,
    pub poison_dps: f32,
    pub armor_shred: f32,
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
    Swarm,
    Runner,
    Tank,
    Healer,
    Specter,
    Boss,
}

impl UnitKind {
    pub const ALL: [UnitKind; 8] = [
        UnitKind::Scout,
        UnitKind::Soldier,
        UnitKind::Swarm,
        UnitKind::Runner,
        UnitKind::Tank,
        UnitKind::Healer,
        UnitKind::Specter,
        UnitKind::Boss,
    ];

    pub fn index(self) -> usize {
        match self {
            UnitKind::Scout => 0,
            UnitKind::Soldier => 1,
            UnitKind::Swarm => 2,
            UnitKind::Runner => 3,
            UnitKind::Tank => 4,
            UnitKind::Healer => 5,
            UnitKind::Specter => 6,
            UnitKind::Boss => 7,
        }
    }

    pub fn hotkey(self) -> &'static str {
        match self {
            UnitKind::Scout => "Q",
            UnitKind::Soldier => "W",
            UnitKind::Swarm => "E",
            UnitKind::Runner => "R",
            UnitKind::Tank => "A",
            UnitKind::Healer => "S",
            UnitKind::Specter => "D",
            UnitKind::Boss => "F",
        }
    }

    pub fn send_cost(self) -> i32 {
        match self {
            UnitKind::Scout => 35,
            UnitKind::Soldier => 60,
            UnitKind::Swarm => 85,
            UnitKind::Runner => 115,
            UnitKind::Tank => 105,
            UnitKind::Healer => 135,
            UnitKind::Specter => 170,
            UnitKind::Boss => 240,
        }
    }

    pub fn dynamic_send_cost(self, wave: u32) -> i32 {
        let mult = 1.0 + ((wave.saturating_sub(1) as f32) * 0.02).min(1.20);
        let raw = (self.send_cost() as f32) * mult;
        (((raw / 5.0).round() as i32) * 5).max(self.send_cost())
    }

    pub fn income_bonus(self) -> i32 {
        match self {
            UnitKind::Scout => 4,
            UnitKind::Soldier => 7,
            UnitKind::Swarm => 10,
            UnitKind::Runner => 14,
            UnitKind::Tank => 13,
            UnitKind::Healer => 16,
            UnitKind::Specter => 21,
            UnitKind::Boss => 30,
        }
    }

    pub fn dynamic_income_bonus(self, wave: u32) -> i32 {
        let mult = 1.0 + ((wave.saturating_sub(1) as f32) * 0.012).min(0.65);
        ((self.income_bonus() as f32) * mult).round() as i32
    }

    pub fn spawn_count(self) -> usize {
        match self {
            UnitKind::Swarm => 3,
            UnitKind::Runner => 2,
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
            UnitKind::Runner => UnitStats {
                max_hp: 112.0,
                speed: 2.42,
                armor: 1.0,
                kill_reward: 17,
                base_damage: 1,
                citadel_damage: 62,
                melee_dps: 22.0,
                radius: 0.22,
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
            UnitKind::Healer => UnitStats {
                max_hp: 215.0,
                speed: 1.15,
                armor: 3.0,
                kill_reward: 28,
                base_damage: 2,
                citadel_damage: 105,
                melee_dps: 20.0,
                radius: 0.27,
            },
            UnitKind::Specter => UnitStats {
                max_hp: 270.0,
                speed: 1.45,
                armor: 10.0,
                kill_reward: 35,
                base_damage: 2,
                citadel_damage: 145,
                melee_dps: 32.0,
                radius: 0.27,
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
    #[serde(default)]
    pub poison_dps: f32,
    #[serde(default)]
    pub poison_timer: f32,
    #[serde(default)]
    pub armor_shred: f32,
    #[serde(default)]
    pub heal_cd: f32,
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
    #[serde(default)]
    pub poison_dps: f32,
    #[serde(default)]
    pub armor_shred: f32,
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
    ChainBolt {
        points: Vec<(f32, f32)>,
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
    AcidPool {
        x: f32,
        y: f32,
        radius: f32,
        arena: PlayerId,
    },
    HealPulse {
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AbilityKind {
    OrbitalStrike,
    CryoStorm,
    TowerOverdrive,
}

impl AbilityKind {
    pub const ALL: [AbilityKind; 3] = [
        AbilityKind::OrbitalStrike,
        AbilityKind::CryoStorm,
        AbilityKind::TowerOverdrive,
    ];

    pub fn index(self) -> usize {
        match self {
            AbilityKind::OrbitalStrike => 0,
            AbilityKind::CryoStorm => 1,
            AbilityKind::TowerOverdrive => 2,
        }
    }

    pub fn hotkey(self) -> &'static str {
        match self {
            AbilityKind::OrbitalStrike => "Z",
            AbilityKind::CryoStorm => "C",
            AbilityKind::TowerOverdrive => "V",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            AbilityKind::OrbitalStrike => "Орбит. удар",
            AbilityKind::CryoStorm => "Крио-импульс",
            AbilityKind::TowerOverdrive => "Форсаж",
        }
    }

    pub fn short_desc(self) -> &'static str {
        match self {
            AbilityKind::OrbitalStrike => "Мощный бронебойный взрыв по скоплению врагов на вашей арене",
            AbilityKind::CryoStorm => "Замедляет всех врагов на арене на 68% на 4.5с + урон",
            AbilityKind::TowerOverdrive => "Удваивает скорость атаки всех ваших башен на 6.5с",
        }
    }

    pub fn cost(self, wave: u32) -> i32 {
        let base = match self {
            AbilityKind::OrbitalStrike => 85,
            AbilityKind::CryoStorm => 75,
            AbilityKind::TowerOverdrive => 95,
        };
        let mult = 1.0 + ((wave.saturating_sub(1) as f32) * 0.02).min(0.85);
        (((base as f32 * mult) / 5.0).round() as i32) * 5
    }

    pub fn cooldown(self) -> f32 {
        match self {
            AbilityKind::OrbitalStrike => 22.0,
            AbilityKind::CryoStorm => 26.0,
            AbilityKind::TowerOverdrive => 30.0,
        }
    }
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
    pub ability_cd: [f32; 3],
    pub overdrive_timer: f32,
    #[serde(default)]
    pub econ_level: u32,
    #[serde(default)]
    pub repair_cd: f32,
    #[serde(default)]
    pub research_tier: u8,
    #[serde(default)]
    pub unlocked_techs: [bool; 6],
    /// Individual damage bonus tier (0..=3 => +0%, +10%, +20%, +30%) per research branch.
    #[serde(default)]
    pub tech_damage_bonus: [u8; 6],
}

impl PlayerState {
    pub fn has_tech(&self, tier: u8) -> bool {
        if !(1..=6).contains(&tier) {
            return false;
        }
        let idx = (tier - 1) as usize;
        self.unlocked_techs[idx]
            || (self.unlocked_techs == [false; 6] && self.research_tier >= tier)
    }

    pub fn can_unlock_tech(&self, tier: u8) -> bool {
        if !(1..=6).contains(&tier) || self.has_tech(tier) {
            return false;
        }
        RESEARCH_TREE[(tier - 1) as usize]
            .prereqs
            .iter()
            .all(|&req| self.has_tech(req))
    }

    pub fn next_unlockable_tier(&self) -> Option<u8> {
        (1..=6).find(|&t| self.can_unlock_tech(t))
    }

    pub fn max_tower_level(&self) -> u8 {
        if self.has_tech(5) || self.research_tier >= 5 {
            5
        } else if self.has_tech(4) || self.research_tier >= 4 {
            4
        } else if self.has_tech(3) || self.research_tier >= 3 {
            3
        } else if self.has_tech(1) || self.research_tier >= 1 {
            2
        } else {
            1
        }
    }

    pub fn is_tower_unlocked(&self, kind: TowerKind) -> bool {
        let req = kind.required_research_tier();
        req == 0 || self.has_tech(req)
    }

    pub fn bonus_level(&self, tier: u8) -> u8 {
        if (1..=6).contains(&tier) {
            self.tech_damage_bonus[(tier - 1) as usize].min(3)
        } else {
            0
        }
    }

    /// Combines core Plasma/Overlord multipliers with the tower's own orange branch bonus (+10%/+20%/+30%)
    /// and Doctrine bonus (+10%/+20%/+30% global).
    pub fn effective_tower_damage_mult(&self, kind: TowerKind) -> f32 {
        let mut mult = 1.0;
        if self.has_tech(2) {
            mult += 0.10;
        }
        if self.has_tech(6) {
            mult += 0.18;
        }
        let branch_lv = match kind {
            TowerKind::Rapid => 0,
            TowerKind::Slow => self.bonus_level(1),
            TowerKind::Splash => self.bonus_level(2),
            TowerKind::Tesla => self.bonus_level(3),
            TowerKind::Sniper => self.bonus_level(4),
            TowerKind::Venom => self.bonus_level(5),
        };
        let doctrine_lv = self.bonus_level(6);
        mult + (branch_lv as f32) * 0.10 + (doctrine_lv as f32) * 0.10
    }

    pub fn effective_speed_mult(&self) -> f32 {
        1.0 + (if self.has_tech(3) { 0.08 } else { 0.0 })
            + (if self.has_tech(6) { 0.18 } else { 0.0 })
    }

    pub fn effective_range_mult(&self) -> f32 {
        1.0 + (if self.has_tech(4) { 0.10 } else { 0.0 })
            + (if self.has_tech(6) { 0.06 } else { 0.0 })
    }

    pub fn effective_cd_mult(&self, mode: GameMode) -> f32 {
        let base = if mode == GameMode::ChaosRandom { 0.65 } else { 1.0 };
        if self.has_tech(6) {
            base * 0.80
        } else {
            base
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MatchConfig {
    pub mode: GameMode,
    pub theme: VisualTheme,
    #[serde(default)]
    pub layout: MapLayout,
    pub player_names: Vec<String>,
    pub starting_gold: i32,
    pub starting_hp: i32,
}

impl Default for MatchConfig {
    fn default() -> Self {
        Self {
            mode: GameMode::PvpSend,
            theme: VisualTheme::SciFi,
            layout: MapLayout::Snake,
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
    UseAbility(AbilityKind),
    CallNextWave,
    CollectDrop {
        drop_id: u32,
    },
    UpgradeEconomy,
    RepairBase,
    UnlockResearch,
    UnlockTech(u8),
    UpgradeTechBonus(u8),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SimSnapshot {
    pub mode: GameMode,
    pub theme: VisualTheme,
    #[serde(default)]
    pub layout: MapLayout,
    pub elapsed: f32,
    pub wave: u32,
    pub wave_timer: f32,
    pub income_timer: f32,
    pub chaos_event: ChaosEvent,
    pub players: Vec<PlayerState>,
    pub towers: Vec<Tower>,
    pub units: Vec<EnemyUnit>,
    pub projectiles: Vec<Projectile>,
    pub effects: Vec<VisualEffect>,
    pub floating_texts: Vec<FloatingText>,
    #[serde(default)]
    pub supply_drops: Vec<SupplyDrop>,
    pub winner: Option<PlayerId>,
    pub paused_by: Option<String>,
    pub tick: u64,
}
