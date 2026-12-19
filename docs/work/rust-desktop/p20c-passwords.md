# P20c · Passwords and AutoFill

Planned 2026-12-17. Reviewed by the user the same day: approved with one
amendment, choice 9 (an icon on the field toggling its list, as Proton
Pass's extension draws, in place of a bar) and 9a (where the field is).
Replaces the plan of 2026-12-11 for
providers (`p20c-providers.md`, removed): the user chose to make the
password manager, the VPN, the phone and snapshots features of Isle's own
rather than kinds of provider. VPN is P20k, the phone P20l, snapshots
P20m; providers stay for dashboard widgets.

The user's passwords should be at hand wherever a password is asked for,
as macOS's AutoFill and Passwords make them: in an Electron app's sign-in,
a GTK or Qt dialog, a game launcher under Wine, Spotlight and Keychain,
from the keyring and from Proton Pass alike.

Today Keychain reads the Secret Service, NetworkManager's Wi-Fi secrets
and `~/.ssh` (B185–B188), and nothing else does. Spotlight types `*` as
text. Proton Pass is reachable only through `pass-cli` in a terminal. The
compositor serves `text-input-v3` only while the on-screen keyboard
shows, through the Smithay fork's compositor-as-input-method switch
(P20f Finding 7), and reads each field's purpose then (B204). Isle's
keyboard device types into any window (B201).

Read on the host 2026-12-11 and 12-17: `pass-cli` 2.3.3 in `~/.local/bin`,
its session in `~/.local/share/proton-pass-cli`, answering JSON with
`--output json`; Electron 42 and 43, VS Code, Chromium and Vivaldi
installed; the session sets `ELECTRON_OZONE_PLATFORM_HINT=auto` and P14c
writes `--ozone-platform=wayland` into `code-flags.conf`; no Electron or
Chromium app is started with `--enable-wayland-ime`, so none speaks
`text-input-v3` today.

What P20c must get right: a secret is fetched for one fill or copy, never
cached, logged, kept in clipboard history or drawn beside an app; a fill
goes only into the field the user chose it for; nothing about AutoFill
slows typing in a field or takes focus from it.

## What it answers to

- Decisions: B9, B12, B71 (agents keep no secrets), B78 (clipboard
  history), B185–B188 (Keychain's fetch, gate, copy and sources), B201,
  B202 and B204 (the keyboard device, focus kept, a field's purpose); v1
  D20, D42.
- Intent: `apps.md` Keychain 2, 9, 10 and Settings 11; `shell.md`
  Spotlight 2, 3, 9, 12; `platform.md` Providers (narrowed here).
- P1: `p1/structure/keychain.md` (Sources, Locked and absent sources,
  Spotlight's `*` scope), `spotlight.md` (Passwords), `settings.md`
  (General's Passwords).
- Evidence: `docs/research/rust-desktop/passkeys.md` (passkeys later on
  the same vault).

## Choices this plan makes

### Scope

1. **In:** one vault with two sources, the keyring and Proton Pass;
   AutoFill under a field; AutoFill by a shortcut, typed into any window;
   Proton Pass in Keychain; Spotlight's `*`; Settings › General ›
   Passwords.
2. **Out:** browsers, where Proton Pass's own extension fills and a
   second icon would fight it; saving a new login from a form (Isle cannot
   read what was typed into a field, and should not); passkeys
   (`passkeys.md`, a later packet on this vault); other password managers
   (each source is code, added when one is used).
3. **Providers narrow to widgets.** `platform.md` Providers loses its
   `vaults`, `vpns`, `snapshots` and `phones` kinds; v1's seven scripts
   are not ported. The keyring and Proton Pass are sources in Isle's own
   code.

### The vault

4. **`isle-vault`** holds the sources behind one trait: list (titles,
   websites, the user name where the source keeps it unencrypted, kind,
   whether a one-time code exists), fetch one field, state (ready, locked,
   signed out, absent) and actions (Unlock, Sign In, Sign Out, Lock).
   The keyring source is `isle-secrets` (B185, B188). Keychain uses it in
   its process, the compositor on its worker; each fetch follows B185:
   one field, held zeroed, dropped when the fill ends, never printed.
5. **Proton Pass through `pass-cli`,** JSON where it answers JSON:
   `info` for the state, `vault list` and `item list` for the items,
   `item view --field` for one field, `session unlock` with the lock code
   on stdin, `login` in the user's terminal, `logout`. The CLI's last
   `Error` line is its error. *Amended 2026-12-17 after Finding 11:* the
   session sets `PROTON_PASS_LINUX_KEYRING=dbus`, so `pass-cli` keeps its
   key in the login keyring and stays signed in across a reboot; with the
   keyring locked, Proton Pass is locked.
6. **The list is kept in memory, never on disk:** titles, websites and
   user names, read at start, after Unlock or Sign In, when Keychain or
   `*` opens, and every ten minutes while ready. Secrets are not part of
   it.
7. **The gate is Keychain's** (B186): the first fill or copy after it
   lapsed asks for the user's password through Isle's polkit action, with
   the compositor as the subject; the grant ends after five minutes with
   no input, at the lock, or when the compositor ends.

### AutoFill under a field

8. **`text-input-v3` is served all session,** not only while the
   on-screen keyboard shows, so every field that speaks it says what it is.
   Isle adds `--enable-wayland-ime --wayland-text-input-version=3` to the
   `<name>-flags.conf` files P14c writes for every launcher that reads
   one, so Electron apps speak it. 20c.1 measures, for GTK, Qt, Chromium and Electron fields, that
   typing, compose and dead keys are unchanged with it on, and which
   purpose each reports; a toolkit that misbehaves keeps it off.
9. **An icon on the field, its list open under it,** as Proton Pass's
   extension draws in a browser. When a password or email field takes
   focus in an app that is not a browser (`autofill.skip`: Chromium,
   Firefox, Vivaldi and Brave by default), Isle draws the AutoFill icon
   inside the field's trailing edge, with the count of entries that match
   the app, and opens the list under the field: "Fill with…", each entry's
   icon, title and user name, and a ⋯ menu with "Passwords…" and "Don't
   Offer in {app}". A click on the icon closes the list and opens it
   again; a choice, Escape or a typed key closes it and leaves the icon;
   focus leaving the field removes both. With no match the icon has no
   count and the list starts closed, holding "No passwords for {app}" and
   "Passwords…". Neither the icon nor the list ever takes focus or
   counts as a click outside (B202).
9a. **Where the field is.** `text-input-v3` gives only the caret's
   rectangle, not the field's. The field's bounds come from accessibility
   (AT-SPI's extents of the focused text object, relative to its window,
   which the compositor places): the icon sits inside the field's
   trailing edge, centred on its height, and the list hangs from the
   field's bottom edge. Where an app gives no extents, the field's edges
   are unknown, so the list hangs under the caret with the icon at its top
   trailing corner, toggling it the same way. 20c.1 measures which
   toolkits give extents and what turning accessibility on costs.
   *Amended 2026-12-17 after 20c.1 (Findings 7–9):* Electron and
   Chromium give neither extents nor a caret, and accessibility is not
   turned on for them. In an Electron app the list hangs under the point
   where the click that focused the field landed, the icon at its top
   trailing corner, toggling it the same way. A field reached with no
   click, by Tab, shows no icon; ⌘\ fills it.
10. **A fill is committed through `text-input-v3`,** never the clipboard:
    a password field takes the password, an email field the user name. A
    password field focused in the same window within half a minute of an
    email field's fill offers the same entry first.
11. **An entry matches an app** when one of its websites' registrable
    domain is the app's: from Isle's table of apps and their sites
    (Discord, Slack, Signal, Steam, Battle.net, VS Code's GitHub sign-in,
    Proton Mail), or from the user's choice. An entry chosen for an app
    from "Passwords…" is remembered for it (`autofill` state domain, ids
    only), shown in Keychain as "Used for {app}" and removable there.

### AutoFill by shortcut

12. **⌘\ fills the front window,** whatever it is: it opens Spotlight's
    `*` scope with the front app's matches first. Return types the user
    name, Tab and the password into the window that was in front, after
    Spotlight has closed and given focus back; ⌥Return types the password
    alone. ⌘\ is unbound today; it joins the shortcut table as `autofill`.
13. **Typing is Isle's keyboard device** (B201), with the layout's keys,
    so a Wine or X11 window takes it as typed. A character the layout has
    no key for is refused with "This password has a character your
    keyboard layout cannot type", and nothing is typed.

### Keychain and Spotlight

14. **Proton Pass is a Keychain source** as P1 drew it: its items under
    its name, grouped by vault, its logins in Logins, read only, its state
    and actions in the content when locked or signed out, Unlock's lock
    code as a sheet, Sign In in a terminal. Rejected for now: creating or
    editing Proton Pass items.
15. **Spotlight's `*`** lists the keyring's logins and Wi-Fi and Proton
    Pass's items by title and source; keyring rows first, Proton Pass's
    added below without moving the selection. Return copies the password,
    Shift+Return the user name, Ctrl+Return the one-time code, each
    fetched for the key press and gated (choice 7). A copy follows B187:
    marked, withheld from history, cleared after Keychain's "Clear copied
    passwords after". A locked source is one row opening Keychain on it.
    Never in the general search.

### Settings

16. **Settings › General › Passwords:** AutoFill Passwords (on by
    default, `autofill.enabled`), the shortcut, "Don't offer in" (the skip
    list), then Sources: the keyring's collections and Proton Pass, each
    with its state sentence and its actions; "Open Keychain". Proton Pass
    absent says "Install Proton Pass's command-line tool to use it here."

### Proof

17. **Headless tests.** `isle-vault`: the keyring source against
    `isle-fakes`' Secret Service; Proton Pass against a fake `pass-cli`
    on `PATH` answering as the host's does, signed in, locked and signed
    out; the in-memory list and its refresh. `isle-compositor`: the icon and
    its open list on a test client's password and email fields, placed
    from the field's extents and from the caret without them, none in a
    skipped app, the icon toggling the list, the count, the committed
    text, focus and the field unchanged, Escape and a typed key closing the
    list, the email-then-password offer; ⌘\ typing into a test
    client and an X11 window; the refused character; the gate asked once;
    Spotlight's `*` copies and the history without them. A canary test,
    as B185's, searches the logs and the home for a fake secret.
18. **Bars.** The icon and its list on the frame after a password field takes focus
    when the list is in memory. A keyring fill within half a second of the
    choice. No key typed into a field with `text-input-v3` on waits on
    Isle.
19. **The VM walk** with real input: a GTK and a Qt password dialog, an
    Electron app's sign-in (the icon toggled, a fill), Chromium with no
    icon; ⌘\ into a Wine or X11
    window; Spotlight's `*` with a keyring login and a fake Proton Pass
    item; Keychain on the Proton Pass source locked and unlocked; the
    clipboard history checked after each copy.

## The workspace

- `isle-vault` (new): the source trait, the keyring source, Proton Pass,
  the list, the app table.
- `isle-compositor`: `autofill.rs` (the icon and its list, the field's
  extents through `atspi`, matching, commit, ⌘\ and typing), `osk.rs` (`text-input-v3` all session), `spotlight.rs` (`*`).
- `isle-shell`: the icon and its list; Spotlight's `*` rows.
- `isle-search`: the Passwords scope.
- `isle-keychain`: the Proton Pass source, "Used for".
- `isle-theme`: the IME flags in the flags files.
- `isle-system-settings`: `pane/passwords.rs`.
- `isle-settings`: `autofill.enabled`, `autofill.skip`, the shortcut.
- `isle-state`: the `autofill` domain.
- `isle-fakes`: a fake `pass-cli`.

## Phases

### 20c.0 · The note and the record

`platform.md` Providers narrowed to widgets and a Passwords and AutoFill
section; `apps.md` Keychain and Settings 11; `shell.md` Spotlight;
`state.md`, `progress.md`.

### 20c.1 · The probes

In the VM: `text-input-v3` on all session with GTK, Qt, Chromium and
Electron fields (typing, compose, dead keys, the purposes reported, the
cursor rectangle), Electron with and without the IME flags; AT-SPI's
extents for the focused field in each, and what Electron and Chromium cost
in memory and input latency with accessibility on. On the host,
with the user signed in to `pass-cli`: `item list`'s JSON fields (titles,
websites, user names) and timings for every vault. Findings in this sheet;
choices revised by them go back to the user.

### 20c.2 · The board

The icon on a field with its count and its list open and closed, the
fallback under the caret, ⌘\'s Spotlight, Settings › General › Passwords and
Keychain's Proton Pass source locked, drawn from the tokens for the user's
choice.

### 20c.3 · The vault

`isle-vault`, both sources, the list, the gate in the compositor. Tests.

### 20c.4 · Keychain and Spotlight

The Proton Pass source; `*`. Tests.

### 20c.5 · The icon and its list

`text-input-v3` all session, the flags, the field's extents, the icon and
its list, matching, the commit, the remembered choice. Tests.

### 20c.6 · The shortcut

⌘\, typing through the device, the refused character. Tests.

### 20c.7 · Settings

The pane. Tests.

### 20c.8 · The bars and the walk

Choice 18's bars; choice 19's walk in the VM, the journal read after each
step.

### 20c.9 · Close

The decisions from the next free number, ARCHITECTURE's How AutoFill
fills, this sheet's outcome and the host run's checklist, which is the
user's: an Electron app signed in from the icon's list; Battle.net's sign-in by
⌘\; a Proton Pass password copied from `*`.

## Not in P20c

Browsers. Saving logins from forms. Passkeys. Creating or editing Proton
Pass items. Other password managers.

## Depends on, and feeds

- Needs P10 (Spotlight's scopes), P14c (the flags files), P19c
  (Keychain, `isle-secrets`, the gate), P20f (`text-input-v3`, the
  keyboard device).
- Feeds passkeys and P20g (the audit).

## Done when

- `cargo test` passes headless for choice 17.
- Choice 18's bars hold.
- Choice 19's walk passes in the VM.
- The host run passes; the user runs it.

## Risks

- `text-input-v3` on all session may change typing in some toolkit
  (Chromium's IME path has had compose and dead-key bugs); 20c.1 decides
  per toolkit, and the icon is simply absent where it stays off.
- Chromium and Electron may report a password field's purpose as normal;
  then only ⌘\ fills them.
- `pass-cli`'s output changes with its releases; its JSON is read
  leniently and its error line passed through.
- Electron and Chromium build their accessibility tree only while an
  assistive technology seems present, at a cost in memory and latency;
  if 20c.1 finds it too high, their fields take the fallback under the
  caret.
- A website table goes stale; the remembered choice covers what it misses.

## Findings

20c.1's probes ran on 2026-12-17 in the VM: GTK 3.24.52, GTK 4.24.1,
Qt 6.12.0, Electron 44 and Chromium 158. A probe build served
`text-input-v3` all session and logged each field's purpose
(`spikes/autofill-probes/`). The host's `pass-cli` probes wait on the user
signing in.

1. **Typing is unchanged with `text-input-v3` on all session.** Letters, a
   dead acute and a compose sequence (Right Ctrl, o, c) typed the same with
   it on and off in GTK 3, Qt 6, Electron 44 with and without the IME flags,
   and Chromium 158.
2. **GTK 4 loses dead keys and compose under Isle, with it on or off.** Its
   default Wayland input method module drops them; with
   `GTK_IM_MODULE=simple` both work. P20c neither causes nor fixes it, and
   the simple module would also end GTK 4's `text-input-v3`.
3. **What each field reports:**

   | | email field | password field | cursor rectangle |
   |---|---|---|---|
   | GTK 3 | Email | Password, hidden and sensitive | on each change, surface-local |
   | GTK 4 | Email | Password, hidden and sensitive | on each change |
   | Qt 6 | Email only when the app sets it | Normal, hidden and sensitive | on each change |
   | Electron 44 | Email (`type=email`) | Password, hidden and sensitive | never |
   | Chromium 158 | Email | Password, hidden and sensitive | once, when a field is clicked |

   A password field is known by its purpose or by the hidden and sensitive
   hints (Qt). An email field is known only where the app declares it: Qt
   apps seldom do, and a sign-in's "Email or phone" field is often
   `type=text`, which reports Normal.
4. **Electron 44 and Chromium 158 speak `text-input-v3` without the IME
   flags;** with them nothing measured changed. The host's Electron 42 and
   43 were not probed, so choice 8 still writes the flags.
5. **GTK and Electron resend the content type after each key and each
   commit.** A resend in the field already in focus is not a new field; the
   list must not reopen on it.
6. **A committed string reaches every field.** `commit_string` from the
   compositor as input method went into the email and password fields of
   GTK 3, GTK 4, Qt 6 and Electron, accents and symbols included.
7. **AT-SPI extents.** GTK 3, GTK 4 and Qt 6 give the focused field's
   extents relative to the surface, agreeing with their cursor rectangles,
   with nothing turned on. Electron and Chromium give none until started
   with `--force-renderer-accessibility`, then correct window extents.
   `ACCESSIBILITY_ENABLED=1`, `org.a11y.Status`'s `IsEnabled`, GNOME's
   `toolkit-accessibility` and walking the app's tree do not turn it on.
8. **What accessibility costs Electron:**

   | page | PSS off → on | keydown to frame, p95 off → on |
   |---|---|---|
   | 8000 rows | 463–481 MB → 728–732 MB | 13–14 ms → 150–750 ms (max 1.2 s) |
   | 800 rows | 367 MB → 399 MB | 14 ms → 13 ms |

   The median stays at 8–10 ms; the stalls come in bursts. Results were the
   same with no AT-SPI client listening.
9. **Choice 9a has no place for an Electron field.** Without the flag
   Electron gives neither extents nor a caret, and the flag costs
   finding 8. The user chose the click that focused the field as its
   place (choice 9a amended); a field reached by Tab is filled by ⌘\.
10. **The board** (`p20c/board-1.html`) passed its gate on 2026-12-17
    with every recommendation: a key on a soft plate with an accent count,
    a solid list as wide as the field, Just used first on the password,
    the no-match list closed, the click and caret forms, ⌘\'s fill footer
    and `*`'s copy footer, the refusal as a banner, the pane and Keychain
    as drawn.
11. **`pass-cli` forgets its key at each reboot by default.** It keeps the
    key to its local session in the kernel keyring
    (`PROTON_PASS_LINUX_KEYRING=kernel`), which a reboot clears; the next
    command then finds the session's data without its key and logs out
    ("Local encryption key not found but local data exists. Forcing
    logout"). The host's session from before the 2026-12-15 boot went
    that way when `info` was first run on 12-17. With
    `PROTON_PASS_LINUX_KEYRING=dbus` the key is kept in the Secret
    Service and survives a reboot; with the Secret Service locked the
    command fails rather than falling back. The variable must be the same
    for `login` and every later command, so it belongs in the session's
    environment, not only in Isle's own calls.
    The user chose `dbus` for the session (choice 5 amended).
12. **Choice 18's bars hold** (`tests/autofill.rs`'s `bars`, run by hand):
    the icon and its list drawn 2.4 ms after a password field takes focus,
    a keyring fill committed 23.6 ms after the choice, and a key's p95 in
    a field 0.3 ms with AutoFill on against 0.4 ms with it off.
13. **The walk found focus leaving the field with the list still open.**
    The list and icon now close when keyboard focus moves to another
    surface, and the test client disables its text input on leave.
14. **The gate's prompt takes focus from the field.** A fill whose fetch
    answered before the field had focus again was dropped, and the field
    came back with no icon. The closed field is kept and gets its place
    back, and a fill waits up to three seconds for its field (B210).
15. **libadwaita's dialogs report extents without their own offset.** In
    zenity 4 the icon sat on the field above. Extents that miss the click
    that focused their field are not trusted again from that process, and
    the click's form is kept inside a small dialog's window (B210).
16. **Wine's windows are games,** so over them ⌘\ went to the window
    (B30). At the user's word ⌘\ joins the escape set (B211).
17. **A locked `pass-cli` lists nothing.** The board's "Its items stay
    listed by title" was wrong for Proton Pass; Keychain and Settings say
    to unlock it instead.
18. **The caret form, after the close.** At the user's word the Smithay
    fork gained `TextInputActivation::cursor_rectangle_changed`
    (alexparlett/smithay#10). In zenity 4 with accessibility off, a
    password field reached by Tab hangs its list from the caret, just
    under the field. With accessibility on, libadwaita's extents again put
    the icon on the field above when no click caught them; the caret now
    does, and they are distrusted as Finding 15's are (B210). Qt's extents
    hold its caret and keep their form while typing.
19. **On the list's corner, the icon floated.** Gate 1 drew the caret and
    click forms open, under a field as wide as the list; in zenity's small
    dialog with the list closed, the icon sat past the field and below it.
    Board 2 (`p20c/board-2.html`) passed on 2026-12-19 with A: the icon on
    the field's line at the list's trailing end (B210). The walk also
    found the list's header and rows laid out without flex content, which
    pushed ⋯ and the source past the list's edge.
20. **A, walked, was still far from the field.** In zenity the icon sat
    past the field's end; in Electron, beyond the field at the list's end.
    zenity's extents are the field's true size, offset by (46, 54) in its
    surface, so they are now placed at the caret, nine points in from the
    field's edge as GTK draws it, and the icon sits inside the field (B210).
    Electron reports only the click, and zenity with accessibility off
    only the caret: there the icon is now just past the pointer or the
    caret inside the field and leaves when typing starts, even as GTK
    resends the caret after each key. The plate is opaque, since the soft
    one vanished on a white field.
21. **A caret or a click is not the field.** The icon by the pointer or
    the caret still lined up with nothing, so board 3
    (`p20c/board-3.html`, also a private Artifact, "AutoFill where the
    field is unknown") passed with A: there a prompt on the window offers
    to fill instead. Walked, it covered a self-drawn dialog's heading, so
    it hangs above a window without Isle's title bar; it and its list
    share a width and a leading edge; a fill takes it away. ⌘\ pressed
    over it was first taken as typing, which closed it before the
    shortcut: a key with ⌘, Ctrl or Option held is no longer typing.
22. **`item list` carries no user names or websites.** Read on the host
    2026-12-19, `pass-cli` 2.3.3 (2.8.2 offered, not installed), signed in
    from a shell without `PROTON_PASS_LINUX_KEYRING`, so on the kernel
    keyring; the login first forced a logout, as in Finding 11, and Isle's
    own `dbus` will force another unless the user signs in again from an
    Isle session. `vault list` gives `vaults[]` of `name`, `share_id`,
    `vault_id`; `item list` gives `items[]` of `id`, `share_id`,
    `vault_id`, `title`, `item_type`, `state`, `flags`, and its create,
    modify and last-use times, and `folders[]`: no user name, website or
    TOTP. So Isle's Proton Pass entries carry titles only and match an app
    only by the user's choice (choice 6's list assumed otherwise). They
    are in `item view --output json`, under `item.content.content.Login`:
    `email`, `username`, `urls`, `autofill_urls`, `totp_uri`, `passkeys`
    and the `password`.
23. **The host's timings.** `info` 1.0 s, `vault list` 0.3 s; Isle's list
    call (`--filter-type login --filter-state active`) 3.4 s on the vault
    of several hundred logins and 1.5 s on each small one; `item view
    --field password` 0.5 to 0.9 s, `item view --output json` 1.4 s. An
    `item view` per login would take minutes, so it cannot feed the list.
24. **`--field username` fails on a login with only an email.** It exits
    1 where `--field email` answers; `url`, `website` fail too, `urls`
    answers. Isle fetches a user name with `--field username`, so a user
    name fill from such a login fails.
25. **`item list --show-secrets` carries them, with every secret.** Read
    with the user's leave: one call per vault, 3.9 s on the large vault
    against 3.4 s without, gives each login's `content.content.Login` as
    `item view` does: `urls` on most, `email` on most, `username` on few,
    `totp_uri`, `autofill_urls`, and also the `password`, notes, hidden
    extra fields and passkeys. Isle's `parse_items` already reads that
    shape (an empty `username` falls through to `email`), so the flag
    alone would fill the list; the cost is every secret passing through
    the compositor's memory as plain JSON at each list.
26. **`isle-vault-list` reads it for them (B213, board 4's A).** The list
    comes from a helper that runs `--show-secrets` and answers only
    titles, websites, user names and whether there is a TOTP; a user
    name fill from an email-only login asks for `email`. The fake
    `pass-cli` now answers as 2.3.3 does (no login content without the
    flag, an email as `email`), and `tests/proton.rs` checks the
    helper's answer holds no password. Keychain's tests run the built
    helper: `cargo build -p isle-vault --bins` first. Walked in the VM:
    the Proton Pass Discord login matched the Discord app by its website
    with no "Use for", and Keychain showed its user name and website; no
    panic, no helper left running.

## Outcome

Built and walked in the VM on 2026-12-17 in phases 20c.0–20c.8; closed
the same day. B208–B212 record the decisions, B30's escape set gains ⌘\,
and ARCHITECTURE has How AutoFill fills. Choice 17's tests pass headless
(`isle-vault`'s `tests/proton.rs`, `isle-compositor`'s `tests/autofill.rs`
and `tests/passwords.rs`, Keychain's and Settings' own); choice 18's bars
hold (Finding 12). Choice 19's walk passed, the journal read after each
step with no panic:

- Electron (a `discord` app): the icon with its count at the click, the
  list toggled by it, a fill of the password through the gate's prompt
  and of the email without one.
- Chromium: no icon.
- GTK (zenity 4): the icon by the field, "No passwords for Zenity", and
  ⌘\'s Return typing the user name, Tab and the password.
- Qt (pinentry-qt): the icon at the field's trailing edge from its
  extents, and ⌘\'s ⌥Return typing the password alone.
- X11 (xterm) and Wine (Notepad, a game): ⌘\ typing as chosen.
- Keychain on Proton Pass (the fake `pass-cli`): locked, a wrong code
  refused, unlocked with its vault headings, read only.
- Spotlight's `*`: a keyring and a Proton Pass password copied; the
  clipboard history held neither.

Differences from the plan:

- **The caret form came after the close** (Finding 18), on a fork hook
  the user approved then.
- **⌘\ acts over games** (Finding 16).

Open at the close: `pass-cli`'s plain list lacks the user names and
websites the list reads, and only `--show-secrets` has them (Findings 22
to 25, read after the close; read through a helper since, Finding 26);
GTK 4's dead keys
and compose under Isle (Finding 2) are not P20c's.

### The host run

The user's, on the installed package, with `pass-cli` signed in under
`PROTON_PASS_LINUX_KEYRING=dbus`:

- [ ] An Electron app (Discord or VS Code's GitHub sign-in) signed in from
      the icon's list.
- [ ] Battle.net's sign-in filled by ⌘\.
- [ ] A Proton Pass password copied from `*` and pasted; the clipboard
      history without it.
- [ ] Keychain's Proton Pass lists the vaults and items Proton Pass shows,
      with their user names and websites.
