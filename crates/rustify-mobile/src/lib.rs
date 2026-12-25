//! The phone interface of Melora, on the same `rust-glass` renderer as the desktop app.
//!
//! On a phone, and in the preview given a folder, it plays real files. Without one it shows
//! made-up music and **playback is simulated**.

mod art;
mod bars;
mod deck;
mod device;
mod kit;
mod i18n;
mod settings_store;
pub mod library;
#[cfg(target_os = "android")]
mod platform;
mod sample;
mod saved;
mod screens;
#[cfg(target_os = "android")]
mod service;
pub mod session;
pub mod state;
pub mod streaming;
#[cfg(test)]
mod tests;

use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::sync::Arc;
use std::time::Duration;

use rust_glass::input::Key;
use rust_glass::prelude::*;
use rustify_core::catalog;

pub use device::{Access, Gate};
use library::Library;
use state::{Nav, Playback};
use streaming::{OnlineTrack, Streaming};

fn img_cache_key(url: &str) -> String {
    let mut hash = 0xcbf29ce484222325u64;
    for byte in url.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}.img")
}

pub(crate) enum SpotifyDetail {
    Album(catalog::AlbumPage),
    Playlist(catalog::PlaylistPage),
    Artist(catalog::ArtistPage),
}

/// The parts of the screen the system keeps for itself, in points.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Insets {
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub left: f32,
}

impl Insets {
    /// What a phone roughly has, for the preview: a status bar and a gesture bar.
    pub const PREVIEW: Insets = Insets {
        top: 32.0,
        right: 0.0,
        bottom: 20.0,
        left: 0.0,
    };
}

pub struct Rustify {
    pub nav: Nav,
    pub playback: Playback,
    /// What is typed into the search field.
    pub query: String,
    pub insets: Insets,
    /// The screen is wider than it is tall, as a phone on its side.
    wide: bool,
    /// The choice on Home, and the one in the library.
    facet: usize,
    filter: usize,
    /// Where the finger holds the seek bar, from 0 to 1.
    seek: Option<f32>,
    /// When the simulated clock was last moved on.
    clock: Option<f64>,
    art: art::Art,
    deck: deck::Deck,
    /// Where real music comes from. `None` with the made-up music.
    device: Option<device::Device>,
    /// The last thing that went wrong.
    pub notice: Option<String>,
    /// The listener was not shown it yet.
    unsaid: bool,
    /// Since when it is on the screen.
    said: Option<f64>,
    /// Whether we already auto-opened the browser for Spotify login.
    login_opened: bool,
    /// Another app has the sound for a while.
    interrupted: bool,
    /// What is kept between runs. `None` keeps nothing.
    keeper: Option<session::Keeper>,
    streaming: Option<Arc<Streaming>>,
    /// The query that the online search last ran.
    online_query: String,
    /// What came back from Spotify.
    online_results: Vec<OnlineTrack>,
    /// A search is running on a background thread.
    online_searching: bool,
    /// The background thread sends its answer here.
    online_receiver: Option<Receiver<Result<Vec<OnlineTrack>, String>>>,
    /// When the search query last changed, so the request is debounced.
    online_changed: Option<f64>,
    /// GPU thumbnails for the current online search results (same length as online_results).
    search_thumbs: Vec<Option<ImageId>>,
    /// Receives downloaded cover bytes: (index, bytes).
    thumb_receiver: Option<Receiver<(usize, Vec<u8>)>>,
    /// Spotify home data, loaded in background.
    spotify_home: Option<catalog::HomeData>,
    /// Background receiver for home data.
    home_receiver: Option<Receiver<Result<catalog::HomeData, String>>>,
    /// Whether a home load is in progress.
    home_loading: bool,
    /// Whether we already triggered the first home load after login.
    home_loaded_once: bool,
    /// GPU thumbnails for Spotify home cards: [section][card].
    home_thumbs: Vec<Vec<Option<ImageId>>>,
    /// Receives downloaded home cover bytes: (section_idx, card_idx, bytes).
    home_thumb_receiver: Option<Receiver<(usize, usize, Vec<u8>)>>,
    /// A Spotify entity detail page (album, playlist or artist).
    pub(crate) spotify_detail: Option<SpotifyDetail>,
    spotify_detail_receiver: Option<Receiver<Result<SpotifyDetail, String>>>,
    spotify_detail_cover: Option<ImageId>,
    pub(crate) spotify_detail_cover_bytes: Option<Vec<u8>>,
    /// JPEG cover bytes for each online track, keyed by Spotify URI.
    online_cover_bytes: std::collections::HashMap<String, Vec<u8>>,
    spotify_detail_cover_receiver: Option<Receiver<Vec<u8>>>,
    /// GPU thumbnails for artist detail shelves: [shelf][card].
    artist_shelf_thumbs: Vec<Vec<Option<ImageId>>>,
    artist_shelf_thumb_receiver: Option<Receiver<(usize, usize, Vec<u8>)>>,
    /// GPU thumbnails for detail track rows (one per track).
    pub(crate) detail_track_thumbs: Vec<Option<ImageId>>,
    /// Raw cover bytes for detail tracks, used when starting playback.
    pub(crate) detail_track_bytes: Vec<Option<Vec<u8>>>,
    detail_track_thumb_receiver: Option<Receiver<(usize, Vec<u8>)>>,
    pub(crate) spotify_library: Option<catalog::LibraryV3>,
    pub(crate) library_loading: bool,
    library_loaded_once: bool,
    library_receiver: Option<Receiver<Result<catalog::LibraryV3, String>>>,
    pub(crate) library_thumbs: Vec<Option<ImageId>>,
    library_thumb_receiver: Option<Receiver<(usize, Vec<u8>)>>,
    pub(crate) library_filter: usize,
    pub(crate) browse_cards: Option<Vec<catalog::BrowseCard>>,
    browse_loading: bool,
    browse_loaded_once: bool,
    browse_receiver: Option<Receiver<Result<Vec<catalog::BrowseCard>, String>>>,
    pub(crate) browse_thumbs: Vec<Option<ImageId>>,
    browse_thumb_receiver: Option<Receiver<(usize, Vec<u8>)>>,
    pub(crate) recent_items: Option<catalog::RecentsPage>,
    recents_loading: bool,
    recents_loaded_once: bool,
    recents_receiver: Option<Receiver<Result<catalog::RecentsPage, String>>>,
    pub(crate) recents_thumbs: Vec<Option<ImageId>>,
    recents_thumb_receiver: Option<Receiver<(usize, Vec<u8>)>>,
    restored_cover_receiver: Option<Receiver<(usize, Vec<u8>)>>,
    pub(crate) user_profile: Option<rustify_core::actions::UserProfile>,
    pub(crate) profile_avatar: Option<ImageId>,
    needs_image_refresh: bool,
    profile_loading: bool,
    profile_loaded: bool,
    profile_receiver: Option<Receiver<Result<rustify_core::actions::UserProfile, String>>>,
    profile_avatar_receiver: Option<Receiver<Vec<u8>>>,
    pub(crate) lyrics: Option<rustify_core::lyrics::Lyrics>,
    lyrics_uri: String,
    lyrics_loading: bool,
    lyrics_receiver: Option<Receiver<Result<rustify_core::lyrics::Lyrics, String>>>,
    pub(crate) audio_quality: usize,
    pub(crate) cache_limit_mb: u32,
    pub(crate) eq_enabled: bool,
    pub(crate) eq_gains: [f32; 6],
    pub(crate) eq_pro: bool,
    pub(crate) eq_detail: [f32; 6],
    pub(crate) eq_preset: usize,
    pub(crate) eq_effect: usize,
}

impl Default for Rustify {
    fn default() -> Self {
        Self::new()
    }
}

impl Rustify {
    fn with(playback: Playback, device: Option<device::Device>) -> Self {
        i18n::init();
        let saved_settings = settings_store::load();
        let audio_quality = saved_settings
            .audio_quality
            .unwrap_or_else(|| rustify_core::spclient::audio_quality().index());
        rustify_core::spclient::set_audio_quality(
            rustify_core::spclient::AudioQuality::from_index(audio_quality),
        );
        let mut app = Self {
            nav: Nav::default(),
            playback,
            query: String::new(),
            insets: Insets::PREVIEW,
            wide: false,
            facet: 0,
            filter: 0,
            seek: None,
            clock: None,
            art: art::Art::default(),
            deck: deck::Deck::default(),
            device,
            notice: None,
            unsaid: false,
            said: None,
            login_opened: false,
            interrupted: false,
            keeper: None,
            streaming: None,
            online_query: String::new(),
            online_results: Vec::new(),
            online_searching: false,
            online_receiver: None,
            online_changed: None,
            search_thumbs: Vec::new(),
            thumb_receiver: None,
            spotify_home: None,
            home_receiver: None,
            home_loading: false,
            home_loaded_once: false,
            home_thumbs: Vec::new(),
            home_thumb_receiver: None,
            spotify_detail: None,
            spotify_detail_receiver: None,
            spotify_detail_cover: None,
            spotify_detail_cover_bytes: None,
            online_cover_bytes: std::collections::HashMap::new(),
            spotify_detail_cover_receiver: None,
            artist_shelf_thumbs: Vec::new(),
            artist_shelf_thumb_receiver: None,
            detail_track_thumbs: Vec::new(),
            detail_track_bytes: Vec::new(),
            detail_track_thumb_receiver: None,
            spotify_library: None,
            library_loading: false,
            library_loaded_once: false,
            library_receiver: None,
            library_thumbs: Vec::new(),
            library_thumb_receiver: None,
            library_filter: 0,
            browse_cards: None,
            browse_loading: false,
            browse_loaded_once: false,
            browse_receiver: None,
            browse_thumbs: Vec::new(),
            browse_thumb_receiver: None,
            recent_items: None,
            recents_loading: false,
            recents_loaded_once: false,
            recents_receiver: None,
            recents_thumbs: Vec::new(),
            recents_thumb_receiver: None,
            restored_cover_receiver: None,
            user_profile: None,
            profile_avatar: None,
            needs_image_refresh: false,
            profile_loading: false,
            profile_loaded: false,
            profile_receiver: None,
            profile_avatar_receiver: None,
            lyrics: None,
            lyrics_uri: String::new(),
            lyrics_loading: false,
            lyrics_receiver: None,
            audio_quality,
            cache_limit_mb: saved_settings.cache_limit_mb.unwrap_or(512),
            eq_enabled: saved_settings.eq_enabled.unwrap_or(false),
            eq_gains: saved_settings.eq_gains.unwrap_or([0.0; 6]),
            eq_pro: saved_settings.eq_pro.unwrap_or(false),
            eq_detail: saved_settings.eq_detail.unwrap_or([0.0; 6]),
            eq_preset: saved_settings.eq_preset.unwrap_or(0),
            eq_effect: saved_settings.eq_effect.unwrap_or(0),
        };
        app.apply_eq();
        app
    }

    /// The made-up music, on Home, with a song loaded and paused.
    pub fn new() -> Self {
        let mut playback = Playback::new(Arc::new(Library::sample()));
        playback.liked.extend([0, 5, 9, 17, 23]);
        for collection in [2, 8, 4, 6] {
            playback.play(collection, 0);
        }
        playback.playing = false;
        playback.seek(0.36);
        Self::with(playback, None)
    }

    /// The audio files in `folder`, which the interface calls `label`. `access` is what has
    /// to allow reading them.
    pub fn with_folder(folder: PathBuf, label: String, access: Option<Box<dyn Access>>) -> Self {
        let device = device::Device::new(folder, label, access);
        Self::with(Playback::new(Arc::default()), Some(device))
    }

    /// What stands in the way of the music.
    pub fn gate(&self) -> Gate {
        let g = self
            .device
            .as_ref()
            .map_or(Gate::Open, |d| d.gate(&self.playback.library));
        if g == Gate::Empty && self.streaming.is_some() {
            return Gate::Open;
        }
        g
    }

    /// Drop every account-scoped result and in-flight receiver after sign-out.
    /// Keep local-device playback and the Streaming handle (it now has no credentials).
    pub(crate) fn clear_account_data(&mut self) {
        self.query.clear();
        self.nav = Nav::default();
        self.facet = 0;
        self.filter = 0;
        self.online_query.clear();
        self.online_results.clear();
        self.online_searching = false;
        self.online_receiver = None;
        self.online_changed = None;
        self.search_thumbs.clear();
        self.thumb_receiver = None;
        self.online_cover_bytes.clear();
        self.spotify_home = None;
        self.home_receiver = None;
        self.home_loading = false;
        self.home_loaded_once = false;
        self.home_thumbs.clear();
        self.home_thumb_receiver = None;
        self.spotify_detail = None;
        self.spotify_detail_receiver = None;
        self.spotify_detail_cover = None;
        self.spotify_detail_cover_bytes = None;
        self.spotify_detail_cover_receiver = None;
        self.artist_shelf_thumbs.clear();
        self.artist_shelf_thumb_receiver = None;
        self.detail_track_thumbs.clear();
        self.detail_track_bytes.clear();
        self.detail_track_thumb_receiver = None;
        self.spotify_library = None;
        self.library_loading = false;
        self.library_loaded_once = false;
        self.library_receiver = None;
        self.library_thumbs.clear();
        self.library_thumb_receiver = None;
        self.library_filter = 0;
        self.browse_cards = None;
        self.browse_loading = false;
        self.browse_loaded_once = false;
        self.browse_receiver = None;
        self.browse_thumbs.clear();
        self.browse_thumb_receiver = None;
        self.recent_items = None;
        self.recents_loading = false;
        self.recents_loaded_once = false;
        self.recents_receiver = None;
        self.recents_thumbs.clear();
        self.recents_thumb_receiver = None;
        self.restored_cover_receiver = None;
        self.user_profile = None;
        self.profile_avatar = None;
        self.needs_image_refresh = false;
        self.profile_loading = false;
        self.profile_loaded = false;
        self.profile_receiver = None;
        self.profile_avatar_receiver = None;
        self.lyrics = None;
        self.lyrics_uri.clear();
        self.lyrics_loading = false;
        self.lyrics_receiver = None;
        self.login_opened = false;
        self.notice = None;
        self.unsaid = false;
        self.said = None;
    }

    pub(crate) fn apply_eq(&self) {
        let mut cfg = rustify_audio::eq::EqConfig::basic(self.eq_enabled, self.eq_gains);
        if self.eq_pro {
            for (index, gain) in [0usize, 2, 4, 6, 9, 10].into_iter().zip(self.eq_detail) {
                cfg.gains[index] = gain;
            }
        }
        cfg.effect = rustify_audio::eq::EqEffect::from_index(self.eq_effect);
        self.deck.eq().configure(cfg);
    }

    pub fn init_streaming(&mut self, data_dir: PathBuf) {
        let s = Arc::new(Streaming::new(data_dir, self.cache_limit_mb));
        self.deck.streaming = Some(s.clone());
        self.streaming = Some(s);
    }

    /// Whether there is an audio stream, or one on its way.
    pub fn has_audio_stream(&self) -> bool {
        self.deck.is_open()
    }

    /// Lets go of what belonged to a window that is gone, before another is set up.
    pub fn window_opened(&mut self) {
        self.art = art::Art::default();
        self.clock = None;
        self.said = None;
        self.seek = None;
        if let Some(device) = &mut self.device {
            device.reopen();
        }
    }

    /// Brings the sound and the state in line, as [`deck::Deck::sync`] does.
    pub fn sync_sound(&mut self) {
        // Playing again, by whatever means, ends an interruption.
        self.interrupted &= !self.playback.playing;
        if let Some(trouble) = self.deck.sync(&mut self.playback) {
            self.notice = Some(trouble);
            self.unsaid = true;
        }
    }

    fn refresh_all_images(&mut self, ctx: &mut Context) {
        eprintln!("[lifecycle] refresh_all_images: clearing all GPU images and reloading from cache");

        // Remove all old GPU images
        for row in &self.home_thumbs {
            for id in row.iter().flatten() {
                ctx.remove_image(*id);
            }
        }
        for id in self.search_thumbs.iter().flatten() { ctx.remove_image(*id); }
        for id in self.library_thumbs.iter().flatten() { ctx.remove_image(*id); }
        for id in self.browse_thumbs.iter().flatten() { ctx.remove_image(*id); }
        for id in self.recents_thumbs.iter().flatten() { ctx.remove_image(*id); }
        for row in &self.artist_shelf_thumbs {
            for id in row.iter().flatten() { ctx.remove_image(*id); }
        }
        for id in self.detail_track_thumbs.iter().flatten() { ctx.remove_image(*id); }
        if let Some(id) = self.spotify_detail_cover { ctx.remove_image(id); }
        if let Some(id) = self.profile_avatar { ctx.remove_image(id); }

        // Reset all thumb slots to None
        for row in &mut self.home_thumbs {
            for slot in row.iter_mut() { *slot = None; }
        }
        for slot in &mut self.search_thumbs { *slot = None; }
        for slot in &mut self.library_thumbs { *slot = None; }
        for slot in &mut self.browse_thumbs { *slot = None; }
        for slot in &mut self.recents_thumbs { *slot = None; }
        for row in &mut self.artist_shelf_thumbs {
            for slot in row.iter_mut() { *slot = None; }
        }
        for slot in &mut self.detail_track_thumbs { *slot = None; }
        self.spotify_detail_cover = None;
        self.profile_avatar = None;

        // Drop any in-flight receivers (they carry stale data)
        self.home_thumb_receiver = None;
        self.thumb_receiver = None;
        self.library_thumb_receiver = None;
        self.browse_thumb_receiver = None;
        self.recents_thumb_receiver = None;
        self.artist_shelf_thumb_receiver = None;
        self.detail_track_thumb_receiver = None;
        self.spotify_detail_cover_receiver = None;

        // Reload home covers from disk cache
        if self.spotify_home.is_some() {
            self.load_cached_home(ctx);
        }

        // Reload search thumbs from online_cover_bytes
        self.reload_search_thumbs(ctx);

        // Reload library thumbs
        if self.spotify_library.is_some() {
            self.reload_library_thumbs(ctx);
        }

        // Reload browse thumbs
        if self.browse_cards.is_some() {
            self.reload_browse_thumbs(ctx);
        }

        // Reload recents thumbs
        if self.recent_items.is_some() {
            self.reload_recents_thumbs(ctx);
        }

        ctx.request_relayout();
    }

    fn reload_search_thumbs(&mut self, ctx: &mut Context) {
        let side = 200u32;
        for (i, track) in self.online_results.iter().enumerate() {
            if let Some(bytes) = self.online_cover_bytes.get(&track.uri) {
                if let Ok(img) = image::load_from_memory(bytes) {
                    let square = img.resize_to_fill(side, side, image::imageops::FilterType::Triangle).into_rgba8();
                    if i < self.search_thumbs.len() {
                        self.search_thumbs[i] = Some(ctx.add_image(side, side, square.into_raw()));
                    }
                }
            }
        }
    }

    fn reload_library_thumbs(&mut self, ctx: &mut Context) {
        let data = self.spotify_library.as_ref().unwrap();
        let cache_dir = self.streaming.as_ref().map(|s| s.img_cache_dir().to_owned());
        let urls: Vec<(usize, String)> = data.items.iter().enumerate()
            .filter_map(|(i, item)| Some((i, item.art.pick(300)?)))
            .collect();
        let side = 200u32;
        for (i, url) in &urls {
            if let Some(cache_file) = cache_dir.as_ref().map(|d| d.join(img_cache_key(url))) {
                if let Ok(bytes) = std::fs::read(&cache_file) {
                    if let Ok(img) = image::load_from_memory(&bytes) {
                        let sq = img.resize_to_fill(side, side, image::imageops::FilterType::Triangle).into_rgba8();
                        if *i < self.library_thumbs.len() {
                            self.library_thumbs[*i] = Some(ctx.add_image(side, side, sq.into_raw()));
                        }
                    }
                }
            }
        }
    }

    fn reload_browse_thumbs(&mut self, ctx: &mut Context) {
        let data = self.browse_cards.as_ref().unwrap();
        let cache_dir = self.streaming.as_ref().map(|s| s.img_cache_dir().to_owned());
        let urls: Vec<(usize, String)> = data.iter().enumerate()
            .filter_map(|(i, card)| Some((i, card.art.pick(300)?)))
            .collect();
        let side = 200u32;
        for (i, url) in &urls {
            if let Some(cache_file) = cache_dir.as_ref().map(|d| d.join(img_cache_key(url))) {
                if let Ok(bytes) = std::fs::read(&cache_file) {
                    if let Ok(img) = image::load_from_memory(&bytes) {
                        let sq = img.resize_to_fill(side, side, image::imageops::FilterType::Triangle).into_rgba8();
                        if *i < self.browse_thumbs.len() {
                            self.browse_thumbs[*i] = Some(ctx.add_image(side, side, sq.into_raw()));
                        }
                    }
                }
            }
        }
    }

    fn reload_recents_thumbs(&mut self, ctx: &mut Context) {
        let data = self.recent_items.as_ref().unwrap();
        let cache_dir = self.streaming.as_ref().map(|s| s.img_cache_dir().to_owned());
        let urls: Vec<(usize, String)> = data.items.iter().enumerate()
            .filter_map(|(i, item)| Some((i, item.art.pick(300)?)))
            .collect();
        let side = 200u32;
        for (i, url) in &urls {
            if let Some(cache_file) = cache_dir.as_ref().map(|d| d.join(img_cache_key(url))) {
                if let Ok(bytes) = std::fs::read(&cache_file) {
                    if let Ok(img) = image::load_from_memory(&bytes) {
                        let sq = img.resize_to_fill(side, side, image::imageops::FilterType::Triangle).into_rgba8();
                        if *i < self.recents_thumbs.len() {
                            self.recents_thumbs[*i] = Some(ctx.add_image(side, side, sq.into_raw()));
                        }
                    }
                }
            }
        }
    }

    fn advance(&mut self, ctx: &mut Context) {
        let before = self.clock.replace(ctx.time).unwrap_or(ctx.time);
        if let Some(device) = &mut self.device {
            device.watch(ctx.time, ctx.input.focused);
            let new = device.scanned();
            if device.waiting() {
                ctx.request_repaint_after(Duration::from_millis(100));
            }
            if let Some(new) = new {
                self.art.load(ctx, new.library.liked(), new.pictures);
                self.playback
                    .set_library(Arc::new(new.library), &mut self.nav);
                self.restore_queue();
                self.reapply_online_covers(ctx);
                self.fetch_restored_covers();
                ctx.request_relayout();
            }
        } else {
            self.playback.tick((ctx.time - before) as f32);
        }
        self.poll_online_search(ctx);
        self.poll_restored_covers(ctx);
        self.poll_spotify_home(ctx);
        self.poll_home_thumbs(ctx);
        self.poll_spotify_detail(ctx);
        self.poll_spotify_library(ctx);
        self.poll_library_thumbs(ctx);
        self.poll_browse_cards(ctx);
        self.poll_browse_thumbs(ctx);
        self.poll_recents(ctx);
        self.poll_recents_thumbs(ctx);
        self.poll_lyrics(ctx);
        self.poll_profile(ctx);
        // Trigger home, library, browse, recents and profile load on first login.
        if !self.home_loaded_once && !self.home_loading {
            if let Some(s) = &self.streaming {
                if matches!(s.login_state(), streaming::LoginState::LoggedIn { .. }) {
                    if self.spotify_home.is_none() {
                        self.load_cached_home(ctx);
                    }
                    self.load_spotify_home("");
                    self.home_loaded_once = true;
                }
            }
        }
        if !self.library_loaded_once && !self.library_loading {
            if let Some(s) = &self.streaming {
                if matches!(s.login_state(), streaming::LoginState::LoggedIn { .. }) {
                    self.load_spotify_library();
                    self.library_loaded_once = true;
                }
            }
        }
        if !self.browse_loaded_once && !self.browse_loading {
            if let Some(s) = &self.streaming {
                if matches!(s.login_state(), streaming::LoginState::LoggedIn { .. }) {
                    self.load_browse_cards();
                    self.browse_loaded_once = true;
                }
            }
        }
        if !self.recents_loaded_once && !self.recents_loading {
            if let Some(s) = &self.streaming {
                if matches!(s.login_state(), streaming::LoginState::LoggedIn { .. }) {
                    self.load_recents();
                    self.recents_loaded_once = true;
                }
            }
        }
        if !self.profile_loaded && !self.profile_loading {
            if let Some(s) = &self.streaming {
                if matches!(s.login_state(), streaming::LoginState::LoggedIn { .. }) {
                    self.load_profile();
                }
            }
        }
        // Try restoring online queue after login if the scanner found no local files.
        if let Some(k) = &self.keeper {
            if k.waiting.as_ref().is_some_and(|s| !s.online.is_empty()) {
                if let Some(s) = &self.streaming {
                    if matches!(s.login_state(), streaming::LoginState::LoggedIn { .. }) {
                        self.restore_queue();
                        self.fetch_restored_covers();
                        ctx.request_relayout();
                    }
                }
            }
        }
        if let Some(s) = &self.streaming {
            if let Some(msg) = s.take_retry_notice() {
                self.notice = Some(msg);
                self.unsaid = true;
                ctx.request_repaint();
            }
        }
        self.sync_sound();
    }

    /// Polls the online search receiver and stores results when they arrive.
    pub(crate) fn poll_online_search(&mut self, ctx: &mut Context) {
        if let Some(rx) = &self.online_receiver {
            match rx.try_recv() {
                Ok(Ok(tracks)) => {
                    for id in self.search_thumbs.drain(..).flatten() {
                        ctx.remove_image(id);
                    }
                    self.search_thumbs = vec![None; tracks.len()];
                    let urls: Vec<(usize, String)> = tracks
                        .iter()
                        .enumerate()
                        .filter_map(|(i, t)| Some((i, t.art_url.clone()?)))
                        .collect();
                    if !urls.is_empty() {
                        let cache_dir = self.streaming.as_ref().map(|s| s.img_cache_dir().to_owned());
                        let (tx, rx) = std::sync::mpsc::channel();
                        std::thread::spawn(move || {
                            let rt = tokio::runtime::Builder::new_current_thread()
                                .enable_all()
                                .build()
                                .unwrap();
                            for (i, url) in urls {
                                let cache_file = cache_dir.as_ref().map(|d| d.join(img_cache_key(&url)));
                                if let Some(bytes) = cache_file.as_ref().and_then(|f| std::fs::read(f).ok()) {
                                    let _ = tx.send((i, bytes));
                                    continue;
                                }
                                if let Ok(bytes) = rt.block_on(async {
                                    let resp = reqwest::get(&url).await?;
                                    resp.bytes().await
                                }) {
                                    let bytes = bytes.to_vec();
                                    if let Some(f) = &cache_file {
                                        let _ = std::fs::write(f, &bytes);
                                    }
                                    let _ = tx.send((i, bytes));
                                }
                            }
                        });
                        self.thumb_receiver = Some(rx);
                    }
                    self.online_results = tracks;
                    self.online_searching = false;
                    self.online_receiver = None;
                }
                Ok(Err(_)) => {
                    self.online_results.clear();
                    for id in self.search_thumbs.drain(..).flatten() {
                        ctx.remove_image(id);
                    }
                    self.thumb_receiver = None;
                    self.online_searching = false;
                    self.online_receiver = None;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.online_searching = false;
                    self.online_receiver = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
        self.poll_thumbs(ctx);
    }

    fn poll_thumbs(&mut self, ctx: &mut Context) {
        let Some(rx) = &self.thumb_receiver else { return };
        let side = 96_u32;
        let mut got = false;
        let mut count = 0u32;
        loop {
            match rx.try_recv() {
                Ok((i, data)) => {
                    if i < self.search_thumbs.len() {
                        if let Ok(img) = image::load_from_memory(&data) {
                            let square = img
                                .resize_to_fill(side, side, image::imageops::FilterType::Triangle)
                                .into_rgba8();
                            self.search_thumbs[i] = Some(ctx.add_image(side, side, square.into_raw()));
                            if let Some(t) = self.online_results.get_mut(i) {
                                t.cover = Some(data);
                            }
                            got = true;
                            count += 1;
                            if count >= 8 { break; }
                        }
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.thumb_receiver = None;
                    break;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
            }
        }
        if got {
            ctx.request_relayout();
        }
    }

    fn load_cached_home(&mut self, ctx: &mut Context) {
        let Some(s) = &self.streaming else { eprintln!("[home-cache] no streaming"); return };
        let path = s.img_cache_dir().join("home_data.json");
        let Ok(json) = std::fs::read_to_string(&path) else { eprintln!("[home-cache] no home_data.json"); return };
        let Ok(data) = serde_json::from_str::<catalog::HomeData>(&json) else { eprintln!("[home-cache] json parse fail"); return };
        eprintln!("[home-cache] loaded {} sections", data.sections.len());
        self.home_thumbs = data
            .sections
            .iter()
            .map(|s| vec![None; s.cards.len()])
            .collect();
        let mut urls: Vec<(usize, usize, String)> = data
            .sections
            .iter()
            .enumerate()
            .flat_map(|(si, section)| {
                section.cards.iter().enumerate().filter_map(move |(ci, card)| {
                    Some((si, ci, card.art.pick(300)?))
                })
            })
            .collect();
        eprintln!("[home-cache] {} urls to load", urls.len());
        if !urls.is_empty() {
            let cache_dir = self.streaming.as_ref().map(|s| s.img_cache_dir().to_owned());
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let mut need_network = Vec::new();
                let mut cached = 0u32;
                for (si, ci, url) in urls {
                    let cache_file = cache_dir.as_ref().map(|d| d.join(img_cache_key(&url)));
                    if let Some(bytes) = cache_file.as_ref().and_then(|f| std::fs::read(f).ok()) {
                        let _ = tx.send((si, ci, bytes));
                        cached += 1;
                    } else {
                        need_network.push((si, ci, url));
                    }
                }
                eprintln!("[home-cache] disk: {} cached, {} need network", cached, need_network.len());
                if !need_network.is_empty() {
                    let rt = tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()
                        .unwrap();
                    for (si, ci, url) in need_network {
                        let cache_file = cache_dir.as_ref().map(|d| d.join(img_cache_key(&url)));
                        if let Ok(bytes) = rt.block_on(async {
                            let resp = reqwest::get(&url).await?;
                            resp.bytes().await
                        }) {
                            let bytes = bytes.to_vec();
                            if let Some(f) = &cache_file {
                                let _ = std::fs::write(f, &bytes);
                            }
                            let _ = tx.send((si, ci, bytes));
                        }
                    }
                }
            });
            self.home_thumb_receiver = Some(rx);
        }
        self.spotify_home = Some(data);
        ctx.request_relayout();
    }

    /// Starts loading Spotify home data on a background thread.
    pub(crate) fn load_spotify_home(&mut self, facet: &str) {
        let streaming = match &self.streaming {
            Some(s) if matches!(s.login_state(), streaming::LoginState::LoggedIn { .. }) => {
                s.clone()
            }
            _ => return,
        };
        self.home_loading = true;
        let facet = facet.to_owned();
        let (tx, rx) = std::sync::mpsc::channel();
        self.home_receiver = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(streaming.load_home(&facet));
        });
    }

    /// Polls the home data receiver and starts downloading covers when data arrives.
    pub(crate) fn poll_spotify_home(&mut self, ctx: &mut Context) {
        let Some(rx) = &self.home_receiver else { return };
        match rx.try_recv() {
            Ok(Ok(data)) => {
                // Clear old thumbs and reload with fresh data.
                for row in self.home_thumbs.drain(..) {
                    for id in row.into_iter().flatten() {
                        ctx.remove_image(id);
                    }
                }
                self.home_thumb_receiver = None;
                self.home_thumbs = data
                    .sections
                    .iter()
                    .map(|s| vec![None; s.cards.len()])
                    .collect();
                let new_urls: Vec<(usize, usize, String)> = data
                    .sections
                    .iter()
                    .enumerate()
                    .flat_map(|(si, section)| {
                        section.cards.iter().enumerate().filter_map(move |(ci, card)| {
                            Some((si, ci, card.art.pick(300)?))
                        })
                    })
                    .collect();
                if !new_urls.is_empty() {
                    let cache_dir = self.streaming.as_ref().map(|s| s.img_cache_dir().to_owned());
                    let (tx, rx) = std::sync::mpsc::channel();
                    std::thread::spawn(move || {
                        let rt = tokio::runtime::Builder::new_current_thread()
                            .enable_all()
                            .build()
                            .unwrap();
                        for (si, ci, url) in new_urls {
                            let cache_file = cache_dir.as_ref().map(|d| d.join(img_cache_key(&url)));
                            if let Some(bytes) = cache_file.as_ref().and_then(|f| std::fs::read(f).ok()) {
                                let _ = tx.send((si, ci, bytes));
                                continue;
                            }
                            if let Ok(bytes) = rt.block_on(async {
                                let resp = reqwest::get(&url).await?;
                                resp.bytes().await
                            }) {
                                let bytes = bytes.to_vec();
                                if let Some(f) = &cache_file {
                                    let _ = std::fs::write(f, &bytes);
                                }
                                let _ = tx.send((si, ci, bytes));
                            }
                        }
                    });
                    self.home_thumb_receiver = Some(rx);
                }
                if let Some(s) = &self.streaming {
                    let path = s.img_cache_dir().join("home_data.json");
                    if let Ok(json) = serde_json::to_string(&data) {
                        let _ = std::fs::write(path, json);
                    }
                }
                self.spotify_home = Some(data);
                self.home_loading = false;
                self.home_receiver = None;
                ctx.request_relayout();
            }
            Ok(Err(_)) => {
                self.home_loading = false;
                self.home_receiver = None;
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.home_loading = false;
                self.home_receiver = None;
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
        }
    }

    /// Polls downloaded home cover images and uploads them to the GPU.
    fn poll_home_thumbs(&mut self, ctx: &mut Context) {
        let Some(rx) = &self.home_thumb_receiver else { return };
        let side = 200_u32;
        let mut got = false;
        let mut count = 0u32;
        loop {
            match rx.try_recv() {
                Ok((si, ci, data)) => {
                    if si < self.home_thumbs.len() && ci < self.home_thumbs[si].len() {
                        if let Ok(img) = image::load_from_memory(&data) {
                            let square = img
                                .resize_to_fill(side, side, image::imageops::FilterType::Triangle)
                                .into_rgba8();
                            self.home_thumbs[si][ci] =
                                Some(ctx.add_image(side, side, square.into_raw()));
                            got = true;
                            count += 1;
                            if count >= 8 { break; }
                        } else {
                            eprintln!("[home-thumbs] decode fail si={si} ci={ci} len={}", data.len());
                        }
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    eprintln!("[home-thumbs] channel done, loaded {} this frame, total filled: {}", count, self.home_thumbs.iter().flatten().filter(|t| t.is_some()).count());
                    self.home_thumb_receiver = None;
                    break;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
            }
        }
        if got {
            eprintln!("[home-thumbs] loaded {} this frame", count);
            ctx.request_relayout();
        }
    }

    pub(crate) fn load_spotify_library(&mut self) {
        let streaming = match &self.streaming {
            Some(s) if matches!(s.login_state(), streaming::LoginState::LoggedIn { .. }) => {
                s.clone()
            }
            _ => return,
        };
        self.library_loading = true;
        let (tx, rx) = std::sync::mpsc::channel();
        self.library_receiver = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(streaming.load_library());
        });
    }

    fn poll_spotify_library(&mut self, ctx: &mut Context) {
        let Some(rx) = &self.library_receiver else { return };
        match rx.try_recv() {
            Ok(Ok(data)) => {
                for id in self.library_thumbs.drain(..).flatten() {
                    ctx.remove_image(id);
                }
                self.library_thumb_receiver = None;
                self.library_thumbs = vec![None; data.items.len()];
                let urls: Vec<(usize, String)> = data
                    .items
                    .iter()
                    .enumerate()
                    .filter_map(|(i, item)| Some((i, item.art.pick(300)?)))
                    .collect();
                if !urls.is_empty() {
                    let cache_dir = self.streaming.as_ref().map(|s| s.img_cache_dir().to_owned());
                    let (tx, rx) = std::sync::mpsc::channel();
                    std::thread::spawn(move || {
                        let rt = tokio::runtime::Builder::new_current_thread()
                            .enable_all()
                            .build()
                            .unwrap();
                        for (i, url) in urls {
                            let cache_file = cache_dir.as_ref().map(|d| d.join(img_cache_key(&url)));
                            if let Some(bytes) = cache_file.as_ref().and_then(|f| std::fs::read(f).ok()) {
                                let _ = tx.send((i, bytes));
                                continue;
                            }
                            if let Ok(bytes) = rt.block_on(async {
                                let resp = reqwest::get(&url).await?;
                                resp.bytes().await
                            }) {
                                let bytes = bytes.to_vec();
                                if let Some(f) = &cache_file {
                                    let _ = std::fs::write(f, &bytes);
                                }
                                let _ = tx.send((i, bytes));
                            }
                        }
                    });
                    self.library_thumb_receiver = Some(rx);
                }
                self.spotify_library = Some(data);
                self.library_loading = false;
                self.library_receiver = None;
                ctx.request_relayout();
            }
            Ok(Err(_)) => {
                self.library_loading = false;
                self.library_receiver = None;
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.library_loading = false;
                self.library_receiver = None;
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
        }
    }

    fn poll_library_thumbs(&mut self, ctx: &mut Context) {
        let Some(rx) = &self.library_thumb_receiver else { return };
        let side = 96_u32;
        let mut got = false;
        let mut count = 0u32;
        loop {
            match rx.try_recv() {
                Ok((i, data)) => {
                    if i < self.library_thumbs.len() {
                        if let Ok(img) = image::load_from_memory(&data) {
                            let square = img
                                .resize_to_fill(side, side, image::imageops::FilterType::Triangle)
                                .into_rgba8();
                            self.library_thumbs[i] = Some(ctx.add_image(side, side, square.into_raw()));
                            got = true;
                            count += 1;
                            if count >= 8 { break; }
                        }
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.library_thumb_receiver = None;
                    break;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
            }
        }
        if got {
            ctx.request_relayout();
        }
    }

    pub(crate) fn load_browse_cards(&mut self) {
        let streaming = match &self.streaming {
            Some(s) if matches!(s.login_state(), streaming::LoginState::LoggedIn { .. }) => {
                s.clone()
            }
            _ => return,
        };
        self.browse_loading = true;
        let (tx, rx) = std::sync::mpsc::channel();
        self.browse_receiver = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(streaming.load_browse());
        });
    }

    fn poll_browse_cards(&mut self, ctx: &mut Context) {
        let Some(rx) = &self.browse_receiver else { return };
        match rx.try_recv() {
            Ok(Ok(cards)) => {
                for id in self.browse_thumbs.drain(..).flatten() {
                    ctx.remove_image(id);
                }
                self.browse_thumb_receiver = None;
                self.browse_thumbs = vec![None; cards.len()];
                let urls: Vec<(usize, String)> = cards
                    .iter()
                    .enumerate()
                    .filter_map(|(i, card)| Some((i, card.art.pick(300)?)))
                    .collect();
                if !urls.is_empty() {
                    let cache_dir = self.streaming.as_ref().map(|s| s.img_cache_dir().to_owned());
                    let (tx, rx) = std::sync::mpsc::channel();
                    std::thread::spawn(move || {
                        let rt = tokio::runtime::Builder::new_current_thread()
                            .enable_all()
                            .build()
                            .unwrap();
                        for (i, url) in urls {
                            let cache_file = cache_dir.as_ref().map(|d| d.join(img_cache_key(&url)));
                            if let Some(bytes) = cache_file.as_ref().and_then(|f| std::fs::read(f).ok()) {
                                let _ = tx.send((i, bytes));
                                continue;
                            }
                            if let Ok(bytes) = rt.block_on(async {
                                let resp = reqwest::get(&url).await?;
                                resp.bytes().await
                            }) {
                                let bytes = bytes.to_vec();
                                if let Some(f) = &cache_file {
                                    let _ = std::fs::write(f, &bytes);
                                }
                                let _ = tx.send((i, bytes));
                            }
                        }
                    });
                    self.browse_thumb_receiver = Some(rx);
                }
                self.browse_cards = Some(cards);
                self.browse_loading = false;
                self.browse_receiver = None;
                ctx.request_relayout();
            }
            Ok(Err(_)) => {
                self.browse_loading = false;
                self.browse_receiver = None;
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.browse_loading = false;
                self.browse_receiver = None;
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
        }
    }

    fn poll_browse_thumbs(&mut self, ctx: &mut Context) {
        let Some(rx) = &self.browse_thumb_receiver else { return };
        let side = 160_u32;
        let mut got = false;
        let mut count = 0u32;
        loop {
            match rx.try_recv() {
                Ok((i, data)) => {
                    if i < self.browse_thumbs.len() {
                        if let Ok(img) = image::load_from_memory(&data) {
                            let square = img
                                .resize_to_fill(side, side, image::imageops::FilterType::Triangle)
                                .into_rgba8();
                            self.browse_thumbs[i] = Some(ctx.add_image(side, side, square.into_raw()));
                            got = true;
                            count += 1;
                            if count >= 8 { break; }
                        }
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.browse_thumb_receiver = None;
                    break;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
            }
        }
        if got {
            ctx.request_relayout();
        }
    }

    pub(crate) fn load_recents(&mut self) {
        let streaming = match &self.streaming {
            Some(s) if matches!(s.login_state(), streaming::LoginState::LoggedIn { .. }) => {
                s.clone()
            }
            _ => return,
        };
        self.recents_loading = true;
        let (tx, rx) = std::sync::mpsc::channel();
        self.recents_receiver = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(streaming.load_recents());
        });
    }

    fn poll_recents(&mut self, ctx: &mut Context) {
        let Some(rx) = &self.recents_receiver else { return };
        match rx.try_recv() {
            Ok(Ok(data)) => {
                for id in self.recents_thumbs.drain(..).flatten() {
                    ctx.remove_image(id);
                }
                self.recents_thumb_receiver = None;
                self.recents_thumbs = vec![None; data.items.len()];
                let urls: Vec<(usize, String)> = data
                    .items
                    .iter()
                    .enumerate()
                    .filter_map(|(i, item)| Some((i, item.art.pick(300)?)))
                    .collect();
                if !urls.is_empty() {
                    let cache_dir = self.streaming.as_ref().map(|s| s.img_cache_dir().to_owned());
                    let (tx, rx) = std::sync::mpsc::channel();
                    std::thread::spawn(move || {
                        let rt = tokio::runtime::Builder::new_current_thread()
                            .enable_all()
                            .build()
                            .unwrap();
                        for (i, url) in urls {
                            let cache_file = cache_dir.as_ref().map(|d| d.join(img_cache_key(&url)));
                            if let Some(bytes) = cache_file.as_ref().and_then(|f| std::fs::read(f).ok()) {
                                let _ = tx.send((i, bytes));
                                continue;
                            }
                            if let Ok(bytes) = rt.block_on(async {
                                let resp = reqwest::get(&url).await?;
                                resp.bytes().await
                            }) {
                                let bytes = bytes.to_vec();
                                if let Some(f) = &cache_file {
                                    let _ = std::fs::write(f, &bytes);
                                }
                                let _ = tx.send((i, bytes));
                            }
                        }
                    });
                    self.recents_thumb_receiver = Some(rx);
                }
                self.recent_items = Some(data);
                self.recents_loading = false;
                self.recents_receiver = None;
                ctx.request_relayout();
            }
            Ok(Err(_)) => {
                self.recents_loading = false;
                self.recents_receiver = None;
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.recents_loading = false;
                self.recents_receiver = None;
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
        }
    }

    fn poll_recents_thumbs(&mut self, ctx: &mut Context) {
        let Some(rx) = &self.recents_thumb_receiver else { return };
        let side = 96_u32;
        let mut got = false;
        let mut count = 0u32;
        loop {
            match rx.try_recv() {
                Ok((i, data)) => {
                    if i < self.recents_thumbs.len() {
                        if let Ok(img) = image::load_from_memory(&data) {
                            let square = img
                                .resize_to_fill(side, side, image::imageops::FilterType::Triangle)
                                .into_rgba8();
                            self.recents_thumbs[i] = Some(ctx.add_image(side, side, square.into_raw()));
                            got = true;
                            count += 1;
                            if count >= 8 { break; }
                        }
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.recents_thumb_receiver = None;
                    break;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
            }
        }
        if got {
            ctx.request_relayout();
        }
    }

    fn load_profile(&mut self) {
        if self.profile_loading || self.profile_loaded {
            return;
        }
        let streaming = match &self.streaming {
            Some(s) if matches!(s.login_state(), streaming::LoginState::LoggedIn { .. }) => {
                s.clone()
            }
            _ => return,
        };
        self.profile_loading = true;
        let (tx, rx) = std::sync::mpsc::channel();
        self.profile_receiver = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(streaming.load_profile());
        });
    }

    fn poll_profile(&mut self, ctx: &mut Context) {
        if let Some(rx) = &self.profile_receiver {
            match rx.try_recv() {
                Ok(Ok(profile)) => {
                    let url = profile.avatar.pick(200);
                    self.user_profile = Some(profile);
                    self.profile_loading = false;
                    self.profile_loaded = true;
                    self.profile_receiver = None;
                    if let Some(url) = url {
                        let streaming = self.streaming.clone();
                        let (tx, rx) = std::sync::mpsc::channel();
                        self.profile_avatar_receiver = Some(rx);
                        std::thread::spawn(move || {
                            if let Some(s) = streaming {
                                if let Ok(bytes) = s.fetch_bytes(&url) {
                                    let _ = tx.send(bytes);
                                }
                            }
                        });
                    }
                    ctx.request_relayout();
                }
                Ok(Err(_)) => {
                    self.profile_loading = false;
                    self.profile_loaded = true;
                    self.profile_receiver = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.profile_loading = false;
                    self.profile_receiver = None;
                }
            }
        }
        if let Some(rx) = &self.profile_avatar_receiver {
            if let Ok(data) = rx.try_recv() {
                if let Ok(img) = image::load_from_memory(&data) {
                    let side = 128_u32;
                    let square = img
                        .resize_to_fill(side, side, image::imageops::FilterType::Triangle)
                        .into_rgba8();
                    self.profile_avatar = Some(ctx.add_image(side, side, square.into_raw()));
                }
                self.profile_avatar_receiver = None;
                ctx.request_relayout();
            }
        }
    }

    fn reapply_online_covers(&mut self, ctx: &mut Context) {
        if self.online_cover_bytes.is_empty() {
            return;
        }
        let library = self.playback.library.clone();
        for (uri, bytes) in &self.online_cover_bytes {
            if let Some(idx) = library
                .tracks
                .iter()
                .position(|t| t.uri.as_deref() == Some(uri))
            {
                if let Some(pic) = art::from_jpeg(bytes) {
                    self.art.extend_single(ctx, idx, pic);
                }
            }
        }
    }

    fn fetch_restored_covers(&mut self) {
        if self.restored_cover_receiver.is_some() {
            return;
        }
        let library = self.playback.library.clone();
        let urls: Vec<(usize, String)> = library
            .tracks
            .iter()
            .enumerate()
            .filter_map(|(i, t)| {
                let url = t.art_url.as_ref()?;
                if t.uri.is_some() && t.path.is_none() {
                    Some((i, url.clone()))
                } else {
                    None
                }
            })
            .collect();
        if urls.is_empty() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        self.restored_cover_receiver = Some(rx);
        let streaming = self.streaming.clone();
        let cache_dir = self.streaming.as_ref().map(|s| s.img_cache_dir().to_owned());
        std::thread::spawn(move || {
            for (idx, url) in urls {
                let cache_file = cache_dir.as_ref().map(|d| d.join(img_cache_key(&url)));
                if let Some(bytes) = cache_file.as_ref().and_then(|f| std::fs::read(f).ok()) {
                    let _ = tx.send((idx, bytes));
                    continue;
                }
                if let Some(s) = &streaming {
                    if let Ok(bytes) = s.fetch_bytes(&url) {
                        if let Some(f) = &cache_file {
                            let _ = std::fs::write(f, &bytes);
                        }
                        let _ = tx.send((idx, bytes));
                    }
                }
            }
        });
    }

    fn poll_restored_covers(&mut self, ctx: &mut Context) {
        let Some(rx) = &self.restored_cover_receiver else { return };
        let mut got = false;
        loop {
            match rx.try_recv() {
                Ok((idx, bytes)) => {
                    got = true;
                    if let Some(pic) = art::from_jpeg(&bytes) {
                        self.art.extend_single(ctx, idx, pic);
                    }
                    if let Some(uri) = self.playback.library.tracks.get(idx).and_then(|t| t.uri.clone()) {
                        self.online_cover_bytes.insert(uri, bytes);
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.restored_cover_receiver = None;
                    break;
                }
            }
        }
        if got {
            ctx.request_relayout();
        }
    }

    pub(crate) fn load_lyrics_for(&mut self, track_uri: &str) {
        if track_uri == self.lyrics_uri && (self.lyrics.is_some() || self.lyrics_loading) {
            return;
        }
        let streaming = match &self.streaming {
            Some(s) if matches!(s.login_state(), streaming::LoginState::LoggedIn { .. }) => {
                s.clone()
            }
            _ => return,
        };
        self.lyrics = None;
        self.lyrics_uri = track_uri.to_owned();
        self.lyrics_loading = true;
        let uri = track_uri.to_owned();
        let (tx, rx) = std::sync::mpsc::channel();
        self.lyrics_receiver = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(streaming.load_lyrics(&uri));
        });
    }

    fn poll_lyrics(&mut self, ctx: &mut Context) {
        let Some(rx) = &self.lyrics_receiver else { return };
        match rx.try_recv() {
            Ok(Ok(l)) => {
                self.lyrics = Some(l);
                self.lyrics_loading = false;
                self.lyrics_receiver = None;
                ctx.request_relayout();
            }
            Ok(Err(_)) => {
                self.lyrics_loading = false;
                self.lyrics_receiver = None;
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.lyrics_loading = false;
                self.lyrics_receiver = None;
            }
        }
    }

    pub(crate) fn open_spotify_detail(&mut self, uri: &str) {
        if self.spotify_detail_receiver.is_some() {
            return;
        }
        let streaming = match &self.streaming {
            Some(s) => s.clone(),
            None => return,
        };
        let uri = uri.to_owned();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(streaming.load_entity_detail(&uri));
        });
        self.spotify_detail_receiver = Some(rx);
    }

    fn poll_spotify_detail(&mut self, ctx: &mut Context) {
        if let Some(rx) = &self.spotify_detail_receiver {
            match rx.try_recv() {
                Ok(Ok(detail)) => {
                    if let Some(id) = self.spotify_detail_cover.take() {
                        ctx.remove_image(id);
                    }
                    self.spotify_detail_cover_receiver = None;
                    let art_url = match &detail {
                        SpotifyDetail::Album(p) => p.art.pick(640),
                        SpotifyDetail::Playlist(p) => p.art.pick(640),
                        SpotifyDetail::Artist(p) => {
                            p.header_art.pick(640).or_else(|| p.art.pick(640))
                        }
                    };
                    if let Some(url) = art_url {
                        let cache_dir = self.streaming.as_ref().map(|s| s.img_cache_dir().to_owned());
                        let (tx, rx) = std::sync::mpsc::channel();
                        std::thread::spawn(move || {
                            let cache_file = cache_dir.as_ref().map(|d| d.join(img_cache_key(&url)));
                            if let Some(bytes) = cache_file.as_ref().and_then(|f| std::fs::read(f).ok()) {
                                let _ = tx.send(bytes);
                                return;
                            }
                            let rt = tokio::runtime::Builder::new_current_thread()
                                .enable_all()
                                .build()
                                .unwrap();
                            if let Ok(bytes) = rt.block_on(async {
                                let resp = reqwest::get(&url).await?;
                                resp.bytes().await
                            }) {
                                let bytes = bytes.to_vec();
                                if let Some(f) = &cache_file {
                                    let _ = std::fs::write(f, &bytes);
                                }
                                let _ = tx.send(bytes);
                            }
                        });
                        self.spotify_detail_cover_receiver = Some(rx);
                    }
                    // Start downloading artist shelf thumbnails.
                    if let SpotifyDetail::Artist(ref artist) = detail {
                        for row in self.artist_shelf_thumbs.drain(..) {
                            for id in row.into_iter().flatten() {
                                ctx.remove_image(id);
                            }
                        }
                        let shelves: Vec<&[catalog::Card]> = vec![&artist.albums, &artist.singles];
                        self.artist_shelf_thumbs = shelves.iter().map(|s| vec![None; s.len()]).collect();
                        let urls: Vec<(usize, usize, String)> = shelves
                            .iter()
                            .enumerate()
                            .flat_map(|(si, cards)| {
                                cards.iter().enumerate().filter_map(move |(ci, card)| {
                                    Some((si, ci, card.art.pick(320)?))
                                })
                            })
                            .collect();
                        if !urls.is_empty() {
                            let cache_dir = self.streaming.as_ref().map(|s| s.img_cache_dir().to_owned());
                            let (tx, rx) = std::sync::mpsc::channel();
                            std::thread::spawn(move || {
                                let rt = tokio::runtime::Builder::new_current_thread()
                                    .enable_all()
                                    .build()
                                    .unwrap();
                                for (si, ci, url) in urls {
                                    let cache_file = cache_dir.as_ref().map(|d| d.join(img_cache_key(&url)));
                                    if let Some(bytes) = cache_file.as_ref().and_then(|f| std::fs::read(f).ok()) {
                                        let _ = tx.send((si, ci, bytes));
                                        continue;
                                    }
                                    if let Ok(bytes) = rt.block_on(async {
                                        let resp = reqwest::get(&url).await?;
                                        resp.bytes().await
                                    }) {
                                        let bytes = bytes.to_vec();
                                        if let Some(f) = &cache_file {
                                            let _ = std::fs::write(f, &bytes);
                                        }
                                        let _ = tx.send((si, ci, bytes));
                                    }
                                }
                            });
                            self.artist_shelf_thumb_receiver = Some(rx);
                        }
                    }
                    // Start downloading track thumbnails for album/playlist.
                    let track_list: Option<&[catalog::Track]> = match &detail {
                        SpotifyDetail::Album(p) => Some(&p.tracks),
                        SpotifyDetail::Playlist(p) => Some(&p.tracks),
                        SpotifyDetail::Artist(_) => None,
                    };
                    if let Some(tracks) = track_list {
                        for id in self.detail_track_thumbs.drain(..).flatten() {
                            ctx.remove_image(id);
                        }
                        self.detail_track_thumbs = vec![None; tracks.len()];
                        self.detail_track_bytes = vec![None; tracks.len()];
                        let urls: Vec<(usize, String)> = tracks
                            .iter()
                            .enumerate()
                            .filter_map(|(i, t)| Some((i, t.art.pick(300)?)))
                            .collect();
                        if !urls.is_empty() {
                            let cache_dir = self.streaming.as_ref().map(|s| s.img_cache_dir().to_owned());
                            let (tx, rx) = std::sync::mpsc::channel();
                            std::thread::spawn(move || {
                                let rt = tokio::runtime::Builder::new_current_thread()
                                    .enable_all()
                                    .build()
                                    .unwrap();
                                for (i, url) in urls {
                                    let cache_file = cache_dir.as_ref().map(|d| d.join(img_cache_key(&url)));
                                    if let Some(bytes) = cache_file.as_ref().and_then(|f| std::fs::read(f).ok()) {
                                        let _ = tx.send((i, bytes));
                                        continue;
                                    }
                                    if let Ok(bytes) = rt.block_on(async {
                                        let resp = reqwest::get(&url).await?;
                                        resp.bytes().await
                                    }) {
                                        let bytes = bytes.to_vec();
                                        if let Some(f) = &cache_file {
                                            let _ = std::fs::write(f, &bytes);
                                        }
                                        let _ = tx.send((i, bytes));
                                    }
                                }
                            });
                            self.detail_track_thumb_receiver = Some(rx);
                        }
                    }
                    self.spotify_detail = Some(detail);
                    self.spotify_detail_receiver = None;
                    ctx.request_relayout();
                }
                Ok(Err(_)) => {
                    self.spotify_detail_receiver = None;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.spotify_detail_receiver = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
        // Poll the cover image.
        if let Some(rx) = &self.spotify_detail_cover_receiver {
            match rx.try_recv() {
                Ok(data) => {
                    let side = 640_u32;
                    if let Ok(img) = image::load_from_memory(&data) {
                        let square = img
                            .resize_to_fill(side, side, image::imageops::FilterType::Triangle)
                            .into_rgba8();
                        self.spotify_detail_cover = Some(ctx.add_image(side, side, square.into_raw()));
                        self.spotify_detail_cover_bytes = Some(data);
                        ctx.request_relayout();
                    }
                    self.spotify_detail_cover_receiver = None;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.spotify_detail_cover_receiver = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
        self.poll_artist_shelf_thumbs(ctx);
        self.poll_detail_track_thumbs(ctx);
    }

    fn poll_artist_shelf_thumbs(&mut self, ctx: &mut Context) {
        let Some(rx) = &self.artist_shelf_thumb_receiver else { return };
        let side = 200_u32;
        let mut got = false;
        let mut count = 0u32;
        loop {
            match rx.try_recv() {
                Ok((si, ci, data)) => {
                    if si < self.artist_shelf_thumbs.len() && ci < self.artist_shelf_thumbs[si].len() {
                        if let Ok(img) = image::load_from_memory(&data) {
                            let square = img
                                .resize_to_fill(side, side, image::imageops::FilterType::Triangle)
                                .into_rgba8();
                            self.artist_shelf_thumbs[si][ci] =
                                Some(ctx.add_image(side, side, square.into_raw()));
                            got = true;
                            count += 1;
                            if count >= 8 { break; }
                        }
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.artist_shelf_thumb_receiver = None;
                    break;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
            }
        }
        if got {
            ctx.request_relayout();
        }
    }

    fn poll_detail_track_thumbs(&mut self, ctx: &mut Context) {
        let Some(rx) = &self.detail_track_thumb_receiver else { return };
        let side = 96_u32;
        let mut got = false;
        let mut count = 0u32;
        loop {
            match rx.try_recv() {
                Ok((i, data)) => {
                    if i < self.detail_track_thumbs.len() {
                        if let Ok(img) = image::load_from_memory(&data) {
                            let square = img
                                .resize_to_fill(side, side, image::imageops::FilterType::Triangle)
                                .into_rgba8();
                            self.detail_track_thumbs[i] =
                                Some(ctx.add_image(side, side, square.into_raw()));
                            got = true;
                            count += 1;
                        }
                        if i < self.detail_track_bytes.len() {
                            self.detail_track_bytes[i] = Some(data);
                        }
                        if count >= 8 { break; }
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.detail_track_thumb_receiver = None;
                    break;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
            }
        }
        if got {
            ctx.request_relayout();
        }
    }

    /// Fires an online search on a background thread when the query changed long enough ago.
    pub(crate) fn maybe_online_search(&mut self, query: &str, now: f64) {
        let streaming = match &self.streaming {
            Some(s) if matches!(s.login_state(), streaming::LoginState::LoggedIn { .. }) => {
                s.clone()
            }
            _ => return,
        };
        let trimmed = query.trim();
        if trimmed.is_empty() {
            self.online_results.clear();
            self.online_query.clear();
            self.online_changed = None;
            return;
        }
        if trimmed == self.online_query {
            return;
        }
        match self.online_changed {
            Some(t) if now - t < 0.5 => return,
            None => {
                self.online_changed = Some(now);
                return;
            }
            _ => {}
        }
        self.online_query = trimmed.to_owned();
        self.online_searching = true;
        self.online_changed = None;
        let q = trimmed.to_owned();
        let (tx, rx) = std::sync::mpsc::channel();
        self.online_receiver = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(streaming.search(&q));
        });
    }

    /// Plays a set of online tracks starting at `index`, adding them to the library.
    pub(crate) fn play_online(&mut self, ctx: &mut Context, tracks: &[OnlineTrack], index: usize) {
        use library::{Collection, Kind, Track};

        let old = &self.playback.library;
        let base_track = old.tracks.len();
        let col_index = old.collections.len();

        let mut new_tracks: Vec<Track> = old
            .tracks
            .iter()
            .map(|t| Track {
                title: t.title.clone(),
                artist: t.artist.clone(),
                album: t.album,
                seconds: t.seconds,
                path: t.path.clone(),
                genre: t.genre,
                uri: t.uri.clone(),
                art_url: t.art_url.clone(),
            })
            .collect();

        for t in tracks {
            new_tracks.push(Track {
                title: t.title.clone(),
                artist: t.artist.clone(),
                album: col_index,
                seconds: t.seconds,
                path: None,
                genre: "",
                uri: Some(t.uri.clone()),
                art_url: t.art_url.clone(),
            });
        }

        let collection = Collection {
            name: "Search results".into(),
            by: format!("{} songs from Spotify", tracks.len()),
            kind: Kind::Playlist,
            tracks: (base_track..base_track + tracks.len()).collect(),
        };

        let mut new_collections: Vec<Collection> = old
            .collections
            .iter()
            .map(|c| Collection {
                name: c.name.clone(),
                by: c.by.clone(),
                kind: c.kind,
                tracks: c.tracks.clone(),
            })
            .collect();
        new_collections.push(collection);

        let new_lib = Library {
            tracks: new_tracks,
            collections: new_collections,
            real: old.real,
        };
        let base = self.art.picture_count();
        let mut pictures = Vec::new();
        let mut track_arts = Vec::new();
        for (i, t) in tracks.iter().enumerate() {
            if let Some(pic) = t.cover.as_deref().and_then(art::from_jpeg) {
                track_arts.push(base + pictures.len());
                pictures.push(pic);
            } else {
                track_arts.push(0);
            }
            if let Some(bytes) = &t.cover {
                self.online_cover_bytes.insert(t.uri.clone(), bytes.clone());
                if let Some(url) = &t.art_url {
                    if let Some(s) = &self.streaming {
                        let _ = std::fs::write(s.img_cache_dir().join(img_cache_key(url)), bytes);
                    }
                }
            }
        }

        self.playback
            .set_library(Arc::new(new_lib), &mut self.nav);
        self.art.extend(ctx, pictures, track_arts);

        self.playback.play(col_index, index);
        self.nav.player = true;
    }

    /// At the first page there is nowhere left to go: a phone leaves the app
    /// running behind, and the preview does nothing.
    fn back(&mut self, ctx: &mut Context) {
        if self.spotify_detail.is_some() {
            self.spotify_detail = None;
            if let Some(id) = self.spotify_detail_cover.take() {
                ctx.remove_image(id);
            }
            self.spotify_detail_cover_bytes = None;
            self.spotify_detail_cover_receiver = None;
            for row in self.artist_shelf_thumbs.drain(..) {
                for id in row.into_iter().flatten() {
                    ctx.remove_image(id);
                }
            }
            self.artist_shelf_thumb_receiver = None;
            for id in self.detail_track_thumbs.drain(..).flatten() {
                ctx.remove_image(id);
            }
            self.detail_track_bytes.clear();
            self.detail_track_thumb_receiver = None;
            ctx.request_relayout();
            return;
        }
        if self.nav.back() {
            ctx.request_relayout();
        } else {
            ctx.move_to_background();
        }
    }
}

impl App for Rustify {
    fn host_window(&mut self, window: Arc<winit::window::Window>) {
        self.window_created(&window);
        if cfg!(target_os = "android") {
            self.needs_image_refresh = true;
            eprintln!("[lifecycle] host_window: scheduling image refresh on resume");
        }
    }

    fn setup(&mut self, ctx: &mut Context) {
        ctx.theme.dark = true;
        ctx.theme.accent = kit::ACCENT;
        ctx.theme.body_size = 16.0;
        ctx.theme.control_height = 48.0;
        ctx.theme.scroll_bars = false;
        // The glass of the desktop app.
        ctx.theme.thick.blur = 28.0;
        ctx.theme.regular.blur = 21.0;
        ctx.theme.glass_tint = 0.22;
        let library = &self.playback.library;
        self.art.load(ctx, library.liked(), art::drawn(library));
    }

    fn update(&mut self, ctx: &mut Context, _: &FrameInfo) {
        #[cfg(target_os = "android")]
        {
            let a = ctx.safe_area();
            self.insets = Insets {
                top: a.top,
                right: a.right,
                bottom: a.bottom,
                left: a.left,
            };
        }
        // The back gesture of a phone, or Escape in the preview.
        if ctx.input.take_key(Key::Escape) || ctx.input.take_back() {
            self.back(ctx);
        }
        if self.needs_image_refresh {
            self.needs_image_refresh = false;
            self.refresh_all_images(ctx);
        }
        self.advance(ctx);
        self.screens(ctx);
        // What was just tapped is heard without waiting for the next frame.
        self.sync_sound();
        self.show_notice(ctx);
        if self.playback.playing {
            ctx.request_repaint_after(Duration::from_millis(200));
        }
    }

    // On a Xiaomi 13T Pro (Mali, 120 Hz) a frame handed over while the GPU still draws the one
    // before now and then holds everything up for 130 ms. At 60 a second they do not meet.
    #[cfg(target_os = "android")]
    fn frame_limit(&self) -> Option<Duration> {
        Some(Duration::from_nanos(16_666_667))
    }

    // With the window gone there are no frames, but the next song still has to start. On
    // Android a thread of its own does this, see `service`.
    fn minimized_interval(&self) -> Option<Duration> {
        (self.device.is_some() && self.playback.playing).then_some(Duration::from_millis(200))
    }

    fn minimized_update(&mut self) {
        self.sync_sound();
    }
}

/// How the window or activity is opened.
pub fn options() -> Options {
    Options {
        title: "Melora mobile preview".into(),
        size: (412.0, 915.0),
        min_size: (320.0, 360.0),
        ..Default::default()
    }
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub fn android_main(app: rust_glass::AndroidApp) {
    i18n::set_system_locale(platform::system_locale(&app).as_deref());
    service::run(app);
}

#[cfg(test)]
mod account_reset_tests {
    use super::*;

    #[test]
    fn sign_out_clears_cached_account_pages_and_loaded_flags() {
        let mut app = Rustify::new();
        app.online_query = "old account query".into();
        app.online_searching = true;
        app.home_loaded_once = true;
        app.library_loaded_once = true;
        app.browse_loaded_once = true;
        app.recents_loaded_once = true;
        app.profile_loaded = true;
        app.profile_loading = true;
        app.lyrics_uri = "spotify:track:old".into();
        app.clear_account_data();
        assert!(app.online_query.is_empty() && !app.online_searching);
        assert!(!app.home_loaded_once && !app.library_loaded_once);
        assert!(!app.browse_loaded_once && !app.recents_loaded_once);
        assert!(!app.profile_loaded && !app.profile_loading);
        assert!(app.spotify_home.is_none() && app.spotify_library.is_none());
        assert!(app.browse_cards.is_none() && app.recent_items.is_none());
        assert!(app.user_profile.is_none());
        assert!(app.lyrics.is_none() && app.lyrics_uri.is_empty());
    }
}
