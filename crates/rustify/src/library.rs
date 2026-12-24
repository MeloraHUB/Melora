//! The library: the column that is always there, its cover grid, track tables, local files and settings.
use super::*;
use menus::Menu;
use rust_glass::widgets::scroll::{scroll_offset, scroll_to, set_scroll_offset};
use std::hash::Hash;
use std::{cell::Cell, rc::Rc};

thread_local! {
    static SETTINGS_FOUND: Cell<usize> = const { Cell::new(0) };
}

fn settings_hit_any(query: &str, labels: &[&str]) -> bool {
    let query = query.trim().to_lowercase();
    if query.is_empty() { return true; }
    let mut haystack = String::new();
    for label in labels {
        for text in [*label, tr(label)] {
            haystack.push_str(text);
            haystack.push(' ');
            for key in crate::i18n::keys_for(text) {
                haystack.push_str(key);
                haystack.push(' ');
            }
        }
    }
    let haystack = haystack.to_lowercase();
    query.split_whitespace().all(|word| haystack.contains(word))
}

fn settings_hit(query: &str, label: &str) -> bool {
    settings_hit_any(query, &[label])
}

fn settings_mark() {
    SETTINGS_FOUND.set(SETTINGS_FOUND.get() + 1);
}

/// Library filters. At most four choices; none selected means everything.
pub const KINDS: [&str; 6] = ["Playlists", "Albums", "Artists", "Podcasts", "Audiobooks", "Folders"];
/// Height of an entry in the column: with its cover, as a line of text, and as a cover in the rail.
const ITEM: f32 = 46.;
const LINE: f32 = 30.;
const RAIL_ITEM: f32 = 54.;
/// Widths that covers in the column come close to, with a name below them and without.
const COVER: f32 = 124.;
const SMALL_COVER: f32 = 80.;
const SHORTCUTS: [(&str, &str); 16] = [
    ("Space", "Play or pause"),
    ("Ctrl ← →", "Previous or next"),
    ("Shift ← →", "5 seconds back or ahead"),
    ("Ctrl S", "Shuffle"),
    ("Ctrl R", "Repeat"),
    ("Ctrl ↑ ↓", "Volume"),
    ("M", "Mute"),
    ("Ctrl F", "Search"),
    ("Ctrl K", "Search in playlist"),
    ("Alt ← →", "Back or forward"),
    ("L", "Lyrics"),
    ("Q", "Queue"),
    ("F11", "Full screen"),
    ("Esc", "Close"),
    ("Ctrl + −", "Zoom"),
    ("Ctrl 0", "Default size"),
];

/// A filtered and sorted library, kept until something it is made of changes.
pub struct Found {
    page: Arc<Page>,
    /// How many pages there were for a search. The folders it looks into are among them.
    pages: usize,
    kind: Option<usize>,
    sort: LibrarySort,
    q: String,
    items: Rc<Vec<LibraryItem>>,
}
/// How an entry is drawn: a line of text, a cover next to two lines, or just a cover this large.
#[derive(Clone, Copy)]
enum Shape {
    Line,
    Row,
    Cover(f32),
}
/// Songs the menu acts on together.
#[derive(Default)]
pub struct Songs {
    pub name: String,
    pub list: String,
    /// As they are shown.
    pub tracks: Vec<Track>,
    /// Those that are not files on this computer.
    pub online: Arc<[Track]>,
    /// The listener's own playlist and the uids of the rows in it.
    pub source: Option<(String, Vec<String>)>,
}
/// Rows picked with Ctrl and Shift, by their place in the shown order of one list.
#[derive(Default)]
pub struct Picked {
    list: String,
    /// The song each row had. When a list changes, its picked rows are no longer meant.
    rows: BTreeMap<usize, String>,
    /// Where a range begins.
    anchor: usize,
    songs: Arc<Songs>,
}
impl Picked {
    /// `false` when there was nothing to clear.
    pub fn clear(&mut self) -> bool {
        let any = !self.rows.is_empty();
        *self = Self::default();
        any
    }
    /// A press with Ctrl on row `i`, or with Shift to pick everything from the last one to it.
    fn press(&mut self, list: &str, i: usize, range: bool, uri: impl Fn(usize) -> Option<String>) {
        if self.list != list {
            self.clear();
            self.list = list.into();
            self.anchor = i
        }
        if range {
            let rows = self.anchor.min(i)..=self.anchor.max(i);
            self.rows = rows.filter_map(|i| Some((i, uri(i)?))).collect()
        } else {
            if self.rows.remove(&i).is_none() {
                self.rows.extend(uri(i).map(|uri| (i, uri)))
            }
            self.anchor = i
        }
    }
    /// Forgets the rows when the list has other songs there by now.
    fn check<'a>(&mut self, list: &str, uri: impl Fn(usize) -> Option<&'a str>) {
        if self.list == list && self.rows.iter().any(|(&i, u)| uri(i) != Some(u)) {
            self.clear();
        }
    }
    fn has(&self, list: &str, i: usize) -> bool {
        self.list == list && self.rows.contains_key(&i)
    }
}
fn take_select_all(ctx: &mut Context) -> bool {
    let keys = &mut ctx.input.keys;
    let count = keys.len();
    keys.retain(|(key, m)| !(*key == Key::Char('a') && m.command && !m.shift && !m.alt));
    keys.len() != count
}
fn picked_songs(picked: &Picked, list: &Rows, source_of: impl Fn(usize) -> usize) -> Songs {
    let rows: Vec<usize> = picked.rows.keys().map(|&i| source_of(i)).filter(|&i| i < list.tracks.len()).collect();
    let tracks: Vec<Track> = rows.iter().map(|&i| list.tracks[i].clone()).collect();
    let uids: Vec<String> = list.own.map_or(Vec::new(), |l| rows.iter().filter_map(|&i| l.uids.get(i)).filter(|id| !id.is_empty()).cloned().collect());
    Songs {
        name: list.name.into(),
        list: list.uri.into(),
        online: tracks.iter().filter(|t| !local_files::is_local_uri(&t.uri)).cloned().collect(),
        // A row that is still being added has no uid yet, so not all of them could go.
        source: (!uids.is_empty() && uids.len() == rows.len()).then(|| (list.uri.into(), uids)),
        tracks,
    }
}
/// A track table.
pub struct Rows<'a> {
    pub name: &'a str,
    pub uri: &'a str,
    pub tracks: &'a [Track],
    /// Row order into `tracks`, when the listener sorted the list.
    pub order: Option<&'a [usize]>,
    /// The order of the whole list, when `order` has only what a search found. Playback goes on in it.
    pub all: Option<&'a [usize]>,
    /// Set for the listener's own playlist: its rows can be moved and removed from the menu.
    pub own: Option<&'a PlaylistPage>,
    pub limit: usize,
    /// Album pages leave covers out, they would all be the same.
    pub art: bool,
}
pub fn item_route(i: &LibraryItem) -> Option<Route> {
    match i.kind {
        LibraryKind::YourEpisodes => Some(Route::item(&format!("spotify:playlist:{YOUR_EPISODES_PLAYLIST_ID}"))),
        LibraryKind::Folder => Some(Route::Library(i.uri.clone())),
        _ => Route::link(&i.uri),
    }
}
/// "Album, Vera Lund": the kind first, then whatever is known.
pub fn item_line(i: &LibraryItem) -> String {
    use LibraryKind::*;
    let raw_kind = match i.kind {
        Playlist => "Playlist",
        Album => "Album",
        Artist => "Artist",
        Show | YourEpisodes | Episode => "Podcast",
        Audiobook => "Audiobook",
        Folder => "Folder",
        LikedSongs | Other => "",
    };
    let kind = tr(raw_kind);
    let count = i.count.filter(|_| i.kind == LikedSongs && i.subtitle.is_empty()).map(|n| {
        let count = n.to_string();
        if n == 1 {
            tf("{count} song", &[("count", &count)])
        } else {
            tf("{count} songs", &[("count", &count)])
        }
    });
    let more = count.as_deref().unwrap_or(&i.subtitle);
    // Spotify repeats the kind for artists, in English whichever language Rustify speaks.
    let more = if more == kind || more == raw_kind || !readable(more) { "" } else { i18n::label(more) };
    [kind, more].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(if css::spotify() { " • " } else { ", " })
}
/// Owners who never chose a name come as a generated id, which tells a reader nothing.
pub fn readable(name: &str) -> bool {
    let generated = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit();
    !(name.len() >= 20 && name.bytes().all(generated) && name.bytes().any(|b| b.is_ascii_digit()))
}
fn item_icon(i: &LibraryItem) -> Icon {
    match i.kind {
        LibraryKind::LikedSongs => Icon::Heart,
        LibraryKind::Folder => Icon::Folder,
        LibraryKind::Artist => Icon::User,
        LibraryKind::Show | LibraryKind::YourEpisodes | LibraryKind::Episode => Icon::Mic,
        _ => Icon::Music,
    }
}
fn item_card(i: &LibraryItem) -> Card {
    let round = i.kind == LibraryKind::Artist;
    let uri = item_route(i).map_or_else(|| i.uri.clone(), |r| r.uri().to_owned());
    let title = item_title(&i.uri, &i.name).to_owned();
    Card { uri, kind: if round { EntityKind::Artist } else { EntityKind::Other }, title, subtitle: item_line(i), art: i.art.clone(), color: i.color, round, track: None }
}
/// Whether an entry belongs under `kind`, an index into [`KINDS`]. Folders hold playlists, so
/// they are under both.
fn fits(i: &LibraryItem, kind: usize) -> bool {
    use LibraryKind::*;
    match kind {
        0 => matches!(i.kind, Playlist | LikedSongs | Folder),
        1 => i.kind == Album,
        2 => i.kind == Artist,
        3 => matches!(i.kind, Show | YourEpisodes | Episode),
        4 => i.kind == Audiobook,
        _ => i.kind == Folder,
    }
}
/// The later of the days an entry was played and saved.
fn used(i: &LibraryItem) -> &str {
    if i.played_at > i.added_at { &i.played_at } else { &i.added_at }
}
/// Sorts by creator: what is yours, then everybody else by name, then what has no creator.
fn creator(i: &LibraryItem) -> (u8, String, String) {
    let by = match i.kind {
        LibraryKind::LikedSongs | LibraryKind::YourEpisodes => "You",
        LibraryKind::Artist => &i.name,
        LibraryKind::Folder => "",
        _ => Some(&*i.subtitle).filter(|s| readable(s)).unwrap_or_default(),
    };
    (if by == "You" { 0 } else if by.is_empty() { 2 } else { 1 }, by.to_lowercase(), i.name.to_lowercase())
}
/// Entries of one kind that match `q`, sorted, pinned ones first.
fn filter<'a>(all: impl Iterator<Item = &'a LibraryItem>, kind: Option<usize>, q: &str, sort: LibrarySort) -> Vec<LibraryItem> {
    let q = q.trim().to_lowercase();
    let mut seen = HashSet::new();
    let mut out: Vec<_> = all
        .filter(|i| {
            // Every artist has the subtitle "Artist", so it says nothing about a match.
            kind.is_none_or(|k| fits(i, k)) && (q.is_empty() || i.name.to_lowercase().contains(&q) || i.kind != LibraryKind::Artist && i.subtitle.to_lowercase().contains(&q))
        })
        .filter(|i| q.is_empty() || seen.insert(&i.uri))
        .cloned()
        .collect();
    // All of these are stable: what has no date keeps the order Spotify sent.
    match sort {
        LibrarySort::Recents => out.sort_by(|a, b| used(b).cmp(used(a))),
        LibrarySort::Added => out.sort_by(|a, b| b.added_at.cmp(&a.added_at)),
        LibrarySort::Name => out.sort_by_cached_key(|i| i.name.to_lowercase()),
        LibrarySort::Creator => out.sort_by_cached_key(creator),
    }
    // Liked Songs and Your Episodes were never saved on a day, and would end up last for it.
    let undated = |i: &LibraryItem| {
        matches!(i.kind, LibraryKind::LikedSongs | LibraryKind::YourEpisodes)
            && match sort {
                LibrarySort::Recents => used(i).is_empty(),
                LibrarySort::Added => i.added_at.is_empty(),
                _ => false,
            }
    };
    out.sort_by_key(|i| (!i.pinned, !undated(i)));
    out
}

impl Desk {
    /// What the column and the library page show, or the `whole` library for the rail.
    pub fn found(&mut self, whole: bool) -> Option<Rc<Vec<LibraryItem>>> {
        // Folded, the field of the library is gone, and so is what it filtered.
        let q = if whole { "" } else { self.library_filter() }.to_owned();
        self.sorted(whole as usize, &Route::library(), self.v.kind.filter(|_| !whole), q)
    }
    /// What the library is searched for. The field on top of the Spotify version leaves it alone.
    fn library_filter(&self) -> &str {
        match () {
            _ if self.v.library_search && !self.v.rail => &self.v.library_query,
            _ if css::spotify() => "",
            _ => &self.v.query,
        }
    }
    fn sorted(&mut self, slot: usize, route: &Route, kind: Option<usize>, q: String) -> Option<Rc<Vec<LibraryItem>>> {
        let page = self.pages.get(route)?.clone();
        let sort = self.extra.library_sort;
        let search = !q.trim().is_empty();
        let pages = if search { self.pages.len() } else { 0 };
        if let Some(f) = self.v.found[slot].as_ref().filter(|f| Arc::ptr_eq(&f.page, &page) && (f.pages, f.kind, f.sort) == (pages, kind, sort) && f.q == q) {
            return Some(f.items.clone());
        }
        // A search looks into folders too. Those that are not loaded yet join in when they arrive.
        let (mut lists, mut n, mut seen) = (vec![page.clone()], 0, HashSet::new());
        while search && n < lists.len() {
            if let Page::Library(l) = &*lists[n].clone() {
                for i in l.items.iter().filter(|i| i.kind == LibraryKind::Folder && seen.insert(i.uri.clone())) {
                    let folder = Route::Library(i.uri.clone());
                    if self.errors.contains_key(&folder) && !self.loading.contains_key(&folder) {
                        self.errors.remove(&folder);
                        self.reload(folder.clone());
                    } else {
                        self.ensure(&folder);
                    }
                    lists.extend(self.pages.get(&folder).cloned())
                }
            }
            n += 1
        }
        let all = lists.iter().flat_map(|p| match &**p {
            Page::Library(l) => &l.items[..],
            _ => &[],
        });
        let items = Rc::new(filter(all, kind, &q, sort));
        self.v.found[slot] = Some(Found { page, pages, kind, sort, q, items: items.clone() });
        Some(items)
    }
    fn places(&self) -> [(Icon, &'static str, Route, bool); 4] {
        [
            (Icon::Home, "Home", Route::home(), matches!(self.route, Route::Home(_))),
            (Icon::Clock, "Recents", Route::Recents(0), matches!(self.route, Route::Recents(_))),
            (Icon::Download, "Downloads", Route::Downloads, self.route == Route::Downloads),
            (Icon::Folder, "Local files", Route::Files, self.route == Route::Files),
        ]
    }
    pub fn visit(&mut self, route: Route) {
        let index = sidebar_index(&route).unwrap_or_default();
        self.navigate_side(route, index)
    }
    pub fn fold_library(&mut self, fold: bool) {
        if self.v.library_narrow {
            self.v.library_open = !fold;
        }
        if fold {
            self.v.searching = false;
        }
        if self.extra.compact != fold {
            self.extra.compact = fold;
            self.save()
        }
    }
    /// The library column: search, places, and everything saved.
    pub fn shelf(&mut self, ui: &mut Ui) {
        let a = ui.available();
        let w = a.width() - 32.;
        self.history_buttons(ui, sub(a, 8., 12., 68., 36.));
        let dj = self.dj_access == Some(true);
        self.dj_button(sub(a, a.width() - 90., 13., 34., 34.));
        if self.can_mini_player()
            && icon(
                ui,
                "mini",
                sub(a, a.width() - if dj { 124. } else { 90. }, 13., 34., 34.),
                Icon::ArrowsIn,
                tr("Mini player"),
                false,
            )
        {
            self.v.mini_requested = true;
        }
        self.me(ui, sub(a, a.width() - 46., 15., 30., 30.));
        ui.in_rect("find", sub(a, 16., 60., w, 36.), |ui| {
            let hint = if w < 250. { tr("Search") } else { tr("Search library and Spotify") };
            self.search_box(ui, w, hint)
        });
        let b = sub(a, 16., 108., w, 48.);
        let cell = (w - 8.) / 3.;
        for (n, (i, label, route, on)) in self.places().into_iter().enumerate() {
            let c = sub(b, n as f32 * (cell + 4.), 0., cell, 48.);
            let (r, h) = hit(ui, label, c, tr(label));
            let t = ui.ctx.animate_bool(r.id.with("on"), on, Tuning::SNAP);
            let color = muted_color().lerp(WHITE, h.max(t));
            ui.painter().fill(c, 14., Color::white(0.13 * t + 0.07 * h * (1. - t)));
            ui.painter().icon(vec2(c.center().x, c.top() + 17.), 18., i, color);
            center(ui, sub(c, 0., 27., cell, 16.), tr(label), 12., Weight::Medium, color);
            if r.clicked() {
                self.visit(route)
            }
        }
        let b = sub(a, 16., 172., w, 28.);
        let library = tr("Library");
        let name = ui.ctx.measure(library, 17., Weight::Bold).x;
        text(ui, sub(b, 0., 0., name + 4., 28.), library, 17., Weight::Bold, WHITE);
        if icon(ui, "fold", sub(b, name + 4., 0., 28., 28.), Icon::Sidebar, tr("Show covers only"), false) {
            self.fold_library(true)
        }
        if icon(ui, "search", sub(b, w - 92., 0., 28., 28.), Icon::Search, tr("Search in Library"), self.v.library_search) {
            self.search_library(ui.ctx, !self.v.library_search)
        }
        self.sort_button(ui, sub(b, w - 60., 0., 28., 28.), tr("Sort and view"));
        if icon(ui, "create", sub(b, w - 28., 0., 28., 28.), Icon::Plus, tr("Create playlist or folder"), false) {
            self.popup(ui.ctx, Menu::Create)
        }
        let mut y = 208.;
        if self.v.library_search {
            self.library_field(ui, sub(a, 16., y, w, 36.));
            y += 46.
        }
        let kinds = self.kinds(ui, sub(a, 16., y, w, 28.));
        self.items(ui, Rect { min: vec2(a.left(), a.top() + y + 8. + kinds), max: a.max }, false)
    }
    /// The search field of the library alone.
    pub fn library_field(&mut self, ui: &mut Ui, a: Rect) {
        let r = ui.in_rect("library-find", a, |ui| ui.add(TextEdit::new(&mut self.v.library_query).search().hint(tr("Name or creator")).width(a.width())));
        ui.ctx.access_label(r.id, tr("Library search"));
        if std::mem::take(&mut self.v.library_focus) {
            ui.ctx.set_focus(Some(r.id))
        }
        self.v.library_typing = r.focused;
        self.v.editing |= r.focused
    }
    /// Opens or closes the search of the library alone. It leaves the page next to it as it is.
    pub fn search_library(&mut self, ctx: &mut Context, on: bool) {
        self.v.library_search = on;
        self.v.library_focus = on;
        // It looks into folders, and gets another chance with those that did not load.
        self.errors.retain(|r, _| !matches!(r, Route::Library(u) if !u.is_empty()));
        self.v.library_query.clear();
        self.v.found = Default::default();
        if !on && std::mem::take(&mut self.v.library_typing) {
            ctx.set_focus(None)
        }
    }
    pub fn sort_id() -> Id {
        Id::new("library-sort")
    }
    pub fn sort_button(&mut self, ui: &mut Ui, a: Rect, label: &str) {
        self.v.library_sort = a;
        let on = ui.ctx.popup_open(Self::sort_id());
        if icon(ui, "sort", a, Icon::Sort, label, on) {
            ui.ctx.toggle_popup(Self::sort_id())
        }
    }
    /// Sort orders, and views of the column. It stays open, so they can be tried one after another.
    pub fn library_menu(&mut self, ctx: &mut Context) {
        let anchor = std::mem::take(&mut self.v.library_sort);
        if anchor.width() < 1. && ctx.popup_open(Self::sort_id()) {
            ctx.set_popup(Self::sort_id(), false)
        }
        // Next to the column, or it would cover what it sorts.
        let at = (!self.v.rail).then(|| vec2(self.v.library_edge.right(), anchor.top()));
        rust_glass::widgets::popup::popup_at(ctx, Self::sort_id(), anchor, at, 208., |ui| {
            let title = |ui: &mut Ui, s: &str| {
                let a = row(ui, 28.);
                text(ui, sub(a, 12., 2., a.width() - 24., 26.), s, 12.5, Weight::Semibold, MUTED)
            };
            let before = (self.extra.library_sort, self.extra.library_view);
            title(ui, tr("Sort by"));
            for (sort, label) in LibrarySort::ALL {
                if ui.add(MenuItem::new(tr(label)).checked(sort == before.0)).clicked() {
                    self.extra.library_sort = sort
                }
            }
            // The page of the library is always a grid.
            if !self.v.rail {
                title(ui, tr("View as"));
                for (view, label, i) in LibraryView::ALL {
                    if ui.add(MenuItem::new(tr(label)).icon(i).checked(view == before.1)).clicked() {
                        self.extra.library_view = view
                    }
                }
            }
            if before != (self.extra.library_sort, self.extra.library_view) {
                self.save()
            }
        })
    }
    /// Filters for the kinds the library has, in as many lines as they need. Returns their height.
    pub fn kinds(&mut self, ui: &mut Ui, a: Rect) -> f32 {
        let size = 12.5;
        // The chosen one stays even when nothing is left of its kind, so it can be turned off.
        let all = self.library();
        let shown: Vec<usize> = (0..KINDS.len()).filter(|k| self.v.kind == Some(*k) || all.iter().any(|i| fits(i, *k))).collect();
        let words: Vec<f32> = shown.iter().map(|k| ui.ctx.measure(tr(KINDS[*k]), size, Weight::Semibold).x).collect();
        let spare = (a.width() + 4. - words.iter().map(|w| w + 4.).sum::<f32>()) / words.len().max(1) as f32;
        let pad = if spare < 14. { 22. } else { spare.min(28.) };
        let widths: Vec<f32> = words.iter().map(|w| w + pad).collect();
        let at = flow(&widths, 4., a.width());
        for (n, i) in shown.into_iter().enumerate() {
            let on = self.v.kind == Some(i);
            if chip(ui, ("kind", i), sub(a, at[n].0, at[n].1 as f32 * 32., widths[n], 28.), tr(KINDS[i]), size, on) {
                self.v.kind = (!on).then_some(i)
            }
        }
        28. + 32. * at.last().map_or(0, |p| p.1) as f32
    }
    pub fn items(&mut self, ui: &mut Ui, a: Rect, rail: bool) {
        let route = Route::library();
        let line = sub(a, 16., 4., a.width() - 32., 36.);
        let Some(items) = self.found(rail) else {
            if self.errors.contains_key(&route) {
                if !rail {
                    text(ui, line, tr("Couldn’t load your library"), 13., Weight::Regular, MUTED);
                }
                if icon(ui, "again", sub(a, a.width() * 0.5 - 18., 40., 36., 36.), Icon::Repeat, tr("Try again"), false) {
                    self.reload(route)
                }
            } else {
                ui.in_rect("wait", a.shrink2(vec2(16., 4.)), |ui| {
                    spinner(ui, sub(a, 16., 18., 22., 22.).center(), 1.)
                });
            }
            return;
        };
        if items.is_empty() {
            let q = self.library_filter().trim();
            let what = match self.v.kind {
                None => tr("Nothing").to_string(),
                Some(k) => {
                    let kind = tr(KINDS[k]);
                    let kind = if i18n::current() == Language::English { kind.to_lowercase() } else { kind.to_string() };
                    tf("No {kind}", &[("kind", &kind)])
                }
            };
            let s = if q.is_empty() {
                tf("{what} in your library yet", &[("what", &what)])
            } else {
                tf("{what} in your library for “{q}”", &[("what", &what), ("q", q)])
            };
            text(ui, line, &s, 13., Weight::Regular, MUTED);
            return;
        }
        let (sort, view) = (self.extra.library_sort, self.extra.library_view);
        let (item, rail_item) = if css::spotify() { (64., 64.) } else { (ITEM, RAIL_ITEM) };
        let (shape, h, cols) = match view {
            _ if rail => (Shape::Cover(rail_item - if css::spotify() { 16. } else { 8. }), rail_item, 1),
            LibraryView::CompactList => (Shape::Line, LINE, 1),
            LibraryView::CompactGrid => {
                let w = a.width() - 24.;
                let cols = (w / (SMALL_COVER + 8.)).round().max(2.) as usize;
                (Shape::Cover(w / cols as f32 - 8.), w / cols as f32, cols)
            }
            _ => (Shape::Row, item, 1),
        };
        self.v.shelf_row = self.v.shelf_row.min(items.len() - 1);
        let mut moved = None;
        ui.in_rect("list", a, |ui| {
            ui.spacing = 0.;
            let grid = !rail && view == LibraryView::Grid;
            let key = ui.make_id("filter");
            let now = if rail { Id::new(sort) } else { Id::new((self.v.kind, &self.v.query, &self.v.library_query, sort, view)) };
            if ui.ctx.try_get::<Id>(key) != Some(now) {
                ui.ctx.set(key, now);
                set_scroll_offset(ui, if grid { "covers" } else { "items" }, Vec2::ZERO);
                self.v.shelf_row = 0
            }
            if grid {
                // The filter stays, so several matches can be opened in a row.
                let q = self.v.query.clone();
                ScrollArea::new().id("covers").content_width(a.width() - 32.).fade(8., 24.).insets(6., 16.).show(ui, |ui| self.covers(ui, &items, COVER));
                self.v.query = q;
                return;
            }
            ScrollArea::new().id("items").fade(8., 24.).insets(0., 12.).show_rows(ui, h, items.len().div_ceil(cols), |ui, range| {
                for line in range {
                    let b = row(ui, h);
                    for n in line * cols..((line + 1) * cols).min(items.len()) {
                        let c = if cols > 1 { sub(b, 12. + (n % cols) as f32 * h, 0., h, h) } else { b.shrink2(vec2(8., 0.)) };
                        if let Some(step) = self.item(ui, c, &items[n], n, shape, cols) {
                            let next = n.saturating_add_signed(step).min(items.len() - 1);
                            self.v.shelf_row = next;
                            ui.ctx.set_focus(Some(ui.make_id(("item", &items[next].uri))));
                            moved = Some((next / cols) as f32 * h)
                        }
                    }
                }
            });
            if let Some(y) = moved {
                let at = scroll_offset(ui, "items").y;
                let lo = (y + h * 2. - a.height()).max(0.).min(y);
                scroll_to(ui, "items", vec2(0., at.clamp(lo, y)))
            }
        })
    }
    /// One library entry in `c`, with `cols` of them in a line. Returns a step when the arrow keys
    /// leave it.
    fn item(&mut self, ui: &mut Ui, c: Rect, i: &LibraryItem, n: usize, shape: Shape, cols: usize) -> Option<isize> {
        let id = ui.make_id(("item", &i.uri));
        let display = item_title(&i.uri, &i.name);
        self.v.right_targets.push((c, Menu::library_item(i)));
        let r = ui.interact(id, c, Sense::Click);
        if let Some(node) = ui.access(id, rust_glass::accessibility::Role::Button, c) {
            node.label(display);
        }
        if n == self.v.shelf_row {
            ui.ctx.focusable(id)
        }
        let h = ui.ctx.animate_bool(id.with("hover"), r.hovered, Tuning::SNAP);
        let route = item_route(i);
        let open = route.as_ref().is_some_and(|x| x.uri() == self.route.uri());
        let t = ui.ctx.animate_bool(id.with("on"), open, Tuning::SNAP);
        let plays = self.audio.is_context_active(route.as_ref().map_or(&i.uri, |r| r.uri()));
        let downloaded = i.kind == LibraryKind::Album && self.downloads.get(&i.uri).is_some();
        let flat = css::spotify();
        ui.painter().fill(c, if flat { 6. } else { 12. }, Color::white(0.14 * t + 0.07 * h * (1. - t)));
        let color = if plays { accent_color() } else { WHITE };
        let line = item_line(i);
        match shape {
            Shape::Cover(z) => {
                let art = Rect::from_center_size(c.center(), Vec2::splat(z));
                self.item_art(ui, art, i);
                if plays {
                    let m = Rect::from_center_size(art.max - vec2(9., 9.), vec2(20., 20.));
                    ui.painter().fill(m, 6., ink_color().fade(0.9));
                    bars(ui, m.center(), 11., self.audio.is_playing())
                }
                if r.hovered && cols > 1 {
                    tooltip(ui.ctx, id, c, display)
                } else if r.hovered {
                    beside(ui, id, c, display)
                }
            }
            Shape::Row => {
                let (z, x, name, weight, small) = if flat { (48., 68., 16., Weight::Regular, 14.) } else { (36., 54., 14.5, Weight::Semibold, 12.5) };
                let mid = c.height() * 0.5;
                self.item_art(ui, sub(c, 8., mid - z * 0.5, z, z), i);
                let w = c.width() - x - if plays { 32. } else { 8. };
                // Without a second line the name sits in the middle.
                let y = if line.is_empty() && !i.pinned && !downloaded { mid - 11. } else { mid - 19. };
                text(ui, sub(c, x, y, w, 21.), display, name, weight, color);
                let mut badge = 0.;
                if i.pinned {
                    ui.painter().icon(vec2(c.left() + x + 6., c.top() + mid + 10.), 13., Icon::Pin, accent_color());
                    badge += 16.;
                }
                if downloaded {
                    ui.painter().icon(vec2(c.left() + x + badge + 6., c.top() + mid + 10.), 13., Icon::DownloadCircle, accent_color());
                    badge += 16.;
                }
                text(ui, sub(c, x + badge, mid + 1., w - badge, 18.), &line, small, Weight::Regular, MUTED)
            }
            Shape::Line => {
                let tail = match (plays, i.pinned, downloaded) {
                    (true, _, _) => 24.,
                    (false, true, true) => 42.,
                    (false, true, false) | (false, false, true) => 24.,
                    (false, false, false) => 0.,
                };
                let w = c.width() - 16. - tail;
                let name = ui.ctx.measure(display, 14., Weight::Semibold).x + 10.;
                text(ui, sub(c, 8., 0., w, c.height()), display, 14., Weight::Semibold, color);
                // Less than this holds no word.
                if w - name > 40. {
                    text(ui, sub(c, 8. + name, 0.5, w - name, c.height()), &line, 12.5, Weight::Regular, MUTED)
                }
                if !plays {
                    let mut rx = c.right() - 16.;
                    if i.pinned {
                        ui.painter().icon(vec2(rx, c.center().y), 13., Icon::Pin, accent_color());
                        rx -= 18.;
                    }
                    if downloaded {
                        ui.painter().icon(vec2(rx, c.center().y), 13., Icon::DownloadCircle, accent_color());
                    }
                }
            }
        }
        if plays && !matches!(shape, Shape::Cover(_)) {
            bars(ui, vec2(c.right() - 18., c.center().y), 14., self.audio.is_playing())
        }
        ui.focus_ring(id, c.shrink(3.), 10.);
        if r.hovered {
            ui.ctx.cursor = rust_glass::context::Cursor::Pointer
        }
        if r.clicked() {
            self.v.shelf_row = n;
            match route {
                Some(route) => {
                    // The filter stays, so several matches can be opened in a row.
                    let q = self.v.query.clone();
                    self.navigate_side(route, 5 + n);
                    self.v.query = q
                }
                None => self.open(ui.ctx, &i.uri),
            }
        } else if r.secondary_clicked {
            self.popup(ui.ctx, Menu::library_item(i))
        }
        if !r.focused {
            return None;
        }
        let line = cols as isize;
        let keys = [(Key::Down, line), (Key::Up, -line), (Key::Right, 1), (Key::Left, -1)];
        let keys = &keys[..if cols > 1 { 4 } else { 2 }];
        keys.iter().find(|(k, _)| ui.ctx.input.take_key(*k)).map(|(_, step)| *step)
    }
    fn item_art(&mut self, ui: &mut Ui, a: Rect, i: &LibraryItem) {
        if i.kind == LibraryKind::Folder {
            folder_art(ui, a)
        } else {
            self.cover(ui, a, &i.art, i.kind == LibraryKind::Artist, item_icon(i))
        }
    }
    /// The library folded to covers. A press on its edge opens it again.
    pub fn rail(&mut self, ui: &mut Ui, history: bool) {
        let a = ui.available();
        let find = (Icon::Search, "Search", Route::Search(String::new()), matches!(self.route, Route::Search(_)));
        let all = (Icon::Library, "Library", Route::library(), matches!(self.route, Route::Library(_)));
        let places = std::iter::once(find).chain(self.places()).chain([all]);
        let mut y = 16.;
        self.me(ui, sub(a, a.width() * 0.5 - 15., y, 30., 30.));
        if history {
            self.history_buttons(ui, sub(a, a.width() * 0.5 - 28., y + 34., 56., 30.));
            y += 70.;
        } else {
            y += 42.;
        }
        for (n, (i, label, route, on)) in places.enumerate() {
            let b = sub(a, a.width() * 0.5 - 22., y + n as f32 * 36., 44., 34.);
            let (r, h) = hit(ui, label, b, tr(label));
            let t = ui.ctx.animate_bool(r.id.with("on"), on, Tuning::SNAP);
            ui.painter().fill(b, 12., Color::white(0.14 * t + 0.07 * h * (1. - t)));
            ui.painter().icon(b.center(), 19., i, muted_color().lerp(WHITE, h.max(t)));
            if r.hovered {
                beside(ui, r.id, b, tr(label))
            }
            if r.clicked() {
                self.v.focus_search = i == Icon::Search;
                self.visit(route)
            }
        }
        y += 180.;
        self.dj_button(sub(a, a.width() * 0.5 - 17., y + 2., 34., 34.));
        if self.dj_access == Some(true) {
            y += 40.
        }
        self.items(ui, Rect { min: vec2(a.left(), a.top() + y + 8.), max: a.max }, true)
    }
    /// The library as covers, for people who search by eye. It follows the filters of the column.
    pub fn library_page(&mut self, ui: &mut Ui, route: &Route) {
        ui.spacing = 0.;
        let root = route.uri().is_empty();
        let name = self.library().iter().find(|i| i.uri == route.uri()).map_or_else(|| tr("Library").to_string(), |i| item_title(&i.uri, &i.name).to_string());
        page_title(ui, &name);
        ui.space(12.);
        if root && self.v.rail {
            let a = Rect::from_min_size(ui.next_pos(), vec2(ui.available_width(), 32.));
            let kinds = self.kinds(ui, sub(a, 0., 0., (a.width() - 80.).min(480.), 28.));
            row(ui, kinds);
            self.sort_button(ui, sub(a, a.width() - 68., -2., 32., 32.), tr("Sort"));
            if icon(ui, "create", sub(a, a.width() - 32., -2., 32., 32.), Icon::Plus, tr("Create playlist or folder"), false) {
                self.popup(ui.ctx, Menu::Create)
            }
            ui.space(16.);
        }
        let items = if root { self.found(false) } else { self.sorted(2, route, None, String::new()) }.unwrap_or_default();
        if items.is_empty() {
            let (title, hint) = if root {
                (tr("Nothing here"), tr("Choose another filter, or clear the search"))
            } else {
                (tr("This folder is empty"), tr("Move playlists here from their menu"))
            };
            state(ui, if root { Icon::Library } else { Icon::Folder }, title, hint, None);
            return;
        }
        self.covers(ui, &items, self.look.card)
    }
    /// Covers about `wish` wide with their names below, as many in a line as fit.
    fn covers(&mut self, ui: &mut Ui, items: &[LibraryItem], wish: f32) {
        let w = ui.available_width();
        let gap = self.look.space;
        let cols = ((w + gap) / (wish + gap)).round().max(2.) as usize;
        let z = (w + gap) / cols as f32 - gap;
        for (n, b) in cells(ui, items.len(), cols, vec2(gap, gap + 2.), z + 46.) {
            let i = &items[n];
            if i.kind != LibraryKind::Folder {
                self.tile(ui, ("tile", &i.uri), b, &item_card(i), Menu::library_item(i));
                continue;
            }
            let title = item_title(&i.uri, &i.name);
            let (r, h) = hit(ui, ("tile", &i.uri), b, title);
            self.v.right_targets.push((b, Menu::library_item(i)));
            folder_art(ui, sub(b, 0., 0., z, z));
            text(ui, sub(b, 1., z + 7., z - 2., 21.), title, 14.5, Weight::Semibold, WHITE.lerp(accent_color(), h));
            text(ui, sub(b, 1., z + 27., z - 2., 19.), &item_line(i), 13., Weight::Regular, MUTED);
            if r.clicked() {
                self.go(Route::Library(i.uri.clone()))
            } else if r.secondary_clicked {
                self.popup(ui.ctx, Menu::library_item(i))
            }
            ui.painter().fill(b, 14., Color::white(0.035 + h * 0.075));
            self.cover(
                ui,
                sub(b, 9., 8., 53., 53.),
                &item.art,
                item.kind == Artist,
                ic,
            );
            text(
                ui,
                sub(b, 78., 8., w - 232., 27.),
                item_title(&item.uri, &item.name),
                16.,
                Weight::Semibold,
                WHITE,
            );
            let subtitle = if item.subtitle.is_empty() {
                label.into()
            } else {
                format!("{label}   ·   {}", i18n::label(&item.subtitle))
            };
            text(
                ui,
                sub(b, 78., 35., w - 232., 24.),
                &subtitle,
                14.,
                Weight::Regular,
                MUTED,
            );
            if item.pinned {
                ui.painter()
                    .icon(vec2(b.right() - 134., b.center().y), 18., Icon::Pin, accent_color())
            }
            let u = match item.kind {
                LikedSongs => LIKED,
                YourEpisodes => "spotify:playlist:37i9dQZF1FgnTBfUlzkeKt",
                _ => &item.uri,
            };
            if item.kind != Folder {
                let pb = sub(b, w - 100., 16., 37., 37.);
                if interactive {
                    if play(ui, ("libplay", &item.uri), pb, self.playing(u), false) {
                        self.play_route(ui.ctx, Route::item(u))
                    }
                } else {
                    ui.painter().fill(pb, Corner::Capsule, Color::white(0.13));
                    ui.painter().icon(pb.center(), 18., Icon::Play, INK);
                }
            }
            if interactive {
                if secondary
                    || icon(
                        ui,
                        ("libmore", &item.uri),
                        sub(b, w - 53., 14., 41., 41.),
                        Icon::Ellipsis,
                        tr("Options"),
                        false,
                    )
                {
                    self.popup(ui.ctx, Menu::library_item(item))
                }
                if clicked {
                    if item.kind == Folder {
                        self.go(Route::Library(u.into()))
                    } else {
                        self.open(ui.ctx, u)
                    }
                }
            } else {
                ui.painter().icon(
                    sub(b, w - 53., 14., 41., 41.).center(),
                    20.,
                    Icon::Ellipsis,
                    MUTED,
                );
            }
            ui.opacity = base_alpha;
        }
        let any_visible = next_slot > 0 || rows.iter().any(|(_, _, vis, _)| *vis > 0.01);
        if !any_visible {
            empty(
                ui,
                Icon::Library,
                tr("Nothing saved here yet"),
                tr("Find something you like in Search."),
            )
        }
    }
    pub fn current(&self, u: &str) -> bool {
        self.audio.now_playing.as_ref().is_some_and(|t| t.uri == u)
    }
    pub fn playing(&self, u: &str) -> bool {
        self.audio.is_playing() && (self.current(u) || self.audio.is_context_active(u))
    }
    /// Pressing this row pauses or resumes instead of starting over.
    fn is_here(&self, u: &str, t: &Track, _idx: usize) -> bool {
        self.current(&t.uri) && self.audio.context_uri == u
    }
    pub fn play_index(&mut self, name: &str, u: &str, ts: &[Track], idx: usize, now: f64) {
        if ts.get(idx).is_none_or(|t| self.track_blocked(t)) {
            return;
        }
        if self.is_here(u, &ts[idx], idx) {
            if self.v.recent_start.as_ref().is_some_and(|(uri, at)| uri == &ts[idx].uri && now - *at < 0.45) {
                return;
            }
            self.toggle()
        } else {
            self.v.recent_start = Some((ts[idx].uri.clone(), now));
            self.start(name, u, ts, idx)
        }
    }
    pub fn selected_tracks_in(&self, list: &Rows) -> Vec<Track> {
        if self.v.selected_tracks.is_empty() {
            return Vec::new();
        }
        let w = ui.available_width();
        let album = w > 680.
            && !u.starts_with("spotify:album:")
            && ts
                .iter()
                .take(30)
                .any(|t| t.album.as_ref().is_some_and(|al| !al.name.is_empty()));
        let has_plays = ts.iter().any(|t| t.playcount.is_some());
        let plays = has_plays && if album { w >= 900. } else { w >= 700. };
        let liked_page = u == LIKED || u == LIKED_SONGS_URI;
        let added = liked_page && w > 820.;
        const DATE_W: f32 = 150.;
        let date_x = w - 164. - 12. - DATE_W;
        let title_w = if album {
            (w * if added { 0.38 } else { 0.43 } - 36.).max(120.)
        } else {
            w - 267. - if plays { 151. } else { 0. }
        };
        let head = row(ui, 28.);
        text(
            ui,
            sub(head, 14., 0., 20., 28.),
            "#",
            14.,
            Weight::Medium,
            FAINT,
        );
        text(
            ui,
            sub(head, 46., 0., 160., 28.),
            tr("Title"),
            14.,
            Weight::Medium,
            FAINT,
        );
        if album {
            text(
                ui,
                sub(head, title_w + 119., 0., 120., 28.),
                tr("Album"),
                14.,
                Weight::Medium,
                FAINT,
            )
        }
        if added {
            text(
                ui,
                sub(head, date_x, 0., DATE_W, 28.),
                tr("Date added"),
                14.,
                Weight::Medium,
                FAINT,
            );
        }
        if plays {
            center(
                ui,
                sub(head, w - 302., 0., 126., 28.),
                tr("Plays"),
                14.,
                Weight::Medium,
                FAINT,
            );
        }
        ui.painter().icon(
            vec2(head.right() - 84., head.center().y),
            16.,
            Icon::Clock,
            FAINT,
        );
        ui.painter().fill(
            rect(head.left(), head.bottom(), w, 1.),
            0.,
            Color::white(0.1),
        );
        let len = order.map_or(ts.len(), |o| o.len().min(ts.len()));
        let n = limit.unwrap_or(len).min(len);
        let area = row(ui, 60. * n as f32);
        let first = ((ui.clip.top() - area.top()) / 60.).floor().max(0.) as usize;
        let last = (((ui.clip.bottom() - area.top()) / 60.).ceil().max(0.) as usize).min(n);
        for i in first..last {
            let src = order.map_or(i, |o| o.get(i).copied().unwrap_or(i));
            let t = &ts[src];
            let b = sub(area, 0., 60. * i as f32, w, 58.);
            let id = ui.make_id(("track", limit, i, &t.uri));
            let source = editable.and_then(|l| {
                l.uids
                    .get(src)
                    .filter(|x| !x.is_empty())
                    .map(|x| (u.to_owned(), x.clone()))
            });
            self.v
                .right_targets
                .push((b, Menu::track(t.clone(), source.clone())));
            let (r, _) = hit(ui, id, b, &t.title);
            let on = self.current(&t.uri);
            let inside = r.hovered
                || ui
                    .ctx
                    .input
                    .pointer
                    .is_some_and(|p| b.contains(p) && ui.clip.contains(p));
            let hover = ui
                .ctx
                .animate_bool(id.with("row-hover"), inside, Tuning::new(0.26, 1.0));
            let active = ui
                .ctx
                .animate_bool(id.with("row-active"), on, Tuning::new(0.34, 1.0));
            ui.painter().fill(
                b,
                13.,
                Color::white(0.075 * hover).lerp(accent_color().fade(0.115), active),
            );
            let index = sub(b, 0., 0., 39., 58.);
            let vis = hover.max(active).clamp(0., 1.);
            if vis > 0.01 {
                ui.painter().icon(
                    index.center(),
                    18.,
                    if on && self.audio.is_playing() {
                        Icon::Pause
                    } else {
                        Icon::Play
                    },
                    accent_color().fade(vis),
                );
            }
            if vis < 0.99 {
                center(
                    ui,
                    index,
                    &(i + 1).to_string(),
                    15.,
                    Weight::Regular,
                    MUTED.fade(1. - vis),
                );
            }
            self.cover(ui, sub(b, 44., 7., 44., 44.), &t.art, false, Icon::Music);
            text(
                ui,
                sub(b, 102., 4., title_w, 26.),
                item_title(&t.uri, &t.title),
                15.5,
                Weight::Semibold,
                WHITE.lerp(accent_color(), active),
            );
            let artist_x = if t.explicit {
                102. + explicit_badge(ui, sub(b, 102., 29., 17., 22.))
            } else {
                102.
            };
            let artists = sub(b, artist_x, 29., (title_w - (artist_x - 102.)).max(20.), 22.);
            let mut artist_targets = Vec::new();
            let artist_hit = artist_links(
                ui,
                id.with("artists"),
                artists,
                &t.artists,
                &t.artist_names,
                14.5,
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
        }
        out
    }

    fn clear_track_selection(&mut self) {
        self.v.selecting = false;
        self.v.selected_tracks.clear();
        self.v.selection_uri.clear();
        self.v.selection_anchor = None;
    }

    fn click_track_row_selection(&mut self, ui: &mut Ui, list: &Rows, display_index: usize, shift: bool) {
        let key = canonical_uri(list.uri);
        if !self.v.selecting || self.v.selection_uri != key {
            self.v.selecting = true;
            self.v.selection_uri = key;
            self.v.selected_tracks.clear();
            self.v.selection_anchor = None;
        }
        let len = list.order.map_or(list.tracks.len(), |o| o.len().min(list.tracks.len()));
        let idx_at = |i: usize| list.order.map_or(i, |o| o.get(i).copied().unwrap_or(i));
        let at = |i: usize| list.tracks.get(idx_at(i));
        if shift {
            if let Some(anchor) = self.v.selection_anchor {
                let (a, b) = if anchor <= display_index {
                    (anchor, display_index)
                } else {
                    (display_index, anchor)
                };
                for i in a..=b.min(len.saturating_sub(1)) {
                    if let Some(t) = at(i) {
                        if offline::can_download(t) {
                            self.v.selected_tracks.insert(t.uri.clone());
                        }
                    }
                }
                self.v.selection_anchor = Some(display_index);
                ui.ctx.request_repaint();
                return;
            }
        }
        if let Some(t) = at(display_index) {
            if offline::can_download(t) {
                if !self.v.selected_tracks.remove(&t.uri) {
                    self.v.selected_tracks.insert(t.uri.clone());
                }
                self.v.selection_anchor = Some(display_index);
                ui.ctx.request_repaint();
            }
        }
    }

    fn track_selection_bar(&mut self, ui: &mut Ui, list: &Rows) {
        let a = row(ui, 44.);
        ui.painter().fill(a, 8., Color::white(0.06));
        let tracks = self.selected_tracks_in(list);
        let count = self.v.selected_tracks.len();
        let label = if count == 0 {
            tr("Select tracks").to_string()
        } else {
            tf("{count} selected", &[("count", &count.to_string())])
        };
        let room = (a.width() - 340.).max(110.);
        let l = clamp(ui, &label, 13.5, Weight::Semibold, room, 1);
        ui.painter().text(vec2(a.left() + 14., a.center().y - l.size.y * 0.5), &l, WHITE);
        let can = !tracks.is_empty();
        let mut x = a.right() - 8.;
        let cancel_w = 32.;
        let cancel = rect(x - cancel_w, a.top() + 6., cancel_w, 32.);
        let clear = icon(ui, "select-cancel", cancel, Icon::Close, tr("Cancel"), false);
        x -= cancel_w + 8.;
        let dl = tr("Download");
        let dl_w = (ui.ctx.measure(dl, 13.5, Weight::Semibold).x + 44.).max(94.);
        let dl_rect = rect(x - dl_w, a.top() + 6., dl_w, 32.);
        let old = ui.enabled;
        ui.enabled = old && can;
        let download = pill(ui, "select-download", dl_rect, dl, Some(Icon::Download), false);
        ui.enabled = old;
        x -= dl_w + 8.;
        let to_label = tr("Download to…");
        let to_w = (ui.ctx.measure(to_label, 13.5, Weight::Semibold).x + 44.).max(112.);
        let mut to_folder = false;
        if x - to_w > a.left() + 90. {
            let to_rect = rect(x - to_w, a.top() + 6., to_w, 32.);
            ui.enabled = old && can;
            to_folder = pill(ui, "select-download-to", to_rect, to_label, Some(Icon::Folder), false);
            ui.enabled = old;
        }
        if clear {
            self.clear_track_selection();
            ui.ctx.request_repaint();
        } else if can && download {
            let source = list.uri.to_string();
            self.clear_track_selection();
            self.start_export(ui.ctx, tracks, source, None);
        } else if can && to_folder {
            let source = list.uri.to_string();
            self.clear_track_selection();
            self.pick_download_folder(ui.ctx, Some(offline::ExportPick { tracks, source }));
        }
    }

    pub fn rows(&mut self, ui: &mut Ui, list: Rows) {
        let (w, h) = (ui.available_width(), self.look.row);
        let ts = list.tracks;
        let len = list.order.map_or(ts.len(), |o| o.len().min(ts.len()));
        let album = w > 640.
            && !list.uri.starts_with("spotify:album:")
            && ts.iter().take(30).any(|t| t.album.as_ref().is_some_and(|a| !a.name.is_empty()));
        // What a search found does not follow each other.
        let mix = list.all.is_none() && self.mixes(list.uri);
        if mix {
            self.want_tempos(list.uri, ts.len(), ts.iter().map(|t| t.uri.as_str()))
        }
        // Tempo and key take the place of how often a song was played.
        let tempo_w = if mix && w > 520. { 150. } else { 0. };
        let plays = !mix && w > 860. && ts.iter().take(30).any(|t| t.playcount.is_some());
        let flat = css::spotify();
        if self.v.selecting && canonical_uri(list.uri) == self.v.selection_uri {
            self.track_selection_bar(ui, &list);
        }
        let choosing = self.v.selecting && canonical_uri(list.uri) == self.v.selection_uri;
        let liked_page = list.uri == LIKED || list.uri == LIKED_SONGS_URI || self.route.uri() == LIKED;
        let added = w > 760. && (liked_page || flat && ts.iter().take(30).any(|t| !t.added_at.is_empty()));
        const DATE_W: f32 = 132.;
        let time_x = w - 92.;
        let cols_right = time_x - 40.;
        let date_x = if added { cols_right - DATE_W } else { cols_right };
        let plays_x = if plays { date_x - if flat && added { 28. } else { 8. } - 96. } else { date_x };
        let text_x = if list.art { 46. + h } else { 46. };
        let free = plays_x - text_x - 8. - tempo_w;
        let title_w = (if album { free * 0.57 } else { free }).max(60.);
        let tempo_x = text_x + title_w + 18.;
        let album_x = tempo_x + tempo_w;
        // Spotify leaves the popular songs of an artist without one.
        let source_of = |i: usize| list.order.map_or(i, |o| o.get(i).copied().unwrap_or(i));
        self.v.picked.check(list.uri, |i| ts.get(source_of(i)).map(|t| t.uri.as_str()));
        let picked = if self.v.picked.list == list.uri { self.v.picked.rows.len() } else { 0 };
        let names = if flat { !list.uri.starts_with("spotify:artist:") } else { album || plays || added || mix };
        if names {
            let a = row(ui, if flat { 34. } else { 26. });
            let size = if flat { 12.5 } else { 12. };
            let a = sub(a, 0., 0., w, if flat { 32. } else { 26. });
            if flat {
                center(ui, sub(a, 0., 0., 42., 26.), "#", size, Weight::Regular, MUTED);
                ui.painter().fill(sub(a, 0., 31., w, 1.), 0., Color::white(0.1))
            }
            let count = tf("{count} selected", &[("count", &picked.to_string())]);
            let (title, color) = if picked > 0 { (count.as_str(), accent_color()) } else { (tr("Title"), MUTED) };
            text(ui, sub(a, if flat { 46. } else { text_x }, 0., 120., 26.), title, size, Weight::Medium, color);
            if tempo_w > 0. {
                text(ui, sub(a, tempo_x, 0., 60., 26.), tr("BPM"), size, Weight::Medium, MUTED);
                text(ui, sub(a, tempo_x + 76., 0., 70., 26.), tr("Key"), size, Weight::Medium, MUTED)
            }
            if album {
                text(ui, sub(a, album_x, 0., 120., 26.), tr("Album"), size, Weight::Medium, MUTED);
            }
            if added {
                text(ui, sub(a, date_x, 0., DATE_W, 26.), tr("Date added"), size, Weight::Medium, MUTED);
            }
            if plays {
                right(ui, sub(a, plays_x, 0., 92., 26.), tr("Plays"), size, Weight::Medium, MUTED);
            }
            if flat {
                ui.painter().icon(vec2(a.left() + time_x + 42., a.top() + 13.), 17., Icon::Clock, muted_color())
            } else {
                right(ui, sub(a, time_x, 0., 50., 26.), tr("Time"), size, Weight::Medium, MUTED)
            }
        }
        let n = list.limit.min(len);
        // Between two songs there is their transition.
        let step = h + if mix { mixer::GAP } else { 0. };
        let area = row(ui, step * n as f32);
        let keys = ui.ctx.input.modifiers;
        // Once a row is picked, Ctrl+A picks the rest of its list.
        if picked > 0 && !self.v.editing && take_select_all(ui.ctx) {
            let uri = |i: usize| ts.get(source_of(i)).map(|t| t.uri.clone());
            self.v.picked.anchor = 0;
            self.v.picked.press(list.uri, n.saturating_sub(1), true, uri);
            self.v.picked.songs = Arc::new(picked_songs(&self.v.picked, &list, source_of));
            ui.ctx.request_repaint()
        }
        // Only rows in view are laid out, so three thousand cost the same as twenty.
        let first = ((ui.clip.top() - area.top()) / step).floor().max(0.) as usize;
        let last = (((ui.clip.bottom() - area.top()) / step).ceil().max(0.) as usize).min(n);
        for i in first..last {
            let src = source_of(i);
            let Some(t) = ts.get(src) else { continue };
            let b = sub(area, 0., step * i as f32, w, if flat { h } else { h - 2. });
            let mid = |x: f32, w: f32| sub(b, x, 0., w, b.height());
            let id = ui.make_id(("row", list.limit, i, &t.uri));
            let source = list.own.and_then(|l| l.uids.get(src).filter(|x| !x.is_empty()).map(|x| (list.uri.to_owned(), x.clone())));
            let chosen = self.v.picked.has(list.uri, i);
            // One picked row has the full menu of a song.
            let menu = if chosen && picked > 1 { Menu::Songs(self.v.picked.songs.clone()) } else { Menu::track(t.clone(), source) };
            self.v.right_targets.push((b, menu.clone()));
            let name = if t.title.is_empty() {
                tr("Untitled")
            } else {
                item_title(&t.uri, &t.title)
            };
            let (r, _) = hit(ui, id, b, name);
            let menu_open = matches!(&self.v.menu, Some(Menu::Song(song, _)) if song.uri == t.uri);
            let inside = r.hovered || self.over(ui, b) || menu_open;
            let hover = ui.ctx.animate_bool(id.with("inside"), inside, Tuning::SNAP);
            let on = self.current(&t.uri);
            let pickable = offline::can_download(t);
            let downloaded = self.is_downloaded(&t.uri);
            let downloading = self.is_track_downloading(&t.uri);
            let picked = choosing && pickable && self.v.selected_tracks.contains(&t.uri);
            if flat {
                let base = Color::white(0.1 * hover);
                ui.painter().fill(b, 4., base.lerp(accent_color().fade(0.2), if picked { 1. } else { 0. }));
            } else {
                let base = Color::white(0.075 * hover).lerp(accent_color().fade(0.13), if on { 1. } else { 0. });
                ui.painter().fill(b, h * 0.24, base.lerp(accent_color().fade(0.16), if picked { 1. } else { 0. }));
            }
            if chosen {
                ui.painter().fill(b, if flat { 4. } else { h * 0.24 }, Color::white(0.16))
            }
            let index = mid(0., 42.);
            if choosing && pickable {
                let c = index.center();
                if picked {
                    ui.painter().icon(c, 19., Icon::CheckCircle, accent_color());
                } else {
                    let ring = Rect::from_center_size(c, Vec2::splat(18.));
                    ui.painter().stroke(ring, Corner::Capsule, 1.6, WHITE.fade(0.4 + 0.35 * hover));
                }
            } else if hover > 0.01 {
                let glyph = if self.audio.is_playing() && self.is_here(list.uri, t, i) { Icon::Pause } else { Icon::Play };
                ui.painter().icon(index.center(), 15., glyph, WHITE.fade(hover));
            }
            if on && hover < 0.99 && !(choosing && pickable) {
                let old = ui.opacity;
                ui.opacity *= 1. - hover;
                bars(ui, index.center(), 15., self.audio.is_playing());
                ui.opacity = old;
            } else if hover < 0.99 && !(choosing && pickable) {
                center(ui, index, &(i + 1).to_string(), if flat { 14.5 } else { 13. }, Weight::Regular, muted_color().fade(1. - hover));
            }
            if list.art {
                let z = if flat { 40. } else { h - 10. };
                self.cover(ui, sub(b, if flat { 46. } else { 42. }, (b.height() - z) * 0.5, z, z), &t.art, false, Icon::Music);
            }
            let artists = !t.artist_names.is_empty();
            let y = b.height() * 0.5;
            let title = sub(b, text_x, if artists { y - 20. } else { y - 11. }, title_w, 22.);
            let (size, weight) = if flat { (14.5, Weight::Regular) } else { (14.5, Weight::Semibold) };
            text(ui, title, name, size, weight, if on { accent_color() } else { WHITE });
            let mut on_artist = false;
            let live_done = self.is_track_downloaded_live(&t.uri);
            if artists {
                let mut artists_x = text_x;
                if downloading {
                    let spin = ui.ctx.time as f32 * 2.4;
                    let mut painter = ui.painter();
                    download_ring(
                        &mut painter,
                        vec2(b.left() + artists_x + 7., b.top() + y + 9.),
                        6.2,
                        1.8,
                        0.,
                        0,
                        spin,
                        false,
                    );
                    ui.ctx.request_repaint_after(Duration::from_millis(33));
                    artists_x += 20.;
                } else if live_done {
                    let mut painter = ui.painter();
                    download_glyph(
                        &mut painter,
                        vec2(b.left() + artists_x + 7., b.top() + y + 9.),
                        7.,
                        accent_color(),
                        ink_color(),
                    );
                    artists_x += 20.;
                }
                if t.explicit {
                    artists_x += explicit_badge(ui, sub(b, artists_x, y, 17., 18.));
                }
                let artists_w = (title_w - (artists_x - text_x)).max(10.);
                on_artist = self.artist_line(ui, id.with("by"), sub(b, artists_x, y, artists_w, 18.), t, 12.2);
            }
            if let Some(tempo) = self.tempo(&t.uri).filter(|_| tempo_w > 0.).cloned() {
                text(ui, mid(tempo_x, 60.), &format!("{:.0}", tempo.bpm), 12.5, Weight::Regular, MUTED);
                mixer::key_chip(ui, mid(tempo_x + 76., 60.), &tempo)
            }
            // The player passes over what it cannot play.
            let later = (i + 1..n).filter(|_| mix && t.is_playable()).filter_map(|n| ts.get(list.order.map_or(n, |o| o[n])));
            if let Some(next) = later.into_iter().find(|t| t.is_playable() && !self.track_blocked(t)) {
                self.transition_chip(ui, id.with("transition"), sub(area, if flat { 46. } else { 42. }, step * i as f32 + h, w - 46., mixer::GAP), list.uri, [t, next])
            }
            if let Some(al) = t.album.as_ref().filter(|_| album) {
                let a = mid(album_x, date_x - album_x - 14.);
                if link_text_ex(ui, id.with("album"), a, &al.name, 12.2, Weight::Regular, MUTED).0 && !al.uri.is_empty() {
                    self.open(ui.ctx, &al.uri)
                }
            }
            if added {
                let when = format_added_at(&t.added_at);
                if !when.is_empty() {
                    text(ui, mid(date_x, DATE_W), &when, 12.2, Weight::Regular, MUTED);
                }
            }
            if let Some(n) = t.playcount.filter(|_| plays) {
                right(ui, mid(plays_x + 22., 70.), &format_count(n), 12.2, Weight::Regular, MUTED);
            }
            if plays && !choosing && hover < 0.01 && (downloading || (downloaded && (!artists || !self.downloads.has_track(&t.uri)))) {
                ui.painter().icon(
                    vec2(b.left() + plays_x + 12., b.center().y),
                    16.,
                    if downloading { Icon::Download } else { Icon::DownloadCircle },
                    if downloading { muted_color() } else { accent_color() },
                );
            }
            self.heart(ui, id.with("like"), sub(b, time_x - 34., y - 17., 34., 34.), t, hover);
            let time = if t.duration_ms == 0 {
                "–".into()
            } else if flat && mix {
                format_ms(t.duration_ms.saturating_add(500))
            } else {
                format_ms(t.duration_ms)
            };
            right(ui, mid(time_x, 50.), &time, 12.2, Weight::Regular, MUTED);
            let old = ui.opacity;
            ui.opacity *= hover;
            let dots = icon(ui, id.with("dots"), sub(b, w - 38., y - 17., 34., 34.), Icon::Ellipsis, tr("Song options"), false);
            ui.opacity = old;
            if dots || r.secondary_clicked && !on_artist {
                self.popup(ui.ctx, menu)
            } else if r.clicked() && (keys.command || keys.shift) {
                self.v.picked.press(list.uri, i, keys.shift, |i| ts.get(source_of(i)).map(|t| t.uri.clone()));
                self.v.picked.songs = Arc::new(picked_songs(&self.v.picked, &list, source_of));
                ui.ctx.request_repaint()
            } else if r.clicked() {
                self.v.picked.clear();
                if self.track_blocked(t) {
                    ui.ctx.toast(Some(Icon::Warning), tr("This artist is blocked."))
                } else {
                    if let Route::Search(q) = &self.route {
                        let q = q.clone();
                        self.extra.remember(&q);
                        self.remember_history(recent_item_from_track(t));
                    }
                    let ordered: Vec<Track>;
                    let at = list.all.and_then(|o| o.iter().position(|&j| j == src)).unwrap_or(i);
                    let play_ts: &[Track] = if let Some(o) = list.all.or(list.order) {
                        ordered = o.iter().filter_map(|&j| ts.get(j).cloned()).collect();
                        &ordered
                    } else {
                        ts
                    };
                    self.play_index(list.name, list.uri, play_ts, at, ui.ctx.time)
                }
            }
        }
    }
    pub fn files(&mut self, ui: &mut Ui, ts: &[Track]) {
        ui.spacing = 0.;
        page_title(ui, tr("Local files"));
        let folders = self.prefs.local_folders.clone();
        if folders.is_empty() && ts.is_empty() {
            if state(ui, Icon::Folder, tr("No music folders yet"), tr("Add one or drop it here: MP3, M4A, AAC, FLAC, Ogg, WAV"), Some((tr("Add folder"), Icon::Plus))) {
                self.jobs.pick_folder()
            }
            return;
        }
        ui.space(12.);
        for (i, path) in folders.iter().enumerate() {
            let a = row(ui, 36.);
            let (_, h) = hit(ui, ("folder", i), a, path);
            ui.painter().fill(a, 10., Color::white(0.05 * h));
            ui.painter().icon(vec2(a.left() + 14., a.center().y), 17., Icon::Folder, muted_color());
            text(ui, sub(a, 34., 0., a.width() - 76., 36.), path, 14., Weight::Regular, muted_color().lerp(WHITE, h));
            if !self.v.scanning && icon(ui, ("remove", i), sub(a, a.width() - 34., 1., 34., 34.), Icon::Close, tr("Remove folder"), false) {
                self.forget_folder(path)
            }
        }
        let files = self.prefs.local_files.len();
        if files > 0 {
            let a = row(ui, 36.);
            let label = tf("Separate files: {count}", &[("count", &files.to_string())]);
            ui.painter().icon(vec2(a.left() + 14., a.center().y), 17., Icon::Music, muted_color());
            text(ui, sub(a, 34., 0., a.width() - 76., 36.), &label, 14., Weight::Regular, muted_color());
            if !self.v.scanning && icon(ui, "remove-files", sub(a, a.width() - 34., 1., 34., 34.), Icon::Close, tr("Remove these files from the list"), false) {
                self.forget_files()
            }
        }
        ui.space(8.);
        let a = row(ui, 36.);
        let add = button_width(ui, tr("Add folder"), 14., 51., 126.);
        let label = if self.v.scanning { tr("Scanning…") } else { tr("Rescan") };
        let rescan = button_width(ui, label, 14., 51., 118.);
        // The filter needs its 120 points more than this button its words.
        let words = a.width() >= add + rescan + 144.;
        let rescan = if words { rescan } else { 36. };
        if pill(ui, "add", sub(a, 0., 0., add, 36.), tr("Add folder"), Some(Icon::Plus), false) {
            self.jobs.pick_folder()
        }
        let b = sub(a, add + 8., 0., rescan, 36.);
        if if words { pill(ui, "rescan", b, label, Some(Icon::Repeat), false) } else { icon(ui, "rescan", b, Icon::Repeat, label, false) } {
            self.scan()
        }
        let w = (a.width() - add - rescan - 24.).clamp(120., 320.);
        self.v.editing |= ui.in_rect("local-filter", sub(a, a.width() - w, 0., w, 36.), |ui| ui.add(TextEdit::new(&mut self.v.local_filter).search().hint(tr("Filter")).width(w)).focused);
        ui.space(12.);
        let q = self.v.local_filter.trim().to_lowercase();
        let filter: Vec<Track> = if q.is_empty() {
            vec![]
        } else {
            ts.iter().filter(|t| t.title.to_lowercase().contains(&q) || t.artist_names.to_lowercase().contains(&q)).cloned().collect()
        };
        let songs = if q.is_empty() { ts } else { &filter };
        if songs.is_empty() {
            let (title, hint) = if q.is_empty() {
                (tr("No songs in these folders"), tr("Add another one, or rescan after copying music here"))
            } else {
                (tr("No songs match the filter"), tr("Try part of a title or an artist"))
            };
            state(ui, Icon::Music, title, hint, None);
        } else {
            self.rows(ui, Rows { name: tr("Local files"), uri: LOCAL, tracks: songs, order: None, all: None, own: None, limit: usize::MAX, art: ui.available_width() >= pages::TIGHT })
        }
    }
    pub fn downloads_page(&mut self, ui: &mut Ui) {
        ui.spacing = 0.;
        page_title(ui, tr("Downloads"));
        ui.space(12.);

        let active_playlist = self
            .download
            .as_ref()
            .map(|d| (d.uri.clone(), d.title.clone(), d.done, d.total, d.canceling));
        let active_export = self
            .v
            .export
            .as_ref()
            .map(|e| (e.current.clone(), e.done, e.total, e.canceling));
        let has_active_playlist = active_playlist.is_some();
        let has_active_export = active_export.is_some();
        let queued: Vec<(String, usize, String)> = self
            .v
            .export_queue
            .iter()
            .map(|e| {
                (
                    e.source.clone(),
                    e.tracks.len(),
                    e.tracks
                        .first()
                        .map_or_else(String::new, |t| t.title.clone()),
                )
            })
            .collect();

        if has_active_playlist || has_active_export {
            section_title(ui, tr("Active"));
            if let Some((uri, title, done, total, canceling)) = active_playlist {
                let cancel = self.download_row(
                    ui,
                    "active-playlist",
                    if title.is_empty() {
                        tr("Playlist").to_string()
                    } else {
                        title
                    },
                    if total > 0 {
                        tf(
                            "{done} of {total} tracks",
                            &[("done", &done.to_string()), ("total", &total.to_string())],
                        )
                    } else {
                        tr("Preparing download").to_string()
                    },
                    Icon::Download,
                    Some(if canceling {
                        tr("Canceling…")
                    } else {
                        tr("Cancel")
                    }),
                );
                if cancel {
                    self.cancel_download(ui.ctx, &uri);
                }
            }
            if let Some((current, done, total, canceling)) = active_export {
                let cancel = self.download_row(
                    ui,
                    "active-export",
                    if current.is_empty() {
                        tr("Tracks").to_string()
                    } else {
                        current
                    },
                    if total > 0 {
                        tf(
                            "{done} of {total} tracks",
                            &[("done", &done.to_string()), ("total", &total.to_string())],
                        )
                    } else {
                        tr("Preparing download").to_string()
                    },
                    Icon::Music,
                    Some(if canceling {
                        tr("Canceling…")
                    } else {
                        tr("Cancel")
                    }),
                );
                if cancel {
                    self.cancel_export(ui.ctx);
                }
            }
            ui.space(16.);
        }

        if !queued.is_empty() {
            section_title(ui, tr("Queued"));
            for (n, (_, count, first)) in queued.iter().enumerate() {
                let title = if first.is_empty() {
                    tf("{count} tracks", &[("count", &count.to_string())])
                } else if *count == 1 {
                    first.clone()
                } else {
                    tf(
                        "{name} · {count} tracks",
                        &[("name", first), ("count", &count.to_string())],
                    )
                };
                self.download_row(
                    ui,
                    ("queued", n),
                    title,
                    tr("Waiting in queue").to_string(),
                    Icon::Queue,
                    None,
                );
            }
            ui.space(16.);
        }

        let mut downloaded: Vec<(String, String, usize)> = self
            .downloads
            .playlists
            .values()
            .map(|p| (p.uri.clone(), p.title.clone(), p.tracks.len()))
            .collect();
        downloaded.sort_by_key(|(_, title, _)| title.to_lowercase());
        let mut exported: Vec<Track> = self
            .extra
            .exported_tracks
            .values()
            .map(|item| item.track.clone())
            .collect();
        for uri in &self.extra.downloaded_tracks {
            if !self.extra.exported_tracks.contains_key(uri) {
                exported.push(Track {
                    uri: uri.clone(),
                    title: tr("Unknown track").to_owned(),
                    playable: true,
                    ..Track::default()
                });
            }
        }
        let mut standalone = self.downloads.standalone_tracks();
        for track in &mut standalone {
            if track.title == track.uri {
                if let Some(found) = self.pages.values().find_map(|page| match &**page {
                    Page::List(list) => list.tracks.iter().find(|item| item.uri == track.uri).cloned(),
                    Page::Album(album) => album.tracks.iter().find(|item| item.uri == track.uri).cloned(),
                    Page::Files(files) => files.iter().find(|item| item.uri == track.uri).cloned(),
                    Page::Show(_, tracks) => tracks.iter().find(|item| item.uri == track.uri).cloned(),
                    Page::Track(item) if item.uri == track.uri => Some(item.clone()),
                    _ => None,
                }) {
                    *track = found;
                } else if let Some(now) = self.audio.now_playing.as_ref().filter(|item| item.uri == track.uri) {
                    *track = now.clone();
                }
            }
        }
        let mut seen: HashSet<String> = self.downloads.playlists.values()
            .flat_map(|playlist| playlist.tracks.iter().map(|track| track.uri.clone()))
            .collect();
        seen.extend(exported.iter().map(|track| track.uri.clone()));
        for track in standalone {
            if seen.insert(track.uri.clone()) {
                exported.push(track);
            }
        }
        exported.sort_by_key(|track| track.title.to_lowercase());
        if downloaded.is_empty()
            && exported.is_empty()
            && !has_active_playlist
            && !has_active_export
            && queued.is_empty()
        {
            state(
                ui,
                Icon::Download,
                tr("No downloaded music yet"),
                tr("Download tracks, playlists or albums to listen offline"),
                None,
            );
            return;
        }
        if !downloaded.is_empty() {
            section_title(ui, tr("Downloaded"));
            for (n, (uri, title, count)) in downloaded.iter().enumerate() {
                let uri_open = uri.clone();
                let uri_remove = uri.clone();
                let title = if title.is_empty() {
                    tr("Downloaded playlist").to_string()
                } else {
                    title.clone()
                };
                let detail = tf(
                    "{count} tracks · Offline available",
                    &[("count", &count.to_string())],
                );
                let can_remove = self.download.is_none();
                let (open, remove) = self.download_row_with_click(
                    ui,
                    ("downloaded", n),
                    title,
                    detail,
                    Icon::CheckCircle,
                    can_remove.then_some(tr("Remove")),
                );
                if remove {
                    self.remove_download(ui.ctx, &uri_remove);
                } else if open {
                    self.go(Route::item(&uri_open));
                }
            }
        }
        if !exported.is_empty() {
            section_title(ui, tr("Tracks"));
            self.rows(
                ui,
                Rows {
                    name: tr("Downloads"),
                    uri: "rustify:downloads",
                    tracks: &exported,
                    order: None,
                    own: None,
                    limit: usize::MAX,
                    art: true,
                },
            );
        }
    }
    fn download_row(
        &mut self,
        ui: &mut Ui,
        key: impl Hash,
        title: String,
        detail: String,
        icon_kind: Icon,
        action: Option<&str>,
    ) -> bool {
        self.download_row_with_click(ui, key, title, detail, icon_kind, action)
            .1
    }
    fn download_row_with_click(
        &mut self,
        ui: &mut Ui,
        key: impl Hash,
        title: String,
        detail: String,
        icon_kind: Icon,
        action: Option<&str>,
    ) -> (bool, bool) {
        let a = row(ui, 58.);
        let (r, h) = hit(ui, (&key, "open"), a, &title);
        ui.painter().fill(a, 12., Color::white(0.05 * h));
        ui.painter().icon(
            vec2(a.left() + 18., a.center().y),
            20.,
            icon_kind,
            muted_color().lerp(WHITE, h),
        );
        text(
            ui,
            sub(a, 42., 7., a.width() - 190., 22.),
            &title,
            14.5,
            Weight::Semibold,
            WHITE,
        );
        text(
            ui,
            sub(a, 42., 30., a.width() - 190., 18.),
            &detail,
            12.5,
            Weight::Regular,
            MUTED,
        );
        let button = rect(a.right() - 132., a.top() + 14., 116., 30.);
        let pressed = action.is_some_and(|label| outline(ui, (&key, "action"), button, label));
        if action.is_none() && h > 0.01 {
            ui.painter().stroke(button, 15., 1., Color::white(0.12));
        }
        (r.clicked() && !pressed, pressed)
    }
    fn forget_folder(&mut self, path: &str) {
        self.prefs.local_folders.retain(|p| p != path);
        self.forget(vec![path.into()])
    }
    fn forget_files(&mut self) {
        let files = std::mem::take(&mut self.prefs.local_files);
        self.forget(files.into_iter().map(PathBuf::from).collect())
    }
    /// Takes what is in `gone` from the list, except for what another entry still covers.
    fn forget(&mut self, gone: Vec<PathBuf>) {
        self.save();
        let jobs = self.jobs.clone();
        self.v.scanning = true;
        let keep: Vec<_> = self.prefs.local_folders.iter().chain(&self.prefs.local_files).map(PathBuf::from).collect();
        tokio::task::spawn_blocking(move || {
            let mut files = local_files::load_registry();
            files.retain(|f| !gone.iter().any(|g| f.path.starts_with(g)) || keep.iter().any(|k| f.path.starts_with(k)));
            jobs.send(Event::Scanned(local_files::save_registry(&files).is_ok()))
        });
    }
    pub fn settings(&mut self, ui: &mut Ui) {
        page_title(ui, tr("Settings"));
        let search = row(ui, 44.);
        let r = ui.in_rect("settings-search", sub(search, 0., 2., search.width(), 38.), |ui| {
            let a = ui.available();
            ui.add(TextEdit::new(&mut self.v.settings_query).search().hint(tr("Search settings")).width(a.width()))
        });
        ui.ctx.access_label(r.id, tr("Search settings"));
        self.v.editing |= r.focused;
        let q = self.v.settings_query.trim().to_lowercase();
        let searching = !q.is_empty();
        SETTINGS_FOUND.set(0);
        self.color_settings(ui, &q);
        ui.space(4.);
        let b = self.setting(ui, tr("Language"));
        let current = self.extra.language.unwrap_or_else(i18n::current);
        let mut selected = current.index();
        let names: Vec<&str> = Language::ALL.iter().map(|l| l.native_name()).collect();
        let picked = ui.in_rect("language", b, |ui| {
            ComboBox::new(&mut selected, &names)
                .width(b.width())
                .max_height(220.)
                .show(ui)
        });
        if picked {
            let next = Language::from_index(selected);
            if next != current {
                self.extra.language = Some(next);
                i18n::set(next);
                self.v.lang_at = ui.ctx.time.max(0.001);
                self.save();
                crate::tray::refresh_language();
                // Spotify's own titles are in the old language.
                self.pages.retain(|r, _| matches!(r, Route::Profile | Route::Library(_)));
                self.loading.clear();
                self.errors.clear();
                self.reload(Route::library());
                ui.ctx.request_repaint();
            }
        }
        ui.space(8.);
        let a = row(ui, 94.);
        surface(ui, a, 23., 0.);
        let exit = button_width(ui, tr("Sign out"), 14., 32., 118.);
        if let Some(p) = self.pages.get(&Route::Profile).cloned() {
            if let Page::Profile(user) = p.as_ref() {
                self.cover(
                    ui,
                    sub(a, 15., 14., 66., 66.),
                    &user.avatar,
                    true,
                    Icon::User,
                );
                text(
                    ui,
                    sub(a, 98., 14., a.width() - exit - 137., 36.),
                    &user.display_name,
                    22.,
                    Weight::Bold,
                    WHITE,
                );
                let status = if self.v.plan.is_empty() {
                    tr("Signed in with Spotify").into()
                } else {
                    format!("Spotify {}, {}", self.v.plan, self.v.market)
                };
                text(
                    ui,
                    sub(a, 98., 49., a.width() - exit - 137., 25.),
                    &status,
                    14.,
                    Weight::Regular,
                    MUTED,
                )
            }
        } else {
            text(
                ui,
                a.shrink(18.),
                tr("Spotify account"),
                19.,
                Weight::Semibold,
                WHITE,
            )
        }
        if pill(
            ui,
            "exit",
            sub(a, a.width() - 19. - exit, 28., exit, 38.),
            tr("Sign out"),
            None,
            false,
        ) {
            self.popup(ui.ctx, Menu::Logout)
        }
        group(ui, tr("Playback"));
        let a = self.setting(ui, tr("Volume"));
        self.volume(ui, a);
        let b = self.setting(ui, tr("Audio output"));
        if pill(ui, "output", b, tr("Choose device"), Some(Icon::Devices), false) {
            self.v.pane = Pane::AudioOutput;
            self.jobs.outputs()
        }
        let labels: Vec<&str> = AudioQuality::ALL.iter().map(|q| tr(q.label())).collect();
        let b = self.setting(ui, tr("Streaming quality"));
        let mut quality = self.extra.audio_quality.index();
        let picked = ui.in_rect("streaming-quality", b, |ui| {
            ComboBox::new(&mut quality, &labels)
                .width(b.width())
                .max_height(260.)
                .show(ui)
        });
        if picked {
            let next = AudioQuality::from_index(quality);
            if next != self.extra.audio_quality {
                self.extra.audio_quality = next;
                rustify_core::spclient::set_audio_quality(next);
                self.save();
                if self.remote_target().is_none() && self.audio.now_playing.is_some() {
                    self.player.reload_audio();
                }
            }
        }
        para(ui, tr(self.extra.audio_quality.detail()));
        let format = &self.audio.format_label;
        let target = playback::stream_name(format)
            .filter(|_| self.audio.now_playing.is_some())
            .map(|name| (name.to_owned(), playback::stream_badge(format)));
        if self.v.stream_note != target {
            self.v.stream_note_prev = self.v.stream_note.take();
            self.v.stream_note = target;
            self.v.stream_note_at = ui.ctx.time.max(0.001);
        }
        let t = if self.extra.reduce || self.v.stream_note_at <= 0. {
            1.
        } else {
            ((ui.ctx.time - self.v.stream_note_at) / 0.18).clamp(0., 1.) as f32
        };
        if t < 1. {
            ui.ctx.request_repaint()
        }
        let ease = t * t * (3. - 2. * t);
        // Both notes share one slot, so "Downloads" never moves when the line changes.
        let fallback = tr("Auto picks the best quality available. Lossless prefers FLAC and falls back to 320 kbps; requires Spotify Premium.");
        let fallback_layout = ui.layout_text(fallback, &TextStyle::new(14.).wrap(ui.available_width()));
        let a = row(ui, fallback_layout.size.y.max(28.));
        let draw_note = |ui: &mut Ui, note: &Option<(String, Option<&'static str>)>, alpha: f32| {
            if alpha <= 0.002 {
                return;
            }
            match note {
                None => {
                    let y = (a.center().y - fallback_layout.size.y * 0.5).round();
                    ui.painter().text(vec2(a.left().round(), y), &fallback_layout, muted_color().fade(alpha));
                }
                Some((name, badge)) => {
                    let line = tf("Currently playing: {format}", &[("format", name)]);
                    let l = ui.layout_text(&line, &TextStyle::new(14.));
                    let y = (a.center().y - l.size.y * 0.5).round();
                    ui.painter().text(vec2(a.left().round(), y), &l, muted_color().fade(alpha));
                    if let Some(badge) = badge {
                        let bl = ui.layout_text(badge, &TextStyle::new(11.5).weight(Weight::Semibold));
                        let badge_w = bl.size.x + 22.;
                        let bx = (a.left() + l.size.x + 10.).min((a.right() - badge_w).max(a.left()));
                        let b = rect(bx, a.center().y - 11., badge_w, 22.);
                        ui.painter().fill(b, Corner::Capsule, Color::hex(0x3b82f6).fade(alpha));
                        ui.painter().text(
                            vec2((b.center().x - bl.size.x * 0.5).round(), (b.center().y - bl.size.y * 0.5).round()),
                            &bl,
                            WHITE.fade(alpha),
                        );
                    }
                }
            }
        };
        if self.v.stream_note_at > 0. && t < 1. {
            draw_note(ui, &self.v.stream_note_prev, 1. - ease);
        }
        draw_note(ui, &self.v.stream_note, if self.v.stream_note_at > 0. { ease } else { 1. });
        group(ui, tr("Downloads"));
        let b = self.setting(ui, tr("Download quality"));
        let mut quality = self.extra.download_quality.index();
        let picked = ui.in_rect("download-quality", b, |ui| {
            ComboBox::new(&mut quality, &labels)
                .width(b.width())
                .max_height(260.)
                .show(ui)
        });
        if picked {
            self.extra.download_quality = AudioQuality::from_index(quality);
            self.save();
        }
        para(ui, tr(self.extra.download_quality.detail()));
        let a = self.setting(ui, tr("Download folder"));
        if pill(ui, "download-folder", a, tr("Change…"), Some(Icon::Folder), false) {
            self.pick_download_folder(ui.ctx, None);
        }
        let folder = self.download_dir().display().to_string();
        let a = row(ui, 24.);
        let l = clamp(ui, &folder, 12.5, Weight::Regular, a.width(), 1);
        ui.painter().text(vec2(a.left(), a.center().y - l.size.y * 0.5), &l, MUTED);
        if let Some(exp) = self.v.export.as_ref() {
            let (done, total, current, canceling) =
                (exp.done, exp.total, exp.current.clone(), exp.canceling);
            let label = if canceling {
                tr("Canceling…").to_string()
            } else if total > 0 {
                tf(
                    "Downloading {done} of {total}",
                    &[("done", &done.to_string()), ("total", &total.to_string())],
                )
            } else {
                tr("Downloading…").to_string()
            };
            let a = row(ui, 32.);
            text(ui, sub(a, 0., 0., a.width() - 92., 32.), &label, 13., Weight::Medium, WHITE);
            if outline(ui, "cancel-export", sub(a, a.width() - 84., 0., 84., 30.), tr("Cancel")) {
                self.cancel_export(ui.ctx);
            }
            if !current.is_empty() {
                let a = row(ui, 20.);
                let l = clamp(ui, &current, 12., Weight::Regular, a.width(), 1);
                ui.painter().text(vec2(a.left(), a.center().y - l.size.y * 0.5), &l, MUTED);
            }
            ui.ctx.request_repaint_after(Duration::from_millis(33));
        }
        self.equalizer(ui);
        let enabled = ui.enabled;
        if self.audio.context_uri == rustify_core::dj::URI {
            para(ui, tr("DJ controls the order of this set. Your playback settings return when you play something else."));
            ui.enabled = false;
        }
        let mut mode = match self.audio.repeat {
            RepeatMode::Off => 0,
            RepeatMode::Context => 1,
            RepeatMode::Track => 2,
        };
        let b = self.setting(ui, tr("Repeat"));
        let repeat_labels = [tr("Off"), tr("All"), tr("One")];
        if ui
            .in_rect("rep", b, |ui| {
                ui.add(Segmented::new(&mut mode, &repeat_labels).width(b.width()))
            })
            .changed()
        {
            self.set_repeat_active(
                [RepeatMode::Off, RepeatMode::Context, RepeatMode::Track][mode],
            )
        }
        if self.setting_switch(ui, tr("Shuffle"), self.audio.shuffle) {
            self.toggle_shuffle_active()
        }
        if self.setting_switch(ui, tr("Auto-advance"), self.audio.auto_advance) {
            self.player.set_auto_advance(!self.audio.auto_advance)
        }
        ui.enabled = enabled;
        if self.setting_switch(ui, tr("Canvas in Now Playing"), self.extra.canvas) {
            self.extra.canvas ^= true;
            self.save()
        }
        if self.setting_switch(ui, tr("Same volume for all songs"), !self.extra.uneven) {
            self.extra.uneven ^= true;
            rustify_player::set_normalization(!self.extra.uneven);
            self.save()
        }
        if self.setting_switch(ui, tr("Media keys"), !self.extra.no_keys) {
            self.extra.no_keys ^= true;
            self.save()
        }
        if !self.extra.no_keys {
            para(
                ui,
                if self.media.is_some() && !self.v.media_error {
                    tr("Media session ready")
                } else {
                    tr("Media session unavailable. Toggle to retry.")
                },
            )
        }
        if cfg!(windows) {
            if self.setting_switch(ui, tr("Shortcuts in other windows"), self.extra.hotkeys) {
                self.extra.hotkeys ^= true;
                self.save()
            }
            if self.extra.hotkeys {
                let taken = self.hotkeys.as_ref().map(|h| h.taken.join(", ")).filter(|keys| !keys.is_empty());
                match taken {
                    Some(keys) => para(ui, &tf("Used by another program: {keys}", &[("keys", &keys)])),
                    None => para(ui, tr("Ctrl+Alt+Shift with Space plays or pauses, with ← and → changes the track, with ↑ and ↓ the volume")),
                }
            }
        }
        if self.setting_switch(ui, tr("Spotify Connect (beta)"), !self.extra.no_connect) {
            self.extra.no_connect ^= true;
            self.connect.enable(!self.extra.no_connect);
            self.save();
        }
        if !self.extra.no_connect {
            para(ui, tr(&self.connect.status()));
            para(
                ui,
                tr("Connect uses a private Spotify session, so Discord shows only Rustify."),
            );
        }
        heading(ui, tr("Appearance"));
        let b = self.setting(ui, tr("Color theme"));
        let theme = themes::find(self.extra.theme.as_deref());
        let mut selected = theme.map_or(0, |t| {
            1 + themes::THEMES.iter().position(|x| x.id == t.id).unwrap_or(0)
        });
        let names: Vec<&str> = std::iter::once(tr("Default"))
            .chain(themes::THEMES.iter().map(|t| tr(t.name)))
            .collect();
        let (from, to) = theme.map_or((ACCENT, Color::hex(0x211c38)), |t| (t.from, t.to));
        let swatch = sub(b, 0., 3., 28., 28.);
        let mut p = ui.painter();
        p.gradient(swatch, Corner::Capsule, from, to, vec2(0.6, 1.));
        p.stroke(swatch, Corner::Capsule, 1., Color::white(0.3));
        drop(p);
        let b = sub(b, 38., 0., b.width() - 38., b.height());
        let picked = ui.in_rect("color-theme", b, |ui| {
            ComboBox::new(&mut selected, &names)
                .width(b.width())
                .max_height(220.)
                .show(ui)
        });
        if picked {
            self.extra.theme = selected
                .checked_sub(1)
                .and_then(|i| themes::THEMES.get(i))
                .map(|t| t.id.to_owned());
            self.save();
            ui.ctx.request_repaint();
        }
        if self.extra.theme.is_some() {
            para(
                ui,
                tr("Color themes replace the blurred artwork background."),
            );
        }
        self.icon_setting(ui);
        // Windows shortcuts follow the choice, see `setup::restyle_shortcuts`.
        if !cfg!(windows) {
            para(
                ui,
                tr("Taskbar pins and shortcuts keep the built-in icon."),
            );
        }
        if self.setting_switch(ui, tr("Blurred artwork"), !self.extra.plain) {
            self.extra.plain ^= true
        }
        if !self.extra.plain {
            let b = self.setting(ui, tr("Background"));
            let mut mode = match self.extra.backdrop {
                Backdrop::Cover => 0,
                Backdrop::Gradient => 1,
                Backdrop::Canvas => 2,
            };
            if ui
                .in_rect("backdrop", b, |ui| {
                    ui.add(
                        Segmented::new(&mut mode, &[tr("Cover"), tr("Gradient"), tr("Canvas")])
                            .width(b.width()),
                    )
                })
                .changed()
            {
                self.extra.backdrop =
                    [Backdrop::Cover, Backdrop::Gradient, Backdrop::Canvas][mode];
                self.save();
            }
            para(
                ui,
                tr("Canvas falls back to the gradient when a track has none."),
            );
        }
        let b = self.setting(ui, tr("Frame rate limit"));
        let mut limit = match self.extra.fps_limit {
            FpsLimit::Fps60 => 0,
            FpsLimit::Fps90 => 1,
            FpsLimit::Adaptive => 2,
        };
        let fps_labels = [tr("60 fps"), tr("90 fps"), tr("Adaptive")];
        if ui
            .in_rect("fps-limit", b, |ui| {
                ui.add(Segmented::new(&mut limit, &fps_labels).width(b.width()))
            })
            .changed()
        {
            self.extra.fps_limit = match limit {
                0 => FpsLimit::Fps60,
                1 => FpsLimit::Fps90,
                _ => FpsLimit::Adaptive,
            };
            self.save();
        }
        para(ui, tr("Adaptive follows the display refresh rate."));
        if self.setting_switch(ui, tr("Energy saver, 30 fps"), self.extra.eco) {
            self.extra.eco ^= true;
            self.save()
        }
        if self.setting_switch(ui, tr("Reduce motion"), self.extra.reduce) {
            self.extra.reduce ^= true;
            self.save()
        }
        if self.setting_switch(ui, tr("Library as covers only"), self.extra.compact) {
            let next = !self.extra.compact;
            self.fold_library(next)
        }
        if self.setting_switch(ui, tr("Custom CSS (hot-reload)"), self.extra.custom_css) {
            self.extra.custom_css ^= true;
            self.save();
        }
        if self.extra.custom_css {
            let css_path = css::default_css_path();
            para(
                ui,
                &tf(
                    "CSS file: {path}",
                    &[("path", &css_path.display().to_string())],
                ),
            );
            ui.horizontal(|ui| {
                if action(ui, tr("Open folder"), Icon::Folder, false) {
                    css::open_folder(&css_path);
                }
                if action(ui, tr("Open file"), Icon::Pencil, false) {
                    css::open_file(&css_path);
                }
            });
        }
        #[cfg(windows)]
        {
            group(ui, tr("Startup and window behavior"));
            self.startup_setting(ui);
        }
        #[cfg(not(windows))]
        group(ui, tr("Window"));
        let minimize = self.extra.close_behavior == CloseBehavior::MinimizeToTray;
        if self.setting_switch(ui, tr("Close button should minimize the Rustify window"), minimize) {
            self.extra.close_behavior = if minimize { CloseBehavior::Quit } else { CloseBehavior::MinimizeToTray };
            self.save();
        }
        para(
            ui,
            match (tray::enabled(), minimize) {
                (false, _) => tr("This desktop has no tray, so closing the window quits Rustify."),
                (true, true) => tr("Rustify keeps playing and waits in the tray."),
                (true, false) => tr("Closing the window quits Rustify."),
            },
        );
        group(ui, tr("Lyrics"));
        let b = self.setting(ui, tr("Text size"));
        let lyric_sizes = [tr("Small"), tr("Normal"), tr("Large")];
        if ui
            .in_rect("text-size", b, |ui| {
                ui.add(
                    Segmented::new(&mut self.extra.lyric_size, &lyric_sizes)
                        .width(b.width()),
                )
            })
            .changed()
        {
            self.save()
        }
        let b = self.setting(ui, tr("Highlight"));
        let mut mode = self.extra.lyric_mode as usize;
        let modes = LyricMode::ALL.map(|(_, label)| tr(label));
        if ui.in_rect("lyric-mode", b, |ui| ui.add(Segmented::new(&mut mode, &modes).width(b.width()))).changed() {
            self.extra.lyric_mode = LyricMode::ALL[mode].0;
            self.save()
        }
        if self.setting_switch(ui, tr("Furigana above kanji"), !self.extra.no_furigana) {
            self.extra.no_furigana ^= true;
            self.save()
        }
        if self.setting_switch(ui, tr("Japanese, Korean and Chinese in Latin letters"), self.extra.lyric_latin) {
            self.extra.lyric_latin ^= true;
            self.save()
        }
        let b = self.setting(ui, tr("Timing adjustment"));
        if icon(
            ui,
            "earlier",
            sub(b, 0., 0., 34., 34.),
            Icon::Minus,
            tr("Delay by 100 ms"),
            false,
        ) {
            self.extra.offset = (self.extra.offset - 100).max(-5000);
            self.save()
        }
        if icon(
            ui,
            "later",
            sub(b, b.width() - 34., 0., 34., 34.),
            Icon::Plus,
            tr("Advance by 100 ms"),
            false,
        ) {
            self.extra.offset = (self.extra.offset + 100).min(5000);
            self.save()
        }
        if pill(
            ui,
            "offset-reset",
            b.shrink2(vec2(42., 0.)),
            &format!("{:+} ms", self.extra.offset),
            None,
            false,
        ) {
            self.extra.offset = 0;
            self.save()
        }
        group(ui, tr("Discord Rich Presence"));
        if self.setting_switch(ui, tr("Share listening activity"), self.extra.discord) {
            self.extra.discord ^= true;
            if self.extra.discord {
                self.presence = discord::spawn()
            } else if let Some(p) = self.presence.take() {
                p.clear()
            }
            self.v.last_presence = None;
            self.save();
        }
        para(
            ui,
            if let Some(p) = &self.presence {
                if self.v.last_presence.is_none() {
                    tr("Ready to share when you play music.")
                } else if p.connected() {
                    tr("Discord accepted your listening activity.")
                } else {
                    tr("Waiting for the Discord desktop app.")
                }
            } else if self.extra.discord {
                tr("Waiting for the Discord desktop app.")
            } else {
                tr("Sharing is off.")
            },
        );
        para(
            ui,
            tr("Uses the Rustify Discord application. The GitHub button is visible to other viewers; Discord hides it from your own profile."),
        );
        group(ui, tr("Storage"));
        let a = self.setting(ui, tr("Cache limit after restart"));
        let limits = [128, 256, 512, 1024, 2048];
        let mut i = limits
            .iter()
            .position(|v| *v == self.prefs.audio_cache_limit_mb)
            .unwrap_or(2);
        if ui
            .in_rect("limit", a, |ui| {
                ui.add(Segmented::new(&mut i, &["128", "256", "512", "1G", "2G"]).width(a.width()))
            })
            .changed()
        {
            self.prefs.audio_cache_limit_mb = limits[i];
            self.save()
        }
        ui.horizontal(|ui| {
            let size = (self.v.cache_bytes.unwrap_or(0) / 1048576).to_string();
            if action(
                ui,
                &tf("Clear cache, {size} MB", &[("size", &size)]),
                Icon::Trash,
                false,
            ) {
                self.popup(ui.ctx, Menu::Clear)
            }
        });
        para(
            ui,
            &tf(
                "Offline downloads, {size} MB",
                &[("size", &(self.v.download_bytes.unwrap_or(0) / 1048576).to_string())],
            ),
        );
        group(ui, tr("Proxy"));
        let a = self.setting(ui, tr("Proxy type"));
        self.v.proxy.mode(ui, a);
        self.v.proxy.fields(ui);
        self.v.editing |= self.v.proxy.typing;
        if self.v.proxy.ready() && action(ui, tr("Apply and reconnect"), Icon::Check, true) {
            self.v.reconnect = self.v.proxy.apply(ui.ctx)
        }
        group(ui, tr("Keyboard"));
        let columns = if ui.available_width() < 560. { 1 } else { 2 };
        let half = ui.available_width() / columns as f32;
        for pair in SHORTCUTS.chunks(columns) {
            let a = row(ui, 26.);
            for (n, (key, what)) in pair.iter().enumerate() {
                let x = n as f32 * half;
                text(ui, sub(a, x, 0., 98., 26.), tr(key), 14., Weight::Medium, WHITE);
                text(ui, sub(a, x + 102., 0., half - 110., 26.), tr(what), 14., Weight::Regular, MUTED);
            }
        }
        group(ui, tr("About Rustify"));
        let about = tf(
            "Rustify {version} is independent of Spotify AB.",
            &[("version", updater::CURRENT_VERSION)],
        );
        para(ui, &about);
        para(ui, tr("PlayPlay resources by SpotiRip-Lossless, CC BY-NC-SA 4.0."));
        let u = row(ui, 42.);
        text(ui, sub(u, 0., 0., u.width() - 200., 42.), &debug_info::build(), 14., Weight::Medium, MUTED);
        if pill(ui, "copy-debug-info", sub(u, u.width() - 176., 2., 176., 38.), tr("Copy debug info"), Some(Icon::Copy), false) {
            self.v.copy_debug_info = true
        }
        para(ui, tr("For bug reports: this build, your system and how playback does. No account, file or song names."));
        let u = row(ui, 42.);
        let checking = self.updater.checking();
        let spinning = checking && !self.extra.reduce;
        if spinning {
            sized_spinner(ui, u.min + vec2(10., 21.), 0.9, 8.);
        }
        let x = if spinning { 26. } else { 0. };
        text(
            ui,
            sub(u, x, 0., u.width() - 180. - x, 42.),
            &self.updater.summary(),
            14.,
            Weight::Medium,
            MUTED,
        );
        if pill(
            ui,
            "check-update",
            sub(u, u.width() - 176., 2., 176., 38.),
            tr("Check for updates"),
            Some(Icon::Download),
            false,
        ) && !checking
        {
            self.updater.check_now();
        }
        #[cfg(windows)]
        crate::setup::portable_action(ui, &mut self.setup_child);
        ui.hyperlink(
            tr("View license"),
            "https://creativecommons.org/licenses/by-nc-sa/4.0/",
        );
        if searching && SETTINGS_FOUND.get() == 0 {
            let a = row(ui, 132.);
            ui.painter().icon(vec2(a.center().x, a.top() + 30.), 26., Icon::Search, muted_color());
            center(ui, sub(a, 0., 58., a.width(), 26.), tr("No settings found"), 17., Weight::Semibold, WHITE);
            center(ui, sub(a, 0., 86., a.width(), 22.), tr("Try another word or phrase"), 13., Weight::Regular, MUTED);
        }
    }
    fn icon_setting(&mut self, ui: &mut Ui) {
        let a = row(ui, 104.);
        let theme = css::active();
        let fill = theme
            .surface_bg
            .map_or(Color::white(0.044), |c| c.fade(0.45))
            .fade(theme.surface_opacity.unwrap_or(1.));
        ui.painter().fill(a, 13., fill);
        text(
            ui,
            sub(a, 15., 4., a.width() - 30., 36.),
            tr("App icon"),
            15.,
            Weight::Medium,
            text_color(),
        );
        let step = ((a.width() - 30.) / icons::ICONS.len() as f32).min(60.);
        let size = (step - 14.).min(44.);
        for (i, choice) in icons::ICONS.iter().enumerate() {
            let b = sub(a, 18. + i as f32 * step, 47., size, size);
            let name = tr(choice.name);
            let (r, h) = hit(ui, ("app-icon", choice.id), b, name);
            let d = press(ui, &r);
            choice.paint(ui, b.expand(1.5 * h - 2. * d));
            if choice.id == icons::selected().id {
                ui.painter()
                    .stroke(b.expand(4.5), size * 0.28 + 4.5, 2., accent_color());
            }
            if r.hovered {
                tooltip(ui.ctx, r.id, b, name)
            }
            if r.clicked() {
                self.extra.app_icon = Some(choice.id.to_owned());
                icons::select(Some(choice.id));
                self.save();
                ui.ctx.request_repaint();
            }
        }
    }
}

fn shortcuts(ui: &mut Ui) {
    let items = [
        (tr("Space"), tr("Play / pause")),
        ("Ctrl + ← / →", tr("Previous / next")),
        (tr("Ctrl + F"), tr("Search")),
        ("L", tr("Lyrics")),
        ("Q", tr("Queue")),
        (tr("F11"), tr("Full screen")),
        (tr("Esc"), tr("Close")),
    ];
    let columns = (ui.available_width() / 220.).floor().clamp(1., 4.) as usize;
    for group in items.chunks(columns) {
        let line = row(ui, 28.);
        let width = line.width() / columns as f32;
        for (i, &(key, label)) in group.iter().enumerate() {
            let x = i as f32 * width;
            let w = (ui.ctx.measure(key, 13., Weight::Semibold).x + 16.).max(28.);
            let cap = sub(line, x, 1., w, 26.);
            ui.painter().fill(cap, 7., Color::white(0.09));
            center(ui, cap, key, 13., Weight::Semibold, text_color());
            let desc = sub(line, x + w + 9., 0., width - w - 14., 28.);
            text(ui, desc, label, 14., Weight::Regular, MUTED);
        }
    }
}

impl Desk {
    #[cfg(windows)]
    fn startup_setting(&mut self, ui: &mut Ui) {
        use crate::autostart::Mode;
        let modes = [Mode::Off, Mode::Normal, Mode::Minimized];
        let labels = [tr("No"), tr("Yes"), tr("Minimized")];
        let b = self.setting_with(ui, tr("Launch Rustify on Windows startup"), 158.);
        // Refresh external changes without querying the registry every frame.
        let current = match self.startup {
            Some((at, mode)) if at.elapsed() < Duration::from_secs(1) => mode,
            _ => {
                let mode = Mode::current().unwrap_or_default();
                self.startup = Some((Instant::now(), mode));
                mode
            }
        };
        let mut selected = current as usize;
        let picked = ui.in_rect("windows-startup", b, |ui| {
            ComboBox::new(&mut selected, &labels)
                .width(b.width())
                .show(ui)
        });
        let next = modes.get(selected).copied().unwrap_or(current);
        if picked && next != current {
            if next.apply().is_err() {
                ui.ctx.toast(
                    Some(Icon::Warning),
                    tr("Couldn’t change Windows startup settings."),
                );
            }
            self.startup = None;
        }
    }
    fn setting(&self, ui: &mut Ui, label: &str) -> Rect {
        // Three choices next to each other need the lower limit. The label wraps then.
        let size = (ui.available_width() * 0.47).clamp(190., 266.);
        self.setting_with(ui, label, size)
    }
    /// A line with a control of width `size` at its end. A label without enough room wraps.
    fn setting_with(&self, ui: &mut Ui, label: &str, size: f32) -> Rect {
        let query = self.v.settings_query.trim();
        if !query.is_empty() {
            if settings_hit(query, label) {
                settings_mark();
            } else {
                return rect(-100_000. - size, -100_000., size, 34.);
            }
        }
        setting_row(ui, label, size)
    }
    fn color_settings(&mut self, ui: &mut Ui, query: &str) {
        let searching = !query.trim().is_empty();
        let base = css::base_active();
        let spotify = css::spotify();
        let text = base.text.unwrap_or(WHITE);
        let muted = base.muted.unwrap_or(MUTED);
        let ink = base.ink.unwrap_or(INK);
        let accent = base.accent.unwrap_or(ACCENT);
        let icons = base.icon_color.unwrap_or(muted);
        let background = base.bg_top.unwrap_or(if spotify { Color::BLACK } else { Color::hex(0x211c38) });
        let panels = base.surface_bg.unwrap_or(if spotify { Color::hex(0x1f1f1f) } else { Color::hex(0x3c3650) });
        let buttons = base.button_bg.unwrap_or(if spotify { Color::hex(0x2a2a2a) } else { Color::hex(0x4a4163) });
        let button_text = base.button_color.unwrap_or(text);
        let active_buttons = base.button_active_bg.unwrap_or(WHITE);
        let active_button_text = base.button_active_color.unwrap_or(ink);
        let play_button = base.play_bg.unwrap_or(if spotify { Color::hex(0x1ed760) } else { text });
        let play_icon = base.play_color.unwrap_or(ink);
        let names = ["Accent", "Text", "Muted text", "Icons", "Background", "Panels and cards", "Buttons", "Button text", "Active buttons", "Active button text", "Play button", "Play icon"];
        let all = !searching || settings_hit_any(query, &["Element colors", "colors", "color", "palette"]);
        let any = all || names.iter().any(|name| settings_hit(query, tr(name)));
        if searching && !any { return; }
        let mut changed = false;
        let mut draw_rows = |ui: &mut Ui, colors: &mut crate::css::ThemeColors, all: bool, changed: &mut bool| {
            macro_rules! row {
                ($key:expr, $field:ident, $fallback:expr) => {
                    if all || settings_hit(query, tr($key)) {
                        *changed |= color_row(ui, $key, tr($key), &mut colors.$field, $fallback);
                    }
                };
            }
            row!("Accent", accent, accent);
            row!("Text", text, text);
            row!("Muted text", muted, muted);
            row!("Icons", icons, icons);
            row!("Background", background, background);
            row!("Panels and cards", panels, panels);
            row!("Buttons", buttons, buttons);
            row!("Button text", button_text, button_text);
            row!("Active buttons", active_buttons, active_buttons);
            row!("Active button text", active_button_text, active_button_text);
            row!("Play button", play_button, play_button);
            row!("Play icon", play_icon, play_icon);
            if !colors.is_empty() && action(ui, tr("Reset colors"), Icon::Undo, false) {
                *colors = Default::default();
                *changed = true;
            }
        };
        if searching {
            settings_mark();
            group(ui, tr("Element colors"));
            draw_rows(ui, &mut self.extra.colors, all, &mut changed);
        } else {
            ui.space(10.);
            Collapsing::new(tr("Element colors")).show(ui, |ui| {
                para(ui, tr("Pick colors for interface elements. They apply to Spotify and Liquid Glass; reset a color to return to the current version's default."));
                draw_rows(ui, &mut self.extra.colors, true, &mut changed);
            });
        }
        if changed {
            css::set_colors(self.extra.colors);
            self.save();
            ui.ctx.request_repaint();
        }
    }
    fn setting_switch(&self, ui: &mut Ui, label: &str, mut value: bool) -> bool {
        let a = self.setting_with(ui, label, 52.);
        let r = ui.in_rect(label, sub(a, 0., 3., 52., 32.), |ui| ui.add(Toggle::new(&mut value).scale(0.86).tint(accent_color())));
        ui.ctx.access_label(r.id, label);
        r.changed()
    }
}
/// A settings line with a control of `size` points at its end.
fn setting_row(ui: &mut Ui, label: &str, size: f32) -> Rect {
    let w = ui.available_width();
    let l = ui.layout_text(label, &TextStyle::new(15.).weight(Weight::Medium).wrap(w - size - 35.));
    let a = row(ui, (l.size.y + 24.).max(48.).round());
    let mut p = ui.painter();
    let theme = css::active();
    let bg = theme.surface_bg.unwrap_or_else(|| Color::white(0.044));
    let fg = theme.text.unwrap_or(WHITE);
    p.fill(a, 13., bg.fade(theme.surface_opacity.unwrap_or(1.0)));
    p.text(vec2(a.left() + 15., (a.center().y - l.size.y * 0.5).round()), &l, fg);
    drop(p);
    sub(a, w - size - 14., (a.height() * 0.5 - 17.).round(), size, 34.)
}

/// A settings row with a hex label, color swatch and per-color reset.
fn color_row(ui: &mut Ui, key: &'static str, label: &str, value: &mut Option<u32>, fallback: Color) -> bool {
    let control = setting_row(ui, label, 168.);
    let mut swatch = value.map(Color::hex).unwrap_or(fallback);
    let before = *value;
    let hex = value.map(|v| format!("#{v:06X}")).unwrap_or_else(|| tr("Default").to_string());
    let l = ui.layout_text(&hex, &TextStyle::new(12.).weight(Weight::Medium));
    ui.painter().text(vec2(control.left(), (control.center().y - l.size.y * 0.5).round()), &l, muted_color());
    let pick = rect(control.left() + 68., control.top() + 2., 46., 30.);
    let changed = ui.in_rect(("color-pick", key), pick, |ui| ui.add(ColorPicker::new(&mut swatch))).changed();
    if changed { *value = Some(swatch.to_hex() & 0xffffff); }
    if value.is_some() {
        let reset = rect(control.right() - 28., control.top() + 3., 28., 28.);
        if icon(ui, ("color-reset", key), reset, Icon::Undo, tr("Reset"), false) {
            *value = None;
            return true;
        }
    }
    *value != before || changed
}

/// One of several choices. Returns how far it is pointed at, and how far it is chosen.
fn choice(ui: &mut Ui, key: impl std::hash::Hash, a: Rect, label: &str, on: bool) -> (Response, f32, f32) {
    let id = ui.make_id(key);
    let r = ui.interact(id, a, Sense::Click);
    if let Some(n) = ui.access(id, rust_glass::accessibility::Role::RadioButton, a) {
        n.label(label).toggled(on);
    }
    if r.hovered {
        ui.ctx.cursor = rust_glass::context::Cursor::Pointer
    }
    let h = ui.ctx.animate_bool(id.with("hover"), r.hovered, Tuning::SNAP);
    let t = ui.ctx.animate_bool(id.with("on"), on, Tuning::SNAP);
    (r, h, t.clamp(0., 1.))
}

fn group(ui: &mut Ui, s: &str) {
    ui.space(14.);
    section_title(ui, s)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ctrl_and_shift_pick_rows() {
        let uris = ["a", "b", "c", "d", "e"];
        let uri = |i: usize| uris.get(i).map(|u| u.to_string());
        let mut p = Picked::default();
        let rows = |p: &Picked| p.rows.keys().copied().collect::<Vec<_>>();
        p.press("x", 1, false, uri);
        p.press("x", 3, false, uri);
        assert_eq!(rows(&p), [1, 3]);
        p.press("x", 1, false, uri);
        assert_eq!(rows(&p), [3]);
        p.press("x", 3, false, uri);
        p.press("x", 3, false, uri);
        p.press("x", 9, true, uri);
        assert_eq!(rows(&p), [3, 4], "a range ends with the list");
        p.press("x", 2, true, uri);
        assert_eq!(rows(&p), [2, 3], "the range keeps its start");
        p.check("y", |_| None);
        assert!(p.has("x", 2) && !p.has("y", 2));
        p.check("x", |i| ["a", "c", "b", "d"].get(i).copied());
        assert!(rows(&p).is_empty(), "other songs are there now");
        p.press("x", 1, false, uri);
        p.press("y", 0, false, uri);
        assert_eq!(rows(&p), [0], "one list at a time");
        assert!(p.clear() && !p.clear());
    }
    #[test]
    fn picked_songs_follow_the_sorted_order() {
        let song = |uri: &str| Track { uri: uri.into(), ..Default::default() };
        let page = PlaylistPage { tracks: vec![song("a"), song("b"), song("local:x")].into(), uids: ["1", "2", ""].map(String::from).into(), ..Default::default() };
        let order = [2, 1, 0];
        let list = Rows { name: "n", uri: "p", tracks: &page.tracks, order: Some(&order), own: Some(&page), limit: 9, art: true };
        let mut p = Picked::default();
        for i in [2, 1] {
            p.press("p", i, false, |i| Some(page.tracks[order[i]].uri.clone()));
        }
        let songs = picked_songs(&p, &list, |i| order[i]);
        assert_eq!(songs.tracks.iter().map(|t| t.uri.as_str()).collect::<Vec<_>>(), ["b", "a"]);
        assert_eq!(songs.source, Some(("p".into(), vec!["2".into(), "1".into()])));
        p.press("p", 0, false, |i| Some(page.tracks[order[i]].uri.clone()));
        assert_eq!(picked_songs(&p, &list, |i| order[i]).source, None);
    }
    #[test]
    fn library_lines_say_each_thing_once_and_hide_generated_names() {
        let line = |kind, subtitle: &str| item_line(&LibraryItem { kind, subtitle: subtitle.into(), ..Default::default() });
        assert_eq!(line(LibraryKind::Artist, "Artist"), "Artist");
        assert_eq!(line(LibraryKind::Playlist, "31abcdefghijklmnopqrstuvw0xy"), "Playlist");
        assert_eq!(line(LibraryKind::Playlist, "Loop Collective"), "Playlist, Loop Collective");
        assert_eq!(line(LibraryKind::Album, "Vera Lund"), "Album, Vera Lund");
        let counted = |kind| item_line(&LibraryItem { kind, count: Some(4), ..Default::default() });
        assert_eq!(counted(LibraryKind::LikedSongs), "4 songs");
        assert_eq!(counted(LibraryKind::Folder), "Folder");
    }
    #[test]
    fn filters_by_kind_and_text_and_keeps_pins_on_top() {
        let item = |name: &str, kind, pinned| LibraryItem { name: name.into(), uri: name.into(), kind, pinned, ..Default::default() };
        let all = [item("Ochre", LibraryKind::Album, false), item("Road", LibraryKind::Playlist, false), item("Дорога", LibraryKind::Playlist, true)];
        let names = |kind, q| filter(all.iter(), kind, q, LibrarySort::Recents).into_iter().map(|i| i.name).collect::<Vec<_>>();
        assert_eq!(names(None, ""), ["Дорога", "Ochre", "Road"], "without dates the order stays as it came");
        assert_eq!(names(Some(0), ""), ["Дорога", "Road"]);
        assert_eq!(names(None, " дОРо "), ["Дорога"]);
        assert!(names(Some(2), "").is_empty());
        let vera = LibraryItem { subtitle: "Artist".into(), ..item("Vera", LibraryKind::Artist, false) };
        assert!(filter([vera].iter(), None, "artist", LibrarySort::Name).is_empty(), "every artist is an Artist");
        let twice = [item("Road", LibraryKind::Playlist, false), item("Road", LibraryKind::Playlist, false)];
        assert_eq!(filter(twice.iter(), None, "road", LibrarySort::Name).len(), 1, "a list and its folder both have it");
    }
    #[test]
    fn sorts_the_library_four_ways() {
        let item = |name: &str, kind, by: &str, added: &str, played: &str| LibraryItem { name: name.into(), kind, subtitle: by.into(), added_at: added.into(), played_at: played.into(), ..Default::default() };
        let all = [
            item("Mix", LibraryKind::Playlist, "You", "2026-01-05T00:00:00Z", ""),
            item("Trips", LibraryKind::Folder, "", "", ""),
            item("ember", LibraryKind::Album, "Vera Lund", "2026-01-01T00:00:00Z", "2026-02-01T00:00:00Z"),
            item("Night Ferry", LibraryKind::Artist, "Artist", "2026-01-09T00:00:00Z", ""),
            item("Liked Songs", LibraryKind::LikedSongs, "", "", ""),
            item("Coast", LibraryKind::Playlist, "31abcdefghijklmnopqrstuvw0xy", "2026-01-03T00:00:00Z", "2025-12-01T00:00:00Z"),
        ];
        let names = |sort| filter(all.iter(), None, "", sort).into_iter().map(|i| i.name).collect::<Vec<_>>();
        assert_eq!(names(LibrarySort::Recents), ["Liked Songs", "ember", "Night Ferry", "Mix", "Coast", "Trips"]);
        assert_eq!(names(LibrarySort::Added), ["Liked Songs", "Night Ferry", "Mix", "Coast", "ember", "Trips"]);
        assert_eq!(names(LibrarySort::Name), ["Coast", "ember", "Liked Songs", "Mix", "Night Ferry", "Trips"]);
        assert_eq!(names(LibrarySort::Creator), ["Liked Songs", "Mix", "Night Ferry", "ember", "Coast", "Trips"], "a generated name is no creator");
    }
}
