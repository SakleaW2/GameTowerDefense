use eframe::egui::Color32;
use eframe::egui_glow::ShaderVersion;
use eframe::glow::{self, HasContext};

use crate::map::{
    check_free_placement, dist_to_roads, dual_waypoints, sample_path, tug_waypoints, DUAL_COLS,
    DUAL_ROWS, ROAD_CLEARANCE, TOWER_MIN_SPACING, TUG_COLS, TUG_ROWS,
};
use crate::math3d::{Mat4, Vec3};
use crate::model::{
    DropKind, EffectKind, EnemyUnit, GameMode, PlayerId, SimSnapshot, SupplyDrop, Tower,
    TowerKind, UnitKind,
};
use crate::theme::{ThemePalette, VisualTheme};

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Vertex3D {
    pub pos: [f32; 3],
    pub norm: [f32; 3],
    pub col: [f32; 4],
}

pub struct Scene3DBatch {
    pub view_proj: Mat4,
    pub eye: Vec3,
    pub opaque: Vec<Vertex3D>,
    pub translucent: Vec<Vertex3D>,
}

impl Scene3DBatch {
    pub fn new(view_proj: Mat4, eye: Vec3) -> Self {
        Self {
            view_proj,
            eye,
            opaque: Vec::with_capacity(8192),
            translucent: Vec::with_capacity(2048),
        }
    }

    #[inline]
    fn target(&mut self, alpha: f32) -> &mut Vec<Vertex3D> {
        if alpha < 0.995 {
            &mut self.translucent
        } else {
            &mut self.opaque
        }
    }

    fn push_tri(&mut self, a: Vec3, b: Vec3, c: Vec3, n: Vec3, col: [f32; 4]) {
        let arr = self.target(col[3]);
        arr.push(Vertex3D {
            pos: [a.x, a.y, a.z],
            norm: [n.x, n.y, n.z],
            col,
        });
        arr.push(Vertex3D {
            pos: [b.x, b.y, b.z],
            norm: [n.x, n.y, n.z],
            col,
        });
        arr.push(Vertex3D {
            pos: [c.x, c.y, c.z],
            norm: [n.x, n.y, n.z],
            col,
        });
    }

    fn push_quad(&mut self, a: Vec3, b: Vec3, c: Vec3, d: Vec3, col: [f32; 4], emissive: bool) {
        let n = if emissive {
            Vec3::ZERO
        } else {
            b.sub(a).cross(c.sub(a)).normalized()
        };
        self.push_tri(a, b, c, n, col);
        self.push_tri(a, c, d, n, col);
    }

    fn push_box(
        &mut self,
        center: Vec3,
        half: Vec3,
        yaw: f32,
        col: [f32; 4],
        emissive: bool,
    ) {
        let (sin, cos) = yaw.sin_cos();
        let pt = |lx: f32, ly: f32, lz: f32| {
            Vec3::new(
                center.x + lx * cos + lz * sin,
                center.y + ly,
                center.z - lx * sin + lz * cos,
            )
        };
        let p000 = pt(-half.x, -half.y, -half.z);
        let p100 = pt(half.x, -half.y, -half.z);
        let p110 = pt(half.x, half.y, -half.z);
        let p010 = pt(-half.x, half.y, -half.z);
        let p001 = pt(-half.x, -half.y, half.z);
        let p101 = pt(half.x, -half.y, half.z);
        let p111 = pt(half.x, half.y, half.z);
        let p011 = pt(-half.x, half.y, half.z);

        // Top & Bottom
        self.push_quad(p011, p111, p110, p010, col, emissive);
        self.push_quad(p000, p100, p101, p001, col, emissive);
        // Front (+Z), Back (-Z), Right (+X), Left (-X)
        self.push_quad(p001, p101, p111, p011, col, emissive);
        self.push_quad(p100, p000, p010, p110, col, emissive);
        self.push_quad(p101, p100, p110, p111, col, emissive);
        self.push_quad(p000, p001, p011, p010, col, emissive);
    }

    #[allow(clippy::too_many_arguments)]
    fn push_frustum(
        &mut self,
        base: Vec3,
        r_bot: f32,
        r_top: f32,
        height: f32,
        segs: usize,
        yaw_offset: f32,
        col: [f32; 4],
        emissive: bool,
    ) {
        let top_c = Vec3::new(base.x, base.y + height, base.z);
        for i in 0..segs {
            let a0 = yaw_offset + (i as f32 / segs as f32) * std::f32::consts::TAU;
            let a1 = yaw_offset + ((i + 1) as f32 / segs as f32) * std::f32::consts::TAU;
            let (s0, c0) = a0.sin_cos();
            let (s1, c1) = a1.sin_cos();

            let b0 = Vec3::new(base.x + c0 * r_bot, base.y, base.z + s0 * r_bot);
            let b1 = Vec3::new(base.x + c1 * r_bot, base.y, base.z + s1 * r_bot);
            let t0 = Vec3::new(base.x + c0 * r_top, base.y + height, base.z + s0 * r_top);
            let t1 = Vec3::new(base.x + c1 * r_top, base.y + height, base.z + s1 * r_top);

            if r_top > 0.002 {
                self.push_quad(b0, b1, t1, t0, col, emissive);
                let up_n = if emissive { Vec3::ZERO } else { Vec3::UP };
                self.push_tri(top_c, t1, t0, up_n, col);
            } else {
                let n = if emissive {
                    Vec3::ZERO
                } else {
                    b1.sub(b0).cross(top_c.sub(b0)).normalized()
                };
                self.push_tri(b0, b1, top_c, n, col);
            }
            if r_bot > 0.002 {
                let dn = if emissive {
                    Vec3::ZERO
                } else {
                    Vec3::new(0.0, -1.0, 0.0)
                };
                self.push_tri(base, b0, b1, dn, col);
            }
        }
    }

    fn push_octahedron(
        &mut self,
        center: Vec3,
        rx: f32,
        ry: f32,
        rz: f32,
        yaw: f32,
        col: [f32; 4],
        emissive: bool,
    ) {
        let (sin, cos) = yaw.sin_cos();
        let rot = |lx: f32, ly: f32, lz: f32| {
            Vec3::new(
                center.x + lx * cos + lz * sin,
                center.y + ly,
                center.z - lx * sin + lz * cos,
            )
        };
        let top = rot(0.0, ry, 0.0);
        let bot = rot(0.0, -ry, 0.0);
        let ring = [
            rot(rx, 0.0, 0.0),
            rot(0.0, 0.0, rz),
            rot(-rx, 0.0, 0.0),
            rot(0.0, 0.0, -rz),
        ];
        for i in 0..4 {
            let p0 = ring[i];
            let p1 = ring[(i + 1) % 4];
            let nt = if emissive {
                Vec3::ZERO
            } else {
                p1.sub(p0).cross(top.sub(p0)).normalized()
            };
            self.push_tri(p0, p1, top, nt, col);
            let nb = if emissive {
                Vec3::ZERO
            } else {
                p0.sub(p1).cross(bot.sub(p1)).normalized()
            };
            self.push_tri(p1, p0, bot, nb, col);
        }
    }

    fn push_barrel(
        &mut self,
        start: Vec3,
        end: Vec3,
        radius: f32,
        col: [f32; 4],
        emissive: bool,
    ) {
        let dir = end.sub(start);
        let len = dir.length();
        if len < 1e-4 {
            return;
        }
        let fwd = dir.scale(1.0 / len);
        let ref_up = if fwd.y.abs() > 0.9 {
            Vec3::new(1.0, 0.0, 0.0)
        } else {
            Vec3::UP
        };
        let right = fwd.cross(ref_up).normalized();
        let up = right.cross(fwd).normalized();

        let segs = 6usize;
        for i in 0..segs {
            let a0 = (i as f32 / segs as f32) * std::f32::consts::TAU;
            let a1 = ((i + 1) as f32 / segs as f32) * std::f32::consts::TAU;
            let o0 = right.scale(a0.cos() * radius).add(up.scale(a0.sin() * radius));
            let o1 = right.scale(a1.cos() * radius).add(up.scale(a1.sin() * radius));
            self.push_quad(
                start.add(o0),
                start.add(o1),
                end.add(o1),
                end.add(o0),
                col,
                emissive,
            );
        }
    }

    fn push_beam(&mut self, p0: Vec3, p1: Vec3, half_w: f32, col: [f32; 4]) {
        let dir = p1.sub(p0);
        let len = dir.length();
        if len < 1e-4 {
            return;
        }
        let fwd = dir.scale(1.0 / len);
        let up_ref = if fwd.y.abs() > 0.9 {
            Vec3::new(1.0, 0.0, 0.0)
        } else {
            Vec3::UP
        };
        let side = fwd.cross(up_ref).normalized().scale(half_w);
        let up = side.cross(fwd).normalized().scale(half_w);
        self.push_quad(p0.sub(side), p0.add(side), p1.add(side), p1.sub(side), col, true);
        self.push_quad(p0.sub(up), p0.add(up), p1.add(up), p1.sub(up), col, true);
    }

    fn push_ground_ring(
        &mut self,
        center_x: f32,
        y: f32,
        center_z: f32,
        inner_r: f32,
        outer_r: f32,
        segs: usize,
        col: [f32; 4],
    ) {
        for i in 0..segs {
            let a0 = (i as f32 / segs as f32) * std::f32::consts::TAU;
            let a1 = ((i + 1) as f32 / segs as f32) * std::f32::consts::TAU;
            let (s0, c0) = a0.sin_cos();
            let (s1, c1) = a1.sin_cos();
            let i0 = Vec3::new(center_x + c0 * inner_r, y, center_z + s0 * inner_r);
            let o0 = Vec3::new(center_x + c0 * outer_r, y, center_z + s0 * outer_r);
            let o1 = Vec3::new(center_x + c1 * outer_r, y, center_z + s1 * outer_r);
            let i1 = Vec3::new(center_x + c1 * inner_r, y, center_z + s1 * inner_r);
            self.push_quad(i0, o0, o1, i1, col, true);
        }
    }

    fn push_ground_disc(
        &mut self,
        center_x: f32,
        y: f32,
        center_z: f32,
        r: f32,
        segs: usize,
        col: [f32; 4],
    ) {
        let c = Vec3::new(center_x, y, center_z);
        for i in 0..segs {
            let a0 = (i as f32 / segs as f32) * std::f32::consts::TAU;
            let a1 = ((i + 1) as f32 / segs as f32) * std::f32::consts::TAU;
            let p0 = Vec3::new(center_x + a0.cos() * r, y, center_z + a0.sin() * r);
            let p1 = Vec3::new(center_x + a1.cos() * r, y, center_z + a1.sin() * r);
            self.push_tri(c, p1, p0, Vec3::ZERO, col);
        }
    }

    fn push_ground_strip(
        &mut self,
        ax: f32,
        az: f32,
        bx: f32,
        bz: f32,
        y: f32,
        half_w: f32,
        col: [f32; 4],
    ) {
        let dx = bx - ax;
        let dz = bz - az;
        let len = (dx * dx + dz * dz).sqrt();
        if len < 1e-4 {
            return;
        }
        let nx = -dz / len * half_w;
        let nz = dx / len * half_w;
        let a0 = Vec3::new(ax + nx, y, az + nz);
        let a1 = Vec3::new(ax - nx, y, az - nz);
        let b1 = Vec3::new(bx - nx, y, bz - nz);
        let b0 = Vec3::new(bx + nx, y, bz + nz);
        self.push_quad(a0, a1, b1, b0, col, true);
    }
}

#[inline]
fn rgba(c: Color32, a_override: Option<f32>) -> [f32; 4] {
    [
        (c.r() as f32) / 255.0,
        (c.g() as f32) / 255.0,
        (c.b() as f32) / 255.0,
        a_override.unwrap_or_else(|| (c.a() as f32) / 255.0),
    ]
}

#[inline]
fn rgb(r: f32, g: f32, b: f32) -> [f32; 4] {
    [r, g, b, 1.0]
}

#[inline]
fn rgba_f(r: f32, g: f32, b: f32, a: f32) -> [f32; 4] {
    [r, g, b, a]
}

pub fn build_arena_scene_3d(
    sim: &SimSnapshot,
    local_player: PlayerId,
    selected_tower_id: Option<u32>,
    active_build: Option<TowerKind>,
    hovered_world: Option<(PlayerId, f32, f32)>,
    local_gold: i32,
    ui_time: f32,
    view_proj: Mat4,
    eye: Vec3,
) -> Scene3DBatch {
    let mut batch = Scene3DBatch::new(view_proj, eye);
    let pal = sim.theme.palette();
    let is_tug = sim.mode == GameMode::TugOfWar;

    let board_w = if is_tug { TUG_COLS as f32 } else { DUAL_COLS as f32 };
    let board_h = if is_tug { TUG_ROWS as f32 } else { DUAL_ROWS as f32 };

    let local_accent = local_player.color();
    let overdrive_on = sim
        .players
        .get(local_player.index())
        .map_or(false, |p| p.overdrive_timer > 0.0);

    // 1. 3D Floating Island Slab & Terrain Surface
    draw_island_3d(&mut batch, sim, local_player, board_w, board_h, &pal, ui_time);

    // 2. 3D Carved Roadways & Curbs
    if is_tug {
        for lane in 0..=1u8 {
            let wps = tug_waypoints(lane, PlayerId::P2);
            draw_road_3d(&mut batch, &wps, sim.theme, &pal, sim.elapsed);
        }
        // Center Divider Laser Line in TugOfWar
        batch.push_ground_strip(9.0, 0.2, 9.0, 9.8, 0.025, 0.055, rgba(Color32::WHITE, Some(0.55)));
    } else {
        let wps = dual_waypoints(sim.layout, local_player);
        draw_road_3d(&mut batch, &wps, sim.theme, &pal, sim.elapsed);
    }

    // 3. 3D Biome Terrain Props (Trees, Crystals, Bunkers)
    draw_props_3d(&mut batch, sim, local_player, board_w, board_h, sim.theme);

    // 4. Spawn Portals & 3D Citadel Keeps
    if is_tug {
        let p1_hp = sim
            .players
            .iter()
            .filter(|p| p.id.tug_side() == 0)
            .map(|p| (p.hp, p.max_hp))
            .next()
            .unwrap_or((1000, 1000));
        let p2_hp = sim
            .players
            .iter()
            .filter(|p| p.id.tug_side() == 1)
            .map(|p| (p.hp, p.max_hp))
            .next()
            .unwrap_or((1000, 1000));
        draw_citadel_3d(&mut batch, 0.5, 5.0, pal.p1_accent, p1_hp.0, p1_hp.1, ui_time);
        draw_citadel_3d(&mut batch, 17.5, 5.0, pal.p2_accent, p2_hp.0, p2_hp.1, ui_time);
    } else {
        let wps = dual_waypoints(sim.layout, local_player);
        let sp = wps[0];
        let base = wps.last().copied().unwrap_or((8.5, 8.6));
        let p_st = &sim.players[local_player.index()];
        draw_portal_3d(&mut batch, sp.0, sp.1, sim.elapsed, &pal);
        draw_citadel_3d(
            &mut batch,
            base.0,
            base.1,
            local_accent,
            p_st.hp,
            p_st.max_hp,
            ui_time,
        );
    }

    // 5. Exclusion Guides & Holographic Ghost Preview when Placing/Dragging Tower
    if let Some(build_kind) = active_build {
        draw_exclusion_guides_3d(&mut batch, sim, local_player);
        if let Some((h_owner, wx, wz)) = hovered_world {
            if is_tug || h_owner == local_player {
                let owned_count = sim.towers.iter().filter(|t| t.owner == local_player).count();
                let req_cost = if sim.mode == GameMode::ChaosRandom {
                    TowerKind::chaos_roll_cost(owned_count, sim.wave.max(1))
                } else {
                    build_kind.dynamic_build_cost(owned_count, sim.wave.max(1))
                };
                let ok_place = if !is_tug && h_owner != local_player {
                    false
                } else {
                    check_free_placement(sim.mode, sim.layout, local_player, wx, wz, &sim.towers).is_ok()
                };
                let valid = ok_place && local_gold >= req_cost;
                let col = if valid {
                    rgba_f(0.28, 0.92, 0.52, 0.55)
                } else {
                    rgba_f(0.96, 0.35, 0.35, 0.55)
                };
                let ring_col = if valid {
                    rgba_f(0.28, 0.92, 0.52, 0.42)
                } else {
                    rgba_f(0.96, 0.35, 0.35, 0.42)
                };
                let range = build_kind.stats(1).range;
                batch.push_ground_ring(wx, 0.035, wz, range - 0.08, range, 40, ring_col);
                batch.push_ground_disc(wx, 0.025, wz, range, 36, rgba_f(col[0], col[1], col[2], 0.12));
                batch.push_frustum(Vec3::new(wx, 0.02, wz), 0.34, 0.30, 0.32, 8, 0.0, col, true);
                batch.push_frustum(Vec3::new(wx, 0.34, wz), 0.24, 0.14, 0.42, 8, 0.0, col, true);
            }
        }
    }

    // 6. Selected Tower Ground Range Ring
    if let Some(sel_id) = selected_tower_id {
        if let Some(t) = sim.towers.iter().find(|t| t.id == sel_id && (is_tug || t.owner == local_player)) {
            let st = t.kind.stats(t.level);
            let tc = pal.tower_colors[t.kind.index()];
            batch.push_ground_disc(t.x, 0.022, t.y, st.range, 40, rgba(tc, Some(0.11)));
            batch.push_ground_ring(t.x, 0.030, t.y, st.range - 0.08, st.range, 44, rgba(tc, Some(0.68)));
        }
    }

    // 7. 3D Towers
    for tower in &sim.towers {
        if !is_tug && tower.owner != local_player {
            continue;
        }
        let is_sel = selected_tower_id == Some(tower.id);
        draw_tower_3d(
            &mut batch,
            tower,
            sim.theme,
            &pal,
            is_sel,
            overdrive_on && tower.owner == local_player,
            sim.elapsed,
        );
    }

    // 8. 3D Units
    for unit in &sim.units {
        if !is_tug && unit.target_player != local_player {
            continue;
        }
        draw_unit_3d(&mut batch, sim, unit, &pal);
    }

    // 9. 3D Supply Drops
    for drop in &sim.supply_drops {
        if !is_tug && drop.arena != local_player {
            continue;
        }
        let is_hov = hovered_world.map_or(false, |(ho, wx, wz)| {
            (is_tug || ho == local_player)
                && ((drop.x - wx).powi(2) + (drop.y - wz).powi(2) <= 0.55_f32.powi(2))
        });
        draw_drop_3d(&mut batch, drop, ui_time, is_hov);
    }

    // 10. 3D Projectiles & Laser Beams & Explosion Spheres
    for proj in &sim.projectiles {
        if !is_tug && proj.target_arena != local_player {
            continue;
        }
        let tc = pal.tower_colors[proj.kind.index()];
        let h = match proj.kind {
            TowerKind::Splash => 0.62,
            TowerKind::Sniper => 0.45,
            _ => 0.36,
        };
        let p = Vec3::new(proj.x, h, proj.y);
        let r = match proj.kind {
            TowerKind::Splash => 0.14,
            TowerKind::Sniper => 0.11,
            _ => 0.09,
        };
        batch.push_octahedron(p, r, r, r, sim.elapsed * 8.0, rgba(tc, Some(1.0)), true);
        batch.push_octahedron(
            p,
            r * 1.55,
            r * 1.55,
            r * 1.55,
            sim.elapsed * 5.0,
            rgba(tc, Some(0.35)),
            true,
        );
    }

    for eff in &sim.effects {
        let frac = (eff.ttl / eff.max_ttl).clamp(0.0, 1.0);
        let inv = 1.0 - frac;
        match eff.kind {
            EffectKind::Beam { x1, y1, x2, y2, arena } => {
                if !is_tug && arena != local_player {
                    continue;
                }
                let c = pal.tower_colors[eff.color_idx as usize % 4];
                let p0 = Vec3::new(x1, 0.56, y1);
                let p1 = Vec3::new(x2, 0.25, y2);
                batch.push_beam(p0, p1, 0.07 * frac, rgba(c, Some(0.45 * frac)));
                batch.push_beam(p0, p1, 0.03 * frac, rgba_f(1.0, 1.0, 1.0, 0.90 * frac));
            }
            EffectKind::Explosion { x, y, radius, arena } => {
                if !is_tug && arena != local_player {
                    continue;
                }
                let r = radius * (0.35 + inv * 0.72);
                batch.push_octahedron(
                    Vec3::new(x, 0.15, y),
                    r,
                    r * 0.72,
                    r,
                    inv * 4.0,
                    rgba_f(1.0, 0.58, 0.20, 0.38 * frac),
                    true,
                );
                batch.push_ground_ring(
                    x,
                    0.04,
                    y,
                    (r - 0.10).max(0.02),
                    r,
                    24,
                    rgba_f(1.0, 0.80, 0.30, 0.75 * frac),
                );
            }
            EffectKind::FrostRing { x, y, radius, arena } => {
                if !is_tug && arena != local_player {
                    continue;
                }
                let r = radius * (0.28 + inv * 0.78);
                batch.push_ground_ring(
                    x,
                    0.045,
                    y,
                    (r - 0.12).max(0.02),
                    r,
                    28,
                    rgba_f(0.32, 0.82, 1.0, 0.75 * frac),
                );
            }
            EffectKind::ClashSpark { x, y } => {
                if !is_tug {
                    continue;
                }
                let r = 0.25 + inv * 0.35;
                batch.push_octahedron(
                    Vec3::new(x, 0.28, y),
                    r,
                    r,
                    r,
                    inv * 6.0,
                    rgba_f(1.0, 0.90, 0.45, 0.70 * frac),
                    true,
                );
            }
        }
    }

    batch
}

fn draw_island_3d(
    batch: &mut Scene3DBatch,
    sim: &SimSnapshot,
    local_player: PlayerId,
    w: f32,
    h: f32,
    pal: &ThemePalette,
    ui_time: f32,
) {
    let cx = w * 0.5;
    let cz = h * 0.5;
    let under_col = match sim.theme {
        VisualTheme::Fantasy => rgb(0.14, 0.17, 0.12),
        VisualTheme::SciFi => rgb(0.05, 0.09, 0.18),
        VisualTheme::Military => rgb(0.14, 0.14, 0.11),
    };
    let lower_skirt = match sim.theme {
        VisualTheme::Fantasy => rgb(0.09, 0.10, 0.08),
        VisualTheme::SciFi => rgb(0.03, 0.06, 0.12),
        VisualTheme::Military => rgb(0.09, 0.09, 0.07),
    };

    // Thick 3D floating island cliff/hull slab
    batch.push_box(
        Vec3::new(cx, -0.20, cz),
        Vec3::new(cx + 0.14, 0.20, cz + 0.14),
        0.0,
        under_col,
        false,
    );
    batch.push_box(
        Vec3::new(cx, -0.52, cz),
        Vec3::new(cx - 0.18, 0.14, cz - 0.18),
        0.0,
        lower_skirt,
        false,
    );

    // Top Terrain Tiles (checkerboard shading for clear depth & scale perception)
    let cols = w as i32;
    let rows = h as i32;
    let base_bg = rgba(pal.board_bg, Some(1.0));
    let alt_bg = [
        (base_bg[0] + 0.025).min(1.0),
        (base_bg[1] + 0.028).min(1.0),
        (base_bg[2] + 0.025).min(1.0),
        1.0,
    ];
    for rz in 0..rows {
        for rx in 0..cols {
            let mut tile_col = if (rx + rz) % 2 == 0 { base_bg } else { alt_bg };
            if sim.mode == GameMode::TugOfWar {
                if rx < 9 {
                    tile_col[2] = (tile_col[2] + 0.035).min(1.0);
                } else {
                    tile_col[0] = (tile_col[0] + 0.045).min(1.0);
                }
            }
            let x0 = rx as f32;
            let z0 = rz as f32;
            batch.push_quad(
                Vec3::new(x0, 0.0, z0 + 1.0),
                Vec3::new(x0 + 1.0, 0.0, z0 + 1.0),
                Vec3::new(x0 + 1.0, 0.0, z0),
                Vec3::new(x0, 0.0, z0),
                tile_col,
                false,
            );
        }
    }

    // Glowing Neon Trim Rails along island perimeter
    let accent = local_player.color();
    let pulse = 0.72 + 0.28 * (ui_time * 3.0).sin();
    let trim = rgba_f(
        (accent.r() as f32 / 255.0) * pulse,
        (accent.g() as f32 / 255.0) * pulse,
        (accent.b() as f32 / 255.0) * pulse,
        1.0,
    );
    batch.push_box(Vec3::new(cx, 0.03, -0.06), Vec3::new(cx + 0.14, 0.045, 0.05), 0.0, trim, true);
    batch.push_box(Vec3::new(cx, 0.03, h + 0.06), Vec3::new(cx + 0.14, 0.045, 0.05), 0.0, trim, true);
    batch.push_box(Vec3::new(-0.06, 0.03, cz), Vec3::new(0.05, 0.045, cz + 0.10), 0.0, trim, true);
    batch.push_box(Vec3::new(w + 0.06, 0.03, cz), Vec3::new(0.05, 0.045, cz + 0.10), 0.0, trim, true);
}

fn draw_road_3d(
    batch: &mut Scene3DBatch,
    wps: &[(f32, f32)],
    theme: VisualTheme,
    pal: &ThemePalette,
    elapsed: f32,
) {
    let curb_col = rgba(pal.road_outer, Some(1.0));
    let road_col = rgba(pal.road_inner, Some(1.0));
    let marker_col = match theme {
        VisualTheme::SciFi => rgba_f(0.25, 0.85, 1.0, 0.9),
        VisualTheme::Fantasy => rgba_f(0.95, 0.80, 0.40, 0.85),
        VisualTheme::Military => rgba_f(0.92, 0.72, 0.25, 0.85),
    };

    for seg in wps.windows(2) {
        let (ax, az) = seg[0];
        let (bx, bz) = seg[1];
        let dx = bx - ax;
        let dz = bz - az;
        let len = (dx * dx + dz * dz).sqrt();
        if len < 1e-4 {
            continue;
        }
        let mid_x = (ax + bx) * 0.5;
        let mid_z = (az + bz) * 0.5;
        let yaw = -dz.atan2(dx);
        let half_len = len * 0.5 + 0.42;

        // Roadbed surface slightly above ground
        batch.push_box(
            Vec3::new(mid_x, 0.012, mid_z),
            Vec3::new(half_len, 0.012, 0.40),
            yaw,
            road_col,
            false,
        );
        // Left and right raised stone/alloy curbs
        let nx = -dz / len * 0.44;
        let nz = dx / len * 0.44;
        batch.push_box(
            Vec3::new(mid_x + nx, 0.038, mid_z + nz),
            Vec3::new(half_len, 0.038, 0.055),
            yaw,
            curb_col,
            false,
        );
        batch.push_box(
            Vec3::new(mid_x - nx, 0.038, mid_z - nz),
            Vec3::new(half_len, 0.038, 0.055),
            yaw,
            curb_col,
            false,
        );
    }

    // Animated directional light chevrons marching from spawn toward citadel
    let total = crate::map::path_total_length(wps);
    let spacing = 1.65;
    let offset = (elapsed * 1.15) % spacing;
    let mut d = offset;
    while d < total - 0.4 {
        let (px, pz, _) = sample_path(wps, d);
        let (nx, nz, _) = sample_path(wps, (d + 0.15).min(total));
        let yaw = -(nz - pz).atan2(nx - px);
        batch.push_box(
            Vec3::new(px, 0.032, pz),
            Vec3::new(0.11, 0.010, 0.06),
            yaw,
            marker_col,
            true,
        );
        d += spacing;
    }
}

fn draw_props_3d(
    batch: &mut Scene3DBatch,
    sim: &SimSnapshot,
    arena: PlayerId,
    w: f32,
    h: f32,
    theme: VisualTheme,
) {
    let count = (w * 3.8) as i32;
    for i in 0..count {
        let seed1 = (i.wrapping_mul(2654435761_u32 as i32)).wrapping_add(1013904223);
        let seed2 = (i.wrapping_mul(1597334677)).wrapping_add(3812015801_u32 as i32);
        let u1 = ((seed1.unsigned_abs() % 1000) as f32) / 1000.0;
        let u2 = ((seed2.unsigned_abs() % 1000) as f32) / 1000.0;

        let wx = 0.50 + u1 * (w - 1.0);
        let wz = 0.50 + u2 * (h - 1.0);
        if dist_to_roads(sim.mode, sim.layout, arena, wx, wz) < ROAD_CLEARANCE + 0.18 {
            continue;
        }
        if sim.mode == GameMode::TugOfWar && !(1.2..=16.8).contains(&wx) {
            continue;
        }
        if sim.towers.iter().any(|t| (t.x - wx).hypot(t.y - wz) < 0.72) {
            continue;
        }

        let prop_kind = i % 5;
        match theme {
            VisualTheme::Fantasy => {
                if prop_kind <= 2 {
                    // Lush 3D layered pine tree
                    let s = 0.85 + ((i % 3) as f32) * 0.14;
                    batch.push_frustum(
                        Vec3::new(wx, 0.0, wz),
                        0.06 * s,
                        0.045 * s,
                        0.26 * s,
                        6,
                        0.0,
                        rgb(0.32, 0.19, 0.10),
                        false,
                    );
                    batch.push_frustum(
                        Vec3::new(wx, 0.22 * s, wz),
                        0.24 * s,
                        0.02 * s,
                        0.32 * s,
                        7,
                        0.0,
                        rgb(0.14, 0.42, 0.18),
                        false,
                    );
                    batch.push_frustum(
                        Vec3::new(wx, 0.40 * s, wz),
                        0.17 * s,
                        0.01,
                        0.28 * s,
                        7,
                        0.3,
                        rgb(0.20, 0.55, 0.22),
                        false,
                    );
                } else if prop_kind == 3 {
                    // Faceted rock boulder
                    batch.push_octahedron(
                        Vec3::new(wx, 0.08, wz),
                        0.15,
                        0.10,
                        0.13,
                        (i as f32) * 0.7,
                        rgb(0.42, 0.44, 0.48),
                        false,
                    );
                } else {
                    // Glowing mana crystal outcrop
                    batch.push_octahedron(
                        Vec3::new(wx, 0.15, wz),
                        0.07,
                        0.18,
                        0.07,
                        sim.elapsed + i as f32,
                        rgb(0.30, 0.88, 0.96),
                        true,
                    );
                }
            }
            VisualTheme::SciFi => {
                if prop_kind <= 1 {
                    // Neon energy pylon
                    batch.push_frustum(
                        Vec3::new(wx, 0.0, wz),
                        0.13,
                        0.10,
                        0.18,
                        6,
                        0.0,
                        rgb(0.14, 0.20, 0.34),
                        false,
                    );
                    let glow_c = if i % 2 == 0 {
                        rgb(0.12, 0.78, 0.98)
                    } else {
                        rgb(0.75, 0.32, 0.98)
                    };
                    batch.push_octahedron(
                        Vec3::new(wx, 0.30, wz),
                        0.06,
                        0.14,
                        0.06,
                        sim.elapsed * 2.0 + i as f32,
                        glow_c,
                        true,
                    );
                } else if prop_kind == 2 {
                    // Alloy armored vent block
                    batch.push_box(
                        Vec3::new(wx, 0.06, wz),
                        Vec3::new(0.14, 0.06, 0.14),
                        0.4,
                        rgb(0.16, 0.24, 0.38),
                        false,
                    );
                }
            }
            VisualTheme::Military => {
                if prop_kind <= 1 {
                    // Olive crate / supply bunker
                    batch.push_box(
                        Vec3::new(wx, 0.09, wz),
                        Vec3::new(0.13, 0.09, 0.11),
                        (i as f32) * 0.5,
                        rgb(0.34, 0.38, 0.22),
                        false,
                    );
                } else if prop_kind == 2 {
                    // Dark camo tree / shrub
                    batch.push_frustum(
                        Vec3::new(wx, 0.0, wz),
                        0.05,
                        0.04,
                        0.18,
                        6,
                        0.0,
                        rgb(0.28, 0.20, 0.12),
                        false,
                    );
                    batch.push_frustum(
                        Vec3::new(wx, 0.15, wz),
                        0.21,
                        0.02,
                        0.28,
                        7,
                        0.0,
                        rgb(0.22, 0.34, 0.16),
                        false,
                    );
                } else if prop_kind == 3 {
                    // Concrete barrier
                    batch.push_box(
                        Vec3::new(wx, 0.06, wz),
                        Vec3::new(0.18, 0.06, 0.06),
                        (i as f32) * 0.8,
                        rgb(0.48, 0.49, 0.47),
                        false,
                    );
                }
            }
        }
    }
}

fn draw_portal_3d(batch: &mut Scene3DBatch, wx: f32, wz: f32, elapsed: f32, _pal: &ThemePalette) {
    let base = Vec3::new(wx, 0.0, wz);
    batch.push_ground_disc(wx, 0.025, wz, 0.52, 24, rgba_f(0.95, 0.45, 0.10, 0.32));
    batch.push_box(
        base.add(Vec3::new(0.0, 0.34, -0.34)),
        Vec3::new(0.09, 0.34, 0.09),
        0.0,
        rgb(0.22, 0.26, 0.36),
        false,
    );
    batch.push_box(
        base.add(Vec3::new(0.0, 0.34, 0.34)),
        Vec3::new(0.09, 0.34, 0.09),
        0.0,
        rgb(0.22, 0.26, 0.36),
        false,
    );
    batch.push_box(
        base.add(Vec3::new(0.0, 0.68, 0.0)),
        Vec3::new(0.11, 0.07, 0.42),
        0.0,
        rgb(0.98, 0.58, 0.12),
        true,
    );
    batch.push_octahedron(
        base.add(Vec3::new(0.0, 0.36, 0.0)),
        0.16,
        0.26,
        0.22,
        elapsed * 2.4,
        rgba_f(1.0, 0.62, 0.15, 0.85),
        true,
    );
}

fn draw_citadel_3d(
    batch: &mut Scene3DBatch,
    wx: f32,
    wz: f32,
    accent: Color32,
    hp: i32,
    max_hp: i32,
    ui_time: f32,
) {
    let ac = rgba(accent, Some(1.0));
    let frac = (hp as f32 / max_hp.max(1) as f32).clamp(0.0, 1.0);
    let core_col = if frac > 0.5 {
        ac
    } else if frac > 0.25 {
        rgb(0.98, 0.72, 0.18)
    } else {
        rgb(0.98, 0.26, 0.26)
    };

    // Main Fortress Octagon Base
    batch.push_frustum(
        Vec3::new(wx, 0.0, wz),
        0.58,
        0.48,
        0.24,
        8,
        0.2,
        rgb(0.18, 0.23, 0.34),
        false,
    );
    batch.push_frustum(
        Vec3::new(wx, 0.24, wz),
        0.42,
        0.30,
        0.34,
        8,
        0.2,
        rgb(0.24, 0.31, 0.45),
        false,
    );

    // 4 Corner Buttress Spires
    for (ox, oz) in [(-0.34, -0.34), (0.34, -0.34), (0.34, 0.34), (-0.34, 0.34)] {
        batch.push_frustum(
            Vec3::new(wx + ox, 0.0, wz + oz),
            0.14,
            0.11,
            0.48,
            6,
            0.0,
            rgb(0.20, 0.26, 0.38),
            false,
        );
        batch.push_frustum(
            Vec3::new(wx + ox, 0.48, wz + oz),
            0.13,
            0.01,
            0.18,
            6,
            0.0,
            ac,
            true,
        );
    }

    // Floating Citadel Crystal Beacon
    let bob = (ui_time * 3.0).sin() * 0.05;
    batch.push_octahedron(
        Vec3::new(wx, 0.82 + bob, wz),
        0.16,
        0.26,
        0.16,
        ui_time * 1.8,
        core_col,
        true,
    );
    batch.push_ground_ring(wx, 0.028, wz, 0.56, 0.65, 24, rgba_f(core_col[0], core_col[1], core_col[2], 0.55));
}

fn draw_exclusion_guides_3d(batch: &mut Scene3DBatch, sim: &SimSnapshot, local_player: PlayerId) {
    let warn_col = rgba_f(0.96, 0.38, 0.38, 0.20);
    let is_tug = sim.mode == GameMode::TugOfWar;
    if !is_tug {
        let wps = dual_waypoints(sim.layout, local_player);
        for seg in wps.windows(2) {
            batch.push_ground_strip(seg[0].0, seg[0].1, seg[1].0, seg[1].1, 0.032, ROAD_CLEARANCE, warn_col);
        }
    }
    for t in &sim.towers {
        if is_tug || t.owner == local_player {
            batch.push_ground_disc(t.x, 0.034, t.y, TOWER_MIN_SPACING, 24, warn_col);
            batch.push_ground_ring(
                t.x,
                0.036,
                t.y,
                TOWER_MIN_SPACING - 0.05,
                TOWER_MIN_SPACING,
                24,
                rgba_f(0.98, 0.42, 0.42, 0.55),
            );
        }
    }
}

fn draw_tower_3d(
    batch: &mut Scene3DBatch,
    t: &Tower,
    theme: VisualTheme,
    pal: &ThemePalette,
    is_selected: bool,
    overdrive: bool,
    elapsed: f32,
) {
    let base = Vec3::new(t.x, 0.0, t.y);
    let accent = pal.tower_colors[t.kind.index()];
    let ac = rgba(accent, Some(1.0));
    let stone = match theme {
        VisualTheme::Fantasy => rgb(0.32, 0.34, 0.38),
        VisualTheme::SciFi => rgb(0.15, 0.21, 0.34),
        VisualTheme::Military => rgb(0.28, 0.31, 0.23),
    };
    let dark_metal = rgb(0.12, 0.15, 0.22);
    let level_col = match t.level {
        1 => ac,
        2 => rgb(0.30, 0.90, 0.45),
        3 => rgb(0.25, 0.78, 1.00),
        4 => rgb(0.82, 0.38, 1.00),
        _ => rgb(1.00, 0.82, 0.18),
    };
    let scale = 1.0 + ((t.level.saturating_sub(1)) as f32) * 0.075;
    let yaw = -t.angle;

    if is_selected {
        batch.push_ground_ring(t.x, 0.03, t.y, 0.38, 0.46, 24, rgba(Color32::WHITE, Some(0.90)));
    }
    if overdrive {
        batch.push_ground_ring(
            t.x,
            0.026,
            t.y,
            0.40,
            0.50,
            24,
            rgba_f(0.15, 0.92, 1.0, 0.65),
        );
    }

    // 1. Octagonal Base Pedestal
    let base_h = 0.22 * scale;
    batch.push_frustum(base, 0.34, 0.27, base_h, 8, 0.2, stone, false);
    // Tier Glow Collar
    if t.level >= 2 {
        batch.push_frustum(
            Vec3::new(t.x, base_h, t.y),
            0.29,
            0.28,
            0.055,
            8,
            0.2,
            level_col,
            true,
        );
    }

    let turret_y = base_h + 0.06;
    let recoil = (t.muzzle_flash * 1.4).min(0.12);
    let dir_x = t.angle.cos();
    let dir_z = t.angle.sin();
    let right_x = -dir_z;
    let right_z = dir_x;

    // 2. Class-Specific 3D Turret Head
    match t.kind {
        TowerKind::Rapid => {
            // Armored turret housing + twin sleek rapid-fire barrels
            batch.push_box(
                Vec3::new(t.x, turret_y + 0.14 * scale, t.y),
                Vec3::new(0.20 * scale, 0.12 * scale, 0.19 * scale),
                yaw,
                dark_metal,
                false,
            );
            for side in [-0.09 * scale, 0.09 * scale] {
                let s0 = Vec3::new(
                    t.x + right_x * side + dir_x * (0.06 - recoil),
                    turret_y + 0.16 * scale,
                    t.y + right_z * side + dir_z * (0.06 - recoil),
                );
                let s1 = Vec3::new(
                    t.x + right_x * side + dir_x * (0.48 * scale - recoil),
                    turret_y + 0.16 * scale,
                    t.y + right_z * side + dir_z * (0.48 * scale - recoil),
                );
                batch.push_barrel(s0, s1, 0.042 * scale, ac, false);
                if t.muzzle_flash > 0.01 {
                    batch.push_octahedron(s1, 0.08, 0.08, 0.08, elapsed * 10.0, rgb(1.0, 0.95, 0.65), true);
                }
            }
        }
        TowerKind::Splash => {
            // Broad siege mortar chassis + glowing plasma/magma sphere core
            batch.push_frustum(
                Vec3::new(t.x, turret_y, t.y),
                0.24 * scale,
                0.21 * scale,
                0.18 * scale,
                8,
                yaw,
                dark_metal,
                false,
            );
            for side in [-0.15 * scale, 0.15 * scale] {
                let b0 = Vec3::new(
                    t.x + right_x * side,
                    turret_y + 0.14 * scale,
                    t.y + right_z * side,
                );
                let b1 = Vec3::new(
                    t.x + right_x * side + dir_x * (0.34 * scale - recoil),
                    turret_y + 0.34 * scale,
                    t.y + right_z * side + dir_z * (0.34 * scale - recoil),
                );
                batch.push_barrel(b0, b1, 0.075 * scale, stone, false);
            }
            let orb_p = 1.0 + 0.15 * (elapsed * 6.0).sin();
            batch.push_octahedron(
                Vec3::new(t.x, turret_y + 0.34 * scale, t.y),
                0.14 * scale * orb_p,
                0.14 * scale * orb_p,
                0.14 * scale * orb_p,
                elapsed * 2.5,
                ac,
                true,
            );
        }
        TowerKind::Slow => {
            // Levitating Cryo/EMP Spire Crystal + orbiting rings
            let bob = (elapsed * 3.5 + t.id as f32).sin() * 0.04;
            batch.push_frustum(
                Vec3::new(t.x, turret_y, t.y),
                0.20 * scale,
                0.12 * scale,
                0.16 * scale,
                6,
                0.0,
                dark_metal,
                false,
            );
            batch.push_octahedron(
                Vec3::new(t.x, turret_y + 0.38 * scale + bob, t.y),
                0.15 * scale,
                0.28 * scale,
                0.15 * scale,
                elapsed * 2.2,
                ac,
                true,
            );
            // Floating neon halo
            batch.push_ground_ring(
                t.x,
                turret_y + 0.36 * scale - bob,
                t.y,
                0.24 * scale,
                0.30 * scale,
                16,
                rgba_f(ac[0], ac[1], ac[2], 0.72),
            );
        }
        TowerKind::Sniper => {
            // Reinforced railgun carriage + extra-long armor-piercing barrel + core coils
            batch.push_box(
                Vec3::new(t.x, turret_y + 0.13 * scale, t.y),
                Vec3::new(0.24 * scale, 0.13 * scale, 0.18 * scale),
                yaw,
                stone,
                false,
            );
            let s0 = Vec3::new(
                t.x - dir_x * (0.14 + recoil),
                turret_y + 0.24 * scale,
                t.y - dir_z * (0.14 + recoil),
            );
            let s1 = Vec3::new(
                t.x + dir_x * (0.68 * scale - recoil),
                turret_y + 0.24 * scale,
                t.y + dir_z * (0.68 * scale - recoil),
            );
            batch.push_barrel(s0, s1, 0.055 * scale, dark_metal, false);
            // Glowing coil strip on top of barrel
            batch.push_barrel(
                Vec3::new(s0.x, s0.y + 0.05, s0.z),
                Vec3::new(s1.x * 0.85 + s0.x * 0.15, s1.y + 0.05, s1.z * 0.85 + s0.z * 0.15),
                0.025,
                ac,
                true,
            );
            if t.muzzle_flash > 0.01 {
                batch.push_octahedron(s1, 0.10, 0.10, 0.10, elapsed * 9.0, ac, true);
            }
        }
    }

    // Lv 4-5 Golden Crown Crystal floating above top!
    if t.level >= 4 {
        let crown_y = turret_y + 0.62 * scale + (elapsed * 4.0 + t.id as f32).sin() * 0.03;
        batch.push_octahedron(
            Vec3::new(t.x, crown_y, t.y),
            0.075,
            0.11,
            0.075,
            elapsed * 3.0,
            level_col,
            true,
        );
    }
}

fn draw_unit_3d(batch: &mut Scene3DBatch, sim: &SimSnapshot, u: &EnemyUnit, pal: &ThemePalette) {
    let pts = match sim.mode {
        GameMode::TugOfWar => tug_waypoints(u.lane, u.target_player),
        _ => dual_waypoints(sim.layout, u.target_player),
    };
    let (nx, nz, _) = sample_path(&pts, u.path_dist + 0.18);
    let ang = (nz - u.y).atan2(nx - u.x);
    let yaw = -ang;

    let mut u_col = pal.unit_colors[u.kind.index()];
    if u.hit_flash > 0.0 {
        u_col = Color32::WHITE;
    } else if u.slow_timer > 0.0 {
        u_col = Color32::from_rgb(125, 225, 255);
    }
    let col = rgba(u_col, Some(1.0));
    let dark = rgb(0.12, 0.14, 0.18);
    let r = u.radius;
    let stride = if u.in_combat {
        0.02 * (sim.elapsed * 16.0).sin().abs()
    } else {
        0.04 * (sim.elapsed * 9.0 + u.id as f32).sin().abs()
    };

    // Subtle ground contact ring
    batch.push_ground_disc(u.x, 0.028, u.y, r * 0.95, 14, rgba_f(0.0, 0.0, 0.0, 0.35));

    match u.kind {
        UnitKind::Scout => {
            // Sleek agile glider / runner
            batch.push_box(
                Vec3::new(u.x, 0.16 + stride, u.y),
                Vec3::new(r * 1.15, r * 0.42, r * 0.58),
                yaw,
                col,
                false,
            );
            batch.push_box(
                Vec3::new(u.x, 0.16 + stride, u.y),
                Vec3::new(r * 0.40, r * 0.15, r * 1.18),
                yaw,
                dark,
                false,
            );
        }
        UnitKind::Soldier => {
            // Armored infantry torso + helm
            batch.push_frustum(
                Vec3::new(u.x, 0.03 + stride, u.y),
                r * 0.72,
                r * 0.55,
                r * 1.35,
                6,
                yaw,
                col,
                false,
            );
            batch.push_box(
                Vec3::new(u.x, r * 1.50 + stride, u.y),
                Vec3::new(r * 0.38, r * 0.38, r * 0.38),
                yaw,
                dark,
                false,
            );
        }
        UnitKind::Tank => {
            // Heavy armored hull + turret cannon
            batch.push_box(
                Vec3::new(u.x, 0.13 + stride * 0.5, u.y),
                Vec3::new(r * 1.15, 0.12, r * 0.92),
                yaw,
                col,
                false,
            );
            batch.push_box(
                Vec3::new(u.x, 0.28 + stride * 0.5, u.y),
                Vec3::new(r * 0.65, 0.10, r * 0.65),
                yaw,
                dark,
                false,
            );
            let fwd_x = ang.cos();
            let fwd_z = ang.sin();
            batch.push_barrel(
                Vec3::new(u.x, 0.30, u.y),
                Vec3::new(u.x + fwd_x * (r * 1.45), 0.30, u.y + fwd_z * (r * 1.45)),
                0.045,
                rgb(0.75, 0.78, 0.85),
                false,
            );
        }
        UnitKind::Swarm => {
            // Spiky cyber-drone / beast
            batch.push_octahedron(
                Vec3::new(u.x, 0.15 + stride, u.y),
                r * 1.1,
                r * 0.55,
                r * 0.85,
                yaw + sim.elapsed * 3.0,
                col,
                false,
            );
        }
        UnitKind::Boss => {
            // Towering Dreadnought / Dragon Boss with glowing core & wings
            batch.push_frustum(
                Vec3::new(u.x, 0.04 + stride, u.y),
                r * 0.92,
                r * 0.72,
                0.48,
                8,
                yaw,
                col,
                false,
            );
            batch.push_box(
                Vec3::new(u.x, 0.52 + stride, u.y),
                Vec3::new(r * 0.42, 0.18, r * 1.45),
                yaw,
                dark,
                false,
            );
            batch.push_octahedron(
                Vec3::new(u.x, 0.68 + stride, u.y),
                r * 0.52,
                0.24,
                r * 0.52,
                yaw + sim.elapsed * 1.5,
                rgb(1.0, 0.38, 0.18),
                true,
            );
        }
    }

    if u.slow_timer > 0.0 {
        batch.push_ground_ring(
            u.x,
            0.032,
            u.y,
            r * 0.95,
            r * 1.25,
            16,
            rgba_f(0.35, 0.85, 1.0, 0.75),
        );
    }
}

fn draw_drop_3d(batch: &mut Scene3DBatch, drop: &SupplyDrop, ui_time: f32, is_hovered: bool) {
    let ac = match drop.kind {
        DropKind::GoldChest => rgb(0.98, 0.82, 0.12),
        DropKind::IncomeBoost => rgb(0.28, 0.90, 0.52),
        DropKind::BattleFrenzy => rgb(0.22, 0.76, 0.98),
        DropKind::CitadelShield => rgb(0.96, 0.45, 0.72),
    };
    let alpha = if drop.ttl < 4.0 {
        0.45 + 0.55 * (ui_time * 10.0).sin().abs()
    } else {
        1.0
    };
    let bob = 0.42 + (ui_time * 3.6 + drop.id as f32).sin() * 0.09;
    let s = if is_hovered { 0.28 } else { 0.23 };

    batch.push_ground_ring(
        drop.x,
        0.035,
        drop.y,
        0.24,
        0.34,
        20,
        rgba_f(ac[0], ac[1], ac[2], 0.78 * alpha),
    );
    // Vertical glowing light beam column
    batch.push_beam(
        Vec3::new(drop.x, 0.02, drop.y),
        Vec3::new(drop.x, 1.35, drop.y),
        0.08,
        rgba_f(ac[0], ac[1], ac[2], 0.24 * alpha),
    );
    // Spinning glowing crystal
    batch.push_octahedron(
        Vec3::new(drop.x, bob, drop.y),
        s,
        s * 1.35,
        s,
        ui_time * 2.4 + drop.id as f32,
        rgba_f(ac[0], ac[1], ac[2], alpha),
        true,
    );
}

pub struct GlRenderer3D {
    program: glow::Program,
    vao: Option<glow::VertexArray>,
    vbo: glow::Buffer,
    u_vp: Option<glow::UniformLocation>,
    u_eye: Option<glow::UniformLocation>,
    is_embedded: bool,
}

impl GlRenderer3D {
    pub fn new(gl: &glow::Context) -> Result<Self, String> {
        let ver = ShaderVersion::get(gl);
        let ver_decl = ver.version_declaration();

        let (v_src, f_src) = if ver.is_new_shader_interface() {
            (
                format!(
                    "{ver_decl}
uniform mat4 u_vp;
in vec3 a_pos;
in vec3 a_norm;
in vec4 a_col;
out vec3 v_world;
out vec3 v_norm;
out vec4 v_col;
void main() {{
    v_world = a_pos;
    v_norm = a_norm;
    v_col = a_col;
    gl_Position = u_vp * vec4(a_pos, 1.0);
}}"
                ),
                format!(
                    "{ver_decl}
precision mediump float;
uniform vec3 u_eye;
in vec3 v_world;
in vec3 v_norm;
in vec4 v_col;
out vec4 frag_color;
void main() {{
    if (dot(v_norm, v_norm) < 0.001) {{
        frag_color = v_col;
        return;
    }}
    vec3 N = normalize(v_norm);
    if (!gl_FrontFacing) N = -N;
    vec3 L = normalize(vec3(0.45, 0.88, 0.42));
    vec3 V = normalize(u_eye - v_world);
    vec3 H = normalize(L + V);
    float diff = max(dot(N, L), 0.0);
    float wrap = clamp(dot(N, L) * 0.4 + 0.6, 0.0, 1.0);
    float hemi = clamp(N.y * 0.5 + 0.5, 0.0, 1.0);
    vec3 amb = mix(vec3(0.22, 0.24, 0.34), vec3(0.44, 0.48, 0.60), hemi);
    float spec = pow(max(dot(N, H), 0.0), 26.0) * 0.24;
    float rim = pow(1.0 - max(dot(N, V), 0.0), 3.0) * 0.14;
    vec3 lit = v_col.rgb * (amb + diff * 0.68 + wrap * 0.12) + vec3(spec + rim * 0.5);
    frag_color = vec4(lit, v_col.a);
}}"
                ),
            )
        } else {
            (
                format!(
                    "{ver_decl}
uniform mat4 u_vp;
attribute vec3 a_pos;
attribute vec3 a_norm;
attribute vec4 a_col;
varying vec3 v_world;
varying vec3 v_norm;
varying vec4 v_col;
void main() {{
    v_world = a_pos;
    v_norm = a_norm;
    v_col = a_col;
    gl_Position = u_vp * vec4(a_pos, 1.0);
}}"
                ),
                format!(
                    "{ver_decl}
#ifdef GL_ES
precision mediump float;
#endif
uniform vec3 u_eye;
varying vec3 v_world;
varying vec3 v_norm;
varying vec4 v_col;
void main() {{
    if (dot(v_norm, v_norm) < 0.001) {{
        gl_FragColor = v_col;
        return;
    }}
    vec3 N = normalize(v_norm);
    vec3 L = normalize(vec3(0.45, 0.88, 0.42));
    vec3 V = normalize(u_eye - v_world);
    vec3 H = normalize(L + V);
    float diff = max(dot(N, L), 0.0);
    float wrap = clamp(dot(N, L) * 0.4 + 0.6, 0.0, 1.0);
    float hemi = clamp(N.y * 0.5 + 0.5, 0.0, 1.0);
    vec3 amb = mix(vec3(0.22, 0.24, 0.34), vec3(0.44, 0.48, 0.60), hemi);
    float spec = pow(max(dot(N, H), 0.0), 26.0) * 0.24;
    vec3 lit = v_col.rgb * (amb + diff * 0.68 + wrap * 0.12) + vec3(spec);
    gl_FragColor = vec4(lit, v_col.a);
}}"
                ),
            )
        };

        unsafe {
            let program = gl.create_program()?;
            let vs = compile_shader(gl, glow::VERTEX_SHADER, &v_src)?;
            let fs = compile_shader(gl, glow::FRAGMENT_SHADER, &f_src)?;
            gl.attach_shader(program, vs);
            gl.attach_shader(program, fs);
            gl.bind_attrib_location(program, 0, "a_pos");
            gl.bind_attrib_location(program, 1, "a_norm");
            gl.bind_attrib_location(program, 2, "a_col");
            gl.link_program(program);
            if !gl.get_program_link_status(program) {
                let err = gl.get_program_info_log(program);
                gl.delete_shader(vs);
                gl.delete_shader(fs);
                gl.delete_program(program);
                return Err(format!("GL program link failed: {}", err));
            }
            gl.detach_shader(program, vs);
            gl.detach_shader(program, fs);
            gl.delete_shader(vs);
            gl.delete_shader(fs);

            let vao = gl.create_vertex_array().ok();
            let vbo = gl.create_buffer()?;
            let u_vp = gl.get_uniform_location(program, "u_vp");
            let u_eye = gl.get_uniform_location(program, "u_eye");

            Ok(Self {
                program,
                vao,
                vbo,
                u_vp,
                u_eye,
                is_embedded: ver.is_embedded(),
            })
        }
    }

    pub fn destroy(&self, gl: &glow::Context) {
        unsafe {
            gl.delete_buffer(self.vbo);
            if let Some(vao) = self.vao {
                gl.delete_vertex_array(vao);
            }
            gl.delete_program(self.program);
        }
    }

    pub fn draw(&mut self, gl: &glow::Context, scene: &Scene3DBatch) {
        let stride = std::mem::size_of::<Vertex3D>() as i32;
        unsafe {
            gl.use_program(Some(self.program));
            gl.uniform_matrix_4_f32_slice(self.u_vp.as_ref(), false, &scene.view_proj.m);
            gl.uniform_3_f32(self.u_eye.as_ref(), scene.eye.x, scene.eye.y, scene.eye.z);

            if let Some(vao) = self.vao {
                gl.bind_vertex_array(Some(vao));
            }
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.vbo));
            gl.enable_vertex_attrib_array(0);
            gl.vertex_attrib_pointer_f32(0, 3, glow::FLOAT, false, stride, 0);
            gl.enable_vertex_attrib_array(1);
            gl.vertex_attrib_pointer_f32(1, 3, glow::FLOAT, false, stride, 12);
            gl.enable_vertex_attrib_array(2);
            gl.vertex_attrib_pointer_f32(2, 4, glow::FLOAT, false, stride, 24);

            gl.enable(glow::DEPTH_TEST);
            gl.depth_func(glow::LESS);
            gl.depth_mask(true);
            gl.disable(glow::CULL_FACE);
            if self.is_embedded {
                gl.clear_depth_f32(1.0);
            } else {
                gl.clear_depth_f64(1.0);
            }
            gl.clear(glow::DEPTH_BUFFER_BIT);

            if !scene.opaque.is_empty() {
                gl.disable(glow::BLEND);
                let bytes = std::slice::from_raw_parts(
                    scene.opaque.as_ptr() as *const u8,
                    scene.opaque.len() * std::mem::size_of::<Vertex3D>(),
                );
                gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes, glow::STREAM_DRAW);
                gl.draw_arrays(glow::TRIANGLES, 0, scene.opaque.len() as i32);
            }

            if !scene.translucent.is_empty() {
                gl.depth_mask(false);
                gl.enable(glow::BLEND);
                gl.blend_func(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA);
                let bytes = std::slice::from_raw_parts(
                    scene.translucent.as_ptr() as *const u8,
                    scene.translucent.len() * std::mem::size_of::<Vertex3D>(),
                );
                gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes, glow::STREAM_DRAW);
                gl.draw_arrays(glow::TRIANGLES, 0, scene.translucent.len() as i32);
            }

            gl.depth_mask(true);
            gl.disable(glow::DEPTH_TEST);
            gl.bind_buffer(glow::ARRAY_BUFFER, None);
            if let Some(_vao) = self.vao {
                gl.bind_vertex_array(None);
            }
        }
    }
}

unsafe fn compile_shader(
    gl: &glow::Context,
    shader_type: u32,
    source: &str,
) -> Result<glow::Shader, String> {
    let sh = gl.create_shader(shader_type)?;
    gl.shader_source(sh, source);
    gl.compile_shader(sh);
    if !gl.get_shader_compile_status(sh) {
        let log = gl.get_shader_info_log(sh);
        gl.delete_shader(sh);
        return Err(format!("GL shader compile error: {}", log));
    }
    Ok(sh)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math3d::Camera3D;
    use crate::model::{MapLayout, MatchConfig, PlayerAction};
    use crate::sim::GameSim;
    use eframe::egui::{Pos2, Rect};

    #[test]
    fn test_scene_3d_batch_generation() {
        let mut sim = GameSim::new(MatchConfig {
            mode: GameMode::ChaosRandom,
            theme: VisualTheme::SciFi,
            layout: MapLayout::Spiral,
            player_names: vec!["P1".into(), "P2".into()],
            starting_gold: 400,
            starting_hp: 20,
        });
        sim.allow_early_wave = true;
        sim.apply_action(PlayerId::P1, PlayerAction::CallNextWave)
            .unwrap();
        for _ in 0..800 {
            sim.step(1.0 / 60.0);
        }
        let vp_rect = Rect::from_min_size(Pos2::ZERO, eframe::egui::Vec2::new(800.0, 600.0));
        let cam = Camera3D::default_dual();
        let snap = sim.snapshot();
        let batch = build_arena_scene_3d(
            &snap,
            PlayerId::P1,
            None,
            Some(TowerKind::Rapid),
            Some((PlayerId::P1, 2.5, 2.3)),
            400,
            1.0,
            cam.view_proj(vp_rect),
            cam.eye(),
        );
        assert!(batch.opaque.len() > 200);
        assert!(batch.translucent.len() > 12);
    }
}
