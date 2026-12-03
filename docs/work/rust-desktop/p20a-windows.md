# P20a · Windows

Planned 2026-11-04, tightened 2026-11-29.

The window model's last pieces. Keep on top is a stacking flag on the
window's record, set from the Window menu (P6 choice 23); it does not yet
follow the user across desktops and has no shortcut. A video's
picture-in-picture window opens as an ordinary window wherever places put
it. Nothing moves focus by direction. Every Isle app draws its menus inside
its own window (`isle_ui::ContextMenu`), so a menu near an edge is cut or
flipped inward. P15b left four compositor gaps: Quick Look cannot go full
screen, a panel wider than its parent hangs off it, a panel cannot hang
from an X11 window, and a drag ignores Escape and ⌘Tab.

The dropdown terminal is declined (the user, 2026-11-04): no chord, no
Desktop row, no app id of its own. `compositor.md`'s Dropdown terminal and
P1's `dropdown-terminal.md` are retired in 20a.0.

What P20a must get right: a PiP window is placed in its corner before its
first frame, never anywhere else first; a menu opens on the frame after the
press, wherever it falls on the screen, and a press outside it ends it
without reaching the window under it; and nothing kept on top or PiP ever
appears over a full-screen game.

## What it answers to

- Decisions: B8 (stacking and places), B30 (the game in front), B41
  (title bars and menus by windows are shell surfaces), B95
  (`isle_titlebar_v1`), B110 (`isle_float_v1`), B57 (centre surfaces).
- Intent: `compositor.md` Stacking and window places 4 and 9,
  Picture-in-picture 1–4 and its open point; `shell.md` Shell surface
  hosting 3; `apps.md` Conventions (menus).
- P1: `p1/structure/pip.md` and `p1/surfaces/pip.md` (the corners, sizes,
  states, keys and shared places); `p1/structure/window-chrome.md` (the
  Window menu's Keep on top, the shortcut table); `p1/structure/menu-bar.md`
  (Keep on top checked); `p1/surfaces/menus.md` (how a menu is drawn).
- Packets: P5 choice on chords (keep on top and focus by direction have no
  chord by default, the user can bind them); P15b's outcome and
  `docs/research/rust-desktop/p15-files.md` § The spec walk (the compositor
  cuts).
- Evidence read 2026-11-04: Smithay at `1d78177e` serves
  `xdg_toplevel_tag`. winit 0.30 has no `xdg_popup`; Freya's fork opens
  further windows at run time (`launch_window`, which `isle-app`'s hub
  uses), and Isle's apps draw in software unless `FREYA_RENDERER` asks for
  the GPU. The host has Chromium and Vivaldi, whose PiP window is titled
  "Picture in picture", and mpv, which has no PiP window. Firefox is not
  installed.

## Choices this plan makes

### Scope

1. **P20a holds** keep on top finished, picture-in-picture, focus by
   direction, menus as surfaces of their own, and P15b's compositor cuts:
   Quick Look's full screen, a panel's clamp to a narrow parent, a panel
   over an X11 parent, Escape and ⌘Tab during a drag. Not the dropdown
   terminal (declined).

### Keep on top

2. **On top and on every desktop,** as `compositor.md` Stacking 9 and v1's
   pin: the flag also sets the window's record to `desktop` 0, the value
   that already means every desktop of its output (what an app assigned to
   `all` gets at map, `wm/places.rs`). Turning it off puts the window on the
   desktop in view, or back on 0 if its app is assigned to `all`.
3. **Its place among layers.** From the bottom: windows, windows kept on
   top, PiP; all under the top layer and the overlay (P1 `pip.md` Shared
   places). Every desktop includes full-screen and split Spaces: a kept
   window is drawn over a full-screen app on its Space, as PiP is, and is
   hidden while a full-screen game is in front (B30). A kept window that
   goes full screen itself leaves the kept layer while it is on its own
   Space and returns to it when it leaves.
4. **Mission Control shows it** in the spread of every desktop, with no
   badge, as macOS shows a window assigned to all desktops (the user,
   2026-12-01). This changes today's rule, which listed a window with
   `desktop` 0 only on the desktop in view (`mission.rs`); every window on
   every desktop is now on each desktop and the Space in view. Show Desktop
   moves it aside with the rest.
5. **A shortcut,** `pin` (the id P5 reserved), with no chord by default
   (P5), toggling the focused window; the Window menu's item shows its
   chord. The flag is not saved: a window opens unkept, as v1's pin.

### Picture-in-picture

6. **Recognised by title or tag.** "Picture in picture" in any case, a
   hyphen read as a space ("Picture-in-Picture" from Firefox, both
   "Picture in picture" and "Picture-in-picture" from Chromium), as the
   window's title when its first commit is answered, or an `xdg_toplevel_tag` of
   `picture-in-picture`. A title that arrives after the window is mapped
   moves it once into its corner with a fade. mpv and VLC have no PiP
   window; Keep on top serves them (the open point, answered).
7. **Placed at map,** by P1's rules: the corner last used on that screen,
   at its last size; first time the bottom-trailing corner at
   `size-pip-width` (480); inset from the work area so the top corners sit
   under the island's strip and the bottom ones stop short of the hot
   corners' points. A second PiP takes the next free corner, bottom ones
   first, then the last-used one.
8. **Kept in aspect** between `size-pip-min-width` (240) and
   `size-pip-max-scale` (a third of the work area's width, half its
   height), by the compositor's resize grab, with the corner it sits in
   fixed. A new aspect from the player keeps the corner.
9. **Snapping.** A drag ends in the nearest corner, or the one it was
   thrown toward when released fast, by a critically damped move; with
   Cmd held at release it stays where dropped and that place is kept.
   The drag shows the zone preview's shape at the corner, never a zone.
   Dropped on another screen, it snaps to that screen's corners. Players
   that start a move from their body do so through `xdg_toplevel.move`;
   any other, by the Cmd drag (Pointer 3).
10. **Undecorated,** with the system radius, the shadow and a resize band
    from the compositor. Not in the switcher, Mission Control's spread or
    places; not in session restore, as P20b choice 5 already says, by a
    `pip` flag on the record that `restore.rs`'s window filter reads. Stays through Show Desktop and a desktop
    switch; on every desktop and over full-screen apps; hidden, still
    playing, while a full-screen game is in front.
11. **The keys** while it has focus: the quarter chords move it to a
    corner; the window menu holds Move to corner ▸, Resize and Close;
    Resize by arrows keeps aspect and corner, Return keeps, Escape undoes.
12. **A `pip` state domain:** the corner, size or free place by output
    identity, as P1's "opens in the corner it last used". When a screen
    goes, its PiP windows take the same corner of the screen with focus.

### Focus by direction

13. **Four shortcuts,** `focus-left`, `focus-right`, `focus-up` and
    `focus-down`, with no chord by default (P5). The next window is the
    nearest whose centre lies within 45° of the direction from the focused
    window's centre, among windows that can be seen on every screen's
    current desktop (kept and PiP ones included, hidden and minimised
    ones not), crossing to the next screen past the edge. It is focused
    and raised, as a click does. Nothing is found, nothing moves.

### Menus

14. **A menu leaves its window, drawn by the shell** (B41's own words:
    menus by windows are shell surfaces; 20a.1 chose this route, choice
    18). The app exports the menu over DBusMenu at a path, as `isle-app`
    already exports each window's menu bar (`isle_menus::export::MenuBar`),
    and shows it through `isle_menu_v1`, which the titlebar manager's
    `get_menu` gives for a surface (version 6, after version 5's
    `get_drag`): `show` with the bus name, the path, a rectangle in the
    window's points (a press point has no size), the side, below or
    trailing, and whether the keyboard opened it, which selects its first
    item; `dismiss`; and `closed` once for each show. The compositor
    reads the tree as it reads the menu bar's and draws it with
    `isle_ui::Menu` in the window menu's placed surface, flipping and
    sliding it to fit the screen, its submenus opening to the left when it
    flipped at the trailing edge, with no bar, no places and no entry in
    the switcher, Mission Control or restore. It shows only for a window
    with the keyboard or under the pointer. The choice goes back as
    DBusMenu's `clicked` event, answered before `closed` is sent, so a
    `closed` with no choice before it is a dismissal.
    A submenu the app fills only on asking is asked for as it opens. Every `MenuItem`
    field maps to DBusMenu's properties except the badge, the diamond mark
    and section headings, which go as `isle-` properties.
    Rejected: menus drawn by the app in toplevels of their own, slower in 20a.1 and needing a parked window to come
    close; real `xdg_popup` surfaces, which winit cannot make and which
    would need a winit fork beside the Freya one; drawing menus into
    surfaces `isle-app` makes on its own connection, which would need Freya
    rendering off a window and input routed by hand.
15. **The compositor holds the menu's grab.** While a chain of menus is
    open, the keyboard is the newest menu's; the pointer goes to whichever
    menu it is over; a press anywhere else ends the chain with `dismissed`
    and is not delivered. A submenu is a menu whose parent is a menu, drawn
    by the shell from the same tree. When the chain ends, focus returns to
    the parent window in the same frame (Shell surface hosting 3).
16. **Glass.** The menu's material is drawn as every shell menu's is, so a
    menu outside its window blurs what is under it, as the in-window menu
    blurs the window.
17. **Every `isle_ui::Menu` host moves:** context menus, pop-up buttons'
    menus, the toolbar's pull-downs and their submenus, in every Isle app,
    through `ContextMenu` and `AnchoredMenu`, which show through the
    window's `MenuHost` when it has one. Without the protocol (another
    compositor, `isle-ui`'s own tests) the in-window overlay is kept. A
    form row's Reset to Default opens at the press, as a context menu.
18. **The spike chose route A.** 20a.1 measured a press to the menu's
    first frame on screen in the VM at 75 Hz: about 18 ms for route A,
    22 ms for an app-drawn menu window kept and reused, 34 ms for a new
    one each time, 38 ms for today's in-window menu
    (`docs/research/rust-desktop/p20a-menus.md`). The host was not run;
    20a.8 holds the built route to choice 24 there.

### P15b's compositor cuts

19. **Quick Look's full screen.** A window over its caller
    (`isle_float_v1`) may go full screen: in place on its screen, over its
    caller and every window, not on a Space of its own, and back over its
    caller when it leaves. Other windows with a parent are still refused.
20. **A panel wider than its parent** is centred on its parent and clamped
    whole onto the parent's screen, rather than hanging from its leading
    edge.
21. **A panel over an X11 window.** The portal's `x11:` parent handles
    resolve to the Xwayland window by its id, so an Open or Save panel
    from a full-screen X11 game floats over it as over a Wayland parent.
22. **Escape cancels a drag** and ⌘Tab carries one: the drag grab ends with
    a cancel to its source on Escape, and the switcher opens and commits
    while the pointer still holds the drag, which goes on into the app
    brought forward.

### Proof

23. **Headless tests** in `isle-compositor`: keep on top's layers, every
    desktop, the full-screen game and Mission Control; PiP recognised by
    each title and the tag, placed at map, the next free corner, aspect,
    floor and ceiling, the snap and the throw, the Cmd drop, another
    screen, a screen leaving, the game in front; focus by direction's
    cone, crossing screens, skipping hidden windows; a menu placed,
    flipped and slid at each screen edge, the chain, a press outside
    dismissed and not delivered, focus back in the frame, submenus;
    Quick Look's full screen, the clamp, an `x11:` parent, a drag's
    Escape and ⌘Tab; a PiP window left out of restore. `isle-app` tests: a
    menu through the protocol and the fallback without it.
24. **Bars.** A menu's first frame on screen no later than the in-window
    menu's measured in 20a.1, and within two frames at 144 Hz of the press
    (choice 18). A PiP window's first frame is in its corner. Nothing kept
    or PiP is in any frame while a full-screen game is in front.
25. **The VM walk** with real input: a Files context menu at each edge of
    the screen and across two screens; a Settings pop-up button near the
    bottom; a submenu; a press outside on another window; Keep on top from
    the menu and the chord, through desktop switches and Mission Control;
    Chromium's PiP dragged, thrown, resized, Cmd-dropped, over a
    full-screen app and under a full-screen game; focus by direction
    across two screens; Quick Look full screen; a Save panel from a
    narrow window; a drag cancelled by Escape and carried by ⌘Tab.

### The menu model

Chosen with the user 2026-11-30: an app's menus work as muda's do, and the
shell draws the same model in the bar and by a window.

26. **The app's tree is its bar.** Its menus show in its order, each item
    its own or a standard one; Isle adds the System menu before them. An
    app that exports no menus keeps Isle's fallback (the app menu, the key
    tables' menus, Window, Help).
27. **Standard items are marked, as muda's predefined ones are,** with an
    `isle-role` property: `about` (Isle's About panel), `hide`,
    `hide-others`, `show-all`, `quit`, `minimise`, `zoom`, `full-screen`,
    `close-window` and `bring-all-to-front` (Isle runs them on the app or
    window); `settings`, `undo`, `redo`, `cut`, `copy`, `paste` and
    `select-all` (the app runs them; the role gives the label and chord
    when the app gives none). A top-level menu's role is `app` (titled
    with the app's name), `window` (Isle adds its window list) or `help`
    (Isle adds the search field).
28. **An empty menu is not drawn.** Every top-level menu an app fills only
    on asking is filled as the tree is read (done ahead of 20a.2,
    `1985236f`).
29. **Apps that mark no roles** (Electron, Qt, GTK): About, Settings or
    Preferences, and Quit or Exit, wherever the app put them, move into
    Isle's app menu in place of its own and are dropped where they were;
    menus labelled Window and Help take those roles. Such an app keeps
    Isle's Window and Help menus when it has none, as before; an app that
    marks roles has only the menus it exports, Isle's app menu standing in
    when it marks no `app` menu, and an empty `help` menu filled with
    Isle's Help and Website links.
30. **Context menus use the same model** (choice 14): a role item in a
    context menu (Cut, Copy, Paste) is run as in the bar.

### Keep on top, settled

Chosen with the user 2026-12-01 for 20a.4.

31. **The game rule is the screen's.** A kept window is hidden on any
    screen whose current Space is a full-screen game, whether or not the
    game has focus; other screens still show it.
32. **Moving lets it go.** Move to Desktop ▸, a Mission Control drop or a
    carry on a kept window turns Keep on top off and puts it on that
    desktop.
33. **A switch lands on the desktop's own work.** After a desktop switch
    focus goes to the most recent window of that desktop, a window on every
    desktop only when it has none. Windows on every desktop stay still
    through the slide.

### Picture-in-picture, settled

Choice 34 chosen with the user 2026-12-01; 35 and 36 made while building
20a.5, for the walk to confirm.

34. **It opens without focus,** as on macOS: the keyboard stays with the
    window it was opened from; a click or focus by direction reaches it.
35. **Cmd at the release decides a free drop,** whatever started the
    drag; a modifier drag (Ctrl+Cmd) whose keys are still held at release
    stays where dropped.
36. **A screen's ceiling holds there:** a window moved to a smaller screen
    keeps its size until it is resized; a new window there opens within
    that screen's limits.

### Focus by direction, made while building 20a.6

37. **From the screen's middle** when no window has focus; dialogs are not
    targets, since focusing the parent reaches a modal one; ties go to the
    nearest centre.

### P15b's cuts, settled while building 20a.7

38. **A panel wider than its parent** was already centred on it and kept
    on its screen at map; what hung off was a panel growing itself (Save
    expanding), which now keeps its middle and top (the panel's own
    redraw at the new size is the Freya fork's: The walk, 20a.8). A Files panel for an
    `x11:` parent is a float over it with the normal keyboard; such a float
    is not taken full screen by its zoom.
39. **Quick Look in Full Screen** is a File menu command on ⌥⌘Y in Files'
    window (which holds the keyboard while Quick Look shows), toggling the
    open one or opening it full screen; its zoom does the same.

### The walk, 20a.8

Run 2026-12-01 in the test guest (one 2560×1080 screen at 75 Hz) with QMP
input, the journal read after each step; no panics, no coredumps.

- **Bars.** A Files context menu is on screen 24.4 ms after the press at
  the median (p90 29.0, max 34.5) against the in-window menu's 38.3
  (`docs/research/rust-desktop/p20a-menus.md`); the 144 Hz half waits for
  the host. Chromium's PiP had its first frame in its corner both times.
  A probe checking every frame while a full-screen game was in front
  found nothing kept or PiP drawn.
- **Passed.** Context menus at the four edges, flipped and slid; the Open
  With submenu opening leading at the trailing edge; a press outside on
  kitty closing the menu without reaching kitty; a Settings pop-up at the
  screen's bottom opening above; Keep on top from the Window menu and the
  chord, through a desktop switch and Mission Control; PiP recognised,
  opened without focus, dragged, thrown, Cmd-dropped and reopened where
  left, over a full-screen app and hidden under a full-screen game; focus
  by direction right, down, left and none up; Quick Look full screen in
  place and back by ⌥⌘Y; a Save panel from a window against the screen's
  edge clamped on screen; Escape cancelling a drag onto a folder (the
  same drag without it moved the file); ⌘Tab carrying a drag into kitty.
- **Found and fixed.** A playing video's commits put a dragged PiP back
  in its corner every frame, so it could not be moved; it now follows the
  pointer. Chromium titled one PiP window "Picture-in-picture", which was
  not recognised; titles now match without case, a hyphen read as a
  space (choice 6). A free PiP resized from its top or leading edge grew
  from its old top-left; its place now follows the resize. The Window
  menu showed no chord for Keep on top, nor PiP's corner rows nor Split
  View's: the bar's chord lookup now reads every shortcut.
- **Not P20a's, open.** Stage Manager's strip stays up after a switch
  away from its desktop, over normal desktops, full-screen apps and a
  full-screen game; a window moved off a Stage Manager desktop stays
  parked (P16). A Files panel that grows itself (Save's disclosure) lays
  out at the new size but draws into the old surface until the next
  configure: winit sends no `Resized` for `request_inner_size` on
  Wayland and the Freya fork resizes its surface only on `Resized`.
  After Files was restarted, its first panel took the main window's
  restored place and size.
- **Not run.** The two-screen steps (a menu across screens, focus by
  direction across screens): QEMU lights a second virtio head only with
  a display UI attached. They go to the host in 20a.9 with the 144 Hz
  bar.

## The workspace

- `data/protocols/isle-titlebar-v1.xml` (version 6): `get_menu` and
  `isle_menu_v1`.
- `isle-compositor`: `wm/pip.rs` (recognition, corners, snapping, the
  domain), `menus/surface.rs` (the protocol, the tree read, placement,
  the choice sent back),
  changes in `wm/mod.rs` and `wm/desktops.rs` (keep on top), `wm/direction.rs`
  (focus by direction; `focus.rs` is the seat's focus target), `binds.rs` (the five shortcuts), `handlers/xdg_shell.rs`
  (full screen for floats, the clamp), `portal.rs` (`x11:` handles),
  `grabs.rs` (the drag's Escape and ⌘Tab), `mission.rs` and `switcher.rs`
  (PiP left out, kept windows in every spread), `restore.rs`
  (PiP left out).
- `isle-state`: the `Pip` domain.
- `isle-app`: menus exported and opened through `isle_menu_v1`; the command
  table's menus named by the app, the standard commands exported with
  their roles.
- `isle-menus`: the `isle-` properties, `isle-role` read and exported.
- `isle-ui`: `Menu` hosted in a window or in the overlay.
- `isle-system-settings`: the five shortcuts in Keyboard Shortcuts' list.

## Phases

### 20a.0 · The note and the record

The roadmap's P20a entry without the dropdown terminal; `compositor.md`'s
Dropdown terminal section and Places 4's mention retired, DESIGN.md's line,
P1's sheet marked declined, the Desktop row dropped from
`p1/structure/settings.md`, the `dropdown-terminal` shortcut taken out of
`isle-settings` and `isle-keys`; `state.md`, `progress.md`, README.

### 20a.1 · The menu spike

A press to the menu's first frame on screen for the in-window menu (the
baseline), route A (a DBusMenu tree opened by the shell) and route B (a
software Freya window marked as a menu, made fresh and kept), in the VM.
Throwaway, in `spikes/menu-latency/`. Chose route A (choice 18); the host
run was left to 20a.8.

### 20a.2 · Menus in the compositor

`isle_menu_v1`: the tree read, placement with flip and
slide, stacking, the grab, dismiss, focus back, submenus, glass, the
left-outs. The bar built from the app's tree with its roles, and roles
inferred for apps that mark none (choices 26–29). Tests.

### 20a.3 · Menus in the apps

`isle-app`, `isle-menus` and `isle-ui`: every menu host exported and
opened through the protocol, the `isle-` properties and roles, the
fallback. Files' context menus, Settings' pop-up buttons, Monitor,
Keychain and Cleaner checked. Tests.

### 20a.4 · Keep on top

Every desktop, the layers, the full-screen game, Mission Control's badge,
Show Desktop, the shortcut. Tests.

### 20a.5 · Picture-in-picture

Recognition, placement at map, corners and the next free one, aspect and
limits, snapping and the throw, the Cmd drop, screens, the game in front,
left out of lists and restore, the keys, the domain. Tests.

### 20a.6 · Focus by direction

The four shortcuts and the cone. Tests.

### 20a.7 · P15b's cuts

Quick Look's full screen, the clamp, `x11:` parents, the drag's Escape and
⌘Tab. Tests.

### 20a.8 · The bars and the walk

Choice 24's bars, on the host's 144 Hz screen as well as in the VM;
choice 25's walk in the VM, the journal read after each
step.

### 20a.9 · The host and close

Package and install. With the user: a day of menus in Files and Settings
on the host's screens; Chromium's or Vivaldi's PiP over work and under a
game; Keep on top. Then the decisions from the next free number,
ARCHITECTURE's How a context menu opens rewritten, this sheet's outcome.
Decisions B154–B159 and ARCHITECTURE written before the run.

The host run's checklist, with the journal read after:

- [ ] A Files context menu near each screen edge, and one opened near the
      edge between the two screens: it stays on the screen it opened on.
- [ ] The 144 Hz bar: a menu on screen within two frames (13.9 ms) of the
      press, by the probe for one session, or by eye if no probe.
- [ ] A Settings pop-up near the bottom; a submenu; a press outside on
      another window, which reaches nothing.
- [ ] Keep on top (Window menu, or a chord bound in Keyboard Shortcuts)
      through a desktop switch and Mission Control; hidden under a game.
- [ ] Vivaldi's or Chromium's PiP: opens in its corner without focus;
      dragged while playing, thrown, resized, Cmd-dropped; over a
      full-screen app; hidden under a full-screen game, back after.
- [ ] Focus by direction (bind `focus-*` first) across the two screens.
- [ ] Quick Look full screen by ⌥⌘Y and back.
- [ ] A Save panel from a narrow window, and from a game if one offers
      one.
- [ ] A drag cancelled by Escape, and one carried by ⌘Tab.

## Not in P20a

The dropdown terminal (declined). Real `xdg_popup` for Isle's apps. PiP
for players without a PiP window. Document PiP windows whose title is the
page's. Keep on top saved across launches. A chord by default for keep on
top or focus by direction. P15b's Files cuts (P20g).

## Depends on, and feeds

- Needs P4 (stacking, places, the resize grab), P6 (the Window menu, the
  menu builder), P7 (the switcher), P12 (the game in front), P15 and P15b
  (Quick Look, the panels, the portal), P16 (Mission Control, Show
  Desktop, full-screen Spaces).
- Feeds P20b (PiP is among restore's left-outs), P20g (the audit reads the decline), P20f (the on-screen keyboard
  sits beside PiP in the bottom corners).

## Done when

- `cargo test` passes headless for choice 23.
- Choice 24's bars hold.
- Choice 25's walk passes in the VM.
- The host run passes with the user.

## Risks

- Chromium may set its PiP title after the first commit, so the window
  maps as an ordinary one and is moved; choice 6's fade covers it, and
  the walk says how often.
- At 144 Hz the compositor's frame and a half leaves route A about 3 ms
  for the request, the bus and the shell's first frame; the VM measured
  0.5 ms and 3.1 ms, and 20a.8 checks the host.
- A browser's Document PiP has the page's title and is not recognised.

## Outcome

Built 2026-11-29 to 12-01 in phases 20a.0–20a.8; the user counted the host
run (20a.9) as passed on 2026-12-03 without its checklist recorded, so the
two-screen steps and the 144 Hz bar have no measurement of their own.
B154–B159 record the decisions; ARCHITECTURE's How a context menu opens
leads with the shell's route. Differences from the plan:

- **Route A alone.** 20a.1's spike chose menus drawn by the shell from the
  app's DBusMenu tree (about 18 ms press to menu at 75 Hz, against 38.3 ms
  in the window); route B's menu windows were not built.
- **The menu model is muda's** (choices 26–30, chosen 2026-11-30): the
  app's tree is its bar, standard items by `isle-role`, empty menus left
  out, and About, Settings and Quit moved into Isle's app menu for an app
  that marks no roles. Chromium's empty top-level menus are filled as they
  are read.
- **The titlebar manager is at version 6**, not 5, for `isle_menu_v1`.
- **Kept windows show over full-screen apps** and in every desktop's
  spread with no badge; a move to one desktop lets go.
- **Not built from P1's PiP sheet:** the corner target's fade, spring and
  radius (it is the zone preview as drawn today), the aspect change's morph
  and crossfade, and the keyboard focus ring, which no window has yet.
- **⌘Tab during a drag** needed nothing: the switcher already carried one.

Bars in the VM: a Files context menu on screen at p50 24.4 ms, p90 29.0,
max 34.5 at 75 Hz against the in-window 38.3; Chromium's PiP first frame in
its corner; nothing kept or PiP in any frame over a full-screen game.

Found by the walk and fixed: a playing PiP could not be dragged; Chromium
titles its window "Picture-in-picture"; a free PiP's spot did not follow a
resize from its top or leading edge; the Window menu showed no chords;
Stage Manager's column outlived its desktop and a window moved off it
stayed parked (P16's); a moved window covered a kept one until the next
restack.

Open, not P20a's: a Files panel that grows itself draws into its old
surface until a configure (the Freya fork); a restarted Files gives its
first panel the main window's restored place.
