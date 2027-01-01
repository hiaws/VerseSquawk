'use strict';
// What the panel and the overlay have in common. Names, ships and places come from other people. They only ever go in
// as text, as `make` does it, and never as HTML.
const $ = (id) => document.getElementById(id);
const make = (tag, look, ...inside) => { const e = document.createElement(tag); if (look) e.className = look; e.append(...inside.filter((x) => x != null && x !== '' && x !== false)); return e; };
const draw = (tag, set, ...inside) => { const e = document.createElementNS('http://www.w3.org/2000/svg', tag); for (const [name, value] of Object.entries(set)) e.setAttribute(name, value); e.append(...inside); return e; };
const tell = (what, more) => window.ipc?.postMessage(JSON.stringify({ do: what, ...more }));

// ---- words

const CALLS = { solo: 'Solo', lfg: 'Looking for group', lfm: 'Looking for more', can_help: 'Can help', needs_help: 'Needs help', busy: 'Busy' };
/// The mean of the sides of a shield, or nothing.
const shield = (craft) => craft?.shields?.length ? Math.round(craft.shields.reduce((a, b) => a + b) / craft.shields.length) : null;
/// Good, worth a look, or bad: as the name of a style.
const tone = (value) => value < 35 ? 'bad' : value < 70 ? 'warn' : '';
/// Front, back, left, right, as angles from the nose. A shield with fewer sides has fewer values.
function sidesOf(shields) {
  const middle = shields.length === 4 ? [0, Math.PI, 1.5 * Math.PI, .5 * Math.PI] : shields.map((_, i) => i * 2 * Math.PI / shields.length + (shields.length === 1 ? Math.PI : 0));
  return shields.map((value, i) => ({ middle: middle[i], half: Math.PI / shields.length - (shields.length > 1 ? .13 : .001), value }));
}
const readable = (word) => word.replaceAll('_', ' ').replace('pvp', 'PvP');
// A newer version may have more words than we know. Then the word itself is still readable.
const wish = (of) => of && [of.call && (CALLS[of.call] ?? readable(of.call)), of.activity && readable(of.activity)].filter(Boolean).join(': ');
const first = (text) => text.charAt(0).toUpperCase() + text.slice(1);
// The game sends "Stanton System > Stanton > Crusader > Yela", where the second is the star. We need the system only once.
const same = (text) => text.toLowerCase().replace(/[^\p{L}\p{N}]/gu, '');
function partsOf(text) {
  const [first, ...rest] = (text ?? '').split(' > '), system = first.replace(/ system$/i, '');
  return [system, ...(rest.length && same(rest[0]) === same(system) ? rest.slice(1) : rest)];
}
// "Stanton > Crusader > Yela": the last part says the most.
const place = (text) => { const parts = partsOf(text); return parts.length > 1 ? `${parts.at(-1)}, ${parts.at(-2)}` : parts[0]; };
const ago = (s) => s < 60 ? `${s} s ago` : `${Math.floor(s / 60)} min ago`;

// Since when somebody is how they are. The API only says how they are now.
const since = new Map(), SKULL_MS = 15000, FELL_MS = 5000;
/// Looks at everybody, before anything is drawn.
function watch(people) {
  const here = new Set(people.map((who) => who.id));
  for (const id of since.keys()) if (!here.has(id)) since.delete(id);
  for (const { id, status } of people) { const old = since.get(id); if (!old || old.status !== status) since.set(id, { status, at: Date.now(), seen: !!old }); }
}
const age = (who) => Date.now() - (since.get(who.id)?.at ?? Date.now());
/// Can still be helped up.
const isDown = (who) => !who.lost && who.status === 'downed';
/// Has just died. After that it is no news any more, and nobody can help.
const isDead = (who) => !who.lost && who.status === 'dead' && age(who) < SKULL_MS;
/// Went down right now, while we were looking.
const fell = (who) => isDown(who) && !!since.get(who.id)?.seen && age(who) < FELL_MS;

/// What is urgent about somebody, or nothing.
function trouble(who) {
  if (who.lost) return '';
  if (isDown(who)) return 'Needs aid';
  if (who.status === 'dead') return isDead(who) ? 'Dead' : '';
  if (who.condition?.alert && who.condition.alert !== 'unknown') return first(who.condition.alert);
  return who.intent?.call === 'needs_help' ? 'Needs help' : '';
}
/// Who can still be helped up comes first, then everybody else with trouble.
const urgency = (who) => isDown(who) ? 2 : trouble(who) ? 1 : 0;
const signOf = (who) => isDown(who) ? 'lifesupport' : isDead(who) ? 'skull' : 'warning';
/// The last heartbeats, and then a flat line. A light runs along it. It is 60 wide and 20 high.
function flatline(set) {
  const d = 'M0 12h5l1.5-2 1.5 2h2l1.500-9 2.500 14 1.500-5h4l1.500-4 2 6 1.500-2H60';
  return draw('svg', { viewBox: '0 0 60 20', class: 'flatline', ...set }, draw('path', { class: 'trace', d }), draw('path', { class: 'light', d, pathLength: 100 }));
}
