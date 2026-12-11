# P14c · Theming and the rest of setup

Planned 2026-12-11. Reviewed by the user the same day: approved as
planned.

Apps Isle does not draw wear its colours, fonts, cursor and icons and follow
light and dark (`platform.md` Theming installed apps; P1's
`system/theming.md`, signed at gate 4), and `isle setup` finishes what a
package cannot do (`platform.md` Packaging and setup 3 and 6).

Today nothing renders a theme. The host's `gtk.css`, kitty's `isle.conf`,
btop's and zathura's themes and `qt6ct.conf` were written by v1's
`theme/render.py`, which P21 removed, so they hold v1's palette, frozen at
2026-09-10, with a `{{font_mono}` placeholder still literal in
`qt6ct.conf`. The Settings portal is Isle's already (`isle-portal`
`settings.rs`), so light and dark, the accent, contrast and reduced motion
reach portal-aware apps; the tokens the targets need (`view`, `titlebar`,
`sidebar`, the `-text` status forms, `match`, `term`, `series`) are in
`tokens.kdl` from gate 4. The session sets `QT_QPA_PLATFORMTHEME=gtk3`, so
Qt apps open GTK's own file chooser, not Isle's panels.

Read on the host 2026-12-11, against the brief: the login keyring unlocks
at sign-in already (Isle's `isle` and `isle-greetd` PAM services carry
`pam_gnome_keyring`); fprintd finds no reader; the user's groups need
nothing Isle uses (i2c and devices come through `uaccess`); every connected
screen is on the NVIDIA card. So the brief shrinks to theming, one setup
step and the bootstrap.

What P14c must get right: a file the user wrote is never touched; nothing
half-rendered is ever installed; a token or appearance change reaches every
target that can take it, live where the target allows.

## What it answers to

- Decisions: B10 (settings and tokens apply live), B13 (portal backends),
  B26 (where things run), B29 (delivery), B100 and B103 (the package,
  `isle setup` and its undo).
- Intent: `platform.md` Theming installed apps 1–5, Packaging and setup 3,
  4 and 6, Session start and greeter 6; `system/theming.md`; `session-2026.md` §6–§8.

## Choices this plan makes

### Scope

1. **In:** rendering every target of theming 1 from tokens and settings,
   live; Qt's file dialogs reaching Isle's panels; taking over v1's
   rendered files; `isle setup` enabling `gcr-ssh-agent.socket`; the
   bootstrap command (cuttable).
2. **Moved to P20e's Users & Groups,** which owns their rows (`apps.md`
   Settings 14): automatic login, as greetd's initial session written by an
   `isle setup` step that row calls, and fingerprint sign-in, which waits
   for a reader as the lock's did (P9).
3. **Answered, not built:** the keyring PAM lines (shipped in P14a and
   P14b's services; the host's login keyring unlocks); groups (none
   needed).
4. **Dropped from P14c:** a second GPU's connectors. No screen is on the
   iGPU; it returns as its own entry, like Trackpad, if one is.

### Rendering

5. **A crate, `isle-theme`,** pure: tokens, the appearance settings and a
   target's template in, a file's text out. The compositor's worker calls
   it, debounced, at start and on every change to tokens, appearance,
   accent, Increase Contrast, Reduce Motion or text size, as B10's other
   live settings are applied.
6. **Templates are data,** `data/templates/` installed to
   `/usr/share/isle/templates/` (theming 2). The renderer is Isle's own
   replacer (`session-2026.md` §8): `{{name}}` from the token map, dotted
   names for the other appearance (`{{dark.window}}`), filters for the
   forms targets need (`{{window|hex}}`, alpha composited over the surface
   it sits on for targets without alpha, `|rgb01` for the portal's sRGB).
   An unknown name, or any `{{` or `}}` left after rendering, fails the
   target and installs nothing. Rejected: minijinja, for v1's templates
   needed no condition or loop.
7. **Ownership** (theming 4). Isle writes a file only when it is missing,
   or begins with Isle's marker line, or begins with v1's
   (`Rendered from shell/theme/tokens.json by theme/render.py`), which it
   takes over. In a file the user owns (`kitty.conf`, `zathurarc`,
   `btop.conf`), Isle writes one marked block that includes or names its
   own file and nothing else. A user file in Isle's place is left, and
   Settings › Appearance says which target it skipped. Writes are atomic
   (temporary file and rename). `isle setup --undo` removes Isle's files
   and blocks, and restores what v1 rendered to nothing.

### Targets

8. **GTK 4 and libadwaita:** `~/.config/gtk-4.0/gtk.css` with libadwaita's
   variables for both appearances in `@media (prefers-color-scheme)`
   blocks, so light and dark switch live in running apps; an accent change
   reaches them on their next start (both GTKs read the user `gtk.css`
   once, `session-2026.md` §7). gsettings carries `color-scheme`, fonts,
   `text-scaling-factor`, icons, cursor, `enable-animations` and
   `high-contrast`.
9. **GTK 3:** two themes Isle owns, `~/.local/share/themes/Isle-dark` and
   `Isle-light`, each importing adw-gtk3's and defining Isle's colours;
   `gtk-theme` switches between them, which reloads them live. An accent
   change re-renders both and toggles the name through a second spelling
   to reload (`Isle-dark` ↔ `Isle-dark-2`), tested in the VM; if it does
   not reload, the accent takes the app's next start. `settings.ini` for
   both GTKs names the same theme, fonts, icons and cursor.
10. **Window controls:** gsettings `button-layout` becomes
    `close,minimize,maximize:` (`system/theming.md` Window controls), so
    libadwaita's, Firefox's and Chromium's own title bars put them on the
    left in macOS's order. Isle's own title bars are unaffected (B25).
11. **Qt:** the session sets `XDG_CURRENT_DESKTOP=Isle:GNOME` and
    `QT_QPA_PLATFORMTHEME=xdgdesktopportal` (`session-2026.md` §6): Qt 5
    and 6 take the GTK 3 theme as their base, so the palette still comes
    from tokens through GTK 3 (v1 D39), and file dialogs go to the portal,
    where Files' Open and Save panels answer. 14c.3 tests the list's side
    effects first (portal config found, autostart's `OnlyShowIn`,
    Chromium's password store, a live light/dark change); if `GNOME` in the
    list does harm, the pair is set only for processes the launcher sees
    linking `libQt5Gui` or `libQt6Gui`. Isle also writes `kdeglobals`'
    colours, accent, fonts and icons for KDE Frameworks apps (KDE
    Connect's). v1's `qt6ct.conf` is removed with the rest of v1's renders:
    nothing reads it once the platform theme is not `qt6ct`.
12. **Terminals and their programs** (`system/theming.md`): kitty's
    `isle.conf` with the `term` palette, reloaded by `SIGUSR1` to every
    kitty of the user's; btop's `isle.theme`; zathura's `isle`, both read
    on their next start. Increase Contrast picks the 7:1 palette.
13. **Fonts and cursor:** a fontconfig file of Isle's
    (`conf.d/50-isle.conf`: Inter for `sans-serif` and `system-ui`,
    JetBrains Mono for `monospace`, Noto Color Emoji after), and
    `~/.icons/default/index.theme` naming Bibata for X11 clients.
14. **Chromium and Electron flags files:** `chromium-flags.conf`,
    `electron-flags.conf` and one per installed Electron app that reads a
    `<name>-flags.conf`, with v1's lines (Wayland, `--qt-version=6`,
    native notifications), re-rendered when the set of desktop entries
    changes (theming 3). A file with the user's own ozone line is left.
    The host's existing four carry v1's wording, "added by Isle", and are
    taken over.

### Setup and bootstrap

15. **`isle setup` gains one step:** `gcr-ssh-agent.socket` enabled for the
    user (`platform.md` Packaging and setup 3). The xremap step goes with
    xremap; a setup record naming a step Isle no longer has is skipped by
    `--undo` with a line saying so. The Hyprland `portals.conf` step stays:
    it serves any machine with Hyprland installed.
16. **The bootstrap** (cuttable): `tools/bootstrap.sh`, fetched and run on a
    fresh CachyOS install. It installs paru if missing, builds and installs
    `isle-git` from this repository's PKGBUILD with paru, runs `isle setup`
    with one authorisation, and says to reboot. Tested on a freshly
    provisioned guest (`dev/provision-guest.sh`), not the working one.

### Proof

17. Headless: every shipped template renders from the shipped tokens in
    both appearances and both contrasts with nothing left unreplaced; an
    unknown name fails and installs nothing; each ownership rule (missing,
    Isle's, v1's, the user's, a block in a user file) and `--undo` round
    trip on a scratch home; the `term` palette's contrast rules checked
    by test, as `system/theming.md` states them.
18. The VM walk, in a session, light and dark switched and the accent
    changed while each is open: a GTK 4 app (Text Editor), a GTK 3 app
    (`gtk3-demo` and a zenity dialog), a Qt app opening a file through
    Files' panel, kitty, btop, zathura, Chromium's flags and title bar
    controls; the journal clean.

## The workspace

- `crates/isle-theme/` (new): the replacer, filters, targets and ownership.
- `data/templates/`: GTK 3 themes, GTK 4 `gtk.css`, `settings.ini`,
  `kdeglobals`, kitty, btop, zathura, fontconfig, the cursor index, the
  flags files.
- `isle-compositor`: the worker's render on change; the session
  environment (choice 11).
- `isle-cli` `setup.rs`: the gcr step, the xremap step removed.
- Settings › Appearance: the skipped-target line.
- `pkg/arch/PKGBUILD`: the templates.
- `tools/bootstrap.sh` (cuttable).

## Phases

### 14c.0 · The note and the record

`platform.md` Theming, Packaging and setup and Session start and greeter 6 updated for
choices 2–4, 11 and 15; `apps.md` Users & Groups takes autologin and
fingerprint; the roadmap; `state.md`, `progress.md`.

### 14c.1 · The renderer and ownership

`isle-theme`: the replacer and filters, the ownership rules, atomic writes,
the undo; their tests.

### 14c.2 · GTK

The GTK 4 `gtk.css`, the two GTK 3 themes, `settings.ini`, gsettings and
`button-layout`; the worker's render on change; the accent reload tried.

### 14c.3 · Qt

The environment's side effects tested in the VM; the route chosen and set;
`kdeglobals`; a Qt file dialog reaching Files' panel.

### 14c.4 · Terminals, fonts and cursor

kitty with its reload, btop, zathura, fontconfig, the cursor index.

### 14c.5 · Flags files

Chromium's, Electron's and per-app files, re-rendered on desktop-entry
changes.

### 14c.6 · Setup

The gcr step; the xremap step retired; v1's renders taken over and
`qt6ct.conf` removed; Appearance's skipped-target line.

### 14c.7 · The bootstrap (cuttable)

`tools/bootstrap.sh` on a fresh guest.

### 14c.8 · The walk

Choice 18.

### 14c.9 · The host and close

Package and install. With the user: their own apps in light and dark and
after an accent change; a Qt app's Open panel. Then the decisions from the
next free number, ARCHITECTURE's How installed apps are themed, this
sheet's outcome.

## Not in P14c

- Automatic login and fingerprint sign-in (choice 2, P20e).
- A second GPU's connectors (choice 4).
- Theming what cannot be themed (`system/theming.md`): Steam, games,
  Electron apps' own colours, JetBrains IDEs, shapes and blur outside
  Isle, Flatpak apps beyond the portal keys.

## Depends on, and feeds

- Depends on: the tokens (P1 gate 4), the Settings portal (P11), Files'
  panels (P15), `isle setup` and its record (P14a, P14b).
- Feeds: P20e's Users & Groups (autologin and fingerprint as `isle setup`
  steps), P20g's audit (inventory §9, §14 and §16 answered here).

## Done when

The host's GTK, Qt, kitty, btop and zathura colours come from Isle's tokens
and follow light and dark; a Qt app's Open goes to Files' panel; no file
the user wrote was changed; `isle setup --check` reports the gcr socket;
the walk passes.

## Risks

- **`GNOME` in `XDG_CURRENT_DESKTOP`** may send GTK, Electron or Chromium
  down GNOME-only paths. 14c.3 tests before anything ships, with the
  per-process fallback ready.
- **GTK 3's accent reload by name toggle** is untried; the fallback is the
  app's next start, said in Appearance's accent row.
- **Taking over v1's files** could meet one the user edited after v1
  wrote it. Only a file whose first line is v1's marker is taken; any
  other is the user's.
