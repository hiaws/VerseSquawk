'use strict';
// The ships, seen from above. Drawings of the real ones may lie in the folder `ships`, see the guide: shapes.js with all of
// them from above, and one file for each hologram. Without them, everybody flies the same plain ship.
const SHIPS = {};
const PLAIN = 'M512 40l34 92 22 250 86 92 288 210v84l-262-58-84 14-14 154 96 66v40l-136-24-30 24-30-24-136 24v-40l96-66-14-154-84-14-262 58v-84l288-210 86-92 22-250z';
const PLAIN_HOLOGRAM = { lines: [
  [0, 480, 0, -48, 300, 14, -70, 60, 26, -90, -300, 30, -60, -420, 26, 60, -420, 26, 90, -300, 30, 70, 60, 26, 48, 300, 14, 0, 480, 0], [0, 480, 0, -44, 280, -26, -76, -60, -44, -60, -420, -20, 60, -420, -20, 76, -60, -44, 44, 280, -26, 0, 480, 0],
  [-70, 60, 26, -430, -230, -6, -430, -310, -6, -90, -260, 28], [70, 60, 26, 430, -230, -6, 430, -310, -6, 90, -260, 28], [-430, -230, -6, -430, -90, -8], [430, -230, -6, 430, -90, -8], [-250, -84, 8, -250, -285, 8], [250, -84, 8, 250, -285, 8],
  [-74, -250, 30, -150, -430, 160, -140, -480, 160, -70, -410, 28], [74, -250, 30, 150, -430, 160, 140, -480, 160, 70, -410, 28],
  [-30, 270, 22, -34, 140, 70, 34, 140, 70, 30, 270, 22, -30, 270, 22], [-34, 140, 70, -30, -40, 58, 30, -40, 58, 34, 140, 70], [-30, -40, 58, -40, -300, 34], [30, -40, 58, 40, -300, 34],
  [-60, -420, 26, -60, -420, -20], [60, -420, 26, 60, -420, -20], [-44, -420, 16, -44, -420, -10, -10, -420, -10, -10, -420, 16, -44, -420, 16], [44, -420, 16, 44, -420, -10, 10, -420, -10, 10, -420, 16, 44, -420, 16]
] };

const found = new Map();
/// The drawing for a name such as "Drake Cutlass Black". A special edition has a longer name than its ship.
function drawingOf(ship) {
  if (!ship) return '';
  if (found.size > 500) found.clear();
  if (!found.has(ship)) {
    const words = ship.normalize('NFD').replace(/[\u0300-\u036f]/g, '').toLowerCase().split(/[^a-z0-9]+/).filter(Boolean);
    let id = '';
    for (let n = words.length; n > 1 && !id; n--) { const part = words.slice(0, n).join('-'); if (Object.hasOwn(SHIPS, part)) id = part; }
    found.set(ship, id);
  }
  return found.get(ship);
}

let drains = 0;
/// A ship from above, for an SVG with a grid of 1024. It empties from the nose on, like a glass.
function silhouette(ship, full = 100) {
  const id = `drain-${drains++}`, at = `${100 - full}%`;
  return [
    draw('linearGradient', { id, x1: 0, x2: 0, y1: 0, y2: 1 }, draw('stop', { offset: at, class: 'empty' }), draw('stop', { offset: at, class: 'full' })),
    draw('path', { class: 'shape', fill: `url(#${id})`, 'fill-rule': 'evenodd', d: SHIPS[drawingOf(ship)] ?? PLAIN })
  ];
}
const sign = (name, look = '') => draw('svg', { viewBox: '0 0 24 24', class: `sign ${look}`, 'aria-hidden': 'true' }, draw('path', { d: SYMBOLS[name] ?? SYMBOLS.warning }));
