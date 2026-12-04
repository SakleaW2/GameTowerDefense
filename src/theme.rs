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
            VisualTheme::SciFi => "Кибер-неон (Sci-Fi)",
            VisualTheme::Fantasy => "Фэнтези (Королевство)",
            VisualTheme::Military => "Военная (Техно)",
        }
    }

    pub fn short_desc(self) -> &'static str {
        match self {
            VisualTheme::SciFi => "Лазерные турели, плазма, дроны и неоновая тактическая арена",
            VisualTheme::Fantasy => "Лучники, огненные маги, ледяные обелиски, орки и драконы",
            VisualTheme::Military => "ДОТы, ракетницы, танки, БТР и камуфляжное поле боя",
        }
    }

    pub fn tower_name(self, kind: crate::model::TowerKind) -> &'static str {
        use crate::model::TowerKind;
        match (self, kind) {
            (VisualTheme::SciFi, TowerKind::Rapid) => "Лазерная турель",
            (VisualTheme::SciFi, TowerKind::Splash) => "Плазменная пушка",
            (VisualTheme::SciFi, TowerKind::Slow) => "Крио-генератор",
            (VisualTheme::SciFi, TowerKind::Sniper) => "Рельсотрон",

            (VisualTheme::Fantasy, TowerKind::Rapid) => "Башня лучников",
            (VisualTheme::Fantasy, TowerKind::Splash) => "Огненный маг",
            (VisualTheme::Fantasy, TowerKind::Slow) => "Ледяной обелиск",
            (VisualTheme::Fantasy, TowerKind::Sniper) => "Гномья мортира",

            (VisualTheme::Military, TowerKind::Rapid) => "Пулемётный ДОТ",
            (VisualTheme::Military, TowerKind::Splash) => "Ракетная ПУ",
            (VisualTheme::Military, TowerKind::Slow) => "ЭМИ-вышка",
            (VisualTheme::Military, TowerKind::Sniper) => "Снайпер-САУ",
        }
    }

    pub fn unit_name(self, kind: crate::model::UnitKind) -> &'static str {
        use crate::model::UnitKind;
        match (self, kind) {
            (VisualTheme::SciFi, UnitKind::Scout) => "Дрон-скаут",
            (VisualTheme::SciFi, UnitKind::Soldier) => "Кибер-пехота",
            (VisualTheme::SciFi, UnitKind::Tank) => "Щитоносец",
            (VisualTheme::SciFi, UnitKind::Swarm) => "Рой наноботов",
            (VisualTheme::SciFi, UnitKind::Boss) => "Титан-Мех",

            (VisualTheme::Fantasy, UnitKind::Scout) => "Гоблин-бегун",
            (VisualTheme::Fantasy, UnitKind::Soldier) => "Орк-рубака",
            (VisualTheme::Fantasy, UnitKind::Tank) => "Латный рыцарь",
            (VisualTheme::Fantasy, UnitKind::Swarm) => "Стая волков",
            (VisualTheme::Fantasy, UnitKind::Boss) => "Древний дракон",

            (VisualTheme::Military, UnitKind::Scout) => "Мото-разведка",
            (VisualTheme::Military, UnitKind::Soldier) => "Штурмовики",
            (VisualTheme::Military, UnitKind::Tank) => "Броневик БТР",
            (VisualTheme::Military, UnitKind::Swarm) => "Спецотряд x3",
            (VisualTheme::Military, UnitKind::Boss) => "Тяжёлый танк",
        }
    }

    pub fn palette(self) -> ThemePalette {
        match self {
            VisualTheme::SciFi => ThemePalette {
                bg_outer: Color32::from_rgb(9, 13, 24),
                board_bg: Color32::from_rgb(14, 21, 36),
                tile_even: Color32::from_rgb(19, 28, 48),
                tile_odd: Color32::from_rgb(23, 34, 57),
                grid_line: Color32::from_rgba_unmultiplied(56, 189, 248, 38),
                road_outer: Color32::from_rgb(12, 48, 72),
                road_inner: Color32::from_rgb(22, 84, 118),
                road_marking: Color32::from_rgba_unmultiplied(56, 224, 255, 160),
                p1_accent: Color32::from_rgb(34, 211, 238),
                p2_accent: Color32::from_rgb(244, 63, 94),
                gold_color: Color32::from_rgb(250, 204, 21),
                panel_bg: Color32::from_rgb(15, 23, 42),
                panel_border: Color32::from_rgb(45, 76, 120),
                tower_colors: [
                    Color32::from_rgb(56, 189, 248),  // Rapid - cyan laser
                    Color32::from_rgb(249, 115, 22),  // Splash - plasma orange
                    Color32::from_rgb(129, 140, 248), // Slow - cryo indigo
                    Color32::from_rgb(236, 72, 153),  // Sniper - magenta rail
                ],
                unit_colors: [
                    Color32::from_rgb(163, 230, 53),  // Scout
                    Color32::from_rgb(56, 189, 248),  // Soldier
                    Color32::from_rgb(148, 163, 184), // Tank
                    Color32::from_rgb(250, 204, 21),  // Swarm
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
                    Color32::from_rgb(239, 68, 68),   // Splash - Fire mage
                    Color32::from_rgb(96, 165, 250),  // Slow - Ice obelisk
                    Color32::from_rgb(245, 158, 11),  // Sniper - Mortar gold
                ],
                unit_colors: [
                    Color32::from_rgb(132, 204, 22),  // Goblin
                    Color32::from_rgb(34, 197, 94),   // Orc
                    Color32::from_rgb(156, 163, 175), // Knight
                    Color32::from_rgb(180, 140, 90),  // Wolves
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
                    Color32::from_rgb(249, 115, 22),  // Splash - Rocket AA
                    Color32::from_rgb(56, 189, 248),  // Slow - EMP Jammer
                    Color32::from_rgb(234, 179, 8),   // Sniper - Artillery
                ],
                unit_colors: [
                    Color32::from_rgb(190, 210, 120), // Moto scout
                    Color32::from_rgb(96, 165, 250),  // Infantry
                    Color32::from_rgb(113, 128, 112), // APC
                    Color32::from_rgb(250, 204, 21),  // Squad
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
    pub tile_even: Color32,
    pub tile_odd: Color32,
    #[allow(dead_code)]
    pub grid_line: Color32,
    pub road_outer: Color32,
    pub road_inner: Color32,
    pub road_marking: Color32,
    pub p1_accent: Color32,
    pub p2_accent: Color32,
    pub gold_color: Color32,
    #[allow(dead_code)]
    pub panel_bg: Color32,
    pub panel_border: Color32,
    pub tower_colors: [Color32; 4],
    pub unit_colors: [Color32; 5],
}
