# Credits

kitbash is Copyright (C) 2026 by Eugene Flanagin. Licensed under the MIT License.

kitbash contains no code, binaries or data files from the projects below. It works with their official releases,
which **you** download (or ask kitbash to download for you, onto your own PC) under their own licences. Nothing from
them is stored in this repository or redistributed by kitbash.

## Projects kitbash works with

| Project | Author | Licence | How kitbash uses it |
|---|---|---|---|
| OptiScaler (https://github.com/optiscaler/OptiScaler; nightlies: https://github.com/optiscaler/OptiScaler-nightly) | OptiScaler contributors | GPL-3.0 | Imported as a pack from GOverlay's copies, the official release, or (for `nr assemble --optiscaler`) an official nightly, and installed unmodified. One file is left out: the v10 nightlies' `Streamlined_fetcher_windows.bat`, which downloads NVIDIA files. kitbash reads `OptiScaler.ini`'s own comments to build its settings editor and reads `OptiScaler.log`. The plain-English setting notes in `optinotes.rs` are kitbash's own wording. |
| DLSSNR-AMD (https://gitlab.com/mochizuki0323/DLSSNR-AMD) | mochizuki0323 | MIT | `nr fetch` downloads its official Linux release from GitLab (SHA-256 from GitLab's package registry). `nr assemble` lays its release files out, unmodified, as an OptiScaler plugin pack. It keeps the licence files the package has (the plugin's DearImGui and Inter licences, the bundled OptiScaler's licence and, from 0.1.1, its `OptiScaler_SOURCE.txt` source offer) in `OptiScaler/Licenses/`. kitbash does not run its model tools or install script. |
| OtterRR, formerly OpenRR-ASI (https://github.com/TheAutomatic/OtterRR; the old address https://github.com/TheAutomatic/OpenRR-ASI redirects there) | TheAutomatic | PolyForm Noncommercial License 1.0.0 (https://polyformproject.org/licenses/noncommercial/1.0.0) for TheAutomatic's own code, packaging, parameter packages and release binaries; its upstream OpenRR and DLSSNR-AMD parts are MIT | `nr fetch` downloads its official GitHub release zip onto your PC (SHA-256 from GitHub). `nr assemble --rr` lays it out, unmodified, in your local pack. **Personal, noncommercial use only.** kitbash never bundles or redistributes it. Its required notices are repeated below. |
| OpenRR (https://github.com/OpenNeuralRendering/OpenRR) | Matheus Ferreira / OpenNR | GPL-3.0-or-later from 0.1.8; MIT for 0.1.0 to 0.1.7 | `nr fetch` downloads its official plugin zip (`openrr-amd-asi-*.zip`) onto your PC. `nr assemble --rr` checks the zip's own `SHA256SUMS.txt` and lays its files out, unmodified, in your local pack. Its `plugins/` folder goes to `OptiScaler/plugins/`, and its `LICENSE` and notices go to `OptiScaler/Licenses/OpenRR_*`. OpenRR is also the upstream of OtterRR's GPU kernels and runtime. |
| GOverlay (https://github.com/benjamimgois/goverlay) | Benjamim Gois and contributors | GPL-3.0 | Optional. kitbash reads and edits GOverlay's settings files and imports the OptiScaler builds GOverlay downloaded. `nr export-goverlay` writes a folder in the layout GOverlay's DLSS-NR mode reads; you copy it in yourself. |
| ngx-fsr4 (https://github.com/eugenesflanagin-spec/ngx-fsr4) | Eugene Flanagin | MIT | The DLSS → FSR 4 tab runs its command line and reads its state and logs. |
| drirc Profile Manager (not yet published) | Eugene Flanagin | MIT | The Driver Profiles tab and `kitbash drirc` run its `--json` command line (schema 1) and parse the reply. kitbash never reads or writes driconf XML itself. |
| Steam, Proton, Wine | Valve, Wine contributors | various | kitbash reads Steam's `libraryfolders.vdf`, app manifests and logs, and edits a prefix's `user.reg`, using its own parsers. |
| Mesa | Mesa contributors | MIT | The `rdna4-glass-flicker` recipe comes from Mesa issue 15005 (https://gitlab.freedesktop.org/mesa/mesa/-/issues/15005). Its option, `radv_flush_inv_db_on_dst_access`, only exists in Mesa builds that carry that patch; kitbash offers the recipe only when the installed Mesa has it. |

## Inside OptiScaler's release archive

OptiScaler's official release archive, which kitbash downloads only when you ask it to, includes AMD FidelityFX and Intel XeSS DLLs under their own licences; kitbash itself ships none of them. The archive's own `Licenses` folder holds each licence. kitbash installs these files unmodified, as part of
the OptiScaler pack, only when you ask it to download or import OptiScaler.

| Component | Owner | Licence (from the upstream source) |
|---|---|---|
| AMD FidelityFX SDK 1.x DLLs (FSR 2/3) | Advanced Micro Devices, Inc. | MIT (FidelityFX SDK 1.x `LICENSE`) |
| AMD FidelityFX SDK 2.x DLLs (`amd_fidelityfx_*.dll`, FSR 3.1/4) | Advanced Micro Devices, Inc. | AMD's FidelityFX SDK licence (github.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK, `docs/license.md`): binary redistribution allowed, no reverse engineering |
| Intel XeSS SDK DLLs (`libxess*.dll`) | Intel Corporation | Intel Simplified Software License, October 2022 (github.com/intel/xess, `LICENSE.txt`): binary redistribution without modification |
| Microsoft DirectX runtime files (`D3D12_Optiscaler/`) | Microsoft Corporation | Microsoft DirectX software license terms (in the archive) |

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

kitbash is built with these crates from crates.io: anyhow, serde, serde_json, serde_yaml_ng, clap, dirs, walkdir,
sha2, hex, rusqlite (with bundled SQLite, public domain), zip, chrono, ureq, sevenz-rust, libc, tempfile (tests), and
Tauri 2 with tauri-plugin-dialog for the GUI. Most of the dependency tree is MIT and/or Apache-2.0; some
crates are under other open-source licences (MPL-2.0, Unicode-3.0, ISC, BSD-3-Clause, Zlib, Unlicense, CDLA-Permissive-2.0, CC0-1.0, Apache-2.0 WITH LLVM-exception).
`cargo metadata` or `cargo tree` lists every crate with its licence.

## Trademarks

DLSS and NVIDIA are trademarks of NVIDIA Corporation. AMD, Radeon, RDNA, FidelityFX and FSR are trademarks of Advanced
Micro Devices, Inc. Steam and Proton are trademarks of Valve Corporation. kitbash is not affiliated with or endorsed by
any of them.
