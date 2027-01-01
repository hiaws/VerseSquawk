'use strict';
// The map: a star system from above, seen at an angle, with everybody who shares their place. The distances are squeezed,
// so that the inner planets have room.
const FLAT = .66;
/// Where a place is: the system, and the last part of its name that the map knows. The game is not strict with capital
/// letters and hyphens, and can say only the beginning, "HUR L1". That counts if there is just one such place.
function spotOf(text) {
  const [first, ...parts] = partsOf(text), system = Object.keys(SYSTEMS).find((name) => same(name) === same(first)), places = SYSTEMS[system];
  if (!places) return null;
  const names = Object.keys(places);
  for (const part of parts.reverse()) {
    const short = same(part), alike = short.length > 3 ? names.filter((known) => same(known).startsWith(short) || part.startsWith(known + ' ')) : [];
    const name = names.find((known) => same(known) === short) ?? (alike.length === 1 ? alike[0] : null);
    if (name) return { system, at: typeof places[name] === 'string' ? places[name] : name };
  }
  return { system, at: null };
}

let drawn = '';
function showMap(people, chosen, choose) {
  const width = Math.max(280, Math.round($('map').clientWidth)), narrow = width < 420, height = narrow ? 330 : Math.round(Math.min(520, width * .6));
  const spots = people.map((who) => ({ who, spot: spotOf(who.place) })), count = {};
  for (const { spot } of spots) if (spot) count[spot.system] = (count[spot.system] ?? 0) + 1;
  const mine = spots.find(({ who }) => who.me)?.spot?.system, system = [chosen, mine, ...Object.keys(count).sort((a, b) => count[b] - count[a]), 'Stanton'].find((name) => Object.hasOwn(SYSTEMS, name ?? ''));
  // Nothing new: leave it, or the lights would start over every second.
  const now = JSON.stringify([width, system, count, people.map((who) => [who.id, who.name, who.place, trouble(who), who.lost])]);
  if (now === drawn) return;
  drawn = now;

  const places = SYSTEMS[system], known = Object.entries(places).filter(([, at]) => typeof at !== 'string'), most = Math.max(...known.map(([, [x, y]]) => Math.hypot(x, y)));
  const wide = width / 2 - (narrow ? 34 : 90), tall = height / 2 - 34, unit = Math.min(wide, tall / FLAT), stretch = wide / unit > 1.5 ? 1.35 : 1;
  const squeeze = (far) => (far / most) ** .55 * unit, xy = ([x, y]) => { const far = Math.hypot(x, y), r = far ? squeeze(far) / far : 0; return [width / 2 + x * r * stretch, height / 2 - y * r * FLAT]; };
  const back = draw('g', { class: 'orbits' }), marks = draw('g', { class: 'places' }), front = draw('g', { class: 'who' }), boxes = [];
  for (const [name, at] of known) {
    const [x, y] = xy(at);
    if (at[2]) back.append(draw('ellipse', { cx: width / 2, cy: height / 2, rx: (squeeze(Math.hypot(at[0], at[1])) * stretch).toFixed(1), ry: (squeeze(Math.hypot(at[0], at[1])) * FLAT).toFixed(1) }));
    marks.append(at[2] ? draw('circle', { cx: x, cy: y, r: 6, class: 'planet' }) : draw('path', { d: `M${x} ${y - 3}l3 3-3 3-3-3z`, class: 'station' }));
    boxes.push([x - 8, y - 8, x + 8, y + 8, at[2] ? 4 : .4]);
  }
  back.append(draw('circle', { cx: width / 2, cy: height / 2, r: 22, class: 'glow' }), draw('circle', { cx: width / 2, cy: height / 2, r: 7, class: 'star' }));
  boxes.push([width / 2 - 12, height / 2 - 12, width / 2 + 12, height / 2 + 12, 4]);

  const at = new Map();
  for (const { who, spot } of spots) if (spot?.system === system && spot.at) at.set(spot.at, [...at.get(spot.at) ?? [], who]);
  const label = (x, y, lines) => {
    // Beside its place, where nothing else is yet.
    const long = Math.max(...lines.map(([text]) => text.length)) * 7.6, high = lines.length * 17;
    const free = [[1, 0], [-1, 0], [1, .5], [-1, .5], [1, -.5], [-1, -.5], [1, 1], [-1, 1], [1, -1], [-1, -1]].map(([side, off]) => { const left = side > 0 ? x + 17 : x - 17 - long, up = y - high / 2 + off * (high + 14); return { side, off, box: [left, up, left + long, up + high] }; })
      .filter(({ box }) => box[0] > 2 && box[2] < width - 2 && box[1] > 2 && box[3] < height - 2), clash = ({ off, box: a }) => boxes.filter((b) => a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3]).reduce((sum, b) => sum + b[4], Math.abs(off) * 4);
    const best = free.sort((a, b) => clash(a) - clash(b))[0]; if (!best) return;
    boxes.push([...best.box, 4]);
    lines.forEach(([text, look], i) => front.append(draw('text', { x: best.side > 0 ? best.box[0] : best.box[2], y: best.box[1] + 13 + i * 17, class: look, 'text-anchor': best.side > 0 ? 'start' : 'end' }, text)));
  };
  const short = (name) => name.length > 17 ? name.slice(0, 16) + '…' : name;
  for (const [name, here] of [...at].sort(([, a], [, b]) => b.length - a.length)) {
    const [x, y] = xy(places[name]), hot = here.some(trouble);
    front.append(draw('circle', { cx: x, cy: y, r: 11, class: hot ? 'wave hot' : 'wave' }), draw('circle', { cx: x, cy: y, r: 11, class: hot ? 'spot hot' : 'spot' }));
    const shown = here.sort((a, b) => !!b.me - !!a.me || !!trouble(b) - !!trouble(a)).slice(0, narrow ? 3 : 5);
    label(x, y, [[name, 'name'], ...shown.map((who) => [short(who.name), who.me ? 'me' : trouble(who) ? 'hot' : who.group || who.friend ? 'mate' : '']), ...(here.length > shown.length ? [[`${here.length - shown.length} more`, '']] : [])]);
  }
  for (const [name, place] of known) if (place[2] && !at.has(name)) label(...xy(place), [[name, 'name quiet']]);

  // Only as high as what is in it.
  const orbit = Math.max(...known.filter(([, place]) => place[2]).map(([, [x, y]]) => squeeze(Math.hypot(x, y)) * FLAT)), from = Math.min(height / 2 - orbit, ...boxes.map((box) => box[1])) - 14, to = Math.max(height / 2 + orbit, ...boxes.map((box) => box[3])) + 10;
  const tabs = Object.keys(SYSTEMS).map((name) => { const e = make('button', 'key', name, count[name] ? make('span', '', String(count[name])) : ''); e.setAttribute('aria-pressed', name === system); e.onclick = () => choose(name); return e; });
  const lost = spots.filter(({ spot, who }) => !who.me && (!spot || spot.system === system && !spot.at)).map(({ who }) => who.name);
  $('map').replaceChildren(make('div', 'systems', ...tabs), draw('svg', { viewBox: `0 ${from.toFixed(0)} ${width} ${(to - from).toFixed(0)}`, role: 'img', 'aria-label': `Map of ${system}` }, back, marks, front), lost.length ? make('p', '', `Exact place not known: ${lost.join(', ')}`) : '');
}
new ResizeObserver(() => { if (!$('map').hidden && last) show(last); }).observe($('all'));
