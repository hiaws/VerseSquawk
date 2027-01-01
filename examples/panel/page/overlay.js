'use strict';
// The overlay over the game: only who matters now, and what is wrong with them. It lets every click through, so it has
// no buttons. The panel has its settings and sends them here.
const set = { show: 'friends', detail: 'none', ground: 45, zoom: 100, moving: false, right: true, colours: null };
let last = null, known = null;

const SHOWS = { help: (who) => (who.group || who.friend) && trouble(who), squad: (who) => who.group, friends: (who) => who.group || who.friend, all: () => true };
const MOST = 12;

function how(who) {
  if (isDown(who)) return make('span', 'how', make('b', 'aid', 'AID'), flatline());
  if (isDead(who)) return make('span', 'how');
  const { hp, craft } = who.condition ?? {}, value = craft?.hull ?? hp, e = make('span', 'how');
  if (value == null || who.lost) return e;
  const bar = (look, full) => { const i = make('i', `${look} ${tone(full)}`); i.style.setProperty('--full', full + '%'); return i; }, shields = craft?.hull != null ? shield(craft) : null;
  e.append(value < 100 ? make('span', tone(value), String(value)) : '', make('span', 'bars', shields == null ? null : bar('shields', shields), bar('', value)));
  return e;
}
/// Their ship from above, or a person.
const icon = (who) => isDead(who) ? sign('skull', 'icon') : who.ship ? draw('svg', { viewBox: '0 0 1024 1024', class: 'icon' }, ...silhouette(who.ship, who.condition?.craft?.hull ?? 100)) : sign('person', 'icon');
function line(who) {
  // Of somebody who is down, the blinking sign says it already.
  const urgent = !isDown(who) && trouble(who), where = who.place && place(who.place).split(',')[0];
  if (who.lost && !urgent) return `Last seen ${ago(who.age_s)}`;
  const slow = !who.lost && who.late_s > 0 && `Delayed by ${ago(who.late_s)}`;
  if (isDown(who) || urgent || slow) return [urgent, where, slow].filter(Boolean).join(', ');
  return (set.detail === 'ship' ? who.ship : set.detail === 'place' ? where : '') || '';
}

const rows = new Map(); // the same person keeps the same row, so that nothing starts over every second
function show(all) {
  last = all;
  watch(all?.contacts ?? []);
  const on = !!all?.me, those = on ? all.contacts.filter(SHOWS[set.show] ?? SHOWS.friends) : [];
  // Who needs help comes first. The others stay in the order of the API, which is by name.
  those.sort((a, b) => urgency(b) - urgency(a));
  const shown = those.slice(0, MOST), ids = new Set(shown.map((who) => who.id));
  for (const id of rows.keys()) if (!ids.has(id)) { rows.get(id).remove(); rows.delete(id); }
  shown.forEach((who, i) => {
    let row = rows.get(who.id);
    if (!row) { row = make('li', known && !known.has(who.id) ? 'row new' : 'row'); rows.set(who.id, row); }
    row.classList.toggle('hot', !!trouble(who)); row.classList.toggle('lost', who.lost); row.classList.toggle('fell', fell(who));
    // What has not changed stays, or the flat line would start over every second.
    const now = JSON.stringify([who.name, who.ship, who.status, who.condition, who.lost, line(who)]);
    if (row.now !== now) { row.now = now; row.replaceChildren(icon(who), make('b', '', who.name), how(who), make('small', '', line(who))); }
    if ($('rows').children[i] !== row) $('rows').insertBefore(row, $('rows').children[i] ?? null);
  });
  // Who was there before is not new, also if they were not shown.
  known = on ? new Set(all.contacts.map((who) => who.id)) : null;
  $('says').hidden = on; $('says').textContent = 'Not connected';
  $('more').hidden = those.length <= MOST; $('more').textContent = `${those.length - MOST} more`;
  measure();
}

function look() {
  const root = document.documentElement;
  if (set.colours) paint(set.colours);
  root.style.setProperty('--ground', set.ground + '%');
  root.classList.toggle('right', set.right); root.classList.toggle('moving', set.moving); root.classList.toggle('still', !!set.still);
  $('box').style.zoom = set.zoom / 100;
  $('hold').hidden = !set.moving;
  show(last);
}
const hear = { people: show, closed: () => show(null), key: () => show(null), settings: (now) => { Object.assign(set, now); look(); } };
const receive = (message) => hear[message.is]?.(message);

// The window is as large as the box. With nobody to show it is gone. A hidden page draws nothing, so an observer alone
// would never hear of the next one: `show` measures, too.
let size = '';
function measure() {
  const { width, height } = $('box').getBoundingClientRect(), now = { width: Math.ceil(width), height: Math.ceil(height) };
  if (size !== (size = JSON.stringify(now))) tell('size', now);
}
new ResizeObserver(measure).observe($('box'));
onpointerdown = () => { if (set.moving) tell('drag'); };
oncontextmenu = (e) => e.preventDefault();

if (window.ipc) tell('hello');
else { set.colours = themeOfShip(SAMPLE.me.ship); last = SAMPLE; look(); }
