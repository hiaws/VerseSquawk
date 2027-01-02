// The languages of the window. English stands in the code and is the key. All others are in lang/XX.js:
//   WORDS.de = { 'Invite {0} to {1}': 'Lade {0} in {1} ein', ... }   what the window says
//   SAYS.de  = { '{0} leads the squad now.': '...', ... }            what the program says, which always speaks English
// A text without a translation stays English. What players have typed is never looked up.
// 'You||page': what is after || only tells two meanings of the same English word apart, and is never shown.
const LANGS = { en: 'English', de: 'Deutsch' }, WORDS = {}, SAYS = {}; let lang = 'en';
const plainly = (key) => key.split('||')[0], filled = (text, values) => text.replace(/\{(\d)\}/g, (all, i) => values[i] ?? all);
// tr`Invite ${name}` or tr('Close'). The key of the first is 'Invite {0}'.
function tr(text, ...values) {
  const key = typeof text === 'string' ? text : text.reduce((all, part, i) => `${all}{${i - 1}}${part}`), own = WORDS[lang]?.[key];
  if (own === undefined && lang !== 'en') tr.missing.add(key); return filled(own ?? plainly(key), values);
}
tr.missing = new Set();
// For lists that are made before the language is known: word('Close') there, and tr(...) where it is shown.
const word = (text) => text;
// many(n, '{0} friend', '{0} friends', ...): {0} is the number, {1} and so on are the rest.
const many = (n, one, more, ...values) => tr(n === 1 ? one : more, n, ...values);
const num = (n, digits = 0) => n.toLocaleString(lang, { minimumFractionDigits: digits, maximumFractionDigits: digits, useGrouping: false });
// A text with elements in it, each where this language wants it: ...woven(tr('{0} invites you'), element). Give tr() no values then.
const woven = (text, ...nodes) => text.split(/\{(\d)\}/).map((part, i) => i % 2 ? nodes[part] : part).filter((part) => part !== '');
// What the program says: a whole text, one with something in it, or several sentences of which each is known.
// In a translation, {0:t} is a part that is a text of the program itself, such as a place in a sentence.
const PATTERNS = {};
function said(text) {
  if (!text || !SAYS[lang]) return text ?? '';
  const one = said.one(text); if (one !== undefined) return one;
  const all = text.split(/(?<=[.!?]) (?=\p{Lu})/u).map(said.one); if (all.length > 1 && all.every((part) => part !== undefined)) return all.join(' ');
  said.missing.add(text); return text;
}
said.missing = new Set();
said.one = (text) => {
  const all = SAYS[lang]; if (Object.hasOwn(all, text)) return all[text];
  PATTERNS[lang] ??= Object.keys(all).filter((key) => /\{\d\}/.test(key)).sort((a, b) => b.length - a.length).map((key) => {
    const order = []; return [new RegExp('^' + key.split(/(\{\d\})/).map((part) => /^\{\d\}$/.test(part) ? (order.push(part[1]), '(.+?)') : part.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')).join('') + '$', 's'), order, all[key]];
  });
  for (const [is, order, to] of PATTERNS[lang]) { const found = is.exec(text); if (found) { const values = []; order.forEach((at, i) => values[at] = found[i + 1]); return to.replace(/\{(\d)(:t)?\}/g, (_, i, more) => more ? said(values[i]) : values[i] ?? ''); } }
};
// What stands in the page itself: each text and each title, label and placeholder, with the English that it had.
const STILL = [], MARKED = ['title', 'aria-label', 'placeholder'];
function still() {
  const walk = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  for (let node; (node = walk.nextNode());) { const text = node.data.trim(); if (/\p{L}{2}/u.test(text)) { node.data = node.data.replace(text, () => plainly(text)); STILL.push({ node, text, shown: node.data }); } }
  for (const e of document.body.querySelectorAll(MARKED.map((name) => `[${name}]`).join())) for (const name of MARKED) if (e.hasAttribute(name)) STILL.push({ node: e, name, text: e.getAttribute(name), shown: e.getAttribute(name) });
}
// What the window has written over since then is its own matter.
function translate() {
  for (const one of STILL) {
    if ((one.name ? one.node.getAttribute(one.name) : one.node.data) !== one.shown) continue;
    const to = WORDS[lang]?.[one.text] ?? plainly(one.text); one.shown = one.name ? to : one.node.data.replace(one.node.data.trim(), () => to); if (one.name) one.node.setAttribute(one.name, one.shown); else one.node.data = one.shown;
  }
}
// AFRESH: what each file made only once and has to make again in another language.
const AFRESH = [];
function speak(to, tellIt = true) {
  const next = LANGS[to] ? to : 'en'; if (next !== lang) { lang = next; document.documentElement.lang = lang; translate(); for (const again of AFRESH) again(); render(); }
  write($('tongue').firstElementChild, lang.toUpperCase()); for (const b of $('tongues').children) b.ariaChecked = b.lang === lang; if (tellIt) tell('lang', { lang });
}
function tongues(open) { const at = $('tongue').getBoundingClientRect(); $('tongues').style.left = at.left + 'px'; $('tongues').hidden = !open; $('tongue').ariaExpanded = open; if (open) $('tongues').querySelector('[aria-checked=true]')?.focus(); }
function languages() {
  still();
  $('tongues').replaceChildren(...Object.entries(LANGS).map(([key, name]) => { const b = make('button', { type: 'button', className: 'key', lang: key, role: 'menuitemradio', onclick: () => { Sound.play('relay', .5); speak(key); tongues(false); $('tongue').focus(); } }, make('b', { textContent: key.toUpperCase() }), name); return b; }));
  $('tongue').onclick = () => tongues($('tongues').hidden); speak('en', false);
  addEventListener('pointerdown', (e) => { if (!$('tongues').hidden && !e.target.closest('#tongues, #tongue')) tongues(false); });
  addEventListener('keydown', (e) => {
    if ($('tongues').hidden) return; const all = [...$('tongues').children], at = all.indexOf(document.activeElement), by = { ArrowDown: 1, ArrowUp: -1 }[e.key];
    if (e.key === 'Escape') { e.stopImmediatePropagation(); tongues(false); $('tongue').focus(); } else if (by) { e.preventDefault(); all.at((at + by) % all.length).focus(); }
  }, true);
}
