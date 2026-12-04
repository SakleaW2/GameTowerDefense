use crate::model::{GameMode, MapLayout, PlayerId, Tower};

pub const DUAL_COLS: i32 = 10;
pub const DUAL_ROWS: i32 = 10;

pub const TUG_COLS: i32 = 18;
pub const TUG_ROWS: i32 = 10;

/// Free-placement radii (in tile-world units)
pub const TOWER_RADIUS: f32 = 0.35;
pub const ROAD_HALF_WIDTH: f32 = 0.40;
pub const ROAD_CLEARANCE: f32 = TOWER_RADIUS + ROAD_HALF_WIDTH; // 0.75
pub const TOWER_MIN_SPACING: f32 = TOWER_RADIUS * 2.02; // ~0.707

/// Waypoints in local arena world space for DualArena modes (consistent for all 2..10 players).
pub fn dual_waypoints(layout: MapLayout, _player: PlayerId) -> Vec<(f32, f32)> {
    match layout {
        MapLayout::Snake => vec![
            (0.0, 1.5),
            (7.5, 1.5),
            (7.5, 4.5),
            (2.5, 4.5),
            (2.5, 7.5),
            (8.5, 7.5),
            (8.5, 8.6),
        ],
        MapLayout::Spiral => vec![
            (0.0, 1.2),
            (8.8, 1.2),
            (8.8, 8.8),
            (1.2, 8.8),
            (1.2, 3.3),
            (6.7, 3.3),
            (6.7, 6.7),
            (4.2, 6.7),
            (4.2, 5.0),
        ],
        MapLayout::Zigzag => vec![
            (0.0, 2.0),
            (2.2, 2.0),
            (2.2, 8.0),
            (5.0, 8.0),
            (5.0, 1.6),
            (7.8, 1.6),
            (7.8, 8.2),
            (8.8, 8.2),
        ],
    }
}

/// Waypoints for TugOfWar.
/// `lane` = 0 (Top) or 1 (Bottom).
pub fn tug_waypoints(lane: u8, march_toward: PlayerId) -> Vec<(f32, f32)> {
    let top_lr = [
        (0.8, 2.5),
        (4.5, 2.5),
        (4.5, 3.5),
        (13.5, 3.5),
        (13.5, 2.5),
        (17.2, 2.5),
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

pub fn dist_to_roads(mode: GameMode, layout: MapLayout, owner: PlayerId, x: f32, y: f32) -> f32 {
    match mode {
        GameMode::PvpSend | GameMode::RaceSurvival | GameMode::ChaosRandom => {
            let pts = dual_waypoints(layout, owner);
            dist_to_polyline(x, y, &pts)
        }
        GameMode::TugOfWar => {
            let top = tug_waypoints(0, PlayerId::P2);
            let bot = tug_waypoints(1, PlayerId::P2);
            dist_to_polyline(x, y, &top).min(dist_to_polyline(x, y, &bot))
        }
    }
}

/// Validates continuous free-form tower placement:
/// - must be inside player's own territory & away from citadels/portals
/// - must not touch the road
/// - must not overlap any existing tower
pub fn check_free_placement(
    mode: GameMode,
    layout: MapLayout,
    owner: PlayerId,
    x: f32,
    y: f32,
    towers: &[Tower],
) -> Result<(), &'static str> {
    if !x.is_finite() || !y.is_finite() {
        return Err("Некорректные координаты");
    }

    match mode {
        GameMode::PvpSend | GameMode::RaceSurvival | GameMode::ChaosRandom => {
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
        GameMode::TugOfWar => {
            if y < 0.42 || y > TUG_ROWS as f32 - 0.42 {
                return Err("Выход за границы карты");
            }
            let valid_x = if owner.tug_side() == 0 {
                (1.12..=8.62).contains(&x)
            } else {
                (9.38..=16.88).contains(&x)
            };
            if !valid_x {
                return Err("Нельзя строить на чужой территории или у цитадели!");
            }
        }
    }

    if dist_to_roads(mode, layout, owner, x, y) < ROAD_CLEARANCE {
        return Err("Нельзя ставить башню на дорогу!");
    }

    let min_sp_sq = TOWER_MIN_SPACING * TOWER_MIN_SPACING;
    for t in towers {
        let same_space = match mode {
            GameMode::TugOfWar => true,
            _ => t.owner == owner,
        };
        if same_space {
            let dx = t.x - x;
            let dy = t.y - y;
            if dx * dx + dy * dy < min_sp_sq {
                return Err("Слишком близко к другой башне!");
            }
        }
    }

    Ok(())
}

/// Candidate free-placement points for AI bot (sampled at 0.5-tile resolution)
pub fn bot_candidate_spots(mode: GameMode, layout: MapLayout, owner: PlayerId) -> Vec<(f32, f32)> {
    let mut out = Vec::new();
    let (x_min, x_max) = match mode {
        GameMode::TugOfWar => {
            if owner.tug_side() == 0 {
                (1.3, 8.4)
            } else {
                (9.6, 16.7)
            }
        }
        _ => (0.6, DUAL_COLS as f32 - 0.6),
    };
    let mut y = 0.65_f32;
    while y <= 9.35 {
        let mut x = x_min;
        while x <= x_max {
            if check_free_placement(mode, layout, owner, x, y, &[]).is_ok() {
                out.push((x, y));
            }
            x += 0.55;
        }
        y += 0.55;
    }
    out
}
