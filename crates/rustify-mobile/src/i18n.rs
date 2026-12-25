//! Shared mobile UI localization. Exact catalog keys are translated; music metadata is untouched.
use std::borrow::Cow;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Language {
    #[default]
    English = 0,
    Russian = 1,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Choice {
    #[default]
    System = 0,
    Russian = 1,
    English = 2,
}

static CHOICE: AtomicU8 = AtomicU8::new(0);
static ACTIVE: AtomicU8 = AtomicU8::new(0);
static SYSTEM: AtomicU8 = AtomicU8::new(0);
static SYSTEM_OVERRIDE: AtomicU8 = AtomicU8::new(0);

fn language_for_locale(locale: &str) -> Language {
    let code = locale
        .trim()
        .split(['_', '-', '.', '@'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    if code == "ru" || code == "be" || code == "kk" {
        Language::Russian
    } else {
        Language::English
    }
}

fn system_language() -> Language {
    let locale = ["LC_ALL", "LC_MESSAGES", "LANG", "LANGUAGE"]
        .iter()
        .find_map(|key| std::env::var(key).ok())
        .unwrap_or_default();
    language_for_locale(&locale)
}

fn apply(choice: Choice) {
    let active = match choice {
        Choice::System => SYSTEM.load(Ordering::Relaxed),
        Choice::Russian => Language::Russian as u8,
        Choice::English => Language::English as u8,
    };
    ACTIVE.store(active, Ordering::Relaxed);
    CHOICE.store(choice as u8, Ordering::Relaxed);
}

pub(crate) fn set_system_locale(locale: Option<&str>) {
    let language = locale.map(language_for_locale).unwrap_or_else(system_language);
    SYSTEM.store(language as u8, Ordering::Relaxed);
    SYSTEM_OVERRIDE.store(1, Ordering::Relaxed);
    if CHOICE.load(Ordering::Relaxed) == Choice::System as u8 {
        ACTIVE.store(language as u8, Ordering::Relaxed);
    }
}

fn config_path() -> PathBuf {
    rustify_core::user_data::data_dir().join("interface.json")
}

/// Load the shared interface preference without disturbing desktop-only settings.
pub(crate) fn init() {
    if SYSTEM_OVERRIDE.load(Ordering::Relaxed) == 0 {
        SYSTEM.store(system_language() as u8, Ordering::Relaxed);
    }
    let path = config_path();
    let choice = std::fs::read(&path)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
        .and_then(|value| value.get("language").cloned())
        .and_then(|value| value.as_str().map(str::to_owned))
        .map(|value| match value.as_str() {
            "russian" => Choice::Russian,
            "english" => Choice::English,
            _ => Choice::System,
        })
        .unwrap_or_default();
    apply(choice);
}

pub(crate) fn choice_index() -> usize {
    CHOICE.load(Ordering::Relaxed) as usize
}

pub(crate) fn set_choice_index(index: usize) {
    let choice = match index {
        1 => Choice::Russian,
        2 => Choice::English,
        _ => Choice::System,
    };
    apply(choice);

    let path = config_path();
    let mut value = std::fs::read(&path)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
        .filter(serde_json::Value::is_object)
        .unwrap_or_else(|| serde_json::json!({}));
    value["language"] = match choice {
        Choice::System => serde_json::Value::Null,
        Choice::Russian => serde_json::Value::String("russian".into()),
        Choice::English => serde_json::Value::String("english".into()),
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let tmp = path.with_extension("json.tmp");
    if let Ok(bytes) = serde_json::to_vec_pretty(&value) {
        if std::fs::write(&tmp, bytes).is_ok() {
            if std::fs::rename(&tmp, &path).is_err() {
                let _ = std::fs::remove_file(&path);
                let _ = std::fs::rename(tmp, path);
            }
        }
    }
}

fn russian_catalog() -> &'static HashMap<String, String> {
    static CATALOG: OnceLock<HashMap<String, String>> = OnceLock::new();
    CATALOG.get_or_init(|| {
        let mut map: HashMap<String, String> =
            serde_json::from_str(include_str!("../../rustify/src/i18n/ru_a.json"))
                .expect("Russian mobile UI catalog part A");
        let more: HashMap<String, String> =
            serde_json::from_str(include_str!("../../rustify/src/i18n/ru_b.json"))
                .expect("Russian mobile UI catalog part B");
        map.extend(more);
        map
    })
}

/// Translate only exact UI resource keys. Track titles and artist names remain unchanged.
fn translate<'a>(language: Language, key: &'a str) -> Cow<'a, str> {
    if language != Language::Russian {
        return Cow::Borrowed(key);
    }
    let catalog = russian_catalog();
    if let Some(value) = catalog.get(key) {
        return Cow::Borrowed(value.as_str());
    }

    // Keep dynamic Spotify metadata intact while translating the UI prefix.
    if let Some((prefix, suffix)) = key.split_once(" · ") {
        if let Some(label) = catalog.get(prefix) {
            let suffix = catalog.get(suffix).map_or(suffix, String::as_str);
            return Cow::Owned(format!("{label} · {suffix}"));
        }
    }

    if let Some(rest) = key.strip_prefix("Playlist … ") {
        if let Some(label) = catalog.get("Playlist") {
            return Cow::Owned(format!("{label} … {rest}"));
        }
    }
    if let Some(rest) = key.strip_prefix("Copy audio files into ") {
        return Cow::Owned(format!("Скопируйте аудиофайлы в {rest}"));
    }
    if let Some(rest) = key.strip_prefix("Without it, ") {
        if let Some(folder) = rest.strip_suffix(" cannot be read.") {
            return Cow::Owned(format!("Без этого нельзя прочитать {folder}."));
        }
    }
    if let Some(rest) = key.strip_prefix("Melora plays the audio files in ") {
        if let Some(folder) = rest.strip_suffix('.') {
            return Cow::Owned(format!("Melora воспроизводит аудиофайлы из {folder}."));
        }
    }
    if let Some(number) = key.strip_suffix(" songs").and_then(|s| s.parse::<u64>().ok()) {
        let last_two = number % 100;
        let last = number % 10;
        let noun = if (11..=14).contains(&last_two) {
            "песен"
        } else {
            match last {
                1 => "песня",
                2..=4 => "песни",
                _ => "песен",
            }
        };
        return Cow::Owned(format!("{number} {noun}"));
    }
    if let Some(number) = key
        .strip_suffix(" monthly listeners")
        .and_then(|s| s.parse::<u64>().ok())
    {
        return Cow::Owned(format!("{number} слушателей в месяц"));
    }
    Cow::Borrowed(key)
}

/// Translate only exact UI resource keys. Track titles and artist names remain unchanged.
pub(crate) fn tr<'a>(key: &'a str) -> Cow<'a, str> {
    let language = if ACTIVE.load(Ordering::Relaxed) == Language::Russian as u8 {
        Language::Russian
    } else {
        Language::English
    };
    translate(language, key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn supported_locale_detection_is_stable() {
        assert_eq!(language_for_locale("ru_RU.UTF-8"), Language::Russian);
        assert_eq!(language_for_locale("ru-FI"), Language::Russian);
        assert_eq!(language_for_locale("en_US"), Language::English);
        assert_eq!(language_for_locale("fi_FI"), Language::English);
    }

    #[test]
    fn required_android_labels_and_errors_are_present_in_the_russian_catalog() {
        for key in [
            "Account",
            "Enabled",
            "Disabled",
            "Stream from Spotify",
            "Search results",
            "Searching…",
            "Look again",
            "Auto picks the best quality available. Lossless prefers FLAC and falls back to 320 kbps.",
            "Could not play this track",
            "Playback failed",
            "Audio output is unavailable",
            "Network request failed",
            "not logged in",
            "unsupported entity type",
            "Check for updates",
        ] {
            assert_ne!(translate(Language::Russian, key).as_ref(), key, "missing Russian translation: {key}");
        }
    }

    #[test]
    fn catalog_translates_ui_but_leaves_metadata_alone() {
        let _guard = TEST_LOCK.lock().unwrap();
        SYSTEM.store(Language::Russian as u8, Ordering::Relaxed);
        apply(Choice::Russian);
        assert_eq!(translate(Language::Russian, "Settings"), "Настройки");
        assert_eq!(translate(Language::Russian, "Album · The Wall"), "Альбом · The Wall");
        assert_eq!(translate(Language::Russian, "13 songs"), "13 песен");
        assert_eq!(translate(Language::Russian, "A track title not in the catalog"), "A track title not in the catalog");
        apply(Choice::English);
        assert_eq!(translate(Language::English, "Settings"), "Settings");
    }
}
