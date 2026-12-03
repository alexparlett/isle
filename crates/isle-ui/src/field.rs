//! A text field whose text is held outside Freya's editor in a buffer that is wiped when it
//! goes, for secrets and anything typed into a system prompt; and a checkbox row.

use std::{cell::RefCell, fmt, rc::Rc};

use freya::{clipboard::Clipboard, prelude::*};
use freya_core::{
    elements::paragraph::ParagraphCursorExt,
    events_combos::{EventsCombos, PressEventType},
};
use zeroize::Zeroizing;

use crate::{
    Glyph, colour,
    edit::{self, Edit, EditText, Press},
    text, use_theme,
};

/// A secret on its way to the program that asked: wiped when dropped, never printed.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Secret(Zeroizing<String>);

impl Secret {
    pub fn new(text: String) -> Self {
        Self(Zeroizing::new(text))
    }

    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(…)")
    }
}

/// What a field holds, shared with the surface that reads it on the action.
pub type FieldText = Rc<RefCell<EditText>>;

/// A field of the prompt sheet (`surfaces/prompts.md`, Fields): its text in a wiped buffer,
/// dots for a secret, copy and cut never offered.
#[derive(Clone)]
pub struct Field {
    text: FieldText,
    /// The buffer's revision when this was built, so a change made outside draws again.
    revision: u64,
    label: String,
    secret: bool,
    /// A secret shown in the clear, by "Show password".
    shown: bool,
    enabled: bool,
    error: bool,
    auto_focus: bool,
    mono: bool,
    on_submit: Option<EventHandler<()>>,
    on_change: Option<EventHandler<()>>,
    on_paste: Option<EventHandler<()>>,
}

impl PartialEq for Field {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.text, &other.text)
            && self.revision == other.revision
            && self.label == other.label
            && self.secret == other.secret
            && self.shown == other.shown
            && self.enabled == other.enabled
            && self.error == other.error
            && self.auto_focus == other.auto_focus
            && self.mono == other.mono
    }
}

impl Field {
    pub fn new(text: FieldText, label: impl Into<String>) -> Self {
        let revision = text.borrow().revision();
        Self {
            text,
            revision,
            label: label.into(),
            secret: false,
            shown: false,
            enabled: true,
            error: false,
            auto_focus: false,
            mono: false,
            on_submit: None,
            on_change: None,
            on_paste: None,
        }
    }

    pub fn secret(mut self, secret: bool) -> Self {
        self.secret = secret;
        self
    }

    pub fn shown(mut self, shown: bool) -> Self {
        self.shown = shown;
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// The error edge, until the next key.
    pub fn error(mut self, error: bool) -> Self {
        self.error = error;
        self
    }

    pub fn auto_focus(mut self, auto_focus: bool) -> Self {
        self.auto_focus = auto_focus;
        self
    }

    pub fn mono(mut self, mono: bool) -> Self {
        self.mono = mono;
        self
    }

    /// Return in the field.
    pub fn on_submit(mut self, f: impl Into<EventHandler<()>>) -> Self {
        self.on_submit = Some(f.into());
        self
    }

    pub fn on_change(mut self, f: impl Into<EventHandler<()>>) -> Self {
        self.on_change = Some(f.into());
        self
    }

    /// Paste, where the tree has no clipboard of its own: the owner puts the text in.
    pub fn on_paste(mut self, f: impl Into<EventHandler<()>>) -> Self {
        self.on_paste = Some(f.into());
        self
    }
}

/// The clipboard's text into `text` at the caret, line breaks dropped.
pub fn paste_into(text: &FieldText, pasted: &str) -> bool {
    text.borrow_mut()
        .insert(pasted.chars().filter(|c| !c.is_control()))
}

impl Component for Field {
    fn render(&self) -> impl IntoElement {
        let theme = use_theme();
        let t = &theme.tokens;
        let a11y = use_a11y();
        let focus = use_focus(a11y);
        let focused = focus() != Focus::Not;
        // The buffer is not a state; a key bumps this so the field draws again.
        let mut version = use_state(|| 0u32);
        let _ = *version.read();
        let text = self.text.clone();
        let (enabled, secure) = (self.enabled, self.secret);
        let (on_submit, on_change, on_paste) = (
            self.on_submit.clone(),
            self.on_change.clone(),
            self.on_paste.clone(),
        );
        let mut on_key = move |e: Event<KeyboardEventData>| {
            if !enabled {
                return;
            }
            // An app takes Cmd as Meta; the shell's surfaces get it translated (B21, B144).
            let mac = TargetPlatform::get() == TargetPlatform::MacOs;
            if e.key == Key::Named(NamedKey::Enter) {
                if let Some(f) = &on_submit {
                    f.call(());
                }
                return;
            }
            let Some((press, held)) = edit::from_freya(&e.key, e.modifiers, mac) else {
                return;
            };
            let mut field = text.borrow_mut();
            let before = field.revision();
            match (edit::read(press, held), press) {
                (Some(Edit::Paste), _) => {
                    drop(field);
                    match &on_paste {
                        Some(f) => f.call(()),
                        None => {
                            // The clipboard answers later; the paste lands then.
                            let (text, on_change) = (text.clone(), on_change.clone());
                            spawn(async move {
                                let Ok(pasted) = Clipboard::get_text().await else {
                                    return;
                                };
                                if paste_into(&text, &Zeroizing::new(pasted)) {
                                    *version.write() += 1;
                                    if let Some(f) = &on_change {
                                        f.call(());
                                    }
                                }
                            });
                        }
                    }
                    field = text.borrow_mut();
                }
                // Copy and cut are never offered.
                (Some(Edit::Copy | Edit::Cut), _) => {}
                (Some(edit), _) => {
                    field.apply(edit, secure);
                }
                (None, Press::Char(c)) if edit::types(held) => {
                    field.insert(c.chars().filter(|c| !c.is_control()));
                }
                (None, _) => {}
            }
            let changed = field.revision() != before;
            drop(field);
            if changed {
                *version.write() += 1;
                if let Some(f) = &on_change {
                    f.call(());
                }
            }
        };
        let content = self.text.borrow();
        let ink = if enabled {
            colour(t.colour_text)
        } else {
            colour(t.colour_text_disabled)
        };
        let shown: String = if self.secret && !self.shown {
            "•".repeat(content.chars())
        } else {
            content.as_str().to_owned()
        };
        let selection = content.selection().filter(|_| focused);
        let caret = (focused && enabled).then(|| content.caret());
        drop(content);
        let (size, height, weight) = text::metrics(&theme, text::Style::Body);
        let holder = use_state(ParagraphHolder::default);
        // The paragraph's origin on screen while a press is held, and whether the pointer has
        // left the press, after which it drags a selection.
        let mut dragging = use_state(|| None::<(CursorPoint, bool)>);
        let at = move |shown: &str, location: CursorPoint| -> Option<usize> {
            let holder = holder.peek();
            let inner = holder.0.borrow();
            let inner = inner.as_ref()?;
            let scale = inner.scale_factor;
            let unit = inner
                .paragraph
                .cursor_index_at_point((location.x * scale, location.y * scale));
            let mut seen = 0;
            Some(
                shown
                    .chars()
                    .take_while(|c| {
                        seen += c.len_utf16();
                        seen <= unit
                    })
                    .count(),
            )
        };
        let line = text::edited(&theme, holder.read().clone(), &shown, ink, caret, selection)
            .width(Size::fill())
            .font_size(size)
            .line_height(height / size)
            .font_weight(weight as i32)
            .maybe(self.mono, |el| el.font_family("JetBrains Mono"))
            .on_pointer_down({
                let (text, shown) = (self.text.clone(), shown.clone());
                move |e: Event<PointerEventData>| {
                    if !enabled {
                        return;
                    }
                    e.stop_propagation();
                    a11y.request_focus();
                    let location = e.element_location();
                    let Some(at) = at(&shown, location) else {
                        return;
                    };
                    let shift = match e.data() {
                        PointerEventData::Mouse(m) => m.modifiers.contains(Modifiers::SHIFT),
                        PointerEventData::Touch(_) => false,
                    };
                    let mut field = text.borrow_mut();
                    match EventsCombos::<()>::pressed(location) {
                        PressEventType::Double => field.select_word(at, secure),
                        PressEventType::Triple | PressEventType::Quadruple => field.select_all(),
                        PressEventType::Single => field.place(at, shift),
                    }
                    drop(field);
                    dragging.set(Some((e.global_location() - location.to_vector(), false)));
                    *version.write() += 1;
                }
            })
            .on_global_pointer_move({
                let (text, shown) = (self.text.clone(), shown.clone());
                move |e: Event<PointerEventData>| {
                    let Some((origin, left)) = *dragging.peek() else {
                        return;
                    };
                    let location = (e.global_location() - origin).to_point();
                    // A twitch inside a double click keeps the word it took.
                    if !left {
                        if !EventsCombos::<()>::moved(location) {
                            return;
                        }
                        dragging.set(Some((origin, true)));
                    }
                    if let Some(at) = at(&shown, location) {
                        text.borrow_mut().place(at, true);
                        *version.write() += 1;
                    }
                }
            })
            .on_global_pointer_up(move |_| {
                if dragging.peek().is_some() {
                    EventsCombos::<()>::released();
                    dragging.set(None);
                }
            });
        let edge = if self.error {
            Border::new()
                .fill(colour(t.colour_danger))
                .width(1.0)
                .alignment(BorderAlignment::Inner)
        } else if focus() == Focus::Keyboard || focused {
            Border::new()
                .fill(colour(t.colour_accent))
                .width(1.0)
                .alignment(BorderAlignment::Inner)
        } else {
            Border::new()
                .fill(colour(t.colour_hairline_strong))
                .width(t.stroke_hairline)
                .alignment(BorderAlignment::Inner)
        };
        rect()
            .a11y_id(a11y)
            // Freya drops focus from a node that stops being focusable; a field disabled
            // while it checks keeps it, and ignores keys until enabled again.
            .a11y_focusable(enabled || focused)
            .a11y_auto_focus(self.auto_focus)
            .a11y_role(if self.secret {
                AccessibilityRole::PasswordInput
            } else {
                AccessibilityRole::TextInput
            })
            .a11y_alt(self.label.clone())
            .width(Size::fill())
            .height(Size::px(t.size_control_large))
            .corner_radius(t.radius_control)
            .background(colour(t.colour_fill))
            .border(edge)
            .padding((0., t.space_s))
            .horizontal()
            .cross_align(Alignment::Center)
            .overflow(Overflow::Clip)
            // Keys are taken while this field holds focus, whichever node Freya routes them to.
            .on_global_key_down(move |e: Event<KeyboardEventData>| {
                if focus() != Focus::Not {
                    on_key(e);
                }
            })
            .on_press(move |_| {
                if enabled {
                    a11y.request_focus();
                }
            })
            .child(line)
    }
}

/// A checkbox and its label, the whole row clickable.
#[derive(Clone, PartialEq)]
pub struct CheckRow {
    label: String,
    checked: bool,
    on_toggle: Option<EventHandler<bool>>,
}

impl CheckRow {
    pub fn new(label: impl Into<String>, checked: bool) -> Self {
        Self {
            label: label.into(),
            checked,
            on_toggle: None,
        }
    }

    pub fn on_toggle(mut self, f: impl Into<EventHandler<bool>>) -> Self {
        self.on_toggle = Some(f.into());
        self
    }
}

impl Component for CheckRow {
    fn render(&self) -> impl IntoElement {
        let theme = use_theme();
        let t = &theme.tokens;
        let a11y = use_a11y();
        let focus = use_focus(a11y);
        let checked = self.checked;
        let on_toggle = self.on_toggle.clone();
        let toggle = move || {
            if let Some(f) = &on_toggle {
                f.call(!checked);
            }
        };
        let box_size = 14.0;
        let mark = rect()
            .width(Size::px(box_size))
            .height(Size::px(box_size))
            .corner_radius(4.)
            .background(if checked {
                colour(t.colour_accent)
            } else {
                colour(t.colour_control)
            })
            .border(
                Border::new()
                    .fill(colour(t.colour_hairline_strong))
                    .width(t.stroke_hairline)
                    .alignment(BorderAlignment::Inner),
            )
            .center()
            .maybe_child(checked.then(|| Glyph::new("check", 11., colour(t.colour_on_accent))));
        let toggle_key = toggle.clone();
        rect()
            .a11y_id(a11y)
            .a11y_focusable(true)
            .a11y_role(AccessibilityRole::CheckBox)
            .a11y_alt(self.label.clone())
            .height(Size::px(t.size_row))
            .horizontal()
            .cross_align(Alignment::Center)
            .spacing(t.space_s)
            .maybe(focus() == Focus::Keyboard, |el| {
                el.border(crate::focus_ring(&theme))
            })
            .on_press(move |_| toggle())
            .on_key_down(move |e: Event<KeyboardEventData>| {
                if e.key == Key::Character(" ".into()) {
                    toggle_key();
                }
            })
            .child(mark)
            .child(text::line(
                &theme,
                text::Style::Body,
                colour(t.colour_text),
                self.label.clone(),
            ))
    }
}
