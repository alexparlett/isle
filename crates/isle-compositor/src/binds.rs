//! The shortcut set: each action's chords from `shortcuts` in `settings.kdl`, matched against
//! the physical keys, and the actions they run.

use std::collections::HashMap;

use isle_keys::{
    chord::{Chord, Mods},
    shortcuts::Shortcut,
};
use smithay::input::keyboard::keysyms;
use tracing::{info, warn};

use crate::{state::State, wm::geometry::Zone};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Terminal,
    /// System Settings, where it was last.
    Settings,
    /// A new Files window with its search field focused.
    Files,
    /// Monitor, where it was last.
    Monitor,
    CloseWindow,
    Quit,
    /// A zone for the focused window; a repeat moves along the zone's cycle.
    Tile(Zone),
    Fill,
    Restore,
    /// The next display (1) or the previous (-1).
    Display(i32),
    Hide,
    HideOthers,
    Minimise,
    MinimiseApp,
    QuitApp,
    /// The front app's next window, or its previous.
    CycleWindows(bool),
    /// Cmd+Tab's switcher, from the end with Shift.
    Switcher(bool),
    FullScreen,
    /// Keep on top for the focused window, on or off.
    KeepOnTop,
    /// The next window seen in a direction.
    FocusDirection(crate::wm::direction::Direction),
    ZoomMenu,
    /// Along the row of desktops by a step.
    Desktop(i32),
    /// To a desktop by its place, from 0.
    JumpDesktop(usize),
    /// Mission Control, or App Exposé of the front app.
    Mission { expose: bool },
    ShowDesktop,
    /// Split View with the front window on the left, or the right.
    Split(bool),
    /// Spotlight, or its Apps view, or its emoji.
    Spotlight(Opening),
    /// The widgets dashboard.
    Dashboard,
    /// The on-screen keyboard shown or hidden.
    Keyboard,
    CarryWindow(i32),
    /// The kernel's VT keys: Ctrl+Option+F1 to F12.
    SwitchVt(i32),
    NextLayout,
    Redetect,
    Media(Media),
    /// A level key with Option+Shift: a quarter of its step.
    FineLevel(Media),
    TakeKeysBack,
    ControlCentre,
    NotificationCentre,
    Focus(&'static str),
    MenuBar,
    HelpSearch,
    WindowMenu,
    Lock,
    /// Shift+Cmd+Q: the log-out confirmation.
    LogOut,
    SessionChooser,
    ForceQuit,
    /// Shift+Cmd+3: every screen to files, or to the clipboard with Ctrl.
    ShootScreens { copy: bool },
    /// Shift+Cmd+4: the frozen pick of a region or a window.
    Pick { copy: bool },
    /// Shift+Cmd+5: the capture toolbar.
    Toolbar { copy: bool },
    /// Cmd+Ctrl+Escape: stops a recording or a countdown.
    StopCapture,
    /// Shift+Cmd+6: the colour under a loupe.
    ColourPick,
    /// An action a later packet builds; its chord is the desktop's already.
    Reserved(&'static str),
    /// The chord the recording grab took.
    Recorded(Chord),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Media {
    VolumeUp,
    VolumeDown,
    Mute,
    MicMute,
    BrightnessUp,
    BrightnessDown,
    PlayPause,
    Next,
    Previous,
}


/// The action a shortcut id runs.
fn action_for(id: &'static str) -> Action {
    match id {
        "close-window" => Action::CloseWindow,
        "minimise" => Action::Minimise,
        "minimise-app" => Action::MinimiseApp,
        "hide" => Action::Hide,
        "hide-others" => Action::HideOthers,
        "quit-app" => Action::QuitApp,
        "full-screen" => Action::FullScreen,
        "pin" => Action::KeepOnTop,
        "focus-left" => Action::FocusDirection(crate::wm::direction::Direction::Left),
        "focus-right" => Action::FocusDirection(crate::wm::direction::Direction::Right),
        "focus-up" => Action::FocusDirection(crate::wm::direction::Direction::Up),
        "focus-down" => Action::FocusDirection(crate::wm::direction::Direction::Down),
        "tile-left" => Action::Tile(Zone::LeftHalf),
        "tile-right" => Action::Tile(Zone::RightHalf),
        "tile-centre" => Action::Tile(Zone::Centre),
        "fill" => Action::Fill,
        "restore" => Action::Restore,
        "tile-top-left" => Action::Tile(Zone::TopLeft),
        "tile-top-right" => Action::Tile(Zone::TopRight),
        "tile-bottom-left" => Action::Tile(Zone::BottomLeft),
        "tile-bottom-right" => Action::Tile(Zone::BottomRight),
        "tile-beside" => Action::Tile(Zone::Beside),
        "next-display" => Action::Display(1),
        "previous-display" => Action::Display(-1),
        "zoom-menu" => Action::ZoomMenu,
        "switcher" => Action::Switcher(false),
        "switcher-back" => Action::Switcher(true),
        "next-window" => Action::CycleWindows(true),
        "previous-window" => Action::CycleWindows(false),
        "desktop-left" => Action::Desktop(-1),
        "desktop-right" => Action::Desktop(1),
        "carry-left" => Action::CarryWindow(-1),
        "carry-right" => Action::CarryWindow(1),
        "mission-control" => Action::Mission { expose: false },
        "app-expose" => Action::Mission { expose: true },
        "show-desktop" => Action::ShowDesktop,
        "split-left" => Action::Split(true),
        "split-right" => Action::Split(false),
        "terminal" => Action::Terminal,
        "spotlight" => Action::Spotlight(Opening::General),
        "apps" => Action::Spotlight(Opening::Apps),
        "emoji" => Action::Spotlight(Opening::Emoji),
        "autofill" => Action::Spotlight(Opening::Passwords),
        "dashboard" => Action::Dashboard,
        "on-screen-keyboard" => Action::Keyboard,
        "log-out-now" => Action::Quit,
        "log-out" => Action::LogOut,
        "session-chooser" => Action::SessionChooser,
        "force-quit" => Action::ForceQuit,
        "settings" => Action::Settings,
        "files" => Action::Files,
        "monitor" => Action::Monitor,
        "lock" => Action::Lock,
        "redetect-displays" => Action::Redetect,
        "next-layout" => Action::NextLayout,
        "take-keys-back" => Action::TakeKeysBack,
        "control-centre" => Action::ControlCentre,
        "notification-centre" => Action::NotificationCentre,
        "do-not-disturb" => Action::Focus(isle_focus::DO_NOT_DISTURB),
        "game-mode" => Action::Focus(isle_focus::GAME_MODE),
        "menu-bar" => Action::MenuBar,
        "help-search" => Action::HelpSearch,
        "window-menu" => Action::WindowMenu,
        "volume-up" => Action::Media(Media::VolumeUp),
        "volume-down" => Action::Media(Media::VolumeDown),
        "mute" => Action::Media(Media::Mute),
        "mic-mute" => Action::Media(Media::MicMute),
        "brightness-up" => Action::Media(Media::BrightnessUp),
        "brightness-down" => Action::Media(Media::BrightnessDown),
        "play-pause" => Action::Media(Media::PlayPause),
        "next-track" => Action::Media(Media::Next),
        "previous-track" => Action::Media(Media::Previous),
        "screenshot-screen" => Action::ShootScreens { copy: false },
        "screenshot-screen-copy" => Action::ShootScreens { copy: true },
        "screenshot-pick" => Action::Pick { copy: false },
        "screenshot-pick-copy" => Action::Pick { copy: true },
        "capture-toolbar" => Action::Toolbar { copy: false },
        "capture-toolbar-copy" => Action::Toolbar { copy: true },
        "stop-recording" => Action::StopCapture,
        "colour-pick" => Action::ColourPick,
        other => Action::Reserved(other),
    }
}

/// The way Spotlight is opened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Opening {
    General,
    Apps,
    Emoji,
    /// ⌘\: the Passwords scope over the window in front.
    Passwords,
}

/// Whether the shortcut `id` has an action built.
pub fn built(id: &str) -> bool {
    isle_keys::shortcuts::find(id).is_some_and(|s| !matches!(action_for(s.id), Action::Reserved(_)))
}

/// What a chord bound: the action, its shortcut, and the modifiers it was pressed with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bound {
    pub action: Action,
    pub shortcut: Option<&'static Shortcut>,
    pub mods: Mods,
}

/// The shortcut set as the keyboard reads it, built when the settings change.
#[derive(Default)]
pub struct Bindings {
    chords: HashMap<Chord, &'static Shortcut>,
    buttons: HashMap<isle_keys::chord::ButtonChord, &'static Shortcut>,
    /// The modifiers that with 1 to 9 jump to a desktop.
    jump: Mods,
    /// The modifiers that make a press a window drag.
    pub drag: Mods,
    layouts: usize,
}

impl Bindings {
    /// The settings' chords; ones the settings check refused never get here.
    pub fn new(settings: &isle_settings::schema::Settings, layouts: usize) -> Self {
        let shortcuts = &settings.shortcuts;
        let mut chords = HashMap::new();
        let mut buttons = HashMap::new();
        for (id, texts) in shortcuts.chords() {
            let Some(shortcut) = isle_keys::shortcuts::find(id) else {
                warn!(id, "a shortcut with no action");
                continue;
            };
            for text in texts {
                if let Some(button) = isle_keys::chord::ButtonChord::parse(text) {
                    buttons.insert(button, shortcut);
                } else if let Some(chord) = Chord::parse(text) {
                    chords.insert(chord, shortcut);
                }
            }
        }
        Bindings {
            chords,
            buttons,
            jump: Mods::parse(&shortcuts.desktop_jump).unwrap_or_default(),
            drag: Mods::parse(&shortcuts.window_drag).unwrap_or_default(),
            layouts,
        }
    }

    /// The shortcut that holds a chord, for the recorder.
    pub fn holder(&self, chord: Chord) -> Option<&'static str> {
        if let Some(shortcut) = self.chords.get(&chord) {
            return Some(shortcut.id);
        }
        let digit = (keysyms::KEY_1..=keysyms::KEY_9).contains(&chord.sym.raw());
        (!self.jump.is_empty() && chord.mods == self.jump && digit).then_some("desktop-jump")
    }

    /// The action bound to a mouse button with `mods` held, if any.
    pub fn lookup_button(&self, mods: Mods, button: u32) -> Option<Bound> {
        let shortcut = self.buttons.get(&isle_keys::chord::ButtonChord { mods, button })?;
        Some(Bound {
            action: action_for(shortcut.id),
            shortcut: Some(shortcut),
            mods,
        })
    }

    /// The action bound to a physical chord, if any.
    pub fn lookup(&self, chord: Chord) -> Option<Bound> {
        let raw = chord.sym.raw();
        let bound = |action, shortcut| Bound {
            action,
            shortcut,
            mods: chord.mods,
        };
        // The kernel's console keys are Ctrl+Alt+F-key by the key's label; a PC keyboard whose
        // Alt is read as Cmd still switches with it.
        if chord.mods.ctrl
            && (chord.mods.option || chord.mods.cmd)
            && (keysyms::KEY_F1..=keysyms::KEY_F12).contains(&raw)
        {
            return Some(bound(Action::SwitchVt((raw - keysyms::KEY_F1 + 1) as i32), None));
        }
        if let Some(shortcut) = self.chords.get(&chord) {
            // With one layout Ctrl+Space stays the app's (`competition.md`).
            if shortcut.id == "next-layout" && self.layouts < 2 {
                return None;
            }
            return Some(bound(action_for(shortcut.id), Some(shortcut)));
        }
        // A media key acts whatever is held; Option+Shift makes a level key's step fine (B121).
        if isle_keys::chord::is_media_key(chord.sym)
            && let Some(shortcut) = self.chords.get(&Chord::new(Mods::NONE, chord.sym))
            && shortcut.media
        {
            let fine = chord.mods
                == Mods {
                    option: true,
                    shift: true,
                    ..Mods::NONE
                };
            let action = match action_for(shortcut.id) {
                Action::Media(
                    level @ (Media::VolumeUp
                    | Media::VolumeDown
                    | Media::BrightnessUp
                    | Media::BrightnessDown),
                ) if fine => Action::FineLevel(level),
                action => action,
            };
            return Some(bound(action, Some(shortcut)));
        }
        if !self.jump.is_empty() && chord.mods == self.jump {
            let digit = (keysyms::KEY_1..=keysyms::KEY_9).contains(&raw);
            if digit {
                return Some(bound(Action::JumpDesktop((raw - keysyms::KEY_1) as usize), None));
            }
        }
        None
    }
}

impl State {
    /// Runs the shortcut `id` as its chord would, as Spotlight's actions do.
    pub fn run_shortcut(&mut self, id: &str) {
        if let Some(shortcut) = isle_keys::shortcuts::find(id) {
            self.run_action(action_for(shortcut.id));
        }
    }

    fn media_pressed(&mut self, media: Media, fine: bool) {
        match media {
            Media::VolumeUp | Media::VolumeDown | Media::Mute | Media::MicMute => {
                self.audio_key(media, fine)
            }
            Media::BrightnessUp => self.brightness_key(true, fine),
            Media::BrightnessDown => self.brightness_key(false, fine),
            Media::PlayPause | Media::Next | Media::Previous => self.media_key(media),
        }
    }

    pub fn run_action(&mut self, action: Action) {
        info!(?action, "bind");
        let opens_overlay = matches!(
            action,
            Action::Switcher(_)
                | Action::Mission { .. }
                | Action::Spotlight(_)
                | Action::Dashboard
                | Action::ForceQuit
        );
        if opens_overlay && self.isle.session.ending.is_some() && self.isle.session.dialog.is_some()
        {
            return;
        }
        match action {
            Action::Terminal => spawn(&self.isle.settings.shortcuts.terminal_command),
            Action::Files => {
                self.launch(crate::launch::Launch::App {
                    app: crate::files_link::FILES.into(),
                    action: Some("find".into()),
                    uris: Vec::new(),
                });
            }
            Action::Settings => {
                self.open_settings(None, None);
            }
            Action::Monitor => self.open_monitor(None),
            Action::CloseWindow => match self.delegate(false) {
                Some(strokes) => self.send_strokes(&strokes),
                None => {
                    if let Some(id) = self.focused_window() {
                        self.close_window(id);
                    }
                }
            },
            Action::Quit => self.end_session(isle_shell::prompts::session::Choice::LogOut, false),
            Action::LogOut => {
                self.open_session_confirm(isle_shell::prompts::session::Choice::LogOut)
            }
            Action::SessionChooser => self.open_session_chooser(),
            Action::ForceQuit => self.open_force_quit(),
            Action::Tile(zone) => self.tile_by_chord(zone),
            Action::Fill => {
                if let Some(id) = self.focused_window() {
                    self.toggle_fill(id);
                }
            }
            Action::Restore => {
                if let Some(id) = self.focused_window() {
                    self.restore_box(id);
                }
            }
            Action::Display(step) => self.move_to_display(step),
            Action::Hide => {
                if let Some(app) = self.isle.front_app() {
                    self.set_app_hidden(&app, true);
                }
            }
            Action::HideOthers => self.hide_others(),
            Action::Minimise => self.minimise_focused(),
            Action::MinimiseApp => self.minimise_app(),
            Action::QuitApp => match self.delegate(true) {
                Some(strokes) => self.send_strokes(&strokes),
                None => {
                    if let Some(app) = self.isle.front_app() {
                        self.quit_app(&app);
                    }
                }
            },
            Action::CycleWindows(forward) => self.cycle_app_windows(forward),
            Action::Switcher(backwards) => self.open_switcher(backwards),
            Action::FullScreen => {
                if let Some(id) = self.focused_window() {
                    self.toggle_full_screen(id);
                }
            }
            Action::KeepOnTop => {
                if let Some(id) = self.focused_window() {
                    let on = self.isle.wm.get(id).is_some_and(|r| !r.keep_on_top);
                    self.set_keep_on_top(id, on);
                }
            }
            Action::FocusDirection(direction) => self.focus_direction(direction),
            Action::ZoomMenu => self.zoom_menu_by_key(),
            Action::Desktop(step) => self.step_desktop(step),
            Action::JumpDesktop(index) => self.jump_desktop(index),
            Action::CarryWindow(step) => self.carry_window(step),
            Action::SwitchVt(vt) => self.switch_vt(vt),
            Action::NextLayout => self.next_layout(),
            Action::Redetect => self.redetect(),
            Action::Media(media) => self.media_pressed(media, false),
            Action::FineLevel(media) => self.media_pressed(media, true),
            Action::TakeKeysBack => self.toggle_keys_back(),
            Action::ControlCentre => self.control_centre_chord(),
            Action::NotificationCentre => self.open_notification_centre(None),
            Action::Focus(mode) => self.focus_chord(mode),
            Action::MenuBar => self.menu_bar_chord(),
            Action::HelpSearch => self.help_chord(),
            Action::WindowMenu => {
                if let Some(id) = self.focused_window() {
                    self.open_window_menu(id, None, true);
                }
            }
            Action::Recorded(chord) => self.finish_recording(chord),
            Action::Mission { expose } => self.toggle_mission(expose),
            Action::ShowDesktop => self.toggle_show_desktop(),
            Action::Split(left) => {
                if let Some(id) = self.focused_window() {
                    self.begin_split(id, left);
                }
            }
            Action::Lock => self.lock("chord"),
            Action::Spotlight(Opening::Passwords) => self.autofill_shortcut(),
            Action::Spotlight(opening) => self.toggle_spotlight(match opening {
                Opening::General => isle_search::Scope::General,
                Opening::Apps => isle_search::Scope::Apps,
                Opening::Emoji => isle_search::Scope::Emoji,
                Opening::Passwords => isle_search::Scope::Passwords,
            }),
            Action::Dashboard => self.toggle_dashboard(None, false, false),
            Action::Keyboard => self.toggle_osk(),
            Action::ShootScreens { copy } => self.shoot_screens(copy),
            Action::Pick { copy } => self.open_pick(crate::freeze::Purpose::Shot { copy }),
            Action::Toolbar { copy } => self.open_toolbar(copy),
            Action::ColourPick => self.open_pick(crate::freeze::Purpose::Colour),
            Action::StopCapture => {
                if !self.cancel_capture_countdown() {
                    self.stop_recording();
                }
            }
            Action::Reserved(id) => {
                let packet = isle_keys::shortcuts::find(id).and_then(|s| s.packet);
                info!(id, packet, "a shortcut whose action is not built yet");
            }
        }
    }
}

/// Starts `command` through the shell; a thread waits on it so it leaves no zombie.
pub fn spawn(command: &str) {
    let command = command.to_owned();
    let result = std::thread::Builder::new()
        .name("spawn".into())
        .spawn(move || {
            use std::os::unix::process::CommandExt;
            let mut shell = std::process::Command::new("/bin/sh");
            // SAFETY: `as_an_app` only calls setpriority and prctl.
            unsafe { shell.pre_exec(crate::child_env::as_an_app) };
            match shell
                .arg("-c")
                .arg(&command)
                .envs(crate::child_env::vars())
                .spawn()
            {
                Ok(mut child) => {
                    let _ = child.wait();
                }
                Err(err) => warn!(command, "could not start: {err}"),
            }
        });
    if let Err(err) = result {
        warn!("could not start a spawn thread: {err}");
    }
}

#[cfg(test)]
mod tests {
    use isle_keys::chord::{Chord, Mods};
    use isle_settings::schema::Settings;
    use smithay::input::keyboard::Keysym;

    use super::*;

    fn vt(mods: Mods) -> Option<i32> {
        let bindings = Bindings::new(&Settings::default(), 1);
        match bindings.lookup(Chord::new(mods, Keysym::from(keysyms::KEY_F2)))?.action {
            Action::SwitchVt(vt) => Some(vt),
            _ => None,
        }
    }

    #[test]
    fn ctrl_with_option_or_cmd_and_an_f_key_switches_console() {
        let ctrl = Mods {
            ctrl: true,
            ..Mods::NONE
        };
        assert_eq!(vt(Mods { option: true, ..ctrl }), Some(2));
        assert_eq!(vt(Mods { cmd: true, ..ctrl }), Some(2));
        assert_eq!(vt(ctrl), None);
    }
}
