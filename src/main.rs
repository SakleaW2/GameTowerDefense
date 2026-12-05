#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod assets;
mod bot;
mod map;
mod menu_layout;
mod model;
mod net;
mod render;
mod sim;
mod theme;
mod ui_kit;

use app::BastionApp;
use eframe::egui::Vec2;

fn main() -> eframe::Result<()> {
    let initial_size = std::env::var("BASTION_SIZE")
        .ok()
        .and_then(|s| {
            let (w, h) = s.split_once('x')?;
            Some(Vec2::new(w.parse().ok()?, h.parse().ok()?))
        })
        .unwrap_or_else(|| Vec2::new(1340.0, 820.0));
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("Bastion Clash 1v1 — Tower Defense (LAN + ИИ)")
            .with_inner_size(initial_size)
            .with_min_inner_size(Vec2::new(1040.0, 640.0)),
        ..Default::default()
    };

    eframe::run_native(
        "Bastion Clash 1v1",
        options,
        Box::new(|cc| Box::new(BastionApp::new(cc))),
    )
}
