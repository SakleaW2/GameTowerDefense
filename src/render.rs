use std::sync::{Arc, Mutex};

use eframe::egui::epaint::{Mesh, Vertex};
use eframe::egui::{
    self, Align2, Color32, FontId, Painter, PointerButton, Pos2, Rect, Sense, Shape, Stroke,
    TextureHandle, Vec2,
};

use crate::assets::GameAssets;
use crate::map::{
    check_free_placement, dist_to_roads, dual_waypoints, sample_path, tug_waypoints, DUAL_COLS,
    DUAL_ROWS, ROAD_CLEARANCE, TOWER_MIN_SPACING, TOWER_RADIUS, TUG_COLS, TUG_ROWS,
};
use crate::math3d::{Camera3D, Vec3};
use crate::model::{
    DropKind, EffectKind, EnemyUnit, FloatingKind, GameMode, MapLayout, PlayerId, SimSnapshot,
    SupplyDrop, Tower, TowerKind, MAX_PLAYERS,
};
use crate::neon_ui::{draw_corner_brackets, draw_perimeter_comet, NEON_AMBER};
use crate::render3d::{build_arena_scene_3d, GlRenderer3D};
use crate::theme::{ThemePalette, VisualTheme};

pub struct CanvasInput {
    pub local_player: PlayerId,
    pub target_opponent: Option<PlayerId>,
    pub active_build: Option<TowerKind>,
    pub selected_tower_id: Option<u32>,
    pub local_gold: i32,
    pub pointer_pos: Option<Pos2>,
    pub ui_time: f32,
    pub camera: Camera3D,
    pub gl_renderer: Option<Arc<Mutex<GlRenderer3D>>>,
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
    pub orbit_delta: Vec2,
    pub zoom_delta: f32,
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
        let count = sim.players.len().clamp(1, MAX_PLAYERS);

        match sim.mode {
            GameMode::PvpSend | GameMode::RaceSurvival | GameMode::ChaosRandom => {
                let inner = rect.shrink2(Vec2::new(12.0, 8.0));
                let local_idx = if local_player.index() < count {
                    local_player.index()
                } else {
                    0
                };
                let effective_local = sim.players[local_idx].id;

                let opponents: Vec<PlayerId> = sim
                    .players
                    .iter()
                    .filter(|p| p.id != effective_local)
                    .map(|p| p.id)
                    .collect();

                if opponents.is_empty() {
                    let avail_w = (inner.width() - 24.0).max(200.0);
                    let avail_h = (inner.height() - 40.0).max(200.0);
                    let tile = (avail_w / DUAL_COLS as f32)
                        .min(avail_h / DUAL_ROWS as f32)
                        .max(14.0);
                    let w = tile * DUAL_COLS as f32;
                    let h = tile * DUAL_ROWS as f32;
                    let origin = Pos2::new(
                        inner.center().x - w * 0.5,
                        inner.center().y - h * 0.5 + 12.0,
                    );
                    arenas[effective_local.index()] = Some((origin, tile, true));
                    return Self {
                        mode: sim.mode,
                        layout: sim.layout,
                        local_player: effective_local,
                        arenas,
                        left_grid_zone: None,
                        right_main_zone: Some(inner),
                        tug_origin: origin,
                        tug_tile: tile,
                    };
                }

                // Left zone: small observation grid for all other players (1..9 opponents)
                // Right zone: large primary arena for the local player
                let left_frac = if opponents.len() <= 2 { 0.34 } else { 0.41 };
                let mid_gap = 18.0_f32;
                let left_w = ((inner.width() - mid_gap) * left_frac).max(220.0);
                let left_zone = Rect::from_min_max(
                    inner.min,
                    Pos2::new(inner.left() + left_w, inner.bottom()),
                );
                let right_zone = Rect::from_min_max(
                    Pos2::new(left_zone.right() + mid_gap, inner.top()),
                    inner.max,
                );

                // Right large main field
                let main_avail_w = (right_zone.width() - 16.0).max(160.0);
                let main_avail_h = (right_zone.height() - 42.0).max(160.0);
                let main_tile = (main_avail_w / DUAL_COLS as f32)
                    .min(main_avail_h / DUAL_ROWS as f32)
                    .max(14.0);
                let main_w = main_tile * DUAL_COLS as f32;
                let main_h = main_tile * DUAL_ROWS as f32;
                let main_origin = Pos2::new(
                    right_zone.center().x - main_w * 0.5,
                    right_zone.top() + 28.0 + (main_avail_h - main_h) * 0.5,
                );
                arenas[effective_local.index()] = Some((main_origin, main_tile, true));

                // Left opponent grid: maximize tile size across candidate column counts
                let opp_count = opponents.len();
                let grid_rect = Rect::from_min_max(
                    Pos2::new(left_zone.left() + 4.0, left_zone.top() + 26.0),
                    Pos2::new(left_zone.right() - 4.0, left_zone.bottom() - 4.0),
                );
                let cell_gap_x = if opp_count <= 2 { 14.0 } else { 10.0 };
                let cell_gap_y = if opp_count <= 4 { 24.0 } else { 20.0 };

                let mut best_cols = 1usize;
                let mut best_tile = 0.0_f32;
                for cols in 1..=(opp_count.min(3)) {
                    let rows = (opp_count + cols - 1) / cols;
                    let cell_w = ((grid_rect.width() - cell_gap_x * (cols as f32 - 1.0))
                        / cols as f32)
                        .max(40.0);
                    let cell_h = ((grid_rect.height() - cell_gap_y * (rows as f32 - 1.0))
                        / rows as f32
                        - 18.0)
                        .max(40.0);
                    let cand = (cell_w / DUAL_COLS as f32).min(cell_h / DUAL_ROWS as f32);
                    if cand > best_tile {
                        best_tile = cand;
                        best_cols = cols;
                    }
                }
                // Keep spectator boards noticeably smaller than the primary right arena
                let opp_tile = best_tile.min(main_tile * 0.82).max(10.0);
                let opp_rows = (opp_count + best_cols - 1) / best_cols;
                let board_w = opp_tile * DUAL_COLS as f32;
                let board_h = opp_tile * DUAL_ROWS as f32;
                let header_h = 18.0_f32;
                let total_grid_w =
                    best_cols as f32 * board_w + (best_cols as f32 - 1.0) * cell_gap_x;
                let total_grid_h = opp_rows as f32 * (board_h + header_h)
                    + (opp_rows as f32 - 1.0) * (cell_gap_y - header_h).max(6.0);
                let start_x = grid_rect.center().x - total_grid_w * 0.5;
                let start_y = grid_rect.center().y - total_grid_h * 0.5;
                let row_step = board_h + cell_gap_y.max(header_h + 6.0);

                for (idx, opp_id) in opponents.iter().enumerate() {
                    let c = idx % best_cols;
                    let r = idx / best_cols;
                    let ox = start_x + c as f32 * (board_w + cell_gap_x);
                    let oy = start_y + header_h + r as f32 * row_step;
                    arenas[opp_id.index()] = Some((Pos2::new(ox, oy), opp_tile, false));
                }

                Self {
                    mode: sim.mode,
                    layout: sim.layout,
                    local_player: effective_local,
                    arenas,
                    left_grid_zone: Some(left_zone),
                    right_main_zone: Some(right_zone),
                    tug_origin: main_origin,
                    tug_tile: main_tile,
                }
            }
            GameMode::TugOfWar => {
                let pad = 12.0;
                let avail_w = (rect.width() - pad * 2.0).max(260.0);
                let avail_h = (rect.height() - pad * 2.0 - 30.0).max(160.0);
                let tile = (avail_w / (TUG_COLS as f32))
                    .min(avail_h / (TUG_ROWS as f32))
                    .max(14.0);
                let board_w = tile * (TUG_COLS as f32);
                let board_h = tile * (TUG_ROWS as f32);
                let origin = Pos2::new(
                    rect.center().x - board_w * 0.5,
                    rect.center().y - board_h * 0.5 + 10.0,
                );
                for p in &sim.players {
                    arenas[p.id.index()] = Some((origin, tile, true));
                }
                Self {
                    mode: sim.mode,
                    layout: sim.layout,
                    local_player,
                    arenas,
                    left_grid_zone: None,
                    right_main_zone: None,
                    tug_origin: origin,
                    tug_tile: tile,
                }
            }
        }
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

    fn world_to_screen(&self, arena: PlayerId, wx: f32, wy: f32) -> Pos2 {
        if let Some((origin, tile, _)) = self.arena_slot(arena) {
            Pos2::new(origin.x + wx * tile, origin.y + wy * tile)
        } else {
            Pos2::ZERO
        }
    }

    fn screen_to_world(&self, pos: Pos2) -> Option<(PlayerId, f32, f32)> {
        match self.mode {
            GameMode::TugOfWar => {
                let wx = (pos.x - self.tug_origin.x) / self.tug_tile;
                let wy = (pos.y - self.tug_origin.y) / self.tug_tile;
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
                        let wx = (pos.x - origin.x) / tile;
                        let wy = (pos.y - origin.y) / tile;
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
    let (response, painter) = ui.allocate_painter(avail.size(), Sense::click_and_drag());
    let rect = response.rect;
    let pal = sim.theme.palette();

    // Rich animated outer backdrop with subtle neon ambient glows
    painter.rect_filled(rect, 0.0, pal.bg_outer);
    let pulse = 0.5 + 0.5 * (input.ui_time * 1.4).sin();
    let glow_r = rect.height() * 0.55;
    let local_col = input.local_player.color();
    let opp_col = input
        .target_opponent
        .map(|id| id.color())
        .unwrap_or(pal.p2_accent);

    painter.circle_filled(
        Pos2::new(rect.left() + rect.width() * 0.22, rect.center().y),
        glow_r,
        Color32::from_rgba_unmultiplied(
            opp_col.r(),
            opp_col.g(),
            opp_col.b(),
            (9.0 + (1.0 - pulse) * 9.0) as u8,
        ),
    );
    painter.circle_filled(
        Pos2::new(rect.right() - rect.width() * 0.25, rect.center().y),
        glow_r,
        Color32::from_rgba_unmultiplied(
            local_col.r(),
            local_col.g(),
            local_col.b(),
            (11.0 + pulse * 10.0) as u8,
        ),
    );

    let xf = ArenaTransform::from_rect(sim, rect, input.local_player);
    let vp3d_rect = if sim.mode == GameMode::TugOfWar {
        Rect::from_min_max(
            Pos2::new(rect.left() + 6.0, rect.top() + 24.0),
            Pos2::new(rect.right() - 6.0, rect.bottom() - 4.0),
        )
    } else if let Some(rz) = xf.right_main_zone {
        Rect::from_min_max(
            Pos2::new(rz.left() + 2.0, rz.top() + 22.0),
            Pos2::new(rz.right() - 6.0, rz.bottom() - 4.0),
        )
    } else {
        Rect::from_min_max(
            Pos2::new(rect.left() + 6.0, rect.top() + 24.0),
            Pos2::new(rect.right() - 6.0, rect.bottom() - 4.0),
        )
    };
    let use_3d =
        input.gl_renderer.is_some() && vp3d_rect.width() > 64.0 && vp3d_rect.height() > 64.0;
    let cam_vp = input.camera.view_proj(vp3d_rect);
    let cam_eye = input.camera.eye();

    if use_3d {
        if response.dragged_by(PointerButton::Secondary)
            || response.dragged_by(PointerButton::Middle)
        {
            out.orbit_delta = response.drag_delta();
        }
        if response.hovered() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll.abs() > 0.1 {
                out.zoom_delta = scroll;
            }
        }
    }

    let hover_pos = response.hover_pos().or(input.pointer_pos);
    let hovered_world = hover_pos.and_then(|p| {
        if use_3d && vp3d_rect.contains(p) {
            cam_vp.unproject_ground(p, vp3d_rect, 0.0).and_then(|(wx, wz)| {
                if sim.mode == GameMode::TugOfWar {
                    if wx >= -0.4
                        && wx <= TUG_COLS as f32 + 0.4
                        && wz >= -0.4
                        && wz <= TUG_ROWS as f32 + 0.4
                    {
                        let hovered_side = if wx <= 9.0 { 0 } else { 1 };
                        let owner = if hovered_side == xf.local_player.tug_side() {
                            xf.local_player
                        } else {
                            PlayerId(if hovered_side == 0 { 0 } else { 1 })
                        };
                        Some((owner, wx, wz))
                    } else {
                        None
                    }
                } else if wx >= -0.4
                    && wx <= DUAL_COLS as f32 + 0.4
                    && wz >= -0.4
                    && wz <= DUAL_ROWS as f32 + 0.4
                {
                    Some((xf.local_player, wx, wz))
                } else {
                    None
                }
            })
        } else {
            xf.screen_to_world(p)
        }
    });
    out.hovered_world = hovered_world;

    if response.secondary_clicked() {
        out.right_clicked = true;
    }

    // Section framing & glowing divider in Multi-Arena Dual modes
    if let (Some(left_z), Some(right_z)) = (xf.left_grid_zone, xf.right_main_zone) {
        let div_x = (left_z.right() + right_z.left()) * 0.5;
        painter.line_segment(
            [
                Pos2::new(div_x, left_z.top() + 8.0),
                Pos2::new(div_x, left_z.bottom() - 8.0),
            ],
            Stroke::new(
                1.6_f32,
                Color32::from_rgba_unmultiplied(local_col.r(), local_col.g(), local_col.b(), 65),
            ),
        );
        let left_title = if matches!(sim.mode, GameMode::PvpSend | GameMode::ChaosRandom) {
            format!(
                "НАБЛЮДЕНИЕ • СОПЕРНИКИ ({}) — клик выберет цель",
                sim.players.len().saturating_sub(1)
            )
        } else {
            format!(
                "НАБЛЮДЕНИЕ • СОПЕРНИКИ ({})",
                sim.players.len().saturating_sub(1)
            )
        };
        painter.text(
            Pos2::new(left_z.center().x, left_z.top() + 10.0),
            Align2::CENTER_CENTER,
            left_title,
            FontId::proportional(11.5),
            Color32::from_rgb(148, 163, 184),
        );
        let right_title = if use_3d {
            "ВАША 3D АРЕНА  •  ПКМ-драг: вращать камеру  |  Колесо: зум"
        } else {
            "ВАША ОСНОВНАЯ АРЕНА (СВОБОДНОЕ СТРОИТЕЛЬСТВО)"
        };
        painter.text(
            Pos2::new(right_z.center().x, right_z.top() + 10.0),
            Align2::CENTER_CENTER,
            right_title,
            FontId::proportional(12.0),
            local_col,
        );
    } else if use_3d {
        painter.text(
            Pos2::new(vp3d_rect.center().x, rect.top() + 11.0),
            Align2::CENTER_CENTER,
            "3D ПОЛЕ БОЯ  •  ПКМ-драг: вращать камеру  |  Колесо: зум",
            FontId::proportional(12.0),
            local_col,
        );
    }

    // 1. Draw Left Opponent Spectator Boards in 2D (or full 2D fallback if GL unavailable)
    match sim.mode {
        GameMode::PvpSend | GameMode::RaceSurvival | GameMode::ChaosRandom => {
            for p_state in &sim.players {
                let is_local = p_state.id == xf.local_player;
                if is_local && use_3d {
                    continue;
                }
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
            if !use_3d {
                draw_tug_board(&painter, xf, sim, assets, &pal, xf.local_player, input.ui_time);
            }
        }
    }

    // Helper: returns true if this player's objects are rendered on 2D minimaps rather than the 3D scene
    let is_2d_entity = |owner: PlayerId| -> bool {
        if !use_3d {
            true
        } else {
            sim.mode != GameMode::TugOfWar && owner != xf.local_player
        }
    };

    // 1b. Build Exclusion Guides in 2D (fallback only when 3D isn't active)
    if !use_3d && input.active_build.is_some() {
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
                painter.circle_filled(c, ex_r, warn_col);
                painter.circle_stroke(c, ex_r, Stroke::new(1.0_f32, warn_edge));
            }
        }
    }

    // 2. Selected Tower Range Highlight (2D boards)
    if !use_3d {
        if let Some(sel_id) = input.selected_tower_id {
            if let Some(t) = sim.towers.iter().find(|t| t.id == sel_id) {
                let arena = t.owner;
                let tile = xf.arena_tile(arena);
                let center = xf.world_to_screen(arena, t.x, t.y);
                if arena == xf.local_player {
                    out.selected_tower_screen = Some((center, tile));
                }
                let stats = t.kind.stats(t.level);
                let r_px = stats.range * tile;
                let col = pal.tower_colors[t.kind.index()];
                painter.circle_filled(
                    center,
                    r_px,
                    Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 28),
                );
                painter.circle_stroke(center, r_px, Stroke::new(2.0_f32, col));
            }
        }
    }

    // 3. Towers (2D Spectator Minimaps or fallback)
    for tower in &sim.towers {
        if !is_2d_entity(tower.owner) || xf.arena_slot(tower.owner).is_none() {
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

    // 4. Units (2D Spectator Minimaps or fallback)
    for unit in &sim.units {
        if !is_2d_entity(unit.target_player) || xf.arena_slot(unit.target_player).is_none() {
            continue;
        }
        draw_unit(&painter, xf, unit, sim.theme, &pal, assets);
    }

    // 5. Styled Projectiles (2D Spectator Minimaps or fallback)
    for proj in &sim.projectiles {
        if !is_2d_entity(proj.target_arena) || xf.arena_slot(proj.target_arena).is_none() {
            continue;
        }
        draw_projectile(&painter, xf, proj, sim.theme, &pal);
    }

    // 6. Visual Effects (2D Spectator Minimaps or fallback)
    for eff in &sim.effects {
        let show_2d = match eff.kind {
            EffectKind::Beam { arena, .. }
            | EffectKind::Explosion { arena, .. }
            | EffectKind::FrostRing { arena, .. } => is_2d_entity(arena),
            EffectKind::ClashSpark { .. } => !use_3d,
        };
        if show_2d {
            draw_effect(&painter, xf, eff, &pal);
        }
    }

    // 6b. Interactive Supply Drops (2D Spectator Minimaps or fallback)
    for drop in &sim.supply_drops {
        if !is_2d_entity(drop.arena) || xf.arena_slot(drop.arena).is_none() {
            continue;
        }
        let is_hovered = drop.arena == xf.local_player
            && hovered_world.map_or(false, |(ho, wx, wy)| {
                ho == xf.local_player && ((drop.x - wx).powi(2) + (drop.y - wy).powi(2) <= 0.52_f32.powi(2))
            });
        draw_supply_drop(&painter, xf, drop, input.ui_time, is_hovered);
    }

    // 7. Floating Texts (2D Spectator boards; 3D board projects below!)
    for ft in &sim.floating_texts {
        if !is_2d_entity(ft.arena) {
            continue;
        }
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

    // 7b. Eliminated dim overlays in DualArena modes (left spectators)
    if sim.mode != GameMode::TugOfWar {
        for p_state in &sim.players {
            if !p_state.eliminated || (p_state.id == xf.local_player && use_3d) {
                continue;
            }
            if let Some((origin, tile, _)) = xf.arena_slot(p_state.id) {
                let b_rect = Rect::from_min_size(
                    origin,
                    Vec2::new(tile * DUAL_COLS as f32, tile * DUAL_ROWS as f32),
                );
                painter.rect_filled(
                    b_rect,
                    6.0,
                    Color32::from_rgba_unmultiplied(8, 12, 22, 165),
                );
                let sz = (tile * 0.72).clamp(12.0, 24.0);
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

    // 7c. TRUE 3D OPENGL BATTLEFIELD PASS + 3D->2D HUD OVERLAYS!
    if use_3d {
        if let Some(gl_rc) = input.gl_renderer.clone() {
            painter.rect_stroke(
                vp3d_rect,
                8.0_f32,
                Stroke::new(
                    1.6_f32,
                    Color32::from_rgba_unmultiplied(local_col.r(), local_col.g(), local_col.b(), 110),
                ),
            );
            let scene = build_arena_scene_3d(
                sim,
                xf.local_player,
                input.selected_tower_id,
                input.active_build,
                hovered_world,
                input.local_gold,
                input.ui_time,
                cam_vp,
                cam_eye,
            );
            let vp_clip = painter.with_clip_rect(vp3d_rect);
            vp_clip.add(egui::PaintCallback {
                rect: vp3d_rect,
                callback: Arc::new(eframe::egui_glow::CallbackFn::new(move |_info, painter| {
                    if let Ok(mut renderer) = gl_rc.lock() {
                        renderer.draw(painter.gl(), &scene);
                    }
                })),
            });

            // 3D->2D Projected Screen-Space Overlays (Unit HP bars, Tower Lv, SupplyDrop labels, Citadel HP, Quick-Menu anchor)
            let is_tug = sim.mode == GameMode::TugOfWar;

            // Selected tower anchor for floating Quick-Menu popup
            if let Some(sel_id) = input.selected_tower_id {
                if let Some(t) = sim
                    .towers
                    .iter()
                    .find(|t| t.id == sel_id && (is_tug || t.owner == xf.local_player))
                {
                    if let Some(scr) = cam_vp.project_point(Vec3::new(t.x, 0.85, t.y), vp3d_rect) {
                        out.selected_tower_screen = Some((scr, 44.0));
                    }
                }
            }

            // Tower level badges for upgraded/selected towers
            for t in &sim.towers {
                if (!is_tug && t.owner != xf.local_player) || t.level < 2 {
                    continue;
                }
                if let Some(scr) = cam_vp.project_point(Vec3::new(t.x, 0.88, t.y), vp3d_rect) {
                    if vp3d_rect.contains(scr) {
                        let stars = "★".repeat(t.level as usize);
                        vp_clip.text(
                            scr,
                            Align2::CENTER_CENTER,
                            stars,
                            FontId::proportional(10.0),
                            Color32::from_rgb(250, 204, 21),
                        );
                    }
                }
            }

            // 3D Unit HP bars
            for u in &sim.units {
                if !is_tug && u.target_player != xf.local_player {
                    continue;
                }
                let uh = if u.kind == crate::model::UnitKind::Boss { 1.05 } else { 0.56 };
                if let Some(scr) = cam_vp.project_point(Vec3::new(u.x, uh, u.y), vp3d_rect) {
                    if vp3d_rect.contains(scr) {
                        let bw = if u.kind == crate::model::UnitKind::Boss { 38.0 } else { 24.0 };
                        let bh = 4.0;
                        let frac = (u.hp / u.max_hp.max(1.0)).clamp(0.0, 1.0);
                        let bg = Rect::from_min_size(scr - Vec2::new(bw * 0.5, 0.0), Vec2::new(bw, bh));
                        vp_clip.rect_filled(bg, 1.5, Color32::from_rgba_unmultiplied(10, 14, 24, 210));
                        let fg = Rect::from_min_size(bg.min, Vec2::new(bw * frac, bh));
                        let hcol = if frac > 0.5 {
                            Color32::from_rgb(74, 222, 128)
                        } else if frac > 0.25 {
                            Color32::from_rgb(250, 204, 21)
                        } else {
                            Color32::from_rgb(248, 113, 113)
                        };
                        vp_clip.rect_filled(fg, 1.5, hcol);
                    }
                }
            }

            // 3D Citadel HP badges
            if is_tug {
                for (side, cx, col) in [(0, 0.5, pal.p1_accent), (1, 17.5, pal.p2_accent)] {
                    if let Some(p) = sim.players.iter().find(|p| p.id.tug_side() == side) {
                        if let Some(scr) = cam_vp.project_point(Vec3::new(cx, 1.32, 5.0), vp3d_rect) {
                            vp_clip.text(
                                scr,
                                Align2::CENTER_CENTER,
                                format!("🏰 {}", p.hp),
                                FontId::proportional(13.0),
                                col,
                            );
                        }
                    }
                }
            } else {
                let base = dual_waypoints(sim.layout, xf.local_player)
                    .last()
                    .copied()
                    .unwrap_or((8.5, 8.6));
                let me_p = &sim.players[xf.local_player.index()];
                if let Some(scr) = cam_vp.project_point(Vec3::new(base.0, 1.35, base.1), vp3d_rect) {
                    vp_clip.text(
                        scr,
                        Align2::CENTER_CENTER,
                        format!("🏰 HP {}/{}", me_p.hp, me_p.max_hp),
                        FontId::proportional(12.5),
                        local_col,
                    );
                }
                if me_p.eliminated {
                    vp_clip.rect_filled(
                        vp3d_rect,
                        6.0,
                        Color32::from_rgba_unmultiplied(8, 12, 22, 155),
                    );
                    vp_clip.text(
                        vp3d_rect.center(),
                        Align2::CENTER_CENTER,
                        "ВЫ ВЫБЫЛИ — НАБЛЮДАЙТЕ ЗА ОСТАВШИМИСЯ ИГРОКАМИ",
                        FontId::proportional(18.0),
                        Color32::from_rgb(248, 113, 113),
                    );
                }
            }

            // 3D Supply Drop labels
            for d in &sim.supply_drops {
                if !is_tug && d.arena != xf.local_player {
                    continue;
                }
                let is_hov = hovered_world.map_or(false, |(ho, wx, wz)| {
                    (is_tug || ho == xf.local_player)
                        && ((d.x - wx).powi(2) + (d.y - wz).powi(2) <= 0.55_f32.powi(2))
                });
                if let Some(scr) = cam_vp.project_point(Vec3::new(d.x, 1.05, d.y), vp3d_rect) {
                    if vp3d_rect.contains(scr) {
                        let txt = if is_hov {
                            format!("🎁 {} (Клик!)", d.kind.label())
                        } else {
                            "🎁".to_string()
                        };
                        vp_clip.text(
                            scr,
                            Align2::CENTER_CENTER,
                            txt,
                            FontId::proportional(if is_hov { 12.0 } else { 14.0 }),
                            Color32::from_rgb(250, 204, 21),
                        );
                    }
                }
            }

            // 3D Floating Texts
            for ft in &sim.floating_texts {
                if !is_tug && ft.arena != xf.local_player {
                    continue;
                }
                let lift = (1.1 - ft.ttl.min(1.1)) * 0.55;
                if let Some(scr) = cam_vp.project_point(Vec3::new(ft.x, 0.72 + lift, ft.y), vp3d_rect) {
                    if vp3d_rect.contains(scr) {
                        let alpha = ((ft.ttl.min(0.6) / 0.6) * 255.0) as u8;
                        let col = match ft.kind {
                            FloatingKind::Gold => Color32::from_rgba_unmultiplied(250, 204, 21, alpha),
                            FloatingKind::Damage => Color32::from_rgba_unmultiplied(248, 113, 113, alpha),
                            FloatingKind::Info => Color32::from_rgba_unmultiplied(125, 211, 252, alpha),
                        };
                        vp_clip.text(
                            scr + Vec2::new(1.0, 1.0),
                            Align2::CENTER_CENTER,
                            &ft.text,
                            FontId::proportional(13.0),
                            Color32::from_rgba_unmultiplied(0, 0, 0, alpha / 2),
                        );
                        vp_clip.text(
                            scr,
                            Align2::CENTER_CENTER,
                            &ft.text,
                            FontId::proportional(13.0),
                            col,
                        );
                    }
                }
            }

            // 3D Hover Build Price / Reason text above ghost tower
            if let (Some(build_kind), Some((h_owner, wx, wz))) = (input.active_build, hovered_world) {
                if is_tug || h_owner == xf.local_player {
                    if let Some(scr) = cam_vp.project_point(Vec3::new(wx, 1.05, wz), vp3d_rect) {
                        let owned_count =
                            sim.towers.iter().filter(|t| t.owner == xf.local_player).count();
                        let req_cost = if sim.mode == GameMode::ChaosRandom {
                            TowerKind::chaos_roll_cost(owned_count, sim.wave.max(1))
                        } else {
                            build_kind.dynamic_build_cost(owned_count, sim.wave.max(1))
                        };
                        let placement_res = if !is_tug && h_owner != xf.local_player {
                            Err("Территория соперника!")
                        } else {
                            check_free_placement(
                                sim.mode,
                                sim.layout,
                                h_owner,
                                wx,
                                wz,
                                &sim.towers,
                            )
                        };
                        if let Err(reason) = placement_res {
                            vp_clip.text(
                                scr,
                                Align2::CENTER_CENTER,
                                reason,
                                FontId::proportional(12.5),
                                Color32::from_rgb(252, 165, 165),
                            );
                        } else if input.local_gold < req_cost {
                            let lbl = if sim.mode == GameMode::ChaosRandom {
                                format!("🎲 Нужно {} зол.", req_cost)
                            } else {
                                format!("Нужно {} зол.", req_cost)
                            };
                            vp_clip.text(
                                scr,
                                Align2::CENTER_CENTER,
                                lbl,
                                FontId::proportional(12.5),
                                Color32::from_rgb(252, 165, 165),
                            );
                        } else {
                            let lbl = if sim.mode == GameMode::ChaosRandom {
                                format!("🎲 {} зол.", req_cost)
                            } else {
                                format!("{} зол.", req_cost)
                            };
                            vp_clip.text(
                                scr,
                                Align2::CENTER_CENTER,
                                lbl,
                                FontId::proportional(12.5),
                                Color32::from_rgb(134, 239, 172),
                            );
                        }
                    }
                }
            }
        }
    }

    // 8. Free-Placement Hover / Drag Ghost Preview (2D fallback when GL disabled)
    if !use_3d {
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
        } else {
            check_free_placement(sim.mode, sim.layout, h_owner, wx, wy, &sim.towers)
        };
        let is_valid = placement_res.is_ok() && affordable;
        let ring_col = if is_valid {
            Color32::from_rgb(74, 222, 128)
        } else {
            Color32::from_rgb(248, 113, 113)
        };

        let stats = build_kind.stats(1);
        let r_px = stats.range * tile;
        painter.circle_filled(
            center,
            r_px,
            Color32::from_rgba_unmultiplied(ring_col.r(), ring_col.g(), ring_col.b(), 22),
        );
        painter.circle_stroke(
            center,
            r_px,
            Stroke::new(
                1.6_f32,
                Color32::from_rgba_unmultiplied(ring_col.r(), ring_col.g(), ring_col.b(), 170),
            ),
        );

        painter.circle_filled(
            center,
            footprint_r,
            Color32::from_rgba_unmultiplied(ring_col.r(), ring_col.g(), ring_col.b(), 70),
        );
        painter.circle_stroke(center, footprint_r, Stroke::new(2.2_f32, ring_col));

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
    }

    // 9. Handle Click (supports both 3D ground hit and 3D height-projected screen hit!)
    if response.clicked_by(PointerButton::Primary) {
        let click_pos = response.interact_pointer_pos();
        if let Some((owner, wx, wy)) = hovered_world {
            let hit_drop = if owner == xf.local_player {
                let d_r_sq = 0.56_f32.powi(2);
                sim.supply_drops.iter().find(|d| {
                    d.arena == owner
                        && (((d.x - wx).powi(2) + (d.y - wy).powi(2) <= d_r_sq)
                            || (use_3d
                                && click_pos.map_or(false, |cp| {
                                    cam_vp
                                        .project_point(Vec3::new(d.x, 0.45, d.y), vp3d_rect)
                                        .map_or(false, |sp| sp.distance(cp) <= 26.0)
                                })))
                })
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
                let hit_r_sq = (TOWER_RADIUS + 0.10).powi(2);
                let hit_tower = sim.towers.iter().find(|t| {
                    t.owner == owner
                        && (((t.x - wx).powi(2) + (t.y - wy).powi(2) <= hit_r_sq)
                            || (use_3d
                                && input.active_build.is_none()
                                && click_pos.map_or(false, |cp| {
                                    cam_vp
                                        .project_point(Vec3::new(t.x, 0.34, t.y), vp3d_rect)
                                        .map_or(false, |sp| sp.distance(cp) <= 24.0)
                                })))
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
    let Some((origin, tile, is_main)) = xf.arena_slot(arena) else {
        return;
    };
    let board_rect = Rect::from_min_size(
        origin,
        Vec2::new(tile * DUAL_COLS as f32, tile * DUAL_ROWS as f32),
    );
    painter.rect_filled(
        board_rect.expand(3.0),
        7.0,
        Color32::from_rgba_unmultiplied(0, 0, 0, 90),
    );
    painter.rect_filled(board_rect, 6.0, pal.board_bg);

    let p_state = &sim.players[arena.index()];
    let accent = arena.color();

    let badge = if is_local {
        format!(
            "▶ {} (ВЫ) • ♥{}/{}",
            p_state.name, p_state.hp, p_state.max_hp
        )
    } else if p_state.eliminated {
        format!("{} • ВЫБЫЛ", p_state.name)
    } else if is_target {
        format!(
            "🎯 {} • ♥{}/{}",
            p_state.name, p_state.hp, p_state.max_hp
        )
    } else {
        format!(
            "{} • ♥{}/{}",
            p_state.name, p_state.hp, p_state.max_hp
        )
    };
    let font_sz = if is_main {
        13.5
    } else {
        (tile * 0.44).clamp(10.0, 12.5)
    };
    painter.text(
        Pos2::new(board_rect.center().x, board_rect.top() - 9.0),
        Align2::CENTER_CENTER,
        badge,
        FontId::proportional(font_sz),
        if is_target {
            NEON_AMBER
        } else if p_state.eliminated {
            Color32::from_rgb(148, 163, 184)
        } else {
            accent
        },
    );

    // Continuous realistic terrain & atmospheric shading clipped cleanly inside arena
    let clipped = painter.with_clip_rect(board_rect);
    draw_board_atmosphere(&clipped, board_rect, sim.theme);
    draw_continuous_terrain(
        &clipped,
        xf,
        sim.mode,
        sim.layout,
        arena,
        DUAL_COLS as f32,
        DUAL_ROWS as f32,
        sim.theme,
        pal,
        sim.elapsed,
    );

    // Multi-pass realistic road polyline
    let wps = dual_waypoints(sim.layout, arena);
    draw_road_polyline(&clipped, xf, arena, &wps, sim.theme, pal, sim.elapsed);

    // Animated Spawn Vortex Portal
    let spawn = xf.world_to_screen(arena, wps[0].0, wps[0].1);
    draw_spawn_portal(&clipped, spawn, tile * 0.36, sim.elapsed);

    // Detailed Citadel Sprite
    let base = wps.last().copied().unwrap_or((8.5, 8.6));
    let base_pos = xf.world_to_screen(arena, base.0, base.1);
    draw_citadel(
        painter,
        base_pos,
        tile * 0.96,
        accent,
        p_state.hp,
        p_state.max_hp,
        assets.citadel(sim.theme),
        ui_time,
    );

    // Animated neon arena border
    if is_local {
        let pulse = 0.6 + 0.4 * (ui_time * 2.8).sin();
        painter.rect_stroke(
            board_rect.expand(3.0),
            9.0_f32,
            Stroke::new(
                4.0_f32,
                Color32::from_rgba_unmultiplied(
                    accent.r(),
                    accent.g(),
                    accent.b(),
                    (38.0 * pulse) as u8,
                ),
            ),
        );
        painter.rect_stroke(board_rect, 6.0_f32, Stroke::new(2.2_f32, accent));
        draw_perimeter_comet(painter, board_rect, (ui_time * 0.16) % 1.0, accent);
        draw_corner_brackets(painter, board_rect, 16.0, accent);
    } else if is_target {
        let pulse = 0.65 + 0.35 * (ui_time * 4.0).sin();
        painter.rect_stroke(
            board_rect.expand(2.5),
            7.0_f32,
            Stroke::new(
                3.0_f32,
                Color32::from_rgba_unmultiplied(
                    NEON_AMBER.r(),
                    NEON_AMBER.g(),
                    NEON_AMBER.b(),
                    (75.0 * pulse) as u8,
                ),
            ),
        );
        painter.rect_stroke(board_rect, 6.0_f32, Stroke::new(2.0_f32, NEON_AMBER));
        draw_corner_brackets(painter, board_rect, (tile * 0.45).clamp(6.0, 12.0), NEON_AMBER);
    } else if is_hovered_opp && !p_state.eliminated {
        painter.rect_stroke(
            board_rect,
            6.0_f32,
            Stroke::new(1.8_f32, Color32::from_rgb(203, 213, 225)),
        );
    } else {
        painter.rect_stroke(
            board_rect,
            6.0_f32,
            Stroke::new(
                1.4_f32,
                Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 105),
            ),
        );
    }
}

fn draw_tug_board(
    painter: &Painter,
    xf: ArenaTransform,
    sim: &SimSnapshot,
    assets: &GameAssets,
    pal: &ThemePalette,
    local_player: PlayerId,
    ui_time: f32,
) {
    let origin = xf.tug_origin;
    let tile = xf.tug_tile;
    let board_rect = Rect::from_min_size(
        origin,
        Vec2::new(tile * TUG_COLS as f32, tile * TUG_ROWS as f32),
    );
    painter.rect_filled(
        board_rect.expand(4.0),
        8.0,
        Color32::from_rgba_unmultiplied(0, 0, 0, 90),
    );
    painter.rect_filled(board_rect, 6.0, pal.board_bg);

    let left_names: Vec<&str> = sim
        .players
        .iter()
        .filter(|p| p.id.tug_side() == 0)
        .map(|p| p.name.as_str())
        .collect();
    let right_names: Vec<&str> = sim
        .players
        .iter()
        .filter(|p| p.id.tug_side() == 1)
        .map(|p| p.name.as_str())
        .collect();

    let p1_hp = sim
        .players
        .iter()
        .find(|p| p.id.tug_side() == 0 && !p.eliminated)
        .or_else(|| sim.players.iter().find(|p| p.id.tug_side() == 0))
        .map(|p| (p.hp, p.max_hp))
        .unwrap_or((0, 20));
    let p2_hp = sim
        .players
        .iter()
        .find(|p| p.id.tug_side() == 1 && !p.eliminated)
        .or_else(|| sim.players.iter().find(|p| p.id.tug_side() == 1))
        .map(|p| (p.hp, p.max_hp))
        .unwrap_or((0, 20));

    let p1_label = if local_player.tug_side() == 0 {
        format!("▶ {} (ВАША СТОРОНА — ЛЕВО)", left_names.join(", "))
    } else {
        format!("{} (ЛЕВАЯ СТОРОНА)", left_names.join(", "))
    };
    let p2_label = if local_player.tug_side() == 1 {
        format!("▶ {} (ВАША СТОРОНА — ПРАВО)", right_names.join(", "))
    } else {
        format!("{} (ПРАВАЯ СТОРОНА)", right_names.join(", "))
    };

    painter.text(
        Pos2::new(origin.x + tile * 4.5, board_rect.top() - 14.0),
        Align2::CENTER_CENTER,
        p1_label,
        FontId::proportional(13.0),
        pal.p1_accent,
    );
    painter.text(
        Pos2::new(origin.x + tile * 13.5, board_rect.top() - 14.0),
        Align2::CENTER_CENTER,
        p2_label,
        FontId::proportional(13.0),
        pal.p2_accent,
    );

    let p1_half = Rect::from_min_size(origin, Vec2::new(tile * 9.0, tile * TUG_ROWS as f32));
    let p2_half = Rect::from_min_size(
        Pos2::new(origin.x + tile * 9.0, origin.y),
        Vec2::new(tile * 9.0, tile * TUG_ROWS as f32),
    );
    painter.rect_filled(
        p1_half,
        0.0,
        if local_player.tug_side() == 0 {
            blend_tint(pal.tile_even, pal.p1_accent, 0.06)
        } else {
            pal.tile_even
        },
    );
    painter.rect_filled(
        p2_half,
        0.0,
        if local_player.tug_side() == 1 {
            blend_tint(pal.tile_even, pal.p2_accent, 0.06)
        } else {
            pal.tile_odd
        },
    );

    let c1_zone = Rect::from_min_size(origin, Vec2::new(tile * 1.0, tile * TUG_ROWS as f32));
    let c2_zone = Rect::from_min_size(
        Pos2::new(origin.x + tile * 17.0, origin.y),
        Vec2::new(tile * 1.0, tile * TUG_ROWS as f32),
    );
    painter.rect_filled(
        c1_zone,
        0.0,
        Color32::from_rgba_unmultiplied(pal.p1_accent.r(), pal.p1_accent.g(), pal.p1_accent.b(), 24),
    );
    painter.rect_filled(
        c2_zone,
        0.0,
        Color32::from_rgba_unmultiplied(pal.p2_accent.r(), pal.p2_accent.g(), pal.p2_accent.b(), 24),
    );

    let clipped = painter.with_clip_rect(board_rect);
    draw_board_atmosphere(&clipped, board_rect, sim.theme);
    draw_continuous_terrain(
        &clipped,
        xf,
        sim.mode,
        sim.layout,
        PlayerId::P1,
        TUG_COLS as f32,
        TUG_ROWS as f32,
        sim.theme,
        pal,
        sim.elapsed,
    );

    for lane in 0..=1u8 {
        let wps = tug_waypoints(lane, PlayerId::P2);
        draw_road_polyline(&clipped, xf, PlayerId::P1, &wps, sim.theme, pal, sim.elapsed);
    }

    let mid_x = origin.x + 9.0 * tile;
    painter.line_segment(
        [Pos2::new(mid_x, origin.y), Pos2::new(mid_x, board_rect.bottom())],
        Stroke::new(2.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 95)),
    );

    painter.text(
        Pos2::new(mid_x, origin.y + tile * 2.15),
        Align2::CENTER_CENTER,
        "▲ ВЕРХНЯЯ ЛИНИЯ",
        FontId::proportional(11.5),
        Color32::from_rgba_unmultiplied(241, 245, 249, 180),
    );
    painter.text(
        Pos2::new(mid_x, origin.y + tile * 7.85),
        Align2::CENTER_CENTER,
        "▼ НИЖНЯЯ ЛИНИЯ",
        FontId::proportional(11.5),
        Color32::from_rgba_unmultiplied(241, 245, 249, 180),
    );

    let c1_pos = xf.world_to_screen(PlayerId::P1, 0.5, 5.0);
    let c2_pos = xf.world_to_screen(PlayerId::P1, 17.5, 5.0);
    let cit_tex = assets.citadel(sim.theme);
    draw_citadel(
        painter,
        c1_pos,
        tile * 1.15,
        pal.p1_accent,
        p1_hp.0,
        p1_hp.1,
        cit_tex,
        ui_time,
    );
    draw_citadel(
        painter,
        c2_pos,
        tile * 1.15,
        pal.p2_accent,
        p2_hp.0,
        p2_hp.1,
        cit_tex,
        ui_time,
    );

    let accent = if local_player.tug_side() == 0 {
        pal.p1_accent
    } else {
        pal.p2_accent
    };
    let pulse = 0.6 + 0.4 * (ui_time * 2.6).sin();
    painter.rect_stroke(
        board_rect.expand(3.0),
        9.0_f32,
        Stroke::new(
            3.5_f32,
            Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), (32.0 * pulse) as u8),
        ),
    );
    painter.rect_stroke(board_rect, 6.0_f32, Stroke::new(2.0_f32, pal.panel_border));
    draw_perimeter_comet(painter, board_rect, (ui_time * 0.14) % 1.0, accent);
    draw_corner_brackets(painter, board_rect, 16.0, accent);
}

fn draw_board_atmosphere(painter: &Painter, rect: Rect, theme: VisualTheme) {
    // Top-left directional warm/cool sunlight sheen
    let light_col = match theme {
        VisualTheme::Fantasy => Color32::from_rgba_unmultiplied(210, 245, 160, 14),
        VisualTheme::SciFi => Color32::from_rgba_unmultiplied(56, 189, 248, 16),
        VisualTheme::Military => Color32::from_rgba_unmultiplied(226, 212, 168, 14),
    };
    painter.circle_filled(
        Pos2::new(rect.left() + rect.width() * 0.18, rect.top() + rect.height() * 0.18),
        rect.width() * 0.48,
        light_col,
    );

    // Subtle soft ambient occlusion inner vignette at edges for depth
    let shadow_col = Color32::from_rgba_unmultiplied(0, 0, 0, 48);
    painter.rect_stroke(rect.shrink(3.0), 4.0, Stroke::new(8.0_f32, shadow_col));

    // Biome background structural layer (offset architectural plating for SciFi / meadow ridges)
    if theme == VisualTheme::SciFi {
        let seam = Color32::from_rgba_unmultiplied(56, 189, 248, 18);
        let seam_dark = Color32::from_rgba_unmultiplied(4, 10, 22, 65);
        let step_x = rect.width() / 4.0;
        let step_y = rect.height() / 3.0;
        for row in 0..3 {
            let y = rect.top() + row as f32 * step_y;
            if row > 0 {
                painter.line_segment(
                    [Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)],
                    Stroke::new(1.5_f32, seam_dark),
                );
                painter.line_segment(
                    [Pos2::new(rect.left(), y + 1.5), Pos2::new(rect.right(), y + 1.5)],
                    Stroke::new(0.8_f32, seam),
                );
            }
            // Staggered brick-like alloy bulkhead seams
            let shift = if row % 2 == 1 { step_x * 0.5 } else { 0.0 };
            for col in 1..5 {
                let x = rect.left() + col as f32 * step_x - shift;
                if x > rect.left() + 8.0 && x < rect.right() - 8.0 {
                    painter.line_segment(
                        [Pos2::new(x, y), Pos2::new(x, y + step_y)],
                        Stroke::new(1.2_f32, seam_dark),
                    );
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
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
            let dir = Vec2::new(ang.cos(), ang.sin());
            let perp = Vec2::new(-dir.y, dir.x);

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
        let dir = Vec2::new(ang.cos(), ang.sin());
        let perp = Vec2::new(-dir.y, dir.x);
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
        _ => tower.angle,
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
        let dir = Vec2::new(tower.angle.cos(), tower.angle.sin());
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
    let angle = (ny - unit.y).atan2(nx - unit.x);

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
        _ => {
            let rad = match proj.kind {
                TowerKind::Splash => tile * 0.15,
                TowerKind::Slow => tile * 0.13,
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
    match eff.kind {
        EffectKind::Beam {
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
            let base_col = pal.tower_colors[eff.color_idx as usize % 4];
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
        EffectKind::Explosion {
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
        EffectKind::FrostRing {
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
        EffectKind::ClashSpark { x, y } => {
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

    let (accent, glyph) = match drop.kind {
        DropKind::GoldChest => (Color32::from_rgb(250, 204, 21), "💰"),
        DropKind::IncomeBoost => (Color32::from_rgb(74, 222, 128), "📈"),
        DropKind::BattleFrenzy => (Color32::from_rgb(56, 189, 248), "⚡"),
        DropKind::CitadelShield => (Color32::from_rgb(244, 114, 182), "🛡"),
    };

    // Blink softly during last 4 seconds before expiry
    let alpha_mult = if drop.ttl < 4.0 {
        0.5 + 0.5 * (ui_time * 10.0).sin().abs()
    } else {
        1.0
    };
    let a_u8 = |base: u8| -> u8 { ((base as f32) * alpha_mult).clamp(0.0, 255.0) as u8 };

    let pulse = 0.65 + 0.35 * (ui_time * 4.5).sin();
    let r = tile * if is_hovered { 0.34 } else { 0.29 };

    // Ground shadow + outer neon aura
    painter.circle_filled(
        Pos2::new(base_pos.x, base_pos.y + tile * 0.14),
        r * 0.85,
        Color32::from_rgba_unmultiplied(0, 0, 0, a_u8(85)),
    );
    painter.circle_filled(
        pos,
        r * (1.45 + 0.2 * pulse),
        Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), a_u8(36)),
    );
    painter.circle_stroke(
        pos,
        r * (1.28 + 0.16 * pulse),
        Stroke::new(
            (tile * 0.055).max(1.2),
            Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), a_u8(205)),
        ),
    );

    // Core dark glass diamond
    let pts = vec![
        Pos2::new(pos.x, pos.y - r),
        Pos2::new(pos.x + r, pos.y),
        Pos2::new(pos.x, pos.y + r),
        Pos2::new(pos.x - r, pos.y),
    ];
    painter.add(Shape::convex_polygon(
        pts,
        Color32::from_rgba_unmultiplied(12, 20, 38, a_u8(235)),
        Stroke::new(
            (tile * 0.06).max(1.4),
            Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), a_u8(240)),
        ),
    ));

    if tile >= 14.0 {
        painter.text(
            pos,
            Align2::CENTER_CENTER,
            glyph,
            FontId::proportional((tile * 0.36).clamp(10.0, 18.0)),
            Color32::from_rgba_unmultiplied(255, 255, 255, a_u8(255)),
        );
    }

    if is_hovered && tile >= 22.0 {
        painter.text(
            pos - Vec2::new(0.0, r + 11.0),
            Align2::CENTER_CENTER,
            format!("🎁 {} (Клик!)", drop.kind.label()),
            FontId::proportional(11.0),
            accent,
        );
    }
}
