use eframe::egui::{self, Align, Align2, Color32, FontId, Layout, Pos2, Rect, RichText, Stroke, Vec2};

use crate::assets::GameAssets;
use crate::model::{
    research_node_cost, tech_bonus_cost, GameMode, PlayerAction, PlayerId, SimSnapshot,
    TechBranch, TowerKind, RESEARCH_TREE,
};
use crate::ui_kit::{
    draw_chamfer_panel, draw_icon, font_bold, tactical_button, UiIcon, ACCENT_BLUE, ACCENT_CYAN,
    ACCENT_GOLD, ACCENT_GREEN, ACCENT_RED, BG_INSET, BG_PANEL, TEXT_SECONDARY,
};

pub struct ResearchModalState<'a> {
    pub show: &'a mut bool,
    pub tab: &'a mut u8,
    pub selected_branch: &'a mut TechBranch,
    pub selected_tier: &'a mut Option<u8>,
    pub tab_bonus: &'a mut bool,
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

    let screen = ctx.screen_rect();
    let ui_s = (screen.width() / 1600.0).clamp(0.82, 1.22);
    ctx.layer_painter(egui::LayerId::new(
        egui::Order::Middle,
        egui::Id::new("research_dim"),
    ))
    .rect_filled(screen, 0.0_f32, Color32::from_rgba_unmultiplied(5, 11, 20, 218));

    let cyan = ACCENT_CYAN;
    let green = Color32::from_rgb(74, 222, 128);
    let gold = ACCENT_GOLD;
    let locked_col = Color32::from_rgb(108, 126, 148);

    let modal_w = (1340.0 * ui_s).min(screen.width() - 28.0);
    let modal_h = (728.0 * ui_s).min(screen.height() - 28.0);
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
                Color32::from_rgba_unmultiplied(8, 18, 32, 248),
                cyan,
                true,
            );

            let inner = modal_rect.shrink(16.0 * ui_s);
            let hdr_h = 56.0 * ui_s;
            let footer_h = 66.0 * ui_s;
            let gap = 10.0 * ui_s;

            // 1. HEADER BAR (Player Mastery badge | Sub-Tabs | Active Study Timer + Gold + Close)
            let hdr_r = Rect::from_min_size(inner.min, Vec2::new(inner.width(), hdr_h));
            let prof_r = Rect::from_min_size(hdr_r.min, Vec2::new(236.0 * ui_s, hdr_h));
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
                FontId::proportional(13.5 * ui_s),
                Color32::WHITE,
            );
            ui.painter().text(
                Pos2::new(av_r.right() + 10.0 * ui_s, prof_r.top() + 36.0 * ui_s),
                Align2::LEFT_CENTER,
                format!("Наука: {}/30 · Тир {}/6", total_branch_lv, tier),
                FontId::proportional(11.0 * ui_s),
                cyan,
            );

            // Title + Tab switcher in center
            let tab_area_w = (hdr_r.width() - 236.0 * ui_s - 278.0 * ui_s - 20.0 * ui_s).max(320.0 * ui_s);
            let tab_area = Rect::from_min_size(
                Pos2::new(prof_r.right() + 10.0 * ui_s, hdr_r.top()),
                Vec2::new(tab_area_w, hdr_h),
            );
            let half_tab_w = (tab_area.width() - 10.0 * ui_s) * 0.5;
            for (idx, (label, icon)) in [
                ("Ветви технологий (10)", UiIcon::Tech),
                ("Башни и модули урона (1–6)", UiIcon::Bolt),
            ]
            .into_iter()
            .enumerate()
            {
                let tr = Rect::from_min_size(
                    Pos2::new(tab_area.left() + idx as f32 * (half_tab_w + 10.0 * ui_s), tab_area.top() + 6.0 * ui_s),
                    Vec2::new(half_tab_w, hdr_h - 12.0 * ui_s),
                );
                let active_tab = *state.tab == idx as u8;
                let resp = ui.interact(tr, egui::Id::new(("res_tab", idx)), egui::Sense::click());
                draw_chamfer_panel(
                    ui.painter(),
                    tr,
                    9.0 * ui_s,
                    if active_tab {
                        Color32::from_rgba_unmultiplied(18, 48, 76, 248)
                    } else {
                        BG_INSET
                    },
                    if active_tab {
                        cyan
                    } else if resp.hovered() {
                        Color32::WHITE
                    } else {
                        Color32::from_rgba_unmultiplied(63, 212, 255, 75)
                    },
                    active_tab,
                );
                draw_icon(
                    ui.painter(),
                    Pos2::new(tr.left() + 20.0 * ui_s, tr.center().y),
                    16.0 * ui_s,
                    icon,
                    if active_tab { cyan } else { TEXT_SECONDARY },
                );
                ui.painter().text(
                    Pos2::new(tr.center().x + 10.0 * ui_s, tr.center().y),
                    Align2::CENTER_CENTER,
                    label,
                    font_bold(13.5 * ui_s),
                    if active_tab { Color32::WHITE } else { TEXT_SECONDARY },
                );
                if resp.clicked() {
                    *state.tab = idx as u8;
                }
            }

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
                Pos2::new(close_r.left() - 222.0 * ui_s, hdr_r.top() + 5.0 * ui_s),
                Vec2::new(212.0 * ui_s, hdr_h - 10.0 * ui_s),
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
                format!("{}", me.gold),
                font_bold(16.0 * ui_s),
                gold,
            );
            let eff_inc = ((me.income as f32) * me.passive_income_mult()).round() as i32;
            ui.painter().text(
                Pos2::new(gold_r.left() + 38.0 * ui_s, gold_r.top() + 33.0 * ui_s),
                Align2::LEFT_CENTER,
                format!("+{} / 6 с  ·  {}", eff_inc, snap.theme.epoch_label()),
                FontId::proportional(10.0 * ui_s),
                TEXT_SECONDARY,
            );

            // 2. MAIN WORKSPACE: Left Tree DAG Canvas + Right Inspector
            let body_r = Rect::from_min_max(
                Pos2::new(inner.left(), hdr_r.bottom() + gap),
                Pos2::new(inner.right(), inner.bottom() - footer_h - gap),
            );
            let insp_w = (362.0 * ui_s).min(body_r.width() * 0.30);
            let tree_r = Rect::from_min_max(body_r.min, Pos2::new(body_r.right() - insp_w - gap, body_r.bottom()));
            let insp_r = Rect::from_min_max(Pos2::new(tree_r.right() + gap, body_r.top()), body_r.max);

            draw_chamfer_panel(
                ui.painter(),
                tree_r,
                12.0 * ui_s,
                Color32::from_rgba_unmultiplied(7, 15, 28, 238),
                Color32::from_rgba_unmultiplied(63, 212, 255, 110),
                false,
            );

            // Blueprint Grid lines
            let grid_step = 26.0 * ui_s;
            let grid_col = Color32::from_rgba_unmultiplied(56, 189, 248, 13);
            let mut gx = tree_r.left() + grid_step;
            while gx < tree_r.right() - 6.0 {
                ui.painter().line_segment(
                    [Pos2::new(gx, tree_r.top() + 6.0), Pos2::new(gx, tree_r.bottom() - 6.0)],
                    Stroke::new(1.0_f32, grid_col),
                );
                gx += grid_step;
            }
            let mut gy = tree_r.top() + grid_step;
            while gy < tree_r.bottom() - 6.0 {
                ui.painter().line_segment(
                    [Pos2::new(tree_r.left() + 6.0, gy), Pos2::new(tree_r.right() - 6.0, gy)],
                    Stroke::new(1.0_f32, grid_col),
                );
                gy += grid_step;
            }

            if *state.tab == 0 {
                draw_10_branch_tab(
                    ui,
                    &input,
                    &mut state,
                    tree_r,
                    insp_r,
                    ui_s,
                    pending_actions,
                );
            } else {
                draw_legacy_tier_tab(
                    ui,
                    &input,
                    &mut state,
                    tree_r,
                    insp_r,
                    ui_s,
                    pending_actions,
                );
            }

            // 3. BOTTOM FOOTER BAR
            let foot_r = Rect::from_min_size(
                Pos2::new(inner.left(), inner.bottom() - footer_h),
                Vec2::new(inner.width(), footer_h),
            );
            let close_btn_w = 176.0 * ui_s;
            let info_w = (foot_r.width() * 0.36).clamp(280.0 * ui_s, 450.0 * ui_s);
            let prog_w = foot_r.width() - info_w - close_btn_w - 26.0 * ui_s;

            let info_r = Rect::from_min_size(foot_r.min, Vec2::new(info_w, footer_h));
            draw_chamfer_panel(
                ui.painter(),
                info_r,
                10.0 * ui_s,
                Color32::from_rgb(11, 24, 40),
                Color32::from_rgba_unmultiplied(63, 212, 255, 110),
                false,
            );
            if let Some(active) = &me.active_tech {
                let frac = (1.0 - active.remaining_sec / active.total_sec.max(0.1)).clamp(0.0, 1.0);
                draw_icon(
                    ui.painter(),
                    Pos2::new(info_r.left() + 24.0 * ui_s, info_r.center().y),
                    20.0 * ui_s,
                    UiIcon::Tech,
                    cyan,
                );
                ui.painter().text(
                    Pos2::new(info_r.left() + 44.0 * ui_s, info_r.top() + 19.0 * ui_s),
                    Align2::LEFT_CENTER,
                    format!(
                        "Изучается: {} Ур.{} ({:.1} с)",
                        active.branch.epoch_title(snap.theme),
                        active.target_level,
                        active.remaining_sec.max(0.0)
                    ),
                    font_bold(12.2 * ui_s),
                    cyan,
                );
                let pb = Rect::from_min_size(
                    Pos2::new(info_r.left() + 44.0 * ui_s, info_r.bottom() - 22.0 * ui_s),
                    Vec2::new(info_r.width() - 62.0 * ui_s, 8.0 * ui_s),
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
                    Pos2::new(info_r.left() + 24.0 * ui_s, info_r.center().y),
                    20.0 * ui_s,
                    UiIcon::Help,
                    cyan,
                );
                let info_txt_r = Rect::from_min_max(
                    Pos2::new(info_r.left() + 44.0 * ui_s, info_r.top() + 9.0 * ui_s),
                    Pos2::new(info_r.right() - 12.0 * ui_s, info_r.bottom() - 8.0 * ui_s),
                );
                ui.allocate_ui_at_rect(info_txt_r, |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0 * ui_s;
                    ui.label(
                        RichText::new("Глобальные технологии эпохи")
                            .size(12.5 * ui_s)
                            .strong()
                            .color(Color32::WHITE),
                    );
                    ui.add(
                        egui::Label::new(
                            RichText::new("Выберите любую из 10 веток и запустите изучение с таймером. Автономные дроны, авиация и бонусы работают в реальном времени.")
                                .size(10.2 * ui_s)
                                .color(Color32::from_rgb(168, 196, 224)),
                        )
                        .wrap(true),
                    );
                });
            }

            let prog_r = Rect::from_min_size(
                Pos2::new(info_r.right() + 13.0 * ui_s, foot_r.top()),
                Vec2::new(prog_w, footer_h),
            );
            draw_chamfer_panel(
                ui.painter(),
                prog_r,
                10.0 * ui_s,
                Color32::from_rgb(11, 24, 40),
                Color32::from_rgba_unmultiplied(63, 212, 255, 110),
                false,
            );
            ui.painter().text(
                Pos2::new(prog_r.left() + 16.0 * ui_s, prog_r.top() + 16.0 * ui_s),
                Align2::LEFT_CENTER,
                "Освоение 10 технологических ветвей",
                FontId::proportional(12.0 * ui_s),
                Color32::WHITE,
            );
            ui.painter().text(
                Pos2::new(prog_r.right() - 16.0 * ui_s, prog_r.top() + 16.0 * ui_s),
                Align2::RIGHT_CENTER,
                format!("{} / 30 ур.", total_branch_lv),
                font_bold(13.0 * ui_s),
                cyan,
            );
            let pip_gap = 6.0 * ui_s;
            let pip_total_w = prog_r.width() - 32.0 * ui_s;
            let pip_w = (pip_total_w - pip_gap * 9.0) / 10.0;
            for (idx, b) in TechBranch::ALL.into_iter().enumerate() {
                let lv = me.branch_level(b);
                let px = prog_r.left() + 16.0 * ui_s + idx as f32 * (pip_w + pip_gap);
                let pr = Rect::from_min_size(Pos2::new(px, prog_r.top() + 34.0 * ui_s), Vec2::new(pip_w, 20.0 * ui_s));
                let active_here = me.active_tech.as_ref().is_some_and(|a| a.branch == b);
                let col = if active_here {
                    cyan
                } else if lv >= 3 {
                    green
                } else if lv > 0 {
                    branch_accent(b)
                } else {
                    locked_col
                };
                ui.painter().rect_filled(pr, 4.0, Color32::from_rgb(16, 30, 48));
                if lv > 0 {
                    ui.painter().rect_filled(
                        Rect::from_min_size(pr.min, Vec2::new(pr.width() * (lv as f32 / 3.0), pr.height())),
                        4.0,
                        Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 150),
                    );
                }
                ui.painter().rect_stroke(pr, 4.0, Stroke::new(1.1_f32, col));
                ui.painter().text(
                    pr.center(),
                    Align2::CENTER_CENTER,
                    format!("{}/3", lv),
                    FontId::proportional(10.0 * ui_s),
                    Color32::WHITE,
                );
            }

            let close_r = Rect::from_min_size(
                Pos2::new(foot_r.right() - close_btn_w, foot_r.top() + 8.0 * ui_s),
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

fn draw_10_branch_tab(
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
    let cyan = ACCENT_CYAN;
    let green = Color32::from_rgb(74, 222, 128);
    let gold = ACCENT_GOLD;
    let locked_col = Color32::from_rgb(104, 122, 144);

    // 4-Column balanced DAG inside tree_r
    let pad_x = 18.0 * ui_s;
    let top_bar_h = 34.0 * ui_s;
    let canvas = Rect::from_min_max(
        Pos2::new(tree_r.left() + pad_x, tree_r.top() + 10.0 * ui_s),
        Pos2::new(tree_r.right() - pad_x, tree_r.bottom() - 12.0 * ui_s),
    );
    let col_gap = 26.0 * ui_s;
    let card_w = ((canvas.width() - col_gap * 3.0) / 4.0).clamp(155.0 * ui_s, 228.0 * ui_s);
    let rows_area_h = (canvas.height() - top_bar_h - 6.0 * ui_s).max(320.0 * ui_s);
    let row_gap = 18.0 * ui_s;
    let card_h = ((rows_area_h - row_gap * 2.0) / 3.0).clamp(108.0 * ui_s, 148.0 * ui_s);

    // Column headers
    for (col_idx, col_lbl) in [
        "I · БАЗА",
        "II · СПЕЦИАЛИЗАЦИЯ",
        "III · АВТОНОМИЯ",
        "IV · ВЕРШИНА",
    ]
    .into_iter()
    .enumerate()
    {
        let x0 = canvas.left() + col_idx as f32 * (card_w + col_gap);
        let hr = Rect::from_min_size(Pos2::new(x0, canvas.top()), Vec2::new(card_w, 24.0 * ui_s));
        ui.painter().rect_filled(hr, 4.0, Color32::from_rgba_unmultiplied(16, 36, 60, 210));
        ui.painter().rect_stroke(hr, 4.0, Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(56, 189, 248, 80)));
        ui.painter().text(
            hr.center(),
            Align2::CENTER_CENTER,
            col_lbl,
            FontId::proportional(10.5 * ui_s),
            if col_idx == 3 { gold } else { cyan },
        );
    }

    let mut card_rects = [Rect::NOTHING; 10];
    for branch in TechBranch::ALL {
        let (c, r) = branch.grid_pos();
        let x = canvas.left() + c as f32 * (card_w + col_gap);
        let y = canvas.top() + top_bar_h + r as f32 * (card_h + row_gap);
        card_rects[branch.index()] = Rect::from_min_size(Pos2::new(x, y), Vec2::new(card_w, card_h));
    }

    // Orthogonal Bezier-stepped connectors behind cards
    for branch in TechBranch::ALL {
        let dst = card_rects[branch.index()];
        for &req in branch.prereqs() {
            let src = card_rects[req.index()];
            let p_start = Pos2::new(src.right(), src.center().y);
            let p_end = Pos2::new(dst.left(), dst.center().y);
            let mid_x = (p_start.x + p_end.x) * 0.5;
            let pts = [p_start, Pos2::new(mid_x, p_start.y), Pos2::new(mid_x, p_end.y), p_end];

            let req_met = me.branch_level(req) >= 1;
            let dst_started = me.branch_level(branch) >= 1;
            let line_col = if req_met && dst_started {
                Color32::from_rgba_unmultiplied(74, 222, 128, 220)
            } else if req_met {
                Color32::from_rgba_unmultiplied(63, 212, 255, 200)
            } else {
                Color32::from_rgba_unmultiplied(84, 102, 126, 95)
            };
            ui.painter().add(egui::Shape::line(
                pts.to_vec(),
                Stroke::new(4.2 * ui_s, Color32::from_rgba_unmultiplied(line_col.r(), line_col.g(), line_col.b(), 38)),
            ));
            ui.painter().add(egui::Shape::line(pts.to_vec(), Stroke::new(2.0 * ui_s, line_col)));
            ui.painter().add(egui::Shape::convex_polygon(
                vec![
                    p_end,
                    p_end + Vec2::new(-6.0 * ui_s, -4.0 * ui_s),
                    p_end + Vec2::new(-6.0 * ui_s, 4.0 * ui_s),
                ],
                line_col,
                Stroke::NONE,
            ));
        }
    }

    // Draw the 10 Tech Branch Nodes
    for branch in TechBranch::ALL {
        let rect = card_rects[branch.index()];
        let cur_lv = me.branch_level(branch);
        let active_here = me.active_tech.as_ref().filter(|a| a.branch == branch);
        let can_start = me.can_start_branch(branch);
        let prereqs_met = branch.prereqs().iter().all(|&req| me.branch_level(req) >= 1);
        let is_selected = *state.selected_branch == branch;
        let is_capstone = branch == TechBranch::Special;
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
        } else if is_capstone {
            Color32::from_rgba_unmultiplied(40, 30, 12, 236)
        } else if prereqs_met {
            Color32::from_rgba_unmultiplied(12, 30, 50, 236)
        } else {
            Color32::from_rgba_unmultiplied(14, 20, 32, 224)
        };

        let resp = ui.interact(rect, egui::Id::new(("branch_node", branch)), egui::Sense::click());
        let pulse = if active_here.is_some() || can_start {
            0.84 + 0.16 * (input.ui_time * 4.5).sin()
        } else {
            1.0
        };
        let draw_border = if is_selected || resp.hovered() {
            Color32::WHITE
        } else {
            Color32::from_rgba_unmultiplied(border_col.r(), border_col.g(), border_col.b(), (245.0 * pulse) as u8)
        };

        draw_chamfer_panel(
            ui.painter(),
            rect,
            9.0 * ui_s,
            fill_col,
            draw_border,
            active_here.is_some() || cur_lv > 0 || can_start || is_selected,
        );

        // Top category tag + Level indicator
        ui.painter().text(
            Pos2::new(rect.left() + 10.0 * ui_s, rect.top() + 13.0 * ui_s),
            Align2::LEFT_CENTER,
            branch.category_name(),
            FontId::proportional(10.0 * ui_s),
            accent,
        );
        ui.painter().text(
            Pos2::new(rect.right() - 10.0 * ui_s, rect.top() + 13.0 * ui_s),
            Align2::RIGHT_CENTER,
            format!("{}/3", cur_lv),
            font_bold(10.5 * ui_s),
            if cur_lv >= 3 { green } else if cur_lv > 0 { Color32::WHITE } else { TEXT_SECONDARY },
        );

        // Epoch-specific title
        ui.painter().with_clip_rect(rect.shrink2(Vec2::new(8.0 * ui_s, 0.0))).text(
            Pos2::new(rect.left() + 10.0 * ui_s, rect.top() + 30.0 * ui_s),
            Align2::LEFT_CENTER,
            branch.epoch_title(snap.theme),
            font_bold(11.6 * ui_s),
            Color32::WHITE,
        );

        // Center icon + 3 level pips
        let ic_center = Pos2::new(rect.left() + 26.0 * ui_s, rect.center().y + 6.0 * ui_s);
        ui.painter().circle_filled(ic_center, 15.0 * ui_s, Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 26));
        ui.painter().circle_stroke(ic_center, 15.0 * ui_s, Stroke::new(1.1_f32, Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 145)));
        draw_icon(ui.painter(), ic_center, 17.0 * ui_s, branch_icon(branch), accent);

        // Tower unlock / key effect micro badge next to icon
        if let Some(badge) = match branch {
            TechBranch::Defense => Some("[2] + Ур.2"),
            TechBranch::Energy => Some("[3] и [4]"),
            TechBranch::Artillery => Some("[5] + Крит"),
            TechBranch::Robotics => Some("[6] + Дрон"),
            TechBranch::Aviation => Some("Авиаудар"),
            TechBranch::Special => Some("Форсаж + 1M"),
            _ => None,
        } {
            ui.painter().text(
                Pos2::new(ic_center.x + 22.0 * ui_s, ic_center.y - 6.0 * ui_s),
                Align2::LEFT_CENTER,
                badge,
                FontId::proportional(10.2 * ui_s),
                Color32::from_rgb(206, 230, 250),
            );
        }

        // Level Pips row I II III
        for lv_i in 0..3_u8 {
            let pw = 24.0 * ui_s;
            let px = ic_center.x + 22.0 * ui_s + lv_i as f32 * (pw + 4.0 * ui_s);
            let pr = Rect::from_min_size(Pos2::new(px, ic_center.y + 4.0 * ui_s), Vec2::new(pw, 7.0 * ui_s));
            let filled = cur_lv > lv_i;
            let active_pip = active_here.is_some_and(|a| a.target_level == lv_i + 1);
            ui.painter().rect_filled(
                pr,
                2.5,
                if filled {
                    green
                } else if active_pip {
                    cyan
                } else {
                    Color32::from_rgb(22, 34, 52)
                },
            );
        }

        // Bottom status strip / Active timer bar
        if let Some(act) = active_here {
            let frac = (1.0 - act.remaining_sec / act.total_sec.max(0.1)).clamp(0.0, 1.0);
            let bar_r = Rect::from_min_size(
                Pos2::new(rect.left() + 10.0 * ui_s, rect.bottom() - 22.0 * ui_s),
                Vec2::new(rect.width() - 20.0 * ui_s, 14.0 * ui_s),
            );
            ui.painter().rect_filled(bar_r, 4.0, Color32::from_rgb(12, 24, 40));
            ui.painter().rect_filled(
                Rect::from_min_size(bar_r.min, Vec2::new(bar_r.width() * frac, bar_r.height())),
                4.0,
                Color32::from_rgba_unmultiplied(56, 206, 255, 165),
            );
            ui.painter().text(
                bar_r.center(),
                Align2::CENTER_CENTER,
                format!("Идёт {:.1} с", act.remaining_sec.max(0.0)),
                font_bold(10.0 * ui_s),
                Color32::WHITE,
            );
        } else if cur_lv >= TechBranch::MAX_LEVEL {
            ui.painter().text(
                Pos2::new(rect.center().x, rect.bottom() - 14.0 * ui_s),
                Align2::CENTER_CENTER,
                "Изучено на максимум",
                FontId::proportional(10.5 * ui_s),
                green,
            );
        } else if let (Some(cost), Some(dur)) = (branch.cost_for_level(cur_lv, snap.mode), branch.duration_for_level(cur_lv)) {
            let eff_dur = dur / me.research_speed_mult();
            let aff = me.gold >= cost;
            ui.painter().text(
                Pos2::new(rect.left() + 10.0 * ui_s, rect.bottom() - 14.0 * ui_s),
                Align2::LEFT_CENTER,
                format!("{} зол.", cost),
                font_bold(11.0 * ui_s),
                if aff { gold } else { TEXT_SECONDARY },
            );
            ui.painter().text(
                Pos2::new(rect.right() - 10.0 * ui_s, rect.bottom() - 14.0 * ui_s),
                Align2::RIGHT_CENTER,
                format!("{:.1} с", eff_dur),
                FontId::proportional(10.5 * ui_s),
                if prereqs_met { cyan } else { locked_col },
            );
        }

        if resp.clicked() {
            *state.selected_branch = branch;
        }
    }

    // RIGHT INSPECTOR PANEL for the selected Branch
    let b = *state.selected_branch;
    let cur_lv = me.branch_level(b);
    let accent = branch_accent(b);
    let prereqs_met = b.prereqs().iter().all(|&req| me.branch_level(req) >= 1);
    let active_here = me.active_tech.as_ref().filter(|a| a.branch == b);

    draw_chamfer_panel(
        ui.painter(),
        insp_r,
        12.0 * ui_s,
        Color32::from_rgba_unmultiplied(10, 22, 38, 246),
        accent,
        true,
    );

    let insp_in = insp_r.shrink(16.0 * ui_s);
    ui.allocate_ui_at_rect(insp_in, |ui| {
        let cw = insp_in.width();
        ui.vertical(|ui| {
            // Header
            ui.horizontal(|ui| {
                ui_vec_icon(ui, 24.0 * ui_s, branch_icon(b), accent);
                ui.add_space(4.0 * ui_s);
                ui.vertical(|ui| {
                    ui.label(RichText::new(b.category_name()).size(11.5 * ui_s).strong().color(accent));
                    ui.label(RichText::new(b.epoch_title(snap.theme)).size(16.5 * ui_s).strong().color(Color32::WHITE));
                });
            });
            ui.add_space(6.0 * ui_s);
            ui.label(
                RichText::new(format!("Уровень ветки: {} / {}  ·  {}", cur_lv, TechBranch::MAX_LEVEL, snap.theme.epoch_label()))
                    .size(11.5 * ui_s)
                    .color(if cur_lv >= 3 { green } else { cyan }),
            );
            ui.add_space(8.0 * ui_s);
            ui.add(
                egui::Label::new(
                    RichText::new(b.epoch_desc(snap.theme))
                        .size(11.8 * ui_s)
                        .color(Color32::from_rgb(198, 218, 240)),
                )
                .wrap(true),
            );

            if !b.prereqs().is_empty() {
                ui.add_space(8.0 * ui_s);
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Требования:").size(11.2 * ui_s).color(TEXT_SECONDARY));
                    for &req in b.prereqs() {
                        let ok = me.branch_level(req) >= 1;
                        let col = if ok { green } else { ACCENT_RED };
                        if ui
                            .add(
                                egui::Button::new(RichText::new(format!("{} (Ур.1)", req.category_name())).size(10.5 * ui_s).color(col))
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
                ui.add_space(8.0 * ui_s);
                let (ur, _) = ui.allocate_exact_size(Vec2::new(cw, 28.0 * ui_s), egui::Sense::hover());
                draw_chamfer_panel(ui.painter(), ur, 6.0 * ui_s, Color32::from_rgba_unmultiplied(16, 40, 62, 220), cyan, false);
                ui.painter().text(ur.center(), Align2::CENTER_CENTER, unlock_line, FontId::proportional(11.2 * ui_s), Color32::WHITE);
            }

            ui.add_space(10.0 * ui_s);
            let show_lv = if cur_lv < TechBranch::MAX_LEVEL { cur_lv + 1 } else { TechBranch::MAX_LEVEL };
            ui.label(
                RichText::new(if cur_lv >= TechBranch::MAX_LEVEL {
                    "Достигнуты эффекты (Ур. 3):"
                } else {
                    "Эффекты на следующем уровне:"
                })
                .size(12.2 * ui_s)
                .strong()
                .color(Color32::WHITE),
            );
            ui.add_space(4.0 * ui_s);
            for line in b.effect_lines(show_lv) {
                ui.horizontal(|ui| {
                    ui_vec_icon(ui, 13.0 * ui_s, UiIcon::Bolt, green);
                    ui.add(
                        egui::Label::new(
                            RichText::new(line)
                                .size(11.5 * ui_s)
                                .color(Color32::from_rgb(186, 246, 206)),
                        )
                        .wrap(true),
                    );
                });
            }

            ui.add_space(12.0 * ui_s);
            if let Some(act) = active_here {
                let frac = (1.0 - act.remaining_sec / act.total_sec.max(0.1)).clamp(0.0, 1.0);
                ui.label(
                    RichText::new(format!(
                        "Изучается Ур.{} · осталось {:.1} / {:.1} с",
                        act.target_level,
                        act.remaining_sec.max(0.0),
                        act.total_sec
                    ))
                    .size(12.5 * ui_s)
                    .strong()
                    .color(cyan),
                );
                ui.add_space(4.0 * ui_s);
                let (pb, _) = ui.allocate_exact_size(Vec2::new(cw, 24.0 * ui_s), egui::Sense::hover());
                draw_chamfer_panel(ui.painter(), pb, 6.0 * ui_s, Color32::from_rgb(14, 28, 44), cyan, false);
                ui.painter().rect_filled(
                    Rect::from_min_size(pb.min + Vec2::splat(3.0), Vec2::new((pb.width() - 6.0) * frac, pb.height() - 6.0)),
                    3.0,
                    cyan,
                );
            } else if cur_lv >= TechBranch::MAX_LEVEL {
                let (done_r, _) = ui.allocate_exact_size(Vec2::new(cw, 44.0 * ui_s), egui::Sense::hover());
                draw_chamfer_panel(ui.painter(), done_r, 8.0 * ui_s, Color32::from_rgba_unmultiplied(16, 52, 42, 225), green, false);
                ui.painter().text(done_r.center(), Align2::CENTER_CENTER, "МАКС. УРОВЕНЬ ВЕТКИ (3/3)", font_bold(13.0 * ui_s), green);
            } else if let (Some(cost), Some(dur)) = (b.cost_for_level(cur_lv, snap.mode), b.duration_for_level(cur_lv)) {
                let eff_dur = dur / me.research_speed_mult();
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Стоимость:").size(12.5 * ui_s).color(TEXT_SECONDARY));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new(format!("{} зол. · {:.1} с", cost, eff_dur)).size(14.0 * ui_s).strong().color(gold));
                        ui_vec_icon(ui, 16.0 * ui_s, UiIcon::Coin, gold);
                    });
                });
                ui.add_space(8.0 * ui_s);
                let allow_action = !input.is_paused || snap.mode == GameMode::Sandbox;
                let busy = me.active_tech.is_some();
                let can_buy = prereqs_met && !busy && me.gold >= cost && allow_action;
                let btn_lbl = if !allow_action {
                    "Игра на паузе".to_string()
                } else if busy {
                    "Идёт другое исследование...".to_string()
                } else if !prereqs_met {
                    "Сначала изучите требования".to_string()
                } else if me.gold < cost {
                    format!("Нужно ещё {} зол.", cost - me.gold)
                } else {
                    format!("Начать изучение Ур.{}", cur_lv + 1)
                };
                if tactical_button(
                    ui,
                    &btn_lbl,
                    if can_buy { ACCENT_GREEN } else { ACCENT_GOLD },
                    Vec2::new(cw, 44.0 * ui_s),
                    can_buy,
                    Some(UiIcon::Tech),
                    None,
                )
                .clicked()
                {
                    pending_actions.push(PlayerAction::StartTechBranch(b));
                }
            }
        });
    });
}

fn draw_legacy_tier_tab(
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
    let cyan = ACCENT_CYAN;
    let green = Color32::from_rgb(74, 222, 128);
    let gold = ACCENT_GOLD;
    let orange = Color32::from_rgb(249, 115, 22);
    let locked_col = Color32::from_rgb(108, 126, 148);
    let next_avail = me.next_unlockable_tier().unwrap_or(6);
    let inspect_tier = (*state.selected_tier).filter(|&v| (1..=6).contains(&v)).unwrap_or(next_avail);

    let pad_x = 22.0 * ui_s;
    let pad_y = 20.0 * ui_s;
    let canvas = Rect::from_min_max(tree_r.min + Vec2::new(pad_x, pad_y), tree_r.max - Vec2::new(pad_x, pad_y));
    let card_w = ((canvas.width() - 96.0 * ui_s) / 4.0).clamp(140.0 * ui_s, 188.0 * ui_s);
    let col_gap = ((canvas.width() - 4.0 * card_w) / 3.0).max(16.0 * ui_s);
    let core_h = 112.0 * ui_s;
    let bonus_h = 66.0 * ui_s;

    let col_x = |c: usize| canvas.left() + c as f32 * (card_w + col_gap);
    let y_mid = canvas.center().y;
    let node_rects = [
        Rect::from_min_size(Pos2::new(col_x(0), y_mid - core_h * 0.5), Vec2::new(card_w, core_h)),
        Rect::from_min_size(Pos2::new(col_x(1), y_mid - core_h - 14.0 * ui_s), Vec2::new(card_w, core_h)),
        Rect::from_min_size(Pos2::new(col_x(2), y_mid - core_h - 14.0 * ui_s), Vec2::new(card_w, core_h)),
        Rect::from_min_size(Pos2::new(col_x(1), y_mid + 14.0 * ui_s), Vec2::new(card_w, core_h)),
        Rect::from_min_size(Pos2::new(col_x(2), y_mid + 14.0 * ui_s), Vec2::new(card_w, core_h)),
        Rect::from_min_size(Pos2::new(col_x(3), y_mid - core_h * 0.5), Vec2::new(card_w, core_h)),
    ];
    let bonus_rects = [
        Rect::from_min_size(Pos2::new(node_rects[0].left(), node_rects[0].top() - bonus_h - 24.0 * ui_s), Vec2::new(card_w, bonus_h)),
        Rect::from_min_size(Pos2::new(node_rects[1].left(), node_rects[1].top() - bonus_h - 22.0 * ui_s), Vec2::new(card_w, bonus_h)),
        Rect::from_min_size(Pos2::new(node_rects[2].left(), node_rects[2].top() - bonus_h - 22.0 * ui_s), Vec2::new(card_w, bonus_h)),
        Rect::from_min_size(Pos2::new(node_rects[3].left(), node_rects[3].bottom() + 22.0 * ui_s), Vec2::new(card_w, bonus_h)),
        Rect::from_min_size(Pos2::new(node_rects[4].left(), node_rects[4].bottom() + 22.0 * ui_s), Vec2::new(card_w, bonus_h)),
        Rect::from_min_size(Pos2::new(node_rects[5].left(), node_rects[5].bottom() + 24.0 * ui_s), Vec2::new(card_w, bonus_h)),
    ];

    for (from, to) in [(0, 1), (1, 2), (0, 3), (3, 4), (2, 5), (4, 5)] {
        let p0 = Pos2::new(node_rects[from].right(), node_rects[from].center().y);
        let p1 = Pos2::new(node_rects[to].left(), node_rects[to].center().y);
        let mx = (p0.x + p1.x) * 0.5;
        let col = if me.has_tech((from + 1) as u8) && me.has_tech((to + 1) as u8) {
            green
        } else if me.has_tech((from + 1) as u8) {
            cyan
        } else {
            locked_col
        };
        ui.painter().add(egui::Shape::line(vec![p0, Pos2::new(mx, p0.y), Pos2::new(mx, p1.y), p1], Stroke::new(2.0 * ui_s, col)));
    }

    for i in 0..6 {
        let nr = node_rects[i];
        let tier_num = (i + 1) as u8;
        let done = me.has_tech(tier_num);
        let avail = me.can_unlock_tech(tier_num);
        let sel = inspect_tier == tier_num && !*state.tab_bonus;
        let cost = research_node_cost(tier_num, snap.mode).unwrap_or(RESEARCH_TREE[i].cost);
        let border = if done { green } else if avail { cyan } else if tier_num == 6 { gold } else { locked_col };
        let resp = ui.interact(nr, egui::Id::new(("leg_node", i)), egui::Sense::click());
        draw_chamfer_panel(
            ui.painter(),
            nr,
            9.0 * ui_s,
            if sel { Color32::from_rgb(20, 48, 76) } else { BG_PANEL },
            if sel || resp.hovered() { Color32::WHITE } else { border },
            done || avail || sel,
        );
        ui.painter().text(Pos2::new(nr.left() + 10.0 * ui_s, nr.top() + 14.0 * ui_s), Align2::LEFT_CENTER, RESEARCH_TREE[i].title, FontId::proportional(11.0 * ui_s), Color32::WHITE);
        ui.painter().text(Pos2::new(nr.left() + 10.0 * ui_s, nr.top() + 30.0 * ui_s), Align2::LEFT_CENTER, format!("Тир {}", tier_num), FontId::proportional(10.0 * ui_s), border);
        if let Some(tk) = RESEARCH_TREE[i].unlocks_tower {
            let ir = Rect::from_min_size(Pos2::new(nr.center().x - 19.0 * ui_s, nr.top() + 38.0 * ui_s), Vec2::splat(38.0 * ui_s));
            ui.painter().image(input.assets.iso_tower(snap.theme, tk).id(), ir, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
        } else {
            draw_icon(ui.painter(), Pos2::new(nr.center().x, nr.top() + 58.0 * ui_s), 28.0 * ui_s, UiIcon::Crown, gold);
        }
        ui.painter().text(Pos2::new(nr.left() + 10.0 * ui_s, nr.bottom() - 14.0 * ui_s), Align2::LEFT_CENTER, format!("{} зол.", cost), FontId::proportional(10.5 * ui_s), gold);
        ui.painter().text(Pos2::new(nr.right() - 10.0 * ui_s, nr.bottom() - 14.0 * ui_s), Align2::RIGHT_CENTER, if done { "Открыто" } else if avail { "Готово" } else { "Закрыто" }, FontId::proportional(10.0 * ui_s), border);
        if resp.clicked() {
            *state.selected_tier = Some(tier_num);
            *state.tab_bonus = false;
        }

        let br = bonus_rects[i];
        let blv = me.bonus_level(tier_num);
        let b_sel = inspect_tier == tier_num && *state.tab_bonus;
        let allow_action = !input.is_paused || snap.mode == GameMode::Sandbox;
        let top_hit = Rect::from_min_max(br.min, Pos2::new(br.right(), br.bottom() - 26.0 * ui_s));
        let b_resp = ui.interact(top_hit, egui::Id::new(("leg_bonus", i)), egui::Sense::click());
        draw_chamfer_panel(
            ui.painter(),
            br,
            7.0 * ui_s,
            if b_sel { Color32::from_rgb(56, 30, 14) } else { Color32::from_rgb(24, 18, 16) },
            if b_sel || b_resp.hovered() { Color32::WHITE } else { orange },
            done || b_sel,
        );
        ui.painter().text(Pos2::new(br.left() + 8.0 * ui_s, br.top() + 13.0 * ui_s), Align2::LEFT_CENTER, format!("Модуль +{}%", blv * 10), FontId::proportional(10.5 * ui_s), orange);
        for s in 0..3_u8 {
            let sr = Rect::from_min_size(Pos2::new(br.left() + 8.0 * ui_s + s as f32 * 44.0 * ui_s, br.bottom() - 24.0 * ui_s), Vec2::new(40.0 * ui_s, 14.0 * ui_s));
            let s_resp = ui.interact(sr, egui::Id::new(("leg_bonus_pill", i, s)), egui::Sense::click());
            let step_cost = tech_bonus_cost(tier_num, blv, snap.mode);
            let sb_free = snap.mode == GameMode::Sandbox;
            let can_step = blv == s && allow_action && (sb_free || (done && step_cost.is_some_and(|c| me.gold >= c)));
            let fill_col = if blv > s {
                orange
            } else if can_step && s_resp.hovered() {
                ACCENT_GREEN
            } else if can_step {
                Color32::from_rgb(70, 56, 26)
            } else {
                Color32::from_rgb(36, 26, 22)
            };
            ui.painter().rect_filled(sr, 3.0, fill_col);
            ui.painter().text(sr.center(), Align2::CENTER_CENTER, format!("+{}%", (s + 1) * 10), FontId::proportional(9.5 * ui_s), Color32::WHITE);
            if s_resp.clicked() {
                *state.selected_tier = Some(tier_num);
                *state.tab_bonus = true;
                if blv == s && allow_action {
                    pending_actions.push(PlayerAction::UpgradeTechBonus(tier_num));
                }
            }
        }
        if b_resp.clicked() {
            *state.selected_tier = Some(tier_num);
            *state.tab_bonus = true;
        }
    }

    let sel_idx = (inspect_tier - 1) as usize;
    let node = &RESEARCH_TREE[sel_idx];
    let sel_done = me.has_tech(inspect_tier);
    let sel_avail = me.can_unlock_tech(inspect_tier);
    let allow_action = !input.is_paused || snap.mode == GameMode::Sandbox;
    let sb_free = snap.mode == GameMode::Sandbox;
    draw_chamfer_panel(ui.painter(), insp_r, 12.0 * ui_s, Color32::from_rgba_unmultiplied(10, 22, 38, 246), if *state.tab_bonus { orange } else { cyan }, true);
    let insp_in = insp_r.shrink(16.0 * ui_s);
    ui.allocate_ui_at_rect(insp_in, |ui| {
        let cw = insp_in.width();
        ui.vertical(|ui| {
            ui.label(RichText::new(if *state.tab_bonus { "Боевой модуль урона" } else { node.title }).size(16.0 * ui_s).strong().color(Color32::WHITE));
            ui.add_space(6.0 * ui_s);
            ui.add(egui::Label::new(RichText::new(node.subtitle).size(12.0 * ui_s).color(Color32::from_rgb(198, 218, 240))).wrap(true));
            ui.add_space(12.0 * ui_s);
            if *state.tab_bonus {
                let lv = me.bonus_level(inspect_tier);
                if let Some(bc) = tech_bonus_cost(inspect_tier, lv, snap.mode) {
                    let can = allow_action && (sb_free || (sel_done && me.gold >= bc));
                    let lbl = if !allow_action {
                        "Снимите паузу".to_string()
                    } else if !sel_done && !sb_free {
                        "Сначала изучите технологию".to_string()
                    } else if me.gold < bc && !sb_free {
                        format!("Нужно {} зол.", bc)
                    } else {
                        format!("Усилить +{}% ({} зол.)", (lv + 1) * 10, if sb_free { 0 } else { bc })
                    };
                    if tactical_button(ui, &lbl, if can { ACCENT_GREEN } else { orange }, Vec2::new(cw, 44.0 * ui_s), can, Some(UiIcon::Bolt), None).clicked() {
                        pending_actions.push(PlayerAction::UpgradeTechBonus(inspect_tier));
                    }
                } else {
                    ui.label(RichText::new("Максимум (+30%) достигнут!").size(14.0 * ui_s).color(orange));
                }
            } else if sel_done {
                if tactical_button(ui, "К модулю урона (+10%..+30%)", orange, Vec2::new(cw, 44.0 * ui_s), true, Some(UiIcon::Bolt), None).clicked() {
                    *state.tab_bonus = true;
                }
            } else if let Some(cost) = research_node_cost(inspect_tier, snap.mode) {
                let can = sel_avail && me.gold >= cost && allow_action;
                let lbl = if !allow_action {
                    "Игра на паузе".to_string()
                } else if !sel_avail {
                    "Сначала откройте требования".to_string()
                } else if me.gold < cost {
                    format!("Нужно {} зол.", cost)
                } else {
                    format!("Открыть мгновенно ({} зол.)", cost)
                };
                if tactical_button(ui, &lbl, if can { ACCENT_GREEN } else { gold }, Vec2::new(cw, 44.0 * ui_s), can, Some(UiIcon::Tech), None).clicked() {
                    pending_actions.push(PlayerAction::UnlockTech(inspect_tier));
                }
            }
        });
    });
}
