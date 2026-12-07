use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, RichText, Shape, Stroke, Vec2};

use crate::app::{draw_crystal_gem_icon, draw_gold_hex_coin_icon, show_scifi_modal};
use crate::assets::GameAssets;
use crate::model::{format_gold_i64, SkinCollection, SkinId, TowerKind};
use crate::profile::PlayerProfile;
use crate::render::skin_visual_style;
use crate::theme::VisualTheme;
use crate::ui_kit::{
    draw_chamfer_panel, draw_icon, font_bold, tactical_button, UiIcon, ACCENT_CYAN, ACCENT_GOLD,
    ACCENT_GREEN, BG_INSET, BG_PANEL, BORDER_STRONG, TEXT_PRIMARY, TEXT_SECONDARY,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShopAction {
    None,
    BuyAndEquip(SkinId),
    Equip(SkinId),
    OpenCurrencyExchange,
}

fn collection_accent(col: SkinCollection) -> Color32 {
    match col {
        SkinCollection::Standard => ACCENT_CYAN,
        SkinCollection::Silver => Color32::from_rgb(206, 224, 246),
        SkinCollection::Gold => Color32::from_rgb(251, 191, 36),
    }
}

fn format_price(gold: i32, crystals: i32) -> String {
    match (gold > 0, crystals > 0) {
        (true, true) => format!("{} зол. + {} крист.", format_gold_i64(gold as i64), format_gold_i64(crystals as i64)),
        (true, false) => format!("{} золота", format_gold_i64(gold as i64)),
        (false, true) => format!("{} крист.", format_gold_i64(crystals as i64)),
        (false, false) => "Базовый (бесплатно)".to_string(),
    }
}

fn draw_skin_preview(
    painter: &egui::Painter,
    rect: Rect,
    skin: SkinId,
    assets: &GameAssets,
    ui_time: f32,
    ui_s: f32,
) {
    let accent = collection_accent(skin.collection());
    painter.rect_filled(rect, 8.0 * ui_s, Color32::from_rgb(10, 18, 30));

    let style = skin_visual_style(VisualTheme::SciFi, skin);
    let tint = style.map(|s| s.sprite_tint).unwrap_or(Color32::WHITE);
    let rim = style.map(|s| s.metal_rim).unwrap_or(ACCENT_CYAN);
    let glow = style.map(|s| s.core_glow).unwrap_or(Color32::from_rgb(56, 206, 255));
    let sparkle = style.map(|s| s.sparkle).unwrap_or(Color32::WHITE);

    // Subtle platform grid ellipse under showcase pieces
    let cit_pos = Pos2::new(rect.left() + rect.width() * 0.34, rect.bottom() - 16.0 * ui_s);
    let tow_pos = Pos2::new(rect.left() + rect.width() * 0.72, rect.bottom() - 18.0 * ui_s);

    for (pos, rx, ry) in [(cit_pos, 36.0 * ui_s, 13.0 * ui_s), (tow_pos, 26.0 * ui_s, 10.0 * ui_s)] {
        let mut ring = Vec::with_capacity(20);
        for k in 0..20 {
            let a = (k as f32 / 20.0) * std::f32::consts::TAU;
            ring.push(Pos2::new(pos.x + a.cos() * rx, pos.y + a.sin() * ry));
        }
        painter.add(Shape::convex_polygon(
            ring,
            Color32::from_rgba_unmultiplied(glow.r(), glow.g(), glow.b(), 32),
            Stroke::new(1.5 * ui_s, rim),
        ));
    }

    // 2077 Citadel sprite with cosmetic shader tint
    let cit_sz = (rect.height() * 0.90).min(86.0 * ui_s);
    let cit_rect = Rect::from_center_size(
        Pos2::new(cit_pos.x, cit_pos.y - cit_sz * 0.32),
        Vec2::splat(cit_sz),
    );
    painter.image(
        assets.citadel(VisualTheme::SciFi).id(),
        cit_rect,
        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
        tint,
    );

    // 2077 Rapid Turret beside Citadel
    let tow_sz = (rect.height() * 0.68).min(66.0 * ui_s);
    let tow_rect = Rect::from_center_size(
        Pos2::new(tow_pos.x, tow_pos.y - tow_sz * 0.30),
        Vec2::splat(tow_sz),
    );
    painter.image(
        assets.iso_tower(VisualTheme::SciFi, TowerKind::Rapid).id(),
        tow_rect,
        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
        tint,
    );

    // Metallic glints for Silver & Gold collections
    if skin != SkinId::Standard2077 {
        for idx in 0..4 {
            let ph = ui_time * 2.1 + idx as f32 * 1.55;
            let gx = rect.left() + 18.0 * ui_s + ((idx as f32 * 0.23 + 0.12) * (rect.width() - 36.0 * ui_s));
            let gy = rect.top() + 16.0 * ui_s + ((idx % 2) as f32 * 0.32) * rect.height() + ph.sin() * 4.0 * ui_s;
            let rad = (3.4 + 1.8 * ph.cos().abs()) * ui_s;
            painter.line_segment(
                [Pos2::new(gx - rad, gy), Pos2::new(gx + rad, gy)],
                Stroke::new(1.4 * ui_s, sparkle),
            );
            painter.line_segment(
                [Pos2::new(gx, gy - rad), Pos2::new(gx, gy + rad)],
                Stroke::new(1.4 * ui_s, sparkle),
            );
        }
    }

    painter.rect_stroke(
        rect,
        8.0 * ui_s,
        Stroke::new(1.2 * ui_s, accent.gamma_multiply(0.55)),
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_skin_card(
    ui: &mut egui::Ui,
    rect: Rect,
    skin: SkinId,
    profile: &PlayerProfile,
    assets: &GameAssets,
    ui_time: f32,
    ui_s: f32,
    action_out: &mut ShopAction,
) {
    let owned = profile.owns_skin(skin);
    let equipped = profile.equipped_scifi_skin == skin;
    let (gold_cost, crystal_cost) = skin.cost();
    let affordable = profile.gold >= gold_cost as i64 && profile.crystals >= crystal_cost as i64;
    let accent = collection_accent(skin.collection());
    let bg = if equipped {
        Color32::from_rgb(16, 30, 48)
    } else {
        BG_INSET
    };
    draw_chamfer_panel(ui.painter(), rect, 10.0 * ui_s, bg, if equipped { accent } else { BORDER_STRONG }, equipped);

    // Top collection tag strip
    let tag_h = 22.0 * ui_s;
    let tag_r = Rect::from_min_size(rect.min + Vec2::new(10.0 * ui_s, 8.0 * ui_s), Vec2::new(rect.width() - 20.0 * ui_s, tag_h));
    ui.painter().rect_filled(tag_r, 4.0 * ui_s, accent.gamma_multiply(0.16));
    ui.painter().text(
        Pos2::new(tag_r.left() + 8.0 * ui_s, tag_r.center().y),
        Align2::LEFT_CENTER,
        skin.collection_label(),
        font_bold(10.5 * ui_s),
        accent,
    );
    if equipped {
        ui.painter().text(
            Pos2::new(tag_r.right() - 8.0 * ui_s, tag_r.center().y),
            Align2::RIGHT_CENTER,
            "АКТИВЕН",
            font_bold(10.5 * ui_s),
            ACCENT_GREEN,
        );
    } else if owned {
        ui.painter().text(
            Pos2::new(tag_r.right() - 8.0 * ui_s, tag_r.center().y),
            Align2::RIGHT_CENTER,
            "В КОЛЛЕКЦИИ",
            font_bold(10.0 * ui_s),
            ACCENT_CYAN,
        );
    }

    // Visual preview box
    let prev_r = Rect::from_min_size(
        Pos2::new(rect.left() + 10.0 * ui_s, tag_r.bottom() + 6.0 * ui_s),
        Vec2::new(rect.width() - 20.0 * ui_s, 86.0 * ui_s),
    );
    draw_skin_preview(ui.painter(), prev_r, skin, assets, ui_time, ui_s);

    // Name & description
    let name_y = prev_r.bottom() + 14.0 * ui_s;
    ui.painter().text(
        Pos2::new(rect.left() + 12.0 * ui_s, name_y),
        Align2::LEFT_CENTER,
        skin.display_name(),
        font_bold(15.5 * ui_s),
        TEXT_PRIMARY,
    );

    let desc_r = Rect::from_min_max(
        Pos2::new(rect.left() + 12.0 * ui_s, name_y + 11.0 * ui_s),
        Pos2::new(rect.right() - 12.0 * ui_s, rect.bottom() - 48.0 * ui_s),
    );
    ui.allocate_ui_at_rect(desc_r, |ui| {
        ui.add(
            egui::Label::new(
                RichText::new(skin.short_desc())
                    .size(11.4 * ui_s)
                    .color(TEXT_SECONDARY),
            )
            .wrap(true),
        );
    });

    // Bottom price + action row
    let row_r = Rect::from_min_size(
        Pos2::new(rect.left() + 10.0 * ui_s, rect.bottom() - 42.0 * ui_s),
        Vec2::new(rect.width() - 20.0 * ui_s, 34.0 * ui_s),
    );
    let price_txt = if equipped {
        "Установлено (2077)".to_string()
    } else if owned {
        "Приобретено".to_string()
    } else {
        format_price(gold_cost, crystal_cost)
    };
    ui.painter().text(
        Pos2::new(row_r.left() + 2.0 * ui_s, row_r.center().y),
        Align2::LEFT_CENTER,
        price_txt,
        FontId::proportional(12.2 * ui_s),
        if owned { ACCENT_CYAN } else { ACCENT_GOLD },
    );

    let btn_w = (128.0 * ui_s).min(row_r.width() * 0.46);
    let btn_r = Rect::from_min_size(
        Pos2::new(row_r.right() - btn_w, row_r.top()),
        Vec2::new(btn_w, 34.0 * ui_s),
    );
    ui.allocate_ui_at_rect(btn_r, |ui| {
        if equipped {
            let _ = tactical_button(ui, "Надето", ACCENT_GREEN, Vec2::new(btn_w, 34.0 * ui_s), false, Some(UiIcon::Check), None);
        } else if owned {
            if tactical_button(ui, "Надеть", accent, Vec2::new(btn_w, 34.0 * ui_s), true, None, None).clicked() {
                *action_out = ShopAction::Equip(skin);
            }
        } else {
            let lbl = if affordable { "Купить" } else { "Мало рес." };
            let resp = tactical_button(
                ui,
                lbl,
                if affordable { accent } else { BORDER_STRONG },
                Vec2::new(btn_w, 34.0 * ui_s),
                affordable,
                None,
                None,
            );
            if !affordable {
                resp.on_hover_text(format!(
                    "Требуется: {} (зарабатывайте валюту в матчах или обменяйте через «+»)",
                    format_price(gold_cost, crystal_cost)
                ));
            } else if resp.clicked() {
                *action_out = ShopAction::BuyAndEquip(skin);
            }
        }
    });
}

pub fn show_skin_shop_modal(
    ctx: &egui::Context,
    show: &mut bool,
    profile: &PlayerProfile,
    assets: &GameAssets,
    ui_time: f32,
) -> ShopAction {
    let mut action = ShopAction::None;
    let closed = show_scifi_modal(
        ctx,
        "skin_shop_2077_modal",
        "МАГАЗИН СКИНОВ 2077 · SILVER & GOLD",
        UiIcon::Crown,
        ACCENT_GOLD,
        1140.0,
        690.0,
        None,
        |ui, inner, ui_s, close_flag| {
            let top_h = 54.0 * ui_s;
            let foot_h = 44.0 * ui_s;
            let top_r = Rect::from_min_size(inner.min, Vec2::new(inner.width(), top_h));
            draw_chamfer_panel(ui.painter(), top_r, 8.0 * ui_s, BG_PANEL, BORDER_STRONG, false);

            // Cosmetic guarantee pill
            draw_icon(ui.painter(), Pos2::new(top_r.left() + 24.0 * ui_s, top_r.center().y), 20.0 * ui_s, UiIcon::Shield, ACCENT_GREEN);
            ui.painter().text(
                Pos2::new(top_r.left() + 42.0 * ui_s, top_r.top() + 18.0 * ui_s),
                Align2::LEFT_CENTER,
                "КОСМЕТИЧЕСКАЯ КОЛЛЕКЦИЯ ЭПОХИ 2077 (SCI-FI)",
                font_bold(13.0 * ui_s),
                TEXT_PRIMARY,
            );
            ui.painter().text(
                Pos2::new(top_r.left() + 42.0 * ui_s, top_r.top() + 37.0 * ui_s),
                Align2::LEFT_CENTER,
                "Только визуальный стиль башен, ферм, Цитадели и трассеров · 0 бонусов к характеристикам",
                FontId::proportional(11.2 * ui_s),
                ACCENT_GREEN,
            );

            // Meta-currency pills & Exchange button on the right
            let exch_w = 136.0 * ui_s;
            let exch_r = Rect::from_min_size(
                Pos2::new(top_r.right() - exch_w - 10.0 * ui_s, top_r.center().y - 16.0 * ui_s),
                Vec2::new(exch_w, 32.0 * ui_s),
            );
            ui.allocate_ui_at_rect(exch_r, |ui| {
                if tactical_button(ui, "Обмен рес.", ACCENT_CYAN, Vec2::new(exch_w, 32.0 * ui_s), true, None, None).clicked() {
                    action = ShopAction::OpenCurrencyExchange;
                }
            });

            let crys_r = Rect::from_min_size(Pos2::new(exch_r.left() - 126.0 * ui_s, exch_r.top()), Vec2::new(116.0 * ui_s, 32.0 * ui_s));
            ui.painter().rect_filled(crys_r, 6.0 * ui_s, BG_INSET);
            draw_crystal_gem_icon(ui.painter(), Pos2::new(crys_r.left() + 18.0 * ui_s, crys_r.center().y), 13.0 * ui_s);
            ui.painter().text(Pos2::new(crys_r.right() - 12.0 * ui_s, crys_r.center().y), Align2::RIGHT_CENTER, format_gold_i64(profile.crystals), font_bold(15.0 * ui_s), ACCENT_CYAN);

            let gold_r = Rect::from_min_size(Pos2::new(crys_r.left() - 140.0 * ui_s, exch_r.top()), Vec2::new(130.0 * ui_s, 32.0 * ui_s));
            ui.painter().rect_filled(gold_r, 6.0 * ui_s, BG_INSET);
            draw_gold_hex_coin_icon(ui.painter(), Pos2::new(gold_r.left() + 18.0 * ui_s, gold_r.center().y), 13.0 * ui_s);
            ui.painter().text(Pos2::new(gold_r.right() - 12.0 * ui_s, gold_r.center().y), Align2::RIGHT_CENTER, format_gold_i64(profile.gold), font_bold(15.0 * ui_s), ACCENT_GOLD);

            // Showcase Grid (Row 1: Standard + Silver[2]; Row 2: Gold[2])
            let body_r = Rect::from_min_max(
                Pos2::new(inner.left(), top_r.bottom() + 10.0 * ui_s),
                Pos2::new(inner.right(), inner.bottom() - foot_h - 10.0 * ui_s),
            );
            let gap = 12.0 * ui_s;
            let row1_h = (body_r.height() - gap) * 0.5;
            let row2_y = body_r.top() + row1_h + gap;
            let col3_w = (body_r.width() - gap * 2.0) / 3.0;
            let col2_w = (body_r.width() - gap) * 0.5;

            for (i, skin) in [SkinId::Standard2077, SkinId::SilverChrome, SkinId::SilverValkyrie].into_iter().enumerate() {
                let r = Rect::from_min_size(Pos2::new(body_r.left() + i as f32 * (col3_w + gap), body_r.top()), Vec2::new(col3_w, row1_h));
                draw_skin_card(ui, r, skin, profile, assets, ui_time, ui_s, &mut action);
            }
            for (i, skin) in [SkinId::GoldImperial, SkinId::GoldSolaris].into_iter().enumerate() {
                let r = Rect::from_min_size(Pos2::new(body_r.left() + i as f32 * (col2_w + gap), row2_y), Vec2::new(col2_w, row1_h));
                draw_skin_card(ui, r, skin, profile, assets, ui_time, ui_s, &mut action);
            }

            // Footer
            let foot_r = Rect::from_min_size(Pos2::new(inner.left(), inner.bottom() - foot_h), Vec2::new(inner.width(), foot_h));
            ui.painter().text(
                Pos2::new(foot_r.left() + 4.0 * ui_s, foot_r.center().y),
                Align2::LEFT_CENTER,
                format!("Выбранный скин 2077: {}  ·  Синхронизируется в LAN и PvP автоматически", profile.equipped_scifi_skin.display_name()),
                FontId::proportional(12.4 * ui_s),
                TEXT_SECONDARY,
            );
            let cls_r = Rect::from_min_size(Pos2::new(foot_r.right() - 166.0 * ui_s, foot_r.top() + 2.0 * ui_s), Vec2::new(166.0 * ui_s, 40.0 * ui_s));
            ui.allocate_ui_at_rect(cls_r, |ui| {
                if tactical_button(ui, "Закрыть", ACCENT_CYAN, Vec2::new(166.0 * ui_s, 40.0 * ui_s), true, None, Some("Esc")).clicked() {
                    *close_flag = true;
                }
            });
        },
    );
    if closed {
        *show = false;
    }
    action
}
