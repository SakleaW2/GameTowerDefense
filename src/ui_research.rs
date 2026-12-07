use std::collections::HashSet;

use eframe::egui::{self, Align, Align2, Color32, FontId, Layout, Pos2, Rect, RichText, Stroke, Vec2};

use crate::assets::GameAssets;
use crate::model::{
    format_gold_i64, format_spaced_i64, GameMode, PlayerAction, PlayerId, SimSnapshot, TechBranch,
    TowerKind,
};
use crate::skill_tree::{
    shortest_path_to_node, skill_graph, SkillNode, SkillNodeTier, SkillSector, NUM_SKILL_NODES,
};
use crate::ui_kit::{
    draw_chamfer_panel, draw_icon, font_bold, tactical_button, UiIcon, ACCENT_BLUE, ACCENT_CYAN,
    ACCENT_GOLD, ACCENT_GREEN, ACCENT_RED, BG_INSET, BG_PANEL, TEXT_SECONDARY,
};

pub struct ResearchModalState<'a> {
    pub show: &'a mut bool,
    pub tab: &'a mut u8,
    pub selected_branch: &'a mut TechBranch,
    #[allow(dead_code)]
    pub selected_tier: &'a mut Option<u8>,
    #[allow(dead_code)]
    pub tab_bonus: &'a mut bool,
    pub selected_skill: &'a mut usize,
    pub tree_pan: &'a mut Vec2,
    pub tree_zoom: &'a mut f32,
    pub search_query: &'a mut String,
    pub quick_buy: &'a mut bool,
}

pub struct ResearchModalInput<'a> {
    pub snap: &'a SimSnapshot,
    pub local_player: PlayerId,
    pub player_name: &'a str,
    pub assets: &'a GameAssets,
    pub ui_time: f32,
    pub is_paused: bool,
}

fn ui_vec_icon(ui: &mut egui::Ui, size: f32, kind: UiIcon, color: Color32) {
    let (r, _) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
    draw_icon(ui.painter(), r.center(), size, kind, color);
}

fn branch_icon(branch: TechBranch) -> UiIcon {
    match branch {
        TechBranch::Economy => UiIcon::Coin,
        TechBranch::Defense => UiIcon::Shield,
        TechBranch::Military => UiIcon::Crosshair,
        TechBranch::Engineering => UiIcon::Tech,
        TechBranch::Energy => UiIcon::Bolt,
        TechBranch::Artillery => UiIcon::Skull,
        TechBranch::Recon => UiIcon::Users,
        TechBranch::Robotics => UiIcon::Bot,
        TechBranch::Aviation => UiIcon::Play,
        TechBranch::Special => UiIcon::Crown,
    }
}

pub fn branch_accent(branch: TechBranch) -> Color32 {
    match branch {
        TechBranch::Economy => ACCENT_GOLD,
        TechBranch::Defense => Color32::from_rgb(74, 222, 128),
        TechBranch::Military => Color32::from_rgb(248, 113, 113),
        TechBranch::Engineering => Color32::from_rgb(251, 146, 60),
        TechBranch::Energy => Color32::from_rgb(56, 206, 255),
        TechBranch::Artillery => Color32::from_rgb(244, 114, 182),
        TechBranch::Recon => Color32::from_rgb(167, 139, 250),
        TechBranch::Robotics => Color32::from_rgb(34, 211, 238),
        TechBranch::Aviation => Color32::from_rgb(129, 140, 248),
        TechBranch::Special => Color32::from_rgb(250, 204, 21),
    }
}

pub fn tower_unlock_branch(kind: TowerKind) -> Option<TechBranch> {
    match kind {
        TowerKind::Rapid => None,
        TowerKind::Slow => Some(TechBranch::Defense),
        TowerKind::Splash | TowerKind::Tesla => Some(TechBranch::Energy),
        TowerKind::Sniper => Some(TechBranch::Artillery),
        TowerKind::Venom => Some(TechBranch::Robotics),
    }
}

fn sector_color(sec: SkillSector) -> Color32 {
    let [r, g, b] = sec.rgb();
    Color32::from_rgb(r, g, b)
}

fn skill_icon(node: &SkillNode) -> UiIcon {
    match node.icon_kind {
        0 => UiIcon::Crosshair,
        1 => UiIcon::Bolt,
        2 => UiIcon::Bot,
        3 => UiIcon::Shield,
        4 => UiIcon::Coin,
        5 => UiIcon::Skull,
        6 => UiIcon::Tech,
        _ => UiIcon::Crown,
    }
}

pub fn draw_research_modal(
    ctx: &egui::Context,
    input: ResearchModalInput<'_>,
    mut state: ResearchModalState<'_>,
    pending_actions: &mut Vec<PlayerAction>,
) {
    let snap = input.snap;
    let me = &snap.players[input.local_player.index()];
    let tier = me.research_tier;
    let total_branch_lv = me.total_branch_levels();
    let total_skills = me.unlocked_skill_count();

    let screen = ctx.screen_rect();
    let ui_s = (screen.width() / 1600.0).clamp(0.82, 1.22);
    ctx.layer_painter(egui::LayerId::new(
        egui::Order::Middle,
        egui::Id::new("research_dim"),
    ))
    .rect_filled(screen, 0.0_f32, Color32::from_rgba_unmultiplied(4, 9, 16, 224));

    let cyan = ACCENT_CYAN;
    let gold = ACCENT_GOLD;

    let modal_w = (1480.0 * ui_s).min(screen.width() - 24.0);
    let modal_h = (796.0 * ui_s).min(screen.height() - 24.0);
    let modal_rect = Rect::from_center_size(screen.center(), Vec2::new(modal_w, modal_h));
    let mut close_clicked = false;

    egui::Area::new(egui::Id::new("research_tree_fullscreen"))
        .fixed_pos(modal_rect.min)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            draw_chamfer_panel(
                ui.painter(),
                modal_rect,
                18.0 * ui_s,
                Color32::from_rgba_unmultiplied(7, 14, 25, 250),
                cyan,
                true,
            );

            let inner = modal_rect.shrink(14.0 * ui_s);
            let hdr_h = 56.0 * ui_s;
            let footer_h = 62.0 * ui_s;
            let gap = 10.0 * ui_s;

            // 1. UNIFIED HEADER BAR
            let hdr_r = Rect::from_min_size(inner.min, Vec2::new(inner.width(), hdr_h));
            let prof_w = 264.0 * ui_s;
            let prof_r = Rect::from_min_size(hdr_r.min, Vec2::new(prof_w, hdr_h));
            draw_chamfer_panel(
                ui.painter(),
                prof_r,
                9.0 * ui_s,
                BG_INSET,
                Color32::from_rgba_unmultiplied(63, 212, 255, 140),
                false,
            );
            let av_r = Rect::from_min_size(
                prof_r.min + Vec2::new(8.0 * ui_s, 8.0 * ui_s),
                Vec2::splat(40.0 * ui_s),
            );
            draw_chamfer_panel(ui.painter(), av_r, 6.0 * ui_s, BG_PANEL, cyan, false);
            ui.painter().image(
                input.assets.epoch_orb(snap.theme).id(),
                av_r.shrink(3.0 * ui_s),
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
            ui.painter().text(
                Pos2::new(av_r.right() + 10.0 * ui_s, prof_r.top() + 17.0 * ui_s),
                Align2::LEFT_CENTER,
                input.player_name,
                FontId::proportional(13.0 * ui_s),
                Color32::WHITE,
            );
            ui.painter().text(
                Pos2::new(av_r.right() + 10.0 * ui_s, prof_r.top() + 36.0 * ui_s),
                Align2::LEFT_CENTER,
                format!("Созвездие: {}/{} · Ветви: {}/30", total_skills, NUM_SKILL_NODES, total_branch_lv),
                FontId::proportional(10.6 * ui_s),
                cyan,
            );

            // Unified Cosmic Lab Header Banner (replaces separate split tabs)
            let right_cluster_w = 264.0 * ui_s;
            let title_area_w = (hdr_r.width() - prof_w - right_cluster_w - 20.0 * ui_s).max(360.0 * ui_s);
            let title_area = Rect::from_min_size(
                Pos2::new(prof_r.right() + 10.0 * ui_s, hdr_r.top() + 4.0 * ui_s),
                Vec2::new(title_area_w, hdr_h - 8.0 * ui_s),
            );
            draw_chamfer_panel(
                ui.painter(),
                title_area,
                9.0 * ui_s,
                Color32::from_rgba_unmultiplied(12, 26, 46, 240),
                if me.active_tech.is_some() { cyan } else { gold.gamma_multiply(0.75) },
                me.active_tech.is_some(),
            );
            let prev_lvs = total_branch_lv as f32;
            let lab_cost_m = 1.0 + prev_lvs * 0.14 + prev_lvs * prev_lvs * 0.004;
            let lab_dur_m = (1.0 + prev_lvs * 0.09) / me.research_speed_mult().max(0.25);
            ui.painter().text(
                Pos2::new(title_area.center().x, title_area.top() + 16.0 * ui_s),
                Align2::CENTER_CENTER,
                format!("ЕДИНАЯ МАТРИЦА: СОЗВЕЗДИЕ И ЛАБОРАТОРИЯ · {}", snap.theme.epoch_label()),
                font_bold(12.6 * ui_s),
                Color32::WHITE,
            );
            let sub_hdr = if let Some(act) = &me.active_tech {
                format!(
                    "Изучается: {} Ур.{} ({:.1} с)  ·  Инкремент цены ×{:.2} · времени ×{:.2}",
                    act.branch.epoch_title(snap.theme),
                    act.target_level,
                    act.remaining_sec.max(0.0),
                    lab_cost_m,
                    lab_dur_m
                )
            } else {
                format!(
                    "10 ветвей эпохи (слева) + 127 узлов созвездия (центр)  ·  Сложность: цены ×{:.2} · время ×{:.2}",
                    lab_cost_m, lab_dur_m
                )
            };
            ui.painter().text(
                Pos2::new(title_area.center().x, title_area.top() + 34.0 * ui_s),
                Align2::CENTER_CENTER,
                sub_hdr,
                FontId::proportional(10.5 * ui_s),
                if me.active_tech.is_some() { cyan } else { gold },
            );

            // Gold badge + Close X
            let close_s = 38.0 * ui_s;
            let close_r = Rect::from_min_size(
                Pos2::new(hdr_r.right() - close_s, hdr_r.top() + (hdr_h - close_s) * 0.5),
                Vec2::splat(close_s),
            );
            let close_resp = ui.interact(close_r, egui::Id::new("res_close_x"), egui::Sense::click());
            draw_chamfer_panel(
                ui.painter(),
                close_r,
                7.0 * ui_s,
                if close_resp.hovered() {
                    Color32::from_rgb(138, 32, 46)
                } else {
                    Color32::from_rgb(92, 22, 34)
                },
                ACCENT_RED,
                close_resp.hovered(),
            );
            ui.painter().text(
                close_r.center(),
                Align2::CENTER_CENTER,
                "X",
                FontId::proportional(14.5 * ui_s),
                Color32::WHITE,
            );
            if close_resp.clicked() {
                close_clicked = true;
            }

            let gold_r = Rect::from_min_size(
                Pos2::new(close_r.left() - 216.0 * ui_s, hdr_r.top() + 5.0 * ui_s),
                Vec2::new(206.0 * ui_s, hdr_h - 10.0 * ui_s),
            );
            draw_chamfer_panel(ui.painter(), gold_r, 8.0 * ui_s, BG_INSET, gold, false);
            draw_icon(
                ui.painter(),
                Pos2::new(gold_r.left() + 20.0 * ui_s, gold_r.center().y),
                20.0 * ui_s,
                UiIcon::Coin,
                gold,
            );
            ui.painter().text(
                Pos2::new(gold_r.left() + 38.0 * ui_s, gold_r.top() + 16.0 * ui_s),
                Align2::LEFT_CENTER,
                format_gold_i64(me.gold),
                font_bold(16.0 * ui_s),
                gold,
            );
            let eff_inc = me.effective_income_rate();
            ui.painter().text(
                Pos2::new(gold_r.left() + 38.0 * ui_s, gold_r.top() + 33.0 * ui_s),
                Align2::LEFT_CENTER,
                format!("+{} / 6 с  ·  {}", format_gold_i64(eff_inc), snap.theme.epoch_label()),
                FontId::proportional(10.0 * ui_s),
                TEXT_SECONDARY,
            );
            if me.gold >= 10_000 {
                ui.interact(gold_r, egui::Id::new("res_gold_exact_tip"), egui::Sense::hover())
                    .on_hover_text(format!("Точная казна: {} зол.", format_spaced_i64(me.gold)));
            }

            // 2. UNIFIED WORKSPACE: Left Lab Column (10 Epoch Branches) + Center Constellation (127 Stars) + Right Inspector
            let body_r = Rect::from_min_max(
                Pos2::new(inner.left(), hdr_r.bottom() + gap),
                Pos2::new(inner.right(), inner.bottom() - footer_h - gap),
            );
            let lab_w = (292.0 * ui_s).clamp(215.0 * ui_s, body_r.width() * 0.25);
            let insp_w = (352.0 * ui_s).clamp(260.0 * ui_s, body_r.width() * 0.28);
            let lab_r = Rect::from_min_size(body_r.min, Vec2::new(lab_w, body_r.height()));
            let tree_r = Rect::from_min_max(
                Pos2::new(lab_r.right() + gap, body_r.top()),
                Pos2::new(body_r.right() - insp_w - gap, body_r.bottom()),
            );
            let insp_r = Rect::from_min_max(Pos2::new(tree_r.right() + gap, body_r.top()), body_r.max);

            draw_chamfer_panel(
                ui.painter(),
                lab_r,
                12.0 * ui_s,
                Color32::from_rgb(8, 15, 28),
                Color32::from_rgba_unmultiplied(63, 212, 255, 110),
                false,
            );
            draw_chamfer_panel(
                ui.painter(),
                tree_r,
                12.0 * ui_s,
                Color32::from_rgb(6, 10, 18),
                Color32::from_rgba_unmultiplied(63, 212, 255, 110),
                false,
            );

            draw_lab_branches_sidebar(ui, &input, &mut state, lab_r, ui_s, pending_actions);
            draw_unified_constellation_and_inspector(
                ui,
                &input,
                &mut state,
                tree_r,
                insp_r,
                ui_s,
                pending_actions,
            );

            // 3. BOTTOM FOOTER BAR
            let foot_r = Rect::from_min_size(
                Pos2::new(inner.left(), inner.bottom() - footer_h),
                Vec2::new(inner.width(), footer_h),
            );
            let close_btn_w = 148.0 * ui_s;
            let foot_gap = 10.0 * ui_s;
            let info_w = (foot_r.width() * 0.22).clamp(210.0 * ui_s, 300.0 * ui_s);
            let inf_w = (foot_r.width() * 0.28).clamp(290.0 * ui_s, 376.0 * ui_s);
            let prog_w = foot_r.width() - info_w - inf_w - close_btn_w - foot_gap * 3.0;

            let info_r = Rect::from_min_size(foot_r.min, Vec2::new(info_w, footer_h));
            draw_chamfer_panel(
                ui.painter(),
                info_r,
                10.0 * ui_s,
                Color32::from_rgb(10, 20, 34),
                Color32::from_rgba_unmultiplied(63, 212, 255, 110),
                false,
            );
            if let Some(active) = &me.active_tech {
                let frac = (1.0 - active.remaining_sec / active.total_sec.max(0.1)).clamp(0.0, 1.0);
                draw_icon(
                    ui.painter(),
                    Pos2::new(info_r.left() + 22.0 * ui_s, info_r.center().y),
                    19.0 * ui_s,
                    UiIcon::Tech,
                    cyan,
                );
                ui.painter().text(
                    Pos2::new(info_r.left() + 40.0 * ui_s, info_r.top() + 19.0 * ui_s),
                    Align2::LEFT_CENTER,
                    format!(
                        "{} Ур.{} ({:.1} с)",
                        active.branch.epoch_title(snap.theme),
                        active.target_level,
                        active.remaining_sec.max(0.0)
                    ),
                    font_bold(11.4 * ui_s),
                    cyan,
                );
                let pb = Rect::from_min_size(
                    Pos2::new(info_r.left() + 40.0 * ui_s, info_r.bottom() - 22.0 * ui_s),
                    Vec2::new(info_r.width() - 54.0 * ui_s, 8.0 * ui_s),
                );
                ui.painter().rect_filled(pb, 4.0, Color32::from_rgb(18, 34, 54));
                ui.painter().rect_filled(
                    Rect::from_min_size(pb.min, Vec2::new(pb.width() * frac, pb.height())),
                    4.0,
                    cyan,
                );
            } else {
                draw_icon(
                    ui.painter(),
                    Pos2::new(info_r.left() + 22.0 * ui_s, info_r.center().y),
                    19.0 * ui_s,
                    UiIcon::Crown,
                    gold,
                );
                let info_txt_r = Rect::from_min_max(
                    Pos2::new(info_r.left() + 40.0 * ui_s, info_r.top() + 8.0 * ui_s),
                    Pos2::new(info_r.right() - 10.0 * ui_s, info_r.bottom() - 8.0 * ui_s),
                );
                ui.allocate_ui_at_rect(info_txt_r, |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0 * ui_s;
                    ui.label(
                        RichText::new("Матрица технологий")
                            .size(11.8 * ui_s)
                            .strong()
                            .color(Color32::WHITE),
                    );
                    ui.add(
                        egui::Label::new(
                            RichText::new("127 узлов созвездия + 10 ветвей эпохи + ∞ перегрузка.")
                                .size(9.8 * ui_s)
                                .color(Color32::from_rgb(168, 196, 224)),
                        )
                        .wrap(true),
                    );
                });
            }

            // INFINITE DAMAGE UPGRADE CARD (Always accessible across all Research tabs!)
            let inf_r = Rect::from_min_size(
                Pos2::new(info_r.right() + foot_gap, foot_r.top()),
                Vec2::new(inf_w, footer_h),
            );
            let sb_free_inf = snap.mode == GameMode::Sandbox
                && input.local_player == PlayerId::P1
                && snap.sandbox.as_ref().is_some_and(|s| s.free_instant_build);
            let inf_lv = me.infinite_damage_level;
            let inf_cost = if sb_free_inf {
                0
            } else {
                crate::model::PlayerState::infinite_damage_cost(inf_lv, snap.mode)
            };
            let inf_mult = me.infinite_damage_mult();
            let inf_next_mult = 1.12_f32 * inf_mult;
            let inf_allow = !input.is_paused || snap.mode == GameMode::Sandbox;
            let inf_can_buy = inf_allow && me.gold >= inf_cost;
            draw_chamfer_panel(
                ui.painter(),
                inf_r,
                10.0 * ui_s,
                Color32::from_rgb(18, 22, 34),
                if inf_can_buy { gold } else { Color32::from_rgba_unmultiplied(245, 190, 65, 120) },
                inf_can_buy,
            );
            ui.painter().text(
                Pos2::new(inf_r.left() + 12.0 * ui_s, inf_r.top() + 19.0 * ui_s),
                Align2::LEFT_CENTER,
                format!("∞ Бесконечный урон · Ур. {}", inf_lv),
                font_bold(11.8 * ui_s),
                gold,
            );
            ui.painter().text(
                Pos2::new(inf_r.left() + 12.0 * ui_s, inf_r.top() + 41.0 * ui_s),
                Align2::LEFT_CENTER,
                format!("Урон башен ×{:.2} (+12%/ур.)", inf_mult),
                FontId::proportional(10.5 * ui_s),
                Color32::from_rgb(134, 239, 172),
            );
            let inf_btn_w = (128.0 * ui_s).min(inf_r.width() * 0.42);
            let inf_btn_r = Rect::from_min_size(
                Pos2::new(inf_r.right() - inf_btn_w - 8.0 * ui_s, inf_r.top() + 9.0 * ui_s),
                Vec2::new(inf_btn_w, footer_h - 18.0 * ui_s),
            );
            ui.allocate_ui_at_rect(inf_btn_r, |ui| {
                let lbl = format!("+12% · {}", format_gold_i64(inf_cost));
                if tactical_button(
                    ui,
                    &lbl,
                    if inf_can_buy { ACCENT_GREEN } else { gold },
                    inf_btn_r.size(),
                    inf_can_buy,
                    Some(UiIcon::Bolt),
                    None,
                )
                .on_hover_text(format!(
                    "Бесконечное усиление урона башен (Ур. {inf_lv} → {})\n• Множитель урона: ×{inf_mult:.2} → ×{inf_next_mult:.2} (+12% за уровень)\n• Работает на все 6 типов башен и не имеет потолка!\n• Стоимость: {} зол.",
                    inf_lv + 1,
                    format_spaced_i64(inf_cost),
                ))
                .clicked()
                {
                    pending_actions.push(PlayerAction::UpgradeInfiniteDamage);
                }
            });

            let prog_r = Rect::from_min_size(
                Pos2::new(inf_r.right() + foot_gap, foot_r.top()),
                Vec2::new(prog_w, footer_h),
            );
            draw_chamfer_panel(
                ui.painter(),
                prog_r,
                10.0 * ui_s,
                Color32::from_rgb(10, 20, 34),
                Color32::from_rgba_unmultiplied(63, 212, 255, 110),
                false,
            );
            ui.painter().text(
                Pos2::new(prog_r.left() + 14.0 * ui_s, prog_r.top() + 16.0 * ui_s),
                Align2::LEFT_CENTER,
                "Освоение секторов созвездия",
                FontId::proportional(11.6 * ui_s),
                Color32::WHITE,
            );
            ui.painter().text(
                Pos2::new(prog_r.right() - 14.0 * ui_s, prog_r.top() + 16.0 * ui_s),
                Align2::RIGHT_CENTER,
                format!("Созвездие: {}/{} · Тир {}/6", total_skills, NUM_SKILL_NODES, tier),
                font_bold(12.0 * ui_s),
                gold,
            );

            let graph = skill_graph();
            let pip_gap = 6.0 * ui_s;
            let pip_total_w = prog_r.width() - 28.0 * ui_s;
            let pip_w = (pip_total_w - pip_gap * 5.0) / 6.0;
            for (idx, sec) in SkillSector::ALL.into_iter().enumerate() {
                let mut total_sec = 0usize;
                let mut unlocked_sec = 0usize;
                for n in &graph.nodes {
                    if n.id > 0 && n.sector == sec {
                        total_sec += 1;
                        if me.has_skill_node(n.id as usize) {
                            unlocked_sec += 1;
                        }
                    }
                }
                let px = prog_r.left() + 14.0 * ui_s + idx as f32 * (pip_w + pip_gap);
                let pr = Rect::from_min_size(Pos2::new(px, prog_r.top() + 33.0 * ui_s), Vec2::new(pip_w, 20.0 * ui_s));
                let col = sector_color(sec);
                ui.painter().rect_filled(pr, 4.0, Color32::from_rgb(15, 24, 38));
                if unlocked_sec > 0 && total_sec > 0 {
                    let f = (unlocked_sec as f32 / total_sec as f32).clamp(0.0, 1.0);
                    ui.painter().rect_filled(
                        Rect::from_min_size(pr.min, Vec2::new(pr.width() * f, pr.height())),
                        4.0,
                        Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 145),
                    );
                }
                ui.painter().rect_stroke(pr, 4.0, Stroke::new(1.0_f32, col.gamma_multiply(0.8)));
                ui.painter().text(
                    pr.center(),
                    Align2::CENTER_CENTER,
                    format!("{} {}/{}", sec.short_name(), unlocked_sec, total_sec),
                    FontId::proportional(9.5 * ui_s),
                    Color32::WHITE,
                );
            }

            let close_r = Rect::from_min_size(
                Pos2::new(foot_r.right() - close_btn_w, foot_r.top() + 6.0 * ui_s),
                Vec2::new(close_btn_w, 50.0 * ui_s),
            );
            ui.allocate_ui_at_rect(close_r, |ui| {
                if tactical_button(
                    ui,
                    "<- Закрыть",
                    ACCENT_BLUE,
                    Vec2::new(close_btn_w, 50.0 * ui_s),
                    true,
                    None,
                    Some("B"),
                )
                .clicked()
                {
                    close_clicked = true;
                }
            });
        });

    if close_clicked {
        *state.show = false;
    }
}

fn draw_unified_constellation_and_inspector(
    ui: &mut egui::Ui,
    input: &ResearchModalInput<'_>,
    state: &mut ResearchModalState<'_>,
    tree_r: Rect,
    insp_r: Rect,
    ui_s: f32,
    pending_actions: &mut Vec<PlayerAction>,
) {
    let snap = input.snap;
    let me = &snap.players[input.local_player.index()];
    let graph = skill_graph();
    let gold = ACCENT_GOLD;
    let cyan = ACCENT_CYAN;
    let green = Color32::from_rgb(74, 222, 128);
    let sb_free = snap.mode == GameMode::Sandbox
        && input.local_player == PlayerId::P1
        && snap.sandbox.as_ref().is_some_and(|s| s.free_instant_build);
    let allow_action = !input.is_paused || snap.mode == GameMode::Sandbox;

    if *state.selected_skill >= graph.nodes.len() {
        *state.selected_skill = 0;
    }
    *state.tree_zoom = state.tree_zoom.clamp(0.85, 3.60);

    let view_r = tree_r.shrink(3.0);
    let top_bar_rect = Rect::from_min_size(view_r.min + Vec2::splat(8.0 * ui_s), Vec2::new(view_r.width() - 16.0 * ui_s, 36.0 * ui_s));
    let bot_bar_rect = Rect::from_min_size(Pos2::new(view_r.left() + 8.0 * ui_s, view_r.bottom() - 40.0 * ui_s), Vec2::new(view_r.width() - 16.0 * ui_s, 32.0 * ui_s));
    let pan_r = Rect::from_min_max(
        Pos2::new(view_r.left(), top_bar_rect.bottom() + 2.0),
        Pos2::new(view_r.right(), bot_bar_rect.top() - 2.0),
    );
    let base_fit = ((view_r.width().min(view_r.height()) - 28.0 * ui_s) / 1200.0).clamp(0.28, 0.92);
    let initial_scale = base_fit * *state.tree_zoom;
    let max_pan = (560.0 * initial_scale).max(160.0);
    state.tree_pan.x = state.tree_pan.x.clamp(-max_pan, max_pan);
    state.tree_pan.y = state.tree_pan.y.clamp(-max_pan, max_pan);

    // Pan & Wheel Zoom Handling on canvas (excluding top/bottom overlay bars)
    let bg_resp = ui.interact(pan_r, egui::Id::new("constellation_canvas_pan"), egui::Sense::drag());
    if bg_resp.dragged() {
        *state.tree_pan += bg_resp.drag_delta();
        state.tree_pan.x = state.tree_pan.x.clamp(-max_pan, max_pan);
        state.tree_pan.y = state.tree_pan.y.clamp(-max_pan, max_pan);
    }
    if view_r.contains(ui.input(|i| i.pointer.hover_pos().unwrap_or(Pos2::new(-9999.0, -9999.0)))) {
        let scroll = ui.input(|i| i.smooth_scroll_delta.y);
        if scroll.abs() > 0.5 {
            let old_z = *state.tree_zoom;
            let new_z = (old_z * 1.0019_f32.powf(scroll)).clamp(0.85, 3.60);
            if (new_z - old_z).abs() > 0.0005 {
                if let Some(hp) = ui.input(|i| i.pointer.hover_pos()) {
                    let ratio = new_z / old_z;
                    let rel = hp - view_r.center() - *state.tree_pan;
                    *state.tree_pan += rel * (1.0 - ratio);
                }
                *state.tree_zoom = new_z;
            }
        }
    }

    let origin = view_r.center() + *state.tree_pan;
    let world_to_screen_scale = base_fit * *state.tree_zoom;
    let to_screen = |wx: f32, wy: f32| -> Pos2 {
        Pos2::new(origin.x + wx * world_to_screen_scale, origin.y + wy * world_to_screen_scale)
    };

    // Clipped Painter for deep cosmic astrolabe background, edges, and nodes
    let tp = ui.painter().with_clip_rect(view_r);

    // Subtle Cosmic Radials & Astrolabe Orbit Rings (PoE style — soft glow, zero hard Venn circles)
    for (rad_m, al) in [(600.0_f32, 22_u8), (450.0, 18), (300.0, 16), (170.0, 18)] {
        tp.circle_filled(
            origin,
            rad_m * world_to_screen_scale,
            Color32::from_rgba_unmultiplied(24, 46, 82, al),
        );
    }
    for r in [74.0_f32, 144.0, 214.0, 264.0, 330.0, 430.0, 494.0, 558.0] {
        tp.circle_stroke(
            origin,
            r * world_to_screen_scale,
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(92, 138, 196, 26)),
        );
    }
    for sec in SkillSector::ALL {
        let a = sec.angle_deg().to_radians();
        let p_in = Pos2::new(
            origin.x + 56.0 * world_to_screen_scale * a.cos(),
            origin.y + 56.0 * world_to_screen_scale * a.sin(),
        );
        let p_out = Pos2::new(
            origin.x + 595.0 * world_to_screen_scale * a.cos(),
            origin.y + 595.0 * world_to_screen_scale * a.sin(),
        );
        let sc = sector_color(sec);
        tp.line_segment(
            [p_in, p_out],
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(sc.r(), sc.g(), sc.b(), 26)),
        );
        // Soft multi-step radial nebula halo around Sector Anchor Hub & Keystone
        let hub_pos = to_screen(214.0 * a.cos(), 214.0 * a.sin());
        for (hr, ha) in [(84.0_f32, 5_u8), (54.0, 8), (30.0, 11)] {
            tp.circle_filled(
                hub_pos,
                hr * world_to_screen_scale,
                Color32::from_rgba_unmultiplied(sc.r(), sc.g(), sc.b(), ha),
            );
        }
    }

    // Determine hovered node cleanly in screen space (ignoring top/bottom UI strip)
    let pointer_pos = ui.input(|i| i.pointer.hover_pos());
    let pointer_in_graph = pointer_pos.is_some_and(|p| pan_r.contains(p));

    let node_screen_radius = |tier: SkillNodeTier| -> f32 {
        let wr = match tier {
            SkillNodeTier::Core => 28.0,
            SkillNodeTier::Keystone => 23.0,
            SkillNodeTier::Notable => 17.0,
            SkillNodeTier::Minor => 10.8,
        };
        (wr * world_to_screen_scale).max(4.6)
    };

    let mut hovered_node: Option<usize> = None;
    if pointer_in_graph {
        if let Some(pp) = pointer_pos {
            let mut best_d = f32::MAX;
            for (idx, node) in graph.nodes.iter().enumerate() {
                let np = to_screen(node.x, node.y);
                let hit_r = (node_screen_radius(node.tier) + 6.0 * ui_s).max(11.0);
                let d = pp.distance(np);
                if d <= hit_r && d < best_d {
                    best_d = d;
                    hovered_node = Some(idx);
                }
            }
        }
    }

    // Shortest path highlighting from unlocked frontier to hovered or selected locked target
    let path_target = hovered_node
        .filter(|&i| !me.has_skill_node(i))
        .unwrap_or(*state.selected_skill);
    let hl_path = shortest_path_to_node(&me.constellation_unlocked, path_target);
    let mut path_edge_set: HashSet<(u16, u16)> = HashSet::new();
    let mut path_node_set: HashSet<usize> = HashSet::new();
    for &id in &hl_path {
        path_node_set.insert(id as usize);
    }
    for w in hl_path.windows(2) {
        let (a, b) = (w[0].min(w[1]), w[0].max(w[1]));
        path_edge_set.insert((a, b));
    }

    // Search matching
    let q = state.search_query.trim().to_lowercase();
    let searching = !q.is_empty();
    let mut search_matches = vec![false; graph.nodes.len()];
    let mut match_count = 0usize;
    if searching {
        for (idx, n) in graph.nodes.iter().enumerate() {
            let mut hit = n.name.to_lowercase().contains(&q)
                || n.desc.to_lowercase().contains(&q)
                || n.sector.name().to_lowercase().contains(&q);
            if !hit {
                for &(m, val) in &n.mods {
                    if m.format_line(val).to_lowercase().contains(&q) {
                        hit = true;
                        break;
                    }
                }
            }
            if hit {
                search_matches[idx] = true;
                match_count += 1;
            }
        }
    }

    // Draw Edges (Curved orbital arcs + straight radial links)
    for e in &graph.edges {
        let na = &graph.nodes[e.a as usize];
        let nb = &graph.nodes[e.b as usize];
        let a_on = me.has_skill_node(e.a as usize);
        let b_on = me.has_skill_node(e.b as usize);
        let a_avail = me.can_unlock_skill_node(e.a as usize);
        let b_avail = me.can_unlock_skill_node(e.b as usize);
        let key = (e.a.min(e.b), e.a.max(e.b));
        let in_path = path_edge_set.contains(&key);

        let pts: Vec<Pos2> = if let Some(arc_r) = e.arc_radius {
            let aa = na.y.atan2(na.x);
            let mut ab = nb.y.atan2(nb.x);
            let mut diff = ab - aa;
            while diff > std::f32::consts::PI {
                diff -= std::f32::consts::TAU;
            }
            while diff < -std::f32::consts::PI {
                diff += std::f32::consts::TAU;
            }
            ab = aa + diff;
            let ra = na.x.hypot(na.y);
            let rb = nb.x.hypot(nb.y);
            let steps = 8usize;
            (0..=steps)
                .map(|s| {
                    let t = s as f32 / steps as f32;
                    let ang = aa + (ab - aa) * t;
                    // Smooth arc radius interpolation from endpoint radii toward arc_r at middle
                    let mid_blend = 4.0 * t * (1.0 - t);
                    let r_lin = ra + (rb - ra) * t;
                    let rr = r_lin + (arc_r - r_lin) * mid_blend;
                    to_screen(rr * ang.cos(), rr * ang.sin())
                })
                .collect()
        } else {
            vec![to_screen(na.x, na.y), to_screen(nb.x, nb.y)]
        };

        if a_on && b_on {
            let sc = sector_color(if na.id == 0 { nb.sector } else { na.sector });
            tp.add(egui::Shape::line(
                pts.clone(),
                Stroke::new((5.2 * world_to_screen_scale).clamp(3.2, 6.5), Color32::from_rgba_unmultiplied(gold.r(), gold.g(), gold.b(), 42)),
            ));
            tp.add(egui::Shape::line(
                pts,
                Stroke::new((2.4 * world_to_screen_scale).clamp(1.6, 3.2), Color32::from_rgb(
                    ((gold.r() as u16 + sc.r() as u16) / 2) as u8,
                    ((gold.g() as u16 + sc.g() as u16) / 2) as u8,
                    ((gold.b() as u16 + sc.b() as u16) / 2) as u8,
                )),
            ));
        } else if in_path {
            let pulse = 0.72 + 0.28 * (input.ui_time * 5.0).sin();
            tp.add(egui::Shape::line(
                pts.clone(),
                Stroke::new(4.5_f32, Color32::from_rgba_unmultiplied(63, 212, 255, (75.0 * pulse) as u8)),
            ));
            tp.add(egui::Shape::line(
                pts,
                Stroke::new(2.1_f32, Color32::from_rgba_unmultiplied(63, 212, 255, (235.0 * pulse) as u8)),
            ));
        } else if (a_on && b_avail) || (b_on && a_avail) {
            tp.add(egui::Shape::line(
                pts,
                Stroke::new((1.9 * world_to_screen_scale).clamp(1.2, 2.5), Color32::from_rgba_unmultiplied(92, 186, 232, 138)),
            ));
        } else {
            tp.add(egui::Shape::line(
                pts,
                Stroke::new((1.4 * world_to_screen_scale).clamp(0.9, 1.8), Color32::from_rgba_unmultiplied(68, 80, 102, 105)),
            ));
        }
    }

    // Draw Nodes & handle single/double click on nodes
    let mut clicked_node: Option<(usize, bool)> = None;
    for (idx, node) in graph.nodes.iter().enumerate() {
        let np = to_screen(node.x, node.y);
        if !view_r.expand(45.0).contains(np) {
            continue;
        }
        let rad = node_screen_radius(node.tier);
        let is_on = me.has_skill_node(idx);
        let can_unlock = me.can_unlock_skill_node(idx);
        let cost = if sb_free {
            0
        } else {
            me.skill_node_cost(idx, snap.mode).unwrap_or(0)
        };
        let can_afford = me.gold >= cost;
        let is_selected = *state.selected_skill == idx;
        let is_hovered = hovered_node == Some(idx);
        let in_path = path_node_set.contains(&idx);
        let is_match = searching && search_matches[idx];
        let dimmed = searching && !is_match && !is_on;
        let sc = sector_color(node.sector);

        // Search spotlight glow (PoE crimson-white search beacon)
        if is_match {
            let p = 0.78 + 0.22 * (input.ui_time * 6.0).sin();
            tp.circle_stroke(
                np,
                rad + 5.5,
                Stroke::new(2.4_f32, Color32::from_rgba_unmultiplied(255, 92, 92, (235.0 * p) as u8)),
            );
        }

        if node.tier == SkillNodeTier::Core {
            // Iconic tri-color Core Astrolabe Jewel at center!
            let outer_r = rad;
            tp.circle_filled(np, outer_r * 1.45, Color32::from_rgba_unmultiplied(250, 204, 21, 30));
            tp.circle_filled(np, outer_r, Color32::from_rgb(16, 22, 34));
            tp.circle_stroke(np, outer_r, Stroke::new(2.6_f32, gold));
            tp.circle_stroke(np, outer_r * 0.78, Stroke::new(1.2_f32, cyan));
            // 3 glowing tri-orb shards (Crimson, Azure, Emerald)
            for (k, c) in [
                (0, Color32::from_rgb(244, 72, 96)),
                (1, Color32::from_rgb(56, 198, 255)),
                (2, Color32::from_rgb(74, 222, 128)),
            ] {
                let ang = -std::f32::consts::FRAC_PI_2 + k as f32 * std::f32::consts::TAU / 3.0;
                let sub = Pos2::new(np.x + outer_r * 0.34 * ang.cos(), np.y + outer_r * 0.34 * ang.sin());
                tp.circle_filled(sub, outer_r * 0.26, c);
            }
            tp.circle_filled(np, outer_r * 0.16, Color32::WHITE);
        } else {
            let frame_col = if is_selected || is_hovered {
                Color32::WHITE
            } else if is_on {
                if node.tier == SkillNodeTier::Keystone { gold } else { Color32::from_rgb(236, 194, 82) }
            } else if can_unlock && can_afford {
                Color32::from_rgb(74, 222, 128)
            } else if can_unlock {
                cyan
            } else if in_path {
                Color32::from_rgba_unmultiplied(63, 212, 255, 190)
            } else if dimmed {
                Color32::from_rgb(38, 44, 56)
            } else {
                Color32::from_rgba_unmultiplied(
                    ((sc.r() as u16 + 75) / 2) as u8,
                    ((sc.g() as u16 + 85) / 2) as u8,
                    ((sc.b() as u16 + 105) / 2) as u8,
                    155,
                )
            };

            let fill_col = if is_on {
                Color32::from_rgb(24, 34, 28)
            } else if can_unlock {
                Color32::from_rgb(14, 30, 48)
            } else {
                Color32::from_rgb(11, 16, 26)
            };

            if is_on {
                tp.circle_filled(
                    np,
                    rad * 1.48,
                    Color32::from_rgba_unmultiplied(gold.r(), gold.g(), gold.b(), 34),
                );
            } else if can_unlock {
                let p = 0.65 + 0.35 * (input.ui_time * 4.4).sin();
                let halo_c = if can_afford { green } else { cyan };
                tp.circle_filled(
                    np,
                    rad * 1.42,
                    Color32::from_rgba_unmultiplied(halo_c.r(), halo_c.g(), halo_c.b(), (42.0 * p) as u8),
                );
            }

            // Ornate diamond rim barbs on Keystones!
            if node.tier == SkillNodeTier::Keystone {
                for rot in 0..4 {
                    let a = rot as f32 * std::f32::consts::FRAC_PI_2 + std::f32::consts::FRAC_PI_4;
                    let tip = Pos2::new(np.x + rad * 1.32 * a.cos(), np.y + rad * 1.32 * a.sin());
                    tp.circle_filled(tip, (rad * 0.16).max(2.0), frame_col);
                }
                tp.circle_stroke(np, rad * 1.16, Stroke::new(1.1_f32, frame_col.gamma_multiply(0.65)));
            } else if node.tier == SkillNodeTier::Notable {
                tp.circle_stroke(np, rad * 1.15, Stroke::new(0.9_f32, frame_col.gamma_multiply(0.45)));
            }

            tp.circle_filled(np, rad, fill_col);
            let border_w = match node.tier {
                SkillNodeTier::Keystone => 2.4_f32,
                SkillNodeTier::Notable => 1.9_f32,
                SkillNodeTier::Minor => 1.3_f32,
                SkillNodeTier::Core => 2.4_f32,
            };
            tp.circle_stroke(np, rad, Stroke::new(border_w, frame_col));

            // Inner glyph / icon
            let glyph_col = if is_on {
                gold
            } else if can_unlock {
                sc
            } else if dimmed {
                Color32::from_rgb(56, 64, 78)
            } else {
                sc.gamma_multiply(0.65)
            };
            if rad >= 7.8 {
                draw_icon(&tp, np, rad * 1.15, skill_icon(node), glyph_col);
            } else {
                tp.circle_filled(np, (rad * 0.42).max(1.8), glyph_col);
            }
        }

        // Zoom-adaptive crisp label under Keystones / Notables / Minors when zoomed in
        let show_lbl = match node.tier {
            SkillNodeTier::Keystone => *state.tree_zoom >= 1.18 || is_hovered || is_selected,
            SkillNodeTier::Notable => *state.tree_zoom >= 1.52 || is_hovered || is_selected,
            SkillNodeTier::Minor => *state.tree_zoom >= 2.25,
            SkillNodeTier::Core => *state.tree_zoom >= 1.45,
        };
        if show_lbl && !dimmed {
            let fsize = match node.tier {
                SkillNodeTier::Keystone => 11.0 * ui_s,
                SkillNodeTier::Notable => 10.0 * ui_s,
                _ => 9.0 * ui_s,
            };
            tp.text(
                Pos2::new(np.x, np.y + rad + 8.0 * ui_s),
                Align2::CENTER_TOP,
                node.name,
                FontId::proportional(fsize),
                if is_on { gold } else if can_unlock { Color32::WHITE } else { Color32::from_rgb(176, 194, 214) },
            );
        }

        if is_hovered {
            let nr = Rect::from_center_size(np, Vec2::splat((rad * 2.2).max(20.0)));
            let resp = ui.interact(nr, egui::Id::new(("constellation_node", idx)), egui::Sense::click());
            if resp.double_clicked() {
                clicked_node = Some((idx, true));
            } else if resp.clicked() {
                clicked_node = Some((idx, false));
            }
        }
    }

    if let Some((idx, dbl)) = clicked_node {
        let already_selected = *state.selected_skill == idx && *state.tab == 0;
        *state.selected_skill = idx;
        *state.tab = 0;
        let can_unlock = me.can_unlock_skill_node(idx);
        let cost = if sb_free {
            0
        } else {
            me.skill_node_cost(idx, snap.mode).unwrap_or(0)
        };
        if (dbl || *state.quick_buy || already_selected)
            && allow_action
            && can_unlock
            && me.gold >= cost
        {
            pending_actions.push(PlayerAction::UnlockSkillNode(idx as u16));
        }
    }

    // Floating Hover Card on Canvas (works cleanly at ANY zoom level!)
    if let Some(h_idx) = hovered_node {
        let hnode = &graph.nodes[h_idx];
        let hpos = to_screen(hnode.x, hnode.y);
        let h_on = me.has_skill_node(h_idx);
        let h_can = me.can_unlock_skill_node(h_idx);
        let h_cost = if sb_free { 0 } else { me.skill_node_cost(h_idx, snap.mode).unwrap_or(0) };
        let h_sc = sector_color(hnode.sector);

        let lines: Vec<String> = hnode.mods.iter().map(|&(m, v)| m.format_line(v)).collect();
        let card_w = 278.0 * ui_s;
        let card_h = (94.0 + lines.len() as f32 * 16.0) * ui_s;
        let mut cx = hpos.x + 18.0 * ui_s;
        if cx + card_w > view_r.right() - 8.0 * ui_s {
            cx = hpos.x - card_w - 18.0 * ui_s;
        }
        let mut cy = hpos.y - card_h * 0.5;
        cy = cy.clamp(view_r.top() + 44.0 * ui_s, view_r.bottom() - card_h - 44.0 * ui_s);
        let card_r = Rect::from_min_size(Pos2::new(cx, cy), Vec2::new(card_w, card_h));

        let ov = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("skill_hover_tip")));
        draw_chamfer_panel(
            &ov,
            card_r,
            9.0 * ui_s,
            Color32::from_rgba_unmultiplied(8, 16, 28, 248),
            if h_on { gold } else { h_sc },
            true,
        );
        ov.text(
            Pos2::new(card_r.left() + 12.0 * ui_s, card_r.top() + 15.0 * ui_s),
            Align2::LEFT_CENTER,
            format!("{} · {}", hnode.sector.short_name(), hnode.tier.label()),
            FontId::proportional(9.8 * ui_s),
            h_sc,
        );
        ov.text(
            Pos2::new(card_r.left() + 12.0 * ui_s, card_r.top() + 33.0 * ui_s),
            Align2::LEFT_CENTER,
            hnode.name,
            font_bold(13.0 * ui_s),
            Color32::WHITE,
        );
        let status_txt = if h_on {
            "✓ Изучено".to_string()
        } else if h_can {
            format!("Доступно · {} зол.", format_gold_i64(h_cost))
        } else {
            let p = shortest_path_to_node(&me.constellation_unlocked, h_idx);
            let steps = p.len().saturating_sub(1);
            format!("{} зол. · {} шаг(а)", format_gold_i64(h_cost), steps)
        };
        ov.text(
            Pos2::new(card_r.left() + 12.0 * ui_s, card_r.top() + 51.0 * ui_s),
            Align2::LEFT_CENTER,
            status_txt,
            FontId::proportional(10.8 * ui_s),
            if h_on { green } else if h_can && me.gold >= h_cost { gold } else { cyan },
        );
        for (li, line) in lines.iter().enumerate() {
            ov.text(
                Pos2::new(card_r.left() + 12.0 * ui_s, card_r.top() + (71.0 + li as f32 * 16.0) * ui_s),
                Align2::LEFT_CENTER,
                format!("• {line}"),
                FontId::proportional(10.6 * ui_s),
                Color32::from_rgb(192, 244, 212),
            );
        }
        ov.text(
            Pos2::new(card_r.left() + 12.0 * ui_s, card_r.bottom() - 12.0 * ui_s),
            Align2::LEFT_CENTER,
            if h_can {
                "Клик / 2×клик — изучить мгновенно"
            } else {
                "Клик — выделить путь к узлу"
            },
            FontId::proportional(9.2 * ui_s),
            TEXT_SECONDARY,
        );
    }

    // TOP CANVAS OVERLAY: Search Bar + Quick-Buy Toggle
    ui.allocate_ui_at_rect(top_bar_rect, |ui| {
        ui.horizontal(|ui| {
            let search_bg = Rect::from_min_size(top_bar_rect.min, Vec2::new(260.0 * ui_s, 30.0 * ui_s));
            draw_chamfer_panel(
                ui.painter(),
                search_bg,
                7.0 * ui_s,
                Color32::from_rgba_unmultiplied(10, 20, 36, 232),
                Color32::from_rgba_unmultiplied(63, 212, 255, 110),
                false,
            );
            ui.allocate_ui_at_rect(search_bg.shrink2(Vec2::new(8.0 * ui_s, 3.0 * ui_s)), |ui| {
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(state.search_query)
                            .desired_width(178.0 * ui_s)
                            .hint_text("Поиск: урон, крит, фермы...")
                            .frame(false),
                    );
                    if searching {
                        ui.label(RichText::new(format!("{}", match_count)).size(10.5 * ui_s).color(ACCENT_RED));
                        if ui.small_button("×").clicked() {
                            state.search_query.clear();
                        }
                    }
                });
            });

            ui.add_space(6.0 * ui_s);
            let qb_col = if *state.quick_buy { green } else { cyan };
            let qb_lbl = if *state.quick_buy { "1-клик: ВКЛ" } else { "1-клик: выкл" };
            if tactical_button(ui, qb_lbl, qb_col, Vec2::new(146.0 * ui_s, 30.0 * ui_s), true, Some(UiIcon::Bolt), None)
                .on_hover_text("Когда включено — клик по любому доступному узлу изучает его сразу")
                .clicked()
            {
                *state.quick_buy = !*state.quick_buy;
            }

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if tactical_button(ui, "Обзор (100%)", cyan, Vec2::new(112.0 * ui_s, 30.0 * ui_s), true, None, None).clicked() {
                    *state.tree_pan = Vec2::ZERO;
                    *state.tree_zoom = 1.0;
                }
                if tactical_button(ui, "+", cyan, Vec2::new(32.0 * ui_s, 30.0 * ui_s), true, None, None).clicked() {
                    *state.tree_zoom = (*state.tree_zoom * 1.25).min(3.60);
                }
                if tactical_button(ui, "-", cyan, Vec2::new(32.0 * ui_s, 30.0 * ui_s), true, None, None).clicked() {
                    *state.tree_zoom = (*state.tree_zoom / 1.25).max(0.85);
                }
            });
        });
    });

    // BOTTOM CANVAS OVERLAY: Quick Sector Focus Pills
    ui.allocate_ui_at_rect(bot_bar_rect, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 5.0 * ui_s;
            if tactical_button(ui, "Центр", gold, Vec2::new(66.0 * ui_s, 26.0 * ui_s), true, None, None).clicked() {
                *state.tree_pan = Vec2::ZERO;
                *state.tree_zoom = 1.0;
                *state.selected_skill = 0;
            }
            for sec in SkillSector::ALL {
                let sc = sector_color(sec);
                if tactical_button(ui, sec.short_name(), sc, Vec2::new(76.0 * ui_s, 26.0 * ui_s), true, None, None).clicked() {
                    let a = sec.angle_deg().to_radians();
                    let target_z = 1.82_f32;
                    let s = base_fit * target_z;
                    *state.tree_zoom = target_z;
                    *state.tree_pan = Vec2::new(-330.0 * s * a.cos(), -330.0 * s * a.sin());
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new("Перетаскивание: обзор · Колёсико: зум")
                        .size(10.0 * ui_s)
                        .color(TEXT_SECONDARY),
                );
            });
        });
    });

    // UNIFIED RIGHT INSPECTOR PANEL (Constellation Star OR Epoch Lab Branch)
    let is_branch_focus = *state.tab != 0;
    let b = *state.selected_branch;
    let sel_idx = (*state.selected_skill).min(graph.nodes.len() - 1);
    let node = &graph.nodes[sel_idx];
    let accent = if is_branch_focus {
        branch_accent(b)
    } else if node.tier == SkillNodeTier::Core {
        gold
    } else {
        sector_color(node.sector)
    };

    draw_chamfer_panel(
        ui.painter(),
        insp_r,
        12.0 * ui_s,
        Color32::from_rgba_unmultiplied(9, 18, 32, 248),
        accent,
        true,
    );

    let insp_in = insp_r.shrink(14.0 * ui_s);
    ui.allocate_ui_at_rect(insp_in, |ui| {
        let cw = insp_in.width();
        ui.vertical(|ui| {
            // Compact unified switcher between selected Constellation Star and selected Epoch Lab Branch
            let sw_w = (cw - 6.0 * ui_s) * 0.5;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0 * ui_s;
                if tactical_button(
                    ui,
                    "★ Созвездие",
                    if !is_branch_focus { gold } else { cyan },
                    Vec2::new(sw_w, 26.0 * ui_s),
                    true,
                    None,
                    None,
                )
                .clicked()
                {
                    *state.tab = 0;
                }
                if tactical_button(
                    ui,
                    "⚙ Лаборатория",
                    if is_branch_focus { branch_accent(b) } else { cyan },
                    Vec2::new(sw_w, 26.0 * ui_s),
                    true,
                    None,
                    None,
                )
                .clicked()
                {
                    *state.tab = 1;
                }
            });
            ui.add_space(8.0 * ui_s);

            if is_branch_focus {
                let cur_lv = me.branch_level(b);
                let prereqs_met = b.prereqs().iter().all(|&req| me.branch_level(req) >= 1);
                let active_here = me.active_tech.as_ref().filter(|a| a.branch == b);

                ui.horizontal(|ui| {
                    ui_vec_icon(ui, 24.0 * ui_s, branch_icon(b), accent);
                    ui.add_space(4.0 * ui_s);
                    ui.vertical(|ui| {
                        ui.label(RichText::new(b.category_name()).size(10.8 * ui_s).strong().color(accent));
                        ui.label(RichText::new(b.epoch_title(snap.theme)).size(15.5 * ui_s).strong().color(Color32::WHITE));
                    });
                });
                ui.add_space(4.0 * ui_s);
                ui.label(
                    RichText::new(format!("Уровень ветви: {} / {}  ·  {}", cur_lv, TechBranch::MAX_LEVEL, snap.theme.epoch_label()))
                        .size(11.0 * ui_s)
                        .color(if cur_lv >= 3 { green } else { cyan }),
                );
                ui.add_space(6.0 * ui_s);
                ui.add(
                    egui::Label::new(
                        RichText::new(b.epoch_desc(snap.theme))
                            .size(11.2 * ui_s)
                            .color(Color32::from_rgb(198, 218, 240)),
                    )
                    .wrap(true),
                );

                if !b.prereqs().is_empty() {
                    ui.add_space(6.0 * ui_s);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("Требуется:").size(10.6 * ui_s).color(TEXT_SECONDARY));
                        for &req in b.prereqs() {
                            let ok = me.branch_level(req) >= 1;
                            let col = if ok { green } else { ACCENT_RED };
                            if ui
                                .add(
                                    egui::Button::new(RichText::new(format!("{} (Ур.1)", req.category_name())).size(10.0 * ui_s).color(col))
                                        .fill(Color32::from_rgb(14, 28, 46))
                                        .stroke(Stroke::new(1.0_f32, col)),
                                )
                                .clicked()
                            {
                                *state.selected_branch = req;
                            }
                        }
                    });
                }

                if let Some(unlock_line) = b.unlocks_note() {
                    ui.add_space(6.0 * ui_s);
                    let (ur, _) = ui.allocate_exact_size(Vec2::new(cw, 26.0 * ui_s), egui::Sense::hover());
                    draw_chamfer_panel(ui.painter(), ur, 6.0 * ui_s, Color32::from_rgba_unmultiplied(16, 40, 62, 220), cyan, false);
                    ui.painter().text(ur.center(), Align2::CENTER_CENTER, unlock_line, FontId::proportional(10.8 * ui_s), Color32::WHITE);
                }

                ui.add_space(8.0 * ui_s);
                let show_lv = if cur_lv < TechBranch::MAX_LEVEL { cur_lv + 1 } else { TechBranch::MAX_LEVEL };
                ui.label(
                    RichText::new(if cur_lv >= TechBranch::MAX_LEVEL {
                        "Эффекты ветви (Ур. 3):"
                    } else {
                        "Эффекты следующего уровня:"
                    })
                    .size(11.5 * ui_s)
                    .strong()
                    .color(Color32::WHITE),
                );
                ui.add_space(3.0 * ui_s);
                for line in b.effect_lines(show_lv) {
                    ui.horizontal(|ui| {
                        ui_vec_icon(ui, 12.5 * ui_s, UiIcon::Bolt, green);
                        ui.add(
                            egui::Label::new(
                                RichText::new(line)
                                    .size(10.8 * ui_s)
                                    .color(Color32::from_rgb(186, 246, 206)),
                            )
                            .wrap(true),
                        );
                    });
                }

                ui.add_space(10.0 * ui_s);
                if let Some(act) = active_here {
                    let frac = (1.0 - act.remaining_sec / act.total_sec.max(0.1)).clamp(0.0, 1.0);
                    ui.label(
                        RichText::new(format!(
                            "Изучается Ур.{} · осталось {:.1} / {:.1} с",
                            act.target_level,
                            act.remaining_sec.max(0.0),
                            act.total_sec
                        ))
                        .size(12.0 * ui_s)
                        .strong()
                        .color(cyan),
                    );
                    ui.add_space(4.0 * ui_s);
                    let (pb, _) = ui.allocate_exact_size(Vec2::new(cw, 22.0 * ui_s), egui::Sense::hover());
                    draw_chamfer_panel(ui.painter(), pb, 6.0 * ui_s, Color32::from_rgb(14, 28, 44), cyan, false);
                    ui.painter().rect_filled(
                        Rect::from_min_size(pb.min + Vec2::splat(3.0), Vec2::new((pb.width() - 6.0) * frac, pb.height() - 6.0)),
                        3.0,
                        cyan,
                    );
                } else if cur_lv >= TechBranch::MAX_LEVEL {
                    let (done_r, _) = ui.allocate_exact_size(Vec2::new(cw, 38.0 * ui_s), egui::Sense::hover());
                    draw_chamfer_panel(ui.painter(), done_r, 8.0 * ui_s, Color32::from_rgba_unmultiplied(16, 52, 42, 225), green, false);
                    ui.painter().text(done_r.center(), Align2::CENTER_CENTER, "МАКС. УРОВЕНЬ ВЕТВИ (3/3)", font_bold(12.2 * ui_s), green);
                } else if let (Some(cost), Some(eff_dur)) = (
                    me.effective_branch_cost(b, snap.mode),
                    me.effective_branch_duration(b),
                ) {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Инкрем. цена / время:").size(11.4 * ui_s).color(TEXT_SECONDARY));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(
                                RichText::new(format!("{} зол. · {:.0} с", format_gold_i64(cost as i64), eff_dur))
                                    .size(13.2 * ui_s)
                                    .strong()
                                    .color(gold),
                            );
                            ui_vec_icon(ui, 14.5 * ui_s, UiIcon::Coin, gold);
                        });
                    });
                    ui.add_space(6.0 * ui_s);
                    let busy = me.active_tech.is_some();
                    let can_buy = prereqs_met && !busy && me.gold >= cost as i64 && allow_action;
                    let btn_lbl = if !allow_action {
                        "Игра на паузе".to_string()
                    } else if busy {
                        "Лаборатория занята...".to_string()
                    } else if !prereqs_met {
                        "Сначала изучите требования".to_string()
                    } else if me.gold < cost as i64 {
                        format!("Нужно ещё {} зол.", format_gold_i64(cost as i64 - me.gold))
                    } else {
                        format!("Начать изучение Ур.{} ({:.0} с)", cur_lv + 1, eff_dur)
                    };
                    if tactical_button(
                        ui,
                        &btn_lbl,
                        if can_buy { ACCENT_GREEN } else { ACCENT_GOLD },
                        Vec2::new(cw, 40.0 * ui_s),
                        can_buy,
                        Some(UiIcon::Tech),
                        None,
                    )
                    .clicked()
                    {
                        pending_actions.push(PlayerAction::StartTechBranch(b));
                    }
                }
            } else {
                let is_on = me.has_skill_node(sel_idx);
                let can_unlock = me.can_unlock_skill_node(sel_idx);

                ui.horizontal(|ui| {
                    ui_vec_icon(ui, 24.0 * ui_s, skill_icon(node), accent);
                    ui.add_space(4.0 * ui_s);
                    ui.vertical(|ui| {
                        ui.label(RichText::new(format!("{} · {}", node.sector.name(), node.tier.label())).size(10.8 * ui_s).strong().color(accent));
                        ui.label(RichText::new(node.name).size(15.5 * ui_s).strong().color(Color32::WHITE));
                    });
                });
                ui.add_space(6.0 * ui_s);
                ui.add(
                    egui::Label::new(
                        RichText::new(node.desc)
                            .size(11.2 * ui_s)
                            .color(Color32::from_rgb(196, 216, 238)),
                    )
                    .wrap(true),
                );
                ui.add_space(6.0 * ui_s);
                ui.label(RichText::new("Эффекты узла:").size(11.5 * ui_s).strong().color(Color32::WHITE));
                ui.add_space(3.0 * ui_s);
                for &(m, val) in &node.mods {
                    ui.horizontal(|ui| {
                        ui_vec_icon(ui, 12.5 * ui_s, UiIcon::Bolt, green);
                        ui.add(
                            egui::Label::new(
                                RichText::new(m.format_line(val))
                                    .size(11.0 * ui_s)
                                    .color(Color32::from_rgb(186, 246, 206)),
                            )
                            .wrap(true),
                        );
                    });
                }

                ui.add_space(8.0 * ui_s);
                if is_on {
                    let (done_r, _) = ui.allocate_exact_size(Vec2::new(cw, 36.0 * ui_s), egui::Sense::hover());
                    draw_chamfer_panel(ui.painter(), done_r, 8.0 * ui_s, Color32::from_rgba_unmultiplied(16, 52, 42, 225), green, false);
                    ui.painter().text(done_r.center(), Align2::CENTER_CENTER, "✓ УЗЕЛ ИЗУЧЕН", font_bold(12.2 * ui_s), green);
                } else {
                    let cost = if sb_free { 0 } else { me.skill_node_cost(sel_idx, snap.mode).unwrap_or(0) };
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Стоимость узла:").size(11.5 * ui_s).color(TEXT_SECONDARY));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(RichText::new(format!("{} зол.", format_gold_i64(cost))).size(13.5 * ui_s).strong().color(gold));
                            ui_vec_icon(ui, 14.5 * ui_s, UiIcon::Coin, gold);
                        });
                    });
                    ui.add_space(6.0 * ui_s);

                    if can_unlock {
                        let can_buy = allow_action && me.gold >= cost;
                        let lbl = if !allow_action {
                            "Игра на паузе".to_string()
                        } else if me.gold < cost {
                            format!("Нужно ещё {} зол.", format_gold_i64(cost - me.gold))
                        } else {
                            format!("Изучить ({} зол.)", format_gold_i64(cost))
                        };
                        if tactical_button(ui, &lbl, if can_buy { ACCENT_GREEN } else { ACCENT_GOLD }, Vec2::new(cw, 38.0 * ui_s), can_buy, Some(UiIcon::Crown), None).clicked() {
                            pending_actions.push(PlayerAction::UnlockSkillNode(sel_idx as u16));
                        }
                    } else {
                        let path = shortest_path_to_node(&me.constellation_unlocked, sel_idx);
                        if path.len() >= 2 {
                            let next_step = path[1] as usize;
                            let step_node = &graph.nodes[next_step];
                            let step_cost = if sb_free { 0 } else { me.skill_node_cost(next_step, snap.mode).unwrap_or(0) };
                            let total_path_cost: i64 = path[1..]
                                .iter()
                                .map(|&nid| if sb_free { 0 } else { me.skill_node_cost(nid as usize, snap.mode).unwrap_or(0) })
                                .sum();
                            ui.label(
                                RichText::new(format!(
                                    "Путь до цели: {} шагов · от {} зол.",
                                    path.len() - 1,
                                    format_gold_i64(total_path_cost)
                                ))
                                .size(10.6 * ui_s)
                                .color(cyan),
                            );
                            ui.add_space(4.0 * ui_s);
                            let can_step = allow_action && me.gold >= step_cost;
                            let lbl = if !allow_action {
                                "Игра на паузе".to_string()
                            } else if me.gold < step_cost {
                                format!("Шаг «{}» ({} зол.)", step_node.name, format_gold_i64(step_cost))
                            } else {
                                format!("Изучить шаг: {} ({} зол.)", step_node.name, format_gold_i64(step_cost))
                            };
                            if tactical_button(ui, &lbl, if can_step { cyan } else { ACCENT_GOLD }, Vec2::new(cw, 36.0 * ui_s), can_step, Some(UiIcon::Tech), None).clicked() {
                                pending_actions.push(PlayerAction::UnlockSkillNode(next_step as u16));
                            }
                        }
                    }
                }
            }

            ui.add_space(10.0 * ui_s);
            ui.separator();
            ui.add_space(5.0 * ui_s);
            ui.label(
                RichText::new(format!("Суммарные бонусы созвездия ({}/{}):", me.unlocked_skill_count(), NUM_SKILL_NODES))
                    .size(11.2 * ui_s)
                    .strong()
                    .color(gold),
            );
            ui.add_space(4.0 * ui_s);
            let sum_lines = me.skill_summary().active_highlight_lines();
            egui::ScrollArea::vertical()
                .id_source("constellation_summary_scroll")
                .max_height((insp_in.bottom() - ui.cursor().top() - 4.0).max(76.0))
                .show(ui, |ui| {
                    for (k, v) in sum_lines {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(k).size(10.4 * ui_s).color(TEXT_SECONDARY));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(RichText::new(v).size(10.6 * ui_s).strong().color(green));
                            });
                        });
                    }
                });
        });
    });
}

fn draw_lab_branches_sidebar(
    ui: &mut egui::Ui,
    input: &ResearchModalInput<'_>,
    state: &mut ResearchModalState<'_>,
    lab_r: Rect,
    ui_s: f32,
    pending_actions: &mut Vec<PlayerAction>,
) {
    let snap = input.snap;
    let me = &snap.players[input.local_player.index()];
    let cyan = ACCENT_CYAN;
    let green = Color32::from_rgb(74, 222, 128);
    let gold = ACCENT_GOLD;
    let locked_col = Color32::from_rgb(104, 122, 144);
    let allow_action = !input.is_paused || snap.mode == GameMode::Sandbox;

    let inner = lab_r.shrink2(Vec2::new(8.0 * ui_s, 8.0 * ui_s));
    let hdr_h = 28.0 * ui_s;
    let hdr_r = Rect::from_min_size(inner.min, Vec2::new(inner.width(), hdr_h));
    ui.painter().rect_filled(hdr_r, 6.0 * ui_s, Color32::from_rgb(14, 28, 48));
    ui.painter().text(
        Pos2::new(hdr_r.left() + 8.0 * ui_s, hdr_r.center().y),
        Align2::LEFT_CENTER,
        "ЛАБОРАТОРИЯ ЭПОХИ",
        font_bold(11.2 * ui_s),
        cyan,
    );
    ui.painter().text(
        Pos2::new(hdr_r.right() - 8.0 * ui_s, hdr_r.center().y),
        Align2::RIGHT_CENTER,
        format!("{}/30", me.total_branch_levels()),
        font_bold(11.2 * ui_s),
        gold,
    );

    let list_r = Rect::from_min_max(
        Pos2::new(inner.left(), hdr_r.bottom() + 6.0 * ui_s),
        inner.max,
    );
    let gap_y = 4.0 * ui_s;
    let card_h = ((list_r.height() - gap_y * 9.0) / 10.0).max(50.0 * ui_s);

    ui.allocate_ui_at_rect(list_r, |ui| {
        egui::ScrollArea::vertical()
            .id_source("lab_branches_scroll")
            .max_height(list_r.height())
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = gap_y;
                for branch in TechBranch::ALL {
                    let (card, _) = ui.allocate_exact_size(
                        Vec2::new(list_r.width() - 4.0 * ui_s, card_h),
                        egui::Sense::hover(),
                    );
                    let resp = ui.interact(card, egui::Id::new(("lab_side_card", branch)), egui::Sense::click());
                    let cur_lv = me.branch_level(branch);
                    let active_here = me.active_tech.as_ref().filter(|a| a.branch == branch);
                    let can_start = me.can_start_branch(branch);
                    let prereqs_met = branch.prereqs().iter().all(|&req| me.branch_level(req) >= 1);
                    let is_selected = *state.tab != 0 && *state.selected_branch == branch;
                    let accent = branch_accent(branch);

                    let border_col = if active_here.is_some() {
                        cyan
                    } else if cur_lv >= TechBranch::MAX_LEVEL {
                        green
                    } else if cur_lv > 0 {
                        accent
                    } else if can_start {
                        cyan
                    } else if prereqs_met {
                        accent.gamma_multiply(0.75)
                    } else {
                        locked_col
                    };
                    let fill_col = if is_selected {
                        Color32::from_rgba_unmultiplied(18, 46, 74, 246)
                    } else if active_here.is_some() {
                        Color32::from_rgba_unmultiplied(12, 44, 68, 244)
                    } else if cur_lv >= TechBranch::MAX_LEVEL {
                        Color32::from_rgba_unmultiplied(14, 42, 34, 236)
                    } else if prereqs_met {
                        Color32::from_rgba_unmultiplied(12, 26, 44, 236)
                    } else {
                        Color32::from_rgba_unmultiplied(13, 18, 30, 224)
                    };
                    let draw_border = if is_selected || resp.hovered() { Color32::WHITE } else { border_col };
                    draw_chamfer_panel(
                        ui.painter(),
                        card,
                        7.0 * ui_s,
                        fill_col,
                        draw_border,
                        is_selected || active_here.is_some() || can_start,
                    );

                    // Left icon dot + Epoch title + Tier/Unlock badge
                    let ic_c = Pos2::new(card.left() + 18.0 * ui_s, card.center().y);
                    ui.painter().circle_filled(ic_c, 12.0 * ui_s, Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 28));
                    draw_icon(ui.painter(), ic_c, 14.0 * ui_s, branch_icon(branch), accent);

                    let title_x = card.left() + 36.0 * ui_s;
                    ui.painter().with_clip_rect(card.shrink2(Vec2::new(4.0, 0.0))).text(
                        Pos2::new(title_x, card.top() + 14.0 * ui_s),
                        Align2::LEFT_CENTER,
                        branch.epoch_title(snap.theme),
                        font_bold(11.0 * ui_s),
                        Color32::WHITE,
                    );

                    // Level badge on top-right
                    let tag = match branch {
                        TechBranch::Defense => "[2]·",
                        TechBranch::Energy => "[3/4]·",
                        TechBranch::Artillery => "[5]·",
                        TechBranch::Robotics => "[6]·",
                        TechBranch::Special => "300K·",
                        _ => "",
                    };
                    ui.painter().text(
                        Pos2::new(card.right() - 8.0 * ui_s, card.top() + 14.0 * ui_s),
                        Align2::RIGHT_CENTER,
                        format!("{tag}{cur_lv}/3"),
                        font_bold(10.0 * ui_s),
                        if cur_lv >= 3 { green } else if prereqs_met { accent } else { locked_col },
                    );

                    // Bottom line inside card: live progress OR incremental cost & timer
                    if let Some(act) = active_here {
                        let frac = (1.0 - act.remaining_sec / act.total_sec.max(0.1)).clamp(0.0, 1.0);
                        let pb = Rect::from_min_size(
                            Pos2::new(title_x, card.bottom() - 17.0 * ui_s),
                            Vec2::new(card.right() - title_x - 8.0 * ui_s, 11.0 * ui_s),
                        );
                        ui.painter().rect_filled(pb, 3.0, Color32::from_rgb(12, 24, 40));
                        ui.painter().rect_filled(
                            Rect::from_min_size(pb.min, Vec2::new(pb.width() * frac, pb.height())),
                            3.0,
                            Color32::from_rgba_unmultiplied(56, 206, 255, 175),
                        );
                        ui.painter().text(
                            pb.center(),
                            Align2::CENTER_CENTER,
                            format!("{:.0} с", act.remaining_sec.max(0.0)),
                            font_bold(9.0 * ui_s),
                            Color32::WHITE,
                        );
                    } else if cur_lv >= TechBranch::MAX_LEVEL {
                        ui.painter().text(
                            Pos2::new(title_x, card.bottom() - 13.0 * ui_s),
                            Align2::LEFT_CENTER,
                            "Максимум (3/3)",
                            FontId::proportional(9.8 * ui_s),
                            green,
                        );
                    } else if let (Some(cost), Some(eff_dur)) = (
                        me.effective_branch_cost(branch, snap.mode),
                        me.effective_branch_duration(branch),
                    ) {
                        let aff = me.gold >= cost as i64 && prereqs_met;
                        ui.painter().text(
                            Pos2::new(title_x, card.bottom() - 13.0 * ui_s),
                            Align2::LEFT_CENTER,
                            format!("{} зол.", format_gold_i64(cost as i64)),
                            font_bold(10.2 * ui_s),
                            if aff { gold } else { TEXT_SECONDARY },
                        );
                        ui.painter().text(
                            Pos2::new(card.right() - 8.0 * ui_s, card.bottom() - 13.0 * ui_s),
                            Align2::RIGHT_CENTER,
                            format!("{:.0} с", eff_dur),
                            FontId::proportional(10.0 * ui_s),
                            if prereqs_met { cyan } else { locked_col },
                        );
                    }

                    let tip = format!(
                        "{} ({})\n{}\nКлик — открыть в инспекторе · 2×клик — начать исследование",
                        branch.epoch_title(snap.theme),
                        branch.category_name(),
                        branch.epoch_desc(snap.theme),
                    );
                    let resp = resp.on_hover_text(tip);
                    if resp.double_clicked() && allow_action && can_start && me.active_tech.is_none() {
                        *state.selected_branch = branch;
                        *state.tab = 1;
                        pending_actions.push(PlayerAction::StartTechBranch(branch));
                    } else if resp.clicked() {
                        *state.selected_branch = branch;
                        *state.tab = 1;
                    }
                }
            });
    });
}
