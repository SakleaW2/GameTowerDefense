use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};

use crate::map::{
    bot_candidate_spots_with_players, check_free_placement_full, coop_lane_count, coop_waypoints,
    dual_waypoints, path_total_length, sample_path, tug_waypoints,
};
use crate::model::{
    econ_upgrade_cost, research_node_cost, tech_bonus_cost, BotDifficulty, Farm, GameMode,
    PlayerAction, PlayerId, PlayerState, TowerKind, UnitKind,
};
use crate::sim::GameSim;
use crate::skill_tree::skill_graph;

pub struct BotController {
    pub player: PlayerId,
    pub difficulty: BotDifficulty,
    timer: f32,
    rng: StdRng,
}

impl BotController {
    pub fn new(player: PlayerId, difficulty: BotDifficulty) -> Self {
        Self {
            player,
            difficulty,
            timer: 0.7,
            rng: StdRng::from_entropy(),
        }
    }

    pub fn update(&mut self, sim: &mut GameSim, dt: f32) {
        if sim.winner.is_some() {
            return;
        }
        if sim
            .players
            .get(self.player.index())
            .map_or(true, |p| p.eliminated)
        {
            return;
        }
        self.timer -= dt;
        if self.timer > 0.0 {
            return;
        }

        self.timer = match self.difficulty {
            BotDifficulty::Easy => self.rng.gen_range(1.9..2.9),
            BotDifficulty::Medium => self.rng.gen_range(1.10..1.70),
            BotDifficulty::Hard => self.rng.gen_range(0.52..0.86),
            BotDifficulty::Expert => self.rng.gen_range(0.28..0.46),
        };

        let me = &sim.players[self.player.index()];
        let gold = me.gold;
        let my_towers: Vec<_> = sim.towers.iter().filter(|t| t.owner == self.player).collect();
        let my_tower_count = my_towers.len();
        let threats = sim
            .units
            .iter()
            .filter(|u| {
                if sim.config.mode == GameMode::CoopVsAi {
                    true
                } else {
                    u.target_player == self.player
                }
            })
            .count();

        // 0a. Collect nearby supply drops on our arena (if any, weighted by bot sharpness)
        if let Some(drop) = sim
            .supply_drops
            .iter()
            .find(|d| d.arena == self.player || sim.config.mode == GameMode::CoopVsAi)
        {
            let pick_chance = match self.difficulty {
                BotDifficulty::Easy => 0.20,
                BotDifficulty::Medium => 0.45,
                BotDifficulty::Hard => 0.72,
                BotDifficulty::Expert => 0.90,
            };
            if self.rng.gen_bool(pick_chance) {
                let _ = sim.apply_action(
                    self.player,
                    PlayerAction::CollectDrop { drop_id: drop.id },
                );
                return;
            }
        }

        // 0b. Emergency base repair or economic investment when wave is under control
        if matches!(self.difficulty, BotDifficulty::Medium | BotDifficulty::Hard | BotDifficulty::Expert)
            && me.hp <= me.max_hp / 2
            && me.repair_cd <= 0.0
            && gold >= crate::model::base_repair_cost(sim.wave) as i64
        {
            let _ = sim.apply_action(self.player, PlayerAction::RepairBase);
            return;
        }
        if matches!(self.difficulty, BotDifficulty::Medium | BotDifficulty::Hard | BotDifficulty::Expert)
            && threats <= 3
            && my_tower_count >= 2
            && me.econ_level < 6
            && gold >= (econ_upgrade_cost(me.econ_level) + 50) as i64
            && self.rng.gen_bool(if matches!(self.difficulty, BotDifficulty::Hard | BotDifficulty::Expert) { 0.38 } else { 0.22 })
        {
            let _ = sim.apply_action(self.player, PlayerAction::UpgradeEconomy);
            return;
        }

        // 0b2. Build or upgrade Farm economic buildings when wave pressure is under control
        let my_farms: Vec<_> = sim.farms.iter().filter(|f| f.owner == self.player).collect();
        let desired_farms = match self.difficulty {
            BotDifficulty::Easy => 1,
            BotDifficulty::Medium => 2 + (sim.wave as usize / 6).min(2),
            BotDifficulty::Hard | BotDifficulty::Expert => 3 + (sim.wave as usize / 5).min(4),
        }
        .min(me.max_farms_limit(sim.config.mode));
        if my_tower_count >= 2 && threats <= 3 {
            // Try upgrading an existing Farm first once we have >=2 Farms
            if let Some(up_farm) = my_farms
                .iter()
                .filter_map(|f| Farm::upgrade_cost(f.level).map(|c| (f.id, f.level, c)))
                .filter(|&(_, _, cost)| gold >= (cost + 120) as i64)
                .min_by_key(|&(_, lv, _)| lv)
            {
                if self.rng.gen_bool(0.45) {
                    let _ = sim.apply_action(
                        self.player,
                        PlayerAction::UpgradeFarm { farm_id: up_farm.0 },
                    );
                    return;
                }
            }
            // Or build a new Farm Lv I (200g)
            if my_farms.len() < desired_farms
                && gold >= (Farm::build_cost() + 90) as i64
                && self.rng.gen_bool(0.40)
            {
                if let Some((fx, fy)) = self.pick_farm_spot(sim) {
                    let _ = sim.apply_action(self.player, PlayerAction::BuildFarm { x: fx, y: fy });
                    return;
                }
            }
        }

        // 0. Hard/Expert bots can cast tactical commander abilities under heavy wave pressure
        if matches!(self.difficulty, BotDifficulty::Hard | BotDifficulty::Expert) && threats >= 4 {
            let cur_w = sim.wave.max(1);
            if me.ability_cd[crate::model::AbilityKind::CryoStorm.index()] <= 0.0
                && gold >= crate::model::AbilityKind::CryoStorm.cost(cur_w) as i64
                && threats >= 6
            {
                let _ = sim.apply_action(
                    self.player,
                    PlayerAction::UseAbility(crate::model::AbilityKind::CryoStorm),
                );
                return;
            }
            if me.ability_cd[crate::model::AbilityKind::OrbitalStrike.index()] <= 0.0
                && gold >= crate::model::AbilityKind::OrbitalStrike.cost(cur_w) as i64
                && threats >= 5
            {
                let _ = sim.apply_action(
                    self.player,
                    PlayerAction::UseAbility(crate::model::AbilityKind::OrbitalStrike),
                );
                return;
            }
            if my_tower_count >= 4
                && me.ability_cd[crate::model::AbilityKind::TowerOverdrive.index()] <= 0.0
                && gold >= crate::model::AbilityKind::TowerOverdrive.cost(cur_w) as i64
                && threats >= 7
            {
                let _ = sim.apply_action(
                    self.player,
                    PlayerAction::UseAbility(crate::model::AbilityKind::TowerOverdrive),
                );
                return;
            }
        }

        // 0c. Start next 10-Branch Tech Tree study or Constellation Passive Node
        if me.active_tech.is_none() && threats < 6 && my_tower_count >= 1 {
            let branch_cands: Vec<crate::model::TechBranch> = crate::model::TechBranch::ALL
                .into_iter()
                .filter(|&b| me.can_start_branch(b))
                .collect();
            if !branch_cands.is_empty() {
                let pick = branch_cands[self.rng.gen_range(0..branch_cands.len())];
                let lv = me.branch_level(pick);
                if let Some(bcost) = pick.cost_for_level(lv, sim.config.mode) {
                    if gold >= (bcost + 50) as i64 && self.rng.gen_bool(0.55) {
                        let _ = sim.apply_action(self.player, PlayerAction::StartTechBranch(pick));
                        return;
                    }
                }
            }
        }
        if my_tower_count >= 2 && threats < 6 {
            let mut skill_cands: Vec<(usize, i64)> = skill_graph()
                .nodes
                .iter()
                .enumerate()
                .filter(|&(idx, _)| me.can_unlock_skill_node(idx))
                .filter_map(|(idx, _)| {
                    me.skill_node_cost(idx, sim.config.mode)
                        .filter(|&c| gold >= c + 70)
                        .map(|c| (idx, c))
                })
                .collect();
            if !skill_cands.is_empty() && self.rng.gen_bool(match self.difficulty {
                BotDifficulty::Easy => 0.14,
                BotDifficulty::Medium => 0.28,
                BotDifficulty::Hard => 0.48,
                BotDifficulty::Expert => 0.65,
            }) {
                skill_cands.sort_by_key(|&(_, c)| c);
                let top = skill_cands.len().min(6);
                let pick = skill_cands[self.rng.gen_range(0..top)].0;
                let _ = sim.apply_action(self.player, PlayerAction::UnlockSkillNode(pick as u16));
                return;
            }
        }
        let next_candidates: Vec<u8> = (1..=6).filter(|&t| me.can_unlock_tech(t)).collect();
        if !next_candidates.is_empty() {
            let pick = next_candidates[self.rng.gen_range(0..next_candidates.len())];
            if let Some(rcost) = research_node_cost(pick, sim.config.mode) {
                let min_towers_needed = (me.research_tier as usize).max(1);
                let enough_defense = my_tower_count >= min_towers_needed && threats < 6;
                if gold >= rcost as i64 && (enough_defense || gold >= (rcost + 80) as i64) {
                    let chance = match self.difficulty {
                        BotDifficulty::Easy => 0.35,
                        BotDifficulty::Medium => 0.65,
                        BotDifficulty::Hard | BotDifficulty::Expert => 0.90,
                    };
                    if self.rng.gen_bool(chance) {
                        let _ = sim.apply_action(self.player, PlayerAction::UnlockTech(pick));
                        return;
                    }
                }
            }
        }
        if matches!(self.difficulty, BotDifficulty::Medium | BotDifficulty::Hard | BotDifficulty::Expert)
            && my_tower_count >= 3
            && threats < 5
        {
            for tier in 1..=6u8 {
                if me.has_tech(tier) {
                    if let Some(bcost) = tech_bonus_cost(tier, me.bonus_level(tier), sim.config.mode) {
                        if gold >= (bcost + 60) as i64 && self.rng.gen_bool(0.32) {
                            let _ = sim.apply_action(self.player, PlayerAction::UpgradeTechBonus(tier));
                            return;
                        }
                    }
                }
            }
        }

        // 1. Prioritize upgrading existing towers if we have enough towers for current wave
        let max_t_lim = me.max_towers_limit(sim.config.mode);
        let desired_towers = match self.difficulty {
            BotDifficulty::Easy => 3 + (sim.wave as usize / 2),
            BotDifficulty::Medium => 4 + (sim.wave as usize),
            BotDifficulty::Hard => 5 + (sim.wave as usize),
            BotDifficulty::Expert => 6 + (sim.wave as usize),
        }
        .min(max_t_lim);

        if my_tower_count >= 2 && (threats > 0 || my_tower_count >= desired_towers || gold >= 180) {
            if let Some(up_id) = self.pick_upgrade_target(sim, gold) {
                let _ = sim.apply_action(self.player, PlayerAction::UpgradeTower { tower_id: up_id });
                return;
            }
        }

        // 2. Build an unlocked tower on a high-coverage free-placement spot
        if my_tower_count < max_t_lim
            && (my_tower_count < desired_towers || threats > my_tower_count * 2) {
            let kind = self.choose_tower_kind(me, my_tower_count, sim.wave);
            let req_cost = if sim.config.mode == GameMode::ChaosRandom {
                TowerKind::chaos_roll_cost(my_tower_count, sim.wave)
            } else {
                kind.dynamic_build_cost(my_tower_count, sim.wave)
            };
            if gold >= req_cost as i64 {
                if let Some((x, y)) = self.pick_best_spot(sim) {
                    let _ = sim.apply_action(
                        self.player,
                        PlayerAction::BuildTower { x, y, kind },
                    );
                    return;
                }
            }
        }

        // 3. In PvP / TugOfWar / Chaos / Triumvirate, launch calculated offensive pressure only when defense & reserves are solid
        if sim.config.mode.allows_sending() {
        let reserve_gold = if threats > 2 {
                match self.difficulty {
                    BotDifficulty::Easy | BotDifficulty::Medium => 180,
                    _ => 140,
                }
            } else if my_tower_count < 3 {
                140
            } else if matches!(self.difficulty, BotDifficulty::Easy | BotDifficulty::Medium) {
                120
            } else {
                80
            };
            if gold > reserve_gold as i64
                && self.rng.gen_bool(match self.difficulty {
                    BotDifficulty::Easy => 0.32,
                    BotDifficulty::Medium => 0.48,
                    BotDifficulty::Hard | BotDifficulty::Expert => 0.65,
                })
            {
                let unit = self.choose_send_unit(sim, gold - reserve_gold as i64);
                if let Some(kind) = unit {
                    let lane = if sim.config.mode == GameMode::TugOfWar {
                        self.rng.gen_range(0..=1)
                    } else if sim.config.mode == GameMode::Triumvirate {
                        if self.rng.gen_bool(0.75) { 0 } else { 1 }
                    } else {
                        0
                    };
                    let target = if sim.config.mode != GameMode::TugOfWar {
                        let alive: Vec<PlayerId> = sim
                            .players
                            .iter()
                            .filter(|p| p.id != self.player && !p.eliminated)
                            .map(|p| p.id)
                            .collect();
                        if alive.is_empty() {
                            None
                        } else {
                            Some(alive[self.rng.gen_range(0..alive.len())])
                        }
                    } else {
                        None
                    };
                    let _ = sim.apply_action(
                        self.player,
                        PlayerAction::SendUnit { kind, target, lane },
                    );
                    return;
                }
            }
        } else if sim.config.mode == GameMode::CoopVsAi
            && matches!(self.difficulty, BotDifficulty::Hard | BotDifficulty::Expert)
            && gold >= 350
            && my_tower_count >= 5
            && self.rng.gen_bool(0.18)
        {
            // Supportive Co-op bot shares spare gold with a teammate below 90g
            if let Some(needy) = sim
                .players
                .iter()
                .find(|p| p.id != self.player && !p.eliminated && p.gold < 90)
                .map(|p| p.id)
            {
                let _ = sim.apply_action(
                    self.player,
                    PlayerAction::TransferGold {
                        target: needy,
                        amount: 50,
                    },
                );
                return;
            }
        } else if matches!(self.difficulty, BotDifficulty::Hard | BotDifficulty::Expert)
            && my_tower_count >= 3
            && sim.wave_timer > 7.0
            && self.rng.gen_bool(0.2)
        {
            let _ = sim.apply_action(self.player, PlayerAction::CallNextWave);
        }
    }

    fn choose_tower_kind(
        &mut self,
        me: &PlayerState,
        current_count: usize,
        _wave: u32,
    ) -> TowerKind {
        let unlocked: Vec<TowerKind> = TowerKind::ALL
            .iter()
            .copied()
            .filter(|k| me.is_tower_unlocked(*k))
            .collect();
        if unlocked.is_empty() {
            return TowerKind::Rapid;
        }
        unlocked[current_count % unlocked.len()]
    }

    fn pick_upgrade_target(&mut self, sim: &GameSim, gold: i64) -> Option<u32> {
        let max_lv = sim.players[self.player.index()].max_tower_level();
        let mut candidates: Vec<(u32, i32, u32)> = sim
            .towers
            .iter()
            .filter(|t| t.owner == self.player && t.level < max_lv)
            .filter_map(|t| {
                t.kind
                    .upgrade_cost(t.level)
                    .filter(|&c| (c as i64) <= gold)
                    .map(|c| (t.id, c, t.kills))
            })
            .collect();
        if candidates.is_empty() {
            return None;
        }
        candidates.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.1.cmp(&b.1)));
        Some(candidates[0].0)
    }

    fn pick_best_spot(&mut self, sim: &GameSim) -> Option<(f32, f32)> {
        let mode = sim.config.mode;
        let layout = sim.config.layout;
        let n_players = sim.players.len();
        let candidates = bot_candidate_spots_with_players(mode, layout, n_players, self.player);
        let mut road_samples: Vec<(f32, f32)> = Vec::new();
        let paths: Vec<Vec<(f32, f32)>> = match mode {
            GameMode::TugOfWar => vec![
                tug_waypoints(0, self.player),
                tug_waypoints(1, self.player),
            ],
            GameMode::CoopVsAi => (0..coop_lane_count(n_players))
                .map(|l| coop_waypoints(n_players, l))
                .collect(),
            _ => vec![dual_waypoints(layout, self.player)],
        };
        for pts in &paths {
            let total = path_total_length(pts);
            let mut d = 0.25_f32;
            while d < total {
                let (rx, ry, _) = sample_path(pts, d);
                road_samples.push((rx, ry));
                d += 0.65;
            }
        }

        let mut scored: Vec<(f32, f32, f32)> = candidates
            .into_iter()
            .filter(|&(x, y)| {
                check_free_placement_full(
                    mode,
                    layout,
                    n_players,
                    self.player,
                    x,
                    y,
                    &sim.towers,
                    &sim.farms,
                )
                .is_ok()
            })
            .map(|(x, y)| {
                let score: f32 = road_samples
                    .iter()
                    .filter_map(|&(rx, ry)| {
                        let d2 = (rx - x) * (rx - x) + (ry - y) * (ry - y);
                        if d2 <= 2.7 * 2.7 {
                            Some(3.0 - d2.sqrt() * 0.6)
                        } else {
                            None
                        }
                    })
                    .sum();
                (x, y, score)
            })
            .collect();

        if scored.is_empty() {
            return None;
        }
        scored.sort_by(|a, b| b.2.total_cmp(&a.2));
        let top_n = match self.difficulty {
            BotDifficulty::Easy => scored.len().min(14),
            BotDifficulty::Medium => scored.len().min(6),
            BotDifficulty::Hard => scored.len().min(3),
            BotDifficulty::Expert => 1,
        };
        let pick = self.rng.gen_range(0..top_n);
        Some((scored[pick].0, scored[pick].1))
    }

    fn pick_farm_spot(&mut self, sim: &GameSim) -> Option<(f32, f32)> {
        let mode = sim.config.mode;
        let layout = sim.config.layout;
        let n_players = sim.players.len();
        let candidates = bot_candidate_spots_with_players(mode, layout, n_players, self.player);
        let paths: Vec<Vec<(f32, f32)>> = match mode {
            GameMode::TugOfWar => vec![
                tug_waypoints(0, self.player),
                tug_waypoints(1, self.player),
            ],
            GameMode::CoopVsAi => (0..coop_lane_count(n_players))
                .map(|l| coop_waypoints(n_players, l))
                .collect(),
            _ => vec![dual_waypoints(layout, self.player)],
        };
        let mut road_samples: Vec<(f32, f32)> = Vec::new();
        for pts in &paths {
            let total = path_total_length(pts);
            let mut d = 0.35_f32;
            while d < total {
                let (rx, ry, _) = sample_path(pts, d);
                road_samples.push((rx, ry));
                d += 0.85;
            }
        }
        // Prefer spots away from chokepoints so turrets keep prime road coverage
        let mut scored: Vec<(f32, f32, f32)> = candidates
            .into_iter()
            .filter(|&(x, y)| {
                check_free_placement_full(
                    mode,
                    layout,
                    n_players,
                    self.player,
                    x,
                    y,
                    &sim.towers,
                    &sim.farms,
                )
                .is_ok()
            })
            .map(|(x, y)| {
                let min_d = road_samples
                    .iter()
                    .map(|&(rx, ry)| (x - rx).hypot(y - ry))
                    .fold(99.0_f32, f32::min);
                (x, y, min_d + self.rng.gen_range(0.0..0.35))
            })
            .collect();
        if scored.is_empty() {
            return None;
        }
        scored.sort_by(|a, b| b.2.total_cmp(&a.2));
        Some((scored[0].0, scored[0].1))
    }

    fn choose_send_unit(&mut self, sim: &GameSim, budget: i64) -> Option<UnitKind> {
        let wave = sim.wave;
        if self.difficulty == BotDifficulty::Easy && self.rng.gen_bool(0.55) {
            return None;
        }
        let can = |kind: UnitKind| -> bool {
            budget >= kind.dynamic_send_cost(wave) as i64
                && sim.can_send_unit_limit(self.player, kind)
        };
        if self.difficulty != BotDifficulty::Easy
            && wave >= 9
            && can(UnitKind::Overlord)
            && self.rng.gen_bool(0.32)
        {
            return Some(UnitKind::Overlord);
        }
        if wave >= 5 && can(UnitKind::Boss) && self.rng.gen_bool(0.45) {
            return Some(UnitKind::Boss);
        }
        if wave >= 6 && can(UnitKind::Specter) && self.rng.gen_bool(0.35) {
            return Some(UnitKind::Specter);
        }
        if wave >= 4 && can(UnitKind::Healer) && self.rng.gen_bool(0.30) {
            return Some(UnitKind::Healer);
        }
        if wave >= 3 && can(UnitKind::Runner) && self.rng.gen_bool(0.35) {
            return Some(UnitKind::Runner);
        }
        if wave >= 3 && can(UnitKind::Tank) && self.rng.gen_bool(0.45) {
            return Some(UnitKind::Tank);
        }
        if can(UnitKind::Swarm) && self.rng.gen_bool(0.35) {
            return Some(UnitKind::Swarm);
        }
        if can(UnitKind::Soldier) && self.rng.gen_bool(0.5) {
            return Some(UnitKind::Soldier);
        }
        if can(UnitKind::Scout) {
            return Some(UnitKind::Scout);
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::MatchConfig;
    use crate::theme::VisualTheme;

    #[test]
    fn test_bot_plays_all_3_modes() {
        for mode in GameMode::ALL {
            let mut sim = GameSim::new(MatchConfig {
                mode,
                theme: VisualTheme::Fantasy,
                layout: crate::model::MapLayout::Spiral,
                biome: crate::model::BiomeKind::Forest,
                player_names: vec!["P1".to_string(), "Bot".to_string()],
                starting_gold: 300,
                starting_hp: 20,
                time_limit: crate::model::MatchTimeLimit::None,
                player_skins: Vec::new(),
            });
            let mut bot = BotController::new(PlayerId::P2, BotDifficulty::Hard);
            for _ in 0..600 {
                bot.update(&mut sim, 1.0 / 60.0);
                sim.step(1.0 / 60.0);
            }
            assert!(
                sim.players[1].towers_built >= 1,
                "Bot should build towers in mode {:?}",
                mode
            );
        }
    }

    #[test]
    fn test_multi_bot_4_players() {
        let mut sim = GameSim::new(MatchConfig {
            mode: GameMode::PvpSend,
            theme: VisualTheme::SciFi,
            layout: crate::model::MapLayout::Zigzag,
            biome: crate::model::BiomeKind::Metropolis,
            player_names: vec![
                "P1".to_string(),
                "Bot2".to_string(),
                "Bot3".to_string(),
                "Bot4".to_string(),
            ],
            starting_gold: 320,
            starting_hp: 20,
            time_limit: crate::model::MatchTimeLimit::None,
            player_skins: Vec::new(),
        });
        let mut bots = vec![
            BotController::new(PlayerId(1), BotDifficulty::Hard),
            BotController::new(PlayerId(2), BotDifficulty::Medium),
            BotController::new(PlayerId(3), BotDifficulty::Hard),
        ];
        for _ in 0..600 {
            for b in &mut bots {
                b.update(&mut sim, 1.0 / 60.0);
            }
            sim.step(1.0 / 60.0);
        }
        for i in 1..4 {
            assert!(
                sim.players[i].towers_built >= 1,
                "Bot {} should build at least one tower",
                i
            );
        }
    }
}
