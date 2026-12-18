use serde::{Deserialize, Serialize};

const DEFAULT_VOLUME: f32 = 0.8;
const DEFAULT_QUALITY: &str = "flac";
const DEFAULT_MAX_CACHE_BYTES: u64 = 2 * 1024 * 1024 * 1024;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Account {
    #[serde(default)]
    pub userid: i64,
    #[serde(default)]
    pub token: String,
    #[serde(default)]
    pub vip_type: i64,
    #[serde(default)]
    pub vip_token: String,
    #[serde(default)]
    pub nickname: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlayMode {
    #[default]
    ListLoop,
    SingleLoop,
    Shuffle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemePreference {
    #[default]
    Light,
    Dark,
    System,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default = "default_volume")]
    pub volume: f32,
    #[serde(default = "default_quality")]
    pub quality: String,
    #[serde(default)]
    pub cache_dir: Option<String>,
    #[serde(default = "default_max_cache_bytes")]
    pub max_cache_bytes: u64,
    #[serde(default)]
    pub play_mode: PlayMode,
    #[serde(default)]
    pub muted: bool,
    #[serde(default)]
    pub theme: ThemePreference,
}

fn default_volume() -> f32 {
    DEFAULT_VOLUME
}

fn default_quality() -> String {
    DEFAULT_QUALITY.to_owned()
}

fn default_max_cache_bytes() -> u64 {
    DEFAULT_MAX_CACHE_BYTES
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            volume: DEFAULT_VOLUME,
            quality: DEFAULT_QUALITY.to_owned(),
            cache_dir: None,
            max_cache_bytes: DEFAULT_MAX_CACHE_BYTES,
            play_mode: PlayMode::default(),
            muted: false,
            theme: ThemePreference::default(),
        }
    }
}

impl Settings {
    #[must_use]
    pub fn normalized(&self) -> Self {
        let mut normalized = self.clone();
        normalized.volume = self.volume.clamp(0.0, 1.0);
        normalized
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::float_cmp)]

    use super::*;

    #[test]
    fn volume_is_clamped_into_range() {
        let loud = Settings {
            volume: 3.5,
            ..Settings::default()
        };
        assert_eq!(loud.normalized().volume, 1.0);

        let quiet = Settings {
            volume: -2.0,
            ..Settings::default()
        };
        assert_eq!(quiet.normalized().volume, 0.0);

        let fine = Settings {
            volume: 0.42,
            ..Settings::default()
        };
        assert_eq!(fine.normalized().volume, 0.42);
    }

    #[test]
    fn legacy_settings_without_new_fields_still_deserialize() {
        let legacy = br#"{"volume":0.5,"quality":"128","max_cache_bytes":10}"#;
        let settings: Settings = serde_json::from_slice(legacy).unwrap();
        assert_eq!(settings.volume, 0.5);
        assert_eq!(settings.quality, "128");
        assert_eq!(settings.cache_dir, None);
        assert_eq!(settings.play_mode, PlayMode::ListLoop);
        assert!(!settings.muted);
    }

    #[test]
    fn legacy_account_without_new_fields_still_deserializes() {
        let legacy = br#"{"userid":42,"token":"t","vip_type":1}"#;
        let account: Account = serde_json::from_slice(legacy).unwrap();
        assert_eq!(account.userid, 42);
        assert_eq!(account.token, "t");
        assert_eq!(account.vip_type, 1);
        assert_eq!(account.nickname, "");
    }
}
