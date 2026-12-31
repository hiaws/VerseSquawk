'use strict';
// The settings: the player, apps on this computer, and what helps to write one.
const set = { api: null, example: {}, mirror: { on: false }, listeners: 0, key: { known: false }, secret: '', update: null, pin: false, variety: 'mixed' };
const flick = (label, act) => { const b = button('', act); b.classList.add('on'); b.ariaLabel = label; return b; }, turn = (b, yes, off = false) => { write(b, yes ? 'On' : 'Off'); b.ariaPressed = yes; b.disabled = off; };
const setting = (name, text, ...right) => { const title = make('b', { textContent: name }), p = make('p', { textContent: text }), e = make('div', { className: 'set' }, make('div', {}, title, p), ...right); return Object.assign(e, { title_: title, says: p }); };
const number = (label, value = '') => { const e = make('input', { value, inputMode: 'numeric', maxLength: 5, ariaLabel: label }); e.oninput = () => { e.value = e.value.replace(/\D/g, ''); }; return e; };
const full = (...inside) => make('div', { className: 'full' }, ...inside), secret = (placeholder) => make('input', { type: 'password', placeholder, autocomplete: 'new-password', required: true, ariaLabel: placeholder });
const bad = (e, text, yes) => { write(e, text); e.className = yes ? 'bad' : ''; };

// ---- you

const you = {
  name: setting('Callsign', 'Always sent, on all servers. Changing it stops every uplink.', button('Change', () => setup(false))),
  server: setting('Server', '', button('Name or remove', () => editSite()), button('Add a server', () => setup(false, true))),
  agreed: setting('What you agree to', 'What is sent, to whom, and how to stop it.', button('Read all', () => readAll())),
  sound: setting('Sound', 'Alarms play even when muted.', make('input', { type: 'range', min: 0, max: 100, step: 5, ariaLabel: 'Volume' }), button('Mute', null, { className: 'key short mute' })),
  pin: setting('Keep above other windows', 'Keeps it visible over the game.', flick('Keep above other windows', () => pin(!set.pin))),
  file: setting('Your friends, as a file', 'Protected with a password.', button('Back up', () => { backup.hidden = !backup.hidden; restore.hidden = true; }), button('Restore', () => { restore.hidden = !restore.hidden; backup.hidden = true; })),
  update: setting('Updates', '', button('Look now', () => { write(you.update.says, 'Asking GitHub'); tell('look'); }), flick('Look for updates', () => tell('watch', { on: !set.update?.watch })))
};
const backup = make('form', { className: 'full', hidden: true }, secret('New password'), secret('The same again'), make('button', { type: 'submit', className: 'key', textContent: 'Save' }));
const file = make('input', { type: 'file', required: true, ariaLabel: 'Backup file' }), restoring = make('button', { type: 'submit', className: 'key', textContent: 'Replace everything here' }), restore = make('form', { className: 'full', hidden: true }, file, secret('Its password'), restoring);
you.file.append(backup, restore);
backup.onsubmit = (e) => { e.preventDefault(); const [one, two] = [...backup.querySelectorAll('input')].map((i) => i.value); backup.reset(); if (one !== two) return bad(you.file.says, 'The passwords do not match.', true); bad(you.file.says, 'Saving'); tell('backup', { password: one }); };
restore.onsubmit = (e) => e.preventDefault();
twice(restoring, 'Really replace everything?', () => {
  const from = file.files[0], password = restore.querySelector('[type=password]').value; restore.reset(); if (!from) return; if (from.size > 1e6) return bad(you.file.says, 'This is not a backup file.', true);
  const reader = new FileReader(); bad(you.file.says, 'Reading'); reader.onload = () => tell('restore', { data: reader.result.split(',')[1] ?? '', password }); reader.onerror = () => bad(you.file.says, 'The file could not be read.', true); reader.readAsDataURL(from);
});
hear.backup = (m) => { bad(you.file.says, m.text, m.failed); if (!m.failed) backup.hidden = restore.hidden = true; };
function pin(yes) { set.pin = yes; Sound.play('relay', .4); tell('pin', { on: yes }); drawSettings(); }
function updates(m) { set.update = m; $('mine-version').textContent = m.mine; }

// ---- apps on this PC

// The API is always open, so it is on the main page, with its key. A new key is shown once: until the player says that
// it is done, goes somewhere else, or two minutes are over.
const shown = $('fresh-key'), rekey = $('api-key'), SURE = 'Really new?';
twice(rekey, SURE, () => tell('rekey')); { const sure = rekey.onclick; rekey.onclick = (e) => { if (set.key.known) { sure(e); drawApi(); } else tell('rekey'); }; }
const base = () => `http://127.0.0.1:${set.api.port}`, hideKey = () => { clearTimeout(set.hiding); shown.value = ''; drawApi(); };
$('api-copy').onclick = () => copy($('api-copy'), base()); $('copy-key').onclick = () => copy($('copy-key'), shown.value); $('fresh-done').onclick = hideKey;
$('copy-claude').onclick = () => copy($('copy-claude'), `claude mcp add --transport http --scope user verseband ${base()}/mcp --header "Authorization: Bearer ${shown.value}"`);
$('copy-desktop').onclick = () => { const [command, ...args] = set.api.command; copy($('copy-desktop'), JSON.stringify({ mcpServers: { verseband: { command, args, env: { VERSEBAND_KEY: shown.value } } } }, null, 2)); };
function drawApi() {
  const { api, key } = set; if (!api) return; $('fresh').hidden = !shown.value; $('api-copy').disabled = !api.open; if (rekey.textContent !== SURE) write(rekey, key.known ? 'New key' : 'Make a key');
  const wrong = key.problem ?? api.problem ?? (api.off ? 'Off until the next start, because of --no-api.' : key.known && !api.open ? 'Closed. Choose another port in the settings.' : '');
  bad($('api-says'), rekey.textContent === SURE ? 'The old key stops working. Apps that use it need the new one.' : wrong || (key.known ? `Open for your apps at 127.0.0.1:${api.port}.` : 'With a key, your apps and your AI can see who is online.'), wrong && rekey.textContent !== SURE);
}
const doors = (what, label, more = {}) => { const port = number(`Port for ${label}`), go = button('Use this port', () => { const n = +port.value; if (n >= 1024 && n <= 65535) { tell(what, { ...more, port: n }); row.hidden = true; } else port.focus(); }), row = full(port, go); row.hidden = true; port.onkeydown = (e) => { if (e.key === 'Enter') go.click(); }; return { port, more: row, key: button('Port', () => { row.hidden = !row.hidden; if (!row.hidden) port.focus(); }) }; };
const apiDoor = doors('api', 'the API and the mirror'), controlDoor = doors('control', 'remote start and stop', { on: true });
const getExample = button('Download', () => tell('example', { wish: 'get' })), openFolder = button('Folder', () => tell('example', { wish: 'folder' })), startExample = button('Start', () => { Sound.play('relay', .5); tell('example', { wish: 'start' }); });
const programs = {
  example: setting('Demo panel and overlay', '', openFolder, getExample, startExample),
  api: setting('API: who is online', '', apiDoor.key, apiDoor.more),
  mirror: setting('Telemetry mirror', '', flick('Telemetry mirror', () => tell('mirror', { on: !set.mirror.on }))),
  control: setting('Remote start and stop', '', controlDoor.key, flick('Remote start and stop', () => tell('control', { on: !control.on, port: control.port })), controlDoor.more)
};

// ---- for developers

const counts = Object.fromEntries([['friends', 'Friends', 3], ['squad', 'Squad', 5], ['strangers', 'Strangers', 2]].map(([key, label, n]) => [key, Object.assign(number(label, n), { maxLength: 2 })]));
const cast = () => ({ ...Object.fromEntries(Object.entries(counts).map(([key, e]) => [key, Math.min(30, +e.value || 0)])), variety: set.variety }), recast = () => { if (set.api?.demo) tell('demo', { on: true, cast: cast() }); drawSettings(); };
for (const e of Object.values(counts)) e.onchange = () => { e.value = Math.min(30, +e.value || 0); recast(); };
const moods = [['calm', 'Calm'], ['mixed', 'Everything'], ['battle', 'Battle']].map(([key, label]) => { const b = button(label, () => { set.variety = key; Sound.play('relay', .4); recast(); }); b.dataset.key = key; return b; });
const demo = flick('Simulate players', () => { Sound.play('relay', .5); tell('demo', { on: !set.api.demo, cast: cast() }); }), pathKey = button('Copy path', () => copy(pathKey, set.api.file)), licence = make('pre');
const licences = make('details', {}, make('summary', { textContent: 'Licences' }), licence); licences.ontoggle = async () => { if (licences.open && !licence.textContent) licence.textContent = await (await fetch('/licences.txt')).text(); };
const made = setting('Simulate players', 'They appear in the API and in this window, and hide real people. Nothing is sent.', demo), folk = [...Object.entries(counts).map(([, e]) => setting(e.ariaLabel, '', e)), setting('Situation', '', ...moods)];

$('pages').replaceChildren(...[['you', 'You', '', Object.values(you)], ['programs', 'Apps on this PC', 'For a Stream Deck, a second screen, your own tools or an AI. Apps that you connect yourself need the API key from Home. Nothing here leaves this PC through Verseband.', Object.values(programs)],
  ['dev', 'For developers', 'Test your app without other people.', [made, ...folk, setting('File with the address', 'api.json, while Verseband is open', pathKey), licences]]]
  .map(([key, title, intro, all]) => { const e = make('section', { className: 'page' }, heading(title), ...(intro ? [make('p', { className: 'intro', textContent: intro })] : []), ...all); e.dataset.page = key; return e; }));
for (const b of document.querySelectorAll('#settings nav [data-page]')) b.onclick = () => { Sound.play('relay', .4); page(b.dataset.page); };
function page(key) { for (const e of document.querySelectorAll('#pages .page')) e.classList.toggle('on', e.dataset.page === key); for (const b of document.querySelectorAll('#settings nav [data-page]')) b.ariaPressed = b.dataset.page === key; }
// Windows keeps this, and the player can change it in the Task Manager too. So it is asked for whenever the settings open.
$('startup').onclick = () => { Sound.play('relay', .4); tell('startup', { on: $('startup').ariaChecked !== 'true' }); };
hear.startup = (m) => {
  const b = $('startup'), yes = m.on === true, was = b.ariaChecked === 'true'; b.hidden = m.on === null; b.ariaChecked = yes; write(b.lastElementChild, yes ? 'On' : 'Off');
  if (m.problem) say(m.problem, true); else if (yes !== was && b.dataset.known) say(yes ? 'Opens with Windows, minimized.' : 'No longer opens with Windows.'); b.dataset.known = 'yes';
};
sounds(you.sound); page('you');

function leaving(name) { if (name === 'settings') tell('startup', {}); if (name !== 'home') hideKey(); drawSettings(); watching(); }
function drawSettings() {
  write(you.name.title_, `Callsign: ${s.callsign}`); write(you.server.title_, `Server: ${front.name}`); write(you.server.says, `${bare(front.address)}. Trusted. ${runsOn(front)} ${places().length > 1 ? `You have ${places().length} servers. ` : ''}Only you see the name.`); turn(you.pin.querySelector('.on'), set.pin);
  const { update: up, api, mirror, key } = set; if (up) { if (up.note || !you.update.says.textContent) write(you.update.says, up.note || 'You are asked before anything is installed. Servers update automatically.'); turn(you.update.querySelector('.on'), up.watch); }
  drawApi();
  const { example: ex } = set; programs.example.hidden = !ex.possible; openFolder.hidden = startExample.hidden = !ex.here; getExample.hidden = ex.here && ex.new; getExample.disabled = ex.getting || ex.runs; startExample.disabled = ex.getting; write(getExample, ex.here ? 'Update' : 'Download'); write(startExample, ex.runs ? 'Show' : 'Start'); getExample.classList.toggle('main', !ex.here); startExample.classList.toggle('main', !!ex.here);
  bad(programs.example.says, ex.problem ?? (ex.getting ? 'Downloading' : ex.runs ? 'Open. It closes when you close Verseband.' : ex.kept ? `Updated. The one before is in the folder ${ex.kept}, with your changes.` : ex.here ? 'Who is online, for a second screen, and a small overlay for the game. Started here, it needs no key.' : 'Who is online, for a second screen, and a small overlay for the game. About 5 MB, from our page on GitHub.'), ex.problem);
  if (api) { bad(programs.api.says, api.problem ?? (api.off ? 'Off until the next start, because of --no-api.' : `Always on. Address: 127.0.0.1:${api.port}${api.open ? '' : key.known ? ', closed right now' : '. Needs a key: make one on Home'}`), api.problem); }
  const plays = !!api?.demo; turn(demo, plays); for (const e of folk) e.classList.toggle('off', !plays); for (const e of [...Object.values(counts), ...moods]) e.disabled = !plays;
  const closed = mirror.on && api && !api.served; bad(programs.mirror.says, mirror.problem ?? (closed ? 'Closed, like the API.' : mirror.on ? `Same address as the API. ${set.listeners ? several(set.listeners, 'app', 'apps') : 'No apps'} connected. Your telemetry, and the game's actions if you allow them in the game. Apps with the game's passphrase get only this, not the API.` : 'Off. Gives apps your telemetry and the game\'s actions.'), mirror.problem || closed); turn(programs.mirror.querySelector('.on'), mirror.on);
  if (control) { bad(programs.control.says, control.problem ?? (control.on ? `Address: 127.0.0.1:${control.port}. Apps can stop the uplink, and restart what you started with the mouse, until you stop it here.` : 'Lets apps stop the uplink, and restart what you started with the mouse.'), control.problem); turn(programs.control.querySelector('.on'), control.on); }
  for (const b of moods) b.ariaPressed = b.dataset.key === set.variety;
}
hear.api = (m) => { if (!m.problem || !set.api) apiDoor.port.value = m.port; set.api = m; drawSettings(); };
hear.example = (m) => { set.example = m; drawSettings(); };
hear.control = (m) => { if (!m.problem || !control) controlDoor.port.value = m.port; control = m; drawSettings(); };
hear.mirror = (m) => { set.mirror = m; drawSettings(); };
hear.listeners = (m) => { set.listeners = m.count; drawSettings(); };
hear.key = (m) => { set.key = { known: m.known, problem: m.problem }; if (m.secret) { shown.value = m.secret; m.secret = null; clearTimeout(set.hiding); set.hiding = setTimeout(hideKey, 120000); } drawSettings(); if (shown.value) { if (s.screen !== 'home') screen('home'); $('copy-key').focus(); } };
