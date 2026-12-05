use eframe::egui::{
    self, pos2, vec2, Align2, Color32, FontId, Pos2, Rect, Response, Sense, Shape, Stroke,
    TextureHandle, Ui, Vec2,
};

use crate::ui_kit::{draw_icon, UiIcon};

pub const PANEL: Color32 = Color32::from_rgb(10, 26, 43);
pub const PANEL_SOLID: Color32 = Color32::from_rgb(12, 26, 44);
pub const PALE: Color32 = Color32::from_rgb(227, 240, 255);
pub const MUTED: Color32 = Color32::from_rgb(164, 190, 216);
pub const CYAN: Color32 = Color32::from_rgb(63, 212, 255);
pub const GREEN: Color32 = Color32::from_rgb(113, 250, 133);

fn panel_bg() -> Color32 {
    Color32::from_rgba_unmultiplied(11, 25, 42, 226)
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

    pub fn new(ui: &Ui, background: &TextureHandle) -> Self {
        let screen = ui.max_rect();
        let painter = ui.painter();
        painter.rect_filled(screen, 0.0, Color32::from_rgb(5, 11, 20));

        // Cover-fit background across full window without letterbox bars
        let bg_size = background.size_vec2();
        let screen_ratio = screen.width() / screen.height().max(1.0);
        let bg_ratio = bg_size.x / bg_size.y.max(1.0);
        let uv = if bg_ratio > screen_ratio {
            let uv_w = (screen_ratio / bg_ratio).clamp(0.05, 1.0);
            let pad = (1.0 - uv_w) * 0.5;
            Rect::from_min_max(pos2(pad, 0.0), pos2(1.0 - pad, 1.0))
        } else {
            let uv_h = (bg_ratio / screen_ratio).clamp(0.05, 1.0);
            let pad = (1.0 - uv_h) * 0.5;
            Rect::from_min_max(pos2(0.0, pad), pos2(1.0, 1.0 - pad))
        };
        painter.image(background.id(), screen, uv, Color32::WHITE);

        // Dark edge vignette + subtle top/bottom HUD band for sharp contrast
        painter.rect_filled(screen, 0.0, Color32::from_rgba_unmultiplied(4, 10, 19, 55));
        painter.rect_filled(
            Rect::from_min_max(screen.min, pos2(screen.right(), screen.top() + screen.height() * 0.14)),
            0.0,
            Color32::from_rgba_unmultiplied(4, 9, 18, 130),
        );
        painter.rect_filled(
            Rect::from_min_max(pos2(screen.left(), screen.bottom() - screen.height() * 0.16), screen.max),
            0.0,
            Color32::from_rgba_unmultiplied(4, 9, 18, 135),
        );

        let scale = (screen.width() / Self::SIZE.x).min(screen.height() / Self::SIZE.y);
        let canvas = Rect::from_center_size(screen.center(), Self::SIZE * scale);
        Self { origin: canvas.min, scale }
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

    pub fn title_logo(&self, ui: &Ui, bounds: [f32; 4]) {
        let rect = self.rect(bounds);
        let painter = ui.painter();
        let center_x = rect.center().x;
        let top_y = rect.top();

        // Tactical crown crest above title
        let crest_y = top_y + 26.0 * self.scale;
        draw_icon(painter, pos2(center_x, crest_y), 44.0 * self.scale, UiIcon::Shield, CYAN);
        painter.line_segment(
            [pos2(rect.left() + 26.0 * self.scale, crest_y + 26.0 * self.scale), pos2(rect.right() - 26.0 * self.scale, crest_y + 26.0 * self.scale)],
            Stroke::new(2.0 * self.scale, CYAN.gamma_multiply(0.7)),
        );

        // Layered shadow + bold "BASTION"
        let main_font = FontId::proportional(68.0 * self.scale);
        let sub_font = FontId::proportional(58.0 * self.scale);
        let y1 = top_y + 106.0 * self.scale;
        let y2 = top_y + 168.0 * self.scale;
        for (dx, dy) in [(0.0, 4.0), (2.0, 2.0), (-2.0, -2.0)] {
            painter.text(
                pos2(center_x + dx * self.scale, y1 + dy * self.scale),
                Align2::CENTER_CENTER,
                "BASTION",
                main_font.clone(),
                Color32::from_rgba_unmultiplied(4, 12, 24, 210),
            );
            painter.text(
                pos2(center_x + dx * self.scale, y2 + dy * self.scale),
                Align2::CENTER_CENTER,
                "CLASH",
                sub_font.clone(),
                Color32::from_rgba_unmultiplied(4, 18, 36, 220),
            );
        }
        painter.text(pos2(center_x, y1), Align2::CENTER_CENTER, "BASTION", main_font, Color32::from_rgb(235, 244, 255));
        painter.text(pos2(center_x, y2), Align2::CENTER_CENTER, "CLASH", sub_font, CYAN);
        painter.line_segment(
            [pos2(rect.left() + 48.0 * self.scale, y2 + 38.0 * self.scale), pos2(rect.right() - 48.0 * self.scale, y2 + 38.0 * self.scale)],
            Stroke::new(1.6 * self.scale, CYAN.gamma_multiply(0.45)),
        );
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

    pub fn button(
        &self,
        ui: &mut Ui,
        bounds: [f32; 4],
        label: &str,
        icon: Option<UiIcon>,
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
        if enabled && response.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let (top, middle, edge) = match (primary, enabled, active) {
            (_, false, _) => ([29, 43, 56], [14, 24, 34], MUTED.gamma_multiply(0.48)),
            (true, true, true) => ([66, 221, 67], [16, 94, 25], GREEN),
            (true, true, false) => ([36, 181, 49], [8, 69, 23], GREEN),
            (_, true, true) => ([54, 117, 171], [15, 42, 66], CYAN),
            _ => ([41, 79, 118], [11, 25, 43], Color32::from_rgb(111, 169, 213)),
        };
        let painter = ui.painter();
        let cut = rect.height().min(rect.width()) * 0.22;
        let points = bevel(rect, cut);
        if primary && enabled {
            for (spread, alpha) in [(11.0, 30), (5.0, 70)] {
                painter.add(Shape::convex_polygon(
                    bevel(rect.expand(spread * self.scale), cut),
                    Color32::from_rgba_unmultiplied(61, 251, 85, alpha),
                    Stroke::NONE,
                ));
            }
        }
        let mut mesh = egui::epaint::Mesh::default();
        mesh.colored_vertex(rect.center(), Color32::from_rgb(middle[0], middle[1], middle[2]));
        for (index, &point) in points.iter().enumerate() {
            let color = if matches!(index, 0 | 1 | 2 | 7) { top } else { middle };
            mesh.colored_vertex(point, Color32::from_rgb(color[0], color[1], color[2]));
            mesh.add_triangle(0, index as u32 + 1, ((index + 1) % points.len()) as u32 + 1);
        }
        painter.add(Shape::mesh(mesh));
        painter.add(Shape::closed_line(points, Stroke::new(1.8 * self.scale, edge)));
        let mut text_bounds = bounds;
        if let Some(icon) = icon {
            draw_icon(
                painter,
                rect.left_center() + vec2(rect.height() * 0.53, 0.0),
                rect.height() * 0.47,
                icon,
                edge,
            );
            text_bounds[0] += bounds[3] * 0.65;
            text_bounds[2] -= bounds[3] * 0.65;
        }
        self.text(
            ui,
            text_bounds,
            label,
            if primary {
                (bounds[3] * 0.37).min(45.0)
            } else {
                (bounds[3] * 0.43).clamp(15.0, 25.0)
            },
            if enabled { PALE } else { MUTED },
            true,
        );
        response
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
                Color32::from_rgba_unmultiplied(15, 55, 84, 238)
            } else {
                PANEL
            },
            Stroke::new(if selected { 2.8 * self.scale } else { self.scale }, outline),
        ));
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
        self.text(ui, [x + arrow, y, width - 2.0 * arrow, height], value, 21.0, PALE, true);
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
