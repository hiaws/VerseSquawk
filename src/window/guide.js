'use strict';
// A short start for whoever writes an app: who is online, by group, and the uplink from elsewhere. Everything else is in
// docs/MANUAL.md. The window tests run every example here as it is, so keep them complete.
const GUIDE = [
  ['start', word('Start'), word('One request gives you everybody who is online, as JSON. These examples are for PowerShell, but any language that can fetch a web address will do.'), [
    // By itself: pasted together with more lines, the question would take the next one as its answer.
    [word('1. Run this, then paste your key.'), `$key = Read-Host 'API key'`],
    [word('2. Who is online. All other examples need these two first.'), `$auth   = @{ Authorization = "Bearer $key" }
$folder = "$env:LOCALAPPDATA\\Verseband"
$api    = (Get-Content "$folder\\api.json" | ConvertFrom-Json).url
$all    = Invoke-RestMethod $api -Headers $auth
$people = $all.contacts
$people | Format-Table name, ship, place, status`],
    [word('More about ships, in the form of the game\'s own telemetry:'), `$more = Invoke-RestMethod ($api -replace 'contacts$', 'telemetry') -Headers $auth
$more.PSObject.Properties.Value |
  ForEach-Object { $_.transponder.name + ': ' + $_.vehicle.state.name }`]
  ], [
    ['name', word('What to show. No two are the same.')],
    ['ship, place, status', word('null if they do not share it, or if it is not known.')],
    ['lost, age_s', word('No signal any more, and the seconds since the last one.')],
    ['me', word('You, in the same form. null while your uplink is off.')],
    ['nets', word('tacnet is your squad, iff your friends, stations the strangers. null while it is off.')]
  ], [word('Once a second is enough.'), word('Show names as text, never as HTML. Other players write them.'), word('Send the key only to 127.0.0.1, and only while api.json is there.')]],
  ['strangers', word('Strangers'), word('Everybody on your server who is neither your friend nor in your squad.'), [
    ['', `$people | Where-Object { -not $_.friend -and -not $_.group } |
  Format-Table name, place, shard, near, distance_gm`]
  ], [
    ['friend, group', word('Both are false.')],
    ['shard', word('same or different. null if it is not known.')],
    ['near', word('true below 1,000 km. If it is false, distance_gm says how far.')],
    ['intent', word('Their status, such as call: lfg and activity: mining.')]
  ], [word('Nobody can check a stranger\'s name.'), word('Their id changes, so you cannot know a stranger again. That is on purpose.')]],
  ['squad', word('Squad'), word('Everybody who came in with the same squad code as you.'), [
    ['', `$people | Where-Object group | Format-Table name, ship, lead, lost
$all.nets.tacnet.lead   # True if you lead it`]
  ], [
    ['group', word('true for your squad. They can be your friends, too.')],
    ['lead', word('This one leads the squad.')],
    ['condition', word('Health, hull, shields and alerts, if they share them.')],
    ['nets.tacnet', word('connected and on_air are about you. silent and away count the others.')],
    ['nets.tacnet.rally', word('Where everybody is to meet, or null.')],
    ['nets.tacnet.requires', word('What everybody in the squad has to share, such as ship and place.')]
  ], [word('Apps cannot make, join or leave a squad. That is done in Verseband.')]],
  ['wing', word('Wing'), word('A squad that is split up into several, with one code for all of them.'), [
    ['', `$people | Where-Object group | Group-Object squad | Format-Table Name, Count
$people | Where-Object squad -eq 'alpha' | Format-Table name, ship
$all.me.squad           # your own one`]
  ], [
    ['squad', word('alpha, bravo, charlie and so on, up to juliett. null if they are in none.')],
    ['group', word('true for everybody in the wing.')],
    ['assigns', word('Leader or officer: can invite strangers, move others to another squad and set the rally point.')],
    ['nets.tacnet.icons', word('What each squad does, such as alpha: light_fighters.')]
  ], [word('Apps can move only you, see App control.')]],
  ['friends', word('Friends'), word('Those who have added you, and you them. You also see them from another shard.'), [
    ['', `$people | Where-Object friend | Format-Table friend_name, callsign, ship, place`],
    [word('What each friend shares with you, value by value. Simulated friends are not in it.'), `$access = Invoke-RestMethod ($api -replace 'contacts$', 'access') -Headers $auth
$access.from_friends |
  ForEach-Object { $_.friend_name + ': ' + $_.values.'vehicle.state.health' }`]
  ], [
    ['friend', word('true for your friends. They can be in your squad, too.')],
    ['friend_name', word('The name that you gave them. Nobody can fake it, so use it to know them again.')],
    ['callsign', word('What they call themselves. It can change.')],
    ['allow, not_set', word('In access: it is shared, or it is not.')]
  ], [word('Money and the like, which a friend gives only to you, is not in the API.')]],
  ['control', word('App control'), word('For a Stream Deck or your own buttons. Start the uplink once with the mouse. From then on, apps can stop it and start it again.'), [
    [word('Stopping works at once. Run 1 and 2 under Start before this one.'), `$control = (Get-Content "$folder\\control.json" | ConvertFrom-Json).url
function Send($what, $body = @{}) {
  $post = @{ Method = 'Post'; Headers = $auth
             ContentType = 'application/json'; Body = $body | ConvertTo-Json }
  Invoke-RestMethod "$control/$what" @post
}
(Invoke-RestMethod $control -Headers $auth).nets.stations.state
Send cut @{ net = 'stations' }   # without a net: everything`],
    [word('Starting needs a hold, as in the window, for each net:'), `function Hold($net, $do) {
  $hold = Send hold @{ net = $net; do = $do }
  Start-Sleep -Milliseconds ($hold.ready_ms + 100)
  Send "hold/$($hold.hold)/finish"
}
Hold stations transmit`],
    [word('Your status, and your own squad in a wing:'), `Send status @{ call = 'lfg'; activity = 'mining' }
Send status                      # none
Send squad @{ squad = 'bravo' }`]
  ], [
    ['net', word('tacnet is your squad, iff your friends, stations the strangers.')],
    ['cut', word('You stay connected, but nothing is sent. Hold transmit brings it back.')],
    ['hold', word('connect, transmit or disconnect. After a disconnect, connect comes first.')],
    ['state', word('off, connecting, connected, on_air, paused, waiting or link_lost.')],
    ['not_granted', word('Nobody has started the uplink with the mouse yet.')],
    ['suspended', word('It was stopped in the window, so it has to be started there again.')]
  ], [word('Apps can never change what you share, or press anything in the game through this.')]]
];
const jump = (label, act) => button(label, () => { Sound.play('relay', .4); act(); });
const example = ([text, code]) => { const b = button(tr('Copy'), () => copy(b, code), { className: 'key short' }); return make('div', { className: 'example' }, make('p', { textContent: text && tr(text) }), b, make('pre', { textContent: code })); };
let guidePage, guideKey, guideDemo, guideControl, guideFile, chapters, chips, reading = 'start';
function chapter(key) { reading = key; for (const e of chapters) e.hidden = e.dataset.of !== key; for (const b of chips) b.ariaPressed = b.dataset.of === key; $('pages').scrollTop = 0; }
function drawGuide() {
  const { key, api } = set; write(guideKey.says, key.known ? tr('You have one. It is shown only once, so make a new one if you have lost it.') : tr('Your app needs it. Make one on Home, under API.')); if (api?.problem || api?.off) bad(guideKey.says, tr('The API is closed, see API.'), true); else guideKey.says.className = '';
  write(guideControl.says, control?.on ? tr('On.') : tr('Off. Apps need it for what is on this page.'));
}
// Once at the start, and again in another language, with the same chapter open.
function layGuide() {
  guideKey = setting(tr('API key'), '', jump(tr('Home'), () => screen('home'))); guideDemo = setting(tr('Nobody online?'), tr('Demo mode has made-up friends, squad and strangers.'), jump(tr('Open'), () => page('dev'))); guideControl = setting(tr('Remote start and stop'), '', jump(tr('Open'), () => page('programs')));
  const pathKey = button(tr('Copy path'), () => copy(pathKey, set.api.file)); guideFile = setting(tr('File with the address'), tr('Your app finds the API through api.json, even on another port. It is only there while Verseband is open.'), pathKey);
  chapters = GUIDE.map(([key, , intro, code, fields, notes]) => {
    const e = make('div', { className: 'chapter' }, make('p', { className: 'intro', textContent: tr(intro) }), ...(key === 'start' ? [guideKey] : key === 'control' ? [guideControl] : []), ...code.map(example),
      make('dl', {}, ...fields.flatMap(([field, says]) => [make('dt', { textContent: field }), make('dd', { textContent: tr(says) })])), make('ul', {}, ...notes.map((note) => make('li', { textContent: tr(note) }))), ...(key === 'start' ? [guideFile, guideDemo] : []));
    e.dataset.of = key; return e;
  });
  chips = GUIDE.map(([key, label]) => { const b = jump(tr(label), () => chapter(key)); b.dataset.of = key; return b; });
  guidePage?.remove(); guidePage = make('section', { className: 'page guide' }, heading(tr('API guide')), make('div', { className: 'chips' }, ...chips), ...chapters, make('p', { className: 'intro', textContent: tr('Everything else is in MANUAL.md, in the folder of Verseband.') })); guidePage.dataset.page = 'guide';
  guidePage.classList.toggle('on', document.querySelector('#settings nav [data-page=guide]').ariaPressed === 'true'); $('pages').append(guidePage); chapter(reading);
}
layGuide(); AFRESH.push(() => { layGuide(); drawGuide(); });
