# P20m · Snapshots

Planned 2026-12-17, for review. Split from P20c's providers at the user's
word: snapshots are part of the system, as Time Machine is on a Mac.

Time Machine gives a Mac two things: the system can be put back after a
bad change, and any file can be brought back as it was an hour or a week
ago, from Finder. CachyOS already takes Btrfs snapshots of the root around
every package change. Isle should show them, let an update be undone, and
offer the home folder the same keeping, with earlier versions in Files.

Today nothing in Isle reads snapshots. Snapper and `snap-pac` take a
pre and post snapshot of `/` around every pacman run; nothing else is
snapshotted.

Read on the host 2026-12-17: Btrfs on one disk with subvolumes `@` (`/`),
`@home`, `@root`, `@srv`, `@cache`, `@log` and `@tmp`; Snapper 0.13.2 with
one config, `root`, from CachyOS's template (`TIMELINE_CREATE="no"`,
`NUMBER_LIMIT="2-50"`), the user allowed to read it (`/.snapshots`
carries an ACL for them, and `snapper list` answers as them); `snap-pac`
3.0.1; Btrfs Assistant; systemd-boot with `rootflags=subvol=/@` on the
kernel line, so `snapper rollback`, which changes the default subvolume,
would not change what boots. No Timeshift.

What P20m must get right: nothing is deleted or restored without the
user's word; undoing an update leaves the system consistent (packages,
pacman's database and configuration together); keeping the home folder
never fills the disk unnoticed.

## What it answers to

- Decisions: B9, B149 and B176 (Software Update's runs), the polkit
  helpers (Cleaner's, Keychain's); v1 D45.
- Intent: `apps.md` Settings 11 (General's Snapshots) and Files;
  `platform.md` Updates and Packaging and setup.
- P1: `p1/structure/settings.md` (General's sub-pages).
- Packets: P14c (`isle setup`), P14d (Software Update), P15 (Files).

## Choices this plan makes

### Scope

1. **In:** Snapper only; the root's snapshots shown and taken; undoing a
   package change; keeping the home folder on a schedule; earlier
   versions of a file in Files; Settings › General › Snapshots.
2. **Out:** booting into a snapshot or rolling the whole system back
   (systemd-boot pins `@`; it needs a boot loader change, which is the
   user's); Timeshift; snapshots of `@root`, `@srv` or other disks.

### The engine

3. **`snapperd` over the system bus,** as the user, through `isle-snapshots`
   with zbus: configs, snapshots, their pairs, create and delete, which
   the user's `ALLOW_USERS` permits. Root's work goes through a helper of
   Isle's, `isle-snapshot-helper`, under `pkexec` with its own polkit
   action, as Cleaner's does: making a config, setting a config's values,
   and undoing a change. Rejected: `snapper` as a process per read.

### The system

4. **Settings › General › Snapshots, System:** the count and the last
   snapshot, "Before and after updates" (snap-pac's pairs, said on when
   it is installed), Take a Snapshot (a description sheet), and the list
   newest first. A pair shows as one row, "Before updating {n} packages"
   with the packages in its detail, from snap-pac's description.
5. **Undo an update.** A pair's row offers Undo Update…, which asks first
   ("The {n} packages this update changed go back to how they were. Your
   files are not touched.") and runs `snapper undochange pre..post` for
   `/` through the helper, then marks a restart owed with "An update was
   undone", as Software Update does. Software Update's last run offers the
   same for its own pair. 20m.1 proves on the VM that an undone upgrade
   leaves pacman's database and the packages in step and the system
   starts.
6. **Delete** a snapshot or a pair from its row's menu, asked first.
   Snapper's own number cleanup keeps the rest bounded.

### The home folder

7. **"Keep earlier versions of my files"** in the same pane, off by
   default. Turning it on makes a `home` config for `/home` through the
   helper (`ALLOW_USERS` the user, `SYNC_ACL` on) with the timeline on:
   hourly snapshots kept for a day, daily for a week, weekly for a month,
   and `snapper-timeline.timer` and `snapper-cleanup.timer` enabled.
   Turning it off asks whether to delete the home's snapshots.
8. **What it costs is shown.** The pane shows how much the home's
   snapshots hold once Btrfs quotas are on (the helper turns them on with
   the config, for snapper's space-aware cleanup) and keeps the home's
   snapshots under a fifth of the disk (`SPACE_LIMIT`). A folder that
   churns and need not be kept, `~/.cache`, is offered as "Leave out
   caches", which makes it a subvolume of its own, since a nested
   subvolume is left out of a snapshot; 20m.1 decides whether its
   contents can be moved safely while the session runs, and if not it is
   cut.

### Files

9. **Browse Earlier Versions…** on a file or folder under the home, in
   Files' context menu and File menu: a sheet listing each snapshot in
   which the item differs from the one before (by size and modification
   time under `/home/.snapshots/{n}/snapshot/…`), newest first with its
   time, Quick Look on each, and Restore…, which asks Keep Both or
   Replace. Restored items come back as the user's, never root's.

### Proof

10. **Headless tests.** `isle-snapshots` against a fake `snapperd` in
    `isle-fakes` (configs, pairs, create, delete); the helper's commands
    against a temporary Btrfs image where the test can make one, else
    their argument building; the pane's rows; the restart owed after an
    undo; Files' earlier versions against a folder of fake snapshots;
    Keep Both and Replace.
11. **Bars.** No frame waits on `snapperd`. Earlier versions of a file
    list within a second for a month of hourly snapshots.
12. **The VM walk** with real input on a Btrfs guest: a snapshot taken
    and deleted; a package upgraded with `snap-pac`, undone from
    Settings, the restart, the old version installed and pacman's database
    agreeing; the home kept, a file changed and brought back from Files
    both ways.

## The workspace

- `isle-snapshots` (new): `snapperd`'s bus, configs, pairs.
- `isle-snapshot-helper` (new) and its polkit policy.
- `isle-system-settings`: `pane/snapshots.rs`.
- `isle-compositor`: the restart owed's reason, Software Update's last
  run.
- `isle-files`: Browse Earlier Versions.
- `isle-fakes`: `snapperd`.
- `pkg/arch/PKGBUILD`: the helper and its policy.

## Phases

### 20m.0 · The note and the record

`platform.md` (a Snapshots section), `apps.md` Settings 11 and Files;
`state.md`, `progress.md`.

### 20m.1 · The probes

In the VM on Btrfs: `snapper undochange` of a real upgrade (pacman's
database, a restart, `pacman -Qk`); a `home` config, its ACLs read as the
user, the timeline; quotas' cost; making `~/.cache` a subvolume with the
session running. On the host, read only: `snapperd`'s answers as the user
and their timings. Findings in this sheet; choices revised by them go back
to the user.

### 20m.2 · The board

Settings › General › Snapshots with the system and the home, the undo's
question, and Files' Browse Earlier Versions, drawn for the user's choice.

### 20m.3 · The engine

`isle-snapshots`, the helper, the policy, the fake. Tests.

### 20m.4 · The system

The pane's System, Take, Delete, Undo Update, Software Update's offer, the
restart owed. Tests.

### 20m.5 · The home folder

The config, the timeline, quotas and the space shown, caches left out if
20m.1 allows. Tests.

### 20m.6 · Files

Browse Earlier Versions, Quick Look, Restore. Tests.

### 20m.7 · The bars and the walk

Choice 11's bars; choice 12's walk in the VM.

### 20m.8 · Close

The decisions from the next free number, ARCHITECTURE's How a snapshot
is kept, this sheet's outcome and the host run's checklist, which is the
user's: the root's pairs listed, a snapshot taken and deleted, the home
kept for a day and a file brought back.

## Not in P20m

Booting into a snapshot. A whole-system rollback. Timeshift. Other
subvolumes and disks.

## Depends on, and feeds

- Needs P14c, P14d, P15.
- Feeds P20g (the audit).

## Done when

- `cargo test` passes headless for choice 10.
- Choice 11's bars hold.
- Choice 12's walk passes in the VM.
- The host run passes; the user runs it.

## Risks

- `undochange` reverts files, not transactions: a package whose
  post-install script changed something outside `/` (a user, the boot
  partition, `/var/cache`) is not undone there. The question says only
  packages go back; 20m.1 checks a kernel upgrade, whose image lives on
  the boot partition, and the undo refuses a pair that changed the kernel.
- Hourly home snapshots hold every deleted large file for a month; the
  space limit and the shown cost are the guard.
- Btrfs quotas slow some operations on large filesystems; 20m.1 measures
  it on the VM, and if it is too slow the space is not shown and
  `SPACE_LIMIT` is not used.
