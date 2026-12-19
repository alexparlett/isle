//! AutoFill on a sign-in field: the key icon inside the field's trailing edge with its count,
//! or a prompt on the window where the field's place is unknown, and the list of entries
//! (`platform.md`, Passwords and AutoFill 7). None takes keyboard focus; the compositor places
//! the surface and reads its clicks first (B202).

use std::{cell::RefCell, rc::Rc};

use freya::prelude::*;
use freya_embed::AppComponent;
use isle_tokens::Theme;
use isle_ui::{Glyph, colour, shadows, text, use_theme};
use smithay::utils::{Logical, Rectangle, Size as SSize};

use crate::surface::{Action, Actions, Layer, Scope, SurfaceDef};

/// The icon's plate, square.
pub const ICON: f32 = 24.0;
/// The ⋯ menu's width.
pub const MENU_WIDTH: f32 = 200.0;
/// The prompt's height.
pub const PROMPT_HEIGHT: f32 = 44.0;

/// One entry in the list.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    pub title: String,
    pub user: String,
    /// Its source's name: Login keyring, Proton Pass.
    pub source: String,
    pub just_used: bool,
}

/// The list under the field.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct List {
    /// Its top-leading corner in the surface.
    pub at: (f32, f32),
    pub width: f32,
    pub rows: Vec<Row>,
    pub selected: Option<usize>,
    /// The ⋯ menu is open.
    pub menu: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Fill {
    /// The app's name, for "No passwords for" and "Don't Offer in".
    pub app: String,
    /// The icon's top-leading corner in the surface.
    pub icon: Option<(f32, f32)>,
    /// The prompt's top-leading corner in the surface and its width, in place of the icon.
    pub prompt: Option<((f32, f32), f32)>,
    /// Entries matching the app; none draws the icon without a count.
    pub count: usize,
    /// The list, while open.
    pub list: Option<List>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AutoFillAction {
    /// The icon or the prompt's Fill: the list closes or opens again.
    Icon,
    /// The prompt's ✕.
    Dismiss,
    Choose(usize),
    Hover(usize),
    /// ⋯: its menu opens or closes.
    More,
    /// Passwords…: Keychain's search, to choose an entry for the app.
    Passwords,
    DontOffer,
}

fn header(theme: &Theme) -> f32 {
    theme.tokens.size_row
}

/// The list's height for `list`.
pub fn list_height(theme: &Theme, list: &List) -> f32 {
    let t = &theme.tokens;
    let body = if list.rows.is_empty() {
        2.0 * t.size_row + 1.0 + 2.0 * t.space_xxs
    } else {
        list.rows.len() as f32 * t.size_row_large
    };
    2.0 * t.space_xs + header(theme) + body
}

/// The ⋯ menu's height: two items and a rule.
pub fn menu_height(theme: &Theme) -> f32 {
    let t = &theme.tokens;
    2.0 * t.size_row + 1.0 + 2.0 * t.space_xxs + 2.0 * t.space_xs
}

/// Room around the list for its shadow.
pub fn margin(theme: &Theme) -> f32 {
    isle_ui::shadow_reach(&theme.tokens.shadow_menu).ceil()
}

#[derive(Default)]
pub struct AutoFillSurface {
    fill: Rc<RefCell<Fill>>,
    state: Rc<RefCell<Option<State<Fill>>>>,
}

impl AutoFillSurface {
    pub fn new() -> Rc<Self> {
        Rc::new(Self::default())
    }

    /// Puts `fill` in force; call it in the tree's root scope.
    pub fn set(&self, fill: Fill) {
        *self.fill.borrow_mut() = fill.clone();
        if let Some(mut state) = *self.state.borrow() {
            state.set_if_modified(fill);
        }
    }

    /// Keeps `fill` for the next tree; safe anywhere.
    pub fn set_model(&self, fill: Fill) {
        *self.fill.borrow_mut() = fill;
    }
}

impl SurfaceDef for AutoFillSurface {
    fn name(&self) -> &'static str {
        "autofill"
    }

    fn layer(&self) -> Layer {
        Layer::Keyboard
    }

    fn scope(&self) -> Scope {
        Scope::Placed
    }

    fn takes_keyboard(&self) -> bool {
        false
    }

    fn geometry(&self, output: SSize<i32, Logical>) -> Rectangle<i32, Logical> {
        Rectangle::from_size(output)
    }

    fn app(&self) -> AppComponent {
        AppComponent::new(AutoFillApp {
            fill: self.fill.clone(),
            state: self.state.clone(),
        })
    }

    fn hit_shapes(&self) -> bool {
        true
    }

    fn fades(&self) -> bool {
        false
    }
}

#[derive(Clone)]
struct AutoFillApp {
    fill: Rc<RefCell<Fill>>,
    state: Rc<RefCell<Option<State<Fill>>>>,
}

fn send(actions: &Actions, action: AutoFillAction) {
    actions.send(Action::AutoFill(action));
}

fn with_shadow(el: Rect, list: Vec<Shadow>) -> Rect {
    list.into_iter().fold(el, |el, s| el.shadow(s))
}

impl App for AutoFillApp {
    fn render(&self) -> impl IntoElement {
        use_drop({
            let slot = self.state.clone();
            move || {
                *slot.borrow_mut() = None;
            }
        });
        let state = use_hook(|| {
            let state = State::create(self.fill.borrow().clone());
            *self.state.borrow_mut() = Some(state);
            state
        });
        let theme = use_theme();
        let t = &theme.tokens;
        let actions = Actions::get();
        let fill = state.read().clone();
        let mut root = rect().width(Size::fill()).height(Size::fill());

        let mut icon = None;
        if let Some((x, y)) = fill.icon {
            let open = fill.list.is_some();
            let press = actions.clone();
            let mut plate = rect()
                .position(Position::new_absolute().left(x).top(y))
                .width(Size::px(ICON))
                .height(Size::px(ICON))
                .corner_radius(t.radius_small)
                .center()
                // Opaque, so it reads over a light field as over a dark one.
                .background(colour(t.material_solid))
                .border(
                    Border::new()
                        .fill(colour(t.colour_hairline_strong))
                        .width(1.0)
                        .alignment(BorderAlignment::Inner),
                )
                .maybe(open, |el| {
                    el.child(
                        rect()
                            .position(Position::new_absolute().left(0.).top(0.))
                            .width(Size::fill())
                            .height(Size::fill())
                            .corner_radius(t.radius_small)
                            .background(colour(t.colour_fill_strong)),
                    )
                })
                .a11y_alt("AutoFill")
                .child(isle_ui::Hit)
                .on_mouse_down(move |e: Event<MouseEventData>| {
                    if e.button == Some(MouseButton::Left) {
                        send(&press, AutoFillAction::Icon)
                    }
                })
                .child(Glyph::new("key", t.size_glyph_small, colour(t.colour_accent)).fill(true));
            if fill.count > 0 {
                let badge = t.size_badge_quiet - 2.0;
                plate = plate.child(
                    rect()
                        .position(Position::new_absolute().right(-badge / 3.0).top(-badge / 3.0))
                        .width(Size::px(badge))
                        .height(Size::px(badge))
                        .corner_radius(badge / 2.0)
                        .center()
                        .background(colour(t.colour_accent))
                        .child(
                            label()
                                .font_size(10.0)
                                .font_weight(600)
                                .color(colour(t.colour_on_accent))
                                .text(fill.count.min(99).to_string()),
                        ),
                );
            }
            icon = Some(plate);
        }

        if let Some((at, width)) = fill.prompt {
            root = root.child(prompt_view(&theme, &actions, &fill.app, fill.count, at, width));
        }

        // The icon over the list, the menu over both.
        if let Some(list) = &fill.list {
            root = root.child(list_view(&theme, &actions, &fill.app, list));
        }
        if let Some(plate) = icon {
            root = root.child(plate);
        }
        if let Some(list) = &fill.list {
            if list.menu {
                root = root.child(menu_view(&theme, &actions, &fill.app, list));
            }
        }
        root
    }
}

fn prompt_view(theme: &Theme, actions: &Actions, app: &str, count: usize, (x, y): (f32, f32), width: f32) -> Rect {
    let t = &theme.tokens;
    let (fill, dismiss) = (actions.clone(), actions.clone());
    let what = match count {
        1 => format!("1 password for {app}"),
        n => format!("{n} passwords for {app}"),
    };
    rect()
        .position(Position::new_absolute().left(x).top(y))
        .width(Size::px(width))
        .height(Size::px(PROMPT_HEIGHT))
        .horizontal()
        .content(Content::flex())
        .cross_align(Alignment::Center)
        .padding((0., t.space_xs, 0., t.space_s))
        .corner_radius(t.radius_card)
        .background(colour(t.material_solid))
        .border(
            Border::new()
                .fill(colour(t.colour_hairline))
                .width(1.0)
                .alignment(BorderAlignment::Inner),
        )
        .map(Some(shadows(&t.shadow_menu)), with_shadow)
        .child(isle_ui::Hit)
        .a11y_alt(what.clone())
        .child(Glyph::new("key", t.size_glyph_small, colour(t.colour_accent)).fill(true))
        .child(rect().width(Size::px(t.space_s)))
        .child(rect().width(Size::flex(1.)).child(text::line(theme, text::Style::Body, colour(t.colour_text), what)))
        .child(
            rect()
                .height(Size::px(t.size_control_small))
                .padding((0., t.space_s))
                .corner_radius(t.radius_small)
                .center()
                .background(colour(t.colour_accent))
                .a11y_alt("Fill")
                .on_mouse_down(move |e: Event<MouseEventData>| {
                    if e.button == Some(MouseButton::Left) {
                        send(&fill, AutoFillAction::Icon)
                    }
                })
                .child(text::line(theme, text::Style::Footnote, colour(t.colour_on_accent), "Fill  ⌘\\")),
        )
        .child(rect().width(Size::px(t.space_xs)))
        .child(
            rect()
                .width(Size::px(t.size_control_small))
                .height(Size::px(t.size_control_small))
                .center()
                .a11y_alt("Close")
                .on_mouse_down(move |e: Event<MouseEventData>| {
                    if e.button == Some(MouseButton::Left) {
                        send(&dismiss, AutoFillAction::Dismiss)
                    }
                })
                .child(Glyph::new("x", t.size_glyph_small, colour(t.colour_text_2))),
        )
}

fn list_view(theme: &Theme, actions: &Actions, app: &str, list: &List) -> Rect {
    let t = &theme.tokens;
    let (x, y) = list.at;
    let more = actions.clone();
    let title = if list.rows.is_empty() { "AutoFill" } else { "Fill with…" };
    let head = rect()
        .horizontal()
        .content(Content::flex())
        .cross_align(Alignment::Center)
        .width(Size::fill())
        .height(Size::px(header(theme)))
        .padding((0., t.space_xs, 0., t.space_s))
        .child(
            rect().width(Size::flex(1.)).child(text::line(
                theme,
                text::Style::Footnote,
                colour(t.colour_text_2),
                title,
            )),
        )
        .child(
            rect()
                .width(Size::px(t.size_control))
                .height(Size::px(t.size_control_small))
                .corner_radius(t.radius_small)
                .center()
                .maybe(list.menu, |el| el.background(colour(t.colour_fill_strong)))
                .a11y_alt("More")
                .on_mouse_down(move |e: Event<MouseEventData>| {
                    if e.button == Some(MouseButton::Left) {
                        send(&more, AutoFillAction::More)
                    }
                })
                .child(Glyph::new("dots-three", t.size_glyph_small, colour(t.colour_text_2))),
        );
    let mut body = rect()
        .position(Position::new_absolute().left(x).top(y))
        .width(Size::px(list.width))
        .height(Size::px(list_height(theme, list)))
        .padding(t.space_xs)
        .corner_radius(t.radius_card)
        .background(colour(t.material_solid))
        .border(
            Border::new()
                .fill(colour(t.colour_hairline))
                .width(1.0)
                .alignment(BorderAlignment::Inner),
        )
        .map(Some(shadows(&t.shadow_menu)), |el, l| with_shadow(el, l))
        .child(isle_ui::Hit)
        .child(head);
    if list.rows.is_empty() {
        let passwords = actions.clone();
        body = body
            .child(
                rect()
                    .height(Size::px(t.size_row))
                    .cross_align(Alignment::Center)
                    .main_align(Alignment::Center)
                    .padding((0., t.space_s))
                    .child(text::line(
                        theme,
                        text::Style::Body,
                        colour(t.colour_text_2),
                        format!("No passwords for {app}"),
                    )),
            )
            .child(
                rect()
                    .width(Size::fill())
                    .height(Size::px(1.0))
                    .margin((t.space_xxs, 0.))
                    .background(colour(t.colour_hairline)),
            )
            .child(
                rect()
                    .width(Size::fill())
                    .height(Size::px(t.size_row))
                    .main_align(Alignment::Center)
                    .padding((0., t.space_s))
                    .corner_radius(t.radius_row)
                    .on_mouse_down(move |e: Event<MouseEventData>| {
                    if e.button == Some(MouseButton::Left) {
                        send(&passwords, AutoFillAction::Passwords)
                    }
                })
                    .child(text::line(theme, text::Style::Body, colour(t.colour_text), "Passwords…")),
            );
        return body;
    }
    for (i, row) in list.rows.iter().enumerate() {
        let selected = list.selected == Some(i);
        let (fg, fg2) = if selected {
            (t.colour_on_accent, t.colour_on_accent)
        } else {
            (t.colour_text, t.colour_text_2)
        };
        let (choose, hover) = (actions.clone(), actions.clone());
        let initial = row
            .title
            .chars()
            .next()
            .map(|c| c.to_uppercase().to_string())
            .unwrap_or_default();
        let mut trailing = rect().horizontal().cross_align(Alignment::Center);
        if row.just_used {
            trailing = trailing
                .child(
                    rect()
                        .padding((1., t.space_xs))
                        .corner_radius(t.radius_small)
                        .background(colour(if selected {
                            t.colour_fill_strong
                        } else {
                            t.colour_fill
                        }))
                        .child(text::line(theme, text::Style::Footnote, colour(fg), "Just used")),
                )
                .child(rect().width(Size::px(t.space_xs)));
        }
        trailing = trailing.child(text::line(theme, text::Style::Footnote, colour(fg2), &row.source));
        body = body.child(
            rect()
                .horizontal()
                .content(Content::flex())
                .cross_align(Alignment::Center)
                .width(Size::fill())
                .height(Size::px(t.size_row_large))
                .padding((0., t.space_s, 0., t.space_xs))
                .corner_radius(t.radius_row)
                .maybe(selected, |el| el.background(colour(t.colour_accent)))
                .a11y_alt(format!("{}, {}, {}", row.title, row.user, row.source))
                .on_pointer_enter(move |_| send(&hover, AutoFillAction::Hover(i)))
                .on_mouse_down(move |e: Event<MouseEventData>| {
                    if e.button == Some(MouseButton::Left) {
                        send(&choose, AutoFillAction::Choose(i))
                    }
                })
                .child(
                    rect()
                        .width(Size::px(t.size_control))
                        .height(Size::px(t.size_control))
                        .corner_radius(t.radius_small)
                        .center()
                        .background(colour(t.colour_fill_strong))
                        .child(text::line(theme, text::Style::Body, colour(t.colour_text), initial)),
                )
                .child(rect().width(Size::px(t.space_s)))
                .child(
                    rect()
                        .width(Size::flex(1.))
                        .child(text::line(theme, text::Style::Body, colour(fg), &row.title))
                        .child(text::line(theme, text::Style::Footnote, colour(fg2), &row.user)),
                )
                .child(trailing),
        );
    }
    body
}

fn menu_view(theme: &Theme, actions: &Actions, app: &str, list: &List) -> Rect {
    let t = &theme.tokens;
    let (x, y) = list.at;
    let item = |label_text: String, action: AutoFillAction| {
        let actions = actions.clone();
        rect()
            .width(Size::fill())
            .height(Size::px(t.size_row))
            .main_align(Alignment::Center)
            .padding((0., t.space_s))
            .corner_radius(t.radius_row)
            .on_mouse_down(move |e: Event<MouseEventData>| {
                    if e.button == Some(MouseButton::Left) {
                        send(&actions, action)
                    }
                })
            .child(text::line(theme, text::Style::Body, colour(t.colour_text), label_text))
    };
    rect()
        .position(
            Position::new_absolute()
                .left(x + list.width - MENU_WIDTH - t.space_xs)
                .top(y + header(theme) + t.space_xs),
        )
        .width(Size::px(MENU_WIDTH))
        .height(Size::px(menu_height(theme)))
        .padding(t.space_xs)
        .corner_radius(t.radius_card)
        .background(colour(t.material_solid))
        .border(
            Border::new()
                .fill(colour(t.colour_hairline_strong))
                .width(1.0)
                .alignment(BorderAlignment::Inner),
        )
        .map(Some(shadows(&t.shadow_menu)), |el, l| with_shadow(el, l))
        .child(isle_ui::Hit)
        .child(item("Passwords…".into(), AutoFillAction::Passwords))
        .child(
            rect()
                .width(Size::fill())
                .height(Size::px(1.0))
                .margin((t.space_xxs, 0.))
                .background(colour(t.colour_hairline)),
        )
        .child(item(format!("Don't Offer in {app}"), AutoFillAction::DontOffer))
}
