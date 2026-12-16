# Credits

kitbash is Copyright (C) 2026 by Eugene Flanagin. Licensed under the MIT License.

kitbash contains no code, binaries or data files from the projects below. It works with their official releases,
which **you** download (or ask kitbash to download for you, onto your own PC) under their own licences. Nothing from
them is stored in this repository or redistributed by kitbash.

## Projects kitbash works with

| Project | Author | Licence | How kitbash uses it |
|---|---|---|---|
| OptiScaler (https://github.com/optiscaler/OptiScaler; nightlies: https://github.com/optiscaler/OptiScaler-nightly) | OptiScaler contributors | GPL-3.0 | Imported as a pack from GOverlay's copies, the official release, or (for `nr assemble --optiscaler`) an official nightly, and installed with its file contents unmodified. Left out: the v10 nightlies' `Streamlined_fetcher_windows.bat` (it downloads NVIDIA files) and any NVIDIA runtime. **Modified:** `nr assemble` sets two keys in the pack's `OptiScaler.ini`, `[Plugins] LoadAsiPlugins=true` and `[Menu] FGShortcutKey=-1` (what DLSSNR-AMD's own `patch_ini.py` does); `kitbash optiscaler set` and the GUI's settings editor change `OptiScaler.ini` values in a game folder when you ask. kitbash reads `OptiScaler.ini`'s own comments to build its settings editor and reads `OptiScaler.log`. The plain-English setting notes in `optinotes.rs` are kitbash's own wording. |
| DLSSNR-AMD (https://gitlab.com/mochizuki0323/DLSSNR-AMD) | mochizuki0323 | MIT | `nr fetch` downloads its official Linux release from GitLab (SHA-256 from GitLab's package registry). `nr assemble` lays its release files out as an OptiScaler plugin pack, with their contents unmodified; some are moved or renamed (the probe goes to `dlssnr-amd/`, the chosen ini style becomes `dlssnr-amd.ini`, licence files get a `dlssnr-amd_` prefix). It keeps the licence files the package has (the plugin's DearImGui and Inter licences, the bundled OptiScaler's licence and, from 0.1.1, its `OptiScaler_SOURCE.txt` source offer) in `OptiScaler/Licenses/`. kitbash does not run its model tools or install script. |
| OtterRR, formerly OpenRR-ASI (https://github.com/TheAutomatic/OtterRR; the old address https://github.com/TheAutomatic/OpenRR-ASI redirects there) | TheAutomatic | PolyForm Noncommercial License 1.0.0 (https://polyformproject.org/licenses/noncommercial/1.0.0) for TheAutomatic's own code, packaging, parameter packages and release binaries; its upstream OpenRR and DLSSNR-AMD parts are MIT | `nr fetch` downloads its official GitHub release zip onto your PC (SHA-256 from GitHub). `nr assemble --rr` lays it out, unmodified, in your local pack and adds kitbash's own `OptiScaler/Licenses/RR-PLUGIN.txt` (which plugin, its licence and source zip). **Personal, noncommercial use only.** kitbash never bundles or redistributes it. Its required notices are repeated below. |
| OpenRR (https://github.com/OpenNeuralRendering/OpenRR) | Matheus Ferreira / OpenNR | GPL-3.0-or-later from 0.1.8; MIT for 0.1.0 to 0.1.7 | `nr fetch` downloads its official plugin zip (`openrr-amd-asi-*.zip`) onto your PC. `nr assemble --rr` checks the zip's own `SHA256SUMS.txt` and lays its files out, unmodified, in your local pack. Its `plugins/` folder goes to `OptiScaler/plugins/`, and its `LICENSE` and notices go to `OptiScaler/Licenses/OpenRR_*`. OpenRR is also the upstream of OtterRR's GPU kernels and runtime. |
| GOverlay (https://github.com/benjamimgois/goverlay) | Benjamim Gois and contributors | GPL-3.0 | Optional. kitbash reads and edits GOverlay's settings files and imports the OptiScaler builds GOverlay downloaded. `nr export-goverlay` writes a folder in the layout GOverlay's DLSS-NR mode reads; you copy it in yourself. |
| ngx-fsr4 (https://github.com/eugenesflanagin-spec/ngx-fsr4) | Eugene Flanagin | MIT | The DLSS → FSR 4 tab runs its command line and reads its state and logs. |
| drirc Profile Manager (not yet published) | Eugene Flanagin | MIT | The Driver Profiles tab and `kitbash drirc` run its `--json` command line (schema 1) and parse the reply. kitbash never reads or writes driconf XML itself. |
| Steam (https://store.steampowered.com) | Valve Corporation | proprietary; see upstream: https://store.steampowered.com/subscriber_agreement/ | kitbash reads Steam's `libraryfolders.vdf`, app manifests and logs with its own parsers. |
| Proton (https://github.com/ValveSoftware/Proton) | Valve Corporation and contributors | BSD-3-Clause for Proton's own files (`LICENSE.proton`); each bundled component under its own licence | kitbash finds Proton builds and reads Proton logs. |
| Wine (https://gitlab.winehq.org/wine/wine) | the Wine project authors | LGPL-2.1-or-later | kitbash edits a Wine prefix's `user.reg` (DLL overrides) with its own parser, and backs it up first. |
| Mesa (https://gitlab.freedesktop.org/mesa/mesa) | Mesa contributors | MIT for the core; some parts under other licences (https://docs.mesa3d.org/license.html) | `nr system` reads the installed Mesa version. The `rdna4-glass-flicker` recipe comes from Mesa issue 15005 (https://gitlab.freedesktop.org/mesa/mesa/-/issues/15005). Its option, `radv_flush_inv_db_on_dst_access`, only exists in Mesa builds that carry that patch; kitbash offers the recipe only when the installed Mesa has it. |

## Inside OptiScaler's release archive

OptiScaler's official release archive, which kitbash downloads only when you ask it to, includes AMD FidelityFX and Intel XeSS DLLs under their own licences; kitbash itself ships none of them. The archive's own `Licenses` folder holds each licence. kitbash installs these files unmodified, as part of
the OptiScaler pack, only when you ask it to download or import OptiScaler.

| Component | Owner | Licence (from the upstream source) |
|---|---|---|
| AMD FidelityFX SDK 1.x DLLs (FSR 2/3), https://github.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK (tags v1.1.x) | Advanced Micro Devices, Inc. | MIT (`LICENSE.txt` at v1.1.4; `Licenses/FidelityFX_v1_LICENSE.md` in the archive) |
| AMD FidelityFX SDK 2.x DLLs (`amd_fidelityfx_*.dll`, FSR 3.1/4; FSR 4.1.2 is SDK 2.4.0), https://github.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK | Advanced Micro Devices, Inc. | AMD's FidelityFX SDK licence (`docs/license.md`; `Licenses/FidelityFX_v2_LICENSE.md` in the archive): binary redistribution allowed, no reverse engineering |
| Intel XeSS SDK DLLs (`libxess*.dll`), https://github.com/intel/xess | Intel Corporation | Intel Simplified Software License, October 2022 (`LICENSE.txt`): binary redistribution without modification |
| Microsoft DirectX 12 Agility SDK runtime (`D3D12_Optiscaler/` in 0.9.x, `OptiScaler/D3D12_OptiScaler/` in v10), https://aka.ms/directx12agility | Microsoft Corporation | Microsoft Software License Terms for DirectX (`Licenses/DirectX_LICENSE.txt` in the archive; see upstream: https://www.nuget.org/packages/Microsoft.Direct3D.D3D12/) |
| fakenvapi (`fakenvapi.dll`, `fakenvapi.ini` in 0.9.x; part of OptiScaler itself in the v10 nightlies), https://github.com/optiscaler/fakenvapi (formerly FakeMichau/fakenvapi) | FakeMichau and contributors | MIT |
| dlssg-to-fsr3 (`dlssg_to_fsr3_amd_is_better.dll`), https://github.com/Nukem9/dlssg-to-fsr3 | Nukem9 | GPL-3.0 |

## Inside DLSSNR-AMD's package

DLSSNR-AMD's Linux package bundles an OptiScaler build (GPL-3.0, see the OptiScaler row; from 0.1.1 with
`OptiScaler_SOURCE.txt`, the source offer) and ships the licences of what its plugin uses. `nr assemble` copies those
licence files into `OptiScaler/Licenses/` unmodified.

| Component | Upstream | Licence |
|---|---|---|
| Dear ImGui (the plugin's menu) | https://github.com/ocornut/imgui | MIT |
| Inter (the menu font) | https://github.com/rsms/inter | SIL Open Font License 1.1 |

## Inside OtterRR's release zip

From OtterRR's own `OtterRR/OtterRR_THIRD_PARTY.md` (v2.0.1). kitbash copies the zip's files unmodified.

| Component | Upstream | Licence |
|---|---|---|
| OpenRR (`gpu/`, `runtime/` sources OtterRR is derived from) | https://github.com/OpenNeuralRendering/OpenRR | MIT for the parts OtterRR uses |
| DLSSNR-AMD ASI shell | https://gitlab.com/mochizuki0323/DLSSNR-AMD | MIT |
| OptiScaler plugin SDK header | https://github.com/optiscaler/OptiScaler | MIT (the header; OptiScaler itself is GPL-3.0) |
| MinHook | https://github.com/TsudaKageyu/minhook | BSD-2-Clause |
| Khronos Vulkan-Headers | https://github.com/KhronosGroup/Vulkan-Headers | Apache-2.0 OR MIT |
| Mesa RADV/ACO (offline build tool for its shader records; no Mesa code in the zip) | https://gitlab.freedesktop.org/mesa/mesa | MIT |
| Noto Sans CJK SC (`OtterRR/lang/fonts/`) | https://github.com/notofonts/noto-cjk | SIL Open Font License 1.1 |

## OtterRR (formerly OpenRR-ASI) required notices

These lines are reproduced verbatim from OtterRR's NOTICE file (https://github.com/TheAutomatic/OtterRR/blob/asi-plugin/NOTICE,
as of v2.0.1), as that licence asks. Every OtterRR release zip carries them in `OtterRR/OtterRR_NOTICE.txt`; OpenRR-ASI
0.1.8 builds carry an earlier wording of them, with the old repository address, in `openrr-amd/OpenRR_NOTICE.txt`.

> Required Notice: Copyright (c) 2026 TheAutomatic (https://github.com/TheAutomatic/OtterRR)
>
> Required Notice: This software (original works, modifications, standalone ASI plugin, packaging tooling, bundled OtterRR model/preset parameter packages, and compiled binaries by TheAutomatic in this repository) is completely free for noncommercial use under PolyForm Noncommercial License 1.0.0 (https://polyformproject.org/licenses/noncommercial/1.0.0). Commercial resale, paid redistribution, paid bundles, paid downloads/groups, and paid installation, tuning, or setup services are strictly prohibited. If you paid for this software, request a refund immediately!
>
> Required Notice: Noncommercial modifications and derivative works may credit their own authors, but MUST keep original author attribution (TheAutomatic), the official repository URL, all upstream copyright notices (including OpenNeuralRendering/OpenRR and mochizuki0323/DLSSNR-AMD), and all "Required Notice:" lines intact. Stripping attribution or altering binary metadata/version numbers to claim original authorship is strictly prohibited.

Upstream copyright notices named there: OpenRR, Copyright (c) 2026 OpenNR (MIT for the parts OtterRR uses,
https://github.com/OpenNeuralRendering/OpenRR); DLSSNR-AMD, Copyright (c) 2026 mochizuki0323 (MIT,
https://gitlab.com/mochizuki0323/DLSSNR-AMD).

OtterRR's parameter packages (`*.onrv2c1`, `*.onrwdiff`, `*.onrslim1` in `OtterRR/patches/`) are TheAutomatic's own
parameters and differential overlays under the same licence, by its NOTICE. They are not NVIDIA's weights: OtterRR reads
those at run time from the `nvngx_dlssd.dll` you supply yourself.

## Rust crates

kitbash is built with these crates from crates.io (https://crates.io/crates/<name>). Their licences, from each
crate's own manifest:

| Crate | Licence |
|---|---|
| anyhow, chrono, clap, dirs, hex, libc, serde, serde_json, sha2, ureq, tempfile (tests only) | MIT OR Apache-2.0 |
| tauri, tauri-build, tauri-plugin-dialog (the GUI) | Apache-2.0 OR MIT |
| rusqlite (with bundled SQLite, which is public domain: https://sqlite.org/copyright.html) | MIT |
| serde_yaml_ng, zip | MIT |
| sevenz-rust | Apache-2.0 |
| walkdir | Unlicense OR MIT |

Most of the rest of the dependency tree is MIT and/or Apache-2.0; some crates are under other open-source licences
(MPL-2.0, Unicode-3.0, ISC, BSD-3-Clause, Zlib, Unlicense, CDLA-Permissive-2.0, CC0-1.0, Apache-2.0 WITH
LLVM-exception). `cargo metadata` or `cargo tree` lists every crate with its licence. kitbash modifies none of them.

## Trademarks

DLSS and NVIDIA are trademarks of NVIDIA Corporation. AMD, Radeon, RDNA, FidelityFX and FSR are trademarks of Advanced
Micro Devices, Inc. Steam and Proton are trademarks of Valve Corporation. kitbash is not affiliated with or endorsed by
any of them.
