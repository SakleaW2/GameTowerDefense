use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};

use crate::model::{TowerKind, UnitKind};
use crate::theme::VisualTheme;

pub struct GameAssets {
    pub menu_reference: TextureHandle,
    pub setup_reference: TextureHandle,
    pub lan_reference: TextureHandle,
    pub host_reference: TextureHandle,
    citadels: [TextureHandle; 3],
    tower_bases: [[TextureHandle; 6]; 3],
    tower_turrets: [[TextureHandle; 6]; 3],
    tower_icons: [[TextureHandle; 6]; 3],
    units: [[TextureHandle; 8]; 3],
}

impl GameAssets {
    pub fn load(ctx: &egui::Context) -> Self {
        let menu_reference = load_png(ctx, "menu_reference", include_bytes!("../assets/main_menu_reference.png"));
        let setup_reference = load_png(ctx, "setup_reference", include_bytes!("../assets/setup_reference.png"));
        let lan_reference = load_png(ctx, "lan_reference", include_bytes!("../assets/lan_reference.png"));
        let host_reference = load_png(ctx, "host_reference", include_bytes!("../assets/host_reference.png"));

        let citadels = [
            load_png(ctx, "cit_scifi", include_bytes!("../assets/sprites/citadel_scifi.png")),
            load_png(ctx, "cit_fantasy", include_bytes!("../assets/sprites/citadel_fantasy.png")),
            load_png(ctx, "cit_military", include_bytes!("../assets/sprites/citadel_military.png")),
        ];

        // Order matches TowerKind::index(): [Rapid, Slow, Splash, Tesla, Sniper, Venom]
        let tower_bases = [
            [
                load_png(ctx, "tb_sf_0", include_bytes!("../assets/sprites/tower_scifi_rapid_base.png")),
                load_png(ctx, "tb_sf_1", include_bytes!("../assets/sprites/tower_scifi_slow_base.png")),
                load_png(ctx, "tb_sf_2", include_bytes!("../assets/sprites/tower_scifi_splash_base.png")),
                load_png(ctx, "tb_sf_3", include_bytes!("../assets/sprites/tower_scifi_tesla_base.png")),
                load_png(ctx, "tb_sf_4", include_bytes!("../assets/sprites/tower_scifi_sniper_base.png")),
                load_png(ctx, "tb_sf_5", include_bytes!("../assets/sprites/tower_scifi_venom_base.png")),
            ],
            [
                load_png(ctx, "tb_fn_0", include_bytes!("../assets/sprites/tower_fantasy_rapid_base.png")),
                load_png(ctx, "tb_fn_1", include_bytes!("../assets/sprites/tower_fantasy_slow_base.png")),
                load_png(ctx, "tb_fn_2", include_bytes!("../assets/sprites/tower_fantasy_splash_base.png")),
                load_png(ctx, "tb_fn_3", include_bytes!("../assets/sprites/tower_fantasy_tesla_base.png")),
                load_png(ctx, "tb_fn_4", include_bytes!("../assets/sprites/tower_fantasy_sniper_base.png")),
                load_png(ctx, "tb_fn_5", include_bytes!("../assets/sprites/tower_fantasy_venom_base.png")),
            ],
            [
                load_png(ctx, "tb_ml_0", include_bytes!("../assets/sprites/tower_military_rapid_base.png")),
                load_png(ctx, "tb_ml_1", include_bytes!("../assets/sprites/tower_military_slow_base.png")),
                load_png(ctx, "tb_ml_2", include_bytes!("../assets/sprites/tower_military_splash_base.png")),
                load_png(ctx, "tb_ml_3", include_bytes!("../assets/sprites/tower_military_tesla_base.png")),
                load_png(ctx, "tb_ml_4", include_bytes!("../assets/sprites/tower_military_sniper_base.png")),
                load_png(ctx, "tb_ml_5", include_bytes!("../assets/sprites/tower_military_venom_base.png")),
            ],
        ];

        let tower_turrets = [
            [
                load_png(ctx, "tt_sf_0", include_bytes!("../assets/sprites/tower_scifi_rapid_turret.png")),
                load_png(ctx, "tt_sf_1", include_bytes!("../assets/sprites/tower_scifi_slow_turret.png")),
                load_png(ctx, "tt_sf_2", include_bytes!("../assets/sprites/tower_scifi_splash_turret.png")),
                load_png(ctx, "tt_sf_3", include_bytes!("../assets/sprites/tower_scifi_tesla_turret.png")),
                load_png(ctx, "tt_sf_4", include_bytes!("../assets/sprites/tower_scifi_sniper_turret.png")),
                load_png(ctx, "tt_sf_5", include_bytes!("../assets/sprites/tower_scifi_venom_turret.png")),
            ],
            [
                load_png(ctx, "tt_fn_0", include_bytes!("../assets/sprites/tower_fantasy_rapid_turret.png")),
                load_png(ctx, "tt_fn_1", include_bytes!("../assets/sprites/tower_fantasy_slow_turret.png")),
                load_png(ctx, "tt_fn_2", include_bytes!("../assets/sprites/tower_fantasy_splash_turret.png")),
                load_png(ctx, "tt_fn_3", include_bytes!("../assets/sprites/tower_fantasy_tesla_turret.png")),
                load_png(ctx, "tt_fn_4", include_bytes!("../assets/sprites/tower_fantasy_sniper_turret.png")),
                load_png(ctx, "tt_fn_5", include_bytes!("../assets/sprites/tower_fantasy_venom_turret.png")),
            ],
            [
                load_png(ctx, "tt_ml_0", include_bytes!("../assets/sprites/tower_military_rapid_turret.png")),
                load_png(ctx, "tt_ml_1", include_bytes!("../assets/sprites/tower_military_slow_turret.png")),
                load_png(ctx, "tt_ml_2", include_bytes!("../assets/sprites/tower_military_splash_turret.png")),
                load_png(ctx, "tt_ml_3", include_bytes!("../assets/sprites/tower_military_tesla_turret.png")),
                load_png(ctx, "tt_ml_4", include_bytes!("../assets/sprites/tower_military_sniper_turret.png")),
                load_png(ctx, "tt_ml_5", include_bytes!("../assets/sprites/tower_military_venom_turret.png")),
            ],
        ];

        let tower_icons = [
            [
                load_png(ctx, "ti_sf_0", include_bytes!("../assets/sprites/tower_scifi_rapid_icon.png")),
                load_png(ctx, "ti_sf_1", include_bytes!("../assets/sprites/tower_scifi_slow_icon.png")),
                load_png(ctx, "ti_sf_2", include_bytes!("../assets/sprites/tower_scifi_splash_icon.png")),
                load_png(ctx, "ti_sf_3", include_bytes!("../assets/sprites/tower_scifi_tesla_icon.png")),
                load_png(ctx, "ti_sf_4", include_bytes!("../assets/sprites/tower_scifi_sniper_icon.png")),
                load_png(ctx, "ti_sf_5", include_bytes!("../assets/sprites/tower_scifi_venom_icon.png")),
            ],
            [
                load_png(ctx, "ti_fn_0", include_bytes!("../assets/sprites/tower_fantasy_rapid_icon.png")),
                load_png(ctx, "ti_fn_1", include_bytes!("../assets/sprites/tower_fantasy_slow_icon.png")),
                load_png(ctx, "ti_fn_2", include_bytes!("../assets/sprites/tower_fantasy_splash_icon.png")),
                load_png(ctx, "ti_fn_3", include_bytes!("../assets/sprites/tower_fantasy_tesla_icon.png")),
                load_png(ctx, "ti_fn_4", include_bytes!("../assets/sprites/tower_fantasy_sniper_icon.png")),
                load_png(ctx, "ti_fn_5", include_bytes!("../assets/sprites/tower_fantasy_venom_icon.png")),
            ],
            [
                load_png(ctx, "ti_ml_0", include_bytes!("../assets/sprites/tower_military_rapid_icon.png")),
                load_png(ctx, "ti_ml_1", include_bytes!("../assets/sprites/tower_military_slow_icon.png")),
                load_png(ctx, "ti_ml_2", include_bytes!("../assets/sprites/tower_military_splash_icon.png")),
                load_png(ctx, "ti_ml_3", include_bytes!("../assets/sprites/tower_military_tesla_icon.png")),
                load_png(ctx, "ti_ml_4", include_bytes!("../assets/sprites/tower_military_sniper_icon.png")),
                load_png(ctx, "ti_ml_5", include_bytes!("../assets/sprites/tower_military_venom_icon.png")),
            ],
        ];

        // Order matches UnitKind::index(): [Scout, Soldier, Swarm, Runner, Tank, Healer, Specter, Boss]
        let units = [
            [
                load_png(ctx, "un_sf_0", include_bytes!("../assets/sprites/unit_scifi_scout.png")),
                load_png(ctx, "un_sf_1", include_bytes!("../assets/sprites/unit_scifi_soldier.png")),
                load_png(ctx, "un_sf_2", include_bytes!("../assets/sprites/unit_scifi_swarm.png")),
                load_png(ctx, "un_sf_3", include_bytes!("../assets/sprites/unit_scifi_runner.png")),
                load_png(ctx, "un_sf_4", include_bytes!("../assets/sprites/unit_scifi_tank.png")),
                load_png(ctx, "un_sf_5", include_bytes!("../assets/sprites/unit_scifi_healer.png")),
                load_png(ctx, "un_sf_6", include_bytes!("../assets/sprites/unit_scifi_specter.png")),
                load_png(ctx, "un_sf_7", include_bytes!("../assets/sprites/unit_scifi_boss.png")),
            ],
            [
                load_png(ctx, "un_fn_0", include_bytes!("../assets/sprites/unit_fantasy_scout.png")),
                load_png(ctx, "un_fn_1", include_bytes!("../assets/sprites/unit_fantasy_soldier.png")),
                load_png(ctx, "un_fn_2", include_bytes!("../assets/sprites/unit_fantasy_swarm.png")),
                load_png(ctx, "un_fn_3", include_bytes!("../assets/sprites/unit_fantasy_runner.png")),
                load_png(ctx, "un_fn_4", include_bytes!("../assets/sprites/unit_fantasy_tank.png")),
                load_png(ctx, "un_fn_5", include_bytes!("../assets/sprites/unit_fantasy_healer.png")),
                load_png(ctx, "un_fn_6", include_bytes!("../assets/sprites/unit_fantasy_specter.png")),
                load_png(ctx, "un_fn_7", include_bytes!("../assets/sprites/unit_fantasy_boss.png")),
            ],
            [
                load_png(ctx, "un_ml_0", include_bytes!("../assets/sprites/unit_military_scout.png")),
                load_png(ctx, "un_ml_1", include_bytes!("../assets/sprites/unit_military_soldier.png")),
                load_png(ctx, "un_ml_2", include_bytes!("../assets/sprites/unit_military_swarm.png")),
                load_png(ctx, "un_ml_3", include_bytes!("../assets/sprites/unit_military_runner.png")),
                load_png(ctx, "un_ml_4", include_bytes!("../assets/sprites/unit_military_tank.png")),
                load_png(ctx, "un_ml_5", include_bytes!("../assets/sprites/unit_military_healer.png")),
                load_png(ctx, "un_ml_6", include_bytes!("../assets/sprites/unit_military_specter.png")),
                load_png(ctx, "un_ml_7", include_bytes!("../assets/sprites/unit_military_boss.png")),
            ],
        ];

        Self {
            menu_reference,
            setup_reference,
            lan_reference,
            host_reference,
            citadels,
            tower_bases,
            tower_turrets,
            tower_icons,
            units,
        }
    }

    pub fn citadel(&self, theme: VisualTheme) -> &TextureHandle {
        &self.citadels[theme_idx(theme)]
    }

    pub fn tower_base(&self, theme: VisualTheme, kind: TowerKind) -> &TextureHandle {
        &self.tower_bases[theme_idx(theme)][kind.index()]
    }

    pub fn tower_turret(&self, theme: VisualTheme, kind: TowerKind) -> &TextureHandle {
        &self.tower_turrets[theme_idx(theme)][kind.index()]
    }

    pub fn tower_icon(&self, theme: VisualTheme, kind: TowerKind) -> &TextureHandle {
        &self.tower_icons[theme_idx(theme)][kind.index()]
    }

    pub fn unit_sprite(&self, theme: VisualTheme, kind: UnitKind) -> &TextureHandle {
        &self.units[theme_idx(theme)][kind.index()]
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
    let img = image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
        .expect("embedded PNG asset should decode")
        .to_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    let color_image = ColorImage::from_rgba_unmultiplied(size, img.as_raw());
    ctx.load_texture(name, color_image, TextureOptions::LINEAR)
}
