use crate::model::{Farm, GameMode, MapLayout, PlayerId, SandboxObstacle, SandboxTileProp, Tower};

pub const DUAL_COLS: i32 = 20;
pub const DUAL_ROWS: i32 = 20;

pub const TUG_COLS: i32 = 22;
pub const TUG_ROWS: i32 = 13;

pub const TRI_COLS: i32 = 26;
pub const TRI_ROWS: i32 = 26;
pub const TRI_NEXUS: (f32, f32) = (13.0, 13.0);

/// Free-placement radii (in tile-world units)
pub const TOWER_RADIUS: f32 = 0.35;
pub const ROAD_HALF_WIDTH: f32 = 0.40;
pub const ROAD_CLEARANCE: f32 = TOWER_RADIUS + ROAD_HALF_WIDTH; // 0.75
pub const TOWER_MIN_SPACING: f32 = TOWER_RADIUS * 2.02; // ~0.707

/// Waypoints in local arena world space for DualArena modes (consistent for all 2..10 players).
pub fn dual_waypoints(layout: MapLayout, _player: PlayerId) -> Vec<(f32, f32)> {
    match layout {
        MapLayout::Snake => vec![
            (0.0, 2.0),
            (16.8, 2.0),
            (16.8, 6.2),
            (3.2, 6.2),
            (3.2, 10.6),
            (16.8, 10.6),
            (16.8, 14.8),
            (3.4, 14.8),
            (3.4, 18.0),
            (17.5, 18.0),
        ],
        MapLayout::Spiral => vec![
            (0.0, 1.8),
            (18.0, 1.8),
            (18.0, 18.0),
            (2.0, 18.0),
            (2.0, 5.2),
            (14.6, 5.2),
            (14.6, 14.6),
            (5.5, 14.6),
            (5.5, 8.6),
            (11.4, 8.6),
            (11.4, 11.4),
        ],
        MapLayout::Zigzag => vec![
            (0.0, 2.5),
            (2.8, 2.5),
            (2.8, 17.2),
            (7.0, 17.2),
            (7.0, 2.4),
            (11.4, 2.4),
            (11.4, 17.2),
            (15.8, 17.2),
            (15.8, 3.0),
            (18.2, 3.0),
            (18.2, 17.2),
        ],
    }
}

/// Waypoints for TugOfWar.
/// `lane` = 0 (Top) or 1 (Bottom).
pub fn tug_waypoints(lane: u8, march_toward: PlayerId) -> Vec<(f32, f32)> {
    let top_lr = [
        (0.9, 3.2),
        (5.5, 3.2),
        (5.5, 4.5),
        (16.5, 4.5),
        (16.5, 3.2),
        (TUG_COLS as f32 - 0.9, 3.2),
    ];
    let mut pts: Vec<(f32, f32)> = if lane == 0 {
        top_lr.to_vec()
    } else {
        top_lr
            .iter()
            .map(|&(x, y)| (x, TUG_ROWS as f32 - y))
            .collect()
    };
    if march_toward.tug_side() == 0 {
        pts.reverse();
    }
    pts
}

/// Dynamic expanding arena dimensions `(cols, rows)` for Cooperative mode (`2..=5` players).
pub fn coop_dimensions(player_count: usize) -> (i32, i32) {
    match player_count.clamp(2, 5) {
        2 => (16, 10),
        3 => (18, 13),
        4 => (20, 16),
        _ => (22, 19),
    }
}

pub fn coop_lane_count(player_count: usize) -> usize {
    player_count.clamp(2, 5)
}

pub fn coop_citadel_pos(player_count: usize) -> (f32, f32) {
    let (cols, rows) = coop_dimensions(player_count);
    (cols as f32 - 1.35, rows as f32 * 0.5)
}

/// Dynamic multi-front AI assault lane `lane` (`0..coop_lane_count(player_count)`).
pub fn coop_waypoints(player_count: usize, lane: usize) -> Vec<(f32, f32)> {
    let n = coop_lane_count(player_count);
    let (cols, rows) = coop_dimensions(player_count);
    let cw = cols as f32;
    let ch = rows as f32;
    let l = lane.min(n - 1);
    let y_margin = 1.65_f32;
    let y_span = (ch - 2.0 * y_margin).max(2.0);
    let y_start = y_margin + (l as f32 / (n - 1) as f32) * y_span;
    let bend = if l % 2 == 0 { 0.85_f32 } else { -0.85_f32 };
    let y_mid = (y_start + bend).clamp(1.25, ch - 1.25);
    let y_gate = (ch * 0.5 + (l as f32 - (n - 1) as f32 * 0.5) * 1.15).clamp(1.5, ch - 1.5);
    let (cx, cy) = coop_citadel_pos(player_count);
    vec![
        (0.0, y_start),
        (cw * 0.24, y_start),
        (cw * 0.36, y_mid),
        (cw * 0.62, y_mid),
        (cw - 3.3, y_gate),
        (cx, cy),
    ]
}

/// Citadel world coordinates on the shared 26x26 Triumvirate battlefield.
/// P1 (bottom center), P2 (upper-left flank), P3 (upper-right flank).
pub fn tri_citadel_pos(player: PlayerId) -> (f32, f32) {
    match player.index() {
        0 => (22.2, 22.2),
        1 => (3.8, 15.8),
        _ => (15.8, 3.8),
    }
}

/// Returns which player owns buildable territory at `(x, y)` on the shared Triumvirate board,
/// requiring a buffer from Voronoi frontline borders.
pub fn tri_sector_owner(x: f32, y: f32) -> Option<PlayerId> {
    let mut dists = [0.0_f32; 3];
    for (idx, pid) in [PlayerId::P1, PlayerId::P2, PlayerId::P3].into_iter().enumerate() {
        let (cx, cy) = tri_citadel_pos(pid);
        dists[idx] = (x - cx).hypot(y - cy);
    }
    let mut best_i = 0_usize;
    let mut second = f32::MAX;
    for i in 1..3 {
        if dists[i] < dists[best_i] {
            best_i = i;
        }
    }
    for i in 0..3 {
        if i != best_i {
            second = second.min(dists[i]);
        }
    }
    if second - dists[best_i] >= 0.50 {
        Some(PlayerId(best_i as u8))
    } else {
        None
    }
}

/// Central wave spoke from the shared Frontline Nexus `(13.0, 13.0)` into `target`'s Citadel.
pub fn tri_spoke_waypoints(target: PlayerId) -> Vec<(f32, f32)> {
    let (cx, cy) = tri_citadel_pos(target);
    match target.index() {
        0 => vec![TRI_NEXUS, (16.8, 18.2), (19.8, 18.6), (cx, cy)],
        1 => vec![TRI_NEXUS, (8.9, 16.4), (6.4, 14.8), (cx, cy)],
        _ => vec![TRI_NEXUS, (16.4, 8.9), (14.8, 6.4), (cx, cy)],
    }
}

/// Inter-player border frontline road from `sender` territory edge straight into `target` Citadel.
pub fn tri_frontline_waypoints(sender: PlayerId, target: PlayerId) -> Vec<(f32, f32)> {
    let (sx, sy) = tri_citadel_pos(sender);
    let (tx, ty) = tri_citadel_pos(target);
    let mut pts = match (sender.index(), target.index()) {
        (0, 1) | (1, 0) => vec![(20.6, 22.5), (13.0, 22.8), (6.9, 19.6), (3.8, 15.8)],
        (1, 2) | (2, 1) => vec![(3.8, 15.8), (4.9, 8.9), (8.9, 4.9), (15.8, 3.8)],
        _ => vec![(22.5, 20.6), (22.8, 13.0), (19.6, 6.9), (15.8, 3.8)],
    };
    let d_start = (pts[0].0 - sx).hypot(pts[0].1 - sy);
    let d_end = (pts[pts.len() - 1].0 - sx).hypot(pts[pts.len() - 1].1 - sy);
    if d_end < d_start {
        pts.reverse();
    }
    // Ensure final endpoint locks cleanly onto target citadel center
    if let Some(last) = pts.last_mut() {
        *last = (tx, ty);
    }
    pts
}

/// All 6 visual roads on the shared Triumvirate battlefield (3 Nexus spokes + 3 border frontlines).
pub fn tri_all_roads() -> [Vec<(f32, f32)>; 6] {
    [
        tri_spoke_waypoints(PlayerId::P1),
        tri_spoke_waypoints(PlayerId::P2),
        tri_spoke_waypoints(PlayerId::P3),
        tri_frontline_waypoints(PlayerId::P1, PlayerId::P2),
        tri_frontline_waypoints(PlayerId::P2, PlayerId::P3),
        tri_frontline_waypoints(PlayerId::P3, PlayerId::P1),
    ]
}

pub fn path_total_length(pts: &[(f32, f32)]) -> f32 {
    pts.windows(2)
        .map(|w| {
            let dx = w[1].0 - w[0].0;
            let dy = w[1].1 - w[0].1;
            (dx * dx + dy * dy).sqrt()
        })
        .sum()
}

pub fn sample_path(pts: &[(f32, f32)], dist: f32) -> (f32, f32, bool) {
    let mut remaining = dist.max(0.0);
    for w in pts.windows(2) {
        let dx = w[1].0 - w[0].0;
        let dy = w[1].1 - w[0].1;
        let seg_len = (dx * dx + dy * dy).sqrt();
        if seg_len <= f32::EPSILON {
            continue;
        }
        if remaining <= seg_len {
            let t = remaining / seg_len;
            return (w[0].0 + dx * t, w[0].1 + dy * t, false);
        }
        remaining -= seg_len;
    }
    let last = pts.last().copied().unwrap_or((0.0, 0.0));
    (last.0, last.1, true)
}

pub fn dist_point_to_segment(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let abx = bx - ax;
    let aby = by - ay;
    let len_sq = abx * abx + aby * aby;
    if len_sq <= f32::EPSILON {
        return ((px - ax).powi(2) + (py - ay).powi(2)).sqrt();
    }
    let t = (((px - ax) * abx + (py - ay) * aby) / len_sq).clamp(0.0, 1.0);
    let cx = ax + abx * t;
    let cy = ay + aby * t;
    ((px - cx).powi(2) + (py - cy).powi(2)).sqrt()
}

pub fn dist_to_polyline(px: f32, py: f32, pts: &[(f32, f32)]) -> f32 {
    let mut best = f32::MAX;
    for w in pts.windows(2) {
        let d = dist_point_to_segment(px, py, w[0].0, w[0].1, w[1].0, w[1].1);
        if d < best {
            best = d;
        }
    }
    best
}

#[allow(dead_code)]
pub fn dist_to_roads(mode: GameMode, layout: MapLayout, owner: PlayerId, x: f32, y: f32) -> f32 {
    dist_to_roads_with_players(mode, layout, 2, owner, x, y)
}

pub fn dist_to_roads_with_players(
    mode: GameMode,
    layout: MapLayout,
    player_count: usize,
    owner: PlayerId,
    x: f32,
    y: f32,
) -> f32 {
    match mode {
        GameMode::PvpSend
        | GameMode::RaceSurvival
        | GameMode::ChaosRandom
        | GameMode::Sandbox => {
            let pts = dual_waypoints(layout, owner);
            dist_to_polyline(x, y, &pts)
        }
        GameMode::Triumvirate => {
            let mut best = f32::MAX;
            for pts in tri_all_roads() {
                best = best.min(dist_to_polyline(x, y, &pts));
            }
            best
        }
        GameMode::TugOfWar => {
            let top = tug_waypoints(0, PlayerId::P2);
            let bot = tug_waypoints(1, PlayerId::P2);
            dist_to_polyline(x, y, &top).min(dist_to_polyline(x, y, &bot))
        }
        GameMode::CoopVsAi => {
            let lanes = coop_lane_count(player_count);
            let mut best = f32::MAX;
            for l in 0..lanes {
                let pts = coop_waypoints(player_count, l);
                best = best.min(dist_to_polyline(x, y, &pts));
            }
            best
        }
    }
}

/// Validates continuous free-form building placement:
/// - must be inside player's own territory & away from citadels/portals
/// - must not touch any road
/// - must not overlap any existing tower or farm
#[cfg_attr(not(test), allow(dead_code))]
pub fn check_free_placement(
    mode: GameMode,
    layout: MapLayout,
    owner: PlayerId,
    x: f32,
    y: f32,
    towers: &[Tower],
) -> Result<(), &'static str> {
    check_free_placement_full(mode, layout, 2, owner, x, y, towers, &[])
}

#[allow(dead_code)]
pub fn check_free_placement_with_farms(
    mode: GameMode,
    layout: MapLayout,
    owner: PlayerId,
    x: f32,
    y: f32,
    towers: &[Tower],
    farms: &[Farm],
) -> Result<(), &'static str> {
    check_free_placement_full(mode, layout, 2, owner, x, y, towers, farms)
}

#[allow(clippy::too_many_arguments)]
pub fn check_free_placement_full(
    mode: GameMode,
    layout: MapLayout,
    player_count: usize,
    owner: PlayerId,
    x: f32,
    y: f32,
    towers: &[Tower],
    farms: &[Farm],
) -> Result<(), &'static str> {
    if !x.is_finite() || !y.is_finite() {
        return Err("Некорректные координаты");
    }

    match mode {
        GameMode::PvpSend
        | GameMode::RaceSurvival
        | GameMode::ChaosRandom
        | GameMode::Sandbox => {
            if x < 0.42 || x > DUAL_COLS as f32 - 0.42 || y < 0.42 || y > DUAL_ROWS as f32 - 0.42 {
                return Err("Выход за границы вашей арены");
            }
            let wps = dual_waypoints(layout, owner);
            let spawn = wps[0];
            let base = wps.last().copied().unwrap_or((8.5, 8.6));
            if ((x - spawn.0).powi(2) + (y - spawn.1).powi(2)).sqrt() < 0.80 {
                return Err("Слишком близко к порталу врагов");
            }
            if ((x - base.0).powi(2) + (y - base.1).powi(2)).sqrt() < 0.92 {
                return Err("Слишком близко к вашей цитадели");
            }
        }
        GameMode::Triumvirate => {
            if x < 0.65 || x > TRI_COLS as f32 - 0.65 || y < 0.65 || y > TRI_ROWS as f32 - 0.65 {
                return Err("Выход за границы арены Триумвирата");
            }
            if (x - TRI_NEXUS.0).hypot(y - TRI_NEXUS.1) < 1.35 {
                return Err("Слишком близко к центральному Нексусу");
            }
            for pid in [PlayerId::P1, PlayerId::P2, PlayerId::P3] {
                let (cx, cy) = tri_citadel_pos(pid);
                if (x - cx).hypot(y - cy) < 1.20 {
                    return Err("Слишком близко к Цитадели");
                }
            }
            if tri_sector_owner(x, y) != Some(owner) {
                return Err("Строить можно только в своём секторе фронта!");
            }
        }
        GameMode::TugOfWar => {
            if y < 0.42 || y > TUG_ROWS as f32 - 0.42 {
                return Err("Выход за границы карты");
            }
            let valid_x = if owner.tug_side() == 0 {
                (1.25..=(TUG_COLS as f32 * 0.5 - 0.40)).contains(&x)
            } else {
                ((TUG_COLS as f32 * 0.5 + 0.40)..=(TUG_COLS as f32 - 1.25)).contains(&x)
            };
            if !valid_x {
                return Err("Нельзя строить на чужой территории или у цитадели!");
            }
        }
        GameMode::CoopVsAi => {
            let (cols, rows) = coop_dimensions(player_count);
            if x < 0.50 || x > cols as f32 - 0.50 || y < 0.42 || y > rows as f32 - 0.42 {
                return Err("Выход за границы карты обороны");
            }
            let (cx, cy) = coop_citadel_pos(player_count);
            if ((x - cx).powi(2) + (y - cy).powi(2)).sqrt() < 1.12 {
                return Err("Слишком близко к Цитадели союзников");
            }
            for l in 0..coop_lane_count(player_count) {
                let wps = coop_waypoints(player_count, l);
                let sp = wps[0];
                if ((x - sp.0).powi(2) + (y - sp.1).powi(2)).sqrt() < 0.85 {
                    return Err("Слишком близко к порталу врагов");
                }
            }
        }
    }

    if dist_to_roads_with_players(mode, layout, player_count, owner, x, y) < ROAD_CLEARANCE {
        return Err("Нельзя ставить постройку на дорогу!");
    }

    let min_sp_sq = TOWER_MIN_SPACING * TOWER_MIN_SPACING;
    let is_shared = mode.is_shared_board();
    for t in towers {
        if is_shared || t.owner == owner {
            let dx = t.x - x;
            let dy = t.y - y;
            if dx * dx + dy * dy < min_sp_sq {
                return Err("Слишком близко к другому сооружению!");
            }
        }
    }
    for f in farms {
        if is_shared || f.owner == owner {
            let dx = f.x - x;
            let dy = f.y - y;
            if dx * dx + dy * dy < min_sp_sq {
                return Err("Слишком близко к другому сооружению!");
            }
        }
    }

    Ok(())
}

/// Candidate free-placement points for AI bot (sampled at 0.55-tile resolution)
#[cfg_attr(not(test), allow(dead_code))]
pub fn bot_candidate_spots(mode: GameMode, layout: MapLayout, owner: PlayerId) -> Vec<(f32, f32)> {
    bot_candidate_spots_with_players(mode, layout, 2, owner)
}

pub fn bot_candidate_spots_with_players(
    mode: GameMode,
    layout: MapLayout,
    player_count: usize,
    owner: PlayerId,
) -> Vec<(f32, f32)> {
    let mut out = Vec::new();
    let (x_min, x_max, y_max) = match mode {
        GameMode::TugOfWar => {
            let half = TUG_COLS as f32 * 0.5;
            if owner.tug_side() == 0 {
                (1.4, half - 0.65, TUG_ROWS as f32 - 0.65)
            } else {
                (half + 0.65, TUG_COLS as f32 - 1.4, TUG_ROWS as f32 - 0.65)
            }
        }
        GameMode::CoopVsAi => {
            let (cols, rows) = coop_dimensions(player_count);
            (0.85, cols as f32 - 1.35, rows as f32 - 0.65)
        }
        GameMode::Triumvirate => (0.85, TRI_COLS as f32 - 0.85, TRI_ROWS as f32 - 0.85),
        _ => (0.65, DUAL_COLS as f32 - 0.65, DUAL_ROWS as f32 - 0.65),
    };
    let mut y = 0.65_f32;
    while y <= y_max {
        let mut x = x_min;
        while x <= x_max {
            if check_free_placement_full(mode, layout, player_count, owner, x, y, &[], &[]).is_ok()
            {
                out.push((x, y));
            }
            x += 0.55;
        }
        y += 0.55;
    }
    out
}

pub fn sandbox_scaled_waypoints(layout: MapLayout, cols: usize, rows: usize) -> Vec<(f32, f32)> {
    let sx = cols.max(8) as f32 / DUAL_COLS as f32;
    let sy = rows.max(8) as f32 / DUAL_ROWS as f32;
    dual_waypoints(layout, PlayerId::P1)
        .into_iter()
        .map(|(x, y)| (x * sx, y * sy))
        .collect()
}

pub fn project_onto_polyline_dist(px: f32, py: f32, pts: &[(f32, f32)]) -> f32 {
    let mut acc = 0.0_f32;
    let mut best_dist_sq = f32::MAX;
    let mut best_path_d = 0.0_f32;
    for w in pts.windows(2) {
        let ax = w[0].0;
        let ay = w[0].1;
        let bx = w[1].0;
        let by = w[1].1;
        let abx = bx - ax;
        let aby = by - ay;
        let len_sq = abx * abx + aby * aby;
        let seg_len = len_sq.sqrt();
        if len_sq > f32::EPSILON {
            let t = (((px - ax) * abx + (py - ay) * aby) / len_sq).clamp(0.0, 1.0);
            let cx = ax + abx * t;
            let cy = ay + aby * t;
            let d_sq = (px - cx).powi(2) + (py - cy).powi(2);
            if d_sq < best_dist_sq {
                best_dist_sq = d_sq;
                best_path_d = acc + seg_len * t;
            }
        }
        acc += seg_len;
    }
    best_path_d
}

#[allow(clippy::too_many_arguments)]
pub fn check_sandbox_placement(
    cols: usize,
    rows: usize,
    route: &[(f32, f32)],
    extra_portals: &[(f32, f32)],
    obstacles: &[SandboxObstacle],
    towers: &[Tower],
    farms: &[Farm],
    owner: PlayerId,
    x: f32,
    y: f32,
) -> Result<(), &'static str> {
    if !x.is_finite() || !y.is_finite() {
        return Err("Некорректные координаты");
    }
    let w = cols as f32;
    let h = rows as f32;
    if x < 0.42 || x > w - 0.42 || y < 0.42 || y > h - 0.42 {
        return Err("Выход за границы поля песочницы");
    }
    if let Some(&(sx, sy)) = route.first() {
        if ((x - sx).powi(2) + (y - sy).powi(2)).sqrt() < 0.78 {
            return Err("Слишком близко к порталу врагов");
        }
    }
    if let Some(&(bx, by)) = route.last() {
        if ((x - bx).powi(2) + (y - by).powi(2)).sqrt() < 0.90 {
            return Err("Слишком близко к вашей Цитадели");
        }
    }
    for &(px, py) in extra_portals {
        if ((x - px).powi(2) + (y - py).powi(2)).sqrt() < 0.78 {
            return Err("Слишком близко к дополнительному порталу");
        }
    }
    if dist_to_polyline(x, y, route) < ROAD_CLEARANCE {
        return Err("Нельзя ставить постройку на дорогу!");
    }
    for ob in obstacles {
        if ob.kind == SandboxTileProp::Obstacle {
            if ((x - ob.x).powi(2) + (y - ob.y).powi(2)).sqrt() < 0.64 {
                return Err("Место занято препятствием!");
            }
        }
    }
    let min_sp_sq = TOWER_MIN_SPACING * TOWER_MIN_SPACING;
    for t in towers {
        if t.owner == owner && (t.x - x).powi(2) + (t.y - y).powi(2) < min_sp_sq {
            return Err("Слишком близко к другому сооружению!");
        }
    }
    for f in farms {
        if f.owner == owner && (f.x - x).powi(2) + (f.y - y).powi(2) < min_sp_sq {
            return Err("Слишком близко к другому сооружению!");
        }
    }
    Ok(())
}
