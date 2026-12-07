use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, RichText, Shape, Stroke, Vec2};

use crate::app::{draw_crystal_gem_icon, draw_gold_hex_coin_icon, show_scifi_modal};
use crate::assets::GameAssets;
use crate::model::{format_gold_i64, SkinId, TowerKind};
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

fn skin_card_accent(skin: SkinId) -> Color32 {
    match skin {
        SkinId::Standard2077 => ACCENT_CYAN,
        SkinId::SilverChrome => Color32::from_rgb(104, 218, 255),    // Arctic Glacial Titanium
        SkinId::SilverValkyrie => Color32::from_rgb(208, 114, 255),  // Neon Amethyst Violet
        SkinId::GoldImperial => Color32::from_rgb(255, 204, 48),     // Sun Gold 24K
        SkinId::GoldSolaris => Color32::from_rgb(255, 82, 86),       // Crimson Inferno Ruby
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
    preview_theme: VisualTheme,
    skin: SkinId,
    assets: &GameAssets,
    ui_time: f32,
    ui_s: f32,
) {
    let accent = skin_card_accent(skin);
    let style = skin_visual_style(preview_theme, skin);
    let tint = style.map(|s| s.sprite_tint).unwrap_or(Color32::WHITE);
    let rim = style.map(|s| s.metal_rim).unwrap_or(ACCENT_CYAN);
    let glow = style.map(|s| s.core_glow).unwrap_or(Color32::from_rgb(56, 206, 255));
    let sparkle = style.map(|s| s.sparkle).unwrap_or(Color32::WHITE);

    let bg = if skin == SkinId::Standard2077 {
        Color32::from_rgb(10, 18, 30)
    } else {
        Color32::from_rgb(
            (8 + (glow.r() as u16) / 10) as u8,
            (12 + (glow.g() as u16) / 12) as u8,
            (20 + (glow.b() as u16) / 10) as u8,
        )
    };
    painter.rect_filled(rect, 8.0 * ui_s, bg);

    if style.is_some() {
        painter.circle_filled(
            rect.center(),
            rect.height() * 0.62,
            Color32::from_rgba_unmultiplied(glow.r(), glow.g(), glow.b(), 34),
        );
    }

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
            Color32::from_rgba_unmultiplied(glow.r(), glow.g(), glow.b(), if style.is_some() { 58 } else { 28 }),
            Stroke::new(1.8 * ui_s, rim),
        ));
    }

    // Citadel sprite for active preview epoch with rich skin tint
    let cit_sz = (rect.height() * 0.90).min(86.0 * ui_s);
    let cit_rect = Rect::from_center_size(
        Pos2::new(cit_pos.x, cit_pos.y - cit_sz * 0.32),
        Vec2::splat(cit_sz),
    );
    painter.image(
        assets.citadel(preview_theme).id(),
        cit_rect,
        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
        tint,
    );

    // Rapid Turret beside Citadel
    let tow_sz = (rect.height() * 0.68).min(66.0 * ui_s);
    let tow_rect = Rect::from_center_size(
        Pos2::new(tow_pos.x, tow_pos.y - tow_sz * 0.30),
        Vec2::splat(tow_sz),
    );
    painter.image(
        assets.iso_tower(preview_theme, TowerKind::Rapid).id(),
        tow_rect,
        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
        tint,
    );

    // Signature projectile tracer & glints matching skin palette
    if skin != SkinId::Standard2077 {
        let beam_s = Pos2::new(tow_rect.center().x + 6.0 * ui_s, tow_rect.center().y - 10.0 * ui_s);
        let beam_e = Pos2::new(rect.right() - 12.0 * ui_s, rect.top() + 18.0 * ui_s);
        painter.line_segment([beam_s, beam_e], Stroke::new(3.2 * ui_s, Color32::from_rgba_unmultiplied(glow.r(), glow.g(), glow.b(), 150)));
        painter.line_segment([beam_s, beam_e], Stroke::new(1.3 * ui_s, sparkle));
        for idx in 0..4 {
            let ph = ui_time * 2.1 + idx as f32 * 1.55;
            let gx = rect.left() + 18.0 * ui_s + ((idx as f32 * 0.23 + 0.12) * (rect.width() - 36.0 * ui_s));
            let gy = rect.top() + 16.0 * ui_s + ((idx % 2) as f32 * 0.32) * rect.height() + ph.sin() * 4.0 * ui_s;
            let rad = (3.6 + 1.9 * ph.cos().abs()) * ui_s;
            painter.line_segment(
                [Pos2::new(gx - rad, gy), Pos2::new(gx + rad, gy)],
                Stroke::new(1.5 * ui_s, sparkle),
            );
            painter.line_segment(
                [Pos2::new(gx, gy - rad), Pos2::new(gx, gy + rad)],
                Stroke::new(1.5 * ui_s, sparkle),
            );
        }
    }

    painter.rect_stroke(
        rect,
        8.0 * ui_s,
        Stroke::new(1.4 * ui_s, accent.gamma_multiply(0.75)),
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_skin_card(
    ui: &mut egui::Ui,
    rect: Rect,
    preview_theme: VisualTheme,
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
    let accent = skin_card_accent(skin);
    let bg = if equipped {
        Color32::from_rgb(16, 30, 48)
    } else {
        BG_INSET
    };
    draw_chamfer_panel(ui.painter(), rect, 10.0 * ui_s, bg, if equipped { accent } else { BORDER_STRONG }, equipped);

    // Top collection tag strip
    let tag_h = 22.0 * ui_s;
    let tag_r = Rect::from_min_size(rect.min + Vec2::new(10.0 * ui_s, 8.0 * ui_s), Vec2::new(rect.width() - 20.0 * ui_s, tag_h));
    ui.painter().rect_filled(tag_r, 4.0 * ui_s, accent.gamma_multiply(0.18));
    ui.painter().text(
        Pos2::new(tag_r.left() + 8.0 * ui_s, tag_r.center().y),
        Align2::LEFT_CENTER,
        skin.collection_label(),
        font_bold(10.0 * ui_s),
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
    draw_skin_preview(ui.painter(), prev_r, preview_theme, skin, assets, ui_time, ui_s);

    // Name & description
    let name_y = prev_r.bottom() + 14.0 * ui_s;
    ui.painter().text(
        Pos2::new(rect.left() + 12.0 * ui_s, name_y),
        Align2::LEFT_CENTER,
        skin.display_name(),
        font_bold(15.5 * ui_s),
        accent,
    );

    let desc_r = Rect::from_min_max(
        Pos2::new(rect.left() + 12.0 * ui_s, name_y + 11.0 * ui_s),
        Pos2::new(rect.right() - 12.0 * ui_s, rect.bottom() - 48.0 * ui_s),
    );
    ui.allocate_ui_at_rect(desc_r, |ui| {
        ui.add(
            egui::Label::new(
                RichText::new(skin.short_desc())
                    .size(11.3 * ui_s)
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
        "Надет (все эпохи)".to_string()
    } else if owned {
        "Приобретено".to_string()
    } else {
        format_price(gold_cost, crystal_cost)
    };
    ui.painter().text(
        Pos2::new(row_r.left() + 2.0 * ui_s, row_r.center().y),
        Align2::LEFT_CENTER,
        price_txt,
        FontId::proportional(12.0 * ui_s),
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
    preview_theme: &mut VisualTheme,
    profile: &PlayerProfile,
    assets: &GameAssets,
    ui_time: f32,
) -> ShopAction {
    let mut action = ShopAction::None;
    let closed = show_scifi_modal(
        ctx,
        "skin_shop_2077_modal",
        "МАГАЗИН СКИНОВ · ВСЕ ЭПОХИ (1500 / 2026 / 2077)",
        UiIcon::Crown,
        ACCENT_GOLD,
        1180.0,
        710.0,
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
                "ОБЛИКИ БАШЕН, ФЕРМ, ЦИТАДЕЛИ И ЗАЛПОВ ДЛЯ ВСЕХ ЭПОХ",
                font_bold(12.2 * ui_s),
                TEXT_PRIMARY,
            );
            ui.painter().text(
                Pos2::new(top_r.left() + 42.0 * ui_s, top_r.top() + 37.0 * ui_s),
                Align2::LEFT_CENTER,
                "5 уникальных цветовых стилей (1500, 2026 и 2077) · 0 бонусов к урону и HP",
                FontId::proportional(10.8 * ui_s),
                ACCENT_GREEN,
            );

            // Epoch preview selector [1500 | 2026 | 2077] + Balances & Exchange button
            let exch_w = 122.0 * ui_s;
            let exch_r = Rect::from_min_size(
                Pos2::new(top_r.right() - exch_w - 10.0 * ui_s, top_r.center().y - 16.0 * ui_s),
                Vec2::new(exch_w, 32.0 * ui_s),
            );
            ui.allocate_ui_at_rect(exch_r, |ui| {
                if tactical_button(ui, "Обмен рес.", ACCENT_CYAN, Vec2::new(exch_w, 32.0 * ui_s), true, None, None).clicked() {
                    action = ShopAction::OpenCurrencyExchange;
                }
            });

            let crys_r = Rect::from_min_size(Pos2::new(exch_r.left() - 108.0 * ui_s, exch_r.top()), Vec2::new(100.0 * ui_s, 32.0 * ui_s));
            ui.painter().rect_filled(crys_r, 6.0 * ui_s, BG_INSET);
            draw_crystal_gem_icon(ui.painter(), Pos2::new(crys_r.left() + 16.0 * ui_s, crys_r.center().y), 12.0 * ui_s);
            ui.painter().text(Pos2::new(crys_r.right() - 10.0 * ui_s, crys_r.center().y), Align2::RIGHT_CENTER, format_gold_i64(profile.crystals), font_bold(14.0 * ui_s), ACCENT_CYAN);

            let gold_r = Rect::from_min_size(Pos2::new(crys_r.left() - 118.0 * ui_s, exch_r.top()), Vec2::new(110.0 * ui_s, 32.0 * ui_s));
            ui.painter().rect_filled(gold_r, 6.0 * ui_s, BG_INSET);
            draw_gold_hex_coin_icon(ui.painter(), Pos2::new(gold_r.left() + 16.0 * ui_s, gold_r.center().y), 12.0 * ui_s);
            ui.painter().text(Pos2::new(gold_r.right() - 10.0 * ui_s, gold_r.center().y), Align2::RIGHT_CENTER, format_gold_i64(profile.gold), font_bold(14.0 * ui_s), ACCENT_GOLD);

            // Showcase Epoch Preview Switcher
            let ep_btn_w = 56.0 * ui_s;
            let ep_total = ep_btn_w * 3.0 + 8.0 * ui_s;
            let ep_x0 = gold_r.left() - ep_total - 14.0 * ui_s;
            for (ei, (eth, lbl)) in [
                (VisualTheme::Fantasy, "1500"),
                (VisualTheme::Military, "2026"),
                (VisualTheme::SciFi, "2077"),
            ]
            .into_iter()
            .enumerate()
            {
                let er = Rect::from_min_size(
                    Pos2::new(ep_x0 + ei as f32 * (ep_btn_w + 4.0 * ui_s), exch_r.top()),
                    Vec2::new(ep_btn_w, 32.0 * ui_s),
                );
                let active = *preview_theme == eth;
                ui.allocate_ui_at_rect(er, |ui| {
                    if tactical_button(
                        ui,
                        lbl,
                        if active { ACCENT_GOLD } else { ACCENT_CYAN },
                        er.size(),
                        true,
                        None,
                        None,
                    )
                    .on_hover_text(format!("Показать скины на зданиях эпохи {}", eth.epoch_label()))
                    .clicked()
                    {
                        *preview_theme = eth;
                    }
                });
            }

            // Showcase Grid (Row 1: Standard + Arctic Titanium + Neon Valkyrie; Row 2: Sun Gold 24K + Crimson Inferno)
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
                draw_skin_card(ui, r, *preview_theme, skin, profile, assets, ui_time, ui_s, &mut action);
            }
            for (i, skin) in [SkinId::GoldImperial, SkinId::GoldSolaris].into_iter().enumerate() {
                let r = Rect::from_min_size(Pos2::new(body_r.left() + i as f32 * (col2_w + gap), row2_y), Vec2::new(col2_w, row1_h));
                draw_skin_card(ui, r, *preview_theme, skin, profile, assets, ui_time, ui_s, &mut action);
            }

            // Footer
            let foot_r = Rect::from_min_size(Pos2::new(inner.left(), inner.bottom() - foot_h), Vec2::new(inner.width(), foot_h));
            ui.painter().text(
                Pos2::new(foot_r.left() + 4.0 * ui_s, foot_r.center().y),
                Align2::LEFT_CENTER,
                format!(
                    "Активный скин (все эпохи): {}  ·  Предпросмотр: {}  ·  Синхронизация в LAN/PvP",
                    profile.equipped_scifi_skin.display_name(),
                    preview_theme.epoch_label()
                ),
                FontId::proportional(12.0 * ui_s),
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
