//! Every kind of field edits as a Mac text field does, set up as an Isle app sets up its window
//! (`use_mac_editing`): the same chords make the same text in each.

use std::{cell::RefCell, rc::Rc};

use freya::prelude::*;
use freya_testing::TestingRunner;
use isle_tokens::{Appearance, Source};
use isle_ui::{Field, FieldText, GlassShapes, SearchField, TextField, ThemeContext};

#[derive(Clone, Copy, Debug)]
enum Kind {
    Text,
    Search,
    Wiped,
}

/// Runs `chords` in a focused field of `kind` holding `start`, the caret at its end, then types
/// "X"; the field's text after.
fn after(kind: Kind, start: &'static str, chords: &[(Key, Modifiers)]) -> String {
    let seen = Rc::new(RefCell::new(String::new()));
    let wiped: FieldText = FieldText::default();
    wiped.borrow_mut().set(start);
    let (out, buffer) = (seen.clone(), wiped.clone());
    let (mut test, _) = TestingRunner::new(
        move || {
            isle_ui::use_mac_editing();
            use_provide_context(|| {
                ThemeContext(State::create(Rc::new(
                    Source::shipped().theme(&Appearance::default()).unwrap(),
                )))
            });
            use_provide_context(GlassShapes::default);
            let value = use_state(|| start.to_owned());
            *out.borrow_mut() = value.read().clone();
            let field = match kind {
                Kind::Text => TextField::new(value, "Name").into_element(),
                Kind::Search => SearchField {
                    value: value.into_writable(),
                    placeholder: "Search".into(),
                    width: 300.,
                    focus: false,
                }
                .into_element(),
                Kind::Wiped => Field::new(buffer.clone(), "Name").into_element(),
            };
            rect().expanded().padding(20.).child(field)
        },
        (400., 200.).into(),
        |_| {},
        1.,
    );
    for _ in 0..4 {
        test.sync_and_update();
    }
    test.click_cursor((300., 34.));
    test.sync_and_update();
    for (key, held) in chords {
        test.press_key_with_modifiers(key.clone(), *held);
        test.sync_and_update();
    }
    test.press_key(Key::Character("X".into()));
    for _ in 0..3 {
        test.sync_and_update();
    }
    match kind {
        Kind::Wiped => wiped.borrow().as_str().to_owned(),
        _ => seen.borrow().clone(),
    }
}

/// Keys pressed in turn, each with what is held.
type Chords = Vec<(Key, Modifiers)>;

fn named(key: NamedKey, held: Modifiers) -> (Key, Modifiers) {
    (Key::Named(key), held)
}

fn letter(c: &str, held: Modifiers) -> (Key, Modifiers) {
    (Key::Character(c.into()), held)
}

#[test]
fn every_field_takes_the_same_chords() {
    let (cmd, option, ctrl, shift) = (
        Modifiers::META,
        Modifiers::ALT,
        Modifiers::CONTROL,
        Modifiers::SHIFT,
    );
    use NamedKey::*;
    let cases: Vec<(&str, Chords, &str)> = vec![
        ("typing goes in at the caret", vec![], "hello worldX"),
        ("Cmd+A selects all", vec![letter("a", cmd)], "X"),
        (
            "Cmd+Left goes to the start",
            vec![named(ArrowLeft, cmd)],
            "Xhello world",
        ),
        (
            "Cmd+Shift+Left selects to the start",
            vec![named(ArrowLeft, cmd | shift)],
            "X",
        ),
        (
            "Option+Left goes back a word",
            vec![named(ArrowLeft, option)],
            "hello Xworld",
        ),
        (
            "Option+Shift+Left selects the word",
            vec![named(ArrowLeft, option | shift)],
            "hello X",
        ),
        (
            "Cmd+Right goes to the end",
            vec![named(ArrowLeft, cmd), named(ArrowRight, cmd)],
            "hello worldX",
        ),
        (
            "Cmd+Shift+Right selects to the end",
            vec![named(ArrowLeft, cmd), named(ArrowRight, cmd | shift)],
            "X",
        ),
        (
            "Option+Right goes on a word",
            vec![named(ArrowLeft, cmd), named(ArrowRight, option)],
            "helloX world",
        ),
        (
            "Option+Shift+Right selects the word",
            vec![named(ArrowLeft, cmd), named(ArrowRight, option | shift)],
            "X world",
        ),
        (
            "Option+Shift+Left twice selects two words",
            vec![
                named(ArrowLeft, option | shift),
                named(ArrowLeft, option | shift),
            ],
            "X",
        ),
        (
            "Left drops a selection at its start",
            vec![
                named(ArrowLeft, option | shift),
                named(ArrowLeft, Modifiers::empty()),
            ],
            "hello Xworld",
        ),
        (
            "Right drops a selection at its end",
            vec![
                named(ArrowLeft, cmd),
                named(ArrowRight, option | shift),
                named(ArrowRight, Modifiers::empty()),
            ],
            "helloX world",
        ),
        (
            "Shift+Left selects a character",
            vec![named(ArrowLeft, shift), named(ArrowLeft, shift)],
            "hello worX",
        ),
        (
            "Option+Delete takes the word",
            vec![named(Backspace, option)],
            "hello X",
        ),
        (
            "Cmd+Delete takes the line",
            vec![named(Backspace, cmd)],
            "X",
        ),
        (
            "Ctrl+A goes to the start",
            vec![letter("a", ctrl)],
            "Xhello world",
        ),
        (
            "Ctrl+E goes to the end",
            vec![letter("a", ctrl), letter("e", ctrl)],
            "hello worldX",
        ),
        ("Ctrl+B goes back", vec![letter("b", ctrl)], "hello worlXd"),
        (
            "Ctrl+H deletes back",
            vec![letter("h", ctrl)],
            "hello worlX",
        ),
        (
            "Ctrl+K takes the rest",
            vec![letter("a", ctrl), letter("f", ctrl), letter("k", ctrl)],
            "hX",
        ),
        (
            "an unbound Cmd chord types nothing",
            vec![letter("q", cmd), letter("j", cmd)],
            "hello worldX",
        ),
        (
            "an unbound Ctrl chord types nothing",
            vec![letter("j", ctrl)],
            "hello worldX",
        ),
        (
            "Home goes to the start",
            vec![named(Home, Modifiers::empty())],
            "Xhello world",
        ),
        (
            "Shift+Home selects to the start",
            vec![named(Home, shift)],
            "X",
        ),
    ];
    let mut wrong = Vec::new();
    for kind in [Kind::Text, Kind::Search, Kind::Wiped] {
        for (name, chords, want) in &cases {
            let got = after(kind, "hello world", chords);
            if got != *want {
                wrong.push(format!("{kind:?}: {name}: got {got:?}, want {want:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

#[test]
fn an_app_chord_passes_a_focused_field() {
    let heard = Rc::new(RefCell::new(Vec::<String>::new()));
    let log = heard.clone();
    let (mut test, _) = TestingRunner::new(
        move || {
            isle_ui::use_mac_editing();
            use_provide_context(|| {
                ThemeContext(State::create(Rc::new(
                    Source::shipped().theme(&Appearance::default()).unwrap(),
                )))
            });
            use_provide_context(GlassShapes::default);
            let value = use_state(String::new);
            let log = log.clone();
            rect()
                .expanded()
                .padding(20.)
                .on_global_key_down(move |e: Event<KeyboardEventData>| {
                    if e.modifiers.contains(Modifiers::META) {
                        log.borrow_mut().push(format!("{:?}", e.key));
                    }
                })
                .child(TextField::new(value, "Name"))
        },
        (400., 200.).into(),
        |_| {},
        1.,
    );
    for _ in 0..4 {
        test.sync_and_update();
    }
    test.click_cursor((300., 34.));
    test.sync_and_update();
    for c in ["q", "a"] {
        test.press_key_with_modifiers(Key::Character(c.into()), Modifiers::META);
        test.sync_and_update();
    }
    assert_eq!(
        *heard.borrow(),
        vec![format!("{:?}", Key::Character("q".into()))]
    );
}

#[test]
fn an_edited_line_draws_a_selection_that_moved_alone() {
    let slot = Rc::new(RefCell::new(None));
    let out = slot.clone();
    let (mut test, _) = TestingRunner::new(
        move || {
            use_provide_context(|| {
                ThemeContext(State::create(Rc::new(
                    Source::shipped().theme(&Appearance::default()).unwrap(),
                )))
            });
            let theme = isle_ui::use_theme();
            let holder = use_state(ParagraphHolder::default);
            let chosen = use_state(|| None::<std::ops::Range<usize>>);
            *out.borrow_mut() = Some(chosen);
            let shown = chosen.read().clone();
            rect().expanded().child(isle_ui::text::edited(
                &theme,
                holder.read().clone(),
                "night light",
                Color::BLACK,
                Some(11),
                shown,
            ))
        },
        (400., 200.).into(),
        |_| {},
        1.,
    );
    test.sync_and_update();
    let mut chosen = slot.borrow().unwrap();
    chosen.set(Some(6..11));
    test.sync_and_update();
    test.render();
    let highlights = test.find(|_, e| Some(Paragraph::try_downcast(e)?.highlights.clone()));
    assert_eq!(highlights, Some(vec![(6, 11)]));
}
