//! The D-Bus interfaces of `io.github.alexparlett.Isle`, as proxies and the types they carry.

use serde::{Deserialize, Serialize};
use zbus::proxy;
use zvariant::Type;

pub const BUS_NAME: &str = "io.github.alexparlett.Isle";
pub const VERSION_PATH: &str = "/io/github/alexparlett/Isle/Version";
pub const SESSION_PATH: &str = "/io/github/alexparlett/Isle/Session";
pub const WINDOWS_PATH: &str = "/io/github/alexparlett/Isle/Windows";
pub const DISPLAYS_PATH: &str = "/io/github/alexparlett/Isle/Displays";
pub const TEST_PATH: &str = "/io/github/alexparlett/Isle/Test";
pub const SETTINGS_PATH: &str = "/io/github/alexparlett/Isle/Settings";
pub const SHELL_PATH: &str = "/io/github/alexparlett/Isle/Shell";
pub const DESKTOPS_PATH: &str = "/io/github/alexparlett/Isle/Desktops";
pub const KEYBOARD_PATH: &str = "/io/github/alexparlett/Isle/Keyboard";
pub const WALLPAPER_PATH: &str = "/io/github/alexparlett/Isle/Wallpaper";
pub const ISLAND_PATH: &str = "/io/github/alexparlett/Isle/Island";
pub const MENUS_PATH: &str = "/io/github/alexparlett/Isle/Menus";
pub const SERVICES_PATH: &str = "/io/github/alexparlett/Isle/Services";
pub const NOTIFICATIONS_PATH: &str = "/io/github/alexparlett/Isle/Notifications";
pub const FOCUS_PATH: &str = "/io/github/alexparlett/Isle/Focus";
pub const CAPTURE_PATH: &str = "/io/github/alexparlett/Isle/Capture";
pub const UPDATES_PATH: &str = "/io/github/alexparlett/Isle/Updates";

/// One key of `settings.kdl`, as the Settings interface introspects it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Type)]
pub struct SettingKey {
    pub key: String,
    pub kind: String,
    pub default: String,
    pub constraint: String,
    pub doc: String,
}

/// What one screen's wallpaper shows.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Type)]
pub struct WallpaperInfo {
    pub output: String,
    /// The `source` setting in force for the screen, for the appearance.
    pub source: String,
    /// The picture shown, or empty for the drawn backdrop or a colour.
    pub file: String,
    /// Why the source is not shown, or empty.
    pub problem: String,
}

/// Whether `settings.kdl` is in force, or the rejected hand edit that is not.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Type)]
pub struct SettingsStatus {
    pub ok: bool,
    pub file: String,
    pub line: u32,
    pub column: u32,
    pub message: String,
}

/// What an app needs to draw in Isle's look: the user's `tokens.kdl` in force, laid over
/// the shipped tokens it links, and the appearance settings with Auto already decided.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Type)]
pub struct ThemeInfo {
    /// The user's file as last read and in force; empty for the shipped tokens alone.
    pub tokens: String,
    /// `dark` or `light`.
    pub mode: String,
    pub accent: String,
    pub glass: f64,
    pub text_scale: f64,
    pub increase_contrast: bool,
    pub reduce_motion: bool,
    pub reduce_transparency: bool,
    /// Installed apps whose theme file Isle did not write, a file of the user's being there.
    pub skipped: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Type)]
pub struct WindowInfo {
    pub id: u64,
    pub app_id: String,
    /// The app the window belongs to, which groups it for hide, quit and the switcher.
    pub app: String,
    pub title: String,
    /// The output the window is on, or empty while it is on none.
    pub output: String,
    pub focused: bool,
    /// The window's box in the global space, in logical points.
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    /// `floating`, `tiled:<zone>`, `filled` or `fullscreen`.
    pub mode: String,
    pub minimised: bool,
    /// Its app is hidden.
    pub hidden: bool,
    /// The window it is a dialog of, or 0.
    pub parent: u64,
    /// It asked for focus without a fresh activation token.
    pub attention: bool,
    /// Its attention is urgent.
    pub urgent: bool,
    pub not_responding: bool,
    /// Its desktop's place in its output's row, from 1.
    pub desktop: u32,
    /// It is a game: its keys go raw and only the escape set acts over it.
    pub game: bool,
    /// Its client's process: the Wayland client's, or an X11 window's `_NET_WM_PID`; 0 if
    /// unknown.
    pub pid: i32,
}

/// Something holding idle or sleep off: a client's inhibitor, logind's, a game in front, a
/// sound playing, the screen shared, or Keep Awake.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Type)]
pub struct Hold {
    /// The client's process, or 0 where it is not known: a portal Inhibit names only its app.
    pub pid: i32,
    /// The app id where known, else the name the holder gave.
    pub app: String,
    /// What it holds off, as logind writes it: `idle` holds the display and every step after,
    /// `sleep` only sleep.
    pub what: String,
    pub why: String,
}

/// One desktop of an output's row.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Type)]
pub struct DesktopInfo {
    pub output: String,
    /// Its place in the row, from 1.
    pub index: u32,
    pub current: bool,
    /// `desktop`, or `full-screen` for a window's own.
    pub kind: String,
    /// The full-screen window's id, or 0.
    pub window: u64,
    pub windows: u32,
    /// Stage Manager is on for it.
    pub stage: bool,
    /// The current desktop of the output with focus.
    pub focus: bool,
}

/// An app with windows, or running in the background, as the switcher sees it; most
/// recently used first, background apps last.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Type)]
pub struct AppInfo {
    /// Its desktop id, or its windows' app id when no entry claims it.
    pub app: String,
    pub name: String,
    pub hidden: bool,
    /// Its toplevels, dialogs aside, on every desktop, minimised and hidden ones included.
    pub windows: u32,
    pub attention: bool,
    pub urgent: bool,
    pub not_responding: bool,
    /// Every window it has is minimised.
    pub minimised: bool,
    /// It has no window and a process still running.
    pub background: bool,
    /// LauncherEntry's count, or -1 for none.
    pub badge: i64,
    /// LauncherEntry's progress from 0 to 1, or -1 for none.
    pub progress: f64,
    /// Its icon's file, or empty.
    pub icon: String,
}

/// A keyboard as Isle reads it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Type)]
pub struct KeyboardInfo {
    /// The backend's id for it, which changes when it is plugged again.
    pub id: String,
    /// What its settings are kept under.
    pub name: String,
    /// `mac` or `pc`.
    pub profile: String,
    /// Whether the profile was guessed from the name rather than set.
    pub guessed: bool,
    /// Left Alt and left Super traded.
    pub swap: bool,
    /// Its layouts as XKB names them: `gb(mac)`.
    pub layouts: String,
    pub model: String,
    /// v1's xremap, whose virtual keyboard rewrites keys before Isle sees them.
    pub remapper: bool,
    /// Whether the seat has its keymap now.
    pub active: bool,
}

/// One action of the shortcut set.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Type)]
pub struct ShortcutInfo {
    pub id: String,
    pub label: String,
    pub chords: Vec<String>,
    /// The packet that builds the action; empty once built.
    pub packet: String,
}

/// The seat's keyboard state.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Type)]
pub struct KeyboardStatus {
    /// The active layout, by XKB's name for it.
    pub layout: String,
    pub caps_lock: bool,
    pub num_lock: bool,
    /// The app whose window holds the keys now; empty when none does.
    pub inhibited_by: String,
    /// The keys were taken back from the window with focus, until it is given them again.
    pub taken_back: bool,
}

/// A chord the recording grab took, or the keyboard it detected.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Type)]
pub struct RecordInfo {
    /// The chord in Mac words; empty when cleared or cancelled.
    pub chord: String,
    /// The shortcut that already holds the chord; empty when none does.
    pub holder: String,
    pub cancelled: bool,
    /// The keyboard a detect heard from, and whether it has the key left of Z.
    pub keyboard: String,
    pub iso: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Type)]
pub struct DisplayInfo {
    pub name: String,
    pub make: String,
    pub model: String,
    pub serial: String,
    pub width: i32,
    pub height: i32,
    /// Millihertz.
    pub refresh: i32,
    pub scale: f64,
    pub x: i32,
    pub y: i32,
    /// "none", "at-modeset" or "on-demand".
    pub vrr_capability: String,
    /// The `vrr` setting: "off", "fullscreen" or "always".
    pub vrr_setting: String,
    pub vrr_on: bool,
    /// Off by its setting: connected and not lit, its other fields its connector's.
    pub enabled: bool,
    /// The `transform` setting's word: "normal", "90" and so on.
    pub transform: String,
    /// Every mode the connector offers, its preferred one first.
    pub modes: Vec<DisplayMode>,
    pub width_mm: i32,
    pub height_mm: i32,
    /// The EDID's refresh range in hertz, zero where it gives none.
    pub min_hz: u32,
    pub max_hz: u32,
    /// 0 to 1, or below 0 when Isle cannot set it.
    pub brightness: f64,
    /// The EDID's peak in cd/m² when the screen and its connector take HDR10, else 0.
    pub hdr_peak: f64,
    /// Lit in HDR10.
    pub hdr: bool,
    /// The `sdr-white` setting, in cd/m².
    pub sdr_white: f64,
    /// 10 or 8 while in HDR10, else 0.
    pub bit_depth: u32,
}

/// A mode a display offers.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Type)]
pub struct DisplayMode {
    pub width: i32,
    pub height: i32,
    /// Millihertz.
    pub refresh: i32,
}

/// One presented frame of an output (`isle displays trace`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Type)]
pub struct FrameTrace {
    /// Counts up from the compositor's start, across resets.
    pub frame: u64,
    /// When it reached the screen, on the monotonic clock.
    pub time_us: u64,
    /// Since the frame before it.
    pub interval_us: u64,
    /// "composited", "window {id} {app}" for a window's buffer scanned out, or "surface".
    pub primary: String,
    /// "plane", "drawn" or "none".
    pub cursor: String,
    pub overlays: u32,
    /// The flip did not wait for vblank.
    pub asynchronous: bool,
    /// Isle asked for that; a frame that asked and did not get it was composited, changed
    /// more than the primary plane, or the driver refused.
    pub asked_async: bool,
    pub vrr: bool,
    /// The time is the display's own.
    pub hardware: bool,
}

/// An output's frames since the trace was last reset.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Type)]
pub struct PlaneTrace {
    pub output: String,
    pub frames: u64,
    /// Frames whose primary plane carried a client's buffer.
    pub scanned_out: u64,
    pub async_flips: u64,
    /// The last kept frames after the one asked from.
    pub recent: Vec<FrameTrace>,
}

/// One instance of a shell surface.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Type)]
pub struct SurfaceInfo {
    pub name: String,
    pub output: String,
    pub open: bool,
    /// The surface's box relative to its output, in logical points.
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    /// Panics in the last minute.
    pub panics: u32,
    /// Off after too many panics, until restarted.
    pub disabled: bool,
    /// Updates run because the surface's waker fired.
    pub wakes: u64,
    /// Times its tree was drawn into its texture.
    pub draws: u64,
    /// Times its glass was blurred, over all its shapes.
    pub glass_runs: u64,
    /// The furthest its glass tint has moved toward tinted to hold the floor, 0 to 1.
    pub glass_floor: f64,
    /// Draw times while measuring, in microseconds: p50, p95, the longest.
    pub draw_p50: u64,
    pub draw_p95: u64,
    pub draw_max: u64,
    /// Glass passes that blurred while measuring, in microseconds: p50, p95, the longest.
    pub glass_p50: u64,
    pub glass_p95: u64,
    pub glass_max: u64,
}

pub mod version {
    use super::*;

    #[proxy(
        interface = "io.github.alexparlett.Isle.Version1",
        default_service = "io.github.alexparlett.Isle",
        default_path = "/io/github/alexparlett/Isle/Version"
    )]
    pub trait Version {
        #[zbus(property)]
        fn version(&self) -> zbus::Result<String>;
        #[zbus(property)]
        fn commit(&self) -> zbus::Result<String>;
        /// Seconds since the Unix epoch.
        #[zbus(property)]
        fn built(&self) -> zbus::Result<u64>;
        #[zbus(property)]
        fn features(&self) -> zbus::Result<Vec<String>>;
        /// The compositor's process id, which changes when the supervisor restarts it.
        #[zbus(property)]
        fn pid(&self) -> zbus::Result<u32>;
    }
}

pub mod settings {
    use super::*;

    #[proxy(
        interface = "io.github.alexparlett.Isle.Settings1",
        default_service = "io.github.alexparlett.Isle",
        default_path = "/io/github/alexparlett/Isle/Settings"
    )]
    pub trait Settings {
        fn get(&self, key: &str) -> zbus::Result<zvariant::OwnedValue>;
        /// Validates, writes and applies; returns the keys that changed. Refused while a
        /// rejected hand edit stands.
        fn set(&self, key: &str, value: &zvariant::Value<'_>) -> zbus::Result<Vec<String>>;
        /// Takes a key, a section or an entry back to its defaults.
        fn reset(&self, key: &str) -> zbus::Result<Vec<String>>;
        /// Deletes a keyed entry such as `focus-mode[Reading]`.
        fn remove(&self, entry: &str) -> zbus::Result<Vec<String>>;
        /// Every key's value in force, defaults included; an unset optional key is absent.
        fn values(&self) -> zbus::Result<std::collections::HashMap<String, zvariant::OwnedValue>>;
        fn schema(&self) -> zbus::Result<Vec<SettingKey>>;
        fn status(&self) -> zbus::Result<SettingsStatus>;
        /// Reads settings.kdl and puts it in force, after a safe start.
        fn use_mine(&self) -> zbus::Result<Vec<String>>;
        #[zbus(signal)]
        fn changed(&self, keys: Vec<String>) -> zbus::Result<()>;
        #[zbus(signal)]
        fn status_changed(&self) -> zbus::Result<()>;
    }
}

pub mod session {
    use super::*;

    #[proxy(
        interface = "io.github.alexparlett.Isle.Session1",
        default_service = "io.github.alexparlett.Isle",
        default_path = "/io/github/alexparlett/Isle/Session"
    )]
    pub trait Session {
        /// Ends the session as a clean exit.
        fn quit(&self) -> zbus::Result<()>;
        /// Locks the session.
        fn lock(&self) -> zbus::Result<()>;
        /// Idle as JSON.
        fn idle(&self) -> zbus::Result<String>;
        /// Every hold on idle and sleep.
        fn holds(&self) -> zbus::Result<Vec<Hold>>;
        /// A hold for the caller until `release` or it leaves the bus; `display` holds the
        /// display as well as the computer.
        fn hold(&self, app: &str, why: &str, display: bool) -> zbus::Result<u32>;
        fn release(&self, cookie: u32) -> zbus::Result<()>;
        #[zbus(property)]
        fn locked(&self) -> zbus::Result<bool>;
        #[zbus(signal)]
        fn lock_changed(&self) -> zbus::Result<()>;
        #[zbus(signal)]
        fn holds_changed(&self) -> zbus::Result<()>;
    }
}

pub mod windows {
    use super::*;

    #[proxy(
        interface = "io.github.alexparlett.Isle.Windows1",
        default_service = "io.github.alexparlett.Isle",
        default_path = "/io/github/alexparlett/Isle/Windows"
    )]
    pub trait Windows {
        fn list(&self) -> zbus::Result<Vec<WindowInfo>>;
        /// False when no window has that id.
        fn focus(&self, id: u64) -> zbus::Result<bool>;
        /// Asks the window to close; false when no window has that id.
        fn close(&self, id: u64) -> zbus::Result<bool>;
        fn minimise(&self, id: u64) -> zbus::Result<bool>;
        fn unminimise(&self, id: u64) -> zbus::Result<bool>;
        /// Apps with windows, most recently used first.
        fn apps(&self) -> zbus::Result<Vec<AppInfo>>;
        /// Shows an app's windows and focuses its most recent; false when it has none.
        fn activate_app(&self, app: &str) -> zbus::Result<bool>;
        /// Closes every window of an app, then signals its processes; false when it has none.
        fn quit_app(&self, app: &str) -> zbus::Result<bool>;
        fn stop_app(&self, app: &str) -> zbus::Result<bool>;
        /// Starts an app by desktop id, or one of its entry's actions; false when it has
        /// nothing to run.
        fn launch(&self, app: &str, action: &str, uris: &[&str]) -> zbus::Result<bool>;
        /// Opens a link or file in the app that handles it.
        fn open(&self, target: &str) -> zbus::Result<bool>;
        /// Hides or shows every window of an app; false when it has none.
        fn set_app_hidden(&self, app: &str, hidden: bool) -> zbus::Result<bool>;
        /// Tiles a window to a zone by name (`left-half`, `fill`, ...); false when the window
        /// or the zone is unknown, or the zone has no room.
        fn tile(&self, id: u64, zone: &str) -> zbus::Result<bool>;
        /// Returns a tiled or filled window to its box before; false when it was neither.
        fn restore(&self, id: u64) -> zbus::Result<bool>;
        /// Moves and sizes a window, in the global space's logical points.
        fn set_box(&self, id: u64, x: i32, y: i32, width: i32, height: i32) -> zbus::Result<bool>;
        #[zbus(signal)]
        fn changed(&self) -> zbus::Result<()>;
    }
}

pub mod shell {
    use super::*;

    #[proxy(
        interface = "io.github.alexparlett.Isle.Shell1",
        default_service = "io.github.alexparlett.Isle",
        default_path = "/io/github/alexparlett/Isle/Shell"
    )]
    pub trait Shell {
        fn list(&self) -> zbus::Result<Vec<SurfaceInfo>>;
        /// Spotlight opened as `how` says (`open`, `apps`, `emoji`) or closed (`close`);
        /// whether it is open after.
        fn spotlight(&self, how: &str) -> zbus::Result<bool>;
        /// The widgets dashboard opened (`open`), opened in edit mode (`edit`) or closed
        /// (`close`); whether it is open after.
        fn widgets(&self, how: &str) -> zbus::Result<bool>;
        /// Spotlight's rows for a query in a scope, as JSON.
        fn search(&self, query: &str, scope: &str) -> zbus::Result<String>;
        /// False when no surface has that name.
        fn open(&self, name: &str) -> zbus::Result<bool>;
        fn close(&self, name: &str) -> zbus::Result<bool>;
        /// Bytes in Skia's resource cache and its limit; zero before any surface has drawn.
        fn cache(&self) -> zbus::Result<(u64, u64)>;
        /// Whether the user's tokens.kdl is in force, or where it went wrong.
        fn tokens_status(&self) -> zbus::Result<SettingsStatus>;
        /// The tokens and appearance in force, for an app's own drawing.
        fn theme(&self) -> zbus::Result<ThemeInfo>;
        /// System Settings at a pane and row; empty for where it was last.
        fn open_settings(&self, pane: &str, row: &str) -> zbus::Result<bool>;
        /// The theme or the tokens' status changed.
        #[zbus(signal)]
        fn theme_changed(&self) -> zbus::Result<()>;
        /// Posts the island's line for a copy an app made: `password`, or empty for any other.
        fn copied(&self, kind: &str) -> zbus::Result<()>;
        /// Turns a surface that panicked too often back on, closed.
        fn restart(&self, name: &str) -> zbus::Result<bool>;
        /// The surface's accessibility tree as JSON: each node's id, role, label, value,
        /// children and focus.
        fn tree(&self, name: &str) -> zbus::Result<String>;
    }
}

pub mod desktops {
    use super::*;

    /// An empty output name means the output with focus.
    #[proxy(
        interface = "io.github.alexparlett.Isle.Desktops1",
        default_service = "io.github.alexparlett.Isle",
        default_path = "/io/github/alexparlett/Isle/Desktops"
    )]
    pub trait Desktops {
        fn list(&self) -> zbus::Result<Vec<DesktopInfo>>;
        /// Shows a desktop, by its place from 1; false when there is none.
        fn switch(&self, output: &str, index: u32) -> zbus::Result<bool>;
        /// Adds a desktop at the end of the row; its place, or 0 at the limit.
        fn add(&self, output: &str) -> zbus::Result<u32>;
        /// Removes a desktop, its windows joining the one before; false for the last one or
        /// a full-screen one.
        fn remove(&self, output: &str, index: u32) -> zbus::Result<bool>;
        /// Moves a window to a desktop of its output, by place, and shows it there.
        fn move_window(&self, id: u64, index: u32) -> zbus::Result<bool>;
        /// Puts a window into full screen on a desktop of its own, or back.
        fn set_full_screen(&self, id: u64, on: bool) -> zbus::Result<bool>;
        /// Opens Mission Control, or closes it.
        fn mission_control(&self) -> zbus::Result<()>;
        /// App Exposé of an app, or of the front app when empty.
        fn app_expose(&self, app: &str) -> zbus::Result<()>;
        /// Shows the desktop of an output, or puts its windows back.
        fn show_desktop(&self, output: &str) -> zbus::Result<bool>;
        /// Moves a desktop along its row, by places from 1.
        fn reorder(&self, output: &str, from: u32, to: u32) -> zbus::Result<bool>;
        /// Stage Manager on or off for a desktop, by its place from 1.
        fn set_stage(&self, output: &str, index: u32, on: bool) -> zbus::Result<bool>;
        /// Starts Split View with a window on the left or right of its screen.
        fn split(&self, id: u64, left: bool) -> zbus::Result<bool>;
        /// An app's new windows open on every desktop (`all`), a desktop by its number, or
        /// anywhere (empty).
        fn assign(&self, app: &str, to: &str) -> zbus::Result<()>;
        #[zbus(signal)]
        fn changed(&self) -> zbus::Result<()>;
    }
}

pub mod keyboard {
    use super::*;

    #[proxy(
        interface = "io.github.alexparlett.Isle.Keyboard1",
        default_service = "io.github.alexparlett.Isle",
        default_path = "/io/github/alexparlett/Isle/Keyboard"
    )]
    pub trait Keyboard {
        fn list(&self) -> zbus::Result<Vec<KeyboardInfo>>;
        /// Each physical pointing device by the name its settings are kept under.
        fn pointers(&self) -> zbus::Result<Vec<String>>;
        fn status(&self) -> zbus::Result<KeyboardStatus>;
        /// Sets a keyboard's profile by its name: `mac`, `pc` or `auto`; writes the settings.
        fn set_profile(&self, name: &str, profile: &str) -> zbus::Result<()>;
        /// Every action of the shortcut set with its chords.
        fn shortcuts(&self) -> zbus::Result<Vec<ShortcutInfo>>;
        /// Whether the user's translation.kdl is in force, and where it is wrong if not.
        fn tables_status(&self) -> zbus::Result<SettingsStatus>;
        /// The Mac chord that sends an app `chord`, for a menu item it declares by it; empty
        /// when none does.
        fn mac_chord(&self, app: &str, chord: &str) -> zbus::Result<String>;
        /// Suspends desktop chords and translation and returns the next chord; Escape
        /// cancels, Delete clears, focus moving ends it. Gives up after a minute.
        fn record(&self) -> zbus::Result<RecordInfo>;
        /// Returns the keyboard the next key comes from.
        fn detect(&self) -> zbus::Result<RecordInfo>;
        /// Types text into a window, focusing it, untranslated; false when it is gone.
        fn type_text(&self, window: u64, text: &str) -> zbus::Result<bool>;
        /// Sends a window a Mac chord as its own (Cmd+V is a terminal's Ctrl+Shift+V).
        fn send_chord(&self, window: u64, chord: &str) -> zbus::Result<bool>;
        /// Takes the keys back from the window holding them, or gives them back.
        fn take_keys_back(&self) -> zbus::Result<()>;
        #[zbus(signal)]
        fn changed(&self) -> zbus::Result<()>;
    }
}

pub mod displays {
    use super::*;

    #[proxy(
        interface = "io.github.alexparlett.Isle.Displays1",
        default_service = "io.github.alexparlett.Isle",
        default_path = "/io/github/alexparlett/Isle/Displays"
    )]
    pub trait Displays {
        fn list(&self) -> zbus::Result<Vec<DisplayInfo>>;
        /// Display changes in force until Keep, as JSON by make, model and serial, each an
        /// object of `output` keys (`mode`, `hdr`, `sdr-white`, …; null for the default); the id.
        fn configure(&self, changes: &str) -> zbus::Result<u64>;
        /// Writes change `id` into settings.kdl.
        fn keep(&self, id: u64) -> zbus::Result<bool>;
        /// Puts back what change `id` replaced.
        fn revert(&self, id: u64) -> zbus::Result<bool>;
        /// A display's brightness, 0 to 1, by its connector's name.
        fn set_brightness(&self, name: &str, level: f64) -> zbus::Result<bool>;
        /// Releases every output and probes the connectors again, as one step.
        fn redetect(&self) -> zbus::Result<()>;
        /// Shows each screen's name on it for a few seconds.
        fn identify(&self) -> zbus::Result<()>;
        /// Turns every screen off now.
        fn sleep(&self) -> zbus::Result<()>;
        /// The output's frames after `since`, with what its planes carried.
        fn trace(&self, output: &str, since: u64) -> zbus::Result<PlaneTrace>;
        /// Clears the output's trace counters.
        fn reset_trace(&self, output: &str) -> zbus::Result<()>;
        /// What the compositor has spent since it started, as JSON.
        fn perf(&self) -> zbus::Result<String>;
        /// Night light's state, as JSON.
        fn night_light(&self) -> zbus::Result<String>;
        /// Turns night light the other way until its schedule's next change; its state after.
        fn toggle_night_light(&self) -> zbus::Result<String>;
        #[zbus(signal)]
        fn changed(&self) -> zbus::Result<()>;
    }
}

pub mod test {
    use super::*;

    /// Served only by builds with the `test-hooks` feature, never by a package.
    #[proxy(
        interface = "io.github.alexparlett.Isle.Test1",
        default_service = "io.github.alexparlett.Isle",
        default_path = "/io/github/alexparlett/Isle/Test"
    )]
    pub trait Test {
        /// Posts to the island as a service would, from JSON.
        fn island(&self, json: &str) -> zbus::Result<()>;
        /// Acts on Control Centre as its controls would.
        fn panel(&self, json: &str) -> zbus::Result<()>;
        /// The banner stack as JSON.
        fn banners(&self) -> zbus::Result<String>;
        /// Ends the lock with no password.
        fn unlock(&self) -> zbus::Result<()>;
        /// The face's greeter actions: `choose-user`, `session-menu`, `choose-session`.
        fn greeter_act(&self, action: &str, index: u32) -> zbus::Result<()>;
        /// Makes the lock's face panic once.
        fn panic_lock(&self) -> zbus::Result<()>;
        /// Queues a prompt from JSON; its id.
        fn prompt_ask(&self, json: &str) -> zbus::Result<u64>;
        /// The prompt queue as JSON.
        fn prompts(&self) -> zbus::Result<String>;
        /// The session dialog and the session's end as JSON.
        fn session(&self) -> zbus::Result<String>;
        fn session_act(&self, action: &str) -> zbus::Result<()>;
        /// The clipboard's text when Isle offers it.
        fn clipboard(&self) -> zbus::Result<String>;
        /// Spotlight's model as JSON.
        fn spotlight(&self) -> zbus::Result<String>;
        fn spotlight_act(&self, action: &str) -> zbus::Result<()>;
        /// The dashboard's model as JSON.
        fn dashboard(&self) -> zbus::Result<String>;
        fn dashboard_act(&self, action: &str) -> zbus::Result<()>;
        /// Starts a library game by its key (`steam:570`) as Spotlight does.
        fn launch_game(&self, key: &str) -> zbus::Result<bool>;
        /// Runs a command line as Spotlight's Run does.
        fn run(&self, command: &str) -> zbus::Result<bool>;
        fn force_quit(&self) -> zbus::Result<String>;
        fn force_quit_act(&self, action: &str) -> zbus::Result<()>;
        fn prompt_wrong(&self, id: u64, message: &str) -> zbus::Result<()>;
        fn prompt_done(&self, id: u64) -> zbus::Result<()>;
        /// The island's Show or Cancel on a waiting prompt.
        fn prompt_activity(&self, action: &str) -> zbus::Result<()>;
        /// Moves idle's clock on.
        fn idle_advance(&self, millis: u64) -> zbus::Result<()>;
        /// How many client dmabufs the renderer holds as textures.
        fn held_dmabufs(&self) -> zbus::Result<u32>;
        /// Fires idle's sleep step now, if its timer runs.
        fn sleep_now(&self) -> zbus::Result<bool>;
        /// The lock as JSON.
        fn lock_status(&self) -> zbus::Result<String>;
        /// Starts the Login Items at once; their ids.
        fn login_items(&self) -> zbus::Result<Vec<String>>;
        /// Decides the start's Login Items and restore at once; the apps restored.
        fn restore_now(&self) -> zbus::Result<Vec<String>>;
        /// Session restore as JSON.
        fn restore_status(&self) -> zbus::Result<String>;
        /// What an output's last frame was made of, front to back.
        fn frame_kinds(&self, output: &str) -> zbus::Result<Vec<String>>;
        /// Acts on the banners as their controls would.
        fn banner(&self, json: &str) -> zbus::Result<()>;
        /// Gives an output a backlight named `test`, set through logind.
        fn fake_screen(&self, connector: &str, current: u32, max: u32) -> zbus::Result<()>;

        /// Drops the tray's watcher as a crash would.
        fn tray_kill(&self) -> zbus::Result<()>;
        /// Holds the main loop for `millis`, from its next dispatch.
        fn stall(&self, millis: u32) -> zbus::Result<()>;
        /// A key by its evdev code, from a test keyboard with the Mac profile.
        fn key(&self, code: u32, pressed: bool) -> zbus::Result<()>;
        /// Adds a pointing device by the name its settings are kept under, as if plugged in.
        fn add_pointer(&self, name: &str) -> zbus::Result<()>;
        /// Stands in for the Keychron receivers: the peripherals as JSON, as they would report.
        fn keychron(&self, peripherals: &str) -> zbus::Result<()>;
        /// Adds a keyboard by name, as if plugged in; its id for `key_on`.
        fn add_keyboard(&self, name: &str) -> zbus::Result<String>;
        fn remove_keyboard(&self, id: &str) -> zbus::Result<()>;
        /// A key from a keyboard `add_keyboard` made.
        fn key_on(&self, id: &str, code: u32, pressed: bool) -> zbus::Result<()>;
        /// The on-screen keyboards as JSON: where each key is in the global space and what
        /// the panel shows.
        fn osk(&self) -> zbus::Result<String>;
        fn autofill(&self) -> zbus::Result<String>;
        /// The lock's keyboard button pressed: its keyboard shown or hidden.
        fn lock_osk(&self, on: bool) -> zbus::Result<()>;
        /// Held chords told of their release so far.
        fn held_releases(&self) -> zbus::Result<u32>;
        /// The switcher while held, as JSON, or `null`.
        fn switcher(&self) -> zbus::Result<String>;
        /// Each update of the switcher's previews in microseconds, while measuring.
        fn switcher_updates(&self) -> zbus::Result<Vec<u64>>;
        /// Times the switcher's panel has been drawn.
        fn switcher_draws(&self) -> zbus::Result<u32>;
        /// Moves the pointer to a point in the global space.
        fn pointer_to(&self, x: f64, y: f64) -> zbus::Result<()>;
        /// A key, returning when the compositor took it on the monotonic clock, in ns.
        fn key_timed(&self, code: u32, pressed: bool) -> zbus::Result<u64>;
        /// Moves the pointer by a relative amount, as a mouse does, held to the outputs.
        fn pointer_by(&self, dx: f64, dy: f64) -> zbus::Result<()>;
        /// A button by its evdev code: 272 is the left button.
        fn button(&self, button: u32, pressed: bool) -> zbus::Result<()>;
        /// Scrolls as a mouse wheel does, in steps of 120 per notch; positive is down.
        fn axis(&self, v120_x: i32, v120_y: i32) -> zbus::Result<()>;
        /// Starts or stops the full-output probe's tile fades.
        fn animate_probe_full(&self, on: bool) -> zbus::Result<()>;
        /// Times every surface draw, waiting for the GPU after each.
        fn measure(&self, on: bool) -> zbus::Result<()>;
        /// Turns shell transitions off or on.
        fn transitions(&self, on: bool) -> zbus::Result<()>;
        /// Turns window motion off or on, apart from the shell's transitions.
        fn window_motion(&self, on: bool) -> zbus::Result<()>;
        /// Mission Control's model as JSON, or `null` while it is closed.
        fn mission(&self) -> zbus::Result<String>;
        /// What is moving now, as JSON: `moving` and `morphing` window ids, `leaving` count.
        fn motions(&self) -> zbus::Result<String>;
        /// The X display once Xwayland's window manager runs, else -1.
        fn x_display(&self) -> zbus::Result<i32>;
        /// Bytes the allocator has handed out and not had back, from glibc's `mallinfo2`.
        fn malloc_in_use(&self) -> zbus::Result<u64>;
        /// The counts inside a surface's tree, for finding what grows.
        fn surface_debug(&self, name: &str) -> zbus::Result<String>;
        /// Makes the probe panic when it next renders, handles a key, or draws: `render`,
        /// `event` or `draw`.
        fn panic_probe(&self, fault: &str) -> zbus::Result<()>;
        /// The probe surface's model: the field's text, the presses counted, whether it
        /// animates.
        fn probe(&self) -> zbus::Result<(String, u32, bool)>;
        /// Adds a virtual display; headless only.
        #[allow(clippy::too_many_arguments)]
        fn add_output(
            &self,
            name: &str,
            make: &str,
            model: &str,
            serial: &str,
            width: i32,
            height: i32,
        ) -> zbus::Result<()>;
        fn remove_output(&self, name: &str) -> zbus::Result<bool>;
        /// Makes a virtual display a pretend HDR screen.
        fn make_hdr(&self, name: &str, peak: f64, sdr_white: f64) -> zbus::Result<()>;
        /// Makes a virtual display one that takes HDR10, lit in HDR by its `hdr` setting.
        fn make_hdr_capable(&self, name: &str, peak: f64) -> zbus::Result<()>;
        /// A pretend HDR screen's 10-bit code values at a pixel.
        fn screen_code(&self, name: &str, x: i32, y: i32) -> zbus::Result<(u32, u32, u32)>;
        /// Frames presented on an output since it was added.
        fn frames(&self, output: &str) -> zbus::Result<u64>;
        /// Draws an output and writes it to `path` as a PNG.
        fn screenshot(&self, output: &str, path: &str) -> zbus::Result<()>;

        /// Starts a stream by a JSON spec and returns its id.
        fn cast_start(&self, spec: &str) -> zbus::Result<u64>;

        /// Starts a recording of a source given as `cast_start` takes it.
        fn record(&self, spec: &str) -> zbus::Result<()>;

        /// The recording as JSON, or `null`.
        fn recording(&self) -> zbus::Result<String>;

        /// Stops the recording as its Stop does.
        fn stop_recording(&self) -> zbus::Result<bool>;

        /// Screen shares as JSON: the picker and the sessions.
        fn share(&self) -> zbus::Result<String>;

        /// Each stream frame's render time on the loop in microseconds since measuring began.
        fn cast_times(&self) -> zbus::Result<Vec<u64>>;

        /// The capture protocols' sessions as JSON.
        fn copies(&self) -> zbus::Result<String>;

        /// The streams as JSON.
        fn casts(&self) -> zbus::Result<String>;

        /// Ends a stream from Isle's side.
        fn cast_stop(&self, id: u64) -> zbus::Result<()>;

        /// The capture toolbar as JSON.
        fn toolbar(&self) -> zbus::Result<String>;

        /// The thumbnail after a shot as JSON, or `null`.
        fn thumbnail(&self) -> zbus::Result<String>;

        /// Acts as an item of the thumbnail's menu would.
        fn thumbnail_act(&self, item: &str) -> zbus::Result<()>;

        /// Shift+Cmd+4's pick as JSON, or `null`.
        fn pick(&self) -> zbus::Result<String>;

        /// Takes a still by a JSON spec and returns the files written.
        fn capture(&self, spec: &str) -> zbus::Result<Vec<String>>;
        /// Panics in the worker's D-Bus service.
        fn panic_service(&self) -> zbus::Result<()>;
        /// Panics on the main loop.
        fn panic_core(&self) -> zbus::Result<()>;
    }
}

pub mod wallpaper {
    use super::*;

    #[proxy(
        interface = "io.github.alexparlett.Isle.Wallpaper1",
        default_service = "io.github.alexparlett.Isle",
        default_path = "/io/github/alexparlett/Isle/Wallpaper"
    )]
    pub trait Wallpaper {
        /// Every screen's wallpaper; a source that cannot be shown names its problem.
        fn status(&self) -> zbus::Result<Vec<WallpaperInfo>>;
    }
}

pub mod island {
    use super::*;

    #[proxy(
        interface = "io.github.alexparlett.Isle.Island1",
        default_service = "io.github.alexparlett.Isle",
        default_path = "/io/github/alexparlett/Isle/Island"
    )]
    pub trait Island {
        /// Each output's island as JSON: what it shows and its shape's size.
        fn status(&self) -> zbus::Result<String>;
        /// Control Centre's modules: id, name, glyph, group, sizes and Settings pane.
        fn modules(&self) -> zbus::Result<Vec<(String, String, String, String, Vec<String>, String)>>;
        /// Opens Control Centre in edit mode.
        fn edit_controls(&self) -> zbus::Result<()>;
    }
}

pub mod menus {
    use super::*;

    #[proxy(
        interface = "io.github.alexparlett.Isle.Menus1",
        default_service = "io.github.alexparlett.Isle",
        default_path = "/io/github/alexparlett/Isle/Menus"
    )]
    pub trait Menus {
        /// The front app's menu bar as JSON: titles, items, hints and marks.
        fn bar(&self) -> zbus::Result<String>;
        /// Chooses the item at a path of labels, a title first; false when there is none.
        fn activate(&self, path: &[&str]) -> zbus::Result<bool>;
        /// Reveals the menu bar with a title's menu open.
        fn reveal(&self, title: &str) -> zbus::Result<bool>;
        /// A window's own menus as JSON, and where they came from.
        fn show(&self, id: u64) -> zbus::Result<String>;
        /// The front app's menu items whose labels hold `query`, with their paths, as JSON.
        fn search(&self, query: &str) -> zbus::Result<String>;
    }
}

pub mod services {
    use super::*;

    #[proxy(
        interface = "io.github.alexparlett.Isle.Services1",
        default_service = "io.github.alexparlett.Isle",
        default_path = "/io/github/alexparlett/Isle/Services"
    )]
    pub trait Services {
        /// Each system service as JSON: whether its daemon answers, and its state.
        fn status(&self) -> zbus::Result<String>;
    }
}

pub mod notifications {
    use super::*;

    #[proxy(
        interface = "io.github.alexparlett.Isle.Notifications1",
        default_service = "io.github.alexparlett.Isle",
        default_path = "/io/github/alexparlett/Isle/Notifications"
    )]
    pub trait Notifications {
        /// Every notification Isle holds, live and recorded, as JSON.
        fn list(&self) -> zbus::Result<String>;
        /// Closes one, as its close control does; false when there is none.
        fn close(&self, id: u32) -> zbus::Result<bool>;
        /// Runs one's action, `default` being its click.
        fn invoke(&self, id: u32, key: &str) -> zbus::Result<bool>;
        fn reply(&self, id: u32, text: &str) -> zbus::Result<bool>;
        fn clear(&self) -> zbus::Result<()>;
        /// Every app that has posted: the key its rules are filed under, and its name.
        fn apps(&self) -> zbus::Result<Vec<(String, String)>>;
        #[zbus(signal)]
        fn changed(&self) -> zbus::Result<()>;
    }
}

pub mod capture {
    use super::*;

    #[proxy(
        interface = "io.github.alexparlett.Isle.Capture1",
        default_service = "io.github.alexparlett.Isle",
        default_path = "/io/github/alexparlett/Isle/Capture"
    )]
    pub trait Capture {
        /// Does what the chords do: `screen`, `pick`, `toolbar` or `colour`; with `copy`, to
        /// the clipboard. Never returns pixels.
        fn shoot(&self, what: &str, copy: bool) -> zbus::Result<()>;
        /// `start` records the main screen; `stop` stops the recording. Whether one runs after.
        fn record(&self, action: &str) -> zbus::Result<bool>;
        /// The streams, the shares, the recording and whether Isle is the portal backend, as JSON.
        fn status(&self) -> zbus::Result<String>;
        /// Ends a stream from Isle's side; false when there is none.
        fn stop_stream(&self, id: u64) -> zbus::Result<bool>;
    }
}

pub mod updates {
    use super::*;

    #[proxy(
        interface = "io.github.alexparlett.Isle.Updates1",
        default_service = "io.github.alexparlett.Isle",
        default_path = "/io/github/alexparlett/Isle/Updates"
    )]
    pub trait Updates {
        /// What is waiting, the run's progress and the restart owed, as JSON.
        fn status(&self) -> zbus::Result<String>;
        /// Looks for updates now and returns once the check is done.
        fn check(&self) -> zbus::Result<()>;
        /// Starts a run of `part` ("system", "isle", or "" for everything waiting); returns why
        /// not, or nothing once it has started.
        fn install(&self, part: &str) -> zbus::Result<String>;
        /// Stops the run; returns why not, or nothing once asked.
        fn stop(&self) -> zbus::Result<String>;
        /// The session dialog's restart, to finish an update.
        fn restart(&self) -> zbus::Result<()>;
        #[zbus(signal)]
        fn changed(&self) -> zbus::Result<()>;
    }
}

pub mod focus {
    use super::*;

    #[proxy(
        interface = "io.github.alexparlett.Isle.Focus1",
        default_service = "io.github.alexparlett.Isle",
        default_path = "/io/github/alexparlett/Isle/Focus"
    )]
    pub trait Focus {
        /// The Focus in force, why, and the modes, as JSON.
        fn status(&self) -> zbus::Result<String>;
        /// Turns a mode on by hand for `minutes`, or until turned off with 0.
        fn set(&self, mode: &str, minutes: u32) -> zbus::Result<()>;
        /// Turns the Focus in force off.
        fn off(&self) -> zbus::Result<()>;
        #[zbus(signal)]
        fn changed(&self) -> zbus::Result<()>;
    }
}
