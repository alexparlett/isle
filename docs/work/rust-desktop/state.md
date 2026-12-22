# State

- Branch: `feature/rust-desktop`. v1's docs, canvas and screenshots are
  removed here and remain on `main`.
- Decisions: B1–B118 locked, the full text in `docs/DECISIONS.md` (B2
  revised to v1 parity; B17 the macOS north star). The brainstorm is
  complete.
- Shell UI spike done (`spike-shell-ui.md`; results in
  `docs/research/rust-desktop/shell-ui-spike.md`). Its code in
  `spikes/shell-ui/` is throwaway.
- Intent docs: `docs/design/` (compositor, shell, gaming, apps, platform),
  drafted, with B22–B30 folded in.
- Roadmap: `roadmap.md`, P1–P21 in milestones M1 (runs in the VM), M2
  (replaces v1 on the host) and parity, then P22 (HDR, B23) after
  cut-over.
- Spine: `docs/ARCHITECTURE.md` (planned), `docs/DECISIONS.md`,
  `docs/DESIGN.md` (placeholder until P1). README and CLAUDE.md point at
  them.
- Blocking P3 onwards: the user is merging upstream Freya v0.5.0-rc.8
  into `alexparlett/freya` (fork at rc.4).
- Coverage audit done: every decision reaches its intent docs,
  ARCHITECTURE and the roadmap, and the docs agree with DECISIONS.
- Presentation is separated from capability: each intent doc ends with a
  "For the design process" list that P1 answers (B24 rewritten). B18's
  arrangement stays a decision.
- The planning docs are committed.
- P1 planned in `p1-design.md`: six stages with a user gate each;
  mock-ups in HTML on a shared harness that reads `tokens.kdl`, moving to
  Freya once P3's preview mode exists; boards also published as private
  Artifacts.
- P1 stage 1: the three research notes are written
  (`design-macos.md`, `design-references.md`, `design-v1-lessons.md`),
  the interview is done, and `p1/brief.md` passed gate 1.
- P1 stage 2, batch 1 passed gate 2 (`p1/structure/`, board
  `p1/structure-1.html`, published as a private Artifact) after revision 1:
  at rest only the wallpaper and v1's pill; menus on demand; no Dock. B18
  and B19 are revised and the intent docs, DESIGN and the roadmap follow.
- P1 stage 2, batch 2 passed gate 2 (board `p1/structure-2.html`):
  notifications, Focus, Control Centre, lock and greeter, prompts,
  Spotlight with the Apps grid, capture, app conventions and Settings.
  Every recommendation accepted; the intent docs follow. Next: batch 3
  (parity surfaces: Notification Centre and widgets, Mission Control and
  the window model's rest, Files, Monitor, Keychain, Cleaner, the
  dropdown terminal, PiP, the on-screen keyboard, clipboard and emoji),
  which can run beside stage 3 (directions).
- P1 stage 3 passed gate 3: direction A, Frost (board
  `p1/directions-1.html`, tokens in `p1/directions/`). Batch 3 passed
  gate 2 (`p1/structure-3.html`); every recommendation accepted, the
  dashboard on Ctrl+Option+Cmd+W, no Connect to Server. Stage 2 is
  complete.
- P1 stage 4 passed gate 4 (board `p1/system-1.html`): `p1/system/`
  holds `tokens.kdl`, its `schema.md` for P3, `contrast.py` (all pass),
  `components.css`, `icons.md` (Phosphor, Papirus, Bibata) and
  `theming.md`. `docs/DESIGN.md` has its first draft. B13 now includes
  the Settings portal. - P1 stage 5, wave A passed gate 5 (board `p1/surfaces-a.html`, specs
  in `p1/surfaces/`, drawing kit `p1/surfaces/scene.js`): the island and
  its panels, menus, window chrome, the switcher, the wallpaper.
- Wave B passed gate 5 (board `p1/surfaces-b.html`): banners, Focus,
  Control Centre's modules, the lock and prompts, Spotlight, capture,
  Settings and the app conventions.
- Wave C passed gate 5 (board `p1/surfaces-c.html`); stage 5 is
  complete. The graph colours were replaced after a colour-vision check
  (`p1/system/data-colours.md`).
- P1 is done: stage 6's review (critique, accessibility, copy;
  `p1/review/`) applied, DESIGN.md signed off at gate 6, B31–B34 recorded,
  every intent doc's design list answered. The tokens, schema, contrast
  script and Phosphor subset in `p1/system/` move into the workspace when
  P2 lays it out; P3 reads the schema. Next: P2 (compositor core), planned
  by its own run; P3 waits for the Freya fork at rc.8.
- P2 planned in `p2-compositor.md`: nine choices made provisionally
  (binary and bus names, `kdl` with an own derive, JSON state, tokio on
  the worker, niri's redraw loop, the watchdog, client-side decorations
  until P4, NVIDIA defaults) and ten phases from the workspace to the VM
  boot and a host smoke test. Reviewed: the user took every
  recommendation (`isle-compositor`, `io.github.alexparlett.Isle`, the
  fork made with `gh`, the host smoke in P2).
- P2 phase 2.0 done: the Cargo workspace at the root (seven crates under
  `crates/`), P1's tokens, schema, contrast script and Phosphor subset in
  `data/`, the boards reading them there. Smithay pinned upstream at
  `118e34f`; the user deferred the fork. `knus` is KDL v1 only; `kdl`'s
  printer drops text, so settings writes splice by span.
- P2 phase 2.1 done in part: `isle-compositor` runs nested on the host
  (winit on the 5070 Ti) with the protocol baseline, niri's redraw loop,
  the watchdog and crash records. kitty, Chromium, VS Code and zathura
  map; a static desktop presents no frames. Not yet checked: typing and
  clicking in clients (by hand, or scripted once 2.5's Test interface
  exists), and foot, Firefox, a GTK 4 and a Qt 6 app, which the host
  does not have.
- P2 phase 2.2 done: the worker thread (tokio, two workers) runs the
  D-Bus service under a restarting supervisor and reaches the loop by
  jobs with a one-second limit. `io.github.alexparlett.Isle` serves
  Version1, Session1, Windows1 and Displays1, and Test1 in `test-hooks`
  builds; `isle` covers them with `--json`, exit 1 on failure and 69 when
  Isle is not running. Checked on a private bus.
- P2 phase 2.3 done: `isle-settings` with `#[derive(Section)]` and
  `#[derive(Choice)]`, the P2 schema (keyboard, outputs and pointers by
  identity, render device, a three-chord bind table, debug, one example
  app section), and a store that splices Sets into the file's own text.
  The worker owns the store and watches the file with inotify through its
  directory and a symlink's target; the loop applies keyboard, output
  scale, position and the watchdog live. `Settings1` and `isle settings
  get|set|status|schema`. `platform.md` acceptance 7 passes nested.
- P2 phase 2.4 done: `isle-state` keeps one versioned JSON file per
  domain under `~/.local/state/isle/`, moving a damaged or newer file
  aside as `.bad`; the worker's `Saver` writes the last value of a burst
  after half a second. Domains so far: the supervisor's crash history and
  the v1 import marker.
- P2 phase 2.5 done: `isle-compositor --headless` draws each output into
  a texture on an EGL device with no surface, a timer standing in for
  vblank. `Test1` injects keys, pointer and buttons through the same
  handlers devices use, adds and removes outputs, counts frames and
  writes screenshots. `isle-test-client` is a one-colour shm window that
  prints what it receives. `cargo test --workspace --features
  isle-compositor/test-hooks` runs seven headless tests, each on its own
  bus and runtime directory: mapping, input, idle frames, the stall
  timeout, a settings hand edit, a screenshot, outputs.
- P2 phase 2.6 done: windows follow an output away and back by its
  identity, the session survives no output, layer-shell with exclusive
  zones, and the udev backend (libseat, DRM output managers, libinput,
  themed cursors, VT switching, re-probing, `isle displays redetect`).
  Checked in the VM on tty8 (llvmpipe): kitty draws and takes typing,
  switching to tty1 and back redraws, scale changes live, redetect
  relights with kitty in place. Second-GPU scan-out moved to P14 and
  mode confirm-or-revert to P13.
- P2 phase 2.7 done: `isle-session` starts the compositor (beside it, or
  `ISLE_COMPOSITOR`), learns its socket through an inherited pipe,
  exports the session environment and starts `isle-session.target`
  (`data/systemd/`; graphical-session.target refuses a manual start),
  keeps `session.log` and the old one, adds the exit and log tail to
  crash records and keeps ten, restarts with a doubling backoff, and
  after three quick deaths starts on the defaults until `isle settings
  use-mine`. Four supervisor tests.
- P2 phase 2.8, VM part done: the guest's tty1 autologin runs
  `/repo/target/debug/isle-session` when `~/.isle-rust-session` exists
  (guest-side switch in `~/.bash_profile`; remove the file for Hyprland);
  `isle-session.target` and `graphical-session.target` come up, Super+Return
  opens kitty, typing works, `isle version` over ssh matches. Nested VRAM
  recorded (`docs/research/rust-desktop/p2-vram.md`).
- P2 host smoke run done (2026-10-04, tty8, run by the user): Isle opened
  the 5070 Ti (card2, overlay planes off), lit the AOC on DP-4 at
  3440x1440 at its preferred 60 Hz, took the Keychron and the pointer, no
  stalls or errors, about 6 MiB VRAM. The pointer jumped until pointer
  motion queued a redraw for Isle's own cursor (fixed). Cmd+Return opened
  nothing because v1's xremap, still running from the Hyprland session,
  grabs the Mac keyboard and sends Cmd+Return as Ctrl+Return. xremap.service
  is WantedBy graphical-session.target, so isle-session.target would start
  it in a real Isle session too: P5 retires xremap, and P14 must disable
  v1's units before the host moves over.
- P2 is done (2026-10-04): ARCHITECTURE has How the core runs, B35 and
  B36 are recorded, the intent docs' open points P2 settled are answered,
  and `p2-compositor.md` ends with its outcome. Next: P3, the shell
  runtime, once the Freya fork is at rc.8; P4 (windows) and P5 (keyboard)
  need only P2 and can start before it.
- P3 planned in `p3-shell-runtime.md` (2026-10-04): `freya-embed` in the
  fork, `isle-shell`, `isle-tokens`, `isle-ui` and `isle-preview` here;
  one Skia context, waking instead of ticking, panic boundaries, tokens
  generated from the shipped file, blur and the glass floor, AT-SPI, the
  preview under `dx`. The user took every recommendation. Phases 3.0–3.10.
- P3 3.0–3.3 done (2026-10-04): `freya-embed` on the fork's
  `isle/freya-embed` branch,
  `isle-shell` hosting surfaces with input, focus return and AT-SPI, the
  probe surface in test builds, `Shell1` and `isle shell`.
- P3 3.4–3.7 done (2026-10-04): panic boundaries with rebuild and the
  five-a-minute guard, `isle-tokens` and the `appearance` settings live in
  every surface, compositor transitions with a rounded clip, glass blur
  and its contrast floor.
- P3 is done (2026-10-04): ARCHITECTURE has How the shell runs; B37 (the
  surface model), B38 (tokens typed from the shipped file) and B39 (glass
  is the compositor's) are recorded; `shell.md`'s open points answered and
  its budgets set (250 MB RSS, 200 MiB VRAM; a soak margin of 10% or 20
  MB); measurements in `docs/research/rust-desktop/p3-runtime.md`. The
  preview is `isle-preview <surface>`, with `--watch` in place of dx's hot
  patch, which fails across workspace crates. Open: the soak keeps 2 to 5
  KB a cycle on the loop's thread (VRAM flat); a heap profiler settles it
  before the 24-hour soak. The fork's changes merged as
  alexparlett/freya#10 (2026-10-05) and Isle pins that merge on the fork's
  `main`. Next: P4 (windows), P5 (keyboard) or P6
  (island and menus), all now unblocked.
- P4 planned in `p4-windows.md` (2026-10-05): one window registry with
  Smithay's `Space` as its shown part, desktops per output, places, zones,
  hide and quit, title bars as attached Freya surfaces, the zoom menu,
  Xwayland. The user took every recommendation. Phases 4.0–4.10.
- P4 4.0–4.9 done (2026-10-05): the window registry, placement and
  places, zones and tiling, apps with hide, close and quit, desktops and
  full-screen desktops, rounded corners, shadows and window motion, title
  bars as attached surfaces, the zoom menu and pointer panel, Xwayland.
  Checked by the workspace's 118 tests, 38 of them headless window and X11 tests, and in the VM with kitty, GTK 4, Qt 6,
  xterm and xeyes, where the ready pipe held open by Xwayland was found
  and fixed.
- P4 is done (2026-10-05), its host run on tty8 passed by the user: ARCHITECTURE has How windows are kept,
  B40–B42 are recorded, `compositor.md`'s open points are answered and
  `p4-windows.md` ends with its outcome. Next: P5 (keyboard) or P6 (island
  and menus).
- Smithay fork made (2026-10-05): `alexparlett/smithay`, its `isle` branch
  at upstream `118e34f`; the SHAPE patch merged into it as
  alexparlett/smithay#1 and Isle pins that merge (`03d4920`). Isle's patches stay
  in the fork, not upstream (B43). Decorations now follow each protocol
  (B43): xdg- and KDE decoration negotiation honoured, clients told to draw
  their own with bars off, X11 by window type, Motif title bit,
  `_GTK_FRAME_EXTENTS` and SHAPE. xeyes in the VM draws as its eyes alone.
- P4 host run (2026-10-05): Chromium (Wayland and X11), VS Code, Steam and a
  full-screen game behaved on the 5070 Ti. Fixed: Isle drew while its console
  was in the background. Left for P14: the supervisor's exit clears the
  session variables from the user manager, which a session running beside it
  shares, and v1 and Isle share `~/.local/state/isle/session.log`.

- P5 planned in `p5-keyboard.md` (2026-10-05): `isle-keys` as the engine,
  the seat fed only what Isle emits, per-keyboard profiles and keymaps,
  withheld Cmd and Option, the shortcut set replacing `binds`, translation
  tables as a shipped data file, games, inhibitors, injection, recording,
  Sticky and Slow Keys, xremap retired. The user took every
  recommendation, with v1's chords revisited rather than carried and the
  game flag read from Steam's own labels. Phases 5.0–5.7.
- P5 5.0–5.6 done (2026-10-05): `isle-keys` (profiles, keymaps, chords,
  the shortcut table, translation tables, the engine); keyboards by name
  with Mac and PC profiles, the seat's keymap following the typing
  keyboard; Cmd and Option withheld and translated, one focus path; the
  `shortcuts` section with clash refusal, reserved chords, media keys,
  held chords; `data/keys/translation.kdl`; games, inhibitors with
  Cmd+Escape, Isle's own keys, recording; Sticky and Slow Keys; xremap
  conflicted away. Checked headless and in the VM (wev, xev, kitty, GTK 4).
- P5 is done (2026-10-05), its host run on tty8 passed by the user: ARCHITECTURE has How
  keys are read, B44–B46 are recorded, `compositor.md`'s and `gaming.md`'s
  open points answered, `p5-keyboard.md` ends with its outcome. Steam's
  `STEAM_GAME` X11 label is read through alexparlett/smithay#2, merged, and
  Isle pins that merge (`764ad1b`). Next: P6 (island and menus).
- P5 host run (2026-10-05): both Keychron receivers type `gb(mac)`, Cmd
  chords behave in kitty, Chromium, VS Code, GTK 4 and Qt 6, a game keeps
  Ctrl. Fixed on the way: the layout defaults to the system's, and input is
  opened when a session started on another console comes to the front.

- P6 planned in `p6-island-and-menus.md` (2026-10-05), reviewed: the user
  took every recommendation and kept it one packet. It covers
  the wallpaper as a compositor element, the island as one shape the
  compositor springs over a tree fed the spring's progress, one queue model
  sources post to, the top edge decided in one place, Control Centre's frame
  with Dark Mode and Keyboard layout, `isle-ui`'s first components, the bar
  as one surface per output, `isle-menus` with the registrar before the
  first client, `org_kde_kwin_appmenu`, `gtk_shell1` v5 with title-bar
  gestures, the fallback from labelled table rules, search, the window
  menu, a launch path. Research in `global-menu-2026.md`. Phases 6.0–6.8.
- P6 6.0–6.7 done (2026-10-06): the wallpaper, `isle-ui`'s first
  components and the launch path, the island and its queue, Control
  Centre and the top edge, the menu bar and its fallback, the four menu
  sources with the registrar, Help's search, the measures (release:
  island and bar under 2 ms p95, 163 MB and 92 MiB at most). Checked in
  the VM with Qt 6, Chromium, LibreOffice and GTK 3 and 4 apps.
- P6 is closed (2026-10-06) but for the host run on tty8, the user's:
  ARCHITECTURE has How the top of the screen works, B47–B52 are recorded,
  the intent docs' open points answered, `p6-island-and-menus.md` ends
  with its outcome. Next: P6's host run, then P7 (switcher).
- The user waived P6's host run (2026-10-07).
- P7 planned in `p7-switcher.md` (2026-10-07): the switcher takes no seat
  focus and reads keys while Cmd is held, commits only on release, one pure
  model, previews as compositor textures the tree draws through the shared
  Skia context, background apps by their processes, exclusive surface
  groups, attention levels, LauncherEntry, Steam names and covers in
  `isle-games`. The user took every recommendation. Phases 7.0–7.7.
- P7 is done (2026-10-07): the switcher takes no focus and commits on
  release, its model is pure, previews are compositor drawings copied into
  Skia images, background apps are known by their processes, LauncherEntry
  gives badges, progress and urgency, `isle-games` names Steam's games, and
  the switcher closes the menu-bar surfaces. ARCHITECTURE has How switching
  works, B53–B57 are recorded, the intent docs' open points answered,
  `p7-switcher.md` ends with its outcome; measures in
  `docs/research/rust-desktop/p7-switcher.md`. Checked headless and in the VM;
  no host run (the user's choice). Next: P8 (services, notifications and
  Control Centre).
- P8 planned in `p8-services.md` (2026-10-07): a crate per daemon family
  with one shape, snapshots coalesced onto the loop, audio over the Pulse
  protocol in pure Rust (libpulse links libdbus; B11 revised at close),
  DDC/CI written by Isle, OSDs from changes, the notification server owned
  before the socket, a pure banner model, Focus as a pure model with Game
  Mode as a mode, the tray Isle's own, Control Centre's modules, pages and
  edit mode, fake daemons on a private system bus. The user took every
  recommendation: Notification Centre's notifications moved in from P17,
  night light to P12, one packet. Phases 8.0–8.15.
- P8 8.0 done (2026-10-07): `isle-bus`, the harness's system bus and
  `isle-fakes`, snapshots coalesced onto the loop, the resume clock, typed
  page rows with scrolling, and the slider, scrubber, switch, spinner and
  scroll area. Next: 8.1 (power).
- P8 is done (2026-10-07): the service crates publish whole snapshots that
  reach the loop once a frame (B60); audio over the Pulse protocol in Rust,
  the camera from PipeWire's graph (B11 revised); DDC/CI written by Isle
  (B65); OSDs from changes (B62); Isle the notification server with one
  decision per arrival, a pure banner model and Notification Centre as the
  island's second panel (B63); Focus as one pure function with Game Mode a
  Focus (B64); the tray Isle's own watcher and host (B61); Control Centre's
  modules, pages, edit mode, gallery and keyboard. ARCHITECTURE has How
  services reach the shell, How notifications are decided and shown and How
  Focus decides; `p8-services.md` ends with its outcome; measures and the
  VM in `docs/research/rust-desktop/p8-services.md`. No host run. Next: P9
  (lock and prompts).
- P9 planned in `p9-lock-and-prompts.md` (2026-10-08), reviewed choice by
  choice: the lock is the core's state with its own render path and a
  runtime marker; PAM runs in an `isle-auth` helper process; the compositor
  holds the typed password; idle is one policy and one timer with
  ScreenSaver served; prompts are one queue over a compositor scrim with
  the polkit, keyring, NetworkManager and Bluetooth agents behind them; one
  engine ends the session; Force Quit. Every recommendation taken but two:
  no fingerprint in P9, and logind's `Unlock` honoured. Phases 9.0–9.14.
- P9 is done (2026-10-09): the lock as the core's state with its own render
  path and the runtime marker (B66); PAM in the `isle-auth` helper (B67); the
  minimal lock at the second panic (B68); idle as one policy with its holds
  (B69); prompts as one queue over a compositor scrim (B70), with the
  polkit, keyring, NetworkManager (VPN included) and Bluetooth agents keeping
  no secrets (B12 revised, B71); one engine ending the session, Force Quit
  and the not-responding alert (B72). ARCHITECTURE has How the lock holds,
  How idle decides, How prompts are asked and How the session ends;
  `p9-lock-and-prompts.md` ends with its outcome; measures and the VM in
  `docs/research/rust-desktop/p9-lock-and-prompts.md`. Not checked: the
  right password in the VM (no test password), a video holding idle (a
  logind idle inhibitor stood in), DPMS and the keyring on the host. No host
  run. Next: P10 (Spotlight).
- P10 planned in `p10-spotlight.md` (2026-10-09), reviewed: the user took
  every recommendation but one, every pick pasted rather than typed. A placed
  surface that takes the keyboard with keys buffered from the chord, one
  pure model, fast sources on the loop and slow ones on the worker in a new
  `isle-search`, ranking by tier then decaying use, Isle's own file index,
  `fend-core`, a generated emoji table, clipboard history moved in from P20,
  games from every launcher and root, the vault left to P20. Research in
  `docs/research/rust-desktop/spotlight-2026.md`. Phases 10.0–10.14.
- P10 10.0 done (2026-10-09): `isle-search`, the tiered matcher, ranking
  with use and the `usage` domain; Help's search on the matcher.
- P10 10.1 done (2026-10-09): the app index's new keys and translations,
  Flatpak dirs, categories, AppImages, DBusActivatable and run commands in
  the launch path. 
- P10 10.2 done (2026-10-09): Steam, Heroic and Lutris from every root,
  launching through the launchers, entries folding into games, gamescope's
  game.
- P10 10.3 done (2026-10-09): the pure model.
- P10 10.4 done (2026-10-09): the surface, keys from the chord, the centre
  group, the clipboard core with the Xwayland read fixed.
- P10 10.5 done (2026-10-09): the fast sources and choosing them.
- P10 10.6 done (2026-10-09): the Apps view, favourites, the category
  filter, menus, badges.
- P10 10.7 done (2026-10-09): the file index and contents search.
- P10 10.8 done (2026-10-09): the calculator, Run and the web.
- P10 10.9 done (2026-10-09): emoji and the paste path that puts the
  clipboard back; Xwayland now follows the Wayland clipboard.
- P10 10.10 done (2026-10-09): clipboard history in the compositor.
- P10 10.11 done (2026-10-09): dragging files and clipboard items out.
- P10 10.12 done (2026-10-09): `isle spotlight`, `isle search`, the one-app
  scope.
- P10 10.13 done (2026-10-09): measures and the VM in
  `docs/research/rust-desktop/p10-spotlight.md`; tests share fontconfig's
  cache again.
- P10 is done (2026-10-09): ARCHITECTURE has How Spotlight searches and How
  the clipboard is kept; B73 (the compositor owns Spotlight's model and
  keys), B74 (sources in `isle-search`), B75 (tier, then use), B76 (Isle's
  own file index), B77 (games through their launchers' entries), B78
  (clipboard history in the compositor), B79 (every pick pasted) are
  recorded; the intent docs' open points answered; the roadmap's P13, P15,
  P16 and P20 entries follow; `p10-spotlight.md` ends with its outcome. No
  host run. Next: P11 (capture and portals).
- P11 planned in `p11-capture.md` (2026-10-09), reviewed: the user took
  every recommendation. Stills rendered from the compositor's own element
  list, the freeze and its veil the compositor's, PipeWire streams made on
  the loop with module-rt off, recording in an `isle-record` helper with
  ffmpeg (NVENC, else x264), `isle-portal` as hand-written zbus on the
  worker with the sender checked, Access answered by Isle, the picker a sheet
  through xdg-foreign, the Settings and Inhibit portals, ext-image-copy-capture
  without wlr-screencopy. Research in
  `docs/research/rust-desktop/capture-2026.md`. Phases 11.0–11.15.
- P11 11.0 done (2026-10-09): stills of a screen, a region or a window from
  the compositor's element list, written as PNG or copied.
- P11 11.1 done (2026-10-09): Shift+Cmd+3 and its Ctrl form.
- P11 11.2 done (2026-10-09): the freeze and the pick, region and window.
- P11 11.3 done (2026-10-09): the thumbnail, its menu, flick and drag.
- P11 11.4 done (2026-10-09): the toolbar's shot modes, Options and the countdown.
- P11 11.5 done (2026-10-09): the colour pick and its loupe.
- P11 11.6 done (2026-10-09): PipeWire streams of a screen, a portion or a window.
- P11 11.7 done (2026-10-09): recording through `isle-record`, H.264 and AAC in MP4.
- P11 11.8 done (2026-10-09): `isle-portal`, the name, the sender check, Access.
- P11 11.9 done (2026-10-09): ScreenCast with the picker, restore data and Stop.
- P11 11.10 done (2026-10-09): the Screenshot portal, both kinds, and PickColor.
- P11 11.11 done (2026-10-09): the Settings and Inhibit portals.
- P11 11.12 done (2026-10-09): ext-image-copy-capture, its sources, ext-foreign-toplevel-list.
- P11 11.13 done (2026-10-09): `Capture1`, `isle capture`, `isle portal`, the Screenshot control.
- P11 11.14 done (2026-10-09): measures and the VM in `docs/research/rust-desktop/p11-capture.md`.
- P11 is done (2026-10-09): every capture the compositor's own render (B80);
  streams produced on the loop (B81); recording in the `isle-record` helper
  with ffmpeg (B82); `isle-portal` on the worker with Access answered by Isle
  (B83); shares coming back by what the user saw (B84); ext capture protocols
  without wlr-screencopy (B85). ARCHITECTURE has How a capture is rendered,
  How streams are produced and How the portal backend answers;
  `p11-capture.md` ends with its outcome; measures and the VM in
  `docs/research/rust-desktop/p11-capture.md`. No host run. Next: P12
  (gaming).
- P11's leftovers built (2026-10-09), with alexparlett/smithay#3 merged and
  pinned: the picker a sheet through xdg-foreign, its Portion tab and typing
  filter; the metadata cursor; image-copy into dmabufs and its cursor
  sessions, its sessions in the Sharing row; Show mouse clicks; panels
  liftable in the pick; asks made while locked held; the countdown for
  apps' shots and a click to cancel it; round handles, rounded lines, the
  swatch and the camera pointer. `p11-capture.md`'s outcome lists them.
- P12 planned in `p12-gaming.md` (2026-10-10), reviewed: the user took
  every recommendation: scanout
  made provable by a plane trace and scanout feedback, presentation times
  from the hardware, syncobj, fifo, commit-timing, content type, pointer
  constraints and relative motion, VRR live with the pointer held to the
  game's frames, the preferred size at its highest rate, async flips from
  Smithay #1948 in the fork behind `output.tearing` (off) and the game's
  ask, ancestry and content type in detection, Steam's quit, toasts and Big
  Picture, night light on the CRTC's gamma LUT with a shader fallback and
  `isle-sun`, the host run part of done. Research in
  `docs/research/rust-desktop/gaming-2026.md`. Phases 12.0–12.9.
- P12 12.0 done (2026-10-10): alexparlett/smithay#4 (async page flips,
  Smithay #1948 rebased) and #5 (wp_tearing_control_v1) merged and pinned
  (`049c787`); Isle passes `PresentationMode::VSync` until 12.4.
- P12 12.1 done (2026-10-10): hardware presentation times and flags,
  feedback for layers and X11 popups, the plane trace (`isle displays
  trace`), scanout dmabuf feedback, the fastest rate by default.
- P12 12.2 done (2026-10-10): syncobj, fifo, commit-timing, content-type,
  buffer blockers, pointer constraints and relative motion with their
  releases. A hidden fifo client is released only when some output draws;
  12.5's pacing of hidden windows covers it.
- P12 12.3 done (2026-10-10): VRR decided per frame from the setting, the
  connector and the full-screen window in front; the pointer held to the
  game's frames.
- P12 12.4 done (2026-10-10) but for the fork's merge: tearing behind
  `output.tearing` and the game's ask, composited frames on vsync through
  `FrameFlags::ASYNC_SCANOUT_ONLY` on the fork's `async-scanout-only`
  branch, which Isle pins by commit (`10e6b3c`) until its pull request is
  opened (gh needs `gh auth login`) and merged.
- P12 12.5 done (2026-10-10): ancestry, content type and `steam_proton` in
  detection, `isle windows game`, no places for games, motion still in Game
  Mode, hidden windows paced.
- P12 12.6 done (2026-10-10): Steam's quit, toasts and Big Picture;
  nested gamescope on a headless Isle.
- P12 12.7 done (2026-10-10): night light on the CRTC's gamma ramp with
  its schedule, tap, Game Mode hold and fades, `isle-sun`, appearance Auto
  real; no shader fallback.
- P12 12.8 (2026-10-10): measured headless and in the VM
  (`docs/research/rust-desktop/p12-gaming.md`); the host run on tty8, part of
  P12's done, is the user's, with its checklist in that note.
- P12 is closed (2026-10-10) but for the host run on tty8 and the fork's
  `async-scanout-only` pull request (gh needs `gh auth login`): ARCHITECTURE
  has How a frame reaches the screen and How night light is applied,
  B86–B91 are recorded, `gaming.md`'s and `compositor.md`'s open points
  answered or left to the host run, the roadmap's P12, P13 and P22 entries
  follow, `p12-gaming.md` ends with its outcome. Next: the host run, then
  P13 (Settings, core).
- P13 planned in `p13-settings.md` (2026-10-17), reviewed: the user took every
  recommendation.
  Settings as the first app on a shared `isle-app` crate; 21 panes (the
  roadmap's and those whose settings exist), rows gated on a board first;
  software rendering by default pending the host measure; one instance
  through `org.freedesktop.Application`; the Wayland extras bound on the
  window's surface; a DBusMenu exporter; the theme from `Shell1`; the store
  gaining Reset, Remove, Values and empty lists; display changes applied
  live and reverted by the compositor; the index generated from the panes;
  the hot-corner engine with the actions that exist. Research in
  `docs/research/rust-desktop/settings-2026.md`. Phases 13.0–13.15.
- P13 is built (2026-10-17), host run pending, the user's: `isle-app`
  under every app (one instance, the desktop's theme and settings followed,
  writes through `Settings1`, the command table as DBusMenu, the Wayland
  extras on the window's surface); Settings' 21 panes on the gated rows
  with View › Show Changed Settings; the compositor's lights over an Isle
  app (`isle_titlebar_v1`); display changes held and reverted by the
  compositor; ext-background-effect-v1 served; the hot-corner engine;
  `spotlight.sources-off`; Identify. Headless, Settings passes `apps.md`
  bars 3 to 8; idle it is 59.8 MB PSS in software with its sidebar glass
  (Freya's software driver presents ARGB since), 151.6 MB on GL (debug).
  The VM ran every pane against its daemons and a display change that
  reverted by itself. B94–B99 recorded, B25 and B26 revised, `apps.md`'s
  conventions and open points answered, the rows in
  `p1/structure/settings.md`, the roadmap's P13, P14, P16 and P20 entries
  follow, `p13-settings.md` ends with its outcome. Next: the host run
  (`docs/research/rust-desktop/p13-settings.md`), then P14.
- P14 split (2026-10-19, the user's choice): P14a installs Isle and makes
  it a session chosen at tuigreet beside Hyprland, before the parity
  packets; P14b, the switch (greeter mode, v1 import, theming, `isle
  setup` in full, updates, a second GPU), moves to M2 just before P21.
  P14a planned in `p14a-session.md`, reviewed: the user took every
  recommendation; research in
  `docs/research/rust-desktop/session-2026.md`.
- P14a is built (2026-10-19), host run pending, the user's: `isle-git` from
  `pkg/arch/PKGBUILD` and `tools/package.sh`, the binaries carrying their
  data and their helpers pinned (B100); Isle beside v1 with tuigreet, the
  portals file per desktop, xremap kept out, the marker per logind
  session, the logs apart and the manager's variables unset only while
  Isle owns it (B101); Login Items (B102); `isle setup` (B103). The VM ran
  it end to end. ARCHITECTURE has How Isle is installed. Next: the host
  run (`docs/research/rust-desktop/p14a-session.md`), with P12's and P13's
  on that install, then P15.
- P15 planned in `p15-files.md` (2026-10-20), reviewed: the user took every
  recommendation. One packet, the panels halfway; `isle-fs` (the engine,
  shared with the Cleaner), `isle-files` and an `isle-thumbnail` helper;
  `isle-app` for many windows with its own data device for drag and drop
  and the clipboard; FileChooser handed to Files over `Files1` with an
  answer signal, the panel a modal child through xdg-foreign and
  xdg-dialog, grouped under the asking app; `QuickLook1` on Files' name,
  floating over its caller through `isle_titlebar_v1` version 2; files
  opened through `isle-apps` rather than `xdg-open`; Files the file manager
  only in Isle; Trim by re-encoding; Default apps in Settings › Apps;
  search by walking, no content index. Research in
  `docs/research/rust-desktop/files-2026.md`. Phases 15.0–15.18.
- P15 is built (2026-10-21), host run pending, the user's: Files on
  `isle-fs` (B104) with the thumbnail helper (B105), jobs that lose nothing
  and undo (B106), opening through Isle's lists (B107), search by walking,
  Get Info and Files' settings indexed for Spotlight; the panels handed
  over `Files1` (B108) as modal children of the asking window (B109);
  Quick Look on `QuickLook1`, floating through `isle_float_v1` (B110), with
  Markup and Trim (B111); the shell's ties, Default apps, `isle setup`'s
  folder step, and the package. Measures and the VM in
  `docs/research/rust-desktop/p15-files.md`. Next: the host run on the
  installed package, then P16.
- P16 planned in `p16-mission-control.md` (2026-10-26), reviewed: the user
  took every recommendation, then deferred trackpad gestures, the Trackpad
  pane and pointer-gestures to a packet of their own (the host has no
  trackpad). One packet with Stage Manager last and cuttable; the switch
  keeps its slide at the token's distance; Mission Control's model and
  keys the compositor's, its windows drawn in the compositor's pass
  between two shell surfaces (B54 revised); Show
  Desktop by real moves; Split View as a full-screen desktop of two panes;
  B8's layout trait with Stage; the corner dwell at 250 ms (B99 revised); a
  rows board at 16.1. Research in
  `docs/research/rust-desktop/mission-control-2026.md`. Phases 16.0–16.14.
- P16 is built (2026-10-26), host run pending, the user's: gate 16.1 passed
  on two boards (the rows, and Mission Control's surfaces drawn for the
  first time). Mission Control on every screen, its windows drawn by the
  compositor between two shell surfaces (B112), its model pure and its
  input the compositor's (B113); App Exposé and the tray; Show Desktop by
  real moves (B114); Split View as a desktop of two tiled panes with the
  chooser as a Mission Control mode (B115); the layout trait with Stage
  Manager (B116); mouse buttons as chords (B118); the corners' new actions
  at a 250 ms rest (B99 revised); Settings' new rows. Trackpad gestures wait
  for a trackpad (B117), a packet after cut-over. Release: both surfaces
  under 2 ms p95 with twenty live windows. Next: the host run
  (`docs/research/rust-desktop/p16-mission-control.md`), then P17.
- P15b planned in `p15b-files.md` (2026-10-26), reviewed: the user took
  every recommendation, the context-menu board included. P15
  left Files crashing, with multi-select, Columns' Back and Show Hidden
  Files broken and no context menus; an audit and a VM pass with real
  input found about 110 gaps against P1's sheets (the `Files spec gaps`
  artifact). Four tiers, the last cuttable; context menus in the window
  behind a board gate (`Files context menus`); every tab's State owned by
  the window; modifiers on Freya's mouse events in the user's fork;
  `window.rs` split first; closed by a walk of the sheet. Phases
  15b.0–15b.14, built and walked by 2026-10-28 (the walk in
  `docs/research/rust-desktop/p15-files.md`). The walk's declines
  accepted (B120). The screenshot window fixed after (B122), and an
  app's quit question brought in front of the session's end (B123).
  Next: the user's day on the host, then P17.
- P17 planned in `p17-widgets.md` (2026-10-28), reviewed: the user took
  every recommendation but sources, which use gitoxide. One packet, Yours' author tools last and cuttable; no gate. The
  dashboard's model and keys the compositor's, its backdrop the
  compositor's pass as the lock's, one overlay at a time moved into one
  function; the layout and each widget's settings in `settings.kdl` with an
  open section for providers'; the registry's six QML widgets as built-ins;
  `isle-sysinfo` shared with Monitor, Weather fetched by the host, a timer
  service; `isle-providers` as the one runner for every kind, sandboxed by
  bubblewrap with a bus proxy and a filtering network proxy; the permission
  vocabulary as P1's five grant rows; providers display only; sources
  through gitoxide (`gix`), Isle's index as `providers.json` beside v1's with
  three example providers. Research in
  `docs/research/rust-desktop/widgets-2026.md`. Phases 17.0–17.16.
- P17 is built (2026-10-28), host run pending, the user's: the widgets
  dashboard as the compositor's, drawn as the lock is on two surfaces
  (B124); twelve built-ins, `isle-sysinfo` shared with Monitor (B130),
  weather fetched by Isle, the timer service; the grid editor and the
  gallery; providers in bubblewrap with a bus proxy and a filtering
  network proxy (B125), P1's grant rows as the permissions (B126), display
  only (B127); sources through gitoxide with `providers.json` beside v1's
  index (B128); the layout and widgets' settings in `settings.kdl` (B129);
  Settings › Privacy & Security › Providers. Bar 5 met with the default
  layout and P1's full canvas on 3440×1440. Walked in the VM by real input
  (`docs/research/rust-desktop/p17-widgets.md`). The motion followed
  (2026-10-29, B131): plates scaling about their own centres, the
  neighbours' flow and the drop's landing, by the compositor's pieces of
  the textures; Tag release… through gix. Open: pushing the registry's
  `isle-2-providers` branch and the host run. Next: the host run, then
  P18.
- P18 planned in `p18-controllers.md` (2026-10-29), set aside unreviewed. One
  packet, read-only; `isle-pads` on `evdev`, shared by the compositor's
  worker and Settings; presence by udev; pad input as activity sampled at
  once a second, drift and the lock excluded; pad names on UPower's
  batteries; a pad's touchpad no pointer; the Puck's battery through hidraw
  if a probe allows; Settings › Game Controllers behind gate 18.1. Research
  in `docs/research/rust-desktop/controllers-2026.md`: uaccess covers
  joystick nodes, the keyboard's receiver is tagged a joystick, and the
  host's Steam Controller is seen only as Steam Input's pad, with no
  battery outside Steam. Phases 18.0–18.9.
- P18 skipped (2026-10-29, the user's choice): not useful now; its plan
  stays as written.
- P19 split into three packets (2026-10-29, the user's choice): P19a
  Monitor, P19b Cleaner, P19c Keychain, in that order. Research for all
  three in `docs/research/rust-desktop/apps-2026.md`. P19a planned in
  `p19a-monitor.md`, for review: `isle-sysinfo`'s new readers, both GPUs
  by NVML and fdinfo, TCP per process by sock_diag with UDP said, sampling
  only while shown (covered and locked windows suspended, `shown` on
  `isle_titlebar_v1` v3), signals through pidfds and a pkexec helper,
  priority with `CPUWeight`, a shared table and graph in `isle-ui`; no
  gate. Phases 19a.0–19a.15. The PPT probe ran 2026-10-29: PPT tracks
  RAPL (+4% idle, +1.6% in a game), reported in milliwatts.
- P19a reviewed 2026-10-29, every recommendation taken; building. 19a.0
  done.
- P19b planned in `p19b-cleaner.md` (2026-10-29), for review: `isle-scan`
  (walk, kinds, rules, duplicates) shared with P20's Storage page, the walk
  hand-rolled on `rustix`, rules as KDL, the basket through `isle-fs` with
  a check before moving, `isle-clean-helper` for the system's share,
  Untouched by the later of access and change on `noatime` disks; no gate.
  Phases 19b.0–19b.13.
- P19c planned in `p19c-keychain.md` (2026-10-29), for review:
  `isle-secrets` (Secret Service, kinds, Wi-Fi, SSH and the agent, the
  generator, the gate) shared with P20's vault and `*` scope; the gate at
  `auth_self` with Keychain holding the grant, not `auth_self_keep`;
  copies withdrawn with the process kept until then; Logins built though
  the host has none; no gate, three copy lines. Phases 19c.0–19c.13.
- P19p (compositor performance) planned and reviewed 2026-10-30, building:
  `p19p-performance.md`, evidence in
  `docs/research/rust-desktop/p19p-performance.md`. On the host, after 25
  minutes the compositor used 75% of a core: the file index rescanning
  itself on its own opens took 64%, and full redraw passes at 144 Hz took
  8%. RSS was 440 MB, with a 662 MB peak, mostly glibc arenas with THP. The
  session and every app inherit greetd's nice 16 from ananicy. Runs before
  P19b. Phases 19p.0–19p.7.
- P19p built 2026-10-30 (phases 19p.0–19p.5, B132–B136): the index hears
  only names, `isle perf` and `Displays1.Perf`, the session and apps at nice
  0 with an ananicy rule for the compositor, one list of the windows and
  below a frame, glass skipping its bind when nothing behind it changed,
  island redraws only on change, two malloc arenas with trims, bounded
  image caches, notification pictures pruned. 19p.6 cut. Host run pending:
  the user packages and installs with `tools/package.sh`, then an hour idle
  and an hour with a game read with `isle perf --watch` against the bars.
- P19p host run (2026-10-30 and 31): idle 0 frames and 0.0–0.2% CPU, the
  index quiet overnight, a game at 2.4–4.6%; anonymous memory levelled at
  169 MB, 112 MB of it huge pages. 19p.8 added at the user's choice (B137):
  no huge pages for the compositor, back on for every app it starts. Next:
  package it and run one more night.
- P19a on the host (2026-10-30): the package missed the process helper
  (installed from the wrong folder) and Monitor panicked switching CPU to
  Memory and back with app icons in the rows (Freya loses a component's
  scope inside a keyed element that moves far; the table's rows are now
  unkeyed). An app's panic also ended in a segfault from `isle-app`'s data
  thread destroying its proxies on the freed display; fixed. 19a.15's host
  run still pending; its decisions are recorded from B139, since P19p took
  B132–B137 and the alert order took B138.
- P19b reviewed 2026-10-31, every recommendation taken; building. 19b.0
  done.
- P19b built 2026-10-31 through 19b.12: `isle-scan` (the walk, kinds,
  rules in KDL, duplicates with FIEMAP's sharing, the system's share),
  `isle-clean-helper` and its policy, and `isle-cleaner` (Overview,
  Cleanup, Space's map and list, Large files, Untouched, Duplicates, the
  basket with one undo, Empty Trash…, Choose folder…, drop to scan, the
  narrow window), packaged. Walked in the VM. Cut: dragging rows and tiles
  out; not built: the basket's and rows' height and width motion, Map and
  List's crossfade. Next: 19b.13, the
  host run with the user (package and install, the home's scan and memory,
  Cleanup's rows read through before anything moves, the System card
  against `paccache` and `du`, a small basket moved and undone), then the
  close's record.
- P19b done 2026-11-01: the user passed the host run. B138 (an alert's
  action trails as its default) and B139 (btrfs bytes on disk through
  `isle-clean-helper extents`) came of it. P19a's 19a.15 host run is still
  owed. Next: P19c.
- P19c reviewed 2026-11-01, every recommendation taken; building. 19c.0–19c.4 done and 19c.5
  in part: `isle-secrets` (Secret Service on its own calls with oo7's crypto, kinds, Wi-Fi,
  SSH and the agent, the gate, the generator), the fakes, `isle-app`'s secret selection,
  `Shell1.Copied`. polkit's `_keep` outlives ten minutes in the VM, which choice 16 already
  does not rely on. Next: the policy file, then the window (19c.6).
- P19c built 2026-11-01 through 19c.12: `isle-keychain` with Edit, New login, the delete
  alerts, the generator, Wi-Fi and SSH details, the SSH sheets and keys to the Trash, the
  settings window and section, locks, a missing and a frozen keyring, the narrow form;
  choice 26's tests and the bars; walked in the VM. Found in the walk and fixed: the
  compositor's keyring prompter never satisfied gnome-keyring 51 (the exchange's group was
  1024-bit, gcr's is 1536; no `password-strength` for a new keyring). Next: 19c.13, the host run with the user
  (package and install, the keyring's items read through, a Wi-Fi password, `id_ed25519` in
  the agent, a login made and deleted, bars 1 and 2), then the close's record.
- P19a and P19c are done (2026-12-03): the user counted both host runs
  as passed, their checklists unrecorded. B181–B184 (Monitor) and
  B185–B188 (Keychain) recorded, ARCHITECTURE has How Monitor samples and
  How Keychain reads secrets, `apps.md` cites them, and both sheets end
  with their outcomes.
- P14 split again (2026-11-01, the user's choice): P14b is the greeter
  alone, built now, and the rest of the switch (the v1 import, theming,
  the rest of `isle setup`, updates, a second GPU, v1's units) is P14c.
  P14b planned in `p14b-greeter.md`, reviewed: every recommendation
  taken; it includes the lock's field taking Cmd+A, Cmd+V and
  Cmd+Backspace. Building.
- P14b built 2026-11-01 through 14b.7, headless: the field's chords,
  `isle_auth::greetd` and a fake greetd, `isle-compositor --greeter`, users
  from AccountsService with the list and the session menu, the look each
  session publishes, the handoff, the session-failed line, the fallback to
  tuigreet, the PAM files, tmpfiles and the `greeter` setup step.
- P14b built 2026-11-02 (14b.8, the VM): signed in through greetd to Isle
  and to Hyprland, the look drawn, the fallback to tuigreet, Ctrl+Alt+F2
  fixed for PC-profile keyboards. B140–B143 recorded (P19a and P19c, still
  to close, take theirs from B144), ARCHITECTURE has How the greeter signs
  in, `p14b-greeter.md` ends with its outcome. Next: the host run, the
  user's (`docs/research/rust-desktop/p14b-greeter.md`); then P14c or P20.
  The guest is left on greetd with Isle's greeter and a test password kept
  outside the repository.
- P22 planned 2026-11-02 in `p22-hdr.md`, for review; built after P21 as
  B23 has it. Evidence in `docs/research/rust-desktop/hdr-2026.md`, with
  the host's KMS probed: `Colorspace` and `HDR_OUTPUT_METADATA` on DP-4, no
  `max bpc`, 10-bit only as XB30/AB30, plane colour pipelines with PQ
  curves only. The plan: a spike first; the community Smithay port
  (connector state in the modeset, colour-management v3) as two fork PRs;
  HDR a per-screen switch with SDR Brightness (203); blend in FP16
  extended sRGB and encode PQ in a final pass; HDR10 full-screen scan-out
  untouched; night light in the pass on HDR screens; captures mapped to
  SDR; no colour pipeline. Phases 22.0–22.11.
- P22 reviewed 2026-11-02, every recommendation taken (the port's drift
  accepted while it stays isolated); built now, ahead of P14c, P20 and P21,
  at the user's word. 22.0 in part: `spikes/hdr-modeset` built; its `gl`
  mode passed (FP16 holds values outside 0–1, AB30/XB30/AB4H scan-out
  buffers render). 22.0 done the same day: the HDR10 modeset passed on
  the host (no hang, wakes in HDR); 203 cd/m² looks dimmer than the
  panel's SDR white; one black wake in the first run stays open. 22.1
  and 22.2 ported as alexparlett/smithay#6 (connector state) and #7 (the
  protocol), merged; the workspace pins `isle` at `1d78177e`. 22.3 built:
  capability, `hdr` and `sdr-white`, the 10-bit HDR relight, SDR on
  leaving the console and on exit. 22.4 built: the FP16 intermediate and
  the PQ pass, tested on the GPU and on a pretend HDR headless screen;
  `hdr true` in settings.kdl now gives a correct SDR desktop in HDR10
  (no Settings row yet). 22.5 built: colour management served, HDR10 and
  scRGB clients converted and tone-mapped, glass in half floats. 22.6 and
  22.7 built: HDR10 full-screen scan-out with a PQ pointer (host-proven
  in 22.10), night light in the pass and no scan-out while it warms.
  22.8 built: captures SDR through an SDR target, HDR windows tone-mapped
  into them. 22.9 built: the High Dynamic Range switch and SDR Brightness
  in Settings › Displays. Next: 22.10, the host run with the user.
- P20 split 2026-11-04 at the user's choice into P20a (windows), P20b
  (session), P20c (providers), P20d (calendars), P20e (system panes), P20f
  (the on-screen keyboard) and P20g (P15b's remaining cuts and the audit);
  Software Update moved to P14c. P20b first, at the user's word: planned in
  `p20b-session.md`, for review. Restore by app and desktop at each
  compositor start, a crash's included, after Login Items; the record frozen
  when the session's end starts; the dialog's checkbox; Isle's apps on
  "Close windows when quitting an application"; app crashes from
  `systemd-coredump`'s journal records, posted only when the app is gone;
  Isle's apps abort after a panic; General › Login Items in macOS 13's two
  groups. Phases 20b.0–20b.9; no gate (every surface is drawn in P1).
- P20a planned 2026-11-04 in `p20a-windows.md`, for review; the dropdown
  terminal declined by the user. Keep on top on every desktop, PiP by title
  or `xdg_toplevel_tag`, focus by direction, Isle's menus as toplevels
  marked by `isle_menu_v1` (winit has no `xdg_popup`) with a spike first on
  their speed, P15b's compositor cuts. Phases 20a.0–20a.9. P20b's plan is
  still for review.
- P20f planned 2026-11-05 in `p20f-keyboard.md`, for review: the keyboard
  as an engine device on the Mac profile, its latch Sticky Keys', suggestions
  from a shipped list, `text-input-v3` served for the password purpose only,
  the lock's and greeter's keyboards, a board (20f.1) for where Sticky Keys
  shows; showing it on a text field's focus not built. Phases
  20f.0–20f.10. P20a and P20b are still for review. 20f.1 and 20f.8 built
  ahead of it 2026-11-16, after a silent Shift ×5 locked Ctrl on the host:
  the shortcut opt-in with a notice (B145), the latches in the rest pill and
  over full screen (B146).
- P22 is done (2026-12-03): the user counted the host run as passed, its
  checklist past the three recorded tries unrecorded. B162–B167 recorded,
  B23 and B91 revised, ARCHITECTURE has How a frame reaches an HDR screen,
  `compositor.md`, `gaming.md` and `apps.md` follow, and `p22-hdr.md` ends
  with its outcome. Open: the 615 driver's black wake in HDR, seen once.
- P20b built and walked in the VM 2026-11-05 (20b.0–20b.8): the restore
  record frozen at the session's end; restore at each supervised start
  after one autostart read, windows taking their noted output and desktop
  as they map, behind, the front app focused, Stage Manager's stage kept
  for it; `ISLE_RESTART` from isle-session; the dialog's checkbox;
  `isle_app::reopens_windows()` with `ISLE_RESTORED`; Isle's apps abort on
  panic; crash notices from `systemd-coredump`'s journal records with
  Reopen and Report…; Login Items' engine, Settings › General › Login
  Items, Desktop's two rows, the tile's Open at login. Not walked: a second
  output (the VM has one). Next: 20b.9, the host run with the user, then
  the decisions, ARCHITECTURE's How a session comes back and the sheet's
  outcome.
- P20b is done (2026-12-03): the user counted the host run as passed, its
  checklist unrecorded. B168–B171 recorded, ARCHITECTURE has How a
  session comes back, `platform.md` and `compositor.md` follow, and
  `p20b-session.md` ends with its outcome.
- P20h, power, added 2026-11-11 and planned in `p20h-power.md` and
  approved; built at once at the user's word, ahead of 20b.9. Found first: a Claude
  session's keep-awake never reaches Isle, since Chromium sends
  app-suspension holds only to `org.gnome.SessionManager` or
  `org.freedesktop.PowerManagement` and Isle owns neither
  (`docs/research/rust-desktop/power-2026.md`). The plan: PowerManagement
  served; display holds and sleep holds (P11 choice 28 revised); sleep as
  idle's fourth step, a minute after display off, behind "Prevent
  automatic sleeping when the display is off" (on by default); Keep Awake
  in Control Centre with the island's glyph and "Keep the display on",
  and `isle awake`; "Apps that keep the display on", so a listed app's
  keep-awake keeps the session unlocked (the user asked for options); Energy's
  wake for network access, power button and holds list. A board at 20h.1.
  Phases 20h.0–20h.9.
- P20h built and walked in the VM 2026-11-11 (20h.0–20h.8; progress.md).
  Keep Awake's module, page and `isle-coffee` glyph were built from the
  code and shot, awaiting the user's word in place of a board. Next:
  20h.9, the host run with the user (a Claude session's keep-awake with
  and without Claude listed, Keep Awake, an idle sleep and its wake to the
  lock on NVIDIA, a magic packet, the power button), then the decisions
  from B144, ARCHITECTURE's How idle decides, and the sheet's outcome;
  then 20b.9.
- P20h is done (2026-12-03): the user counted the host run as passed, its
  checklist unrecorded. B172–B175 recorded (sleep timed by B151),
  ARCHITECTURE's How idle decides extended, the intent docs cite them, and
  `p20h-power.md` ends with its outcome.
- P14d, updates, split from P14c 2026-11-12 at the user's word and planned
  in `p14d-updates.md`, for review. Isle as a paru PKGBUILD repository
  (`isle-git` is not in the AUR, so paru never sees it today); the check
  on the compositor's worker; `paru -Syu` in a transient user unit with
  one polkit prompt; progress in `update.json`; Stop until pacman starts;
  restart owed from three reasons; every surface P1 draws, and Settings'
  page behind a board at 14d.1. Phases 14d.0–14d.8.
- P14d approved and built 2026-11-12 through 14d.7: `isle-updates`,
  `isle update`, `Updates1`, the module, glyph, menu line and badge,
  the notes, Settings' page (board passed), walked in the VM. No setup
  step after all: paru runs on a config of Isle's own with its PKGBUILD
  compiled in. Next: 14d.8, the host run with the user (its 470 updates,
  the kernel and NVIDIA among them, and Isle rebuilt from its branch,
  once pushed), then the decisions, ARCHITECTURE's How an update runs and
  the sheet's outcome.

- P14d revised 2026-11-15 at the user's word: no AUR. The run is `pkexec
  pacman -Syu`; with Isle's commit waiting, paru runs it in repository and
  PKGBUILD mode (`--mode=rp … isle-git`), which never looks at the AUR.
- P14e, Store, planned 2026-11-17 in `p14e-store.md` after its board
  (`p14e/store-1.html`) passed at the user's word: Software Update is the
  system (CachyOS and Isle), Store is apps from CachyOS, Flathub, the AUR
  and AppImages. Building from 14e.0.
- P14e 14e.0–14e.3 built and walked in the VM 2026-11-17: Software Update
  for the system, `isle-catalog`, Flathub and the AUR in the check, Store
  with Updates by catalogue and Installed.
- P14e 14e.4–14e.6 built and walked in the VM 2026-11-17: catalogue pages,
  search, Discover, Browse, app pages, and Get and Remove with their
  sheets. Walked by input: Krita got from CachyOS with its 12 packages and
  removed with them; Flatseal got from Flathub into the user's
  installation; pfetch got from the AUR with one password; search
  narrowed to the AUR. Fixed on the way: release notes in descriptions,
  the AUR's bot check without a User-Agent, paru resolving dependencies in
  the AUR alone, flatpak asking which installation. The guest has no
  multilib, so AUR packages needing lib32 cannot install there.
- P14e 14e.7 2026-11-17: Store's File and Go menus (⌘R, ⌘[, ⌘1–4); its
  pages tested headless from a fake catalogue; Get, Remove and app updates
  notify as Store; search finds installed apps the catalogue lacks;
  AppImages update through appimageupdatetool (on the path or its AppImage
  in ~/Applications) as `appimage:<path>` runs. Walked: Update Everything
  (Flatseal from Flathub without a password, then pfetch from the AUR with
  one), ⌘3, a removal refused naming network-manager-applet. Not walked:
  an AppImage update (its tool is downloaded in the guest, set aside in
  ~/held; running it waits on the user). Next: 14e.8 (the host, the
  acceptance bars).
- 2026-11-22: Isle's own update builds with its branch's PKGBUILD (the
  installed one's had left Store unbuilt on the host); a pacman lock left by
  an unfinished install is said, not waited on. Store kept beside CachyOS's
  Package Installer 2.0 (B147), with its review of AUR scripts before a
  build.
- 2026-11-23: the platform is Arch with CachyOS's repositories and tuning,
  CachyOS's own front ends removed (B148); Store is the only store.
- 2026-11-23: the system's updates moved into Store (B149): Updates leads
  with a System section (Arch's and CachyOS's repositories, one Update),
  Software Update keeps Isle and the restart. Walked in the VM: the
  `isle-store://updates` link opens Updates, the System Update ran 53
  packages and left Restart… and the AUR's update unblocked, Settings
  shows Isle and the restart, and no mention of Store.
- 2026-11-23: an AppImage is registered only as `*.AppImage` (a `.bak` beside
  Cairn showed it twice); Store's Updates lists an AppImage only when a
  newer build is found, and says when nothing has been checked yet.
- 2026-11-23: Store's CachyOS catalogue and badge are called System, as its
  Updates section is (B149).
- 2026-11-23: the AUR page lists every AUR package installed (tools too, not
  isle-git); an app page has Remove… beside Open and no Installed label; an
  AUR package's optional extras are badged System when a repository has them.
- 2026-11-23: the island shows a glyph while updates wait, and Control
  Centre's Updates opens Store's Updates (or Software Update for Isle) on
  a click, with no page (B150).
- 2026-11-23: Installed switches between Apps and Packages, the packages
  installed on purpose (`pacman -Qe`), save isle-git.
- 2026-11-23: Store refuses to remove the system's core (base and its
  dependencies, HoldPkg, the running kernel, boot loaders, isle-git), or a
  package whose removal would take one; its sidebar is glass, as Settings',
  and Back lines up with the page.
- 2026-11-23: an installed AppImage's page shows Open and Move to Trash, not
  Get (AppImages were taken for System packages).
- P14d and P14e are done (2026-12-03): the user counted both host runs as
  passed, their checklists unrecorded. B176–B178 (updates) and B179–B180
  (Store) recorded beside B147–B150; ARCHITECTURE has How an update runs
  and How Store reads its catalogues; `platform.md` and `apps.md` follow;
  both sheets end with their outcomes.
- 2026-11-29: P20a tightened with the user and building. Menus leave their
  window by route A (the shell draws the app's DBusMenu tree) or route B (a
  window per menu), 20a.1's spike deciding, A on a tie; the titlebar
  protocol goes to version 6; kept windows show over full-screen apps and
  in every desktop's spread; the menu bar is today's in-window menu and
  two frames at 144 Hz. 20a.0 done: the dropdown terminal retired from the
  intent docs, DESIGN, P1's sheets, the tokens and the shortcut tables.
  20a.1 done in the VM: route A chosen, about 18 ms press to menu at 75 Hz
  against 22 ms for a reused menu window, 34 ms for a new one and 38 ms for
  today's in-window menu (`docs/research/rust-desktop/p20a-menus.md`); the
  host run left to 20a.8. 2026-11-30: the menu model chosen with the
  user, as muda's (choices 26–30: the app's tree is its bar, standard items
  by `isle-role`, empty menus not drawn, About/Settings/Quit moved into the
  app menu for apps that mark no roles); Electron's empty menus fixed
  (`1985236f`). 20a.2 begun: `isle_menu_v1` (titlebar manager version 6)
  served, a window's menu read, placed, drawn and chosen from, tested
  headless. 20a.2 done: the `isle-` properties (role, badge, diamond,
  section) read and exported; the bar built from the app's tree with its
  roles, or with About/Settings/Quit moved into Isle's app menu for apps
  that mark none; roles in a window's menu; a window's menu redrawn when
  its tree changes. Isle's apps already mark their roles (from 20a.3).
  20a.3 done: Isle's context menus, pop-up buttons and pull-downs show
  through `isle_menu_v1` (`isle_ui::MenuHost`, `AnchoredMenu`, `isle-app`'s
  `menus.rs`), the in-window menus kept without it; a choice reaches the
  app before `closed`; a menu opened from the keyboard selects its first
  item. Tested headless; not yet seen in the VM. 20a.4 done: Keep on top
  puts a window in the kept layer on every desktop and Space of its
  screen, hidden on a screen whose Space is a full-screen game, listed in
  every desktop of Mission Control with no badge, let go by a move to one
  desktop; the `pin` shortcut (no chord by default) toggles it (choices
  31–33). Tested headless; not yet seen in the VM. 20a.5 done:
  picture-in-picture recognised by title or `xdg_toplevel_tag`, placed in
  its corner from its first frame without focus, kept in aspect within the
  floor and ceiling, snapped or thrown to a corner or dropped free with
  Cmd, over kept windows on every desktop, hidden under a full-screen
  game, out of the lists and restore, its corners by the quarter chords
  and its window menu, the `pip` domain (choices 34–36). Not built from
  P1's sheet: the corner target's fade and spring between corners and its
  radius (it is the zone preview as drawn today), the aspect change's
  morph and crossfade, and the keyboard focus ring (no window has one
  yet). Tested headless; not yet seen in the VM or with Chromium. 20a.6
  done: `focus-left`, `focus-right`, `focus-up` and `focus-down`, with no
  chord by default and listed in Keyboard Shortcuts, focus and raise the
  nearest window seen in a 45° cone, across screens, picture-in-picture
  included (choice 37). Tested headless. 20a.7 done: Quick Look goes full
  screen in place by ⌥⌘Y or its zoom; a self-growing dialog stays on its
  screen centred on its parent; a panel for an X11 window floats over it;
  Escape cancels a drag (⌘Tab already carried one). Tested headless
  (choices 38–39). 20a.8 done in the VM (the sheet's The walk, 20a.8): a
  Files context menu on screen 24.4 ms after the press against the
  in-window 38.3; PiP's first frame in its corner; nothing kept or PiP
  over a game. Fixed from the walk: a playing PiP could not be dragged,
  Chromium's "Picture-in-picture" title, a free PiP's resize, and the
  Window menu's missing chords. Stage Manager's strip outliving its
  desktop and parked windows moved off it (P16) are fixed. Open and not
  P20a's: a self-growing Files panel not redrawn at its new size (the
  Freya fork). The two-screen steps and the 144 Hz bar go to the host. Next: 20a.9, the host and close.
- P20a is done (2026-12-03): the user counted the host run as passed, its
  checklist unrecorded. B154–B159, ARCHITECTURE's How a context menu
  opens, and `p20a-windows.md` ends with its outcome. Open, not P20a's: a
  self-growing Files panel (the Freya fork) and a restarted Files' first
  panel taking the main window's place.
- 2026-12-03: every built packet is done. The user counted the host runs
  still owed by P12, P13, P14a, P14b, P15, P15b, P16, P17 and P19p as
  passed, their checklists unrecorded; P6's was waived on 2026-10-07. The
  roadmap marks each done and each sheet's outcome says so. Next: P20f's
  plan for review, then P20c, P20d, P20e, P20g, P14c and P21.
- 2026-12-06: `gaming.md` gains Instant replay and Game Mode rules 11–14
  (apps paused or lowered while a game is in front), both unbuilt and with
  their open points listed, from a read of NFUA OS
  (`docs/research/rust-desktop/nfua-os.md`). They wait for a packet.
- 2026-12-07: from a read of CachyOS's Package Installer, Store's AUR
  builds are of the commits it showed (B189): Get and updates review git
  checkouts, AUR dependencies included, and the run builds those commits
  with `paru -B` and the AUR unreachable. Tested headless; in the VM the
  CLI's run built `bash-pipes` with its AUR dependency `pipes.sh` from
  pinned commits, refused it with the dependency unpinned, and updated it
  from 1.3.0-8; the review ran against the real AUR. Store's sheets were
  not walked in a session.
- 2026-12-07, later: the rest of that read, and the gaps its issue tracker
  shows that Store shared. CachyOS's update notice is shown before a
  system update (B190); scripts are flagged at three levels with the AUR
  record (B191); `-git` packages are listed when their source moves on
  (B192, its #106); Get names what a conflict removes and runs with
  `+replace`, the AUR refusing such a package (B193, its #215); the AUR run
  installs from a PKGBUILD repository of copies, so a dependency comes in
  as one (B189 revised). In the VM: `pipes.sh` installed as a dependency of
  `bash-pipes` and an unpinned dependency stopped the run with the new
  words; Get's plan for `gvim` named `vim`, plain `pacman -S` failed and
  `+replace` swapped them. Tested headless otherwise; Store's sheets were
  not walked in a session, nor the notice against CachyOS's live server.
  Open: pacman's `--print` can fail where a conflicting package's
  dependency is updated alongside, so such a Get is refused with pacman's
  words; its issues #147 (an app installed under a package that replaces
  it reads as not installed), #231 (installed AUR apps without AppStream
  data), #205 (retry a failed run) and #124 (offer to enable a package's
  service) are not taken up.
- 2026-12-07, later still: Discover and Browse are the system's apps
  alone; Flathub and the AUR have pages of their own with their updates
  and what is installed, and search from those pages is narrowed to them
  (B194, after CachyOS's Package Installer). System's catalogue page went.
- 2026-12-07: System became every repository package (B195): 16,738
  offers on the host, 1,521 of them apps; Heroic and Sunshine come with
  Flathub's names, icons and categories, Brave, Vesktop and LocalSend from
  Isle's list. Checked against the host's databases by an ignored test
  (`system_catalogue_here`); Store's window was not opened on it.
- 2026-12-07: B196: Flathub's Verified mark, IgnorePkg's held-back
  updates (check's `held`, Updates' Held Back, the app page's fact), the
  AUR's results sorted with the exact name first and a Votes, Popularity
  or Last Updated choice, and Try Again on a failed or refused run. Scene
  and unit tests only; Store's window was not opened on them, and Try
  Again's banner is not in the scene harness.
- 2026-12-07: B197: installed packages' own metainfo (Faugus,
  ProtonPlus, LACT, Btrfs Assistant and ChatGPT described on the host),
  a package's background services with Start, "Installed through" a
  provider (`rust` through `rustup` on the host), Installed's package rows
  opening their entry, and the `.files` database checked by `gpgv`
  (fetched and verified into a fresh cache from the host). Starting a
  system service through polkit was not tried in a session, and Store's
  window was not opened on any of it.
- 2026-12-07: P12b (Game Mode holds apps back) planned for review in
  `p12b-game-mode-apps.md`, ahead of Instant replay at the user's word.
  Next: the user's review of P12b, then its build or P20f's review.
- 2026-12-07: P20i (tray icons from X11 programs) planned and built at the
  user's word (`p20i-xembed-tray.md`, B198, B61 revised), after a white
  tray window from Battle.net under Faugus: Wine's own tray, drawn because
  nothing owned the XEmbed selection. `isle-xembed` owns it and publishes
  each icon to `isle-tray`; the compositor draws neither its windows nor
  Wine's tray. Headless test and a VM walk with Wine's Task Manager pass.
  Revised the same day: the program's menu is drawn over Control Centre
  and closes with it (choice 11a), and a press pins a hover-opened
  Control Centre.
  P20i is done: the user's host run with Battle.net passed, and
  `ShowSystray` is out of the Battle.net prefix. Next is unchanged: P12b's
  review.
- 2026-12-08: P12b approved and under way. 12b.1's probes in the VM
  (Findings 7–11): nothing reached a frozen app in thirty-three minutes;
  Chromium and Electron move their main process into a scope of their
  own, so the hold acts on it too; a frozen stream stalls only itself; a
  frozen app's bus names hang `isle-tray` and `isle-media`, which get a
  limit per read. The board (12b.2, `p12b/board-1.html`) accepted as
  drawn: the gentler action is named Slow down. 12b.0's notes done
  (`gaming.md` Game Mode 11–14, `apps.md` Settings 17, P1's Settings
  structure). 12b.3, the hold: listed apps' scopes frozen or slowed
  down after a game has been in front for 3 s, guarded, recorded in
  `held.json` and replayed at start. 12b.4: a frozen app is sent nothing,
  the pointer included over a window of it left in view (Finding 12),
  and the tray and media reads skip it and give every other read 2 s.
  12b.5: Settings' While playing as the board draws it, its picker
  refusing games and launchers, and Game Mode's D-Bus state and
  `isle focus` saying what is held back. 12b.6: thaw before focus, a
  notification's action, Force Quit and the session's end; Mission
  Control and the lock hold nothing; a freeze checked in `cgroup.events`.
  The VM walk passed, and found two bugs, both fixed (Findings 13, 14):
  nothing was held in a real login session, and a frozen app kept
  `isle-session` from restarting a crashed compositor.
- P12b is done (2026-12-10): B199 and B200, ARCHITECTURE's How Focus
  decides, and the sheet's outcome with the host run's checklist. Host
  runs are now the user's own, run from a sheet's checklist; a packet
  closes without one. Next: P20f's plan for review, then P20c, P20d,
  P20e, P20g, P14c and P21.
- P20f reviewed and approved 2026-12-11 with four amendments: its settings
  in the `keyboard` section, the lock exempting its device from the drop
  of virtual keyboards' presses, wordfreq's English data as the word list,
  and completions (20f.5) cuttable if `text-input-v3` makes GTK or Qt
  fields wait. 20f.1 and 20f.8 were built ahead (B145, B146). Next: build
  from 20f.0 at the user's word.
- P20f built 2026-12-11, 20f.0–20f.9, and walked in the VM (the sheet's
  Findings): the device on the Mac profile with the engine's latch, the
  panel on `Layer::Keyboard` under the lock and over prompts, floating
  where it is dragged with its offset in the `keyboard` state domain
  (rebuilt from the board the same day: choices 10, 12, 13 and 16
  amended; Findings 11–12), accents hit-tested by the compositor, completions from
  `/usr/share/dict` until wordfreq's list ships, `text-input-v3` served
  while the keyboard is shown for the password purpose, the lock's and the
  greeter's keyboards. 17 headless tests in `tests/osk.rs`. Open: Qt's
  in-window focus moves (Finding 8) need a content-type hook in the Smithay
  fork; wordfreq's English list needs downloading and a PKGBUILD line.
  Next: those two, then the close (decisions, among them the reversal of
  P1's solid docked panel, ARCHITECTURE's How the on-screen keyboard
  types, the outcome); the host run is the user's.
- P20f is done (2026-12-11): the user counted the host run as passed, its
  checklist unrecorded. B201–B205 recorded, ARCHITECTURE has How the
  on-screen keyboard types, `shell.md` and `compositor.md` cite them, and
  the sheet ends with its outcome. Still open from it: wordfreq's ranked
  list (a download, its credit and a PKGBUILD line) and the fork's hook for
  Qt's in-window content type.
- P21 planned 2026-12-11 in `p21-cutover.md`, for review, ahead of P14c:
  the user pointed out the host has run the new Isle daily for some time,
  so nothing of v1 is in use and the cut-over waits on nothing. Choices:
  v1's tree and tools removed whole, `spikes/` and `fingerprint.sh` kept;
  `main` tagged `v1` and fast-forwarded (no commit of its own since the
  merge base); the v1 import (B27) dropped, P14c trimmed to theming, PAM
  and a second GPU; a branch per packet after cut-over; pushes, remote
  branch deletions and the host checklist at the user's word. Approved
  as planned the same day. Built 21.0–21.3 the same day (the sheet's
  Findings): `v1` tagged on `main`'s tip, v1's 323 files removed, the
  import domain gone with B27 revised, `CLAUDE.md`, README, ARCHITECTURE,
  DESIGN and the roadmap about the new Isle alone, P14c moved after
  cut-over; the VM signs in from the checkout. `isle-record` fails to build
  against the host's ffmpeg 9.1 headers, before and after P21. Next: 21.4
  at the user's word (`main` fast-forwarded, pushes, branch deletions,
  the host checklist).
- P21 is done (2026-12-11): `main` is the new Isle, pushed with the `v1`
  tag; work goes on a branch per packet off `main`. The host checklist is
  the user's; `origin/feature/rust-desktop` and the v1-era remote
  branches are left until the user says. Open, from before: `isle-record`
  against the host's ffmpeg 9.1 headers, wordfreq's ranked list, the
  fork's content-type hook (the first two since done). Next: P20c, P20d, P20e, P20g and the trimmed
  P14c, in the user's order.
- `isle-record` builds again (2026-12-11, `fix/isle-record-ffmpeg`):
  `ffmpeg-sys-next` 9.1.1 and `ffmpeg-next` 9.1.0 bind the host's ffmpeg
  9.1 headers, whose CUDA array types 9.0.0's bindgen could not resolve.
  The workspace builds whole, the package's frozen build passes and the
  four recording tests pass.
- wordfreq's English list ships (2026-12-11, `words/wordfreq-en`):
  `data/words/en.txt`, 50,000 words by rank, cut by `tools/words.py` from
  the wordfreq 3.1.1 wheel with `en-excluded.txt`'s swearing and slurs out
  at the user's word (B204 updated); its credit and CC BY-SA 4.0 in the
  package.
- P20f's last open item done (2026-12-11, `osk/content-type-hook`): the
  Smithay fork's `TextInputActivation::content_type_changed` runs when the
  active text input commits a content type with no new enable, as Qt's
  focus moving between its own fields does (alexparlett/smithay#9 into
  `isle`, pinned at its merge, `11f49a76`); the compositor reads it as it reads an
  enable. A headless test switches a field to a password that way; it
  times out without the hook. Nothing is open from P20f.
- P14c planned 2026-12-11 in `p14c-setup.md`, for review, as Theming and
  the rest of setup. Read on the host first: the GTK, kitty, btop, zathura
  and `qt6ct` files are v1's renders, frozen since P21 removed
  `theme/render.py`; the login keyring already unlocks through Isle's PAM
  services; fprintd finds no reader; no screen is on the iGPU. So:
  theming in a new `isle-theme` crate (choices 5–14), the Qt route through
  `xdgdesktopportal` with `Isle:GNOME` tested first, v1's renders taken
  over, a gcr-socket setup step, the bootstrap cuttable; autologin and
  fingerprint to P20e; the second GPU its own conditional entry. Approved
  as planned the same day. Next: the build, 14c.0–14c.8, on `p14c-setup`;
  14c.9's host run is the user's.
- P14c built 2026-12-11 on `p14c-setup` (14c.0–14c.6, 14c.8) and walked in
  the VM: `isle-theme` renders GTK 3 and 4, `kdeglobals`, kitty, btop,
  zathura, fontconfig, the cursor index and the flags files on every theme
  change; the session is `Isle:GNOME` with `xdgdesktopportal`; `isle
  setup` has the SSH agent step and drops the xremap record. Findings in
  the sheet; the one behaviour change to know is Chromium and Electron
  moving to the keyring. The bootstrap (14c.7) was cut by the user, its
  proof needing a fresh guest; it is the roadmap's conditional Bootstrap
  entry. Committed as `7b490021`. Then, at the user's word, 14c.6a: GTK
  4's and GTK 3's window controls drawn as Isle's traffic lights (B206),
  walked in the VM. Next: its commit, then 14c.9's host run, which is the
  user's. Next: the host run, the user's (`p20k-vpn.md` Outcome).
- 2026-12-11: P20c (Providers) planned for review in `p20c-providers.md`:
  the four kinds on `isle-providers` with v1's contract; the keyring and
  NetworkManager stay Isle's own rather than providers; the shipped five
  (Proton Pass, Proton VPN, Snapper, Timeshift, KDE Connect) one Rust
  binary, trusted and unsandboxed as Isle's package, the user's sandboxed
  as widgets are; Keychain's provider sources and Spotlight's `*`; VPN
  providers in Control Centre and Settings with a file import; the
  Passwords, Snapshots and Phone panes behind a board. Next: the user's
  review.
- P20j built and walked in the VM (2026-12-14, `p20j-appimage-install`):
  the Store is the app for AppImage files, B207; `isle setup` gains
  `store-appimages`. The walk found an update renaming the app's entry id
  and the file page staying after Move to Trash; both fixed. Next: the
  host run, the user's (`p20j-appimage-install.md` 20j.5). Rebased onto
  `main` and pushed ahead of it at the user's word, 2026-12-14.
- 2026-12-17: the providers plan of 2026-12-11 set aside at the user's
  word: a password manager, a VPN, a phone and snapshots should be built
  into Isle, not drawn as providers' cards, and providers stay for
  widgets. Four packets planned for review in its place: P20c Passwords
  and AutoFill (`p20c-passwords.md`), P20k VPN (`p20k-vpn.md`), P20l Phone
  (`p20l-phone.md`), P20m Snapshots (`p20m-snapshots.md`). Next: the
  user's review, P20c first.
- 2026-12-17: P20c approved, amended to an icon on the field with its
  count, toggling the list under it, the field placed through AT-SPI and
  the list under the caret where an app gives no extents. Next: its build
  on a branch of its own, 20c.0 and 20c.1's probes first; P20k, P20l and
  P20m wait for review.
- 2026-12-17: P20c's build begun on `p20c-passwords`. 20c.0 done:
  `platform.md` Providers narrowed to widgets with a Passwords and AutoFill
  section; `apps.md` Keychain and Settings 11, `shell.md` Spotlight 9 and
  ARCHITECTURE follow. Next: 20c.1's probes in the VM, then the host's
  `pass-cli` probes with the user signed in.
- 2026-12-17: 20c.1's VM probes done (the sheet's Findings,
  `spikes/autofill-probes/`). `text-input-v3` all session leaves typing
  unchanged and a committed fill reaches GTK, Qt and Electron fields; GTK
  4 loses dead keys under Isle either way. Electron gives no caret
  rectangle, and AT-SPI extents only with `--force-renderer-accessibility`,
  which costs up to 250 MB and 0.75 s key stalls on a large page. The
  user chose the click that focused an Electron field as its place
  (choice 9a amended); Tab-reached Electron fields are ⌘\'s. Next: 20c.2's
  board, and the host's `pass-cli` probes with the user signed in.
- 2026-12-17: 20c.2's board drawn (`p20c/board-1.html`, also a private
  Artifact, "Passwords and AutoFill"): the icon and its list in six
  states, where it goes (field, click, caret), ⌘\'s Spotlight and `*`,
  the refused character, Settings › General › Passwords in four source
  states, Keychain's Proton Pass locked, unlocking and its items. Nine
  recommendations. The user answered lgtm the same day; every
  recommendation stands. Next: 20c.3, the vault.
- 2026-12-17: P20c built, 20c.3–20c.8, walked in the VM and closed
  (the sheet's Findings 12–17 and Outcome). B208–B212 recorded, ⌘\ added
  to B30's escape set at the user's word (Wine's windows are games),
  ARCHITECTURE has How AutoFill fills. Open: `pass-cli` on the host is
  signed out, so Proton Pass's real JSON meets Isle at the host run. Next:
  the host run, the user's (the sheet's checklist).
- 2026-12-17: choice 9a's caret form built at the user's word on the
  fork's `cursor_rectangle_changed` (alexparlett/smithay#10), and the caret
  now also catches libadwaita's misplaced extents (the sheet's Finding 18,
  B210).
- 2026-12-19: board 2 (`p20c/board-2.html`, also a private Artifact,
  "AutoFill at the caret") passed with A: in the caret and click forms the
  icon sits on the field's line at the list's trailing end (Finding 19).
  Walked, it was still far from the field: libadwaita's extents are now
  placed at the caret and Electron's icon goes by the pointer (Finding 20).
  Board 3 (`p20c/board-3.html`, also a private Artifact, "AutoFill where
  the field is unknown") passed with A: where only the caret or the click
  is known, a prompt on the window offers to fill in place of the icon
  (Finding 21).
  Outside P20c: the input devices libinput finds on taking the seat were
  taken in only at the first input, so pointer settings and the keyboard
  list waited for it; they are now taken in at start.
  The host's `pass-cli` 2.3.3 read at last (Findings 22 to 24): `item
  list` has no user names or websites, so Proton Pass entries match apps
  only by the user's choice, and a user name fill from an email-only
  login fails. `item list --show-secrets` has them, with every secret
  (Finding 25). Board 4's A is built (B213, Finding 26):
  `isle-vault-list` reads that list and hands Isle titles, websites and
  user names only, and a user name fill falls back to `email`. The
  package gains `/usr/lib/isle/isle-vault-list`; the host run is the
  user's. Next: the host run, the user's (`p20k-vpn.md` Outcome).
- 2026-12-19: P20k approved as written, its build begun on
  `claude/p20k-vpn-598725`. Next: 20k.0, then 20k.1's probes (the host's
  `protonvpn` read only, with the user signed in).
- 2026-12-19: 20k.0 done: `platform.md` has a VPN section under Network
  and Bluetooth agents, `shell.md` Control Centre 5 and `apps.md`
  Settings 11 follow, the providers' parity rows narrowed.
- 2026-12-19: 20k.1's probes (the sheet's Findings 1–10). The host's
  Proton session has lapsed: `info` still names the account, `countries
  list` gets HTTP 401. `config list` has no Protocol. Proton's tunnel is a
  user-owned `wireguard` connection "ProtonVPN {server}" on `proton0`,
  its UUID in Proton's cache; the kill switch's connections are `dummy`.
  An imported WireGuard file connects at once and joins by itself. The
  host is on Wi-Fi now. Still to read on the host, with the user signed
  in and their yes: a connect, `status` connected, the tunnel's real
  D-Bus view, the kill switch holding. 20k.2's board drawn
  (`p20k/board-1.html`, also a private Artifact, "VPN"), waiting on the
  user's lgtm.
- 2026-12-19: 20k.3 built: `isle-network`'s `services` (Proton VPN through
  `protonvpn` on the worker, one call at a time; places, options, the
  server every minute while its tunnel is up, cities on demand), Proton's
  tunnel marked as the service's in NetworkManager's VPN list and the
  kill switch's hold read, a fake `protonvpn` driving the fake
  NetworkManager's tunnel. Headless test `isle-network/tests/proton.rs`.
  Next: 20k.4 after the board's gate.
- 2026-12-19: 20k.2's board passed (lgtm): every recommendation stands.
  Next: 20k.4.
- 2026-12-19: 20k.4 built: Control Centre's VPN page (Proton's head, Fastest,
  recent places, All Countries with search, NetworkManager's connections),
  the glyph's detail, the lapsed sign-in's notice, Settings › Network's VPN
  row and Spotlight's actions; headless tests and a VM check. An open
  panel's page no longer fades in anew when its height changes. Next: 20k.5.
- 2026-12-19: 20k.5 built: Settings › VPN's Proton card (Sign In… in a
  terminal, Sign Out… asked first), Proton's options as `config list` gives
  them, NetworkManager's connections without Proton's tunnel, and Add VPN
  Configuration's Import from File…: WireGuard read by Isle and added off,
  OpenVPN through `nmcli` and set off, a refusal said in a sheet. Headless
  tests and a VM walk. Next: 20k.6.
- 2026-12-19: 20k.6 built: on demand (`vpn.on-demand`, `vpn.on-demand-vpn`,
  `vpn.trusted-networks`) connects the chosen VPN on an untrusted Wi-Fi
  network and disconnects what it connected on a trusted one or a wire;
  Settings › VPN's On demand group and Trusted networks. Headless across
  network changes; the Settings side walked in the VM. Next: 20k.7.
- 2026-12-19: 20k.7: the bars hold headless against a slow fake CLI; the VM
  walk passed with real input over a real WireGuard tunnel (Fastest, a
  country, the kill switch, disconnect, a WireGuard connection from
  Settings, Spotlight). Spotlight crashed the compositor in AccessKit, an
  `isle-shell` fault older than P20k, left as a follow-up. Next: 20k.8.
- 2026-12-19: 20k.8: P20k closed. B214–B219, ARCHITECTURE's How a VPN
  connects, the sheet's outcome and the host run's checklist, which is the
  user's. Next: the host run, the user's (`p20k-vpn.md` Outcome).
- 2026-12-22: outside P20c, typing into Spotlight as it opened crashed the
  compositor in AccessKit while a screen reader bus was up: the shell sent
  the adapter only the first of the two tree diffs a surface makes as it
  replays the keys typed while it opened, and sent them outside the
  surface's panic boundary. Both diffs now reach the adapter, every
  adapter call is inside the boundary, and the repro no longer crashes in
  the VM.
- 2026-12-22: P20k after review, before its merge: the last used VPN is
  the one last up however it was connected, and VPN services are
  providers (B220), so nothing outside Proton's file names Proton. Next:
  the host run, the user's (`p20k-vpn.md` Outcome).
