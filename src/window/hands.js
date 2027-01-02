'use strict';
// Friends at the player's controls. The program only speaks of it if the player has asked for it in a way that is
// not in this window, and without that nothing here is ever drawn. It decides, this page only shows and asks.
const hands = { on: false, risk: false, later: [], actions: [], presses: [], lets: new Map(), wanted: new Map(), open: false, went: null, asking: [], done: [], alarm: null };
const RIGHTS = ['off', 'ask', 'yes'], SAID = { off: word('Off'), ask: word('May ask'), yes: word('Yes') }, BOOM = 6, HELMET = 18;
const nothing = () => hands.actions.map(() => 'off'), rank = (right) => RIGHTS.indexOf(right);
const may = (name) => hands.lets.get(name) ?? nothing(), mayThen = (name) => hands.wanted.get(name) ?? may(name);
// What waits for the hold, with the most dangerous first.
const moreRights = (name) => { const now = may(name); return mayThen(name).map((right, at) => [right, at]).filter(([right, at]) => rank(right) > rank(now[at])).sort(([a, i], [b, j]) => rank(b) - rank(a) || hands.actions[j].red - hands.actions[i].red || j - i); };
const moreText = (list) => list.map(([right, at]) => right === 'yes' ? tr`CONTROLS ${low(said(hands.actions[at].name))}` : tr`may ask for ${low(said(hands.actions[at].name))}`);
const counted = (name, right) => may(name).filter((r) => r === right).length;
const riskText = (name) => !hands.on ? '' : [counted(name, 'yes') && many(counted(name, 'yes'), 'Controls {0} thing in your game', 'Controls {0} things in your game'), counted(name, 'ask') && tr`May ask for ${counted(name, 'ask')}`].filter(Boolean).join('. ');

function took(m, names) {
  hands.on = !!m; hands.risk = !!m?.risk; hands.later = m?.later ?? []; hands.actions = m?.actions ?? []; hands.presses = m?.presses ?? []; hands.lets = new Map(m ? names.map((name, i) => [name, m.lets[i]]) : []);
  for (const name of [...hands.wanted.keys()]) if (!hands.risk || !names.includes(name) || !moreRights(name).length) hands.wanted.delete(name);
}
// Less counts at once, more waits.
function allow(name, at, right) {
  const now = may(name), to = [...mayThen(name)]; to[at] = right; Sound.play('relay', .45);
  const less = now.map((r, i) => RIGHTS[Math.min(rank(r), rank(to[i]))]); hands.wanted.set(name, to); if (!to.some((r, i) => rank(r) > rank(less[i]))) hands.wanted.delete(name);
  if (less.join() !== now.join()) { hands.lets.set(name, less); pass(name, s.gives.get(name) ?? null); }
  render();
}

// ---- behind a friend in Advanced

// The parts in the order in which they come, and what can cost the ship at the end.
const rightParts = () => { const all = new Map(); hands.actions.forEach((a, at) => all.set(a.part, [...(all.get(a.part) ?? []), at])); return [...all].sort(([, a], [, b]) => hands.actions[a[0]].red - hands.actions[b[0]].red); };
function riskKey(needed) {
  const go = make('button', { type: 'button', className: 'key hold big', title: tr('With the mouse only') }, make('span', { textContent: tr('Hold 5 s: I take the risk') }));
  slow(go, () => hands.on && hands.open && needed() && go.isConnected ? 'risk' : '', () => { Sound.play('relay', 1); tell('risk', { on: true }); }, { byKey: false, seconds: 5 }); return go;
}
// For who took the risk when the list was shorter.
const againText = () => make('div', { className: 'warning' }, make('p', { textContent: tr`New here: ${hands.later.map((at) => low(said(hands.actions[at].name))).join(', ')}. At the wrong moment you crash, suffocate or lose the controls. Nobody may do it until you agree.` }), riskKey(() => hands.later.length > 0));

function drawHands(r, name) {
  pressing(r, name);
  const key = JSON.stringify([hands.on, hands.risk, hands.later, hands.open, may(name), mayThen(name), deaf()]); if (key === r.risky) return; r.risky = key; if (!hands.on) return r.risk.replaceChildren();
  const now = may(name), then = mayThen(name), toggle = button(hands.open ? tr('Close') : tr('Open'), () => { hands.open = !hands.open; Sound.play('relay', .5); render(); }), top = make('div', { className: 'bar risk' }, make('h2', { className: 'cap', textContent: tr('High risk: your controls') }), make('p', { className: 'grow', textContent: riskText(name) || tr`${name} can press nothing` }), toggle);
  if (!hands.open) return r.risk.replaceChildren(top);
  if (!hands.risk) {
    const part = (head, text) => [make('h4', { textContent: head }), make('p', { textContent: text })], go = riskKey(() => !hands.risk);
    return r.risk.replaceChildren(top, make('div', { className: 'warning' }, make('strong', { textContent: tr('You let friends control your ship.') }),
      ...part(tr('What "Yes" means'), tr`A friend presses and it happens at once, without you. You choose for each friend and each of these: ${hands.actions.map((a) => low(said(a.name))).join(', ')}.`),
      ...part(tr('What can go wrong'), tr("You lose power or shields in a fight, drop out of quantum travel, or crash because the thrusters or a flight assist are off. Without your helmet you suffocate in bad air. A remote turret may take you away from the controls. Mining consumables are used up. With self-destruct you lose the ship and all on board if you miss the alarm. Anybody at your friend's PC can do it too.")),
      ...part(tr("It is against CIG's terms"), tr('They say that the player controls each action. CIG has not approved this. Your account is at risk.')),
      ...part(tr('It opens more than this'), tr('"Game Telemetry Actions" has to be on in the game. Apps on this PC with your telemetry passphrase or the API key can then use actions too.')),
      ...part(tr('Never possible here'), tr('Dropping cargo, ejecting, leaving the seat, your mobiGlas, map and inventory.')), go));
  }
  const first = rightParts().find(([, all]) => all.some((at) => hands.later.includes(at)))?.[0]; // one question for all that is new
  r.risk.replaceChildren(top, make('p', { textContent: tr`With "Yes", ${name} presses and it happens at once.` }), ...rightParts().flatMap(([part, all]) => [make('h4', { className: hands.actions[all[0]].red ? 'part bad' : 'part', textContent: said(part) }), ...(part === first ? [againText()] : []), make('div', { className: 'rights' }, ...all.map((at) => [hands.actions[at], at]).map(([action, at]) => make('div', { className: 'right', role: 'radiogroup', ariaLabel: said(action.name) }, make('span', {}, make('b', { textContent: said(action.name) }), make('small', { textContent: said(action.note) })), ...RIGHTS.map((right) => {
    const b = button(tr(SAID[right]), () => allow(name, at, right), { role: 'radio', ariaChecked: then[at] === right }); b.dataset.right = `${at} ${right}`; if (then[at] === right && rank(right) > rank(now[at])) b.classList.add('wait');
    if (hands.later.includes(at) && right !== 'off') { b.disabled = true; b.title = tr('Needs your yes to the risk, just above'); }
    if (at === BOOM && right === 'yes' && deaf() && now[at] !== 'yes') { b.disabled = true; b.title = tr('Needs working sound, so that you hear the alarm'); } return b;
  }))))]), button(tr('Lock for all friends'), () => { hands.wanted.clear(); hands.open = false; Sound.play('release', .8); tell('risk', { on: false }); }, { title: tr('Takes everything back from all of them, at once') }));
}

// What the friend lets the player do, in their game.
function pressing(r, name) {
  const rights = adv.theirs.get(name)?.lets?.rights ?? [], can = hands.presses.filter(([, , at]) => ['ask', 'yes'].includes(rights[at])), key = JSON.stringify([can, rights]);
  if (key !== r.pressable) {
    // What has many keys is a list with one button.
    const long = [...new Set(can.map(([, , at]) => at))].map((at) => [at, can.filter((c) => c[2] === at)]).filter(([, all]) => all.length > 4), few = can.filter(([, , at]) => !long.some(([one]) => one === at));
    const send = (press, words) => { hands.went = { name, press, words, at: performance.now(), number: undefined }; Sound.play('relay', .8); tell('press', { name, press }); render(); };
    r.pressable = key; r.press.replaceChildren(...(!can.length ? [] : [heading(tr`${name} lets you press`), make('div', { className: 'presses' }, ...few.map(([press, words, at]) => {
      const ask = rights[at] === 'ask', boom = at === BOOM, what = said(words), b = make('button', { type: 'button', className: boom ? 'key hold' : 'key' }, make('span', { textContent: boom && ask ? tr`Hold: Ask: ${what}` : boom ? tr`Hold: ${what}` : ask ? tr`Ask: ${what}` : what })); b.title = ask ? tr`${name} is asked and has to press it` : at === HELMET ? tr`Happens at once if ${name} can breathe there, else they are asked` : tr`Happens at once in the game of ${name}`;
      const go = () => send(press, words);
      if (boom) slow(b, () => b.isConnected && !b.disabled ? press : '', go, { byKey: false }); else b.onclick = go; return b;
    }), ...long.map(([at, all]) => {
      const ask = rights[at] === 'ask', list = make('select', { ariaLabel: said(hands.actions[at].name) }, ...all.map(([press, words]) => make('option', { value: press, textContent: said(words).replace(/^[^:]+: (.)/, (_, c) => c.toUpperCase()) })));
      const b = button(ask ? tr('Ask') : tr('Press'), () => { const [press, words] = all.find((one) => String(one[0]) === list.value); send(press, words); }, { title: ask ? tr`${name} is asked and has to press it` : tr`Happens at once in the game of ${name}` });
      return make('div', { className: 'pick' }, make('span', { textContent: said(hands.actions[at].name) }), list, b);
    })), make('p', { role: 'status' })]));
  }
  if (!can.length) return;
  const w = hands.went?.name === name ? hands.went : null, since = w ? performance.now() - w.at : 1e9, answer = adv.theirs.get(name)?.lets?.answer, mine = w && answer && answer[0] === w.number ? answer : null, there = cols.iff.state === 'live' && s.contacts.some((m) => m.friend_name === name && !m.lost);
  for (const b of r.press.querySelectorAll('.presses .key')) b.disabled = !there || since < 1100;
  write(r.press.lastChild, !there ? tr`Works while the uplink is on and ${name} is here.` : !w ? '' : w.number === undefined ? tr`${said(w.words)}: sending` : w.number === null ? tr`${said(w.words)}: not sent. Wait until you hear them.` : mine ? `${said(w.words)}: ${said(mine[1])}` : since > 15000 ? tr`${said(w.words)}: no answer.` : tr`${said(w.words)}: sent.`);
}
hear.went = (m) => { if (hands.went?.name === m.name && hands.went.press === m.press) { hands.went.number = m.number; setTimeout(render, 1150); } };

// ---- the red panel: what friends ask for and have pressed

const over = $('over'), left = (ms) => Math.max(0, Math.ceil(ms / 1000));
// Lines move when one of them goes, so a click that was meant for what was there a moment ago must not count.
const calm = (buttons, wait = 700) => { for (const b of buttons) b.disabled = true; setTimeout(() => { for (const b of buttons) b.disabled = false; }, wait); };
// The program adds this to the name of somebody who is no friend any more.
const called = (name) => name.endsWith(' (removed)') && !s.friends.includes(name) ? tr`${name.slice(0, -10)} (removed)` : name;
hear.hands = (m) => {
  const now = performance.now(), known = new Map(hands.asking.map((a) => [a.id, a])), fresh = m.asking.some((a) => !known.has(a.id));
  hands.asking = m.asking.map((a) => known.get(a.id) ?? { ...a, until: now + a.left }); hands.done = m.done;
  if (fresh) Sound.play('here', 1);
  const a = m.alarm, begun = a && now - a.ago; if (!a) { if (hands.alarm) Sound.alarm(false); hands.alarm = null; } else { if (!hands.alarm || begun - hands.alarm.since > 1500) { Sound.hush(); Sound.alarm(true); } hands.alarm = { ...a, since: begun }; }
  panel();
};
function panel() {
  const { asking, done, alarm } = hands, risky = [], item = (what, when, ...keys) => { const p = make('p', { textContent: when }); return [make('div', { className: 'item' }, make('div', {}, make('b', { textContent: what }), p), ...keys), p]; };
  over.hidden = !asking.length && !done.length && !alarm; hands.times = []; if (over.hidden) return over.replaceChildren();
  const parts = [], at = over.scrollTop;
  if (alarm) {
    const again = button(tr('Press the key again'), () => { calm([again], 2000); tell('boom', { again: true }); }, { className: 'key yes', title: tr('This is untested. If it is stopped already, it may start again') }), [e, p] = item(alarm.asked ? tr`${alarm.name} asked, you did it` : tr`${alarm.name} started it`, '', again, button(tr('End the alarm'), () => tell('boom', { again: false })));
    hands.times.push(() => write(p, tr`${span(Math.floor((performance.now() - alarm.since) / 1000))} ago` + (alarm.note ? '. ' + said(alarm.note) : ''))); risky.push(again); e.role = 'alertdialog';
    parts.push(make('strong', { className: 'cap', textContent: tr('Self-destruct') }), make('p', { textContent: tr('Your ship may blow up within 1 to 3 minutes. To stop it, use your own key for self-destruct in the game. The key here presses that once more. This is untested, and if it is stopped already, it may start again.') }), e);
  }
  const names = [...new Set([...asking.map((a) => a.name), ...done.map(([name]) => name).reverse()])];
  names.forEach((name, i) => {
    const own = done.filter((d) => d[0] === name).reverse(), top = make('div', { className: 'top' }, make('h2', { className: 'cap', textContent: own.length ? tr`${called(name)} is at your controls` : tr`${name} asks you` }));
    if (own.length && i === names.findIndex((one) => done.some((d) => d[0] === one))) top.append(button(tr('All fine'), () => { Sound.play('relay', .6); tell('fine'); }, { className: 'key tall', title: tr('Clears the list. They may go on') }));
    if (own.length) {
      const has = may(name).some((right) => right !== 'off'), take = () => { hands.wanted.delete(name); Sound.play('release', .8); tell('mine', { id: own[0][4] }); }, back = button(has ? tr('TAKE CONTROL BACK') : tr('Control taken back'), take, { className: 'key tall white', disabled: !has, title: tr('Turns everything off that they may do in your game') });
      back.onpointerdown = (e) => { if (e.button === 0) take(); }; top.append(back); // at once, as the panel may be drawn anew before the button is up again
    }
    parts.push(top);
    for (const a of asking.filter((one) => one.name === name)) {
      const answer = (what, more) => () => { calm(keys, 3000); Sound.play('relay', .7); tell(what, { id: a.id, ...more }); }, keys = [button(tr('Do it'), answer('do'), { className: 'key yes' }), button(tr('No'), answer('refuse', { never: false })), button(tr('Never'), answer('refuse', { never: true }), { title: tr`${name} can no longer ask until you allow it again` })];
      const [e, p] = item(tr`${name} asks: ${said(a.words).replace(/^./, low)}`, '', ...keys); e.role = 'alertdialog'; risky.push(...keys); parts.push(e);
      hands.times.push(() => write(p, [tr`${left(a.until - performance.now())} seconds left.`, a.boom ? tr('This blows up your ship.') : said(a.why), tr('Nothing happens unless you say yes.')].filter(Boolean).join(' ')));
    }
    for (const [, words, when, times] of own) { const [e, p] = item(said(words), ''); parts.push(e); hands.times.push(() => { const since = ago(Math.max(0, Math.floor((Date.now() - when) / 1000))); write(p, times > 1 ? tr`${times} times, last ${since} ago` : tr`Once, ${since} ago`); }); }
  });
  over.replaceChildren(...parts); over.scrollTop = at; calm(risky); beat();
}
AFRESH.push(panel);
function beat() { for (const time of hands.times ?? []) time(); }
setInterval(beat, 500);
hear.pressed = (m) => say(`${!m.name ? tr('You pressed the key for self-destruct once more') : m.asked ? tr`You did it for ${m.name}: ${said(m.words)}` : tr`${m.name} pressed: ${said(m.words)}`}. ${said(m.text)}`);
