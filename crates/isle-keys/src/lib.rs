//! The keyboard's logic with no compositor in it: profiles, keymaps, chords and the engine.

pub mod chord;
pub mod engine;
pub mod keyinfo;
pub mod keymap;
pub mod osk;
pub mod profile;
pub mod shortcuts;
pub mod tables;
pub mod words;

pub use xkbcommon::xkb;
