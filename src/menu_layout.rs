use eframe::egui::{
    self, pos2, vec2, Align2, Color32, FontId, Pos2, Rect, Response, Sense, Shape, Stroke,
    TextureHandle, Ui, Vec2,
};

use crate::ui_kit::{draw_icon, draw_scifi_button_visual, UiIcon, ACCENT_CYAN, ACCENT_RED};

pub const PANEL_SOLID: Color32 = Color32::from_rgb(12, 26, 44);
pub const PALE: Color32 = Color32::from_rgb(227, 240, 255);
pub const MUTED: Color32 = Color32::from_rgb(164, 190, 216);
pub const CYAN: Color32 = Color32::from_rgb(63, 212, 255);
pub const GREEN: Color32 = Color32::from_rgb(113, 250, 133);

fn panel_bg() -> Color32 {
    Color32::from_rgba_unmultiplied(8, 21, 38, 224)
}

pub struct MenuLayout {
    origin: Pos2,
    pub scale: f32,
}

impl MenuLayout {
    const SIZE: Vec2 = vec2(1672.0, 941.0);

    pub fn strip(ui: &Ui) -> Self {
        Self { origin: ui.max_rect().min, scale: ui.available_width() / Self::SIZE.x }
    }

    pub fn in_region(region: Rect, y_min_virtual: f32, y_max_virtual: f32) -> Self {
        let virt_h = (y_max_virtual - y_min_virtual).max(100.0);
        let scale = (region.width() / Self::SIZE.x).min(region.height() / virt_h);
        let used_w = Self::SIZE.x * scale;
        let used_h = virt_h * scale;
        let left = region.center().x - used_w * 0.5;
        let top = region.center().y - used_h * 0.5 - y_min_virtual * scale;
        Self { origin: pos2(left, top), scale }
    }

    pub fn panel(&self, ui: &Ui, bounds: [f32; 4], accent: Color32) {
        let rect = self.rect(bounds);
        let points = bevel(rect, 11.0 * self.scale);
        ui.painter().add(Shape::convex_polygon(
            points.clone(),
            panel_bg(),
            Stroke::new(1.5 * self.scale, accent),
        ));
        // Subtle inner rim
        ui.painter().add(Shape::closed_line(
            bevel(rect.shrink(2.0 * self.scale), (9.0 * self.scale).max(2.0)),
            Stroke::new(0.8 * self.scale, accent.gamma_multiply(0.28)),
        ));
        // Top highlight bar
        ui.painter().line_segment(
            [
                rect.left_top() + vec2(18.0, 2.5) * self.scale,
                rect.right_top() + vec2(-18.0, 2.5) * self.scale,
            ],
            Stroke::new(1.8 * self.scale, accent.gamma_multiply(0.55)),
        );
    }

    pub fn section_panel(&self, ui: &Ui, bounds: [f32; 4], title: &str, accent: Color32) {
        self.panel(ui, bounds, accent);
        let bar_h = 34.0;
        let bar = self.rect([bounds[0] + 6.0, bounds[1] + 5.0, bounds[2] - 12.0, bar_h]);
        ui.painter().rect_filled(
            bar,
            4.0 * self.scale,
            Color32::from_rgba_unmultiplied(18, 40, 66, 200),
        );
        ui.painter().line_segment(
            [pos2(bar.left(), bar.bottom()), pos2(bar.right(), bar.bottom())],
            Stroke::new(self.scale, accent.gamma_multiply(0.55)),
        );
        self.text(
            ui,
            [bounds[0] + 18.0, bounds[1] + 5.0, bounds[2] - 32.0, bar_h],
            title,
            19.5,
            PALE,
            false,
        );
    }

    pub fn sprite(&self, ui: &Ui, texture: &TextureHandle, bounds: [f32; 4], tint: Color32) {
        let slot = self.rect(bounds);
        let size = texture.size_vec2();
        let scale = (slot.width() / size.x.max(1.0)).min(slot.height() / size.y.max(1.0));
        let rect = Rect::from_center_size(slot.center(), size * scale);
        ui.painter().image(texture.id(), rect, Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), tint);
    }

    pub fn sprite_uv(&self, ui: &Ui, texture: &TextureHandle, bounds: [f32; 4], uv: Rect, cell_size: Vec2, tint: Color32) {
        let slot = self.rect(bounds);
        let scale = (slot.width() / cell_size.x.max(1.0)).min(slot.height() / cell_size.y.max(1.0));
        let rect = Rect::from_center_size(slot.center(), cell_size * scale);
        ui.painter().image(texture.id(), rect, uv, tint);
    }

    pub fn image(&self, ui: &Ui, texture: &TextureHandle, bounds: [f32; 4], border: Option<Color32>) {
        let slot = self.rect(bounds);
        let tex_size = texture.size_vec2();
        let slot_ratio = slot.width() / slot.height().max(1.0);
        let tex_ratio = tex_size.x / tex_size.y.max(1.0);
        let uv = if tex_ratio > slot_ratio {
            let w = (slot_ratio / tex_ratio).clamp(0.05, 1.0);
            let pad = (1.0 - w) * 0.5;
            Rect::from_min_max(pos2(pad, 0.0), pos2(1.0 - pad, 1.0))
        } else {
            let h = (tex_ratio / slot_ratio).clamp(0.05, 1.0);
            let pad = (1.0 - h) * 0.5;
            Rect::from_min_max(pos2(0.0, pad), pos2(1.0, 1.0 - pad))
        };
        ui.painter().image(texture.id(), slot, uv, Color32::WHITE);
        if let Some(accent) = border {
            ui.painter().rect_stroke(slot, 3.0 * self.scale, Stroke::new(1.2 * self.scale, accent));
        }
    }

    pub fn rect(&self, [x, y, w, h]: [f32; 4]) -> Rect {
        Rect::from_min_size(self.origin + vec2(x, y) * self.scale, vec2(w, h) * self.scale)
    }

    pub fn fill(&self, ui: &Ui, bounds: [f32; 4], color: Color32) {
        ui.painter().rect_filled(self.rect(bounds), 0.0, color);
    }

    pub fn text(&self, ui: &Ui, bounds: [f32; 4], label: &str, size: f32, color: Color32, center: bool) {
        let rect = self.rect(bounds);
        let painter = ui.painter().with_clip_rect(rect);
        let (point, align) = if center {
            (rect.center(), Align2::CENTER_CENTER)
        } else {
            (rect.left_center(), Align2::LEFT_CENTER)
        };
        painter.text(point, align, label, FontId::proportional(size * self.scale), color);
    }

    pub fn edit(&self, ui: &mut Ui, bounds: [f32; 4], text: &mut String, hint: &str, limit: usize) -> Response {
        ui.put(
            self.rect(bounds),
            egui::TextEdit::singleline(text)
                .font(FontId::proportional(20.0 * self.scale))
                .hint_text(hint)
                .char_limit(limit),
        )
    }

    pub fn button_variant(
        &self,
        ui: &mut Ui,
        bounds: [f32; 4],
        label: &str,
        icon: Option<UiIcon>,
        accent: Color32,
        primary: bool,
        enabled: bool,
    ) -> Response {
        let rect = self.rect(bounds);
        let response = ui.interact(
            rect,
            ui.make_persistent_id((label, bounds[0] as i32, bounds[1] as i32)),
            if enabled { Sense::click() } else { Sense::hover() },
        );
        response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, label));
        let active = response.hovered() || response.has_focus();
        let down = enabled && response.is_pointer_button_down_on();
        if enabled && response.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let painter = ui.painter();
        draw_scifi_button_visual(painter, rect, accent, enabled, active, down, primary);
        let icon_col = if !enabled {
            MUTED
        } else if primary {
            GREEN
        } else if accent == ACCENT_RED {
            ACCENT_RED
        } else {
            CYAN
        };
        let mut text_bounds = bounds;
        if let Some(icon) = icon {
            draw_icon(
                painter,
                rect.left_center() + vec2(rect.height() * 0.46, 0.0),
                rect.height() * 0.42,
                icon,
                icon_col,
            );
            text_bounds[0] += bounds[3] * 0.72;
            text_bounds[2] -= bounds[3] * 0.84;
        }
        let base_font = if primary {
            (bounds[3] * 0.35).min(38.0)
        } else {
            (bounds[3] * 0.42).clamp(15.0, 24.0)
        };
        let fit_font = (text_bounds[2] / (label.chars().count().max(1) as f32 * 0.64)).max(13.0);
        let btn_rect = self.rect(text_bounds);
        let painter = ui.painter().with_clip_rect(btn_rect);
        let f_sz = base_font.min(fit_font) * self.scale;
        let f_id = if primary {
            crate::ui_kit::font_bold(f_sz)
        } else {
            crate::ui_kit::font_medium(f_sz)
        };
        painter.text(
            btn_rect.center(),
            Align2::CENTER_CENTER,
            label,
            f_id,
            if enabled { PALE } else { MUTED },
        );
        response
    }

    pub fn button(
        &self,
        ui: &mut Ui,
        bounds: [f32; 4],
        label: &str,
        icon: Option<UiIcon>,
        primary: bool,
        enabled: bool,
    ) -> Response {
        let accent = if primary { GREEN } else { ACCENT_CYAN };
        self.button_variant(ui, bounds, label, icon, accent, primary, enabled)
    }

    pub fn card(&self, ui: &mut Ui, bounds: [f32; 4], label: &str, selected: bool) -> Response {
        let rect = self.rect(bounds);
        let response = ui.interact(rect, ui.make_persistent_id(label), Sense::click());
        response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, selected, label));
        let outline = if selected || response.hovered() || response.has_focus() {
            CYAN
        } else {
            Color32::from_rgb(75, 118, 154)
        };
        if response.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        ui.painter().add(Shape::convex_polygon(
            bevel(rect, 13.0 * self.scale),
            if selected {
                Color32::from_rgba_unmultiplied(15, 55, 84, 240)
            } else {
                Color32::from_rgba_unmultiplied(10, 24, 41, 228)
            },
            Stroke::new(if selected { 2.4 * self.scale } else { 1.3 * self.scale }, outline),
        ));
        if selected {
            ui.painter().line_segment(
                [
                    rect.left_top() + vec2(18.0, 2.5) * self.scale,
                    rect.right_top() + vec2(-18.0, 2.5) * self.scale,
                ],
                Stroke::new(2.0 * self.scale, CYAN.gamma_multiply(0.85)),
            );
        }
        response
    }

    pub fn step(&self, ui: &mut Ui, bounds: [f32; 4], value: &str, prev: bool, next: bool) -> isize {
        let [x, y, width, height] = bounds;
        let arrow = height * 1.12;
        self.fill(ui, bounds, Color32::from_rgba_unmultiplied(8, 20, 35, 220));
        ui.painter().rect_stroke(
            self.rect(bounds),
            4.0 * self.scale,
            Stroke::new(self.scale, Color32::from_rgb(66, 102, 134)),
        );
        let inner_w = (width - 2.0 * arrow - 8.0).max(40.0);
        let fit = (inner_w / (value.chars().count().max(1) as f32 * 0.58)).max(12.5);
        self.text(ui, [x + arrow + 4.0, y, inner_w, height], value, 21.0_f32.min(fit), PALE, true);
        let left = self.button(ui, [x, y, arrow, height], "‹", None, false, prev);
        let right = self.button(ui, [x + width - arrow, y, arrow, height], "›", None, false, next);
        right.clicked() as isize - left.clicked() as isize
    }

    pub fn radar(&self, ui: &Ui, bounds: [f32; 4], time: f64, scanning: bool, count: usize) {
        let rect = self.rect(bounds);
        let painter = ui.painter();
        let radius = rect.height().min(rect.width()) * 0.5;
        let center = rect.center();
        painter.circle_filled(center, radius, Color32::from_rgb(5, 23, 41));
        for ring in 1..=8 {
            painter.circle_stroke(
                center,
                radius * ring as f32 / 8.0,
                Stroke::new(self.scale, CYAN.gamma_multiply(if ring == 8 { 0.92 } else { 0.30 })),
            );
        }
        for ray in 0..12 {
            let direction = Vec2::angled(ray as f32 * std::f32::consts::TAU / 12.0);
            painter.line_segment(
                [center, center + direction * radius],
                Stroke::new(self.scale, CYAN.gamma_multiply(0.25)),
            );
        }
        if scanning {
            let angle = (time * 4.0) as f32;
            for slice in 0..28 {
                let a = angle - slice as f32 * 0.033;
                painter.add(Shape::convex_polygon(
                    vec![
                        center,
                        center + Vec2::angled(a) * radius,
                        center + Vec2::angled(a - 0.037) * radius,
                    ],
                    CYAN.gamma_multiply(0.39 * (1.0 - slice as f32 / 28.0)),
                    Stroke::NONE,
                ));
            }
        }
        for index in 0..count.min(8) {
            let point = center + Vec2::angled(index as f32 * 2.399 + 0.25) * radius * (0.45 + (index % 3) as f32 * 0.16);
            painter.circle_filled(point, 10.0 * self.scale, CYAN.gamma_multiply(0.25));
            painter.circle_filled(point, 4.5 * self.scale, CYAN);
        }
        draw_icon(painter, center, 46.0 * self.scale, UiIcon::Crosshair, CYAN);
    }
}

fn bevel(rect: Rect, cut: f32) -> Vec<Pos2> {
    vec![
        pos2(rect.left() + cut, rect.top()),
        pos2(rect.right() - cut, rect.top()),
        pos2(rect.right(), rect.top() + cut),
        pos2(rect.right(), rect.bottom() - cut),
        pos2(rect.right() - cut, rect.bottom()),
        pos2(rect.left() + cut, rect.bottom()),
        pos2(rect.left(), rect.bottom() - cut),
        pos2(rect.left(), rect.top() + cut),
    ]
}
