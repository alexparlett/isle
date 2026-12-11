//! The on-screen keyboard's completions: a word list searched by prefix, and the word being
//! typed on the keyboard. Nothing typed is kept.

use std::path::{Path, PathBuf};

/// Where Isle's own ranked lists are installed, one word per line, most frequent first.
pub const SHIPPED: &str = "/usr/share/isle/words";

/// Words in prefix order, each with its rank: lower is likelier.
#[derive(Clone, Debug, Default)]
pub struct Words {
    sorted: Vec<(String, u32)>,
}

impl Words {
    /// A ranked list, most frequent first.
    pub fn ranked(text: &str) -> Self {
        Self::build(text.lines().enumerate().map(|(i, w)| (w, i as u32)))
    }

    /// An unranked list such as `/usr/share/dict`'s: shorter words rank first.
    pub fn unranked(text: &str) -> Self {
        Self::build(text.lines().map(|w| (w, w.chars().count() as u32)))
    }

    fn build<'a>(lines: impl Iterator<Item = (&'a str, u32)>) -> Self {
        let mut sorted: Vec<(String, u32)> = lines
            .map(|(w, r)| (w.trim(), r))
            .filter(|(w, _)| {
                !w.is_empty() && !w.contains('\'') && w.chars().all(char::is_alphabetic)
            })
            .map(|(w, r)| (w.to_lowercase(), r))
            .collect();
        sorted.sort();
        sorted.dedup_by(|a, b| a.0 == b.0);
        Words { sorted }
    }

    /// The list for a layout's language: Isle's ranked list for it, else the system's
    /// dictionary for it unranked, else none.
    pub fn for_layout(layout: &str) -> Self {
        let shipped = std::env::var_os("ISLE_WORDS_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(SHIPPED));
        let language = language_of(layout);
        if let Ok(text) = std::fs::read_to_string(shipped.join(format!("{language}.txt"))) {
            return Self::ranked(&text);
        }
        for name in dict_names(layout) {
            if let Ok(text) = std::fs::read_to_string(Path::new("/usr/share/dict").join(name)) {
                return Self::unranked(&text);
            }
        }
        Self::default()
    }

    pub fn is_empty(&self) -> bool {
        self.sorted.is_empty()
    }

    /// Up to three words completing `prefix`, likeliest in the middle, in the prefix's case.
    pub fn complete(&self, prefix: &str) -> Vec<String> {
        if prefix.is_empty() {
            return Vec::new();
        }
        let lower = prefix.to_lowercase();
        let start = self.sorted.partition_point(|(w, _)| w.as_str() < lower.as_str());
        let mut found: Vec<&(String, u32)> = self.sorted[start..]
            .iter()
            .take_while(|(w, _)| w.starts_with(&lower))
            .filter(|(w, _)| *w != lower)
            .collect();
        found.sort_by_key(|(w, r)| (*r, w.len()));
        let cased = |w: &str| recase(w, prefix);
        let mut out: Vec<String> = found.iter().take(3).map(|(w, _)| cased(w)).collect();
        if out.len() >= 2 {
            out.swap(0, 1);
        }
        out
    }
}

/// `word` in the case the user began it in: capitalised, all capitals, or as listed.
fn recase(word: &str, prefix: &str) -> String {
    let letters: Vec<char> = prefix.chars().filter(|c| c.is_alphabetic()).collect();
    if letters.len() > 1 && letters.iter().all(|c| c.is_uppercase()) {
        return word.to_uppercase();
    }
    if letters.first().is_some_and(|c| c.is_uppercase()) {
        let mut chars = word.chars();
        return match chars.next() {
            Some(first) => first.to_uppercase().chain(chars).collect(),
            None => String::new(),
        };
    }
    word.to_owned()
}

fn language_of(layout: &str) -> &str {
    match layout {
        "us" | "gb" | "au" | "ca" | "ie" | "nz" | "za" | "" => "en",
        "de" | "at" | "ch" => "de",
        "fr" | "be" => "fr",
        "es" | "latam" => "es",
        "it" => "it",
        "fi" => "fi",
        other => other,
    }
}

fn dict_names(layout: &str) -> &'static [&'static str] {
    match layout {
        "gb" | "ie" => &["british-english", "british", "words"],
        "us" | "ca" | "au" | "nz" | "za" | "" => &["american-english", "usa", "words"],
        "de" | "at" | "ch" => &["ngerman", "german"],
        "fr" | "be" => &["french"],
        "es" | "latam" => &["spanish"],
        "it" => &["italian"],
        "fi" => &["finnish"],
        _ => &[],
    }
}

/// The word being typed on the on-screen keyboard: its letters since the last space,
/// punctuation, arrow, click elsewhere or change of focus.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UnderWay {
    word: String,
}

impl UnderWay {
    pub fn word(&self) -> &str {
        &self.word
    }

    /// Text typed on the keyboard: a letter extends the word, anything else ends it.
    pub fn typed(&mut self, text: &str) {
        for c in text.chars() {
            if c.is_alphabetic() {
                self.word.push(c);
            } else {
                self.word.clear();
            }
        }
    }

    /// Delete takes the last letter back.
    pub fn deleted(&mut self) {
        self.word.pop();
    }

    pub fn reset(&mut self) {
        self.word.clear();
    }

    /// How many letters a suggestion replaces.
    pub fn len(&self) -> usize {
        self.word.chars().count()
    }

    pub fn is_empty(&self) -> bool {
        self.word.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RANKED: &str = "the\nof\nand\nkey\nkeyboard\nkeep\nkept\nkeys\nkeynote\nkeyb\n";

    #[test]
    fn a_prefix_gives_the_three_likeliest_with_the_first_in_the_middle() {
        let words = Words::ranked(RANKED);
        assert_eq!(words.complete("ke"), vec!["keyboard", "key", "keep"]);
        assert_eq!(words.complete("keyb"), vec!["keyboard"], "the word typed is not offered");
        assert!(words.complete("zz").is_empty());
        assert!(words.complete("").is_empty());
    }

    #[test]
    fn suggestions_take_the_case_the_word_was_begun_in() {
        let words = Words::ranked(RANKED);
        assert_eq!(words.complete("Ke")[1], "Key");
        assert_eq!(words.complete("KE")[1], "KEY");
    }

    #[test]
    fn the_shipped_english_list_is_ranked_and_read_whole() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/words");
        let words = Words::ranked(&std::fs::read_to_string(dir.join("en.txt")).unwrap());
        assert_eq!(words.sorted.len(), 50_000, "every line is a word the list keeps");
        assert_eq!(words.complete("ke"), vec!["key", "keep", "kept"]);
        assert_eq!(words.complete("caf"), vec!["café", "cafe", "caffeine"]);
    }

    #[test]
    fn an_unranked_list_puts_shorter_words_first_and_drops_possessives() {
        let words = Words::unranked("keyboards\nkey's\nkeys\nkey\nkeyboard\n");
        assert_eq!(words.complete("ke"), vec!["keys", "key", "keyboard"]);
    }

    #[test]
    fn the_word_under_way_is_the_letters_since_anything_else() {
        let mut word = UnderWay::default();
        word.typed("ke");
        word.typed("y");
        assert_eq!(word.word(), "key");
        word.deleted();
        assert_eq!(word.word(), "ke");
        word.typed(" ");
        assert!(word.is_empty());
        word.typed("ab,c");
        assert_eq!(word.word(), "c");
        word.reset();
        assert!(word.is_empty());
    }
}
