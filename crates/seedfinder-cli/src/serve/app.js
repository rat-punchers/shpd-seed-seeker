const $ = id => document.getElementById(id);
const token = location.hash.slice(1);
const format = n => n.toLocaleString();
const pretty = value => JSON.stringify(value, null, 2);
let items;
let revision = 0;
let lastMatches = [];

async function api(action, body = "") {
  const response = await fetch("/api/" + action, {
    method: "POST",
    headers: { Authorization: "Bearer " + token },
    body,
  });
  if (!response.ok) throw new Error(await response.text());
  return response.json();
}

function handle(callback) {
  return async event => {
    event.preventDefault();
    $("error").textContent = "";
    try {
      await callback();
    } catch (error) {
      $("error").textContent = error.message;
    }
  };
}

function addItem() {
  const row = $("row").content.firstElementChild.cloneNode(true);
  const select = row.querySelector("select");
  for (const [id, name] of items) select.add(new Option(name, id));
  select.value = "wand_fireblast";
  row.querySelector("button").onclick = () => {
    if ($("rows").childElementCount > 1) {
      row.remove();
      $("query").value = "";
    }
  };
  $("rows").append(row);
}

function simpleQuery() {
  const requirements = Array.from($("rows").children, row => {
    const [item, level] = row.querySelectorAll("select");
    const requirement = { item: item.value };
    if (level.value) requirement.upgrade = { at_least: Number(level.value) };
    return requirement;
  });
  return { requirements, max_depth: Number($("depth").value) };
}

function showAdvanced() {
  const advanced = $("advanced").checked;
  $("simple").hidden = advanced;
  $("depth").disabled = advanced;
  $("custom").hidden = !advanced;
  if (advanced && !$("query").value) $("query").value = pretty(simpleQuery());
}

async function scout(code) {
  $("report").textContent = await api("scout", code);
  const dialog = document.querySelector("dialog");
  dialog.showModal();
  dialog.scrollTop = 0;
}

function render(job) {
  searchRunning = !!job?.running;
  controls();
  $("stop").hidden = !job?.running;
  $("stop").disabled = job?.state === "Stopping";
  if (!job) return;
  $("state").textContent = job.state;
  $("tested").textContent = format(job.tested);
  $("rate").textContent = job.elapsed ? format(Math.round(job.tested / job.elapsed)) : "—";
  $("count").textContent = format(job.matches.length);
  $("gpu").textContent = "GPU " + job.gpu + (job.reason ? " · " + job.reason : "") +
    " · " + format(job.screened) + " screened";
  $("active").textContent = pretty(job.query);
  $("current").hidden = false;
  $("export").disabled = !job.matches.length;
  $("hint").hidden = job.matches.length > 0;
  if (lastMatches.length > job.matches.length ||
      lastMatches.some(([code, choice], i) => job.matches[i][0] !== code || job.matches[i][1] !== choice)) {
    $("matches").replaceChildren();
    lastMatches = [];
  }
  for (const [code, choice] of job.matches.slice(lastMatches.length)) {
    const button = document.createElement("button");
    button.textContent = code;
    if (choice) {
      const trinket = document.createElement("small");
      trinket.textContent = choice;
      button.append(trinket);
    }
    button.onclick = handle(() => scout(code));
    $("matches").append(button);
  }
  lastMatches = job.matches;
}

async function update(action = "status", body) {
  const request = ++revision;
  const job = await api(action, body);
  if (revision === request) render(job);
  return job;
}

$("add").onclick = () => { addItem(); $("query").value = ""; };
$("advanced").onchange = showAdvanced;
$("simple").oninput = () => { $("query").value = ""; };
$("file").onchange = handle(async () => {
  const file = $("file").files[0];
  if (file) $("query").value = await file.text();
});
$("search").onsubmit = handle(async () => {
  const query = $("advanced").checked ? $("query").value : pretty(simpleQuery());
  $("start").disabled = true;
  try { await update(searchAction(), query); }
  finally { $("start").disabled = false; }
});
$("stop").onclick = handle(() => update("stop"));
$("scout").onsubmit = handle(() => scout($("code").value));
$("export").onclick = handle(async () => {
  const link = document.createElement("a");
  link.href = URL.createObjectURL(new Blob([await api("export")], { type: "application/json" }));
  link.download = "seed-seeker-results.json";
  link.click();
  setTimeout(() => URL.revokeObjectURL(link.href), 1000);
});

async function connect() {
  try {
    await refreshCommunity();
    if (!items) {
      const info = await api("info");
      items = info.items.sort((a, b) => a[1].localeCompare(b[1]));
      $("name").value = info.name;
      $("workers").max = $("workers").value = info.workers;
      addItem();
      $("host").textContent = [info.os, info.arch, info.workers + " workers", "SHPD " + info.game].join(" · ");
      const job = await update();
      if (job) {
        $("query").value = pretty(job.query);
        $("advanced").checked = true;
        showAdvanced();
      }
    } else {
      await update();
    }
    $("connection").textContent = "";
    setTimeout(connect, 1250);
  } catch (error) {
    $("connection").textContent = error.message;
    $("editor").disabled = true;
    $("actions").disabled = true;
    setTimeout(connect, 4000);
  }
}
window.addEventListener("DOMContentLoaded", connect);
window.addEventListener("hashchange", () => location.reload());
