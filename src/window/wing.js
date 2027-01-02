'use strict';
// A wing is everybody who came in with one squad code, split up into squads. The names and the icons come from fixed
// lists, the same as in src/model.rs and src/wing.rs. Nothing of this hides anything: it only decides what is in front.
const TEAMS = ['alpha', 'bravo', 'charlie', 'delta', 'echo', 'foxtrot', 'golf', 'hotel', 'india', 'juliett'], teamName = (key) => key ? start(key) : tr('No squad');
const KINDS = {
  mixed: { mixed: word('Mixed'), light_fighters: word('Light fighters'), heavy_fighters: word('Heavy fighters'), bombers: word('Bombers'), gunships: word('Gunships'), capital: word('Capital ships') },
  on_foot: { on_foot: word('On foot'), vehicles: word('Vehicles'), boarding: word('Boarding'), snipers: word('Snipers'), dropships: word('Dropships'), turrets: word('Turrets') },
  industry: { industry: word('Industry'), mining: word('Mining'), salvage: word('Salvage'), cargo: word('Cargo'), trading: word('Trading'), exploring: word('Exploring') },
  support: { support: word('Support'), medical: word('Medical'), repair: word('Repair, refuel'), scouts: word('Scouts'), escort: word('Escort'), command: word('Command') }
};
const KIND = Object.assign({}, ...Object.values(KINDS));
Object.assign(ICONS, {
  mixed: 'M8 1.5L10.5 6H5.5ZM4 9L6.5 13.5H1.5ZM12 13.7a2.2 2.2 0 1 0 0-4.4a2.2 2.2 0 0 0 0 4.4', light_fighters: 'M8 .8L9.3 5.5L13.5 12L10.5 11.5L9.5 14.8L8 12.5L6.5 14.8L5.5 11.5L2.5 12L6.7 5.5Z', heavy_fighters: 'M8 .8L9.8 5L15 7.5V9.5H10.5L11.5 14.5H9.3L8 11.5L6.7 14.5H4.5L5.5 9.5H1V7.5L6.2 5Z',
  bombers: 'M8 1.8L15.2 8.5L12.6 10.5L10.3 8.8L8 11L5.7 8.8L3.4 10.5L.8 8.5ZM8 12.5V15.3', gunships: 'M8 .8L9.5 4V11L11 14.5H5L6.5 11V4ZM6.5 7H3M9.5 7H13M3 4V11M13 4V11', capital: 'M8 .8L10.5 6.5V9L13.5 11.5V14.5H2.5V11.5L5.5 9V6.5ZM6 11.5H10M8 5.5V8.5',
  on_foot: 'M8.5 4.2a1.5 1.5 0 1 0 0-3a1.5 1.5 0 0 0 0 3M8 5.5L7 9.5L9.5 11.5V15M7 9.5L4.5 15M8 6L4.8 8M8 6L11.5 8.5', vehicles: 'M3 13.5L1.2 11L3 8.5H13L14.8 11L13 13.5ZM5.5 8.5L6.5 5H11V8.5M6.3 6.2H1',
  boarding: 'M9 2H14V14H9M1.5 8H10M7 5L10 8L7 11', snipers: 'M8 13a5 5 0 1 0 0-10a5 5 0 0 0 0 10M8 .8V6M8 10V15.2M.8 8H6M10 8H15.2', dropships: 'M5 1.5H11L12.5 4.5L11 7H5L3.5 4.5ZM3.5 4.5H1M12.5 4.5H15M8 9V14.5M5.5 12L8 14.5L10.5 12', turrets: 'M2 14H14M4 14V10H12V14M7 10L3.5 3M10.5 10L7 3',
  cargo: ICONS.hauling, repair: 'M10.5 2a3.5 3.5 0 0 0-3.3 4.7L2 12L4 14L9.3 8.8A3.5 3.5 0 0 0 14 5.5L11.8 6.3L9.8 4.2Z', scouts: 'M1.5 8C4 4 12 4 14.5 8C12 12 4 12 1.5 8ZM8 10a2 2 0 1 0 0-4a2 2 0 0 0 0 4', command: 'M8 1.5L9.9 5.8L14.5 6.2L11 9.3L12 13.9L8 11.5L4 13.9L5 9.3L1.5 6.2L6.1 5.8Z'
});

// ---- who is where

const signs = () => s.nets.tacnet?.icons ?? {}, sign = (key) => KIND[signs()[key]] ? signs()[key] : 'squad', kindOf = (key) => sign(key) === 'squad' ? '' : tr(KIND[sign(key)]);
// A word inside a sentence is small in English. In German it stays as it is.
const low = (text) => lang === 'de' ? text : text.toLowerCase();
const inTeam = (m) => m.group && TEAMS.includes(m.squad) ? m.squad : null, myTeam = () => TEAMS.includes(s.team) ? s.team : null;
// It is a wing as soon as somebody is in a squad. Before that nothing of it shows.
const wing = () => (runs(cols.tacnet) || s.demo) && (!!myTeam() || s.contacts.some(inTeam)), crew = () => wing() ? tr('Wing') : tr('Squad');
// Of those in other squads, the player needs less: who, where, and whether they are down. The condition of their ship is a click away.
const brief = (m) => m.group && wing() && inTeam(m) !== myTeam();
// The player's own squad comes first, and those without one last.
function teams(all) {
  const mine = myTeam(), keys = [mine, ...[...TEAMS, null].filter((key) => key !== mine && all.some((m) => inTeam(m) === key))];
  return keys.map((key) => ({ key, mine: key === mine, all: all.filter((m) => inTeam(m) === key) }));
}
const opened = (g) => s.unfold.get(g.key) ?? g.mine, count = (g) => g.all.filter((m) => !m.lost).length; // like the heading: the others, without the player
// What at least half of them have set as their status.
function task(g) {
  const says = g.all.filter((m) => !m.lost).map((m) => plain(m.intent)?.activity).filter(Boolean), all = g.all.filter((m) => !m.lost).length, [what, n] = Object.entries(Object.groupBy(says, (one) => one)).map(([name, list]) => [name, list.length]).sort((a, b) => b[1] - a[1])[0] ?? [];
  return what && n * 2 >= all ? tr(DOES[what]) : '';
}
// The squads as rows of the list. Of one that is closed, only those who are down show.
const teamRows = (all) => teams(all).flatMap((g) => [{ id: '#' + (g.key ?? ''), team: g }, ...(opened(g) ? g.all : g.all.filter(trouble))]);
function drawTeam(r, g) {
  const open = opened(g), down = g.all.filter(trouble).length, says = down ? many(down, '{0} needs help', '{0} need help') : task(g) || kindOf(g.key), key = JSON.stringify([lang, g.key, g.mine, open, down, says, count(g), sign(g.key)]); if (r.key === key) return; r.key = key;
  const b = r.b ??= make('button', { type: 'button', className: 'team' }); if (b.parentNode !== r) r.replaceChildren(b); r.className = 'squad' + (g.mine ? ' mine' : '');
  b.ariaExpanded = open; b.onclick = () => { s.unfold.set(g.key, !open); Sound.play('relay', .4); render(); };
  b.replaceChildren(g.key ? icon(sign(g.key)) : icon('none'), make('b', { textContent: teamName(g.key) }), make('span', { className: down ? 'bad' : '', textContent: says || (g.mine ? tr('yours') : '') }), make('i', { textContent: count(g) })); b.title = says ? tr`${teamName(g.key)}: ${count(g)} here, ${low(says)}` : tr`${teamName(g.key)}: ${count(g)} here`;
}

// ---- the menu with all squads: to go into one, to put somebody into one, and to give one an icon

const box = { from: null, who: null, sign: null, group: 'mixed', rows: null };
const mayMove = () => !!s.nets.tacnet?.assigns && live(cols.tacnet) && !s.demo, fixed = () => Math.ceil(Math.max(0, s.fixed - performance.now()) / 1000), maySign = (key) => live(cols.tacnet) && !s.demo && (!!s.nets.tacnet?.lead || key === myTeam());
function openWing(from, who = null) {
  closeWing(); Sound.play('relay', .5); Object.assign(box, { from, who: who && { id: who.id, name: who.name }, sign: null }); $('wing').hidden = false; from.ariaExpanded = true; drawWing(); placeWing();
  $('wing-rows').querySelector('.go[aria-pressed=true]')?.focus({ preventScroll: true });
}
function closeWing() { if ($('wing').hidden) return; const inside = $('wing').contains(document.activeElement); $('wing').hidden = true; if (box.from) { box.from.ariaExpanded = false; if (inside && box.from.isConnected) box.from.focus({ preventScroll: true }); } box.from = null; }
function placeWing() {
  if (!box.from) return; const e = $('wing'), at = box.from.getBoundingClientRect(), inside = (x, size, all) => Math.max(10, Math.min(x, all - size - 12)), home = s.screen === 'home', head = home ? $('home').querySelector('.head').getBoundingClientRect().top : 0;
  e.style.left = inside(at.left + at.width / 2 - e.offsetWidth / 2, e.offsetWidth, innerWidth) + 'px'; e.style.top = inside(home ? Math.max(head, at.top - e.offsetHeight - 8) : at.bottom + 6, e.offsetHeight, innerHeight) + 'px';
}
function goInto(key) {
  Sound.play('relay', .6); const { who } = box; if (who) { assign([who.id], key); return closeWing(); }
  joinTeam(key); render();
}
function joinTeam(key) { if (fixed()) return; s.team = key; s.unfold.clear(); tell('join', { squad: key }); }
// Puts others into a squad. Their own programs do it. One with 0.9.0 does not know how, and says nothing about it.
function assign(ids, key) {
  // Who is somewhere else by then than before has moved, even if they went on from there themselves.
  const was = new Map(s.contacts.filter((m) => ids.includes(m.id)).map((m) => [m.id, inTeam(m)])); tell('move', { ids, squad: key }); const one = here, turn = s.turn = (s.turn ?? 0) + 1;
  setTimeout(() => within(one, () => {
    const stay = s.contacts.filter((m) => was.has(m.id) && !m.lost && inTeam(m) !== key && inTeam(m) === was.get(m.id)); if (!stay.length || s.turn !== turn) return;
    say(tr`${listed(stay.slice(0, 2).map((m) => m.name).concat(stay.length > 2 ? tr`${stay.length - 2} more` : []))} did not move. They may have an older version.`, true);
  }), 6000);
}
function drawWing() {
  if ($('wing').hidden) return; const tac = cols.tacnet, who = box.who && s.contacts.find((m) => m.id === box.who.id && !m.lost);
  if (!(live(tac) || s.demo) || !['home', 'operation'].includes(s.screen) || s.sheets.length || !box.from?.isConnected || box.who && !(who && mayMove())) return closeWing();
  box.rows ??= [null, ...TEAMS].map((key) => {
    const mark = make('button', { type: 'button', className: 'key icon-key' }), go = make('button', { type: 'button', className: 'key go' }, make('b', { textContent: teamName(key) }), make('span'), make('i')), row = make('div', {}, mark, go);
    mark.onclick = () => { Sound.play('relay', .45); box.sign = box.sign === key ? null : key; box.group = Object.keys(KINDS).find((group) => signs()[key] in KINDS[group]) ?? 'mixed'; drawWing(); placeWing(); }; go.onclick = () => goInto(key); row.dataset.squad = key ?? 'none'; $('wing-rows').append(row); return { key, row, mark, go };
  });
  const all = inColumn('tacnet'), now = who ? inTeam(who) : myTeam(); write($('wing-title'), who ? tr`Move ${who.name} to` : tr('Your squad in the wing'));
  for (const { key, mark: m, go } of box.rows) {
    const g = { key, mine: key === myTeam(), all: all.filter((one) => inTeam(one) === key) }, n = count(g); mark(m, key ? sign(key) : 'none'); m.disabled = !key || !!who || !maySign(key); m.ariaPressed = box.sign === key && !!key; m.ariaLabel = key ? tr`Icon of ${teamName(key)}: ${kindOf(key) || tr('none')}` : ''; m.title = !key ? '' : m.disabled ? kindOf(key) : tr`Choose an icon for ${teamName(key)}`;
    go.ariaPressed = key === now; go.disabled = s.demo || !who && !!fixed(); write(go.children[1], task(g) || kindOf(key)); write(go.children[2], n || '');
  }
  if (box.sign && !maySign(box.sign)) box.sign = null;
  write($('wing-note'), who ? '' : s.demo ? tr('Made-up players. Nobody can be moved.') : !who && fixed() ? tr('You were just assigned. You can change it in a moment.') : s.nets.tacnet?.lead ? tr('You lead, so you can set every icon.') : tr('Everybody picks their own. The leader and officers can assign others.')); $('wing-more').hidden = !!who || !mayMove() || s.screen !== 'home';
  $('wing-wheel').toggleAttribute('hidden', !box.sign); if (!box.sign) return;
  rings($('wing-wheel'), KINDS, KIND[signs()[box.sign]] ? signs()[box.sign] : null, box.group, tr('No icon'), (what) => {
    const { icons = {} } = s.nets.tacnet ?? {}; if (what) box.group = Object.keys(KINDS).find((group) => what in KINDS[group]); if (what) icons[box.sign] = what; else delete icons[box.sign];
    tell('sign', { squad: box.sign, icon: what }); render();
  });
}
$('wing-wheel').onkeydown = ringKeys;
$('team').onclick = () => $('wing').hidden || box.from !== $('team') ? openWing($('team')) : closeWing();
document.addEventListener('pointerdown', (e) => { if (!$('wing').contains(e.target) && !box.from?.contains(e.target)) closeWing(); }, true);
document.addEventListener('keydown', (e) => { if (e.key === 'Escape' && !$('wing').hidden) { e.preventDefault(); e.stopImmediatePropagation(); closeWing(); } }, true);
addEventListener('resize', closeWing);
// The program says it for the player: after an invite into a squad, in a new wing, or if who leads moves them.
hear.team = (m) => { if (s.team === m.squad) return; const by = m.by === 'The leader' ? said(m.by) : m.by; s.team = m.squad; s.unfold.clear(); if (m.by) { s.fixed = performance.now() + 3000; const one = here; setTimeout(() => within(one, render), 3050); Sound.play('here', .8); say(m.squad ? tr`${by} assigned you to ${teamName(m.squad)}.` : tr`${by} took you out of your squad. You are still in the wing.`); } };

// ---- who leads, or is an officer, selects some people and clicks a squad. This is the part that does it, the page is in operation.js

const crowd = { ask: null, picked: new Set(), site: null };
const tick = (ids, yes) => { for (const id of ids) yes ? crowd.picked.add(id) : crowd.picked.delete(id); Sound.play('relay', .3); render(); };
function sendTo(key) {
  Sound.play('relay', .6); const ids = [...crowd.picked]; if (ids.includes('me')) joinTeam(key); const others = ids.filter((id) => id !== 'me'); if (others.length) assign(others, key); crowd.picked.clear(); render();
}
// Asks once, about this one person. Another choice, or three seconds, and the question is gone.
const heir = () => { const [id, more] = crowd.picked; return id && id !== 'me' && !more ? id : null; };
function makeLead() {
  const id = heir(), { ask } = crowd; if (!id) return; Sound.play('relay', .5); const now = performance.now();
  if (ask?.id !== id) { crowd.ask = { id, at: now }; setTimeout(() => { crowd.ask = null; render(); }, 3000); return render(); }
  if (now - ask.at < 400) return; crowd.ask = null; crowd.picked.clear(); tell('lead', { id }); render();
}

// ---- an invite right into a squad

$('invite-into').replaceChildren(make('option', { value: '', textContent: teamName(null) }), ...TEAMS.map((key) => make('option', { value: key, textContent: teamName(key) })));
// The names of the squads stay, but "No squad" does not.
AFRESH.push(() => { box.rows = null; $('wing-rows').replaceChildren(); write($('invite-into').firstChild, teamName(null)); });
const inviteText = () => wing() && s.door?.into?.[$('invite-into').value] || s.door?.invite || '';
