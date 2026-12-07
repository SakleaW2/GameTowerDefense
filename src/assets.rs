use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};

use crate::model::{TowerKind, UnitKind};
use crate::theme::VisualTheme;

pub struct GameAssets {
    iso_citadels: [TextureHandle; 3],
    iso_portals: [TextureHandle; 3],
    iso_towers: [[TextureHandle; 6]; 3],
    iso_tower_sheets: [[TextureHandle; 6]; 3],
    tower_level_icons: [[[TextureHandle; 4]; 6]; 3],
    tower_level_sheets: [[[TextureHandle; 4]; 6]; 3],
    iso_farm_sheets: [TextureHandle; 3],
    iso_units: [[TextureHandle; 9]; 3],
    pub props: [[TextureHandle; 3]; 3],
    pub tex_terrain: [TextureHandle; 3],
    pub tex_road: [TextureHandle; 3],
    pub tex_cliff: [TextureHandle; 3],
    pub bg_menu_space: TextureHandle,
    pub art_modes: [TextureHandle; 6],
    pub art_themes: [TextureHandle; 3],
    #[allow(dead_code)]
    pub art_map: TextureHandle,
    pub avatar: TextureHandle,
    pub epoch_orbs: [TextureHandle; 3],
    pub logo_crest: TextureHandle,
}

impl GameAssets {
    pub fn load(ctx: &egui::Context) -> Self {
        let iso_citadels = [
            load_png(ctx, "iso_cit_scifi", include_bytes!("../assets/iso/citadel_scifi.png")),
            load_png(ctx, "iso_cit_fantasy", include_bytes!("../assets/iso/citadel_fantasy.png")),
            load_png(ctx, "iso_cit_military", include_bytes!("../assets/iso/citadel_military.png")),
        ];

        let iso_portals = [
            load_png(ctx, "iso_prt_scifi", include_bytes!("../assets/iso/portal_scifi.png")),
            load_png(ctx, "iso_prt_fantasy", include_bytes!("../assets/iso/portal_fantasy.png")),
            load_png(ctx, "iso_prt_military", include_bytes!("../assets/iso/portal_military.png")),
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

        // 32-angle Blender PBR rotating turret sheets (8x4 grid, 160x160 cells)
        let iso_tower_sheets = [
            [
                load_png(ctx, "iso_tw_sf_0_sh", include_bytes!("../assets/iso/tower_scifi_rapid_sheet.png")),
                load_png(ctx, "iso_tw_sf_1_sh", include_bytes!("../assets/iso/tower_scifi_slow_sheet.png")),
                load_png(ctx, "iso_tw_sf_2_sh", include_bytes!("../assets/iso/tower_scifi_splash_sheet.png")),
                load_png(ctx, "iso_tw_sf_3_sh", include_bytes!("../assets/iso/tower_scifi_tesla_sheet.png")),
                load_png(ctx, "iso_tw_sf_4_sh", include_bytes!("../assets/iso/tower_scifi_sniper_sheet.png")),
                load_png(ctx, "iso_tw_sf_5_sh", include_bytes!("../assets/iso/tower_scifi_venom_sheet.png")),
            ],
            [
                load_png(ctx, "iso_tw_fn_0_sh", include_bytes!("../assets/iso/tower_fantasy_rapid_sheet.png")),
                load_png(ctx, "iso_tw_fn_1_sh", include_bytes!("../assets/iso/tower_fantasy_slow_sheet.png")),
                load_png(ctx, "iso_tw_fn_2_sh", include_bytes!("../assets/iso/tower_fantasy_splash_sheet.png")),
                load_png(ctx, "iso_tw_fn_3_sh", include_bytes!("../assets/iso/tower_fantasy_tesla_sheet.png")),
                load_png(ctx, "iso_tw_fn_4_sh", include_bytes!("../assets/iso/tower_fantasy_sniper_sheet.png")),
                load_png(ctx, "iso_tw_fn_5_sh", include_bytes!("../assets/iso/tower_fantasy_venom_sheet.png")),
            ],
            [
                load_png(ctx, "iso_tw_ml_0_sh", include_bytes!("../assets/iso/tower_military_rapid_sheet.png")),
                load_png(ctx, "iso_tw_ml_1_sh", include_bytes!("../assets/iso/tower_military_slow_sheet.png")),
                load_png(ctx, "iso_tw_ml_2_sh", include_bytes!("../assets/iso/tower_military_splash_sheet.png")),
                load_png(ctx, "iso_tw_ml_3_sh", include_bytes!("../assets/iso/tower_military_tesla_sheet.png")),
                load_png(ctx, "iso_tw_ml_4_sh", include_bytes!("../assets/iso/tower_military_sniper_sheet.png")),
                load_png(ctx, "iso_tw_ml_5_sh", include_bytes!("../assets/iso/tower_military_venom_sheet.png")),
            ],
        ];

        // Progressive Clash-of-Clans visual upgrades across all 3 epochs (Lv.2..Lv.5; Lv.1 uses iso_towers / iso_tower_sheets)
        let tower_level_icons = [
            // 0 = SciFi (2077)
            [
                [
                    load_png(ctx, "iso_tw_sf_0_lv2", include_bytes!("../assets/iso/tower_scifi_rapid_lv2.png")),
                    load_png(ctx, "iso_tw_sf_0_lv3", include_bytes!("../assets/iso/tower_scifi_rapid_lv3.png")),
                    load_png(ctx, "iso_tw_sf_0_lv4", include_bytes!("../assets/iso/tower_scifi_rapid_lv4.png")),
                    load_png(ctx, "iso_tw_sf_0_lv5", include_bytes!("../assets/iso/tower_scifi_rapid_lv5.png")),
                ],
                [
                    load_png(ctx, "iso_tw_sf_1_lv2", include_bytes!("../assets/iso/tower_scifi_slow_lv2.png")),
                    load_png(ctx, "iso_tw_sf_1_lv3", include_bytes!("../assets/iso/tower_scifi_slow_lv3.png")),
                    load_png(ctx, "iso_tw_sf_1_lv4", include_bytes!("../assets/iso/tower_scifi_slow_lv4.png")),
                    load_png(ctx, "iso_tw_sf_1_lv5", include_bytes!("../assets/iso/tower_scifi_slow_lv5.png")),
                ],
                [
                    load_png(ctx, "iso_tw_sf_2_lv2", include_bytes!("../assets/iso/tower_scifi_splash_lv2.png")),
                    load_png(ctx, "iso_tw_sf_2_lv3", include_bytes!("../assets/iso/tower_scifi_splash_lv3.png")),
                    load_png(ctx, "iso_tw_sf_2_lv4", include_bytes!("../assets/iso/tower_scifi_splash_lv4.png")),
                    load_png(ctx, "iso_tw_sf_2_lv5", include_bytes!("../assets/iso/tower_scifi_splash_lv5.png")),
                ],
                [
                    load_png(ctx, "iso_tw_sf_3_lv2", include_bytes!("../assets/iso/tower_scifi_tesla_lv2.png")),
                    load_png(ctx, "iso_tw_sf_3_lv3", include_bytes!("../assets/iso/tower_scifi_tesla_lv3.png")),
                    load_png(ctx, "iso_tw_sf_3_lv4", include_bytes!("../assets/iso/tower_scifi_tesla_lv4.png")),
                    load_png(ctx, "iso_tw_sf_3_lv5", include_bytes!("../assets/iso/tower_scifi_tesla_lv5.png")),
                ],
                [
                    load_png(ctx, "iso_tw_sf_4_lv2", include_bytes!("../assets/iso/tower_scifi_sniper_lv2.png")),
                    load_png(ctx, "iso_tw_sf_4_lv3", include_bytes!("../assets/iso/tower_scifi_sniper_lv3.png")),
                    load_png(ctx, "iso_tw_sf_4_lv4", include_bytes!("../assets/iso/tower_scifi_sniper_lv4.png")),
                    load_png(ctx, "iso_tw_sf_4_lv5", include_bytes!("../assets/iso/tower_scifi_sniper_lv5.png")),
                ],
                [
                    load_png(ctx, "iso_tw_sf_5_lv2", include_bytes!("../assets/iso/tower_scifi_venom_lv2.png")),
                    load_png(ctx, "iso_tw_sf_5_lv3", include_bytes!("../assets/iso/tower_scifi_venom_lv3.png")),
                    load_png(ctx, "iso_tw_sf_5_lv4", include_bytes!("../assets/iso/tower_scifi_venom_lv4.png")),
                    load_png(ctx, "iso_tw_sf_5_lv5", include_bytes!("../assets/iso/tower_scifi_venom_lv5.png")),
                ],
            ],
            // 1 = Fantasy (1500)
            [
                [
                    load_png(ctx, "iso_tw_fn_0_lv2", include_bytes!("../assets/iso/tower_fantasy_rapid_lv2.png")),
                    load_png(ctx, "iso_tw_fn_0_lv3", include_bytes!("../assets/iso/tower_fantasy_rapid_lv3.png")),
                    load_png(ctx, "iso_tw_fn_0_lv4", include_bytes!("../assets/iso/tower_fantasy_rapid_lv4.png")),
                    load_png(ctx, "iso_tw_fn_0_lv5", include_bytes!("../assets/iso/tower_fantasy_rapid_lv5.png")),
                ],
                [
                    load_png(ctx, "iso_tw_fn_1_lv2", include_bytes!("../assets/iso/tower_fantasy_slow_lv2.png")),
                    load_png(ctx, "iso_tw_fn_1_lv3", include_bytes!("../assets/iso/tower_fantasy_slow_lv3.png")),
                    load_png(ctx, "iso_tw_fn_1_lv4", include_bytes!("../assets/iso/tower_fantasy_slow_lv4.png")),
                    load_png(ctx, "iso_tw_fn_1_lv5", include_bytes!("../assets/iso/tower_fantasy_slow_lv5.png")),
                ],
                [
                    load_png(ctx, "iso_tw_fn_2_lv2", include_bytes!("../assets/iso/tower_fantasy_splash_lv2.png")),
                    load_png(ctx, "iso_tw_fn_2_lv3", include_bytes!("../assets/iso/tower_fantasy_splash_lv3.png")),
                    load_png(ctx, "iso_tw_fn_2_lv4", include_bytes!("../assets/iso/tower_fantasy_splash_lv4.png")),
                    load_png(ctx, "iso_tw_fn_2_lv5", include_bytes!("../assets/iso/tower_fantasy_splash_lv5.png")),
                ],
                [
                    load_png(ctx, "iso_tw_fn_3_lv2", include_bytes!("../assets/iso/tower_fantasy_tesla_lv2.png")),
                    load_png(ctx, "iso_tw_fn_3_lv3", include_bytes!("../assets/iso/tower_fantasy_tesla_lv3.png")),
                    load_png(ctx, "iso_tw_fn_3_lv4", include_bytes!("../assets/iso/tower_fantasy_tesla_lv4.png")),
                    load_png(ctx, "iso_tw_fn_3_lv5", include_bytes!("../assets/iso/tower_fantasy_tesla_lv5.png")),
                ],
                [
                    load_png(ctx, "iso_tw_fn_4_lv2", include_bytes!("../assets/iso/tower_fantasy_sniper_lv2.png")),
                    load_png(ctx, "iso_tw_fn_4_lv3", include_bytes!("../assets/iso/tower_fantasy_sniper_lv3.png")),
                    load_png(ctx, "iso_tw_fn_4_lv4", include_bytes!("../assets/iso/tower_fantasy_sniper_lv4.png")),
                    load_png(ctx, "iso_tw_fn_4_lv5", include_bytes!("../assets/iso/tower_fantasy_sniper_lv5.png")),
                ],
                [
                    load_png(ctx, "iso_tw_fn_5_lv2", include_bytes!("../assets/iso/tower_fantasy_venom_lv2.png")),
                    load_png(ctx, "iso_tw_fn_5_lv3", include_bytes!("../assets/iso/tower_fantasy_venom_lv3.png")),
                    load_png(ctx, "iso_tw_fn_5_lv4", include_bytes!("../assets/iso/tower_fantasy_venom_lv4.png")),
                    load_png(ctx, "iso_tw_fn_5_lv5", include_bytes!("../assets/iso/tower_fantasy_venom_lv5.png")),
                ],
            ],
            // 2 = Military (2026)
            [
                [
                    load_png(ctx, "iso_tw_ml_0_lv2", include_bytes!("../assets/iso/tower_military_rapid_lv2.png")),
                    load_png(ctx, "iso_tw_ml_0_lv3", include_bytes!("../assets/iso/tower_military_rapid_lv3.png")),
                    load_png(ctx, "iso_tw_ml_0_lv4", include_bytes!("../assets/iso/tower_military_rapid_lv4.png")),
                    load_png(ctx, "iso_tw_ml_0_lv5", include_bytes!("../assets/iso/tower_military_rapid_lv5.png")),
                ],
                [
                    load_png(ctx, "iso_tw_ml_1_lv2", include_bytes!("../assets/iso/tower_military_slow_lv2.png")),
                    load_png(ctx, "iso_tw_ml_1_lv3", include_bytes!("../assets/iso/tower_military_slow_lv3.png")),
                    load_png(ctx, "iso_tw_ml_1_lv4", include_bytes!("../assets/iso/tower_military_slow_lv4.png")),
                    load_png(ctx, "iso_tw_ml_1_lv5", include_bytes!("../assets/iso/tower_military_slow_lv5.png")),
                ],
                [
                    load_png(ctx, "iso_tw_ml_2_lv2", include_bytes!("../assets/iso/tower_military_splash_lv2.png")),
                    load_png(ctx, "iso_tw_ml_2_lv3", include_bytes!("../assets/iso/tower_military_splash_lv3.png")),
                    load_png(ctx, "iso_tw_ml_2_lv4", include_bytes!("../assets/iso/tower_military_splash_lv4.png")),
                    load_png(ctx, "iso_tw_ml_2_lv5", include_bytes!("../assets/iso/tower_military_splash_lv5.png")),
                ],
                [
                    load_png(ctx, "iso_tw_ml_3_lv2", include_bytes!("../assets/iso/tower_military_tesla_lv2.png")),
                    load_png(ctx, "iso_tw_ml_3_lv3", include_bytes!("../assets/iso/tower_military_tesla_lv3.png")),
                    load_png(ctx, "iso_tw_ml_3_lv4", include_bytes!("../assets/iso/tower_military_tesla_lv4.png")),
                    load_png(ctx, "iso_tw_ml_3_lv5", include_bytes!("../assets/iso/tower_military_tesla_lv5.png")),
                ],
                [
                    load_png(ctx, "iso_tw_ml_4_lv2", include_bytes!("../assets/iso/tower_military_sniper_lv2.png")),
                    load_png(ctx, "iso_tw_ml_4_lv3", include_bytes!("../assets/iso/tower_military_sniper_lv3.png")),
                    load_png(ctx, "iso_tw_ml_4_lv4", include_bytes!("../assets/iso/tower_military_sniper_lv4.png")),
                    load_png(ctx, "iso_tw_ml_4_lv5", include_bytes!("../assets/iso/tower_military_sniper_lv5.png")),
                ],
                [
                    load_png(ctx, "iso_tw_ml_5_lv2", include_bytes!("../assets/iso/tower_military_venom_lv2.png")),
                    load_png(ctx, "iso_tw_ml_5_lv3", include_bytes!("../assets/iso/tower_military_venom_lv3.png")),
                    load_png(ctx, "iso_tw_ml_5_lv4", include_bytes!("../assets/iso/tower_military_venom_lv4.png")),
                    load_png(ctx, "iso_tw_ml_5_lv5", include_bytes!("../assets/iso/tower_military_venom_lv5.png")),
                ],
            ],
        ];
        let tower_level_sheets = [
            // 0 = SciFi (2077)
            [
                [
                    load_png(ctx, "iso_tw_sf_0_lv2_sh", include_bytes!("../assets/iso/tower_scifi_rapid_lv2_sheet.png")),
                    load_png(ctx, "iso_tw_sf_0_lv3_sh", include_bytes!("../assets/iso/tower_scifi_rapid_lv3_sheet.png")),
                    load_png(ctx, "iso_tw_sf_0_lv4_sh", include_bytes!("../assets/iso/tower_scifi_rapid_lv4_sheet.png")),
                    load_png(ctx, "iso_tw_sf_0_lv5_sh", include_bytes!("../assets/iso/tower_scifi_rapid_lv5_sheet.png")),
                ],
                [
                    load_png(ctx, "iso_tw_sf_1_lv2_sh", include_bytes!("../assets/iso/tower_scifi_slow_lv2_sheet.png")),
                    load_png(ctx, "iso_tw_sf_1_lv3_sh", include_bytes!("../assets/iso/tower_scifi_slow_lv3_sheet.png")),
                    load_png(ctx, "iso_tw_sf_1_lv4_sh", include_bytes!("../assets/iso/tower_scifi_slow_lv4_sheet.png")),
                    load_png(ctx, "iso_tw_sf_1_lv5_sh", include_bytes!("../assets/iso/tower_scifi_slow_lv5_sheet.png")),
                ],
                [
                    load_png(ctx, "iso_tw_sf_2_lv2_sh", include_bytes!("../assets/iso/tower_scifi_splash_lv2_sheet.png")),
                    load_png(ctx, "iso_tw_sf_2_lv3_sh", include_bytes!("../assets/iso/tower_scifi_splash_lv3_sheet.png")),
                    load_png(ctx, "iso_tw_sf_2_lv4_sh", include_bytes!("../assets/iso/tower_scifi_splash_lv4_sheet.png")),
                    load_png(ctx, "iso_tw_sf_2_lv5_sh", include_bytes!("../assets/iso/tower_scifi_splash_lv5_sheet.png")),
                ],
                [
                    load_png(ctx, "iso_tw_sf_3_lv2_sh", include_bytes!("../assets/iso/tower_scifi_tesla_lv2_sheet.png")),
                    load_png(ctx, "iso_tw_sf_3_lv3_sh", include_bytes!("../assets/iso/tower_scifi_tesla_lv3_sheet.png")),
                    load_png(ctx, "iso_tw_sf_3_lv4_sh", include_bytes!("../assets/iso/tower_scifi_tesla_lv4_sheet.png")),
                    load_png(ctx, "iso_tw_sf_3_lv5_sh", include_bytes!("../assets/iso/tower_scifi_tesla_lv5_sheet.png")),
                ],
                [
                    load_png(ctx, "iso_tw_sf_4_lv2_sh", include_bytes!("../assets/iso/tower_scifi_sniper_lv2_sheet.png")),
                    load_png(ctx, "iso_tw_sf_4_lv3_sh", include_bytes!("../assets/iso/tower_scifi_sniper_lv3_sheet.png")),
                    load_png(ctx, "iso_tw_sf_4_lv4_sh", include_bytes!("../assets/iso/tower_scifi_sniper_lv4_sheet.png")),
                    load_png(ctx, "iso_tw_sf_4_lv5_sh", include_bytes!("../assets/iso/tower_scifi_sniper_lv5_sheet.png")),
                ],
                [
                    load_png(ctx, "iso_tw_sf_5_lv2_sh", include_bytes!("../assets/iso/tower_scifi_venom_lv2_sheet.png")),
                    load_png(ctx, "iso_tw_sf_5_lv3_sh", include_bytes!("../assets/iso/tower_scifi_venom_lv3_sheet.png")),
                    load_png(ctx, "iso_tw_sf_5_lv4_sh", include_bytes!("../assets/iso/tower_scifi_venom_lv4_sheet.png")),
                    load_png(ctx, "iso_tw_sf_5_lv5_sh", include_bytes!("../assets/iso/tower_scifi_venom_lv5_sheet.png")),
                ],
            ],
            // 1 = Fantasy (1500)
            [
                [
                    load_png(ctx, "iso_tw_fn_0_lv2_sh", include_bytes!("../assets/iso/tower_fantasy_rapid_lv2_sheet.png")),
                    load_png(ctx, "iso_tw_fn_0_lv3_sh", include_bytes!("../assets/iso/tower_fantasy_rapid_lv3_sheet.png")),
                    load_png(ctx, "iso_tw_fn_0_lv4_sh", include_bytes!("../assets/iso/tower_fantasy_rapid_lv4_sheet.png")),
                    load_png(ctx, "iso_tw_fn_0_lv5_sh", include_bytes!("../assets/iso/tower_fantasy_rapid_lv5_sheet.png")),
                ],
                [
                    load_png(ctx, "iso_tw_fn_1_lv2_sh", include_bytes!("../assets/iso/tower_fantasy_slow_lv2_sheet.png")),
                    load_png(ctx, "iso_tw_fn_1_lv3_sh", include_bytes!("../assets/iso/tower_fantasy_slow_lv3_sheet.png")),
                    load_png(ctx, "iso_tw_fn_1_lv4_sh", include_bytes!("../assets/iso/tower_fantasy_slow_lv4_sheet.png")),
                    load_png(ctx, "iso_tw_fn_1_lv5_sh", include_bytes!("../assets/iso/tower_fantasy_slow_lv5_sheet.png")),
                ],
                [
                    load_png(ctx, "iso_tw_fn_2_lv2_sh", include_bytes!("../assets/iso/tower_fantasy_splash_lv2_sheet.png")),
                    load_png(ctx, "iso_tw_fn_2_lv3_sh", include_bytes!("../assets/iso/tower_fantasy_splash_lv3_sheet.png")),
                    load_png(ctx, "iso_tw_fn_2_lv4_sh", include_bytes!("../assets/iso/tower_fantasy_splash_lv4_sheet.png")),
                    load_png(ctx, "iso_tw_fn_2_lv5_sh", include_bytes!("../assets/iso/tower_fantasy_splash_lv5_sheet.png")),
                ],
                [
                    load_png(ctx, "iso_tw_fn_3_lv2_sh", include_bytes!("../assets/iso/tower_fantasy_tesla_lv2_sheet.png")),
                    load_png(ctx, "iso_tw_fn_3_lv3_sh", include_bytes!("../assets/iso/tower_fantasy_tesla_lv3_sheet.png")),
                    load_png(ctx, "iso_tw_fn_3_lv4_sh", include_bytes!("../assets/iso/tower_fantasy_tesla_lv4_sheet.png")),
                    load_png(ctx, "iso_tw_fn_3_lv5_sh", include_bytes!("../assets/iso/tower_fantasy_tesla_lv5_sheet.png")),
                ],
                [
                    load_png(ctx, "iso_tw_fn_4_lv2_sh", include_bytes!("../assets/iso/tower_fantasy_sniper_lv2_sheet.png")),
                    load_png(ctx, "iso_tw_fn_4_lv3_sh", include_bytes!("../assets/iso/tower_fantasy_sniper_lv3_sheet.png")),
                    load_png(ctx, "iso_tw_fn_4_lv4_sh", include_bytes!("../assets/iso/tower_fantasy_sniper_lv4_sheet.png")),
                    load_png(ctx, "iso_tw_fn_4_lv5_sh", include_bytes!("../assets/iso/tower_fantasy_sniper_lv5_sheet.png")),
                ],
                [
                    load_png(ctx, "iso_tw_fn_5_lv2_sh", include_bytes!("../assets/iso/tower_fantasy_venom_lv2_sheet.png")),
                    load_png(ctx, "iso_tw_fn_5_lv3_sh", include_bytes!("../assets/iso/tower_fantasy_venom_lv3_sheet.png")),
                    load_png(ctx, "iso_tw_fn_5_lv4_sh", include_bytes!("../assets/iso/tower_fantasy_venom_lv4_sheet.png")),
                    load_png(ctx, "iso_tw_fn_5_lv5_sh", include_bytes!("../assets/iso/tower_fantasy_venom_lv5_sheet.png")),
                ],
            ],
            // 2 = Military (2026)
            [
                [
                    load_png(ctx, "iso_tw_ml_0_lv2_sh", include_bytes!("../assets/iso/tower_military_rapid_lv2_sheet.png")),
                    load_png(ctx, "iso_tw_ml_0_lv3_sh", include_bytes!("../assets/iso/tower_military_rapid_lv3_sheet.png")),
                    load_png(ctx, "iso_tw_ml_0_lv4_sh", include_bytes!("../assets/iso/tower_military_rapid_lv4_sheet.png")),
                    load_png(ctx, "iso_tw_ml_0_lv5_sh", include_bytes!("../assets/iso/tower_military_rapid_lv5_sheet.png")),
                ],
                [
                    load_png(ctx, "iso_tw_ml_1_lv2_sh", include_bytes!("../assets/iso/tower_military_slow_lv2_sheet.png")),
                    load_png(ctx, "iso_tw_ml_1_lv3_sh", include_bytes!("../assets/iso/tower_military_slow_lv3_sheet.png")),
                    load_png(ctx, "iso_tw_ml_1_lv4_sh", include_bytes!("../assets/iso/tower_military_slow_lv4_sheet.png")),
                    load_png(ctx, "iso_tw_ml_1_lv5_sh", include_bytes!("../assets/iso/tower_military_slow_lv5_sheet.png")),
                ],
                [
                    load_png(ctx, "iso_tw_ml_2_lv2_sh", include_bytes!("../assets/iso/tower_military_splash_lv2_sheet.png")),
                    load_png(ctx, "iso_tw_ml_2_lv3_sh", include_bytes!("../assets/iso/tower_military_splash_lv3_sheet.png")),
                    load_png(ctx, "iso_tw_ml_2_lv4_sh", include_bytes!("../assets/iso/tower_military_splash_lv4_sheet.png")),
                    load_png(ctx, "iso_tw_ml_2_lv5_sh", include_bytes!("../assets/iso/tower_military_splash_lv5_sheet.png")),
                ],
                [
                    load_png(ctx, "iso_tw_ml_3_lv2_sh", include_bytes!("../assets/iso/tower_military_tesla_lv2_sheet.png")),
                    load_png(ctx, "iso_tw_ml_3_lv3_sh", include_bytes!("../assets/iso/tower_military_tesla_lv3_sheet.png")),
                    load_png(ctx, "iso_tw_ml_3_lv4_sh", include_bytes!("../assets/iso/tower_military_tesla_lv4_sheet.png")),
                    load_png(ctx, "iso_tw_ml_3_lv5_sh", include_bytes!("../assets/iso/tower_military_tesla_lv5_sheet.png")),
                ],
                [
                    load_png(ctx, "iso_tw_ml_4_lv2_sh", include_bytes!("../assets/iso/tower_military_sniper_lv2_sheet.png")),
                    load_png(ctx, "iso_tw_ml_4_lv3_sh", include_bytes!("../assets/iso/tower_military_sniper_lv3_sheet.png")),
                    load_png(ctx, "iso_tw_ml_4_lv4_sh", include_bytes!("../assets/iso/tower_military_sniper_lv4_sheet.png")),
                    load_png(ctx, "iso_tw_ml_4_lv5_sh", include_bytes!("../assets/iso/tower_military_sniper_lv5_sheet.png")),
                ],
                [
                    load_png(ctx, "iso_tw_ml_5_lv2_sh", include_bytes!("../assets/iso/tower_military_venom_lv2_sheet.png")),
                    load_png(ctx, "iso_tw_ml_5_lv3_sh", include_bytes!("../assets/iso/tower_military_venom_lv3_sheet.png")),
                    load_png(ctx, "iso_tw_ml_5_lv4_sh", include_bytes!("../assets/iso/tower_military_venom_lv4_sheet.png")),
                    load_png(ctx, "iso_tw_ml_5_lv5_sh", include_bytes!("../assets/iso/tower_military_venom_lv5_sheet.png")),
                ],
            ],
        ];

        // 5-tier Blender PBR Farm sheets (5x1 horizontal strip: Lv I..V)
        let iso_farm_sheets = [
            load_png(ctx, "iso_farm_sf", include_bytes!("../assets/iso/farm_scifi_sheet.png")),
            load_png(ctx, "iso_farm_fn", include_bytes!("../assets/iso/farm_fantasy_sheet.png")),
            load_png(ctx, "iso_farm_ml", include_bytes!("../assets/iso/farm_military_sheet.png")),
        ];

        // Order matches UnitKind::index(): [Scout, Soldier, Swarm, Runner, Tank, Healer, Specter, Boss, Overlord]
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
                load_png(ctx, "iso_un_sf_8", include_bytes!("../assets/iso/unit_scifi_overlord.png")),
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
                load_png(ctx, "iso_un_fn_8", include_bytes!("../assets/iso/unit_fantasy_overlord.png")),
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
                load_png(ctx, "iso_un_ml_8", include_bytes!("../assets/iso/unit_military_overlord.png")),
            ],
        ];

        let props = [
            [
                load_png(ctx, "prop_sf_1", include_bytes!("../assets/iso/prop_scifi_1.png")),
                load_png(ctx, "prop_sf_2", include_bytes!("../assets/iso/prop_scifi_2.png")),
                load_png(ctx, "prop_sf_3", include_bytes!("../assets/iso/prop_scifi_3.png")),
            ],
            [
                load_png(ctx, "prop_pine_1", include_bytes!("../assets/iso/prop_pine_1.png")),
                load_png(ctx, "prop_pine_2", include_bytes!("../assets/iso/prop_pine_2.png")),
                load_png(ctx, "prop_pine_3", include_bytes!("../assets/iso/prop_pine_3.png")),
            ],
            [
                load_png(ctx, "prop_ml_1", include_bytes!("../assets/iso/prop_military_1.png")),
                load_png(ctx, "prop_ml_2", include_bytes!("../assets/iso/prop_military_2.png")),
                load_png(ctx, "prop_ml_3", include_bytes!("../assets/iso/prop_military_3.png")),
            ],
        ];

        let tex_terrain = [
            load_png_repeat(ctx, "tex_ground_sf", include_bytes!("../assets/iso/tex_ground_scifi.png")),
            load_png_repeat(ctx, "tex_grass_fn", include_bytes!("../assets/iso/tex_grass.png")),
            load_png_repeat(ctx, "tex_ground_ml", include_bytes!("../assets/iso/tex_ground_military.png")),
        ];
        let tex_road = [
            load_png_repeat(ctx, "tex_road_sf", include_bytes!("../assets/iso/tex_road_scifi.png")),
            load_png_repeat(ctx, "tex_road_fn", include_bytes!("../assets/iso/tex_road.png")),
            load_png_repeat(ctx, "tex_road_ml", include_bytes!("../assets/iso/tex_road_military.png")),
        ];
        let tex_cliff = [
            load_png_repeat(ctx, "tex_cliff_sf", include_bytes!("../assets/iso/tex_cliff_scifi.png")),
            load_png_repeat(ctx, "tex_cliff_fn", include_bytes!("../assets/iso/tex_cliff.png")),
            load_png_repeat(ctx, "tex_cliff_ml", include_bytes!("../assets/iso/tex_cliff_military.png")),
        ];

        let bg_menu_space = load_png(
            ctx,
            "bg_menu_space",
            include_bytes!("../assets/iso/bg_menu_space.png"),
        );

        let art_modes = [
            load_png(ctx, "art_mode_0", include_bytes!("../assets/iso/art_mode_0.png")),
            load_png(ctx, "art_mode_1", include_bytes!("../assets/iso/art_mode_1.png")),
            load_png(ctx, "art_mode_2", include_bytes!("../assets/iso/art_mode_2.png")),
            load_png(ctx, "art_mode_3", include_bytes!("../assets/iso/art_mode_3.png")),
            load_png(ctx, "art_mode_4", include_bytes!("../assets/iso/art_mode_4.png")),
            load_png(ctx, "art_mode_5", include_bytes!("../assets/iso/art_mode_5.png")),
        ];
        let art_themes = [
            load_png(ctx, "art_theme_0", include_bytes!("../assets/iso/art_theme_0.png")),
            load_png(ctx, "art_theme_1", include_bytes!("../assets/iso/art_theme_1.png")),
            load_png(ctx, "art_theme_2", include_bytes!("../assets/iso/art_theme_2.png")),
        ];
        let art_map = load_png(ctx, "art_map", include_bytes!("../assets/iso/art_map.png"));
        let avatar = load_png(ctx, "avatar", include_bytes!("../assets/iso/avatar.png"));
        let epoch_orbs = [
            load_png(ctx, "epoch_1500", include_bytes!("../assets/iso/epoch_1500.png")),
            load_png(ctx, "epoch_2026", include_bytes!("../assets/iso/epoch_2026.png")),
            load_png(ctx, "epoch_2077", include_bytes!("../assets/iso/epoch_2077.png")),
        ];
        let logo_crest = load_png(
            ctx,
            "logo_bastion_crest",
            include_bytes!("../assets/iso/logo_bastion_crest.png"),
        );

        Self {
            iso_citadels,
            iso_portals,
            iso_towers,
            iso_tower_sheets,
            tower_level_icons,
            tower_level_sheets,
            iso_farm_sheets,
            iso_units,
            props,
            tex_terrain,
            tex_road,
            tex_cliff,
            bg_menu_space,
            art_modes,
            art_themes,
            art_map,
            avatar,
            epoch_orbs,
            logo_crest,
        }
    }

    pub fn theme_art(&self, theme: VisualTheme) -> &TextureHandle {
        match theme {
            VisualTheme::SciFi => &self.art_themes[0],
            VisualTheme::Fantasy => &self.art_themes[1],
            VisualTheme::Military => &self.art_themes[2],
        }
    }

    pub fn epoch_orb(&self, theme: VisualTheme) -> &TextureHandle {
        &self.epoch_orbs[theme.epoch_index()]
    }

    pub fn citadel(&self, theme: VisualTheme) -> &TextureHandle {
        &self.iso_citadels[theme_idx(theme)]
    }

    pub fn portal(&self, theme: VisualTheme) -> &TextureHandle {
        &self.iso_portals[theme_idx(theme)]
    }

    pub fn iso_tower(&self, theme: VisualTheme, kind: TowerKind) -> &TextureHandle {
        &self.iso_towers[theme_idx(theme)][kind.index()]
    }

    pub fn iso_tower_sheet(&self, theme: VisualTheme, kind: TowerKind) -> &TextureHandle {
        &self.iso_tower_sheets[theme_idx(theme)][kind.index()]
    }

    pub fn iso_tower_sheet_for_level(&self, theme: VisualTheme, kind: TowerKind, level: u8) -> &TextureHandle {
        if level >= 2 {
            let idx = (level.min(5) - 2) as usize;
            &self.tower_level_sheets[theme_idx(theme)][kind.index()][idx]
        } else {
            self.iso_tower_sheet(theme, kind)
        }
    }

    pub fn tower_icon(&self, theme: VisualTheme, kind: TowerKind) -> &TextureHandle {
        &self.iso_towers[theme_idx(theme)][kind.index()]
    }

    pub fn tower_icon_for_level(&self, theme: VisualTheme, kind: TowerKind, level: u8) -> &TextureHandle {
        if level >= 2 {
            let idx = (level.min(5) - 2) as usize;
            &self.tower_level_icons[theme_idx(theme)][kind.index()][idx]
        } else {
            self.tower_icon(theme, kind)
        }
    }

    pub fn farm_sheet(&self, theme: VisualTheme) -> &TextureHandle {
        &self.iso_farm_sheets[theme_idx(theme)]
    }

    pub fn farm_uv(level: u8) -> egui::Rect {
        let idx = (level.clamp(1, 5) - 1) as f32;
        egui::Rect::from_min_max(
            egui::Pos2::new(idx / 5.0, 0.0),
            egui::Pos2::new((idx + 1.0) / 5.0, 1.0),
        )
    }

    pub fn unit_sprite(&self, theme: VisualTheme, kind: UnitKind) -> &TextureHandle {
        &self.iso_units[theme_idx(theme)][kind.index()]
    }

    pub fn props_for(&self, theme: VisualTheme) -> &[TextureHandle; 3] {
        &self.props[theme_idx(theme)]
    }

    pub fn terrain_tex(&self, theme: VisualTheme) -> &TextureHandle {
        &self.tex_terrain[theme_idx(theme)]
    }

    pub fn road_tex(&self, theme: VisualTheme) -> &TextureHandle {
        &self.tex_road[theme_idx(theme)]
    }

    pub fn cliff_tex(&self, theme: VisualTheme) -> &TextureHandle {
        &self.tex_cliff[theme_idx(theme)]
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

#[cfg(test)]
mod tests {
    use image::GenericImageView;

    #[test]
    fn scifi_level_tower_assets_are_valid_and_distinct() {
        let levels_per_kind: [(&str, [&[u8]; 5], [&[u8]; 5]); 6] = [
            (
                "rapid",
                [
                    include_bytes!("../assets/iso/tower_scifi_rapid_sheet.png"),
                    include_bytes!("../assets/iso/tower_scifi_rapid_lv2_sheet.png"),
                    include_bytes!("../assets/iso/tower_scifi_rapid_lv3_sheet.png"),
                    include_bytes!("../assets/iso/tower_scifi_rapid_lv4_sheet.png"),
                    include_bytes!("../assets/iso/tower_scifi_rapid_lv5_sheet.png"),
                ],
                [
                    include_bytes!("../assets/iso/tower_scifi_rapid.png"),
                    include_bytes!("../assets/iso/tower_scifi_rapid_lv2.png"),
                    include_bytes!("../assets/iso/tower_scifi_rapid_lv3.png"),
                    include_bytes!("../assets/iso/tower_scifi_rapid_lv4.png"),
                    include_bytes!("../assets/iso/tower_scifi_rapid_lv5.png"),
                ],
            ),
            (
                "slow",
                [
                    include_bytes!("../assets/iso/tower_scifi_slow_sheet.png"),
                    include_bytes!("../assets/iso/tower_scifi_slow_lv2_sheet.png"),
                    include_bytes!("../assets/iso/tower_scifi_slow_lv3_sheet.png"),
                    include_bytes!("../assets/iso/tower_scifi_slow_lv4_sheet.png"),
                    include_bytes!("../assets/iso/tower_scifi_slow_lv5_sheet.png"),
                ],
                [
                    include_bytes!("../assets/iso/tower_scifi_slow.png"),
                    include_bytes!("../assets/iso/tower_scifi_slow_lv2.png"),
                    include_bytes!("../assets/iso/tower_scifi_slow_lv3.png"),
                    include_bytes!("../assets/iso/tower_scifi_slow_lv4.png"),
                    include_bytes!("../assets/iso/tower_scifi_slow_lv5.png"),
                ],
            ),
            (
                "splash",
                [
                    include_bytes!("../assets/iso/tower_scifi_splash_sheet.png"),
                    include_bytes!("../assets/iso/tower_scifi_splash_lv2_sheet.png"),
                    include_bytes!("../assets/iso/tower_scifi_splash_lv3_sheet.png"),
                    include_bytes!("../assets/iso/tower_scifi_splash_lv4_sheet.png"),
                    include_bytes!("../assets/iso/tower_scifi_splash_lv5_sheet.png"),
                ],
                [
                    include_bytes!("../assets/iso/tower_scifi_splash.png"),
                    include_bytes!("../assets/iso/tower_scifi_splash_lv2.png"),
                    include_bytes!("../assets/iso/tower_scifi_splash_lv3.png"),
                    include_bytes!("../assets/iso/tower_scifi_splash_lv4.png"),
                    include_bytes!("../assets/iso/tower_scifi_splash_lv5.png"),
                ],
            ),
            (
                "tesla",
                [
                    include_bytes!("../assets/iso/tower_scifi_tesla_sheet.png"),
                    include_bytes!("../assets/iso/tower_scifi_tesla_lv2_sheet.png"),
                    include_bytes!("../assets/iso/tower_scifi_tesla_lv3_sheet.png"),
                    include_bytes!("../assets/iso/tower_scifi_tesla_lv4_sheet.png"),
                    include_bytes!("../assets/iso/tower_scifi_tesla_lv5_sheet.png"),
                ],
                [
                    include_bytes!("../assets/iso/tower_scifi_tesla.png"),
                    include_bytes!("../assets/iso/tower_scifi_tesla_lv2.png"),
                    include_bytes!("../assets/iso/tower_scifi_tesla_lv3.png"),
                    include_bytes!("../assets/iso/tower_scifi_tesla_lv4.png"),
                    include_bytes!("../assets/iso/tower_scifi_tesla_lv5.png"),
                ],
            ),
            (
                "sniper",
                [
                    include_bytes!("../assets/iso/tower_scifi_sniper_sheet.png"),
                    include_bytes!("../assets/iso/tower_scifi_sniper_lv2_sheet.png"),
                    include_bytes!("../assets/iso/tower_scifi_sniper_lv3_sheet.png"),
                    include_bytes!("../assets/iso/tower_scifi_sniper_lv4_sheet.png"),
                    include_bytes!("../assets/iso/tower_scifi_sniper_lv5_sheet.png"),
                ],
                [
                    include_bytes!("../assets/iso/tower_scifi_sniper.png"),
                    include_bytes!("../assets/iso/tower_scifi_sniper_lv2.png"),
                    include_bytes!("../assets/iso/tower_scifi_sniper_lv3.png"),
                    include_bytes!("../assets/iso/tower_scifi_sniper_lv4.png"),
                    include_bytes!("../assets/iso/tower_scifi_sniper_lv5.png"),
                ],
            ),
            (
                "venom",
                [
                    include_bytes!("../assets/iso/tower_scifi_venom_sheet.png"),
                    include_bytes!("../assets/iso/tower_scifi_venom_lv2_sheet.png"),
                    include_bytes!("../assets/iso/tower_scifi_venom_lv3_sheet.png"),
                    include_bytes!("../assets/iso/tower_scifi_venom_lv4_sheet.png"),
                    include_bytes!("../assets/iso/tower_scifi_venom_lv5_sheet.png"),
                ],
                [
                    include_bytes!("../assets/iso/tower_scifi_venom.png"),
                    include_bytes!("../assets/iso/tower_scifi_venom_lv2.png"),
                    include_bytes!("../assets/iso/tower_scifi_venom_lv3.png"),
                    include_bytes!("../assets/iso/tower_scifi_venom_lv4.png"),
                    include_bytes!("../assets/iso/tower_scifi_venom_lv5.png"),
                ],
            ),
        ];

        for (kind, sheets, icons) in levels_per_kind {
            for lv in 0..5 {
                let s_img = image::load_from_memory_with_format(sheets[lv], image::ImageFormat::Png)
                    .unwrap_or_else(|e| panic!("{kind} lv{} sheet invalid PNG: {e}", lv + 1));
                assert_eq!(s_img.dimensions(), (1408, 704), "{kind} lv{} sheet dims mismatch", lv + 1);
                let i_img = image::load_from_memory_with_format(icons[lv], image::ImageFormat::Png)
                    .unwrap_or_else(|e| panic!("{kind} lv{} icon invalid PNG: {e}", lv + 1));
                assert_eq!(i_img.dimensions(), (176, 176), "{kind} lv{} icon dims mismatch", lv + 1);
            }
            for a in 0..5 {
                for b in (a + 1)..5 {
                    assert_ne!(sheets[a], sheets[b], "{kind} lv{} and lv{} sheets must be distinct", a + 1, b + 1);
                    assert_ne!(icons[a], icons[b], "{kind} lv{} and lv{} icons must be distinct", a + 1, b + 1);
                }
            }
        }
    }

    #[test]
    fn fantasy_military_level_towers_and_overlord_bosses_are_valid() {
        let packs: [(&str, [&[u8]; 5], [&[u8]; 5]); 12] = [
            (
                "fantasy_rapid",
                [
                    include_bytes!("../assets/iso/tower_fantasy_rapid_sheet.png"),
                    include_bytes!("../assets/iso/tower_fantasy_rapid_lv2_sheet.png"),
                    include_bytes!("../assets/iso/tower_fantasy_rapid_lv3_sheet.png"),
                    include_bytes!("../assets/iso/tower_fantasy_rapid_lv4_sheet.png"),
                    include_bytes!("../assets/iso/tower_fantasy_rapid_lv5_sheet.png"),
                ],
                [
                    include_bytes!("../assets/iso/tower_fantasy_rapid.png"),
                    include_bytes!("../assets/iso/tower_fantasy_rapid_lv2.png"),
                    include_bytes!("../assets/iso/tower_fantasy_rapid_lv3.png"),
                    include_bytes!("../assets/iso/tower_fantasy_rapid_lv4.png"),
                    include_bytes!("../assets/iso/tower_fantasy_rapid_lv5.png"),
                ],
            ),
            (
                "fantasy_slow",
                [
                    include_bytes!("../assets/iso/tower_fantasy_slow_sheet.png"),
                    include_bytes!("../assets/iso/tower_fantasy_slow_lv2_sheet.png"),
                    include_bytes!("../assets/iso/tower_fantasy_slow_lv3_sheet.png"),
                    include_bytes!("../assets/iso/tower_fantasy_slow_lv4_sheet.png"),
                    include_bytes!("../assets/iso/tower_fantasy_slow_lv5_sheet.png"),
                ],
                [
                    include_bytes!("../assets/iso/tower_fantasy_slow.png"),
                    include_bytes!("../assets/iso/tower_fantasy_slow_lv2.png"),
                    include_bytes!("../assets/iso/tower_fantasy_slow_lv3.png"),
                    include_bytes!("../assets/iso/tower_fantasy_slow_lv4.png"),
                    include_bytes!("../assets/iso/tower_fantasy_slow_lv5.png"),
                ],
            ),
            (
                "fantasy_splash",
                [
                    include_bytes!("../assets/iso/tower_fantasy_splash_sheet.png"),
                    include_bytes!("../assets/iso/tower_fantasy_splash_lv2_sheet.png"),
                    include_bytes!("../assets/iso/tower_fantasy_splash_lv3_sheet.png"),
                    include_bytes!("../assets/iso/tower_fantasy_splash_lv4_sheet.png"),
                    include_bytes!("../assets/iso/tower_fantasy_splash_lv5_sheet.png"),
                ],
                [
                    include_bytes!("../assets/iso/tower_fantasy_splash.png"),
                    include_bytes!("../assets/iso/tower_fantasy_splash_lv2.png"),
                    include_bytes!("../assets/iso/tower_fantasy_splash_lv3.png"),
                    include_bytes!("../assets/iso/tower_fantasy_splash_lv4.png"),
                    include_bytes!("../assets/iso/tower_fantasy_splash_lv5.png"),
                ],
            ),
            (
                "fantasy_tesla",
                [
                    include_bytes!("../assets/iso/tower_fantasy_tesla_sheet.png"),
                    include_bytes!("../assets/iso/tower_fantasy_tesla_lv2_sheet.png"),
                    include_bytes!("../assets/iso/tower_fantasy_tesla_lv3_sheet.png"),
                    include_bytes!("../assets/iso/tower_fantasy_tesla_lv4_sheet.png"),
                    include_bytes!("../assets/iso/tower_fantasy_tesla_lv5_sheet.png"),
                ],
                [
                    include_bytes!("../assets/iso/tower_fantasy_tesla.png"),
                    include_bytes!("../assets/iso/tower_fantasy_tesla_lv2.png"),
                    include_bytes!("../assets/iso/tower_fantasy_tesla_lv3.png"),
                    include_bytes!("../assets/iso/tower_fantasy_tesla_lv4.png"),
                    include_bytes!("../assets/iso/tower_fantasy_tesla_lv5.png"),
                ],
            ),
            (
                "fantasy_sniper",
                [
                    include_bytes!("../assets/iso/tower_fantasy_sniper_sheet.png"),
                    include_bytes!("../assets/iso/tower_fantasy_sniper_lv2_sheet.png"),
                    include_bytes!("../assets/iso/tower_fantasy_sniper_lv3_sheet.png"),
                    include_bytes!("../assets/iso/tower_fantasy_sniper_lv4_sheet.png"),
                    include_bytes!("../assets/iso/tower_fantasy_sniper_lv5_sheet.png"),
                ],
                [
                    include_bytes!("../assets/iso/tower_fantasy_sniper.png"),
                    include_bytes!("../assets/iso/tower_fantasy_sniper_lv2.png"),
                    include_bytes!("../assets/iso/tower_fantasy_sniper_lv3.png"),
                    include_bytes!("../assets/iso/tower_fantasy_sniper_lv4.png"),
                    include_bytes!("../assets/iso/tower_fantasy_sniper_lv5.png"),
                ],
            ),
            (
                "fantasy_venom",
                [
                    include_bytes!("../assets/iso/tower_fantasy_venom_sheet.png"),
                    include_bytes!("../assets/iso/tower_fantasy_venom_lv2_sheet.png"),
                    include_bytes!("../assets/iso/tower_fantasy_venom_lv3_sheet.png"),
                    include_bytes!("../assets/iso/tower_fantasy_venom_lv4_sheet.png"),
                    include_bytes!("../assets/iso/tower_fantasy_venom_lv5_sheet.png"),
                ],
                [
                    include_bytes!("../assets/iso/tower_fantasy_venom.png"),
                    include_bytes!("../assets/iso/tower_fantasy_venom_lv2.png"),
                    include_bytes!("../assets/iso/tower_fantasy_venom_lv3.png"),
                    include_bytes!("../assets/iso/tower_fantasy_venom_lv4.png"),
                    include_bytes!("../assets/iso/tower_fantasy_venom_lv5.png"),
                ],
            ),
            (
                "military_rapid",
                [
                    include_bytes!("../assets/iso/tower_military_rapid_sheet.png"),
                    include_bytes!("../assets/iso/tower_military_rapid_lv2_sheet.png"),
                    include_bytes!("../assets/iso/tower_military_rapid_lv3_sheet.png"),
                    include_bytes!("../assets/iso/tower_military_rapid_lv4_sheet.png"),
                    include_bytes!("../assets/iso/tower_military_rapid_lv5_sheet.png"),
                ],
                [
                    include_bytes!("../assets/iso/tower_military_rapid.png"),
                    include_bytes!("../assets/iso/tower_military_rapid_lv2.png"),
                    include_bytes!("../assets/iso/tower_military_rapid_lv3.png"),
                    include_bytes!("../assets/iso/tower_military_rapid_lv4.png"),
                    include_bytes!("../assets/iso/tower_military_rapid_lv5.png"),
                ],
            ),
            (
                "military_slow",
                [
                    include_bytes!("../assets/iso/tower_military_slow_sheet.png"),
                    include_bytes!("../assets/iso/tower_military_slow_lv2_sheet.png"),
                    include_bytes!("../assets/iso/tower_military_slow_lv3_sheet.png"),
                    include_bytes!("../assets/iso/tower_military_slow_lv4_sheet.png"),
                    include_bytes!("../assets/iso/tower_military_slow_lv5_sheet.png"),
                ],
                [
                    include_bytes!("../assets/iso/tower_military_slow.png"),
                    include_bytes!("../assets/iso/tower_military_slow_lv2.png"),
                    include_bytes!("../assets/iso/tower_military_slow_lv3.png"),
                    include_bytes!("../assets/iso/tower_military_slow_lv4.png"),
                    include_bytes!("../assets/iso/tower_military_slow_lv5.png"),
                ],
            ),
            (
                "military_splash",
                [
                    include_bytes!("../assets/iso/tower_military_splash_sheet.png"),
                    include_bytes!("../assets/iso/tower_military_splash_lv2_sheet.png"),
                    include_bytes!("../assets/iso/tower_military_splash_lv3_sheet.png"),
                    include_bytes!("../assets/iso/tower_military_splash_lv4_sheet.png"),
                    include_bytes!("../assets/iso/tower_military_splash_lv5_sheet.png"),
                ],
                [
                    include_bytes!("../assets/iso/tower_military_splash.png"),
                    include_bytes!("../assets/iso/tower_military_splash_lv2.png"),
                    include_bytes!("../assets/iso/tower_military_splash_lv3.png"),
                    include_bytes!("../assets/iso/tower_military_splash_lv4.png"),
                    include_bytes!("../assets/iso/tower_military_splash_lv5.png"),
                ],
            ),
            (
                "military_tesla",
                [
                    include_bytes!("../assets/iso/tower_military_tesla_sheet.png"),
                    include_bytes!("../assets/iso/tower_military_tesla_lv2_sheet.png"),
                    include_bytes!("../assets/iso/tower_military_tesla_lv3_sheet.png"),
                    include_bytes!("../assets/iso/tower_military_tesla_lv4_sheet.png"),
                    include_bytes!("../assets/iso/tower_military_tesla_lv5_sheet.png"),
                ],
                [
                    include_bytes!("../assets/iso/tower_military_tesla.png"),
                    include_bytes!("../assets/iso/tower_military_tesla_lv2.png"),
                    include_bytes!("../assets/iso/tower_military_tesla_lv3.png"),
                    include_bytes!("../assets/iso/tower_military_tesla_lv4.png"),
                    include_bytes!("../assets/iso/tower_military_tesla_lv5.png"),
                ],
            ),
            (
                "military_sniper",
                [
                    include_bytes!("../assets/iso/tower_military_sniper_sheet.png"),
                    include_bytes!("../assets/iso/tower_military_sniper_lv2_sheet.png"),
                    include_bytes!("../assets/iso/tower_military_sniper_lv3_sheet.png"),
                    include_bytes!("../assets/iso/tower_military_sniper_lv4_sheet.png"),
                    include_bytes!("../assets/iso/tower_military_sniper_lv5_sheet.png"),
                ],
                [
                    include_bytes!("../assets/iso/tower_military_sniper.png"),
                    include_bytes!("../assets/iso/tower_military_sniper_lv2.png"),
                    include_bytes!("../assets/iso/tower_military_sniper_lv3.png"),
                    include_bytes!("../assets/iso/tower_military_sniper_lv4.png"),
                    include_bytes!("../assets/iso/tower_military_sniper_lv5.png"),
                ],
            ),
            (
                "military_venom",
                [
                    include_bytes!("../assets/iso/tower_military_venom_sheet.png"),
                    include_bytes!("../assets/iso/tower_military_venom_lv2_sheet.png"),
                    include_bytes!("../assets/iso/tower_military_venom_lv3_sheet.png"),
                    include_bytes!("../assets/iso/tower_military_venom_lv4_sheet.png"),
                    include_bytes!("../assets/iso/tower_military_venom_lv5_sheet.png"),
                ],
                [
                    include_bytes!("../assets/iso/tower_military_venom.png"),
                    include_bytes!("../assets/iso/tower_military_venom_lv2.png"),
                    include_bytes!("../assets/iso/tower_military_venom_lv3.png"),
                    include_bytes!("../assets/iso/tower_military_venom_lv4.png"),
                    include_bytes!("../assets/iso/tower_military_venom_lv5.png"),
                ],
            ),
        ];

        for (kind, sheets, icons) in packs {
            for lv in 0..5 {
                let s_img = image::load_from_memory_with_format(sheets[lv], image::ImageFormat::Png)
                    .unwrap_or_else(|e| panic!("{kind} lv{} sheet invalid PNG: {e}", lv + 1));
                assert_eq!(s_img.dimensions(), (1408, 704), "{kind} lv{} sheet dims", lv + 1);
                let i_img = image::load_from_memory_with_format(icons[lv], image::ImageFormat::Png)
                    .unwrap_or_else(|e| panic!("{kind} lv{} icon invalid PNG: {e}", lv + 1));
                assert_eq!(i_img.dimensions(), (176, 176), "{kind} lv{} icon dims", lv + 1);
            }
            for a in 0..5 {
                for b in (a + 1)..5 {
                    assert_ne!(sheets[a], sheets[b], "{kind} lv{}/{} sheets must differ", a + 1, b + 1);
                    assert_ne!(icons[a], icons[b], "{kind} lv{}/{} icons must differ", a + 1, b + 1);
                }
            }
        }

        for (lbl, bytes) in [
            ("scifi_overlord", include_bytes!("../assets/iso/unit_scifi_overlord.png").as_slice()),
            ("fantasy_overlord", include_bytes!("../assets/iso/unit_fantasy_overlord.png").as_slice()),
            ("military_overlord", include_bytes!("../assets/iso/unit_military_overlord.png").as_slice()),
        ] {
            let img = image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
                .unwrap_or_else(|e| panic!("{lbl} invalid PNG: {e}"));
            assert_eq!(img.dimensions(), (352, 176), "{lbl} strip dims must be 352x176");
        }
    }
}
