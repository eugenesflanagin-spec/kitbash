# Changelog

kitbash is Copyright (C) 2026 by Eugene Flanagin. Licensed under the MIT License.

## 0.2.0 (2026-12-03): first public release

kitbash started as a personal tool. This is its first public version, with a fresh history and the following
feature set.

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
