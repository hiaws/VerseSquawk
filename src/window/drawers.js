'use strict';
// The page "What friends may see", value by value. Less counts at once. More waits for the player's hold, and until
// then it is only drawn here. The program checks that, so a mistake on this page cannot give anything away.
const drawers = { name: '', open: 'who', groups: [], items: [], mine: [], theirs: new Map(), wanted: new Map(), people: new Map(), told: false, shown: '' };
const HANDLE = 0, PLACE = 1, SHIP = 2;
const standard = () => { const { ship, place } = modules.iff.choice; return new Set([HANDLE, ...(place ? [PLACE] : []), ...(ship ? [SHIP] : [])]); };
const custom = (name) => !!s.gives.get(name);
const given = (name) => s.gives.get(name) ?? standard();
// What the switches show: with what still waits for the hold.
const wanted = (name) => drawers.wanted.has(name) ? drawers.wanted.get(name) ?? standard() : given(name);
const waits = (name) => { const now = given(name); return [...wanted(name)].filter((at) => !now.has(at)); };
const present = (name) => s.members.some((m) => m.friend && m.friend_name === name && !m.lost);

// `to` is the whole choice, or null for the standard.
function want(name, to) {
  to?.add(HANDLE); const now = given(name), then = to ?? standard(), left = [...now].filter((at) => then.has(at));
  Sound.play('relay', .45);
  if (left.length < then.size) { drawers.wanted.set(name, to); if (left.length < now.size) pass(name, new Set(left)); } // taken away at once
  else { drawers.wanted.delete(name); if (left.length < now.size || !to && custom(name)) pass(name, to); }
  board();
}
function pass(name, set, agreed = false) {
  s.gives.set(name, set); // the program says it again
  tell('give', { name, values: set && [...set], ...(hands.on ? { lets: agreed ? mayThen(name) : may(name) } : {}), agreed });
}
function flip(at) {
  if (at === HANDLE) return;
  const to = new Set(wanted(drawers.name)); if (!to.delete(at)) to.add(at); want(drawers.name, to);
}
function whole(key, on) {
  const to = new Set(wanted(drawers.name)); for (const [at] of drawers.groups.find((g) => g.key === key).values) if (on) to.add(at); else to.delete(at);
  want(drawers.name, to);
}

function build(groups) {
  drawers.groups = groups; drawers.items = [];
  $('gives').replaceChildren(...groups.map((g) => {
    const count = make('span', { className: 'count' }), head = make('button', { type: 'button', className: 'unfold' }, make('i'), make('b', { textContent: g.name }), count), bar = make('i', { className: 'share' });
    const none = make('button', { type: 'button', textContent: 'None', ariaLabel: `${g.name}: none` }), every = make('button', { type: 'button', textContent: 'All', ariaLabel: `${g.name}: all` }), inside = make('div', { className: 'values' });
    head.onclick = () => { drawers.open = drawers.open === g.key ? '' : g.key; Sound.play('relay', .4); board(); if (drawers.open) row.scrollIntoView({ block: 'nearest' }); };
    none.onclick = () => whole(g.key, false); every.onclick = () => whole(g.key, true);
    for (const [at, label, path, keys] of g.values) {
      const b = make('button', { type: 'button', className: 'val', role: 'switch' }, make('i'), make('span', { textContent: label })); b.dataset.at = at;
      if (at === HANDLE) { b.append(make('small', { textContent: 'Always' })); b.ariaDisabled = 'true'; }
      b.onclick = () => flip(at); b.onpointerenter = b.onfocus = () => point(b); b.onpointerleave = b.onblur = () => point(null);
      inside.append(b); drawers.items[at] = { b, label, path, keys };
    }
    const row = make('div', { className: 'drawer' }, make('div', { className: 'top' }, head, make('span', { className: 'both' }, none, every)), bar, inside);
    Object.assign(g, { row, head, count, bar, none, every, inside }); return row;
  }));
  $('gets').replaceChildren(...groups.map((g) => { g.back = make('i'); g.backCount = make('span'); return make('li', {}, make('span', { textContent: g.name }), g.backCount, g.back); }));
}

function board() {
  const on = s.screen === 'drawers'; if (on !== drawers.told) { drawers.told = on; tell('drawers', { on }); }
  if (!on) { drawers.wanted.clear(); hands.wanted.clear(); pointed = null; $('reading').hidden = true; return; }
  if (!s.friends.includes(drawers.name)) drawers.name = s.friends[0] ?? ''; if (!drawers.name) return screen('console');
  const { name, people, theirs } = drawers, total = drawers.items.length, then = wanted(name), now = given(name), gift = theirs.get(name), back = new Set(gift?.set);
  for (const [who, p] of people) if (!s.friends.includes(who)) { p.remove(); people.delete(who); }
  s.friends.forEach((who, i) => {
    let p = people.get(who);
    if (!p) { p = make('button', { type: 'button', className: 'person' }, make('b', { textContent: who, title: who }), make('span'), make('span'), make('em', { textContent: 'Custom' })); p.onclick = () => { drawers.name = who; Sound.play('relay', .5); point(null); board(); }; people.set(who, p); }
    if ($('people').children[i] !== p) $('people').insertBefore(p, $('people').children[i] ?? null);
    const n = theirs.get(who)?.set.length, extra = waits(who).length;
    p.ariaPressed = who === name; p.dataset.here = present(who); p.children[1].textContent = `Gets ${given(who).size} of ${total}${extra ? `, ${extra} waiting` : ''}`; p.children[2].textContent = n === undefined ? 'Not heard' : `Gives you ${n}`; p.children[3].hidden = !custom(who);
    const marked = marksKey(who); if (p.marked !== marked) { p.marked = marked; for (const old of p.querySelectorAll('.mark')) old.remove(); p.append(...marksFor(who)); p.classList.toggle('risky', may(who).some((right) => right !== 'off')); }
  });
  $('giving').textContent = `You give ${name}`; $('given').textContent = `${now.size} of ${total} values`;
  const plain = !custom(name) && !drawers.wanted.has(name); $('to-standard').disabled = plain; $('to-standard').textContent = plain ? 'Standard' : 'Back to standard';
  for (const g of drawers.groups) {
    const all = g.values.length, has = g.values.filter(([at]) => now.has(at)).length, will = g.values.filter(([at]) => then.has(at)).length, theyGive = g.values.filter(([at]) => back.has(at)).length, open = drawers.open === g.key;
    g.row.classList.toggle('open', open); g.head.ariaExpanded = open; g.inside.hidden = !open; g.count.textContent = will ? `${will} of ${all}` : 'Nothing'; g.none.ariaPressed = will <= (g.key === 'who' ? 1 : 0); g.every.ariaPressed = will === all;
    g.bar.style.setProperty('--has', has / all * 100 + '%'); g.bar.style.setProperty('--will', Math.max(has, will) / all * 100 + '%');
    g.back.style.setProperty('--has', theyGive / all * 100 + '%'); g.backCount.textContent = theyGive || '';
  }
  drawers.items.forEach(({ b, label }, at) => { const yes = then.has(at), wait = yes && !now.has(at); b.ariaChecked = yes; b.classList.toggle('wait', wait); b.ariaLabel = label + (wait ? ', waits for your hold' : ''); });
  $('getting').textContent = `${name} gives you`; $('gets').hidden = !gift; $('gets-none').hidden = !!gift; $('gets-none').textContent = `${name} was not heard yet. What they give you is known once they are on air on IFF.`;
  $('match').textContent = `Match ${name}`; $('match').disabled = !gift; $('match-text').textContent = `Sets your side to what ${name} gives you.`;
  // What gives the most away is named first.
  const news = s.friends.map((who) => { const list = waits(who).sort((a, b) => b - a), rights = more(who); return [who, [...moreText(rights), ...list.map((at) => drawers.items[at].label)], rights]; }).filter(([, list]) => list.length), total2 = news.reduce((n, [, list]) => n + list.length, 0);
  $('undo').hidden = $('give-go').hidden = !total2; $('give-title').textContent = total2 ? `${total2} more to give` : 'Nothing to agree to.'; $('agreeing').classList.toggle('risky', news.some(([, , rights]) => rights.length));
  $('give-text').textContent = total2 ? news.map(([who, list]) => `${who}: ${list.slice(0, 6).join(', ')}${list.length > 6 ? ` and ${list.length - 6} more` : ''}`).join('. ') : 'Friends get it while you are on air on IFF. What you choose is remembered.';
  $('give-text').title = news.map(([who, list]) => `${who}: ${list.join(', ')}`).join('\n');
  cornered(name);
  drawers.key = JSON.stringify(news); reading();
}

// ---- what a value says now, for the player and for the friend

let pointed = null;
function point(b) { pointed = b; reading(); }
// These come from the game as 0 to 1.
const RATIO = /\.(state\.health|shields\.(level|faces)|(spool|calibration)_ratio|boost\.(output|reserves))$|^force_feedback\.(gunfire|stick_shaker)$/;
function nice(text, at) {
  if (!text) return '';
  const { path } = drawers.items[at];
  if (RATIO.test(path) && /^[\d., ]+$/.test(text)) return text.split(', ').map((part) => Math.round(part * 100) + ' %').join(', ');
  if (path.endsWith('uec_balance') && /^\d+$/.test(text)) return text.replace(/\B(?=(\d{3})+$)/g, ' ');
  if (path.endsWith('body_temperature')) return text;
  const pair = /^(-?[\d.]+) \/ ([\d.]+)$/.exec(text), share = pair && +pair[2] > 0 ? Math.round(pair[1] / pair[2] * 100) + ' %' : '';
  if (share) return +pair[2] === 100 ? share : `${share} (${text})`;
  return text[0].toUpperCase() + text.slice(1);
}
function reading() {
  const box = $('reading'), b = pointed; box.hidden = !b?.isConnected || !b.offsetParent; if (box.hidden) return;
  const at = +b.dataset.at, { name, theirs } = drawers, gift = theirs.get(name);
  $('reading-mine').textContent = nice(drawers.mine[at], at) || (s.now?.game ? 'Nothing right now' : 'No game'); // the player's own, whether they give it or not
  $('reading-theirs').textContent = !gift ? `${name} was not heard yet` : !gift.set.includes(at) ? `${name} does not give this` : `${name}: ${nice(gift.values[at], at) || 'nothing right now'}${gift.age > QUIET ? ', ' + span(gift.age) + ' ago' : ''}`;
  const r = b.getBoundingClientRect(), own = box.getBoundingClientRect(), up = r.top - own.height - 3;
  box.style.left = Math.max(6, Math.min(innerWidth - own.width - 6, r.left)) + 'px'; box.style.top = (up < 40 ? r.bottom + 3 : up) + 'px';
}

// ---- the page

function drawersAt(name) { drawers.name = name; Sound.play('relay', .6); screen('drawers'); }
$('see').onclick = () => drawersAt(drawers.name);
$('from-drawers').onclick = () => { Sound.play('relay', .5); screen('console'); };
$('drawers-add').onclick = () => { front('iff'); s.adding = true; screen('console'); $('friend-name').focus(); };
$('to-standard').onclick = () => want(drawers.name, null);
$('match').onclick = () => { const gift = drawers.theirs.get(drawers.name); if (gift) want(drawers.name, new Set(gift.set)); };
$('undo').onclick = () => { drawers.wanted.clear(); hands.wanted.clear(); Sound.play('release', .5); board(); };
$('gives').onscroll = () => point(null);
slow($('give-go'), () => drawers.wanted.size || hands.wanted.size ? drawers.key : '', () => {
  for (const name of s.friends) if (waits(name).length || more(name).length) pass(name, drawers.wanted.has(name) ? drawers.wanted.get(name) : s.gives.get(name) ?? null, true);
  drawers.wanted.clear(); hands.wanted.clear(); Sound.play('relay', 1); board();
});
heard.readings = (m) => { drawers.mine = m.mine; drawers.theirs = new Map(m.theirs); board(); };
