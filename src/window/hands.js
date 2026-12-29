'use strict';
// Friends at the player's controls. The program only speaks of it if the player has asked for it in a way that is
// not in this window, and without that nothing here is ever drawn. It decides, this page only shows and asks.
const hands = { on: false, risk: false, actions: [], presses: [], lets: new Map(), wanted: new Map(), open: false, list: false, went: null, asking: new Map(), done: [], alarm: null, drawn: '' };
const RIGHTS = ['off', 'ask', 'yes'], SAID = { off: 'Off', ask: 'May ask', yes: 'Yes' }, BOOM = 6;
const none = () => hands.actions.map(() => 'off'), rank = (right) => RIGHTS.indexOf(right);
const may = (name) => hands.lets.get(name) ?? none(), mayThen = (name) => hands.wanted.get(name) ?? may(name);
// What waits for the hold, with the most dangerous first.
const more = (name) => { const now = may(name); return mayThen(name).map((right, at) => [right, at]).filter(([right, at]) => rank(right) > rank(now[at])).sort(([a, i], [b, j]) => rank(b) - rank(a) || j - i); };
const moreText = (list) => list.map(([right, at]) => (right === 'yes' ? 'CONTROLS ' : 'may ask for ') + hands.actions[at].toLowerCase());
const count = (name, right) => may(name).filter((r) => r === right).length;
// These stand wherever friends are listed.
const marksFor = (name) => ['ask', 'yes'].filter((right) => count(name, right)).map((right) => make('em', { className: 'mark ' + right, textContent: `${right === 'yes' ? 'Controls' : 'May ask'}: ${count(name, right)}`, title: hands.actions.filter((_, at) => may(name)[at] === right).join(', ') }));
const marksKey = (name) => hands.on ? may(name).join() : '';

function took(m, names) {
  hands.on = !!m; hands.risk = !!m?.risk; hands.actions = m?.actions ?? []; hands.presses = m?.presses ?? []; hands.lets = new Map(m ? names.map((name, i) => [name, m.lets[i]]) : []);
  for (const name of [...hands.wanted.keys()]) if (!hands.risk || !names.includes(name) || !more(name).length) hands.wanted.delete(name);
  $('never').hidden = hands.on; if (!hands.on) for (const e of document.querySelectorAll('.mark')) e.remove();
  corner(); pressedList();
}
// Less counts at once, more waits.
function allow(name, at, right) {
  const now = may(name), to = [...mayThen(name)]; to[at] = right; Sound.play('relay', .45);
  const less = now.map((r, i) => RIGHTS[Math.min(rank(r), rank(to[i]))]); hands.wanted.set(name, to); if (!to.some((r, i) => rank(r) > rank(less[i]))) hands.wanted.delete(name);
  if (less.join() !== now.join()) { hands.lets.set(name, less); pass(name, s.gives.get(name) ?? null); }
  board();
}

// ---- the corner on the page of the friends

let risk = null;
function corner() {
  if (!hands.on) { risk?.box.remove(); risk?.yours.remove(); if (risk) $('match').parentElement.hidden = $('gets').parentElement.hidden = false; risk = null; hands.open = false; return; }
  if (risk) return;
  const open = make('button', { type: 'button', className: 'small' }), says = make('div'), box = make('div', { id: 'risk' }, make('div', { className: 'top' }, make('b', { textContent: 'High risk' }), open), says);
  open.onclick = () => { hands.open = !hands.open; Sound.play('relay', .5); board(); };
  const go = make('button', { type: 'button', id: 'risk-go', title: 'With the mouse only' }, make('i'), make('span', {}, make('b', { textContent: 'Hold 5 s: I take the risk' }), make('small', { textContent: 'You are asked only once' })));
  slow(go, () => hands.on && hands.open && !hands.risk ? 'risk' : '', () => { Sound.play('relay', 1); tell('risk', { on: true }); }, false, 5);
  const part = (head, text) => [make('h4', { textContent: head }), make('p', { textContent: text })];
  const warning = make('div', { className: 'warning' }, make('strong', { textContent: 'You let friends control your ship.' }),
    ...part('What "Yes" means', `A friend presses and it happens at once, without you. ${hands.actions.join(', ')}.`),
    ...part('What can go wrong', "You lose power in a fight or drop out of quantum travel. With self-destruct you lose the ship and all on board if you miss the alarm. Anybody at your friend's PC can do it too."),
    ...part("It is against CIG's terms", 'They say that the player controls each action. CIG has not approved this. Your account is at risk.'),
    ...part('It opens more than this', '"Game Telemetry Actions" has to be on in the game. Programs on this PC that have your telemetry passphrase can then press keys too.'),
    ...part('Never possible here', 'Dropping cargo, ejecting, leaving the seat.'), go);
  const rows = hands.actions.map((name, at) => {
    const set = make('span', { className: 'three', role: 'radiogroup', ariaLabel: name }, ...RIGHTS.map((right) => { const b = make('button', { type: 'button', role: 'radio', textContent: SAID[right] }); b.dataset.right = right; b.onclick = () => allow(drawers.name, at, right); return b; }));
    return make('div', { className: 'right' + (at === BOOM ? ' boom' : '') }, make('span', { textContent: name }), set);
  });
  const lock = make('button', { type: 'button', id: 'lock', textContent: 'Lock for all friends', title: 'Takes everything back from all of them, at once' }); lock.onclick = () => { hands.wanted.clear(); hands.open = false; Sound.play('release', .8); tell('risk', { on: false }); };
  const who = make('p'), choose = make('div', { className: 'rights' }, who, ...rows, lock), closed = make('p', { textContent: 'Let friends control parts of your ship. Not advised.' });
  says.append(closed, warning, choose);
  const yours = make('div', { id: 'yours', className: 'box' }); $('gets').parentElement.after(yours);
  $('match').parentElement.after(box); risk = { box, open, closed, warning, choose, rows, who, yours };
}
function cornered(name) {
  if (!risk) return;
  const { box, open, closed, warning, choose, rows, who } = risk, now = may(name), then = mayThen(name), warn = hands.open && !hands.risk;
  box.dataset.open = hands.open; open.textContent = hands.open ? 'Close' : 'Open'; closed.hidden = hands.open; warning.hidden = !warn; choose.hidden = !hands.open || !hands.risk;
  $('match').parentElement.hidden = hands.open; $('gets').parentElement.hidden = warn;
  who.textContent = `With "Yes", ${name} presses and it happens at once.`;
  rows.forEach((row, at) => { for (const b of row.lastChild.children) { const { right } = b.dataset; b.ariaChecked = then[at] === right; b.classList.toggle('wait', then[at] === right && rank(right) > rank(now[at])); if (at === BOOM && right === 'yes') { b.disabled = deaf() && now[at] !== 'yes'; b.title = deaf() ? 'Not while the sound does not work here: you would not hear the alarm' : ''; } } });
  yours(name);
}

// ---- what the friend lets the player do

function yours(name) {
  const box = risk.yours, rights = drawers.theirs.get(name)?.lets?.rights ?? [], can = hands.presses.filter(([, , at]) => ['ask', 'yes'].includes(rights[at])), key = JSON.stringify([name, can, rights]);
  box.hidden = hands.open || !can.length;
  if (key !== hands.drawn) {
    hands.drawn = key;
    box.replaceChildren(make('h3', { textContent: `${name} lets you`, title: 'It happens in their game' }), make('div', { className: 'presses' }, ...can.map(([press, words, at]) => {
      const ask = rights[at] === 'ask', boom = at === BOOM, b = make('button', { type: 'button', className: 'press' + (boom ? ' boom' : '') }, make('i'), make('span', { textContent: (boom ? 'Hold: ' : '') + (ask ? 'Ask: ' : '') + words }));
      b.title = ask ? `${name} is asked and has to press it` : `Happens at once in the game of ${name}`; const go = () => push(name, press, words);
      if (boom) slow(b, () => b.isConnected && !b.disabled ? press : '', go, false); else b.onclick = go; return b;
    })), make('p', { role: 'status' }));
  }
  went();
}
function push(name, press, words) { hands.went = { name, press, words, at: performance.now(), number: undefined }; Sound.play('relay', .8); tell('press', { name, press }); went(); }
function went() {
  if (!risk || risk.yours.hidden) return;
  const { name, theirs } = drawers, w = hands.went?.name === name ? hands.went : null, since = w ? performance.now() - w.at : 1e9, answer = theirs.get(name)?.lets?.answer, mine = w && answer && answer[0] === w.number ? answer : null;
  const there = modules.iff.phase === 'live' && present(name), text = !there ? `Works while you and ${name} are on air on IFF.` : !w ? '' : `${w.words}: ` + (w.number === undefined ? 'sending' : w.number === null ? 'not sent. Wait until you hear them on IFF.' : mine ? mine[1] : since > 15000 ? 'no answer.' : 'sent.');
  for (const b of risk.yours.querySelectorAll('.press')) b.disabled = !there || since < 1100;
  const line = risk.yours.lastChild; if (line.textContent !== text) line.textContent = text;
}
heard.went = (m) => { if (hands.went?.name === m.name && hands.went.press === m.press) { hands.went.number = m.number; went(); } };

// ---- what friends ask for and have pressed

const over = make('div', { id: 'over', hidden: true }), quietLine = make('div', { id: 'pressed', hidden: true }), small = make('button', { type: 'button', id: 'pressed-small', className: 'small', hidden: true, title: 'What friends have pressed' });
$('news').after(quietLine, over); $('who').after(small);
small.onclick = () => { hands.list = true; size(s.undocked ?? 'console'); pressedList(); };
const seconds = (ms) => Math.max(0, Math.ceil(ms / 1000));
// The boxes move up when one of them goes, so a click that was meant for what was there a moment ago must not count.
function calm(wait = 700, buttons = over.querySelectorAll('button')) { for (const b of buttons) b.until = Math.max(b.until ?? 0, performance.now() + wait); awake(); setTimeout(awake, wait + 20); }
function awake() { for (const b of over.querySelectorAll('button')) b.disabled = performance.now() < (b.until ?? 0); }
heard.hands = (m) => {
  const now = performance.now(), ids = new Set(m.asking.map((a) => a.id)), boxes = [...over.children]; let fresh = false;
  for (const [id, a] of hands.asking) if (!ids.has(id)) { a.box.remove(); hands.asking.delete(id); }
  for (const a of m.asking) if (!hands.asking.has(a.id)) {
    const left = make('span'), yes = make('button', { type: 'button', className: 'do', textContent: 'I do it' }), no = make('button', { type: 'button', textContent: 'No' }), stop = make('button', { type: 'button', textContent: 'Stop asking', title: `${a.name} may not ask for anything any more, until you allow it again` });
    const all = [yes, no, stop], done = (what, set) => { all.forEach((b) => { b.until = Infinity; b.disabled = true; }); Sound.play('relay', .7); tell(what, set); };
    yes.onclick = () => done('do', { id: a.id }); no.onclick = () => done('refuse', { id: a.id, never: false }); stop.onclick = () => done('refuse', { id: a.id, never: true });
    const box = make('div', { className: 'ask' + (a.boom ? ' boom' : ''), role: 'alertdialog', ariaLabel: `${a.name} asks: ${a.words}` }, make('div', { className: 'top' }, make('b', { textContent: `${a.name} asks` }), left), make('strong', { textContent: a.words + '?' }), make('p', { textContent: a.boom ? 'This blows up your ship. Nothing happens unless you press.' : 'Nothing happens unless you press.' }), make('div', { className: 'row' }, yes, no, stop));
    hands.asking.set(a.id, { box, left, all, until: now + a.left }); over.append(box); fresh = true;
  } else { const again = hands.asking.get(a.id).all.filter((b) => b.until === Infinity); for (const b of again) b.until = 0; if (again.length) calm(700, again); } // the program was busy, and the question is still there
  if (fresh) Sound.play('here', 1);
  alarmed(m.alarm, now); hands.done = m.done; pressedList(); beat();
  if (boxes.length !== over.children.length || boxes.some((box, i) => box !== over.children[i])) calm(); else awake();
};
function alarmed(a, now) {
  if (!a) { if (hands.alarm) { hands.alarm.box.remove(); hands.alarm = null; Sound.alarm(false); } return; }
  if (hands.alarm && now - a.ago - hands.alarm.since > 1500) alarmed(null, now); // another one
  if (!hands.alarm) {
    const ago = make('span'), note = make('p', { className: 'said', role: 'status' }), again = make('button', { type: 'button', className: 'do', textContent: 'Press the key again', title: 'Nobody has checked that this stops it. If it is stopped already, it may start again' }), end = make('button', { type: 'button', textContent: 'End the alarm' });
    again.onclick = () => { calm(2000, [again]); note.textContent = 'Pressing'; tell('boom', { again: true }); }; end.onclick = () => tell('boom', { again: false });
    const box = make('div', { id: 'alarm', role: 'alertdialog', ariaLabel: 'Self-destruct' }, make('div', { className: 'top' }, make('b', { textContent: a.asked ? `${a.name} asked, you did it` : `${a.name} started it` }), ago), make('strong', { textContent: 'Self-destruct' }),
      make('p', { textContent: 'Your ship may blow up within 1 to 3 minutes. To stop it, use your own key for self-destruct in the game.' }), make('p', { className: 'fine', textContent: 'The button here presses that key once more. Nobody has checked that this stops it, and if it is stopped already, it may start again.' }), note, make('div', { className: 'row' }, again, end));
    hands.alarm = { box, ago, note, since: now - a.ago }; over.prepend(box); Sound.hush(); Sound.alarm(true);
  }
  if (a.note) hands.alarm.note.textContent = a.note;
}
function beat() {
  const now = performance.now(); over.hidden = !hands.asking.size && !hands.alarm;
  for (const a of hands.asking.values()) a.left.textContent = `Gone in ${seconds(a.until - now)} s`;
  if (hands.alarm) hands.alarm.ago.textContent = `${span(Math.floor((now - hands.alarm.since) / 1000))} ago`;
  if (s.screen === 'drawers') went();
}
setInterval(beat, 500);
function pressedList() {
  const all = hands.done, total = all.reduce((n, [, , , times]) => n + times, 0), presses = (n) => `${n} ${n === 1 ? 'press' : 'presses'}`; quietLine.hidden = small.hidden = !total; if (!total) { hands.list = false; return; }
  const [name, words] = all.reduce((a, b) => b[2] >= a[2] ? b : a), toggle = make('button', { type: 'button', className: 'small', textContent: hands.list ? 'Hide' : 'Show' }); toggle.onclick = () => { hands.list = !hands.list; Sound.play('relay', .4); pressedList(); };
  small.textContent = `Pressed: ${total}`;
  const people = hands.list ? [...new Set(all.map((done) => done[4]).reverse())].map((id) => {
    const own = all.filter((done) => done[4] === id).reverse(), who = own[0][0], has = may(who).some((right) => right !== 'off'), back = make('button', { type: 'button', className: 'small take', textContent: has ? 'Take control back' : 'Control taken back', disabled: !has, title: 'Turns everything off that they may do in your game' });
    back.onclick = () => { back.disabled = true; hands.wanted.delete(who); Sound.play('release', .8); tell('mine', { id }); };
    return make('div', { className: 'one' }, make('div', { className: 'top' }, make('b', { textContent: who }), make('span', { textContent: presses(own.reduce((n, [, , , times]) => n + times, 0)) }), back), ...own.map(([, what, at, times]) => make('div', { className: 'did' }, make('time', { textContent: clock(at) }), make('span', { textContent: what }), make('span', { textContent: times > 1 ? `${times} times` : '' }))));
  }) : [], fine = make('button', { type: 'button', className: 'clear', textContent: 'All fine, clear the list' }); fine.onclick = () => { hands.list = false; Sound.play('relay', .6); tell('fine'); };
  const at = quietLine.querySelector('.people')?.scrollTop ?? 0;
  quietLine.replaceChildren(make('div', { className: 'top' }, make('div', {}, make('b', { textContent: `Friends at your controls: ${presses(total)}` }), make('span', { textContent: `Last: ${name}, ${words.toLowerCase()}` })), toggle), ...(hands.list ? [make('div', { className: 'drop' }, make('div', { className: 'people' }, ...people), fine)] : []));
  if (hands.list) quietLine.querySelector('.people').scrollTop = at;
}
heard.pressed = (m) => heard.outside({ text: `${!m.name ? 'You pressed the key for self-destruct once more' : m.asked ? `You did it for ${m.name}: ${m.words}` : `${m.name} pressed: ${m.words}`}. ${m.text}` });
