#![allow(dead_code)]

use eframe::egui::epaint::Mesh;
use eframe::egui::{
    self, pos2, Align2, Color32, FontFamily, FontId, Painter, Pos2, Rect, Response, Sense, Shape,
    Stroke, Ui, Vec2,
};

pub fn font_medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("medium".into()))
}

pub fn font_bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}

// Единая Sci-Fi / High-Tech палитра для всех 8 экранов Bastion Clash
pub const BG_PANEL: Color32 = Color32::from_rgb(10, 22, 38);
pub const BG_CARD: Color32 = Color32::from_rgb(13, 28, 48);
pub const BG_INSET: Color32 = Color32::from_rgb(8, 18, 32);

pub const BORDER_SUBTLE: Color32 = Color32::from_rgb(48, 76, 104);
pub const BORDER_STRONG: Color32 = Color32::from_rgb(72, 118, 156);

pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(232, 243, 255);
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(164, 192, 220);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(112, 138, 166);

pub const ACCENT_CYAN: Color32 = Color32::from_rgb(63, 212, 255);
pub const ACCENT_BLUE: Color32 = Color32::from_rgb(63, 212, 255);
pub const ACCENT_TEAL: Color32 = Color32::from_rgb(45, 206, 186);
pub const ACCENT_GREEN: Color32 = Color32::from_rgb(66, 221, 96);
pub const ACCENT_GOLD: Color32 = Color32::from_rgb(250, 204, 21);
pub const ACCENT_RED: Color32 = Color32::from_rgb(239, 83, 80);
pub const ACCENT_SLATE: Color32 = Color32::from_rgb(122, 146, 174);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiIcon {
    TowerEmblem,
    Tech,
    Shield,
    Coin,
    TrendUp,
    Lock,
    ArrowUp,
    Crosshair,
    Frost,
    Bolt,
    Play,
    Pause,
    FastForward,
    Help,
    Exit,
    Check,
    Crown,
    Search,
    Users,
    Bot,
    Skull,
    Gear,
}

/// Рисует чёткую векторную иконку сглаженными примитивами.
pub fn draw_icon(painter: &Painter, center: Pos2, size: f32, kind: UiIcon, color: Color32) {
    let r = size * 0.44;
    let st = Stroke::new((size * 0.11).clamp(1.3, 2.4), color);
    let thin = Stroke::new((size * 0.085).clamp(1.1, 1.8), color);

    match kind {
        UiIcon::TowerEmblem => {
            let pts = vec![
                Pos2::new(center.x - r * 0.82, center.y - r * 0.85),
                Pos2::new(center.x + r * 0.82, center.y - r * 0.85),
                Pos2::new(center.x + r * 0.82, center.y + r * 0.1),
                Pos2::new(center.x, center.y + r * 0.96),
                Pos2::new(center.x - r * 0.82, center.y + r * 0.1),
            ];
            painter.add(Shape::convex_polygon(
                pts,
                Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 36),
                st,
            ));
            painter.rect_filled(
                Rect::from_center_size(
                    center + Vec2::new(0.0, r * 0.08),
                    Vec2::new(r * 0.52, r * 0.72),
                ),
                1.5,
                color,
            );
            for dx in [-r * 0.24, 0.0, r * 0.24] {
                painter.rect_filled(
                    Rect::from_center_size(
                        center + Vec2::new(dx, -r * 0.36),
                        Vec2::new(r * 0.16, r * 0.22),
                    ),
                    0.5,
                    color,
                );
            }
        }
        UiIcon::Tech => {
            let a = Pos2::new(center.x - r * 0.58, center.y + r * 0.48);
            let b = Pos2::new(center.x, center.y - r * 0.55);
            let c = Pos2::new(center.x + r * 0.58, center.y + r * 0.48);
            painter.line_segment([a, b], thin);
            painter.line_segment([b, c], thin);
            painter.line_segment(
                [a, c],
                Stroke::new(
                    1.0_f32,
                    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 110),
                ),
            );
            let nr = (r * 0.27).max(2.0);
            painter.circle_filled(b, nr * 1.1, color);
            painter.circle_filled(a, nr * 0.9, color);
            painter.circle_filled(c, nr * 0.9, color);
        }
        UiIcon::Gear => {
            painter.circle_stroke(center, r * 0.54, st);
            painter.circle_filled(center, (r * 0.21).max(1.5), color);
            for k in 0..8 {
                let a = k as f32 * std::f32::consts::FRAC_PI_4;
                let dir = Vec2::angled(a);
                painter.line_segment([center + dir * (r * 0.58), center + dir * (r * 0.88)], st);
            }
        }
        UiIcon::Shield => {
            let pts = vec![
                Pos2::new(center.x - r * 0.78, center.y - r * 0.78),
                Pos2::new(center.x + r * 0.78, center.y - r * 0.78),
                Pos2::new(center.x + r * 0.74, center.y + r * 0.05),
                Pos2::new(center.x, center.y + r * 0.92),
                Pos2::new(center.x - r * 0.74, center.y + r * 0.05),
            ];
            painter.add(Shape::convex_polygon(
                pts,
                Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 40),
                st,
            ));
            painter.line_segment(
                [center - Vec2::new(0.0, r * 0.36), center + Vec2::new(0.0, r * 0.36)],
                thin,
            );
            painter.line_segment(
                [center - Vec2::new(r * 0.34, 0.0), center + Vec2::new(r * 0.34, 0.0)],
                thin,
            );
        }
        UiIcon::Coin => {
            painter.circle_filled(
                center,
                r * 0.88,
                Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 48),
            );
            painter.circle_stroke(center, r * 0.88, st);
            painter.circle_stroke(center, r * 0.46, thin);
        }
        UiIcon::TrendUp => {
            let p1 = Pos2::new(center.x - r * 0.8, center.y + r * 0.52);
            let p2 = Pos2::new(center.x - r * 0.15, center.y - r * 0.05);
            let p3 = Pos2::new(center.x + r * 0.22, center.y + r * 0.22);
            let p4 = Pos2::new(center.x + r * 0.8, center.y - r * 0.56);
            painter.line_segment([p1, p2], st);
            painter.line_segment([p2, p3], st);
            painter.line_segment([p3, p4], st);
            painter.line_segment([p4, p4 + Vec2::new(-r * 0.44, 0.04)], st);
            painter.line_segment([p4, p4 + Vec2::new(-0.04, r * 0.44)], st);
        }
        UiIcon::Lock => {
            let body = Rect::from_center_size(
                center + Vec2::new(0.0, r * 0.25),
                Vec2::new(r * 1.18, r * 0.92),
            );
            painter.rect_filled(
                body,
                2.0,
                Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 45),
            );
            painter.rect_stroke(body, 2.0, thin);
            let top = center + Vec2::new(0.0, -r * 0.22);
            painter.circle_stroke(top, r * 0.38, thin);
        }
        UiIcon::ArrowUp => {
            let top = Pos2::new(center.x, center.y - r * 0.78);
            let bot = Pos2::new(center.x, center.y + r * 0.78);
            painter.line_segment([bot, top], st);
            painter.line_segment([top, Pos2::new(center.x - r * 0.52, center.y - r * 0.16)], st);
            painter.line_segment([top, Pos2::new(center.x + r * 0.52, center.y - r * 0.16)], st);
        }
        UiIcon::Crosshair => {
            painter.circle_stroke(center, r * 0.68, thin);
            painter.line_segment(
                [Pos2::new(center.x - r * 0.95, center.y), Pos2::new(center.x - r * 0.35, center.y)],
                thin,
            );
            painter.line_segment(
                [Pos2::new(center.x + r * 0.35, center.y), Pos2::new(center.x + r * 0.95, center.y)],
                thin,
            );
            painter.line_segment(
                [Pos2::new(center.x, center.y - r * 0.95), Pos2::new(center.x, center.y - r * 0.35)],
                thin,
            );
            painter.line_segment(
                [Pos2::new(center.x, center.y + r * 0.35), Pos2::new(center.x, center.y + r * 0.95)],
                thin,
            );
            painter.circle_filled(center, (r * 0.16).max(1.3), color);
        }
        UiIcon::Frost => {
            for k in 0..3 {
                let a = (k as f32) * (std::f32::consts::PI / 3.0);
                let d = Vec2::new(a.cos(), a.sin()) * (r * 0.88);
                painter.line_segment([center - d, center + d], thin);
            }
            painter.circle_filled(center, (r * 0.22).max(1.5), color);
        }
        UiIcon::Bolt => {
            let pts = [
                Pos2::new(center.x + r * 0.18, center.y - r * 0.88),
                Pos2::new(center.x - r * 0.42, center.y + r * 0.06),
                Pos2::new(center.x + r * 0.08, center.y + r * 0.06),
                Pos2::new(center.x - r * 0.18, center.y + r * 0.88),
                Pos2::new(center.x + r * 0.44, center.y - r * 0.08),
                Pos2::new(center.x - r * 0.06, center.y - r * 0.08),
            ];
            for i in 0..5 {
                painter.line_segment([pts[i], pts[i + 1]], thin);
            }
        }
        UiIcon::Play => {
            let pts = vec![
                Pos2::new(center.x - r * 0.52, center.y - r * 0.72),
                Pos2::new(center.x + r * 0.78, center.y),
                Pos2::new(center.x - r * 0.52, center.y + r * 0.72),
            ];
            painter.add(Shape::convex_polygon(pts, color, Stroke::NONE));
        }
        UiIcon::Pause => {
            let w = (r * 0.34).max(2.2);
            let h = r * 1.32;
            painter.rect_filled(
                Rect::from_center_size(center - Vec2::new(r * 0.36, 0.0), Vec2::new(w, h)),
                1.0,
                color,
            );
            painter.rect_filled(
                Rect::from_center_size(center + Vec2::new(r * 0.36, 0.0), Vec2::new(w, h)),
                1.0,
                color,
            );
        }
        UiIcon::FastForward => {
            for dx in [-r * 0.36, r * 0.26] {
                let c = center + Vec2::new(dx, 0.0);
                let pts = vec![
                    Pos2::new(c.x - r * 0.36, c.y - r * 0.58),
                    Pos2::new(c.x + r * 0.42, c.y),
                    Pos2::new(c.x - r * 0.36, c.y + r * 0.58),
                ];
                painter.add(Shape::convex_polygon(pts, color, Stroke::NONE));
            }
        }
        UiIcon::Help => {
            painter.circle_stroke(center, r * 0.86, thin);
            painter.text(
                center,
                Align2::CENTER_CENTER,
                "?",
                FontId::proportional((size * 0.62).max(10.0)),
                color,
            );
        }
        UiIcon::Exit => {
            let d = r * 0.56;
            painter.line_segment([center - Vec2::new(d, d), center + Vec2::new(d, d)], st);
            painter.line_segment(
                [Pos2::new(center.x + d, center.y - d), Pos2::new(center.x - d, center.y + d)],
                st,
            );
        }
        UiIcon::Check => {
            let p1 = Pos2::new(center.x - r * 0.68, center.y + r * 0.05);
            let p2 = Pos2::new(center.x - r * 0.14, center.y + r * 0.58);
            let p3 = Pos2::new(center.x + r * 0.72, center.y - r * 0.52);
            painter.line_segment([p1, p2], st);
            painter.line_segment([p2, p3], st);
        }
        UiIcon::Crown => {
            let pts = vec![
                Pos2::new(center.x - r * 0.78, center.y + r * 0.55),
                Pos2::new(center.x - r * 0.82, center.y - r * 0.38),
                Pos2::new(center.x - r * 0.32, center.y + r * 0.08),
                Pos2::new(center.x, center.y - r * 0.65),
                Pos2::new(center.x + r * 0.32, center.y + r * 0.08),
                Pos2::new(center.x + r * 0.82, center.y - r * 0.38),
                Pos2::new(center.x + r * 0.78, center.y + r * 0.55),
            ];
            painter.add(Shape::convex_polygon(
                pts,
                Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 65),
                thin,
            ));
        }
        UiIcon::Search => {
            let lens_c = center - Vec2::new(r * 0.18, r * 0.18);
            painter.circle_stroke(lens_c, r * 0.56, st);
            painter.line_segment(
                [lens_c + Vec2::splat(r * 0.4), center + Vec2::splat(r * 0.82)],
                st,
            );
        }
        UiIcon::Users => {
            painter.circle_filled(center + Vec2::new(-r * 0.25, -r * 0.34), r * 0.32, color);
            painter.rect_filled(
                Rect::from_center_size(
                    center + Vec2::new(-r * 0.25, r * 0.34),
                    Vec2::new(r * 0.88, r * 0.56),
                ),
                3.0,
                color,
            );
            painter.circle_filled(
                center + Vec2::new(r * 0.42, -r * 0.24),
                r * 0.24,
                Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 170),
            );
        }
        UiIcon::Bot => {
            let head = Rect::from_center_size(
                center + Vec2::new(0.0, r * 0.12),
                Vec2::new(r * 1.32, r * 1.02),
            );
            painter.rect_stroke(head, 3.0, thin);
            painter.line_segment(
                [Pos2::new(center.x, head.top()), Pos2::new(center.x, center.y - r * 0.82)],
                thin,
            );
            painter.circle_filled(Pos2::new(center.x, center.y - r * 0.85), (r * 0.15).max(1.5), color);
            painter.circle_filled(
                Pos2::new(center.x - r * 0.28, center.y + r * 0.08),
                (r * 0.14).max(1.4),
                color,
            );
            painter.circle_filled(
                Pos2::new(center.x + r * 0.28, center.y + r * 0.08),
                (r * 0.14).max(1.4),
                color,
            );
        }
        UiIcon::Skull => {
            let fill = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 230);
            painter.circle_filled(center - Vec2::new(0.0, r * 0.14), r * 0.66, fill);
            painter.rect_filled(
                Rect::from_center_size(
                    center + Vec2::new(0.0, r * 0.44),
                    Vec2::new(r * 0.72, r * 0.50),
                ),
                2.0,
                fill,
            );
            let eye_col = Color32::from_rgb(10, 22, 36);
            painter.circle_filled(
                center + Vec2::new(-r * 0.25, -r * 0.08),
                (r * 0.17).max(1.6),
                eye_col,
            );
            painter.circle_filled(
                center + Vec2::new(r * 0.25, -r * 0.08),
                (r * 0.17).max(1.6),
                eye_col,
            );
            for dx in [-r * 0.18, 0.0, r * 0.18] {
                painter.line_segment(
                    [center + Vec2::new(dx, r * 0.44), center + Vec2::new(dx, r * 0.68)],
                    Stroke::new((r * 0.10).max(1.0), eye_col),
                );
            }
        }
    }
}

/// Скошенный восьмиугольный контур Sci-Fi панели / кнопки.
pub fn chamfer_points(rect: Rect, cut: f32) -> Vec<Pos2> {
    let c = cut.min(rect.width() * 0.26).min(rect.height() * 0.26);
    vec![
        pos2(rect.left() + c, rect.top()),
        pos2(rect.right() - c, rect.top()),
        pos2(rect.right(), rect.top() + c),
        pos2(rect.right(), rect.bottom() - c),
        pos2(rect.right() - c, rect.bottom()),
        pos2(rect.left() + c, rect.bottom()),
        pos2(rect.left(), rect.bottom() - c),
        pos2(rect.left(), rect.top() + c),
    ]
}

/// Единая Sci-Fi панель со скошенными углами, внутренним кантом и верхним бликом.
pub fn draw_chamfer_panel(
    painter: &Painter,
    rect: Rect,
    cut: f32,
    fill: Color32,
    border: Color32,
    glow: bool,
) {
    let pts = chamfer_points(rect, cut);
    if glow {
        painter.add(Shape::convex_polygon(
            chamfer_points(rect.expand(3.0), cut + 2.0),
            Color32::from_rgba_unmultiplied(border.r(), border.g(), border.b(), 26),
            Stroke::NONE,
        ));
    }
    painter.add(Shape::convex_polygon(
        pts.clone(),
        fill,
        Stroke::new(1.5_f32, border),
    ));
    let inner_c = (cut - 2.0).max(2.0);
    if rect.width() > 28.0 && rect.height() > 22.0 {
        painter.add(Shape::closed_line(
            chamfer_points(rect.shrink(2.0), inner_c),
            Stroke::new(0.8_f32, border.gamma_multiply(0.28)),
        ));
        let inset_x = (cut + 8.0).min(rect.width() * 0.25);
        painter.line_segment(
            [
                pos2(rect.left() + inset_x, rect.top() + 2.2),
                pos2(rect.right() - inset_x, rect.top() + 2.2),
            ],
            Stroke::new(1.5_f32, border.gamma_multiply(0.55)),
        );
    }
}

/// Плавное радиальное свечение без ступенчатых полос (вершинный градиент).
pub fn draw_radial_glow(painter: &Painter, center: Pos2, radius: f32, color: Color32, center_alpha: u8) {
    let segs = 28_usize;
    let mut mesh = Mesh::default();
    mesh.colored_vertex(
        center,
        Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), center_alpha),
    );
    let edge_col = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 0);
    for i in 0..segs {
        let a = i as f32 * std::f32::consts::TAU / segs as f32;
        mesh.colored_vertex(center + Vec2::angled(a) * radius, edge_col);
    }
    for i in 0..segs as u32 {
        let next = if i + 1 < segs as u32 { i + 1 } else { 0 };
        mesh.add_triangle(0, i + 1, next + 1);
    }
    painter.add(Shape::mesh(mesh));
}

/// Отрисовывает единую скошенную Sci-Fi кнопку по цвету акцента (`ACCENT_GREEN`, `ACCENT_CYAN`, `ACCENT_RED`, `ACCENT_GOLD`, `ACCENT_SLATE`).
pub fn draw_scifi_button_visual(
    painter: &Painter,
    rect: Rect,
    accent: Color32,
    enabled: bool,
    hovered: bool,
    down: bool,
    is_primary_green: bool,
) {
    let cut = rect.height().min(rect.width()) * 0.22;
    let pts = chamfer_points(rect, cut);

    let is_red = accent.r() > 190 && accent.g() < 120;
    let is_gold = accent.r() > 210 && accent.g() > 160 && accent.b() < 100;
    let is_slate = accent.r().abs_diff(accent.b()) < 60 && accent.g() < 170;

    let (top, mid, edge) = if !enabled {
        ([29, 43, 56], [14, 24, 34], TEXT_MUTED.gamma_multiply(0.55))
    } else if is_primary_green {
        if down {
            ([26, 145, 40], [10, 62, 22], Color32::from_rgb(113, 250, 133))
        } else if hovered {
            ([66, 221, 74], [16, 94, 26], Color32::from_rgb(113, 250, 133))
        } else {
            ([36, 181, 52], [8, 69, 23], Color32::from_rgb(98, 240, 124))
        }
    } else if is_red {
        if down {
            ([122, 32, 38], [58, 16, 20], Color32::from_rgb(248, 113, 113))
        } else if hovered {
            ([176, 46, 52], [84, 20, 26], Color32::from_rgb(252, 129, 129))
        } else {
            ([138, 36, 42], [62, 16, 22], Color32::from_rgb(239, 83, 80))
        }
    } else if is_gold {
        if down {
            ([132, 92, 18], [62, 42, 10], Color32::from_rgb(253, 224, 71))
        } else if hovered {
            ([182, 128, 26], [88, 58, 12], Color32::from_rgb(253, 224, 71))
        } else {
            ([148, 102, 20], [66, 44, 10], Color32::from_rgb(250, 204, 21))
        }
    } else if is_slate {
        if hovered {
            ([56, 78, 102], [22, 34, 48], Color32::from_rgb(164, 192, 220))
        } else {
            ([42, 60, 82], [16, 26, 38], Color32::from_rgb(116, 144, 174))
        }
    } else if down {
        ([32, 74, 112], [11, 28, 46], ACCENT_CYAN)
    } else if hovered {
        ([54, 117, 171], [15, 42, 66], ACCENT_CYAN)
    } else {
        ([41, 79, 118], [11, 25, 43], Color32::from_rgb(98, 176, 224))
    };

    if is_primary_green && enabled {
        for (spread, alpha) in [(8.0_f32, 26_u8), (4.0, 56)] {
            painter.add(Shape::convex_polygon(
                chamfer_points(rect.expand(spread), cut + spread * 0.4),
                Color32::from_rgba_unmultiplied(61, 251, 95, alpha),
                Stroke::NONE,
            ));
        }
    } else if enabled && hovered {
        painter.add(Shape::convex_polygon(
            chamfer_points(rect.expand(3.5), cut + 1.5),
            Color32::from_rgba_unmultiplied(edge.r(), edge.g(), edge.b(), 34),
            Stroke::NONE,
        ));
    }

    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.center(), Color32::from_rgb(mid[0], mid[1], mid[2]));
    for (index, &point) in pts.iter().enumerate() {
        let color = if matches!(index, 0 | 1 | 2 | 7) { top } else { mid };
        mesh.colored_vertex(point, Color32::from_rgb(color[0], color[1], color[2]));
        mesh.add_triangle(0, index as u32 + 1, ((index + 1) % pts.len()) as u32 + 1);
    }
    painter.add(Shape::mesh(mesh));
    painter.add(Shape::closed_line(pts, Stroke::new(1.6_f32, edge)));
}

pub fn tactical_card<R>(
    ui: &mut Ui,
    accent: Color32,
    highlighted: bool,
    inner_margin: f32,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> (Response, R) {
    let border_col = if highlighted {
        accent
    } else {
        BORDER_STRONG
    };
    let frame_res = egui::Frame::none()
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::NONE)
        .inner_margin(inner_margin)
        .show(ui, add_contents);

    let rect = frame_res.response.rect;
    draw_chamfer_panel(
        ui.painter(),
        rect,
        11.0,
        Color32::from_rgba_unmultiplied(10, 22, 38, 240),
        border_col,
        highlighted,
    );
    (frame_res.response, frame_res.inner)
}

/// Заголовок секции с левой цветной полосой-индикатором.
pub fn draw_section_title(ui: &mut Ui, title: &str, accent: Color32, size: f32) {
    ui.horizontal(|ui| {
        let (bar_rect, _) = ui.allocate_exact_size(Vec2::new(4.0, size + 2.0), egui::Sense::hover());
        ui.painter().rect_filled(bar_rect, 2.0, accent);
        ui.label(egui::RichText::new(title).font(font_bold(size)).color(TEXT_PRIMARY));
    });
}

/// Аккуратный бейдж-пилюля.
pub fn draw_pill_badge(
    ui: &mut Ui,
    text: &str,
    text_col: Color32,
    bg_col: Color32,
    border_col: Color32,
    font_size: f32,
) {
    egui::Frame::none()
        .fill(bg_col)
        .stroke(Stroke::new(1.0_f32, border_col))
        .rounding(6.0)
        .inner_margin(egui::Margin::symmetric(7.0, 2.0))
        .show(ui, |ui| {
            ui.label(egui::RichText::new(text).font(font_medium(font_size)).color(text_col));
        });
}

/// Маленький клавиатурный бейдж (keycap) типа [B], [1], [P].
pub fn draw_keycap(painter: &Painter, center: Pos2, key: &str, accent: Color32) {
    let w = (key.len() as f32 * 6.5 + 11.0).max(20.0);
    let h = 17.0_f32;
    let rect = Rect::from_center_size(center, Vec2::new(w, h));
    painter.rect_filled(rect.translate(Vec2::new(0.0, 1.5)), 3.0, Color32::from_rgb(7, 13, 22));
    painter.rect_filled(rect, 3.0, Color32::from_rgb(16, 36, 58));
    painter.rect_stroke(
        rect,
        3.0,
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 175)),
    );
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        key,
        font_medium(10.5),
        TEXT_PRIMARY,
    );
}

/// Единая скошенная Sci-Fi кнопка (совпадает с кнопками главного меню и HUD).
pub fn tactical_button(
    ui: &mut Ui,
    label: &str,
    accent: Color32,
    size: Vec2,
    enabled: bool,
    icon: Option<UiIcon>,
    keycap: Option<&str>,
) -> Response {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(size, sense);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, label));
    let hovered = enabled && (resp.hovered() || resp.has_focus());
    let down = enabled && resp.is_pointer_button_down_on();
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    let p = ui.painter_at(rect.expand(10.0));
    let is_green = accent.g() > accent.b().saturating_add(40) && accent.r() < 140;
    draw_scifi_button_visual(&p, rect, accent, enabled, hovered, down, is_green);

    let text_col = if enabled { TEXT_PRIMARY } else { TEXT_MUTED };
    let icon_col = if !enabled {
        TEXT_MUTED
    } else if is_green {
        Color32::from_rgb(142, 255, 162)
    } else {
        accent
    };

    let right_pad = if let Some(k) = keycap { (k.len() as f32 * 6.5 + 20.0) * 0.5 } else { 0.0 };
    let icon_pad = if icon.is_some() { size.y * 0.72 } else { 14.0 };
    let avail_w = (size.x - icon_pad - right_pad - 12.0).max(36.0);
    let max_by_w = avail_w / (label.chars().count().max(1) as f32 * 0.58);
    let font_size = (size.y * 0.36).clamp(12.0, 17.0).min(max_by_w.max(10.5));
    let icon_size = (size.y * 0.44).clamp(14.0, 20.0);

    if let Some(ic) = icon {
        let ic_x = rect.left() + size.y * 0.50;
        draw_icon(&p, Pos2::new(ic_x, rect.center().y), icon_size, ic, icon_col);
    }

    let text_x = if icon.is_some() {
        rect.center().x + 6.0 - right_pad * 0.35
    } else {
        rect.center().x - right_pad * 0.35
    };

    p.text(
        Pos2::new(text_x, rect.center().y),
        Align2::CENTER_CENTER,
        label,
        font_medium(font_size),
        text_col,
    );

    if let Some(k) = keycap {
        let kc_w = (k.len() as f32 * 6.5 + 11.0).max(20.0);
        draw_keycap(
            &p,
            Pos2::new(rect.right() - kc_w * 0.5 - 10.0, rect.center().y),
            k,
            accent,
        );
    }

    resp
}

pub fn tactical_progress_bar(
    ui: &mut Ui,
    label: &str,
    frac: f32,
    fill_col: Color32,
    width: f32,
    height: f32,
) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 4.0, BG_INSET);
    p.rect_stroke(rect, 4.0, Stroke::new(1.0_f32, BORDER_STRONG));

    let f = frac.clamp(0.0, 1.0);
    if f > 0.01 {
        let inner_w = (rect.width() - 3.0) * f;
        let fill_r = Rect::from_min_size(
            rect.min + Vec2::splat(1.5),
            Vec2::new(inner_w.max(2.0), rect.height() - 3.0),
        );
        p.rect_filled(fill_r, 3.0, fill_col);
        let gloss = Rect::from_min_size(
            fill_r.min,
            Vec2::new(fill_r.width(), (fill_r.height() * 0.42).max(2.0)),
        );
        p.rect_filled(gloss, 2.5, Color32::from_rgba_unmultiplied(255, 255, 255, 42));
    }

    let font_sz = (height * 0.66).clamp(10.5, 13.0);
    p.text(
        rect.center() + Vec2::new(0.8, 0.8),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(font_sz),
        Color32::from_rgba_unmultiplied(0, 0, 0, 210),
    );
    p.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(font_sz),
        Color32::WHITE,
    );
}
