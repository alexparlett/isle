# P20j · AppImages install from the Store

Planned 2026-12-14 for review. The board (`p20j/board-2.html`, published
as a private Artifact) was accepted with its recommendations after
revision 1; `p20j/board-1.html` is the rejected first draft.

The user downloaded an AppImage and could not open it. Double-clicking it
in Files did nothing useful: Files never runs a program it opens (`apps.md`
Files 18), so it showed Open With, and with no app declaring AppImages the
sheet listed every app installed, none of which can run one. The
right-click menu had no way to install it either. Moved into
`~/Applications` by hand it registered at once and ran from Spotlight, so
the gap is only the way in: Isle has an install path (Files 20) and nothing
leads to it.

P20j makes the Store the app for AppImage files, the way an installer opens
a package on a Mac. Opening one shows its Store page, read from the file,
with Get; Get puts it in `~/Applications`, where Isle registers it as
before. An older version installed shows Update. An installed AppImage runs
on a double-click and never lands in the Store.

What it must get right: nothing in the image runs before the user chooses
Get; the same app is recognised across versions, so an update replaces
rather than duplicates; a file on another drive is copied, never moved off
it; and an installed AppImage opens its app, not its page.

## What it answers to

- Decisions: B17 (macOS's model), D82 (AppImages by folder, read without
  running), the Store's (P14e: catalogues, AppImages as those Isle
  registered, uninstall to the Trash).
- Intent: `apps.md` Files 18 and 20, Store 1, 2 and 4; `shell.md`
  Notifications 8 (an AppImage installed).
- Earlier packets: P15 (Files' opening and Open With), P14e (the Store's
  app page, Installed, Updates, the AppImage catalogue).
- The finding: the journal of 2026-12-14 06:21–06:22, `open with
  kind="application/vnd.appimage" apps=0`, then `AppImages registered
  again` once moved.

## Choices this plan makes

### Scope

1. **P20 gains P20j,** built at the user's word on a branch of its own off
   `main`.
2. **Left out:** Open Once (running an AppImage without installing it);
   AppImageLauncher-style integration of images kept elsewhere; sandboxing
   AppImages; verifying signatures, which almost no AppImage carries.

### The Store is the app for AppImages

3. **The Store's entry declares** `application/vnd.appimage` and
   `application/x-iso9660-appimage`, and `isle setup` gains a step that
   makes it their default in `isle-mimeapps.list`, as `files-folders` does
   for folders. Files then has no AppImage items of its own: Open goes to
   the Store, Open With lists it first.
4. **An installed AppImage opens its app.** `mimeapps::opening` checks
   first whether the file is an image Isle registered in `~/Applications`
   and, if so, opens that entry, so double-click runs it as Spotlight does.
   Programs and scripts still ask with Open With.

### The page read from the file

5. **A file opened in the Store shows an app page built from it,** with
   nothing run: name, icon, summary and categories from its bundled entry,
   the version from `X-AppImage-Version` or its metainfo's latest release,
   update information from its header, description, screenshots, developer
   and licence from its metainfo when it ships one. A line above says where
   it was opened from; no sidebar item is selected.
6. **A note under the header says Isle can't vouch for it:** "From a file,
   not a catalogue: Isle can't say who made it. Like any app you install,
   it runs as you."
7. **Information** lists Version, Size, Updates, Architecture, File, Where,
   and Category and Licence when known.
8. **A file that isn't a readable AppImage** shows its page with a warning
   saying so, and Back to Discover.

### Get, Update and Open

9. **Get installs without a sheet or a password,** since nothing outside
   the home changes. From the home drive the file moves to
   `~/Applications`; from another drive it is copied and the original kept.
   A different app's file of the same name there is not overwritten: the
   new one takes `name 2.AppImage`.
10. **Isle's registration does the rest,** as for any image dropped there:
    executable bit, entry, icon. The Store waits for the entry to appear,
    then the page turns into the installed app's page: Open and Move to
    Trash, as every installed AppImage's page has; Move to Trash leaves the
    page, whose file is gone. No notification;
    `shell.md` Notifications 8 loses "an AppImage installed".
11. **The same app is the same bundled entry.** An installed image whose
    entry has the same stem as the file's is that app. Older: Get becomes
    Update with both versions, and the old file goes to the Trash before
    the new one moves in. The same version: the page shows Open, and the
    file is left where it is. Newer installed: Open, with "A newer version,
    1.0.102, is installed."

### Proof

12. **Tests.** `isle-apps`: reading a type 1 and a type 2 image without
    running it; the same app found by its entry's stem across file names;
    install moving on one filesystem and copying across two; a name clash
    taking ` 2`; an update trashing the old file; `opening` returning the
    registered entry for an installed image and the default for one in
    Downloads. `isle-store`: an `Open` request with a file URI routing to
    the file page; the page's states (Get, Update, Open, newer installed,
    unreadable). `isle-cli`: the setup step's round trip.
    `isle-compositor`: Files opening an installed AppImage launches its
    entry (the `files.rs` harness, beside `a_file_nothing_opens_asks_in_open_with`).
13. **The VM walk** with real input: a downloaded AppImage double-clicked
    in Downloads opens the Store page, Get installs it and it shows in
    Spotlight; an older version then a newer one, the old in the Trash and
    put back; the same file from a USB image copied, not moved; right-click
    Open With lists the Store first; double-click in Applications runs it;
    a renamed non-AppImage `.AppImage` gets the warning; the journal read
    after each.

## The workspace

- `isle-apps`: `appimage.rs` gains `inspect` (the bundled entry, icon,
  metainfo and update information of a file, into a scratch directory),
  `same_app` (an installed image by its entry's stem) and `install` (move
  or copy into `~/Applications`, the clash name, the old version to the
  Trash through `isle-fs`); `mimeapps.rs`'s `opening` checks registration
  first.
- `isle-store`: `main.rs` passes file URIs to the window; `window.rs` a
  `Page::File`; `pages.rs` the page's header, note, Information and button
  states; `data.rs` an `Ask::InstallFile`.
- `data/apps/io.github.alexparlett.Isle.Store.desktop`: `MimeType` and
  `Exec=isle-store %U`.
- `isle-cli`: `setup.rs` gains `store-appimages`.
- `isle-compositor`: the Files test.

## Phases

### 20j.0 · The note and the record

`apps.md` Files 18 and 20 and Store 4 for the file page; `shell.md`
Notifications 8; `state.md`, `roadmap.md`, `progress.md`.

### 20j.1 · Reading and installing in `isle-apps`

`inspect`, `same_app`, `install`, and `opening`'s registration check.
Tests.

### 20j.2 · The Store takes the file

The entry's `MimeType` and `%U`, file URIs routed to `Page::File`, the
setup step. Tests.

### 20j.3 · The page

The header, the note, Information, metainfo when shipped, the button's
states, the unreadable warning, the turn to the installed page. Tests.

### 20j.4 · The walk

Choice 13 in the VM, the journal read after each step.

### 20j.5 · The host and close

Package and install, the user's. With the user: Exiled Exchange 2 moved
back to Downloads and installed from its page; Cairn opened from
Applications. Then `apps.md` confirmed and this sheet's outcome. The
decision is B207.

## Built

20j.0 to 20j.4 are done on `p20j-appimage-install`. The tests of choice 12
pass headless (`isle-apps` 36, `isle-store` 51, `isle-cli` 10, the
compositor's Files suite 50); the Files suite needs `--test-threads=4` or
fewer on the build machine, where two unrelated tests time out under load.

The walk in the VM, with Cairn rebuilt as 1.0 to 1.3:

- 1.0 double-clicked in Downloads opened its page; Get moved it to
  Applications, executable, and the page turned to Open and Move to Trash;
  Spotlight's top hit for "cairn" is the app.
- Right-click Open With lists "Store (default)"; 1.1 opened from there
  showed Update, "1.0 → 1.1 · 1.0 goes to the Trash", and did so.
- 1.0 opened again showed Open with "A newer version, 1.1, is installed.",
  and Open ran 1.1.
- 1.1 double-clicked in Applications ran it; the Store did not start.
- 1.2 opened from `/tmp`, a tmpfs, was copied and the original kept.
- `fake.AppImage` showed the warning; Back went to Discover.
- Move to Trash on the installed file's page trashed it, the entry went,
  and the page left for Discover.
- No panic in the journal.

The walk found two faults, both fixed and tested: an update gave the app a
new entry id (`appimage::sync` registered the new image before forgetting
the old, so the old id was still taken), and the file page stayed on Open
after Move to Trash. A USB image was not used for the copy: the tmpfs is
another filesystem to `rename`, which is what the copy turns on.

## Not in P20j

Open Once. Integrating images outside `~/Applications`. Sandboxing or
signature checks. A catalogue of AppImages beyond those installed.

## Depends on, and feeds

- Needs P14e (the Store's app page and AppImage catalogue), P15 (Files'
  opening and Open With), and the registration in `isle-apps`
  (`appimage::sync`, watched by the compositor).
- Feeds P20g (the audit's Apps line).

## Done when

- `cargo test` passes headless for choice 12.
- Choice 13's walk passes in the VM.
- The host run passes with the user.

## Risks

- An AppImage with no bundled entry has no stem to match by; it is matched
  by file name stripped of its version, and if that fails it installs as a
  new app.
- `unsquashfs` on a large image takes a moment; the page shows the file's
  name and a spinner until the read is done, and the read runs off the
  window's thread.
- Another AppImage tool installed beside Isle (Gear Lever,
  AppImageLauncher) may claim the type; the setup step makes the Store the
  default and Open With still lists the other.
