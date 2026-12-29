{
const BYTES = 658;
// Invented data only: nobody's recording.
const M = (net, m) => receive({ net, ...m }), at = new Date('2026-12-28T20:14:00').getTime();
const cond = (hp, role, craft, alert) => ({ hp, role, alert, craft });
const craft = (hull, shields, hydrogen, quantum, mode, more) => ({ hull, shields, hydrogen, quantum, mode, ...more });
size('wide');
// The page has had its start from the program by now, so it knows the nets and the list of values.
for (const one of all) one.server = 'https://squawk.example.org'; s.monitor = true; screen('console'); $('boot').hidden = true;
receive({ is: 'friends', possible: true, names: ['Juno'], gives: [null], code: '' });
modules.tacnet.choice.place = true;
M('tacnet', { is: 'terms', id: 1, terms: [], server: 'https://squawk.example.org', callsign: 'Ada', starts: true });
const mine = { callsign: 'Ada', ship: 'Aegis Redeemer', place: 'Stanton > Crusader > Orison', status: 'flying', condition: cond(100, 'pilot', craft(94, [88, 91, 90, 85], 72, 60, 'SCM', { decoys: 24, noise: 4 })) };
receive({ is: 'now', class: 'AEGS_Redeemer', ship: 'Aegis Redeemer', signal: true, game: true, nets: { tacnet: { all: mine } } });
s.phase = 'linking'; M('tacnet', { is: 'ready' });
M('tacnet', { is: 'door', code: 'K7M2Q-83TF', invite: 'x', closed: false }); s.phase = 'linking';
M('tacnet', { is: 'entered' });
const sent = (number, changed, all) => M('tacnet', { is: 'sent', number, time: at + [0, 0, 4, 19][number] * 1000, text: 'Ada, Aegis Redeemer, flying', all, friends: { handle: 'Ada_Example' }, changed, bytes: BYTES });
sent(1, true, mine);
const later = structuredClone(mine); later.condition.craft.shields = [71, 91, 90, 85]; sent(2, true, later); sent(3, false, later);
receive({ is: 'contacts', nets: { tacnet: { on_air: true, silent: 0, away: 0 } }, contacts: [
  { id: 'a', name: 'Juno', callsign: 'Juno', friend: true, friend_name: 'Juno', group: true, nets: ['tacnet'], age_s: 1, ship: 'Drake Cutlass Black', status: 'flying', place: 'Stanton > Crusader > Orison', condition: cond(87, 'pilot', craft(82, [64, 70], 55, 48, 'SCM')) },
  { id: 'b', name: 'Moth', callsign: 'Moth', friend: false, group: true, nets: ['tacnet'], age_s: 0, ship: 'Aegis Redeemer', status: 'flying', place: 'Stanton > Crusader > Orison', condition: cond(100, 'gunner', craft(94, [71, 91, 90, 85], 72, 60, 'SCM')) }] });
for (const li of document.querySelectorAll('#rows li')) if (li.children[1].textContent === '--') li.firstChild.textContent = '20:14:00';
s.hit = s.surge = s.wipe = 0; s.power = 1; s.gain = 1; s.since = performance.now() - 41000; s.code = true; show();
}
