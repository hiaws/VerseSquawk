"use strict";
const $ = (id) => document.getElementById(id);
let key = ""; // the API key, only here, and only until the page is closed

function cell(row, text, quiet) {
  const td = row.insertCell();
  td.textContent = text || quiet;
  if (!text) td.className = "quiet";
  return td;
}

// The values that a glance needs. The rest is in the API.
function condition(c) {
  if (!c) return "";
  const craft = c.craft || {}, shields = craft.shields || [];
  return [
    c.alert,
    c.hp !== undefined && "HP " + c.hp,
    craft.hull !== undefined && "hull " + craft.hull,
    shields.length > 0 && "shields " + shields.join("/"),
    craft.hydrogen !== undefined && "fuel " + craft.hydrogen,
    craft.mode,
  ].filter(Boolean).join(", ");
}

// What they have set themselves. Only words from a fixed list.
const intent = (of) => of && [of.call, of.activity].filter(Boolean).map((word) => ({ lfg: "looking for group", lfm: "looking for more" })[word] ?? word.replaceAll("_", " ")).join(": ");

function line(body, who, notes, heard) {
  const row = body.insertRow();
  const name = cell(row, who.callsign, "no callsign");
  // The handle is what the other program says.
  for (const note of [...notes, who.handle && "says they are " + who.handle, intent(who.intent)].filter(Boolean)) {
    const small = document.createElement("span");
    small.className = "friend";
    small.textContent = " " + note;
    name.append(small);
  }
  cell(row, who.status, "not shared");
  cell(row, who.ship, "none or not shared");
  cell(row, who.place && [who.place, who.near ? "near you" : who.distance_gm && (who.distance_gm < 1 ? Math.round(who.distance_gm * 1000) + " Mm" : who.distance_gm + " Gm") + " away"].filter(Boolean).join(", "), "unknown or not shared");
  cell(row, condition(who.condition), "not shared");
  cell(row, heard, "");
}

function draw(group) {
  document.title = group.demo ? "Verseband, demo" : "Verseband";
  if (!group.me) return hide(Object.values(group.nets).some((net) => net?.connected) ? "You are not transmitting. Nobody sees you, and you see nobody." : "The server cannot be reached. Trying again.");
  const body = $("list").tBodies[0];
  body.replaceChildren();
  line(body, group.me, ["you"], "sent");
  for (const m of group.contacts) {
    line(body, m, [m.nets.map((net) => ({ tacnet: "Tacnet", iff: "IFF", stations: "All stations" })[net] ?? net).join(" + "), m.friend && "friend: " + m.friend_name, m.shard === "different" && "different shard", !m.lost && m.late_s > 0 && "delayed by " + m.late_s + " s", m.note], m.lost ? "last seen " + Math.floor(m.age_s / 60) + ":" + String(m.age_s % 60).padStart(2, "0") + " ago" : m.age_s < 18 ? "just now" : m.age_s + " s ago");
  }
  $("list").hidden = false;
  const others = group.contacts.length;
  $("state").textContent = group.demo ? "Demo: everybody here is made up. Switch it off in Verseband to see your contacts." : Object.values(group.nets).some((net) => net && !net.connected) ? "A server cannot be reached. Trying again."
    : others === 0 ? "Nobody else is here yet." : others === 1 ? "1 other player is here." : others + " other players are here.";
  const { silent = 0, away = 0 } = group.nets.tacnet || {};
  const tuned = group.nets.stations?.silent ?? 0;
  $("silent").hidden = silent + away + tuned === 0;
  $("silent").textContent = [silent && silent + " in the squad can read you, but do not say who they are.", away && away + " lost the connection, their place is kept for 5 minutes.", tuned && tuned + " strangers can read you, but say nothing."].filter(Boolean).join(" ");
}

function hide(message) {
  $("list").hidden = true;
  $("silent").hidden = true;
  $("list").tBodies[0].replaceChildren();
  $("state").textContent = message;
}

// Without a passphrase there is nothing to ask for.
function lock(message) {
  key = "";
  hide(message);
  $("ask").hidden = false;
  $("key").focus();
}

async function look() {
  try {
    const answer = await fetch("/v1/contacts", { headers: { Authorization: "Bearer " + key } });
    if (answer.status === 401) return lock("Verseband does not take this API key. There may be a new one.");
    if (!answer.ok) throw new Error(answer.status);
    draw(await answer.json());
  } catch {
    hide("Verseband is not running, or its API is closed.");
  }
  setTimeout(look, 1000);
}

$("ask").onsubmit = (event) => {
  event.preventDefault();
  key = $("key").value.trim();
  $("key").value = "";
  // Anything else cannot be a passphrase, and might not even fit into a request.
  if (!/^[\w-]{43}$/.test(key)) return lock("This is not an API key of Verseband. Copy all of it.");
  $("ask").hidden = true;
  $("state").textContent = "Looking for your contacts.";
  look();
};
lock("Your contacts are behind a passphrase.");
