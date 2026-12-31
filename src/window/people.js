'use strict';
// Advanced: everybody with all that they say, and behind a friend what this friend alone gets. Less counts at once.
// More waits for a click while the uplink is on, and until then it is only drawn here. The program checks that, so a
// mistake on this page cannot give anything away.
const adv = { open: '', group: '', groups: [], items: [], rows: {}, mine: [], theirs: new Map(), wanted: new Map(), told: false, known: new Map(), secs: null };
function values(groups, rows) { adv.groups = groups; adv.rows = rows; for (const g of groups) for (const [at, label, path] of g.values) adv.items[at] = { label, path }; }
// What all friends get, by the places in the list of values.
function standard() {
  const c = cols.iff.given ?? cols.iff.want, all = []; for (const key of ['handle', 'place', 'ship', 'condition', 'flight', 'money']) if (c[key]) all.push(...adv.rows[key]);
  if (c.ship && c.condition) all.push(...adv.rows.both); return new Set(all);
}
const custom = (name) => !!s.gives.get(name), given = (name) => s.gives.get(name) ?? standard();
const wanted = (name) => adv.wanted.has(name) ? adv.wanted.get(name) ?? standard() : given(name);
const waits = (name) => { const now = given(name); return [...wanted(name)].filter((at) => !now.has(at)); };

// What one friend gets is the same on all servers, so it counts as soon as one of them runs.
const giving = () => places().some((one) => runs(one.cols.iff));
// `to` is the whole choice, or null for the same as all friends.
function want(name, to) {
  Sound.play('relay', .45); if (to) adv.rows.handle.forEach((at) => to.add(at)); // that always goes along
  if (!giving()) { adv.wanted.delete(name); return pass(name, to, true); } // the player agrees to it with the next start
  const now = given(name), then = to ?? standard(), left = [...now].filter((at) => then.has(at));
  if (left.length < then.size) { adv.wanted.set(name, to); if (left.length < now.size) pass(name, new Set(left)); }
  else { adv.wanted.delete(name); if (left.length < now.size || !to === custom(name)) pass(name, to); }
  render();
}
// Controls that wait for their own hold only go with that.
function pass(name, set, agreed = false, held = false) {
  s.gives.set(name, set); // the program says it again
  tell('give', { name, values: set && [...set], lets: hands.on ? held ? mayThen(name) : may(name) : null, agreed }); render();
}
function part(name, g, which) { const to = new Set(wanted(name)); for (const [at] of g.values) if (which) to.add(at); else to.delete(at); want(name, to); }

// ---- what a value says

const RATIO = /\.(state\.health|shields\.(level|faces)|(spool|calibration)_ratio|boost\.(output|reserves))$|^force_feedback\.(gunfire|stick_shaker)$/; // from 0 to 1 in the game
function nice(text, at) {
  if (!text) return ''; const { path } = adv.items[at];
  if (RATIO.test(path) && /^[\d., ]+$/.test(text)) return text.split(', ').map((one) => Math.round(one * 100) + ' %').join(', ');
  if (path.endsWith('uec_balance') && /^\d+$/.test(text)) return text.replace(/\B(?=(\d{3})+$)/g, ' ');
  if (path.endsWith('body_temperature')) return text;
  const pair = /^(-?[\d.]+) \/ ([\d.]+)$/.exec(text), share = pair && +pair[2] > 0 ? Math.round(pair[1] / pair[2] * 100) + ' %' : '';
  return share ? +pair[2] === 100 ? share : `${share} (${text})` : start(text);
}
function facts(m, net) {
  const c = m.condition ?? {}, k = c.craft ?? {}, some = (name, v, unit = '') => v === undefined || v === null || v === '' ? [] : [[name, v + unit]], sides = ['front', 'back', 'left', 'right'];
  return [...some('Name in the game', m.handle ?? (net === 'stations' ? 'Never sent' : 'Not sent')), ...some('Callsign', m.callsign !== m.name ? m.callsign : ''), ...some('Squad', m.group && wing() ? teamName(inTeam(m)) : ''), ...some('Status they set', intentText(plain(m.intent))), ...some('Shard', { same: 'Same as yours', different: 'Different from yours' }[m.shard]), ...some('Distance', distance(m)), ...some('Health', c.hp), ...some('Seat', c.role && c.role !== 'unknown' ? start(c.role) : ''), ...some('Hull', k.hull),
    ...(k.shields?.length ? [['Shields', k.shields.length > 1 ? k.shields.map((n, i) => `${sides[i]} ${n}`).join(', ') : k.shields[0]]] : []), ...some('Hydrogen', k.hydrogen, ' %'), ...some('Quantum fuel', k.quantum, ' %'), ...some('Mode', k.mode), ...some('Decoys', k.decoys), ...some('Noise', k.noise),
    ...(k.warnings?.length ? [['Warning lights', k.warnings.join(', ')]] : []), ...some('Jumps to', k.destination && k.destination + (k.eta_s ? `, in ${span(k.eta_s)}` : '')), ...some('Heard', m.absent ? '' : age(m) < 3 ? 'Just now' : `${ago(age(m))} ago`)];
}

// ---- the page

const button = (textContent, onclick, set = {}) => make('button', { type: 'button', className: 'key', textContent, onclick, ...set });
const heading = (text, ...right) => make('div', { className: 'bar' }, make('h2', { className: 'cap', textContent: text }), ...right);
function people() {
  if (!adv.secs) { adv.secs = Object.fromEntries(NETS.map((net) => { const count = make('span'), key = button('', () => { tell('unmute'); Sound.play('relay', .4); }, { hidden: true }), list = make('div'), note = make('p'), top = heading(WHO[net], count, key), e = make('section', {}, top, list, note); top.prepend(icon(GROUP[net])); e.dataset.net = net; return [net, { e, count, key, list, note }]; })); $('people').replaceChildren(...NETS.map((net) => adv.secs[net].e)); }
  const seen = new Set(), shown = on() || s.demo;
  for (const net of NETS) {
    const sec = adv.secs[net], here = shown ? inColumn(net) : [], quiet = net === 'iff' ? 0 : s.nets[net]?.silent ?? 0, muted = net === 'stations' ? s.nets[net]?.muted ?? 0 : 0;
    const all = net === 'iff' && !s.demo ? s.friends.map((name) => here.find((m) => m.friend_name === name) ?? { id: name, name, friend_name: name, friend: true, absent: true, nets: [], age_s: 0 }).sort((a, b) => !!a.absent - !!b.absent || !!trouble(b) - !!trouble(a)) : here;
    write(sec.count, [shown && `${here.filter((m) => !m.lost).length + quiet + muted} here`, here.some((m) => m.lost) && `${here.filter((m) => m.lost).length} disconnected`, quiet && `${quiet} silent`, muted && `${muted} muted`].filter(Boolean).join(', ')); sec.key.hidden = !muted; write(sec.key, 'Show muted');
    write(sec.note, all.length ? '' : net === 'iff' ? 'No friends yet. Click a name in the squad or among strangers.' : shown ? 'Nobody here.' : 'Nobody while the uplink is off.');
    all.forEach((m, i) => { const id = `${net} ${net === 'iff' ? m.friend_name ?? m.id : m.id}`; seen.add(id); const r = adv.known.get(id) ?? person(id, net); r.m = m; if (sec.list.children[i] !== r.e) sec.list.insertBefore(r.e, sec.list.children[i] ?? null); drawPerson(r); });
  }
  for (const [id, r] of adv.known) if (!seen.has(id)) { r.e.remove(); adv.known.delete(id); }
  watching();
}
// The program sends all values only while somebody looks at a friend.
function watching() { const yes = s.screen === 'people' && adv.open.startsWith('iff ') && !s.demo; if (yes !== adv.told) { adv.told = yes; tell('drawers', { on: yes }); } }
function person(id, net) {
  const r = { id, net, e: make('div', { className: 'body' }), name: make('b'), says: make('div'), bars: make('div', { className: 'bars' }), facts: make('div', { className: 'facts' }), key: '' };
  r.flip = button('More', () => { adv.open = adv.open === id ? '' : id; adv.group = ''; Sound.play('relay', .5); render(); }); r.more = make('div', { className: 'more' }, r.facts); r.e.append(make('div', { className: 'top' }, r.name, r.says, r.bars, r.flip), r.more); adv.known.set(id, r); return r;
}
function drawPerson(r) {
  const { m, net } = r, open = adv.open === r.id, why = trouble(m), far = elsewhere(m), slow = delayed(m), k = m.condition?.craft, c = m.condition, what = [m.ship, doing(m)].filter(Boolean).join(', ');
  r.e.className = 'body' + (open ? ' open' : '') + (why ? ' alert' : '') + (m.lost || m.absent ? ' lost' : '') + (far ? ' far' : ''); write(r.name, m.name); write(r.flip, open ? 'Less' : 'More'); r.flip.ariaExpanded = open; r.flip.ariaLabel = `${r.flip.textContent} about ${m.name}`; r.more.hidden = !open;
  const lines = m.absent ? [on() ? 'Not here now' : ''] : [net === 'tacnet' && wing() && `${teamName(inTeam(m))}${inTeam(m) === myTeam() ? ', your squad' : ''}`, m.lost && `No signal for ${ago(age(m))}`, intentText(plain(m.intent)), start([what, [near(m.place), distance(m)].filter(Boolean).join(', ')].filter(Boolean).join('. ')) || (m.lost ? '' : 'Sends only the callsign'), m.note].filter(Boolean), bars = m.lost || !c || brief(m) ? [] : [k?.hull !== undefined && ['Hull', k.hull], k?.shields?.length && ['Shields', mean(k.shields)], c.hp !== undefined && k?.hull === undefined && ['Health', c.hp]].filter(Boolean);
  const key = JSON.stringify([why, far, slow, lines, bars, net === 'iff' && riskText(m.friend_name)]); if (key !== r.key) { r.key = key; r.says.replaceChildren(...(why ? [make('strong', { textContent: why })] : []), ...(slow ? [make('p', { className: 'shard', textContent: slow, title: DELAYED })] : []), ...(far ? [make('p', { className: 'shard', textContent: far })] : []), ...lines.map((textContent) => make('p', { textContent })), ...(net === 'iff' && riskText(m.friend_name) ? [make('p', { textContent: riskText(m.friend_name), className: 'bad' })] : [])); r.bars.replaceChildren(...bars.map(([label, n]) => make('span', {}, label, meter(n), make('b', { textContent: n })))); }
  if (!open) return;
  const all = facts(m, net), text = JSON.stringify(all); if (text !== r.said) { r.said = text; r.facts.replaceChildren(...(m.absent ? [] : all).map(([name, v]) => make('div', {}, make('small', { textContent: name }), make('b', { textContent: v })))); }
  if (!r.keys) { r.keys = make('div', { className: 'row' }); r.more.append(r.keys); acts(r); }
  if (net === 'tacnet') { r.out.hidden = !s.nets.tacnet?.lead; r.ask.hidden = !(s.possible && !m.friend && !m.lost && cols.tacnet.state === 'live'); r.ask.disabled = !!s.ally || !!unnamed(m); r.ask.title = unnamed(m) || ''; }
  if (net === 'iff' && !s.demo) drawFriend(r);
}
function acts(r) {
  if (s.demo) return;
  if (r.net === 'stations') r.keys.append(button('Form a squad', () => openDuo(r.m.id, r.m.name)), ...(s.possible ? [button('Ask to be friends', () => openDuo(r.m.id, r.m.name, true))] : []), button('Mute', () => { tell('mute', { id: r.m.id }); adv.open = ''; Sound.play('relay', .4); }, { title: 'Hides them from you. They are not notified' }), make('p', { textContent: 'They are not notified, and still see your callsign.' }));
  if (r.net === 'tacnet') { r.out = button('Remove from squad'); twice(r.out, 'Really remove?', () => tell('remove', { id: r.m.id })); r.ask = button('Ask to be friends', () => { Sound.play('relay', .6); tell('ally', { net: 'tacnet', id: r.m.id }); }); r.keys.append(r.ask, r.out); }
  if (r.net === 'iff') {
    const name = r.m.friend_name, out = button('Remove friend'); twice(out, 'Really remove?', () => { adv.open = ''; tell('unfriend', { name }); }); r.keys.append(make('div', { className: 'grow' }), out);
    r.gift = make('div'); r.give = make('div'); r.risk = make('div'); r.press = make('div'); r.keys.before(r.gift, r.press, r.give, r.risk);
  }
}

// ---- a friend, opened

function drawFriend(r) {
  const name = r.m.friend_name, gift = adv.theirs.get(name), back = gift ? gift.set.map((at) => [adv.items[at].label, nice(gift.values[at], at)]).filter(([, v]) => v) : [];
  const text = JSON.stringify(back); if (text !== r.gifted) { r.gifted = text; r.gift.replaceChildren(...(back.length ? [heading(`What ${name} gives you`, make('span', { textContent: `${gift.set.length} values` })), make('div', { className: 'given' }, ...back.map(([label, v]) => make('span', {}, make('small', { textContent: label }), make('b', { textContent: v }))))] : [])); }
  const now = given(name), then = wanted(name), more = waits(name), up = giving(), key = JSON.stringify([[...now], [...then], adv.group, up, adv.wanted.has(name), custom(name), moreRights(name)]); if (key === r.giving) { drawHands(r, name); return; } r.giving = key;
  const same = !custom(name) && !adv.wanted.get(name), focus = document.activeElement?.dataset?.id, pick = (label, yes, act, id) => { const b = button(label, act, { ariaPressed: yes }); b.dataset.id = id; return b; };
  const groups = adv.groups.flatMap((g) => {
    const n = g.values.filter(([at]) => then.has(at)).length, state = n === g.values.length ? 'All' : !n ? 'None' : 'Some', open = adv.group === g.key, toggle = () => { adv.group = open ? '' : g.key; Sound.play('relay', .4); render(); };
    const row = make('div', { className: 'group' }, make('div', {}, make('b', { textContent: g.name }), make('p', { textContent: state === 'All' ? `All ${g.values.length} values` : state === 'None' ? 'Nothing' : `${n} of ${g.values.length} values` })), pick(open ? 'Close' : 'Pick', false, toggle, g.key + '-pick'),
      pick('All', state === 'All', () => part(name, g, true), g.key + '-all'), pick('Some', state === 'Some', () => { if (!open) toggle(); }, g.key + '-some'), pick('None', state === 'None', () => part(name, g, false), g.key + '-none'));
    return !open ? [row] : [row, make('div', { className: 'values' }, ...g.values.map(([at, label]) => {
      const yes = then.has(at), wait = yes && !now.has(at), b = pick(label, yes, () => { const to = new Set(wanted(name)); if (!to.delete(at)) to.add(at); want(name, to); }, 'v' + at); b.title = adv.items[at].path === 'Game.log' ? `${label}: ${nice(adv.mine[at], at) || 'not read now'}. It comes from the game's log, which is searched for it only while a friend gets it. Some changes are missing there` : `${label}. Right now: ${nice(adv.mine[at], at) || 'nothing'}`; if (adv.rows.handle.includes(at)) { b.disabled = true; b.title = `${label} always goes along`; }
      if (wait) b.classList.add('wait'); return b;
    }))];
  });
  const news = [...moreText(moreRights(name)), ...more.sort((a, b) => b - a).map((at) => adv.items[at].label)], wait = [];
  if (news.length) {
    const rights = moreRights(name).length > 0, give = make('button', { type: 'button', className: rights ? 'key hold' : 'key wait' }, make('span', { textContent: rights ? 'Hold to allow' : 'Give it' })), all = () => { pass(name, adv.wanted.has(name) ? adv.wanted.get(name) : s.gives.get(name) ?? null, true, true); adv.wanted.delete(name); hands.wanted.delete(name); Sound.play('relay', 1); render(); };
    if (rights) slow(give, () => give.isConnected ? 'yes' : '', all); else give.onclick = all;
    wait.push(make('div', { className: 'waits' }, make('p', { textContent: `Not given yet: ${news.slice(0, 8).join(', ')}${news.length > 8 ? ` and ${news.length - 8} more` : ''}.`, title: news.join(', ') }), give, button('Undo', () => { adv.wanted.delete(name); hands.wanted.delete(name); Sound.play('release', .5); render(); })));
  }
  r.give.replaceChildren(heading(`What ${name} gets from you`), ...wait, make('div', { className: 'row' }, pick('Same as all friends', same, () => want(name, null), 'same'), pick('Custom', !same, () => { if (same) want(name, new Set(given(name))); }, 'own'), make('p', { className: 'grow', textContent: same ? `${then.size} values, set in the table` : `${then.size} values. All friends get ${standard().size}` })), make('div', {}, ...groups));
  if (focus) r.give.querySelector(`[data-id="${focus}"]`)?.focus({ preventScroll: true }); drawHands(r, name);
}
hear.readings = (m) => { adv.mine = m.mine; adv.theirs = new Map(m.theirs); };
