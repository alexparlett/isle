//! The on-screen keyboard: a keyboard device of Isle's own on the Mac profile, its panel
//! floating where the user drags it on one screen, and the lock's own (P20f).

use std::collections::HashSet;

use isle_keys::{
    engine::{Sent, Stroke, StrokeKey},
    keymap::KeymapSpec,
    osk::{self, Legends, Level, Shape},
    words::{UnderWay, Words},
};
use isle_shell::osk::{Accents, Frame, OskAction};
use smithay::{
    backend::input::{ButtonState, InputTime, KeyState},
    output::Output,
    reexports::calloop::RegistrationToken,
    utils::{Logical, Point},
};
use smithay::reexports::wayland_protocols::wp::text_input::zv3::server::zwp_text_input_v3::{
    ContentHint, ContentPurpose,
};
use smithay::wayland::text_input::TextInputSeat;
use tracing::info;

use crate::state::State;

/// The keyboard's device id and name; the name pins it to the Mac profile.
pub const DEVICE: &str = "isle-osk";
pub const NAME: &str = "Isle on-screen keyboard";

#[derive(Default)]
pub struct Osk {
    /// The screen the session's keyboard is on while it shows.
    pub output: Option<Output>,
    /// The lock's own keyboard shows.
    pub on_lock: bool,
    /// The key held down by the pointer, by evdev code, and whether its release is owed.
    pub pressed: Option<(u32, bool)>,
    /// Pointer buttons pressed on the panel, whose releases are its own.
    pub buttons: HashSet<u32>,
    pub accents: Option<Accents>,
    pub hold: Option<RegistrationToken>,
    pub more: bool,
    pub word: UnderWay,
    words: Option<(String, Words)>,
    legends: Option<(KeymapSpec, Legends)>,
    /// A field whose app declared it a password, through text-input-v3.
    pub password: bool,
    /// The panel's offset from the bottom centre of its screen, kept in state.
    pub offset: (f32, f32),
    /// While the panel is dragged: the pointer's place on it.
    pub drag: Option<Point<f64, Logical>>,
    /// Whether the session's panel was last drawn solid.
    pub solid: bool,
    pub saver: Option<crate::state_writer::Saver<isle_state::domains::Keyboard>>,
}

impl smithay::wayland::text_input::TextInputActivation for State {
    fn activated(&mut self, content: Option<(ContentHint, ContentPurpose)>) {
        self.osk_field(content);
        self.autofill_field(content);
    }

    fn deactivated(&mut self) {
        self.osk_field(None);
        self.autofill_field(None);
    }

    fn content_type_changed(&mut self, hint: ContentHint, purpose: ContentPurpose) {
        self.osk_field(Some((hint, purpose)));
        self.autofill_field(Some((hint, purpose)));
    }

    fn cursor_rectangle_changed(&mut self, rect: smithay::utils::Rectangle<i32, smithay::utils::Logical>) {
        self.autofill_caret(rect);
    }
}

impl crate::state::Isle {
    pub fn load_osk(&mut self, runtime: &tokio::runtime::Handle) {
        use isle_state::{Loaded, StateDir};
        let dir = StateDir::new(StateDir::default_dir());
        let (saved, loaded) = dir.load::<isle_state::domains::Keyboard>();
        if !matches!(loaded, Loaded::Read | Loaded::Missing) {
            tracing::warn!(?loaded, "on-screen keyboard place");
        }
        self.osk.offset = (saved.x as f32, saved.y as f32);
        self.osk.saver = Some(crate::state_writer::Saver::spawn(runtime, dir));
        // Served all session, so every field says what it is to AutoFill (`platform.md`,
        // Passwords and AutoFill 6); keys still reach the client as keys.
        self.seat.text_input().set_compositor_input_method(true);
    }

    /// The panel's top-leading corner on `output`, in the output's space: the lock's at the
    /// bottom centre, the session's moved by its offset.
    pub fn osk_origin(&self, output: &Output, plate: bool) -> (f32, f32) {
        let screen = self
            .space
            .output_geometry(output)
            .map(|g| (g.size.w as f32, g.size.h as f32))
            .unwrap_or_default();
        let offset = if plate { (0.0, 0.0) } else { self.osk.offset };
        let function = self.settings.keyboard.show_function_keys;
        isle_shell::osk::panel_origin(self.shell.theme(), screen, function, offset)
    }

    /// Whether the session's panel is drawn solid: over a full-screen window on its screen,
    /// under Reduce Transparency and in Game Mode.
    pub fn osk_solid(&self) -> bool {
        let Some(output) = self.osk.output.as_ref() else {
            return false;
        };
        let full_screen = self.desktops.rows.get(&Self::output_identity(output)).is_some_and(|row| {
            row.desktops.get(row.current).is_some_and(|d| {
                matches!(
                    d.kind,
                    crate::wm::desktops::Kind::FullScreen { .. } | crate::wm::desktops::Kind::Split { .. }
                )
            })
        });
        full_screen || self.game_mode_on() || self.shell.theme().appearance.reduce_transparency
    }
}

impl State {
    /// ⌥⌘F5, Control Centre and Spotlight: shown or hidden, kept in the settings.
    pub fn toggle_osk(&mut self) {
        let on = !self.isle.settings.keyboard.on_screen_keyboard;
        self.set_osk_setting(on);
    }

    pub fn set_osk_setting(&mut self, on: bool) {
        self.isle.write_setting("keyboard.on-screen-keyboard", isle_settings::Value::Bool(on));
        // Shown at once; the settings' echo finds it so.
        self.isle.settings.keyboard.on_screen_keyboard = on;
        self.apply_osk_setting();
    }

    /// The keyboard shows or hides as the settings say.
    pub fn apply_osk_setting(&mut self) {
        let want = self.isle.settings.keyboard.on_screen_keyboard;
        match (want, self.isle.osk.output.clone()) {
            (true, None) => {
                let output = self
                    .isle
                    .output_with_focus()
                    .or_else(|| self.isle.space.outputs().next().cloned());
                if let Some(output) = output {
                    self.show_osk_on(output);
                }
            }
            (false, Some(output)) => self.hide_osk(&output),
            (true, Some(_)) => self.push_osk(),
            (false, None) => {}
        }
    }

    /// Screens came or went: the keyboard leaves a screen that went, and shows once there
    /// is a screen for it.
    pub fn osk_outputs_changed(&mut self) {
        if let Some(output) = self.isle.osk.output.clone()
            && !self.isle.space.outputs().any(|o| o == &output)
        {
            self.release_osk_key();
            self.close_accents();
            self.isle.osk.output = None;
        }
        self.apply_osk_setting();
    }

    fn show_osk_on(&mut self, output: Output) {
        info!(output = output.name(), "on-screen keyboard shown");
        self.isle.osk.output = Some(output.clone());
        self.isle.osk.word.reset();
        self.ensure_osk_device();
        self.push_osk();
        if !self.isle.lock.locked {
            self.isle.shell.set_open_on("keyboard", &output, true);
        }
        self.dispatch_shell();
        self.isle.queue_redraw_all();
    }

    fn hide_osk(&mut self, output: &Output) {
        info!(output = output.name(), "on-screen keyboard hidden");
        self.release_osk_key();
        self.close_accents();
        self.isle.osk.more = false;
        self.isle.osk.output = None;
        self.isle.osk.password = false;
        self.isle.osk.drag = None;
        self.isle.shell.set_open_on("keyboard", output, false);
        self.dispatch_shell();
        self.isle.queue_redraw_all();
    }

    /// The keyboard's device, made on first use and kept on the Mac profile.
    pub fn ensure_osk_device(&mut self) {
        if self.isle.keyboards.get(DEVICE).is_none() {
            self.keyboard_added(DEVICE, NAME, Some(isle_keys::profile::Profile::Mac));
        }
    }

    /// The output and surface the pointer would reach the keyboard on.
    fn osk_target(&self) -> Option<(&'static str, Output)> {
        if self.isle.lock.locked {
            return self.isle.lock_osk_output().map(|o| ("lock-keyboard", o));
        }
        self.isle.osk.output.clone().map(|o| ("keyboard", o))
    }

    /// Whether `at`, in the global space, is on the keyboard's panel or its pop-ups.
    pub fn osk_under(&self, at: Point<f64, Logical>) -> Option<isle_shell::ShellFocus> {
        let (name, output) = self.osk_target()?;
        let origin = self.isle.space.output_geometry(&output)?.loc.to_f64();
        let layer = if name == "keyboard" { isle_shell::Layer::Keyboard } else { isle_shell::Layer::Lock };
        self.isle
            .shell
            .focus_at(&output, layer, at - origin)
            .map(|(focus, _)| focus)
            .filter(|f| self.isle.shell.name_of(f) == Some(name))
    }

    /// A button on the keyboard reaches it ahead of grabs and of any click outside; true
    /// when it took the button.
    pub fn osk_button(&mut self, button: u32, state: ButtonState) -> bool {
        let at = self.isle.seat.get_pointer().unwrap().current_location();
        match state {
            ButtonState::Pressed => {
                let Some(focus) = self.osk_under(at) else {
                    if self.isle.osk.more {
                        self.isle.osk.more = false;
                        self.push_osk();
                    }
                    self.isle.osk.word.reset();
                    return false;
                };
                self.isle.osk.buttons.insert(button);
                self.isle.shell.pointer_motion(&focus, at - self.osk_surface_origin(&focus));
                self.isle.shell.pointer_button(&focus, button, true);
                self.dispatch_shell();
                true
            }
            ButtonState::Released => {
                if !self.isle.osk.buttons.remove(&button) {
                    return false;
                }
                if let Some(focus) = self.osk_under(at) {
                    self.isle.shell.pointer_button(&focus, button, false);
                }
                self.osk_released();
                self.dispatch_shell();
                true
            }
        }
    }

    fn osk_surface_origin(&self, focus: &isle_shell::ShellFocus) -> Point<f64, Logical> {
        self.isle
            .shell
            .output_of(focus)
            .and_then(|o| self.isle.space.output_geometry(&o))
            .map(|g| g.loc.to_f64())
            .unwrap_or_default()
    }

    /// Under a grab the keyboard still sees the pointer, for its hover and its accents.
    pub fn osk_pointer(&mut self, at: Point<f64, Logical>) {
        if self.isle.osk.accents.is_some() && !self.isle.osk.buttons.is_empty() {
            let hover = self
                .osk_accent_cells()
                .iter()
                .position(|c| c.contains(at.x as f32, at.y as f32));
            if let Some(accents) = self.isle.osk.accents.as_mut()
                && accents.hover != hover
            {
                accents.hover = hover;
                self.push_osk();
                self.isle.queue_redraw_all();
            }
        }
        if !self.isle.seat.get_pointer().is_some_and(|p| p.is_grabbed()) {
            return;
        }
        if let Some(focus) = self.osk_under(at) {
            let origin = self.osk_surface_origin(&focus);
            self.isle.shell.pointer_motion(&focus, at - origin);
            self.dispatch_shell();
        }
    }

    pub fn osk_action(&mut self, action: OskAction) {
        match action {
            OskAction::Down(code) => self.osk_down(code),
            OskAction::Grab => self.osk_grab(),
            OskAction::Latch(role) => {
                let names = self.focus_names();
                let names: Vec<&str> = names.iter().map(String::as_str).collect();
                let translate = self.translating();
                let outs = self
                    .isle
                    .keyboards
                    .with_engine(translate, &names, |engine, ctx| engine.latch(role, ctx));
                self.emit(outs, InputTime::now());
                self.check_held_chord();
                self.show_latches();
                self.push_osk();
            }
            OskAction::Globe => {
                self.next_layout();
                self.isle.osk.word.reset();
                self.push_osk();
            }
            OskAction::Suggest(word) => self.osk_suggest(&word),
            OskAction::Close => {
                if self.isle.lock.locked {
                    self.set_lock_osk(false);
                } else {
                    self.set_osk_setting(false);
                }
            }
            OskAction::More(open) => {
                self.isle.osk.more = open;
                self.push_osk();
            }
            OskAction::FunctionKeys => {
                self.isle.osk.more = false;
                let on = !self.isle.settings.keyboard.show_function_keys;
                self.isle.settings.keyboard.show_function_keys = on;
                self.isle.write_setting("keyboard.show-function-keys", isle_settings::Value::Bool(on));
                self.apply_osk_setting();
            }
            OskAction::Layout(group) => {
                self.isle.osk.more = false;
                let keyboard = self.isle.seat.get_keyboard().unwrap();
                keyboard.with_xkb_state(self, |mut context| {
                    context.set_layout(smithay::input::keyboard::Layout(group))
                });
                self.isle.notify(crate::worker::Event::KeyboardsChanged);
                self.island_layout();
                self.push_osk();
            }
            OskAction::MoveTo(name) => {
                self.isle.osk.more = false;
                let to = self.isle.space.outputs().find(|o| o.name() == name).cloned();
                if let (Some(to), Some(from)) = (to, self.isle.osk.output.clone()) {
                    self.hide_osk(&from);
                    self.show_osk_on(to);
                }
            }
            OskAction::Settings => {
                self.isle.osk.more = false;
                self.push_osk();
                self.open_settings(Some("accessibility"), Some("on-screen-keyboard"));
            }
        }
    }

    /// A key pressed on the panel: sent down now, up when the pointer lets go. A letter with
    /// accents is typed at once and offers them after the repeat delay.
    fn osk_down(&mut self, code: u32) {
        self.release_osk_key();
        self.close_accents();
        self.isle.osk.more = false;
        let level = self.osk_level();
        let legend = self.osk_legends().and_then(|l| l.legend(code, level));
        let forms = legend.as_deref().map(osk::accents).unwrap_or_default();
        self.osk_key(code, KeyState::Pressed);
        if !forms.is_empty() {
            self.osk_key(code, KeyState::Released);
            self.isle.osk.pressed = Some((code, false));
            self.start_accent_hold(code, forms);
        } else {
            self.isle.osk.pressed = Some((code, true));
        }
        self.word_typed(code, legend.as_deref());
        self.push_osk();
    }

    fn word_typed(&mut self, code: u32, legend: Option<&str>) {
        let word = &mut self.isle.osk.word;
        match code {
            osk::BACKSPACE => word.deleted(),
            osk::SPACE => word.typed(" "),
            _ => match legend {
                Some(text) if !text.is_empty() && code != osk::TAB && code != osk::RETURN => word.typed(text),
                _ => word.reset(),
            },
        }
    }

    /// One key from the keyboard's device, through the engine as the Mac keyboard's keys go.
    fn osk_key(&mut self, code: u32, state: KeyState) {
        self.ensure_osk_device();
        self.key_from_device(DEVICE, NAME, code, state, InputTime::now());
    }

    /// The pointer let go: the key held goes up, or the accent under it is typed in the
    /// letter's place.
    fn osk_released(&mut self) {
        if self.isle.osk.drag.take().is_some() {
            self.save_osk_offset();
        }
        if let Some(accents) = self.isle.osk.accents.clone()
            && let Some(form) = accents.hover.and_then(|i| accents.forms.get(i))
        {
            self.osk_key(osk::BACKSPACE, KeyState::Pressed);
            self.osk_key(osk::BACKSPACE, KeyState::Released);
            self.isle.osk.word.deleted();
            let form = form.clone();
            self.osk_type(&form);
            self.isle.osk.word.typed(&form);
        }
        self.close_accents();
        self.release_osk_key();
        self.push_osk();
    }

    /// The panel a press on the keyboard is on, and whether it is the lock's.
    fn osk_panel(&self) -> Option<(Output, bool)> {
        if self.isle.lock.locked {
            self.isle.lock_osk_output().filter(|_| self.isle.osk.on_lock).map(|o| (o, true))
        } else {
            self.isle.osk.output.clone().map(|o| (o, false))
        }
    }

    /// The open accent row's cells in the global space.
    pub(crate) fn osk_accent_cells(&self) -> Vec<isle_shell::osk::Area> {
        use isle_keys::osk::Kind;
        use isle_shell::osk::{Area, accent_cells, panel_size, place};
        let Some(accents) = self.isle.osk.accents.as_ref() else {
            return Vec::new();
        };
        let Some((output, plate)) = self.osk_panel() else {
            return Vec::new();
        };
        let surface = if plate { &self.isle.lock_osk_surface } else { &self.isle.osk_surface };
        let (Some(frame), Some(geometry)) =
            (surface.frame(&output.name()), self.isle.space.output_geometry(&output))
        else {
            return Vec::new();
        };
        let theme = self.isle.shell.theme();
        let left = geometry.loc.x as f32 + frame.origin.0;
        let top = geometry.loc.y as f32 + frame.origin.1;
        let Some(key) = place(theme, frame.shape)
            .into_iter()
            .find(|p| p.kind == Kind::Char(accents.code))
        else {
            return Vec::new();
        };
        let width = panel_size(theme, frame.shape.function_row).0;
        accent_cells(theme, key, accents.forms.len(), width)
            .1
            .into_iter()
            .map(|c| Area { x: c.x + left, y: c.y + top, ..c })
            .collect()
    }

    fn release_osk_key(&mut self) {
        if let Some((code, owed)) = self.isle.osk.pressed.take()
            && owed
        {
            self.osk_key(code, KeyState::Released);
        }
    }

    fn start_accent_hold(&mut self, code: u32, forms: Vec<String>) {
        use smithay::reexports::calloop::timer::{TimeoutAction, Timer};
        let delay = self.isle.settings.keyboard.repeat_delay.max(100) as u64;
        let timer = Timer::from_duration(std::time::Duration::from_millis(delay));
        let token = self.isle.loop_handle.insert_source(timer, move |_, _, state| {
            state.isle.osk.hold = None;
            if state.isle.osk.pressed.map(|(c, _)| c) == Some(code) {
                state.isle.osk.accents = Some(Accents { code, forms: forms.clone(), hover: None });
                state.push_osk();
                state.dispatch_shell();
                state.isle.queue_redraw_all();
            }
            TimeoutAction::Drop
        });
        self.isle.osk.hold = token.ok();
    }

    fn close_accents(&mut self) {
        if let Some(token) = self.isle.osk.hold.take() {
            self.isle.loop_handle.remove(token);
        }
        self.isle.osk.accents = None;
    }

    /// A suggestion: the word under way deleted, the word and a space typed.
    fn osk_suggest(&mut self, word: &str) {
        for _ in 0..self.isle.osk.word.len() {
            self.osk_key(osk::BACKSPACE, KeyState::Pressed);
            self.osk_key(osk::BACKSPACE, KeyState::Released);
        }
        self.osk_type(&format!("{word} "));
        self.isle.osk.word.reset();
        self.push_osk();
    }

    /// Text through the layout's keys; a character the layout lacks goes as Isle's typed
    /// text into a window, and nowhere else.
    fn osk_type(&mut self, text: &str) {
        match self.layout_strokes(text) {
            Some(strokes) => self.send_strokes(&strokes),
            None => {
                if let Some(id) = self.focused_window() {
                    self.type_into(id, text);
                }
            }
        }
    }

    /// `text` as strokes of the layout's keys at the group in force; `None` when the layout
    /// has no key for one of its characters.
    pub fn layout_strokes(&mut self, text: &str) -> Option<Vec<Stroke>> {
        const KEY_TAB: u32 = 15;
        self.ensure_osk_device();
        let group = self.osk_level().group;
        let mut strokes = Vec::new();
        for c in text.chars() {
            let (code, shift) = match c {
                '\t' => (KEY_TAB, false),
                c => self.osk_legends().and_then(|l| l.key_for(c, group))?,
            };
            strokes.push(Stroke {
                mods: Sent { shift, ..Sent::default() },
                key: StrokeKey::Code(code),
            });
        }
        Some(strokes)
    }

    fn osk_level(&self) -> Level {
        use isle_keys::keyinfo::Role;
        let latched: Vec<Role> = self.isle.keyboards.engine.latches().map(|(r, _)| r).collect();
        let keyboard = self.isle.seat.get_keyboard().unwrap();
        let mods = keyboard.modifier_state();
        Level {
            shift: latched.contains(&Role::Shift) || mods.shift,
            level3: latched.contains(&Role::Option) && !latched.contains(&Role::Cmd) && !latched.contains(&Role::Ctrl),
            caps: mods.caps_lock,
            group: mods.serialized.layout_effective,
        }
    }

    /// Legends from the keymap the keyboard's device types in.
    fn osk_legends(&mut self) -> Option<&Legends> {
        self.ensure_osk_device();
        let spec = self.isle.keyboards.get(DEVICE)?.spec.clone();
        if self.isle.osk.legends.as_ref().map(|(s, _)| s) != Some(&spec) {
            let context = isle_keys::xkb::Context::new(isle_keys::xkb::CONTEXT_NO_FLAGS);
            let keymap = spec.compile(&context)?;
            self.isle.osk.legends = Some((spec, Legends::new(keymap)));
        }
        self.isle.osk.legends.as_ref().map(|(_, l)| l)
    }

    /// Whether suggestions are off for what is typed into: the lock, a prompt and a field
    /// its app calls a password.
    fn osk_secret(&self) -> bool {
        self.isle.lock.locked || self.isle.scrimmed() || self.isle.osk.password
    }

    /// The panel's frame for `output`.
    fn osk_frame(&mut self, output: &Output, plate: bool) -> Frame {
        let screen = self
            .isle
            .space
            .output_geometry(output)
            .map(|g| (g.size.w as f32, g.size.h as f32))
            .unwrap_or_default();
        let level = self.osk_level();
        let codes: Vec<u32> = (1..=88).collect();
        let (legends, layouts, iso) = match self.osk_legends() {
            Some(l) => (
                l.all(codes, level).into_iter().collect(),
                (0..l.layouts()).map(|g| l.layout_name(g)).collect::<Vec<_>>(),
                l.has_iso_key(level.group),
            ),
            None => Default::default(),
        };
        let shape = Shape {
            globe: layouts.len() > 1,
            function_row: self.isle.settings.keyboard.show_function_keys,
            iso,
        };
        let keyboard = self.isle.seat.get_keyboard().unwrap();
        let nothing = keyboard.current_focus().is_none() && !self.isle.lock.locked;
        let suggestions = if plate || nothing || self.osk_secret() || !self.isle.settings.keyboard.word_suggestions {
            Vec::new()
        } else {
            let layout = self.layouts().layouts.get(level.group as usize).cloned().unwrap_or_default();
            if self.isle.osk.words.as_ref().map(|(l, _)| l) != Some(&layout) {
                self.isle.osk.words = Some((layout.clone(), Words::for_layout(&layout)));
            }
            let word = self.isle.osk.word.word().to_owned();
            let words = &self.isle.osk.words.as_ref().unwrap().1;
            let typeable = |w: &String| {
                let legends = self.isle.osk.legends.as_ref().map(|(_, l)| l);
                w.chars().all(|c| legends.is_some_and(|l| l.key_for(c, level.group).is_some()))
            };
            words.complete(&word).into_iter().filter(typeable).collect()
        };
        Frame {
            screen,
            origin: self.isle.osk_origin(output, plate),
            solid: if plate {
                self.isle.game_mode_on() || self.isle.shell.theme().appearance.reduce_transparency
            } else {
                self.isle.osk_solid()
            },
            shape,
            legends,
            latched: self.isle.keyboards.engine.latches().collect(),
            caps: level.caps,
            pressed: self.isle.osk.pressed.map(|(c, _)| c),
            suggestions,
            note: nothing.then(|| "Nothing to type into".to_owned()),
            accents: self.isle.osk.accents.clone(),
            more: self.isle.osk.more && !plate,
            layouts,
            layout: level.group,
            displays: self
                .isle
                .space
                .outputs()
                .filter(|o| *o != output)
                .map(|o| o.name())
                .collect(),
        }
    }

    /// Sends the open keyboards their frames.
    pub fn push_osk(&mut self) {
        self.isle.osk.solid = self.isle.osk_solid();
        if let Some(output) = self.isle.osk.output.clone() {
            let frame = self.osk_frame(&output, false);
            self.isle.osk_surface.set(&output.name(), frame);
        }
        if let Some(output) = self.isle.lock_osk_output().filter(|_| self.isle.osk.on_lock) {
            let frame = self.osk_frame(&output, true);
            self.isle.lock_osk_surface.set(&output.name(), frame);
        }
    }

    /// Something typed or focused that the keyboard's legends or suggestions follow.
    pub fn osk_changed(&mut self) {
        if self.isle.osk.output.is_some() || self.isle.osk.on_lock {
            self.push_osk();
        }
    }

    /// A text field took or gave up `text-input-v3` with its purpose: a password's gets
    /// no suggestions.
    pub fn osk_field(&mut self, content: Option<(ContentHint, ContentPurpose)>) {
        let secret = content.is_some_and(|(hint, purpose)| {
            matches!(purpose, ContentPurpose::Password | ContentPurpose::Pin)
                || hint.intersects(ContentHint::SensitiveData | ContentHint::HiddenText)
        });
        if self.isle.osk.password != secret {
            self.isle.osk.password = secret;
            self.isle.osk.word.reset();
            self.osk_changed();
        }
    }

    /// Keyboard focus moved: the word under way ends.
    pub fn osk_focus_changed(&mut self) {
        self.isle.osk.word.reset();
        self.isle.osk.password = false;
        self.osk_changed();
    }

    /// A press on the grip or between keys: the panel follows the pointer until it lets go.
    fn osk_grab(&mut self) {
        let Some(output) = self.isle.osk.output.clone() else {
            return;
        };
        let Some(geometry) = self.isle.space.output_geometry(&output) else {
            return;
        };
        self.release_osk_key();
        self.close_accents();
        self.isle.osk.more = false;
        let (x, y) = self.isle.osk_origin(&output, false);
        let at = self.isle.seat.get_pointer().unwrap().current_location();
        let origin = geometry.loc.to_f64() + Point::from((x as f64, y as f64));
        self.isle.osk.drag = Some(at - origin);
        self.push_osk();
    }

    /// While the panel is dragged it follows the pointer onto any screen; true when it took
    /// the motion.
    pub fn osk_drag_to(&mut self, at: Point<f64, Logical>) -> bool {
        let Some(grab) = self.isle.osk.drag else {
            return false;
        };
        let Some(from) = self.isle.osk.output.clone() else {
            self.isle.osk.drag = None;
            return false;
        };
        let to = self.isle.space.output_under(at).next().cloned().unwrap_or_else(|| from.clone());
        if let Some(geometry) = self.isle.space.output_geometry(&to) {
            let theme = self.isle.shell.theme();
            let function = self.isle.settings.keyboard.show_function_keys;
            let screen = (geometry.size.w as f32, geometry.size.h as f32);
            let home = isle_shell::osk::panel_origin(theme, screen, function, (0.0, 0.0));
            let want = at - grab - geometry.loc.to_f64();
            let offset = (want.x as f32 - home.0, want.y as f32 - home.1);
            let (x, y) = isle_shell::osk::panel_origin(theme, screen, function, offset);
            self.isle.osk.offset = (x - home.0, y - home.1);
        }
        if to != from {
            info!(output = to.name(), "on-screen keyboard dragged");
            self.isle.shell.set_open_on("keyboard", &from, false);
            self.isle.osk.output = Some(to.clone());
            self.isle.shell.set_open_on("keyboard", &to, true);
        }
        self.push_osk();
        self.dispatch_shell();
        let pointer = self.isle.seat.get_pointer().unwrap();
        pointer.motion(
            self,
            None,
            &smithay::input::pointer::MotionEvent {
                location: at,
                serial: smithay::utils::SERIAL_COUNTER.next_serial(),
                time: InputTime::now(),
            },
        );
        pointer.frame(self);
        self.isle.queue_redraw_all();
        true
    }

    fn save_osk_offset(&mut self) {
        let (x, y) = self.isle.osk.offset;
        if let Some(saver) = &self.isle.osk.saver {
            saver.save(isle_state::domains::Keyboard { x: x.round() as i32, y: y.round() as i32 });
        }
    }

    /// The panel turns solid or glass as full screen, Game Mode and Reduce Transparency change.
    pub fn osk_refresh_solid(&mut self) {
        if self.isle.osk.output.is_some() && self.isle.osk_solid() != self.isle.osk.solid {
            self.push_osk();
            self.isle.queue_redraw_all();
        }
    }

    /// Locking hides the session's keyboard; unlocking shows it again.
    pub fn osk_locked(&mut self, locked: bool) {
        self.release_osk_key();
        self.close_accents();
        self.isle.osk.word.reset();
        if let Some(output) = self.isle.osk.output.clone() {
            self.isle.shell.set_open_on("keyboard", &output, !locked);
            if !locked {
                self.push_osk();
            }
        }
        self.show_latches();
    }

    /// The lock's keyboard shown or hidden from its button.
    pub fn set_lock_osk(&mut self, on: bool) {
        self.release_osk_key();
        self.close_accents();
        self.isle.osk.on_lock = on && self.isle.settings.keyboard.keyboard_on_lock_screen;
        self.ensure_osk_device();
        self.refresh_lock_face();
    }

    /// The lock's keyboard is open on the face's screen while it shows and the face is awake.
    pub(crate) fn sync_lock_osk(&mut self) {
        let face = &self.isle.lock.face;
        let output = self.isle.lock_osk_output();
        let want = self.isle.lock.locked
            && self.isle.osk.on_lock
            && face.awake
            && !face.minimal_on
            && self.isle.settings.keyboard.keyboard_on_lock_screen;
        for o in self.isle.space.outputs().cloned().collect::<Vec<_>>() {
            let open = want && Some(&o) == output.as_ref();
            if self.isle.shell.is_open_on("lock-keyboard", &o) != open {
                self.isle.shell.set_open_on("lock-keyboard", &o, open);
            }
        }
        if want {
            self.push_osk();
        }
    }
}

impl crate::state::Isle {
    /// The screen the lock's face, and so its keyboard, is on.
    pub fn lock_osk_output(&self) -> Option<Output> {
        let name = self.lock.face.output.as_ref()?;
        self.space.outputs().find(|o| &o.name() == name).cloned()
    }
}

#[cfg(feature = "test-hooks")]
impl State {
    pub fn osk_json(&mut self) -> String {
        use isle_keys::osk::Kind;
        let panel = |state: &mut State, name: &str, output: Option<Output>, plate: bool| {
            let output = output?;
            let frame = if plate {
                state.isle.lock_osk_surface.frame(&output.name())
            } else {
                state.isle.osk_surface.frame(&output.name())
            }?;
            let geometry = state.isle.space.output_geometry(&output)?;
            let theme = state.isle.shell.theme().clone();
            let left = geometry.loc.x as f32 + frame.origin.0;
            let top = geometry.loc.y as f32 + frame.origin.1;
            let (width, height) = isle_shell::osk::panel_size(&theme, frame.shape.function_row);
            let keys: Vec<serde_json::Value> = isle_shell::osk::place(&theme, frame.shape)
                .into_iter()
                .map(|p| {
                    let (kind, code) = match p.kind {
                        Kind::Char(code) => ("char", code),
                        Kind::Named(code, _) => ("named", code),
                        Kind::Modifier(role) => ("modifier", role as u32),
                        Kind::Globe => ("globe", 0),
                    };
                    serde_json::json!({
                        "kind": kind,
                        "code": code,
                        "name": isle_shell::osk::key_name(p.kind, &frame),
                        "x": left + p.x + p.w / 2.0,
                        "y": top + p.y + p.h / 2.0,
                    })
                })
                .collect();
            Some(serde_json::json!({
                "open": state.isle.shell.is_open_on(name, &output),
                "output": output.name(),
                "left": left,
                "top": top,
                "width": width,
                "height": height,
                "solid": frame.solid,
                "keys": keys,
                "suggestions": frame.suggestions,
                "note": frame.note,
                "latched": frame.latched.iter().map(|(r, l)| format!("{r:?}{}", if *l { " locked" } else { "" })).collect::<Vec<_>>(),
                "pressed": frame.pressed,
                "accents": frame.accents.as_ref().map(|a| a.forms.clone()),
                "accent_hover": frame.accents.as_ref().and_then(|a| a.hover),
                "accent_cells": state
                    .osk_accent_cells()
                    .iter()
                    .map(|c| [c.x + c.w / 2.0, c.y + c.h / 2.0])
                    .collect::<Vec<_>>(),
                "more": frame.more,
                "function_row": frame.shape.function_row,
                "globe": frame.shape.globe,
                "word": state.isle.osk.word.word(),
            }))
        };
        let session = self.isle.osk.output.clone();
        let lock = self.isle.lock_osk_output().filter(|_| self.isle.osk.on_lock);
        let session = panel(self, "keyboard", session, false);
        let lock = panel(self, "lock-keyboard", lock, true);
        serde_json::json!({ "session": session, "lock": lock }).to_string()
    }
}
