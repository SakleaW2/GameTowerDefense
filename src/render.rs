use eframe::egui::epaint::{Mesh, Vertex};
use eframe::egui::{
    self, Align2, Color32, FontId, Painter, Pos2, Rect, Sense, Shape, Stroke, TextureHandle, Vec2,
};

use crate::assets::GameAssets;
use crate::map::{
    check_free_placement, dist_to_roads, dual_waypoints, sample_path, tug_waypoints, DUAL_COLS,
    DUAL_ROWS, ROAD_CLEARANCE, ROAD_HALF_WIDTH, TOWER_MIN_SPACING, TOWER_RADIUS, TUG_COLS,
    TUG_ROWS,
};
use crate::model::{
    DropKind, EffectKind, EnemyUnit, FloatingKind, GameMode, MapLayout, PlayerId, SimSnapshot,
    SupplyDrop, Tower, TowerKind, UnitKind, MAX_PLAYERS, MAX_TOWERS_PER_PLAYER,
};
use crate::theme::{ThemePalette, VisualTheme};
use crate::ui_kit::{draw_icon, UiIcon, ACCENT_GOLD, BG_PANEL, BORDER_SUBTLE};

pub struct CanvasInput {
    pub local_player: PlayerId,
    pub target_opponent: Option<PlayerId>,
    pub active_build: Option<TowerKind>,
    pub selected_tower_id: Option<u32>,
    pub local_gold: i32,
    pub pointer_pos: Option<Pos2>,
    pub ui_time: f32,
}

#[derive(Default)]
pub struct CanvasOutput {
    pub hovered_world: Option<(PlayerId, f32, f32)>,
    pub clicked_world: Option<(PlayerId, f32, f32)>,
    pub clicked_tower_id: Option<u32>,
    pub clicked_drop_id: Option<u32>,
    pub clicked_opponent: Option<PlayerId>,
    pub selected_tower_screen: Option<(Pos2, f32)>,
    pub right_clicked: bool,
}

#[derive(Clone, Copy)]
struct ArenaTransform {
    mode: GameMode,
    layout: MapLayout,
    local_player: PlayerId,
    arenas: [Option<(Pos2, f32, bool)>; MAX_PLAYERS],
    left_grid_zone: Option<Rect>,
    right_main_zone: Option<Rect>,
    tug_origin: Pos2,
    tug_tile: f32,
}

impl ArenaTransform {
    fn from_rect(sim: &SimSnapshot, rect: Rect, local_player: PlayerId) -> Self {
        let mut arenas = [None; MAX_PLAYERS];
        let field = rect.shrink2(Vec2::new(10.0, 6.0));
        let shared = sim.mode == GameMode::TugOfWar;
        let foes: Vec<_> = sim
            .players
            .iter()
            .filter(|p| p.id != local_player)
            .map(|p| p.id)
            .collect();
        let sidebar = (!shared && !foes.is_empty()).then(|| {
            Rect::from_min_max(
                field.min,
                Pos2::new(field.left() + field.width() * 0.175, field.bottom()),
            )
        });
        let main = Rect::from_min_max(
            Pos2::new(
                sidebar.map_or(field.left(), |side| side.right() + 14.0),
                field.top(),
            ),
            field.max,
        );
        let size = if shared {
            Vec2::new(TUG_COLS as f32, TUG_ROWS as f32)
        } else {
            Vec2::splat(DUAL_ROWS as f32)
        };
        let (origin, tile) = Self::fit(main.shrink2(Vec2::new(12.0, 26.0)), size);
        arenas[local_player.index()] = Some((origin, tile, true));

        if let Some(side) = sidebar {
            let rows = foes.len().clamp(4, 5);
            let cols = foes.len().div_ceil(rows);
            let width = side.width() / cols as f32;
            let height = side.height() / rows as f32;
            for (i, id) in foes.into_iter().enumerate() {
                let pos = side.min
                    + Vec2::new(
                        (i / rows) as f32 * width,
                        (i % rows) as f32 * height + 16.0,
                    );
                let card = Rect::from_min_size(pos, Vec2::new(width, height - 16.0 / rows as f32))
                    .shrink(4.0);
                let mini = Rect::from_min_max(
                    card.min + Vec2::new(2.0, 22.0),
                    card.max - Vec2::new(2.0, 8.0),
                );
                let (mini_origin, mini_tile) = Self::fit(mini, Vec2::splat(DUAL_ROWS as f32));
                arenas[id.index()] = Some((mini_origin, mini_tile, false));
            }
        }
        Self {
            mode: sim.mode,
            layout: sim.layout,
            local_player,
            arenas,
            left_grid_zone: sidebar,
            right_main_zone: Some(main),
            tug_origin: origin,
            tug_tile: tile,
        }
    }

    const SLOPE: f32 = 0.48;

    fn fit(rect: Rect, size: Vec2) -> (Pos2, f32) {
        let span = size.x + size.y;
        let tile = (rect.width() / span)
            .min(rect.height() / (span * Self::SLOPE))
            .max(1.0);
        (rect.center() - Self::project(size * 0.5) * tile, tile)
    }

    fn project(world: Vec2) -> Vec2 {
        Vec2::new(world.x - world.y, (world.x + world.y) * Self::SLOPE)
    }

    fn unproject(screen: Vec2) -> Vec2 {
        let sum = screen.y / Self::SLOPE;
        Vec2::new((sum + screen.x) * 0.5, (sum - screen.x) * 0.5)
    }

    fn corners(&self, arena: PlayerId, w: f32, h: f32) -> [Pos2; 4] {
        [
            self.world_to_screen(arena, 0.0, 0.0),
            self.world_to_screen(arena, w, 0.0),
            self.world_to_screen(arena, w, h),
            self.world_to_screen(arena, 0.0, h),
        ]
    }

    fn ground_disk(center: Pos2, radius: f32) -> Vec<Pos2> {
        (0..40)
            .map(|index| {
                let angle = index as f32 * std::f32::consts::TAU / 40.0;
                center + Self::project(Vec2::angled(angle)) * radius
            })
            .collect()
    }

    fn arena_tile(&self, arena: PlayerId) -> f32 {
        match self.mode {
            GameMode::TugOfWar => self.tug_tile,
            _ => self
                .arenas
                .get(arena.index())
                .and_then(|x| *x)
                .map(|(_, tile, _)| tile)
                .unwrap_or(self.tug_tile),
        }
    }

    fn arena_slot(&self, arena: PlayerId) -> Option<(Pos2, f32, bool)> {
        match self.mode {
            GameMode::TugOfWar => Some((self.tug_origin, self.tug_tile, true)),
            _ => self.arenas.get(arena.index()).and_then(|x| *x),
        }
    }

    fn arena_board_rect(&self, arena: PlayerId) -> Option<Rect> {
        self.arena_slot(arena)?;
        let (w, h) = if self.mode == GameMode::TugOfWar {
            (TUG_COLS, TUG_ROWS)
        } else {
            (DUAL_COLS, DUAL_ROWS)
        };
        Some(Rect::from_points(&self.corners(arena, w as f32, h as f32)))
    }

    fn world_to_screen(&self, arena: PlayerId, wx: f32, wy: f32) -> Pos2 {
        if let Some((origin, tile, _)) = self.arena_slot(arena) {
            origin + Self::project(Vec2::new(wx, wy)) * tile
        } else {
            Pos2::ZERO
        }
    }

    fn screen_to_world(&self, pos: Pos2) -> Option<(PlayerId, f32, f32)> {
        match self.mode {
            GameMode::TugOfWar => {
                let Vec2 { x: wx, y: wy } =
                    Self::unproject((pos - self.tug_origin) / self.tug_tile);
                if wx >= 0.0 && wx < TUG_COLS as f32 && wy >= 0.0 && wy < TUG_ROWS as f32 {
                    let hovered_side = if wx <= 9.0 { 0 } else { 1 };
                    let owner = if hovered_side == self.local_player.tug_side() {
                        self.local_player
                    } else {
                        PlayerId(if hovered_side == 0 { 0 } else { 1 })
                    };
                    Some((owner, wx, wy))
                } else {
                    None
                }
            }
            _ => {
                for (i, slot_opt) in self.arenas.iter().enumerate() {
                    if let Some((origin, tile, _)) = *slot_opt {
                        let Vec2 { x: wx, y: wy } = Self::unproject((pos - origin) / tile);
                        if wx >= 0.0
                            && wx < DUAL_COLS as f32
                            && wy >= 0.0
                            && wy < DUAL_ROWS as f32
                        {
                            return Some((PlayerId(i as u8), wx, wy));
                        }
                    }
                }
                None
            }
        }
    }
}

enum DepthItem<'a> {
    Prop {
        arena: PlayerId,
        wx: f32,
        wy: f32,
        kind_idx: usize,
        scale: f32,
        flip: bool,
    },
    Tower {
        tower: &'a Tower,
        is_selected: bool,
        in_overdrive: bool,
    },
    Unit {
        unit: &'a EnemyUnit,
    },
    Citadel {
        arena: PlayerId,
        wx: f32,
        wy: f32,
        accent: Color32,
        is_enemy_tint: bool,
    },
}

pub fn draw_battlefield(
    ui: &mut egui::Ui,
    sim: &SimSnapshot,
    assets: &GameAssets,
    input: &CanvasInput,
) -> CanvasOutput {
    let mut out = CanvasOutput::default();
    let avail = ui.available_rect_before_wrap();
    let (response, painter) = ui.allocate_painter(avail.size(), Sense::click());
    let rect = response.rect;
    let pal = sim.theme.palette();

    // Deep abyssal water / cliff valley backdrop with subtle animated water shimmer
    let mut backdrop = Mesh::default();
    let top_col = Color32::from_rgb(10, 22, 36);
    let bot_col = Color32::from_rgb(6, 13, 23);
    for (position, color) in [
        (rect.left_top(), top_col),
        (rect.right_top(), Color32::from_rgb(13, 29, 46)),
        (rect.right_bottom(), bot_col),
        (rect.left_bottom(), bot_col),
    ] {
        backdrop.colored_vertex(position, color);
    }
    backdrop.add_triangle(0, 1, 2);
    backdrop.add_triangle(0, 2, 3);
    painter.add(Shape::mesh(backdrop));

    let xf = ArenaTransform::from_rect(sim, rect, input.local_player);

    // Subtle water shimmer ripples around the main arena plateau
    if let Some(main_z) = xf.right_main_zone {
        let wave_col = Color32::from_rgba_unmultiplied(80, 165, 220, 18);
        for k in 0..8 {
            let phase = (input.ui_time * 0.45 + k as f32 * 0.37).sin();
            let y = main_z.top() + (k as f32 + 0.5) * (main_z.height() / 8.0);
            let x_off = phase * 24.0;
            let x0 = main_z.left() + (k % 3) as f32 * 90.0 + x_off;
            let w = 65.0 + (k % 4) as f32 * 25.0;
            painter.line_segment(
                [Pos2::new(x0, y), Pos2::new(x0 + w, y - w * 0.14)],
                Stroke::new(1.5_f32, wave_col),
            );
        }
    }

    let hover_pos = response
        .hover_pos()
        .or(input.pointer_pos.filter(|pos| rect.contains(*pos)));
    let hovered_world = hover_pos.and_then(|p| xf.screen_to_world(p));
    out.hovered_world = hovered_world;

    if response.secondary_clicked() {
        out.right_clicked = true;
    }

    // Left observation sidebar framing in multi-arena modes
    if let (Some(left_z), Some(right_z)) = (xf.left_grid_zone, xf.right_main_zone) {
        let div_x = (left_z.right() + right_z.left()) * 0.5;
        painter.rect_filled(
            Rect::from_min_max(rect.min, Pos2::new(div_x, rect.bottom())),
            0.0,
            Color32::from_rgba_unmultiplied(7, 15, 26, 150),
        );
        painter.line_segment(
            [Pos2::new(div_x, left_z.top() + 6.0), Pos2::new(div_x, left_z.bottom() - 6.0)],
            Stroke::new(1.4_f32, BORDER_SUBTLE),
        );
        let left_title = format!("СОПЕРНИКИ ({})", sim.players.len().saturating_sub(1));
        painter.text(
            Pos2::new(left_z.center().x, left_z.top() + 9.0),
            Align2::CENTER_CENTER,
            left_title,
            FontId::proportional(11.5),
            Color32::from_rgb(156, 178, 206),
        );
    }

    // 1. Draw Plateau, Grass Terrain Tiles, and Textured Stone Roads
    let mut spawn_portals: Vec<(PlayerId, f32, f32, f32)> = Vec::new();
    match sim.mode {
        GameMode::PvpSend | GameMode::RaceSurvival | GameMode::ChaosRandom => {
            for p_state in &sim.players {
                let is_local = p_state.id == xf.local_player;
                let is_target = !is_local && input.target_opponent == Some(p_state.id);
                let is_hovered_opp = !is_local
                    && matches!(sim.mode, GameMode::PvpSend | GameMode::ChaosRandom)
                    && input.active_build.is_none()
                    && hovered_world.map_or(false, |(id, _, _)| id == p_state.id);
                draw_dual_board_base(
                    &painter,
                    xf,
                    p_state.id,
                    sim,
                    assets,
                    &pal,
                    is_local,
                    is_target,
                    is_hovered_opp,
                );
                let route = dual_waypoints(sim.layout, p_state.id);
                let tile = xf.arena_tile(p_state.id);
                spawn_portals.push((p_state.id, route[0].0, route[0].1, tile * 0.36));
            }
        }
        GameMode::TugOfWar => {
            draw_tug_board_base(&painter, xf, sim, assets, &pal);
        }
    }

    for (arena, sx, sy, rad) in spawn_portals {
        let pos = xf.world_to_screen(arena, sx, sy);
        draw_spawn_portal(&painter, pos, rad, sim.elapsed);
    }

    // 2. Depth-Sorted Props, Towers, Units, and Citadels per Arena
    let mut arenas_to_draw: Vec<PlayerId> = if sim.mode == GameMode::TugOfWar {
        vec![PlayerId::P1]
    } else {
        sim.players.iter().map(|p| p.id).collect()
    };
    // Ensure main right arena draws after sidebar minimaps
    arenas_to_draw.sort_by_key(|a| (*a == xf.local_player) as u8);

    for arena in arenas_to_draw {
        let Some((_, tile, is_main)) = xf.arena_slot(arena) else {
            continue;
        };
        let mut items: Vec<(f32, DepthItem<'_>)> = Vec::new();

        // Outer border decorative pines on main arenas only (never inside playable area)
        if is_main || sim.mode == GameMode::TugOfWar {
            let (bw, bh) = if sim.mode == GameMode::TugOfWar {
                (TUG_COLS as f32, TUG_ROWS as f32)
            } else {
                (DUAL_COLS as f32, DUAL_ROWS as f32)
            };
            collect_border_props(sim.layout, arena, bw, bh, &mut items);
        }

        // Towers in this arena
        for tower in &sim.towers {
            let belongs = if sim.mode == GameMode::TugOfWar {
                arena == PlayerId::P1
            } else {
                tower.owner == arena
            };
            if !belongs {
                continue;
            }
            let is_selected = input.selected_tower_id == Some(tower.id);
            let in_overdrive = sim
                .players
                .get(tower.owner.index())
                .map_or(false, |p| p.overdrive_timer > 0.0);
            items.push((
                tower.x + tower.y,
                DepthItem::Tower {
                    tower,
                    is_selected,
                    in_overdrive,
                },
            ));
        }

        // Units in this arena
        for unit in &sim.units {
            let belongs = if sim.mode == GameMode::TugOfWar {
                arena == PlayerId::P1
            } else {
                unit.target_player == arena
            };
            if !belongs {
                continue;
            }
            items.push((unit.x + unit.y, DepthItem::Unit { unit }));
        }

        // Citadel(s)
        if sim.mode == GameMode::TugOfWar {
            for (side, x, accent) in [(0, 0.5, pal.p1_accent), (1, 17.5, pal.p2_accent)] {
                if let Some(p) = sim.players.iter().find(|p| p.id.tug_side() == side) {
                    items.push((
                        x + 5.0,
                        DepthItem::Citadel {
                            arena: PlayerId::P1,
                            wx: x,
                            wy: 5.0,
                            accent,
                            is_enemy_tint: side != xf.local_player.tug_side(),
                        },
                    ));
                    let _ = p;
                }
            }
        } else {
            let route = dual_waypoints(sim.layout, arena);
            let (cx, cy) = route[route.len() - 1];
            let is_local = arena == xf.local_player;
            let accent = if !is_local && input.target_opponent == Some(arena) {
                ACCENT_GOLD
            } else if is_local {
                pal.p1_accent
            } else {
                arena.color()
            };
            items.push((
                cx + cy,
                DepthItem::Citadel {
                    arena,
                    wx: cx,
                    wy: cy,
                    accent,
                    is_enemy_tint: !is_local,
                },
            ));
        }

        // Painter's algorithm sort: back (small x+y) to front (large x+y)
        items.sort_by(|a, b| a.0.total_cmp(&b.0));

        // Ground selection rings & overdrive under sprites
        for (_, item) in &items {
            if let DepthItem::Tower {
                tower,
                is_selected,
                in_overdrive,
            } = item
            {
                let c = xf.world_to_screen(tower.owner, tower.x, tower.y);
                let t_tile = xf.arena_tile(tower.owner);
                if *in_overdrive {
                    let pulse = 0.88 + 0.12 * (sim.elapsed * 12.0).sin();
                    painter.add(Shape::convex_polygon(
                        ArenaTransform::ground_disk(c, t_tile * 0.56 * pulse),
                        Color32::from_rgba_unmultiplied(34, 211, 238, 22),
                        Stroke::new(1.8_f32, Color32::from_rgb(34, 211, 238)),
                    ));
                }
                if *is_selected {
                    let pulse = 1.0 + 0.06 * (sim.elapsed * 6.0).sin();
                    painter.add(Shape::convex_polygon(
                        ArenaTransform::ground_disk(c, t_tile * 0.55 * pulse),
                        Color32::from_rgba_unmultiplied(255, 255, 255, 24),
                        Stroke::new(2.2_f32, Color32::WHITE),
                    ));
                }
            }
        }

        // Render sorted sprites back-to-front
        for (_, item) in items {
            match item {
                DepthItem::Prop {
                    arena,
                    wx,
                    wy,
                    kind_idx,
                    scale,
                    flip,
                } => {
                    draw_prop_pine(&painter, xf, arena, wx, wy, kind_idx, scale, flip, assets);
                }
                DepthItem::Tower {
                    tower,
                    is_selected,
                    in_overdrive,
                } => {
                    draw_tower(
                        &painter,
                        xf,
                        tower,
                        sim.theme,
                        &pal,
                        assets,
                        is_selected,
                        in_overdrive,
                        sim.elapsed,
                    );
                }
                DepthItem::Unit { unit } => {
                    draw_unit(&painter, xf, unit, sim.theme, &pal, assets);
                }
                DepthItem::Citadel {
                    arena,
                    wx,
                    wy,
                    accent,
                    is_enemy_tint,
                } => {
                    let c = xf.world_to_screen(arena, wx, wy);
                    draw_citadel(
                        &painter,
                        c,
                        tile,
                        accent,
                        is_enemy_tint,
                        assets.citadel(sim.theme),
                        input.ui_time,
                    );
                }
            }
        }
    }

    // 3. Projectiles & Visual Effects
    for proj in &sim.projectiles {
        if xf.arena_slot(proj.target_arena).is_none() {
            continue;
        }
        draw_projectile(&painter, xf, proj, sim.theme, &pal);
    }

    for eff in &sim.effects {
        draw_effect(&painter, xf, eff, &pal);
    }

    // 4. Overlay Pass: Range Circles, Selection Rings, Level Pips, HP Bars, Drops, Floating Text, Placement Ghost
    if let Some(sel_id) = input.selected_tower_id {
        if let Some(t) = sim.towers.iter().find(|t| t.id == sel_id) {
            let arena = t.owner;
            let tile = xf.arena_tile(arena);
            let center = xf.world_to_screen(arena, t.x, t.y);
            if arena == xf.local_player {
                out.selected_tower_screen = Some((center, tile));
            }
            let stats = t.kind.stats(t.level);
            let tier = sim.players[arena.index()].research_tier;
            let r_px = stats.range * crate::model::research_range_mult(tier) * tile;
            let col = pal.tower_colors[t.kind.index()];
            painter.add(Shape::convex_polygon(
                ArenaTransform::ground_disk(center, r_px),
                Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 24),
                Stroke::new(2.0_f32, col),
            ));
        }
    }

    // Tower level pips overlay
    for tower in &sim.towers {
        if xf.arena_slot(tower.owner).is_none() {
            continue;
        }
        let tile = xf.arena_tile(tower.owner);
        if tile < 13.0 {
            continue;
        }
        let center = xf.world_to_screen(tower.owner, tower.x, tower.y);
        let tex = assets.iso_tower(sim.theme, tower.kind);
        let t_sz = tex.size_vec2();
        let aspect = t_sz.y / t_sz.x.max(1.0);
        let scale_lv = match tower.level {
            1 => 0.92,
            2 => 0.96,
            3 => 1.00,
            4 => 1.05,
            _ => 1.10,
        };
        let sprite_h = tile * 1.25 * scale_lv * aspect;
        let top_y = center.y + tile * 0.25 - sprite_h - 4.0;
        let pip_spacing = (tile * 0.14).clamp(3.5, 6.4);
        let pip_r = (tile * 0.055).clamp(1.6, 2.6);
        for lv in 0..tower.level {
            let offset_x = (lv as f32 - (tower.level as f32 - 1.0) * 0.5) * pip_spacing;
            let pip = Pos2::new(center.x + offset_x, top_y);
            painter.circle_filled(pip, pip_r + 0.9, Color32::from_rgb(12, 18, 28));
            let star_col = if tower.level == 5 {
                Color32::from_rgb(251, 191, 36)
            } else if tower.level >= 4 {
                Color32::from_rgb(56, 189, 248)
            } else {
                Color32::from_rgb(250, 204, 21)
            };
            painter.circle_filled(pip, pip_r, star_col);
        }
    }

    // Unit HP bars overlay
    for unit in &sim.units {
        if xf.arena_slot(unit.target_player).is_none() {
            continue;
        }
        if unit.hp < unit.max_hp
            || matches!(
                unit.kind,
                UnitKind::Boss | UnitKind::Tank | UnitKind::Specter | UnitKind::Healer
            )
        {
            let tile = xf.arena_tile(unit.target_player);
            let pos = xf.world_to_screen(unit.target_player, unit.x, unit.y);
            let mult = match unit.kind {
                UnitKind::Boss => 1.6,
                UnitKind::Swarm => 0.7,
                _ => 1.0,
            };
            let tex = assets.unit_sprite(sim.theme, unit.kind);
            let sz = tex.size_vec2();
            let aspect = sz.y / sz.x.max(1.0);
            let sprite_h = tile * 0.55 * mult * aspect;
            let bw = (tile * 0.55 * mult).max(12.0);
            let bh = (tile * 0.095).clamp(2.5, 4.5);
            let bar_rect = Rect::from_center_size(
                Pos2::new(pos.x, pos.y + tile * 0.10 - sprite_h - 4.0),
                Vec2::new(bw, bh),
            );
            painter.rect_filled(bar_rect, 1.5, Color32::from_rgb(10, 14, 22));
            let frac = (unit.hp / unit.max_hp.max(1.0)).clamp(0.0, 1.0);
            let hp_col = if frac > 0.5 {
                Color32::from_rgb(74, 222, 128)
            } else if frac > 0.25 {
                Color32::from_rgb(250, 204, 21)
            } else {
                Color32::from_rgb(248, 113, 113)
            };
            painter.rect_filled(
                Rect::from_min_size(
                    bar_rect.min + Vec2::splat(0.5),
                    Vec2::new((bw - 1.0) * frac, (bh - 1.0).max(1.2)),
                ),
                1.0,
                hp_col,
            );
        }
    }

    // Citadel HP bars overlay
    if sim.mode == GameMode::TugOfWar {
        for (side, x, accent) in [(0, 0.5, pal.p1_accent), (1, 17.5, pal.p2_accent)] {
            if let Some(p) = sim.players.iter().find(|p| p.id.tug_side() == side) {
                let c = xf.world_to_screen(PlayerId::P1, x, 5.0);
                draw_citadel_hp_bar(&painter, c, xf.tug_tile, accent, p.hp, p.max_hp, assets.citadel(sim.theme));
            }
        }
    } else {
        for p in &sim.players {
            let Some((_, tile, _)) = xf.arena_slot(p.id) else {
                continue;
            };
            let route = dual_waypoints(sim.layout, p.id);
            let (cx, cy) = route[route.len() - 1];
            let c = xf.world_to_screen(p.id, cx, cy);
            let accent = if p.id != xf.local_player && input.target_opponent == Some(p.id) {
                ACCENT_GOLD
            } else {
                p.id.color()
            };
            draw_citadel_hp_bar(&painter, c, tile, accent, p.hp, p.max_hp, assets.citadel(sim.theme));
        }
    }

    // Interactive Supply Drops
    for drop in &sim.supply_drops {
        if xf.arena_slot(drop.arena).is_none() {
            continue;
        }
        let is_hovered = drop.arena == xf.local_player
            && hovered_world.map_or(false, |(ho, wx, wy)| {
                ho == xf.local_player
                    && ((drop.x - wx).powi(2) + (drop.y - wy).powi(2) <= 0.52_f32.powi(2))
            });
        draw_supply_drop(&painter, xf, drop, input.ui_time, is_hovered);
    }

    // Floating Texts
    for ft in &sim.floating_texts {
        let tile = xf.arena_tile(ft.arena);
        if ft.arena != xf.local_player && tile < 18.0 {
            continue;
        }
        let pos = xf.world_to_screen(ft.arena, ft.x, ft.y);
        let alpha = ((ft.ttl.min(0.6) / 0.6) * 255.0) as u8;
        let col = match ft.kind {
            FloatingKind::Gold => Color32::from_rgba_unmultiplied(250, 204, 21, alpha),
            FloatingKind::Damage => Color32::from_rgba_unmultiplied(248, 113, 113, alpha),
            FloatingKind::Info => Color32::from_rgba_unmultiplied(125, 211, 252, alpha),
        };
        let font_sz = (tile * 0.32).clamp(9.0, 16.0);
        painter.text(
            pos + Vec2::new(1.0, 1.0),
            Align2::CENTER_CENTER,
            &ft.text,
            FontId::proportional(font_sz),
            Color32::from_rgba_unmultiplied(0, 0, 0, alpha / 2),
        );
        painter.text(pos, Align2::CENTER_CENTER, &ft.text, FontId::proportional(font_sz), col);
    }

    // Eliminated dim overlays
    if sim.mode != GameMode::TugOfWar {
        for p_state in &sim.players {
            if !p_state.eliminated {
                continue;
            }
            if let Some(b_rect) = xf.arena_board_rect(p_state.id) {
                let corners = xf.corners(p_state.id, DUAL_COLS as f32, DUAL_ROWS as f32);
                painter.add(Shape::convex_polygon(
                    corners.to_vec(),
                    Color32::from_rgba_unmultiplied(8, 12, 22, 165),
                    Stroke::NONE,
                ));
                let sz = (xf.arena_tile(p_state.id) * 0.72).clamp(12.0, 24.0);
                painter.text(
                    b_rect.center(),
                    Align2::CENTER_CENTER,
                    "ВЫБЫЛ",
                    FontId::proportional(sz),
                    Color32::from_rgb(248, 113, 113),
                );
            }
        }
    }

    // Build Exclusion Guides + Placement Ghost Preview (overlay)
    if let Some(build_kind) = input.active_build {
        let local_tile = xf.arena_tile(xf.local_player);
        let warn_col = Color32::from_rgba_unmultiplied(248, 113, 113, 28);
        let warn_edge = Color32::from_rgba_unmultiplied(248, 113, 113, 80);
        if sim.mode != GameMode::TugOfWar {
            let road_pts: Vec<Pos2> = dual_waypoints(sim.layout, xf.local_player)
                .into_iter()
                .map(|(wx, wy)| xf.world_to_screen(xf.local_player, wx, wy))
                .collect();
            if road_pts.len() >= 2 {
                painter.add(Shape::line(
                    road_pts,
                    Stroke::new(ROAD_CLEARANCE * 2.0 * local_tile, warn_col),
                ));
            }
        }
        for t in &sim.towers {
            if t.owner == xf.local_player {
                let c = xf.world_to_screen(t.owner, t.x, t.y);
                let ex_r = TOWER_MIN_SPACING * local_tile;
                painter.add(Shape::convex_polygon(
                    ArenaTransform::ground_disk(c, ex_r),
                    warn_col,
                    Stroke::new(1.0_f32, warn_edge),
                ));
            }
        }

        if let Some((h_owner, wx, wy)) = hovered_world {
            let tile = xf.arena_tile(h_owner);
            let center = xf.world_to_screen(h_owner, wx, wy);
            let footprint_r = TOWER_RADIUS * tile;
            let owned_count = sim
                .towers
                .iter()
                .filter(|t| t.owner == xf.local_player)
                .count();
            let req_cost = if sim.mode == GameMode::ChaosRandom {
                TowerKind::chaos_roll_cost(owned_count, sim.wave.max(1))
            } else {
                build_kind.dynamic_build_cost(owned_count, sim.wave.max(1))
            };
            let affordable = input.local_gold >= req_cost;
            let placement_res = if h_owner != xf.local_player {
                Err("Территория соперника!")
            } else if owned_count >= MAX_TOWERS_PER_PLAYER {
                Err("Лимит: 20 башен на игрока")
            } else {
                check_free_placement(sim.mode, sim.layout, h_owner, wx, wy, &sim.towers)
            };
            let is_valid = placement_res.is_ok() && affordable;
            let ring_col = if is_valid {
                Color32::from_rgb(74, 222, 128)
            } else {
                Color32::from_rgb(248, 113, 113)
            };

            let tier = sim.players[xf.local_player.index()].research_tier;
            let r_px = build_kind.stats(1).range * crate::model::research_range_mult(tier) * tile;
            painter.add(Shape::convex_polygon(
                ArenaTransform::ground_disk(center, r_px),
                Color32::from_rgba_unmultiplied(ring_col.r(), ring_col.g(), ring_col.b(), 22),
                Stroke::new(
                    1.6_f32,
                    Color32::from_rgba_unmultiplied(ring_col.r(), ring_col.g(), ring_col.b(), 170),
                ),
            ));

            painter.add(Shape::convex_polygon(
                ArenaTransform::ground_disk(center, footprint_r),
                Color32::from_rgba_unmultiplied(ring_col.r(), ring_col.g(), ring_col.b(), 70),
                Stroke::new(2.2_f32, ring_col),
            ));

            let ghost_tint = if is_valid {
                Color32::from_rgba_unmultiplied(255, 255, 255, 195)
            } else {
                Color32::from_rgba_unmultiplied(255, 110, 110, 160)
            };
            let tex = assets.iso_tower(sim.theme, build_kind);
            let sz = tex.size_vec2();
            let w = tile * 1.15;
            let h = w * (sz.y / sz.x.max(1.0));
            let bottom = center + Vec2::new(0.0, tile * 0.25);
            let rect = Rect::from_min_size(Pos2::new(bottom.x - w * 0.5, bottom.y - h), Vec2::new(w, h));
            painter.image(tex.id(), rect, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), ghost_tint);

            if let Err(reason) = placement_res {
                painter.text(
                    center - Vec2::new(0.0, footprint_r + 14.0),
                    Align2::CENTER_CENTER,
                    reason,
                    FontId::proportional(11.5),
                    Color32::from_rgb(252, 165, 165),
                );
            } else if !affordable {
                let lbl = format!("Нужно {} зол.", req_cost);
                painter.text(
                    center - Vec2::new(0.0, footprint_r + 14.0),
                    Align2::CENTER_CENTER,
                    lbl,
                    FontId::proportional(11.5),
                    Color32::from_rgb(252, 165, 165),
                );
            } else {
                let lbl = format!("{} зол.", req_cost);
                painter.text(
                    center - Vec2::new(0.0, footprint_r + 14.0),
                    Align2::CENTER_CENTER,
                    lbl,
                    FontId::proportional(11.5),
                    Color32::from_rgb(134, 239, 172),
                );
            }
        }
    }

    // 5. Handle Click (preserve input mapping)
    if response.clicked() {
        if input.active_build.is_none()
            && matches!(sim.mode, GameMode::PvpSend | GameMode::ChaosRandom)
        {
            out.clicked_opponent = hover_pos.and_then(|position| {
                sim.players
                    .iter()
                    .find(|player| {
                        player.id != xf.local_player
                            && !player.eliminated
                            && xf.arena_board_rect(player.id).is_some_and(|board| {
                                let card = Rect::from_min_max(
                                    board.min - Vec2::new(4.0, 20.0),
                                    board.max + Vec2::new(4.0, xf.arena_tile(player.id) * 0.92 + 4.0),
                                );
                                card.contains(position)
                            })
                    })
                    .map(|player| player.id)
            });
            if out.clicked_opponent.is_some() {
                return out;
            }
        }
        if let Some((owner, wx, wy)) = hovered_world {
            let hit_drop = if owner == xf.local_player {
                let d_r_sq = 0.52_f32.powi(2);
                sim.supply_drops
                    .iter()
                    .find(|d| d.arena == owner && ((d.x - wx).powi(2) + (d.y - wy).powi(2) <= d_r_sq))
            } else {
                None
            };
            if let Some(d) = hit_drop {
                out.clicked_drop_id = Some(d.id);
            } else if owner != xf.local_player
                && matches!(sim.mode, GameMode::PvpSend | GameMode::ChaosRandom)
                && input.active_build.is_none()
            {
                let is_alive = sim
                    .players
                    .get(owner.index())
                    .map_or(false, |p| !p.eliminated);
                if is_alive {
                    out.clicked_opponent = Some(owner);
                }
            } else {
                let hit_r_sq = (TOWER_RADIUS + 0.08).powi(2);
                let hit_tower = sim.towers.iter().find(|t| {
                    t.owner == owner && ((t.x - wx).powi(2) + (t.y - wy).powi(2) <= hit_r_sq)
                });
                if let Some(t) = hit_tower {
                    out.clicked_tower_id = Some(t.id);
                } else {
                    out.clicked_world = Some((owner, wx, wy));
                }
            }
        }
    }

    out
}

fn collect_border_props<'a>(
    layout: MapLayout,
    arena: PlayerId,
    bw: f32,
    bh: f32,
    items: &mut Vec<(f32, DepthItem<'a>)>,
) {
    let layout_seed = match layout {
        MapLayout::Snake => 17_u32,
        MapLayout::Spiral => 53_u32,
        MapLayout::Zigzag => 97_u32,
    };
    let base_seed = layout_seed.wrapping_add(arena.0 as u32 * 31);
    let mut spots = Vec::new();
    let step = 1.65_f32;
    let mut k = 0.7_f32;
    while k < bw - 0.5 {
        spots.push((k, -0.42));
        k += step;
    }
    let mut k = 0.7_f32;
    while k < bh - 0.5 {
        spots.push((-0.42, k));
        k += step;
    }
    let mut k = 1.0_f32;
    while k < bh - 2.2 {
        spots.push((bw + 0.22, k));
        k += step * 1.2;
    }
    let mut k = 1.0_f32;
    while k < bw - 2.2 {
        spots.push((k, bh + 0.22));
        k += step * 1.2;
    }

    for (idx, (wx, wy)) in spots.into_iter().enumerate() {
        let h = base_seed.wrapping_add((idx as u32).wrapping_mul(2654435761));
        if h % 5 == 0 {
            continue;
        }
        let jx = ((h % 100) as f32 / 100.0 - 0.5) * 0.28;
        let jy = (((h >> 8) % 100) as f32 / 100.0 - 0.5) * 0.28;
        let kind_idx = ((h >> 16) as usize) % 3;
        let scale = 0.85 + (((h >> 20) % 35) as f32) / 100.0;
        let flip = (h & 1) == 1;
        let px = wx + jx;
        let py = wy + jy;
        items.push((
            px + py,
            DepthItem::Prop {
                arena,
                wx: px,
                wy: py,
                kind_idx,
                scale,
                flip,
            },
        ));
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_dual_board_base(
    painter: &Painter,
    xf: ArenaTransform,
    arena: PlayerId,
    sim: &SimSnapshot,
    assets: &GameAssets,
    pal: &ThemePalette,
    is_local: bool,
    is_target: bool,
    is_hovered_opp: bool,
) {
    let Some((_, tile, _)) = xf.arena_slot(arena) else {
        return;
    };
    let board = xf.arena_board_rect(arena).expect("active arena");
    let player = &sim.players[arena.index()];
    let p_col = arena.color();
    let accent = if is_target {
        Color32::from_rgb(113, 250, 133)
    } else if is_hovered_opp {
        ACCENT_GOLD
    } else {
        Color32::from_rgb(66, 108, 146)
    };

    if !is_local {
        let card = Rect::from_min_max(
            board.min - Vec2::new(4.0, 20.0),
            board.max + Vec2::new(4.0, tile * 0.92 + 4.0),
        );
        painter.rect_filled(card, 6.0, BG_PANEL);
        painter.rect_stroke(
            card,
            6.0,
            Stroke::new(if is_target || is_hovered_opp { 2.0_f32 } else { 1.1_f32 }, accent),
        );
        let pct = ((player.hp.max(0) as f32 / player.max_hp.max(1) as f32) * 100.0).round() as i32;
        let header = Rect::from_min_max(card.min + Vec2::new(4.0, 2.0), Pos2::new(card.right() - 4.0, board.top() - 2.0));
        let hp_col = if pct > 50 {
            Color32::from_rgb(113, 250, 133)
        } else if pct > 25 {
            ACCENT_GOLD
        } else {
            Color32::from_rgb(248, 113, 113)
        };
        painter.circle_filled(Pos2::new(header.left() + 8.0, header.center().y), 4.0, p_col);
        let name_text = if player.eliminated {
            format!("{} ✕", player.name)
        } else if is_target {
            format!("{} · ЦЕЛЬ", player.name)
        } else {
            player.name.clone()
        };
        let hp_str = format!("{pct}%");
        let name_rect = Rect::from_min_max(
            Pos2::new(header.left() + 16.0, header.top()),
            Pos2::new((header.right() - 38.0).max(header.left() + 30.0), header.bottom()),
        );
        painter.with_clip_rect(name_rect).text(
            name_rect.left_center(),
            Align2::LEFT_CENTER,
            name_text,
            FontId::proportional(10.8),
            if is_target { Color32::WHITE } else { Color32::from_rgb(220, 232, 245) },
        );
        painter.text(
            Pos2::new(header.right() - 3.0, header.center().y),
            Align2::RIGHT_CENTER,
            hp_str,
            FontId::proportional(10.5),
            hp_col,
        );
        // Slim HP bar under card header
        let bar_y = header.bottom() + 1.0;
        let bar_frac = (player.hp.max(0) as f32 / player.max_hp.max(1) as f32).clamp(0.0, 1.0);
        painter.rect_filled(
            Rect::from_min_size(Pos2::new(card.left() + 6.0, bar_y), Vec2::new(card.width() - 12.0, 2.5)),
            1.0,
            Color32::from_rgb(14, 24, 36),
        );
        painter.rect_filled(
            Rect::from_min_size(
                Pos2::new(card.left() + 6.0, bar_y),
                Vec2::new((card.width() - 12.0) * bar_frac, 2.5),
            ),
            1.0,
            hp_col,
        );
    }

    draw_platform(painter, xf, arena, DUAL_COLS, DUAL_ROWS, sim, assets, pal);
    let route = dual_waypoints(sim.layout, arena);
    draw_road_polyline(painter, xf, arena, &route, sim.theme, assets, pal, sim.elapsed);
}

fn draw_tug_board_base(
    painter: &Painter,
    xf: ArenaTransform,
    sim: &SimSnapshot,
    assets: &GameAssets,
    pal: &ThemePalette,
) {
    draw_platform(painter, xf, PlayerId::P1, TUG_COLS, TUG_ROWS, sim, assets, pal);
    for lane in 0..=1 {
        let route = tug_waypoints(lane, PlayerId::P2);
        draw_road_polyline(painter, xf, PlayerId::P1, &route, sim.theme, assets, pal, sim.elapsed);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_platform(
    painter: &Painter,
    xf: ArenaTransform,
    arena: PlayerId,
    width: i32,
    height: i32,
    sim: &SimSnapshot,
    assets: &GameAssets,
    pal: &ThemePalette,
) {
    let tile = xf.arena_tile(arena);
    let corners = xf.corners(arena, width as f32, height as f32);
    let drop = Vec2::new(0.0, tile * 0.90);

    // Plateau drop shadow onto abyssal water
    painter.add(Shape::convex_polygon(
        corners.map(|point| point + drop * 1.28).to_vec(),
        Color32::from_rgba_unmultiplied(2, 6, 14, 150),
        Stroke::NONE,
    ));

    // Two visible rocky cliff faces extruded downward using tex_cliff
    for (idx, (a, b, top_shade, bot_shade)) in [
        (corners[1], corners[2], 200_u8, 86_u8),
        (corners[2], corners[3], 165_u8, 68_u8),
    ]
    .into_iter()
    .enumerate()
    {
        let mut cliff_mesh = Mesh::with_texture(assets.tex_cliff.id());
        let u_span = ((b - a).length() / (tile * 2.4).max(1.0)).max(1.0);
        let top_col = Color32::from_rgb(top_shade, top_shade + 8, top_shade + 16);
        let bot_col = Color32::from_rgb(bot_shade, bot_shade + 8, bot_shade + 16);
        let v_off = idx as f32 * 0.35;
        cliff_mesh.vertices.push(Vertex {
            pos: a,
            uv: Pos2::new(0.0, v_off),
            color: top_col,
        });
        cliff_mesh.vertices.push(Vertex {
            pos: b,
            uv: Pos2::new(u_span, v_off),
            color: top_col,
        });
        cliff_mesh.vertices.push(Vertex {
            pos: b + drop,
            uv: Pos2::new(u_span, v_off + 0.85),
            color: bot_col,
        });
        cliff_mesh.vertices.push(Vertex {
            pos: a + drop,
            uv: Pos2::new(0.0, v_off + 0.85),
            color: bot_col,
        });
        cliff_mesh.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
        painter.add(Shape::mesh(cliff_mesh));
        painter.add(Shape::closed_line(
            vec![a, b, b + drop, a + drop],
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(15, 22, 32, 160)),
        ));
    }

    // Diamond ground surface tiled with tex_grass
    let theme_tint = match sim.theme {
        VisualTheme::SciFi => (200_u8, 222_u8, 206_u8),
        VisualTheme::Fantasy => (220_u8, 245_u8, 198_u8),
        VisualTheme::Military => (222_u8, 214_u8, 178_u8),
    };
    let mut grass_mesh = Mesh::with_texture(assets.tex_grass.id());
    if tile >= 14.0 {
        let uv_scale = 0.42_f32;
        for y in 0..height {
            for x in 0..width {
                let hash = ((x.wrapping_mul(73856093)) ^ (y.wrapping_mul(19349663))).unsigned_abs();
                let jitter = 0.86 + ((hash % 15) as f32) * 0.01;
                let tint = Color32::from_rgb(
                    (theme_tint.0 as f32 * jitter).min(255.0) as u8,
                    (theme_tint.1 as f32 * jitter).min(255.0) as u8,
                    (theme_tint.2 as f32 * jitter).min(255.0) as u8,
                );
                let (fx, fy) = (x as f32, y as f32);
                let base_idx = grass_mesh.vertices.len() as u32;
                for (px, py) in [(fx, fy), (fx + 1.0, fy), (fx + 1.0, fy + 1.0), (fx, fy + 1.0)] {
                    grass_mesh.vertices.push(Vertex {
                        pos: xf.world_to_screen(arena, px, py),
                        uv: Pos2::new(px * uv_scale, py * uv_scale),
                        color: tint,
                    });
                }
                grass_mesh.indices.extend_from_slice(&[
                    base_idx,
                    base_idx + 1,
                    base_idx + 2,
                    base_idx,
                    base_idx + 2,
                    base_idx + 3,
                ]);
            }
        }
    } else {
        let tint = Color32::from_rgb(theme_tint.0, theme_tint.1, theme_tint.2);
        for (idx, pos) in corners.iter().enumerate() {
            let (u, v) = [(0.0, 0.0), (3.5, 0.0), (3.5, 3.5), (0.0, 3.5)][idx];
            grass_mesh.vertices.push(Vertex {
                pos: *pos,
                uv: Pos2::new(u, v),
                color: tint,
            });
        }
        grass_mesh.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
    }
    painter.add(Shape::mesh(grass_mesh));

    // Terrain details inside clipped diamond (no trees inside playable ground; subtle terrain details only)
    if tile >= 14.0 {
        let clipped = painter.with_clip_rect(Rect::from_points(&corners));
        draw_continuous_terrain(
            &clipped,
            xf,
            sim.mode,
            sim.layout,
            arena,
            width as f32,
            height as f32,
            sim.theme,
            pal,
            sim.elapsed,
        );
    }

    // Crisp illuminated back cliff edges & dark front overhang rim
    painter.line_segment(
        [corners[3], corners[0]],
        Stroke::new(1.5_f32, Color32::from_rgba_unmultiplied(150, 190, 210, 80)),
    );
    painter.line_segment(
        [corners[0], corners[1]],
        Stroke::new(1.5_f32, Color32::from_rgba_unmultiplied(150, 190, 210, 80)),
    );
    painter.line_segment(
        [corners[1], corners[2]],
        Stroke::new(2.0_f32, Color32::from_rgba_unmultiplied(36, 48, 42, 220)),
    );
    painter.line_segment(
        [corners[2], corners[3]],
        Stroke::new(2.0_f32, Color32::from_rgba_unmultiplied(36, 48, 42, 220)),
    );
}

fn draw_continuous_terrain(
    painter: &Painter,
    xf: ArenaTransform,
    mode: GameMode,
    layout: MapLayout,
    arena: PlayerId,
    width_units: f32,
    height_units: f32,
    theme: VisualTheme,
    _pal: &ThemePalette,
    elapsed: f32,
) {
    let tile = xf.arena_tile(arena);
    let count = (width_units * 3.4) as i32;
    for i in 0..count {
        let seed1 = (i.wrapping_mul(2654435761_u32 as i32)).wrapping_add(1013904223);
        let seed2 = (i.wrapping_mul(1597334677)).wrapping_add(3812015801_u32 as i32);
        let u1 = ((seed1.unsigned_abs() % 1000) as f32) / 1000.0;
        let u2 = ((seed2.unsigned_abs() % 1000) as f32) / 1000.0;

        let wx = 0.5 + u1 * (width_units - 1.0);
        let wy = 0.5 + u2 * (height_units - 1.0);
        let pos = xf.world_to_screen(arena, wx, wy);

        if dist_to_roads(mode, layout, arena, wx, wy) < ROAD_CLEARANCE + 0.12 {
            continue;
        }
        if mode == GameMode::TugOfWar && !(1.2..=16.8).contains(&wx) {
            continue;
        }

        let prop_kind = i % 7;
        match theme {
            VisualTheme::SciFi if prop_kind == 1 || prop_kind == 4 => {
                let s = tile * 0.28;
                let col = Color32::from_rgba_unmultiplied(56, 189, 248, 38);
                let b = pos + Vec2::new(s, 0.0);
                let c = b + Vec2::new(0.0, s * 0.65);
                painter.line_segment([pos, b], Stroke::new(1.1_f32, col));
                painter.line_segment([b, c], Stroke::new(1.1_f32, col));
                let pkt_t = (elapsed * 0.8 + i as f32 * 0.27) % 1.0;
                let pkt_pos = if pkt_t < 0.6 {
                    pos.lerp(b, pkt_t / 0.6)
                } else {
                    b.lerp(c, (pkt_t - 0.6) / 0.4)
                };
                painter.circle_filled(pkt_pos, (tile * 0.032).max(1.1), Color32::from_rgb(165, 243, 252));
            }
            VisualTheme::Fantasy if prop_kind == 2 => {
                painter.circle_filled(pos, (tile * 0.03).max(1.0), Color32::from_rgb(250, 204, 21));
                painter.circle_filled(
                    pos + Vec2::new(tile * 0.09, tile * 0.06),
                    (tile * 0.025).max(1.0),
                    Color32::from_rgb(165, 243, 252),
                );
            }
            VisualTheme::Military if prop_kind == 2 => {
                let r = tile * 0.13;
                painter.circle_filled(pos, r, Color32::from_rgba_unmultiplied(24, 24, 20, 85));
                painter.circle_stroke(pos, r * 0.9, Stroke::new(0.9_f32, Color32::from_rgba_unmultiplied(120, 114, 92, 65)));
            }
            _ => {}
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_road_polyline(
    painter: &Painter,
    xf: ArenaTransform,
    arena: PlayerId,
    wps: &[(f32, f32)],
    theme: VisualTheme,
    assets: &GameAssets,
    pal: &ThemePalette,
    elapsed: f32,
) {
    let tile = xf.arena_tile(arena);
    let pts: Vec<Pos2> = wps
        .iter()
        .map(|&(x, y)| xf.world_to_screen(arena, x, y))
        .collect();
    if pts.len() < 2 {
        return;
    }

    // Outer embankment / dark kerb shadow
    painter.add(Shape::line(
        pts.clone(),
        Stroke::new(tile * 0.96, Color32::from_rgba_unmultiplied(10, 16, 26, 175)),
    ));

    // Textured stone road surface per segment
    let tint = match theme {
        VisualTheme::SciFi => Color32::from_rgb(190, 208, 228),
        VisualTheme::Fantasy => Color32::from_rgb(218, 202, 178),
        VisualTheme::Military => Color32::from_rgb(185, 192, 188),
    };
    let mut road_mesh = Mesh::with_texture(assets.tex_road.id());
    for w in wps.windows(2) {
        let dx = w[1].0 - w[0].0;
        let dy = w[1].1 - w[0].1;
        let len = (dx * dx + dy * dy).sqrt();
        if len < 0.05 {
            continue;
        }
        let ux = dx / len;
        let uy = dy / len;
        let px = -uy * ROAD_HALF_WIDTH;
        let py = ux * ROAD_HALF_WIDTH;
        let ext = ROAD_HALF_WIDTH * 0.85;
        let a = (w[0].0 - ux * ext, w[0].1 - uy * ext);
        let b = (w[1].0 + ux * ext, w[1].1 + uy * ext);
        let u_len = (len + ext * 2.0) * 0.65;
        let base_idx = road_mesh.vertices.len() as u32;
        for (wx, wy, u, v) in [
            (a.0 + px, a.1 + py, 0.0, 0.0),
            (b.0 + px, b.1 + py, u_len, 0.0),
            (b.0 - px, b.1 - py, u_len, 1.0),
            (a.0 - px, a.1 - py, 0.0, 1.0),
        ] {
            road_mesh.vertices.push(Vertex {
                pos: xf.world_to_screen(arena, wx, wy),
                uv: Pos2::new(u, v),
                color: tint,
            });
        }
        road_mesh.indices.extend_from_slice(&[
            base_idx,
            base_idx + 1,
            base_idx + 2,
            base_idx,
            base_idx + 2,
            base_idx + 3,
        ]);
    }
    painter.add(Shape::mesh(road_mesh));

    // Kerb rails along both edges + soft animated direction chevrons
    if tile >= 12.0 {
        let kerb_col = match theme {
            VisualTheme::SciFi => Color32::from_rgba_unmultiplied(63, 212, 255, 130),
            VisualTheme::Fantasy => Color32::from_rgba_unmultiplied(92, 76, 56, 170),
            VisualTheme::Military => Color32::from_rgba_unmultiplied(212, 168, 48, 125),
        };
        for w in wps.windows(2) {
            let dx = w[1].0 - w[0].0;
            let dy = w[1].1 - w[0].1;
            let len = (dx * dx + dy * dy).sqrt();
            if len < 0.15 {
                continue;
            }
            let ux = dx / len;
            let uy = dy / len;
            let px = -uy * (ROAD_HALF_WIDTH - 0.03);
            let py = ux * (ROAD_HALF_WIDTH - 0.03);
            for sgn in [-1.0_f32, 1.0_f32] {
                let p0 = xf.world_to_screen(arena, w[0].0 + px * sgn, w[0].1 + py * sgn);
                let p1 = xf.world_to_screen(arena, w[1].0 + px * sgn, w[1].1 + py * sgn);
                painter.line_segment([p0, p1], Stroke::new(1.3_f32, kerb_col));
            }
        }
    }

    let phase = (elapsed * 1.35) % 1.0;
    let mark_col = Color32::from_rgba_unmultiplied(
        pal.road_marking.r(),
        pal.road_marking.g(),
        pal.road_marking.b(),
        90,
    );
    for w in wps.windows(2) {
        let dx = w[1].0 - w[0].0;
        let dy = w[1].1 - w[0].1;
        let len = (dx * dx + dy * dy).sqrt();
        if len < 0.25 {
            continue;
        }
        let ang = dy.atan2(dx);
        let world_dir = Vec2::new(ang.cos(), ang.sin());
        let dir = ArenaTransform::project(world_dir);
        let perp = ArenaTransform::project(Vec2::new(-world_dir.y, world_dir.x));
        let steps = (len / 1.25).floor() as i32;
        for s in 0..=steps {
            let t = ((s as f32 + phase) / (steps as f32 + 1.0)).clamp(0.0, 1.0);
            let p = xf.world_to_screen(arena, w[0].0 + dx * t, w[0].1 + dy * t);
            let tip = p + dir * (tile * 0.11);
            let l = p - dir * (tile * 0.05) + perp * (tile * 0.09);
            let r = p - dir * (tile * 0.05) - perp * (tile * 0.09);
            let mw = (tile * 0.04).clamp(1.0, 1.8);
            painter.line_segment([l, tip], Stroke::new(mw, mark_col));
            painter.line_segment([r, tip], Stroke::new(mw, mark_col));
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_prop_pine(
    painter: &Painter,
    xf: ArenaTransform,
    arena: PlayerId,
    wx: f32,
    wy: f32,
    kind_idx: usize,
    scale: f32,
    flip: bool,
    assets: &GameAssets,
) {
    let tile = xf.arena_tile(arena);
    let center = xf.world_to_screen(arena, wx, wy);
    painter.add(Shape::convex_polygon(
        ArenaTransform::ground_disk(center + Vec2::new(tile * 0.08, tile * 0.10), tile * 0.36 * scale),
        Color32::from_rgba_unmultiplied(0, 0, 0, 90),
        Stroke::NONE,
    ));
    let tex = &assets.props[kind_idx % assets.props.len()];
    let sz = tex.size_vec2();
    let w = tile * 0.92 * scale;
    let h = w * (sz.y / sz.x.max(1.0));
    let bottom = center + Vec2::new(0.0, tile * 0.18);
    let rect = Rect::from_min_size(Pos2::new(bottom.x - w * 0.5, bottom.y - h), Vec2::new(w, h));
    let uv = if flip {
        Rect::from_min_max(Pos2::new(1.0, 0.0), Pos2::new(0.0, 1.0))
    } else {
        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0))
    };
    painter.image(tex.id(), rect, uv, Color32::WHITE);
}

fn draw_spawn_portal(painter: &Painter, center: Pos2, radius: f32, elapsed: f32) {
    let pulse = 1.0 + 0.12 * (elapsed * 4.5).sin();
    painter.circle_filled(
        center,
        radius * 1.35 * pulse,
        Color32::from_rgba_unmultiplied(245, 158, 11, 52),
    );
    painter.circle_filled(center, radius * 0.92, Color32::from_rgb(28, 14, 18));
    painter.circle_stroke(
        center,
        radius * 0.95,
        Stroke::new((radius * 0.16).clamp(1.2, 2.4), Color32::from_rgb(245, 158, 11)),
    );
    for k in 0..3 {
        let ang = elapsed * 2.8 + (k as f32) * (std::f32::consts::TAU / 3.0);
        let orb = center + Vec2::new(ang.cos(), ang.sin()) * (radius * 0.70);
        painter.circle_filled(orb, (radius * 0.14).max(1.8), Color32::from_rgb(253, 224, 71));
    }
    painter.circle_filled(center, radius * 0.44, Color32::from_rgb(251, 146, 60));
    painter.circle_filled(center, radius * 0.22, Color32::from_rgb(254, 249, 195));
}

fn draw_citadel(
    painter: &Painter,
    center: Pos2,
    tile: f32,
    accent: Color32,
    is_enemy_tint: bool,
    tex: &TextureHandle,
    elapsed: f32,
) {
    // Ground contact shadow + shield ring
    painter.add(Shape::convex_polygon(
        ArenaTransform::ground_disk(center + Vec2::new(tile * 0.12, tile * 0.16), tile * 0.95),
        Color32::from_rgba_unmultiplied(0, 0, 0, 115),
        Stroke::NONE,
    ));
    let pulse = 0.65 + 0.35 * (elapsed * 3.0).sin();
    painter.add(Shape::convex_polygon(
        ArenaTransform::ground_disk(center, tile * 1.02),
        Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), (40.0 * pulse) as u8),
        Stroke::new((tile * 0.045).clamp(1.1, 2.2), accent),
    ));

    let sz = tex.size_vec2();
    let w = tile * 2.0;
    let h = w * (sz.y / sz.x.max(1.0));
    let bottom = center + Vec2::new(0.0, tile * 0.38);
    let rect = Rect::from_min_size(Pos2::new(bottom.x - w * 0.5, bottom.y - h), Vec2::new(w, h));
    let tint = if is_enemy_tint {
        Color32::from_rgb(255, 165, 165)
    } else {
        Color32::WHITE
    };
    painter.image(
        tex.id(),
        rect,
        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
        tint,
    );

    // Beacon light beam rising from the citadel reactor core
    let beam_base = Pos2::new(center.x, bottom.y - h * 0.72);
    let beam_top = beam_base - Vec2::new(0.0, tile * 1.55);
    let beam_col = if is_enemy_tint {
        Color32::from_rgb(248, 113, 113)
    } else {
        accent
    };
    for (width, alpha) in [(tile * 0.36, 26), (tile * 0.13, 86), (tile * 0.042, 225)] {
        painter.line_segment(
            [beam_base, beam_top],
            Stroke::new(
                width,
                Color32::from_rgba_unmultiplied(beam_col.r(), beam_col.g(), beam_col.b(), alpha),
            ),
        );
    }
}

fn draw_citadel_hp_bar(
    painter: &Painter,
    center: Pos2,
    tile: f32,
    accent: Color32,
    hp: i32,
    max_hp: i32,
    tex: &TextureHandle,
) {
    let sz = tex.size_vec2();
    let h = tile * 2.0 * (sz.y / sz.x.max(1.0));
    let bottom_y = center.y + tile * 0.38;
    let bw = (tile * 1.55).max(24.0);
    let bh = (tile * 0.32).clamp(9.5, 14.0);
    let bar_rect = Rect::from_center_size(
        Pos2::new(center.x, bottom_y - h - 6.0),
        Vec2::new(bw, bh),
    );
    painter.rect_filled(bar_rect, 3.0, Color32::from_rgb(10, 16, 26));
    let frac = (hp.max(0) as f32 / max_hp.max(1) as f32).clamp(0.0, 1.0);
    painter.rect_filled(
        Rect::from_min_size(
            bar_rect.min + Vec2::splat(1.2),
            Vec2::new((bw - 2.4) * frac, (bh - 2.4).max(2.0)),
        ),
        2.0,
        accent,
    );
    painter.rect_stroke(bar_rect, 3.0, Stroke::new(1.0_f32, Color32::from_rgb(203, 213, 225)));
    painter.text(
        bar_rect.center(),
        Align2::CENTER_CENTER,
        format!("{}", hp),
        FontId::proportional((bh * 0.78).clamp(8.0, 11.0)),
        Color32::WHITE,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_tower(
    painter: &Painter,
    xf: ArenaTransform,
    tower: &Tower,
    theme: VisualTheme,
    pal: &ThemePalette,
    assets: &GameAssets,
    is_selected: bool,
    _in_overdrive: bool,
    elapsed: f32,
) {
    let tile = xf.arena_tile(tower.owner);
    let center = xf.world_to_screen(tower.owner, tower.x, tower.y);
    let owner_col = tower.owner.color();

    // Elliptical ground shadow
    painter.add(Shape::convex_polygon(
        ArenaTransform::ground_disk(center + Vec2::new(tile * 0.06, tile * 0.09), tile * 0.48),
        Color32::from_rgba_unmultiplied(0, 0, 0, 95),
        Stroke::NONE,
    ));

    // Owner ring & high-tier aura
    if tower.level >= 2 {
        let ring_col = match tower.level {
            2 => Color32::from_rgba_unmultiplied(186, 230, 253, 150),
            3 => Color32::from_rgba_unmultiplied(250, 204, 21, 185),
            4 => Color32::from_rgba_unmultiplied(192, 132, 252, 210),
            _ => Color32::from_rgba_unmultiplied(251, 191, 36, 235),
        };
        painter.add(Shape::convex_polygon(
            ArenaTransform::ground_disk(center, tile * 0.49),
            if tower.level >= 4 {
                let pulse = 0.8 + 0.2 * (elapsed * 4.0).sin();
                Color32::from_rgba_unmultiplied(ring_col.r(), ring_col.g(), ring_col.b(), (34.0 * pulse) as u8)
            } else {
                Color32::TRANSPARENT
            },
            Stroke::new(1.4_f32, ring_col),
        ));
    }
    painter.add(Shape::convex_polygon(
        ArenaTransform::ground_disk(center, tile * 0.44),
        Color32::TRANSPARENT,
        Stroke::new(
            1.1_f32,
            Color32::from_rgba_unmultiplied(owner_col.r(), owner_col.g(), owner_col.b(), 135),
        ),
    ));

    let tex = assets.iso_tower(theme, tower.kind);
    let sz = tex.size_vec2();
    let aspect = sz.y / sz.x.max(1.0);
    let scale_lv = match tower.level {
        1 => 0.92,
        2 => 0.96,
        3 => 1.00,
        4 => 1.05,
        _ => 1.10,
    };
    let w = tile * 1.25 * scale_lv;
    let h = w * aspect;
    let recoil_bob = if tower.muzzle_flash > 0.0 { 1.8 } else { 0.0 };
    let bottom = center + Vec2::new(0.0, tile * 0.25 + recoil_bob);
    let rect = Rect::from_min_size(Pos2::new(bottom.x - w * 0.5, bottom.y - h), Vec2::new(w, h));
    let tint = if is_selected {
        Color32::from_rgb(245, 250, 255)
    } else {
        Color32::WHITE
    };
    painter.image(tex.id(), rect, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), tint);

    if tower.muzzle_flash > 0.0 {
        let dir = ArenaTransform::project(Vec2::angled(tower.angle)).normalized();
        let tip = Pos2::new(center.x, bottom.y - h * 0.56) + dir * (tile * 0.26);
        let flash_col = pal.tower_colors[tower.kind.index()];
        painter.circle_filled(
            tip,
            tile * 0.20,
            Color32::from_rgba_unmultiplied(flash_col.r(), flash_col.g(), flash_col.b(), 160),
        );
        painter.circle_filled(tip, tile * 0.10, Color32::from_rgb(255, 252, 210));
    }
}

fn draw_unit(
    painter: &Painter,
    xf: ArenaTransform,
    unit: &EnemyUnit,
    theme: VisualTheme,
    pal: &ThemePalette,
    assets: &GameAssets,
) {
    let tile = xf.arena_tile(unit.target_player);
    let pos = xf.world_to_screen(unit.target_player, unit.x, unit.y);
    let mult = match unit.kind {
        UnitKind::Boss => 1.6,
        UnitKind::Swarm => 0.7,
        _ => 1.0,
    };

    let pts = match xf.mode {
        GameMode::TugOfWar => tug_waypoints(unit.lane, unit.target_player),
        _ => dual_waypoints(xf.layout, unit.target_player),
    };
    let (nx, ny, _) = sample_path(&pts, unit.path_dist + 0.05);
    let direction = ArenaTransform::project(Vec2::new(nx - unit.x, ny - unit.y));
    let flip_x = direction.x < -0.001;

    // Ground shadow
    painter.add(Shape::convex_polygon(
        ArenaTransform::ground_disk(pos + Vec2::new(tile * 0.04, tile * 0.07), tile * 0.24 * mult),
        Color32::from_rgba_unmultiplied(0, 0, 0, 95),
        Stroke::NONE,
    ));

    let r = unit.radius * tile;
    let u_col = pal.unit_colors[unit.kind.index()];
    painter.add(Shape::convex_polygon(
        ArenaTransform::ground_disk(pos, r * 1.15),
        Color32::from_rgba_unmultiplied(u_col.r(), u_col.g(), u_col.b(), 34),
        Stroke::NONE,
    ));

    if unit.slow_timer > 0.0 {
        painter.add(Shape::convex_polygon(
            ArenaTransform::ground_disk(pos, r * 1.38),
            Color32::from_rgba_unmultiplied(96, 165, 250, 48),
            Stroke::new(1.5_f32, Color32::from_rgb(125, 211, 252)),
        ));
    }
    if unit.poison_timer > 0.0 {
        painter.add(Shape::convex_polygon(
            ArenaTransform::ground_disk(pos, r * 1.30),
            Color32::from_rgba_unmultiplied(34, 197, 94, 46),
            Stroke::new(1.4_f32, Color32::from_rgb(74, 222, 128)),
        ));
    }
    if unit.kind == UnitKind::Specter {
        painter.add(Shape::convex_polygon(
            ArenaTransform::ground_disk(pos, r * 1.28),
            Color32::TRANSPARENT,
            Stroke::new(1.3_f32, Color32::from_rgba_unmultiplied(56, 189, 248, 170)),
        ));
    }
    if xf.mode == GameMode::TugOfWar {
        let team_col = if unit.target_player.tug_side() == 1 {
            pal.p1_accent
        } else {
            pal.p2_accent
        };
        painter.add(Shape::convex_polygon(
            ArenaTransform::ground_disk(pos, r * 1.25),
            Color32::TRANSPARENT,
            Stroke::new(1.6_f32, team_col),
        ));
    }

    let tint = if unit.hit_flash > 0.0 {
        Color32::from_rgb(255, 210, 210)
    } else if unit.poison_timer > 0.0 {
        Color32::from_rgb(187, 247, 208)
    } else {
        Color32::WHITE
    };

    let tex = assets.unit_sprite(theme, unit.kind);
    let sz = tex.size_vec2();
    let w = tile * 0.55 * mult;
    let h = w * (sz.y / sz.x.max(1.0));
    let bottom = pos + Vec2::new(0.0, tile * 0.10);
    let rect = Rect::from_min_size(Pos2::new(bottom.x - w * 0.5, bottom.y - h), Vec2::new(w, h));
    let uv = if flip_x {
        Rect::from_min_max(Pos2::new(1.0, 0.0), Pos2::new(0.0, 1.0))
    } else {
        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0))
    };
    painter.image(tex.id(), rect, uv, tint);
}

fn draw_projectile(
    painter: &Painter,
    xf: ArenaTransform,
    proj: &crate::model::Projectile,
    theme: VisualTheme,
    pal: &ThemePalette,
) {
    let tile = xf.arena_tile(proj.target_arena);
    let pos = xf.world_to_screen(proj.target_arena, proj.x, proj.y);
    let target = xf.world_to_screen(proj.target_arena, proj.last_tx, proj.last_ty);
    let diff = target - pos;
    let dir = if diff.length_sq() > 1.0 {
        diff.normalized()
    } else {
        Vec2::X
    };
    let col = pal.tower_colors[proj.kind.index()];

    match (theme, proj.kind) {
        (VisualTheme::Fantasy, TowerKind::Rapid) => {
            let tail = pos - dir * (tile * 0.22);
            let tip = pos + dir * (tile * 0.14);
            painter.line_segment(
                [tail, tip],
                Stroke::new((tile * 0.05).clamp(1.2, 2.2), Color32::from_rgb(236, 253, 245)),
            );
            painter.circle_filled(tip, (tile * 0.06).max(1.5), col);
        }
        (VisualTheme::Fantasy, TowerKind::Splash) => {
            painter.circle_filled(
                pos,
                tile * 0.19,
                Color32::from_rgba_unmultiplied(239, 68, 68, 95),
            );
            painter.circle_filled(pos, tile * 0.12, Color32::from_rgb(251, 146, 60));
            painter.circle_filled(pos, tile * 0.06, Color32::from_rgb(254, 249, 195));
        }
        (VisualTheme::Military, TowerKind::Splash) => {
            let tail = pos - dir * (tile * 0.26);
            painter.line_segment(
                [tail, pos],
                Stroke::new(
                    (tile * 0.09).clamp(1.8, 4.0),
                    Color32::from_rgba_unmultiplied(226, 232, 240, 140),
                ),
            );
            painter.circle_filled(pos, tile * 0.10, Color32::from_rgb(239, 68, 68));
            painter.circle_filled(
                pos - dir * (tile * 0.08),
                tile * 0.07,
                Color32::from_rgb(253, 224, 71),
            );
        }
        (_, TowerKind::Venom) => {
            let rad = tile * 0.13;
            let tail = pos - dir * (tile * 0.22);
            painter.line_segment(
                [tail, pos],
                Stroke::new(
                    (tile * 0.065).clamp(1.3, 2.6),
                    Color32::from_rgba_unmultiplied(52, 211, 153, 155),
                ),
            );
            painter.circle_filled(
                pos,
                rad * 1.55,
                Color32::from_rgba_unmultiplied(16, 185, 129, 95),
            );
            painter.circle_filled(pos, rad, Color32::from_rgb(134, 239, 172));
            painter.circle_stroke(pos, rad, Stroke::new(1.1_f32, Color32::from_rgb(22, 163, 74)));
        }
        _ => {
            let rad = match proj.kind {
                TowerKind::Splash => tile * 0.15,
                TowerKind::Slow => tile * 0.13,
                TowerKind::Tesla => tile * 0.11,
                _ => tile * 0.09,
            };
            let tail = pos - dir * (tile * 0.18);
            painter.line_segment(
                [tail, pos],
                Stroke::new(
                    (tile * 0.06).clamp(1.2, 2.5),
                    Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 140),
                ),
            );
            painter.circle_filled(
                pos,
                rad * 1.5,
                Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 80),
            );
            painter.circle_filled(pos, rad, Color32::WHITE);
            painter.circle_stroke(pos, rad, Stroke::new(1.1_f32, col));
        }
    }
}

fn draw_effect(
    painter: &Painter,
    xf: ArenaTransform,
    eff: &crate::model::VisualEffect,
    pal: &ThemePalette,
) {
    let alpha_f = (eff.ttl / eff.max_ttl).clamp(0.0, 1.0);
    let alpha = (alpha_f * 235.0) as u8;
    let effect_arena = match &eff.kind {
        EffectKind::Beam { arena, .. }
        | EffectKind::ChainBolt { arena, .. }
        | EffectKind::Explosion { arena, .. }
        | EffectKind::AcidPool { arena, .. }
        | EffectKind::FrostRing { arena, .. }
        | EffectKind::HealPulse { arena, .. } => Some(*arena),
        EffectKind::ClashSpark { .. } => Some(PlayerId::P1),
    };
    let clipped = effect_arena
        .and_then(|a| xf.arena_board_rect(a))
        .map(|r| painter.with_clip_rect(r));
    let painter = clipped.as_ref().unwrap_or(painter);

    match &eff.kind {
        &EffectKind::Beam {
            x1,
            y1,
            x2,
            y2,
            arena,
        } => {
            if xf.arena_slot(arena).is_none() {
                return;
            }
            let tile = xf.arena_tile(arena);
            let scale = (tile / 44.0).clamp(0.45, 1.15);
            let p1 = xf.world_to_screen(arena, x1, y1) - Vec2::new(0.0, tile * 0.42);
            let p2 = xf.world_to_screen(arena, x2, y2);
            let base_col = pal.tower_colors[eff.color_idx as usize % 6];
            painter.line_segment(
                [p1, p2],
                Stroke::new(
                    (5.2 * alpha_f + 1.0) * scale,
                    Color32::from_rgba_unmultiplied(
                        base_col.r(),
                        base_col.g(),
                        base_col.b(),
                        alpha / 2,
                    ),
                ),
            );
            painter.line_segment(
                [p1, p2],
                Stroke::new(
                    (2.2 * alpha_f + 0.5) * scale,
                    Color32::from_rgba_unmultiplied(255, 255, 255, alpha),
                ),
            );
        }
        EffectKind::ChainBolt { points, arena } => {
            let arena = *arena;
            if points.len() < 2 || xf.arena_slot(arena).is_none() {
                return;
            }
            let tile = xf.arena_tile(arena);
            let scale = (tile / 44.0).clamp(0.45, 1.15);
            let arc_col = pal.tower_colors[TowerKind::Tesla.index()];
            let glow_col = Color32::from_rgba_unmultiplied(
                arc_col.r(),
                arc_col.g(),
                arc_col.b(),
                (alpha as f32 * 0.65) as u8,
            );
            let core_col = Color32::from_rgba_unmultiplied(224, 242, 254, alpha);
            for (idx, win) in points.windows(2).enumerate() {
                let lift = if idx == 0 { Vec2::new(0.0, tile * 0.45) } else { Vec2::ZERO };
                let p1 = xf.world_to_screen(arena, win[0].0, win[0].1) - lift;
                let p2 = xf.world_to_screen(arena, win[1].0, win[1].1);
                let delta = p2 - p1;
                let len = delta.length().max(1.0);
                let perp = Vec2::new(-delta.y, delta.x) / len;
                let jitter = (len * 0.14).clamp(2.5, 9.0) * ((eff.ttl * 60.0).sin());
                let mid = p1 + delta * 0.5 + perp * jitter;
                painter.line_segment([p1, mid], Stroke::new((4.8 * alpha_f + 1.0) * scale, glow_col));
                painter.line_segment([mid, p2], Stroke::new((4.8 * alpha_f + 1.0) * scale, glow_col));
                painter.line_segment([p1, mid], Stroke::new((1.9 * alpha_f + 0.5) * scale, core_col));
                painter.line_segment([mid, p2], Stroke::new((1.9 * alpha_f + 0.5) * scale, core_col));
                painter.circle_filled(p2, (3.2 * alpha_f + 1.0) * scale, core_col);
            }
        }
        &EffectKind::Explosion {
            x,
            y,
            radius,
            arena,
        } => {
            if xf.arena_slot(arena).is_none() {
                return;
            }
            let tile = xf.arena_tile(arena);
            let center = xf.world_to_screen(arena, x, y);
            let expand = 1.0 - alpha_f * 0.45;
            let r_px = radius * tile * expand;
            // Smoke shockwave + glowing orange fireball + white-hot core + sparks
            painter.circle_filled(
                center,
                r_px * 1.15,
                Color32::from_rgba_unmultiplied(40, 32, 28, alpha / 3),
            );
            painter.circle_filled(
                center,
                r_px * 0.88,
                Color32::from_rgba_unmultiplied(249, 115, 22, (alpha as f32 * 0.72) as u8),
            );
            painter.circle_filled(
                center,
                r_px * 0.44 * alpha_f,
                Color32::from_rgba_unmultiplied(254, 240, 138, alpha),
            );
            painter.circle_stroke(
                center,
                r_px,
                Stroke::new(
                    (tile * 0.055).clamp(1.2, 2.4),
                    Color32::from_rgba_unmultiplied(253, 186, 116, alpha),
                ),
            );
            for k in 0..6 {
                let ang = k as f32 * std::f32::consts::TAU / 6.0 + eff.max_ttl;
                let sp = center + Vec2::new(ang.cos(), ang.sin() * 0.65) * (r_px * (0.65 + (1.0 - alpha_f) * 0.6));
                painter.circle_filled(sp, (tile * 0.055 * alpha_f).max(1.2), Color32::from_rgba_unmultiplied(253, 224, 71, alpha));
            }
        }
        &EffectKind::AcidPool {
            x,
            y,
            radius,
            arena,
        } => {
            if xf.arena_slot(arena).is_none() {
                return;
            }
            let tile = xf.arena_tile(arena);
            let center = xf.world_to_screen(arena, x, y);
            let expand = 1.0 - alpha_f * 0.35;
            let r_px = (radius * 0.72) * tile * expand;
            painter.add(Shape::convex_polygon(
                ArenaTransform::ground_disk(center, r_px),
                Color32::from_rgba_unmultiplied(34, 197, 94, alpha / 3),
                Stroke::new(
                    (tile * 0.045).clamp(1.0, 2.0),
                    Color32::from_rgba_unmultiplied(134, 239, 172, (alpha as f32 * 0.8) as u8),
                ),
            ));
        }
        &EffectKind::FrostRing {
            x,
            y,
            radius,
            arena,
        } => {
            if xf.arena_slot(arena).is_none() {
                return;
            }
            let tile = xf.arena_tile(arena);
            let center = xf.world_to_screen(arena, x, y);
            let expand = 1.0 - alpha_f * 0.35;
            let r_px = radius * tile * expand;
            painter.add(Shape::convex_polygon(
                ArenaTransform::ground_disk(center, r_px),
                Color32::from_rgba_unmultiplied(96, 165, 250, alpha / 4),
                Stroke::new(
                    (tile * 0.045).clamp(1.1, 2.0),
                    Color32::from_rgba_unmultiplied(147, 197, 253, alpha),
                ),
            ));
        }
        &EffectKind::HealPulse {
            x,
            y,
            radius,
            arena,
        } => {
            if xf.arena_slot(arena).is_none() {
                return;
            }
            let tile = xf.arena_tile(arena);
            let center = xf.world_to_screen(arena, x, y);
            let expand = 1.0 - alpha_f * 0.4;
            let r_px = (radius * 0.65) * tile * expand;
            painter.add(Shape::convex_polygon(
                ArenaTransform::ground_disk(center, r_px),
                Color32::from_rgba_unmultiplied(52, 211, 153, alpha / 6),
                Stroke::new(
                    (tile * 0.038).clamp(1.0, 1.7),
                    Color32::from_rgba_unmultiplied(110, 231, 183, (alpha as f32 * 0.75) as u8),
                ),
            ));
        }
        &EffectKind::ClashSpark { x, y } => {
            let center = xf.world_to_screen(PlayerId::P1, x, y);
            let tile = xf.tug_tile;
            let r = tile * 0.25 * (1.2 - alpha_f * 0.5);
            let c = Color32::from_rgba_unmultiplied(253, 224, 71, alpha);
            painter.line_segment(
                [center - Vec2::new(r, 0.0), center + Vec2::new(r, 0.0)],
                Stroke::new(1.8_f32, c),
            );
            painter.line_segment(
                [center - Vec2::new(0.0, r), center + Vec2::new(0.0, r)],
                Stroke::new(1.8_f32, c),
            );
        }
    }
}

fn draw_supply_drop(
    painter: &Painter,
    xf: ArenaTransform,
    drop: &SupplyDrop,
    ui_time: f32,
    is_hovered: bool,
) {
    let tile = xf.arena_tile(drop.arena);
    let base_pos = xf.world_to_screen(drop.arena, drop.x, drop.y);
    let bob = (ui_time * 3.4 + (drop.id as f32) * 1.1).sin() * tile * 0.07;
    let pos = Pos2::new(base_pos.x, base_pos.y + bob);

    let (accent, icon_kind) = match drop.kind {
        DropKind::GoldChest => (Color32::from_rgb(240, 188, 66), UiIcon::Coin),
        DropKind::IncomeBoost => (Color32::from_rgb(66, 204, 140), UiIcon::TrendUp),
        DropKind::BattleFrenzy => (Color32::from_rgb(76, 166, 240), UiIcon::Bolt),
        DropKind::CitadelShield => (Color32::from_rgb(220, 108, 128), UiIcon::Shield),
    };

    let alpha_mult = if drop.ttl < 4.0 {
        0.5 + 0.5 * (ui_time * 10.0).sin().abs()
    } else {
        1.0
    };
    let a_u8 = |base: u8| -> u8 { ((base as f32) * alpha_mult).clamp(0.0, 255.0) as u8 };

    let pulse = 0.75 + 0.25 * (ui_time * 3.5).sin();
    let r = tile * if is_hovered { 0.34 } else { 0.29 };

    painter.circle_filled(
        Pos2::new(base_pos.x, base_pos.y + tile * 0.14),
        r * 0.85,
        Color32::from_rgba_unmultiplied(0, 0, 0, a_u8(85)),
    );
    painter.circle_stroke(
        pos,
        r * (1.20 + 0.10 * pulse),
        Stroke::new(
            (tile * 0.05).max(1.2),
            Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), a_u8(180)),
        ),
    );

    let pts = vec![
        Pos2::new(pos.x, pos.y - r),
        Pos2::new(pos.x + r, pos.y),
        Pos2::new(pos.x, pos.y + r),
        Pos2::new(pos.x - r, pos.y),
    ];
    painter.add(Shape::convex_polygon(
        pts,
        Color32::from_rgba_unmultiplied(28, 35, 48, a_u8(242)),
        Stroke::new(
            (tile * 0.06).max(1.4),
            Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), a_u8(240)),
        ),
    ));

    if tile >= 14.0 {
        draw_icon(
            painter,
            pos,
            (tile * 0.42).clamp(11.0, 20.0),
            icon_kind,
            Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), a_u8(255)),
        );
    }

    if is_hovered && tile >= 22.0 {
        painter.text(
            pos - Vec2::new(0.0, r + 11.0),
            Align2::CENTER_CENTER,
            format!("Бонус: {} (Клик)", drop.kind.label()),
            FontId::proportional(11.0),
            accent,
        );
    }
}
