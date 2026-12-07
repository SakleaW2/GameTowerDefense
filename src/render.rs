use eframe::egui::epaint::{Mesh, Vertex};
use eframe::egui::{
    self, Align2, Color32, FontId, Painter, Pos2, Rect, Sense, Shape, Stroke, TextureHandle, Vec2,
};

use crate::assets::GameAssets;
use crate::map::{
    check_free_placement_full, check_sandbox_placement, coop_citadel_pos, coop_dimensions,
    coop_lane_count, coop_waypoints, dist_to_roads_with_players, dual_waypoints, sample_path,
    sandbox_scaled_waypoints, tri_all_roads, tri_citadel_pos, tri_frontline_waypoints,
    tri_sector_owner, tri_spoke_waypoints, tug_waypoints, DUAL_COLS, DUAL_ROWS, ROAD_CLEARANCE,
    ROAD_HALF_WIDTH, TOWER_MIN_SPACING, TOWER_RADIUS, TRI_COLS, TRI_NEXUS, TRI_ROWS, TUG_COLS,
    TUG_ROWS,
};
use crate::model::{
    format_compact_hp, format_gold_i64, BiomeKind, DropKind, EffectKind, EnemyUnit, Farm,
    FloatingKind, GameMode, MapLayout, PlayerId, SandboxTileProp, SimSnapshot, SkinId, SupplyDrop,
    Tower, TowerKind, UnitKind, FARM_INCOME_INTERVAL, MAX_PLAYERS,
};
use crate::theme::{ThemePalette, VisualTheme};
use crate::ui_kit::{
    draw_chamfer_panel, draw_icon, UiIcon, ACCENT_GOLD, BG_INSET, BG_PANEL, BORDER_SUBTLE,
};

pub const ALLY_GREEN: Color32 = Color32::from_rgb(74, 222, 128);
pub const ENEMY_RED: Color32 = Color32::from_rgb(244, 63, 94);
pub const NEUTRAL_BLUE: Color32 = Color32::from_rgb(56, 189, 248);

#[derive(Debug, Clone, Copy)]
pub struct SkinVisualStyle {
    pub sprite_tint: Color32,
    pub metal_rim: Color32,
    pub core_glow: Color32,
    pub sparkle: Color32,
}

/// Purely cosmetic visual shader palette applied across ALL epochs (1500, 2026, 2077).
pub fn skin_visual_style(_theme: VisualTheme, skin: SkinId) -> Option<SkinVisualStyle> {
    if skin == SkinId::Standard2077 {
        return None;
    }
    Some(match skin {
        SkinId::Standard2077 => unreachable!(),
        SkinId::SilverChrome => SkinVisualStyle {
            sprite_tint: Color32::from_rgb(112, 198, 255),
            metal_rim: Color32::from_rgb(165, 240, 255),
            core_glow: Color32::from_rgb(56, 224, 255),
            sparkle: Color32::from_rgb(224, 252, 255),
        },
        SkinId::SilverValkyrie => SkinVisualStyle {
            sprite_tint: Color32::from_rgb(196, 118, 255),
            metal_rim: Color32::from_rgb(232, 114, 255),
            core_glow: Color32::from_rgb(214, 72, 255),
            sparkle: Color32::from_rgb(252, 210, 255),
        },
        SkinId::GoldImperial => SkinVisualStyle {
            sprite_tint: Color32::from_rgb(255, 186, 48),
            metal_rim: Color32::from_rgb(255, 218, 36),
            core_glow: Color32::from_rgb(255, 200, 0),
            sparkle: Color32::from_rgb(255, 252, 200),
        },
        SkinId::GoldSolaris => SkinVisualStyle {
            sprite_tint: Color32::from_rgb(255, 92, 82),
            metal_rim: Color32::from_rgb(255, 58, 76),
            core_glow: Color32::from_rgb(255, 86, 42),
            sparkle: Color32::from_rgb(255, 218, 175),
        },
    })
}

fn draw_skin_sparkle(painter: &Painter, pos: Pos2, radius: f32, col: Color32) {
    painter.line_segment(
        [pos - Vec2::new(radius, 0.0), pos + Vec2::new(radius, 0.0)],
        Stroke::new(1.3_f32, col),
    );
    painter.line_segment(
        [pos - Vec2::new(0.0, radius), pos + Vec2::new(0.0, radius)],
        Stroke::new(1.3_f32, col),
    );
}

/// Global scale & ground-pivot constants measured by `tools/pack_all_tower_sheets.py`
/// and `tools/pack_citadels_portals.py` across all Blender PBR sprites.
const TOWER_SHEET_SCALE: f32 = 1.95;
const TOWER_ANCHOR_Y: f32 = 0.6994;
const FARM_SHEET_SCALE: f32 = 2.0691;
const FARM_ANCHOR_Y: f32 = 0.6950;
const CITADEL_SHEET_SCALE: f32 = 2.60;
const CITADEL_ANCHOR_Y: f32 = 0.7276;
const PORTAL_SHEET_SCALE: f32 = 1.92;
const PORTAL_ANCHOR_Y: f32 = 0.7362;
/// World (0,0,0) contact anchor measured by `tools/pack_all_unit_sprites.py` across 2x1 strips.
const UNIT_ANCHOR_Y: f32 = 0.72;

pub struct CanvasInput {
    pub local_player: PlayerId,
    pub target_opponent: Option<PlayerId>,
    pub active_build: Option<TowerKind>,
    pub active_build_farm: bool,
    pub selected_tower_id: Option<u32>,
    pub selected_farm_id: Option<u32>,
    pub local_gold: i64,
    pub pointer_pos: Option<Pos2>,
    pub ui_time: f32,
    pub camera_zoom: f32,
    pub camera_pan: Vec2,
}

#[derive(Default)]
pub struct CanvasOutput {
    pub hovered_world: Option<(PlayerId, f32, f32)>,
    pub clicked_world: Option<(PlayerId, f32, f32)>,
    pub hovered_tower_id: Option<u32>,
    pub clicked_tower_id: Option<u32>,
    pub hovered_farm_id: Option<u32>,
    pub clicked_farm_id: Option<u32>,
    pub clicked_drop_id: Option<u32>,
    pub clicked_opponent: Option<PlayerId>,
    pub inspect_opponent: Option<PlayerId>,
    pub selected_tower_screen: Option<(Pos2, f32)>,
    pub selected_farm_screen: Option<(Pos2, f32)>,
    pub right_clicked: bool,
    pub zoom_delta: f32,
    pub pan_delta: Vec2,
    pub reset_camera: bool,
}

#[derive(Clone, Copy)]
struct ArenaTransform {
    mode: GameMode,
    layout: MapLayout,
    player_count: usize,
    local_player: PlayerId,
    sandbox_dims: (usize, usize),
    arenas: [Option<(Pos2, f32, bool)>; MAX_PLAYERS],
    left_grid_zone: Option<Rect>,
    right_main_zone: Option<Rect>,
    tug_origin: Pos2,
    tug_tile: f32,
}

fn sandbox_route(sim: &SimSnapshot) -> Vec<(f32, f32)> {
    if let Some(sb) = &sim.sandbox {
        if sb.custom_waypoints.len() >= 2 {
            sb.custom_waypoints.clone()
        } else {
            sandbox_scaled_waypoints(sim.layout, sb.cols, sb.rows)
        }
    } else {
        dual_waypoints(sim.layout, PlayerId::P1)
    }
}

impl ArenaTransform {
    fn from_rect(sim: &SimSnapshot, rect: Rect, local_player: PlayerId, zoom: f32, pan: Vec2) -> Self {
        let mut arenas = [None; MAX_PLAYERS];
        let field = rect.shrink2(Vec2::new(10.0, 6.0));
        let shared = sim.mode.is_shared_board();
        let player_count = sim.players.len().max(1);
        let sandbox_dims = sim
            .sandbox
            .as_ref()
            .map_or((DUAL_COLS as usize, DUAL_ROWS as usize), |s| (s.cols, s.rows));
        let foes: Vec<_> = sim
            .players
            .iter()
            .filter(|p| p.id != local_player)
            .map(|p| p.id)
            .collect();
        let sidebar = if shared {
            Some(Rect::from_min_max(
                field.min,
                Pos2::new(
                    field.left() + (field.width() * 0.215).clamp(256.0, 368.0),
                    field.bottom(),
                ),
            ))
        } else if !foes.is_empty() {
            Some(Rect::from_min_max(
                field.min,
                Pos2::new(field.left() + field.width() * 0.175, field.bottom()),
            ))
        } else {
            None
        };
        let main = Rect::from_min_max(
            Pos2::new(
                sidebar.map_or(field.left(), |side| side.right() + 14.0),
                field.top(),
            ),
            field.max,
        );
        let size = match sim.mode {
            GameMode::TugOfWar => Vec2::new(TUG_COLS as f32, TUG_ROWS as f32),
            GameMode::CoopVsAi => {
                let (cw, ch) = coop_dimensions(player_count);
                Vec2::new(cw as f32, ch as f32)
            }
            GameMode::Triumvirate => Vec2::new(TRI_COLS as f32, TRI_ROWS as f32),
            GameMode::Sandbox => Vec2::new(sandbox_dims.0 as f32, sandbox_dims.1 as f32),
            _ => Vec2::splat(DUAL_ROWS as f32),
        };
        let (fit_origin, fit_tile) = Self::fit(main.shrink2(Vec2::new(12.0, 26.0)), size);
        let z = zoom.clamp(0.55, 2.80);
        let tile = (fit_tile * z).max(1.0);
        let origin = fit_origin + Self::project(size * 0.5) * (fit_tile - tile) + pan;
        arenas[local_player.index()] = Some((origin, tile, true));

        if let Some(side) = sidebar.filter(|_| !shared) {
            let rows = foes.len().clamp(2, 5);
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
            player_count,
            local_player,
            sandbox_dims,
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
        if self.mode.is_shared_board() {
            self.tug_tile
        } else {
            self.arenas
                .get(arena.index())
                .and_then(|x| *x)
                .map(|(_, tile, _)| tile)
                .unwrap_or(self.tug_tile)
        }
    }

    fn arena_slot(&self, arena: PlayerId) -> Option<(Pos2, f32, bool)> {
        if self.mode.is_shared_board() {
            Some((self.tug_origin, self.tug_tile, true))
        } else {
            self.arenas.get(arena.index()).and_then(|x| *x)
        }
    }

    fn arena_board_rect(&self, arena: PlayerId) -> Option<Rect> {
        self.arena_slot(arena)?;
        let (w, h) = match self.mode {
            GameMode::TugOfWar => (TUG_COLS, TUG_ROWS),
            GameMode::CoopVsAi => coop_dimensions(self.player_count),
            GameMode::Triumvirate => (TRI_COLS, TRI_ROWS),
            GameMode::Sandbox if arena == PlayerId::P1 => (self.sandbox_dims.0 as i32, self.sandbox_dims.1 as i32),
            _ => (DUAL_COLS, DUAL_ROWS),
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
        let in_left_sidebar = self
            .left_grid_zone
            .zip(self.right_main_zone)
            .is_some_and(|(lz, rz)| pos.x <= (lz.right() + rz.left()) * 0.5);
        match self.mode {
            GameMode::TugOfWar => {
                if in_left_sidebar {
                    return None;
                }
                let Vec2 { x: wx, y: wy } =
                    Self::unproject((pos - self.tug_origin) / self.tug_tile);
                if wx >= 0.0 && wx < TUG_COLS as f32 && wy >= 0.0 && wy < TUG_ROWS as f32 {
                    let hovered_side = if wx <= TUG_COLS as f32 * 0.5 { 0 } else { 1 };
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
            GameMode::CoopVsAi => {
                if in_left_sidebar {
                    return None;
                }
                let Vec2 { x: wx, y: wy } =
                    Self::unproject((pos - self.tug_origin) / self.tug_tile);
                let (cw, ch) = coop_dimensions(self.player_count);
                if wx >= 0.0 && wx < cw as f32 && wy >= 0.0 && wy < ch as f32 {
                    Some((self.local_player, wx, wy))
                } else {
                    None
                }
            }
            GameMode::Triumvirate => {
                if in_left_sidebar {
                    return None;
                }
                let Vec2 { x: wx, y: wy } =
                    Self::unproject((pos - self.tug_origin) / self.tug_tile);
                if wx >= 0.0 && wx < TRI_COLS as f32 && wy >= 0.0 && wy < TRI_ROWS as f32 {
                    let owner = tri_sector_owner(wx, wy).unwrap_or(self.local_player);
                    Some((owner, wx, wy))
                } else {
                    None
                }
            }
            _ => {
                for (i, slot_opt) in self.arenas.iter().enumerate() {
                    let is_local_slot = i == self.local_player.index();
                    if is_local_slot && in_left_sidebar {
                        continue;
                    }
                    if !is_local_slot && !in_left_sidebar && self.left_grid_zone.is_some() {
                        continue;
                    }
                    if let Some((origin, tile, _)) = *slot_opt {
                        let Vec2 { x: wx, y: wy } = Self::unproject((pos - origin) / tile);
                        let (bw, bh) = if self.mode == GameMode::Sandbox && i == 0 {
                            (self.sandbox_dims.0 as f32, self.sandbox_dims.1 as f32)
                        } else {
                            (DUAL_COLS as f32, DUAL_ROWS as f32)
                        };
                        if wx >= 0.0 && wx < bw && wy >= 0.0 && wy < bh {
                            return Some((PlayerId(i as u8), wx, wy));
                        }
                    }
                }
                None
            }
        }
    }
}

/// Evaluates whether a building hit-test score is tighter than the current best candidate.
fn building_hit_score(
    pos: Pos2,
    center: Pos2,
    tile: f32,
    scale_lv: f32,
    body_y_factor: f32,
    body_rx_factor: f32,
    body_ry_factor: f32,
    full_3d_hitbox: bool,
) -> Option<f32> {
    if !full_3d_hitbox {
        return None;
    }
    let rx_base = (tile * 0.48).max(14.0);
    let ry_base = (tile * 0.26).max(9.0);
    let base_score = ((pos.x - center.x) / rx_base).powi(2) + ((pos.y - center.y) / ry_base).powi(2);

    let body_c = Pos2::new(center.x, center.y - tile * body_y_factor * scale_lv);
    let rx_body = (tile * body_rx_factor * scale_lv).max(13.0);
    let ry_body = (tile * body_ry_factor * scale_lv).max(13.0);
    let body_score =
        ((pos.x - body_c.x) / rx_body).powi(2) + ((pos.y - body_c.y) / ry_body).powi(2);

    let best = base_score.min(body_score);
    (best <= 1.0).then_some(best)
}

/// Screen + world hit-test for the local player's towers and farms across all modes and camera zooms.
fn hit_test_owned_buildings(
    sim: &SimSnapshot,
    xf: ArenaTransform,
    pos: Pos2,
    hovered_world: Option<(PlayerId, f32, f32)>,
    full_3d_hitbox: bool,
) -> (Option<u32>, Option<u32>) {
    if xf.arena_slot(xf.local_player).is_none() {
        return (None, None);
    }
    let tile = xf.arena_tile(xf.local_player);
    let world_r_sq = if full_3d_hitbox {
        (TOWER_RADIUS + 0.14).powi(2)
    } else {
        (TOWER_RADIUS + 0.05).powi(2)
    };

    let mut best_tower: Option<(f32, f32, u32)> = None;
    for t in &sim.towers {
        if t.owner != xf.local_player {
            continue;
        }
        let scale_lv = match t.level {
            1 => 0.92,
            2 => 0.96,
            3 => 1.00,
            4 => 1.05,
            _ => 1.10,
        };
        let center = xf.world_to_screen(t.owner, t.x, t.y);
        let sprite_score = building_hit_score(
            pos,
            center,
            tile,
            scale_lv,
            0.36,
            0.44,
            0.44,
            full_3d_hitbox,
        );
        let world_score = hovered_world
            .filter(|(o, _, _)| *o == t.owner || sim.mode.is_shared_board())
            .and_then(|(_, wx, wy)| {
                let d_sq = (t.x - wx).powi(2) + (t.y - wy).powi(2);
                (d_sq <= world_r_sq).then_some(d_sq / world_r_sq.max(0.01))
            });
        if let Some(score) = match (sprite_score, world_score) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        } {
            let depth = t.x + t.y;
            let replace = best_tower.is_none_or(|(best_s, best_d, _)| {
                score + 0.08 < best_s || ((score - best_s).abs() <= 0.08 && depth > best_d)
            });
            if replace {
                best_tower = Some((score, depth, t.id));
            }
        }
    }
    if let Some((_, _, tid)) = best_tower {
        return (Some(tid), None);
    }

    let mut best_farm: Option<(f32, f32, u32)> = None;
    for f in &sim.farms {
        if f.owner != xf.local_player {
            continue;
        }
        let center = xf.world_to_screen(f.owner, f.x, f.y);
        let sprite_score = building_hit_score(
            pos,
            center,
            tile,
            1.0,
            0.30,
            0.46,
            0.38,
            full_3d_hitbox,
        );
        let world_score = hovered_world
            .filter(|(o, _, _)| *o == f.owner || sim.mode.is_shared_board())
            .and_then(|(_, wx, wy)| {
                let d_sq = (f.x - wx).powi(2) + (f.y - wy).powi(2);
                (d_sq <= world_r_sq).then_some(d_sq / world_r_sq.max(0.01))
            });
        if let Some(score) = match (sprite_score, world_score) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        } {
            let depth = f.x + f.y;
            let replace = best_farm.is_none_or(|(best_s, best_d, _)| {
                score + 0.08 < best_s || ((score - best_s).abs() <= 0.08 && depth > best_d)
            });
            if replace {
                best_farm = Some((score, depth, f.id));
            }
        }
    }
    (None, best_farm.map(|(_, _, fid)| fid))
}

#[derive(Clone, Copy)]
enum ArchKind {
    House,
    Skyscraper,
    Factory,
    Warehouse,
    Watchtower,
    Ruins,
    Bridge,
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
    ArchBuilding {
        arena: PlayerId,
        wx: f32,
        wy: f32,
        kind: ArchKind,
        scale: f32,
        flip: bool,
    },
    Tower {
        tower: &'a Tower,
        is_selected: bool,
        in_overdrive: bool,
    },
    Farm {
        farm: &'a Farm,
        is_selected: bool,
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
    Portal {
        arena: PlayerId,
        wx: f32,
        wy: f32,
    },
    SandboxBlock {
        arena: PlayerId,
        wx: f32,
        wy: f32,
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
    let (response, painter) = ui.allocate_painter(avail.size(), Sense::click_and_drag());
    let rect = response.rect;
    let pal = sim.theme.palette();

    let xf = ArenaTransform::from_rect(sim, rect, input.local_player, input.camera_zoom, input.camera_pan);
    let (left_clip, main_clip, sidebar_div_x) =
        if let (Some(left_z), Some(right_z)) = (xf.left_grid_zone, xf.right_main_zone) {
            let div_x = (left_z.right() + right_z.left()) * 0.5;
            (
                Some(Rect::from_min_max(rect.min, Pos2::new(div_x, rect.bottom()))),
                Rect::from_min_max(Pos2::new(div_x + 1.0, rect.top()), rect.max),
                Some(div_x),
            )
        } else {
            (None, rect, None)
        };
    let main_painter = painter.with_clip_rect(main_clip);
    let arena_clip_rect = |arena: PlayerId| -> Rect {
        if sim.mode.is_shared_board() || arena == xf.local_player {
            main_clip
        } else if let Some(board) = xf.arena_board_rect(arena) {
            let card = opp_card_rect(board, xf.arena_tile(arena)).expand(1.5);
            left_clip.map_or(card, |lc| card.intersect(lc))
        } else {
            left_clip.unwrap_or(rect)
        }
    };
    let arena_painter_for = |arena: PlayerId| -> Painter {
        if sim.mode.is_shared_board() || arena == xf.local_player {
            main_painter.clone()
        } else {
            painter.with_clip_rect(arena_clip_rect(arena))
        }
    };

    // Theme + Biome matched full-bleed isometric valley / deck / sea backdrop!
    draw_green_valley_backdrop(&painter, rect, xf, sim.theme, sim.biome, sim.elapsed, assets);

    let hover_pos = response
        .hover_pos()
        .or(input.pointer_pos.filter(|pos| rect.contains(*pos)));
    let hovered_world = hover_pos.and_then(|p| xf.screen_to_world(p));
    out.hovered_world = hovered_world;
    let over_main = hover_pos.is_some_and(|p| main_clip.contains(p));
    let is_building_mode = input.active_build.is_some() || input.active_build_farm;
    if over_main {
        if let Some(hp) = hover_pos {
            let (htid, hfid) = hit_test_owned_buildings(
                sim,
                xf,
                hp,
                hovered_world,
                !is_building_mode,
            );
            out.hovered_tower_id = htid;
            out.hovered_farm_id = hfid;
            if (htid.is_some() || hfid.is_some()) && !is_building_mode {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
        }
    }

    // Mouse-wheel camera zoom & middle-drag (or Shift+drag) panning over the main arena
    if over_main {
        let scroll = ui.input(|i| {
            let s = i.smooth_scroll_delta.y;
            if s.abs() > 0.1 { s } else { i.raw_scroll_delta.y }
        });
        if scroll.abs() > 0.25 {
            out.zoom_delta = scroll;
        }
        let pan_drag = ui.input(|i| {
            if i.pointer.button_down(egui::PointerButton::Middle)
                || (i.modifiers.shift && i.pointer.primary_down())
            {
                i.pointer.delta()
            } else {
                Vec2::ZERO
            }
        });
        if pan_drag.length_sq() > 0.01 {
            out.pan_delta = pan_drag;
        }
    }
    if response.double_clicked() && out.hovered_tower_id.is_none() {
        let clicked_mini_opp = if !sim.mode.is_shared_board() {
            hover_pos.and_then(|position| {
                sim.players
                    .iter()
                    .find(|player| {
                        player.id != xf.local_player
                            && !player.eliminated
                            && xf.arena_board_rect(player.id).is_some_and(|board| {
                                opp_card_rect(board, xf.arena_tile(player.id)).contains(position)
                            })
                    })
                    .map(|player| player.id)
            })
        } else {
            None
        };
        if let Some(opp_id) = clicked_mini_opp {
            out.inspect_opponent = Some(opp_id);
        } else {
            out.reset_camera = true;
        }
    }

    if response.secondary_clicked() {
        out.right_clicked = true;
    }

    // Non-shared modes draw opponent minimaps inside left_grid_zone, so frame its glass backdrop before Step 1
    if !sim.mode.is_shared_board() {
        if let (Some(left_z), Some(div_x)) = (xf.left_grid_zone, sidebar_div_x) {
            painter.rect_filled(
                Rect::from_min_max(rect.min, Pos2::new(div_x, rect.bottom())),
                0.0,
                Color32::from_rgba_unmultiplied(8, 17, 26, 232),
            );
            painter.line_segment(
                [Pos2::new(div_x, left_z.top() + 6.0), Pos2::new(div_x, left_z.bottom() - 6.0)],
                Stroke::new(1.5_f32, BORDER_SUBTLE),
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
    }

    // 1. Draw Plateau, Grass Terrain Tiles, and Textured Stone Roads
    match sim.mode {
        GameMode::PvpSend | GameMode::RaceSurvival | GameMode::ChaosRandom | GameMode::Sandbox => {
            for p_state in &sim.players {
                let is_local = p_state.id == xf.local_player;
                let is_target = !is_local && input.target_opponent == Some(p_state.id);
                let is_hovered_opp = !is_local
                    && sim.mode.allows_sending()
                    && input.active_build.is_none()
                    && hovered_world.map_or(false, |(id, _, _)| id == p_state.id);
                let base_painter = arena_painter_for(p_state.id);
                draw_dual_board_base(
                    &base_painter,
                    xf,
                    p_state.id,
                    sim,
                    assets,
                    &pal,
                    is_local,
                    is_target,
                    is_hovered_opp,
                );
            }
        }
        GameMode::Triumvirate => {
            draw_triumvirate_board_base(&main_painter, xf, sim, assets, &pal, input.target_opponent);
        }
        GameMode::TugOfWar => {
            draw_tug_board_base(&main_painter, xf, sim, assets, &pal);
        }
        GameMode::CoopVsAi => {
            draw_coop_board_base(&main_painter, xf, sim, assets, &pal);
        }
    }

    // 2. Depth-Sorted Props, Towers, Units, and Citadels per Arena
    let mut arenas_to_draw: Vec<PlayerId> =
        if sim.mode.is_shared_board() {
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
        if is_main || sim.mode.is_shared_board() {
            let (bw, bh) = match sim.mode {
                GameMode::TugOfWar => (TUG_COLS as f32, TUG_ROWS as f32),
                GameMode::CoopVsAi => {
                    let (cw, ch) = coop_dimensions(sim.players.len());
                    (cw as f32, ch as f32)
                }
                GameMode::Triumvirate => (TRI_COLS as f32, TRI_ROWS as f32),
                GameMode::Sandbox if arena == PlayerId::P1 => {
                    sim.sandbox
                        .as_ref()
                        .map_or((DUAL_COLS as f32, DUAL_ROWS as f32), |s| (s.cols as f32, s.rows as f32))
                }
                _ => (DUAL_COLS as f32, DUAL_ROWS as f32),
            };
            collect_border_props(sim.layout, sim.theme, sim.biome, arena, bw, bh, &mut items);
        }
        if sim.mode == GameMode::Sandbox && arena == PlayerId::P1 {
            if let Some(sb) = &sim.sandbox {
                for ob in &sb.obstacles {
                    if ob.kind == SandboxTileProp::Obstacle {
                        items.push((ob.x + ob.y, DepthItem::SandboxBlock { arena, wx: ob.x, wy: ob.y }));
                    }
                }
                for &(px, py) in &sb.extra_portals {
                    items.push((px + py, DepthItem::Portal { arena, wx: px, wy: py }));
                }
            }
        }

        // Towers in this arena
        for tower in &sim.towers {
            let belongs = if sim.mode.is_shared_board() {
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

        // Farms in this arena
        for farm in &sim.farms {
            let belongs = if sim.mode.is_shared_board() {
                arena == PlayerId::P1
            } else {
                farm.owner == arena
            };
            if !belongs {
                continue;
            }
            let is_selected = input.selected_farm_id == Some(farm.id);
            items.push((
                farm.x + farm.y,
                DepthItem::Farm { farm, is_selected },
            ));
        }

        // Units in this arena
        for unit in &sim.units {
            let belongs = if sim.mode.is_shared_board() {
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
            let cy = TUG_ROWS as f32 * 0.5;
            for (side, x) in [(0, 0.65), (1, TUG_COLS as f32 - 0.65)] {
                if let Some(_p) = sim
                    .players
                    .iter()
                    .find(|p| p.id.tug_side() == side && !p.eliminated)
                    .or_else(|| sim.players.iter().find(|p| p.id.tug_side() == side))
                {
                    let is_ally = side == xf.local_player.tug_side();
                    let accent = if is_ally { ALLY_GREEN } else { ENEMY_RED };
                    items.push((
                        x + cy,
                        DepthItem::Citadel {
                            arena: PlayerId::P1,
                            wx: x,
                            wy: cy,
                            accent,
                            is_enemy_tint: !is_ally,
                        },
                    ));
                }
            }
        } else if sim.mode == GameMode::CoopVsAi {
            let n = sim.players.len().max(2);
            let lanes = coop_lane_count(n);
            for lane in 0..lanes {
                let route = coop_waypoints(n, lane);
                if let Some(&(px, py)) = route.first() {
                    items.push((
                        px + py,
                        DepthItem::Portal {
                            arena: PlayerId::P1,
                            wx: px,
                            wy: py,
                        },
                    ));
                }
            }
            let (cx, cy) = coop_citadel_pos(n);
            items.push((
                cx + cy,
                DepthItem::Citadel {
                    arena: PlayerId::P1,
                    wx: cx,
                    wy: cy,
                    accent: ALLY_GREEN,
                    is_enemy_tint: false,
                },
            ));
        } else if sim.mode == GameMode::Triumvirate {
            items.push((
                TRI_NEXUS.0 + TRI_NEXUS.1,
                DepthItem::Portal {
                    arena: PlayerId::P1,
                    wx: TRI_NEXUS.0,
                    wy: TRI_NEXUS.1,
                },
            ));
            for p in &sim.players {
                let (cx, cy) = tri_citadel_pos(p.id);
                let is_local = p.id == xf.local_player;
                let accent = if !is_local && input.target_opponent == Some(p.id) {
                    ACCENT_GOLD
                } else if is_local {
                    ALLY_GREEN
                } else {
                    p.id.color()
                };
                items.push((
                    cx + cy,
                    DepthItem::Citadel {
                        arena: PlayerId::P1,
                        wx: cx,
                        wy: cy,
                        accent,
                        is_enemy_tint: !is_local,
                    },
                ));
            }
        } else {
            let route = if sim.mode == GameMode::Sandbox && arena == PlayerId::P1 {
                sandbox_route(sim)
            } else {
                dual_waypoints(sim.layout, arena)
            };
            // Enemy Spawn Portal depth-sorted right at route start
            let (px, py) = route[0];
            items.push((
                px + py,
                DepthItem::Portal {
                    arena,
                    wx: px,
                    wy: py,
                },
            ));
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

        // Clip both ground rings and sorted 3D sprites strictly to this arena's UI zone
        let arena_painter = arena_painter_for(arena);

        // Ground selection rings & overdrive under sprites
        for (_, item) in &items {
            let sel_pos = match item {
                DepthItem::Tower {
                    tower,
                    is_selected,
                    in_overdrive,
                } => {
                    let c = xf.world_to_screen(tower.owner, tower.x, tower.y);
                    let t_tile = xf.arena_tile(tower.owner);
                    if *in_overdrive {
                        let pulse = 0.88 + 0.12 * (sim.elapsed * 12.0).sin();
                        arena_painter.add(Shape::convex_polygon(
                            ArenaTransform::ground_disk(c, t_tile * 0.56 * pulse),
                            Color32::from_rgba_unmultiplied(34, 211, 238, 22),
                            Stroke::new(1.8_f32, Color32::from_rgb(34, 211, 238)),
                        ));
                    }
                    is_selected.then_some((c, t_tile, Color32::from_rgb(56, 206, 255)))
                }
                DepthItem::Farm { farm, is_selected } => {
                    let c = xf.world_to_screen(farm.owner, farm.x, farm.y);
                    let f_tile = xf.arena_tile(farm.owner);
                    is_selected.then_some((c, f_tile, ACCENT_GOLD))
                }
                _ => None,
            };
            if let Some((c, t_tile, glow_col)) = sel_pos {
                let pulse = 0.94 + 0.06 * (sim.elapsed * 5.0).sin();
                let oct = |rad: f32| -> Vec<Pos2> {
                    (0..8)
                        .map(|i| {
                            let a = i as f32 * std::f32::consts::FRAC_PI_4 + std::f32::consts::FRAC_PI_8;
                            Pos2::new(c.x + a.cos() * rad, c.y + a.sin() * rad * 0.48)
                        })
                        .collect()
                };
                arena_painter.add(Shape::convex_polygon(
                    oct(t_tile * 0.76 * pulse),
                    Color32::from_rgba_unmultiplied(glow_col.r(), glow_col.g(), glow_col.b(), 42),
                    Stroke::new(3.6_f32, Color32::from_rgba_unmultiplied(glow_col.r(), glow_col.g(), glow_col.b(), 115)),
                ));
                arena_painter.add(Shape::convex_polygon(
                    oct(t_tile * 0.68 * pulse),
                    Color32::from_rgba_unmultiplied(255, 255, 255, 28),
                    Stroke::new(2.0_f32, glow_col),
                ));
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
                    draw_prop_pine(&arena_painter, xf, arena, wx, wy, kind_idx, scale, flip, sim.theme, assets);
                }
                DepthItem::ArchBuilding {
                    arena,
                    wx,
                    wy,
                    kind,
                    scale,
                    flip,
                } => {
                    draw_arch_building(&arena_painter, xf, arena, wx, wy, kind, scale, flip, sim.theme, sim.biome, sim.elapsed);
                }
                DepthItem::Tower {
                    tower,
                    is_selected,
                    in_overdrive,
                } => {
                    let owner_skin = sim
                        .players
                        .get(tower.owner.index())
                        .map(|p| p.skin)
                        .unwrap_or_default();
                    draw_tower(
                        &arena_painter,
                        xf,
                        tower,
                        sim.theme,
                        owner_skin,
                        &pal,
                        assets,
                        is_selected,
                        in_overdrive,
                        sim.elapsed,
                    );
                }
                DepthItem::Farm { farm, is_selected } => {
                    let owner_skin = sim
                        .players
                        .get(farm.owner.index())
                        .map(|p| p.skin)
                        .unwrap_or_default();
                    draw_farm(
                        &arena_painter,
                        xf,
                        farm,
                        sim.theme,
                        owner_skin,
                        assets,
                        is_selected,
                        sim.elapsed,
                    );
                }
                DepthItem::Unit { unit } => {
                    draw_unit(&arena_painter, xf, unit, sim.theme, &pal, assets);
                }
                DepthItem::Citadel {
                    arena,
                    wx,
                    wy,
                    accent,
                    is_enemy_tint,
                } => {
                    let c = xf.world_to_screen(arena, wx, wy);
                    let owner_skin = sim
                        .players
                        .get(arena.index())
                        .map(|p| p.skin)
                        .unwrap_or_default();
                    draw_citadel(
                        &arena_painter,
                        c,
                        tile,
                        accent,
                        is_enemy_tint,
                        sim.theme,
                        owner_skin,
                        assets.citadel(sim.theme),
                        input.ui_time,
                    );
                }
                DepthItem::Portal { arena, wx, wy } => {
                    let c = xf.world_to_screen(arena, wx, wy);
                    draw_spawn_portal(
                        &arena_painter,
                        c,
                        tile,
                        assets.portal(sim.theme),
                        sim.theme,
                        sim.elapsed,
                    );
                }
                DepthItem::SandboxBlock { arena, wx, wy } => {
                    let c = xf.world_to_screen(arena, wx, wy);
                    let (top_c, l_c, r_c, edge_c) = match sim.theme {
                        VisualTheme::Fantasy => (
                            Color32::from_rgb(138, 134, 128),
                            Color32::from_rgb(104, 100, 94),
                            Color32::from_rgb(76, 72, 68),
                            Color32::from_rgb(245, 194, 92),
                        ),
                        VisualTheme::Military => (
                            Color32::from_rgb(118, 124, 118),
                            Color32::from_rgb(86, 92, 86),
                            Color32::from_rgb(62, 68, 62),
                            Color32::from_rgb(250, 204, 21),
                        ),
                        VisualTheme::SciFi => (
                            Color32::from_rgb(48, 72, 104),
                            Color32::from_rgb(32, 52, 82),
                            Color32::from_rgb(20, 34, 58),
                            Color32::from_rgb(56, 206, 255),
                        ),
                    };
                    draw_iso_prism(&arena_painter, c, tile, 0.36, 0.36, tile * 0.44, top_c, l_c, r_c, edge_c);
                }
            }
        }
    }

    // 3. Projectiles & Visual Effects (clipped strictly to target arena zone)
    for proj in &sim.projectiles {
        if xf.arena_slot(proj.target_arena).is_none() {
            continue;
        }
        let owner_skin = sim
            .players
            .get(proj.owner.index())
            .map(|p| p.skin)
            .unwrap_or_default();
        let proj_painter = arena_painter_for(proj.target_arena);
        draw_projectile(&proj_painter, xf, proj, sim.theme, owner_skin, &pal, sim.elapsed);
    }

    for eff in &sim.effects {
        let eff_painter = if sim.mode.is_shared_board() {
            main_painter.clone()
        } else {
            let eff_arena = match &eff.kind {
                EffectKind::Beam { arena, .. }
                | EffectKind::ChainBolt { arena, .. }
                | EffectKind::Explosion { arena, .. }
                | EffectKind::AcidPool { arena, .. }
                | EffectKind::FrostRing { arena, .. }
                | EffectKind::HealPulse { arena, .. }
                | EffectKind::SuperweaponImpact { arena, .. } => *arena,
                EffectKind::ClashSpark { .. } => PlayerId::P1,
            };
            arena_painter_for(eff_arena)
        };
        draw_effect(&eff_painter, xf, eff, sim.theme, &pal, sim.elapsed);
    }

    // 4. Overlay Pass: Range Circles, Selection Rings, Level Pips, HP Bars, Drops, Floating Text, Placement Ghost
    if let Some(sel_id) = input.selected_tower_id {
        if let Some(t) = sim.towers.iter().find(|t| t.id == sel_id) {
            let arena = t.owner;
            let rng_painter = arena_painter_for(arena);
            let tile = xf.arena_tile(arena);
            let center = xf.world_to_screen(arena, t.x, t.y);
            if arena == xf.local_player {
                out.selected_tower_screen = Some((center, tile));
            }
            let stats = t.kind.stats(t.level);
            let eff_range = stats.range * sim.players[arena.index()].effective_range_mult();
            let r_px = eff_range * tile;
            let cyan = Color32::from_rgb(76, 214, 255);
            // Glowing cyan attack-range circle (outer bloom halo + translucent fill + crisp cyan rim)
            rng_painter.add(Shape::convex_polygon(
                ArenaTransform::ground_disk(center, r_px + 2.5),
                Color32::TRANSPARENT,
                Stroke::new(4.5_f32, Color32::from_rgba_unmultiplied(14, 165, 255, 72)),
            ));
            rng_painter.add(Shape::convex_polygon(
                ArenaTransform::ground_disk(center, r_px),
                Color32::from_rgba_unmultiplied(56, 198, 255, 36),
                Stroke::new(2.1_f32, cyan),
            ));
            rng_painter.add(Shape::convex_polygon(
                ArenaTransform::ground_disk(center, r_px * 0.96),
                Color32::TRANSPARENT,
                Stroke::new(0.9_f32, Color32::from_rgba_unmultiplied(210, 246, 255, 110)),
            ));

            // Floating chamfered "Радиус атаки" callout badge pinned mathematically to ellipse perimeter
            if arena == xf.local_player && tile >= 20.0 {
                let badge_w = 138.0_f32;
                let badge_h = 44.0_f32;
                let rim_ang = 0.24_f32;
                let main_r = xf.right_main_zone.unwrap_or(rect);
                let mut anchor_pt = Pos2::new(
                    center.x + rim_ang.cos() * r_px,
                    center.y + rim_ang.sin() * r_px * 0.48,
                );
                let mut bx = anchor_pt.x + 22.0;
                if bx + badge_w > main_r.right() - 320.0 {
                    anchor_pt = Pos2::new(
                        center.x - rim_ang.cos() * r_px,
                        center.y + rim_ang.sin() * r_px * 0.48,
                    );
                    bx = (anchor_pt.x - badge_w - 22.0).max(main_r.left() + 10.0);
                }
                let by = (anchor_pt.y - badge_h * 0.5)
                    .clamp(main_r.top() + 12.0, main_r.bottom() - badge_h - 12.0);
                let badge_rect = Rect::from_min_size(Pos2::new(bx, by), Vec2::new(badge_w, badge_h));
                let lead_end = if badge_rect.left() > center.x {
                    Pos2::new(badge_rect.left(), badge_rect.center().y)
                } else {
                    Pos2::new(badge_rect.right(), badge_rect.center().y)
                };
                rng_painter.line_segment([anchor_pt, lead_end], Stroke::new(1.6_f32, cyan));
                rng_painter.circle_filled(anchor_pt, 5.2, Color32::from_rgba_unmultiplied(63, 212, 255, 85));
                rng_painter.circle_filled(anchor_pt, 3.0, Color32::WHITE);
                draw_chamfer_panel(
                    &rng_painter,
                    badge_rect,
                    7.0,
                    Color32::from_rgba_unmultiplied(10, 22, 38, 240),
                    cyan,
                    true,
                );
                draw_icon(
                    &rng_painter,
                    Pos2::new(badge_rect.left() + 20.0, badge_rect.center().y),
                    18.0,
                    UiIcon::Crosshair,
                    cyan,
                );
                rng_painter.text(
                    Pos2::new(badge_rect.left() + 38.0, badge_rect.top() + 13.0),
                    Align2::LEFT_CENTER,
                    "Радиус атаки",
                    FontId::proportional(11.0),
                    Color32::from_rgb(174, 212, 238),
                );
                rng_painter.text(
                    Pos2::new(badge_rect.left() + 38.0, badge_rect.top() + 30.0),
                    Align2::LEFT_CENTER,
                    format!("{:.1}", eff_range),
                    FontId::proportional(14.5),
                    Color32::from_rgb(250, 204, 21),
                );
            }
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
        let ov_painter = arena_painter_for(tower.owner);
        let center = xf.world_to_screen(tower.owner, tower.x, tower.y);
        let scale_lv = match tower.level {
            1 => 0.92,
            2 => 0.96,
            3 => 1.00,
            4 => 1.05,
            _ => 1.10,
        };
        let w = tile * TOWER_SHEET_SCALE * scale_lv;
        let top_y = center.y - w * 0.56 - 2.0;
        let pip_spacing = (tile * 0.14).clamp(3.5, 6.4);
        let pip_r = (tile * 0.055).clamp(1.6, 2.6);
        for lv in 0..tower.level {
            let offset_x = (lv as f32 - (tower.level as f32 - 1.0) * 0.5) * pip_spacing;
            let pip = Pos2::new(center.x + offset_x, top_y);
            ov_painter.circle_filled(pip, pip_r + 0.9, Color32::from_rgb(12, 18, 28));
            let star_col = if tower.level == 5 {
                Color32::from_rgb(251, 191, 36)
            } else if tower.level >= 4 {
                Color32::from_rgb(56, 189, 248)
            } else {
                Color32::from_rgb(250, 204, 21)
            };
            ov_painter.circle_filled(pip, pip_r, star_col);
        }
    }

    draw_farm_overlays(&main_painter, xf, sim, input.selected_farm_id, &mut out);

    // Unit HP bars overlay
    for unit in &sim.units {
        if xf.arena_slot(unit.target_player).is_none() {
            continue;
        }
        if unit.hp < unit.max_hp
            || matches!(
                unit.kind,
                UnitKind::Overlord | UnitKind::Boss | UnitKind::Tank | UnitKind::Specter | UnitKind::Healer
            )
        {
            let ov_painter = arena_painter_for(unit.target_player);
            let tile = xf.arena_tile(unit.target_player);
            let pos = xf.world_to_screen(unit.target_player, unit.x, unit.y);
            let tex = assets.unit_sprite(sim.theme, unit.kind);
            let sz = tex.size_vec2();
            let aspect = sz.y / (sz.x * 0.5).max(1.0);
            let w = unit_sprite_width(tile, unit.kind);
            let sprite_h = w * aspect;
            let bw = if unit.kind == UnitKind::Overlord {
                (w * 1.15).max(36.0)
            } else {
                w.max(12.0)
            };
            let bh = if unit.kind == UnitKind::Overlord {
                (tile * 0.14).clamp(4.5, 7.5)
            } else {
                (tile * 0.095).clamp(2.5, 4.5)
            };
            let bar_rect = Rect::from_center_size(
                Pos2::new(pos.x, pos.y - sprite_h * UNIT_ANCHOR_Y - 4.0),
                Vec2::new(bw, bh),
            );
            ov_painter.rect_filled(bar_rect, 1.5, Color32::from_rgb(10, 14, 22));
            let frac = (unit.hp / unit.max_hp.max(1.0)).clamp(0.0, 1.0);
            let hp_col = if unit.kind == UnitKind::Overlord {
                Color32::from_rgb(244, 63, 94)
            } else if frac > 0.5 {
                Color32::from_rgb(74, 222, 128)
            } else if frac > 0.25 {
                Color32::from_rgb(250, 204, 21)
            } else {
                Color32::from_rgb(248, 113, 113)
            };
            ov_painter.rect_filled(
                Rect::from_min_size(
                    bar_rect.min + Vec2::splat(0.5),
                    Vec2::new((bw - 1.0) * frac, (bh - 1.0).max(1.2)),
                ),
                1.0,
                hp_col,
            );
            if unit.kind == UnitKind::Overlord && tile >= 16.0 {
                ov_painter.text(
                    Pos2::new(bar_rect.center().x, bar_rect.top() - 7.0),
                    Align2::CENTER_CENTER,
                    format_compact_hp(unit.hp),
                    FontId::proportional((tile * 0.28).clamp(10.0, 13.0)),
                    Color32::from_rgb(254, 202, 202),
                );
            }
        }
    }

    // Citadel HP bars overlay
    if sim.mode == GameMode::TugOfWar {
        let cy = TUG_ROWS as f32 * 0.5;
        for (side, x) in [(0, 0.65), (1, TUG_COLS as f32 - 0.65)] {
            if let Some(p) = sim
                .players
                .iter()
                .filter(|p| p.id.tug_side() == side && !p.eliminated)
                .max_by_key(|p| p.hp)
                .or_else(|| sim.players.iter().find(|p| p.id.tug_side() == side))
            {
                let is_ally = side == xf.local_player.tug_side();
                let accent = if is_ally { ALLY_GREEN } else { ENEMY_RED };
                let c = xf.world_to_screen(PlayerId::P1, x, cy);
                draw_citadel_hp_bar(&main_painter, c, xf.tug_tile, accent, p.hp, p.max_hp, assets.citadel(sim.theme));
            }
        }
    } else if sim.mode == GameMode::CoopVsAi {
        let n = sim.players.len().max(2);
        let (cx, cy) = coop_citadel_pos(n);
        let c = xf.world_to_screen(PlayerId::P1, cx, cy);
        let (hp, max_hp) = sim.players.first().map(|p| (p.hp, p.max_hp)).unwrap_or((0, 1));
        draw_citadel_hp_bar(&main_painter, c, xf.tug_tile, ALLY_GREEN, hp, max_hp, assets.citadel(sim.theme));
    } else if sim.mode == GameMode::Triumvirate {
        for p in &sim.players {
            let (cx, cy) = tri_citadel_pos(p.id);
            let c = xf.world_to_screen(PlayerId::P1, cx, cy);
            let accent = if p.id == xf.local_player {
                ALLY_GREEN
            } else if input.target_opponent == Some(p.id) {
                ACCENT_GOLD
            } else {
                p.id.color()
            };
            draw_citadel_hp_bar(&main_painter, c, xf.tug_tile, accent, p.hp, p.max_hp, assets.citadel(sim.theme));
        }
    } else {
        for p in &sim.players {
            let Some((_, tile, _)) = xf.arena_slot(p.id) else {
                continue;
            };
            let cit_painter = arena_painter_for(p.id);
            let route = dual_waypoints(sim.layout, p.id);
            let (cx, cy) = route[route.len() - 1];
            let c = xf.world_to_screen(p.id, cx, cy);
            let accent = if p.id != xf.local_player && input.target_opponent == Some(p.id) {
                ACCENT_GOLD
            } else {
                p.id.color()
            };
            draw_citadel_hp_bar(&cit_painter, c, tile, accent, p.hp, p.max_hp, assets.citadel(sim.theme));
        }
    }

    // Active Superweapon Incoming Target Lock Reticle
    for sw in &sim.active_superweapons {
        let (arena, wx, wy) = if let Some(tp) = sw.target {
            if sim.mode == GameMode::TugOfWar {
                let side = tp.tug_side();
                (
                    PlayerId::P1,
                    if side == 0 { 1.4 } else { TUG_COLS as f32 - 1.4 },
                    TUG_ROWS as f32 * 0.5,
                )
            } else if sim.mode == GameMode::Triumvirate {
                let (cx, cy) = tri_citadel_pos(tp);
                (PlayerId::P1, cx, cy)
            } else {
                let route = dual_waypoints(sim.layout, tp);
                let (cx, cy) = route.last().copied().unwrap_or((DUAL_COLS as f32 * 0.5, DUAL_ROWS as f32 - 1.5));
                (tp, cx, cy)
            }
        } else if sim.mode == GameMode::CoopVsAi {
            let (cw, ch) = coop_dimensions(sim.players.len());
            (PlayerId::P1, cw as f32 * 0.5, ch as f32 * 0.5)
        } else if sim.mode == GameMode::Triumvirate {
            (PlayerId::P1, TRI_NEXUS.0, TRI_NEXUS.1)
        } else {
            (sw.attacker, DUAL_COLS as f32 * 0.5, DUAL_ROWS as f32 * 0.5)
        };
        if let Some((_, tile, _)) = xf.arena_slot(arena) {
            let sw_painter = arena_painter_for(arena);
            let c = xf.world_to_screen(arena, wx, wy);
            let pulse = 0.85 + 0.15 * (input.ui_time * 10.0).sin();
            let rad = tile * 2.1 * pulse;
            let warn_col = Color32::from_rgb(248, 64, 82);
            sw_painter.add(Shape::convex_polygon(
                ArenaTransform::ground_disk(c, rad),
                Color32::from_rgba_unmultiplied(239, 68, 68, 28),
                Stroke::new((tile * 0.10).clamp(1.6, 3.2), warn_col),
            ));
            sw_painter.add(Shape::convex_polygon(
                ArenaTransform::ground_disk(c, rad * 0.55),
                Color32::TRANSPARENT,
                Stroke::new((tile * 0.06).clamp(1.2, 2.2), ACCENT_GOLD),
            ));

            let fall_t = (1.0 - (sw.windup_remaining / 4.0).clamp(0.0, 1.0)).clamp(0.0, 1.0);
            let drop_p = fall_t * fall_t * 0.55 + fall_t * 0.45;
            match sim.theme {
                VisualTheme::SciFi => {
                    // Orbital laser targeting lock beam from space
                    let sky_top = Pos2::new(c.x, (c.y - 460.0).max(0.0));
                    sw_painter.line_segment(
                        [sky_top, c],
                        Stroke::new(
                            (tile * 0.18).max(2.0),
                            Color32::from_rgba_unmultiplied(56, 206, 255, (75.0 + 130.0 * fall_t) as u8),
                        ),
                    );
                    sw_painter.line_segment(
                        [sky_top, c],
                        Stroke::new(
                            (tile * 0.06).max(1.0),
                            Color32::from_rgba_unmultiplied(224, 249, 255, (140.0 + 105.0 * fall_t) as u8),
                        ),
                    );
                    sw_painter.text(
                        c - Vec2::new(0.0, tile * 1.45),
                        Align2::CENTER_CENTER,
                        format!("ОРБИТАЛЬНЫЙ УДАР {:.1} с", sw.windup_remaining.max(0.0)),
                        FontId::proportional((tile * 0.34).clamp(10.0, 15.0)),
                        Color32::from_rgb(103, 232, 249),
                    );
                }
                VisualTheme::Military => {
                    // Animated falling nuclear warhead / bomb diving from upper sky with smoke condensation trail
                    let start = Pos2::new(c.x - tile * 2.4, (c.y - tile * 9.5).max(8.0));
                    let bomb_pos = Pos2::new(
                        start.x + (c.x - start.x) * drop_p,
                        start.y + (c.y - start.y) * drop_p,
                    );
                    let dir = (c - start).normalized();
                    let perp = Vec2::new(-dir.y, dir.x);
                    let sc = (tile * 0.045).clamp(1.0, 2.3);

                    // Smoke & contrail behind falling nuclear bomb
                    for i in 1..=10 {
                        let lag = i as f32 * 0.048;
                        let tp = (drop_p - lag).max(0.0);
                        let p = Pos2::new(start.x + (c.x - start.x) * tp, start.y + (c.y - start.y) * tp);
                        let puff_r = sc * (2.6 + i as f32 * 1.45);
                        let fade = ((1.0 - i as f32 / 11.0) * 165.0) as u8;
                        sw_painter.circle_filled(p, puff_r, Color32::from_rgba_unmultiplied(88, 94, 104, fade));
                        if i <= 3 {
                            sw_painter.circle_filled(
                                p,
                                puff_r * 0.55,
                                Color32::from_rgba_unmultiplied(251, 146, 60, fade),
                            );
                        }
                    }

                    // Tail exhaust glow
                    sw_painter.circle_filled(
                        bomb_pos - dir * (16.0 * sc),
                        6.5 * sc,
                        Color32::from_rgba_unmultiplied(253, 224, 71, 220),
                    );
                    // Rear stabilizer fins (military steel dark)
                    let tail_ctr = bomb_pos - dir * (12.0 * sc);
                    sw_painter.add(Shape::convex_polygon(
                        vec![
                            tail_ctr - perp * (8.5 * sc) - dir * (4.0 * sc),
                            tail_ctr + perp * (8.5 * sc) - dir * (4.0 * sc),
                            tail_ctr + dir * (5.0 * sc),
                        ],
                        Color32::from_rgb(51, 65, 85),
                        Stroke::new(1.0_f32, Color32::from_rgb(20, 28, 38)),
                    ));
                    // Olive/steel nuclear casing cylinder
                    let mid_front = bomb_pos + dir * (4.0 * sc);
                    let mid_back = bomb_pos - dir * (11.0 * sc);
                    sw_painter.add(Shape::convex_polygon(
                        vec![
                            mid_back - perp * (4.8 * sc),
                            mid_back + perp * (4.8 * sc),
                            mid_front + perp * (4.8 * sc),
                            mid_front - perp * (4.8 * sc),
                        ],
                        Color32::from_rgb(100, 116, 104),
                        Stroke::new(1.1_f32, Color32::from_rgb(30, 41, 36)),
                    ));
                    // Radiation hazard yellow band on bomb casing
                    let band_a = bomb_pos - dir * (1.5 * sc);
                    let band_b = bomb_pos + dir * (2.2 * sc);
                    sw_painter.add(Shape::convex_polygon(
                        vec![
                            band_a - perp * (5.0 * sc),
                            band_a + perp * (5.0 * sc),
                            band_b + perp * (5.0 * sc),
                            band_b - perp * (5.0 * sc),
                        ],
                        Color32::from_rgb(250, 204, 21),
                        Stroke::NONE,
                    ));
                    // Pointed crimson warhead cone
                    sw_painter.add(Shape::convex_polygon(
                        vec![
                            mid_front - perp * (4.8 * sc),
                            mid_front + perp * (4.8 * sc),
                            bomb_pos + dir * (14.5 * sc),
                        ],
                        Color32::from_rgb(220, 38, 38),
                        Stroke::new(1.0_f32, Color32::from_rgb(127, 29, 29)),
                    ));
                    sw_painter.text(
                        c - Vec2::new(0.0, tile * 1.45),
                        Align2::CENTER_CENTER,
                        format!("ЯДЕРНЫЙ УДАР {:.1} с", sw.windup_remaining.max(0.0)),
                        FontId::proportional((tile * 0.34).clamp(10.0, 15.0)),
                        warn_col,
                    );
                }
                VisualTheme::Fantasy => {
                    // Angled flaming siege meteor boulders diving toward the fortress (no orbital beam!)
                    for idx in 0..3 {
                        let stagger = ((drop_p * 1.15 - idx as f32 * 0.10) + 0.16).clamp(0.0, 1.0);
                        if stagger <= 0.02 {
                            continue;
                        }
                        let off_x = (idx as f32 - 1.0) * tile * 1.5;
                        let tgt = c + Vec2::new(off_x * 0.45, (idx as f32 - 1.0) * tile * 0.25);
                        let start = Pos2::new(tgt.x - tile * 4.8 + off_x, (tgt.y - tile * 8.6).max(8.0));
                        let mpos = Pos2::new(start.x + (tgt.x - start.x) * stagger, start.y + (tgt.y - start.y) * stagger);
                        let r_rock = (tile * (0.38 - idx as f32 * 0.04)).clamp(7.0, 22.0);
                        for t_step in 1..=7 {
                            let tp = (stagger - t_step as f32 * 0.05).max(0.0);
                            let tp_pos = Pos2::new(start.x + (tgt.x - start.x) * tp, start.y + (tgt.y - start.y) * tp);
                            let fade = ((1.0 - t_step as f32 / 8.0) * 175.0) as u8;
                            sw_painter.circle_filled(tp_pos, r_rock * (1.05 - t_step as f32 * 0.08), Color32::from_rgba_unmultiplied(54, 48, 44, fade));
                            sw_painter.circle_filled(tp_pos, r_rock * (0.72 - t_step as f32 * 0.07), Color32::from_rgba_unmultiplied(249, 115, 22, fade));
                        }
                        sw_painter.circle_filled(mpos, r_rock * 1.45, Color32::from_rgba_unmultiplied(234, 88, 12, 180));
                        sw_painter.circle_filled(mpos, r_rock * 0.95, Color32::from_rgb(78, 52, 42));
                        sw_painter.circle_filled(mpos + Vec2::new(-r_rock * 0.2, r_rock * 0.2), r_rock * 0.48, Color32::from_rgb(253, 224, 71));
                    }
                    sw_painter.text(
                        c - Vec2::new(0.0, tile * 1.45),
                        Align2::CENTER_CENTER,
                        format!("КАТАКЛИЗМ {:.1} с", sw.windup_remaining.max(0.0)),
                        FontId::proportional((tile * 0.34).clamp(10.0, 15.0)),
                        Color32::from_rgb(251, 191, 36),
                    );
                }
            }
        }
    }

    // Interactive Supply Drops (screen-space hit test matches visual floating diamond!)
    for drop in &sim.supply_drops {
        if xf.arena_slot(drop.arena).is_none() {
            continue;
        }
        let drop_tile = xf.arena_tile(drop.arena);
        let base_pos = xf.world_to_screen(drop.arena, drop.x, drop.y);
        let bob = (input.ui_time * 3.4 + (drop.id as f32) * 1.1).sin() * drop_tile * 0.07;
        let vis_pos = Pos2::new(base_pos.x, base_pos.y + bob);
        let can_collect = drop.arena == xf.local_player
            || sim.mode == GameMode::CoopVsAi
            || (sim.mode == GameMode::TugOfWar
                && drop.arena.tug_side() == xf.local_player.tug_side());
        let hit_r = (drop_tile * 0.56).max(16.0);
        let is_hovered = can_collect
            && hover_pos.is_some_and(|hp| {
                hp.distance(vis_pos) <= hit_r || hp.distance(base_pos) <= hit_r
            });
        let drop_painter = arena_painter_for(drop.arena);
        draw_supply_drop(&drop_painter, xf, drop, input.ui_time, is_hovered);
    }

    // Floating Texts
    for ft in &sim.floating_texts {
        let tile = xf.arena_tile(ft.arena);
        if !sim.mode.is_shared_board() && ft.arena != xf.local_player && tile < 18.0 {
            continue;
        }
        let ft_painter = arena_painter_for(ft.arena);
        let pos = xf.world_to_screen(ft.arena, ft.x, ft.y);
        let alpha = ((ft.ttl.min(0.6) / 0.6) * 255.0) as u8;
        let col = match ft.kind {
            FloatingKind::Gold => Color32::from_rgba_unmultiplied(250, 204, 21, alpha),
            FloatingKind::Damage => Color32::from_rgba_unmultiplied(248, 113, 113, alpha),
            FloatingKind::Info => Color32::from_rgba_unmultiplied(125, 211, 252, alpha),
        };
        let font_sz = (tile * 0.32).clamp(9.0, 16.0);
        ft_painter.text(
            pos + Vec2::new(1.0, 1.0),
            Align2::CENTER_CENTER,
            &ft.text,
            FontId::proportional(font_sz),
            Color32::from_rgba_unmultiplied(0, 0, 0, alpha / 2),
        );
        ft_painter.text(pos, Align2::CENTER_CENTER, &ft.text, FontId::proportional(font_sz), col);
    }

    // Eliminated dim overlays
    if !sim.mode.is_shared_board() {
        for p_state in &sim.players {
            if !p_state.eliminated {
                continue;
            }
            if let Some(b_rect) = xf.arena_board_rect(p_state.id) {
                let opp_painter = arena_painter_for(p_state.id);
                let corners = xf.corners(p_state.id, DUAL_COLS as f32, DUAL_ROWS as f32);
                opp_painter.add(Shape::convex_polygon(
                    corners.to_vec(),
                    Color32::from_rgba_unmultiplied(8, 12, 22, 165),
                    Stroke::NONE,
                ));
                let sz = (xf.arena_tile(p_state.id) * 0.72).clamp(12.0, 24.0);
                opp_painter.text(
                    b_rect.center(),
                    Align2::CENTER_CENTER,
                    "ВЫБЫЛ",
                    FontId::proportional(sz),
                    Color32::from_rgb(248, 113, 113),
                );
            }
        }
    }

    // Build Exclusion Guides + Placement Ghost Preview (overlay clipped strictly to main battlefield)
    if input.active_build.is_some() || input.active_build_farm {
        let local_tile = xf.arena_tile(xf.local_player);
        let warn_col = Color32::from_rgba_unmultiplied(248, 113, 113, 28);
        let warn_edge = Color32::from_rgba_unmultiplied(248, 113, 113, 80);
        if sim.mode == GameMode::CoopVsAi {
            let n = sim.players.len().max(2);
            for lane in 0..coop_lane_count(n) {
                let road_pts: Vec<Pos2> = coop_waypoints(n, lane)
                    .into_iter()
                    .map(|(wx, wy)| xf.world_to_screen(PlayerId::P1, wx, wy))
                    .collect();
                if road_pts.len() >= 2 {
                    main_painter.add(Shape::line(
                        road_pts,
                        Stroke::new(ROAD_CLEARANCE * 2.0 * local_tile, warn_col),
                    ));
                }
            }
        } else if sim.mode == GameMode::Triumvirate {
            for route in tri_all_roads() {
                let road_pts: Vec<Pos2> = route
                    .into_iter()
                    .map(|(wx, wy)| xf.world_to_screen(PlayerId::P1, wx, wy))
                    .collect();
                if road_pts.len() >= 2 {
                    main_painter.add(Shape::line(
                        road_pts,
                        Stroke::new(ROAD_CLEARANCE * 2.0 * local_tile, warn_col),
                    ));
                }
            }
        } else if sim.mode != GameMode::TugOfWar {
            let route = if sim.mode == GameMode::Sandbox {
                sandbox_route(sim)
            } else {
                dual_waypoints(sim.layout, xf.local_player)
            };
            let road_pts: Vec<Pos2> = route
                .into_iter()
                .map(|(wx, wy)| xf.world_to_screen(xf.local_player, wx, wy))
                .collect();
            if road_pts.len() >= 2 {
                main_painter.add(Shape::line(
                    road_pts,
                    Stroke::new(ROAD_CLEARANCE * 2.0 * local_tile, warn_col),
                ));
            }
        }
        for t in &sim.towers {
            if t.owner == xf.local_player || sim.mode.is_shared_board() {
                let c = xf.world_to_screen(t.owner, t.x, t.y);
                let ex_r = TOWER_MIN_SPACING * local_tile;
                main_painter.add(Shape::convex_polygon(
                    ArenaTransform::ground_disk(c, ex_r),
                    warn_col,
                    Stroke::new(1.0_f32, warn_edge),
                ));
            }
        }
        for f in &sim.farms {
            if f.owner == xf.local_player || sim.mode.is_shared_board() {
                let c = xf.world_to_screen(f.owner, f.x, f.y);
                let ex_r = TOWER_MIN_SPACING * local_tile;
                main_painter.add(Shape::convex_polygon(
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
            if let Some(build_kind) = input.active_build {
                let sb_mode = sim.mode == GameMode::Sandbox && h_owner == PlayerId::P1;
                let sb_free = sb_mode && sim.sandbox.as_ref().is_some_and(|s| s.free_instant_build);
                let owned_count = sim
                    .towers
                    .iter()
                    .filter(|t| t.owner == xf.local_player)
                    .count();
                let raw_cost = if sim.mode == GameMode::ChaosRandom {
                    TowerKind::chaos_roll_cost(owned_count, sim.wave.max(1))
                } else {
                    build_kind.dynamic_build_cost(owned_count, sim.wave.max(1))
                };
                let req_cost = if sb_free {
                    0
                } else {
                    sim.players[xf.local_player.index()].effective_tower_cost(raw_cost)
                };
                let affordable = input.local_gold >= req_cost as i64;
                let max_t = sim.players[xf.local_player.index()].max_towers_limit(sim.mode);
                let placement_res = if h_owner != xf.local_player && sim.mode != GameMode::CoopVsAi {
                    Err("Территория соперника!")
                } else if owned_count >= max_t {
                    Err("Лимит башен достигнут")
                } else if let Some(sb) = sim.sandbox.as_ref().filter(|_| sb_mode) {
                    let route = sandbox_route(sim);
                    check_sandbox_placement(
                        sb.cols,
                        sb.rows,
                        &route,
                        &sb.extra_portals,
                        &sb.obstacles,
                        &sim.towers,
                        &sim.farms,
                        h_owner,
                        wx,
                        wy,
                    )
                } else {
                    check_free_placement_full(
                        sim.mode,
                        sim.layout,
                        sim.players.len(),
                        h_owner,
                        wx,
                        wy,
                        &sim.towers,
                        &sim.farms,
                    )
                };
                let is_valid = placement_res.is_ok() && affordable;
                let ring_col = if is_valid {
                    Color32::from_rgb(74, 222, 128)
                } else {
                    Color32::from_rgb(248, 113, 113)
                };

                let r_px = build_kind.stats(1).range * sim.players[xf.local_player.index()].effective_range_mult() * tile;
                main_painter.add(Shape::convex_polygon(
                    ArenaTransform::ground_disk(center, r_px),
                    Color32::from_rgba_unmultiplied(ring_col.r(), ring_col.g(), ring_col.b(), 22),
                    Stroke::new(
                        1.6_f32,
                        Color32::from_rgba_unmultiplied(ring_col.r(), ring_col.g(), ring_col.b(), 170),
                    ),
                ));

                main_painter.add(Shape::convex_polygon(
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
                let w = tile * TOWER_SHEET_SCALE * 0.92;
                let ghost_rect = Rect::from_min_size(
                    Pos2::new(center.x - w * 0.5, center.y - w * TOWER_ANCHOR_Y),
                    Vec2::splat(w),
                );
                main_painter.image(tex.id(), ghost_rect, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), ghost_tint);

                let lbl = if let Err(reason) = placement_res {
                    reason.to_string()
                } else if !affordable {
                    format!("Нужно {} зол.", format_gold_i64(req_cost as i64))
                } else {
                    format!("{} зол.", format_gold_i64(req_cost as i64))
                };
                main_painter.text(
                    center - Vec2::new(0.0, footprint_r + 14.0),
                    Align2::CENTER_CENTER,
                    lbl,
                    FontId::proportional(11.5),
                    if is_valid {
                        Color32::from_rgb(134, 239, 172)
                    } else {
                        Color32::from_rgb(252, 165, 165)
                    },
                );
            } else if input.active_build_farm {
                let sb_mode = sim.mode == GameMode::Sandbox && h_owner == PlayerId::P1;
                let sb_free = sb_mode && sim.sandbox.as_ref().is_some_and(|s| s.free_instant_build);
                let owned_farms = sim
                    .farms
                    .iter()
                    .filter(|f| f.owner == xf.local_player)
                    .count();
                let req_cost = if sb_free {
                    0
                } else {
                    sim.players[xf.local_player.index()].effective_econ_cost(Farm::build_cost())
                };
                let affordable = input.local_gold >= req_cost as i64;
                let max_f = sim.players[xf.local_player.index()].max_farms_limit(sim.mode);
                let placement_res = if h_owner != xf.local_player && sim.mode != GameMode::CoopVsAi {
                    Err("Территория соперника!")
                } else if owned_farms >= max_f {
                    Err("Лимит ферм достигнут")
                } else if let Some(sb) = sim.sandbox.as_ref().filter(|_| sb_mode) {
                    let route = sandbox_route(sim);
                    check_sandbox_placement(
                        sb.cols,
                        sb.rows,
                        &route,
                        &sb.extra_portals,
                        &sb.obstacles,
                        &sim.towers,
                        &sim.farms,
                        h_owner,
                        wx,
                        wy,
                    )
                } else {
                    check_free_placement_full(
                        sim.mode,
                        sim.layout,
                        sim.players.len(),
                        h_owner,
                        wx,
                        wy,
                        &sim.towers,
                        &sim.farms,
                    )
                };
                let is_valid = placement_res.is_ok() && affordable;
                let ring_col = if is_valid {
                    Color32::from_rgb(74, 222, 128)
                } else {
                    Color32::from_rgb(248, 113, 113)
                };

                main_painter.add(Shape::convex_polygon(
                    ArenaTransform::ground_disk(center, footprint_r * 1.1),
                    Color32::from_rgba_unmultiplied(ring_col.r(), ring_col.g(), ring_col.b(), 65),
                    Stroke::new(2.2_f32, ring_col),
                ));

                let ghost_tint = if is_valid {
                    Color32::from_rgba_unmultiplied(255, 255, 255, 200)
                } else {
                    Color32::from_rgba_unmultiplied(255, 110, 110, 165)
                };
                let sheet = assets.farm_sheet(sim.theme);
                let uv = GameAssets::farm_uv(1);
                let w = tile * FARM_SHEET_SCALE;
                let ghost_rect = Rect::from_min_size(
                    Pos2::new(center.x - w * 0.5, center.y - w * FARM_ANCHOR_Y),
                    Vec2::splat(w),
                );
                main_painter.image(sheet.id(), ghost_rect, uv, ghost_tint);

                let lbl = if let Err(reason) = placement_res {
                    reason.to_string()
                } else if !affordable {
                    format!("Нужно {} зол.", format_gold_i64(req_cost as i64))
                } else {
                    format!("Ферма I · {} зол.", format_gold_i64(req_cost as i64))
                };
                main_painter.text(
                    center - Vec2::new(0.0, footprint_r + 14.0),
                    Align2::CENTER_CENTER,
                    lbl,
                    FontId::proportional(11.5),
                    if is_valid {
                        Color32::from_rgb(134, 239, 172)
                    } else {
                        Color32::from_rgb(252, 165, 165)
                    },
                );
            }
        }
    }

    // 4B. Left Roster Sidebar UI Overlay (drawn ABOVE all battlefield elements so field never overlaps UI)
    if let (Some(left_z), Some(div_x)) = (xf.left_grid_zone, sidebar_div_x) {
        if sim.mode.is_shared_board() {
            let side_bg = left_clip.unwrap_or(Rect::from_min_max(rect.min, Pos2::new(div_x, rect.bottom())));
            let side_painter = painter.with_clip_rect(side_bg);
            side_painter.rect_filled(
                side_bg,
                0.0,
                Color32::from_rgba_unmultiplied(8, 17, 26, 238),
            );
            if sim.mode == GameMode::TugOfWar {
                draw_tug_roster_sidebar(&side_painter, left_z, sim, xf.local_player);
            } else if sim.mode == GameMode::CoopVsAi {
                draw_coop_roster_sidebar(&side_painter, left_z, sim, xf.local_player);
            } else if sim.mode == GameMode::Triumvirate {
                draw_triumvirate_roster_sidebar(&side_painter, left_z, sim, xf.local_player, input.target_opponent);
            }
        }
        painter.line_segment(
            [Pos2::new(div_x, left_z.top() + 6.0), Pos2::new(div_x, left_z.bottom() - 6.0)],
            Stroke::new(1.5_f32, BORDER_SUBTLE),
        );
    }

    // 5. Handle Click (supports micro-slip primary clicks & full 3D tower/farm hitboxes)
    let click_pos = response.interact_pointer_pos().or(hover_pos);
    let primary_click = response.clicked()
        || (!ui.input(|i| i.modifiers.shift)
            && response.hovered()
            && ui.input(|i| {
                i.pointer.primary_released()
                    && i.pointer.press_origin().is_some_and(|orig| {
                        rect.contains(orig)
                            && orig.distance(click_pos.unwrap_or(orig)) < 12.0
                    })
            }));
    if primary_click {
        let Some(position) = click_pos else {
            return out;
        };
        // Priority 1: [🔍] Inspect opponent popup buttons (Dual/Chaos minimap cards & Triumvirate sidebar rows)
        if !sim.mode.is_shared_board() {
            for player in &sim.players {
                if player.id != xf.local_player && !player.eliminated {
                    if let Some(board) = xf.arena_board_rect(player.id) {
                        let card = opp_card_rect(board, xf.arena_tile(player.id));
                        if opp_inspect_btn_rect(card).contains(position) {
                            out.inspect_opponent = Some(player.id);
                            return out;
                        }
                    }
                }
            }
        } else if sim.mode == GameMode::Triumvirate {
            if let Some(left_z) = xf.left_grid_zone {
                for (idx, row_r, insp_r) in tri_sidebar_rows(left_z, sim) {
                    if let Some(player) = sim.players.get(idx) {
                        if insp_r.contains(position) {
                            out.inspect_opponent = Some(player.id);
                            return out;
                        }
                        if player.id != xf.local_player && !player.eliminated && row_r.contains(position) {
                            out.clicked_opponent = Some(player.id);
                            return out;
                        }
                    }
                }
            }
        }

        // Clicks inside left sidebar only select opponent minimap cards (never hidden zoomed arena behind sidebar)
        if !main_clip.contains(position) {
            if !sim.mode.is_shared_board() && sim.mode.allows_sending() && !is_building_mode {
                out.clicked_opponent = sim
                    .players
                    .iter()
                    .find(|player| {
                        player.id != xf.local_player
                            && !player.eliminated
                            && xf.arena_board_rect(player.id).is_some_and(|board| {
                                opp_card_rect(board, xf.arena_tile(player.id)).contains(position)
                            })
                    })
                    .map(|player| player.id);
            }
            return out;
        }

        // Priority 2: Screen-space Supply Drop pickup (hits floating orb anywhere regardless of bobbing)
        if let Some(drop) = sim.supply_drops.iter().find(|d| {
            let can_collect = d.arena == xf.local_player
                || sim.mode == GameMode::CoopVsAi
                || (sim.mode == GameMode::TugOfWar
                    && d.arena.tug_side() == xf.local_player.tug_side());
            if !can_collect || xf.arena_slot(d.arena).is_none() {
                return false;
            }
            let dtile = xf.arena_tile(d.arena);
            let base_pos = xf.world_to_screen(d.arena, d.x, d.y);
            let bob = (input.ui_time * 3.4 + (d.id as f32) * 1.1).sin() * dtile * 0.07;
            let vis_pos = Pos2::new(base_pos.x, base_pos.y + bob);
            let hit_r = (dtile * 0.56).max(16.0);
            position.distance(vis_pos) <= hit_r || position.distance(base_pos) <= hit_r
        }) {
            out.clicked_drop_id = Some(drop.id);
            return out;
        }

        // Priority 3: Local Tower & Farm 3D Sprite + World Footprint hit-test (evaluated BEFORE enemy sector test)
        let click_world = xf.screen_to_world(position).or(hovered_world);
        let (hit_tid, hit_fid) = hit_test_owned_buildings(
            sim,
            xf,
            position,
            click_world,
            !is_building_mode,
        );
        if let Some(tid) = hit_tid {
            out.clicked_tower_id = Some(tid);
            return out;
        }
        if let Some(fid) = hit_fid {
            out.clicked_farm_id = Some(fid);
            return out;
        }

        // Priority 4: Enemy Sector Click / Empty Terrain Placement or Deselect
        if let Some((owner, wx, wy)) = click_world {
            if owner != xf.local_player && sim.mode.allows_sending() && !is_building_mode {
                let is_alive = sim
                    .players
                    .get(owner.index())
                    .map_or(false, |p| !p.eliminated);
                if is_alive {
                    out.clicked_opponent = Some(owner);
                }
            } else {
                out.clicked_world = Some((owner, wx, wy));
            }
        } else {
            out.clicked_world = Some((xf.local_player, -1.0, -1.0));
        }
    }

    out
}

fn draw_green_valley_backdrop(
    painter: &Painter,
    rect: Rect,
    xf: ArenaTransform,
    theme: VisualTheme,
    biome: BiomeKind,
    elapsed: f32,
    assets: &GameAssets,
) {
    // Biome + Epoch isometric backdrop covering the entire battlefield canvas edge-to-edge
    let (center_col, mid_col, edge_col) = match biome {
        BiomeKind::Islands => (
            Color32::from_rgb(38, 134, 174),
            Color32::from_rgb(20, 88, 128),
            Color32::from_rgb(10, 46, 78),
        ),
        BiomeKind::Snow => (
            Color32::from_rgb(214, 232, 248),
            Color32::from_rgb(156, 186, 214),
            Color32::from_rgb(92, 122, 152),
        ),
        BiomeKind::Desert => (
            Color32::from_rgb(232, 194, 132),
            Color32::from_rgb(184, 140, 82),
            Color32::from_rgb(118, 82, 44),
        ),
        BiomeKind::Mountains => (
            Color32::from_rgb(162, 172, 184),
            Color32::from_rgb(112, 122, 136),
            Color32::from_rgb(66, 74, 86),
        ),
        BiomeKind::Industrial => (
            Color32::from_rgb(154, 158, 146),
            Color32::from_rgb(106, 112, 102),
            Color32::from_rgb(64, 68, 62),
        ),
        BiomeKind::RuinedCity => (
            Color32::from_rgb(142, 136, 132),
            Color32::from_rgb(96, 92, 88),
            Color32::from_rgb(56, 54, 52),
        ),
        BiomeKind::Metropolis => (
            Color32::from_rgb(74, 102, 148),
            Color32::from_rgb(36, 56, 88),
            Color32::from_rgb(14, 24, 44),
        ),
        BiomeKind::Plains => (
            Color32::from_rgb(184, 216, 134),
            Color32::from_rgb(134, 168, 92),
            Color32::from_rgb(84, 112, 58),
        ),
        BiomeKind::Forest => match theme {
            VisualTheme::SciFi => (
                Color32::from_rgb(156, 186, 212),
                Color32::from_rgb(110, 142, 172),
                Color32::from_rgb(66, 90, 118),
            ),
            _ => (
                Color32::from_rgb(158, 212, 120),
                Color32::from_rgb(108, 162, 86),
                Color32::from_rgb(64, 108, 56),
            ),
        },
    };

    // Determine isometric tile size & center anchor from the main playable arena so the background
    // texture aligns seamlessly with the isometric perspective of the battlefield.
    let main_rect = xf.right_main_zone.unwrap_or(rect);
    let tile = xf.arena_tile(xf.local_player).max(26.0);
    let uv_density = 0.40_f32 / tile;
    let cx = main_rect.center().x;
    let cy = main_rect.center().y;
    let max_r = (main_rect.width().hypot(main_rect.height()) * 0.56).max(1.0);

    // 10x7 smooth vertex-shaded isometric terrain mesh filling the full canvas
    let gx = 10_usize;
    let gy = 7_usize;
    let textured_bg = biome != BiomeKind::Islands;
    let mut mesh = if textured_bg {
        Mesh::with_texture(assets.terrain_tex(theme).id())
    } else {
        Mesh::default()
    };
    let wash_alpha: u8 = match biome {
        BiomeKind::Snow => 176,
        BiomeKind::Desert => 162,
        BiomeKind::Mountains | BiomeKind::Industrial | BiomeKind::RuinedCity => 136,
        BiomeKind::Metropolis => 148,
        BiomeKind::Plains => 68,
        BiomeKind::Forest | BiomeKind::Islands => 0,
    };
    let mut wash_mesh = (textured_bg && wash_alpha > 0).then(Mesh::default);

    for iy in 0..=gy {
        let fy = iy as f32 / gy as f32;
        let py = rect.top() + fy * rect.height();
        for ix in 0..=gx {
            let fx = ix as f32 / gx as f32;
            let px = rect.left() + fx * rect.width();
            let dx = px - cx;
            let dy = py - cy;
            // Isometric UV projection: inverse of (x-y, (x+y)*0.48)
            let iso_u = (dx * 0.5 + dy / (2.0 * 0.48)) * uv_density;
            let iso_v = (-dx * 0.5 + dy / (2.0 * 0.48)) * uv_density;
            let d = (dx.hypot(dy * 1.15) / max_r).clamp(0.0, 1.0);
            let col = if d < 0.55 {
                let t = d / 0.55;
                lerp_color(center_col, mid_col, t)
            } else {
                let t = (d - 0.55) / 0.45;
                lerp_color(mid_col, edge_col, t)
            };
            mesh.vertices.push(Vertex {
                pos: Pos2::new(px, py),
                uv: Pos2::new(iso_u, iso_v),
                color: col,
            });
            if let Some(w_mesh) = wash_mesh.as_mut() {
                w_mesh.vertices.push(Vertex {
                    pos: Pos2::new(px, py),
                    uv: Pos2::ZERO,
                    color: Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), wash_alpha),
                });
            }
        }
    }
    let stride = (gx + 1) as u32;
    for iy in 0..gy as u32 {
        for ix in 0..gx as u32 {
            let i0 = iy * stride + ix;
            let i1 = i0 + 1;
            let i2 = i0 + stride + 1;
            let i3 = i0 + stride;
            mesh.indices.extend_from_slice(&[i0, i1, i2, i0, i2, i3]);
            if let Some(w_mesh) = wash_mesh.as_mut() {
                w_mesh.indices.extend_from_slice(&[i0, i1, i2, i0, i2, i3]);
            }
        }
    }
    painter.add(Shape::mesh(mesh));
    if let Some(w_mesh) = wash_mesh {
        painter.add(Shape::mesh(w_mesh));
    }

    if biome == BiomeKind::Islands {
        let wave_col = Color32::from_rgba_unmultiplied(165, 243, 252, 56);
        for row in 0..11 {
            let y0 = rect.top() + (row as f32 + 0.45) * rect.height() / 11.0;
            let shift = (elapsed * 18.0 + row as f32 * 42.0).sin() * 26.0;
            let x0 = rect.left() + ((row as f32 * 157.0 + shift) % (rect.width() * 0.72).max(100.0));
            let x1 = x0 + 96.0;
            let mid = Pos2::new((x0 + x1) * 0.5, y0 + 14.0);
            painter.line_segment([Pos2::new(x0, y0), mid], Stroke::new(2.0_f32, wave_col));
            painter.line_segment([mid, Pos2::new(x1, y0 + 22.0)], Stroke::new(1.5_f32, wave_col));
        }
    } else if biome == BiomeKind::Metropolis {
        let grid_c = Color32::from_rgba_unmultiplied(56, 206, 255, 32);
        let grid_painter = painter.with_clip_rect(main_rect.intersect(painter.clip_rect()));
        for step in -4..12 {
            let p_a = xf.world_to_screen(xf.local_player, step as f32 * 3.0, -8.0);
            let p_b = xf.world_to_screen(xf.local_player, step as f32 * 3.0, 24.0);
            grid_painter.line_segment([p_a, p_b], Stroke::new(1.0_f32, grid_c));
        }
    }
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    Color32::from_rgb(
        (a.r() as f32 + (b.r() as f32 - a.r() as f32) * t) as u8,
        (a.g() as f32 + (b.g() as f32 - a.g() as f32) * t) as u8,
        (a.b() as f32 + (b.b() as f32 - a.b() as f32) * t) as u8,
    )
}

fn collect_border_props<'a>(
    layout: MapLayout,
    theme: VisualTheme,
    biome: BiomeKind,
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
    let base_seed = layout_seed
        .wrapping_add(arena.0 as u32 * 31)
        .wrapping_add((biome as u32).wrapping_mul(131));

    // Place 2 perimeter isometric bridges anchored safely outside road approaches
    for (bx, by, flip) in [(-1.35, 1.35, false), (bw + 1.55, bh * 0.52, true)] {
        if matches!(biome, BiomeKind::Islands | BiomeKind::Forest | BiomeKind::Metropolis | BiomeKind::Plains) {
            items.push((
                bx + by,
                DepthItem::ArchBuilding {
                    arena,
                    wx: bx,
                    wy: by,
                    kind: ArchKind::Bridge,
                    scale: 1.05,
                    flip,
                },
            ));
        }
    }

    let mut spots = Vec::new();
    // Perimeter valley props spaced cleanly outside back rims & below front cliff walls
    let step = 2.25_f32;
    let mut k = 0.5_f32;
    while k < bw - 0.3 {
        spots.push((k, -0.82));
        spots.push((k - 0.5, -2.45));
        k += step;
    }
    let mut k = 0.5_f32;
    while k < bh - 0.3 {
        spots.push((-0.82, k));
        spots.push((-2.45, k - 0.4));
        k += step;
    }
    let mut k = 0.8_f32;
    while k < bh - 0.8 {
        spots.push((bw + 1.52, k));
        spots.push((bw + 3.15, k + 0.5));
        k += step * 1.1;
    }
    let mut k = 0.8_f32;
    while k < bw - 0.8 {
        spots.push((k, bh + 1.52));
        spots.push((k + 0.5, bh + 3.15));
        k += step * 1.1;
    }
    // Outer quadrants around the valley floor (safely clear of playable cliff apron)
    for &(qx, qy) in &[
        (-2.2, -2.0), (-3.8, 0.8), (-4.0, 4.2), (-3.6, 8.2), (-2.8, 11.4),
        (1.2, -3.6), (5.0, -3.8), (8.8, -3.4), (12.2, -2.4),
        (bw + 2.4, -1.0), (bw + 4.0, 2.2), (bw + 4.2, 6.2), (bw + 3.6, 10.2),
        (-1.2, bh + 2.4), (2.4, bh + 3.8), (6.4, bh + 4.0), (10.4, bh + 3.4),
    ] {
        spots.push((qx, qy));
    }

    for (idx, (wx, wy)) in spots.into_iter().enumerate() {
        let h = base_seed.wrapping_add((idx as u32).wrapping_mul(2654435761));
        if h % 5 == 0 {
            continue;
        }
        let jx = ((h % 100) as f32 / 100.0 - 0.5) * 0.38;
        let jy = (((h >> 8) % 100) as f32 / 100.0 - 0.5) * 0.38;
        let kind_idx = ((h >> 16) as usize) % 3;
        let scale = 0.82 + (((h >> 20) % 28) as f32) / 100.0;
        let flip = (h & 1) == 1;
        let px = wx + jx;
        let py = wy + jy;
        // Strict guard: never encroach on playable diamond or front cliff apron!
        if px > -0.45 && px < bw + 1.15 && py > -0.45 && py < bh + 1.15 {
            continue;
        }
        let arch_roll = (h >> 11) % 10;
        let arch_opt: Option<ArchKind> = match biome {
            BiomeKind::Metropolis => match arch_roll {
                0..=2 => Some(ArchKind::Skyscraper),
                3..=4 => Some(ArchKind::House),
                5 => Some(ArchKind::Watchtower),
                6 => Some(ArchKind::Warehouse),
                _ => None,
            },
            BiomeKind::Industrial => match arch_roll {
                0..=2 => Some(ArchKind::Factory),
                3..=4 => Some(ArchKind::Warehouse),
                5 => Some(ArchKind::Watchtower),
                _ => None,
            },
            BiomeKind::RuinedCity => match arch_roll {
                0..=3 => Some(ArchKind::Ruins),
                4..=5 => Some(ArchKind::House),
                6 => Some(ArchKind::Skyscraper),
                _ => None,
            },
            BiomeKind::Plains | BiomeKind::Forest => match arch_roll {
                0 => Some(ArchKind::House),
                1 => Some(ArchKind::Warehouse),
                2 => Some(ArchKind::Watchtower),
                3 if theme != VisualTheme::Fantasy => Some(ArchKind::Factory),
                _ => None,
            },
            BiomeKind::Desert => match arch_roll {
                0..=1 => Some(ArchKind::Ruins),
                2 => Some(ArchKind::Watchtower),
                3 => Some(ArchKind::Warehouse),
                _ => None,
            },
            BiomeKind::Snow | BiomeKind::Mountains => match arch_roll {
                0 => Some(ArchKind::Watchtower),
                1 => Some(ArchKind::Warehouse),
                2 => Some(ArchKind::Ruins),
                3 if matches!(theme, VisualTheme::Military | VisualTheme::SciFi) => Some(ArchKind::Factory),
                _ => None,
            },
            BiomeKind::Islands => match arch_roll {
                0 => Some(ArchKind::Watchtower),
                1 => Some(ArchKind::Warehouse),
                2 => Some(ArchKind::House),
                _ => None,
            },
        };
        if let Some(kind) = arch_opt {
            items.push((
                px + py,
                DepthItem::ArchBuilding {
                    arena,
                    wx: px,
                    wy: py,
                    kind,
                    scale,
                    flip,
                },
            ));
        } else if !matches!(biome, BiomeKind::Desert | BiomeKind::Metropolis) || idx % 3 == 0 {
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
}

fn opp_card_rect(board: Rect, tile: f32) -> Rect {
    Rect::from_min_max(
        board.min - Vec2::new(4.0, 20.0),
        board.max + Vec2::new(4.0, tile * 0.92 + 4.0),
    )
}

fn opp_inspect_btn_rect(card: Rect) -> Rect {
    Rect::from_min_size(Pos2::new(card.right() - 24.0, card.top() + 2.5), Vec2::new(20.0, 15.0))
}

fn draw_search_icon(painter: &Painter, center: Pos2, r: f32, col: Color32) {
    let lens_c = center + Vec2::new(-r * 0.16, -r * 0.16);
    painter.circle_stroke(lens_c, r * 0.54, Stroke::new(1.5_f32, col));
    let dir = Vec2::new(0.707, 0.707);
    painter.line_segment(
        [lens_c + dir * (r * 0.44), lens_c + dir * (r * 1.12)],
        Stroke::new(1.7_f32, col),
    );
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
        let card = opp_card_rect(board, tile);
        painter.rect_filled(card, 6.0, BG_PANEL);
        painter.rect_stroke(
            card,
            6.0,
            Stroke::new(if is_target || is_hovered_opp { 2.0_f32 } else { 1.1_f32 }, accent),
        );
        let pct = ((player.hp.max(0) as f32 / player.max_hp.max(1) as f32) * 100.0).round() as i32;
        let header = Rect::from_min_max(card.min + Vec2::new(4.0, 2.0), Pos2::new(card.right() - 26.0, board.top() - 2.0));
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
            Pos2::new((header.right() - 32.0).max(header.left() + 26.0), header.bottom()),
        );
        painter.with_clip_rect(name_rect.intersect(painter.clip_rect())).text(
            name_rect.left_center(),
            Align2::LEFT_CENTER,
            name_text,
            FontId::proportional(10.8),
            if is_target { Color32::WHITE } else { Color32::from_rgb(220, 232, 245) },
        );
        painter.text(
            Pos2::new(header.right() - 2.0, header.center().y),
            Align2::RIGHT_CENTER,
            hp_str,
            FontId::proportional(10.2),
            hp_col,
        );
        let insp_r = opp_inspect_btn_rect(card);
        painter.rect_filled(insp_r, 4.0, Color32::from_rgba_unmultiplied(16, 44, 72, 235));
        painter.rect_stroke(insp_r, 4.0, Stroke::new(1.0_f32, NEUTRAL_BLUE));
        draw_search_icon(painter, insp_r.center(), 4.5, NEUTRAL_BLUE);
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

    let (bw, bh) = if sim.mode == GameMode::Sandbox && arena == PlayerId::P1 {
        sim.sandbox.as_ref().map_or((DUAL_COLS, DUAL_ROWS), |s| (s.cols as i32, s.rows as i32))
    } else {
        (DUAL_COLS, DUAL_ROWS)
    };
    draw_platform(painter, xf, arena, bw, bh, sim, assets, pal);

    // Draw Sandbox custom painted tiles + extra portal feeder branches before main road
    if sim.mode == GameMode::Sandbox && arena == PlayerId::P1 {
        if let Some(sb) = &sim.sandbox {
            for ob in &sb.obstacles {
                let patch_col = match ob.kind {
                    SandboxTileProp::Obstacle => continue,
                    SandboxTileProp::GrassTile => Color32::from_rgba_unmultiplied(74, 182, 92, 145),
                    SandboxTileProp::SandTile => Color32::from_rgba_unmultiplied(232, 192, 112, 165),
                    SandboxTileProp::SnowTile => Color32::from_rgba_unmultiplied(228, 244, 255, 195),
                    SandboxTileProp::MetalTile => Color32::from_rgba_unmultiplied(64, 118, 168, 165),
                };
                let (gx, gy) = (ob.x.floor(), ob.y.floor());
                let quad = vec![
                    xf.world_to_screen(arena, gx + 0.04, gy + 0.04),
                    xf.world_to_screen(arena, gx + 0.96, gy + 0.04),
                    xf.world_to_screen(arena, gx + 0.96, gy + 0.96),
                    xf.world_to_screen(arena, gx + 0.04, gy + 0.96),
                ];
                painter.add(Shape::convex_polygon(quad, patch_col, Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 45))));
            }
        }
    }

    let route = if sim.mode == GameMode::Sandbox && arena == PlayerId::P1 {
        sandbox_route(sim)
    } else {
        dual_waypoints(sim.layout, arena)
    };
    if sim.mode == GameMode::Sandbox && arena == PlayerId::P1 {
        if let Some(sb) = &sim.sandbox {
            let cit = route.last().copied().unwrap_or((bw as f32 - 2.0, bh as f32 - 1.8));
            for &(px, py) in &sb.extra_portals {
                draw_road_polyline(painter, xf, arena, &[(px, py), cit], sim.theme, assets, pal, sim.elapsed);
            }
        }
    }
    draw_road_polyline(painter, xf, arena, &route, sim.theme, assets, pal, sim.elapsed);

    if sim.mode == GameMode::Sandbox && arena == PlayerId::P1 && !sim.sandbox.as_ref().map_or(true, |s| s.custom_waypoints.is_empty()) {
        for (idx, &(wx, wy)) in route.iter().enumerate() {
            let c = xf.world_to_screen(arena, wx, wy);
            painter.circle_filled(c, 8.5, Color32::from_rgb(16, 42, 68));
            painter.circle_stroke(c, 8.5, Stroke::new(1.5_f32, Color32::from_rgb(56, 206, 255)));
            painter.text(c, Align2::CENTER_CENTER, format!("{}", idx + 1), FontId::proportional(10.0), Color32::WHITE);
        }
    }
}

fn draw_coop_board_base(
    painter: &Painter,
    xf: ArenaTransform,
    sim: &SimSnapshot,
    assets: &GameAssets,
    pal: &ThemePalette,
) {
    let n = sim.players.len().max(2);
    let (cw, ch) = coop_dimensions(n);
    draw_platform(painter, xf, PlayerId::P1, cw, ch, sim, assets, pal);
    let lanes = coop_lane_count(n);
    for lane in 0..lanes {
        let route = coop_waypoints(n, lane);
        draw_road_polyline(painter, xf, PlayerId::P1, &route, sim.theme, assets, pal, sim.elapsed);
    }
    let (cx, cy) = coop_citadel_pos(n);
    let c_px = xf.world_to_screen(PlayerId::P1, cx, cy);
    painter.add(Shape::convex_polygon(
        ArenaTransform::ground_disk(c_px, xf.tug_tile * 1.45),
        Color32::from_rgba_unmultiplied(ALLY_GREEN.r(), ALLY_GREEN.g(), ALLY_GREEN.b(), 18),
        Stroke::new(1.5_f32, Color32::from_rgba_unmultiplied(ALLY_GREEN.r(), ALLY_GREEN.g(), ALLY_GREEN.b(), 110)),
    ));
}

fn draw_coop_roster_sidebar(
    painter: &Painter,
    zone: Rect,
    sim: &SimSnapshot,
    local_player: PlayerId,
) {
    let side_clip = painter.with_clip_rect(zone);
    let pad = 6.0;
    let inner = zone.shrink2(Vec2::new(pad, 6.0));
    let n = sim.players.len().max(2);
    let (cw, ch) = coop_dimensions(n);
    let lanes = coop_lane_count(n);

    // Header
    let hdr_rect = Rect::from_min_size(inner.min, Vec2::new(inner.width(), 28.0));
    draw_chamfer_panel(
        &side_clip,
        hdr_rect,
        6.0,
        BG_INSET,
        Color32::from_rgba_unmultiplied(ALLY_GREEN.r(), ALLY_GREEN.g(), ALLY_GREEN.b(), 165),
        false,
    );
    draw_icon(
        &side_clip,
        Pos2::new(hdr_rect.left() + 16.0, hdr_rect.center().y),
        14.0,
        UiIcon::Users,
        ALLY_GREEN,
    );
    side_clip.text(
        Pos2::new(hdr_rect.left() + 30.0, hdr_rect.center().y),
        Align2::LEFT_CENTER,
        format!("КООПЕРАЦИЯ ({n})"),
        FontId::proportional(13.0),
        Color32::WHITE,
    );
    side_clip.text(
        Pos2::new(hdr_rect.right() - 8.0, hdr_rect.center().y),
        Align2::RIGHT_CENTER,
        format!("Волна {}/{}", sim.wave, GameMode::COOP_MAX_WAVES),
        FontId::proportional(11.5),
        NEUTRAL_BLUE,
    );

    // Dynamic arena info strip
    let info_r = Rect::from_min_size(
        Pos2::new(inner.left(), hdr_rect.bottom() + 6.0),
        Vec2::new(inner.width(), 24.0),
    );
    side_clip.rect_filled(info_r, 4.0, Color32::from_rgba_unmultiplied(56, 189, 248, 22));
    side_clip.rect_stroke(
        info_r,
        4.0,
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(NEUTRAL_BLUE.r(), NEUTRAL_BLUE.g(), NEUTRAL_BLUE.b(), 120)),
    );
    side_clip.text(
        info_r.center(),
        Align2::CENTER_CENTER,
        format!("Карта {}×{}  ·  Фронтов: {}  ·  Вместе!", cw, ch, lanes),
        FontId::proportional(10.8),
        Color32::from_rgb(206, 232, 248),
    );

    // Shared Bastion HP banner
    let shared_hp = sim.players.first().map(|p| (p.hp.max(0), p.max_hp.max(1))).unwrap_or((0, 1));
    let hp_frac = (shared_hp.0 as f32 / shared_hp.1 as f32).clamp(0.0, 1.0);
    let hp_r = Rect::from_min_size(
        Pos2::new(inner.left(), info_r.bottom() + 6.0),
        Vec2::new(inner.width(), 30.0),
    );
    draw_chamfer_panel(&side_clip, hp_r, 5.0, BG_PANEL, ALLY_GREEN, false);
    side_clip.text(
        Pos2::new(hp_r.left() + 10.0, hp_r.top() + 9.0),
        Align2::LEFT_CENTER,
        "ОБЩИЙ БАСТИОН",
        FontId::proportional(10.5),
        ALLY_GREEN,
    );
    side_clip.text(
        Pos2::new(hp_r.right() - 10.0, hp_r.top() + 9.0),
        Align2::RIGHT_CENTER,
        format!("{}/{}", shared_hp.0, shared_hp.1),
        FontId::proportional(10.8),
        Color32::WHITE,
    );
    let bar_bg = Rect::from_min_size(
        Pos2::new(hp_r.left() + 8.0, hp_r.bottom() - 9.0),
        Vec2::new(hp_r.width() - 16.0, 5.0),
    );
    side_clip.rect_filled(bar_bg, 2.5, Color32::from_rgb(16, 28, 42));
    side_clip.rect_filled(
        Rect::from_min_size(bar_bg.min, Vec2::new(bar_bg.width() * hp_frac, bar_bg.height())),
        2.5,
        if hp_frac > 0.45 { ALLY_GREEN } else { ENEMY_RED },
    );

    let mut cur_y = hp_r.bottom() + 8.0;
    let avail_h = (inner.bottom() - cur_y).max(120.0);
    let count = sim.players.len().max(1) as f32;
    let row_gap = 5.0;
    let row_h = ((avail_h - row_gap * count) / count).clamp(44.0, 68.0);

    for p in &sim.players {
        if cur_y + row_h > inner.bottom() + 2.0 {
            break;
        }
        let is_me = p.id == local_player;
        let row_r = Rect::from_min_size(Pos2::new(inner.left(), cur_y), Vec2::new(inner.width(), row_h));
        let row_fill = if is_me {
            Color32::from_rgba_unmultiplied(14, 46, 54, 240)
        } else {
            BG_PANEL
        };
        let border_col = if p.disconnected {
            Color32::from_rgb(88, 98, 114)
        } else if is_me {
            ALLY_GREEN
        } else {
            Color32::from_rgba_unmultiplied(ALLY_GREEN.r(), ALLY_GREEN.g(), ALLY_GREEN.b(), 125)
        };
        draw_chamfer_panel(&side_clip, row_r, 6.0, row_fill, border_col, is_me);

        side_clip.rect_filled(
            Rect::from_min_size(row_r.min + Vec2::new(2.0, 5.0), Vec2::new(3.5, row_h - 10.0)),
            1.5,
            ALLY_GREEN,
        );
        let dot_c = Pos2::new(row_r.left() + 14.0, row_r.top() + row_h * 0.34);
        if is_me {
            side_clip.circle_stroke(dot_c, 6.2, Stroke::new(1.3_f32, NEUTRAL_BLUE));
        }
        side_clip.circle_filled(dot_c, 4.2, ALLY_GREEN);

        let (conn_txt, conn_col) = if p.disconnected {
            ("Вышел", ENEMY_RED)
        } else if p.is_bot {
            ("Союзн. ИИ", NEUTRAL_BLUE)
        } else {
            ("Онлайн", ALLY_GREEN)
        };
        side_clip.text(
            Pos2::new(row_r.right() - 8.0, dot_c.y),
            Align2::RIGHT_CENTER,
            conn_txt,
            FontId::proportional(10.2),
            conn_col,
        );

        let name_lbl = if is_me {
            format!("{} [Вы]", p.name)
        } else {
            p.name.clone()
        };
        let name_clip_r = Rect::from_min_max(
            Pos2::new(row_r.left() + 23.0, row_r.top() + 2.0),
            Pos2::new((row_r.right() - 62.0).max(row_r.left() + 48.0), row_r.top() + row_h * 0.56),
        );
        side_clip.with_clip_rect(name_clip_r).text(
            Pos2::new(name_clip_r.left(), dot_c.y),
            Align2::LEFT_CENTER,
            name_lbl,
            FontId::proportional(11.8),
            Color32::WHITE,
        );

        let stats_y = row_r.top() + row_h * 0.74;
        let towers_n = sim.towers.iter().filter(|t| t.owner == p.id).count();
        let farms_n = sim.farms.iter().filter(|f| f.owner == p.id).count();
        side_clip.text(
            Pos2::new(row_r.left() + 12.0, stats_y),
            Align2::LEFT_CENTER,
            format!("Баш: {}  Ферм: {}", towers_n, farms_n),
            FontId::proportional(10.4),
            Color32::from_rgb(198, 220, 240),
        );

        let kill_x = row_r.center().x + 6.0;
        draw_icon(&side_clip, Pos2::new(kill_x, stats_y), 11.5, UiIcon::Crosshair, Color32::from_rgb(203, 213, 225));
        side_clip.text(
            Pos2::new(kill_x + 9.0, stats_y),
            Align2::LEFT_CENTER,
            format!("{}", p.enemies_killed),
            FontId::proportional(10.4),
            Color32::from_rgb(226, 232, 240),
        );

        draw_icon(&side_clip, Pos2::new(row_r.right() - 48.0, stats_y), 11.0, UiIcon::Coin, Color32::from_rgb(250, 204, 21));
        side_clip.text(
            Pos2::new(row_r.right() - 8.0, stats_y),
            Align2::RIGHT_CENTER,
            format_gold_i64(p.gold),
            FontId::proportional(10.5),
            Color32::from_rgb(250, 204, 21),
        );

        cur_y += row_h + row_gap;
    }
}

fn draw_tri_frontline_borders(painter: &Painter, xf: ArenaTransform, elapsed: f32) {
    let hub = (14.55_f32, 14.55_f32);
    let hub_s = xf.world_to_screen(PlayerId::P1, hub.0, hub.1);
    let rays = [
        ((10.57_f32, TRI_ROWS as f32), ALLY_GREEN),
        ((TRI_COLS as f32, 10.57_f32), Color32::from_rgb(249, 115, 22)),
        ((0.0_f32, 0.0_f32), NEUTRAL_BLUE),
    ];
    let pulse = 0.72 + 0.28 * (elapsed * 2.2).sin();
    for ((ex, ey), col) in rays {
        let end_s = xf.world_to_screen(PlayerId::P1, ex, ey);
        let segs = 12;
        for s in 0..segs {
            if s % 2 == 1 {
                continue;
            }
            let t0 = s as f32 / segs as f32;
            let t1 = (s + 1) as f32 / segs as f32;
            let a = hub_s.lerp(end_s, t0);
            let b = hub_s.lerp(end_s, t1);
            painter.line_segment(
                [a, b],
                Stroke::new(
                    (xf.tug_tile * 0.06).clamp(1.3, 2.5),
                    Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), (135.0 * pulse) as u8),
                ),
            );
        }
    }
}

fn draw_triumvirate_board_base(
    painter: &Painter,
    xf: ArenaTransform,
    sim: &SimSnapshot,
    assets: &GameAssets,
    pal: &ThemePalette,
    target_opponent: Option<PlayerId>,
) {
    draw_platform(painter, xf, PlayerId::P1, TRI_COLS, TRI_ROWS, sim, assets, pal);
    draw_tri_frontline_borders(painter, xf, sim.elapsed);
    for route in tri_all_roads() {
        draw_road_polyline(painter, xf, PlayerId::P1, &route, sim.theme, assets, pal, sim.elapsed);
    }
    // Central Nexus glow ring
    let nex = xf.world_to_screen(PlayerId::P1, TRI_NEXUS.0, TRI_NEXUS.1);
    painter.add(Shape::convex_polygon(
        ArenaTransform::ground_disk(nex, xf.tug_tile * 1.15),
        Color32::from_rgba_unmultiplied(168, 85, 247, 26),
        Stroke::new(1.5_f32, Color32::from_rgba_unmultiplied(192, 132, 252, 145)),
    ));
    for p in &sim.players {
        let (cx, cy) = tri_citadel_pos(p.id);
        let c_px = xf.world_to_screen(PlayerId::P1, cx, cy);
        let is_me = p.id == xf.local_player;
        let is_target = !is_me && target_opponent == Some(p.id);
        let ring_col = if is_target {
            ACCENT_GOLD
        } else if is_me {
            ALLY_GREEN
        } else {
            p.id.color()
        };
        painter.add(Shape::convex_polygon(
            ArenaTransform::ground_disk(c_px, xf.tug_tile * if is_target { 1.48 } else { 1.25 }),
            Color32::from_rgba_unmultiplied(ring_col.r(), ring_col.g(), ring_col.b(), 24),
            Stroke::new(if is_target { 2.0_f32 } else { 1.3_f32 }, ring_col),
        ));
    }
}

fn tri_sidebar_rows(zone: Rect, sim: &SimSnapshot) -> Vec<(usize, Rect, Rect)> {
    let inner = zone.shrink2(Vec2::new(6.0, 6.0));
    let mut cur_y = inner.top() + 70.0;
    let avail_h = (inner.bottom() - cur_y).max(140.0);
    let count = sim.players.len().max(1) as f32;
    let row_gap = 6.0;
    let row_h = ((avail_h - row_gap * count) / count).clamp(58.0, 88.0);
    let mut rows = Vec::with_capacity(sim.players.len());
    for i in 0..sim.players.len() {
        if cur_y + row_h > inner.bottom() + 2.0 {
            break;
        }
        let r = Rect::from_min_size(Pos2::new(inner.left(), cur_y), Vec2::new(inner.width(), row_h));
        let insp = Rect::from_min_size(Pos2::new(r.right() - 28.0, r.top() + 6.0), Vec2::new(22.0, 18.0));
        rows.push((i, r, insp));
        cur_y += row_h + row_gap;
    }
    rows
}

fn draw_triumvirate_roster_sidebar(
    painter: &Painter,
    zone: Rect,
    sim: &SimSnapshot,
    local_player: PlayerId,
    target_opponent: Option<PlayerId>,
) {
    let side_clip = painter.with_clip_rect(zone);
    let inner = zone.shrink2(Vec2::new(6.0, 6.0));
    let hdr_rect = Rect::from_min_size(inner.min, Vec2::new(inner.width(), 28.0));
    let violet = Color32::from_rgb(192, 132, 252);
    draw_chamfer_panel(&side_clip, hdr_rect, 6.0, BG_INSET, violet, false);
    draw_icon(&side_clip, Pos2::new(hdr_rect.left() + 16.0, hdr_rect.center().y), 14.0, UiIcon::Users, violet);
    side_clip.text(
        Pos2::new(hdr_rect.left() + 30.0, hdr_rect.center().y),
        Align2::LEFT_CENTER,
        "ТРИУМВИРАТ 1v1v1",
        FontId::proportional(12.2),
        Color32::WHITE,
    );
    side_clip.text(
        Pos2::new(hdr_rect.right() - 8.0, hdr_rect.center().y),
        Align2::RIGHT_CENTER,
        format!("Волна {}", sim.wave),
        FontId::proportional(11.0),
        NEUTRAL_BLUE,
    );

    let info_r = Rect::from_min_size(Pos2::new(inner.left(), hdr_rect.bottom() + 6.0), Vec2::new(inner.width(), 24.0));
    side_clip.rect_filled(info_r, 4.0, Color32::from_rgba_unmultiplied(168, 85, 247, 26));
    side_clip.rect_stroke(info_r, 4.0, Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(192, 132, 252, 130)));
    side_clip.text(
        info_r.center(),
        Align2::CENTER_CENTER,
        "Единое поле 26×26 · Линии фронта",
        FontId::proportional(10.5),
        Color32::from_rgb(233, 213, 255),
    );

    for (i, row_r, insp_r) in tri_sidebar_rows(zone, sim) {
        let Some(p) = sim.players.get(i) else { continue; };
        let is_me = p.id == local_player;
        let is_target = !is_me && target_opponent == Some(p.id);
        let p_col = if is_me { ALLY_GREEN } else { p.id.color() };
        let border = if is_target { ACCENT_GOLD } else if is_me { ALLY_GREEN } else { p_col };
        draw_chamfer_panel(
            &side_clip,
            row_r,
            6.0,
            if is_target { Color32::from_rgb(38, 28, 16) } else { BG_PANEL },
            border,
            is_me || is_target,
        );
        let sector_lbl = match i {
            0 => "Сектор: Юг",
            1 => "Сектор: Запад",
            _ => "Сектор: Восток",
        };
        side_clip.circle_filled(Pos2::new(row_r.left() + 14.0, row_r.top() + 15.0), 4.5, p_col);
        let title_str = if is_me {
            format!("{} [Вы]", p.name)
        } else if is_target {
            format!("{} · ЦЕЛЬ", p.name)
        } else {
            p.name.clone()
        };
        let title_clip = Rect::from_min_max(
            Pos2::new(row_r.left() + 23.0, row_r.top() + 4.0),
            Pos2::new((insp_r.left() - 4.0).max(row_r.left() + 48.0), row_r.top() + 26.0),
        );
        side_clip.with_clip_rect(title_clip).text(
            title_clip.left_center(),
            Align2::LEFT_CENTER,
            title_str,
            FontId::proportional(11.6),
            Color32::WHITE,
        );
        side_clip.rect_filled(insp_r, 4.0, Color32::from_rgba_unmultiplied(16, 44, 72, 235));
        side_clip.rect_stroke(insp_r, 4.0, Stroke::new(1.0_f32, NEUTRAL_BLUE));
        draw_search_icon(&side_clip, insp_r.center(), 4.8, NEUTRAL_BLUE);

        let bar_bg = Rect::from_min_size(Pos2::new(row_r.left() + 10.0, row_r.top() + 29.0), Vec2::new(row_r.width() - 20.0, 5.0));
        let hp_frac = (p.hp.max(0) as f32 / p.max_hp.max(1) as f32).clamp(0.0, 1.0);
        side_clip.rect_filled(bar_bg, 2.5, Color32::from_rgb(16, 26, 40));
        side_clip.rect_filled(
            Rect::from_min_size(bar_bg.min, Vec2::new(bar_bg.width() * hp_frac, bar_bg.height())),
            2.5,
            if hp_frac > 0.45 { ALLY_GREEN } else { ENEMY_RED },
        );

        let towers_n = sim.towers.iter().filter(|t| t.owner == p.id).count();
        let stats_y = row_r.bottom() - 14.0;
        side_clip.text(
            Pos2::new(row_r.left() + 10.0, stats_y),
            Align2::LEFT_CENTER,
            format!("{} · Баш:{}", sector_lbl, towers_n),
            FontId::proportional(10.0),
            Color32::from_rgb(186, 210, 232),
        );
        side_clip.text(
            Pos2::new(row_r.right() - 10.0, stats_y),
            Align2::RIGHT_CENTER,
            format!("{} HP · {}г", format_compact_hp(p.hp as f32), format_gold_i64(p.gold)),
            FontId::proportional(10.2),
            ACCENT_GOLD,
        );
    }
}

/// Full-scale interactive modal renderer showing any opponent's arena, towers, units, and Citadel clearly.
pub fn draw_opponent_inspect_view(
    ui: &mut egui::Ui,
    sim: &SimSnapshot,
    target: PlayerId,
    assets: &GameAssets,
    ui_time: f32,
) {
    let avail = ui.available_rect_before_wrap();
    let (response, painter) = ui.allocate_painter(avail.size(), Sense::hover());
    let rect = response.rect;
    let pal = sim.theme.palette();
    let p_count = sim.players.len().max(1);
    let slot_arena = if sim.mode.is_shared_board() { PlayerId::P1 } else { target };
    let (bw, bh) = match sim.mode {
        GameMode::TugOfWar => (TUG_COLS, TUG_ROWS),
        GameMode::CoopVsAi => coop_dimensions(p_count),
        GameMode::Triumvirate => (TRI_COLS, TRI_ROWS),
        _ => (DUAL_COLS, DUAL_ROWS),
    };
    let (origin, tile) = ArenaTransform::fit(rect.shrink2(Vec2::new(14.0, 20.0)), Vec2::new(bw as f32, bh as f32));
    let mut arenas = [None; MAX_PLAYERS];
    arenas[slot_arena.index()] = Some((origin, tile, true));
    let xf = ArenaTransform {
        mode: sim.mode,
        layout: sim.layout,
        player_count: p_count,
        local_player: slot_arena,
        sandbox_dims: (bw as usize, bh as usize),
        arenas,
        left_grid_zone: None,
        right_main_zone: Some(rect),
        tug_origin: origin,
        tug_tile: tile,
    };

    let clip = painter.with_clip_rect(rect.shrink(1.0));
    draw_green_valley_backdrop(&clip, rect, xf, sim.theme, sim.biome, sim.elapsed, assets);
    match sim.mode {
        GameMode::Triumvirate => {
            draw_triumvirate_board_base(&clip, xf, sim, assets, &pal, Some(target));
        }
        GameMode::TugOfWar => {
            draw_tug_board_base(&clip, xf, sim, assets, &pal);
        }
        GameMode::CoopVsAi => {
            draw_coop_board_base(&clip, xf, sim, assets, &pal);
        }
        _ => {
            draw_dual_board_base(&clip, xf, target, sim, assets, &pal, true, true, false);
        }
    }

    let mut items: Vec<(f32, DepthItem<'_>)> = Vec::new();
    collect_border_props(sim.layout, sim.theme, sim.biome, slot_arena, bw as f32, bh as f32, &mut items);

    for tower in &sim.towers {
        let belongs = sim.mode.is_shared_board() || tower.owner == target;
        if belongs {
            items.push((
                tower.x + tower.y,
                DepthItem::Tower {
                    tower,
                    is_selected: sim.mode.is_shared_board() && tower.owner == target,
                    in_overdrive: sim.players.get(tower.owner.index()).map_or(false, |p| p.overdrive_timer > 0.0),
                },
            ));
        }
    }
    for farm in &sim.farms {
        let belongs = sim.mode.is_shared_board() || farm.owner == target;
        if belongs {
            items.push((farm.x + farm.y, DepthItem::Farm { farm, is_selected: false }));
        }
    }
    for unit in &sim.units {
        let belongs = sim.mode.is_shared_board() || unit.target_player == target;
        if belongs {
            items.push((unit.x + unit.y, DepthItem::Unit { unit }));
        }
    }

    match sim.mode {
        GameMode::Triumvirate => {
            items.push((TRI_NEXUS.0 + TRI_NEXUS.1, DepthItem::Portal { arena: PlayerId::P1, wx: TRI_NEXUS.0, wy: TRI_NEXUS.1 }));
            for p in &sim.players {
                let (cx, cy) = tri_citadel_pos(p.id);
                items.push((
                    cx + cy,
                    DepthItem::Citadel {
                        arena: PlayerId::P1,
                        wx: cx,
                        wy: cy,
                        accent: if p.id == target { ACCENT_GOLD } else { p.id.color() },
                        is_enemy_tint: p.id != target,
                    },
                ));
            }
        }
        GameMode::TugOfWar => {
            let cy = TUG_ROWS as f32 * 0.5;
            for (side, x) in [(0, 0.65), (1, TUG_COLS as f32 - 0.65)] {
                let is_t = side == target.tug_side();
                items.push((
                    x + cy,
                    DepthItem::Citadel {
                        arena: PlayerId::P1,
                        wx: x,
                        wy: cy,
                        accent: if is_t { ACCENT_GOLD } else { NEUTRAL_BLUE },
                        is_enemy_tint: !is_t,
                    },
                ));
            }
        }
        _ => {
            let route = dual_waypoints(sim.layout, target);
            let (px, py) = route[0];
            items.push((px + py, DepthItem::Portal { arena: target, wx: px, wy: py }));
            let (cx, cy) = route[route.len() - 1];
            items.push((
                cx + cy,
                DepthItem::Citadel {
                    arena: target,
                    wx: cx,
                    wy: cy,
                    accent: ACCENT_GOLD,
                    is_enemy_tint: true,
                },
            ));
        }
    }

    items.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (_, item) in items {
        match item {
            DepthItem::Prop { arena, wx, wy, kind_idx, scale, flip } => {
                draw_prop_pine(&clip, xf, arena, wx, wy, kind_idx, scale, flip, sim.theme, assets);
            }
            DepthItem::ArchBuilding { arena, wx, wy, kind, scale, flip } => {
                draw_arch_building(&clip, xf, arena, wx, wy, kind, scale, flip, sim.theme, sim.biome, sim.elapsed);
            }
            DepthItem::Tower { tower, is_selected, in_overdrive } => {
                let owner_skin = sim.players.get(tower.owner.index()).map(|p| p.skin).unwrap_or_default();
                draw_tower(&clip, xf, tower, sim.theme, owner_skin, &pal, assets, is_selected, in_overdrive, sim.elapsed);
            }
            DepthItem::Farm { farm, is_selected } => {
                let owner_skin = sim.players.get(farm.owner.index()).map(|p| p.skin).unwrap_or_default();
                draw_farm(&clip, xf, farm, sim.theme, owner_skin, assets, is_selected, sim.elapsed);
            }
            DepthItem::Unit { unit } => {
                draw_unit(&clip, xf, unit, sim.theme, &pal, assets);
            }
            DepthItem::Citadel { arena, wx, wy, accent, is_enemy_tint } => {
                let c = xf.world_to_screen(arena, wx, wy);
                let owner_skin = sim.players.get(target.index()).map(|p| p.skin).unwrap_or_default();
                draw_citadel(&clip, c, tile, accent, is_enemy_tint, sim.theme, owner_skin, assets.citadel(sim.theme), ui_time);
            }
            DepthItem::Portal { arena, wx, wy } => {
                draw_spawn_portal(&clip, xf.world_to_screen(arena, wx, wy), tile, assets.portal(sim.theme), sim.theme, sim.elapsed);
            }
            DepthItem::SandboxBlock { .. } => {}
        }
    }

    // Tower level tags + Citadel HP + hovered tower tooltip inside inspector
    for tower in &sim.towers {
        if !(sim.mode.is_shared_board() || tower.owner == target) {
            continue;
        }
        let pos = xf.world_to_screen(slot_arena, tower.x, tower.y);
        clip.circle_filled(
            pos + Vec2::new(tile * 0.25, -tile * 0.30),
            (tile * 0.14).clamp(6.0, 9.0),
            Color32::from_rgba_unmultiplied(10, 20, 34, 225),
        );
        clip.text(
            pos + Vec2::new(tile * 0.25, -tile * 0.30),
            Align2::CENTER_CENTER,
            format!("{}", tower.level),
            FontId::proportional((tile * 0.22).clamp(9.0, 11.5)),
            ACCENT_GOLD,
        );
    }
    if let Some(tp) = sim.players.get(target.index()) {
        let (cx, cy) = match sim.mode {
            GameMode::Triumvirate => tri_citadel_pos(target),
            GameMode::TugOfWar => (
                if target.tug_side() == 0 { 0.65 } else { TUG_COLS as f32 - 0.65 },
                TUG_ROWS as f32 * 0.5,
            ),
            _ => dual_waypoints(sim.layout, target).last().copied().unwrap_or((14.0, 8.0)),
        };
        let c = xf.world_to_screen(slot_arena, cx, cy);
        draw_citadel_hp_bar(&clip, c, tile, ACCENT_GOLD, tp.hp, tp.max_hp, assets.citadel(sim.theme));
    }
    if let Some(hp) = response.hover_pos() {
        if let Some((_, wx, wy)) = xf.screen_to_world(hp) {
            if let Some(t) = sim.towers.iter().find(|t| {
                (sim.mode.is_shared_board() || t.owner == target)
                    && (t.x - wx).hypot(t.y - wy) <= TOWER_RADIUS + 0.18
            }) {
                let t_name = sim.theme.tower_name(t.kind);
                let tip = Rect::from_min_size(hp + Vec2::new(12.0, -28.0), Vec2::new(190.0, 26.0));
                draw_chamfer_panel(&clip, tip, 5.0, BG_INSET, NEUTRAL_BLUE, false);
                clip.text(
                    tip.center(),
                    Align2::CENTER_CENTER,
                    format!("{} · Ур.{} · Киллов: {}", t_name, t.level, t.kills),
                    FontId::proportional(11.0),
                    Color32::WHITE,
                );
            }
        }
    }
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
    // Crisp territory divider (Ally Green half | Neutral Blue axis | Enemy Red half)
    let mid_x = TUG_COLS as f32 * 0.5;
    let p_top = xf.world_to_screen(PlayerId::P1, mid_x, 0.25);
    let p_bot = xf.world_to_screen(PlayerId::P1, mid_x, TUG_ROWS as f32 - 0.25);
    let dir = (p_bot - p_top).normalized();
    let norm = Vec2::new(-dir.y, dir.x);
    let left_offset = if xf.local_player.tug_side() == 0 {
        -norm * 3.0
    } else {
        norm * 3.0
    };
    let right_offset = -left_offset;
    painter.line_segment(
        [p_top, p_bot],
        Stroke::new(2.0_f32, Color32::from_rgba_unmultiplied(NEUTRAL_BLUE.r(), NEUTRAL_BLUE.g(), NEUTRAL_BLUE.b(), 145)),
    );
    painter.line_segment(
        [p_top + left_offset, p_bot + left_offset],
        Stroke::new(1.5_f32, Color32::from_rgba_unmultiplied(ALLY_GREEN.r(), ALLY_GREEN.g(), ALLY_GREEN.b(), 125)),
    );
    painter.line_segment(
        [p_top + right_offset, p_bot + right_offset],
        Stroke::new(1.5_f32, Color32::from_rgba_unmultiplied(ENEMY_RED.r(), ENEMY_RED.g(), ENEMY_RED.b(), 125)),
    );
}

fn draw_tug_roster_sidebar(
    painter: &Painter,
    zone: Rect,
    sim: &SimSnapshot,
    local_player: PlayerId,
) {
    let side_clip = painter.with_clip_rect(zone);
    let pad = 6.0;
    let inner = zone.shrink2(Vec2::new(pad, 6.0));
    let my_side = local_player.tug_side();

    // Header
    let hdr_rect = Rect::from_min_size(inner.min, Vec2::new(inner.width(), 28.0));
    draw_chamfer_panel(
        &side_clip,
        hdr_rect,
        6.0,
        BG_INSET,
        Color32::from_rgba_unmultiplied(NEUTRAL_BLUE.r(), NEUTRAL_BLUE.g(), NEUTRAL_BLUE.b(), 160),
        false,
    );
    draw_icon(
        &side_clip,
        Pos2::new(hdr_rect.left() + 16.0, hdr_rect.center().y),
        14.0,
        UiIcon::Users,
        NEUTRAL_BLUE,
    );
    side_clip.text(
        Pos2::new(hdr_rect.left() + 30.0, hdr_rect.center().y),
        Align2::LEFT_CENTER,
        format!("УЧАСТНИКИ ({})", sim.players.len()),
        FontId::proportional(13.0),
        Color32::WHITE,
    );
    side_clip.text(
        Pos2::new(hdr_rect.right() - 8.0, hdr_rect.center().y),
        Align2::RIGHT_CENTER,
        format!("Волна {}", sim.wave),
        FontId::proportional(11.5),
        NEUTRAL_BLUE,
    );

    // Compact legend: Ally Green | Enemy Red | Info Blue
    let leg_y = hdr_rect.bottom() + 11.0;
    let leg_w = inner.width() / 3.0;
    for (idx, (col, label)) in [
        (ALLY_GREEN, "Союзник"),
        (ENEMY_RED, "Противник"),
        (NEUTRAL_BLUE, "Система"),
    ]
    .into_iter()
    .enumerate()
    {
        let lx = inner.left() + idx as f32 * leg_w + 8.0;
        side_clip.circle_filled(Pos2::new(lx, leg_y), 3.8, col);
        side_clip.text(
            Pos2::new(lx + 8.0, leg_y),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(10.5),
            col,
        );
    }

    let allies: Vec<&crate::model::PlayerState> = sim
        .players
        .iter()
        .filter(|p| p.id.tug_side() == my_side)
        .collect();
    let enemies: Vec<&crate::model::PlayerState> = sim
        .players
        .iter()
        .filter(|p| p.id.tug_side() != my_side)
        .collect();

    let total_players = (allies.len() + enemies.len()).max(1) as f32;
    let mut cur_y = leg_y + 14.0;
    let avail_h = (inner.bottom() - cur_y).max(160.0);
    let group_headers_h = 2.0 * 30.0 + 10.0;
    let row_gap = 4.0;
    let row_h = ((avail_h - group_headers_h - row_gap * total_players) / total_players).clamp(38.0, 62.0);

    for (title, col, list, group_hp_opt) in [
        (
            "ВАША КОМАНДА",
            ALLY_GREEN,
            &allies,
            allies
                .iter()
                .filter(|p| !p.eliminated)
                .map(|p| (p.hp, p.max_hp))
                .max_by_key(|&(hp, _)| hp)
                .or_else(|| allies.first().map(|p| (p.hp, p.max_hp))),
        ),
        (
            "ПРОТИВНИКИ",
            ENEMY_RED,
            &enemies,
            enemies
                .iter()
                .filter(|p| !p.eliminated)
                .map(|p| (p.hp, p.max_hp))
                .max_by_key(|&(hp, _)| hp)
                .or_else(|| enemies.first().map(|p| (p.hp, p.max_hp))),
        ),
    ] {
        let banner_r = Rect::from_min_size(Pos2::new(inner.left(), cur_y), Vec2::new(inner.width(), 26.0));
        side_clip.rect_filled(
            banner_r,
            4.0,
            Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 26),
        );
        side_clip.rect_stroke(
            banner_r,
            4.0,
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 135)),
        );
        side_clip.circle_filled(Pos2::new(banner_r.left() + 10.0, banner_r.center().y), 4.0, col);
        side_clip.text(
            Pos2::new(banner_r.left() + 20.0, banner_r.center().y),
            Align2::LEFT_CENTER,
            title,
            FontId::proportional(11.5),
            col,
        );
        if let Some((hp, max_hp)) = group_hp_opt {
            side_clip.text(
                Pos2::new(banner_r.right() - 8.0, banner_r.center().y),
                Align2::RIGHT_CENTER,
                format!("База {}/{}", format_compact_hp(hp as f32), format_compact_hp(max_hp as f32)),
                FontId::proportional(11.0),
                Color32::from_rgb(228, 238, 248),
            );
        }
        cur_y = banner_r.bottom() + 4.0;

        for p in list {
            if cur_y + row_h > inner.bottom() + 2.0 {
                break;
            }
            let is_me = p.id == local_player;
            let row_r = Rect::from_min_size(Pos2::new(inner.left(), cur_y), Vec2::new(inner.width(), row_h));
            let row_fill = if is_me {
                Color32::from_rgba_unmultiplied(14, 46, 54, 240)
            } else {
                BG_PANEL
            };
            let border_col = if p.eliminated || p.disconnected {
                Color32::from_rgb(88, 98, 114)
            } else if is_me {
                col
            } else {
                Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 120)
            };
            draw_chamfer_panel(&side_clip, row_r, 6.0, row_fill, border_col, is_me);

            // Team accent bar + dot
            side_clip.rect_filled(
                Rect::from_min_size(row_r.min + Vec2::new(2.0, 5.0), Vec2::new(3.5, row_h - 10.0)),
                1.5,
                col,
            );
            let dot_c = Pos2::new(row_r.left() + 14.0, row_r.top() + row_h * 0.34);
            if is_me {
                side_clip.circle_stroke(dot_c, 6.2, Stroke::new(1.3_f32, NEUTRAL_BLUE));
            }
            side_clip.circle_filled(dot_c, 4.2, col);

            // Status / connection tag on top-right
            let (conn_txt, conn_col) = if p.disconnected {
                ("Отключён", ENEMY_RED)
            } else if p.eliminated {
                ("Выбыл", Color32::from_rgb(148, 163, 184))
            } else if p.is_bot {
                ("Бот", NEUTRAL_BLUE)
            } else {
                ("Онлайн", ALLY_GREEN)
            };
            side_clip.text(
                Pos2::new(row_r.right() - 8.0, dot_c.y),
                Align2::RIGHT_CENTER,
                conn_txt,
                FontId::proportional(10.5),
                conn_col,
            );

            // Relation badge + player name
            let role_txt = if is_me {
                "Вы · Союзн."
            } else if p.id.tug_side() == my_side {
                "Союзник"
            } else {
                "Противник"
            };
            let name_clip_r = Rect::from_min_max(
                Pos2::new(row_r.left() + 23.0, row_r.top() + 2.0),
                Pos2::new((row_r.right() - 60.0).max(row_r.left() + 48.0), row_r.top() + row_h * 0.56),
            );
            side_clip.with_clip_rect(name_clip_r).text(
                Pos2::new(name_clip_r.left(), dot_c.y),
                Align2::LEFT_CENTER,
                format!("{}  [{}]", p.name, role_txt),
                FontId::proportional(11.8),
                if p.eliminated {
                    Color32::from_rgb(148, 163, 184)
                } else {
                    Color32::WHITE
                },
            );

            // Bottom stats strip: Sent troops (active on map / total), Kills, Gold
            let active_troops = sim
                .units
                .iter()
                .filter(|u| u.sent_by == Some(p.id))
                .count();
            let stats_y = row_r.top() + row_h * 0.74;
            draw_icon(
                &side_clip,
                Pos2::new(row_r.left() + 14.0, stats_y),
                11.0,
                UiIcon::Shield,
                NEUTRAL_BLUE,
            );
            side_clip.text(
                Pos2::new(row_r.left() + 23.0, stats_y),
                Align2::LEFT_CENTER,
                format!("Войск: {} ({})", p.units_sent, active_troops),
                FontId::proportional(10.6),
                Color32::from_rgb(198, 220, 240),
            );

            let kill_x = row_r.center().x + 12.0;
            draw_icon(&side_clip, Pos2::new(kill_x, stats_y), 12.0, UiIcon::Crosshair, Color32::from_rgb(203, 213, 225));
            side_clip.text(
                Pos2::new(kill_x + 9.0, stats_y),
                Align2::LEFT_CENTER,
                format!("{}", p.enemies_killed),
                FontId::proportional(10.6),
                Color32::from_rgb(226, 232, 240),
            );

            side_clip.text(
                Pos2::new(row_r.right() - 8.0, stats_y),
                Align2::RIGHT_CENTER,
                format!("{} зол.", format_gold_i64(p.gold)),
                FontId::proportional(11.0),
                ACCENT_GOLD,
            );

            cur_y = row_r.bottom() + row_gap;
        }
        cur_y += 5.0;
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
    let high_detail = xf.arena_tile(arena) >= 14.0;
    draw_platform_surface(
        painter,
        xf,
        arena,
        width,
        height,
        sim.mode,
        sim.layout,
        sim.players.len(),
        sim.theme,
        sim.biome,
        sim.elapsed,
        assets,
        pal,
        high_detail,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_platform_surface(
    painter: &Painter,
    xf: ArenaTransform,
    arena: PlayerId,
    width: i32,
    height: i32,
    mode: GameMode,
    layout: MapLayout,
    player_count: usize,
    theme: VisualTheme,
    biome: BiomeKind,
    elapsed: f32,
    assets: &GameAssets,
    pal: &ThemePalette,
    high_detail: bool,
) {
    let tile = xf.arena_tile(arena);
    let corners = xf.corners(arena, width as f32, height as f32);
    let drop = Vec2::new(0.0, tile * 0.90);

    // Plateau drop shadow or ocean shore foam onto surrounding biome valley
    if biome == BiomeKind::Islands {
        let wave_pulse = 1.0 + 0.04 * (elapsed * 2.2).sin();
        painter.add(Shape::convex_polygon(
            corners.map(|point| point + drop * (1.28 * wave_pulse)).to_vec(),
            Color32::from_rgba_unmultiplied(56, 212, 232, 36),
            Stroke::new(2.2_f32, Color32::from_rgba_unmultiplied(165, 243, 252, 130)),
        ));
    } else {
        painter.add(Shape::convex_polygon(
            corners.map(|point| point + drop * 1.28).to_vec(),
            Color32::from_rgba_unmultiplied(2, 6, 14, 150),
            Stroke::NONE,
        ));
    }

    // Two visible cliff / bulkhead faces extruded downward using epoch + biome cliff tint
    let (cr, cg, cb) = biome.cliff_tint();
    for (idx, (a, b, top_shade, bot_shade)) in [
        (corners[1], corners[2], 210_u8, 106_u8),
        (corners[2], corners[3], 175_u8, 86_u8),
    ]
    .into_iter()
    .enumerate()
    {
        let mut cliff_mesh = Mesh::with_texture(assets.cliff_tex(theme).id());
        let u_span = ((b - a).length() / (tile * 2.4).max(1.0)).max(1.0);
        let top_col = Color32::from_rgb(
            ((cr as u16 * top_shade as u16) / 210).min(255) as u8,
            ((cg as u16 * top_shade as u16) / 210).min(255) as u8,
            ((cb as u16 * top_shade as u16) / 210).min(255) as u8,
        );
        let bot_col = Color32::from_rgb(
            ((cr as u16 * bot_shade as u16) / 210).min(255) as u8,
            ((cg as u16 * bot_shade as u16) / 210).min(255) as u8,
            ((cb as u16 * bot_shade as u16) / 210).min(255) as u8,
        );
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
        let seam_col = match theme {
            VisualTheme::SciFi => Color32::from_rgba_unmultiplied(56, 189, 248, 145),
            VisualTheme::Military => Color32::from_rgba_unmultiplied(28, 30, 26, 200),
            VisualTheme::Fantasy => Color32::from_rgba_unmultiplied(15, 22, 32, 160),
        };
        painter.add(Shape::closed_line(
            vec![a, b, b + drop, a + drop],
            Stroke::new(1.1_f32, seam_col),
        ));
    }

    // Diamond playable ground surface using epoch terrain texture & selected Biome tint
    let theme_tint = biome.ground_tint(theme);
    let mut grass_mesh = Mesh::with_texture(assets.terrain_tex(theme).id());
    if high_detail {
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

    // Biome surface wash so snow, sand, asphalt, granite, and coastal grass stay unmistakable over base textures
    let surface_wash = match biome {
        BiomeKind::Snow => Some(Color32::from_rgba_unmultiplied(226, 242, 255, 178)),
        BiomeKind::Desert => Some(Color32::from_rgba_unmultiplied(224, 184, 114, 162)),
        BiomeKind::Mountains => Some(Color32::from_rgba_unmultiplied(128, 138, 152, 142)),
        BiomeKind::Industrial => Some(Color32::from_rgba_unmultiplied(104, 110, 102, 128)),
        BiomeKind::RuinedCity => Some(Color32::from_rgba_unmultiplied(98, 92, 88, 132)),
        BiomeKind::Metropolis => Some(Color32::from_rgba_unmultiplied(22, 42, 78, 144)),
        BiomeKind::Islands => Some(Color32::from_rgba_unmultiplied(68, 166, 118, 96)),
        BiomeKind::Plains => Some(Color32::from_rgba_unmultiplied(124, 174, 84, 72)),
        BiomeKind::Forest => None,
    };
    if let Some(wash_col) = surface_wash {
        painter.add(Shape::convex_polygon(corners.to_vec(), wash_col, Stroke::NONE));
    }
    if biome == BiomeKind::Islands {
        painter.add(Shape::closed_line(
            corners.to_vec(),
            Stroke::new(3.0_f32, Color32::from_rgba_unmultiplied(238, 206, 142, 185)),
        ));
    }

    // Terrain details inside clipped diamond (preserve parent main/minimap clip rect!)
    if high_detail {
        let clipped = painter.with_clip_rect(Rect::from_points(&corners).intersect(painter.clip_rect()));
        draw_continuous_terrain(
            &clipped,
            xf,
            mode,
            layout,
            player_count,
            arena,
            width as f32,
            height as f32,
            theme,
            biome,
            pal,
            elapsed,
        );
    }

    // Soft organic terrain berm along back edges & dark cliff overhang along front
    painter.line_segment(
        [corners[3], corners[0]],
        Stroke::new(2.2_f32, Color32::from_rgba_unmultiplied(24, 52, 42, 130)),
    );
    painter.line_segment(
        [corners[0], corners[1]],
        Stroke::new(2.2_f32, Color32::from_rgba_unmultiplied(24, 52, 42, 130)),
    );
    painter.line_segment(
        [corners[1], corners[2]],
        Stroke::new(2.2_f32, Color32::from_rgba_unmultiplied(28, 42, 36, 225)),
    );
    painter.line_segment(
        [corners[2], corners[3]],
        Stroke::new(2.2_f32, Color32::from_rgba_unmultiplied(28, 42, 36, 225)),
    );
}

/// Renders a live miniature 2.5D isometric screenshot of the chosen Mode / Layout / Biome / Epoch
/// directly inside any UI preview box (SoloSetup, HostLobby, GuestLobby) using the exact in-game renderer.
#[allow(clippy::too_many_arguments)]
pub fn draw_map_preview(
    painter: &Painter,
    rect: Rect,
    mode: GameMode,
    theme: VisualTheme,
    layout: MapLayout,
    biome: BiomeKind,
    player_count: usize,
    assets: &GameAssets,
    ui_time: f32,
) {
    let p_count = player_count.clamp(2, 10);
    let (bw, bh) = match mode {
        GameMode::TugOfWar => (TUG_COLS, TUG_ROWS),
        GameMode::CoopVsAi => coop_dimensions(p_count),
        GameMode::Triumvirate => (TRI_COLS, TRI_ROWS),
        _ => (DUAL_COLS, DUAL_ROWS),
    };
    let fit_rect = rect.shrink2(Vec2::new(rect.width() * 0.08, rect.height() * 0.14));
    let (origin, tile) = ArenaTransform::fit(fit_rect, Vec2::new(bw as f32, bh as f32));
    let mut arenas = [None; MAX_PLAYERS];
    arenas[PlayerId::P1.index()] = Some((origin, tile, true));
    let xf = ArenaTransform {
        mode,
        layout,
        player_count: p_count,
        local_player: PlayerId::P1,
        sandbox_dims: (bw as usize, bh as usize),
        arenas,
        left_grid_zone: None,
        right_main_zone: Some(rect),
        tug_origin: origin,
        tug_tile: tile,
    };
    let pal = theme.palette();
    let clip = painter.with_clip_rect(rect.shrink(1.0));

    // 1. Real biome sky/valley isometric backdrop + plateau surface
    draw_green_valley_backdrop(&clip, rect, xf, theme, biome, ui_time, assets);
    draw_platform_surface(
        &clip,
        xf,
        PlayerId::P1,
        bw,
        bh,
        mode,
        layout,
        p_count,
        theme,
        biome,
        ui_time,
        assets,
        &pal,
        true,
    );

    // 2. Real textured roads + portals + citadels matching game mode
    let mut items: Vec<(f32, DepthItem<'static>)> = Vec::new();
    collect_border_props(layout, theme, biome, PlayerId::P1, bw as f32, bh as f32, &mut items);

    if mode == GameMode::TugOfWar {
        for lane in 0..=1 {
            let route = tug_waypoints(lane, PlayerId::P2);
            draw_road_polyline(&clip, xf, PlayerId::P1, &route, theme, assets, &pal, ui_time);
        }
        let mid_x = TUG_COLS as f32 * 0.5;
        let p_top = xf.world_to_screen(PlayerId::P1, mid_x, 0.25);
        let p_bot = xf.world_to_screen(PlayerId::P1, mid_x, TUG_ROWS as f32 - 0.25);
        clip.line_segment(
            [p_top, p_bot],
            Stroke::new(1.5_f32, Color32::from_rgba_unmultiplied(NEUTRAL_BLUE.r(), NEUTRAL_BLUE.g(), NEUTRAL_BLUE.b(), 155)),
        );
        for (x, accent, is_enemy_tint) in [(1.4, ALLY_GREEN, false), (TUG_COLS as f32 - 1.4, ENEMY_RED, true)] {
            let cy = TUG_ROWS as f32 * 0.5;
            items.push((
                x + cy,
                DepthItem::Citadel {
                    arena: PlayerId::P1,
                    wx: x,
                    wy: cy,
                    accent,
                    is_enemy_tint,
                },
            ));
        }
    } else if mode == GameMode::CoopVsAi {
        let lanes = coop_lane_count(p_count);
        for lane in 0..lanes {
            let route = coop_waypoints(p_count, lane);
            draw_road_polyline(&clip, xf, PlayerId::P1, &route, theme, assets, &pal, ui_time);
            if let Some(&(px, py)) = route.first() {
                items.push((px + py, DepthItem::Portal { arena: PlayerId::P1, wx: px, wy: py }));
            }
        }
        let (cx, cy) = coop_citadel_pos(p_count);
        items.push((
            cx + cy,
            DepthItem::Citadel {
                arena: PlayerId::P1,
                wx: cx,
                wy: cy,
                accent: ALLY_GREEN,
                is_enemy_tint: false,
            },
        ));
    } else if mode == GameMode::Triumvirate {
        for route in tri_all_roads() {
            draw_road_polyline(&clip, xf, PlayerId::P1, &route, theme, assets, &pal, ui_time);
        }
        draw_tri_frontline_borders(&clip, xf, ui_time);
        items.push((
            TRI_NEXUS.0 + TRI_NEXUS.1,
            DepthItem::Portal {
                arena: PlayerId::P1,
                wx: TRI_NEXUS.0,
                wy: TRI_NEXUS.1,
            },
        ));
        for (idx, pid) in [PlayerId::P1, PlayerId::P2, PlayerId::P3].into_iter().enumerate() {
            let (cx, cy) = tri_citadel_pos(pid);
            items.push((
                cx + cy,
                DepthItem::Citadel {
                    arena: PlayerId::P1,
                    wx: cx,
                    wy: cy,
                    accent: if idx == 0 { ALLY_GREEN } else { pid.color() },
                    is_enemy_tint: idx != 0,
                },
            ));
        }
    } else {
        let route = dual_waypoints(layout, PlayerId::P1);
        draw_road_polyline(&clip, xf, PlayerId::P1, &route, theme, assets, &pal, ui_time);
        if let Some(&(px, py)) = route.first() {
            items.push((px + py, DepthItem::Portal { arena: PlayerId::P1, wx: px, wy: py }));
        }
        if let Some(&(cx, cy)) = route.last() {
            items.push((
                cx + cy,
                DepthItem::Citadel {
                    arena: PlayerId::P1,
                    wx: cx,
                    wy: cy,
                    accent: pal.p1_accent,
                    is_enemy_tint: false,
                },
            ));
        }
    }

    items.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (_, item) in items {
        match item {
            DepthItem::Prop { arena, wx, wy, kind_idx, scale, flip } => {
                draw_prop_pine(&clip, xf, arena, wx, wy, kind_idx, scale, flip, theme, assets);
            }
            DepthItem::ArchBuilding { arena, wx, wy, kind, scale, flip } => {
                draw_arch_building(&clip, xf, arena, wx, wy, kind, scale, flip, theme, biome, ui_time);
            }
            DepthItem::Portal { arena, wx, wy } => {
                draw_spawn_portal(&clip, xf.world_to_screen(arena, wx, wy), tile, assets.portal(theme), theme, ui_time);
            }
            DepthItem::Citadel { arena, wx, wy, accent, is_enemy_tint } => {
                draw_citadel(
                    &clip,
                    xf.world_to_screen(arena, wx, wy),
                    tile,
                    accent,
                    is_enemy_tint,
                    theme,
                    SkinId::default(),
                    assets.citadel(theme),
                    ui_time,
                );
            }
            _ => {}
        }
    }
    painter.rect_stroke(rect, 3.0, Stroke::new(1.4_f32, pal.p1_accent));
}

fn draw_continuous_terrain(
    painter: &Painter,
    xf: ArenaTransform,
    mode: GameMode,
    layout: MapLayout,
    player_count: usize,
    arena: PlayerId,
    width_units: f32,
    height_units: f32,
    theme: VisualTheme,
    biome: BiomeKind,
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

        if dist_to_roads_with_players(mode, layout, player_count, arena, wx, wy) < ROAD_CLEARANCE + 0.12 {
            continue;
        }
        if mode == GameMode::TugOfWar && !(1.2..=(TUG_COLS as f32 - 1.2)).contains(&wx) {
            continue;
        }

        let prop_kind = i % 7;
        match biome {
            BiomeKind::Snow if prop_kind == 1 || prop_kind == 4 => {
                painter.add(Shape::convex_polygon(
                    ArenaTransform::ground_disk(pos, tile * 0.24),
                    Color32::from_rgba_unmultiplied(238, 248, 255, 78),
                    Stroke::new(0.8_f32, Color32::from_rgba_unmultiplied(186, 230, 253, 85)),
                ));
            }
            BiomeKind::Desert if prop_kind == 1 || prop_kind == 4 => {
                painter.line_segment(
                    [pos - Vec2::new(tile * 0.28, -tile * 0.06), pos + Vec2::new(tile * 0.28, tile * 0.06)],
                    Stroke::new(1.4_f32, Color32::from_rgba_unmultiplied(253, 224, 138, 72)),
                );
            }
            BiomeKind::Islands if prop_kind == 2 => {
                painter.add(Shape::convex_polygon(
                    ArenaTransform::ground_disk(pos, tile * 0.20),
                    Color32::from_rgba_unmultiplied(56, 189, 248, 52),
                    Stroke::new(0.9_f32, Color32::from_rgba_unmultiplied(165, 243, 252, 90)),
                ));
            }
            BiomeKind::Industrial | BiomeKind::RuinedCity if prop_kind == 2 || prop_kind == 5 => {
                let s = tile * 0.16;
                let col = if biome == BiomeKind::Industrial {
                    Color32::from_rgba_unmultiplied(250, 204, 21, 56)
                } else {
                    Color32::from_rgba_unmultiplied(24, 22, 20, 95)
                };
                painter.line_segment([pos - Vec2::new(s, 0.0), pos + Vec2::new(s, s * 0.45)], Stroke::new(1.3_f32, col));
            }
            BiomeKind::Plains | BiomeKind::Forest if prop_kind == 2 => {
                painter.circle_filled(pos, (tile * 0.035).max(1.1), Color32::from_rgb(250, 204, 21));
                painter.circle_filled(pos + Vec2::new(tile * 0.08, tile * 0.05), (tile * 0.028).max(1.0), Color32::from_rgb(165, 243, 252));
            }
            BiomeKind::Metropolis => {}
            _ => {}
        }

        if (theme == VisualTheme::SciFi || biome == BiomeKind::Metropolis) && (prop_kind == 1 || prop_kind == 4) {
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

    // Clean rounded outer embankment + crisp theme edge border (no ugly crossing corner lines!)
    let border_col = match theme {
        VisualTheme::SciFi => Color32::from_rgba_unmultiplied(56, 189, 248, 145),
        VisualTheme::Fantasy => Color32::from_rgba_unmultiplied(126, 102, 74, 185),
        VisualTheme::Military => Color32::from_rgba_unmultiplied(212, 168, 48, 140),
    };
    painter.add(Shape::line(
        pts.clone(),
        Stroke::new(tile * 1.02, Color32::from_rgba_unmultiplied(12, 22, 20, 175)),
    ));
    if tile >= 4.0 {
        painter.add(Shape::line(
            pts.clone(),
            Stroke::new(tile * 0.90, border_col),
        ));
    }

    // Textured road surface per segment using epoch texture
    let tint = match theme {
        VisualTheme::SciFi => Color32::from_rgb(235, 245, 255),
        VisualTheme::Fantasy => Color32::from_rgb(218, 202, 178),
        VisualTheme::Military => Color32::from_rgb(228, 232, 226),
    };
    let mut road_mesh = Mesh::with_texture(assets.road_tex(theme).id());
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

    // Upgraded animated glowing blue holographic route-direction guide (Portal -> Citadel)
    let _ = pal;
    if tile >= 4.0 {
        let pulse_rail = 0.78 + 0.22 * (elapsed * 2.8).sin();
        painter.add(Shape::line(
            pts.clone(),
            Stroke::new(
                (tile * 0.14).clamp(1.2, 6.2),
                Color32::from_rgba_unmultiplied(38, 178, 255, (42.0 * pulse_rail) as u8),
            ),
        ));
        painter.add(Shape::line(
            pts.clone(),
            Stroke::new(
                (tile * 0.036).clamp(0.7, 1.8),
                Color32::from_rgba_unmultiplied(125, 224, 255, (115.0 * pulse_rail) as u8),
            ),
        ));
    }

    let phase = (elapsed * 1.45) % 1.0;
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
        let spacing = if tile >= 18.0 { 1.15 } else { 1.55 };
        let steps = (len / spacing).floor() as i32;
        for s in 0..=steps {
            let t = ((s as f32 + phase) / (steps as f32 + 1.0)).clamp(0.05, 0.95);
            let p = xf.world_to_screen(arena, w[0].0 + dx * t, w[0].1 + dy * t);
            // Smooth wave-pulse traveling along the arrow sequence
            let wave = 0.62 + 0.38 * ((elapsed * 4.5 - (s as f32 + seg_idx as f32 * 2.0) * 0.85).sin());
            let tip = p + dir * (tile * 0.16);
            let wing_l = p - dir * (tile * 0.06) + perp * (tile * 0.145);
            let wing_r = p - dir * (tile * 0.06) - perp * (tile * 0.145);
            let notch = p + dir * (tile * 0.015);

            // Soft glowing cyan outer halo behind each chevron
            if tile >= 16.0 {
                let halo_tip = p + dir * (tile * 0.20);
                let halo_l = p - dir * (tile * 0.09) + perp * (tile * 0.185);
                let halo_r = p - dir * (tile * 0.09) - perp * (tile * 0.185);
                painter.add(Shape::convex_polygon(
                    vec![halo_tip, halo_l, p - dir * (tile * 0.03), halo_r],
                    Color32::from_rgba_unmultiplied(14, 165, 255, (72.0 * wave) as u8),
                    Stroke::NONE,
                ));
            }
            // Filled glowing azure-cyan arrowhead chevron (split into two convex triangles for clean V-notch)
            let fill_col = Color32::from_rgba_unmultiplied(56, 206, 255, (195.0 * wave) as u8);
            painter.add(Shape::convex_polygon(vec![tip, wing_l, notch], fill_col, Stroke::NONE));
            painter.add(Shape::convex_polygon(vec![tip, notch, wing_r], fill_col, Stroke::NONE));

            // Bright ice-white leading highlight edges
            let edge_w = (tile * 0.036).clamp(1.0, 1.9);
            let hi_col = Color32::from_rgba_unmultiplied(214, 246, 255, (235.0 * wave) as u8);
            painter.line_segment([wing_l, tip], Stroke::new(edge_w, hi_col));
            painter.line_segment([wing_r, tip], Stroke::new(edge_w, hi_col));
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
    theme: VisualTheme,
    assets: &GameAssets,
) {
    let tile = xf.arena_tile(arena);
    let center = xf.world_to_screen(arena, wx, wy);
    painter.add(Shape::convex_polygon(
        ArenaTransform::ground_disk(center + Vec2::new(tile * 0.08, tile * 0.10), tile * 0.36 * scale),
        Color32::from_rgba_unmultiplied(0, 0, 0, 90),
        Stroke::NONE,
    ));
    let prop_set = assets.props_for(theme);
    let tex = &prop_set[kind_idx % prop_set.len()];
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

/// Shared shaded isometric 3D box prism helper anchored at `center` (base corners projected via ArenaTransform).
fn draw_iso_prism(
    painter: &Painter,
    center: Pos2,
    tile: f32,
    hw: f32,
    hd: f32,
    height_px: f32,
    top_col: Color32,
    left_col: Color32,
    right_col: Color32,
    edge_col: Color32,
) {
    let p_n = center + ArenaTransform::project(Vec2::new(-hw, -hd)) * tile;
    let p_e = center + ArenaTransform::project(Vec2::new(hw, -hd)) * tile;
    let p_s = center + ArenaTransform::project(Vec2::new(hw, hd)) * tile;
    let p_w = center + ArenaTransform::project(Vec2::new(-hw, hd)) * tile;
    let up = Vec2::new(0.0, -height_px);
    let t_n = p_n + up;
    let t_e = p_e + up;
    let t_s = p_s + up;
    let t_w = p_w + up;

    // Left visible front face (w -> s), Right visible front face (s -> e), Top roof face
    let stroke = Stroke::new((tile * 0.028).clamp(0.7, 1.4), edge_col);
    painter.add(Shape::convex_polygon(vec![p_w, p_s, t_s, t_w], left_col, stroke));
    painter.add(Shape::convex_polygon(vec![p_s, p_e, t_e, t_s], right_col, stroke));
    painter.add(Shape::convex_polygon(vec![t_n, t_e, t_s, t_w], top_col, stroke));
}

#[allow(clippy::too_many_arguments)]
fn draw_arch_building(
    painter: &Painter,
    xf: ArenaTransform,
    arena: PlayerId,
    wx: f32,
    wy: f32,
    kind: ArchKind,
    scale: f32,
    flip: bool,
    theme: VisualTheme,
    biome: BiomeKind,
    elapsed: f32,
) {
    let tile = xf.arena_tile(arena);
    if tile < 11.0 {
        return;
    }
    let center = xf.world_to_screen(arena, wx, wy);
    let s = scale;
    let snow_cap = biome == BiomeKind::Snow;

    // Soft contact ground shadow
    painter.add(Shape::convex_polygon(
        ArenaTransform::ground_disk(center + Vec2::new(tile * 0.08, tile * 0.12), tile * 0.56 * s),
        Color32::from_rgba_unmultiplied(0, 0, 0, 88),
        Stroke::NONE,
    ));

    let (base_l, base_r, roof_base, trim) = match theme {
        VisualTheme::Fantasy => (
            Color32::from_rgb(138, 130, 118),
            Color32::from_rgb(104, 96, 86),
            if snow_cap { Color32::from_rgb(232, 242, 252) } else { Color32::from_rgb(166, 74, 58) },
            Color32::from_rgb(66, 56, 48),
        ),
        VisualTheme::Military => (
            Color32::from_rgb(112, 118, 110),
            Color32::from_rgb(84, 90, 84),
            if snow_cap { Color32::from_rgb(224, 236, 248) } else { Color32::from_rgb(134, 140, 132) },
            Color32::from_rgb(38, 44, 42),
        ),
        VisualTheme::SciFi => (
            Color32::from_rgb(42, 58, 86),
            Color32::from_rgb(28, 40, 64),
            if snow_cap { Color32::from_rgb(212, 232, 252) } else { Color32::from_rgb(66, 94, 136) },
            Color32::from_rgb(56, 206, 255),
        ),
    };

    match kind {
        ArchKind::House => {
            let wall_h = tile * 0.34 * s;
            draw_iso_prism(painter, center, tile, 0.38 * s, 0.32 * s, wall_h, roof_base, base_l, base_r, trim);
            let roof_peak = center + Vec2::new(0.0, -(wall_h + tile * 0.24 * s));
            let t_w = center + ArenaTransform::project(Vec2::new(-0.38 * s, 0.32 * s)) * tile + Vec2::new(0.0, -wall_h);
            let t_s = center + ArenaTransform::project(Vec2::new(0.38 * s, 0.32 * s)) * tile + Vec2::new(0.0, -wall_h);
            let t_e = center + ArenaTransform::project(Vec2::new(0.38 * s, -0.32 * s)) * tile + Vec2::new(0.0, -wall_h);
            let gable_stroke = Stroke::new((tile * 0.025).clamp(0.7, 1.3), trim);
            painter.add(Shape::convex_polygon(vec![t_w, t_s, roof_peak], roof_base, gable_stroke));
            painter.add(Shape::convex_polygon(vec![t_s, t_e, roof_peak], roof_base.gamma_multiply(0.84), gable_stroke));
            let win_col = if theme == VisualTheme::SciFi { Color32::from_rgb(125, 211, 252) } else { Color32::from_rgb(253, 224, 128) };
            for wx_off in [-0.14, 0.14] {
                painter.rect_filled(Rect::from_center_size(center + Vec2::new(wx_off * tile * s, -tile * 0.12 * s), Vec2::splat(tile * 0.075 * s)), 1.0, win_col);
            }
        }
        ArchKind::Skyscraper => {
            let h1 = tile * (1.28 + if flip { 0.35 } else { 0.0 }) * s;
            draw_iso_prism(painter, center, tile, 0.42 * s, 0.42 * s, h1, roof_base, base_l, base_r, trim);
            draw_iso_prism(painter, center - Vec2::new(0.0, h1), tile, 0.26 * s, 0.26 * s, tile * 0.34 * s, roof_base, base_l, base_r, trim);
            let spire_top = center - Vec2::new(0.0, h1 + tile * 0.62 * s);
            painter.line_segment([center - Vec2::new(0.0, h1 + tile * 0.32 * s), spire_top], Stroke::new(1.5_f32, trim));
            painter.circle_filled(spire_top, (tile * 0.036 * s).max(1.2), trim);
            let strip_col = if theme == VisualTheme::SciFi {
                Color32::from_rgba_unmultiplied(56, 206, 255, 195)
            } else {
                Color32::from_rgba_unmultiplied(253, 224, 148, 175)
            };
            for row in 1..=5 {
                let wy_row = center.y - h1 * (row as f32 * 0.165);
                painter.line_segment(
                    [Pos2::new(center.x - tile * 0.26 * s, wy_row - tile * 0.03 * s), Pos2::new(center.x - tile * 0.04 * s, wy_row + tile * 0.08 * s)],
                    Stroke::new((tile * 0.038).max(1.2), strip_col),
                );
                painter.line_segment(
                    [Pos2::new(center.x + tile * 0.04 * s, wy_row + tile * 0.08 * s), Pos2::new(center.x + tile * 0.26 * s, wy_row - tile * 0.03 * s)],
                    Stroke::new((tile * 0.035).max(1.1), strip_col.gamma_multiply(0.8)),
                );
            }
        }
        ArchKind::Factory => {
            draw_iso_prism(painter, center, tile, 0.48 * s, 0.38 * s, tile * 0.46 * s, roof_base, base_l, base_r, trim);
            draw_iso_prism(painter, center + Vec2::new(0.0, -tile * 0.46 * s), tile, 0.36 * s, 0.16 * s, tile * 0.14 * s, roof_base.gamma_multiply(0.9), base_l, base_r, trim);
            let stack_c = center - Vec2::new(tile * 0.18 * s, tile * 0.42 * s);
            draw_iso_prism(painter, stack_c, tile, 0.10 * s, 0.10 * s, tile * 0.58 * s, Color32::from_rgb(76, 78, 82), Color32::from_rgb(94, 96, 100), Color32::from_rgb(62, 64, 68), trim);
            let stack_b = center + Vec2::new(tile * 0.14 * s, -tile * 0.44 * s);
            draw_iso_prism(painter, stack_b, tile, 0.08 * s, 0.08 * s, tile * 0.42 * s, Color32::from_rgb(72, 74, 78), Color32::from_rgb(90, 92, 96), Color32::from_rgb(58, 60, 64), trim);
            let puff = (elapsed * 1.4 + wx) % 1.0;
            painter.circle_filled(
                stack_c - Vec2::new(-puff * tile * 0.22, tile * (0.64 + puff * 0.45) * s),
                tile * (0.08 + puff * 0.08) * s,
                Color32::from_rgba_unmultiplied(203, 213, 225, ((1.0 - puff) * 110.0) as u8),
            );
        }
        ArchKind::Warehouse => {
            draw_iso_prism(painter, center, tile, 0.52 * s, 0.34 * s, tile * 0.34 * s, roof_base, base_l, base_r, trim);
            painter.line_segment(
                [center - Vec2::new(tile * 0.16 * s, tile * 0.28 * s), center + Vec2::new(tile * 0.18 * s, -tile * 0.12 * s)],
                Stroke::new((tile * 0.04).max(1.2), trim),
            );
        }
        ArchKind::Watchtower => {
            let h = tile * 0.92 * s;
            draw_iso_prism(painter, center, tile, 0.22 * s, 0.22 * s, h, roof_base, base_l, base_r, trim);
            draw_iso_prism(painter, center - Vec2::new(0.0, h), tile, 0.30 * s, 0.30 * s, tile * 0.20 * s, roof_base, base_l, base_r, trim);
            let beacon_pos = center - Vec2::new(0.0, h + tile * 0.24 * s);
            let b_pulse = 0.65 + 0.35 * (elapsed * 4.5 + wy).sin();
            let beacon_col = if theme == VisualTheme::SciFi { Color32::from_rgb(56, 206, 255) } else { Color32::from_rgb(251, 146, 60) };
            painter.circle_filled(beacon_pos, tile * 0.07 * b_pulse * s, beacon_col);
        }
        ArchKind::Ruins => {
            let col_a = Color32::from_rgb(122, 118, 114);
            let col_b = Color32::from_rgb(86, 82, 78);
            draw_iso_prism(painter, center - Vec2::new(tile * 0.18 * s, 0.0), tile, 0.16 * s, 0.16 * s, tile * 0.64 * s, col_a, col_a, col_b, trim);
            draw_iso_prism(painter, center + Vec2::new(tile * 0.20 * s, tile * 0.05 * s), tile, 0.22 * s, 0.18 * s, tile * 0.26 * s, col_a, col_a, col_b, trim);
            // Jagged broken masonry silhouette slab
            let j0 = center + Vec2::new(-tile * 0.28 * s, -tile * 0.12 * s);
            let j1 = center + Vec2::new(-tile * 0.04 * s, -tile * 0.56 * s);
            let j2 = center + Vec2::new(tile * 0.08 * s, -tile * 0.22 * s);
            painter.add(Shape::convex_polygon(vec![j0, j1, j2], col_b, Stroke::new(1.0_f32, trim)));
        }
        ArchKind::Bridge => {
            let deck_col = if theme == VisualTheme::Fantasy {
                Color32::from_rgb(142, 102, 66)
            } else if theme == VisualTheme::SciFi {
                Color32::from_rgb(48, 72, 104)
            } else {
                Color32::from_rgb(108, 112, 106)
            };
            let rail_col = if theme == VisualTheme::SciFi { Color32::from_rgb(56, 206, 255) } else { Color32::from_rgb(192, 178, 148) };
            let (bw_u, bh_u) = if flip { (0.36 * s, 0.95 * s) } else { (0.95 * s, 0.36 * s) };
            // Support piers underneath deck
            for side in [-0.45_f32, 0.45_f32] {
                let off = if flip { Vec2::new(0.0, side * tile * 0.48 * s) } else { Vec2::new(side * tile * 0.48 * s, 0.0) };
                draw_iso_prism(painter, center + off + Vec2::new(0.0, tile * 0.22 * s), tile, 0.12 * s, 0.12 * s, tile * 0.24 * s, deck_col, base_r, base_l, trim);
            }
            draw_iso_prism(painter, center, tile, bw_u, bh_u, tile * 0.16 * s, deck_col, base_r, base_l, rail_col);
        }
    }
}

fn draw_spawn_portal(
    painter: &Painter,
    center: Pos2,
    tile: f32,
    tex: &TextureHandle,
    theme: VisualTheme,
    elapsed: f32,
) {
    let pulse = 0.78 + 0.22 * (elapsed * 3.8).sin();
    let threat_col = match theme {
        VisualTheme::SciFi => Color32::from_rgb(251, 146, 60),
        VisualTheme::Fantasy => Color32::from_rgb(244, 63, 94),
        VisualTheme::Military => Color32::from_rgb(245, 158, 11),
    };

    // Ground contact shadow + animated pulsing enemy-spawn warning ring
    painter.add(Shape::convex_polygon(
        ArenaTransform::ground_disk(center + Vec2::new(tile * 0.08, tile * 0.10), tile * 0.74),
        Color32::from_rgba_unmultiplied(0, 0, 0, 108),
        Stroke::NONE,
    ));
    painter.add(Shape::convex_polygon(
        ArenaTransform::ground_disk(center, tile * (0.76 + 0.07 * pulse)),
        Color32::from_rgba_unmultiplied(threat_col.r(), threat_col.g(), threat_col.b(), (42.0 * pulse) as u8),
        Stroke::new(
            (tile * 0.045).clamp(1.1, 2.2),
            Color32::from_rgba_unmultiplied(threat_col.r(), threat_col.g(), threat_col.b(), 195),
        ),
    ));

    // AAA 3D Blender Enemy Spawn Portal sprite anchored accurately to ground center
    let w = tile * PORTAL_SHEET_SCALE;
    let rect = Rect::from_min_size(
        Pos2::new(center.x - w * 0.5, center.y - w * PORTAL_ANCHOR_Y),
        Vec2::splat(w),
    );
    painter.image(tex.id(), rect, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);

    // Live animated swirling vortex sparks & glowing shimmer right inside the gate opening
    let vortex_c = Pos2::new(center.x, center.y - w * 0.24);
    painter.circle_filled(
        vortex_c,
        w * (0.13 + 0.025 * pulse),
        Color32::from_rgba_unmultiplied(255, 196, 92, (62.0 * pulse) as u8),
    );
    if tile >= 16.0 {
        for k in 0..4 {
            let ang = elapsed * 2.9 + k as f32 * (std::f32::consts::TAU / 4.0);
            let r_orb = w * (0.14 + 0.03 * (elapsed * 3.1 + k as f32).sin());
            let sp = vortex_c + Vec2::new(ang.cos() * r_orb * 0.85, ang.sin() * r_orb * 0.65);
            painter.circle_filled(
                sp,
                (tile * 0.055).clamp(1.3, 2.8),
                Color32::from_rgba_unmultiplied(254, 240, 138, 220),
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_citadel(
    painter: &Painter,
    center: Pos2,
    tile: f32,
    accent: Color32,
    is_enemy_tint: bool,
    theme: VisualTheme,
    skin: SkinId,
    tex: &TextureHandle,
    elapsed: f32,
) {
    let style = skin_visual_style(theme, skin);
    let ring_col = style.map(|s| s.metal_rim).unwrap_or(accent);
    // Ground contact shadow + pulsing defensive energy perimeter ring
    painter.add(Shape::convex_polygon(
        ArenaTransform::ground_disk(center + Vec2::new(tile * 0.12, tile * 0.16), tile * 1.06),
        Color32::from_rgba_unmultiplied(0, 0, 0, 120),
        Stroke::NONE,
    ));
    let pulse = 0.68 + 0.32 * (elapsed * 3.0).sin();
    painter.add(Shape::convex_polygon(
        ArenaTransform::ground_disk(center, tile * 1.14),
        Color32::from_rgba_unmultiplied(ring_col.r(), ring_col.g(), ring_col.b(), (46.0 * pulse) as u8),
        Stroke::new((tile * 0.048).clamp(1.2, 2.4), ring_col),
    ));
    if let Some(ss) = style {
        painter.add(Shape::convex_polygon(
            ArenaTransform::ground_disk(center, tile * 1.28),
            Color32::from_rgba_unmultiplied(ss.core_glow.r(), ss.core_glow.g(), ss.core_glow.b(), 36),
            Stroke::new((tile * 0.044).clamp(1.4, 2.4), ss.metal_rim),
        ));
    }

    // Monumental AAA 3D Blender Citadel anchored precisely on ground center
    let w = tile * CITADEL_SHEET_SCALE;
    let rect = Rect::from_min_size(
        Pos2::new(center.x - w * 0.5, center.y - w * CITADEL_ANCHOR_Y),
        Vec2::splat(w),
    );
    let tint = if is_enemy_tint {
        Color32::from_rgb(255, 175, 175)
    } else {
        style.map(|s| s.sprite_tint).unwrap_or(Color32::WHITE)
    };
    painter.image(
        tex.id(),
        rect,
        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
        tint,
    );

    // Smooth tapered volumetric sky-beam fading gently into transparent air (no harsh cut-off box!)
    let beam_base = Pos2::new(center.x, center.y - w * 0.56);
    let beam_h = tile * 1.95;
    let beam_col = if is_enemy_tint {
        Color32::from_rgb(248, 113, 113)
    } else {
        style.map(|s| s.core_glow).unwrap_or(accent)
    };
    for (half_w_bot, half_w_top, a_bot) in [
        (tile * 0.24, tile * 0.12, 46_u8),
        (tile * 0.11, tile * 0.045, 118_u8),
        (tile * 0.042, tile * 0.012, 235_u8),
    ] {
        let mut bm = Mesh::default();
        let c_bot = Color32::from_rgba_unmultiplied(beam_col.r(), beam_col.g(), beam_col.b(), a_bot);
        let c_top = Color32::from_rgba_unmultiplied(beam_col.r(), beam_col.g(), beam_col.b(), 0);
        bm.colored_vertex(Pos2::new(beam_base.x - half_w_bot, beam_base.y), c_bot);
        bm.colored_vertex(Pos2::new(beam_base.x + half_w_bot, beam_base.y), c_bot);
        bm.colored_vertex(Pos2::new(beam_base.x + half_w_top, beam_base.y - beam_h), c_top);
        bm.colored_vertex(Pos2::new(beam_base.x - half_w_top, beam_base.y - beam_h), c_top);
        bm.add_triangle(0, 1, 2);
        bm.add_triangle(0, 2, 3);
        painter.add(Shape::mesh(bm));
    }
    // Soft glowing reactor flare + rising energy pulse ring
    painter.circle_filled(
        beam_base,
        tile * (0.20 + 0.04 * pulse),
        Color32::from_rgba_unmultiplied(beam_col.r(), beam_col.g(), beam_col.b(), 105),
    );
    painter.circle_filled(beam_base, tile * 0.08, Color32::from_rgba_unmultiplied(245, 252, 255, 230));
    if tile >= 16.0 {
        let ring_t = (elapsed * 0.75) % 1.0;
        let ry = beam_base.y - ring_t * beam_h * 0.75;
        let ra = ((1.0 - ring_t) * 140.0) as u8;
        painter.add(Shape::convex_polygon(
            ArenaTransform::ground_disk(Pos2::new(beam_base.x, ry), tile * (0.26 - 0.12 * ring_t)),
            Color32::TRANSPARENT,
            Stroke::new(1.3_f32, Color32::from_rgba_unmultiplied(beam_col.r(), beam_col.g(), beam_col.b(), ra)),
        ));
        if let Some(ss) = style {
            for k in 0..3 {
                let ang = elapsed * 1.45 + k as f32 * (std::f32::consts::TAU / 3.0);
                let sp = Pos2::new(
                    beam_base.x + ang.cos() * tile * 0.42,
                    beam_base.y + ang.sin() * tile * 0.16 - tile * 0.12,
                );
                draw_skin_sparkle(painter, sp, (tile * 0.10).max(2.5), ss.sparkle);
            }
        }
    }
}

fn draw_citadel_hp_bar(
    painter: &Painter,
    center: Pos2,
    tile: f32,
    accent: Color32,
    hp: i32,
    max_hp: i32,
    _tex: &TextureHandle,
) {
    let w = tile * CITADEL_SHEET_SCALE;
    let top_y = center.y - w * 0.69 - 5.0;
    let bw = (tile * 1.65).max(24.0);
    let bh = (tile * 0.32).clamp(9.5, 14.0);
    let bar_rect = Rect::from_center_size(Pos2::new(center.x, top_y), Vec2::new(bw, bh));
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
        format_compact_hp(hp as f32),
        FontId::proportional((bh * 0.78).clamp(8.0, 11.0)),
        Color32::WHITE,
    );
}

fn draw_farm_overlays(
    painter: &Painter,
    xf: ArenaTransform,
    sim: &SimSnapshot,
    selected_farm_id: Option<u32>,
    out: &mut CanvasOutput,
) {
    for farm in &sim.farms {
        if xf.arena_slot(farm.owner).is_none() {
            continue;
        }
        let tile = xf.arena_tile(farm.owner);
        let center = xf.world_to_screen(farm.owner, farm.x, farm.y);
        if selected_farm_id == Some(farm.id) && farm.owner == xf.local_player {
            out.selected_farm_screen = Some((center, tile));
        }
        if tile < 13.0 {
            continue;
        }
        let w = tile * FARM_SHEET_SCALE;
        let top_y = center.y - w * 0.56 - 2.0;
        let inc_now = sim
            .players
            .get(farm.owner.index())
            .map_or(Farm::base_income(farm.level) as i64, |p| p.effective_farm_income(farm.level));
        let frac = (1.0 - (farm.harvest_timer / FARM_INCOME_INTERVAL)).clamp(0.0, 1.0);
        let bw = (tile * 1.15).clamp(24.0, 44.0);
        let bh = (tile * 0.11).clamp(3.0, 4.5);
        let bar_r = Rect::from_center_size(Pos2::new(center.x, top_y), Vec2::new(bw, bh));
        painter.rect_filled(bar_r, 1.5, Color32::from_rgb(10, 16, 26));
        painter.rect_filled(
            Rect::from_min_size(bar_r.min + Vec2::splat(0.5), Vec2::new((bw - 1.0) * frac, (bh - 1.0).max(1.2))),
            1.0,
            ACCENT_GOLD,
        );
        painter.text(
            Pos2::new(center.x, top_y - 9.0),
            Align2::CENTER_CENTER,
            format!("{} · +{}", Farm::roman_level(farm.level), format_gold_i64(inc_now)),
            FontId::proportional((tile * 0.25).clamp(8.5, 11.5)),
            ACCENT_GOLD,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_farm(
    painter: &Painter,
    xf: ArenaTransform,
    farm: &Farm,
    theme: VisualTheme,
    skin: SkinId,
    assets: &GameAssets,
    is_selected: bool,
    elapsed: f32,
) {
    let tile = xf.arena_tile(farm.owner);
    let center = xf.world_to_screen(farm.owner, farm.x, farm.y);
    let style = skin_visual_style(theme, skin);
    let owner_col = match xf.mode {
        GameMode::TugOfWar => {
            if farm.owner.tug_side() == xf.local_player.tug_side() {
                ALLY_GREEN
            } else {
                ENEMY_RED
            }
        }
        GameMode::CoopVsAi => ALLY_GREEN,
        GameMode::Triumvirate if farm.owner == xf.local_player => ALLY_GREEN,
        _ => farm.owner.color(),
    };

    painter.add(Shape::convex_polygon(
        ArenaTransform::ground_disk(center + Vec2::new(tile * 0.06, tile * 0.09), tile * 0.50),
        Color32::from_rgba_unmultiplied(0, 0, 0, 95),
        Stroke::NONE,
    ));
    let rim_col = if let Some(ss) = style {
        ss.metal_rim
    } else if farm.level >= 5 {
        let pulse = 0.8 + 0.2 * (elapsed * 3.5).sin();
        Color32::from_rgba_unmultiplied(251, 191, 36, (220.0 * pulse) as u8)
    } else if farm.level >= 3 {
        Color32::from_rgba_unmultiplied(250, 204, 21, 165)
    } else {
        Color32::from_rgba_unmultiplied(owner_col.r(), owner_col.g(), owner_col.b(), 155)
    };
    painter.add(Shape::convex_polygon(
        ArenaTransform::ground_disk(center, tile * 0.48),
        if style.is_some() || farm.level >= 4 {
            Color32::from_rgba_unmultiplied(rim_col.r(), rim_col.g(), rim_col.b(), 26)
        } else {
            Color32::TRANSPARENT
        },
        Stroke::new(1.5_f32, rim_col),
    ));

    let w = tile * FARM_SHEET_SCALE;
    let rect = Rect::from_min_size(
        Pos2::new(center.x - w * 0.5, center.y - w * FARM_ANCHOR_Y),
        Vec2::splat(w),
    );
    let sheet = assets.farm_sheet(theme);
    let uv = GameAssets::farm_uv(farm.level);
    let tint = style
        .map(|s| s.sprite_tint)
        .unwrap_or_else(|| if is_selected { Color32::from_rgb(255, 250, 232) } else { Color32::WHITE });
    painter.image(sheet.id(), rect, uv, tint);
    if let Some(ss) = style {
        let pulse_x = (elapsed * 1.9 + farm.x).sin() * tile * 0.16;
        draw_skin_sparkle(painter, center + Vec2::new(pulse_x, -tile * 0.36), (tile * 0.08).max(2.0), ss.sparkle);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_tower(
    painter: &Painter,
    xf: ArenaTransform,
    tower: &Tower,
    theme: VisualTheme,
    skin: SkinId,
    pal: &ThemePalette,
    assets: &GameAssets,
    is_selected: bool,
    _in_overdrive: bool,
    elapsed: f32,
) {
    let tile = xf.arena_tile(tower.owner);
    let center = xf.world_to_screen(tower.owner, tower.x, tower.y);
    let style = skin_visual_style(theme, skin);
    let owner_col = match xf.mode {
        GameMode::TugOfWar => {
            if tower.owner.tug_side() == xf.local_player.tug_side() {
                ALLY_GREEN
            } else {
                ENEMY_RED
            }
        }
        GameMode::CoopVsAi => ALLY_GREEN,
        GameMode::Triumvirate if tower.owner == xf.local_player => ALLY_GREEN,
        _ => tower.owner.color(),
    };

    // Elliptical ground shadow
    painter.add(Shape::convex_polygon(
        ArenaTransform::ground_disk(center + Vec2::new(tile * 0.06, tile * 0.09), tile * 0.48),
        Color32::from_rgba_unmultiplied(0, 0, 0, 95),
        Stroke::NONE,
    ));

    // Owner ring, metallic Silver/Gold cosmetic collar & high-tier aura
    if let Some(ss) = style {
        painter.add(Shape::convex_polygon(
            ArenaTransform::ground_disk(center, tile * 0.54),
            Color32::from_rgba_unmultiplied(ss.core_glow.r(), ss.core_glow.g(), ss.core_glow.b(), 46),
            Stroke::new(1.9_f32, ss.metal_rim),
        ));
    }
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
            if xf.mode == GameMode::TugOfWar { 1.6_f32 } else { 1.1_f32 },
            Color32::from_rgba_unmultiplied(
                owner_col.r(),
                owner_col.g(),
                owner_col.b(),
                if xf.mode == GameMode::TugOfWar { 185 } else { 135 },
            ),
        ),
    ));

    let scale_lv = match tower.level {
        1 => 0.92,
        2 => 0.96,
        3 => 1.00,
        4 => 1.05,
        _ => 1.10,
    };
    let recoil_bob = if tower.muzzle_flash > 0.0 { 1.8 } else { 0.0 };
    let tint = style
        .map(|s| s.sprite_tint)
        .unwrap_or_else(|| if is_selected { Color32::from_rgb(245, 250, 255) } else { Color32::WHITE });

    // All 18 towers render from 32-angle Blender PBR rotating turret sheets (8x4 grid).
    // Radial / radar Slow towers gently sweep continuously; weapons track tower.angle directly.
    let aim_angle = if tower.kind == TowerKind::Slow {
        tower.angle + elapsed * 0.85
    } else {
        tower.angle
    };
    let norm = aim_angle.rem_euclid(std::f32::consts::TAU);
    let frame = ((norm / std::f32::consts::TAU) * 32.0).round() as usize % 32;
    let col = (frame % 8) as f32;
    let row = (frame / 8) as f32;
    let uv = Rect::from_min_max(
        Pos2::new(col / 8.0, row / 4.0),
        Pos2::new((col + 1.0) / 8.0, (row + 1.0) / 4.0),
    );
    let w = tile * TOWER_SHEET_SCALE * scale_lv;
    let rect = Rect::from_min_size(
        Pos2::new(center.x - w * 0.5, center.y - w * TOWER_ANCHOR_Y + recoil_bob),
        Vec2::splat(w),
    );
    let sheet = assets.iso_tower_sheet_for_level(theme, tower.kind, tower.level);
    painter.image(sheet.id(), rect, uv, tint);
    if let Some(ss) = style {
        if tile >= 16.0 {
            let ph = elapsed * 2.4 + tower.x * 0.7 + tower.y * 0.5;
            if ph.sin() > 0.25 {
                let sp = Pos2::new(center.x + ph.cos() * tile * 0.22, center.y - tile * 0.34);
                draw_skin_sparkle(painter, sp, (tile * 0.07).max(2.0), ss.sparkle);
            }
        }
    }

    if tower.muzzle_flash > 0.0 {
        let proj_dir = ArenaTransform::project(Vec2::angled(tower.angle));
        let dir_n = if proj_dir.length_sq() > 1e-4 {
            proj_dir.normalized()
        } else {
            Vec2::X
        };
        let perp_n = Vec2::new(-dir_n.y, dir_n.x);
        let tip = match tower.kind {
            TowerKind::Slow => Pos2::new(center.x, center.y - w * 0.31 + recoil_bob),
            TowerKind::Tesla => {
                Pos2::new(center.x, center.y - w * 0.38 + recoil_bob) + proj_dir * (w * 0.12)
            }
            _ => Pos2::new(center.x, center.y - w * 0.26 + recoil_bob) + proj_dir * (w * 0.24),
        };
        let flash_col = pal.tower_colors[tower.kind.index()];
        let f_scale = (tower.muzzle_flash / 0.12).clamp(0.45, 1.15);

        // Soft outer bloom glow
        painter.circle_filled(
            tip,
            tile * 0.28 * f_scale,
            Color32::from_rgba_unmultiplied(flash_col.r(), flash_col.g(), flash_col.b(), 110),
        );
        // Directional blast cone along barrel aim direction (except radial Slow pulse)
        if tower.kind != TowerKind::Slow {
            let cone_tip = tip + dir_n * (tile * 0.44 * f_scale);
            let cone_l = tip + perp_n * (tile * 0.11 * f_scale);
            let cone_r = tip - perp_n * (tile * 0.11 * f_scale);
            painter.add(Shape::convex_polygon(
                vec![cone_l, cone_tip, cone_r],
                Color32::from_rgba_unmultiplied(flash_col.r(), flash_col.g(), flash_col.b(), 185),
                Stroke::NONE,
            ));
            let inner_tip = tip + dir_n * (tile * 0.28 * f_scale);
            painter.add(Shape::convex_polygon(
                vec![
                    tip + perp_n * (tile * 0.055 * f_scale),
                    inner_tip,
                    tip - perp_n * (tile * 0.055 * f_scale),
                ],
                Color32::from_rgba_unmultiplied(255, 253, 232, 235),
                Stroke::NONE,
            ));
        }
        // 4-point star flare across muzzle tip
        let star_r = tile * 0.22 * f_scale;
        let star_col = Color32::from_rgba_unmultiplied(255, 252, 224, 220);
        painter.line_segment(
            [tip - dir_n * star_r * 0.65, tip + dir_n * star_r * 1.15],
            Stroke::new((tile * 0.045).clamp(1.2, 2.2), star_col),
        );
        painter.line_segment(
            [tip - perp_n * star_r * 0.85, tip + perp_n * star_r * 0.85],
            Stroke::new((tile * 0.045).clamp(1.2, 2.2), star_col),
        );
        painter.circle_filled(tip, tile * 0.095 * f_scale, Color32::WHITE);
    }
}

/// Per-unit relative silhouette multiplier on roads and mini-arenas.
fn unit_scale_mult(kind: UnitKind) -> f32 {
    match kind {
        UnitKind::Overlord => 1.95,
        UnitKind::Boss => 1.50,
        UnitKind::Swarm => 0.82,
        _ => 1.0,
    }
}

/// Isometric 3D sprite width for `kind` scaled to tile size `tile`.
fn unit_sprite_width(tile: f32, kind: UnitKind) -> f32 {
    tile * 0.66 * unit_scale_mult(kind)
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
    let mult = unit_scale_mult(unit.kind);

    let pts = match xf.mode {
        GameMode::TugOfWar => tug_waypoints(unit.lane, unit.target_player),
        GameMode::CoopVsAi => coop_waypoints(xf.player_count, unit.lane as usize),
        GameMode::Triumvirate => {
            if unit.lane >= 10 {
                let sender = PlayerId(((unit.lane - 10) as usize).min(2) as u8);
                tri_frontline_waypoints(sender, unit.target_player)
            } else {
                tri_spoke_waypoints(unit.target_player)
            }
        }
        _ => dual_waypoints(xf.layout, unit.target_player),
    };
    let (nx, ny, at_end) = sample_path(&pts, unit.path_dist + 0.08);
    let (px, py, _) = sample_path(&pts, (unit.path_dist - 0.08).max(0.0));
    let (dx, dy) = if at_end && (nx - unit.x).hypot(ny - unit.y) < 0.005 {
        (unit.x - px, unit.y - py)
    } else {
        (nx - unit.x, ny - unit.y)
    };
    let direction = ArenaTransform::project(Vec2::new(dx, dy));
    // Strip has 2 columns: [0] = Front-Right (+X world -> down-right), [1] = Back-Left (-X world -> up-left)
    let back_view = direction.y < -0.01;
    let flip_x = if back_view {
        direction.x > 0.001
    } else {
        direction.x < -0.001
    };

    // Ground shadow
    painter.add(Shape::convex_polygon(
        ArenaTransform::ground_disk(pos + Vec2::new(tile * 0.04, tile * 0.07), tile * 0.27 * mult),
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
    if matches!(xf.mode, GameMode::TugOfWar | GameMode::CoopVsAi) {
        let is_enemy_unit = xf.mode == GameMode::CoopVsAi
            || unit.target_player.tug_side() == xf.local_player.tug_side();
        let team_col = if is_enemy_unit { ENEMY_RED } else { ALLY_GREEN };
        painter.add(Shape::convex_polygon(
            ArenaTransform::ground_disk(pos, r * 1.28),
            Color32::from_rgba_unmultiplied(team_col.r(), team_col.g(), team_col.b(), 32),
            Stroke::new(1.8_f32, team_col),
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
    let w = unit_sprite_width(tile, unit.kind);
    let h = w * (sz.y / (sz.x * 0.5).max(1.0));
    let bottom = pos + Vec2::new(0.0, h * (1.0 - UNIT_ANCHOR_Y));
    let rect = Rect::from_min_size(Pos2::new(bottom.x - w * 0.5, bottom.y - h), Vec2::new(w, h));
    let (u0, u1) = if back_view { (0.5, 1.0) } else { (0.0, 0.5) };
    let uv = if flip_x {
        Rect::from_min_max(Pos2::new(u1, 0.0), Pos2::new(u0, 1.0))
    } else {
        Rect::from_min_max(Pos2::new(u0, 0.0), Pos2::new(u1, 1.0))
    };
    painter.image(tex.id(), rect, uv, tint);
}

fn draw_projectile(
    painter: &Painter,
    xf: ArenaTransform,
    proj: &crate::model::Projectile,
    theme: VisualTheme,
    skin: SkinId,
    pal: &ThemePalette,
    elapsed: f32,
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
    let perp = Vec2::new(-dir.y, dir.x);
    let skin_style = skin_visual_style(theme, skin);
    let col = skin_style
        .map(|ss| ss.core_glow)
        .unwrap_or(pal.tower_colors[proj.kind.index()]);
    if let Some(ss) = skin_style {
        painter.line_segment(
            [pos - dir * (tile * 0.48), pos + dir * (tile * 0.16)],
            Stroke::new((tile * 0.18).clamp(2.6, 6.8), Color32::from_rgba_unmultiplied(ss.core_glow.r(), ss.core_glow.g(), ss.core_glow.b(), 155)),
        );
        painter.circle_filled(pos + dir * (tile * 0.08), (tile * 0.065).max(1.8), ss.sparkle);
    }

    match (theme, proj.kind) {
        // ---- RAPID: Twin Sci-Fi Plasma Lasers / Emerald War-Bolt / Twin Military Tracers ----
        (VisualTheme::SciFi, TowerKind::Rapid) => {
            for sgn in [-1.0_f32, 1.0_f32] {
                let p = pos + perp * (sgn * tile * 0.055);
                let tail = p - dir * (tile * 0.36);
                let tip = p + dir * (tile * 0.16);
                painter.line_segment(
                    [tail, tip],
                    Stroke::new((tile * 0.13).clamp(2.4, 5.4), Color32::from_rgba_unmultiplied(14, 185, 255, 110)),
                );
                painter.line_segment(
                    [p - dir * (tile * 0.24), tip],
                    Stroke::new((tile * 0.065).clamp(1.4, 2.8), Color32::from_rgb(103, 232, 249)),
                );
                painter.line_segment(
                    [p - dir * (tile * 0.12), tip],
                    Stroke::new((tile * 0.032).clamp(0.9, 1.5), Color32::WHITE),
                );
            }
        }
        (VisualTheme::Fantasy, TowerKind::Rapid) => {
            let tail = pos - dir * (tile * 0.34);
            let tip = pos + dir * (tile * 0.18);
            // Wind wake trail
            painter.line_segment(
                [tail - dir * (tile * 0.16), pos],
                Stroke::new((tile * 0.08).clamp(1.6, 3.2), Color32::from_rgba_unmultiplied(52, 211, 153, 85)),
            );
            // Glowing emerald bolt shaft
            painter.line_segment(
                [tail, tip],
                Stroke::new((tile * 0.048).clamp(1.3, 2.4), Color32::from_rgb(209, 250, 229)),
            );
            // Diamond crystal warhead
            painter.add(Shape::convex_polygon(
                vec![
                    tip + dir * (tile * 0.09),
                    pos + dir * (tile * 0.05) + perp * (tile * 0.065),
                    pos + dir * (tile * 0.01),
                    pos + dir * (tile * 0.05) - perp * (tile * 0.065),
                ],
                Color32::from_rgb(74, 222, 128),
                Stroke::new(0.8_f32, Color32::WHITE),
            ));
            // Golden fletching feathers
            let f_base = tail + dir * (tile * 0.06);
            painter.line_segment([f_base, tail + perp * (tile * 0.075)], Stroke::new(1.3_f32, Color32::from_rgb(250, 204, 21)));
            painter.line_segment([f_base, tail - perp * (tile * 0.075)], Stroke::new(1.3_f32, Color32::from_rgb(250, 204, 21)));
        }
        (VisualTheme::Military, TowerKind::Rapid) => {
            for sgn in [-1.0_f32, 1.0_f32] {
                let p = pos + perp * (sgn * tile * 0.052);
                let tail = p - dir * (tile * 0.42);
                let tip = p + dir * (tile * 0.14);
                painter.line_segment(
                    [tail, tip],
                    Stroke::new((tile * 0.10).clamp(2.0, 4.2), Color32::from_rgba_unmultiplied(249, 115, 22, 95)),
                );
                painter.line_segment(
                    [p - dir * (tile * 0.22), tip],
                    Stroke::new((tile * 0.052).clamp(1.2, 2.2), Color32::from_rgb(253, 224, 71)),
                );
                painter.circle_filled(tip, (tile * 0.042).max(1.2), Color32::WHITE);
            }
        }

        // ---- SPLASH: Molten Plasma Orb / Blazing Fireball Meteor / Guided SAM Missile ----
        (VisualTheme::SciFi, TowerKind::Splash) => {
            let tail = pos - dir * (tile * 0.42);
            painter.line_segment(
                [tail, pos],
                Stroke::new((tile * 0.22).clamp(3.0, 8.5), Color32::from_rgba_unmultiplied(249, 115, 22, 75)),
            );
            painter.line_segment(
                [pos - dir * (tile * 0.24), pos],
                Stroke::new((tile * 0.10).clamp(1.8, 4.2), Color32::from_rgba_unmultiplied(254, 215, 170, 175)),
            );
            painter.circle_filled(pos, tile * 0.24, Color32::from_rgba_unmultiplied(234, 88, 12, 90));
            painter.circle_filled(pos, tile * 0.14, Color32::from_rgb(251, 146, 60));
            painter.circle_filled(pos, tile * 0.075, Color32::from_rgb(255, 251, 235));
            // Trailing plasma sparks
            for k in 1..=3 {
                let sp = pos - dir * (tile * 0.13 * k as f32) + perp * (((elapsed * 18.0 + k as f32 * 2.1).sin()) * tile * 0.07);
                painter.circle_filled(sp, (tile * 0.036).max(1.1), Color32::from_rgb(253, 224, 71));
            }
        }
        (VisualTheme::Fantasy, TowerKind::Splash) => {
            // Tapered flaming comet tail
            let t1 = pos - dir * (tile * 0.48);
            painter.add(Shape::convex_polygon(
                vec![pos + perp * (tile * 0.16), t1, pos - perp * (tile * 0.16)],
                Color32::from_rgba_unmultiplied(220, 38, 38, 130),
                Stroke::NONE,
            ));
            painter.add(Shape::convex_polygon(
                vec![pos + perp * (tile * 0.09), pos - dir * (tile * 0.32), pos - perp * (tile * 0.09)],
                Color32::from_rgba_unmultiplied(251, 146, 60, 200),
                Stroke::NONE,
            ));
            painter.circle_filled(pos, tile * 0.24, Color32::from_rgba_unmultiplied(239, 68, 68, 95));
            painter.circle_filled(pos, tile * 0.145, Color32::from_rgb(251, 146, 60));
            painter.circle_filled(pos, tile * 0.08, Color32::from_rgb(254, 249, 195));
        }
        (VisualTheme::Military, TowerKind::Splash) => {
            // Billowing smoke contrail + flickering rocket flame + missile body + red warhead
            let smoke_end = pos - dir * (tile * 0.56);
            painter.line_segment(
                [smoke_end, pos - dir * (tile * 0.12)],
                Stroke::new((tile * 0.14).clamp(2.4, 5.8), Color32::from_rgba_unmultiplied(203, 213, 225, 105)),
            );
            for k in 1..=3 {
                let puff = pos - dir * (tile * (0.18 + 0.12 * k as f32));
                painter.circle_filled(puff, tile * (0.055 + 0.015 * k as f32), Color32::from_rgba_unmultiplied(226, 232, 240, 85));
            }
            let flame_len = tile * (0.18 + 0.05 * (elapsed * 32.0).sin().abs());
            painter.add(Shape::convex_polygon(
                vec![
                    pos - dir * (tile * 0.09) + perp * (tile * 0.065),
                    pos - dir * (tile * 0.09 + flame_len),
                    pos - dir * (tile * 0.09) - perp * (tile * 0.065),
                ],
                Color32::from_rgb(251, 146, 60),
                Stroke::NONE,
            ));
            painter.line_segment(
                [pos - dir * (tile * 0.10), pos + dir * (tile * 0.06)],
                Stroke::new((tile * 0.095).clamp(2.0, 4.2), Color32::from_rgb(226, 232, 240)),
            );
            painter.add(Shape::convex_polygon(
                vec![
                    pos + dir * (tile * 0.17),
                    pos + dir * (tile * 0.04) + perp * (tile * 0.055),
                    pos + dir * (tile * 0.04) - perp * (tile * 0.055),
                ],
                Color32::from_rgb(239, 68, 68),
                Stroke::NONE,
            ));
        }

        // ---- SLOW: Spinning Crystalline Frost Star / Military EMP Pulse Packet ----
        (VisualTheme::Military, TowerKind::Slow) => {
            painter.line_segment(
                [pos - dir * (tile * 0.30), pos],
                Stroke::new((tile * 0.10).clamp(2.0, 4.0), Color32::from_rgba_unmultiplied(56, 189, 248, 110)),
            );
            let pulse = 0.85 + 0.15 * (elapsed * 14.0).sin();
            painter.circle_stroke(pos, tile * 0.19 * pulse, Stroke::new(1.6_f32, Color32::from_rgba_unmultiplied(56, 189, 248, 185)));
            painter.circle_filled(pos, tile * 0.11, Color32::from_rgb(125, 211, 252));
            painter.circle_filled(pos, tile * 0.055, Color32::WHITE);
        }
        (_, TowerKind::Slow) => {
            painter.line_segment(
                [pos - dir * (tile * 0.32), pos],
                Stroke::new((tile * 0.12).clamp(2.0, 4.6), Color32::from_rgba_unmultiplied(96, 165, 250, 95)),
            );
            painter.circle_filled(pos, tile * 0.18, Color32::from_rgba_unmultiplied(56, 189, 248, 85));
            let spin = elapsed * 6.5;
            for k in 0..3 {
                let a = spin + k as f32 * (std::f32::consts::PI / 3.0);
                let v = Vec2::new(a.cos(), a.sin()) * (tile * 0.17);
                painter.line_segment([pos - v, pos + v], Stroke::new((tile * 0.045).clamp(1.2, 2.2), Color32::from_rgb(224, 242, 254)));
            }
            painter.circle_filled(pos, tile * 0.075, Color32::WHITE);
        }

        // ---- VENOM: Bubbling Caustic Acid Glob with Toxic Drip Trail ----
        (_, TowerKind::Venom) => {
            let rad = tile * 0.145;
            let tail = pos - dir * (tile * 0.32);
            painter.line_segment(
                [tail, pos],
                Stroke::new((tile * 0.10).clamp(1.8, 4.0), Color32::from_rgba_unmultiplied(34, 197, 94, 120)),
            );
            for k in 1..=3 {
                let drop = pos - dir * (tile * 0.11 * k as f32) + perp * (((k as f32 * 2.4 + elapsed * 10.0).sin()) * tile * 0.05);
                painter.circle_filled(drop, (tile * (0.05 - 0.008 * k as f32)).max(1.2), Color32::from_rgb(163, 230, 53));
            }
            painter.circle_filled(pos, rad * 1.65, Color32::from_rgba_unmultiplied(34, 197, 94, 95));
            painter.circle_filled(pos, rad, Color32::from_rgb(132, 204, 22));
            painter.circle_filled(pos - Vec2::new(rad * 0.25, rad * 0.25), rad * 0.45, Color32::from_rgb(236, 252, 203));
        }

        // ---- FALLBACK / SNIPER / TESLA PROJECTILES ----
        _ => {
            let rad = tile * 0.11;
            let tail = pos - dir * (tile * 0.36);
            painter.line_segment(
                [tail, pos],
                Stroke::new((tile * 0.11).clamp(2.0, 4.4), Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 120)),
            );
            painter.circle_filled(pos, rad * 1.7, Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 95));
            painter.circle_filled(pos, rad, Color32::WHITE);
            painter.circle_stroke(pos, rad, Stroke::new(1.2_f32, col));
        }
    }
}

fn draw_effect(
    painter: &Painter,
    xf: ArenaTransform,
    eff: &crate::model::VisualEffect,
    theme: VisualTheme,
    pal: &ThemePalette,
    elapsed: f32,
) {
    let alpha_f = (eff.ttl / eff.max_ttl).clamp(0.0, 1.0);
    let alpha = (alpha_f * 240.0) as u8;
    let effect_arena = match &eff.kind {
        EffectKind::Beam { arena, .. }
        | EffectKind::ChainBolt { arena, .. }
        | EffectKind::Explosion { arena, .. }
        | EffectKind::AcidPool { arena, .. }
        | EffectKind::FrostRing { arena, .. }
        | EffectKind::HealPulse { arena, .. }
        | EffectKind::SuperweaponImpact { arena, .. } => Some(*arena),
        EffectKind::ClashSpark { .. } => Some(PlayerId::P1),
    };
    let clipped = effect_arena
        .and_then(|a| xf.arena_board_rect(a))
        .map(|r| painter.with_clip_rect(r.intersect(painter.clip_rect())));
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
            let scale = (tile / 44.0).clamp(0.45, 1.20);
            let p1 = xf.world_to_screen(arena, x1, y1) - Vec2::new(0.0, tile * 0.48);
            let p2 = xf.world_to_screen(arena, x2, y2);
            let delta = p2 - p1;
            let len = delta.length().max(1.0);
            let dir = delta / len;
            let perp = Vec2::new(-dir.y, dir.x);
            let base_col = pal.tower_colors[eff.color_idx as usize % 6];

            // 3-layer hyper-velocity railgun / artillery beam
            painter.line_segment(
                [p1, p2],
                Stroke::new(
                    (11.0 * alpha_f + 1.8) * scale,
                    Color32::from_rgba_unmultiplied(base_col.r(), base_col.g(), base_col.b(), (alpha as f32 * 0.30) as u8),
                ),
            );
            painter.line_segment(
                [p1, p2],
                Stroke::new(
                    (5.4 * alpha_f + 1.0) * scale,
                    Color32::from_rgba_unmultiplied(base_col.r(), base_col.g(), base_col.b(), (alpha as f32 * 0.78) as u8),
                ),
            );
            painter.line_segment(
                [p1, p2],
                Stroke::new(
                    (2.3 * alpha_f + 0.5) * scale,
                    Color32::from_rgba_unmultiplied(255, 255, 255, alpha),
                ),
            );
            // Perpendicular Mach shock-rings along the railgun firing line!
            if len > tile * 0.8 {
                let ring_grow = 1.0 + (1.0 - alpha_f) * 0.75;
                for frac in [0.22_f32, 0.50, 0.78] {
                    let c = p1 + delta * frac;
                    let r_perp = tile * 0.19 * ring_grow * scale;
                    let r_ax = tile * 0.06 * ring_grow * scale;
                    let mut pts = Vec::with_capacity(12);
                    for i in 0..12 {
                        let a = i as f32 * std::f32::consts::TAU / 12.0;
                        pts.push(c + perp * (a.cos() * r_perp) + dir * (a.sin() * r_ax));
                    }
                    painter.add(Shape::closed_line(
                        pts,
                        Stroke::new(
                            (1.6 * scale).max(1.0),
                            Color32::from_rgba_unmultiplied(base_col.r(), base_col.g(), base_col.b(), (alpha as f32 * 0.72) as u8),
                        ),
                    ));
                }
            }
            // Star-burst impact flare at target
            let imp_r = tile * 0.28 * alpha_f;
            painter.circle_filled(p2, imp_r * 1.15, Color32::from_rgba_unmultiplied(base_col.r(), base_col.g(), base_col.b(), alpha / 2));
            painter.line_segment([p2 - perp * imp_r * 1.4, p2 + perp * imp_r * 1.4], Stroke::new(1.8 * scale, Color32::from_rgba_unmultiplied(255, 255, 255, alpha)));
            painter.line_segment([p2 - dir * imp_r * 1.4, p2 + dir * imp_r * 1.4], Stroke::new(1.8 * scale, Color32::from_rgba_unmultiplied(255, 255, 255, alpha)));
            painter.circle_filled(p2, imp_r * 0.45, Color32::from_rgba_unmultiplied(255, 255, 255, alpha));
        }
        EffectKind::ChainBolt { points, arena } => {
            let arena = *arena;
            if points.len() < 2 || xf.arena_slot(arena).is_none() {
                return;
            }
            let tile = xf.arena_tile(arena);
            let scale = (tile / 44.0).clamp(0.45, 1.20);
            let arc_col = pal.tower_colors[TowerKind::Tesla.index()];
            let outer_col = Color32::from_rgba_unmultiplied(arc_col.r(), arc_col.g(), arc_col.b(), (alpha as f32 * 0.34) as u8);
            let glow_col = Color32::from_rgba_unmultiplied(arc_col.r(), arc_col.g(), arc_col.b(), (alpha as f32 * 0.80) as u8);
            let core_col = Color32::from_rgba_unmultiplied(238, 250, 255, alpha);

            for (idx, win) in points.windows(2).enumerate() {
                let lift = if idx == 0 { Vec2::new(0.0, tile * 0.56) } else { Vec2::ZERO };
                let p1 = xf.world_to_screen(arena, win[0].0, win[0].1) - lift;
                let p2 = xf.world_to_screen(arena, win[1].0, win[1].1);
                let delta = p2 - p1;
                let len = delta.length().max(1.0);
                let perp = Vec2::new(-delta.y, delta.x) / len;

                // 4-segment jagged multi-vertex lightning polyline + crackling micro-branch!
                let amp = (len * 0.14).clamp(3.0, 12.0);
                let t_seed = eff.ttl * 72.0 + idx as f32 * 4.3;
                let v1 = p1 + delta * 0.25 + perp * (amp * (t_seed).sin());
                let v2 = p1 + delta * 0.52 + perp * (amp * 0.9 * (t_seed * 1.4 + 2.1).cos());
                let v3 = p1 + delta * 0.78 + perp * (amp * 0.8 * (t_seed * 1.9 + 4.0).sin());
                let bolt = vec![p1, v1, v2, v3, p2];

                painter.add(Shape::line(bolt.clone(), Stroke::new((8.8 * alpha_f + 1.6) * scale, outer_col)));
                painter.add(Shape::line(bolt.clone(), Stroke::new((4.2 * alpha_f + 0.9) * scale, glow_col)));
                painter.add(Shape::line(bolt, Stroke::new((1.8 * alpha_f + 0.45) * scale, core_col)));

                // Branching micro-fork off midpoint
                let branch_end = v2 + delta * 0.20 + perp * (amp * 1.35 * if (idx % 2) == 0 { 1.0 } else { -1.0 });
                painter.line_segment([v2, branch_end], Stroke::new((2.2 * alpha_f) * scale, glow_col));
                painter.line_segment([v2, branch_end], Stroke::new((0.9 * alpha_f) * scale, core_col));

                // Electric impact burst on hit enemy
                let sr = (tile * 0.18 * alpha_f).max(2.0);
                painter.circle_filled(p2, sr * 1.1, outer_col);
                painter.line_segment([p2 - Vec2::new(sr, 0.0), p2 + Vec2::new(sr, 0.0)], Stroke::new(1.4 * scale, core_col));
                painter.line_segment([p2 - Vec2::new(0.0, sr), p2 + Vec2::new(0.0, sr)], Stroke::new(1.4 * scale, core_col));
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
            let progress = 1.0 - alpha_f;
            let r_px = radius * tile * (0.45 + 0.65 * progress);

            // Isometric ground blast shockwave ring
            painter.add(Shape::convex_polygon(
                ArenaTransform::ground_disk(center, r_px * 1.18),
                Color32::from_rgba_unmultiplied(249, 115, 22, (alpha as f32 * 0.22) as u8),
                Stroke::new(
                    (tile * 0.07 * alpha_f).clamp(1.2, 3.0),
                    Color32::from_rgba_unmultiplied(253, 186, 116, alpha),
                ),
            ));
            // Dark tactical blast smoke + layered orange-red fireball + blazing white-gold core
            painter.circle_filled(center, r_px * 1.02, Color32::from_rgba_unmultiplied(36, 28, 24, (alpha as f32 * 0.36) as u8));
            painter.circle_filled(center, r_px * 0.78, Color32::from_rgba_unmultiplied(234, 88, 12, (alpha as f32 * 0.74) as u8));
            painter.circle_filled(center, r_px * 0.46 * alpha_f, Color32::from_rgba_unmultiplied(254, 240, 138, alpha));
            painter.circle_filled(center, r_px * 0.22 * alpha_f, Color32::from_rgba_unmultiplied(255, 255, 255, alpha));

            // 8 flying fiery ember streaks radiating outward
            for k in 0..8 {
                let ang = k as f32 * std::f32::consts::TAU / 8.0 + eff.max_ttl * 3.0;
                let dir_e = Vec2::new(ang.cos(), ang.sin() * 0.62);
                let sp_head = center + dir_e * (r_px * (0.65 + progress * 0.85));
                let sp_tail = center + dir_e * (r_px * (0.42 + progress * 0.55));
                painter.line_segment(
                    [sp_tail, sp_head],
                    Stroke::new((tile * 0.055 * alpha_f).max(1.2), Color32::from_rgba_unmultiplied(253, 224, 71, alpha)),
                );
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
            let expand = 1.0 - alpha_f * 0.32;
            let r_px = (radius * 0.76) * tile * expand;
            painter.add(Shape::convex_polygon(
                ArenaTransform::ground_disk(center, r_px),
                Color32::from_rgba_unmultiplied(34, 197, 94, (alpha as f32 * 0.34) as u8),
                Stroke::new(
                    (tile * 0.052).clamp(1.1, 2.2),
                    Color32::from_rgba_unmultiplied(163, 230, 53, (alpha as f32 * 0.85) as u8),
                ),
            ));
            // Bubbling caustic spheres inside the acid pool
            for k in 0..4 {
                let ang = k as f32 * 1.57 + eff.max_ttl;
                let b_phase = (elapsed * 4.5 + k as f32 * 0.7) % 1.0;
                let bp = center + Vec2::new(ang.cos() * r_px * 0.52, ang.sin() * r_px * 0.26 - b_phase * tile * 0.16);
                painter.circle_filled(
                    bp,
                    (tile * 0.055 * (1.0 - b_phase * 0.5)).max(1.3),
                    Color32::from_rgba_unmultiplied(217, 249, 157, alpha),
                );
            }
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
            let expand = 1.0 - alpha_f * 0.38;
            let r_px = radius * tile * expand;
            let (fill_c, rim_c) = if theme == VisualTheme::Military {
                (
                    Color32::from_rgba_unmultiplied(14, 165, 233, (alpha as f32 * 0.22) as u8),
                    Color32::from_rgba_unmultiplied(103, 232, 249, alpha),
                )
            } else {
                (
                    Color32::from_rgba_unmultiplied(96, 165, 250, (alpha as f32 * 0.25) as u8),
                    Color32::from_rgba_unmultiplied(186, 230, 253, alpha),
                )
            };
            // Dual concentric isometric frost / EMP shockwave rings
            painter.add(Shape::convex_polygon(
                ArenaTransform::ground_disk(center, r_px),
                fill_c,
                Stroke::new((tile * 0.055).clamp(1.2, 2.4), rim_c),
            ));
            painter.add(Shape::convex_polygon(
                ArenaTransform::ground_disk(center, r_px * 0.68),
                Color32::TRANSPARENT,
                Stroke::new((tile * 0.032).clamp(0.9, 1.5), Color32::from_rgba_unmultiplied(224, 242, 254, (alpha as f32 * 0.72) as u8)),
            ));
            // 6 radiating crystalline frost spikes / EMP pulse ticks
            for k in 0..6 {
                let ang = k as f32 * (std::f32::consts::TAU / 6.0);
                let p_in = center + Vec2::new(ang.cos() * r_px * 0.78, ang.sin() * r_px * 0.78 * 0.48);
                let p_out = center + Vec2::new(ang.cos() * r_px * 1.12, ang.sin() * r_px * 1.12 * 0.48);
                painter.line_segment([p_in, p_out], Stroke::new((tile * 0.042).clamp(1.0, 2.0), rim_c));
            }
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
        &EffectKind::SuperweaponImpact {
            x,
            y,
            radius,
            arena,
            theme: sw_theme,
        } => {
            if xf.arena_slot(arena).is_none() {
                return;
            }
            let tile = xf.arena_tile(arena);
            let center = xf.world_to_screen(arena, x, y);
            let prog = 1.0 - alpha_f;
            let blast_r = radius * tile * (0.28 + 0.85 * prog.sqrt());
            let (col_core, col_ring, col_outer) = match sw_theme {
                VisualTheme::Fantasy => (
                    Color32::from_rgba_unmultiplied(254, 249, 195, alpha),
                    Color32::from_rgba_unmultiplied(251, 191, 36, (alpha as f32 * 0.85) as u8),
                    Color32::from_rgba_unmultiplied(234, 88, 12, (alpha as f32 * 0.65) as u8),
                ),
                VisualTheme::Military => (
                    Color32::from_rgba_unmultiplied(255, 244, 214, alpha),
                    Color32::from_rgba_unmultiplied(249, 115, 22, (alpha as f32 * 0.90) as u8),
                    Color32::from_rgba_unmultiplied(220, 38, 38, (alpha as f32 * 0.72) as u8),
                ),
                VisualTheme::SciFi => (
                    Color32::from_rgba_unmultiplied(224, 249, 255, alpha),
                    Color32::from_rgba_unmultiplied(56, 206, 255, (alpha as f32 * 0.92) as u8),
                    Color32::from_rgba_unmultiplied(167, 139, 250, (alpha as f32 * 0.75) as u8),
                ),
            };

            // Triple expanding shockwave disks on ground
            painter.add(Shape::convex_polygon(
                ArenaTransform::ground_disk(center, blast_r),
                Color32::from_rgba_unmultiplied(col_outer.r(), col_outer.g(), col_outer.b(), (alpha as f32 * 0.22) as u8),
                Stroke::new((tile * 0.14 * alpha_f).max(2.0), col_outer),
            ));
            painter.add(Shape::convex_polygon(
                ArenaTransform::ground_disk(center, blast_r * 0.68),
                Color32::from_rgba_unmultiplied(col_ring.r(), col_ring.g(), col_ring.b(), (alpha as f32 * 0.28) as u8),
                Stroke::new((tile * 0.10 * alpha_f).max(1.5), col_ring),
            ));
            painter.add(Shape::convex_polygon(
                ArenaTransform::ground_disk(center, blast_r * 0.34),
                Color32::from_rgba_unmultiplied(col_core.r(), col_core.g(), col_core.b(), (alpha as f32 * 0.65) as u8),
                Stroke::NONE,
            ));

            match sw_theme {
                VisualTheme::SciFi => {
                    // 2077 Orbital space laser strike from upper atmosphere
                    let sky_top = Pos2::new(center.x, (center.y - 460.0).max(0.0));
                    let col_w = (tile * (1.22 - 0.58 * prog)).max(6.0);
                    painter.line_segment(
                        [sky_top, center],
                        Stroke::new(
                            col_w * 2.2,
                            Color32::from_rgba_unmultiplied(col_outer.r(), col_outer.g(), col_outer.b(), (alpha as f32 * 0.30) as u8),
                        ),
                    );
                    painter.line_segment(
                        [sky_top, center],
                        Stroke::new(
                            col_w,
                            Color32::from_rgba_unmultiplied(col_ring.r(), col_ring.g(), col_ring.b(), (alpha as f32 * 0.78) as u8),
                        ),
                    );
                    painter.line_segment([sky_top, center], Stroke::new((col_w * 0.40).max(3.0), col_core));
                    // Sliding orbital accelerator rings along the space beam
                    for r_idx in 0..3 {
                        let ring_t = ((prog * 2.4 + r_idx as f32 * 0.31) % 1.0).clamp(0.0, 1.0);
                        let ring_y = sky_top.y + (center.y - sky_top.y) * ring_t;
                        let ring_pos = Pos2::new(center.x, ring_y);
                        painter.add(Shape::convex_polygon(
                            ArenaTransform::ground_disk(ring_pos, tile * (0.95 - 0.2 * ring_t)),
                            Color32::TRANSPARENT,
                            Stroke::new(2.2_f32, Color32::from_rgba_unmultiplied(186, 244, 255, alpha)),
                        ));
                    }
                }
                VisualTheme::Military => {
                    // 2026 Nuclear Explosion + Billowing Mushroom Cloud & Dense Smoke (no sky beam!)
                    let rise = (prog * 1.32).min(1.0);
                    let fade = (1.0 - ((prog - 0.55).max(0.0) / 0.45)).clamp(0.0, 1.0);
                    let smoke_a = (alpha as f32 * 0.88 * (0.45 + 0.55 * fade)) as u8;
                    let fire_a = (alpha as f32 * (1.0 - prog * 0.68).max(0.18)) as u8;

                    // Ground dust skirt / Mach stem
                    let skirt_r = blast_r * (0.48 + 0.36 * prog);
                    for s_i in 0..7 {
                        let ang = s_i as f32 * std::f32::consts::TAU / 7.0 + prog * 0.6;
                        let dp = center + Vec2::new(ang.cos() * skirt_r * 0.72, ang.sin() * skirt_r * 0.30);
                        painter.circle_filled(
                            dp,
                            tile * (0.55 + 0.32 * prog),
                            Color32::from_rgba_unmultiplied(54, 56, 62, (smoke_a as f32 * 0.82) as u8),
                        );
                    }

                    // Rising smoke stem (charcoal soot outer + blazing orange inner pillar)
                    let cloud_h = tile * (1.9 + 4.9 * rise);
                    for seg in 0..8 {
                        let st = seg as f32 / 7.0;
                        let sway = (st * 5.2 + prog * 3.0).sin() * tile * 0.14;
                        let sp = Pos2::new(center.x + sway, center.y - cloud_h * st);
                        let sr = tile * (0.72 + (1.0 - (st - 0.5).abs()) * 0.35 + prog * 0.25);
                        painter.circle_filled(sp, sr, Color32::from_rgba_unmultiplied(46, 48, 54, smoke_a));
                        painter.circle_filled(
                            sp + Vec2::new(-sr * 0.15, -sr * 0.1),
                            sr * 0.62,
                            Color32::from_rgba_unmultiplied(234, 88, 12, fire_a),
                        );
                        painter.circle_filled(
                            sp,
                            sr * 0.32,
                            Color32::from_rgba_unmultiplied(254, 240, 138, (fire_a as f32 * 0.8) as u8),
                        );
                    }

                    // Pale Wilson condensation halo wrapping middle of stem
                    let wilson_p = Pos2::new(center.x, center.y - cloud_h * 0.62);
                    painter.add(Shape::convex_polygon(
                        ArenaTransform::ground_disk(wilson_p, tile * (1.55 + 0.9 * rise)),
                        Color32::from_rgba_unmultiplied(226, 232, 240, (alpha as f32 * 0.32) as u8),
                        Stroke::new(2.0_f32, Color32::from_rgba_unmultiplied(248, 250, 252, (alpha as f32 * 0.55) as u8)),
                    ));

                    // Towering billowing Nuclear Mushroom Cap + rich velvety soot/ash smoke clouds
                    let cap_ctr = Pos2::new(center.x, center.y - cloud_h);
                    let cap_w = tile * (1.55 + 1.75 * rise);
                    let cap_h = tile * (0.94 + 0.68 * rise);
                    // Outer billowing dark ash & charcoal smoke canopy (soft volumetric silhouette)
                    for lobe in 0..14 {
                        let ang = lobe as f32 * std::f32::consts::TAU / 14.0 + prog * 0.25;
                        let rad_j = 0.86 + ((lobe * 7) % 5) as f32 * 0.08;
                        let lp = Pos2::new(
                            cap_ctr.x + ang.cos() * cap_w * 0.80 * rad_j,
                            cap_ctr.y + ang.sin() * cap_h * 0.56 * rad_j - tile * 0.14 * rise,
                        );
                        let lr = tile * (0.95 + 0.48 * rise) * (0.85 + 0.22 * rad_j);
                        painter.circle_filled(
                            lp,
                            lr * 1.16,
                            Color32::from_rgba_unmultiplied(36, 38, 44, (smoke_a as f32 * 0.78) as u8),
                        );
                        painter.circle_filled(
                            lp,
                            lr * 0.92,
                            Color32::from_rgba_unmultiplied(64, 68, 76, (smoke_a as f32 * 0.86) as u8),
                        );
                    }
                    // Inner fiery nuclear combustion lobes underneath smoke canopy
                    for lobe in 0..10 {
                        let ang = lobe as f32 * std::f32::consts::TAU / 10.0;
                        let lp = Pos2::new(
                            cap_ctr.x + ang.cos() * cap_w * 0.64,
                            cap_ctr.y + ang.sin() * cap_h * 0.42 + tile * 0.08,
                        );
                        let lr = tile * (0.72 + 0.34 * rise);
                        painter.circle_filled(
                            lp,
                            lr * 0.85,
                            Color32::from_rgba_unmultiplied(249, 115, 22, (fire_a as f32 * 0.88) as u8),
                        );
                    }
                    // Crown incandescent apex + high billowing smoke dome
                    painter.circle_filled(
                        cap_ctr + Vec2::new(0.0, -cap_h * 0.48),
                        tile * (1.28 + 0.65 * rise),
                        Color32::from_rgba_unmultiplied(54, 56, 64, smoke_a),
                    );
                    painter.circle_filled(
                        cap_ctr + Vec2::new(-tile * 0.55, -cap_h * 0.36),
                        tile * (0.95 + 0.48 * rise),
                        Color32::from_rgba_unmultiplied(78, 82, 92, (smoke_a as f32 * 0.82) as u8),
                    );
                    painter.circle_filled(
                        cap_ctr + Vec2::new(tile * 0.55, -cap_h * 0.34),
                        tile * (0.92 + 0.45 * rise),
                        Color32::from_rgba_unmultiplied(72, 76, 86, (smoke_a as f32 * 0.82) as u8),
                    );
                    painter.circle_filled(
                        cap_ctr + Vec2::new(0.0, -cap_h * 0.14),
                        tile * (0.95 + 0.42 * rise),
                        Color32::from_rgba_unmultiplied(251, 146, 60, fire_a),
                    );
                    painter.circle_filled(
                        cap_ctr,
                        tile * (0.58 + 0.25 * rise),
                        Color32::from_rgba_unmultiplied(254, 249, 195, (fire_a as f32 * 0.9) as u8),
                    );
                }
                VisualTheme::Fantasy => {
                    // 1500 Medieval Fire Cataclysm: molten magma core, billowing soot plumes & streaking siege meteors
                    let smoke_rise = tile * (1.35 + 4.8 * prog);
                    for s_i in 0..14 {
                        let hash = ((s_i * 73856093) ^ 0x45d9f3b) & 0xff;
                        let frac = s_i as f32 / 13.0;
                        let drift_x = ((hash as f32 / 255.0) - 0.5) * tile * (1.6 + 2.8 * prog);
                        let puff_pos = Pos2::new(
                            center.x + drift_x,
                            center.y - smoke_rise * (0.14 + 0.92 * frac),
                        );
                        let puff_r = tile * (0.68 + 0.65 * prog) * (0.72 + 0.42 * (1.0 - frac));
                        painter.circle_filled(
                            puff_pos,
                            puff_r,
                            Color32::from_rgba_unmultiplied(44, 38, 36, (alpha as f32 * 0.82) as u8),
                        );
                        if frac < 0.58 {
                            painter.circle_filled(
                                puff_pos + Vec2::new(0.0, puff_r * 0.16),
                                puff_r * 0.58,
                                Color32::from_rgba_unmultiplied(234, 88, 12, (alpha as f32 * (0.88 - frac * 0.85)) as u8),
                            );
                        }
                    }
                    // Organic streaking flaming rock fragments & ember trails radiating asymmetrically
                    for b_i in 0..9 {
                        let ang = -2.65 + b_i as f32 * 0.62 + (b_i % 3) as f32 * 0.14;
                        let spd = 0.82 + ((b_i * 37) % 10) as f32 * 0.06;
                        let dist = tile * (0.6 + 2.75 * prog * spd);
                        let arc_y = -(4.0 * prog * (1.0 - prog)) * tile * (1.9 + 0.25 * (b_i % 3) as f32);
                        let tail_d = (dist - tile * 0.85).max(0.0);
                        let tail_p = center + Vec2::new(ang.cos() * tail_d, ang.sin() * tail_d * 0.48 + arc_y * 0.88);
                        let bp = center + Vec2::new(ang.cos() * dist, ang.sin() * dist * 0.48 + arc_y);
                        let br = (tile * 0.17 * (1.0 - prog * 0.45)).max(3.0);
                        painter.line_segment(
                            [tail_p, bp],
                            Stroke::new((br * 1.4).max(3.0), Color32::from_rgba_unmultiplied(249, 115, 22, (alpha as f32 * 0.72) as u8)),
                        );
                        painter.circle_filled(bp, br * 1.25, Color32::from_rgba_unmultiplied(253, 224, 71, alpha));
                        painter.circle_filled(bp, br * 0.78, Color32::from_rgb(76, 52, 42));
                    }
                }
            }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{MatchConfig, PlayerAction, TowerKind};
    use crate::sim::GameSim;

    #[test]
    fn screen_to_world_ignores_left_sidebar_on_shared_and_zoomed_boards() {
        let canvas = Rect::from_min_max(Pos2::ZERO, Pos2::new(1920.0, 840.0));
        for mode in [GameMode::TugOfWar, GameMode::Triumvirate, GameMode::CoopVsAi] {
            let mut sim = GameSim::new(MatchConfig {
                mode,
                theme: VisualTheme::SciFi,
                ..Default::default()
            });
            sim.players[0].gold = 5000;
            let snap = sim.snapshot();
            let xf = ArenaTransform::from_rect(
                &snap,
                canvas,
                PlayerId::P1,
                2.50,
                Vec2::new(-320.0, 0.0),
            );
            let left_z = xf.left_grid_zone.expect("shared mode has roster sidebar");
            assert!(
                xf.screen_to_world(left_z.center()).is_none(),
                "mode {:?}: left sidebar center must never project onto hidden zoomed arena",
                mode
            );
            let inside_sidebar = Pos2::new(left_z.right() - 4.0, canvas.center().y);
            assert!(xf.screen_to_world(inside_sidebar).is_none());
        }
    }

    #[test]
    fn zoomed_3d_tower_sprite_hit_works_near_triumvirate_sector_border() {
        let canvas = Rect::from_min_max(Pos2::ZERO, Pos2::new(1920.0, 840.0));
        let mut sim = GameSim::new(MatchConfig {
            mode: GameMode::Triumvirate,
            theme: VisualTheme::SciFi,
            ..Default::default()
        });
        sim.players[0].gold = 2000;
        let spot = crate::map::bot_candidate_spots_with_players(
            GameMode::Triumvirate,
            MapLayout::default(),
            3,
            PlayerId::P1,
        )
        .into_iter()
        .min_by(|a, b| (a.0 + a.1).total_cmp(&(b.0 + b.1)))
        .expect("at least one valid Triumvirate P1 spot");
        sim.apply_action(
            PlayerId::P1,
            PlayerAction::BuildTower {
                x: spot.0,
                y: spot.1,
                kind: TowerKind::Rapid,
            },
        )
        .expect("P1 can build near northern sector tip");
        let tower = sim.towers[0].clone();
        let snap = sim.snapshot();
        let xf = ArenaTransform::from_rect(&snap, canvas, PlayerId::P1, 2.80, Vec2::ZERO);
        let tile = xf.arena_tile(PlayerId::P1);
        let center = xf.world_to_screen(PlayerId::P1, tower.x, tower.y);

        // Clicking well up on the visible 3D turret canopy (~0.52 * tile above base pivot)
        let upper_turret_pt = Pos2::new(center.x, center.y - tile * 0.52);
        let world_at_pt = xf.screen_to_world(upper_turret_pt);
        let (hit_tid, hit_fid) =
            hit_test_owned_buildings(&snap, xf, upper_turret_pt, world_at_pt, true);
        assert_eq!(hit_tid, Some(tower.id));
        assert_eq!(hit_fid, None);

        // In active Build Mode, an adjacent valid spot >= 0.78 tiles away must NOT be stolen
        let adj_pt = xf.world_to_screen(PlayerId::P1, tower.x + 0.80, tower.y);
        let adj_world = xf.screen_to_world(adj_pt);
        let (adj_tid, _) = hit_test_owned_buildings(&snap, xf, adj_pt, adj_world, false);
        assert_eq!(adj_tid, None);
    }
}
