'use strict';
// The monitor. Its bay beside the console repeats the instruments of the ship as one audience gets them, and
// the wall has all of them, with where each one goes. Green always means: somebody can see it now.
const WHO = { tacnet: { name: 'Squad', them: 'your squad' }, iff: { name: 'Friends', them: 'your friends' }, stations: { name: 'Strangers', them: 'everybody on your shard who listens' } };
const BAY = 440, BEAT = 15, WORTH = 'such as money, CrimeStat and contracts';
const repeater = { view: 'tacnet', every: false };
const walled = () => s.full && s.size !== 'dock' && s.screen === 'console';
// Beside the pages where it says something: not before a server is chosen, and not beside what needs the room.
const bayed = () => s.monitor && !s.full && s.size !== 'dock' && (s.screen === 'console' || s.screen === 'passphrase' || s.screen === 'settings' && s.from === 'console');
const put = (e, text) => { if (e.textContent !== text) e.textContent = text; };
const named = (list) => list.length < 2 ? list.join('') : `${list.slice(0, -1).join(', ')} and ${list.at(-1)}`;

// ---- parts

function gauge(label) {
  const value = make('b'), bar = make('i'), e = make('div', { className: 'gauge' }, make('div', { className: 'top' }, make('span', { textContent: label }), value), bar);
  return (v, none = '--') => { put(value, v === undefined ? none : String(v)); e.classList.toggle('nil', v === undefined); e.classList.toggle('low', v <= 25); bar.style.setProperty('--w', (v ?? 0) + '%'); return e; };
}
const HULL = 'M0 -40L9 -18L11 2L37 20V31L13 25L11 35H-11L-13 25L-37 31V20L-11 2L-9 -18Z', PERSON = 'M-7 -29A7 7 0 1 1 7 -29A7 7 0 1 1 -7 -29ZM-13 -18H13L16 8H9L8 36H-8L-9 8H-16Z';
// The four sides of the shields, as you sit in the ship. If a ship has another number of them, they stand in their order.
const SIDES = { 4: [-90, 90, 180, 0], 2: [-90, 90], 1: [-90] };
function ring() {
  const parts = drawn('g', {}), shape = drawn('path', { d: HULL }), svg = drawn('svg', { viewBox: '-86 -86 172 172', role: 'img' }, parts, shape); let key = '', bits = [];
  svg.classList.add('ring-of');
  return { svg, set(faces = [], foot = false, there = true) {
    const n = faces.length || 4, every = Math.max(3, Math.floor(36 / n));
    if (key !== `${n}`) {
      key = `${n}`; const wide = 360 / n - (n > 1 ? 16 : 0);
      bits = Array.from({ length: n }, (_, side) => Array.from({ length: every }, (_, i) => {
        const mid = SIDES[n]?.[side] ?? -90 + side * 360 / n, step = wide / every, a = (mid - wide / 2 + i * step + .9) * Math.PI / 180, b = (mid - wide / 2 + (i + 1) * step - .9) * Math.PI / 180, p = (t, r) => `${(Math.cos(t) * r).toFixed(1)} ${(Math.sin(t) * r).toFixed(1)}`;
        return drawn('path', { d: `M${p(a, 74)}L${p(a, 83)}L${p(b, 83)}L${p(b, 74)}Z` });
      }));
      parts.replaceChildren(...bits.flat());
    }
    bits.forEach((side, at) => side.forEach((bit, i) => { bit.setAttribute('class', faces[at] > 0 && i < Math.max(1, Math.round(faces[at] / 100 * every)) ? faces[at] <= 25 ? 'low' : 'on' : ''); }));
    parts.style.display = foot ? 'none' : ''; shape.setAttribute('d', foot ? PERSON : HULL); shape.setAttribute('class', there ? 'there' : '');
    svg.setAttribute('aria-label', foot ? 'On foot' : !faces.length ? 'No shields here' : `Shields: ${n === 4 ? `front ${faces[0]}, back ${faces[1]}, left ${faces[2]}, right ${faces[3]}` : faces.join(', ')}`);
  } };
}

// ---- the bay: what one audience gets

for (const id of ['tacnet', 'iff', 'stations']) {
  const b = make('button', { type: 'button', textContent: WHO[id].name }); b.dataset.net = id;
  b.onclick = () => { repeater.view = id; Sound.play('relay', .4); show(); }; $('views').append(b);
}
const cells = ['callsign', 'ship', 'place', 'status', 'role', 'handle'].map((key) => { const label = make('span'), value = make('b'); $('badge').append(make('div', {}, label, value)); return { key, label, value }; });
const dials = Object.fromEntries([['hp', 'Health'], ['hull', 'Hull'], ['shields', 'Shields'], ['hydrogen', 'Hydrogen'], ['quantum', 'Quantum']].map(([key, label]) => [key, gauge(label)]));
const round = ring(), counter = make('b');
$('dials').append(make('div', {}, ...['hp', 'hull', 'shields'].map((key) => dials[key]())), round.svg, make('div', {}, dials.hydrogen(), dials.quantum(), make('div', { className: 'gauge' }, make('span', { textContent: 'Counter' }), counter)));
$('bay-off').onclick = () => monitor(false);
$('bay-on').onclick = () => monitor(true);
$('full').onclick = () => wall(true);
$('simple').onclick = () => wall(false);
$('bay').querySelector('.head').onpointerdown = (e) => { if (e.button === 0 && !e.target.closest('button')) tell('drag'); };
function monitor(on) { if (arming()) return; s.monitor = on; tell('monitor', { on }); Sound.play('relay', .5); fit(); show(); (on ? $('bay-off') : $('bay-on')).focus({ focusVisible: false }); }
function wall(on) { if (arming()) return; s.full = on; repeater.every = false; Sound.play('relay', .5); fit(); show(); }

const live = (id) => modules[id].phase === 'live' && !!modules[id].sent;
// The words of the last message, or of the one that would go out now. On IFF, all of it is sealed for friends.
function saying(id) { const m = live(id) ? modules[id].sent : s.now?.nets?.[id]; return id === 'iff' ? m?.friends ?? {} : { ...m?.all, handle: m?.all?.handle ?? m?.friends?.handle }; }
const chosen = () => s.friends.filter(custom);
// How many of the values in the list a net gives away, by what the player chose for it.
const gives = (id) => drawers.items.filter((item) => item.keys.some((key) => shares(id, key)));
function witnesses(id) {
  const { them } = WHO[id], here = s.members.filter((m) => m.nets.includes(id) && !m.lost).map((m) => id === 'iff' && m.friend_name || m.name), some = here.length > 5 ? [...here.slice(0, 5), `${here.length - 5} more`] : here, quiet = { tacnet: s.silent, stations: s.tuned + s.muted }[id] ?? 0, m = modules[id];
  if (id === 'iff' && !s.friends.length) return 'You have no friends here yet, so nobody could get anything.';
  if (!live(id)) return m.pause ? 'The game is gone, nobody gets anything.' : m.phase === 'lost' ? 'The link is lost, nobody gets anything.' : `Nobody gets anything. On air, ${them} would get this:`;
  const friend = id === 'tacnet' && !modules[id].sent.all?.handle ? s.members.filter((m) => m.friend && !m.lost && m.nets.includes(id)).map((m) => m.name) : [];
  if (!here.length && !quiet) return id === 'tacnet' ? 'Nobody else is in the squad yet. It would get this:' : `On air. Nobody is heard yet, but ${them} can get this:`;
  return `${[...(some.length ? [`${named(some)} ${here.length > 1 ? 'get' : 'gets'} this now.`] : []), ...(quiet ? [`${quiet} silent ${quiet === 1 ? 'one gets' : 'ones get'} it too.`] : []), ...(friend.length ? [`${named(friend)} also ${friend.length > 1 ? 'get' : 'gets'} your handle.`] : [])].join(' ')}`;
}
function bay() {
  const id = repeater.view, m = modules[id], on = live(id), words = saying(id), c = words.condition ?? {}, craft = c.craft ?? {}, own = id === 'iff' ? chosen() : [], none = (key) => shares(id, key) ? '--' : 'Not sent';
  $('bay').dataset.on = on ? 'yes' : 'no';
  for (const b of $('views').children) { const other = modules[b.dataset.net]; b.ariaPressed = b.dataset.net === id; b.dataset.state = live(b.dataset.net) ? 'live' : ['live', 'lost'].includes(other.phase) || other.down ? 'lost' : other.up ? 'up' : 'off'; }
  put($('seen'), witnesses(id));
  const sealed = id === 'tacnet' && words.handle !== undefined && !shares(id, 'handle').includes('open');
  const said = { ...words, status: word([words.status, craft.mode].filter(Boolean).join(', ')), role: word(c.role), place: words.place && nearest(words.place) };
  for (const { key, label, value } of cells) {
    const top = { status: 'status', role: 'condition' }[key] ?? key, text = key === 'handle' && sealed && !s.friends.length ? '' : said[key];
    put(label, key === 'handle' && sealed ? 'Handle, for friends' : { callsign: 'Callsign', ship: 'Ship', place: 'Location', status: 'Status', role: 'Role', handle: 'Handle' }[key]);
    put(value, text || (key === 'handle' && sealed ? 'You have none' : shares(id, top) ? 'Nothing now' : 'Not sent')); value.title = key === 'place' && words.place || value.textContent; value.className = text ? '' : 'nil';
  }
  const also = [c.alert && `Alert: ${c.alert}`, craft.warnings?.length && `Warning: ${craft.warnings.join(', ')}`, craft.destination && `Travels to ${craft.destination}${craft.eta_s === undefined ? '' : `, there in ${craft.eta_s} s`}`].filter(Boolean).join('. ');
  $('also').hidden = !also; put($('also'), also); $('also').className = c.alert || craft.warnings?.length ? 'hot' : '';
  const faces = craft.shields ?? [], some = faces.length ? Math.round(faces.reduce((a, b) => a + b) / faces.length) : undefined;
  for (const [key, v] of [['hp', c.hp], ['hull', craft.hull], ['shields', some], ['hydrogen', craft.hydrogen], ['quantum', craft.quantum]]) dials[key](v, none('condition'));
  round.set(faces, !!words.condition && !words.condition.craft, !!(words.condition || words.ship));
  const left = [craft.decoys !== undefined && `${craft.decoys}\u00a0decoys`, craft.noise !== undefined && `${craft.noise}\u00a0noise`].filter(Boolean).join(', '); put(counter, left || none('condition')); counter.className = left ? '' : 'nil';
  // Friends for whom the player chose value by value get those instead of the standard above.
  const key = JSON.stringify([own.map((name) => [name, s.gives.get(name).size]), s.friends.length]);
  if (key !== repeater.own) {
    repeater.own = key; $('own').hidden = !own.length;
    $('own').replaceChildren(make('p', { textContent: own.length === s.friends.length ? 'You chose for each friend what they get instead:' : 'You chose for these friends what they get instead:' }), ...own.map((name) => make('button', { type: 'button', className: 'small', textContent: `${name}: ${s.gives.get(name).size} of ${drawers.items.length}`, title: `What ${name} may see`, onclick: () => drawersAt(name) })));
  }
  const all = drawers.items.length, out = gives(id).length, nets = Object.keys(modules).filter(live);
  put($('rest-many'), !on ? 'Nothing goes out here' : nets.length > 1 || own.length ? `${all - out} values are not for ${id !== 'iff' ? WHO[id].them : own.length ? 'the others' : 'your friends'}` : `${all - out} values stay on this PC`);
  put($('rest-more'), on ? `, ${WORTH}` : id === 'iff' && !s.friends.length ? '' : `. On air, ${out} of ${all} values would, not ${WORTH.slice(8).replace(' and ', ' or ')}`);
  beats();
}
// When the last message went out, and when the next one comes at the latest.
function beats() {
  const m = modules[repeater.view], on = live(repeater.view), gone = on ? (performance.now() - m.beatAt) / 1000 : 0, next = Math.max(0, Math.ceil(BEAT - gone));
  put($('sent-at'), on ? `Sent ${clock(m.sent.time)}, No. ${m.sent.number}` : m.pause ? 'Paused' : 'Nothing sent'); put($('sent-next'), on ? next ? `Next in ${next} s` : 'Next one now' : '');
  $('sent-bar').style.setProperty('--w', (on ? Math.min(BEAT, Math.floor(gone)) / BEAT * 100 : 0) + '%');
}
setInterval(() => { if (body.dataset.bay === 'yes' && live(repeater.view)) beats(); if (walled()) deck(); }, 1000);

// ---- the wall: all instruments, each with who gets it. A dark one stays here.

const G = 'vehicle.state.', F = G + 'flight.instruments.', A = 'actor.', D = 'game.debug.';
const number = (v) => v === '' ? '' : parseFloat(v), rounded = (unit = '', digits = 0) => (v) => Number.isFinite(number(v)) ? number(v).toLocaleString('en-US', { maximumFractionDigits: digits }) + unit : v;
// "0.94" of 1, or "64 / 100", in percent.
const share = (v) => { const [a, of = 1] = v.split(' / ').map(Number); return v === '' || !Number.isFinite(a / of) ? undefined : Math.round(a / of * 100); }, percent = (v) => share(v) ?? v;
const word = (v) => v && v[0].toUpperCase() + v.slice(1), nearest = (v) => v.split(' > ').at(-1);
const PANELS = [
  { id: 'ship', name: 'Ship', rows: [['Hull', G + 'health'], ['Shields', G + 'shields.level'], ['Hydrogen', F + 'hydrogen_fuel'], ['Quantum', F + 'quantum_fuel'], ['', G + 'shields.faces']] },
  { id: 'who', name: 'Who and where', rows: [['Callsign', '@callsign'], ['Ship', G + 'name'], ['Status', '@status', word], ['Location', A + 'state.location.hierarchy', nearest], ['Handle', A + 'state.player_name']] },
  { id: 'lights', name: 'Warning lights', rows: ['pwr', 'wpn', 'thr', 'shld', 'cool', 'qdrv', 'radr', 'hit', 'misl', 'prox'].map((name) => [name, G + 'annunciators.' + name]) },
  { id: 'crew', name: 'Crew and mode', rows: [['Role', A + 'state.crew_role', word], ['Health', A + 'vitals.health', percent], ['Master mode', G + 'master_mode.mode', (v) => v.toUpperCase()], ['Landed', G + 'flight.state.is_landed', word]] },
  { id: 'jump', name: 'Quantum travel', rows: [['State', G + 'quantum_travel.state', word], ['Destination', G + 'quantum_travel.destination'], ['Arrival', G + 'quantum_travel.eta_seconds', rounded(' s')]] },
  { id: 'counters', name: 'Counters', rows: [['Decoys', '@decoy'], ['Noise', '@noise']] },
  { id: 'covered', name: 'Covered', note: 'Hidden here for streams', rows: [['Money', A + 'state.uec_balance'], ['CrimeStat', A + 'state.crime_stat'], ['Contract', A + 'state.tracked_contract.details.title']] },
  { id: 'flight', name: 'Flight', find: 'vehicle.state.flight', more: 'And more: gear, boost, settings', rows: [['Speed', F + 'speed', rounded(' m/s')], ['Heading', F + 'heading', rounded('°')], ['Altitude', F + 'altitude', rounded(' m')], ['G force', F + 'g_meter', rounded('', 1)], ['Vertical speed', F + 'vertical_speed_indicator', rounded(' m/s')], ['Boost left', F + 'boost.reserves', percent]] },
  { id: 'body', name: 'Vitals', find: 'actor.', more: 'And more, such as gravity', rows: [['Oxygen', A + 'vitals.oxygen', percent], ['Hunger', A + 'vitals.hunger', percent], ['Thirst', A + 'vitals.thirst', percent], ['Heart rate', A + 'vitals.heart_rate', rounded()], ['Body temperature', A + 'vitals.body_temperature', rounded(' °C', 1)], ['Pressure', A + 'vitals.pressure', rounded('', 2)]] },
  { id: 'guns', name: 'Weapons', find: 'weapons.', more: 'And more settings', rows: [['Preset', 'weapons.preset_index'], ['Gimbals locked', 'weapons.settings.gimbals_locked', word], ['Staggered fire', 'weapons.settings.staggered_fire', word], ['Lag pips', 'weapons.settings.use_lag_pips', word], ['Precision lines', 'weapons.settings.precision_lines', word], ['Guns ready', '@guns']] },
  { id: 'pc', name: 'Game', find: 'game.', more: 'And more, such as memory', rows: [['Frame rate', D + 'fps', rounded()], ['Ping', D + 'network.ping_ms', rounded(' ms')], ['Packet loss', D + 'network.packet_loss_percent', rounded(' %', 1)], ['Server rate', D + 'server.fps', rounded()], ['Mode', 'game.game_mode'], ['Shard', D + 'shard_id', () => 'Read, not sent']] }
];
const bars = Object.fromEntries(PANELS[0].rows.slice(0, 4).map(([label]) => [label, gauge(label)])), wheel = ring();
for (const p of PANELS) {
  p.chips = make('span', { className: 'to' }); const inside = make('div', { className: 'inside' });
  p.lines = p.rows.map(([label, path, how]) => {
    const e = { path, how, name: make('span', { textContent: label }), value: make('b') };
    if (p.id === 'lights') e.row = make('i', { textContent: label });
    else if (p.id === 'ship') e.row = label ? bars[label]() : wheel.svg;
    else e.row = make('div', {}, e.name, p.id === 'covered' ? make('u') : e.value);
    return e;
  });
  if (p.id === 'ship') inside.append(wheel.svg, make('div', {}, ...p.lines.slice(0, 4).map((e) => e.row))); else inside.append(...p.lines.map((e) => e.row));
  p.box = make('section', { className: `panel ${p.id}` }, make('div', { className: 'top' }, make('h3', { textContent: p.name }), p.chips), inside);
  if (p.id === 'lights') p.box.append(p.says = make('p'));
  if (p.note) p.box.append(make('p', { textContent: p.note }));
  if (p.more) p.box.append(make('button', { type: 'button', className: 'more', textContent: p.more, onclick: () => { everyValue(true); $('find').value = p.find; sift(); } }));
  $('panels').append(p.box);
}
function everyValue(on) { repeater.every = on; $('find').value = ''; Sound.play('relay', .4); show(); }
$('every').onclick = () => everyValue(!repeater.every);
// What some lines need that is no value of the game, or several of them.
function found(path) {
  const row = (at) => s.by?.get(at), value = (e) => e && !e.value.classList.contains('off') ? e.value.textContent : '';
  if (path === '@callsign') return { value: all.find((m) => m.callsign)?.callsign ?? '', chips: chips(['callsign']) };
  if (path === '@status') return { value: Object.keys(modules).map((id) => saying(id).status).find(Boolean) ?? '', chips: chips(['status']) };
  if (path === '@guns') { const guns = [...s.by ?? []].filter(([at]) => /^weapons\.weapons\[\d+\]\.ready_to_fire$/.test(at)).map(([, e]) => e); return { value: guns.length ? `${guns.filter((e) => value(e) === 'yes').length} of ${guns.length}` : '', chips: guns[0]?.to ?? [] }; }
  if (path[0] === '@') { const kind = [...s.by ?? []].find(([at, e]) => /^weapons\.countermeasures\[\d+\]\.type$/.test(at) && value(e) === path.slice(1)), e = kind && row(kind[0].replace('.type', '.amount')); return { value: value(e), chips: e?.to ?? [] }; }
  const e = row(path); return { value: value(e), chips: e?.to ?? [] };
}
// A net that is on air tells of a warning light also by saying nothing: then it is off.
const KINDS = ['now', 'now seal', '', ' seal'], standing = (c) => c.kind === '' && Object.keys(WHO).some((id) => WHO[id].name === c.text && live(id)) ? { ...c, kind: 'now' } : c;
function panels() {
  if (!walled()) return;
  $('wall').dataset.every = repeater.every ? 'yes' : 'no'; $('every').ariaPressed = repeater.every; put($('every'), repeater.every ? 'Instruments' : 'All values');
  for (const p of PANELS) {
    const to = new Map(), has = {};
    for (const e of p.lines) {
      const { value, chips: named } = found(e.path), goes = named.map(standing); has[e.path] = value;
      for (const c of goes) { const old = to.get(c.text); if (!old || KINDS.indexOf(c.kind) < KINDS.indexOf(old.kind)) to.set(c.text, c); }
      if (p.id === 'who') e.goes = goes;
      e.row.classList.toggle('out', goes.length > 0); e.row.title = goes.length ? `Goes to: ${goes.map((c) => c.text).join(', ')}` : 'Stays here';
      if (p.id !== 'ship' && p.id !== 'covered' && p.id !== 'lights') { put(e.value, value === '' ? '--' : String(e.how ? e.how(value) : value)); e.value.title = e.value.textContent; }
      if (p.id === 'lights') e.row.dataset.is = value === 'nominal' ? 'good' : !value || value === 'off' ? 'off' : 'bad';
    }
    const list = [...to.values()], now = list.some((c) => c.kind.startsWith('now')), key = JSON.stringify(list); p.box.dataset.to = now ? 'now' : list.length ? 'then' : 'no';
    if (key !== p.key) { p.key = key; p.chips.replaceChildren(...(list.length ? [...list.slice(0, 3).map((c) => make('span', { className: 'chip ' + c.kind, textContent: c.text, title: c.title })), ...(list.length > 3 ? [`+${list.length - 3}`] : [])] : ['Stays here'])); }
    if (p.id === 'ship') {
      for (const [label, path] of p.rows.slice(0, 4)) bars[label](share(has[path]));
      const faces = has[G + 'shields.faces'], foot = s.by?.get(G + 'name')?.value.classList.contains('off'); wheel.set(faces === '' ? [] : faces.split(', ').map(share).filter((v) => v !== undefined), foot && !!s.now?.game, !!s.now?.game);
    }
    // The handle goes to fewer than the rest of its panel, so it says so itself.
    if (p.id === 'who') { const e = p.lines.at(-1), friends = e.goes.length && e.goes.every((c) => c.kind.endsWith('seal') || c.text === WHO.iff.name), only = friends ? [{ ...e.goes.find((c) => c.kind.startsWith('now')) ?? e.goes[0], text: 'Friends only' }] : JSON.stringify(e.goes) !== JSON.stringify(list) ? e.goes : [], key = JSON.stringify(only); if (key !== e.key) { e.key = key; e.name.replaceChildren('Handle', ...only.map((c) => make('span', { className: 'chip ' + c.kind, textContent: c.text, title: c.title }))); } }
    if (p.says) { const bad = p.lines.filter((e) => e.row.dataset.is === 'bad').map((e) => e.row.textContent.toUpperCase()), any = p.lines.some((e) => e.row.dataset.is !== 'off'); put(p.says, !any ? 'No light is on.' : bad.length ? `On: ${bad.join(', ')}` : 'All nominal.'); p.says.className = bad.length ? 'hot' : ''; }
  }
  const nets = Object.keys(modules).filter(live), key = JSON.stringify([nets.map((id) => [id, witnesses(id)])]);
  if (key !== repeater.key) { repeater.key = key; $('goes').replaceChildren(...(nets.length ? nets.map((id) => make('span', {}, make('span', { className: 'chip now', textContent: WHO[id].name }), ' ' + witnesses(id).replace(/:$/, '.'))) : ['Nothing goes out now. A frame shows what would, and to whom.'])); }
  const out = new Set(nets.flatMap(gives).concat(live('iff') ? chosen().flatMap((name) => [...s.gives.get(name)].map((at) => drawers.items[at])) : []));
  put($('goes-many'), `${nets.length ? out.size : 'None'} of ${drawers.items.length} values ${out.size === 1 && nets.length ? 'goes' : 'go'} out. A dark instrument stays on this PC.`); deck();
}
function deck() {
  const m = modules[s.net], on = live(s.net), next = on ? Math.max(0, Math.ceil(BEAT - (performance.now() - m.beatAt) / 1000)) : 0;
  put($('deck-sent'), on ? `${NETS[s.net].short}: last message ${clock(m.sent.time)}, No. ${m.sent.number}` : `${NETS[s.net].short}: nothing is sent`);
  put($('deck-next'), on ? `Next in ${next} s, or when something changes` : $('foot').textContent);
}
