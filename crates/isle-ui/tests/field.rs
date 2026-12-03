//! A wiped field takes the keys typed into it, focused by a click or as it appears, and edits
//! as a macOS text field with Cmd as an app gets it and as the shell gets it translated.

use std::rc::Rc;

use freya::prelude::*;
use freya_testing::TestingRunner;
use isle_tokens::{Appearance, Source};
use isle_ui::{Field, FieldText, GlassShapes, ThemeContext};

fn run(auto: bool) -> (TestingRunner, FieldText) {
    run_on(auto, TargetPlatform::Linux)
}

fn run_on(auto: bool, platform: TargetPlatform) -> (TestingRunner, FieldText) {
    let text: FieldText = FieldText::default();
    let inner = text.clone();
    let (test, _) = TestingRunner::new(
        move || {
            use_provide_context(|| {
                ThemeContext(State::create(Rc::new(
                    Source::shipped().theme(&Appearance::default()).unwrap(),
                )))
            });
            use_provide_context(GlassShapes::default);
            rect().expanded().padding(20.).child(
                Field::new(inner.clone(), "Passphrase")
                    .secret(true)
                    .auto_focus(auto),
            )
        },
        (400., 200.).into(),
        move |runner| {
            runner.provide_root_context(|| platform);
        },
        1.,
    );
    (test, text)
}

fn typed(test: &mut TestingRunner) {
    for _ in 0..4 {
        test.sync_and_update();
    }
    for c in "abc".chars() {
        test.press_key(Key::Character(c.to_string()));
        test.sync_and_update();
    }
}

#[test]
fn a_field_focused_as_it_appears_takes_keys() {
    let (mut test, text) = run(true);
    typed(&mut test);
    assert_eq!(text.borrow().as_str(), "abc");
}

#[test]
fn a_field_clicked_takes_keys() {
    let (mut test, text) = run(false);
    for _ in 0..4 {
        test.sync_and_update();
    }
    test.click_cursor((100., 35.));
    typed(&mut test);
    assert_eq!(text.borrow().as_str(), "abc");
}

fn chord(test: &mut TestingRunner, key: Key, modifiers: Modifiers) {
    test.press_key_with_modifiers(key, modifiers);
    test.sync_and_update();
}

fn letter(c: &str) -> Key {
    Key::Character(c.into())
}

#[test]
fn the_shell_takes_cmd_as_ctrl_select_all_word_and_line_keys() {
    let (mut test, text) = run_on(true, TargetPlatform::Linux);
    typed(&mut test);
    chord(&mut test, letter("a"), Modifiers::CONTROL);
    assert_eq!(text.borrow().selection(), Some(0..3));
    chord(&mut test, letter("x"), Modifiers::empty());
    assert_eq!(text.borrow().as_str(), "x");
    for c in "yz".chars() {
        chord(&mut test, letter(&c.to_string()), Modifiers::empty());
    }
    chord(&mut test, Key::Named(NamedKey::Home), Modifiers::empty());
    chord(&mut test, letter("w"), Modifiers::empty());
    assert_eq!(text.borrow().as_str(), "wxyz");
    chord(&mut test, Key::Named(NamedKey::End), Modifiers::SHIFT);
    chord(
        &mut test,
        Key::Named(NamedKey::Backspace),
        Modifiers::empty(),
    );
    assert_eq!(text.borrow().as_str(), "w");
    chord(
        &mut test,
        Key::Named(NamedKey::Backspace),
        Modifiers::CONTROL,
    );
    assert_eq!(
        text.borrow().as_str(),
        "",
        "a secure field deletes its whole text by word"
    );
}

#[test]
fn an_app_takes_cmd_option_and_the_emacs_keys() {
    let (mut test, text) = run_on(true, TargetPlatform::MacOs);
    typed(&mut test);
    chord(&mut test, Key::Named(NamedKey::ArrowLeft), Modifiers::META);
    assert_eq!(text.borrow().caret(), 0);
    chord(&mut test, letter("e"), Modifiers::CONTROL);
    assert_eq!(text.borrow().caret(), 3);
    chord(&mut test, Key::Named(NamedKey::ArrowLeft), Modifiers::SHIFT);
    assert_eq!(text.borrow().selection(), Some(2..3));
    chord(&mut test, letter("a"), Modifiers::META);
    assert_eq!(text.borrow().selection(), Some(0..3));
    chord(&mut test, letter("c"), Modifiers::META);
    chord(&mut test, letter("a"), Modifiers::CONTROL);
    chord(&mut test, letter("k"), Modifiers::CONTROL);
    assert_eq!(text.borrow().as_str(), "");
}

#[test]
fn paste_goes_to_the_owner_where_the_tree_has_no_clipboard() {
    let text: FieldText = FieldText::default();
    let asked = Rc::new(std::cell::Cell::new(0));
    let (inner, seen) = (text.clone(), asked.clone());
    let (mut test, _) = TestingRunner::new(
        move || {
            use_provide_context(|| {
                ThemeContext(State::create(Rc::new(
                    Source::shipped().theme(&Appearance::default()).unwrap(),
                )))
            });
            use_provide_context(GlassShapes::default);
            let seen = seen.clone();
            rect().expanded().padding(20.).child(
                Field::new(inner.clone(), "Passphrase")
                    .secret(true)
                    .auto_focus(true)
                    .on_paste(move |_| seen.set(seen.get() + 1)),
            )
        },
        (400., 200.).into(),
        |runner| {
            runner.provide_root_context(|| TargetPlatform::Linux);
        },
        1.,
    );
    typed(&mut test);
    chord(&mut test, letter("v"), Modifiers::CONTROL);
    assert_eq!(asked.get(), 1);
    assert!(isle_ui::field::paste_into(&text, "d\ne"));
    assert_eq!(text.borrow().as_str(), "abcde");
}

/// A field holding `start`, shown in the clear unless `secret`.
fn holding(start: &str, secret: bool) -> (TestingRunner, FieldText) {
    let text: FieldText = FieldText::default();
    text.borrow_mut().set(start);
    let inner = text.clone();
    let (mut test, _) = TestingRunner::new(
        move || {
            use_provide_context(|| {
                ThemeContext(State::create(Rc::new(
                    Source::shipped().theme(&Appearance::default()).unwrap(),
                )))
            });
            use_provide_context(GlassShapes::default);
            rect()
                .expanded()
                .padding(20.)
                .child(Field::new(inner.clone(), "Name").secret(secret))
        },
        (400., 200.).into(),
        |runner| {
            runner.provide_root_context(|| TargetPlatform::MacOs);
        },
        1.,
    );
    for _ in 0..4 {
        test.sync_and_update();
    }
    (test, text)
}

#[test]
fn a_click_puts_the_caret_where_it_lands() {
    let (mut test, text) = holding("hello world", false);
    test.click_cursor((29., 34.));
    test.sync_and_update();
    assert_eq!((text.borrow().caret(), text.borrow().selection()), (0, None));
    test.click_cursor((360., 34.));
    test.sync_and_update();
    assert_eq!(text.borrow().caret(), 11);
}

#[test]
fn a_drag_selects_and_a_click_drops_it() {
    let (mut test, text) = holding("hello world", false);
    // In small steps, each inside the text, as a hand drags.
    test.press_cursor((29., 34.));
    test.sync_and_update();
    for x in [35., 41., 47.] {
        test.move_cursor((x, 34.));
        test.sync_and_update();
    }
    let part = text.borrow().selection().expect("a selection");
    assert!(part.start == 0 && part.end > 1 && part.end < 11, "{part:?}");
    test.move_cursor((360., 34.));
    test.sync_and_update();
    test.release_cursor((360., 34.));
    test.sync_and_update();
    assert_eq!(text.borrow().selection(), Some(0..11));

    test.click_cursor((29., 34.));
    test.sync_and_update();
    assert_eq!(text.borrow().selection(), None);
    chord(&mut test, Key::Named(NamedKey::ArrowRight), Modifiers::ALT | Modifiers::SHIFT);
    assert_eq!(text.borrow().selected_text(), Some("hello"));
}

#[test]
fn a_double_click_takes_a_word_or_a_whole_secret() {
    let (mut test, text) = holding("hello world", false);
    test.click_cursor((32., 34.));
    test.click_cursor((32., 34.));
    test.sync_and_update();
    assert_eq!(text.borrow().selected_text(), Some("hello"));
    test.click_cursor((32., 34.));
    test.sync_and_update();
    assert_eq!(text.borrow().selected_text(), Some("hello world"));

    let (mut test, text) = holding("hunter2 hunter3", true);
    test.click_cursor((32., 34.));
    test.click_cursor((32., 34.));
    test.sync_and_update();
    assert_eq!(text.borrow().selection(), Some(0..15));
}
