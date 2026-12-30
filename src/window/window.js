'use strict';
// The page shows what the program says and passes on what the player does. It decides nothing about
// what is sent. All text goes in as text, never as markup: names come from other players.
const $ = (id) => document.getElementById(id), body = document.body;
const make = (tag, set = {}, ...inside) => { const e = Object.assign(document.createElement(tag), set); e.append(...inside); return e; };
const tell = (what, more = {}) => window.ipc.postMessage(JSON.stringify({ do: what, site: here.at, ...more }));
const clamp = (v) => Math.max(0, Math.min(1, v)), write = (e, text) => { if (e.textContent !== text) e.textContent = text; };
const span = (t) => `${Math.floor(t / 60)}:${String(t % 60).padStart(2, '0')}`, ago = (t) => t < 60 ? `${t} s` : `${Math.floor(t / 60)} min`;
const several = (n, one, more) => `${n} ${n === 1 ? one : more}`, start = (text) => text.replace(/^./, (c) => c.toUpperCase());
const listed = (all) => all.length > 1 ? all.slice(0, -1).join(', ') + ' and ' + all.at(-1) : all[0] ?? '';
const HOLD = 1.2, LONG = 2.6, WAIT = 120, QUIET = 18; // seconds. Who has nothing new to say is still heard every 15

// Three connections, but one window: these are its columns.
const NETS = ['iff', 'tacnet', 'stations'], WHO = { iff: 'Friends', tacnet: 'Squad', stations: 'Strangers' };
const WHAT = {
  handle: ['Name', 'name', 'What you are called in the game'], ship: ['Ship', 'ship', 'Which one, and what it does'], condition: ['Condition', 'condition', 'Health, hull, shields, alerts'],
  place: ['Place', 'place', 'As the star map names it'], intent: ['Status', 'status', 'What you set yourself'], flight: ['Flight and weapons', 'flight and weapons', 'Speed, heading, guns, decoys'], money: ['Money and record', 'money and record', 'Balance, CrimeStat']
};
const ORDER = Object.keys(WHAT), ALWAYS = 'handle', ALLOWED = { iff: ORDER, tacnet: ['handle', 'ship', 'condition', 'place', 'intent'], stations: ['place', 'intent'] };
const column = () => ({
  want: {}, given: null, heard: null, // what the player has chosen, what they have agreed to, and what the last message had
  due: false, terms: null, run: 0, text: [], // whether there is anybody to connect for, and the terms: open ones, and those it runs with
  state: 'off', down: false, pause: 0, until: 0, since: Infinity, again: false, skip: false, problem: '', // off, going, up, live
  back: false, starts: false, squad: '', grant: 'none'
});
const s = {
  screen: 'wait', from: 'home', mode: 'start', p: 0, held: false, pressed: '', calm: 0, named: '', namedAt: 0, less: false, level: 25, muted: false, sheets: [],
  now: null, cls: undefined, callsign: '', recall: [], next: false, demo: false, friends: [], gives: new Map(), possible: false, nocallsigns: false, intent: null, docked: false, full: false
};
// Each server has columns, a squad and people of its own. `front` is the one on the screen. `here` is the one that all of
// this page works on: the same one, or while a message is read, the one that it is about.
const site = (at, name, address) => ({
  at, name, address, cols: { iff: column(), tacnet: column(), stations: column() },
  own: { fold: false, stopping: false, said: '', saidBad: false, saidAt: 0, problem: '', other: false, contacts: [], nets: {}, toldAt: 0, crew: 0, door: null, shown: false, came: new Map(), ally: null, duos: new Map(), duo: null, joins: null, squadProblem: '', unready: false, met: null }
});
const sites = [], places = () => sites.filter(Boolean), cols = {}; let front = site(0, '', ''), here = front, most = 5;
for (const net of NETS) Object.defineProperty(cols, net, { get: () => here.cols[net] });
for (const key of Object.keys(front.own)) Object.defineProperty(s, key, { get: () => here.own[key], set: (v) => { here.own[key] = v; } });
const within = (one, what) => { const before = here; here = one; try { return what(); } finally { here = before; } };
const ups = () => places().filter((one) => within(one, on)), crowded = () => ups().filter((one) => one !== here).length >= most, seen = () => places().some((one) => NETS.some((net) => live(one.cols[net])));
const each = (test) => NETS.filter((net) => test(cols[net], net)), runs = (c) => c.state !== 'off', on = () => NETS.some((net) => runs(cols[net]));
const live = (c) => c.state === 'live' && !c.down && !c.pause, words = (net, key) => `${WHAT[key][0]} to ${WHO[net]}`;
const goesOut = (net, key) => live(cols[net]) && !!(cols[net].heard ?? cols[net].given)?.[key];
const late = (net) => { const c = cols[net]; return runs(c) ? ALLOWED[net].filter((key) => c.want[key] && !c.given?.[key]) : []; };
// What the player can start with one hold, and what is left to start while the rest runs already.
const able = () => each((c) => c.due && !runs(c) && !c.skip && c.terms !== null), pending = () => NETS.some((net) => cols[net].due && !runs(cols[net]) && cols[net].terms === null);
const more = () => on() && !s.stopping ? able().filter((net) => !cols[net].problem) : [];
const again = () => s.stopping ? [] : each((c) => c.state === 'up' && c.again && !c.down);
const waiting = () => s.stopping ? [] : NETS.flatMap((net) => late(net).map((key) => [net, key]));
const changed = () => waiting().length + more().length + again().length;
const say = (text, bad = false) => { [s.said, s.saidBad, s.saidAt] = [text, bad, performance.now()]; render(); };

// ---- keys that are held

// The program knows of every hold: another program has to wait then, and a cut in the meantime ends it.
// `down` says whether this is a hold at all.
function holds(button, down, end) {
  let mine = false; const up = () => { if (mine) { mine = false; end(); tell('hold', { on: false }); } }, begin = (key) => { if (down(key)) { mine = true; tell('hold', { on: true }); } };
  button.onpointerdown = (e) => { if (e.button === 0) { button.setPointerCapture(e.pointerId); begin(false); } };
  button.onpointerup = button.onpointercancel = button.onblur = up;
  button.onkeydown = (e) => { if (e.key === ' ' || e.key === 'Enter') { e.preventDefault(); if (!e.repeat) begin(true); } };
  button.onkeyup = up;
}
// Fills while it is held, and agrees to something once it is full. `about` says to what: if that changes
// meanwhile, the hold ends.
function slow(button, about, done, { byKey = true, seconds = LONG, show = null, sound = false } = {}) {
  let p = 0, held = false, last = 0, what = '', going = false, mouse = false;
  const turn = (now) => {
    const dt = clamp((now - last) / 1000); last = now; if (about() !== what && held) { held = false; if (sound) Sound.hush(); }
    p = clamp(held ? p + dt / seconds : p - dt / .35); button.style.setProperty('--p', p.toFixed(3)); show?.(p, held);
    if (p >= 1) { held = false; p = 0; button.style.setProperty('--p', 0); if (sound) Sound.charging = null; show?.(0, false); button.classList.remove('held'); going = false; return done(mouse); }
    going = held || p > 0; button.classList.toggle('held', held); if (going) requestAnimationFrame(turn);
  };
  holds(button, (key) => {
    if (key && !byKey) return false; what = about(); if (!what) return false;
    held = true; mouse = !key; Sound.play('relay', .7); if (sound) Sound.charge(p); if (!going) { going = true; last = performance.now(); requestAnimationFrame(turn); } return true;
  }, () => { if (held) { held = false; if (sound) Sound.hush(); Sound.play('release', .8); } });
}
// What cannot be taken back asks for a second click.
function twice(button, sure, act) {
  let before = '', asked = 0, at = 0;
  button.onclick = (e) => { e.preventDefault(); if (button.form && !button.form.reportValidity()) return; clearTimeout(asked); const calm = () => { asked = 0; button.textContent = before; }; if (asked && performance.now() - at < 400) { asked = setTimeout(calm, 3000); return; } if (asked) { calm(); act(); } else { at = performance.now(); before = button.textContent; button.textContent = sure; asked = setTimeout(calm, 3000); } };
}
async function copy(button, text) {
  const before = button.dataset.says ??= button.textContent;
  try { await navigator.clipboard.writeText(text); } catch { const t = make('textarea', { value: text }); body.append(t); t.select(); document.execCommand('copy'); t.remove(); }
  button.textContent = 'Copied'; clearTimeout(button.back); button.back = setTimeout(() => { button.textContent = before; delete button.dataset.says; }, 1500);
}

// ---- the uplink

const deaf = () => !Sound.takes.slam;
// The player has agreed: each of these connects, and goes on air as soon as it can. With the hold by the mouse,
// other programs may do the same from now on, if the player has let them do such things at all.
function begin(nets, lend = false) {
  const now = performance.now();
  for (const net of nets) {
    const c = cols[net]; if (c.terms === null) continue;
    Object.assign(c, { state: 'going', given: { ...c.want }, heard: null, run: c.terms, again: false, problem: '', until: now + WAIT * 1000, pause: 0, down: false });
    if (lend) tell('lend', { net, terms: c.terms }); tell('agree', { net, terms: c.terms }); c.terms = null;
  }
}
function launch(mouse, all = [here]) {
  s.calm = performance.now() + 700; s.recall = [];
  for (const one of all) within(one, () => { s.problem = s.said = ''; s.stopping = false; s.fold = true; begin(able(), mouse && !!control?.on && !deaf()); });
  sheets(); Sound.play('relay', 1); render();
}
function stopAll() { for (const one of ups()) Object.assign(one.own, { stopping: true, said: '' }); s.calm = performance.now() + 700; tell('stopall'); if (!seen()) Sound.play('release', .8); render(); }
function stop() { s.stopping = true; s.said = ''; s.calm = performance.now() + 700; tell('stop'); if (!NETS.some((net) => cols[net].state === 'live')) Sound.play('release', .8); render(); }
// One click agrees to all that the window has named beside it.
function refresh() {
  const text = saying(), fresh = more(), back = again();
  for (const net of NETS) if (late(net).length) tell('refresh', { net, terms: cols[net].run, choice: cols[net].want });
  if (fresh.length || back.length) {
    tell('hold', { on: true }); begin(fresh); for (const net of back) { cols[net].again = false; tell('transmit', { net, terms: cols[net].run }); } tell('hold', { on: false });
  }
  s.calm = performance.now() + 700; Sound.play('relay', 1); say(`Refreshed without a break. ${text}.`);
}
function undo() { for (const net of NETS) if (late(net).length) choose(net, { ...cols[net].given }); Sound.play('release', .5); s.said = ''; render(); }
function choose(net, choice) { const c = cols[net]; c.want = choice; if (c.due && !runs(c)) c.terms = null; tell('choose', { net, choice }); }
function flip(net, key) {
  const c = cols[net], yes = !c.want[key], cut = !yes && runs(c) && c.given?.[key];
  Sound.play('relay', .5); choose(net, { ...c.want, [key]: yes });
  if (cut) say(`Stopped at once: ${words(net, key)}.`); else { s.said = ''; render(); }
}
// What waits for the click, by name.
const squadName = () => { const c = cols.tacnet; return c.starts ? 'a new squad' : c.squad ? `the squad ${c.squad}` : 'your squad'; };
const saying = () => start([...waiting().map(([net, key]) => words(net, key)), ...more().map((net) => ({ iff: 'callsign and more to your friends', tacnet: `callsign and more to ${squadName()}`, stations: 'your callsign to strangers' })[net]), ...again().map((net) => cols[net].moved ? 'your callsign to the strangers here' : `${net === 'stations' ? 'your callsign' : 'callsign and more'} to ${WHO[net]} again`)].join(', '));

const fire = $('fire');
slow(fire, () => s.mode === 'start' && !fire.disabled && !pending() && able().length ? [here.at, ...able().map((net) => cols[net].terms)].join() : '', launch, { seconds: HOLD, sound: true, show: (p, held) => { s.p = p; s.held = held; render(); } });
// With the uplink on it is a plain key. The press that has started it must not end it again.
// And nobody agrees to something that has only just appeared.
const act = () => { if (performance.now() < s.calm) return; if (s.mode === 'refresh') { if (performance.now() - s.namedAt > 500) refresh(); } else if (s.mode === 'stop') stop(); };
const aim = () => s.mode === 'refresh' ? 'refresh ' + s.named : s.mode;
fire.addEventListener('pointerdown', () => { s.pressed = aim(); }, true);
fire.addEventListener('click', (e) => { if (!e.detail) return; if (s.pressed === 'stop' && s.mode === 'refresh' && performance.now() >= s.calm) stop(); else if (s.pressed === aim()) act(); s.pressed = ''; });
// The press that stops must not begin the next hold.
fire.addEventListener('keydown', (e) => { if (e.key !== ' ' && e.key !== 'Enter' || s.mode === 'start') return; e.preventDefault(); e.stopImmediatePropagation(); if (!e.repeat) act(); }, true);
$('halt').onclick = () => { if (ups().some((one) => one !== here)) stopAll(); else stop(); }; $('undo').onclick = undo;
$('read').onclick = () => { readAll(); };
$('other').onclick = () => {
  const what = $('other').dataset.does;
  if (what === 'stop') stop();
  else if (what === 'pass') { write($('pass-why'), s.now?.ended ?? ''); sheet('pass-sheet'); }
  else if (what === 'code') { leaveSquad(); render(); $('squad-code').focus(); }
  else if (what === 'retry') { for (const net of NETS) cols[net].problem = ''; render(); }
};

// What the bottom of the window says: title, text, tone, key and what is beside it.
function strip() {
  const now = performance.now(), { now: game } = s, left = (until) => span(Math.max(0, Math.ceil((until - now) / 1000))), said = s.said && now - s.saidAt < 15000 ? s.said : '';
  if (s.other && !on()) return ['An app is starting the uplink', 'You can stop it.', 'wait', 'stop'];
  if (!on() || s.stopping) {
    if (s.held || s.p > 0) return ['Uplink is off', 'Release to cancel.', '', 'start'];
    if (crowded()) return ['Uplink is off', `The limit is ${most} uplinks. Stop one first.`, '', 'none'];
    if (game && !game.game) {
      if (game.ask || game.brief && game.brief !== 'Waiting for the game') return ['No data from the game', game.ended ?? 'Switch on Game Telemetry in the game options.', '', 'none', game.ask && ['pass', 'Passphrase']];
      return ['The game is not running', 'Start Star Citizen with Game Telemetry switched on.', '', 'none'];
    }
    if (s.problem || said) return ['Uplink is off', s.problem || said, s.problem || s.saidBad ? 'bad' : '', game ? 'start' : 'none'];
    return ['Uplink is off', 'Hold to agree to everything marked Ready. Strangers on this server always see your callsign.' + (control?.on ? ' Apps can then start and stop it too.' : ''), '', game ? 'start' : 'none'];
  }
  const run = each(runs), all = run.map((net) => cols[net]), paused = all.find((c) => c.pause), n = changed(), air = run.filter((net) => live(cols[net]));
  if (paused && !all.some(live)) return [`Paused, ${left(paused.pause)} left`, 'No data from the game. The uplink resumes if it returns in time.', 'wait', 'stop', null, (paused.pause - now) / WAIT / 1000];
  if (!all.some((c) => c.state === 'live') && all.some((c) => c.until > now) && game && !game.game) return [`Waiting for the game, ${left(Math.max(...all.map((c) => c.until)))} left`, 'The uplink starts together with the game.', 'wait', 'stop'];
  if (all.every((c) => c.down)) return ['Server not responding', 'Nothing is being sent. Reconnecting automatically.', 'wait', 'stop'];
  if (n) {
    if (!NETS.some((net) => live(cols[net]))) return ['Nobody can see you', `Refresh sends ${saying().replace(/^./, (c) => c.toLowerCase())}.`, 'wait', 'refresh', ['stop', 'Stop']];
    return [n === 1 ? '1 unsent change' : `${n} unsent changes`, `${saying()}. The rest keeps running.`, 'wait', 'refresh', ['stop', 'Stop']];
  }
  const failed = each((c) => !runs(c) && c.problem)[0];
  if (failed) return [`On, but not for ${{ iff: 'your friends', tacnet: 'your squad', stations: 'strangers' }[failed]}`, cols[failed].problem.replace(' Nothing was sent.', ''), 'wait', 'stop', failed === 'tacnet' ? ['code', 'Type it again'] : ['retry', 'Try again']];
  if (!air.length) return ['Starting', 'Connecting to the server. Nobody sees you yet.', 'wait', 'stop'];
  if (said) return ['Uplink is on', said, s.saidBad ? 'bad' : 'on', 'stop'];
  if (game && !game.signal) return ['Uplink is on', 'No data from the game. Others see only your callsign.', 'on', 'stop'];
  return ['Uplink is on', `${listed(air.map((net) => WHO[net]))} ${air.length === 1 && air[0] === 'tacnet' ? 'sees' : 'see'} your callsign.`, 'on', 'stop'];
}
function drawStrip() {
  const [title, text, tone, mode, other, charge] = strip(), up = on() && !s.stopping; s.mode = mode === 'none' ? 'start' : mode;
  const named = mode === 'refresh' ? saying() : ''; if (named !== s.named) [s.named, s.namedAt] = [named, performance.now()];
  body.dataset.air = tone === 'wait' ? 'wait' : NETS.some((net) => live(cols[net])) ? 'on' : 'off';
  write($('title'), title); write($('detail'), text); $('detail').className = tone === 'bad' ? 'bad' : '';
  write(fire, mode === 'refresh' ? 'Refresh uplink' : mode === 'stop' ? 'Stop uplink' : s.held ? 'Keep holding' : 'Hold to start uplink');
  fire.className = 'key big' + (mode === 'refresh' ? ' wait' : mode === 'stop' ? '' : ' main'); fire.disabled = mode === 'none' || !!s.next;
  $('charge').firstChild.style.width = (up ? charge === undefined ? 1 : clamp(charge) : s.p) * 100 + '%';
  $('read').hidden = up || mode === 'none' || !!other; $('undo').hidden = mode !== 'refresh' || !waiting().length;
  $('other').hidden = !other; if (other) [$('other').dataset.does, $('other').textContent] = other;
  const others = ups().some((one) => one !== here), air = seen(); body.dataset.any = air ? 'on' : others || up ? 'wait' : 'off';
  $('halt').hidden = !others && (!up || s.screen === 'home' && !s.sheets.length); highlight(mode, other); write($('halt'), others ? 'Stop all' : 'Stop uplink');
  // Without the bottom strip, what it would say goes here.
  const away = s.screen === 'people' || s.screen === 'settings' ? s.problem || s.said && performance.now() - s.saidAt < 15000 && s.said : ''; $('who').title = away || '';
  $('who').replaceChildren(...(away ? [away] : s.callsign && s.screen !== 'first' ? [make('b', { textContent: s.callsign }), up || others ? air ? ', always sent' : ', not sent right now' : ', sent to all once you start'] : []));
}

// ---- the servers

const ADD = 'add';
// Whether the server and this program fit, as far as it says.
const runsOn = (one) => { const met = one?.own.met; return !met ? '' : met.fit === 'app' ? `Version ${met.version} needs a newer Verseband.` : met.fit === 'server' ? `Version ${met.version} is too old for this Verseband.` : met.version ? `Version ${met.version}, compatible.` : 'Older version, compatible.'; };
function drawSites() {
  const all = places(), list = JSON.stringify(all.map((one) => [one.at, one.name])); $('links').hidden = !all.length; if (!all.length) return;
  if (list !== s.siteKey) { s.siteKey = list; $('site').replaceChildren(...all.map((one) => make('option', { value: one.at, textContent: one.name })), make('option', { value: ADD, textContent: 'Add a server' })); }
  if (document.activeElement !== $('site') || $('site').value === ADD) $('site').value = front.at;
  $('site').title = bare(front.address);
  const now = ups().map((one) => within(one, () => {
    const some = each((c) => live(c)), help = s.contacts.filter((m) => (m.friend || m.group) && trouble(m)).length, asks = one !== front && (s.ally ? 'somebody wants to be friends' : asking().length ? 'somebody wants to form a squad' : ''), down = NETS.every((net) => !runs(cols[net]) || cols[net].down);
    return [one.at, one.name, asks ? 'asks' : help && one !== front ? 'help' : some.length ? 'on' : down ? 'wait down' : 'wait', asks || help ? `${several(help, 'needs', 'need')} help` : some.length ? `${listed(some.map((net) => WHO[net]))} can see you` : down ? 'server not responding' : 'nobody can see you', one === front, runsOn(one)];
  })), key = JSON.stringify(now); if (key === s.upKey) return; s.upKey = key;
  $('ups').replaceChildren(...(now.length ? now.map(([at, name, state, says, mine, runs]) => { const b = make('button', { type: 'button', className: `up ${state}${mine ? ' mine' : ''}`, title: `${name}: ${says}. ${runs}`.trim(), ariaLabel: `Uplink to ${name}: ${says}` }, make('i', {}, icon({ on: 'live', 'wait down': 'down' }[state] ?? state)), make('span', { textContent: name })); b.onclick = () => go(sites[at]); return b; }) : [make('p', { textContent: 'No uplink is on' })]));
}
// One after the other, and still in between: a motion that never ends costs more than all the rest of the window.
function pulse() {
  document.querySelectorAll('body[data-any=on] #lamp, .need').forEach((b, i) => setTimeout(() => { b.classList.add('beat'); setTimeout(() => b.classList.remove('beat'), 1850); }, i * 160));
}
setInterval(() => { if (!document.hidden) pulse(); }, 3200);
// What is missing before the uplink can start, and where to put that right. With all of it there, it is the key itself.
function missing() {
  const game = s.now, ask = !!game?.ask, there = !!game?.game || !!game && game.brief !== 'Waiting for the game' && !!(ask || game.brief), bad = s.squadProblem || s.unready;
  return [[there, 'Star Citizen runs', 'Start Star Citizen'], [!!game?.game, 'It sends its telemetry', ask ? 'Give the passphrase' : 'Switch on Game Telemetry in its options'], ...(crowded() ? [[false, '', `Stop one of your ${most} uplinks`]] : []), ...(bad ? [[false, '', 'Fix the squad code']] : [])];
}
function highlight(mode, other) {
  const off = !on() && !s.stopping, home = s.screen === 'home' || s.docked, all = off ? missing() : [], open = all.some(([yes]) => !yes), wanted = new Set();
  if (mode === 'refresh') wanted.add(home ? $('power') : $('to-home'));
  else if (off && !s.sheets.length && home) {
    if (s.squadProblem) wanted.add($('squad-code')); if (s.now?.ask && other) wanted.add($('other')); if (crowded()) document.querySelectorAll('.up').forEach((b) => wanted.add(b));
    if (!open && mode === 'start' && !s.held && !fire.disabled) wanted.add($('power'));
  }
  if (!$('news-yes').hidden && places().some((one) => one.own.met?.fit === 'app')) wanted.add($('news-yes'));
  for (const e of document.querySelectorAll('.need')) if (!wanted.has(e)) e.classList.remove('need', 'beat'); for (const e of wanted) e.classList.add('need');
  const key = JSON.stringify([off, all]); if (key === s.needKey) return; s.needKey = key;
  $('needs').replaceChildren(...(off ? [make('p', { textContent: open ? 'To start the uplink' : 'Ready. Hold the button below' }), ...all.map(([yes, done, todo]) => make('p', { className: yes ? 'has' : 'lacks' }, icon(yes ? 'check' : 'cross'), make('span', { textContent: yes ? done : todo })))] : []));
}
// The player looks at another server. What runs goes on.
function go(one) { if (!one) return; Sound.play('relay', .4); if (one !== front) { show(one); tell('show'); } if (s.screen === 'first') screen('home'); else if (s.screen === 'settings') drawSettings(); render(); }
function show(one) {
  if (!one || one === front) return; front = here = one; s.calm = performance.now() + 700; adv.open = ''; $('squad-code').value = '';
  sheets(...s.sheets.filter((id) => !['code-sheet', 'number-sheet', 'agree', 'site-sheet'].includes(id))); if (s.ally) ally(s.ally);
}
$('site').onchange = () => { const { value } = $('site'); if (value === ADD) { $('site').value = front.at; return setup(false, true); } go(sites[value]); };
$('site-edit').onclick = () => { Sound.play('relay', .5); editSite(); };
function editSite() { $('site-name').value = front.name; $('site-name').placeholder = bare(front.address); write($('site-address'), front.address); write($('site-problem'), ''); $('site-remove').disabled = on(); write($('site-note'), on() ? 'Stop its uplink to remove it.' : 'You need its code to add it again.'); sheet('site-sheet'); $('site-name').select(); }
$('site-sheet').onsubmit = (e) => { e.preventDefault(); s.naming = true; tell('rename', { name: $('site-name').value.trim() }); };
twice($('site-remove'), 'Really remove?', () => { shut(); tell('removeserver'); });

// ---- outgoing

const rows = {};
function build() {
  $('rows').replaceChildren(...ORDER.map((key) => {
    const mine = make('p'), cells = NETS.map((net) => {
      if (!ALLOWED[net].includes(key)) return make('span', { className: 'never' }, make('span', { textContent: 'never' }));
      if (key === ALWAYS) return make('span', { className: 'always', title: 'Friends and squad always get it' });
      const b = make('button', { type: 'button', className: 'key' }); b.onclick = () => flip(net, key); return b;
    });
    rows[key] = { mine, cells }; return make('div', { className: 'grid' }, make('div', {}, make('b', { textContent: WHAT[key][0] }), mine), ...cells);
  }));
  $('sums').replaceChildren(make('span'), ...NETS.map(() => make('div', {}, make('span'), make('b'))));
}
// The player's own values, whether anybody gets them or not.
function own(key) {
  if (key === 'intent') return intentText(s.intent) || 'None set'; const m = s.now?.mine; if (!m || !s.now.game) return '';
  const c = m.condition, craft = c?.craft ?? {}, some = (label, v) => v === undefined || v === null ? [] : [`${label} ${v}`];
  return {
    handle: m.handle && `${m.handle}, as in the game`, ship: m.ship ? [m.ship, m.status].filter(Boolean).join(', ') : m.status && start(m.status), place: near(m.place),
    condition: start([...some('health', c?.hp), ...some('hull', craft.hull), ...(craft.shields?.length ? [`shields ${mean(craft.shields)}`] : [])].join(', ')),
    flight: [m.speed !== null && `${m.speed} m/s`, craft.decoys !== undefined && several(craft.decoys, 'decoy', 'decoys')].filter(Boolean).join(', ')
  }[key] || '';
}
const mean = (all) => Math.round(all.reduce((a, b) => a + b) / all.length);
function table() {
  const up = on(), folded = up && s.fold && !s.broad;
  $('fold').hidden = !up; write($('fold'), s.fold ? 'Change' : 'Fold'); $('fold').ariaExpanded = !folded; $('rows').hidden = folded; $('sums').hidden = !folded;
  for (const key of ORDER) {
    const { mine, cells } = rows[key], silent = key === 'condition' && NETS.some((net) => ALLOWED[net].includes(key) && !cols[net].want[key]);
    write(mine, silent ? 'Off: they cannot see that you need help' : own(key) || WHAT[key][2]); mine.title = silent ? 'Without it, nobody there sees that you are down or under fire' : mine.textContent;
    NETS.forEach((net, i) => {
      if (!ALLOWED[net].includes(key)) return;
      if (key === ALWAYS) { const out = goesOut(net, key); write(cells[i], out ? 'Sending' : 'Always'); cells[i].classList.toggle('out', out); return; }
      const c = cols[net], b = cells[i], yes = !!c.want[key], out = goesOut(net, key), wait = yes && !out && (late(net).includes(key) || more().includes(net));
      write(b, out ? 'Sending' : wait ? 'Waits' : yes ? 'Ready' : 'Off'); b.className = 'key' + (out ? ' out' : wait ? ' wait' : yes ? ' main' : ''); b.ariaPressed = yes; b.ariaLabel = `${words(net, key)}: ${b.textContent}`;
    });
  }
  write($('sums').firstChild, 'Right now'); const heads = $('home').querySelectorAll('.head h3 i'), HOW = { live: 'They can see you', wait: 'Connecting, or waiting', down: 'Server not responding', off: 'Off' };
  NETS.forEach((net, i) => {
    const [gets, waits] = $('sums').children[i + 1].children, c = cols[net], how = live(c) ? 'live' : !runs(c) ? 'off' : c.down ? 'down' : 'wait', out = ALLOWED[net].filter((key) => goesOut(net, key) && (key !== 'intent' || s.intent)).map((key) => WHAT[key][1]), wait = late(net).map((key) => WHAT[key][1]);
    mark(heads[i], how); heads[i].className = how; heads[i].title = HOW[how];
    gets.className = live(c) ? 'goes' : ''; write(gets, live(c) ? out.length ? start(out.join(', ')) : 'Only the callsign' : 'Nothing'); write(waits, more().includes(net) ? 'Waits for Refresh' : wait.length ? 'Waits: ' + wait.join(', ') : '');
  });
}
$('fold').onclick = () => { s.fold = !s.fold; Sound.play('relay', .4); render(); };

// ---- incoming

const WHY = { 'incoming missile': 'Missile incoming', 'incoming fire': 'Under fire', 'taking damage': 'Taking damage' };
const age = (m) => m.age_s + Math.floor((performance.now() - s.toldAt) / 1000);
const trouble = (m) => m.lost ? '' : WHY[m.condition?.alert] ?? { downed: 'Down', dead: 'Dead' }[m.status] ?? '';
const bar = (m) => { const c = m.condition; return !c || m.lost ? null : c.craft?.hull !== undefined ? ['Hull', c.craft.hull] : c.hp !== undefined ? ['Health', c.hp] : null; };
// "Stanton > Crusader > Yela" is long: the nearest comes first, and what does not fit is not needed.
const near = (place) => [...new Set((place ?? '').split(' > ').reverse())].slice(0, 2).join(', ');
const where = (m) => m.lost ? `No signal for ${ago(age(m))}` : [trouble(m), near(m.place)].filter(Boolean).join(', ') || [m.ship, m.status].filter(Boolean).map((t, i) => i ? t : start(t)).join(', ') || (m.handle || bar(m) ? 'Shares no place' : 'Sends only the callsign');
// Everybody on the server is shown, and who cannot be met right now is marked. Only strangers say no more than that.
const elsewhere = (m) => m.lost || m.absent ? '' : m.shard === 'different' ? 'Different shard' : !m.shard && s.now?.shard && !m.friend && !m.group && !s.demo ? 'Not on a shard' : '';
// From place to place, so it is never exact. Only for who is on the same shard and in the same system.
const distance = (m) => m.near ? 'Near' : typeof m.distance_gm === 'number' ? `${m.distance_gm.toFixed(1)} Gm` : '', DISTANCE = 'Distance between your place and theirs. 1 Gm is 1 million km, and less counts as near';
const inColumn = (net) => s.contacts.filter((m) => net === 'iff' ? m.friend : net === 'tacnet' ? m.group : !m.friend && !m.group && m.nets.includes('stations'))
  .sort((a, b) => !!a.lost - !!b.lost || !!trouble(b) - !!trouble(a) || !!elsewhere(a) - !!elsewhere(b) || a.name.localeCompare(b.name));
const meter = (n) => { const i = make('i', { className: n < 50 ? 'low' : '' }); i.style.width = n + '%'; return make('span', { className: 'seg' }, i); };
// What a wide window has room for.
function detail(m) {
  const c = m.condition, k = c?.craft, shields = k?.shields?.length && Math.round(k.shields.reduce((sum, n) => sum + n, 0) / k.shields.length), bars = [['Hull', k?.hull], ['Shields', shields], ['Health', k?.hull === undefined || c.hp < 100 ? c?.hp : null]].filter(([, n]) => typeof n === 'number'), what = start([m.ship, m.status].filter(Boolean).join(', '));
  const rest = [c?.role && c.role !== 'unknown' && start(c.role), k?.mode, k?.hydrogen !== undefined && `Hydrogen ${k.hydrogen} %`, k?.quantum !== undefined && `Quantum ${k.quantum} %`, k?.decoys !== undefined && `${k.decoys} decoys`].filter(Boolean).join(', '), jump = k?.destination && `Jumps to ${near(k.destination)}${k.eta_s ? `, in ${span(k.eta_s)}` : ''}`, lights = k?.warnings?.length && `Warning lights: ${k.warnings.join(', ')}`;
  return [...(bars.length ? [make('div', { className: 'bars' }, ...bars.map(([label, n]) => make('span', {}, label, meter(n), make('b', { textContent: n }))))] : []), ...[what, rest, lights, jump].filter(Boolean).map((text) => make('p', { className: 'all', textContent: text }))];
}
// The rows stay the same elements, so that the list keeps its place while news come in.
function fill(list, all, net) {
  const ask = net === 'stations' && !s.demo;
  const known = list.known ??= new Map();
  for (const [id, r] of known) if (!all.some((m) => m.id === id)) { r.remove(); known.delete(id); }
  all.forEach((m, i) => {
    let r = known.get(m.id); if (!r) known.set(m.id, r = make('div'));
    if (list.children[i] !== r) list.insertBefore(r, list.children[i] ?? null);
    const why = trouble(m), at = where(m), away = distance(m), far = elsewhere(m), b = bar(m), up = plain(m.intent), risk = m.friend && may(m.friend_name).some((right) => right !== 'off'), key = JSON.stringify([m.name, why, at, away, far, b, m.note, m.lost, s.less, risk, up, s.broad && !s.less && m, ask && !m.lost && (s.duos.get(m.id)?.step ?? 'none')]); if (r.key === key) return; r.key = key;
    r.className = 'person' + (why ? ' alert' : '') + (m.lost ? ' lost' : '') + (far ? ' far' : '');
    r.replaceChildren(make('div', { className: 'top' }, nameKey(r, m, net, far), ...(up && s.less ? [make('span', { className: 'says', title: intentText(up) }, icon(intentIcon(up)))] : []), ...(s.less && m.lost ? [make('span', { textContent: 'No signal' })] : []), ...(b && (s.less || !s.broad) ? [...(s.less ? [] : [make('span', { textContent: b[0] })]), Object.assign(meter(b[1]), { title: `${b[0]} ${b[1]}` })] : [])), ...(far ? [make('p', { className: 'shard', textContent: far })] : []),
      ...(ask && !m.lost && s.duos.has(m.id) && s.duos.get(m.id).step !== 'over' ? [askKey(r, m)] : []),
      ...(up ? [make('p', { className: 'says', title: intentText(up) }, icon(intentIcon(up)), make('span', { textContent: intentText(up) }))] : []), ...(s.broad && !s.less && !m.lost ? detail(m) : []), make('p', { className: 'at' }, make('span', { textContent: at, title: at }), ...(away ? [make('b', { textContent: away, title: DISTANCE })] : [])), ...(risk ? [make('p', { className: 'note', textContent: 'May use your controls' })] : []), ...(m.note ? [make('p', { className: 'note', textContent: m.note })] : []));
  });
}
const DUO = { wants: 'Answer squad request', invites: 'Answer squad invitation', asked: 'Squad request sent' }, WAITS = ['wants', 'invites'];
// Only while there is a request with this stranger. It stays the same element, so that no click is lost.
function askKey(r, m) {
  const step = s.duos.get(m.id)?.step, b = r.ask ??= make('button', { type: 'button' }); b.onclick = () => openDuo(m.id, m.name);
  b.className = 'key ask' + (WAITS.includes(step) ? ' wait' : ''); b.textContent = DUO[step] ?? 'Joining the squad'; return b;
}
// The name opens the menu. This one stays the same element, too.
function nameKey(r, m, net, far) {
  const b = r.who ??= make('button', { type: 'button', className: 'who', ariaHasPopup: 'menu' }, make('b')); write(b.firstChild, m.name); b.title = far ? `${m.name}: ${far.toLowerCase()}` : m.name; b.ariaExpanded = s.menu?.from === b;
  b.onclick = () => s.menu?.from === b ? closeMenu() : openMenu(m.id, net, b); r.oncontextmenu = (e) => { e.preventDefault(); openMenu(m.id, net, b); }; return b;
}

// ---- the menu of a name

// What can be done with this one now: the label, what it does, and why not.
function deeds(m, net) {
  const all = [], tac = cols.tacnet, step = s.duos.get(m.id)?.step; if (s.demo) return [['Show what they send', () => showOne(m, net)]];
  if (net === 'stations') all.push([DUO[step] ?? (step && step !== 'over' ? 'Joining the squad' : 'Form a squad'), () => openDuo(m.id, m.name), m.lost && 'No signal right now.']);
  if (net === 'iff' && !m.group) all.push(['Invite to squad', () => sheet('code-sheet'), !(s.door && runs(tac)) && 'Start or join a squad first.']);
  if (net !== 'iff' && !m.friend && s.possible) all.push(net === 'tacnet' ? ['Add friend', () => tell('ally', { id: m.id }), m.lost ? 'No signal right now.' : s.ally ? 'One friend request at a time.' : tac.state !== 'live' && 'Your uplink to the squad is not on.'] : ['Add friend', () => { $('add').onclick(); $('their-name').value = m.name.slice(0, 24); }]);
  if (m.friend_name) all.push(['Custom values', () => tune(m)]);
  return [...all, ['Show what they send', () => showOne(m, net)]];
}
function showOne(m, net) { adv.open = `${net} ${net === 'iff' ? m.friend_name ?? m.id : m.id}`; adv.group = ''; screen('people'); adv.known.get(adv.open)?.e.scrollIntoView({ block: 'nearest' }); }
// What this friend alone gets, in Advanced. It only leads there and changes nothing.
function tune(m) { showOne(m, 'iff'); const give = adv.known.get(adv.open)?.give; give?.scrollIntoView({ block: 'start' }); give?.querySelector('[data-id=own]')?.focus({ preventScroll: true }); }
function openMenu(id, net, from) { closeMenu(); s.menu = { id, net, from, key: '' }; from.ariaExpanded = true; $('menu').hidden = false; Sound.play('relay', .4); drawMenu(); $('menu').querySelector('button:not(:disabled)')?.focus({ preventScroll: true }); }
function drawMenu() {
  const { id, net, from, key } = s.menu ?? {}, menu = $('menu'); if (!from) return; const m = inColumn(net).find((one) => one.id === id); if (!m || !from.isConnected || s.screen !== 'home' || s.sheets.length) return closeMenu();
  const all = deeds(m, net), now = JSON.stringify([m.name, all.map(([label, , no]) => [label, no || ''])]);
  if (now !== key) {
    const at = [...menu.querySelectorAll('button')].indexOf(document.activeElement); s.menu.key = now; menu.ariaLabel = m.name;
    menu.replaceChildren(...all.flatMap(([label, act, no]) => [make('button', { type: 'button', className: 'key', role: 'menuitem', textContent: label, disabled: !!no, onclick: () => { closeMenu(); Sound.play('relay', .5); act(); } }), ...(no ? [make('small', { textContent: no })] : [])])); if (at >= 0) menu.querySelectorAll('button')[at]?.focus({ preventScroll: true });
  }
  const box = from.getBoundingClientRect(), up = box.bottom + menu.offsetHeight + 8 > innerHeight; menu.style.left = Math.max(8, Math.min(box.left, innerWidth - menu.offsetWidth - 10)) + 'px'; menu.style.top = Math.max(8, up ? box.top - menu.offsetHeight - 4 : box.bottom + 4) + 'px';
}
function closeMenu() { const { from } = s.menu ?? {}; if (!from) return; const inside = $('menu').contains(document.activeElement); s.menu = null; from.ariaExpanded = false; $('menu').hidden = true; if (inside) from.focus({ preventScroll: true }); }
$('menu').onkeydown = (e) => { const all = [...$('menu').querySelectorAll('button:not(:disabled)')], at = all.indexOf(document.activeElement), to = { ArrowDown: (at + 1) % all.length, ArrowUp: (at || all.length) - 1, Home: 0, End: all.length - 1 }[e.key]; if (to !== undefined) { e.preventDefault(); all[to].focus(); } };
document.addEventListener('pointerdown', (e) => { if (!$('menu').contains(e.target) && !s.menu?.from.contains(e.target)) closeMenu(); }, true);
document.addEventListener('keydown', (e) => { if (e.key === 'Escape' && s.menu) { e.preventDefault(); e.stopImmediatePropagation(); closeMenu(); } }, true);
document.addEventListener('focusin', (e) => { if (!$('menu').contains(e.target) && !s.menu?.from.contains(e.target)) closeMenu(); });
document.addEventListener('scroll', (e) => { if (!$('menu').contains(e.target)) closeMenu(); }, true); addEventListener('resize', closeMenu);

function lists() {
  const up = on() || s.demo, heads = $('there').querySelectorAll('b'), sections = $('lists').querySelectorAll('section'), { tacnet: squad, stations: around } = s.nets, tac = cols.tacnet;
  const folk = Object.fromEntries(NETS.map((net) => [net, up ? inColumn(net) : []])), here = (net) => folk[net].filter((m) => !m.lost).length, extra = {};
  NETS.forEach((net, i) => fill(sections[i].querySelector('.list'), folk[net], net));
  // Who says nothing can read along, so they count as well.
  const quiet = squad?.silent ?? 0, away = squad?.away ?? 0, close = s.now?.shard || s.demo ? folk.stations.filter((m) => m.shard === 'same' && !m.lost).length : null, tuned = around?.silent ?? 0, muted = around?.muted ?? 0, member = tac.due || runs(tac);
  write(heads[0], !s.friends.length && !s.demo ? 'No friends yet' : up ? `${here('iff')} here` : ''); write(heads[1], !member && !s.demo ? 'No squad' : up ? `${here('tacnet') + quiet} here` : ''); write(heads[2], up ? `${here('stations') + tuned + muted} here` : '');
  if (s.broad) NETS.forEach((net, i) => { const text = heads[i].textContent; write(heads[i], !text ? WHO[net] : text.startsWith('No ') ? text : `${WHO[net]}: ${text}`); });
  const others = s.friends.filter((name) => s.gives.get(name));
  extra.iff = cols.iff.skip && on() ? 'Not sending to friends.' : others.length ? `${listed(others)} ${others.length > 1 ? 'have' : 'has'} custom settings.` : '';
  extra.tacnet = [quiet && `${quiet} silent, but can see you.`, away && `${away} disconnected.`, tac.skip && on() && 'Not sending to the squad.'].filter(Boolean).join(' ');
  extra.stations = [close !== null && folk.stations.length && `${close} on your shard.`, tuned && `${tuned} listening silently.`, muted && `${muted} muted.`].filter(Boolean).join(' ');
  NETS.forEach((net, i) => write(sections[i].querySelector('.extra'), extra[net]));
  const none = (id, net, text) => { $(id).hidden = folk[net].length > 0; if (text) write($(id).querySelector('p'), text); };
  none('no-friends', 'iff', !s.friends.length ? 'Friends see you on every shard.' : up ? 'No friends online.' : `${several(s.friends.length, 'friend', 'friends')}. Start to see who is online.`);
  const wrong = s.squadProblem || tac.problem && on() && 'You are not in this squad.'; $('no-squad').hidden = folk.tacnet.length > 0; $('join').hidden = member; $('squad-says').className = wrong ? 'bad' : '';
  write($('squad-says'), wrong || (!member ? 'Enter a code to join a squad.' : runs(tac) ? tac.state === 'going' ? 'Connecting to the squad.' : 'Only you so far. Share the code.' : tac.back ? 'Your place is kept for 5 minutes.' : `${start(squadName())} ${tac.starts ? 'starts' : 'takes you in'} ${on() ? 'with Refresh' : 'once you start'}.`));
  none('no-strangers', 'stations', !up ? 'While the uplink is on, everybody on this server who listens sees your callsign.' : 'Nobody else here yet.');
  $('squad').hidden = !member; write($('squad'), s.door ? 'Squad code' : 'Leave squad'); $('add').className = 'key wide' + (s.friends.length || !s.possible ? '' : ' main'); $('add').hidden = !s.possible;
  write($('callsigns'), s.nocallsigns ? 'Show callsigns' : 'Hide callsigns'); $('callsigns').hidden = !up;
  const help = [...new Map([...folk.tacnet, ...folk.iff].filter(trouble).map((m) => [m.id, m])).values()], key = JSON.stringify(help.map((m) => [m.name, where(m), distance(m), elsewhere(m)]));
  if (key !== s.help) { s.help = key; $('help').replaceChildren(...help.map((m) => make('b', { textContent: `${m.name}: ${where(m)}${elsewhere(m) ? ', different shard' : distance(m) && `, ${m.near ? 'near you' : distance(m)}`}` }))); }
  write($('self-name'), s.callsign); $('self-name').title = s.callsign; mark($('mine').firstElementChild, intentIcon(s.intent)); write($('mine').lastElementChild, intentText(s.intent) || 'Set a status'); $('mine').title = intentText(s.intent) || 'Set what you are looking for'; write($('less'), s.less ? 'More detail' : 'Less detail'); body.dataset.less = s.less ? 'yes' : 'no'; $('demo-line').hidden = !s.demo;
}
$('less').onclick = () => { s.less = !s.less; Sound.play('relay', .4); tell('less', { on: s.less }); render(); };
$('advanced').onclick = () => { Sound.play('relay', .5); screen('people'); };
$('callsigns').onclick = () => { s.nocallsigns = !s.nocallsigns; Sound.play('relay', .4); tell('callsigns', { on: !s.nocallsigns }); render(); };
$('demo-off').onclick = () => tell('demo', { on: false, cast: null });

// ---- the squad

// A typed code gets its capitals and its dash. A pasted invite, which has a dot, stays as it is.
function asCode(field) {
  if (field.value.includes('.')) { field.value = field.value.trim(); return; }
  const at = field.selectionStart, end = at === field.value.length, plain = field.value.toUpperCase().replace(/[^A-Z0-9]/g, '').slice(0, 9), text = plain.length > 5 ? plain.slice(0, 5) + '-' + plain.slice(5) : plain;
  if (text !== field.value) { field.value = text; if (!end) field.setSelectionRange(at, at); }
}
const whole = (code) => code.includes('.') || code.length === 10;
// The squad of an invite can be on another server. Then the one here goes on, so the program says what changes.
function squad(code) { s.squadProblem = ''; if (code.includes('.')) { tell('squad', { code }); return render(); } const c = cols.tacnet; Object.assign(c, { due: true, terms: null, problem: '', back: false, skip: false, starts: !code, squad: '' }); tell('squad', { code }); render(); }
function leaveSquad() { Object.assign(cols.tacnet, { due: false, terms: null, back: false, problem: '', squad: '' }); s.squadProblem = ''; tell('leave', { net: 'tacnet' }); }
$('squad-code').oninput = () => { asCode($('squad-code')); s.squadProblem = ''; render(); };
$('join').onsubmit = (e) => {
  e.preventDefault(); const code = $('squad-code').value; Sound.play('relay', .6);
  if (!whole(code)) { s.squadProblem = code ? 'A code has nine characters, like K7M2Q-83TF.' : 'Type the code first.'; return render(); }
  $('squad-code').value = ''; squad(code);
};
$('new-squad').onclick = () => { Sound.play('relay', .6); $('squad-code').value = ''; squad(''); };
$('squad').onclick = () => { Sound.play('relay', .5); if (s.door) sheet('code-sheet'); else { leaveSquad(); render(); } };
$('big-code').onclick = () => { s.shown = !s.shown; render(); };
$('copy-code').onclick = () => copy($('copy-code'), s.door?.code ?? ''); $('copy-invite').onclick = () => copy($('copy-invite'), s.door?.invite ?? '');
twice($('new-code'), 'Really new?', () => tell('newcode')); twice($('leave'), 'Really leave?', () => { shut(); leaveSquad(); say('You left the squad.'); });
// The program says who came by the callsign, and for friends by the player's name for them too.
const came = (m) => [m.name, m.callsign, `Your friend ${m.name}`, `${m.callsign} (your friend ${m.name})`].map((name) => s.came.get(name)).find(Boolean);
function drawSquad() {
  const { door } = s; if (!s.sheets.includes('code-sheet')) { s.shown = false; return; } if (!door) return shut('code-sheet');
  // The first five only name the squad. The last four are the secret.
  write($('big-code'), door.closed || !door.code ? 'closed' : s.shown ? door.code : door.code.slice(0, 6) + '••••'); $('big-code').ariaLabel = s.shown ? `Squad code ${door.code}. Hide it` : 'Show the squad code';
  $('copy-code').disabled = door.closed || !door.code; $('copy-invite').disabled = door.closed || !door.invite;
  write($('code-says'), door.closed ? 'Too many wrong codes. Make a new code to let people join.' : 'Share the code, or the invite, which includes the server. The code changes when somebody leaves. Click it to show it.');
  const lead = !!s.nets.tacnet?.lead, quiet = s.nets.tacnet?.silent ?? 0, all = inColumn('tacnet').sort((a, b) => (came(b) ?? 0) - (came(a) ?? 0));
  const key = JSON.stringify([all.map((m) => [m.id, m.name, m.lead, !!came(m)]), lead, quiet]), since = (m) => m.lead ? 'Leads the squad' : came(m) ? `Came in ${ago(Math.floor((performance.now() - came(m)) / 1000))} ago` : 'Was here before you';
  if (key !== s.crewKey) {
    s.crewKey = key; const out = (what, ask) => { const b = make('button', { type: 'button', className: 'key', textContent: 'Remove', hidden: !lead }); twice(b, 'Really?', () => tell(what, ask)); return b; };
    $('members').replaceChildren(...all.map((m) => make('div', { className: 'row' }, make('div', {}, make('b', { textContent: m.name }), make('p')), out('remove', { id: m.id }))),
      ...(quiet ? [make('div', { className: 'row' }, make('div', {}, make('b', { textContent: `${quiet} more, silent` }), make('p', { textContent: 'Can see you' })), out('silent', {}))] : []));
  }
  all.forEach((m, i) => write($('members').children[i].querySelector('p'), since(m))); // without new rows, so that a question stays
  write($('lead'), lead ? 'You are the leader. Only you can remove members.' : 'The longest-serving member leads and can remove others.');
}

// ---- friends

$('add').onclick = () => { Sound.play('relay', .5); write($('friend-problem'), ''); sheet('friend-sheet'); $('their-code').focus(); };
$('copy-mine').onclick = () => copy($('copy-mine'), s.mine ?? '');
$('befriend').onsubmit = (e) => { e.preventDefault(); s.adding = true; tell('befriend', { name: $('their-name').value, code: $('their-code').value }); };
function askable() {
  const all = cols.tacnet.state === 'live' ? inColumn('tacnet').filter((m) => !m.friend && !m.lost) : [], key = JSON.stringify([all.map((m) => [m.id, m.name]), !!s.ally]); $('or-squad').hidden = !all.length || !s.possible; if (key === s.askKey) return; s.askKey = key;
  $('askable').replaceChildren(...all.map((m) => make('div', { className: 'row' }, make('b', { textContent: m.name, title: m.name }), make('button', { type: 'button', className: 'key', title: `Ask ${m.name}`, textContent: `Ask ${m.name}`, disabled: !!s.ally, onclick: () => { Sound.play('relay', .6); tell('ally', { id: m.id }); } }))));
}
const ALLY = {
  asked: ['Asked {}', 'Waiting for their answer.', null, 'Call off'], wants: ['{} wants to be friends', 'Friends recognise each other everywhere, and see what you give to friends.', 'Accept', 'No'],
  compare: ['{} wants it too', 'Compare this number by voice.', 'It is the same', 'It is different'], waiting: ['{} wants it too', 'Waiting for them to confirm.', null, 'Call off'],
  done: ['{} is your friend now', 'From now on you see each other on every shard.', 'Close', null], over: ['Not friends', '', 'Close', null]
};
function ally(m) {
  const before = s.ally; s.ally = m; if (here !== front) { if (m) { m.name ||= before?.name; m.number ??= before?.number; } return; } if (!m) return shut('number-sheet');
  const [title, text, yes, no] = ALLY[m.step], name = m.name || before?.name || 'Somebody'; s.ally.name = name; s.ally.number ??= before?.number;
  write($('number-title'), title.replace('{}', name)); write($('number-text'), m.text || text); const asks = m.step === 'compare' || m.step === 'waiting'; write($('number'), asks ? s.ally.number ?? '' : ''); $('number-note').hidden = m.step !== 'compare';
  // The keys rest for a moment, so that a double click never answers the next question too.
  for (const [b, says] of [[$('number-yes'), yes], [$('number-no'), no]]) { b.hidden = !says; b.textContent = says ?? ''; b.disabled = true; } clearTimeout(s.rest); s.rest = setTimeout(() => { $('number-yes').disabled = $('number-no').disabled = false; }, 700);
  if (!s.sheets.includes('number-sheet')) sheet('number-sheet');
}
$('number-yes').onclick = () => { if (s.ally.step === 'done' || s.ally.step === 'over') { ally(null); shut('friend-sheet'); render(); } else tell('answer', { id: s.ally.id, yes: true, number: s.ally.number || null }); };
$('number-no').onclick = () => tell('answer', { id: s.ally.id, yes: false, number: null });

// ---- a squad with a stranger

// Who asks says their in-game name first, and who says yes says theirs. So both hold a key, under what the other one gets.
// The program sends it only then. With the yes, the squad's code comes by itself.
const asking = () => [...s.duos.values()].filter((d) => WAITS.includes(d.step)), busyDuo = () => [...s.duos.values()].some((d) => ['asked', 'agreed', 'said'].includes(d.step));
function openDuo(id, name) { s.duo = { id, name, bring: true }; Sound.play('relay', .5); sheet('duo'); }
function askDuo() {
  const { id, name } = s.duo ?? {}, d = s.duos.get(id), m = inColumn('stations').find((one) => one.id === id && !one.lost), tac = cols.tacnet, mine = s.now?.mine?.handle ?? '', called = d?.name || m?.name || name, theirs = d?.handle;
  const line = (who, ...what) => [who, what], yours = [make('em', { textContent: mine }), ', your in-game name'], get = ['Everybody in the squad gets ', gets('tacnet'), '.'], member = tac.due || runs(tac), own = runs(tac) ? 'your squad' : tac.squad ? squadName() : 'a new squad';
  const crowd = runs(tac) && (inColumn('tacnet').some((one) => !one.lost) || s.contacts.some((one) => one.group && !one.lost) || !!s.nets.tacnet?.silent), choice = d?.step === 'wants' && runs(tac) && !!s.door, bring = choice && s.duo.bring;
  const leave = member && (crowd || !choice && d?.step !== 'invites') ? [make('em', { textContent: 'You leave your current squad.' })] : [];
  const lacks = !mine ? 'The game has not said your in-game name yet. Join a server in the game first.' : !live(cols.stations) ? 'Your uplink to strangers is not on right now.' : '';
  if (bring) return {
    title: `${called} wants to form a squad`, text: '', go: 'Hold to invite', no: 'No', wish: 'bring', choice, bring, lacks: lacks || (busyDuo() ? 'One request at a time.' : ''),
    lines: [line('In the game', make('b', { textContent: theirs }), '. This cannot be verified.'), line('They see now', ...yours, '.'), line('They join', 'Your squad, once they confirm it.'), line('Your squad gets', ...get.slice(1).map((t, i) => i ? t : start(t)))],
    note: lacks || (busyDuo() ? 'One request at a time.' : 'You keep your squad. If you decline, they are not notified.')
  };
  if (d?.step === 'invites') return {
    title: `${called} invites you to their squad`, text: 'They already have a squad and want you to join it.', go: 'Hold to join', no: 'No', wish: 'yes', lacks,
    lines: [line('In the game', make('b', { textContent: theirs }), '. This cannot be verified.'), line('If you join', 'Everybody in their squad sees ', ...yours, '.'), ...(leave.length ? [line('Your squad', ...leave)] : []), line('Your squad gets', ...get.slice(1).map((t, i) => i ? t : start(t)))],
    note: lacks || 'If you decline, they are not notified.'
  };
  if (d?.step === 'wants') return {
    choice, bring, title: `${called} wants to form a squad`, text: '', go: 'Hold to accept', no: 'No', wish: 'yes', lacks,
    lines: [line('In the game', make('b', { textContent: theirs }), '. This cannot be verified.'), line('If you accept', 'They see ', ...yours, ' now, and so does their squad.'), line('You join', leave.length ? 'Their squad. ' : 'Their squad.', ...leave), line('Your squad gets', ...get.slice(1).map((t, i) => i ? t : start(t)))],
    note: lacks || 'If you decline, they are not notified.'
  };
  if (!d || d.step === 'over') return {
    title: `Form a squad with ${called}`, text: d?.text ?? '', go: 'Hold to ask', no: '', wish: 'ask', lacks: lacks || (!m ? `${called} is no longer here.` : busyDuo() ? 'One request at a time.' : ''),
    lines: [line('They see now', ...yours, ', even if they decline.'), line('If they accept', `You see theirs, and they join ${own}.`), line('Your squad gets', start(gets('tacnet')) + '.')],
    note: lacks || (!m ? `${called} is no longer here.` : busyDuo() ? 'One request at a time.' : runs(tac) ? 'Squad members always see each other\'s in-game names.' : `This also starts ${own}. Squad members always see each other\'s in-game names.`)
  };
  const wait = { asked: ['Asked ' + called, 'They see your in-game name. They have 2 minutes to answer.', 'Call off'], said: [`Joining ${called}`, `${theirs} can see your in-game name now. Waiting for the squad code.`, 'Call off'], agreed: [`${called} said yes`, `Their in-game name is ${theirs}. They get the code when your squad is ready.`, 'Call off'], sent: [`${called} said yes`, `Their in-game name is ${theirs}. They are joining your squad.`, ''] }[d.step];
  return { title: wait[0], text: wait[1], lines: [], note: '', go: '', no: wait[2], wish: 'off', lacks: '' };
}
function drawDuo() {
  if (!s.sheets.includes('duo')) return; if (!s.duo) return shut('duo');
  const now = askDuo(), key = JSON.stringify([s.duo.id, now], (_, v) => v instanceof Node ? v.textContent : v); $('duo-go').hidden = !now.go; $('duo-go').disabled = !!now.lacks; $('duo-no').hidden = !now.no;
  if (key === s.duoKey) return; s.duoKey = key; s.duoAt = performance.now(); write($('duo-title'), now.title); write($('duo-text'), now.text); write($('duo-note'), now.note); $('duo-note').className = now.lacks ? 'bad' : ''; write($('duo-go').lastElementChild, now.go); write($('duo-no'), now.no);
  $('duo-choice').hidden = !now.choice; $('duo-yours').ariaPressed = !!now.bring; $('duo-theirs').ariaPressed = !now.bring;
  $('duo-lines').replaceChildren(...now.lines.map(([who, what]) => make('div', {}, make('b', { textContent: who }), make('p', {}, ...what)))); $('duo-lines').hidden = !now.lines.length;
}
// To what the hold agrees: if any of it changes, the hold ends.
slow($('duo-go'), () => $('duo-go').disabled || $('duo-go').hidden || !s.duo ? '' : s.duoKey, () => {
  const { id } = s.duo, { wish } = askDuo(), tac = cols.tacnet; tell('overture', { id, wish }); Sound.play('relay', 1);
  if (wish === 'bring') return;
  if (wish === 'yes') s.joins = { from: id, choice: { ...tac.want } };
  else if (!runs(tac)) { if (tac.due && tac.terms !== null) begin(['tacnet']); else { s.joins = { from: null, choice: { ...tac.want } }; squad(''); } }
}, { seconds: LONG, sound: true });
for (const [key, bring] of [['yours', true], ['theirs', false]]) $(`duo-${key}`).onclick = () => { if (!s.duo) return; s.duo.bring = bring; Sound.play('relay', .4); drawDuo(); };
$('duo-no').onclick = () => { if (!s.duo || performance.now() - s.duoAt < 500) return; const d = s.duos.get(s.duo.id); tell('overture', { id: s.duo.id, wish: WAITS.includes(d?.step) ? 'no' : 'off' }); Sound.play('release', .6); shut('duo'); render(); };
// The hold was for a squad with just this choice. Anything else waits for a click, as always.
function joined(m) {
  const j = s.joins; if (!j || m.net !== 'tacnet' || (j.from === null ? !m.starts : !j.code || m.squad !== j.code.slice(0, 5))) return; s.joins = null;
  if (ALLOWED.tacnet.some((key) => m.choice[key] && !j.choice[key])) return; tell('hold', { on: true }); begin(['tacnet']); tell('hold', { on: false });
}
function overture(m) {
  const before = s.duos.get(m.id), name = m.name || before?.name || 'Somebody', d = { ...before, ...m, name, handle: m.handle ?? before?.handle }; s.duos.set(m.id, d);
  if (m.step === 'wants') { Sound.play('here', .8); say(`${name} wants to form a squad with you. Answer them under Strangers.`); }
  else if (m.step === 'invites') { Sound.play('here', .8); say(`${name} invites you to their squad. Answer them under Strangers.`); }
  else if (m.step === 'agreed') { Sound.play('here', .8); say(`${name} said yes. Their in-game name is ${d.handle}.`); }
  else if (m.step === 'sent') { setTimeout(() => { s.duos.delete(m.id); if (s.duo?.id === m.id) shut('duo'); render(); }, 4000); }
  else if (m.step === 'code') { s.duos.delete(m.id); if (s.duo?.id === m.id) shut('duo'); if (s.joins?.from === m.id) { s.joins.code = m.code; squad(m.code); say(`You join the squad of ${d.handle}.`); } }
  else if (m.step === 'over') {
    if (s.joins?.from === m.id) s.joins = null; if (!m.text) { s.duos.delete(m.id); return; }
    if (before && s.duo?.id !== m.id) { s.duos.delete(m.id); say(WAITS.includes(before.step) ? `${name} withdrew the squad request.` : `No squad with ${name}. ${m.text}`); } else if (WAITS.includes(before?.step)) { s.duos.delete(m.id); shut('duo'); say(`${name}: ${m.text}`); }
  }
}

// ---- what the player agrees to

const gets = (net) => listed(['your callsign', ...ALLOWED[net].filter((key) => cols[net].want[key]).map((key) => WHAT[key][1])]);
function readAll() {
  const line = (who, ...what) => make('div', {}, make('b', { textContent: who }), make('p', {}, ...what)), others = s.friends.filter((name) => s.gives.get(name)), risky = s.friends.filter((name) => may(name).some((right) => right !== 'off')), tac = cols.tacnet, money = cols.iff.want.money;
  $('agree-lines').replaceChildren(
    ...(s.friends.length ? [line('Friends', `Only those you added and who added you. They get ${gets('iff')}.`, ...(others.length ? [' ', make('b', { textContent: listed(others) }), ` ${others.length > 1 ? 'have' : 'has'} custom settings instead.`] : []))] : []),
    ...(tac.due || runs(tac) ? [line('Squad', `Everybody with your squad code. They get ${gets('tacnet')}.`)] : []),
    line('Strangers', make('em', { textContent: 'Everybody who listens on this server, on any shard. They always get your callsign.' }), cols.stations.want.place ? ' They also get your place, and can use it to find and hunt you.' : '', cols.stations.want.intent ? ' They also get your status, if you set one.' : '', cols.stations.want.place || cols.stations.want.intent ? '' : ' They get nothing else.', ' You see how many listen.'),
    line('Everyone', 'They also see whether you are on their shard, but not which one it is.'),
    line('How often', 'On every change, at most twice a second, and at least every 15 seconds.'),
    line('The server', `${here.name === bare(here.address) ? here.name : `${here.name} (${bare(here.address)})`} forwards it, encrypted. It sees when you send, your IP address and who is in a squad together. It stores nothing on disk.`),
    ...(risky.length ? [line('High risk', make('em', { textContent: `${listed(risky)} may use controls in your game.` }), ' See Advanced for which.')] : []),
    ...(control?.on ? [line('This PC', "If you start with the mouse, apps with the API key can restart the uplink until you close Verseband. You hear a sound when they do. If you stop it here, they cannot restart it.")] : []),
    line('Never', `${money ? 'Contracts' : 'Money and CrimeStat, contracts'}, cargo, or your telemetry passphrase.${others.length ? ' For friends with custom settings, see Advanced.' : ''}`),
    line('To stop', 'Click Stop or close the window. Removing something applies at once, adding something needs Refresh. If the game returns within 2 minutes, the uplink resumes.'));
  $('agree-list').hidden = true; $('show-list').textContent = 'Show the list'; sheet('agree');
}
$('show-list').onclick = () => {
  const hide = !$('agree-list').hidden; $('agree-list').hidden = hide; $('show-list').textContent = hide ? 'Show the list' : 'Hide the list'; if (hide) return;
  $('agree-list').replaceChildren(...NETS.filter((net) => cols[net].text.length).flatMap((net) => [make('h2', { textContent: WHO[net] }), ...cols[net].text.flatMap(({ head, lines }) => [make('h3', {}, make('b', { textContent: head })), ...(head === 'What is sent' ? sent(lines) : [make('p', { textContent: lines.join(' ') })])])])); $('agree-list').scrollIntoView({ block: 'nearest' });
};
const sent = (lines) => lines.reduce((all, line) => {
  const found = /^(always|yes|no|own) +(.*)$/.exec(line);
  if (found) all.push(make('div', { className: found[1] }, make('b', { textContent: found[1] }), make('p', { textContent: found[2] }))); else all.at(-1).lastChild.textContent += ' ' + line.trim(); return all;
}, []);
const bare = (server) => server.replace(/^https?:\/\//, '');

// ---- as last time, once at the start

const lasts = () => [...new Set(s.recall.map(([at]) => at))].map((at) => sites[at]).filter(Boolean);
function offerLast() {
  const all = lasts(); if (!all.length) return; if (!all.includes(front)) { show(all[0]); tell('show'); }
  $('last-rows').replaceChildren(...all.flatMap((one) => within(one, () => [...(places().length > 1 ? [make('h3', { textContent: one.name })] : []), ...lastRows(one)]))); sheet('last');
}
function lastRows(one) {
  const had = (net) => s.recall.some(([at, of]) => at === one.at && of === net), row = (who, what, right) => make('div', {}, make('b', { textContent: who }), make('p', {}, what), right);
  const choice = (net) => ALLOWED[net].filter((key) => cols[net].want[key]).map((key) => WHAT[key][1]).join(', '), parts = [];
  const flipper = (net) => { const b = make('button', { type: 'button', className: 'key', textContent: 'On', ariaPressed: 'true', ariaLabel: WHO[net] }); b.onclick = () => { const yes = b.ariaPressed !== 'true'; b.ariaPressed = yes; b.textContent = yes ? 'On' : 'Off'; one.cols[net].skip = !yes; Sound.play('relay', .5); render(); }; return b; };
  if (had('iff') && s.friends.length) parts.push(row('Friends', start(choice('iff')) || 'Only your callsign', flipper('iff'))); else if (s.friends.length) cols.iff.skip = true;
  if (had('tacnet')) {
    const code = make('input', { placeholder: 'Squad code', spellcheck: false, autocomplete: 'off', ariaLabel: 'Squad code or invite' }), says = make('small', { textContent: ' Needs a code, or it is a new squad.' });
    let was = ''; code.oninput = () => within(one, () => { asCode(code); const now = code.value; says.className = ''; if (now !== was && (!now || whole(now))) { was = now; squad(now); } says.textContent = !now ? ' Needs a code, or it is a new squad.' : whole(now) ? ' Joins this squad.' : ' A code has nine characters.'; s.unready = !!now && !whole(now); render(); });
    parts.push(row('Squad', make('span', {}, (start(choice('tacnet')) || 'Only your callsign') + '.', says), code)); squad('');
  }
  parts.push(row('Strangers', `Your callsign${choice('stations') ? `, ${choice('stations')}` : ''}`, make('small', { textContent: 'always' }))); return parts;
}
const lastBusy = () => lasts().some((one) => within(one, () => s.unready || pending() || !able().length));
slow($('last-go'), () => !lasts().length || lastBusy() ? '' : lasts().map((one) => within(one, () => [one.at, ...able().map((net) => cols[net].terms)].join())).join(' '), (mouse) => launch(mouse, lasts()), { seconds: HOLD, sound: true });
function noLast() { for (const one of lasts()) within(one, () => { for (const net of NETS) cols[net].skip = false; if (cols.tacnet.due) leaveSquad(); s.unready = false; }); s.recall = []; shut('last'); }
$('last-no').onclick = () => { noLast(); tell('forget'); Sound.play('release', .6); render(); };
$('last-read').onclick = readAll;

// ---- sheets and screens

function sheets(...all) {
  s.sheets = all; const top = all.at(-1); $('veil').hidden = !top; for (const e of document.querySelectorAll('.sheet')) e.classList.toggle('on', e.id === top);
  for (const e of document.querySelectorAll('main, footer, #tabs')) e.inert = !!top;
}
function sheet(id) { sheets(...s.sheets.filter((one) => one !== id), id); render(); const first = $(id).querySelector('input:not([hidden]), .main, .shut, button'); first?.focus({ preventScroll: true }); }
function shut(id = s.sheets.at(-1)) { if (s.sheets.includes(id)) { sheets(...s.sheets.filter((one) => one !== id)); if (id === 'pass-sheet') $('secret').value = ''; if (id === 'trust-sheet') s.next = false; } }
const close = () => { if (s.sheets.at(-1) === 'trust-sheet') distrust(); shut(); render(); };
for (const b of document.querySelectorAll('.shut')) b.onclick = close;
// No to the server of an invite. As last time, it is a new squad then.
function distrust() {
  if (s.sheets.includes('last')) for (const code of $('last-rows').querySelectorAll('input')) { if (code.value.includes('.')) { code.value = ''; code.oninput(); } } else s.squadProblem = 'Invite cancelled: server not trusted.';
}
addEventListener('keydown', (e) => { if (e.key !== 'Escape') return; if (!$('loud').hidden) return loud(false); const top = s.sheets.at(-1); if (top && top !== 'last' && top !== 'number-sheet') close(); });
$('pass-sheet').onsubmit = (e) => { e.preventDefault(); tell('passphrase', { text: $('secret').value }); shut(); render(); };
$('trust-sheet').onsubmit = (e) => { e.preventDefault(); shut(); tell('trust'); render(); };
function screen(name) {
  if (name === 'settings' || name === 'people') s.from = 'home'; s.screen = body.dataset.screen = name; leaving(name);
  $('tabs').hidden = name === 'first' || name === 'wait'; for (const [b, of] of [[$('to-home'), 'home'], [$('gear'), 'settings']]) { b.classList.toggle('main', name === of); b.ariaCurrent = name === of ? 'page' : null; } render();
}
$('gear').onclick = () => { Sound.play('relay', .5); screen('settings'); };
$('to-home').onclick = () => { Sound.play('relay', .5); screen('home'); };

// The first screen, and later the way to another callsign or server.
const OTHER = 'other';
function setup(first, adding = false) {
  s.adds = adding; s.first = first; write($('first-title'), first ? 'See your people, and let them see you' : adding ? 'Add a server' : 'Your callsign'); $('first-back').hidden = first;
  write($('first-text'), first ? FIRST : adding ? 'It has its own friends list on air, its own squad and its own strangers. Your other uplinks go on, and up to 5 can be on at once.' : 'It is the same on all your servers. Another one stops every uplink.');
  $('callsign').value = s.callsign; $('known').replaceChildren(...places().map((one) => make('option', { value: one.address, textContent: one.name })), make('option', { value: OTHER, textContent: 'Another one: paste its code' }));
  $('known').value = adding ? OTHER : front.address || places()[0]?.address || OTHER; $('code').value = $('new-name').value = ''; untrust(); door(); screen('first'); (adding || s.callsign && first ? $('code') : $('callsign')).focus();
}
const FIRST = $('first-text').textContent;
function door() {
  const paste = $('known').value === OTHER; $('known-label').hidden = !s.first || !places().length; $('code-label').hidden = !paste; $('code').required = paste;
  $('callsign-label').hidden = s.adds && !!s.callsign; $('new-name-label').hidden = !s.adds;
}
function untrust() { s.next = false; $('new-server').hidden = true; $('go-on').textContent = 'Go on'; write($('problem'), ''); }
$('known').onchange = () => { untrust(); door(); if ($('known').value === OTHER) $('code').focus(); }; $('code').oninput = $('callsign').oninput = untrust;
$('setup').onsubmit = (e) => { e.preventDefault(); write($('problem'), ''); if (s.next) return tell('trust'); const known = $('known').value; const callsign = $('callsign').value.trim(); if (callsign !== s.callsign) for (const one of ups()) one.own.stopping = true; tell('setup', { server: known === OTHER ? $('code').value.trim() : known, callsign, name: s.adds ? $('new-name').value.trim() || null : null }); };
$('first-back').onclick = () => { untrust(); screen(s.adds ? 'home' : 'settings'); };

// ---- the window itself

oncontextmenu = (e) => { if (!e.target.closest('input, textarea, #agree-list, pre')) e.preventDefault(); };
ondragover = ondrop = (e) => e.preventDefault();
$('bar').onpointerdown = (e) => { if (e.button === 0 && !e.target.closest('button')) tell('drag'); };
for (const edge of $('edges').children) edge.onpointerdown = (e) => { if (e.button === 0) tell('edge', { at: edge.dataset.at }); };
$('bar').ondblclick = (e) => { if (!e.target.closest('button')) tell('full'); };
$('full').onclick = () => tell('full'); $('dock').onclick = () => { docked(!s.docked); tell('dock', { on: s.docked }); };
function docked(yes) { s.docked = yes; $('dock').ariaLabel = $('dock').title = yes ? 'Whole window' : 'Dock: only the uplink, small beside the game'; mark($('dock'), yes ? 'undock' : 'dock'); $('full').hidden = yes; }
// Nothing gets larger with the window: a wide one has room for the table beside the people, and for more about each of them.
const broad = matchMedia('(min-width: 1240px)'); s.broad = broad.matches; broad.onchange = () => { s.broad = broad.matches; render(); };
$('minimize').onclick = () => tell('minimize'); $('close').onclick = () => tell('close');
function loud(open) { $('loud').hidden = !open; $('sound').ariaExpanded = open; if (open) $('volume').focus(); }
$('sound').onclick = () => loud($('loud').hidden);
addEventListener('pointerdown', (e) => { if (!$('loud').hidden && !e.target.closest('#loud, #sound')) loud(false); });
function volume(level, muted, tellIt = true) {
  s.level = level; s.muted = muted; Sound.volume(level / 100); if (Sound.on === muted) Sound.mute(muted);
  const shown = muted ? 0 : level; [...$('levels').children].forEach((e, i) => e.classList.toggle('on', shown >= i * 20 + 5)); write($('level'), shown ? `${shown} %` : 'Off'); $('sound').ariaLabel = `Sound: ${$('level').textContent}`;
  for (const e of document.querySelectorAll('input[type=range]')) e.value = level; for (const b of document.querySelectorAll('.mute')) b.textContent = muted ? 'Unmute' : 'Mute';
  if (tellIt) { clearTimeout(s.saving); s.saving = setTimeout(() => tell('sound', { level, muted }), 400); }
}
function sounds(place) {
  place.querySelector('input').oninput = (e) => volume(+e.target.value, +e.target.value === 0); place.querySelector('input').onchange = () => Sound.play('relay', .8);
  place.querySelector('.mute').onclick = () => { volume(s.level || 25, !s.muted); Sound.play('relay', .8); };
}
$('news-yes').onclick = () => tell('update', { yes: true }); $('news-no').onclick = () => tell('update', { yes: false });
function render() { within(front, draw); }
function draw() {
  if (s.screen === 'wait') return;
  drawSites(); drawStrip(); if (s.screen === 'home') { table(); lists(); } drawMenu(); drawSquad(); drawDuo(); if (s.sheets.at(-1) === 'friend-sheet') askable(); if (!$('pick').hidden) drawGoes(); if (s.screen === 'people') people();
  $('last-go').disabled = !s.now || lastBusy();
}
setInterval(render, 1000);

// ---- what the program says

let control = null;
const hear = {
  start(m) {
    show(sites[m.site]); Object.assign(s, { callsign: m.callsign ?? '', less: m.less, nocallsigns: m.nocallsigns, recall: m.recall });
    volume(m.sound, m.muted, false); values(m.groups, m.rows); if (m.problem || !m.callsign || !m.server) { setup(true); write($('problem'), m.problem ?? ''); if (m.problem) $('go-on').disabled = true; }
  },
  trust(m) { s.next = true; if (m.squad) { write($('trust-name'), bare(m.address)); return sheet('trust-sheet'); } $('new-server').hidden = false; write($('new-server').firstChild, `${bare(m.address)} is new to you.`); $('new-server').title = m.fingerprint; $('go-on').textContent = 'Trust it and go on'; $('go-on').focus(); },
  // All servers that the player knows, and which of them the window shows.
  sites(m) {
    most = m.most; const at = new Set(m.sites.map((one) => one.at)); sites.forEach((one, i) => { if (!at.has(i)) delete sites[i]; });
    for (const { at, name, address, wants } of m.sites) { if (sites[at]?.address !== address) { sites[at] = site(at, name, address); for (const [net, choice] of wants) sites[at].cols[net].want = choice; } sites[at].name = name; }
    if (s.naming) { s.naming = false; shut('site-sheet'); } drawSettings();
  },
  shown(m) { if (sites[m.site] !== front) { if (s.sheets.includes('last')) noLast(); show(sites[m.site]); } },
  noserver() { front = here = site(0, '', ''); setup(true); },
  begun() { offerLast(); },
  ready_to_start(m) { untrust(); s.callsign = m.callsign; screen('home'); },
  // The program has let go of what was set up. New terms may follow.
  left(m) { Object.assign(cols[m.net], { due: false, terms: null, back: false, starts: false, squad: '' }); },
  terms(m) {
    const c = cols[m.net]; Object.assign(c, { due: true, terms: m.id, text: m.terms, want: m.choice, back: m.back, starts: m.starts, squad: m.squad ?? '' }); joined(m);
  },
  gives(m) { const c = cols[m.net]; Object.assign(c, { run: m.id, given: m.choice, want: m.asked ?? m.choice, text: m.terms }); },
  heard(m) { cols[m.net].heard = m.choice; },
  told(m) { cols[m.net].text = m.terms; },
  ready(m) { const c = cols[m.net]; c.state = 'up'; c.down = false; Sound.play('relay', .6); },
  sent(m) {
    const c = cols[m.net]; if (!runs(c)) return; const first = !NETS.some((net) => cols[net].state === 'live' && !cols[net].pause), back = c.pause > 0, was = c.state;
    if (was !== 'live') c.since = performance.now();
    Object.assign(c, { state: 'live', pause: 0, down: false, again: false }); s.other = false;
    if (m.other && was !== 'live') Sound.always('slam'); else if (first) Sound.play('slam'); else if (was !== 'live') Sound.play('relay', .8);
    if (m.other && was !== 'live') say(first ? 'An app started the uplink.' : `An app started the uplink to ${WHO[m.net]}.`); else if (back) say('The game is back, and so are you.');
  },
  cut(m) { const c = cols[m.net]; if (c.state === 'live') { c.state = 'up'; if (!s.stopping) Sound.play('cut'); } c.pause = c.until = 0; c.again = !s.stopping; },
  notsent(m) { const c = cols[m.net]; c.state = 'up'; c.pause = 0; c.again = true; say('Server not reached. Nothing was sent.', true); },
  calledoff(m) { const c = cols[m.net]; if (c.state === 'up') c.again = true; },
  going() {},
  expired(m) { cols[m.net].again = true; if (!NETS.some((net) => cols[net].state === 'live')) { stop(); s.problem = 'The game did not start within 2 minutes. The uplink is off.'; } },
  paused(m) { cols[m.net].pause = performance.now() + m.seconds * 1000; if (!s.quieted) { s.quieted = true; Sound.play('cut'); setTimeout(() => { s.quieted = false; }, 3000); } },
  resumed() {},
  gameover() { s.stopping = true; s.problem = 'The game did not return within 2 minutes. The uplink is off.'; },
  nogame(m) { const c = cols[m.net]; if (runs(c)) { c.state = 'up'; c.pause = 0; c.again = true; } },
  lost(m) { const c = cols[m.net]; c.down = true; Sound.play('release', .6); },
  // What the server says about itself. If this program is too old for it, there may be a new one already.
  met(m) { const old = m.fit === 'app' && s.met?.fit !== 'app'; s.met = m; if (old) tell('soon'); },
  back(m) { cols[m.net].down = false; Sound.play('relay', .8); },
  ended(m) {
    const c = cols[m.net], was = c.state === 'live'; Object.assign(c, { state: 'off', given: null, heard: null, run: 0, pause: 0, down: false, again: false, until: 0, problem: m.failed ? m.text : '' }); if (m.net === 'tacnet') { s.door = null; s.came.clear(); if (s.ally && s.ally.step !== 'done' && s.ally.step !== 'over') ally({ step: 'over', text: 'Disconnected from the squad.' }); }
    if (m.net === 'stations') s.duos.clear(); if (m.failed && !on()) s.problem = m.text;
    if (on()) return; if (was) Sound.play('cut'); s.stopping = false; s.fold = false; s.contacts = s.demo ? s.contacts : []; for (const net of NETS) { cols[net].skip = false; cols[net].problem = ''; }
  },
  error(m) {
    if (m.net) { Object.assign(cols[m.net], { due: false, terms: null }); if (m.net === 'tacnet') { s.squadProblem = m.text; return; } }
    if (s.sheets.at(-1) === 'site-sheet') { s.naming = false; return write($('site-problem'), m.text); }
    if (s.screen === 'first' || s.screen === 'wait') { if (s.screen === 'wait') setup(true); for (const one of places()) one.own.stopping = false; write($('problem'), m.text); } else say(m.text, true);
  },
  now(m) {
    s.now = m; if (m.class !== s.cls) { const first = s.cls === undefined; s.cls = m.class; if (!first && m.class) { for (const e of [$('trim'), $('bar')]) { e.classList.remove('lit'); void e.offsetWidth; e.classList.add('lit'); } } paint(themeFor(m.class)); }
  },
  door(m) { const before = s.door; s.door = m; if (m.code) cols.tacnet.squad = m.code.slice(0, 5); if (m.closed && !before?.closed) say('Too many wrong squad codes. Make a new code to let people join.', true); else if (before?.code && m.code && m.code !== before.code) say('The squad has a new code. The old one no longer works.'); },
  crew(m) { s.crew = m.others; },
  entered() { Sound.play('here', .6); },
  wrong() { say('Somebody tried to join your squad with a wrong code.', true); },
  note(m) { say(m.text); }, outside(m) { say(m.text); },
  clocks() { say('The clocks are out of sync. Sync the time in Windows on both computers.', true); },
  // Whoever is there right after the player has come was there before.
  here(m) { if (m.net === 'tacnet' && cols.tacnet.since < performance.now() - 4000) s.came.set(m.name, performance.now()); if (m.net !== 'stations') Sound.play('here', .8); },
  signal() {}, gone(m) { if (m.net === 'tacnet') s.came.delete(m.name); },
  contacts(m) { s.contacts = m.contacts.map((c) => ({ ...c, name: c.friend_name ?? c.name })); // friends have the name that the player gave them
     s.nets = m.nets; s.demo = !!m.demo; s.toldAt = performance.now(); },
  friends(m) {
    const before = s.friends.length; s.friends = m.names; s.gives = new Map(m.names.map((name, i) => [name, m.gives[i] && new Set(m.gives[i])])); s.possible = m.possible; s.mine = m.code; took(m.hands, m.names); write($('friend-problem'), m.problem ?? ''); if (m.problem && !s.sheets.includes('friend-sheet')) say(m.problem, true);
    if (!m.names.length) for (const one of places()) Object.assign(one.cols.iff, { due: false, terms: null, text: [] });
    if (s.adding && !m.problem) { $('befriend').reset(); shut('friend-sheet'); if (m.names.length > before) say(`${m.names.at(-1)} is added. You see each other once they have added you too.`); } s.adding = false;
  },
  overture(m) { overture(m); },
  befriend(m) { ally(m); Sound.play(m.step === 'wants' || m.step === 'compare' ? 'here' : 'relay', .8); },
  // An app holds its key for one of the three.
  held(m) { if (m.what === 'disconnect') return; s.other = true; Sound.play('relay', .8); Sound.charge(0); },
  letgo(m) {
    if (m.what === 'disconnect' || !s.other && !m.done) return; s.other = false; if (!m.done) { Sound.hush(); return; } Sound.charging = null; const c = cols[m.net]; if (m.what !== 'connect') return; if (!on()) s.fold = true;
    Object.assign(c, { state: 'going', given: { ...c.want }, run: c.terms, terms: null, problem: '' }); s.stopping = false; say('An app is connecting.');
  },
  // An app has set it.
  intent(m) { closePick(); s.intent = plain(m.intent); say(s.intent ? `An app set your status: ${intentText(s.intent)}.` : 'An app removed your status.'); },
  drop() {}, grants(m) { for (const [net, grant] of Object.entries(m.nets)) cols[net].grant = grant; },
  update(m) { $('news').hidden = !m.text; write($('news-text'), m.text); for (const [b, text] of [[$('news-yes'), m.yes], [$('news-no'), m.no]]) { b.hidden = !text; write(b, text); } updates(m); },
  // It comes up without the keyboard, and a key that had it before must not get a press that is meant for the game.
  window(m) {
    if (m.do === 'show') { if (!s.held) document.activeElement?.blur(); if (performance.now() - (s.shownAt ?? -1e5) > 5000) say('An app opened this window.'); s.shownAt = performance.now(); }
    else if (m.do === 'pin') pin(m.on); else if (m.do === 'full') { s.full = m.on; mark($('full'), m.on ? 'part' : 'full'); $('full').ariaLabel = $('full').title = m.on ? 'Smaller again' : 'Full screen'; body.dataset.full = m.on ? 'yes' : 'no'; } else docked(m.on);
  }
};
// These are about the program, not about one server.
const ALL = new Set(['start', 'sites', 'shown', 'noserver', 'begun', 'ready_to_start', 'trust', 'friends', 'hands', 'api', 'control', 'mirror', 'key', 'listeners', 'backup', 'update', 'now', 'readings', 'window', 'pressed', 'intent']);
function receive(m) { const one = !ALL.has(m.is) && m.site !== undefined && sites[m.site]; if (one) within(one, () => hear[m.is]?.(m)); else if (ALL.has(m.is) || m.site === undefined || !places().length) hear[m.is]?.(m); render(); }

addEventListener('DOMContentLoaded', () => {
  $('name').textContent = document.title; paint(NEUTRAL); build(); sounds($('loud')); volume(25, false, false);
  Sound.load().then(render).catch(() => { $('sound').disabled = true; $('sound').title = 'Sound is not available'; });
  tell('hello');
});
