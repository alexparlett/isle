//! A field's text in a wiped buffer: a caret, a selection and the edits a macOS text field
//! makes, by character, with the one table of which key makes which edit (B143). A secure field
//! moves and deletes by its whole text where a plain one goes by words, as `NSSecureTextField`
//! does.

use std::fmt;

use freya::prelude::{Key, Modifiers, NamedKey};
use zeroize::{Zeroize, Zeroizing};

/// The longest text the field takes, in bytes.
pub const LIMIT: usize = 512;

pub struct EditText {
    /// Its capacity is set once, so an edit never reallocates and leaves a copy behind.
    text: Zeroizing<String>,
    /// The caret, in characters.
    caret: usize,
    /// The selection's other end, when there is one.
    anchor: Option<usize>,
    /// Counts every change, so a view knows to draw it again.
    revision: u64,
}

impl Clone for EditText {
    fn clone(&self) -> Self {
        let mut copy = Self::default();
        copy.text.push_str(&self.text);
        copy.caret = self.caret;
        copy.anchor = self.anchor;
        copy.revision = self.revision;
        copy
    }
}

impl fmt::Debug for EditText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EditText")
            .field("chars", &self.chars())
            .field("caret", &self.caret)
            .field("selection", &self.selection())
            .finish()
    }
}

impl PartialEq for EditText {
    fn eq(&self, other: &Self) -> bool {
        *self.text == *other.text && self.caret == other.caret && self.anchor == other.anchor
    }
}

impl Eq for EditText {}

impl Default for EditText {
    fn default() -> Self {
        Self {
            text: Zeroizing::new(String::with_capacity(LIMIT + 4)),
            caret: 0,
            anchor: None,
            revision: 0,
        }
    }
}

impl Zeroize for EditText {
    fn zeroize(&mut self) {
        self.text.zeroize();
        self.caret = 0;
        self.anchor = None;
        self.revision += 1;
    }
}

/// Where a move goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum To {
    Left,
    Right,
    WordLeft,
    WordRight,
    Start,
    End,
}

/// The modifiers held, as a Mac names them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Held {
    pub cmd: bool,
    pub option: bool,
    pub ctrl: bool,
    pub shift: bool,
}

/// A key as a field reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press<'a> {
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    Backspace,
    Delete,
    Char(&'a str),
}

/// What a key does to a field.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Edit {
    /// Moves the caret; `extend` grows the selection instead.
    Move { to: To, extend: bool },
    /// Deletes the selection, else from the caret to `To`.
    Delete(To),
    SelectAll,
    /// The owner reads the clipboard: a field without one asks for it.
    Paste,
    /// Copy and Cut, which a secure field refuses.
    Copy,
    Cut,
}

impl Edit {
    /// Whether it repeats while its key is held.
    pub fn repeats(self) -> bool {
        matches!(self, Self::Move { .. } | Self::Delete(_))
    }
}

/// The edit `press` makes with `held`, as every macOS text field reads it; None for a key that
/// edits nothing, typing included.
pub fn read(press: Press<'_>, held: Held) -> Option<Edit> {
    // Control with an arrow or a deletion is the desktop's, as Control+arrows are on a Mac.
    if held.ctrl && !matches!(press, Press::Char(_)) {
        return None;
    }
    let along = |plain: To, word: To, line: To| {
        if held.cmd {
            line
        } else if held.option {
            word
        } else {
            plain
        }
    };
    let go = |to: To| Edit::Move { to, extend: held.shift };
    Some(match press {
        Press::Left => go(along(To::Left, To::WordLeft, To::Start)),
        Press::Right => go(along(To::Right, To::WordRight, To::End)),
        Press::Up | Press::Home => go(To::Start),
        Press::Down | Press::End => go(To::End),
        Press::Backspace => Edit::Delete(along(To::Left, To::WordLeft, To::Start)),
        Press::Delete => Edit::Delete(along(To::Right, To::WordRight, To::End)),
        Press::Char(c) if held.cmd && !held.ctrl => match c.to_lowercase().as_str() {
            "a" if !held.shift => Edit::SelectAll,
            "v" => Edit::Paste,
            "c" => Edit::Copy,
            "x" => Edit::Cut,
            _ => return None,
        },
        // The Emacs keys, on Control alone.
        Press::Char(c) if held.ctrl && !held.cmd && !held.option => {
            match c.to_lowercase().as_str() {
                "a" | "p" => go(To::Start),
                "e" | "n" => go(To::End),
                "b" => go(To::Left),
                "f" => go(To::Right),
                "h" => Edit::Delete(To::Left),
                "d" => Edit::Delete(To::Right),
                "k" => Edit::Delete(To::End),
                _ => return None,
            }
        }
        Press::Char(_) => return None,
    })
}

/// Whether `held` keeps a character from being typed: Cmd or Control. Option types its
/// characters.
pub fn types(held: Held) -> bool {
    !held.cmd && !held.ctrl
}

/// Whether a focused field keeps `key` from its window: typing and the edits, undo and redo
/// included. A Cmd or Control chord it has no use for goes on to the app's commands.
pub fn field_keeps(key: &Key, modifiers: Modifiers, mac: bool) -> bool {
    let Some((press, held)) = from_freya(key, modifiers, mac) else {
        return true;
    };
    let undo = held.cmd && matches!(press, Press::Char(c) if c.eq_ignore_ascii_case("z"));
    read(press, held).is_some() || undo || types(held)
}

/// A Freya key as a field reads it, with the modifiers named as a Mac names them. In an app
/// (`mac`) Cmd is Meta and Option is Alt. The shell's surfaces get keys translated (B21): Cmd
/// arrives as Control, Option+arrows as Control+arrows, and the Control keys as their motions.
pub fn from_freya(key: &Key, modifiers: Modifiers, mac: bool) -> Option<(Press<'_>, Held)> {
    let press = match key {
        Key::Named(NamedKey::ArrowLeft) => Press::Left,
        Key::Named(NamedKey::ArrowRight) => Press::Right,
        Key::Named(NamedKey::ArrowUp) => Press::Up,
        Key::Named(NamedKey::ArrowDown) => Press::Down,
        Key::Named(NamedKey::Home) => Press::Home,
        Key::Named(NamedKey::End) => Press::End,
        Key::Named(NamedKey::Backspace) => Press::Backspace,
        Key::Named(NamedKey::Delete) => Press::Delete,
        Key::Character(c) => Press::Char(c),
        _ => return None,
    };
    let (ctrl, alt, meta) = (
        modifiers.contains(Modifiers::CONTROL),
        modifiers.contains(Modifiers::ALT),
        modifiers.contains(Modifiers::META),
    );
    let shift = modifiers.contains(Modifiers::SHIFT);
    let held = if mac {
        Held { cmd: meta, option: alt, ctrl, shift }
    } else if matches!(press, Press::Char(_)) {
        Held { cmd: ctrl || meta, option: alt, ctrl: false, shift }
    } else {
        Held { cmd: meta, option: ctrl || alt, ctrl: false, shift }
    };
    Some((press, held))
}

impl EditText {
    pub fn as_str(&self) -> &str {
        &self.text
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    pub fn chars(&self) -> usize {
        self.text.chars().count()
    }

    pub fn caret(&self) -> usize {
        self.caret
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// The selected characters, when any are.
    pub fn selection(&self) -> Option<std::ops::Range<usize>> {
        let anchor = self.anchor?;
        (anchor != self.caret).then(|| anchor.min(self.caret)..anchor.max(self.caret))
    }

    fn byte(&self, at: usize) -> usize {
        self.text
            .char_indices()
            .nth(at)
            .map_or(self.text.len(), |(i, _)| i)
    }

    /// Where `to` lands from the caret.
    fn target(&self, to: To, secure: bool) -> usize {
        let chars: Vec<char> = self.text.chars().collect();
        let word = |c: &char| c.is_alphanumeric();
        match to {
            To::Left => self.caret.saturating_sub(1),
            To::Right => (self.caret + 1).min(chars.len()),
            To::Start => 0,
            To::End => chars.len(),
            To::WordLeft if secure => 0,
            To::WordRight if secure => chars.len(),
            To::WordLeft => {
                let mut at = self.caret;
                while at > 0 && !word(&chars[at - 1]) {
                    at -= 1;
                }
                while at > 0 && word(&chars[at - 1]) {
                    at -= 1;
                }
                at
            }
            To::WordRight => {
                let mut at = self.caret;
                while at < chars.len() && !word(&chars[at]) {
                    at += 1;
                }
                while at < chars.len() && word(&chars[at]) {
                    at += 1;
                }
                at
            }
        }
    }

    /// Moves the caret; `extend` grows the selection instead. A plain Left or Right with a
    /// selection lands on its edge.
    pub fn move_caret(&mut self, to: To, secure: bool, extend: bool) {
        self.revision += 1;
        if !extend && let Some(range) = self.selection() {
            self.anchor = None;
            self.caret = match to {
                To::Left => range.start,
                To::Right => range.end,
                _ => self.target(to, secure),
            };
            return;
        }
        let target = self.target(to, secure);
        if extend {
            self.anchor.get_or_insert(self.caret);
        } else {
            self.anchor = None;
        }
        self.caret = target;
    }

    pub fn select_all(&mut self) {
        self.revision += 1;
        self.anchor = Some(0);
        self.caret = self.chars();
    }

    /// Takes out the selection; whether there was one.
    fn delete_selection(&mut self) -> bool {
        let Some(range) = self.selection() else {
            self.anchor = None;
            return false;
        };
        let (start, end) = (self.byte(range.start), self.byte(range.end));
        self.text.replace_range(start..end, "");
        self.caret = range.start;
        self.anchor = None;
        true
    }

    /// Deletes the selection, else from the caret to where `to` lands.
    pub fn delete(&mut self, to: To, secure: bool) {
        self.revision += 1;
        if self.delete_selection() {
            return;
        }
        let target = self.target(to, secure);
        let (from, until) = (self.caret.min(target), self.caret.max(target));
        let (start, end) = (self.byte(from), self.byte(until));
        self.text.replace_range(start..end, "");
        self.caret = from;
    }

    /// Makes `edit`; whether it was one the buffer makes itself. Paste, Copy and Cut are the
    /// owner's.
    pub fn apply(&mut self, edit: Edit, secure: bool) -> bool {
        match edit {
            Edit::Move { to, extend } => self.move_caret(to, secure, extend),
            Edit::Delete(to) => self.delete(to, secure),
            Edit::SelectAll => self.select_all(),
            Edit::Paste | Edit::Copy | Edit::Cut => return false,
        }
        true
    }

    /// The selected text, when any is.
    pub fn selected_text(&self) -> Option<&str> {
        let range = self.selection()?;
        Some(&self.text[self.byte(range.start)..self.byte(range.end)])
    }

    /// Replaces the whole text, the caret at its end and nothing selected.
    pub fn set(&mut self, text: &str) {
        self.zeroize();
        self.insert(text.chars());
    }

    /// Puts the caret at `at`, in characters; `extend` selects from where it was.
    pub fn place(&mut self, at: usize, extend: bool) {
        self.revision += 1;
        if extend {
            self.anchor.get_or_insert(self.caret);
        } else {
            self.anchor = None;
        }
        self.caret = at.min(self.chars());
    }

    /// Selects the word at `at`, or everything in a secure field.
    pub fn select_word(&mut self, at: usize, secure: bool) {
        if secure {
            self.select_all();
            return;
        }
        let chars: Vec<char> = self.text.chars().collect();
        let at = at.min(chars.len());
        let word = |c: &char| c.is_alphanumeric();
        let kind = chars.get(at).or_else(|| at.checked_sub(1).and_then(|i| chars.get(i)));
        let Some(kind) = kind.map(word) else {
            return;
        };
        let (mut start, mut end) = (at, at);
        while start > 0 && word(&chars[start - 1]) == kind {
            start -= 1;
        }
        while end < chars.len() && word(&chars[end]) == kind {
            end += 1;
        }
        self.revision += 1;
        self.anchor = Some(start);
        self.caret = end;
    }

    /// Types `chars` at the caret over the selection, up to the limit; whether any went in.
    pub fn insert(&mut self, chars: impl Iterator<Item = char>) -> bool {
        self.revision += 1;
        self.delete_selection();
        let mut took = false;
        for c in chars {
            if self.text.len() + c.len_utf8() > LIMIT {
                break;
            }
            let at = self.byte(self.caret);
            self.text.insert(at, c);
            self.caret += 1;
            took = true;
        }
        took
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(text: &str) -> EditText {
        let mut f = EditText::default();
        f.insert(text.chars());
        f
    }

    #[test]
    fn typing_goes_in_at_the_caret() {
        let mut f = field("helo");
        f.move_caret(To::Left, true, false);
        f.insert("l".chars());
        assert_eq!((f.as_str(), f.caret()), ("hello", 4));
    }

    #[test]
    fn shift_selects_and_typing_replaces_it() {
        let mut f = field("hunter2");
        f.move_caret(To::Left, true, true);
        f.move_caret(To::Left, true, true);
        assert_eq!(f.selection(), Some(5..7));
        f.insert("99".chars());
        assert_eq!(f.as_str(), "hunte99");
        assert_eq!(f.selection(), None);
    }

    #[test]
    fn left_with_a_selection_lands_on_its_start() {
        let mut f = field("abc");
        f.select_all();
        f.move_caret(To::Left, true, false);
        assert_eq!((f.caret(), f.selection()), (0, None));
    }

    #[test]
    fn a_secure_field_goes_by_its_whole_text_a_plain_one_by_words() {
        let mut f = field("one two");
        f.move_caret(To::WordLeft, true, false);
        assert_eq!(f.caret(), 0);
        f.move_caret(To::End, true, false);
        f.move_caret(To::WordLeft, false, false);
        assert_eq!(f.caret(), 4);
        f.delete(To::WordLeft, false);
        assert_eq!(f.as_str(), "two");
    }

    #[test]
    fn deleting_backward_forward_and_to_the_ends() {
        let mut f = field("abcdef");
        f.move_caret(To::Left, true, false);
        f.move_caret(To::Left, true, false);
        f.delete(To::Left, true);
        assert_eq!(f.as_str(), "abcef");
        f.delete(To::Right, true);
        assert_eq!(f.as_str(), "abcf");
        f.delete(To::End, true);
        assert_eq!(f.as_str(), "abc");
        f.delete(To::Start, true);
        assert_eq!((f.as_str(), f.caret()), ("", 0));
    }

    #[test]
    fn characters_beyond_ascii_are_whole() {
        let mut f = field("pä§");
        f.move_caret(To::Left, true, false);
        f.delete(To::Left, true);
        assert_eq!(f.as_str(), "p§");
    }

    fn held(cmd: bool, option: bool, ctrl: bool, shift: bool) -> Held {
        Held { cmd, option, ctrl, shift }
    }

    #[test]
    fn the_table_reads_the_mac_chords() {
        let plain = Held::default();
        let go = |to, extend| Some(Edit::Move { to, extend });
        assert_eq!(read(Press::Left, plain), go(To::Left, false));
        assert_eq!(read(Press::Left, held(false, true, false, true)), go(To::WordLeft, true));
        assert_eq!(read(Press::Right, held(true, false, false, true)), go(To::End, true));
        assert_eq!(read(Press::Right, held(true, false, false, false)), go(To::End, false));
        assert_eq!(read(Press::Left, held(true, false, false, false)), go(To::Start, false));
        assert_eq!(read(Press::Left, held(true, false, false, true)), go(To::Start, true));
        assert_eq!(read(Press::Right, held(false, true, false, false)), go(To::WordRight, false));
        assert_eq!(read(Press::Right, held(false, true, false, true)), go(To::WordRight, true));
        assert_eq!(read(Press::Left, held(false, true, false, false)), go(To::WordLeft, false));
        assert_eq!(read(Press::Backspace, held(false, true, false, false)), Some(Edit::Delete(To::WordLeft)));
        assert_eq!(read(Press::Backspace, held(true, false, false, false)), Some(Edit::Delete(To::Start)));
        assert_eq!(read(Press::Char("a"), held(true, false, false, false)), Some(Edit::SelectAll));
        assert_eq!(read(Press::Char("a"), held(false, false, true, false)), go(To::Start, false));
        assert_eq!(read(Press::Char("e"), held(false, false, true, true)), go(To::End, true));
        assert_eq!(read(Press::Char("k"), held(false, false, true, false)), Some(Edit::Delete(To::End)));
        assert_eq!(read(Press::Char("q"), held(true, false, false, false)), None);
        assert_eq!(read(Press::Char("a"), plain), None);
        assert_eq!(read(Press::Left, held(false, false, true, false)), None);
    }

    #[test]
    fn an_app_and_the_shell_read_to_the_same_edits() {
        let mac = |k: Key, m| {
            let (p, h) = from_freya(&k, m, true).unwrap();
            read(p, h)
        };
        let shell = |k: Key, m| {
            let (p, h) = from_freya(&k, m, false).unwrap();
            read(p, h)
        };
        let (left, a) = (Key::Named(NamedKey::ArrowLeft), Key::Character("a".into()));
        assert_eq!(mac(left.clone(), Modifiers::ALT), shell(left.clone(), Modifiers::CONTROL));
        assert_eq!(mac(a.clone(), Modifiers::META), shell(a.clone(), Modifiers::CONTROL));
        assert_eq!(mac(a, Modifiers::META), Some(Edit::SelectAll));
        assert_eq!(
            mac(left, Modifiers::META | Modifiers::SHIFT),
            shell(Key::Named(NamedKey::Home), Modifiers::SHIFT)
        );
    }

    #[test]
    fn a_field_lets_the_app_chords_through() {
        let char = |c: &str| Key::Character(c.into());
        assert!(field_keeps(&char("a"), Modifiers::empty(), true));
        assert!(field_keeps(&char("a"), Modifiers::META, true));
        assert!(field_keeps(&char("z"), Modifiers::META | Modifiers::SHIFT, true));
        assert!(field_keeps(&char("a"), Modifiers::CONTROL, true));
        assert!(field_keeps(&char("é"), Modifiers::ALT, true));
        assert!(!field_keeps(&char("q"), Modifiers::META, true));
        assert!(!field_keeps(&char(","), Modifiers::META, true));
        assert!(!field_keeps(&char("w"), Modifiers::META, true));
    }

    #[test]
    fn a_double_click_takes_the_word_or_the_run_of_spaces() {
        let mut f = field("one  two");
        f.select_word(1, false);
        assert_eq!(f.selected_text(), Some("one"));
        f.select_word(4, false);
        assert_eq!(f.selected_text(), Some("  "));
        f.select_word(8, false);
        assert_eq!(f.selected_text(), Some("two"));
        f.select_word(1, true);
        assert_eq!(f.selected_text(), Some("one  two"));
    }

    #[test]
    fn a_clone_keeps_the_room_to_grow() {
        let f = field("abc");
        let copy = f.clone();
        assert_eq!(copy, f);
        assert_eq!(copy.text.capacity(), f.text.capacity());
    }

    #[test]
    fn the_limit_holds_and_nothing_reallocates() {
        let mut f = EditText::default();
        let before = f.text.capacity();
        f.insert(std::iter::repeat_n('x', LIMIT + 10));
        assert_eq!(f.as_str().len(), LIMIT);
        assert_eq!(f.text.capacity(), before);
    }
}
