use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};

use crate::model::{TowerKind, UnitKind};
use crate::theme::VisualTheme;

pub struct GameAssets {
    iso_citadels: [TextureHandle; 3],
    iso_towers: [[TextureHandle; 6]; 3],
    iso_units: [[TextureHandle; 8]; 3],
    pub props: [TextureHandle; 3],
    pub tex_grass: TextureHandle,
    pub tex_road: TextureHandle,
    pub tex_cliff: TextureHandle,
    pub bg_main: TextureHandle,
    pub bg_sub: TextureHandle,
    pub art_modes: [TextureHandle; 4],
    pub art_themes: [TextureHandle; 3],
    pub art_map: TextureHandle,
    pub avatar: TextureHandle,
    pub art_briefing: TextureHandle,
}

impl GameAssets {
    pub fn load(ctx: &egui::Context) -> Self {
        let iso_citadels = [
            load_png(ctx, "iso_cit_scifi", include_bytes!("../assets/iso/citadel_scifi.png")),
            load_png(ctx, "iso_cit_fantasy", include_bytes!("../assets/iso/citadel_fantasy.png")),
            load_png(ctx, "iso_cit_military", include_bytes!("../assets/iso/citadel_military.png")),
        ];

        // Order matches TowerKind::index(): [Rapid, Slow, Splash, Tesla, Sniper, Venom]
        let iso_towers = [
            [
                load_png(ctx, "iso_tw_sf_0", include_bytes!("../assets/iso/tower_scifi_rapid.png")),
                load_png(ctx, "iso_tw_sf_1", include_bytes!("../assets/iso/tower_scifi_slow.png")),
                load_png(ctx, "iso_tw_sf_2", include_bytes!("../assets/iso/tower_scifi_splash.png")),
                load_png(ctx, "iso_tw_sf_3", include_bytes!("../assets/iso/tower_scifi_tesla.png")),
                load_png(ctx, "iso_tw_sf_4", include_bytes!("../assets/iso/tower_scifi_sniper.png")),
                load_png(ctx, "iso_tw_sf_5", include_bytes!("../assets/iso/tower_scifi_venom.png")),
            ],
            [
                load_png(ctx, "iso_tw_fn_0", include_bytes!("../assets/iso/tower_fantasy_rapid.png")),
                load_png(ctx, "iso_tw_fn_1", include_bytes!("../assets/iso/tower_fantasy_slow.png")),
                load_png(ctx, "iso_tw_fn_2", include_bytes!("../assets/iso/tower_fantasy_splash.png")),
                load_png(ctx, "iso_tw_fn_3", include_bytes!("../assets/iso/tower_fantasy_tesla.png")),
                load_png(ctx, "iso_tw_fn_4", include_bytes!("../assets/iso/tower_fantasy_sniper.png")),
                load_png(ctx, "iso_tw_fn_5", include_bytes!("../assets/iso/tower_fantasy_venom.png")),
            ],
            [
                load_png(ctx, "iso_tw_ml_0", include_bytes!("../assets/iso/tower_military_rapid.png")),
                load_png(ctx, "iso_tw_ml_1", include_bytes!("../assets/iso/tower_military_slow.png")),
                load_png(ctx, "iso_tw_ml_2", include_bytes!("../assets/iso/tower_military_splash.png")),
                load_png(ctx, "iso_tw_ml_3", include_bytes!("../assets/iso/tower_military_tesla.png")),
                load_png(ctx, "iso_tw_ml_4", include_bytes!("../assets/iso/tower_military_sniper.png")),
                load_png(ctx, "iso_tw_ml_5", include_bytes!("../assets/iso/tower_military_venom.png")),
            ],
        ];

        // Order matches UnitKind::index(): [Scout, Soldier, Swarm, Runner, Tank, Healer, Specter, Boss]
        let iso_units = [
            [
                load_png(ctx, "iso_un_sf_0", include_bytes!("../assets/iso/unit_scifi_scout.png")),
                load_png(ctx, "iso_un_sf_1", include_bytes!("../assets/iso/unit_scifi_soldier.png")),
                load_png(ctx, "iso_un_sf_2", include_bytes!("../assets/iso/unit_scifi_swarm.png")),
                load_png(ctx, "iso_un_sf_3", include_bytes!("../assets/iso/unit_scifi_runner.png")),
                load_png(ctx, "iso_un_sf_4", include_bytes!("../assets/iso/unit_scifi_tank.png")),
                load_png(ctx, "iso_un_sf_5", include_bytes!("../assets/iso/unit_scifi_healer.png")),
                load_png(ctx, "iso_un_sf_6", include_bytes!("../assets/iso/unit_scifi_specter.png")),
                load_png(ctx, "iso_un_sf_7", include_bytes!("../assets/iso/unit_scifi_boss.png")),
            ],
            [
                load_png(ctx, "iso_un_fn_0", include_bytes!("../assets/iso/unit_fantasy_scout.png")),
                load_png(ctx, "iso_un_fn_1", include_bytes!("../assets/iso/unit_fantasy_soldier.png")),
                load_png(ctx, "iso_un_fn_2", include_bytes!("../assets/iso/unit_fantasy_swarm.png")),
                load_png(ctx, "iso_un_fn_3", include_bytes!("../assets/iso/unit_fantasy_runner.png")),
                load_png(ctx, "iso_un_fn_4", include_bytes!("../assets/iso/unit_fantasy_tank.png")),
                load_png(ctx, "iso_un_fn_5", include_bytes!("../assets/iso/unit_fantasy_healer.png")),
                load_png(ctx, "iso_un_fn_6", include_bytes!("../assets/iso/unit_fantasy_specter.png")),
                load_png(ctx, "iso_un_fn_7", include_bytes!("../assets/iso/unit_fantasy_boss.png")),
            ],
            [
                load_png(ctx, "iso_un_ml_0", include_bytes!("../assets/iso/unit_military_scout.png")),
                load_png(ctx, "iso_un_ml_1", include_bytes!("../assets/iso/unit_military_soldier.png")),
                load_png(ctx, "iso_un_ml_2", include_bytes!("../assets/iso/unit_military_swarm.png")),
                load_png(ctx, "iso_un_ml_3", include_bytes!("../assets/iso/unit_military_runner.png")),
                load_png(ctx, "iso_un_ml_4", include_bytes!("../assets/iso/unit_military_tank.png")),
                load_png(ctx, "iso_un_ml_5", include_bytes!("../assets/iso/unit_military_healer.png")),
                load_png(ctx, "iso_un_ml_6", include_bytes!("../assets/iso/unit_military_specter.png")),
                load_png(ctx, "iso_un_ml_7", include_bytes!("../assets/iso/unit_military_boss.png")),
            ],
        ];

        let props = [
            load_png(ctx, "prop_pine_1", include_bytes!("../assets/iso/prop_pine_1.png")),
            load_png(ctx, "prop_pine_2", include_bytes!("../assets/iso/prop_pine_2.png")),
            load_png(ctx, "prop_pine_3", include_bytes!("../assets/iso/prop_pine_3.png")),
        ];

        let tex_grass = load_png_repeat(ctx, "tex_grass", include_bytes!("../assets/iso/tex_grass.png"));
        let tex_road = load_png_repeat(ctx, "tex_road", include_bytes!("../assets/iso/tex_road.png"));
        let tex_cliff = load_png_repeat(ctx, "tex_cliff", include_bytes!("../assets/iso/tex_cliff.png"));

        let bg_main = load_png(ctx, "bg_main", include_bytes!("../assets/iso/bg_main.png"));
        let bg_sub = load_png(ctx, "bg_sub", include_bytes!("../assets/iso/bg_sub.png"));

        let art_modes = [
            load_png(ctx, "art_mode_0", include_bytes!("../assets/iso/art_mode_0.png")),
            load_png(ctx, "art_mode_1", include_bytes!("../assets/iso/art_mode_1.png")),
            load_png(ctx, "art_mode_2", include_bytes!("../assets/iso/art_mode_2.png")),
            load_png(ctx, "art_mode_3", include_bytes!("../assets/iso/art_mode_3.png")),
        ];
        let art_themes = [
            load_png(ctx, "art_theme_0", include_bytes!("../assets/iso/art_theme_0.png")),
            load_png(ctx, "art_theme_1", include_bytes!("../assets/iso/art_theme_1.png")),
            load_png(ctx, "art_theme_2", include_bytes!("../assets/iso/art_theme_2.png")),
        ];
        let art_map = load_png(ctx, "art_map", include_bytes!("../assets/iso/art_map.png"));
        let avatar = load_png(ctx, "avatar", include_bytes!("../assets/iso/avatar.png"));
        let art_briefing = load_png(ctx, "art_briefing", include_bytes!("../assets/iso/art_briefing.png"));

        Self {
            iso_citadels,
            iso_towers,
            iso_units,
            props,
            tex_grass,
            tex_road,
            tex_cliff,
            bg_main,
            bg_sub,
            art_modes,
            art_themes,
            art_map,
            avatar,
            art_briefing,
        }
    }

    pub fn citadel(&self, theme: VisualTheme) -> &TextureHandle {
        &self.iso_citadels[theme_idx(theme)]
    }

    pub fn iso_tower(&self, theme: VisualTheme, kind: TowerKind) -> &TextureHandle {
        &self.iso_towers[theme_idx(theme)][kind.index()]
    }

    pub fn tower_icon(&self, theme: VisualTheme, kind: TowerKind) -> &TextureHandle {
        &self.iso_towers[theme_idx(theme)][kind.index()]
    }

    pub fn unit_sprite(&self, theme: VisualTheme, kind: UnitKind) -> &TextureHandle {
        &self.iso_units[theme_idx(theme)][kind.index()]
    }
}

fn theme_idx(theme: VisualTheme) -> usize {
    match theme {
        VisualTheme::SciFi => 0,
        VisualTheme::Fantasy => 1,
        VisualTheme::Military => 2,
    }
}

fn load_png(ctx: &egui::Context, name: &str, bytes: &[u8]) -> TextureHandle {
    load_png_with_options(ctx, name, bytes, TextureOptions::LINEAR)
}

fn load_png_repeat(ctx: &egui::Context, name: &str, bytes: &[u8]) -> TextureHandle {
    load_png_with_options(ctx, name, bytes, TextureOptions::LINEAR_REPEAT)
}

fn load_png_with_options(
    ctx: &egui::Context,
    name: &str,
    bytes: &[u8],
    options: TextureOptions,
) -> TextureHandle {
    let img = image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
        .expect("embedded PNG asset should decode")
        .to_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    let color_image = ColorImage::from_rgba_unmultiplied(size, img.as_raw());
    ctx.load_texture(name, color_image, options)
}
