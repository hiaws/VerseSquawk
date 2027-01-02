// Goes through the window and looks for texts that stay as they are when the language changes. `mark` puts every translated
// text into brackets, so what has none was forgotten. In a real language it looks for what does not fit instead. Gives back { where: [texts] }.
async function walk(stop = 120, to = 'xx') {
  LANGS.xx = 'Test'; WORDS.xx = new Proxy({}, { get: (_, key) => `⟦${key}⟧` }); const real = said; said = Object.assign((text) => lang === 'xx' && text ? `⟦${text}⟧` : real(text), real);
  const wait = (ms) => new Promise((done) => setTimeout(done, ms)), out = {}, names = () => new Set(['Verseband', 'EN', 'DE', 'XX', 'English', 'Deutsch', 'Test', s.callsign, s.handle, ...places().flatMap((one) => [one.name, one.address, bare(one.address)]),
    ...s.contacts.flatMap((m) => [m.name, m.callsign, m.handle, m.ship, m.friend_name, near(m.place)]), ...s.friends, ...s.recent.map((one) => one.name), s.now?.ship, near(s.now?.place), ...(s.now?.place ?? '').split(' > '), ...[...s.folk.values()].flatMap((one) => [one.name, one.ship]), 'Stanton System', 'Stanton', 'Alpha', 'Bravo', 'Charlie', 'Delta', 'Echo', 'Foxtrot', 'Golf', 'Hotel', 'India', 'Juliett'].filter(Boolean));
  // How far it sticks out of what it is in.
  const out_ = (e) => e.getBoundingClientRect().right - e.parentElement.getBoundingClientRect().right;
  const tight = (where) => {
    const found = [...document.querySelectorAll('button, .cap, h2, h3, h4, label, .tag')].filter((e) => e.checkVisibility?.() && e.clientWidth && getComputedStyle(e).textOverflow !== 'ellipsis' && !e.closest('.list') && Math.max(e.scrollWidth - e.clientWidth, out_(e)) > 1).map((e) => `${e.id || e.className || e.tagName}: ${e.textContent.trim().slice(0, 60)} (${Math.round(Math.max(e.scrollWidth - e.clientWidth, out_(e)))})`);
    if (found.length) out[where] = found;
  };
  const look = (where) => {
    const known = names(), found = new Set(), plain = (t) => { for (const name of [...known].sort((a, b) => b.length - a.length)) t = t.replaceAll(name, ''); return t.replace(/⟦[^⟦⟧]*⟧|⟦|⟧|\b[A-Z0-9]{5}-\S+/g, ''); };
    const all = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    for (let node; (node = all.nextNode());) { const e = node.parentElement; if (!e.checkVisibility?.() || e.closest('code, pre, .code, svg')) continue; if (/\p{L}{3}/u.test(plain(node.data)) && !/[⟦⟧]/.test(node.data)) found.add(node.data.trim()); }
    for (const e of document.querySelectorAll('[title], [aria-label], [placeholder]')) if (e.checkVisibility?.()) for (const name of ['title', 'aria-label', 'placeholder']) { const t = e.getAttribute(name); if (t && /\p{L}{3}/u.test(plain(t)) && !/[⟦⟧]/.test(t)) found.add(`${name}: ${t}`); }
    if (found.size) out[where] = [...found];
  };
  // First in English, so that everything is there, then the other language without anything else.
  const at = async (where, go) => { try { speak('en', false); await go(); render(); await wait(stop); speak(to, false); await wait(stop); if (to === 'xx') look(where); else tight(where); } catch (e) { out[where] = ['ERROR ' + e.message]; } };
  await at('home', () => screen('home'));
  await at('home, open', () => { if ($('rows').hidden) $('fold').click(); });
  await at('home, less', () => $('less').click()); $('less').click();
  for (const net of ['iff', 'tacnet', 'stations']) { await at('menu ' + net, () => document.querySelector(`#lists [data-net=${net}] .who`)?.click()); closeMenu(); }
  await at('status', () => $('mine').click()); closePick();
  await at('volume', () => $('sound').click()); loud(false);
  for (const one of document.querySelectorAll('.sheet')) { await at('sheet ' + one.id, () => one.id === 'duo' ? openDuo(inColumn('stations')[0]?.id, inColumn('stations')[0]?.name) : one.id === 'agree' ? readAll() : sheet(one.id)); sheets(); }
  for (const view of ['all', 'come']) await at('operation, ' + view, () => Operation.go(view));
  for (const key of ['bravo', 'charlie', null]) await at('operation, squad ' + key, () => Operation.go('squad', key));
  await at('advanced', () => screen('people'));
  for (const b of [...document.querySelectorAll('#people .who, #people .bar')].slice(0, 6)) await at('advanced, ' + b.textContent.slice(0, 20), () => b.isConnected && b.click());
  await at('settings', () => screen('settings'));
  for (const b of document.querySelectorAll('#settings nav button:not([data-known])')) { await at('settings, ' + b.textContent.replace(/[⟦⟧]/g, ''), () => b.click()); if (/guide/i.test(b.textContent)) for (const c of document.querySelectorAll('#settings .chips button')) await at('guide, ' + c.textContent.replace(/[⟦⟧]/g, ''), () => c.click()); }
  await at('first', () => setup(true)); await at('another server', () => setup(false, true));
  await at('docked', () => { screen('home'); hear.window?.({ do: 'dock', on: true }); }); hear.window?.({ do: 'dock', on: false });
  said = real; speak('en', false); return out;
}
