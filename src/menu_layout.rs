use eframe::egui::{
    self, pos2, vec2, Align2, Color32, FontId, Pos2, Rect, Response, Sense, Shape, Stroke,
    TextureHandle, Ui, Vec2,
};

use crate::ui_kit::{draw_icon, UiIcon};

pub const PANEL: Color32 = Color32::from_rgb(10, 26, 43);
pub const PALE: Color32 = Color32::from_rgb(227, 240, 255);
pub const MUTED: Color32 = Color32::from_rgb(164, 190, 216);
pub const CYAN: Color32 = Color32::from_rgb(63, 212, 255);
pub const GREEN: Color32 = Color32::from_rgb(113, 250, 133);

pub struct MenuLayout {
    origin: Pos2,
    pub scale: f32,
}

impl MenuLayout {
    const SIZE: Vec2 = vec2(1672.0, 941.0);

    pub fn strip(ui: &Ui) -> Self {
        Self { origin: ui.max_rect().min, scale: ui.available_width() / Self::SIZE.x }
    }

    pub fn panel(&self, ui: &Ui, bounds: [f32; 4], accent: Color32) {
        let rect = self.rect(bounds);
        let points = bevel(rect, 12.0 * self.scale);
        ui.painter().add(Shape::convex_polygon(
            points, PANEL, Stroke::new(1.5 * self.scale, accent),
        ));
        ui.painter().line_segment(
            [rect.left_top() + vec2(15.0, 3.0) * self.scale,
                rect.right_top() + vec2(-15.0, 3.0) * self.scale],
            Stroke::new(self.scale, accent.gamma_multiply(0.4)),
        );
    }

    pub fn sprite(&self, ui: &Ui, texture: &TextureHandle, bounds: [f32; 4], tint: Color32) {
        let slot = self.rect(bounds);
        let size = texture.size_vec2();
        let scale = (slot.width() / size.x).min(slot.height() / size.y);
        let rect = Rect::from_center_size(slot.center(), size * scale);
        ui.painter().image(texture.id(), rect, Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), tint);
    }

    pub fn new(ui: &Ui, reference: &TextureHandle) -> Self {
        let screen = ui.max_rect();
        let scale = (screen.width() / Self::SIZE.x).min(screen.height() / Self::SIZE.y);
        let canvas = Rect::from_center_size(screen.center(), Self::SIZE * scale);
        ui.painter().rect_filled(screen, 0.0, Color32::from_rgb(5, 13, 24));
        let layout = Self { origin: canvas.min, scale };
        layout.art(ui, reference, [0.0, 0.0, 1672.0, 941.0], [0.0, 0.0, 1672.0, 941.0]);
        layout
    }

    pub fn rect(&self, [x, y, w, h]: [f32; 4]) -> Rect {
        Rect::from_min_size(self.origin + vec2(x, y) * self.scale, vec2(w, h) * self.scale)
    }

    pub fn fill(&self, ui: &Ui, bounds: [f32; 4], color: Color32) {
        ui.painter().rect_filled(self.rect(bounds), 0.0, color);
    }

    pub fn art(&self, ui: &Ui, reference: &TextureHandle, dest: [f32; 4], [x, y, w, h]: [f32; 4]) {
        let uv = Rect::from_min_max(
            pos2(x / Self::SIZE.x, y / Self::SIZE.y),
            pos2((x + w) / Self::SIZE.x, (y + h) / Self::SIZE.y),
        );
        ui.painter().image(reference.id(), self.rect(dest), uv, Color32::WHITE);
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
            draw_icon(painter, rect.left_center() + vec2(rect.height() * 0.53, 0.0),
                rect.height() * 0.47, icon, edge);
            text_bounds[0] += bounds[3] * 0.65;
            text_bounds[2] -= bounds[3] * 0.65;
        }
        self.text(ui, text_bounds, label, if primary { (bounds[3] * 0.37).min(45.0) } else { (bounds[3] * 0.43).clamp(15.0, 25.0) }, if enabled { PALE } else { MUTED }, true);
        response
    }

    pub fn card(&self, ui: &mut Ui, bounds: [f32; 4], label: &str, selected: bool) -> Response {
        let rect = self.rect(bounds);
        let response = ui.interact(rect, ui.make_persistent_id(label), Sense::click());
        response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, selected, label));
        let outline = if selected || response.hovered() || response.has_focus() { CYAN } else { Color32::from_rgb(75, 118, 154) };
        if response.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        ui.painter().add(Shape::convex_polygon(
            bevel(rect, 13.0 * self.scale),
            if selected { Color32::from_rgb(13, 49, 75) } else { PANEL },
            Stroke::new(if selected { 3.0 * self.scale } else { self.scale }, outline),
        ));
        response
    }

    pub fn step(&self, ui: &mut Ui, bounds: [f32; 4], value: &str, prev: bool, next: bool) -> isize {
        let [x, y, width, height] = bounds;
        let arrow = height * 1.12;
        self.fill(ui, bounds, PANEL);
        self.text(ui, [x + arrow, y, width - 2.0 * arrow, height], value, 22.0, PALE, true);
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
            painter.line_segment([center, center + direction * radius], Stroke::new(self.scale, CYAN.gamma_multiply(0.25)));
        }
        if scanning {
            let angle = (time * 4.0) as f32;
            for slice in 0..28 {
                let a = angle - slice as f32 * 0.033;
                painter.add(Shape::convex_polygon(
                    vec![center, center + Vec2::angled(a) * radius, center + Vec2::angled(a - 0.037) * radius],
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
