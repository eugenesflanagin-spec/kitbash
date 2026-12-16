# Changelog

kitbash is Copyright (C) 2026 by Eugene Flanagin. Licensed under the MIT License.

## 0.3.0 (2026-12-16): first public release; newest NR/RR releases, OptiScaler v10

0.3.0 is the first version of kitbash published anywhere. It has everything listed under 0.2.0 below (a development
build that was never published) plus the changes in this section.

Works with the upstream releases current on 2026-12-16: DLSSNR-AMD 0.1.1-alpha-hotfix, OtterRR 2.0.1 (the renamed
OpenRR-ASI), OpenRR 0.2.0's own plugin, OptiScaler 0.9.5 and the v10 nightlies (10.0.0-pre1). Releases kitbash has not
seen may still work; please report what doesn't as an issue on the project's GitHub page
(https://github.com/eugenesflanagin-spec/kitbash/issues).

### OptiScaler + NR/RR pack

- **DLSSNR-AMD 0.1.1-alpha-hotfix:** `nr assemble` reads the package's new `compat.json` (`layoutSchema` 1) and
  refuses a package that declares a newer layout instead of guessing. It also takes the new performance tiers and
  frame-reuse shaders, and copies `OptiScaler_SOURCE.txt` (the source offer for the bundled OptiScaler, GPL-3.0) into
  `OptiScaler/Licenses/`. The 0.0.9 and 0.1.0 layouts still work.
- **RR plugins:** `nr assemble --openrr` (new alias `--rr`) takes three kinds of zip and tells them apart by their
  files:
  - **OtterRR** (`OtterRR-v*.zip`, TheAutomatic, PolyForm Noncommercial 1.0.0): `OtterRR.asi`, `OtterRR/`,
    `OtterRR.ini`;
  - older **OpenRR-ASI** builds (`OpenRR-v*-OptiScaler.zip`, up to 0.1.8plus2), as before;
  - upstream **OpenRR's own plugin** (`openrr-amd-asi-*.zip`, OpenNeuralRendering, GPL-3.0-or-later). Its `plugins/`
    folder goes to `OptiScaler/plugins/`, its licence files to `OptiScaler/Licenses/OpenRR_*`, and every file listed
    in its own `SHA256SUMS.txt` is checked first.
  One RR plugin per pack: a zip with two is refused.
- **`nvngx_dlssd.dll` versions per plugin.** OtterRR reads 310.9.1 or 310.9.16. OpenRR 0.2.0 also reads 310.7.128 and
  310.9.0. Versions are compared on their first three parts. `--dlssd` still takes only your own copy: kitbash never
  downloads NVIDIA files.
- **`nr assemble`** writes `OptiScaler/Licenses/RR-PLUGIN.txt` (kind, version, licence, project, source zip and its
  SHA-256), so `nr pack-info` names the same plugin and the same `nvngx_dlssd.dll` versions as `nr assemble`
  whatever the plugin's licence file is called. An upstream OpenRR zip without `SHA256SUMS.txt` gets a note.
- **`nr fetch`** prints OtterRR's licence (PolyForm Noncommercial 1.0.0) under each OtterRR download.
- **`nr pack-info`** shows the NR plugin and the RR plugin with its kind, version and licence. It warns about two RR plugins
  in one folder, an RR plugin renamed to `-loadlate`, a plugin without its data folder, and `LoadAsiPlugins` not
  `true`.
- **`kitbash plugins GAME`** prints the same warnings for a game, including OpenRR-ASI leftovers (`openrr-amd/`,
  `openrr-ngx-host.dll`) beside OtterRR, which OtterRR's README says to delete.
- **`nr system`** checks Mesa >= 26.2.8 (OtterRR's README) besides the 26.2 and 26.3 checks.
- **`nr fetch` / `updates`:** new sources `otterrr-package` (TheAutomatic/OtterRR) and `openrr-plugin-package`
  (OpenNeuralRendering/OpenRR, `openrr-amd-asi-*`).

### OptiScaler v10

- Packs keep v10's layout: every DLL in the `OptiScaler/` folder, plugins in `OptiScaler/plugins/`.
- The library scan no longer counts OptiScaler's own XeSS/FSR copies in that folder as the game's upscalers.
- The DLSS → FSR 4 tab finds the FSR runtime in v10 and NR packs, and sorts runtimes by version number.
- The OptiScaler.ini editor explains `[Plugins] Path`, `LoadAsiPlugins` and `LateAsiPluginsDelay`, and the new
  `[FlipMeter]` section, and offers true/false lists for the plugin switches.
- `OptiScaler/Streamlined_fetcher_windows.bat`, which v10 nightlies ship, is left out of assembled packs and of
  OptiScaler packs that `updates --fetch` or `optiscaler import` (GOverlay's builds) imports. All three use one
  filter, at any folder depth, for NVIDIA runtimes (`nvngx*`, `sl.*`, `nvapi64.dll`) and NVIDIA downloader scripts;
  `updates --fetch` refuses a source whose download is itself an NVIDIA DLL. `nr assemble` also leaves out downloader
  scripts that come from any other input (the RR zip, the language pack, Mochi's own folders) and names each one.
  `updates --fetch` and `optiscaler import` print what they left out (`left out: …`), the GUI shows it, and
  the `notes` field of the version's `pack.json` keeps it. It downloads NVIDIA's
  Streamline DLLs, and kitbash never fetches NVIDIA files. A folder you import yourself with `pack import` keeps what
  you give it.

### Fixed

- Version strings (FileVersion, ProductName) are read from the DLL's version resource only. Before, a plain
  "ProductName" string in a plugin's data could be read instead, and OptiScaler v10's own version showed as "no version
  resource".
- `updates` columns line up with long pack ids.
- Install matches pack files to the game's files without regard to case, as Wine does. A game's own `Vulkan-1.dll`
  (or `NVNGX_DLSSD.DLL`) is now backed up and replaced by the pack's `vulkan-1.dll`, instead of a second copy being
  placed beside it; a pack's `plugins/` goes into the game's `Plugins/`. Uninstall restores the original names.
- `verify-sig`, `dlss show`, the DLSS tab and `nr assemble --dlssd` no longer crash on a crafted DLL whose
  certificate table points into its headers; it is reported as malformed.
- `pack import` refuses a folder that contains a symbolic link (it used to import it without the link, silently),
  and a file name with a backslash (zip or folder), which would have been recorded as a folder separator.
- A pack file never takes the place of a game folder (refused by install, sync, and the placing step itself, so
  `--force` doesn't override it). Install (unless `--force`) and sync also refuse a game folder that has the same
  file name in two cases (Wine would see only one). A folder kitbash created that something else wrote into is
  named once by `sync` and still removed by a later uninstall once it is empty.
- `nr assemble` refuses an RR zip whose `SHA256SUMS.txt` is not text, and a `compat.json` whose `layoutSchema` is
  not a whole number, instead of treating either as absent. GitLab links are checked for `..` also when it is
  written with percent escapes (`.%2e`, `%2E%2E`).
- `pack import` and `updates --fetch` refuse a zip with a symlink, a `../` name or an absolute name before anything
  is written, and a refused import leaves no empty `store/<id>/` folder. Tar and 7z downloads (`updates --fetch`)
  and every archive `nr assemble` reads, zips included, are unpacked into kitbash's own staging folder first and
  checked afterwards: one with a symlink or a `..` name is refused and whatever was unpacked is deleted; an absolute
  name in a tar is unpacked inside the folder (bsdtar strips the leading `/`). Nothing is written outside the
  staging folder.
- `nr assemble --out` with no folder name (`--out somewhere/..`) is an error instead of a crash, and assemble no
  longer deletes a sibling folder named `.<out>.unpack`; it uses its own `.<out>.kitbash-unpack-<pid>` folder.
- `nr assemble --import-as` without `--activate` no longer makes the new version active for a moment: the import and
  the choice of active version happen under one lock, so a `sync` at the same time can't move games to it.
- `sync` names the edited settings files it kept in `.kitbash/modified/` (CLI and GUI), and an old version's folder
  it left because something else wrote into it (for example `openrr-amd/` after a move to OtterRR). Before, it said
  only "updated".

### Changed since the 0.2.0 development build

- The download-only source `openrr-asi-package` is now `otterrr-package`: GitHub renamed the repository to
  TheAutomatic/OtterRR, and v2.0.1's zip no longer ends in `-OptiScaler.zip`. In a `sources.json`
  written for 0.2.0, that one built-in entry (download-only, repo TheAutomatic/OpenRR-ASI) is read as
  `otterrr-package`, in place. Nothing else changes: no source is added (a built-in you removed stays removed),
  none is dropped or reordered, and kitbash never writes `sources.json`, so duplicates and keys it does not know stay
  as you wrote them. Your own sources are never changed. A `sources.json` that does not parse is reported and
  nothing is checked, instead of silently using the built-in list.
- Release assets are picked so that checksum and signature side files (`*.zip.sha256`, `.asc`, `.sig`, …) are never
  the download, and a name that ends with the filter wins over one that only contains it.
- `nr pack-info --json`: new fields `nr` (bool), `rr` (`otterrr`, `openrr-asi`, `openrr` or null) and `rr_licence`.
  `dlssd_ok_for_openrr` now lists three-part versions (`310.9.1`, not `310.9.1.0`).
- `nr export-goverlay` leaves the RR plugin out, whatever its kind, and says so in its notes and `EXPORT.txt`.
  GOverlay 2.1's DLSS-NR mode copies OptiScaler's folder into games but none of an RR plugin's data folder or ini,
  so a plugin in the export would load without its kernels. 0.2.0's `openrr-shared/` folder is no longer written:
  nothing in GOverlay reads it. To use RR, install the pack with kitbash.
- Imported NR packs are named "OptiScaler + DLSS-NR (Vulkan) + RR plugin", and their notes name the plugin.

### Other

- GitLab release files are taken only from the source project's own package registry on gitlab.com
  (`https://gitlab.com/api/v4/projects/<project>/…`); a release link to anywhere else is refused.
- Tests: `cargo test` no longer starts an installed drirc Profile Manager unless `KITBASH_TEST_REAL_DRIRC_MANAGER=1`
  is set, and tests that need `bsdtar` say `skipped: bsdtar missing` instead of passing silently.
- Version 0.3.0 everywhere: CLI `--version`, the GUI window and page title, and a test that keeps them in step.
- Every source file, the Cargo manifests, the `.gitignore` files and the SVG icon carry the copyright line (JSON files
  cannot hold a comment).
- Docs: README, user guide and PDF, CREDITS (OtterRR's and OpenRR's licences and notices) and this changelog.
  `docs/check-guide-commands.py` checks that every `kitbash …` line in the guide and README matches `--help`.

## 0.2.0 (2026-12-03): development build, not published

kitbash started as a personal tool. 0.2.0 was the first version prepared for release, with a fresh history; it was
never published, so its feature set reaches users with 0.3.0.

### Mod manager

- Library scan: Steam (all library folders), Heroic (Epic/GOG/Amazon/sideload), Lutris and manually added games, with
  DLSS, OptiScaler and anti-cheat markers.
- Central versioned pack store with ABI checks; per-game installs as symlinks or copies, with backups and an exact
  restore on uninstall; `sync` to the active version; per-game pins (`kitbash pin`).
- Loader packs (OptiScaler and similar) go in under one of OptiScaler's documented file names: `dxgi.dll` by default,
  or the one you pick with `--as`. kitbash writes the matching Wine DLL override into the game's prefix and takes it
  back out on uninstall. `kitbash proxy names GAME PACK` shows which names are free.
- `verify-sig`: checks whether a DLL/EXE was changed after it was signed (Authenticode digest).
- Setup checklist (`kitbash setup`, GUI Setup tab).
- Updates (`kitbash updates`, Packs → Updates):
  - A release counts as an update only when its version is newer than the active one, compared part by part with
    numbers as numbers.
  - Downloads stream into a temporary file, are checked against the published size and SHA-256, and are renamed into
    place only when complete. An interrupted download starts over.
  - Connect timeout 15 s, read timeout 2 min.

### Safety and robustness (before release)

- **DLSS swaps:** they never touch kitbash's own `.kitbash/` backups, so uninstall still restores a mod's originals.
  Swaps also take the install lock.
- **`sync`:**
  - When an update fails, the old loader version comes back under its proxy name.
  - A version whose folder is blocked by a file of the same name is skipped.
- **Proxy names and loader files** are matched without regard to case, as Wine does (`DXGI.dll`).
- **`optiscaler import`** leaves NVIDIA runtimes (`nvngx*.dll`, `nvapi64.dll`, `sl.*`) out of GOverlay builds.
- **Games** can be named by title everywhere. An exact key wins, and an ambiguous title lists the candidate keys.
- **Downloads:**
  - https only, and a redirect to http is refused;
  - they stop at the published size, or at 4 GiB when no size is published;
  - stale temporary files are swept;
  - releases without a published SHA-256 need `--allow-unverified`.
- **`nr fetch`** exits with an error when nothing was downloaded.
- **Store:**
  - a failed import leaves no staging folder;
  - a mod's own top-level `pack.json` is refused;
  - a damaged `registry.json` is reported instead of being read as empty.
- **New `kitbash uninstall --dir PATH`** for games no longer in the library.
- **Install hints** follow the distribution (pacman, apt, dnf, zypper), and the optional `pacman -Q` query runs only
  where pacman exists.
- **Docs:**
  - Rust 1.90 minimum;
  - the repository URL in the guide and the Cargo manifests;
  - SECURITY.md;
  - drirc Profile Manager marked "not yet published";
  - GOverlay wording made precise;
  - a precise note on what DLSSNR-AMD's package contains;
  - the AMD FidelityFX, Intel XeSS and DirectX files inside OptiScaler's official archive, with their licences.

### OptiScaler

- Import GOverlay's builds or the official GitHub release; a settings editor generated from `OptiScaler.ini`'s own
  comments, with plain-English notes; `OptiScaler.log` check ("loaded as …"); `plugins GAME [--load-on]`.

### DLSS versions

- Per-game view of `nvngx_dlss` / `dlssd` / `dlssg` files, a one-time baseline, swaps to any version in the store,
  and profiles.
- New `kitbash dlss import FILE...` (and Setup → Import): puts **your own** DLSS DLLs into the store. kitbash never
  downloads NVIDIA files.

### OptiScaler + NR/RR pack

- `nr assemble` lays out DLSSNR-AMD's release (0.0.9 and 0.1.x layouts, int4 levels) and, optionally, an OpenRR-ASI
  release, a newer OptiScaler v10 build and DLSSNR-AMD's language pack as one store pack.
- **Bring your own models:** `--models DIR` copies model files (`CC_*.bin`) you already have. kitbash ships, makes
  and downloads no network weights.
- `nr pack-info` (versions and which networks have their weights), `nr export-goverlay` (GOverlay's DLSS-NR layout,
  never written into GOverlay's own folder, never with NVIDIA files), `nr system` (RADV, Mesa, Vulkan features,
  RDNA4, GE-Proton, bsdtar).
- `nr fetch` downloads only official releases: DLSSNR-AMD (GitLab, MIT), OptiScaler nightlies (GPL-3.0) and
  OpenRR-ASI (PolyForm Noncommercial 1.0.0, personal noncommercial use only).

### Other

- Launch log, GOverlay settings, DLSS → FSR 4 tab (front end for ngx-fsr4), Driver Profiles through drirc Profile
  Manager (`kitbash drirc`).
- Fixed: the library scan no longer counts files in kitbash's own `.kitbash/` backup folders. Before this fix, a kept
  `OptiScaler.ini` made a game look as if it still had OptiScaler after uninstall.
- Docs:
  - README, CREDITS with third-party notices, MIT LICENSE.
  - A very thorough user guide (Markdown + PDF with a clickable table of contents, bookmarks and page numbers). It
    covers install per distribution, a quick start, a window tour, the full command reference with real output,
    workflows, troubleshooting and FAQ, safety, file locations, settings, glossary and credits.
