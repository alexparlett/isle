//! The state domains.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::Domain;

/// The supervisor's record of recent compositor deaths, for its backoff and safe start.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Crashes {
    /// Unix seconds of each death soon after its start, newest last.
    pub quick_deaths: Vec<u64>,
}

impl Domain for Crashes {
    const NAME: &'static str = "crashes";
    const VERSION: u32 = 1;
}


/// What `isle setup` changed, by step, so `--undo` reverses only its own edits.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Setup {
    pub steps: BTreeMap<String, SetupStep>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SetupStep {
    /// Unix seconds.
    pub applied_at: u64,
    /// What the step needs to put things back, in its own terms.
    pub undo: BTreeMap<String, String>,
}

impl Domain for Setup {
    const NAME: &'static str = "setup";
    const VERSION: u32 = 1;
}

/// Each app's main window's box, by app and then by output identity, relative to the
/// origin of that output's work area.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Places {
    pub apps: BTreeMap<String, BTreeMap<String, Place>>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Place {
    /// The window's floating box, which a tile returns it to.
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    /// The zone it was tiled or filled in, by name, which it reopens in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zone: Option<String>,
    /// Unix seconds when it was recorded, so the latest of an app's places can stand in for
    /// an output that is absent.
    pub at: u64,
}

/// Where picture-in-picture windows open on each screen, by the output's identity.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pip {
    pub screens: BTreeMap<String, PipPlace>,
}

/// The corner last used and the size there, or a free place (`corner` is `free`), its top
/// left relative to the work area's.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PipPlace {
    /// `top-left`, `top-right`, `bottom-left`, `bottom-right` or `free`.
    pub corner: String,
    #[serde(default)]
    pub x: i32,
    #[serde(default)]
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl Domain for Pip {
    const NAME: &'static str = "pip";
    const VERSION: u32 = 1;
}

/// How many desktops each output's row has, by the output's identity.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Desktops {
    pub counts: BTreeMap<String, u32>,
    /// The places among each row's plain desktops, from 0, that Stage Manager arranges.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub stage: BTreeMap<String, Vec<u32>>,
}

impl Domain for Desktops {
    const NAME: &'static str = "desktops";
    const VERSION: u32 = 1;
}

impl Domain for Places {
    const NAME: &'static str = "places";
    const VERSION: u32 = 1;
}

/// Each screen's wallpaper as last shown, by the output's identity, so the next session's
/// first frame is the picture's mean colour and a folder carries on where it was.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Wallpapers {
    pub screens: BTreeMap<String, WallpaperScreen>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct WallpaperScreen {
    /// The `source` setting this was shown for.
    pub source: String,
    /// The picture shown: the source itself, or the folder's current one.
    pub file: Option<String>,
    /// The picture's mean colour, sRGB.
    pub mean: Option<[u8; 3]>,
    /// Unix seconds when a folder last moved on.
    pub changed_at: u64,
}

impl Domain for Wallpapers {
    const NAME: &'static str = "wallpapers";
    const VERSION: u32 = 1;
}

/// Spotlight's Run history, newest first.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Commands {
    pub run: Vec<String>,
}

impl Domain for Commands {
    const NAME: &'static str = "commands";
    const VERSION: u32 = 1;
}

/// How often each of Spotlight's results has been chosen, by the result's key
/// (`app:<desktop id>`, `action:<id>`, ...), for ranking.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Usage {
    pub uses: BTreeMap<String, Use>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Use {
    /// The count as it stood at `last`; it decays from there.
    pub weight: f64,
    /// Unix seconds of the latest choice.
    pub last: u64,
}

impl Domain for Usage {
    const NAME: &'static str = "usage";
    const VERSION: u32 = 1;
}

/// The capture toolbar's last mode, where it was dragged to and its last portion, by the
/// screen's identity, relative to that screen.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Capture {
    pub mode: String,
    pub toolbar: Option<Spot>,
    pub portion: Option<Portion>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Spot {
    pub output: String,
    pub x: i32,
    pub y: i32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Portion {
    pub output: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Domain for Capture {
    const NAME: &'static str = "capture";
    const VERSION: u32 = 1;
}

/// The widgets dashboard's memory (`p17-widgets.md` choices 8, 15, 22): each widget's last
/// data, the timers, and each source's last fetch.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Widgets {
    /// By instance, as `weather#1`.
    pub data: BTreeMap<String, WidgetData>,
    /// By instance, as `timer#1`.
    pub timers: BTreeMap<String, Timer>,
    /// By the source's address.
    pub sources: BTreeMap<String, SourceFetch>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct WidgetData {
    pub value: serde_json::Value,
    /// Unix seconds it arrived.
    pub at: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Timer {
    pub label: String,
    pub duration_ms: u64,
    /// Unix milliseconds it ends while running; none while paused or idle.
    pub ends_at: Option<u64>,
    /// What was left when it was paused; none while running or idle.
    pub left_ms: Option<u64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SourceFetch {
    /// Unix seconds of the last fetch that worked.
    pub fetched_at: Option<u64>,
    /// The commit its index was read from.
    pub commit: Option<String>,
    /// Why the last fetch failed, while it does.
    pub error: Option<String>,
}

impl Domain for Widgets {
    const NAME: &'static str = "widgets";
    const VERSION: u32 = 1;
}

/// The greeter's memory: who signed in last and into what, and its own starts
/// (`p14b-greeter.md` choices 4 and 15).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Greeter {
    /// The login name of the last user signed in.
    pub last_user: Option<String>,
    /// Each user's last session, by its entry's id.
    pub sessions: BTreeMap<String, String>,
    /// Unix seconds of each recent start that has not yet drawn a face.
    pub faceless_starts: Vec<u64>,
    /// The session last handed to greetd: Unix seconds and its name.
    pub started: Option<(u64, String)>,
}

impl Domain for Greeter {
    const NAME: &'static str = "greeter";
    const VERSION: u32 = 1;
}

/// What was open, for the next compositor start to bring back (`p20b-session.md` choice 3).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Restore {
    /// Apps with a desktop entry, back to front; one running with no window has none.
    pub apps: Vec<RestoreApp>,
    /// The app in front, by desktop id.
    pub front: Option<String>,
    /// The next sign-in restores nothing, and clears this.
    pub skip: bool,
    /// The session dialog's "Reopen windows when logging back in", as last left.
    pub reopen_windows: bool,
}

impl Default for Restore {
    fn default() -> Self {
        Self {
            apps: Vec::new(),
            front: None,
            skip: false,
            reopen_windows: true,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RestoreApp {
    /// The desktop id.
    pub id: String,
    /// Back to front.
    pub windows: Vec<RestoreWindow>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RestoreWindow {
    /// The output's identity.
    pub output: String,
    /// The desktop's index among the row's plain desktops, from 0.
    pub desktop: u32,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub minimised: bool,
}

impl Domain for Restore {
    const NAME: &'static str = "restore";
    const VERSION: u32 = 1;
}

/// The on-screen keyboard's offset from its place at the bottom centre of its screen.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Keyboard {
    pub x: i32,
    pub y: i32,
}

impl Domain for Keyboard {
    const NAME: &'static str = "keyboard";
    const VERSION: u32 = 1;
}

/// The entries AutoFill was told to use for an app, by app id; ids only, never a secret
/// or a title (`platform.md`, Passwords and AutoFill 9).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutoFill {
    #[serde(default)]
    pub used_for: BTreeMap<String, Vec<String>>,
}

impl Domain for AutoFill {
    const NAME: &'static str = "autofill";
    const VERSION: u32 = 1;
}
