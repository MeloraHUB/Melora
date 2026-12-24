//! Persistent settings owned by the mobile interface.
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

use crate::Rustify;

fn path() -> PathBuf {
    rustify_core::user_data::data_dir().join("mobile-settings.json")
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Settings {
    pub audio_quality: Option<usize>,
    pub cache_limit_mb: Option<u32>,
    pub eq_enabled: Option<bool>,
    pub eq_gains: Option<[f32; 6]>,
    pub eq_pro: Option<bool>,
    pub eq_detail: Option<[f32; 6]>,
    pub eq_preset: Option<usize>,
    pub eq_effect: Option<usize>,
}

pub(crate) fn load() -> Settings {
    std::fs::read(path())
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

pub(crate) fn save(app: &Rustify) {
    let settings = Settings {
        audio_quality: Some(app.audio_quality),
        cache_limit_mb: Some(app.cache_limit_mb),
        eq_enabled: Some(app.eq_enabled),
        eq_gains: Some(app.eq_gains),
        eq_pro: Some(app.eq_pro),
        eq_detail: Some(app.eq_detail),
        eq_preset: Some(app.eq_preset),
        eq_effect: Some(app.eq_effect),
    };
    let path = path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let tmp = path.with_extension("json.tmp");
    if let Ok(bytes) = serde_json::to_vec(&settings) {
        if std::fs::write(&tmp, bytes).is_ok() {
            if std::fs::rename(&tmp, &path).is_err() {
                let _ = std::fs::remove_file(&path);
                let _ = std::fs::rename(tmp, path);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_round_trip_preserves_each_choice() {
        let value = Settings {
            audio_quality: Some(1),
            cache_limit_mb: Some(1024),
            eq_enabled: Some(true),
            eq_gains: Some([1.0, -1.0, 0.5, 0.0, 2.0, -2.0]),
            eq_pro: Some(true),
            eq_detail: Some([0.5, 1.0, 0.0, -1.0, 2.0, -2.0]),
            eq_preset: Some(4),
            eq_effect: Some(3),
        };
        let encoded = serde_json::to_vec(&value).unwrap();
        let decoded: Settings = serde_json::from_slice(&encoded).unwrap();
        assert_eq!(decoded, value);
    }
}
