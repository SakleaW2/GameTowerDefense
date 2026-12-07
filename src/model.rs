use eframe::egui::Color32;
use serde::{Deserialize, Serialize};

use crate::skill_tree::{
    compute_skill_summary, skill_graph, SkillSummary, NUM_SKILL_NODES,
};
use crate::theme::VisualTheme;

pub const COMPACT_SUFFIXES: &[&str] = &[
    "", "K", "M", "B", "T", "Qa", "Qi", "Sx", "Sp", "Oc", "No", "Dc",
];

pub fn format_spaced_i64(v: i64) -> String {
    let neg = v < 0;
    let abs = v.unsigned_abs().to_string();
    let mut out = String::with_capacity(abs.len() + 6);
    for (idx, ch) in abs.chars().rev().enumerate() {
        if idx > 0 && idx % 3 == 0 {
            out.push(' ');
        }
        out.push(ch);
    }
    if neg {
        out.push('-');
    }
    out.chars().rev().collect()
}

fn format_compact_units(whole: u64, frac_hundredths: u64, suffix: &str, neg: bool) -> String {
    let num_str = if whole >= 100 {
        format!("{}", whole)
    } else if whole >= 10 {
        let dec = frac_hundredths / 10;
        if dec == 0 {
            format!("{}", whole)
        } else {
            format!("{}.{}", whole, dec)
        }
    } else if frac_hundredths == 0 {
        format!("{}", whole)
    } else if frac_hundredths % 10 == 0 {
        format!("{}.{}", whole, frac_hundredths / 10)
    } else {
        format!("{}.{:02}", whole, frac_hundredths)
    };
    let sign = if neg { "-" } else { "" };
    format!("{sign}{num_str}{suffix}")
}

/// Exact integer compact formatting (`K`, `M`, `B`, `T`, `Qa`, `Qi`, ...) with zero floating-point drift.
pub fn format_compact_i64_with_threshold(v: i64, compact_from: i64) -> String {
    let neg = v < 0;
    let abs = v.unsigned_abs() as u128;
    if abs < compact_from.max(0) as u128 {
        return format_spaced_i64(v);
    }
    let mut exp = 0usize;
    let mut divisor: u128 = 1;
    while exp + 1 < COMPACT_SUFFIXES.len() && abs / divisor >= 1000 {
        divisor *= 1000;
        exp += 1;
    }
    let whole = (abs / divisor) as u64;
    let rem = abs % divisor;
    let hundredths = ((rem * 100) / divisor) as u64;
    format_compact_units(whole, hundredths, COMPACT_SUFFIXES[exp], neg)
}

/// Formats floating numbers with compact scale suffixes (`K`, `M`, `B`, `T`, `Qa`, `Qi`, ...)
/// once magnitude reaches `compact_from`. Floors fractional digits so buyable thresholds never over-report.
pub fn format_compact_f64(value: f64, compact_from: f64) -> String {
    if !value.is_finite() {
        return "0".to_string();
    }
    let neg = value < 0.0;
    let abs = value.abs();
    if abs < 0.5 {
        return "0".to_string();
    }
    if abs < compact_from {
        return format_spaced_i64(value.trunc() as i64);
    }
    if abs < 1e18 {
        let int_v = value.trunc() as i64;
        return format_compact_i64_with_threshold(int_v, compact_from as i64);
    }

    let mut exp = 0usize;
    while exp + 1 < COMPACT_SUFFIXES.len() && abs >= 1000_f64.powi((exp + 1) as i32) {
        exp += 1;
    }
    let scaled = abs / 1000_f64.powi(exp as i32);
    let whole = scaled.floor() as u64;
    let hundredths = (((scaled - whole as f64) * 100.0).floor().clamp(0.0, 99.0)) as u64;
    format_compact_units(whole, hundredths, COMPACT_SUFFIXES[exp], neg)
}

/// Gold / resource formatting: exact spaced integer under 10 000, compact (`10K`, `150K`, `19B`, `19.9T`, ...) from 10 000+.
pub fn format_gold_i64(v: i64) -> String {
    format_compact_i64_with_threshold(v, 10_000)
}

pub fn format_compact_i64(v: i64) -> String {
    format_compact_i64_with_threshold(v, 10_000)
}

/// Tight compact formatting starting at 1 000 (`1.25K`, `150K`, `19B`, `19.9T`) for tight HP bars & floating numbers.
pub fn format_compact_tight(v: f64) -> String {
    format_compact_f64(v, 1_000.0)
}

pub fn format_compact_hp(v: f32) -> String {
    format_compact_f64((v.max(0.0).ceil()) as f64, 1_000.0)
}

pub const MAX_PLAYERS: usize = 10;
pub const MAX_TOWERS_PER_PLAYER: usize = 20;
pub const MAX_FARMS_PER_PLAYER: usize = 6;
pub const FARM_INCOME_INTERVAL: f32 = 12.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PlayerId(pub u8);

impl PlayerId {
    pub const P1: PlayerId = PlayerId(0);
    pub const P2: PlayerId = PlayerId(1);
    pub const P3: PlayerId = PlayerId(2);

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
    Triumvirate,
    CoopVsAi,
    Sandbox,
}

impl GameMode {
    pub const ALL: [GameMode; 6] = [
        GameMode::PvpSend,
        GameMode::RaceSurvival,
        GameMode::TugOfWar,
        GameMode::ChaosRandom,
        GameMode::Triumvirate,
        GameMode::CoopVsAi,
    ];

    pub const COOP_MAX_WAVES: u32 = 20;

    pub fn allows_sending(self) -> bool {
        !matches!(self, GameMode::RaceSurvival | GameMode::CoopVsAi | GameMode::Sandbox)
    }

    #[allow(dead_code)]
    pub fn is_coop(self) -> bool {
        matches!(self, GameMode::CoopVsAi)
    }

    pub fn is_shared_board(self) -> bool {
        matches!(
            self,
            GameMode::TugOfWar | GameMode::CoopVsAi | GameMode::Triumvirate
        )
    }

    #[allow(dead_code)]
    pub fn is_sandbox(self) -> bool {
        matches!(self, GameMode::Sandbox)
    }

    #[allow(dead_code)]
    pub fn display_name(self) -> &'static str {
        match self {
            GameMode::PvpSend => "PvP: Отправка волн",
            GameMode::RaceSurvival => "Выживание наперегонки",
            GameMode::TugOfWar => "Встречный штурм (2 линии)",
            GameMode::ChaosRandom => "Хаос-Рулетка",
            GameMode::Triumvirate => "Триумвират (1v1v1)",
            GameMode::CoopVsAi => "Кооперация против ИИ",
            GameMode::Sandbox => "Песочница (Полигон)",
        }
    }

    pub fn short_desc(self) -> &'static str {
        match self {
            GameMode::PvpSend => {
                "Два поля рядом: развивай экономику, строй башни и отправляй отряды давления сопернику!"
            }
            GameMode::RaceSurvival => {
                "Одинаковые нарастающие волны для всех игроков — победит лучшая защита!"
            }
            GameMode::TugOfWar => {
                "Тактическая битва 10–20 мин: эскалация волн, урезанное лечение в поздней игре и штурм цитаделей!"
            }
            GameMode::ChaosRandom => {
                "Случайные башни со скидкой (шанс сразу Ур.2–3!), безумные мутации волн и PvP-атаки до 10 игроков!"
            }
            GameMode::Triumvirate => {
                "Общее поле боя 1v1v1: 3 Цитадели, сектора обороны и линии фронта между соперниками. Побеждает последний!"
            }
            GameMode::CoopVsAi => {
                "Команда из 2–5 союзников обороняет общую Цитадель на динамической карте (до 5 фронтов) против 20 волн ИИ!"
            }
            GameMode::Sandbox => {
                "Автономный полигон: беск. золото, спавн любых юнитов, редактор сетки, препятствий и пути, 0.1×–10×."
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

/// 9 Distinct tactical biomes selectable independently or matched to epoch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum BiomeKind {
    #[default]
    Plains,
    Forest,
    Desert,
    Snow,
    Mountains,
    Industrial,
    RuinedCity,
    Metropolis,
    Islands,
}

impl BiomeKind {
    pub const ALL: [BiomeKind; 9] = [
        BiomeKind::Plains,
        BiomeKind::Forest,
        BiomeKind::Desert,
        BiomeKind::Snow,
        BiomeKind::Mountains,
        BiomeKind::Industrial,
        BiomeKind::RuinedCity,
        BiomeKind::Metropolis,
        BiomeKind::Islands,
    ];

    pub fn default_for_theme(theme: VisualTheme) -> Self {
        match theme {
            VisualTheme::Fantasy => BiomeKind::Forest,
            VisualTheme::Military => BiomeKind::Industrial,
            VisualTheme::SciFi => BiomeKind::Metropolis,
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            BiomeKind::Plains => "Равнины",
            BiomeKind::Forest => "Леса",
            BiomeKind::Desert => "Пустыни",
            BiomeKind::Snow => "Заснеженные",
            BiomeKind::Mountains => "Горные",
            BiomeKind::Industrial => "Промзона",
            BiomeKind::RuinedCity => "Разрушенный город",
            BiomeKind::Metropolis => "Мегаполис 2077",
            BiomeKind::Islands => "Острова",
        }
    }

    pub fn ground_tint(self, _theme: VisualTheme) -> (u8, u8, u8) {
        match self {
            BiomeKind::Plains => (196, 232, 146),
            BiomeKind::Forest => (148, 212, 134),
            BiomeKind::Desert => (246, 214, 146),
            BiomeKind::Snow => (232, 245, 255),
            BiomeKind::Mountains => (176, 184, 194),
            BiomeKind::Industrial => (182, 186, 172),
            BiomeKind::RuinedCity => (166, 162, 158),
            BiomeKind::Metropolis => (186, 210, 248),
            BiomeKind::Islands => (168, 236, 188),
        }
    }

    pub fn cliff_tint(self) -> (u8, u8, u8) {
        match self {
            BiomeKind::Plains | BiomeKind::Forest => (145, 165, 138),
            BiomeKind::Desert => (212, 166, 108),
            BiomeKind::Snow => (196, 218, 238),
            BiomeKind::Mountains | BiomeKind::RuinedCity => (142, 148, 156),
            BiomeKind::Industrial => (136, 142, 136),
            BiomeKind::Metropolis => (138, 174, 218),
            BiomeKind::Islands => (148, 178, 172),
        }
    }
}

/// Cosmetic collection tier exclusively for Epoch 2077 (SciFi).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[allow(dead_code)]
pub enum SkinCollection {
    #[default]
    Standard,
    Silver,
    Gold,
}

/// Purely cosmetic skin selection across ALL epochs (1500 Fantasy, 2026 Military, 2077 Sci-Fi).
/// Strictly zero combat, defense, or economic bonuses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum SkinId {
    #[default]
    Standard2077,
    SilverChrome,
    SilverValkyrie,
    GoldImperial,
    GoldSolaris,
}

impl SkinId {
    #[allow(dead_code)]
    pub const ALL: [SkinId; 5] = [
        SkinId::Standard2077,
        SkinId::SilverChrome,
        SkinId::SilverValkyrie,
        SkinId::GoldImperial,
        SkinId::GoldSolaris,
    ];

    #[allow(dead_code)]
    pub fn collection(self) -> SkinCollection {
        match self {
            SkinId::Standard2077 => SkinCollection::Standard,
            SkinId::SilverChrome | SkinId::SilverValkyrie => SkinCollection::Silver,
            SkinId::GoldImperial | SkinId::GoldSolaris => SkinCollection::Gold,
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            SkinId::Standard2077 => "Стандарт эпохи",
            SkinId::SilverChrome => "Арктический титан",
            SkinId::SilverValkyrie => "Неон Валькирия",
            SkinId::GoldImperial => "Имперское золото 24K",
            SkinId::GoldSolaris => "Адский рубин",
        }
    }

    pub fn collection_label(self) -> &'static str {
        match self {
            SkinId::Standard2077 => "БАЗОВЫЙ СТАНДАРТ",
            SkinId::SilverChrome => "ЛЕДЯНОЙ ХРОМ · ВСЕ ЭПОХИ",
            SkinId::SilverValkyrie => "АМЕТИСТ НЕОН · ВСЕ ЭПОХИ",
            SkinId::GoldImperial => "ЗОЛОТОЙ АУРУМ · ВСЕ ЭПОХИ",
            SkinId::GoldSolaris => "БАГРОВЫЙ РУБИН · ВСЕ ЭПОХИ",
        }
    }

    pub fn short_desc(self) -> &'static str {
        match self {
            SkinId::Standard2077 => "Классическая расцветка башен, ферм, трассеров и Цитадели для 1500 / 2026 / 2077.",
            SkinId::SilverChrome => "Холодная сталь цвета арктического льда, морозная аура и ледяные трассеры во всех эпохах.",
            SkinId::SilverValkyrie => "Глубокий неоново-фиолетовый сплав, двойные кольца энергии и аметистовые залпы.",
            SkinId::GoldImperial => "Насыщенное имперское золото 24K с солнечной аурой и золотыми снарядами.",
            SkinId::GoldSolaris => "Раскалённый багрово-рубиновый металл, огненная корона и алые трассеры во всех эпохах.",
        }
    }

    /// Cost as (gold, crystals). Pure cosmetic unlock only.
    pub fn cost(self) -> (i32, i32) {
        match self {
            SkinId::Standard2077 => (0, 0),
            SkinId::SilverChrome => (300, 0),
            SkinId::SilverValkyrie => (0, 15),
            SkinId::GoldImperial => (500, 20),
            SkinId::GoldSolaris => (0, 45),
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
    55 + (econ_level as i32) * 30
}

/// Passive income gained per Economy Upgrade [G] (+7 / 6 s).
pub const ECON_UPGRADE_GAIN: i32 = 7;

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

#[allow(dead_code)]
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

/// Expanded 10-branch Epoch Research Tree with multi-level nodes, prerequisites, and real study timers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TechBranch {
    Economy = 0,
    Defense = 1,
    Military = 2,
    Engineering = 3,
    Energy = 4,
    Artillery = 5,
    Recon = 6,
    Robotics = 7,
    Aviation = 8,
    Special = 9,
}

impl TechBranch {
    pub const MAX_LEVEL: u8 = 3;
    pub const ALL: [TechBranch; 10] = [
        TechBranch::Economy,
        TechBranch::Defense,
        TechBranch::Military,
        TechBranch::Engineering,
        TechBranch::Energy,
        TechBranch::Artillery,
        TechBranch::Recon,
        TechBranch::Robotics,
        TechBranch::Aviation,
        TechBranch::Special,
    ];

    pub const fn index(self) -> usize {
        self as usize
    }

    pub const fn category_name(self) -> &'static str {
        match self {
            TechBranch::Economy => "Экономика",
            TechBranch::Military => "Военные технологии",
            TechBranch::Defense => "Оборона",
            TechBranch::Artillery => "Артиллерия",
            TechBranch::Aviation => "Авиация",
            TechBranch::Energy => "Энергетика",
            TechBranch::Engineering => "Инженерия",
            TechBranch::Robotics => "Робототехника",
            TechBranch::Recon => "Разведка",
            TechBranch::Special => "Специальные технологии",
        }
    }

    /// Logical DAG column (0..4) and row (0..3) in the visual tech tree.
    #[allow(dead_code)]
    pub const fn grid_pos(self) -> (u8, u8) {
        match self {
            TechBranch::Economy => (0, 0),
            TechBranch::Defense => (0, 1),
            TechBranch::Military => (0, 2),
            TechBranch::Engineering => (1, 0),
            TechBranch::Energy => (1, 1),
            TechBranch::Artillery => (1, 2),
            TechBranch::Recon => (2, 0),
            TechBranch::Robotics => (2, 1),
            TechBranch::Aviation => (2, 2),
            TechBranch::Special => (3, 1),
        }
    }

    pub const fn prereqs(self) -> &'static [TechBranch] {
        match self {
            TechBranch::Economy | TechBranch::Defense | TechBranch::Military => &[],
            TechBranch::Engineering => &[TechBranch::Economy],
            TechBranch::Energy => &[TechBranch::Defense],
            TechBranch::Artillery => &[TechBranch::Military],
            TechBranch::Recon => &[TechBranch::Engineering],
            TechBranch::Robotics => &[TechBranch::Energy, TechBranch::Engineering],
            TechBranch::Aviation => &[TechBranch::Artillery, TechBranch::Recon],
            TechBranch::Special => &[TechBranch::Robotics, TechBranch::Aviation],
        }
    }

    pub fn epoch_title(self, theme: VisualTheme) -> &'static str {
        match (self, theme) {
            (TechBranch::Economy, VisualTheme::Fantasy) => "Торговая гильдия",
            (TechBranch::Economy, VisualTheme::Military) => "Военная экономика",
            (TechBranch::Economy, VisualTheme::SciFi) => "Квантовый капитал",

            (TechBranch::Defense, VisualTheme::Fantasy) => "Крепостной бастион",
            (TechBranch::Defense, VisualTheme::Military) => "Эшелонированная броня",
            (TechBranch::Defense, VisualTheme::SciFi) => "Крио-матрица щита",

            (TechBranch::Military, VisualTheme::Fantasy) => "Королевская гвардия",
            (TechBranch::Military, VisualTheme::Military) => "Боевой устав",
            (TechBranch::Military, VisualTheme::SciFi) => "Нейро-доктрина боя",

            (TechBranch::Engineering, VisualTheme::Fantasy) => "Осадные мастерские",
            (TechBranch::Engineering, VisualTheme::Military) => "Полевая инженерия",
            (TechBranch::Engineering, VisualTheme::SciFi) => "Нано-фабрикация",

            (TechBranch::Energy, VisualTheme::Fantasy) => "Магия молний и огня",
            (TechBranch::Energy, VisualTheme::Military) => "Высоковольтная сеть",
            (TechBranch::Energy, VisualTheme::SciFi) => "Реактор нулевой точки",

            (TechBranch::Artillery, VisualTheme::Fantasy) => "Осадные требушеты",
            (TechBranch::Artillery, VisualTheme::Military) => "Тяжёлая артиллерия",
            (TechBranch::Artillery, VisualTheme::SciFi) => "Орбитальная баллистика",

            (TechBranch::Recon, VisualTheme::Fantasy) => "Следопыты короны",
            (TechBranch::Recon, VisualTheme::Military) => "Радиоразведка",
            (TechBranch::Recon, VisualTheme::SciFi) => "Гипер-сканеры",

            (TechBranch::Robotics, VisualTheme::Fantasy) => "Часовые автоматоны",
            (TechBranch::Robotics, VisualTheme::Military) => "Автономные турели",
            (TechBranch::Robotics, VisualTheme::SciFi) => "Рой боевых дронов",

            (TechBranch::Aviation, VisualTheme::Fantasy) => "Соколиный налёт",
            (TechBranch::Aviation, VisualTheme::Military) => "Штурмовая авиация",
            (TechBranch::Aviation, VisualTheme::SciFi) => "Орбитальные перехватчики",

            (TechBranch::Special, VisualTheme::Fantasy) => "Печать Судного дня",
            (TechBranch::Special, VisualTheme::Military) => "Проект «Омега»",
            (TechBranch::Special, VisualTheme::SciFi) => "Протокол «Сингулярность»",
        }
    }

    pub fn epoch_desc(self, theme: VisualTheme) -> &'static str {
        match (self, theme) {
            (TechBranch::Economy, VisualTheme::Fantasy) => "Развивает торговые караваны, урожайность мельниц и снижает траты казны.",
            (TechBranch::Economy, VisualTheme::Military) => "Оптимизирует логистику снабжения, агрокомплексы и стоимость инвестиций.",
            (TechBranch::Economy, VisualTheme::SciFi) => "Ускоряет синтез ресурсов на гидрофермах и повышает пассивный поток золота.",

            (TechBranch::Defense, VisualTheme::Fantasy) => "Укрепляет каменные стены Цитадели и открывает ледяные обелиски.",
            (TechBranch::Defense, VisualTheme::Military) => "Наращивает прочность штаба, снижает урон прорыва и открывает ЭМИ-вышки.",
            (TechBranch::Defense, VisualTheme::SciFi) => "Усиливает энергощит Цитадели, крио-замедление и открывает крио-генератор.",

            (TechBranch::Military, VisualTheme::Fantasy) => "Закаляет сталь, ускоряет арбалетчиков и усиливает атакующие отряды.",
            (TechBranch::Military, VisualTheme::Military) => "Повышает калибр огня, темп стрельбы ДОТов и живучесть штурмовых колонн.",
            (TechBranch::Military, VisualTheme::SciFi) => "Повышает выходную мощность лазеров и броню десантных единиц.",

            (TechBranch::Engineering, VisualTheme::Fantasy) => "Сокращает цену возведения башен, усиливает ремонт и расширяет обзор.",
            (TechBranch::Engineering, VisualTheme::Military) => "Удешевляет застройку и улучшение, повышает возврат золота при разборе.",
            (TechBranch::Engineering, VisualTheme::SciFi) => "Модульная сборка снижает цену турелей и увеличивает их радиус наведения.",

            (TechBranch::Energy, VisualTheme::Fantasy) => "Открывает огненные залы и грозовые шпили, ускоряя перезарядку приказов.",
            (TechBranch::Energy, VisualTheme::Military) => "Открывает ракетные и электро-башни, ускоряя перезарядку поддержки.",
            (TechBranch::Energy, VisualTheme::SciFi) => "Открывает плазменные и Тесла-установки, добавляя доп. дуги и заряд навыков.",

            (TechBranch::Artillery, VisualTheme::Fantasy) => "Открывает тяжёлые мортиры, расширяет взрывы и даёт шанс сокруш. крита.",
            (TechBranch::Artillery, VisualTheme::Military) => "Открывает САУ [5], увеличивает радиус фугасов и шанс критического урона.",
            (TechBranch::Artillery, VisualTheme::SciFi) => "Открывает Рельсотрон [5], усиливает сплэш плазмы и критические попадания.",

            (TechBranch::Recon, VisualTheme::Fantasy) => "Находит уязвимости брони, увеличивает добычу золота и грузов снабжения.",
            (TechBranch::Recon, VisualTheme::Military) => "Пробивает тяжёлую броню танков/боссов и увеличивает награду за фраги.",
            (TechBranch::Recon, VisualTheme::SciFi) => "Нейтрализует стелс фантомов, пробивает броню и повышает трофейный доход.",

            (TechBranch::Robotics, VisualTheme::Fantasy) => "Открывает алхимиков [6], призывает автоматоны защиты и ускоряет науку.",
            (TechBranch::Robotics, VisualTheme::Military) => "Открывает хим-миномёт [6], разворачивает дрон-турели и ускоряет исследования.",
            (TechBranch::Robotics, VisualTheme::SciFi) => "Открывает нейро-окислитель [6], запускает автономных дронов и НИОКР.",

            (TechBranch::Aviation, VisualTheme::Fantasy) => "Периодически вызывает соколиные бомбардировки и усиливает Удар с неба.",
            (TechBranch::Aviation, VisualTheme::Military) => "Регулярные авиаудары штурмовиков по передовой волне + усиление артудара.",
            (TechBranch::Aviation, VisualTheme::SciFi) => "Автоматические орбитальные перехватчики накрывают врагов и усиливают Зевс-удар.",

            (TechBranch::Special, VisualTheme::Fantasy) => "Высшая королевская печать: форсаж, мощь башен и доступ к Небесному суду.",
            (TechBranch::Special, VisualTheme::Military) => "Секретная доктрина: импульсы перегрузки, доход и доступ к Ядерному удару.",
            (TechBranch::Special, VisualTheme::SciFi) => "Пик технологий 2077: квантовый форсаж и готовность Орбитального удара.",
        }
    }

    pub fn unlocks_note(self) -> Option<&'static str> {
        match self {
            TechBranch::Defense => Some("Ур.1: башня [2] + апгрейд Ур.2"),
            TechBranch::Energy => Some("Ур.1: башня [3] · Ур.2: башня [4] и Ур.3"),
            TechBranch::Artillery => Some("Ур.1: башня [5] + апгрейд Ур.4"),
            TechBranch::Robotics => Some("Ур.1: башня [6] + макс. Ур.5"),
            TechBranch::Special => Some("Ур.1: открывает Супероружие (300K)"),
            _ => None,
        }
    }

    pub fn effect_lines(self, level: u8) -> Vec<String> {
        let lv = level.clamp(1, Self::MAX_LEVEL) as usize;
        match self {
            TechBranch::Economy => {
                let p = [0, 12, 24, 38][lv];
                let d = [0, 5, 10, 15][lv];
                let inc = [0, 4, 6, 10][lv];
                vec![
                    format!("+{}% к доходу Ферм и пассивному доходу", p),
                    format!("-{}% к цене Ферм и инвестиций [G]", d),
                    format!("+{} золота/тик мгновенно при завершении", inc),
                ]
            }
            TechBranch::Defense => {
                let hp = [0, 8, 10, 14][lv];
                let arm = [0, 12, 22, 32][lv];
                let slow = [0, 15, 30, 45][lv];
                vec![
                    "Ур.1: открывает Крио/Обелиск/ЭМИ [2] и Ур.2 башен".to_string(),
                    format!("+{} макс. HP Цитадели · -{}% урона от прорыва", hp, arm),
                    format!("+{}% к длительности эффектов замедления", slow),
                ]
            }
            TechBranch::Military => {
                let dmg = [0, 12, 24, 40][lv];
                let spd = [0, 8, 16, 25][lv];
                let thp = [0, 12, 25, 40][lv];
                vec![
                    format!("+{}% к урону всех ваших башен", dmg),
                    format!("+{}% к скорострельности всех башен", spd),
                    format!("+{}% к здоровью отправляемых врагам отрядов", thp),
                ]
            }
            TechBranch::Engineering => {
                let disc = [0, 7, 14, 20][lv];
                let ref_pct = [70, 76, 82, 88][lv];
                let rep = [0, 40, 80, 120][lv];
                let rng = [0, 6, 12, 18][lv];
                vec![
                    format!("-{}% к стоимости постройки и улучшения башен", disc),
                    format!("Возврат при продаже: {}% · +{}% к ремонту [H]", ref_pct, rep),
                    format!("+{}% к дальности стрельбы башен", rng),
                ]
            }
            TechBranch::Energy => {
                let cd = [0, 12, 22, 32][lv];
                let chain = [0, 1, 1, 2][lv];
                vec![
                    "Ур.1: башня [3] · Ур.2: Тесла [4] и апгрейд Ур.3".to_string(),
                    format!("-{}% к перезарядке способностей командира", cd),
                    format!("+{} доп. цель(и) цепной молнии Тесла [4]", chain),
                ]
            }
            TechBranch::Artillery => {
                let spl = [0, 18, 35, 55][lv];
                let crit = [0, 10, 20, 30][lv];
                vec![
                    "Ур.1: открывает Рельсотрон/Мортиру/САУ [5] и Ур.4".to_string(),
                    format!("+{}% к радиусу взрывов по площади", spl),
                    format!("{}% шанс критического попадания (1.75x урона)", crit),
                ]
            }
            TechBranch::Recon => {
                let b = [0, 12, 24, 38][lv];
                let ap = [0, 15, 30, 45][lv];
                let dr = [0, 25, 50, 80][lv];
                vec![
                    format!("+{}% к золотой награде за каждого убитого врага", b),
                    format!("Игнорирует {}% брони · ослабляет невидимость", ap),
                    format!("+{}% к ценности ящиков снабжения на карте", dr),
                ]
            }
            TechBranch::Robotics => {
                let iv = ["1.7", "1.15", "0.75"][lv - 1];
                let spd = [0, 15, 30, 45][lv];
                vec![
                    "Ур.1: открывает Био/Алхимика/Хим. [6] и Ур.5 башен".to_string(),
                    format!("Боевой дрон стреляет по врагам каждые {} с", iv),
                    format!("+{}% к скорости изучения всех технологий", spd),
                ]
            }
            TechBranch::Aviation => {
                let iv = ["13.0", "9.5", "6.5"][lv - 1];
                let orb = [0, 25, 50, 80][lv];
                vec![
                    format!("Авто-налёт авиации по площади каждые {} с", iv),
                    format!("+{}% к урону Орбитального удара [Z]", orb),
                ]
            }
            TechBranch::Special => {
                let dmg = [0, 15, 30, 50][lv];
                let inc = [0, 15, 20, 25][lv];
                let pulse = ["16", "13", "10"][lv - 1];
                vec![
                    format!("+{}% к общему урону и +{} дохода/тик при изучении", dmg, inc),
                    format!("Импульс авто-перегрузки башен каждые {} с", pulse),
                    "Открывает стратегический комплекс Супероружия".to_string(),
                ]
            }
        }
    }

    pub fn cost_for_level(self, cur_level: u8, mode: GameMode) -> Option<i32> {
        if cur_level >= Self::MAX_LEVEL {
            return None;
        }
        let base = match self {
            TechBranch::Economy => [140, 360, 820][cur_level as usize],
            TechBranch::Defense => [150, 380, 860][cur_level as usize],
            TechBranch::Military => [160, 400, 900][cur_level as usize],
            TechBranch::Engineering => [220, 520, 1150][cur_level as usize],
            TechBranch::Energy => [260, 620, 1350][cur_level as usize],
            TechBranch::Artillery => [300, 700, 1500][cur_level as usize],
            TechBranch::Recon => [240, 560, 1250][cur_level as usize],
            TechBranch::Robotics => [420, 960, 2100][cur_level as usize],
            TechBranch::Aviation => [480, 1100, 2400][cur_level as usize],
            TechBranch::Special => [750, 1750, 3900][cur_level as usize],
        };
        if mode == GameMode::ChaosRandom {
            Some((((base as f32 * 0.82) / 5.0).round() as i32 * 5).max(60))
        } else {
            Some(base)
        }
    }

    pub fn duration_for_level(self, cur_level: u8) -> Option<f32> {
        if cur_level >= Self::MAX_LEVEL {
            return None;
        }
        let dur = match self {
            TechBranch::Economy | TechBranch::Defense => [15.0, 28.0, 46.0][cur_level as usize],
            TechBranch::Military => [16.0, 30.0, 48.0][cur_level as usize],
            TechBranch::Engineering | TechBranch::Recon => [22.0, 38.0, 62.0][cur_level as usize],
            TechBranch::Energy => [24.0, 42.0, 68.0][cur_level as usize],
            TechBranch::Artillery => [25.0, 44.0, 72.0][cur_level as usize],
            TechBranch::Robotics => [32.0, 56.0, 90.0][cur_level as usize],
            TechBranch::Aviation => [34.0, 60.0, 96.0][cur_level as usize],
            TechBranch::Special => [48.0, 78.0, 125.0][cur_level as usize],
        };
        Some(dur)
    }
}

pub const SUPERWEAPON_UNLOCK_GOLD: i64 = 300_000;
pub const SUPERWEAPON_LAUNCH_COST: i64 = 300_000;
pub const SUPERWEAPON_COOLDOWN: f32 = 90.0;
pub const SUPERWEAPON_WINDUP_SEC: f32 = 4.0;
pub const SUPERWEAPON_PENALTY_SEC: f32 = 35.0;

#[allow(dead_code)]
pub const MAX_ACTIVE_SENT_BOSS: usize = 1;
#[allow(dead_code)]
pub const MAX_ACTIVE_SENT_MINIBOSS: usize = 5;
#[allow(dead_code)]
pub const MAX_ACTIVE_SENT_TOTAL: usize = 10;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActiveSuperweapon {
    pub attacker: PlayerId,
    pub target: Option<PlayerId>,
    pub theme: VisualTheme,
    pub windup_remaining: f32,
    pub total_windup: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActiveTechResearch {
    pub branch: TechBranch,
    pub target_level: u8,
    pub remaining_sec: f32,
    pub total_sec: f32,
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

    #[allow(dead_code)]
    pub fn is_splash(self) -> bool {
        matches!(self, TowerKind::Splash | TowerKind::Slow | TowerKind::Venom)
    }

    pub fn attack_type_summary(self, level: u8, splash_mult: f32, extra_chains: usize) -> (bool, String) {
        let st = self.stats(level);
        if st.splash_radius > 0.0 {
            (true, format!("Да · R {:.1}", st.splash_radius * splash_mult))
        } else if st.chain_targets > 0 {
            (false, format!("Нет (цепь {} ц.)", st.chain_targets as usize + extra_chains))
        } else {
            (false, "Нет (1 цель)".to_string())
        }
    }

    pub fn stats(self, level: u8) -> TowerStats {
        let lvl = level.clamp(1, Self::MAX_LEVEL);
        match (self, lvl) {
            (TowerKind::Rapid, 1) => TowerStats {
                range: 2.75,
                fire_interval: 0.38,
                damage: 20.0,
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
                fire_interval: 0.36,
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
                fire_interval: 0.30,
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
                fire_interval: 0.24,
                damage: 95.0,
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
                fire_interval: 0.19,
                damage: 170.0,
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
                fire_interval: 1.30,
                damage: 42.0,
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
                fire_interval: 1.15,
                damage: 72.0,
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
                fire_interval: 1.02,
                damage: 128.0,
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
                fire_interval: 0.88,
                damage: 230.0,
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
                fire_interval: 0.76,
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
                fire_interval: 0.92,
                damage: 16.0,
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
                fire_interval: 0.82,
                damage: 28.0,
                splash_radius: 1.05,
                slow_factor: 0.45,
                slow_duration: 2.7,
                armor_pierce: true,
                chain_targets: 0,
                poison_dps: 0.0,
                armor_shred: 0.0,
            },
            (TowerKind::Slow, 3) => TowerStats {
                range: 2.95,
                fire_interval: 0.72,
                damage: 52.0,
                splash_radius: 1.25,
                slow_factor: 0.54,
                slow_duration: 3.2,
                armor_pierce: true,
                chain_targets: 0,
                poison_dps: 0.0,
                armor_shred: 0.0,
            },
            (TowerKind::Slow, 4) => TowerStats {
                range: 3.20,
                fire_interval: 0.64,
                damage: 94.0,
                splash_radius: 1.45,
                slow_factor: 0.62,
                slow_duration: 3.6,
                armor_pierce: true,
                chain_targets: 0,
                poison_dps: 0.0,
                armor_shred: 0.0,
            },
            (TowerKind::Slow, _) => TowerStats {
                range: 3.50,
                fire_interval: 0.56,
                damage: 175.0,
                splash_radius: 1.65,
                slow_factor: 0.68,
                slow_duration: 4.0,
                armor_pierce: true,
                chain_targets: 0,
                poison_dps: 0.0,
                armor_shred: 0.0,
            },

            (TowerKind::Tesla, 1) => TowerStats {
                range: 2.85,
                fire_interval: 0.90,
                damage: 36.0,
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
                fire_interval: 0.80,
                damage: 62.0,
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
                fire_interval: 0.70,
                damage: 112.0,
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
                fire_interval: 0.62,
                damage: 198.0,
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
                fire_interval: 0.54,
                damage: 350.0,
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
                fire_interval: 1.75,
                damage: 88.0,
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
                fire_interval: 1.50,
                damage: 158.0,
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
                fire_interval: 1.28,
                damage: 290.0,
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
                fire_interval: 1.06,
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
                fire_interval: 0.86,
                damage: 990.0,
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
                fire_interval: 1.10,
                damage: 32.0,
                splash_radius: 1.05,
                slow_factor: 0.0,
                slow_duration: 0.0,
                armor_pierce: true,
                chain_targets: 0,
                poison_dps: 22.0,
                armor_shred: 0.25,
            },
            (TowerKind::Venom, 2) => TowerStats {
                range: 3.20,
                fire_interval: 1.00,
                damage: 55.0,
                splash_radius: 1.15,
                slow_factor: 0.0,
                slow_duration: 0.0,
                armor_pierce: true,
                chain_targets: 0,
                poison_dps: 38.0,
                armor_shred: 0.30,
            },
            (TowerKind::Venom, 3) => TowerStats {
                range: 3.45,
                fire_interval: 0.90,
                damage: 98.0,
                splash_radius: 1.28,
                slow_factor: 0.0,
                slow_duration: 0.0,
                armor_pierce: true,
                chain_targets: 0,
                poison_dps: 68.0,
                armor_shred: 0.36,
            },
            (TowerKind::Venom, 4) => TowerStats {
                range: 3.65,
                fire_interval: 0.82,
                damage: 176.0,
                splash_radius: 1.40,
                slow_factor: 0.0,
                slow_duration: 0.0,
                armor_pierce: true,
                chain_targets: 0,
                poison_dps: 125.0,
                armor_shred: 0.43,
            },
            (TowerKind::Venom, _) => TowerStats {
                range: 3.90,
                fire_interval: 0.74,
                damage: 320.0,
                splash_radius: 1.55,
                slow_factor: 0.0,
                slow_duration: 0.0,
                armor_pierce: true,
                chain_targets: 0,
                poison_dps: 220.0,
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

/// Hardcore exponential wave scaling: +11.5% HP/wave + 16% /5 waves + 35% /10 waves.
pub fn wave_hp_multiplier(wave: u32, intense: bool) -> f32 {
    let w = wave.max(1);
    let m = 1.115_f64.powf((w - 1) as f64)
        * 1.16_f64.powf((w / 5) as f64)
        * 1.35_f64.powf((w / 10) as f64)
        * if intense { 1.14 } else { 1.0 };
    m as f32
}

/// Colossal Overlord Mega-Boss HP: 10,000 HP on Wave 10, 50,000 HP on Wave 20, x5 every 10 waves.
pub fn overlord_hp_for_wave(wave: u32) -> f32 {
    if wave <= 10 {
        let t = (wave.max(1) as f32) / 10.0;
        (2_000.0 + 8_000.0 * t * t).round()
    } else {
        (10_000.0 * 5.0_f32.powf((wave as f32 - 10.0) / 10.0)).round()
    }
}

pub fn wave_armor_bonus(wave: u32) -> f32 {
    ((wave.saturating_sub(2) as f32) * 0.75).min(55.0)
}

pub fn wave_speed_multiplier(wave: u32) -> f32 {
    1.0 + ((wave.saturating_sub(1) as f32) * 0.012).min(0.68)
}

/// Diminishing kill gold scaling (caps at 1.75x base bounty) so economy & strategic upgrades remain tight.
pub fn wave_reward_multiplier(wave: u32) -> f32 {
    1.0 + ((wave.saturating_sub(1) as f32) * 0.018).min(0.75)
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
    Overlord,
}

impl UnitKind {
    pub const ALL: [UnitKind; 9] = [
        UnitKind::Scout,
        UnitKind::Soldier,
        UnitKind::Swarm,
        UnitKind::Runner,
        UnitKind::Tank,
        UnitKind::Healer,
        UnitKind::Specter,
        UnitKind::Boss,
        UnitKind::Overlord,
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
            UnitKind::Overlord => 8,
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
            UnitKind::Overlord => "V",
        }
    }

    pub fn send_cost(self) -> i32 {
        match self {
            UnitKind::Scout => 40,
            UnitKind::Soldier => 80,
            UnitKind::Swarm => 145,
            UnitKind::Runner => 220,
            UnitKind::Tank => 300,
            UnitKind::Healer => 480,
            UnitKind::Specter => 800,
            UnitKind::Boss => 2_000,
            UnitKind::Overlord => 8_500,
        }
    }

    pub fn dynamic_send_cost(self, wave: u32) -> i32 {
        let w = wave.max(1);
        let mult = 1.0 + ((w - 1) as f32) * 0.055 + ((w / 5) as f32) * 0.14;
        let raw = (self.send_cost() as f32) * mult;
        (((raw / 5.0).round() as i32) * 5).max(self.send_cost())
    }

    /// Tactical raid bounty earned ONLY if the sent unit breaches an opponent's Citadel (~35% of send cost, net negative to prevent collusion).
    pub fn breach_bounty(self, wave: u32) -> i32 {
        (((self.dynamic_send_cost(wave) as f32) * 0.35).round() as i32).max(5)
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
                max_hp: 60.0,
                speed: 1.85,
                armor: 0.0,
                kill_reward: 10,
                base_damage: 1,
                citadel_damage: 45,
                melee_dps: 16.0,
                radius: 0.22,
            },
            UnitKind::Soldier => UnitStats {
                max_hp: 130.0,
                speed: 1.28,
                armor: 2.0,
                kill_reward: 15,
                base_damage: 1,
                citadel_damage: 85,
                melee_dps: 28.0,
                radius: 0.26,
            },
            UnitKind::Swarm => UnitStats {
                max_hp: 52.0,
                speed: 1.70,
                armor: 0.0,
                kill_reward: 7,
                base_damage: 1,
                citadel_damage: 36,
                melee_dps: 16.0,
                radius: 0.18,
            },
            UnitKind::Runner => UnitStats {
                max_hp: 98.0,
                speed: 2.48,
                armor: 1.0,
                kill_reward: 18,
                base_damage: 1,
                citadel_damage: 70,
                melee_dps: 24.0,
                radius: 0.22,
            },
            UnitKind::Tank => UnitStats {
                max_hp: 310.0,
                speed: 0.88,
                armor: 7.0,
                kill_reward: 26,
                base_damage: 2,
                citadel_damage: 155,
                melee_dps: 44.0,
                radius: 0.33,
            },
            UnitKind::Healer => UnitStats {
                max_hp: 200.0,
                speed: 1.18,
                armor: 3.0,
                kill_reward: 30,
                base_damage: 2,
                citadel_damage: 115,
                melee_dps: 22.0,
                radius: 0.27,
            },
            UnitKind::Specter => UnitStats {
                max_hp: 250.0,
                speed: 1.50,
                armor: 8.0,
                kill_reward: 38,
                base_damage: 2,
                citadel_damage: 165,
                melee_dps: 36.0,
                radius: 0.27,
            },
            UnitKind::Boss => UnitStats {
                max_hp: 920.0,
                speed: 0.68,
                armor: 12.0,
                kill_reward: 75,
                base_damage: 5,
                citadel_damage: 340,
                melee_dps: 85.0,
                radius: 0.41,
            },
            UnitKind::Overlord => UnitStats {
                max_hp: 10_000.0,
                speed: 0.54,
                armor: 18.0,
                kill_reward: 240,
                base_damage: 10,
                citadel_damage: 850,
                melee_dps: 150.0,
                radius: 0.48,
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
pub struct Farm {
    pub id: u32,
    pub owner: PlayerId,
    pub level: u8,
    pub x: f32,
    pub y: f32,
    pub invested_gold: i32,
    #[serde(default)]
    pub harvest_timer: f32,
    #[serde(default)]
    pub total_generated: i64,
}

impl Farm {
    pub const MAX_LEVEL: u8 = 5;

    pub fn build_cost() -> i32 {
        200
    }

    pub fn upgrade_cost(current_level: u8) -> Option<i32> {
        match current_level {
            1 => Some(500),
            2 => Some(750),
            3 => Some(1250),
            4 => Some(2000),
            _ => None,
        }
    }

    /// Base harvest gold every `FARM_INCOME_INTERVAL` seconds (Lv I = +75, scaled smoothly).
    pub fn base_income(level: u8) -> i32 {
        match level.clamp(1, Self::MAX_LEVEL) {
            1 => 75,
            2 => 195,
            3 => 390,
            4 => 720,
            _ => 1250,
        }
    }

    pub fn roman_level(level: u8) -> &'static str {
        match level {
            1 => "I",
            2 => "II",
            3 => "III",
            4 => "IV",
            5 => "V",
            _ => "?",
        }
    }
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
    SuperweaponImpact {
        x: f32,
        y: f32,
        radius: f32,
        arena: PlayerId,
        theme: VisualTheme,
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
    pub gold: i64,
    pub income: i64,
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
    /// Infinite stacking damage research level (+12% multiplicative tower damage per level).
    #[serde(default)]
    pub infinite_damage_level: u32,
    /// Levels (0..=3) across the 10-branch Epoch Tech Tree.
    #[serde(default)]
    pub branch_levels: [u8; 10],
    /// 127-node Constellation Research Web unlocked flags (node 0 Core always unlocked).
    #[serde(default)]
    pub constellation_unlocked: Vec<bool>,
    /// Currently researching branch with active countdown timer.
    #[serde(default)]
    pub active_tech: Option<ActiveTechResearch>,
    #[serde(default)]
    pub drone_timer: f32,
    #[serde(default)]
    pub aviation_timer: f32,
    #[serde(default)]
    pub special_pulse_timer: f32,
    #[serde(default)]
    pub superweapon_cd: f32,
    #[serde(default)]
    pub econ_penalty_timer: f32,
    #[serde(default)]
    pub superweapon_uses: u32,
    #[serde(default)]
    pub is_bot: bool,
    #[serde(default)]
    pub disconnected: bool,
    /// Purely visual 2077 Sci-Fi cosmetic skin (strictly 0 gameplay stat impact).
    #[serde(default)]
    pub skin: SkinId,
}

impl PlayerState {
    pub fn has_skill_node(&self, id: usize) -> bool {
        id == 0
            || self
                .constellation_unlocked
                .get(id)
                .copied()
                .unwrap_or(false)
    }

    pub fn unlocked_skill_count(&self) -> usize {
        (0..NUM_SKILL_NODES)
            .filter(|&i| self.has_skill_node(i))
            .count()
    }

    pub fn skill_summary(&self) -> SkillSummary {
        compute_skill_summary(&self.constellation_unlocked)
    }

    pub fn can_unlock_skill_node(&self, id: usize) -> bool {
        let graph = skill_graph();
        if id == 0 || id >= graph.nodes.len() || self.has_skill_node(id) {
            return false;
        }
        graph.adj[id]
            .iter()
            .any(|&nb| self.has_skill_node(nb as usize))
    }

    pub fn skill_node_cost(&self, id: usize, mode: GameMode) -> Option<i64> {
        let node = skill_graph().nodes.get(id)?;
        if id == 0 {
            return None;
        }
        let base = node.cost as f64;
        let mode_mult = if mode == GameMode::ChaosRandom { 0.82 } else { 1.0 };
        let unlocked = self.unlocked_skill_count().saturating_sub(1) as f64;
        let inc_mult = 1.0 + unlocked * 0.085 + unlocked * unlocked * 0.002;
        let scaled = (((base * mode_mult * inc_mult) / 5.0).round() as i64 * 5).max(30);
        Some(scaled)
    }

    /// Incrementally scaled cost for starting the next level of an Epoch Tech Branch.
    pub fn effective_branch_cost(&self, branch: TechBranch, mode: GameMode) -> Option<i32> {
        let base = branch.cost_for_level(self.branch_level(branch), mode)?;
        let prev = self.total_branch_levels() as f64;
        let inc_mult = 1.0 + prev * 0.14 + prev * prev * 0.004;
        let raw = (base as f64) * inc_mult;
        Some((((raw / 10.0).round() as i32) * 10).max(base))
    }

    /// Incrementally scaled effective duration (seconds) for starting an Epoch Tech Branch.
    pub fn effective_branch_duration(&self, branch: TechBranch) -> Option<f32> {
        let base_dur = branch.duration_for_level(self.branch_level(branch))?;
        let prev = self.total_branch_levels() as f32;
        let inc_mult = 1.0 + prev * 0.09;
        Some((base_dur * inc_mult) / self.research_speed_mult().max(0.25))
    }

    pub fn max_towers_limit(&self, mode: GameMode) -> usize {
        if mode == GameMode::Sandbox {
            64
        } else {
            MAX_TOWERS_PER_PLAYER + self.skill_summary().extra_tower_limit
        }
    }

    pub fn max_farms_limit(&self, mode: GameMode) -> usize {
        if mode == GameMode::Sandbox {
            20
        } else {
            MAX_FARMS_PER_PLAYER + self.skill_summary().extra_farm_limit
        }
    }

    pub fn branch_level(&self, branch: TechBranch) -> u8 {
        self.branch_levels[branch.index()].min(TechBranch::MAX_LEVEL)
    }

    pub fn total_branch_levels(&self) -> u32 {
        self.branch_levels.iter().map(|&v| v.min(3) as u32).sum()
    }

    pub fn can_start_branch(&self, branch: TechBranch) -> bool {
        if self.active_tech.is_some() || self.branch_level(branch) >= TechBranch::MAX_LEVEL {
            return false;
        }
        branch.prereqs().iter().all(|&req| self.branch_level(req) >= 1)
    }

    pub fn research_speed_mult(&self) -> f32 {
        1.0 + [0.0, 0.15, 0.30, 0.45][self.branch_level(TechBranch::Robotics) as usize]
            + self.skill_summary().research_speed_pct / 100.0
    }

    pub fn tower_cost_mult(&self) -> f32 {
        let disc = [0.0, 0.07, 0.14, 0.20][self.branch_level(TechBranch::Engineering) as usize]
            + self.skill_summary().tower_discount_pct / 100.0;
        (1.0 - disc).clamp(0.45, 1.0)
    }

    pub fn econ_cost_mult(&self) -> f32 {
        let disc = [0.0, 0.05, 0.10, 0.15][self.branch_level(TechBranch::Economy) as usize]
            + self.skill_summary().farm_discount_pct / 100.0;
        (1.0 - disc).clamp(0.45, 1.0)
    }

    pub fn effective_tower_cost(&self, base_cost: i32) -> i32 {
        ((base_cost as f32 * self.tower_cost_mult()).round() as i32).max(15)
    }

    pub fn effective_econ_cost(&self, base_cost: i32) -> i32 {
        ((base_cost as f32 * self.econ_cost_mult()).round() as i32).max(20)
    }

    pub fn sell_refund_pct(&self) -> i32 {
        ([70, 76, 82, 88][self.branch_level(TechBranch::Engineering) as usize]
            + self.skill_summary().sell_refund_bonus_pct)
            .min(95)
    }

    pub fn crit_chance(&self) -> f32 {
        ([0.0, 0.10, 0.20, 0.30][self.branch_level(TechBranch::Artillery) as usize]
            + self.skill_summary().crit_chance_pct / 100.0)
            .min(0.85)
    }

    pub fn crit_damage_mult(&self) -> f32 {
        1.75 + self.skill_summary().crit_mult_bonus
    }

    pub fn boss_damage_mult(&self) -> f32 {
        1.0 + self.skill_summary().boss_damage_pct / 100.0
    }

    pub fn splash_radius_mult(&self) -> f32 {
        [1.0, 1.18, 1.35, 1.55][self.branch_level(TechBranch::Artillery) as usize]
            + self.skill_summary().splash_radius_pct / 100.0
    }

    pub fn bounty_mult(&self) -> f32 {
        [1.0, 1.12, 1.24, 1.38][self.branch_level(TechBranch::Recon) as usize]
            + self.skill_summary().kill_bounty_pct / 100.0
    }

    pub fn double_gold_chance(&self) -> f32 {
        (self.skill_summary().double_gold_chance_pct / 100.0).min(0.60)
    }

    pub fn armor_pierce_pct(&self) -> f32 {
        ([0.0, 0.15, 0.30, 0.45][self.branch_level(TechBranch::Recon) as usize]
            + self.skill_summary().armor_pierce_pct / 100.0)
            .min(0.95)
    }

    pub fn drop_bonus_mult(&self) -> f32 {
        [1.0, 1.25, 1.50, 1.80][self.branch_level(TechBranch::Recon) as usize]
            + self.skill_summary().drop_value_pct / 100.0
    }

    pub fn citadel_armor_reduction(&self) -> f32 {
        ([0.0, 0.12, 0.22, 0.32][self.branch_level(TechBranch::Defense) as usize]
            + self.skill_summary().breach_armor_pct / 100.0)
            .min(0.75)
    }

    pub fn passive_income_mult(&self) -> f32 {
        let base = [1.0, 1.12, 1.24, 1.38][self.branch_level(TechBranch::Economy) as usize]
            + self.skill_summary().income_pct / 100.0;
        if self.econ_penalty_timer > 0.0 {
            base * 0.40
        } else {
            base
        }
    }

    pub fn effective_base_income(&self) -> i64 {
        self.income + self.skill_summary().flat_income as i64
    }

    pub fn effective_income_rate(&self) -> i64 {
        ((self.effective_base_income() as f64) * (self.passive_income_mult() as f64)).round() as i64
    }

    pub fn repair_bonus_mult(&self) -> f32 {
        [1.0, 1.40, 1.80, 2.20][self.branch_level(TechBranch::Engineering) as usize]
    }

    pub fn cryo_duration_mult(&self) -> f32 {
        1.0 + (self.bonus_level(1) as f32) * 0.10
            + [0.0, 0.15, 0.30, 0.45][self.branch_level(TechBranch::Defense) as usize]
            + self.skill_summary().slow_power_pct / 100.0
    }

    pub fn sent_hp_mult(&self) -> f32 {
        [1.0, 1.12, 1.25, 1.40][self.branch_level(TechBranch::Military) as usize]
            + self.skill_summary().sent_hp_pct / 100.0
    }

    pub fn sent_speed_mult(&self) -> f32 {
        1.0 + self.skill_summary().sent_speed_pct / 100.0
    }

    pub fn extra_tesla_bounces(&self) -> usize {
        [0, 1, 1, 2][self.branch_level(TechBranch::Energy) as usize]
            + self.skill_summary().extra_tesla_bounces as usize
    }

    pub fn aviation_strike_mult(&self) -> f32 {
        [1.0, 1.25, 1.50, 1.80][self.branch_level(TechBranch::Aviation) as usize]
            + self.skill_summary().drone_power_pct / 100.0
            + self.skill_summary().ability_power_pct / 100.0
    }

    pub fn drone_damage_mult(&self) -> f32 {
        1.0 + self.skill_summary().drone_power_pct / 100.0
    }

    pub fn extra_drone_salvo(&self) -> u8 {
        self.skill_summary().extra_drone_salvo
    }

    pub fn ability_power_mult(&self) -> f32 {
        1.0 + self.skill_summary().ability_power_pct / 100.0
    }

    pub fn wave_hp_regen(&self) -> i32 {
        self.skill_summary().wave_hp_regen
    }

    pub fn superweapon_launch_cost(&self) -> i64 {
        let disc = (self.skill_summary().superweapon_discount_pct / 100.0).clamp(0.0, 0.60);
        ((SUPERWEAPON_LAUNCH_COST as f64 * (1.0 - disc as f64)).round() as i64).max(120_000)
    }

    pub fn infinite_damage_cost(level: u32, mode: GameMode) -> i64 {
        let base = 220.0_f64;
        let mode_mult = if mode == GameMode::ChaosRandom { 0.85 } else { 1.0 };
        let exp = 1.38_f64.powi(level.min(90) as i32);
        let extra = if level > 90 {
            1.38_f64.powi((level - 90).min(40) as i32)
        } else {
            1.0
        };
        let raw = (base * mode_mult * exp * extra).min(1.0e15);
        (((raw / 10.0).round() as i64) * 10).max(200)
    }

    pub fn infinite_damage_mult(&self) -> f32 {
        1.12_f32.powi(self.infinite_damage_level.min(200) as i32)
    }

    pub fn superweapon_unlocked(&self) -> bool {
        self.gold >= SUPERWEAPON_UNLOCK_GOLD
    }

    pub fn has_tech(&self, tier: u8) -> bool {
        if !(1..=6).contains(&tier) {
            return false;
        }
        let idx = (tier - 1) as usize;
        let branch_sync = match tier {
            1 => self.branch_level(TechBranch::Defense) >= 1,
            2 => self.branch_level(TechBranch::Energy) >= 1,
            3 => self.branch_level(TechBranch::Energy) >= 2,
            4 => self.branch_level(TechBranch::Artillery) >= 1,
            5 => self.branch_level(TechBranch::Robotics) >= 1,
            6 => self.branch_level(TechBranch::Special) >= 1,
            _ => false,
        };
        self.unlocked_techs[idx]
            || branch_sync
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
        if self.has_tech(5) || self.research_tier >= 5 || self.branch_level(TechBranch::Robotics) >= 1 {
            5
        } else if self.has_tech(4) || self.research_tier >= 4 || self.branch_level(TechBranch::Artillery) >= 1 {
            4
        } else if self.has_tech(3) || self.research_tier >= 3 || self.branch_level(TechBranch::Energy) >= 2 {
            3
        } else if self.has_tech(1) || self.research_tier >= 1 || self.branch_level(TechBranch::Defense) >= 1 {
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

    /// Combines core Plasma/Overlord multipliers, orange branch bonuses (+10%..+30%),
    /// Military (+12/24/40%), Special (+15/30/50%), and Constellation passive bonuses.
    pub fn effective_tower_damage_mult(&self, kind: TowerKind) -> f32 {
        let mut mult = 1.0;
        if self.has_tech(2) {
            mult += 0.10;
        }
        if self.has_tech(6) {
            mult += 0.18;
        }
        mult += [0.0, 0.12, 0.24, 0.40][self.branch_level(TechBranch::Military) as usize];
        mult += [0.0, 0.15, 0.30, 0.50][self.branch_level(TechBranch::Special) as usize];
        let branch_lv = match kind {
            TowerKind::Rapid => 0,
            TowerKind::Slow => self.bonus_level(1),
            TowerKind::Splash => self.bonus_level(2),
            TowerKind::Tesla => self.bonus_level(3),
            TowerKind::Sniper => self.bonus_level(4),
            TowerKind::Venom => self.bonus_level(5),
        };
        let doctrine_lv = self.bonus_level(6);
        let base_mult = mult
            + (branch_lv as f32) * 0.10
            + (doctrine_lv as f32) * 0.10
            + self.skill_summary().tower_damage_pct / 100.0;
        base_mult * self.infinite_damage_mult()
    }

    /// Effective gold per harvest cycle for a Farm of `farm_level` (Citadel [G] + Economy + Constellation synergy).
    pub fn effective_farm_income(&self, farm_level: u8) -> i64 {
        let base = Farm::base_income(farm_level) as f64;
        let econ_mult = 1.0 + (self.econ_level.min(7) as f64) * 0.05;
        let farm_skill = 1.0 + self.skill_summary().farm_income_pct as f64 / 100.0;
        (base * econ_mult * (self.passive_income_mult() as f64) * farm_skill).round() as i64
    }

    pub fn effective_speed_mult(&self) -> f32 {
        1.0 + (if self.has_tech(3) { 0.08 } else { 0.0 })
            + (if self.has_tech(6) { 0.18 } else { 0.0 })
            + [0.0, 0.08, 0.16, 0.25][self.branch_level(TechBranch::Military) as usize]
            + self.skill_summary().tower_speed_pct / 100.0
    }

    pub fn effective_range_mult(&self) -> f32 {
        1.0 + (if self.has_tech(4) { 0.10 } else { 0.0 })
            + (if self.has_tech(6) { 0.06 } else { 0.0 })
            + [0.0, 0.06, 0.12, 0.18][self.branch_level(TechBranch::Engineering) as usize]
            + self.skill_summary().tower_range_pct / 100.0
    }

    pub fn effective_cd_mult(&self, mode: GameMode) -> f32 {
        let mut base = if mode == GameMode::ChaosRandom { 0.65 } else { 1.0 };
        if self.has_tech(6) {
            base *= 0.80;
        }
        let skill_cd = (1.0 - self.skill_summary().ability_cd_pct / 100.0).clamp(0.45, 1.0);
        base * [1.0, 0.88, 0.78, 0.68][self.branch_level(TechBranch::Energy) as usize] * skill_cd
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum MatchTimeLimit {
    #[default]
    None,
    Minutes10,
    Minutes15,
    Minutes20,
}

impl MatchTimeLimit {
    pub const ALL: [MatchTimeLimit; 4] = [
        MatchTimeLimit::None,
        MatchTimeLimit::Minutes10,
        MatchTimeLimit::Minutes15,
        MatchTimeLimit::Minutes20,
    ];

    pub fn default_for_mode(mode: GameMode) -> Self {
        match mode {
            GameMode::TugOfWar => MatchTimeLimit::Minutes15,
            _ => MatchTimeLimit::None,
        }
    }

    pub fn seconds(self) -> Option<f32> {
        match self {
            MatchTimeLimit::None => None,
            MatchTimeLimit::Minutes10 => Some(600.0),
            MatchTimeLimit::Minutes15 => Some(900.0),
            MatchTimeLimit::Minutes20 => Some(1200.0),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            MatchTimeLimit::None => "Без лимита",
            MatchTimeLimit::Minutes10 => "10 минут",
            MatchTimeLimit::Minutes15 => "15 минут",
            MatchTimeLimit::Minutes20 => "20 минут",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            MatchTimeLimit::None => "Нет",
            MatchTimeLimit::Minutes10 => "10 мин",
            MatchTimeLimit::Minutes15 => "15 мин",
            MatchTimeLimit::Minutes20 => "20 мин",
        }
    }

    pub fn next(self) -> Self {
        let idx = Self::ALL.iter().position(|&v| v == self).unwrap_or(0);
        Self::ALL[(idx + 1) % Self::ALL.len()]
    }

    pub fn prev(self) -> Self {
        let idx = Self::ALL.iter().position(|&v| v == self).unwrap_or(0);
        Self::ALL[(idx + Self::ALL.len() - 1) % Self::ALL.len()]
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TugSiegeStatus {
    pub phase: u8,
    pub label: &'static str,
    pub wave_interval: f32,
    pub wave_hp_mult: f32,
    pub wave_speed_mult: f32,
    pub breach_mult: f32,
    pub heal_mult: f32,
}

pub fn tug_siege_status(elapsed: f32, time_limit: MatchTimeLimit) -> TugSiegeStatus {
    let ref_secs = time_limit.seconds().unwrap_or(900.0);
    let scale = (ref_secs / 900.0).clamp(0.65, 1.35);
    let t1 = 270.0 * scale;
    let t2 = 480.0 * scale;
    let t3 = 720.0 * scale;
    let t4 = match time_limit.seconds() {
        Some(lim) => (lim - 60.0).max(t3 + 30.0),
        None => 960.0,
    };

    if elapsed < t1 {
        TugSiegeStatus {
            phase: 0,
            label: "Развёртывание",
            wave_interval: 16.0,
            wave_hp_mult: 1.0,
            wave_speed_mult: 1.0,
            breach_mult: 1.0,
            heal_mult: 1.0,
        }
    } else if elapsed < t2 {
        TugSiegeStatus {
            phase: 1,
            label: "Натиск",
            wave_interval: 14.5,
            wave_hp_mult: 1.10,
            wave_speed_mult: 1.04,
            breach_mult: 1.25,
            heal_mult: 0.85,
        }
    } else if elapsed < t3 {
        TugSiegeStatus {
            phase: 2,
            label: "Изматывание",
            wave_interval: 13.0,
            wave_hp_mult: 1.22,
            wave_speed_mult: 1.09,
            breach_mult: 1.60,
            heal_mult: 0.50,
        }
    } else if elapsed < t4 {
        TugSiegeStatus {
            phase: 3,
            label: "Осада цитаделей",
            wave_interval: 11.5,
            wave_hp_mult: 1.38,
            wave_speed_mult: 1.15,
            breach_mult: 2.10,
            heal_mult: 0.20,
        }
    } else {
        TugSiegeStatus {
            phase: 4,
            label: "Решающий штурм",
            wave_interval: 10.0,
            wave_hp_mult: 1.60,
            wave_speed_mult: 1.22,
            breach_mult: 2.75,
            heal_mult: 0.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MatchConfig {
    pub mode: GameMode,
    pub theme: VisualTheme,
    #[serde(default)]
    pub layout: MapLayout,
    #[serde(default)]
    pub biome: BiomeKind,
    pub player_names: Vec<String>,
    pub starting_gold: i32,
    pub starting_hp: i32,
    #[serde(default)]
    pub time_limit: MatchTimeLimit,
    #[serde(default)]
    pub player_skins: Vec<SkinId>,
}

impl Default for MatchConfig {
    fn default() -> Self {
        Self {
            mode: GameMode::PvpSend,
            theme: VisualTheme::SciFi,
            layout: MapLayout::Snake,
            biome: BiomeKind::Metropolis,
            player_names: vec!["Игрок 1".to_string(), "Игрок 2".to_string()],
            starting_gold: 260,
            starting_hp: 20,
            time_limit: MatchTimeLimit::None,
            player_skins: Vec::new(),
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
    UpgradeInfiniteDamage,
    StartTechBranch(TechBranch),
    UnlockSkillNode(u16),
    BuildFarm {
        x: f32,
        y: f32,
    },
    UpgradeFarm {
        farm_id: u32,
    },
    SellFarm {
        farm_id: u32,
    },
    TransferGold {
        target: PlayerId,
        amount: i64,
    },
    LaunchSuperweapon {
        target: Option<PlayerId>,
    },
    Sandbox(SandboxCmd),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SandboxTileProp {
    Obstacle,
    GrassTile,
    SandTile,
    SnowTile,
    MetalTile,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SandboxObstacle {
    pub id: u32,
    pub x: f32,
    pub y: f32,
    pub kind: SandboxTileProp,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SandboxState {
    pub infinite_gold: bool,
    pub free_instant_build: bool,
    pub wave_freeze: bool,
    pub cols: usize,
    pub rows: usize,
    pub custom_waypoints: Vec<(f32, f32)>,
    pub extra_portals: Vec<(f32, f32)>,
    pub obstacles: Vec<SandboxObstacle>,
    pub bot_enabled: bool,
    pub bot_difficulty: BotDifficulty,
}

impl Default for SandboxState {
    fn default() -> Self {
        Self {
            infinite_gold: true,
            free_instant_build: true,
            wave_freeze: true,
            cols: 20,
            rows: 20,
            custom_waypoints: Vec::new(),
            extra_portals: Vec::new(),
            obstacles: Vec::new(),
            bot_enabled: false,
            bot_difficulty: BotDifficulty::Medium,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SandboxScenario {
    pub name: String,
    pub theme: VisualTheme,
    pub biome: BiomeKind,
    pub layout: MapLayout,
    pub sandbox: SandboxState,
    pub towers: Vec<Tower>,
    pub farms: Vec<Farm>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum SandboxCmd {
    SetInfiniteGold(bool),
    SetFreeInstantBuild(bool),
    SetWaveFreeze(bool),
    UnlockAllTech,
    UpgradeAllTowersMax,
    ResizeGrid { cols: usize, rows: usize },
    PaintTile { x: f32, y: f32, kind: SandboxTileProp },
    RemoveTileAt { x: f32, y: f32 },
    ClearObstacles,
    SpawnUnitAt { kind: UnitKind, x: f32, y: f32, target: PlayerId },
    SpawnWave(u32),
    AddWaypoint { x: f32, y: f32 },
    PopWaypoint,
    ResetWaypoints,
    AddExtraPortal { x: f32, y: f32 },
    ClearExtraPortals,
    SetTheme(VisualTheme),
    SetBiome(BiomeKind),
    SetBot { enabled: bool, difficulty: BotDifficulty },
    ClearEntities,
    HealCitadel,
    LoadScenario(SandboxScenario),
    SpawnUpgradeShowcase,
    SpawnUpgradeShowcaseTheme(VisualTheme),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SimSnapshot {
    pub mode: GameMode,
    pub theme: VisualTheme,
    #[serde(default)]
    pub layout: MapLayout,
    #[serde(default)]
    pub biome: BiomeKind,
    #[serde(default)]
    pub time_limit: MatchTimeLimit,
    pub elapsed: f32,
    pub wave: u32,
    pub wave_timer: f32,
    pub income_timer: f32,
    pub chaos_event: ChaosEvent,
    pub players: Vec<PlayerState>,
    pub towers: Vec<Tower>,
    #[serde(default)]
    pub farms: Vec<Farm>,
    pub units: Vec<EnemyUnit>,
    pub projectiles: Vec<Projectile>,
    pub effects: Vec<VisualEffect>,
    pub floating_texts: Vec<FloatingText>,
    #[serde(default)]
    pub supply_drops: Vec<SupplyDrop>,
    #[serde(default)]
    pub active_superweapons: Vec<ActiveSuperweapon>,
    #[serde(default)]
    pub sandbox: Option<SandboxState>,
    pub winner: Option<PlayerId>,
    pub paused_by: Option<String>,
    #[serde(default)]
    pub paused_players: Vec<PlayerId>,
    #[serde(default)]
    pub pending_sent_counts: [[u16; 3]; MAX_PLAYERS],
    pub tick: u64,
}

impl SimSnapshot {
    /// Returns `(total_sent, miniboss_sent, boss_sent)` currently alive on battlefield or queued to spawn.
    pub fn active_sent_counts(&self, player: PlayerId) -> (usize, usize, usize) {
        let mut total = 0usize;
        let mut mini = 0usize;
        let mut boss = 0usize;
        for u in &self.units {
            if u.sent_by == Some(player) && u.hp > 0.0 {
                total += 1;
                if u.kind == UnitKind::Boss {
                    mini += 1;
                } else if u.kind == UnitKind::Overlord {
                    boss += 1;
                }
            }
        }
        let p = self.pending_sent_counts.get(player.index()).copied().unwrap_or([0; 3]);
        (total + p[0] as usize, mini + p[1] as usize, boss + p[2] as usize)
    }

    /// Spawn limits removed — players are free to send any unit stack their economy affords.
    #[allow(dead_code)]
    pub fn can_send_within_limit(&self, _player: PlayerId, _kind: UnitKind) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skill_tree::{
        compute_skill_summary, initial_constellation_vec, shortest_path_to_node, skill_graph,
        NUM_SKILL_NODES,
    };

    #[test]
    fn test_compact_number_formatting_scales() {
        assert_eq!(format_gold_i64(0), "0");
        assert_eq!(format_gold_i64(260), "260");
        assert_eq!(format_gold_i64(1_450), "1 450");
        assert_eq!(format_gold_i64(10_000), "10K");
        assert_eq!(format_gold_i64(100_000), "100K");
        assert_eq!(format_gold_i64(149_950), "149K");
        assert_eq!(format_gold_i64(150_000), "150K");
        assert_eq!(format_gold_i64(1_250_000), "1.25M");
        assert_eq!(format_gold_i64(9_999_999), "9.99M");
        assert_eq!(format_gold_i64(19_000_000_000), "19B");
        assert_eq!(format_gold_i64(19_450_000_000), "19.4B");
        assert_eq!(format_gold_i64(19_999_999_999_999), "19.9T");
        assert_eq!(format_gold_i64(1_500_000_000_000_000), "1.5Qa");
        assert_eq!(format_compact_tight(1_450.0), "1.45K");
        assert_eq!(format_compact_tight(19_000_000_000.0), "19B");
    }

    #[test]
    fn test_constellation_graph_connectivity_and_spacing() {
        let g = skill_graph();
        assert_eq!(g.nodes.len(), NUM_SKILL_NODES);
        assert_eq!(g.nodes.len(), 127);

        let mut min_dist = f32::MAX;
        for i in 0..g.nodes.len() {
            assert_eq!(g.nodes[i].id as usize, i);
            for j in (i + 1)..g.nodes.len() {
                let dx = g.nodes[i].x - g.nodes[j].x;
                let dy = g.nodes[i].y - g.nodes[j].y;
                let d = (dx * dx + dy * dy).sqrt();
                if d < min_dist {
                    min_dist = d;
                }
            }
        }
        assert!(min_dist > 34.0, "Nodes too close together: {min_dist}");

        // Check every non-core node is reachable via BFS from core 0
        let start = initial_constellation_vec();
        for target in 1..g.nodes.len() {
            let path = shortest_path_to_node(&start, target);
            assert!(
                path.len() >= 2 && *path.last().unwrap() as usize == target,
                "Node {target} is unreachable from core 0"
            );
        }

        let all_on = vec![true; NUM_SKILL_NODES];
        let summary = compute_skill_summary(&all_on);
        assert_eq!(summary.unlocked_count, 127);
        assert!(summary.extra_tower_limit >= 6);
        assert!(summary.extra_farm_limit >= 4);
    }
}
