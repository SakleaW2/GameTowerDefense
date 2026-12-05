use std::f32::consts::TAU;

use eframe::egui::{
    self, Align2, Color32, FontId, Painter, Pos2, Rect, Response, Sense, Shape, Stroke, Ui, Vec2,
};

// Спокойная, контрастная тактическая палитра («Tactical Slate & Gold»)
pub const BG_APP: Color32 = Color32::from_rgb(19, 23, 31);
pub const BG_PANEL: Color32 = Color32::from_rgb(27, 33, 44);
pub const BG_CARD: Color32 = Color32::from_rgb(35, 43, 57);
pub const BG_INSET: Color32 = Color32::from_rgb(22, 27, 36);

pub const BORDER_SUBTLE: Color32 = Color32::from_rgb(58, 70, 90);
pub const BORDER_STRONG: Color32 = Color32::from_rgb(86, 104, 134);

pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(236, 241, 248);
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(156, 170, 192);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(112, 124, 145);

pub const ACCENT_BLUE: Color32 = Color32::from_rgb(74, 158, 255);
pub const ACCENT_TEAL: Color32 = Color32::from_rgb(56, 182, 178);
pub const ACCENT_GREEN: Color32 = Color32::from_rgb(62, 200, 138);
pub const ACCENT_GOLD: Color32 = Color32::from_rgb(238, 186, 68);
pub const ACCENT_RED: Color32 = Color32::from_rgb(222, 94, 94);
pub const ACCENT_SLATE: Color32 = Color32::from_rgb(142, 154, 176);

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
}

/// Рисует чёткую векторную иконку сглаженными примитивами (никаких битых системных эмодзи).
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
            // Силуэт башни внутри щита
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
            // Разветвлённое дерево узлов технологий
            let a = Pos2::new(center.x - r * 0.58, center.y + r * 0.48);
            let b = Pos2::new(center.x, center.y - r * 0.55);
            let c = Pos2::new(center.x + r * 0.58, center.y + r * 0.48);
            painter.line_segment([a, b], thin);
            painter.line_segment([b, c], thin);
            painter.line_segment([a, c], Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 110)));
            let nr = (r * 0.27).max(2.0);
            painter.circle_filled(b, nr * 1.1, color);
            painter.circle_filled(a, nr * 0.9, color);
            painter.circle_filled(c, nr * 0.9, color);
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
            painter.circle_filled(center, r * 0.88, Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 48));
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
            painter.rect_filled(body, 2.0, Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 45));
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
            painter.line_segment([Pos2::new(center.x - r * 0.95, center.y), Pos2::new(center.x - r * 0.35, center.y)], thin);
            painter.line_segment([Pos2::new(center.x + r * 0.35, center.y), Pos2::new(center.x + r * 0.95, center.y)], thin);
            painter.line_segment([Pos2::new(center.x, center.y - r * 0.95), Pos2::new(center.x, center.y - r * 0.35)], thin);
            painter.line_segment([Pos2::new(center.x, center.y + r * 0.35), Pos2::new(center.x, center.y + r * 0.95)], thin);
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
            painter.rect_filled(Rect::from_center_size(center - Vec2::new(r * 0.36, 0.0), Vec2::new(w, h)), 1.0, color);
            painter.rect_filled(Rect::from_center_size(center + Vec2::new(r * 0.36, 0.0), Vec2::new(w, h)), 1.0, color);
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
            painter.line_segment([Pos2::new(center.x + d, center.y - d), Pos2::new(center.x - d, center.y + d)], st);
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
                Rect::from_center_size(center + Vec2::new(-r * 0.25, r * 0.34), Vec2::new(r * 0.88, r * 0.56)),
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
            let head = Rect::from_center_size(center + Vec2::new(0.0, r * 0.12), Vec2::new(r * 1.32, r * 1.02));
            painter.rect_stroke(head, 3.0, thin);
            painter.line_segment([Pos2::new(center.x, head.top()), Pos2::new(center.x, center.y - r * 0.82)], thin);
            painter.circle_filled(Pos2::new(center.x, center.y - r * 0.85), (r * 0.15).max(1.5), color);
            painter.circle_filled(Pos2::new(center.x - r * 0.28, center.y + r * 0.08), (r * 0.14).max(1.4), color);
            painter.circle_filled(Pos2::new(center.x + r * 0.28, center.y + r * 0.08), (r * 0.14).max(1.4), color);
        }
    }
}

/// Ровный, глубокий сланцевый фон приложения с деликатной разметкой без неона и мерцания.
pub fn draw_app_backdrop(painter: &Painter, rect: Rect) {
    painter.rect_filled(rect, 0.0_f32, BG_APP);
    // Тонкая, едва заметная тактическая сетка для глубины
    let step = 64.0_f32;
    let line_col = Color32::from_rgba_unmultiplied(120, 142, 175, 10);
    let mut x = rect.left() + step;
    while x < rect.right() {
        painter.line_segment([Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())], Stroke::new(1.0_f32, line_col));
        x += step;
    }
    let mut y = rect.top() + step;
    while y < rect.bottom() {
        painter.line_segment([Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)], Stroke::new(1.0_f32, line_col));
        y += step;
    }
    // Аккуратная окантовка окна
    painter.rect_stroke(rect.shrink(1.0), 0.0_f32, Stroke::new(1.5_f32, Color32::from_rgb(13, 16, 22)));
}

/// Объёмная тактическая карточка с верхней световой кромкой, мягкой тенью и цветным акцентом.
pub fn tactical_card<R>(
    ui: &mut Ui,
    accent: Color32,
    highlighted: bool,
    inner_margin: f32,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> (Response, R) {
    let border_col = if highlighted {
        Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 195)
    } else {
        BORDER_SUBTLE
    };
    let frame_res = egui::Frame::none()
        .fill(BG_CARD)
        .stroke(Stroke::new(1.0_f32, border_col))
        .rounding(8.0)
        .inner_margin(inner_margin)
        .show(ui, add_contents);

    let rect = frame_res.response.rect;
    let p = ui.painter();
    // Тень под панелью
    p.rect_stroke(
        rect.expand(1.5),
        9.0_f32,
        Stroke::new(2.0_f32, Color32::from_rgba_unmultiplied(0, 0, 0, 75)),
    );
    // Деликатный верхний скос-блик и верхняя полоса акцента
    p.line_segment(
        [Pos2::new(rect.left() + 8.0, rect.top() + 1.0), Pos2::new(rect.right() - 8.0, rect.top() + 1.0)],
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 22)),
    );
    if highlighted {
        p.line_segment(
            [Pos2::new(rect.left() + 10.0, rect.top() + 1.5), Pos2::new(rect.right() - 10.0, rect.top() + 1.5)],
            Stroke::new(2.2_f32, Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 210)),
        );
    }

    (frame_res.response, frame_res.inner)
}

/// Заголовок секции с левой цветной полосой-индикатором.
pub fn draw_section_title(ui: &mut Ui, title: &str, accent: Color32, size: f32) {
    ui.horizontal(|ui| {
        let (bar_rect, _) = ui.allocate_exact_size(Vec2::new(4.0, size + 2.0), egui::Sense::hover());
        ui.painter().rect_filled(bar_rect, 2.0, accent);
        ui.label(egui::RichText::new(title).size(size).strong().color(TEXT_PRIMARY));
    });
}

/// Аккуратный бейдж-пилюля (тег статуса, режима или бонуса).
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
        .rounding(4.0)
        .inner_margin(egui::Margin::symmetric(6.0, 2.0))
        .show(ui, |ui| {
            ui.label(egui::RichText::new(text).size(font_size).strong().color(text_col));
        });
}

/// Маленький клавиатурный бейдж (keycap) типа [B], [1], [Space].
pub fn draw_keycap(painter: &Painter, center: Pos2, key: &str, accent: Color32) {
    let w = (key.len() as f32 * 6.5 + 10.0).max(19.0);
    let h = 16.0_f32;
    let rect = Rect::from_center_size(center, Vec2::new(w, h));
    painter.rect_filled(rect.translate(Vec2::new(0.0, 1.5)), 3.5, Color32::from_rgb(13, 16, 22));
    painter.rect_filled(rect, 3.5, Color32::from_rgb(44, 53, 70));
    painter.rect_stroke(
        rect,
        3.5,
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 150)),
    );
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        key,
        FontId::proportional(10.0),
        TEXT_PRIMARY,
    );
}

/// Премиальная тактическая кнопка с векторной иконкой и опциональным keycap справа.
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
    let p = ui.painter_at(rect.expand(2.0));
    let hovered = enabled && resp.hovered();
    let down = enabled && resp.is_pointer_button_down_on();

    let mix = |base: Color32, f: f32, add: f32| -> Color32 {
        Color32::from_rgb(
            (add + base.r() as f32 * f).clamp(0.0, 255.0) as u8,
            (add + base.g() as f32 * f).clamp(0.0, 255.0) as u8,
            (add + base.b() as f32 * f).clamp(0.0, 255.0) as u8,
        )
    };

    let (top_bg, bot_bg) = if !enabled {
        (Color32::from_rgb(35, 40, 50), Color32::from_rgb(29, 34, 43))
    } else if down {
        (mix(accent, 0.34, 22.0), mix(accent, 0.28, 18.0))
    } else if hovered {
        (mix(accent, 0.56, 36.0), mix(accent, 0.44, 24.0))
    } else {
        (mix(accent, 0.44, 30.0), mix(accent, 0.34, 22.0))
    };

    // Тень под кнопкой
    if enabled && !down {
        p.rect_filled(rect.translate(Vec2::new(0.0, 1.8)), 6.0, Color32::from_rgba_unmultiplied(0, 0, 0, 80));
    }

    // Двухтонный корпус кнопки
    p.rect_filled(rect, 6.0_f32, bot_bg);
    let top_half = Rect::from_min_max(rect.min, Pos2::new(rect.right(), rect.center().y));
    p.rect_filled(top_half, 6.0_f32, top_bg);
    // Выравниваем нижнюю стыковку верхней половины
    let top_mid = Rect::from_min_max(Pos2::new(rect.left(), rect.top() + 5.0), Pos2::new(rect.right(), rect.center().y + 1.0));
    p.rect_filled(top_mid, 0.0_f32, top_bg);

    let border_col = if !enabled {
        Color32::from_rgb(56, 65, 80)
    } else if hovered {
        Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 235)
    } else {
        Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 145)
    };
    p.rect_stroke(rect, 6.0_f32, Stroke::new(1.15_f32, border_col));

    // Деликатный блик сверху
    if enabled {
        p.line_segment(
            [Pos2::new(rect.left() + 6.0, rect.top() + 1.2), Pos2::new(rect.right() - 6.0, rect.top() + 1.2)],
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, if hovered { 48 } else { 26 })),
        );
    }

    let text_col = if enabled {
        Color32::from_rgb(244, 248, 253)
    } else {
        TEXT_MUTED
    };

    let font_size = (size.y * 0.35).clamp(11.5, 16.0);
    let icon_size = (size.y * 0.42).clamp(13.0, 18.0);
    let left_pad = if icon.is_some() { 14.0 + icon_size * 0.5 } else { 0.0 };
    let right_pad = if let Some(k) = keycap { (k.len() as f32 * 6.5 + 18.0) * 0.5 } else { 0.0 };

    if let Some(ic) = icon {
        let ic_x = if size.x > 165.0 {
            rect.left() + 18.0
        } else {
            (rect.center().x - (label.chars().count() as f32 * font_size * 0.25) - 6.0).max(rect.left() + 13.0)
        };
        draw_icon(
            &p,
            Pos2::new(ic_x, rect.center().y),
            icon_size,
            ic,
            if enabled { accent } else { TEXT_MUTED },
        );
    }

    let text_x = if icon.is_some() && size.x > 165.0 {
        rect.center().x + 4.0 - right_pad * 0.4
    } else if icon.is_some() {
        rect.center().x + left_pad * 0.25 - right_pad * 0.35
    } else {
        rect.center().x - right_pad * 0.4
    };

    p.text(
        Pos2::new(text_x, rect.center().y),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(font_size),
        text_col,
    );

    if let Some(k) = keycap {
        let kc_w = (k.len() as f32 * 6.5 + 10.0).max(19.0);
        draw_keycap(
            &p,
            Pos2::new(rect.right() - kc_w * 0.5 - 8.0, rect.center().y),
            k,
            accent,
        );
    }

    resp
}

/// Хорошо читаемый тактический прогресс-бар.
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
    p.rect_stroke(rect, 4.0, Stroke::new(1.0_f32, BORDER_SUBTLE));

    let f = frac.clamp(0.0, 1.0);
    if f > 0.01 {
        let inner_w = (rect.width() - 3.0) * f;
        let fill_r = Rect::from_min_size(
            rect.min + Vec2::splat(1.5),
            Vec2::new(inner_w.max(2.0), rect.height() - 3.0),
        );
        p.rect_filled(fill_r, 3.0, fill_col);
        // Светлый глянец сверху полоски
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

/// Спокойный индикатор поиска локальной сети.
pub fn draw_radar_scanner(ui: &mut Ui, time: f32, scanning: bool, found_count: usize) {
    let size = Vec2::splat(60.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let p = ui.painter_at(rect.expand(2.0));
    let c = rect.center();
    let r = 26.0_f32;

    p.circle_filled(c, r, BG_INSET);
    p.circle_stroke(c, r, Stroke::new(1.4_f32, BORDER_STRONG));
    p.circle_stroke(c, r * 0.62, Stroke::new(1.0_f32, BORDER_SUBTLE));
    p.circle_stroke(c, r * 0.30, Stroke::new(1.0_f32, BORDER_SUBTLE));
    p.line_segment([c - Vec2::new(r, 0.0), c + Vec2::new(r, 0.0)], Stroke::new(0.8_f32, Color32::from_rgba_unmultiplied(74, 158, 255, 70)));
    p.line_segment([c - Vec2::new(0.0, r), c + Vec2::new(0.0, r)], Stroke::new(0.8_f32, Color32::from_rgba_unmultiplied(74, 158, 255, 70)));

    let speed = if scanning { 4.2 } else { 1.4 };
    let ang = time * speed;
    for i in 0..8 {
        let a = ang - i as f32 * 0.10;
        let alpha = ((1.0 - i as f32 / 8.0) * 160.0) as u8;
        let tip = c + Vec2::new(a.cos(), a.sin()) * r;
        p.line_segment(
            [c, tip],
            Stroke::new(2.0_f32, Color32::from_rgba_unmultiplied(74, 158, 255, alpha)),
        );
    }

    for i in 0..found_count.min(4) {
        let a = (i as f32 / 4.0) * TAU + 0.6;
        let bp = c + Vec2::new(a.cos(), a.sin()) * (r * 0.56);
        p.circle_filled(bp, 3.2, ACCENT_GREEN);
    }
    p.circle_filled(c, 2.5, Color32::WHITE);
}
