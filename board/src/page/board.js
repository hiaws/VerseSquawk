'use strict';
// The page only shows what the program read. All text goes in as text, never as markup: names come
// from other players.
const $ = (id) => document.getElementById(id), body = document.body;
const make = (tag, set = {}, ...inside) => { const e = Object.assign(document.createElement(tag), set); e.append(...inside); return e; };
const drawn = (tag, set, ...inside) => { const e = document.createElementNS('http://www.w3.org/2000/svg', tag); for (const k in set) e.setAttribute(k, set[k]); e.append(...inside); return e; };
const tell = (what, more = {}) => window.ipc.postMessage(JSON.stringify({ do: what, ...more }));
const put = (e, text) => { if (e.textContent !== text) e.textContent = text; };
const span = (t) => `${Math.floor(t / 60)}:${String(t % 60).padStart(2, '0')}`;
const LOW = 30, NETS = { tacnet: 'Tacnet', iff: 'IFF', stations: 'All stations' }, ALERTS = { 'incoming missile': 'Missile', 'incoming fire': 'Fire', 'taking damage': 'Damage' };
const s = { all: null, at: 0, off: 'waiting', address: '', filter: 'all', find: '', arrange: 'name', view: 'tiles', open: null, frame: null, demo: null, problem: '' };

// ---- what a contact is

const nameOf = (m) => (m.callsign || m.friend_name ? m.name : '') || m.callsign || m.friend_name || m.handle || 'No name';
const down = (m) => m.status === 'downed' || m.status === 'dead', alertOf = (m) => !m.lost && m.condition?.alert || '';
const age = (m) => m.age_s + Math.floor((performance.now() - s.at) / 1000);
const mean = (list) => list?.length ? Math.round(list.reduce((a, b) => a + b) / list.length) : undefined;
const levels = (m) => [m.condition?.hp, m.condition?.craft?.hull, mean(m.condition?.craft?.shields)];
// The API has the name of the ship, not its class, so the maker is its first word.
const WORDS = new Map([...Object.values(MAKERS).map((t) => [t.name.toLowerCase(), t]), ['roberts', MAKERS.RSI], ['musashi', MAKERS.MISC]]);
const makerNamed = (ship) => WORDS.get((ship ?? '').split(' ')[0].toLowerCase());
const model = (ship) => makerNamed(ship) && ship.includes(' ') ? ship.slice(ship.indexOf(' ') + 1) : ship;
const near = (place) => (place ?? '').split(' > ').reverse().slice(0, 2).join(', ');
const FILTERS = {
  all: { name: 'All', is: () => true }, squad: { name: 'Squad', is: (m) => m.group }, friends: { name: 'Friends', is: (m) => m.friend },
  alerts: { name: 'Alerts', is: (m) => alertOf(m), call: true }, down: { name: 'Down', is: (m) => down(m) && !m.lost, call: true }, lost: { name: 'Lost', is: (m) => m.lost }
};
const byName = (a, b) => nameOf(a).localeCompare(nameOf(b), 'en', { numeric: true }) || (a.id < b.id ? -1 : 1);
const trouble = (m) => m.lost ? 900 : alertOf(m) ? 0 + (levels(m)[1] ?? levels(m)[0] ?? 100) : down(m) ? 200 : 300 + Math.min(...levels(m).slice(0, 2).map((v) => v ?? 100));
const ARRANGE = {
  name: { by: byName }, worst: { by: (a, b) => trouble(a) - trouble(b) || byName(a, b) },
  place: { part: (m) => m.place || '', none: 'Location not shared', head: (at) => [at.split(' > ').at(-1), at.split(' > ').slice(0, -1).join(' > ')] },
  ship: { part: (m) => m.ship || '', none: 'No ship', head: (ship) => [ship, ''] }
};

// ---- the contacts

const rows = new Map(), parts = new Map();
function person(m) {
  let r = rows.get(m.id);
  if (!r) {
    r = { e: make('button', { type: 'button' }), name: make('b', { className: 'name' }), tag: make('span', { className: 'tag' }), seen: make('span', { className: 'seen' }), ship: make('span', { className: 'ship' }), status: make('span', { className: 'status' }), place: make('span', { className: 'place' }) };
    r.bars = ['Health', 'Hull', 'Shields'].map((label) => { const fill = make('u'), value = make('b'); return { box: make('span', { className: 'bar' }, make('em', { textContent: label }), value, fill), fill, value }; });
    r.e.append(r.name, r.tag, r.seen, r.ship, r.status, r.place, make('span', { className: 'bars' }, ...r.bars.map((b) => b.box)));
    r.e.onclick = () => open(s.open === m.id ? null : m.id); rows.set(m.id, r);
  }
  r.m = m; const key = JSON.stringify({ ...m, age_s: 0 }); if (key === r.key) return r; r.key = key;
  const alert = alertOf(m), role = m.condition?.role;
  r.e.className = ['one', m.friend && 'friend', !m.ship && 'bare', m.lost ? 'lost' : alert ? 'alert' : down(m) && 'down'].filter(Boolean).join(' ');
  put(r.name, nameOf(m)); put(r.ship, m.ship ? model(m.ship) : down(m) || !m.status ? near(m.place) || 'Location not shared' : m.status[0].toUpperCase() + m.status.slice(1)); put(r.status, [m.status, role !== 'unknown' && role].filter(Boolean).join(', ') || 'Status not shared'); put(r.place, near(m.place) || 'Location not shared');
  levels(m).forEach((v, i) => { const b = r.bars[i]; b.box.className = 'bar' + (v === undefined ? ' no' : v <= LOW ? ' low' : ''); b.fill.style.setProperty('--w', (v ?? 0) + '%'); put(b.value, v === undefined ? '' : String(v)); });
  r.e.title = [nameOf(m), m.ship, m.status, m.place].filter(Boolean).join('\n');
  return r;
}
function heard(r) { // how long ago counts on between the program's reports
  const { m } = r, t = age(m);
  put(r.tag, m.lost ? span(t) : ALERTS[alertOf(m)] ?? alertOf(m) ?? ''); if (!m.lost && !alertOf(m) && down(m)) put(r.tag, m.status[0].toUpperCase() + m.status.slice(1));
  put(r.seen, t < 3 ? 'Now' : `${t} s ago`);
}
const shown = () => {
  const words = s.find.toLowerCase().split(/\s+/).filter(Boolean), text = (m) => [nameOf(m), m.friend_name, m.handle, m.ship, m.place, m.status].join(' ').toLowerCase();
  return (s.all?.contacts ?? []).filter((m) => FILTERS[s.filter].is(m) && words.every((w) => text(m).includes(w)));
};
function draw() {
  const all = s.all?.contacts ?? [], list = shown(), how = ARRANGE[s.arrange];
  for (const have of [rows, strips]) for (const [id, r] of have) if (!all.some((m) => m.id === id)) { r.e.remove(); have.delete(id); }
  // Tiles get smaller with the size of the group, not of the selection, so that a filter changes nothing else.
  body.dataset.view = s.view; body.dataset.fit = all.length <= 12 ? 'l' : all.length <= 40 ? 'm' : 's'; body.dataset.people = list.length ? 'yes' : 'no';
  let order = [];
  if (s.view === 'all') order = everything(list);
  else if (how.part) {
    const sets = new Map(); for (const m of list) { const at = how.part(m); if (!sets.has(at)) sets.set(at, []); sets.get(at).push(m); }
    for (const [at, some] of [...sets].sort((a, b) => !a[0] - !b[0] || b[1].length - a[1].length || a[0].localeCompare(b[0]))) {
      let p = parts.get(at); if (!p) { p = make('div', { className: 'part' }, make('i'), make('span'), make('b')); parts.set(at, p); }
      const [head, more] = at ? how.head(at) : [how.none, '']; put(p.children[0], head); put(p.children[1], more); put(p.children[2], String(some.length));
      order.push(p, ...some.sort(byName).map((m) => person(m).e));
    }
  } else order = list.sort(how.by).map((m) => person(m).e);
  const box = $('people'), stay = new Set(order); for (const e of [...box.children]) if (!stay.has(e)) e.remove();
  order.forEach((e, i) => { if (box.children[i] !== e) box.insertBefore(e, box.children[i] ?? null); });
  for (const r of rows.values()) { r.e.ariaPressed = r.m.id === s.open; heard(r); }
  for (const r of strips.values()) r.e.ariaPressed = r.m.id === s.open;
  if (s.view === 'all') around_all();
  if (pointed) tip(pointed.isConnected ? pointed : null);
  $('filters').replaceChildren(...Object.entries(FILTERS).map(([id, f]) => {
    const n = all.filter(f.is).length, b = make('button', { type: 'button', className: (n ? '' : 'none ') + (f.call ? 'call' : '') }, make('b', { textContent: n }), f.name); b.ariaPressed = id === s.filter; b.dataset.filter = id;
    b.onclick = () => { s.filter = s.filter === id ? 'all' : id; draw(); $('filters').querySelector(`[data-filter=${id}]`).focus({ focusVisible: false }); }; return b;
  }));
  for (const b of $('views').children) b.ariaPressed = b.dataset.view === s.view;
  empty(all, list); around(); detail();
}
function empty(all, list) {
  const locked = ['locked', 'old'].includes(s.off) || !!s.off && desk.locked; $('unlock').hidden = !locked; $('unlock-said').hidden = !locked || !desk.text; put($('unlock-said'), desk.text);
  if (list.length) return;
  const nets = Object.values(s.all?.nets ?? {}).filter(Boolean), [head, text] =
    s.problem ? ['This cannot work', s.problem]
    : s.off === 'strange' ? ['VerseSquawk answers strangely', 'This window and VerseSquawk may be of different versions. Update both.']
    : s.off === 'waiting' ? ['Looking for VerseSquawk', '']
    : locked ? [s.off === 'old' || desk.old ? 'VerseSquawk has a new passphrase' : 'VerseSquawk asks for its passphrase', 'You find it in VerseSquawk, in the settings under For developers.\nIt is shown only when it is made. If you do not have it any more, make a new one there.']
    : s.off && desk.state ? ['No net is connected', 'Connect to a net, and transmit.']
    : s.off ? ['VerseSquawk is not there', 'Start it and transmit. This window finds it by itself.\nVerseSquawk also needs a passphrase of its own, and its API switched on: both are in its settings, under For developers.']
    : all.length ? ['Nobody matches', s.find ? 'Nobody here fits what you search for.' : `Nobody is under "${FILTERS[s.filter].name}" right now.`]
    : !nets.length ? ['No net is connected', 'Connect to a net in VerseSquawk, and transmit.']
    : !nets.some((n) => n.on_air) ? ['You are not transmitting', 'You see the others only while they can see you.\nHold the button in VerseSquawk to transmit.']
    : ['Nobody else is here yet', 'Contacts appear as soon as somebody transmits.'];
  put($('empty').children[0], head); put($('empty').children[1], text); $('demo').hidden = all.length > 0 || !!s.demo;
}
function around() {
  const { all } = s, nets = Object.entries(all?.nets ?? {}).filter(([, n]) => n), live = nets.some(([, n]) => n.on_air), broken = nets.some(([, n]) => !n.connected);
  body.dataset.link = s.off || !nets.length ? 'off' : broken || !live ? 'wait' : 'on';
  const me = all?.me; put($('who'), me && !s.demo && !all.demo ? `Received by ${nameOf(me)}` : ''); $('simulated').hidden = !(s.demo || all?.demo);
  const theme = makerNamed(me?.ship) ?? NEUTRAL; if (theme !== s.theme) { s.theme = theme; paint(theme); }
  const quiet = nets.reduce((n, [, v]) => n + v.silent, 0), away = nets.reduce((n, [, v]) => n + v.away, 0);
  put($('foot'), s.demo ? 'Made-up contacts. Nothing is received.' : s.off ? desk.state ? 'The buttons switch VerseSquawk. Nothing else is sent from here.' : 'Read only. Nothing is sent from here.' : [`Reads ${s.address}`, ...nets.map(([id, n]) => `${NETS[id] ?? id}: ${!n.connected ? 'link lost' : n.on_air ? 'on air' : 'connected'}`), quiet && `${quiet} silent, can read you`, away && `${away} away`].filter(Boolean).join('.  '));
}

// ---- one contact in full

function dress(e, theme) { // the colours of their ship, on the pane only
  const root = document.documentElement.style, before = root.cssText; paint(theme);
  const own = root.cssText; root.cssText = before; e.style.cssText = own;
}
function open(id) {
  s.open = id; s.frame = id && s.demo?.frame(id) || null; if (!s.demo) tell('watch', { id }); draw();
  if (id) (s.view === 'all' ? strips : rows).get(id)?.e.scrollIntoView({ block: 'nearest' });
}
const at = (a, r) => `${(75 + Math.cos(a) * r).toFixed(1)} ${(75 + Math.sin(a) * r).toFixed(1)}`;
function shields(faces, hull) {
  // The game's order is front, back, left, right. With another number of sides nobody knows which is which.
  const n = faces.length, named = n === 4 ? [['Front', -90], ['Back', 90], ['Left', 180], ['Right', 0]] : n === 2 ? [['Front', -90], ['Back', 90]] : faces.map((_, i) => ['', -90 + i * 360 / n]), half = (n === 1 ? 179.9 : 180 / n - 5) * Math.PI / 180;
  const arc = (mid, part, colour) => drawn('path', { class: 'side', d: `M${at(mid - half * part, 60)}A60 60 0 ${half * part > Math.PI / 2 ? 1 : 0} 1 ${at(mid + half * part, 60)}`, stroke: colour });
  $('d-shields').replaceChildren(...faces.flatMap((v, i) => { const mid = named[i][1] * Math.PI / 180; return [arc(mid, 1, 'var(--track)'), ...(v > 0 ? [arc(mid, v / 100, v <= LOW ? 'var(--hot)' : 'var(--main)')] : [])]; }),
    drawn('path', { class: 'hull', d: 'M75 39L96 57V97L85 107H65L54 97V57Z' }), drawn('text', { x: 75, y: 82, class: 'big' }, hull === undefined ? '-' : String(hull)), drawn('text', { x: 75, y: 97, class: 'small-text' }, 'Hull'),
    ...(n === 4 ? [[75, 34], [75, 124], [37, 79], [113, 79]] : n === 2 ? [[75, 34], [75, 124]] : []).map(([x, y], i) => drawn('text', { x, y }, String(faces[i]))));
  $('d-shields').setAttribute('aria-label', `Hull ${hull ?? 'unknown'}. Shields: ${faces.map((v, i) => `${named[i][0]} ${v}`).join(', ') || 'none'}`);
}
const flat = (o, path = '') => Object.entries(o ?? {}).flatMap(([k, v]) => v === null || v === undefined || typeof v === 'string' && v.endsWith('_UNSPECIFIED') || Array.isArray(v) && !v.length ? [] : typeof v === 'object' && !(Array.isArray(v) && v.every((x) => typeof x !== 'object')) ? flat(v, `${path}${k}.`) : [[path + k, Array.isArray(v) ? v.join(', ') : String(v)]]);
function fill(list, pairs) { // keeps what is there, so that text can be selected
  const key = JSON.stringify(pairs.map(([k, , c]) => [k, c])); if (list.key !== key) { list.key = key; list.replaceChildren(...pairs.flatMap(([k, , c]) => [make('dt', { textContent: k }), make('dd', { className: c ?? '' })])); }
  pairs.forEach(([, v], i) => put(list.children[i * 2 + 1], v));
}
function detail() {
  const m = s.all?.contacts.find((m) => m.id === s.open), pane = $('detail');
  if (s.open && !m) { s.open = null; if (!s.demo) tell('watch', { id: null }); }
  pane.hidden = !m; if (!m) return;
  const c = m.condition, k = c?.craft, maker = makerNamed(m.ship), theme = maker ?? NEUTRAL, alert = alertOf(m);
  if (pane.theme !== theme) { pane.theme = theme; dress(pane, theme); }
  pane.className = m.lost ? 'lost' : alert ? 'alert' : ''; put($('d-name'), nameOf(m));
  $('d-ship').hidden = !m.ship; $('d-maker').hidden = !maker; put($('d-maker'), maker?.name ?? ''); put($('d-craft'), m.ship ? model(m.ship) : '');
  const state = [m.status, c?.role && c.role !== 'unknown' && c.role].filter(Boolean).join(', ');
  $('d-state').replaceChildren(...(m.lost ? [make('b', { textContent: 'Signal lost. ' }), 'Last known: '] : alert ? [make('b', { textContent: alert[0].toUpperCase() + alert.slice(1) }), '. '] : []), state ? state[0].toUpperCase() + state.slice(1) : 'Status not shared');
  $('d-state-grid').className = k ? '' : 'foot'; $('d-state-grid').hidden = !c; if (k) shields(k.shields ?? [], k.hull);
  const gauges = [['Health', c?.hp], ...(k ? [['Hydrogen', k.hydrogen], ['Quantum', k.quantum]] : [])];
  $('d-gauges').replaceChildren(...gauges.map(([name, v]) => { const bar = make('i'); bar.style.setProperty('--w', (v ?? 0) + '%'); return make('div', { className: 'gauge' + (v === undefined ? ' no' : v <= LOW ? ' low' : '') }, make('div', {}, make('span', { textContent: name }), make('b', { textContent: v === undefined ? 'Not sent' : v + ' %' })), bar); }));
  const stock = [k?.decoys !== undefined && `${k.decoys} decoys`, k?.noise !== undefined && `${k.noise} noise`].filter(Boolean).join(', ');
  fill($('d-facts'), [
    ['Location', m.place || 'Not shared'], ...(k?.destination ? [['Travels to', k.destination + (k.eta_s ? `, in ${span(k.eta_s)}` : '')]] : []), ...(k?.mode ? [['Mode', k.mode]] : []), ...(stock ? [['Stock', stock]] : []), ...(k?.warnings?.length ? [['Warnings', k.warnings.join(', '), 'hot']] : []),
    ...(m.note ? [['Note', m.note, 'hot']] : []), ...(m.friend ? [['Friend', m.friend_name, 'good']] : []), ...(m.handle ? [['Says they are', m.handle]] : []), ['Heard on', [...m.nets.map((id) => NETS[id] ?? id), m.group && !m.nets.includes('tacnet') && 'in your squad'].filter(Boolean).join(', ')], ['Last heard', heardText(m)]
  ]);
  const values = flat(s.frame); fill($('d-values'), values.length ? values : [['Nothing yet', '']]);
}
const heardText = (m) => { const t = age(m); return t < 3 ? 'Now' : t < 60 ? `${t} s ago` : `${span(t)} min ago`; };

// ---- what the player does

for (const b of $('views').children) b.onclick = () => { s.view = b.dataset.view; draw(); };
$('search').oninput = () => { s.find = $('search').value; draw(); };
$('arrange').onchange = () => { s.arrange = $('arrange').value; $('board').scrollTop = 0; draw(); };
$('d-close').onclick = () => { const e = (s.view === 'all' ? strips : rows).get(s.open)?.e; open(null); e?.focus({ focusVisible: false }); };
$('bar').onpointerdown = (e) => { if (e.button === 0 && !e.target.closest('button')) tell(e.detail === 2 ? 'maximize' : 'drag'); };
$('bar').ondblclick = (e) => { if (!e.target.closest('button')) tell('maximize'); };
for (const id of ['minimize', 'maximize', 'close']) $(id).onclick = () => tell(id);
for (const e of $('edges').children) e.onpointerdown = (p) => { if (p.button === 0) tell('resize', { edge: e.dataset.edge }); };
$('pin').onclick = () => { const on = $('pin').ariaPressed !== 'true'; $('pin').ariaPressed = on; tell('pin', { on }); };
for (const [on, held] of [['pointerenter', true], ['pointerleave', false]]) $('feed').addEventListener(on, () => { news.held = held; if (!held) feed(); });
$('board').onscroll = () => tip(null);
$('demo').onclick = () => demo(100);
$('unlock').onsubmit = (e) => { e.preventDefault(); const passphrase = $('key').value; $('key').value = ''; if (passphrase) act('unlock', { passphrase }); };
$('simulated').onclick = () => demo(0);
oncontextmenu = (e) => { if (!e.target.closest('input,#d-facts,#d-values')) e.preventDefault(); };
ondragover = ondrop = (e) => e.preventDefault();
onkeydown = (e) => {
  if (e.key === 'Escape') { if (s.open) return $('d-close').click(); if (s.find) { s.find = $('search').value = ''; draw(); } return; }
  if (e.key === 'f' && e.ctrlKey) { e.preventDefault(); return $('search').focus(); }
  const from = e.target.closest?.('.one,.strip'), way = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[e.key]; if (!from || !way) return;
  e.preventDefault(); const all = [...$('people').querySelectorAll('.one,.strip')], across = s.view === 'tiles' && e.key.match(/Up|Down/) ? all.filter((o) => o.offsetTop === from.offsetTop).length : 1;
  all[all.indexOf(from) + way * across]?.focus();
};

function demo(count) {
  clearInterval(s.ticking); s.demo = count ? Demo(count) : null; s.open = s.frame = null; s.all = null; s.off = 'waiting'; s.at = performance.now(); for (const have of [rows, strips]) { have.forEach((r) => r.e.remove()); have.clear(); } forget();
  if (!count) { tell('watch', { id: null }); return draw(); }
  const show = () => { s.all = s.demo.answer(); s.off = ''; s.at = performance.now(); arrive(s.all.contacts); s.frame = s.open && s.demo.frame(s.open); draw(); };
  s.ticking = setInterval(() => { s.demo.step(); show(); }, 1000); show();
}

// ---- what the program says

const said = {
  start(m) { if (m.problem) { s.problem = m.problem; draw(); } else if (m.demo) demo(m.demo); },
  contacts(m) { s.all = m.all; s.at = performance.now(); s.address = m.address; s.off = ''; arrive(s.all.contacts); draw(); },
  off(m) { s.all = null; news.before = null; news.fresh.clear(); s.off = m.why; s.frame = null; draw(); },
  frame(m) { if (m.id === s.open) { s.frame = m.frame; detail(); } }
};
function receive(m) { if (!s.demo || m.is === 'start') (said[m.is] ?? desked[m.is])?.(m); }
paint(NEUTRAL); draw(); tell('hello');
