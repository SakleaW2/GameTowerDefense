use crate::map::{
    bot_candidate_spots, check_free_placement, dual_waypoints, path_total_length, sample_path,
    tug_waypoints, DUAL_COLS, DUAL_ROWS, TUG_COLS, TUG_ROWS,
};
use crate::model::{
    base_repair_cost, econ_upgrade_cost, research_node_cost, tech_bonus_cost, wave_armor_bonus,
    wave_hp_multiplier, wave_reward_multiplier, wave_speed_multiplier, AbilityKind, ChaosEvent,
    DropKind, EffectKind, EnemyUnit, FloatingKind, FloatingText, GameMode, MatchConfig,
    PlayerAction, PlayerId, PlayerState, Projectile, SimSnapshot, SupplyDrop, TargetPriority,
    Tower, TowerKind, UnitKind, VisualEffect, MAX_PLAYERS, MAX_TOWERS_PER_PLAYER, RESEARCH_TREE,
};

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
    pub units: Vec<EnemyUnit>,
    pub projectiles: Vec<Projectile>,
    pub effects: Vec<VisualEffect>,
    pub floating_texts: Vec<FloatingText>,
    pub supply_drops: Vec<SupplyDrop>,
    pub winner: Option<PlayerId>,
    pub paused_by: Option<String>,
    pub tick: u64,
    next_id: u32,
    pending_spawns: Vec<PendingSpawn>,
    clash_spark_cd: f32,
    drop_spawn_timer: f32,
    chaos_seed: u64,
}

impl GameSim {
    pub fn new(config: MatchConfig) -> Self {
        let starting_hp = match config.mode {
            GameMode::TugOfWar => config.starting_hp.max(10).saturating_mul(50),
            _ => config.starting_hp.max(10),
        };
        let starting_income = match config.mode {
            GameMode::RaceSurvival => 20,
            GameMode::ChaosRandom => 22,
            _ => 15,
        };
        let starting_gold = match config.mode {
            GameMode::TugOfWar => (config.starting_gold + 40).max(240),
            GameMode::ChaosRandom => config.starting_gold.max(200),
            _ => config.starting_gold.max(120),
        };
        let prep_time = match config.mode {
            GameMode::TugOfWar => 4.5,
            _ => 6.0,
        };
        let allow_early_wave = config.mode == GameMode::RaceSurvival;

        let mut names = config.player_names.clone();
        let min_players = if config.mode == GameMode::RaceSurvival { 1 } else { 2 };
        while names.len() < min_players {
            names.push(format!("Игрок {}", names.len() + 1));
        }
        if names.len() > MAX_PLAYERS {
            names.truncate(MAX_PLAYERS);
        }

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
                research_tier: 0,
                unlocked_techs: [false; 6],
                tech_damage_bonus: [0; 6],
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
            units: Vec::new(),
            projectiles: Vec::new(),
            effects: Vec::new(),
            floating_texts: Vec::new(),
            supply_drops: Vec::new(),
            winner: None,
            paused_by: None,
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
        SimSnapshot {
            mode: self.config.mode,
            theme: self.config.theme,
            layout: self.config.layout,
            elapsed: self.elapsed,
            wave: self.wave,
            wave_timer: self.wave_timer,
            income_timer: self.income_timer,
            chaos_event: self.chaos_event,
            players: self.players.clone(),
            towers: self.towers.clone(),
            units: self.units.clone(),
            projectiles: self.projectiles.clone(),
            effects: self.effects.clone(),
            floating_texts: self.floating_texts.clone(),
            supply_drops: self.supply_drops.clone(),
            winner: self.winner,
            paused_by: self.paused_by.clone(),
            tick: self.tick,
        }
    }

    pub fn toggle_pause(&mut self, who: &str) {
        if self.winner.is_some() {
            return;
        }
        if self.paused_by.is_some() {
            self.paused_by = None;
        } else {
            self.paused_by = Some(who.to_string());
        }
    }

    pub fn apply_action(&mut self, actor: PlayerId, action: PlayerAction) -> Result<(), &'static str> {
        if self.winner.is_some() {
            return Err("Матч уже завершён");
        }
        if self.paused_by.is_some() {
            return Err("Игра на паузе");
        }
        if self.players.get(actor.index()).map_or(true, |p| p.eliminated) {
            return Err("Вы выбыли из игры");
        }
        match action {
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
        }
    }

    fn try_build_tower(
        &mut self,
        actor: PlayerId,
        x: f32,
        y: f32,
        kind: TowerKind,
    ) -> Result<(), &'static str> {
        let owned = self.towers.iter().filter(|t| t.owner == actor).count();
        if owned >= MAX_TOWERS_PER_PLAYER {
            return Err("Лимит: 20 башен на игрока");
        }
        check_free_placement(
            self.config.mode,
            self.config.layout,
            actor,
            x,
            y,
            &self.towers,
        )?;
        let player_ref = &self.players[actor.index()];
        let is_chaos = self.config.mode == GameMode::ChaosRandom;
        if !is_chaos && !player_ref.is_tower_unlocked(kind) {
            return Err("Башня закрыта — изучите её в Древе исследований!");
        }
        let cost = if is_chaos {
            TowerKind::chaos_roll_cost(owned, self.wave)
        } else {
            kind.dynamic_build_cost(owned, self.wave)
        };
        if self.players[actor.index()].gold < cost {
            return Err("Недостаточно золота");
        }
        let max_lv_now = self.players[actor.index()].max_tower_level();
        let unlocked_towers: Vec<TowerKind> = TowerKind::ALL
            .iter()
            .copied()
            .filter(|k| self.players[actor.index()].is_tower_unlocked(*k))
            .collect();
        self.players[actor.index()].gold -= cost;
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
        let idx = self
            .towers
            .iter()
            .position(|t| t.id == tower_id && t.owner == actor)
            .ok_or("Башня не найдена")?;
        let tower = &self.towers[idx];
        let max_allowed = self.players[actor.index()].max_tower_level();
        if tower.level < TowerKind::MAX_LEVEL && tower.level >= max_allowed {
            return Err("Изучите следующий тир в Древе исследований!");
        }
        let cost = tower
            .kind
            .upgrade_cost(tower.level)
            .ok_or("Максимальный уровень")?;
        if self.players[actor.index()].gold < cost {
            return Err("Недостаточно золота для улучшения");
        }
        self.players[actor.index()].gold -= cost;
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
        let refund = (tower.invested_gold * 70) / 100;
        self.players[actor.index()].gold += refund;
        self.floating_texts.push(FloatingText {
            arena: actor,
            x: tower.x,
            y: tower.y - 0.3,
            text: format!("+{}", refund),
            kind: FloatingKind::Gold,
            ttl: 0.9,
        });
        Ok(())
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
        if self.config.mode == GameMode::RaceSurvival {
            return Err("В режиме выживания нельзя отправлять врагов");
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

        let w = self.wave.max(1);
        let cost = kind.dynamic_send_cost(w);
        if self.players[actor.index()].gold < cost {
            return Err("Недостаточно золота");
        }
        self.players[actor.index()].gold -= cost;
        let income_gain = kind.dynamic_income_bonus(w);
        self.players[actor.index()].income += income_gain;
        self.players[actor.index()].units_sent += kind.spawn_count() as u32;

        let lane = if self.config.mode == GameMode::TugOfWar {
            lane.min(1)
        } else {
            0
        };
        let hp_scale = wave_hp_multiplier(w, false);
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
            _ => (DUAL_COLS as f32 * 0.5, 1.2),
        };
        self.floating_texts.push(FloatingText {
            arena: actor,
            x: fx,
            y: fy,
            text: format!("+{} доход", income_gain),
            kind: FloatingKind::Info,
            ttl: 1.0,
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
        if self.players[actor.index()].gold < cost {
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
                self.players[actor.index()].gold -= cost;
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
                let dmg = 220.0 * wave_hp_multiplier(w, false);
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
                self.players[actor.index()].gold -= cost;
                self.players[actor.index()].ability_cd[idx] = ability.cooldown()
                    * self.players[actor.index()].effective_cd_mult(self.config.mode);

                let dmg = 80.0 * wave_hp_multiplier(w, false);
                for (i, &(vid, ux, uy, arena)) in targets.iter().enumerate() {
                    self.apply_damage_to_unit(actor, None, vid, dmg, true, 0.68, 4.5, 0.0, 0.0);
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
                self.players[actor.index()].gold -= cost;
                self.players[actor.index()].ability_cd[idx] = ability.cooldown()
                    * self.players[actor.index()].effective_cd_mult(self.config.mode);
                self.players[actor.index()].overdrive_timer = 6.5;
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
        if !self.allow_early_wave && self.config.mode != GameMode::RaceSurvival {
            return Err("Досрочная волна доступна только в Выживании или Соло");
        }
        if self.call_wave_cooldown > 0.0 || self.wave_timer <= 1.5 {
            return Err("Волна уже начинается");
        }
        let bonus = 15 + (self.wave.min(30) as i32) * 2;
        self.players[actor.index()].gold += bonus;
        self.floating_texts.push(FloatingText {
            arena: actor,
            x: 5.0,
            y: 0.9,
            text: format!("+{} за темп", bonus),
            kind: FloatingKind::Gold,
            ttl: 1.0,
        });
        self.call_wave_cooldown = 3.0;
        self.trigger_next_wave();
        Ok(())
    }

    fn try_collect_drop(&mut self, actor: PlayerId, drop_id: u32) -> Result<(), &'static str> {
        let idx = self
            .supply_drops
            .iter()
            .position(|d| d.id == drop_id && d.arena == actor)
            .ok_or("Сфера уже исчезла")?;
        let drop = self.supply_drops.remove(idx);
        let msg = match drop.kind {
            DropKind::GoldChest => {
                let gold = 40 + (self.wave.max(1) as i32) * 5;
                self.players[actor.index()].gold += gold;
                format!("+{}💰 клад!", gold)
            }
            DropKind::IncomeBoost => {
                self.players[actor.index()].income += 4;
                "+4📈 доход!".to_string()
            }
            DropKind::BattleFrenzy => {
                self.players[actor.index()].overdrive_timer =
                    self.players[actor.index()].overdrive_timer.max(6.0);
                "⚡ ИМПУЛЬС 6с!".to_string()
            }
            DropKind::CitadelShield => {
                let cap = if self.config.mode == GameMode::TugOfWar {
                    self.players[actor.index()].max_hp + 150
                } else {
                    self.players[actor.index()].max_hp + 5
                };
                if self.players[actor.index()].hp < cap {
                    let gain = if self.config.mode == GameMode::TugOfWar {
                        40
                    } else {
                        1
                    };
                    if self.config.mode == GameMode::TugOfWar {
                        let side = actor.tug_side();
                        for p in &mut self.players {
                            if p.id.tug_side() == side && !p.eliminated {
                                p.hp = (p.hp + gain).min(p.max_hp + 150);
                            }
                        }
                    } else {
                        let p = &mut self.players[actor.index()];
                        p.hp = (p.hp + gain).min(cap);
                    }
                    format!("🛡 +{} HP!", gain)
                } else {
                    self.players[actor.index()].gold += 55;
                    "+55💰 щит!".to_string()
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
        let cost = econ_upgrade_cost(level);
        if self.players[actor.index()].gold < cost {
            return Err("Недостаточно золота для инвестиции");
        }
        self.players[actor.index()].gold -= cost;
        self.players[actor.index()].econ_level += 1;
        self.players[actor.index()].income += 5;
        let (fx, fy) = if self.config.mode == GameMode::TugOfWar {
            let cy = TUG_ROWS as f32 * 0.5;
            if actor.tug_side() == 0 {
                (2.4, cy)
            } else {
                (TUG_COLS as f32 - 2.4, cy)
            }
        } else {
            (DUAL_COLS as f32 * 0.5, DUAL_ROWS as f32 - 1.5)
        };
        self.floating_texts.push(FloatingText {
            arena: actor,
            x: fx,
            y: fy,
            text: "+5📈 к доходу!".to_string(),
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
        let cap = if is_tug { p.max_hp + 150 } else { p.max_hp + 5 };
        if p.hp >= cap {
            return Err("Цитадель уже максимально укреплена");
        }
        let cost = base_repair_cost(self.wave.max(1));
        if p.gold < cost {
            return Err("Недостаточно золота для ремонта");
        }
        self.players[actor.index()].gold -= cost;
        self.players[actor.index()].repair_cd =
            22.0 * self.players[actor.index()].effective_cd_mult(self.config.mode);
        let gain = if is_tug { 60 } else { 2 };
        if is_tug {
            let side = actor.tug_side();
            for pl in &mut self.players {
                if pl.id.tug_side() == side && !pl.eliminated {
                    pl.hp = (pl.hp + gain).min(pl.max_hp + 150);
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
            let base = dual_waypoints(self.config.layout, actor)
                .last()
                .copied()
                .unwrap_or((DUAL_COLS as f32 - 2.0, DUAL_ROWS as f32 - 1.8));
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
        if p.gold < cost {
            return Err("Недостаточно золота для исследования");
        }
        let pl = &mut self.players[actor.index()];
        pl.gold -= cost;
        pl.unlocked_techs[(tier - 1) as usize] = true;
        pl.research_tier = pl.unlocked_techs.iter().filter(|&&b| b).count() as u8;
        pl.income += node.income_bonus;
        let (fx, fy) = if self.config.mode == GameMode::TugOfWar {
            let cy = TUG_ROWS as f32 * 0.5;
            if actor.tug_side() == 0 {
                (3.2, cy)
            } else {
                (TUG_COLS as f32 - 3.2, cy)
            }
        } else {
            (DUAL_COLS as f32 * 0.5, DUAL_ROWS as f32 * 0.5)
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
        let p = &self.players[actor.index()];
        if !p.has_tech(tier) {
            return Err("Сначала изучите базовую технологию");
        }
        let cur_lv = p.bonus_level(tier);
        let cost = tech_bonus_cost(tier, cur_lv, self.config.mode)
            .ok_or("Бонус урона этой ветки уже максимальный (+30%)")?;
        if p.gold < cost {
            return Err("Недостаточно золота для усиления ветки");
        }
        let pl = &mut self.players[actor.index()];
        pl.gold -= cost;
        pl.tech_damage_bonus[(tier - 1) as usize] = cur_lv + 1;
        let pct = (cur_lv + 1) * 10;
        let (fx, fy) = if self.config.mode == GameMode::TugOfWar {
            let cy = TUG_ROWS as f32 * 0.5;
            if actor.tug_side() == 0 {
                (3.2, cy)
            } else {
                (TUG_COLS as f32 - 3.2, cy)
            }
        } else {
            (DUAL_COLS as f32 * 0.5, DUAL_ROWS as f32 * 0.5)
        };
        self.floating_texts.push(FloatingText {
            arena: actor,
            x: fx,
            y: fy,
            text: format!("⚔ {} +{}% урон!", RESEARCH_TREE[(tier - 1) as usize].title, pct),
            kind: FloatingKind::Gold,
            ttl: 1.8,
        });
        Ok(())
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

        let alive_ids: Vec<PlayerId> = self
            .players
            .iter()
            .filter(|p| !p.eliminated)
            .map(|p| p.id)
            .collect();

        for pid in alive_ids {
            let active_cnt = self.supply_drops.iter().filter(|d| d.arena == pid).count();
            if active_cnt >= 2 {
                continue;
            }
            let spots = bot_candidate_spots(self.config.mode, self.config.layout, pid);
            let free: Vec<(f32, f32)> = spots
                .into_iter()
                .filter(|&(x, y)| {
                    !self
                        .towers
                        .iter()
                        .any(|t| (t.owner == pid || self.config.mode == GameMode::TugOfWar) && (t.x - x).hypot(t.y - y) < 0.85)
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
        if self.paused_by.is_some() {
            return;
        }
        if self.winner.is_some() {
            // Keep visual effects fading smoothly even right after win
            self.update_effects(dt);
            return;
        }
        self.tick += 1;
        self.elapsed += dt;
        self.call_wave_cooldown = (self.call_wave_cooldown - dt).max(0.0);
        self.clash_spark_cd = (self.clash_spark_cd - dt).max(0.0);

        for p in &mut self.players {
            for cd in &mut p.ability_cd {
                *cd = (*cd - dt).max(0.0);
            }
            p.overdrive_timer = (p.overdrive_timer - dt).max(0.0);
            p.repair_cd = (p.repair_cd - dt).max(0.0);
        }

        // 1. Income ticks (all living players)
        self.income_timer -= dt;
        if self.income_timer <= 0.0 {
            self.income_timer += INCOME_INTERVAL;
            for p_idx in 0..self.players.len() {
                if self.players[p_idx].eliminated {
                    continue;
                }
                let base_inc = self.players[p_idx].income;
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
                    _ => (DUAL_COLS as f32 * 0.5, DUAL_ROWS as f32 - 1.2),
                };
                self.floating_texts.push(FloatingText {
                    arena: pid,
                    x: fx,
                    y: fy,
                    text: format!("+{}", inc),
                    kind: FloatingKind::Gold,
                    ttl: 1.1,
                });
            }
        }

        // 2. Wave timer
        self.wave_timer -= dt;
        if self.wave_timer <= 0.0 {
            self.trigger_next_wave();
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

        // 8. Check win condition
        self.check_winner();
    }

    fn trigger_next_wave(&mut self) {
        self.wave += 1;
        match self.config.mode {
            GameMode::PvpSend => {
                self.wave_timer = 20.0;
                self.queue_mirror_wave(false);
            }
            GameMode::RaceSurvival => {
                self.wave_timer = 19.0;
                let wave_gold = (22.0 * wave_reward_multiplier(self.wave)) as i32
                    + (self.wave.min(30) as i32) * 3;
                for p in &mut self.players {
                    if !p.eliminated {
                        p.gold += wave_gold;
                    }
                }
                self.queue_mirror_wave(true);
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
                self.wave_timer = 14.0;
                let hp_scale = wave_hp_multiplier(self.wave, false);
                let reward_scale = wave_reward_multiplier(self.wave);
                // Each side gets automatic support troops on both lanes
                for &target_player in &[PlayerId::P2, PlayerId::P1] {
                    for lane in 0..=1u8 {
                        self.pending_spawns.push(PendingSpawn {
                            delay: 0.0,
                            target_player,
                            sent_by: None,
                            kind: UnitKind::Scout,
                            lane,
                            hp_scale,
                            reward_scale,
                        });
                        self.pending_spawns.push(PendingSpawn {
                            delay: 0.65,
                            target_player,
                            sent_by: None,
                            kind: UnitKind::Soldier,
                            lane,
                            hp_scale,
                            reward_scale,
                        });
                        if self.wave % 3 == 0 {
                            self.pending_spawns.push(PendingSpawn {
                                delay: 1.35,
                                target_player,
                                sent_by: None,
                                kind: UnitKind::Tank,
                                lane,
                                hp_scale,
                                reward_scale,
                            });
                        }
                        if self.wave % 5 == 0 {
                            self.pending_spawns.push(PendingSpawn {
                                delay: 2.1,
                                target_player,
                                sent_by: None,
                                kind: UnitKind::Boss,
                                lane,
                                hp_scale,
                                reward_scale,
                            });
                        }
                    }
                }
            }
        }
    }

    fn queue_mirror_wave(&mut self, intense: bool) {
        let w = self.wave;
        let is_chaos = self.config.mode == GameMode::ChaosRandom;
        let mut hp_scale = wave_hp_multiplier(w, intense);
        if w >= 3 {
            hp_scale *= 1.12;
        }
        let mut reward_scale = wave_reward_multiplier(w);

        let mut list: Vec<(UnitKind, f32)> = Vec::new();
        let mut count = (5 + (w as usize).min(23)).min(28);
        if is_chaos {
            match self.chaos_event {
                ChaosEvent::SwarmInvasion => {
                    count = ((count as f32) * 1.60).round() as usize;
                    hp_scale *= 0.75;
                }
                ChaosEvent::TurboGold => reward_scale *= 2.0,
                ChaosEvent::HeavyMetal => reward_scale *= 2.5,
                ChaosEvent::FreeUpgrade => reward_scale *= 1.25,
                _ => {}
            }
        }
        let extra_bosses = if w % 10 == 0 {
            1 + (w / 40) as usize
        } else {
            0
        };
        for i in 0..count {
            let kind = if (w % 5 == 0 && i == count - 1) || (extra_bosses > 0 && i + extra_bosses >= count) {
                UnitKind::Boss
            } else if w >= 7 && i % 9 == 7 {
                UnitKind::Specter
            } else if w >= 5 && i % 7 == 5 {
                UnitKind::Healer
            } else if w >= 4 && i % 6 == 4 {
                UnitKind::Runner
            } else if w >= 4 && i % 4 == 3 {
                UnitKind::Tank
            } else if w >= 2 && i % 3 == 1 {
                UnitKind::Soldier
            } else if w % 3 == 0 && i % 2 == 0 {
                UnitKind::Swarm
            } else {
                UnitKind::Scout
            };
            list.push((kind, i as f32 * 0.56));
        }

        let alive_ids: Vec<PlayerId> = self
            .players
            .iter()
            .filter(|p| !p.eliminated)
            .map(|p| p.id)
            .collect();

        for &(kind, delay) in &list {
            let sub_count = kind.spawn_count();
            for s in 0..sub_count {
                let d = delay + s as f32 * 0.20;
                for &player in &alive_ids {
                    self.pending_spawns.push(PendingSpawn {
                        delay: d,
                        target_player: player,
                        sent_by: None,
                        kind,
                        lane: 0,
                        hp_scale,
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

        for sp in ready {
            if self.config.mode != GameMode::TugOfWar
                && self
                    .players
                    .get(sp.target_player.index())
                    .map_or(true, |p| p.eliminated)
            {
                continue;
            }
            let pts = match self.config.mode {
                GameMode::TugOfWar => tug_waypoints(sp.lane, sp.target_player),
                _ => dual_waypoints(self.config.layout, sp.target_player),
            };
            let (sx, sy, _) = sample_path(&pts, 0.0);
            let st = sp.kind.base_stats();
            let max_hp = (st.max_hp * sp.hp_scale).round();
            let reward = ((st.kill_reward as f32) * sp.reward_scale).round() as i32;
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
                speed: st.speed * speed_mult,
                armor: st.armor + armor_bonus,
                kill_reward: reward.max(2),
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
                self.players[defender.index()].gold += u.kill_reward;
                self.players[defender.index()].enemies_killed += 1;
                self.floating_texts.push(FloatingText {
                    arena: defender,
                    x: u.x,
                    y: u.y - 0.25,
                    text: format!("+{}", u.kill_reward),
                    kind: FloatingKind::Gold,
                    ttl: 0.65,
                });
            } else {
                kept_units.push(u);
            }
        }
        self.units = kept_units;

        // Advance surviving units along their path
        let mut leaks: Vec<(PlayerId, i32, f32, f32)> = Vec::new();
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

            let pts = match mode {
                GameMode::TugOfWar => tug_waypoints(u.lane, u.target_player),
                _ => dual_waypoints(self.config.layout, u.target_player),
            };
            let raw_slow = if u.kind == UnitKind::Specter {
                u.slow_factor * 0.60
            } else {
                u.slow_factor
            };
            let slow_mult = (1.0 - raw_slow).clamp(0.25, 1.0);
            u.path_dist += u.speed * slow_mult * dt;
            let total_len = path_total_length(&pts);
            if u.path_dist >= total_len {
                let dmg = match mode {
                    GameMode::TugOfWar => u.citadel_damage,
                    _ => u.base_damage,
                };
                leaks.push((u.target_player, dmg, u.x, u.y));
                u.hp = -1.0; // mark for removal
            } else {
                let (nx, ny, _) = sample_path(&pts, u.path_dist);
                u.x = nx;
                u.y = ny;
            }
        }

        self.units.retain(|u| u.hp > 0.0);

        for (target_player, dmg, lx, ly) in leaks {
            if self.config.mode == GameMode::TugOfWar {
                let side = target_player.tug_side();
                for p in &mut self.players {
                    if p.id.tug_side() == side {
                        p.hp = (p.hp - dmg).max(0);
                    }
                }
            } else {
                let p = &mut self.players[target_player.index()];
                p.hp = (p.hp - dmg).max(0);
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
            let eff_damage = stats.damage * dmg_mult;
            let cryo_dur_bonus = if tower.kind == TowerKind::Slow {
                1.0 + (owner_st.bonus_level(1) as f32) * 0.10
            } else {
                1.0
            };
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
                    for _ in 1..(stats.chain_targets.max(1) as usize) {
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
                        splash_radius: stats.splash_radius,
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
        let eff_armor = self.units[pos].armor * (1.0 - self.units[pos].armor_shred).clamp(0.5, 1.0);
        let eff_dmg = if armor_pierce {
            raw_damage
        } else {
            (raw_damage - eff_armor).max(raw_damage * 0.25)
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
            self.players[owner.index()].gold += dead.kill_reward;
            self.players[owner.index()].enemies_killed += 1;
            if let Some(tid) = tower_id {
                if let Some(t) = self.towers.iter_mut().find(|t| t.id == tid) {
                    t.kills += 1;
                }
            }
            self.floating_texts.push(FloatingText {
                arena: owner,
                x: dead.x,
                y: dead.y - 0.25,
                text: format!("+{}", dead.kill_reward),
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
            let left_hp = self.players.iter().find(|p| p.id.tug_side() == 0).map_or(0, |p| p.hp);
            let right_hp = self.players.iter().find(|p| p.id.tug_side() == 1).map_or(0, |p| p.hp);
            if left_hp <= 0 || right_hp <= 0 {
                for p in &mut self.players {
                    if p.hp <= 0 {
                        p.eliminated = true;
                    }
                }
                if left_hp <= 0 && right_hp <= 0 {
                    self.winner = Some(PlayerId::P1);
                } else if left_hp <= 0 {
                    self.winner = Some(PlayerId::P2);
                } else {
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
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::MapLayout;
    use crate::theme::VisualTheme;

    fn mk_cfg(mode: GameMode) -> MatchConfig {
        MatchConfig {
            mode,
            theme: VisualTheme::SciFi,
            layout: MapLayout::Snake,
            player_names: vec!["P1".to_string(), "P2".to_string()],
            starting_gold: 300,
            starting_hp: 20,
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
    fn test_pvp_send_increases_income_and_spawns_on_opponent() {
        let mut sim = GameSim::new(mk_cfg(GameMode::PvpSend));
        let start_inc = sim.players[0].income;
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
        assert_eq!(sim.players[0].income, start_inc + UnitKind::Swarm.income_bonus());

        for _ in 0..60 {
            sim.step(1.0 / 60.0);
        }
        let p2_attackers = sim
            .units
            .iter()
            .filter(|u| u.target_player == PlayerId::P2)
            .count();
        assert_eq!(p2_attackers, 3);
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

        // Pause freezes time and blocks actions until resumed
        sim.toggle_pause("P1");
        assert_eq!(sim.paused_by.as_deref(), Some("P1"));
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
        sim.toggle_pause("P1");
        assert!(sim.paused_by.is_none());
        sim.step(0.5);
        assert!(sim.elapsed > t_before);
    }

    #[test]
    fn test_multiplayer_4_and_10_players() {
        let mut cfg = MatchConfig {
            mode: GameMode::PvpSend,
            theme: VisualTheme::SciFi,
            layout: MapLayout::Snake,
            player_names: (1..=10).map(|i| format!("Игрок {}", i)).collect(),
            starting_gold: 300,
            starting_hp: 20,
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
        assert!((ratio(2) - 1.05).abs() < 0.0001);
        assert!((ratio(5) - 1.05 * 1.10).abs() < 0.0001);
        assert!((ratio(10) - 1.05 * 1.10 * 1.25).abs() < 0.0001);
        assert!((wave_hp_multiplier(2, true) - 1.05).abs() < 0.0001);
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
            player_names: vec!["P1".to_string(), "P2".to_string()],
            starting_gold: 600,
            starting_hp: 20,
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
            player_names: vec!["P1".to_string(), "P2".to_string(), "P3".to_string()],
            starting_gold: 160,
            starting_hp: 20,
        });
        assert!(sim.players[0].gold >= 200);
        assert_eq!(sim.players[0].income, 22);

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
            player_names: vec!["P1".to_string(), "P2".to_string()],
            starting_gold: 500,
            starting_hp: 20,
        });
        assert_eq!(sim.snapshot().layout, MapLayout::Spiral);

        // UpgradeEconomy increases income by +5
        let inc0 = sim.players[0].income;
        sim.apply_action(PlayerId::P1, PlayerAction::UpgradeEconomy)
            .unwrap();
        assert_eq!(sim.players[0].income, inc0 + 5);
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
            player_names: vec!["P1".to_string(), "P2".to_string()],
            starting_gold: 4000,
            starting_hp: 20,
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
}
