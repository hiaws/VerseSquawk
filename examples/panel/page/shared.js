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
// "Stanton > Crusader > Yela": the last part says the most.
const place = (text) => { const parts = text.split(' > '); return parts.length > 1 ? `${parts.at(-1)}, ${parts.at(-2)}` : text; };
const ago = (s) => s < 60 ? `${s} s ago` : `${Math.floor(s / 60)} min ago`;

/// What is urgent about somebody, or nothing.
function trouble(who) {
  if (who.lost) return '';
  if (who.status === 'downed') return 'Downed';
  if (who.status === 'dead') return 'Dead';
  if (who.condition?.alert && who.condition.alert !== 'unknown') return first(who.condition.alert);
  return who.intent?.call === 'needs_help' ? 'Needs help' : '';
}
