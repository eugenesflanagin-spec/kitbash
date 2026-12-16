---
title: "kitbash user guide"
subtitle: "A mod manager for Windows games on Linux (Proton, Heroic, Lutris). Version 0.3.0: the complete working reference"
date: "2026-12-16"
---

# How to read this guide

**In plain words:** this is the complete reference for kitbash 0.3.0. Every chapter starts with a short "In plain
words" paragraph. Then come the technical details, the options, and when you would use the feature. You don't need
to read it front to back: chapter 3 (Quick start) gets you going, chapter 5 lists every command, and chapter 7 helps
when something goes wrong.

Conventions used in this guide:

| You see | It means |
|---|---|
| `kitbash scan` | A command you type in a terminal (Konsole, GNOME Terminal and so on). |
| `GAME` | A game, given by its kitbash key (`steam:APPID`), its title, or its program name. See 5.1. |
| `~` | Your home folder, for example `/home/you`. |
| `$ kitbash …` in a grey box | A command and the output it printed, captured on a test setup with a made-up game called "Demo Game" (Steam app id 9999990). Your paths and games will differ. |
| `[exit 1]` | The command's exit status. 0 means it worked; anything else means it stopped with an error. |

The examples use the generic home folder `/home/you` and the PC name `MYPC`.

# 1. What kitbash is

**In plain words:** kitbash installs mods into Windows games that you play on Linux through Steam's Proton, Heroic
or Lutris. It keeps every mod version in one central place, puts a mod into one game at a time, backs up whatever it
replaces, and can put the game back exactly as it was. It also has helpers for the mods that matter most for these
games: OptiScaler, DLSS (Deep Learning Super Sampling) file versions, and community neural rendering plugins for AMD
graphics cards.

## 1.1 What it does

- **Finds your games.** It reads Steam (every library folder), Heroic (Epic, GOG, Amazon and sideloaded games),
  Lutris, and games you add by hand. It marks games that ship DLSS, games that already have OptiScaler, and games with
  anti-cheat.
- **Keeps a store of mod versions.** A *pack* is one version of one mod. Packs live in
  `~/.local/share/kitbash/store/`. One copy of each version exists on disk, however many games use it.
- **Installs and uninstalls.** Files go beside the game's program as links into the store (or as copies). Anything
  replaced is backed up first and put back on uninstall.
- **Handles loader mods.** OptiScaler and similar mods only load when they carry the name of a DLL (Dynamic Link
  Library, a Windows code file) that the game loads anyway, such as `dxgi.dll`. kitbash renames the file and tells
  Wine to use it.
- **Helps with OptiScaler, DLSS versions, launch logs, GOverlay and Mesa driver profiles.**
- **Has a window and a command line.** `kitbash-gui` (the window) and `kitbash` (the command line) share one core,
  so they always agree.

## 1.2 What it never does

- **It ships no third-party binaries and no neural-network weights.** The source code and the releases contain none.
- **AMD and Intel files arrive only inside OptiScaler's archive.** OptiScaler's official release archive, which kitbash downloads only when you ask it to, includes AMD FidelityFX and Intel XeSS DLLs under their own licences; kitbash itself ships none of them. The archive also carries Microsoft DirectX
  runtime files and community helper DLLs (such as fakenvapi), under their own licences.
- **It downloads nothing from NVIDIA.** DLSS files (`nvngx_dlss.dll`, `nvngx_dlssd.dll`, `nvngx_dlssg.dll`) are files
  you already have, for example from a game you own. You import them yourself (`kitbash dlss import`). OptiScaler v10
  nightlies ship a Windows script, `Streamlined_fetcher_windows.bat`, that downloads NVIDIA's Streamline DLLs: kitbash
  leaves it (and any NVIDIA runtime, at any folder depth) out of the packs it builds, fetches and imports from
  GOverlay.
- **It never makes or downloads model files.** The neural rendering plugin needs model files (`CC_*.bin`, the
  network's weights). kitbash only copies model files you already have from a folder you name ("bring your own
  models"). **You are responsible for having the right to use them.** This guide does not explain how to obtain them.
- **About DLSSNR-AMD's package:** `kitbash nr fetch` downloads DLSSNR-AMD's package, which includes its XOR difference files and calibration tables (upstream states they contain none of NVIDIA's weights); kitbash does not copy them into packs, and the weights only exist after your own model step with your own DLL.
- **It never replaces another mod's loader DLL without asking.** If the game folder already has a loader file that
  kitbash didn't put there (`dxgi.dll`, `winmm.dll`, `version.dll` and the other proxy names, `OptiScaler.dll`,
  `OptiScaler.ini`, `nvngx.dll`), install stops unless you add `--force`. Any other game file a pack replaces (for
  example a game's own `vulkan-1.dll`) is not protected that way: kitbash moves it to `.kitbash/backup/` first,
  installs its own, and puts the original back on uninstall. Names are compared without regard to case, as Windows
  and Wine do.
- **It never writes GOverlay's program or OptiScaler folders.** It edits GOverlay's settings files only when you use
  the GOverlay tab, and keeps a dated backup first. For GOverlay's DLSS-NR mode it only writes an export folder that you copy in
  yourself.
- **It never uploads anything.**

## 1.3 Legal notes

- kitbash is Copyright (C) 2026 by Eugene Flanagin and licensed under the MIT License (see chapter 10).
- **Trademarks:** DLSS and NVIDIA are trademarks of NVIDIA Corporation. AMD, Radeon, RDNA (Radeon DNA, AMD's graphics
  architecture), FidelityFX and FSR (FidelityFX Super Resolution) are trademarks of Advanced Micro Devices, Inc.
  Steam and Proton are trademarks of Valve Corporation. kitbash is an independent project. It is not affiliated with
  or endorsed by NVIDIA, AMD, Valve, the OptiScaler project, GOverlay, DLSSNR-AMD, OtterRR or OpenRR.
- **Your files:** whatever NVIDIA, AMD or model files you put into kitbash's store are yours to license. kitbash
  only stores and places them on your own PC.

## 1.4 The OtterRR noncommercial note

OtterRR (the Ray Reconstruction plugin by TheAutomatic, called OpenRR-ASI until December 2026) is **not** open
source. Its own code, tools, parameter packages and release files are under the **PolyForm Noncommercial License
1.0.0**. You may use it for free for **personal, noncommercial** use. Selling it, paid redistribution, paid bundles
and paid setup services are forbidden. The older OpenRR-ASI builds are under the same licence.

- `kitbash nr fetch` downloads OtterRR's official release onto your PC only.
- kitbash never bundles it or passes it on.
- The required notices are in chapter 10.

Upstream OpenRR's own plugin (by OpenNeuralRendering) is a different licence: GPL-3.0-or-later from 0.1.8 (MIT up
to 0.1.7). It is open source.

# 2. Installing kitbash

**In plain words:** kitbash is built from its source code with Rust's `cargo` tool. You need Rust plus a C compiler
for the command line. The window additionally needs the WebKitGTK web view that Tauri (the GUI toolkit) uses. Build
once, copy the two programs into your `PATH`, and you are done.

## 2.1 What you need

| Need | Why | Arch / Manjaro / CachyOS | Debian / Ubuntu | Fedora |
|---|---|---|---|---|
| Rust 1.90 or newer (`cargo`) | builds kitbash | `rustup` or `rust` | `rustup` (from rustup.rs) | `rustup` or `cargo` |
| C compiler and `pkg-config` | the bundled SQLite and native libraries | `base-devel` | `build-essential pkg-config` | `gcc pkgconf-pkg-config` |
| WebKitGTK 4.1 (GUI only) | the window's web view | `webkit2gtk-4.1` | `libwebkit2gtk-4.1-dev` | `webkit2gtk4.1-devel` |
| GTK 3, librsvg (GUI only) | Tauri's window and icons | `gtk3 librsvg` | `libgtk-3-dev librsvg2-dev` | `gtk3-devel librsvg2-devel` |
| `bsdtar` (libarchive) | `nr assemble` unpacks archives with it | `libarchive` | `libarchive-tools` | `bsdtar` |
| `vulkaninfo` (optional) | `nr system` reads Vulkan features | `vulkan-tools` | `vulkan-tools` | `vulkan-tools` |

kitbash brings its own TLS (secure downloads) and 7-Zip code, so it needs no `curl` or `7z` program. Tauri's own
list of Linux prerequisites (tauri.app, "Prerequisites") is the authority if a GUI build complains about a missing
library.

## 2.2 Build from source (any distribution)

```sh
git clone https://github.com/eugenesflanagin-spec/kitbash.git
cd kitbash
cargo build --release          # about 1-3 minutes on a modern PC
cargo test --workspace         # optional: runs the test suite
install -Dm755 target/release/kitbash     ~/.local/bin/kitbash
install -Dm755 target/release/kitbash-gui ~/.local/bin/kitbash-gui
```

- `~/.local/bin` must be on your `PATH`; most desktops add it automatically.
- The tests need `bsdtar` (libarchive) for the archive cases; without it they print `skipped: bsdtar missing (…)`.
  Tests that start an installed drirc Profile Manager run only with `KITBASH_TEST_REAL_DRIRC_MANAGER=1`.
- On a busy or overclocked PC, build gently: `nice -n 19 cargo build --release -j2`.
- No packages for Arch (PKGBUILD), Debian or Fedora are published yet. On every distribution, build from source as
  shown above.

Per distribution, install the build tools first:

```sh
# Arch, Manjaro, CachyOS, Garuda
sudo pacman -S --needed base-devel rustup webkit2gtk-4.1 gtk3 librsvg libarchive vulkan-tools
rustup default stable

# Debian 12+, Ubuntu 22.04+
sudo apt install build-essential pkg-config libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev libarchive-tools vulkan-tools
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh

# Fedora 39+
sudo dnf install gcc pkgconf-pkg-config webkit2gtk4.1-devel gtk3-devel librsvg2-devel bsdtar vulkan-tools rustup
rustup-init
```

To build only the command line (no GUI libraries needed): `cargo build --release -p kitbash-cli`.

## 2.3 Check the version

```text
$ kitbash --version
kitbash 0.3.0
[exit 0]
```

## 2.4 Uninstall kitbash, and where its data lives

1. **Uninstall every mod from your games first:** run `kitbash status`, then `kitbash uninstall GAME` for each game it
   lists. This puts the games' own files back.
2. Remove the programs: `rm ~/.local/bin/kitbash ~/.local/bin/kitbash-gui`.
3. Remove kitbash's data, only if you no longer want your packs:

| Folder | What is in it |
|---|---|
| `~/.local/share/kitbash/` | the pack store, install index, pins, DLSS baselines and profiles, proxy records |
| `~/.config/kitbash/` | your manually added games, download sources, your drirc recipes |
| `~/.cache/kitbash/` | the game list cache and downloads (safe to delete any time) |
| `~/.local/state/kitbash/` | kitbash's log (`manager.log`) |
| `<game folder>/.kitbash/` | per-game install record, backups and files you modified (removed by uninstall when empty) |

All five follow the XDG (freedesktop.org base directory) rules, so `XDG_DATA_HOME` and friends move them.
`KITBASH_HOME=/some/folder` moves all four central folders under one folder (used for tests).

# 3. Quick start: the five things you actually do

**In plain words:** find your games, put a mod into the store, install it into a game, check it, and take it out
again. Each step shows what kitbash prints.

**Step 1: find your games.**

```text
$ kitbash scan
steam:9999990          Demo Game                                nvngx_dlss.dll []
manual:/home/you/Downloads/MyMod/d3d9.dll My Other Game                             []
2 game(s)
[exit 0]
```

Each line shows the game key, the title, the upscaler DLLs the game ships, and anti-cheat (inside `[]`; empty means
none found). `kitbash scan --dlss` lists only games that ship DLSS.

**Step 2: put a mod into the store.**

```text
$ kitbash pack import /home/you/Downloads/MyMod --id mymod --version 1.0 --name My Mod
imported mymod@1.0 (2 files)
launch options: %command%
[exit 0]
```

The folder's files are copied into the store as `mymod@1.0`, which becomes the active version.

**Step 3: install it into a game.**

```text
$ kitbash install steam:9999990 mymod --mode copy
installed mymod@1.0 into /home/you/.local/share/Steam/steamapps/common/Demo Game/Binaries
Steam launch options: %command%
[exit 0]
```

`%command%` means no special Steam launch options are needed. For mods that need a Wine DLL override, kitbash prints
the exact line to paste into Steam (game → Properties → Launch Options), or writes the override into the game's
prefix itself for loader packs.

**Step 4: check what is installed.**

```text
$ kitbash status
steam:9999990          mymod@1.0 (Copy)  /home/you/.local/share/Steam/steamapps/common/Demo Game/Binaries
    %command%
[exit 0]
```

**Step 5: take it out again.**

```text
$ kitbash uninstall steam:9999990
uninstalled from /home/you/.local/share/Steam/steamapps/common/Demo Game/Binaries
[exit 0]
```

The game folder is now exactly as it was before step 3. In the window, steps 3 to 5 are the **Install** and
**Uninstall** buttons on a game in the **Library** tab.

# 4. A tour of the window

**In plain words:** `kitbash-gui` opens one window with a row of tabs. The Library tab lists your games; click one to
install, uninstall and tune mods for it. The other tabs cover the store, setup, DLSS versions, driver profiles,
GOverlay and logs. Everything the window does, the command line can do too (chapter 5).

Start it from your application menu or with `kitbash-gui`. This chapter was written from the program's source code.
Each control lists the internal command it runs, so you can match it with the command line.

The kitbash window has a header with ten tab buttons: **Library, Setup, DLSS versions, DLSS → FSR 4, Driver Profiles, GOverlay, Launch log, Packs, Installed, Log**. Most tabs load their data when you click them. The Library tab loads at startup from the saved game list (`library_cached`), and runs a full scan if no list has been saved yet.

Every result shows up as a *toast*, a small message that pops up for a few seconds (errors are red and stay about 7 seconds). **Very few actions ask "Are you sure?" first.** Uninstall, Remove and Sync start as soon as you click them. kitbash protects you with backups and safety checks instead of dialogs.

**Where kitbash keeps its own files** (standard Linux XDG Base Directory folders, the freedesktop.org layout):

| Folder | What is in it |
|---|---|
| `~/.local/share/kitbash/` | `store/<pack>/<version>/` (one copy of each mod version), `registry.json` (the active version of each pack), `installs.json` (list of game folders kitbash has installed into), `pins.json`, `proxy/`, `dlss-baseline/`, `dlss-state/`, `dlss-profiles.json` |
| `~/.config/kitbash/` | `manual.json` (games you added by hand), `sources.json` (update sources, optional; kitbash only reads it), `drirc-recipes.json` (your own recipes, optional) |
| `~/.cache/kitbash/` | `library.json` (the saved game list), `downloads/` |
| `~/.local/state/kitbash/` | `manager.log` (the Log tab) |
| Inside a game folder | `.kitbash/state.json` (what was installed), `.kitbash/backup/` (the original files), `.kitbash/modified/` (mod files you edited, kept when you uninstall) |

**Environment variables the GUI reads.** Read by the window itself (`main.rs`, commands `startup_game` and `startup_tab`):

| Variable | What it does |
|---|---|
| `KITBASH_SELECT=<game key>` | Selects that game in the Library when the window opens and unticks **Ships DLSS** so the game is visible. Game keys look like `steam:9999990`, `heroic-legendary:<app>`, `lutris:<slug>` or `manual:<path to exe>`. Desktop shortcuts use this. |
| `KITBASH_SELECT=tab:<tab id>` | Opens the window on a tab instead of selecting a game. |
| `KITBASH_TAB=<tab id>` | Opens the window on a tab about 1.5 seconds after startup. Tab ids: `library`, `setup`, `dlssver`, `ngxfsr`, `drirc`, `goverlay`, `launchlog`, `packs`, `installed`, `log`. `goverlay:<sub>` also picks a GOverlay sub-tab (`config`, `env`, `mango`, `opti`). |

Read by kitbash's core library (also used by the command line):

| Variable | What it does |
|---|---|
| `KITBASH_HOME` | Moves all of kitbash's own folders (data, config, cache, state) under this one folder. Meant for testing. |
| `KITBASH_DRIRC` | The drirc file the Driver Profiles tab works on (the default is the manager's own default, `~/.drirc`). |
| `KITBASH_DRIRC_PM` | Full path to `drirc-profile-manager`, if it is not in `~/.local/bin` or on your `PATH`. |
| `NGX_FSR4_LIB` | Where the DLSS → FSR 4 tab looks for the ngx-fsr4 stand-in DLL (dynamic-link library, a Windows library file) (default `/usr/lib/ngx-fsr4`). |

## 4.1 Library

**In plain words:** This tab lists every game kitbash found in Steam, Heroic (Epic, GOG, Amazon and sideloaded games), Lutris, plus games you added by hand. Click a game to see its details on the right. From there you can install a mod pack into it, launch it, or tune OptiScaler for it.

**Top bar and game list**

| Control | What it does | Runs | Changes on disk |
|---|---|---|---|
| `Filter games…` | Shows only the games whose title or key contains the text you type. | (none) | Nothing |
| `Ships DLSS` (ticked by default) | Shows only games that ship an NVIDIA DLSS (Deep Learning Super Sampling) file. | (none) | Nothing |
| `Managed only` | Shows only games that kitbash has installed a pack into. | (none) | Nothing |
| `Add game…` | Opens a file picker so you can choose a game's `.exe`. The title comes from the file name, then kitbash rescans. | `add_game`, `library_scan` | `~/.config/kitbash/manual.json`, `library.json` |
| `Rescan` (shows "Scanning…" while busy) | Scans every launcher again. | `library_scan` | `~/.cache/kitbash/library.json` |
| A game row (list loaded by `library_cached` at startup) | Selects the game. Its chips show the upscaler files, OptiScaler, anti-cheat, and the pack kitbash installed. | (none) | Nothing |

**Game detail pane: before anything is installed.** This shows the Exe, Mod dir, Prefix (the game's Wine/Proton folder), Upscalers, OptiScaler, Anti-cheat and Managed. If no pack is active, the pane says to import one on the Packs tab.

| Control | What it does | Runs | Changes on disk |
|---|---|---|---|
| Pack select | Picks one of the *active* packs. Changing it re-runs the checks below. | `proxy_plan`, `preflight` | Nothing |
| `Install as` select (loader packs only, such as OptiScaler) | Picks the DLL name the loader is installed under. Only free names are listed, and the default is `dxgi.dll`. Shows a note when the default name is taken or the game has no known Wine prefix. | `proxy_plan`, `preflight` | Nothing |
| Preflight warnings (⚠ lines) | Appear automatically. They warn about anti-cheat (a ban risk), an existing loader DLL (another mod), an OptiScaler copy that is already there (for example from GOverlay), or a broken pack layout. | `preflight` | Nothing |
| `copy` | Installs real copies instead of links into the store. Use it for games or anti-tamper software that dislike links. | (used by Install) | (see Install) |
| `Install` / `Install anyway` | Installs the pack. The label becomes "Install anyway" when there are warnings, and then it installs despite them. It still refuses if the store copy fails its hash check or leftover backups are in the way. The toast tells you to set the Steam launch options shown (normal packs), or to start the game and check that it loads (loader packs). | `install_pack` | Game folder: links (or copies) of the pack files. Config files such as `.ini` are always copied. Replaced files are moved to `.kitbash/backup/`, and `.kitbash/state.json` and `installs.json` are written. Loader packs also add the DLL override `<name>=native,builtin` to the prefix's `user.reg` (one-time backup `user.reg.kitbash-orig`) and write `proxy/<game>.json`. |

**Game detail pane: after a pack is installed**

| Control | What it does | Runs | Changes on disk |
|---|---|---|---|
| `Keep this version (Sync leaves this game alone)` | Pins the game to the version installed now, so Sync skips it. Untick to follow the active version again. Toast: "Kept on …" or "Follows the active version again." | `pinned` (reads), `pin_game` | `~/.local/share/kitbash/pins.json` |
| "Loaded as `<name>`" box (loader packs) | Read-only table of the possible DLL names: in use or default, and free, this install, or taken by a file kitbash didn't put there. | `proxy_plan` | Nothing |
| `Steam launch options` + `Copy` (normal packs) | Shows the line to paste into Steam, for example `WINEDLLOVERRIDES="winmm=n,b" %command%`, and copies it. kitbash does **not** put it into Steam for you. | `installs` | Nothing (clipboard only) |
| `Uninstall <pack> & restore originals` | Removes the pack's files and puts the original files back. **No confirmation.** Files you edited are kept aside and listed in the toast. | `uninstall_pack` | Game folder restored from `.kitbash/backup/`. Edited files go to `.kitbash/modified/`. The `user.reg` override goes back to its old value, the `proxy/` record is deleted, and the game is removed from `installs.json`. |

**Launch and open buttons** (always shown)

| Control | What it does | Runs | Changes on disk |
|---|---|---|---|
| `Launch via Steam` / `Heroic` / `Lutris` / `wine` | Starts the game through its launcher. Manual games open their `.exe` with your desktop's Wine handler. | `open` | Nothing |
| `Open mod dir` | Opens the folder kitbash installs into (the folder that holds the exe) in your file manager. | `open` | Nothing |

**OptiScaler panel.** This appears only when the game has an `OptiScaler.ini`. A status line reads `OptiScaler.log`. It shows ✔ with the DLL name from OptiScaler's own "working as" log line, or a note when there is no log or no such line.

| Control | What it does | Runs | Changes on disk |
|---|---|---|---|
| `N recent error line(s)` | Expands the last error lines from OptiScaler.log. | `opti_game` | Nothing |
| Ten common settings | The settings are Upscaler (DirectX 12 / DirectX 11 / Vulkan), Frame generation, Frame generation input, Frame generation output, "Pretend to be an NVIDIA GPU (for DLSS inputs)" (GPU = graphics processing unit, the graphics card), Menu key, Write OptiScaler.log, and Log detail. Each one has a list of the values the ini documents (including `auto` and `✎ Type a value…`) and a text box that holds the real value. Changed fields are highlighted. | (none until saved) | Nothing |
| `All N settings` + `Filter settings…` | Expands every setting, grouped by section, and filters them by name or description. | (none) | Nothing |
| `Save changes` / `Save N changes` | Writes only the changed keys. Toast: restart the game to apply. It refuses if the ini is a link into the store. | `opti_set` | That game's `OptiScaler.ini`, edited in place. No backup copy is made. |
| `Undo changes` | Throws away your unsaved edits and reloads the file. | `opti_game` | Nothing |

**When you'd use it:** Every day. Find a game, install or remove a mod, launch it, or change OptiScaler settings.

## 4.2 Setup

**In plain words:** This is a checklist of the outside programs and files kitbash can use, whether each one is present, and how to get it. Nothing is downloaded until you press a button. Each card has a status chip: "✓ ready", "! check", "✗ missing" or "optional · missing".

| Control | What it does | Runs | Changes on disk |
|---|---|---|---|
| `Re-check` | Checks the whole list again. | `req_check` | Nothing |
| `Copy (Install Steam)`, `Copy (Install GameMode)`, `Copy (Install GOverlay)` | Copies a `sudo pacman -S …` command for you to paste into a terminal. kitbash never runs it. The GameMode card appears only when your launch options use `gamemoderun`. | (none) | Nothing |
| `Steam for Linux`, `GOverlay project` | Opens the project's web page. | `open` | Nothing |
| `Get OptiScaler (GOverlay's build if you have one, else the official GitHub release)` | Uses GOverlay's local edge build first, then its other builds, then the newest official GitHub release. The download is checked against its size and SHA-256 hash (a fingerprint that proves the file is intact), then imported and made active. Shows "Downloading…" while busy. | `req_fetch` | `~/.cache/kitbash/downloads/`, store (`optiscaler/<version>/`), `registry.json` |
| `Import nvngx_dlss.dll…`, `Import nvngx_dlssd.dll…`, `Import nvngx_dlssg.dll…` | Lets you pick a DLSS file you already own (for example from one of your games). It goes into the store under its file version and becomes the active version of its slot. kitbash never downloads NVIDIA files. | `dlss_import` | Store (`nvngx-dlss`, `nvngx-dlssd` or `nvngx-dlssg`), `registry.json` |
| `Scan for games now` (shown when no games have been found) | Scans every launcher. | `req_fetch` (`scan`) | `library.json` |
| `Try again` / `Open download page` (after a failed download) | Retries the download, or opens the official OptiScaler releases page. A plain-words reason and an expandable `Details` section are shown. | `req_fetch`, `req_manual_page`, `open` | As for Get OptiScaler |

**When you'd use it:** On first start, and whenever a feature says something is missing.

## 4.3 DLSS versions

**In plain words:** This tab shows every DLSS file in a game: Super Resolution (SR), Ray Reconstruction (RR) and Frame Generation (FG). It lets you swap in another version from the store, or go back to the game's own files, for side-by-side tests. Before the first swap, kitbash saves a "Baseline" copy of the game's original files. Nothing can be changed while the game is running.

| Control | What it does | Runs | Changes on disk |
|---|---|---|---|
| `Game` select | Picks the game. | `dlss_view` | Nothing |
| `All games` | Also lists games without DLSS. | `dlss_view` | Nothing |
| `Refresh` | Reads the files again. | `dlss_view` | Nothing |
| `Turn off Proton's DLSS upgrade (GOverlay, all games)` | Appears when GOverlay sets `PROTON_DLSS_UPGRADE`, which replaces DLSS files at every launch. Removes that line for all games. | `gov_status`, `gov_set_env` | GOverlay's `bgmod.conf` (dated backup) |
| Per-file select + `Apply` | Puts the chosen version (or Baseline) into that one file. Toast: "`<file>` → `<choice>`." | `dlss_apply` | The game's DLSS file is overwritten. Records `dlss-state/<game>.json` and takes the Baseline first if needed. |
| Per-kind select + `Apply to all SR files` / `RR` / `FG` | Same as above for every file of that kind. Old DLSS 1.x copies are skipped unless you choose Baseline. | `dlss_apply` | As above |
| `Take baseline now` / `Retake baseline` | Saves copies of the game's current DLSS files. Retaking is refused while a swapped version is in place (put Baseline back first). | `dlss_snapshot` | `~/.local/share/kitbash/dlss-baseline/<game>/` |
| Profiles: `Apply` (list loaded by `dlss_profiles`) | Applies a saved set of choices (one each for SR, RR and FG). Kinds the game doesn't have are skipped. "Baseline" is built in. | `dlss_apply_profile` | As for Apply |
| Profiles: `✕` | Deletes that profile. No confirmation. | `dlss_delete_profile` | `dlss-profiles.json` |
| `Profile name, e.g. 310.9.16` + `SR` / `RR` / `FG` selects + `Save profile` | Saves a new profile. Each select offers `(leave)`, `Baseline` or a store version. The name must be 1 to 60 characters. | `dlss_save_profile` | `dlss-profiles.json` |

**When you'd use it:** When you want to compare DLSS versions in a game, or put its original files back.

## 4.4 DLSS → FSR 4

**In plain words:** This tab controls **ngx-fsr4**, a separate tool that stands in for NVIDIA's DLSS runtime and answers a game's DLSS calls with AMD FSR 4 (FidelityFX Super Resolution). kitbash runs the tool's commands and shows its logs. The tool itself makes the changes and keeps the backups. Only Steam games that have a Proton prefix are listed.

| Control | What it does | Runs | Changes on disk |
|---|---|---|---|
| `Game` select (● = enabled) | Picks the game. | `ngx_status`, `ngx_logs` | Nothing |
| `Show games without DLSS` | Lists every Steam game that has a prefix. | `ngx_status` | Nothing |
| `Live log` (ticked) | Re-reads the logs every 2 seconds. | `ngx_logs` | Nothing |
| `Refresh` | Reloads the status and logs. | `ngx_status`, `ngx_logs` | Nothing |
| `Copy` (tool not installed) | Copies the install command for the tool. A link opens its GitHub page. | `open` (link) | Nothing |
| `FSR runtime` select | Picks which FSR 4 runtime DLL to use (4.1.1b by default when it is found). | (used by Enable) | Nothing |
| `Keep OptiScaler for NVIDIA spoofing (recommended)` | Keeps OptiScaler so that the game sees an NVIDIA GPU. OptiScaler's own upscaling is switched off. Grayed out when the game has no OptiScaler. | (used by Enable) | (see Enable) |
| `Enable` | Runs `ngx-fsr4 enable <appid>`. Grayed out when the tool is missing or the game has anti-cheat. | `ngx_enable` | Done by ngx-fsr4: it copies the stand-in and the runtime into the game and prefix, sets a DLSS signature override in the prefix registry, and backs everything up first. After Enable, the card lists every change (exact files not checked in kitbash's code). |
| `Launch with DLSS → FSR 4` | Starts the game through `ngx-fsr4 run`. Use this instead of Steam's Play button, because GOverlay's launcher would rewrite OptiScaler's settings. | `ngx_launch` | `~/.local/share/ngx-fsr4/run-<appid>.log` |
| `Disable (restore everything)` / `Disable` (Enabled games table) | Runs `ngx-fsr4 disable <appid>`, which puts every change back. No confirmation. | `ngx_disable` | Done by ngx-fsr4: restores its backup |

**When you'd use it:** On an AMD graphics card, to run a game's DLSS option as FSR 4.

## 4.5 Driver Profiles

**In plain words:** Mesa (the open-source graphics driver) can apply per-game settings from a file called drirc. This tab shows those profiles and offers ready-made "recipes" (known fixes). kitbash never edits the file itself. Every read and write goes through the separate **drirc Profile Manager** program (not yet published), and a recipe is always shown as a dry-run diff (a before/after comparison) before anything is written.

| Control | What it does | Runs | Changes on disk |
|---|---|---|---|
| `Show System Profiles` (ticked) | Also lists the profiles Mesa ships. Untick it to see only yours ("Mine"). | `drirc_overview` (on load) | Nothing |
| `Refresh` | Asks the manager again. Press it after saving in the manager's own window. | `drirc_overview` | Nothing |
| `Game` select | Picks a game for the two buttons next to it. | (none) | Nothing |
| `Edit In Manager` / `Edit` (table row) | Opens the manager's own window on that game. It runs on its own. | `drirc_open` | Nothing by kitbash (the manager saves your edits) |
| `Open Manager` | Opens the manager's window without picking a game. | `drirc_open` | Nothing by kitbash |
| `Apply Recipe…` (header or row) / `Preview For <game>` (Recipes table) | Opens the recipe panel for that game and makes a dry run. Only recipes that work with your Mesa version are offered. | `drirc_plan` | Nothing |
| Recipe panel: `Recipe` select | Switches to another recipe and makes a new dry run. | `drirc_plan` | Nothing |
| Recipe panel: `Apply` | Writes the change shown in the diff. The manager makes a backup first, and refuses if the file has changed since the preview. | `drirc_apply` | Your drirc file (default `~/.drirc`) and the manager's backup |
| Recipe panel: `Cancel` / `Close` | Closes the panel without writing anything. | (none) | Nothing |

Recipes come from a built-in list, plus `~/.config/kitbash/drirc-recipes.json` if you have one.

**When you'd use it:** When a game needs a known Mesa workaround, such as a rendering glitch with a documented fix.

## 4.6 GOverlay

**In plain words:** GOverlay is an optional launcher tool for MangoHud (an on-screen performance display) and OptiScaler. If it is installed, this tab edits its global settings files in `~/.local/share/goverlay/gameconfig/global/`, keeping a dated backup (`<file>.bak-kitbash-YYYYMMDD`) the first time a file changes each day. Changes take effect at the next game launch, and kitbash works fine without GOverlay.

**Header**

| Control | What it does | Runs | Changes on disk |
|---|---|---|---|
| `Open folder` | Opens GOverlay's global settings folder. | `gov_status`, `open` | Nothing |
| `Copy install command` (not installed) | Copies the install command for your distribution (`pacman`, `apt`, `dnf` or `zypper`). | `install_command` | Nothing |
| `Open Setup` (not installed) | Switches to the Setup tab. | (none) | Nothing |
| Sub-tab buttons `Launch config`, `Environment`, `MangoHud`, `OptiScaler (global)` | Switch between panels. The last two appear only when those files exist. | `gov_status` | Nothing |

**Launch config** (GOverlay's `bgmod.conf`, the `[Config]` section). There is one control per key, and each key has a short help line.

| Control | What it does | Runs | Changes on disk |
|---|---|---|---|
| On/off keys (checkboxes) | Switch GOVERLAY_MANGOHUD, GOVERLAY_OPTISCALER, PRESERVE_INI, OPT_UNMANAGED_INI, GOVERLAY_TWEAKS, gamemode, winedetectionenable and GOVERLAY_LOSSLESS. | (none until saved) | Nothing |
| `OPT_CHANNEL` select | Picks `Stable` or `Edge (nightly)` OptiScaler. | (none) | Nothing |
| `DLL` select | Picks the DLL name OptiScaler is loaded as (dxgi.dll … OptiScaler.asi). | (none) | Nothing |
| Other keys (text or number) | Free values. | (none) | Nothing |
| `Save changes` | Writes the changed keys. Only keys already in the file can be changed. | `gov_set_config` | `bgmod.conf` (dated backup) |

**Environment** (the `[Env]` section: variables GOverlay sets for every game)

| Control | What it does | Runs | Changes on disk |
|---|---|---|---|
| Row checkbox | Untick a row to leave it out when you save. | (none) | Nothing |
| Name / value fields | Edit a variable. A row with no value is a *launch wrapper* (a command the game runs through). If that command is missing, it is marked "not installed", and then every launch fails with exit code 127. | (none) | Nothing |
| `✕` | Removes the row. | (none) | Nothing |
| `NEW_VARIABLE` + `value` + `Add` | Adds a variable. Names with spaces, `=`, `[ ]`, or a leading `#` / `;` are refused. | (none) | Nothing |
| `Save environment` | Replaces the whole `[Env]` section with the ticked rows. | `gov_set_env` | `bgmod.conf` (dated backup) |

**MangoHud**

| Control | What it does | Runs | Changes on disk |
|---|---|---|---|
| Option checkboxes | Turn an option on or off. Off means the line is commented out with `#`. | `gov_mango` (loads) | Nothing |
| Value fields | Change an option's value, where it takes one. | (none) | Nothing |
| `Save changes` | Writes the changed options. | `gov_set_mango` | `MangoHud.conf` (dated backup) |

**OptiScaler (global)**: the OptiScaler.ini that GOverlay copies into games. With PRESERVE_INI on, a game keeps its own copy once that copy exists.

| Control | What it does | Runs | Changes on disk |
|---|---|---|---|
| `Filter settings and descriptions…` | Filters settings by name or help text. | `gov_opti` (loads) | Nothing |
| `Only settings not on auto` | Shows only the settings you have changed. | (none) | Nothing |
| `Expand all` / `Collapse all` | Opens or closes every section. Sections are color-coded by group (upscaling, frame generation, compatibility, display, fixes). | (none) | Nothing |
| Setting chips in a section header | Jump to that setting. | (none) | Nothing |
| Per-setting list + text box | Same control as in the Library OptiScaler panel. | (none) | Nothing |
| `Save changes` / `Save N changes` | Writes the changed settings. | `gov_set_opti` | Global `OptiScaler.ini` (dated backup) |

**When you'd use it:** When you launch games through GOverlay and want to change its settings without editing its files by hand.

## 4.7 Launch log

**In plain words:** This tab shows what happened the last time Steam started a game. It collects Steam's launch steps, the exit code explained in plain words, Proton's log (when PROTON_LOG is on), and the mod logs in the game folder. It only reads. It never changes anything.

| Control | What it does | Runs | Changes on disk |
|---|---|---|---|
| `Game` select (`Whatever Steam launched last` by default) | Picks a Steam game, or follows the last launch. | `launch_log` | Nothing |
| `Live` (ticked) | Refreshes every 2 seconds. | `launch_log` | Nothing |
| `Problems only` | Hides the information lines and keeps warnings and errors. | `launch_log` | Nothing |
| `Launch game` | Starts the selected game through Steam. With "Whatever Steam launched last" selected, it only says "Pick a game first." | `open` | Nothing |
| `Refresh` | Reads the logs again. | `launch_log` | Nothing |
| `N helper processes`, log file sections | Expand to see the exit codes of the helper processes and each log file. Files written during this launch open by themselves. | (none) | Nothing |

**When you'd use it:** When a game won't start or closes at once, for example with exit code 127.

## 4.8 Packs

**In plain words:** A *pack* is one version of a mod (for example one OptiScaler release). kitbash keeps exactly one copy of each version in its store, and games link to it. Only the *active* version of a pack can be installed into games. Moving games to a new active version is done with Sync on the Installed tab.

**Bar and import form**

| Control | What it does | Runs | Changes on disk |
|---|---|---|---|
| `Import pack…` | Shows the import form. | (none) | Nothing |
| `Source` (required) + `Folder…` / `File…` | A folder, a `.zip`, or a single file. The buttons open file pickers. | (none) | Nothing |
| `Id` (required) | Short pack name, using only letters, digits, `.`, `_` and `-`. | (none) | Nothing |
| `Version` (required) | Same allowed characters as Id. The same Id and Version can't be imported twice. | (none) | Nothing |
| `Name` | Display name (Id is used if this is empty). | (none) | Nothing |
| `ABI` (default 1) | Compatibility number (ABI, application binary interface): bump it when the mod's file layout or config format changes. Sync never moves a game across an ABI change; you reinstall by hand instead. | (none) | Nothing |
| `DLL overrides` | DLL names, separated by commas or spaces (`.dll` is dropped). These become the launch options `WINEDLLOVERRIDES="name=n,b" %command%`. | (none) | Nothing |
| `Renames (src=dest, one per line)` | Installs a file under another name, for example `OptiScaler.dll=dxgi.dll`. | (none) | Nothing |
| `Loader file (optional)` | Marks the file that may be installed under any proxy DLL name (as with OptiScaler). It must be a file in the pack. | (none) | Nothing |
| `Notes` | Free text. | (none) | Nothing |
| `Import` | Copies or unpacks the source into the store, hashes every file, and makes this version active. | `pack_import` | `store/<id>/<version>/` (files + `pack.json`), `registry.json` |
| `Cancel` | Hides the form. | (none) | Nothing |

**Updates card**

| Control | What it does | Runs | Changes on disk |
|---|---|---|---|
| `Check for updates` | Checks GOverlay's downloaded OptiScaler builds and the newest GitHub/GitLab releases of the configured sources. Errors (for example when offline) are listed as ⚠. | `updates_check` | Nothing |
| `Get it` / `Make active` | Get it downloads the file (an interrupted download starts over), checks its size and SHA-256 hash, unpacks it, removes installer scripts, imports it and makes it active. Make active only switches to a version already in the store. The list re-checks afterward. Releases that are not newer than the active version show "not newer than the active …" and no button. Download-only inputs for `kitbash nr fetch` are not listed here. | `updates_fetch`, `updates_check` | `~/.cache/kitbash/downloads/`, store, `registry.json` |
| `notes` | Opens the release notes page. | `open` | Nothing |

**OptiScaler builds card** ("OptiScaler from GOverlay"; shown only when GOverlay has downloaded builds, listed by `opti_builds` each time the Packs tab loads)

| Control | What it does | Runs | Changes on disk |
|---|---|---|---|
| `Import` (per channel, edge or stable) | Imports that build as the `optiscaler` pack, with `OptiScaler.dll` marked as the loader, and makes it active. A build that is already in the store is just made active ("in store" chip). | `opti_import` | Store (`optiscaler/<version>/`, hard links where possible), `registry.json` |

**Pack list** (loaded by `packs` at startup, on opening the tab and after every pack action)

| Control | What it does | Runs | Changes on disk |
|---|---|---|---|
| `Activate` (non-active versions) | Makes this version the one new installs use. Toast: use Sync to update games. | `pack_activate` | `registry.json` |
| `Verify` | Re-hashes every file of the version and reports any damaged ones. | `pack_verify` | Nothing |
| `Remove` (non-active versions) | Deletes this version from the store. **No confirmation.** It is refused while any game still uses that version. | `pack_remove` | Deletes `store/<id>/<version>/` |

**When you'd use it:** To add a new mod or a new version of one, to check for updates, or to clean out old versions.

## 4.9 Installed

**In plain words:** This tab lists every game folder kitbash has installed into, which pack and version it holds, whether the files are linked or copied, and the launch options. The Sync button moves all of these games to the active version of their pack in one go.

| Control | What it does | Runs | Changes on disk |
|---|---|---|---|
| `Copy` (each row) | Copies that game's Steam launch options. | `installs` (loads) | Nothing |
| `Sync to active versions` | For each game it does one of these: keeps pinned games as they are, skips games where the ABI changed or a check fails, or removes the old version and installs the active one (same link/copy mode, same DLL name). If the new install fails, the old version is put back. **No confirmation.** The toast lists the result for each game. | `sync_all` | The game folders, `.kitbash/` state and backups, and `installs.json` |

**When you'd use it:** After you activate or download a new pack version.

## 4.10 Log

**In plain words:** This tab shows kitbash's own activity log (the last 300 lines): installs, uninstalls, syncs, imports, setting changes and failed downloads. It loads each time you open the tab.

| Control | What it does | Runs | Changes on disk |
|---|---|---|---|
| `Refresh` | Reloads the last 300 lines and scrolls to the end. | `log_tail` | Nothing (reads `~/.local/state/kitbash/manager.log`) |

**When you'd use it:** To see what kitbash did and when, or to copy an error for a bug report.


# 5. Command reference

**In plain words:** this chapter lists every `kitbash` command and option. For each one you get what it does, the
exact syntax, every option, a real example, what it changes on disk, how to undo it, and the errors you might see.
`kitbash help COMMAND` or `kitbash COMMAND --help` prints the same syntax in the terminal.

## 5.1 Naming a game (GAME)

Wherever a command takes `GAME`, you can give:

- the **game key** from `kitbash scan`: `steam:9999990`, `heroic-legendary:…`, `heroic-gog:…`, `lutris:slug`,
  `manual:/path/to/Game.exe`;
- the game's **title**, for example `"Demo Game"` (quote it when it has spaces);
- for `kitbash drirc`, also the **program name**, for example `Game-Win64-Shipping.exe`.

- An exact key always wins. A title matches regardless of upper and lower case.
  For example, `kitbash install "demo game" mymod --mode copy` finds "Demo Game".
- When several games have the same title, kitbash stops and lists their keys. Use one of those keys.
- If kitbash doesn't know a game yet, run `kitbash scan` first.

Errors you may see:

- `no game with key or title … (run a scan?)`: run `kitbash scan`, or check the spelling.
- `N games are called …; use one of their keys: …`: the title is ambiguous, so give the key.

## 5.2 Games

### kitbash scan

**In plain words:** looks through Steam, Heroic, Lutris and your manually added games and lists them.

```text
kitbash scan [--dlss | --upscaler] [--json]
```

| Option | Meaning |
|---|---|
| `--dlss` | Only games that ship DLSS themselves. |
| `--upscaler` | Only games that ship an upscaler DLL (DLSS, FSR or XeSS, Intel's Xe Super Sampling). |
| `--json` | Print the full game records as JSON (machine-readable), as below. |

```text
$ kitbash scan --json
[
  {
    "key": "steam:9999990",
    "source": "steam",
    "title": "Demo Game",
    "root": "/home/you/.local/share/Steam/steamapps/common/Demo Game",
    "exe": "/home/you/.local/share/Steam/steamapps/common/Demo Game/Binaries/DemoGame.exe",
    "alt_exes": [],
    "prefix": "/home/you/.local/share/Steam/steamapps/compatdata/9999990/pfx",
    "launch": { "kind": "uri", "target": "steam://rungameid/9999990", "via": "Steam" },
    "steam_appid": 9999990,
    "upscalers": [ "nvngx_dlss.dll" ],
    "optiscaler": null,
    "anticheat": [],
    "managed": null
  }, …
```

- **Changes on disk:** writes the game list cache `~/.cache/kitbash/library.json` and log lines. Nothing in games.
- **Undo:** nothing to undo; delete the cache any time.
- **Good to know:**
  - kitbash's own backup folders (`.kitbash/`) are ignored, so a kept or backed-up file never counts as the game's.
  - A Steam library on a drive that isn't mounted is skipped, with a log line.

### kitbash add-game

**In plain words:** adds a game kitbash can't find on its own (for example a game from another launcher).

```text
kitbash add-game TITLE EXE
```

```text
$ kitbash add-game "My Other Game" /home/you/Games/Other/Game.exe
[exit 0]
```

- **Changes on disk:** `~/.config/kitbash/manual.json`, then the game list cache.
- **Undo:** remove its entry from `manual.json` and run `kitbash scan`.
- Its key is `manual:` followed by the exe path.

## 5.3 Packs (the store)

### kitbash pack import

**In plain words:** copies a mod into the store as a new version and makes it the active version.

```text
kitbash pack import SOURCE --id ID --version VERSION [--name NAME] [--abi N] [--override DLL]...
                    [--rename FROM=TO]... [--notes TEXT] [--proxy LOADER]
```

| Option | Meaning |
|---|---|
| `SOURCE` | A folder, a `.zip` file, or a single file. Unpack `.7z`/`.tar` releases first. |
| `--id ID` | The pack's name in the store: letters, digits, `.`, `_` and `-` only. |
| `--version VERSION` | The version label, same characters. One ID can hold many versions. |
| `--name NAME` | A friendly display name. |
| `--abi N` | Compatibility number (default 1). `sync` refuses to move a game to a version with another ABI (Application Binary Interface). Raise it when a new version's files don't work with the old one's settings. |
| `--override DLL` | A Wine DLL override the mod needs (repeatable), e.g. `--override d3d9`. kitbash then prints the launch options to use. |
| `--rename FROM=TO` | Install a file under another name, e.g. `--rename OptiScaler.dll=dxgi.dll`. |
| `--notes TEXT` | Free text kept with the pack. |
| `--proxy LOADER` | Marks a **loader pack**: the named file (e.g. `OptiScaler.dll`) is installed under a proxy DLL name chosen at install time, and the Wine override is written into the game's prefix. |

```text
$ kitbash pack import /home/you/Downloads/OptiScaler_0.9.4 --id optiscaler --version 0.9.4 --name OptiScaler --proxy OptiScaler.dll
imported optiscaler@0.9.4 (2 files)
launch options: %command%
[exit 0]
```

- **Changes on disk:** `~/.local/share/kitbash/store/ID/VERSION/` and `store/registry.json`.
- **Undo:** `kitbash pack remove ID VERSION`.
- **Errors:**
  - `ID@VERSION already in the store`: choose another version label.
  - `pack id must be [A-Za-z0-9._-]`: remove spaces and other characters.
  - `the mod has its own pack.json at the top level…`: kitbash keeps its own record under that name. Put the mod's
    files in a subfolder and import that.
  - `… is a symbolic link; kitbash imports only plain files and folders`: a folder you import may not contain links
    (a zip with one is refused too). Copy the real file in its place.
  - `… has a backslash in its name…`: a file name with `\` (from a Windows zip) would be read as a folder later.
    Rename it, or put it in a real folder.
  - A failed import leaves nothing behind in the store.

### kitbash pack list

```text
$ kitbash pack list
* mymod@1.0  ABI 1  2 files  My Mod
[exit 0]
```

`*` marks the active version of each pack. Reads only.

### kitbash pack activate

**In plain words:** makes another stored version the active one. Games move to it on the next `kitbash sync`.

```text
kitbash pack activate ID VERSION
```

- **Changes on disk:** `store/registry.json`.
- **Undo:** activate the previous version again.

### kitbash pack verify

**In plain words:** checks every file of a stored version against the SHA-256 checksum recorded at import.

```text
$ kitbash pack verify mymod
mymod@1.0: all 2 files OK
[exit 0]
```

Without a version it checks the active one. Reads only. A damaged file is named; re-import that version to repair it.

### kitbash pack remove

**In plain words:** deletes one stored version.

```text
kitbash pack remove ID VERSION
```

- It refuses while any game still uses that version.
- Removing the active version unregisters the pack.
- **Undo:** import it again.

## 5.4 Installing into games

### kitbash install

**In plain words:** puts the active version of a pack into a game, backing up whatever it replaces.

```text
kitbash install GAME PACK [--mode link|copy] [--force] [--as NAME]
```

| Option | Meaning |
|---|---|
| `--mode link` | (default) Files are symbolic links into the store. Config files (`.ini`, `.cfg`, `.json`, …) are always copied, so a game rewriting them can't change the store. |
| `--mode copy` | Real copies. Use it when a game or anti-cheat dislikes links. |
| `--force` | Install despite a warning (anti-cheat, or another OptiScaler already in the game). Replaced files are still backed up. |
| `--as NAME` | For loader packs: the proxy DLL name, e.g. `--as winmm` (`.dll` is added). Default: `dxgi.dll` when it is free. |

```text
$ kitbash install steam:9999990 optiscaler
installed optiscaler into /home/you/.local/share/Steam/steamapps/common/Demo Game/Binaries as dxgi.dll
DLL override dxgi=native,builtin set in /home/you/.local/share/Steam/steamapps/compatdata/9999990/pfx; no launch options needed.
[exit 0]
```

- **Changes on disk:**
  - the game folder;
  - `<game>/.kitbash/state.json` and `.kitbash/backup/`;
  - `~/.local/share/kitbash/installs.json`;
  - for loader packs, also the prefix's `user.reg` (Wine's registry file) and a record in
    `~/.local/share/kitbash/proxy/`.
- **Undo:** `kitbash uninstall GAME`.
- **Errors:**

| Message | Meaning and fix |
|---|---|
| `refusing to install into …: anti-cheat present` | The game has anti-cheat. Don't mod online games. `--force` overrides. |
| `This game already has OptiScaler (probably from GOverlay)…` | Another OptiScaler is in the game folder. Remove it first, or `--force`. |
| `dxgi.dll is taken in …; choose another name (free: …)` | Another file already uses `dxgi.dll` (in any upper/lower case, as Wine sees it). Pick a listed name with `--as`. |
| `… can't be placed: … is a file, not a folder` | The pack needs a folder where the game has a file of that name. Remove or rename that file, or fix the pack. `sync` skips such a version and keeps the old one. |
| `… can't be placed: the game has a folder with that name` | The other way round: a pack file would take the place of a whole game folder. kitbash never does that; fix the pack. |
| `… can't be placed: the game folder has … and … (same name, different case)` | The game folder has two files whose names differ only in upper/lower case; Wine sees only one of them. Remove the one the game doesn't need. |
| `… has no user.reg (start the game once with Proton first)` | The game's Proton prefix doesn't exist yet. Start the game once. |
| `the game is running in …; close it first` | Close the game before installing. |
| `… has no loader file marked; re-import it with --proxy <file>` | `--as` only works for loader packs. |

### kitbash uninstall

**In plain words:** takes a pack out of a game and restores the game's own files byte for byte.

```text
$ kitbash uninstall steam:9999990
uninstalled from /home/you/.local/share/Steam/steamapps/common/Demo Game/Binaries
kept files you modified in .kitbash/modified: OptiScaler.ini
[exit 0]
```

- A copied config file you changed after installing (here `OptiScaler.ini`) is not thrown away: it is moved to
  `<game>/.kitbash/modified/`.
- For loader packs the prefix's DLL override is put back to what it was.
- **Error:** `nothing installed in …`: that game has no kitbash install.

**A game that is no longer in the library** (deleted from Steam, launcher removed): give the folder kitbash installed
into instead of the game.

```text
$ kitbash uninstall --dir "/home/you/.local/share/Steam/steamapps/common/Demo Game/Binaries"
uninstalled mymod2@1.0 from /home/you/.local/share/Steam/steamapps/common/Demo Game/Binaries
[exit 0]
```

kitbash reads that folder's `.kitbash/state.json`, restores the files, and puts the prefix's DLL override back if it set one.

### kitbash status

**In plain words:** lists every game kitbash has installed into, with the pack, mode, folder and launch options.

```text
$ kitbash status
steam:9999990          optiscaler@0.9.4 (Link)  /home/you/.local/share/Steam/steamapps/common/Demo Game/Binaries
    WINEDLLOVERRIDES="dxgi=n,b" %command%
[exit 0]
```

The second line is the launch options a launcher needs if the prefix override is missing (for example for a game
without a known prefix). Reads only.

### kitbash sync

**In plain words:** moves every installed game to the pack versions that are active now. Pinned games stay.

```text
$ kitbash sync
/home/you/.local/share/Steam/steamapps/common/Demo Game/Binaries: 1.0 -> 1.0: up to date
[exit 0]
```

- It refuses a move across ABI numbers.
- Loader packs keep the proxy name they were installed with.
- Config files are replaced with the new version's: your changes to them are kept in `.kitbash/modified/`, and the
  line says so, for example `1 -> 2: updated; kept your edited OptiScaler.ini in .kitbash/modified/ (the new
  version's copies are in place)`. Copy back the settings you want (`kitbash optiscaler set` is the easy way).
- A folder of the old version that something else wrote into (for example a cache file an old plugin wrote into
  `openrr-amd/`) is never deleted. The line ends with `left openrr-amd/ (holds files kitbash didn't place; …)`
  (once, in the sync that leaves it); delete the folder yourself if you don't need it. kitbash still counts it as
  its own, so a later uninstall removes it once it is empty.
- The GUI's Sync button shows the same lines.
- **Undo:** activate the old version and sync again.

### kitbash pin

**In plain words:** keeps one game on the version it has now, so `sync` leaves it alone.

```text
$ kitbash pin steam:9999990
Demo Game is kept on mymod@1.0.
$ kitbash pin steam:9999990 --off
Demo Game follows the active pack version again.
```

**Changes on disk:** `~/.local/share/kitbash/pins.json`.

### kitbash proxy names

**In plain words:** shows which of OptiScaler's file names are free in a game, and which one `install` would use.

```text
$ kitbash proxy names steam:9999990 optiscaler
* dxgi.dll     kitbash
  winmm.dll    free
  version.dll  free
  dbghelp.dll  free
  d3d12.dll    free
  wininet.dll  free
  winhttp.dll  free
[exit 0]
```

- `*` is the name in use by this install, and `>` is the name an install would use now.
- `free` means nothing has that name. `kitbash` means kitbash's own file is there. `taken` means a file kitbash
  didn't put there.
- The list is OptiScaler's own documented set (dxgi, winmm, version, dbghelp, d3d12, wininet, winhttp).
- **If a mod doesn't load under one name:** uninstall, then `install … --as` another name.

## 5.5 Updates

### kitbash updates

**In plain words:** checks each pack's sources for a release newer than the active version; `--fetch PACK` downloads the newest one,
checks its SHA-256, imports it and makes it active.

```text
kitbash updates [--fetch PACK [--allow-unverified]]
```

```text
$ kitbash updates
optiscaler                 GitHub optiscaler/OptiScaler         0.9.5              newer, available
dlssnr-amd-package         GitLab mochizuki0323/DLSSNR-AMD      0.1.1-alpha-hotfix newer, available
otterrr-package            GitHub TheAutomatic/OtterRR          2.0.1              newer, available
openrr-plugin-package      GitHub OpenNeuralRendering/OpenRR    0.2.0              newer, available
optiscaler-nightly-package GitHub optiscaler/OptiScaler-nightly nightly-20261216   newer, available
[exit 0]
```

This capture was taken on 2026-12-16 on a fresh setup with no packs yet.

- **When GitHub rate-limits you,** a line such as `could not check otterrr-package (github): … HTTP 403` takes the
  place of that source's line. GitHub allows about 60 anonymous checks an hour.
- **The status words** at the end of each line:
  - `active`: the release is the version in use;
  - `newer, available`: newer than the active version (or no version is active) and not downloaded yet;
  - `newer, in store`: already downloaded; `--fetch` only makes it active;
  - `not newer`: upstream's newest release is the same as, or older than, the active version. kitbash lists it but
    doesn't offer it.

**The update rule:** a release counts as an update only when its version is newer than the active one.

- Versions are compared part by part, splitting at `.`, `-`, `_`, `+` and between digits and letters.
- Number parts compare as numbers, so `0.10.0` is newer than `0.9.5`, `nightly-20261216` is newer than
  `nightly-20261127`, `0.1.7.1plus6` is newer than `0.1.7.1plus3`, and `0.1.1-alpha-hotfix` is newer than
  `0.1.1-alpha`.
- `--fetch PACK` takes the newest of the newer releases.

**How downloads work:**

- The file is streamed into a temporary file in `~/.cache/kitbash/downloads/`, checked against the size and SHA-256
  the host publishes, and only then renamed to its real name.
- A damaged or interrupted download leaves nothing behind. Run the command again to start over.
- A file already there with the right SHA-256 is reused.
- kitbash waits up to 15 seconds to connect and gives up after 2 minutes without data.
- Only `https://` addresses are used, and a redirect to plain `http://` is refused.
- A download stops as soon as it gets more bytes than the published size. When no size is published, the limit is
  4 GiB.
- Temporary files more than a day old, left by a killed run, are deleted the next time kitbash downloads.
- **No published SHA-256:** some releases don't publish a checksum.
  - `--fetch` then refuses, because the download couldn't be checked.
  - Add `--allow-unverified` only if you trust the source: `kitbash updates --fetch PACK --allow-unverified`.
  - `kitbash nr fetch` never downloads unchecked files.

- **Sources:** GOverlay's downloaded OptiScaler builds (when GOverlay is installed), the official OptiScaler release,
  and the four NR pack inputs used by `kitbash nr fetch` (DLSSNR-AMD, OtterRR, OpenRR's plugin, OptiScaler nightlies).
  The `-package` sources are download-only and are never imported as packs.
- **Which file:** the release file whose name contains the source's filter. Checksum and signature side files
  (`*.sha256`, `.asc`, `.sig` …) are never picked, and a name that ends with the filter wins.
- **An OptiScaler release with the v10 layout** imports the same way as 0.9.x. kitbash drops the installer notes and
  scripts at the top (`!! EXTRACT ALL FILES TO GAME FOLDER !!`, `setup_linux.sh`, `setup_windows.bat`), and at any
  depth every NVIDIA runtime (`nvngx*.dll`, `sl.*`, `nvapi64.dll`) and NVIDIA downloader script
  (`OptiScaler/Streamlined_fetcher_windows.bat`). GOverlay imports and `nr assemble` use the same filter.
  `--fetch` (and `optiscaler import`) prints one `left out: …` line per file it dropped, the GUI shows the list in
  its message, and the `notes` field of the version's `pack.json` in the store keeps it.
- **Changes on disk:** `--fetch` downloads to `~/.cache/kitbash/downloads/`, then imports a new store version.
- **Undo:** `kitbash pack activate ID OLDVERSION`, then `kitbash sync`.
- **Errors:**
  - `HTTP 403`: GitHub allows about 60 anonymous checks an hour. Wait.
  - `the download's SHA-256 is …, expected …` or `got N bytes, expected M bytes`: the download was damaged and has been
    deleted. Try again.
  - `no newer release for PACK than the active version`: nothing to fetch (or the check failed, as shown above).
  - `the source publishes no SHA-256…`: see "No published SHA-256" above.
  - `only https:// downloads are allowed`: a source in your `sources.json` points at a plain-http address.
- **Your own sources:** in `~/.config/kitbash/sources.json` (see 8.4). kitbash only reads the file and uses it
  exactly as written, with one exception: 0.2.0's built-in `openrr-asi-package` entry is read as `otterrr-package`.
  Nothing is added, so a source you remove stays removed. Sources you added yourself are never changed.
- **A `sources.json` with a typo** is reported (`could not check …/sources.json: not valid JSON …`) and no source is
  checked or downloaded until you fix or delete the file. kitbash never rewrites a file it cannot read.

## 5.6 Setup checklist

### kitbash setup

**In plain words:** lists every outside piece kitbash can use, whether you have it, and how to get it.

```text
kitbash setup [--fetch ID]
```

```text
$ kitbash setup
✓ Steam                                            /home/you/.local/share/Steam · 0 custom Proton build(s)
– GOverlay                                         Not installed. Not needed: kitbash installs OptiScaler itself …
      sudo pacman -S goverlay   # Install GOverlay
– OptiScaler                                       Not in kitbash's store yet.
      kitbash setup --fetch optiscaler   # Get OptiScaler (GOverlay's build if you have one, else the official GitHub release)
– DLSS Super Resolution (nvngx_dlss.dll, your own copy) Not in the store. kitbash ships and downloads no NVIDIA files …
      (Import nvngx_dlss.dll…)
✓ Game library                                     2 game(s) found
[exit 0]
```

- **Marks:** `✓` ready, `!` check this, `–` optional and missing, `✗` required and missing.
- **Install commands** match your distribution (read from `/etc/os-release`): `pacman` on Arch, `apt` on Debian and
  Ubuntu, `dnf` on Fedora, `zypper` on openSUSE, and plain advice elsewhere. The capture above is from an Arch system.
- `--fetch optiscaler` downloads and imports OptiScaler, and `--fetch scan` rescans your games. No other downloads
  exist.
- "Import …" items are done with `kitbash dlss import` or in the window's Setup tab.

## 5.7 OptiScaler

**In plain words:** OptiScaler is a community mod that catches a game's DLSS, FSR or XeSS calls and swaps in another
upscaler, frame generation or plugins. These commands import its builds and edit its settings file per game.

### kitbash optiscaler builds / import

```text
kitbash optiscaler builds              # the builds GOverlay has downloaded (edge, stable)
kitbash optiscaler import CHANNEL      # CHANNEL = edge or stable; imported as pack "optiscaler"
```

`builds` prints nothing when GOverlay has no builds. `import` adds a store version (undo: `pack remove`). NVIDIA files
that a build may carry (`nvngx*.dll`, `nvapi64.dll`) are left out.

### kitbash optiscaler ini / set

```text
$ kitbash optiscaler ini steam:9999990 --all
/home/you/.local/share/Steam/steamapps/common/Demo Game/Binaries/OptiScaler.ini
  [Upscalers] Dx12Upscaler=auto
  [Log] LogToFile=auto
  [Plugins] LoadAsiPlugins=auto
  [Plugins] Path=auto
$ kitbash optiscaler set steam:9999990 Log.LogToFile=true Upscalers.Dx12Upscaler=fsr31
saved /home/you/.local/share/Steam/steamapps/common/Demo Game/Binaries/OptiScaler.ini
$ kitbash optiscaler ini steam:9999990
/home/you/.local/share/Steam/steamapps/common/Demo Game/Binaries/OptiScaler.ini
  [Upscalers] Dx12Upscaler=fsr31
  [Log] LogToFile=true
```

- Without `--all`, `ini` shows only settings that are not `auto` (the ones you changed).
- **OptiScaler v10 settings** that matter for plugins: `Plugins.LoadAsiPlugins=true` (load the `.asi` plugins),
  `Plugins.Path` (auto = `OptiScaler\plugins\`) and `Plugins.LateAsiPluginsDelay` (seconds before `-loadlate`
  plugins load; RR plugins must never load late). v10 also adds a `[FlipMeter]` section for its frame generation
  output. The GOverlay tab's ini editor explains each of them.
- `set` takes any number of `Section.Key=value` pairs. Only those lines change; comments and order stay.
- **Undo:** set the value back (usually `auto`).
- **Error:** `… has no OptiScaler.ini`: OptiScaler is not in that game.

### kitbash optiscaler log

```text
$ kitbash optiscaler log steam:9999990
No OptiScaler.log in the game folder (OptiScaler writes it when [Log] LogToFile=true).
```

With a log it prints when the log was written, "OptiScaler loaded as dxgi.dll" (read from OptiScaler's own
"working as" line), and the last error lines. Reads only.

### kitbash plugins

**In plain words:** lists the `.asi` plugins in a game's OptiScaler folder and whether OptiScaler loads them.

```text
$ kitbash plugins steam:9999990 --load-on
Demo Game: [Plugins] LoadAsiPlugins=true
  no .asi plugins
[exit 0]
```

`--load-on` sets `[Plugins] LoadAsiPlugins=true` in the game's `OptiScaler.ini`. To undo it, use
`kitbash optiscaler set GAME Plugins.LoadAsiPlugins=false`.

**Warnings.** kitbash also points out RR plugin problems it can see. Here a game was moved to OtterRR by hand and the
old OpenRR-ASI files were left behind:

```text
$ kitbash plugins "Demo Game"
Demo Game: [Plugins] LoadAsiPlugins=true
  OtterRR.asi  (/home/you/Games/DemoGame/OptiScaler/plugins/OtterRR.asi)
  dlssnr-amd.asi  (/home/you/Games/DemoGame/OptiScaler/plugins/dlssnr-amd.asi)
  openrr-amd.asi  (/home/you/Games/DemoGame/OptiScaler/plugins/openrr-amd.asi)
  warning: more than one RR plugin (OtterRR.asi, openrr-amd.asi): only one may load. Moving to OtterRR, remove openrr-amd.asi, the openrr-amd/ folder and openrr-ngx-host.dll (OtterRR's README)
  warning: OtterRR is here with OpenRR-ASI leftovers (openrr-amd/ or openrr-ngx-host.dll): OtterRR's README says to delete them
[exit 0]
```

- **More than one RR plugin:** only one may load. Delete the one you don't want (moving to OtterRR: delete
  `openrr-amd.asi`, the `openrr-amd/` folder and `openrr-ngx-host.dll`, as OtterRR's README says).
- **An RR plugin named `…-loadlate.asi`:** OptiScaler loads such plugins only after `LateAsiPluginsDelay` seconds,
  too late for an RR plugin. Rename it without `-loadlate`.
- **`LoadAsiPlugins` not `true` while plugins are there:** OptiScaler loads none of them. Use `--load-on`.

## 5.8 DLSS versions

**In plain words:** many games ship NVIDIA's DLSS files. These commands show which versions a game has, keep a copy of
the originals (the *baseline*), and swap in another version **that you imported yourself**, for side-by-side tests.

The three kinds: `sr` = Super Resolution (`nvngx_dlss.dll`), `rr` = Ray Reconstruction (`nvngx_dlssd.dll`),
`fg` = Frame Generation (`nvngx_dlssg.dll`).

### kitbash dlss import

```text
kitbash dlss import FILE...
```

- Puts your own `nvngx_dlss.dll`, `nvngx_dlssd.dll` or `nvngx_dlssg.dll` into the store as packs `nvngx-dlss`,
  `nvngx-dlssd` or `nvngx-dlssg`, under the file's FileVersion. It makes that version active.
- It warns when the file isn't signed, or was changed after it was signed.
- **Error:** `d3d9.dll is not one of nvngx_dlss.dll, nvngx_dlssd.dll, nvngx_dlssg.dll`: only those three names are
  accepted.

### kitbash dlss show / baseline / set

```text
$ kitbash dlss show steam:9999990
sr Binaries/nvngx_dlss.dll                                      ?            error: truncated PE
baseline: not taken yet (taken automatically before the first change)
$ kitbash dlss baseline steam:9999990
baseline taken 2026-12-03 12:55 (1 files)
$ kitbash dlss set steam:9999990 sr baseline
Binaries/nvngx_dlss.dll now ? (baseline)
```

- **About this output:** the test game's file is a stand-in, not a real DLL, so its version shows `?` and its
  signature check says `truncated PE`. A real file shows its version (for example `310.9.16.0`) and `intact`.
- **`show` columns:** kind, path, version, signature check, and which store version it matches.
- **`set GAME KIND VERSION`:** VERSION is `baseline` or a store version. All files of that kind are swapped, except
  DLSS 1.x copies; `--file PATH` swaps one file only.
- **`baseline --force`** retakes the baseline (only when the game itself updated its files).
- **Changes on disk:** the game's DLSS files; `~/.local/share/kitbash/dlss-baseline/` and `dlss-state/`.
- **Undo:** `kitbash dlss set GAME KIND baseline`.
- kitbash refuses while the game is running.
- kitbash's own backups (`.kitbash/`) are never swapped, so `kitbash uninstall` still restores a mod's originals after a
  DLSS swap.

### kitbash dlss profile

```text
kitbash dlss profile                                   # list profiles
kitbash dlss profile NAME --save sr=310.9.16 rr=baseline
kitbash dlss profile NAME --game GAME                  # apply it
```

```text
$ kitbash dlss profile
Baseline: fg=baseline rr=baseline sr=baseline
```

Profiles are kept in `~/.local/share/kitbash/dlss-profiles.json`.

### kitbash verify-sig

**In plain words:** checks whether a Windows DLL or EXE was changed after it was signed (its Authenticode digital
signature).

```text
kitbash verify-sig FILE... [--json]
```

- Each file is reported as intact, modified, unsigned, or not checked, with the signer's name.
- The exit status is 1 if any file was modified.
- This checks integrity only. It does not check whether the signer's certificate is trusted.

## 5.9 Launch log

### kitbash launch-log

**In plain words:** shows what happened the last time Steam started a game (or the game with APPID), with the exit
code explained.

```text
kitbash launch-log [APPID] [--json]
```

```text
$ kitbash launch-log
? (app ?), started ?
=> No game launch found in Steam's log yet. Start a game and this view fills in live.
```

- **Sources:** Steam's own logs, Proton's log `steam-<appid>.log` (when you set `PROTON_LOG=1`), and the game's
  `OptiScaler.log`.
- **Exit codes:** explained in plain words, for example "killed by the system" or "a library is missing".
- Reads only.

## 5.10 GOverlay

### kitbash goverlay

**In plain words:** shows GOverlay's global launch settings as kitbash sees them. GOverlay is an optional overlay
and launch tool; kitbash does not need it.

```text
$ kitbash goverlay
GOverlay isn't installed; kitbash doesn't need it.
```

With GOverlay it lists the settings in `bgmod.conf` and whether its launch wrapper is installed. Editing GOverlay's
settings, MangoHud config and global `OptiScaler.ini` is done in the window's GOverlay tab.

## 5.11 OptiScaler + NR/RR pack (AMD RDNA4 under Proton)

**In plain words:** community plugins add new features to OptiScaler on AMD Radeon RX 9000 cards:

- **DLSSNR-AMD** by mochizuki0323 (MIT): neural rendering (NR) as Vulkan compute.
- A **Ray Reconstruction (RR)** plugin, one per pack:
  - **OtterRR** by TheAutomatic (PolyForm Noncommercial; it was called OpenRR-ASI until December 2026);
  - an older **OpenRR-ASI** build (same author and licence);
  - or upstream **OpenRR**'s own plugin by OpenNeuralRendering (GPL-3.0-or-later).

These commands check your PC, download their official releases, build one store pack from them, and export it for
GOverlay. **Model files and `nvngx_dlssd.dll` are yours to bring** (see 1.2).

kitbash 0.3.0 was checked against the releases current on 2026-12-16:

| Project | Release | File kitbash fetches |
|---|---|---|
| DLSSNR-AMD | 0.1.1-alpha-hotfix (2026-12-07) | `DLSSNR-AMD-Vulkan-Linux-0.1.1-alpha-hotfix-x86_64.tar.gz` |
| OtterRR | 2.0.1 (2026-12-14) | `OtterRR-v2.0.1.zip` |
| OpenRR (plugin) | 0.2.0 (2026-12-09) | `openrr-amd-asi-0.2.0.zip` |
| OptiScaler nightly | 10.0.0-pre1, nightly-20261216 | `OptiScaler_v10.0.0-pre1_20261216_dc0e2a1f.7z` |
| OptiScaler stable | 0.9.5 (2026-11-16) | (through `updates`, not `nr fetch`) |

### kitbash nr system

```text
$ kitbash nr system
[ ok ] RADV (Mesa's AMD Vulkan driver)                in use
[ ok ] Mesa >= 26.2 (Vulkan NR)                       Mesa 27.0.0-devel
[ ok ] Mesa >= 26.3 (OpenRR under Proton)             Mesa 27.0.0-devel
[ ok ] VK_KHR_cooperative_matrix                      exposed
[ ok ] VK_EXT_shader_float8                           exposed
[ ok ] VK_KHR_pipeline_binary                         exposed
[ ok ] RDNA4 GPU (RX 9000)                            AMD Radeon RX 9070 XT (RADV GFX1201)
[MISS] GE-Proton 11-11 or newer (what Mochi tested)   none found in compatibilitytools.d
[ ok ] bsdtar (unpacks .tar.gz/.zip/.7z for `nr assemble`) /usr/bin/bsdtar
```

This capture is from kitbash 0.2.0. In 0.3.0 the Mesa lines read `Mesa >= 26.2 (Vulkan NR)`,
`Mesa >= 26.2.8 (OtterRR under Proton, per its README)` and `Mesa >= 26.3 (OpenRR-ASI 0.1.x and upstream OpenRR under
Proton)`; the rest is unchanged.

- **What it checks:** RADV (Mesa's Vulkan driver for AMD cards), the Mesa version, three Vulkan extensions, an RDNA4
  card, GE-Proton (a community Proton build) and `bsdtar`.
- `MISS` lines tell you what to add. Reads only (it runs `vulkaninfo`).

### kitbash nr fetch

```text
kitbash nr fetch [--pre] [--keep DIR]
```

- **What it downloads:** the newest official DLSSNR-AMD Linux package (GitLab), OtterRR release zip and upstream
  OpenRR's plugin zip (GitHub), and the OptiScaler v10 nightly (GitHub).
- **Checks:** each file against the SHA-256 the host publishes. The `.sha256` files OtterRR publishes next to its zip
  are never the download.
- **Output:** a line `PACKAGE VERSION: PATH` per file:

  ```text
  $ kitbash nr fetch --keep ~/kitbash-downloads
  dlssnr-amd-package 0.1.1-alpha-hotfix: /home/you/.cache/kitbash/downloads/DLSSNR-AMD-Vulkan-Linux-0.1.1-alpha-hotfix-x86_64.tar.gz
      kept as /home/you/kitbash-downloads/DLSSNR-AMD-Vulkan-Linux-0.1.1-alpha-hotfix-x86_64.tar.gz  (sha256 d68af89d679b77299e7554256717c7a66b256a7e439983c9b2631f5022764b13)
  otterrr-package 2.0.1: /home/you/.cache/kitbash/downloads/OtterRR-v2.0.1.zip
      OtterRR is PolyForm Noncommercial 1.0.0: personal, noncommercial use only (see its LICENSE and NOTICE)
      kept as /home/you/kitbash-downloads/OtterRR-v2.0.1.zip  (sha256 d6981b1cbc07afd0d144e3160dc0e5ebbb1745365d89b4138c04888c672da6d7)
  openrr-plugin-package 0.2.0: /home/you/.cache/kitbash/downloads/openrr-amd-asi-0.2.0.zip
      kept as /home/you/kitbash-downloads/openrr-amd-asi-0.2.0.zip  (sha256 8200d60019a560749068e90230a35f9ab49ae70d53225650d22b57f46b7ce33d)
  optiscaler-nightly-package nightly-20261216: /home/you/.cache/kitbash/downloads/OptiScaler_v10.0.0-pre1_20261216_dc0e2a1f.7z
      kept as /home/you/kitbash-downloads/OptiScaler_v10.0.0-pre1_20261216_dc0e2a1f.7z  (sha256 079cad5be7b0c66ad2125cb85c4a84ad7e85c7615cfb07637cfa0b2aa1628938)
  [exit 0]
  ```
- `--pre` also takes prereleases (OtterRR publishes some builds as prereleases). `--keep DIR` also copies each file to
  DIR, which is useful because the download cache (`~/.cache/kitbash/downloads/`) can be cleaned.
- You need only one RR zip per pack: OtterRR **or** OpenRR's plugin. `nr fetch` downloads both so you can choose.
- **OtterRR:** personal, noncommercial use only. `nr fetch` prints that line under every OtterRR download. To stop
  `nr fetch` downloading OtterRR at all, delete the `otterrr-package` entry from your `sources.json` (see 5.5); it
  stays deleted.
- **Errors:** `HTTP 403` (rate limit, wait an hour), or a checksum mismatch (try again).
- **Exit status:** 1 when nothing at all was downloaded (`Error: nothing was downloaded`), so scripts can tell.

### kitbash nr assemble

**In plain words:** builds the game-folder layout from the release files and, if asked, imports it as pack
`optiscaler-nr`.

```text
kitbash nr assemble --mochi PKG --out DIR [--rr ZIP] [--models DIR] [--dlssd FILE] [--optiscaler FILE|DIR]
                    [--lang ZIP] [--wilsjo2] [--import-as VERSION [--activate]]
```

| Option | Meaning |
|---|---|
| `--mochi PKG` | DLSSNR-AMD's Linux release (`.tar.gz` or unpacked folder; 0.0.9, 0.1.0 and 0.1.1 layouts). Required. |
| `--out DIR` | New folder for the result. Must not exist. Required. |
| `--rr ZIP` (also `--openrr ZIP`) | Add one RR plugin release zip: OtterRR (`OtterRR-v*.zip`), an older OpenRR-ASI build (`OpenRR-v*-OptiScaler.zip`) or upstream OpenRR's plugin (`openrr-amd-asi-*.zip`). kitbash tells them apart by their files. |
| `--models DIR` | Your own model files (`CC_*.bin`). Only names the plugin knows are copied. |
| `--dlssd FILE` | Your own `nvngx_dlssd.dll`, in a version the RR plugin reads (see the table below). kitbash checks that the file's Authenticode digest matches its contents and that the signer's name contains "NVIDIA"; it does not check the certificate chain, so this catches a damaged or edited file, not a forged signature. It replaces the game's copy, which kitbash backs up. |
| `--optiscaler FILE\|DIR` | Another OptiScaler v10 build instead of the one bundled with DLSSNR-AMD. |
| `--lang ZIP` | DLSSNR-AMD's language pack (Chinese, Japanese, Korean menus). |
| `--wilsjo2` | Plain NR processing instead of the RenoDX style (the default). |
| `--import-as VERSION` | Also import the result as `optiscaler-nr@VERSION`. The active version stays as it was… |
| `--activate` | …unless you add this. |

**Where each RR plugin's files go**, and which `nvngx_dlssd.dll` versions it reads (the first three parts of the
version count):

| RR plugin | In the game folder | dlssd versions |
|---|---|---|
| OtterRR | `OptiScaler/plugins/OtterRR.asi`, `OtterRR/`, `OtterRR.ini` | 310.9.1, 310.9.16 |
| OpenRR-ASI before 0.1.7.1plus5 | `OptiScaler/plugins/openrr-amd.asi`, `openrr-amd/`, `openrr-amd.ini` | 310.9.1 |
| OpenRR-ASI 0.1.7.1plus5 to 0.1.8plus2 | same | 310.9.1, 310.9.16 |
| upstream OpenRR 0.1.8 | same; its `plugins/` folder goes to `OptiScaler/plugins/`, its `LICENSE` and notices to `OptiScaler/Licenses/OpenRR_*` | 310.9.1, 310.9.16 |
| upstream OpenRR 0.2.0 | same | 310.7.128, 310.9.0, 310.9.1, 310.9.16 |

A real run with DLSSNR-AMD 0.1.1 and OtterRR 2.0.1, no models yet:

```text
$ kitbash nr assemble --mochi ~/kitbash-downloads/DLSSNR-AMD-Vulkan-Linux-0.1.1-alpha-hotfix-x86_64.tar.gz \
      --rr ~/kitbash-downloads/OtterRR-v2.0.1.zip --out ~/packs/nr-otter --import-as nr-otter
- DLSSNR-AMD package layout 1 (compat.json)
- left out of the pack: Streamlined_fetcher_windows.bat (NVIDIA files, or scripts that download NVIDIA's Streamline DLLs; kitbash never fetches NVIDIA files)
- int4 levels: CC_SILVER_AARDWOLD_OPTIMIZED-balanced, CC_SILVER_AARDWOLD_OPTIMIZED-performance, CC_SILVER_AARDWOLD_OPTIMIZED-ultra, CC_SMALL_FP8_OPTIMIZED-ultra, int4
- Mochi's package has no top-level LICENSE; the MIT notice is in its source archive
- vulkan-1.dll (Mochi's forwarder to winevulkan) is in the pack; if the game ships its own vulkan-1.dll, kitbash backs it up and restores it on uninstall
- no NR models in the pack: add your own model files with --models DIR, or NR stays greyed out in NR Control (RR still works)
- OtterRR 2.0.1: Ray Reconstruction when the game asks for DLSS RR and has nvngx_dlssd.dll 310.9.1 or 310.9.16 (your own copy; kitbash never ships it)
- OtterRR is PolyForm Noncommercial 1.0.0: personal, noncommercial use only; its required notices are in OtterRR/OtterRR_NOTICE.txt
Assembled in /home/you/packs/nr-otter
Imported optiscaler-nr@nr-otter (1638 files).
It is now the active version. Install with: kitbash install GAME optiscaler-nr
[exit 0]
```

- **Output:** one `- note` line per finding, then `Assembled in DIR`, and with `--import-as`,
  `Imported optiscaler-nr@VERSION (N files).`
- **DLSSNR-AMD 0.1.1** carries a `compat.json` that names its layout. kitbash knows layout 1 and refuses a package that
  names a newer one (update kitbash, or use an older package). It copies `OptiScaler_SOURCE.txt` (where to get the
  source of the bundled OptiScaler) into `OptiScaler/Licenses/`.
- **Upstream OpenRR's zip** has its own `SHA256SUMS.txt`. kitbash checks every file listed there before using it
  (`- 432 files of the RR zip match its own SHA256SUMS.txt`). A zip without one gets a note that its files were not
  checked. Files the list does not name are still copied: the list sits in the same zip, so it guards against damage,
  not tampering.
- **Which RR plugin:** kitbash writes what it put in the pack to `OptiScaler/Licenses/RR-PLUGIN.txt` (kind, version,
  licence, project page, source zip and its SHA-256). `nr pack-info` reads it, so it always agrees with `nr assemble`.
- **Safety:**
  - It refuses NVIDIA runtime files inside downloaded archives, and a zip with two RR plugins.
  - It leaves out every NVIDIA downloader script (such as OptiScaler's `Streamlined_fetcher_windows.bat`) from any input, at any depth, and names each one it left out.
  - It names unknown folders in the package, and never runs anything from the archives.
  - It unpacks every archive (zips too) into its own staging folder first, then checks it: one with a symlink or a `..` name
    is refused and the staging folder deleted. An absolute name in a tar is unpacked inside the staging folder
    (bsdtar strips the leading `/`). Nothing is written outside it.
- **Changes on disk:** DIR, and with `--import-as`, the store. While it works it unpacks into its own
  `.DIR.kitbash-unpack-<number>` folder beside DIR and deletes it at the end. `--import-as` without `--activate`
  leaves the active version as it was throughout.
- **Undo:** delete DIR; `kitbash pack remove optiscaler-nr VERSION`.

### kitbash nr pack-info

```text
$ kitbash nr pack-info ~/packs/nr-otter
/home/you/packs/nr-otter  (/home/you/packs/nr-otter)
  OptiScaler   10.0.0.1
  NR plugin    dlssnr-amd.asi
  RR plugin    OtterRR 2.0.1
  RR licence   PolyForm-Noncommercial-1.0.0 (personal, noncommercial use only)
  nvngx_dlssd  not in the pack: the game's own must be 310.9.1 or 310.9.16
  starts with  CC_SMALL_FP8
  [MISS] CC_SMALL_FP8                   no CC_SMALL_FP8.bin: add your own copy (nr assemble --models DIR); greyed out in game without it
  [MISS] CC_SMALL_FP8_OPTIMIZED         no CC_SMALL_FP8_OPTIMIZED.bin: add your own copy (nr assemble --models DIR); greyed out in game without it; no CC_SMALL_FP8_OPTIMIZED_INT4.bin: its int4 levels fall back to a slower one
  [MISS] CC_SILVER_AARDWOLD             no CC_SILVER_AARDWOLD.bin: add your own copy (nr assemble --models DIR); greyed out in game without it
  [MISS] CC_SILVER_AARDWOLD_OPTIMIZED   no CC_SILVER_AARDWOLD_OPTIMIZED.bin: add your own copy (nr assemble --models DIR); greyed out in game without it; no CC_SILVER_AARDWOLD_OPTIMIZED_INT4.bin: its int4 levels fall back to a slower one
  warning: dlssnr-amd.ini starts with CC_SMALL_FP8, which can't run: no CC_SMALL_FP8.bin: add your own copy (nr assemble --models DIR); greyed out in game without it
  warning: greyed out in game (no weights): CC_SMALL_FP8, CC_SMALL_FP8_OPTIMIZED, CC_SILVER_AARDWOLD, CC_SILVER_AARDWOLD_OPTIMIZED
[exit 0]
```

- **PACK** is `optiscaler-nr@VERSION`, a VERSION, or a folder. `--json` prints the same as JSON (fields `optiscaler`,
  `nr`, `rr` = `otterrr`/`openrr-asi`/`openrr`, `openrr` = the RR plugin's version, `rr_licence`, `dlssd`,
  `dlssd_ok_for_openrr`,
  `start_model`, `networks`, `warnings`).
- **What it shows:** the OptiScaler version, the NR plugin, the RR plugin (kind, version and licence), the `nvngx_dlssd.dll`
  versions that plugin reads, and for every network the pack's `dlssnr-amd.ini` offers, whether its model file is
  there.
- **Which RR plugin** comes from `OptiScaler/Licenses/RR-PLUGIN.txt`. A pack built by kitbash 0.2.0 has none; then
  an `openrr-amd.asi` with OpenRR's licence files (`OptiScaler/Licenses/OpenRR_*`) is upstream OpenRR's, and one
  without is OpenRR-ASI.
- **Warnings** include two RR plugins in one pack, an RR plugin renamed to load late, a plugin without its data
  folder, a `nvngx_dlssd.dll` the plugin doesn't read, and `LoadAsiPlugins` not `true`.
- Reads only.

### kitbash nr export-goverlay

```text
$ kitbash nr export-goverlay ~/packs/nr-otter ~/goverlay-export
- the pack's dlssnr-amd.ini is in ini/dlssnr-amd-optiscaler-renodx.ini; GOverlay's global dlssnr-amd.ini (with your tuning) is not touched
- OtterRR is not in the export: GOverlay's DLSS-NR mode (2.1) deploys no RR plugin data (OtterRR/, OtterRR.ini); install the pack with kitbash instead, or add the plugin by hand as its README says
- 1136 files; NVIDIA DLLs, fakenvapi and goverlay.vars are not part of the export (GOverlay's own stay)
- warning: dlssnr-amd.ini starts with CC_SMALL_FP8, which can't run: no CC_SMALL_FP8.bin: add your own copy (nr assemble --models DIR); greyed out in game without it
- warning: greyed out in game (no weights): CC_SMALL_FP8, CC_SMALL_FP8_OPTIMIZED, CC_SILVER_AARDWOLD, CC_SILVER_AARDWOLD_OPTIMIZED
Exported to /home/you/goverlay-export. Read /home/you/goverlay-export/EXPORT.txt for the manual copy steps.
[exit 0]
```

- **What it writes:** `dlss-nr-rdna4/`, `dlss-nr-models/` and `EXPORT.txt` (the copy steps plus the SHA-256 of every
  file), in the layout GOverlay's DLSS-NR mode reads.
- **No RR plugin:** GOverlay 2.1's DLSS-NR mode copies OptiScaler's folder into games, but none of an RR plugin's data
  folder or ini. A plugin without its data can't load its kernels, so kitbash leaves the RR plugin out of the export
  (kitbash 0.2.0 still exported OpenRR-ASI's plugin and an `openrr-shared/` folder that nothing in GOverlay reads). For
  RR, install the pack with kitbash (`kitbash install GAME optiscaler-nr`).
- **Safety:** it refuses any target inside `~/.local/share/goverlay`, even through `..` or links, and never includes
  NVIDIA files.
- **Undo:** delete the export folder.

## 5.12 Driver profiles (Mesa drirc)

**In plain words:** Mesa, the open-source graphics driver, can change its behavior for one particular game. These
per-game settings live in *drirc* files: Mesa's own in `/usr/share/drirc.d/`, and yours in `~/.drirc`.

- kitbash never edits those files itself. Every read and write goes through **drirc Profile Manager**, a separate
  program by the same author that is **not yet published**. It checks each change and makes a backup first.
- Without drirc Profile Manager every `drirc` command stops with the "not installed" message below.

```text
$ kitbash drirc list
Error: drirc Profile Manager is not installed. kitbash looked for /home/you/.local/bin/drirc-profile-manager and for
`drirc-profile-manager` on PATH. It is a separate program (not yet published); install it, or point KITBASH_DRIRC_PM at its
launcher
[exit 1]
```

| Command | What it does |
|---|---|
| `kitbash drirc list [--exe NAME] [--all]` | Your profiles; `--all` adds Mesa's for games kitbash knows. |
| `kitbash drirc show GAME [--driver D]` | Every profile that applies and what ends up in effect. D = radv, radeonsi, zink or all. |
| `kitbash drirc set GAME OPTION VALUE [--driver radv] [--match-key K] [--dry-run]` | Set one option in the game's own profile. The diff is printed; a backup is made first. |
| `kitbash drirc unset GAME [OPTION] [--all] [--driver radv] [--match-key K] [--dry-run]` | Remove one option, or the whole profile with `--all`. |
| `kitbash drirc open [GAME]` | Open drirc Profile Manager's own window, on GAME if given. |
| `kitbash drirc recipes` | Known fixes, and whether your Mesa has their options. |
| `kitbash drirc apply-recipe RECIPE GAME [--yes]` | Show a recipe's diff. With `--yes`, write it. |

- `--drirc PATH` (or the `KITBASH_DRIRC` variable) works on another file, for example a test copy.
- `--match-key`:
  - `executable` (default) matches the program file name;
  - `application_name_match` matches the Vulkan application name, which Proton's DXVK/VKD3D-Proton set to the program
    name;
  - `executable_regexp` matches a pattern.
- **Built-in recipe `rdna4-glass-flicker`:**
  - It sets `radv_flush_inv_db_on_dst_access=true` for two Unreal Engine 4 ray-tracing benchmarks that flicker on
    glass (Mesa issue 15005).
  - That option only exists in Mesa builds that carry the matching patch, so kitbash offers the recipe only when your
    Mesa has it.
- **Your own recipes:** in `~/.config/kitbash/drirc-recipes.json` (see 8.4).
- **Undo:** `kitbash drirc unset …`, or restore from the manager's backups.

## 5.13 kitbash log

```text
$ kitbash log 5
2026-12-03 17:55:29Z store: imported mymod@1.0 (ABI 1, 2 files) into /home/you/.local/share/kitbash/store/mymod/1.0
2026-12-03 17:55:29Z store: registered mymod@1.0 (ABI 1) as active
2026-12-03 17:55:29Z install: mymod@1.0 -> /home/you/.local/share/Steam/steamapps/common/Demo Game/Binaries (Copy, 2 files, 0 backed up)
2026-12-03 17:55:29Z sync: /home/you/.local/share/Steam/steamapps/common/Demo Game/Binaries 1.0 -> 1.0: up to date
2026-12-03 17:55:29Z uninstall: mymod@1.0 removed from /home/you/.local/share/Steam/steamapps/common/Demo Game/Binaries
```

- `kitbash log [LINES]` shows the last LINES lines (default 40) of `~/.local/state/kitbash/manager.log`.
- Every change kitbash makes is written there with a UTC timestamp.

# 6. Workflows

**In plain words:** step-by-step recipes for the jobs people actually do, built from the commands in chapter 5. Each
one ends with how to undo it.

## 6.1 Your first DLSS swap

**When you'd use it:** to compare two DLSS versions in a game that ships DLSS, using a `nvngx_dlss.dll` you already
have from another game you own.

1. `kitbash scan --dlss`. Pick the game's key.
2. `kitbash dlss import ~/my-dlls/nvngx_dlss.dll`. Note the version it prints, for example `310.9.16.0`.
3. `kitbash dlss show GAME`. This shows the game's own version. The baseline is taken automatically before the first
   change.
4. Close the game, then run `kitbash dlss set GAME sr 310.9.16.0`.
5. Start the game and compare.
6. **Undo:** `kitbash dlss set GAME sr baseline`.

## 6.2 OptiScaler into a game

**When you'd use it:** to use OptiScaler in a game that has no OptiScaler yet (no GOverlay copy).

1. Get OptiScaler into the store, in one of three ways:
   - `kitbash setup --fetch optiscaler`;
   - `kitbash optiscaler import edge` (with GOverlay);
   - unpack an official release and import it with `kitbash pack import FOLDER --id optiscaler --version V --proxy OptiScaler.dll`.
2. `kitbash proxy names GAME optiscaler` shows which names are free.
3. `kitbash install GAME optiscaler` installs it as `dxgi.dll`. Add `--as winmm` to use another name.
4. `kitbash optiscaler set GAME Log.LogToFile=true`.
5. Start the game, enable an upscaler in its settings, and press **Insert** for OptiScaler's menu.
6. `kitbash optiscaler log GAME` should say "OptiScaler loaded as dxgi.dll". If it doesn't, uninstall and install
   with another `--as` name.
7. **Undo:** `kitbash uninstall GAME`.

## 6.3 Building the NR/RR pack and exporting it for GOverlay

**When you'd use it:** you have an RDNA4 card and want the DLSSNR-AMD plugin and an RR plugin (OtterRR in this
example), either installed by kitbash or (NR only) deployed by GOverlay.

1. `kitbash nr system`. Fix any `MISS` line first.
2. `kitbash nr fetch --keep ~/kitbash-downloads` (noncommercial use only for OtterRR).
3. Have your own model files ready in a folder, for example `~/my-models`.
4. Build the pack:

   ```sh
   kitbash nr assemble --mochi ~/kitbash-downloads/DLSSNR-AMD-Vulkan-Linux-VERSION-x86_64.tar.gz \
      --rr ~/kitbash-downloads/OtterRR-vVERSION.zip --models ~/my-models \
      --out ~/kitbash-packs/nr-1 --import-as nr-1 --activate
   ```

5. `kitbash nr pack-info optiscaler-nr@nr-1`. Every network you want should say `ok`, and the `nvngx_dlssd` line
   tells you which `nvngx_dlssd.dll` versions the RR plugin reads. The game's own copy must be one of them; if it
   isn't, rebuild with `--dlssd` and your own copy.
6. Then either:
   - **kitbash installs it:** `kitbash install GAME optiscaler-nr`. In-game, press the plugin's menu key (End).
     `kitbash plugins GAME` then lists both plugins and warns about leftovers.
   - **GOverlay deploys it (NR only):** `kitbash nr export-goverlay nr-1 ~/goverlay-export`, then follow `EXPORT.txt`
     with GOverlay closed. The RR plugin is not part of the export (see 5.11).
7. **Moving a game from OpenRR-ASI to OtterRR:** build a new pack with the OtterRR zip, `kitbash pack activate
   optiscaler-nr NEWVERSION`, then `kitbash sync`. Sync removes the old pack's files (`openrr-amd.asi`, `openrr-amd/`,
   `openrr-amd.ini`) and puts OtterRR's in. Delete an `openrr-ngx-host.dll` you placed by hand yourself.
8. **Undo:**
   - kitbash install: `kitbash uninstall GAME`.
   - GOverlay route: put back the `.bak` folders that `EXPORT.txt` tells you to make.

Don't use both routes on one game: GOverlay's launcher copies its own OptiScaler over kitbash's at every start.

## 6.4 Pinning and syncing

**When you'd use it:** a new mod version is out, but one game must stay on the old one.

1. `kitbash pack import NEW --id mymod --version 2.0` makes 2.0 active.
2. `kitbash pin GAME-THAT-STAYS`.
3. `kitbash sync` moves every other game to 2.0.
4. **Undo:** `kitbash pin GAME --off`. To go back entirely: `kitbash pack activate mymod 1.0` and `kitbash sync`.

## 6.5 Checking for updates

1. `kitbash updates` lists, for each source, its newest release and whether it is newer than the active version.
2. `kitbash updates --fetch optiscaler` downloads, checks and activates it.
3. `kitbash sync` moves your games to it.
4. **Undo:** `kitbash pack activate optiscaler OLD` and `kitbash sync`.

## 6.6 Uninstalling cleanly

1. `kitbash status` lists every game with a kitbash install.
2. Run `kitbash uninstall GAME` for each game. Close the game first.
3. Check each game folder's `.kitbash/modified/` for settings files you had changed; keep what you want.
4. Then remove kitbash itself (2.4).

## 6.7 Moving to a new PC

1. On the old PC, uninstall from every game (6.6), or note `kitbash status`.
2. Copy `~/.local/share/kitbash/` (the store, pins, profiles) and `~/.config/kitbash/` (manual games, sources,
   recipes) to the new PC.
3. Install kitbash on the new PC (chapter 2) and run `kitbash scan`.
4. Install packs into games again with `kitbash install`. Old install records point at the old PC's game folders, so
   install fresh rather than syncing them.
5. Your own DLSS files and model files are in the store, so check that you may use them on the new PC.

# 7. Troubleshooting

**In plain words:** find your symptom in the table, then try the fix. If that doesn't help, collect the logs listed
in 7.3 for a bug report.

## 7.1 Symptom, cause, fix

| Symptom | Likely cause | Fix |
|---|---|---|
| `no game with key or title … (run a scan?)` | kitbash hasn't seen the game yet, or the title is spelled differently | `kitbash scan`; use the key from its list. |
| `N games are called …; use one of their keys` | Two games share a title | Use one of the keys listed. |
| `… is damaged; fix or remove it` (registry.json) | The store's list of active versions can't be read | Fix the file, or remove it and `kitbash pack activate` each pack again. |
| A game is missing from `scan` | Its Steam library drive isn't mounted, or it's from another launcher | Mount the drive, or `kitbash add-game TITLE EXE`. |
| Install refused: anti-cheat | The game ships anti-cheat | Don't mod online games. `--force` if it's offline only. |
| Install refused: already has OptiScaler | Another OptiScaler is in the folder (often GOverlay's) | Remove that copy first, or use GOverlay's route. |
| Install refused: `dxgi.dll is taken` | Another mod or ReShade uses `dxgi.dll` | `kitbash proxy names GAME PACK`, then `--as` a free name. |
| `has no user.reg (start the game once with Proton first)` | The Proton prefix doesn't exist yet | Start the game once, quit, try again. |
| OptiScaler's menu doesn't appear | It didn't load under this name | Turn on `Log.LogToFile`, check `optiscaler log`, reinstall with another `--as`. |
| OptiScaler loads but no upscaler works | The game's upscaler is off | Turn on DLSS, FSR or XeSS in the game's own settings. |
| NR networks greyed out in game | Model files missing from the pack | `kitbash nr pack-info`; rebuild with `--models`. |
| No RR in game; `OtterRR.log` says `nvngx_dlssd.dll` is missing or unsupported | The game's `nvngx_dlssd.dll` is a version the RR plugin doesn't read | `kitbash nr pack-info` shows the versions; rebuild with `--dlssd` and your own copy. |
| `kitbash plugins` warns `more than one RR plugin` | OtterRR and OpenRR-ASI are both in the game | Delete `openrr-amd.asi`, `openrr-amd/` and `openrr-ngx-host.dll` (or move games with `sync`, see 6.3). |
| `nr assemble`: `… says layoutSchema N in compat.json` | A DLSSNR-AMD package newer than this kitbash | Update kitbash, or use an older package. |
| `nr assemble`: `… does not match the zip's own SHA256SUMS.txt` | The OpenRR zip is damaged or was changed | Download it again (`kitbash nr fetch`). |
| Mod disappears after each start | GOverlay's launcher copies its own OptiScaler over it | Remove GOverlay's launch line for that game, or use the export route. |
| `HTTP 403` on updates or fetch | GitHub's anonymous rate limit (about 60 per hour) | Wait an hour. |
| Download checksum or size doesn't match | Damaged or interrupted download (nothing is kept) | Run it again; it starts over. |
| `drirc Profile Manager is not installed` | The separate program (not yet published) isn't installed | Install it when it is available, or set `KITBASH_DRIRC_PM`. |
| `sync` says ABI changed | The new version is marked incompatible | Uninstall and install fresh. |
| The window shows a blank page | WebKitGTK problem (graphics driver or sandbox) | Run `kitbash-gui` from a terminal and read the messages; a common WebKitGTK workaround is `WEBKIT_DISABLE_DMABUF_RENDERER=1 kitbash-gui`. |

## 7.2 FAQ

**Does kitbash work without GOverlay?** Yes. GOverlay is optional.

**Does it work with Heroic and Lutris games?**

- Yes for installing.
- The automatic prefix override needs a known Wine prefix. When kitbash doesn't know one, it prints the launch
  options or `WINEDLLOVERRIDES` value to set in the launcher instead.

**Link or copy mode?** Link saves disk space and is the default. Use copy for games that refuse links.

**Will a game update break my install?**

- A game update may overwrite or remove kitbash's files.
- Uninstall and install again to put them back.
- Retake the DLSS baseline (`dlss baseline --force`) after a game updates its DLSS files.

**Can I use kitbash and GOverlay's OptiScaler in the same game?** No. Two OptiScalers in one game cause crashes. Pick
one.

**Where do I get model files or NVIDIA DLLs?** kitbash doesn't provide them and this guide doesn't explain it. Use
copies you are entitled to use.

**Is anything sent over the internet?**

- Only the downloads you ask for (`setup --fetch`, `updates`, `nr fetch`) go to GitHub and GitLab.
- Nothing is uploaded.

## 7.3 Collecting logs for a bug report

1. `kitbash --version`.
2. `kitbash log 200 > kitbash-log.txt`.
3. `kitbash status` and, for the game, `kitbash scan --json` (only that game's record).
4. The game's `OptiScaler.log` (turn on `Log.LogToFile` first), and `dlssnr-amd.log` / `OtterRR.log` /
   `openrr-amd.log` if you use the NR/RR pack. All of these sit beside the game's program.
5. `kitbash launch-log APPID` after a failed start or a crash.
6. **Before you post:** replace your user name, home path and PC name with placeholders such as `you` and `MYPC`.

**Security problems** go privately to the address in `SECURITY.md`, not into a public issue.

# 8. Safety, backups, files and settings

**In plain words:** kitbash backs up before it changes anything and can undo every change it makes. This chapter
lists the rules it follows, where every file lives, and the settings files you may edit by hand.

## 8.1 Safety rules

- **Backups first.** Every file kitbash replaces goes to `<game>/.kitbash/backup/` first, and uninstall restores it.
- **Never another mod's loader.** A proxy DLL kitbash didn't install is never replaced without `--force`.
- **One OptiScaler per game.**
- **No changes while a game runs.** DLSS swaps and prefix (Wine registry) edits refuse while the game is running.
  Close the game before installing or uninstalling anything.
- **No online games with anti-cheat.**
- **Download only from the original projects.** Avoid repacks and "all-in-one" packages that bundle NVIDIA DLLs or
  model files.
- **Don't run a mod's own install script in a game folder that kitbash manages.** Such scripts often overwrite
  `dxgi.dll` without a backup.
- **Keep your own backup of save games.**

## 8.2 What each change touches and how to undo it

| Change | Files touched | Undo |
|---|---|---|
| `pack import` / `updates --fetch` / `nr assemble --import-as` | store, `registry.json` | `pack remove` |
| `install` | game folder, `.kitbash/`, `installs.json`, prefix `user.reg` (loader packs) | `uninstall` |
| `sync` | game folders | `pack activate OLD` + `sync` |
| `pin` | `pins.json` | `pin --off` |
| `optiscaler set`, `plugins --load-on` | game's `OptiScaler.ini` | set the old value |
| `dlss set` | game's DLSS files, `dlss-state/` | `dlss set GAME KIND baseline` |
| `drirc set` / `apply-recipe --yes` | `~/.drirc` (via drirc Profile Manager, with backup) | `drirc unset` |

## 8.3 Where things are

| What | Where |
|---|---|
| Pack store | `~/.local/share/kitbash/store/<pack>/<version>/` |
| Active versions | `~/.local/share/kitbash/store/registry.json` |
| Install index | `~/.local/share/kitbash/installs.json` |
| Pins | `~/.local/share/kitbash/pins.json` |
| Proxy install records | `~/.local/share/kitbash/proxy/<game>.json` |
| DLSS baselines, state, profiles | `~/.local/share/kitbash/dlss-baseline/`, `dlss-state/`, `dlss-profiles.json` |
| Lock file | `~/.local/share/kitbash/kitbash.lock` |
| Game list cache | `~/.cache/kitbash/library.json` |
| Downloads | `~/.cache/kitbash/downloads/` |
| Manually added games | `~/.config/kitbash/manual.json` |
| Update sources | `~/.config/kitbash/sources.json` (read only; see below) |
| Your drirc recipes | `~/.config/kitbash/drirc-recipes.json` |
| kitbash's log | `~/.local/state/kitbash/manager.log` |
| Per-game record, backups, kept files | `<game folder>/.kitbash/state.json`, `backup/`, `modified/` |
| Game-side logs | `OptiScaler.log`, `dlssnr-amd.log`, `OtterRR.log` or `openrr-amd.log` beside the game's program |

## 8.4 Settings files and environment variables

**`~/.config/kitbash/sources.json`:** a list of update sources. Each source has these fields:

| Field | Meaning |
|---|---|
| `pack` | the pack ID it updates |
| `kind` | `goverlay`, `github` or `gitlab` |
| `channel` | GOverlay channel: `edge` or `stable` |
| `repo` | `owner/repo` (GitHub) or `group/project` (GitLab) |
| `asset` | part of the release file's name to pick (a name that ends with it wins; `.sha256`/`.asc`/`.sig` side files are skipped unless `asset` names one) |
| `prerelease` | count prereleases (`true`/`false`) |
| `loader` | loader file for the imported pack, e.g. `OptiScaler.dll` |
| `raw` | download only, never import |

When the file doesn't exist, kitbash uses its built-in sources. When it exists, kitbash uses it exactly as written
and never writes it. One entry is read under its new name: kitbash 0.2.0's built-in download-only
`openrr-asi-package` on `TheAutomatic/OpenRR-ASI` counts as `otterrr-package` (repo `TheAutomatic/OtterRR`, filter
`.zip`), or is skipped if the list already has an `otterrr-package`. No source is ever added: to stop `kitbash nr
fetch` downloading something, delete its entry and it stays deleted. To get a built-in source back, copy its line from
the built-in list, which as a `sources.json` reads:

```json
[
  {"pack": "optiscaler", "kind": "goverlay", "channel": "edge", "loader": "OptiScaler.dll"},
  {"pack": "optiscaler", "kind": "github", "repo": "optiscaler/OptiScaler", "asset": ".7z", "loader": "OptiScaler.dll"},
  {"pack": "dlssnr-amd-package", "kind": "gitlab", "repo": "mochizuki0323/DLSSNR-AMD", "asset": "Vulkan-Linux-", "raw": true},
  {"pack": "otterrr-package", "kind": "github", "repo": "TheAutomatic/OtterRR", "asset": ".zip", "raw": true},
  {"pack": "openrr-plugin-package", "kind": "github", "repo": "OpenNeuralRendering/OpenRR", "asset": "openrr-amd-asi-", "raw": true},
  {"pack": "optiscaler-nightly-package", "kind": "github", "repo": "optiscaler/OptiScaler-nightly", "asset": ".7z", "prerelease": true, "raw": true}
]
```

**`~/.config/kitbash/drirc-recipes.json`:** your own driver-profile recipes, in the same format as the built-in
`crates/kitbash-core/data/drirc-recipes.json`. A recipe with the same `id` replaces the built-in one.

| Variable | Effect |
|---|---|
| `KITBASH_HOME` | Put all of kitbash's data, cache, config and state under this one folder. |
| `KITBASH_SELECT` | `kitbash-gui` opens with this game (key) selected; `tab:ID` opens a tab instead. |
| `KITBASH_TAB` | `kitbash-gui` opens on this tab. |
| `KITBASH_DRIRC` | Use this drirc file instead of `~/.drirc`. |
| `KITBASH_DRIRC_PM` | Path to the drirc Profile Manager launcher. |
| `NGX_FSR4_LIB` | Where the DLSS → FSR 4 tab looks for the ngx-fsr4 files (default `/usr/lib/ngx-fsr4`). |
| `XDG_DATA_HOME` etc. | The standard XDG folders, which move kitbash's folders too. |

# 9. Glossary (A to Z)

.asi plugin
:   A DLL renamed `.asi`. OptiScaler loads every one in its `OptiScaler/plugins/` folder when `LoadAsiPlugins=true`.

ABI (Application Binary Interface)
:   Here: a compatibility number on a pack. `sync` never moves a game across ABI numbers.

Anti-cheat
:   Software in online games that detects changes to the game. Mods can get an account banned.

Authenticode
:   Microsoft's code-signing system for Windows files. "Intact" means unchanged since signing.

Baseline
:   kitbash's copy of a game's own DLSS files, taken before the first swap.

DLL (Dynamic Link Library)
:   A Windows file of program code that programs load at start-up.

DLL override
:   A Wine setting saying "use the DLL in the game folder (native) before Wine's own (builtin)". Written as
    `name=native,builtin` in the prefix or `WINEDLLOVERRIDES="name=n,b"` in launch options.

DLSS (Deep Learning Super Sampling)
:   NVIDIA's upscaling technology. Its files are `nvngx_dlss.dll` (SR), `nvngx_dlssd.dll` (RR) and
    `nvngx_dlssg.dll` (FG).

drirc / driconf
:   Mesa's per-game driver settings, in XML (Extensible Markup Language) files.

DXVK / VKD3D-Proton
:   Proton's layers that translate DirectX 9-11 / DirectX 12 into Vulkan.

FG (Frame Generation)
:   Inserting generated frames between rendered ones.

FSR (FidelityFX Super Resolution)
:   AMD's upscaling technology.

GE-Proton
:   A community build of Proton with extra fixes.

GOverlay
:   A Linux tool that manages MangoHud, OptiScaler and other overlays for games.

Loader pack
:   A pack whose main file must carry a proxy DLL name, imported with `--proxy`.

Mesa / RADV
:   Linux's open-source graphics drivers. RADV is Mesa's Vulkan driver for AMD cards.

Model files
:   The `CC_*.bin` network weight files the NR plugin reads. Bring your own.

NR (neural rendering)
:   A neural network that redraws the finished frame with more detail. It does not change resolution.

OpenRR
:   OpenNeuralRendering's open-source Ray Reconstruction runtime for AMD cards (GPL-3.0-or-later from 0.1.8). From
    0.1.8 it also publishes its own OptiScaler plugin (`openrr-amd-asi-*.zip`).

OpenRR-ASI
:   The old name of OtterRR (until December 2026). Its builds use the file names `openrr-amd.asi`, `openrr-amd/` and
    `openrr-amd.ini`.

OptiScaler
:   A community mod that intercepts a game's DLSS, FSR or XeSS calls and swaps in another upscaler, frame generation
    and plugins. From v10 (the nightlies, 10.0.0-pre1) it keeps everything but `OptiScaler.dll` and `OptiScaler.ini`
    in an `OptiScaler/` folder, with plugins in `OptiScaler/plugins/`.

OtterRR
:   TheAutomatic's Ray Reconstruction plugin for OptiScaler (PolyForm Noncommercial 1.0.0, personal noncommercial use
    only), built on OpenRR and DLSSNR-AMD. Files: `OptiScaler/plugins/OtterRR.asi`, `OtterRR/`, `OtterRR.ini`.

Pack
:   One version of one mod in kitbash's store.

Pin
:   A game kept on its installed version; `sync` skips it.

Prefix
:   A game's private Windows folder and registry under Proton: `steamapps/compatdata/<appid>/pfx`.

Proton
:   Valve's compatibility layer (based on Wine) that runs Windows games on Linux in Steam.

Proxy DLL
:   A DLL name a game loads anyway (such as `dxgi.dll`), used by a mod to get loaded.

RDNA4
:   AMD's Radeon RX 9000 graphics generation.

Recipe
:   A known drirc fix kitbash can apply, shown as a diff before it's written.

RR (Ray Reconstruction)
:   A denoiser for ray-traced lighting.

SHA-256
:   A checksum. Two files with the same SHA-256 are identical.

SR (Super Resolution)
:   Rendering at a lower resolution and upscaling.

Store
:   kitbash's central folder of pack versions.

Vulkan
:   A modern graphics interface. Under Proton, games' DirectX calls end up as Vulkan.

Wine
:   The compatibility layer that runs Windows programs on Linux. Proton is built on it.

XeSS (Xe Super Sampling)
:   Intel's upscaling technology.

# 10. Credits and licences

kitbash is Copyright (C) 2026 by Eugene Flanagin. Licensed under the MIT License (the full text is in `LICENSE`).

kitbash contains no code, binaries or data files from the projects below. It works with their official releases,
which you download (or ask kitbash to download onto your own PC) under their own licences.

| Project | Author | Licence | Used for |
|---|---|---|---|
| OptiScaler (github.com/optiscaler/OptiScaler, …/OptiScaler-nightly) | OptiScaler contributors | GPL-3.0 | imported and installed with file contents unmodified (NVIDIA files and downloaders left out); `nr assemble` sets two `OptiScaler.ini` keys; ini editor; log check |
| DLSSNR-AMD (gitlab.com/mochizuki0323/DLSSNR-AMD) | mochizuki0323 | MIT | `nr fetch`, `nr assemble` |
| OtterRR, formerly OpenRR-ASI (github.com/TheAutomatic/OtterRR) | TheAutomatic | PolyForm Noncommercial 1.0.0 | `nr fetch`, `nr assemble --rr`; personal noncommercial use only |
| OpenRR (github.com/OpenNeuralRendering/OpenRR) | Matheus Ferreira / OpenNR | GPL-3.0-or-later from 0.1.8 (MIT up to 0.1.7) | `nr fetch`, `nr assemble --rr` (its own plugin zip); upstream of OtterRR's kernels |
| GOverlay (github.com/benjamimgois/goverlay) | Benjamim Gois and contributors | GPL-3.0 | optional settings and export target |
| ngx-fsr4 (github.com/eugenesflanagin-spec/ngx-fsr4) | Eugene Flanagin | MIT | DLSS → FSR 4 tab |
| drirc Profile Manager (not yet published) | Eugene Flanagin | MIT | Driver Profiles |
| Mesa (gitlab.freedesktop.org/mesa/mesa) | Mesa contributors | MIT for the core, some parts other licences | the `rdna4-glass-flicker` recipe (Mesa issue 15005); `nr system` Mesa check |
| Steam (store.steampowered.com) | Valve | proprietary (see store.steampowered.com/subscriber_agreement) | library scan reads its files |
| Proton (github.com/ValveSoftware/Proton) | Valve and contributors | BSD-3-Clause (Proton's own files); components under their own | finds Proton builds, reads logs |
| Wine (gitlab.winehq.org/wine/wine) | the Wine project authors | LGPL-2.1-or-later | edits a prefix's `user.reg` DLL overrides |

**Inside OptiScaler's release archive** (downloaded only when you ask): AMD FidelityFX SDK DLLs (1.x: MIT; 2.x: AMD's
FidelityFX SDK licence), Intel XeSS DLLs (Intel Simplified Software License), Microsoft DirectX 12 Agility SDK runtime
files (Microsoft's DirectX licence terms), fakenvapi (MIT) and dlssg-to-fsr3 (GPL-3.0), each under its own licence.

**Inside DLSSNR-AMD's package:** Dear ImGui (MIT) and the Inter font (SIL OFL 1.1). **Inside OtterRR's zip** (its
`OtterRR_THIRD_PARTY.md`): parts of OpenRR and DLSSNR-AMD (MIT), the OptiScaler plugin SDK header (MIT), MinHook
(BSD-2-Clause), Khronos Vulkan-Headers (Apache-2.0 OR MIT) and Noto Sans CJK SC (SIL OFL 1.1).

kitbash itself ships none of them. Links for every component are in CREDITS.md.

**OtterRR (formerly OpenRR-ASI) required notices**, reproduced verbatim from its NOTICE file (v2.0.1):

> Required Notice: Copyright (c) 2026 TheAutomatic (https://github.com/TheAutomatic/OtterRR)
>
> Required Notice: This software (original works, modifications, standalone ASI plugin, packaging tooling, bundled OtterRR model/preset parameter packages, and compiled binaries by TheAutomatic in this repository) is completely free for noncommercial use under PolyForm Noncommercial License 1.0.0 (https://polyformproject.org/licenses/noncommercial/1.0.0). Commercial resale, paid redistribution, paid bundles, paid downloads/groups, and paid installation, tuning, or setup services are strictly prohibited. If you paid for this software, request a refund immediately!
>
> Required Notice: Noncommercial modifications and derivative works may credit their own authors, but MUST keep original author attribution (TheAutomatic), the official repository URL, all upstream copyright notices (including OpenNeuralRendering/OpenRR and mochizuki0323/DLSSNR-AMD), and all "Required Notice:" lines intact. Stripping attribution or altering binary metadata/version numbers to claim original authorship is strictly prohibited.

**Rust crates:**

- kitbash is built with anyhow, serde, serde_json, serde_yaml_ng, clap, dirs, walkdir, sha2, hex, rusqlite (with
  bundled SQLite, public domain), zip, chrono, ureq, sevenz-rust, libc and tempfile, plus Tauri 2 and
  tauri-plugin-dialog.
- The crates kitbash uses directly are MIT and/or Apache-2.0, except sevenz-rust (Apache-2.0) and walkdir
  (Unlicense OR MIT); CREDITS.md has the table. Further down the tree some are under other open-source licences:
  MPL-2.0, Unicode-3.0, ISC, BSD-3-Clause, Zlib, Unlicense, CDLA-Permissive-2.0 and CC0-1.0.
- `cargo metadata` lists every crate with its licence.

**Trademarks:** see 1.3.
