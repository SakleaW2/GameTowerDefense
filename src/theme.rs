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
        VisualTheme::Fantasy,
        VisualTheme::Military,
        VisualTheme::SciFi,
    ];

    pub fn epoch_index(self) -> usize {
        match self {
            VisualTheme::Fantasy => 0,
            VisualTheme::Military => 1,
            VisualTheme::SciFi => 2,
        }
    }

    pub fn from_epoch_index(index: usize) -> Self {
        match index % 3 {
            0 => VisualTheme::Fantasy,
            1 => VisualTheme::Military,
            _ => VisualTheme::SciFi,
        }
    }

    pub fn epoch_label(self) -> &'static str {
        match self {
            VisualTheme::Fantasy => "1500 • Замки",
            VisualTheme::Military => "2026 • Современный мир",
            VisualTheme::SciFi => "2077 • Эра технологий",
        }
    }

    pub fn display_name(self) -> &'static str {
        self.epoch_label()
    }

    pub fn short_desc(self) -> &'static str {
        match self {
            VisualTheme::SciFi => "Лазерные турели, плазма, дроны и тактическая арена будущего",
            VisualTheme::Fantasy => "Лучники, огненные маги, ледяные обелиски, орки и драконы",
            VisualTheme::Military => "ДОТы, ракетницы, танки, БТР и камуфляжное поле боя",
        }
    }

    pub fn superweapon_name(self) -> &'static str {
        match self {
            VisualTheme::Fantasy => "Огненный катаклизм",
            VisualTheme::Military => "Ядерный удар",
            VisualTheme::SciFi => "Орбитальный ядерный удар",
        }
    }

    pub fn superweapon_desc(self) -> &'static str {
        match self {
            VisualTheme::Fantasy => "Обрушивает раскалённые метеоры и шквал осадных камней с огнём и дымом на врага.",
            VisualTheme::Military => "Сбрасывает ядерную бомбу: падение с неба, ослепительная вспышка и ядерный гриб дыма.",
            VisualTheme::SciFi => "Орбитальный аннигиляционный залп с космоса пробивает щиты и сжигает силы врага.",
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

    pub fn farm_name(self) -> &'static str {
        match self {
            VisualTheme::SciFi => "Гидроферма",
            VisualTheme::Fantasy => "Поместье",
            VisualTheme::Military => "Агрокомплекс",
        }
    }

    pub fn farm_level_title(self, level: u8) -> &'static str {
        match (self, level.clamp(1, 5)) {
            (VisualTheme::SciFi, 1) => "Гидро-капсула",
            (VisualTheme::SciFi, 2) => "Био-купол",
            (VisualTheme::SciFi, 3) => "Экстрактор",
            (VisualTheme::SciFi, 4) => "Крио-синтезатор",
            (VisualTheme::SciFi, _) => "Квантовый реактор",
            (VisualTheme::Fantasy, 1) => "Надел и амбар",
            (VisualTheme::Fantasy, 2) => "Хутор с силосом",
            (VisualTheme::Fantasy, 3) => "Ветряная мельница",
            (VisualTheme::Fantasy, 4) => "Гильдейская усадьба",
            (VisualTheme::Fantasy, _) => "Королевское поместье",
            (VisualTheme::Military, 1) => "Полевой склад",
            (VisualTheme::Military, 2) => "Резервуар снабжения",
            (VisualTheme::Military, 3) => "Завод переработки",
            (VisualTheme::Military, 4) => "Тяжёлый терминал",
            (VisualTheme::Military, _) => "Стратег. хранилище",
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
            (VisualTheme::SciFi, UnitKind::Overlord) => "Кибер-Колосс",

            (VisualTheme::Fantasy, UnitKind::Scout) => "Гоблин-бегун",
            (VisualTheme::Fantasy, UnitKind::Soldier) => "Орк-рубака",
            (VisualTheme::Fantasy, UnitKind::Swarm) => "Стая волков",
            (VisualTheme::Fantasy, UnitKind::Runner) => "Всадник теней",
            (VisualTheme::Fantasy, UnitKind::Tank) => "Латный рыцарь",
            (VisualTheme::Fantasy, UnitKind::Healer) => "Тёмный жрец",
            (VisualTheme::Fantasy, UnitKind::Specter) => "Дух бастиона",
            (VisualTheme::Fantasy, UnitKind::Boss) => "Древний дракон",
            (VisualTheme::Fantasy, UnitKind::Overlord) => "Дракон-Колосс",

            (VisualTheme::Military, UnitKind::Scout) => "Мото-разведка",
            (VisualTheme::Military, UnitKind::Soldier) => "Штурмовики",
            (VisualTheme::Military, UnitKind::Swarm) => "Спецотряд x3",
            (VisualTheme::Military, UnitKind::Runner) => "Багги-рейдер",
            (VisualTheme::Military, UnitKind::Tank) => "Броневик БТР",
            (VisualTheme::Military, UnitKind::Healer) => "БРЭМ ремонта",
            (VisualTheme::Military, UnitKind::Specter) => "Стелс-боец",
            (VisualTheme::Military, UnitKind::Boss) => "Тяжёлый танк",
            (VisualTheme::Military, UnitKind::Overlord) => "Титан Апокалипсис",
        }
    }

    pub fn palette(self) -> ThemePalette {
        match self {
            VisualTheme::SciFi => ThemePalette {
                bg_outer: Color32::from_rgb(24, 29, 38),
                tile_even: Color32::from_rgb(28, 37, 52),
                tile_odd: Color32::from_rgb(33, 43, 60),
                grid_line: Color32::from_rgba_unmultiplied(120, 148, 184, 34),
                road_inner: Color32::from_rgb(46, 76, 106),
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
                    Color32::from_rgb(244, 63, 94),   // Overlord
                ],
            },
            VisualTheme::Fantasy => ThemePalette {
                bg_outer: Color32::from_rgb(20, 27, 19),
                tile_even: Color32::from_rgb(38, 66, 36),
                tile_odd: Color32::from_rgb(44, 74, 41),
                grid_line: Color32::from_rgba_unmultiplied(163, 190, 120, 35),
                road_inner: Color32::from_rgb(138, 113, 82),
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
                    Color32::from_rgb(249, 115, 22),  // Overlord Dragon
                ],
            },
            VisualTheme::Military => ThemePalette {
                bg_outer: Color32::from_rgb(20, 23, 20),
                tile_even: Color32::from_rgb(47, 56, 44),
                tile_odd: Color32::from_rgb(53, 63, 49),
                grid_line: Color32::from_rgba_unmultiplied(180, 195, 160, 32),
                road_inner: Color32::from_rgb(74, 80, 86),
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
                    Color32::from_rgb(245, 158, 11),  // Apocalypse Overlord
                ],
            },
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ThemePalette {
    pub bg_outer: Color32,
    #[allow(dead_code)]
    pub tile_even: Color32,
    #[allow(dead_code)]
    pub tile_odd: Color32,
    #[allow(dead_code)]
    pub grid_line: Color32,
    #[allow(dead_code)]
    pub road_inner: Color32,
    pub p1_accent: Color32,
    #[allow(dead_code)]
    pub p2_accent: Color32,
    pub gold_color: Color32,
    #[allow(dead_code)]
    pub panel_bg: Color32,
    #[allow(dead_code)]
    pub panel_border: Color32,
    pub tower_colors: [Color32; 6],
    pub unit_colors: [Color32; 9],
}
