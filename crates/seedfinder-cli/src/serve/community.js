let community;
let searchRunning = false;
let changing = false;
let generation = 0;

function searchAction() {
  if (community.role === "cluster") return "start-cluster";
  if (community.role !== "host") return "start";
  return community.listed ? "start-public" : "start-invite";
}

function controls() {
  const hosting = community?.role === "host";
  const cluster = community?.role === "cluster";
  const available = community?.role === "local" || (hosting && community.link) ||
    (cluster && community.stats.state === "online");
  $("editor").disabled = !items || changing || searchRunning || !available;
  $("actions").disabled = changing || searchRunning || !items;
  $("leave").disabled = changing || searchRunning;
  if (!guildWorkers.max && $("workers").max) {
    guildWorkers.max = $("workers").max;
    if (!guildWorkers.value) guildWorkers.value = guildWorkers.max;
  }
  $("start").textContent = cluster ? "Start cluster search" : hosting
    ? (community.listed ? "Start public search" : "Start room search")
    : "Start search";
}

function showCommunity(next) {
  community = next;
  const { role, title, listed, link, stats } = next;
  const local = role === "local";
  const cluster = role === "cluster";
  const hosting = role === "host" || cluster;
  $("connected").hidden = local;
  $("liveGuild").hidden = role !== "guild";
  if (role === "guild") {
    if (!$("liveGuild").contains(guildSettings)) $("liveGuild").append(guildSettings);
    if (!guildSettings.matches(":focus-within") && !savingGuild) syncGuild(stats);
  } else if (!$("cloudPanel").contains(guildSettings)) $("guild").before(guildSettings);
  $("nextStep").textContent = cluster
    ? "Start your search here. To help another device instead, stop hosting and choose Help under Environments."
    : role === "helper" ? "Start the search on the device you joined. Results will appear there." : "";
  $("options").hidden = !local;
  $("mode").textContent = cluster ? "LAN / Tailnet" : hosting ? (listed ? "Public room" : "Invite only") :
    { local: "Local", helper: "Helping a room", guild: "Seed Guild" }[role];
  $("share").hidden = !link;
  if ($("invitation").value !== (link || "")) $("invitation").value = link || "";
  $("localToggle").hidden = !hosting;
  if (hosting) $("local").checked = stats.local;
  $("leave").textContent = cluster ? (stats.hosting ? "Stop hosting" : "Disconnect") : hosting ? "Close room" : "Stop helping";
  if (!hosting) $("peers").replaceChildren();
  $("activity").textContent = "";
  if (stats) {
    const state = role === "guild" && stats.state === "scheduled"
      ? (stats.nextWindow ? "Scheduled · resumes " + stats.nextWindow : "Paused by schedule")
      : stats.state;
    const fields = [title, state, stats.error];
    if (hosting) {
      const online = stats.peers.filter(peer => peer.online);
      if (cluster) fields.push(stats.origin);
      if (stats.waiting) fields.push("Waiting for helpers");
      fields.push(online.length + (online.length === 1 ? " helper online" : " helpers online"));
      renderPeers(stats.peers);
      if (listed) fields.push("Targets, progress and recent codes are public.");
    } else {
      fields.push(format(stats.tested) + " tested", format(Math.round(stats.rate)) + "/s");
      if (role === "guild") fields.push(stats.volunteers + " volunteers", stats.searches + " searches");
      else fields.push(format(stats.matches) + " matches");
    }
    $("activity").textContent = fields.filter(Boolean).join(" · ");
  }
  controls();
}

async function refreshCommunity() {
  if (changing) return;
  const request = generation;
  const next = await api("community");
  if (request === generation) showCommunity(next);
}

async function change(action, body) {
  changing = true;
  generation++;
  controls();
  try {
    showCommunity(await api(action, body));
    $("rooms").replaceChildren();
  } finally {
    changing = false;
    controls();
  }
}

const guildSettings = $("guildSettings");
const guildWorkers = $("guildWorkers");
const guildDays = Array.from($("guildDays").children);
const dayKey = button => button.textContent.toLowerCase();
const selected = button => button.getAttribute("aria-pressed") === "true";
let savingGuild = false;
let pendingGuild;

function syncGuild({ workers, schedule }) {
  guildWorkers.value = workers;
  $("guildEnabled").checked = schedule.enabled;
  $("guildStart").value = schedule.start;
  $("guildEnd").value = schedule.end;
  for (const day of guildDays) day.setAttribute("aria-pressed", schedule.days.includes(dayKey(day)));
  guildOptions();
}

function guildOptions() {
  const enabled = $("guildEnabled").checked;
  $("guildWindow").hidden = !enabled;
  const days = guildDays.filter(selected).map(dayKey);
  const start = $("guildStart").value;
  const end = $("guildEnd").value;
  const hint = !start || !end ? "" : start === end ? " All day on selected days."
    : start > end ? " Crosses midnight into the next morning." : "";
  $("guildHint").textContent = "Host’s local time." + hint;
  const error = !guildWorkers.validity.valid ? "Enter 1 to " + guildWorkers.max + " CPU workers."
    : enabled && !days.length ? "Select at least one day."
    : enabled && (!start || !end) ? "Enter both start and end times." : "";
  $("guildError").textContent = error;
  $("guild").disabled = !!error;
  if (error) return;
  return { workers: guildWorkers.valueAsNumber, schedule: {
    enabled, days, start: start || $("guildStart").defaultValue, end: end || $("guildEnd").defaultValue,
  }};
}

// Send edits in order, keeping the latest settings if the host is still responding.
const editGuild = handle(async () => {
  const options = guildOptions();
  if (community?.role !== "guild" || !options) return;
  pendingGuild = options;
  if (savingGuild) return;
  savingGuild = true;
  try {
    while (pendingGuild) {
      const next = pendingGuild;
      pendingGuild = undefined;
      await configure(next);
    }
  } finally {
    savingGuild = false;
  }
});

guildSettings.oninput = guildOptions;
guildSettings.onchange = editGuild;
for (const day of guildDays) {
  day.onclick = event => {
    day.setAttribute("aria-pressed", !selected(day));
    editGuild(event);
  };
}
const presets = [guildDays, guildDays.slice(0, 5), guildDays.slice(5)];
Array.from($("guildPresets").children).forEach((button, i) => {
  button.onclick = event => {
    for (const day of guildDays) day.setAttribute("aria-pressed", presets[i].includes(day));
    editGuild(event);
  };
});
$("guild").onclick = handle(() => {
  const options = guildOptions();
  if (options) return change("volunteer", JSON.stringify(options));
});
$("leave").onclick = handle(() => change("leave"));
$("private").onclick = handle(() => change("invite", $("title").value));
$("public").onclick = handle(() => change("public", $("title").value));
$("invitation").onclick = () => $("invitation").select();
$("browse").onclick = handle(async () => {
  const list = $("rooms");
  list.textContent = "Loading rooms…";
  try {
    const lobby = await api("lobby");
    list.textContent = lobby.searches.length ? "" : "No public rooms right now.";
    for (const entry of lobby.searches) {
      const row = document.createElement("div");
      row.className = "line";
      const text = document.createElement("p");
      text.textContent = [entry.title, entry.summary?.target, entry.searching ? "Searching" : "Idle",
        entry.helpers + " helpers"].filter(Boolean).join(" · ");
      const join = document.createElement("button");
      join.textContent = "Help";
      join.onclick = handle(() => change("join", JSON.stringify({
        room: entry.room, joinToken: entry.joinToken,
      })));
      row.append(text, join);
      list.append(row);
    }
  } catch (error) {
    list.textContent = error.message;
  }
});

const tabs = ["cloud", "control", "help"];
for (const id of tabs) {
  $(id + "Tab").onclick = () => {
    for (const tab of tabs) {
      $(tab + "Tab").setAttribute("aria-pressed", String(tab === id));
      $(tab + "Panel").hidden = tab !== id;
    }
  };
}

$("hostCluster").onclick = handle(() => change("host", JSON.stringify({
  host: $("bind").value.trim(), port: $("port").valueAsNumber,
})));
$("control").onclick = handle(async () => {
  const link = $("controller").value;
  $("controller").value = "";
  await change("control", link);
});
$("assist").onclick = handle(async () => {
  await change("assist", JSON.stringify({
    address: $("address").value, name: $("name").value, workers: $("workers").valueAsNumber,
  }));
  $("address").value = "";
});
$("discover").onclick = handle(async () => {
  const list = $("nearby");
  list.textContent = "Looking for hosts…";
  try {
    const hosts = await api("discover");
    list.textContent = hosts.length ? "" : "No hosts found. Try a host address below.";
    for (const host of hosts) {
      const button = document.createElement("button");
      button.textContent = [host.name, host.origin, host.source, host.compatible ? "" : "Version mismatch"]
        .filter(Boolean).join(" · ");
      button.disabled = !host.compatible;
      button.onclick = () => { $("address").value = host.origin; };
      list.append(button);
    }
  } catch (error) {
    list.textContent = error.message;
  }
});

const configure = edit => change("configure", JSON.stringify(edit));
$("local").onchange = handle(() => configure({ type: "local", enabled: $("local").checked }));

function renderPeers(peers) {
  const list = $("peers");
  for (const row of Array.from(list.children)) {
    if (!peers.some(peer => peer.id === row.dataset.id)) row.remove();
  }
  for (const peer of peers) {
    const id = peer.id;
    let row = Array.from(list.children).find(child => child.dataset.id === id);
    if (!row) {
      row = document.createElement("div");
      row.dataset.id = id;
      const count = document.createElement("input");
      count.type = "number";
      count.min = "1";
      count.setAttribute("aria-label", "Helper workers");
      count.onchange = handle(() => configure({ type: "configure", id, workers: count.valueAsNumber }));
      const toggle = document.createElement("button");
      toggle.onclick = handle(() => configure({ type: "configure", id, enabled: toggle.textContent === "Enable" }));
      const forget = document.createElement("button");
      forget.textContent = "Remove";
      forget.onclick = handle(() => configure({ type: "forget", id }));
      row.append(document.createElement("p"), count, toggle, forget);
      list.append(row);
    }
    const [description, count, toggle] = row.children;
    description.textContent = [peer.name, peer.online ? "Online" : "Offline",
      format(peer.tested) + " tested", format(Math.round(peer.rate)) + "/s", peer.error]
      .filter(Boolean).join(" · ");
    count.max = peer.capacity;
    if (document.activeElement !== count) count.value = peer.workers;
    toggle.textContent = peer.enabled ? "Disable" : "Enable";
  }
}
