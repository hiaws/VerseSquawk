'use strict';
// Friends at the player's controls. The program only speaks of it if the player has asked for it in a way that is
// not in this window, and without that nothing here is ever drawn. It decides, this page only shows and asks.
const hands = { on: false, risk: false, later: [], actions: [], presses: [], lets: new Map(), wanted: new Map(), open: false, went: null, asking: [], done: [], alarm: null };
const RIGHTS = ['off', 'ask', 'yes'], SAID = { off: 'Off', ask: 'May ask', yes: 'Yes' }, BOOM = 6, HELMET = 18;
const nothing = () => hands.actions.map(() => 'off'), rank = (right) => RIGHTS.indexOf(right);
const may = (name) => hands.lets.get(name) ?? nothing(), mayThen = (name) => hands.wanted.get(name) ?? may(name);
// What waits for the hold, with the most dangerous first.
const moreRights = (name) => { const now = may(name); return mayThen(name).map((right, at) => [right, at]).filter(([right, at]) => rank(right) > rank(now[at])).sort(([a, i], [b, j]) => rank(b) - rank(a) || hands.actions[j].red - hands.actions[i].red || j - i); };
const moreText = (list) => list.map(([right, at]) => (right === 'yes' ? 'CONTROLS ' : 'may ask for ') + hands.actions[at].name.toLowerCase());
const counted = (name, right) => may(name).filter((r) => r === right).length;
const riskText = (name) => !hands.on ? '' : [counted(name, 'yes') && `Controls ${several(counted(name, 'yes'), 'thing', 'things')} in your game`, counted(name, 'ask') && `May ask for ${counted(name, 'ask')}`].filter(Boolean).join('. ');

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
  const go = make('button', { type: 'button', className: 'key hold big', title: 'With the mouse only' }, make('span', { textContent: 'Hold 5 s: I take the risk' }));
  slow(go, () => hands.on && hands.open && needed() && go.isConnected ? 'risk' : '', () => { Sound.play('relay', 1); tell('risk', { on: true }); }, { byKey: false, seconds: 5 }); return go;
}
// For who took the risk when the list was shorter.
const againText = () => make('div', { className: 'warning' }, make('p', { textContent: `New here: ${hands.later.map((at) => hands.actions[at].name.toLowerCase()).join(', ')}. At the wrong moment you crash, suffocate or lose the controls. Nobody may do it until you agree.` }), riskKey(() => hands.later.length > 0));

function drawHands(r, name) {
  pressing(r, name);
  const key = JSON.stringify([hands.on, hands.risk, hands.later, hands.open, may(name), mayThen(name), deaf()]); if (key === r.risky) return; r.risky = key; if (!hands.on) return r.risk.replaceChildren();
  const now = may(name), then = mayThen(name), toggle = button(hands.open ? 'Close' : 'Open', () => { hands.open = !hands.open; Sound.play('relay', .5); render(); }), top = make('div', { className: 'bar risk' }, make('h2', { className: 'cap', textContent: 'High risk: your controls' }), make('p', { className: 'grow', textContent: riskText(name) || `${name} can press nothing` }), toggle);
  if (!hands.open) return r.risk.replaceChildren(top);
  if (!hands.risk) {
    const part = (head, text) => [make('h4', { textContent: head }), make('p', { textContent: text })], go = riskKey(() => !hands.risk);
    return r.risk.replaceChildren(top, make('div', { className: 'warning' }, make('strong', { textContent: 'You let friends control your ship.' }),
      ...part('What "Yes" means', `A friend presses and it happens at once, without you. You choose for each friend and each of these: ${hands.actions.map((a) => a.name.toLowerCase()).join(', ')}.`),
      ...part('What can go wrong', "You lose power or shields in a fight, drop out of quantum travel, or crash because the thrusters or a flight assist are off. Without your helmet you suffocate in bad air. A remote turret may take you away from the controls. Mining consumables are used up. With self-destruct you lose the ship and all on board if you miss the alarm. Anybody at your friend's PC can do it too."),
      ...part("It is against CIG's terms", 'They say that the player controls each action. CIG has not approved this. Your account is at risk.'),
      ...part('It opens more than this', '"Game Telemetry Actions" has to be on in the game. Apps on this PC with your telemetry passphrase or the API key can then use actions too.'),
      ...part('Never possible here', 'Dropping cargo, ejecting, leaving the seat, your mobiGlas, map and inventory.'), go));
  }
  const first = rightParts().find(([, all]) => all.some((at) => hands.later.includes(at)))?.[0]; // one question for all that is new
  r.risk.replaceChildren(top, make('p', { textContent: `With "Yes", ${name} presses and it happens at once.` }), ...rightParts().flatMap(([part, all]) => [make('h4', { className: hands.actions[all[0]].red ? 'part bad' : 'part', textContent: part }), ...(part === first ? [againText()] : []), make('div', { className: 'rights' }, ...all.map((at) => [hands.actions[at], at]).map(([action, at]) => make('div', { className: 'right', role: 'radiogroup', ariaLabel: action.name }, make('span', {}, make('b', { textContent: action.name }), make('small', { textContent: action.note })), ...RIGHTS.map((right) => {
    const b = button(SAID[right], () => allow(name, at, right), { role: 'radio', ariaChecked: then[at] === right }); b.dataset.right = `${at} ${right}`; if (then[at] === right && rank(right) > rank(now[at])) b.classList.add('wait');
    if (hands.later.includes(at) && right !== 'off') { b.disabled = true; b.title = 'Needs your yes to the risk, just above'; }
    if (at === BOOM && right === 'yes' && deaf() && now[at] !== 'yes') { b.disabled = true; b.title = 'Needs working sound, so that you hear the alarm'; } return b;
  }))))]), button('Lock for all friends', () => { hands.wanted.clear(); hands.open = false; Sound.play('release', .8); tell('risk', { on: false }); }, { title: 'Takes everything back from all of them, at once' }));
}

// What the friend lets the player do, in their game.
function pressing(r, name) {
  const rights = adv.theirs.get(name)?.lets?.rights ?? [], can = hands.presses.filter(([, , at]) => ['ask', 'yes'].includes(rights[at])), key = JSON.stringify([can, rights]);
  if (key !== r.pressable) {
    // What has many keys is a list with one button.
    const many = [...new Set(can.map(([, , at]) => at))].map((at) => [at, can.filter((c) => c[2] === at)]).filter(([, all]) => all.length > 4), few = can.filter(([, , at]) => !many.some(([one]) => one === at));
    const send = (press, words) => { hands.went = { name, press, words, at: performance.now(), number: undefined }; Sound.play('relay', .8); tell('press', { name, press }); render(); };
    r.pressable = key; r.press.replaceChildren(...(!can.length ? [] : [heading(`${name} lets you press`), make('div', { className: 'presses' }, ...few.map(([press, words, at]) => {
      const ask = rights[at] === 'ask', boom = at === BOOM, b = make('button', { type: 'button', className: boom ? 'key hold' : 'key' }, make('span', { textContent: (boom ? 'Hold: ' : '') + (ask ? 'Ask: ' : '') + words })); b.title = ask ? `${name} is asked and has to press it` : at === HELMET ? `Happens at once if ${name} can breathe there, else they are asked` : `Happens at once in the game of ${name}`;
      const go = () => send(press, words);
      if (boom) slow(b, () => b.isConnected && !b.disabled ? press : '', go, { byKey: false }); else b.onclick = go; return b;
    }), ...many.map(([at, all]) => {
      const ask = rights[at] === 'ask', list = make('select', { ariaLabel: hands.actions[at].name }, ...all.map(([press, words]) => make('option', { value: press, textContent: words.replace(/^[^:]+: (.)/, (_, c) => c.toUpperCase()) })));
      const b = button(ask ? 'Ask' : 'Press', () => { const [press, words] = all.find((one) => String(one[0]) === list.value); send(press, words); }, { title: ask ? `${name} is asked and has to press it` : `Happens at once in the game of ${name}` });
      return make('div', { className: 'pick' }, make('span', { textContent: hands.actions[at].name }), list, b);
    })), make('p', { role: 'status' })]));
  }
  if (!can.length) return;
  const w = hands.went?.name === name ? hands.went : null, since = w ? performance.now() - w.at : 1e9, answer = adv.theirs.get(name)?.lets?.answer, mine = w && answer && answer[0] === w.number ? answer : null, there = cols.iff.state === 'live' && s.contacts.some((m) => m.friend_name === name && !m.lost);
  for (const b of r.press.querySelectorAll('.presses .key')) b.disabled = !there || since < 1100;
  write(r.press.lastChild, !there ? `Works while the uplink is on and ${name} is here.` : !w ? '' : `${w.words}: ` + (w.number === undefined ? 'sending' : w.number === null ? 'not sent. Wait until you hear them.' : mine ? mine[1] : since > 15000 ? 'no answer.' : 'sent.'));
}
hear.went = (m) => { if (hands.went?.name === m.name && hands.went.press === m.press) { hands.went.number = m.number; setTimeout(render, 1150); } };

// ---- the red panel: what friends ask for and have pressed

const over = $('over'), left = (ms) => Math.max(0, Math.ceil(ms / 1000));
// Lines move when one of them goes, so a click that was meant for what was there a moment ago must not count.
const calm = (buttons, wait = 700) => { for (const b of buttons) b.disabled = true; setTimeout(() => { for (const b of buttons) b.disabled = false; }, wait); };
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
    const again = button('Press the key again', () => { calm([again], 2000); tell('boom', { again: true }); }, { className: 'key yes', title: 'This is untested. If it is stopped already, it may start again' }), [e, p] = item(alarm.asked ? `${alarm.name} asked, you did it` : `${alarm.name} started it`, '', again, button('End the alarm', () => tell('boom', { again: false })));
    hands.times.push(() => write(p, `${span(Math.floor((performance.now() - alarm.since) / 1000))} ago${alarm.note ? '. ' + alarm.note : ''}`)); risky.push(again); e.role = 'alertdialog';
    parts.push(make('strong', { className: 'cap', textContent: 'Self-destruct' }), make('p', { textContent: 'Your ship may blow up within 1 to 3 minutes. To stop it, use your own key for self-destruct in the game. The key here presses that once more. This is untested, and if it is stopped already, it may start again.' }), e);
  }
  const names = [...new Set([...asking.map((a) => a.name), ...done.map(([name]) => name).reverse()])];
  names.forEach((name, i) => {
    const own = done.filter((d) => d[0] === name).reverse(), top = make('div', { className: 'top' }, make('h2', { className: 'cap', textContent: own.length ? `${name} is at your controls` : `${name} asks you` }));
    if (own.length && i === names.findIndex((one) => done.some((d) => d[0] === one))) top.append(button('All fine', () => { Sound.play('relay', .6); tell('fine'); }, { className: 'key tall', title: 'Clears the list. They may go on' }));
    if (own.length) {
      const has = may(name).some((right) => right !== 'off'), take = () => { hands.wanted.delete(name); Sound.play('release', .8); tell('mine', { id: own[0][4] }); }, back = button(has ? 'TAKE CONTROL BACK' : 'Control taken back', take, { className: 'key tall white', disabled: !has, title: 'Turns everything off that they may do in your game' });
      back.onpointerdown = (e) => { if (e.button === 0) take(); }; top.append(back); // at once, as the panel may be drawn anew before the button is up again
    }
    parts.push(top);
    for (const a of asking.filter((one) => one.name === name)) {
      const answer = (what, more) => () => { calm(keys, 3000); Sound.play('relay', .7); tell(what, { id: a.id, ...more }); }, keys = [button('Do it', answer('do'), { className: 'key yes' }), button('No', answer('refuse', { never: false })), button('Never', answer('refuse', { never: true }), { title: `${name} can no longer ask until you allow it again` })];
      const [e, p] = item(`${name} asks: ${a.words.replace(/^./, (c) => c.toLowerCase())}`, '', ...keys); e.role = 'alertdialog'; risky.push(...keys); parts.push(e);
      hands.times.push(() => write(p, `${left(a.until - performance.now())} seconds left. ${a.boom ? 'This blows up your ship. ' : a.why ? a.why + ' ' : ''}Nothing happens unless you say yes.`));
    }
    for (const [, words, when, times] of own) { const [e, p] = item(words, ''); parts.push(e); hands.times.push(() => write(p, `${times > 1 ? `${times} times, last` : 'Once,'} ${ago(Math.max(0, Math.floor((Date.now() - when) / 1000)))} ago`)); }
  });
  over.replaceChildren(...parts); over.scrollTop = at; calm(risky); beat();
}
function beat() { for (const time of hands.times ?? []) time(); }
setInterval(beat, 500);
hear.pressed = (m) => say(`${!m.name ? 'You pressed the key for self-destruct once more' : m.asked ? `You did it for ${m.name}: ${m.words}` : `${m.name} pressed: ${m.words}`}. ${m.text}`);
