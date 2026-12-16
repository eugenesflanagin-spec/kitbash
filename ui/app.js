// kitbash is Copyright (C) 2026 by Eugene Flanagin. Licensed under the MIT License.
const { invoke } = window.__TAURI__.core;
const dialog = window.__TAURI__.dialog;

const $ = (s, el = document) => el.querySelector(s);
const esc = (s) => String(s ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));

let games = [];
let packs = [];
let selected = null;

function toast(msg, err = false) {
  const t = $("#toast");
  t.textContent = msg;
  t.className = "show" + (err ? " err" : "");
  clearTimeout(toast.h);
  // a long message (a list of left-out files, say) stays up long enough to read
  toast.h = setTimeout(() => (t.className = ""), err ? 7000 : msg.length > 120 ? 12000 : 3000);
}

async function call(cmd, args) {
  try {
    return await invoke(cmd, args);
  } catch (e) {
    toast(String(e), true);
    throw e;
  }
}

// ---------- tabs ----------
document.querySelectorAll("nav button").forEach((b) =>
  b.addEventListener("click", () => {
    document.querySelectorAll("nav button, .tab").forEach((x) => x.classList.remove("on"));
    b.classList.add("on");
    $("#" + b.dataset.tab).classList.add("on");
    ({ packs: loadPacks, installed: loadInstalls, log: loadLog }[b.dataset.tab] || (() => {}))();
  })
);

// ---------- library ----------
const hasDlss = (g) => g.upscalers.some((u) => u.startsWith("nvngx_dlss"));

function renderGames() {
  const q = $("#q").value.toLowerCase();
  const onlyDlss = $("#only-dlss").checked;
  const onlyManaged = $("#only-managed").checked;
  const shown = games.filter(
    (g) => (!q || g.title.toLowerCase().includes(q) || g.key.includes(q)) && (!onlyDlss || hasDlss(g)) && (!onlyManaged || g.managed)
  );
  $("#count").textContent = `${shown.length} of ${games.length}`;
  $("#games").innerHTML = shown
    .map((g) => {
      const chips = [
        ...g.upscalers.map((u) => `<span class="chip ${u.startsWith("nvngx") ? "dlss" : ""}">${esc(u.replace(/\.dll$/, ""))}</span>`),
        g.optiscaler ? `<span class="chip opti">OptiScaler</span>` : "",
        ...g.anticheat.map((a) => `<span class="chip ac">${esc(a)}</span>`),
        g.managed ? `<span class="chip managed">${esc(g.managed)}</span>` : "",
      ].join("");
      return `<div class="game ${selected === g.key ? "sel" : ""}" data-key="${esc(g.key)}">
        <div class="t">${esc(g.title)}</div><div class="src">${esc(g.launch.via)}</div>
        <div class="chips">${chips}</div></div>`;
    })
    .join("");
}

$("#games").addEventListener("click", (ev) => {
  const row = ev.target.closest(".game");
  if (!row) return;
  selected = row.dataset.key;
  renderGames();
  renderDetail();
});
["#q", "#only-dlss", "#only-managed"].forEach((s) => $(s).addEventListener("input", renderGames));

async function renderDetail() {
  const g = games.find((x) => x.key === selected);
  const d = $("#detail");
  if (!g) {
    d.className = "detail empty";
    d.textContent = "Select a game.";
    return;
  }
  d.className = "detail";
  const target = g.exe ? g.exe.replace(/\/[^/]*$/, "") : g.root;
  const activePacks = packs.filter((p) => p.active);
  const opts = activePacks.map((p) => `<option value="${esc(p.id)}">${esc(p.name)} ${esc(p.version)}</option>`).join("");
  d.innerHTML = `
    <h2>${esc(g.title)}</h2>
    <div class="muted">${esc(g.key)}</div>
    <dl>
      <dt>Exe</dt><dd>${esc(g.exe || "— (none found)")}</dd>
      <dt>Mod dir</dt><dd>${esc(target)}</dd>
      <dt>Prefix</dt><dd>${esc(g.prefix || "—")}</dd>
      <dt>Upscalers</dt><dd>${esc(g.upscalers.join(", ") || "none shipped")}</dd>
      <dt>OptiScaler</dt><dd>${esc(g.optiscaler || "not installed")}</dd>
      <dt>Anti-cheat</dt><dd class="${g.anticheat.length ? "bad" : ""}">${esc(g.anticheat.join(", ") || "none found")}</dd>
      <dt>Managed</dt><dd>${esc(g.managed || "no")}</dd>
    </dl>
    <div class="actions">
      ${
        g.managed
          ? `<label class="row"><input type="checkbox" id="pin"> Keep this version (Sync leaves this game alone)</label><div id="proxy-box"></div><div id="launch-opts"></div><button id="do-uninstall" class="danger">Uninstall ${esc(g.managed)} &amp; restore originals</button>`
          : activePacks.length
          ? `<div class="row"><select id="pack-sel">${opts}</select>
             <label class="row"><input type="checkbox" id="copy-mode"> copy</label>
             <button id="do-install" class="primary">Install</button></div><div id="proxy-pick"></div><div id="preflight"></div>`
          : `<div class="muted">Import a pack on the Packs tab to install it here.</div>`
      }
      <div class="row">
        <button id="do-launch">Launch via ${esc(g.launch.via)}</button>
        <button id="do-open">Open mod dir</button>
      </div>
    </div>
    <div id="opti" class="panel hidden"></div>`;
  $("#do-launch").onclick = () => call("open", { target: g.launch.target });
  $("#do-open").onclick = () => call("open", { target });
  renderOpti(g);
  if (g.managed) {
    const inst = (await call("installs")).find((i) => i.game_key === g.key);
    if (selected !== g.key) return; // user picked another game meanwhile
    const pin = await call("pinned", { game: g.key });
    if (selected !== g.key) return;
    $("#pin").checked = !!pin;
    $("#pin").onchange = async () => {
      const v = await call("pin_game", { game: g.key, on: $("#pin").checked });
      toast(v ? `Kept on ${v}.` : "Follows the active version again.");
    };
    const pv = await call("proxy_plan", { game: g.key, pack: null });
    if (selected !== g.key) return;
    if (pv && pv.plan.current) {
      $("#proxy-box").innerHTML = proxyBoxHtml(pv);
    } else if (inst) $("#launch-opts").innerHTML = launchOptsHtml(inst.launch_options);
    bindCopy();
    $("#do-uninstall").onclick = async () => {
      const [ng, kept] = await call("uninstall_pack", { game: g.key });
      Object.assign(g, ng);
      toast(kept.length ? `Uninstalled; kept your modified: ${kept.join(", ")}` : "Uninstalled; original files restored.");
      renderGames();
      renderDetail();
    };
  } else if (activePacks.length) {
    const asName = () => ($("#proxy-sel") ? $("#proxy-sel").value : null);
    const pickProxy = async () => {
      const pv = await call("proxy_plan", { game: g.key, pack: $("#pack-sel").value });
      if (selected !== g.key) return;
      $("#proxy-pick").innerHTML = pv ? proxyPickHtml(pv) : "";
      if ($("#proxy-sel")) $("#proxy-sel").onchange = () => check();
    };
    const check = async () => {
      const why = await call("preflight", { game: g.key, pack: $("#pack-sel").value, asName: asName() });
      if (selected !== g.key) return;
      $("#preflight").innerHTML = why.map((w) => `<div class="warn">⚠ ${esc(w)}</div>`).join("");
      $("#do-install").textContent = why.length ? "Install anyway" : "Install";
      $("#do-install").dataset.force = why.length ? "1" : "";
    };
    $("#pack-sel").onchange = () => pickProxy().then(check);
    pickProxy().then(check);
    $("#do-install").onclick = async () => {
      const ng = await call("install_pack", {
        game: g.key,
        pack: $("#pack-sel").value,
        copy: $("#copy-mode").checked,
        force: !!$("#do-install").dataset.force,
        asName: asName(),
      });
      Object.assign(g, ng);
      toast(asName() ? `Installed ${ng.managed} as ${asName()}. Start the game to check it loads.` : `Installed ${ng.managed}. Set the Steam launch options shown.`);
      renderGames();
      renderDetail();
    };
  }
}

// ---------- OptiScaler ----------
const OPTI_COMMON = [
  ["Upscalers", "Dx12Upscaler", "Upscaler (DirectX 12)"],
  ["Upscalers", "Dx11Upscaler", "Upscaler (DirectX 11)"],
  ["Upscalers", "VulkanUpscaler", "Upscaler (Vulkan)"],
  ["FrameGen", "Enabled", "Frame generation"],
  ["FrameGen", "FGInput", "Frame generation input"],
  ["FrameGen", "FGOutput", "Frame generation output"],
  ["Spoofing", "Dxgi", "Pretend to be an NVIDIA GPU (for DLSS inputs)"],
  ["Menu", "ShortcutKey", "Menu key"],
  ["Log", "LogToFile", "Write OptiScaler.log"],
  ["Log", "LogLevel", "Log detail"],
];
let optiEdits = {};

// ---------- OptiScaler setting control: pick from the listed values or type your own ----------
const OPTI_CUSTOM = "\u0000custom";

// <select> of the values OptiScaler.ini lists (auto first) beside a free text box.
// `attrs` goes on the text box, which holds the real value.
function optiControl(k, cur, attrs) {
  const opts = k.options || [];
  const box = `<input class="opti-val ${cur !== k.value ? "changed" : ""}" ${attrs} value="${esc(cur)}" spellcheck="false"
    placeholder="${esc(k.default ? "auto: " + k.default : "auto")}">`;
  if (!opts.length) return `<div class="opti-ctl">${box}</div>`;
  const known = opts.some((o) => o.value.toLowerCase() === String(cur).toLowerCase());
  const short = (t) => (t.length > 70 ? t.slice(0, 68) + "…" : t);
  const label = (o) =>
    o.value.toLowerCase() === "auto"
      ? `auto${k.default ? ` (OptiScaler default: ${short(k.default)})` : " (let OptiScaler decide)"}`
      : `${o.value}${o.label ? " — " + short(o.label) : ""}`;
  return `<div class="opti-ctl"><select class="opti-pick" tabindex="-1">${opts
    .map((o) => `<option value="${esc(o.value)}" ${o.value.toLowerCase() === String(cur).toLowerCase() ? "selected" : ""}>${esc(label(o))}</option>`)
    .join("")}<option value="${OPTI_CUSTOM}" ${known ? "" : "selected"}>${known ? "✎ Type a value…" : `✎ ${esc(cur)} (typed)`}</option></select>${box}</div>`;
}

// Description block: kitbash's note, the ini's own lines, what auto means, option meanings.
function optiAbout(k) {
  const long = (k.options || []).filter((o) => o.label && o.label.length > 70);
  return `${k.note ? `<p class="opti-note">${esc(k.note)}</p>` : ""}
    ${(k.about || []).length ? `<p class="opti-help">${(k.about || []).map(esc).join("<br>")}</p>` : ""}
    ${k.default ? `<p class="opti-help"><b>auto</b> = ${esc(k.default)}</p>` : ""}
    ${long.length ? `<ul class="opti-opts">${long.map((o) => `<li><b class="mono">${esc(o.value)}</b> — ${esc(o.label)}</li>`).join("")}</ul>` : ""}
    ${k.help_from ? `<p class="muted opti-from">Description borrowed from ${esc(k.help_from)} (this ini has none).</p>` : ""}
    ${!k.note && !(k.about || []).length && !k.default ? `<p class="muted opti-help">No description in OptiScaler's files for this one.</p>` : ""}`;
}

// Keep each select and its text box in step; text edits fire "input" as usual.
function optiSyncPick(input) {
  const sel = input.parentElement.querySelector(".opti-pick");
  if (!sel) return;
  const match = [...sel.options].find((o) => o.value !== OPTI_CUSTOM && o.value.toLowerCase() === input.value.trim().toLowerCase());
  const custom = sel.querySelector(`option[value="${OPTI_CUSTOM}"]`);
  sel.value = match ? match.value : OPTI_CUSTOM;
  custom.textContent = !match && input.value ? `✎ ${input.value} (typed)` : "✎ Type a value…";
}

// Safe to call on every render: listeners are added once per container.
function bindOptiControls(root) {
  if (root.dataset.optiBound) return;
  root.dataset.optiBound = "1";
  root.addEventListener("change", (ev) => {
    const sel = ev.target.closest(".opti-pick");
    if (!sel) return;
    const input = sel.parentElement.querySelector(".opti-val");
    if (sel.value === OPTI_CUSTOM) {
      input.focus();
      input.select();
      return;
    }
    input.value = sel.value;
    input.dispatchEvent(new Event("input", { bubbles: true }));
  });
  root.addEventListener("input", (ev) => {
    const input = ev.target.closest(".opti-val");
    if (input) optiSyncPick(input);
  });
}

function optiField(k, label) {
  const cur = optiEdits[`${k.section}\u0000${k.name}`] ?? k.value;
  return `<div class="opti-key" data-search="${esc((k.section + " " + k.name + " " + (label || "") + " " + (k.note || "") + " " + k.help.join(" ")).toLowerCase())}">
    <div class="opti-head"><b>${esc(label || k.name)}</b>${label ? ` <span class="muted mono">[${esc(k.section)}] ${esc(k.name)}</span>` : ""}</div>
    ${optiControl(k, cur, `data-s="${esc(k.section)}" data-k="${esc(k.name)}"`)}
    ${optiAbout(k)}</div>`;
}

async function renderOpti(g) {
  const box = $("#opti");
  let v;
  try {
    v = await invoke("opti_game", { game: g.key });
  } catch (e) {
    return;
  }
  if (selected !== g.key) return;
  if (!v.ini) {
    box.classList.add("hidden");
    return;
  }
  box.classList.remove("hidden");
  optiEdits = {};
  const keys = v.ini.keys;
  const find = (s, n) => keys.find((k) => k.section === s && k.name === n);
  const log = v.log;
  const logLine = !log
    ? `<div class="muted">No OptiScaler.log in this game folder. OptiScaler writes one when "Write OptiScaler.log" is on.</div>`
    : log.working_as
    ? `<div class="ok">✔ Last run (${esc(new Date(log.modified).toLocaleString())}): OptiScaler loaded as <b>${esc(log.working_as)}</b>.</div>`
    : `<div class="muted">OptiScaler.log (${esc(new Date(log.modified).toLocaleString())}) has no "working as" line.</div>`;
  const errs = log && log.errors.length ? `<details><summary>${log.errors.length} recent error line(s)</summary><pre class="small">${esc(log.errors.join("\n"))}</pre></details>` : "";
  const sections = [...new Set(keys.map((k) => k.section))];
  box.innerHTML = `
    <h3>OptiScaler settings</h3>
    <div class="muted mono">${esc(v.ini.path)}</div>
    ${logLine}${errs}
    <div class="opti-grid">${OPTI_COMMON.map(([s, n, l]) => find(s, n) && optiField(find(s, n), l)).filter(Boolean).join("")}</div>
    <details id="opti-all"><summary>All ${keys.length} settings</summary>
      <input id="opti-filter" type="search" placeholder="Filter settings…">
      ${sections
        .map((s) => `<fieldset data-sec="${esc(s)}"><legend>${esc(s)}</legend><div class="opti-grid">${keys.filter((k) => k.section === s).map((k) => optiField(k)).join("")}</div></fieldset>`)
        .join("")}
    </details>
    <div class="row"><button id="opti-save" class="primary" disabled>Save changes</button><button id="opti-revert" disabled>Undo changes</button></div>`;
  bindOptiControls(box);
  const syncButtons = () => {
    const n = Object.keys(optiEdits).length;
    $("#opti-save").disabled = $("#opti-revert").disabled = !n;
    $("#opti-save").textContent = n ? `Save ${n} change${n === 1 ? "" : "s"}` : "Save changes";
  };
  box.oninput = (ev) => {
    const i = ev.target.closest("input[data-s]");
    if (!i) return;
    const k = find(i.dataset.s, i.dataset.k);
    const key = `${k.section}\u0000${k.name}`;
    if (i.value === k.value) delete optiEdits[key];
    else optiEdits[key] = i.value;
    // keep the common field and its twin under "All settings" in step
    box.querySelectorAll(`input[data-s="${CSS.escape(k.section)}"][data-k="${CSS.escape(k.name)}"]`).forEach((x) => {
      if (x !== i) {
        x.value = i.value;
        optiSyncPick(x);
      }
      x.classList.toggle("changed", i.value !== k.value);
    });
    syncButtons();
  };
  $("#opti-filter").oninput = (ev) => {
    const q = ev.target.value.toLowerCase();
    box.querySelectorAll("#opti-all .opti-key").forEach((l) => l.classList.toggle("hidden", !!q && !l.dataset.search.includes(q)));
  };
  $("#opti-revert").onclick = () => renderOpti(g);
  $("#opti-save").onclick = async () => {
    const changes = Object.entries(optiEdits).map(([k, v]) => [...k.split("\u0000"), v]);
    await call("opti_set", { game: g.key, changes });
    toast(`Saved ${changes.length} OptiScaler setting${changes.length === 1 ? "" : "s"}. Restart the game to apply.`);
    renderOpti(g);
  };
}

async function loadOptiBuilds() {
  const b = await call("opti_builds");
  $("#opti-builds").innerHTML = b.length
    ? `<div class="card"><h3>OptiScaler from GOverlay</h3>
       <div class="muted">Import a build GOverlay has downloaded as the <b>optiscaler</b> pack. kitbash then installs it under the right DLL name per game and keeps backups.</div>
       <table>${b
         .map(
           (x) => `<tr><td><b>${esc(x.channel)}</b></td><td class="mono">${esc(x.version)}</td><td>${
             x.imported ? '<span class="chip managed">in store</span>' : `<button data-opti="${esc(x.channel)}">Import</button>`
           }</td></tr>`
         )
         .join("")}</table></div>`
    : "";
}
$("#opti-builds").addEventListener("click", async (ev) => {
  const b = ev.target.closest("button[data-opti]");
  if (!b) return;
  b.disabled = true;
  b.textContent = "Importing…";
  try {
    const p = await call("opti_import", { channel: b.dataset.opti });
    const left = p.left_out && p.left_out.length ? ` Left out: ${p.left_out.join(", ")}.` : "";
    toast(`OptiScaler ${p.version} imported and active.${left}`);
  } finally {
    loadPacks();
  }
});

// ---------- updates ----------
let updItems = [];
$("#upd-check").onclick = async () => {
  const b = $("#upd-check");
  b.disabled = true;
  b.textContent = "Checking…";
  try {
    const v = await call("updates_check");
    updItems = v.available;
    $("#upd-list").innerHTML =
      (v.available.length
        ? `<table>${v.available
            .map(
              (a, i) => `<tr><td><b>${esc(a.pack)}</b></td><td>${esc(a.source)}</td><td class="mono">${esc(a.version)}${
                a.published ? ` <span class="muted">${esc(a.published.slice(0, 10))}</span>` : ""
              }</td><td>${
                a.active === a.version
                  ? '<span class="chip managed">active</span>'
                  : !a.newer
                  ? `<span class="muted">not newer than the active ${esc(a.active || "")}</span>`
                  : `<button data-upd="${i}" class="primary">${a.in_store ? "Make active" : "Get it"}</button>${a.active ? ` <span class="muted">active: ${esc(a.active)}</span>` : ""}`
              }${a.notes_url ? ` <a href="#" data-notes="${esc(a.notes_url)}">notes</a>` : ""}</td></tr>`
            )
            .join("")}</table>`
        : "Nothing found.") + v.errors.map((e) => `<div class="warn">⚠ ${esc(e)}</div>`).join("");
  } finally {
    b.disabled = false;
    b.textContent = "Check for updates";
  }
};
$("#upd-list").addEventListener("click", async (ev) => {
  const n = ev.target.closest("[data-notes]");
  if (n) {
    ev.preventDefault();
    return call("open", { target: n.dataset.notes });
  }
  const b = ev.target.closest("button[data-upd]");
  if (!b) return;
  b.disabled = true;
  b.textContent = "Downloading…";
  try {
    const p = await call("updates_fetch", { item: updItems[Number(b.dataset.upd)] });
    const left = p.left_out && p.left_out.length ? ` Left out: ${p.left_out.join(", ")}.` : "";
    toast(`${p.id} ${p.version} is active. Use Sync on the Installed tab to move games to it (pinned games stay).${left}`);
  } finally {
    loadPacks();
    $("#upd-check").click();
  }
});

// ---------- proxy names ----------
const SLOT_TEXT = { free: "free", kitbash: "this install", taken: "a file kitbash didn't put there" };
function proxyRows(pv) {
  const p = pv.plan;
  return p.candidates
    .map((c) => {
      const cls = c.slot === "taken" ? "bad" : "";
      const tag = p.current === c.name ? "in use" : p.pick === c.name && !p.current ? "default" : "";
      return `<tr><td class="mono">${esc(c.name)}</td><td>${tag ? `<span class="chip ${tag === "in use" ? "managed" : ""}">${tag}</span>` : ""}</td><td class="${cls}">${esc(SLOT_TEXT[c.slot] || c.slot)}</td></tr>`;
    })
    .join("");
}
function proxyFacts(pv) {
  return pv.has_prefix ? "" : `<div class="muted">No Wine prefix known: the DLL override must go in the launch options.</div>`;
}
function proxyPickHtml(pv) {
  const usable = pv.plan.candidates.filter((c) => c.slot === "free" || c.slot === "kitbash");
  if (!usable.length) return `<div class="warn">⚠ None of OptiScaler's file names is free in this game folder.</div>`;
  const note = pv.plan.pick ? "" : `<div class="muted">${esc(pv.plan.candidates[0]?.name || "dxgi.dll")} is taken here; choose another name.</div>`;
  return `<div class="row"><span class="muted">Install as</span><select id="proxy-sel">${usable
    .map((c) => `<option value="${esc(c.name)}" ${c.name === pv.plan.pick ? "selected" : ""}>${esc(c.name)}</option>`)
    .join("")}</select></div>${note}${proxyFacts(pv)}`;
}
function proxyBoxHtml(pv) {
  return `<div class="panel" style="margin-top:0;border:0;padding:0">
    <h3>Loaded as <code>${esc(pv.plan.current)}</code></h3>
    <div class="muted">Mod not showing up in game? Uninstall, then install again under another name: kitbash moves the Wine DLL override with it.</div>
    ${proxyFacts(pv)}
    <table>${proxyRows(pv)}</table></div>`;
}

function launchOptsHtml(s) {
  return `<div class="muted">Steam launch options</div><code class="cmd">${esc(s)}</code><button class="copy" data-text="${esc(s)}">Copy</button>`;
}
function bindCopy() {
  document.querySelectorAll("button.copy").forEach(
    (b) => (b.onclick = async () => {
      await navigator.clipboard.writeText(b.dataset.text);
      toast("Copied.");
    })
  );
}

async function loadLibrary(scan = false) {
  const btn = $("#rescan");
  btn.disabled = true;
  btn.textContent = scan ? "Scanning…" : "Loading…";
  try {
    games = await call(scan ? "library_scan" : "library_cached");
    renderGames();
    renderDetail();
  } finally {
    btn.disabled = false;
    btn.textContent = "Rescan";
  }
}
$("#rescan").onclick = () => loadLibrary(true);

$("#add-game").onclick = async () => {
  const exe = await dialog.open({ title: "Pick the game .exe", filters: [{ name: "Windows exe", extensions: ["exe"] }] });
  if (!exe) return;
  const title = exe.split("/").pop().replace(/\.exe$/i, "");
  await call("add_game", { title, exe });
  toast(`Added ${title}; rescanning.`);
  loadLibrary(true);
};

// ---------- packs ----------
async function loadPacks() {
  loadOptiBuilds();
  packs = await call("packs");
  const byId = {};
  packs.forEach((p) => (byId[p.id] ||= []).push(p));
  $("#pack-list").innerHTML = Object.keys(byId).length
    ? `<table><tr><th>Pack</th><th>Version</th><th>ABI</th><th>Files → game dir</th><th>Launch options</th><th></th></tr>${packs
        .map(
          (p) => `<tr>
        <td><b>${esc(p.name)}</b><div class="muted">${esc(p.id)}</div></td>
        <td>${esc(p.version)} ${p.active ? '<span class="chip managed">active</span>' : ""}</td>
        <td>${p.abi}</td>
        <td class="mono">${p.files.map((f) => esc(f.src === f.dest ? f.dest : `${f.src} → ${f.dest}`)).join("<br>")}</td>
        <td class="mono">${esc(p.launch_options)}</td>
        <td><div class="row">
          ${p.active ? "" : `<button data-act="activate" data-id="${esc(p.id)}" data-v="${esc(p.version)}">Activate</button>`}
          <button data-act="verify" data-id="${esc(p.id)}" data-v="${esc(p.version)}">Verify</button>
          ${p.active ? "" : `<button class="danger" data-act="remove" data-id="${esc(p.id)}" data-v="${esc(p.version)}">Remove</button>`}
        </div></td></tr>`
        )
        .join("")}</table>`
    : `<div class="card muted">No packs yet. Import a mod folder (for example OptiScaler or ReShade) to start.</div>`;
}
$("#pack-list").addEventListener("click", async (ev) => {
  const b = ev.target.closest("button[data-act]");
  if (!b) return;
  const a = { id: b.dataset.id, version: b.dataset.v };
  if (b.dataset.act === "activate") {
    await call("pack_activate", a);
    toast(`${a.id}@${a.version} is now active. Use Sync on the Installed tab to update games.`);
  } else if (b.dataset.act === "verify") {
    const bad = await call("pack_verify", a);
    toast(bad.length ? `Damaged: ${bad.join(", ")}` : "All files match their hashes.", !!bad.length);
  } else if (b.dataset.act === "remove") {
    await call("pack_remove", a);
    toast(`Removed ${a.id}@${a.version}.`);
  }
  loadPacks();
});

$("#new-pack").onclick = () => $("#import").classList.remove("hidden");
$("#cancel-import").onclick = () => $("#import").classList.add("hidden");
$("#pick-src").onclick = async () => {
  const p = await dialog.open({ directory: true, title: "Pick the pack folder" });
  if (p) $("#import").elements.namedItem("source").value = p;
};
$("#pick-file").onclick = async () => {
  const p = await dialog.open({ title: "Pick a .zip or single file" });
  if (p) $("#import").elements.namedItem("source").value = p;
};
$("#import").addEventListener("submit", async (ev) => {
  ev.preventDefault();
  const f = ev.target;
  // form.elements, not f.id / f.name: those are the <form>'s own properties
  const v = (n) => f.elements.namedItem(n).value.trim();
  const list = (s) => s.split(/[,\s]+/).map((x) => x.trim().replace(/\.dll$/i, "")).filter(Boolean);
  const p = await call("pack_import", {
    source: v("source"),
    id: v("id"),
    version: v("version"),
    name: v("name") || null,
    abi: Number(v("abi") || 1),
    overrides: list(v("overrides")),
    renames: v("renames").split("\n").map((x) => x.trim()).filter(Boolean),
    notes: v("notes"),
    proxy: v("proxy") || null,
  });
  toast(`Imported ${p.id}@${p.version} (${p.files.length} files).`);
  f.reset();
  f.classList.add("hidden");
  loadPacks();
});

// ---------- installed ----------
async function loadInstalls() {
  const rows = await call("installs");
  $("#install-list").innerHTML = rows.length
    ? `<table><tr><th>Game</th><th>Pack</th><th>Mode</th><th>Dir</th><th>Launch options</th></tr>${rows
        .map((r) => {
          const g = games.find((x) => x.key === r.game_key);
          return `<tr><td>${esc(g ? g.title : r.game_key)}</td><td>${esc(r.pack)}@${esc(r.version)}</td><td>${esc(r.mode)}</td>
          <td class="mono">${esc(r.dir)}</td><td class="mono">${esc(r.launch_options)} <button class="copy" data-text="${esc(r.launch_options)}">Copy</button></td></tr>`;
        })
        .join("")}</table>`
    : `<div class="card muted">Nothing installed yet.</div>`;
  bindCopy();
}
$("#sync").onclick = async () => {
  const r = await call("sync_all");
  toast(r.length ? r.map((x) => `${x.dir.split("/").slice(-3).join("/")}: ${x.status}`).join("\n") : "Nothing to sync.");
  loadInstalls();
};

// ---------- log ----------
async function loadLog() {
  $("#log-text").textContent = await call("log_tail", { lines: 300 });
  $("#log-text").scrollTop = 1e9;
}
$("#log-refresh").onclick = loadLog;

// ---------- boot ----------
loadPacks().finally(async () => {
  const want = await invoke("startup_game").catch(() => null);
  if (want && want.startsWith("tab:")) {
    document.querySelector(`nav button[data-tab="${CSS.escape(want.slice(4))}"]`)?.click();
  } else if (want) {
    selected = want;
    $("#only-dlss").checked = false;
  }
  loadLibrary(false);
});
