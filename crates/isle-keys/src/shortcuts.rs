//! The desktop's actions as the shortcut set knows them: which packet builds each, and how
//! each behaves over a game, while locked, held down and released.

#[derive(Debug, PartialEq, Eq)]
pub struct Shortcut {
    /// The `shortcuts` key that holds its chords.
    pub id: &'static str,
    /// The packet that builds it; `None` once built.
    pub packet: Option<&'static str>,
    /// Acts over a game in front (B30).
    pub escape: bool,
    /// Acts while the screen is locked.
    pub locked: bool,
    /// Runs again while held, at the keyboard's repeat.
    pub repeats: bool,
    /// Keeps its chord until the chord's modifiers are released, and is told then.
    pub holds: bool,
    /// On a dedicated media key, acts over a game, an inhibitor and any held modifiers (B121).
    pub media: bool,
}

#[rustfmt::skip]
pub const SHORTCUTS: &[Shortcut] = &[
    Shortcut { id: "close-window", packet: None, escape: false, locked: false, repeats: false, holds: false, media: false },
    Shortcut { id: "minimise", packet: None, escape: false, locked: false, repeats: false, holds: false, media: false },
    Shortcut { id: "minimise-app", packet: None, escape: false, locked: false, repeats: false, holds: false, media: false },
    Shortcut { id: "hide", packet: None, escape: false, locked: false, repeats: false, holds: false, media: false },
    Shortcut { id: "hide-others", packet: None, escape: false, locked: false, repeats: false, holds: false, media: false },
    Shortcut { id: "quit-app", packet: None, escape: true, locked: false, repeats: false, holds: false, media: false },
    Shortcut { id: "full-screen", packet: None, escape: false, locked: false, repeats: false, holds: false, media: false },
    Shortcut { id: "tile-left", packet: None, escape: false, locked: false, repeats: false, holds: false, media: false },
    Shortcut { id: "tile-right", packet: None, escape: false, locked: false, repeats: false, holds: false, media: false },
    Shortcut { id: "tile-centre", packet: None, escape: false, locked: false, repeats: false, holds: false, media: false },
    Shortcut { id: "fill", packet: None, escape: false, locked: false, repeats: false, holds: false, media: false },
    Shortcut { id: "restore", packet: None, escape: false, locked: false, repeats: false, holds: false, media: false },
    Shortcut { id: "tile-top-left", packet: None, escape: false, locked: false, repeats: false, holds: false, media: false },
    Shortcut { id: "tile-top-right", packet: None, escape: false, locked: false, repeats: false, holds: false, media: false },
    Shortcut { id: "tile-bottom-left", packet: None, escape: false, locked: false, repeats: false, holds: false, media: false },
    Shortcut { id: "tile-bottom-right", packet: None, escape: false, locked: false, repeats: false, holds: false, media: false },
    Shortcut { id: "tile-beside", packet: None, escape: false, locked: false, repeats: false, holds: false, media: false },
    Shortcut { id: "split-left", packet: None, escape: false, locked: false, repeats: false, holds: false, media: false },
    Shortcut { id: "split-right", packet: None, escape: false, locked: false, repeats: false, holds: false, media: false },
    Shortcut { id: "next-display", packet: None, escape: false, locked: false, repeats: false, holds: false, media: false },
    Shortcut { id: "previous-display", packet: None, escape: false, locked: false, repeats: false, holds: false, media: false },
    Shortcut { id: "zoom-menu", packet: None, escape: false, locked: false, repeats: false, holds: false, media: false },
    Shortcut { id: "window-menu", packet: Some("P6"), escape: false, locked: false, repeats: false, holds: false, media: false },
    Shortcut { id: "next-window", packet: None, escape: false, locked: false, repeats: false, holds: false, media: false },
    Shortcut { id: "previous-window", packet: None, escape: false, locked: false, repeats: false, holds: false, media: false },
    Shortcut { id: "pin", packet: Some("P20"), escape: false, locked: false, repeats: false, holds: false, media: false },
    Shortcut { id: "focus-left", packet: Some("P20"), escape: false, locked: false, repeats: false, holds: false, media: false },
    Shortcut { id: "focus-right", packet: Some("P20"), escape: false, locked: false, repeats: false, holds: false, media: false },
    Shortcut { id: "focus-up", packet: Some("P20"), escape: false, locked: false, repeats: false, holds: false, media: false },
    Shortcut { id: "focus-down", packet: Some("P20"), escape: false, locked: false, repeats: false, holds: false, media: false },
    Shortcut { id: "desktop-left", packet: None, escape: false, locked: false, repeats: false, holds: false, media: false },
    Shortcut { id: "desktop-right", packet: None, escape: false, locked: false, repeats: false, holds: false, media: false },
    Shortcut { id: "carry-left", packet: None, escape: false, locked: false, repeats: false, holds: false, media: false },
    Shortcut { id: "carry-right", packet: None, escape: false, locked: false, repeats: false, holds: false, media: false },
    Shortcut { id: "mission-control", packet: None, escape: true, locked: false, repeats: false, holds: false, media: false },
    Shortcut { id: "app-expose", packet: None, escape: false, locked: false, repeats: false, holds: false, media: false },
    Shortcut { id: "show-desktop", packet: None, escape: false, locked: false, repeats: false, holds: false, media: false },
    Shortcut { id: "switcher", packet: Some("P7"), escape: true, locked: false, repeats: false, holds: true, media: false },
    Shortcut { id: "switcher-back", packet: Some("P7"), escape: true, locked: false, repeats: false, holds: true, media: false },
    Shortcut { id: "spotlight", packet: None, escape: false, locked: false, repeats: false, holds: false, media: false },
    Shortcut { id: "apps", packet: None, escape: false, locked: false, repeats: false, holds: false, media: false },
    Shortcut { id: "emoji", packet: None, escape: false, locked: false, repeats: false, holds: false, media: false },
    Shortcut { id: "force-quit", packet: None, escape: true, locked: false, repeats: false, holds: false, media: false },
    Shortcut { id: "terminal", packet: None, escape: false, locked: false, repeats: false, holds: false, media: false },
    Shortcut { id: "settings", packet: None, escape: false, locked: false, repeats: false, holds: false, media: false },
    Shortcut { id: "monitor", packet: None, escape: false, locked: false, repeats: false, holds: false, media: false },
    Shortcut { id: "files", packet: None, escape: false, locked: false, repeats: false, holds: false, media: false },
    Shortcut { id: "menu-bar", packet: Some("P6"), escape: false, locked: false, repeats: false, holds: false, media: false },
    Shortcut { id: "help-search", packet: Some("P6"), escape: false, locked: false, repeats: false, holds: false, media: false },
    Shortcut { id: "control-centre", packet: Some("P6"), escape: false, locked: false, repeats: false, holds: false, media: false },
    Shortcut { id: "notification-centre", packet: None, escape: false, locked: false, repeats: false, holds: false, media: false },
    Shortcut { id: "dashboard", packet: Some("P17"), escape: false, locked: false, repeats: false, holds: false, media: false },
    Shortcut { id: "on-screen-keyboard", packet: Some("P20"), escape: false, locked: false, repeats: false, holds: false, media: false },
    Shortcut { id: "screenshot-screen", packet: Some("P11"), escape: true, locked: false, repeats: false, holds: false, media: false },
    Shortcut { id: "screenshot-pick", packet: Some("P11"), escape: true, locked: false, repeats: false, holds: false, media: false },
    Shortcut { id: "capture-toolbar", packet: Some("P11"), escape: true, locked: false, repeats: false, holds: false, media: false },
    Shortcut { id: "screenshot-screen-copy", packet: Some("P11"), escape: true, locked: false, repeats: false, holds: false, media: false },
    Shortcut { id: "screenshot-pick-copy", packet: Some("P11"), escape: true, locked: false, repeats: false, holds: false, media: false },
    Shortcut { id: "capture-toolbar-copy", packet: Some("P11"), escape: true, locked: false, repeats: false, holds: false, media: false },
    Shortcut { id: "colour-pick", packet: Some("P11"), escape: false, locked: false, repeats: false, holds: false, media: false },
    Shortcut { id: "stop-recording", packet: Some("P11"), escape: true, locked: false, repeats: false, holds: false, media: false },
    Shortcut { id: "lock", packet: None, escape: true, locked: false, repeats: false, holds: false, media: false },
    Shortcut { id: "log-out", packet: None, escape: false, locked: false, repeats: false, holds: false, media: false },
    Shortcut { id: "log-out-now", packet: None, escape: false, locked: false, repeats: false, holds: false, media: false },
    Shortcut { id: "session-chooser", packet: None, escape: false, locked: false, repeats: false, holds: false, media: false },
    Shortcut { id: "do-not-disturb", packet: None, escape: false, locked: false, repeats: false, holds: false, media: false },
    Shortcut { id: "game-mode", packet: None, escape: false, locked: false, repeats: false, holds: false, media: false },
    Shortcut { id: "redetect-displays", packet: None, escape: false, locked: false, repeats: false, holds: false, media: false },
    Shortcut { id: "next-layout", packet: None, escape: false, locked: true, repeats: false, holds: false, media: false },
    Shortcut { id: "take-keys-back", packet: None, escape: false, locked: false, repeats: false, holds: false, media: false },
    Shortcut { id: "zoom", packet: Some("P20"), escape: false, locked: false, repeats: false, holds: false, media: false },
    Shortcut { id: "zoom-in", packet: Some("P20"), escape: false, locked: false, repeats: false, holds: false, media: false },
    Shortcut { id: "zoom-out", packet: Some("P20"), escape: false, locked: false, repeats: false, holds: false, media: false },
    Shortcut { id: "volume-up", packet: None, escape: false, locked: true, repeats: true, holds: false, media: true },
    Shortcut { id: "volume-down", packet: None, escape: false, locked: true, repeats: true, holds: false, media: true },
    Shortcut { id: "mute", packet: None, escape: false, locked: true, repeats: false, holds: false, media: true },
    Shortcut { id: "mic-mute", packet: None, escape: false, locked: true, repeats: false, holds: false, media: true },
    Shortcut { id: "brightness-up", packet: None, escape: false, locked: true, repeats: true, holds: false, media: true },
    Shortcut { id: "brightness-down", packet: None, escape: false, locked: true, repeats: true, holds: false, media: true },
    Shortcut { id: "play-pause", packet: None, escape: false, locked: true, repeats: false, holds: false, media: true },
    Shortcut { id: "next-track", packet: None, escape: false, locked: true, repeats: false, holds: false, media: true },
    Shortcut { id: "previous-track", packet: None, escape: false, locked: true, repeats: false, holds: false, media: true },];

pub fn find(id: &str) -> Option<&'static Shortcut> {
    SHORTCUTS.iter().find(|s| s.id == id)
}
