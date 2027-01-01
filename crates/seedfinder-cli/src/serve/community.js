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
    const fields = [title, stats.state, stats.error];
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

$("guild").onclick = handle(() => change("volunteer"));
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
