'use strict';
// The page shows what the program says and passes on what the player does. It decides nothing about
// what is sent. All text goes in as text, never as markup: names come from other players.
const $ = (id) => document.getElementById(id), body = document.body;
const make = (tag, set = {}, ...inside) => { const e = Object.assign(document.createElement(tag), set); e.append(...inside); return e; };
const drawn = (tag, set, ...inside) => { const e = document.createElementNS('http://www.w3.org/2000/svg', tag); for (const k in set) e.setAttribute(k, set[k]); e.append(...inside); return e; };
const tell = (what, more = {}) => window.ipc.postMessage(JSON.stringify({ do: what, ...more }));
const clamp = (v) => Math.max(0, Math.min(1, v)), ease = (t) => t * t * (3 - 2 * t), mix = (a, b, t) => a + (b - a) * t;
const HOLD = 2.6, HOLD_OFF = 1, GREEN = 'var(--green)', ROWS = 200, SIZES = { console: [440, 900], wide: [860, 570], dock: [440, 168] };
const still = matchMedia('(prefers-reduced-motion: reduce)');
const clock = (ms) => new Date(ms).toLocaleTimeString('en-GB');

// The page's own words for the nets. What a name means comes from the program.
const NETS = {
  tacnet: { sub: 'The squad\'s net', always: ['callsign', 'ship', 'status', 'condition'], choices: ['place', 'handle'], sealed: 'Handle for your friends: always, sealed', fields: ['callsign', 'handle', 'ship', 'place', 'status', 'condition'],
    callsign: 'Callsign. It does not have to be your account name', short: 'Tacnet' },
  iff: { sub: 'Friend or foe', always: ['in-game handle'], choices: ['callsign', 'ship', 'place'], fields: ['callsign', 'handle', 'ship', 'place'],
    callsign: 'Callsign, if you want one', short: 'IFF' },
  stations: { sub: 'Your whole shard', always: ['that somebody is there'], choices: ['callsign', 'place'], fields: ['callsign', 'place'],
    callsign: 'Callsign for strangers, if you want one', short: 'All stations' }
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
// The same button brings it up and transmits. `phase` says how far the button is.
const module = (choice) => ({
  up: false, down: false, agreed: 0, agreedAt: 0, phase: 'safe', p: 0, since: 0, held: false, step: 0, linking: 0, shut: 0, terms: null, text: [], starts: true, group: '', server: '', callsign: '', door: null,
  others: 0, faded: new Set(), sent: null, last: null, repeat: null, beatAt: 0, note: '', shard: '', back: false, left: false, choice
});
const modules = { tacnet: module({ callsign: true, handle: false, ship: false, place: false }), iff: module({ callsign: true, handle: false, ship: false, place: false }), stations: module({ callsign: true, handle: false, ship: false, place: false }) };
// `s` is what the window shows, with the module of the net that is in front.
const s = {
  net: 'tacnet', away: false, screen: 'setup', tab: 'terms', size: 'console', hit: 0, wipe: 0, spin: 0, turn: 0, power: 0, gain: .82, surge: 0, lit: '', now: null, cls: undefined,
  members: [], silent: 0, gone: 0, told: false, ally: null, servers: [], possible: false, friends: [], names: {}, newest: true, code: false, mirror: false, actions: false, watch: true, from: 'setup',
  applied: '', refused: '', parting: false, off: 0 // the squad code that the program has, why it did not take it, and how far Disconnect is held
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
  if (id === s.net || s.phase === 'arming') return;
  s.net = id; s.hit = s.surge = 0; s.parting = false; s.off = 0; terms(); choices(); show();
}
const ready = () => s.up ? !s.down : s.terms !== null;
const busy = () => s.phase !== 'safe';
// On All stations, without a shard: nobody can be reached.
const cutOff = () => s.net === 'stations' && (s.up ? !s.down && s.shard === 'none' : !!s.now && !s.now.shard);
const net = () => NETS[s.net];

// ---- what the player does

function press() {
  if (s.phase === 'safe') {
    if (!s.up && s.size === 'dock') return size('console'), tab('terms'); // nobody agrees to what they cannot see
    if (!ready()) return Sound.play('relay', .5);
    if (s.up && s.net === 'stations' && s.shard !== 'ready') { s.note = s.shard === 'tuning' ? 'Tuning in, a moment' : ''; Sound.play('relay', .5); return show(); }
    if (!s.up && s.net === 'tacnet' && !s.back && (unfinished() || s.refused)) { Sound.play('relay', .5); setTimeout(() => $('group').focus()); $('entry').classList.remove('look'); void $('entry').offsetWidth; $('entry').classList.add('look'); return; }
    if (!s.up) tab('terms');
    s.phase = 'arming'; s.held = true; s.step = 0; s.note = ''; aim();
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
const release = () => { if (s.phase === 'arming' && s.held) { s.held = false; Sound.hush(); Sound.play('release', .9); } };
for (const button of [$('fire'), $('fire-small')]) {
  button.onpointerdown = (e) => { if (e.button === 0) { button.setPointerCapture(e.pointerId); press(); } };
  button.onpointerup = button.onpointercancel = button.onblur = release;
  button.onkeydown = (e) => { if (e.key === ' ' || e.key === 'Enter') { e.preventDefault(); if (!e.repeat) press(); } };
  button.onkeyup = release;
}
// Disconnect is beside it, and wants a hold of its own: a slip must not cost the squad.
const part = () => { if (!s.up || s.phase === 'arming' || s.parting) return; s.parting = true; s.off = 0; Sound.play('relay', .7); wake(); };
const stay = () => { if (!s.parting) return; s.parting = false; Sound.play('release', .5); if (s.up && s.phase === 'safe') s.note = 'Hold Disconnect for a second'; show(); };
for (const button of [$('off'), $('off-small')]) {
  button.onpointerdown = (e) => { if (e.button === 0) { button.setPointerCapture(e.pointerId); part(); } };
  button.onpointerup = button.onpointercancel = button.onblur = stay;
  button.onkeydown = (e) => { if (e.key === ' ' || e.key === 'Enter') { e.preventDefault(); if (!e.repeat) part(); } };
  button.onkeyup = stay;
}
oncontextmenu = (e) => { if (!e.target.closest('input,textarea,#text,#rows')) e.preventDefault(); };
ondragover = ondrop = (e) => e.preventDefault();
$('bar').onpointerdown = (e) => { if (e.button === 0 && !e.target.closest('button')) tell('drag'); };
$('minimize').onclick = () => tell('minimize');
$('close').onclick = () => tell('close');
$('pin').onclick = () => { const on = $('pin').ariaPressed !== 'true'; $('pin').ariaPressed = on; tell('pin', { on }); };
$('sound').onclick = () => { const on = !Sound.on; Sound.mute(!on); $('sound').ariaPressed = on; if (on) Sound.play('relay', .6); };
function size(name) {
  s.size = body.dataset.size = name;
  $('dock').textContent = name === 'dock' ? 'Open' : 'Dock'; $('wide').textContent = name === 'wide' ? 'Narrow' : 'Wide'; $('wide').hidden = name === 'dock';
  tell('size', { width: SIZES[name][0], height: SIZES[name][1] });
}
$('dock').onclick = () => { if (s.phase !== 'arming') size(s.size === 'dock' ? 'console' : 'dock'); };
$('wide').onclick = () => size(s.size === 'wide' ? 'console' : 'wide');
function tab(name) { s.tab = body.dataset.tab = name; for (const t of ['terms', 'log', 'ally']) $('tab-' + t).ariaSelected = t === name; }
for (const t of ['terms', 'log', 'ally']) $('tab-' + t).onclick = () => tab(t);
$('leave').onclick = () => {
  if (busy() || s.up) return;
  tell('leave', { net: s.net }); s.terms = null; if (s.net === 'tacnet') blank(); $('problem').textContent = ''; servers(); screen('setup');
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
  const said = button.textContent; let asked = 0;
  button.onclick = (e) => { e.preventDefault(); if (button.form && !button.form.reportValidity()) return; clearTimeout(asked); if (asked) { asked = 0; button.textContent = said; act(); } else { button.textContent = sure; asked = setTimeout(() => { asked = 0; button.textContent = said; }, 3000); } };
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
$('to-friends').onclick = () => { $('friend-problem').textContent = ''; screen('friends'); };
$('from-friends').onclick = () => screen('setup');
$('gear').onclick = () => { if (s.phase === 'arming') return; if (s.screen === 'settings') return screen(s.from); if (['setup', 'console', 'friends'].includes(s.screen)) { s.from = s.screen; screen('settings'); } };
$('from-settings').onclick = () => screen(s.from);
$('mirror').onclick = () => { if (s.mirror) s.actions = false; tell('mirror', { on: !s.mirror, actions: false }); };
$('mirror-actions').onclick = () => { s.actions = !s.actions; tell('mirror', { on: true, actions: s.actions }); };
$('api').onclick = () => { if (s.api) tell('api', { on: !s.api.on, port: s.api.port }); };
$('api-port').oninput = () => { $('api-port').value = $('api-port').value.replace(/\D/g, ''); switches(); };
$('api-port').onkeydown = (e) => { if (e.key === 'Enter' && !$('api-set').disabled) $('api-set').click(); };
const wanted = () => { const port = +$('api-port').value; return port >= 1024 && port <= 65535 ? port : 0; };
$('api-set').onclick = () => tell('api', { on: true, port: wanted() });
$('demo').onclick = () => tell('demo', { on: !s.api.demo });
$('copy-file').onclick = () => copy($('copy-file'), s.api.file);
$('copy-example').onclick = () => copy($('copy-example'), $('example').textContent);
$('watch').onclick = () => tell('watch', { on: !s.watch });
$('look').onclick = () => { $('update-note').textContent = 'Asking GitHub'; tell('look'); };
$('news-yes').onclick = () => tell('update', { yes: true });
$('news-no').onclick = () => tell('update', { yes: false });
function switches() {
  const api = s.api; if (api) {
    for (const [id, on, text] of [['api', api.on, `API: ${api.on ? 'on' : 'off'}`], ['demo', api.demo, `Demo: ${api.demo ? 'on' : 'off'}`]]) { $(id).ariaPressed = on; $(id).textContent = text; }
    $('demo').disabled = !api.on; $('api-set').disabled = !api.on || !wanted() || wanted() === api.port; $('dev-state').textContent = api.demo ? 'Demo is on' : '';
    $('api-state').textContent = api.problem ?? (!api.on ? 'No program can read anything.' : api.open ? `Open at http://127.0.0.1:${api.port}${api.demo ? ', with made-up players' : ''}.` : `Opens at http://127.0.0.1:${api.port} with the first net or the demo.`); $('api-state').className = api.problem ? 'bad' : '';
  }
  const set = (id, on, text) => { $(id).ariaPressed = on; $(id).textContent = text; };
  set('mirror', s.mirror, `Mirror: ${s.mirror ? 'on' : 'off'}`); set('mirror-actions', s.mirror && s.actions, `Actions in the game: ${s.mirror && s.actions ? 'allowed' : 'refused'}`); $('mirror-actions').disabled = !s.mirror;
  set('watch', s.watch, `Look for updates: ${s.watch ? 'on' : 'off'}`); $('gear').dataset.on = s.mirror || s.api?.demo ? 'yes' : 'no';
  const n = s.listeners ?? 0; if (!s.mirrorProblem) $('mirror-state').textContent = s.mirror ? `Open at 127.0.0.1:${s.port}. ${n ? `${n} ${n === 1 ? 'program listens' : 'programs listen'}.` : 'No program listens right now.'}` : '';
}
$('by-code').onsubmit = (e) => { e.preventDefault(); s.adding = true; tell('befriend', { name: $('friend-name').value, code: $('friend-code').value }); };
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
$('passphrase').onsubmit = (e) => { e.preventDefault(); tell('passphrase', { text: $('secret').value }); $('secret').value = ''; };
for (const back of document.querySelectorAll('.back')) back.onclick = () => { tell('leave', { net: s.net }); if (s.net === 'tacnet') blank(); $('secret').value = ''; screen('setup'); };
function screen(name) {
  const other = all.some((m) => m.up || m.terms !== null); $('to-console').hidden = !other;
  if (name === 'setup' && !other && s.screen !== 'settings') { s.now = null; s.cls = undefined; paint(NEUTRAL); $('maker').textContent = 'On foot'; $('craft').textContent = 'No ship detected'; $('signal').textContent = ''; $('who').textContent = ''; }
  s.screen = body.dataset.screen = name; if (name !== 'console' && s.size === 'dock') size('console'); show(); }

// The nets and the switches, on the first page and in the console.
function choices() {
  const setup = s.screen !== 'console', off = busy(), alone = !s.friends.length;
  if (setup) $('to-console').hidden = !all.some((m) => m.up || m.terms !== null);
  for (const place of document.querySelectorAll('.nets')) {
    place.replaceChildren(...Object.keys(NETS).map((id) => ({ id, name: s.names[id]?.name ?? id, sub: NETS[id].sub })).map((n) => {
      const m = modules[n.id], state = m.phase === 'live' ? 'On air' : m.phase === 'lost' || m.down ? 'Link lost' : m.up ? 'Connected' : '';
      const b = make('button', { type: 'button', disabled: s.phase === 'arming', title: s.names[n.id]?.meaning ?? '' }, n.name, make('small', { textContent: state || n.sub }));
      b.ariaPressed = n.id === s.net; b.dataset.state = { 'On air': 'live', 'Link lost': 'lost', Connected: 'up' }[state] ?? 'off';
      b.onclick = () => {
        if (s.phase === 'arming' || n.id === s.net) return; if (n.id === 'iff' && alone && !m.up) return lonely();
        Sound.play('relay', .7); front(n.id);
        if (s.screen === 'console' && !s.up && s.terms === null && s.phase === 'safe') tell('choose', { net: s.net, choice: s.choice }); // it takes server and callsign from the other net
      };
      return b;
    }));
  }
  const lost = s.screen === 'console' && cutOff(); for (const p of document.querySelectorAll('.meaning')) { p.textContent = lost ? NO_SHARD : s.names[s.net]?.meaning ?? ''; p.classList.toggle('warn', lost); }
  for (const p of document.querySelectorAll('p.always')) p.textContent = ['Always: ' + net().always.join(', '), net().sealed].filter(Boolean).join('.\n');
  door(); $('callsign-label').textContent = net().callsign; $('strip-net').textContent = s.names[s.net]?.name ?? '';
  for (const place of document.querySelectorAll('.choices')) {
    place.replaceChildren(...net().choices.map((key) => {
      const missing = key === 'callsign' && !setup && !s.callsign, on = s.choice[key] && !missing;
      const b = make('button', { type: 'button', textContent: `${LABEL[key]}: ${on ? 'yes' : 'no'}`, disabled: off || missing, title: HINT[key] ?? '' });
      b.ariaPressed = on;
      b.onclick = () => { if (busy()) return; s.choice[key] = !on; Sound.play('relay', .5); changed(); };
      return b;
    }));
  }
}
function changed() {
  if (s.screen === 'console') { if (s.up) s.note = 'Changed. Agree again'; s.terms = null; tell('choose', { net: s.net, choice: s.choice }); }
  choices(); show();
}
function lonely() { $('friend-problem').textContent = 'IFF reaches only your friends. Add one first.'; if (s.screen === 'console') return event('IFF reaches only your friends. Add one first, from the squad.', true); screen('friends'); }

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
  if (!s.last) { row('SENT', by + m.text, 'out', m.time); s.repeat = null; } // the first one in full, then what is different
  else if (m.changed) {
    const news = [...now].filter(([k, v]) => s.last.get(k) !== v).map(([k, v]) => `${k} ${v}`).concat([...s.last.keys()].filter((k) => !now.has(k)).map((k) => `${k} left out`));
    row('SENT', by + 'Changed: ' + news.join(', '), 'out', m.time); s.repeat = null;
  }
  else if (!s.repeat) s.repeat = { n: 1, li: row('SENT', by + 'The same again', 'out same', m.time) };
  else { s.repeat.n++; const [time, , what] = s.repeat.li.children; time.textContent = clock(m.time); what.textContent = `${by}The same again, ${s.repeat.n} times`; }
  s.last = now; s.sent = m; s.beatAt = performance.now(); if (s.away) return;
  if (s.size === 'dock') { const v = seenBy(m); $('foot').textContent = 'Sent: ' + ([v.ship, v.status, v.place].filter(Boolean).join(', ') || v.handle || 'nothing about you'); }
  if (!still.matches) for (const id of ['air', 'fire', 'fire-small', 'strip-checks']) { $(id).classList.remove('beat'); void $(id).offsetWidth; $(id).classList.add('beat'); }
}
const seenBy = (m) => s.net === 'iff' ? m?.friends ?? {} : { ...m?.all, handle: m?.all?.handle ?? (m?.friends?.handle && m.friends.handle + ' (friends only)') };
function condition(c, long) {
  if (!c) return '';
  const k = c.craft ?? {}, some = (label, v, unit = '') => v === undefined ? [] : [label + v + unit];
  return [...some('HP ', c.hp), ...some('hull ', k.hull), ...(k.shields?.length ? ['shields ' + (long ? k.shields.join('/') : Math.round(k.shields.reduce((a, b) => a + b) / k.shields.length))] : []),
    ...some('fuel ', k.hydrogen), ...some('quantum ', k.quantum), ...some('', k.mode),
    ...(long ? [...some('', c.role), ...some('', k.decoys, ' decoys'), ...some('', k.noise, ' noise'), ...(k.warnings?.length ? ['warning: ' + k.warnings.join(' ')] : []), ...some('to ', k.destination), ...some('in ', k.eta_s, ' s'), ...some('', c.alert)] : [])].join(', ');
}
function air() {
  const on = s.phase === 'live' && s.sent, message = seenBy(on ? s.sent : s.now?.nets?.[s.net]);
  $('air-title').textContent = on ? 'On air' : s.phase === 'lost' ? 'Link lost, not sending' : 'Not sending. It would be:';
  $('air-info').textContent = on ? `No. ${s.sent.number}, ${clock(s.sent.time)}, ${s.sent.bytes} bytes sealed` : '';
  $('fields').replaceChildren(...net().fields.flatMap((key) => {
    const off = net().choices.includes(key) && !s.choice[key] && !message[key], value = key === 'condition' ? condition(message.condition, true) : message[key];
    return [make('dt', { textContent: LABEL[key] }), make('dd', { textContent: off ? 'Not shared' : value || 'Nothing right now', className: (off || !value ? 'off ' : '') + (key === 'condition' ? 'more' : '') })];
  }));
  $('signs').textContent = s.net === 'stations' ? '' : s.net === 'iff' || s.friends.length ? ', your friends\' signs' : ', random friend signs';
}

// ---- what the program says

function off() { s.up = s.down = false; if (!s.away) { s.parting = false; s.off = 0; } s.shard = ''; if (s.net === 'tacnet') s.code = false; s.phase = 'safe'; s.p = 0; s.held = false; s.door = null; s.others = 0; s.faded.clear(); quiet(); if (s.net === 'tacnet') ally(null); }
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
  const before = s.ally; s.ally = m; $('tab-ally').hidden = !m; $('strip-ally').hidden = !m; body.dataset.ally = m ? m.step : '';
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
$('strip-ally').onclick = () => { size('console'); tab('ally'); };
function fail(text) { off(); s.terms = null; if (s.net === 'tacnet') blank(); if (s.away) return event(text, true); Sound.hush(); $('problem').textContent = text; screen('setup'); }
// The terms of the net in front.
function terms() {
  $('who').textContent = s.callsign; say($('server'), s.server.replace(/^https?:\/\//, '')); $('server').title = s.server;
  $('text').replaceChildren(...s.text); $('text').scrollTop = 0;
}
const heard = {
  start(m) { for (const n of m.nets) s.names[n.id] = n; if (m.problem) $('problem').textContent = m.problem; s.servers = m.servers ?? []; for (const one of all) one.server ||= m.last ?? ''; servers(); choices(); show(); },
  friends(m) {
    s.friends = m.names; s.possible = m.possible; $('to-friends').hidden = !m.possible; $('to-friends').textContent = `Friends: ${m.names.length}`; $('mine').value = m.code ?? ''; $('friend-problem').textContent = m.problem ?? '';
    if (s.adding && !m.problem) { $('friend-name').value = $('friend-code').value = ''; } s.adding = false;
    if (!m.names.length && s.net === 'iff' && !busy() && !s.up) front('tacnet');
    $('names').replaceChildren(...m.names.map((name) => {
      const b = make('button', { type: 'button', className: 'small', textContent: 'Remove' }); twice(b, 'Really remove', () => tell('unfriend', { name }));
      return make('li', {}, make('span', { textContent: name }), b);
    }));
    choices();
  },
  backup(m) { noted(m.text, m.failed); $('safe').open = true; },
  error(m) { fail(m.text); },
  // Such as the Tacnet without a callsign: that is asked on the first page.
  refused(m) { if (s.terms === null && !s.up && !s.away) { $('problem').textContent = m.text; servers(); screen('setup'); } else event(m.text, true); },
  busy(m) { $('doing').textContent = m.text; screen('busy'); },
  trust(m) { $('address').textContent = m.address; $('fingerprint').textContent = m.fingerprint; screen('trust'); },
  passphrase(m) { $('why').textContent = m.why || 'It could not be read from the game\'s settings.'; screen('passphrase'); $('secret').focus(); },
  terms(m) {
    s.terms = m.id; s.starts = m.starts; s.back = m.back; if (m.squad) s.group = m.squad; s.callsign = m.callsign; s.server = m.server;
    s.text = m.terms.flatMap(({ head, lines }) => [make('h3', { textContent: head }), ...(head === 'What is sent' ? sentLines(lines) : [make('p', { textContent: head === 'How often' ? lines.join('\n') : lines.join(' ') })])]);
    if (!s.servers.includes(m.server)) s.servers.push(m.server);
    if (s.away) return;
    servers(); terms();
    if (s.screen !== 'console' && s.screen !== 'friends') { tab('terms'); screen('console'); }
    choices(); show();
  },
  now(m) {
    s.now = m;
    if (s.shardKnown !== m.shard) { s.shardKnown = m.shard; choices(); }
    if (m.class !== s.cls) { const first = s.cls === undefined; s.cls = m.class; if (running() && (!first || m.class)) { s.wipe = 1; Sound.play('switch', .8); } paint(themeFor(m.class)); }
    $('maker').textContent = m.class ? makerOf(m.class)?.name ?? 'Unknown maker' : m.signal ? 'On foot' : 'No data';
    $('craft').textContent = m.class ? m.ship || m.class.split('_').slice(1).join(' ') : m.signal ? 'No ship under your control' : 'Waiting for the game';
    $('signal').textContent = m.signal ? '' : 'No telemetry';
    if (m.ended && !busy() && !running()) { tell('leave', { net: null }); for (const one of all) one.terms = null; fail(m.ended); }
    show();
  },
  squad(m) { s.refused = m.problem; show(); },
  ready() {
    if (s.phase !== 'linking') return;
    s.up = true; s.agreed = s.terms; s.agreedAt = Date.now(); s.phase = 'safe'; s.p = 0; s.since = performance.now(); s.note = ''; if (!s.away) { s.hit = .45; s.surge = 1; aim(); }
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
  retuned() { s.phase = 'safe'; s.p = 0; quiet(); s.note = 'Another shard, you are silent'; Sound.play('cut'); event('You are on another shard now. Nobody sees you there until you transmit again.', true); show(); },
  api(m) {
    if (!m.problem || !s.api) $('api-port').value = m.port;
    s.api = m; $('api-file').value = m.file;
    $('example').textContent = `$api = Get-Content '${m.file.replaceAll("'", "''")}' | ConvertFrom-Json\n$all = Invoke-RestMethod $api.url -Headers @{ Authorization = "Bearer $($api.token)" }\n$all.contacts | Format-Table callsign, ship, status, lost`; switches();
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
    const first = s.phase !== 'live' && s.phase !== 'lost';
    if (first) Sound.hush();
    s.phase = 'live'; s.held = false; // whatever the page thought: this is what is sent
    if (first) { s.since = performance.now(); Sound.play('slam'); if (!s.away) { s.hit = 1; tab('log'); } event(SAYS[s.net][1]); }
    transmitted(m); show();
  },
  cut() {
    const was = s.phase; s.phase = 'safe'; s.p = 0; quiet();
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
  crew(m) { s.others = m.others; show(); },
  // Everybody on all nets. Who is heard on two of them is one contact.
  contacts(m) { const squad = m.nets.tacnet; s.members = m.contacts; s.silent = squad?.silent ?? 0; s.gone = squad?.away ?? 0; s.told = Object.values(m.nets).some((n) => n?.on_air); s.toldAt = performance.now(); show(); },
  ended(m) {
    const was = s.phase, up = s.up; off();
    if (was === 'live' || was === 'lost') Sound.play('cut'); else { Sound.hush(); Sound.play('release', .8); }
    const left = s.left; s.left = false; if (s.net === 'tacnet' && up) blank();
    if (left) s.note = 'You left the squad'; else if (s.note !== 'Changed. Agree again') s.note = m.failed ? m.text.length < 46 ? m.text : 'Module off. See the log' : up ? 'Disconnected' : 'Called off, nothing sent';
    event(m.failed ? m.text : s.note, m.failed);
    if (!s.away) tab(m.failed ? 'log' : 'terms'); show();
  }
};
const sentLines = (lines) => lines.reduce((all, line) => {
  const found = /^(always|yes|no) +(.*)$/.exec(line);
  if (found) all.push(make('div', { className: found[1].trim() }, make('b', { textContent: found[1].trim() }), make('span', { textContent: found[2] })));
  else all.at(-1).lastChild.textContent += ' ' + line.trim();
  return all;
}, []).concat(make('p'));
function receive(m) { if (m.is === 'contacts') heard.contacts(m); else within(m.net, () => heard[m.is]?.(m)); }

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
  body.dataset.phase = phase; body.dataset.ready = ready() ? 'yes' : 'no'; body.dataset.module = up ? s.down ? 'lost' : 'up' : 'off'; body.dataset.any = onAir() ? 'live' : running() ? 'up' : 'off';
  const alone = cutOff(); body.dataset.array = alone ? 'off' : 'on';
  // The first three belong to the module, the last one to the transmission.
  checks.forEach((c, i) => {
    const send = i === 3, link = i === 2, full = send ? on ? 1 : up ? linking ? 1 : p : 0 : up || linking ? 1 : clamp(p * 3 - i);
    const waits = link && (!up && linking || s.down) || send && (up && linking || lost), done = full >= 1 && !waits, poor = i === 0 && done && !s.now?.signal;
    const kind = poor ? 'poor' : done ? 'good' : full > 0 ? 'busy' : '';
    c.box.className = 'check ' + kind; c.small.className = kind;
    c.bar.style.setProperty('--w', full * 100 + '%'); c.small.style.setProperty('--w', full * 100 + '%');
    c.result.textContent = poor ? 'No data' : done ? ['Read', up ? 'Verified' : 'Known', 'Up', 'On air'][i] : waits ? s.down ? 'Lost' : send ? 'Joining' : 'Connecting' : full > 0 ? send ? 'Charging' : 'Starting' : send ? 'Off' : up ? 'Wait' : 'Off';
  });
  const step = up ? 3 : Math.min(2, Math.floor(p * 3)), percent = Math.floor(p * 100) + '%';
  $('plate').textContent = live ? 'Transmitting' : lost || s.down ? 'Link lost' : linking ? up ? 'Joining' : 'Connecting' : arming ? percent : up ? alone ? 'Comm array' : 'Hold to transmit' : 'Hold to agree';
  const squad = s.net === 'tacnet', tac = modules.tacnet, open = s.net === 'stations';
  $('note').textContent = live ? 'Press to cut' : lost ? 'Trying again. Press to stop' : s.down ? 'Trying again, nothing is sent' : linking ? 'Press to call off' : arming ? checks[step].name : s.note || (up ? squad ? 'Connected, not transmitting' : open && s.shard !== 'ready' ? alone ? 'Disconnected' : 'Tuning in to your shard' : 'Connected, nobody sees you' : squad && s.terms !== null ? s.back ? `Back to your squad ${s.group.slice(0, 5)}` : s.starts ? 'Starts a new squad' : `Joins the squad ${s.group.slice(0, 5)}` : 'Comms module is off');
  $('fire-small').textContent = on || linking ? 'Cut' : arming ? percent : up ? alone ? 'No shard' : 'Hold to send' : 'Read terms';
  const seen = s.members.filter((m) => !m.lost).length, lostOnes = s.members.length - seen, here = s.members.filter((m) => !m.lost && m.nets.includes(s.net)).length, readers = here + (squad ? s.silent : 0);
  const extra = [...(s.silent ? [`${s.silent} silent`] : []), ...(lostOnes ? [`${lostOnes} lost`] : []), ...(s.gone ? [`${s.gone} away`] : [])];
  // Who says nothing can read along on the Tacnet, so they count as well. Who lost the signal does not.
  $('strip-note').textContent = live ? readers ? squad ? `${readers} can see you` : open ? `${here} on your shard` : `${here} ${here === 1 ? 'friend' : 'friends'} here` : 'On air' : lost || s.down ? 'Link lost' : !up ? arming ? checks[step].name : 'Module off' : alone ? 'Comm array disconnected' : phase === 'safe' ? 'Standby' : checks[step].name;
  const besides = Object.keys(modules).filter((id) => id !== s.net && ['live', 'lost'].includes(modules[id].phase)).map((id) => `${NETS[id].short} on air`);
  $('strip-more').textContent = [...besides, s.told && (s.members.length || extra.length) ? [`${seen} here`, ...extra].join(', ') : tac.up && tac.door?.code ? 'Squad ' + tac.door.code.slice(0, 5) : ''].filter(Boolean).join('. ');
  $('scope').setAttribute('aria-label', live ? `Signal is on, ${here} on the net. Shows who is there, not where` : up ? alone ? 'Comm array disconnected' : 'The module runs, signal is off' : 'The module is off');
  $('agree').textContent = up ? `Agreed at ${clock(s.agreedAt)}, until you disconnect` : 'Hold the button to agree to this, until you disconnect';
  $('leave').hidden = up || linking; $('leave').disabled = arming;
  for (const id of ['off', 'off-small']) { $(id).hidden = !up; $(id).disabled = arming; }
  const typed = $('group').value, wrong = s.refused; $('entry').hidden = !squad || up || linking || s.back; $('group').disabled = arming; $('fresh').hidden = !typed; $('fresh').disabled = arming;
  $('entry-note').textContent = wrong || (!typed ? 'Type the code of a squad to join it. Leave it empty to start a new one.' : unfinished() ? 'A code has nine characters, like K7M2Q-83TF.' : s.terms === null ? 'One moment' : `Hold the button to join ${s.group.slice(0, 5)}.`); $('entry-note').className = wrong ? 'bad' : '';
  $('quit').hidden = !squad || !(up || s.back && !linking); $('quit').disabled = arming || linking;
  say($('count'), s.told ? `Contacts: ${[seen || 'nobody else yet', ...extra].join(', ')}` : squad && up ? `Squad: ${s.others ? `${s.others} ${s.others === 1 ? 'other is' : 'others are'} in it` : 'only you so far'}` : open ? 'Shard: unknown until you transmit' : !squad ? 'Friends: unknown until you transmit' : s.back ? 'Squad: your place in it is kept' : s.starts ? 'Squad: starts a new one' : `Squad: joins ${s.group.slice(0, 5)}`);
  const code = tac.up && tac.door; // the way into the squad stays in view, whatever net is in front
  $('door').hidden = !code || !(code.code || code.invite || code.closed); if (code) { $('group-code').hidden = code.closed || !code.code; $('shut').hidden = !code.closed; $('invite').hidden = code.closed || !code.invite; $('copy-code').hidden = $('group-code').hidden; $('group-code').textContent = covered(code.code ?? ''); $('group-code').ariaLabel = s.code ? `Squad code ${code.code}. Hide it` : 'Show the squad code'; }
  const states = s.net + Object.values(modules).map((m) => m.phase + m.up + m.down).join(); if (s.states !== states) { s.states = states; choices(); }
  members(); air(); frame(); wake();
}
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
      r = { row: make('div'), name: make('span'), lines: make('div'), tags: make('div', { className: 'tags' }), seen: make('span', { className: 'seen' }), add: make('button', { type: 'button', className: 'small add', textContent: 'Add friend' }), out: make('button', { type: 'button', className: 'small out', textContent: '×', title: 'Take out of the squad', ariaLabel: 'Take out of the squad' }) };
      r.acts = make('div', { className: 'acts' }, r.add, r.out);
      r.title = make('b', {}, r.name); r.row.append(r.title, r.lines, make('div', { className: 'marks' }, r.tags, r.seen, r.acts)); crew.set(m.id, r);
      r.add.onclick = () => tell('ally', { id: m.id });
      let asked = 0; r.out.onclick = () => { clearTimeout(asked); const calm = () => { asked = 0; r.out.textContent = '×'; r.acts.classList.remove('sure'); }; if (asked) { calm(); return tell('remove', { id: m.id }); } r.out.textContent = 'Really take out'; r.acts.classList.add('sure'); asked = setTimeout(calm, 3000); };
    }
    if ($('members').children[i] !== r.row) $('members').insertBefore(r.row, $('members').children[i] ?? null);
    r.m = m; r.add.hidden = !(modules.tacnet.phase === 'live' && s.possible && m.group && !m.friend && !m.lost); r.add.disabled = !!asking; r.out.hidden = !(modules.tacnet.up && m.group);
    const key = JSON.stringify({ ...m, age_s: 0 }); if (key === r.key) return; r.key = key;
    const c = m.condition, role = c?.role && c.role !== 'unknown' ? c.role : '', alert = !m.lost && c?.alert;
    const lines = [[m.ship, m.status, role].filter(Boolean).join(', ') || (m.group ? 'Nothing right now' : 'Shares no ship'), condition(c), [m.place || 'Location not shared', c?.craft?.destination && 'to ' + c.craft.destination].filter(Boolean).join(', ')];
    if (m.lost) lines[0] = 'Last: ' + lines[0];
    // The handle is what their program says. A friend is one because of the code, not because of the name.
    if (m.handle) lines.push(`Says they are ${m.handle}`);
    r.row.className = 'member' + (m.lost ? ' lost' : '') + (alert ? ' hit' : '');
    r.name.textContent = r.title.title = m.callsign || m.friend_name || 'No name';
    r.lines.replaceChildren(...lines.filter(Boolean).map((textContent) => make('p', { textContent, title: textContent })));
    r.tags.replaceChildren(make('span', { textContent: m.nets.map((id) => NETS[id]?.short ?? id).join(' + '), className: 'on' }), ...(m.friend ? [make('span', { textContent: 'Friend: ' + m.friend_name, className: 'friend' })] : []), ...(alert ? [make('span', { textContent: alert, className: 'alert' })] : []));
  });
  for (const [id, text] of [['silent', s.silent && `${s.silent} silent: in the squad and can read you, but ${s.silent === 1 ? 'sends' : 'send'} nothing.`], ['away', s.gone && `${s.gone} away: lost the connection. The place is kept for 5 minutes.`]]) {
    let p = $('members').querySelector('.' + id); if (!text) { p?.remove(); continue; }
    if (!p) {
      p = make('div', { className: 'none ' + id }, make('span'));
      if (id === 'silent') { const b = make('button', { type: 'button', className: 'small', textContent: 'Take out' }); twice(b, 'Really?', () => tell('silent')); p.append(b); }
    }
    if (p.firstChild.textContent !== text) p.firstChild.textContent = text; if (id === 'silent') p.lastChild.hidden = modules.tacnet.phase !== 'live'; if ($('members').lastChild !== p) $('members').append(p);
  }
  ages();
  const key = JSON.stringify(all.map((m) => [m.id, m.callsign, m.friend_name, m.lost, m.condition?.alert, Math.min(QUIET, m.age_s)]));
  if (key !== s.membersShown) { s.membersShown = key; contacts(); }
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
    const a = -Math.PI / 4 + i / all.length * Math.PI * 2, r = 46 + (m.lost ? 20 : Math.min(20, m.age_s)), x = C + Math.cos(a) * r, y = C + Math.sin(a) * r, label = m.callsign || m.friend_name || '?';
    const name = drawn('text', { x: Math.max(34, Math.min(150, x)), y: y + (y < C ? -9 : 19), 'text-anchor': 'middle', class: 'name' }, label.length > 9 ? label.slice(0, 8) + '…' : label);
    return [drawn('rect', { x: x - 4, y: y - 4, width: 8, height: 8, class: m.lost ? 'dot faded' : m.condition?.alert ? 'dot hit' : 'dot' }), name];
  }));
}

// ---- power. With the module off the whole console is dark. The hold brings it to life from the
// button outwards, part by part; letting go or disconnecting takes it back.

const LENGTH = .14, FLICKER = [.5, .06, .7, .22, .95, .6, 1], GLYPHS = 'ABCDEFGHJKLMNPRSTUVXYZ0123456789/-<>=+';
const parked = [...document.querySelectorAll('[data-wake]')].map((e) => ({ e, at: +e.dataset.wake, dim: +(e.dataset.dim ?? .5), shared: e.matches('#bar,#vessel,.nets,#crew') }));
const labels = [$('net-label'), $('server'), $('count'), ...document.querySelectorAll('.check .top span')].map((e) => ({ e, at: +e.closest('[data-wake]').dataset.wake }));
const say = (e, text) => { e.said = text; if (!(s.power > 0 && s.power < 1)) e.textContent = text; };
for (const { e } of labels) e.said = e.textContent;
function aim() { // the light starts at the button that is on screen
  const r = $(s.size === 'dock' ? 'fire-small' : 'fire').getBoundingClientRect(), x = r.x + r.width / 2, y = r.y + r.height / 2;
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
  light();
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
  const to = s.up || s.phase === 'linking' ? 1 : s.phase === 'arming' ? s.p : 0, full = s.up ? s.down ? .72 : 1 : .82;
  s.power = to > s.power ? s.phase === 'arming' ? to : Math.min(to, s.power + dt / .25) : Math.max(to, s.power - dt / (s.phase === 'arming' ? .3 : .6));
  s.gain = full > s.gain ? Math.min(full, s.gain + dt / 1.2) : Math.max(full, s.gain - dt / 1.2);
  // One second of Disconnect. Let go before, and nothing happens.
  const before = s.off; s.off = s.parting ? Math.min(1, s.off + dt / HOLD_OFF) : Math.max(0, s.off - dt / .2);
  if (s.off !== before) for (const id of ['off', 'off-small']) $(id).style.setProperty('--o', s.off * 100 + '%');
  if (s.parting && s.off >= 1) { s.parting = false; tell('disconnect', { net: s.net }); }
  // Turns per second: up to two and a half while it comes up, then hardly any.
  const wanted = s.down ? 0 : s.up ? .08 : s.phase === 'linking' ? 2.5 : s.phase === 'arming' ? s.p * s.p * 2.5 : 0;
  s.spin += (wanted - s.spin) * clamp(dt * (wanted > s.spin ? 9 : 2.2)); if (!still.matches) s.turn = (s.turn + s.spin * dt * 360) % 360;
  if (s.phase === 'arming') {
    s.p = clamp(s.held ? s.p + dt / HOLD : s.p - dt / .35);
    if (s.p >= 1) { // the whole hold: only now does the program connect, or transmit
      s.phase = 'linking'; s.held = false; s.linking = now; s.shut = 1; Sound.charging = null;
      if (s.up) tell('transmit', { net: s.net, terms: s.agreed }); else tell('agree', { net: s.net, terms: s.terms });
    } else if (s.p <= 0 && !s.held) { s.phase = 'safe'; s.note = 'Called off, nothing sent'; $('foot').textContent = s.note; }
    const step = Math.floor(s.p * (s.up ? 4 : 3));
    if (s.held && step > s.step && s.p < 1) Sound.play('relay', .55 + step * .12);
    s.step = step; show();
  } else {
    if (s.phase === 'linking') s.shut = Math.max(0, s.shut - dt / .07);
    frame();
  }
  if (busy() || s.up || s.parting || s.off > 0 || s.power > 0 || s.gain !== full || s.surge > 0 || s.hit > 0 || s.wipe > 0 || s.spin > .01) return requestAnimationFrame(tick);
  drawing = false; s.spin = 0; frame();
}

$('name').textContent = document.title; paint(NEUTRAL); tab('terms'); servers(); choices(); switches(); show();
Sound.load().catch(() => { $('sound').ariaPressed = false; $('sound').disabled = true; $('sound').title = 'Sound is not available'; });
tell('hello');
