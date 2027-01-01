'use strict';
// What the panel shows. It gets the answer of Verseband's API once a second, the same JSON as from
// GET /v1/contacts, and draws it. The program around it (main.rs) asks the API and keeps the key: this page
// never has it. What it shares with the overlay is in shared.js.

// ---- what the player has chosen. Only on this computer, in this page's own storage.

const mine = { theme: 'match', accent: null, by: 'who', system: null, still: false, snap: false, side: 'auto', pin: false, ...JSON.parse(localStorage.getItem('mine') ?? '{}') };
mine.over = { on: false, show: 'friends', detail: 'none', ground: 45, zoom: 100, game: false, spot: null, ...mine.over };
const keep = (change) => { Object.assign(mine, change); localStorage.setItem('mine', JSON.stringify(mine)); };

// ---- colours

let myShip = '';
// Dark or light text on the accent, whatever can be read better.
const bright = (hex) => { const [r, g, b] = [1, 3, 5].map((i) => (parseInt(hex.slice(i, i + 2), 16) / 255) ** 2.2); return .2126 * r + .7152 * g + .0722 * b; };
function colour() {
  const theme = mine.theme === 'match' ? themeOfShip(myShip) : THEMES.find((one) => one.name === mine.theme) ?? THEMES[0], accent = mine.accent ?? theme.accent;
  paint({ ...theme, accent });
  document.documentElement.style.setProperty('--on-accent', bright(accent) > .2 ? '#0c0d0f' : '#ffffff');
  $('match').setAttribute('aria-pressed', mine.theme === 'match');
  $('accent').value = accent;
  for (const e of $('themes').children) e.setAttribute('aria-pressed', e.textContent === mine.theme);
  for (const e of $('side').children) e.setAttribute('aria-pressed', e.dataset.side === mine.side);
  colourStage();
  overlay();
}
// Also for whoever has switched them off in Windows.
const calm = matchMedia('(prefers-reduced-motion: reduce)');
function motion() { stage.still = mine.still || calm.matches; $('still').checked = mine.still; document.documentElement.classList.toggle('still', stage.still); paintStage(); overlay(); }
$('still').onchange = () => { keep({ still: $('still').checked }); motion(); };
calm.onchange = motion;
$('themes').append(...THEMES.map((theme) => {
  const e = make('button', 'theme', theme.name);
  for (const name of ['bg', 'ink', 'accent']) e.style.setProperty('--t-' + name, theme[name]);
  e.onclick = () => { keep({ theme: theme.name, accent: null }); colour(); };
  return e;
}));
$('match').onclick = () => { keep({ theme: 'match', accent: null }); colour(); };
$('accent').oninput = () => { keep({ accent: $('accent').value }); colour(); };
// One sheet at a time.
const SHEETS = { palette: 'colours', overlay: 'over' };
function sheet(which) { for (const [name, key] of Object.entries(SHEETS)) { $(name).hidden = name !== which; $(key).setAttribute('aria-expanded', name === which); } }
for (const [name, key] of Object.entries(SHEETS)) $(key).onclick = () => sheet($(name).hidden ? name : null);
addEventListener('pointerdown', (e) => { if (!e.target.closest('.sheet, #colours, #over')) sheet(); });
addEventListener('keydown', (e) => { if (e.key === 'Escape') sheet(); });

// ---- the overlay. It is a window of its own, see overlay.js. Here are its settings.

let moving = false;
function overlay(change) {
  keep({ over: { ...mine.over, ...change } });
  const { on, show, detail, ground, zoom, game } = mine.over, root = getComputedStyle(document.documentElement);
  $('over-on').setAttribute('aria-pressed', on); $('over-on').textContent = on ? 'Overlay is on' : 'Show the overlay';
  if (!on) moving = false;
  $('over-move').disabled = !on; $('over-move').setAttribute('aria-pressed', moving); $('over-move').textContent = moving ? 'Done' : 'Move it';
  for (const group of document.querySelectorAll('.choice[data-of]')) for (const e of group.children) e.setAttribute('aria-pressed', mine.over[group.dataset.of] === e.dataset.to);
  $('ground').value = ground; $('ground-says').textContent = ground + ' %'; $('zoom').value = zoom; $('zoom-says').textContent = zoom + ' %'; $('over-game').checked = game;
  const colours = { light: document.documentElement.classList.contains('light') };
  for (const name of ['bg', 'ink', 'accent']) colours[name] = root.getPropertyValue('--' + name).trim();
  tell('overlay', { on, moving, only_with: game ? 'StarCitizen.exe' : null, spot: mine.over.spot, page: { show, detail, ground, zoom, moving, still: stage.still, colours } });
}
$('over-on').onclick = () => overlay({ on: !mine.over.on });
$('over-move').onclick = () => { moving = !moving; overlay(); };
for (const group of document.querySelectorAll('.choice[data-of]')) for (const e of group.children) e.onclick = () => overlay({ [group.dataset.of]: e.dataset.to });
for (const name of ['ground', 'zoom']) $(name).oninput = () => overlay({ [name]: Number($(name).value) });
$('over-game').onchange = () => overlay({ game: $('over-game').checked });

// ---- one person

const arc = (from, to) => { const at = (a) => `${(50 + 45 * Math.sin(a)).toFixed(2)} ${(50 - 45 * Math.cos(a)).toFixed(2)}`; return `M${at(from)}A45 45 0 ${to - from > Math.PI ? 1 : 0} 1 ${at(to)}`; };
/// The ship inside its shield. The hull drains from the ship, and is the number. On foot, all of it is the health.
function ring(who) {
  const { hp, craft } = who.condition ?? {}, inShip = craft?.hull != null, value = inShip ? craft.hull : hp;
  // Down or dead: that says more than any number.
  if (isDown(who) || isDead(who)) {
    const e = draw('svg', { viewBox: '0 0 100 100', class: 'ring bad', role: 'img', 'aria-label': trouble(who) }, draw('path', { class: 'back', d: arc(0, 2 * Math.PI - .001) }));
    if (isDead(who)) { e.append(draw('path', { class: 'person', transform: 'translate(22 21) scale(2.33)', d: SYMBOLS.skull })); return e; }
    if (hp > 0) e.append(draw('path', { class: 'front bad', d: arc(0, 2 * Math.PI * Math.min(hp, 99.9) / 100) }));
    e.append(flatline({ x: 14, y: 28, width: 72, height: 24 }), draw('text', { x: 50, y: 78, class: 'aid' }, 'AID'));
    return e;
  }
  if (value == null) return who.ship ? draw('svg', { viewBox: '0 0 100 100', class: 'ring' }, draw('g', { transform: 'translate(18 18) scale(.0625)' }, ...silhouette(who.ship))) : null;
  const sides = inShip ? sidesOf(craft.shields ?? []) : [{ middle: Math.PI, half: Math.PI - .001, value: hp }], e = draw('svg', { viewBox: '0 0 100 100', class: `ring ${tone(value)}`, role: 'img' });
  if (!sides.length) e.append(draw('path', { class: 'back', d: arc(0, 2 * Math.PI - .001) }));
  for (const { middle, half, value: side } of sides) {
    e.append(draw('path', { class: 'back', d: arc(middle - half, middle + half) }));
    // One arc empties like a clock, several shrink to their middle.
    const full = half * side / 100, start = sides.length > 1 ? middle - full : middle - half;
    if (side > 0) e.append(draw('path', { class: `front ${side < 35 ? 'bad' : ''}`, d: arc(start, start + 2 * full) }));
  }
  e.append(inShip ? draw('g', { transform: 'translate(24 12) scale(.0508)' }, ...silhouette(who.ship, value)) : draw('path', { class: 'person', transform: 'translate(29 15) scale(1.75)', d: SYMBOLS.person }));
  e.append(draw('text', { x: 50, y: 82 }, String(value)));
  e.setAttribute('aria-label', inShip ? `Hull ${value} %` + (craft.shields?.length ? `, shields ${craft.shields.join(', ')} %` : '') : `Health ${value} %`);
  return e;
}
const DOING = { landed: 'gear', 'quantum travel': 'quantum', flying: 'engine', dead: 'skull' };
const BROKEN = { shields: 'shield', weapons: 'gun', cooling: 'cooler', thrusters: 'engine', power: 'power', quantum: 'quantum', radar: 'radar' };
/// A bar of small blocks. Fuel is only worth a look when it runs low.
function gauge(name, symbol, value) {
  const e = make('span', `gauge ${name === 'Fuel' || name === 'Quantum' ? value < 20 ? 'bad' : '' : tone(value)}`, sign(symbol), make('b', '', name), make('em', '', String(value)), make('i'));
  e.style.setProperty('--full', value + '%');
  return e;
}
function card(who) {
  const { condition, status } = who, craft = condition?.craft, urgent = trouble(who), dial = ring(who);
  const doing = [status && !isDown(who) && !isDead(who) && first(status), condition?.role && condition.role !== 'unknown' && condition.role, craft?.mode && craft.mode !== 'unknown' && craft.mode].filter(Boolean).join(', ');
  const jump = craft?.destination && `To ${craft.destination}` + (craft.eta_s ? `, ${craft.eta_s} s` : ''), broken = craft?.warnings?.filter((one) => one !== 'unknown') ?? [];
  const text = make('div', '', make('h4', '', who.name, who.lead ? make('small', '', ' Leader') : ''));
  const line = (what, look, symbol) => { if (what) text.append(make('p', look, symbol && sign(symbol), what)); };
  line(urgent, 'alert', signOf(who)); line(who.ship, 'ship'); line(who.lost ? `Last seen ${ago(who.age_s)}` : jump || doing, '', !who.lost && (jump ? 'quantum' : DOING[status])); line(who.place && place(who.place)); line(!who.lost && who.late_s > 0 && `Delayed by ${ago(who.late_s)}`, 'alert'); line(urgent !== 'Needs help' && wish(who.intent), 'wish'); line(who.note, 'alert');
  if (!urgent && !who.ship && !who.place && !doing && !wish(who.intent)) line('Shares only the name');
  if (broken.length) text.append(make('p', 'broken', ...broken.map((one) => make('span', '', sign(BROKEN[one]), first(readable(one))))));
  const tanks = [['Fuel', 'fuel', craft?.hydrogen], ['Quantum', 'quantum', craft?.quantum]].filter(([, , full]) => full != null);
  if (tanks.length) text.append(make('div', 'tanks', ...tanks.map((one) => gauge(...one))));
  return make('article', ['card', dial ? '' : 'bare-one', urgent ? 'hot' : '', fell(who) ? 'fell' : '', who.lost ? 'lost' : ''].join(' '), dial, text);
}
// The same person keeps the same card until something about them changes. Who has just come and who was just hit light up.
const cards = new Map(), health = (who) => who.condition?.craft?.hull ?? who.condition?.hp ?? null;
let greeted = false;
function cardOf(who) {
  const old = cards.get(who.id), now = JSON.stringify({ ...who, age_s: who.lost ? ago(who.age_s) : 0, dead: isDead(who) });
  if (old?.now === now) return old.e;
  const e = card(who), hull = health(who);
  if (!old && greeted) e.classList.add('new');
  if (old && !who.lost && hull != null && hull < old.hull) e.classList.add('hit');
  cards.set(who.id, { now, hull, e });
  return e;
}
/// Puts these into a parent. What is in its place already is not touched, so nothing in it starts over.
function fill(parent, all) {
  all.forEach((e, i) => { if (parent.children[i] !== e) parent.insertBefore(e, parent.children[i] ?? null); });
  while (parent.children.length > all.length) parent.lastChild.remove();
}

// ---- everybody

const groupOf = (who) => who.group ? 'Squad' : who.friend ? 'Friends' : 'Strangers';
const areaOf = (who) => who.place ? partsOf(who.place).slice(0, 2).reverse().join(', ') : 'Place not shared';
function groups(all) {
  const found = new Map(mine.by === 'who' ? ['Squad', 'Friends', 'Strangers'].map((name) => [name, []]) : []);
  for (const who of all) { const name = mine.by === 'who' ? groupOf(who) : areaOf(who); if (!found.has(name)) found.set(name, []); found.get(name).push(who); }
  const list = [...found].filter(([, inside]) => inside.length);
  return mine.by === 'who' ? list : list.sort(([a], [b]) => (a === 'Place not shared') - (b === 'Place not shared') || a.localeCompare(b));
}
const NETS = { tacnet: 'Squad', iff: 'Friends', stations: 'Strangers' };
let last = null;
function show(all) {
  last = all;
  watch(all.contacts);
  const { me, contacts, nets } = all, map = mine.by === 'map', there = contacts.filter((who) => !who.lost).length;
  if (me && (me.ship ?? '') !== myShip) { myShip = me.ship ?? ''; if (mine.theme === 'match') colour(); }
  $('notice').hidden = !!me; $('me').hidden = $('sort').hidden = !me; $('people').hidden = !me || map; $('map').hidden = !me || !map;
  document.body.classList.toggle('live', Object.values(nets).some((net) => net?.on_air));
  $('made-up').hidden = !all.demo; $('made-up').textContent = window.ipc ? 'Made-up players. Switch the demo off in Verseband to see the real ones.' : 'Sample data, to try the design in a browser. Start verseband-panel.exe for the real people.';
  $('title').textContent = me ? there ? `${there} online` : 'Nobody else' : 'Not connected'; $('tab-count').textContent = me ? there : '-';
  const urgent = me ? contacts.filter((who) => (who.group || who.friend) && trouble(who)).sort((a, b) => urgency(b) - urgency(a)) : [];
  $('alarms').hidden = !urgent.length; $('tab').classList.toggle('hot', !!urgent.length);
  $('alarms').replaceChildren(...urgent.slice(0, 3).map((who) => make('li', isDown(who) ? 'down' : '', sign(signOf(who)), make('b', '', who.name), ` ${trouble(who).toLowerCase()}` + (who.place ? `, ${place(who.place)}` : ''))), ...(urgent.length > 3 ? [make('li', '', `And ${urgent.length - 3} more`)] : []));
  if (!me) { $('people').replaceChildren(); setStage(null); return notice('Your uplink is off', 'Start it in Verseband to see who is online.'); }
  const chips = Object.entries(NETS).map(([net, name]) => { const state = nets[net]; return make('span', 'net' + (!state?.on_air ? '' : state.connected ? ' on' : ' lost'), name); });
  const craft = me.condition?.craft, inShip = craft?.hull != null;
  $('self').replaceChildren(make('h2', '', me.name), ...[[me.ship ?? (me.condition?.hp != null && 'On foot'), 'ship'], [me.place && place(me.place)], [wish(me.intent), 'wish']].filter(([text]) => text).map(([text, look]) => make('p', look, text)), !me.ship && !me.place && !me.condition ? make('p', '', 'You share only your name') : '');
  $('gauges').replaceChildren(...[inShip ? ['Hull', 'hull', craft.hull] : ['Health', 'lifesupport', me.condition?.hp], ['Shields', 'shield', shield(craft)], ['Fuel', 'fuel', craft?.hydrogen], ['Quantum', 'quantum', craft?.quantum]].filter(([, , value]) => value != null).map((one) => gauge(...one)));
  $('nets').replaceChildren(...chips);
  $('stage').hidden = !setStage(me);
  for (const e of $('sort').children) e.setAttribute('aria-pressed', e.dataset.by === mine.by);
  if (map) return showMap([{ ...me, me: true }, ...contacts], mine.system, (system) => { keep({ system }); show(last); });
  const parts = groups(contacts).map(([name, inside]) => {
    const part = [...$('people').children].find((e) => e.dataset.name === name) ?? make('section', '', make('h3'), make('div', 'cards'));
    part.dataset.name = name; part.children[0].replaceChildren(name, make('span', '', String(inside.length))); fill(part.children[1], inside.map(cardOf));
    return part;
  });
  fill($('people'), parts);
  const here = new Set(contacts.map((who) => who.id));
  for (const id of cards.keys()) if (!here.has(id)) cards.delete(id);
  greeted = true;
}
for (const e of $('sort').children) e.onclick = () => { keep({ by: e.dataset.by }); show(last); };

// Instead of the people: why there are none, and what to do.
function notice(title, text, ask) {
  $('notice').hidden = false; $('ask').hidden = !ask;
  const [head, line] = [$('notice').children[0], $('notice').children[1]];
  if (head.textContent !== title) { head.textContent = title; line.textContent = text; }
}
function nobody(title, text, ask) {
  last = null; document.body.classList.remove('live');
  for (const id of ['me', 'sort', 'people', 'map', 'alarms', 'made-up']) $(id).hidden = true;
  $('people').replaceChildren(); cards.clear(); greeted = false; setStage(null); $('title').textContent = 'Not connected'; $('tab-count').textContent = '-'; $('tab').classList.remove('hot');
  notice(title, text, ask);
}
$('ask').onsubmit = (e) => {
  e.preventDefault();
  const key = $('key').value.trim(); $('key').value = '';
  if (!/^[\w-]{43}$/.test(key)) { $('wrong').textContent = 'That is not a Verseband API key.'; return; }
  $('wrong').textContent = ''; tell('key', { key, keep: $('keep').checked });
};
$('forget').onclick = () => { sheet(); tell('forget'); };

// ---- from the program around it, and to it

const hear = {
  people: show,
  closed: () => nobody('Verseband is not running', 'Start it, and the panel connects by itself.'),
  key: ({ wrong }) => { nobody('Connect the panel', 'The easy way: start it from Verseband, under Settings > Apps. It needs no key then. Or paste your API key here, from the main page of Verseband.', true); $('forget').hidden = true; if (wrong) $('wrong').textContent = 'Verseband does not accept this key. It may have a newer one.'; },
  kept: ({ kept }) => { $('forget').hidden = !kept; },
  // Whether the other program is there, and how the panel lies: free, beside it, over its edge, or there as a tab.
  snap: ({ name, found, form }) => {
    document.body.dataset.form = form; $('snap').hidden = !found || form !== 'free'; $('snap').textContent = `Snap to ${name}`; $('undock').hidden = $('side').hidden = form === 'free';
    $('snap').classList.toggle('main', !mine.snap);
  },
  // Where the windows were, for the next start.
  moved: (at) => keep({ at }),
  spot: ({ spot }) => keep({ over: { ...mine.over, spot } })
};
const receive = (message) => hear[message.is]?.(message);

$('snap').onclick = $('undock').onclick = () => { keep({ snap: document.body.dataset.form === 'free' }); tell('snap', { on: mine.snap, side: mine.side }); };
for (const e of $('side').children) e.onclick = () => { keep({ side: e.dataset.side }); colour(); tell('snap', { on: mine.snap, side: mine.side }); };
$('fold').onclick = () => { sheet(); tell('open', { on: false }); };
$('tab').onclick = () => tell('open', { on: true });
$('pin').onclick = () => { keep({ pin: !mine.pin }); $('pin').setAttribute('aria-pressed', mine.pin); tell('pin', { on: mine.pin }); };
$('low').onclick = () => tell('low');
$('close').onclick = () => tell('close');
$('bar').onpointerdown = (e) => { if (e.button === 0 && !e.target.closest('button') && document.body.dataset.form === 'free') tell('drag'); };
for (const e of $('edges').children) e.onpointerdown = () => tell('edge', { at: e.dataset.at });
oncontextmenu = (e) => { if (!e.target.closest('input')) e.preventDefault(); };
ondragover = ondrop = (e) => e.preventDefault();

$('pin').setAttribute('aria-pressed', mine.pin);
colour(); motion();
if (window.ipc) tell('hello', { snap: mine.snap, side: mine.side, pin: mine.pin, at: mine.at ?? null });
else { $('low').hidden = $('close').hidden = $('pin').hidden = $('over').hidden = true; show(SAMPLE); }
