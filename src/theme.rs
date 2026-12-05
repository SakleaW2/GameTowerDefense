use eframe::egui::Color32;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum VisualTheme {
    SciFi,
    Fantasy,
    Military,
}

impl VisualTheme {
    pub const ALL: [VisualTheme; 3] = [
        VisualTheme::SciFi,
        VisualTheme::Fantasy,
        VisualTheme::Military,
    ];

    pub fn display_name(self) -> &'static str {
        match self {
            VisualTheme::SciFi => "Хай-тек (Sci-Fi)",
            VisualTheme::Fantasy => "Фэнтези (Королевство)",
            VisualTheme::Military => "Военная (Техно)",
        }
    }

    pub fn short_desc(self) -> &'static str {
        match self {
            VisualTheme::SciFi => "Лазерные турели, плазма, дроны и тактическая арена будущего",
            VisualTheme::Fantasy => "Лучники, огненные маги, ледяные обелиски, орки и драконы",
            VisualTheme::Military => "ДОТы, ракетницы, танки, БТР и камуфляжное поле боя",
        }
    }

    pub fn tower_name(self, kind: crate::model::TowerKind) -> &'static str {
        use crate::model::TowerKind;
        match (self, kind) {
            (VisualTheme::SciFi, TowerKind::Rapid) => "Лазерная турель",
            (VisualTheme::SciFi, TowerKind::Slow) => "Крио-генератор",
            (VisualTheme::SciFi, TowerKind::Splash) => "Плазменная пушка",
            (VisualTheme::SciFi, TowerKind::Tesla) => "Тесла-катушка",
            (VisualTheme::SciFi, TowerKind::Sniper) => "Рельсотрон",
            (VisualTheme::SciFi, TowerKind::Venom) => "Нейро-окислитель",

            (VisualTheme::Fantasy, TowerKind::Rapid) => "Башня лучников",
            (VisualTheme::Fantasy, TowerKind::Slow) => "Ледяной обелиск",
            (VisualTheme::Fantasy, TowerKind::Splash) => "Огненный маг",
            (VisualTheme::Fantasy, TowerKind::Tesla) => "Башня грозы",
            (VisualTheme::Fantasy, TowerKind::Sniper) => "Гномья мортира",
            (VisualTheme::Fantasy, TowerKind::Venom) => "Чумной алхимик",

            (VisualTheme::Military, TowerKind::Rapid) => "Пулемётный ДОТ",
            (VisualTheme::Military, TowerKind::Slow) => "ЭМИ-вышка",
            (VisualTheme::Military, TowerKind::Splash) => "Ракетная ПУ",
            (VisualTheme::Military, TowerKind::Tesla) => "Электро-пушка",
            (VisualTheme::Military, TowerKind::Sniper) => "Снайпер-САУ",
            (VisualTheme::Military, TowerKind::Venom) => "Хим-миномёт",
        }
    }

    pub fn unit_name(self, kind: crate::model::UnitKind) -> &'static str {
        use crate::model::UnitKind;
        match (self, kind) {
            (VisualTheme::SciFi, UnitKind::Scout) => "Дрон-скаут",
            (VisualTheme::SciFi, UnitKind::Soldier) => "Кибер-пехота",
            (VisualTheme::SciFi, UnitKind::Swarm) => "Рой наноботов",
            (VisualTheme::SciFi, UnitKind::Runner) => "Кибер-спринтер",
            (VisualTheme::SciFi, UnitKind::Tank) => "Щитоносец",
            (VisualTheme::SciFi, UnitKind::Healer) => "Мед-дрон",
            (VisualTheme::SciFi, UnitKind::Specter) => "Фантом-щит",
            (VisualTheme::SciFi, UnitKind::Boss) => "Титан-Мех",

            (VisualTheme::Fantasy, UnitKind::Scout) => "Гоблин-бегун",
            (VisualTheme::Fantasy, UnitKind::Soldier) => "Орк-рубака",
            (VisualTheme::Fantasy, UnitKind::Swarm) => "Стая волков",
            (VisualTheme::Fantasy, UnitKind::Runner) => "Всадник теней",
            (VisualTheme::Fantasy, UnitKind::Tank) => "Латный рыцарь",
            (VisualTheme::Fantasy, UnitKind::Healer) => "Тёмный жрец",
            (VisualTheme::Fantasy, UnitKind::Specter) => "Дух бастиона",
            (VisualTheme::Fantasy, UnitKind::Boss) => "Древний дракон",

            (VisualTheme::Military, UnitKind::Scout) => "Мото-разведка",
            (VisualTheme::Military, UnitKind::Soldier) => "Штурмовики",
            (VisualTheme::Military, UnitKind::Swarm) => "Спецотряд x3",
            (VisualTheme::Military, UnitKind::Runner) => "Багги-рейдер",
            (VisualTheme::Military, UnitKind::Tank) => "Броневик БТР",
            (VisualTheme::Military, UnitKind::Healer) => "БРЭМ ремонта",
            (VisualTheme::Military, UnitKind::Specter) => "Стелс-боец",
            (VisualTheme::Military, UnitKind::Boss) => "Тяжёлый танк",
        }
    }

    pub fn palette(self) -> ThemePalette {
        match self {
            VisualTheme::SciFi => ThemePalette {
                bg_outer: Color32::from_rgb(24, 29, 38),
                board_bg: Color32::from_rgb(22, 29, 42),
                tile_even: Color32::from_rgb(28, 37, 52),
                tile_odd: Color32::from_rgb(33, 43, 60),
                grid_line: Color32::from_rgba_unmultiplied(120, 148, 184, 34),
                road_outer: Color32::from_rgb(30, 52, 74),
                road_inner: Color32::from_rgb(46, 76, 106),
                road_marking: Color32::from_rgba_unmultiplied(156, 198, 236, 120),
                p1_accent: Color32::from_rgb(76, 166, 224),
                p2_accent: Color32::from_rgb(224, 96, 106),
                gold_color: Color32::from_rgb(234, 188, 64),
                panel_bg: Color32::from_rgb(32, 39, 50),
                panel_border: Color32::from_rgb(66, 80, 102),
                tower_colors: [
                    Color32::from_rgb(56, 189, 248),  // Rapid - cyan laser
                    Color32::from_rgb(129, 140, 248), // Slow - cryo indigo
                    Color32::from_rgb(249, 115, 22),  // Splash - plasma orange
                    Color32::from_rgb(34, 211, 238),  // Tesla - bright arc cyan
                    Color32::from_rgb(236, 72, 153),  // Sniper - magenta rail
                    Color32::from_rgb(74, 222, 128),  // Venom - bio acid green
                ],
                unit_colors: [
                    Color32::from_rgb(163, 230, 53),  // Scout
                    Color32::from_rgb(56, 189, 248),  // Soldier
                    Color32::from_rgb(250, 204, 21),  // Swarm
                    Color32::from_rgb(34, 211, 238),  // Runner
                    Color32::from_rgb(148, 163, 184), // Tank
                    Color32::from_rgb(74, 222, 128),  // Healer
                    Color32::from_rgb(167, 139, 250), // Specter
                    Color32::from_rgb(239, 68, 68),   // Boss
                ],
            },
            VisualTheme::Fantasy => ThemePalette {
                bg_outer: Color32::from_rgb(20, 27, 19),
                board_bg: Color32::from_rgb(28, 46, 28),
                tile_even: Color32::from_rgb(38, 66, 36),
                tile_odd: Color32::from_rgb(44, 74, 41),
                grid_line: Color32::from_rgba_unmultiplied(163, 190, 120, 35),
                road_outer: Color32::from_rgb(86, 67, 47),
                road_inner: Color32::from_rgb(138, 113, 82),
                road_marking: Color32::from_rgba_unmultiplied(214, 190, 145, 115),
                p1_accent: Color32::from_rgb(74, 222, 128),
                p2_accent: Color32::from_rgb(251, 146, 60),
                gold_color: Color32::from_rgb(251, 191, 36),
                panel_bg: Color32::from_rgb(31, 38, 28),
                panel_border: Color32::from_rgb(92, 108, 74),
                tower_colors: [
                    Color32::from_rgb(74, 222, 128),  // Rapid - Archer green
                    Color32::from_rgb(96, 165, 250),  // Slow - Ice obelisk
                    Color32::from_rgb(239, 68, 68),   // Splash - Fire mage
                    Color32::from_rgb(147, 197, 253), // Tesla - Storm spire
                    Color32::from_rgb(245, 158, 11),  // Sniper - Mortar gold
                    Color32::from_rgb(163, 230, 53),  // Venom - Alchemist lime
                ],
                unit_colors: [
                    Color32::from_rgb(132, 204, 22),  // Goblin
                    Color32::from_rgb(34, 197, 94),   // Orc
                    Color32::from_rgb(180, 140, 90),  // Wolves
                    Color32::from_rgb(192, 132, 252), // Shadow rider
                    Color32::from_rgb(156, 163, 175), // Knight
                    Color32::from_rgb(134, 239, 172), // Priest
                    Color32::from_rgb(125, 211, 252), // Spirit
                    Color32::from_rgb(220, 38, 38),   // Dragon
                ],
            },
            VisualTheme::Military => ThemePalette {
                bg_outer: Color32::from_rgb(20, 23, 20),
                board_bg: Color32::from_rgb(34, 40, 32),
                tile_even: Color32::from_rgb(47, 56, 44),
                tile_odd: Color32::from_rgb(53, 63, 49),
                grid_line: Color32::from_rgba_unmultiplied(180, 195, 160, 32),
                road_outer: Color32::from_rgb(48, 52, 56),
                road_inner: Color32::from_rgb(74, 80, 86),
                road_marking: Color32::from_rgba_unmultiplied(234, 179, 8, 145),
                p1_accent: Color32::from_rgb(96, 165, 250),
                p2_accent: Color32::from_rgb(248, 113, 113),
                gold_color: Color32::from_rgb(234, 179, 8),
                panel_bg: Color32::from_rgb(30, 34, 30),
                panel_border: Color32::from_rgb(84, 94, 78),
                tower_colors: [
                    Color32::from_rgb(148, 163, 184), // Rapid - MG Bunker
                    Color32::from_rgb(56, 189, 248),  // Slow - EMP Jammer
                    Color32::from_rgb(249, 115, 22),  // Splash - Rocket AA
                    Color32::from_rgb(14, 165, 233),  // Tesla - Electro-cannon
                    Color32::from_rgb(234, 179, 8),   // Sniper - Artillery
                    Color32::from_rgb(132, 204, 22),  // Venom - Chem mortar
                ],
                unit_colors: [
                    Color32::from_rgb(190, 210, 120), // Moto scout
                    Color32::from_rgb(96, 165, 250),  // Infantry
                    Color32::from_rgb(250, 204, 21),  // Squad
                    Color32::from_rgb(251, 191, 36),  // Buggy
                    Color32::from_rgb(113, 128, 112), // APC
                    Color32::from_rgb(74, 222, 128),  // Repair APC
                    Color32::from_rgb(125, 211, 252), // Stealth
                    Color32::from_rgb(185, 28, 28),   // Heavy Tank
                ],
            },
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ThemePalette {
    pub bg_outer: Color32,
    pub board_bg: Color32,
    #[allow(dead_code)]
    pub tile_even: Color32,
    #[allow(dead_code)]
    pub tile_odd: Color32,
    #[allow(dead_code)]
    pub grid_line: Color32,
    pub road_outer: Color32,
    #[allow(dead_code)]
    pub road_inner: Color32,
    pub road_marking: Color32,
    pub p1_accent: Color32,
    pub p2_accent: Color32,
    pub gold_color: Color32,
    #[allow(dead_code)]
    pub panel_bg: Color32,
    #[allow(dead_code)]
    pub panel_border: Color32,
    pub tower_colors: [Color32; 6],
    pub unit_colors: [Color32; 8],
}
