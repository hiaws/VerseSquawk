'use strict';
// Made-up contacts, to see how a large group looks without one. They have the same form as the answer
// of VerseSquawk's API. No name here belongs to a real player.
function Demo(count) {
  let seed = 7;
  const random = () => { seed = (seed * 16807) % 2147483647; return seed / 2147483647; }, pick = (list) => list[Math.floor(random() * list.length)], chance = (p) => random() < p;
  const WINGS = ['Anchor', 'Badger', 'Comet', 'Dagger', 'Ember', 'Falcon', 'Granite', 'Harbor', 'Indigo', 'Jester', 'Kestrel', 'Lantern', 'Marble', 'Nomad', 'Onyx', 'Piper', 'Quarry', 'Raven', 'Summit', 'Tundra'];
  const SHIPS = [['Aegis Gladius', 1], ['Aegis Redeemer', 4], ['Aegis Sabre', 1], ['Anvil F7C Hornet Mk II', 1], ['Anvil Carrack', 4], ['Anvil Valkyrie', 4], ['Argo RAFT', 2], ['Crusader C2 Hercules', 3], ['Crusader Spirit C1', 2], ['Drake Cutlass Black', 3], ['Drake Corsair', 4], ['Drake Vulture', 1], ['MISC Prospector', 1], ['MISC Freelancer', 3], ['Mirai Guardian', 1], ['Origin 300i', 1], ['Origin 600i', 4], ['RSI Constellation Andromeda', 4], ['RSI Zeus Mk II ES', 3], ['RSI Polaris', 4], ['Esperia Prowler', 2], ['Gatac Railen', 4]];
  const PLACES = ['Stanton > Hurston > Lorville', 'Stanton > Hurston > Everus Harbor', 'Stanton > Crusader > Seraphim Station', 'Stanton > microTech > New Babbage', 'Stanton > ArcCorp > Area18', 'Stanton > Crusader > Yela', 'Pyro > Bloom > Orbituary', 'Pyro > Ruin Station'];
  const clamp = (v) => Math.max(0, Math.min(100, Math.round(v)));
  // A squad has room for 32 with the player. The others are friends elsewhere, and strangers on the shard.
  const squad = Math.min(31, Math.ceil(count * .7)), friends = Math.ceil((count - squad) / 3);
  const people = Array.from({ length: count + 1 }, (_, i) => {
    const me = i === count, home = Math.floor(i / 5) % PLACES.length, [ship, seats] = me ? ['Drake Cutlass Black', 3] : pick(SHIPS), foot = !me && chance(.14), group = i < squad || me, friend = !me && (group ? i % 6 === 3 : i < squad + friends);
    return {
      me, ship, foot, friend, group, lead: i === 0, note: !me && !friend && !group && i % 17 === 0, fight: home === 5 || home === 6, away: 0, down: 0, place: PLACES[home], shares: !chance(.12), id: `${String(i).padStart(3, '0')}xx-demo`, name: me ? 'You' : count > WINGS.length ? `${WINGS[Math.floor(i / 5) % 20]} ${i % 5 + 1 + Math.floor(i / 100) * 5}` : WINGS[i],
      role: seats > 1 && chance(.35) ? pick(['gunner', 'crew']) : 'pilot', hp: 100, hull: chance(.2) ? 60 + random() * 40 : 100, shields: seats > 2 ? [100, 100, 100, 100] : [100, 100], hydrogen: 25 + random() * 75, quantum: 20 + random() * 80, decoys: 8 + Math.floor(random() * 40), noise: Math.floor(random() * 12),
      state: foot ? pick(['on foot', 'EVA']) : pick(['flying', 'flying', 'flying', 'landed', 'quantum travel']), eta: 30 + Math.floor(random() * 300), to: pick(PLACES), alert: null, until: 0, age: 0
    };
  });
  let t = 0;
  function step() {
    t++;
    for (const p of people) {
      p.age = (p.age + 1) % 15; if (chance(.12)) p.age = 0;
      if (p.away) { p.away++; if (p.away > 45 + p.hull) p.away = 0; continue; }
      if (!p.me && chance(.0012)) { p.away = 36; continue; }
      if (p.down) { if (--p.down === 0) { p.hp = 60; p.hull = 100; p.dead = false; } continue; }
      if (p.until && t > p.until) { p.until = 0; p.alert = null; }
      if (!p.me && p.fight && !p.until && chance(.05)) { p.until = t + 6 + Math.floor(random() * 9); p.alert = pick(['incoming fire', 'incoming fire', 'incoming missile', 'taking damage']); }
      if (p.until) {
        p.age = 0; const side = Math.floor(random() * p.shields.length), hit = 12 + random() * 26;
        if (p.foot) p.hp = clamp(p.hp - hit / 2); else if (p.shields[side] > 0) p.shields[side] = clamp(p.shields[side] - hit); else p.hull = clamp(p.hull - hit / 3);
        if (p.hp <= 0 || p.hull <= 2) { p.down = 40; p.dead = chance(.4); p.hp = p.dead ? 0 : 6; p.alert = null; p.until = 0; }
      } else { p.shields = p.shields.map((v) => clamp(v + 5)); if (p.foot && p.hp < 100 && chance(.1)) p.hp = clamp(p.hp + 10); }
      if (p.state === 'quantum travel' && --p.eta <= 0) { p.state = 'flying'; p.place = p.to; }
      else if (p.state === 'flying' && chance(.003)) { p.state = 'quantum travel'; p.eta = 60 + Math.floor(random() * 200); p.to = pick(PLACES); }
      if (p.state === 'flying') p.hydrogen = Math.max(4, p.hydrogen - random() * .15);
    }
  }
  const contact = (p) => {
    const craft = p.foot || p.down ? undefined : { hull: clamp(p.hull), shields: p.shields.map(clamp), hydrogen: clamp(p.hydrogen), quantum: clamp(p.quantum), mode: p.state === 'quantum travel' ? 'NAV' : p.ship.includes('Sabre') ? 'stealth' : 'SCM', decoys: p.decoys, noise: p.noise, warnings: p.hull < 40 ? ['shields', 'power'] : undefined, ...(p.state === 'quantum travel' && p.shares ? { destination: p.to.split(' > ').at(-1), eta_s: Math.ceil(p.eta / 10) * 10 } : {}) };
    // The squad hears how somebody is. Friends elsewhere get handle, ship and place, strangers only the place.
    return {
      id: p.id, name: p.name, callsign: p.name, handle: p.friend ? p.name.replace(' ', '_') : null, ship: craft && (p.group || p.friend) ? p.ship : null, place: p.shares ? p.place : null, status: p.group ? p.down ? p.dead ? 'dead' : 'downed' : p.state : null,
      condition: p.group ? { hp: p.hp, role: craft ? p.role : undefined, alert: p.alert ?? undefined, craft } : null, friend: p.friend, friend_name: p.friend ? p.name.split(' ')[0] : null, group: p.group, lead: p.lead,
      nets: [p.group && 'tacnet', p.friend && 'iff', !p.group && !p.friend && 'stations'].filter(Boolean), age_s: p.away || p.age, lost: p.away > 0, note: p.note ? 'Almost the same callsign as somebody else here' : null
    };
  };
  for (let i = 0; i < 40; i++) step();
  return {
    step,
    answer() { const all = people.map(contact); return { version: 5, demo: true, nets: { tacnet: { server: 'demo', connected: true, on_air: true, silent: 0, away: 0, muted: 0, lead: false }, iff: { server: 'demo', connected: true, on_air: true, silent: 0, away: 0, muted: 0, lead: false }, stations: { server: 'demo', connected: true, on_air: true, silent: 5, away: 0, muted: 1, lead: false } }, me: all.at(-1), contacts: all.slice(0, -1) }; },
    // A part of what /v1/telemetry has, under the same names.
    frame(id) {
      const p = people.find((p) => p.id === id); if (!p) return null; const c = contact(p), k = c.condition?.craft, part = (v) => v / 100;
      return {
        actor: { vitals: { health: { current: c.condition?.hp, max: 100 } }, state: { player_name: c.handle, location: { hierarchy: c.place?.split(' > ').map((display_name) => ({ display_name })) } } },
        vehicle: k && { state: { name: c.ship, health: part(k.hull), shields: { level: part(k.shields.reduce((a, b) => a + b) / k.shields.length), faces: k.shields.map(part) }, flight: { instruments: { hydrogen_fuel: part(k.hydrogen), quantum_fuel: part(k.quantum) } }, master_mode: { mode: k.mode === 'NAV' ? 'VEHICLE_MASTER_MODE_NAVIGATION' : 'VEHICLE_MASTER_MODE_SCM' }, quantum_travel: k.destination && { destination: { display_name: k.destination }, eta_seconds: k.eta_s } } },
        weapons: k && { countermeasures: [{ type: 'COUNTERMEASURE_TYPE_DECOY', amount: k.decoys }, { type: 'COUNTERMEASURE_TYPE_NOISE', amount: k.noise }] },
        transponder: { callsign: c.callsign, handle: c.handle, me: false, friend: c.friend, friend_name: c.friend_name, group: c.group, nets: c.nets, age_s: c.age_s, lost: c.lost, status: c.status, alert: c.condition?.alert }
      };
    }
  };
}
