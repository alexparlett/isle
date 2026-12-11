//! The on-screen keyboard's panel, in the session and on the lock (`p1/surfaces/keyboard-osk.md`).

use std::{cell::RefCell, collections::HashMap, rc::Rc};

use freya::prelude::*;
use freya_embed::AppComponent;
use isle_keys::{
    keyinfo::Role,
    osk::{self, Kind, Named, Shape},
};
use isle_tokens::Theme;
use isle_ui::{Glass, Glyph, colour, shadows, use_theme};
use smithay::utils::{Logical, Rectangle, Size as SSize};

use crate::{
    Here,
    surface::{Action, Actions, Layer, Scope, SurfaceDef},
};

/// The accented forms open above a held letter.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Accents {
    pub code: u32,
    pub forms: Vec<String>,
    pub hover: Option<usize>,
}

/// What the panel shows, from the compositor.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Frame {
    /// The screen's logical size.
    pub screen: (f32, f32),
    /// The panel's top-leading corner on the screen.
    pub origin: (f32, f32),
    /// Drawn solid, with no glass.
    pub solid: bool,
    pub shape: Shape,
    /// Character keys' legends at the level the latched modifiers and Caps Lock give.
    pub legends: HashMap<u32, String>,
    /// Latched modifiers, with whether each is locked.
    pub latched: Vec<(Role, bool)>,
    pub caps: bool,
    /// The key held down, by evdev code.
    pub pressed: Option<u32>,
    pub suggestions: Vec<String>,
    /// Said across the strip in place of suggestions.
    pub note: Option<String>,
    pub accents: Option<Accents>,
    /// More's menu is open.
    pub more: bool,
    /// The layouts, by name, and the active one.
    pub layouts: Vec<String>,
    pub layout: u32,
    /// The other screens it can move to.
    pub displays: Vec<String>,
}

/// From the panel.
#[derive(Clone, Debug, PartialEq)]
pub enum OskAction {
    /// A key pressed, by evdev code; its release is the pointer's.
    Down(u32),
    /// A press on the grip or between keys: the pointer moves the panel until it lets go.
    Grab,
    Latch(Role),
    Globe,
    Suggest(String),
    Close,
    More(bool),
    FunctionKeys,
    Layout(u32),
    MoveTo(String),
    Settings,
}

/// The panel's size, with the function row or without; the lock's is the same.
pub fn panel_size(theme: &Theme, function_row: bool) -> (f32, f32) {
    let t = &theme.tokens;
    let rows = 5.0 * t.size_osk_key_height + 4.0 * t.space_xs;
    let function = if function_row { t.size_control_large + t.space_xs } else { 0.0 };
    let h = t.space_m + t.size_osk_strip + t.space_xs + function + rows + t.space_m;
    (block_width(theme) + 2.0 * t.space_m, h)
}

/// The panel's top-leading corner on a screen `screen` in size: at the bottom centre,
/// `space-xxl` above the edge, moved by `offset` and kept on the screen.
pub fn panel_origin(theme: &Theme, screen: (f32, f32), function_row: bool, offset: (f32, f32)) -> (f32, f32) {
    let (w, h) = panel_size(theme, function_row);
    let x = (screen.0 - w) / 2.0 + offset.0;
    let y = screen.1 - h - theme.tokens.space_xxl + offset.1;
    (x.clamp(0.0, (screen.0 - w).max(0.0)), y.clamp(0.0, (screen.1 - h).max(0.0)))
}

fn pitch(theme: &Theme) -> f32 {
    theme.tokens.size_osk_key + theme.tokens.space_xs
}

/// The key block's width.
pub fn block_width(theme: &Theme) -> f32 {
    osk::ROW_UNITS * pitch(theme) - theme.tokens.space_xs
}

/// One key placed in the panel, relative to the panel's top-leading corner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    pub kind: Kind,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// The accent row over a held key, and each form's cell, relative to the panel's
/// top-leading corner; the row stands above the panel's top when the key is near it.
pub fn accent_cells(theme: &Theme, key: Placed, forms: usize, width: f32) -> (Area, Vec<Area>) {
    let t = &theme.tokens;
    let n = forms as f32;
    let cell = t.size_osk_key;
    let w = n * cell + (n - 1.0).max(0.0) * t.space_xs + 2.0 * t.space_xs;
    let h = t.size_osk_key_height + 2.0 * t.space_xs;
    let x = (key.x + key.w / 2.0 - w / 2.0).clamp(0.0, (width - w).max(0.0));
    let y = key.y - h - t.space_xs;
    let cells = (0..forms)
        .map(|i| Area {
            x: x + t.space_xs + i as f32 * (cell + t.space_xs),
            y: y + t.space_xs,
            w: cell,
            h: t.size_osk_key_height,
        })
        .collect();
    (Area { x, y, w, h }, cells)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Area {
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
}

/// Every key's box.
pub fn place(theme: &Theme, shape: Shape) -> Vec<Placed> {
    let t = &theme.tokens;
    let p = pitch(theme);
    let left = t.space_m;
    let mut y = t.space_m + t.size_osk_strip + t.space_xs;
    let mut out = Vec::new();
    for (r, row) in osk::rows(shape).into_iter().enumerate() {
        let function = shape.function_row && r == 0;
        let h = if function { t.size_control_large } else { t.size_osk_key_height };
        let mut x = left;
        let mut i = 0;
        while i < row.len() {
            let key = row[i];
            if let (Kind::Named(_, Named::Up), Some(down)) = (key.kind, row.get(i + 1)) {
                let half = (h - t.space_xs) / 2.0;
                let w = p - t.space_xs;
                out.push(Placed { kind: key.kind, x, y, w, h: half });
                out.push(Placed { kind: down.kind, x, y: y + half + t.space_xs, w, h: half });
                x += p;
                i += 2;
                continue;
            }
            let w = key.units * p - t.space_xs;
            out.push(Placed { kind: key.kind, x, y, w, h });
            x += key.units * p;
            i += 1;
        }
        y += h + t.space_xs;
    }
    out
}

fn symbol(kind: Kind) -> Option<&'static str> {
    Some(match kind {
        Kind::Named(_, Named::Escape) => "⎋",
        Kind::Named(_, Named::Delete) => "⌫",
        Kind::Named(_, Named::Tab) => "⇥",
        Kind::Named(_, Named::CapsLock) => "⇪",
        Kind::Named(_, Named::Return) => "⏎",
        Kind::Modifier(Role::Shift) => "⇧",
        Kind::Modifier(Role::Ctrl) => "⌃",
        Kind::Modifier(Role::Option) => "⌥",
        Kind::Modifier(Role::Cmd) => "⌘",
        _ => return None,
    })
}

fn glyph_of(kind: Kind) -> Option<&'static str> {
    Some(match kind {
        Kind::Globe => "globe",
        Kind::Named(_, Named::Left) => "caret-left",
        Kind::Named(_, Named::Right) => "caret-right",
        Kind::Named(_, Named::Up) => "caret-up",
        Kind::Named(_, Named::Down) => "caret-down",
        _ => return None,
    })
}

/// The key's accessible name, its latch included.
pub fn key_name(kind: Kind, frame: &Frame) -> String {
    match kind {
        Kind::Char(code) => frame.legends.get(&code).cloned().unwrap_or_default(),
        Kind::Named(_, named) => named.name(),
        Kind::Globe => "Next layout".into(),
        Kind::Modifier(role) => {
            let name = osk::role_name(role);
            match frame.latched.iter().find(|(r, _)| *r == role) {
                Some((_, true)) => format!("{name}, locked"),
                Some((_, false)) => format!("{name}, held"),
                None => name.to_owned(),
            }
        }
    }
}

pub struct OskSurface {
    name: &'static str,
    layer: Layer,
    plate: bool,
    frames: Rc<RefCell<HashMap<String, Frame>>>,
    states: Rc<RefCell<HashMap<String, State<Frame>>>>,
}

impl OskSurface {
    /// The session's keyboard.
    pub fn session() -> Rc<Self> {
        Rc::new(Self::new("keyboard", Layer::Keyboard, false))
    }

    /// The lock's own, on its plate.
    pub fn lock() -> Rc<Self> {
        Rc::new(Self::new("lock-keyboard", Layer::Lock, true))
    }

    fn new(name: &'static str, layer: Layer, plate: bool) -> Self {
        OskSurface {
            name,
            layer,
            plate,
            frames: Default::default(),
            states: Default::default(),
        }
    }

    pub fn set(&self, output: &str, frame: Frame) {
        self.frames.borrow_mut().insert(output.to_owned(), frame.clone());
        if let Some(mut state) = self.states.borrow().get(output).copied() {
            state.set_if_modified(frame);
        }
    }

    pub fn frame(&self, output: &str) -> Option<Frame> {
        self.frames.borrow().get(output).cloned()
    }
}

impl SurfaceDef for OskSurface {
    fn name(&self) -> &'static str {
        self.name
    }

    fn layer(&self) -> Layer {
        self.layer
    }

    fn scope(&self) -> Scope {
        Scope::EveryOutput
    }

    fn takes_keyboard(&self) -> bool {
        false
    }

    /// The whole output: the accents and More's menu stand above the panel.
    fn geometry(&self, output: SSize<i32, Logical>) -> Rectangle<i32, Logical> {
        Rectangle::from_size(output)
    }

    fn app(&self) -> AppComponent {
        AppComponent::new(OskApp {
            frames: self.frames.clone(),
            states: self.states.clone(),
            plate: self.plate,
        })
    }

    fn hit_shapes(&self) -> bool {
        true
    }

    fn fades(&self) -> bool {
        true
    }
}

#[derive(Clone)]
struct OskApp {
    frames: Rc<RefCell<HashMap<String, Frame>>>,
    states: Rc<RefCell<HashMap<String, State<Frame>>>>,
    plate: bool,
}

impl App for OskApp {
    fn render(&self) -> impl IntoElement {
        let here = use_consume::<Here>().0;
        use_drop({
            let (states, here) = (self.states.clone(), here.clone());
            move || {
                states.borrow_mut().remove(&here);
            }
        });
        let state = use_hook(|| {
            let frame = self.frames.borrow().get(&here).cloned().unwrap_or_default();
            let state = State::create(frame);
            self.states.borrow_mut().insert(here.clone(), state);
            state
        });
        Panel { frame: state, plate: self.plate }
    }
}

#[derive(PartialEq)]
struct Panel {
    frame: State<Frame>,
    plate: bool,
}

fn send(actions: &Actions, action: OskAction) {
    actions.send(Action::Osk(action));
}

impl Component for Panel {
    fn render(&self) -> impl IntoElement {
        let theme = use_theme();
        let t = &theme.tokens;
        let frame = self.frame.read().clone();
        let actions = Actions::get();
        let (w, h) = panel_size(&theme, frame.shape.function_row);
        let (x, y) = frame.origin;
        let plate = self.plate;
        let press = actions.clone();
        let mut panel = if plate {
            crate::lock::surface::plate(&theme, frame.solid, t.radius_panel)
        } else {
            rect()
                .corner_radius(t.radius_panel)
                .map(Some(shadows(&t.shadow_panel)), |el, list| list.into_iter().fold(el, |el, s| el.shadow(s)))
                .map(frame.solid.then_some(t.material_solid), |el, fill| el.background(colour(fill)))
                .maybe(!frame.solid, |el| el.child(Glass::new(t.radius_panel)))
        };
        panel = panel
            .position(Position::new_absolute().left(x).top(y))
            .width(Size::px(w))
            .height(Size::px(h))
            .child(isle_ui::Hit)
            .on_mouse_down(move |e: Event<MouseEventData>| match e.button {
                Some(MouseButton::Left) if !plate => send(&press, OskAction::Grab),
                Some(MouseButton::Right) if !plate => send(&press, OskAction::More(true)),
                _ => {}
            });
        if !plate {
            panel = panel.child(Grip { actions: actions.clone() });
            panel = panel.child(strip(&theme, &frame, &actions));
        }
        for placed in place(&theme, frame.shape) {
            panel = panel.child(KeyCap { placed, frame: frame.clone(), plate });
        }
        panel = panel.child(controls(&theme, plate, &actions));
        let mut root = rect().expanded().child(panel);
        if let Some(accents) = &frame.accents
            && let Some(key) = place(&theme, frame.shape)
                .into_iter()
                .find(|p| p.kind == Kind::Char(accents.code))
        {
            root = root.child(accent_row(&theme, accents, key, frame.origin, w));
        }
        if frame.more && !plate {
            root = root.child(more_menu(&theme, &frame, h, &actions));
        }
        root
    }
}

/// Where the strip's buttons start, from the panel's leading edge.
fn controls_left(theme: &Theme, plate: bool) -> f32 {
    let t = &theme.tokens;
    let n = if plate { 1.0 } else { 2.0 };
    t.space_m + block_width(theme) - n * t.size_control - (n - 1.0) * t.space_xs
}

fn strip(theme: &Theme, frame: &Frame, actions: &Actions) -> Element {
    let t = &theme.tokens;
    let left = t.space_m + t.size_control + t.space_s;
    let span = controls_left(theme, false) - t.space_s - left;
    let mut row = rect()
        .position(Position::new_absolute().left(left).top(t.space_m))
        .width(Size::px(span))
        .height(Size::px(t.size_osk_strip))
        .horizontal()
        .cross_align(Alignment::Center);
    if let Some(note) = &frame.note {
        return row
            .main_align(Alignment::Center)
            .child(
                label()
                    .font_size(t.type_style_callout_size)
                    .color(colour(t.colour_text_2))
                    .text(note.clone()),
            )
            .into_element();
    }
    let slot = span / 3.0;
    for i in 0..3 {
        if i > 0 && !frame.suggestions.is_empty() {
            row = row.child(
                rect()
                    .width(Size::px(1.0))
                    .height(Size::px(16.0))
                    .background(colour(t.colour_hairline)),
            );
        }
        let word = frame.suggestions.get(i).cloned();
        row = row.child(Suggestion { word, width: slot - 1.0, actions: actions.clone() });
    }
    row.into_element()
}

/// The strip's leading end, which the panel is dragged by.
#[derive(PartialEq)]
struct Grip {
    actions: Actions,
}

impl Component for Grip {
    fn render(&self) -> impl IntoElement {
        let theme = use_theme();
        let t = &theme.tokens;
        let hovered = use_state(|| false);
        let (enter, leave) = (hovered, hovered);
        let actions = self.actions.clone();
        rect()
            .position(Position::new_absolute().left(t.space_m).top(t.space_m))
            .width(Size::px(t.size_control))
            .height(Size::px(t.size_osk_strip))
            .corner_radius(t.radius_control)
            .background(colour(if *hovered.read() {
                t.colour_control_hover
            } else {
                isle_tokens::Colour::TRANSPARENT
            }))
            .main_align(Alignment::Center)
            .cross_align(Alignment::Center)
            .a11y_role(AccessibilityRole::Button)
            .a11y_alt("Move on-screen keyboard")
            .on_pointer_enter(move |_| {
                let mut h = enter;
                h.set(true)
            })
            .on_pointer_leave(move |_| {
                let mut h = leave;
                h.set(false)
            })
            .on_mouse_down(move |e: Event<MouseEventData>| {
                e.stop_propagation();
                if e.button == Some(MouseButton::Left) {
                    send(&actions, OskAction::Grab);
                }
            })
            .child(Glyph::new("isle-grip", t.size_glyph, colour(t.colour_text_2)))
    }
}

#[derive(PartialEq)]
struct Suggestion {
    word: Option<String>,
    width: f32,
    actions: Actions,
}

impl PartialEq for Actions {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl Component for Suggestion {
    fn render(&self) -> impl IntoElement {
        let theme = use_theme();
        let t = &theme.tokens;
        let mut hovered = use_state(|| false);
        let mut slot = rect()
            .width(Size::px(self.width))
            .height(Size::fill())
            .padding(t.space_xxs)
            .main_align(Alignment::Center)
            .cross_align(Alignment::Center);
        let Some(word) = self.word.clone() else {
            return slot.into_element();
        };
        let (enter, leave, press) = (hovered, hovered, self.actions.clone());
        let pick = word.clone();
        slot = slot
            .a11y_role(AccessibilityRole::Button)
            .a11y_alt(word.clone())
            .on_pointer_enter(move |_| {
                let mut h = enter;
                h.set(true)
            })
            .on_pointer_leave(move |_| {
                let mut h = leave;
                h.set(false)
            })
            .on_mouse_down(move |e: Event<MouseEventData>| {
                e.stop_propagation();
                send(&press, OskAction::Suggest(pick.clone()));
            })
            .child(
                rect()
                    .expanded()
                    .corner_radius(t.radius_control)
                    .background(colour(if *hovered.read() {
                        t.colour_control_hover
                    } else {
                        isle_tokens::Colour::TRANSPARENT
                    }))
                    .main_align(Alignment::Center)
                    .cross_align(Alignment::Center)
                    .child(
                        label()
                            .font_size(t.type_style_body_size)
                            .color(colour(t.colour_text))
                            .max_lines(1)
                            .text(word),
                    ),
            );
        let _ = &mut hovered;
        slot.into_element()
    }
}

fn controls(theme: &Theme, plate: bool, actions: &Actions) -> Element {
    let t = &theme.tokens;
    let mut row = rect()
        .position(
            Position::new_absolute()
                .left(controls_left(theme, plate))
                .top(t.space_m + (t.size_osk_strip - t.size_control) / 2.0),
        )
        .horizontal()
        .spacing(t.space_xs);
    if !plate {
        row = row.child(ControlButton {
            glyph: "dots-three",
            alt: "More",
            action: OskAction::More(true),
            actions: actions.clone(),
        });
    }
    row = row.child(ControlButton {
        glyph: "x",
        alt: "Close on-screen keyboard",
        action: OskAction::Close,
        actions: actions.clone(),
    });
    row.into_element()
}

#[derive(PartialEq)]
struct ControlButton {
    glyph: &'static str,
    alt: &'static str,
    action: OskAction,
    actions: Actions,
}

impl Component for ControlButton {
    fn render(&self) -> impl IntoElement {
        let theme = use_theme();
        let t = &theme.tokens;
        let hovered = use_state(|| false);
        let (enter, leave) = (hovered, hovered);
        let (actions, action) = (self.actions.clone(), self.action.clone());
        rect()
            .width(Size::px(t.size_control))
            .height(Size::px(t.size_control))
            .corner_radius(t.radius_control)
            .background(colour(if *hovered.read() {
                t.colour_control_hover
            } else {
                isle_tokens::Colour::TRANSPARENT
            }))
            .main_align(Alignment::Center)
            .cross_align(Alignment::Center)
            .a11y_role(AccessibilityRole::Button)
            .a11y_alt(self.alt)
            .on_pointer_enter(move |_| {
                let mut h = enter;
                h.set(true)
            })
            .on_pointer_leave(move |_| {
                let mut h = leave;
                h.set(false)
            })
            .on_mouse_down(move |e: Event<MouseEventData>| {
                e.stop_propagation();
                send(&actions, action.clone());
            })
            .child(Glyph::new(self.glyph, t.size_glyph, colour(t.colour_text_2)))
    }
}

#[derive(PartialEq)]
struct KeyCap {
    placed: Placed,
    frame: Frame,
    plate: bool,
}

impl Component for KeyCap {
    fn render(&self) -> impl IntoElement {
        let theme = use_theme();
        let t = &theme.tokens;
        let hovered = use_state(|| false);
        let Placed { kind, x, y, w, h } = self.placed;
        let frame = &self.frame;
        let latch = match kind {
            Kind::Modifier(role) => frame.latched.iter().find(|(r, _)| *r == role).map(|(_, l)| *l),
            _ => None,
        };
        let code = match kind {
            Kind::Char(code) | Kind::Named(code, _) => Some(code),
            _ => None,
        };
        let pressed = code.is_some() && frame.pressed == code;
        let fill = if latch.is_some() {
            t.colour_accent
        } else if pressed {
            t.colour_control_pressed
        } else if *hovered.read() {
            t.colour_control_hover
        } else if matches!(kind, Kind::Char(_)) && !self.plate {
            t.colour_control
        } else {
            t.colour_fill
        };
        let ink = if latch.is_some() {
            t.colour_on_accent
        } else if matches!(kind, Kind::Char(_)) {
            t.colour_text
        } else {
            t.colour_text_2
        };
        let wide = w > 1.4 * t.size_osk_key;
        let mut cap = rect()
            .position(Position::new_absolute().left(x).top(y))
            .width(Size::px(w))
            .height(Size::px(h))
            .corner_radius(t.radius_control)
            .background(colour(fill))
            .cross_align(if wide && symbol(kind).is_some() { Alignment::Start } else { Alignment::Center })
            .main_align(Alignment::Center)
            .padding((0., if wide { t.space_s } else { 0. }))
            .a11y_role(AccessibilityRole::Button)
            .a11y_alt(key_name(kind, frame));
        cap = match (kind, symbol(kind), glyph_of(kind)) {
            (Kind::Char(code), _, _) => cap.child(
                label()
                    .font_size(t.type_style_title_3_size)
                    .color(colour(ink))
                    .text(frame.legends.get(&code).cloned().unwrap_or_default()),
            ),
            (Kind::Named(_, Named::Function(n)), _, _) => cap.child(
                label()
                    .font_size(t.type_style_callout_size)
                    .color(colour(t.colour_text_2))
                    .text(format!("F{n}")),
            ),
            (Kind::Named(_, Named::Space), _, _) => cap,
            (_, Some(symbol), _) => cap.child(
                label()
                    .font_size(t.type_style_body_size)
                    .color(colour(ink))
                    .text(symbol),
            ),
            (Kind::Globe, _, Some(glyph)) => cap.child(Glyph::new(glyph, t.size_glyph, colour(ink))),
            (_, _, Some(glyph)) => cap.child(Glyph::new(glyph, t.size_glyph_small, colour(ink))),
            _ => cap,
        };
        if latch == Some(true) {
            cap = cap.child(
                rect()
                    .position(Position::new_absolute().left((w - 12.0) / 2.0).top(h - t.space_xs - 2.0))
                    .width(Size::px(12.0))
                    .height(Size::px(2.0))
                    .corner_radius(1.0)
                    .background(colour(t.colour_on_accent)),
            );
        }
        if kind == Kind::Named(osk::CAPS_LOCK, Named::CapsLock) && frame.caps {
            cap = cap.child(
                rect()
                    .position(Position::new_absolute().left(t.space_s).top(t.space_s))
                    .width(Size::px(t.size_mark))
                    .height(Size::px(t.size_mark))
                    .corner_radius(t.size_mark / 2.0)
                    .background(colour(t.colour_ok)),
            );
        }
        let actions = Actions::get();
        let (enter, leave) = (hovered, hovered);
        cap.on_pointer_enter(move |_| {
            let mut h = enter;
            h.set(true)
        })
        .on_pointer_leave(move |_| {
            let mut h = leave;
            h.set(false)
        })
        .on_mouse_down(move |e: Event<MouseEventData>| {
            e.stop_propagation();
            if e.button != Some(MouseButton::Left) {
                return;
            }
            let action = match kind {
                Kind::Char(code) | Kind::Named(code, _) => OskAction::Down(code),
                Kind::Modifier(role) => OskAction::Latch(role),
                Kind::Globe => OskAction::Globe,
            };
            send(&actions, action);
        })
    }
}

fn accent_row(
    theme: &Theme,
    accents: &Accents,
    key: Placed,
    origin: (f32, f32),
    width: f32,
) -> Element {
    let t = &theme.tokens;
    let (area, _) = accent_cells(theme, key, accents.forms.len(), width);
    let cell = t.size_osk_key;
    let mut row = rect()
        .position(Position::new_absolute().left(origin.0 + area.x).top(origin.1 + area.y))
        .layer(freya::prelude::Layer::Overlay)
        .width(Size::px(area.w))
        .height(Size::px(area.h))
        .padding(t.space_xs)
        .horizontal()
        .spacing(t.space_xs)
        .corner_radius(t.radius_card)
        .background(colour(t.colour_window_raised))
        .map(Some(shadows(&t.shadow_menu)), |el, list| list.into_iter().fold(el, |el, s| el.shadow(s)))
        .child(isle_ui::Hit);
    // The compositor hit-tests the cells: the letter's press is held throughout.
    for (i, form) in accents.forms.iter().enumerate() {
        let on = accents.hover == Some(i);
        row = row.child(
            rect()
                .width(Size::px(cell))
                .height(Size::fill())
                .corner_radius(t.radius_control)
                .background(colour(if on { t.colour_accent } else { isle_tokens::Colour::TRANSPARENT }))
                .main_align(Alignment::Center)
                .cross_align(Alignment::Center)
                .a11y_role(AccessibilityRole::Button)
                .a11y_alt(form.clone())
                .child(
                    label()
                        .font_size(t.type_style_title_3_size)
                        .color(colour(if on { t.colour_on_accent } else { t.colour_text }))
                        .text(form.clone()),
                )
                .child(
                    label()
                        .font_size(t.type_style_footnote_size)
                        .color(colour(if on { t.colour_on_accent } else { t.colour_text_2 }))
                        .text((i + 1).to_string()),
                ),
        );
    }
    row.into_element()
}

/// Over the panel at its trailing end, or under it when there is no room above.
fn more_menu(theme: &Theme, frame: &Frame, panel_h: f32, actions: &Actions) -> Element {
    let t = &theme.tokens;
    let mut items: Vec<(String, OskAction, bool)> = Vec::new();
    let function = if frame.shape.function_row { "Hide function keys" } else { "Show function keys" };
    items.push((function.into(), OskAction::FunctionKeys, false));
    if frame.layouts.len() > 1 {
        for (i, name) in frame.layouts.iter().enumerate() {
            items.push((name.clone(), OskAction::Layout(i as u32), i as u32 == frame.layout));
        }
    }
    for display in &frame.displays {
        items.push((format!("Move to {display}"), OskAction::MoveTo(display.clone()), false));
    }
    items.push(("Accessibility Settings…".into(), OskAction::Settings, false));
    let row_h = t.size_control + t.space_xs;
    let menu_w = 240.0;
    let menu_h = items.len() as f32 * row_h + 2.0 * t.space_xs;
    let above = frame.origin.1 - t.space_xs - menu_h;
    let above = if above < 0.0 { frame.origin.1 + panel_h + t.space_xs } else { above };
    let mut menu = rect()
        .position(
            Position::new_absolute()
                .left(frame.origin.0 + controls_left(theme, false) + 2.0 * t.size_control + t.space_xs - menu_w)
                .top(above),
        )
        .width(Size::px(menu_w))
        .height(Size::px(menu_h))
        .padding(t.space_xs)
        .corner_radius(t.radius_card)
        .background(colour(t.material_solid))
        .map(Some(shadows(&t.shadow_menu)), |el, list| list.into_iter().fold(el, |el, s| el.shadow(s)))
        .a11y_role(AccessibilityRole::Menu)
        .child(isle_ui::Hit);
    for (text, action, checked) in items {
        menu = menu.child(MenuRow { text, action, checked, actions: actions.clone() });
    }
    menu.into_element()
}

#[derive(PartialEq)]
struct MenuRow {
    text: String,
    action: OskAction,
    checked: bool,
    actions: Actions,
}

impl Component for MenuRow {
    fn render(&self) -> impl IntoElement {
        let theme = use_theme();
        let t = &theme.tokens;
        let hovered = use_state(|| false);
        let (enter, leave) = (hovered, hovered);
        let (actions, action) = (self.actions.clone(), self.action.clone());
        let on = *hovered.read();
        rect()
            .width(Size::fill())
            .height(Size::px(t.size_control + t.space_xs))
            .corner_radius(t.radius_control)
            .padding((0., t.space_s))
            .horizontal()
            .cross_align(Alignment::Center)
            .spacing(t.space_xs)
            .background(colour(if on { t.colour_accent } else { isle_tokens::Colour::TRANSPARENT }))
            .a11y_role(AccessibilityRole::MenuItem)
            .a11y_alt(self.text.clone())
            .on_pointer_enter(move |_| {
                let mut h = enter;
                h.set(true)
            })
            .on_pointer_leave(move |_| {
                let mut h = leave;
                h.set(false)
            })
            .on_mouse_down(move |e: Event<MouseEventData>| {
                e.stop_propagation();
                send(&actions, action.clone());
            })
            .child(
                rect().width(Size::px(t.size_glyph_small)).child(if self.checked {
                    Glyph::new("check", t.size_glyph_small, colour(if on { t.colour_on_accent } else { t.colour_text }))
                        .into_element()
                } else {
                    rect().into_element()
                }),
            )
            .child(
                label()
                    .font_size(t.type_style_body_size)
                    .color(colour(if on { t.colour_on_accent } else { t.colour_text }))
                    .text(self.text.clone()),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn theme() -> Theme {
        isle_tokens::Source::shipped()
            .theme(&isle_tokens::Appearance::default())
            .unwrap()
    }

    #[test]
    fn the_panel_is_fitted_to_its_keys() {
        let theme = theme();
        let t = &theme.tokens;
        let rows = 5.0 * t.size_osk_key_height + 4.0 * t.space_xs;
        let (w, h) = panel_size(&theme, false);
        assert_eq!(w, block_width(&theme) + 2.0 * t.space_m);
        assert_eq!(h, t.space_m + t.size_osk_strip + t.space_xs + rows + t.space_m);
        assert!(panel_size(&theme, true).1 > h);
        assert_eq!(t.radius_panel - t.space_m, t.radius_control, "the keys' corners sit concentric");
    }

    #[test]
    fn it_starts_at_the_bottom_centre_and_stays_on_the_screen() {
        let theme = theme();
        let t = &theme.tokens;
        let (w, h) = panel_size(&theme, false);
        let screen = (2560.0, 1080.0);
        assert_eq!(panel_origin(&theme, screen, false, (0.0, 0.0)), ((2560.0 - w) / 2.0, 1080.0 - h - t.space_xxl));
        assert_eq!(panel_origin(&theme, screen, false, (-5000.0, 5000.0)), (0.0, 1080.0 - h));
        assert_eq!(panel_origin(&theme, screen, false, (5000.0, -5000.0)), (2560.0 - w, 0.0));
    }

    #[test]
    fn the_key_block_fills_the_panel_inside_its_padding_and_its_rows_end_together() {
        let theme = theme();
        let t = &theme.tokens;
        let placed = place(&theme, Shape::default());
        let left = placed.iter().map(|p| p.x).fold(f32::MAX, f32::min);
        let right = placed.iter().map(|p| p.x + p.w).fold(0.0, f32::max);
        let bottom = placed.iter().map(|p| p.y + p.h).fold(0.0, f32::max);
        let (w, h) = panel_size(&theme, false);
        assert_eq!(left, t.space_m);
        assert!((w - right - t.space_m).abs() < 0.01);
        assert!((h - bottom - t.space_m).abs() < 0.01);
        let mut ends: HashMap<i32, f32> = HashMap::new();
        for p in placed.iter().filter(|p| !matches!(p.kind, Kind::Named(_, Named::Down))) {
            let row = (p.y / 10.0) as i32;
            let end = ends.entry(row).or_default();
            *end = end.max(p.x + p.w);
        }
        assert!(ends.values().all(|e| (e - right).abs() < 0.01), "{ends:?}");
    }

    #[test]
    fn up_and_down_share_a_column_as_half_height_keys() {
        let theme = theme();
        let placed = place(&theme, Shape::default());
        let up = placed.iter().find(|p| matches!(p.kind, Kind::Named(_, Named::Up))).unwrap();
        let down = placed.iter().find(|p| matches!(p.kind, Kind::Named(_, Named::Down))).unwrap();
        assert_eq!(up.x, down.x);
        assert!(down.y > up.y);
        assert_eq!(up.h, down.h);
        assert!(up.h < theme.tokens.size_osk_key_height / 2.0);
    }

    #[test]
    fn a_latched_modifier_is_named_held_or_locked() {
        let frame = Frame {
            latched: vec![(Role::Shift, false), (Role::Cmd, true)],
            ..Frame::default()
        };
        assert_eq!(key_name(Kind::Modifier(Role::Shift), &frame), "Shift, held");
        assert_eq!(key_name(Kind::Modifier(Role::Cmd), &frame), "Command, locked");
        assert_eq!(key_name(Kind::Modifier(Role::Option), &frame), "Option");
        assert_eq!(key_name(Kind::Globe, &frame), "Next layout");
    }
}
