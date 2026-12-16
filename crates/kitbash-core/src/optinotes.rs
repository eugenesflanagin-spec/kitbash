// kitbash is Copyright (C) 2026 by Eugene Flanagin. Licensed under the MIT License.
//! Plain-English notes for OptiScaler.ini: what a section is for and, for
//! the settings whose comments are terse or missing, what they actually do.
//! Sources: OptiScaler.ini comments, OptiScaler's Config.h and
//! shaders/reproject (github.com/optiscaler/OptiScaler), and testing.

/// One line on what a section is for.
pub fn section(name: &str) -> Option<&'static str> {
    Some(match name.to_ascii_lowercase().as_str() {
        "upscalers" => "Which upscaler OptiScaler runs in place of the game's own, per graphics API.",
        "framegen" => "Frame generation: where the frames come from (input) and which technology makes the in-between ones (output).",
        "fsrfg" => "Tuning for AMD's FSR frame generation output: pacing, async compute and debug overlays.",
        "xefg" => "Tuning for Intel's XeSS frame generation output.",
        "dlssg" => "Settings used when the game's own DLSS frame generation (through Streamline) is involved.",
        "optifg" => "OptiScaler's own frame generation helpers, mostly the HUD fix that keeps menus and text from smearing.",
        "fsrfginputs" => "How OptiScaler treats a game's own FSR frame generation calls.",
        "nvngxfg" => "The NVIDIA-style frame generation provider (DLSS Enabler style) used with nvngxfg input.",
        "reprojection" => "Experimental reprojection: re-aims the last frame to the newest mouse movement so the picture reacts faster (generated frames only).",
        "framerate" => "OptiScaler's built-in frame rate limiter.",
        "xess" => "Intel XeSS upscaler options.",
        "fsr" => "AMD FSR upscaler options (FSR 2/3/4): camera values, model choice, and FSR 4 specifics.",
        "dlss" => "NVIDIA DLSS options, mainly forcing render presets (only matters when DLSS itself is the upscaler).",
        "dlssd" => "DLSS Ray Reconstruction (DLSS-D) presets.",
        "logging" | "log" => "OptiScaler's log file: whether it's written and how detailed. Needed to confirm it loaded.",
        "sharpness" => "Sharpening applied after upscaling.",
        "cas" => "AMD Contrast-Adaptive Sharpening (CAS/RCAS) details, including motion-based sharpening.",
        "outputscaling" => "Render above the screen resolution and scale down (supersampling) for a sharper image.",
        "initflags" => "Overrides for the flags the game passes when it creates the upscaler (HDR, depth direction, motion vector size…). Leave on auto unless the image looks wrong.",
        "upscaleratio" => "Force one fixed upscale ratio regardless of the quality mode the game picks.",
        "qualityoverrides" => "Change the render-resolution ratio each quality mode uses.",
        "drs" => "Dynamic resolution limits.",
        "menu" => "OptiScaler's in-game overlay menu (opened with the Insert key by default) and FPS counter.",
        "hooks" => "Low-level ways OptiScaler hooks into the game. Change only for a specific game that needs it.",
        "spoofing" => "Make the game see a different GPU (by default an NVIDIA RTX 4090) so it offers DLSS on AMD or Intel.",
        "fakenvapi" => "fakenvapi stands in for NVIDIA's driver API, so Reflex and DLSS menus work on AMD/Intel and can be mapped to AntiLag 2 or XeLL.",
        "nvapi" => "Tweaks for the real NVIDIA driver API.",
        "inputs" => "Which upscaler calls from the game OptiScaler intercepts (DLSS, XeSS, FSR 2/3, FidelityFX). Off means the game's calls pass through untouched.",
        "plugins" => "Extra mods OptiScaler can load for you: ASI plugins (DLSSNR-AMD, OtterRR, OpenRR), ReShade, Special K.",
        "flipmeter" => "OptiScaler v10's Flip Meter frame generation output: how many frames it adds (MFG), or a fixed target frame rate.",
        "dx11withdx12" => "Options for running a DX12 upscaler inside a DX11 game.",
        "hotfix" => "Fixes for specific game problems (colour glitches, broken overlays, odd resource states). Most games need none.",
        "libraries" => "Where OptiScaler looks for the DLLs it loads. auto = beside the game or in the OptiScaler folder.",
        "processfilter" => "Limit OptiScaler to (or keep it out of) particular executables.",
        "magnifier" => "A zoom window for inspecting image quality.",
        "mipmap" => "Texture mipmap (LOD) bias, so textures stay sharp at the lower render resolution.",
        "anisotropy" => "Force texture anisotropic filtering.",
        "hdr" => "HDR output overrides.",
        "v-sync" => "Override the game's V-Sync.",
        _ => return None,
    })
}

/// A fuller explanation of one setting, where the ini says too little.
pub fn key(section: &str, name: &str) -> Option<&'static str> {
    let s = section.to_ascii_lowercase();
    Some(match (s.as_str(), name.to_ascii_lowercase().as_str()) {
        // Upscalers
        ("upscalers", "dx12upscaler") => "The upscaler used in DirectX 12 games. ffx is AMD's FidelityFX upscaler and covers FSR 2.3, 3.1 and 4.x (FSR 4 on RDNA 4). xess = Intel XeSS, dlss = NVIDIA DLSS (NVIDIA GPUs only), fsr21/fsr22 = older standalone FSR 2 builds.",
        ("upscalers", "dx11upscaler") => "The upscaler used in DirectX 11 games. Options marked _12 run the DX12 version through a DX11-on-12 bridge; the plain ones run natively in DX11.",
        ("upscalers", "vulkanupscaler") => "The upscaler used in Vulkan games.",
        // Frame generation
        ("framegen", "enabled") => "Master switch for OptiScaler's frame generation. On auto it follows the game's own frame generation setting when the input is dlssg.",
        ("framegen", "fginput") => "Where frame generation gets its data. dlssg/nvngxfg use the game's own DLSS frame generation hooks, fsrfg the game's FSR frame generation, upscaler builds it from the upscaler's inputs (works in games without any frame generation, but needs the HUD fix to keep the UI clean). nofg = off.",
        ("framegen", "fgoutput") => "The technology that actually makes the generated frames: fsrfg (AMD FSR frame generation), xefg (Intel XeSS frame generation), dlssg (NVIDIA, needs a supported GPU). nofg = off.",
        ("framegen", "rectleft") | ("framegen", "recttop") | ("framegen", "rectwidth") | ("framegen", "rectheight") =>
            "Limit frame generation to a rectangle of the screen, in pixels (left, top, width, height). auto = the whole screen; only useful for games that draw letterboxing or a fixed UI area.",
        ("framegen", "drawuioverfg") => "Draw the game's UI on top of the generated frames instead of letting it be interpolated, so text and HUD stay crisp. Needs Hudless (a UI-free copy of the frame) and a UI texture; mostly for FSR frame generation.",
        // DLSSG
        ("dlssg", "interpolationcount") => "How many frames are generated between real ones: 1 = 2X, 2 = 3X, 3 = 4X (multi frame generation).",
        ("dlssg", "usegamesreflexmarkers") => "Use the timing markers the game sends to Reflex for frame pacing when DLSS frame generation is active. On by default; turn off only if pacing is erratic in a game whose markers are broken.",
        // Reprojection
        ("reprojection", "fillmode") => "What to draw in the gaps that open at the screen edges and behind objects when the frame is re-aimed. dithering (default) blends noise into the gap, strech pulls the edge pixels outward, soft fades the edge, noise fills with noise, debug paints the gaps so you can see them.",
        ("reprojection", "depthcutoff") => "Depth difference (0 to 1) above which a pixel counts as being on a different object, so near and far things aren't smeared together. Default 0.1; lower it if edges smear, raise it if surfaces tear apart.",
        ("reprojection", "cutoffexpand") => "Grow the area around depth edges that gets treated as a gap by this many pixels (default 1). Higher hides haloing around edges at the cost of more filled-in area.",
        ("reprojection", "latelatch") => "Read the newest mouse movement at the very last moment, when the GPU runs the reprojection, instead of when the frame was prepared. Lowest latency; on by default.",
        ("reprojection", "directioncache") => "Remember what was previously visible in each direction so gaps can be filled with real image data instead of guesses. On by default.",
        ("reprojection", "parallaxauto") => "Estimate how far the camera moved (not just turned) from the motion vectors, so close objects shift more than distant ones. On by default.",
        ("reprojection", "parallaxscale") => "Manual camera-movement scale, used only when ParallaxAuto is off. 0 = correct for turning only (no movement).",
        ("reprojection", "thirdpersondetection") => "Detect third-person cameras that orbit around the character and reproject around that pivot point instead of the camera itself. On by default.",
        // Menu
        ("menu", "customtabenabled") => "Show the Custom tab in OptiScaler's overlay menu: one page that gathers the boxes listed in CustomTabCards.",
        ("menu", "customtabcards") => "Which boxes appear on the Custom tab, as comma-separated ids, e.g. upscaler,sharpness,fg_selection,fg_fsrfg,framerate.",
        ("menu", "shortcutkey") => "Key that opens OptiScaler's overlay menu, as a Windows virtual-key code. auto = 0x2D (Insert); 0x24 = Home, 0x08 = Backspace; -1 disables the key.",
        // Inputs
        ("inputs", "enabledlssinputs") => "Intercept the game's DLSS calls and answer them with the upscaler chosen above (this is how DLSS games get FSR 4). false lets DLSS calls reach whatever runtime is installed, e.g. the ngx-fsr4 stand-in.",
        ("inputs", "enablefsr2inputs") => "Intercept the game's FSR 2 calls and answer them with the chosen upscaler.",
        ("inputs", "enablefsr3inputs") => "Intercept the game's FSR 3 calls and answer them with the chosen upscaler.",
        ("inputs", "enableffxinputs") => "Intercept calls to AMD's FidelityFX API (amd_fidelityfx_dx12.dll), which FSR 3.1+ games use.",
        ("inputs", "enablexessinputs") => "Intercept the game's XeSS calls and answer them with the chosen upscaler.",
        // Spoofing
        ("spoofing", "dxgi") => "Make the graphics API (DXGI) report the spoofed GPU to the game. On by default on AMD/Intel; this is what makes most games offer DLSS.",
        ("spoofing", "streamlinespoofing") => "Spoof the GPU only for NVIDIA Streamline (the DLSS/Reflex framework), even with DXGI spoofing off. Often enough for DLSS to appear without lying to the whole game.",
        ("spoofing", "spoofedvendorid") => "GPU maker the game is told about: 0x10de = NVIDIA (default), 0x1002 = AMD, 0x8086 = Intel.",
        ("spoofing", "spoofeddeviceid") => "GPU model the game is told about: 0x2684 = RTX 4090 (default), 0x7550 = RX 9070 XT, 0xE20B = Arc B580.",
        ("spoofing", "dxgivram") => "Report this much video memory (in GB) to the game; some games limit settings by VRAM.",
        // fakenvapi
        ("fakenvapi", "usefakenvapi") => "Load fakenvapi when there's no real NVIDIA driver API. Needed on AMD/Intel for Reflex options and sometimes for DLSS or DLSS frame generation to appear.",
        // FSR
        ("fsr", "fsr4model") => "Which FSR 4 neural network to run. FP8 is the full-quality model for RDNA 4; INT8 variants run on GPUs without FP8 (slower or slightly softer). auto picks the best your GPU supports.",
        ("fsr", "camerafar") | ("fsr", "cameranear") | ("fsr", "verticalfov") | ("fsr", "horizontalfov") =>
            "Camera values FSR uses to judge depth. Games using DLSS don't pass these, so OptiScaler guesses; change them only if FSR shows ghosting on distant or very close objects.",
        // Sharpness
        ("sharpness", "sharpness") => "Strength of sharpening after upscaling, 0.0 (none) to 1.0 (RCAS can go to 1.3). auto = 0.3.",
        ("sharpness", "overridesharpness") => "Use the Sharpness value here instead of whatever the game asks for.",
        // Upscale ratio / quality
        ("upscaleratio", "upscaleratiooverrideenabled") => "Force the single ratio below for every quality mode. 1.5 renders at 1/1.5 of the screen width (about 67%), 2.0 at half.",
        ("qualityoverrides", "qualityratiooverrideenabled") => "Use the per-mode ratios below instead of the standard ones (Quality 1.5, Balanced 1.7, Performance 2.0, Ultra Performance 3.0).",
        // Output scaling
        ("outputscaling", "enabled") => "Upscale to a resolution above your screen and scale back down (supersampling): sharper image, lower FPS.",
        ("outputscaling", "multiplier") => "How far above the screen resolution to render the upscaler output, e.g. 1.5 = 150%.",
        // Framerate
        ("framerate", "frameratelimit") => "Cap the frame rate (frames per second). auto/0 = no limit. With frame generation on, this caps the final displayed rate.",
        // Log
        ("log", "logtofile") => "Write OptiScaler.log beside the game: what OptiScaler did at start-up and while running. It grows over a session, so turn it off when you no longer need it.",
        ("log", "loglevel") => "How much goes in the log: 0 Trace (everything) to 4 Error (problems only). 2 Info is a good everyday level.",
        // Init flags
        ("initflags", "depthinverted") => "Tell the upscaler the depth buffer is reversed (near = 1, far = 0). Only change if objects ghost or sparkle badly; auto uses what the game says.",
        ("initflags", "hdr") => "Tell the upscaler the image is HDR. Wrong values make colours blow out or look washed out.",
        ("initflags", "autoexposure") => "Let the upscaler work out exposure itself instead of using the game's. Can fix flickering brightness in some games.",
        ("initflags", "displayresolution") => "Motion vectors are at screen resolution rather than render resolution.",
        // Hotfix
        ("hotfix", "colorresourcebarrier") => "Fixes the 'rainbow colours' glitch in some Unreal Engine games on AMD: set to 4 (render target state).",
        ("hotfix", "motionvectorresourcebarrier") => "Companion to ColorResourceBarrier for Unreal Engine games on AMD: set to 8 (unordered access state).",
        ("hotfix", "depthresourcebarrier") | ("hotfix", "colormaskresourcebarrier") | ("hotfix", "exposureresourcebarrier") | ("hotfix", "outputresourcebarrier") =>
            "Force the D3D12 resource state OptiScaler assumes for this texture (same idea as ColorResourceBarrier). Only for a game whose image is corrupted; leave on auto otherwise.",
        // ASI plugins (OptiScaler v10)
        ("plugins", "path") => "Where OptiScaler looks for plugins. auto = the plugins folder inside OptiScaler's own folder (OptiScaler\\plugins\\ in v10). NR/RR plugins from kitbash packs live there.",
        ("plugins", "loadasiplugins") => "Load the .asi files in the plugins folder. DLSSNR-AMD, OtterRR and OpenRR are ASI plugins: without true they do nothing (kitbash plugins GAME --load-on sets it).",
        ("plugins", "lateasipluginsdelay") => "Seconds before OptiScaler loads the plugins whose names end in -loadlate (default 30). RR plugins (OtterRR, OpenRR) must NOT be renamed to load late: they have to be there when the game creates its device.",
        // Flip Meter (OptiScaler v10)
        ("flipmeter", "interpolationcount") => "How many frames the Flip Meter output adds per real frame: 1 = 2X, 2 = 3X up to 5 = 6X. More than 1 needs a Windows driver registry value (see the ini comment), so under Proton keep 1.",
        ("flipmeter", "targetfps") => "A fixed output frame rate instead of a fixed count; needs VRR. Set it a little below the display's refresh rate. 0 = off.",
        // DLSS presets
        ("dlss", "renderpresetoverride") => "Force the DLSS render preset below instead of the game's choice (presets K/J are the newer transformer model). Only matters when DLSS itself is the upscaler.",
        _ => return None,
    })
}

/// Values for settings whose comments don't list them (from OptiScaler's source).
pub fn options(section: &str, name: &str) -> Option<&'static [(&'static str, &'static str)]> {
    const BOOL: &[(&str, &str)] = &[("true", ""), ("false", "")];
    Some(match (section.to_ascii_lowercase().as_str(), name.to_ascii_lowercase().as_str()) {
        ("reprojection", "fillmode") => &[
            ("dithering", "Blend noise into the gaps (default)"),
            ("strech", "Stretch the edge pixels outward"),
            ("soft", "Fade the edges softly"),
            ("noise", "Fill gaps with noise"),
            ("debug", "Paint the gaps so you can see them"),
        ],
        ("reprojection", "latelatch" | "directioncache" | "parallaxauto" | "thirdpersondetection")
        | ("menu", "customtabenabled")
        | ("dlssg", "usegamesreflexmarkers")
        | ("plugins", "loadasiplugins" | "loadspecialk" | "loadreshade") => BOOL,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_match_case_insensitively() {
        assert!(section("Reprojection").is_some());
        assert!(key("Reprojection", "FillMode").unwrap().contains("dithering"));
        assert!(key("FrameGen", "RectTop").is_some());
        assert!(key("Nope", "Nope").is_none());
        // OptiScaler v10's plugin and Flip Meter keys
        assert!(section("FlipMeter").is_some());
        assert!(key("Plugins", "LateAsiPluginsDelay").unwrap().contains("must NOT"));
        assert!(key("Plugins", "LoadAsiPlugins").is_some() && key("FlipMeter", "TargetFps").is_some());
        assert_eq!(options("Plugins", "LoadAsiPlugins").map(|o| o.len()), Some(2));
    }
}
