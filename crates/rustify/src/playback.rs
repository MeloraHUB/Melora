use super::*;
use menus::Menu;
use rustify_player::{UpcomingItem, UpcomingSource};
use std::hash::{Hash, Hasher};
struct QueueEntry {
    snapshot: usize,
    key: String,
    item: UpcomingItem,
}
impl Hash for QueueEntry {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.key.hash(state);
    }
}
use worker::{FPS, VH, VW};
const CANVAS_RETRY_DELAYS: [f64; 3] = [1.5, 4., 10.];
pub fn localized_format(label: &str) -> String {
    let (base, rate) = match label.split_once(" · ") {
        Some((base, rate)) => (base, Some(rate)),
        None => (label, None),
    };
    let base = tr(base);
    match rate {
        Some(rate) => format!("{base} · {rate}"),
        None => base.to_owned(),
    }
}
pub fn stream_badge(format_label: &str) -> Option<&'static str> {
    if format_label.starts_with("FLAC ") {
        Some(tr("Lossless"))
    } else if format_label.starts_with("Ogg Vorbis 320") {
        Some(tr("320 kbps"))
    } else if format_label.starts_with("Ogg Vorbis 160") {
        Some(tr("160 kbps"))
    } else if format_label.starts_with("Ogg Vorbis 96") {
        Some(tr("96 kbps"))
    } else {
        None
    }
}
/// Short quality line for the player bar. The boolean marks lossless playback,
/// which Spotify shows in green instead of naming the codec. Lossy streams
/// carry no line, as in Spotify.
pub fn quality_line(format_label: &str) -> Option<(String, bool)> {
    if format_label.starts_with("FLAC ") {
        Some((tr("Lossless").to_string(), true))
    } else if format_label.starts_with("Local file") {
        Some((tr("Local file").to_string(), false))
    } else {
        None
    }
}
/// What is playing, named under the streaming quality setting.
pub fn stream_name(format_label: &str) -> Option<&'static str> {
    if format_label.starts_with("FLAC 24-bit") {
        Some(tr("FLAC 24-bit"))
    } else if format_label.starts_with("FLAC 16-bit") {
        Some(tr("FLAC 16-bit"))
    } else if format_label.starts_with("FLAC ") {
        Some(tr("Lossless"))
    } else if format_label.starts_with("Ogg Vorbis") {
        Some("Ogg Vorbis")
    } else if format_label.starts_with("Local file") {
        Some(tr("Local file"))
    } else {
        None
    }
}
fn canvas_retry_delay(failures: u32) -> f64 {
    CANVAS_RETRY_DELAYS[(failures.saturating_sub(1) as usize).min(CANVAS_RETRY_DELAYS.len() - 1)]
}
#[derive(Default)]
pub struct Movie {
    pub uri: String,
    pub available: Option<bool>,
    pub info: Option<canvas::CanvasInfo>,
    pub meta_task: Option<tokio::task::JoinHandle<()>>,
    pub task: Option<tokio::task::JoinHandle<()>>,
    pub frames: Vec<Arc<Vec<u8>>>,
    pub start: f64,
    pub last_visible: f64,
    pub token: u64,
    pub meta_retry_at: f64,
    pub meta_failures: u32,
    pub video_retry_at: f64,
    pub video_failures: u32,
    tex: Option<ImageId>,
    last: usize,
    /// Opacity behind the app of this clip, and the clip fading out under it.
    shown: f32,
    old: Option<(ImageId, f32)>,
    faded_at: f64,
}
impl Movie {
    pub fn busy(&self) -> bool {
        self.meta_task.is_some() || self.task.is_some()
    }
    pub fn clear(&mut self, ctx: &mut Context) {
        self.change(ctx);
        if let Some((id, _)) = self.old.take() {
            ctx.remove_image(id)
        }
    }
    /// Forgets the track. A clip still on the backdrop stays there to fade out.
    pub fn change(&mut self, ctx: &mut Context) {
        if let Some(t) = self.meta_task.take() {
            t.abort()
        }
        self.release_video(ctx);
        *self = Self {
            token: self.token,
            old: self.old,
            faded_at: self.faded_at,
            ..Self::default()
        };
    }
    pub fn release_video(&mut self, ctx: &mut Context) {
        if let Some(t) = self.task.take() {
            t.abort()
        }
        if let Some(id) = self.tex.take() {
            // Only one clip fades out at a time: the more visible one.
            let gone = if self.shown > self.old.map_or(0., |o| o.1) {
                self.old.replace((id, self.shown)).map(|o| o.0)
            } else {
                Some(id)
            };
            if let Some(id) = gone {
                ctx.remove_image(id)
            }
        }
        self.shown = 0.;
        self.frames.clear();
        self.last = 0;
        self.video_retry_at = 0.;
        self.video_failures = 0;
    }
    pub fn next_token(&mut self) -> u64 {
        self.token = self.token.wrapping_add(1).max(1);
        self.token
    }
    pub fn meta_due(&self, now: f64) -> bool {
        now >= self.meta_retry_at
    }
    pub fn video_due(&self, now: f64) -> bool {
        now >= self.video_retry_at
    }
    pub fn meta_loaded(&mut self, info: canvas::CanvasInfo) {
        self.info = Some(info);
        self.available = Some(true);
        self.meta_failures = 0;
        self.meta_retry_at = 0.;
    }
    pub fn meta_missing(&mut self) {
        self.info = None;
        self.available = Some(false);
        self.meta_failures = 0;
        self.meta_retry_at = 0.;
    }
    pub fn meta_failed(&mut self, now: f64) {
        self.info = None;
        self.available = None;
        self.meta_failures = self.meta_failures.saturating_add(1);
        self.meta_retry_at = now + canvas_retry_delay(self.meta_failures);
    }
    pub fn video_loaded(&mut self, now: f64, frames: Vec<Arc<Vec<u8>>>) {
        self.frames = frames;
        self.available = Some(true);
        self.video_failures = 0;
        self.video_retry_at = 0.;
        self.start = now;
        self.last = 0;
    }
    pub fn video_failed(&mut self, now: f64) {
        self.frames.clear();
        self.last = 0;
        self.video_failures = self.video_failures.saturating_add(1);
        if self.video_failures >= 3 {
            self.available = Some(false);
            self.video_retry_at = f64::INFINITY;
        } else {
            self.video_retry_at = now + canvas_retry_delay(self.video_failures);
        }
    }
    pub fn light(&self) -> Option<(Color, Color)> {
        let data = self.frames.get(self.last)?;
        let w = VW as usize;
        let h = VH as usize;
        let sample = |ox: usize| {
            let (mut y, mut u, mut v) = (0., 0., 0.);
            for j in 0..8 {
                for i in 0..8 {
                    let row = (j * 2 + 1) * h / 16;
                    let col = ox + (i * 2 + 1) * w / 32;
                    let uv = w * h + row / 2 * w + (col & !1);
                    y += data[row * w + col] as f32;
                    u += data[uv] as f32;
                    v += data[uv + 1] as f32
                }
            }
            let (y, u, v) = (y / 64., (u / 64. - 128.) * 1.72, (v / 64. - 128.) * 1.72);
            let channel = |x: f32| x.clamp(0., 255.) as u32;
            Color::hex(
                (channel(y + 1.57 * v) << 16)
                    | (channel(y - 0.18 * u - 0.47 * v) << 8)
                    | channel(y + 1.85 * u),
            )
        };
        Some((sample(0), sample(w / 2)))
    }
    /// Texture with the frame for now. Every place that shows the clip calls
    /// this; only the first one in a frame uploads it.
    fn frame(&mut self, ctx: &mut Context, playing: bool, wait: f64) -> Option<ImageId> {
        if self.frames.is_empty() {
            return None;
        }
        if playing {
            let dt = (ctx.time - self.start) * FPS;
            ctx.request_repaint_after(Duration::from_secs_f64(
                ((1. - dt.fract()) / FPS).max(wait),
            ))
        } else {
            self.start = ctx.time - self.last as f64 / FPS
        }
        let idx = if playing {
            ((ctx.time - self.start) * FPS) as usize % self.frames.len()
        } else {
            self.last
        };
        if idx != self.last || self.tex.is_none() {
            self.tex = ctx.upload_nv12(self.tex, VW, VH, self.frames[idx].clone());
            self.last = idx
        }
        self.tex
    }
    /// Clips to draw behind the app with their opacity, bottom first. Call it
    /// every frame, also when `show` is off, so faded clips are freed.
    pub fn backdrop(
        &mut self,
        ctx: &mut Context,
        show: bool,
        playing: bool,
        eco: bool,
    ) -> [Option<(ImageId, f32)>; 2] {
        let step = if ctx.theme.reduce_motion {
            1.
        } else {
            (ctx.time - self.faded_at).clamp(0., 0.1) as f32 / 0.8
        };
        self.faded_at = ctx.time;
        let wait = if eco { 1. / 15. } else { 0.005 };
        let tex = if show || self.shown > 0. {
            self.frame(ctx, playing, wait)
        } else {
            None
        };
        let goal = if show && tex.is_some() { 1. } else { 0. };
        self.shown += (goal - self.shown).clamp(-step, step);
        if let Some((id, alpha)) = self.old.take() {
            if alpha > step {
                self.old = Some((id, alpha - step))
            } else {
                ctx.remove_image(id)
            }
        }
        if self.shown != goal || self.old.is_some() {
            ctx.request_repaint_after(Duration::from_millis(if eco { 66 } else { 33 }))
        }
        let ease = |(id, t): (ImageId, f32)| (id, t * t * (3. - 2. * t));
        [self.old.map(ease), tex.map(|id| ease((id, self.shown)))]
    }
    pub fn draw(&mut self, ui: &mut Ui, a: Rect, playing: bool) {
        if let Some(id) = self.frame(ui.ctx, playing, 0.005) {
            let mut p = ui.painter();
            let mask = p.add_mask(a, 30., false, Default::default());
            p.with_mask(mask, |p| p.video_nv12(a, id, VW, VH))
        }
    }
}
fn displayed_progress(position_ms: u64, duration_ms: u64, seek: Option<f32>) -> f32 {
    if let Some(seek) = seek {
        return seek.clamp(0., 1.);
    }
    // Match the normal 8 Hz playback tick so a 60 fps lyric sweep does not
    // redraw the distant progress bar and its glass every frame.
    let ms = position_ms / 125 * 125;
    (ms as f32 / duration_ms.max(1) as f32).clamp(0., 1.)
}
pub fn active_line(l: &lyrics::Lyrics, ms: u64) -> Option<usize> {
    if l.sync_type == "UNSYNCED" {
        return None;
    }
    l.lines.partition_point(|x| x.start_ms <= ms).checked_sub(1)
}
const INLINE_VOLUME_MIN: f32 = 81.;
fn compact_volume(width: f32) -> bool { width <= INLINE_VOLUME_MIN }
// Work in player-local coordinates, so window centering cannot change the
// width breakpoint or the reserved space for the volume speaker.
fn volume_region_width(bar_width: f32) -> f32 {
    let small = bar_width < 930.;
    let x = bar_width * 0.5 - if small { 13. } else { 0. };
    let width = (bar_width * 0.37).clamp(267., 600.);
    let xx = bar_width - 14. - if small { 32. * 4. } else { 37. * 5. };
    (xx - (x + width * 0.5 + 5.) - 50.).clamp(34., 193.)
}
fn volume_after_wheel(v: f32, dy: f32) -> f32 {
    (v + dy / 56. * 0.05).clamp(0., 1.)
}
fn volume_icon(v: f32) -> (Icon, &'static str) {
    if v == 0. { (Icon::VolumeX, tr("Unmute  ·  M")) }
    else if v < 0.5 { (Icon::VolumeLow, tr("Mute  ·  M")) }
    else { (Icon::Volume, tr("Mute  ·  M")) }
}
fn volume_popup_rect(screen: Rect, anchor: Rect) -> Rect {
    let w = 240.0_f32.min((screen.width() - 16.).max(0.));
    let x = (anchor.center().x - w * 0.5)
        .clamp(screen.left() + 8., (screen.right() - w - 8.).max(screen.left() + 8.));
    let y = (anchor.top() - 38. - 86.).max(screen.top() + 8.);
    rect(x, y, w, 86.)
}
fn volume_slider(ui: &mut Ui, b: Rect, v: &mut f32, locked: bool) -> bool {
    ui.in_rect("volume", b, |ui| {
        let from = ui.ctx.access_nodes().len();
        let mut changed = ui.add_enabled(!locked, |ui| {
            ui.add(Slider::new(v, 0.0..=1.0).scale(0.59).width(b.width())
                .tint(WHITE).track_color(Color::white(0.18)))
        }).changed();
        ui.ctx.access_label_since(from, tr("Volume"));
        if !locked {
            let wheel = ui.scroll_wheel(ui.make_id("volume-wheel"), b, false, true);
            let next = volume_after_wheel(*v, wheel.y);
            if next != *v {
                *v = next;
                changed = true;
            }
        }
        changed
    })
}
#[cfg(test)]
mod volume_layout_tests {
    use super::*;
    #[test]
    fn compact_volume_boundary_is_explicit() {
        for w in [34., 45.32, 80.915, 81.] { assert!(compact_volume(w)); }
        for w in [81.23, 89.42, 139.12, 193.] { assert!(!compact_volume(w)); }
        // The original wide-layout breakpoint is non-monotonic: both compact
        // ranges must retain volume access, not merely the smallest window.
        for (logical_w, compact) in [
            (640., true), (760., true), (873., true), (874., false),
            (900., false), (961., false), (962., true), (1000., true),
            (1095., true), (1096., false), (1280., false), (2560., false),
        ] {
            let b = (logical_w - 32.0_f32).min(1610.);
            let available = volume_region_width(b);
            assert!(available >= 34. && available <= 193.);
            assert_eq!(compact_volume(available), compact, "viewport {logical_w}");
        }
    }
    #[test]
    fn compact_popup_stays_above_player_and_inside_screen() {
        for (w,h) in [(640.,360.),(760.,540.),(900.,600.),(962.,600.),(1280.,720.),(2560.,1440.)] {
            let screen = rect(0., 0., w, h);
            for x in [16., w * 0.5, w - 50.] {
                let anchor = rect(x, h - 78., 34., 34.);
                let pop = volume_popup_rect(screen, anchor);
                let player_top = anchor.top() - 30.;
                assert!(pop.left() >= screen.left());
                assert!(pop.right() <= screen.right());
                assert!(pop.top() >= screen.top());
                assert!(pop.bottom() < player_top);
                assert!(pop.width() - 24. - 36. > INLINE_VOLUME_MIN);
            }
        }
    }
    #[test]
    fn speaker_and_slider_wheel_adjust_and_clamp() {
        assert!((volume_after_wheel(0.5, 56.) - 0.55).abs() < 1e-6);
        assert!((volume_after_wheel(0.5, -56.) - 0.45).abs() < 1e-6);
        assert_eq!(volume_after_wheel(0.99, 112.), 1.);
        assert_eq!(volume_after_wheel(0.01, -112.), 0.);
        assert_eq!(volume_after_wheel(0.4, 0.), 0.4);
    }
}
const MIN_TRACK_TEXT: f32 = 120.0;
const TEMPO_GAP: f32 = 12.0;
const BPM_SIZE: f32 = 11.0;
const CHIP_GAP: f32 = 3.0;
const CHIP_HEIGHT: f32 = 18.0;

fn bpm_text(bpm: f32) -> Option<String> {
    (bpm.is_finite() && bpm > 0.).then(|| format!("{:.0} BPM", bpm))
}
fn tempo_fits(width: f32, tempo_w: f32) -> bool {
    width >= MIN_TRACK_TEXT + TEMPO_GAP + tempo_w
}
struct TempoBlock {
    bpm: Option<String>,
    bpm_w: f32,
    key: Option<rustify_core::mix::Tempo>,
    chip_w: f32,
    width: f32,
}
impl TempoBlock {
    fn new(ui: &mut Ui, t: &rustify_core::mix::Tempo) -> Option<Self> {
        let bpm = bpm_text(t.bpm);
        let bpm_w = bpm.as_ref().map_or(0., |s| ui.ctx.measure(s, BPM_SIZE, Weight::Regular).x);
        let chip_w = (!t.key.is_empty()).then(|| ui.ctx.measure(&t.key, 11., Weight::Bold).x + 10.);
        let width = bpm_w.max(chip_w.unwrap_or(0.));
        (width > 0.).then(|| Self {
            bpm,
            bpm_w,
            key: chip_w.map(|_| t.clone()),
            chip_w: chip_w.unwrap_or(0.),
            width,
        })
    }
    /// BPM above the key chip. Both end at `right`.
    fn rects(&self, outer: Rect, right: f32) -> (Option<Rect>, Option<Rect>) {
        let mid = outer.center().y;
        let place = |w: f32, y: f32, h: f32| rect(right - w, y, w, h);
        match (self.bpm.is_some(), self.key.is_some()) {
            (true, true) => {
                let top = mid - (14. + CHIP_GAP + CHIP_HEIGHT) * 0.5;
                (Some(place(self.bpm_w, top, 14.)), Some(place(self.chip_w, top + 14. + CHIP_GAP, CHIP_HEIGHT)))
            }
            (true, false) => (Some(place(self.bpm_w, mid - 10., 20.)), None),
            (false, true) => (None, Some(place(self.chip_w, mid - CHIP_HEIGHT * 0.5, CHIP_HEIGHT))),
            (false, false) => (None, None),
        }
    }
    fn draw(&self, ui: &mut Ui, key: impl Hash, right: f32, outer: Rect) {
        let (bpm_a, key_a) = self.rects(outer, right);
        let Some(first) = bpm_a.or(key_a) else { return };
        let block = bpm_a.zip(key_a).map_or(first, |(a, b)| Rect {
            min: vec2(a.left().min(b.left()), a.top().min(b.top())),
            max: vec2(a.right().max(b.right()), a.bottom().max(b.bottom())),
        });
        let mut parts = Vec::with_capacity(2);
        if let Some(bpm) = &self.bpm {
            parts.push(bpm.clone());
        }
        if let Some(t) = &self.key {
            parts.push(format!("{} {}", tr("Key"), t.key));
        }
        let id = ui.make_id(key);
        if let Some(n) = ui.access(id, rust_glass::accessibility::Role::Label, block) {
            n.label(parts.join(", "));
        }
        if let (Some(a), Some(bpm)) = (bpm_a, &self.bpm) {
            text(ui, a, bpm, BPM_SIZE, Weight::Regular, MUTED);
        }
        if let (Some(a), Some(t)) = (key_a, &self.key) {
            mixer::key_chip(ui, a, t)
        }
    }
}
impl Desk {
    pub fn progress(&mut self, ui: &mut Ui, a: Rect) {
        let duration = self.audio.duration_ms.max(1);
        let mut pos = displayed_progress(self.audio.position_ms, duration, self.v.seek);
        let pad = if duration >= 3600000 { 62. } else { 46. };
        let b = sub(a, pad, 0., a.width() - 2. * pad, 32.);
        let r = ui.in_rect("seek", b, |ui| {
            ui.add(
                tint_slider(Slider::new(&mut pos, 0.0..=1.0))
                    .tracking()
                    .scale(0.52)
                    .width(b.width())
                    .track_color(Color::white(0.18)),
            )
        });
        ui.ctx.access_label(r.id, tr("Seek"));
        if r.held {
            self.v.seek = Some(pos)
        }
        if r.released || r.changed && !r.held {
            self.v.seek = None;
            if duration > 0 {
                self.seek_active((duration as f32 * pos) as u64)
            }
        }
        center(
            ui,
            sub(a, 0., 0., pad, 32.),
            &format_ms((duration as f32 * pos) as u64),
            12.,
            Weight::Medium,
            MUTED,
        );
        center(
            ui,
            sub(a, a.width() - pad, 0., pad, 32.),
            &format_ms(duration),
            12.,
            Weight::Medium,
            MUTED,
        )
    }
    fn remote_volume_locked(&self) -> bool {
        self.remote_target().is_some_and(|id| {
            self.v
                .connect
                .cluster
                .as_ref()
                .and_then(|c| c.active())
                .is_some_and(|d| d.id == id && d.disable_volume)
        })
    }
    pub fn mute(&mut self) {
        if self.remote_volume_locked() {
            return;
        }
        let volume = self.extra.toggle_mute(self.audio.volume);
        self.set_volume_active(volume);
    }
    fn current_volume(&self, remote: Option<&str>) -> f32 {
        remote.and_then(|id| self.v.connect_volume.as_ref()
            .filter(|rv| rv.target == id).map(|rv| rv.value))
            .unwrap_or(self.audio.volume)
    }
    // Keep the existing coalesced remote-volume update path for both controls.
    pub(crate) fn change_volume(&mut self, remote: Option<String>, v: f32, now: f64) {
        if self.remote_volume_locked() {
            return;
        }
        if let Some(target) = remote {
            if let Some(rv) = self.v.connect_volume.as_mut() {
                rv.target = target;
                rv.value = v;
                rv.changed_at = now;
            } else {
                self.v.connect_volume = Some(RemoteVolume {
                    target, value: v, changed_at: now, sent_at: f64::NEG_INFINITY,
                });
            }
        } else {
            self.player.set_volume(v)
        }
    }
    pub fn volume(&mut self, ui: &mut Ui, a: Rect) {
        let remote = self.remote_target().map(str::to_owned);
        let locked = self.remote_volume_locked();
        let mut v = self.current_volume(remote.as_deref());
        let (speaker, mute_label) = volume_icon(v);
        let compact = compact_volume(a.width());
        let anchor = sub(a, 0., 0., 34., 34.);
        let label = if compact {
            tr("Volume controls  ·  scroll to adjust  ·  M to mute")
        } else {
            mute_label
        };
        let clicked = ui.add_enabled(!locked, |ui| {
            icon(ui, "mute", anchor, speaker, label, self.v.volume_popup_anchor.is_some())
        });
        if locked || !compact {
            self.v.volume_popup_anchor = None;
        } else if self.v.volume_popup_anchor.is_some() {
            self.v.volume_popup_anchor = Some(anchor);
        }
        if clicked {
            if compact {
                self.v.volume_popup_anchor =
                    if self.v.volume_popup_anchor.is_some() { None } else { Some(anchor) };
            } else {
                self.mute();
            }
        }
        let mut changed = false;
        if !locked {
            let wheel = ui.scroll_wheel(ui.make_id("speaker-wheel"), anchor, false, true);
            let next = volume_after_wheel(v, wheel.y);
            changed = next != v;
            v = next;
        }
        if !compact {
            let b = sub(a, 36., 1., a.width() - 36., 32.);
            changed |= volume_slider(ui, b, &mut v, locked);
        }
        if changed {
            self.change_volume(remote, v, ui.ctx.time);
        }
    }
    pub fn volume_popup(&mut self, ctx: &mut Context) {
        let Some(anchor) = self.v.volume_popup_anchor else { return };
        if self.remote_volume_locked() || !ctx.input.focused || self.v.menu.is_some()
            || self.dj.open || self.updater.visible() || self.v.artist_modal.is_some() {
            self.v.volume_popup_anchor = None;
            return;
        }
        let b = volume_popup_rect(ctx.screen, anchor);
        if ctx.input.pressed && ctx.input.pointer.is_some_and(|p| !b.contains(p) && !anchor.contains(p)) {
            self.v.volume_popup_anchor = None;
            return;
        }
        let remote = self.remote_target().map(str::to_owned);
        let mut v = self.current_volume(remote.as_deref());
        Panel::new("volume-popup", b).corner(18.).padding(12.).order(Order::Popover)
            .show(ctx, |ui| {
                let a = ui.available();
                let percent = ((v * 100.).round() as i32).to_string();
                text(ui, sub(a, 0., 0., a.width(), 24.),
                    &tf("Volume {percent}%", &[("percent", &percent)]),
                    15., Weight::Semibold, WHITE);
                let (speaker, label) = volume_icon(v);
                if icon(ui, "popup-mute", sub(a, 0., 28., 34., 34.), speaker, label, false) {
                    self.mute();
                }
                let slider = sub(a, 36., 29., a.width() - 36., 32.);
                if volume_slider(ui, slider, &mut v, false) {
                    self.change_volume(remote, v, ui.ctx.time);
                }
            });
    }
    /// Opens the big player, or closes it.
    pub fn expand_player(&mut self, now: f64) {
        self.v.expanded ^= true;
        if !self.v.expanded {
            self.v.fullscreen = false
        } else if self.v.pane == Pane::Lyrics {
            // The lyrics that were open in the inspector move into the big player.
            self.show_mode(1, now)
        }
    }
    /// How far the change to the current track has come, from 0 to 1.
    fn track_change(&self, ui: &mut Ui) -> f32 {
        if self.extra.reduce || self.v.bar_old.is_none() {
            return 1.;
        }
        let x = stage::phase(ui.ctx.time, self.v.bar_since, 0.34);
        if x < 1. {
            ui.ctx.request_repaint()
        }
        x
    }
    /// Cover of the current track. The next one turns up from behind the old one.
    pub fn now_cover(&mut self, ui: &mut Ui, a: Rect) {
        let Some(t) = self.audio.now_playing.clone() else {
            return self.cover(ui, a, &ImageSet::default(), false, Icon::Heart);
        };
        let x = self.track_change(ui);
        let old = self.v.bar_old.clone().filter(|_| x < 0.5);
        if x >= 1. {
            return if t.narration.is_some() { dj::artwork(ui, a, &self.audio) } else { self.cover(ui, a, &t.art, false, Icon::Music) };
        }
        let angle = std::f32::consts::PI * if old.is_some() { x } else { 1. - x };
        let side = if old.is_some() { -self.v.bar_sign } else { self.v.bar_sign };
        let mid = a.center() + vec2(side * a.width() * 0.10 * angle.sin(), 0.);
        let b = Rect::from_center_size(mid, vec2(a.width() * angle.cos().max(0.03), a.height() * (1. - 0.05 * angle.sin())));
        self.cover_squashed(ui, b, &old.unwrap_or(t).art, false, Icon::Music, 1., angle.sin() * 0.4)
    }
    /// Title over artists for the current track. Without one it offers Liked Songs.
    pub fn track_line(&mut self, ui: &mut Ui, a: Rect, size: f32) {
        self.track_line_with(ui, a, size, None, false)
    }
    /// [`Self::track_line`] with Spotify's tempo and key beside the title.
    pub fn track_line_tempo(&mut self, ui: &mut Ui, a: Rect, size: f32, tempo: Option<&rustify_core::mix::Tempo>) {
        self.track_line_with(ui, a, size, tempo, true)
    }
    fn track_line_with(&mut self, ui: &mut Ui, mut a: Rect, size: f32, tempo: Option<&rustify_core::mix::Tempo>, with_tempo: bool) {
        if a.width() < 24. {
            return;
        }
        let rows = |a: Rect, three: bool| {
            let (top, low) = if three {
                (size * 1.28, size * 0.87 * 1.18)
            } else {
                (size * 1.5, size * 1.35)
            };
            let fmt = three.then(|| sub(a, 0., top + low, a.width(), (a.height() - top - low).max(0.)));
            (sub(a, 0., 0., a.width(), top), sub(a, 0., top, a.width(), low), fmt)
        };
        let Some(t) = self.audio.now_playing.clone() else {
            let (top, low, _) = rows(a, false);
            text(ui, top, tr("Nothing playing"), size, Weight::Semibold, WHITE);
            text(ui, low, tr("Press play for Liked Songs"), size * 0.87, Weight::Regular, MUTED);
            return;
        };
        let x = self.track_change(ui);
        let old_format = (x < 1.).then(|| quality_line(&self.v.bar_old_format)).flatten();
        let format_line = (self.audio.stream_format.is_some()
            && t.narration.is_none()
            && self.audio.now_playing.as_ref().is_some_and(|n| n.uri == t.uri))
        .then(|| quality_line(&self.audio.format_label))
        .flatten();
        let three = (format_line.is_some() || old_format.is_some()) && a.height() >= size * 3.05;
        fn name(t: &Track) -> &str {
            if t.title.is_empty() {
                tr("Untitled")
            } else {
                item_title(&t.uri, &t.title)
            }
        }
        let by_size = size * 0.87;
        const GAP: f32 = 8.;
        const HEART: f32 = 34.;
        let outer = a;
        let block = if with_tempo { tempo.and_then(|t| TempoBlock::new(ui, t)) } else { None };
        let show_tempo = block.as_ref().filter(|b| tempo_fits(a.width(), b.width));
        let natural = |ui: &mut Ui, t: &Track| {
            let title = ui.ctx.measure(name(t), size, Weight::Semibold).x;
            let artists = if t.artists.is_empty() {
                ui.ctx.measure(i18n::label(&t.artist_names), by_size, Weight::Regular).x
            } else {
                let sep = ui.ctx.measure(", ", by_size, Weight::Regular).x;
                t.artists.iter().map(|ar| ui.ctx.measure(&ar.name, by_size, Weight::Regular).x).sum::<f32>()
                    + sep * (t.artists.len() - 1) as f32
            };
            title.max(artists + if t.explicit { 24. } else { 0. }).ceil()
        };
        let can_like = !local_files::is_local_uri(&t.uri) && t.narration.is_none();
        let show_heart;
        if let Some(b) = show_tempo {
            // Tempo sits right after the text, with the heart after it as on Spotify's bar.
            let reserve = TEMPO_GAP + b.width;
            show_heart = can_like && a.width() >= 72. + GAP + reserve + GAP + HEART;
            let room = (a.width() - reserve - if show_heart { GAP + HEART } else { 0. }).max(0.);
            a.max.x = a.left() + natural(ui, &t).min(room);
        } else {
            show_heart = a.width() >= 72. + GAP + HEART && can_like;
            if show_heart {
                // artist_links lays out each name and separator independently.
                let column = natural(ui, &t);
                a.max.x = (a.left() + column).min(a.right() - GAP - HEART);
            }
        }
        let tempo_at = show_tempo.map(|b| (b, a.right() + TEMPO_GAP + b.width));
        let heart = tempo_at.map_or_else(
            || rect(a.right() + GAP, a.center().y - HEART * 0.5, HEART, HEART),
            |(_, right)| rect(right + GAP, a.center().y - HEART * 0.5, HEART, HEART),
        );
        let (top, low, format_rect) = rows(a, three);
        if x < 1. {
            let (clip, base, old) = (ui.clip, ui.opacity, self.v.bar_old.clone());
            ui.clip = clip.intersect(a);
            for (song, dx, alpha) in [(old.as_ref(), -26. * x, 1. - x), (Some(&t), 26. * (1. - x), x)] {
                let Some(s) = song else { continue };
                let by = vec2(dx * self.v.bar_sign, 0.);
                ui.opacity = base * alpha;
                text(ui, top.translate(by), name(s), size, Weight::Semibold, WHITE);
                let low = if s.explicit {
                    explicit_badge(ui, sub(low.translate(by), 0., 0., 17., low.height()));
                    sub(low, 24., 0., (low.width() - 24.).max(0.), low.height())
                } else {
                    low
                };
                text(ui, low.translate(by), i18n::label(&s.artist_names), size * 0.87, Weight::Regular, MUTED);
            }
            if let Some(fr) = format_rect {
                let format_color = |lossless: bool| if lossless { crate::ui_kit::SPOTIFY_GREEN } else { MUTED };
                if let Some((line, lossless)) = old_format.as_ref() {
                    ui.opacity = base * (1. - x);
                    text(ui, fr.translate(vec2(-26. * x * self.v.bar_sign, 0.)), line, size * 0.74, Weight::Regular, format_color(*lossless));
                }
                if let Some((line, lossless)) = format_line.as_ref() {
                    ui.opacity = base * x;
                    text(ui, fr.translate(vec2(26. * (1. - x) * self.v.bar_sign, 0.)), line, size * 0.74, Weight::Regular, format_color(*lossless));
                }
            }
            if with_tempo {
                // The tempo follows its song across while the next one comes in.
                ui.clip = clip.intersect(outer);
                if let Some((b, at)) = tempo_at {
                    ui.opacity = base * x;
                    b.draw(ui, "tempo", at + 26. * (1. - x) * self.v.bar_sign, outer);
                }
                let old_tempo = old.as_ref().and_then(|s| self.tempo(&s.uri).cloned());
                let old_at = old.as_ref().zip(old_tempo).and_then(|(s, t)| {
                    let b = TempoBlock::new(ui, &t)?;
                    let room = (outer.width() - TEMPO_GAP - b.width).max(0.);
                    let at = outer.left() + natural(ui, s).min(room) + TEMPO_GAP + b.width - 26. * x * self.v.bar_sign;
                    Some((b, at))
                });
                if let Some((b, at)) = old_at {
                    ui.opacity = base * (1. - x);
                    b.draw(ui, ("tempo", "old"), at, outer);
                }
            }
            (ui.clip, ui.opacity) = (clip, base);
            if show_heart {
                self.heart(ui, "like", heart, &t, 1.);
            }
            return;
        }
        self.v.right_targets.push((a, Menu::track(t.clone(), None)));
        let (r, h) = hit(ui, "title", top, name(&t));
        text(ui, top, name(&t), size, Weight::Semibold, WHITE.lerp(accent_color(), h));
        if r.clicked() {
            self.expand_player(ui.ctx.time)
        }
        let low = if t.explicit {
            explicit_badge(ui, sub(low, 0., 0., 17., low.height()));
            sub(low, 24., 0., (low.width() - 24.).max(0.), low.height())
        } else {
            low
        };
        let clip = ui.clip;
        ui.clip = clip.intersect(a);
        let menu = self.artist_line(ui, ui.make_id("by"), low, &t, by_size);
        if let (Some((line, lossless)), Some(fr)) = (format_line.as_ref(), format_rect) {
            text(
                ui,
                fr,
                line,
                size * 0.74,
                Weight::Regular,
                if *lossless { crate::ui_kit::SPOTIFY_GREEN } else { MUTED },
            );
        }
        ui.clip = clip.intersect(outer);
        if let Some((b, at)) = tempo_at {
            b.draw(ui, "tempo", at, outer);
        }
        ui.clip = clip;
        if show_heart {
            self.heart(ui, "like", heart, &t, 1.);
        }
        if r.secondary_clicked && !menu {
            self.popup(ui.ctx, Menu::track(t, None))
        }
    }
    /// Shuffle, previous, play, next, repeat around `mid`. `k` scales the buttons.
    pub fn transport(&mut self, ui: &mut Ui, mid: Vec2, k: f32) {
        let a = self.audio.clone();
        if play_in(ui, "play", Rect::from_center_size(mid, Vec2::splat(44. * k)), a.is_playing(), a.audio_loading || self.v.pending_play.is_some(), true) {
            self.toggle()
        }
        // The DJ decides the order of its set, and its speech can be skipped.
        let dj = a.context_uri == rustify_core::dj::URI;
        let speaks = a.now_playing.as_ref().is_some_and(|t| t.narration.is_some());
        let (repeat, repeats) = match a.repeat {
            _ if dj => (Icon::Music, tr("Skip speech")),
            RepeatMode::Off => (Icon::Repeat, tr("Repeat is off")),
            RepeatMode::Context => (Icon::Repeat, tr("Repeating all")),
            RepeatMode::Track => (Icon::RepeatOne, tr("Repeating this song")),
        };
        let flat = css::spotify();
        for (dx, i, label, on, shown) in [
            (-104f32, Icon::Shuffle, tr("Shuffle"), a.shuffle, !dj),
            (-54., Icon::Backward, tr("Previous"), false, true),
            (54., Icon::Forward, tr("Next"), false, true),
            (104., repeat, repeats, !dj && a.repeat != RepeatMode::Off, !dj || speaks),
        ] {
            let drawn = match i {
                Icon::Backward if flat => Icon::SkipBack,
                Icon::Forward if flat => Icon::SkipForward,
                i => i,
            };
            if shown && icon(ui, dx as i32, Rect::from_center_size(mid + vec2(dx * k, 0.), Vec2::splat(38. * k)), drawn, label, on) {
                match i {
                    Icon::Shuffle => self.toggle_shuffle_active(),
                    Icon::Backward => self.skip(-1),
                    Icon::Forward => self.skip(1),
                    Icon::Music => self.dj_skip_speech(ui.ctx),
                    _ => self.cycle_repeat_active(),
                }
            }
        }
    }
    fn steps(&mut self, ui: &mut Ui, mid: Vec2) {
        let busy = self.audio.audio_loading || self.v.pending_play.is_some();
        if icon(ui, "prev", Rect::from_center_size(mid - vec2(40., 0.), vec2(34., 34.)), Icon::Backward, tr("Previous"), false) {
            self.skip(-1)
        }
        if play(ui, "play", Rect::from_center_size(mid, vec2(38., 38.)), self.audio.is_playing(), busy) {
            self.toggle()
        }
        if icon(ui, "next", Rect::from_center_size(mid + vec2(40., 0.), vec2(34., 34.)), Icon::Forward, tr("Next"), false) {
            self.skip(1)
        }
    }
    pub fn player_more(&mut self, ctx: &mut Context) {
        let Some(home) = self.v.player_more else {
            return;
        };
        let id = Id::new("player-more");
        let details_on = self.v.pane == Pane::Details;
        let connect_on = self.v.pane == Pane::Connect;
        let expanded_on = self.v.expanded;
        let track = self
            .audio
            .now_playing
            .clone()
            .filter(|t| t.narration.is_none() && !local_files::is_local_uri(&t.uri));
        let mut action = None;
        popup(ctx, id, home, 236., |ui| {
            let row_h = 42.;
            ui.spacing = 0.;
            let add = track
                .is_some()
                .then_some((3u8, Icon::Plus, tr("Add to playlist"), false));
            for (i, icon_kind, label, on) in add.into_iter().chain([
                (0, Icon::TrackDetails, tr("Track details"), details_on),
                (1, Icon::Connect, tr("Connect"), connect_on),
                (
                    2,
                    if expanded_on {
                        Icon::ArrowsIn
                    } else {
                        Icon::ArrowsOut
                    },
                    tr("Now Playing"),
                    expanded_on,
                ),
            ]) {
                let b = row(ui, row_h);
                let (r, hover) = hit(ui, ("player-more-item", i), b, label);
                ui.painter()
                    .fill(b, 13., Color::white(if on { 0.13 } else { 0.08 * hover }));
                let color = if on { accent_color() } else { text_color() };
                ui.painter().icon(
                    rect(b.left() + 14., b.center().y - 10., 20., 20.).center(),
                    20.,
                    icon_kind,
                    color,
                );
                text(
                    ui,
                    sub(b, 46., 0., b.width() - 56., row_h),
                    label,
                    14.,
                    Weight::Medium,
                    color,
                );
                if r.clicked() {
                    action = Some(i);
                }
            }
        });
        if let Some(a) = action {
            ctx.set_popup(id, false);
            match a {
                0 => {
                    self.v.pane = if details_on {
                        Pane::None
                    } else {
                        Pane::Details
                    }
                }
                1 => {
                    if connect_on {
                        self.v.pane = Pane::None;
                    } else {
                        self.connect.refresh();
                        self.v.pane = Pane::Connect;
                    }
                }
                3 => {
                    if let Some(track) = track {
                        self.add_to_playlist(ctx, track, home);
                    }
                }
                _ => self.expand_player(ctx.time),
            }
            self.v.pane = Pane::None;
            self.v.expanded = true
        }
    }
    /// The column on the right: queue, lyrics, song details, devices, audio output.
pub fn ab_available(&self) -> bool {
        self.audio.ab_repeat_available && !self.audio.audio_loading
            && (self.audio.playing || self.audio.paused)
            && (self.remote_target().is_none() || self.v.connect_pending.is_none())
    }

pub fn ab_action(&mut self, action: rustify_player::AbRepeatAction) {
        if let Some(id) = self.remote_target().map(str::to_owned) {
            if self.v.connect_pending.is_some() {
                self.v.remote_ab.clear();
                return;
            }
            if let Some(cluster) = self.v.connect.cluster.as_ref() {
                let key = connect::AbKey::current(&self.v.connect, &id);
                if let Some((key, ms)) = self.v.remote_ab.action(key, action, &cluster.player, connect::ab_clock_ms()) {
                    let receipt = self.connect.seek_ab(key, ms);
                    self.v.remote_ab.requested(receipt, Instant::now(), ms);
                }
            } else {
                self.v.remote_ab.clear();
            }
        } else if self.ab_available() {
            self.player.send(PlayerCommand::SetAbRepeat {
                generation: self.audio.playback_generation,
                action,
            });
        }
    }

pub fn player_bar(&mut self, ui: &mut Ui, a: Rect, small: bool) {
        let w = a.width();
        let speaking = self.audio.now_playing.as_ref().is_some_and(|t| t.narration.is_some());
        if speaking {
            self.v.seek = None;
        }
        let song = self.audio.now_playing.clone();
        let tempo = song.as_ref().filter(|t| t.narration.is_none() && t.uri.starts_with("spotify:track:")).and_then(|t| {
            if let Some(tempo) = self.tempo(&t.uri).cloned() {
                return Some(tempo);
            }
            let audio = self.audio.clone();
            let ahead = audio.upcoming.iter().map(|i| i.track.uri.as_str());
            self.want_tempos(&t.uri, audio.upcoming.len(), ahead.chain([t.uri.as_str()]));
            None
        });
        let art = sub(a, 14., if small { 10. } else { 14. }, 48., 48.);
        self.now_cover(ui, art);
        let (r, h) = hit(ui, "expand", art, tr("Expand player"));
        ui.painter().fill(art, 8., Color::black(0.5 * h));
        ui.painter().icon(art.center(), 20., Icon::ArrowsOut, WHITE.fade(h));
        if r.clicked() {
            self.expand_player(ui.ctx.time)
        } else if r.secondary_clicked {
            self.song_menu(ui.ctx)
        }
        if small {
            let right = w - 44.;
            let mid = right - 62.;
            let room = mid - 57. - 8. - 74.;
            self.track_line_tempo(ui, sub(a, 74., 14., room, 48.), 14.5, tempo.as_ref());
            self.steps(ui, vec2(a.left() + mid, a.top() + 34.));
            self.more_button(ui, sub(a, right, 17., 34., 34.), false);
            if !speaking {
                self.progress(ui, sub(a, 10., 64., w - 20., 32.));
            }
            return;
        }
        let panes = w >= 620.;
        let mid_w = (w * 0.36).clamp(220., 368.);
        // Keep room for at least a short track line, then centre the transport.
        // When the full tool row would squeeze it, let the transport give way
        // just enough instead of jumping to a breakpoint.
        let track_min = 150.;
        let needed = 74. + track_min + 12. + mid_w * 0.5;
        let volume_fits = needed <= w - 260. - 12. - mid_w * 0.5;
        let tools = if volume_fits { 260. } else if panes { 124. } else { 52. };
        let limit = w - tools - 12. - mid_w * 0.5;
        let mid = (w * 0.5).clamp(needed, limit.max(needed));
        let room = (mid - mid_w * 0.5 - 12. - 74.).max(0.);
        self.track_line_tempo(ui, sub(a, 74., 17., room, 48.), 14.5, tempo.as_ref());
        self.transport(ui, vec2(a.left() + mid, a.top() + 27.), 0.82);
        if !speaking {
            self.progress(ui, sub(a, mid - mid_w * 0.5, 43., mid_w, 32.));
        }
        let x = w - 122.;
        if volume_fits {
            self.volume(ui, sub(a, x - 138., 21., 126., 34.))
        }
        if panes {
            for (n, i, label, pane) in [(0., Icon::Lyrics, "Lyrics", Pane::Lyrics), (1., Icon::MusicQueue, "Queue", Pane::Queue)] {
                if icon(ui, label, sub(a, x + n * 36., 20., 36., 36.), i, tr(label), self.v.pane == pane) {
                    self.flip(pane)
                }
            }
        }
        self.more_button(ui, sub(a, x + 72., 20., 36., 36.), volume_fits)
    }

pub fn flip(&mut self, pane: Pane) {
        self.v.pane = if self.v.pane == pane { Pane::None } else { pane };
        match self.v.pane {
            Pane::Connect => self.connect.refresh(),
            Pane::AudioOutput if self.v.outputs.is_none() => self.jobs.outputs(),
            Pane::Friends => {
                self.friends.fetched_at = None;
                self.refresh_friends()
            }
            _ => (),
        }
    }

pub fn song_menu(&mut self, ctx: &mut Context) {
        if let Some(t) = self.audio.now_playing.clone() {
            self.popup(ctx, Menu::track(t, None))
        }
    }

pub fn source_line(&self) -> String {
        let label = &self.audio.context_label;
        if self.context_is_device() {
            label.clone()
        } else {
            tf("From {label}", &[("label", label)])
        }
    }

fn context_is_device(&self) -> bool {
        let label = &self.audio.context_label;
        let on_device = tf("Playing on {device}", &[("device", "")]);
        label.starts_with(&on_device) || *label == tr("This computer") || *label == tr("Connect")
    }

pub fn more_id() -> Id {
        Id::new("player-menu")
    }

pub fn more_button(&mut self, ui: &mut Ui, a: Rect, volume: bool) {
        self.v.more = a;
        self.v.more_has_volume = volume;
        let on = ui.ctx.popup_open(Self::more_id());
        if icon(ui, "more", a, Icon::Ellipsis, tr("More controls"), on) {
            ui.ctx.toggle_popup(Self::more_id())
        }
    }

pub fn more_menu(&mut self, ctx: &mut Context, width: f32) {
        let id = Self::more_id();
        let (mut close, mut song) = (false, false);
        let volume = self.v.more_has_volume;
        let now = ctx.time;
        rust_glass::widgets::popup::popup(ctx, id, self.v.more, 232., |ui| {
            if !volume {
                let a = row(ui, 40.);
                self.volume(ui, sub(a, 6., 3., a.width() - 16., 34.))
            }
            let audio = self.audio.clone();
            if width < 560. && audio.context_uri != rustify_core::dj::URI {
                if ui.add(MenuItem::new(tr("Shuffle")).icon(Icon::Shuffle).checked(audio.shuffle)).clicked() {
                    self.toggle_shuffle_active()
                }
                let (i, label) = if audio.repeat == RepeatMode::Track { (Icon::RepeatOne, tr("Repeat this song")) } else { (Icon::Repeat, tr("Repeat")) };
                if ui.add(MenuItem::new(label).icon(i).checked(audio.repeat != RepeatMode::Off)).clicked() {
                    self.cycle_repeat_active()
                }
            }
            if let Some(t) = audio.now_playing.as_ref().filter(|t| width < 560. && t.narration.is_none() && !local_files::is_local_uri(&t.uri)) {
                if ui.add(MenuItem::new(tr("Liked")).icon(Icon::Heart).checked(self.saved(&t.uri))).clicked() {
                    self.like(ui.ctx, t)
                }
            }
            if audio.now_playing.as_ref().is_some_and(|t| t.narration.is_none()) && ui.add(MenuItem::new(tr("Song options")).icon(Icon::Music)).clicked() {
                (close, song) = (true, true)
            }
            if width < 620. {
                for (i, label, pane) in [(Icon::Lyrics, "Lyrics", Pane::Lyrics), (Icon::MusicQueue, "Queue", Pane::Queue)] {
                    if ui.add(MenuItem::new(tr(label)).icon(i).checked(self.v.pane == pane)).clicked() {
                        self.flip(pane);
                        close = true
                    }
                }
            }
            for (i, label, pane) in [(Icon::TrackDetails, "Song details", Pane::Details), (Icon::Connect, "Devices", Pane::Connect), (Icon::Volume, "Audio output", Pane::AudioOutput), (Icon::People, "Listening activity", Pane::Friends)] {
                // In the Spotify version the edge of the window opens the song.
                if pane == Pane::Details && css::spotify() {
                    continue;
                }
                if ui.add(MenuItem::new(tr(label)).icon(i).checked(self.v.pane == pane)).clicked() {
                    self.flip(pane);
                    close = true
                }
            }
            if self.movie.available == Some(true) && ui.add(MenuItem::new(tr("Canvas video")).icon(Icon::Photo).checked(self.extra.canvas)).clicked() {
                self.extra.canvas ^= true;
                self.save()
            }
            if self.can_mini_player()
                && ui.add(MenuItem::new(tr("Mini player")).icon(Icon::ArrowsIn).shortcut("Ctrl+Shift+M")).clicked()
            {
                self.v.mini_requested = true;
                close = true
            }
            let label = if self.v.fullscreen { tr("Leave full screen") } else { tr("Full screen") };
            if ui.add(MenuItem::new(label).icon(Icon::ArrowsOut).shortcut("F11")).clicked() {
                self.full_screen(now);
                close = true
            }
        });
        if close {
            ctx.set_popup(id, false)
        }
        if song {
            self.song_menu(ctx)
        }
    }

pub fn full_screen(&mut self, now: f64) {
        self.v.fullscreen ^= true;
        if self.v.fullscreen {
            self.v.searching = false;
            self.v.search_history_open = false;
            self.dj.open = false;
            self.dj.editing = false;
            if self.v.pane == Pane::Lyrics {
                self.show_mode(1, now)
            }
            self.v.pane = Pane::None;
            self.v.expanded = true
        }
    }

pub fn queue_groups(&mut self, ui: &mut Ui) {
        let audio = self.audio.clone();
        let mut counts: HashMap<String, usize> = HashMap::new();
        let mut entries = Vec::with_capacity(audio.upcoming.len());
        for (n, item) in audio.upcoming.iter().enumerate() {
            let count = counts.entry(item.track.uri.clone()).or_default();
            let key = format!("{}#{}", item.track.uri, *count);
            *count += 1;
            entries.push(QueueEntry {
                snapshot: n,
                key,
                item: item.clone(),
            });
        }
        let mut user = Vec::new();
        let mut context = Vec::new();
        let mut autoplay = Vec::new();
        for entry in entries {
            match entry.item.source {
                UpcomingSource::UserQueue(_) => user.push(entry),
                UpcomingSource::Context(_) => context.push(entry),
                UpcomingSource::Autoplay(_) => autoplay.push(entry),
            }
        }
        let flat = css::spotify();
        if !user.is_empty() {
            let label = if flat { tr("Next in queue") } else { tr("Added by you") };
            self.queue_group(ui, "queue-user", label, &mut user, true);
        }
        if !context.is_empty() {
            let label = if !flat {
                self.source_line()
            } else if audio.context_label.is_empty() || self.context_is_device() {
                tr("Next up").into()
            } else {
                tf("Next from: {label}", &[("label", &audio.context_label)])
            };
            self.queue_group(ui, "queue-context", &label, &mut context, false);
        }
        if !autoplay.is_empty() {
            let label = if flat { tr("Next up") } else { tr("Similar songs") };
            self.queue_group(ui, "queue-autoplay", label, &mut autoplay, false);
        }
    }

    pub fn inspector(&mut self, ui: &mut Ui) {
        ui.spacing = 12.;
        let pane = self.v.last_pane;
        let a = row(ui, 36.);
        if pane == Pane::Friends {
            let body = ui.available();
            return self.friends_panel(ui, a, body);
        }
        let tabs = [Pane::Queue, Pane::Lyrics, Pane::Details];
        let w = a.width() - 44.;
        if let Some(at) = tabs.iter().position(|p| *p == pane) {
            let mut n = at;
            let tab_labels = [tr("Queue tab"), tr("Lyrics tab"), tr("Details tab")];
            let natural: f32 = tab_labels.iter().map(|l| ui.ctx.measure(l, 12.8, Weight::Semibold).x + 36.).sum();
            let scale = (w / natural.max(1.)).min(1.);
            ui.in_rect("tabs", sub(a, 0., 1., w, 34.), |ui| {
                ui.add(Segmented::new(&mut n, &tab_labels).width(w).scale(scale).fit())
            });
            if n != at && self.v.pane != Pane::None {
                self.v.pane = tabs[n]
            }
        } else {
            text(ui, sub(a, 4., 0., w, 36.), if pane == Pane::Connect { tr("Devices") } else { tr("Audio output") }, 17., Weight::Bold, WHITE)
        }
        if icon(ui, "close", sub(a, a.width() - 34., 1., 34., 34.), Icon::Close, tr("Close panel"), false) {
            self.v.pane = Pane::None
        }
        match pane {
            Pane::Queue => self.queue(ui),
            Pane::Details => self.details(ui),
            Pane::Connect => self.connect_pane(ui),
            Pane::AudioOutput => self.devices(ui),
            _ => match self.audio.now_playing.clone() {
                Some(t) => self.verse(ui, ui.available(), &t, self.audio.position_ms, false),
                None => {
                    state(ui, Icon::Lyrics, tr("No lyrics yet"), tr("They appear when a song plays"), None);
                }
            },
        }
    }
    fn queue_group(
        &mut self,
        ui: &mut Ui,
        id: &'static str,
        label: &str,
        entries: &mut Vec<QueueEntry>,
        clear: bool,
    ) {
        let flat = css::spotify();
        if flat {
            let b = sidebar::side_title(ui, label, 52.);
            let more = tr("Clear");
            let w = ui.ctx.measure(more, 12.6, Weight::Bold).x + 1.;
            if clear
                && self.remote_target().is_none()
                && link_text_ex(ui, "clear", sub(b, b.width() - w, 0., w, b.height()), more, 12.6, Weight::Bold, MUTED).0
            {
                self.player.send(PlayerCommand::ClearQueue)
            }
        }
        let b = if flat { Rect::default() } else { row(ui, 32.) };
        if !flat && b.intersects(&ui.clip) {
            text(
                ui,
                sub(b, 4., 2., b.width() - 82., 26.),
                label,
                13.,
                Weight::Semibold,
                accent_color(),
            );
            if clear
                && self.remote_target().is_none()
                && pill(
                    ui,
                    "clear",
                    sub(b, b.width() - 64., 0., 64., 28.),
                    tr("Clear"),
                    None,
                    false,
                )
            {
                self.player.send(PlayerCommand::ClearQueue)
            }
        }
        if entries.is_empty() {
            return;
        }
        let before: Vec<usize> = entries.iter().map(|e| e.snapshot).collect();
        let old_keys: Vec<String> = entries.iter().map(|e| e.key.clone()).collect();
        let (changed, responses) = ui.reorder_with_responses(id, entries, |ui, entry| {
            let b = row(ui, if flat { sidebar::ROW_HEIGHT } else { 48. });
            if !b.intersects(&ui.clip) {
                return;
            }
            let t = &entry.item.track;
            let hovered = ui
                .ctx
                .input
                .pointer
                .is_some_and(|p| b.contains(p) && ui.clip.contains(p));
            let h = ui
                .ctx
                .animate_bool(ui.make_id((id, &entry.key, "hover")), hovered, Tuning::SNAP);
            if flat {
                return self.side_row(ui, b, &recent_item_from_track(t), t.explicit, h, false);
            }
            ui.painter().fill(b, 12., Color::white(0.085 * h));
            self.cover(ui, sub(b, 4., 5., 38., 38.), &t.art, false, Icon::Music);
            text(
                ui,
                sub(b, 54., 4., b.width() - 108., 22.),
                if t.title.is_empty() {
                    tr("Untitled")
                } else {
                    item_title(&t.uri, &t.title)
                },
                14.5,
                Weight::Semibold,
                WHITE,
            );
            let artist_x = if t.explicit {
                54. + explicit_badge(ui, sub(b, 54., 25., 17., 18.))
            } else {
                54.
            };
            text(
                ui,
                sub(b, artist_x, 25., (b.width() - artist_x - 52.).max(10.), 18.),
                i18n::label(&t.artist_names),
                13.5,
                Weight::Regular,
                MUTED,
            );
            right(
                ui,
                sub(b, b.width() - 52., 0., 46., 48.),
                &format_ms(t.duration_ms),
                13.5,
                Weight::Regular,
                MUTED,
            );
        });
        if changed {
            let mut from_local = 0usize;
            let mut to_local = 0usize;
            let mut best = 0usize;
            for (old_i, key) in old_keys.iter().enumerate() {
                if let Some(new_i) = entries.iter().position(|e| &e.key == key) {
                    let d = new_i.abs_diff(old_i);
                    if d > best {
                        best = d;
                        from_local = old_i;
                        to_local = new_i;
                    }
                }
            }
            if best > 0 {
                if self.remote_target().is_some() {
                    ui.ctx.toast(
                        Some(Icon::Info),
                        tr("Queue is controlled on the active device."),
                    );
                } else if let (Some(from), Some(to)) = (
                    before.get(from_local).copied(),
                    before.get(to_local).copied(),
                ) {
                    if from != to {
                        self.player.move_upcoming(from, to);
                    }
                }
            }
            return;
        }
        for (entry, r) in entries.iter().zip(responses.iter()) {
            let t = &entry.item.track;
            if r.rect.intersects(&ui.clip) {
                self.v
                    .right_targets
                    .push((r.rect, Menu::track(t.clone(), None)));
            }
            let menu = flat && r.clicked() && sidebar::pressed_menu(ui, r.rect);
            if r.clicked() && !menu {
                if self.remote_target().is_some() {
                    ui.ctx.toast(
                        Some(Icon::Info),
                        tr("Queue is controlled on the active device."),
                    );
                } else {
                    self.player.play_upcoming(entry.snapshot)
                }
            }
            if r.secondary_clicked || menu {
                self.popup(ui.ctx, Menu::track(t.clone(), None))
            }
        }
    }
    /// What comes next. The current track stays out, the player already shows it.
    pub fn queue(&mut self, ui: &mut Ui) {
        let audio = self.audio.clone();
        if audio.upcoming.is_empty() {
            state(ui, Icon::Queue, tr("Nothing up next"), tr("Right-click a song to queue it"), None);
            return;
        }
        let mut counts: HashMap<String, usize> = HashMap::new();
        let mut entries = Vec::with_capacity(audio.upcoming.len());
        for (n, item) in audio.upcoming.iter().enumerate() {
            let count = counts.entry(item.track.uri.clone()).or_default();
            let key = format!("{}#{}", item.track.uri, *count);
            *count += 1;
            entries.push(QueueEntry {
                snapshot: n,
                key,
                item: item.clone(),
            });
        }
        let mut user = Vec::new();
        let mut context = Vec::new();
        let mut autoplay = Vec::new();
        for entry in entries {
            match entry.item.source {
                UpcomingSource::UserQueue(_) => user.push(entry),
                UpcomingSource::Context(_) => context.push(entry),
                UpcomingSource::Autoplay(_) => autoplay.push(entry),
            }
        }
        ScrollArea::new().id("next").fade(6., 28.).show(ui, |ui| {
            ui.spacing = 2.;
            if !user.is_empty() {
                self.queue_group(ui, "queue-user", tr("Added by you"), &mut user, true);
            }
            if !context.is_empty() {
                let label = self.source_line();
                self.queue_group(ui, "queue-context", &label, &mut context, false);
            }
            if !autoplay.is_empty() {
                self.queue_group(ui, "queue-autoplay", tr("Similar songs"), &mut autoplay, false);
            }
        })
    }
    pub fn bar(&mut self, ui: &mut Ui, a: Rect) {
        let audio = self.audio.clone();
        let song = audio.now_playing.clone();
        let tempo = song.as_ref()
            .filter(|t| t.narration.is_none() && t.uri.starts_with("spotify:track:"))
            .and_then(|t| {
                if let Some(tempo) = self.tempo(&t.uri).cloned() {
                    return Some(tempo);
                }
                let ahead = audio.upcoming.iter().map(|item| item.track.uri.as_str());
                self.want_tempos(&t.uri, audio.upcoming.len(), ahead.chain([t.uri.as_str()]));
                None
            });
        let w = a.width();
        let small = w < 930.;
        let x = a.center().x - if small { 13. } else { 0. };
        let width = (w * 0.37).clamp(267., 600.);
        let edge = x - width * 0.5;
        let cover = sub(a, 15., 15., 64., 64.);
        if let Some(t) = &audio.now_playing {
            let old = self.v.bar_old.clone();
            let sign = self.v.bar_sign;
            let ease = if old.is_some() && !self.extra.reduce {
                stage::phase(ui.ctx.time, self.v.bar_since, 0.34)
            } else {
                1.
            };
            let sliding = ease < 1. && old.is_some();
            if sliding {
                ui.ctx.request_repaint();
            }
            if sliding {
                if ease < 0.5 {
                    if let Some(old) = &old {
                        let p = (ease / 0.5).clamp(0., 1.);
                        let ang = p * std::f32::consts::FRAC_PI_2;
                        let c = vec2(
                            cover.center().x - sign * cover.width() * 0.10 * ang.sin(),
                            cover.center().y,
                        );
                        let cb = Rect::from_center_size(
                            c,
                            vec2(
                                cover.width() * ang.cos().max(0.03),
                                cover.height() * (1. - 0.05 * ang.sin()),
                            ),
                        );
                        self.cover_squashed(
                            ui,
                            cb,
                            &old.art,
                            false,
                            Icon::Music,
                            1.,
                            ang.sin() * 0.4,
                        );
                    }
                } else {
                    let q = ((ease - 0.5) / 0.5).clamp(0., 1.);
                    let ang = (1. - q) * std::f32::consts::FRAC_PI_2;
                    let c = vec2(
                        cover.center().x + sign * cover.width() * 0.10 * ang.sin(),
                        cover.center().y,
                    );
                    let cb = Rect::from_center_size(
                        c,
                        vec2(
                            cover.width() * ang.cos().max(0.03),
                            cover.height() * (1. - 0.05 * ang.sin()),
                        ),
                    );
                    self.cover_squashed(ui, cb, &t.art, false, Icon::Music, 1., ang.sin() * 0.32);
                }
            } else if t.narration.is_some() {
                dj::artwork(ui, cover, &audio);
            } else {
                self.cover(ui, cover, &t.art, false, Icon::Music);
            }
            if hit(ui, "full", cover, tr("Now Playing")).0.clicked() {
                self.expand_player(ui.ctx.time)
            }
            let lossless = audio.format_label.starts_with("FLAC ");
            let badge = if sliding {
                None
            } else {
                stream_badge(&audio.format_label)
            };
            let badge_w = badge
                .map(|b| ui.ctx.measure(b, 11., Weight::Semibold).x + 18.)
                .unwrap_or(0.);
            let reserve = if badge.is_some() && !small {
                badge_w + 8.
            } else {
                0.
            };
            let tempo_block = tempo.as_ref().and_then(|value| TempoBlock::new(ui, value));
            let base_room = edge - a.left() - if small { 95. } else { 141. } - reserve;
            let tempo_w = tempo_block.as_ref()
                .filter(|block| base_room >= 110. + 8. + block.width)
                .map(|block| block.width + 8.)
                .unwrap_or(0.);
            let tw = (base_room - tempo_w).max(0.);
            let title = sub(a, 92., 17., tw, 28.);
            let ar = sub(a, 92., 45., tw, 26.);
            let mut secondary = false;
            if sliding {
                let clip = ui.clip;
                let base = ui.opacity;
                let dx_old = -sign * 26. * ease;
                let dx_new = sign * 26. * (1. - ease);
                let old_alpha = (1. - ease).clamp(0., 1.);
                let new_alpha = ease.clamp(0., 1.);
                ui.clip = clip.intersect(title);
                if let Some(old) = &old {
                    ui.opacity = base * old_alpha;
                    text(
                        ui,
                        title.translate(vec2(dx_old, 0.)),
                        &old.title,
                        16.,
                        Weight::Semibold,
                        WHITE,
                    );
                }
                ui.opacity = base * new_alpha;
                text(
                    ui,
                    title.translate(vec2(dx_new, 0.)),
                    &t.title,
                    16.,
                    Weight::Semibold,
                    WHITE,
                );
                ui.clip = clip.intersect(ar);
                if let Some(old) = &old {
                    ui.opacity = base * old_alpha;
                    text(
                        ui,
                        ar.translate(vec2(dx_old, 0.)),
                        &old.artist_names,
                        14.,
                        Weight::Regular,
                        MUTED,
                    );
                }
                ui.opacity = base * new_alpha;
                text(
                    ui,
                    ar.translate(vec2(dx_new, 0.)),
                    &t.artist_names,
                    14.,
                    Weight::Regular,
                    MUTED,
                );
                ui.opacity = base;
                ui.clip = clip;
            } else {
                let (r, h) = hit(ui, "title", title, &t.title);
                text(
                    ui,
                    title,
                    &t.title,
                    16.,
                    Weight::Semibold,
                    WHITE.lerp(ACCENT, h),
                );
                if r.clicked() {
                    self.expand_player(ui.ctx.time)
                }
                self.v
                    .right_targets
                    .push((cover.union(title).union(ar), Menu::track(t.clone(), None)));
                let mut artist_targets = Vec::new();
                let artist_hit = artist_links(
                    ui,
                    ui.make_id("bar-artists"),
                    ar,
                    &t.artists,
                    &t.artist_names,
                    14.,
                    Weight::Regular,
                    MUTED,
                    &mut artist_targets,
                );
                for (rect, artist) in artist_targets {
                    self.v.right_targets.push((rect, Menu::artist(artist)));
                }
                let mut artist_menu = false;
                if let Some(hit) = artist_hit {
                    if hit.secondary {
                        self.popup(ui.ctx, Menu::artist(hit.artist));
                        artist_menu = true;
                    } else {
                        self.open(ui.ctx, &hit.artist.uri);
                    }
                }
                secondary = self.v.menu.is_none()
                    && !artist_menu
                    && (r.secondary_clicked
                        || ui.ctx.input.secondary_clicked
                            && ui.ctx.input.pointer.is_some_and(|p| {
                                cover.contains(p) || title.contains(p) || ar.contains(p)
                            }));
            }
            if let Some(block) = tempo_block.as_ref().filter(|_| tempo_w > 0.) {
                let x = edge - reserve - block.width;
                let bounds = rect(x, title.top(), block.width, title.height());
                block.draw(ui, "bar-tempo", x, bounds);
            }
            if let Some(label) = badge.filter(|_| !small) {
                let b = rect(title.right() + 6., title.center().y - 10., badge_w, 20.);
                let (bg, border, fg) = if lossless {
                    (
                        Color::hex(0x19e68c).fade(0.20),
                        Color::hex(0x19e68c).fade(0.48),
                        Color::hex(0xb9ffdd),
                    )
                } else {
                    (Color::white(0.10), Color::white(0.18), MUTED)
                };
                ui.painter().fill(b, Corner::Capsule, bg);
                ui.painter().stroke(b, Corner::Capsule, 1., border);
                center(ui, b, label, 11., Weight::Semibold, fg);
            }
            if !small
                && t.narration.is_none()
                && !local_files::is_local_uri(&t.uri)
                && icon(
                    ui,
                    "fav",
                    rect(edge - 44., a.top() + 28., 38., 38.),
                    Icon::Heart,
                    tr("Like"),
                    self.saved(&t.uri),
                )
            {
                self.like(ui.ctx, t)
            }
            if secondary && t.narration.is_none() {
                self.popup(ui.ctx, Menu::track(t.clone(), None))
            }
        } else {
            self.cover(ui, cover, &ImageSet::default(), false, Icon::Heart);
            let tw = edge - a.left() - 94.;
            text(
                ui,
                sub(a, 92., 17., tw, 28.),
                tr("Liked Songs"),
                16.,
                Weight::Semibold,
                WHITE,
            );
            text(
                ui,
                sub(a, 92., 45., tw, 26.),
                tr("Ready to play"),
                14.,
                Weight::Regular,
                MUTED,
            );
            if hit(ui, "liked", cover, tr("Liked Songs")).0.clicked() {
                self.go(Route::item(LIKED))
            }
        }
        let y = a.top() + 11.;
        if play(
            ui,
            "play",
            rect(x - 22., y, 44., 44.),
            audio.is_playing(),
            audio.audio_loading || self.v.pending_play.is_some(),
        ) {
            self.toggle()
        }
        for (dx, i, s, on) in [
            (-110., Icon::Shuffle, tr("Shuffle"), audio.shuffle),
            (-57., Icon::Backward, tr("Previous"), false),
            (57., Icon::Forward, tr("Next"), false),
            (
                110.,
                if audio.repeat == RepeatMode::Track {
                    Icon::RepeatOne
                } else {
                    Icon::Repeat
                },
                tr("Repeat"),
                audio.repeat != RepeatMode::Off,
            ),
        ] {
            if audio.context_uri == rustify_core::dj::URI
                && matches!(i, Icon::Shuffle | Icon::Repeat | Icon::RepeatOne)
            {
                if dx > 0.
                    && audio
                        .now_playing
                        .as_ref()
                        .is_some_and(|t| t.narration.is_some())
                    && icon(
                        ui,
                        "skip-dj",
                        rect(x + dx - 19., y + 3., 38., 38.),
                        Icon::Music,
                        tr("Skip speech"),
                        false,
                    )
                {
                    self.dj_skip_speech(ui.ctx);
                }
                continue;
            }
            if icon(ui, s, rect(x + dx - 19., y + 3., 38., 38.), i, s, on) {
                match i {
                    Icon::Shuffle => self.toggle_shuffle_active(),
                    Icon::Backward => self.skip(-1),
                    Icon::Forward => self.skip(1),
                    _ => self.cycle_repeat_active(),
                }
            }
        }
        self.progress(ui, rect(edge, a.top() + 55., width, 32.));
        let right = a.right() - 14.;
        let step = if small { 32. } else { 37. };
        let n = if small { 4. } else { 5. };
        let mut xx = right - step * n;
        let vol = volume_region_width(w);
        let start = xx - 6. - vol;
        self.dj_button(rect(start - 43., a.center().y - 19., 38., 38.));
        self.volume(ui, rect(start, a.top() + 30., vol, 34.));
        for (i, s, on) in [
            (
                Icon::TrackDetails,
                tr("Track details"),
                self.v.pane == Pane::Details,
            ),
            (
                Icon::Lyrics,
                tr("Lyrics"),
                self.v.pane == Pane::Lyrics || self.v.expanded && self.v.stage.mode == 1,
            ),
            (Icon::MusicQueue, tr("Queue"), self.v.pane == Pane::Queue),
            (Icon::Connect, tr("Connect"), self.v.pane == Pane::Connect),
            (
                if self.v.expanded {
                    Icon::ArrowsIn
                } else {
                    Icon::ArrowsOut
                },
                tr("Now Playing"),
                self.v.expanded,
            ),
        ] {
            if i == Icon::TrackDetails && small {
                continue;
            }
            let b = rect(xx, a.center().y - step * 0.5, step, step);
            if icon(ui, s, b, i, s, on) {
                match i {
                    Icon::TrackDetails => self.v.pane = if on { Pane::None } else { Pane::Details },
                    Icon::Connect => {
                        self.v.pane = if on {
                            Pane::None
                        } else {
                            self.connect.refresh();
                            Pane::Connect
                        }
                    }
                    Icon::Lyrics if self.v.expanded => {
                        self.show_mode(if self.v.stage.mode == 1 { 0 } else { 1 }, ui.ctx.time)
                    }
                    Icon::Lyrics => self.v.pane = if on { Pane::None } else { Pane::Lyrics },
                    Icon::MusicQueue => self.v.pane = if on { Pane::None } else { Pane::Queue },
                    _ => self.expand_player(ui.ctx.time),
                }
            }
            xx += step;
        }
    }

    pub fn drawer(&mut self, ctx: &mut Context, a: Rect, pane_t: f32) {
        if self.v.pane != Pane::None {
            self.v.last_pane = self.v.pane
        }
        let pane = self.v.last_pane;
        Panel::new("drawer", a)
            .presence(pane_t)
            .order(Order::Window)
            .padding(17.)
            .corner(28.)
            .show(ctx, |ui| {
                ui.clip = a.scale_from_center(0.86 + 0.14 * pane_t, 0.64 + 0.36 * pane_t);
                let b = row(ui, 40.);
                if pane == Pane::Friends {
                    let body = ui.available();
                    self.friends_panel(ui, b, body);
                    return;
                }
                if pane == Pane::Queue {
                    let tabs = sub(b, 0., 1., b.width() - 45., 36.);
                    ui.in_rect("queue-tabs", tabs, |ui| {
                        ui.add(
                            Segmented::new(&mut self.v.history_tab, &[tr("Queue"), tr("Recents")])
                                .width(tabs.width()),
                        )
                    });
                } else if matches!(pane, Pane::Connect | Pane::AudioOutput | Pane::Details | Pane::Friends) {
                    let title = match pane {
                        Pane::Connect => tr("Connect"),
                        Pane::AudioOutput => tr("Audio output"),
                        Pane::Friends => tr("Listening activity"),
                        _ => tr("Now Playing"),
                    };
                    text(
                        ui,
                        sub(b, 0., 0., b.width() - 45., 40.),
                        title,
                        21.,
                        Weight::Bold,
                        WHITE,
                    );
                } else {
                    text(ui, b, tr("Lyrics"), 23., Weight::Bold, WHITE);
                    if icon(
                        ui,
                        "expand",
                        sub(b, b.width() - 80., 2., 36., 36.),
                        Icon::Expand,
                        tr("Expand lyrics"),
                        false,
                    ) {
                        self.v.pane = Pane::None;
                        self.v.expanded = true;
                        self.show_mode(1, ui.ctx.time)
                    }
                }
                if icon(
                    ui,
                    "close",
                    sub(b, b.width() - 36., 2., 36., 36.),
                    Icon::Close,
                    tr("Close"),
                    false,
                ) {
                    self.v.pane = Pane::None
                }
                let audio = self.audio.clone();
                if pane == Pane::Connect {
                    self.connect_pane(ui);
                    return;
                }
                if pane == Pane::AudioOutput {
                    self.devices(ui);
                    return;
                }
                if pane == Pane::Details {
                    self.companion(ui);
                    return;
                }
                if pane == Pane::Queue {
                    if self.v.history_tab == 1 {
                        self.recent_drawer(ui);
                        return;
                    }
                    if let Some(t) = &audio.now_playing {
                        let b = row(ui, 68.);
                        self.v.right_targets.push((b, Menu::track(t.clone(), None)));
                        surface(ui, b, 17., 0.3);
                        self.cover(ui, sub(b, 7., 7., 54., 54.), &t.art, false, Icon::Music);
                        text(
                            ui,
                            sub(b, 73., 10., b.width() - 80., 23.),
                            tr("NOW PLAYING"),
                            11.,
                            Weight::Bold,
                            ACCENT,
                        );
                        text(
                            ui,
                            sub(b, 73., 32., b.width() - 80., 25.),
                            &t.title,
                            16.,
                            Weight::Semibold,
                            WHITE,
                        );
                        let current = hit(ui, "current", b, &t.title).0;
                        if current.clicked() {
                            self.v.expanded = true;
                            self.v.pane = Pane::None
                        } else if current.secondary_clicked {
                            self.popup(ui.ctx, Menu::track(t.clone(), None))
                        }
                    }
                    if audio.upcoming.is_empty() {
                        let a = row(ui, 144.);
                        center(ui, a, tr("Queue is empty"), 19., Weight::Semibold, WHITE);
                        center(
                            ui,
                            a.translate(vec2(0., 30.)),
                            tr("Add a track from its menu."),
                            14.,
                            Weight::Regular,
                            MUTED,
                        );
                        return;
                    }
                    ScrollArea::new().id("songs").fade(6., 24.).show(ui, |ui| {
                        ui.spacing = 3.;
                        let mut prev = None;
                        for (n, item) in audio.upcoming.iter().enumerate() {
                            let kind = match item.source {
                                rustify_player::UpcomingSource::UserQueue(_) => 1,
                                rustify_player::UpcomingSource::Autoplay(_) => 2,
                                _ => 0,
                            };
                            if prev != Some(kind) {
                                prev = Some(kind);
                                let b = row(ui, 30.);
                                let label = match kind {
                                    1 => tr("Next in queue"),
                                    2 => tr("Autoplay"),
                                    _ => audio.context_label.as_str(),
                                };
                                text(ui, b, label, 14., Weight::Semibold, ACCENT);
                                if kind == 1
                                    && self.remote_target().is_none()
                                    && pill(
                                        ui,
                                        "clear",
                                        sub(b, b.width() - 75., 0., 75., 30.),
                                        tr("Clear"),
                                        None,
                                        false,
                                    )
                                {
                                    self.player.send(PlayerCommand::ClearQueue)
                                }
                            }
                            let b = row(ui, 58.);
                            if !b.intersects(&ui.clip) {
                                continue;
                            }
                            let t = &item.track;
                            self.v.right_targets.push((b, Menu::track(t.clone(), None)));
                            let (r, h) = hit(ui, n, b, &t.title);
                            ui.painter().fill(b, 14., Color::white(h * 0.09));
                            self.cover(ui, sub(b, 4., 6., 46., 46.), &t.art, false, Icon::Music);
                            text(
                                ui,
                                sub(b, 61., 4., b.width() - 66., 26.),
                                &t.title,
                                15.,
                                Weight::Semibold,
                                WHITE,
                            );
                            let artists = sub(b, 61., 30., b.width() - 66., 21.);
                            let mut artist_targets = Vec::new();
                            let artist_hit = artist_links(
                                ui,
                                ui.make_id(("queue-artists", n)),
                                artists,
                                &t.artists,
                                &t.artist_names,
                                13.,
                                Weight::Regular,
                                MUTED,
                                &mut artist_targets,
                            );
                            for (rect, artist) in artist_targets {
                                self.v.right_targets.push((rect, Menu::artist(artist)));
                            }
                            let mut artist_menu = false;
                            if let Some(hit) = artist_hit {
                                if hit.secondary {
                                    self.popup(ui.ctx, Menu::artist(hit.artist));
                                    artist_menu = true;
                                } else {
                                    self.open(ui.ctx, &hit.artist.uri);
                                }
                            }
                            if r.clicked() {
                                if self.remote_target().is_some() {
                                    ui.ctx.toast(
                                        Some(Icon::Info),
                                        tr("Queue is controlled on the active device."),
                                    );
                                } else {
                                    self.player.play_upcoming(n)
                                }
                            }
                            if r.secondary_clicked && !artist_menu {
                                self.popup(ui.ctx, Menu::track(t.clone(), None))
                            }
                        }
                    })
                } else {
                    if let Some(song) = &audio.now_playing {
                        self.verse(ui, ui.available(), song, audio.position_ms, false)
                    } else {
                        stage::empty(
                            ui,
                            Icon::Mic,
                            tr("Lyrics"),
                            tr("Select a song from Spotify."),
                        )
                    }
                }
            });
    }
    pub fn play_next_up(&mut self, ctx: &mut Context, n: usize) {
        if self.remote_target().is_none() {
            self.player.play_upcoming(n)
        } else if n == 0 {
            self.skip(1)
        } else {
            ctx.toast(Some(Icon::Info), tr("The active device controls the queue."))
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lyric_boundaries() {
        let mut l = lyrics::Lyrics::default();
        l.lines = vec![
            lyrics::LyricLine {
                start_ms: 600,
                ..Default::default()
            },
            lyrics::LyricLine {
                start_ms: 1400,
                ..Default::default()
            },
        ];
        assert_eq!(active_line(&l, 501), None);
        assert_eq!(active_line(&l, 600), Some(0));
        assert_eq!(active_line(&l, 1400), Some(1));
        l.sync_type = "UNSYNCED".into();
        assert_eq!(active_line(&l, 1400), None)
    }
    #[test]
    fn progress_updates_once_per_playback_tick() {
        assert_eq!(displayed_progress(124, 1000, None), 0.);
        assert_eq!(displayed_progress(125, 1000, None), 0.125);
        assert_eq!(displayed_progress(999, 1000, None), 0.875);
        assert_eq!(displayed_progress(999, 1000, Some(0.42)), 0.42);
    }
    #[test]
    fn canvas_metadata_errors_are_retried_not_cached_missing() {
        let mut m = Movie::default();
        m.meta_failed(10.);
        assert_eq!(m.available, None);
        assert!(!m.meta_due(11.4));
        assert!(m.meta_due(12.));
        m.meta_failed(12.);
        assert!(!m.meta_due(15.9));
        assert!(m.meta_due(16.));
        m.meta_loaded(canvas::CanvasInfo::default());
        assert_eq!(m.available, Some(true));
        assert!(m.info.is_some());
        assert!(m.meta_due(0.));
        m.meta_missing();
        assert_eq!(m.available, Some(false));
        assert!(m.info.is_none());
    }
    #[test]
    fn canvas_tokens_and_video_failures_keep_canvas_known() {
        let mut m = Movie::default();
        let first = m.next_token();
        let second = m.next_token();
        assert!(second > first);
        m.meta_loaded(canvas::CanvasInfo::default());
        m.video_failed(5.);
        assert_eq!(m.available, Some(true));
        assert!(!m.video_due(6.4));
        assert!(m.video_due(6.5));
        m.video_failed(7.);
        assert_eq!(m.available, Some(true));
        m.video_failed(12.);
        assert_eq!(m.available, Some(false));
        assert!(!m.video_due(100.));
        m.video_loaded(20., vec![Arc::new(vec![0; 16])]);
        assert_eq!(m.available, Some(true));
        assert_eq!(m.frames.len(), 1);
        assert!(m.video_due(20.));
    }
    #[test]
    fn backdrop_clips_upload_once_and_are_freed_after_fading() {
        let mut ctx = Context::new();
        let mut m = Movie::default();
        let clip = || {
            (0..3)
                .map(|n| Arc::new(vec![n; (VW * VH * 3 / 2) as usize]))
                .collect::<Vec<_>>()
        };
        m.video_loaded(0., clip());
        ctx.time = 0.06;
        // Now Playing and the backdrop share one upload of the second frame.
        assert!(m.frame(&mut ctx, true, 0.005).is_some());
        let [_, new] = m.backdrop(&mut ctx, true, true, false);
        assert_eq!(new.map(|n| n.0), m.tex);
        assert_eq!(Arc::strong_count(&m.frames[1]), 2);
        for i in 0..12 {
            ctx.time = 0.1 + i as f64 * 0.1;
            m.backdrop(&mut ctx, true, true, false);
        }
        assert_eq!(m.shown, 1.);
        // The next track keeps the old texture only until it has faded out.
        let id = m.tex;
        m.change(&mut ctx);
        assert!(m.tex.is_none() && m.frames.is_empty());
        ctx.time += 0.1;
        let [old, new] = m.backdrop(&mut ctx, true, true, false);
        assert!(old.map(|o| o.0) == id && old.unwrap().1 < 1. && new.is_none());
        for _ in 0..12 {
            ctx.time += 0.1;
            m.backdrop(&mut ctx, true, true, false);
        }
        assert!(m.old.is_none());
        // Signing out frees everything at once.
        m.video_loaded(ctx.time, clip());
        for _ in 0..12 {
            ctx.time += 0.1;
            m.backdrop(&mut ctx, true, false, false);
        }
        m.clear(&mut ctx);
        assert!(m.tex.is_none() && m.old.is_none());
    }
}
