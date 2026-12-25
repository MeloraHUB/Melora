//! UI language: system detection, persistence and a small JSON catalog.
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    English,
    Russian,
    Polish,
    German,
    Spanish,
    Indonesian,
    French,
}

impl Language {
    pub const ALL: [Self; 7] = [
        Self::English,
        Self::Russian,
        Self::Polish,
        Self::German,
        Self::Spanish,
        Self::Indonesian,
        Self::French,
    ];

    /// Name shown in the language picker, always in that language.
    pub fn native_name(self) -> &'static str {
        match self {
            Self::English => "English",
            Self::Russian => "Русский",
            Self::Polish => "Polski",
            Self::German => "Deutsch",
            Self::Spanish => "Español",
            Self::Indonesian => "Bahasa Indonesia",
            Self::French => "Français",
        }
    }

    pub fn index(self) -> usize {
        match self {
            Self::English => 0,
            Self::Russian => 1,
            Self::Polish => 2,
            Self::German => 3,
            Self::Spanish => 4,
            Self::Indonesian => 5,
            Self::French => 6,
        }
    }

    pub fn from_index(i: usize) -> Self {
        Self::ALL.get(i).copied().unwrap_or_default()
    }

    pub fn from_locale(locale: &str) -> Self {
        let code = locale
            .trim()
            .split(['_', '-', '.', '@'])
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        match code.as_str() {
            "ru" | "be" | "kk" => Self::Russian,
            "pl" => Self::Polish,
            "de" => Self::German,
            "es" | "ca" | "gl" => Self::Spanish,
            "id" | "in" => Self::Indonesian,
            "fr" => Self::French,
            _ => Self::English,
        }
    }

    /// Best-effort system UI locale on a first launch.
    pub fn detect() -> Self {
        if cfg!(test) {
            return Self::English;
        }
        #[cfg(windows)]
        {
            #[link(name = "kernel32")]
            extern "system" {
                fn GetUserDefaultUILanguage() -> u16;
            }
            let lang = unsafe { GetUserDefaultUILanguage() };
            return match lang & 0x03ff {
                0x19 => Self::Russian,
                0x15 => Self::Polish,
                0x07 => Self::German,
                0x0a => Self::Spanish,
                0x21 => Self::Indonesian,
                0x0c => Self::French,
                _ => Self::English,
            };
        }
        #[cfg(not(windows))]
        {
            let env = ["LC_ALL", "LC_MESSAGES", "LANG", "LANGUAGE"]
                .iter()
                .find_map(|k| std::env::var(k).ok())
                .unwrap_or_default();
            let locale = if env.is_empty() || env == "C" || env == "POSIX" {
                #[cfg(target_os = "macos")]
                {
                    std::process::Command::new("defaults")
                        .args(["read", "-g", "AppleLocale"])
                        .output()
                        .ok()
                        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
                        .unwrap_or_default()
                }
                #[cfg(not(target_os = "macos"))]
                String::new()
            } else {
                env
            };
            Self::from_locale(&locale)
        }
    }
}

type Catalog = HashMap<String, String>;

fn catalog(lang: Language) -> Option<&'static Catalog> {
    static RU: OnceLock<Catalog> = OnceLock::new();
    static PL: OnceLock<Catalog> = OnceLock::new();
    static DE: OnceLock<Catalog> = OnceLock::new();
    static ES: OnceLock<Catalog> = OnceLock::new();
    static ID: OnceLock<Catalog> = OnceLock::new();
    static FR: OnceLock<Catalog> = OnceLock::new();
    let (cell, a, b) = match lang {
        Language::English => return None,
        Language::Russian => (&RU, include_str!("ru_a.json"), include_str!("ru_b.json")),
        Language::Polish => (&PL, include_str!("pl_a.json"), include_str!("pl_b.json")),
        Language::German => (&DE, include_str!("de_a.json"), include_str!("de_b.json")),
        Language::Spanish => (&ES, include_str!("es_a.json"), include_str!("es_b.json")),
        Language::Indonesian => (&ID, include_str!("id_a.json"), include_str!("id_b.json")),
        Language::French => (&FR, include_str!("fr_a.json"), include_str!("fr_b.json")),
    };
    Some(cell.get_or_init(|| {
        let mut map: Catalog = serde_json::from_str(a).expect("language catalog a");
        let more: Catalog = serde_json::from_str(b).expect("language catalog b");
        map.extend(more);

        // Keep every locale structurally complete. Missing translations fall back
        // to the English source key instead of disappearing from the UI.
        if lang != Language::Russian {
            let source = catalog(Language::Russian).expect("source language catalog");
            for key in source.keys() {
                map.entry(key.clone()).or_insert_with(|| key.clone());
            }
        }
        map
    }))
}

static CURRENT: AtomicU8 = AtomicU8::new(0);

pub fn current() -> Language {
    Language::from_index(CURRENT.load(Ordering::Relaxed) as usize)
}

pub fn set(language: Language) {
    CURRENT.store(language.index() as u8, Ordering::Relaxed);
    let tag = match language {
        Language::English => "en-US,en;q=0.9",
        Language::Russian => "ru-RU,ru;q=0.9,en;q=0.8",
        Language::Polish => "pl-PL,pl;q=0.9,en;q=0.8",
        Language::German => "de-DE,de;q=0.9,en;q=0.8",
        Language::Spanish => "es-ES,es;q=0.9,en;q=0.8",
        Language::Indonesian => "id-ID,id;q=0.9,en;q=0.8",
        Language::French => "fr-FR,fr;q=0.9,en;q=0.8",
    };
    rustify_core::client::set_accept_language(Some(tag.to_string()));
}

pub fn lookup(language: Language, key: &str) -> Option<&'static str> {
    catalog(language)?.get(key).map(String::as_str)
}


/// Keys that render as `text` in the current language. Used by in-app search
/// so both the shown translation and the original English label match.
pub fn keys_for(text: &str) -> Vec<&'static str> {
    let mut keys = Vec::new();
    if let Some(map) = catalog(current()) {
        for (key, value) in map {
            if value.as_str() == text {
                keys.push(key.as_str());
            }
        }
    }
    keys
}

/// Translates a static UI key in the current language.
pub fn tr<'a>(key: &'a str) -> &'a str {
    match lookup(current(), key) {
        Some(s) => s,
        None => key,
    }
}

/// Translates a template key containing `{name}` placeholders and fills them.
pub fn tf(pattern: &str, args: &[(&str, &str)]) -> String {
    let mut out = tr(pattern).to_owned();
    for (name, value) in args {
        out = out.replace(&format!("{{{name}}}"), value);
    }
    out
}

/// Translates a generic label that `rustify_core` produces in English in place
/// of Spotify metadata. Any other text is a real name and stays untouched.
pub fn label(text: &str) -> &str {
    match text {
        "Album" | "Artist" | "Audiobook" | "Author" | "Chapter" | "Collection" | "Compilation"
        | "EP" | "Episode" | "Genre" | "Item" | "Listen now" | "Other" | "Playlist" | "Podcast"
        | "Profile" | "Show" | "Single" | "Track" | "Unavailable" | "Unknown"
        | "Unknown artist" | "You" => tr(text),
        _ => text,
    }
}

/// Translates the generic part of a card subtitle: `Album`, `Track · Artist`
/// or `2024 · Single`.
pub fn subtitle(text: &str) -> String {
    match text.split_once(" · ") {
        Some((year, kind)) if year.bytes().all(|b| b.is_ascii_digit()) => {
            format!("{year} · {}", label(kind))
        }
        Some((kind, detail)) => format!("{} · {detail}", label(kind)),
        None => label(text).to_owned(),
    }
}

/// Groups thousands the way the current language does.
pub fn format_count(n: u64) -> String {
    let text = rustify_core::catalog::format_count(n);
    match current() {
        Language::English => text,
        // Spanish and Polish leave four-digit numbers ungrouped.
        Language::Spanish | Language::Polish if n < 10_000 => n.to_string(),
        Language::German | Language::Spanish | Language::Indonesian => text.replace(',', "."),
        Language::Russian | Language::Polish | Language::French => text.replace(',', "\u{a0}"),
    }
}

pub fn format_duration_long(ms: u64) -> String {
    let minutes = ms / 60_000;
    let (h, m) = ((minutes / 60).to_string(), (minutes % 60).to_string());
    if minutes >= 60 {
        tf("{h} hr {m} min", &[("h", &h), ("m", &m)])
    } else {
        tf("{m} min", &[("m", &m)])
    }
}

fn stored_language() -> Option<Language> {
    let path = rustify_core::user_data::data_dir().join("interface.json");
    let bytes = std::fs::read(path).ok()?;
    let value: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    serde_json::from_value(value.get("language")?.clone()).ok()
}

/// Called once when the app starts, before the login screen is drawn.
pub fn init_for_launch() -> Language {
    let language = stored_language().unwrap_or_else(Language::detect);
    set(language);
    language
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locales_map_to_supported_languages() {
        assert_eq!(Language::from_locale("ru_RU.UTF-8"), Language::Russian);
        assert_eq!(Language::from_locale("pl-PL"), Language::Polish);
        assert_eq!(Language::from_locale("de_DE"), Language::German);
        assert_eq!(Language::from_locale("es_ES"), Language::Spanish);
        assert_eq!(Language::from_locale("id_ID"), Language::Indonesian);
        assert_eq!(Language::from_locale("in_ID"), Language::Indonesian);
        assert_eq!(Language::from_locale("fr_FR"), Language::French);
        assert_eq!(Language::from_locale("en_US"), Language::English);
        assert_eq!(Language::from_locale("ja_JP"), Language::English);
    }

    #[test]
    fn native_names_and_indices_round_trip() {
        assert_eq!(Language::Russian.native_name(), "Русский");
        assert_eq!(Language::Polish.native_name(), "Polski");
        for (i, language) in Language::ALL.into_iter().enumerate() {
            assert_eq!(language.index(), i);
            assert_eq!(Language::from_index(i), language);
        }
    }

    #[test]
    fn every_language_has_translations() {
        let base = catalog(Language::Russian).expect("catalog");
        for language in Language::ALL {
            if language == Language::English {
                continue;
            }
            let map = catalog(language).expect("catalog");
            assert!(map.len() > 100, "{language:?} catalog too small");
            assert!(map.len() >= base.len(), "{language:?} catalog lost source keys");
            for (key, translation) in base {
                let value = map
                    .get(key)
                    .unwrap_or_else(|| panic!("{language:?} missing {key:?}"));
                assert!(!value.trim().is_empty(), "{language:?} empty {key:?}");
                let placeholders = |s: &str| {
                    let mut found: Vec<String> = s
                        .split('{')
                        .skip(1)
                        .filter_map(|p| p.split('}').next().map(str::to_owned))
                        .collect();
                    found.sort();
                    found
                };
                assert_eq!(
                    placeholders(key),
                    placeholders(translation),
                    "{language:?} placeholders for {key:?}"
                );
            }
        }
    }

    #[test]
    fn compact_volume_has_localized_access_labels_and_template() {
        for language in Language::ALL.into_iter().filter(|l| *l != Language::English) {
            for key in [
                "Volume",
                "Mute  ·  M",
                "Unmute  ·  M",
                "Volume controls  ·  scroll to adjust  ·  M to mute",
                "Volume {percent}%",
            ] {
                assert!(lookup(language, key).is_some(), "missing {key:?} for {language:?}");
            }
        }
    }

    #[test]
    fn translates_core_labels_and_templates() {
        assert_eq!(lookup(Language::Russian, "Settings"), Some("Настройки"));
        assert_eq!(lookup(Language::Polish, "Language"), Some("Język"));
        assert_eq!(lookup(Language::German, "Settings"), Some("Einstellungen"));
        assert_eq!(lookup(Language::Spanish, "Settings"), Some("Ajustes"));
        assert_eq!(lookup(Language::Indonesian, "Settings"), Some("Pengaturan"));
        assert_eq!(lookup(Language::Indonesian, "Now Playing"), Some("Sedang Diputar"));
        assert_eq!(lookup(Language::French, "Settings"), Some("Réglages"));
        let map = catalog(Language::Russian).expect("catalog");
        assert_eq!(
            map["Welcome to Melora"],
            lookup(Language::Russian, "Welcome to Rustify").unwrap()
        );
    }
}
