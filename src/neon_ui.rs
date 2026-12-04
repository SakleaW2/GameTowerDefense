use std::f32::consts::TAU;

use eframe::egui::{
    self, Align2, Color32, FontId, Painter, Pos2, Rect, Response, Sense, Stroke, Ui, Vec2,
};

pub const NEON_CYAN: Color32 = Color32::from_rgb(34, 211, 238);
pub const NEON_BLUE: Color32 = Color32::from_rgb(59, 130, 246);
pub const NEON_MAGENTA: Color32 = Color32::from_rgb(236, 72, 153);
pub const NEON_PURPLE: Color32 = Color32::from_rgb(168, 85, 247);
pub const NEON_GREEN: Color32 = Color32::from_rgb(34, 197, 94);
pub const NEON_AMBER: Color32 = Color32::from_rgb(245, 158, 11);

/// Animated living neon background with floating particles, pulsing glows, and perimeter light beams.
pub fn draw_animated_neon_backdrop(
    painter: &Painter,
    rect: Rect,
    time: f32,
    accent1: Color32,
    accent2: Color32,
) {
    // Deep cyber obsidian fill
    painter.rect_filled(rect, 0.0_f32, Color32::from_rgb(6, 9, 18));

    // Breathing atmospheric radial corner glows
    let pulse1 = 0.5 + 0.5 * (time * 1.1).sin();
    let pulse2 = 0.5 + 0.5 * (time * 0.9 + 2.0).sin();
    let r_big = rect.width().max(rect.height()) * 0.45;
    painter.circle_filled(
        Pos2::new(rect.left() + rect.width() * 0.14, rect.top() + rect.height() * 0.22),
        r_big,
        Color32::from_rgba_unmultiplied(accent1.r(), accent1.g(), accent1.b(), (10.0 + pulse1 * 12.0) as u8),
    );
    painter.circle_filled(
        Pos2::new(rect.right() - rect.width() * 0.14, rect.bottom() - rect.height() * 0.20),
        r_big,
        Color32::from_rgba_unmultiplied(accent2.r(), accent2.g(), accent2.b(), (10.0 + pulse2 * 12.0) as u8),
    );

    // Subtle drifting horizontal cyber lines
    let spacing = 52.0_f32;
    let drift = (time * 14.0) % spacing;
    let mut y = rect.top() + drift;
    while y < rect.bottom() {
        painter.line_segment(
            [Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)],
            Stroke::new(0.7_f32, Color32::from_rgba_unmultiplied(56, 189, 248, 12)),
        );
        y += spacing;
    }

    // 36 floating glowing neon particles
    for i in 0..36_u32 {
        let h1 = ((i.wrapping_mul(73856093)) ^ 19349663) as f32;
        let h2 = ((i.wrapping_mul(83492791)) ^ 2971215073_u32) as f32;
        let base_x = (h1.sin() * 0.5 + 0.5).clamp(0.0, 1.0);
        let speed = 0.025 + ((i % 5) as f32) * 0.011;
        let y_prog = 1.0 - ((h2.cos() * 0.5 + 0.5 + time * speed) % 1.0);
        let sway = (time * 1.4 + i as f32 * 0.7).sin() * 14.0;
        let px = rect.left() + base_x * rect.width() + sway;
        let py = rect.top() + y_prog * rect.height();
        let rad = 1.6 + (i % 3) as f32 * 1.1;
        let col = if i % 3 == 0 {
            accent2
        } else if i % 3 == 1 {
            NEON_PURPLE
        } else {
            accent1
        };
        let twinkle = (0.45 + 0.55 * (time * 3.0 + i as f32).sin()).clamp(0.1, 1.0);
        painter.circle_filled(
            Pos2::new(px, py),
            rad * 3.4,
            Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), (24.0 * twinkle) as u8),
        );
        painter.circle_filled(
            Pos2::new(px, py),
            rad,
            Color32::from_rgba_unmultiplied(235, 248, 255, (190.0 * twinkle) as u8),
        );
    }

    // Perimeter neon frame + traveling light comets around the whole screen
    let frame = rect.shrink(6.0);
    painter.rect_stroke(
        frame,
        10.0_f32,
        Stroke::new(2.0_f32, Color32::from_rgba_unmultiplied(accent1.r(), accent1.g(), accent1.b(), 45)),
    );
    draw_perimeter_comet(painter, frame, (time * 0.14) % 1.0, accent1);
    draw_perimeter_comet(painter, frame, (time * 0.14 + 0.5) % 1.0, accent2);
    draw_corner_brackets(painter, frame, 18.0, accent1);
}

pub fn draw_perimeter_comet(painter: &Painter, rect: Rect, t: f32, color: Color32) {
    let segs = 12;
    let w = rect.width();
    let h = rect.height();
    let perim = 2.0 * (w + h);
    if perim < 10.0 {
        return;
    }
    let point_at = |u: f32| -> Pos2 {
        let mut d = (u.rem_euclid(1.0)) * perim;
        if d <= w {
            Pos2::new(rect.left() + d, rect.top())
        } else if d <= w + h {
            d -= w;
            Pos2::new(rect.right(), rect.top() + d)
        } else if d <= 2.0 * w + h {
            d -= w + h;
            Pos2::new(rect.right() - d, rect.bottom())
        } else {
            d -= 2.0 * w + h;
            Pos2::new(rect.left(), rect.bottom() - d)
        }
    };

    for s in 0..segs {
        let f = s as f32 / segs as f32;
        let u0 = t - f * 0.06;
        let u1 = t - (f + 1.0 / segs as f32) * 0.06;
        let p0 = point_at(u0);
        let p1 = point_at(u1);
        // Only draw if on same edge (no diagonal jump across corners)
        if (p0.x - p1.x).abs() < 1.5 || (p0.y - p1.y).abs() < 1.5 {
            let alpha = ((1.0 - f) * 210.0) as u8;
            painter.line_segment(
                [p0, p1],
                Stroke::new(3.2 * (1.0 - f * 0.5), Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha)),
            );
        }
    }
    let head = point_at(t);
    painter.circle_filled(head, 5.5, Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 110));
    painter.circle_filled(head, 2.5, Color32::WHITE);
}

pub fn draw_corner_brackets(painter: &Painter, rect: Rect, len: f32, color: Color32) {
    let st = Stroke::new(2.2_f32, Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 210));
    let corners = [
        (rect.left_top(), Vec2::new(len, 0.0), Vec2::new(0.0, len)),
        (rect.right_top(), Vec2::new(-len, 0.0), Vec2::new(0.0, len)),
        (rect.left_bottom(), Vec2::new(len, 0.0), Vec2::new(0.0, -len)),
        (rect.right_bottom(), Vec2::new(-len, 0.0), Vec2::new(0.0, -len)),
    ];
    for (p, dx, dy) in corners {
        painter.line_segment([p, p + dx], st);
        painter.line_segment([p, p + dy], st);
    }
}

/// Renders a dark translucent glass card surrounded by an animated breathing neon aura.
pub fn neon_card<R>(
    ui: &mut Ui,
    time: f32,
    accent: Color32,
    active_orbit: bool,
    inner_margin: f32,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> (Response, R) {
    let pulse = 0.65 + 0.35 * (time * 2.5).sin();
    let frame_res = egui::Frame::none()
        .fill(Color32::from_rgba_unmultiplied(11, 17, 32, 232))
        .rounding(10.0)
        .inner_margin(inner_margin)
        .show(ui, add_contents);

    let rect = frame_res.response.rect;
    let p = ui.painter();

    // Multi-layer outer neon bloom
    p.rect_stroke(
        rect.expand(3.5),
        12.0_f32,
        Stroke::new(3.5_f32, Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), (24.0 * pulse) as u8)),
    );
    p.rect_stroke(
        rect.expand(1.5),
        11.0_f32,
        Stroke::new(2.0_f32, Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), (65.0 * pulse) as u8)),
    );
    p.rect_stroke(
        rect,
        10.0_f32,
        Stroke::new(1.5_f32, Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 210)),
    );
    draw_corner_brackets(p, rect.shrink(1.0), 12.0, accent);

    if active_orbit {
        draw_perimeter_comet(p, rect, (time * 0.22) % 1.0, accent);
    }

    (frame_res.response, frame_res.inner)
}

/// Animated cyber-neon glowing button with hover sweep and corner accents.
pub fn neon_button(
    ui: &mut Ui,
    time: f32,
    label: &str,
    accent: Color32,
    size: Vec2,
    enabled: bool,
) -> Response {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(size, sense);
    let p = ui.painter_at(rect.expand(6.0));
    let hovered = enabled && resp.hovered();
    let down = enabled && resp.is_pointer_button_down_on();
    let pulse = 0.65 + 0.35 * (time * 3.0).sin();

    let bg = if !enabled {
        Color32::from_rgb(20, 26, 38)
    } else if down {
        Color32::from_rgba_unmultiplied(accent.r() / 2, accent.g() / 2, accent.b() / 2, 220)
    } else if hovered {
        Color32::from_rgba_unmultiplied(accent.r() / 3, accent.g() / 3, accent.b() / 3, 225)
    } else {
        Color32::from_rgba_unmultiplied(
            14 + accent.r() / 7,
            20 + accent.g() / 7,
            34 + accent.b() / 7,
            235,
        )
    };

    if enabled && hovered {
        p.rect_stroke(
            rect.expand(3.0),
            10.0_f32,
            Stroke::new(4.0_f32, Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 70)),
        );
    }
    p.rect_filled(rect, 7.0_f32, bg);

    // Subtle animated scan shimmer across hovered button
    if hovered {
        let sweep = (time * 1.4) % 1.0;
        let sx = rect.left() + sweep * rect.width();
        p.line_segment(
            [Pos2::new(sx, rect.top() + 3.0), Pos2::new(sx - 18.0, rect.bottom() - 3.0)],
            Stroke::new(14.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 22)),
        );
    }

    let border_alpha = if !enabled {
        65
    } else if hovered {
        255
    } else {
        (160.0 * pulse) as u8
    };
    p.rect_stroke(
        rect,
        7.0_f32,
        Stroke::new(
            if hovered { 2.0_f32 } else { 1.4_f32 },
            Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), border_alpha),
        ),
    );

    // Side accent bars
    if enabled {
        let bar_col = Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), if hovered { 255 } else { 190 });
        p.line_segment(
            [Pos2::new(rect.left() + 4.0, rect.top() + 7.0), Pos2::new(rect.left() + 4.0, rect.bottom() - 7.0)],
            Stroke::new(3.0_f32, bar_col),
        );
    }

    let text_col = if enabled {
        Color32::from_rgb(245, 250, 255)
    } else {
        Color32::from_rgb(100, 116, 139)
    };
    let font_size = (size.y * 0.36).clamp(12.5, 17.0);
    p.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(font_size),
        text_col,
    );

    resp
}

/// Animated neon radar visualization for LAN lobby discovery.
pub fn draw_radar_scanner(ui: &mut Ui, time: f32, scanning: bool, found_count: usize) {
    let size = Vec2::splat(64.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let p = ui.painter_at(rect.expand(4.0));
    let c = rect.center();
    let r = 28.0_f32;

    p.circle_filled(c, r, Color32::from_rgb(8, 16, 30));
    p.circle_stroke(c, r, Stroke::new(1.5_f32, Color32::from_rgba_unmultiplied(34, 211, 238, 190)));
    p.circle_stroke(c, r * 0.66, Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(34, 211, 238, 85)));
    p.circle_stroke(c, r * 0.33, Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(34, 211, 238, 85)));
    p.line_segment([c - Vec2::new(r, 0.0), c + Vec2::new(r, 0.0)], Stroke::new(0.8_f32, Color32::from_rgba_unmultiplied(34, 211, 238, 70)));
    p.line_segment([c - Vec2::new(0.0, r), c + Vec2::new(0.0, r)], Stroke::new(0.8_f32, Color32::from_rgba_unmultiplied(34, 211, 238, 70)));

    let speed = if scanning { 4.2 } else { 1.4 };
    let ang = time * speed;
    for i in 0..8 {
        let a = ang - i as f32 * 0.10;
        let alpha = ((1.0 - i as f32 / 8.0) * 180.0) as u8;
        let tip = c + Vec2::new(a.cos(), a.sin()) * r;
        p.line_segment(
            [c, tip],
            Stroke::new(2.2_f32, Color32::from_rgba_unmultiplied(34, 211, 238, alpha)),
        );
    }

    for i in 0..found_count.min(4) {
        let a = (i as f32 / 4.0) * TAU + 0.6;
        let bp = c + Vec2::new(a.cos(), a.sin()) * (r * 0.56);
        p.circle_filled(bp, 3.2, NEON_GREEN);
    }
    p.circle_filled(c, 2.5, Color32::WHITE);
}
