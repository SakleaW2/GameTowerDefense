#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod assets;
mod bot;
mod map;
mod model;
mod neon_ui;
mod net;
mod render;
mod sim;
mod theme;

use app::BastionApp;
use eframe::egui::Vec2;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("Bastion Clash 1v1 — Tower Defense (LAN + ИИ)")
            .with_inner_size(Vec2::new(1340.0, 820.0))
            .with_min_inner_size(Vec2::new(1040.0, 640.0)),
        ..Default::default()
    };

    eframe::run_native(
        "Bastion Clash 1v1",
        options,
        Box::new(|cc| Box::new(BastionApp::new(cc))),
    )
}
