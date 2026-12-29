// The picture of the window in the README: run this in the page of a build for development while its uplink is on
// for a squad and strangers. Invented data only: nobody's recording.
{
const person = (name, net, place, more) => ({ id: name, name, callsign: name, friend: net === 'iff', friend_name: net === 'iff' ? name : null,
  group: net === 'tacnet', nets: [net], place, ship: null, status: null, handle: null, lead: false, lost: false, note: null, age_s: 2, condition: null, ...more });
const hull = (percent, alert) => ({ condition: { hp: 100, alert, craft: { hull: percent, shields: [percent] } } });
hear.contacts = hear.now = () => {}; // nothing real from here on
s.friends = ['Kestrel', 'Rook'];
s.contacts = [
  person('Kestrel', 'iff', 'Stanton > Crusader > Yela', hull(96)), person('Rook', 'iff', 'Stanton > ArcCorp > Area18', { condition: { hp: 100 } }),
  person('Brandt', 'tacnet', 'Stanton > Crusader > Yela', hull(31, 'incoming missile')), person('Juno', 'tacnet', 'Stanton > Crusader > Grim HEX', hull(88)),
  person('Halvorsen', 'tacnet', 'Stanton > Crusader > Yela', { lost: true, age_s: 94 }),
  person('Moth', 'stations', 'Stanton > Crusader > Port Olisar'), person('Tarn', 'stations', null),
];
s.now.mine = { ...s.now.mine, handle: 'Ada_Example', ship: 'Cutlass Black', status: 'flying', place: 'Stanton > Crusader > Yela' };
Object.assign(cols.iff, { state: 'live', due: true, given: { ...cols.iff.want }, heard: { ...cols.iff.want } });
s.said = ''; s.toldAt = performance.now(); render();
}
