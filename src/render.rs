use eframe::egui::epaint::{Mesh, Vertex};
use eframe::egui::{
    self, Align2, Color32, FontId, Painter, Pos2, Rect, Sense, Shape, Stroke, TextureHandle, Vec2,
};

use crate::assets::GameAssets;
use crate::map::{
    check_free_placement, dist_to_roads, dual_waypoints, sample_path, tug_waypoints, DUAL_COLS,
    DUAL_ROWS, ROAD_CLEARANCE, TOWER_RADIUS, TUG_COLS, TUG_ROWS,
};
use crate::model::{
    EffectKind, EnemyUnit, FloatingKind, GameMode, PlayerId, SimSnapshot, Tower, TowerKind,
};
use crate::neon_ui::draw_corner_brackets;
use crate::theme::{ThemePalette, VisualTheme};

pub struct CanvasInput {
    pub local_player: PlayerId,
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
    pub right_clicked: bool,
}

#[derive(Clone, Copy)]
struct ArenaTransform {
    mode: GameMode,
    tile: f32,
    p1_origin: Pos2,
    p2_origin: Pos2,
}

impl ArenaTransform {
    fn from_rect(mode: GameMode, rect: Rect) -> Self {
        match mode {
            GameMode::PvpSend | GameMode::RaceSurvival => {
                let pad = 12.0;
                let avail_w = (rect.width() - pad * 2.0).max(200.0);
                let avail_h = (rect.height() - pad * 2.0 - 28.0).max(160.0);
                let tile = (avail_w / 20.9).min(avail_h / (DUAL_ROWS as f32)).max(14.0);
                let gap = tile * 0.9;
                let arena_w = tile * (DUAL_COLS as f32);
                let arena_h = tile * (DUAL_ROWS as f32);
                let total_w = arena_w * 2.0 + gap;
                let start_x = rect.center().x - total_w * 0.5;
                let start_y = rect.center().y - arena_h * 0.5 + 10.0;
                Self {
                    mode,
                    tile,
                    p1_origin: Pos2::new(start_x, start_y),
                    p2_origin: Pos2::new(start_x + arena_w + gap, start_y),
                }
            }
            GameMode::TugOfWar => {
                let pad = 12.0;
                let avail_w = (rect.width() - pad * 2.0).max(260.0);
                let avail_h = (rect.height() - pad * 2.0 - 28.0).max(160.0);
                let tile = (avail_w / (TUG_COLS as f32))
                    .min(avail_h / (TUG_ROWS as f32))
                    .max(14.0);
                let board_w = tile * (TUG_COLS as f32);
                let board_h = tile * (TUG_ROWS as f32);
                let origin = Pos2::new(
                    rect.center().x - board_w * 0.5,
                    rect.center().y - board_h * 0.5 + 10.0,
                );
                Self {
                    mode,
                    tile,
                    p1_origin: origin,
                    p2_origin: origin,
                }
            }
        }
    }

    fn world_to_screen(&self, arena: PlayerId, wx: f32, wy: f32) -> Pos2 {
        let origin = match self.mode {
            GameMode::TugOfWar => self.p1_origin,
            _ => match arena {
                PlayerId::P1 => self.p1_origin,
                PlayerId::P2 => self.p2_origin,
            },
        };
        Pos2::new(origin.x + wx * self.tile, origin.y + wy * self.tile)
    }

    fn screen_to_world(&self, pos: Pos2) -> Option<(PlayerId, f32, f32)> {
        match self.mode {
            GameMode::TugOfWar => {
                let wx = (pos.x - self.p1_origin.x) / self.tile;
                let wy = (pos.y - self.p1_origin.y) / self.tile;
                if wx >= 0.0 && wx < TUG_COLS as f32 && wy >= 0.0 && wy < TUG_ROWS as f32 {
                    let owner = if wx <= 9.0 { PlayerId::P1 } else { PlayerId::P2 };
                    Some((owner, wx, wy))
                } else {
                    None
                }
            }
            _ => {
                for &(arena, origin) in &[
                    (PlayerId::P1, self.p1_origin),
                    (PlayerId::P2, self.p2_origin),
                ] {
                    let wx = (pos.x - origin.x) / self.tile;
                    let wy = (pos.y - origin.y) / self.tile;
                    if wx >= 0.0 && wx < DUAL_COLS as f32 && wy >= 0.0 && wy < DUAL_ROWS as f32 {
                        return Some((arena, wx, wy));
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

    // Rich animated outer backdrop with subtle neon ambient glows
    painter.rect_filled(rect, 0.0, pal.bg_outer);
    let pulse = 0.5 + 0.5 * (input.ui_time * 1.4).sin();
    let glow_r = rect.height() * 0.55;
    painter.circle_filled(
        Pos2::new(rect.left() + rect.width() * 0.22, rect.center().y),
        glow_r,
        Color32::from_rgba_unmultiplied(pal.p1_accent.r(), pal.p1_accent.g(), pal.p1_accent.b(), (10.0 + pulse * 10.0) as u8),
    );
    painter.circle_filled(
        Pos2::new(rect.right() - rect.width() * 0.22, rect.center().y),
        glow_r,
        Color32::from_rgba_unmultiplied(pal.p2_accent.r(), pal.p2_accent.g(), pal.p2_accent.b(), (10.0 + (1.0 - pulse) * 10.0) as u8),
    );

    let xf = ArenaTransform::from_rect(sim.mode, rect);
    let hover_pos = response.hover_pos().or(input.pointer_pos);
    let hovered_world = hover_pos.and_then(|p| xf.screen_to_world(p));
    out.hovered_world = hovered_world;

    if response.secondary_clicked() {
        out.right_clicked = true;
    }

    // 1. Draw Map Boards & Rich Continuous Terrain (no grid!)
    match sim.mode {
        GameMode::PvpSend | GameMode::RaceSurvival => {
            draw_dual_board(
                &painter,
                xf,
                PlayerId::P1,
                sim,
                assets,
                &pal,
                input.local_player == PlayerId::P1,
            );
            draw_dual_board(
                &painter,
                xf,
                PlayerId::P2,
                sim,
                assets,
                &pal,
                input.local_player == PlayerId::P2,
            );
        }
        GameMode::TugOfWar => {
            draw_tug_board(&painter, xf, sim, assets, &pal, input.local_player);
        }
    }

    // 2. Selected Tower Range Highlight
    if let Some(sel_id) = input.selected_tower_id {
        if let Some(t) = sim.towers.iter().find(|t| t.id == sel_id) {
            let center = xf.world_to_screen(t.owner, t.x, t.y);
            let stats = t.kind.stats(t.level);
            let r_px = stats.range * xf.tile;
            let col = pal.tower_colors[t.kind.index()];
            painter.circle_filled(
                center,
                r_px,
                Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 28),
            );
            painter.circle_stroke(center, r_px, Stroke::new(2.0_f32, col));
        }
    }

    // 3. Towers (Unique Sprites + Level Aura + Rotating Turrets!)
    for tower in &sim.towers {
        let is_selected = input.selected_tower_id == Some(tower.id);
        draw_tower(&painter, xf, tower, sim.theme, &pal, assets, is_selected, sim.elapsed);
    }

    // 4. Units (Oriented Sprites along path + HP & Slow aura)
    for unit in &sim.units {
        draw_unit(&painter, xf, unit, sim.theme, &pal, assets);
    }

    // 5. Styled Projectiles
    for proj in &sim.projectiles {
        draw_projectile(&painter, xf, proj, sim.theme, &pal);
    }

    // 6. Visual Effects
    for eff in &sim.effects {
        draw_effect(&painter, xf, eff, &pal);
    }

    // 7. Floating Texts
    for ft in &sim.floating_texts {
        let pos = xf.world_to_screen(ft.arena, ft.x, ft.y);
        let alpha = ((ft.ttl.min(0.6) / 0.6) * 255.0) as u8;
        let col = match ft.kind {
            FloatingKind::Gold => Color32::from_rgba_unmultiplied(250, 204, 21, alpha),
            FloatingKind::Damage => Color32::from_rgba_unmultiplied(248, 113, 113, alpha),
            FloatingKind::Info => Color32::from_rgba_unmultiplied(125, 211, 252, alpha),
        };
        painter.text(
            pos + Vec2::new(1.0, 1.0),
            Align2::CENTER_CENTER,
            &ft.text,
            FontId::proportional((xf.tile * 0.34).clamp(11.0, 16.0)),
            Color32::from_rgba_unmultiplied(0, 0, 0, alpha / 2),
        );
        painter.text(
            pos,
            Align2::CENTER_CENTER,
            &ft.text,
            FontId::proportional((xf.tile * 0.34).clamp(11.0, 16.0)),
            col,
        );
    }

    // 8. Free-Placement Hover / Drag Ghost Preview (rendered ON TOP so always clearly visible!)
    if let (Some(build_kind), Some((h_owner, wx, wy))) = (input.active_build, hovered_world) {
        let center = xf.world_to_screen(h_owner, wx, wy);
        let footprint_r = TOWER_RADIUS * xf.tile;
        let affordable = input.local_gold >= build_kind.build_cost();
        let placement_res = if h_owner != input.local_player {
            Err("Территория соперника!")
        } else {
            check_free_placement(sim.mode, h_owner, wx, wy, &sim.towers)
        };
        let is_valid = placement_res.is_ok() && affordable;
        let ring_col = if is_valid {
            Color32::from_rgb(74, 222, 128)
        } else {
            Color32::from_rgb(248, 113, 113)
        };

        // Range circle
        let stats = build_kind.stats(1);
        let r_px = stats.range * xf.tile;
        painter.circle_filled(
            center,
            r_px,
            Color32::from_rgba_unmultiplied(ring_col.r(), ring_col.g(), ring_col.b(), 22),
        );
        painter.circle_stroke(
            center,
            r_px,
            Stroke::new(1.6_f32, Color32::from_rgba_unmultiplied(ring_col.r(), ring_col.g(), ring_col.b(), 170)),
        );

        // Circular footprint
        painter.circle_filled(
            center,
            footprint_r,
            Color32::from_rgba_unmultiplied(ring_col.r(), ring_col.g(), ring_col.b(), 70),
        );
        painter.circle_stroke(center, footprint_r, Stroke::new(2.2_f32, ring_col));

        // Ghost tower sprite
        let ghost_tint = if is_valid {
            Color32::from_rgba_unmultiplied(255, 255, 255, 200)
        } else {
            Color32::from_rgba_unmultiplied(255, 110, 110, 160)
        };
        draw_rotated_texture(
            &painter,
            assets.tower_icon(sim.theme, build_kind),
            center,
            Vec2::splat(xf.tile * 0.92),
            0.0,
            ghost_tint,
        );

        // Clear status pill above cursor when invalid
        if let Err(reason) = placement_res {
            painter.text(
                center - Vec2::new(0.0, footprint_r + 12.0),
                Align2::CENTER_CENTER,
                reason,
                FontId::proportional(11.5),
                Color32::from_rgb(252, 165, 165),
            );
        } else if !affordable {
            painter.text(
                center - Vec2::new(0.0, footprint_r + 12.0),
                Align2::CENTER_CENTER,
                "Недостаточно золота",
                FontId::proportional(11.5),
                Color32::from_rgb(252, 165, 165),
            );
        }
    }

    // 9. Handle Click
    if response.clicked() {
        if let Some((owner, wx, wy)) = hovered_world {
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

    out
}

fn draw_dual_board(
    painter: &Painter,
    xf: ArenaTransform,
    arena: PlayerId,
    sim: &SimSnapshot,
    assets: &GameAssets,
    pal: &ThemePalette,
    is_local: bool,
) {
    let origin = match arena {
        PlayerId::P1 => xf.p1_origin,
        PlayerId::P2 => xf.p2_origin,
    };
    let board_rect = Rect::from_min_size(
        origin,
        Vec2::new(xf.tile * DUAL_COLS as f32, xf.tile * DUAL_ROWS as f32),
    );
    // Subtle outer frame shadow
    painter.rect_filled(
        board_rect.expand(4.0),
        8.0,
        Color32::from_rgba_unmultiplied(0, 0, 0, 90),
    );
    painter.rect_filled(board_rect, 6.0, pal.board_bg);

    // Arena Header Tag
    let p_state = &sim.players[arena.index()];
    let accent = if arena == PlayerId::P1 {
        pal.p1_accent
    } else {
        pal.p2_accent
    };
    let badge = if is_local {
        format!("▶ {} (ВАША БАЗА)", p_state.name)
    } else {
        format!("{} (ПРОТИВНИК)", p_state.name)
    };
    painter.text(
        Pos2::new(board_rect.center().x, board_rect.top() - 14.0),
        Align2::CENTER_CENTER,
        badge,
        FontId::proportional(14.0),
        accent,
    );

    // Continuous natural terrain (NO square grid!)
    draw_continuous_terrain(
        painter,
        xf,
        sim.mode,
        arena,
        DUAL_COLS as f32,
        DUAL_ROWS as f32,
        sim.theme,
        pal,
        sim.elapsed,
    );

    // Road polyline
    let wps = dual_waypoints(arena);
    draw_road_polyline(painter, xf, arena, &wps, sim.theme, pal, sim.elapsed);

    // Animated Spawn Vortex Portal
    let spawn = xf.world_to_screen(arena, wps[0].0, wps[0].1);
    draw_spawn_portal(painter, spawn, xf.tile * 0.34, sim.elapsed);

    // Detailed Citadel Sprite
    let base = wps.last().copied().unwrap_or((8.5, 8.5));
    let base_pos = xf.world_to_screen(arena, base.0, base.1);
    draw_citadel(
        painter,
        base_pos,
        xf.tile * 0.96,
        accent,
        p_state.hp,
        p_state.max_hp,
        assets.citadel(sim.theme),
    );

    // Animated neon arena border
    if is_local {
        let pulse = 0.6 + 0.4 * (sim.elapsed * 2.8).sin();
        painter.rect_stroke(
            board_rect.expand(3.0),
            9.0_f32,
            Stroke::new(4.0_f32, Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), (38.0 * pulse) as u8)),
        );
        painter.rect_stroke(board_rect, 6.0_f32, Stroke::new(2.4_f32, accent));
        draw_corner_brackets(painter, board_rect, 16.0, accent);
    } else {
        painter.rect_stroke(board_rect, 6.0_f32, Stroke::new(1.5_f32, pal.panel_border));
    }
}

fn draw_tug_board(
    painter: &Painter,
    xf: ArenaTransform,
    sim: &SimSnapshot,
    assets: &GameAssets,
    pal: &ThemePalette,
    local_player: PlayerId,
) {
    let origin = xf.p1_origin;
    let board_rect = Rect::from_min_size(
        origin,
        Vec2::new(xf.tile * TUG_COLS as f32, xf.tile * TUG_ROWS as f32),
    );
    painter.rect_filled(
        board_rect.expand(4.0),
        8.0,
        Color32::from_rgba_unmultiplied(0, 0, 0, 90),
    );
    painter.rect_filled(board_rect, 6.0, pal.board_bg);

    let p1 = &sim.players[0];
    let p2 = &sim.players[1];
    let p1_label = if local_player == PlayerId::P1 {
        format!("▶ {} (ВЫ — ЛЕВАЯ БАЗА)", p1.name)
    } else {
        format!("{} (ЛЕВАЯ БАЗА)", p1.name)
    };
    let p2_label = if local_player == PlayerId::P2 {
        format!("▶ {} (ВЫ — ПРАВАЯ БАЗА)", p2.name)
    } else {
        format!("{} (ПРАВАЯ БАЗА)", p2.name)
    };
    painter.text(
        Pos2::new(origin.x + xf.tile * 4.5, board_rect.top() - 14.0),
        Align2::CENTER_CENTER,
        p1_label,
        FontId::proportional(13.5),
        pal.p1_accent,
    );
    painter.text(
        Pos2::new(origin.x + xf.tile * 13.5, board_rect.top() - 14.0),
        Align2::CENTER_CENTER,
        p2_label,
        FontId::proportional(13.5),
        pal.p2_accent,
    );

    // Continuous TugOfWar terrain (NO square grid!) + subtle territory shading
    let p1_half = Rect::from_min_size(origin, Vec2::new(xf.tile * 9.0, xf.tile * TUG_ROWS as f32));
    let p2_half = Rect::from_min_size(
        Pos2::new(origin.x + xf.tile * 9.0, origin.y),
        Vec2::new(xf.tile * 9.0, xf.tile * TUG_ROWS as f32),
    );
    painter.rect_filled(
        p1_half,
        0.0,
        if local_player == PlayerId::P1 {
            blend_tint(pal.tile_even, pal.p1_accent, 0.06)
        } else {
            pal.tile_even
        },
    );
    painter.rect_filled(
        p2_half,
        0.0,
        if local_player == PlayerId::P2 {
            blend_tint(pal.tile_even, pal.p2_accent, 0.06)
        } else {
            pal.tile_odd
        },
    );
    // Citadel zones
    let c1_zone = Rect::from_min_size(origin, Vec2::new(xf.tile * 1.0, xf.tile * TUG_ROWS as f32));
    let c2_zone = Rect::from_min_size(
        Pos2::new(origin.x + xf.tile * 17.0, origin.y),
        Vec2::new(xf.tile * 1.0, xf.tile * TUG_ROWS as f32),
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

    draw_continuous_terrain(
        painter,
        xf,
        sim.mode,
        PlayerId::P1,
        TUG_COLS as f32,
        TUG_ROWS as f32,
        sim.theme,
        pal,
        sim.elapsed,
    );

    for lane in 0..=1u8 {
        let wps = tug_waypoints(lane, PlayerId::P2);
        draw_road_polyline(painter, xf, PlayerId::P1, &wps, sim.theme, pal, sim.elapsed);
    }

    let mid_x = origin.x + 9.0 * xf.tile;
    painter.line_segment(
        [Pos2::new(mid_x, origin.y), Pos2::new(mid_x, board_rect.bottom())],
        Stroke::new(2.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 95)),
    );

    painter.text(
        Pos2::new(mid_x, origin.y + xf.tile * 2.15),
        Align2::CENTER_CENTER,
        "▲ ВЕРХНЯЯ ЛИНИЯ",
        FontId::proportional(11.5),
        Color32::from_rgba_unmultiplied(241, 245, 249, 180),
    );
    painter.text(
        Pos2::new(mid_x, origin.y + xf.tile * 7.85),
        Align2::CENTER_CENTER,
        "▼ НИЖНЯЯ ЛИНИЯ",
        FontId::proportional(11.5),
        Color32::from_rgba_unmultiplied(241, 245, 249, 180),
    );

    let c1_pos = xf.world_to_screen(PlayerId::P1, 0.5, 5.0);
    let c2_pos = xf.world_to_screen(PlayerId::P1, 17.5, 5.0);
    let cit_tex = assets.citadel(sim.theme);
    draw_citadel(painter, c1_pos, xf.tile * 1.15, pal.p1_accent, p1.hp, p1.max_hp, cit_tex);
    draw_citadel(painter, c2_pos, xf.tile * 1.15, pal.p2_accent, p2.hp, p2.max_hp, cit_tex);

    let accent = if local_player == PlayerId::P1 {
        pal.p1_accent
    } else {
        pal.p2_accent
    };
    let pulse = 0.6 + 0.4 * (sim.elapsed * 2.6).sin();
    painter.rect_stroke(
        board_rect.expand(3.0),
        9.0_f32,
        Stroke::new(3.5_f32, Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), (32.0 * pulse) as u8)),
    );
    painter.rect_stroke(board_rect, 6.0_f32, Stroke::new(2.0_f32, pal.panel_border));
    draw_corner_brackets(painter, board_rect, 16.0, accent);
}

fn draw_continuous_terrain(
    painter: &Painter,
    xf: ArenaTransform,
    mode: GameMode,
    arena: PlayerId,
    width_units: f32,
    height_units: f32,
    theme: VisualTheme,
    pal: &ThemePalette,
    elapsed: f32,
) {
    // Soft organic terrain patches & scattered props avoiding the road
    let count = (width_units * 3.5) as i32;
    for i in 0..count {
        let seed1 = (i.wrapping_mul(2654435761_u32 as i32)).wrapping_add(1013904223);
        let seed2 = (i.wrapping_mul(1597334677)).wrapping_add(3812015801_u32 as i32);
        let u1 = ((seed1.unsigned_abs() % 1000) as f32) / 1000.0;
        let u2 = ((seed2.unsigned_abs() % 1000) as f32) / 1000.0;

        let wx = 0.55 + u1 * (width_units - 1.1);
        let wy = 0.55 + u2 * (height_units - 1.1);
        let pos = xf.world_to_screen(arena, wx, wy);

        // Soft terrain glade/dune patch
        if i % 3 == 0 {
            let patch_r = xf.tile * (0.65 + (i % 4) as f32 * 0.25);
            let patch_col = match theme {
                VisualTheme::Fantasy => Color32::from_rgba_unmultiplied(46, 86, 42, 48),
                VisualTheme::SciFi => Color32::from_rgba_unmultiplied(24, 38, 66, 52),
                VisualTheme::Military => Color32::from_rgba_unmultiplied(64, 72, 54, 48),
            };
            painter.circle_filled(pos, patch_r, patch_col);
        }

        // Props only outside road clearance
        if dist_to_roads(mode, arena, wx, wy) < ROAD_CLEARANCE + 0.12 {
            continue;
        }
        if mode == GameMode::TugOfWar && !(1.2..=16.8).contains(&wx) {
            continue;
        }

        let prop_kind = i % 7;
        match theme {
            VisualTheme::Fantasy => {
                if prop_kind == 0 || prop_kind == 3 {
                    // Tree / bush cluster
                    let r = xf.tile * 0.16;
                    painter.circle_filled(pos + Vec2::new(2.0, 2.0), r * 1.1, Color32::from_rgba_unmultiplied(0, 0, 0, 55));
                    painter.circle_filled(pos, r, Color32::from_rgb(30, 82, 40));
                    painter.circle_filled(pos - Vec2::new(2.0, 2.0), r * 0.65, Color32::from_rgb(56, 126, 62));
                } else if prop_kind == 2 {
                    // Mossy stones
                    painter.circle_filled(pos, xf.tile * 0.06, Color32::from_rgb(108, 114, 102));
                    painter.circle_filled(pos + Vec2::new(5.0, 3.0), xf.tile * 0.04, Color32::from_rgb(138, 144, 132));
                } else if prop_kind == 5 {
                    // Flickering torch
                    let pulse = 1.0 + 0.16 * (elapsed * 6.0 + i as f32).sin();
                    painter.circle_filled(pos, xf.tile * 0.15 * pulse, Color32::from_rgba_unmultiplied(249, 115, 22, 42));
                    painter.circle_filled(pos, xf.tile * 0.05, Color32::from_rgb(253, 224, 71));
                }
            }
            VisualTheme::SciFi => {
                if prop_kind == 1 || prop_kind == 4 {
                    let s = xf.tile * 0.24;
                    let col = Color32::from_rgba_unmultiplied(56, 189, 248, 38);
                    painter.line_segment([pos, pos + Vec2::new(s, 0.0)], Stroke::new(1.2_f32, col));
                    painter.line_segment([pos + Vec2::new(s, 0.0), pos + Vec2::new(s, s * 0.7)], Stroke::new(1.2_f32, col));
                    painter.circle_filled(pos + Vec2::new(s, s * 0.7), 2.0, Color32::from_rgba_unmultiplied(56, 189, 248, 68));
                }
            }
            VisualTheme::Military => {
                if prop_kind == 1 || prop_kind == 5 {
                    let r = Rect::from_center_size(pos, Vec2::new(xf.tile * 0.22, xf.tile * 0.10));
                    painter.rect_filled(r, 2.0, Color32::from_rgba_unmultiplied(154, 138, 102, 72));
                } else if prop_kind == 3 {
                    painter.circle_stroke(
                        pos,
                        xf.tile * 0.20,
                        Stroke::new(0.9_f32, Color32::from_rgba_unmultiplied(pal.grid_line.r(), pal.grid_line.g(), pal.grid_line.b(), 35)),
                    );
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
    let pts: Vec<Pos2> = wps
        .iter()
        .map(|&(x, y)| xf.world_to_screen(arena, x, y))
        .collect();
    if pts.len() < 2 {
        return;
    }

    // Drop shadow / curb
    painter.add(Shape::line(
        pts.clone(),
        Stroke::new(xf.tile * 0.90, Color32::from_rgba_unmultiplied(0, 0, 0, 85)),
    ));
    painter.add(Shape::line(
        pts.clone(),
        Stroke::new(xf.tile * 0.84, pal.road_outer),
    ));
    painter.add(Shape::line(
        pts.clone(),
        Stroke::new(xf.tile * 0.64, pal.road_inner),
    ));

    // Animated directional flow markers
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
        let steps = (len / 1.1).floor() as i32;
        for s in 0..=steps {
            let t = ((s as f32 + phase) / (steps as f32 + 1.0)).clamp(0.0, 1.0);
            let p = xf.world_to_screen(arena, w[0].0 + dx * t, w[0].1 + dy * t);
            match theme {
                VisualTheme::SciFi => {
                    let tip = p + dir * (xf.tile * 0.12);
                    let l = p - dir * (xf.tile * 0.06) + perp * (xf.tile * 0.10);
                    let r = p - dir * (xf.tile * 0.06) - perp * (xf.tile * 0.10);
                    painter.line_segment([l, tip], Stroke::new(1.6_f32, pal.road_marking));
                    painter.line_segment([r, tip], Stroke::new(1.6_f32, pal.road_marking));
                }
                VisualTheme::Military => {
                    let a = p - dir * (xf.tile * 0.12);
                    let b = p + dir * (xf.tile * 0.12);
                    painter.line_segment([a, b], Stroke::new(2.2_f32, pal.road_marking));
                }
                VisualTheme::Fantasy => {
                    painter.circle_filled(p, xf.tile * 0.06, pal.road_marking);
                }
            }
        }
    }
}

fn draw_spawn_portal(painter: &Painter, center: Pos2, radius: f32, elapsed: f32) {
    let pulse = 1.0 + 0.12 * (elapsed * 4.5).sin();
    painter.circle_filled(
        center,
        radius * 1.25 * pulse,
        Color32::from_rgba_unmultiplied(245, 158, 11, 55),
    );
    painter.circle_filled(center, radius * 0.85, Color32::from_rgb(180, 83, 9));
    painter.circle_stroke(
        center,
        radius * 0.95,
        Stroke::new(2.2_f32, Color32::from_rgb(253, 224, 71)),
    );
    painter.circle_filled(center, radius * 0.42, Color32::from_rgb(254, 240, 138));
}

fn draw_citadel(
    painter: &Painter,
    center: Pos2,
    size_px: f32,
    accent: Color32,
    hp: i32,
    max_hp: i32,
    tex: &TextureHandle,
) {
    painter.circle_filled(
        center,
        size_px * 0.56,
        Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 45),
    );
    draw_rotated_texture(painter, tex, center, Vec2::splat(size_px), 0.0, Color32::WHITE);
    painter.circle_stroke(center, size_px * 0.49, Stroke::new(2.0_f32, accent));

    // HP badge below/above citadel
    let bw = size_px * 1.05;
    let bh = 13.0;
    let bar_rect = Rect::from_center_size(
        center - Vec2::new(0.0, size_px * 0.56 + 6.0),
        Vec2::new(bw, bh),
    );
    painter.rect_filled(bar_rect, 3.0, Color32::from_rgb(12, 16, 24));
    let frac = (hp.max(0) as f32 / max_hp.max(1) as f32).clamp(0.0, 1.0);
    painter.rect_filled(
        Rect::from_min_size(bar_rect.min + Vec2::splat(1.5), Vec2::new((bw - 3.0) * frac, bh - 3.0)),
        2.0,
        accent,
    );
    painter.rect_stroke(bar_rect, 3.0, Stroke::new(1.0_f32, Color32::from_rgb(203, 213, 225)));
    painter.text(
        bar_rect.center(),
        Align2::CENTER_CENTER,
        format!("{}", hp),
        FontId::proportional(10.5),
        Color32::WHITE,
    );
}

fn draw_tower(
    painter: &Painter,
    xf: ArenaTransform,
    tower: &Tower,
    theme: VisualTheme,
    pal: &ThemePalette,
    assets: &GameAssets,
    is_selected: bool,
    elapsed: f32,
) {
    let center = xf.world_to_screen(tower.owner, tower.x, tower.y);
    let owner_col = if tower.owner == PlayerId::P1 {
        pal.p1_accent
    } else {
        pal.p2_accent
    };

    // Upgrade aura & selection ring
    if tower.level >= 2 {
        let ring_col = if tower.level >= 3 {
            Color32::from_rgba_unmultiplied(250, 204, 21, 180)
        } else {
            Color32::from_rgba_unmultiplied(186, 230, 253, 140)
        };
        painter.circle_stroke(center, xf.tile * 0.45, Stroke::new(1.8_f32, ring_col));
    }
    if is_selected {
        let pulse = 1.0 + 0.06 * (elapsed * 6.0).sin();
        painter.circle_stroke(
            center,
            xf.tile * 0.50 * pulse,
            Stroke::new(2.4_f32, Color32::WHITE),
        );
    }

    // 1. Unique Base Sprite
    let base_size = Vec2::splat(xf.tile * 0.94);
    draw_rotated_texture(
        painter,
        assets.tower_base(theme, tower.kind),
        center,
        base_size,
        0.0,
        Color32::WHITE,
    );

    // Subtle owner corner dot/border cue
    painter.circle_stroke(
        center,
        xf.tile * 0.42,
        Stroke::new(1.2_f32, Color32::from_rgba_unmultiplied(owner_col.r(), owner_col.g(), owner_col.b(), 140)),
    );

    // 2. Unique Turret / Spire Sprite (rotated or gently spinning aura)
    let scale_lv = match tower.level {
        1 => 0.90,
        2 => 0.96,
        _ => 1.03,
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
        Vec2::splat(xf.tile * scale_lv),
        turret_angle,
        Color32::WHITE,
    );

    // 3. Muzzle flash on shot
    if tower.muzzle_flash > 0.0 {
        let dir = Vec2::new(tower.angle.cos(), tower.angle.sin());
        let tip = center + dir * (xf.tile * 0.36);
        let flash_col = pal.tower_colors[tower.kind.index()];
        painter.circle_filled(
            tip,
            xf.tile * 0.19,
            Color32::from_rgba_unmultiplied(flash_col.r(), flash_col.g(), flash_col.b(), 150),
        );
        painter.circle_filled(tip, xf.tile * 0.10, Color32::from_rgb(255, 252, 210));
    }

    // 4. Crisp Level Stars below tower
    for lv in 0..tower.level {
        let offset_x = (lv as f32 - (tower.level as f32 - 1.0) * 0.5) * 7.5;
        let pip = Pos2::new(center.x + offset_x, center.y + xf.tile * 0.40);
        painter.circle_filled(pip, 3.2, Color32::from_rgb(15, 23, 42));
        painter.circle_filled(pip, 2.3, Color32::from_rgb(250, 204, 21));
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
    let pos = xf.world_to_screen(unit.target_player, unit.x, unit.y);
    let r = unit.radius * xf.tile;

    // Facing angle along path
    let pts = match xf.mode {
        GameMode::TugOfWar => tug_waypoints(unit.lane, unit.target_player),
        _ => dual_waypoints(unit.target_player),
    };
    let (nx, ny, _) = sample_path(&pts, unit.path_dist + 0.18);
    let angle = (ny - unit.y).atan2(nx - unit.x);

    // Subtle theme unit glow halo
    let u_col = pal.unit_colors[unit.kind.index()];
    painter.circle_filled(
        pos,
        r * 1.15,
        Color32::from_rgba_unmultiplied(u_col.r(), u_col.g(), u_col.b(), 36),
    );

    // Slow frost aura
    if unit.slow_timer > 0.0 {
        painter.circle_filled(
            pos,
            r * 1.4,
            Color32::from_rgba_unmultiplied(96, 165, 250, 50),
        );
        painter.circle_stroke(
            pos,
            r * 1.38,
            Stroke::new(1.8_f32, Color32::from_rgb(125, 211, 252)),
        );
    }

    // TugOfWar ownership ring
    if xf.mode == GameMode::TugOfWar {
        let team_col = if unit.target_player == PlayerId::P2 {
            pal.p1_accent
        } else {
            pal.p2_accent
        };
        painter.circle_stroke(pos, r * 1.25, Stroke::new(1.8_f32, team_col));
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

    // HP Bar
    if unit.hp < unit.max_hp || unit.kind == crate::model::UnitKind::Boss || unit.kind == crate::model::UnitKind::Tank {
        let bw = (r * 2.5).max(18.0);
        let bh = 4.5;
        let bar_rect = Rect::from_center_size(pos - Vec2::new(0.0, r * 1.35 + 4.0), Vec2::new(bw, bh));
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
            Rect::from_min_size(bar_rect.min + Vec2::splat(0.6), Vec2::new((bw - 1.2) * frac, bh - 1.2)),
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
            // Feathered wooden arrow
            let tail = pos - dir * (xf.tile * 0.22);
            let tip = pos + dir * (xf.tile * 0.14);
            painter.line_segment([tail, tip], Stroke::new(2.2_f32, Color32::from_rgb(236, 253, 245)));
            painter.circle_filled(tip, 2.4, col);
        }
        (VisualTheme::Fantasy, TowerKind::Splash) => {
            // Blazing fireball
            painter.circle_filled(pos, xf.tile * 0.19, Color32::from_rgba_unmultiplied(239, 68, 68, 95));
            painter.circle_filled(pos, xf.tile * 0.12, Color32::from_rgb(251, 146, 60));
            painter.circle_filled(pos, xf.tile * 0.06, Color32::from_rgb(254, 249, 195));
        }
        (VisualTheme::Military, TowerKind::Splash) => {
            // Rocket with smoke trail
            let tail = pos - dir * (xf.tile * 0.26);
            painter.line_segment([tail, pos], Stroke::new(4.0_f32, Color32::from_rgba_unmultiplied(226, 232, 240, 140)));
            painter.circle_filled(pos, xf.tile * 0.10, Color32::from_rgb(239, 68, 68));
            painter.circle_filled(pos - dir * (xf.tile * 0.08), xf.tile * 0.07, Color32::from_rgb(253, 224, 71));
        }
        _ => {
            let rad = match proj.kind {
                TowerKind::Splash => xf.tile * 0.15,
                TowerKind::Slow => xf.tile * 0.13,
                _ => xf.tile * 0.09,
            };
            let tail = pos - dir * (xf.tile * 0.18);
            painter.line_segment([tail, pos], Stroke::new(2.5_f32, Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 140)));
            painter.circle_filled(pos, rad * 1.5, Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 80));
            painter.circle_filled(pos, rad, Color32::WHITE);
            painter.circle_stroke(pos, rad, Stroke::new(1.4_f32, col));
        }
    }
}

fn draw_effect(painter: &Painter, xf: ArenaTransform, eff: &crate::model::VisualEffect, pal: &ThemePalette) {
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
            let p1 = xf.world_to_screen(arena, x1, y1);
            let p2 = xf.world_to_screen(arena, x2, y2);
            let base_col = pal.tower_colors[eff.color_idx as usize % 4];
            painter.line_segment(
                [p1, p2],
                Stroke::new(
                    5.0 * alpha_f + 1.0,
                    Color32::from_rgba_unmultiplied(base_col.r(), base_col.g(), base_col.b(), alpha / 2),
                ),
            );
            painter.line_segment(
                [p1, p2],
                Stroke::new(
                    2.2 * alpha_f + 0.5,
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
            let center = xf.world_to_screen(arena, x, y);
            let expand = 1.0 - alpha_f * 0.45;
            let r_px = radius * xf.tile * expand;
            painter.circle_filled(
                center,
                r_px,
                Color32::from_rgba_unmultiplied(249, 115, 22, alpha / 3),
            );
            painter.circle_stroke(
                center,
                r_px,
                Stroke::new(2.4_f32, Color32::from_rgba_unmultiplied(253, 186, 116, alpha)),
            );
        }
        EffectKind::FrostRing {
            x,
            y,
            radius,
            arena,
        } => {
            let center = xf.world_to_screen(arena, x, y);
            let expand = 1.0 - alpha_f * 0.35;
            let r_px = radius * xf.tile * expand;
            painter.circle_filled(
                center,
                r_px,
                Color32::from_rgba_unmultiplied(96, 165, 250, alpha / 4),
            );
            painter.circle_stroke(
                center,
                r_px,
                Stroke::new(2.0_f32, Color32::from_rgba_unmultiplied(147, 197, 253, alpha)),
            );
        }
        EffectKind::ClashSpark { x, y } => {
            let center = xf.world_to_screen(PlayerId::P1, x, y);
            let r = xf.tile * 0.25 * (1.2 - alpha_f * 0.5);
            let c = Color32::from_rgba_unmultiplied(253, 224, 71, alpha);
            painter.line_segment(
                [center - Vec2::new(r, 0.0), center + Vec2::new(r, 0.0)],
                Stroke::new(2.0_f32, c),
            );
            painter.line_segment(
                [center - Vec2::new(0.0, r), center + Vec2::new(0.0, r)],
                Stroke::new(2.0_f32, c),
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
    let rot = |dx: f32, dy: f32| Pos2::new(center.x + dx * cos - dy * sin, center.y + dx * sin + dy * cos);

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
