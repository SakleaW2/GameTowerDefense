use std::collections::VecDeque;
use std::sync::OnceLock;

pub const NUM_SKILL_NODES: usize = 127;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SkillSector {
    Artillery = 0,
    Energy = 1,
    Robotics = 2,
    Bastion = 3,
    Economy = 4,
    Legion = 5,
}

impl SkillSector {
    pub const ALL: [SkillSector; 6] = [
        SkillSector::Artillery,
        SkillSector::Energy,
        SkillSector::Robotics,
        SkillSector::Bastion,
        SkillSector::Economy,
        SkillSector::Legion,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            SkillSector::Artillery => "Артиллерия и Крит",
            SkillSector::Energy => "Энергия и Импульс",
            SkillSector::Robotics => "Робототехника и НИОКР",
            SkillSector::Bastion => "Бастион и Крио",
            SkillSector::Economy => "Экономика и Фермы",
            SkillSector::Legion => "Натиск и Гарнизон",
        }
    }

    pub const fn short_name(self) -> &'static str {
        match self {
            SkillSector::Artillery => "Орудия",
            SkillSector::Energy => "Энергия",
            SkillSector::Robotics => "Дроны",
            SkillSector::Bastion => "Бастион",
            SkillSector::Economy => "Казна",
            SkillSector::Legion => "Натиск",
        }
    }

    pub const fn rgb(self) -> [u8; 3] {
        match self {
            SkillSector::Artillery => [244, 114, 96],
            SkillSector::Energy => [56, 206, 255],
            SkillSector::Robotics => [45, 212, 191],
            SkillSector::Bastion => [74, 222, 128],
            SkillSector::Economy => [250, 204, 21],
            SkillSector::Legion => [192, 132, 252],
        }
    }

    pub const fn angle_deg(self) -> f32 {
        match self {
            SkillSector::Artillery => -90.0,
            SkillSector::Energy => -30.0,
            SkillSector::Robotics => 30.0,
            SkillSector::Bastion => 90.0,
            SkillSector::Economy => 150.0,
            SkillSector::Legion => -150.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkillNodeTier {
    Core,
    Minor,
    Notable,
    Keystone,
}

impl SkillNodeTier {
    pub const fn label(self) -> &'static str {
        match self {
            SkillNodeTier::Core => "Центральное ядро",
            SkillNodeTier::Minor => "Малое исследование",
            SkillNodeTier::Notable => "Значимый узел",
            SkillNodeTier::Keystone => "Ключевой камень",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatMod {
    TowerDamagePct,
    TowerSpeedPct,
    TowerRangePct,
    CritChancePct,
    CritMultBonus,
    ArmorPiercePct,
    SplashRadiusPct,
    BossDamagePct,
    AbilityCdPct,
    AbilityPowerPct,
    ExtraTeslaBounces,
    DronePowerPct,
    ExtraDroneSalvo,
    ResearchSpeedPct,
    SlowPowerPct,
    CitadelMaxHp,
    BreachArmorPct,
    WaveHpRegen,
    IncomePct,
    FlatIncome,
    FarmIncomePct,
    ExtraFarmLimit,
    TowerDiscountPct,
    FarmDiscountPct,
    SellRefundBonusPct,
    KillBountyPct,
    DoubleGoldChancePct,
    DropValuePct,
    ExtraTowerLimit,
    SentHpPct,
    SentSpeedPct,
    SuperweaponDiscountPct,
}

impl StatMod {
    pub fn format_line(self, val: f32) -> String {
        match self {
            StatMod::TowerDamagePct => format!("+{:.0}% к урону всех башен", val),
            StatMod::TowerSpeedPct => format!("+{:.0}% к скорости атаки башен", val),
            StatMod::TowerRangePct => format!("+{:.0}% к дальности стрельбы башен", val),
            StatMod::CritChancePct => format!("+{:.1}% к шансу критического удара", val),
            StatMod::CritMultBonus => format!("+{:.2}x к множителю критического урона", val),
            StatMod::ArmorPiercePct => format!("+{:.0}% к пробитию брони врагов", val),
            StatMod::SplashRadiusPct => format!("+{:.0}% к радиусу взрывов и сплэша", val),
            StatMod::BossDamagePct => format!("+{:.0}% к урону по Боссам и Мега-боссам", val),
            StatMod::AbilityCdPct => format!("-{:.0}% к перезарядке способностей командира", val),
            StatMod::AbilityPowerPct => format!("+{:.0}% к силе и длительности способностей", val),
            StatMod::ExtraTeslaBounces => format!("+{:.0} доп. цель(и) цепной молнии Теслы", val),
            StatMod::DronePowerPct => format!("+{:.0}% к урону дронов и авиаударов", val),
            StatMod::ExtraDroneSalvo => format!("+{:.0} доп. боевой залп автономных дронов", val),
            StatMod::ResearchSpeedPct => format!("+{:.0}% к скорости изучения ветвей эпохи", val),
            StatMod::SlowPowerPct => format!("+{:.0}% к длительности крио-замедления", val),
            StatMod::CitadelMaxHp => format!("+{:.0} к макс. и текущему HP Цитадели", val),
            StatMod::BreachArmorPct => format!("-{:.0}% к урону по базе при прорыве", val),
            StatMod::WaveHpRegen => format!("+{:.0} HP восстановление базы каждую волну", val),
            StatMod::IncomePct => format!("+{:.0}% к пассивному доходу", val),
            StatMod::FlatIncome => format!("+{:.0} золота к базовому доходу/тик", val),
            StatMod::FarmIncomePct => format!("+{:.0}% к доходу всех Ферм", val),
            StatMod::ExtraFarmLimit => format!("+{:.0} к лимиту постройки Ферм", val),
            StatMod::TowerDiscountPct => format!("-{:.0}% к стоимости постройки и улучшения башен", val),
            StatMod::FarmDiscountPct => format!("-{:.0}% к стоимости Ферм и экономики [G]", val),
            StatMod::SellRefundBonusPct => format!("+{:.0}% возврата золота при продаже башен", val),
            StatMod::KillBountyPct => format!("+{:.0}% золота за каждое убийство врага", val),
            StatMod::DoubleGoldChancePct => format!("+{:.0}% шанс удвоенной награды за убийство", val),
            StatMod::DropValuePct => format!("+{:.0}% к награде за ящики снабжения", val),
            StatMod::ExtraTowerLimit => format!("+{:.0} к максимальному лимиту башен", val),
            StatMod::SentHpPct => format!("+{:.0}% к здоровью отправляемых отрядов", val),
            StatMod::SentSpeedPct => format!("+{:.0}% к скорости отправляемых отрядов", val),
            StatMod::SuperweaponDiscountPct => format!("-{:.0}% к цене запуска Супероружия", val),
        }
    }
}

#[derive(Debug, Clone)]
pub struct SkillNode {
    pub id: u16,
    pub x: f32,
    pub y: f32,
    pub sector: SkillSector,
    pub tier: SkillNodeTier,
    pub cost: i32,
    pub icon_kind: u8,
    pub name: &'static str,
    pub desc: &'static str,
    pub mods: Vec<(StatMod, f32)>,
}

#[derive(Debug, Clone, Copy)]
pub struct SkillEdge {
    pub a: u16,
    pub b: u16,
    pub arc_radius: Option<f32>,
}

pub struct SkillGraph {
    pub nodes: Vec<SkillNode>,
    pub edges: Vec<SkillEdge>,
    pub adj: Vec<Vec<u16>>,
}

#[derive(Debug, Clone, Default)]
pub struct SkillSummary {
    pub unlocked_count: usize,
    pub tower_damage_pct: f32,
    pub tower_speed_pct: f32,
    pub tower_range_pct: f32,
    pub crit_chance_pct: f32,
    pub crit_mult_bonus: f32,
    pub armor_pierce_pct: f32,
    pub splash_radius_pct: f32,
    pub boss_damage_pct: f32,
    pub ability_cd_pct: f32,
    pub ability_power_pct: f32,
    pub extra_tesla_bounces: u8,
    pub drone_power_pct: f32,
    pub extra_drone_salvo: u8,
    pub research_speed_pct: f32,
    pub slow_power_pct: f32,
    pub citadel_max_hp: i32,
    pub breach_armor_pct: f32,
    pub wave_hp_regen: i32,
    pub income_pct: f32,
    pub flat_income: i32,
    pub farm_income_pct: f32,
    pub extra_farm_limit: usize,
    pub tower_discount_pct: f32,
    pub farm_discount_pct: f32,
    pub sell_refund_bonus_pct: i32,
    pub kill_bounty_pct: f32,
    pub double_gold_chance_pct: f32,
    pub drop_value_pct: f32,
    pub extra_tower_limit: usize,
    pub sent_hp_pct: f32,
    pub sent_speed_pct: f32,
    pub superweapon_discount_pct: f32,
}

impl SkillSummary {
    pub fn apply_mod(&mut self, m: StatMod, v: f32) {
        match m {
            StatMod::TowerDamagePct => self.tower_damage_pct += v,
            StatMod::TowerSpeedPct => self.tower_speed_pct += v,
            StatMod::TowerRangePct => self.tower_range_pct += v,
            StatMod::CritChancePct => self.crit_chance_pct += v,
            StatMod::CritMultBonus => self.crit_mult_bonus += v,
            StatMod::ArmorPiercePct => self.armor_pierce_pct += v,
            StatMod::SplashRadiusPct => self.splash_radius_pct += v,
            StatMod::BossDamagePct => self.boss_damage_pct += v,
            StatMod::AbilityCdPct => self.ability_cd_pct += v,
            StatMod::AbilityPowerPct => self.ability_power_pct += v,
            StatMod::ExtraTeslaBounces => {
                self.extra_tesla_bounces = self.extra_tesla_bounces.saturating_add(v.round() as u8)
            }
            StatMod::DronePowerPct => self.drone_power_pct += v,
            StatMod::ExtraDroneSalvo => {
                self.extra_drone_salvo = self.extra_drone_salvo.saturating_add(v.round() as u8)
            }
            StatMod::ResearchSpeedPct => self.research_speed_pct += v,
            StatMod::SlowPowerPct => self.slow_power_pct += v,
            StatMod::CitadelMaxHp => self.citadel_max_hp += v.round() as i32,
            StatMod::BreachArmorPct => self.breach_armor_pct += v,
            StatMod::WaveHpRegen => self.wave_hp_regen += v.round() as i32,
            StatMod::IncomePct => self.income_pct += v,
            StatMod::FlatIncome => self.flat_income += v.round() as i32,
            StatMod::FarmIncomePct => self.farm_income_pct += v,
            StatMod::ExtraFarmLimit => self.extra_farm_limit += v.round() as usize,
            StatMod::TowerDiscountPct => self.tower_discount_pct += v,
            StatMod::FarmDiscountPct => self.farm_discount_pct += v,
            StatMod::SellRefundBonusPct => self.sell_refund_bonus_pct += v.round() as i32,
            StatMod::KillBountyPct => self.kill_bounty_pct += v,
            StatMod::DoubleGoldChancePct => self.double_gold_chance_pct += v,
            StatMod::DropValuePct => self.drop_value_pct += v,
            StatMod::ExtraTowerLimit => self.extra_tower_limit += v.round() as usize,
            StatMod::SentHpPct => self.sent_hp_pct += v,
            StatMod::SentSpeedPct => self.sent_speed_pct += v,
            StatMod::SuperweaponDiscountPct => self.superweapon_discount_pct += v,
        }
    }

    pub fn active_highlight_lines(&self) -> Vec<(String, String)> {
        let mut lines = Vec::new();
        if self.tower_damage_pct > 0.0 {
            lines.push(("Урон башен".to_string(), format!("+{:.0}%", self.tower_damage_pct)));
        }
        if self.tower_speed_pct > 0.0 {
            lines.push(("Скорость атаки".to_string(), format!("+{:.0}%", self.tower_speed_pct)));
        }
        if self.tower_range_pct > 0.0 {
            lines.push(("Дальность башен".to_string(), format!("+{:.0}%", self.tower_range_pct)));
        }
        if self.crit_chance_pct > 0.0 {
            lines.push((
                "Крит. удар".to_string(),
                format!("+{:.1}% / +{:.2}x", self.crit_chance_pct, self.crit_mult_bonus),
            ));
        }
        if self.boss_damage_pct > 0.0 {
            lines.push(("Урон по боссам".to_string(), format!("+{:.0}%", self.boss_damage_pct)));
        }
        if self.armor_pierce_pct > 0.0 {
            lines.push(("Пробитие брони".to_string(), format!("+{:.0}%", self.armor_pierce_pct)));
        }
        if self.splash_radius_pct > 0.0 {
            lines.push(("Радиус сплэша".to_string(), format!("+{:.0}%", self.splash_radius_pct)));
        }
        if self.extra_tesla_bounces > 0 {
            lines.push(("Цепи Тесла".to_string(), format!("+{}", self.extra_tesla_bounces)));
        }
        if self.ability_cd_pct > 0.0 || self.ability_power_pct > 0.0 {
            lines.push((
                "Способности".to_string(),
                format!("-{:.0}% КД · +{:.0}% сила", self.ability_cd_pct, self.ability_power_pct),
            ));
        }
        if self.drone_power_pct > 0.0 || self.extra_drone_salvo > 0 {
            lines.push((
                "Дроны и авиа".to_string(),
                format!("+{:.0}% · +{} залп", self.drone_power_pct, self.extra_drone_salvo),
            ));
        }
        if self.research_speed_pct > 0.0 {
            lines.push(("Скорость науки".to_string(), format!("+{:.0}%", self.research_speed_pct)));
        }
        if self.citadel_max_hp > 0 || self.breach_armor_pct > 0.0 || self.wave_hp_regen > 0 {
            lines.push((
                "Цитадель".to_string(),
                format!(
                    "+{} HP · -{:.0}% прорыв · +{}/волна",
                    self.citadel_max_hp, self.breach_armor_pct, self.wave_hp_regen
                ),
            ));
        }
        if self.slow_power_pct > 0.0 {
            lines.push(("Крио-замедление".to_string(), format!("+{:.0}%", self.slow_power_pct)));
        }
        if self.income_pct > 0.0 || self.flat_income > 0 {
            lines.push((
                "Пассивный доход".to_string(),
                format!("+{:.0}% · +{}/тик", self.income_pct, self.flat_income),
            ));
        }
        if self.farm_income_pct > 0.0 || self.extra_farm_limit > 0 {
            lines.push((
                "Фермы".to_string(),
                format!("+{:.0}% доход · +{} лимит", self.farm_income_pct, self.extra_farm_limit),
            ));
        }
        if self.tower_discount_pct > 0.0 || self.extra_tower_limit > 0 {
            lines.push((
                "Башни".to_string(),
                format!("-{:.0}% цена · +{} лимит", self.tower_discount_pct, self.extra_tower_limit),
            ));
        }
        if self.kill_bounty_pct > 0.0 || self.double_gold_chance_pct > 0.0 {
            lines.push((
                "Золото с врагов".to_string(),
                format!("+{:.0}% · {:.0}% х2 шанс", self.kill_bounty_pct, self.double_gold_chance_pct),
            ));
        }
        if self.sent_hp_pct > 0.0 || self.sent_speed_pct > 0.0 {
            lines.push((
                "Атака волнами".to_string(),
                format!("+{:.0}% HP · +{:.0}% скор.", self.sent_hp_pct, self.sent_speed_pct),
            ));
        }
        if self.superweapon_discount_pct > 0.0 {
            lines.push((
                "Супероружие".to_string(),
                format!("-{:.0}% стоимость", self.superweapon_discount_pct),
            ));
        }
        lines
    }
}

pub fn initial_constellation_vec() -> Vec<bool> {
    let mut v = vec![false; NUM_SKILL_NODES];
    v[0] = true;
    v
}

pub fn compute_skill_summary(unlocked: &[bool]) -> SkillSummary {
    let graph = skill_graph();
    let mut sum = SkillSummary::default();
    let len = graph.nodes.len();
    for i in 0..len {
        let on = i == 0 || unlocked.get(i).copied().unwrap_or(false);
        if on {
            sum.unlocked_count += 1;
            for &(m, val) in &graph.nodes[i].mods {
                sum.apply_mod(m, val);
            }
        }
    }
    sum
}

pub fn shortest_path_to_node(unlocked: &[bool], target: usize) -> Vec<u16> {
    let graph = skill_graph();
    if target >= graph.nodes.len() || target == 0 || unlocked.get(target).copied().unwrap_or(false) {
        return Vec::new();
    }
    let n = graph.nodes.len();
    let mut dist = vec![u32::MAX; n];
    let mut prev = vec![u16::MAX; n];
    let mut q = VecDeque::new();
    for i in 0..n {
        if i == 0 || unlocked.get(i).copied().unwrap_or(false) {
            dist[i] = 0;
            q.push_back(i as u16);
        }
    }
    while let Some(cur) = q.pop_front() {
        let c_idx = cur as usize;
        if c_idx == target {
            break;
        }
        for &nb in &graph.adj[c_idx] {
            let nb_idx = nb as usize;
            if dist[nb_idx] == u32::MAX {
                dist[nb_idx] = dist[c_idx] + 1;
                prev[nb_idx] = cur;
                q.push_back(nb);
            }
        }
    }
    if dist[target] == u32::MAX {
        return Vec::new();
    }
    let mut path = Vec::new();
    let mut cur = target as u16;
    while (cur as usize) < n && dist[cur as usize] > 0 {
        path.push(cur);
        cur = prev[cur as usize];
    }
    path.push(cur);
    path.reverse();
    path
}

fn polar(r: f32, deg: f32) -> (f32, f32) {
    let rad = deg.to_radians();
    (r * rad.cos(), r * rad.sin())
}

pub fn skill_graph() -> &'static SkillGraph {
    static GRAPH: OnceLock<SkillGraph> = OnceLock::new();
    GRAPH.get_or_init(build_skill_graph)
}

fn build_skill_graph() -> SkillGraph {
    let mut nodes = Vec::with_capacity(NUM_SKILL_NODES);
    let mut edges = Vec::with_capacity(240);

    // Node 0: Central Core Jewel
    nodes.push(SkillNode {
        id: 0,
        x: 0.0,
        y: 0.0,
        sector: SkillSector::Economy,
        tier: SkillNodeTier::Core,
        cost: 0,
        icon_kind: 9,
        name: "Ядро Бастиона",
        desc: "Центральный энергетический узел всех исследований эпохи. Отсюда расходятся шесть секторов развития.",
        mods: vec![
            (StatMod::TowerDamagePct, 4.0),
            (StatMod::FlatIncome, 2.0),
            (StatMod::CitadelMaxHp, 2.0),
        ],
    });

    // Helper closures for pushing nodes and bidirectional edges cleanly
    let mut add_node = |x: f32,
                        y: f32,
                        sector: SkillSector,
                        tier: SkillNodeTier,
                        cost: i32,
                        icon_kind: u8,
                        name: &'static str,
                        desc: &'static str,
                        mods: Vec<(StatMod, f32)>|
     -> u16 {
        let id = nodes.len() as u16;
        nodes.push(SkillNode {
            id,
            x,
            y,
            sector,
            tier,
            cost,
            icon_kind,
            name,
            desc,
            mods,
        });
        id
    };

    let connect = |edges: &mut Vec<SkillEdge>, a: u16, b: u16, arc_radius: Option<f32>| {
        edges.push(SkillEdge { a, b, arc_radius });
    };

    // Indices tracked per sector for clean cross-wiring
    let mut ring1_ids = [0u16; 6];
    let mut anchor_ids = [0u16; 6];
    let mut left_outer_arcs = [0u16; 6];
    let mut right_outer_arcs = [0u16; 6];
    let mut left_notables = [0u16; 6];
    let mut right_notables = [0u16; 6];
    let mut left_gates = [0u16; 6];
    let mut right_gates = [0u16; 6];
    let mut keystone_ids = [0u16; 6];

    // 1. Ring 1 Starters (ids 1..=6)
    for (s_idx, &sec) in SkillSector::ALL.iter().enumerate() {
        let a = sec.angle_deg();
        let (x, y) = polar(74.0, a);
        let (name, desc, mods) = match sec {
            SkillSector::Artillery => (
                "Калибровка стволов",
                "Первичная юстировка орудийных установок.",
                vec![(StatMod::TowerDamagePct, 4.0)],
            ),
            SkillSector::Energy => (
                "Импульсный контур",
                "Ускорение базового цикла подачи заряда.",
                vec![(StatMod::TowerSpeedPct, 4.0)],
            ),
            SkillSector::Robotics => (
                "Датчики наведения",
                "Расширение сектора слежения турелей.",
                vec![(StatMod::TowerRangePct, 4.0)],
            ),
            SkillSector::Bastion => (
                "Анкерные плиты",
                "Усиление внешнего контура Цитадели.",
                vec![(StatMod::CitadelMaxHp, 4.0)],
            ),
            SkillSector::Economy => (
                "Снабженческий канал",
                "Налаживает стабильный приток золотого резерва.",
                vec![(StatMod::FlatIncome, 3.0), (StatMod::IncomePct, 4.0)],
            ),
            SkillSector::Legion => (
                "Трофейный учёт",
                "Увеличивает сборы с уничтоженных целей.",
                vec![(StatMod::KillBountyPct, 5.0)],
            ),
        };
        let id = add_node(x, y, sec, SkillNodeTier::Minor, 45, s_idx as u8, name, desc, mods);
        ring1_ids[s_idx] = id;
        connect(&mut edges, 0, id, None);
    }
    for s_idx in 0..6 {
        connect(&mut edges, ring1_ids[s_idx], ring1_ids[(s_idx + 1) % 6], Some(74.0));
    }

    // 2. Build each Sector's Inner Wings, Anchor Hub, Double Wheels, Spine, and Sovereign Keystone
    for (s_idx, &sec) in SkillSector::ALL.iter().enumerate() {
        let a = sec.angle_deg();
        let starter = ring1_ids[s_idx];

        let (lx, ly) = polar(144.0, a - 18.0);
        let (rx, ry) = polar(144.0, a + 18.0);
        let (ax, ay) = polar(214.0, a);

        let (l_flank, r_flank, anchor) = match sec {
            SkillSector::Artillery => {
                let l = add_node(lx, ly, sec, SkillNodeTier::Minor, 75, 0, "Пристрелка", "Повышает точность поражения уязвимых мест.", vec![(StatMod::CritChancePct, 2.0), (StatMod::TowerDamagePct, 3.0)]);
                let r = add_node(rx, ry, sec, SkillNodeTier::Minor, 75, 0, "Бронебойные гильзы", "Увеличивает проникающую способность снарядов.", vec![(StatMod::ArmorPiercePct, 5.0), (StatMod::TowerDamagePct, 2.0)]);
                let c = add_node(ax, ay, sec, SkillNodeTier::Notable, 175, 0, "Батарея прорыва", "Мастер-узел артиллерийского сектора с крит-калибровкой.", vec![(StatMod::TowerDamagePct, 9.0), (StatMod::CritChancePct, 3.5), (StatMod::BossDamagePct, 10.0)]);
                (l, r, c)
            }
            SkillSector::Energy => {
                let l = add_node(lx, ly, sec, SkillNodeTier::Minor, 75, 1, "Быстрая перезарядка", "Охлаждает катушки командирских модулей.", vec![(StatMod::AbilityCdPct, 4.0)]);
                let r = add_node(rx, ry, sec, SkillNodeTier::Minor, 75, 1, "Сверхпроводник", "Снижает сопротивление в цепях башен.", vec![(StatMod::TowerSpeedPct, 5.0)]);
                let c = add_node(ax, ay, sec, SkillNodeTier::Notable, 175, 1, "Резонатор разряда", "Открывает цепную гармонику для башен и способностей.", vec![(StatMod::TowerSpeedPct, 9.0), (StatMod::AbilityPowerPct, 12.0), (StatMod::ExtraTeslaBounces, 1.0)]);
                (l, r, c)
            }
            SkillSector::Robotics => {
                let l = add_node(lx, ly, sec, SkillNodeTier::Minor, 75, 2, "Прошивка НИОКР", "Ускоряет обработку научных протоколов.", vec![(StatMod::ResearchSpeedPct, 8.0)]);
                let r = add_node(rx, ry, sec, SkillNodeTier::Minor, 75, 2, "Оптика дронов", "Усиливает оптические сенсоры и наведение.", vec![(StatMod::TowerRangePct, 4.0), (StatMod::DronePowerPct, 10.0)]);
                let c = add_node(ax, ay, sec, SkillNodeTier::Notable, 175, 2, "Автономный штаб", "Координирует дронов, авиаудары и научные расчёты.", vec![(StatMod::DronePowerPct, 22.0), (StatMod::ResearchSpeedPct, 14.0), (StatMod::TowerRangePct, 6.0)]);
                (l, r, c)
            }
            SkillSector::Bastion => {
                let l = add_node(lx, ly, sec, SkillNodeTier::Minor, 75, 3, "Криогенный контур", "Продлевает действие замораживающих полей.", vec![(StatMod::SlowPowerPct, 10.0)]);
                let r = add_node(rx, ry, sec, SkillNodeTier::Minor, 75, 3, "Титан-переборки", "Гасит удар при прорыве линии обороны.", vec![(StatMod::BreachArmorPct, 5.0), (StatMod::CitadelMaxHp, 3.0)]);
                let c = add_node(ax, ay, sec, SkillNodeTier::Notable, 175, 3, "Крио-Бастион", "Существенно укрепляет стены и ледяную защиту базы.", vec![(StatMod::CitadelMaxHp, 8.0), (StatMod::BreachArmorPct, 8.0), (StatMod::SlowPowerPct, 16.0)]);
                (l, r, c)
            }
            SkillSector::Economy => {
                let l = add_node(lx, ly, sec, SkillNodeTier::Minor, 75, 4, "Урожайные линии", "Увеличивает сбор золота со всех ферм.", vec![(StatMod::FarmIncomePct, 8.0)]);
                let r = add_node(rx, ry, sec, SkillNodeTier::Minor, 75, 4, "Оптимизация смет", "Снижает цену ферм и экономических улучшений.", vec![(StatMod::FarmDiscountPct, 4.0)]);
                let c = add_node(ax, ay, sec, SkillNodeTier::Notable, 175, 4, "Торговый Синдикат", "Мощный узел накопления капитала и расширения ферм.", vec![(StatMod::IncomePct, 10.0), (StatMod::FarmIncomePct, 14.0), (StatMod::ExtraFarmLimit, 1.0)]);
                (l, r, c)
            }
            SkillSector::Legion => {
                let l = add_node(lx, ly, sec, SkillNodeTier::Minor, 75, 5, "Модульный монтаж", "Снижает стоимость постройки и апгрейдов.", vec![(StatMod::TowerDiscountPct, 4.0)]);
                let r = add_node(rx, ry, sec, SkillNodeTier::Minor, 75, 5, "Осадная подготовка", "Увеличивает стойкость и темп наших отрядов.", vec![(StatMod::SentHpPct, 7.0), (StatMod::SentSpeedPct, 3.0)]);
                let c = add_node(ax, ay, sec, SkillNodeTier::Notable, 175, 5, "Полевой Гарнизон", "Позволяет разместить дополнительные башни и даёт трофеи.", vec![(StatMod::ExtraTowerLimit, 1.0), (StatMod::KillBountyPct, 10.0), (StatMod::TowerDiscountPct, 5.0)]);
                (l, r, c)
            }
        };
        anchor_ids[s_idx] = anchor;
        connect(&mut edges, starter, l_flank, None);
        connect(&mut edges, starter, r_flank, None);
        connect(&mut edges, l_flank, anchor, None);
        connect(&mut edges, r_flank, anchor, None);

        // Sector Double Wheels + Spine (9 nodes per sector)
        let (sx, sy) = polar(330.0, a);
        let (lex, ley) = polar(310.0, a - 13.0);
        let (lox, loy) = polar(374.0, a - 22.0);
        let (lix, liy) = polar(374.0, a - 10.0);
        let (lnx, lny) = polar(430.0, a - 17.0);

        let (rex, rey) = polar(310.0, a + 13.0);
        let (rix, riy) = polar(374.0, a + 10.0);
        let (rox, roy) = polar(374.0, a + 22.0);
        let (rnx, rny) = polar(430.0, a + 17.0);

        let (spine, l_ent, l_out, l_in, l_not, r_ent, r_in, r_out, r_not) = match sec {
            SkillSector::Artillery => (
                add_node(sx, sy, sec, SkillNodeTier::Minor, 150, 0, "Усиленный порох", "Прямая модернизация огневого тракта.", vec![(StatMod::TowerDamagePct, 5.0)]),
                add_node(lex, ley, sec, SkillNodeTier::Minor, 160, 0, "Критический прицел", "Повышает вероятность крит-попаданий.", vec![(StatMod::CritChancePct, 2.5)]),
                add_node(lox, loy, sec, SkillNodeTier::Minor, 210, 0, "Кумулятив", "Дополнительный урон тяжёлым целям.", vec![(StatMod::BossDamagePct, 8.0), (StatMod::ArmorPiercePct, 4.0)]),
                add_node(lix, liy, sec, SkillNodeTier::Minor, 210, 0, "Осколочный заряд", "Увеличивает поражающую силу критов.", vec![(StatMod::CritMultBonus, 0.15)]),
                add_node(lnx, lny, sec, SkillNodeTier::Notable, 340, 0, "Палач Боссов", "Колоссальный прирост критов и урона по Мега-боссам.", vec![(StatMod::CritChancePct, 4.5), (StatMod::CritMultBonus, 0.25), (StatMod::BossDamagePct, 20.0)]),
                add_node(rex, rey, sec, SkillNodeTier::Minor, 160, 0, "Фугасная волна", "Расширяет ударную волну взрывов.", vec![(StatMod::SplashRadiusPct, 10.0)]),
                add_node(rix, riy, sec, SkillNodeTier::Minor, 210, 0, "Баллистика", "Увеличивает огневую мощь и радиус.", vec![(StatMod::TowerDamagePct, 5.0), (StatMod::TowerRangePct, 4.0)]),
                add_node(rox, roy, sec, SkillNodeTier::Minor, 210, 0, "Термитный заряд", "Оплавляет броню тяжёлых машин.", vec![(StatMod::ArmorPiercePct, 8.0)]),
                add_node(rnx, rny, sec, SkillNodeTier::Notable, 340, 0, "Ковровая канонада", "Масштабное расширение сплэша и пробития.", vec![(StatMod::SplashRadiusPct, 22.0), (StatMod::TowerDamagePct, 10.0), (StatMod::ArmorPiercePct, 12.0)]),
            ),
            SkillSector::Energy => (
                add_node(sx, sy, sec, SkillNodeTier::Minor, 150, 1, "Сверхзаряд", "Ускоряет циклический отклик турелей.", vec![(StatMod::TowerSpeedPct, 5.0)]),
                add_node(lex, ley, sec, SkillNodeTier::Minor, 160, 1, "Ионизация дуги", "Подготавливает цепь для доп. прыжков.", vec![(StatMod::TowerSpeedPct, 4.0), (StatMod::TowerRangePct, 3.0)]),
                add_node(lox, loy, sec, SkillNodeTier::Minor, 210, 1, "Статический разгон", "Повышает темп стрельбы энергоустановок.", vec![(StatMod::TowerSpeedPct, 6.0)]),
                add_node(lix, liy, sec, SkillNodeTier::Minor, 210, 1, "Силовой импульс", "Увеличивает энергоотдачу каждого выстрела.", vec![(StatMod::TowerDamagePct, 5.0)]),
                add_node(lnx, lny, sec, SkillNodeTier::Notable, 340, 1, "Мастерство Теслы", "Разветвляет молнии на дополнительные цели.", vec![(StatMod::ExtraTeslaBounces, 1.0), (StatMod::TowerSpeedPct, 10.0), (StatMod::TowerDamagePct, 6.0)]),
                add_node(rex, rey, sec, SkillNodeTier::Minor, 160, 1, "Конденсаторы", "Ускоряет восстановление способностей.", vec![(StatMod::AbilityCdPct, 5.0)]),
                add_node(rix, riy, sec, SkillNodeTier::Minor, 210, 1, "Усилитель орбиты", "Добавляет мощность активным приказам.", vec![(StatMod::AbilityPowerPct, 12.0)]),
                add_node(rox, roy, sec, SkillNodeTier::Minor, 210, 1, "Терморегуляция", "Дополнительно снижает перезарядку навыков.", vec![(StatMod::AbilityCdPct, 6.0)]),
                add_node(rnx, rny, sec, SkillNodeTier::Notable, 340, 1, "Реактор «Аврора»", "Резко сокращает КД способностей и удешевляет орбитальный удар.", vec![(StatMod::AbilityCdPct, 10.0), (StatMod::AbilityPowerPct, 22.0), (StatMod::SuperweaponDiscountPct, 10.0)]),
            ),
            SkillSector::Robotics => (
                add_node(sx, sy, sec, SkillNodeTier::Minor, 150, 2, "Телеметрия", "Увеличивает зону покрытия всех систем.", vec![(StatMod::TowerRangePct, 5.0)]),
                add_node(lex, ley, sec, SkillNodeTier::Minor, 160, 2, "Роторные дроны", "Ускоряет наведение автономных дронов.", vec![(StatMod::DronePowerPct, 12.0)]),
                add_node(lox, loy, sec, SkillNodeTier::Minor, 210, 2, "Лазер-маркер", "Повышает точность и дальность стрельбы.", vec![(StatMod::TowerRangePct, 6.0), (StatMod::CritChancePct, 2.0)]),
                add_node(lix, liy, sec, SkillNodeTier::Minor, 210, 2, "Роевой алгоритм", "Повышает слаженность огня дронов и авиации.", vec![(StatMod::DronePowerPct, 16.0)]),
                add_node(lnx, lny, sec, SkillNodeTier::Notable, 340, 2, "Авианосный рой", "Добавляет дополнительный боевой дрон-залп.", vec![(StatMod::ExtraDroneSalvo, 1.0), (StatMod::DronePowerPct, 25.0)]),
                add_node(rex, rey, sec, SkillNodeTier::Minor, 160, 2, "Вычислители", "Ускоряет исследование технологий эпохи.", vec![(StatMod::ResearchSpeedPct, 10.0)]),
                add_node(rix, riy, sec, SkillNodeTier::Minor, 210, 2, "Нейро-лаборатория", "Синергия скорости науки и темпа стрельбы.", vec![(StatMod::ResearchSpeedPct, 10.0), (StatMod::TowerSpeedPct, 4.0)]),
                add_node(rox, roy, sec, SkillNodeTier::Minor, 210, 2, "Сканеры вектора", "Дальномерная калибровка дальних башен.", vec![(StatMod::TowerRangePct, 7.0)]),
                add_node(rnx, rny, sec, SkillNodeTier::Notable, 340, 2, "Квантовый НИОКР", "Мощное ускорение науки и максимальной дальности.", vec![(StatMod::ResearchSpeedPct, 22.0), (StatMod::TowerRangePct, 12.0), (StatMod::CritChancePct, 3.0)]),
            ),
            SkillSector::Bastion => (
                add_node(sx, sy, sec, SkillNodeTier::Minor, 150, 3, "Усиленный бункер", "Укрепляет несущие стены Цитадели.", vec![(StatMod::CitadelMaxHp, 5.0)]),
                add_node(lex, ley, sec, SkillNodeTier::Minor, 160, 3, "Морозная волна", "Усиливает действие крио-башен и способностей.", vec![(StatMod::SlowPowerPct, 12.0)]),
                add_node(lox, loy, sec, SkillNodeTier::Minor, 210, 3, "Абсолютный ноль", "Существенно продлевает время заморозки врагов.", vec![(StatMod::SlowPowerPct, 15.0)]),
                add_node(lix, liy, sec, SkillNodeTier::Minor, 210, 3, "Иней на броне", "Крио-поля дополнительно помогают огню по целям.", vec![(StatMod::SlowPowerPct, 10.0), (StatMod::TowerDamagePct, 4.0)]),
                add_node(lnx, lny, sec, SkillNodeTier::Notable, 340, 3, "Ледяной монолит", "Враги увязают на пути под мощным крио-покровом.", vec![(StatMod::SlowPowerPct, 28.0), (StatMod::AbilityPowerPct, 12.0), (StatMod::TowerDamagePct, 6.0)]),
                add_node(rex, rey, sec, SkillNodeTier::Minor, 160, 3, "Стальные бастионы", "Уменьшает получаемый урон при прорыве врага.", vec![(StatMod::BreachArmorPct, 6.0)]),
                add_node(rix, riy, sec, SkillNodeTier::Minor, 210, 3, "Силовой купол", "Добавляет запас прочности Цитадели.", vec![(StatMod::CitadelMaxHp, 7.0)]),
                add_node(rox, roy, sec, SkillNodeTier::Minor, 210, 3, "Авто-ремонтники", "Увеличивает живучесть между волнами.", vec![(StatMod::WaveHpRegen, 1.0)]),
                add_node(rnx, rny, sec, SkillNodeTier::Notable, 340, 3, "Живая Цитадель", "Регенерирует HP после каждой волны и гасит урон.", vec![(StatMod::CitadelMaxHp, 12.0), (StatMod::WaveHpRegen, 2.0), (StatMod::BreachArmorPct, 10.0)]),
            ),
            SkillSector::Economy => (
                add_node(sx, sy, sec, SkillNodeTier::Minor, 150, 4, "Банковский клиринг", "Увеличивает процентный приток казны.", vec![(StatMod::IncomePct, 7.0)]),
                add_node(lex, ley, sec, SkillNodeTier::Minor, 160, 4, "Гидропоника", "Повышает производительность аграрных комплексов.", vec![(StatMod::FarmIncomePct, 10.0)]),
                add_node(lox, loy, sec, SkillNodeTier::Minor, 210, 4, "Дешёвые модули", "Снижает цену постройки и улучшения ферм.", vec![(StatMod::FarmDiscountPct, 6.0)]),
                add_node(lix, liy, sec, SkillNodeTier::Minor, 210, 4, "Сверх-урожай", "Дополнительно повышает выход золота с ферм.", vec![(StatMod::FarmIncomePct, 12.0)]),
                add_node(lnx, lny, sec, SkillNodeTier::Notable, 340, 4, "Агроимперия", "Расширяет лимит ферм и резко поднимает их сбор.", vec![(StatMod::ExtraFarmLimit, 1.0), (StatMod::FarmIncomePct, 22.0), (StatMod::FarmDiscountPct, 6.0)]),
                add_node(rex, rey, sec, SkillNodeTier::Minor, 160, 4, "Казначейство", "Добавляет фиксированный прирост золота/тик.", vec![(StatMod::FlatIncome, 6.0)]),
                add_node(rix, riy, sec, SkillNodeTier::Minor, 210, 4, "Логистика грузов", "Повышает ценность ящиков снабжения на карте.", vec![(StatMod::DropValuePct, 25.0)]),
                add_node(rox, roy, sec, SkillNodeTier::Minor, 210, 4, "Переработка", "Возвращает больше золота при разборе башен.", vec![(StatMod::SellRefundBonusPct, 5.0)]),
                add_node(rnx, rny, sec, SkillNodeTier::Notable, 340, 4, "Золотой Резерв", "Высокий пассивный доход и выгодный разбор башен.", vec![(StatMod::IncomePct, 16.0), (StatMod::FlatIncome, 12.0), (StatMod::SellRefundBonusPct, 8.0)]),
            ),
            SkillSector::Legion => (
                add_node(sx, sy, sec, SkillNodeTier::Minor, 150, 5, "Наградной лист", "Повышает доход за уничтожение врагов.", vec![(StatMod::KillBountyPct, 7.0)]),
                add_node(lex, ley, sec, SkillNodeTier::Minor, 160, 5, "Бронеплиты десанта", "Увеличивает здоровье отправляемых бойцов.", vec![(StatMod::SentHpPct, 10.0)]),
                add_node(lox, loy, sec, SkillNodeTier::Minor, 210, 5, "Турбо-марш", "Ускоряет движение наших отрядов на базе врага.", vec![(StatMod::SentSpeedPct, 6.0)]),
                add_node(lix, liy, sec, SkillNodeTier::Minor, 210, 5, "Штурмовая закалка", "Усиливает живучесть отправляемой волны.", vec![(StatMod::SentHpPct, 12.0)]),
                add_node(lnx, lny, sec, SkillNodeTier::Notable, 340, 5, "Штурмовой авангард", "Сокрушительные волны с повышенным HP и скоростью.", vec![(StatMod::SentHpPct, 22.0), (StatMod::SentSpeedPct, 10.0), (StatMod::BossDamagePct, 10.0)]),
                add_node(rex, rey, sec, SkillNodeTier::Minor, 160, 5, "Оружейная сборка", "Снижает цену всех башен и апгрейдов.", vec![(StatMod::TowerDiscountPct, 4.0)]),
                add_node(rix, riy, sec, SkillNodeTier::Minor, 210, 5, "Инкассация", "Шанс получить двойную награду за фраг.", vec![(StatMod::DoubleGoldChancePct, 5.0)]),
                add_node(rox, roy, sec, SkillNodeTier::Minor, 210, 5, "Дополнительный слот", "Расширяет инженерный лимит башен.", vec![(StatMod::ExtraTowerLimit, 1.0)]),
                add_node(rnx, rny, sec, SkillNodeTier::Notable, 340, 5, "Цитадельная охота", "Крупный бонус золота за убийства и шанс x2 монет.", vec![(StatMod::KillBountyPct, 18.0), (StatMod::DoubleGoldChancePct, 7.0), (StatMod::TowerDiscountPct, 5.0)]),
            ),
        };

        left_outer_arcs[s_idx] = l_out;
        right_outer_arcs[s_idx] = r_out;
        left_notables[s_idx] = l_not;
        right_notables[s_idx] = r_not;

        // Connect Sector Anchor -> Wheel Entries & Spine -> Arcs -> Wheel Notables
        connect(&mut edges, anchor, spine, None);
        connect(&mut edges, anchor, l_ent, None);
        connect(&mut edges, anchor, r_ent, None);
        connect(&mut edges, l_ent, l_out, None);
        connect(&mut edges, l_ent, l_in, None);
        connect(&mut edges, l_out, l_not, None);
        connect(&mut edges, l_in, l_not, None);
        connect(&mut edges, spine, l_in, None);
        connect(&mut edges, spine, r_in, None);
        connect(&mut edges, r_ent, r_in, None);
        connect(&mut edges, r_ent, r_out, None);
        connect(&mut edges, r_in, r_not, None);
        connect(&mut edges, r_out, r_not, None);

        // 3. Outer Keystone Gates & Sovereign Keystone (3 nodes per sector)
        let (lgx, lgy) = polar(492.0, a - 9.0);
        let (rgx, rgy) = polar(492.0, a + 9.0);
        let (kx, ky) = polar(558.0, a);

        let (lg_node, rg_node, ks_node) = match sec {
            SkillSector::Artillery => (
                add_node(lgx, lgy, sec, SkillNodeTier::Minor, 460, 0, "Атомный детонатор", "Готовит орудия к предельному разгону крита.", vec![(StatMod::CritMultBonus, 0.20), (StatMod::TowerDamagePct, 6.0)]),
                add_node(rgx, rgy, sec, SkillNodeTier::Minor, 460, 0, "Пробитие титана", "Прошивает любую броню врагов и боссов.", vec![(StatMod::ArmorPiercePct, 10.0), (StatMod::BossDamagePct, 10.0)]),
                add_node(kx, ky, sec, SkillNodeTier::Keystone, 1650, 0, "Протокол «Сверхновая»", "Вершина огневой мощи: сокрушительные криты, урон башен и осадный урон по боссам.", vec![(StatMod::TowerDamagePct, 28.0), (StatMod::CritChancePct, 10.0), (StatMod::CritMultBonus, 0.45), (StatMod::BossDamagePct, 35.0)]),
            ),
            SkillSector::Energy => (
                add_node(lgx, lgy, sec, SkillNodeTier::Minor, 460, 1, "Сверхпроводимость", "Синхронизирует разряды на максимальной частоте.", vec![(StatMod::TowerSpeedPct, 7.0), (StatMod::ExtraTeslaBounces, 1.0)]),
                add_node(rgx, rgy, sec, SkillNodeTier::Minor, 460, 1, "Нулевая точка", "Резко сокращает время восстановления приказов.", vec![(StatMod::AbilityCdPct, 8.0), (StatMod::AbilityPowerPct, 12.0)]),
                add_node(kx, ky, sec, SkillNodeTier::Keystone, 1650, 1, "Сердце Энергосети", "Невероятный темп огня, +2 дуги Тесла, ускорение навыков и мощь способностей.", vec![(StatMod::TowerSpeedPct, 24.0), (StatMod::ExtraTeslaBounces, 2.0), (StatMod::AbilityCdPct, 15.0), (StatMod::AbilityPowerPct, 35.0)]),
            ),
            SkillSector::Robotics => (
                add_node(lgx, lgy, sec, SkillNodeTier::Minor, 460, 2, "Тактический рой", "Усиливает все беспилотные и авиационные удары.", vec![(StatMod::DronePowerPct, 25.0)]),
                add_node(rgx, rgy, sec, SkillNodeTier::Minor, 460, 2, "Гипер-вычисления", "Максимальное ускорение исследований и радиуса.", vec![(StatMod::ResearchSpeedPct, 16.0), (StatMod::TowerRangePct, 7.0)]),
                add_node(kx, ky, sec, SkillNodeTier::Keystone, 1650, 2, "Рой Автоматонов", "Дополнительный дрон-залп, сокрушительная авиация, +22% дальности и +35% к науке.", vec![(StatMod::TowerRangePct, 22.0), (StatMod::ExtraDroneSalvo, 1.0), (StatMod::DronePowerPct, 65.0), (StatMod::ResearchSpeedPct, 35.0)]),
            ),
            SkillSector::Bastion => (
                add_node(lgx, lgy, sec, SkillNodeTier::Minor, 460, 3, "Абсолютный щит", "Снижает проходящий по базе урон и усиливает крио.", vec![(StatMod::SlowPowerPct, 18.0), (StatMod::BreachArmorPct, 8.0)]),
                add_node(rgx, rgy, sec, SkillNodeTier::Minor, 460, 3, "Реактивный панцирь", "Мощное повышение прочности и регенерации базы.", vec![(StatMod::CitadelMaxHp, 10.0), (StatMod::WaveHpRegen, 1.0)]),
                add_node(kx, ky, sec, SkillNodeTier::Keystone, 1650, 3, "Несокрушимый Бастион", "Огромный запас HP Цитадели, блок прорыва, регенерация и ледяная защита.", vec![(StatMod::CitadelMaxHp, 20.0), (StatMod::BreachArmorPct, 18.0), (StatMod::WaveHpRegen, 2.0), (StatMod::SlowPowerPct, 30.0)]),
            ),
            SkillSector::Economy => (
                add_node(lgx, lgy, sec, SkillNodeTier::Minor, 460, 4, "Сверхприбыль", "Поднимает эффективность ферм и пассивной казны.", vec![(StatMod::IncomePct, 10.0), (StatMod::FarmIncomePct, 12.0)]),
                add_node(rgx, rgy, sec, SkillNodeTier::Minor, 460, 4, "Финансовый траст", "Оптовые скидки на постройку базы и ферм.", vec![(StatMod::TowerDiscountPct, 5.0), (StatMod::FarmDiscountPct, 6.0)]),
                add_node(kx, ky, sec, SkillNodeTier::Keystone, 1750, 4, "Золотая Монополия", "+2 лимит ферм, +30% к доходу ферм и пассивки, -10% к ценам и доп. возврат.", vec![(StatMod::IncomePct, 30.0), (StatMod::FarmIncomePct, 30.0), (StatMod::ExtraFarmLimit, 2.0), (StatMod::TowerDiscountPct, 6.0), (StatMod::FarmDiscountPct, 8.0)]),
            ),
            SkillSector::Legion => (
                add_node(lgx, lgy, sec, SkillNodeTier::Minor, 460, 5, "Мобилизация слотов", "Открывает место под новые оборонительные башни.", vec![(StatMod::ExtraTowerLimit, 1.0), (StatMod::KillBountyPct, 10.0)]),
                add_node(rgx, rgy, sec, SkillNodeTier::Minor, 460, 5, "Ударный кулак", "Штурмовые волны получают мощный бонус к HP.", vec![(StatMod::SentHpPct, 15.0), (StatMod::DoubleGoldChancePct, 6.0)]),
                add_node(kx, ky, sec, SkillNodeTier::Keystone, 1750, 5, "Верховный Легион", "+3 к лимиту башен, +25% золота за врагов, 12% шанс х2 и усиление десанта.", vec![(StatMod::ExtraTowerLimit, 3.0), (StatMod::KillBountyPct, 25.0), (StatMod::DoubleGoldChancePct, 12.0), (StatMod::SentHpPct, 25.0), (StatMod::SentSpeedPct, 12.0)]),
            ),
        };
        left_gates[s_idx] = lg_node;
        right_gates[s_idx] = rg_node;
        keystone_ids[s_idx] = ks_node;

        connect(&mut edges, l_not, lg_node, None);
        connect(&mut edges, r_not, rg_node, None);
        connect(&mut edges, lg_node, ks_node, None);
        connect(&mut edges, rg_node, ks_node, None);
    }

    // 4. Mid Orbital Ring Bridges (12 nodes: 2 per inter-sector gap at r = 264)
    // Plus 5. Inter-Sector Outer Rim Constellations (18 nodes: 2 rim bridges r = 496 + 1 Hybrid Capstone Notable r = 540)
    for s_idx in 0..6 {
        let next_idx = (s_idx + 1) % 6;
        let sec = SkillSector::ALL[s_idx];
        let next_sec = SkillSector::ALL[next_idx];
        let a = sec.angle_deg();

        let (m1x, m1y) = polar(264.0, a + 20.0);
        let (m2x, m2y) = polar(264.0, a + 40.0);

        let (m1_name, m1_mods, m2_name, m2_mods, h_name, h_desc, h_mods) = match s_idx {
            0 => (
                "Огневой форсаж",
                vec![(StatMod::TowerDamagePct, 4.0), (StatMod::TowerSpeedPct, 4.0)],
                "Плазменные катушки",
                vec![(StatMod::CritChancePct, 2.0), (StatMod::AbilityPowerPct, 8.0)],
                "Солнечная дуга",
                "Синтез артиллерии и энергетики: критические цепные удары и мощь залпа.",
                vec![(StatMod::TowerDamagePct, 12.0), (StatMod::TowerSpeedPct, 12.0), (StatMod::CritChancePct, 5.0), (StatMod::SuperweaponDiscountPct, 15.0)],
            ),
            1 => (
                "Сетевой ретранслятор",
                vec![(StatMod::TowerSpeedPct, 5.0), (StatMod::TowerRangePct, 4.0)],
                "Авто-калибровка",
                vec![(StatMod::DronePowerPct, 14.0), (StatMod::AbilityCdPct, 4.0)],
                "Орбитальный узел",
                "Энерго-роботизированный комплекс дальнего поражения и дронов.",
                vec![(StatMod::TowerRangePct, 14.0), (StatMod::DronePowerPct, 30.0), (StatMod::AbilityCdPct, 8.0), (StatMod::SuperweaponDiscountPct, 15.0)],
            ),
            2 => (
                "Ремонтные дроны",
                vec![(StatMod::ResearchSpeedPct, 8.0), (StatMod::CitadelMaxHp, 4.0)],
                "Крио-сенсоры",
                vec![(StatMod::SlowPowerPct, 10.0), (StatMod::TowerRangePct, 4.0)],
                "Страж-Автоматон",
                "Объединяет автономную оборону и прочность ледяного бастиона.",
                vec![(StatMod::CitadelMaxHp, 12.0), (StatMod::WaveHpRegen, 2.0), (StatMod::SlowPowerPct, 18.0), (StatMod::DronePowerPct, 25.0)],
            ),
            3 => (
                "Укреплённые амбары",
                vec![(StatMod::BreachArmorPct, 5.0), (StatMod::FarmIncomePct, 8.0)],
                "Резервные фонды",
                vec![(StatMod::FlatIncome, 5.0), (StatMod::CitadelMaxHp, 5.0)],
                "Цитадель Процветания",
                "Защита тыла и дополнительные фермы на укреплённой базе.",
                vec![(StatMod::ExtraFarmLimit, 1.0), (StatMod::IncomePct, 16.0), (StatMod::CitadelMaxHp, 10.0), (StatMod::BreachArmorPct, 8.0)],
            ),
            4 => (
                "Военный налог",
                vec![(StatMod::KillBountyPct, 7.0), (StatMod::IncomePct, 6.0)],
                "Конвейер заводов",
                vec![(StatMod::TowerDiscountPct, 4.0), (StatMod::FarmDiscountPct, 4.0)],
                "Военно-промышленный трест",
                "Превращает золотой поток в дополнительные башни и трофеи.",
                vec![(StatMod::ExtraTowerLimit, 2.0), (StatMod::KillBountyPct, 18.0), (StatMod::DoubleGoldChancePct, 8.0), (StatMod::TowerDiscountPct, 7.0)],
            ),
            _ => (
                "Осадные чертежи",
                vec![(StatMod::SentHpPct, 8.0), (StatMod::BossDamagePct, 8.0)],
                "Тяжёлый калибр",
                vec![(StatMod::ArmorPiercePct, 6.0), (StatMod::SplashRadiusPct, 8.0)],
                "Триумф Натиска",
                "Союз гарнизона и артиллерии: максимальный урон по боссам и штурм.",
                vec![(StatMod::TowerDamagePct, 14.0), (StatMod::BossDamagePct, 22.0), (StatMod::SentHpPct, 18.0), (StatMod::ExtraTowerLimit, 1.0)],
            ),
        };

        let m1 = add_node(m1x, m1y, sec, SkillNodeTier::Minor, 115, s_idx as u8, m1_name, "Переходный узел внутреннего кольца.", m1_mods);
        let m2 = add_node(m2x, m2y, next_sec, SkillNodeTier::Minor, 115, next_idx as u8, m2_name, "Связующий узел смежного сектора.", m2_mods);

        connect(&mut edges, anchor_ids[s_idx], m1, Some(264.0));
        connect(&mut edges, m1, m2, Some(264.0));
        connect(&mut edges, m2, anchor_ids[next_idx], Some(264.0));

        // Outer Rim Bridges & Hybrid Capstone
        let (r1x, r1y) = polar(496.0, a + 21.0);
        let (r2x, r2y) = polar(496.0, a + 39.0);
        let (hx, hy) = polar(542.0, a + 30.0);

        let r1 = add_node(r1x, r1y, sec, SkillNodeTier::Minor, 490, s_idx as u8, "Внешний мост I", "Соединяет созвездия по внешнему периметру.", vec![(StatMod::TowerDamagePct, 6.0), (StatMod::KillBountyPct, 6.0)]);
        let r2 = add_node(r2x, r2y, next_sec, SkillNodeTier::Minor, 490, next_idx as u8, "Внешний мост II", "Замыкает межсекторную дугу внешнего кольца.", vec![(StatMod::TowerSpeedPct, 6.0), (StatMod::DropValuePct, 20.0)]);
        let hyb = add_node(hx, hy, sec, SkillNodeTier::Notable, 820, 6, h_name, h_desc, h_mods);

        // Link outer rim cleanly to both sectors' outer arcs, wheel notables, and Keystone gates
        connect(&mut edges, right_outer_arcs[s_idx], r1, None);
        connect(&mut edges, right_notables[s_idx], r1, None);
        connect(&mut edges, left_outer_arcs[next_idx], r2, None);
        connect(&mut edges, left_notables[next_idx], r2, None);
        connect(&mut edges, r1, hyb, Some(520.0));
        connect(&mut edges, r2, hyb, Some(520.0));
        connect(&mut edges, right_gates[s_idx], r1, Some(494.0));
        connect(&mut edges, r2, left_gates[next_idx], Some(494.0));
    }

    let mut adj = vec![Vec::new(); nodes.len()];
    for e in &edges {
        let a = e.a as usize;
        let b = e.b as usize;
        if !adj[a].contains(&e.b) {
            adj[a].push(e.b);
        }
        if !adj[b].contains(&e.a) {
            adj[b].push(e.a);
        }
    }

    debug_assert_eq!(nodes.len(), NUM_SKILL_NODES);
    SkillGraph { nodes, edges, adj }
}
