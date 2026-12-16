// kitbash is Copyright (C) 2026 by Eugene Flanagin. Licensed under the MIT License.
// GOverlay, Launch log, DLSS versions, Setup and DLSS → FSR 4 tabs.
// Uses app.js helpers: $, esc, call, invoke, dialog, games, toast.

const onTab = (id, fn) =>
  document.querySelector(`nav button[data-tab="${id}"]`).addEventListener("click", () => fn());

const isOn = (v) => v === "1" || v === "true";

// ---------- GOverlay ----------
let govSub = "config";
let govStatus = null;

async function loadGoverlay() {
  govStatus = await call("gov_status");
  const s = govStatus;
  const govCmd = s.installed ? "" : await call("install_command", { name: "goverlay" });
  $("#gov-head").innerHTML = s.installed
    ? `<div class="row"><h3 style="margin:0">GOverlay</h3><span class="chip managed">found</span><span class="grow"></span>
         <button id="gov-open">Open folder</button></div>
       <div class="muted">kitbash edits GOverlay's global launch config, MangoHud and OptiScaler settings directly (a dated backup is kept the first time each file changes each day). Changes apply at the next game launch.</div>
       ${s.warnings.map((w) => `<div class="warn">⚠ ${esc(w)}</div>`).join("")}`
    : `<h3>GOverlay isn't installed</h3>
       <div class="muted">That's fine: kitbash doesn't need it. Without GOverlay, kitbash installs OptiScaler itself (Setup → Get OptiScaler) and writes the DLL override into each game's prefix, so no launch wrapper or launch options are needed.</div>
       <div class="row"><code class="cmd" style="display:inline-block">${esc(govCmd)}</code><button id="gov-copy">Copy install command</button><button id="gov-setup">Open Setup</button></div>`;
  if ($("#gov-open")) $("#gov-open").onclick = () => call("open", { target: s.dir });
  if ($("#gov-copy")) $("#gov-copy").onclick = async () => (await navigator.clipboard.writeText(govCmd), toast("Copied."));
  if ($("#gov-setup")) $("#gov-setup").onclick = () => document.querySelector('nav button[data-tab="setup"]').click();
  if (!s.installed) {
    $("#gov-sub").innerHTML = $("#gov-panel").innerHTML = "";
    return;
  }
  const subs = [
    ["config", "Launch config"],
    ["env", "Environment"],
    ...(s.mangohud ? [["mango", "MangoHud"]] : []),
    ...(s.optiscaler_ini ? [["opti", "OptiScaler (global)"]] : []),
  ];
  $("#gov-sub").innerHTML = subs.map(([id, l]) => `<button data-govsub="${id}" class="${id === govSub ? "on" : ""}">${esc(l)}</button>`).join("");
  $("#gov-sub").querySelectorAll("[data-govsub]").forEach(
    (b) =>
      (b.onclick = () => {
        govSub = b.dataset.govsub;
        loadGoverlay();
      })
  );
  ({ config: govConfig, env: govEnv, mango: govMango, opti: govOpti }[govSub] || govConfig)();
}

const GOV_FLAGS = new Set(["GOVERLAY_MANGOHUD", "GOVERLAY_OPTISCALER", "PRESERVE_INI", "OPT_UNMANAGED_INI", "GOVERLAY_TWEAKS", "gamemode", "winedetectionenable", "GOVERLAY_LOSSLESS"]);
const GOV_CHOICES = {
  OPT_CHANNEL: [["0", "Stable"], ["1", "Edge (nightly)"]],
  DLL: ["dxgi.dll", "winmm.dll", "version.dll", "dbghelp.dll", "d3d12.dll", "wininet.dll", "winhttp.dll", "OptiScaler.asi"].map((d) => [d, d]),
};

function govConfig() {
  const edits = {};
  const box = $("#gov-panel");
  box.innerHTML = `<div class="opti-grid">${govStatus.config
    .map((k) => {
      let input;
      if (GOV_FLAGS.has(k.key) && ["0", "1", "true", "false"].includes(k.value)) {
        input = `<input type="checkbox" data-gk="${esc(k.key)}" data-style="${k.value === "true" || k.value === "false" ? "word" : "num"}" ${isOn(k.value) ? "checked" : ""}>`;
      } else if (GOV_CHOICES[k.key]) {
        const opts = GOV_CHOICES[k.key].some(([v]) => v === k.value) ? GOV_CHOICES[k.key] : [[k.value, k.value], ...GOV_CHOICES[k.key]];
        input = `<select data-gk="${esc(k.key)}">${opts.map(([v, l]) => `<option value="${esc(v)}" ${v === k.value ? "selected" : ""}>${esc(l)}</option>`).join("")}</select>`;
      } else {
        input = `<input data-gk="${esc(k.key)}" value="${esc(k.value)}" ${/^-?\d+$/.test(k.value) ? 'type="number"' : ""}>`;
      }
      return `<label class="opti-key"><span>${esc(k.key)}</span>${input}<small class="muted">${esc(k.help || "")}</small></label>`;
    })
    .join("")}</div><div class="row"><button id="gov-save" class="primary" disabled>Save changes</button></div>`;
  box.onchange = (ev) => {
    const t = ev.target.closest("[data-gk]");
    if (!t) return;
    const orig = govStatus.config.find((k) => k.key === t.dataset.gk).value;
    const v = t.type === "checkbox" ? (t.dataset.style === "word" ? (t.checked ? "true" : "false") : t.checked ? "1" : "0") : t.value;
    if (v === orig) delete edits[t.dataset.gk];
    else edits[t.dataset.gk] = v;
    $("#gov-save").disabled = !Object.keys(edits).length;
  };
  $("#gov-save").onclick = async () => {
    govStatus = await call("gov_set_config", { changes: Object.entries(edits) });
    toast("Saved bgmod.conf. Applies at the next game launch.");
    loadGoverlay();
  };
}

function govEnv() {
  let rows = govStatus.env.map((e) => ({ ...e, on: true }));
  const box = $("#gov-panel");
  const draw = () => {
    box.innerHTML = `<p class="muted sec-help">GOverlay exports these to every game it launches. A bare word (no =) is a <b>launch wrapper</b>: the game runs through that command, and if it's missing every launch fails with exit code 127. Untick a row to drop it.</p>
      ${rows
        .map(
          (e, i) => `<div class="env-row ${e.value == null ? "wrapper" : ""}">
            <input type="checkbox" data-eon="${i}" ${e.on ? "checked" : ""}>
            <input class="k" data-ekey="${i}" value="${esc(e.key)}">
            ${e.value == null ? `<span class="muted">launch wrapper ${e.found === false ? '<span class="bad">· not installed</span>' : ""}</span>` : `<input data-eval="${i}" value="${esc(e.value)}">`}
            <button data-edel="${i}" class="danger">✕</button>
            ${e.help ? `<small class="muted help">${esc(e.help)}</small>` : ""}</div>`
        )
        .join("")}
      <div class="row" style="margin-top:8px"><input id="env-new-k" placeholder="NEW_VARIABLE"><input id="env-new-v" placeholder="value"><button id="env-add">Add</button>
        <span class="grow"></span><button id="env-save" class="primary">Save environment</button></div>`;
  };
  draw();
  box.oninput = (ev) => {
    const t = ev.target;
    if (t.dataset.ekey != null) rows[t.dataset.ekey].key = t.value;
    if (t.dataset.eval != null) rows[t.dataset.eval].value = t.value;
  };
  box.onchange = (ev) => {
    if (ev.target.dataset.eon != null) rows[ev.target.dataset.eon].on = ev.target.checked;
  };
  box.onclick = async (ev) => {
    const t = ev.target;
    if (t.dataset.edel != null) {
      rows.splice(Number(t.dataset.edel), 1);
      draw();
    } else if (t.id === "env-add") {
      const k = $("#env-new-k").value.trim();
      if (!k) return;
      if (/^[#;]/.test(k) || /[=\[\]\s]/.test(k)) return toast("Variable names can't contain spaces, =, [ ] or start with # / ;", true);
      // new rows are always variables (an empty value is written as KEY=);
      // a bare word would become a launch wrapper and break every launch
      rows.push({ key: k, value: $("#env-new-v").value, help: "", on: true, found: null });
      draw();
    } else if (t.id === "env-save") {
      const entries = rows.filter((r) => r.on && r.key.trim()).map((r) => [r.key.trim(), r.value == null ? null : r.value]);
      govStatus = await call("gov_set_env", { entries });
      toast("Saved GOverlay's environment. Applies at the next launch.");
      loadGoverlay();
    }
  };
}

async function govMango() {
  const list = await call("gov_mango");
  const edits = {};
  const box = $("#gov-panel");
  box.innerHTML = `<p class="muted sec-help">GOverlay's MangoHud.conf. Ticked options are active; a value can be changed where the option takes one.</p>
    <div class="opti-grid" style="grid-template-columns:repeat(auto-fill,minmax(240px,1fr))">${list
      .map(
        (m) => `<label class="row"><input type="checkbox" data-mk="${esc(m.key)}" ${m.enabled ? "checked" : ""}>
          <span class="mono">${esc(m.key)}</span>${m.value != null ? `<input data-mv="${esc(m.key)}" value="${esc(m.value)}" style="width:110px">` : ""}</label>`
      )
      .join("")}</div><div class="row"><button id="mango-save" class="primary" disabled>Save changes</button></div>`;
  box.onchange = box.oninput = (ev) => {
    const key = ev.target.dataset.mk || ev.target.dataset.mv;
    if (!key) return;
    const m = list.find((x) => x.key === key);
    const en = box.querySelector(`[data-mk="${CSS.escape(key)}"]`).checked;
    const vi = box.querySelector(`[data-mv="${CSS.escape(key)}"]`);
    const val = vi ? vi.value : null;
    if (en === m.enabled && val === m.value) delete edits[key];
    else edits[key] = [key, en, val];
    $("#mango-save").disabled = !Object.keys(edits).length;
  };
  box.onclick = async (ev) => {
    if (ev.target.id !== "mango-save") return;
    await call("gov_set_mango", { changes: Object.values(edits) });
    toast("Saved MangoHud.conf.");
    govMango();
  };
}

// Colour groups for OptiScaler sections, so related ones read together.
const OPTI_GROUPS = [
  ["upscale", "Upscaling & image", ["upscalers", "fsr", "xess", "dlss", "dlssd", "sharpness", "cas", "outputscaling", "upscaleratio", "qualityoverrides", "drs", "initflags", "mipmap", "anisotropy"]],
  ["fg", "Frame generation", ["framegen", "fsrfg", "xefg", "flipmeter", "dlssg", "optifg", "fsrfginputs", "nvngxfg", "reprojection", "framerate"]],
  ["compat", "Compatibility & spoofing", ["spoofing", "fakenvapi", "nvapi", "inputs", "hooks", "libraries", "dx11withdx12", "plugins", "processfilter"]],
  ["display", "Menu & display", ["menu", "hdr", "v-sync", "magnifier"]],
  ["fix", "Fixes & logging", ["hotfix", "log"]],
];
const optiGroup = (sec) => (OPTI_GROUPS.find(([, , list]) => list.includes(sec.toLowerCase())) || ["other"])[0];

async function govOpti() {
  const doc = await call("gov_opti");
  const edits = {};
  const box = $("#gov-panel");
  const bySec = {};
  doc.keys.forEach((k) => (bySec[k.section] ||= []).push(k));
  const described = doc.keys.filter((k) => k.note || (k.about || []).length || k.default).length;
  box.innerHTML = `<p class="muted sec-help">The OptiScaler.ini GOverlay copies into games (${esc(doc.path)}). With PRESERVE_INI on, a game keeps its own copy once it exists.
      Pick a value from each list, or type any value in the box beside it. ${described} of ${doc.keys.length} settings have a description.</p>
    <div class="opti-legend">${OPTI_GROUPS.map(([id, label]) => `<span class="opti-grp g-${id}">${esc(label)}</span>`).join("")}</div>
    <div class="row opti-tools"><input id="opti-q" type="search" placeholder="Filter settings and descriptions…">
      <label><input id="opti-changed" type="checkbox"> Only settings not on auto</label>
      <button id="opti-expand">Expand all</button><span class="grow"></span>
      <button id="opti-save" class="primary" disabled>Save changes</button></div>
    ${Object.entries(bySec)
      .map(
        ([sec, ks], i) => `<details data-sec="${esc(sec)}" class="opti-sec g-${optiGroup(sec)}" ${i === 0 ? "open" : ""}><summary><b class="opti-sec-name">[${esc(sec)}]</b> <span class="muted">${ks.length} settings${
          ks.some((k) => k.value.toLowerCase() !== "auto") ? ` · ${ks.filter((k) => k.value.toLowerCase() !== "auto").length} changed from auto` : ""
        }</span>${ks[0].section_note ? `<div class="opti-sec-note">${esc(ks[0].section_note)}</div>` : ""}
        <div class="opti-catalog">${ks
          .map(
            (k) => `<a href="#" class="opti-chip ${k.value.toLowerCase() !== "auto" ? "set" : ""}" data-jump="${esc(sec + "." + k.name)}"
              title="${esc((k.note || (k.about || [])[0] || "") + (k.value.toLowerCase() !== "auto" ? `\nCurrently: ${k.value}` : ""))}">${esc(k.name)}${
              k.value.toLowerCase() !== "auto" ? ` <span class="mono">= ${esc(k.value.length > 14 ? k.value.slice(0, 13) + "…" : k.value)}</span>` : ""
            }</a>`
          )
          .join("")}</div></summary>
        <div class="opti-grid">${ks
          .map((k) => {
            const id = `${sec}.${k.name}`;
            return `<div class="opti-key" id="ok-${esc(id)}" data-notauto="${k.value.toLowerCase() !== "auto" ? 1 : 0}"
                data-search="${esc((sec + " " + k.name + " " + (k.note || "") + " " + k.help.join(" ")).toLowerCase())}">
              <div class="opti-head"><b class="mono">${esc(k.name)}</b>${k.value.toLowerCase() !== "auto" ? ' <span class="chip opti">set</span>' : ""}</div>
              ${optiControl(k, k.value, `data-ok="${esc(id)}"`)}
              ${optiAbout(k)}</div>`;
          })
          .join("")}</div></details>`
      )
      .join("")}`;
  bindOptiControls(box);
  // other GOverlay sub-tabs share this panel; here clicks only matter for catalog chips
  box.onclick = (ev) => {
    const a = ev.target.closest("[data-jump]");
    if (!a) return;
    ev.preventDefault();
    ev.stopPropagation();
    const d = a.closest("details");
    d.open = true;
    const card = document.getElementById("ok-" + a.dataset.jump);
    if (!card) return;
    card.style.display = "";
    card.scrollIntoView({ behavior: "smooth", block: "center" });
    card.classList.add("flash");
    setTimeout(() => card.classList.remove("flash"), 1200);
  };
  const filter = () => {
    const q = $("#opti-q").value.toLowerCase();
    const onlySet = $("#opti-changed").checked;
    box.querySelectorAll(".opti-key").forEach((l) => {
      l.style.display = (!q || l.dataset.search.includes(q)) && (!onlySet || l.dataset.notauto === "1") ? "" : "none";
    });
    box.querySelectorAll("details[data-sec]").forEach((d) => {
      const any = [...d.querySelectorAll(".opti-key")].some((l) => l.style.display !== "none");
      d.style.display = any ? "" : "none";
      if (q || onlySet) d.open = any;
    });
  };
  $("#opti-q").oninput = filter;
  $("#opti-changed").onchange = filter;
  $("#opti-expand").onclick = () => {
    const ds = [...box.querySelectorAll("details[data-sec]")];
    const open = !ds.every((d) => d.open);
    ds.forEach((d) => (d.open = open));
    $("#opti-expand").textContent = open ? "Collapse all" : "Expand all";
  };
  box.oninput = (ev) => {
    const t = ev.target.closest("[data-ok]");
    if (!t) return;
    const [sec, ...rest] = t.dataset.ok.split(".");
    const name = rest.join(".");
    const orig = doc.keys.find((k) => k.section === sec && k.name === name).value;
    t.classList.toggle("changed", t.value !== orig);
    if (t.value === orig) delete edits[t.dataset.ok];
    else edits[t.dataset.ok] = [sec, name, t.value];
    $("#opti-save").disabled = !Object.keys(edits).length;
    $("#opti-save").textContent = Object.keys(edits).length ? `Save ${Object.keys(edits).length} change${Object.keys(edits).length > 1 ? "s" : ""}` : "Save changes";
  };
  $("#opti-save").onclick = async () => {
    await call("gov_set_opti", { changes: Object.values(edits) });
    toast("Saved GOverlay's OptiScaler.ini.");
    govOpti();
  };
}
onTab("goverlay", loadGoverlay);

// ---------- Launch log ----------
let llSelected = "";
let llTimer = null;

function llFill() {
  const list = games.filter((g) => g.steam_appid).sort((a, b) => a.title.localeCompare(b.title));
  $("#ll-game").innerHTML =
    `<option value="">Whatever Steam launched last</option>` +
    list.map((g) => `<option value="${g.steam_appid}" ${String(g.steam_appid) === llSelected ? "selected" : ""}>${esc(g.title)}</option>`).join("");
}

function llLines(lines, problemsOnly) {
  return lines
    .filter((l) => !problemsOnly || l.level !== "info")
    .map((l) => `<div class="ll-line ${esc(l.level)}">${l.time ? `<span class="t">${esc(l.time)}</span>` : ""}${esc(l.text)}</div>`)
    .join("");
}

async function llRefresh() {
  clearTimeout(llTimer);
  if (!$("#launchlog").classList.contains("on")) return;
  let l;
  try {
    l = await invoke("launch_log", { appid: llSelected ? Number(llSelected) : null });
  } catch (e) {
    $("#ll-verdict").innerHTML = `<div class="warn">${esc(e)}</div>`;
    return;
  }
  const lastExit = l.exits.find((e) => e.main) || l.exits[l.exits.length - 1];
  const bad = !l.running && lastExit && lastExit.code !== 0 && lastExit.code !== -1;
  $("#ll-verdict").innerHTML = `<div class="row"><span class="verdict ${l.running ? "ok" : bad ? "bad" : ""}">${esc(l.verdict)}</span><span class="grow"></span>
      <span class="muted">${esc(l.title || "")}${l.appid ? ` · app ${l.appid}` : ""}${l.started ? ` · started ${esc(l.started)}` : ""}</span></div>`;
  const po = $("#ll-errors").checked;
  const keepScroll = $("#ll-steam") && $("#ll-steam").scrollTop + $("#ll-steam").clientHeight >= $("#ll-steam").scrollHeight - 20;
  $("#ll-body").innerHTML = `
    <h3>Steam &amp; GOverlay launch steps</h3>
    <div id="ll-steam" class="ll-box">${llLines(l.steam, po) || '<div class="muted ll-line">Nothing logged yet.</div>'}</div>
    ${
      l.exits.length
        ? `<h3>Exit codes</h3><table><tr><th>Time</th><th>Code</th><th>Meaning</th></tr>${l.exits
            .filter((e) => e.main)
            .map((e) => `<tr><td>${esc(e.time)}</td><td class="mono ${e.code !== 0 && e.code !== -1 ? "bad" : ""}">${e.code}</td><td><b>launch command:</b> ${esc(e.meaning)}</td></tr>`)
            .join("")}</table>${
            l.exits.some((e) => !e.main)
              ? `<details><summary class="muted">${l.exits.filter((e) => !e.main).length} helper processes</summary><table>${l.exits
                  .filter((e) => !e.main)
                  .map((e) => `<tr><td>${esc(e.time)}</td><td class="mono">${e.code}</td><td>PID ${e.pid}: ${esc(e.meaning)}</td></tr>`)
                  .join("")}</table></details>`
              : ""
          }`
        : ""
    }
    ${l.files
      .map(
        (f) => `<details ${f.fresh ? "open" : ""}><summary><b>${esc(f.name)}</b> ${f.fresh ? '<span class="chip managed">written during this launch</span>' : `<span class="muted">last written ${esc(f.modified)}</span>`}
          <span class="muted mono">${esc(f.path)}</span></summary><div class="ll-box">${llLines(f.lines, po)}</div></details>`
      )
      .join("")}`;
  const box = $("#ll-steam");
  if (box && (keepScroll || keepScroll === undefined || keepScroll === null)) box.scrollTop = box.scrollHeight;
  if ($("#ll-live").checked) llTimer = setTimeout(llRefresh, 2000);
}

onTab("launchlog", () => {
  llFill();
  llRefresh();
});
$("#ll-game").onchange = () => {
  llSelected = $("#ll-game").value;
  llRefresh();
};
$("#ll-live").onchange = llRefresh;
$("#ll-errors").onchange = llRefresh;
$("#ll-refresh").onclick = llRefresh;
$("#ll-launch").onclick = () => {
  const id = llSelected || (games.find((g) => g.steam_appid) || {}).steam_appid;
  if (!llSelected) return toast("Pick a game first.", true);
  call("open", { target: `steam://rungameid/${id}` });
  setTimeout(llRefresh, 1500);
};

// KITBASH_TAB=<id> opens on a tab (after the library has loaded)
invoke("startup_tab").then((t) => {
  if (!t) return;
  // "goverlay:opti" also picks a GOverlay sub-tab
  const [tab, sub] = t.split(":");
  if (tab === "goverlay" && sub) govSub = sub;
  const go = () => {
    const b = document.querySelector(`nav button[data-tab="${CSS.escape(tab)}"]`);
    if (b) b.click();
  };
  setTimeout(go, 1500);
});

// ---------- DLSS versions ----------
let dvSelected = null;
let dvView = null;
const KIND_NAME = { sr: "Super Resolution", rr: "Ray Reconstruction", fg: "Frame Generation" };

function dvGames() {
  const all = $("#dv-all").checked;
  return games.filter((g) => all || g.upscalers.some((u) => u.startsWith("nvngx_dlss"))).sort((a, b) => a.title.localeCompare(b.title));
}

async function loadDlssver() {
  const list = dvGames();
  if (!dvSelected || !list.some((g) => g.key === dvSelected)) dvSelected = list.length ? list[0].key : null;
  $("#dv-game").innerHTML = list.map((g) => `<option value="${esc(g.key)}" ${g.key === dvSelected ? "selected" : ""}>${esc(g.title)}</option>`).join("");
  if (!dvSelected) {
    $("#dv-files").innerHTML = '<div class="muted">No games with DLSS found. Tick "All games" or rescan the library.</div>';
    return;
  }
  const want = dvSelected;
  const v = await call("dlss_view", { game: want });
  if (want !== dvSelected) return;
  dvView = v;
  renderDlssver();
}

const sigLabel = (s) => (s.startsWith("not checked") ? "older signature format" : s);

// Versions for one file (f) or for all files of a kind (f = null).
function dvOptions(kind, current, f) {
  const base = f && dvView.baseline ? dvView.baseline.files.find((b) => b.rel === f.rel) : null;
  return dvView.versions
    .filter((v) => v.kind === kind)
    .map((v) => {
      let label = v.label;
      if (v.id === "baseline") label = f ? `Baseline (${base ? base.version || "?" : f.version || "?"})` : "Baseline (each file's own)";
      const sig = v.id === "baseline" ? (base ? base.signature : "intact") : v.signature;
      return `<option value="${esc(v.id)}" ${v.id === current ? "selected" : ""}>${esc(label)}${sig !== "intact" ? ` · ${esc(sigLabel(sig))}` : ""}</option>`;
    })
    .join("");
}

function renderDlssver() {
  const v = dvView;
  const gov = v.warnings.some((w) => w.includes("PROTON_DLSS_UPGRADE"));
  $("#dv-warn").innerHTML =
    v.warnings.map((w) => `<div class="card warn">⚠ ${esc(w)}</div>`).join("") +
    (gov ? `<div class="row"><button id="dv-noupgrade" class="primary">Turn off Proton's DLSS upgrade (GOverlay, all games)</button></div>` : "") +
    (v.running ? `<div class="card bad">The game is running: close it before changing DLSS files.</div>` : "");
  const kinds = [...new Set(v.files.map((f) => f.kind))];
  $("#dv-files").innerHTML = `<h3>DLSS files in this game</h3>
    <table><tr><th>Kind</th><th>File</th><th>Version</th><th>Signature</th><th>Now</th><th>Change this file</th></tr>${v.files
      .map(
        (f, i) => `<tr><td>${esc(f.kind.toUpperCase())}</td><td class="mono">${esc(f.rel)}${f.optiscaler ? ' <span class="chip opti">OptiScaler copy</span>' : ""}</td>
          <td>${esc(f.version || "?")}</td><td class="${f.signature === "intact" || f.signature.startsWith("not checked") ? "" : "warn"}">${esc(sigLabel(f.signature))}</td>
          <td>${f.matches ? esc(f.matches === "baseline" ? "Baseline" : f.matches) : '<span class="muted">other</span>'}</td>
          <td><div class="row"><select data-dvfile="${i}">${dvOptions(f.kind, v.selected[f.rel] || "baseline", f)}</select><button data-dvapply="${i}" ${v.running ? "disabled" : ""}>Apply</button></div></td></tr>`
      )
      .join("")}</table>
    <h3>All files of a kind</h3>
    ${kinds
      .map(
        (k) => `<div class="row"><b style="width:160px">${esc(KIND_NAME[k] || k)}</b><select data-dvkind="${esc(k)}">${dvOptions(k, "", null)}</select>
          <button data-dvkindapply="${esc(k)}" ${v.running ? "disabled" : ""}>Apply to all ${esc(k.toUpperCase())} files</button></div>`
      )
      .join("")}
    <div class="muted">DLSS 1.x copies (an older, incompatible interface) are kept when applying to all files; change them on their own row. Your choice is copied into the game folder; Baseline puts the game's own files back.</div>`;
  const b = v.baseline;
  $("#dv-base").innerHTML = `<h3>Baseline</h3>${
    b
      ? `<div>Taken ${esc(b.taken_at)} · ${b.files.length} files</div>${b.doubts.map((d) => `<div class="warn">? ${esc(d)}</div>`).join("")}`
      : '<div class="muted">Not taken yet. It is taken automatically before the first change, or now:</div>'
  }<div class="row"><button id="dv-snap" ${v.running ? "disabled" : ""}>${b ? "Retake baseline" : "Take baseline now"}</button></div>`;
  renderProfiles();
}

async function renderProfiles() {
  const p = await call("dlss_profiles");
  const opts = (k) =>
    `<option value="">(leave)</option><option value="baseline">Baseline</option>` +
    [...new Set(dvView.versions.filter((v) => v.kind === k && v.id !== "baseline").map((v) => v.id))].map((id) => `<option value="${esc(id)}">${esc(id)}</option>`).join("");
  $("#dv-prof").innerHTML = `<h3>Profiles</h3>
    <table>${Object.entries(p)
      .map(
        ([n, c]) => `<tr><td><b>${esc(n)}</b></td><td class="mono">${Object.entries(c).map(([k, x]) => `${esc(k)}=${esc(x)}`).join(" ")}</td>
          <td><div class="row"><button data-dvprof="${esc(n)}" ${dvView.running ? "disabled" : ""}>Apply</button>${n === "Baseline" ? "" : `<button data-dvdel="${esc(n)}" class="danger">✕</button>`}</div></td></tr>`
      )
      .join("")}</table>
    <div class="row" style="flex-wrap:wrap"><input id="dv-pname" placeholder="Profile name, e.g. 310.9.16"> SR <select id="dv-psr">${opts("sr")}</select> RR <select id="dv-prr">${opts("rr")}</select> FG <select id="dv-pfg">${opts("fg")}</select> <button id="dv-psave">Save profile</button></div>`;
}

$("#dlssver").addEventListener("click", async (ev) => {
  const t = ev.target;
  const g = dvSelected;
  if (t.dataset.dvapply != null) {
    const f = dvView.files[Number(t.dataset.dvapply)];
    const choice = $(`[data-dvfile="${t.dataset.dvapply}"]`).value;
    dvView = await call("dlss_apply", { game: g, kind: f.kind, choice, rel: f.rel });
    toast(`${f.rel} → ${choice === "baseline" ? "Baseline" : choice}.`);
    renderDlssver();
  } else if (t.dataset.dvkindapply) {
    const k = t.dataset.dvkindapply;
    const choice = $(`[data-dvkind="${k}"]`).value;
    dvView = await call("dlss_apply", { game: g, kind: k, choice, rel: null });
    toast(`All ${k.toUpperCase()} files → ${choice === "baseline" ? "Baseline" : choice}.`);
    renderDlssver();
  } else if (t.id === "dv-snap") {
    dvView = await call("dlss_snapshot", { game: g, force: !!dvView.baseline });
    toast("Baseline taken.");
    renderDlssver();
  } else if (t.dataset.dvprof) {
    dvView = await call("dlss_apply_profile", { game: g, name: t.dataset.dvprof });
    toast(`Profile ${t.dataset.dvprof} applied.`);
    renderDlssver();
  } else if (t.dataset.dvdel) {
    await call("dlss_delete_profile", { name: t.dataset.dvdel });
    renderProfiles();
  } else if (t.id === "dv-psave") {
    const choices = {};
    for (const k of ["sr", "rr", "fg"]) {
      const x = $(`#dv-p${k}`).value;
      if (x) choices[k] = x;
    }
    await call("dlss_save_profile", { name: $("#dv-pname").value, choices });
    toast("Profile saved.");
    renderProfiles();
  } else if (t.id === "dv-noupgrade") {
    const s = await call("gov_status");
    const entries = s.env.filter((e) => e.key !== "PROTON_DLSS_UPGRADE").map((e) => [e.key, e.value]);
    await call("gov_set_env", { entries });
    toast("Proton's DLSS upgrade is off in GOverlay (backup kept). Your chosen DLSS versions now stay put.");
    loadDlssver();
  }
});
$("#dv-game").onchange = () => {
  dvSelected = $("#dv-game").value;
  loadDlssver();
};
$("#dv-all").onchange = loadDlssver;
$("#dv-refresh").onclick = loadDlssver;
onTab("dlssver", loadDlssver);

// ---------- Setup ----------
async function loadSetup() {
  const list = await call("req_check");
  const mark = (r) => (r.status === "ok" ? '<span class="chip managed">✓ ready</span>' : r.status === "warn" ? '<span class="chip opti">! check</span>' : r.optional ? '<span class="chip">optional · missing</span>' : '<span class="chip ac">✗ missing</span>');
  $("#setup-list").innerHTML = list
    .map(
      (r, i) => `<div class="card"><div class="row"><h3 style="margin:0">${esc(r.name)}</h3>${mark(r)}<span class="grow"></span></div>
        <div class="muted">For: ${esc(r.needed_for)}</div><div>${esc(r.detail)}</div>
        ${
          r.actions.length
            ? `<div class="row" style="flex-wrap:wrap;margin-top:6px">${r.actions
                .map((a, j) =>
                  a.kind === "command"
                    ? `<code class="cmd" style="display:inline-block">${esc(a.arg)}</code><button data-copy="${esc(a.arg)}">Copy (${esc(a.label)})</button>`
                    : `<button data-req="${i}" data-act="${j}" class="${a.kind === "download" && r.status !== "ok" ? "primary" : ""}">${esc(a.label)}</button>`
                )
                .join("")}</div>`
            : ""
        }</div>`
    )
    .join("");
  $("#setup-list").onclick = async (ev) => {
    const c = ev.target.closest("[data-copy]");
    if (c) {
      await navigator.clipboard.writeText(c.dataset.copy);
      return toast("Copied. Paste it into a terminal.");
    }
    const b = ev.target.closest("[data-req]");
    if (!b) return;
    const a = list[Number(b.dataset.req)].actions[Number(b.dataset.act)];
    if (a.kind === "url") return call("open", { target: a.arg });
    if (a.kind === "import") {
      const f = await dialog.open({ title: "Your nvngx_dlss / nvngx_dlssd / nvngx_dlssg .dll", filters: [{ name: "DLL", extensions: ["dll"] }] });
      if (!f) return;
      const r = await call("dlss_import", { path: f });
      toast(`${r.pack} ${r.version} is in the store and active.${r.warning ? " Note: " + r.warning + "." : ""}`);
      return loadSetup();
    }
    if (a.kind === "download") {
      b.disabled = true;
      b.textContent = "Downloading…";
      try {
        toast(await invoke("req_fetch", { id: a.arg }));
        loadSetup();
      } catch (e) {
        // keep the failure on the card with retry + manual fallbacks
        const card = b.closest(".card");
        const page = await invoke("req_manual_page", { id: a.arg }).catch(() => null);
        const [why, details] = String(e).split("\n\nDetails: ");
        b.disabled = false;
        b.textContent = a.label;
        card.querySelector(".dl-fail")?.remove();
        card.insertAdjacentHTML(
          "beforeend",
          `<div class="dl-fail warn" style="margin-top:8px"><b>Download failed.</b> ${esc(why)}
            ${details ? `<details><summary class="muted">Details</summary><pre class="small">${esc(details)}</pre></details>` : ""}
            <div class="row" style="margin-top:4px"><button class="dl-retry">Try again</button>
            ${page ? `<button class="dl-page" data-url="${esc(page)}">Open download page</button>` : ""}
</div></div>`
        );
        card.querySelector(".dl-retry").onclick = () => b.click();
        const pg = card.querySelector(".dl-page");
        if (pg) pg.onclick = () => call("open", { target: pg.dataset.url });
      }
    }
  };
}
onTab("setup", loadSetup);
$("#setup-refresh").onclick = loadSetup;

// ---------- DLSS → FSR 4 (the ngx-fsr4 tool) ----------
let nfSelected = "";
let nfStatus = null;
let nfTimer = null;
const NF_DEFAULT_FFX = "4.1.1b";

function nfGames() {
  const all = $("#nf-all").checked;
  return games
    .filter((g) => g.steam_appid && g.prefix && (all || hasDlss(g)))
    .sort((a, b) => a.title.localeCompare(b.title));
}

function nfGame() {
  return games.find((g) => g.key === nfSelected);
}

function nfFill() {
  const list = nfGames();
  if (!list.some((g) => g.key === nfSelected)) nfSelected = (list[0] || {}).key || "";
  const on = new Set((nfStatus ? nfStatus.enabled : []).map((e) => e.appid));
  $("#nf-game").innerHTML = list
    .map((g) => `<option value="${esc(g.key)}" ${g.key === nfSelected ? "selected" : ""}>${on.has(g.steam_appid) ? "● " : ""}${esc(g.title)}</option>`)
    .join("");
}

function nfToolHtml(s) {
  if (!s.tool) {
    const pkg = s.packages[s.packages.length - 1];
    return `<h3>The ngx-fsr4 tool isn't installed</h3>
      <p>This tab drives <b>ngx-fsr4</b>, a stand-in for NVIDIA's DLSS runtime that answers a game's DLSS calls with FSR 4.
      Install it, then press Refresh:</p>
      ${
        pkg
          ? `<div class="row"><span class="muted">Arch:</span> <code class="mono">sudo pacman -U ${esc(pkg)}</code><button class="nf-copy" data-copy="sudo pacman -U ${esc(pkg)}">Copy</button></div>`
          : `<div class="row"><span class="muted">Arch:</span> <code class="mono">git clone https://github.com/eugenesflanagin-spec/ngx-fsr4 && cd ngx-fsr4/packaging && makepkg -si</code></div>`
      }
      ${
        `<p class="muted">Other distributions: build it from source as its README describes.</p>`
      }
      <p class="muted">Source: <a href="#" class="nf-open" data-url="https://github.com/eugenesflanagin-spec/ngx-fsr4">github.com/eugenesflanagin-spec/ngx-fsr4</a></p>`;
  }
  const rt = s.runtimes;
  const pick = rt.find((r) => r.label.includes(NF_DEFAULT_FFX)) || rt[0];
  return `<div class="row"><b>ngx-fsr4</b> <span class="chip dlss">${esc(s.package || "installed")}</span>
      <span class="muted mono">${esc(s.tool)}</span>${s.dll ? "" : ' <span class="chip ac">stand-in DLL missing</span>'}</div>
    <div class="row"><label>FSR runtime
      <select id="nf-ffx">${rt
        .map((r) => `<option value="${esc(r.path)}" ${pick && r.path === pick.path ? "selected" : ""}>${esc(r.label)}${r.version ? ` (${esc(r.version)})` : ""}</option>`)
        .join("")}</select></label>
      ${rt.length ? "" : '<span class="warn">No FSR runtime found; install one through GOverlay or the Setup tab.</span>'}</div>`;
}

function nfCardHtml(g, s) {
  if (!g) return `<p class="muted">No Steam game with a Proton prefix${$("#nf-all").checked ? "" : " and DLSS"} found. Scan the library first.</p>`;
  const en = s.enabled.find((e) => e.appid === g.steam_appid);
  const ac = g.anticheat && g.anticheat.length;
  const state = en
    ? `<span class="verdict ok">Enabled</span> <span class="chip">${en.spoof ? "OptiScaler kept for spoofing" : "OptiScaler moved aside"}</span>`
    : `<span class="verdict">Not enabled</span> <span class="muted">this game runs your normal setup</span>`;
  return `<div class="row">${state}<span class="grow"></span><span class="muted">${esc(g.title)} · app ${g.steam_appid}</span></div>
    ${ac ? `<div class="warn">Anti-cheat found (${esc(g.anticheat.join(", "))}): don't use this here.</div>` : ""}
    <div class="row">
      ${
        en
          ? `<button id="nf-launch" class="primary">Launch with DLSS → FSR 4</button>
             <button id="nf-disable">Disable (restore everything)</button>`
          : `<label title="OptiScaler makes the game see an NVIDIA GPU and accept the stand-in. All its own upscaling hooks are switched off.">
               <input id="nf-spoof" type="checkbox" ${g.optiscaler ? "checked" : "disabled"}> Keep OptiScaler for NVIDIA spoofing (recommended)</label>
             <button id="nf-enable" class="primary" ${s.tool && !ac ? "" : "disabled"}>Enable</button>`
      }
    </div>
    ${
      en
        ? `<p class="muted">Start the game from here, not with Play in Steam: GOverlay's launcher rewrites OptiScaler's settings at every Steam launch.
           Then pick <b>DLSS</b> in the game's graphics settings.</p>
           <details><summary class="muted">${en.changes.length} changes, backed up in ${esc(en.backup)}</summary>
           <table>${en.changes.map((c) => `<tr><td>${esc(c.kind)}</td><td class="mono">${esc(c.path)}</td></tr>`).join("")}</table></details>`
        : `<p class="muted">Enable copies the stand-in and the chosen FSR runtime into this game and its prefix,
           sets the DLSS signature override in the prefix registry and records every change first, so Disable puts it all back.
           ${g.optiscaler ? "" : "No OptiScaler install found in this game: without it the game may not offer DLSS on an AMD GPU."}</p>`
    }`;
}

function nfSummary(s) {
  const chip = (ok, text) => `<span class="chip ${ok ? "dlss" : "ac"}">${esc(text)}</span>`;
  return [
    chip(s.loaded, s.loaded ? "loaded" : "not loaded"),
    chip(s.init, s.init ? "game called DLSS" : "no DLSS calls"),
    s.fsr_version ? chip(s.fsr_version.startsWith("4"), "FSR " + s.fsr_version) : "",
    s.frames ? chip(true, `${s.frames.toLocaleString()} frames`) : "",
    s.creates ? `<span class="chip">${s.creates} create / ${s.releases} release</span>` : "",
    s.errors ? chip(false, `${s.errors} errors`) : "",
  ].join(" ");
}

async function nfRefreshLog() {
  clearTimeout(nfTimer);
  if (!$("#ngxfsr").classList.contains("on")) return;
  const g = nfGame();
  if (!g) {
    $("#nf-log").innerHTML = "";
    return;
  }
  let r;
  try {
    r = await invoke("ngx_logs", { game: g.key });
  } catch (e) {
    $("#nf-log").innerHTML = `<div class="warn">${esc(e)}</div>`;
    return;
  }
  $("#nf-log").innerHTML =
    (r.run.trim() ? `<h3>Launcher output</h3><div class="ll-box">${r.run.split("\n").filter(Boolean).map((l) => `<div class="ll-line">${esc(l)}</div>`).join("")}</div>` : "") +
    (r.logs.length
      ? r.logs
          .map(
            (f, i) => `<details ${i === 0 ? "open" : ""}><summary><b>ngx-fsr4.log</b> ${nfSummary(f.summary)} <span class="muted">${esc(f.modified)}</span>
              <span class="muted mono">${esc(f.path)}</span></summary>
              <div class="ll-box nf-box">${f.lines.map((l) => `<div class="ll-line ${/fail|FAIL|unavailable|could not/.test(l) ? "error" : ""}">${esc(l)}</div>`).join("")}</div></details>`
          )
          .join("")
      : '<p class="muted">No stand-in log for this game yet. It appears once the game loads the stand-in.</p>');
  for (const b of document.querySelectorAll(".nf-box")) b.scrollTop = b.scrollHeight;
  if ($("#nf-live").checked) nfTimer = setTimeout(nfRefreshLog, 2000);
}

function nfEnabledHtml(s) {
  if (!s.enabled.length) return "";
  const title = (id) => (games.find((g) => g.steam_appid === id) || {}).title || `app ${id}`;
  return `<h3>Enabled games</h3><table>${s.enabled
    .map((e) => `<tr><td>${esc(title(e.appid))}</td><td class="muted">${e.spoof ? "OptiScaler spoof" : "no OptiScaler"}</td>
      <td><button class="nf-off" data-appid="${e.appid}">Disable</button></td></tr>`)
    .join("")}</table>`;
}

async function loadNgxFsr() {
  try {
    nfStatus = await invoke("ngx_status");
  } catch (e) {
    $("#nf-tool").innerHTML = `<div class="warn">${esc(e)}</div>`;
    return;
  }
  const s = nfStatus;
  nfFill();
  $("#nf-tool").innerHTML = nfToolHtml(s);
  const g = nfGame();
  $("#nf-card").innerHTML = nfCardHtml(g, s);
  $("#nf-enabled").innerHTML = nfEnabledHtml(s);
  nfBind(g);
  nfRefreshLog();
}

async function nfDo(cmd, args, msg) {
  try {
    const out = await invoke(cmd, args);
    toast(msg || String(out).trim().split("\n")[0]);
  } catch (e) {
    toast(String(e), true);
  }
  await loadNgxFsr();
}

function nfBind(g) {
  for (const b of document.querySelectorAll(".nf-copy")) b.onclick = () => navigator.clipboard.writeText(b.dataset.copy).then(() => toast("Copied"));
  for (const a of document.querySelectorAll(".nf-open")) a.onclick = (ev) => (ev.preventDefault(), call("open", { target: a.dataset.url }));
  for (const b of document.querySelectorAll(".nf-off")) b.onclick = () => nfDo("ngx_disable", { appid: Number(b.dataset.appid) });
  if (!g) return;
  const id = g.steam_appid;
  const en = $("#nf-enable");
  if (en) en.onclick = () => nfDo("ngx_enable", { appid: id, spoof: $("#nf-spoof").checked, ffx: ($("#nf-ffx") || {}).value || null });
  const dis = $("#nf-disable");
  if (dis) dis.onclick = () => nfDo("ngx_disable", { appid: id });
  const go = $("#nf-launch");
  if (go) go.onclick = () => nfDo("ngx_launch", { appid: id });
}

onTab("ngxfsr", loadNgxFsr);
$("#nf-game").onchange = () => {
  nfSelected = $("#nf-game").value;
  loadNgxFsr();
};
$("#nf-all").onchange = loadNgxFsr;
$("#nf-live").onchange = nfRefreshLog;
$("#nf-refresh").onclick = loadNgxFsr;
