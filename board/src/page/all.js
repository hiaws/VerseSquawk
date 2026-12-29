'use strict';
// The view "Everything": every value that the API has of somebody, one strip for each callsign, and what has just
// changed. Whatever this window has no place for is written out under its own name, so nothing is left out.
// With the pointer on a value, it shows where a program of your own finds it in the API.

// What it is, where it is in /v1/contacts, and where in /v1/telemetry. `part` is a share of 1 there.
const field = (label, path, frame, more = {}) => ({ label, path, frame, ...more });
const FACES = ['Front', 'Back', 'Left', 'Right'];
const FIELDS = {
  name: field('Name shown', 'name', 'transponder.name', { read: (m) => nameOf(m) }),
  lead: field('Leads the squad', 'lead', '', { read: (m) => m.lead ? 'Lead' : '' }),
  callsign: field('Callsign', 'callsign', 'transponder.callsign'),
  handle: field('Says they are', 'handle', 'transponder.handle'),
  friend_name: field('Your name for them', 'friend_name', 'transponder.friend_name'),
  status: field('Status', 'status', 'transponder.status'),
  role: field('Seat', 'condition.role', 'actor.state.crew_role'),
  alert: field('Alert', 'condition.alert', 'transponder.alert'),
  ship: field('Ship', 'ship', 'vehicle.state.name'),
  mode: field('Mode', 'condition.craft.mode', 'vehicle.state.master_mode.mode'),
  warnings: field('Warnings', 'condition.craft.warnings', 'transponder.warnings'),
  hp: field('Health', 'condition.hp', 'actor.vitals.health.current', { level: true }),
  hull: field('Hull', 'condition.craft.hull', 'vehicle.state.health', { level: true, part: true }),
  ...Object.fromEntries([0, 1, 2, 3, 4, 5].map((i) => [`face${i}`, field('Shield', `condition.craft.shields[${i}]`, `vehicle.state.shields.faces[${i}]`, { level: true, part: true, read: (m) => m.condition?.craft?.shields?.[i] })])),
  hydrogen: field('Hydrogen', 'condition.craft.hydrogen', 'vehicle.state.flight.instruments.hydrogen_fuel', { level: true, part: true }),
  quantum: field('Quantum fuel', 'condition.craft.quantum', 'vehicle.state.flight.instruments.quantum_fuel', { level: true, part: true }),
  decoys: field('Decoys', 'condition.craft.decoys', 'weapons.countermeasures[].amount'),
  noise: field('Noise', 'condition.craft.noise', 'weapons.countermeasures[].amount'),
  place: field('Location', 'place', 'actor.state.location.hierarchy[].display_name'),
  destination: field('Travels to', 'condition.craft.destination', 'vehicle.state.quantum_travel.destination.display_name'),
  eta: field('Arrives in', 'condition.craft.eta_s', 'vehicle.state.quantum_travel.eta_seconds', { quiet: true, read: (m) => m.condition?.craft?.eta_s === undefined ? '' : span(Math.max(0, m.condition.craft.eta_s)) }),
  nets: field('Heard on', 'nets', 'transponder.nets', { read: (m) => (m.nets ?? []).map((id) => NETS[id] ?? id).join(', ') }),
  age: field('Last heard', 'age_s', 'transponder.age_s', { quiet: true, read: (m) => m.lost ? span(age(m)) : age(m) < 3 ? 'Now' : `${age(m)} s ago` }),
  lost: field('Signal', 'lost', 'transponder.lost', { read: (m) => m.lost ? 'Lost' : '' }),
  id: field('Temporary id', 'id', '', { quiet: true }),
  note: field('Note', 'note', '')
};
// The group of a contact is in these two. They are the heading, not a value in the strip.
const TIES = [
  { is: (m) => m.friend && m.group, name: 'Squad + friend', text: 'Friends of yours who are in your squad', friend: true, group: true },
  { is: (m) => m.group, name: 'Squad', text: 'In your squad, but not a friend', friend: false, group: true },
  { is: (m) => m.friend, name: 'Friend', text: 'Friends who are not in your squad', friend: true, group: false },
  { is: () => true, name: 'All stations', text: 'Strangers on your shard. Nobody checks what they call themselves', friend: false, group: false }
];
const KNOWN = new Set([...Object.values(FIELDS).map((f) => f.path.replace(/\[\d\]$/, '')), 'friend', 'group']);
const dig = (o, path) => path.split('.').reduce((v, k) => v?.[k], o);
function valueOf(m, f) {
  const v = f.read ? f.read(m) : dig(m, f.path);
  return v === null || v === undefined ? '' : Array.isArray(v) ? v.join(', ') : typeof v === 'object' ? JSON.stringify(v) : String(v);
}
const valuesOf = (m) => Object.fromEntries(Object.entries(FIELDS).map(([id, f]) => [id, valueOf(m, f)]));
const unknown = (m) => flat(m).filter(([path]) => !KNOWN.has(path));
const faceName = (id, n) => (n === 4 || n === 2) && FACES[+id.slice(4)] || `Side ${+id.slice(4) + 1}`;

// ---- what came in just now

const news = { before: null, fresh: new Map(), feed: [], held: false };
function arrive(contacts) { // once for each answer of the API, in every view
  const now = new Map(contacts.map((m) => [m.id, { m, values: valuesOf(m) }])), { before } = news, time = new Date().toLocaleTimeString('en-GB'), fresh = [];
  news.fresh.clear(); news.before = now; if (!before) return;
  for (const [id, { m, values }] of now) {
    const old = before.get(id); if (!old) { fresh.push({ time, id, name: values.name, what: 'New contact' }); continue; }
    const n = m.condition?.craft?.shields?.length, changed = Object.keys(FIELDS).filter((f) => !FIELDS[f].quiet && values[f] !== old.values[f]); if (!changed.length) continue;
    news.fresh.set(id, new Set(changed));
    fresh.push({ time, id, name: values.name, hot: changed.includes('alert') && values.alert || changed.includes('lost') && m.lost, list: changed.map((f) => [f, f.startsWith('face') ? `Shield ${faceName(f, n).toLowerCase()}` : FIELDS[f].label, values[f] || (f === 'lost' ? 'Back' : 'None')]) });
  }
  for (const [id, { values }] of before) if (!now.has(id)) fresh.push({ time, id, name: values.name, what: 'Gone' });
  if (fresh.length) news.feed = [...fresh, ...news.feed].slice(0, 80);
}
function forget() { news.before = null; news.fresh.clear(); news.feed = []; }
function feed() {
  if (news.held || news.drawn === news.feed) return; news.drawn = news.feed;
  $('feed-lines').replaceChildren(...news.feed.map((n) => make('div', { className: n.hot ? 'hot' : '' }, make('time', { textContent: n.time }), make('b', { textContent: n.name }),
    make('p', {}, ...(n.list ?? []).map(([f, label, value]) => { const e = make('span', {}, label + ' ', make('i', { textContent: value })); e.tip = () => [FIELDS[f], value, label]; return e; }), n.what ?? ''))));
  if (!news.feed.length) $('feed-lines').replaceChildren(make('p', { textContent: 'Changes appear here as soon as they arrive.' }));
}

// ---- one strip for each callsign

const strips = new Map(), ties = [];
const heading = (tie) => {
  const e = make('div', { className: 'part tie' }, make('i', { textContent: tie.name }), make('span', { textContent: tie.text }), make('b'));
  e.tip = () => [{ label: 'Group', path: 'friend, group', frame: 'transponder.friend, group' }, `friend ${tie.friend}, group ${tie.group}`]; return e;
};
const COLUMNS = [['who', ['name', 'lead'], ['callsign', 'handle', 'friend_name']], ['state', ['status'], ['role', 'alert']], ['craft', ['ship'], ['mode', 'warnings']], ['body', ['hp'], ['hull']], ['guard'], ['fuel', ['hydrogen'], ['quantum']], ['stock', ['decoys'], ['noise']], ['where', ['place'], ['destination', 'eta']], ['signal', ['nets'], ['lost', 'age', 'id']]];
function cell(r, id) {
  const f = FIELDS[id], text = make('b'), e = make('span', { className: `v ${id}` }, text); if (f.level) e.append(make('u'));
  e.tip = () => [f, r.values[id], id.startsWith('face') ? `Shield ${faceName(id, r.faces).toLowerCase()}` : f.label]; r.cells[id] = { e, text }; return e;
}
function strip(m) {
  let r = strips.get(m.id);
  if (!r) {
    r = { e: make('button', { type: 'button' }), cells: {}, sides: [], values: {} };
    r.e.append(...COLUMNS.map(([name, ...lines]) => {
      if (name !== 'guard') return make('span', { className: `c ${name}` }, ...lines.map((ids) => make('span', { className: 'line' }, ...ids.map((id) => cell(r, id)))));
      const picture = drawn('svg', { viewBox: '0 0 34 34', 'aria-hidden': 'true' }); r.core = drawn('rect', { x: 12, y: 11, width: 10, height: 12 }); picture.append(r.core);
      r.sides = [[17, 4, 1, 0], [17, 30, 1, 0], [4, 17, 0, 1], [30, 17, 0, 1]].map(([x, y, dx, dy]) => { const back = drawn('path', { d: `M${x - dx * 11} ${y - dy * 11}L${x + dx * 11} ${y + dy * 11}`, class: 'back' }), side = drawn('path', {}); picture.append(back, side); return { back, side, x, y, dx, dy }; });
      return make('span', { className: 'c guard' }, picture, make('span', { className: 'faces' }, ...[0, 1, 2, 3, 4, 5].map((i) => cell(r, `face${i}`))));
    }));
    r.rest = make('span', { className: 'rest' }); r.e.append(r.rest);
    r.e.onclick = () => open(s.open === m.id ? null : m.id); strips.set(m.id, r);
  }
  const values = news.before?.get(m.id)?.values ?? valuesOf(m), fresh = news.fresh.get(m.id), c = m.condition, faces = c?.craft?.shields ?? [], more = unknown(m), alert = alertOf(m);
  r.m = m; r.faces = faces.length;
  r.e.className = ['strip', m.friend && 'friend', !c && !m.ship && !m.status && !m.handle && !m.friend && 'thin', m.lost ? 'lost' : alert ? 'alert' : down(m) && 'down'].filter(Boolean).join(' ');
  for (const id in FIELDS) {
    const box = r.cells[id]; if (!box) continue; const f = FIELDS[id], v = values[id]; r.values[id] = v;
    let text = v || '-';
    if (id === 'place' && v) text = v.split(' > ').reverse().join(', ');
    if (id === 'eta' && v) text = `in ${v}`;
    if (id === 'ship' && v) text = v;
    if (id === 'friend_name' && v) text = `"${v}"`;
    if (id === 'id') text = `#${v.slice(0, 5)}`;
    if (id.startsWith('face')) { box.e.hidden = !(faces.length ? +id.slice(4) < faces.length : id === 'face0'); if (v && (faces.length === 4 || faces.length === 2)) text = `${faceName(id, faces.length)[0]} ${v}`; }
    put(box.text, text); box.e.classList.toggle('no', !v); if (f.level) { box.e.classList.toggle('low', v !== '' && +v <= LOW); box.e.style.setProperty('--w', (+v || 0) + '%'); }
    if (fresh?.has(id)) box.e.classList.add('fresh'); else box.e.classList.remove('fresh');
  }
  r.cells.callsign.e.hidden = !values.callsign || values.callsign === values.name; r.cells.friend_name.e.hidden = !values.friend_name || values.friend_name === values.name;
  r.cells.handle.e.hidden = !values.handle && !(r.cells.callsign.e.hidden && r.cells.friend_name.e.hidden);
  for (const id of ['lead', 'lost', 'eta']) r.cells[id].e.hidden = !values[id];
  for (const id of ['role', 'warnings']) r.cells[id].e.hidden = !values[id];
  r.sides.forEach(({ back, side, x, y, dx, dy }, i) => {
    const v = faces.length === 4 || faces.length === 2 ? faces[i] : undefined, l = (v ?? 0) * .11; back.classList.toggle('none', v === undefined); side.setAttribute('class', v <= LOW ? 'low' : '');
    side.setAttribute('d', v > 0 ? `M${x - dx * l} ${y - dy * l}L${x + dx * l} ${y + dy * l}` : '');
  });
  const hull = c?.craft?.hull; r.core.setAttribute('class', hull === undefined ? 'none' : hull <= LOW ? 'low' : '');
  const key = JSON.stringify([values.note, more]); if (key !== r.key) {
    r.key = key; const tell = (label, path, frame, value) => { const e = make('span', {}, `${label} `, make('b', { textContent: value })); e.tip = () => [{ label, path, frame }, value]; return e; };
    r.rest.replaceChildren(...(values.note ? [tell('Note', 'note', '', values.note)] : []), ...more.slice(0, 12).map(([path, v]) => tell(path, path, '', v)), ...(more.length > 12 ? [`and ${more.length - 12} more`] : [])); r.rest.hidden = !values.note && !more.length;
  }
  return r;
}
function everything(list) {
  const order = [], left = new Set(list); if (!ties.length) ties.push(...TIES.map(heading));
  TIES.forEach((tie, i) => {
    const some = [...left].filter(tie.is).sort(byName); some.forEach((m) => left.delete(m)); if (!some.length) return;
    put(ties[i].children[2], String(some.length)); order.push(ties[i], ...some.map((m) => strip(m).e));
  });
  return order;
}
// ---- your own nets, and the buttons for them

// The buttons are there only while "Control from other programs" is on in VerseSquawk. What they may do is decided
// there: to connect and transmit, the player has to allow it in its window after every start.
const desk = { on: false, locked: false, old: false, state: null, hold: null, text: '' };
const STATES = { off: 'Off', connecting: 'Connecting', connected: 'Connected', on_air: 'On air', paused: 'On air, paused', waiting: 'Waits for the game', link_lost: 'Link lost' };
const act = (what, more = {}) => tell('control', { act: { act: what, ...more } });
function around_all() {
  const nets = s.all?.nets ?? {}, own = desk.state?.nets, ids = own ? Object.keys(NETS) : Object.keys(nets).filter((id) => nets[id]), key = JSON.stringify([ids.map((id) => [id, nets[id], own?.[id]]), desk.on, desk.locked, desk.old, desk.text]);
  const typing = desk.on && desk.locked && document.activeElement?.closest('#nets input');
  feed(); if (desk.hold || typing || key === desk.key) return;
  desk.key = key;
  $('nets').replaceChildren(...ids.map((id) => {
    const n = nets[id], mine = own?.[id], live = mine ? mine.state === 'on_air' : n.connected && n.on_air, broken = mine ? mine.state === 'link_lost' : !n.connected;
    const say = (text, path, value, label) => { const e = make('span', { textContent: text }); e.tip = () => [{ label, path, call: path.startsWith('nets') && mine && path.endsWith('state') ? 'control' : 'contacts', top: true }, String(value)]; return e; };
    return make('div', { className: broken ? 'broken' : live ? 'live' : '' }, make('b', { textContent: NETS[id] ?? id }),
      mine ? say(STATES[mine.state] ?? mine.state, `nets.${id}.state`, mine.state, 'State') : broken ? say('Link lost', `nets.${id}.connected`, false, 'Connected') : say(n.on_air ? 'On air' : 'Connected', `nets.${id}.on_air`, n.on_air, 'On air'),
      ...['silent', 'away', 'muted'].filter((key) => n?.[key]).map((key) => say(`${n[key]} ${key}`, `nets.${id}.${key}`, n[key], key[0].toUpperCase() + key.slice(1))), ...(n?.lead ? [say('You lead', `nets.${id}.lead`, true, 'You lead')] : []), ...(mine ? buttons(id, mine) : []));
  }), ...(desk.on ? [more()] : []));
}
function buttons(id, { state, grant }) {
  const all = [], may = grant === 'given';
  if (state === 'off' && may) all.push(holding(id, 'connect', 'Hold to connect'));
  if (state === 'connected' && may) all.push(holding(id, 'transmit', 'Hold to transmit'));
  if ((state === 'off' || state === 'connected') && !may) all.push(make('em', { textContent: grant === 'paused' ? 'You cut it in VerseSquawk. Allow it again there' : 'To use it here, allow it in VerseSquawk' }));
  if (['on_air', 'paused', 'waiting', 'link_lost'].includes(state)) { const b = make('button', { type: 'button', className: 'cut', textContent: 'Cut' }); b.onclick = () => act('cut', { net: id }); all.push(b); }
  if (state !== 'off') all.push(holding(id, 'disconnect', 'Hold to disconnect'));
  return all;
}
// The time runs in VerseSquawk, from its answer on. Letting go early ends the hold there, and nothing happens.
function holding(net, what, text) {
  const b = make('button', { type: 'button', className: `hold ${what}` }, make('u'), make('span', { textContent: text }));
  b.onpointerdown = (e) => { if (e.button || desk.hold) return; b.setPointerCapture(e.pointerId); desk.hold = { b }; desk.text = ''; b.classList.add('held'); act('begin', { net, what }); };
  b.onpointerup = b.onpointercancel = b.onlostpointercapture = () => release(b);
  return b;
}
function release(b) {
  if (desk.hold?.b !== b) return; clearTimeout(desk.hold.timer); desk.hold = null; b.classList.remove('held'); b.firstChild.getAnimations().forEach((a) => a.cancel()); act('finish'); desk.key = ''; around_all();
}
function more() {
  const e = make('div', { className: 'more' }), say = make('output', { textContent: desk.text });
  if (desk.locked) {
    const field = make('input', { type: 'password', placeholder: desk.old ? 'New control passphrase' : 'Control passphrase', autocomplete: 'off', spellcheck: false }), go = make('button', { type: 'button', textContent: 'Show the buttons' }); field.ariaLabel = 'Control passphrase from VerseSquawk';
    go.onclick = () => { const passphrase = field.value; field.value = ''; go.focus(); act('unlock', { passphrase }); go.blur(); }; field.onkeydown = (k) => { if (k.key === 'Enter') go.click(); };
    e.append(field, go);
  } else {
    if (Object.values(desk.state?.nets ?? {}).filter((n) => ['on_air', 'paused', 'waiting', 'link_lost'].includes(n.state)).length > 1) { const b = make('button', { type: 'button', className: 'cut', textContent: 'Cut all' }); b.onclick = () => act('cut'); e.append(b); }
    const forget = make('button', { type: 'button', textContent: 'Remove buttons', title: 'Forgets the passphrase on this board' }); forget.onclick = () => act('forget'); e.append(forget);
  }
  e.append(say); return e;
}
const desked = {
  control(m) {
    const was = desk.on; Object.assign(desk, { on: m.on, locked: !!m.locked, old: !!m.old, state: m.state ?? null }); if (!m.on && desk.hold) { clearTimeout(desk.hold.timer); desk.hold = null; }
    if (was !== m.on) draw(); else if (s.view === 'all') around_all();
  },
  hold(m) {
    const { hold } = desk; if (m.text) { if (hold) release(hold.b); return desked.said(m); }
    if (!hold) return act('finish'); // the player has let go before VerseSquawk answered
    hold.b.firstChild.animate([{ width: '0%' }, { width: '100%' }], { duration: m.ready_ms, fill: 'forwards' }); hold.timer = setTimeout(() => release(hold.b), m.ready_ms + 60);
  },
  said(m) { desk.text = m.text; clearTimeout(desk.quiet); desk.quiet = setTimeout(() => { desk.text = ''; if (s.view === 'all') around_all(); }, 9000); if (s.view === 'all') around_all(); }
};

// ---- where a value is in the API

let pointed = null;
function tip(e) {
  pointed = e; const box = $('tip'); box.hidden = !e; if (!e) return;
  const [f, value, label = f.label] = e.tip(), way = (call, path, note) => make('p', {}, make('em', { textContent: `GET /v1/${call}` }), make('code', { textContent: path }), ...(note ? [make('span', { textContent: note })] : []));
  box.replaceChildren(make('b', { textContent: label }), make('span', { textContent: value === '' ? 'Not sent' : value + (f.level && value !== '' ? ' %' : '') }),
    way(f.call ?? 'contacts', f.top ? f.path : f.path.split(', ').map((p) => `contacts[].${p}`).join('\n')), ...(f.frame ? [way('telemetry', f.frame.split(', ').map((p) => `<id>.${p.includes('.') ? p : `transponder.${p}`}`).join('\n'), f.part ? 'From 0 to 1 there, not in percent' : '')] : []));
  const at = e.getBoundingClientRect(), own = box.getBoundingClientRect(), below = at.bottom + 6 + own.height < innerHeight - 4;
  box.style.left = Math.max(6, Math.min(at.left, innerWidth - own.width - 6)) + 'px'; box.style.top = Math.max(4, below ? at.bottom + 6 : at.top - own.height - 6) + 'px';
}
onpointerover = onpointermove = (e) => { // a move also brings it back after scrolling
  let at = e.target; while (at && !at.tip) at = at.parentElement;
  if (at !== pointed) tip(at ?? null);
};
document.documentElement.onpointerleave = () => tip(null);
