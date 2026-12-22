# P20k · VPN

Planned 2026-12-17. Approved as written 2026-12-19, built on
`claude/p20k-vpn-598725` and closed the same day (Outcome). Split from P20c's providers at the user's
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
2. **Out:** other services (Mullvad, Tailscale: each is a provider added
   when one is used, B220); Proton's split tunnelling (its daemon, a later packet);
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
   connection, or disconnects. The last used is the VPN last up, however
   it was connected: here, in Settings, by on demand or by Proton's tool.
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

## Findings

Read 2026-12-19. The host's are read only; nothing connected or changed
there. The VM's imports ran inside the signed-in session.

1. **The host's session has lapsed.** `protonvpn info` prints
   "Account: '…'" from the keyring in 0.3 s and says nothing of the
   session; `countries list` refreshes the stale server list, gets
   "Error: [HTTP/401, 401] Invalid access token" and exits 1 after 1.2 s.
   So only a call to Proton's API shows a lapse: `info` says who, the
   places' read says whether it still works (choice 6's notice is raised
   from that 401).
2. **Timings, signed in but lapsed:** `info` 0.32 s, `status`
   (disconnected) 0.36 s, `config list` 0.34 s, `countries list` 1.17 s
   to its error, every `--help` about 0.17 s (Python's start). `status`
   while connected also refreshes the server list for the server's load
   and city, so it costs what `countries list` does.
3. **`config list` has no Protocol.** CLI 1.1.2 lists `netshield`
   (`off`, `malware-only`, `malware-ads-trackers`), `kill-switch` (`off`,
   `standard`), `port-forwarding`, `custom-dns` (on with `--dns` a comma
   list), `vpn-accelerator`, `moderate-nat`, `ipv6` and
   `anonymous-crash-reports`, as a two-column table. The protocol is
   WireGuard unless Proton's settings say otherwise, and the CLI warns
   that OpenVPN is not fully supported. Choice 9's rows are what
   `config list` gives, so Protocol is not one.
4. **Places:** `countries list` is a table of name and code; `cities list
   <code>` a table of city and features (P2P, Secure Core, Tor). `connect`
   takes `--country`, `--city`, a server name (`CH#12`), `--p2p`,
   `--securecore`, `--tor`, `--random`; location choice needs a paid plan,
   else a usage error says so. `servers` prints only a link.
5. **Proton's tunnel in NetworkManager** (from `python-proton-vpn-api-core`
   6.2.0's source, to be confirmed by a connect): a `wireguard` connection
   with id "ProtonVPN {server}", interface `proton0`, a fresh UUID, owned
   by the user (`permissions user:…`) and added unsaved, so it lives under
   `/run`. Its UUID is written to
   `~/.cache/Proton/VPN/connection/connection_persistence.json` with the
   backend, protocol and server IP. A disconnect by hand deletes the
   connection; a drop leaves it inactive, which Proton reads as an error.
   OpenVPN tunnels are `vpn` connections with the same id and device.
6. **The kill switch's connections are `dummy`:** "pvpn-killswitch" and
   "pvpn-killswitch-ipv6" on `pvpnksintrf0` (owned by the user), or the
   `-perm` and `pvpnksintrf1` system ones for a permanent switch, which
   CLI 1.1.2 cannot set. They are never listed as VPNs; one active with
   no tunnel up means traffic is blocked.
7. **The host is on Wi-Fi now** ("Gigaclear_9A54" on `wlan0`), not wired
   as this sheet read on 12-11. On demand (choice 11) would act at home
   unless that network is trusted.
8. **Import in the VM** (NetworkManager 1.58.1, `networkmanager-openvpn`
   1.12.5): `nmcli connection import type wireguard file x.conf` and
   `type openvpn file x.ovpn` each took 50–90 ms. Outside a session
   (ssh) both are refused with "Insufficient privileges" (exit 4); inside
   the signed-in session they pass without a prompt, NetworkManager's
   wheel rule granting `settings.modify.system` to a local wheel user
   (the host's user is in wheel; others are asked by Isle's polkit agent).
   Refusals name their cause in one line, exit 1: "invalid secret
   'PrivateKey' at badkey.conf:2", "The name of the WireGuard config must
   be a valid interface name followed by \".conf\"" (a file name over 15
   characters), "unrecognized line at junk.conf:1", and for a `.conf`
   given as OpenVPN "The file to import wasn't a valid OpenVPN client
   configuration".
9. **An imported WireGuard connection connects at once and joins by
   itself:** `autoconnect` yes, activated on import. With an unreachable
   peer and `AllowedIPs = 0.0.0.0/0` the guest lost the internet until it
   was taken down. OpenVPN imports are not activated but are also
   `autoconnect` yes. An `.ovpn`'s inline CA is written to the importing
   user's `~/.local/share/networkmanagement/certificates/nm-openvpn/`; a
   CA file it names but that is missing is not checked at import.
10. **The guest has no Wi-Fi device,** but its kernel has
    `mac80211_hwsim`; with `hostapd` installed in the guest, on demand can
    be walked across a real Wi-Fi change.

11. **The board** (`p20k/board-1.html`, also a private Artifact, "VPN")
    drawn 2026-12-19: Control Centre's module and page in seven states,
    the countries sub-page, the island's glyph and the lapsed sign-in's
    notification, Settings › VPN signed in and out, Add VPN Configuration,
    the file panel, an import left off, a refused file and on demand, and
    Spotlight's actions. Ten recommendations; the user answered lgtm the
    same day, so every one stands: Protocol is not a row (Finding 3), an
    imported file is added off and not joining by itself (Finding 9), and
    on demand trusts the Wi-Fi network in use when it is turned on
    (Finding 7).

12. **Built in 20k.4, where it differs from the board.** `protonvpn cities
    list` takes one country a call, so a country's cities are read when it
    is opened, and every country's, one call at a time, once a search is
    typed; a city matches as its country's list arrives. A city's row
    leads with Phosphor's push-pin, as Isle's glyph set has no map pin.
    Proton's card is the page's first rows, not a card of its own: the
    panel's pages are one list. Settings follows Proton VPN with its own
    watcher, as it does NetworkManager, so the tool may be asked by the
    compositor and Settings at once; each process runs one call at a time.

13. **Built in 20k.5, where it differs from the board.** Isle reads a
    WireGuard file itself and adds the connection through NetworkManager's
    `AddConnection2`, saved and not joining by itself, so it never comes
    up at import as `nmcli connection import` would bring it (Finding 9);
    a refusal is Isle's own sentence, naming the line at fault. An OpenVPN
    file goes through `nmcli`, the plugin's reader, and is then set not to
    join by itself. Custom DNS shows its servers and is not a switch: the
    tool sets them with `--dns`. Proton's card leads with the shield
    glyph, as Isle has no Proton mark. Control Centre's page reads the
    account again when it opens while signed out, so a sign-in made from
    Settings shows there.

14. **Built in 20k.6.** On demand is the `vpn` section: `on-demand`, `on-
    demand-vpn` (`proton:fastest`, `proton:<code>` or `connection:<name>`)
    and `trusted-networks`. Isle judges the network when NetworkManager's
    state names a different one, and again when a `vpn` setting changes; a
    wire counts as trusted and wins over Wi-Fi, and being offline does
    nothing. On a trusted network it disconnects only what it connected.
    Turning it on trusts the Wi-Fi network in use. Trusted networks are
    added from the Wi-Fi networks this computer knows; the list does not
    mark the one in use. The guest is wired and its ssh rides that wire,
    so the walk across a Wi-Fi change is headless only (Finding 10).

15. **The bars and the walk, 20k.7.** Choice 13's bars hold headless
    against a fake whose every call answers a second late:
    NetworkManager's rows draw at once and Proton's when its reads finish,
    a connect waiting on the CLI leaves the island answering, the glyph
    follows NetworkManager's tunnel within a frame, and no worker job
    stalls the main loop. The VM walk used a fake `protonvpn` that brings
    up a real NetworkManager WireGuard connection, `ProtonVPN <server>` on
    `proton0`, and a dummy `pvpn-killswitch` when the kill switch is on;
    the tunnel has no peer to shake hands with. Walked with real input:
    Fastest and Switzerland from Control Centre, the glyph and the head's
    detail, the tunnel dropped under the kill switch ("Kill switch on",
    Reconnect), disconnect, `travel` connected and ended from Settings,
    and Spotlight's Connect VPN to Sweden and Disconnect VPN. The kill
    switch's detail is "Dropped. The internet is blocked.", which fits the
    row. On demand across a Wi-Fi change stays headless (Finding 14).
    Typing into Spotlight as its results changed crashed the compositor
    twice in AccessKit; `isle-shell` drops the accessibility update of the
    second pass that replays keys typed while a surface opened, which is
    older than P20k and left for its own change.

## Outcome

Built and walked in the VM on 2026-12-19 in phases 20k.0–20k.8; closed the
same day. B214–B220 record the decisions, and ARCHITECTURE has How a VPN
connects. Choice 12's tests pass headless (`isle-network`'s
`tests/import.rs` and its Proton tests, `isle-compositor`'s
`tests/vpn.rs`, Settings' pane tests); choice 13's bars hold (Finding 15).
Choice 14's walk passed over a real WireGuard tunnel with a fake
`protonvpn`, on demand headless only. The journal's panics were two of
Spotlight's in AccessKit, older than P20k (Finding 15).

Differences from the plan:

- **A WireGuard file is read by Isle** and added off (Finding 13, B218).
- **Cities are read a country at a time,** when one opens or a search is
  typed (Finding 12).
- **Protocol is not an option row** (Finding 3); Custom DNS shows its
  servers.
- **Services are providers** (B220), after review: Proton is one
  `Provider` in `PROVIDERS`, and nothing outside its file names it. Rows,
  Spotlight's ids and `vpn.on-demand-vpn` name a service's places
  `{service}:…`; the setting's default is empty, the first signed-in
  service's Fastest.
- **The last used is the VPN last up,** however it was connected: from
  Settings, on demand or the service's own tool too.

Open at the close: Proton's tunnel as NetworkManager holds it on the host
(Finding 5) is read from Proton's source, not yet from a connect there;
the host's session had lapsed (Finding 1). Not P20k's: Spotlight's
AccessKit crash, Control Centre's Settings… rows leaving the panel open,
and Settings › Wallpaper asking the portal off the worker.

### The host run

The user's, on the installed package, signed in to Proton VPN again first
(`protonvpn signin`, or Sign In… in Control Centre):

- [ ] Control Centre's VPN page: Proton connected to a country from All
      Countries, the island's glyph and "VPN: Proton, {city}", then back
      to Fastest, and disconnected from the switch.
- [ ] The kill switch on in Settings › VPN; a connect, then the tunnel
      dropped (`nmcli connection down` on Proton's) shows "Kill switch on"
      with Reconnect, and Reconnect brings it back.
- [ ] A WireGuard `.conf` imported from Settings › VPN: listed off, not
      joining by itself, and connected from its switch.
- [ ] `nmcli connection show` while Proton is connected: its connection's
      name and device match Finding 5.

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
