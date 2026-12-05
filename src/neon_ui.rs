use std::f32::consts::TAU;

use eframe::egui::{
    self, Align2, Color32, FontId, Painter, Rect, Response, Sense, Stroke, Ui, Vec2,
};

// Спокойные классические акцентные цвета без кислотного неона
pub const NEON_CYAN: Color32 = Color32::from_rgb(86, 156, 214);
pub const NEON_BLUE: Color32 = Color32::from_rgb(66, 133, 214);
pub const NEON_MAGENTA: Color32 = Color32::from_rgb(204, 102, 102);
pub const NEON_PURPLE: Color32 = Color32::from_rgb(138, 148, 174);
pub const NEON_GREEN: Color32 = Color32::from_rgb(76, 175, 114);
pub const NEON_AMBER: Color32 = Color32::from_rgb(224, 175, 65);

/// Спокойный классический графитово-сланцевый фон без анимаций и неоновых частиц.
pub fn draw_animated_neon_backdrop(
    painter: &Painter,
    rect: Rect,
    _time: f32,
    _accent1: Color32,
    _accent2: Color32,
) {
    painter.rect_filled(rect, 0.0_f32, Color32::from_rgb(24, 29, 38));
    // Мягкая глубина по краям окна
    painter.rect_stroke(
        rect.shrink(1.0),
        0.0_f32,
        Stroke::new(2.0_f32, Color32::from_rgb(18, 22, 30)),
    );
}

/// Классическая матовая карточка с лёгкой тенью и аккуратной рамкой.
pub fn neon_card<R>(
    ui: &mut Ui,
    _time: f32,
    accent: Color32,
    highlighted: bool,
    inner_margin: f32,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> (Response, R) {
    let border_col = if highlighted {
        Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 185)
    } else {
        Color32::from_rgb(62, 73, 92)
    };
    let frame_res = egui::Frame::none()
        .fill(Color32::from_rgb(33, 40, 52))
        .stroke(Stroke::new(1.0_f32, border_col))
        .rounding(8.0)
        .inner_margin(inner_margin)
        .show(ui, add_contents);

    let rect = frame_res.response.rect;
    let p = ui.painter();
    p.rect_stroke(
        rect.expand(1.0),
        8.5_f32,
        Stroke::new(1.5_f32, Color32::from_rgba_unmultiplied(0, 0, 0, 55)),
    );

    (frame_res.response, frame_res.inner)
}

/// Удобная классическая кнопка с понятным откликом на наведение и нажатие.
pub fn neon_button(
    ui: &mut Ui,
    _time: f32,
    label: &str,
    accent: Color32,
    size: Vec2,
    enabled: bool,
) -> Response {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(size, sense);
    let p = ui.painter_at(rect.expand(2.0));
    let hovered = enabled && resp.hovered();
    let down = enabled && resp.is_pointer_button_down_on();

    let mix = |base: Color32, factor: f32| -> Color32 {
        Color32::from_rgb(
            (32.0 + base.r() as f32 * factor).clamp(0.0, 255.0) as u8,
            (38.0 + base.g() as f32 * factor).clamp(0.0, 255.0) as u8,
            (48.0 + base.b() as f32 * factor).clamp(0.0, 255.0) as u8,
        )
    };

    let bg = if !enabled {
        Color32::from_rgb(36, 41, 51)
    } else if down {
        mix(accent, 0.34)
    } else if hovered {
        mix(accent, 0.56)
    } else {
        mix(accent, 0.44)
    };

    p.rect_filled(rect, 6.0_f32, bg);

    let border_col = if !enabled {
        Color32::from_rgb(58, 66, 80)
    } else if hovered {
        Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 230)
    } else {
        Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 150)
    };
    p.rect_stroke(rect, 6.0_f32, Stroke::new(1.2_f32, border_col));

    let text_col = if enabled {
        Color32::from_rgb(242, 246, 252)
    } else {
        Color32::from_rgb(130, 140, 156)
    };
    let font_size = (size.y * 0.36).clamp(12.5, 16.5);
    p.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(font_size),
        text_col,
    );

    resp
}

/// Спокойный индикатор сканирования локальной сети.
pub fn draw_radar_scanner(ui: &mut Ui, time: f32, scanning: bool, found_count: usize) {
    let size = Vec2::splat(60.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let p = ui.painter_at(rect.expand(2.0));
    let c = rect.center();
    let r = 26.0_f32;

    p.circle_filled(c, r, Color32::from_rgb(28, 35, 46));
    p.circle_stroke(c, r, Stroke::new(1.4_f32, Color32::from_rgb(82, 102, 130)));
    p.circle_stroke(c, r * 0.62, Stroke::new(1.0_f32, Color32::from_rgb(56, 70, 92)));
    p.circle_stroke(c, r * 0.30, Stroke::new(1.0_f32, Color32::from_rgb(56, 70, 92)));
    p.line_segment([c - Vec2::new(r, 0.0), c + Vec2::new(r, 0.0)], Stroke::new(0.8_f32, Color32::from_rgba_unmultiplied(86, 156, 214, 70)));
    p.line_segment([c - Vec2::new(0.0, r), c + Vec2::new(0.0, r)], Stroke::new(0.8_f32, Color32::from_rgba_unmultiplied(86, 156, 214, 70)));

    let speed = if scanning { 4.2 } else { 1.4 };
    let ang = time * speed;
    for i in 0..8 {
        let a = ang - i as f32 * 0.10;
        let alpha = ((1.0 - i as f32 / 8.0) * 160.0) as u8;
        let tip = c + Vec2::new(a.cos(), a.sin()) * r;
        p.line_segment(
            [c, tip],
            Stroke::new(2.0_f32, Color32::from_rgba_unmultiplied(86, 156, 214, alpha)),
        );
    }

    for i in 0..found_count.min(4) {
        let a = (i as f32 / 4.0) * TAU + 0.6;
        let bp = c + Vec2::new(a.cos(), a.sin()) * (r * 0.56);
        p.circle_filled(bp, 3.2, NEON_GREEN);
    }
    p.circle_filled(c, 2.5, Color32::WHITE);
}
