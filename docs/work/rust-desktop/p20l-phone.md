# P20l · Phone

Planned 2026-12-17, for review. Split from P20c's providers at the user's
word: the phone is part of the desktop, not a provider's card.

A Mac and an iPhone share notifications, the clipboard, files and the
phone's battery without the user opening anything (Continuity). KDE
Connect does the same between Linux and an Android phone, and its daemon
is on the host. Isle should make the phone feel built in: its
notifications in Notification Centre, one clipboard, "Send to {phone}"
in Files, its battery with the others, pairing in Settings.

Today nothing in Isle knows the phone. `kdeconnectd` starts from its XDG
autostart entry. Isle serves no data-control protocol (B78), so KDE
Connect's own clipboard sync cannot read or set the clipboard. Files has
no Share menu. The Control Centre catalogue's Phone module is always
"No phone provider is set up."

Read on the host 2026-12-11 and 12-17: `kdeconnect` 26.08.3, `kdeconnectd`
running, no device paired; its session bus service
`org.kde.kdeconnect`; `ufw` active, its rules unread (they need root).
v1's `kdeconnect.py` read devices with `kdeconnect-cli` and `busctl` and
offered Ring, Send Clipboard, Send a File, Pair and Unpair.

What P20l must get right: nothing the user copies that history would not
keep reaches the phone (a password never does); a file is sent only to the
device the user chose; the phone's absence is quiet, and its arrival
needs nothing from the user once paired.

## What it answers to

- Decisions: B9, B78 (clipboard history, no data-control), B12 (prompts);
  v1 D51.
- Intent: `shell.md` Control Centre 2 and 5, Notification Centre, the
  island's Batteries; `apps.md` Settings 11 and 18, Files.
- P1: `p1/structure/control-centre.md` (Phone, Batteries),
  `settings.md` (Phone), `notifications.md`.
- Packets: P8 (Control Centre, notifications and replies), P10
  (clipboard history), P15 (Files).

## Choices this plan makes

### Scope

1. **In:** the phone over `kdeconnectd`: pairing, its state and battery,
   its notifications with Reply, one clipboard, files both ways, Ring,
   its media players, Settings › Phone, Control Centre's Phone module.
2. **Out:** text messages (KDE Connect's own SMS app), browsing the phone
   in Files, remote input and run commands, iPhones (KDE Connect's iOS
   app has none of the background features).

### The engine

3. **`kdeconnectd` does the protocol; Isle drives it over D-Bus.**
   `isle-phone` reads devices, pairing, battery, connectivity and the
   plugins' objects through zbus, on the compositor's service worker, and
   follows their signals. Isle starts the daemon at login when installed
   and not running. Rejected: KDE Connect's protocol in Isle (TLS
   pairing, discovery and a dozen plugins), Valent (a second daemon for
   the same phone).
4. **The firewall.** KDE Connect needs ports 1714 to 1764 open on the
   local network. `isle setup` gains a step that adds `ufw`'s `KDE Connect`
   application profile when `ufw` is active, undone by `--undo`.

### What the phone shares

5. **Notifications.** The phone's notifications arrive in Notification
   Centre under the phone app's name with its icon, with Reply where the
   phone offers it, and dismissing one on either side dismisses both.
   20l.1 finds whether `kdeconnectd`'s own notifications (KNotification)
   already do this through Isle's server; if they lack the app or the
   reply, Isle posts them itself from the notifications plugin and
   turns KDE Connect's own off.
6. **One clipboard.** Isle owns the clipboard, so Isle is the bridge:
   every copy clipboard history keeps (B78: not marked as a password, not
   from an excluded app) is sent to the phone through the clipboard
   plugin, and the phone's copies become Isle's selection, kept in
   history as any copy. `phone.clipboard`, on by default.
7. **Files.** Files' context menu gains "Send to {phone}" for files and
   folders; it is the one place a file is sent from. A file from the phone lands where KDE Connect saves it (Downloads) and
   posts "{file} from {phone}" with Open and Show in Files.
8. **Battery.** The phone joins Control Centre's Batteries module and its
   page by name, with level and charging, while reachable.
9. **Ring.** Control Centre's Phone module and Settings › Phone offer
   Ring, as Find My does.
10. **Media.** The phone's players reach Now Playing as any MPRIS player
    when KDE Connect's media plugin publishes them; 20l.1 confirms it.

### Pairing and settings

11. **Settings › Phone** shows while KDE Connect is installed: "Nearby"
    devices with Pair, paired ones with their state, battery and
    Unpair…; per phone, switches for notifications, clipboard and
    receiving files, and the folder files land in. A pairing shows the
    verification key both screens show.
12. **A pairing request from the phone** posts "{phone} wants to pair"
    with its key, Accept and Decline; unanswered, it lapses as KDE
    Connect's own does.
13. **Control Centre's Phone module** gets its arm: the phone's name,
    "Nearby" with its battery or "Not nearby", Ring; its page the phone's
    switches and Send Clipboard. It is offered in the gallery once a phone
    is paired.

### Proof

14. **Headless tests.** A fake `kdeconnectd` in `isle-fakes` with a
    paired, a nearby and an unreachable device and the plugins' objects:
    `isle-phone`'s state and signals; the compositor's notification,
    reply and dismissal both ways; a copy sent and a password-marked copy
    not; the phone's copy as the selection; "Send to {phone}" from Files;
    the received file's notification; the battery row; Ring; the pairing
    notice. `isle-system-settings`: the pane. `isle-cli`: the setup step
    and its undo.
15. **Bars.** No frame waits on the daemon. A copy reaches the fake
    phone within half a second.
16. **The VM walk** against the fake daemon (no phone reaches the guest):
    the pane, pairing, a notification replied to, a copy both ways, a file
    sent from Files, the Batteries row, Ring.

## The workspace

- `isle-phone` (new): the daemon's D-Bus, devices, the plugins.
- `isle-compositor`: `phone.rs` (state, the clipboard bridge, files
  received, pairing notices), `notifications` (the phone's), Control
  Centre's Phone module and Batteries.
- `isle-files`: "Send to {phone}".
- `isle-system-settings`: `pane/phone.rs`.
- `isle-cli`: the `ufw` setup step.
- `isle-settings`: `phone.clipboard`, `phone.notifications`.
- `isle-fakes`: `kdeconnectd`.

## Phases

### 20l.0 · The note and the record

`platform.md` (a Phone section), `shell.md` Control Centre 5, `apps.md`
Settings 11 and Files; `state.md`, `progress.md`.

### 20l.1 · The probes

On the host, with the user and their phone: pairing through the D-Bus,
`ufw`'s rules, the notifications plugin's objects and whether
`kdeconnectd`'s own notifications carry the app and Reply, the clipboard
plugin's calls and signals both ways, the share plugin's send and where
received files go, the media plugin's players. Findings in this sheet;
choices revised by them go back to the user.

### 20l.2 · The board

Settings › Phone, the pairing notice, Control Centre's Phone module and
the phone in Batteries, drawn for the user's choice.

### 20l.3 · The engine

`isle-phone`, the daemon started, the fake, the setup step. Tests.

### 20l.4 · Notifications and clipboard

Choice 5 by 20l.1's finding; the clipboard bridge. Tests.

### 20l.5 · Files, battery, Ring and media

Tests.

### 20l.6 · Pairing and settings

The pane, the pairing notice, the module. Tests.

### 20l.7 · The bars and the walk

Choice 15's bar; choice 16's walk in the VM.

### 20l.8 · Close

The decisions from the next free number, ARCHITECTURE's How the phone
joins, this sheet's outcome and the host run's checklist, which is the
user's: the phone paired from Settings, a notification replied to, a copy
both ways, a photo received and a file sent, the battery in Control
Centre.

## Not in P20l

Text messages. Browsing the phone in Files. Remote input and commands.
iPhones.

## Depends on, and feeds

- Needs P8, P10, P15, `isle setup` (P14b, P14c).
- Feeds P20g (the audit).

## Done when

- `cargo test` passes headless for choice 14.
- Choice 15's bar holds.
- Choice 16's walk passes in the VM.
- The host run passes; the user runs it.

## Risks

- KDE Connect's D-Bus interfaces are its own and change between
  releases; the fake follows 26.08's, and `isle-phone` reads leniently.
- The phone's app is suspended by Android's battery saving; notifications
  and the clipboard then wait for it, and Isle says "Not nearby".
- Sending every copy to the phone sends things the user may not mean to
  share; the switch is in Settings and Control Centre, and passwords
  never go.
