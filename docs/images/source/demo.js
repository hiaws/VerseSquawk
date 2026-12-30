// The picture of the window in the README: run this in the page of a build for development while its uplink is on
// for a squad and strangers, and one on another server too. Invented data only: nobody's recording.
{
const person = (name, net, place, more) => ({ id: name, name, callsign: name, friend: net === 'iff', friend_name: net === 'iff' ? name : null,
  group: net === 'tacnet', nets: [net], place, ship: null, status: null, handle: null, lead: false, lost: false, note: null, age_s: 2, condition: null, shard: 'same', near: place ? true : null, distance_gm: null, ...more });
const hull = (percent, alert) => ({ condition: { hp: 100, alert, craft: { hull: percent, shields: [percent] } } });
hear.contacts = hear.now = () => {}; // nothing real from here on
s.friends = ['Kestrel', 'Rook'];
s.contacts = [
  person('Kestrel', 'iff', 'Stanton > Crusader > Yela', hull(96)), person('Rook', 'iff', 'Stanton > ArcCorp > Area18', { near: false, distance_gm: 42.4, condition: { hp: 100 }, intent: { call: 'lfg', activity: 'mining' } }),
  person('Brandt', 'tacnet', 'Stanton > Crusader > Yela', hull(31, 'incoming missile')), person('Juno', 'tacnet', 'Stanton > Crusader > Grim HEX', { ...hull(88), intent: { call: 'can_help', activity: 'medical' } }),
  person('Halvorsen', 'tacnet', 'Stanton > Crusader > Yela', { lost: true, age_s: 94, near: null }),
  person('Moth', 'stations', 'Stanton > Crusader > Port Olisar', { intent: { call: 'lfm', activity: 'heavy_mission' } }), person('Tarn', 'stations', null, { shard: 'different' }),
];
s.now.mine = { ...s.now.mine, handle: 'Ada_Example', ship: 'Cutlass Black', status: 'flying', place: 'Stanton > Crusader > Yela' };
Object.assign(cols.iff, { state: 'live', due: true, given: { ...cols.iff.want }, heard: { ...cols.iff.want } });
s.intent = { call: 'lfm', activity: 'salvage' }; s.said = ''; s.toldAt = performance.now(); render();
set.api.port = 2952; drawApi();
}
