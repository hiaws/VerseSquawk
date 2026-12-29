'use strict';
// The page shows what the program says and passes on what the player does. It decides nothing about
// what is sent. All text goes in as text, never as markup: names come from other players.
const $ = (id) => document.getElementById(id), body = document.body;
const make = (tag, set = {}, ...inside) => { const e = Object.assign(document.createElement(tag), set); e.append(...inside); return e; };
const drawn = (tag, set, ...inside) => { const e = document.createElementNS('http://www.w3.org/2000/svg', tag); for (const k in set) e.setAttribute(k, set[k]); e.append(...inside); return e; };
const tell = (what, more = {}) => window.ipc.postMessage(JSON.stringify({ do: what, ...more }));
const clamp = (v) => Math.max(0, Math.min(1, v)), ease = (t) => t * t * (3 - 2 * t), mix = (a, b, t) => a + (b - a) * t;
const HOLD = 2.6, HOLD_OFF = 1, GREEN = 'var(--green)', ROWS = 200, SIZES = { console: [440, 900], folded: [440, 760], wide: [860, 570], full: [900, 780], dock: [440, 168] };
const still = matchMedia('(prefers-reduced-motion: reduce)');
const clock = (ms) => new Date(ms).toLocaleTimeString('en-GB');

// The page's own words for the nets, from the one that reaches everybody to the closest. What a name means comes from the program.
const NETS = {
  stations: { sub: 'Your whole shard', always: ['that somebody is there'], choices: ['callsign', 'place'], fields: ['callsign', 'place'], keys: [], short: 'All stations' },
  iff: { sub: 'Friend or foe', always: ['in-game handle'], choices: ['callsign', 'ship', 'place'], fields: ['callsign', 'handle', 'ship', 'place'], keys: ['handle'], short: 'IFF' },
  tacnet: { sub: 'The squad\'s net', always: ['callsign', 'ship', 'status', 'condition'], choices: ['place', 'handle'], sealed: 'Handle for your friends: always, sealed', fields: ['callsign', 'handle', 'ship', 'place', 'status', 'condition'], keys: ['callsign', 'ship', 'status', 'condition'], short: 'Tacnet' }
};
// What the page says when the module is up, on air, and silent again.
const SAYS = {
  tacnet: ['You are in the squad. It sees that somebody is there, not who.', 'On air. The squad can see you.', 'Cut. You are silent now'],
  iff: ['The comms module is up. Nobody sees you yet.', 'On air. Your friends can see you.', 'Cut. Nobody sees you any more'],
  stations: ['The comms module is up. Nobody sees you yet.', 'On air. Strangers on your shard can see you.', 'Cut. Nobody sees you any more']
};
const NO_SHARD = 'Comm array disconnected. You are on no shard: enter the game world, and it reconnects by itself.';
const NO_LOG = 'If you are in the game world already, switch on "Game Telemetry Debug Info" in the game, under Options > Comms, FOIP, VR & Head Tracking.';
const QUIET = 18; // seconds. Who has nothing new to say is still heard every 15
const LABEL = { place: 'location', handle: 'handle', callsign: 'callsign', ship: 'ship', status: 'status', condition: 'condition' };
const HINT = { handle: 'Shows everybody your in-game handle. Your friends see it either way' };

// Each net has its own module, which is off, or up: connected with the terms that the player agreed to.
// The switch under the nets (the breaker) brings it up and ends it, the big button only transmits. `phase`
// says how far either of them is: with the module off it belongs to the switch, else to the big button.
const module = (choice) => ({
  up: false, down: false, agreed: 0, agreedAt: 0, phase: 'safe', p: 0, since: 0, held: false, step: 0, linking: 0, shut: 0, terms: null, text: [], starts: true, group: '', server: '', callsign: '', door: null,
  others: 0, faded: new Set(), sent: null, last: null, repeat: null, beatAt: 0, note: '', shard: '', back: false, left: false, pause: 0, goes: 0, choice,
  outer: 0, foreign: false, grant: 'none' // since when another program holds the button, whether it began the transmission, and what it may do
});
const modules = { stations: module({ callsign: false, handle: false, ship: false, place: false }), iff: module({ callsign: true, handle: false, ship: false, place: false }), tacnet: module({ callsign: true, handle: false, ship: false, place: false }) };
// `s` is what the window shows, with the module of the net that is in front.
const s = {
  net: 'tacnet', away: false, screen: 'setup', tab: 'terms', size: 'console', hit: 0, wipe: 0, spin: 0, turn: 0, power: 0, gain: .82, surge: 0, lit: '', now: null, cls: undefined,
  members: [], silent: 0, gone: 0, tuned: 0, muted: 0, lead: false, nocallsigns: false, told: false, ally: null, servers: [], possible: false, friends: [], gives: new Map(), names: {}, newest: true, code: false, full: false, monitor: true, fold: false, peek: false, only: false, rows: [], watching: false, variety: 'mixed', mirror: false, actions: false, known: false, watch: true, from: 'setup',
  applied: '', refused: '', parting: false, off: 0 // the squad code that the program has, why it did not take it, and how far the switch is held to end it
};
for (const key of Object.keys(modules.tacnet)) Object.defineProperty(s, key, { get: () => modules[s.net][key], set: (v) => { modules[s.net][key] = v; } });
const all = Object.values(modules), onAir = () => all.some((m) => m.phase === 'live' || m.phase === 'lost'), running = () => all.filter((m) => m.up || m.phase === 'linking').length;
// Does something for a net that may not be the one in front. Then nothing of it is drawn.
function within(id, act) {
  if (!id || id === s.net) return act();
  const front = s.net; s.net = id; s.away = true;
  try { act(); } finally { s.net = front; s.away = false; }
  show();
}
// Brings a net to the front. The others go on as they are.
function front(id) {
  if (id === s.net || arming()) return;
  s.net = repeater.view = id; s.hit = s.surge = 0; s.parting = s.guided = false; s.off = 0; terms(); choices(); show();
}
const ready = () => s.up ? !s.down : s.terms !== null;
const busy = () => s.phase !== 'safe';
// The player holds a button. While another program does, the rest of the window still works.
const arming = () => s.phase === 'arming' && !s.outer;
// On All stations, without a shard: nobody can be reached.
const cutOff = () => s.net === 'stations' && (s.up ? !s.down && s.shard === 'none' : !!s.now && !s.now.shard);
const net = () => NETS[s.net];
// IFF without a friend: there is nobody to connect for.
const lonely = () => s.net === 'iff' && !s.friends.length;
// The terms and the log can be hidden. What the player has to read comes out for that long.
const hidden = () => s.fold && !s.peek;
// A net that is not set up yet takes server and callsign from the one that is.
const setUp = (id) => { const m = modules[id]; if (!s.recall && m.terms === null && !m.up && m.phase === 'safe' && !(id === 'iff' && !s.friends.length)) tell('choose', { net: id, choice: m.choice }); };

// ---- what the player does

function press() {
  if (s.outer) return tell('cut', { net: s.net }); // the player at the window decides
  if (s.phase === 'safe') {
    if (s.goes) { s.goes = 0; tell('cut', { net: s.net }); s.note = 'Called off, nothing sent'; Sound.play('release', .8); return show(); }
    if (!s.up && s.size === 'dock') return size(s.undocked), tab('terms'); // nobody agrees to what they cannot see
    if (!ready()) return Sound.play('relay', .5);
    if (s.up && !s.now?.game) { s.note = ''; Sound.play('relay', .5); return show(); }
    if (s.up && s.net === 'stations' && s.shard !== 'ready') { s.note = s.shard === 'tuning' ? 'Tuning in, a moment' : ''; Sound.play('relay', .5); return show(); }
    if (!s.up && s.net === 'tacnet' && !s.back && (unfinished() || s.refused)) { Sound.play('relay', .5); setTimeout(() => $('group').focus()); look($('entry')); return; }
    if (!s.up && hidden()) { s.peek = true; tab('terms'); fit(); s.note = 'Read the terms, then hold'; Sound.play('relay', .6); return show(); }
    if (!s.up) tab('terms');
    s.phase = 'arming'; s.held = true; s.foreign = false; s.step = 0; s.note = ''; aim();
    Sound.play('relay', .8); Sound.charge(s.p, s.up ? 'charge' : 'spinup');
  } else if (s.phase === 'arming') { // pressed again while it runs down
    s.held = true; Sound.charge(s.p, s.up ? 'charge' : 'spinup');
  } else {
    const early = s.phase === 'linking';
    if (early) s.note = 'Called off, nothing sent';
    tell(s.up ? 'cut' : 'disconnect', { net: s.net });
    if (early && s.up) { s.phase = 'safe'; s.p = 0; Sound.play('release', .8); } // the program may not even have begun
  }
  show();
}
const look = (e) => { e.classList.remove('look'); void e.offsetWidth; e.classList.add('look'); };
const release = () => { if (arming() && s.held) { s.held = false; Sound.hush(); Sound.play('release', .9); } };
// Ending the connection wants a hold of its own: a slip must not cost the squad.
const part = () => { if (!s.up || arming() || s.parting && !s.guided) return; s.parting = true; s.guided = false; s.off = 0; Sound.play('relay', .7); show(); };
const stay = () => { if (!s.parting || s.guided) return; s.parting = false; Sound.play('release', .5); if (s.up && s.phase === 'safe') s.note = 'Hold the switch for a second'; show(); };
// The big button does nothing for a module that is off, but shows where to switch it on.
const fire = () => { if (s.up) return press(); if (walled()) wall(false); if (s.size === 'dock') return size(s.undocked), tab('terms'); Sound.play('relay', .5); look($('breaker')); };
// A button ends only its own hold: pressing one takes the focus from the other, which is no letting go.
// The program knows of every hold: another program has to wait then, and a cut in the meantime ends it.
function holds(button, down, end, byKey = true) {
  let mine = false; const up = () => { if (mine) { mine = false; end(); tell('hold', { on: false }); } }, begin = (key) => { mine = true; down(key); tell('hold', { on: true }); };
  button.onpointerdown = (e) => { if (e.button === 0) { button.setPointerCapture(e.pointerId); begin(false); } };
  button.onpointerup = button.onpointercancel = button.onblur = up;
  button.onkeydown = (e) => { if (e.key === ' ' || e.key === 'Enter') { e.preventDefault(); if (!e.repeat && byKey) begin(true); } };
  button.onkeyup = up;
}
// A button that fills while it is held, and agrees to something once it is full. `about` says to what: if
// that changes meanwhile, the hold ends.
function slow(button, about, done, byKey = true, seconds = HOLD) {
  let p = 0, held = false, last = 0, what = '', going = false;
  const turn = (now) => {
    const dt = clamp((now - last) / 1000); last = now; if (about() !== what) held = false;
    p = clamp(held ? p + dt / seconds : p - dt / .35); button.style.setProperty('--p', p.toFixed(3));
    if (p >= 1) { held = false; done(); }
    going = held || p > 0; if (going) requestAnimationFrame(turn);
  };
  holds(button, () => { what = about(); held = !!what; Sound.play('relay', .6); if (!going) { going = true; last = performance.now(); requestAnimationFrame(turn); } }, () => { if (held) { held = false; Sound.play('release', .6); } }, byKey);
}
const letGo = () => { release(); stay(); };
holds($('fire'), fire, release); holds($('fire-small'), fire, release); holds($('fire-wall'), fire, release); holds($('off-small'), part, stay);
holds($('breaker'), () => s.up ? part() : press(), letGo);
oncontextmenu = (e) => { if (!e.target.closest('input,textarea,#text,#rows')) e.preventDefault(); };
ondragover = ondrop = (e) => e.preventDefault();
$('bar').onpointerdown = (e) => { if (e.button === 0 && !e.target.closest('button')) tell('drag'); };
$('minimize').onclick = () => tell('minimize');
$('close').onclick = () => tell('close');
$('pin').onclick = () => { const on = $('pin').ariaPressed !== 'true'; $('pin').ariaPressed = on; tell('pin', { on }); };
$('sound').onclick = () => { const on = !Sound.on; Sound.mute(!on); $('sound').ariaPressed = on; if (on) Sound.play('relay', .6); };
function size(name) { if (name === 'dock') s.undocked = s.size; s.size = name; fit(); show(); }
// The monitor stands beside the console, and its wall needs room of its own, so the window grows for them.
function fit() {
  const { size } = s, full = walled() || s.screen === 'drawers' && size !== 'dock', wide = full || size === 'wide', beside = !full && bayed(), base = SIZES[full ? 'full' : size === 'console' && hidden() ? 'folded' : size], want = [base[0] + (beside ? BAY : 0), base[1]].join();
  body.dataset.size = wide ? 'wide' : size; body.dataset.full = full ? 'yes' : 'no'; body.dataset.wall = walled() ? 'yes' : 'no'; body.dataset.bay = beside ? 'yes' : 'no'; body.dataset.fold = hidden() ? 'yes' : 'no';
  $('dock').textContent = size === 'dock' ? 'Open' : 'Dock'; $('wide').textContent = wide ? 'Narrow' : 'Wide'; $('wide').hidden = size === 'dock' || full;
  $('bay-on').hidden = s.monitor; $('fold').textContent = hidden() ? 'Show' : 'Hide';
  if (s.fits !== want) { if (s.fits || size !== 'console') { const [width, height] = want.split(',').map(Number); tell('size', { width, height }); } s.fits = want; }
}
// On all pages without the big button: everything off the air, and nothing on its way there.
$('stop').onclick = () => { for (const [net, m] of Object.entries(modules)) if (m.up || m.phase !== 'safe') tell('cut', { net }); };
$('dock').onclick = () => { if (!arming()) size(s.size === 'dock' ? s.undocked : 'dock'); };
$('wide').onclick = () => size(s.size === 'wide' ? 'console' : 'wide');
function tab(name) { s.tab = body.dataset.tab = name; for (const t of ['terms', 'log', 'ally']) $('tab-' + t).ariaSelected = t === name; }
function fold(on) { s.peek = false; if (on !== s.fold) { s.fold = on; tell('fold', { on }); } fit(); show(); }
// The tab in front hides what is under it, any other one shows itself.
for (const t of ['terms', 'log', 'ally']) $('tab-' + t).onclick = () => { if (arming()) return; Sound.play('relay', .4); if (hidden()) { tab(t); fold(false); } else if (s.tab === t) fold(true); else { tab(t); show(); } };
$('fold').onclick = () => { if (arming()) return; Sound.play('relay', .4); if (!hidden() && s.ally) tab('ally'); fold(!hidden()); };
$('leave').onclick = () => {
  if (busy() || s.up) return;
  // With nothing connected this is for all nets, else only for the one in front.
  const alone = !running(); tell('leave', { net: alone ? null : s.net }); for (const m of alone ? all : [modules[s.net]]) m.terms = null;
  if (alone) s.net = 'tacnet'; if (s.net === 'tacnet') blank(); $('for').textContent = alone ? 'Server and callsign' : `Server and callsign for ${net().short}`; $('problem').textContent = ''; servers(); screen('setup');
};
async function copy(button, text) {
  const said = button.textContent;
  try { await navigator.clipboard.writeText(text); } catch { const t = make('textarea', { value: text }); body.append(t); t.select(); document.execCommand('copy'); t.remove(); }
  button.textContent = 'Copied'; setTimeout(() => button.textContent = said, 1500);
}
$('invite').onclick = () => copy($('invite'), modules.tacnet.door?.invite ?? '');
$('copy-code').onclick = () => copy($('copy-code'), modules.tacnet.door?.code ?? '');
$('group-code').onclick = () => { s.code = !s.code; show(); };
// The first five only name the squad. The last four are the secret.
const covered = (code) => s.code ? code : code.slice(0, 6) + '••••';
// What cannot be taken back asks for a second click.
function twice(button, sure, act) {
  let said = '', asked = 0;
  button.onclick = (e) => { e.preventDefault(); if (button.form && !button.form.reportValidity()) return; clearTimeout(asked); if (asked) { asked = 0; button.textContent = said; act(); } else { said = button.textContent; button.textContent = sure; asked = setTimeout(() => { asked = 0; button.textContent = said; }, 3000); } };
}
twice($('new-code'), 'Really new?', () => tell('newcode'));
$('copy-mine').onclick = () => copy($('copy-mine'), $('mine').value);
// A typed code gets its capitals and its dash. A pasted invite, which has a dot, stays as it is.
const invited = () => $('group').value.includes('.'), unfinished = () => !invited() && ![0, 10].includes($('group').value.length);
const blank = () => { $('group').value = s.applied = s.refused = ''; };
// The program gets it as soon as it is complete, and answers with the terms for that squad.
function squad() {
  const code = $('group').value; if (!unfinished() && code !== s.applied) { s.applied = code; s.refused = ''; modules.tacnet.terms = null; tell('squad', { code }); } else if (unfinished()) s.refused = '';
  show();
}
$('fresh').onclick = () => { $('group').value = ''; squad(); $('group').focus(); };
twice($('quit'), 'Really leave?', () => { const m = modules.tacnet; m.left = true; m.terms = null; blank(); tell('squad', { code: '' }); if (!m.up) { m.left = false; event('You left the squad.'); } });
$('group').oninput = () => {
  const field = $('group'), end = field.selectionStart === field.value.length;
  if (invited()) { field.value = field.value.trim(); return squad(); }
  const at = field.selectionStart, plain = field.value.toUpperCase().replace(/[^A-Z0-9]/g, '').slice(0, 9), text = plain.length > 5 ? plain.slice(0, 5) + '-' + plain.slice(5) : plain;
  if (text !== field.value) { field.value = text; if (!end) field.setSelectionRange(at, at); }
  squad();
};
const OTHER = 'other';
function servers() {
  $('servers').replaceChildren(...s.servers.map((a) => make('option', { value: a, textContent: a.replace(/^https?:\/\//, '') })), make('option', { value: OTHER, textContent: 'Another server: paste its code' }));
  $('servers').value = s.servers.includes(s.server) ? s.server : s.servers[0] ?? OTHER; door();
}
$('servers').onchange = () => { door(); if ($('servers').value === OTHER) $('code').focus(); };
function door() { // which fields the first page needs
  const paste = $('servers').value === OTHER;
  $('servers').hidden = $('servers-label').hidden = !s.servers.length; $('code').hidden = $('code-label').hidden = !paste; $('code').required = paste;
}
$('setup').onsubmit = (e) => {
  e.preventDefault(); $('problem').textContent = ''; s.callsign = $('callsign').value.trim();
  const known = $('servers').value, typed = $('code').value.trim();
  s.group = ''; s.server = known === OTHER ? '' : known;
  if (s.net === 'tacnet') { blank(); if (known === OTHER && typed.startsWith('tpi')) $('group').value = s.applied = typed; } // an invite goes on to the squad
  tell('join', { net: s.net, server: known === OTHER ? typed : known, code: '', callsign: s.callsign, choice: s.choice });
};
$('to-console').onclick = () => { const other = Object.keys(modules).find((id) => modules[id].up || modules[id].terms !== null); if (other) { s.net = other; terms(); screen('console'); choices(); } };
$('add').onclick = () => { s.adding = true; $('friend-problem').textContent = ''; show(); $('friend-name').focus(); };
$('add-off').onclick = () => { s.adding = false; $('friend-problem').textContent = ''; show(); };
$('pass').onclick = () => { $('why').textContent = s.now?.ended ?? ''; screen('passphrase'); $('secret').focus(); };
$('later').onclick = () => { $('secret').value = ''; screen('console'); };
$('gear').onclick = () => { if (arming()) return; if (s.screen === 'settings') return screen(s.from); if (['setup', 'console', 'recall'].includes(s.screen) && !s.booting) { s.from = s.screen; screen('settings'); } };
$('from-settings').onclick = () => screen(s.from);
$('mirror').onclick = () => { if (s.mirror) s.actions = false; tell('mirror', { on: !s.mirror, actions: false }); };
$('mirror-actions').onclick = () => { s.actions = !s.actions; tell('mirror', { on: true, actions: s.actions }); };
$('api').onclick = () => { if (s.api) tell('api', { on: !s.api.on, port: s.api.port }); };
$('api-port').oninput = () => { $('api-port').value = $('api-port').value.replace(/\D/g, ''); switches(); };
$('api-port').onkeydown = (e) => { if (e.key === 'Enter' && !$('api-set').disabled) $('api-set').click(); };
const listed = (id = 'api-port') => { const port = +$(id).value; return port >= 1024 && port <= 65535 ? port : 0; };
$('api-set').onclick = () => tell('api', { on: true, port: listed() });
// How many of each, and what happens to them. A change counts at once.
const cast = () => ({ ...Object.fromEntries(['friends', 'squad', 'strangers'].map((kind) => [kind, Math.max(0, Math.min(30, Math.floor(+$('demo-' + kind).value) || 0))])), variety: s.variety });
$('demo').onclick = () => tell('demo', { on: !s.api.demo, cast: cast() });
$('board').onclick = () => { if (!s.api.demo) tell('demo', { on: true, cast: cast() }); tell('board'); };
const recast = () => { if (s.api?.demo) tell('demo', { on: true, cast: cast() }); switches(); };
for (const kind of ['friends', 'squad', 'strangers']) $('demo-' + kind).onchange = () => { $('demo-' + kind).value = cast()[kind]; recast(); };
for (const b of $('variety').children) b.onclick = () => { s.variety = b.dataset.variety; Sound.play('relay', .4); recast(); };
$('control').onclick = () => { if (s.control) tell('control', { on: !s.control.on, port: listed('control-port') || s.control.port }); }; // another port can be typed before
$('control-port').oninput = () => { $('control-port').value = $('control-port').value.replace(/\D/g, ''); switches(); };
$('control-port').onkeydown = (e) => { if (e.key === 'Enter' && !$('control-set').disabled) $('control-set').click(); };
$('control-set').onclick = () => tell('control', { on: true, port: listed('control-port') });
// One passphrase for the API, the control and the mirror. Only if there is one already, a new one costs something.
twice($('key-new'), 'Really new?', () => tell('rekey'));
{ const sure = $('key-new').onclick; $('key-new').onclick = (e) => s.known ? sure(e) : tell('rekey'); }
$('key-copy').onclick = () => copy($('key-copy'), $('key-secret').value);
for (const b of document.querySelectorAll('.to-key')) b.onclick = () => { $('dev').open = true; $('key').scrollIntoView({ block: 'start', behavior: 'smooth' }); if (s.known) $('key-new').focus({ preventScroll: true }); else tell('rekey'); };
$('copy-file').onclick = () => copy($('copy-file'), s.api.file);
$('copy-example').onclick = () => copy($('copy-example'), $('example').textContent);
$('licences').ontoggle = async () => { const text = $('licences').lastChild; if ($('licences').open && !text.textContent) text.textContent = await (await fetch('/licences.txt')).text(); };
$('watch').onclick = () => tell('watch', { on: !s.watch });
$('look').onclick = () => { $('update-note').textContent = 'Asking GitHub'; tell('look'); };
$('news-yes').onclick = () => tell('update', { yes: true });
$('news-no').onclick = () => tell('update', { yes: false });
function switches() {
  const api = s.api; if (api) {
    for (const [id, on, text] of [['api', api.on, `API: ${api.on ? 'on' : 'off'}`], ['demo', api.demo, `Demo: ${api.demo ? 'on' : 'off'}`]]) { $(id).ariaPressed = on; $(id).textContent = text; }
    $('demo').disabled = $('board').disabled = api.off; $('api-set').disabled = !api.on || !listed() || listed() === api.port; $('dev-state').textContent = api.demo ? 'Demo is on' : '';
    $('api-state').textContent = api.problem ?? (!api.on && !api.off ? 'Closed, because there is no passphrase yet. Switch it on to make one.' : !api.on ? 'No program can read anything.' : api.open ? `Open at http://127.0.0.1:${api.port}${api.demo ? ', with made-up players' : ''}.` : `Opens at http://127.0.0.1:${api.port} with the first net or the demo.`); $('api-state').className = api.problem ? 'bad' : '';
  }
  const c = s.control, allowed = Object.keys(modules).filter((id) => modules[id].grant !== 'none'); if (c) {
    $('control').ariaPressed = c.on; $('control').textContent = `Control: ${c.on ? 'on' : 'off'}`; $('control-set').disabled = !c.on || !listed('control-port') || listed('control-port') === c.port;
    $('control-state').textContent = c.problem ?? (!c.on ? 'No program can switch anything.' : c.open ? `Open at http://127.0.0.1:${c.port}.` : 'Not open.'); $('control-state').className = c.problem ? 'bad' : '';
    $('control-more').hidden = !c.on;
    $('lent').replaceChildren(...!c.on ? [] : !allowed.length ? [make('p', { className: 'quiet', textContent: 'They may not connect or transmit on any net yet. You allow it at the end of the terms of each net.' })] : allowed.map((id) => make('div', { className: 'row' }, make('span', { textContent: `${NETS[id].short}: ${modules[id].grant === 'given' ? 'may connect and transmit' : 'paused, because you cut or disconnected'}` }), ...(modules[id].grant === 'paused' ? [make('button', { type: 'button', className: 'small', textContent: 'Allow again', onclick: () => tell('allow', { net: id }) })] : []), make('button', { type: 'button', className: 'small', textContent: 'Take back', onclick: () => tell('takeback', { net: id }) }))));
  }
  const secret = $('key-secret').value; for (const id of ['key-secret', 'key-copy']) $(id).hidden = !secret; $('key-state').hidden = !!secret;
  $('key-state').textContent = s.keyProblem ?? (s.known ? 'There is one.' : 'There is none yet.'); $('key-state').className = s.keyProblem ? 'bad' : ''; if ($('key-new').textContent !== 'Really new?') $('key-new').textContent = s.known ? 'New passphrase' : 'Make one';
  $('key-note').textContent = secret ? 'Shown only now, until you leave the settings. Paste it into your programs.' : s.known ? 'It is not shown again. If you have lost it, make a new one. Then all programs that use it need the new one, and what they may do on your nets ends.' : 'Without one, the API and the control stay closed.';
  $('mirror-note').textContent = s.known ? "The game's passphrase works here, and VerseSquawk's own too." : "The game's passphrase works here. You can also make one of VerseSquawk's own."; for (const b of document.querySelectorAll('.to-key')) b.textContent = s.known ? 'Show where' : 'Make one';
  const set = (id, on, text) => { $(id).ariaPressed = on; $(id).textContent = text; };
  for (const b of $('variety').children) b.ariaPressed = b.dataset.variety === s.variety;
  set('mirror', s.mirror, `Mirror: ${s.mirror ? 'on' : 'off'}`); set('mirror-actions', s.mirror && s.actions, `Actions in the game: ${s.mirror && s.actions ? 'allowed' : 'refused'}`); $('mirror-actions').disabled = !s.mirror;
  set('watch', s.watch, `Look for updates: ${s.watch ? 'on' : 'off'}`); $('gear').dataset.on = s.mirror || s.api?.demo ? 'yes' : 'no';
  const n = s.listeners ?? 0; if (!s.mirrorProblem) $('mirror-state').textContent = s.mirror ? `Open at 127.0.0.1:${s.port}. ${n ? `${n} ${n === 1 ? 'program listens' : 'programs listen'}.` : 'No program listens right now.'}` : '';
}
$('by-code').onsubmit = (e) => { e.preventDefault(); s.befriending = true; tell('befriend', { name: $('friend-name').value, code: $('friend-code').value }); };
const noted = (text, bad) => { $('backup-note').textContent = text; $('backup-note').className = bad ? 'bad' : ''; };
$('backup').onsubmit = (e) => {
  e.preventDefault(); const password = $('backup-password').value, same = password === $('backup-again').value;
  $('backup').reset(); if (!same) return noted('The two passwords were not the same. Type them again.', true);
  noted('Saving'); tell('backup', { password });
};
$('restore').onsubmit = (e) => e.preventDefault();
twice($('restore-go'), 'Really replace everything here', () => {
  const file = $('restore-file').files[0], password = $('restore-password').value; $('restore').reset();
  if (!file) return; if (file.size > 1e6) return noted('This is not a backup file.', true);
  const reader = new FileReader(); noted('Reading');
  reader.onload = () => tell('restore', { data: reader.result.split(',')[1] ?? '', password }); reader.onerror = () => noted('The file could not be read.', true);
  reader.readAsDataURL(file);
});
$('trust').onsubmit = (e) => { e.preventDefault(); tell('trust'); };
$('passphrase').onsubmit = (e) => { e.preventDefault(); tell('passphrase', { text: $('secret').value }); $('secret').value = ''; screen('console'); };
for (const back of document.querySelectorAll('.back')) back.onclick = () => { tell('leave', { net: s.net }); if (s.net === 'tacnet') blank(); screen('setup'); };
function screen(name) {
  const other = all.some((m) => m.up || m.terms !== null); $('to-console').hidden = !other;
  if (name === 'setup' && !other && s.screen !== 'settings') { s.now = null; s.cls = undefined; paint(NEUTRAL); $('maker').textContent = 'On foot'; $('craft').textContent = 'No ship detected'; $('pass').hidden = true; $('who').textContent = ''; }
  if (name !== 'settings') { $('key-secret').value = ''; switches(); }
  s.screen = body.dataset.screen = name; $('dock').disabled = name !== 'console'; if (name !== 'console' && s.size === 'dock') size(s.undocked); fit(); show(); }

// The nets, and what the player chose for the one in front.
function choices() {
  if (s.away) { s.states = ''; return; } // it is about another net than the one that is drawn
  const off = busy();
  for (const place of document.querySelectorAll('.nets')) {
    place.replaceChildren(...Object.keys(NETS).map((id) => ({ id, name: s.names[id]?.name ?? id, sub: id === 'iff' && !s.friends.length ? 'Add a friend' : NETS[id].sub })).map((n) => {
      const m = modules[n.id], state = m.phase === 'live' ? 'On air' : m.pause ? 'Paused' : m.phase === 'lost' || m.down ? 'Link lost' : m.up ? 'Connected' : '';
      const b = make('button', { type: 'button', disabled: arming(), title: s.names[n.id]?.meaning ?? '' }, n.name, make('small', { textContent: state || n.sub }));
      b.ariaPressed = n.id === s.net; b.dataset.lent = m.grant; if (m.grant !== 'none') b.title += m.grant === 'given' ? ' Other programs may connect and transmit here.' : ' Paused for other programs.'; b.dataset.state = { 'On air': 'live', 'Link lost': 'lost', Paused: 'lost', Connected: 'up' }[state] ?? 'off';
      b.onclick = () => {
        if (arming() || n.id === s.net) return;
        Sound.play('relay', .7); front(n.id); setUp(n.id);
      };
      return b;
    }));
  }
  const lost = cutOff(); for (const p of document.querySelectorAll('.meaning')) { p.textContent = lost ? NO_SHARD : s.names[s.net]?.meaning ?? ''; p.classList.toggle('warn', lost); }
  for (const p of document.querySelectorAll('p.always')) p.textContent = ['Always: ' + net().always.join(', '), net().sealed].filter(Boolean).join('.\n');
  $('strip-net').textContent = s.names[s.net]?.name ?? '';
  for (const place of document.querySelectorAll('.choices')) {
    place.replaceChildren(...net().choices.map((key) => {
      const on = s.choice[key];
      const b = make('button', { type: 'button', textContent: `${LABEL[key]}: ${on ? 'yes' : 'no'}`, disabled: off, title: HINT[key] ?? '' });
      b.ariaPressed = on;
      b.onclick = () => { if (busy()) return; s.choice[key] = !on; Sound.play('relay', .5); changed(); };
      return b;
    }));
  }
  relight();
}
function changed() {
  if (s.up) s.note = 'Changed. Agree again'; if (!lonely()) { s.terms = null; tell('choose', { net: s.net, choice: s.choice }); }
  choices(); show();
}

// ---- the log. It is only in this window and gone when it closes.

function row(kind, what, more = '', time = Date.now()) {
  const list = $('rows');
  const li = make('li', { className: more }, make('time', { textContent: clock(time) }), make('span', { className: 'kind', textContent: kind }), make('span', { className: 'what', textContent: what }));
  list.append(li);
  while (list.children.length > ROWS) list.firstChild.remove();
  if (s.newest) list.scrollTop = list.scrollHeight;
  return li;
}
// The newest line stays in view, unless the player scrolled up to read.
$('rows').onscroll = () => { const list = $('rows'); if (list.clientHeight) s.newest = list.scrollTop + list.clientHeight > list.scrollHeight - 12; };
new ResizeObserver(() => { if (s.newest) $('rows').scrollTop = $('rows').scrollHeight; }).observe($('rows'));
const event = (what, bad) => { s.repeat = null; if (running() > 1 || s.away) what = `${net().short}: ${what}`; row('--', what, bad ? 'bad' : ''); $('foot').textContent = what; };
// A value and where it is, such as "condition.craft.hull 90".
const flat = (o, at = '') => Object.entries(o ?? {}).flatMap(([k, v]) => v && typeof v === 'object' && !Array.isArray(v) ? flat(v, at + k + '.') : [[at + k, Array.isArray(v) ? v.join('/') || 'none' : v]]);
const parts = (m) => new Map([...flat(m.all), ...flat(m.friends).map(([k, v]) => [(s.net === 'iff' ? '' : 'for friends: ') + k, v])]);
function transmitted(m) {
  const now = parts(m), by = running() > 1 ? net().short + ': ' : '';
  if (!s.last) { const v = seenBy(m); row('SENT', by + ([v.callsign, v.handle, v.ship, v.place, v.status, condition(v.condition)].filter(Boolean).join(', ') || 'That somebody is there'), 'out', m.time); s.repeat = null; } // the first one in full, then what is different
  else if (m.changed) {
    const news = [...now].filter(([k, v]) => s.last.get(k) !== v).map(([k, v]) => `${k} ${v}`).concat([...s.last.keys()].filter((k) => !now.has(k)).map((k) => `${k} left out`));
    row('SENT', by + 'Changed: ' + news.join(', '), 'out', m.time); s.repeat = null;
  }
  else if (!s.repeat) s.repeat = { n: 1, li: row('SENT', by + 'The same again', 'out same', m.time) };
  else { s.repeat.n++; const [time, , what] = s.repeat.li.children; time.textContent = clock(m.time); what.textContent = `${by}The same again, ${s.repeat.n} times`; }
  s.last = now; s.sent = m; s.beatAt = performance.now(); if (s.away) return;
  if (s.size === 'dock') { const v = seenBy(m); $('foot').textContent = 'Sent: ' + ([v.ship, v.status, v.place].filter(Boolean).join(', ') || v.handle || 'nothing about you'); }
  if (!still.matches) for (const id of ['badge', 'fire', 'fire-small', 'fire-wall', 'strip-checks']) { $(id).classList.remove('beat'); void $(id).offsetWidth; $(id).classList.add('beat'); }
}
const seenBy = (m) => s.net === 'iff' ? m?.friends ?? {} : { ...m?.all, handle: m?.all?.handle ?? (m?.friends?.handle && m.friends.handle + (s.friends.length ? ' (friends only)' : ' (friends only, you have none)')) };
function condition(c) {
  if (!c) return '';
  const k = c.craft ?? {}, some = (label, v) => v === undefined ? [] : [label + v];
  return [...some('HP ', c.hp), ...some('hull ', k.hull), ...(k.shields?.length ? ['shields ' + Math.round(k.shields.reduce((a, b) => a + b) / k.shields.length)] : []), ...some('fuel ', k.hydrogen), ...some('quantum ', k.quantum), ...some('', k.mode)].join(', ');
}

// ---- the list of all values: everything the game says, and where it goes

// Whether a net has this value in its messages: 'open', 'seal' if only friends can open it, or nothing.
const shares = (id, key) => { const top = key.split('.')[0]; return id === 'iff' && (top === 'callsign' ? !s.friends.length : s.friends.every(custom)) ? '' : NETS[id].keys.includes(top) || NETS[id].choices.includes(top) && modules[id].choice[top] ? 'open' : id === 'tacnet' && top === 'handle' && s.friends.length ? 'seal' : ''; };
const within2 = (o, key) => key.split('.').reduce((at, name) => at?.[name], o) !== undefined;
const chip = (text, kind = '', title = '') => ({ text, kind, title });
// The chips for a value from the game, by the names it has in the messages.
function chips(keys, at) {
  const names = s.friends.filter((name) => s.gives.get(name)?.has(at)), iff = modules.iff.phase === 'live' && modules.iff.sent;
  const apart = names.length ? [chip(names.length > 1 ? `${names.length} friends` : names[0], iff ? 'now' : '', `Only on IFF, by your choice for ${names.join(', ')}`)] : [];
  return Object.keys(NETS).flatMap((id) => {
    if (keys.includes('shard')) return id === 'stations' ? [chip('Strangers: a key only', modules[id].up ? 'now' : '', 'The name of the shard is not sent. A key is made from it, which only those on the same shard have')] : [];
    const m = modules[id], live = m.phase === 'live' && m.sent, now = live && keys.find((key) => within2(m.sent.all, key) || within2(m.sent.friends, key)), kinds = keys.map((key) => shares(id, key)), open = kinds.includes('open') || now && keys.some((key) => within2(m.sent.all, key));
    return (id === 'iff' ? kinds.some(Boolean) : now || kinds.some(Boolean)) ? [chip(WHO[id].name, (now ? 'now' : '') + (open || id === 'iff' ? '' : ' seal'), 'In the message as: ' + keys.join(', '))] : [];
  }).concat(apart);
}
// What VerseSquawk itself adds. The server sees some of it, and passes on the rest.
function own() {
  const ids = Object.keys(NETS), live = ids.filter((id) => modules[id].phase === 'live' && modules[id].sent), on = running(), each = (get) => live.map((id) => (live.length > 1 ? WHO[id].name + ' ' : '') + get(modules[id].sent)).join(', ');
  const nets = (of = ids, kind = '') => of.map((id) => chip(WHO[id].name, (live.includes(id) ? 'now' : '') + kind)), seen = chip('Server', on ? 'now' : '', 'The server sees it'), tac = modules.tacnet, name = all.find((m) => m.callsign)?.callsign ?? '';
  return [
    ['Callsign', name, chips(['callsign'])], ['Temporary id', each((m) => m.id), [...nets(), seen]], ['Message number', each((m) => m.number), nets()], ['Time of the message', each((m) => clock(m.time)), nets()],
    ['Size, sealed', each((m) => m.bytes + ' bytes'), [seen]], ['Signature', live.length ? 'new for every message' : '', nets()], ['Signs for your friends', live.some((id) => id !== 'stations') ? s.friends.length ? 'only they recognise them' : 'random, you have no friends here' : '', nets(s.friends.length ? ['tacnet', 'iff'] : ['tacnet'])],
    ['Squad code', tac.up && tac.door?.code ? covered(tac.door.code) : '', [chip('Server: first five', tac.up ? 'now' : '', 'The first five name the squad. The last four never leave the squad')]],
    ['Your internet address', 'VerseSquawk does not read it', [seen]], ['Your list of friends', s.friends.length ? `${s.friends.length} on this computer` : 'empty', []]
  ];
}
const GROUPS = { header: 'Header', vehicle: 'Vehicle', weapons: 'Weapons', events: 'Events', actor: 'You', force_feedback: 'Force feedback', turret: 'Turret', game: 'Game' };
const plain = (path) => { const words = path.replace(/^state\./, '').replaceAll('_', ' ').replaceAll('.', ', '); return words[0].toUpperCase() + words.slice(1); };
function line(label, value, title = '') {
  const e = { label, name: make('span', { className: 'label', textContent: label, title }), value: make('span', { className: 'value' }), chips: make('span', { className: 'to' }) };
  e.row = make('div', { className: 'line' }, e.name, e.value, e.chips); set(e, value); return e;
}
function set(e, value) { e.value.textContent = e.value.title = value || '--'; e.value.classList.toggle('off', !value); }
function mark(e, all, never) {
  e.to = all; const key = JSON.stringify(all); if (e.key === key) return; e.key = key; e.shared = all.length > 0;
  e.chips.replaceChildren(...(all.length ? all.map((c) => make('span', { className: 'chip ' + c.kind, textContent: c.text, title: c.title })) : [make('span', { className: 'never', textContent: never ? 'Never sent' : 'Not shared' })]));
}
function list(rows) {
  let group = ''; const parts = [make('h3', { textContent: 'From VerseSquawk' })];
  s.own = own().map(([label, value]) => line(label, value)); parts.push(...s.own.map((e) => e.row));
  s.rows = rows.map(([path, value, keys, at]) => {
    const [first] = path.split('.'); if (first !== group) { group = first; parts.push(make('h3', { textContent: 'From the game: ' + (GROUPS[first] ?? plain(first)) })); }
    const e = Object.assign(line(plain(path.includes('.') ? path.slice(first.length + 1) : path), value, path), { keys, at }); parts.push(e.row); return e;
  });
  s.by = new Map(s.rows.map((e) => [e.name.title, e])); $('list').replaceChildren(...parts); s.marked = ''; marks(); panels();
}
function marks() {
  if (!s.watching || !s.own) return;
  own().forEach(([, value, to], i) => { set(s.own[i], String(value)); mark(s.own[i], to, true); });
  const key = JSON.stringify([s.friends.map((name) => [name, ...s.gives.get(name) ?? ['standard']]), ...all.map((m) => [m.up, m.phase, m.choice, m.phase === 'live' && m.sent ? parts(m.sent) && [...flat(m.sent.all), ...flat(m.sent.friends)].map(([k]) => k) : 0])]);
  if (key !== s.marked) { s.marked = key; for (const e of s.rows) mark(e, chips(e.keys, e.at), e.at === null); }
  sift();
}
function sift() {
  const find = $('find').value.trim().toLowerCase(); let head = null, any = false;
  const lines = new Map([...s.own ?? [], ...s.rows].map((e) => [e.row, e]));
  for (const row of $('list').children) {
    const e = lines.get(row); if (!e) { if (head) head.hidden = !any; head = row; any = false; continue; }
    const off = s.only && !e.shared || find && !(e.label + ' ' + e.name.title + ' ' + e.value.textContent).toLowerCase().includes(find); if (row.hidden !== !!off) row.hidden = !!off; any ||= !off;
  }
  if (head) head.hidden = !any;
}
$('find').oninput = sift;
$('callsigns').onclick = () => { s.nocallsigns = !s.nocallsigns; tell('callsigns', { on: !s.nocallsigns }); Sound.play('relay', .4); show(); };
$('only').onclick = () => { s.only = !s.only; $('only').ariaPressed = s.only; Sound.play('relay', .4); sift(); };
// The program reads the whole telemetry only while somebody looks at it.
function watching() { const on = walled(); if (on !== s.watching) { s.watching = on; tell('data', { on }); } }

// ---- what the program says

function off() { s.up = s.down = s.foreign = false; s.pause = s.goes = s.outer = 0; if (!s.away) { s.parting = s.guided = false; s.off = 0; } s.shard = ''; if (s.net === 'tacnet') s.code = false; s.phase = 'safe'; s.p = 0; s.held = false; s.door = null; s.others = 0; s.faded.clear(); quiet(); if (s.net === 'tacnet') ally(null); }
function quiet() { s.sent = s.last = s.repeat = null; }
// Making friends with somebody of the squad. It has its own tab while it lasts, so nothing is covered.
const ALLY = {
  asked: ['Asked {}', 'Waiting for their answer.', null, 'Call off'],
  wants: ['{} wants to be friends', 'Friends recognise each other on every net and see each other\'s in-game handle.', 'Accept', 'No'],
  compare: ['Compare with {}', 'Read it out to each other. Is it the same on both screens? If not, somebody sits between you.', 'Same', 'Different'],
  waiting: ['Compare with {}', 'Waiting until they say that it is the same.', null, 'Call off'],
  done: ['{} is your friend now', '', 'Close', null], over: ['Not friends', '', 'Close', null]
};
function ally(m) {
  const before = s.ally; s.ally = m; if (!m === !!before) { s.peek = !!m; if (m) s.full = false; fit(); } $('tab-ally').hidden = !m; $('strip-ally').hidden = !m; body.dataset.ally = m ? m.step : '';
  if (!m) { if (s.tab === 'ally') tab(s.allyFrom ?? 'log'); return; }
  const [title, text, yes, no] = ALLY[m.step], name = m.name || before?.name || 'Somebody';
  s.ally.name = name; $('ally-title').textContent = title.replace('{}', name); $('ally-text').textContent = m.text || text;
  $('ally-number').textContent = m.step === 'compare' || m.step === 'waiting' ? m.number ?? before?.number ?? '' : ''; s.ally.number = $('ally-number').textContent;
  $('strip-ally').textContent = { asked: 'Waiting for ', wants: 'Friend request: ', compare: 'Compare a number: ', waiting: 'Waiting for ', done: 'New friend: ', over: 'Not friends: ' }[m.step] + name;
  // The buttons rest for a moment, so that a double click never answers the next question too.
  for (const [button, says] of [[$('ally-yes'), yes], [$('ally-no'), no]]) { button.hidden = !says; button.textContent = says ?? ''; button.disabled = true; }
  clearTimeout(s.rest); s.rest = setTimeout(() => { $('ally-yes').disabled = $('ally-no').disabled = false; }, 700);
  if (s.tab !== 'ally') { s.allyFrom = s.tab; tab('ally'); }
}
$('ally-yes').onclick = () => { if (s.ally.step === 'done' || s.ally.step === 'over') { ally(null); show(); } else tell('answer', { id: s.ally.id, yes: true, number: s.ally.number || null }); };
$('ally-no').onclick = () => tell('answer', { id: s.ally.id, yes: false });
$('strip-ally').onclick = () => { tab('ally'); size(s.undocked); };
function fail(text) { s.recall = null; off(); s.terms = null; if (s.net === 'tacnet') blank(); if (s.away) return event(text, true); Sound.hush(); $('problem').textContent = text; screen('setup'); }
// The terms of the net in front.
function terms() {
  $('who').textContent = s.callsign; say($('server'), s.server.replace(/^https?:\/\//, '')); $('server').title = s.server;
  $('text').replaceChildren(...(s.text.length ? s.text : [make('p', { textContent: lonely() ? 'IFF reaches only your friends. Add one first, then the terms are here.' : 'One moment' })]), $('lend')); $('text').scrollTop = 0;
}
const heard = {
  start(m) { build(m.groups); for (const n of m.nets) s.names[n.id] = n; if (m.problem) $('problem').textContent = m.problem; s.servers = m.servers ?? []; for (const one of all) one.server ||= m.last ?? ''; s.fold = !!m.folded; s.monitor = m.monitor; s.nocallsigns = !!m.nocallsigns; fit(); servers(); choices(); if (m.recall?.length) recall(m.recall); show(); },
  friends(m) {
    s.friends = m.names; s.gives = new Map(m.names.map((name, i) => [name, m.gives[i] && new Set(m.gives[i])])); $('give-problem').textContent = m.problem ?? ''; s.possible = m.possible; took(m.hands, m.names); $('mine').value = m.code ?? ''; $('friend-problem').textContent = m.problem ?? '';
    if (s.befriending && !m.problem) { $('friend-name').value = $('friend-code').value = ''; s.adding = false; } s.befriending = false;
    const iff = modules.iff; if (!m.names.length) { iff.terms = null; iff.text = []; } else if (all.some((one) => one.up || one.terms !== null)) setUp('iff');
    if (s.net === 'iff') terms(); s.marked = ''; show();
    choices();
  },
  backup(m) { noted(m.text, m.failed); $('safe').open = true; },
  error(m) { fail(m.text); },
  // Such as the Tacnet without a callsign: that is asked on the first page.
  refused(m) { if (s.terms === null && !s.up && !s.away) { $('problem').textContent = m.text; servers(); screen('setup'); } else event(m.text, true); },
  busy(m) { $('doing').textContent = m.text; screen('busy'); },
  trust(m) { $('address').textContent = m.address; $('fingerprint').textContent = m.fingerprint; screen('trust'); },
  terms(m) {
    s.terms = m.id; s.starts = m.starts; s.back = m.back; if (m.squad) s.group = m.squad; s.callsign = m.callsign; s.server = m.server;
    s.text = written(m.terms);
    if (!s.servers.includes(m.server)) s.servers.push(m.server);
    if (s.recall) return recalled();
    if (s.away) return;
    servers(); terms();
    if (['setup', 'trust', 'busy'].includes(s.screen)) { tab('terms'); screen('console'); Object.keys(modules).forEach(setUp); }
    choices(); show();
  },
  // Another choice for a friend while it is connected. That was agreed to on its own page.
  told(m) { s.text = written(m.terms); if (!s.away) terms(); },
  now(m) {
    const was = s.now?.game; s.now = m;
    if (running() && was !== undefined && was !== m.game) row('--', m.game ? 'The game is here.' : 'The game is gone. The module waits for it.', m.game ? '' : 'bad');
    if (s.shardKnown !== m.shard) { s.shardKnown = m.shard; choices(); }
    if (m.class !== s.cls) { const first = s.cls === undefined; s.cls = m.class; if (running() && (!first || m.class)) { s.wipe = 1; Sound.play('switch', .8); } paint(themeFor(m.class)); }
    $('maker').textContent = m.class ? makerOf(m.class)?.name ?? 'Unknown maker' : m.signal ? 'On foot' : 'No data';
    $('craft').textContent = m.class ? m.ship || m.class.split('_').slice(1).join(' ') : m.signal ? 'No ship under your control' : m.brief ?? 'Waiting for the game'; $('craft').title = m.ended ?? '';
    $('pass').hidden = !m.ask;
    show();
  },
  squad(m) { s.refused = m.problem; show(); if (s.recall) recalled(); },
  // Whoever has connected it: from now on this is what the window shows.
  ready(m) {
    if (s.up) return;
    s.up = true; s.outer = 0; s.held = false; s.agreed = m.terms; s.agreedAt = Date.now(); s.phase = 'safe'; s.p = 0; s.since = performance.now(); s.note = ''; if (!s.away) { s.hit = .45; s.surge = 1; aim($('breaker')); if (s.peek) { s.peek = false; fit(); } }
    Sound.play('relay', 1); event(SAYS[s.net][0]); show();
  },
  door(m) {
    const before = s.door; s.door = m; if (m.code) s.group = m.code;
    if (m.closed && !before?.closed) event('Too many wrong codes. Nobody can join until one of you makes a new code.', true);
    else if (before && m.code && m.code !== before.code) event('The squad has a new code. The old one no longer works.');
    show();
  },
  note(m) { event(m.text); },
  shard(m) {
    const before = s.shard; s.shard = m.state; if (s.phase === 'safe') s.note = '';
    if (m.state === 'ready') { event('Comm array connected. Tuned in to your shard.'); if (!s.away) { s.surge = 1; aim(); } Sound.play('relay', 1); }
    else if (m.state === 'none' && before !== 'none') { event(NO_SHARD, true); Sound.play('release', .8); }
    choices(); show();
  },
  noshard() { s.phase = 'safe'; s.p = 0; s.shard = 'none'; s.note = ''; Sound.play('release', .8); event(NO_SHARD, true); event(NO_LOG); choices(); show(); },
  nogame() { s.phase = 'safe'; s.p = 0; s.note = ''; Sound.play('release', .8); event('The game does not run, so nothing was sent.', true); show(); },
  // Off the air, but it goes on by itself if the game is back in time. The terms say so.
  paused(m) { s.phase = 'lost'; s.p = 0; s.pause = performance.now() + m.seconds * 1000; quiet(); Sound.play('cut'); event('The game\'s telemetry stopped. You are silent, and on air again by yourself if it is back within 2 minutes.', true); show(); },
  resumed() { Sound.play('spinup', .8, 1.4); event('The game is back. Going on air again.'); },
  gameover() { s.phase = 'safe'; s.p = 0; quiet(); s.pause = 0; s.note = 'The game did not come back'; Sound.play('release', .8); event('The game did not come back within 2 minutes. You stay connected. To transmit, hold the button again.', true); show(); },
  data(m) { list(m.rows); },
  values(m) { for (const [i, value] of m.values) if (s.rows[i]) set(s.rows[i], value); if ($('find').value) sift(); panels(); },
  retuned() { s.pause = 0; s.phase = 'safe'; s.p = 0; quiet(); s.note = 'Another shard, you are silent'; Sound.play('cut'); event('You are on another shard now. Nobody sees you there until you transmit again.', true); show(); },
  api(m) {
    if (!m.problem || !s.api) $('api-port').value = m.port;
    s.api = m; $('api-file').value = m.file;
    $('example').textContent = `$key = [pscredential]::new('me', (Read-Host 'VerseSquawk passphrase' -AsSecureString)).GetNetworkCredential().Password\n$api = Get-Content '${m.file.replaceAll("'", "''")}' | ConvertFrom-Json\n$all = Invoke-RestMethod $api.url -Headers @{ Authorization = "Bearer $key" }\n$all.contacts | Format-Table callsign, ship, status, lost`; switches();
  },
  mirror(m) { s.mirror = m.on; s.port = m.port; s.mirrorProblem = m.problem; if (!m.on) s.actions = false; $('mirror-state').textContent = m.problem ?? ''; $('mirror-state').className = m.problem ? 'bad' : ''; switches(); },
  listeners(m) { s.listeners = m.count; switches(); },
  update(m) {
    s.watch = m.watch; $('mine-version').textContent = m.mine; $('update-note').textContent = m.note; $('news').hidden = !m.text; $('news-text').textContent = m.text;
    $('news-yes').textContent = m.yes; $('news-no').textContent = m.no; switches();
  },
  entered() { event('Somebody joined with the squad code.'); Sound.play('here', .6); },
  wrong() { event('Somebody tried to join with a wrong code.', true); },
  befriend(m) { ally(m); if (m.step === 'wants' || m.step === 'compare') Sound.play('here', .8); else Sound.play('relay', .6); if (m.step === 'done' || m.step === 'over') event(m.text || $('ally-title').textContent, m.step === 'over'); show(); },
  signal(m) { s.faded.add(m.name); event(`${m.name}: signal lost.`, true); },
  sent(m) {
    if (!s.up) return;
    const first = s.phase !== 'live' && s.phase !== 'lost' || s.pause > 0; s.pause = 0;
    if (first) Sound.hush();
    s.phase = 'live'; s.held = false; s.outer = 0; // whatever the page thought: this is what is sent
    if (first) { s.foreign = m.other; s.since = performance.now(); if (s.foreign) Sound.always('slam'); else Sound.play('slam', s.booting ? { stations: .5, iff: .65, tacnet: 1 }[s.net] : 1); if (s.booting && !s.away) { aim(); s.surge = 1; } if (!s.away) { s.hit = 1; if (s.tab !== 'ally') tab('log'); } event(SAYS[s.net][1] + (s.foreign ? ' Another program did it.' : '')); }
    transmitted(m); show();
  },
  cut() {
    const was = s.phase; s.phase = 'safe'; s.p = 0; s.pause = 0; quiet();
    if (was === 'safe') return show();
    if (was === 'live' || was === 'lost') { Sound.play('cut'); s.note = SAYS[s.net][2]; } else { Sound.play('release', .8); s.note ||= 'Called off, nothing sent'; }
    event(s.note); show();
  },
  notsent() { s.phase = 'safe'; s.p = 0; s.note = 'Server not reached, nothing sent'; Sound.play('release', .8); event(s.note, true); show(); },
  lost() { if (!s.up) return; s.down = true; if (s.phase === 'live') s.phase = 'lost'; event('Link lost. Trying again.', true); Sound.play('release', .8); show(); },
  back() { s.down = false; event('The server is back.'); Sound.play('relay', .9); show(); },
  clocks() { event('Messages are refused because the clocks differ. Sync the time in Windows on both computers.', true); },
  here(m) { event(s.faded.delete(m.name) ? `${m.name}: signal is back.` : `${m.name} is here.`); Sound.play('here', .9); },
  gone(m) { s.faded.delete(m.name); event(m.dropped ? `${m.name}: no signal for 5 minutes, dropped.` : `${m.name} is gone.`); },
  // Another program holds the button. The same net comes to the front, unless the player is busy with something here.
  held(m) {
    if (m.what === 'disconnect') { if (!s.away) { s.parting = s.guided = true; s.off = 0; Sound.play('relay', .7); show(); } return; }
    s.phase = 'arming'; s.outer = performance.now(); s.held = true; s.step = 0; s.p = 0; s.note = ''; if (!s.away) { aim(); Sound.play('relay', .8); Sound.charge(0, s.up ? 'charge' : 'spinup'); } show();
  },
  letgo(m) {
    if (m.what === 'disconnect') { if (s.guided && !s.away) { s.parting = s.guided = false; Sound.play('release', .5); } if (m.done) event('Another program disconnects.'); return show(); }
    if (!s.outer) return; s.outer = 0; s.held = false;
    if (!m.done) { if (s.away) { s.phase = 'safe'; s.p = 0; } else { Sound.hush(); Sound.play('release', .9); } return show(); }
    s.phase = 'linking'; s.p = 1; s.linking = performance.now(); s.shut = 1; Sound.charging = null; s.foreign = m.what === 'transmit';
    event(s.foreign ? 'Another program goes on air.' : 'Another program connects.'); show();
  },
  drop() { if (arming() && s.up) { release(); s.note = 'Cut by another program'; show(); } },
  // An order came too late, or a restored net was cut while it still waited.
  calledoff() { s.goes = 0; if (s.up && s.phase === 'linking') { s.phase = 'safe'; s.p = 0; Sound.play('release', .8); } s.note = 'Called off, nothing sent'; show(); },
  going() { s.goes = 0; s.foreign = false; s.phase = 'linking'; s.linking = performance.now(); s.shut = 1; show(); },
  expired() { s.goes = 0; event('Nothing went on air within 2 minutes. You stay connected. To transmit, hold the button.', true); show(); },
  outside(m) { s.repeat = null; row('--', m.text); $('foot').textContent = m.text; },
  grants(m) {
    for (const [id, grant] of Object.entries(m.nets)) { const paused = grant === 'paused' && modules[id].grant !== 'paused'; modules[id].grant = grant; if (paused) heard.outside({ text: `${NETS[id].short}: paused for other programs, until you allow it again.` }); }
    switches(); show();
  },
  key(m) {
    s.known = m.known; s.keyProblem = m.problem; if (m.secret) { $('key-secret').value = m.secret; m.secret = null; }
    switches(); if ($('key-secret').value && s.screen === 'settings') { $('dev').open = true; $('key').scrollIntoView({ block: 'nearest', behavior: 'smooth' }); $('key-copy').focus({ preventScroll: true }); }
  },
  control(m) { if (!m.problem || !s.control) $('control-port').value = m.port; s.control = m; $('control-file').textContent = m.file; switches(); show(); if (s.recall) recalled(); },
  // It comes up without the keyboard, and a button that had it before must not get a key that is meant for the game.
  window(m) {
    const now = { dock: s.size === 'dock', pin: $('pin').ariaPressed === 'true' }[m.do];
    if (m.do === 'show') { if (!s.held || s.outer) document.activeElement?.blur(); if (performance.now() - (s.shownAt ?? -1e5) > 5000) heard.outside({ text: 'Another program brought up the window.' }); s.shownAt = performance.now(); }
    else if (now !== m.on && !$(m.do).disabled) { $(m.do).click(); heard.outside({ text: `Another program: ${m.do === 'dock' ? 'window ' + (m.on ? 'docked' : 'opened') : m.on ? 'kept above other windows' : 'no longer kept above others'}.` }); }
  },
  crew(m) { s.others = m.others; show(); },
  // Everybody on all nets. Who is heard on two of them is one contact.
  contacts(m) { const squad = m.nets.tacnet; s.members = m.contacts; s.silent = squad?.silent ?? 0; s.gone = squad?.away ?? 0; s.tuned = m.nets.stations?.silent ?? 0; s.muted = m.nets.stations?.muted ?? 0; s.lead = squad?.lead ?? false; s.told = Object.values(m.nets).some((n) => n?.on_air); s.toldAt = performance.now(); show(); },
  ended(m) {
    const was = s.phase, up = s.up; off();
    if (was === 'live' || was === 'lost') Sound.play('cut'); else { Sound.hush(); Sound.play('release', .8); }
    const left = s.left; s.left = false; if (s.net === 'tacnet' && up) blank();
    if (left) s.note = 'You left the squad'; else if (s.note !== 'Changed. Agree again') s.note = m.failed ? m.text.length < 46 ? m.text : 'Module off. See the log' : up ? 'Disconnected' : 'Called off, nothing sent';
    event(m.failed ? m.text : s.note, m.failed);
    if (!s.away && s.tab !== 'ally') tab(m.failed ? 'log' : 'terms'); show();
  }
};
const written = (all) => all.flatMap(({ head, lines }) => [make('h3', { textContent: head }), ...(head === 'What is sent' ? sentLines(lines) : [make('p', { textContent: head === 'How often' ? lines.join('\n') : lines.join(' ') })])]);
const sentLines = (lines) => lines.reduce((all, line) => {
  const found = /^(always|yes|no|own) +(.*)$/.exec(line);
  if (found) all.push(make('div', { className: found[1].trim() }, make('b', { textContent: found[1].trim() }), make('span', { textContent: found[2] })));
  else all.at(-1).lastChild.textContent += ' ' + line.trim();
  return all;
}, []).concat(make('p'));
function receive(m) {
  if (m.is === 'held' && m.net && s.screen === 'console' && !s.parting && !/^(INPUT|TEXTAREA|SELECT)$/.test(document.activeElement?.tagName)) front(m.net);
  if (m.is === 'contacts') heard.contacts(m); else within(m.net, () => heard[m.is]?.(m));
}

// ---- drawing

const C = 92, R = 80, at = (a, r) => `${(C + Math.cos(a) * r).toFixed(1)} ${(C + Math.sin(a) * r).toFixed(1)}`;
const area = drawn('circle', { cx: C, cy: C, r: 0, 'fill-opacity': 0 }), waves = [0, 1].map(() => drawn('circle', { cx: C, cy: C, r: 0, class: 'wave' })), pulse = drawn('g', {}, ...waves), dots = drawn('g', {});
// It turns while the module comes up, and slowly while it runs.
const rotor = drawn('g', { class: 'rotor' }, ...[0, 1, 2].map((i) => drawn('path', { d: `M${at(i * 2.094, 67)}A67 67 0 0 1 ${at(i * 2.094 + 1.25, 67)}`, fill: 'none', 'stroke-width': 7 })));
const ticks = Array.from({ length: 36 }, (_, i) => drawn('path', { d: `M${at(i / 36 * Math.PI * 2, 81)}L${at(i / 36 * Math.PI * 2, 87)}`, 'stroke-width': 2 }));
// Without a shard: you, the array, and the broken line between.
const array = drawn('g', { class: 'array' },
  drawn('path', { d: 'M34 84L46 60L58 84L46 78Z', class: 'me' }),
  drawn('path', { d: 'M62 72H84', class: 'line' }), drawn('path', { d: 'M108 72H124', class: 'line far' }), drawn('path', { d: 'M90 66L102 78M102 66L90 78', class: 'gap' }),
  drawn('path', { d: 'M130 52Q146 72 130 92M130 72H146M146 56V88M142 100L146 88L150 100M154 60V84M160 65V79', class: 'dish' }),
  drawn('text', { x: C, y: 130, 'text-anchor': 'middle' }, 'COMM ARRAY'), drawn('text', { x: C, y: 148, 'text-anchor': 'middle', class: 'bad' }, 'DISCONNECTED'));
$('scope').append(area, drawn('g', { fill: 'none', class: 'rings' }, ...[28, 54, 80].map((r) => drawn('circle', { cx: C, cy: C, r, class: 'ring' })), drawn('path', { d: 'M92 4V20M92 164V180M4 92H20M164 92H180', class: 'ring' })), ...ticks, rotor, pulse, dots, drawn('path', { d: 'M92 86L98 92L92 98L86 92Z', fill: '#fff', class: 'center' }), array);
let checked = 0;
const checks = ['Telemetry', 'Server cert', 'Link', 'Transmitter'].map((name) => {
  const i = checked++, title = make('span', { textContent: name }), result = make('b'), top = make('div', { className: 'top' }, title, result), bar = make('i'), box = make('div', { className: 'check' }, top, bar), small = make('i');
  box.dataset.wake = [.02, .12, .22, .32][i]; $('checks').append(box); $('strip-checks').append(small);
  return { name, result, bar, box, small };
});

function show() {
  if (s.away) return; // `within` draws when the front is back
  const { phase, p, up } = s, live = phase === 'live', lost = phase === 'lost', linking = phase === 'linking', on = live || lost, arming = phase === 'arming';
  $('stop').hidden = s.screen === 'console' || s.screen === 'recall' || !all.some((m) => m.goes || m.phase !== 'safe');
  body.dataset.phase = phase; body.dataset.ready = ready() ? 'yes' : 'no'; body.dataset.module = up ? s.down ? 'lost' : 'up' : 'off'; body.dataset.any = onAir() ? 'live' : running() ? 'up' : 'off';
  const alone = cutOff(); body.dataset.array = alone ? 'off' : 'on';
  // The first three belong to the module, the last one to the transmission.
  checks.forEach((c, i) => {
    const send = i === 3, link = i === 2, full = send ? on ? 1 : up ? linking ? 1 : p : 0 : up || linking ? 1 : clamp(p * 3 - i);
    const waits = link && (!up && linking || s.down) || send && (up && linking || lost), done = full >= 1 && !waits, poor = i === 0 && done && !s.now?.signal;
    const kind = poor ? 'poor' : done ? 'good' : full > 0 ? 'busy' : '';
    c.box.className = 'check ' + kind; c.small.className = kind;
    c.bar.style.setProperty('--w', full * 100 + '%'); c.small.style.setProperty('--w', full * 100 + '%');
    c.result.textContent = poor ? s.now?.game ? 'No data' : 'Waiting' : done ? ['Read', up ? 'Verified' : 'Known', 'Up', 'On air'][i] : waits ? s.down ? 'Lost' : send ? s.pause ? 'Paused' : 'Joining' : 'Connecting' : full > 0 ? send ? 'Charging' : 'Starting' : send ? 'Off' : up ? 'Wait' : 'Off';
  });
  const step = up ? 3 : Math.min(2, Math.floor(p * 3)), percent = Math.floor(p * 100) + '%';
  const game = !!s.now?.game;
  $('plate').textContent = up && s.goes ? 'Standing by' : !up ? linking || arming ? 'Starting' : 'Module is off' : live ? 'Transmitting' : s.pause ? 'Paused' : lost || s.down ? 'Link lost' : linking ? 'Joining' : arming ? percent : !game ? 'No game' : alone ? 'Comm array' : 'Hold to transmit';
  const squad = s.net === 'tacnet', tac = modules.tacnet, open = s.net === 'stations';
  $('note').textContent = !up ? linking || arming ? checks[linking ? 2 : step].name : 'Switch it on first' : live ? 'Press to cut' : s.pause || s.goes ? waitNote() : lost ? 'Trying again. Press to stop' : s.down ? 'Trying again, nothing is sent' : linking ? 'Press to call off' : arming ? s.outer ? 'Another program. Press to stop' : checks[step].name : s.note || (!game ? 'Connected. Waiting for the game' : squad ? 'Connected, not transmitting' : open && s.shard !== 'ready' ? alone ? 'Disconnected' : 'Tuning in to your shard' : 'Connected, nobody sees you');
  // The switch of the module, apart from the big button.
  const empty = lonely(); $('breaker').disabled = empty && !up || up && arming && !s.outer; $('breaker').ariaChecked = up;
  $('breaker-name').textContent = up ? `${net().short} module` : linking ? 'Connecting' : 'Hold to agree and connect';
  $('breaker-note').textContent = up ? s.parting ? s.guided ? 'Another program disconnects' : 'Keep holding to disconnect' : s.down ? 'Link lost, trying again. Hold 1 s to end' : 'Connected. Hold 1 s to disconnect' : linking ? 'Press to call off' : arming ? s.outer ? 'Another program holds it. Press to stop' : checks[step].name : s.note || (empty ? 'Add a friend first' : s.terms === null ? 'One moment' : squad ? s.back ? `Back to your squad ${s.group.slice(0, 5)}` : s.starts ? 'Starts a new squad' : `Joins the squad ${s.group.slice(0, 5)}` : 'Nothing is sent by that');
  $('breaker-state').textContent = up ? 'On' : linking ? 'Wait' : arming ? percent : 'Off';
  $('fire-small').textContent = on || linking ? 'Cut' : arming ? percent : up ? !game ? 'No game' : alone ? 'No shard' : 'Hold to send' : 'Switch on';
  const seen = s.members.filter((m) => !m.lost).length, lostOnes = s.members.length - seen, here = s.members.filter((m) => !m.lost && m.nets.includes(s.net)).length, readers = here + (squad ? s.silent : open ? s.tuned + s.muted : 0);
  const extra = [...(s.silent ? [`${s.silent} silent`] : []), ...(lostOnes ? [`${lostOnes} lost`] : []), ...(s.gone ? [`${s.gone} away`] : []), ...(s.muted ? [`${s.muted} muted`] : [])];
  // Who says nothing can read along on the Tacnet, so they count as well. Who lost the signal does not.
  $('strip-note').textContent = live ? readers ? squad ? `${readers} can see you` : open ? `${readers} on your shard` : `${here} ${here === 1 ? 'friend' : 'friends'} here` : 'On air' : s.pause ? waitNote() : lost || s.down ? 'Link lost' : !up ? arming ? checks[step].name : 'Module off' : !game ? 'Waiting for the game' : alone ? 'Comm array disconnected' : phase === 'safe' ? 'Standby' : checks[step].name;
  const besides = Object.keys(modules).filter((id) => id !== s.net && ['live', 'lost'].includes(modules[id].phase)).map((id) => `${NETS[id].short} on air`);
  $('strip-more').textContent = [...besides, s.told && (s.members.length || extra.length) ? [`${seen} here`, ...extra].join(', ') : tac.up && tac.door?.code ? 'Squad ' + tac.door.code.slice(0, 5) : ''].filter(Boolean).join('. ');
  $('scope').setAttribute('aria-label', live ? `Signal is on, ${here} on the net. Shows who is there, not where` : up ? alone ? 'Comm array disconnected' : 'The module runs, signal is off' : 'The module is off');
  $('agree').textContent = up ? `Agreed at ${clock(s.agreedAt)}, until you disconnect` : empty ? 'There is nobody to connect to yet' : 'Hold the switch to agree to this, until you disconnect';
  lending();
  $('leave').hidden = up || linking || s.terms === null; for (const b of ['full', 'bay-on', 'bay-off', 'simple', 'fold']) $(b).disabled = arming; const [plate, note] = $('fire-wall').children; plate.textContent = $('plate').textContent; note.textContent = $('note').textContent; $('leave').disabled = arming;
  $('off-small').hidden = !up; $('off-small').disabled = arming;
  const typed = $('group').value, wrong = s.refused; $('entry').hidden = !squad || up || linking || s.back; $('group').disabled = arming; $('fresh').hidden = !typed; $('fresh').disabled = arming;
  $('entry-note').textContent = wrong || (!typed ? 'Type the code of a squad to join it. Leave it empty to start a new one.' : unfinished() ? 'A code has nine characters, like K7M2Q-83TF.' : s.terms === null ? 'One moment' : `Hold the switch to join ${s.group.slice(0, 5)}.`); $('entry-note').className = wrong ? 'bad' : '';
  $('quit').hidden = !squad || !(up || s.back && !linking); $('quit').disabled = arming || linking;
  $('callsigns').hidden = !open; $('callsigns').textContent = s.nocallsigns ? 'Show callsigns' : 'Hide callsigns';
  say($('count'), s.net === 'iff' ? `Friends: ${s.friends.length || 'none yet'}${s.friends.length && s.told ? `, ${s.members.filter((m) => m.friend && !m.lost).length} here` : ''}` : s.told ? `Contacts: ${[seen || (s.muted ? 0 : 'nobody else yet'), ...extra].join(', ')}` : squad && up ? `Squad: ${s.others ? `${s.others} ${s.others === 1 ? 'other is' : 'others are'} in it` : 'only you so far'}` : open ? 'Shard: unknown until you transmit' : s.back ? 'Squad: your place in it is kept' : s.starts ? 'Squad: starts a new one' : `Squad: joins ${s.group.slice(0, 5)}`);
  const code = squad && tac.up && tac.door;
  $('door').hidden = !code || !(code.code || code.invite || code.closed); if (code) { $('group-code').hidden = code.closed || !code.code; $('shut').hidden = !code.closed; $('invite').hidden = code.closed || !code.invite; $('copy-code').hidden = $('group-code').hidden; $('group-code').textContent = covered(code.code ?? ''); $('group-code').ariaLabel = s.code ? `Squad code ${code.code}. Hide it` : 'Show the squad code'; }
  const states = s.net + Object.values(modules).map((m) => m.phase + m.up + m.down + m.grant).join(); if (s.states !== states) { s.states = states; choices(); }
  members(); circle(); board(); bay(); watching(); marks(); panels(); frame(); wake();
}
// Whether other programs may connect and transmit with the terms that are shown here.
const LENDS = "Until you close VerseSquawk, also after a disconnect, every program that has VerseSquawk's own passphrase can connect and transmit with these terms. You hear it whenever one goes on air, also with the sound off here.";
const deaf = () => !Sound.takes.slam;
function lending() {
  const open = s.control?.open && !lonely() && (s.up || s.terms !== null), g = s.grant; $('lend').hidden = !open; $('lend-pause').hidden = !open || g !== 'paused'; if (!open) return;
  $('lend-go').hidden = g !== 'none'; $('lend-back').hidden = g === 'none'; $('lend-go').disabled = deaf();
  $('lend-text').textContent = g !== 'none' ? `They may connect and transmit with these terms, until you close VerseSquawk${g === 'paused' ? '. Right now they are paused' : ''}.` : deaf() ? 'You cannot allow them anything, because the sound does not work here. You would not hear them go on air.' : LENDS;
}
$('lend-again').onclick = () => { Sound.play('relay', .6); tell('allow', { net: s.net }); };
$('lend-back').onclick = () => { Sound.play('release', .6); tell('takeback', { net: s.net }); };
// Only with the mouse: a key that is meant for the game must never allow this.
slow($('lend-go'), () => s.net, () => { Sound.play('relay', 1); tell('lend', { net: s.net, terms: s.up ? s.agreed : s.terms }); }, false);

// The rows stay the same elements, so that a click survives the news that comes every two seconds.
const crew = new Map(), age = (m) => m.age_s + Math.floor((performance.now() - (s.toldAt ?? 0)) / 1000), span = (t) => `${Math.floor(t / 60)}:${String(t % 60).padStart(2, '0')}`, KEPT = 300;
function members() {
  const { members: all, ally: with_ } = s, asking = with_ && !['done', 'over'].includes(with_.step);
  $('crew').classList.toggle('alone', !all.length);
  const places = new Set(all.map((m) => m.id));
  for (const [id, r] of crew) if (!places.has(id)) { r.row.remove(); crew.delete(id); }
  all.forEach((m, i) => {
    let r = crew.get(m.id);
    if (!r) {
      r = { row: make('div'), name: make('span'), lines: make('div'), tags: make('div', { className: 'tags' }), seen: make('span', { className: 'seen' }), add: make('button', { type: 'button', className: 'small add', textContent: 'Add friend' }), out: make('button', { type: 'button', className: 'small out', textContent: '×', title: 'You lead the squad, so you can take them out', ariaLabel: 'Take out of the squad' }), mute: make('button', { type: 'button', className: 'small mute', textContent: 'Mute', title: 'Do not show them any more. Nobody is told' }) };
      r.acts = make('div', { className: 'acts' }, r.add, r.out, r.mute);
      r.title = make('b', {}, r.name); r.row.append(r.title, r.lines, make('div', { className: 'marks' }, r.tags, r.seen, r.acts)); crew.set(m.id, r);
      r.add.onclick = () => tell('ally', { id: m.id });
      r.mute.onclick = () => { tell('mute', { id: m.id }); s.members = s.members.filter((one) => one.id !== m.id); s.muted += 1; Sound.play('relay', .4); show(); };
      let asked = 0; r.out.onclick = () => { clearTimeout(asked); const calm = () => { asked = 0; r.out.textContent = '×'; r.acts.classList.remove('sure'); }; if (asked) { calm(); return tell('remove', { id: m.id }); } r.out.textContent = 'Really take out'; r.acts.classList.add('sure'); asked = setTimeout(calm, 3000); };
    }
    if ($('members').children[i] !== r.row) $('members').insertBefore(r.row, $('members').children[i] ?? null);
    r.m = m; r.add.hidden = !(modules.tacnet.phase === 'live' && s.possible && m.group && !m.friend && !m.lost); r.add.disabled = !!asking; r.out.hidden = !(modules.tacnet.up && m.group && s.lead); r.mute.hidden = m.friend || m.nets.join() !== 'stations';
    const key = JSON.stringify({ ...m, age_s: 0, marks: m.friend && marksKey(m.friend_name) }); if (key === r.key) return; r.key = key;
    const c = m.condition, role = c?.role && c.role !== 'unknown' ? c.role : '', alert = !m.lost && c?.alert;
    const lines = [[m.ship, m.status, role].filter(Boolean).join(', ') || (m.group ? 'Nothing right now' : 'Shares no ship'), condition(c), [m.place || 'Location not shared', c?.craft?.destination && 'to ' + c.craft.destination].filter(Boolean).join(', ')];
    if (m.lost) lines[0] = 'Last: ' + lines[0];
    // The handle is what their program says. A friend is one because of the code, not because of the name.
    if (m.handle) lines.push(`Says they are ${m.handle}`);
    r.row.className = 'member' + (m.lost ? ' lost' : '') + (alert ? ' hit' : '');
    r.name.textContent = r.title.title = m.name;
    // Anybody can take any callsign. This is what the program itself has noticed.
    r.lines.replaceChildren(...(m.note ? [make('p', { textContent: m.note, className: 'copy' })] : []), ...lines.filter(Boolean).map((textContent) => make('p', { textContent, title: textContent })));
    r.tags.replaceChildren(make('span', { textContent: m.nets.map((id) => NETS[id]?.short ?? id).join(' + '), className: 'on' }), ...(m.friend ? [make('span', { textContent: 'Friend: ' + m.friend_name, className: 'friend' })] : []), ...(m.lead ? [make('span', { textContent: 'Lead', title: 'In the squad the longest. Only they can take others out' })] : []), ...(alert ? [make('span', { textContent: alert, className: 'alert' })] : []), ...(m.friend ? marksFor(m.friend_name) : []));
  });
  for (const [id, text] of [['silent', s.silent && `${s.silent} silent: in the squad and can read you, but ${s.silent === 1 ? 'sends' : 'send'} nothing.`], ['away', s.gone && `${s.gone} away: lost the connection. The place is kept for 5 minutes.`], ['tuned', s.tuned && `${s.tuned} silent: on your shard and can read you, but ${s.tuned === 1 ? 'says' : 'say'} nothing.`], ['muted', s.muted && `${s.muted} muted: you do not see them, but they can still read you.`]]) {
    let p = $('members').querySelector('.' + id); if (!text) { p?.remove(); continue; }
    if (!p) {
      p = make('div', { className: 'none ' + id }, make('span'));
      if (id === 'silent') { const b = make('button', { type: 'button', className: 'small', textContent: 'Take out' }); twice(b, 'Really?', () => tell('silent')); p.append(b); }
      if (id === 'muted') p.append(make('button', { type: 'button', className: 'small', textContent: 'Show again', onclick: () => { tell('unmute'); s.muted = 0; Sound.play('relay', .4); show(); } }));
    }
    if (p.firstChild.textContent !== text) p.firstChild.textContent = text; if (id === 'silent') p.lastChild.hidden = modules.tacnet.phase !== 'live' || !s.lead; if ($('members').lastChild !== p) $('members').append(p);
  }
  ages();
  const key = JSON.stringify(all.map((m) => [m.id, m.name, m.lost, m.condition?.alert, Math.min(QUIET, m.age_s)]));
  if (key !== s.membersShown) { s.membersShown = key; contacts(); }
}
// The page of the IFF: all friends, and what those say who are heard on any net.
const circles = new Map();
function circle() {
  const here = s.net === 'iff', form = here && s.possible && (s.adding || !s.friends.length); $('circle').hidden = !here; $('members').hidden = here; if (!here) return;
  $('by-code').hidden = !form; $('see').hidden = !s.friends.length; $('add').hidden = form || !s.possible; $('add-off').hidden = !form || !s.friends.length;
  for (const [name, c] of circles) if (!s.friends.includes(name)) { c.row.remove(); circles.delete(name); }
  s.friends.forEach((name, i) => {
    let c = circles.get(name);
    if (!c) {
      c = { name: make('span', { textContent: name, title: name }), lines: make('div'), see: make('button', { type: 'button', className: 'small see', textContent: 'Values', title: `Choose what ${name} may see` }), out: make('button', { type: 'button', className: 'small out', textContent: 'Remove' }) }; c.see.onclick = () => drawersAt(name); c.title = make('b', {}, c.name);
      c.row = make('li', {}, c.title, c.lines, make('div', { className: 'acts' }, c.see, c.out)); twice(c.out, 'Really?', () => tell('unfriend', { name })); circles.set(name, c);
    }
    if ($('names').children[i] !== c.row) $('names').insertBefore(c.row, $('names').children[i] ?? null);
    const m = s.members.find((m) => m.friend && m.friend_name === name), lines = m ? [m.lost ? 'Signal lost' : [m.ship, m.status].filter(Boolean).join(', ') || 'Here', [m.place, 'on ' + m.nets.map((id) => NETS[id]?.short ?? id).join(' and ')].filter(Boolean).join(', ')] : ['Not heard'], own = custom(name), key = JSON.stringify([lines, m?.lost, own && s.gives.get(name).size, marksKey(name)]);
    if (key === c.key) return; c.key = key; c.row.className = 'member' + (!m ? ' lost' : m.lost ? ' lost' : ''); c.lines.replaceChildren(...lines.map((textContent) => make('p', { textContent, title: textContent })), ...(own ? [make('p', { className: 'custom', textContent: `Custom: gets ${s.gives.get(name).size} of ${drawers.items.length}` })] : []), make('div', {}, ...marksFor(name)));
  });
}
// How long ago somebody was heard counts on here, between the program's reports.
function ages() {
  for (const { m, seen, row } of crew.values()) {
    const t = age(m), left = Math.max(0, KEPT - t), soon = m.lost && left <= 30, text = soon ? 'Drops in ' + span(left) : m.lost || t > QUIET ? 'Last seen ' + span(t) : '';
    if (seen.textContent !== text) seen.textContent = text;
    row.classList.toggle('soon', soon); row.classList.toggle('old', !m.lost && t > QUIET);
  }
}
setInterval(() => { if (crew.size) ages(); }, 1000);
// No directions are sent, so contacts stand evenly around. Nearer means heard more recently.
function contacts() {
  dots.replaceChildren(...s.members.slice(0, 8).flatMap((m, i, all) => {
    const a = -Math.PI / 4 + i / all.length * Math.PI * 2, r = 46 + (m.lost ? 20 : Math.min(20, m.age_s)), x = C + Math.cos(a) * r, y = C + Math.sin(a) * r, label = m.name;
    const name = drawn('text', { x: Math.max(34, Math.min(150, x)), y: y + (y < C ? -9 : 19), 'text-anchor': 'middle', class: 'name' }, label.length > 9 ? label.slice(0, 8) + '…' : label);
    return [drawn('rect', { x: x - 4, y: y - 4, width: 8, height: 8, class: m.lost ? 'dot faded' : m.condition?.alert ? 'dot hit' : 'dot' }), name];
  }));
}

// ---- power. With the module off the whole console is dark. The hold brings it to life from the
// button outwards, part by part; letting go or disconnecting takes it back.

const LENGTH = .14, FLICKER = [.5, .06, .7, .22, .95, .6, 1], GLYPHS = 'ABCDEFGHJKLMNPRSTUVXYZ0123456789/-<>=+';
const parked = [...document.querySelectorAll('[data-wake]')].map((e) => ({ e, at: +e.dataset.wake, dim: +(e.dataset.dim ?? .5), shared: e.matches('#bar,#vessel,.nets,#crew,#bay') }));
const labels = [$('net-label'), $('server'), $('count'), ...document.querySelectorAll('.check .top span')].map((e) => ({ e, at: +e.closest('[data-wake]').dataset.wake }));
const say = (e, text) => { e.said = text; if (!(s.power > 0 && s.power < 1)) e.textContent = text; };
for (const { e } of labels) e.said = e.textContent;
function aim(from = $(s.size === 'dock' ? 'fire-small' : walled() ? 'fire-wall' : s.up ? 'fire' : 'breaker')) { // the light starts at the button that is held
  const r = (from.offsetWidth ? from : $('fire-small')).getBoundingClientRect(), x = r.x + r.width / 2, y = r.y + r.height / 2;
  const reach = Math.hypot(Math.max(x, innerWidth - x), Math.max(y, innerHeight - y)) * 1.12;
  for (const e of [$('glow'), $('surge')]) { e.style.left = x - reach + 'px'; e.style.top = y - reach + 'px'; e.style.width = e.style.height = reach * 2 + 'px'; }
}
function light() {
  const { power, gain } = s, calm = still.matches, any = running() > 0, key = `${power} ${gain} ${calm} ${any}`, between = power > 0 && power < 1;
  if (key !== s.lit) {
    s.lit = key;
    for (const { e, at, dim, shared } of parked) {
      if (shared && any) { e.style.filter = ''; continue; }
      const x = clamp((power - at) / LENGTH), on = (calm ? power : x <= 0 ? 0 : x >= 1 ? 1 : FLICKER[Math.floor(x * FLICKER.length)]) * gain;
      e.style.filter = on >= 1 ? '' : `grayscale(${(1 - on).toFixed(2)}) brightness(${mix(dim, 1, on).toFixed(2)})`;
    }
    const share = Math.round((calm ? power : clamp(power * 1.1)) * 100), sides = calm ? 0 : 50 - 50 * ease(clamp((power - .55) / .4)), trim = $('trim').firstChild;
    body.style.backgroundColor = share >= 100 ? '' : `color-mix(in srgb, var(--bg) ${share}%, #0b0c0d)`; body.style.borderColor = share >= 100 ? '' : `color-mix(in srgb, var(--frame) ${share}%, #2b2d30)`;
    trim.style.clipPath = `inset(0 ${sides}%)`; trim.style.opacity = calm ? power : power > .55 ? 1 : 0;
    $('glow').style.display = between && !calm && !s.up ? 'block' : 'none'; $('glow').style.transform = `scale(${mix(.12, 1, power).toFixed(3)})`; $('glow').style.opacity = Math.min(1, power * 5);
  }
  $('surge').style.display = s.surge > 0 && !calm ? 'block' : 'none';
  if (s.surge > 0) { const out = 1 - s.surge; $('surge').style.transform = `scale(${mix(.1, 1.25, 1 - (1 - out) ** 1.6).toFixed(3)})`; $('surge').style.opacity = Math.min(1, s.surge * 2.2); }
  // The lettering settles as its panel gets power.
  const beat = Math.floor(performance.now() / 45);
  for (const { e, at } of labels) {
    const x = calm ? 1 : clamp((power - at) / (LENGTH * 1.5)), text = !between || x <= 0 || x >= 1 ? e.said : [...e.said].map((c, i) => c === ' ' || i < x * e.said.length ? c : GLYPHS[(i * 7 + beat * 13) % GLYPHS.length]).join('');
    if (e.textContent !== text) e.textContent = text;
  }
}

const waitNote = () => s.goes && s.now?.game && (s.net !== 'stations' || s.shard === 'ready') ? 'Going on air. Press to stop' : `Waits ${span(Math.max(0, Math.ceil(((s.pause || s.goes) - performance.now()) / 1000)))} for ${s.goes && s.now?.game ? 'your shard' : 'the game'}. Press to stop`;
// The moving parts, at every frame.
function frame() {
  const { phase, p } = s, live = phase === 'live', now = performance.now(), since = (now - s.since) / 1000, calm = still.matches;
  const open = live ? calm ? 1 : clamp(since / .09) : phase === 'lost' ? 1 : 0;
  // Off, the shutters are half closed. The module opens them, and a transmission slams them shut.
  const jaw = !s.up ? phase === 'linking' ? 80 : mix(52, 80, ease(p)) : live || phase === 'lost' ? open * 80 : phase === 'linking' ? s.shut * 34 : p > .955 ? 34 : mix(80, 34, ease(p));
  $('fire').style.setProperty('--jaw', jaw.toFixed(1) + '%');
  rotor.setAttribute('transform', `rotate(${s.turn.toFixed(1)} ${C} ${C})`); rotor.style.opacity = .15 + s.power * .85;
  const lamps = !s.up ? s.power : live || phase === 'lost' || phase === 'linking' ? 1 : p, tone = live ? GREEN : 'var(--hot)', scale = `${Math.ceil(lamps * 36)} ${tone}`;
  if (scale !== s.scale) { s.scale = scale; ticks.forEach((t, i) => t.style.stroke = i / 36 < lamps ? tone : 'var(--frame)'); }
  if (s.pause || s.goes) for (const id of ['note', 'strip-note']) { const text = waitNote(); if ($(id).textContent !== text) $(id).textContent = text; }
  light(); $('breaker').style.setProperty('--k', (s.up ? 1 - s.off : phase === 'linking' ? 1 : ease(p)).toFixed(3));
  document.querySelector('.says').style.opacity = !s.up ? 1 : phase === 'linking' ? clamp((now - s.linking - 500) / 200) : phase === 'arming' && p > .955 ? 0 : 1;
  area.setAttribute('r', live || phase === 'lost' ? R : p && s.up ? R * mix(.3, 1, p) : 0);
  area.style.fill = live ? GREEN : 'var(--hot)'; area.setAttribute('fill-opacity', live ? .13 + s.hit * .6 : .08 + p * .2);
  waves.forEach((wave, i) => {
    const beat = clamp((now - (s.beatAt || 0) - i * 260) / 1500), out = 1 - (1 - beat) ** 2, left = live && !calm && beat > 0 ? (1 - beat) * (i ? .45 : 1) : 0;
    wave.setAttribute('r', 8 + out * 72); wave.setAttribute('stroke-width', 3 - out * 2); wave.setAttribute('stroke-opacity', left); wave.setAttribute('fill-opacity', left * .16);
  });
  body.style.transform = s.hit > 0 && !calm ? `translateX(${Math.round(Math.sin(since * 90) * s.hit * 4)}px)` : '';
  $('flash').style.opacity = calm ? 0 : s.hit;
  $('wipe').style.display = s.wipe > 0 && !calm ? 'block' : 'none'; $('wipe').style.height = ease(s.wipe) * 100 + '%';
  const t = phase === 'live' || phase === 'lost' ? Math.floor(since) : 0;
  $('timer').textContent = `T+${String(Math.floor(t / 60)).padStart(2, '0')}:${String(t % 60).padStart(2, '0')}`;
}
// It stops drawing while nothing moves: with the module off this window costs nothing beside the game.
let last = 0, drawing = false;
function wake() { if (!drawing) { drawing = true; last = performance.now(); requestAnimationFrame(tick); } }
function tick(now) {
  const dt = clamp((now - last) / 1000); last = now; // real time, so that the hold keeps up with its sound beside a busy game
  if (s.wipe > 0) s.wipe = Math.max(0, s.wipe - dt / .42);
  if (s.hit > 0) s.hit = Math.max(0, s.hit - dt / .3);
  if (s.surge > 0) s.surge = Math.max(0, s.surge - dt / .85);
  const boot = s.booting ? (now - s.booting) / lasts() : 1;
  const to = boot < 1 ? clamp(boot * 1.15 - .1) : s.up || s.phase === 'linking' ? 1 : s.phase === 'arming' ? s.p : 0, full = s.up ? s.down ? .72 : 1 : .82;
  s.power = to > s.power ? s.phase === 'arming' ? to : Math.min(to, s.power + dt / .25) : Math.max(to, s.power - dt / (s.phase === 'arming' ? .3 : .6));
  s.gain = full > s.gain ? Math.min(full, s.gain + dt / 1.2) : Math.max(full, s.gain - dt / 1.2);
  // One second to end the connection. Let go before, and nothing happens.
  const before = s.off; s.off = s.parting ? Math.min(1, s.off + dt / HOLD_OFF) : Math.max(0, s.off - dt / .2);
  if (s.off !== before) $('off-small').style.setProperty('--o', s.off * 100 + '%');
  if (s.parting && !s.guided && s.off >= 1) { s.parting = false; tell('disconnect', { net: s.net }); }
  // Turns per second: up to two and a half while it comes up, then hardly any.
  const wanted = boot < 1 ? 2.5 * boot : s.down ? 0 : s.up ? .08 : s.phase === 'linking' ? 2.5 : s.phase === 'arming' ? s.p * s.p * 2.5 : 0;
  s.spin += (wanted - s.spin) * clamp(dt * (wanted > s.spin ? 9 : 2.2)); if (!still.matches) s.turn = (s.turn + s.spin * dt * 360) % 360;
  if (s.phase === 'arming') {
    s.p = s.outer ? clamp((performance.now() - s.outer) / 1000 / HOLD) : clamp(s.held ? s.p + dt / HOLD : s.p - dt / .35);
    if (s.p >= 1 && !s.outer) { // the whole hold: only now does the program connect, or transmit
      s.phase = 'linking'; s.held = false; s.linking = now; s.shut = 1; Sound.charging = null;
      if (s.up) tell('transmit', { net: s.net, terms: s.agreed }); else tell('agree', { net: s.net, terms: s.terms });
    } else if (s.p <= 0 && !s.held) { s.phase = 'safe'; s.note = s.up ? 'Called off, nothing sent' : 'Called off'; $('foot').textContent = s.note; }
    const step = Math.floor(s.p * (s.up ? 4 : 3));
    if (s.held && step > s.step && s.p < 1) Sound.play('relay', .55 + step * .12);
    s.step = step; show();
  } else {
    if (s.phase === 'linking') s.shut = Math.max(0, s.shut - dt / .07);
    frame();
  }
  if (s.booting || busy() || s.up || s.parting || s.off > 0 || s.power > 0 || s.gain !== full || s.surge > 0 || s.hit > 0 || s.wipe > 0 || s.spin > .01) return requestAnimationFrame(tick);
  drawing = false; s.spin = 0; frame();
}

// ---- the last state, once at the start. The page shows what each net would send, and one hold brings
// them all back. The screens come up first, and then every net goes on air with a blow of its own.

const BOOT = 3200, CORE = 60, lasts = () => still.matches ? 700 : BOOT; // ms
const arcs = Object.keys(NETS).map((id, i) => { const r = 54 - i * 12, g = drawn('g', {}); for (const of of ['rest', 'fill']) g.append(drawn('circle', { cx: CORE, cy: CORE, r, pathLength: 100, class: of })); $('core').append(g); return { id, g }; });
$('core').append(drawn('circle', { cx: CORE, cy: CORE, r: 12, class: 'heart' }));
const REACH = { stations: 'Strangers on your shard', iff: 'Your friends', tacnet: 'Your squad' };
function recall(parts) {
  s.recall = { p: 0, held: false, nets: {} };
  for (const { net: id, live, choice } of parts) { s.recall.nets[id] = { live, on: true }; Object.assign(modules[id].choice, choice); }
  if (!s.recall.nets[s.net]) s.net = Object.keys(NETS).findLast((id) => s.recall.nets[id]);
  recalled(); screen('recall');
}
const restored = () => Object.keys(NETS).filter((id) => s.recall.nets[id]?.on);
const waiting = () => restored().some((id) => modules[id].terms === null) || s.recall.nets.tacnet?.on && (unfinished() || s.refused);
function recalled() {
  const { nets } = s.recall, on = restored(), open = new Set([...document.querySelectorAll('#recall-terms details[open]')].map((e) => e.dataset.net));
  $('recall-nets').replaceChildren(...Object.keys(NETS).filter((id) => nets[id]).map((id) => {
    const n = nets[id], m = modules[id], what = NETS[id].fields.filter((key) => shares(id, key)).map((key) => LABEL[key] + (shares(id, key) === 'seal' ? ' for friends' : '')).join(', ') || 'only that somebody is there';
    const b = make('button', { type: 'button', role: 'switch', ariaChecked: n.on }, make('i'), make('span', {}, make('b', { textContent: NETS[id].short }), make('small', { textContent: `${REACH[id]}: ${what}` })), make('em', { textContent: !n.on ? 'Stays off' : n.live ? 'On air' : 'Connected' }));
    b.dataset.net = id; b.onclick = () => { if (s.recall.held) return; n.on = !n.on; Sound.play('relay', .6); recalled(); document.querySelector(`#recall-nets [data-net=${id}]`).focus(); };
    return make('li', {}, b);
  }));
  for (const { id, g } of arcs) g.style.display = nets[id]?.on ? '' : 'none';
  $('recall-squad').hidden = !nets.tacnet?.on; $('recall-note').className = s.refused ? 'bad' : 'quiet';
  $('recall-note').textContent = s.refused || (!$('group').value ? 'The Tacnet starts a new squad: the code from last time opens nothing any more. To join one, type its code.' : unfinished() ? 'A code has nine characters, like K7M2Q-83TF.' : `Joins the squad ${$('group').value.slice(0, 5)}.`);
  const lent = s.recall.lend = !!(s.recall.lend && s.control?.open && !deaf()); $('recall-lend').hidden = !s.control?.open || deaf(); $('recall-lend').ariaChecked = lent; $('recall-lends').textContent = lent ? LENDS + ' With this on, hold with the mouse.' : 'Off each time, unless you switch it on here.';
  $('recall-go').disabled = !on.length || waiting(); const live = on.filter((id) => nets[id].live).length;
  $('recall-says').textContent = !on.length ? 'Nothing is switched on' : live ? `Connects ${on.length}, on air on ${live}` : `Connects ${on.length}`;
  $('recall-terms').replaceChildren(...on.map((id) => { const d = make('details', { open: open.has(id) }, make('summary', { textContent: `Terms: ${NETS[id].short}` }), ...modules[id].text.map((e) => e.cloneNode(true))); d.dataset.net = id; return d; }));
}
$('recall-group').oninput = () => { $('group').value = $('recall-group').value; $('group').oninput(); $('recall-group').value = $('group').value; recalled(); };
$('recall-lend').onclick = () => { if (s.recall.held) return; s.recall.lend = !s.recall.lend; Sound.play('relay', .6); recalled(); };
$('recall-no').onclick = () => {
  if (s.recall.held) return;
  s.recall = null; for (const m of all) { m.terms = null; m.text = []; } s.net = 'tacnet'; blank(); tell('forget'); Sound.play('release', .6); servers(); choices(); screen('setup');
};
function charge(now) {
  const r = s.recall; if (!r) return; const dt = clamp((now - r.last) / 1000), on = restored(); r.last = now; r.p = clamp(r.held ? r.p + dt / HOLD : r.p - dt / .35);
  // One ring and one line after the other, and the floor begins to shake.
  arcs.filter(({ id }) => on.includes(id)).forEach(({ id, g }, i) => { const x = clamp(r.p * on.length - i); g.lastChild.style.strokeDashoffset = 100 - x * 100; document.querySelector(`#recall-nets [data-net=${id}]`).classList.toggle('lit', x >= 1); if (x >= 1 && r.step === i) { r.step++; if (r.held) Sound.play('relay', .6 + i * .15); } });
  $('recall').style.setProperty('--p', r.p.toFixed(3)); if (!still.matches) $('recall').style.transform = r.p > .3 ? `translate(${(Math.random() - .5) * r.p * r.p * 5}px,${(Math.random() - .5) * r.p * r.p * 4}px)` : '';
  if (r.p >= 1) return bringBack();
  if (r.held || r.p > 0) requestAnimationFrame(charge); else { r.going = false; r.step = 0; $('recall').style.transform = ''; }
}
holds($('recall-go'), (key) => { const r = s.recall; if (!r || waiting() || !restored().length || key && r.lend) return; r.held = true; Sound.play('relay', .8); Sound.charge(r.p, 'spinup'); if (!r.going) { r.going = true; r.step = 0; r.last = performance.now(); requestAnimationFrame(charge); } },
  () => { const r = s.recall; if (r?.held) { r.held = false; Sound.hush(); Sound.play('release', .9); } });
function bringBack() {
  const { nets, lend } = s.recall, on = restored(), now = performance.now(); s.recall = null; $('recall').style.transform = ''; Sound.charging = null;
  // The last blow belongs to the net that is in front then.
  s.net = repeater.view = on.at(-1); let at = still.matches ? 0 : BOOT + 100;
  for (const id of on) { const m = modules[id]; m.phase = 'linking'; m.linking = now; if (lend) tell('lend', { net: id, terms: m.terms }); const after = nets[id].live ? at : null; if (after !== null) { m.goes = now + 120000; at += 380; } tell('agree', { net: id, terms: m.terms, after }); }
  for (const id of Object.keys(nets)) if (!on.includes(id)) { modules[id].terms = null; tell('choose', { net: id, choice: modules[id].choice }); } // other terms than for one hold
  servers(); terms(); tab('log'); screen('console'); boot(); Object.keys(modules).forEach(setUp); choices();
  setTimeout(() => { s.booting = 0; }, lasts() + (still.matches ? 0 : 1500));
}
// Every part of the window flickers to life by itself, roughly from the top to the bottom.
const PARTS = '#bar>*,#vessel>*,#left .head,#breaker,#left .meaning,#scope,.check,#fire,#send .always,#crew .head,#door>*,#entry>*,#members>*,#circle>*,#tabs>*,#rows,#text,#agree,footer>*,#foot,#timer,#bay>*';
function boot() {
  s.booting = performance.now(); s.power = 0; s.spin = 0; show(); wake();
  if (still.matches) { $('console').animate([{ opacity: 0 }, { opacity: 1 }], { duration: 700 }); return; }
  Sound.play('restore', 1); Sound.play('slam', .55);
  const [top, bottom, line] = $('boot').children, slide = (e, to) => e.animate([{ transform: 'none' }, { transform: `translateY(${to})` }], { delay: 330, duration: 420, easing: 'cubic-bezier(.7,0,.2,1)', fill: 'both' });
  $('boot').style.display = 'block'; slide(top, '-101%'); slide(bottom, '101%');
  line.animate([{ transform: 'scaleX(0)', opacity: 1 }, { transform: 'scaleX(1)', opacity: 1, offset: .35, easing: 'ease-in' }, { transform: 'scaleX(1) scaleY(5)', opacity: .9, offset: .5 }, { transform: 'scaleX(1) scaleY(.4)', opacity: 0 }], { duration: 900, fill: 'both', easing: 'cubic-bezier(.2,.8,.2,1)' }).onfinish = () => { $('boot').style.display = 'none'; };
  body.animate([{ transform: 'translateY(5px)' }, { transform: 'translateY(-4px)' }, { transform: 'translateY(2px)' }, { transform: 'none' }], { duration: 260 });
  const parts = [...document.querySelectorAll(PARTS)]; s.flicks = [];
  parts.forEach((e, i) => { flick(e, 480 + i / parts.length * 1750 + Math.random() * 420, i); if (e.matches('#breaker,#scope,#fire,.check,#crew .head,#tabs>:first-child')) setTimeout(() => Sound.play('relay', .16 + Math.random() * .2), 540 + i / parts.length * 1750); });
  relight();
}
// The same part gets the same flicker again if it is drawn anew meanwhile, from where it was.
function flick(e, start, i) {
  const dead = { opacity: .03, filter: 'brightness(.4)' }, lit = (o, b) => ({ opacity: o, filter: `brightness(${b})` }), at = (o, k) => ({ ...k, offset: o, easing: 'steps(1,end)' }), r = i * 37 % 80 / 1000;
  e.animate([at(0, dead), at(.1 + r, lit(.9, 2.6)), at(.16 + r, dead), at(.3 + r, lit(.55, 1.6)), at(.35 + r, dead), at(.5 + r, lit(1, 2.2)), at(.58 + r, lit(.2, .7)), at(.68 + r, lit(.8, 1.3)), at(.74 + r, lit(.35, .8)), { ...lit(1, 2.4), offset: .86, easing: 'ease-out' }, { ...lit(1, 1), offset: 1 }], { delay: start - (performance.now() - s.booting), duration: 640 + i * 53 % 360, fill: 'backwards' });
}
function relight() { // the buttons of the nets and of what is sent
  if (!s.booting || still.matches || performance.now() - s.booting > BOOT) return;
  document.querySelectorAll('#left .nets button').forEach((e, i) => flick(e, 620 + i * 230, i * 3 + 1)); document.querySelectorAll('#send .choices button').forEach((e, i) => flick(e, 1500 + i * 190, i * 5 + 2));
}

// The friends page has a script of its own, which has to be there first.
addEventListener('DOMContentLoaded', () => {
  $('name').textContent = document.title; paint(NEUTRAL); tab('terms'); fit(); servers(); choices(); switches(); show();
  Sound.load().then(() => { show(); if (s.recall) recalled(); }).catch(() => { $('sound').ariaPressed = false; $('sound').disabled = true; $('sound').title = 'Sound is not available'; });
  tell('hello');
});
