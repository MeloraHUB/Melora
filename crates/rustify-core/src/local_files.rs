//! Local audio files: folder scanning, `spotify:local:` URI registry and
//! conversion to playable [`Track`] values. Decoding itself lives in
//! `rustify-audio::decode_file` (Symphonia: MP3/AAC/FLAC/Ogg/WAV).

use crate::catalog::{AlbumRef, ArtistRef, Track};
use crate::error::SpotifyError;
use crate::user_data::data_dir;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const AUDIO_EXTS: &[&str] = &["mp3", "flac", "ogg", "oga", "wav", "m4a", "aac"];

/// Returns whether a path has a supported local-audio extension.
pub fn is_audio_file(path: &Path) -> bool {
    path.extension().and_then(|ext| ext.to_str()).is_some_and(|ext| AUDIO_EXTS.iter().any(|known| ext.eq_ignore_ascii_case(known)))
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LocalFile {
    pub uri: String,
    pub path: PathBuf,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration_ms: u64,
}

impl LocalFile {
    pub fn as_track(&self) -> Track {
        let artists = if self.artist.is_empty() {
            Vec::new()
        } else {
            vec![ArtistRef {
                uri: String::new(),
                name: self.artist.clone(),
            }]
        };
        Track {
            uri: self.uri.clone(),
            title: self.title.clone(),
            artists,
            artist_names: if self.artist.is_empty() {
                "Unknown artist".into()
            } else {
                self.artist.clone()
            },
            album: if self.album.is_empty() {
                None
            } else {
                Some(AlbumRef {
                    uri: String::new(),
                    name: self.album.clone(),
                })
            },
            duration_ms: self.duration_ms,
            art: Default::default(),
            color: None,
            playable: true,
            explicit: false,
            track_number: 0,
            disc_number: 0,
            playcount: None,
            added_at: String::new(),
            narration: None,
        }
    }
}

pub fn registry_path() -> PathBuf {
    data_dir().join("local_files.json")
}

pub fn load_registry_from(path: &Path) -> Vec<LocalFile> {
    fs::read(path)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

pub fn load_registry() -> Vec<LocalFile> {
    load_registry_from(&registry_path())
}

pub fn save_registry_to(path: &Path, files: &[LocalFile]) -> Result<(), SpotifyError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let bytes = serde_json::to_vec_pretty(files)?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, bytes)?;
    fs::rename(&tmp, path)?;
    Ok(())
}

pub fn save_registry(files: &[LocalFile]) -> Result<(), SpotifyError> {
    save_registry_to(&registry_path(), files)
}

fn enc_component(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

// Explicit, stable non-cryptographic path tag, not a Rust-version-dependent
// DefaultHasher, and never the raw absolute path in the URI.
fn path_tag(path: &str) -> u64 {
    path.bytes().fold(0xcbf29ce484222325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3)
    })
}

fn parse_stem(stem: &str) -> (String, String) {
    if let Some((artist, title)) = stem.split_once(" - ") {
        let artist = artist.trim();
        let title = title.trim();
        if !artist.is_empty() && !title.is_empty() {
            return (artist.to_string(), title.to_string());
        }
    }
    ("Local Files".to_string(), stem.trim().to_string())
}

fn make_uri(artist: &str, album: &str, title: &str, duration_ms: u64) -> String {
    format!(
        "spotify:local:{}:{}:{}:{}",
        enc_component(artist),
        enc_component(album),
        enc_component(title),
        duration_ms
    )
}

fn collect_files(dir: &Path, out: &mut Vec<PathBuf>) -> io::Result<()> {
    let root = fs::symlink_metadata(dir)?;
    if root.file_type().is_symlink() {
        return Ok(());
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if root.file_attributes() & 0x400 != 0 {
            return Ok(());
        }
    }
    if root.is_file() {
        if dir.to_str().is_some()
            && dir.extension().and_then(|e| e.to_str())
                .is_some_and(|ext| AUDIO_EXTS.iter().any(|x| ext.eq_ignore_ascii_case(x)))
        {
            out.push(dir.to_path_buf());
        }
        return Ok(());
    }
    if !root.is_dir() {
        return Ok(());
    }
    let mut pending = vec![dir.to_path_buf()];
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(&dir)? {
            let entry = entry?;
            let kind = entry.file_type()?;
            if kind.is_symlink() {
                continue;
            }
            #[cfg(windows)]
            {
                use std::os::windows::fs::MetadataExt;
                // Do not descend through junctions or probe reparse-point files.
                if entry.metadata()?.file_attributes() & 0x400 != 0 {
                    continue;
                }
            }
            let path = entry.path();
            if kind.is_dir() {
                pending.push(path);
            } else if kind.is_file()
                && path.to_str().is_some()
                && path
                    .extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|ext| AUDIO_EXTS.iter().any(|x| ext.eq_ignore_ascii_case(x)))
            {
                out.push(path);
            }
        }
    }
    Ok(())
}

fn local_file_from_path(path: &Path) -> io::Result<Option<LocalFile>> {
    // A corrupt or unsupported audio file is skipped; a valid file keeps its
    // embedded tags, falling back to the filename and parent folder.
    let Some(info) = rustify_audio::probe_info(path) else {
        return Ok(None);
    };
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Unknown");
    let (fallback_artist, fallback_title) = parse_stem(stem);
    let artist = if info.artist.is_empty() { fallback_artist } else { info.artist };
    let title = if info.title.is_empty() { fallback_title } else { info.title };
    let album = if info.album.is_empty() {
        path.parent()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .unwrap_or("Local Files")
            .to_string()
    } else {
        info.album
    };
    let duration_ms = info.duration_ms;
    Ok(Some(LocalFile {
        uri: make_uri(&artist, &album, &title, duration_ms),
        path: path.to_path_buf(),
        title,
        artist,
        album,
        duration_ms,
    }))
}

/// Scan a snapshot first. A missing/inaccessible folder or scan I/O error
/// must not replace an otherwise valid previous index with partial results.
fn scan_registry(registry: &Path, folders: &[PathBuf]) -> Result<Vec<LocalFile>, SpotifyError> {
    // The display path may tolerate missing/bad metadata, but a writer must
    // not replace a registry it could not read or validate.
    let mut existing: Vec<LocalFile> = match fs::read(registry) {
        Ok(bytes) => serde_json::from_slice(&bytes)?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(e.into()),
    };
    let folders: Vec<_> = folders
        .iter()
        .map(std::path::absolute)
        .collect::<io::Result<_>>()?;
    let mut paths = Vec::new();
    for folder in &folders {
        collect_files(folder, &mut paths)?;
    }
    paths.sort();
    paths.dedup();

    let mut counts = HashMap::new();
    for file in &existing {
        *counts.entry(file.uri.clone()).or_insert(0usize) += 1;
    }
    let mut previous = HashMap::new();
    existing.retain(|file| {
        let old_path = std::path::absolute(&file.path).unwrap_or_else(|_| file.path.clone());
        if folders.iter().any(|folder| old_path.starts_with(folder)) {
            if counts[&file.uri] == 1 {
                previous.entry(old_path).or_insert_with(|| file.uri.clone());
            }
            false
        } else {
            true
        }
    });
    let mut allocated: HashSet<_> = counts.into_keys().collect();
    for path in paths {
        let Some(mut entry) = local_file_from_path(&path)? else {
            continue;
        };
        if let Some(uri) = previous.remove(&path) {
            entry.uri = uri;
        } else {
            // Every new file gets a path-specific tag. A removed legacy
            // unsuffixed ID cannot be assigned to a different recording.
            let tag = path_tag(path.to_str().expect("scanner requires a UTF-8 path"));
            let base = format!("{}:p{tag:016x}", entry.uri);
            let mut uri = base.clone();
            let mut serial = 0;
            while !allocated.insert(uri.clone()) {
                serial += 1;
                uri = format!("{base}-{serial}");
            }
            entry.uri = uri;
        }
        existing.push(entry);
    }
    existing.sort_by(|a, b| {
        a.artist
            .to_lowercase()
            .cmp(&b.artist.to_lowercase())
            .then_with(|| a.album.to_lowercase().cmp(&b.album.to_lowercase()))
            .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
            .then_with(|| a.path.cmp(&b.path))
    });
    save_registry_to(registry, &existing)?;
    Ok(existing)
}

/// Recursively rescan the given folders without reassigning existing local IDs.
pub fn scan_and_register(folders: &[PathBuf]) -> Result<Vec<LocalFile>, SpotifyError> {
    scan_registry(&registry_path(), folders)
}

pub fn path_for_uri(uri: &str) -> Option<PathBuf> {
    load_registry()
        .into_iter()
        .find(|f| f.uri == uri)
        .map(|f| f.path)
}

pub fn entry_for_uri(uri: &str) -> Option<LocalFile> {
    load_registry().into_iter().find(|f| f.uri == uri)
}

pub fn track_for_uri(uri: &str) -> Option<Track> {
    entry_for_uri(uri).map(|f| f.as_track())
}

pub fn all_tracks() -> Vec<Track> {
    load_registry().iter().map(LocalFile::as_track).collect()
}

/// Probe embedded artwork only on a caller-selected local path.
pub fn embedded_cover(path: &Path) -> Option<Vec<u8>> {
    rustify_audio::local::probe_embedded_cover(path)
}

/// Read an optional bounded user-provided local lyric sidecar using the
/// guarded local-artwork file policy. No network or folder scan. Comes as UTF-8.
pub fn lyric_sidecar(path: &Path) -> Option<(bool, Vec<u8>)> {
    let (timed, bytes) = rustify_audio::local::read_lyric_sidecar(path)?;
    Some((timed, rustify_audio::text::decode(&bytes).into_bytes()))
}

/// True for local-file URIs handled without any Spotify network request.
pub fn is_local_uri(uri: &str) -> bool {
    uri.starts_with("spotify:local:")
}

/// True for local-file URIs or `file://` paths.
pub fn is_playable_local(uri: &str) -> bool {
    is_local_uri(uri) || uri.starts_with("file://")
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Temp(PathBuf);
    impl Temp {
        fn new() -> Self {
            use std::sync::atomic::{AtomicU64, Ordering};
            static NEXT: AtomicU64 = AtomicU64::new(0);
            loop {
                let path = std::env::temp_dir().join(format!(
                    "rustify-local-test-{}-{}",
                    std::process::id(),
                    NEXT.fetch_add(1, Ordering::Relaxed),
                ));
                match fs::create_dir(&path) {
                    Ok(()) => return Self(path),
                    Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                    Err(e) => panic!("create test temp directory: {e}"),
                }
            }
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn wav(path: &Path, sample: i16) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut bytes = b"RIFF".to_vec();
        bytes.extend(16036u32.to_le_bytes());
        bytes.extend(b"WAVEfmt ");
        bytes.extend(16u32.to_le_bytes());
        bytes.extend(1u16.to_le_bytes());
        bytes.extend(1u16.to_le_bytes());
        bytes.extend(8000u32.to_le_bytes());
        bytes.extend(16000u32.to_le_bytes());
        bytes.extend(2u16.to_le_bytes());
        bytes.extend(16u16.to_le_bytes());
        bytes.extend(b"data");
        bytes.extend(16000u32.to_le_bytes());
        for _ in 0..8000 {
            bytes.extend(sample.to_le_bytes());
        }
        fs::write(path, bytes).unwrap();
    }

    #[test]
    fn rescanning_distinct_duplicate_recordings_preserves_the_survivor_id() {
        let tmp = Temp::new();
        let registry = tmp.0.join("local_files.json");
        let root = tmp.0.join("Music");
        let a = root.join("a/Album/Track.wav");
        let b = root.join("b/Album/Track.wav");
        wav(&a, 31);
        wav(&b, 99);

        // Seed the preceding release's exact unsuffixed and suffixed registry.
        let mut first = local_file_from_path(&a).unwrap().unwrap();
        let mut second = local_file_from_path(&b).unwrap().unwrap();
        first.uri = "spotify:local:Local%20Files:Album:Track:1000".into();
        second.uri = format!("{}:01020304", first.uri);
        save_registry_to(&registry, &[first.clone(), second.clone()]).unwrap();
        let roots = [root.clone(), root.join("b")];
        let rows = scan_registry(&registry, &roots).unwrap();
        assert_eq!(rows.len(), 2, "overlapping roots must not duplicate rows");
        assert_eq!(
            (rows[0].path.as_path(), rows[0].uri.as_str()),
            (a.as_path(), first.uri.as_str())
        );
        assert_eq!(
            (rows[1].path.as_path(), rows[1].uri.as_str()),
            (b.as_path(), second.uri.as_str())
        );

        fs::remove_file(&a).unwrap();
        let c = root.join("c/Album/Track.wav");
        wav(&c, 123);
        let rows = scan_registry(&registry, &roots).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].path, b);
        assert_eq!(rows[0].uri, second.uri);
        assert_eq!(rows[1].path, c);
        assert!(!rows.iter().any(|file| file.uri == first.uri));
        let new_uri = rows[1].uri.clone();
        assert_ne!(new_uri, second.uri);
        assert!(new_uri.contains(":p"));
        fs::remove_file(&b).unwrap();
        let after = scan_registry(&registry, &roots).unwrap();
        assert_eq!(after.len(), 1);
        assert_eq!(after[0].uri, new_uri);
    }

    #[test]
    fn skips_bad_media_and_does_not_replace_the_index_when_a_root_is_missing() {
        let tmp = Temp::new();
        let registry = tmp.0.join("local_files.json");
        let root = tmp.0.join("Music");
        let good = root.join("valid.WAV");
        wav(&good, 25);
        fs::write(root.join("corrupt.wav"), b"not audio").unwrap();
        #[cfg(unix)]
        {
            // Do not open the pipe. This verifies the scan never probes it.
            assert!(std::process::Command::new("mkfifo")
                .arg(root.join("not-a-file.wav"))
                .status()
                .unwrap()
                .success());
            std::os::unix::fs::symlink(&good, root.join("link.WAV")).unwrap();
            std::os::unix::fs::symlink(&root, root.join("loop")).unwrap();
            let mut discovered = Vec::new();
            collect_files(&root, &mut discovered).unwrap();
            discovered.sort();
            assert_eq!(discovered, vec![root.join("corrupt.wav"), good.clone()]);
        }
        let rows = scan_registry(&registry, std::slice::from_ref(&root)).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].path, good);
        assert_eq!(rows[0].duration_ms, 1000);
        let before = fs::read(&registry).unwrap();
        assert!(scan_registry(&registry, &[root, tmp.0.join("missing")]).is_err());
        assert_eq!(fs::read(&registry).unwrap(), before);
    }

    #[test]
    fn a_corrupt_existing_registry_is_not_overwritten() {
        let tmp = Temp::new();
        let registry = tmp.0.join("local_files.json");
        let root = tmp.0.join("Music");
        wav(&root.join("track.wav"), 25);
        let invalid = b"[{ incomplete registry";
        fs::write(&registry, invalid).unwrap();
        assert!(scan_registry(&registry, &[root]).is_err());
        assert_eq!(fs::read(&registry).unwrap(), invalid);
    }

    #[test]
    fn parses_artist_title_and_makes_uri() {
        let (artist, title) = parse_stem("Daft Punk - Instant Crush");
        assert_eq!(artist, "Daft Punk");
        assert_eq!(title, "Instant Crush");
        assert_eq!(
            parse_stem("Untitled"),
            ("Local Files".into(), "Untitled".into())
        );
        assert_eq!(
            make_uri("A B", "Alb", "T:1", 1234),
            "spotify:local:A%20B:Alb:T%3A1:1234"
        );
        assert!(is_local_uri("spotify:local:A:Alb:T:1234"));
    }

    #[test]
    fn tags_take_precedence_over_the_file_name_and_keep_duration() {
        let tmp = Temp::new();
        let path = tmp.0.join("Someone - Something.wav");
        let frame = |id: &[u8], text: &[u8]| {
            [id, &(text.len() as u32 + 1).to_be_bytes(), &[0, 0, 0], text].concat()
        };
        let tagged = |tag: Vec<u8>| {
            let samples = [0u8; 1600];
            let size = tag.len() as u32;
            let syncsafe = [
                ((size >> 21) & 0x7f) as u8,
                ((size >> 14) & 0x7f) as u8,
                ((size >> 7) & 0x7f) as u8,
                (size & 0x7f) as u8,
            ];
            let mut wav = [b"ID3\x03\0\0".as_slice(), &syncsafe, &tag].concat();
            wav.extend_from_slice(b"RIFF");
            wav.extend_from_slice(&(36 + samples.len() as u32).to_le_bytes());
            wav.extend_from_slice(b"WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x80\x3e\0\0\x02\0\x10\0data");
            wav.extend_from_slice(&(samples.len() as u32).to_le_bytes());
            wav.extend_from_slice(&samples);
            wav
        };
        let tags = [
            frame(b"TIT2", b"Tagged title"),
            frame(b"TPE1", b"Tagged artist"),
            frame(b"TALB", b"Tagged album"),
        ].concat();
        fs::write(&path, tagged(tags)).unwrap();
        let file = local_file_from_path(&path).unwrap().unwrap();
        assert_eq!(file.artist, "Tagged artist");
        assert_eq!(file.title, "Tagged title");
        assert_eq!(file.album, "Tagged album");
        assert_eq!(file.duration_ms, 100);
    }

    #[test]
    fn lyrics_in_windows_1251_are_read() {
        let dir = std::env::temp_dir().join(format!("rustify-local-lyrics-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let audio = dir.canonicalize().unwrap().join("song.mp3");
        fs::write(&audio, b"").unwrap();
        fs::write(audio.with_extension("lrc"), b"[00:01.00]\xc3\xf0\xf3\xef\xef\xe0 \xea\xf0\xee\xe2\xe8").unwrap();
        // A verbatim path, which canonicalize gives on Windows, is refused.
        #[cfg(windows)]
        let audio = dir.join("song.mp3");
        let (timed, bytes) = lyric_sidecar(&audio).unwrap();
        let lyrics = crate::lyrics::parse_lrc(timed, &bytes).unwrap();
        assert_eq!((lyrics.lines[0].start_ms, lyrics.lines[0].words.as_str()), (1000, "Группа крови"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rescanning_files_and_folders_is_idempotent_and_skips_invalid_audio() {
        let tmp = Temp::new();
        let registry = tmp.0.join("local_files.json");
        let root = tmp.0.join("Music");
        let valid = root.join("Artist - Track.wav");
        let single = tmp.0.join("Artist - Single.wav");
        wav(&valid, 42);
        wav(&single, 24);
        fs::write(root.join("broken.mp3"), b"not audio").unwrap();
        let roots = [single.clone(), root.clone()];

        let first = scan_registry(&registry, &roots).unwrap();
        assert_eq!(first.len(), 2);
        assert!(first.iter().any(|file| file.path == valid && file.duration_ms == 1000));
        assert!(first.iter().any(|file| file.path == single));

        let second = scan_registry(&registry, &roots).unwrap();
        assert_eq!(second.len(), 2);
        for file in &first {
            let again = second.iter().find(|item| item.path == file.path).unwrap();
            assert_eq!(again.uri, file.uri);
            assert_eq!(again.duration_ms, file.duration_ms);
        }
    }

    #[test]
    fn registry_roundtrip() {
        let tmp = Temp::new();
        let path = tmp.0.join("local_files.json");
        let files = vec![LocalFile {
            uri: "spotify:local:A:Alb:T:100".into(),
            path: PathBuf::from("C:/music/a.mp3"),
            title: "T".into(),
            artist: "A".into(),
            album: "Alb".into(),
            duration_ms: 100,
        }];
        save_registry_to(&path, &files).unwrap();
        let loaded = load_registry_from(&path);
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].uri, "spotify:local:A:Alb:T:100");
    }
}
