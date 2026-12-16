# kitbash

kitbash is Copyright (C) 2026 by Eugene Flanagin. Licensed under the MIT License.

kitbash works with these projects (each under its own licence; kitbash ships none of their files):
OptiScaler (GPL-3.0), DLSSNR-AMD by mochizuki0323 (MIT), OtterRR (formerly OpenRR-ASI) by TheAutomatic (PolyForm
Noncommercial 1.0.0), OpenRR by OpenNeuralRendering (GPL-3.0-or-later from 0.1.8, MIT before), GOverlay by Benjamim
Gois (GPL-3.0), and the author's own ngx-fsr4 and drirc Profile Manager (not yet published). Full list, links and
licences (including the components inside those archives, Steam, Proton, Wine, Mesa and the Rust crates) and the
required notices: [CREDITS.md](CREDITS.md).

---

A Linux mod manager for Windows games that run through Proton, Heroic or Lutris. It keeps one copy of each mod
version in a central store, installs a mod into one game at a time with backups, and puts the game back exactly as it
was when you uninstall.

- **Library scan:** Steam (every library folder), Heroic (Epic/GOG/Amazon/sideload), Lutris Wine games, and games you
  add by hand. It marks games that **ship DLSS**, games that already have **OptiScaler**, and games with
  **anti-cheat** (kitbash warns before installing there).
- **Central versioned store:** `~/.local/share/kitbash/store/<pack>/<version>/` plus `registry.json` (the active version
  and its ABI). Games link to the store, so a large mod exists once on disk.
- **Per-game installs:** files go beside the game's exe as symlinks (default) or copies. Anything replaced is backed up
  to `<game>/.kitbash/backup/`, and uninstall restores the folder byte for byte. `sync` moves every game to the active
  version (games you pinned stay where they are).
- **Loader mods (OptiScaler and similar):** installed under one of OptiScaler's documented file names (`dxgi.dll` by
  default, or the one you choose). kitbash never replaces another mod's loader DLL unless you force it (other game
  files a pack replaces are backed up and restored, names matched without regard to case), and it writes the
  matching Wine DLL override into the game's prefix, so no launch options are needed.
- **OptiScaler:** import GOverlay's builds or the official release, edit a game's `OptiScaler.ini` in a settings
  editor built from the file's own comments, and read `OptiScaler.log` to see whether (and as what) it loaded.
- **DLSS versions:** see which `nvngx_dlss*.dll` files a game has, keep a one-time baseline, and swap in another
  version **you imported yourself** for A/B tests.
- **OptiScaler + NR/RR pack:** lays out the community plugins DLSSNR-AMD (neural rendering via Vulkan on RDNA4, 0.0.9
  to 0.1.1 layouts) and one Ray Reconstruction plugin (OtterRR, an older OpenRR-ASI build, or upstream OpenRR's own
  plugin) as one OptiScaler v10 pack. It checks which `nvngx_dlssd.dll` versions that plugin reads, and warns about two
  RR plugins at once or a late-loading one. **Bring your own model files and `nvngx_dlssd.dll`**: kitbash ships, makes
  and downloads no network weights and no NVIDIA files (see [Legal](#legal)).
- **Launch log:** what happened the last time Steam started a game, with the exit code explained.
- **Driver Profiles (Mesa drirc):** shows Mesa's per-game driver settings next to your games and applies known fixes
  through drirc Profile Manager, a separate program that is not yet published (see [Optional helpers](#status-of-optional-helpers)).
- **DLSS → FSR 4:** a front end for the separate [ngx-fsr4](https://github.com/eugenesflanagin-spec/ngx-fsr4) tool.
- **GOverlay:** optional. kitbash reads and edits GOverlay's launch settings, MangoHud config and global
  OptiScaler.ini when GOverlay is installed; nothing needs it.
- **Updates:** OptiScaler from GOverlay's builds or the official GitHub release (0.9.x and the v10 layout), plus the
  download-only NR/RR inputs (DLSSNR-AMD, OtterRR, OpenRR's plugin, OptiScaler nightlies). A release counts as an update only when
  its version is newer than the active one. Downloads are checked against the size and SHA-256 the host publishes
  before they are used, and become a new pack version. **Keep this version** pins a game.
- **GUI** (Tauri, `kitbash-gui`) and **CLI** (`kitbash`) on the same core.

## Legal

- **kitbash ships no third-party binaries and no neural-network weights, and it downloads nothing from NVIDIA.**
  OptiScaler's official release archive, which kitbash downloads only when you ask it to, includes AMD FidelityFX and Intel XeSS DLLs under their own licences; kitbash itself ships none of them. (The archive also carries Microsoft DirectX runtime files and community helper DLLs: fakenvapi, MIT, and
  dlssg-to-fsr3, GPL-3.0. Every component, with its link and licence, is listed in [CREDITS.md](CREDITS.md).)
- **You supply your own files.** DLSS DLLs (`nvngx_dlss.dll`, `nvngx_dlssd.dll`, `nvngx_dlssg.dll`) and the model
  files the NR plugin reads (`CC_*.bin`) are files you already have. You are responsible for having the right to use
  them under their licences. kitbash only copies them from a folder you name into your own local store.
- **Downloads:** `kitbash nr fetch` and the update check download only the official releases of OptiScaler
  (optiscaler/OptiScaler, optiscaler/OptiScaler-nightly), DLSSNR-AMD (gitlab.com/mochizuki0323/DLSSNR-AMD), OtterRR
  (github.com/TheAutomatic/OtterRR, formerly OpenRR-ASI) and OpenRR (github.com/OpenNeuralRendering/OpenRR), onto your
  own PC. **OtterRR is licensed for noncommercial use only** (PolyForm Noncommercial 1.0.0): fetch and use it for
  personal, noncommercial use only (`nr fetch` says so under each OtterRR download; delete `otterrr-package` from
  your `sources.json` to stop it). kitbash never bundles or redistributes any of these projects' files, and leaves
  NVIDIA runtimes and NVIDIA downloader scripts (such as OptiScaler's `Streamlined_fetcher_windows.bat`) out of packs, at any
  folder depth. GitLab files are taken only from the project's own package registry. `pack import` and `updates --fetch`
  refuse a zip with a symlink or a path that leaves its folder before anything is written; tar and 7z downloads,
  and every archive `nr assemble` reads (zips too), are unpacked into kitbash's own staging folder, checked, and on
  refusal deleted, so nothing lands outside it.
- **DLSSNR-AMD's package:** `kitbash nr fetch` downloads DLSSNR-AMD's package, which includes its XOR difference files and calibration tables (upstream states they contain none of NVIDIA's weights); kitbash does not copy them into packs, and the weights only exist after your own model step with your own DLL.
- **Trademarks:** DLSS and NVIDIA are trademarks of NVIDIA Corporation. AMD, Radeon, RDNA and FidelityFX/FSR are
  trademarks of Advanced Micro Devices, Inc. kitbash is an independent project, not affiliated with or endorsed by
  NVIDIA, AMD, the OptiScaler project, GOverlay, DLSSNR-AMD, OtterRR or OpenRR.
- **Anti-cheat:** do not use mods in online games with anti-cheat. Injected DLLs can get an account banned.

## Build

```sh
git clone https://github.com/eugenesflanagin-spec/kitbash.git
cd kitbash
cargo build --release            # target/release/kitbash and target/release/kitbash-gui
cargo test --workspace
```

Needs Rust 1.90 or newer and, for the GUI, `webkit2gtk-4.1`. `nr assemble` uses `bsdtar` (libarchive) to unpack
archives. Tests that need `bsdtar` print `skipped: bsdtar missing (…)` when it is not installed. The tests that drive
an installed drirc Profile Manager run only with `KITBASH_TEST_REAL_DRIRC_MANAGER=1`.

## CLI

GAME is a kitbash game key (`steam:APPID`, from `kitbash scan`), a game title, or a program name
(`Game-Win64-Shipping.exe`).

```sh
kitbash scan [--dlss | --upscaler] [--json]  # find games (cached in ~/.cache/kitbash/library.json)
kitbash add-game TITLE EXE
kitbash setup [--fetch ID]                   # what kitbash can use, what's missing, how to get it
kitbash pack import DIR|ZIP|FILE --id ID --version V [--abi N] [--override version] [--rename a.dll=version.dll] [--proxy OptiScaler.dll]
kitbash pack list | activate ID V | verify ID [V] | remove ID V
kitbash install GAME PACK [--mode copy] [--force] [--as winmm]   # loader packs: --as picks the file name (default dxgi.dll)
kitbash uninstall GAME | --dir PATH         # --dir: a game no longer in the library
kitbash status | sync | log
kitbash proxy names GAME PACK                # which of OptiScaler's file names are free in GAME
kitbash updates [--fetch PACK [--allow-unverified]]   # newest releases; --fetch imports the newest one newer than the active
kitbash pin GAME [--off]                     # keep GAME on its installed version (Sync skips it)
kitbash verify-sig FILE...                   # was a DLL/EXE changed after it was signed? (exit 1 if so)

kitbash optiscaler builds | import edge|stable | ini GAME [--all] | set GAME Section.Key=value | log GAME
kitbash plugins GAME [--load-on]             # the game's .asi plugins, [Plugins] LoadAsiPlugins, RR plugin warnings

kitbash dlss import FILE...                  # your own nvngx_dlss / dlssd / dlssg .dll into the store
kitbash dlss show GAME | baseline GAME [--force] | set GAME sr|rr|fg VERSION [--file F]
kitbash dlss profile [NAME] [--game GAME] [--save sr=VER rr=baseline ...]

kitbash nr system                            # RADV, Mesa, Vulkan features, RDNA4, GE-Proton, bsdtar
kitbash nr fetch [--pre] [--keep DIR]        # official DLSSNR-AMD, OtterRR, OpenRR plugin and OptiScaler-nightly releases, SHA-256 checked
kitbash nr assemble --mochi PKG [--rr ZIP] [--models DIR] [--dlssd FILE] [--optiscaler FILE|DIR] \
                    [--lang ZIP] [--wilsjo2] --out DIR [--import-as VERSION [--activate]]
                                             # --rr (= --openrr): OtterRR-v*.zip, OpenRR-v*-OptiScaler.zip or openrr-amd-asi-*.zip
kitbash nr pack-info VERSION|DIR [--json]    # NR/RR plugins and versions inside, the dlssd versions the RR plugin reads,
                                             # and which networks have their (your) weights
kitbash nr export-goverlay VERSION|DIR OUT   # the layout GOverlay's DLSS-NR mode reads, without the RR plugin; you copy it in (EXPORT.txt)

kitbash launch-log [APPID] [--json]
kitbash goverlay                             # GOverlay's settings as kitbash sees them
kitbash drirc list|show|set|unset|open|recipes|apply-recipe ...   # Mesa per-game profiles via drirc Profile Manager
```

For packs without a loader file, put the printed launch options into Steam, for example
`WINEDLLOVERRIDES="version=n,b" %command%`. Loader packs (imported with `--proxy OptiScaler.dll`) don't need that:
kitbash writes the override into the game's prefix.

## Documentation

The **user guide** is the complete working reference: [docs/USER-GUIDE.md](docs/USER-GUIDE.md), also as a PDF with a
clickable table of contents, bookmarks and page numbers: [docs/kitbash-user-guide.pdf](docs/kitbash-user-guide.pdf).
It covers:

- what kitbash is and never does, and the legal notes;
- installing on Arch, Debian/Ubuntu and Fedora, or from source;
- a quick start with real output;
- a tour of every tab and button in the window;
- every command and option, with examples, what it changes on disk and how to undo it;
- step-by-step workflows, troubleshooting and an FAQ;
- safety rules, file locations, settings files, a glossary, and credits.

Rebuild the PDF with `docs/build-guide.sh` (needs pandoc and WeasyPrint). `docs/check-guide-commands.py
[--kitbash PATH]` checks that every `kitbash …` line in the guide and this README matches the real `--help`. Changes: [CHANGELOG.md](CHANGELOG.md).
Credits and third-party notices: [CREDITS.md](CREDITS.md). Reporting security problems: [SECURITY.md](SECURITY.md).

## Status of optional helpers

- **drirc Profile Manager** (the Driver Profiles tab and `kitbash drirc`) is a separate program by the same author,
  not yet published.
  Without it those commands say it is not installed; everything else works.
- **ngx-fsr4** (the DLSS → FSR 4 tab) is a separate program: github.com/eugenesflanagin-spec/ngx-fsr4.
- The built-in drirc recipe `rdna4-glass-flicker` uses the RADV option `radv_flush_inv_db_on_dst_access`. kitbash only
  offers it when your installed Mesa has that option.

## License

MIT. See [LICENSE](LICENSE).
