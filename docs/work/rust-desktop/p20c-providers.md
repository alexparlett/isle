# P20c · Providers

Planned 2026-12-11, for review.

A password manager, a VPN client, a snapshot tool or a phone bridge plugs
in as a folder, and Isle shows its state and actions without knowing the
tool (`platform.md` Providers). v1 shipped seven such providers as Python
scripts; Isle has none of them yet.

Today `isle-providers` runs dashboard widgets only: `widget.json`, one
template answer per run, sandboxed in bubblewrap with the grants of B125
and B126. There is no `provider.json`, no `status`, `list`, `field` or
`action`, no `/usr/share/isle/providers`, and nothing watches the folders.
Spotlight types `*` as text (a test says "the vault waits for the
providers"). Keychain's sources are the Secret Service's collections only.
Control Centre's VPN module and Settings' VPN pane list NetworkManager's
connections; the catalogue's Phone module is always "No phone provider is
set up." Settings has no Passwords, Snapshots or Phone pane, and Privacy &
Security › Providers names every provider "Widget".

Read on the host 2026-12-11: `pass-cli` 2.3.3 in `~/.local/bin` (its
session in `~/.local/share/proton-pass-cli`); Proton's `protonvpn` CLI
1.1.2 (`proton-vpn-cli`, Python); NetworkManager with the OpenVPN plugin
and `wireguard-tools`; Snapper 0.13.2 with a `root` config the user may
already read (`snapper list` answers as the user), `snap-pac` and Btrfs
Assistant; `kdeconnectd` running with no device paired; no Timeshift.
v1's seven scripts are 580 lines and call these same CLIs.

What P20c must get right: no secret is ever cached, logged, kept in
clipboard history or shown beside an app; a provider that hangs or fails
never stalls a frame or a surface, and says why in its own words; Isle
never names a tool's notions outside its provider.

## What it answers to

- Decisions: B9 (nothing blocking on the loop), B12 (prompts), B14 (data
  providers), B28 and B125–B127 (the sandbox, grants, display-only
  widgets), B55 (the session scope), v1 D20, D42, D44, D45, D51.
- Intent: `platform.md` Providers 1–10 and its open point; `shell.md`
  Spotlight 2, 3, 9, 12, Control Centre 2, 3, 5, Island 10; `apps.md`
  Settings 11 and 18, Keychain 2, 9 and 10.
- P1: `p1/structure/spotlight.md` (Passwords), `keychain.md` (Sources,
  Locked and absent sources, Spotlight's `*` scope),
  `control-centre.md` (VPN and Phone), `settings.md` (VPN, Phone,
  General's Passwords and Snapshots, Privacy & Security),
  `notifications.md` ("A provider needs signing in").
- Packets: P8 (Control Centre, the VPN module), P10 (Spotlight's scopes),
  P13 (Settings' VPN and Privacy panes), P17 (the runner and sandbox),
  P19c (Keychain, `isle-secrets`, the reveal gate, clear copied after).
- v1: `isle-v1-inventory.md` §8; the scripts at the `v1` tag under
  `shell/scripts/` and their manifests under `shell/{vaults,vpns,snapshots,phones}/`.

## Choices this plan makes

### Scope

1. **In:** the four kinds on `isle-providers` with v1's contract; the
   shipped providers; vaults in Keychain and Spotlight's `*`; VPN
   providers in Control Centre, the island and Settings, and importing a
   VPN file; snapshots and phones; the Passwords, Snapshots and Phone
   panes; the sign-in notification; the folders watched.
2. **The keyring and NetworkManager are Isle's own, not providers.**
   Keychain already reads the Secret Service (`isle-secrets`) and
   `isle-network` already lists, starts and stops NetworkManager's VPNs
   and answers their secrets. v1's `keyringvault.py` and `nmvpn.py` are
   not ported; their parity is Keychain's collections, Spotlight reading
   them, and the VPN module's NetworkManager heading (`platform.md`
   Providers 10 revised). This also drops `python-gobject`.
3. **Left out:** a phone's call as an island activity (no shipped
   provider reports one); creating or editing a provider's items in
   Keychain (v1's Proton Pass offered neither); Timeshift's snapshots
   listed (everything it does is root's and its own window's); interactive
   widget providers (B127 stands).

### The kinds

4. **A provider is a folder with `provider.json`** (`id`, `name`, `note`,
   `script` or `exec`, `permissions`), its kind its parent folder:
   `vaults`, `vpns`, `snapshots`, `phones`. Shipped ones under
   `/usr/share/isle/providers/<kind>/<id>/`, the user's under
   `~/.config/isle/<kind>/<id>/`, the user's winning a clash of ids.
   Widget providers keep `widget.json` and their folders.
5. **The commands are v1's:** `status`, `list`, `field <share> <item>
   <field>` (vaults), `action <id>` with its input on stdin; a non-zero
   exit with the reason as stderr's last line. The answers' fields are
   inventory §8's, read leniently, unknown fields ignored. One `Runner::call`
   serves them, with the widget runner's time limit (20 s; 120 s for an
   action), answer cap and process group kill.
6. **Shipped providers are trusted; the user's are sandboxed.** A provider
   under `/usr/share/isle/providers` is Isle's own code from Isle's
   package and runs in the session scope without bubblewrap, as
   `isle-network` does. Everything else runs as widget providers do (B125,
   B126), its grants in Privacy & Security › Providers. Rejected:
   sandboxing the shipped ones, since bubblewrap's no-new-privileges
   forbids the `pkexec` Snapper's Allow and Roll Back need, and Proton's
   two CLIs would need their hosts, folders and three buses granted while
   holding the user's secrets anyway.
7. **The shipped providers are Rust,** one binary,
   `/usr/lib/isle/isle-provider`, run as `isle-provider <id> <command>`
   from each shipped folder's `exec`. Proton Pass and Proton VPN call
   their CLIs as v1 did; Snapper talks to `snapperd` over the system bus
   and KDE Connect to `kdeconnectd` over the session bus, through zbus;
   Timeshift says it works in its own window and opens it. `script`
   providers still run under python3 for the user's and the registry's.
   Rejected: keeping v1's Python, which `isle-fakes` cannot test and
   which needed `python-gobject` for the keyring.
8. **Ids are unique across kinds:** `proton-pass`, `proton-vpn`,
   `snapper`, `timeshift`, `kdeconnect`. Each has
   `provider[<id>].enabled`, on by default, beside its `granted`.
9. **Watched, not polled for presence.** The four kinds' folders, shipped
   and the user's, are watched with inotify; a folder added or removed is
   picked up without a restart. `isle providers rescan` stays on the API.
10. **Status is read when it is shown.** A surface showing providers
    (Control Centre's page, a Settings pane, Keychain, Spotlight's `*`)
    reads their `status` as it opens and after each action; a connected
    VPN provider is read every 30 s for the island's glyph. Nothing else
    polls.

### Passwords

11. **Keychain's Sources gain each enabled vault provider** after the
    keyring's collections, by the provider's name, with P1's rows: its
    items by title (grouped by vault when it has more than one), Logins
    including its login items, All and its own source including the rest.
    A field is fetched with `field` when revealed or copied, through
    Keychain's reveal gate; nothing is cached. A locked or signed-out
    provider shows its state sentence and its actions in the content
    (Unlock with its input as a sheet, Sign In in a terminal).
12. **Spotlight's `*` scope** ("Passwords", "Search passwords") lists
    Logins and Wi-Fi from the keyring and NetworkManager, and every
    enabled vault's items, by title and source. Keyring rows come first;
    a provider's rows arrive below without moving the selection. Return
    copies the password, Shift+Return the user name, Ctrl+Return the
    one-time code, each fetched for that key press through the same gate.
    A locked source is one row, "{source} is locked", opening Keychain on
    it; no vault provider and an empty keyring is "No password manager"
    with Open Keychain. Never in the general search.
13. **A copied secret** is offered with `x-kde-passwordManagerHint`, so
    clipboard history skips it, raises the island's "Copied" event, and
    is cleared after Keychain's "Clear copied passwords after".
14. **Settings › General › Passwords** lists the vault providers present,
    each with its switch, its state sentence and its actions; under them
    "Open Keychain". An absent tool's provider shows its sentence ("pass-cli
    is not on this machine") with its switch disabled.

### VPN

15. **Control Centre's VPN page** shows NetworkManager's connections under
    their own heading, then each enabled VPN provider under its name: its
    state sentence, its choices as rows that connect (`list`'s choices, the
    choice's id on stdin to `connect`), its toggles and options, Sign In…
    in a terminal. The module's switch reconnects the last VPN used,
    provider or NetworkManager, or disconnects the active one.
16. **The island's VPN glyph and Settings' Network row** read a provider's
    `active` beside NetworkManager's. Proton VPN's own WireGuard link,
    kept under `/run`, stays out of NetworkManager's list as v1 kept it.
17. **Settings › VPN** keeps NetworkManager's rows and adds each VPN
    provider's card. Its foot gains "Add VPN Configuration…", a menu:
    "Import from File…" opens Isle's file panel for a WireGuard `.conf` or,
    with the OpenVPN plugin installed, an `.ovpn`, and imports it through
    `nmcli connection import` on the worker; a file it refuses says why.
    The pane shows while any VPN or VPN provider exists.

### Snapshots

18. **Settings › General › Snapshots** lists the snapshot providers, each
    with its state, Take a Snapshot (a description sheet) and its
    snapshots newest first with Roll Back… and Delete… in each row's menu.
    Roll Back asks first ("The computer starts from this snapshot the next
    time it restarts."), and once done sets the restart owed with the
    reason "A snapshot was rolled back", so the menu bar and Control
    Centre say it.
19. **Snapper reads and writes as the user** through `snapperd` once the
    user is in the config's `ALLOW_USERS`; "Allow Me", shown while they are
    not, sets it through `pkexec snapper set-config` and Isle's polkit
    prompt. Roll Back is `pkexec snapper rollback`. Snapshots taken from
    Isle use the `number` cleanup.

### Phones

20. **Settings › Phone** shows while a phone provider is installed: its
    state sentence, then each device with its battery and its actions
    (Ring, Send Clipboard, Send a File… through the file panel, Pair,
    Unpair…). Control Centre's Phone module gets its arm: the provider's
    state sentence and primary action, its page the devices as Settings
    shows them.

### Errors and sign-in

21. **A provider's error** is its own words in the row it came from, the
    state sentence kept; a call that overran says "{provider} did not
    answer". A provider that was ready and is found needing a sign-in
    posts "{provider} needs you to sign in" with Sign In…, once until it
    is ready again (`notifications.md`).
22. **Privacy & Security › Providers** names each provider's kind
    (Widget, Password manager, VPN, Snapshots, Phone); a shipped one says
    "Part of Isle" and has no grants to switch.

### Proof

23. **Headless tests.** `isle-providers`: the manifest, both folders and
    the clash, the four commands, stdin input, stderr's reason, the time
    limit and kill, trusted against sandboxed by folder, the watch.
    `isle-provider`: each shipped provider against fake CLIs on `PATH`
    (pass-cli's and protonvpn's answers as the host gives them, signed in,
    locked and signed out) and fake `snapperd` and `kdeconnectd` in
    `isle-fakes`. `isle-compositor`: Spotlight's `*` rows, the three copies
    and the gate, the locked row, no secret in clipboard history; the VPN
    page and module across a provider and NetworkManager; the Phone
    module; the sign-in notification once; the restart owed after a
    rollback. `isle-keychain`: a provider source, its Logins, a reveal
    through `field`, the locked state. `isle-system-settings`: the three
    panes, the VPN import, Privacy's kinds. A test greps every log line
    and the journal fixture for a secret fed by the fakes.
24. **Bars.** No frame waits on a provider (the calls run on the worker,
    B9). Spotlight's `*` keyring rows on the frame after the keystroke; a
    provider's rows never move the selection. A copied password on the
    clipboard within a second of Return with the fake CLI's answer.
25. **The VM walk** with real input, fake Proton CLIs installed in the
    guest (no account is signed in from the VM): Spotlight's `*` copying a
    keyring login's three fields and a Proton item's, the clipboard
    history without them, the clipboard cleared after the delay; Keychain
    on the provider's source locked, unlocked and signed out; Control
    Centre's VPN page connecting a NetworkManager WireGuard connection
    imported from a file and a Proton country; the island's glyph; Snapper
    on the guest's root if it is Btrfs, else a fake `snapperd`, a snapshot
    taken, deleted and rolled back; KDE Connect's "No phone paired"; a
    user provider dropped into `~/.config/isle/vpns/` appearing without a
    restart, its grants in Privacy.

## The workspace

- `isle-providers`: `provider.rs` (the manifest and kinds), `call.rs`
  (the commands and answers), the watch, trust by folder; a binary crate
  `isle-provider` (`proton_pass.rs`, `proton_vpn.rs`, `snapper.rs`,
  `timeshift.rs`, `kdeconnect.rs`).
- `isle-fakes`: `snapperd` and `kdeconnectd`.
- `isle-search`: the Passwords scope and its source.
- `isle-compositor`: `providers.rs` grows the kinds' state and calls,
  `spotlight.rs` (`*`, the copies), `services/network.rs` (the VPN page
  and glyph), `control_centre.rs` (Phone), `notifications` (the sign-in
  notice), `updates.rs` (the rollback's restart owed).
- `isle-shell`: the provider card shared by Control Centre's pages;
  Spotlight's `*` token and placeholder.
- `isle-keychain`: provider sources and their states.
- `isle-system-settings`: `pane/passwords.rs`, `pane/snapshots.rs`,
  `pane/phone.rs`, the VPN pane's cards and import, Privacy's kinds.
- `isle-settings`: `provider[<id>].enabled`.
- `isle-cli`: `isle providers list|status|rescan`.
- `pkg/arch/PKGBUILD`: `isle-provider` and the five shipped folders.

## Phases

### 20c.0 · The note and the record

`platform.md` Providers rewritten for choices 2, 4, 6 and 7 and its open
point answered; `state.md`, `progress.md`.

### 20c.1 · The probes

On the host, read only: `pass-cli` and `protonvpn` answers signed out and
their error lines; `snapperd`'s list as the user over the bus; KDE
Connect's bus objects with no device. In the VM: `nmcli connection
import` of a WireGuard and an OpenVPN file; `pkexec` from a child of the
compositor's worker reaching Isle's polkit prompt; whether the guest's root
is Btrfs. Findings in this sheet; choices revised by them go back to the
user.

### 20c.2 · The board

Settings' Passwords, Snapshots and Phone panes, the VPN pane's provider
card and Add VPN Configuration, Control Centre's VPN page with a provider,
Keychain's provider source locked, and Spotlight's `*`, drawn from the
tokens for the user's choice. P1 drew Keychain, Spotlight and Control
Centre; the three panes were never drawn.

### 20c.3 · The kinds

`provider.json`, the folders, the commands, trust by folder, the watch,
`provider[<id>].enabled`, Privacy's kinds, `isle providers`. Tests.

### 20c.4 · The shipped providers

`isle-provider` with its five, the fakes, the package. Tests.

### 20c.5 · Passwords

Keychain's provider sources; Spotlight's `*`; the copy's hint and
clearing; Settings › General › Passwords. Tests.

### 20c.6 · VPN

Control Centre's page and module; the island and Network's row; Settings ›
VPN's cards and the import. Tests.

### 20c.7 · Snapshots and phones

Settings › General › Snapshots, Allow Me and Roll Back with the restart
owed; Settings › Phone; Control Centre's Phone module. Tests.

### 20c.8 · Errors and sign-in

The row errors, the overran call, the sign-in notification. Tests.

### 20c.9 · The bars and the walk

Choice 24's bars; choice 25's walk in the VM, the journal read after each
step.

### 20c.10 · Close

The decisions from the next free number, ARCHITECTURE's How a provider
answers, this sheet's outcome with the host run's checklist, which is the
user's: Proton Pass signed in, a copy from Spotlight's `*`; Proton VPN
connected from Control Centre; a Snapper snapshot taken and deleted; a
phone paired.

## Not in P20c

A phone's call in the island. Creating or editing a provider's items.
Timeshift's snapshots listed. Interactive widget providers. Providers
from a source for kinds other than widgets (the registry carries widget
providers; a source's other kinds wait for a packet that needs them).

## Depends on, and feeds

- Needs P8 (Control Centre and its VPN module), P9 (the polkit prompt),
  P10 (Spotlight's scopes), P13 (Settings), P17 (the runner and sandbox),
  P19c (Keychain, `isle-secrets`, the reveal gate).
- Feeds P20d (calendar subscriptions may come as providers later) and P20g
  (the audit's providers line).

## Done when

- `cargo test` passes headless for choice 23.
- Choice 24's bars hold.
- Choice 25's walk passes in the VM.
- The host run passes; the user runs it.

## Risks

- Proton's CLIs change their output; the shipped providers read JSON
  where the CLI offers it (`pass-cli --output json`) and keep v1's
  parsing elsewhere, with the CLI's own last error line passed through.
- `protonvpn info` and `status` take seconds; Control Centre's page draws
  NetworkManager's rows at once and the provider's card as it answers.
- A shipped provider runs unsandboxed: a flaw in it has the session's
  reach, as any of Isle's helpers has. Its inputs are the CLIs' answers
  and the user's own.
- `nmcli connection import` needs the plugin for its type; without it the
  menu offers only what is installed.
