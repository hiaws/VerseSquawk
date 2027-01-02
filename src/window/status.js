'use strict';
// The icons, and the status that the player sets by hand: how they want to play, and what. Both come from fixed lists,
// the same as in src/model.rs, so nobody can send a text with it.
const ICONS = {
  home: 'M2 8L8 2.5L14 8M4 7V13.5H12V7', gear: 'M2 4.5H8.5M12.5 4.5H14M2 11.5H3.5M7.5 11.5H14M8.5 4.5a2 2 0 1 0 4 0a2 2 0 1 0-4 0M3.5 11.5a2 2 0 1 0 4 0a2 2 0 1 0-4 0',
  panel: 'M1.5 4.6V1.5H4.6M11.4 1.5H14.5V4.6M14.5 11.4V14.5H11.4M4.6 14.5H1.5V11.4M2.8 8Q8 2.8 13.2 8Q8 13.2 2.8 8ZM6.7 8a1.3 1.3 0 1 0 2.6 0a1.3 1.3 0 1 0-2.6 0', dock: 'M2 3H14V13H2ZM2 10H14', undock: 'M2 3H14V13H2ZM8 10.5V6M5.8 8.2L8 6L10.2 8.2', full: 'M2.5 6V2.5H6M10 2.5H13.5V6M13.5 10V13.5H10M6 13.5H2.5V10', part: 'M6 2.5V6H2.5M10 2.5V6H13.5M10 13.5V10H13.5M6 13.5V10H2.5',
  live: 'M7.3 8a.7.7 0 1 0 1.4 0a.7.7 0 1 0-1.4 0M5.2 10.8a4 4 0 0 1 0-5.6M10.8 5.2a4 4 0 0 1 0 5.6M3 13a7 7 0 0 1 0-10M13 3a7 7 0 0 1 0 10', wait: 'M4 2H12M4 14H12M5 2V4.5L8 8L11 4.5V2M5 14V11.5L8 8L11 11.5V14',
  down: 'M2 2L14 14M5.2 10.8a4 4 0 0 1-.6-4.9M10.8 5.2a4 4 0 0 1 .6 4.9M3 13a7 7 0 0 1-.9-8.9M13 3a7 7 0 0 1 .9 8.9', off: 'M8 2V8M4.7 4.2a5 5 0 1 0 6.6 0', help: 'M8 2L14.8 14H1.2ZM8 6.5V10M8 12V12.1',
  invite: 'M8 1.5L11 6.5H5ZM4 8.5L7 13.5H1ZM12 8.3V14.1M9.1 11.2H14.9', into: 'M2 8H13.5M9 3.5L13.5 8L9 12.5', asks: 'M6 8a2.5 2.5 0 1 0 0-5a2.5 2.5 0 0 0 0 5M1.5 14c0-3 2-4.5 4.5-4.5s4.5 1.5 4.5 4.5M13 5V10M10.5 7.5H15.5', check: 'M3 8.5L6.5 12L13 4.5', cross: 'M4 4L12 12M12 4L4 12', none: 'M4 8H12',
  friends: 'M8 13.8C4 11 1.8 8.7 1.8 5.9C1.8 4 3.2 2.7 4.9 2.7C6.2 2.7 7.3 3.4 8 4.6C8.7 3.4 9.8 2.7 11.1 2.7C12.8 2.7 14.2 4 14.2 5.9C14.2 8.7 12 11 8 13.8Z', squad: 'M8 1.5L11 6.5H5ZM4 8.5L7 13.5H1ZM12 8.5L15 13.5H9Z', strangers: 'M8 14a6 6 0 1 0 0-12a6 6 0 0 0 0 12M2 8H14M8 2C5.5 4 5.5 12 8 14C10.5 12 10.5 4 8 2',
  solo: 'M8 7.5a2.5 2.5 0 1 0 0-5a2.5 2.5 0 0 0 0 5M3.5 14c0-3.2 2-4.8 4.5-4.8s4.5 1.6 4.5 4.8', lfg: 'M7 11.5a4.5 4.5 0 1 0 0-9a4.5 4.5 0 0 0 0 9M10.3 10.3L14 14',
  lfm: 'M5 7a2 2 0 1 0 0-4a2 2 0 0 0 0 4M11 7a2 2 0 1 0 0-4a2 2 0 0 0 0 4M1.5 12.5c0-2.4 1.5-3.7 3.5-3.7s3.5 1.3 3.5 3.7M12.5 9.5V14.5M10 12H15', can_help: 'M8 1.8L13.5 4V8c0 3.2-2.2 5.2-5.5 6.2C4.7 13.2 2.5 11.2 2.5 8V4ZM5.5 8L7.3 9.8L10.7 6.2',
  needs_help: 'M8 14a6 6 0 1 0 0-12a6 6 0 0 0 0 12M8 10.5a2.5 2.5 0 1 0 0-5a2.5 2.5 0 0 0 0 5M3.8 3.8L6.2 6.2M12.2 3.8L9.8 6.2M3.8 12.2L6.2 9.8M12.2 12.2L9.8 9.8', busy: 'M8 14a6 6 0 1 0 0-12a6 6 0 0 0 0 12M5 8H11',
  missions: 'M8 13a5 5 0 1 0 0-10a5 5 0 0 0 0 10M8 1V5M8 11V15M1 8H5M11 8H15', bounties: 'M3 2H13V14H3ZM8 8.2a1.7 1.7 0 1 0 0-3.4a1.7 1.7 0 0 0 0 3.4M5 11.5H11', mercenary: 'M3 3L13 13M13 3L3 13M10.5 13.5L13.5 10.5M5.5 13.5L2.5 10.5',
  heavy_mission: 'M3 6L8 2.5L13 6M3 10L8 6.5L13 10M3 14L8 10.5L13 14', contested_zone: 'M4 14.5V2H12.5L10 5L12.5 8H4', pvp: 'M1.5 8H6.5M4.5 5.5L7 8L4.5 10.5M14.5 8H9.5M11.5 5.5L9 8L11.5 10.5',
  industry: 'M2 14V7L6 9.5V7L10 9.5V3H14V14Z', mining: 'M3 14L10 7M4.5 3.5C8 2.5 12.5 5 13.5 11.5', salvage: 'M2.5 8a5.5 5.5 0 0 1 9.5-3.8M12 1.5V4.5H9M13.5 8a5.5 5.5 0 0 1-9.5 3.8M4 14.5V11.5H7', hauling: 'M8 1.8L14 5V11L8 14.2L2 11V5ZM2 5L8 8.2L14 5M8 8.2V14.2',
  trading: 'M2 5.5H13M10.5 3L13 5.5L10.5 8M14 10.5H3M5.5 8L3 10.5L5.5 13', crafting: 'M2 14L8.5 7.5M7 3.5L12.5 9L14.5 7L9 1.5Z', support: 'M6 2H10V6H14V10H10V14H6V10H2V6H6Z', medical: 'M1.5 8.5H4.5L6.5 4L9.5 12.5L11 8.5H14.5',
  escort: 'M8 1.8L13.5 4V8c0 3.2-2.2 5.2-5.5 6.2C4.7 13.2 2.5 11.2 2.5 8V4Z', transport: 'M8 1.5L11 8V12L14 14H2L5 12V8Z', refuel: 'M8 1.8C10.5 5 12.5 7.3 12.5 9.7a4.5 4.5 0 0 1-9 0C3.5 7.3 5.5 5 8 1.8Z',
  crew: 'M8 6.5a2 2 0 1 0 0-4a2 2 0 0 0 0 4M4.5 14c0-3 1.3-5 3.5-5s3.5 2 3.5 5M3 8.5a1.6 1.6 0 1 1 .3-3.2M13 8.5a1.6 1.6 0 1 0-.3-3.2M1 13c0-1.6.7-2.8 2-3M15 13c0-1.6-.7-2.8-2-3', free_time: 'M8 1.8L9.9 6L14.3 6.4L11 9.4L12 13.8L8 11.5L4 13.8L5 9.4L1.7 6.4L6.1 6Z',
  exploring: 'M8 14a6 6 0 1 0 0-12a6 6 0 0 0 0 12M10.5 5.5L9 9L5.5 10.5L7 7Z', racing: 'M3.5 14.5V2H13V9H3.5M8.2 2V9M3.5 5.5H13', event: 'M2.5 3.5H13.5V13.5H2.5ZM2.5 6.5H13.5M5.5 2V4.5M10.5 2V4.5',
  learning: 'M8 4C6.5 2.8 4.5 2.5 2 2.8V12.5C4.5 12.2 6.5 12.5 8 13.7C9.5 12.5 11.5 12.2 14 12.5V2.8C11.5 2.5 9.5 2.8 8 4ZM8 4V13.7', roleplay: 'M2.5 3C6 4.2 10 4.2 13.5 3V7.5C13.5 11 11 13.5 8 14C5 13.5 2.5 11 2.5 7.5ZM5.2 7.2H6.8M9.2 7.2H10.8M6 10.5C7.2 11.4 8.8 11.4 10 10.5'
};
const shape = (tag, set, ...inside) => { const e = document.createElementNS('http://www.w3.org/2000/svg', tag); for (const [name, value] of Object.entries(set)) e.setAttribute(name, value); e.append(...inside); return e; };
const icon = (name) => { const e = shape('svg', { viewBox: '0 0 16 16', class: 'icon', 'aria-hidden': 'true' }, shape('path', { d: ICONS[name] ?? ICONS.none })); e.dataset.icon = name; return e; };
// Only draws anew if it is another one.
const mark = (e, name) => { if (e.firstElementChild?.dataset.icon !== name) e.replaceChildren(icon(name)); };
for (const e of document.querySelectorAll('[data-draw]')) e.prepend(icon(e.dataset.draw));

// The keys are what is sent. The words are English, and are shown with tr().
const CALLS = { solo: word('Solo'), lfg: word('Looking for group'), lfm: word('Looking for more'), can_help: word('Can help'), needs_help: word('Needs help'), busy: word('Busy') };
const HINTS = { solo: word('You want to play alone'), lfg: word('You want to join others'), lfm: word('You have a group with room for more'), can_help: word('You offer it'), needs_help: word('You ask for it'), busy: word('Please do not ask now') };
const GROUPS = {
  missions: { missions: word('Missions'), bounties: word('Bounties'), mercenary: word('Mercenary'), heavy_mission: word('Heavy mission'), contested_zone: word('Contested zone'), pvp: word('PvP') },
  industry: { industry: word('Industry'), mining: word('Mining'), salvage: word('Salvage'), hauling: word('Hauling'), trading: word('Trading'), crafting: word('Crafting') },
  support: { support: word('Support'), medical: word('Medical'), escort: word('Escort'), transport: word('Transport'), refuel: word('Refuel, repair'), crew: word('Ship crew') },
  free_time: { free_time: word('Free time'), exploring: word('Exploring'), racing: word('Racing'), event: word('Event'), learning: word('Learning'), roleplay: word('Roleplay') }
};
const DOES = Object.assign({}, ...Object.values(GROUPS)), groupOf = (what) => Object.keys(GROUPS).find((group) => what in GROUPS[group]);
// A word that only a newer version knows says nothing here.
const plain = (intent) => { const call = CALLS[intent?.call] && intent.call, activity = DOES[intent?.activity] && intent.activity; return call || activity ? { call: call || null, activity: activity || null } : null; };
const intentText = (intent) => [CALLS[intent?.call], DOES[intent?.activity]].filter(Boolean).map((text) => tr(text)).join(': '), intentIcon = (intent) => intent?.activity ?? intent?.call ?? 'none';

// ---- the wheel: the four groups inside, and around them what is in the chosen one

const pick = { call: null, activity: null, group: 'missions' };
const point = (r, a) => `${(r * Math.sin(a)).toFixed(2)} ${(-r * Math.cos(a)).toFixed(2)}`;
function wedge(from, to, near, far, name, label, yes, act, ring) {
  const gap = 1.6, a = [from + gap / near, to - gap / near], b = [from + gap / far, to - gap / far], big = to - from > Math.PI ? 1 : 0, mid = (from + to) / 2, [x, y] = point((near + far) / 2, mid).split(' ').map(Number);
  const mini = icon(name); for (const [key, value] of Object.entries({ x: x - 11, y: y - 21, width: 22, height: 22 })) mini.setAttribute(key, value);
  const e = shape('g', { role: 'radio', tabindex: yes ? 0 : -1, 'aria-checked': yes, 'aria-label': label, class: 'wedge', 'data-what': name, 'data-ring': ring }, shape('path', { d: `M${point(far, b[0])}A${far} ${far} 0 ${big} 1 ${point(far, b[1])}L${point(near, a[1])}A${near} ${near} 0 ${big} 0 ${point(near, a[0])}Z` }), mini, shape('text', { x, y: y + 17, 'text-anchor': 'middle' }, ...(ring === 'out' && label.includes(' ') ? label.split(' ').map((one, i) => shape('tspan', { x, dy: i * 15 }, one)) : [label])));
  e.onclick = act; return e;
}
// `groups` has four parts, and the first word of each is the part itself. They are English, `nothing` is not. `choose` gets a word, or null for none.
function rings(svg, groups, now, group, nothing, choose) {
  const focus = svg.contains(document.activeElement) && document.activeElement.dataset.what, turn = Math.PI / 2, step = Math.PI * 2 / 5, names = Object.entries(groups[group]).slice(1), click = (what) => () => { Sound.play('relay', .45); choose(now === what ? null : what); };
  const inner = Object.keys(groups).map((name, i) => { const e = wedge((i - .5) * turn, (i + .5) * turn, 40, 106, name, tr(groups[name][name]), now === name, click(name), 'in'); if (name === group) e.classList.add('open'); return e; });
  const outer = names.map(([name, label], i) => wedge((i - .5) * step, (i + .5) * step, 112, 196, name, tr(label), now === name, click(name), 'out'));
  const none = shape('g', { role: 'radio', tabindex: 0, 'aria-checked': !now, 'aria-label': nothing, class: 'wedge', 'data-what': 'none', 'data-ring': 'mid' }, shape('path', { d: 'M0 -34A34 34 0 1 1 -.01 -34Z' }), shape('text', { x: 0, y: 5, 'text-anchor': 'middle' }, tr('None'))); none.onclick = () => { Sound.play('relay', .45); choose(null); };
  const all = [...inner, ...outer, none]; if (![...inner, ...outer].some((e) => e.getAttribute('tabindex') === '0')) inner[Object.keys(groups).indexOf(group)].setAttribute('tabindex', 0);
  svg.replaceChildren(...all); if (focus) svg.querySelector(`[data-what="${focus}"]`)?.focus({ preventScroll: true });
}
function wheel() {
  rings($('wheel'), GROUPS, pick.activity, pick.group, tr('No status'), (what) => { pick.activity = what; if (what) pick.group = groupOf(what); drawPick(); });
  $('wheel').querySelector('[data-what=none]').onclick = () => { Sound.play('relay', .45); pick.call = pick.activity = null; drawPick(); }; $('wheel').querySelector('[data-what=none]').setAttribute('aria-checked', !plain(pick));
}
function ringKeys(e) {
  const now = document.activeElement; if (!now?.dataset?.what) return; const all = [...e.currentTarget.querySelectorAll('.wedge')], ring = all.filter((one) => one.dataset.ring === now.dataset.ring), at = ring.indexOf(now);
  const to = { ArrowRight: ring[(at + 1) % ring.length], ArrowLeft: ring.at(at - 1), ArrowUp: all.find((one) => one.dataset.ring === 'out'), ArrowDown: all.find((one) => one.dataset.ring === 'in' && one.classList.contains('open')) }[e.key];
  if (to) { e.preventDefault(); to.focus(); } else if (e.key === ' ' || e.key === 'Enter') { e.preventDefault(); now.onclick(); }
}
$('wheel').onkeydown = ringKeys;
const calls = () => $('calls').replaceChildren(...Object.entries(CALLS).map(([name, label]) => { const b = make('button', { type: 'button', className: 'key', title: tr(HINTS[name]) }, icon(name), tr(label)); b.dataset.call = name; b.onclick = () => { Sound.play('relay', .45); pick.call = pick.call === name ? null : name; drawPick(); }; return b; }));
calls(); AFRESH.push(() => { calls(); if (!$('pick').hidden) drawPick(); });
$('goes').replaceChildren(...['iff', 'tacnet', 'stations'].map((net) => { const b = make('button', { type: 'button', className: 'key' }); b.dataset.net = net; b.onclick = () => flip(net, 'intent'); return b; }));
const lockedGoes = () => { for (const b of $('goes').children) { b.disabled = locked(b.dataset.net, 'intent'); b.title = b.disabled ? tr('Required by your squad') : ''; } };
// What is chosen counts. It goes out a moment later, so that nobody sees the steps on the way to it.
function drawPick() {
  for (const b of $('calls').children) b.ariaPressed = b.dataset.call === pick.call; wheel(); drawGoes(); lockedGoes();
  if (JSON.stringify(plain(pick)) === JSON.stringify(s.intent)) return; s.intent = plain(pick); clearTimeout(pick.wait); pick.wait = setTimeout(sayIntent, 700); render();
}
function sayIntent() { if (!pick.wait) return; clearTimeout(pick.wait); pick.wait = 0; tell('status', { intent: s.intent ?? {} }); }
// To whom it goes is the same choice as in the table.
function drawGoes() {
  for (const b of $('goes').children) { const { net } = b.dataset, yes = !!cols[net].want.intent, out = goesOut(net, 'intent'), wait = yes && !out && late(net).includes('intent'); write(b, tr(WHO[net])); b.className = 'key' + (out ? ' out' : wait ? ' wait' : yes ? ' main' : ''); b.ariaPressed = yes; }
  const some = NETS.filter((net) => cols[net].want.intent), waits = NETS.some((net) => late(net).includes('intent'));
  write($('goes-says'), !some.length ? tr('Nobody gets it yet.') : waits ? tr('Yellow gets it after Refresh.') : '');
}
function openPick() {
  Sound.play('relay', .5); clearTimeout(pick.wait); pick.wait = 0; Object.assign(pick, { call: null, activity: null }, s.intent); pick.group = groupOf(pick.activity) ?? 'missions'; $('pick').hidden = false; $('mine').ariaExpanded = true; drawPick(); placePick(); $('calls').children[Math.max(0, Object.keys(CALLS).indexOf(pick.call))].focus({ preventScroll: true });
}
// Beside its key if there is room, always inside the window, and not over the title bar unless the window is small.
function placePick() {
  const menu = $('pick'), key = $('mine').getBoundingClientRect(), w = menu.offsetWidth, h = menu.offsetHeight, inside = (at, size, all) => Math.max(10, Math.min(at, all - size - 14)), head = $('home').querySelector('.head').getBoundingClientRect().top;
  menu.style.left = inside(key.right + 22, w, innerWidth) + 'px'; menu.style.top = inside(Math.max(head, key.top + key.height / 2 - h / 2), h, innerHeight) + 'px';
}
function closePick() { if ($('pick').hidden) return; const inside = $('pick').contains(document.activeElement); $('pick').hidden = true; $('mine').ariaExpanded = false; sayIntent(); if (inside) $('mine').focus({ preventScroll: true }); }
$('mine').onclick = () => $('pick').hidden ? openPick() : closePick();
document.addEventListener('pointerdown', (e) => { if (!$('pick').contains(e.target) && !$('mine').contains(e.target)) closePick(); }, true);
document.addEventListener('keydown', (e) => { if (e.key === 'Escape' && !$('pick').hidden) { e.preventDefault(); e.stopImmediatePropagation(); closePick(); } }, true);
document.addEventListener('focusin', (e) => { if (!$('pick').contains(e.target) && !$('mine').contains(e.target)) closePick(); });
addEventListener('resize', closePick);
