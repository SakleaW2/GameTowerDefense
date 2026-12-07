use crate::map::{
    bot_candidate_spots_with_players, check_free_placement_full, check_sandbox_placement,
    coop_citadel_pos, coop_lane_count, coop_waypoints, dual_waypoints, path_total_length,
    project_onto_polyline_dist, sample_path, sandbox_scaled_waypoints, tri_citadel_pos,
    tri_frontline_waypoints, tri_spoke_waypoints, tug_waypoints, DUAL_COLS, DUAL_ROWS, TRI_NEXUS,
    TUG_COLS, TUG_ROWS,
};
use crate::model::{
    base_repair_cost, econ_upgrade_cost, format_compact_hp, format_compact_tight, format_gold_i64,
    overlord_hp_for_wave, research_node_cost, tech_bonus_cost, tug_siege_status, wave_armor_bonus,
    wave_hp_multiplier, wave_reward_multiplier, wave_speed_multiplier, AbilityKind,
    ActiveSuperweapon, ActiveTechResearch, BiomeKind, ChaosEvent, DropKind, EffectKind, EnemyUnit,
    Farm, FloatingKind, FloatingText, GameMode, MapLayout, MatchConfig, PlayerAction, PlayerId,
    PlayerState, Projectile, SandboxCmd, SandboxObstacle, SandboxState, SandboxTileProp,
    SimSnapshot, SkinId, SupplyDrop, TargetPriority, TechBranch, Tower, TowerKind, UnitKind,
    VisualEffect, ECON_UPGRADE_GAIN, FARM_INCOME_INTERVAL, MAX_ACTIVE_SENT_BOSS,
    MAX_ACTIVE_SENT_MINIBOSS, MAX_ACTIVE_SENT_TOTAL, MAX_PLAYERS,
    MAX_TOWERS_PER_PLAYER, RESEARCH_TREE, SUPERWEAPON_COOLDOWN, SUPERWEAPON_PENALTY_SEC,
    SUPERWEAPON_WINDUP_SEC,
};
use crate::skill_tree::{initial_constellation_vec, skill_graph, StatMod, NUM_SKILL_NODES};
use crate::theme::VisualTheme;

const INCOME_INTERVAL: f32 = 6.0;

#[derive(Debug, Clone)]
struct PendingSpawn {
    delay: f32,
    target_player: PlayerId,
    sent_by: Option<PlayerId>,
    kind: UnitKind,
    lane: u8,
    hp_scale: f32,
    reward_scale: f32,
}

pub struct GameSim {
    pub config: MatchConfig,
    pub allow_early_wave: bool,
    pub elapsed: f32,
    pub wave: u32,
    pub wave_timer: f32,
    pub income_timer: f32,
    pub call_wave_cooldown: f32,
    pub chaos_event: ChaosEvent,
    pub players: Vec<PlayerState>,
    pub towers: Vec<Tower>,
    pub farms: Vec<Farm>,
    pub units: Vec<EnemyUnit>,
    pub projectiles: Vec<Projectile>,
    pub effects: Vec<VisualEffect>,
    pub floating_texts: Vec<FloatingText>,
    pub supply_drops: Vec<SupplyDrop>,
    pub active_superweapons: Vec<ActiveSuperweapon>,
    pub sandbox: Option<SandboxState>,
    pub winner: Option<PlayerId>,
    pub paused_by: Option<String>,
    pub paused_players: Vec<PlayerId>,
    pub tick: u64,
    next_id: u32,
    pending_spawns: Vec<PendingSpawn>,
    clash_spark_cd: f32,
    drop_spawn_timer: f32,
    chaos_seed: u64,
}

impl GameSim {
    pub fn new(config: MatchConfig) -> Self {
        let mut names = config.player_names.clone();
        match config.mode {
            GameMode::Triumvirate => {
                while names.len() < 3 {
                    names.push(format!("Соперник {}", names.len() + 1));
                }
                names.truncate(3);
            }
            GameMode::CoopVsAi => {
                while names.len() < 2 {
                    names.push(format!("Союзник {}", names.len() + 1));
                }
                names.truncate(5);
            }
            GameMode::RaceSurvival => {
                if names.is_empty() {
                    names.push("Игрок 1".to_string());
                }
                names.truncate(MAX_PLAYERS);
            }
            GameMode::Sandbox => {
                if names.is_empty() {
                    names.push("Полигон".to_string());
                }
                names.truncate(1);
            }
            _ => {
                while names.len() < 2 {
                    names.push(format!("Игрок {}", names.len() + 1));
                }
                names.truncate(MAX_PLAYERS);
            }
        }
        let n_players = names.len();
        let starting_hp = match config.mode {
            GameMode::TugOfWar => config.starting_hp.max(10).saturating_mul(50),
            GameMode::CoopVsAi => config.starting_hp.max(10).saturating_mul(2) + (n_players as i32) * 8,
            _ => config.starting_hp.max(10),
        };
        let starting_income: i64 = match config.mode {
            GameMode::RaceSurvival => 28,
            GameMode::ChaosRandom => 30,
            GameMode::CoopVsAi => 26,
            _ => 24,
        };
        let starting_gold: i64 = match config.mode {
            GameMode::TugOfWar => (config.starting_gold as i64 + 40).max(260),
            GameMode::ChaosRandom => (config.starting_gold as i64).max(220),
            GameMode::CoopVsAi => (config.starting_gold as i64).max(240),
            GameMode::Sandbox => 9_999_999,
            _ => (config.starting_gold as i64).max(120),
        };
        let prep_time = match config.mode {
            GameMode::TugOfWar => 4.5,
            GameMode::Sandbox => 15.0,
            _ => 6.0,
        };
        let allow_early_wave =
            matches!(config.mode, GameMode::RaceSurvival | GameMode::CoopVsAi | GameMode::Sandbox);
        let is_chaos = config.mode == GameMode::ChaosRandom;
        let sandbox = (config.mode == GameMode::Sandbox).then(SandboxState::default);

        let players: Vec<PlayerState> = names
            .into_iter()
            .enumerate()
            .map(|(idx, name)| PlayerState {
                id: PlayerId(idx as u8),
                name,
                gold: starting_gold,
                income: starting_income,
                hp: starting_hp,
                max_hp: starting_hp,
                eliminated: false,
                towers_built: 0,
                units_sent: 0,
                enemies_killed: 0,
                total_damage_dealt: 0,
                ability_cd: [0.0; 3],
                overdrive_timer: 0.0,
                econ_level: 0,
                repair_cd: 0.0,
                research_tier: if is_chaos { 6 } else { 0 },
                unlocked_techs: if is_chaos { [true; 6] } else { [false; 6] },
                tech_damage_bonus: [0; 6],
                infinite_damage_level: 0,
                branch_levels: [0; 10],
                constellation_unlocked: initial_constellation_vec(),
                active_tech: None,
                drone_timer: 0.0,
                aviation_timer: 0.0,
                special_pulse_timer: 0.0,
                superweapon_cd: 0.0,
                econ_penalty_timer: 0.0,
                superweapon_uses: 0,
                is_bot: false,
                disconnected: false,
                skin: config.player_skins.get(idx).copied().unwrap_or_default(),
            })
            .collect();

        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x9E37_79B9_7F4A_7C15)
            ^ (players.len() as u64).wrapping_mul(0x517C_C1B7_2722_0A95)
            | 1;

        Self {
            config,
            allow_early_wave,
            elapsed: 0.0,
            wave: 0,
            wave_timer: prep_time,
            income_timer: INCOME_INTERVAL,
            call_wave_cooldown: 0.0,
            chaos_event: ChaosEvent::None,
            players,
            towers: Vec::new(),
            farms: Vec::new(),
            units: Vec::new(),
            projectiles: Vec::new(),
            effects: Vec::new(),
            floating_texts: Vec::new(),
            supply_drops: Vec::new(),
            active_superweapons: Vec::new(),
            sandbox,
            winner: None,
            paused_by: None,
            paused_players: Vec::new(),
            tick: 0,
            next_id: 1,
            pending_spawns: Vec::new(),
            clash_spark_cd: 0.0,
            drop_spawn_timer: 11.5,
            chaos_seed: seed,
        }
    }

    fn next_rand(&mut self) -> u32 {
        let mut x = self.chaos_seed;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.chaos_seed = x;
        (x >> 16) as u32
    }

    fn alloc_id(&mut self) -> u32 {
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1).max(1);
        id
    }

    pub fn snapshot(&self) -> SimSnapshot {
        let mut pending_sent_counts = [[0u16; 3]; MAX_PLAYERS];
        for sp in &self.pending_spawns {
            if let Some(sender) = sp.sent_by {
                let idx = sender.index();
                if idx < MAX_PLAYERS {
                    pending_sent_counts[idx][0] = pending_sent_counts[idx][0].saturating_add(1);
                    if sp.kind == UnitKind::Boss {
                        pending_sent_counts[idx][1] = pending_sent_counts[idx][1].saturating_add(1);
                    } else if sp.kind == UnitKind::Overlord {
                        pending_sent_counts[idx][2] = pending_sent_counts[idx][2].saturating_add(1);
                    }
                }
            }
        }
        SimSnapshot {
            mode: self.config.mode,
            theme: self.config.theme,
            layout: self.config.layout,
            biome: self.config.biome,
            time_limit: self.config.time_limit,
            elapsed: self.elapsed,
            wave: self.wave,
            wave_timer: self.wave_timer,
            income_timer: self.income_timer,
            chaos_event: self.chaos_event,
            players: self.players.clone(),
            towers: self.towers.clone(),
            farms: self.farms.clone(),
            units: self.units.clone(),
            projectiles: self.projectiles.clone(),
            effects: self.effects.clone(),
            floating_texts: self.floating_texts.clone(),
            supply_drops: self.supply_drops.clone(),
            active_superweapons: self.active_superweapons.clone(),
            sandbox: self.sandbox.clone(),
            winner: self.winner,
            paused_by: self.paused_by.clone(),
            paused_players: self.paused_players.clone(),
            pending_sent_counts,
            tick: self.tick,
        }
    }

    /// Returns `(total_sent, miniboss_sent, boss_sent)` currently alive on battlefield or queued in spawns.
    pub fn active_sent_counts(&self, actor: PlayerId) -> (usize, usize, usize) {
        let mut total = 0usize;
        let mut mini = 0usize;
        let mut boss = 0usize;
        for u in &self.units {
            if u.sent_by == Some(actor) && u.hp > 0.0 {
                total += 1;
                if u.kind == UnitKind::Boss {
                    mini += 1;
                } else if u.kind == UnitKind::Overlord {
                    boss += 1;
                }
            }
        }
        for sp in &self.pending_spawns {
            if sp.sent_by == Some(actor) {
                total += 1;
                if sp.kind == UnitKind::Boss {
                    mini += 1;
                } else if sp.kind == UnitKind::Overlord {
                    boss += 1;
                }
            }
        }
        (total, mini, boss)
    }

    /// Checks whether `actor` can queue `kind` within simultaneous sent-unit caps (1 Boss, 5 Mini-Bosses, 10 Total).
    pub fn can_send_unit_limit(&self, actor: PlayerId, kind: UnitKind) -> bool {
        let (total, mini, boss) = self.active_sent_counts(actor);
        if total + kind.spawn_count() > MAX_ACTIVE_SENT_TOTAL {
            return false;
        }
        if kind == UnitKind::Boss && mini >= MAX_ACTIVE_SENT_MINIBOSS {
            return false;
        }
        if kind == UnitKind::Overlord && boss >= MAX_ACTIVE_SENT_BOSS {
            return false;
        }
        true
    }

    /// Smooth client-side visual prediction step (units, projectiles, particles, timers) run at 50-60 FPS between host snapshots.
    pub fn advance_snapshot_visuals(snap: &mut SimSnapshot, dt: f32) {
        if dt <= 0.0 || snap.winner.is_some() || snap.paused_by.is_some() || !snap.paused_players.is_empty() {
            return;
        }
        snap.elapsed += dt;
        snap.wave_timer = (snap.wave_timer - dt).max(0.0);
        snap.income_timer = (snap.income_timer - dt).max(0.0);

        for p in &mut snap.players {
            for cd in &mut p.ability_cd {
                *cd = (*cd - dt).max(0.0);
            }
            p.overdrive_timer = (p.overdrive_timer - dt).max(0.0);
            p.repair_cd = (p.repair_cd - dt).max(0.0);
            p.superweapon_cd = (p.superweapon_cd - dt).max(0.0);
            p.econ_penalty_timer = (p.econ_penalty_timer - dt).max(0.0);
            if let Some(tech) = &mut p.active_tech {
                tech.remaining_sec = (tech.remaining_sec - dt).max(0.0);
            }
        }
        for sw in &mut snap.active_superweapons {
            sw.windup_remaining = (sw.windup_remaining - dt).max(0.0);
        }
        for f in &mut snap.farms {
            if !snap.players.get(f.owner.index()).map_or(false, |p| p.eliminated) {
                f.harvest_timer = (f.harvest_timer - dt).max(0.05);
            }
        }
        for t in &mut snap.towers {
            t.muzzle_flash = (t.muzzle_flash - dt).max(0.0);
        }

        let mode = snap.mode;
        let layout = snap.layout;
        let players_len = snap.players.len();
        for u in &mut snap.units {
            u.hit_flash = (u.hit_flash - dt).max(0.0);
            if u.slow_timer > 0.0 {
                u.slow_timer = (u.slow_timer - dt).max(0.0);
                if u.slow_timer <= 0.0 {
                    u.slow_factor = 0.0;
                }
            }
            if u.in_combat || u.hp <= 0.0 {
                continue;
            }
            let pts = Self::resolve_waypoints(mode, layout, players_len, snap.sandbox.as_ref(), u.target_player, u.lane);
            let total_len = path_total_length(&pts);
            let raw_slow = if u.kind == UnitKind::Specter {
                let recon_reveal = snap.players.get(u.target_player.index()).map_or(false, |p| p.branch_level(TechBranch::Recon) >= 1);
                u.slow_factor * if recon_reveal { 0.85 } else { 0.60 }
            } else {
                u.slow_factor
            };
            let slow_mult = (1.0 - raw_slow).clamp(0.25, 1.0);
            u.path_dist = (u.path_dist + u.speed * slow_mult * dt).min(total_len);
            let (nx, ny, _) = sample_path(&pts, u.path_dist);
            u.x = nx;
            u.y = ny;
        }

        for proj in &mut snap.projectiles {
            if let Some(u) = snap.units.iter().find(|u| u.id == proj.target_id && u.hp > 0.0) {
                proj.last_tx = u.x;
                proj.last_ty = u.y;
            }
            let dx = proj.last_tx - proj.x;
            let dy = proj.last_ty - proj.y;
            let dist = (dx * dx + dy * dy).sqrt();
            let step_dist = proj.speed * dt;
            if dist > step_dist && dist > f32::EPSILON {
                proj.x += (dx / dist) * step_dist;
                proj.y += (dy / dist) * step_dist;
            } else {
                proj.x = proj.last_tx;
                proj.y = proj.last_ty;
            }
        }

        for e in &mut snap.effects {
            e.ttl -= dt;
        }
        snap.effects.retain(|e| e.ttl > 0.0);

        for ft in &mut snap.floating_texts {
            ft.ttl -= dt;
            ft.y -= 0.55 * dt;
        }
        snap.floating_texts.retain(|ft| ft.ttl > 0.0);

        for d in &mut snap.supply_drops {
            d.ttl = (d.ttl - dt).max(0.1);
        }
    }

    pub fn is_paused(&self) -> bool {
        !self.paused_players.is_empty()
    }

    fn sync_paused_by(&mut self) {
        let mut clean = Vec::with_capacity(self.paused_players.len());
        for &pid in &self.paused_players {
            let alive = self
                .players
                .get(pid.index())
                .map_or(false, |p| !p.eliminated);
            if alive && !clean.contains(&pid) {
                clean.push(pid);
            }
        }
        self.paused_players = clean;
        if self.paused_players.is_empty() {
            self.paused_by = None;
        } else {
            let names: Vec<&str> = self
                .paused_players
                .iter()
                .filter_map(|pid| self.players.get(pid.index()).map(|p| p.name.as_str()))
                .collect();
            self.paused_by = Some(names.join(", "));
        }
    }

    /// Server-authoritative pause ownership: only the player who paused can remove their own pause.
    pub fn set_pause_for(&mut self, actor: PlayerId, paused: bool) -> Result<(), &'static str> {
        if self.winner.is_some() {
            return Err("Матч уже завершён");
        }
        if self.players.get(actor.index()).map_or(true, |p| p.eliminated) {
            return Err("Выбывший игрок не может управлять паузой");
        }
        if paused {
            if !self.paused_players.contains(&actor) {
                self.paused_players.push(actor);
                self.sync_paused_by();
            }
            Ok(())
        } else if let Some(pos) = self.paused_players.iter().position(|&id| id == actor) {
            self.paused_players.remove(pos);
            self.sync_paused_by();
            Ok(())
        } else if !self.paused_players.is_empty() {
            Err("Паузу поставил другой игрок — снять её может только он")
        } else {
            Ok(())
        }
    }

    pub fn toggle_pause_for(&mut self, actor: PlayerId) -> Result<(), &'static str> {
        let mine = self.paused_players.contains(&actor);
        self.set_pause_for(actor, !mine)
    }

    pub fn clear_pause_for(&mut self, actor: PlayerId) {
        self.paused_players.retain(|&id| id != actor);
        self.sync_paused_by();
    }

    fn resolve_waypoints(
        mode: GameMode,
        layout: crate::model::MapLayout,
        players_len: usize,
        sandbox: Option<&SandboxState>,
        arena: PlayerId,
        lane: u8,
    ) -> Vec<(f32, f32)> {
        match mode {
            GameMode::TugOfWar => tug_waypoints(lane, arena),
            GameMode::CoopVsAi => coop_waypoints(players_len, lane as usize),
            GameMode::Triumvirate => {
                if lane >= 10 {
                    let sender = PlayerId(((lane - 10) as usize).min(2) as u8);
                    tri_frontline_waypoints(sender, arena)
                } else {
                    tri_spoke_waypoints(arena)
                }
            }
            GameMode::Sandbox if arena == PlayerId::P1 => {
                if let Some(sb) = sandbox {
                    let main_route = if sb.custom_waypoints.len() >= 2 {
                        sb.custom_waypoints.clone()
                    } else {
                        sandbox_scaled_waypoints(layout, sb.cols, sb.rows)
                    };
                    if lane >= 100 {
                        let p_idx = (lane - 100) as usize;
                        if let Some(&portal) = sb.extra_portals.get(p_idx) {
                            let cit = main_route.last().copied().unwrap_or((sb.cols as f32 - 2.0, sb.rows as f32 - 1.8));
                            return vec![portal, cit];
                        }
                    }
                    return main_route;
                }
                dual_waypoints(layout, arena)
            }
            _ => dual_waypoints(layout, arena),
        }
    }

    pub fn effective_waypoints(&self, arena: PlayerId, lane: u8) -> Vec<(f32, f32)> {
        Self::resolve_waypoints(
            self.config.mode,
            self.config.layout,
            self.players.len(),
            self.sandbox.as_ref(),
            arena,
            lane,
        )
    }

    fn arena_center_for(&self, _actor: PlayerId) -> (f32, f32) {
        match self.config.mode {
            GameMode::CoopVsAi => {
                let (cw, ch) = crate::map::coop_dimensions(self.players.len());
                (cw as f32 * 0.5, ch as f32 * 0.5)
            }
            GameMode::Triumvirate => TRI_NEXUS,
            _ => (DUAL_COLS as f32 * 0.5, DUAL_ROWS as f32 * 0.5),
        }
    }

    fn citadel_pos_for(&self, actor: PlayerId) -> (f32, f32) {
        match self.config.mode {
            GameMode::CoopVsAi => coop_citadel_pos(self.players.len()),
            GameMode::Triumvirate => tri_citadel_pos(actor),
            _ => dual_waypoints(self.config.layout, actor)
                .last()
                .copied()
                .unwrap_or((DUAL_COLS as f32 - 2.0, DUAL_ROWS as f32 - 1.8)),
        }
    }

    fn sync_sandbox_gold(&mut self) {
        if self.config.mode == GameMode::Sandbox {
            if self.sandbox.as_ref().is_some_and(|s| s.infinite_gold) {
                if let Some(p) = self.players.first_mut() {
                    p.gold = 9_999_999;
                }
            }
        }
    }

    fn try_sandbox_cmd(&mut self, actor: PlayerId, cmd: SandboxCmd) -> Result<(), &'static str> {
        if self.config.mode != GameMode::Sandbox {
            return Err("Команды Песочницы заблокированы вне режима Песочница");
        }
        if actor != PlayerId::P1 {
            return Err("Управление Песочницей доступно только игроку");
        }
        let Some(mut sb) = self.sandbox.take() else {
            return Err("Песочница не инициализирована");
        };

        let result: Result<(), &'static str> = match cmd {
            SandboxCmd::SetInfiniteGold(en) => {
                sb.infinite_gold = en;
                if let Some(p) = self.players.first_mut() {
                    p.gold = if en { 9_999_999 } else { p.gold.min(1_500) };
                }
                Ok(())
            }
            SandboxCmd::SetFreeInstantBuild(en) => {
                sb.free_instant_build = en;
                Ok(())
            }
            SandboxCmd::SetWaveFreeze(en) => {
                sb.wave_freeze = en;
                Ok(())
            }
            SandboxCmd::UnlockAllTech => {
                if let Some(p) = self.players.first_mut() {
                    p.branch_levels = [TechBranch::MAX_LEVEL; 10];
                    p.unlocked_techs = [true; 6];
                    p.tech_damage_bonus = [3; 6];
                    p.research_tier = 6;
                    p.constellation_unlocked = vec![true; NUM_SKILL_NODES];
                    p.active_tech = None;
                }
                Ok(())
            }
            SandboxCmd::UpgradeAllTowersMax => {
                for t in &mut self.towers {
                    if t.owner == PlayerId::P1 {
                        t.level = TowerKind::MAX_LEVEL;
                    }
                }
                Ok(())
            }
            SandboxCmd::ResizeGrid { cols, rows } => {
                sb.cols = cols.clamp(10, 28);
                sb.rows = rows.clamp(9, 24);
                let max_x = sb.cols as f32 - 0.5;
                let max_y = sb.rows as f32 - 0.5;
                self.towers.retain(|t| t.owner != PlayerId::P1 || (t.x <= max_x && t.y <= max_y));
                self.farms.retain(|f| f.owner != PlayerId::P1 || (f.x <= max_x && f.y <= max_y));
                sb.obstacles.retain(|o| o.x <= max_x && o.y <= max_y);
                sb.extra_portals.retain(|&(px, py)| px <= max_x && py <= max_y);
                Ok(())
            }
            SandboxCmd::PaintTile { x, y, kind } => {
                let gx = (x.floor() + 0.5).clamp(0.5, sb.cols as f32 - 0.5);
                let gy = (y.floor() + 0.5).clamp(0.5, sb.rows as f32 - 0.5);
                if kind == SandboxTileProp::Obstacle {
                    let busy_t = self.towers.iter().any(|t| t.owner == PlayerId::P1 && (t.x - gx).hypot(t.y - gy) < 0.72);
                    let busy_f = self.farms.iter().any(|f| f.owner == PlayerId::P1 && (f.x - gx).hypot(f.y - gy) < 0.72);
                    if busy_t || busy_f {
                        self.sandbox = Some(sb);
                        return Err("Клетка занята сооружением!");
                    }
                }
                sb.obstacles.retain(|o| (o.x - gx).hypot(o.y - gy) > 0.35);
                let id = self.alloc_id();
                sb.obstacles.push(SandboxObstacle { id, x: gx, y: gy, kind });
                Ok(())
            }
            SandboxCmd::RemoveTileAt { x, y } => {
                sb.obstacles.retain(|o| (o.x - x).hypot(o.y - y) > 0.78);
                Ok(())
            }
            SandboxCmd::ClearObstacles => {
                sb.obstacles.clear();
                Ok(())
            }
            SandboxCmd::SpawnUnitAt { kind, x, y, target } => {
                let target_pid = if target.index() < self.players.len() { target } else { PlayerId::P1 };
                self.sandbox = Some(sb);
                let route = self.effective_waypoints(target_pid, 0);
                let w = self.wave.max(1);
                let hp_scale = wave_hp_multiplier(w, true);
                let reward_scale = wave_reward_multiplier(w);
                let speed_mult = wave_speed_multiplier(w);
                let armor_bonus = wave_armor_bonus(w);
                let st = kind.base_stats();
                let max_hp = (st.max_hp * hp_scale).round();
                let path_dist = project_onto_polyline_dist(x, y, &route);
                let id = self.alloc_id();
                self.units.push(EnemyUnit {
                    id,
                    target_player: target_pid,
                    sent_by: None,
                    kind,
                    lane: 0,
                    x,
                    y,
                    path_dist,
                    hp: max_hp,
                    max_hp,
                    speed: st.speed * speed_mult,
                    armor: st.armor + armor_bonus,
                    kill_reward: (st.kill_reward as f32 * reward_scale).round().max(2.0) as i32,
                    base_damage: st.base_damage,
                    citadel_damage: st.citadel_damage,
                    melee_dps: st.melee_dps,
                    radius: st.radius,
                    slow_timer: 0.0,
                    slow_factor: 0.0,
                    hit_flash: 0.0,
                    in_combat: false,
                    poison_dps: 0.0,
                    poison_timer: 0.0,
                    armor_shred: 0.0,
                    heal_cd: if kind == UnitKind::Healer { 1.6 } else { 0.0 },
                });
                return Ok(());
            }
            SandboxCmd::SpawnWave(wave_num) => {
                self.wave = wave_num.clamp(1, 200).saturating_sub(1);
                self.sandbox = Some(sb);
                self.trigger_next_wave();
                return Ok(());
            }
            SandboxCmd::AddWaypoint { x, y } => {
                let cx = x.clamp(0.5, sb.cols as f32 - 0.5);
                let cy = y.clamp(0.5, sb.rows as f32 - 0.5);
                if sb.custom_waypoints.is_empty() {
                    let base_pts = sandbox_scaled_waypoints(self.config.layout, sb.cols, sb.rows);
                    if let Some(&first) = base_pts.first() {
                        sb.custom_waypoints.push(first);
                    }
                }
                if sb.custom_waypoints.len() < 16 {
                    sb.custom_waypoints.push((cx, cy));
                }
                Ok(())
            }
            SandboxCmd::PopWaypoint => {
                sb.custom_waypoints.pop();
                if sb.custom_waypoints.len() < 2 {
                    sb.custom_waypoints.clear();
                }
                Ok(())
            }
            SandboxCmd::ResetWaypoints => {
                sb.custom_waypoints.clear();
                Ok(())
            }
            SandboxCmd::AddExtraPortal { x, y } => {
                if sb.extra_portals.len() < 6 {
                    let px = x.clamp(0.5, sb.cols as f32 - 0.5);
                    let py = y.clamp(0.5, sb.rows as f32 - 0.5);
                    sb.extra_portals.push((px, py));
                }
                Ok(())
            }
            SandboxCmd::ClearExtraPortals => {
                sb.extra_portals.clear();
                Ok(())
            }
            SandboxCmd::SetTheme(t) => {
                self.config.theme = t;
                Ok(())
            }
            SandboxCmd::SetBiome(b) => {
                self.config.biome = b;
                Ok(())
            }
            SandboxCmd::SetBot { enabled, difficulty } => {
                sb.bot_enabled = enabled;
                sb.bot_difficulty = difficulty;
                if enabled {
                    if self.players.len() == 1 {
                        self.players.push(PlayerState {
                            id: PlayerId::P2,
                            name: format!("Бот ({})", difficulty.display_name()),
                            gold: 2_000,
                            income: 35,
                            hp: 100,
                            max_hp: 100,
                            eliminated: false,
                            towers_built: 0,
                            units_sent: 0,
                            enemies_killed: 0,
                            total_damage_dealt: 0,
                            ability_cd: [0.0; 3],
                            overdrive_timer: 0.0,
                            econ_level: 0,
                            repair_cd: 0.0,
                            research_tier: 0,
                            unlocked_techs: [false; 6],
                            tech_damage_bonus: [0; 6],
                            infinite_damage_level: 0,
                            branch_levels: [0; 10],
                            constellation_unlocked: initial_constellation_vec(),
                            active_tech: None,
                            drone_timer: 0.0,
                            aviation_timer: 0.0,
                            special_pulse_timer: 0.0,
                            superweapon_cd: 0.0,
                            econ_penalty_timer: 0.0,
                            superweapon_uses: 0,
                            is_bot: true,
                            disconnected: false,
                            skin: SkinId::Standard2077,
                        });
                    } else if let Some(bot_p) = self.players.get_mut(1) {
                        bot_p.name = format!("Бот ({})", difficulty.display_name());
                        bot_p.eliminated = false;
                        bot_p.hp = bot_p.max_hp;
                    }
                } else {
                    self.players.truncate(1);
                    self.towers.retain(|t| t.owner == PlayerId::P1);
                    self.farms.retain(|f| f.owner == PlayerId::P1);
                    self.units.retain(|u| u.target_player == PlayerId::P1);
                }
                Ok(())
            }
            SandboxCmd::ClearEntities => {
                self.units.clear();
                self.projectiles.clear();
                self.pending_spawns.clear();
                self.effects.clear();
                Ok(())
            }
            SandboxCmd::HealCitadel => {
                for p in &mut self.players {
                    p.hp = p.max_hp;
                    p.eliminated = false;
                }
                Ok(())
            }
            SandboxCmd::LoadScenario(sc) => {
                self.config.theme = sc.theme;
                self.config.biome = sc.biome;
                self.config.layout = sc.layout;
                sb = sc.sandbox;
                sb.cols = sb.cols.clamp(10, 28);
                sb.rows = sb.rows.clamp(9, 24);
                self.towers = sc.towers;
                self.farms = sc.farms;
                self.units.clear();
                self.projectiles.clear();
                self.pending_spawns.clear();
                self.effects.clear();
                let max_tid = self.towers.iter().map(|t| t.id).max().unwrap_or(0);
                let max_fid = self.farms.iter().map(|f| f.id).max().unwrap_or(0);
                let max_oid = sb.obstacles.iter().map(|o| o.id).max().unwrap_or(0);
                self.next_id = self.next_id.max(max_tid.max(max_fid).max(max_oid) + 1);
                Ok(())
            }
            SandboxCmd::SpawnUpgradeShowcase => {
                self.build_upgrade_showcase(&mut sb, VisualTheme::SciFi);
                Ok(())
            }
            SandboxCmd::SpawnUpgradeShowcaseTheme(theme) => {
                self.build_upgrade_showcase(&mut sb, theme);
                Ok(())
            }
        };

        self.sandbox = Some(sb);
        self.sync_sandbox_gold();
        result
    }

    fn build_upgrade_showcase(&mut self, sb: &mut SandboxState, theme: VisualTheme) {
        self.config.theme = theme;
        self.config.biome = match theme {
            VisualTheme::Fantasy => BiomeKind::Plains,
            VisualTheme::Military => BiomeKind::Desert,
            VisualTheme::SciFi => BiomeKind::Metropolis,
        };
        self.config.layout = MapLayout::Snake;
        sb.cols = 18;
        sb.rows = 14;
        sb.infinite_gold = true;
        sb.wave_freeze = true;
        sb.obstacles.clear();
        sb.extra_portals.clear();
        sb.custom_waypoints = vec![(1.0, 1.2), (16.8, 1.2), (16.8, 12.6)];
        if let Some(p) = self.players.first_mut() {
            p.branch_levels = [TechBranch::MAX_LEVEL; 10];
            p.unlocked_techs = [true; 6];
            p.tech_damage_bonus = [3; 6];
            p.research_tier = 6;
            p.constellation_unlocked = vec![true; NUM_SKILL_NODES];
            p.active_tech = None;
        }
        self.towers.clear();
        self.farms.clear();
        self.units.clear();
        self.projectiles.clear();
        self.pending_spawns.clear();
        self.effects.clear();
        for (r_idx, &kind) in TowerKind::ALL.iter().enumerate() {
            let y = 3.0 + r_idx as f32 * 1.7;
            let mut invested = kind.build_cost();
            for lv in 1..=TowerKind::MAX_LEVEL {
                if lv > 1 {
                    invested += kind.upgrade_cost(lv - 1).unwrap_or(0);
                }
                let x = 3.2 + (lv - 1) as f32 * 2.5;
                let id = self.alloc_id();
                self.towers.push(Tower {
                    id,
                    owner: PlayerId::P1,
                    kind,
                    level: lv,
                    x,
                    y,
                    angle: 0.45,
                    cooldown: 0.0,
                    priority: TargetPriority::First,
                    invested_gold: invested,
                    kills: 0,
                    muzzle_flash: 0.0,
                });
            }
        }
    }

    pub fn apply_action(&mut self, actor: PlayerId, action: PlayerAction) -> Result<(), &'static str> {
        if self.winner.is_some() {
            return Err("Матч уже завершён");
        }
        if let PlayerAction::Sandbox(cmd) = action {
            return self.try_sandbox_cmd(actor, cmd);
        }
        if self.is_paused() && self.config.mode != GameMode::Sandbox {
            return Err("Игра на паузе");
        }
        if self.players.get(actor.index()).map_or(true, |p| p.eliminated) {
            return Err("Вы выбыли из игры");
        }
        let res = match action {
            PlayerAction::BuildTower { x, y, kind } => {
                self.try_build_tower(actor, x, y, kind)
            }
            PlayerAction::UpgradeTower { tower_id } => self.try_upgrade_tower(actor, tower_id),
            PlayerAction::SellTower { tower_id } => self.try_sell_tower(actor, tower_id),
            PlayerAction::SetTargeting { tower_id, priority } => {
                if let Some(t) = self
                    .towers
                    .iter_mut()
                    .find(|t| t.id == tower_id && t.owner == actor)
                {
                    t.priority = priority;
                    Ok(())
                } else {
                    Err("Башня не найдена")
                }
            }
            PlayerAction::SendUnit { kind, target, lane } => {
                self.try_send_unit(actor, kind, target, lane)
            }
            PlayerAction::UseAbility(ability) => self.try_use_ability(actor, ability),
            PlayerAction::CallNextWave => self.try_call_next_wave(actor),
            PlayerAction::CollectDrop { drop_id } => self.try_collect_drop(actor, drop_id),
            PlayerAction::UpgradeEconomy => self.try_upgrade_economy(actor),
            PlayerAction::RepairBase => self.try_repair_base(actor),
            PlayerAction::UnlockResearch => {
                let tier = self.players[actor.index()]
                    .next_unlockable_tier()
                    .ok_or("Все технологии уже изучены")?;
                self.try_unlock_tech(actor, tier)
            }
            PlayerAction::UnlockTech(tier) => self.try_unlock_tech(actor, tier),
            PlayerAction::UpgradeTechBonus(tier) => self.try_upgrade_tech_bonus(actor, tier),
            PlayerAction::UpgradeInfiniteDamage => self.try_upgrade_infinite_damage(actor),
            PlayerAction::StartTechBranch(branch) => self.try_start_tech_branch(actor, branch),
            PlayerAction::UnlockSkillNode(node_id) => self.try_unlock_skill_node(actor, node_id),
            PlayerAction::BuildFarm { x, y } => self.try_build_farm(actor, x, y),
            PlayerAction::UpgradeFarm { farm_id } => self.try_upgrade_farm(actor, farm_id),
            PlayerAction::SellFarm { farm_id } => self.try_sell_farm(actor, farm_id),
            PlayerAction::TransferGold { target, amount } => self.try_transfer_gold(actor, target, amount),
            PlayerAction::LaunchSuperweapon { target } => self.try_launch_superweapon(actor, target),
            PlayerAction::Sandbox(_) => unreachable!(),
        };
        self.sync_sandbox_gold();
        res
    }

    fn try_build_tower(
        &mut self,
        actor: PlayerId,
        x: f32,
        y: f32,
        kind: TowerKind,
    ) -> Result<(), &'static str> {
        let is_sb_p1 = self.config.mode == GameMode::Sandbox && actor == PlayerId::P1;
        let sb_free = is_sb_p1 && self.sandbox.as_ref().is_some_and(|s| s.free_instant_build);
        let max_t = self.players[actor.index()].max_towers_limit(self.config.mode);
        let owned = self.towers.iter().filter(|t| t.owner == actor).count();
        if owned >= max_t {
            if is_sb_p1 {
                return Err("Лимит башен Песочницы достигнут");
            }
            if max_t == MAX_TOWERS_PER_PLAYER {
                return Err("Лимит: 20 башен на игрока");
            }
            return Err("Достигнут лимит башен на игрока");
        }
        if let Some(sb) = self.sandbox.as_ref().filter(|_| is_sb_p1) {
            let route = self.effective_waypoints(actor, 0);
            check_sandbox_placement(
                sb.cols,
                sb.rows,
                &route,
                &sb.extra_portals,
                &sb.obstacles,
                &self.towers,
                &self.farms,
                actor,
                x,
                y,
            )?;
        } else {
            check_free_placement_full(
                self.config.mode,
                self.config.layout,
                self.players.len(),
                actor,
                x,
                y,
                &self.towers,
                &self.farms,
            )?;
        }
        let player_ref = &self.players[actor.index()];
        let is_chaos = self.config.mode == GameMode::ChaosRandom;
        if !is_chaos && !sb_free && !player_ref.is_tower_unlocked(kind) {
            return Err("Башня закрыта — изучите её в Древе исследований!");
        }
        let base_cost = if is_chaos {
            TowerKind::chaos_roll_cost(owned, self.wave)
        } else {
            kind.dynamic_build_cost(owned, self.wave)
        };
        let cost = if sb_free { 0 } else { player_ref.effective_tower_cost(base_cost) };
        if self.players[actor.index()].gold < cost as i64 {
            return Err("Недостаточно золота");
        }
        let max_lv_now = self.players[actor.index()].max_tower_level();
        let unlocked_towers: Vec<TowerKind> = TowerKind::ALL
            .iter()
            .copied()
            .filter(|k| self.players[actor.index()].is_tower_unlocked(*k))
            .collect();
        self.players[actor.index()].gold -= cost as i64;
        self.players[actor.index()].towers_built += 1;

        let (actual_kind, level) = if is_chaos {
            let k_idx = (self.next_rand() as usize) % unlocked_towers.len().max(1);
            let roll = self.next_rand() % 100;
            let raw_lv = if roll < 9 {
                3
            } else if roll < 32 {
                2
            } else {
                1
            };
            let lv_cap = (max_lv_now + 1).min(TowerKind::MAX_LEVEL);
            (unlocked_towers[k_idx], raw_lv.min(lv_cap))
        } else {
            (kind, 1)
        };

        let id = self.alloc_id();
        self.towers.push(Tower {
            id,
            owner: actor,
            kind: actual_kind,
            level,
            x,
            y,
            angle: 0.0,
            cooldown: 0.1,
            priority: TargetPriority::First,
            invested_gold: cost,
            kills: 0,
            muzzle_flash: 0.0,
        });
        if is_chaos {
            let msg = match level {
                3 => format!("🎲 Ур.3 {}!!", self.config.theme.tower_name(actual_kind)),
                2 => format!("🎲 Ур.2 {}!", self.config.theme.tower_name(actual_kind)),
                _ => format!("🎲 {}", self.config.theme.tower_name(actual_kind)),
            };
            self.floating_texts.push(FloatingText {
                arena: actor,
                x,
                y: y - 0.35,
                text: msg,
                kind: FloatingKind::Info,
                ttl: 1.15,
            });
        }
        Ok(())
    }

    fn try_upgrade_tower(&mut self, actor: PlayerId, tower_id: u32) -> Result<(), &'static str> {
        let sb_free = self.config.mode == GameMode::Sandbox
            && actor == PlayerId::P1
            && self.sandbox.as_ref().is_some_and(|s| s.free_instant_build);
        let idx = self
            .towers
            .iter()
            .position(|t| t.id == tower_id && t.owner == actor)
            .ok_or("Башня не найдена")?;
        let tower = &self.towers[idx];
        let max_allowed = if sb_free {
            TowerKind::MAX_LEVEL
        } else {
            self.players[actor.index()].max_tower_level()
        };
        if tower.level < TowerKind::MAX_LEVEL && tower.level >= max_allowed {
            return Err("Изучите следующий тир в Древе исследований!");
        }
        let base_cost = tower
            .kind
            .upgrade_cost(tower.level)
            .ok_or("Максимальный уровень")?;
        let cost = if sb_free {
            0
        } else {
            self.players[actor.index()].effective_tower_cost(base_cost)
        };
        if self.players[actor.index()].gold < cost as i64 {
            return Err("Недостаточно золота для улучшения");
        }
        self.players[actor.index()].gold -= cost as i64;
        let t = &mut self.towers[idx];
        t.level += 1;
        t.invested_gold += cost;
        let (tx, ty) = (t.x, t.y);
        self.floating_texts.push(FloatingText {
            arena: actor,
            x: tx,
            y: ty - 0.35,
            text: format!("Ур.{}", t.level),
            kind: FloatingKind::Info,
            ttl: 0.9,
        });
        Ok(())
    }

    fn try_sell_tower(&mut self, actor: PlayerId, tower_id: u32) -> Result<(), &'static str> {
        let idx = self
            .towers
            .iter()
            .position(|t| t.id == tower_id && t.owner == actor)
            .ok_or("Башня не найдена")?;
        let tower = self.towers.remove(idx);
        let pct = self.players[actor.index()].sell_refund_pct();
        let refund = ((tower.invested_gold as i64) * (pct as i64)) / 100;
        self.players[actor.index()].gold += refund;
        self.floating_texts.push(FloatingText {
            arena: actor,
            x: tower.x,
            y: tower.y - 0.3,
            text: format!("+{}", format_gold_i64(refund)),
            kind: FloatingKind::Gold,
            ttl: 0.9,
        });
        Ok(())
    }

    fn try_build_farm(&mut self, actor: PlayerId, x: f32, y: f32) -> Result<(), &'static str> {
        let is_sb_p1 = self.config.mode == GameMode::Sandbox && actor == PlayerId::P1;
        let sb_free = is_sb_p1 && self.sandbox.as_ref().is_some_and(|s| s.free_instant_build);
        let max_f = self.players[actor.index()].max_farms_limit(self.config.mode);
        let owned = self.farms.iter().filter(|f| f.owner == actor).count();
        if owned >= max_f {
            return Err("Лимит ферм достигнут");
        }
        if let Some(sb) = self.sandbox.as_ref().filter(|_| is_sb_p1) {
            let route = self.effective_waypoints(actor, 0);
            check_sandbox_placement(
                sb.cols,
                sb.rows,
                &route,
                &sb.extra_portals,
                &sb.obstacles,
                &self.towers,
                &self.farms,
                actor,
                x,
                y,
            )?;
        } else {
            check_free_placement_full(
                self.config.mode,
                self.config.layout,
                self.players.len(),
                actor,
                x,
                y,
                &self.towers,
                &self.farms,
            )?;
        }
        let cost = if sb_free {
            0
        } else {
            self.players[actor.index()].effective_econ_cost(Farm::build_cost())
        };
        if self.players[actor.index()].gold < cost as i64 {
            return Err("Недостаточно золота для фермы");
        }
        self.players[actor.index()].gold -= cost as i64;
        let id = self.alloc_id();
        self.farms.push(Farm {
            id,
            owner: actor,
            level: 1,
            x,
            y,
            invested_gold: cost,
            harvest_timer: FARM_INCOME_INTERVAL,
            total_generated: 0,
        });
        let inc = self.players[actor.index()].effective_farm_income(1);
        self.floating_texts.push(FloatingText {
            arena: actor,
            x,
            y: y - 0.35,
            text: format!("Ферма I (+{})", format_gold_i64(inc)),
            kind: FloatingKind::Gold,
            ttl: 1.2,
        });
        Ok(())
    }

    fn try_upgrade_farm(&mut self, actor: PlayerId, farm_id: u32) -> Result<(), &'static str> {
        let sb_free = self.config.mode == GameMode::Sandbox
            && actor == PlayerId::P1
            && self.sandbox.as_ref().is_some_and(|s| s.free_instant_build);
        let idx = self
            .farms
            .iter()
            .position(|f| f.id == farm_id && f.owner == actor)
            .ok_or("Ферма не найдена")?;
        let cur_lv = self.farms[idx].level;
        let base_cost = Farm::upgrade_cost(cur_lv).ok_or("Максимальный уровень фермы (V)")?;
        let cost = if sb_free {
            0
        } else {
            self.players[actor.index()].effective_econ_cost(base_cost)
        };
        if self.players[actor.index()].gold < cost as i64 {
            return Err("Недостаточно золота для улучшения фермы");
        }
        self.players[actor.index()].gold -= cost as i64;
        let new_lv = cur_lv + 1;
        let (fx, fy) = {
            let f = &mut self.farms[idx];
            f.level = new_lv;
            f.invested_gold += cost;
            (f.x, f.y)
        };
        let inc = self.players[actor.index()].effective_farm_income(new_lv);
        self.floating_texts.push(FloatingText {
            arena: actor,
            x: fx,
            y: fy - 0.35,
            text: format!("Ферма {} (+{})", Farm::roman_level(new_lv), format_gold_i64(inc)),
            kind: FloatingKind::Gold,
            ttl: 1.2,
        });
        Ok(())
    }

    fn try_sell_farm(&mut self, actor: PlayerId, farm_id: u32) -> Result<(), &'static str> {
        let idx = self
            .farms
            .iter()
            .position(|f| f.id == farm_id && f.owner == actor)
            .ok_or("Ферма не найдена")?;
        let farm = self.farms.remove(idx);
        let pct = self.players[actor.index()].sell_refund_pct();
        let refund = ((farm.invested_gold as i64) * (pct as i64)) / 100;
        self.players[actor.index()].gold += refund;
        self.floating_texts.push(FloatingText {
            arena: actor,
            x: farm.x,
            y: farm.y - 0.3,
            text: format!("+{}", format_gold_i64(refund)),
            kind: FloatingKind::Gold,
            ttl: 0.9,
        });
        Ok(())
    }

    fn try_transfer_gold(
        &mut self,
        actor: PlayerId,
        target: PlayerId,
        amount: i64,
    ) -> Result<(), &'static str> {
        if self.config.mode != GameMode::CoopVsAi {
            return Err("Передача золота доступна только в Кооперации");
        }
        if actor == target {
            return Err("Нельзя передать золото самому себе");
        }
        if amount < 25 || amount > 100_000_000 {
            return Err("Некорректная сумма перевода");
        }
        let target_alive = self
            .players
            .get(target.index())
            .map_or(false, |p| !p.eliminated);
        if !target_alive {
            return Err("Союзник недоступен");
        }
        if self.players[actor.index()].gold < amount {
            return Err("Недостаточно золота для передачи");
        }
        self.players[actor.index()].gold -= amount;
        self.players[target.index()].gold += amount;
        let (cx, cy) = coop_citadel_pos(self.players.len());
        let sender_name = self.players[actor.index()].name.clone();
        self.floating_texts.push(FloatingText {
            arena: PlayerId::P1,
            x: cx,
            y: cy - 0.5,
            text: format!("+{} зол. ({})", format_gold_i64(amount), sender_name),
            kind: FloatingKind::Gold,
            ttl: 1.5,
        });
        Ok(())
    }

    fn try_launch_superweapon(
        &mut self,
        actor: PlayerId,
        explicit_target: Option<PlayerId>,
    ) -> Result<(), &'static str> {
        let p = &self.players[actor.index()];
        if !p.superweapon_unlocked() {
            return Err("Требуется баланс минимум 300 000 золота!");
        }
        if p.superweapon_cd > 0.0 {
            return Err("Супероружие перезаряжается");
        }
        if self.active_superweapons.iter().any(|sw| sw.attacker == actor) {
            return Err("Запуск уже в процессе");
        }

        let target = if !self.config.mode.allows_sending() {
            None
        } else {
            let valid_explicit = explicit_target.filter(|tid| {
                *tid != actor
                    && self.players.get(tid.index()).map_or(false, |tp| {
                        !tp.eliminated
                            && (self.config.mode != GameMode::TugOfWar
                                || tp.id.tug_side() != actor.tug_side())
                    })
            });
            let fallback = if self.config.mode == GameMode::TugOfWar {
                self.players
                    .iter()
                    .find(|tp| tp.id.tug_side() != actor.tug_side() && !tp.eliminated)
                    .map(|tp| tp.id)
            } else {
                self.next_alive_opponent(actor)
            };
            Some(valid_explicit.or(fallback).ok_or("Нет активного противника для удара")?)
        };

        let launch_cost = p.superweapon_launch_cost();
        if p.gold < launch_cost {
            return Err("Недостаточно золота для запуска!");
        }
        let pl = &mut self.players[actor.index()];
        pl.gold -= launch_cost;
        pl.superweapon_cd = SUPERWEAPON_COOLDOWN;
        pl.econ_penalty_timer = SUPERWEAPON_PENALTY_SEC;
        pl.superweapon_uses += 1;

        self.active_superweapons.push(ActiveSuperweapon {
            attacker: actor,
            target,
            theme: self.config.theme,
            windup_remaining: SUPERWEAPON_WINDUP_SEC,
            total_windup: SUPERWEAPON_WINDUP_SEC,
        });

        let sw_name = self.config.theme.superweapon_name();
        let arena_text = target.unwrap_or(actor);
        let (fx, fy) = if self.config.mode == GameMode::TugOfWar {
            let side = target.unwrap_or(actor).tug_side();
            (
                if side == 0 { 2.0 } else { TUG_COLS as f32 - 2.0 },
                TUG_ROWS as f32 * 0.5,
            )
        } else if self.config.mode == GameMode::Triumvirate {
            tri_citadel_pos(target.unwrap_or(actor))
        } else if self.config.mode == GameMode::CoopVsAi {
            coop_citadel_pos(self.players.len())
        } else {
            (DUAL_COLS as f32 * 0.5, DUAL_ROWS as f32 * 0.5)
        };
        self.floating_texts.push(FloatingText {
            arena: arena_text,
            x: fx,
            y: fy - 0.8,
            text: format!("ТРЕВОГА: {}!", sw_name),
            kind: FloatingKind::Damage,
            ttl: 2.5,
        });
        Ok(())
    }

    fn update_superweapons(&mut self, dt: f32) {
        if self.active_superweapons.is_empty() {
            return;
        }
        let mut detonated = Vec::new();
        let mut idx = 0;
        while idx < self.active_superweapons.len() {
            self.active_superweapons[idx].windup_remaining -= dt;
            if self.active_superweapons[idx].windup_remaining <= 0.0 {
                detonated.push(self.active_superweapons.remove(idx));
            } else {
                idx += 1;
            }
        }

        let mode = self.config.mode;
        for sw in detonated {
            let mut cleared_kills = 0u32;
            let mut cleared_gold = 0i64;

            if let Some(target_pid) = sw.target {
                let impact_arena = if mode.is_shared_board() {
                    PlayerId::P1
                } else {
                    target_pid
                };
                let (cx, cy) = if mode == GameMode::TugOfWar {
                    let side = target_pid.tug_side();
                    (
                        if side == 0 { 1.4 } else { TUG_COLS as f32 - 1.4 },
                        TUG_ROWS as f32 * 0.5,
                    )
                } else if mode == GameMode::Triumvirate {
                    tri_citadel_pos(target_pid)
                } else {
                    dual_waypoints(self.config.layout, target_pid)
                        .last()
                        .copied()
                        .unwrap_or((DUAL_COLS as f32 * 0.5, DUAL_ROWS as f32 - 1.5))
                };

                // Wipe defending/attacking waves across target front & own besieged threats
                let mut surviving = Vec::with_capacity(self.units.len());
                for u in self.units.drain(..) {
                    let hit = if mode == GameMode::TugOfWar {
                        u.target_player.tug_side() == sw.attacker.tug_side()
                            || u.target_player.tug_side() == target_pid.tug_side()
                    } else {
                        u.target_player == target_pid || u.target_player == sw.attacker
                    };
                    if hit {
                        cleared_kills += 1;
                        cleared_gold += u.kill_reward.max(2) as i64;
                    } else {
                        surviving.push(u);
                    }
                }
                self.units = surviving;

                // Severe structural Citadel blast (38% MaxHP, min 6 / 150 in TugOfWar)
                if mode == GameMode::TugOfWar {
                    let target_side = target_pid.tug_side();
                    for p in &mut self.players {
                        if p.id.tug_side() == target_side && !p.eliminated {
                            let dmg = ((p.max_hp as f32) * 0.38).round().max(150.0) as i32;
                            p.hp = (p.hp - dmg).max(0);
                        }
                    }
                } else if let Some(tp) = self.players.get_mut(target_pid.index()) {
                    if !tp.eliminated {
                        let dmg = ((tp.max_hp as f32) * 0.38).round().max(6.0) as i32;
                        tp.hp = (tp.hp - dmg).max(0);
                    }
                }

                // Downgrade up to 2 highest-level towers on target's side by 1 level
                let mut downgrades = 0usize;
                for t in &mut self.towers {
                    let belongs = if mode == GameMode::TugOfWar {
                        t.owner.tug_side() == target_pid.tug_side()
                    } else {
                        t.owner == target_pid
                    };
                    if belongs && t.level > 1 {
                        t.level -= 1;
                        downgrades += 1;
                        if downgrades >= 2 {
                            break;
                        }
                    }
                }

                self.effects.push(VisualEffect {
                    kind: EffectKind::SuperweaponImpact {
                        x: cx,
                        y: cy,
                        radius: 6.2,
                        arena: impact_arena,
                        theme: sw.theme,
                    },
                    color_idx: sw.theme.epoch_index() as u8,
                    ttl: 2.0,
                    max_ttl: 2.0,
                });
                self.floating_texts.push(FloatingText {
                    arena: impact_arena,
                    x: cx,
                    y: (cy - 1.0).max(0.8),
                    text: format!("{}!", sw.theme.superweapon_name()),
                    kind: FloatingKind::Damage,
                    ttl: 2.6,
                });
            } else {
                // Cooperative / Survival wave obliteration
                let (cx, cy) = if mode == GameMode::CoopVsAi {
                    let (cw, ch) = crate::map::coop_dimensions(self.players.len());
                    (cw as f32 * 0.5, ch as f32 * 0.5)
                } else {
                    (DUAL_COLS as f32 * 0.5, DUAL_ROWS as f32 * 0.5)
                };
                let mut surviving = Vec::with_capacity(self.units.len());
                for mut u in self.units.drain(..) {
                    let on_front = mode == GameMode::CoopVsAi || u.target_player == sw.attacker;
                    if on_front {
                        if matches!(u.kind, UnitKind::Boss | UnitKind::Overlord) {
                            u.hp -= u.max_hp * 0.72;
                            if u.hp > 0.0 {
                                surviving.push(u);
                                continue;
                            }
                        }
                        cleared_kills += 1;
                        cleared_gold += u.kill_reward.max(2) as i64;
                    } else {
                        surviving.push(u);
                    }
                }
                self.units = surviving;

                self.effects.push(VisualEffect {
                    kind: EffectKind::SuperweaponImpact {
                        x: cx,
                        y: cy,
                        radius: 7.0,
                        arena: if mode == GameMode::CoopVsAi { PlayerId::P1 } else { sw.attacker },
                        theme: sw.theme,
                    },
                    color_idx: sw.theme.epoch_index() as u8,
                    ttl: 2.0,
                    max_ttl: 2.0,
                });
            }

            if let Some(att) = self.players.get_mut(sw.attacker.index()) {
                att.enemies_killed += cleared_kills;
                att.gold += cleared_gold;
                att.total_damage_dealt += (cleared_kills as i64) * 500 + 2500;
            }
        }
    }

    fn next_alive_opponent(&self, actor: PlayerId) -> Option<PlayerId> {
        let n = self.players.len();
        for offset in 1..n {
            let idx = (actor.index() + offset) % n;
            if !self.players[idx].eliminated {
                return Some(self.players[idx].id);
            }
        }
        None
    }

    fn try_send_unit(
        &mut self,
        actor: PlayerId,
        kind: UnitKind,
        target: Option<PlayerId>,
        lane: u8,
    ) -> Result<(), &'static str> {
        if !self.config.mode.allows_sending() {
            return Err("В этом режиме нельзя отправлять врагов");
        }
        let target_player = if self.config.mode == GameMode::TugOfWar {
            if actor.tug_side() == 0 {
                PlayerId::P2
            } else {
                PlayerId::P1
            }
        } else {
            let explicit_valid = target.filter(|&tid| {
                tid != actor
                    && self
                        .players
                        .get(tid.index())
                        .map_or(false, |p| !p.eliminated)
            });
            explicit_valid
                .or_else(|| self.next_alive_opponent(actor))
                .ok_or("Нет активных соперников")?
        };

        let (cur_total, cur_mini, cur_boss) = self.active_sent_counts(actor);
        let add_n = kind.spawn_count();
        if kind == UnitKind::Overlord && cur_boss >= MAX_ACTIVE_SENT_BOSS {
            return Err("Лимит боссов: макс. 1 Босс одновременно на карте!");
        }
        if kind == UnitKind::Boss && cur_mini >= MAX_ACTIVE_SENT_MINIBOSS {
            return Err("Лимит мини-боссов: макс. 5 одновременно на карте!");
        }
        if cur_total + add_n > MAX_ACTIVE_SENT_TOTAL {
            return Err("Лимит отправки: макс. 10 врагов одновременно на карте!");
        }

        let w = self.wave.max(1);
        let cost = kind.dynamic_send_cost(w);
        if self.players[actor.index()].gold < cost as i64 {
            return Err("Недостаточно золота");
        }
        // Sending enemies is strictly a tactical gold expenditure: no passive income bonus.
        self.players[actor.index()].gold -= cost as i64;
        self.players[actor.index()].units_sent += kind.spawn_count() as u32;

        let lane = match self.config.mode {
            GameMode::TugOfWar => lane.min(1),
            GameMode::Triumvirate => {
                if lane == 1 {
                    1
                } else {
                    10 + actor.index() as u8
                }
            }
            _ => 0,
        };
        let mut hp_scale = if kind == UnitKind::Overlord {
            (overlord_hp_for_wave(w) / 10_000.0) * 0.50 * self.players[actor.index()].sent_hp_mult()
        } else {
            wave_hp_multiplier(w, false) * self.players[actor.index()].sent_hp_mult()
        };
        if self.config.mode == GameMode::TugOfWar {
            let siege = tug_siege_status(self.elapsed, self.config.time_limit);
            hp_scale *= 1.12 * (1.0 + siege.phase as f32 * 0.04);
        }
        let reward_scale = wave_reward_multiplier(w);

        let count = kind.spawn_count();
        for i in 0..count {
            self.pending_spawns.push(PendingSpawn {
                delay: i as f32 * 0.28,
                target_player,
                sent_by: Some(actor),
                kind,
                lane,
                hp_scale,
                reward_scale,
            });
        }

        let (fx, fy) = match self.config.mode {
            GameMode::TugOfWar => {
                let x = if actor.tug_side() == 0 {
                    1.2
                } else {
                    TUG_COLS as f32 - 1.2
                };
                let y = if lane == 0 {
                    3.2
                } else {
                    TUG_ROWS as f32 - 3.2
                };
                (x, y)
            }
            GameMode::Triumvirate => tri_citadel_pos(actor),
            _ => (DUAL_COLS as f32 * 0.5, 1.2),
        };
        self.floating_texts.push(FloatingText {
            arena: actor,
            x: fx,
            y: fy,
            text: format!("⚔ -{} зол.", format_gold_i64(cost as i64)),
            kind: FloatingKind::Info,
            ttl: 0.9,
        });
        Ok(())
    }

    fn try_use_ability(
        &mut self,
        actor: PlayerId,
        ability: AbilityKind,
    ) -> Result<(), &'static str> {
        let idx = ability.index();
        if self.players[actor.index()].ability_cd[idx] > 0.0 {
            return Err("Способность перезаряжается");
        }
        let w = self.wave.max(1);
        let cost = ability.cost(w);
        if self.players[actor.index()].gold < cost as i64 {
            return Err("Недостаточно золота для способности");
        }
        let mode = self.config.mode;
        match ability {
            AbilityKind::OrbitalStrike => {
                let lead = self
                    .units
                    .iter()
                    .filter(|u| Self::tower_can_shoot(mode, actor, u.target_player) && u.hp > 0.0)
                    .max_by(|a, b| a.path_dist.total_cmp(&b.path_dist))
                    .map(|u| (u.x, u.y, u.target_player));
                let Some((tx, ty, target_arena)) = lead else {
                    return Err("На вашей линии нет врагов для удара");
                };
                self.players[actor.index()].gold -= cost as i64;
                self.players[actor.index()].ability_cd[idx] = ability.cooldown()
                    * self.players[actor.index()].effective_cd_mult(self.config.mode);

                let r_sq = 1.85 * 1.85;
                let victims: Vec<u32> = self
                    .units
                    .iter()
                    .filter(|u| Self::tower_can_shoot(mode, actor, u.target_player) && u.hp > 0.0)
                    .filter(|u| (u.x - tx).powi(2) + (u.y - ty).powi(2) <= r_sq)
                    .map(|u| u.id)
                    .collect();
                let dmg = 220.0
                    * wave_hp_multiplier(w, false)
                    * self.players[actor.index()].aviation_strike_mult();
                for vid in victims {
                    self.apply_damage_to_unit(actor, None, vid, dmg, true, 0.0, 0.0, 0.0, 0.0);
                }
                self.effects.push(VisualEffect {
                    kind: EffectKind::Beam {
                        x1: tx,
                        y1: (ty - 4.0).max(0.1),
                        x2: tx,
                        y2: ty,
                        arena: target_arena,
                    },
                    color_idx: 3,
                    ttl: 0.32,
                    max_ttl: 0.32,
                });
                self.effects.push(VisualEffect {
                    kind: EffectKind::Explosion {
                        x: tx,
                        y: ty,
                        radius: 1.85,
                        arena: target_arena,
                    },
                    color_idx: 1,
                    ttl: 0.42,
                    max_ttl: 0.42,
                });
                self.floating_texts.push(FloatingText {
                    arena: target_arena,
                    x: tx,
                    y: ty - 0.5,
                    text: "ОРБИТ. УДАР!".to_string(),
                    kind: FloatingKind::Info,
                    ttl: 1.0,
                });
            }
            AbilityKind::CryoStorm => {
                let targets: Vec<(u32, f32, f32, PlayerId)> = self
                    .units
                    .iter()
                    .filter(|u| Self::tower_can_shoot(mode, actor, u.target_player) && u.hp > 0.0)
                    .map(|u| (u.id, u.x, u.y, u.target_player))
                    .collect();
                if targets.is_empty() {
                    return Err("На вашей линии нет врагов");
                }
                self.players[actor.index()].gold -= cost as i64;
                self.players[actor.index()].ability_cd[idx] = ability.cooldown()
                    * self.players[actor.index()].effective_cd_mult(self.config.mode);

                let dmg = 80.0
                    * wave_hp_multiplier(w, false)
                    * self.players[actor.index()].ability_power_mult();
                let dur = 4.5 * self.players[actor.index()].cryo_duration_mult();
                for (i, &(vid, ux, uy, arena)) in targets.iter().enumerate() {
                    self.apply_damage_to_unit(actor, None, vid, dmg, true, 0.68, dur, 0.0, 0.0);
                    if i < 6 {
                        self.effects.push(VisualEffect {
                            kind: EffectKind::FrostRing {
                                x: ux,
                                y: uy,
                                radius: 1.0,
                                arena,
                            },
                            color_idx: 2,
                            ttl: 0.38,
                            max_ttl: 0.38,
                        });
                    }
                }
                let (_, fx, fy, arena) = targets[0];
                self.floating_texts.push(FloatingText {
                    arena,
                    x: fx,
                    y: fy - 0.4,
                    text: "КРИО-ИМПУЛЬС!".to_string(),
                    kind: FloatingKind::Info,
                    ttl: 1.0,
                });
            }
            AbilityKind::TowerOverdrive => {
                let first_pos = self
                    .towers
                    .iter()
                    .find(|t| t.owner == actor)
                    .map(|t| (t.x, t.y));
                let Some((tx, ty)) = first_pos else {
                    return Err("Сначала постройте хотя бы одну башню");
                };
                self.players[actor.index()].gold -= cost as i64;
                self.players[actor.index()].ability_cd[idx] = ability.cooldown()
                    * self.players[actor.index()].effective_cd_mult(self.config.mode);
                let dur = 6.5 * self.players[actor.index()].ability_power_mult();
                self.players[actor.index()].overdrive_timer = dur;
                self.floating_texts.push(FloatingText {
                    arena: actor,
                    x: tx,
                    y: ty - 0.5,
                    text: "ФОРСАЖ x2!".to_string(),
                    kind: FloatingKind::Info,
                    ttl: 1.1,
                });
            }
        }
        Ok(())
    }

    fn try_call_next_wave(&mut self, actor: PlayerId) -> Result<(), &'static str> {
        if !self.allow_early_wave && !matches!(self.config.mode, GameMode::RaceSurvival | GameMode::CoopVsAi) {
            return Err("Досрочная волна доступна только в Выживании, Кооперации или Соло");
        }
        if self.config.mode == GameMode::CoopVsAi && self.wave >= GameMode::COOP_MAX_WAVES {
            return Err("Финальная волна ИИ уже запущена!");
        }
        if self.call_wave_cooldown > 0.0 || self.wave_timer <= 1.5 {
            return Err("Волна уже начинается");
        }
        let bonus = 15 + (self.wave.min(30) as i64) * 2;
        self.players[actor.index()].gold += bonus;
        self.floating_texts.push(FloatingText {
            arena: actor,
            x: 5.0,
            y: 0.9,
            text: format!("+{} за темп", format_gold_i64(bonus)),
            kind: FloatingKind::Gold,
            ttl: 1.0,
        });
        self.call_wave_cooldown = 3.0;
        self.trigger_next_wave();
        Ok(())
    }

    fn try_collect_drop(&mut self, actor: PlayerId, drop_id: u32) -> Result<(), &'static str> {
        let is_coop = self.config.mode == GameMode::CoopVsAi;
        let is_tug = self.config.mode == GameMode::TugOfWar;
        let idx = self
            .supply_drops
            .iter()
            .position(|d| {
                d.id == drop_id
                    && (d.arena == actor
                        || is_coop
                        || (is_tug && d.arena.tug_side() == actor.tug_side()))
            })
            .ok_or("Сфера уже исчезла")?;
        let drop = self.supply_drops.remove(idx);
        let drop_mult = self.players[actor.index()].drop_bonus_mult();
        let msg = match drop.kind {
            DropKind::GoldChest => {
                let raw_gold = 40 + (self.wave.max(1) as i64) * 5;
                let gold = ((raw_gold as f64) * drop_mult as f64).round() as i64;
                self.players[actor.index()].gold += gold;
                format!("+{} зол. клад!", format_gold_i64(gold))
            }
            DropKind::IncomeBoost => {
                let inc_gain = (4.0 * drop_mult).round() as i64;
                self.players[actor.index()].income += inc_gain;
                format!("+{} доход!", format_gold_i64(inc_gain))
            }
            DropKind::BattleFrenzy => {
                let dur = 6.0 * (1.0 + (drop_mult - 1.0) * 0.5);
                self.players[actor.index()].overdrive_timer =
                    self.players[actor.index()].overdrive_timer.max(dur);
                format!("ИМПУЛЬС {:.0}с!", dur)
            }
            DropKind::CitadelShield => {
                let is_tug = self.config.mode == GameMode::TugOfWar;
                let heal_mult = if is_tug {
                    tug_siege_status(self.elapsed, self.config.time_limit).heal_mult
                } else {
                    1.0
                };
                let cap = if is_tug {
                    self.players[actor.index()].max_hp + 150
                } else if is_coop {
                    self.players[actor.index()].max_hp + 15
                } else {
                    self.players[actor.index()].max_hp + 5
                };
                let base_gain = if is_tug {
                    40
                } else if is_coop {
                    2
                } else {
                    1
                };
                let gain = ((base_gain as f32) * drop_mult * heal_mult).round() as i32;
                if self.players[actor.index()].hp < cap && gain > 0 {
                    if is_tug {
                        let side = actor.tug_side();
                        for p in &mut self.players {
                            if p.id.tug_side() == side && !p.eliminated {
                                p.hp = (p.hp + gain).min(p.max_hp + 150);
                            }
                        }
                    } else if is_coop {
                        for p in &mut self.players {
                            if !p.eliminated {
                                p.hp = (p.hp + gain).min(p.max_hp + 15);
                            }
                        }
                    } else {
                        let p = &mut self.players[actor.index()];
                        p.hp = (p.hp + gain).min(cap);
                    }
                    format!("+{} HP щит!", gain)
                } else {
                    let sg = (55.0 * drop_mult).round() as i64;
                    self.players[actor.index()].gold += sg;
                    format!("+{} зол. щит!", format_gold_i64(sg))
                }
            }
        };
        self.effects.push(VisualEffect {
            kind: EffectKind::FrostRing {
                x: drop.x,
                y: drop.y,
                radius: 1.35,
                arena: drop.arena,
            },
            color_idx: actor.index() as u8,
            ttl: 0.42,
            max_ttl: 0.42,
        });
        self.floating_texts.push(FloatingText {
            arena: drop.arena,
            x: drop.x,
            y: drop.y - 0.3,
            text: msg,
            kind: FloatingKind::Gold,
            ttl: 1.4,
        });
        Ok(())
    }

    fn try_upgrade_economy(&mut self, actor: PlayerId) -> Result<(), &'static str> {
        let level = self.players[actor.index()].econ_level;
        let cost = self.players[actor.index()].effective_econ_cost(econ_upgrade_cost(level));
        if self.players[actor.index()].gold < cost as i64 {
            return Err("Недостаточно золота для инвестиции");
        }
        self.players[actor.index()].gold -= cost as i64;
        self.players[actor.index()].econ_level += 1;
        self.players[actor.index()].income += ECON_UPGRADE_GAIN as i64;
        let (fx, fy) = if self.config.mode == GameMode::TugOfWar {
            let cy = TUG_ROWS as f32 * 0.5;
            if actor.tug_side() == 0 {
                (2.4, cy)
            } else {
                (TUG_COLS as f32 - 2.4, cy)
            }
        } else {
            self.citadel_pos_for(actor)
        };
        self.floating_texts.push(FloatingText {
            arena: actor,
            x: fx,
            y: fy,
            text: format!("+{} к доходу!", ECON_UPGRADE_GAIN),
            kind: FloatingKind::Gold,
            ttl: 1.25,
        });
        Ok(())
    }

    fn try_repair_base(&mut self, actor: PlayerId) -> Result<(), &'static str> {
        let p = &self.players[actor.index()];
        if p.repair_cd > 0.0 {
            return Err("Ремкомплект перезаряжается");
        }
        let is_tug = self.config.mode == GameMode::TugOfWar;
        let is_coop = self.config.mode == GameMode::CoopVsAi;
        let cap = if is_tug {
            p.max_hp + 150
        } else if is_coop {
            p.max_hp + 15
        } else {
            p.max_hp + 5
        };
        if p.hp >= cap {
            return Err("Цитадель уже максимально укреплена");
        }
        let cost = base_repair_cost(self.wave.max(1));
        if p.gold < cost as i64 {
            return Err("Недостаточно золота для ремонта");
        }
        let rep_mult = p.repair_bonus_mult();
        let heal_mult = if is_tug {
            tug_siege_status(self.elapsed, self.config.time_limit).heal_mult
        } else {
            1.0
        };
        let base_gain = if is_tug { 60 } else if is_coop { 4 } else { 2 };
        let raw_gain = ((base_gain as f32) * rep_mult * heal_mult).round() as i32;
        if is_tug && raw_gain <= 0 {
            return Err("Решающий штурм: ремонт цитадели заблокирован!");
        }
        let gain = raw_gain.max(1);
        self.players[actor.index()].gold -= cost as i64;
        self.players[actor.index()].repair_cd =
            22.0 * self.players[actor.index()].effective_cd_mult(self.config.mode);
        if is_tug {
            let side = actor.tug_side();
            for pl in &mut self.players {
                if pl.id.tug_side() == side && !pl.eliminated {
                    pl.hp = (pl.hp + gain).min(pl.max_hp + 150);
                }
            }
        } else if is_coop {
            for pl in &mut self.players {
                if !pl.eliminated {
                    pl.hp = (pl.hp + gain).min(pl.max_hp + 15);
                }
            }
        } else {
            let pl = &mut self.players[actor.index()];
            pl.hp = (pl.hp + gain).min(cap);
        }
        let (fx, fy) = if is_tug {
            let cy = TUG_ROWS as f32 * 0.5;
            if actor.tug_side() == 0 {
                (1.8, cy)
            } else {
                (TUG_COLS as f32 - 1.8, cy)
            }
        } else {
            let base = self.citadel_pos_for(actor);
            (base.0, (base.1 - 0.5).max(1.0))
        };
        self.floating_texts.push(FloatingText {
            arena: actor,
            x: fx,
            y: fy,
            text: format!("🛡 +{} HP!", gain),
            kind: FloatingKind::Info,
            ttl: 1.35,
        });
        Ok(())
    }

    fn try_unlock_tech(&mut self, actor: PlayerId, tier: u8) -> Result<(), &'static str> {
        if !(1..=6).contains(&tier) {
            return Err("Некорректная технология");
        }
        let p = &self.players[actor.index()];
        if p.has_tech(tier) {
            return Err("Технология уже изучена");
        }
        if !p.can_unlock_tech(tier) {
            return Err("Сначала изучите предыдущую ветку технологий");
        }
        let node = &RESEARCH_TREE[(tier - 1) as usize];
        let cost = research_node_cost(tier, self.config.mode)
            .ok_or("Исследование недоступно")?;
        if p.gold < cost as i64 {
            return Err("Недостаточно золота для исследования");
        }
        let pl = &mut self.players[actor.index()];
        pl.gold -= cost as i64;
        pl.unlocked_techs[(tier - 1) as usize] = true;
        pl.research_tier = pl.unlocked_techs.iter().filter(|&&b| b).count() as u8;
        pl.income += node.income_bonus as i64;
        let (fx, fy) = if self.config.mode == GameMode::TugOfWar {
            let cy = TUG_ROWS as f32 * 0.5;
            if actor.tug_side() == 0 {
                (3.2, cy)
            } else {
                (TUG_COLS as f32 - 3.2, cy)
            }
        } else {
            self.arena_center_for(actor)
        };
        self.floating_texts.push(FloatingText {
            arena: actor,
            x: fx,
            y: fy,
            text: format!("🧬 {}!", node.title),
            kind: FloatingKind::Info,
            ttl: 2.0,
        });
        Ok(())
    }

    fn try_upgrade_tech_bonus(&mut self, actor: PlayerId, tier: u8) -> Result<(), &'static str> {
        if !(1..=6).contains(&tier) {
            return Err("Некорректная ветка бонуса");
        }
        let sb_free = self.config.mode == GameMode::Sandbox
            && actor == PlayerId::P1
            && self.sandbox.as_ref().is_some_and(|s| s.free_instant_build);
        let p = &self.players[actor.index()];
        if !sb_free && !p.has_tech(tier) {
            return Err("Сначала изучите базовую технологию");
        }
        let cur_lv = p.bonus_level(tier);
        let cost = if cur_lv >= 3 {
            return Err("Бонус урона этой ветки уже максимальный (+30%)");
        } else if sb_free {
            0
        } else {
            tech_bonus_cost(tier, cur_lv, self.config.mode)
                .ok_or("Бонус урона этой ветки уже максимальный (+30%)")?
        };
        if p.gold < cost as i64 {
            return Err("Недостаточно золота для усиления ветки");
        }
        let pl = &mut self.players[actor.index()];
        if sb_free {
            pl.unlocked_techs[(tier - 1) as usize] = true;
            pl.research_tier = pl.unlocked_techs.iter().filter(|&&b| b).count() as u8;
        }
        pl.gold -= cost as i64;
        pl.tech_damage_bonus[(tier - 1) as usize] = cur_lv + 1;
        let pct = (cur_lv + 1) * 10;
        let (fx, fy) = if self.config.mode == GameMode::TugOfWar {
            let cy = TUG_ROWS as f32 * 0.5;
            if actor.tug_side() == 0 {
                (3.2, cy)
            } else {
                (TUG_COLS as f32 - 3.2, cy)
            }
        } else if self.config.mode == GameMode::Triumvirate {
            tri_citadel_pos(actor)
        } else {
            self.arena_center_for(actor)
        };
        self.floating_texts.push(FloatingText {
            arena: actor,
            x: fx,
            y: fy,
            text: format!("{} +{}% урон!", RESEARCH_TREE[(tier - 1) as usize].title, pct),
            kind: FloatingKind::Gold,
            ttl: 1.8,
        });
        Ok(())
    }

    fn try_upgrade_infinite_damage(&mut self, actor: PlayerId) -> Result<(), &'static str> {
        let sb_free = self.config.mode == GameMode::Sandbox
            && actor == PlayerId::P1
            && self.sandbox.as_ref().is_some_and(|s| s.free_instant_build);
        let p = &self.players[actor.index()];
        let cost = if sb_free {
            0
        } else {
            crate::model::PlayerState::infinite_damage_cost(p.infinite_damage_level, self.config.mode)
        };
        if p.gold < cost {
            return Err("Недостаточно золота для бесконечного усиления");
        }
        let pl = &mut self.players[actor.index()];
        pl.gold -= cost;
        pl.infinite_damage_level = pl.infinite_damage_level.saturating_add(1);
        let new_lv = pl.infinite_damage_level;
        let mult = pl.infinite_damage_mult();
        let (fx, fy) = if self.config.mode == GameMode::TugOfWar {
            let cy = TUG_ROWS as f32 * 0.5;
            if actor.tug_side() == 0 {
                (3.2, cy)
            } else {
                (TUG_COLS as f32 - 3.2, cy)
            }
        } else if self.config.mode == GameMode::Triumvirate {
            tri_citadel_pos(actor)
        } else {
            self.arena_center_for(actor)
        };
        self.floating_texts.push(FloatingText {
            arena: actor,
            x: fx,
            y: fy,
            text: format!("∞ Урон Ур.{} (×{:.2})", new_lv, mult),
            kind: FloatingKind::Gold,
            ttl: 1.8,
        });
        Ok(())
    }

    fn try_start_tech_branch(
        &mut self,
        actor: PlayerId,
        branch: TechBranch,
    ) -> Result<(), &'static str> {
        let sb_free = self.config.mode == GameMode::Sandbox
            && actor == PlayerId::P1
            && self.sandbox.as_ref().is_some_and(|s| s.free_instant_build);
        let p = &self.players[actor.index()];
        if p.active_tech.is_some() {
            return Err("Уже идёт изучение другой технологии");
        }
        let cur_lv = p.branch_level(branch);
        if cur_lv >= TechBranch::MAX_LEVEL {
            return Err("Максимальный уровень ветки (3/3)");
        }
        if !sb_free && !p.can_start_branch(branch) {
            return Err("Не изучены требуемые предыдущие ветки");
        }
        let cost = if sb_free {
            0
        } else {
            branch
                .cost_for_level(cur_lv, self.config.mode)
                .ok_or("Исследование недоступно")?
        };
        let dur = if sb_free {
            0.0
        } else {
            branch
                .duration_for_level(cur_lv)
                .ok_or("Исследование недоступно")?
        };
        if p.gold < cost as i64 {
            return Err("Недостаточно золота для исследования");
        }
        let pl = &mut self.players[actor.index()];
        pl.gold -= cost as i64;
        pl.active_tech = Some(ActiveTechResearch {
            branch,
            target_level: cur_lv + 1,
            remaining_sec: dur,
            total_sec: dur,
        });
        if sb_free {
            self.update_tech_timers_and_automation(0.05);
        }
        Ok(())
    }

    fn try_unlock_skill_node(&mut self, actor: PlayerId, node_id: u16) -> Result<(), &'static str> {
        let idx = node_id as usize;
        let graph = skill_graph();
        if idx == 0 || idx >= graph.nodes.len() {
            return Err("Некорректный узел созвездия");
        }
        let sb_free = self.config.mode == GameMode::Sandbox
            && actor == PlayerId::P1
            && self.sandbox.as_ref().is_some_and(|s| s.free_instant_build);
        let p = &self.players[actor.index()];
        if p.has_skill_node(idx) {
            return Err("Узел созвездия уже изучен");
        }
        if !p.can_unlock_skill_node(idx) {
            return Err("Сначала изучите смежный узел созвездия!");
        }
        let cost = if sb_free {
            0
        } else {
            p.skill_node_cost(idx, self.config.mode)
                .ok_or("Исследование недоступно")?
        };
        if p.gold < cost {
            return Err("Недостаточно золота для узла созвездия");
        }

        let node = &graph.nodes[idx];
        let mode = self.config.mode;
        let mut hp_gain = 0i32;
        for &(m, val) in &node.mods {
            if m == StatMod::CitadelMaxHp {
                let raw = val.round() as i32;
                hp_gain += match mode {
                    GameMode::TugOfWar => raw * 25,
                    GameMode::CoopVsAi => raw * 2,
                    _ => raw,
                };
            }
        }

        {
            let pl = &mut self.players[actor.index()];
            pl.gold -= cost;
            if pl.constellation_unlocked.len() < NUM_SKILL_NODES {
                pl.constellation_unlocked.resize(NUM_SKILL_NODES, false);
                pl.constellation_unlocked[0] = true;
            }
            pl.constellation_unlocked[idx] = true;
            if hp_gain > 0 && !matches!(mode, GameMode::CoopVsAi | GameMode::TugOfWar) {
                pl.max_hp += hp_gain;
                pl.hp += hp_gain;
            }
        }
        if hp_gain > 0 && matches!(mode, GameMode::CoopVsAi | GameMode::TugOfWar) {
            if mode == GameMode::TugOfWar {
                let side = actor.tug_side();
                for pl in &mut self.players {
                    if pl.id.tug_side() == side && !pl.eliminated {
                        pl.max_hp += hp_gain;
                        pl.hp += hp_gain;
                    }
                }
            } else {
                for pl in &mut self.players {
                    if !pl.eliminated {
                        pl.max_hp += hp_gain;
                        pl.hp += hp_gain;
                    }
                }
            }
        }

        let (fx, fy) = if mode == GameMode::TugOfWar {
            let cy = TUG_ROWS as f32 * 0.5;
            if actor.tug_side() == 0 { (2.8, cy) } else { (TUG_COLS as f32 - 2.8, cy) }
        } else {
            self.arena_center_for(actor)
        };
        self.floating_texts.push(FloatingText {
            arena: actor,
            x: fx,
            y: fy - 0.35,
            text: format!("✦ {}!", node.name),
            kind: FloatingKind::Gold,
            ttl: 1.45,
        });
        Ok(())
    }

    fn sync_legacy_tiers_from_branch(pl: &mut PlayerState, branch: TechBranch, new_lv: u8) {
        let mut mark_tier = |tier: u8| {
            let idx = (tier - 1) as usize;
            if !pl.unlocked_techs[idx] {
                pl.unlocked_techs[idx] = true;
            }
        };
        match branch {
            TechBranch::Defense => {
                mark_tier(1);
            }
            TechBranch::Energy => {
                mark_tier(1);
                mark_tier(2);
                if new_lv >= 2 {
                    mark_tier(3);
                }
            }
            TechBranch::Artillery => {
                mark_tier(1);
                mark_tier(4);
            }
            TechBranch::Robotics => {
                mark_tier(1);
                mark_tier(2);
                mark_tier(3);
                mark_tier(4);
                mark_tier(5);
            }
            TechBranch::Special => {
                for t in 1..=6 {
                    mark_tier(t);
                }
            }
            _ => {}
        }
        pl.research_tier = pl.unlocked_techs.iter().filter(|&&b| b).count() as u8;
    }

    fn update_tech_timers_and_automation(&mut self, dt: f32) {
        let mode = self.config.mode;
        let theme = self.config.theme;
        let n_players = self.players.len();
        let mut drone_shots: Vec<(PlayerId, f32, f32, u32, f32, f32, f32)> = Vec::new();
        let mut airstrikes: Vec<(PlayerId, PlayerId, f32, f32, f32)> = Vec::new();
        let mut completed_defense_team_hp: Vec<(PlayerId, i32)> = Vec::new();
        let mut announcements: Vec<(PlayerId, String, FloatingKind)> = Vec::new();

        for p_idx in 0..n_players {
            if self.players[p_idx].eliminated {
                continue;
            }
            let pid = self.players[p_idx].id;

            // 1. Active Research countdown
            if let Some(mut active) = self.players[p_idx].active_tech.take() {
                let speed = self.players[p_idx].research_speed_mult();
                active.remaining_sec -= dt * speed;
                if active.remaining_sec <= 0.0 {
                    let b = active.branch;
                    let new_lv = active.target_level.clamp(1, TechBranch::MAX_LEVEL);
                    self.players[p_idx].branch_levels[b.index()] = new_lv;
                    Self::sync_legacy_tiers_from_branch(&mut self.players[p_idx], b, new_lv);
                    match b {
                        TechBranch::Economy => {
                            let bonus = [0, 4, 6, 10][new_lv as usize] as i64;
                            self.players[p_idx].income += bonus;
                        }
                        TechBranch::Defense => {
                            let raw_hp = [0, 8, 10, 14][new_lv as usize];
                            let hp_gain = match mode {
                                GameMode::TugOfWar => raw_hp * 25,
                                GameMode::CoopVsAi => raw_hp * 2,
                                _ => raw_hp,
                            };
                            if mode == GameMode::CoopVsAi || mode == GameMode::TugOfWar {
                                completed_defense_team_hp.push((pid, hp_gain));
                            } else {
                                self.players[p_idx].max_hp += hp_gain;
                                self.players[p_idx].hp += hp_gain;
                            }
                        }
                        TechBranch::Special => {
                            let bonus = [0, 15, 20, 25][new_lv as usize] as i64;
                            self.players[p_idx].income += bonus;
                        }
                        _ => {}
                    }
                    announcements.push((
                        pid,
                        format!("{} Ур.{}!", b.epoch_title(theme), new_lv),
                        FloatingKind::Gold,
                    ));
                } else {
                    self.players[p_idx].active_tech = Some(active);
                }
            }

            // 2. Robotics Autonomous Drone shots (branch + Constellation Drone Salvo synergy)
            let rob_lv = self.players[p_idx].branch_level(TechBranch::Robotics);
            let extra_drones = self.players[p_idx].extra_drone_salvo();
            if rob_lv >= 1 || extra_drones > 0 {
                let drone_mult = self.players[p_idx].drone_damage_mult();
                self.players[p_idx].drone_timer -= dt;
                if self.players[p_idx].drone_timer <= 0.0 {
                    let interval = if rob_lv >= 1 {
                        [0.0, 1.7, 1.15, 0.75][rob_lv as usize]
                    } else {
                        1.75
                    };
                    self.players[p_idx].drone_timer = interval;
                    let mut targets: Vec<(u32, f32, f32, f32)> = self
                        .units
                        .iter()
                        .filter(|u| Self::tower_can_shoot(mode, pid, u.target_player) && u.hp > 0.0)
                        .map(|u| (u.id, u.x, u.y, u.path_dist))
                        .collect();
                    targets.sort_by(|a, b| b.3.total_cmp(&a.3));
                    let salvos = (1 + extra_drones as usize).min(targets.len());
                    if salvos > 0 {
                        let (sx, sy) = self
                            .towers
                            .iter()
                            .find(|t| t.owner == pid)
                            .map(|t| (t.x, t.y - 0.35))
                            .unwrap_or_else(|| match mode {
                                GameMode::TugOfWar => (
                                    if pid.tug_side() == 0 { 1.0 } else { TUG_COLS as f32 - 1.0 },
                                    TUG_ROWS as f32 * 0.5,
                                ),
                                GameMode::CoopVsAi => coop_citadel_pos(n_players),
                                _ => (DUAL_COLS as f32 * 0.5, DUAL_ROWS as f32 - 2.0),
                            });
                        let eff_lv = rob_lv.max(1) as f32;
                        let dmg = (24.0 + self.wave.max(1) as f32 * 7.5) * eff_lv * drone_mult;
                        for (tid, tx, ty, _) in targets.into_iter().take(salvos) {
                            drone_shots.push((pid, sx, sy, tid, tx, ty, dmg));
                        }
                    }
                }
            }

            // 3. Aviation Aerial Airstrikes
            let av_lv = self.players[p_idx].branch_level(TechBranch::Aviation);
            if av_lv >= 1 {
                let av_mult = self.players[p_idx].drone_damage_mult();
                self.players[p_idx].aviation_timer -= dt;
                if self.players[p_idx].aviation_timer <= 0.0 {
                    let interval = [0.0, 13.0, 9.5, 6.5][av_lv as usize];
                    self.players[p_idx].aviation_timer = interval;
                    if let Some(lead) = self
                        .units
                        .iter()
                        .filter(|u| Self::tower_can_shoot(mode, pid, u.target_player) && u.hp > 0.0)
                        .max_by(|a, b| a.path_dist.total_cmp(&b.path_dist))
                    {
                        let dmg = (58.0 + self.wave.max(1) as f32 * 18.0) * av_lv as f32 * av_mult;
                        airstrikes.push((pid, lead.target_player, lead.x, lead.y, dmg));
                    }
                }
            }

            // 4. Special Tech Periodic Overcharge Surge
            let sp_lv = self.players[p_idx].branch_level(TechBranch::Special);
            if sp_lv >= 1 {
                self.players[p_idx].special_pulse_timer -= dt;
                if self.players[p_idx].special_pulse_timer <= 0.0 {
                    self.players[p_idx].special_pulse_timer = [0.0, 16.0, 13.0, 10.0][sp_lv as usize];
                    let surge_dur = 3.2 + sp_lv as f32;
                    self.players[p_idx].overdrive_timer =
                        self.players[p_idx].overdrive_timer.max(surge_dur);
                }
            }
        }

        // Apply team-wide Defense Citadel HP boosts cleanly
        for (pid, hp_gain) in completed_defense_team_hp {
            if mode == GameMode::TugOfWar {
                let side = pid.tug_side();
                for pl in &mut self.players {
                    if pl.id.tug_side() == side && !pl.eliminated {
                        pl.max_hp += hp_gain;
                        pl.hp += hp_gain;
                    }
                }
            } else {
                for pl in &mut self.players {
                    if !pl.eliminated {
                        pl.max_hp += hp_gain;
                        pl.hp += hp_gain;
                    }
                }
            }
        }

        for (pid, text, kind) in announcements {
            let (fx, fy) = if mode == GameMode::TugOfWar {
                (
                    if pid.tug_side() == 0 { 2.8 } else { TUG_COLS as f32 - 2.8 },
                    TUG_ROWS as f32 * 0.5,
                )
            } else {
                self.arena_center_for(pid)
            };
            self.floating_texts.push(FloatingText {
                arena: pid,
                x: fx,
                y: fy,
                text,
                kind,
                ttl: 2.0,
            });
        }

        for (pid, sx, sy, uid, tx, ty, dmg) in drone_shots {
            self.effects.push(VisualEffect {
                kind: EffectKind::Beam {
                    x1: sx,
                    y1: sy,
                    x2: tx,
                    y2: ty,
                    arena: pid,
                },
                color_idx: 3,
                ttl: 0.16,
                max_ttl: 0.16,
            });
            self.apply_damage_to_unit(pid, None, uid, dmg, true, 0.0, 0.0, 0.0, 0.0);
        }

        for (pid, target_arena, tx, ty, dmg) in airstrikes {
            let r_sq = 1.65 * 1.65;
            let victims: Vec<u32> = self
                .units
                .iter()
                .filter(|u| Self::tower_can_shoot(mode, pid, u.target_player) && u.hp > 0.0)
                .filter(|u| (u.x - tx).powi(2) + (u.y - ty).powi(2) <= r_sq)
                .map(|u| u.id)
                .collect();
            for vid in victims {
                self.apply_damage_to_unit(pid, None, vid, dmg, false, 0.0, 0.0, 0.0, 0.0);
            }
            self.effects.push(VisualEffect {
                kind: EffectKind::Beam {
                    x1: (tx - 1.8).max(0.2),
                    y1: (ty - 3.6).max(0.1),
                    x2: tx,
                    y2: ty,
                    arena: target_arena,
                },
                color_idx: 2,
                ttl: 0.28,
                max_ttl: 0.28,
            });
            self.effects.push(VisualEffect {
                kind: EffectKind::Explosion {
                    x: tx,
                    y: ty,
                    radius: 1.65,
                    arena: target_arena,
                },
                color_idx: 1,
                ttl: 0.36,
                max_ttl: 0.36,
            });
            self.floating_texts.push(FloatingText {
                arena: target_arena,
                x: tx,
                y: ty - 0.45,
                text: "АВИАНАЛЁТ!".to_string(),
                kind: FloatingKind::Info,
                ttl: 0.9,
            });
        }
    }

    fn update_supply_drops(&mut self, dt: f32) {
        for d in &mut self.supply_drops {
            d.ttl -= dt;
        }
        self.supply_drops.retain(|d| d.ttl > 0.0);

        if self.wave == 0 {
            return;
        }
        self.drop_spawn_timer -= dt;
        if self.drop_spawn_timer > 0.0 {
            return;
        }
        self.drop_spawn_timer = 15.0;

        let spawn_targets: Vec<PlayerId> = if self.config.mode == GameMode::CoopVsAi {
            vec![PlayerId::P1]
        } else {
            self.players
                .iter()
                .filter(|p| !p.eliminated)
                .map(|p| p.id)
                .collect()
        };

        for pid in spawn_targets {
            let active_cnt = self.supply_drops.iter().filter(|d| d.arena == pid).count();
            let max_drops = if self.config.mode == GameMode::CoopVsAi { 3 } else { 2 };
            if active_cnt >= max_drops {
                continue;
            }
            let spots = bot_candidate_spots_with_players(
                self.config.mode,
                self.config.layout,
                self.players.len(),
                pid,
            );
            let free: Vec<(f32, f32)> = spots
                .into_iter()
                .filter(|&(x, y)| {
                    !self
                        .towers
                        .iter()
                        .any(|t| (t.owner == pid || self.config.mode.is_shared_board()) && (t.x - x).hypot(t.y - y) < 0.85)
                        && !self
                            .farms
                            .iter()
                            .any(|f| (f.owner == pid || self.config.mode.is_shared_board()) && (f.x - x).hypot(f.y - y) < 0.85)
                        && !self
                            .supply_drops
                            .iter()
                            .any(|d| d.arena == pid && (d.x - x).hypot(d.y - y) < 1.1)
                })
                .collect();
            if free.is_empty() {
                continue;
            }
            let pick = (self.next_rand() as usize) % free.len();
            let (dx, dy) = free[pick];
            let k_idx = (self.next_rand() as usize) % DropKind::ALL.len();
            let kind = DropKind::ALL[k_idx];
            let id = self.alloc_id();
            self.supply_drops.push(SupplyDrop {
                id,
                arena: pid,
                kind,
                x: dx,
                y: dy,
                ttl: 18.0,
                max_ttl: 18.0,
            });
            self.floating_texts.push(FloatingText {
                arena: pid,
                x: dx,
                y: dy - 0.35,
                text: "🎁 Груз!".to_string(),
                kind: FloatingKind::Info,
                ttl: 1.1,
            });
        }
    }

    pub fn step(&mut self, dt: f32) {
        if self.is_paused() {
            return;
        }
        if self.winner.is_some() {
            // Keep visual effects fading smoothly even right after win
            self.update_effects(dt);
            return;
        }
        self.tick += 1;
        let prev_elapsed = self.elapsed;
        self.elapsed += dt;
        if self.config.mode == GameMode::TugOfWar {
            let old_s = tug_siege_status(prev_elapsed, self.config.time_limit);
            let new_s = tug_siege_status(self.elapsed, self.config.time_limit);
            if new_s.phase > old_s.phase {
                let heal_pct = (new_s.heal_mult * 100.0).round() as i32;
                let msg = if heal_pct <= 0 {
                    format!(
                        "🔥 {}! Лечение 0%, урон x{:.1}!",
                        new_s.label, new_s.breach_mult
                    )
                } else {
                    format!(
                        "⚔ {}: лечение {}%, урон x{:.1}",
                        new_s.label, heal_pct, new_s.breach_mult
                    )
                };
                self.floating_texts.push(FloatingText {
                    arena: PlayerId::P1,
                    x: TUG_COLS as f32 * 0.5,
                    y: TUG_ROWS as f32 * 0.5,
                    text: msg,
                    kind: if new_s.phase >= 2 {
                        FloatingKind::Damage
                    } else {
                        FloatingKind::Info
                    },
                    ttl: 3.4,
                });
            }
        }
        self.call_wave_cooldown = (self.call_wave_cooldown - dt).max(0.0);
        self.clash_spark_cd = (self.clash_spark_cd - dt).max(0.0);

        for p in &mut self.players {
            for cd in &mut p.ability_cd {
                *cd = (*cd - dt).max(0.0);
            }
            p.overdrive_timer = (p.overdrive_timer - dt).max(0.0);
            p.repair_cd = (p.repair_cd - dt).max(0.0);
            p.superweapon_cd = (p.superweapon_cd - dt).max(0.0);
            p.econ_penalty_timer = (p.econ_penalty_timer - dt).max(0.0);
        }

        // 0a. Active Superweapon countdown warnings & detonations
        self.update_superweapons(dt);

        // 0b. Tech study countdowns + Robotics drones + Aviation strikes + Special pulse
        self.update_tech_timers_and_automation(dt);

        // 1. Income ticks (all living players)
        self.income_timer -= dt;
        if self.income_timer <= 0.0 {
            self.income_timer += INCOME_INTERVAL;
            for p_idx in 0..self.players.len() {
                if self.players[p_idx].eliminated {
                    continue;
                }
                let base_inc = self.players[p_idx].effective_income_rate();
                let inc = if self.config.mode == GameMode::ChaosRandom
                    && self.chaos_event == ChaosEvent::GoldenRain
                {
                    (base_inc * 3) / 2
                } else {
                    base_inc
                };
                self.players[p_idx].gold += inc;
                let pid = self.players[p_idx].id;
                let (fx, fy) = match self.config.mode {
                    GameMode::TugOfWar => {
                        let cy = TUG_ROWS as f32 * 0.5;
                        if pid.tug_side() == 0 {
                            (1.6, cy)
                        } else {
                            (TUG_COLS as f32 - 1.6, cy)
                        }
                    }
                    _ => self.citadel_pos_for(pid),
                };
                self.floating_texts.push(FloatingText {
                    arena: pid,
                    x: fx,
                    y: fy,
                    text: format!("+{}", format_gold_i64(inc)),
                    kind: FloatingKind::Gold,
                    ttl: 1.1,
                });
            }
        }

        // 1b. Economic Farm harvest cycles (every 12s per Farm, Lv I = +100)
        for idx in 0..self.farms.len() {
            let owner = self.farms[idx].owner;
            if self.players[owner.index()].eliminated {
                continue;
            }
            self.farms[idx].harvest_timer -= dt;
            if self.farms[idx].harvest_timer <= 0.0 {
                self.farms[idx].harvest_timer += FARM_INCOME_INTERVAL;
                let base_harvest = self.players[owner.index()].effective_farm_income(self.farms[idx].level);
                let harvest = if self.config.mode == GameMode::ChaosRandom
                    && self.chaos_event == ChaosEvent::GoldenRain
                {
                    (base_harvest * 3) / 2
                } else {
                    base_harvest
                };
                self.players[owner.index()].gold += harvest;
                self.farms[idx].total_generated += harvest;
                let (fx, fy) = (self.farms[idx].x, self.farms[idx].y);
                self.floating_texts.push(FloatingText {
                    arena: owner,
                    x: fx,
                    y: fy - 0.40,
                    text: format!("+{}", format_gold_i64(harvest)),
                    kind: FloatingKind::Gold,
                    ttl: 1.25,
                });
            }
        }

        // 2. Wave timer
        let sb_wave_freeze = self.config.mode == GameMode::Sandbox
            && self.sandbox.as_ref().is_some_and(|s| s.wave_freeze);
        if sb_wave_freeze {
            self.wave_timer = 15.0;
        } else {
            self.wave_timer -= dt;
            if self.wave_timer <= 0.0 {
                self.trigger_next_wave();
            }
        }

        // 3. Process pending spawns
        self.process_spawns(dt);

        // 4. Move units & melee clash in TugOfWar
        self.update_units(dt);

        // 5. Towers target & shoot
        self.update_towers(dt);

        // 6. Projectiles hit
        self.update_projectiles(dt);

        // 7. Visual effects, supply drops & floating text
        self.update_supply_drops(dt);
        self.update_effects(dt);

        // 8. Check win condition & Sandbox invariants
        self.sync_sandbox_gold();
        if self.config.mode == GameMode::Sandbox {
            if let Some(p1) = self.players.first_mut() {
                p1.hp = p1.hp.max(1);
            }
        } else {
            self.check_winner();
        }
    }

    fn trigger_next_wave(&mut self) {
        self.wave += 1;
        // Wave HP regeneration from Constellation Bastion nodes
        if self.wave >= 2 {
            let tug_heal_mult = if self.config.mode == GameMode::TugOfWar {
                tug_siege_status(self.elapsed, self.config.time_limit).heal_mult
            } else {
                1.0
            };
            for p_idx in 0..self.players.len() {
                if self.players[p_idx].eliminated {
                    continue;
                }
                let regen = self.players[p_idx].wave_hp_regen();
                if regen > 0 {
                    let gain = match self.config.mode {
                        GameMode::TugOfWar => {
                            ((regen as f32) * 25.0 * tug_heal_mult).round() as i32
                        }
                        GameMode::CoopVsAi => regen * 2,
                        _ => regen,
                    };
                    if gain > 0 {
                        let p = &mut self.players[p_idx];
                        p.hp = (p.hp + gain).min(p.max_hp);
                    }
                }
            }
        }
        // Fair wave progression stipend across all modes once waves progress (no send-income inflation)
        if self.wave >= 2 && self.config.mode != GameMode::RaceSurvival {
            let wave_gold = 18 + (self.wave.min(35) as i64) * 3;
            for p in &mut self.players {
                if !p.eliminated {
                    p.gold += wave_gold;
                }
            }
        }
        match self.config.mode {
            GameMode::PvpSend => {
                self.wave_timer = 20.0;
                self.queue_mirror_wave(false);
            }
            GameMode::Triumvirate => {
                self.wave_timer = 20.0;
                self.queue_mirror_wave(true);
            }
            GameMode::CoopVsAi => {
                if self.wave > GameMode::COOP_MAX_WAVES {
                    self.wave = GameMode::COOP_MAX_WAVES;
                    self.wave_timer = 999.0;
                    return;
                }
                self.wave_timer = if self.wave >= GameMode::COOP_MAX_WAVES { 999.0 } else { 18.0 };
                let n = self.players.len().clamp(2, 5);
                let lanes = coop_lane_count(n);
                let team_hp_scale = (1.0 + (n as f32 - 2.0) * 0.14) * wave_hp_multiplier(self.wave, true);
                let reward_scale = wave_reward_multiplier(self.wave);
                if self.wave >= 2 {
                    let coop_stipend = 24 + (self.wave.min(25) as i64) * 4;
                    for p in &mut self.players {
                        if !p.eliminated {
                            p.gold += coop_stipend;
                        }
                    }
                }
                let per_lane = 3 + ((self.wave as usize + 1) / 2).min(7);
                let is_boss_wave = self.wave % 5 == 0;
                let is_overlord_wave = self.wave >= 10 && self.wave % 10 == 0;
                let overlord_scale =
                    (overlord_hp_for_wave(self.wave) / 10_000.0) * (1.0 + (n as f32 - 2.0) * 0.14);
                for l in 0..lanes {
                    for i in 0..per_lane {
                        let kind = if is_overlord_wave
                            && l == (self.wave as usize / 10) % lanes
                            && i == per_lane - 1
                        {
                            UnitKind::Overlord
                        } else if self.wave == GameMode::COOP_MAX_WAVES && i == per_lane - 1 {
                            UnitKind::Boss
                        } else if is_boss_wave && l == (self.wave as usize / 5) % lanes && i == per_lane - 1 {
                            UnitKind::Boss
                        } else if self.wave >= 6 && (i + l) % 6 == 5 {
                            UnitKind::Specter
                        } else if self.wave >= 5 && (i + l) % 5 == 3 {
                            UnitKind::Healer
                        } else if self.wave >= 4 && (i + l) % 4 == 2 {
                            UnitKind::Runner
                        } else if self.wave >= 3 && (i + l) % 3 == 2 {
                            UnitKind::Tank
                        } else if self.wave >= 2 && (i + l) % 2 == 1 {
                            UnitKind::Soldier
                        } else if self.wave % 3 == 0 && i == 0 {
                            UnitKind::Swarm
                        } else {
                            UnitKind::Scout
                        };
                        let sub = kind.spawn_count();
                        let unit_hp_scale = if kind == UnitKind::Overlord {
                            overlord_scale
                        } else {
                            team_hp_scale
                        };
                        for s in 0..sub {
                            self.pending_spawns.push(PendingSpawn {
                                delay: (i as f32 * 0.62) + (s as f32 * 0.20) + (l as f32 * 0.10),
                                target_player: PlayerId((l % n) as u8),
                                sent_by: None,
                                kind,
                                lane: l as u8,
                                hp_scale: unit_hp_scale,
                                reward_scale,
                            });
                        }
                    }
                }
            }
            GameMode::RaceSurvival | GameMode::Sandbox => {
                self.wave_timer = 19.0;
                let wave_gold = (28.0 * wave_reward_multiplier(self.wave)) as i64
                    + (self.wave.min(35) as i64) * 4;
                for p in &mut self.players {
                    if !p.eliminated {
                        p.gold += wave_gold;
                    }
                }
                self.queue_mirror_wave(true);
                if self.config.mode == GameMode::Sandbox {
                    let extra_count = self
                        .sandbox
                        .as_ref()
                        .map_or(0, |s| s.extra_portals.len().min(6));
                    let hp_scale = wave_hp_multiplier(self.wave, true);
                    let reward_scale = wave_reward_multiplier(self.wave);
                    for p_idx in 0..extra_count {
                        for k in 0..3 {
                            self.pending_spawns.push(PendingSpawn {
                                delay: 0.4 * k as f32,
                                target_player: PlayerId::P1,
                                sent_by: None,
                                kind: if k == 2 && self.wave % 3 == 0 {
                                    UnitKind::Tank
                                } else {
                                    UnitKind::Soldier
                                },
                                lane: (100 + p_idx) as u8,
                                hp_scale,
                                reward_scale,
                            });
                        }
                    }
                }
            }
            GameMode::ChaosRandom => {
                self.wave_timer = 18.0;
                let idx = (self.next_rand() as usize) % ChaosEvent::ACTIVE.len();
                let mut ev = ChaosEvent::ACTIVE[idx];
                if ev == self.chaos_event {
                    ev = ChaosEvent::ACTIVE[(idx + 1) % ChaosEvent::ACTIVE.len()];
                }
                self.chaos_event = ev;

                let alive_indices: Vec<usize> = self
                    .players
                    .iter()
                    .enumerate()
                    .filter(|(_, p)| !p.eliminated)
                    .map(|(i, _)| i)
                    .collect();

                for p_idx in alive_indices {
                    let pid = self.players[p_idx].id;
                    self.floating_texts.push(FloatingText {
                        arena: pid,
                        x: 5.0,
                        y: 1.35,
                        text: format!("🎲 {}", ev.display_name()),
                        kind: FloatingKind::Info,
                        ttl: 2.3,
                    });
                    match ev {
                        ChaosEvent::GoldenRain => {
                            self.players[p_idx].gold += 110;
                            self.floating_texts.push(FloatingText {
                                arena: pid,
                                x: 5.0,
                                y: 2.15,
                                text: "+110🎲 зол.".to_string(),
                                kind: FloatingKind::Gold,
                                ttl: 1.4,
                            });
                        }
                        ChaosEvent::TurretFrenzy => {
                            self.players[p_idx].overdrive_timer =
                                self.players[p_idx].overdrive_timer.max(17.5);
                        }
                        ChaosEvent::FreeUpgrade => {
                            let candidates: Vec<usize> = self
                                .towers
                                .iter()
                                .enumerate()
                                .filter(|(_, t)| t.owner == pid && t.level < 5)
                                .map(|(ti, _)| ti)
                                .collect();
                            if !candidates.is_empty() {
                                let pick = (self.next_rand() as usize) % candidates.len();
                                let ti = candidates[pick];
                                let upg_val = self.towers[ti]
                                    .kind
                                    .upgrade_cost(self.towers[ti].level)
                                    .unwrap_or(0);
                                self.towers[ti].level += 1;
                                self.towers[ti].invested_gold += upg_val;
                                let (tx, ty, new_lv) = (
                                    self.towers[ti].x,
                                    self.towers[ti].y,
                                    self.towers[ti].level,
                                );
                                self.floating_texts.push(FloatingText {
                                    arena: pid,
                                    x: tx,
                                    y: ty - 0.35,
                                    text: format!("🎁 Ур.{}!", new_lv),
                                    kind: FloatingKind::Gold,
                                    ttl: 1.4,
                                });
                            }
                        }
                        _ => {}
                    }
                }
                self.queue_mirror_wave(true);
            }
            GameMode::TugOfWar => {
                let siege = tug_siege_status(self.elapsed, self.config.time_limit);
                self.wave_timer = siege.wave_interval;
                let tug_eff_wave = (1 + (self.elapsed / 28.0) as u32).min(self.wave.max(1));
                let hp_scale = wave_hp_multiplier(tug_eff_wave, false) * siege.wave_hp_mult * 0.78;
                let reward_scale = wave_reward_multiplier(self.wave);
                // Each side gets escalating automatic siege troops on both lanes
                for &target_player in &[PlayerId::P2, PlayerId::P1] {
                    for lane in 0..=1u8 {
                        let mut push_unit = |delay: f32, kind: UnitKind, unit_hp: f32| {
                            self.pending_spawns.push(PendingSpawn {
                                delay,
                                target_player,
                                sent_by: None,
                                kind,
                                lane,
                                hp_scale: unit_hp,
                                reward_scale,
                            });
                        };
                        push_unit(0.0, UnitKind::Scout, hp_scale);
                        push_unit(0.55, UnitKind::Soldier, hp_scale);
                        if self.wave >= 3 {
                            push_unit(
                                1.0,
                                if self.wave % 2 == 0 {
                                    UnitKind::Runner
                                } else {
                                    UnitKind::Swarm
                                },
                                hp_scale,
                            );
                        }
                        if self.wave % 3 == 0 || siege.phase >= 2 {
                            push_unit(1.45, UnitKind::Tank, hp_scale);
                        }
                        if self.wave >= 6 && (self.wave % 2 == 0 || siege.phase >= 2) {
                            push_unit(1.9, UnitKind::Healer, hp_scale);
                        }
                        if self.wave >= 8 && (self.wave % 3 == 0 || siege.phase >= 3) {
                            push_unit(2.3, UnitKind::Specter, hp_scale);
                        }
                        if self.wave % 5 == 0 || (siege.phase >= 3 && self.wave % 2 == 0) {
                            push_unit(2.7, UnitKind::Boss, hp_scale);
                        }
                    }
                    let spawn_overlord = (self.wave >= 10 && self.wave % 10 == 0)
                        || (siege.phase >= 3 && self.wave % 4 == 0)
                        || (siege.phase >= 4 && self.wave % 2 == 0);
                    if spawn_overlord {
                        let overlord_scale = (overlord_hp_for_wave(self.wave) / 10_000.0)
                            * siege.wave_hp_mult.sqrt();
                        let lanes = if siege.phase >= 4 { &[0u8, 1u8][..] } else { &[((self.wave as u8) / 2) % 2][..] };
                        for &ol_lane in lanes {
                            self.pending_spawns.push(PendingSpawn {
                                delay: 3.1,
                                target_player,
                                sent_by: None,
                                kind: UnitKind::Overlord,
                                lane: ol_lane,
                                hp_scale: overlord_scale,
                                reward_scale,
                            });
                        }
                    }
                }
            }
        }
        if self.wave >= 10 && self.wave % 10 == 0 {
            let (fx, fy) = self.arena_center_for(PlayerId::P1);
            let hp_txt = format_compact_hp(overlord_hp_for_wave(self.wave));
            self.floating_texts.push(FloatingText {
                arena: PlayerId::P1,
                x: fx,
                y: fy - 0.6,
                text: format!("МЕГА-БОСС ВОЛНЫ {}: {} HP!", self.wave, hp_txt),
                kind: FloatingKind::Damage,
                ttl: 3.2,
            });
        }
    }

    fn queue_mirror_wave(&mut self, intense: bool) {
        let w = self.wave;
        let is_chaos = self.config.mode == GameMode::ChaosRandom;
        let mut hp_scale = wave_hp_multiplier(w, intense);
        if w >= 3 {
            hp_scale *= 1.15;
        }
        let mut reward_scale = wave_reward_multiplier(w);

        let mut list: Vec<(UnitKind, f32)> = Vec::new();
        let mut count = (7 + (w as usize).min(27)).min(34);
        if is_chaos {
            match self.chaos_event {
                ChaosEvent::SwarmInvasion => {
                    count = ((count as f32) * 1.60).round() as usize;
                    hp_scale *= 0.78;
                }
                ChaosEvent::TurboGold => reward_scale *= 2.0,
                ChaosEvent::HeavyMetal => reward_scale *= 2.5,
                ChaosEvent::FreeUpgrade => reward_scale *= 1.25,
                _ => {}
            }
        }
        let has_overlord = w >= 10 && w % 10 == 0;
        let overlords = if has_overlord { 1 + (w / 40) as usize } else { 0 };
        let bosses = if w % 5 == 0 { 1 + (w / 25) as usize } else { 0 };
        for i in 0..count {
            let kind = if has_overlord && i >= count.saturating_sub(overlords) {
                UnitKind::Overlord
            } else if bosses > 0 && i >= count.saturating_sub(overlords + bosses) {
                UnitKind::Boss
            } else if w >= 6 && i % 8 == 6 {
                UnitKind::Specter
            } else if w >= 5 && i % 6 == 4 {
                UnitKind::Healer
            } else if w >= 4 && i % 5 == 3 {
                UnitKind::Runner
            } else if w >= 3 && i % 4 == 2 {
                UnitKind::Tank
            } else if w >= 2 && i % 3 == 1 {
                UnitKind::Soldier
            } else if w % 3 == 0 && i % 2 == 0 {
                UnitKind::Swarm
            } else {
                UnitKind::Scout
            };
            list.push((kind, i as f32 * 0.48));
        }

        let alive_ids: Vec<PlayerId> = self
            .players
            .iter()
            .filter(|p| !p.eliminated)
            .map(|p| p.id)
            .collect();

        let overlord_scale = overlord_hp_for_wave(w) / 10_000.0;
        for &(kind, delay) in &list {
            let sub_count = kind.spawn_count();
            let item_hp_scale = if kind == UnitKind::Overlord {
                overlord_scale
            } else {
                hp_scale
            };
            for s in 0..sub_count {
                let d = delay + s as f32 * 0.18;
                for &player in &alive_ids {
                    self.pending_spawns.push(PendingSpawn {
                        delay: d,
                        target_player: player,
                        sent_by: None,
                        kind,
                        lane: 0,
                        hp_scale: item_hp_scale,
                        reward_scale,
                    });
                }
            }
        }
    }

    fn process_spawns(&mut self, dt: f32) {
        let mut ready = Vec::new();
        let mut remaining = Vec::with_capacity(self.pending_spawns.len());
        for mut sp in self.pending_spawns.drain(..) {
            sp.delay -= dt;
            if sp.delay <= 0.0 {
                ready.push(sp);
            } else {
                remaining.push(sp);
            }
        }
        self.pending_spawns = remaining;

        let mut armor_bonus = wave_armor_bonus(self.wave);
        let mut speed_mult = wave_speed_multiplier(self.wave);
        if self.config.mode == GameMode::ChaosRandom {
            match self.chaos_event {
                ChaosEvent::TurboGold => speed_mult *= 1.35,
                ChaosEvent::HeavyMetal => armor_bonus += 6.0,
                _ => {}
            }
        }
        let is_tug = self.config.mode == GameMode::TugOfWar;
        let tug_siege = is_tug.then(|| tug_siege_status(self.elapsed, self.config.time_limit));

        for sp in ready {
            if !matches!(self.config.mode, GameMode::TugOfWar | GameMode::CoopVsAi)
                && self
                    .players
                    .get(sp.target_player.index())
                    .map_or(true, |p| p.eliminated)
            {
                continue;
            }
            let pts = self.effective_waypoints(sp.target_player, sp.lane);
            let (sx, sy, _) = sample_path(&pts, 0.0);
            let st = sp.kind.base_stats();
            let max_hp = (st.max_hp * sp.hp_scale).round();
            let raw_reward = (st.kill_reward as f32) * sp.reward_scale;
            // Every killed enemy yields 100% coin bounty immediately (never inflating passive income).
            let reward = raw_reward.round() as i32;
            let sent_speed = sp
                .sent_by
                .and_then(|att| self.players.get(att.index()))
                .map_or(1.0, |p| p.sent_speed_mult());
            let tug_wave_speed = tug_siege.map_or(1.0, |s| s.wave_speed_mult);
            let tug_sent_speed = if is_tug && sp.sent_by.is_some() { 1.06 } else { 1.0 };
            let tug_sent_breach = if is_tug && sp.sent_by.is_some() { 1.25 } else { 1.0 };
            let tug_melee_mult = if is_tug {
                tug_siege.map_or(1.0, |s| 1.0 + s.phase as f32 * 0.08)
                    * if sp.sent_by.is_some() { 1.15 } else { 1.0 }
            } else {
                1.0
            };
            let id = self.alloc_id();
            self.units.push(EnemyUnit {
                id,
                target_player: sp.target_player,
                sent_by: sp.sent_by,
                kind: sp.kind,
                lane: sp.lane,
                x: sx,
                y: sy,
                path_dist: 0.0,
                hp: max_hp,
                max_hp,
                speed: st.speed * speed_mult * sent_speed * tug_wave_speed * tug_sent_speed,
                armor: st.armor + armor_bonus,
                kill_reward: reward.max(2),
                base_damage: st.base_damage,
                citadel_damage: ((st.citadel_damage as f32) * tug_sent_breach).round() as i32,
                melee_dps: st.melee_dps * tug_melee_mult,
                radius: st.radius,
                slow_timer: 0.0,
                slow_factor: 0.0,
                hit_flash: 0.0,
                in_combat: false,
                poison_dps: 0.0,
                poison_timer: 0.0,
                armor_shred: 0.0,
                heal_cd: if sp.kind == UnitKind::Healer { 1.6 } else { 0.0 },
            });
        }
    }

    fn update_units(&mut self, dt: f32) {
        // First handle TugOfWar melee clashes
        if self.config.mode == GameMode::TugOfWar {
            let len = self.units.len();
            let mut damage_accum = vec![0.0f32; len];
            let mut in_combat_flags = vec![false; len];
            let mut spark_positions: Vec<(f32, f32)> = Vec::new();

            for i in 0..len {
                if self.units[i].hp <= 0.0 {
                    continue;
                }
                let ui = &self.units[i];
                let mut best_j: Option<(usize, f32)> = None;
                for j in 0..len {
                    if i == j || self.units[j].hp <= 0.0 {
                        continue;
                    }
                    let uj = &self.units[j];
                    if ui.target_player.tug_side() == uj.target_player.tug_side()
                        || ui.lane != uj.lane
                    {
                        continue;
                    }
                    let dx = ui.x - uj.x;
                    let dy = ui.y - uj.y;
                    let d = (dx * dx + dy * dy).sqrt();
                    let engage_dist = ui.radius + uj.radius + 0.30;
                    if d <= engage_dist {
                        if best_j.map_or(true, |(_, bd)| d < bd) {
                            best_j = Some((j, d));
                        }
                    }
                }
                if let Some((j, _)) = best_j {
                    in_combat_flags[i] = true;
                    let armor = self.units[j].armor;
                    let eff_dps = (ui.melee_dps - armor * 0.45).max(4.0);
                    damage_accum[j] += eff_dps * dt;
                    if self.clash_spark_cd <= 0.0 && spark_positions.len() < 6 {
                        spark_positions.push((
                            (ui.x + self.units[j].x) * 0.5,
                            (ui.y + self.units[j].y) * 0.5,
                        ));
                    }
                }
            }

            if !spark_positions.is_empty() {
                self.clash_spark_cd = 0.28;
                for (sx, sy) in spark_positions {
                    self.effects.push(VisualEffect {
                        kind: EffectKind::ClashSpark { x: sx, y: sy },
                        color_idx: 0,
                        ttl: 0.22,
                        max_ttl: 0.22,
                    });
                }
            }

            for i in 0..len {
                self.units[i].in_combat = in_combat_flags[i];
                if damage_accum[i] > 0.0 {
                    self.units[i].hp -= damage_accum[i];
                    self.units[i].hit_flash = 0.08;
                }
            }
        }

        // Poison DoT & Healer Aura ticks
        let mut heal_pulses: Vec<(f32, f32, PlayerId)> = Vec::new();
        let mut heal_amounts = vec![0.0f32; self.units.len()];
        let mode = self.config.mode;
        let len_u = self.units.len();
        for i in 0..len_u {
            if self.units[i].hp <= 0.0 {
                continue;
            }
            if self.units[i].poison_timer > 0.0 {
                let pct_bonus = (self.units[i].max_hp * 0.012).min(self.units[i].poison_dps * 0.65);
                let pdmg = (self.units[i].poison_dps + pct_bonus) * dt;
                self.units[i].hp -= pdmg;
                self.units[i].poison_timer = (self.units[i].poison_timer - dt).max(0.0);
                if self.units[i].poison_timer <= 0.0 {
                    self.units[i].poison_dps = 0.0;
                    self.units[i].armor_shred = 0.0;
                }
            }
            if self.units[i].kind == UnitKind::Healer && self.units[i].hp > 0.0 {
                self.units[i].heal_cd -= dt;
                if self.units[i].heal_cd <= 0.0 {
                    self.units[i].heal_cd = 2.5;
                    let (hx, hy, h_tp) = (self.units[i].x, self.units[i].y, self.units[i].target_player);
                    let mut healed_cnt = 0usize;
                    for j in 0..len_u {
                        if self.units[j].hp <= 0.0 || self.units[j].hp >= self.units[j].max_hp * 0.99 {
                            continue;
                        }
                        if self.units[j].target_player != h_tp {
                            continue;
                        }
                        let d_sq = (self.units[j].x - hx).powi(2) + (self.units[j].y - hy).powi(2);
                        if d_sq <= 1.85 * 1.85 {
                            heal_amounts[j] += self.units[j].max_hp * 0.08;
                            healed_cnt += 1;
                            if healed_cnt >= 4 {
                                break;
                            }
                        }
                    }
                    if healed_cnt > 0 {
                        heal_pulses.push((hx, hy, h_tp));
                    }
                }
            }
        }
        for i in 0..len_u {
            if heal_amounts[i] > 0.0 && self.units[i].hp > 0.0 {
                self.units[i].hp = (self.units[i].hp + heal_amounts[i]).min(self.units[i].max_hp);
            }
        }
        for (hx, hy, arena) in heal_pulses {
            self.effects.push(VisualEffect {
                kind: EffectKind::HealPulse {
                    x: hx,
                    y: hy,
                    radius: 1.85,
                    arena,
                },
                color_idx: 5,
                ttl: 0.45,
                max_ttl: 0.45,
            });
        }

        // Collect dead units from melee/poison before moving
        let mut kept_units = Vec::with_capacity(self.units.len());
        for u in self.units.drain(..) {
            if u.hp <= 0.0 {
                let defender = u.target_player;
                let rw = u.kill_reward as i64;
                self.players[defender.index()].gold += rw;
                self.players[defender.index()].enemies_killed += 1;
                self.floating_texts.push(FloatingText {
                    arena: defender,
                    x: u.x,
                    y: u.y - 0.25,
                    text: format!("+{}", format_compact_tight(rw as f64)),
                    kind: FloatingKind::Gold,
                    ttl: 0.65,
                });
            } else {
                kept_units.push(u);
            }
        }
        self.units = kept_units;

        // Advance surviving units along their path
        let layout = self.config.layout;
        let players_len = self.players.len();
        let mut leaks: Vec<(PlayerId, Option<PlayerId>, UnitKind, i32, f32, f32)> = Vec::new();
        for u in &mut self.units {
            u.hit_flash = (u.hit_flash - dt).max(0.0);
            if u.slow_timer > 0.0 {
                u.slow_timer = (u.slow_timer - dt).max(0.0);
                if u.slow_timer <= 0.0 {
                    u.slow_factor = 0.0;
                }
            }

            if u.in_combat {
                continue;
            }

            let pts = Self::resolve_waypoints(mode, layout, players_len, self.sandbox.as_ref(), u.target_player, u.lane);
            let raw_slow = if u.kind == UnitKind::Specter {
                let recon_reveal = self.players[u.target_player.index()].branch_level(TechBranch::Recon) >= 1;
                u.slow_factor * if recon_reveal { 0.85 } else { 0.60 }
            } else {
                u.slow_factor
            };
            let slow_mult = (1.0 - raw_slow).clamp(0.25, 1.0);
            u.path_dist += u.speed * slow_mult * dt;
            let total_len = path_total_length(&pts);
            if u.path_dist >= total_len {
                let raw_dmg = match mode {
                    GameMode::TugOfWar => {
                        let mult = tug_siege_status(self.elapsed, self.config.time_limit).breach_mult;
                        ((u.citadel_damage as f32) * mult).round() as i32
                    }
                    _ => u.base_damage,
                };
                let armor_red = self
                    .players
                    .get(u.target_player.index())
                    .map_or(0.0, |p| p.citadel_armor_reduction());
                let dmg = ((raw_dmg as f32) * (1.0 - armor_red)).round().max(1.0) as i32;
                leaks.push((u.target_player, u.sent_by, u.kind, dmg, u.x, u.y));
                u.hp = -1.0; // mark for removal
            } else {
                let (nx, ny, _) = sample_path(&pts, u.path_dist);
                u.x = nx;
                u.y = ny;
            }
        }

        self.units.retain(|u| u.hp > 0.0);

        let cur_wave = self.wave.max(1);
        for (target_player, sent_by, kind, dmg, lx, ly) in leaks {
            if self.config.mode == GameMode::TugOfWar {
                let side = target_player.tug_side();
                for p in &mut self.players {
                    if p.id.tug_side() == side {
                        p.hp = (p.hp - dmg).max(0);
                    }
                }
            } else if self.config.mode == GameMode::CoopVsAi {
                for p in &mut self.players {
                    p.hp = (p.hp - dmg).max(0);
                }
            } else {
                let p = &mut self.players[target_player.index()];
                p.hp = (p.hp - dmg).max(0);
            }
            if let Some(attacker) = sent_by {
                if self
                    .players
                    .get(attacker.index())
                    .map_or(false, |p| !p.eliminated)
                {
                    let raid = kind.breach_bounty(cur_wave) as i64;
                    self.players[attacker.index()].gold += raid;
                    self.floating_texts.push(FloatingText {
                        arena: attacker,
                        x: lx,
                        y: (ly - 0.3).max(0.8),
                        text: format!("⚔ +{} прорыв!", format_gold_i64(raid)),
                        kind: FloatingKind::Gold,
                        ttl: 1.0,
                    });
                }
            }
            self.floating_texts.push(FloatingText {
                arena: target_player,
                x: lx,
                y: ly - 0.3,
                text: format!("-{} HP!", dmg),
                kind: FloatingKind::Damage,
                ttl: 1.0,
            });
            self.effects.push(VisualEffect {
                kind: EffectKind::Explosion {
                    x: lx,
                    y: ly,
                    radius: 0.75,
                    arena: target_player,
                },
                color_idx: 1,
                ttl: 0.35,
                max_ttl: 0.35,
            });
        }
    }

    fn tower_can_shoot(mode: GameMode, tower_owner: PlayerId, unit_target: PlayerId) -> bool {
        match mode {
            GameMode::TugOfWar => tower_owner.tug_side() == unit_target.tug_side(),
            GameMode::CoopVsAi => true,
            _ => tower_owner == unit_target,
        }
    }

    fn update_towers(&mut self, dt: f32) {
        let mut instant_hits: Vec<(u32, PlayerId, u32, f32, bool)> = Vec::new();
        let mut new_projectiles: Vec<Projectile> = Vec::new();
        let mut new_effects: Vec<VisualEffect> = Vec::new();
        let mut allocated_ids = Vec::new();

        let mode = self.config.mode;
        for tower in &mut self.towers {
            if self
                .players
                .get(tower.owner.index())
                .map_or(true, |p| p.eliminated)
            {
                continue;
            }
            tower.cooldown = (tower.cooldown - dt).max(0.0);
            tower.muzzle_flash = (tower.muzzle_flash - dt).max(0.0);
            if tower.cooldown > 0.0 {
                continue;
            }
            let owner_st = &self.players[tower.owner.index()];
            let stats = tower.kind.stats(tower.level);
            let dmg_mult = owner_st.effective_tower_damage_mult(tower.kind);
            let eff_range = stats.range * owner_st.effective_range_mult();
            let eff_interval = stats.fire_interval / owner_st.effective_speed_mult();
            let crit_chance = owner_st.crit_chance();
            let splash_mult = owner_st.splash_radius_mult();
            let extra_bounces = owner_st.extra_tesla_bounces();
            let cryo_dur_bonus = if tower.kind == TowerKind::Slow {
                owner_st.cryo_duration_mult()
            } else {
                1.0
            };
            let mut eff_damage = stats.damage * dmg_mult;
            let range_sq = eff_range * eff_range;

            let mut best_target: Option<(u32, f32, f32, f32)> = None;
            for u in &self.units {
                if !Self::tower_can_shoot(mode, tower.owner, u.target_player) || u.hp <= 0.0 {
                    continue;
                }
                let dx = u.x - tower.x;
                let dy = u.y - tower.y;
                let dist_sq = dx * dx + dy * dy;
                if dist_sq > range_sq {
                    continue;
                }
                let score = match tower.priority {
                    TargetPriority::First => u.path_dist,
                    TargetPriority::Strongest => u.hp * 1000.0 + u.path_dist,
                    TargetPriority::Closest => -dist_sq,
                };
                if best_target.map_or(true, |(_, _, _, best_score)| score > best_score) {
                    best_target = Some((u.id, u.x, u.y, score));
                }
            }

            if let Some((tid, tx, ty, _)) = best_target {
                let crit_hash = ((self.tick.wrapping_mul(6364136223846793005)
                    ^ (tower.id as u64).wrapping_mul(1442695040888963407)
                    ^ (tid as u64))
                    >> 16)
                    % 1000;
                if crit_chance > 0.0 && (crit_hash as f32 / 1000.0) < crit_chance {
                    eff_damage *= owner_st.crit_damage_mult();
                }
                tower.angle = (ty - tower.y).atan2(tx - tower.x);
                let overdrive = self.players[tower.owner.index()].overdrive_timer > 0.0;
                tower.cooldown = if overdrive {
                    eff_interval * 0.50
                } else {
                    eff_interval
                };
                tower.muzzle_flash = 0.12;

                if tower.kind == TowerKind::Sniper {
                    instant_hits.push((tower.id, tower.owner, tid, eff_damage, false));
                    new_effects.push(VisualEffect {
                        kind: EffectKind::Beam {
                            x1: tower.x,
                            y1: tower.y,
                            x2: tx,
                            y2: ty,
                            arena: tower.owner,
                        },
                        color_idx: tower.kind.index() as u8,
                        ttl: 0.18,
                        max_ttl: 0.18,
                    });
                } else if tower.kind == TowerKind::Tesla {
                    let mut bolt_pts = vec![(tower.x, tower.y), (tx, ty)];
                    let mut hit_ids = vec![tid];
                    instant_hits.push((tower.id, tower.owner, tid, eff_damage, true));
                    let mut cur_x = tx;
                    let mut cur_y = ty;
                    let mut bounce_dmg = eff_damage * 0.80;
                    let jump_r_sq = 1.95 * 1.95;
                    for _ in 1..((stats.chain_targets as usize + extra_bounces).max(1)) {
                        let next = self
                            .units
                            .iter()
                            .filter(|u| {
                                Self::tower_can_shoot(mode, tower.owner, u.target_player)
                                    && u.hp > 0.0
                                    && !hit_ids.contains(&u.id)
                            })
                            .filter_map(|u| {
                                let d2 = (u.x - cur_x).powi(2) + (u.y - cur_y).powi(2);
                                (d2 <= jump_r_sq).then_some((u.id, u.x, u.y, d2))
                            })
                            .min_by(|a, b| a.3.total_cmp(&b.3));
                        let Some((nid, nx, ny, _)) = next else {
                            break;
                        };
                        hit_ids.push(nid);
                        bolt_pts.push((nx, ny));
                        instant_hits.push((tower.id, tower.owner, nid, bounce_dmg, true));
                        cur_x = nx;
                        cur_y = ny;
                        bounce_dmg *= 0.80;
                    }
                    new_effects.push(VisualEffect {
                        kind: EffectKind::ChainBolt {
                            points: bolt_pts,
                            arena: tower.owner,
                        },
                        color_idx: tower.kind.index() as u8,
                        ttl: 0.20,
                        max_ttl: 0.20,
                    });
                } else {
                    let speed = match tower.kind {
                        TowerKind::Rapid => 10.5,
                        TowerKind::Splash => 7.0,
                        TowerKind::Slow => 8.5,
                        TowerKind::Venom => 8.2,
                        TowerKind::Tesla => 14.0,
                        TowerKind::Sniper => 16.0,
                    };
                    let proj_id = self.next_id;
                    self.next_id = self.next_id.wrapping_add(1).max(1);
                    allocated_ids.push(proj_id);
                    new_projectiles.push(Projectile {
                        id: proj_id,
                        owner: tower.owner,
                        kind: tower.kind,
                        target_arena: tower.owner,
                        target_id: tid,
                        x: tower.x,
                        y: tower.y,
                        last_tx: tx,
                        last_ty: ty,
                        speed,
                        damage: eff_damage,
                        splash_radius: stats.splash_radius * splash_mult,
                        slow_factor: stats.slow_factor,
                        slow_duration: stats.slow_duration * cryo_dur_bonus,
                        armor_pierce: stats.armor_pierce,
                        poison_dps: stats.poison_dps * dmg_mult,
                        armor_shred: stats.armor_shred,
                    });
                }
            }
        }

        self.projectiles.extend(new_projectiles);
        self.effects.extend(new_effects);

        for (tower_id, owner, tid, dmg, is_tesla) in instant_hits {
            let final_dmg = if is_tesla
                && self
                    .units
                    .iter()
                    .any(|u| u.id == tid && u.kind == UnitKind::Specter)
            {
                dmg * 1.35
            } else {
                dmg
            };
            self.apply_damage_to_unit(
                owner,
                Some(tower_id),
                tid,
                final_dmg,
                true,
                0.0,
                0.0,
                0.0,
                0.0,
            );
        }
    }

    fn update_projectiles(&mut self, dt: f32) {
        #[derive(Clone)]
        struct Impact {
            owner: PlayerId,
            kind: TowerKind,
            target_arena: PlayerId,
            target_id: u32,
            x: f32,
            y: f32,
            damage: f32,
            splash_radius: f32,
            slow_factor: f32,
            slow_duration: f32,
            armor_pierce: bool,
            poison_dps: f32,
            armor_shred: f32,
        }

        let mut impacts = Vec::new();
        let mut remaining = Vec::with_capacity(self.projectiles.len());

        for mut p in self.projectiles.drain(..) {
            if let Some(u) = self.units.iter().find(|u| u.id == p.target_id && u.hp > 0.0) {
                p.last_tx = u.x;
                p.last_ty = u.y;
            }
            let dx = p.last_tx - p.x;
            let dy = p.last_ty - p.y;
            let dist = (dx * dx + dy * dy).sqrt();
            let step_dist = p.speed * dt;
            if dist <= step_dist + 0.16 {
                impacts.push(Impact {
                    owner: p.owner,
                    kind: p.kind,
                    target_arena: p.target_arena,
                    target_id: p.target_id,
                    x: p.last_tx,
                    y: p.last_ty,
                    damage: p.damage,
                    splash_radius: p.splash_radius,
                    slow_factor: p.slow_factor,
                    slow_duration: p.slow_duration,
                    armor_pierce: p.armor_pierce,
                    poison_dps: p.poison_dps,
                    armor_shred: p.armor_shred,
                });
            } else if dist > f32::EPSILON {
                p.x += (dx / dist) * step_dist;
                p.y += (dy / dist) * step_dist;
                remaining.push(p);
            }
        }
        self.projectiles = remaining;

        for imp in impacts {
            if imp.splash_radius > 0.0 {
                let eff_kind = if imp.poison_dps > 0.0 {
                    EffectKind::AcidPool {
                        x: imp.x,
                        y: imp.y,
                        radius: imp.splash_radius,
                        arena: imp.target_arena,
                    }
                } else if imp.slow_factor > 0.0 {
                    EffectKind::FrostRing {
                        x: imp.x,
                        y: imp.y,
                        radius: imp.splash_radius,
                        arena: imp.target_arena,
                    }
                } else {
                    EffectKind::Explosion {
                        x: imp.x,
                        y: imp.y,
                        radius: imp.splash_radius,
                        arena: imp.target_arena,
                    }
                };
                self.effects.push(VisualEffect {
                    kind: eff_kind,
                    color_idx: imp.kind.index() as u8,
                    ttl: 0.28,
                    max_ttl: 0.28,
                });

                let mode = self.config.mode;
                let r_sq = imp.splash_radius * imp.splash_radius;
                let victim_ids: Vec<u32> = self
                    .units
                    .iter()
                    .filter(|u| Self::tower_can_shoot(mode, imp.owner, u.target_player) && u.hp > 0.0)
                    .filter(|u| {
                        let dx = u.x - imp.x;
                        let dy = u.y - imp.y;
                        dx * dx + dy * dy <= r_sq
                    })
                    .map(|u| u.id)
                    .collect();

                for vid in victim_ids {
                    self.apply_damage_to_unit(
                        imp.owner,
                        None,
                        vid,
                        imp.damage,
                        imp.armor_pierce,
                        imp.slow_factor,
                        imp.slow_duration,
                        imp.poison_dps,
                        imp.armor_shred,
                    );
                }
            } else {
                self.apply_damage_to_unit(
                    imp.owner,
                    None,
                    imp.target_id,
                    imp.damage,
                    imp.armor_pierce,
                    imp.slow_factor,
                    imp.slow_duration,
                    imp.poison_dps,
                    imp.armor_shred,
                );
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn apply_damage_to_unit(
        &mut self,
        owner: PlayerId,
        tower_id: Option<u32>,
        unit_id: u32,
        raw_damage: f32,
        armor_pierce: bool,
        slow_factor: f32,
        slow_duration: f32,
        poison_dps: f32,
        armor_shred: f32,
    ) {
        let Some(pos) = self.units.iter().position(|u| u.id == unit_id && u.hp > 0.0) else {
            return;
        };
        if armor_shred > self.units[pos].armor_shred {
            self.units[pos].armor_shred = armor_shred.clamp(0.0, 0.50);
        }
        let (pierce_pct, bounty_mult, boss_mult, double_gold_ch) = self
            .players
            .get(owner.index())
            .map_or((0.0, 1.0, 1.0, 0.0), |p| {
                (
                    p.armor_pierce_pct(),
                    p.bounty_mult(),
                    p.boss_damage_mult(),
                    p.double_gold_chance(),
                )
            });
        let boss_scale = if matches!(self.units[pos].kind, UnitKind::Boss | UnitKind::Overlord) {
            boss_mult
        } else {
            1.0
        };
        let eff_armor = self.units[pos].armor
            * (1.0 - self.units[pos].armor_shred).clamp(0.5, 1.0)
            * (1.0 - pierce_pct);
        let scaled_raw = raw_damage * boss_scale;
        let eff_dmg = if armor_pierce {
            scaled_raw
        } else {
            (scaled_raw - eff_armor).max(scaled_raw * 0.25)
        };
        self.units[pos].hp -= eff_dmg;
        self.units[pos].hit_flash = 0.09;
        if slow_factor > 0.0 && slow_duration > 0.0 {
            if slow_factor >= self.units[pos].slow_factor {
                self.units[pos].slow_factor = slow_factor;
            }
            self.units[pos].slow_timer = self.units[pos].slow_timer.max(slow_duration);
        }
        if poison_dps > 0.0 {
            if poison_dps >= self.units[pos].poison_dps {
                self.units[pos].poison_dps = poison_dps;
            }
            self.units[pos].poison_timer = self.units[pos].poison_timer.max(4.0);
        }
        self.players[owner.index()].total_damage_dealt += eff_dmg.round() as i64;

        if self.units[pos].hp <= 0.0 {
            let dead = self.units.remove(pos);
            let mut reward = ((dead.kill_reward as f32) * bounty_mult).round() as i64;
            let x2_hash = ((self.tick.wrapping_mul(2862933555777941757)
                ^ (dead.id as u64).wrapping_mul(3037000493))
                >> 16)
                % 1000;
            let doubled = double_gold_ch > 0.0 && (x2_hash as f32 / 1000.0) < double_gold_ch;
            if doubled {
                reward *= 2;
            }
            self.players[owner.index()].gold += reward;
            self.players[owner.index()].enemies_killed += 1;
            if let Some(tid) = tower_id {
                if let Some(t) = self.towers.iter_mut().find(|t| t.id == tid) {
                    t.kills += 1;
                }
            }
            let reward_txt = format_compact_tight(reward as f64);
            self.floating_texts.push(FloatingText {
                arena: owner,
                x: dead.x,
                y: dead.y - 0.25,
                text: if doubled {
                    format!("+{} x2!", reward_txt)
                } else {
                    format!("+{}", reward_txt)
                },
                kind: FloatingKind::Gold,
                ttl: 0.7,
            });
        }
    }

    fn update_effects(&mut self, dt: f32) {
        for e in &mut self.effects {
            e.ttl -= dt;
        }
        self.effects.retain(|e| e.ttl > 0.0);

        for ft in &mut self.floating_texts {
            ft.ttl -= dt;
            ft.y -= 0.55 * dt;
        }
        self.floating_texts.retain(|ft| ft.ttl > 0.0);
    }

    fn check_winner(&mut self) {
        if self.config.mode == GameMode::TugOfWar {
            let left_hp = self
                .players
                .iter()
                .filter(|p| p.id.tug_side() == 0 && !p.eliminated)
                .map(|p| p.hp)
                .max()
                .unwrap_or(0);
            let right_hp = self
                .players
                .iter()
                .filter(|p| p.id.tug_side() == 1 && !p.eliminated)
                .map(|p| p.hp)
                .max()
                .unwrap_or(0);
            if left_hp <= 0 || right_hp <= 0 {
                for p in &mut self.players {
                    if p.hp <= 0 {
                        p.eliminated = true;
                    }
                }
                self.sync_paused_by();
                if left_hp <= 0 && right_hp <= 0 {
                    self.winner = Some(PlayerId::P1);
                } else if left_hp <= 0 {
                    self.winner = self
                        .players
                        .iter()
                        .find(|p| p.id.tug_side() == 1 && !p.eliminated)
                        .map(|p| p.id)
                        .or(Some(PlayerId::P2));
                } else {
                    self.winner = self
                        .players
                        .iter()
                        .find(|p| p.id.tug_side() == 0 && !p.eliminated)
                        .map(|p| p.id)
                        .or(Some(PlayerId::P1));
                }
            } else if let Some(limit_secs) = self.config.time_limit.seconds() {
                if self.elapsed >= limit_secs {
                    let left_max = self
                        .players
                        .iter()
                        .filter(|p| p.id.tug_side() == 0)
                        .map(|p| p.max_hp)
                        .max()
                        .unwrap_or(1)
                        .max(1);
                    let right_max = self
                        .players
                        .iter()
                        .filter(|p| p.id.tug_side() == 1)
                        .map(|p| p.max_hp)
                        .max()
                        .unwrap_or(1)
                        .max(1);
                    let left_dmg: i64 = self
                        .players
                        .iter()
                        .filter(|p| p.id.tug_side() == 0)
                        .map(|p| p.total_damage_dealt)
                        .sum();
                    let right_dmg: i64 = self
                        .players
                        .iter()
                        .filter(|p| p.id.tug_side() == 1)
                        .map(|p| p.total_damage_dealt)
                        .sum();
                    let left_kills: u32 = self
                        .players
                        .iter()
                        .filter(|p| p.id.tug_side() == 0)
                        .map(|p| p.enemies_killed)
                        .sum();
                    let right_kills: u32 = self
                        .players
                        .iter()
                        .filter(|p| p.id.tug_side() == 1)
                        .map(|p| p.enemies_killed)
                        .sum();
                    let lhs = (left_hp as i128) * (right_max as i128);
                    let rhs = (right_hp as i128) * (left_max as i128);
                    let win_side = match lhs.cmp(&rhs) {
                        std::cmp::Ordering::Greater => 0,
                        std::cmp::Ordering::Less => 1,
                        std::cmp::Ordering::Equal => {
                            if (left_hp, left_dmg, left_kills) >= (right_hp, right_dmg, right_kills) {
                                0
                            } else {
                                1
                            }
                        }
                    };
                    self.winner = self
                        .players
                        .iter()
                        .find(|p| p.id.tug_side() == win_side && !p.eliminated)
                        .map(|p| p.id)
                        .or(Some(if win_side == 0 { PlayerId::P1 } else { PlayerId::P2 }));
                    self.sync_paused_by();
                }
            }
            return;
        }

        if self.config.mode == GameMode::CoopVsAi {
            let shared_hp = self.players.first().map_or(0, |p| p.hp);
            if shared_hp <= 0 {
                for p in &mut self.players {
                    p.hp = 0;
                    p.eliminated = true;
                }
                self.sync_paused_by();
                // Convention: winner = Some(P1) with all players eliminated => Shared Co-op Defeat
                self.winner = Some(PlayerId::P1);
            } else if self.wave >= GameMode::COOP_MAX_WAVES
                && self.units.is_empty()
                && self.pending_spawns.is_empty()
            {
                // Survived all 20 Co-op waves => Shared Co-op Victory!
                self.winner = Some(PlayerId::P1);
            } else if let Some(limit_secs) = self.config.time_limit.seconds() {
                if self.elapsed >= limit_secs {
                    for p in &mut self.players {
                        p.eliminated = true;
                    }
                    self.sync_paused_by();
                    self.winner = Some(PlayerId::P1);
                }
            }
            return;
        }

        // Eliminate any player whose HP dropped to 0
        let mut newly_eliminated = Vec::new();
        for p in &mut self.players {
            if !p.eliminated && p.hp <= 0 {
                p.eliminated = true;
                newly_eliminated.push(p.id);
            }
        }
        if !newly_eliminated.is_empty() {
            self.units
                .retain(|u| !newly_eliminated.contains(&u.target_player));
            self.pending_spawns
                .retain(|sp| !newly_eliminated.contains(&sp.target_player));
            self.sync_paused_by();
        }

        let alive: Vec<PlayerId> = self
            .players
            .iter()
            .filter(|p| !p.eliminated)
            .map(|p| p.id)
            .collect();
        if self.players.len() == 1 {
            if alive.is_empty() {
                self.winner = Some(PlayerId::P1);
            } else if let Some(limit_secs) = self.config.time_limit.seconds() {
                if self.elapsed >= limit_secs {
                    self.winner = Some(PlayerId::P1);
                }
            }
        } else if alive.len() == 1 {
            self.winner = Some(alive[0]);
        } else if alive.is_empty() {
            // Sudden tiebreak among newly eliminated by kills
            let best = newly_eliminated
                .into_iter()
                .max_by_key(|pid| self.players[pid.index()].enemies_killed)
                .unwrap_or(PlayerId::P1);
            self.winner = Some(best);
        } else if let Some(limit_secs) = self.config.time_limit.seconds() {
            if self.elapsed >= limit_secs {
                let best = alive
                    .into_iter()
                    .max_by_key(|pid| {
                        let p = &self.players[pid.index()];
                        let ratio = ((p.hp as f64 / p.max_hp.max(1) as f64) * 10_000.0).round() as i64;
                        (ratio, p.hp, p.total_damage_dealt, p.enemies_killed)
                    })
                    .unwrap_or(PlayerId::P1);
                self.winner = Some(best);
                self.sync_paused_by();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{MatchTimeLimit, MAX_FARMS_PER_PLAYER};
    use crate::map::{bot_candidate_spots, check_free_placement, check_free_placement_with_farms};
    use crate::model::MapLayout;
    use crate::theme::VisualTheme;

    fn mk_cfg(mode: GameMode) -> MatchConfig {
        MatchConfig {
            mode,
            theme: VisualTheme::SciFi,
            layout: MapLayout::Snake,
            biome: crate::model::BiomeKind::Plains,
            player_names: vec!["P1".to_string(), "P2".to_string()],
            starting_gold: 300,
            starting_hp: 20,
            time_limit: MatchTimeLimit::None,
            player_skins: Vec::new(),
        }
    }

    #[test]
    fn solo_survival_continues_until_base_is_destroyed() {
        let mut cfg = mk_cfg(GameMode::RaceSurvival);
        cfg.player_names.truncate(1);
        let mut sim = GameSim::new(cfg);
        assert_eq!(sim.players.len(), 1);
        for _ in 0..600 {
            sim.step(1.0 / 60.0);
        }
        assert!(sim.wave >= 1);
        assert_eq!(sim.winner, None);
        sim.players[0].hp = 0;
        sim.step(1.0 / 60.0);
        assert!(sim.players[0].eliminated);
        assert_eq!(sim.winner, Some(PlayerId::P1));
        let elapsed = sim.elapsed;
        sim.step(1.0 / 60.0);
        assert_eq!(sim.elapsed, elapsed);
    }

    #[test]
    fn test_build_upgrade_sell_tower() {
        let mut sim = GameSim::new(mk_cfg(GameMode::PvpSend));
        // On road (2.5, 2.0) must fail
        assert!(sim
            .apply_action(
                PlayerId::P1,
                PlayerAction::BuildTower {
                    x: 2.5,
                    y: 2.0,
                    kind: TowerKind::Rapid
                }
            )
            .is_err());
        // Valid free spot (3.4, 3.6) must succeed
        assert!(sim
            .apply_action(
                PlayerId::P1,
                PlayerAction::BuildTower {
                    x: 3.4,
                    y: 3.6,
                    kind: TowerKind::Rapid
                }
            )
            .is_ok());
        // Overlapping another tower (3.6, 3.7) must fail
        assert!(sim
            .apply_action(
                PlayerId::P1,
                PlayerAction::BuildTower {
                    x: 3.6,
                    y: 3.7,
                    kind: TowerKind::Rapid
                }
            )
            .is_err());
        // Locked towers cannot be built at tier 0
        assert!(sim
            .apply_action(
                PlayerId::P1,
                PlayerAction::BuildTower {
                    x: 4.5,
                    y: 3.6,
                    kind: TowerKind::Slow,
                }
            )
            .is_err());

        assert_eq!(sim.towers.len(), 1);
        let tid = sim.towers[0].id;
        let gold_after_build = sim.players[0].gold;
        assert_eq!(gold_after_build, 240);

        // Cannot upgrade beyond Lv1 before Research Tier 1
        assert!(sim
            .apply_action(PlayerId::P1, PlayerAction::UpgradeTower { tower_id: tid })
            .is_err());

        // Unlock Research Tier 1 (95g) -> unlocks Lv2 + Slow + +3 income
        assert!(sim
            .apply_action(PlayerId::P1, PlayerAction::UnlockTech(1))
            .is_ok());
        assert_eq!(sim.players[0].research_tier, 1);
        assert!(sim.players[0].has_tech(1));
        assert_eq!(sim.players[0].gold, 240 - 95);

        assert!(sim
            .apply_action(PlayerId::P1, PlayerAction::UpgradeTower { tower_id: tid })
            .is_ok());
        assert_eq!(sim.towers[0].level, 2);
        assert_eq!(sim.players[0].gold, 240 - 95 - 80);

        assert!(sim
            .apply_action(PlayerId::P1, PlayerAction::SellTower { tower_id: tid })
            .is_ok());
        assert_eq!(sim.towers.len(), 0);
        // 70% of (60 + 80 = 140) = 98
        assert_eq!(sim.players[0].gold, 240 - 95 - 80 + 98);
    }

    #[test]
    fn tower_limit_is_per_player_and_selling_frees_a_slot() {
        for mode in [GameMode::PvpSend, GameMode::RaceSurvival, GameMode::TugOfWar, GameMode::ChaosRandom] {
            let mut sim = GameSim::new(mk_cfg(mode));
            sim.players[0].gold = 1_000_000;
            sim.players[1].gold = 1_000_000;
            let mut unused = None;
            for y in 1..10 {
                for x in 1..18 {
                    let action = PlayerAction::BuildTower { x: x as f32, y: y as f32, kind: TowerKind::Rapid };
                    if sim.towers.iter().filter(|t| t.owner == PlayerId::P1).count() < MAX_TOWERS_PER_PLAYER {
                        let _ = sim.apply_action(PlayerId::P1, action);
                    } else if check_free_placement(mode, sim.config.layout, PlayerId::P1, x as f32, y as f32, &sim.towers).is_ok() {
                        unused = Some((x as f32, y as f32));
                        break;
                    }
                }
                if unused.is_some() { break; }
            }
            assert_eq!(sim.towers.iter().filter(|t| t.owner == PlayerId::P1).count(), 20, "{mode:?}");
            let (x, y) = unused.expect("a valid extra spot");
            let build = || PlayerAction::BuildTower { x, y, kind: TowerKind::Rapid };
            assert_eq!(sim.apply_action(PlayerId::P1, build()), Err("Лимит: 20 башен на игрока"));
            let opponent_spots = bot_candidate_spots(mode, sim.config.layout, PlayerId::P2);
            assert!(opponent_spots.iter().any(|&(x, y)| sim.apply_action(PlayerId::P2, PlayerAction::BuildTower { x, y, kind: TowerKind::Rapid }).is_ok()));
            let id = sim.towers.iter().find(|t| t.owner == PlayerId::P1).unwrap().id;
            sim.apply_action(PlayerId::P1, PlayerAction::SellTower { tower_id: id }).unwrap();
            assert!(sim.apply_action(PlayerId::P1, build()).is_ok());
        }
    }

    #[test]
    fn configured_base_health_applies_in_all_modes() {
        for mode in [GameMode::PvpSend, GameMode::RaceSurvival, GameMode::TugOfWar, GameMode::ChaosRandom] {
            let mut cfg = mk_cfg(mode);
            cfg.starting_hp = 35;
            let sim = GameSim::new(cfg);
            let expected = if mode == GameMode::TugOfWar { 1750 } else { 35 };
            assert!(sim.players.iter().all(|p| p.hp == expected && p.max_hp == expected));
        }
    }

    #[test]
    fn test_pvp_send_spawns_on_opponent_without_income_exploit() {
        let mut sim = GameSim::new(mk_cfg(GameMode::PvpSend));
        let start_inc = sim.players[0].income;
        let start_gold = sim.players[0].gold;
        let cost = UnitKind::Swarm.dynamic_send_cost(1);
        assert!(sim
            .apply_action(
                PlayerId::P1,
                PlayerAction::SendUnit {
                    kind: UnitKind::Swarm,
                    target: None,
                    lane: 0
                }
            )
            .is_ok());
        assert_eq!(
            sim.players[0].income, start_inc,
            "Sending enemies must NEVER increase passive income"
        );
        assert_eq!(sim.players[0].gold, start_gold - cost as i64);
        assert_eq!(sim.players[0].units_sent, 3);

        for _ in 0..60 {
            sim.step(1.0 / 60.0);
        }
        let p2_attackers: Vec<&EnemyUnit> = sim
            .units
            .iter()
            .filter(|u| u.target_player == PlayerId::P2)
            .collect();
        assert_eq!(p2_attackers.len(), 3);
        let total_bounty: i32 = p2_attackers.iter().map(|u| u.kill_reward).sum();
        assert!(
            total_bounty < cost / 2,
            "Kill bounty on sent units ({}) must stay strictly below send cost ({}) to prevent feeding",
            total_bounty,
            cost
        );
    }

    #[test]
    fn test_race_survival_early_wave_and_towers_kill() {
        let mut sim = GameSim::new(mk_cfg(GameMode::RaceSurvival));
        assert!(sim
            .apply_action(
                PlayerId::P1,
                PlayerAction::BuildTower {
                    x: 3.5,
                    y: 3.5,
                    kind: TowerKind::Rapid
                }
            )
            .is_ok());
        assert!(sim
            .apply_action(PlayerId::P1, PlayerAction::CallNextWave)
            .is_ok());
        assert_eq!(sim.wave, 1);
        for _ in 0..900 {
            sim.step(1.0 / 60.0);
        }
        assert!(sim.players[0].enemies_killed > 0);
    }

    #[test]
    fn test_tug_of_war_clash_and_citadel_damage() {
        let mut sim = GameSim::new(mk_cfg(GameMode::TugOfWar));
        assert!(sim
            .apply_action(
                PlayerId::P1,
                PlayerAction::SendUnit {
                    kind: UnitKind::Tank,
                    target: None,
                    lane: 0
                }
            )
            .is_ok());
        assert!(sim
            .apply_action(
                PlayerId::P2,
                PlayerAction::SendUnit {
                    kind: UnitKind::Scout,
                    target: None,
                    lane: 0
                }
            )
            .is_ok());
        // Step 12 seconds: units clash mid-lane, Tank survives and marches
        for _ in 0..720 {
            sim.step(1.0 / 60.0);
        }
        // Check match continues cleanly and damage/combat happened
        assert!(sim.players[0].enemies_killed > 0 || sim.players[1].enemies_killed > 0);
    }

    #[test]
    fn test_free_placement_territory_and_road_guards() {
        let mut sim = GameSim::new(mk_cfg(GameMode::TugOfWar));
        // P1 cannot build on P2's territory
        assert!(sim
            .apply_action(
                PlayerId::P1,
                PlayerAction::BuildTower {
                    x: 12.0,
                    y: 1.0,
                    kind: TowerKind::Rapid
                }
            )
            .is_err());
        // P2 cannot build on P1's territory
        assert!(sim
            .apply_action(
                PlayerId::P2,
                PlayerAction::BuildTower {
                    x: 5.0,
                    y: 1.0,
                    kind: TowerKind::Rapid
                }
            )
            .is_err());
        // P1 cannot build on Top Lane road (2.5, 3.2)
        assert!(sim
            .apply_action(
                PlayerId::P1,
                PlayerAction::BuildTower {
                    x: 2.5,
                    y: 3.2,
                    kind: TowerKind::Rapid
                }
            )
            .is_err());
        // P1 CAN build freely in the center island between lanes (7.0, 6.5)
        assert!(sim
            .apply_action(
                PlayerId::P1,
                PlayerAction::BuildTower {
                    x: 7.0,
                    y: 6.5,
                    kind: TowerKind::Rapid
                }
            )
            .is_ok());

        // Pause freezes time and blocks actions until resumed by owner
        sim.toggle_pause_for(PlayerId::P1).unwrap();
        assert_eq!(sim.paused_by.as_deref(), Some("P1"));
        assert_eq!(sim.paused_players, vec![PlayerId::P1]);
        let t_before = sim.elapsed;
        sim.step(0.5);
        assert_eq!(sim.elapsed, t_before);
        assert!(sim
            .apply_action(
                PlayerId::P1,
                PlayerAction::SendUnit {
                    kind: UnitKind::Scout,
                    target: None,
                    lane: 0
                }
            )
            .is_err());
        // P2 cannot resume P1's pause
        assert!(sim.set_pause_for(PlayerId::P2, false).is_err());
        assert!(sim.is_paused());
        sim.toggle_pause_for(PlayerId::P1).unwrap();
        assert!(sim.paused_by.is_none());
        sim.step(0.5);
        assert!(sim.elapsed > t_before);
    }

    #[test]
    fn test_multiplayer_pause_ownership_and_disconnect() {
        let mut sim = GameSim::new(mk_cfg(GameMode::PvpSend));
        sim.set_pause_for(PlayerId::P1, true).unwrap();
        assert!(sim.set_pause_for(PlayerId::P2, false).is_err());
        assert_eq!(sim.paused_players, vec![PlayerId::P1]);

        // Both pause -> each manages only their own pause lock
        sim.set_pause_for(PlayerId::P2, true).unwrap();
        assert_eq!(sim.paused_players, vec![PlayerId::P1, PlayerId::P2]);
        assert_eq!(sim.paused_by.as_deref(), Some("P1, P2"));

        // P1 unpauses -> stays paused on P2!
        sim.toggle_pause_for(PlayerId::P1).unwrap();
        assert!(sim.is_paused());
        assert_eq!(sim.paused_players, vec![PlayerId::P2]);
        assert_eq!(sim.paused_by.as_deref(), Some("P2"));

        // Sim remains frozen while P2 keeps pause
        let t = sim.elapsed;
        sim.step(0.5);
        assert_eq!(sim.elapsed, t);

        // If P2 disconnects/eliminates, clear_pause_for releases P2's lock
        sim.clear_pause_for(PlayerId::P2);
        assert!(!sim.is_paused());
        assert!(sim.paused_by.is_none());
        sim.step(0.5);
        assert!(sim.elapsed > t);
    }

    #[test]
    fn test_multiplayer_4_and_10_players() {
        let mut cfg = MatchConfig {
            mode: GameMode::PvpSend,
            theme: VisualTheme::SciFi,
            layout: MapLayout::Snake,
            biome: crate::model::BiomeKind::Plains,
            player_names: (1..=10).map(|i| format!("Игрок {}", i)).collect(),
            starting_gold: 300,
            starting_hp: 20,
            time_limit: MatchTimeLimit::None,
            player_skins: Vec::new(),
        };
        let mut sim = GameSim::new(cfg.clone());
        assert_eq!(sim.players.len(), 10);

        // P1 sends units explicitly to Player 5 (index 4)
        let p5 = PlayerId(4);
        assert!(sim
            .apply_action(
                PlayerId::P1,
                PlayerAction::SendUnit {
                    kind: UnitKind::Swarm,
                    target: Some(p5),
                    lane: 0
                }
            )
            .is_ok());
        for _ in 0..60 {
            sim.step(1.0 / 60.0);
        }
        assert_eq!(
            sim.units.iter().filter(|u| u.target_player == p5).count(),
            3
        );

        // Eliminate 8 players in a 10-player game, 2 remain alive -> game continues
        for i in 2..10 {
            sim.players[i].hp = 0;
        }
        sim.step(1.0 / 60.0);
        assert!(sim.winner.is_none());
        assert!(sim.players[2].eliminated);

        // Eliminate P2 -> P1 wins!
        sim.players[1].hp = 0;
        sim.step(1.0 / 60.0);
        assert_eq!(sim.winner, Some(PlayerId::P1));

        // Also check 4 players
        cfg.player_names = (1..=4).map(|i| format!("P{}", i)).collect();
        let sim4 = GameSim::new(cfg);
        assert_eq!(sim4.players.len(), 4);
    }

    #[test]
    fn test_wave_math_scaling_and_dynamic_economy() {
        use crate::model::{wave_armor_bonus, wave_hp_multiplier};

        let m1 = wave_hp_multiplier(1, false);
        let m10 = wave_hp_multiplier(10, false);
        let m50 = wave_hp_multiplier(50, false);
        let m100 = wave_hp_multiplier(100, false);
        assert!((m1 - 1.0).abs() < 0.001);
        assert!(m10 > 1.45, "Wave 10 should jump significantly: {}", m10);
        assert!(m50 > 12.0, "Wave 50 should reach >12x HP: {}", m50);
        assert!(
            m100 > 500.0,
            "Wave 100 must not be trivial HP (got {:.1}x)",
            m100
        );

        // Milestone 10th wave jumps faster than 9th wave
        let jump_9 = wave_hp_multiplier(9, false) / wave_hp_multiplier(8, false);
        let jump_10 = wave_hp_multiplier(10, false) / wave_hp_multiplier(9, false);
        assert!(jump_10 > jump_9);

        let ratio = |n| wave_hp_multiplier(n, false) / wave_hp_multiplier(n - 1, false);
        assert!((ratio(2) - 1.115).abs() < 0.001);
        assert!((ratio(5) - 1.115 * 1.16).abs() < 0.002);
        assert!((ratio(10) - 1.115 * 1.16 * 1.35).abs() < 0.002);
        assert!((wave_hp_multiplier(2, true) - 1.115 * 1.14).abs() < 0.001);
        assert!(wave_armor_bonus(50) > 10.0);

        // Tower cost rises as more towers are built & levels reach up to 5
        let c0 = TowerKind::Rapid.dynamic_build_cost(0, 1);
        let c10 = TowerKind::Rapid.dynamic_build_cost(10, 20);
        assert!(c10 > c0);
        assert!(TowerKind::Sniper.upgrade_cost(4).is_some());
        assert!(TowerKind::Sniper.upgrade_cost(5).is_none());
    }

    #[test]
    fn test_commander_abilities() {
        let mut sim = GameSim::new(MatchConfig {
            mode: GameMode::PvpSend,
            theme: VisualTheme::SciFi,
            layout: MapLayout::Snake,
            biome: crate::model::BiomeKind::Plains,
            player_names: vec!["P1".to_string(), "P2".to_string()],
            starting_gold: 600,
            starting_hp: 20,
            time_limit: MatchTimeLimit::None,
            player_skins: Vec::new(),
        });
        // Cannot use TowerOverdrive without towers
        assert!(sim
            .apply_action(PlayerId::P1, PlayerAction::UseAbility(AbilityKind::TowerOverdrive))
            .is_err());
        sim.apply_action(
            PlayerId::P1,
            PlayerAction::BuildTower {
                x: 3.5,
                y: 2.8,
                kind: TowerKind::Rapid,
            },
        )
        .unwrap();
        assert!(sim
            .apply_action(PlayerId::P1, PlayerAction::UseAbility(AbilityKind::TowerOverdrive))
            .is_ok());
        assert!(sim.players[0].overdrive_timer > 5.0);

        // Send a wave onto P1 so CryoStorm & OrbitalStrike have targets
        sim.apply_action(
            PlayerId::P2,
            PlayerAction::SendUnit {
                kind: UnitKind::Soldier,
                target: Some(PlayerId::P1),
                lane: 0,
            },
        )
        .unwrap();
        for _ in 0..45 {
            sim.step(1.0 / 60.0);
        }
        assert!(sim
            .apply_action(PlayerId::P1, PlayerAction::UseAbility(AbilityKind::CryoStorm))
            .is_ok());
        assert!(sim
            .apply_action(PlayerId::P1, PlayerAction::UseAbility(AbilityKind::OrbitalStrike))
            .is_ok());
    }

    #[test]
    fn test_chaos_random_mode() {
        let mut sim = GameSim::new(MatchConfig {
            mode: GameMode::ChaosRandom,
            theme: VisualTheme::SciFi,
            layout: MapLayout::Snake,
            biome: crate::model::BiomeKind::Plains,
            player_names: vec!["P1".to_string(), "P2".to_string(), "P3".to_string()],
            starting_gold: 160,
            starting_hp: 20,
            time_limit: MatchTimeLimit::None,
            player_skins: Vec::new(),
        });
        assert!(sim.players[0].gold >= 220);
        assert_eq!(sim.players[0].income, 30);

        let gold_before = sim.players[0].gold;
        sim.apply_action(
            PlayerId::P1,
            PlayerAction::BuildTower {
                x: 3.5,
                y: 2.8,
                kind: TowerKind::Rapid,
            },
        )
        .unwrap();
        assert_eq!(gold_before - sim.players[0].gold, 45);
        assert_eq!(sim.towers.len(), 1);
        assert!((1..=3).contains(&sim.towers[0].level));

        sim.apply_action(
            PlayerId::P1,
            PlayerAction::UseAbility(AbilityKind::TowerOverdrive),
        )
        .unwrap();
        assert!(
            sim.players[0].ability_cd[0] < AbilityKind::TowerOverdrive.cooldown() * 0.70,
            "ChaosRandom must grant 35% faster ability recharge"
        );

        sim.apply_action(
            PlayerId::P1,
            PlayerAction::SendUnit {
                kind: UnitKind::Scout,
                target: Some(PlayerId(2)),
                lane: 0,
            },
        )
        .unwrap();

        sim.trigger_next_wave();
        let ev1 = sim.chaos_event;
        assert_ne!(ev1, ChaosEvent::None);
        assert_eq!(sim.snapshot().chaos_event, ev1);

        sim.trigger_next_wave();
        let ev2 = sim.chaos_event;
        assert_ne!(ev2, ChaosEvent::None);
        assert_ne!(ev1, ev2, "Adjacent waves should not repeat the same ChaosEvent");

        // Explicitly exercise GoldenRain, TurretFrenzy, and FreeUpgrade effects
        sim.chaos_event = ChaosEvent::TurboGold;
        let g0 = sim.players[0].gold;
        sim.chaos_event = ChaosEvent::GoldenRain;
        sim.step(1.0 / 60.0);
        assert!(sim.players[0].gold >= g0);

        sim.players[0].overdrive_timer = 0.0;
        sim.chaos_event = ChaosEvent::TurretFrenzy;
        sim.queue_mirror_wave(true);
        sim.process_spawns(0.0);
        // Triggering wave cycles cleanly across multiple waves
        for _ in 0..8 {
            sim.trigger_next_wave();
        }
        assert!(sim.wave >= 10);
    }

    #[test]
    fn test_layouts_drops_and_base_upgrades() {
        for layout in MapLayout::ALL {
            let spots = bot_candidate_spots(GameMode::PvpSend, layout, PlayerId::P1);
            assert!(
                spots.len() >= 18,
                "Layout {:?} must have plenty of valid spots (got {})",
                layout,
                spots.len()
            );
        }

        let mut sim = GameSim::new(MatchConfig {
            mode: GameMode::RaceSurvival,
            theme: VisualTheme::Fantasy,
            layout: MapLayout::Spiral,
            biome: crate::model::BiomeKind::Plains,
            player_names: vec!["P1".to_string(), "P2".to_string()],
            starting_gold: 500,
            starting_hp: 20,
            time_limit: MatchTimeLimit::None,
            player_skins: Vec::new(),
        });
        assert_eq!(sim.snapshot().layout, MapLayout::Spiral);

        // UpgradeEconomy increases income by +ECON_UPGRADE_GAIN
        let inc0 = sim.players[0].income;
        sim.apply_action(PlayerId::P1, PlayerAction::UpgradeEconomy)
            .unwrap();
        assert_eq!(sim.players[0].income, inc0 + ECON_UPGRADE_GAIN as i64);
        assert_eq!(sim.players[0].econ_level, 1);

        // RepairBase grants +2 HP (including shield up to max_hp + 5) and triggers cooldown
        sim.players[0].hp = 17;
        sim.apply_action(PlayerId::P1, PlayerAction::RepairBase)
            .unwrap();
        assert_eq!(sim.players[0].hp, 19);
        assert!(sim.players[0].repair_cd > 10.0);
        assert!(sim.apply_action(PlayerId::P1, PlayerAction::RepairBase).is_err());

        // Trigger wave 1 and step to spawn supply drops, then collect one
        sim.trigger_next_wave();
        sim.drop_spawn_timer = 0.05;
        for _ in 0..10 {
            sim.step(1.0 / 60.0);
        }
        let drop_id = sim
            .supply_drops
            .iter()
            .find(|d| d.arena == PlayerId::P1)
            .expect("SupplyDrop should spawn for living player")
            .id;
        assert!(sim
            .apply_action(PlayerId::P1, PlayerAction::CollectDrop { drop_id })
            .is_ok());
        assert!(!sim.supply_drops.iter().any(|d| d.id == drop_id));
    }

    #[test]
    fn test_research_tree_tesla_venom_and_new_enemies() {
        let mut sim = GameSim::new(MatchConfig {
            mode: GameMode::PvpSend,
            theme: VisualTheme::SciFi,
            layout: MapLayout::Snake,
            biome: crate::model::BiomeKind::Plains,
            player_names: vec!["P1".to_string(), "P2".to_string()],
            starting_gold: 4000,
            starting_hp: 20,
            time_limit: MatchTimeLimit::None,
            player_skins: Vec::new(),
        });
        // Non-linear branching check: cannot skip to Ballistics (4) or Doctrine (6) before Cryo (1)
        assert!(sim.apply_action(PlayerId::P1, PlayerAction::UnlockTech(4)).is_err());
        assert!(sim.apply_action(PlayerId::P1, PlayerAction::UnlockTech(6)).is_err());
        // Unlock Cryo (1), then go Bottom Branch Ballistics (4) -> Venom (5) before Top Branch!
        sim.apply_action(PlayerId::P1, PlayerAction::UnlockTech(1)).unwrap();
        sim.apply_action(PlayerId::P1, PlayerAction::UnlockTech(4)).unwrap();
        sim.apply_action(PlayerId::P1, PlayerAction::UnlockTech(5)).unwrap();
        // Doctrine (6) still requires Tesla (3) from Top Branch!
        assert!(sim.apply_action(PlayerId::P1, PlayerAction::UnlockTech(6)).is_err());
        sim.apply_action(PlayerId::P1, PlayerAction::UnlockTech(2)).unwrap();
        sim.apply_action(PlayerId::P1, PlayerAction::UnlockTech(3)).unwrap();
        sim.apply_action(PlayerId::P1, PlayerAction::UnlockTech(6)).unwrap();
        assert_eq!(sim.players[0].research_tier, 6);
        assert!(sim
            .apply_action(PlayerId::P1, PlayerAction::UnlockResearch)
            .is_err());
        // Orange Damage Bonus sub-upgrades (+10% -> +20% -> +30%)
        sim.apply_action(PlayerId::P1, PlayerAction::UpgradeTechBonus(3)).unwrap();
        sim.apply_action(PlayerId::P1, PlayerAction::UpgradeTechBonus(3)).unwrap();
        assert_eq!(sim.players[0].bonus_level(3), 2);
        assert!(sim.players[0].effective_tower_damage_mult(TowerKind::Tesla) > 1.47);

        // Build Tesla & Venom towers now that both branches are unlocked
        sim.apply_action(
            PlayerId::P1,
            PlayerAction::BuildTower {
                x: 3.4,
                y: 3.6,
                kind: TowerKind::Tesla,
            },
        )
        .unwrap();
        sim.apply_action(
            PlayerId::P1,
            PlayerAction::BuildTower {
                x: 5.5,
                y: 3.6,
                kind: TowerKind::Venom,
            },
        )
        .unwrap();

        // P2 sends Runner, Healer, Specter onto P1
        for k in [UnitKind::Runner, UnitKind::Healer, UnitKind::Specter] {
            sim.apply_action(
                PlayerId::P2,
                PlayerAction::SendUnit {
                    kind: k,
                    target: Some(PlayerId::P1),
                    lane: 0,
                },
            )
            .unwrap();
        }
        for _ in 0..360 {
            sim.step(1.0 / 60.0);
        }
        assert!(sim.players[0].total_damage_dealt > 0);
    }

    #[test]
    fn test_farm_building_levels_income_and_placement() {
        let mut sim = GameSim::new(mk_cfg(GameMode::PvpSend));
        sim.players[0].gold = 10_000;
        assert_eq!(Farm::build_cost(), 200);
        assert_eq!(Farm::upgrade_cost(1), Some(500));
        assert_eq!(Farm::upgrade_cost(2), Some(750));
        assert_eq!(Farm::upgrade_cost(3), Some(1250));
        assert_eq!(Farm::upgrade_cost(4), Some(2000));
        assert_eq!(Farm::upgrade_cost(5), None);
        assert_eq!(Farm::base_income(1), 100);

        // Build Farm at valid non-road spot (3.5, 3.5)
        let g0 = sim.players[0].gold;
        sim.apply_action(PlayerId::P1, PlayerAction::BuildFarm { x: 3.5, y: 3.5 }).unwrap();
        assert_eq!(sim.players[0].gold, g0 - 200);
        assert_eq!(sim.farms.len(), 1);
        let fid = sim.farms[0].id;

        // Tower cannot overlap Farm, nor another Farm overlap Farm
        assert!(sim
            .apply_action(PlayerId::P1, PlayerAction::BuildTower { x: 3.6, y: 3.6, kind: TowerKind::Rapid })
            .is_err());
        assert!(sim
            .apply_action(PlayerId::P1, PlayerAction::BuildFarm { x: 3.7, y: 3.5 })
            .is_err());

        // Step 12s -> Lv I Farm harvests exactly +100 gold!
        sim.income_timer = 99.0; // isolate Farm payout cleanly from Citadel passive tick
        sim.wave_timer = 99.0;
        let g_before_harvest = sim.players[0].gold;
        for _ in 0..(12 * 60 + 2) {
            sim.step(1.0 / 60.0);
        }
        assert_eq!(sim.players[0].gold, g_before_harvest + 100);
        assert_eq!(sim.farms[0].total_generated, 100);

        // Upgrade Lv I -> II -> III -> IV -> V with exact spec costs
        for (expected_lv, expected_cost) in [(2, 500), (3, 750), (4, 1250), (5, 2000)] {
            let gb = sim.players[0].gold;
            sim.apply_action(PlayerId::P1, PlayerAction::UpgradeFarm { farm_id: fid }).unwrap();
            assert_eq!(sim.players[0].gold, gb - expected_cost);
            assert_eq!(sim.farms[0].level, expected_lv);
        }
        assert!(sim.apply_action(PlayerId::P1, PlayerAction::UpgradeFarm { farm_id: fid }).is_err());

        // Cap enforcement at MAX_FARMS_PER_PLAYER = 6
        let candidates = bot_candidate_spots(GameMode::PvpSend, MapLayout::Snake, PlayerId::P1);
        let mut built = 1;
        let mut extra_unused = None;
        for (fx, fy) in candidates {
            if built < MAX_FARMS_PER_PLAYER {
                if sim.apply_action(PlayerId::P1, PlayerAction::BuildFarm { x: fx, y: fy }).is_ok() {
                    built += 1;
                }
            } else if check_free_placement_with_farms(
                GameMode::PvpSend,
                MapLayout::Snake,
                PlayerId::P1,
                fx,
                fy,
                &sim.towers,
                &sim.farms,
            )
            .is_ok()
            {
                extra_unused = Some((fx, fy));
                break;
            }
        }
        assert_eq!(sim.farms.len(), MAX_FARMS_PER_PLAYER);
        let (ex, ey) = extra_unused.expect("should find 7th valid spot to verify Farm cap");
        assert!(sim.apply_action(PlayerId::P1, PlayerAction::BuildFarm { x: ex, y: ey }).is_err());

        // Sell frees Farm slot & refunds 70% of total invested (4700 * 70% = 3290)
        let gs = sim.players[0].gold;
        sim.apply_action(PlayerId::P1, PlayerAction::SellFarm { farm_id: fid }).unwrap();
        assert_eq!(sim.farms.len(), MAX_FARMS_PER_PLAYER - 1);
        assert_eq!(sim.players[0].gold, gs + (4700 * 70) / 100);
    }

    #[test]
    fn test_triumvirate_strictly_3_independent_players_and_symmetric_routes() {
        let mut cfg = mk_cfg(GameMode::Triumvirate);
        cfg.player_names = vec![
            "P1".to_string(),
            "P2".to_string(),
            "P3".to_string(),
            "Extra4".to_string(),
        ];
        let mut sim = GameSim::new(cfg);
        assert_eq!(sim.players.len(), 3, "Triumvirate must strictly clamp to 3 players");
        assert!(sim.config.mode.is_shared_board());

        // Equal starting resources and shared 3-sector battlefield coordinates
        assert_eq!(sim.players[0].gold, sim.players[1].gold);
        assert_eq!(sim.players[1].gold, sim.players[2].gold);
        let c1 = tri_citadel_pos(PlayerId::P1);
        let c2 = tri_citadel_pos(PlayerId::P2);
        let c3 = tri_citadel_pos(PlayerId::P3);
        assert_ne!(c1, c2);
        assert_ne!(c2, c3);
        assert!(path_total_length(&tri_spoke_waypoints(PlayerId::P1)) > 6.0);
        assert!(path_total_length(&tri_frontline_waypoints(PlayerId::P1, PlayerId(2))) > 8.0);

        // P1 can send explicitly to P3 along the shared frontline border road
        sim.apply_action(
            PlayerId::P1,
            PlayerAction::SendUnit {
                kind: UnitKind::Scout,
                target: Some(PlayerId(2)),
                lane: 0,
            },
        )
        .unwrap();
        for _ in 0..30 {
            sim.step(1.0 / 60.0);
        }
        assert_eq!(sim.units.iter().filter(|u| u.target_player == PlayerId(2)).count(), 1);

        // Last survivor wins
        sim.players[1].hp = 0;
        sim.step(1.0 / 60.0);
        assert!(sim.winner.is_none());
        sim.players[2].hp = 0;
        sim.step(1.0 / 60.0);
        assert_eq!(sim.winner, Some(PlayerId::P1));
    }

    #[test]
    fn test_overlord_boss_hp_curves_and_all_modes_bonuses() {
        // Verify Wave 10 = 10,000 HP, Wave 20 = 50,000 HP, Wave 30 = 250,000 HP Overlord
        let mut sim = GameSim::new(mk_cfg(GameMode::RaceSurvival));
        for p in &mut sim.players {
            p.hp = 50_000;
            p.max_hp = 50_000;
        }
        sim.wave = 9;
        sim.trigger_next_wave();
        assert_eq!(sim.wave, 10);
        for _ in 0..1100 {
            sim.step(1.0 / 60.0);
        }
        let ov10 = sim
            .units
            .iter()
            .find(|u| u.kind == UnitKind::Overlord)
            .expect("Wave 10 Overlord must spawn");
        assert!((ov10.max_hp - 10_000.0).abs() < 2.0, "got {}", ov10.max_hp);

        sim.units.clear();
        sim.pending_spawns.clear();
        for p in &mut sim.players {
            p.hp = 50_000;
        }
        sim.wave = 19;
        sim.trigger_next_wave();
        assert_eq!(sim.wave, 20);
        for _ in 0..1100 {
            sim.step(1.0 / 60.0);
        }
        let ov20 = sim
            .units
            .iter()
            .find(|u| u.kind == UnitKind::Overlord)
            .expect("Wave 20 Overlord must spawn");
        assert!((ov20.max_hp - 50_000.0).abs() < 2.0, "got {}", ov20.max_hp);

        sim.units.clear();
        sim.pending_spawns.clear();
        for p in &mut sim.players {
            p.hp = 50_000;
        }
        sim.wave = 29;
        sim.trigger_next_wave();
        assert_eq!(sim.wave, 30);
        for _ in 0..1100 {
            sim.step(1.0 / 60.0);
        }
        let ov30 = sim
            .units
            .iter()
            .find(|u| u.kind == UnitKind::Overlord)
            .expect("Wave 30 Overlord must spawn");
        assert!((ov30.max_hp - 250_000.0).abs() < 5.0, "got {}", ov30.max_hp);

        // ChaosRandom unlocks damage bonus upgrades immediately, TugOfWar allows team drops, Sandbox allows paused upgrades
        let mut chaos = GameSim::new(mk_cfg(GameMode::ChaosRandom));
        chaos.players[0].gold = 2000;
        chaos.apply_action(PlayerId::P1, PlayerAction::UpgradeTechBonus(1)).unwrap();
        assert_eq!(chaos.players[0].bonus_level(1), 1);

        let mut sb = GameSim::new(mk_cfg(GameMode::Sandbox));
        sb.set_pause_for(PlayerId::P1, true).unwrap();
        sb.apply_action(PlayerId::P1, PlayerAction::UpgradeTechBonus(2)).unwrap();
        assert_eq!(sb.players[0].bonus_level(2), 1);

        let mut tug = GameSim::new(mk_cfg(GameMode::TugOfWar));
        tug.supply_drops.push(SupplyDrop {
            id: 999,
            arena: PlayerId(2), // same tug_side (0) as P1!
            kind: DropKind::GoldChest,
            x: 5.0,
            y: 4.0,
            ttl: 10.0,
            max_ttl: 10.0,
        });
        tug.apply_action(PlayerId::P1, PlayerAction::CollectDrop { drop_id: 999 }).unwrap();
        assert!(tug.supply_drops.is_empty());
    }

    #[test]
    fn test_coop_dynamic_maps_scaling_and_gold_transfer() {
        use crate::map::coop_dimensions;

        assert_eq!(coop_dimensions(2), (16, 10));
        assert_eq!(coop_dimensions(3), (18, 13));
        assert_eq!(coop_dimensions(4), (20, 16));
        assert_eq!(coop_dimensions(5), (22, 19));

        // 5-player Co-op expands to 22x19 with 5 distinct AI assault lanes
        let mut cfg = mk_cfg(GameMode::CoopVsAi);
        cfg.player_names = (1..=5).map(|i| format!("Союзник {}", i)).collect();
        let mut sim5 = GameSim::new(cfg);
        assert_eq!(sim5.players.len(), 5);
        assert_eq!(coop_lane_count(sim5.players.len()), 5);

        // Teammates can share gold (TransferGold)
        let g1_before = sim5.players[0].gold;
        let g2_before = sim5.players[1].gold;
        sim5.apply_action(
            PlayerId::P1,
            PlayerAction::TransferGold {
                target: PlayerId::P2,
                amount: 50,
            },
        )
        .unwrap();
        assert_eq!(sim5.players[0].gold, g1_before - 50);
        assert_eq!(sim5.players[1].gold, g2_before + 50);

        // Cannot send hostile mobs against allies in Co-op
        assert!(sim5
            .apply_action(
                PlayerId::P1,
                PlayerAction::SendUnit {
                    kind: UnitKind::Scout,
                    target: Some(PlayerId::P2),
                    lane: 0
                }
            )
            .is_err());

        // Trigger wave 1 -> spawns simultaneously across all 5 dynamic lanes!
        sim5.trigger_next_wave();
        for _ in 0..240 {
            sim5.step(1.0 / 60.0);
        }
        let active_lanes: std::collections::HashSet<u8> = sim5.units.iter().map(|u| u.lane).collect();
        assert_eq!(active_lanes.len(), 5, "All 5 dynamic AI lanes should actively spawn units");

        // Verify wave 20 victory condition when cleared
        sim5.wave = GameMode::COOP_MAX_WAVES;
        sim5.units.clear();
        sim5.pending_spawns.clear();
        sim5.step(1.0 / 60.0);
        assert_eq!(sim5.winner, Some(PlayerId::P1));
        assert!(!sim5.players[0].eliminated);
    }

    #[test]
    fn test_ten_branch_tech_tree_timers_prereqs_and_effects() {
        let mut sim = GameSim::new(mk_cfg(GameMode::PvpSend));
        sim.players[0].gold = 8000;

        // 1. Prerequisite guards: cannot start Robotics or Special or Engineering before prereqs
        assert!(sim
            .apply_action(PlayerId::P1, PlayerAction::StartTechBranch(TechBranch::Engineering))
            .is_err());
        assert!(sim
            .apply_action(PlayerId::P1, PlayerAction::StartTechBranch(TechBranch::Robotics))
            .is_err());
        assert!(sim
            .apply_action(PlayerId::P1, PlayerAction::StartTechBranch(TechBranch::Special))
            .is_err());

        // Helper: start a branch and tick game simulation until timer completes
        let finish_branch = |sim: &mut GameSim, branch: TechBranch| {
            sim.apply_action(PlayerId::P1, PlayerAction::StartTechBranch(branch))
                .expect("branch should start");
            assert!(sim.players[0].active_tech.is_some());
            // Cannot queue second tech concurrently while study timer runs
            assert!(sim
                .apply_action(PlayerId::P1, PlayerAction::StartTechBranch(TechBranch::Military))
                .is_err());
            let mut guard = 0;
            while sim.players[0].active_tech.is_some() {
                sim.step(0.25);
                guard += 1;
                assert!(guard < 200, "tech timer must finish");
            }
        };

        // 2. Research core roots & verify real effects
        let base_hp = sim.players[0].max_hp;
        finish_branch(&mut sim, TechBranch::Defense);
        assert_eq!(sim.players[0].branch_level(TechBranch::Defense), 1);
        assert!(sim.players[0].max_hp > base_hp, "Defense must expand Citadel MaxHP");
        assert!(
            sim.players[0].is_tower_unlocked(TowerKind::Slow),
            "Defense Lv.1 must unlock Slow tower [2]"
        );

        let inc_before = sim.players[0].income;
        finish_branch(&mut sim, TechBranch::Economy);
        assert!(sim.players[0].income > inc_before, "Economy must raise passive income");
        assert!(sim.players[0].effective_farm_income(1) > Farm::base_income(1) as i64);

        let sent_mult_before = sim.players[0].sent_hp_mult();
        finish_branch(&mut sim, TechBranch::Military);
        assert!(sim.players[0].sent_hp_mult() > sent_mult_before);

        // 3. Engineering -> unlocks tower discount + sell refund > 70% + Recon prereq
        finish_branch(&mut sim, TechBranch::Engineering);
        assert!(sim.players[0].sell_refund_pct() > 70);
        assert!(sim.players[0].effective_tower_cost(100) < 100);

        // Energy (Lv1 + Lv2) -> unlocks Splash [3] & Tesla [4] & shorter CDs
        finish_branch(&mut sim, TechBranch::Energy);
        assert!(sim.players[0].is_tower_unlocked(TowerKind::Splash));
        finish_branch(&mut sim, TechBranch::Energy);
        assert!(sim.players[0].is_tower_unlocked(TowerKind::Tesla));
        assert!(sim.players[0].effective_cd_mult(GameMode::PvpSend) < 1.0);

        // Artillery -> Sniper [5], crit & larger splash
        finish_branch(&mut sim, TechBranch::Artillery);
        assert!(sim.players[0].is_tower_unlocked(TowerKind::Sniper));
        assert!(sim.players[0].crit_chance() > 0.0);
        assert!(sim.players[0].splash_radius_mult() > 1.0);

        // Recon -> bounty + armor pierce
        finish_branch(&mut sim, TechBranch::Recon);
        assert!(sim.players[0].bounty_mult() > 1.0);
        assert!(sim.players[0].armor_pierce_pct() > 0.0);

        // Robotics (prereqs Energy + Engineering) -> Venom [6] + Drone + faster study timer
        finish_branch(&mut sim, TechBranch::Robotics);
        assert!(sim.players[0].is_tower_unlocked(TowerKind::Venom));
        assert_eq!(sim.players[0].max_tower_level(), 5);

        // Aviation (prereqs Artillery + Recon) -> Airstrike + Orbital Strike boost
        finish_branch(&mut sim, TechBranch::Aviation);
        assert!(sim.players[0].aviation_strike_mult() > 1.0);

        // Special (prereqs Robotics + Aviation) -> Overcharge pulse + Global DPS & Income
        finish_branch(&mut sim, TechBranch::Special);
        assert!(sim.players[0].branch_level(TechBranch::Special) >= 1);

        // 4. Verify live Robotics Drone & Aviation Airstrike deal actual damage to incoming enemies
        sim.apply_action(
            PlayerId::P2,
            PlayerAction::SendUnit {
                kind: UnitKind::Boss,
                target: Some(PlayerId::P1),
                lane: 0,
            },
        )
        .unwrap();
        let dmg_before = sim.players[0].total_damage_dealt;
        for _ in 0..900 {
            sim.step(1.0 / 60.0);
        }
        assert!(
            sim.players[0].total_damage_dealt > dmg_before,
            "Robotics drone & Aviation airstrikes must deal real damage even with zero towers"
        );
    }

    #[test]
    fn test_superweapon_requires_gold_penalty_and_impact() {
        use crate::model::{SUPERWEAPON_LAUNCH_COST, SUPERWEAPON_UNLOCK_GOLD};
        assert_eq!(SUPERWEAPON_UNLOCK_GOLD, 300_000);
        assert_eq!(SUPERWEAPON_LAUNCH_COST, 300_000);
        let mut sim = GameSim::new(mk_cfg(GameMode::PvpSend));
        // Strictly blocked below 150,000 gold!
        sim.players[0].gold = SUPERWEAPON_UNLOCK_GOLD - 1;
        assert!(!sim.players[0].superweapon_unlocked());
        assert!(sim
            .apply_action(
                PlayerId::P1,
                PlayerAction::LaunchSuperweapon { target: Some(PlayerId::P2) }
            )
            .is_err());

        // Put units on P2's field & track P2 citadel HP before hitting 1,000,000 gold
        sim.players[0].gold = SUPERWEAPON_UNLOCK_GOLD;
        assert!(sim.players[0].superweapon_unlocked());
        let mult_normal = sim.players[0].passive_income_mult();

        sim.apply_action(
            PlayerId::P1,
            PlayerAction::SendUnit {
                kind: UnitKind::Boss,
                target: Some(PlayerId::P2),
                lane: 0,
            },
        )
        .unwrap();
        sim.players[0].gold = SUPERWEAPON_UNLOCK_GOLD;
        sim.step(0.35);
        let p2_hp_before = sim.players[1].hp;

        sim.apply_action(
            PlayerId::P1,
            PlayerAction::LaunchSuperweapon { target: Some(PlayerId::P2) },
        )
        .unwrap();

        // Heavy reserve drain (800,000), cooldown (90s), economic penalty (-60%), global warning windup
        assert_eq!(sim.players[0].gold, SUPERWEAPON_UNLOCK_GOLD - SUPERWEAPON_LAUNCH_COST);
        assert!(sim.players[0].superweapon_cd > 85.0);
        assert!(sim.players[0].econ_penalty_timer > 30.0);
        assert!(
            sim.players[0].passive_income_mult() < mult_normal * 0.5,
            "Post-launch penalty must sharply curb income"
        );
        assert_eq!(sim.active_superweapons.len(), 1);

        // Advance simulation through the 4.0s global warning windup until detonation
        for _ in 0..300 {
            sim.step(1.0 / 60.0);
        }
        assert!(sim.active_superweapons.is_empty());
        assert!(
            sim.players[1].hp < p2_hp_before,
            "Superweapon detonation must severely damage target Citadel"
        );
        assert!(sim.effects.iter().any(|e| matches!(e.kind, EffectKind::SuperweaponImpact { .. })));
    }

    #[test]
    fn test_sandbox_isolation_tools_and_scenario_roundtrip() {
        // 1. Non-Sandbox modes strictly reject Sandbox commands
        let mut pvp = GameSim::new(mk_cfg(GameMode::PvpSend));
        assert!(pvp
            .apply_action(PlayerId::P1, PlayerAction::Sandbox(SandboxCmd::UnlockAllTech))
            .is_err());

        // 2. Sandbox starts isolated (1 player, infinite gold, free instant tech/build)
        let mut sb_sim = GameSim::new(mk_cfg(GameMode::Sandbox));
        assert_eq!(sb_sim.players.len(), 1);
        assert_eq!(sb_sim.players[0].gold, 9_999_999);

        // Build tower for 0 gold and upgrade immediately to Lv 5
        let ok_spot = (5.0_f32, 3.8_f32);
        sb_sim
            .apply_action(
                PlayerId::P1,
                PlayerAction::BuildTower {
                    x: ok_spot.0,
                    y: ok_spot.1,
                    kind: TowerKind::Venom,
                },
            )
            .expect("sandbox free instant build");
        assert_eq!(sb_sim.towers.len(), 1);
        for _ in 0..4 {
            sb_sim
                .apply_action(
                    PlayerId::P1,
                    PlayerAction::UpgradeTower {
                        tower_id: sb_sim.towers[0].id,
                    },
                )
                .unwrap();
        }
        assert_eq!(sb_sim.towers[0].level, TowerKind::MAX_LEVEL);

        // Obstacle placement blocks tower build on occupied cell
        sb_sim
            .apply_action(
                PlayerId::P1,
                PlayerAction::Sandbox(SandboxCmd::PaintTile {
                    x: 8.5,
                    y: 3.5,
                    kind: SandboxTileProp::Obstacle,
                }),
            )
            .unwrap();
        assert!(sb_sim
            .apply_action(
                PlayerId::P1,
                PlayerAction::BuildTower {
                    x: 8.5,
                    y: 3.5,
                    kind: TowerKind::Rapid,
                }
            )
            .is_err());

        // Grid resize, epoch hot-swap, biome hot-swap, bot toggle, custom waypoints, extra portal, spawn unit
        sb_sim
            .apply_action(
                PlayerId::P1,
                PlayerAction::Sandbox(SandboxCmd::ResizeGrid { cols: 18, rows: 14 }),
            )
            .unwrap();
        assert_eq!(sb_sim.sandbox.as_ref().unwrap().cols, 18);
        sb_sim
            .apply_action(
                PlayerId::P1,
                PlayerAction::Sandbox(SandboxCmd::SetTheme(VisualTheme::Fantasy)),
            )
            .unwrap();
        assert_eq!(sb_sim.config.theme, VisualTheme::Fantasy);
        sb_sim
            .apply_action(
                PlayerId::P1,
                PlayerAction::Sandbox(SandboxCmd::SetBot {
                    enabled: true,
                    difficulty: crate::model::BotDifficulty::Hard,
                }),
            )
            .unwrap();
        assert_eq!(sb_sim.players.len(), 2);
        sb_sim
            .apply_action(
                PlayerId::P1,
                PlayerAction::Sandbox(SandboxCmd::SpawnUnitAt {
                    kind: UnitKind::Boss,
                    x: 4.0,
                    y: 2.0,
                    target: PlayerId::P1,
                }),
            )
            .unwrap();
        assert_eq!(sb_sim.units.len(), 1);

        // Scenario JSON serialization roundtrip
        let sc = crate::model::SandboxScenario {
            name: "test_bench".to_string(),
            theme: sb_sim.config.theme,
            biome: sb_sim.config.biome,
            layout: sb_sim.config.layout,
            sandbox: sb_sim.sandbox.clone().unwrap(),
            towers: sb_sim.towers.clone(),
            farms: sb_sim.farms.clone(),
        };
        let raw = serde_json::to_string(&sc).unwrap();
        let parsed: crate::model::SandboxScenario = serde_json::from_str(&raw).unwrap();
        let mut sb2 = GameSim::new(mk_cfg(GameMode::Sandbox));
        sb2.apply_action(PlayerId::P1, PlayerAction::Sandbox(SandboxCmd::LoadScenario(parsed)))
            .unwrap();
        assert_eq!(sb2.sandbox.as_ref().unwrap().cols, 18);
        assert_eq!(sb2.towers.len(), 1);
        assert_eq!(sb2.towers[0].level, TowerKind::MAX_LEVEL);

        // Clash-of-Clans upgrade visual showcase preset places all 6 kinds x Lv.1..5 without overlap
        sb2.apply_action(PlayerId::P1, PlayerAction::Sandbox(SandboxCmd::SpawnUpgradeShowcase))
            .unwrap();
        assert_eq!(sb2.config.theme, VisualTheme::SciFi);
        assert_eq!(sb2.towers.len(), 6 * TowerKind::MAX_LEVEL as usize);
        for k in TowerKind::ALL {
            for lv in 1..=TowerKind::MAX_LEVEL {
                assert!(
                    sb2.towers.iter().any(|t| t.kind == k && t.level == lv),
                    "Missing showcase tower {:?} lv {}",
                    k,
                    lv
                );
            }
        }
        // Verify spacious non-overlapping spacing on 18x14 arena
        for i in 0..sb2.towers.len() {
            for j in (i + 1)..sb2.towers.len() {
                let d = (sb2.towers[i].x - sb2.towers[j].x).hypot(sb2.towers[i].y - sb2.towers[j].y);
                assert!(d >= 1.65, "Showcase towers too close: {d}");
            }
        }
    }

    #[test]
    fn test_send_unit_limits_1_boss_5_miniboss_10_total() {
        let mut sim = GameSim::new(mk_cfg(GameMode::PvpSend));
        sim.players[0].gold = 100_000;

        // 1 Boss (Overlord) allowed; 2nd Overlord blocked immediately
        sim.apply_action(
            PlayerId::P1,
            PlayerAction::SendUnit {
                kind: UnitKind::Overlord,
                target: Some(PlayerId::P2),
                lane: 0,
            },
        )
        .unwrap();
        assert!(sim
            .apply_action(
                PlayerId::P1,
                PlayerAction::SendUnit {
                    kind: UnitKind::Overlord,
                    target: Some(PlayerId::P2),
                    lane: 0,
                }
            )
            .is_err());

        // 5 Mini-Bosses (UnitKind::Boss) allowed; 6th blocked (even while total < 10)
        for _ in 0..5 {
            sim.apply_action(
                PlayerId::P1,
                PlayerAction::SendUnit {
                    kind: UnitKind::Boss,
                    target: Some(PlayerId::P2),
                    lane: 0,
                },
            )
            .unwrap();
        }
        assert!(sim
            .apply_action(
                PlayerId::P1,
                PlayerAction::SendUnit {
                    kind: UnitKind::Boss,
                    target: Some(PlayerId::P2),
                    lane: 0,
                }
            )
            .is_err());

        // 4 more Scouts bring active total to 1 + 5 + 4 = 10; 11th blocked (and Swarm[3] blocked too)
        for _ in 0..4 {
            sim.apply_action(
                PlayerId::P1,
                PlayerAction::SendUnit {
                    kind: UnitKind::Scout,
                    target: Some(PlayerId::P2),
                    lane: 0,
                },
            )
            .unwrap();
        }
        assert_eq!(sim.active_sent_counts(PlayerId::P1), (10, 5, 1));
        assert_eq!(sim.snapshot().active_sent_counts(PlayerId::P1), (10, 5, 1));
        assert!(sim
            .apply_action(
                PlayerId::P1,
                PlayerAction::SendUnit {
                    kind: UnitKind::Scout,
                    target: Some(PlayerId::P2),
                    lane: 0,
                }
            )
            .is_err());

        // Once sent units spawn and one dies, slots free up automatically
        sim.step(0.1);
        let dead_id = sim
            .units
            .iter()
            .find(|u| u.sent_by == Some(PlayerId::P1) && u.kind == UnitKind::Overlord)
            .unwrap()
            .id;
        sim.apply_damage_to_unit(PlayerId::P2, None, dead_id, 999_999.0, true, 0.0, 0.0, 0.0, 0.0);
        assert_eq!(sim.active_sent_counts(PlayerId::P1), (9, 5, 0));
        assert!(sim
            .apply_action(
                PlayerId::P1,
                PlayerAction::SendUnit {
                    kind: UnitKind::Overlord,
                    target: Some(PlayerId::P2),
                    lane: 0,
                }
            )
            .is_ok());
    }

    #[test]
    fn test_every_kill_grants_full_gold_without_passive_income() {
        let mut sim = GameSim::new(mk_cfg(GameMode::PvpSend));
        sim.players[0].gold = 5000;
        let p1_inc_before = sim.players[0].income;
        let p2_inc_before = sim.players[1].income;

        sim.apply_action(
            PlayerId::P1,
            PlayerAction::SendUnit {
                kind: UnitKind::Tank,
                target: Some(PlayerId::P2),
                lane: 0,
            },
        )
        .unwrap();
        sim.step(0.05);
        let unit = sim.units.iter().find(|u| u.sent_by == Some(PlayerId::P1)).unwrap().clone();
        assert_eq!(
            unit.kill_reward,
            UnitKind::Tank.base_stats().kill_reward,
            "Killed sent unit must award 100% coin bounty (no 35% cut)"
        );

        let p2_gold_before = sim.players[1].gold;
        sim.apply_damage_to_unit(PlayerId::P2, None, unit.id, 9999.0, true, 0.0, 0.0, 0.0, 0.0);
        assert_eq!(sim.players[1].gold, p2_gold_before + UnitKind::Tank.base_stats().kill_reward as i64);
        assert_eq!(sim.players[0].income, p1_inc_before);
        assert_eq!(sim.players[1].income, p2_inc_before);
    }

    #[test]
    fn test_constellation_skill_tree_progression_and_limits() {
        let mut sim = GameSim::new(mk_cfg(GameMode::PvpSend));
        sim.players[0].gold = 19_000_000_000;
        assert_eq!(format_gold_i64(sim.players[0].gold), "19B");

        // Core (0) is already unlocked, distant node (7) cannot be unlocked directly before ring-1 node (1)
        assert!(sim.players[0].has_skill_node(0));
        assert!(sim.apply_action(PlayerId::P1, PlayerAction::UnlockSkillNode(7)).is_err());

        // Unlock node 1 (Ring 1 starter in Artillery) -> unlocks node 7!
        let dmg_before = sim.players[0].effective_tower_damage_mult(TowerKind::Rapid);
        sim.apply_action(PlayerId::P1, PlayerAction::UnlockSkillNode(1)).unwrap();
        assert!(sim.players[0].has_skill_node(1));
        assert!(sim.players[0].effective_tower_damage_mult(TowerKind::Rapid) > dmg_before);
        sim.apply_action(PlayerId::P1, PlayerAction::UnlockSkillNode(7)).unwrap();

        // Traverse down Economy (Торговый Синдикат) & Legion (Полевой Гарнизон) hubs to raise farm/tower limits cleanly
        assert_eq!(sim.players[0].max_towers_limit(GameMode::PvpSend), MAX_TOWERS_PER_PLAYER);
        assert_eq!(sim.players[0].max_farms_limit(GameMode::PvpSend), MAX_FARMS_PER_PLAYER);
        let graph = skill_graph();
        let econ_hub = graph.nodes.iter().position(|n| n.name == "Торговый Синдикат").unwrap();
        let path_econ_hub = crate::skill_tree::shortest_path_to_node(&sim.players[0].constellation_unlocked, econ_hub);
        for &nid in &path_econ_hub[1..] {
            sim.apply_action(PlayerId::P1, PlayerAction::UnlockSkillNode(nid)).unwrap();
        }
        assert!(sim.players[0].max_farms_limit(GameMode::PvpSend) > MAX_FARMS_PER_PLAYER);

        let legion_hub = graph.nodes.iter().position(|n| n.name == "Полевой Гарнизон").unwrap();
        let path_legion_hub = crate::skill_tree::shortest_path_to_node(&sim.players[0].constellation_unlocked, legion_hub);
        for &nid in &path_legion_hub[1..] {
            sim.apply_action(PlayerId::P1, PlayerAction::UnlockSkillNode(nid)).unwrap();
        }
        assert!(sim.players[0].max_towers_limit(GameMode::PvpSend) > MAX_TOWERS_PER_PLAYER);
    }

    #[test]
    fn test_client_visual_prediction_advances_smoothly() {
        let mut sim = GameSim::new(mk_cfg(GameMode::PvpSend));
        sim.apply_action(
            PlayerId::P1,
            PlayerAction::SendUnit {
                kind: UnitKind::Scout,
                target: Some(PlayerId::P2),
                lane: 0,
            },
        )
        .unwrap();
        sim.step(0.05);

        let mut snap = sim.snapshot();
        let x0 = snap.units[0].x;
        let y0 = snap.units[0].y;
        let d0 = snap.units[0].path_dist;
        let t0 = snap.elapsed;

        // 4 client frames at 60 FPS (total ~67ms between host snapshots)
        for _ in 0..4 {
            GameSim::advance_snapshot_visuals(&mut snap, 1.0 / 60.0);
        }
        assert!(snap.elapsed > t0 + 0.05);
        assert!(snap.units[0].path_dist > d0);
        assert!((snap.units[0].x - x0).hypot(snap.units[0].y - y0) > 0.05);

        // Must stay frozen when paused
        snap.paused_players.push(PlayerId::P1);
        let d_paused = snap.units[0].path_dist;
        GameSim::advance_snapshot_visuals(&mut snap, 1.0 / 60.0);
        assert_eq!(snap.units[0].path_dist, d_paused);
    }

    #[test]
    fn test_tug_of_war_hard_escalation_and_anti_turtle() {
        let mut cfg = mk_cfg(GameMode::TugOfWar);
        cfg.starting_gold = 10_000;
        cfg.time_limit = MatchTimeLimit::Minutes15;
        let mut sim = GameSim::new(cfg);

        // Phase 0: full repair +60 HP, sent unit vanguard > passive wave unit
        sim.players[0].hp = 700;
        sim.apply_action(PlayerId::P1, PlayerAction::RepairBase).unwrap();
        assert_eq!(sim.players[0].hp, 760);

        sim.players[0].repair_cd = 0.0;
        // Phase 2 (>= 8:00): -50% healing penalty
        sim.elapsed = 490.0;
        sim.players[0].hp = 700;
        sim.apply_action(PlayerId::P1, PlayerAction::RepairBase).unwrap();
        assert_eq!(sim.players[0].hp, 730);

        // Wave triggered in Phase 2 uses 13s interval and heavier units
        sim.wave = 9;
        sim.wave_timer = 0.01;
        sim.step(0.05);
        assert!((sim.wave_timer - 13.0).abs() < 0.2);

        // Phase 4 (Final minute >= 14:00): 0% repair healing (anti-turtle hard lock)
        sim.players[0].repair_cd = 0.0;
        sim.elapsed = 845.0;
        assert!(sim.apply_action(PlayerId::P1, PlayerAction::RepairBase).is_err());

        // Sent Overlord / Tank hits massively harder than Phase 0
        sim.apply_action(
            PlayerId::P1,
            PlayerAction::SendUnit {
                kind: UnitKind::Tank,
                target: Some(PlayerId::P2),
                lane: 0,
            },
        )
        .unwrap();
        sim.step(0.05);
        let sent_tank = sim.units.iter().find(|u| u.sent_by == Some(PlayerId::P1)).unwrap();
        assert!(sent_tank.citadel_damage > UnitKind::Tank.base_stats().citadel_damage);
    }

    #[test]
    fn test_match_time_limit_verdict() {
        let mut cfg = mk_cfg(GameMode::TugOfWar);
        cfg.time_limit = MatchTimeLimit::Minutes10;
        let mut sim = GameSim::new(cfg);
        sim.players[0].hp = 820;
        sim.players[1].hp = 640;
        sim.elapsed = 599.8;
        sim.step(0.1);
        assert!(sim.winner.is_none());

        // Cross 10:00 -> P1 wins by Citadel HP comparison
        sim.step(0.2);
        assert_eq!(sim.winner, Some(PlayerId::P1));

        // With MatchTimeLimit::None, crossing 20:00 keeps match going while both bases stand
        let mut endless_cfg = mk_cfg(GameMode::TugOfWar);
        endless_cfg.time_limit = MatchTimeLimit::None;
        let mut endless = GameSim::new(endless_cfg);
        endless.elapsed = 1205.0;
        endless.step(0.1);
        assert!(endless.winner.is_none());
    }

    #[test]
    fn test_infinite_damage_and_tower_splash_metadata() {
        let mut cfg = mk_cfg(GameMode::PvpSend);
        cfg.starting_gold = 50_000;
        let mut sim = GameSim::new(cfg);
        let d0 = sim.players[0].effective_tower_damage_mult(TowerKind::Rapid);

        for _ in 0..8 {
            sim.apply_action(PlayerId::P1, PlayerAction::UpgradeInfiniteDamage)
                .unwrap();
        }
        assert_eq!(sim.players[0].infinite_damage_level, 8);
        let d8 = sim.players[0].effective_tower_damage_mult(TowerKind::Rapid);
        assert!(d8 > d0 * 2.4, "8 levels of +12% compounding damage must exceed 2.4x: d0={d0}, d8={d8}");

        // Verify Splash vs Non-Splash characteristics across all towers
        assert!(TowerKind::Splash.is_splash());
        assert!(TowerKind::Slow.is_splash());
        assert!(TowerKind::Venom.is_splash());
        assert!(!TowerKind::Rapid.is_splash());
        assert!(!TowerKind::Sniper.is_splash());
        assert!(!TowerKind::Tesla.is_splash());
        assert!(TowerKind::Splash.attack_type_summary(1, 1.0, 0).0);
        assert!(!TowerKind::Rapid.attack_type_summary(1, 1.0, 0).0);
    }
}
