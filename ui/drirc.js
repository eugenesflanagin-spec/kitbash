// kitbash is Copyright (C) 2026 by Eugene Flanagin. Licensed under the MIT License.
// Driver Profiles tab: Mesa drirc profiles through drirc Profile Manager.
// Uses app.js/tabs.js helpers: $, esc, call, invoke, games, toast, onTab.
// Every read and write goes through the Tauri drirc_* commands, which run the
// manager's --json command line. Recipes are previewed (dry run) before writing.

let drOverview = null;
let drPlan = null;

const DR_KEY = { executable: "Executable", application_name_match: "Vulkan App Name", executable_regexp: "Executable Pattern" };
const drShort = (p) => String(p || "").replace(/^\/home\/[^/]+/, "~");
const drSha = (h) => (h ? h.slice(0, 12) : "none (file does not exist yet)");

function drGameCell(r) {
  return r.games.length ? r.games.map((g) => esc(g.title)).join("<br>") : `<span class="muted">—</span>`;
}
const drOpti = (r) => (r.games.some((g) => g.optiscaler) ? `<td class="yes">Yes</td>` : `<td class="muted">—</td>`);
const drNr = (r) => {
  const n = r.games.map((g) => g.nr).filter(Boolean);
  return n.length ? `<td class="yes nowrap">${esc(n.join(", "))}</td>` : `<td class="muted">—</td>`;
};
function drOptions(e) {
  const o = e.options || [];
  if (!o.length) return `<span class="muted">none</span>`;
  const all = o.map((x) => `${x.name}=${x.value}`).join("\n");
  const shown = o.slice(0, 2).map((x) => `<span class="mono">${esc(x.name)}=${esc(x.value)}</span>`).join("<br>");
  return `<span title="${esc(all)}">${shown}${o.length > 2 ? `<br><span class="muted">+${o.length - 2} more</span>` : ""}</span>`;
}

// target for a row: the program name it matches (kitbash links the game from it)
const drTarget = (r) => r.exe;

function drHead(ov) {
  if (!ov.installed) {
    return `<h3>drirc Profile Manager</h3><div class="warn">⚠ ${esc(ov.error)}</div>`;
  }
  const i = ov.info || { drirc: {}, mesa: {} };
  const mesa = i.mesa || {};
  const inst = mesa.installed || {};
  const gameOpts = games
    .filter((g) => g.exe)
    .slice()
    .sort((a, b) => a.title.localeCompare(b.title))
    .map((g) => `<option value="${esc(g.key)}">${esc(g.title)}</option>`)
    .join("");
  return `<h3>drirc Profile Manager ${esc(i.app_version || "")}</h3>
    ${ov.error ? `<div class="warn">⚠ ${esc(ov.error)}</div>` : ""}
    <dl class="dr-kv">
      <dt>Your File</dt><dd class="mono">${esc(drShort(i.drirc.path))} ${i.drirc.exists ? "" : `<span class="muted">(not created yet)</span>`}</dd>
      <dt>SHA-256</dt><dd class="mono">${esc(drSha(i.drirc.sha256))}</dd>
      <dt>Installed Mesa</dt><dd>${esc(inst.version || "unknown")} ${inst.git ? `<span class="mono">${esc(inst.git)}</span>` : ""}</dd>
      <dt>Option Catalogue</dt><dd>${esc(mesa.option_count ?? "?")} options from ${esc(mesa.catalogue_origin || "?")}${
        mesa.source_matches_installed === false ? ` <span class="warn">(source tree is not the installed build)</span>` : ""
      }</dd>
      <dt>Launcher</dt><dd class="mono">${esc(drShort(ov.bin))}</dd>
    </dl>
    <div class="dr-head-row">
      <label>Game <select id="dr-game">${gameOpts}</select></label>
      <button id="dr-edit-game">Edit In Manager</button>
      <button id="dr-recipe-game">Apply Recipe…</button>
      <span class="grow"></span>
      <button id="dr-open">Open Manager</button>
    </div>`;
}

function drTable(ov) {
  const showSys = $("#dr-system").checked;
  const rows = ov.rows.filter((r) => showSys || r.source === "user");
  if (!ov.installed) return "";
  if (!rows.length)
    return `<div class="card muted">No driver profiles yet${showSys ? " for games kitbash knows" : ""}. Pick a game above and press Edit In Manager or Apply Recipe….</div>`;
  return `<table class="compact">
    <tr><th>Game</th><th>Program</th><th>Matches By</th><th>Driver</th><th>Options</th><th class="num">Count</th><th>Source</th><th>OptiScaler</th><th>NR</th><th></th></tr>
    ${rows
      .map(
        (r, i) => `<tr>
        <td>${drGameCell(r)}</td>
        <td class="mono nowrap">${r.exe ? esc(r.exe) : `<span class="muted">${Object.keys(r.match || {}).length ? "—" : "every application"}</span>`}</td>
        <td>${esc(r.exe ? DR_KEY[r.match_key] || r.match_label : r.match_label)}</td>
        <td>${esc(r.driver)}</td>
        <td class="nowrap">${drOptions(r)}</td>
        <td class="num">${(r.options || []).length}</td>
        <td>${r.source === "user" ? `<span class="tag user">Mine</span>` : `<span class="tag" title="${esc(r.file)}">System</span>`} <span class="muted mono nowrap">${esc(r.id)}</span></td>
        ${drOpti(r)}${drNr(r)}
        <td class="act"><button data-dr-edit="${i}">Edit</button>${r.exe ? ` <button data-dr-recipe="${i}">Apply Recipe…</button>` : ""}</td>
      </tr>`
      )
      .join("")}
  </table>`;
}

function drRecipes(ov) {
  if (!ov.installed) return "";
  if (!ov.recipes.length) return `<h3>Recipes</h3><div class="muted">No recipes.</div>`;
  return `<h3>Recipes</h3>
    <div class="muted sec-help">Known fixes. Each one is checked against this Mesa's option catalogue, shown as a diff first, and only written when you press Apply.</div>
    <table class="compact">
      <tr><th>Recipe</th><th>Driver</th><th>Sets</th><th>Known For</th><th>This Mesa</th><th></th></tr>
      ${ov.recipes
        .map((r, i) => {
          const known = r.games
            .map((g) => {
              const k = r.known.find((x) => x.title === g.title || (g.appid && x.key === `steam:${g.appid}`));
              return `<div class="nowrap">${esc(g.title)}${k ? ` <span class="tag user">In Library</span>` : ""}</div><div class="muted mono nowrap">${esc(g.exe)}</div>`;
            })
            .join("");
          const ok = !r.problems.length;
          return `<tr>
            <td class="dr-why"><b>${esc(r.title)}</b><div class="muted">${esc(r.why)}</div>${r.source ? `<div class="muted mono">${esc(r.source)}</div>` : ""}</td>
            <td>${esc(r.driver)}</td>
            <td class="mono nowrap">${r.options.map((o) => `${esc(o.name)}=${esc(o.value)}`).join("<br>")}</td>
            <td>${known || `<span class="muted">—</span>`}</td>
            <td class="${ok ? "yes" : "bad"}">${ok ? "Usable" : r.problems.map(esc).join("<br>")}</td>
            <td class="act">${
              ok
                ? r.games
                    .map((g, j) => `<button data-dr-rg="${i}:${j}">Preview For ${esc(g.title.split(":")[0])}</button>`)
                    .join("<br>")
                : ""
            }</td></tr>`;
        })
        .join("")}
    </table>`;
}

function drDiffHtml(d) {
  return esc(d)
    .split("\n")
    .map((l) =>
      l.startsWith("+++") || l.startsWith("---")
        ? `<span class="hunk">${l}</span>`
        : l.startsWith("+")
        ? `<span class="add">${l}</span>`
        : l.startsWith("-")
        ? `<span class="del">${l}</span>`
        : l.startsWith("@@")
        ? `<span class="hunk">${l}</span>`
        : l
    )
    .join("\n");
}

// Recipe panel: pick a recipe, see the dry-run diff, then Apply or Cancel.
async function drShowRecipe(target, label, recipeId) {
  const box = $("#dr-recipe");
  const ov = drOverview;
  const usable = ov.recipes.filter((r) => !r.problems.length);
  if (!usable.length) return toast("No recipe can be used with this Mesa.", true);
  const rid = recipeId || usable[0].id;
  box.classList.remove("hidden");
  box.innerHTML = `<h3>Apply Recipe To ${esc(label)}</h3>
    <div class="row"><label>Recipe <select id="dr-rsel">${usable
      .map((r) => `<option value="${esc(r.id)}" ${r.id === rid ? "selected" : ""}>${esc(r.title)}</option>`)
      .join("")}</select></label></div>
    <div id="dr-plan" class="muted">Making a dry run…</div>`;
  $("#dr-rsel").onchange = () => drShowRecipe(target, label, $("#dr-rsel").value);
  box.scrollIntoView({ block: "nearest" });
  let plan;
  try {
    plan = await call("drirc_plan", { recipe: rid, game: target });
  } catch (e) {
    $("#dr-plan").innerHTML = `<div class="warn">⚠ ${esc(e)}</div><div class="row end"><button id="dr-cancel">Close</button></div>`;
    $("#dr-cancel").onclick = drHideRecipe;
    return;
  }
  drPlan = { plan, target };
  const diff = plan.steps.map((s) => s.diff).filter(Boolean).join("\n");
  const can = !plan.problems.length && plan.steps.some((s) => s.changed);
  $("#dr-plan").innerHTML = `
    <dl class="dr-kv">
      <dt>Program</dt><dd class="mono">${esc(plan.exe)}</dd>
      <dt>Matches By</dt><dd>${esc(DR_KEY[plan.match_key || "executable"] || plan.match_key)}</dd>
      <dt>File</dt><dd class="mono">${esc(drShort(plan.path))} <span class="muted">(SHA-256 ${esc(drSha(plan.base_sha256))})</span></dd>
    </dl>
    ${plan.problems.map((p) => `<div class="warn">✖ ${esc(p)}</div>`).join("")}
    ${plan.already.map((a) => `<div class="ok">✔ ${esc(a)}</div>`).join("")}
    ${plan.warnings.map((w) => `<div class="warn">⚠ ${esc(w)}</div>`).join("")}
    ${
      can
        ? `<div class="muted">This change would be made (dry run, nothing written yet). A backup is made before saving.</div><pre class="diff">${drDiffHtml(diff)}</pre>`
        : plan.problems.length
        ? ""
        : `<div class="muted">Nothing to change: your profile already has it.</div>`
    }
    <div class="row end"><button id="dr-cancel">Cancel</button>${can ? `<button id="dr-apply" class="primary">Apply</button>` : ""}</div>`;
  $("#dr-cancel").onclick = drHideRecipe;
  if (can)
    $("#dr-apply").onclick = async () => {
      $("#dr-apply").disabled = true;
      try {
        const done = await call("drirc_apply", { recipe: plan.recipe.id, game: target, base: plan.base_sha256 });
        const b = done.map((w) => w.backup).filter(Boolean);
        toast(`Saved ${drShort(plan.path)}${b.length ? ` (backup: ${drShort(b[b.length - 1])})` : ""}.`);
        drHideRecipe();
        loadDrirc();
      } catch (_) {
        $("#dr-apply").disabled = false;
      }
    };
}

function drHideRecipe() {
  drPlan = null;
  $("#dr-recipe").classList.add("hidden");
  $("#dr-recipe").innerHTML = "";
}

async function drEdit(target) {
  const pid = await call("drirc_open", { game: target || null });
  toast(`Opened drirc Profile Manager (pid ${pid}). Press Refresh here after saving there.`);
}

function drRender() {
  const ov = drOverview;
  $("#dr-head").innerHTML = drHead(ov);
  $("#dr-list").innerHTML = drTable(ov);
  $("#dr-recipes").innerHTML = drRecipes(ov);
  $("#dr-recipes").classList.toggle("hidden", !ov.installed);
  if (!ov.installed) return;
  $("#dr-open").onclick = () => drEdit(null);
  const pick = () => {
    const k = $("#dr-game").value;
    const g = games.find((x) => x.key === k);
    return g ? [k, g.title] : [null, null];
  };
  $("#dr-edit-game").onclick = () => {
    const [k] = pick();
    if (!k) return toast("Pick a game first.", true);
    drEdit(k);
  };
  $("#dr-recipe-game").onclick = () => {
    const [k, t] = pick();
    if (!k) return toast("Pick a game first.", true);
    drShowRecipe(k, t);
  };
}

async function loadDrirc() {
  $("#dr-head").innerHTML = `<div class="muted">Asking drirc Profile Manager…</div>`;
  try {
    drOverview = await call("drirc_overview");
  } catch (e) {
    $("#dr-head").innerHTML = `<div class="warn">⚠ ${esc(e)}</div>`;
    return;
  }
  drRender();
}

$("#dr-list").addEventListener("click", (ev) => {
  const b = ev.target.closest("button");
  if (!b || !drOverview) return;
  const rows = drOverview.rows.filter((r) => $("#dr-system").checked || r.source === "user");
  if (b.dataset.drEdit !== undefined) {
    const r = rows[Number(b.dataset.drEdit)];
    drEdit(r.exe ? drTarget(r) : null);
  } else if (b.dataset.drRecipe !== undefined) {
    const r = rows[Number(b.dataset.drRecipe)];
    drShowRecipe(drTarget(r), r.games[0] ? r.games[0].title : r.exe);
  }
});
$("#dr-recipes").addEventListener("click", (ev) => {
  const b = ev.target.closest("button[data-dr-rg]");
  if (!b || !drOverview) return;
  const [i, j] = b.dataset.drRg.split(":").map(Number);
  const r = drOverview.recipes[i];
  const g = r.games[j];
  const k = r.known.find((x) => x.title === g.title || (g.appid && x.key === `steam:${g.appid}`));
  drShowRecipe(g.exe, k ? k.title : g.title, r.id);
});
$("#dr-system").onchange = () => drOverview && drRender();
$("#dr-refresh").onclick = loadDrirc;
onTab("drirc", loadDrirc);
