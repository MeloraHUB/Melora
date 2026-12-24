use super::*;
use rust_glass::winit::window::ResizeDirection;

/// Height of the strip that moves the window, in points.
const STRIP: f32 = 36.;
/// Width kept free for the window controls at the right end of the strip.
const CONTROLS: f32 = 105.;
pub const OWN_FRAME: bool = !cfg!(target_os = "macos");

#[cfg(any(windows, target_os = "macos"))]
use rust_glass::winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
#[cfg(windows)]
use windows::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
    UI::{
        HiDpi::GetDpiForWindow,
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::*,
    },
};

#[cfg(windows)]
#[link(name = "dwmapi")]
extern "system" {
    fn DwmSetWindowAttribute(
        hwnd: isize,
        attr: u32,
        value: *const core::ffi::c_void,
        size: u32,
    ) -> i32;
}

#[cfg(windows)]
pub fn show_minimized(w: &Window) {
    if let Ok(handle) = w.window_handle() {
        if let RawWindowHandle::Win32(raw) = handle.as_raw() {
            unsafe {
                let _ = ShowWindow(HWND(raw.hwnd.get() as _), SW_SHOWMINNOACTIVE);
            }
            return;
        }
    }
    w.set_visible(true);
    w.set_minimized(true);
}

/// Zoom of the interface in percent. On Windows the title strip grows with it, and the hit test
/// below learns it from here. On macOS the title bar does not.
#[cfg(any(windows, target_os = "macos"))]
static ZOOM: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(100);

/// How far a page stays below the top of the window. `own` is the room for the controls Rustify
/// draws itself. macOS lays its title bar over the page instead, equally tall at any zoom.
#[cfg(not(target_os = "macos"))]
pub fn top_inset(own: f32) -> f32 {
    own
}
#[cfg(target_os = "macos")]
pub fn top_inset(_own: f32) -> f32 {
    const TITLE_BAR: f32 = 38.;
    TITLE_BAR * 100. / ZOOM.load(std::sync::atomic::Ordering::Relaxed) as f32
}

// Native non-client hit tests run before press/move events can be batched
// by the frame limiter. No Rust pointers are retained by the window.
#[cfg(windows)]
pub fn native_frame(w: &Window, enabled: bool) {
    if let Ok(handle) = w.window_handle() {
        if let RawWindowHandle::Win32(raw) = handle.as_raw() {
            let hwnd = HWND(raw.hwnd.get() as _);
            unsafe {
                if enabled {
                    let _ = SetWindowSubclass(hwnd, Some(test_frame), 1, 0);
                    // Windows 11 DWM rounds the borderless window corners.
                    let corner: i32 = 2; // DWMWCP_ROUND
                    let _ = DwmSetWindowAttribute(
                        hwnd.0 as isize,
                        33, // DWMWA_WINDOW_CORNER_PREFERENCE
                        (&corner as *const i32).cast(),
                        std::mem::size_of::<i32>() as u32,
                    );
                } else {
                    let _ = RemoveWindowSubclass(hwnd, Some(test_frame), 1);
                }
            }
        }
    }
}

/// The page reaches under a clear title bar, which the traffic lights share with an empty toolbar.
/// Full screen goes without the toolbar: there it would lie over the page.
#[cfg(target_os = "macos")]
pub fn native_frame(w: &Window, enabled: bool) {
    title_bar(w, true, enabled)
}

/// The controls of the mini player reach into the corners, so it keeps an ordinary title bar.
#[cfg(target_os = "macos")]
pub fn compact(w: &Window, on: bool) {
    title_bar(w, !on, !on)
}

#[cfg(not(target_os = "macos"))]
pub fn compact(_w: &Window, _on: bool) {}

#[cfg(target_os = "macos")]
fn title_bar(w: &Window, clear: bool, toolbar: bool) {
    use objc2::MainThreadMarker;
    use objc2_app_kit::{
        NSTitlebarSeparatorStyle, NSToolbar, NSView, NSWindowStyleMask, NSWindowTitleVisibility,
        NSWindowToolbarStyle,
    };

    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let Ok(handle) = w.window_handle() else {
        return;
    };
    let RawWindowHandle::AppKit(raw) = handle.as_raw() else {
        return;
    };
    let view = unsafe { &*raw.ns_view.as_ptr().cast::<NSView>() };
    let Some(window) = view.window() else {
        return;
    };
    let mask = window.styleMask();
    if mask.contains(NSWindowStyleMask::FullSizeContentView) != clear {
        window.setStyleMask(mask ^ NSWindowStyleMask::FullSizeContentView);
        // Without this the keyboard is dead until the next click.
        window.makeFirstResponder(Some(view));
    }
    window.setTitlebarAppearsTransparent(clear);
    let (title, line) = if clear {
        (NSWindowTitleVisibility::Hidden, NSTitlebarSeparatorStyle::None)
    } else {
        (NSWindowTitleVisibility::Visible, NSTitlebarSeparatorStyle::Automatic)
    };
    window.setTitleVisibility(title);
    window.setTitlebarSeparatorStyle(line);
    if window.toolbar().is_some() != toolbar {
        let empty = toolbar.then(|| NSToolbar::new(mtm));
        window.setToolbar(empty.as_deref());
    }
    window.setToolbarStyle(NSWindowToolbarStyle::UnifiedCompact);
}

#[cfg(not(any(windows, target_os = "macos")))]
pub fn native_frame(_w: &Window, _enabled: bool) {}

#[cfg(windows)]
unsafe extern "system" fn test_frame(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    if msg == WM_NCDESTROY {
        let _ = RemoveWindowSubclass(hwnd, Some(test_frame), id);
    }
    if msg == WM_NCHITTEST {
        let mut r = RECT::default();
        if GetWindowRect(hwnd, &mut r).is_ok() {
            let scale = GetDpiForWindow(hwnd).max(96) as f32 / 96.;
            let x = (lp.0 as i16 as i32 - r.left) as f32 / scale;
            let y = ((lp.0 >> 16) as i16 as i32 - r.top) as f32 / scale;
            let w = (r.right - r.left) as f32 / scale;
            let h = (r.bottom - r.top) as f32 / scale;
            if !IsZoomed(hwnd).as_bool() {
                let edge = match (x < 7., x > w - 7., y < 7., y > h - 7.) {
                    (true, _, true, _) => Some(HTTOPLEFT),
                    (true, _, _, true) => Some(HTBOTTOMLEFT),
                    (_, true, true, _) => Some(HTTOPRIGHT),
                    (_, true, _, true) => Some(HTBOTTOMRIGHT),
                    (true, _, _, _) => Some(HTLEFT),
                    (_, true, _, _) => Some(HTRIGHT),
                    (_, _, true, _) => Some(HTTOP),
                    (_, _, _, true) => Some(HTBOTTOM),
                    _ => None,
                };
                if let Some(code) = edge {
                    return LRESULT(code as isize);
                }
            }
            let zoom = ZOOM.load(std::sync::atomic::Ordering::Relaxed) as f32 / 100.;
            if y < STRIP * zoom && x < w - CONTROLS * zoom {
                return LRESULT(HTCAPTION as isize);
            }
        }
    }
    DefSubclassProc(hwnd, msg, wp, lp)
}

/// What the user asked the window to do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Minimize,
    /// Maximize, or restore a maximized window.
    Maximize,
    Close,
    Move,
    Resize(ResizeDirection),
    Menu(Vec2),
}

/// What part of the window frame a point is on.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Zone {
    Edge(ResizeDirection),
    Caption,
    Controls,
    Client,
}

/// Thickness of the edges that resize the window, and how far a corner
/// reaches along them.
const EDGE: f32 = 7.;
const CORNER: f32 = 16.;

fn zone(p: Vec2, size: Vec2, maximized: bool) -> Zone {
    use ResizeDirection::*;
    let (right, bottom) = (size.x - p.x, size.y - p.y);
    if !maximized && p.x.min(p.y).min(right).min(bottom) < EDGE {
        let (n, s) = (p.y < CORNER, bottom < CORNER);
        let (w, e) = (p.x < CORNER, right < CORNER);
        return Zone::Edge(match (n, s, w, e) {
            (true, _, true, _) => NorthWest,
            (true, _, _, true) => NorthEast,
            (_, true, true, _) => SouthWest,
            (_, true, _, true) => SouthEast,
            (true, ..) => North,
            (_, true, ..) => South,
            (_, _, true, _) => West,
            _ => East,
        });
    }
    match p.y < STRIP {
        true if right > CONTROLS => Zone::Caption,
        true => Zone::Controls,
        false => Zone::Client,
    }
}

fn resize_cursor(d: ResizeDirection) -> rust_glass::context::Cursor {
    use rust_glass::context::Cursor::*;
    use ResizeDirection::*;
    match d {
        East | West => ResizeHorizontal,
        North | South => ResizeVertical,
        NorthWest | SouthEast => ResizeNwSe,
        NorthEast | SouthWest => ResizeNeSw,
    }
}

/// Moving and resizing for a window without native hit tests.
fn frame(ui: &mut Ui, maximized: bool) -> Option<Action> {
    let a = ui.ctx.screen;
    let size = vec2(a.width(), a.height());
    let id = ui.make_id("caption");
    let bar = ui.interact(id, rect(0., 0., size.x - CONTROLS, STRIP), Sense::Drag);
    if bar.secondary_clicked {
        return bar.pointer.map(Action::Menu);
    }
    // The compositor takes the pointer once a move starts, so wait for the
    // pointer to leave the spot. That keeps double clicks working.
    let armed = id.with("armed");
    if bar.pressed {
        ui.ctx.set(armed, !bar.double_clicked);
        if bar.double_clicked {
            return Some(Action::Maximize);
        }
    }
    let from = ui.ctx.input.press_origin;
    if bar.held && bar.pointer.is_some_and(|p| (p - from).length() > 3.) && ui.ctx.get(armed) {
        ui.ctx.set(armed, false);
        return Some(Action::Move);
    }
    if maximized {
        return None;
    }
    let id = ui.make_id("edge");
    let mut action = None;
    for r in [
        rect(0., 0., size.x, EDGE),
        rect(0., size.y - EDGE, size.x, EDGE),
        rect(0., 0., EDGE, size.y),
        rect(size.x - EDGE, 0., EDGE, size.y),
    ] {
        let r = ui.interact(id, r, Sense::Drag);
        let Some(p) = r.pointer.filter(|_| r.hovered || r.pressed) else {
            continue;
        };
        if let Zone::Edge(d) = zone(if r.pressed { from } else { p }, size, false) {
            ui.ctx.cursor = resize_cursor(d);
            if r.pressed {
                action = Some(Action::Resize(d));
            }
        }
    }
    action
}

/// Title and window buttons. `native` leaves moving and resizing to the
/// system.
pub fn strip(ctx: &mut Context, maximized: bool, native: bool) -> Option<Action> {
    let a = ctx.screen;
    let id = Id::new("chrome");
    // Above modal scrims, so an open dialog never traps the window.
    let layer = ctx.layer(id, Order::Popup);
    let mut ui = Ui::new(ctx, layer, id, a);
    let mut action = if native {
        None
    } else {
        frame(&mut ui, maximized)
    };
    text(
        &mut ui,
        rect(24., 7., 100., 26.),
        "Rustify",
        13.,
        Weight::Bold,
        text_color(),
    );
    let bar = rect(a.right() - 102., 8., 92., 26.);
    let over = ui.interact(ui.make_id("bar"), bar, Sense::Hover).hovered;
    let theme = css::active();
    let idle = theme.icon_color.unwrap_or_else(muted_color);
    let mut cells = Vec::with_capacity(3);
    for (n, (label, kind)) in [
        (tr("Minimize window"), Action::Minimize),
        (
            if maximized {
                tr("Restore window")
            } else {
                tr("Maximize window")
            },
            Action::Maximize,
        ),
        (tr("Close window"), Action::Close),
    ]
    .into_iter()
    .enumerate()
    {
        let b = rect(bar.left() + 1. + n as f32 * 30., bar.top(), 30., bar.height());
        let (r, h) = hit(&mut ui, n, b, label);
        let d = press(&mut ui, &r);
        if r.hovered {
            tooltip(ui.ctx, r.id, r.rect, label)
        }
        if r.clicked() {
            action = Some(kind)
        }
        cells.push((b, h, d, kind, r.hovered));
    }
    let lit = over || cells.iter().any(|c| c.4);
    let lit = ui
        .ctx
        .animate_bool(id.with("lit"), lit, Tuning::SNAP)
        .clamp(0., 1.);
    let square = ui
        .ctx
        .animate_bool(id.with("max"), maximized, Tuning::SNAP)
        .clamp(0., 1.);
    surface(&mut ui, bar, 13., lit);
    for (b, h, d, kind, _) in cells {
        let close = kind == Action::Close;
        let back = if close {
            Color::hex(0xff6b7d).fade(0.62)
        } else {
            theme
                .icon_hover_bg
                .unwrap_or_else(|| accent_color().fade(0.26))
        };
        let c = idle.lerp(text_color(), h.max(lit * 0.4));
        let m = b.center();
        let mut p = ui.painter();
        p.fill(
            b.shrink2(vec2(2., 3.)).shrink(1.5 * d),
            Corner::Capsule,
            back.fade((h * (1. + 0.3 * d)).min(1.)),
        );
        let z = 4.5 - 0.5 * d;
        match kind {
            Action::Minimize => p.line(m - vec2(z, 0.), m + vec2(z, 0.), 1.4, c),
            Action::Maximize => {
                // Restoring brings a second window out from behind.
                let z = z + 0.5 * square;
                let k = square * 1.3;
                let front = Rect::from_center_size(m + vec2(-k, k), Vec2::splat((z - k) * 2.));
                p.stroke(front, 2.4 - 0.6 * square, 1.4, c);
                if square > 0.01 {
                    let c = c.fade(square);
                    let (r, t) = (m.x + z, m.y - z);
                    let turn = std::f32::consts::FRAC_PI_2;
                    p.line(vec2(m.x - z + 3.4, t), vec2(r - 2.2, t), 1.4, c);
                    p.arc(vec2(r - 2.2, t + 2.2), 2.2, 1.4, -turn, turn, c, c);
                    p.line(vec2(r, t + 2.2), vec2(r, m.y + z - 3.4), 1.4, c);
                }
            }
            _ => {
                let z = z - 0.4;
                p.line(m - vec2(z, z), m + vec2(z, z), 1.4, c);
                p.line(m + vec2(-z, z), m + vec2(z, -z), 1.4, c);
            }
        }
    }
    action
}

/// Draws the window controls and carries out what they ask for.
pub fn controls(ctx: &mut Context, w: &Window) {
    #[cfg(any(windows, target_os = "macos"))]
    {
        let zoom = ctx.pixels_per_point / w.scale_factor() as f32;
        ZOOM.store((zoom * 100.).round() as u32, std::sync::atomic::Ordering::Relaxed);
    }
    if !OWN_FRAME || w.fullscreen().is_some() {
        return;
    }
    let Some(action) = strip(ctx, w.is_maximized(), cfg!(windows)) else {
        return;
    };
    let result = match action {
        Action::Minimize => {
            w.set_minimized(true);
            Ok(())
        }
        Action::Maximize => {
            w.set_maximized(!w.is_maximized());
            Ok(())
        }
        Action::Close => {
            ctx.host_commands
                .push(rust_glass::context::HostCommand::Close);
            Ok(())
        }
        // The compositor keeps the release of a press that moves or resizes.
        Action::Move if ctx.hand_off_press() => w.drag_window(),
        Action::Resize(d) if ctx.hand_off_press() => w.drag_resize_window(d),
        Action::Move | Action::Resize(_) => Ok(()),
        Action::Menu(p) => {
            let p = p * ctx.pixels_per_point;
            w.show_window_menu(rust_glass::winit::dpi::PhysicalPosition::new(p.x, p.y));
            Ok(())
        }
    };
    if let Err(e) = result {
        eprintln!("window: {e}")
    }
}

/// The selected app icon, for the window, taskbar and Linux tray.
pub fn app_icon() -> rust_glass::WindowIcon {
    const SIZE: u32 = 64;
    rust_glass::WindowIcon {
        width: SIZE,
        height: SIZE,
        rgba: crate::icons::selected().render(SIZE),
    }
}

/// Shows the selected icon on a window that is already open.
pub fn refresh_icon(w: &Window) {
    let icon = app_icon();
    let Ok(icon) = rust_glass::winit::window::Icon::from_rgba(icon.rgba, icon.width, icon.height)
    else {
        return;
    };
    #[cfg(windows)]
    {
        use rust_glass::winit::platform::windows::WindowExtWindows;
        w.set_taskbar_icon(Some(icon.clone()));
    }
    w.set_window_icon(Some(icon));
}
