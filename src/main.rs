#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod assets;
mod bot;
mod map;
mod menu_layout;
mod model;
mod net;
mod profile;
mod render;
mod sim;
mod skill_tree;
mod theme;
mod ui_kit;
mod ui_research;
mod ui_sandbox;
mod ui_shop;

#[no_mangle]
pub static NvOptimusEnablement: u32 = 1;
#[no_mangle]
pub static AmdPowerXpressRequestHighPerformance: i32 = 1;

use app::BastionApp;
use eframe::egui::Vec2;

fn main() -> eframe::Result<()> {
    let saved_profile = profile::PlayerProfile::load_default();
    let initial_size = std::env::var("BASTION_SIZE")
        .ok()
        .and_then(|s| {
            let (w, h) = s.split_once('x')?;
            Some(Vec2::new(w.parse().ok()?, h.parse().ok()?))
        })
        .unwrap_or_else(|| {
            Vec2::new(
                saved_profile.settings.resolution_w as f32,
                saved_profile.settings.resolution_h as f32,
            )
        });
    let mut viewport = eframe::egui::ViewportBuilder::default()
        .with_title("Bastion Clash — Стратегический Tower Defense (LAN + ИИ)")
        .with_inner_size(initial_size)
        .with_min_inner_size(Vec2::new(1120.0, 630.0));
    if std::env::var_os("BASTION_SIZE").is_none() && saved_profile.settings.fullscreen {
        viewport = viewport.with_fullscreen(true);
    }
    let options = eframe::NativeOptions {
        viewport,
        vsync: false,
        ..Default::default()
    };

    eframe::run_native(
        "Bastion Clash",
        options,
        Box::new(|cc| Box::new(BastionApp::new(cc))),
    )
}
