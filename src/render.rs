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
use crate::ui_kit::{draw_chamfer_panel, draw_icon, UiIcon, ACCENT_GOLD, BG_PANEL, BORDER_SUBTLE};

/// Global scale & ground-pivot constants measured by `tools/pack_all_tower_sheets.py`
/// and `tools/pack_citadels_portals.py` across all Blender PBR sprites.
const TOWER_SHEET_SCALE: f32 = 1.95;
const TOWER_ANCHOR_Y: f32 = 0.6994;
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
    pub selected_tower_id: Option<u32>,
    pub local_gold: i32,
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
    pub clicked_drop_id: Option<u32>,
    pub clicked_opponent: Option<PlayerId>,
    pub selected_tower_screen: Option<(Pos2, f32)>,
    pub right_clicked: bool,
    pub zoom_delta: f32,
    pub pan_delta: Vec2,
    pub reset_camera: bool,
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
    fn from_rect(sim: &SimSnapshot, rect: Rect, local_player: PlayerId, zoom: f32, pan: Vec2) -> Self {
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
        let (fit_origin, fit_tile) = Self::fit(main.shrink2(Vec2::new(12.0, 26.0)), size);
        let z = zoom.clamp(0.62, 1.95);
        let tile = (fit_tile * z).max(1.0);
        let origin = fit_origin + Self::project(size * 0.5) * (fit_tile - tile) + pan;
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
    Portal {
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

    // Theme-matched full-bleed isometric valley / deck backdrop covering the entire battlefield canvas!
    draw_green_valley_backdrop(&painter, rect, xf, sim.theme, assets);

    let hover_pos = response
        .hover_pos()
        .or(input.pointer_pos.filter(|pos| rect.contains(*pos)));
    let hovered_world = hover_pos.and_then(|p| xf.screen_to_world(p));
    out.hovered_world = hovered_world;
    if let Some((owner, wx, wy)) = hovered_world {
        if owner == xf.local_player {
            let hit_r_sq = (TOWER_RADIUS + 0.14).powi(2);
            out.hovered_tower_id = sim
                .towers
                .iter()
                .find(|t| t.owner == owner && ((t.x - wx).powi(2) + (t.y - wy).powi(2) <= hit_r_sq))
                .map(|t| t.id);
        }
    }

    // Mouse-wheel camera zoom & middle-drag (or Shift+drag) panning over the main arena
    let over_main = hover_pos.is_some_and(|p| xf.right_main_zone.map_or(rect.contains(p), |m| m.contains(p)));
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
        out.reset_camera = true;
    }

    if response.secondary_clicked() {
        out.right_clicked = true;
    }

    // Left observation sidebar framing in multi-arena modes (sleek dark tactical glass over terrain)
    if let (Some(left_z), Some(right_z)) = (xf.left_grid_zone, xf.right_main_zone) {
        let div_x = (left_z.right() + right_z.left()) * 0.5;
        painter.rect_filled(
            Rect::from_min_max(rect.min, Pos2::new(div_x, rect.bottom())),
            0.0,
            Color32::from_rgba_unmultiplied(8, 17, 26, 228),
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

    // 1. Draw Plateau, Grass Terrain Tiles, and Textured Stone Roads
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
            }
        }
        GameMode::TugOfWar => {
            draw_tug_board_base(&painter, xf, sim, assets, &pal);
        }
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
            let cy = TUG_ROWS as f32 * 0.5;
            for (side, x, accent) in [(0, 0.65, pal.p1_accent), (1, TUG_COLS as f32 - 0.65, pal.p2_accent)] {
                if let Some(p) = sim.players.iter().find(|p| p.id.tug_side() == side) {
                    items.push((
                        x + cy,
                        DepthItem::Citadel {
                            arena: PlayerId::P1,
                            wx: x,
                            wy: cy,
                            accent,
                            is_enemy_tint: side != xf.local_player.tug_side(),
                        },
                    ));
                    let _ = p;
                }
            }
        } else {
            let route = dual_waypoints(sim.layout, arena);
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
                    // Glowing cyan octagonal base highlight under the selected tower (Image 3 style)
                    let pulse = 0.94 + 0.06 * (sim.elapsed * 5.0).sin();
                    let oct = |rad: f32| -> Vec<Pos2> {
                        (0..8)
                            .map(|i| {
                                let a = i as f32 * std::f32::consts::FRAC_PI_4 + std::f32::consts::FRAC_PI_8;
                                Pos2::new(c.x + a.cos() * rad, c.y + a.sin() * rad * 0.48)
                            })
                            .collect()
                    };
                    painter.add(Shape::convex_polygon(
                        oct(t_tile * 0.76 * pulse),
                        Color32::from_rgba_unmultiplied(56, 206, 255, 42),
                        Stroke::new(3.6_f32, Color32::from_rgba_unmultiplied(14, 165, 255, 115)),
                    ));
                    painter.add(Shape::convex_polygon(
                        oct(t_tile * 0.68 * pulse),
                        Color32::from_rgba_unmultiplied(125, 232, 255, 34),
                        Stroke::new(2.0_f32, Color32::from_rgb(125, 238, 255)),
                    ));
                }
            }
        }

        // Render sorted sprites back-to-front (clip main arena outer pines cleanly to main zone)
        let zone_clip = if is_main {
            xf.right_main_zone.unwrap_or(rect)
        } else {
            rect
        };
        let arena_painter = painter.with_clip_rect(zone_clip);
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
                DepthItem::Tower {
                    tower,
                    is_selected,
                    in_overdrive,
                } => {
                    draw_tower(
                        &arena_painter,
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
                    draw_citadel(
                        &arena_painter,
                        c,
                        tile,
                        accent,
                        is_enemy_tint,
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
            }
        }
    }

    // 3. Projectiles & Visual Effects
    for proj in &sim.projectiles {
        if xf.arena_slot(proj.target_arena).is_none() {
            continue;
        }
        draw_projectile(&painter, xf, proj, sim.theme, &pal, sim.elapsed);
    }

    for eff in &sim.effects {
        draw_effect(&painter, xf, eff, sim.theme, &pal, sim.elapsed);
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
            let eff_range = stats.range * sim.players[arena.index()].effective_range_mult();
            let r_px = eff_range * tile;
            let cyan = Color32::from_rgb(76, 214, 255);
            // Glowing cyan attack-range circle (outer bloom halo + translucent fill + crisp cyan rim)
            painter.add(Shape::convex_polygon(
                ArenaTransform::ground_disk(center, r_px + 2.5),
                Color32::TRANSPARENT,
                Stroke::new(4.5_f32, Color32::from_rgba_unmultiplied(14, 165, 255, 72)),
            ));
            painter.add(Shape::convex_polygon(
                ArenaTransform::ground_disk(center, r_px),
                Color32::from_rgba_unmultiplied(56, 198, 255, 36),
                Stroke::new(2.1_f32, cyan),
            ));
            painter.add(Shape::convex_polygon(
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
                painter.line_segment([anchor_pt, lead_end], Stroke::new(1.6_f32, cyan));
                painter.circle_filled(anchor_pt, 5.2, Color32::from_rgba_unmultiplied(63, 212, 255, 85));
                painter.circle_filled(anchor_pt, 3.0, Color32::WHITE);
                draw_chamfer_panel(
                    &painter,
                    badge_rect,
                    7.0,
                    Color32::from_rgba_unmultiplied(10, 22, 38, 240),
                    cyan,
                    true,
                );
                draw_icon(
                    &painter,
                    Pos2::new(badge_rect.left() + 20.0, badge_rect.center().y),
                    18.0,
                    UiIcon::Crosshair,
                    cyan,
                );
                painter.text(
                    Pos2::new(badge_rect.left() + 38.0, badge_rect.top() + 13.0),
                    Align2::LEFT_CENTER,
                    "Радиус атаки",
                    FontId::proportional(11.0),
                    Color32::from_rgb(174, 212, 238),
                );
                painter.text(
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
            let tex = assets.unit_sprite(sim.theme, unit.kind);
            let sz = tex.size_vec2();
            let aspect = sz.y / (sz.x * 0.5).max(1.0);
            let w = unit_sprite_width(tile, unit.kind);
            let sprite_h = w * aspect;
            let bw = w.max(12.0);
            let bh = (tile * 0.095).clamp(2.5, 4.5);
            let bar_rect = Rect::from_center_size(
                Pos2::new(pos.x, pos.y - sprite_h * UNIT_ANCHOR_Y - 4.0),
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
        let cy = TUG_ROWS as f32 * 0.5;
        for (side, x, accent) in [(0, 0.65, pal.p1_accent), (1, TUG_COLS as f32 - 0.65, pal.p2_accent)] {
            if let Some(p) = sim.players.iter().find(|p| p.id.tug_side() == side) {
                let c = xf.world_to_screen(PlayerId::P1, x, cy);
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
            let w = tile * TOWER_SHEET_SCALE * 0.92;
            let rect = Rect::from_min_size(
                Pos2::new(center.x - w * 0.5, center.y - w * TOWER_ANCHOR_Y),
                Vec2::splat(w),
            );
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

fn draw_green_valley_backdrop(
    painter: &Painter,
    rect: Rect,
    xf: ArenaTransform,
    theme: VisualTheme,
    assets: &GameAssets,
) {
    // Epoch-specific isometric ground backdrop covering the entire battlefield canvas edge-to-edge
    let (center_col, mid_col, edge_col) = match theme {
        VisualTheme::SciFi => (
            Color32::from_rgb(186, 206, 232),
            Color32::from_rgb(138, 162, 194),
            Color32::from_rgb(86, 108, 140),
        ),
        VisualTheme::Fantasy => (
            Color32::from_rgb(168, 224, 128),
            Color32::from_rgb(120, 178, 96),
            Color32::from_rgb(78, 126, 72),
        ),
        VisualTheme::Military => (
            Color32::from_rgb(188, 194, 172),
            Color32::from_rgb(142, 148, 128),
            Color32::from_rgb(96, 102, 86),
        ),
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
    let mut mesh = Mesh::with_texture(assets.terrain_tex(theme).id());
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
        }
    }
    painter.add(Shape::mesh(mesh));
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
    // Perimeter valley props spaced cleanly outside back rims & below front cliff walls
    let step = 2.25_f32;
    let mut k = 0.5_f32;
    while k < bw - 0.3 {
        spots.push((k, -0.78));
        spots.push((k - 0.5, -2.35));
        k += step;
    }
    let mut k = 0.5_f32;
    while k < bh - 0.3 {
        spots.push((-0.78, k));
        spots.push((-2.35, k - 0.4));
        k += step;
    }
    let mut k = 0.8_f32;
    while k < bh - 0.8 {
        spots.push((bw + 1.48, k));
        spots.push((bw + 3.05, k + 0.5));
        k += step * 1.1;
    }
    let mut k = 0.8_f32;
    while k < bw - 0.8 {
        spots.push((k, bh + 1.48));
        spots.push((k + 0.5, bh + 3.05));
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
        if h % 4 == 0 {
            continue;
        }
        let jx = ((h % 100) as f32 / 100.0 - 0.5) * 0.42;
        let jy = (((h >> 8) % 100) as f32 / 100.0 - 0.5) * 0.42;
        let kind_idx = ((h >> 16) as usize) % 3;
        let scale = 0.78 + (((h >> 20) % 30) as f32) / 100.0;
        let flip = (h & 1) == 1;
        let px = wx + jx;
        let py = wy + jy;
        // Guard: keep clear of both the playable diamond and front cliff drop face!
        if px > -0.35 && px < bw + 1.05 && py > -0.35 && py < bh + 1.05 {
            continue;
        }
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

    // Two visible cliff / bulkhead faces extruded downward using epoch cliff texture
    for (idx, (a, b, top_shade, bot_shade)) in [
        (corners[1], corners[2], 210_u8, 106_u8),
        (corners[2], corners[3], 175_u8, 86_u8),
    ]
    .into_iter()
    .enumerate()
    {
        let mut cliff_mesh = Mesh::with_texture(assets.cliff_tex(sim.theme).id());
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
        let seam_col = match sim.theme {
            VisualTheme::SciFi => Color32::from_rgba_unmultiplied(56, 189, 248, 145),
            VisualTheme::Military => Color32::from_rgba_unmultiplied(28, 30, 26, 200),
            VisualTheme::Fantasy => Color32::from_rgba_unmultiplied(15, 22, 32, 160),
        };
        painter.add(Shape::closed_line(
            vec![a, b, b + drop, a + drop],
            Stroke::new(1.1_f32, seam_col),
        ));
    }

    // Diamond playable ground surface using epoch terrain texture
    let theme_tint = match sim.theme {
        VisualTheme::SciFi => (232_u8, 242_u8, 255_u8),
        VisualTheme::Fantasy => (222_u8, 255_u8, 186_u8),
        VisualTheme::Military => (236_u8, 238_u8, 222_u8),
    };
    let mut grass_mesh = Mesh::with_texture(assets.terrain_tex(sim.theme).id());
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
        if mode == GameMode::TugOfWar && !(1.2..=(TUG_COLS as f32 - 1.2)).contains(&wx) {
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
    if tile >= 12.0 {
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
    if tile >= 12.0 {
        let pulse_rail = 0.78 + 0.22 * (elapsed * 2.8).sin();
        painter.add(Shape::line(
            pts.clone(),
            Stroke::new(
                (tile * 0.14).clamp(2.4, 6.2),
                Color32::from_rgba_unmultiplied(38, 178, 255, (42.0 * pulse_rail) as u8),
            ),
        ));
        painter.add(Shape::line(
            pts.clone(),
            Stroke::new(
                (tile * 0.036).clamp(1.0, 1.8),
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

fn draw_citadel(
    painter: &Painter,
    center: Pos2,
    tile: f32,
    accent: Color32,
    is_enemy_tint: bool,
    tex: &TextureHandle,
    elapsed: f32,
) {
    // Ground contact shadow + pulsing defensive energy perimeter ring
    painter.add(Shape::convex_polygon(
        ArenaTransform::ground_disk(center + Vec2::new(tile * 0.12, tile * 0.16), tile * 1.06),
        Color32::from_rgba_unmultiplied(0, 0, 0, 120),
        Stroke::NONE,
    ));
    let pulse = 0.68 + 0.32 * (elapsed * 3.0).sin();
    painter.add(Shape::convex_polygon(
        ArenaTransform::ground_disk(center, tile * 1.14),
        Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), (42.0 * pulse) as u8),
        Stroke::new((tile * 0.048).clamp(1.2, 2.4), accent),
    ));

    // Monumental AAA 3D Blender Citadel anchored precisely on ground center
    let w = tile * CITADEL_SHEET_SCALE;
    let rect = Rect::from_min_size(
        Pos2::new(center.x - w * 0.5, center.y - w * CITADEL_ANCHOR_Y),
        Vec2::splat(w),
    );
    let tint = if is_enemy_tint {
        Color32::from_rgb(255, 175, 175)
    } else {
        Color32::WHITE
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
        accent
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

    let scale_lv = match tower.level {
        1 => 0.92,
        2 => 0.96,
        3 => 1.00,
        4 => 1.05,
        _ => 1.10,
    };
    let recoil_bob = if tower.muzzle_flash > 0.0 { 1.8 } else { 0.0 };
    let tint = if is_selected {
        Color32::from_rgb(245, 250, 255)
    } else {
        Color32::WHITE
    };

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
    let sheet = assets.iso_tower_sheet(theme, tower.kind);
    painter.image(sheet.id(), rect, uv, tint);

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
    let col = pal.tower_colors[proj.kind.index()];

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
