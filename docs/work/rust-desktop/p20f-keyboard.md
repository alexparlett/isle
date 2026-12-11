# P20f · On-screen keyboard

Planned 2026-11-05. Reviewed by the user on 2026-12-11: approved with
four amendments (choices 7, 14, 16 and 20f.5, marked *amended*). Amended
again the same day from the board "Floating on-screen keyboard": choices
10, 12, 13 and 16 and phase 20f.4, the keyboard floating where the user
puts it in place of docked over a reserved work area.

macOS's Accessibility Keyboard for Isle: a keyboard drawn at the bottom of
a screen that the pointer types with, into whatever has focus, without ever
taking focus, in the session, on the lock and at the greeter (`shell.md`
On-screen keyboard; P1's `keyboard-osk.md`, structure and surface).

Today the compositor latches Sticky Keys and Slow Keys (P5 choice 19), but
nothing draws a latched modifier. The `on-screen-keyboard` shortcut is in
the table on ⌥⌘F5 with nothing behind it. Control Centre's Accessibility
module and Settings › Accessibility have no keyboard rows, and the lock's
utilities have no keyboard button.

What P20f must get right: a click on the keyboard never moves focus, never
raises a window and never closes the surface being typed into; a key typed
on it behaves as the same key on the Mac keyboard, chords included; and
it stays where the user puts it, reflowing nothing.

## What it answers to

- Decisions: B21 (Cmd translation; Isle's injected keys), B22 (no pad
  driving), B26 (the greeter mode), B30 (the escape set, the game in
  front), B141 (the look the session publishes for the greeter).
- Intent: `shell.md` On-screen keyboard 1–4 and its open point, Lock
  screen 3; `compositor.md` Keyboards and injected input 2; `apps.md`
  Settings (Accessibility).
- P1: `p1/structure/keyboard-osk.md` and `p1/surfaces/keyboard-osk.md`
  (binding); `p1/structure/lock.md` (the bottom row's button);
  `p1/structure/control-centre.md` (Accessibility);
  `p1/structure/settings.md` (Accessibility's Keyboard group).
- Packets: P5 choice 19 (Sticky Keys and Slow Keys in the engine, drawn
  here); P9 (the lock's face and field); P14b (the greeter); P20a (menus'
  grab, PiP's bottom corners).
- Evidence read 2026-11-05: the host has `/usr/share/dict` word lists
  (American and British English among them), unranked, and one layout
  (`gb`). The compositor serves no `text-input-v3`.

## Choices this plan makes

### Scope

1. **P20f holds** the keyboard in the session, on the lock and at the
   greeter; its completions; its rows in Settings and Control Centre and
   its Spotlight action; and a display of Sticky Keys' latched modifiers
   while the keyboard is closed. Not showing it by itself when a text field
   takes focus (choice 18).

### Typing

2. **The keyboard is a keyboard device of the engine's own,** `isle-osk`,
   on the Mac profile: its keys go through the engine like the Mac
   keyboard's, so ⌘C copies in any app through Cmd translation, the
   desktop's chords act, and Sticky Keys' latch is the same latch. It is
   never slowed by Slow Keys, and a press counts as activity for idle.
   This takes P1's "resolved the way the Mac keyboard's own Cmd is" over
   `compositor.md` Injected input 2's "untranslated", which stays true of
   emoji and paste. Rejected: the injected source, where ⌘C would reach a
   terminal untranslated.
3. **Press is key down, release is key up,** so a held key repeats at the
   keyboard repeat rate, and a key goes to whoever holds focus by
   `competition.md`'s order: the lock's field, a prompt, Spotlight, a
   sheet, the focused window. With nothing focused the keys send nothing
   and the strip says "Nothing to type into".
4. **Its modifiers always latch,** whether or not Sticky Keys is on: one
   click holds for the next key, two lock, a third releases. The latch is
   the engine's, so a modifier latched from a physical keyboard with Sticky
   Keys on shows on the keyboard, and the reverse.
5. **Legends from the seat's active layout.** Each key's label is the
   layout's keysym at the shift level the latched modifiers and Caps Lock
   give, through xkbcommon, as macOS's keyboard viewer. The globe key
   shows only with two or more layouts and steps the layout. Caps Lock's
   light follows the seat.
6. **Press and hold on a letter** opens its accented forms above it after
   the repeat delay, instead of repeating, as macOS: macOS's set for the
   letter, shipped as a table. A release on a cell types it, through the
   layout's keys when the layout has it, else as Isle's paste of the
   character (P10's path).

### Completions

7. **Words come from a shipped ranked list.** `data/words/en.txt`, the
   most frequent fifty thousand English words, *amended:* from wordfreq's
   English data (CC BY-SA 4.0), credited in the package. Another layout's language uses
   its `/usr/share/dict` list unranked, shorter words first, and no list
   gives no suggestions. Matching is a prefix search in the sorted list.
8. **The word under way is the keyboard's own,** the letters typed on it
   since the last space, punctuation, arrow, click elsewhere or focus
   change. It reads nothing from the field. A suggestion is typed as
   Backspaces for the partial word, then the word and a space, through the
   layout's keys. Nothing is learned or stored.
9. **No suggestions for a password**: on the lock and the greeter, in
   Isle's prompts that take a secret (polkit, the keyring, Wi-Fi and VPN
   secrets), and in a field whose app says so through `text-input-v3`'s
   content purpose. The compositor serves `text-input-v3` for that purpose
   alone, with no input method behind it.

### The panel

10. **A shell surface fitted to its keys:** a glass panel with no border,
    the panel's radius and shadow, padded so the keys' corners sit
    concentric; the strip on top with the grip at its leading end, the
    suggestions, More and Close; the function row when asked for; latched
    forms in the accent with the lock bar; Caps Lock's dot; accessible
    names per key. The accent row and More's menu are solid, so glass
    never sits on glass. The panel is solid over a full-screen window on
    its screen, under Reduce Transparency and in Game Mode, so no blur
    runs over a game. *Amended:* was solid and docked full width.
11. **Above the overlay and a prompt's scrim, under the lock and the idle
    dim.** Its pointer events never move keyboard focus, never raise a
    window, and are never a click outside: Spotlight, a pinned Control
    Centre and a menu chain (P20a's grab) stay open while it types into
    them. The keys stop short of the bottom corners' points.
12. **It floats, and nothing reflows.** It starts at the bottom centre of
    its screen, `space-xxl` above the edge, and is dragged by the grip or
    by any gap between keys. Its offset from there is kept in state
    (`keyboard.json`), so it comes back where it was after a restart, held
    inside the screen when screens change. It covers what lies under it,
    a full-screen window included; over a full-screen game, with no
    transitions. *Amended:* replaces the work area reserve, the reflow of
    filled and zoned windows, and floating windows moved up and back.
13. **One screen:** that of the focused window when it opens, until it is
    closed, dragged onto another screen, or moved by More's Move to
    {display}, kept for those who do not drag. *Amended:* the drag
    between screens.
14. **Shown is a setting,** `keyboard.on-screen-keyboard`, so it
    comes back after a restart and a sign-in, as macOS's. *Amended:* the
    four keys live in the `keyboard` section beside Sticky Keys and Slow
    Keys, since there is no `accessibility` section. Locking hides it
    and unlocking shows it again.

### Opening

15. **⌥⌘F5 toggles it** (the `on-screen-keyboard` shortcut, already
    bound), not in the escape set; Control Centre's Accessibility module
    gains an On-screen keyboard switch; Spotlight gains "Show on-screen
    keyboard" and "Hide on-screen keyboard"; Settings › Accessibility's
    Keyboard group gains On-screen keyboard, Word suggestions, Show
    function keys and On the lock screen, with P1's copy.

### The lock and the greeter

16. **The lock draws its own keyboard** when On the lock screen is on: a
    keyboard button in the utilities' row, the panel as a lock plate with
    no strip and no More, the face moved up by its height, typing into
    the field through the same device. Dozing hides it with the field.
    The session's keyboard stays hidden under the lock. *Amended:* the
    lock drops every virtual keyboard's presses today; the on-screen
    keyboard's device is exempt, by its id, or the lock's keyboard could
    not type the password. *Amended again:* the lock's panel is fitted
    as the session's and fixed at the bottom centre, with no grip: its
    strip holds Close alone, with no suggestions and no More.
17. **The greeter reads On the lock screen** from the look the session
    publishes (B141), so a sign-in can be typed with the pointer when the
    keyboard behind the KVM is missing.

### Left out

18. **Showing the keyboard when a text field takes focus is not built,
    and not measured.** P1 left it until `text-input-v3`'s reliability
    per toolkit was measured. The user types on two physical keyboards and
    opens this one by hand, so the measuring is not worth its phase.
    `shell.md`'s open point is answered "not built".

### Sticky Keys

19. **While the keyboard is closed, latched modifiers show in the
    island's rest pill,** as glyphs in the keyboard's held and locked forms
    (the accent fill; the bar for locked), in the tier that always shows.
    macOS draws them in the screen's top trailing corner, where Isle's
    banners stand. 20f.1 draws both on a board for the user's choice,
    since P1 never drew this. The toggle's own notice, Shift five times
    made opt-in (B145), and the board's choice, the rest pill (B146), landed
    ahead of this sheet.

### Proof

20. **Headless tests** in `isle-compositor`: a key from the device into a
    window, a prompt and Spotlight; ⌘C translated for a terminal and not
    for an Isle app; a desktop chord from latched ⌘ and Tab; the latch with
    Sticky Keys on and off, shared both ways; no Slow Keys; repeat on a
    held key; nothing focused; a click on the panel keeps focus, Spotlight
    and a menu chain; the drag, its kept offset and the clamp, the drag
    onto another screen, nothing reflowed, solid over full screen; the setting across a restart; the
    lock's keyboard into the field. In `isle-shell`: legends per layout and
    shift level, the globe with one and two layouts, the function row,
    latched forms, accents. Completions: the prefix search, the word
    under way and its resets, the typed replacement, no suggestions for a
    password purpose.
21. **Bars.** A key on its target within one frame of the press. A
    suggestion list within a millisecond of a key. The open motion holds
    the frame rate on the ultrawide with a game behind.
22. **The VM walk** with real input: typing into Files, a terminal,
    Spotlight and a polkit prompt; ⌘C and ⌘V; ⌘Tab by latching; a menu kept
    open while typing a letter; the panel dragged, across screens and
    back after a restart; Chromium full screen; the lock's keyboard used to
    unlock; the greeter's; ⌥⌘F5, Control Centre and Spotlight; the Sticky
    Keys display.

## The workspace

- `isle-compositor`: `osk.rs` (the device, the latch shared with Sticky
  Keys, focus kept, the drag and its kept offset, the setting,
  `text-input-v3`'s purpose), changes in `keyboard/`, `control_edit.rs` (the switch), `spotlight.rs` (the
  actions), `lock_face.rs` (the lock's keyboard), `greeter_look.rs`.
- `isle-shell`: `osk/` (the panel, legends, latched forms, accents, the
  strip, More), the lock's plate and button in `lock/surface.rs`, the
  rest pill's modifier glyphs in `island/`.
- `isle-keys`: the completions (the list, the prefix search, the word under
  way) and the accent table.
- `data/words/en.txt` and its credit; the package installs it.
- `isle-settings`: the four keys in `keyboard`; the shortcut loses its `P20` mark.
- `isle-system-settings`: Accessibility's Keyboard group.

## Phases

### 20f.0 · The note and the record

`shell.md` On-screen keyboard's open point answered and `compositor.md`
Injected input 2 narrowed (choice 2); `state.md`, `progress.md`, README.

### 20f.1 · The Sticky Keys board

The rest pill's glyphs and macOS's corner, drawn from the tokens with held
and locked modifiers, published for the user's choice.

### 20f.2 · The device

`isle-osk` in the engine on the Mac profile; the latch shared with Sticky
Keys; repeat; focus by `competition.md`'s order; nothing focused; legends
from xkbcommon; the globe. Tests.

### 20f.3 · The panel

The surface as P1 draws it: keys, legends, the function row, latched forms,
Caps Lock, accents, the strip, Close and More, accessibility. Tests.

### 20f.4 · Placement

The layer; pointer events that keep focus and are never outside; the drag,
its kept offset and the clamp; full screen and the game; one screen, the
drag between screens and Move to {display}; the hot corners. Tests.
*Amended:* the drag in place of the work area reserve and reflow.

### 20f.5 · Completions (cuttable)

The shipped list and its credit; the dict fallback; the word under way;
the typed replacement; `text-input-v3`'s purpose and the password cases.
Tests. *Amended:* cuttable. It is the riskiest phase (`text-input-v3`
served with no input method behind it) and the least used, since the
keyboard's main use is the lock and the greeter, where suggestions are
off; if the walk finds GTK or Qt fields waiting on it, it is cut and the
strip shows no suggestions.

### 20f.6 · Opening and settings

⌥⌘F5, Control Centre's switch, Spotlight's actions, Accessibility's four
rows, the shown setting, lock and unlock. Tests.

### 20f.7 · The lock and the greeter

The utilities' button, the plate, the face moved, the field, dozing; the
greeter from the published look. Tests.

### 20f.8 · Sticky Keys shown

Done ahead of the sheet: B146, with 20f.1's board at `p20f/sticky-keys.html`.

### 20f.9 · The bars and the walk

Choice 21's bars; choice 22's walk in the VM, the journal read after each
step.

### 20f.10 · The host and close

Package and install. With the user: typing a paragraph and a chord on the
ultrawide; the lock unlocked with it; the greeter with the KVM switched
away. Then the decisions from the next free number, ARCHITECTURE's How the
on-screen keyboard types, this sheet's outcome.

## Not in P20f

Showing it when a text field takes focus. Dwell clicking. Learning words.
Suggestions from the field's text. Input methods (Fcitx, IBus). A pad
driving it (B22). Ranked lists for languages other than English.

## Depends on, and feeds

- Needs P5 (the engine, profiles, Sticky Keys, Slow Keys, the shortcut
  table), P8 (Control Centre's module), P9 (the lock's face and field, the
  prompts), P10 (Spotlight's actions, the paste path), P13 (Settings ›
  Accessibility), P14b (the greeter's published look), P20a (the menu
  grab that its clicks must not end).
- Feeds P20g (the audit's keyboard line).

## Done when

- `cargo test` passes headless for choice 20.
- Choice 21's bars hold.
- Choice 22's walk passes in the VM.
- The host run passes with the user.

## Risks

- A keyboard device of Isle's own may be taken by the engine's per-device
  profile detection for a PC keyboard; it is pinned to the Mac profile by
  name.
- `text-input-v3` served with no input method may make some toolkits wait
  for an input method's reply; the walk watches GTK and Qt fields.
- It can cover the line being typed into, and nothing moves it out of the
  way; the user drags it, as on a Mac.
- A layout without the letters of a suggestion types none of them; the
  suggestion is offered only when every letter has a key.

## Findings

Built 2026-12-11 in phases 20f.0–20f.9 and walked in the VM.

1. **The lock's exemption holds by construction.** The keyboard calls
   `key_from_device` with its own device, never the virtual-keyboard path
   the lock drops presses from, so amendment 2 needed no change to the
   lock.
2. **The open motion is a fade.** The surface fades in and out with the
   shell's `fades()`; no slide was built.
3. **The lock's keyboard was under its face.** It was registered before the
   face, which covers the screen and took its clicks; it is registered after
   it.
4. **The accent row drew under the number row,** whose legends showed
   through it. It is on Freya's overlay layer.
5. **An accent could not be chosen.** Freya sends no enter or leave while
   the press it began is held, so the row never saw the pointer. The
   compositor hit-tests the cells itself while the letter's press is held,
   from `accent_cells`, the geometry the shell draws them from.
6. **The keyboard did not show at sign-in** with the setting on: settings
   load before any screen exists. It is shown once screens come, and leaves
   a screen that goes.
7. **`text-input-v3` is served only while the session's keyboard is
   shown,** through the Smithay fork's compositor-as-input-method switch:
   the global is always offered, but fields enter only then. GTK
   (zenity) and Qt (a QML `TextField`) fields typed normally from the
   panel and the physical keyboard, so 20f.5 is not cut.
8. **Qt's second field keeps its suggestions.** The purpose is read when a
   field enables `text-input-v3`. Qt moving focus between fields in one
   window resends the content type without enabling again, and the fork's
   `TextInputActivation` hook reports only the enable. A password field
   focused first, GTK's, the lock's, the greeter's and Isle's prompts all
   show no suggestions. Closing it needs a hook on every committed content
   type in the fork.
9. **The ranked list is not shipped yet.** wordfreq's data needs a
   download; until then English uses `/usr/share/dict` unranked, shorter
   words first ("ke" offers ken, keg, key).
10. **Choice 21's bars were not measured.** The VM draws in software; they
    are the host run's.
11. **Rebuilt floating** the same day from the board (choices 10, 12, 13
    and 16 amended): the work area reserve, the refit and the floating
    windows moved up and back are gone. The panel's origin comes from the
    compositor in its frame; the drag is the compositor's, from the grip
    or any gap, following the pointer onto any screen; the offset is the
    `keyboard` state domain. More's menu goes under the panel when there is
    no room above it.
12. **The function row grows the panel upward.** The offset is from the
    bottom centre, so the panel's foot stays put when the row is shown.

The walk covered: typing into a terminal, Settings' search, Spotlight, a
GTK entry and password dialog, a Qt field, a polkit prompt and a keyring
prompt; ⌘A, ⌘C and ⌘V latched from the panel; ⌘Tab by latching, ended by a
second ⌘; a held letter's accents; a Files context menu kept open while a
letter moved its selection; Chromium full screen covered and kept at its
size. After the rebuild: the panel dragged by its grip to the screen's
edge and held there, typing into a terminal from there, More's menu and
the function row at the new place, solid over a full-screen terminal, the
place back after a restart and sign-in, the lock's fitted panel typing
into the field. The drag onto another screen is covered by a headless test
(the VM has one screen); the function row
from More; ⌥⌘F5 both ways; Spotlight's Hide action; the lock's keyboard
typing into the field; the greeter's keyboard signing in. Control Centre's
switch and the Sticky Keys display are covered by headless tests. No panic
or core dump in the journal.

## Outcome

Built and walked in the VM on 2026-12-11 in phases 20f.0–20f.9, rebuilt
to float the same day from the board and walked again; the user counted
the host run (20f.10) as passed on 2026-12-11 without its checklist
recorded, so the ultrawide's paragraph and chord, the lock unlocked with
it and the greeter with the KVM away have no result of their own, nor do
choice 21's bars. B201–B205 record the decisions; ARCHITECTURE has How the
on-screen keyboard types. Differences from the plan:

- **It floats** (B203): choices 10, 12, 13 and 16 amended at the board;
  the work area reserve and the window moves were built, walked and taken
  out.
- **The open motion is a fade,** not a slide (Finding 2).
- **Accents are hit-tested by the compositor** (Finding 5).
- **`text-input-v3` is served only while the keyboard shows** (Finding 7).

Left open, both small and outside the host run: the ranked list is not
shipped, `/usr/share/dict` standing in until wordfreq's English is
downloaded with its credit and a PKGBUILD line (Finding 9); Qt's second
field in one window keeps its suggestions until the Smithay fork reports
every committed content type (Finding 8).
