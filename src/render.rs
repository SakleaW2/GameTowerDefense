use eframe::egui::epaint::{Mesh, Vertex};
use eframe::egui::{
    self, Align2, Color32, FontId, Painter, Pos2, Rect, Sense, Shape, Stroke, TextureHandle, Vec2,
};

use crate::assets::GameAssets;
use crate::map::{
    check_free_placement, dist_to_roads, dual_waypoints, sample_path, tug_waypoints, DUAL_COLS,
    DUAL_ROWS, ROAD_CLEARANCE, TOWER_MIN_SPACING, TOWER_RADIUS, TUG_COLS, TUG_ROWS,
};
use crate::model::{
    DropKind, EffectKind, EnemyUnit, FloatingKind, GameMode, MapLayout, PlayerId, SimSnapshot,
    SupplyDrop, Tower, TowerKind, MAX_PLAYERS, MAX_TOWERS_PER_PLAYER,
};
use crate::ui_kit::{draw_icon, UiIcon, ACCENT_GOLD, BG_PANEL, BORDER_SUBTLE};
use crate::theme::{ThemePalette, VisualTheme};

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
    /// Per-player (origin, tile_px, is_main_right) for DualArena modes
    arenas: [Option<(Pos2, f32, bool)>; MAX_PLAYERS],
    /// Left observation grid bounding rect and right divider X (when in multi-arena layout)
    left_grid_zone: Option<Rect>,
    right_main_zone: Option<Rect>,
    /// Shared arena origin & tile for TugOfWar
    tug_origin: Pos2,
    tug_tile: f32,
}

impl ArenaTransform {
    fn from_rect(sim: &SimSnapshot, rect: Rect, local_player: PlayerId) -> Self {
        let mut arenas = [None; MAX_PLAYERS];
        let field = rect.shrink2(Vec2::new(10.0, 6.0));
        let shared = sim.mode == GameMode::TugOfWar;
        let foes: Vec<_> = sim.players.iter().filter(|p| p.id != local_player).map(|p| p.id).collect();
        let sidebar = (!shared && !foes.is_empty()).then(|| {
            Rect::from_min_max(field.min, Pos2::new(field.left() + field.width() * 0.175, field.bottom()))
        });
        let main = Rect::from_min_max(
            Pos2::new(sidebar.map_or(field.left(), |side| side.right() + 14.0), field.top()),
            field.max,
        );
        let size = if shared { Vec2::new(TUG_COLS as f32, TUG_ROWS as f32) } else { Vec2::splat(DUAL_ROWS as f32) };
        let (origin, tile) = Self::fit(main.shrink2(Vec2::new(5.0, 19.0)), size);
        arenas[local_player.index()] = Some((origin, tile, true));

        if let Some(side) = sidebar {
            let rows = foes.len().clamp(4, 5);
            let cols = foes.len().div_ceil(rows);
            let width = side.width() / cols as f32;
            let height = side.height() / rows as f32;
            for (i, id) in foes.into_iter().enumerate() {
                let pos = side.min + Vec2::new((i / rows) as f32 * width, (i % rows) as f32 * height + 15.0);
                let card = Rect::from_min_size(pos, Vec2::new(width, height - 15.0 / rows as f32)).shrink(4.0);
                let mini = Rect::from_min_max(card.min + Vec2::new(1.0, 19.0), card.max - Vec2::new(1.0, 5.0));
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
        let tile = (rect.width() / span).min(rect.height() / (span * Self::SLOPE)).max(1.0);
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
        (0..48).map(|index| {
            let angle = index as f32 * std::f32::consts::TAU / 48.0;
            center + Self::project(Vec2::angled(angle)) * radius
        }).collect()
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
                let Vec2 { x: wx, y: wy } = Self::unproject((pos - self.tug_origin) / self.tug_tile);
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

    // Clean classic matte backdrop around battlefields
    painter.rect_filled(rect, 0.0, pal.bg_outer);
    let mut backdrop = Mesh::default();
    let skyline = blend_tint(pal.bg_outer, pal.road_inner, 0.42);
    for (position, color) in [
        (rect.left_top(), skyline),
        (rect.right_top(), skyline),
        (rect.right_bottom(), Color32::from_rgb(12, 20, 29)),
        (rect.left_bottom(), Color32::from_rgb(12, 20, 29)),
    ] {
        backdrop.colored_vertex(position, color);
    }
    backdrop.add_triangle(0, 1, 2);
    backdrop.add_triangle(0, 2, 3);
    painter.add(Shape::mesh(backdrop));

    let xf = ArenaTransform::from_rect(sim, rect, input.local_player);
    let hover_pos = response.hover_pos().or(input.pointer_pos.filter(|pos| rect.contains(*pos)));
    let hovered_world = hover_pos.and_then(|p| xf.screen_to_world(p));
    out.hovered_world = hovered_world;

    if response.secondary_clicked() {
        out.right_clicked = true;
    }

    // Section framing & clean divider in Multi-Arena Dual modes
    if let (Some(left_z), Some(right_z)) = (xf.left_grid_zone, xf.right_main_zone) {
        let div_x = (left_z.right() + right_z.left()) * 0.5;
        painter.line_segment(
            [Pos2::new(div_x, left_z.top() + 8.0), Pos2::new(div_x, left_z.bottom() - 8.0)],
            Stroke::new(1.2_f32, BORDER_SUBTLE),
        );
        let left_title = format!("СОПЕРНИКИ ({})", sim.players.len().saturating_sub(1));
        painter.text(
            Pos2::new(left_z.center().x, left_z.top() + 10.0),
            Align2::CENTER_CENTER,
            left_title,
            FontId::proportional(11.5),
            Color32::from_rgb(156, 170, 192),
        );
    }

    // 1. Draw Map Boards & Rich Continuous Terrain (no grid!)
    match sim.mode {
        GameMode::PvpSend | GameMode::RaceSurvival | GameMode::ChaosRandom => {
            for p_state in &sim.players {
                let is_local = p_state.id == xf.local_player;
                let is_target = !is_local && input.target_opponent == Some(p_state.id);
                let is_hovered_opp = !is_local
                    && matches!(sim.mode, GameMode::PvpSend | GameMode::ChaosRandom)
                    && input.active_build.is_none()
                    && hovered_world.map_or(false, |(id, _, _)| id == p_state.id);
                draw_dual_board(
                    &painter,
                    xf,
                    p_state.id,
                    sim,
                    assets,
                    &pal,
                    is_local,
                    is_target,
                    is_hovered_opp,
                    input.ui_time,
                );
            }
        }
        GameMode::TugOfWar => {
            draw_tug_board(&painter, xf, sim, assets, &pal, input.ui_time);
        }
    }

    // 1b. Build Exclusion Guides (shows blocked road margin & existing tower spacing while placing/dragging)
    if input.active_build.is_some() {
        let local_tile = xf.arena_tile(xf.local_player);
        let warn_col = Color32::from_rgba_unmultiplied(248, 113, 113, 30);
        let warn_edge = Color32::from_rgba_unmultiplied(248, 113, 113, 85);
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
                painter.add(Shape::convex_polygon(ArenaTransform::ground_disk(c, ex_r),
                    warn_col, Stroke::new(1.0_f32, warn_edge)));
            }
        }
    }

    // 2. Selected Tower Range Highlight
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
                Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 28),
                Stroke::new(2.0_f32, col),
            ));
        }
    }

    // 3. Towers (Unique Sprites + Level Aura + Rotating Turrets!)
    for tower in &sim.towers {
        if xf.arena_slot(tower.owner).is_none() {
            continue;
        }
        let is_selected = input.selected_tower_id == Some(tower.id);
        let in_overdrive = sim
            .players
            .get(tower.owner.index())
            .map_or(false, |p| p.overdrive_timer > 0.0);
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

    // 4. Units (Oriented Sprites along path + HP & Slow aura)
    for unit in &sim.units {
        if xf.arena_slot(unit.target_player).is_none() {
            continue;
        }
        draw_unit(&painter, xf, unit, sim.theme, &pal, assets);
    }

    // 5. Styled Projectiles
    for proj in &sim.projectiles {
        if xf.arena_slot(proj.target_arena).is_none() {
            continue;
        }
        draw_projectile(&painter, xf, proj, sim.theme, &pal);
    }

    // 6. Visual Effects
    for eff in &sim.effects {
        draw_effect(&painter, xf, eff, &pal);
    }

    // 6b. Interactive Supply Drops (click to claim bonus!)
    for drop in &sim.supply_drops {
        if xf.arena_slot(drop.arena).is_none() {
            continue;
        }
        let is_hovered = drop.arena == xf.local_player
            && hovered_world.map_or(false, |(ho, wx, wy)| {
                ho == xf.local_player && ((drop.x - wx).powi(2) + (drop.y - wy).powi(2) <= 0.52_f32.powi(2))
            });
        draw_supply_drop(&painter, xf, drop, input.ui_time, is_hovered);
    }

    // 7. Floating Texts (full on main arena, skip tiny text clutter on compact grids)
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
        painter.text(
            pos,
            Align2::CENTER_CENTER,
            &ft.text,
            FontId::proportional(font_sz),
            col,
        );
    }

    // 7b. Eliminated dim overlays in DualArena modes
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

    // 8. Free-Placement Hover / Drag Ghost Preview
    if let (Some(build_kind), Some((h_owner, wx, wy))) = (input.active_build, hovered_world) {
        let tile = xf.arena_tile(h_owner);
        let center = xf.world_to_screen(h_owner, wx, wy);
        let footprint_r = TOWER_RADIUS * tile;
        let owned_count = sim.towers.iter().filter(|t| t.owner == xf.local_player).count();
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
            Color32::from_rgba_unmultiplied(255, 255, 255, 200)
        } else {
            Color32::from_rgba_unmultiplied(255, 110, 110, 160)
        };
        draw_rotated_texture(
            &painter,
            assets.tower_icon(sim.theme, build_kind),
            center,
            Vec2::splat(tile * 0.92),
            0.0,
            ghost_tint,
        );

        if let Err(reason) = placement_res {
            painter.text(
                center - Vec2::new(0.0, footprint_r + 12.0),
                Align2::CENTER_CENTER,
                reason,
                FontId::proportional(11.5),
                Color32::from_rgb(252, 165, 165),
            );
        } else if !affordable {
            let lbl = if sim.mode == GameMode::ChaosRandom {
                format!("🎲 Нужно {} зол.", req_cost)
            } else {
                format!("Нужно {} зол.", req_cost)
            };
            painter.text(
                center - Vec2::new(0.0, footprint_r + 12.0),
                Align2::CENTER_CENTER,
                lbl,
                FontId::proportional(11.5),
                Color32::from_rgb(252, 165, 165),
            );
        } else {
            let lbl = if sim.mode == GameMode::ChaosRandom {
                format!("🎲 {} зол.", req_cost)
            } else {
                format!("{} зол.", req_cost)
            };
            painter.text(
                center - Vec2::new(0.0, footprint_r + 12.0),
                Align2::CENTER_CENTER,
                lbl,
                FontId::proportional(11.5),
                Color32::from_rgb(134, 239, 172),
            );
        }
    }

    // 9. Handle Click
    if response.clicked() {
        if input.active_build.is_none()
            && matches!(sim.mode, GameMode::PvpSend | GameMode::ChaosRandom)
        {
            out.clicked_opponent = hover_pos.and_then(|position| {
                sim.players.iter().find(|player| {
                    player.id != xf.local_player && !player.eliminated
                        && xf.arena_board_rect(player.id).is_some_and(|board| {
                            let card = Rect::from_min_max(board.min - Vec2::new(4.0, 17.0),
                                board.max + Vec2::new(4.0, xf.arena_tile(player.id) * 0.62 + 2.0));
                            card.contains(position)
                        })
                }).map(|player| player.id)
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

#[allow(clippy::too_many_arguments)]
fn draw_dual_board(
    painter: &Painter,
    xf: ArenaTransform,
    arena: PlayerId,
    sim: &SimSnapshot,
    assets: &GameAssets,
    pal: &ThemePalette,
    is_local: bool,
    is_target: bool,
    is_hovered_opp: bool,
    ui_time: f32,
) {
    let Some((_, tile, _)) = xf.arena_slot(arena) else { return; };
    let board = xf.arena_board_rect(arena).expect("active arena");
    let player = &sim.players[arena.index()];
    let accent = if is_target { ACCENT_GOLD } else { arena.color() };
    if !is_local {
        let card = Rect::from_min_max(board.min - Vec2::new(4.0, 17.0),
            board.max + Vec2::new(4.0, tile * 0.62 + 2.0));
        painter.rect_filled(card, 5.0, BG_PANEL);
        painter.rect_stroke(card, 5.0,
            Stroke::new(if is_target || is_hovered_opp { 1.8_f32 } else { 1.0_f32 }, accent));
        let label = format!("{}   ·   {}/{}", player.name, player.hp.max(0), player.max_hp);
        let title = Rect::from_min_max(card.min, Pos2::new(card.right(), board.top() - 1.0));
        painter.with_clip_rect(title.shrink2(Vec2::new(4.0, 0.0))).text(
            title.center(), Align2::CENTER_CENTER, label, FontId::proportional(11.0), accent,
        );
    }

    draw_platform(painter, xf, arena, DUAL_COLS, DUAL_ROWS, sim, pal);
    let route = dual_waypoints(sim.layout, arena);
    draw_road_polyline(painter, xf, arena, &route, sim.theme, pal, sim.elapsed);
    let spawn = xf.world_to_screen(arena, route[0].0, route[0].1);
    draw_spawn_portal(painter, spawn, tile * 0.36, sim.elapsed);
    let (x, y) = route[route.len() - 1];
    draw_citadel(painter, xf.world_to_screen(arena, x, y), tile * 1.16, accent,
        player.hp, player.max_hp, assets.citadel(sim.theme), ui_time);
}

fn draw_tug_board(
    painter: &Painter,
    xf: ArenaTransform,
    sim: &SimSnapshot,
    assets: &GameAssets,
    pal: &ThemePalette,
    ui_time: f32,
) {
    draw_platform(painter, xf, PlayerId::P1, TUG_COLS, TUG_ROWS, sim, pal);
    for lane in 0..=1 {
        let route = tug_waypoints(lane, PlayerId::P2);
        draw_road_polyline(painter, xf, PlayerId::P1, &route, sim.theme, pal, sim.elapsed);
    }
    for (side, x, accent) in [(0, 0.5, pal.p1_accent), (1, 17.5, pal.p2_accent)] {
        if let Some(player) = sim.players.iter().find(|player| player.id.tug_side() == side) {
            draw_citadel(painter, xf.world_to_screen(PlayerId::P1, x, 5.0), xf.tug_tile * 1.15,
                accent, player.hp, player.max_hp, assets.citadel(sim.theme), ui_time);
        }
    }
}

fn draw_platform(
    painter: &Painter,
    xf: ArenaTransform,
    arena: PlayerId,
    width: i32,
    height: i32,
    sim: &SimSnapshot,
    pal: &ThemePalette,
) {
    let tile = xf.arena_tile(arena);
    let corners = xf.corners(arena, width as f32, height as f32);
    let drop = Vec2::new(0.0, tile * 0.62);
    painter.add(Shape::convex_polygon(corners.map(|point| point + drop * 1.3).to_vec(),
        Color32::from_black_alpha(130), Stroke::NONE));
    for (a, b, tint) in [(corners[1], corners[2], 0.64), (corners[2], corners[3], 0.46)] {
        painter.add(Shape::convex_polygon(vec![a, b, b + drop, a + drop], pal.road_outer.gamma_multiply(tint),
            Stroke::new(1.0_f32, pal.panel_border)));
        let count = ((b - a).length() / tile).ceil() as usize;
        for i in 1..count {
            let point = a.lerp(b, i as f32 / count as f32);
            painter.line_segment([point, point + drop], Stroke::new(1.0_f32, Color32::from_black_alpha(95)));
        }
    }
    painter.add(Shape::convex_polygon(corners.to_vec(), pal.board_bg, Stroke::NONE));
    let point = |x, y| xf.world_to_screen(arena, x, y);
    for y in 0..height {
        for x in 0..width {
            let tint = ((x * 17 + y * 7 + x * y) % 7) as f32 / 12.0;
            let color = blend_tint(pal.tile_even, pal.tile_odd, tint);
            let color = if sim.theme == VisualTheme::SciFi {
                blend_tint(color, Color32::from_rgb(75, 91, 69), 0.42 + tint * 0.4)
            } else {
                color
            };
            let (x, y) = (x as f32, y as f32);
            painter.add(Shape::convex_polygon(
                vec![point(x, y), point(x + 1.0, y), point(x + 1.0, y + 1.0), point(x, y + 1.0)],
                color, Stroke::NONE,
            ));
        }
    }
    let clipped = painter.with_clip_rect(Rect::from_points(&corners));
    draw_continuous_terrain(&clipped, xf, sim.mode, sim.layout, arena, width as f32, height as f32,
        sim.theme, pal, sim.elapsed);
    painter.add(Shape::closed_line(corners.to_vec(), Stroke::new(1.0_f32, pal.panel_border)));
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
    let count = (width_units * 4.2) as i32;
    for i in 0..count {
        let seed1 = (i.wrapping_mul(2654435761_u32 as i32)).wrapping_add(1013904223);
        let seed2 = (i.wrapping_mul(1597334677)).wrapping_add(3812015801_u32 as i32);
        let u1 = ((seed1.unsigned_abs() % 1000) as f32) / 1000.0;
        let u2 = ((seed2.unsigned_abs() % 1000) as f32) / 1000.0;

        let wx = 0.45 + u1 * (width_units - 0.9);
        let wy = 0.45 + u2 * (height_units - 0.9);
        let pos = xf.world_to_screen(arena, wx, wy);

        // Soft organic elevation & soil patches anywhere on ground
        if i % 2 == 0 {
            let patch_r = tile * (0.55 + (i % 4) as f32 * 0.24);
            let patch_col = match theme {
                VisualTheme::Fantasy => {
                    if i % 4 == 0 {
                        Color32::from_rgba_unmultiplied(46, 94, 42, 42)
                    } else {
                        Color32::from_rgba_unmultiplied(24, 52, 24, 40)
                    }
                }
                VisualTheme::SciFi => Color32::from_rgba_unmultiplied(22, 38, 68, 44),
                VisualTheme::Military => {
                    if i % 4 == 0 {
                        Color32::from_rgba_unmultiplied(74, 82, 60, 44)
                    } else {
                        Color32::from_rgba_unmultiplied(36, 40, 30, 42)
                    }
                }
            };
            painter.circle_filled(pos, patch_r, patch_col);
        }

        if dist_to_roads(mode, layout, arena, wx, wy) < ROAD_CLEARANCE + 0.14 {
            continue;
        }
        if mode == GameMode::TugOfWar && !(1.2..=16.8).contains(&wx) {
            continue;
        }

        let prop_kind = i % 9;
        match theme {
            VisualTheme::Fantasy => {
                if prop_kind == 0 || prop_kind == 3 || prop_kind == 6 {
                    // Realistic multi-layered oak/pine tree with directional ground shadow
                    let r = tile * (0.16 + ((i % 3) as f32) * 0.03);
                    painter.circle_filled(
                        pos + Vec2::new(tile * 0.08, tile * 0.10),
                        r * 1.15,
                        Color32::from_rgba_unmultiplied(0, 0, 0, 72),
                    );
                    // Trunk base
                    painter.circle_filled(
                        pos + Vec2::new(0.0, r * 0.15),
                        r * 0.36,
                        Color32::from_rgb(74, 46, 26),
                    );
                    // Dark foliage base
                    painter.circle_filled(pos, r, Color32::from_rgb(24, 72, 34));
                    // Mid foliage lobes
                    painter.circle_filled(
                        pos + Vec2::new(-r * 0.28, -r * 0.18),
                        r * 0.72,
                        Color32::from_rgb(38, 102, 48),
                    );
                    painter.circle_filled(
                        pos + Vec2::new(r * 0.26, -r * 0.08),
                        r * 0.65,
                        Color32::from_rgb(34, 94, 44),
                    );
                    // Sunlit canopy highlight
                    painter.circle_filled(
                        pos + Vec2::new(-r * 0.25, -r * 0.30),
                        r * 0.42,
                        Color32::from_rgb(76, 152, 72),
                    );
                } else if prop_kind == 2 {
                    // Faceted mossy granite boulder with shadow + bevel
                    let r = tile * 0.11;
                    painter.circle_filled(
                        pos + Vec2::new(r * 0.45, r * 0.55),
                        r * 1.05,
                        Color32::from_rgba_unmultiplied(0, 0, 0, 68),
                    );
                    painter.circle_filled(pos, r, Color32::from_rgb(86, 94, 88));
                    painter.circle_filled(
                        pos - Vec2::new(r * 0.24, r * 0.24),
                        r * 0.64,
                        Color32::from_rgb(130, 140, 132),
                    );
                    painter.circle_filled(
                        pos + Vec2::new(r * 0.35, -r * 0.20),
                        r * 0.38,
                        Color32::from_rgb(66, 118, 56),
                    );
                } else if prop_kind == 4 && tile >= 16.0 {
                    // Small shimmering pond glade
                    let r = tile * 0.24;
                    painter.circle_filled(pos, r * 1.12, Color32::from_rgb(68, 86, 52));
                    painter.circle_filled(pos, r, Color32::from_rgb(24, 92, 128));
                    let ripple = 0.5 + 0.5 * (elapsed * 2.2 + i as f32).sin();
                    painter.circle_stroke(
                        pos,
                        r * (0.45 + 0.35 * ripple),
                        Stroke::new(
                            0.9_f32,
                            Color32::from_rgba_unmultiplied(125, 211, 252, ((1.0 - ripple) * 90.0) as u8),
                        ),
                    );
                } else if prop_kind == 5 {
                    // Iron brazier casting warm flickering torch light
                    let pulse = 1.0 + 0.18 * (elapsed * 6.5 + i as f32).sin();
                    painter.circle_filled(
                        pos,
                        tile * 0.26 * pulse,
                        Color32::from_rgba_unmultiplied(249, 115, 22, 36),
                    );
                    painter.circle_filled(pos, tile * 0.08, Color32::from_rgb(56, 48, 44));
                    painter.circle_filled(pos, tile * 0.055 * pulse, Color32::from_rgb(253, 224, 71));
                } else if prop_kind == 7 && tile >= 16.0 {
                    // Tiny wildflower specks
                    painter.circle_filled(pos, (tile * 0.03).max(1.0), Color32::from_rgb(250, 204, 21));
                    painter.circle_filled(
                        pos + Vec2::new(tile * 0.10, tile * 0.07),
                        (tile * 0.028).max(1.0),
                        Color32::from_rgb(244, 114, 182),
                    );
                }
            }
            VisualTheme::SciFi => {
                if i % 3 == 0 {
                    for n in 0..3 {
                        let offset = Vec2::new(n as f32 * 0.14 - 0.14, (n % 2) as f32 * 0.12) * tile;
                        let foot = pos + offset;
                        let r = tile * (0.10 + (n % 2) as f32 * 0.035);
                        painter.add(Shape::convex_polygon(
                            ArenaTransform::ground_disk(foot, r * 1.42),
                            Color32::from_black_alpha(95), Stroke::NONE,
                        ));
                        for layer in 0..3 {
                            let height = (0.75 + layer as f32 * 0.32) * r;
                            let w = r * (0.91 - layer as f32 * 0.17);
                            painter.add(Shape::convex_polygon(
                                vec![foot + Vec2::new(-w, -height + r * 0.40),
                                    foot + Vec2::new(w, -height + r * 0.40),
                                    foot - Vec2::new(0.0, height + r * 0.63)],
                                [Color32::from_rgb(29, 56, 49), Color32::from_rgb(39, 71, 56),
                                    Color32::from_rgb(62, 92, 64)][layer], Stroke::NONE,
                            ));
                        }
                    }
                }
                if prop_kind == 1 || prop_kind == 4 {
                    // Glowing optical conduit trace + animated data packet
                    let s = tile * 0.32;
                    let col = Color32::from_rgba_unmultiplied(56, 189, 248, 48);
                    let a = pos;
                    let b = pos + Vec2::new(s, 0.0);
                    let c = b + Vec2::new(0.0, s * 0.7);
                    painter.line_segment([a, b], Stroke::new(1.2_f32, col));
                    painter.line_segment([b, c], Stroke::new(1.2_f32, col));
                    painter.circle_filled(c, (tile * 0.055).max(1.4), Color32::from_rgba_unmultiplied(34, 211, 238, 95));
                    if tile >= 16.0 {
                        let pkt_t = (elapsed * 0.8 + i as f32 * 0.27) % 1.0;
                        let pkt_pos = if pkt_t < 0.6 {
                            a.lerp(b, pkt_t / 0.6)
                        } else {
                            b.lerp(c, (pkt_t - 0.6) / 0.4)
                        };
                        painter.circle_filled(pkt_pos, (tile * 0.038).max(1.2), Color32::from_rgb(165, 243, 252));
                    }
                } else if prop_kind == 2 || prop_kind == 7 {
                    // Steel exhaust vent grate with rivets
                    let sz = Vec2::new(tile * 0.26, tile * 0.18);
                    let vr = Rect::from_center_size(pos, sz);
                    painter.rect_filled(vr, 2.0, Color32::from_rgb(12, 18, 30));
                    painter.rect_stroke(vr, 2.0, Stroke::new(1.0_f32, Color32::from_rgb(51, 75, 108)));
                    if tile >= 18.0 {
                        for k in -1..=1 {
                            let y = vr.center().y + k as f32 * (sz.y * 0.26);
                            painter.line_segment(
                                [Pos2::new(vr.left() + 2.0, y), Pos2::new(vr.right() - 2.0, y)],
                                Stroke::new(1.0_f32, Color32::from_rgb(30, 44, 68)),
                            );
                        }
                    }
                } else if prop_kind == 5 {
                    // Rotating holographic sensor node
                    let r = tile * 0.15;
                    painter.circle_filled(pos, r, Color32::from_rgba_unmultiplied(15, 23, 42, 180));
                    painter.circle_stroke(pos, r, Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(34, 211, 238, 90)));
                    let ang = elapsed * 2.2 + i as f32;
                    painter.line_segment(
                        [pos, pos + Vec2::new(ang.cos(), ang.sin()) * (r * 0.9)],
                        Stroke::new(1.1_f32, Color32::from_rgb(56, 189, 248)),
                    );
                }
            }
            VisualTheme::Military => {
                if prop_kind == 0 || prop_kind == 4 {
                    // Artillery shell crater (dark center, scorched earth, raised lip highlight)
                    let r = tile * (0.15 + (i % 2) as f32 * 0.05);
                    painter.circle_filled(
                        pos - Vec2::new(r * 0.15, r * 0.15),
                        r * 1.15,
                        Color32::from_rgba_unmultiplied(92, 86, 68, 70),
                    );
                    painter.circle_filled(pos, r, Color32::from_rgba_unmultiplied(36, 32, 24, 120));
                    painter.circle_filled(
                        pos + Vec2::new(r * 0.10, r * 0.10),
                        r * 0.56,
                        Color32::from_rgba_unmultiplied(16, 16, 14, 150),
                    );
                    painter.circle_stroke(
                        pos,
                        r * 0.92,
                        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(134, 126, 98, 75)),
                    );
                } else if prop_kind == 1 || prop_kind == 5 {
                    // Stacked sandbag barricade + drop shadow
                    let sz = Vec2::new(tile * 0.28, tile * 0.11);
                    let r = Rect::from_center_size(pos, sz);
                    painter.rect_filled(
                        r.translate(Vec2::new(tile * 0.04, tile * 0.05)),
                        2.0,
                        Color32::from_rgba_unmultiplied(0, 0, 0, 75),
                    );
                    painter.rect_filled(r, 2.0, Color32::from_rgb(138, 122, 88));
                    painter.rect_stroke(r, 2.0, Stroke::new(1.0_f32, Color32::from_rgb(92, 82, 58)));
                } else if prop_kind == 2 {
                    // Camo bunker pad with corner anchors
                    let sz = Vec2::splat(tile * 0.24);
                    let r = Rect::from_center_size(pos, sz);
                    painter.rect_filled(
                        r.translate(Vec2::new(tile * 0.04, tile * 0.04)),
                        2.0,
                        Color32::from_rgba_unmultiplied(0, 0, 0, 65),
                    );
                    painter.rect_filled(r, 2.0, Color32::from_rgb(66, 78, 54));
                    painter.rect_stroke(r, 2.0, Stroke::new(1.0_f32, Color32::from_rgb(104, 118, 86)));
                }
            }
        }
    }
}

fn draw_road_polyline(
    painter: &Painter,
    xf: ArenaTransform,
    arena: PlayerId,
    wps: &[(f32, f32)],
    theme: VisualTheme,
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

    // Pass 1: Ambient embankment shadow around the road
    painter.add(Shape::line(
        pts.clone(),
        Stroke::new(tile * 1.04, Color32::from_rgba_unmultiplied(0, 0, 0, 95)),
    ));
    // Pass 2: Outer shoulder / stone embankment / steel trim
    painter.add(Shape::line(
        pts.clone(),
        Stroke::new(tile * 0.90, pal.road_outer),
    ));
    // Pass 3: Subtle beveled curb highlight
    painter.add(Shape::line(
        pts.clone(),
        Stroke::new(
            tile * 0.78,
            blend_tint(pal.road_outer, Color32::from_rgb(220, 230, 245), 0.14),
        ),
    ));
    // Pass 4: Road deck core
    painter.add(Shape::line(
        pts.clone(),
        Stroke::new(tile * 0.66, pal.road_inner),
    ));

    // Pass 5: Biome realistic road surface details
    if tile >= 14.0 {
        for (seg_idx, w) in wps.windows(2).enumerate() {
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

            match theme {
                VisualTheme::SciFi => {
                    // Glowing dual cyber rail trims inside curb edges
                    let p0 = xf.world_to_screen(arena, w[0].0, w[0].1);
                    let p1 = xf.world_to_screen(arena, w[1].0, w[1].1);
                    let rail_off = tile * 0.29;
                    let rail_col = Color32::from_rgba_unmultiplied(34, 211, 238, 125);
                    painter.line_segment(
                        [p0 + perp * rail_off, p1 + perp * rail_off],
                        Stroke::new(1.1_f32, rail_col),
                    );
                    painter.line_segment(
                        [p0 - perp * rail_off, p1 - perp * rail_off],
                        Stroke::new(1.1_f32, rail_col),
                    );
                }
                VisualTheme::Military => {
                    // Worn dark dual tank tread ruts along tarmac
                    let p0 = xf.world_to_screen(arena, w[0].0, w[0].1);
                    let p1 = xf.world_to_screen(arena, w[1].0, w[1].1);
                    let rut_off = tile * 0.14;
                    let rut_col = Color32::from_rgba_unmultiplied(28, 32, 34, 95);
                    painter.line_segment(
                        [p0 + perp * rut_off, p1 + perp * rut_off],
                        Stroke::new((tile * 0.08).max(1.2), rut_col),
                    );
                    painter.line_segment(
                        [p0 - perp * rut_off, p1 - perp * rut_off],
                        Stroke::new((tile * 0.08).max(1.2), rut_col),
                    );
                }
                VisualTheme::Fantasy => {
                    // Flagstone / cobblestone joints across the dirt/stone road
                    let seams = (len * 1.8).floor() as i32;
                    let joint_col = Color32::from_rgba_unmultiplied(64, 48, 32, 95);
                    for j in 1..seams {
                        let t = j as f32 / seams as f32;
                        let center = xf.world_to_screen(arena, w[0].0 + dx * t, w[0].1 + dy * t);
                        let half_w = tile * 0.27;
                        let jag = if (j + seg_idx as i32) % 2 == 0 {
                            dir * (tile * 0.05)
                        } else {
                            -dir * (tile * 0.05)
                        };
                        painter.line_segment(
                            [center - perp * half_w + jag, center + perp * half_w - jag],
                            Stroke::new(1.0_f32, joint_col),
                        );
                    }
                }
            }
        }
    }

    // Pass 6: Animated directional flow markers
    let phase = (elapsed * 1.4) % 1.0;
    for w in wps.windows(2) {
        let dx = w[1].0 - w[0].0;
        let dy = w[1].1 - w[0].1;
        let len = (dx * dx + dy * dy).sqrt();
        if len < 0.2 {
            continue;
        }
        let ang = dy.atan2(dx);
        let world_dir = Vec2::new(ang.cos(), ang.sin());
        let dir = ArenaTransform::project(world_dir);
        let perp = ArenaTransform::project(Vec2::new(-world_dir.y, world_dir.x));
        let steps = (len / 1.15).floor() as i32;
        for s in 0..=steps {
            let t = ((s as f32 + phase) / (steps as f32 + 1.0)).clamp(0.0, 1.0);
            let p = xf.world_to_screen(arena, w[0].0 + dx * t, w[0].1 + dy * t);
            let mark_w = (tile * 0.045).clamp(1.0, 2.0);
            match theme {
                VisualTheme::SciFi => {
                    let tip = p + dir * (tile * 0.12);
                    let l = p - dir * (tile * 0.06) + perp * (tile * 0.10);
                    let r = p - dir * (tile * 0.06) - perp * (tile * 0.10);
                    painter.line_segment([l, tip], Stroke::new(mark_w, pal.road_marking));
                    painter.line_segment([r, tip], Stroke::new(mark_w, pal.road_marking));
                }
                VisualTheme::Military => {
                    let a = p - dir * (tile * 0.12);
                    let b = p + dir * (tile * 0.12);
                    painter.line_segment([a, b], Stroke::new(mark_w * 1.2, pal.road_marking));
                }
                VisualTheme::Fantasy => {
                    painter.circle_filled(p, (tile * 0.055).max(1.2), pal.road_marking);
                }
            }
        }
    }
}

fn draw_spawn_portal(painter: &Painter, center: Pos2, radius: f32, elapsed: f32) {
    let pulse = 1.0 + 0.12 * (elapsed * 4.5).sin();
    // Outer ambient glow + dark vortex core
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
    // Rotating energy orbital sparks
    for k in 0..3 {
        let ang = elapsed * 2.8 + (k as f32) * (std::f32::consts::TAU / 3.0);
        let orb = center + Vec2::new(ang.cos(), ang.sin()) * (radius * 0.70);
        painter.circle_filled(orb, (radius * 0.14).max(1.8), Color32::from_rgb(253, 224, 71));
    }
    painter.circle_filled(center, radius * 0.44, Color32::from_rgb(251, 146, 60));
    painter.circle_filled(center, radius * 0.22, Color32::from_rgb(254, 249, 195));
}

#[allow(clippy::too_many_arguments)]
fn draw_citadel(
    painter: &Painter,
    center: Pos2,
    size_px: f32,
    accent: Color32,
    hp: i32,
    max_hp: i32,
    tex: &TextureHandle,
    elapsed: f32,
) {
    let beam_height = size_px * 0.78;
    let beam_top = center - Vec2::new(0.0, beam_height);
    for (width, alpha) in [(size_px * 0.19, 24), (size_px * 0.07, 78), (size_px * 0.024, 215)] {
        painter.line_segment([center, beam_top], Stroke::new(width,
            Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), alpha)));
    }
    // Directional ground drop shadow
    painter.circle_filled(
        center + Vec2::new(size_px * 0.08, size_px * 0.11),
        size_px * 0.50,
        Color32::from_rgba_unmultiplied(0, 0, 0, 105),
    );
    // Bastion stone/metal foundation ring & shield pulse
    let pulse = 0.65 + 0.35 * (elapsed * 3.0).sin();
    painter.circle_filled(
        center,
        size_px * 0.56,
        Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), (42.0 * pulse) as u8),
    );
    draw_rotated_texture(painter, tex, center, Vec2::splat(size_px), 0.0, Color32::WHITE);
    painter.circle_stroke(
        center,
        size_px * 0.49,
        Stroke::new((size_px * 0.05).clamp(1.2, 2.2), accent),
    );

    let bw = (size_px * 1.08).max(20.0);
    let bh = (size_px * 0.30).clamp(9.0, 13.5);
    let bar_rect = Rect::from_center_size(
        center - Vec2::new(0.0, size_px * 0.56 + 4.0),
        Vec2::new(bw, bh),
    );
    painter.rect_filled(bar_rect, 3.0, Color32::from_rgb(12, 16, 24));
    let frac = (hp.max(0) as f32 / max_hp.max(1) as f32).clamp(0.0, 1.0);
    painter.rect_filled(
        Rect::from_min_size(
            bar_rect.min + Vec2::splat(1.2),
            Vec2::new((bw - 2.4) * frac, (bh - 2.4).max(2.0)),
        ),
        2.0,
        accent,
    );
    painter.rect_stroke(
        bar_rect,
        3.0,
        Stroke::new(0.9_f32, Color32::from_rgb(203, 213, 225)),
    );
    painter.text(
        bar_rect.center(),
        Align2::CENTER_CENTER,
        format!("{}", hp),
        FontId::proportional((bh * 0.80).clamp(7.5, 10.5)),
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
    in_overdrive: bool,
    elapsed: f32,
) {
    let tile = xf.arena_tile(tower.owner);
    let center = xf.world_to_screen(tower.owner, tower.x, tower.y);
    let owner_col = tower.owner.color();

    // Soft 3D ground drop shadow under pedestal
    painter.circle_filled(
        center + Vec2::new(tile * 0.07, tile * 0.10),
        tile * 0.44,
        Color32::from_rgba_unmultiplied(0, 0, 0, 95),
    );

    if in_overdrive {
        let pulse = 0.88 + 0.12 * (elapsed * 12.0).sin();
        let od_col = Color32::from_rgb(34, 211, 238);
        painter.circle_stroke(center, tile * 0.54 * pulse, Stroke::new(1.8_f32, od_col));
        for k in 0..2 {
            let ang = elapsed * 6.5 + k as f32 * std::f32::consts::PI;
            let sp = center + Vec2::new(ang.cos(), ang.sin()) * (tile * 0.52);
            painter.circle_filled(sp, (tile * 0.07).max(1.8), Color32::from_rgb(253, 224, 71));
        }
    }

    // Tiered level rings (Lv 2..5 visual progression!)
    if tower.level >= 2 {
        let ring_col = match tower.level {
            2 => Color32::from_rgba_unmultiplied(186, 230, 253, 150),
            3 => Color32::from_rgba_unmultiplied(250, 204, 21, 185),
            4 => Color32::from_rgba_unmultiplied(192, 132, 252, 210),
            _ => Color32::from_rgba_unmultiplied(251, 191, 36, 235),
        };
        painter.circle_stroke(center, tile * 0.46, Stroke::new(1.6_f32, ring_col));
        if tower.level >= 4 {
            let pulse = 0.8 + 0.2 * (elapsed * 4.0).sin();
            painter.circle_filled(
                center,
                tile * 0.52 * pulse,
                Color32::from_rgba_unmultiplied(ring_col.r(), ring_col.g(), ring_col.b(), 32),
            );
        }
    }
    if is_selected {
        let pulse = 1.0 + 0.06 * (elapsed * 6.0).sin();
        painter.circle_stroke(center, tile * 0.52 * pulse, Stroke::new(2.2_f32, Color32::WHITE));
    }

    let base_size = Vec2::splat(tile * 0.94);
    draw_rotated_texture(
        painter,
        assets.tower_base(theme, tower.kind),
        center,
        base_size,
        0.0,
        Color32::WHITE,
    );

    painter.circle_stroke(
        center,
        tile * 0.42,
        Stroke::new(
            1.1_f32,
            Color32::from_rgba_unmultiplied(owner_col.r(), owner_col.g(), owner_col.b(), 140),
        ),
    );

    let scale_lv = match tower.level {
        1 => 0.90,
        2 => 0.95,
        3 => 1.00,
        4 => 1.04,
        _ => 1.08,
    };
    let turret_angle = match (theme, tower.kind) {
        (VisualTheme::SciFi, TowerKind::Slow)
        | (VisualTheme::Fantasy, TowerKind::Slow)
        | (VisualTheme::Fantasy, TowerKind::Splash)
        | (VisualTheme::Military, TowerKind::Slow) => elapsed * 0.65,
        _ => {
            let direction = ArenaTransform::project(Vec2::angled(tower.angle));
            direction.y.atan2(direction.x)
        }
    };
    draw_rotated_texture(
        painter,
        assets.tower_turret(theme, tower.kind),
        center,
        Vec2::splat(tile * scale_lv),
        turret_angle,
        Color32::WHITE,
    );

    if tower.muzzle_flash > 0.0 {
        let dir = Vec2::angled(turret_angle);
        let tip = center + dir * (tile * 0.36);
        let flash_col = pal.tower_colors[tower.kind.index()];
        painter.circle_filled(
            tip,
            tile * 0.19,
            Color32::from_rgba_unmultiplied(flash_col.r(), flash_col.g(), flash_col.b(), 150),
        );
        painter.circle_filled(tip, tile * 0.10, Color32::from_rgb(255, 252, 210));
    }

    let pip_spacing = (tile * 0.14).clamp(3.2, 6.2);
    let pip_r = (tile * 0.058).clamp(1.5, 2.5);
    for lv in 0..tower.level {
        let offset_x = (lv as f32 - (tower.level as f32 - 1.0) * 0.5) * pip_spacing;
        let pip = Pos2::new(center.x + offset_x, center.y + tile * 0.40);
        painter.circle_filled(pip, pip_r + 0.8, Color32::from_rgb(15, 23, 42));
        let star_col = if tower.level >= 4 {
            Color32::from_rgb(56, 189, 248)
        } else {
            Color32::from_rgb(250, 204, 21)
        };
        painter.circle_filled(pip, pip_r, if tower.level == 5 { Color32::from_rgb(251, 191, 36) } else { star_col });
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
    let r = unit.radius * tile;

    let pts = match xf.mode {
        GameMode::TugOfWar => tug_waypoints(unit.lane, unit.target_player),
        _ => dual_waypoints(xf.layout, unit.target_player),
    };
    let (nx, ny, _) = sample_path(&pts, unit.path_dist + 0.18);
    let direction = ArenaTransform::project(Vec2::new(nx - unit.x, ny - unit.y));
    let angle = direction.y.atan2(direction.x);

    // Soft directional ground shadow
    painter.circle_filled(
        pos + Vec2::new(r * 0.18, r * 0.30),
        r * 0.95,
        Color32::from_rgba_unmultiplied(0, 0, 0, 90),
    );

    let u_col = pal.unit_colors[unit.kind.index()];
    painter.circle_filled(
        pos,
        r * 1.15,
        Color32::from_rgba_unmultiplied(u_col.r(), u_col.g(), u_col.b(), 36),
    );

    if unit.slow_timer > 0.0 {
        painter.circle_filled(
            pos,
            r * 1.4,
            Color32::from_rgba_unmultiplied(96, 165, 250, 50),
        );
        painter.circle_stroke(
            pos,
            r * 1.38,
            Stroke::new(1.5_f32, Color32::from_rgb(125, 211, 252)),
        );
    }

    if unit.poison_timer > 0.0 {
        painter.circle_filled(
            pos,
            r * 1.32,
            Color32::from_rgba_unmultiplied(34, 197, 94, 48),
        );
        painter.circle_stroke(
            pos,
            r * 1.26,
            Stroke::new(1.4_f32, Color32::from_rgb(74, 222, 128)),
        );
    }

    if unit.kind == crate::model::UnitKind::Specter {
        painter.circle_stroke(
            pos,
            r * 1.28,
            Stroke::new(1.3_f32, Color32::from_rgba_unmultiplied(56, 189, 248, 170)),
        );
    }

    if xf.mode == GameMode::TugOfWar {
        let team_col = if unit.target_player.tug_side() == 1 {
            pal.p1_accent
        } else {
            pal.p2_accent
        };
        painter.circle_stroke(pos, r * 1.25, Stroke::new(1.6_f32, team_col));
    }

    let tint = if unit.hit_flash > 0.0 {
        Color32::from_rgb(255, 210, 210)
    } else if unit.poison_timer > 0.0 {
        Color32::from_rgb(187, 247, 208)
    } else {
        Color32::WHITE
    };
    let sprite_size = Vec2::splat(r * 2.55);
    draw_rotated_texture(
        painter,
        assets.unit_sprite(theme, unit.kind),
        pos,
        sprite_size,
        angle,
        tint,
    );

    if unit.hp < unit.max_hp
        || unit.kind == crate::model::UnitKind::Boss
        || unit.kind == crate::model::UnitKind::Tank
        || unit.kind == crate::model::UnitKind::Specter
        || unit.kind == crate::model::UnitKind::Healer
    {
        let bw = (r * 2.5).max(12.0);
        let bh = (tile * 0.10).clamp(2.5, 4.5);
        let bar_rect =
            Rect::from_center_size(pos - Vec2::new(0.0, r * 1.35 + 3.0), Vec2::new(bw, bh));
        painter.rect_filled(bar_rect, 1.5, Color32::from_rgb(12, 16, 24));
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
            let p1 = xf.world_to_screen(arena, x1, y1);
            let p2 = xf.world_to_screen(arena, x2, y2);
            let base_col = pal.tower_colors[eff.color_idx as usize % 6];
            painter.line_segment(
                [p1, p2],
                Stroke::new(
                    (5.0 * alpha_f + 1.0) * scale,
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
            for win in points.windows(2) {
                let p1 = xf.world_to_screen(arena, win[0].0, win[0].1);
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
            painter.circle_filled(
                center,
                r_px,
                Color32::from_rgba_unmultiplied(249, 115, 22, alpha / 3),
            );
            painter.circle_stroke(
                center,
                r_px,
                Stroke::new(
                    (tile * 0.055).clamp(1.2, 2.4),
                    Color32::from_rgba_unmultiplied(253, 186, 116, alpha),
                ),
            );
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
            painter.circle_filled(
                center,
                r_px,
                Color32::from_rgba_unmultiplied(34, 197, 94, alpha / 4),
            );
            painter.circle_stroke(
                center,
                r_px,
                Stroke::new(
                    (tile * 0.045).clamp(1.0, 2.0),
                    Color32::from_rgba_unmultiplied(134, 239, 172, (alpha as f32 * 0.8) as u8),
                ),
            );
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
            painter.circle_filled(
                center,
                r_px,
                Color32::from_rgba_unmultiplied(96, 165, 250, alpha / 4),
            );
            painter.circle_stroke(
                center,
                r_px,
                Stroke::new(
                    (tile * 0.045).clamp(1.1, 2.0),
                    Color32::from_rgba_unmultiplied(147, 197, 253, alpha),
                ),
            );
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
            painter.circle_filled(
                center,
                r_px,
                Color32::from_rgba_unmultiplied(52, 211, 153, alpha / 6),
            );
            painter.circle_stroke(
                center,
                r_px,
                Stroke::new(
                    (tile * 0.038).clamp(1.0, 1.7),
                    Color32::from_rgba_unmultiplied(110, 231, 183, (alpha as f32 * 0.75) as u8),
                ),
            );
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

fn draw_rotated_texture(
    painter: &Painter,
    tex: &TextureHandle,
    center: Pos2,
    size: Vec2,
    angle: f32,
    tint: Color32,
) {
    let hw = size.x * 0.5;
    let hh = size.y * 0.5;
    let (sin, cos) = angle.sin_cos();
    let rot =
        |dx: f32, dy: f32| Pos2::new(center.x + dx * cos - dy * sin, center.y + dx * sin + dy * cos);

    let mut mesh = Mesh::with_texture(tex.id());
    mesh.vertices.push(Vertex {
        pos: rot(-hw, -hh),
        uv: Pos2::new(0.0, 0.0),
        color: tint,
    });
    mesh.vertices.push(Vertex {
        pos: rot(hw, -hh),
        uv: Pos2::new(1.0, 0.0),
        color: tint,
    });
    mesh.vertices.push(Vertex {
        pos: rot(hw, hh),
        uv: Pos2::new(1.0, 1.0),
        color: tint,
    });
    mesh.vertices.push(Vertex {
        pos: rot(-hw, hh),
        uv: Pos2::new(0.0, 1.0),
        color: tint,
    });
    mesh.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
    painter.add(Shape::mesh(mesh));
}

fn blend_tint(base: Color32, tint: Color32, amount: f32) -> Color32 {
    let inv = 1.0 - amount;
    Color32::from_rgb(
        (base.r() as f32 * inv + tint.r() as f32 * amount) as u8,
        (base.g() as f32 * inv + tint.g() as f32 * amount) as u8,
        (base.b() as f32 * inv + tint.b() as f32 * amount) as u8,
    )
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

    // Blink softly during last 4 seconds before expiry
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
