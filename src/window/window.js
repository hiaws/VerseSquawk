'use strict';
// The page shows what the program says and passes on what the player does. It decides nothing about
// what is sent. All text goes in as text, never as markup: names come from other players.
const $ = (id) => document.getElementById(id), body = document.body;
const make = (tag, set = {}, ...inside) => { const e = Object.assign(document.createElement(tag), set); e.append(...inside); return e; };
const tell = (what, more = {}) => window.ipc.postMessage(JSON.stringify({ do: what, site: here.at, ...more }));
const clamp = (v) => Math.max(0, Math.min(1, v)), write = (e, text) => { if (e.textContent !== text) e.textContent = text; };
const span = (t) => `${Math.floor(t / 60)}:${String(t % 60).padStart(2, '0')}`, ago = (t) => t < 60 ? `${t} s` : `${Math.floor(t / 60)} min`;
const several = (n, one, more) => `${n} ${n === 1 ? one : more}`, start = (text) => text.replace(/^./, (c) => c.toUpperCase());
const listed = (all) => all.length > 1 ? tr`${all.slice(0, -1).join(', ')} and ${all.at(-1)}` : all[0] ?? '';
// For what is either a text of this window or one of the program. The state keeps both in English.
const reads = (text) => WORDS[lang]?.[text] ?? said(text);
const HOLD = 1.2, LONG = 2.6, WAIT = 120, QUIET = 18; // seconds. Who has nothing new to say is still heard every 15

// Three connections, but one window: these are its columns.
const NETS = ['iff', 'tacnet', 'stations'], WHO = { iff: word('Friends'), get tacnet() { return wing() ? word('Wing') : word('Squad'); }, stations: word('Strangers') }, GROUP = { iff: 'friends', tacnet: 'squad', stations: 'strangers' };
const WHAT = {
  handle: [word('Name'), word('name'), word('In-game name not known yet')], ship: [word('Ship'), word('ship'), word('Which one, and what it does')], condition: [word('Condition'), word('condition'), word('Health, hull, shields, alerts')],
  place: [word('Place'), word('place'), word('As the star map names it')], intent: [word('Status'), word('status'), word('What you set yourself')], flight: [word('Flight and weapons'), word('flight and weapons'), word('Speed, heading, guns, decoys')], money: [word('Money and record'), word('money and record'), word('Balance, CrimeStat')]
};
const ORDER = Object.keys(WHAT), ALWAYS = 'handle', NEEDS = ['ship', 'condition', 'place', 'intent'], ALLOWED = { iff: ORDER, tacnet: ['handle', 'ship', 'condition', 'place', 'intent'], stations: ['place', 'intent'] };
const column = () => ({
  want: {}, given: null, heard: null, // what the player has chosen, what they have agreed to, and what the last message had
  due: false, terms: null, run: 0, text: [], // whether there is anybody to connect for, and the terms: open ones, and those it runs with
  state: 'off', down: false, pause: 0, until: 0, since: Infinity, again: false, skip: false, problem: '', // off, going, up, live
  back: false, starts: false, squad: '', grant: 'none'
});
const s = {
  screen: 'wait', from: 'home', mode: 'start', p: 0, held: false, pressed: '', calm: 0, named: '', namedAt: 0, less: false, level: 25, muted: false, sheets: [],
  now: null, cls: undefined, callsign: '', recall: [], next: false, demo: false, friends: [], gives: new Map(), fresh: false, possible: false, intent: null, docked: false, full: false
};
// Each server has columns, a squad and people of its own. `front` is the one on the screen. `here` is the one that all of
// this page works on: the same one, or while a message is read, the one that it is about.
const site = (at, name, address) => ({
  at, name, address, cols: { iff: column(), tacnet: column(), stations: column() },
  own: { fold: false, stopping: false, said: '', saidBad: false, saidAt: 0, problem: '', other: false, contacts: [], nets: {}, toldAt: 0, folk: new Map(), recent: [], crew: 0, door: null, shown: false, came: new Map(), arrived: new Map(), ally: null, duos: new Map(), pals: new Map(), later: [], duo: null, joins: null, squadProblem: '', unready: false, met: null, team: null, unfold: new Map(), fixed: 0, turn: 0 }
});
const sites = [], places = () => sites.filter(Boolean), cols = {}; let front = site(0, '', ''), here = front, most = 5;
for (const net of NETS) Object.defineProperty(cols, net, { get: () => here.cols[net] });
for (const key of Object.keys(front.own)) Object.defineProperty(s, key, { get: () => here.own[key], set: (v) => { here.own[key] = v; } });
const within = (one, what) => { const before = here; here = one; try { return what(); } finally { here = before; } };
const ups = () => places().filter((one) => within(one, on)), crowded = () => ups().filter((one) => one !== here).length >= most, seen = () => places().some((one) => NETS.some((net) => live(one.cols[net])));
const each = (test) => NETS.filter((net) => test(cols[net], net)), runs = (c) => c.state !== 'off', on = () => NETS.some((net) => runs(cols[net]));
const live = (c) => c.state === 'live' && !c.down && !c.pause, words = (net, key, inside = false) => tr`${tr(WHAT[key][inside ? 1 : 0])} to ${tr(WHO[net])}`;
// Without the game, friends get only the callsign and the status.
const goesOut = (net, key) => live(cols[net]) && (!s.now || s.now.game || key === 'intent') && !!(cols[net].heard ?? cols[net].given)?.[key];
const late = (net) => { const c = cols[net]; return runs(c) ? ALLOWED[net].filter((key) => c.want[key] && !c.given?.[key]) : []; };
// What the squad requires of its members. It was so from the start, so for as long as the player is in it, it stays on.
const needs = () => cols.tacnet.due || runs(cols.tacnet) ? cols.tacnet.needs ?? [] : [], locked = (net, key) => net === 'tacnet' && needs().includes(key);
// What the player can start with one hold, and what is left to start while the rest runs already.
const able = () => each((c) => c.due && !runs(c) && !c.skip && c.terms !== null), pending = () => NETS.some((net) => cols[net].due && !runs(cols[net]) && cols[net].terms === null);
// Only friends can be told something without the game, see `Net::needs_game`.
const can = (net) => net === 'iff' || !!s.now?.game;
const more = () => on() && !s.stopping ? able().filter((net) => !cols[net].problem && can(net)) : [];
const again = () => s.stopping ? [] : each((c, net) => c.state === 'up' && c.again && !c.down && can(net));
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
    if (p >= 1) { held = false; p = 0; button.style.setProperty('--p', 0); if (sound) Sound.charging = null; show?.(0, false); going = false; return done(mouse); }
    going = held || p > 0; if (going) requestAnimationFrame(turn);
  };
  holds(button, (key) => {
    if (key && !byKey) return false; what = about(); if (!what) return false;
    held = true; mouse = !key; Sound.play('relay', .7); if (sound) Sound.charge(p); if (!going) { going = true; last = performance.now(); requestAnimationFrame(turn); } return true;
  }, () => { if (held) { held = false; if (sound) Sound.hush(); Sound.play('release', .8); } });
}
// The text inside stays the same one, as `translate` knows it by that. What was there before may be from another language by now.
const relabel = (button, text) => { if (button.childNodes.length === 1 && button.firstChild.nodeType === 3) button.firstChild.data = text; else button.textContent = text; };
const unlabel = (button, before) => { relabel(button, before); translate(); };
// What cannot be taken back asks for a second click. `sure` is in English.
function twice(button, sure, act) {
  let before = '', asked = 0, at = 0;
  button.onclick = (e) => { e.preventDefault(); if (button.form && !button.form.reportValidity()) return; clearTimeout(asked); const calm = () => { asked = 0; unlabel(button, before); }; if (asked && performance.now() - at < 400) { asked = setTimeout(calm, 3000); return; } if (asked) { calm(); act(); } else { at = performance.now(); before = button.textContent; relabel(button, tr(sure)); asked = setTimeout(calm, 3000); } };
}
async function copy(button, text) {
  const before = button.dataset.says ??= button.textContent;
  try { await navigator.clipboard.writeText(text); } catch { const t = make('textarea', { value: text }); body.append(t); t.select(); document.execCommand('copy'); t.remove(); }
  relabel(button, tr('Copied')); clearTimeout(button.back); button.back = setTimeout(() => { unlabel(button, before); delete button.dataset.says; }, 1500);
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
  s.calm = performance.now() + 700; Sound.play('relay', 1); say(tr`Refreshed without a break. ${text}.`);
}
function undo() { for (const net of NETS) if (late(net).length) choose(net, { ...cols[net].given }); Sound.play('release', .5); s.said = ''; render(); }
function choose(net, choice) { const c = cols[net]; c.want = choice; if (c.due && !runs(c)) c.terms = null; tell('choose', { net, choice }); }
function flip(net, key) {
  if (locked(net, key)) return say(cols[net].starts && !runs(cols[net]) ? tr('Choose it in the new squad below.') : tr('Required by your squad. You can leave the squad to change it.'));
  const c = cols[net], yes = !c.want[key], cut = !yes && runs(c) && c.given?.[key];
  Sound.play('relay', .5); choose(net, { ...c.want, [key]: yes });
  if (cut) say(tr`Stopped at once: ${words(net, key)}.`); else { s.said = ''; render(); }
}
// What waits for the click, by name.
const toSquad = () => { const c = cols.tacnet; return c.starts ? tr('callsign and more to a new squad') : c.squad ? tr`callsign and more to the squad ${c.squad}` : tr('callsign and more to your squad'); };
// At the start of a sentence, or `inside` of one.
const saying = (inside = false) => {
  const all = [...waiting().map(([net, key], i) => words(net, key, inside && !i)), ...more().map((net) => net === 'iff' ? tr('callsign and more to your friends') : net === 'tacnet' ? toSquad() : tr('your callsign to strangers')), ...again().map((net) => cols[net].moved ? tr('your callsign to the strangers here') : net === 'stations' ? tr`your callsign to ${tr(WHO[net])} again` : tr`callsign and more to ${tr(WHO[net])} again`)].join(', ');
  return inside ? all : start(all);
};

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
// One uplink stops with a click. All of them at once need a short hold, so that a slip does not end them.
const halt = $('halt'), plenty = () => ups().some((one) => one !== here); let halting = '';
slow(halt, () => plenty() ? 'all' : '', () => { halting = ''; stopAll(); }, { seconds: 1 });
halt.addEventListener('pointerdown', () => { halting = plenty() ? 'all' : 'one'; }, true);
halt.addEventListener('click', (e) => { if (!e.detail) return; if (halting === 'all') say(tr('Hold Cut all for a second.')); else if (halting === 'one' && !plenty()) stop(); halting = ''; });
halt.addEventListener('keydown', (e) => { if (e.key !== ' ' && e.key !== 'Enter' || plenty()) return; e.preventDefault(); e.stopImmediatePropagation(); if (!e.repeat) stop(); }, true);
$('undo').onclick = undo;
$('read').onclick = () => { readAll(); };
$('other').onclick = () => {
  const what = $('other').dataset.does;
  if (what === 'stop') stop();
  else if (what === 'pass') { write($('pass-why'), said(s.now?.ended)); sheet('pass-sheet'); }
  else if (what === 'code') { leaveSquad(); render(); $('squad-code').focus(); }
  else if (what === 'retry') { for (const net of NETS) cols[net].problem = ''; render(); }
};

// What the bottom of the window says: title, text, tone, key and what is beside it.
function strip() {
  const now = performance.now(), { now: game } = s, left = (until) => span(Math.max(0, Math.ceil((until - now) / 1000))), news = s.said && now - s.saidAt < 15000 ? s.said : '', wrong = s.saidBad ? news : '', tone = wrong && 'bad', problem = reads(s.problem), names = (nets) => listed(nets.map((net) => tr(WHO[net])));
  if (s.other && !on()) return [tr('An app is starting the uplink'), tr('You can stop it.'), 'wait', 'stop'];
  if (!on() || s.stopping) {
    if (s.held || s.p > 0) return [tr('Uplink is off'), tr('Release to cancel.'), '', 'start'];
    if (crowded()) return [tr('Uplink is off'), wrong || tr`The limit is ${most} uplinks. Stop one first.`, tone, 'none'];
    if (game && !game.game) {
      if (game.ask || game.brief && game.brief !== 'Waiting for the game') return [tr('No data from the game'), wrong || (game.ended ? said(game.ended) : tr('Switch on Game Telemetry in the game options.')), tone, 'none', game.ask && ['pass', tr('Passphrase')]];
      if (!s.friends.length) return [tr('The game is not running'), wrong || tr('Start Star Citizen with Game Telemetry switched on.'), tone, 'none'];
      return [tr('Uplink is off'), problem || news || tr('The game is not running, but your friends can see you. Squad and strangers join in if it starts within 2 minutes.'), problem || s.saidBad ? 'bad' : '', 'start'];
    }
    if (problem || news) return [tr('Uplink is off'), problem || news, problem || s.saidBad ? 'bad' : '', game ? 'start' : 'none'];
    return [tr('Uplink is off'), (needs().length ? tr('Hold to agree to everything marked Ready or Required. Strangers on this server always see your callsign.') : tr('Hold to agree to everything marked Ready. Strangers on this server always see your callsign.')) + (control?.on ? ' ' + tr('Apps can then start and stop it too.') : '') + leaves(), '', game ? 'start' : 'none'];
  }
  const run = each(runs), all = run.map((net) => cols[net]), paused = all.find((c) => c.pause), n = changed(), air = run.filter((net) => live(cols[net]));
  if (paused && !all.some(live)) return [tr`Paused, ${left(paused.pause)} left`, tr('No data from the game. The uplink resumes if it returns in time.'), 'wait', 'stop', null, (paused.pause - now) / WAIT / 1000];
  if (!runs(cols.iff) && !all.some((c) => c.state === 'live') && all.some((c) => c.until > now) && game && !game.game) return [tr`Waiting for the game, ${left(Math.max(...all.map((c) => c.until)))} left`, tr('The uplink starts together with the game.'), 'wait', 'stop'];
  if (all.every((c) => c.down)) return [tr('Server not responding'), tr('Nothing is being sent. Reconnecting automatically.'), 'wait', 'stop'];
  if (n) {
    if (!NETS.some((net) => live(cols[net]))) return [tr('Nobody can see you'), tr`Refresh sends ${saying(true)}.` + leaves(), 'wait', 'refresh', ['stop', tr('Stop')]];
    return [many(n, '{0} unsent change', '{0} unsent changes'), `${saying()}.${leaves()} ${tr('The rest keeps running.')}`, 'wait', 'refresh', ['stop', tr('Stop')]];
  }
  const failed = each((c) => !runs(c) && c.problem)[0];
  if (failed) return [{ iff: tr('On, but not for your friends'), tacnet: tr('On, but not for your squad'), stations: tr('On, but not for strangers') }[failed], said(cols[failed].problem.replace(' Nothing was sent.', '')), 'wait', 'stop', failed === 'tacnet' ? ['code', tr('Type it again')] : ['retry', tr('Try again')]];
  if (!air.length) return [tr('Starting'), tr('Connecting to the server. Nobody sees you yet.'), 'wait', 'stop'];
  if (news) return [tr('Uplink is on'), news, s.saidBad ? 'bad' : 'on', 'stop'];
  if (game && !game.game && air.includes('iff')) {
    const rest = run.filter((net) => net !== 'iff' && !cols[net].again), until = Math.max(0, ...rest.map((net) => cols[net].pause || cols[net].until));
    return [tr('Uplink is on, without the game'), until > now ? tr`Friends see that you are not in the game. ${names(rest)} see you if it starts within ${left(until)}.` : tr('Friends see your callsign and status, and that you are not in the game.'), 'on', 'stop'];
  }
  if (game && !game.signal) return [tr('Uplink is on'), tr('No data from the game. Others see only your callsign.'), 'on', 'stop'];
  return [tr('Uplink is on'), air.length === 1 && air[0] === 'tacnet' ? tr`${names(air)} sees your callsign.` : tr`${names(air)} see your callsign.`, 'on', 'stop'];
}
function drawStrip() {
  const [title, text, tone, mode, other, charge] = strip(), up = on() && !s.stopping; s.mode = mode === 'none' ? 'start' : mode;
  const named = mode === 'refresh' ? saying() : ''; if (named !== s.named) [s.named, s.namedAt] = [named, performance.now()];
  body.dataset.air = tone === 'wait' ? 'wait' : NETS.some((net) => live(cols[net])) ? 'on' : 'off';
  write($('title'), title); write($('detail'), text); $('detail').className = tone === 'bad' ? 'bad' : '';
  write(fire, mode === 'refresh' ? tr('Refresh uplink') : mode === 'stop' ? tr('Stop uplink') : s.held ? tr('Keep holding') : tr('Hold to start uplink'));
  fire.className = 'key big' + (mode === 'refresh' ? ' wait' : mode === 'stop' ? '' : ' hold'); fire.disabled = mode === 'none' || !!s.next;
  $('charge').firstChild.style.width = (up ? charge === undefined ? 1 : clamp(charge) : s.p) * 100 + '%';
  $('read').hidden = up || mode === 'none' || !!other; $('undo').hidden = mode !== 'refresh' || !waiting().length;
  $('other').hidden = !other; if (other) [$('other').dataset.does, $('other').textContent] = other;
  const others = ups().some((one) => one !== here), air = seen(); body.dataset.any = air ? 'on' : others || up ? 'wait' : 'off';
  $('halt').hidden = !others && (!up || s.screen === 'home' && !s.sheets.length); highlight(mode, other); write(halt.lastElementChild, others ? tr('Cut all') : tr('Stop uplink')); halt.title = others ? tr('Hold for a second') : ''; halt.classList.toggle('hold', others);
  // Without the bottom strip, what it would say goes here.
  const away = s.screen === 'people' || s.screen === 'settings' ? reads(s.problem) || s.said && performance.now() - s.saidAt < 15000 && s.said : ''; $('who').title = away || '';
  $('who').replaceChildren(...(away ? [away] : s.callsign && s.screen !== 'first' ? woven(up || others ? air ? tr('{0}, always sent') : tr('{0}, not sent right now') : tr('{0}, sent to all once you start'), make('b', { textContent: s.callsign })) : []));
}

// ---- the servers

const ADD = 'add';
// Whether the server and this program fit, as far as it says.
const runsOn = (one) => { const met = one?.own.met; return !met ? '' : met.fit === 'app' ? tr`Version ${met.version} needs a newer Verseband.` : met.fit === 'server' ? tr`Version ${met.version} is too old for this Verseband.` : met.version ? tr`Version ${met.version}, compatible.` : tr('Older version, compatible.'); };
const tag = (net, sign, text) => { const e = make('em', {}, icon(sign), ...(text ? [`+${text}`] : [])); e.dataset.net = net; return e; };
function drawSites() {
  const all = places(), list = JSON.stringify([lang, all.map((one) => [one.at, one.name])]); $('links').hidden = !all.length; if (!all.length) return;
  if (list !== s.siteKey) { s.siteKey = list; $('site').replaceChildren(...all.map((one) => make('option', { value: one.at, textContent: one.name })), make('option', { value: ADD, textContent: tr('Add a server') })); }
  if (document.activeElement !== $('site') || $('site').value === ADD) $('site').value = front.at;
  $('site').title = bare(front.address);
  const online = (one) => new Set(one.own.contacts.filter((m) => m.friend && !m.lost).map((m) => m.friend_name ?? m.name)), known = on() ? online(front) : new Set();
  const now = ups().map((one) => within(one, () => {
    const some = each((c) => live(c)), help = s.contacts.filter((m) => (m.friend || m.group) && trouble(m)).length, asks = one !== front && (s.ally || [...s.pals.values()].some((d) => d.step === 'wants') ? tr('somebody wants to be friends') : asking().length ? tr('somebody invites you to their squad') : ''), down = NETS.every((net) => !runs(cols[net]) || cols[net].down);
    return [one.at, one.name, asks ? 'asks' : help && one !== front ? 'help' : some.length ? 'on' : down ? 'wait down' : 'wait', asks || (help ? many(help, '{0} needs help', '{0} need help') : some.length ? tr`${listed(some.map((net) => tr(WHO[net])))} can see you` : down ? tr('server not responding') : tr('nobody can see you')), one === front, runsOn(one), one === front || s.demo ? [] : [...online(one)].filter((name) => !known.has(name)).sort(), runs(cols.tacnet) ? wing() ? tr('Your wing is here.') : tr('Your squad is here.') : ''];
  })), key = JSON.stringify([lang, now]); if (key === s.upKey) return; s.upKey = key;
  $('ups').replaceChildren(...(now.length ? now.map(([at, name, state, says, mine, runs, more, squad]) => { const also = `${squad && ` ${squad}`}${more.length ? ` ${many(more.length, '{0} more friend online: {1}.', '{0} more friends online: {1}.', listed(more))}` : ''}`, b = make('button', { type: 'button', className: `up ${state}${mine ? ' mine' : ''}`, title: `${name}: ${says}.${also} ${runs}`.trim(), ariaLabel: `${tr`Uplink to ${name}`}: ${says}.${also}` }, make('i', {}, icon({ on: 'live', 'wait down': 'down' }[state] ?? state)), make('span', { textContent: name }), ...(squad ? [tag('tacnet', 'squad')] : []), ...(more.length ? [tag('iff', 'friends', more.length)] : [])); b.onclick = () => go(sites[at]); return b; }) : [make('p', { textContent: tr('No uplink is on') })]));
}
// One after the other, and still in between: a motion that never ends costs more than all the rest of the window.
function pulse() {
  document.querySelectorAll('body[data-any=on] #lamp, .need, .ask.wait, .up:is(.on, .help, .asks)').forEach((b, i) => setTimeout(() => { b.classList.add('beat'); setTimeout(() => b.classList.remove('beat'), 1850); }, i * 160));
}
setInterval(() => { if (!document.hidden) pulse(); }, 3200);
// What is missing before the uplink can start, and where to put that right. With all of it there, it is the key itself.
function missing() {
  const game = s.now, ask = !!game?.ask, there = !!game?.game || !!game && game.brief !== 'Waiting for the game' && !!(ask || game.brief), bad = s.squadProblem || s.unready;
  return [[there, tr('Star Citizen runs'), tr('Start Star Citizen')], [!!game?.game, tr('It sends its telemetry'), ask ? tr('Give the passphrase') : tr('Switch on Game Telemetry in its options')], ...(crowded() ? [[false, '', tr`Stop one of your ${most} uplinks`]] : []), ...(bad ? [[false, '', tr('Fix the squad code')]] : [])];
}
function highlight(mode, other) {
  const off = !on() && !s.stopping, home = s.screen === 'home' || s.docked, all = off ? missing() : [], alone = mode === 'start' && !!s.now && !s.now.game && all.slice(2).every(([yes]) => yes), open = !alone && all.some(([yes]) => !yes), wanted = new Set();
  if (mode === 'refresh') wanted.add(home ? $('power') : $('to-home'));
  else if (off && !s.sheets.length && home) {
    if (s.squadProblem) wanted.add($('squad-code')); if (s.now?.ask && other) wanted.add($('other')); if (crowded()) document.querySelectorAll('.up').forEach((b) => wanted.add(b));
    if (!open && mode === 'start' && !s.held && !fire.disabled) wanted.add($('power'));
  }
  if (!$('news-yes').hidden && places().some((one) => one.own.met?.fit === 'app')) wanted.add($('news-yes'));
  for (const e of document.querySelectorAll('.need')) if (!wanted.has(e)) e.classList.remove('need', 'beat'); for (const e of wanted) e.classList.add('need');
  const key = JSON.stringify([lang, off, all, alone]); if (key === s.needKey) return; s.needKey = key;
  $('needs').replaceChildren(...(off ? [make('p', { textContent: open ? tr('To start the uplink') : alone ? tr('Ready for friends. For the others') : tr('Ready. Hold the button below') }), ...all.map(([yes, done, todo]) => make('p', { className: yes ? 'has' : 'lacks' }, icon(yes ? 'check' : 'cross'), make('span', { textContent: yes ? done : todo })))] : []));
}
// The player looks at another server. What runs goes on.
function go(one) { if (!one) return; Sound.play('relay', .4); if (one !== front) { show(one); tell('show'); } if (s.screen === 'first') screen('home'); else if (s.screen === 'settings') drawSettings(); render(); }
function show(one) {
  if (!one || one === front) return; front = here = one; s.calm = performance.now() + 700; adv.open = ''; $('squad-code').value = '';
  sheets(...s.sheets.filter((id) => !['code-sheet', 'number-sheet', 'agree', 'site-sheet'].includes(id))); if (s.ally) ally(s.ally);
}
$('site').onchange = () => { const { value } = $('site'); if (value === ADD) { $('site').value = front.at; return setup(false, true); } go(sites[value]); };
$('site-edit').onclick = () => { Sound.play('relay', .5); editSite(); };
const siteNote = () => write($('site-note'), on() ? tr('Stop its uplink to remove it.') : tr('You need its code to add it again.'));
function editSite() { $('site-name').value = front.name; $('site-name').placeholder = bare(front.address); write($('site-address'), front.address); write($('site-problem'), ''); $('site-remove').disabled = on(); siteNote(); sheet('site-sheet'); $('site-name').select(); }
$('site-sheet').onsubmit = (e) => { e.preventDefault(); s.naming = true; tell('rename', { name: $('site-name').value.trim() }); };
twice($('site-remove'), word('Really remove?'), () => { shut(); tell('removeserver'); });

// ---- outgoing

const rows = {};
function build() {
  $('rows').replaceChildren(...ORDER.map((key) => {
    const mine = make('p'), cells = NETS.map((net) => {
      if (!ALLOWED[net].includes(key)) return key === ALWAYS ? make('span', { className: 'always', title: tr('Strangers always see your callsign, never your in-game name') }) : make('span', { className: 'never' }, make('span', { textContent: tr('never') }));
      if (key === ALWAYS) return make('span', { className: 'always', title: tr('Friends and squad always get your callsign and in-game name') });
      const b = make('button', { type: 'button', className: 'key' }); b.onclick = () => flip(net, key); return b;
    });
    rows[key] = { mine, cells }; return make('div', { className: 'grid' }, key === 'intent' ? make('div', {}, $('mine')) : make('div', {}, make('b', { textContent: tr(WHAT[key][0]) }), mine), ...cells);
  }));
  $('sums').replaceChildren(make('div', {}, make('b')), ...NETS.map(() => make('div', {}, make('span'), make('b'))));
}
AFRESH.push(build, siteNote);
// The player's own values, whether anybody gets them or not.
function own(key) {
  if (key === 'intent') return intentText(s.intent) || tr('None set'); const m = s.now?.mine; if (!m || !s.now.game) return '';
  const c = m.condition, craft = c?.craft ?? {}, some = (v, text) => v === undefined || v === null ? [] : [text(v)];
  return {
    handle: m.handle && tr`In the game: ${m.handle}`, ship: m.ship ? [m.ship, said(m.status)].filter(Boolean).join(', ') : m.status && start(said(m.status)), place: near(m.place),
    condition: start([...some(c?.hp, (n) => tr`health ${n}`), ...some(craft.hull, (n) => tr`hull ${n}`), ...(craft.shields?.length ? [tr`shields ${mean(craft.shields)}`] : [])].join(', ')),
    flight: [m.speed !== null && `${m.speed} m/s`, craft.decoys !== undefined && many(craft.decoys, '{0} decoy', '{0} decoys')].filter(Boolean).join(', ')
  }[key] || '';
}
const mean = (all) => Math.round(all.reduce((a, b) => a + b) / all.length);
function table() {
  const up = on(), folded = up && s.fold && !s.broad;
  $('fold').hidden = !up; write($('fold'), s.fold ? tr('Show') : tr('Hide')); $('fold').ariaExpanded = !folded; $('rows').hidden = folded; $('sums').hidden = !folded;
  for (const key of ORDER) {
    const { mine, cells } = rows[key], silent = key === 'condition' && NETS.some((net) => ALLOWED[net].includes(key) && !cols[net].want[key]);
    write(mine, silent ? tr('Off: they cannot see that you need help') : own(key) || tr(WHAT[key][2])); mine.title = silent ? tr('Without it, nobody there sees that you are down or under fire') : mine.textContent;
    NETS.forEach((net, i) => {
      if (key === ALWAYS && net === 'stations') { const out = live(cols[net]); write(cells[i], tr('Callsign only')); cells[i].classList.toggle('out', out); return; }
      if (!ALLOWED[net].includes(key)) return;
      if (key === ALWAYS) { const out = goesOut(net, key); write(cells[i], out ? tr('Sending') : tr('Always')); cells[i].classList.toggle('out', out); return; }
      const c = cols[net], b = cells[i], yes = !!c.want[key], out = goesOut(net, key), wait = yes && !out && (late(net).includes(key) || more().includes(net));
      const fixed = locked(net, key); write(b, out ? fixed ? tr('Sending, required') : tr('Sending') : wait ? tr('Waits') : fixed ? tr('Required') : yes ? tr('Ready') : tr('Off')); b.className = 'key' + (out ? ' out' : wait ? ' wait' : yes ? ' main' : ''); b.ariaPressed = yes; b.ariaLabel = `${words(net, key)}: ${b.textContent}`;
      b.classList.toggle('locked', fixed); b.ariaDisabled = fixed; b.title = fixed ? c.starts && !runs(c) ? tr('Everybody in your new squad has to share this') : tr('Required by your squad') : '';
    });
  }
  // The key for the status is always in reach, also while the rest is folded.
  const spot = folded ? $('sums').firstChild : rows.intent.cells[0].previousSibling; if ($('mine').parentNode !== spot) spot.append($('mine'));
  for (const name of [$('sums').firstChild.firstChild, rows.handle.mine.previousSibling]) { write(name, s.callsign); name.title = s.callsign; }
  const heads = $('home').querySelectorAll('.head h3 i'), HOW = { live: word('They can see you'), wait: word('Connecting, or waiting'), down: word('Server not responding'), off: word('Off') }; write(heads[1].nextSibling, crew());
  NETS.forEach((net, i) => {
    const [gets, waits] = $('sums').children[i + 1].children, c = cols[net], how = live(c) ? 'live' : !runs(c) ? 'off' : c.down ? 'down' : 'wait', out = ALLOWED[net].filter((key) => goesOut(net, key) && (key !== 'intent' || s.intent)).map((key, i) => tr(WHAT[key][i ? 1 : 0])), wait = late(net).map((key) => tr(WHAT[key][1]));
    mark(heads[i], how); heads[i].className = how; heads[i].title = tr(HOW[how]);
    gets.className = live(c) ? 'goes' : ''; write(gets, live(c) ? out.length ? out.join(', ') : tr('Only the callsign') : tr('Nothing')); write(waits, more().includes(net) ? tr('Waits for Refresh') : wait.length ? tr`Waits: ${wait.join(', ')}` : '');
  });
}
$('fold').onclick = () => { s.fold = !s.fold; Sound.play('relay', .4); render(); };

// ---- incoming

const WHY = { 'incoming missile': word('Missile incoming'), 'incoming fire': word('Under fire'), 'taking damage': word('Taking damage') };
const age = (m) => m.age_s + Math.floor((performance.now() - s.toldAt) / 1000);
// Who is down may still be under fire, but down is what counts then. This is a key in English, and shown with tr().
const trouble = (m) => m.lost ? '' : { downed: word('Down'), dead: word('Dead') }[m.status] ?? (brief(m) ? '' : WHY[m.condition?.alert] ?? '');
// What can still be helped comes first, then who is near. Another shard is further than any place on ours.
const URGENT = ['Missile incoming', 'Under fire', 'Taking damage', 'Down', 'Dead'], reach = (m) => elsewhere(m) ? 2e9 : m.near ? 0 : m.distance_gm ?? 1e9;
const urgency = (a, b) => URGENT.indexOf(trouble(a)) - URGENT.indexOf(trouble(b)) || reach(a) - reach(b) || a.name.localeCompare(b.name);
const bar = (m) => { const c = m.condition; return !c || m.lost || brief(m) ? null : c.craft?.hull !== undefined ? [tr('Hull'), c.craft.hull] : c.hp !== undefined ? [tr('Health'), c.hp] : null; };
// "Stanton > Crusader > Yela" is long: the nearest comes first, and what does not fit is not needed.
const near = (place) => [...new Set((place ?? '').split(' > ').reverse())].slice(0, 2).join(', ');
// Connected, but the game says nothing, such as in its menu. That is not the same as somebody who has gone.
const doing = (m) => m.status === 'no signal' ? tr('no data from the game') : said(m.status);
const where = (m) => m.lost ? tr`No signal for ${ago(age(m))}` : [trouble(m) && tr(trouble(m)), near(m.place)].filter(Boolean).join(', ') || [m.ship, doing(m)].filter(Boolean).map((t, i) => i ? t : start(t)).join(', ') || (m.handle || bar(m) ? tr('Shares no place') : tr('Sends only the callsign'));
// Everybody on the server is shown, and who cannot be met right now is marked. Only strangers say no more than that.
const elsewhere = (m) => m.lost || m.absent ? '' : m.shard === 'different' ? tr('Different shard') : !m.shard && s.now?.shard && !m.friend && !m.group && !s.demo ? tr('Not on a shard') : '';
// The messages come later than they did before, so what they say is that old.
const delayed = (m) => m.lost || m.absent || !m.late_s ? '' : tr`Delayed by ${ago(m.late_s)}`, DELAYED = word('What you see here is older than usual. Their connection is slow, or the server holds it back');
// From place to place, so it is never exact. Only for who is on the same shard and in the same system.
const distance = (m) => m.near ? tr('Near') : typeof m.distance_gm !== 'number' ? '' : m.distance_gm < 1 ? `${Math.round(m.distance_gm * 1000)} Mm` : `${num(m.distance_gm, 1)} Gm`, DISTANCE = word('Distance between your place and theirs. 1 Gm is 1 million km, 1 Mm is 1,000 km, and less counts as near');
const inColumn = (net) => s.contacts.filter((m) => net === 'iff' ? m.friend : net === 'tacnet' ? m.group : !m.friend && !m.group && m.nets.includes('stations'))
  .sort((a, b) => !!a.lost - !!b.lost || !!trouble(b) - !!trouble(a) || !!elsewhere(a) - !!elsewhere(b) || a.name.localeCompare(b.name));
const meter = (n) => { const i = make('i', { className: n < 50 ? 'low' : '' }); i.style.width = n + '%'; return make('span', { className: 'seg' }, i); };
// What a wide window has room for.
function detail(m) {
  const c = m.condition, k = c?.craft, shields = k?.shields?.length && Math.round(k.shields.reduce((sum, n) => sum + n, 0) / k.shields.length), bars = [[tr('Hull'), k?.hull], [tr('Shields'), shields], [tr('Health'), k?.hull === undefined || c.hp < 100 ? c?.hp : null]].filter(([, n]) => typeof n === 'number'), what = start([m.ship, said(m.status)].filter(Boolean).join(', '));
  const rest = [c?.role && c.role !== 'unknown' && start(said(c.role)), said(k?.mode), k?.hydrogen !== undefined && tr`Hydrogen ${k.hydrogen} %`, k?.quantum !== undefined && tr`Quantum ${k.quantum} %`, k?.decoys !== undefined && tr`${k.decoys} decoys`].filter(Boolean).join(', '), jump = k?.destination && (k.eta_s ? tr`Jumps to ${near(k.destination)}, in ${span(k.eta_s)}` : tr`Jumps to ${near(k.destination)}`), lights = k?.warnings?.length && tr`Warning lights: ${k.warnings.map(said).join(', ')}`;
  return [...(bars.length ? [make('div', { className: 'bars' }, ...bars.map(([label, n]) => make('span', {}, label, meter(n), make('b', { textContent: n }))))] : []), ...[what, rest, lights, jump].filter(Boolean).map((text) => make('p', { className: 'all', textContent: text }))];
}
// The rows stay the same elements, so that the list keeps its place while news come in.
function fill(list, all, net) {
  if (net === 'tacnet' && wing()) all = teamRows(all);
  const ask = net === 'stations' && !s.demo;
  const known = list.known ??= new Map();
  for (const [id, r] of known) if (!all.some((m) => m.id === id)) { r.remove(); known.delete(id); }
  all.forEach((m, i) => {
    let r = known.get(m.id); if (!r) known.set(m.id, r = make('div'));
    if (list.children[i] !== r) list.insertBefore(r, list.children[i] ?? null);
    if (m.team) return drawTeam(r, m.team);
    const why = trouble(m), at = where(m), away = distance(m), far = elsewhere(m), slow = delayed(m), b = bar(m), up = plain(m.intent), risk = m.friend && may(m.friend_name).some((right) => right !== 'off'), key = JSON.stringify([lang, m.name, why, at, away, far, slow, b, m.note, m.lost, s.less, risk, up, s.broad && !s.less && !brief(m) && m, as(m), ask && !m.lost && [s.duos.get(m.id)?.step, s.pals.get(m.id)?.step]]); if (r.key === key) return; r.key = key;
    r.className = 'person' + (why ? ' alert' : '') + (m.lost ? ' lost' : '') + (far ? ' far' : '');
    r.replaceChildren(make('div', { className: 'top' }, nameKey(r, m, net, far), ...(up && s.less ? [make('span', { className: 'says', title: intentText(up) }, icon(intentIcon(up)))] : []), ...(s.less && m.lost ? [make('span', { textContent: tr('No signal') })] : []), ...(b && (s.less || !s.broad) ? [...(s.less ? [] : [make('span', { textContent: b[0] })]), Object.assign(meter(b[1]), { title: `${b[0]} ${b[1]}` })] : [])), ...(slow ? [make('p', { className: 'shard', textContent: slow, title: tr(DELAYED) })] : []), ...(far ? [make('p', { className: 'shard', textContent: far })] : []),
      ...(as(m) && !s.less ? [make('p', { className: 'as', textContent: as(m), title: asLong(m) })] : []),
      ...(ask && !m.lost && [s.duos, s.pals].some((all) => all.has(m.id) && all.get(m.id).step !== 'over') ? [askKey(r, m)] : []),
      ...(up ? [make('p', { className: 'says', title: intentText(up) }, icon(intentIcon(up)), make('span', { textContent: intentText(up) }))] : []), ...(s.broad && !s.less && !m.lost && !brief(m) ? detail(m) : []), make('p', { className: 'at' }, make('span', { textContent: at, title: at }), ...(away ? [make('b', { textContent: away, title: tr(DISTANCE) })] : [])), ...(risk ? [make('p', { className: 'note', textContent: tr('May use your controls') })] : []), ...(m.note ? [make('p', { className: 'note', textContent: said(m.note) })] : []));
  });
}
const DUO = { wants: word('Answer invitation'), invites: word('Answer invitation'), asked: word('Invitation sent') }, WAITS = ['wants', 'invites'];
// Only while there is a request with this stranger. It stays the same element, so that no click is lost.
function askKey(r, m) {
  const duo = s.duos.get(m.id)?.step, pal = !duo || duo === 'over', step = pal ? s.pals.get(m.id)?.step : duo, b = r.ask ??= make('button', { type: 'button' }); b.onclick = () => openDuo(m.id, m.name, pal);
  b.className = 'key ask' + (WAITS.includes(step) ? ' wait' : ''); b.replaceChildren(icon(pal ? 'friends' : 'invite'), make('span', { textContent: pal ? step === 'wants' ? tr('Answer friend request') : tr('Friend request sent') : tr(DUO[step] ?? word('Joining the squad')) })); return b;
}
// Friends keep the name from the friends list. How they call themselves now, and their name in the game, are under it.
const alias = (m) => m.friend_name && m.callsign && m.callsign !== m.name ? m.callsign : '';
const as = (m) => [alias(m), m.handle !== m.name && m.handle].filter(Boolean).join(' · ');
const asLong = (m) => [alias(m) && tr`Callsign: ${alias(m)}`, m.handle && tr`In the game: ${m.handle}`].filter(Boolean).join('\n');
// The name opens the menu. This one stays the same element, too.
function nameKey(r, m, net, far) {
  const b = r.who ??= make('button', { type: 'button', className: 'who', ariaHasPopup: 'menu' }, make('b')); write(b.firstChild, m.name); b.title = [!far ? m.name : m.shard === 'different' ? tr`${m.name}: different shard` : tr`${m.name}: not on a shard`, asLong(m)].filter(Boolean).join('\n'); b.ariaExpanded = s.menu?.from === b;
  // Who is in two groups says so with the sign of the other one.
  const other = net === 'tacnet' && m.friend ? 'iff' : net === 'iff' && m.group ? 'tacnet' : ''; if ((b.dataset.also ?? '') !== other) { b.dataset.also = other; b.querySelector('.also')?.remove(); if (other) { const e = make('i', { className: 'also' }, icon(GROUP[other])); e.dataset.net = other; b.append(e); } }
  if (other) b.querySelector('.also').title = other === 'iff' ? tr('Your friend') : wing() ? tr('In your wing') : tr('In your squad');
  b.onclick = () => s.menu?.from === b ? closeMenu() : openMenu(m.id, net, b); r.oncontextmenu = (e) => { e.preventDefault(); openMenu(m.id, net, b); }; return b;
}

// ---- the menu of a name

// What can be done with this one now: the label, what it does, and why not.
function deeds(m, net) {
  const all = [], tac = cols.tacnet, step = s.duos.get(m.id)?.step; if (s.demo) return [[tr('Show what they send'), () => showOne(m, net)]];
  if (net === 'stations') all.push([DUO[step] ? tr(DUO[step]) : step && step !== 'over' ? tr('Joining the squad') : tr('Invite to squad'), () => openDuo(m.id, m.name), m.lost ? tr('No signal right now.') : (!step || step === 'over') && noInvite()]);
  if (net === 'iff' && !m.group) all.push([tr('Invite to squad'), () => sheet('code-sheet'), !(s.door && runs(tac)) ? tr('Start or join a squad first.') : noInvite()]);
  if (net !== 'iff' && !m.friend && s.possible) all.push(net === 'tacnet' ? [tr('Add friend'), () => befriend(m), m.lost ? tr('No signal right now.') : s.ally ? tr('One friend request at a time.') : tac.state !== 'live' ? tr('Your uplink to the squad is not on.') : unnamed(m)] : [tr('Add friend'), () => openDuo(m.id, m.name, true), m.lost && tr('No signal right now.')]);
  if (m.friend_name) all.push([tr('Custom values'), () => tune(m)]);
  if (net === 'tacnet' && mayMove()) all.push([tr('Move to squad'), () => openWing(s.screen === 'home' ? $('team') : Operation.at(m.id) ?? $('to-operation'), m), m.lost && tr('No signal right now.')]);
  all.push([tr('Show what they send'), () => showOne(m, net)]); if (net === 'stations') all.push([tr('Mute'), () => { Sound.play('relay', .4); tell('mute', { id: m.id }); }]); return all;
}
// Nobody becomes a friend before both in-game names are known.
const NAMELESS = word('The game has not said your in-game name yet.'), JOIN_FIRST = word('The game has not said your in-game name yet. Join a server in the game first.'), unnamed = (m) => !s.now?.mine?.handle ? tr(NAMELESS) : !m.handle && tr('Their in-game name is not known yet.');
// 'squad' or 'wing' inside a sentence. crew() is for where it begins one.
const ourCrew = () => wing() ? tr('wing') : tr('squad');
function befriend(m) { Sound.play('relay', .6); tell('ally', { net: 'tacnet', id: m.id }); }
// A friend in the squad gives more as a friend, so that is the place with all of it.
function showOne(m, net) { if (m.friend_name) net = 'iff'; adv.open = `${net} ${net === 'iff' ? m.friend_name ?? m.id : m.id}`; adv.group = ''; screen('people'); adv.known.get(adv.open)?.e.scrollIntoView({ block: 'nearest' }); }
// What this friend alone gets, in Advanced. It only leads there and changes nothing.
function tune(m) {
  showOne(m, 'iff'); const row = adv.known.get(adv.open), give = row?.give; if (!give) return;
  // Their values may come a moment later and push it down. So it is kept in view until then, or until the player does something.
  const over = new AbortController(), grows = new ResizeObserver(() => give.scrollIntoView({ block: 'start' })), end = () => { grows.disconnect(); over.abort(); };
  give.scrollIntoView({ block: 'start' }); give.querySelector('[data-id=own]')?.focus({ preventScroll: true }); grows.observe(row.e); setTimeout(end, 2500);
  for (const what of ['wheel', 'pointerdown', 'keydown']) addEventListener(what, end, { capture: true, passive: true, signal: over.signal });
}
function openMenu(id, net, from) { closeMenu(); s.menu = { id, net, from, key: '' }; from.ariaExpanded = true; $('menu').hidden = false; Sound.play('relay', .4); drawMenu(); $('menu').querySelector('button:not(:disabled)')?.focus({ preventScroll: true }); }
function drawMenu() {
  const { id, net, from, key } = s.menu ?? {}, menu = $('menu'); if (!from) return; const m = inColumn(net).find((one) => one.id === id); if (!m || !from.isConnected || !['home', 'operation'].includes(s.screen) || s.sheets.length) return closeMenu();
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

// What has just changed among friends and in the squad, the newest first. It is only in this window, and gone with the
// uplink. Strangers are not in it: there are too many of them.
// `how` is the text, or what makes it, so that it can be made again in another language. Without a name it is the player.
// In `more`: `comes` and `joins` are for cameIn, and with `says` the text is a status or an alert and gets a colon.
function note(name, how, bad = false, net = 'tacnet', sign = '', more = {}) {
  const time = performance.now(), d = new Date(), you = !name, text = typeof how === 'function' ? how() : how; name ||= tr('You'); if (s.recent.some((one) => one.name === name && one.text === text && time - one.at < 60000)) return;
  s.recent.unshift({ at: time, clock: [d.getHours(), d.getMinutes()].map((n) => String(n).padStart(2, '0')).join(':'), name, text, bad, net, sign, how, you, ...more }); s.recent.length = Math.min(s.recent.length, 40);
}
AFRESH.push(() => { for (const one of places()) for (const line of one.own.recent) { if (line.you) line.name = tr('You'); if (typeof line.how === 'function') line.text = line.how(); } });
// The name of a line is shown before its text. So a whole sentence that begins with the name, or with "You", loses it here.
const after = (name, text) => text.startsWith(name + ' ') ? text.slice(name.length + 1) : text, afterYou = (text) => after(tr('You'), text);
// Who came into the squad. Who invited them comes a moment later, and then it is added to the same line.
function cameIn({ who, by }) {
  const named = (one) => s.contacts.find((m) => one.id && m.id === one.id)?.name ?? one.name ?? tr('Somebody'), name = who.you ? tr('You') : named(who), time = performance.now(), from = by && !by.you ? named(by) : '', all = wing(), ours = () => all ? tr('wing') : tr('squad');
  const how = who.you ? () => afterYou(from ? tr`You joined the ${ours()}, invited by ${from}` : tr`You joined the ${ours()}`) : () => !by ? tr`joined the ${ours()}` : by.you ? tr`joined the ${ours()}, invited by you` : tr`joined the ${ours()}, invited by ${from}`;
  const known = s.recent.find((one) => one.name === name && time - one.at < 300000 && (one.joins || one.net === 'tacnet' && one.comes && time - one.at < 15000)); s.arrived.set(name, time);
  if (known) Object.assign(known, { joins: true, sign: 'invite', how, text: how() }); else note(who.you ? '' : name, how, false, 'tacnet', 'invite', { joins: true });
}
function follow() {
  const before = s.folk, now = new Map(), time = performance.now(), hears = (m) => s.demo || m.nets.some((net) => live(cols[net]));
  for (const m of s.contacts) {
    if (!m.friend && !m.group) continue;
    // Who gets another id is still the same friend, and who becomes a friend still has the same id.
    const net = m.friend ? 'iff' : 'tacnet', key = m.friend_name ? 'friend ' + m.friend_name : m.id, old = before.get(key) ?? [...before.values()].find((one) => one.id === m.id);
    const is = { net, id: m.id, name: m.name, nets: m.nets, lost: m.lost, away: m.status === 'not in game', why: trouble(m), up: plain(m.intent) ? JSON.stringify(plain(m.intent)) : '', ship: m.ship ?? old?.ship ?? null, team: inTeam(m), far: brief(m), down: m.status === 'downed' };
    if (old && !hears(m)) { now.set(key, old); continue; } // it is our own connection that is gone
    now.set(key, m.lost && old ? { ...old, net, id: m.id, name: m.name, lost: true } : is);
    // Who was there before us is not news.
    if (!old) { if (!m.lost && (s.demo ? before.size : m.nets.some((net) => live(cols[net]) && cols[net].since < time - 5000)) && !(net === 'tacnet' && time - s.arrived.get(m.name) < 15000)) note(m.name, () => tr('is here'), false, net, '', { comes: true }); continue; }
    if (m.lost) { if (!old.lost) note(m.name, () => tr('lost the signal'), false, net); continue; }
    if (old.lost) note(m.name, () => tr('is back'), false, net);
    if (is.away !== old.away) note(m.name, () => is.away ? tr('left the game') : tr('is in the game'), false, net);
    if (m.group && wing() && is.team !== old.team && is.team === myTeam() && is.team) note(m.name, () => tr('joined your squad'), false, net);
    if (is.ship !== old.ship && !is.far) note(m.name, () => tr`now in ${is.ship}`, false, net);
    if (is.up && is.up !== old.up) note(m.name, () => intentText(JSON.parse(is.up)), false, net, '', { says: true });
    if (is.why && is.why !== old.why) note(m.name, () => tr(is.why), true, net, '', { says: true });
    // Not for the other squads of a wing: in a big fight it would never stop.
    if (is.down && !old.down && !is.far) Sound.down();
  }
  const ids = new Set([...now.values()].map((one) => one.id));
  for (const [key, old] of before) if (!now.has(key) && !ids.has(old.id) && !old.lost && hears(old)) note(old.name, () => after(old.name, tr`${old.name} left`), false, old.net);
  s.folk = now;
}
// Somebody is the same friend by their id, but has another name in the game. It stays until the player has seen it.
const freshBox = () => make('div', { className: 'fresh' }, make('p', { textContent: tr('New in-game name: you have a new ID and no friends yet.') }), make('p', {}, ...woven(tr('Your callsign is still {0}.'), make('b', { textContent: s.callsign }))), make('button', { type: 'button', className: 'key', textContent: tr('OK'), onclick: () => { s.fresh = false; Sound.play('relay', .5); render(); } }));
function aside(up) {
  if (!up && (s.recent.length || s.folk.size)) { s.recent = []; s.folk = new Map(); s.arrived.clear(); }
  const wants = [...[...s.pals.values()].filter((d) => d.step === 'wants').map((d) => [d.id, d.name, tr('{0} wants to be friends'), true]), ...asking().map((d) => [d.id, d.name, tr('{0} invites you to their squad'), false])];
  let key = JSON.stringify([lang, wants, s.fresh, s.fresh && s.callsign]); if ($('wants').key !== key) { $('wants').key = key; $('wants').replaceChildren(...(s.fresh ? [freshBox()] : []), ...wants.map(([id, name, text, pal]) => make('p', {}, icon(pal ? 'friends' : 'invite'), make('span', {}, ...woven(text, make('b', { textContent: name }))), make('button', { type: 'button', className: 'key ask wait', textContent: tr('Answer'), ariaLabel: tr`Answer ${name}`, onclick: () => openDuo(id, name, pal) })))); }
  key = JSON.stringify([lang, front.at, s.recent.map((one) => [one.at, one.name, one.text])]); $('recent').hidden = !up; if ($('recent').key === key) return; $('recent').key = key;
  $('recent').replaceChildren(...(s.recent.length ? s.recent.map((one) => { const e = make('p', { className: one.bad ? 'bad' : '' }, make('time', { textContent: one.clock }), icon(one.sign || GROUP[one.net]), make('span', {}, make('b', { textContent: one.name }), `${one.says ? ':' : ''} ${one.text}`)); e.dataset.net = one.net; return e; }) : [make('p', { textContent: tr('News from friends and squad will be here.') })]));
}

// The red lines. One that stays keeps its element, so that its pulse goes on. What does not fit is at least counted.
function needy(help) {
  const box = $('help'), had = new Map([...box.children].map((e) => [e.dataset.id, e])), rest = make('p');
  const all = help.map((m) => {
    const e = had.get(m.id) ?? make('b'), why = trouble(m), at = `${m.name}: ${where(m)}`; e.dataset.id = m.id; e.hidden = false; e.className = why === 'Dead' ? '' : why === 'Missile incoming' ? 'urgent now' : 'urgent';
    const leads = m.group && wing(); e.classList.toggle('leads', leads); e.tabIndex = leads ? 0 : -1; e.role = leads ? 'button' : null; e.onclick = leads ? () => Operation.find(m.id) : null; e.onkeydown = leads ? (k) => { if (k.key === 'Enter' || k.key === ' ') { k.preventDefault(); Operation.find(m.id); } } : null;
    write(e, elsewhere(m) ? tr`${at}, different shard` : !distance(m) ? at : m.near ? tr`${at}, near you` : `${at}, ${distance(m)}`); return e;
  });
  const before = [...box.children]; if (before.length !== all.length || all.some((e, i) => e !== before[i])) box.replaceChildren(...all);
  for (let n = all.length; n > 1 && box.scrollHeight > box.clientHeight + 1;) { all[--n].hidden = true; rest.textContent = tr`${all.length - n} more in trouble`; box.append(rest); }
}
// What a squad that is chosen waits for.
const soon = (tac) => tac.starts ? on() ? tr('A new squad starts with Refresh.') : tr('A new squad starts once you start.')
  : tac.squad ? on() ? tr`The squad ${tac.squad} takes you in with Refresh.` : tr`The squad ${tac.squad} takes you in once you start.` : on() ? tr('Your squad takes you in with Refresh.') : tr('Your squad takes you in once you start.');
function lists() {
  const up = on() || s.demo, heads = $('there').querySelectorAll('b span'), sections = $('lists').querySelectorAll('section'), { tacnet: squad, stations: around } = s.nets, tac = cols.tacnet;
  const folk = Object.fromEntries(NETS.map((net) => [net, up ? inColumn(net) : []])), here = (net) => folk[net].filter((m) => !m.lost).length, extra = {};
  NETS.forEach((net, i) => fill(sections[i].querySelector('.list'), folk[net], net)); aside(up);
  // Who says nothing can read along, so they count as well.
  const quiet = squad?.silent ?? 0, away = squad?.away ?? 0, close = s.now?.shard || s.demo ? folk.stations.filter((m) => m.shard === 'same' && !m.lost).length : null, tuned = around?.silent ?? 0, muted = around?.muted ?? 0, member = tac.due || runs(tac);
  const nobody = { iff: !s.friends.length && !s.demo && tr('No friends yet'), tacnet: !member && !s.demo && tr('No squad') }, count = { iff: here('iff'), tacnet: here('tacnet') + quiet, stations: here('stations') + tuned + muted };
  NETS.forEach((net, i) => { const who = net === 'tacnet' ? crew() : tr(WHO[net]); write(heads[i], nobody[net] || (up ? tr`${who}: ${count[net]} here` : who)); });
  const others = s.friends.filter((name) => s.gives.get(name));
  extra.iff = cols.iff.skip && on() ? tr('Not sending to friends.') : others.length > 1 ? tr`${listed(others)} have custom settings.` : others.length ? tr`${others[0]} has custom settings.` : '';
  extra.tacnet = [quiet && tr`${quiet} silent, but can see you.`, away && tr`${away} disconnected.`, tac.skip && on() && tr('Not sending to the squad.')].filter(Boolean).join(' ');
  extra.stations = [close !== null && folk.stations.length && tr`${close} on your shard.`, tuned && tr`${tuned} listening silently.`, muted && tr`${muted} muted.`].filter(Boolean).join(' ');
  NETS.forEach((net, i) => write(sections[i].querySelector('.extra'), extra[net]));
  const none = (id, net, text) => { $(id).hidden = folk[net].length > 0; if (text) write($(id).querySelector('p'), text); };
  none('no-friends', 'iff', !s.friends.length ? tr('Friends see you on every shard.') : up ? tr('No friends online.') : many(s.friends.length, '{0} friend. Start to see who is online.', '{0} friends. Start to see who is online.'));
  const wrong = reads(s.squadProblem) || tac.problem && on() && tr('You are not in this squad.'); $('no-squad').hidden = folk.tacnet.length > 0 || wing(); $('join').hidden = member; $('squad-says').className = wrong ? 'bad' : '';
  write($('squad-says'), wrong || (!member ? squadAt() ? tr`Joining a squad here, you leave ${squadAt()}.` : tr('Enter a code to join a squad.') : runs(tac) ? tac.state === 'going' ? tr('Connecting to the squad.') : tr('Only you so far. Share the code.') : tac.back ? tr('Your place is kept for 5 minutes.') : soon(tac) + leaves() + (!tac.starts && needs().length ? ' ' + tr`It requires you to share: ${shares(needs())}.` : ''))); drawNeeds(); $('squad-says').hidden = !$('require').hidden && !wrong && !leaves();
  none('no-strangers', 'stations', !up ? tr('While the uplink is on, everybody on this server who listens sees your callsign.') : tr('Nobody else here yet.'));
  $('squad-keys').hidden = !member && !s.demo; $('squad').hidden = !member; $('team').hidden = !(live(tac) || s.demo && wing()); $('manage').hidden = !wing(); write($('squad'), s.door ? tr`${crew()} code` : tr`Leave ${ourCrew()}`); mark($('team').firstElementChild, myTeam() ? sign(myTeam()) : 'squad'); write($('team').lastElementChild, wing() ? teamName(myTeam()) : tr('Split up')); $('team').title = wing() ? tr('Your squad in the wing') : tr('Split everybody up into squads, such as Alpha and Bravo'); $('add').className = 'key wide' + (s.friends.length || !s.possible ? '' : ' main'); $('add').hidden = !s.possible;
  $('unmute').hidden = !up || !muted;
  const help = [...new Map([...folk.tacnet, ...folk.iff].filter(trouble).map((m) => [m.id, m])).values()].sort(urgency), key = JSON.stringify([lang, $('aside').clientHeight, $('aside').clientWidth, help.map((m) => [m.id, m.name, where(m), distance(m), elsewhere(m)])]);
  if (key !== s.help) { s.help = key; needy(help); }
  mark($('mine').firstElementChild, intentIcon(s.intent)); write($('mine').lastElementChild, intentText(s.intent) || tr('Set a status')); $('mine').title = intentText(s.intent) || tr('Set what you are looking for'); write($('less'), s.less ? tr('More detail') : tr('Less detail')); body.dataset.less = s.less ? 'yes' : 'no'; $('demo-line').hidden = !s.demo;
}
$('less').onclick = () => { s.less = !s.less; Sound.play('relay', .4); tell('less', { on: s.less }); render(); };
$('advanced').onclick = () => { Sound.play('relay', .5); screen('people'); };
$('unmute').onclick = () => { Sound.play('relay', .4); tell('unmute'); };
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
function squad(code, needs = []) { s.squadProblem = ''; if (code.includes('.')) { tell('squad', { code }); return render(); } const c = cols.tacnet; Object.assign(c, { due: true, terms: null, problem: '', back: false, skip: false, starts: !code, squad: '', asks: false }); tell('squad', { code, needs }); render(); }
// Whoever starts a squad chooses what its members have to share, before it is there. They share it too.
$('require').querySelector('.four').replaceChildren(...NEEDS.map((key) => { const b = make('button', { type: 'button', className: 'key' }); b.dataset.key = key; b.onclick = () => { const c = cols.tacnet, had = needs(); Sound.play('relay', .5); c.terms = null; tell('squad', { code: '', needs: NEEDS.filter((one) => had.includes(one) !== (one === key)) }); render(); }; return b; }));
function drawNeeds() {
  const c = cols.tacnet, all = needs(); $('require').hidden = !c.due || runs(c) || !c.starts; for (const b of $('require').querySelectorAll('button')) { write(b, tr(WHAT[b.dataset.key][0])); b.ariaPressed = all.includes(b.dataset.key); b.disabled = c.terms === null; }
  if (!s.sheets.includes('needs-sheet')) return; if (!c.asks || !c.due || runs(c)) return shut('needs-sheet'); const line = (who, text) => make('div', {}, make('b', { textContent: who }), make('p', { textContent: text }));
  const key = JSON.stringify([lang, c.terms, all]); if (key === s.needsKey) return; s.needsKey = key; $('needs-lines').replaceChildren(line(tr('You have to share'), start(shares(all)) + '.'), line(tr('The squad gets'), start(gets('tacnet')) + '.'), line(tr('How long'), tr('As long as you are in this squad. You cannot switch it off there, but you can leave.')));
}
slow($('needs-go'), () => s.sheets.includes('needs-sheet') && cols.tacnet.asks && cols.tacnet.terms !== null ? `${cols.tacnet.terms}` : '', (mouse) => { cols.tacnet.asks = false; Sound.play('relay', 1); tell('hold', { on: true }); begin(['tacnet']); tell('hold', { on: false }); shut('needs-sheet'); render(); }, { seconds: LONG, sound: true });
$('needs-no').onclick = () => { Sound.play('release', .6); shut('needs-sheet'); leaveSquad(); render(); };
function leaveSquad() { Object.assign(cols.tacnet, { due: false, terms: null, back: false, problem: '', squad: '' }); s.squadProblem = ''; tell('leave', { net: 'tacnet' }); }
$('squad-code').oninput = () => { asCode($('squad-code')); s.squadProblem = ''; render(); };
$('join').onsubmit = (e) => {
  e.preventDefault(); const code = $('squad-code').value; Sound.play('relay', .6);
  if (!whole(code)) { s.squadProblem = code ? word('A code has nine characters, like K7M2Q-83TF.') : word('Type the code first.'); return render(); }
  $('squad-code').value = ''; squad(code);
};
$('new-squad').onclick = () => { Sound.play('relay', .6); $('squad-code').value = ''; squad(''); };
$('squad').onclick = () => { Sound.play('relay', .5); if (s.door) sheet('code-sheet'); else { leaveSquad(); render(); } };
$('big-code').onclick = () => { s.shown = !s.shown; render(); };
$('copy-code').onclick = () => copy($('copy-code'), s.door?.code ?? ''); $('copy-invite').onclick = () => copy($('copy-invite'), inviteText());
twice($('new-code'), word('Really new?'), () => tell('newcode')); twice($('leave'), word('Really leave?'), () => { shut(); leaveSquad(); say(tr('You left the squad.')); });
twice($('abandon'), word('Really for everybody?'), () => { shut(); tell('abandon'); });
// While it asks, its text is the question, see `twice`.
let leaveAt = -1e5, abandonAt = -1e5; $('leave').addEventListener('click', () => { leaveAt = performance.now(); }); $('abandon').addEventListener('click', () => { abandonAt = performance.now(); });
// The program says who came by the callsign, and for friends by the player's name for them too.
const came = (m) => [m.name, m.callsign, `Your friend ${m.name}`, `${m.callsign} (your friend ${m.name})`].map((name) => s.came.get(name)).find(Boolean);
function drawSquad() {
  const { door } = s; if (!s.sheets.includes('code-sheet')) { s.shown = false; return; } if (!door) return shut('code-sheet');
  write($('code-title'), tr`Your ${ourCrew()}`); $('into-row').hidden = !wing(); if (performance.now() - leaveAt > 3000) write($('leave'), tr`Leave ${ourCrew()}`);
  write($('code-needs'), needs().length ? tr`Everybody here has to share: ${shares(needs())}.` : ''); $('code-needs').hidden = !needs().length;
  if (performance.now() - abandonAt > 3000) write($('abandon'), tr`Abandon ${ourCrew()}`); $('abandon').hidden = !s.nets.tacnet?.lead || !(s.nets.tacnet.silent || inColumn('tacnet').some((m) => !m.lost));
  // The first five only name the squad. The last four are the secret.
  write($('big-code'), door.closed || !door.code ? tr('closed') : s.shown ? door.code : door.code.slice(0, 6) + '••••'); $('big-code').ariaLabel = s.shown ? tr`Squad code ${door.code}. Hide it` : tr('Show the squad code');
  $('copy-code').disabled = door.closed || !door.code; $('copy-invite').disabled = door.closed || !door.invite;
  write($('code-says'), door.closed ? tr('Too many wrong codes. Make a new code to let people join.') : tr('Share the code, or the invite, which includes the server. The code changes when somebody leaves. Click it to show it.'));
  const lead = !!s.nets.tacnet?.lead, quiet = s.nets.tacnet?.silent ?? 0, all = inColumn('tacnet').sort((a, b) => (came(b) ?? 0) - (came(a) ?? 0));
  const key = JSON.stringify([lang, all.map((m) => [m.id, m.name, m.lead, !!came(m)]), lead, quiet]), since = (m) => m.lead ? tr('Leads the squad') : came(m) ? tr`Came in ${ago(Math.floor((performance.now() - came(m)) / 1000))} ago` : tr('Was here before you');
  if (key !== s.crewKey) {
    s.crewKey = key; const out = (what, ask) => { const b = make('button', { type: 'button', className: 'key', textContent: tr('Remove'), hidden: !lead }); twice(b, word('Really?'), () => tell(what, ask)); return b; };
    $('members').replaceChildren(...all.map((m) => make('div', { className: 'row' }, make('div', {}, make('b', { textContent: m.name }), make('p')), out('remove', { id: m.id }))),
      ...(quiet ? [make('div', { className: 'row' }, make('div', {}, make('b', { textContent: tr`${quiet} more, silent` }), make('p', { textContent: tr('Can see you') })), out('silent', {}))] : []));
  }
  all.forEach((m, i) => write($('members').children[i].querySelector('p'), since(m))); // without new rows, so that a question stays
  write($('lead'), lead ? tr('You are the leader. Only you can remove members.') : tr('Only the leader can remove members.'));
}

// ---- friends

$('add').onclick = () => { Sound.play('relay', .5); sheet('friend-sheet'); };
// Everybody who can be asked right now, first those from the squad.
function askable() {
  const from = (net) => live(cols[net]) ? inColumn(net).filter((m) => !m.friend && !m.lost) : [], squad = from('tacnet'), ids = new Set(squad.map((m) => m.id)), nameless = !s.now?.mine?.handle;
  const all = [...squad.map((m) => [m, 'tacnet', !!s.ally || !!unnamed(m)]), ...from('stations').filter((m) => !ids.has(m.id)).map((m) => [m, 'stations', nameless || s.duos.has(m.id) || s.pals.has(m.id)])];
  write($('friend-says'), nameless ? tr(JOIN_FIRST) : all.length ? tr('Who do you want to ask?') : tr('Nobody to ask right now. Both of you start the uplink on the same server, with Strangers or in one squad. Then ask them here, or click their name.')); $('friend-says').className = nameless ? 'bad' : '';
  const key = JSON.stringify([lang, all.map(([m, net, no]) => [m.id, m.name, net, no])]); if (key === s.askKey) return; s.askKey = key;
  $('askable').replaceChildren(...all.map(([m, net, no]) => { const e = make('div', { className: 'row' }, icon(GROUP[net]), make('b', { textContent: m.name, title: m.name }), make('button', { type: 'button', className: 'key', title: tr`Ask ${m.name}`, textContent: tr`Ask ${m.name}`, disabled: no, onclick: () => { if (net === 'tacnet') return befriend(m); shut('friend-sheet'); openDuo(m.id, m.name, true); } })); e.dataset.net = net; return e; }));
}
const ALLY = {
  asked: [word('Asked {0}'), word('Waiting for their answer.'), null, word('Call off')], wants: [word('{0} wants to be friends'), word('Friends recognise each other everywhere, and see what you give to friends.'), word('Accept'), word('No')],
  compare: [word('{0} wants it too'), word('Compare this number by voice.'), word('It is the same'), word('It is different')], waiting: [word('{0} wants it too'), word('Waiting for them to confirm.'), null, word('Call off')],
  done: [word('{0} is your friend now'), word('From now on you see each other on every shard.'), word('Close'), null], over: [word('Not friends'), '', word('Close'), null]
};
AFRESH.push(() => { if (s.ally) ally(s.ally); });
function ally(m) {
  const before = s.ally; s.ally = m; if (!m && s.later.length) return ally(s.later.shift()); if (here !== front) { if (m) { m.name ||= before?.name; m.number ??= before?.number; m.handle ??= before?.handle; } return; } if (!m) return shut('number-sheet');
  const [title, text, yes, no] = ALLY[m.step], name = m.name || before?.name || tr('Somebody'); s.ally.name = name; s.ally.number ??= before?.number; m.handle ??= before?.handle;
  write($('number-title'), tr(title, name)); write($('number-text'), [m.step !== 'over' && m.handle && tr`In the game: ${m.handle}.`, reads(m.text) || (m.net === 'stations' && m.step === 'compare' ? tr('Compare this number, by voice or in the game\'s chat.') : text && tr(text))].filter(Boolean).join(' ')); const asks = m.step === 'compare' || m.step === 'waiting'; write($('number'), asks ? s.ally.number ?? '' : ''); $('number-note').hidden = m.step !== 'compare';
  // The keys rest for a moment, so that a double click never answers the next question too.
  for (const [b, says] of [[$('number-yes'), yes], [$('number-no'), no]]) { b.hidden = !says; b.textContent = says ? tr(says) : ''; b.disabled = true; } clearTimeout(s.rest); s.rest = setTimeout(() => { $('number-yes').disabled = $('number-no').disabled = false; }, 700);
  if (!s.sheets.includes('number-sheet')) sheet('number-sheet');
}
$('number-yes').onclick = () => { if (s.ally.step === 'done' || s.ally.step === 'over') { ally(null); shut('friend-sheet'); render(); } else tell('answer', { net: s.ally.net, id: s.ally.id, yes: true, number: s.ally.number || null }); };
$('number-no').onclick = () => tell('answer', { net: s.ally.net, id: s.ally.id, yes: false, number: null });

// What was on only because a squad required it, is as before once the player is out of it.
function ownAgain(c, next) { if (c.before) { for (const key of c.needs ?? []) c.want = { ...c.want, [key]: c.before[key] }; c.before = null; } if (next.length) c.before = { ...c.want }; }

// ---- a squad with a stranger

// Who asks says their in-game name first, and who says yes says theirs. So both hold a key, under what the other one gets.
// The program sends it only then, and then the squad's code goes out by itself.
const asking = () => [...s.duos.values()].filter((d) => WAITS.includes(d.step)), busyDuo = () => [...s.duos.values()].some((d) => ['asked', 'agreed', 'said', 'compare', 'waiting'].includes(d.step));
// Inviting goes with the right to assign. Without a squad you start one and lead it.
const noInvite = () => runs(cols.tacnet) ? s.nets.tacnet?.assigns ? '' : tr('Only the leader and officers can invite.') : cols.tacnet.due && !cols.tacnet.starts ? tr('Start the uplink with your squad first.') : '';
function openDuo(id, name, pal = false) { s.duo = { id, name, pal, bring: true }; Sound.play('relay', .5); sheet('duo'); }
// The same with a friend request to or from a stranger. Once both have said yes, the number comes.
function askPal() {
  const { id, name } = s.duo, d = s.pals.get(id), m = inColumn('stations').find((one) => one.id === id && !one.lost), mine = s.now?.mine?.handle ?? '', called = d?.name || m?.name || name;
  const line = (who, ...what) => [who, what], yours = make('em', { textContent: mine });
  const lacks = !mine ? tr(JOIN_FIRST) : !live(cols.stations) ? tr('Your uplink to strangers is not on right now.') : '';
  if (d?.step === 'wants') return {
    title: tr`${called} wants to be friends`, text: '', go: tr('Hold to accept'), no: tr('No'), wish: 'yes', lacks,
    lines: [line(tr('In the game'), ...woven(tr('{0}. Caution: names can be spoofed.'), make('b', { textContent: d.handle }))), line(tr('If you accept'), ...woven(tr('They see {0}, your in-game name.'), yours)), line(tr('Then'), tr('You both compare a number, by voice or in the game\'s chat.'))], note: lacks || tr('If you decline, they are not notified.')
  };
  if (d?.step === 'asked') return { title: tr`Asked ${called}`, text: tr('They see your in-game name. They have 2 minutes to answer.'), lines: [], note: '', go: '', no: tr('Call off'), wish: 'off', lacks: '' };
  const no = lacks || (!m ? tr`${called} is no longer here.` : s.ally || [...s.pals.values()].some((one) => one.step === 'asked') ? tr('One friend request at a time.') : '');
  return {
    title: tr`Be friends with ${called}`, text: said(d?.text), go: tr('Hold to ask'), no: '', wish: 'ask', lacks: no,
    lines: [line(tr('They see now'), ...woven(tr('{0}, your in-game name, even if they decline.'), yours)), line(tr('If they accept'), tr('You see theirs, and you both compare a number, by voice or in the game\'s chat.')), line(tr('Friends'), tr('Recognise each other on every shard, and see what you give to friends.'))], note: no
  };
}
// Who goes where, as a picture. The squad has a free place for them.
const PLACES = ['M12 2L16.5 9.5H7.5Z', 'M6 12L10.5 19.5H1.5Z', 'M18 12L22.5 19.5H13.5Z'];
function picture(who, squad) {
  const room = shape('svg', { viewBox: '0 0 24 21.5', class: 'room' }, ...PLACES.map((d, i) => shape('path', { d, class: i === 2 ? 'free' : '' })));
  return [make('div', {}, icon('solo'), make('b', { textContent: who })), make('div', {}, icon('into')), make('div', {}, room, make('b', { textContent: squad }))];
}
function askDuo() {
  if (s.duo?.pal) return askPal();
  const { id, name } = s.duo ?? {}, d = s.duos.get(id), m = inColumn('stations').find((one) => one.id === id && !one.lost), tac = cols.tacnet, mine = s.now?.mine?.handle ?? '', called = d?.name || m?.name || name, theirs = d?.handle;
  const line = (who, ...what) => [who, what], yours = make('em', { textContent: mine }), member = tac.due || runs(tac), ours = ourCrew();
  // Where they would go, each as a whole text: into the squad that runs, a new one, or one that is chosen but not on yet.
  const into = (running, fresh, chosen) => runs(tac) ? running : tac.squad && !tac.starts ? chosen : fresh;
  const crowd = runs(tac) && (inColumn('tacnet').some((one) => !one.lost) || s.contacts.some((one) => one.group && !one.lost) || !!s.nets.tacnet?.silent), choice = d?.step === 'wants' && runs(tac) && !!s.door && !noInvite(), bring = choice && s.duo.bring;
  const far = !runs(tac) && squadAt(), leave = far ? [' ', make('em', { textContent: tr`You leave ${far}.` })] : member && (crowd || !choice && d?.step !== 'invites') ? [' ', make('em', { textContent: tr`You leave your current ${ours}.` })] : [];
  const lacks = !mine ? tr(JOIN_FIRST) : !live(cols.stations) ? tr('Your uplink to strangers is not on right now.') : '', full = noInvite() || (busyDuo() ? tr('One invitation at a time.') : '');
  const over = [called, runs(tac) ? tr`Your ${ours}` : tac.squad ? tr('Your squad') : tr('New squad')], there = [tr('You'), tr`${called}'s squad`], known = line(tr('In the game'), ...woven(tr('{0}. Caution: names can be spoofed.'), make('b', { textContent: theirs }))), must = d?.step === 'invites' || d?.step === 'wants' && !bring ? d.needs ?? [] : needs(), all = (who) => line(who, start(gets('tacnet', must)) + '.'), required = must.length ? [line(tr('Required'), make('em', { textContent: start(shares(must)) + '.' }), ' ' + (must === d?.needs ? tr('You cannot switch this off while you are in their squad.') : tr('They see this before they accept.')))] : [], silent = tr('If you decline, they are not notified.');
  if (bring) return {
    moves: over, title: tr`${called} invites you to their squad`, text: '', go: tr('Hold to invite them'), no: tr('No'), wish: 'bring', choice, bring, lacks: lacks || full,
    lines: [known, line(tr('They see now'), ...woven(tr('{0}, your in-game name.'), yours)), line(tr('If they accept'), tr`They join your ${ours}, and it sees that you invited them.`), ...required, all(tr`Your ${ours} gets`)], note: lacks || full || `${tr`You keep your ${ours}.`} ${silent}`
  };
  if (d?.step === 'invites') return {
    moves: there, title: tr`${called} invites you to their squad`, text: tr('They already have a squad and want you to join it.'), go: tr('Hold to join'), no: tr('No'), wish: 'yes', lacks,
    lines: [known, line(tr('If you join'), ...woven(tr('Everybody in their squad sees {0}, your in-game name, and that {1} invited you.'), yours, called), ...leave), ...required, all(tr('Their squad gets'))], note: lacks || silent
  };
  if (d?.step === 'wants') return {
    moves: there, choice, bring, title: tr`${called} invites you to their squad`, text: '', go: tr('Hold to join'), no: tr('No'), wish: 'yes', lacks,
    lines: [known, line(tr('If you join'), ...woven(tr('They and their squad see {0}, your in-game name, and that {1} invited you.'), yours, called), ...leave), ...required, all(tr('Their squad gets'))], note: lacks || silent
  };
  if (!d || d.step === 'over') return {
    moves: over, title: into(tr`Invite ${called} to your ${ours}`, tr`Invite ${called} to a new squad`, tr`Invite ${called} to the squad ${tac.squad}`), text: said(d?.text), go: tr('Hold to invite'), no: '', wish: 'ask', lacks: lacks || (!m ? tr`${called} is no longer here.` : full),
    lines: [line(tr('They see now'), ...woven(tr('{0}, your in-game name, even if they decline.'), yours)), line(tr('If they accept'), into(tr`You see theirs, and they join your ${ours}. It sees that you invited them.`, tr('You see theirs, and they join a new squad. It sees that you invited them.'), tr`You see theirs, and they join the squad ${tac.squad}. It sees that you invited them.`), ...(far ? leave : [])), ...required, all(runs(tac) ? tr`Your ${ours} gets` : tr('The squad gets'))],
    note: lacks || (!m ? tr`${called} is no longer here.` : full || into('', tr('This also starts a new squad.') + ' ', tr`This also starts the squad ${tac.squad}.` + ' ') + tr('Squad members always see each other\'s in-game names.'))
  };
  // From the yes on it goes by itself. Who still has 0.10.0 to 0.10.2 gets a number to compare, and may ask for it.
  if (d.step === 'asked') return { moves: over, title: tr`You invited ${called}`, text: tr('They see your in-game name. They have 2 minutes to answer.'), lines: [], note: '', go: '', no: tr('Call off'), wish: 'off', lacks: '' };
  return { moves: d.guest ? there : over, title: d.guest ? tr`You join ${called}'s squad` : tr`${called} joins your ${ours}`, text: `${d.guest ? tr`${called} invited you.` : tr('You invited them, and they accepted.')} ${tr`In the game: ${theirs}.`}`, lines: [], note: d.step === 'waiting' && performance.now() - d.at > 4000 ? oldPact(d) : '', go: '', no: d.step === 'sent' ? '' : tr('Call off'), wish: 'off', lacks: '' };
}
const oldPact = (d) => tr`If ${d.name} has an older version, it asks for a number. Yours is ${d.number}.`;
function drawDuo() {
  if (!s.sheets.includes('duo')) return; if (!s.duo) return shut('duo');
  const now = askDuo(), key = JSON.stringify([lang, s.duo.id, now], (_, v) => v instanceof Node ? v.textContent : v); $('duo-go').hidden = !now.go; $('duo-go').disabled = !!now.lacks; $('duo-no').hidden = !now.no;
  if (key === s.duoKey) return; s.duoKey = key; s.duoAt = performance.now(); write($('duo-title'), now.title); $('duo-picture').hidden = !now.moves; $('duo-picture').ariaLabel = now.moves ? tr`${now.moves[0]} into ${now.moves[1]}` : ''; $('duo-picture').replaceChildren(...(now.moves ? picture(...now.moves) : [])); write($('duo-text'), now.text); write($('duo-note'), now.note); $('duo-note').className = now.lacks ? 'bad' : ''; write($('duo-go').lastElementChild, now.go); write($('duo-no'), now.no);
  $('duo-choice').hidden = !now.choice; $('duo-yours').ariaPressed = !!now.bring; $('duo-theirs').ariaPressed = !now.bring;
  $('duo-lines').replaceChildren(...now.lines.map(([who, what]) => make('div', {}, make('b', { textContent: who }), make('p', {}, ...what)))); $('duo-lines').hidden = !now.lines.length;
}
// To what the hold agrees: if any of it changes, the hold ends.
slow($('duo-go'), () => $('duo-go').disabled || $('duo-go').hidden || !s.duo ? '' : s.duoKey, () => {
  const { id, pal } = s.duo, { wish } = askDuo(), tac = cols.tacnet; if (pal) { tell(...(wish === 'ask' ? ['ally', { net: 'stations', id }] : ['answer', { net: 'stations', id, yes: true, number: null }])); return Sound.play('relay', 1); } const theirs = s.duos.get(id)?.needs ?? []; tell('overture', { id, wish, needs: needs() }); Sound.play('relay', 1);
  const other = s.duos.get(id)?.name || s.duo.name; if (wish !== 'yes') { const all = wing(); note('', () => afterYou(tr`You invited ${other} to your ${all ? tr('wing') : tr('squad')}`), false, 'tacnet', 'invite'); }
  if (wish === 'bring') return;
  if (wish === 'yes') s.joins = { from: id, needs: theirs, choice: { ...tac.want, ...Object.fromEntries(theirs.map((key) => [key, true])) } };
  else if (!runs(tac)) { if (tac.due && tac.terms !== null) begin(['tacnet']); else { s.joins = { from: null, choice: { ...tac.want } }; squad(''); } }
}, { seconds: LONG, sound: true });
for (const [key, bring] of [['yours', true], ['theirs', false]]) $(`duo-${key}`).onclick = () => { if (!s.duo) return; s.duo.bring = bring; Sound.play('relay', .4); drawDuo(); };
$('duo-no').onclick = () => { if (!s.duo || performance.now() - s.duoAt < 500) return; const d = s.duos.get(s.duo.id); if (s.duo.pal) { s.pals.delete(s.duo.id); tell('answer', { net: 'stations', id: s.duo.id, yes: false, number: null }); } else tell('overture', { id: s.duo.id, wish: WAITS.includes(d?.step) ? 'no' : 'off' }); Sound.play('release', .6); shut('duo'); render(); };
// The hold was for a squad with just this choice. Anything else waits for a click, as always.
function joined(m) {
  const j = s.joins; if (!j || m.net !== 'tacnet' || (j.from === null ? !m.starts : !j.code || m.squad !== j.code.slice(0, 5))) return; s.joins = null;
  if (ALLOWED.tacnet.some((key) => m.choice[key] && !j.choice[key])) return; tell('hold', { on: true }); begin(['tacnet']); tell('hold', { on: false });
}
// A stranger's question waits in the list and never covers the window. From the number on it is as in the squad.
function pal(m) {
  const before = s.pals.get(m.id), name = m.name || before?.name || tr('Somebody'), open = s.sheets.includes('duo') && s.duo?.pal && s.duo.id === m.id, close = () => { s.pals.delete(m.id); if (open) shut('duo'); };
  if (m.step === 'wants' || m.step === 'asked' && before?.step !== 'wants') { s.pals.set(m.id, { ...m, name }); if (m.step === 'wants') { Sound.play('here', .8); say(tr`${name} wants to be friends. Answer them under Strangers.`); } return; }
  if (m.step === 'asked') return; // the yes is on its way, and the number comes next
  if (m.step === 'over' && s.ally?.id !== m.id) { if (!before && !open) return; if (before?.step === 'wants' || !m.text) { close(); if (m.text && before) say(m.text === 'They did not accept.' ? tr`${name} withdrew the friend request.` : `${name}: ${said(m.text)}`); } else if (open) s.pals.set(m.id, { ...m, name }); else { close(); say(`${tr`Not friends with ${name}.`} ${said(m.text)}`); } return; }
  close(); numbers(m);
}
// One at a time. Another one waits until this one is over.
function numbers(m) {
  const now = s.ally, ends = m.step === 'over' || m.step === 'done', same = (one) => one.id === m.id; if (!now || same(now) || now.step === 'done' || now.step === 'over') return ally(m);
  s.later = s.later.filter((one) => !same(one)); if (!ends) s.later.push(m); else if (m.text) say(said(m.text));
}
function overture(m) {
  if (m.step === 'old') return say(tr`${m.name || tr('Somebody')} invites you to a squad, but has an older version of Verseband. They have to update first.`);
  const before = s.duos.get(m.id), name = m.name || before?.name || tr('Somebody'), d = { ...before, ...m, name, handle: m.handle ?? before?.handle, number: m.number ?? before?.number, at: performance.now(), guest: m.step === 'said' || m.step === 'compare' && before?.step === 'invites' || !!before?.guest && !['asked', 'wants', 'over'].includes(m.step) }; s.duos.set(m.id, d);
  if (m.step === 'wants' || m.step === 'invites') { note(name, () => tr('invited you to their squad'), false, 'tacnet', 'invite'); Sound.play('here', .8); say(tr`${name} invites you to their squad. Answer them under Strangers.`); }
  else if (m.step === 'waiting') setTimeout(() => { if (s.duos.get(m.id) === d) say(oldPact(d)); }, 4500);
  else if (m.step === 'agreed') { Sound.play('here', .8); say(tr`${name} accepted your invitation and joins your ${ourCrew()}. Their in-game name is ${d.handle}.`); }
  else if (m.step === 'sent') { setTimeout(() => { s.duos.delete(m.id); if (s.duo?.id === m.id) shut('duo'); render(); }, 4000); }
  else if (m.step === 'code') { s.duos.delete(m.id); if (s.duo?.id === m.id) shut('duo'); if (s.joins?.from === m.id) { s.joins.code = m.code; squad(m.code, s.joins.needs); say(tr`You join ${name}'s squad. Their in-game name is ${d.handle}.`); } }
  else if (m.step === 'over') {
    if (s.joins?.from === m.id) s.joins = null; if (!m.text) { s.duos.delete(m.id); return; }
    if (before && s.duo?.id !== m.id) { s.duos.delete(m.id); say(WAITS.includes(before.step) ? tr`${name} withdrew the squad invitation.` : `${tr`${name} does not join a squad with you.`} ${said(m.text)}`); } else if (WAITS.includes(before?.step)) { s.duos.delete(m.id); shut('duo'); say(`${name}: ${said(m.text)}`); }
  }
}

// ---- what the player agrees to

const shares = (keys) => listed(keys.map((key) => tr(WHAT[key][1]))), gets = (net, more = []) => listed([tr('your callsign'), ...ALLOWED[net].filter((key) => cols[net].want[key] || more.includes(key)).map((key) => tr(WHAT[key][1]))]);
function readAll() { agreement(); $('agree-list').hidden = true; listKey(); sheet('agree'); }
const listKey = () => { $('show-list').textContent = $('agree-list').hidden ? tr('Show the list') : tr('Hide the list'); };
function agreement() {
  const line = (who, ...what) => make('div', {}, make('b', { textContent: who }), make('p', {}, ...what)), others = s.friends.filter((name) => s.gives.get(name)), risky = s.friends.filter((name) => may(name).some((right) => right !== 'off')), tac = cols.tacnet, money = cols.iff.want.money;
  $('agree-lines').replaceChildren(
    ...(s.friends.length ? [line(tr('Friends'), tr`Only those you added and who added you. They get ${gets('iff')}.`, ...(others.length ? [' ', ...woven(others.length > 1 ? tr('{0} have custom settings instead.') : tr('{0} has custom settings instead.'), make('b', { textContent: listed(others) }))] : []))] : []),
    ...(tac.due || runs(tac) ? [line(tr('Squad'), tr`Everybody with your squad code. They get ${gets('tacnet')}.` + (needs().length ? ' ' + tr`Required for everybody: ${shares(needs())}.` : '') + leaves())] : []),
    line(tr('Strangers'), make('em', { textContent: tr('Everybody who listens on this server, on any shard. They always get your callsign.') }), cols.stations.want.place ? ' ' + tr('They also get your place, and can use it to find and hunt you.') : '', cols.stations.want.intent ? ' ' + tr('They also get your status, if you set one.') : '', cols.stations.want.place || cols.stations.want.intent ? '' : ' ' + tr('They get nothing else.'), ' ' + tr('You see how many listen.')),
    line(tr('Everyone'), tr('They also see whether you are on their shard, but not which one it is.')),
    line(tr('How often'), tr('On every change, at most twice a second, and at least every 15 seconds.')),
    line(tr('The server'), tr`${here.name === bare(here.address) ? here.name : `${here.name} (${bare(here.address)})`} forwards it, encrypted. It sees when you send, your IP address and who is in a squad together. It stores nothing on disk.`),
    ...(risky.length ? [line(tr('High risk'), make('em', { textContent: tr`${listed(risky)} may use controls in your game.` }), ' ' + tr('See Advanced for which.'))] : []),
    ...(control?.on ? [line(tr('This PC'), tr("If you start with the mouse, apps with the API key can restart the uplink until you close Verseband. You hear a sound when they do. If you stop it here, they cannot restart it."))] : []),
    line(tr('Never'), (money ? tr('Contracts, cargo, or your telemetry passphrase.') : tr('Money and CrimeStat, contracts, cargo, or your telemetry passphrase.')) + (others.length ? ' ' + tr('For friends with custom settings, see Advanced.') : '')),
    line(tr('To stop'), tr('Click Stop or close the window. Removing something applies at once, adding something needs Refresh. If the game returns within 2 minutes, the uplink resumes.')));
}
$('show-list').onclick = () => { $('agree-list').hidden = !$('agree-list').hidden; listKey(); if ($('agree-list').hidden) return; terms(); $('agree-list').scrollIntoView({ block: 'nearest' }); };
const terms = () => $('agree-list').replaceChildren(...NETS.filter((net) => cols[net].text.length).flatMap((net) => [make('h2', { textContent: tr(WHO[net]) }), ...cols[net].text.flatMap(({ head, lines }) => [make('h3', {}, make('b', { textContent: said(head) })), ...(head === 'What is sent' ? sent(lines) : [make('p', { textContent: prose(lines) })])])]));
const MARKS = { always: word('always'), yes: word('yes'), no: word('no'), own: word('own'), ask: word('ask') };
const sent = (lines) => lines.reduce((all, line) => { const found = /^(always|yes|no|own) +(.*)$/.exec(line); if (found) all.push([found[1], [found[2]]]); else all.at(-1)[1].push(line.trim()); return all; }, [])
  .map(([mark, lines]) => make('div', { className: mark }, make('b', { textContent: tr(MARKS[mark]) }), make('p', { textContent: prose(lines) })));
// The lines of a paragraph belong together and are looked up as one, but a line with values of its own stands by itself.
function prose(lines) {
  if (lang === 'en') return lines.join(' ');
  const all = []; let open = []; const end = () => { if (open.length) all.push(said(open.join(' '))); open = []; };
  for (const line of lines.filter(Boolean)) {
    const own = valued(line); if (own === null) open.push(line);
    else if (line.startsWith('{') && open.length) { all.push(said([...open, '\u0001'].join(' ')).replace('\u0001', () => own)); open = []; } // the sentence before it has a place for it
    else { end(); all.push(own); }
  }
  end(); return all.join(' ');
}
// Names of values and actions in a row. Some have a comma in them, so they are taken off by name.
function apart(text, known) {
  const all = []; while (text) { const one = known.filter((name) => text === name || text.startsWith(name + ', ')).sort((a, b) => b.length - a.length)[0] ?? text; all.push(said(one)); text = text.slice(one.length + 2); } return all.join(', ');
}
const ALSO = [word('And a mark by which they see whether they are on your shard'), word('And your temporary id on All stations')]; // the lines after the message, see `text` in src/model.rs
// An address, the message as it is sent, what a friend may press, and what a friend with a choice of their own gets.
function valued(line) {
  if (/^https?:/.test(line)) return line; if (line.startsWith('{')) return line.split('\n').map((part) => part.startsWith('{') ? part : part.startsWith('Only for friends: {') ? tr`Only for friends: ${part.slice(18)}` : tr(part)).join('\n');
  const press = /^(yes|ask) +(.+?) (?:presses, and it happens at once, without you|may ask, and you press): (.*)\.$/.exec(line);
  if (press) { const [, mark, name, what] = press, all = apart(what, hands.actions.map((one) => one.name)); return tr(MARKS[mark]) + ': ' + (mark === 'yes' ? tr`${name} presses, and it happens at once, without you: ${all}.` : tr`${name} may ask, and you press: ${all}.`); }
  const own = /^to (.+), instead of what is above: (\d+) of (\d+) values\.$/.exec(line); if (own) return tr`to ${own[1]}, instead of what is above: ${own[2]} of ${own[3]} values.`;
  const group = adv.groups.find((one) => line.startsWith(one.name + ': ')); if (!group) return null;
  const what = line.slice(group.name.length + 2, -1), name = said(group.name), some = /^(?:all (\d+)|(\d+) of (\d+))$/.exec(what), all = what.endsWith(' (all)'); if (some) return some[1] ? tr`${name}: all ${some[1]}.` : tr`${name}: ${some[2]} of ${some[3]}.`;
  const names = apart(all ? what.slice(0, -6) : what, group.values.map(([, label]) => label)); return all ? tr`${name}: ${names} (all).` : tr`${name}: ${names}.`;
}
// There is one squad at a time, on all servers together: the server it is on, if it is not this one. It ends once the player is in the one here.
const squadAt = () => { const one = places().find((one) => one !== here && (runs(one.cols.tacnet) || one.cols.tacnet.due && one.cols.tacnet.back)); return !one || s.demo ? '' : within(one, wing) ? tr`your wing on ${one.name}` : tr`your squad on ${one.name}`; }; // what one leaves, inside a sentence
const leaves = () => { const c = cols.tacnet, there = c.due && !runs(c) && !c.skip && squadAt(); return there ? ' ' + tr`You leave ${there}.` : ''; };
const bare = (server) => server.replace(/^https?:\/\//, '');

// ---- as last time, once at the start

const lasts = () => [...new Set(s.recall.map(([at]) => at))].map((at) => sites[at]).filter(Boolean);
function offerLast() {
  const all = lasts(); if (!all.length) return; if (!all.includes(front)) { show(all[0]); tell('show'); }
  drawLast(); sheet('last');
}
// In another language they are made again, and keep what was typed.
const drawLast = (typed = null) => $('last-rows').replaceChildren(...lasts().flatMap((one) => within(one, () => [...(places().length > 1 ? [make('h3', { textContent: one.name })] : []), ...lastRows(one, typed)])));
function lastRows(one, typed) {
  const had = (net) => s.recall.some(([at, of]) => at === one.at && of === net), row = (who, what, right) => make('div', {}, make('b', { textContent: who }), make('p', {}, what), right);
  const choice = (net, ...before) => [...before, ...ALLOWED[net].filter((key) => cols[net].want[key]).map((key, i) => tr(WHAT[key][i || before.length ? 1 : 0]))].join(', ') || tr('Only your callsign'), parts = [];
  const flipper = (net) => { const b = make('button', { type: 'button', className: 'key', textContent: cols[net].skip ? tr('Off') : tr('On'), ariaPressed: !cols[net].skip, ariaLabel: tr(WHO[net]) }); b.onclick = () => { const yes = b.ariaPressed !== 'true'; b.ariaPressed = yes; b.textContent = yes ? tr('On') : tr('Off'); one.cols[net].skip = !yes; Sound.play('relay', .5); render(); }; return b; };
  if (had('iff') && s.friends.length) parts.push(row(tr('Friends'), choice('iff'), flipper('iff'))); else if (s.friends.length) cols.iff.skip = true;
  if (one === lasts().find((one) => s.recall.some(([at, of]) => at === one.at && of === 'tacnet'))) { // one squad at a time
    const code = make('input', { value: typed ?? '', placeholder: tr('Squad code'), spellcheck: false, autocomplete: 'off', ariaLabel: tr('Squad code or invite') }), hint = () => ' ' + (!code.value ? tr('Needs a code, or it is a new squad.') : whole(code.value) ? tr('Joins this squad.') : tr('A code has nine characters.')), says = make('small', { textContent: hint() });
    let was = typed && whole(typed) ? typed : ''; code.oninput = () => within(one, () => { asCode(code); const now = code.value; says.className = ''; if (now !== was && (!now || whole(now))) { was = now; squad(now); } says.textContent = hint(); s.unready = !!now && !whole(now); render(); });
    parts.push(row(tr('Squad'), make('span', {}, choice('tacnet') + '.', says), code)); if (typed === null) squad('');
  }
  parts.push(row(tr('Strangers'), choice('stations', tr('Your callsign')), make('small', { textContent: tr('always') }))); return parts;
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
  if (s.sheets.includes('last')) for (const code of $('last-rows').querySelectorAll('input')) { if (code.value.includes('.')) { code.value = ''; code.oninput(); } } else s.squadProblem = word('Invite cancelled: server not trusted.');
}
addEventListener('keydown', (e) => { if (e.key !== 'Escape') return; if (!$('loud').hidden) return loud(false); const top = s.sheets.at(-1); if (top && top !== 'last' && top !== 'number-sheet') close(); else if (!top && s.screen === 'people') $('back').click(); });
$('pass-sheet').onsubmit = (e) => { e.preventDefault(); tell('passphrase', { text: $('secret').value }); shut(); render(); };
$('trust-sheet').onsubmit = (e) => { e.preventDefault(); shut(); tell('trust'); render(); };
function screen(name) {
  if (name === 'people') s.from = s.screen === 'operation' ? 'operation' : 'home'; s.screen = body.dataset.screen = name; leaving(name);
  $('tabs').hidden = name === 'first' || name === 'wait'; for (const [b, of] of [[$('to-home'), 'home'], [$('to-operation'), 'operation'], [$('gear'), 'settings']]) { b.classList.toggle('main', name === of); b.ariaCurrent = name === of ? 'page' : null; } render();
}
$('gear').onclick = () => { Sound.play('relay', .5); screen('settings'); };
$('to-home').onclick = () => { Sound.play('relay', .5); screen('home'); }; $('back').onclick = () => { Sound.play('relay', .5); screen(s.from); };

// The first screen, and later the way to another callsign or server.
const OTHER = 'other';
function setup(first, adding = false) {
  s.adds = adding; s.first = first; $('first-back').hidden = first;
  $('callsign').value = s.callsign; $('known').replaceChildren(...places().map((one) => make('option', { value: one.address, textContent: one.name })), make('option', { value: OTHER })); drawFirst();
  $('known').value = adding ? OTHER : front.address || places()[0]?.address || OTHER; $('code').value = $('new-name').value = ''; untrust(); door(); screen('first'); (adding || s.callsign && first ? $('code') : $('callsign')).focus();
}
const FIRST = $('first-text').textContent;
function drawFirst() {
  const { first, adds } = s; write($('first-title'), first ? tr('See your people, and let them see you') : adds ? tr('Add a server') : tr('Your callsign'));
  write($('first-text'), first ? tr(FIRST) : adds ? tr('It has its own strangers, and friends who are there see you. Your other uplinks go on, and up to 5 can be on at once. You can be in one squad at a time.') : tr('It is the same on all your servers. Another one stops every uplink.'));
  $('known').lastElementChild.textContent = tr('Another one: paste its code'); write($('go-on'), $('new-server').hidden ? tr('Go on') : tr('Trust it and go on')); if (s.stranger) write($('new-server').firstChild, tr`${s.stranger} is new to you.`);
}
// What is wrong there, in the program's own words.
function wrongFirst(text = '') { s.firstProblem = text; write($('problem'), said(text)); }
function door() {
  const paste = $('known').value === OTHER; $('known-label').hidden = !s.first || !places().length; $('code-label').hidden = !paste; $('code').required = paste;
  $('callsign-label').hidden = s.adds && !!s.callsign; $('new-name-label').hidden = !s.adds;
}
function untrust() { s.next = false; $('new-server').hidden = true; write($('go-on'), tr('Go on')); wrongFirst(); }
$('known').onchange = () => { untrust(); door(); if ($('known').value === OTHER) $('code').focus(); }; $('code').oninput = $('callsign').oninput = untrust;
$('setup').onsubmit = (e) => { e.preventDefault(); wrongFirst(); if (s.next) return tell('trust'); const known = $('known').value; const callsign = $('callsign').value.trim(); if (callsign !== s.callsign) for (const one of ups()) one.own.stopping = true; tell('setup', { server: known === OTHER ? $('code').value.trim() : known, callsign, name: s.adds ? $('new-name').value.trim() || null : null }); };
$('first-back').onclick = () => { untrust(); screen(s.adds ? 'home' : 'settings'); };

// ---- the window itself

oncontextmenu = (e) => { if (!e.target.closest('input, textarea, #agree-list, pre')) e.preventDefault(); };
ondragover = ondrop = (e) => e.preventDefault();
$('bar').onpointerdown = (e) => { if (e.button === 0 && !e.target.closest('button')) tell('drag'); };
for (const edge of $('edges').children) edge.onpointerdown = (e) => { if (e.button === 0) tell('edge', { at: edge.dataset.at }); };
$('bar').ondblclick = (e) => { if (!e.target.closest('button')) tell('full'); };
$('full').onclick = () => tell('full'); $('dock').onclick = () => { docked(!s.docked); tell('dock', { on: s.docked }); };
function docked(yes) { s.docked = yes; body.dataset.docked = yes ? 'yes' : 'no'; $('dock').ariaLabel = $('dock').title = yes ? body.dataset.news === 'yes' ? tr('Update available. Whole window') : tr('Whole window') : tr('Dock: only the uplink, small beside the game'); mark($('dock'), yes ? 'undock' : 'dock'); $('full').hidden = yes; }
function fullScreen(yes) { s.full = yes; mark($('full'), yes ? 'part' : 'full'); $('full').ariaLabel = $('full').title = yes ? tr('Smaller again') : tr('Full screen'); body.dataset.full = yes ? 'yes' : 'no'; }
// Nothing gets larger with the window: a wide one has room for the table beside the people, and for more about each of them.
const broad = matchMedia('(min-width: 1240px)'); s.broad = broad.matches; broad.onchange = () => { s.broad = broad.matches; seat(); render(); };
// In a wide window, Incoming has no heading on the left, so its key stands below.
function seat() { if (broad.matches) $('advanced').before($('less')); else $('there').firstElementChild.append($('less')); } seat();
$('minimize').onclick = () => tell('minimize'); $('close').onclick = () => tell('close');
function loud(open) { $('loud').hidden = !open; $('sound').ariaExpanded = open; if (open) $('volume').focus(); }
$('sound').onclick = () => loud($('loud').hidden);
addEventListener('pointerdown', (e) => { if (!$('loud').hidden && !e.target.closest('#loud, #sound')) loud(false); });
function volume(level, muted, tellIt = true) {
  s.level = level; s.muted = muted; Sound.volume(level / 100); if (Sound.on === muted) Sound.mute(muted);
  const shown = muted ? 0 : level; [...$('levels').children].forEach((e, i) => e.classList.toggle('on', shown >= i * 20 + 5)); write($('level'), shown ? `${shown} %` : tr('Off')); $('sound').ariaLabel = tr`Sound: ${$('level').textContent}`;
  for (const e of document.querySelectorAll('input[type=range]')) e.value = level; for (const b of document.querySelectorAll('.mute')) { b.textContent = muted ? tr('Unmute') : tr('Mute'); b.style.cssText = lang === 'en' ? '' : 'width: auto; padding: 0 8px'; } // the key is as wide as the English word
  if (tellIt) { clearTimeout(s.saving); s.saving = setTimeout(() => tell('sound', { level, muted }), 400); }
}
function sounds(place) {
  place.querySelector('input').oninput = (e) => volume(+e.target.value, +e.target.value === 0); place.querySelector('input').onchange = () => Sound.play('relay', .8);
  place.querySelector('.mute').onclick = () => { volume(s.level || 25, !s.muted); Sound.play('relay', .8); };
}
// A sheet leaves the bar of an update free, so that nobody has to close it first. In the dock there is none.
new ResizeObserver(() => { const { height, bottom } = $('news').getBoundingClientRect(); if (height) body.style.setProperty('--under-news', `${bottom}px`); else body.style.removeProperty('--under-news'); }).observe($('news'));
function bulletin(m) { write($('news-title'), m.title ? said(m.title) : tr('Update')); write($('news-text'), said(m.text)); for (const [b, text] of [[$('news-yes'), m.yes], [$('news-no'), m.no]]) { b.hidden = !text; write(b, said(text)); } }
$('news-yes').onclick = () => tell('update', { yes: true }); $('news-no').onclick = () => tell('update', { yes: false });
function render() { within(front, draw); }
function draw() {
  if (s.screen === 'wait') return;
  drawSites(); drawStrip(); if (s.screen === 'home') { table(); lists(); } drawMenu(); drawSquad(); drawDuo(); if (s.sheets.at(-1) === 'friend-sheet') askable(); if (!$('pick').hidden) drawGoes(); drawWing(); Operation.draw(); if (s.screen === 'people') people();
  $('last-go').disabled = !s.now || lastBusy();
}
setInterval(render, 1000);
// What is set once and then stays, in another language.
AFRESH.push(() => {
  docked(s.docked); fullScreen(s.full); volume(s.level, s.muted, false); if ($('sound').disabled) $('sound').title = tr(SILENT); if (set.update) bulletin(set.update); listKey();
  if (s.sheets.includes('agree')) { agreement(); if (!$('agree-list').hidden) terms(); } if (s.sheets.includes('last')) drawLast($('last-rows').querySelector('input')?.value ?? '');
  if ($('known').options.length) { drawFirst(); wrongFirst(s.firstProblem); }
});

// ---- what the program says

let control = null;
const hear = {
  start(m) {
    show(sites[m.site]); Object.assign(s, { callsign: m.callsign ?? '', less: m.less, recall: m.recall }); speak(m.lang ?? navigator.language.slice(0, 2), false);
    volume(m.sound, m.muted, false); values(m.groups, m.rows); if (m.problem || !m.callsign || !m.server) { setup(true); wrongFirst(m.problem ?? ''); if (m.problem) $('go-on').disabled = true; }
  },
  trust(m) { s.next = true; s.stranger = bare(m.address); if (m.squad) { write($('trust-name'), s.stranger); return sheet('trust-sheet'); } $('new-server').hidden = false; $('new-server').title = m.fingerprint; drawFirst(); $('go-on').focus(); },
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
  left(m) { ownAgain(cols[m.net], []); Object.assign(cols[m.net], { needs: [], asks: false, due: false, terms: null, back: false, starts: false, squad: '' }); },
  terms(m) {
    const c = cols[m.net]; ownAgain(c, m.needs ?? []); Object.assign(c, { needs: m.needs ?? [], asks: m.asks, due: true, terms: m.id, text: m.terms, want: m.choice, back: m.back, starts: m.starts, squad: m.squad ?? '' }); joined(m);
    if (m.asks && !runs(c)) { if (here === front) { s.needsKey = ''; sheet('needs-sheet'); } Sound.play('here', .8); }
  },
  gives(m) { const c = cols[m.net]; Object.assign(c, { run: m.id, given: m.choice, want: m.asked ?? m.choice, text: m.terms }); },
  heard(m) { cols[m.net].heard = m.choice; },
  told(m) { cols[m.net].text = m.terms; },
  fresh() { s.fresh = true; render(); },
  renamed(m) { note(m.name, () => tr`is called ${m.callsign} now`, false, 'iff'); },
  ready(m) { const c = cols[m.net]; c.state = 'up'; c.down = false; Sound.play('relay', .6); },
  sent(m) {
    const c = cols[m.net]; if (!runs(c)) return; const first = !NETS.some((net) => cols[net].state === 'live' && !cols[net].pause), back = c.pause > 0, was = c.state;
    if (was !== 'live') c.since = performance.now();
    Object.assign(c, { state: 'live', pause: 0, down: false, again: false }); s.other = false;
    if (m.other && was !== 'live') Sound.always('slam'); else if (first) Sound.play('slam'); else if (was !== 'live') Sound.play('relay', .8);
    if (m.other && was !== 'live') say(first ? tr('An app started the uplink.') : tr`An app started the uplink to ${tr(WHO[m.net])}.`); else if (back) say(tr('The game is back, and so are you.'));
  },
  cut(m) { const c = cols[m.net]; if (c.state === 'live') { c.state = 'up'; if (!s.stopping) Sound.play('cut'); } c.pause = c.until = 0; c.again = !s.stopping; },
  notsent(m) { const c = cols[m.net]; c.state = 'up'; c.pause = 0; c.again = true; say(tr('Server not reached. Nothing was sent.'), true); },
  calledoff(m) { const c = cols[m.net]; if (c.state === 'up') c.again = true; },
  going() {},
  expired(m) { cols[m.net].again = true; if (!NETS.some((net) => cols[net].state === 'live')) { stop(); s.problem = word('The game did not start within 2 minutes. The uplink is off.'); } },
  paused(m) { cols[m.net].pause = performance.now() + m.seconds * 1000; if (!s.quieted) { s.quieted = true; Sound.play('cut'); setTimeout(() => { s.quieted = false; }, 3000); } },
  resumed() {},
  away(m) { if (!s.quieted) Sound.play(m.on ? 'cut' : 'relay'); if (m.on) { s.quieted = true; setTimeout(() => { s.quieted = false; }, 3000); } },
  gameover(m) {
    // Friends still get told that the player is not there. The others wait for a click.
    if (cols.iff.state === 'live') return void Object.assign(cols[m.net], { state: 'up', pause: 0, again: true });
    s.stopping = true; s.problem = word('The game did not return within 2 minutes. The uplink is off.'); },
  nogame(m) { const c = cols[m.net]; if (runs(c)) { c.state = 'up'; c.pause = 0; c.again = true; } },
  lost(m) { const c = cols[m.net]; c.down = true; Sound.play('release', .6); },
  // What the server says about itself. If this program is too old for it, there may be a new one already.
  met(m) { const old = m.fit === 'app' && s.met?.fit !== 'app'; s.met = m; if (old) tell('soon'); },
  back(m) { cols[m.net].down = false; Sound.play('relay', .8); },
  ended(m) {
    const c = cols[m.net], was = c.state === 'live'; Object.assign(c, { state: 'off', given: null, heard: null, run: 0, pause: 0, down: false, again: false, until: 0, problem: m.failed ? m.text : '' }); if (m.net === 'tacnet') { s.door = null; s.came.clear(); if (s.ally && s.ally.net !== 'stations' && s.ally.step !== 'done' && s.ally.step !== 'over') ally({ ...s.ally, step: 'over', text: word('Disconnected from the squad.') }); }
    if (m.closed) { c.problem = ''; if (m.failed) { s.squadProblem = m.text; Sound.play('release', .8); } say(said(m.text), m.failed); }
    if (m.net === 'stations') { s.duos.clear(); s.pals.clear(); if (s.duo?.pal) shut('duo'); } if (m.failed && !on()) s.problem = m.text;
    if (on()) return; if (was) Sound.play('cut'); s.stopping = false; s.fold = false; s.contacts = s.demo ? s.contacts : []; for (const net of NETS) { cols[net].skip = false; cols[net].problem = ''; }
  },
  error(m) {
    if (m.net) { Object.assign(cols[m.net], { due: false, terms: null }); if (m.net === 'tacnet') { s.squadProblem = m.text; return; } }
    if (s.sheets.at(-1) === 'site-sheet') { s.naming = false; return write($('site-problem'), said(m.text)); }
    if (s.screen === 'first' || s.screen === 'wait') { if (s.screen === 'wait') setup(true); for (const one of places()) one.own.stopping = false; wrongFirst(m.text); } else say(said(m.text), true);
  },
  now(m) {
    s.now = m; if (m.class !== s.cls) { const first = s.cls === undefined; s.cls = m.class; if (!first && m.class) { for (const e of [$('trim'), $('bar')]) { e.classList.remove('lit'); void e.offsetWidth; e.classList.add('lit'); } } paint(themeFor(m.class)); }
  },
  door(m) { const before = s.door; s.door = m; if (m.code) cols.tacnet.squad = m.code.slice(0, 5); if (m.closed && !before?.closed) say(tr('Too many wrong squad codes. Make a new code to let people join.'), true); else if (before?.code && m.code && m.code !== before.code) say(tr('The squad has a new code. The old one no longer works.')); },
  crew(m) { s.crew = m.others; },
  entered() { Sound.play('here', .6); }, joined(m) { cameIn(m); },
  wrong() { say(tr('Somebody tried to join your squad with a wrong code.'), true); },
  note(m) { say(said(m.text)); }, outside(m) { say(said(m.text)); },
  clocks() { say(tr('The clocks are out of sync. Sync the time in Windows on both computers.'), true); },
  // Whoever is there right after the player has come was there before.
  here(m) { if (m.net === 'tacnet' && cols.tacnet.since < performance.now() - 4000) s.came.set(m.name, performance.now()); if (m.net !== 'stations') Sound.play('here', .8); },
  signal() {}, gone(m) { if (m.net === 'tacnet') s.came.delete(m.name); },
  contacts(m) { if (m.demo) s.team = m.squad ?? null; s.contacts = m.contacts.map((c) => ({ ...c, name: c.friend_name ?? c.name })); // friends have the name that the player gave them
     if (s.demo !== !!m.demo) for (const one of places()) Object.assign(one.own, { folk: new Map(), recent: [] });
     s.nets = m.nets; s.demo = !!m.demo; s.toldAt = performance.now(); follow(); },
  friends(m) {
    s.friends = m.names; s.gives = new Map(m.names.map((name, i) => [name, m.gives[i] && new Set(m.gives[i])])); s.possible = m.possible; took(m.hands, m.names); if (m.problem) say(said(m.problem), true);
    if (!m.names.length) for (const one of places()) Object.assign(one.cols.iff, { due: false, terms: null, text: [] });
  },
  overture(m) { overture(m); },
  befriend(m) { if (m.net === 'stations') pal(m); else numbers(m); if (m.step !== 'wants' || m.net !== 'stations') Sound.play(m.step === 'wants' || m.step === 'compare' ? 'here' : 'relay', .8); },
  // An app holds its key for one of the three.
  held(m) { if (m.what === 'disconnect') return; s.other = true; Sound.play('relay', .8); Sound.charge(0); },
  letgo(m) {
    if (m.what === 'disconnect' || !s.other && !m.done) return; s.other = false; if (!m.done) { Sound.hush(); return; } Sound.charging = null; const c = cols[m.net]; if (m.what !== 'connect') return; if (!on()) s.fold = true;
    Object.assign(c, { state: 'going', given: { ...c.want }, run: c.terms, terms: null, problem: '' }); s.stopping = false; say(tr('An app is connecting.'));
  },
  // An app has set it.
  intent(m) { closePick(); s.intent = plain(m.intent); say(s.intent ? tr`An app set your status: ${intentText(s.intent)}.` : tr('An app removed your status.')); },
  drop() {}, grants(m) { for (const [net, grant] of Object.entries(m.nets)) cols[net].grant = grant; },
  update(m) { $('news').hidden = !m.text; body.dataset.news = m.text ? 'yes' : 'no'; docked(s.docked); bulletin(m); updates(m); },
  // It comes up without the keyboard, and a key that had it before must not get a press that is meant for the game.
  window(m) {
    if (m.do === 'show') { if (!s.held) document.activeElement?.blur(); if (performance.now() - (s.shownAt ?? -1e5) > 5000) say(tr('An app opened this window.')); s.shownAt = performance.now(); }
    else if (m.do === 'pin') pin(m.on); else if (m.do === 'full') fullScreen(m.on); else docked(m.on);
  }
};
// These are about the program, not about one server.
const ALL = new Set(['start', 'startup', 'sites', 'shown', 'noserver', 'begun', 'ready_to_start', 'trust', 'friends', 'hands', 'api', 'control', 'mirror', 'key', 'listeners', 'backup', 'update', 'now', 'readings', 'window', 'pressed', 'intent']);
function receive(m) { const one = !ALL.has(m.is) && m.site !== undefined && sites[m.site]; if (one) within(one, () => hear[m.is]?.(m)); else if (ALL.has(m.is) || m.site === undefined || !places().length) hear[m.is]?.(m); render(); }

const SILENT = word('Sound is not available');
addEventListener('DOMContentLoaded', () => {
  $('name').textContent = document.title; paint(NEUTRAL); languages(); build(); sounds($('loud')); volume(25, false, false);
  Sound.load().then(render).catch(() => { $('sound').disabled = true; $('sound').title = tr(SILENT); });
  tell('hello');
});
