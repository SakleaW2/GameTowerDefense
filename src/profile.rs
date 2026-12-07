use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::model::{format_gold_i64, SkinId};
use crate::theme::VisualTheme;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum GraphicsQuality {
    Low,
    Medium,
    #[default]
    High,
}

impl GraphicsQuality {
    pub const ALL: [GraphicsQuality; 3] = [
        GraphicsQuality::Low,
        GraphicsQuality::Medium,
        GraphicsQuality::High,
    ];

    pub fn display_name(self) -> &'static str {
        match self {
            GraphicsQuality::Low => "Низкое",
            GraphicsQuality::Medium => "Среднее",
            GraphicsQuality::High => "Высокое",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct UserSettings {
    pub graphics: GraphicsQuality,
    pub resolution_w: u32,
    pub resolution_h: u32,
    pub fullscreen: bool,
    pub master_volume: u8,
    pub sfx_enabled: bool,
}

impl Default for UserSettings {
    fn default() -> Self {
        Self {
            graphics: GraphicsQuality::High,
            resolution_w: 1600,
            resolution_h: 900,
            fullscreen: false,
            master_volume: 80,
            sfx_enabled: true,
        }
    }
}

impl UserSettings {
    pub fn sanitize(&mut self) {
        self.master_volume = self.master_volume.min(100);
        if self.resolution_w < 1120 || self.resolution_h < 630 {
            self.resolution_w = 1600;
            self.resolution_h = 900;
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProfileNotice {
    pub id: u64,
    pub title: String,
    pub detail: String,
    pub is_reward: bool,
    pub unread: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct MatchOutcomeStats {
    pub won: bool,
    pub wave: u32,
    pub kills: u32,
    pub towers_built: u32,
    pub units_sent: u32,
    pub research_tier: u8,
    pub theme: VisualTheme,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PlayerProfile {
    pub version: u32,
    pub name: String,
    pub level: u32,
    pub xp: u32,
    pub gold: i64,
    pub crystals: i64,
    pub wins: u32,
    pub losses: u32,
    pub matches_played: u32,
    pub total_kills: u64,
    pub total_towers_built: u64,
    pub total_units_sent: u64,
    pub preferred_theme: VisualTheme,
    pub starter_grant_claimed: bool,
    pub notifications: Vec<ProfileNotice>,
    pub next_notice_id: u64,
    pub settings: UserSettings,
    pub owned_skins: Vec<SkinId>,
    pub equipped_scifi_skin: SkinId,
}

impl Default for PlayerProfile {
    fn default() -> Self {
        Self {
            version: 1,
            name: "BogdanPlay".to_string(),
            level: 1,
            xp: 0,
            gold: 0,
            crystals: 0,
            wins: 0,
            losses: 0,
            matches_played: 0,
            total_kills: 0,
            total_towers_built: 0,
            total_units_sent: 0,
            preferred_theme: VisualTheme::Military,
            starter_grant_claimed: false,
            notifications: vec![
                ProfileNotice {
                    id: 1,
                    title: "Добро пожаловать в Bastion Clash".to_string(),
                    detail: "Выберите эпоху (1500 / 2026 / 2077) и одержите победу для получения опыта и ресурсов.".to_string(),
                    is_reward: false,
                    unread: true,
                },
                ProfileNotice {
                    id: 2,
                    title: "Доступен стартовый комплект командира".to_string(),
                    detail: "Откройте панель ресурсов («+» у золота или кристаллов), чтобы получить стартовый бонус.".to_string(),
                    is_reward: true,
                    unread: false,
                },
            ],
            next_notice_id: 3,
            settings: UserSettings::default(),
            owned_skins: vec![SkinId::Standard2077],
            equipped_scifi_skin: SkinId::Standard2077,
        }
    }
}

impl PlayerProfile {
    pub fn xp_for_next_level(level: u32) -> u32 {
        100 + level.saturating_sub(1) * 60
    }

    pub fn xp_progress(&self) -> f32 {
        let req = Self::xp_for_next_level(self.level).max(1);
        (self.xp as f32 / req as f32).clamp(0.0, 1.0)
    }

    pub fn unread_count(&self) -> usize {
        self.notifications.iter().filter(|n| n.unread).count()
    }

    pub fn push_notice(&mut self, title: impl Into<String>, detail: impl Into<String>, is_reward: bool) {
        let id = self.next_notice_id.max(1);
        self.next_notice_id = id + 1;
        self.notifications.insert(
            0,
            ProfileNotice {
                id,
                title: title.into(),
                detail: detail.into(),
                is_reward,
                unread: true,
            },
        );
        self.notifications.truncate(24);
    }

    pub fn mark_all_read(&mut self) {
        for n in &mut self.notifications {
            n.unread = false;
        }
    }

    pub fn clear_read_notices(&mut self) {
        self.notifications.retain(|n| n.unread);
    }

    pub fn claim_starter_grant(&mut self) -> bool {
        if self.starter_grant_claimed {
            return false;
        }
        self.starter_grant_claimed = true;
        self.gold = self.gold.saturating_add(150);
        self.crystals = self.crystals.saturating_add(15);
        self.push_notice(
            "Стартовый комплект получен",
            "+150 золота и +15 кристаллов зачислено на счёт командира.",
            true,
        );
        true
    }

    pub fn exchange_crystals_to_gold(&mut self, crystal_cost: i64, gold_gain: i64) -> bool {
        if crystal_cost <= 0 || gold_gain <= 0 || self.crystals < crystal_cost {
            return false;
        }
        self.crystals -= crystal_cost;
        self.gold = self.gold.saturating_add(gold_gain);
        self.push_notice(
            "Обмен кристаллов выполнен",
            format!(
                "Обменено {} крист. → +{} золота.",
                format_gold_i64(crystal_cost),
                format_gold_i64(gold_gain)
            ),
            false,
        );
        true
    }

    pub fn exchange_gold_to_crystals(&mut self, gold_cost: i64, crystal_gain: i64) -> bool {
        if gold_cost <= 0 || crystal_gain <= 0 || self.gold < gold_cost {
            return false;
        }
        self.gold -= gold_cost;
        self.crystals = self.crystals.saturating_add(crystal_gain);
        self.push_notice(
            "Обмен золота выполнен",
            format!(
                "Обменено {} зол. → +{} кристаллов.",
                format_gold_i64(gold_cost),
                format_gold_i64(crystal_gain)
            ),
            false,
        );
        true
    }

    pub fn record_match(&mut self, outcome: MatchOutcomeStats) -> (u32, i64, i64, bool) {
        self.matches_played = self.matches_played.saturating_add(1);
        if outcome.won {
            self.wins = self.wins.saturating_add(1);
        } else {
            self.losses = self.losses.saturating_add(1);
        }
        self.total_kills = self.total_kills.saturating_add(outcome.kills as u64);
        self.total_towers_built = self
            .total_towers_built
            .saturating_add(outcome.towers_built as u64);
        self.total_units_sent = self.total_units_sent.saturating_add(outcome.units_sent as u64);

        let gained_xp = if outcome.won {
            70 + outcome.wave * 12 + outcome.kills / 2
        } else {
            30 + outcome.wave * 8 + outcome.kills / 3
        };
        let gained_gold: i64 = if outcome.won {
            110 + (outcome.wave as i64) * 15
        } else {
            45 + (outcome.wave as i64) * 8
        };
        let gained_crystals: i64 = if outcome.won {
            12 + (outcome.research_tier as i64) * 3
        } else {
            4 + (outcome.research_tier as i64)
        };

        self.gold = self.gold.saturating_add(gained_gold);
        self.crystals = self.crystals.saturating_add(gained_crystals);

        let start_level = self.level.max(1);
        self.xp = self.xp.saturating_add(gained_xp);
        while self.xp >= Self::xp_for_next_level(self.level) {
            self.xp -= Self::xp_for_next_level(self.level);
            self.level = self.level.saturating_add(1);
        }
        let leveled_up = self.level > start_level;

        let title = if outcome.won {
            format!("Победа · {}", outcome.theme.epoch_label())
        } else {
            format!("Бой завершён · {}", outcome.theme.epoch_label())
        };
        let detail = if leveled_up {
            format!(
                "Волна {}, +{} XP (Новый уровень Lv.{}!), +{} зол., +{} крист.",
                outcome.wave, gained_xp, self.level, gained_gold, gained_crystals
            )
        } else {
            format!(
                "Волна {}, +{} XP, +{} зол., +{} крист.",
                outcome.wave, gained_xp, gained_gold, gained_crystals
            )
        };
        self.push_notice(title, detail, true);

        (gained_xp, gained_gold, gained_crystals, leveled_up)
    }

    pub fn owns_skin(&self, skin: SkinId) -> bool {
        skin == SkinId::Standard2077 || self.owned_skins.contains(&skin)
    }

    pub fn equip_skin(&mut self, skin: SkinId) -> bool {
        if !self.owns_skin(skin) {
            return false;
        }
        self.equipped_scifi_skin = skin;
        true
    }

    pub fn purchase_skin(&mut self, skin: SkinId) -> Result<(), String> {
        if self.owns_skin(skin) {
            self.equipped_scifi_skin = skin;
            return Ok(());
        }
        let (gold_cost, crystal_cost) = skin.cost();
        if self.gold < gold_cost as i64 {
            return Err(format!("Недостаточно золота (нужно {})", format_gold_i64(gold_cost as i64)));
        }
        if self.crystals < crystal_cost as i64 {
            return Err(format!("Недостаточно кристаллов (нужно {})", format_gold_i64(crystal_cost as i64)));
        }
        self.gold -= gold_cost as i64;
        self.crystals -= crystal_cost as i64;
        self.owned_skins.push(skin);
        self.equipped_scifi_skin = skin;
        self.push_notice(
            format!("Разблокирован скин: {}", skin.display_name()),
            format!(
                "{} для эпохи 2077 успешно приобретена и активирована (чистая косметика).",
                skin.collection_label()
            ),
            true,
        );
        Ok(())
    }

    pub fn sanitize(&mut self) {
        if self.name.trim().is_empty() {
            self.name = "BogdanPlay".to_string();
        }
        if self.name.chars().count() > 18 {
            self.name = self.name.chars().take(18).collect();
        }
        self.level = self.level.max(1);
        self.gold = self.gold.max(0);
        self.crystals = self.crystals.max(0);
        if !self.owned_skins.contains(&SkinId::Standard2077) {
            self.owned_skins.insert(0, SkinId::Standard2077);
        }
        let mut deduped = Vec::with_capacity(self.owned_skins.len());
        for s in self.owned_skins.iter().copied() {
            if !deduped.contains(&s) {
                deduped.push(s);
            }
        }
        self.owned_skins = deduped;
        if !self.owns_skin(self.equipped_scifi_skin) {
            self.equipped_scifi_skin = SkinId::Standard2077;
        }
        self.settings.sanitize();
    }

    pub fn default_path() -> PathBuf {
        if let Ok(override_path) = std::env::var("BASTION_PROFILE_PATH") {
            let trimmed = override_path.trim();
            if !trimmed.is_empty() {
                return PathBuf::from(trimmed);
            }
        }
        if let Some(appdata) = std::env::var_os("APPDATA") {
            return PathBuf::from(appdata).join("BastionClash").join("profile.json");
        }
        if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME") {
            return PathBuf::from(xdg).join("BastionClash").join("profile.json");
        }
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home)
                .join(".config")
                .join("BastionClash")
                .join("profile.json");
        }
        std::env::temp_dir().join("BastionClash").join("profile.json")
    }

    pub fn load_default() -> Self {
        Self::load_from_path(&Self::default_path())
    }

    pub fn save_default(&self) {
        let _ = self.save_to_path(&Self::default_path());
    }

    pub fn load_from_path(path: &Path) -> Self {
        let Ok(raw) = fs::read_to_string(path) else {
            return Self::default();
        };
        match serde_json::from_str::<PlayerProfile>(&raw) {
            Ok(mut profile) => {
                profile.sanitize();
                profile
            }
            Err(_) => Self::default(),
        }
    }

    pub fn save_to_path(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut clean = self.clone();
        clean.sanitize();
        let json = serde_json::to_string_pretty(&clean).map_err(|e| e.to_string())?;
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, &json).map_err(|e| e.to_string())?;
        if fs::rename(&tmp, path).is_err() {
            fs::write(path, json).map_err(|e| e.to_string())?;
            let _ = fs::remove_file(&tmp);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_profile_file(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "bastion_profile_test_{}_{}.json",
            name,
            std::process::id()
        ))
    }

    #[test]
    fn profile_roundtrip_and_corrupt_recovery() {
        let path = temp_profile_file("roundtrip");
        let _ = fs::remove_file(&path);

        let mut p = PlayerProfile::default();
        assert_eq!(p.name, "BogdanPlay");
        assert_eq!(p.level, 1);
        assert_eq!(p.preferred_theme, VisualTheme::Military);

        p.name = "CommanderTest".to_string();
        p.settings.fullscreen = true;
        p.settings.master_volume = 45;
        p.settings.resolution_w = 1920;
        p.settings.resolution_h = 1080;
        assert!(p.claim_starter_grant());
        assert!(!p.claim_starter_grant());
        assert_eq!(p.gold, 150);
        assert_eq!(p.crystals, 15);

        p.save_to_path(&path).expect("save profile");
        let loaded = PlayerProfile::load_from_path(&path);
        assert_eq!(loaded.name, "CommanderTest");
        assert_eq!(loaded.gold, 150);
        assert_eq!(loaded.crystals, 15);
        assert!(loaded.settings.fullscreen);
        assert_eq!(loaded.settings.master_volume, 45);
        assert_eq!(loaded.settings.resolution_w, 1920);

        fs::write(&path, "{broken json!!!").expect("write corrupt");
        let recovered = PlayerProfile::load_from_path(&path);
        assert_eq!(recovered.name, "BogdanPlay");
        assert_eq!(recovered.level, 1);

        let _ = fs::remove_file(&path);
    }

    #[test]
    fn match_rewards_advance_level_and_exchange_works() {
        let mut p = PlayerProfile::default();
        let (xp, gold, crystals, leveled) = p.record_match(MatchOutcomeStats {
            won: true,
            wave: 6,
            kills: 40,
            towers_built: 8,
            units_sent: 12,
            research_tier: 3,
            theme: VisualTheme::SciFi,
        });
        assert!(xp >= 100);
        assert!(gold > 0);
        assert!(crystals > 0);
        assert!(leveled);
        assert!(p.level >= 2);
        assert_eq!(p.wins, 1);

        let g_before = p.gold;
        let c_before = p.crystals;
        assert!(p.exchange_crystals_to_gold(10, 100));
        assert_eq!(p.crystals, c_before - 10);
        assert_eq!(p.gold, g_before + 100);
    }

    #[test]
    fn skin_shop_purchase_equip_and_persistence() {
        let path = temp_profile_file("skins");
        let _ = fs::remove_file(&path);

        let mut p = PlayerProfile::default();
        assert!(p.owns_skin(SkinId::Standard2077));
        assert!(!p.owns_skin(SkinId::SilverChrome));
        assert!(p.purchase_skin(SkinId::SilverChrome).is_err());

        p.gold = 350;
        p.crystals = 50;
        p.purchase_skin(SkinId::SilverChrome).expect("buy silver chrome");
        assert_eq!(p.gold, 50);
        assert_eq!(p.equipped_scifi_skin, SkinId::SilverChrome);
        assert!(p.owns_skin(SkinId::SilverChrome));

        p.purchase_skin(SkinId::GoldSolaris).expect("buy gold solaris");
        assert_eq!(p.crystals, 5);
        assert_eq!(p.equipped_scifi_skin, SkinId::GoldSolaris);
        assert!(p.equip_skin(SkinId::SilverChrome));
        assert_eq!(p.equipped_scifi_skin, SkinId::SilverChrome);
        assert!(!p.equip_skin(SkinId::GoldImperial));

        p.save_to_path(&path).expect("save skins");
        let loaded = PlayerProfile::load_from_path(&path);
        assert!(loaded.owns_skin(SkinId::SilverChrome));
        assert!(loaded.owns_skin(SkinId::GoldSolaris));
        assert_eq!(loaded.equipped_scifi_skin, SkinId::SilverChrome);

        let _ = fs::remove_file(&path);
    }
}
