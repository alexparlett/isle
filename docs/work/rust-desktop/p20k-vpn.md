# P20k · VPN

Planned 2026-12-17. Approved as written 2026-12-19, built on
`claude/p20k-vpn-598725`. Split from P20c's providers at the user's
word: a VPN is a network Isle knows, not a provider's card.

On a Mac a VPN app's tunnel is a network like Wi-Fi: its switch is in
Control Centre, its state in the menu bar, its options in Settings › VPN,
and it can connect on its own when the Mac joins a network it does not
trust. Isle should treat Proton VPN, and NetworkManager's own VPNs, the
same way.

Today `isle-network` lists NetworkManager's saved `vpn` and `wireguard`
connections, starts, stops and removes them, and answers their secrets
through the plugins' auth dialogs (`vpn_secrets.rs`). Control Centre's
VPN module reconnects the last one used and its page lists them; the
island shows the VPN glyph; Settings › VPN has a switch per connection and
Remove. Proton VPN is reachable only through `protonvpn` in a terminal.
Nothing imports a VPN file.

Read on the host 2026-12-11 and 12-17: Proton's `protonvpn` CLI 1.1.2
(`proton-vpn-cli`, Python, on `python-proton-vpn-api-core`) with
`signin`, `signout`, `info`, `connect` (fastest, `--country`), `disconnect`,
`status`, `servers`, `countries`, `cities` and `config`;
`proton-vpn-daemon` 0.14.3, which is only Proton's split tunnelling
service and is inactive; NetworkManager with the OpenVPN plugin and
`wireguard-tools`. The machine is wired. v1's `protonvpn.py` read the CLI's
text output and v1's `nmvpn.py` hid connections kept under `/run`, which is
where Proton's own tunnel lives.

What P20k must get right: the VPN's state Isle shows is the tunnel's, read
from NetworkManager as it changes, never a stale answer from a CLI; a
connect or disconnect never stalls a frame or a surface; no credential of
Proton's passes through Isle.

## What it answers to

- Decisions: B9, B12 (the secret agents), B28; v1 D44, D51.
- Intent: `shell.md` Control Centre 2, 3, 5 and Island 10; `apps.md`
  Settings 11 and 18; `platform.md` Network and Bluetooth agents.
- P1: `p1/structure/control-centre.md` (VPN), `settings.md` (VPN, the
  Network pane's VPN row), `island.md` (the VPN glyph and its detail).
- Packets: P8 (Control Centre and the VPN module), P13 (Settings' VPN
  pane).

## Choices this plan makes

### Scope

1. **In:** VPN services in `isle-network`, Proton VPN the first; Control
   Centre's page, the island and Settings › VPN for it; importing
   WireGuard and OpenVPN files; Spotlight's VPN actions; connecting on
   demand (cuttable).
2. **Out:** other services (Mullvad, Tailscale: each is code, added when
   one is used); Proton's split tunnelling (its daemon, a later packet);
   Proton's sign-in inside Isle (its CLI asks in a terminal).

### The service

3. **A VPN service is a backend of `isle-network`,** beside
   NetworkManager's connections: its account state, its tunnel, its places
   (countries, and cities within them), its options, connect and
   disconnect. Its state is published with the rest of the network's.
   Rejected: Proton's Python API in process (Isle runs no Python), driving
   Proton's GTK app.
4. **Proton VPN through its CLI** on the worker: `info` for the account,
   `status` for the server, `countries list` and `cities` for places,
   `connect` and `disconnect`, `config list` and `config set` for
   options. The CLI's last error line is its error.
5. **The tunnel's state comes from NetworkManager.** Proton's CLI makes a
   WireGuard connection that NetworkManager keeps under `/run`; Isle knows
   it as Proton's (20k.1 finds the mark) and reads its state from
   NetworkManager's signals, so connecting, connected and dropped show at
   once. The CLI is asked for the server's name, city and load after a
   connect and every minute while connected. Proton's kill switch
   connections are not shown as VPNs.
6. **Sign In opens the user's terminal** on `protonvpn signin`; Isle
   reads the account again when it ends. Sign Out is `signout`. A session
   that has lapsed posts "Proton VPN needs you to sign in" with Sign In…
   once.

### Where it shows

7. **Control Centre's VPN page:** Proton VPN first, its state ("Connected
   to CH#12, Zürich"), Fastest, the last three places used, and "All
   Countries…" as a sub-page of countries with their cities; then
   NetworkManager's connections under their heading. The module's switch
   reconnects the last used, a Proton place or a NetworkManager
   connection, or disconnects.
8. **The island's VPN glyph** and its detail name the service and place
   ("VPN: Proton, Zürich"); Settings › Network's VPN row says the same.
9. **Settings › VPN:** Proton VPN's card (the account, Sign In or Sign
   Out, and each option `config list` gives as a row: Kill Switch,
   NetShield, Protocol, VPN Accelerator, Moderate NAT, Port Forwarding),
   then NetworkManager's rows. The foot's "Add VPN Configuration…" offers
   "Import from File…": Isle's file panel for a WireGuard `.conf` or, with
   the plugin installed, an OpenVPN `.ovpn`, imported with `nmcli
   connection import` on the worker; a refused file says why. The pane
   shows while a VPN or a signed-in service exists.
10. **Spotlight's actions:** "Connect VPN" (the last used), "Connect VPN to
    {country}" for each of the service's countries, "Disconnect VPN".

### On demand (cuttable)

11. **Connect on networks you don't trust.** `vpn.on-demand`, off by
    default: when NetworkManager's primary connection changes to a Wi-Fi
    network not in `vpn.trusted-networks` (Wi-Fi names; wired counts as
    trusted), Isle connects the chosen VPN (`vpn.on-demand-vpn`: Fastest,
    a Proton place or a NetworkManager connection) and disconnects it on
    a trusted one. Settings › VPN holds the switch, the VPN and the list.
    A connect the user ended by hand stays ended until the network changes.

### Proof

12. **Headless tests.** `isle-network`: the Proton backend against a fake
    `protonvpn` on `PATH` answering as the host's does (signed out, signed
    in, connected, the kill switch on) and NetworkManager's fake with a
    transient WireGuard connection; the state from NetworkManager's
    signals; the import of a WireGuard file. `isle-compositor`: the page's
    rows, the module's last used across Proton and NetworkManager, the
    island's text, the sign-in notification once, the Spotlight actions,
    on demand's connect and disconnect across a network change.
    `isle-system-settings`: the card's options, the import.
13. **Bars.** No frame waits on the CLI. The glyph follows NetworkManager's
    state change on the next frame. Control Centre's page draws
    NetworkManager's rows at once and Proton's as it answers.
14. **The VM walk** with real input, a fake `protonvpn` that brings a real
    WireGuard connection up to a peer in the guest: connect Fastest and a
    country from Control Centre, the glyph and its detail, the kill
    switch, disconnect; a WireGuard file imported and connected from
    Settings; Spotlight's actions; on demand across a Wi-Fi change if the
    guest has a Wi-Fi device, else headless only.

## The workspace

- `isle-network`: `services/` (the trait, `proton.rs`), the import, on
  demand.
- `isle-compositor`: `services/network.rs` (the page, the module, the
  glyph, the sign-in notice), `spotlight.rs` (the actions).
- `isle-system-settings`: `pane/network.rs` (VPN's card, the import, on
  demand).
- `isle-settings`: `vpn.on-demand`, `vpn.on-demand-vpn`,
  `vpn.trusted-networks`.
- `isle-fakes`: a fake `protonvpn`.

## Phases

### 20k.0 · The note and the record

`platform.md` (a VPN section under Network and Bluetooth agents),
`shell.md` Control Centre 5, `apps.md` Settings 11; `state.md`,
`progress.md`.

### 20k.1 · The probes

On the host, with the user signed in to Proton VPN: each command's output
and timing, the WireGuard connection Proton makes (its name, its file
under `/run`, any mark that says it is Proton's) and the kill switch's
connections. In the VM: `nmcli connection import` of a WireGuard and an
OpenVPN file. Findings in this sheet; choices revised by them go back to
the user.

### 20k.2 · The board

Control Centre's VPN page and its countries, Settings › VPN with Proton's
card, the import and on demand, drawn for the user's choice.

### 20k.3 · The service

The trait, Proton's backend, the tunnel from NetworkManager, sign in and
out. Tests.

### 20k.4 · Control Centre and the island

The page, the module, the glyph, Network's row, Spotlight's actions.
Tests.

### 20k.5 · Settings and import

Proton's card, the options, the import. Tests.

### 20k.6 · On demand (cuttable)

The rule, its settings and their rows. Tests.

### 20k.7 · The bars and the walk

Choice 13's bars; choice 14's walk in the VM.

### 20k.8 · Close

The decisions from the next free number, ARCHITECTURE's How a VPN
connects, this sheet's outcome and the host run's checklist, which is the
user's: Proton connected from Control Centre to a country and back to
Fastest, the kill switch, a WireGuard file imported.

## Not in P20k

Other VPN services. Split tunnelling. Proton's sign-in drawn by Isle.

## Depends on, and feeds

- Needs P8, P10 (Spotlight's actions), P13, `isle-network`.
- Feeds P20g (the audit).

## Done when

- `cargo test` passes headless for choice 12.
- Choice 13's bars hold.
- Choice 14's walk passes in the VM.
- The host run passes; the user runs it.

## Risks

- `protonvpn`'s text output changes with its releases; each read is
  lenient and the CLI's error line passed through.
- `protonvpn status` and `countries list` take seconds; nothing waits on
  them but the rows they fill.
- Proton's kill switch blocks traffic when the tunnel drops; Isle shows
  it and never removes its connections.
