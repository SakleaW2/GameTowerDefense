use std::fs;
use std::path::PathBuf;

use eframe::egui::{self, Align2, Color32, FontId, Pos2, RichText, Stroke, Vec2};

use crate::model::{
    format_compact_f64, format_compact_i64, BiomeKind, BotDifficulty, PlayerAction, PlayerId,
    SandboxCmd, SandboxScenario, SandboxTileProp, SimSnapshot, UnitKind,
};
use crate::theme::VisualTheme;
use crate::ui_kit::{
    draw_chamfer_panel, font_bold, tactical_button, UiIcon, ACCENT_BLUE, ACCENT_CYAN, ACCENT_GOLD,
    ACCENT_GREEN, ACCENT_RED, ACCENT_SLATE, BG_INSET, BG_PANEL, BORDER_STRONG, TEXT_PRIMARY,
    TEXT_SECONDARY,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SandboxTool {
    #[default]
    Normal,
    Obstacle,
    PaintGrass,
    PaintSand,
    PaintSnow,
    PaintMetal,
    EraseTile,
    SpawnUnit(UnitKind),
    AddWaypoint,
    AddPortal,
}

impl SandboxTool {
    pub fn label(self) -> &'static str {
        match self {
            SandboxTool::Normal => "Обычный (Башни/Фермы)",
            SandboxTool::Obstacle => "Поставить препятствие",
            SandboxTool::PaintGrass => "Покрытие: Трава",
            SandboxTool::PaintSand => "Покрытие: Песок",
            SandboxTool::PaintSnow => "Покрытие: Снег",
            SandboxTool::PaintMetal => "Покрытие: Плиты 2077",
            SandboxTool::EraseTile => "Удалить тайл / блок",
            SandboxTool::SpawnUnit(_) => "Спавн юнита по клику",
            SandboxTool::AddWaypoint => "+ Точка маршрута",
            SandboxTool::AddPortal => "+ Доп. портал спавна",
        }
    }
}

pub struct SandboxUiState {
    pub tab: u8,
    pub tool: SandboxTool,
    pub selected_unit: UnitKind,
    pub scenario_name: String,
    pub saved_scenarios: Vec<String>,
    pub refresh_list: bool,
}

impl Default for SandboxUiState {
    fn default() -> Self {
        Self {
            tab: 0,
            tool: SandboxTool::Normal,
            selected_unit: UnitKind::Boss,
            scenario_name: "test_arena".to_string(),
            saved_scenarios: Vec::new(),
            refresh_list: true,
        }
    }
}

pub fn scenarios_dir() -> PathBuf {
    if let Ok(over) = std::env::var("BASTION_SCENARIO_DIR") {
        let t = over.trim();
        if !t.is_empty() {
            return PathBuf::from(t);
        }
    }
    if let Some(appdata) = std::env::var_os("APPDATA") {
        return PathBuf::from(appdata).join("BastionClash").join("scenarios");
    }
    std::env::temp_dir().join("BastionClash").join("scenarios")
}

fn sanitize_scenario_filename(name: &str) -> String {
    let mut out: String = name
        .trim()
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if out.is_empty() {
        out = "scenario".to_string();
    }
    out.chars().take(36).collect()
}

pub fn list_scenario_names() -> Vec<String> {
    let dir = scenarios_dir();
    let Ok(entries) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for ent in entries.flatten() {
        let p = ent.path();
        if p.extension().and_then(|s| s.to_str()) == Some("json") {
            if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
                out.push(stem.to_string());
            }
        }
    }
    out.sort();
    out
}

pub fn save_scenario_to_disk(name: &str, snap: &SimSnapshot) -> Result<String, String> {
    let Some(sb) = snap.sandbox.clone() else {
        return Err("Доступно только в Песочнице".to_string());
    };
    let clean = sanitize_scenario_filename(name);
    let dir = scenarios_dir();
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let sc = SandboxScenario {
        name: clean.clone(),
        theme: snap.theme,
        biome: snap.biome,
        layout: snap.layout,
        sandbox: sb,
        towers: snap.towers.clone(),
        farms: snap.farms.clone(),
    };
    let json = serde_json::to_string_pretty(&sc).map_err(|e| e.to_string())?;
    let path = dir.join(format!("{}.json", clean));
    fs::write(path, json).map_err(|e| e.to_string())?;
    Ok(clean)
}

pub fn load_scenario_from_disk(name: &str) -> Result<SandboxScenario, String> {
    let clean = sanitize_scenario_filename(name);
    let path = scenarios_dir().join(format!("{}.json", clean));
    let raw = fs::read_to_string(&path).map_err(|e| e.to_string())?;
    serde_json::from_str::<SandboxScenario>(&raw).map_err(|e| e.to_string())
}

pub const SANDBOX_SPEEDS: [f32; 7] = [0.1, 0.25, 0.5, 1.0, 2.0, 5.0, 10.0];

pub fn format_speed(sp: f32) -> String {
    if (sp - 0.1).abs() < 0.02 {
        "0.1×".to_string()
    } else if (sp - 0.25).abs() < 0.02 {
        "0.25×".to_string()
    } else if (sp - 0.5).abs() < 0.02 {
        "0.5×".to_string()
    } else {
        format!("{:.0}×", sp)
    }
}

#[allow(clippy::too_many_arguments)]
pub fn show_sandbox_workbench(
    ctx: &egui::Context,
    ui_state: &mut SandboxUiState,
    snap: &SimSnapshot,
    selected_tower_id: Option<u32>,
    solo_speed: &mut f32,
    pending_actions: &mut Vec<PlayerAction>,
    toast_out: &mut Option<String>,
) {
    let Some(sb) = snap.sandbox.as_ref() else {
        return;
    };
    if ui_state.refresh_list {
        ui_state.saved_scenarios = list_scenario_names();
        ui_state.refresh_list = false;
    }

    let screen = ctx.screen_rect();
    let ui_s = (screen.width() / 1600.0).clamp(0.82, 1.15);
    let panel_w = (330.0 * ui_s).min(screen.width() * 0.27);

    egui::SidePanel::left("sandbox_workbench_panel")
        .resizable(false)
        .exact_width(panel_w)
        .frame(
            egui::Frame::none()
                .fill(Color32::from_rgb(9, 19, 32))
                .stroke(Stroke::new(1.2 * ui_s, Color32::from_rgba_unmultiplied(56, 206, 255, 110)))
                .inner_margin(egui::Margin::same(10.0 * ui_s)),
        )
        .show(ctx, |ui| {
            // Header Pill
            let hdr_w = ui.available_width();
            let (hdr_r, _) = ui.allocate_exact_size(Vec2::new(hdr_w, 46.0 * ui_s), egui::Sense::hover());
            draw_chamfer_panel(ui.painter(), hdr_r, 8.0 * ui_s, BG_INSET, ACCENT_CYAN, true);
            ui.painter().text(
                Pos2::new(hdr_r.left() + 10.0 * ui_s, hdr_r.top() + 14.0 * ui_s),
                Align2::LEFT_CENTER,
                "ПЕСОЧНИЦА · ПОЛИГОН",
                font_bold(14.0 * ui_s),
                ACCENT_CYAN,
            );
            ui.painter().text(
                Pos2::new(hdr_r.left() + 10.0 * ui_s, hdr_r.top() + 33.0 * ui_s),
                Align2::LEFT_CENTER,
                "Автономный тест · Без наград профиля",
                FontId::proportional(10.8 * ui_s),
                ACCENT_GREEN,
            );

            ui.add_space(6.0 * ui_s);

            // Speed controls row (0.1x .. 10x)
            ui.label(RichText::new("Скорость симуляции:").size(11.5 * ui_s).color(TEXT_SECONDARY));
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::splat(3.0 * ui_s);
                for &sp in &SANDBOX_SPEEDS {
                    let active = (*solo_speed - sp).abs() < 0.04;
                    let w = if sp == 0.25 { 44.0 } else { 37.0 } * ui_s;
                    if tactical_button(
                        ui,
                        &format_speed(sp),
                        if active { ACCENT_GOLD } else { ACCENT_SLATE },
                        Vec2::new(w, 25.0 * ui_s),
                        true,
                        None,
                        None,
                    )
                    .clicked()
                    {
                        *solo_speed = sp;
                    }
                }
            });

            ui.add_space(6.0 * ui_s);

            // Tab switcher (0: Tools, 1: Map & AI, 2: Telemetry & JSON)
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0 * ui_s;
                let tw = (ui.available_width() - 8.0 * ui_s) / 3.0;
                for (tid, lbl) in [(0_u8, "Инструм."), (1, "Карта/ИИ"), (2, "Данные")] {
                    let act = ui_state.tab == tid;
                    if tactical_button(
                        ui,
                        lbl,
                        if act { ACCENT_CYAN } else { ACCENT_SLATE },
                        Vec2::new(tw, 28.0 * ui_s),
                        true,
                        None,
                        None,
                    )
                    .clicked()
                    {
                        ui_state.tab = tid;
                    }
                }
            });

            ui.add_space(6.0 * ui_s);
            let avail_h = ui.available_height().max(120.0);
            egui::ScrollArea::vertical()
                .id_source("sb_scroll")
                .max_height(avail_h)
                .show(ui, |ui| {
                    let bw = ui.available_width();
                    match ui_state.tab {
                        0 => {
                            // Cheats / Toggles
                            let mut inf_g = sb.infinite_gold;
                            let mut free_b = sb.free_instant_build;
                            let mut frz_w = sb.wave_freeze;
                            if ui.checkbox(&mut inf_g, RichText::new("Бесконечное золото (9.9M)").size(12.2 * ui_s).color(ACCENT_GOLD)).changed() {
                                pending_actions.push(PlayerAction::Sandbox(SandboxCmd::SetInfiniteGold(inf_g)));
                            }
                            if ui.checkbox(&mut free_b, RichText::new("Беспл. и мгн. постройка/техн.").size(12.2 * ui_s).color(ACCENT_GREEN)).changed() {
                                pending_actions.push(PlayerAction::Sandbox(SandboxCmd::SetFreeInstantBuild(free_b)));
                            }
                            if ui.checkbox(&mut frz_w, RichText::new("Заморозить авто-таймер волн").size(12.2 * ui_s).color(ACCENT_CYAN)).changed() {
                                pending_actions.push(PlayerAction::Sandbox(SandboxCmd::SetWaveFreeze(frz_w)));
                            }

                            ui.add_space(5.0 * ui_s);
                            let hw = (bw - 5.0 * ui_s) * 0.5;
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 5.0 * ui_s;
                                if tactical_button(ui, "Все техн. MAX", ACCENT_CYAN, Vec2::new(hw, 28.0 * ui_s), true, None, None).clicked() {
                                    pending_actions.push(PlayerAction::Sandbox(SandboxCmd::UnlockAllTech));
                                }
                                if tactical_button(ui, "Башни -> Ур.5", ACCENT_GOLD, Vec2::new(hw, 28.0 * ui_s), true, None, None).clicked() {
                                    pending_actions.push(PlayerAction::Sandbox(SandboxCmd::UpgradeAllTowersMax));
                                }
                            });
                            ui.add_space(4.0 * ui_s);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 5.0 * ui_s;
                                if tactical_button(ui, "Восст. Цитадель", ACCENT_GREEN, Vec2::new(hw, 28.0 * ui_s), true, None, None).clicked() {
                                    pending_actions.push(PlayerAction::Sandbox(SandboxCmd::HealCitadel));
                                }
                                if tactical_button(ui, "Очистить врагов", ACCENT_RED, Vec2::new(hw, 28.0 * ui_s), true, None, None).clicked() {
                                    pending_actions.push(PlayerAction::Sandbox(SandboxCmd::ClearEntities));
                                }
                            });
                            ui.add_space(4.0 * ui_s);
                            ui.label(RichText::new("Витрина башен Ур.1–5:").size(11.5 * ui_s).color(TEXT_SECONDARY));
                            let sw3 = (bw - 8.0 * ui_s) / 3.0;
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 4.0 * ui_s;
                                for (th, lbl) in [
                                    (VisualTheme::Fantasy, "1500"),
                                    (VisualTheme::Military, "2026"),
                                    (VisualTheme::SciFi, "2077"),
                                ] {
                                    let active = snap.theme == th;
                                    if tactical_button(
                                        ui,
                                        lbl,
                                        if active { ACCENT_GOLD } else { ACCENT_BLUE },
                                        Vec2::new(sw3, 26.0 * ui_s),
                                        true,
                                        None,
                                        None,
                                    )
                                    .clicked()
                                    {
                                        pending_actions.push(PlayerAction::Sandbox(
                                            SandboxCmd::SpawnUpgradeShowcaseTheme(th),
                                        ));
                                    }
                                }
                            });

                            ui.add_space(8.0 * ui_s);
                            ui.label(RichText::new(format!("Кисть курсора: {}", ui_state.tool.label())).size(12.0 * ui_s).color(TEXT_PRIMARY));
                            ui.add_space(4.0 * ui_s);
                            for (tool, txt, col) in [
                                (SandboxTool::Normal, "Обычный (Башни/Фермы)", ACCENT_CYAN),
                                (SandboxTool::Obstacle, "Поставить препятствие", ACCENT_GOLD),
                                (SandboxTool::PaintGrass, "Тайл: Трава", ACCENT_GREEN),
                                (SandboxTool::PaintSand, "Тайл: Песок", ACCENT_GOLD),
                                (SandboxTool::PaintSnow, "Тайл: Снег", ACCENT_BLUE),
                                (SandboxTool::PaintMetal, "Тайл: Плиты 2077", ACCENT_CYAN),
                                (SandboxTool::EraseTile, "Удалить тайл / блок", ACCENT_RED),
                                (SandboxTool::AddWaypoint, "+ Точка маршрута (клик)", ACCENT_BLUE),
                                (SandboxTool::AddPortal, "+ Доп. портал спавна", ACCENT_RED),
                            ] {
                                let act = ui_state.tool == tool;
                                if tactical_button(
                                    ui,
                                    txt,
                                    if act { col } else { ACCENT_SLATE },
                                    Vec2::new(bw, 26.0 * ui_s),
                                    true,
                                    None,
                                    None,
                                )
                                .clicked()
                                {
                                    ui_state.tool = tool;
                                }
                                ui.add_space(3.0 * ui_s);
                            }

                            ui.add_space(6.0 * ui_s);
                            ui.label(RichText::new("Спавн юнита по клику на карту:").size(12.0 * ui_s).color(ACCENT_GOLD));
                            ui.add_space(3.0 * ui_s);
                            let u_w = (bw - 6.0 * ui_s) * 0.5;
                            for chunk in UnitKind::ALL.chunks(2) {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 6.0 * ui_s;
                                    for &uk in chunk {
                                        let active = matches!(ui_state.tool, SandboxTool::SpawnUnit(k) if k == uk);
                                        if tactical_button(
                                            ui,
                                            snap.theme.unit_name(uk),
                                            if active { ACCENT_GOLD } else { ACCENT_BLUE },
                                            Vec2::new(u_w, 26.0 * ui_s),
                                            true,
                                            None,
                                            None,
                                        )
                                        .clicked()
                                        {
                                            ui_state.selected_unit = uk;
                                            ui_state.tool = SandboxTool::SpawnUnit(uk);
                                        }
                                    }
                                });
                                ui.add_space(3.0 * ui_s);
                            }
                        }
                        1 => {
                            // Map Size, Epoch/Biome Live Hot-Swap, Waves, Bot
                            ui.label(RichText::new(format!("Размер сетки: {} × {}", sb.cols, sb.rows)).size(12.8 * ui_s).color(ACCENT_CYAN));
                            let b3 = (bw - 8.0 * ui_s) / 2.0;
                            ui.horizontal(|ui| {
                                if tactical_button(ui, "- Ширина", ACCENT_SLATE, Vec2::new(b3, 26.0 * ui_s), sb.cols > 10, None, None).clicked() {
                                    pending_actions.push(PlayerAction::Sandbox(SandboxCmd::ResizeGrid { cols: sb.cols - 1, rows: sb.rows }));
                                }
                                if tactical_button(ui, "+ Ширина", ACCENT_CYAN, Vec2::new(b3, 26.0 * ui_s), sb.cols < 28, None, None).clicked() {
                                    pending_actions.push(PlayerAction::Sandbox(SandboxCmd::ResizeGrid { cols: sb.cols + 1, rows: sb.rows }));
                                }
                            });
                            ui.add_space(3.0 * ui_s);
                            ui.horizontal(|ui| {
                                if tactical_button(ui, "- Высота", ACCENT_SLATE, Vec2::new(b3, 26.0 * ui_s), sb.rows > 9, None, None).clicked() {
                                    pending_actions.push(PlayerAction::Sandbox(SandboxCmd::ResizeGrid { cols: sb.cols, rows: sb.rows - 1 }));
                                }
                                if tactical_button(ui, "+ Высота", ACCENT_CYAN, Vec2::new(b3, 26.0 * ui_s), sb.rows < 24, None, None).clicked() {
                                    pending_actions.push(PlayerAction::Sandbox(SandboxCmd::ResizeGrid { cols: sb.cols, rows: sb.rows + 1 }));
                                }
                            });

                            ui.add_space(8.0 * ui_s);
                            ui.label(RichText::new("Смена эпохи на лету:").size(12.2 * ui_s).color(TEXT_PRIMARY));
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 4.0 * ui_s;
                                let ew = (bw - 8.0 * ui_s) / 3.0;
                                for &th in &VisualTheme::ALL {
                                    let lbl = match th {
                                        VisualTheme::Fantasy => "1500",
                                        VisualTheme::Military => "2026",
                                        VisualTheme::SciFi => "2077",
                                    };
                                    if tactical_button(ui, lbl, if snap.theme == th { ACCENT_GOLD } else { ACCENT_SLATE }, Vec2::new(ew, 27.0 * ui_s), true, None, None).clicked() {
                                        pending_actions.push(PlayerAction::Sandbox(SandboxCmd::SetTheme(th)));
                                    }
                                }
                            });

                            ui.add_space(6.0 * ui_s);
                            ui.label(RichText::new(format!("Биом: {}", snap.biome.display_name())).size(12.2 * ui_s).color(TEXT_PRIMARY));
                            let b_idx = BiomeKind::ALL.iter().position(|b| *b == snap.biome).unwrap_or(0);
                            ui.horizontal(|ui| {
                                if tactical_button(ui, "◄ Биом", ACCENT_CYAN, Vec2::new(b3, 26.0 * ui_s), true, None, None).clicked() {
                                    let prev = (b_idx + BiomeKind::ALL.len() - 1) % BiomeKind::ALL.len();
                                    pending_actions.push(PlayerAction::Sandbox(SandboxCmd::SetBiome(BiomeKind::ALL[prev])));
                                }
                                if tactical_button(ui, "Биом ►", ACCENT_CYAN, Vec2::new(b3, 26.0 * ui_s), true, None, None).clicked() {
                                    let next = (b_idx + 1) % BiomeKind::ALL.len();
                                    pending_actions.push(PlayerAction::Sandbox(SandboxCmd::SetBiome(BiomeKind::ALL[next])));
                                }
                            });

                            ui.add_space(8.0 * ui_s);
                            ui.label(RichText::new("Редактор пути и препятствий:").size(12.2 * ui_s).color(TEXT_PRIMARY));
                            for (lbl, cmd, col) in [
                                ("Отменить послед. точку пути", SandboxCmd::PopWaypoint, ACCENT_SLATE),
                                ("Сбросить путь к базе", SandboxCmd::ResetWaypoints, ACCENT_BLUE),
                                ("Очистить доп. порталы", SandboxCmd::ClearExtraPortals, ACCENT_SLATE),
                                ("Очистить все блоки и тайлы", SandboxCmd::ClearObstacles, ACCENT_RED),
                            ] {
                                if tactical_button(ui, lbl, col, Vec2::new(bw, 26.0 * ui_s), true, None, None).clicked() {
                                    pending_actions.push(PlayerAction::Sandbox(cmd));
                                }
                                ui.add_space(3.0 * ui_s);
                            }

                            ui.add_space(6.0 * ui_s);
                            ui.label(RichText::new(format!("Мгновенный запуск волны (тек. {}):", snap.wave)).size(12.2 * ui_s).color(ACCENT_GOLD));
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::splat(4.0 * ui_s);
                                for wv in [1_u32, 5, 10, 20, 40] {
                                    if tactical_button(ui, &format!("#{wv}"), ACCENT_GOLD, Vec2::new(48.0 * ui_s, 26.0 * ui_s), true, None, None).clicked() {
                                        pending_actions.push(PlayerAction::Sandbox(SandboxCmd::SpawnWave(wv)));
                                    }
                                }
                                if tactical_button(ui, "+1", ACCENT_GREEN, Vec2::new(42.0 * ui_s, 26.0 * ui_s), true, None, None).clicked() {
                                    pending_actions.push(PlayerAction::Sandbox(SandboxCmd::SpawnWave(snap.wave + 1)));
                                }
                            });

                            ui.add_space(8.0 * ui_s);
                            let mut bot_on = sb.bot_enabled;
                            if ui.checkbox(&mut bot_on, RichText::new("Вкл. ИИ-бота на 2-м поле").size(12.4 * ui_s).color(ACCENT_CYAN)).changed() {
                                pending_actions.push(PlayerAction::Sandbox(SandboxCmd::SetBot { enabled: bot_on, difficulty: sb.bot_difficulty }));
                            }
                            if sb.bot_enabled {
                                ui.horizontal(|ui| {
                                    let dw = (bw - 8.0 * ui_s) / 3.0;
                                    for d in [BotDifficulty::Easy, BotDifficulty::Medium, BotDifficulty::Hard] {
                                        if tactical_button(
                                            ui,
                                            d.display_name(),
                                            if sb.bot_difficulty == d { ACCENT_GREEN } else { ACCENT_SLATE },
                                            Vec2::new(dw, 25.0 * ui_s),
                                            true,
                                            None,
                                            None,
                                        )
                                        .clicked()
                                        {
                                            pending_actions.push(PlayerAction::Sandbox(SandboxCmd::SetBot { enabled: true, difficulty: d }));
                                        }
                                    }
                                });
                            }
                        }
                        _ => {
                            // Live Combat Telemetry + JSON Scenario Save/Load
                            let p1 = &snap.players[0];
                            let mut total_dps = 0.0_f32;
                            for t in &snap.towers {
                                if t.owner == PlayerId::P1 {
                                    let st = t.kind.stats(t.level);
                                    let cd = (st.fire_interval / p1.effective_speed_mult()).max(0.08);
                                    let dmg = st.damage * p1.effective_tower_damage_mult(t.kind);
                                    total_dps += dmg / cd;
                                }
                            }
                            let (card_r, _) = ui.allocate_exact_size(Vec2::new(bw, 134.0 * ui_s), egui::Sense::hover());
                            draw_chamfer_panel(ui.painter(), card_r, 8.0 * ui_s, BG_PANEL, BORDER_STRONG, false);
                            ui.allocate_ui_at_rect(card_r.shrink(8.0 * ui_s), |ui| {
                                ui.label(RichText::new("ТЕЛЕМЕТРИЯ БОЯ").size(12.2 * ui_s).strong().color(ACCENT_CYAN));
                                ui.label(RichText::new(format!("Суммарный DPS башен: {} ур/с", format_compact_f64(total_dps as f64, 1_000.0))).size(12.2 * ui_s).color(ACCENT_GOLD));
                                ui.label(RichText::new(format!("Нанесено урона: {} · Убийств: {}", format_compact_i64(p1.total_damage_dealt), format_compact_i64(p1.enemies_killed as i64))).size(11.8 * ui_s).color(TEXT_PRIMARY));
                                ui.label(RichText::new(format!("Башен: {} · Ферм: {} · Врагов: {}", snap.towers.len(), snap.farms.len(), snap.units.len())).size(11.5 * ui_s).color(TEXT_SECONDARY));
                                ui.label(RichText::new(format!("Созвездие: {}/127 · Ветви: {}/30 · Волна {}", p1.unlocked_skill_count(), p1.total_branch_levels(), snap.wave)).size(11.5 * ui_s).color(TEXT_SECONDARY));
                            });

                            if let Some(tid) = selected_tower_id {
                                if let Some(t) = snap.towers.iter().find(|tw| tw.id == tid) {
                                    let st = t.kind.stats(t.level);
                                    let dmg = st.damage * p1.effective_tower_damage_mult(t.kind);
                                    let cd = (st.fire_interval / p1.effective_speed_mult()).max(0.08);
                                    ui.add_space(6.0 * ui_s);
                                    ui.label(
                                        RichText::new(format!(
                                            "Выбрана: {} Ур.{} · {:.0} урон ({:.0} DPS) · {} уб.",
                                            snap.theme.tower_name(t.kind),
                                            t.level,
                                            dmg,
                                            dmg / cd,
                                            t.kills
                                        ))
                                        .size(11.6 * ui_s)
                                        .color(ACCENT_GREEN),
                                    );
                                }
                            }

                            ui.add_space(8.0 * ui_s);
                            ui.label(RichText::new("Сценарии (JSON в %APPDATA%):").size(12.2 * ui_s).color(TEXT_PRIMARY));
                            ui.add(
                                egui::TextEdit::singleline(&mut ui_state.scenario_name)
                                    .desired_width(bw)
                                    .hint_text("Имя сценария"),
                            );
                            ui.add_space(4.0 * ui_s);
                            ui.horizontal(|ui| {
                                let hw = (bw - 5.0 * ui_s) * 0.5;
                                if tactical_button(ui, "Сохранить JSON", ACCENT_GREEN, Vec2::new(hw, 28.0 * ui_s), true, Some(UiIcon::Check), None).clicked() {
                                    match save_scenario_to_disk(&ui_state.scenario_name, snap) {
                                        Ok(saved) => {
                                            ui_state.saved_scenarios = list_scenario_names();
                                            *toast_out = Some(format!("Сценарий '{}' сохранён", saved));
                                        }
                                        Err(e) => *toast_out = Some(format!("Ошибка сохранения: {}", e)),
                                    }
                                }
                                if tactical_button(ui, "Обновить список", ACCENT_SLATE, Vec2::new(hw, 28.0 * ui_s), true, None, None).clicked() {
                                    ui_state.saved_scenarios = list_scenario_names();
                                }
                            });
                            ui.add_space(4.0 * ui_s);
                            for sname in ui_state.saved_scenarios.clone() {
                                if tactical_button(ui, &format!("Загрузить: {}", sname), ACCENT_BLUE, Vec2::new(bw, 26.0 * ui_s), true, None, None).clicked() {
                                    match load_scenario_from_disk(&sname) {
                                        Ok(sc) => {
                                            pending_actions.push(PlayerAction::Sandbox(SandboxCmd::LoadScenario(sc)));
                                            *toast_out = Some(format!("Загружен сценарий '{}'", sname));
                                        }
                                        Err(e) => *toast_out = Some(format!("Ошибка чтения: {}", e)),
                                    }
                                }
                                ui.add_space(3.0 * ui_s);
                            }
                        }
                    }
                });
        });
}

pub fn tool_to_tile_prop(tool: SandboxTool) -> Option<SandboxTileProp> {
    match tool {
        SandboxTool::Obstacle => Some(SandboxTileProp::Obstacle),
        SandboxTool::PaintGrass => Some(SandboxTileProp::GrassTile),
        SandboxTool::PaintSand => Some(SandboxTileProp::SandTile),
        SandboxTool::PaintSnow => Some(SandboxTileProp::SnowTile),
        SandboxTool::PaintMetal => Some(SandboxTileProp::MetalTile),
        _ => None,
    }
}
