'use strict';
// The page with the whole wing: who needs help, where each squad is, who has come to the rally point, and who goes into
// which squad. It shows only what everybody in the wing sends anyway. The rally point is the same for all: who leads or an
// officer sets it, and the program sends which of the known places it is.
const Operation = (() => {
const op = { view: 'all', squad: null, hot: null, compact: null, rally: null, last: [], site: null, key: '', turn: '', pressed: false }, page = $('operation');
const el = (tag, cls, ...inside) => make(tag, { className: cls }, ...inside.filter((x) => x || x === 0 && inside.length === 1)), press = (cls, id, act, ...inside) => { const b = el('button', cls, ...inside); b.type = 'button'; b.dataset.id = id; b.onclick = act; return b; };

// ---- places: the same table as in src/places.rs, and the same way to find one in it

const SYSTEMS = { stanton: 'Stanton', pyro: 'Pyro', nyx: 'Nyx' }, NEAR = .001; // Gm
const PLANETS = ['Hurston', 'Crusader', 'ArcCorp', 'microTech', 'Pyro I', 'Monox', 'Bloom', 'Pyro IV', 'Pyro V', 'Terminus', 'Nyx I'], MOONS = ['Lyria', 'Wala', 'Cellin', 'Daymar', 'Yela', 'Aberdeen', 'Arial', 'Ita', 'Magda', 'Calliope', 'Clio', 'Euterpe', 'Adir', 'Fairo', 'Fuego', 'Ignis', 'Vatra', 'Vuur'];
const fold = (text) => text.toLowerCase().replace(/[^\p{L}\p{N}]/gu, ''), parts = (text) => text.toLowerCase().split(/[^\p{L}\p{N}]+/u).filter(Boolean); let all = [], bodies = [], known = new Map();
fetch('/places.csv').then((file) => file.text()).then((text) => {
  all = text.split('\n').filter((line) => line.trim() && !line.startsWith('#')).map((line) => { const [system, name, ...at] = line.split(','); return { system, name, at: at.map(Number), key: fold(name), words: parts(name) }; });
  known = new Map(all.map((p) => [p.system + p.key, p])); bodies = all.filter((p) => PLANETS.includes(p.name) || MOONS.includes(p.name)); render();
});
// The one of the squad. What it was before is offered again.
function rallied() {
  const now = s.nets.tacnet?.rally, p = now ? known.get(now.system + fold(now.name)) ?? null : null; if (op.site !== here_()) { op.site = here_(); op.last = []; op.rally = p; }
  if (op.rally && op.rally !== p) op.last = [op.rally, ...op.last.filter((one) => one !== op.rally && one !== p)].slice(0, 3); op.rally = p;
}
const between = (a, b) => a && b && a.system === b.system ? Math.hypot(...a.at.map((n, i) => n - b.at[i])) : null;
// "Stanton System > Stanton > Crusader > Yela" is Yela. Only the star is no place: whoever is there can be anywhere.
function found(place) {
  const [first, ...rest] = (place ?? '').split(' > '), system = Object.keys(SYSTEMS).find((one) => fold(first).includes(one)); if (!system) return null;
  for (const name of rest.reverse()) { const p = known.get(system + fold(name)); if (p) return p; } return null;
}
// Where a jump goes is only a name. It is in the system they are in.
const aimed = (name, place) => name ? found(`${(place ?? '').split(' > ')[0]} > ${name}`) : null;
const around = (p) => { const next = bodies.filter((b) => b !== p).map((b) => [b, between(p, b)]).filter(([b, gm]) => gm !== null && gm < (MOONS.includes(b.name) ? .0012 : .006)).sort((a, b) => a[1] - b[1])[0]; return [next?.[0].name, SYSTEMS[p.system]].filter(Boolean).join(', '); };
const far = (gm) => gm === null ? '' : gm < NEAR ? tr('Near') : gm < 1 ? `${Math.round(gm * 1000)} Mm` : `${num(gm, 1)} Gm`, spot = (place) => place?.split(' > ').at(-1) ?? '';

// ---- who is there, and how they are

// Of those who share no condition nobody can say that they are OK, so that is a state of its own.
function everybody() {
  const own = s.now?.mine ?? {}, me = { ...own, id: 'me', me: true, name: s.callsign, squad: myTeam(), group: true, shard: 'same', lead: !!s.nets.tacnet?.lead, assigns: !!s.nets.tacnet?.assigns, intent: s.intent };
  return [me, ...inColumn('tacnet')].map((m) => {
    const c = m.condition, k = c?.craft, here = m.me || m.shard === 'same', jumps = !m.lost && m.status === 'quantum travel', goes = jumps ? k?.destination ?? '' : '', gm = here && !jumps && !m.lost && op.rally ? between(found(m.place), op.rally) : null;
    const left = jumps && k?.eta_s ? Math.max(0, k.eta_s - (m.me ? 0 : Math.floor((performance.now() - s.toldAt) / 1000))) : 0;
    const bad = m.lost ? '' : trouble(m) || (WHY[c?.alert] ?? ''), weak = m.lost || bad ? '' : k?.hull < 50 ? tr`Hull ${k.hull} %` : c?.hp < 50 ? tr`Health ${c.hp} %` : k?.quantum < 15 ? tr`Quantum ${k.quantum} %` : '', bar = m.lost ? null : k?.hull !== undefined ? [tr('Hull'), k.hull] : c?.hp !== undefined ? [tr('Health'), c.hp] : null;
    return { ...m, team: m.me ? m.squad : inTeam(m), bad, weak, jumps, goes, left, gm, bar, away: elsewhere(m), down: bad === 'Down' || bad === 'Dead', at: gm !== null && gm < NEAR, comes: jumps && here && (!op.rally || (between(aimed(goes, m.place), op.rally) ?? 1) < NEAR),
      is: m.lost ? 'gone' : bad ? 'bad' : weak ? 'weak' : jumps ? 'goes' : bar ? 'fine' : 'none', fine: !m.lost && !bad && !weak && !!bar, seat: ['pilot', 'gunner', 'crew'].includes(c?.role) ? start(said(c.role)) : m.status ? start(doing(m)) : '' };
  });
}
// The player's own squad first, and in each the worst first.
function squads(all) {
  const order = { bad: 0, weak: 1, goes: 2, fine: 2, none: 2, gone: 3 };
  return teams(all.filter((m) => !m.me)).map(({ key, mine }) => { const list = all.filter((m) => m.team === key).sort((a, b) => !!b.me - !!a.me || order[a.is] - order[b.is] || a.name.localeCompare(b.name)), on = list.filter((m) => !m.lost); return { key, mine, all: list, on, fine: on.filter((m) => m.fine).length, goes: on.filter((m) => m.jumps), bad: on.filter((m) => m.bad || m.weak) }; });
}
// What is worst about somebody, else where they are.
const state = (m) => m.lost ? tr`No signal for ${ago(age(m))}` : m.bad ? tr(m.bad) : m.weak || (m.jumps ? [m.goes ? tr`To ${spot(m.goes)}` : start(doing(m)), m.left && span(m.left)].filter(Boolean).join(', ') : m.away || spot(m.place) || tr('Shares no place'));
const most = (g) => { const count = new Map(); for (const m of g.on) if (m.place && !m.jumps) count.set(spot(m.place), (count.get(spot(m.place)) ?? 0) + 1); return [...count].sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0])); };
const arrive = (g) => { const last = Math.max(0, ...g.goes.map((m) => m.left)); return !g.goes.length ? '' : last ? tr`${g.goes.length} on the way, last in ${span(last)}` : tr`${g.goes.length} on the way`; };
const toRally = (g) => { const at = g.on.filter((m) => m.at).length, gaps = g.on.map((m) => m.gm).filter((gm) => gm !== null), is = at && at === g.on.length ? tr('all near') : at ? tr`${at} of ${g.on.length} near` : g.on.length && g.on.every((m) => m.comes) ? tr('on the way') : gaps.length ? far(Math.max(...gaps)) : tr('distance unknown'); return op.rally && g.on.length ? tr`Rally point: ${is}` : ''; };
const seats = (g) => [...Map.groupBy(g.on.filter((m) => m.seat), (m) => m.seat)].sort((a, b) => b[1].length - a[1].length).map(([seat, list]) => `${seat}: ${list.length}`).join(', ');
const okay = (g) => tr`${g.fine} of ${g.all.length} OK`, title = (g) => [icon(g.key ? sign(g.key) : 'none'), el('b', 'cap', teamName(g.key))];
const pips = (all) => { const e = el('span', 'pips', ...all.map((m) => { const i = make('i'); i.dataset.is = m.is; return i; })); e.title = all.map((m) => `${m.name}: ${state(m)}${m.is === 'none' ? ', ' + tr('no condition shared') : ''}`).join('\n'); return e; };
// Somebody who can help: a medic who is up, on the same shard, and nearest to them.
function medic(m, all) {
  if (m.bad !== 'Down' || !(m.me || m.shard === 'same')) return ''; const near = all.filter((x) => x.id !== m.id && !x.lost && !x.down && !x.jumps && (x.me || x.shard === 'same') && (plain(x.intent)?.activity === 'medical' || x.team && sign(x.team) === 'medical')).map((x) => [x, between(found(x.place), found(m.place))]).filter(([, gm]) => gm !== null).sort((a, b) => a[1] - b[1])[0];
  return near ? tr`medic: ${near[0].me ? tr('You') : near[0].name}, ${far(near[1])}` : '';
}

// ---- one person, as a tile, a line or a dot. A click opens the menu of the name, or under Manage selects them

const manages = () => op.view === 'manage';
function person(m, cls, ...inside) {
  const b = press(`one ${cls}${op.hot === m.id ? ' hot' : ''}`, m.id, () => { if (manages()) { if (!m.lost) tick([m.id], !crowd.picked.has(m.id)); } else if (!m.me) s.menu && s.menu.from === at(m.id) ? closeMenu() : openMenu(m.id, 'tacnet', at(m.id)); }, ...inside);
  b.dataset.is = m.is; b.title = `${m.name}: ${state(m)}`; if (manages()) { b.ariaPressed = crowd.picked.has(m.id); b.disabled = !!m.lost; b.prepend(el('i', 'box')); } return b;
}
const at = (id) => page.querySelector(`.one[data-id="${CSS.escape(id)}"]:not(.call)`);
const tile = (m) => person(m, 'tile', el('span', 'headline', el('b', '', m.name), (m.lead || m.assigns) && el('em', '', m.lead ? tr('Leader') : tr('Officer'))), m.bar ? el('span', 'gauge', el('small', '', m.bar[0]), meter(m.bar[1]), el('b', '', m.bar[1])) : el('span', 'gauge', el('small', '', m.lost ? tr('No signal') : tr('No data'))),
  el('small', '', m.bad || m.weak || m.lost || m.jumps ? el('strong', '', state(m)) : [m.seat, !m.me && (m.away || distance(m))].filter(Boolean).join(', ')), el('small', 'last', m.ship || spot(m.place)));
const mini = (m) => person(m, 'mini', el('b', '', m.name), m.bar ? meter(m.bar[1]) : el('small', '', m.lost ? tr('No signal') : tr('No data')), m.bar && el('b', 'n', m.bar[1]), m.bad && el('strong', '', tr(m.bad)));
const chip = (m, says) => person(m, 'chip', el('i', 'dot'), el('b', '', m.name), el('small', '', m.bad ? tr(m.bad) : m.weak || (m.lost ? tr('No signal') : says ?? (m.jumps ? m.left ? span(m.left) : tr('on the way') : m.ship || m.seat))), manages() && m.assigns && !m.lead && (() => { const e = el('em', '', icon('check')); e.title = tr('Officer'); return e; })());

// ---- the views. The player's own squad stays on top in all of them

const VIEWS = [['all', word('Overview'), 'command'], ['come', word('Arrivals'), 'into'], ['manage', word('Manage'), 'gear']];
function go(view, squad = null, hot = null) {
  Sound.play('relay', .5); closeMenu(); shutPick(); if (view !== 'manage') { crowd.picked.clear(); crowd.ask = null; } Object.assign(op, { view, squad, hot }); if (s.screen !== 'operation') screen('operation'); else render();
  if (!hot) return; page.querySelector('.hot')?.scrollIntoView({ block: 'nearest' }); setTimeout(() => { if (op.hot === hot) { op.hot = null; render(); } }, 2600);
}
// A warning leads to the one it is about: in the player's own squad that is right above, else it opens theirs.
const find = (id) => { const m = everybody().find((one) => one.id === id); if (m) go(manages() ? 'manage' : m.team === myTeam() ? s.screen === 'operation' && op.view !== 'squad' ? op.view : 'all' : 'squad', m.team, id); };
const opens = (g) => press('sq', 'squad-' + g.key, () => go('squad', g.key), ...title(g), el('span', 'grow', g.key ? kindOf(g.key) : ''), el('span', '', okay(g)), el('i', 'onward'));
const number = (n, text, is = '') => { const [before, after] = text.split(String(n)), e = el('span', 'fact', before, el('b', '', n), after); e.dataset.is = is; return e; };
function facts(all) {
  const on = all.filter((m) => !m.lost), n = (test) => on.filter(test).length, ships = n((m) => m.ship && m.condition?.role === 'pilot'), fine = n((m) => m.fine), warned = n((m) => (m.bad || m.weak) && !m.down), down = n((m) => m.down), way = n((m) => m.jumps), none = n((m) => !m.bar && !m.bad && !m.weak);
  return el('div', 'tally', number(on.length, many(on.length, '{0} person', '{0} people')), ships && number(ships, many(ships, '{0} ship', '{0} ships')), number(fine, tr`${fine} OK`, 'fine'), warned && number(warned, many(warned, '{0} warning', '{0} warnings'), 'weak'), down && number(down, tr`${down} down`, 'bad'), way && number(way, tr`${way} on the way`, 'goes'), none && number(none, tr`${none} without data`));
}
function warnings(all) {
  const RANK = ['Missile incoming', 'Under fire', 'Taking damage', 'Down', 'Dead'], reach = (m) => m.me ? 0 : m.away ? 2e9 : m.near ? 0 : m.distance_gm ?? 1e9, mine = (m) => m.team === myTeam() ? 0 : 1, rank = (m) => m.bad ? RANK.indexOf(m.bad) : m.weak ? 8 : 9;
  const rows = all.filter((m) => m.bad || m.weak || m.lost).sort((a, b) => rank(a) - rank(b) || mine(a) - mine(b) || reach(a) - reach(b) || a.name.localeCompare(b.name)).map((m) => {
    const what = m.lost ? state(m) : m.bad ? tr(m.bad) : m.weak, more = [m.lost ? '' : m.away || spot(m.place), m.bad && !m.down && m.bar && `${low(m.bar[0])} ${m.bar[1]} %`, medic(m, all)].filter(Boolean).join(', ');
    const b = press('one call', 'call-' + m.id, () => find(m.id), icon(m.team ? sign(m.team) : 'none'), el('span', '', el('b', '', m.name), el('small', '', el('strong', '', what), more && `, ${more}`))); b.dataset.is = m.is; return b;
  });
  const none = wing() ? all.filter((m) => !m.team && !m.lost) : []; if (none.length) rows.push(press('one call', 'call-none', () => go(mayMove() ? 'manage' : myTeam() ? 'squad' : 'all', null), icon('none'), el('span', '', el('b', '', tr`${none.length} without a squad`), el('small', '', none.map((m) => m.name).join(', ')))));
  return el('section', 'side', el('h3', 'cap', tr('Needs attention')), ...(rows.length ? rows : [el('p', 'calm', tr('Nobody right now'))]));
}
function overview(all, rest) {
  const card = (g) => { const at = most(g), e = press('card', 'card-' + g.key, () => go('squad', g.key), pips(g.all), el('p', 'big', at.length ? tr`${at[0][1]} at ${at[0][0]}` : g.goes.length ? tr('On the way') : g.on.length ? tr('No place shared') : tr('No signal')), el('p', '', [at.slice(1, 4).map(([place, n]) => tr`${n} at ${place}`).join(', '), arrive(g)].filter(Boolean).join('. ') || seats(g)), toRally(g) && el('p', '', toRally(g)),
    g.bad.length && el('p', g.bad.some((m) => m.bad) ? 'bad' : 'weak', g.bad.slice(0, 3).map((m) => `${m.name}: ${m.bad ? low(tr(m.bad)) : m.weak}`).join(', ') + (g.bad.length > 3 ? ', ' + tr`${g.bad.length - 3} more` : ''))); return el('section', '', opens(g), e); };
  return [el('div', 'path', el('b', 'cap', wing() ? tr('Whole wing') : tr('Squad')), facts(all)), el('div', 'under', warnings(all), rest.length ? el('div', 'cards', ...rest.map(card)) : el('p', 'calm', tr('No other squads yet.')))];
}
function oneSquad(all, rest, g) {
  const bar = el('nav', 'path', press('key back', 'all', () => go('all'), tr('All squads')), ...rest.map((one) => { const bad = one.bad.filter((m) => m.bad).length, b = press('key', 'to-' + one.key, () => go('squad', one.key), icon(one.key ? sign(one.key) : 'none'), teamName(one.key), bad && el('i', 'alarm', bad)); b.ariaPressed = one.key === g.key; return b; }));
  return [bar, el('div', 'under', warnings(all), el('section', 'cards single', el('div', 'sq', ...title(g), el('span', 'grow', g.key ? kindOf(g.key) : ''), pips(g.all), el('span', '', okay(g))), el('p', 'calm', [most(g).map(([place, n]) => tr`${n} at ${place}`).join(', '), arrive(g), toRally(g), seats(g)].filter(Boolean).join('. ')), el('div', 'tiles', ...g.all.map(tile))))];
}
function arrivals(all, sq) {
  const up = (test) => (m) => !m.lost && !m.down && test(m), cols = [['way', (n) => tr`On the way: ${n}`, up((m) => m.comes)], ['away', (n) => op.rally ? tr`Elsewhere: ${n}` : tr`In place: ${n}`, up((m) => !m.comes && !m.at)], ['out', (n) => tr`Out: ${n}`, (m) => m.lost || m.down]]; if (op.rally) cols.unshift(['there', (n) => tr`Near ${op.rally.name}: ${n}`, up((m) => m.at)]);
  const says = (m, col) => col !== 'away' ? undefined : m.jumps ? m.goes ? tr`To ${spot(m.goes)}` : undefined : m.away || far(m.gm) || spot(m.place) || tr('Shares no place');
  const row = (g) => { const last = Math.max(0, ...g.goes.filter((m) => m.comes).map((m) => m.left)), name = press('lane', 'lane-' + g.key, () => go(g.mine ? 'all' : 'squad', g.key), el('span', 'name', ...title(g)), el('small', '', g.mine ? tr('Your squad') : g.key ? kindOf(g.key) : ''), last && el('small', 'moving', tr`Last in ${span(last)}`));
    return el('section', g.mine ? 'row2 own' : 'row2', name, ...cols.map(([col, , test]) => { const list = g.all.filter(test); return el('div', `cell ${col}`, ...(!g.mine ? list.map((m) => chip(m, says(m, col))) : list.length ? [el('span', 'count', el('b', '', list.length), pips(list))] : [])); })); };
  return [!op.rally && el('p', 'hint', mayMove() ? tr('Choose a rally point on the right to see who is there and how far the others are.') : tr('No rally point yet. The leader or an officer can set one.')), el('div', op.rally ? 'rows' : 'rows few', el('div', 'row2 names', el('small', '', tr('Squad')), ...cols.map(([, label, test]) => el('b', '', label(all.filter(test).length)))), ...sq.map(row))];
}
// Who may assign selects people and then a squad. The rest is as in wing.js.
function manage(all, rest) {
  const ids = new Set(all.filter((m) => !m.lost).map((m) => m.id)); for (const id of crowd.picked) if (!ids.has(id)) crowd.picked.delete(id);
  const n = crowd.picked.size, lead = !!s.nets.tacnet?.lead, next = all.find((m) => m.id === heir()), wait = n === 1 && crowd.picked.has('me') ? fixed() : 0, can = !!s.met?.hands_over, full = all.filter((m) => m.assigns && !m.lead).length >= 10;
  const to = [...TEAMS, null].map((key) => { const b = press('key', 'go-' + key, () => sendTo(key), icon(key ? sign(key) : 'none'), el('span', '', teamName(key)), el('small', '', all.filter((m) => m.team === key && !m.lost).length || '')); b.disabled = !n || !!wait; return b; }), extra = [];
  if (next && lead) {
    const may = press('key wide', 'may', () => { Sound.play('relay', .45); tell('allow', { id: next.id, yes: !next.assigns }); }, next.assigns ? tr('Demote') : tr('Promote')), heirs = press('key wide', 'heir', () => makeLead(), !can ? tr('Make leader: needs a newer server') : crowd.ask?.id === next.id ? tr('Really hand it over?') : tr('Make leader'));
    may.disabled = full && !next.assigns; may.title = may.disabled ? tr('Up to 10 people can be officers') : [next.assigns ? tr('No longer an officer, who can:') : tr('Make them an officer, who can:'), tr('Invite strangers'), tr('Assign people to squads'), tr('Set the rally point')].join('\n• '); heirs.disabled = !can; extra.push(may, heirs);
  }
  const side = el('section', 'side', el('h3', 'cap', n ? many(n, 'Assign {0} person to', 'Assign {0} people to') : tr('Select people')), wait ? el('p', 'calm', tr`You were just assigned. You can change it in ${wait} s`) : !n && el('p', 'calm', tr('Click people or a whole squad, then choose where they go.')), el('div', 'to', ...to), ...extra);
  const whole = (g) => press('sq', 'pick-' + g.key, () => { const list = g.on.map((m) => m.id); tick(list, !list.every((id) => crowd.picked.has(id))); }, ...title(g), el('span', 'grow', g.key ? kindOf(g.key) : ''), el('span', '', tr('Select all')));
  return [el('div', 'under', side, rest.length ? el('div', 'cards', ...rest.map((g) => el('section', '', whole(g), el('div', 'chips', ...g.all.map((m) => chip(m)))))) : el('p', 'calm', tr('Everybody is in the squad above. Select some of them, and choose another squad.')))];
}
function build(all) {
  const sq = squads(all), [own, ...rest] = sq, small = op.compact ?? (own.all.length > 14 || innerHeight < 700), coming = all.filter((m) => m.comes && !m.down).length; if (manages() && !mayMove()) op.view = 'all'; let g = op.view === 'squad' && rest.find((one) => one.key === op.squad); if (op.view === 'squad' && !g) op.view = 'all';
  const tabs = el('nav', 'views', ...VIEWS.filter(([view]) => view !== 'manage' || mayMove()).map(([view, name, draw]) => { const b = press('key', 'view-' + view, () => go(view), icon(draw), tr(name), view === 'come' && coming && el('i', '', coming)); b.ariaPressed = op.view === view || view === 'all' && op.view === 'squad'; return b; }), !s.demo && live(cols.tacnet) && !mayMove() && (() => { const b = press('key', 'own', () => $('wing').hidden ? openWing(b.isConnected ? b : page.querySelector('[data-id=own]')) : closeWing(), icon(myTeam() ? sign(myTeam()) : 'squad'), tr('Change squad')); return b; })());
  const size = press('key size', 'size', () => { op.compact = !small; Sound.play('relay', .3); render(); }, small ? tr('Full') : tr('Compact')), says = [own.key ? tr('Your squad') : wing() ? tr('You are in no squad') : '', own.key ? kindOf(own.key) : '', task({ all: own.all.filter((m) => !m.me) })].filter(Boolean).join(', ');
  const head = el('div', 'sq own', ...title(wing() ? own : { key: null }), el('span', 'grow', says), pips(own.all), el('span', '', okay(own)), manages() && own.on.length > 1 && press('key size', 'pick-own', () => { const list = own.on.map((m) => m.id); tick(list, !list.every((id) => crowd.picked.has(id))); }, tr('Select all')), size);
  return [el('div', 'top2', tabs, el('span', 'grow'), rallyKey()), el('section', 'mine', head, el('div', small ? 'minis' : 'tiles', ...own.all.map(small ? mini : tile))), ...(manages() ? manage(all, rest) : g ? oneSquad(all, rest, g) : op.view === 'come' ? arrivals(all, sq) : overview(all, rest))].filter(Boolean);
}

// ---- the rally point: what people are at comes first, and typing searches all places. Nothing else can be set

const pick = $('rally'), input = pick.querySelector('input'), hits = pick.querySelector('div'); let picked = 0, shown = [];
const rallyKey = () => { if (!mayMove()) return op.rally && el('span', 'rally', el('span', '', tr('Rally point')), el('b', '', op.rally.name)); const b = press('key rally', 'rally', () => pick.hidden ? openPick() : shutPick(), el('span', '', tr('Rally point')), el('b', '', op.rally?.name ?? tr('Choose'))); b.ariaHasPopup = 'dialog'; b.ariaExpanded = !pick.hidden; return b; }, rallyAt = () => page.querySelector('.rally');
function search(text) {
  const key = fold(text), typed = parts(text), me = found(s.now?.mine?.place); if (!key) return [];
  const rank = (p) => p.key === key ? 0 : p.key.startsWith(key) ? 1 : typed.every((part) => p.words.some((w) => w.startsWith(part))) ? 2 : p.key.includes(key) ? 3 : 9;
  return all.map((p) => ({ p, rank: rank(p), body: bodies.includes(p) ? 0 : 1, gm: between(me, p) ?? 1e6 })).filter((one) => one.rank < 9).sort((a, b) => a.rank - b.rank || a.body - b.body || a.gm - b.gm || a.p.name.localeCompare(b.p.name)).map((one) => one.p);
}
function offers() {
  const here = new Map(), goes = new Map(), out = [], mine = found(s.now?.mine?.place); for (const m of everybody().filter((one) => !one.lost && !one.away)) { const p = m.jumps ? aimed(m.goes, m.place) : found(m.place), to = m.jumps ? goes : here; if (p) to.set(p, (to.get(p) ?? 0) + 1); }
  const add = (head, list) => list.filter(([p]) => !out.some((one) => one.p === p)).forEach(([p, note], i) => out.push({ p, note, head: i ? '' : head })), by = (a, b) => b[1] - a[1], way = (p) => goes.get(p) && tr`${goes.get(p)} on the way`;
  add(wing() ? tr('Where your wing is') : tr('Where your squad is'), [...here].sort(by).slice(0, 5).map(([p, n]) => [p, [many(n, '{0} person', '{0} people'), p === mine && tr('you too'), way(p)].filter(Boolean).join(', ')])); add(tr('Where they are heading'), [...goes].sort(by).slice(0, 3).map(([p]) => [p, way(p)])); add(tr('Used before'), op.last.map((p) => [p, ''])); return out;
}
function drawPick() {
  const text = input.value.trim(), me = found(s.now?.mine?.place), list = text ? search(text) : null; input.placeholder = tr`Search ${all.length.toLocaleString(lang)} places`; shown = list ? list.slice(0, 8).map((p) => ({ p, note: '' })) : offers(); picked = Math.max(0, Math.min(picked, shown.length - 1));
  hits.replaceChildren(...shown.flatMap(({ p, note, head }, i) => {
    const gm = between(me, p), b = press('', '', () => choose(p), el('span', '', el('b', '', p.name), el('small', '', [around(p), note].filter(Boolean).join(', '))), el('small', '', p === op.rally ? tr('Chosen') : gm !== null ? far(gm) : me && me.system !== p.system ? tr('Other system') : '')); b.role = 'option'; b.ariaSelected = i === picked; b.tabIndex = -1; b.id = 'hit-' + i;
    b.onpointermove = () => { if (picked !== i) { picked = i; mark2(); } }; return head ? [el('h4', '', head), b] : [b];
  }), ...(list && !list.length ? [el('p', '', tr('No such place. Check the spelling, or try the moon or planet.'))] : list?.length > 8 ? [el('p', '', tr`${list.length - 8} more. Keep typing.`)] : []), ...(!text && op.rally ? [press('key wide', 'none', () => choose(null), tr('No rally point'))] : []), ...(text ? [] : [el('p', '', wing() ? tr('Everybody in your wing sees it.') : tr('Everybody in your squad sees it.'))])); mark2();
}
function mark2() { hits.querySelectorAll('[role=option]').forEach((e, i) => { e.ariaSelected = i === picked; }); input.setAttribute('aria-activedescendant', shown.length ? 'hit-' + picked : ''); }
function choose(p) { if (!mayMove()) return shutPick(); tell('rally', { place: p ? `${p.system},${p.name}` : null }); if (s.nets.tacnet) s.nets.tacnet.rally = p && { system: p.system, name: p.name }; Sound.play('relay', .6); shutPick(); rallyAt()?.focus(); }
function shutPick() { if (pick.hidden) return; pick.hidden = true; render(); }
function openPick() { if (!mayMove()) return; Sound.play('relay', .4); input.value = ''; picked = 0; pick.hidden = false; render(); const at = rallyAt().getBoundingClientRect(); pick.style.top = at.bottom + 4 + 'px'; pick.style.right = innerWidth - at.right + 'px'; drawPick(); hits.scrollTop = 0; input.focus(); }
input.oninput = () => { picked = 0; drawPick(); hits.scrollTop = 0; };
pick.onkeydown = (e) => {
  const by = { ArrowDown: 1, ArrowUp: -1 }[e.key]; if (by) { e.preventDefault(); picked = Math.max(0, Math.min(shown.length - 1, picked + by)); mark2(); $('hit-' + picked)?.scrollIntoView({ block: 'nearest' }); }
  else if (e.key === 'Enter' && e.target === input) { e.preventDefault(); if (shown[picked]) choose(shown[picked].p); }
};
document.addEventListener('pointerdown', (e) => { if (!pick.contains(e.target) && !rallyAt()?.contains(e.target)) shutPick(); }, true); addEventListener('resize', shutPick);

// ---- drawing. What stays keeps its element: so a countdown takes away neither a click nor the keyboard

function patch(e, next) {
  for (const { name } of [...e.attributes]) if (!next.hasAttribute(name)) e.removeAttribute(name); for (const { name, value } of next.attributes) if (e.getAttribute(name) !== value) e.setAttribute(name, value); e.onclick = next.onclick;
  const had = new Map([...e.children].filter((c) => c.dataset.id).map((c) => [c.dataset.id, c])); let at = e.firstChild;
  for (const n of [...next.childNodes]) {
    const id = n.dataset?.id, old = id ? had.get(id) : at; if (!old || old.nodeName !== n.nodeName || !id && old.dataset?.id) { e.insertBefore(n, at); continue; }
    if (old === at) at = at.nextSibling; else e.insertBefore(old, at); if (old.nodeType === 3) { if (old.data !== n.data) old.data = n.data; } else patch(old, n);
  }
  while (at) { const gone = at; at = at.nextSibling; gone.remove(); }
}
const open = () => s.demo ? wing() : runs(cols.tacnet);
function draw() {
  rallied(); if (!pick.hidden && !mayMove()) shutPick();
  const tab = $('to-operation'), here = s.screen === 'operation', shows = wing() || here && open(), team = shows ? everybody() : [], bad = team.filter((m) => m.bad).length; tab.hidden = !shows; write(tab.lastChild, bad || ''); tab.lastChild.hidden = !bad;
  if (!here) return shutPick(); if (!open()) { closeMenu(); return screen('home'); } if (op.pressed || s.menu && page.contains(s.menu.from)) return; if (crowd.site !== here_()) { crowd.site = here_(); crowd.picked.clear(); crowd.ask = null; }
  const parts = build(team), turn = `${op.view} ${op.squad} ${lang}`, focus = page.contains(document.activeElement) && document.activeElement.dataset.id; page.className = `screen view-${op.view}`;
  if (turn !== op.turn) { op.turn = turn; page.replaceChildren(...parts); } else { const next = make('main'); next.append(...parts); for (const { name, value } of page.attributes) next.setAttribute(name, value); patch(page, next); }
  if (focus && document.activeElement?.dataset.id !== focus) page.querySelector(`[data-id="${CSS.escape(focus)}"]`)?.focus({ preventScroll: true }); if (!pick.hidden && !input.value) drawPick();
}
const here_ = () => here;
// A click begins with the button going down. Nothing may move until it is up again.
page.addEventListener('pointerdown', () => { op.pressed = true; }); for (const end of ['pointerup', 'pointercancel', 'blur']) addEventListener(end, () => { if (op.pressed) setTimeout(() => { op.pressed = false; render(); }); });
// One step back: from a squad or a view to the overview, and from there to Home.
addEventListener('keydown', (e) => { if (e.key !== 'Escape' || s.screen !== 'operation' || s.sheets.length || !$('loud').hidden) return; if (!pick.hidden) { shutPick(); return rallyAt()?.focus(); } op.view === 'all' ? $('to-home').click() : go('all'); });
$('to-operation').querySelector('.icon').replaceWith(icon('command')); // drawn before the signs of a wing were known
$('to-operation').onclick = $('manage').onclick = () => go('all'); $('wing-more').onclick = () => { closeWing(); go('manage'); };
AFRESH.push(() => { op.turn = ''; shutPick(); });
return { op, draw, go, find, at, found, between, search, choose, places: () => all };
})();
