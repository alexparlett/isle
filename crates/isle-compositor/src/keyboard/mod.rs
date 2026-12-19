//! Keyboards: each by its name with its profile and keymap, the seat's keymap following the
//! keyboard that types, and the PC swap of Alt and Super. Clients' virtual keyboards are
//! keyboards too.

pub mod games;
pub mod inhibit;
pub mod inject;

use std::collections::HashMap;

use isle_keys::{
    engine::{Ctx, Engine, Out, Stroke},
    keyinfo::KeyInfo,
    keymap::{Iso, KeymapSpec, Layouts, MacVariants},
    profile::Profile,
    tables::{TableError, Tables},
};
use isle_settings::schema::{KeyboardModel, KeyboardProfile};
use smithay::{
    backend::input::{InputTime, KeyState},
    input::keyboard::{FilterResult, Keycode},
    utils::{SERIAL_COUNTER, Serial},
};
use tracing::{info, warn};

use crate::{
    binds::{Action, Bound},
    focus::Focus,
    state::State,
    worker::Event,
};

const KEY_LEFTALT: u32 = 56;
const KEY_LEFTMETA: u32 = 125;

/// Keys Isle sends itself, from the shell's surfaces.
pub const ISLE_DEVICE: &str = "isle";

/// Isle's own apps take Cmd natively and are never translated (`apps.md` Conventions 12).
const OWN_APPS: &str = "io.github.alexparlett.Isle.*";

pub struct Device {
    pub id: String,
    pub name: String,
    /// A profile the backend knows better than the name: a nested session's keys arrive as
    /// the host already made them.
    pub hint: Option<Profile>,
    pub profile: Profile,
    pub guessed: bool,
    pub swap: bool,
    pub spec: KeymapSpec,
    /// Has letter keys: power buttons and the like report as keyboards too.
    pub typing: bool,
    /// What the Keychron receiver it comes through has paired: a mouse's key node is no keyboard.
    pub keychron: Option<isle_keychron::protocol::Kind>,
    /// A client's virtual keyboard, and the keymap its codes are in.
    pub client: Option<Virtual>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Virtual {
    /// The seat's: the codes are evdev codes, as a physical keyboard's.
    SeatKeymap,
    /// The client's own, whose codes mean only what it says; never translated.
    OwnKeymap,
}

#[derive(Default)]
pub struct Keyboards {
    pub devices: Vec<Device>,
    mac: Option<MacVariants>,
    /// Compiled keymaps as text with what they say of each key, by spec; `None` for a spec
    /// XKB refused.
    keymaps: HashMap<KeymapSpec, Option<(String, KeyInfo)>>,
    /// The spec the seat's keymap was made from.
    pub active: Option<KeymapSpec>,
    /// Whether the seat has had a keymap of Isle's, so Num Lock starts from the settings once.
    started: bool,
    /// The keyboard that typed last.
    last: Option<String>,
    /// Keys held, by device and evdev code, with the code after the swap.
    held: HashMap<(String, u32), u32>,
    pub engine: Engine,
    /// The system's layout, read once at start.
    pub system: Layouts,
    /// The shipped translation tables with the user's over them.
    tables: Option<Tables>,
    /// Why the user's tables are not in force, when they are not.
    pub tables_error: Option<TableError>,
}

impl Keyboards {
    fn mac(&mut self) -> &MacVariants {
        self.mac.get_or_insert_with(MacVariants::load)
    }

    pub fn get(&self, id: &str) -> Option<&Device> {
        self.devices.iter().find(|d| d.id == id)
    }

    fn compiled(&mut self, spec: &KeymapSpec) -> Option<&(String, KeyInfo)> {
        self.keymaps
            .entry(spec.clone())
            .or_insert_with(|| {
                let context = isle_keys::xkb::Context::new(isle_keys::xkb::CONTEXT_NO_FLAGS);
                let Some(keymap) = spec.compile(&context) else {
                    warn!(keymap = spec.describe(), "XKB does not know this keymap");
                    return None;
                };
                let text = keymap.get_as_string(isle_keys::xkb::KEYMAP_FORMAT_TEXT_V1);
                Some((text, KeyInfo::new(&keymap)))
            })
            .as_ref()
    }

    pub fn set_tables(&mut self, loaded: Result<Tables, TableError>) {
        match loaded {
            Ok(tables) => {
                self.tables = Some(tables);
                self.tables_error = None;
            }
            Err(err) => {
                warn!("translation.kdl rejected, the last good tables stay: {err}");
                self.tables_error = Some(err);
            }
        }
    }

    /// The keyboard that typed last.
    pub fn last_device(&self) -> Option<&Device> {
        self.last.as_ref().and_then(|id| self.get(id))
    }

    /// The profile of the keyboard that typed last; Mac before any has.
    pub fn last_profile(&self) -> Profile {
        self.last
            .as_ref()
            .and_then(|id| self.get(id))
            .map_or(Profile::Mac, |d| d.profile)
    }

    pub fn tables(&mut self) -> &Tables {
        self.tables.get_or_insert_with(Tables::shipped)
    }

    /// Runs `f` with the engine and a context over the seat's keymap and the rules of the
    /// app known by `names`.
    pub fn with_engine<R>(
        &mut self,
        translate: bool,
        names: &[&str],
        f: impl FnOnce(&mut Engine, &Ctx) -> R,
    ) -> R {
        static EMPTY: std::sync::OnceLock<KeyInfo> = std::sync::OnceLock::new();
        let option_level3 = self
            .last
            .as_ref()
            .and_then(|id| self.devices.iter().find(|d| &d.id == id))
            .is_some_and(|d| d.profile == Profile::Mac);
        let tables = self.tables.get_or_insert_with(Tables::shipped);
        let keys = self
            .active
            .as_ref()
            .and_then(|spec| self.keymaps.get(spec))
            .and_then(|c| c.as_ref())
            .map(|(_, info)| info)
            .unwrap_or_else(|| EMPTY.get_or_init(KeyInfo::default));
        let app = tables.for_app(names);
        let ctx = Ctx {
            keys,
            translate,
            option_level3,
            rules: &app.rules,
        };
        f(&mut self.engine, &ctx)
    }
}

impl State {
    /// The settings' layouts, or the system's when they name none.
    pub fn layouts(&self) -> Layouts {
        let k = &self.isle.settings.keyboard;
        if k.layouts.is_empty() {
            return self.isle.keyboards.system.clone();
        }
        Layouts {
            layouts: k.layouts.clone(),
            variants: k.variants.clone(),
            options: k.options.clone(),
        }
    }

    /// The profile, guess, swap and keymap a keyboard of this name takes from the settings.
    fn resolve_keyboard(
        &mut self,
        name: &str,
        hint: Option<Profile>,
    ) -> (Profile, bool, bool, KeymapSpec) {
        let config = self
            .isle
            .settings
            .keyboard_device
            .get(name)
            .cloned()
            .unwrap_or_default();
        let (profile, guessed) = match config.profile {
            // The on-screen keyboard is a Mac keyboard whatever the settings say (P20f choice 2).
            _ if name == crate::osk::NAME => (Profile::Mac, false),
            KeyboardProfile::Mac => (Profile::Mac, false),
            KeyboardProfile::Pc => (Profile::Pc, false),
            KeyboardProfile::Auto => (hint.unwrap_or_else(|| Profile::guess(name)), true),
        };
        let iso = match config.model {
            KeyboardModel::Auto => Iso::Guess,
            KeyboardModel::Iso => Iso::Iso,
            KeyboardModel::Ansi => Iso::Ansi,
        };
        let layouts = self.layouts();
        let mac = self.isle.keyboards.mac().clone();
        let spec = KeymapSpec::resolve(&layouts, profile, iso, &mac);
        let swap = profile == Profile::Pc && config.swap_alt_super;
        (profile, guessed, swap, spec)
    }

    /// A keyboard has appeared; known ones are left as they are.
    pub fn keyboard_added(&mut self, id: &str, name: &str, hint: Option<Profile>) {
        if self.isle.keyboards.get(id).is_some() {
            return;
        }
        let found = self.keychron_keyboard(id);
        let name = found.as_ref().map_or(name, |f| f.0.as_str());
        let hint = hint.or(found.as_ref().and_then(|f| f.2));
        let (profile, guessed, swap, spec) = self.resolve_keyboard(name, hint);
        info!(
            id,
            name,
            profile = profile.name(),
            guessed,
            swap,
            keymap = spec.describe(),
            "keyboard"
        );
        // Compiled now, so the first key does not wait for XKB.
        self.isle.keyboards.compiled(&spec);
        self.isle.keyboards.devices.push(Device {
            id: id.to_owned(),
            name: name.to_owned(),
            hint,
            profile,
            guessed,
            swap,
            spec,
            typing: true,
            client: None,
            keychron: found.as_ref().map(|f| f.1),
        });
        self.isle.notify(Event::KeyboardsChanged);
    }

    /// A client's virtual keyboard has its keymap: its own, or the seat's when `None`.
    pub fn virtual_keyboard_added(&mut self, id: &str, keymap: Option<std::sync::Arc<str>>) {
        let (client, spec) = match keymap {
            Some(text) => (Virtual::OwnKeymap, KeymapSpec::from_text(text)),
            None => (Virtual::SeatKeymap, self.seat_spec()),
        };
        info!(id, ?client, "virtual keyboard");
        self.isle.keyboards.compiled(&spec);
        let profile = self.isle.keyboards.last_profile();
        self.isle.keyboards.devices.push(Device {
            id: id.to_owned(),
            name: "virtual keyboard".to_owned(),
            hint: None,
            profile,
            guessed: false,
            swap: false,
            spec,
            typing: false,
            client: Some(client),
            keychron: None,
        });
    }

    /// A client's virtual keyboard has a new keymap; it is in force from its next press.
    pub fn virtual_keymap_changed(&mut self, id: &str, keymap: Option<std::sync::Arc<str>>) {
        self.virtual_keyboard_removed(id);
        self.virtual_keyboard_added(id, keymap);
    }

    /// A client's virtual keyboard is gone; the seat takes Isle's keymap back.
    pub fn virtual_keyboard_removed(&mut self, id: &str) {
        let Some(device) = self.isle.keyboards.get(id) else {
            return;
        };
        let spec = device.spec.clone();
        self.isle.keyboards.devices.retain(|d| d.id != id);
        if spec.text.is_some() {
            self.isle.keyboards.keymaps.remove(&spec);
        }
        let keyboard = self.isle.seat.get_keyboard().unwrap();
        if self.isle.keyboards.active.as_ref() == Some(&spec) && keyboard.pressed_keys().is_empty() {
            self.restore_seat_keymap();
        }
    }

    /// A key from a client's virtual keyboard: as a device's, but never slowed by Slow Keys,
    /// whose delay would drop a client's press and release sent together.
    pub fn on_virtual_key(&mut self, id: &str, code: u32, key_state: KeyState, time: InputTime) {
        if key_state == KeyState::Pressed && self.idle_activity() {
            self.isle.swallowed.insert((id.to_owned(), code));
            return;
        }
        self.key_from_device(id, "virtual keyboard", code, key_state, time);
    }

    pub fn keyboard_removed(&mut self, id: &str) {
        if self.isle.keyboards.last.as_deref() == Some(id) {
            self.end_held_chord();
        }
        let before = self.isle.keyboards.devices.len();
        self.isle.keyboards.devices.retain(|d| d.id != id);
        if self.isle.keyboards.devices.len() != before {
            self.isle.notify(Event::KeyboardsChanged);
        }
    }

    /// Puts the keyboard settings in force: each keyboard's profile and keymap again, the
    /// seat's keymap, the repeat.
    /// The name, kind and switch of the Keychron device an input node comes through.
    fn keychron_keyboard(&self, id: &str) -> Option<(String, isle_keychron::protocol::Kind, Option<Profile>)> {
        let p = self.isle.keychron_node(id, isle_keychron::protocol::Kind::Keyboard)?;
        let hint = p.mac.map(|mac| if mac { Profile::Mac } else { Profile::Pc });
        Some((p.name.clone(), p.kind, hint))
    }

    /// Gives keyboards behind Keychron receivers their device's name, kind and switch.
    pub fn keychron_keyboards(&mut self) {
        let found: Vec<(usize, (String, isle_keychron::protocol::Kind, Option<Profile>))> = self
            .isle
            .keyboards
            .devices
            .iter()
            .enumerate()
            .filter(|(_, d)| d.client.is_none())
            .filter_map(|(i, d)| Some((i, self.keychron_keyboard(&d.id)?)))
            .collect();
        let mut changed = false;
        for (i, (name, kind, hint)) in found {
            let device = &mut self.isle.keyboards.devices[i];
            let hint = hint.or(device.hint);
            if device.name != name || device.keychron != Some(kind) || device.hint != hint {
                (device.name, device.keychron, device.hint) = (name, Some(kind), hint);
                changed = true;
            }
        }
        if changed {
            self.apply_keyboard_settings();
        }
    }

    pub fn apply_keyboard_settings(&mut self) {
        self.isle.keyboards.keymaps.clear();
        let devices: Vec<(String, Option<Profile>)> = self
            .isle
            .keyboards
            .devices
            .iter()
            .map(|d| (d.name.clone(), d.hint))
            .collect();
        for (i, (name, hint)) in devices.into_iter().enumerate() {
            if self.isle.keyboards.devices[i].client.is_some() {
                continue;
            }
            let (profile, guessed, swap, spec) = self.resolve_keyboard(&name, hint);
            let device = &mut self.isle.keyboards.devices[i];
            device.profile = profile;
            device.guessed = guessed;
            device.swap = swap;
            device.spec = spec;
        }
        self.isle.keyboards.active = None;
        self.restore_seat_keymap();
        let seat = self.seat_spec();
        for device in &mut self.isle.keyboards.devices {
            if device.client == Some(Virtual::SeatKeymap) {
                device.spec = seat.clone();
            }
        }
        self.isle
            .keyboards
            .engine
            .set_sticky(self.isle.settings.keyboard.sticky_keys);
        self.show_latches();
        let keyboard = &self.isle.settings.keyboard;
        self.isle
            .seat
            .get_keyboard()
            .unwrap()
            .change_repeat_info(keyboard.repeat_rate, keyboard.repeat_delay);
        self.isle.notify(Event::KeyboardsChanged);
    }

    /// Isle's keymap for the seat: the keyboard that typed last, else a PC keyboard's.
    fn seat_spec(&mut self) -> KeymapSpec {
        let last = self.isle.keyboards.last.clone();
        last.and_then(|id| self.isle.keyboards.get(&id).map(|d| d.spec.clone()))
            .unwrap_or_else(|| {
                let mac = self.isle.keyboards.mac().clone();
                KeymapSpec::resolve(&self.layouts(), Profile::Pc, Iso::Guess, &mac)
            })
    }

    /// Gives the seat back Isle's keymap.
    pub fn restore_seat_keymap(&mut self) {
        let spec = self.seat_spec();
        self.set_seat_keymap(&spec);
    }

    /// Gives the seat the keymap of `spec`, keeping Caps Lock and Num Lock as they were; the
    /// first keymap takes Num Lock from the settings.
    fn set_seat_keymap(&mut self, spec: &KeymapSpec) -> bool {
        if self.isle.keyboards.active.as_ref() == Some(spec) {
            return true;
        }
        let Some(text) = self
            .isle
            .keyboards
            .compiled(spec)
            .map(|(text, _)| text.clone())
        else {
            return false;
        };
        let keyboard = self.isle.seat.get_keyboard().unwrap();
        let before = keyboard.modifier_state();
        let first = self.isle.keyboards.active.is_none() && !self.isle.keyboards.started;
        if let Err(err) = keyboard.set_keymap_from_string(self, text) {
            warn!(?err, keymap = spec.describe(), "the seat refused a keymap");
            return false;
        }
        let (caps, num) = if first {
            (false, self.isle.settings.keyboard.numlock)
        } else {
            (before.caps_lock, before.num_lock)
        };
        self.isle.keyboards.started = true;
        let mut mods = keyboard.modifier_state();
        if mods.caps_lock != caps || mods.num_lock != num {
            mods.caps_lock = caps;
            mods.num_lock = num;
            keyboard.set_modifier_state(mods);
            keyboard.advertise_modifier_state(self);
        }
        self.isle.keyboards.active = Some(spec.clone());
        true
    }

    /// A key from a keyboard by its backend id: the swap, the seat's keymap following the
    /// keyboard, then the key.
    /// A key from a keyboard, through Slow Keys first: with a delay set, a key counts only
    /// once held that long.
    pub fn on_device_key(
        &mut self,
        id: &str,
        name: &str,
        code: u32,
        key_state: KeyState,
        time: InputTime,
    ) {
        use smithay::reexports::calloop::timer::{TimeoutAction, Timer};
        let delay = self.isle.settings.keyboard.slow_keys;
        let key = (id.to_owned(), code);
        // A key that wakes dark screens is not typed, and neither is its release.
        if key_state == KeyState::Pressed && self.idle_activity() {
            self.isle.swallowed.insert(key);
            return;
        }
        match key_state {
            KeyState::Pressed if delay > 0 => {
                let (id_owned, name_owned) = (id.to_owned(), name.to_owned());
                let timer = Timer::from_duration(std::time::Duration::from_millis(delay as u64));
                let token = self
                    .isle
                    .loop_handle
                    .insert_source(timer, move |_, _, state| {
                        let key = (id_owned.clone(), code);
                        state.isle.slow_pending.remove(&key);
                        state.isle.slow_accepted.insert(key);
                        state.key_from_device(
                            &id_owned,
                            &name_owned,
                            code,
                            KeyState::Pressed,
                            InputTime::now(),
                        );
                        TimeoutAction::Drop
                    });
                if let Ok(token) = token {
                    self.isle.slow_pending.insert(key, token);
                }
                return;
            }
            KeyState::Released => {
                if let Some(token) = self.isle.slow_pending.remove(&key) {
                    self.isle.loop_handle.remove(token);
                    return;
                }
                self.isle.slow_accepted.remove(&key);
            }
            KeyState::Pressed => {}
        }
        self.key_from_device(id, name, code, key_state, time);
    }

    pub(crate) fn key_from_device(
        &mut self,
        id: &str,
        name: &str,
        code: u32,
        key_state: KeyState,
        time: InputTime,
    ) {
        if self.isle.keyboards.get(id).is_none() {
            let hint =
                matches!(self.backend, crate::backend::Backend::Winit(_)).then_some(Profile::Mac);
            self.keyboard_added(id, name, hint);
        }
        let key = (id.to_owned(), code);
        let (client, spec) = {
            let device = self.isle.keyboards.get(id).unwrap();
            (device.client, device.spec.clone())
        };
        // A keymap changes only with nothing held, so no key is released under one it was not
        // pressed in; it changes before Isle reads the key, which is in this keymap.
        if key_state == KeyState::Pressed
            && self.isle.keyboards.active.as_ref() != Some(&spec)
            && self.isle.seat.get_keyboard().unwrap().pressed_keys().is_empty()
        {
            self.set_seat_keymap(&spec);
        }
        let own_keymap = client == Some(Virtual::OwnKeymap);
        // The modes below name keys by evdev code; a client's own keymap reaches them by keysym.
        let named = if own_keymap { self.standard_code(code) } else { code };
        // The pick and the toolbar take every key but the modifiers, which the engine keeps
        // count of.
        let modifier = (self.picking() || self.isle.toolbar.is_some())
            && !matches!(
                self.isle
                    .keyboards
                    .with_engine(false, &[], |_, ctx| ctx.keys.role(code)),
                isle_keys::keyinfo::Role::Key
            );
        if modifier {
            self.isle
                .loop_handle
                .insert_idle(|state| state.pick_modifiers_changed());
        } else if self.isle.toolbar.is_some() && key_state == KeyState::Pressed {
            self.isle.swallowed.insert(key);
            self.toolbar_key(named);
            return;
        } else if self.picking() {
            match key_state {
                KeyState::Pressed => {
                    self.isle.swallowed.insert(key);
                    self.pick_key(named, true);
                    return;
                }
                KeyState::Released if self.isle.swallowed.remove(&key) => {
                    self.pick_key(named, false);
                    return;
                }
                KeyState::Released => {}
            }
        }
        match key_state {
            // Escape ends a drag with a cancel to its source (P20a choice 22).
            KeyState::Pressed if self.isle.dnd_on && named == 1 => {
                self.isle.swallowed.insert(key);
                let pointer = self.isle.seat.get_pointer().unwrap();
                pointer.unset_grab(self, smithay::utils::SERIAL_COUNTER.next_serial(), InputTime::now());
                return;
            }
            KeyState::Pressed if self.isle.switcher.is_some() && {
                let (role, sym) =
                    self.isle.keyboards.with_engine(false, &[], |_, ctx| (ctx.keys.role(code), ctx.keys.sym(code)));
                self.switcher_key(role, sym)
            } =>
            {
                self.isle.swallowed.insert(key);
                return;
            }
            KeyState::Pressed if self.share_tab_key(named) => {
                self.isle.swallowed.insert(key);
                return;
            }
            KeyState::Pressed if self.mission_key_pressed(code) => {
                self.isle.swallowed.insert(key);
                return;
            }
            KeyState::Pressed if self.dashboard_key(code) => {
                self.isle.swallowed.insert(key);
                return;
            }
            KeyState::Pressed if self.isle.spotlight.open() && self.spotlight_key(code) => {
                self.isle.swallowed.insert(key);
                return;
            }
            KeyState::Pressed if self.isle.autofill.open.is_some() && {
                // A chord is a shortcut, not typing.
                let mods = self.held_mods();
                !(mods.cmd || mods.ctrl || mods.option)
            } && {
                let (role, sym) =
                    self.isle.keyboards.with_engine(false, &[], |_, ctx| (ctx.keys.role(code), ctx.keys.sym(code)));
                matches!(role, isle_keys::keyinfo::Role::Key)
                    && sym.is_some_and(|s| !s.is_modifier_key() && self.autofill_key(s.raw()))
            } =>
            {
                self.isle.swallowed.insert(key);
                return;
            }
            KeyState::Pressed if self.isle.bar.keyboard_move.is_some() && self.keyboard_move_key(named) => {
                self.isle.swallowed.insert(key);
                return;
            }
            KeyState::Pressed if named == 1 && self.top_edge_escape() => {
                self.isle.swallowed.insert(key);
                return;
            }
            KeyState::Pressed if client.is_none() && self.record_keyboard(name, code) => {
                self.isle.swallowed.insert(key);
                return;
            }
            KeyState::Pressed if self.isle.lock.locked && self.isle.lock.field_focused && {
                let sym = self.isle.keyboards.with_engine(false, &[], |_, ctx| ctx.keys.sym(code));
                let mods = self.held_mods();
                match sym.and_then(|sym| self.field_key(sym, mods).map(|r| (sym, r))) {
                    Some((sym, repeats)) => {
                        if repeats {
                            self.start_field_repeat(code, sym, mods);
                        }
                        true
                    }
                    None => false,
                }
            } =>
            {
                self.isle.swallowed.insert(key);
                self.lock_activity();
                return;
            }
            // logind leaves the power key to Isle, which holds its inhibitor.
            KeyState::Pressed if named == KEY_POWER => {
                self.isle.swallowed.insert(key);
                self.power_key();
                return;
            }
            KeyState::Released if self.isle.swallowed.remove(&key) => {
                if self.isle.repeat.as_ref().is_some_and(|(held, _)| *held == code) {
                    self.stop_repeat();
                }
                self.spotlight_key_released(code);
                return;
            }
            _ => {}
        }
        if key_state == KeyState::Pressed {
            self.lock_activity();
        }
        let game = self.focus_is_game();
        // A game gets the keys as labelled (B30).
        let swap = self.isle.keyboards.get(id).unwrap().swap && !game;
        let sent = match key_state {
            KeyState::Pressed => {
                let sent = if swap { swapped(code) } else { code };
                self.isle.keyboards.held.insert((id.to_owned(), code), sent);
                // A virtual keyboard never takes the seat: Isle's keymap comes back after it.
                if client.is_none() {
                    self.isle.keyboards.last = Some(id.to_owned());
                }
                sent
            }
            KeyState::Released => self
                .isle
                .keyboards
                .held
                .remove(&(id.to_owned(), code))
                .unwrap_or(code),
        };
        let translate = self.translating() && !own_keymap;
        let names = self.focus_names();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let bindings = &self.isle.bindings;
        let recording = matches!(self.isle.recording, Some(inject::Recording::Chord(_)));
        let inhibited = self.inhibited();
        let locked = self.isle.lock.locked;
        let bind = |chord| {
            if recording {
                return Some(Bound {
                    action: Action::Recorded(chord),
                    shortcut: None,
                    mods: chord.mods,
                });
            }
            let bound = bindings.lookup(chord)?;
            // While locked only the keys marked for it act, and the kernel's VT keys.
            if locked {
                let acts = matches!(bound.action, Action::SwitchVt(_))
                    || bound.shortcut.is_some_and(|s| s.locked);
                return acts.then_some(bound);
            }
            let Some(shortcut) = bound.shortcut else {
                // The VT keys and the desktop numbers: the kernel's keys always act.
                return (!inhibited && !game || matches!(bound.action, Action::SwitchVt(_)))
                    .then_some(bound);
            };
            // The media keys are not input: no game or inhibitor keeps them (B121).
            if shortcut.media && isle_keys::chord::is_media_key(chord.sym) {
                return Some(bound);
            }
            let escape = shortcut.id == "take-keys-back";
            match (inhibited, game) {
                (false, false) => Some(bound),
                // Over a game only the escape set acts, inhibitor or not (B30).
                (_, true) => (shortcut.escape || (escape && inhibited)).then_some(bound),
                (true, false) => escape.then_some(bound),
            }
        };
        let outs =
            self.isle
                .keyboards
                .with_engine(translate, &names, |engine, ctx| match key_state {
                    KeyState::Pressed => engine.press(sent, ctx, bind),
                    KeyState::Released => engine.release(sent, ctx),
                });
        match key_state {
            KeyState::Pressed => {
                for out in &outs {
                    if let Out::Action(bound) = out
                        && let Some(shortcut) = bound.shortcut
                    {
                        if shortcut.repeats {
                            self.start_repeat(sent, bound.action);
                        }
                        if shortcut.holds {
                            self.isle.held_chord = Some((shortcut.id, bound.mods));
                            self.isle.keyboards.engine.keep_latched();
                        }
                    }
                }
            }
            KeyState::Released => {
                if self
                    .isle
                    .repeat
                    .as_ref()
                    .is_some_and(|(code, _)| *code == sent)
                {
                    self.stop_repeat();
                }
            }
        }
        self.emit(outs, time);
        if key_state == KeyState::Released {
            self.check_held_chord();
            if self.isle.keyboards.engine.take_sticky_toggle()
                && self.isle.settings.keyboard.sticky_keys_shortcut
            {
                self.toggle_sticky_keys();
            }
        }
        self.show_latches();
        self.update_bar_option();
        if id != crate::osk::DEVICE && key_state == KeyState::Pressed {
            self.isle.osk.word.reset();
        }
        self.osk_changed();
    }

    /// Sticky Keys' latched modifiers on the island, and the alert sound for one just set.
    pub fn show_latches(&mut self) {
        use isle_keys::keyinfo::Role;
        use isle_shell::island::model::{Latch, ModKey};
        if self.isle.keyboards.engine.take_latch_set() && self.isle.settings.keyboard.sticky_keys_beep {
            self.isle.play_alert();
        }
        let latched = self
            .isle
            .keyboards
            .engine
            .latches()
            .filter_map(|(role, locked)| {
                let key = match role {
                    Role::Ctrl => ModKey::Ctrl,
                    Role::Option => ModKey::Option,
                    Role::Shift => ModKey::Shift,
                    Role::Cmd => ModKey::Cmd,
                    Role::Level3 | Role::Key => return None,
                };
                Some(Latch { key, locked })
            })
            .collect();
        // The open keyboard draws its own latches (P20f choice 19).
        let latched = if self.isle.osk.output.is_some() { Vec::new() } else { latched };
        if self.isle.island.model.set_latched(latched) {
            self.isle.refresh_island();
        }
    }

    /// The evdev code of the named key `code` types in the active keymap, or 0 for any other.
    fn standard_code(&mut self, code: u32) -> u32 {
        use isle_keys::xkb::keysyms;
        let sym = self
            .isle
            .keyboards
            .with_engine(false, &[], |_, ctx| ctx.keys.sym(code));
        match sym.map(|s| s.raw()) {
            Some(keysyms::KEY_Escape) => 1,
            Some(keysyms::KEY_Tab) => 15,
            Some(keysyms::KEY_Return) => 28,
            Some(keysyms::KEY_space) => 57,
            Some(keysyms::KEY_KP_Enter) => 96,
            Some(keysyms::KEY_Up) => 103,
            Some(keysyms::KEY_Left) => 105,
            Some(keysyms::KEY_Right) => 106,
            Some(keysyms::KEY_Down) => 108,
            Some(keysyms::KEY_XF86PowerOff) => KEY_POWER,
            _ => 0,
        }
    }

    /// Shift pressed five times: Sticky Keys on or off, written to the settings, said on the
    /// island and with the alert sound.
    fn toggle_sticky_keys(&mut self) {
        let on = !self.isle.settings.keyboard.sticky_keys;
        info!(on, "Sticky Keys from Shift pressed five times");
        self.isle
            .osd_line("keyboard", if on { "Sticky Keys On" } else { "Sticky Keys Off" });
        self.isle.play_alert();
        let (Some(worker), Some(store), Some(to_loop)) = (
            self.isle.worker.clone(),
            self.isle.settings_store.clone(),
            self.isle.to_loop.clone(),
        ) else {
            return;
        };
        let events = self.isle.events.clone();
        worker.spawn(async move {
            let mut store = store.lock().await;
            match store.set("keyboard.sticky-keys", isle_settings::Value::Bool(on)) {
                Ok(keys) => {
                    crate::settings::publish(&to_loop, &events, store.current().clone(), keys)
                }
                Err(err) => warn!(
                    "could not turn Sticky Keys {}: {err}",
                    if on { "on" } else { "off" }
                ),
            }
        });
    }

    /// The keys that held a chord are gone: its hold ends with no commit.
    pub fn end_held_chord(&mut self) {
        self.isle.held_chord = None;
        self.cancel_switcher();
    }

    /// A held chord whose modifiers are let go is told so: the switcher commits then.
    pub(crate) fn check_held_chord(&mut self) {
        let Some((id, mut mods)) = self.isle.held_chord else {
            return;
        };
        // Shift only picks the direction: letting it go keeps the chord held.
        mods.shift = false;
        if self.held_mods().contains(mods) {
            return;
        }
        self.isle.held_chord = None;
        info!(id, "a held chord was released");
        #[cfg(feature = "test-hooks")]
        {
            self.isle.held_releases += 1;
        }
        if matches!(id, "switcher" | "switcher-back") {
            self.switcher_released();
        }
    }

    /// Runs `action` again while `code` is held, after the keyboard's delay and at its rate.
    fn start_repeat(&mut self, code: u32, action: Action) {
        use smithay::reexports::calloop::timer::{TimeoutAction, Timer};
        self.stop_repeat();
        let keyboard = &self.isle.settings.keyboard;
        let delay = std::time::Duration::from_millis(keyboard.repeat_delay as u64);
        let every = std::time::Duration::from_secs_f64(1.0 / keyboard.repeat_rate.max(1) as f64);
        let token =
            self.isle
                .loop_handle
                .insert_source(Timer::from_duration(delay), move |_, _, state| {
                    state.run_action(action);
                    TimeoutAction::ToDuration(every)
                });
        match token {
            Ok(token) => self.isle.repeat = Some((code, token)),
            Err(err) => warn!("could not repeat a shortcut: {err}"),
        }
    }

    /// A field key held: it acts again at the keyboard's repeat delay and rate.
    fn start_field_repeat(
        &mut self,
        code: u32,
        sym: smithay::input::keyboard::Keysym,
        mods: isle_keys::chord::Mods,
    ) {
        use smithay::reexports::calloop::timer::{TimeoutAction, Timer};
        self.stop_repeat();
        let keyboard = &self.isle.settings.keyboard;
        let delay = std::time::Duration::from_millis(keyboard.repeat_delay as u64);
        let every = std::time::Duration::from_secs_f64(1.0 / keyboard.repeat_rate.max(1) as f64);
        let token = self
            .isle
            .loop_handle
            .insert_source(Timer::from_duration(delay), move |_, _, state| {
                match state.field_key(sym, mods) {
                    Some(true) => TimeoutAction::ToDuration(every),
                    _ => {
                        state.isle.repeat = None;
                        TimeoutAction::Drop
                    }
                }
            });
        if let Ok(token) = token {
            self.isle.repeat = Some((code, token));
        }
    }

    fn stop_repeat(&mut self) {
        if let Some((_, token)) = self.isle.repeat.take() {
            self.isle.loop_handle.remove(token);
        }
    }

    /// The seat's next layout, from the layout chord.
    pub fn next_layout(&mut self) {
        let keyboard = self.isle.seat.get_keyboard().unwrap();
        keyboard.with_xkb_state(self, |mut context| context.cycle_next_layout());
        self.isle.notify(Event::KeyboardsChanged);
        self.island_layout();
    }

    /// The names the focused window's app is known by: its desktop id and its app id or X11
    /// class.
    pub fn focus_names(&self) -> Vec<String> {
        let Some(focus) = self
            .isle
            .seat
            .get_keyboard()
            .and_then(|k| k.current_focus())
        else {
            return Vec::new();
        };
        let Some(record) = focus.surface().and_then(|s| self.isle.wm.for_surface(s)) else {
            return Vec::new();
        };
        let (app_id, _) = record.names();
        vec![record.app.clone(), app_id]
    }

    /// Whether keys are translated for what has focus now: not in a game, not for a window
    /// holding the keys, not for an untranslated app.
    pub fn translating(&self) -> bool {
        let keyboard = &self.isle.settings.keyboard;
        if !keyboard.translate || self.focus_is_game() || self.inhibited() {
            return false;
        }
        let names = self.focus_names();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        !keyboard
            .untranslated_apps
            .iter()
            .map(String::as_str)
            .chain([OWN_APPS])
            .any(|p| isle_keys::tables::matches(p, &names))
    }

    /// Sends the focused app strokes once, as its own chord for an action.
    pub fn send_strokes(&mut self, strokes: &[Stroke]) {
        let translate = self.translating();
        let names = self.focus_names();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let outs = self
            .isle
            .keyboards
            .with_engine(translate, &names, |engine, ctx| engine.send(strokes, ctx));
        self.emit(outs, InputTime::now());
    }

    /// The focused main window's app's own chord for the desktop's close or quit; dialogs
    /// are closed by the desktop.
    pub fn delegate(&mut self, quit: bool) -> Option<Vec<Stroke>> {
        let id = self.focused_window()?;
        if self.isle.wm.get(id)?.parent.is_some() {
            return None;
        }
        let names = self.focus_names();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        // Isle's own apps take ⌘Q and ⌘W themselves, to ask first or to close a tab.
        if isle_keys::tables::matches(OWN_APPS, &names) {
            return Stroke::parse(if quit { "Cmd+Q" } else { "Cmd+W" }).map(|s| vec![s]);
        }
        let app = self.isle.keyboards.tables().for_app(&names);
        let strokes = if quit { app.quit } else { app.close };
        strokes.map(<[Stroke]>::to_vec)
    }

    pub fn apply_tables(&mut self, loaded: Result<Tables, TableError>) {
        self.isle.keyboards.set_tables(loaded);
        info!("translation tables reloaded");
        self.isle.notify(Event::KeyboardsChanged);
    }

    /// Sends the engine's keys to the seat, then runs its actions.
    pub fn emit(&mut self, outs: Vec<Out<Bound>>, time: InputTime) {
        let mut actions = Vec::new();
        for out in outs {
            match out {
                Out::Press(code) => self.send_key(code, KeyState::Pressed, time),
                Out::Release(code) => self.send_key(code, KeyState::Released, time),
                Out::Action(bound) => actions.push(bound.action),
            }
        }
        for action in actions {
            self.run_action(action);
        }
    }

    /// One key to the focus, as Isle decided it.
    fn send_key(&mut self, code: u32, key_state: KeyState, time: InputTime) {
        let keyboard = self.isle.seat.get_keyboard().unwrap();
        // While locked the field's keys are the compositor's, never a tree's (choice 6).
        let field = self.isle.lock.locked && self.isle.lock.field_focused;
        let caps = keyboard.modifier_state().caps_lock;
        keyboard.input::<(), _>(
            self,
            Keycode::new(code + 8),
            key_state,
            SERIAL_COUNTER.next_serial(),
            time,
            |state, mods, handle| {
                if field && key_state == KeyState::Pressed && state.lock_key(handle.modified_sym(), mods)
                {
                    FilterResult::Intercept(())
                } else {
                    FilterResult::Forward
                }
            },
        );
        if keyboard.modifier_state().caps_lock != caps {
            self.caps_lock_changed();
        }
    }

    /// Moves keyboard focus. The old focus is sent a release for every key it holds first,
    /// and the new one the modifiers its context implies (B21).
    pub fn focus_keyboard(&mut self, target: Option<Focus>, serial: Serial) {
        let keyboard = self.isle.seat.get_keyboard().unwrap();
        if keyboard.current_focus() == target {
            return;
        }
        if !self.isle.lock_allows(target.as_ref()) {
            return;
        }
        let released: Vec<Out<Bound>> = self.isle.keyboards.engine.unwind();
        self.emit(released, InputTime::now());
        keyboard.set_focus(self, target, serial);
        self.keys_back_on_focus();
        self.osk_focus_changed();
        if matches!(self.isle.recording, Some(inject::Recording::Chord(_))) {
            self.cancel_recording();
        }
        let translate = self.translating();
        let names = self.focus_names();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let pressed = self
            .isle
            .keyboards
            .with_engine(translate, &names, |engine, ctx| engine.resync(ctx));
        self.emit(pressed, InputTime::now());
    }

    /// A pointer button pressed with none down before, or the last one released.
    pub fn keyboard_buttons(&mut self, down: bool) {
        let translate = self.translating();
        let names = self.focus_names();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let outs = self
            .isle
            .keyboards
            .with_engine(translate, &names, |engine, ctx| engine.buttons(down, ctx));
        self.emit(outs, InputTime::now());
    }

    /// The modifiers physically held, Cmd and Option included.
    pub fn held_mods(&self) -> isle_keys::chord::Mods {
        self.isle.keyboards.engine.mods()
    }

    /// The seat's active layout by XKB's name, and Caps Lock and Num Lock.
    pub fn keyboard_status(&mut self) -> (String, bool, bool) {
        let keyboard = self.isle.seat.get_keyboard().unwrap();
        let layout = keyboard.with_xkb_state(self, |context| {
            let xkb = context.xkb().lock().unwrap();
            xkb.layout_name(xkb.active_layout()).to_owned()
        });
        let mods = keyboard.modifier_state();
        (layout, mods.caps_lock, mods.num_lock)
    }

    pub fn keyboard_infos(&self) -> Vec<isle_ipc::KeyboardInfo> {
        let active = self.isle.keyboards.active.as_ref();
        self.isle
            .keyboards
            .devices
            .iter()
            .filter(|d| d.id != ISLE_DEVICE && d.typing)
            .filter(|d| d.keychron != Some(isle_keychron::protocol::Kind::Mouse))
            .map(|d| isle_ipc::KeyboardInfo {
                id: d.id.clone(),
                name: d.name.clone(),
                profile: d.profile.name().to_owned(),
                guessed: d.guessed,
                swap: d.swap,
                layouts: d.spec.describe(),
                model: d.spec.model.clone(),
                remapper: d.name == "xremap",
                active: active == Some(&d.spec),
            })
            // One row per name: settings are kept by name, and one device has several nodes.
            .fold(Vec::<isle_ipc::KeyboardInfo>::new(), |mut list, k| {
                match list.iter_mut().find(|l| l.name == k.name) {
                    Some(l) => l.active |= k.active,
                    None => list.push(k),
                }
                list
            })
    }
}

pub fn tables_path() -> std::path::PathBuf {
    crate::settings::config_dir().join("translation.kdl")
}

/// The shipped tables with the user's file over them, if it has one that reads.
pub fn load_tables(path: &std::path::Path) -> Result<Tables, TableError> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(Tables::shipped().over(Tables::parse(&text)?)),
        Err(_) => Ok(Tables::shipped()),
    }
}

/// Watches the user's tables and reloads them.
pub async fn watch_tables(
    to_loop: crate::worker::ToLoop,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let path = tables_path();
    crate::tokens::watch_file(path.clone(), move || {
        let loaded = load_tables(&path);
        to_loop.post(move |state| state.apply_tables(loaded));
    })
    .await
}

/// The power button's key, which the session chooser takes, or the lock's row.
const KEY_POWER: u32 = 116;

/// Left Alt and left Super traded.
fn swapped(code: u32) -> u32 {
    match code {
        KEY_LEFTALT => KEY_LEFTMETA,
        KEY_LEFTMETA => KEY_LEFTALT,
        other => other,
    }
}
