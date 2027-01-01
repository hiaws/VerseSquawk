'use strict';
// The picture of yourself: your ship as a hologram on a turning table, with the sides of its shield around it. On foot,
// your heartbeat. It turns slowly, so 16 pictures a second are
// enough, and it draws none while nobody can see it.
const holograms = new Map([['', PLAIN_HOLOGRAM]]);
/// Called by the files in `ships`.
function hologram(id, drawing) { holograms.set(id, drawing); }
const SC = { holo: (id, level, drawing) => hologram(id, drawing) };

const stage = { me: null, id: null, since: 0, still: false, colours: {} };
/// Who stands on it. Says whether there is anything to see.
function setStage(me) {
  const id = me?.ship ? drawingOf(me.ship) : null;
  if (id && !holograms.has(id) && stage.id !== id) { const file = document.createElement('script'); file.src = `ships/${id}.js`; file.onload = () => { stage.since = performance.now(); file.remove(); paintStage(); }; document.head.append(file); }
  if (id !== stage.id) stage.since = performance.now();
  Object.assign(stage, { me, id });
  paintStage();
  return id != null || me?.condition?.hp != null;
}
function colourStage() {
  const root = getComputedStyle(document.documentElement);
  for (const name of ['accent', 'ink', 'bad']) stage.colours[name] = root.getPropertyValue('--' + name).trim();
  paintStage();
}

function paintStage(now = performance.now()) {
  const canvas = $('stage'), scale = Math.min(devicePixelRatio || 1, 2), width = canvas.clientWidth, height = canvas.clientHeight;
  if (!width || !stage.me) return;
  if (canvas.width !== Math.round(width * scale) || canvas.height !== Math.round(height * scale)) [canvas.width, canvas.height] = [Math.round(width * scale), Math.round(height * scale)];
  const g = canvas.getContext('2d');
  g.setTransform(scale, 0, 0, scale, 0, 0); g.clearRect(0, 0, width, height); g.lineJoin = g.lineCap = 'round';
  (stage.id == null ? heartbeat : table)(g, width, height, now);
  g.globalAlpha = 1;
}

/// A drawing with lines of its own for every angle, so that nothing shows through the hull. `data` holds them packed: for each
/// angle the outlines, then the lines inside; for each line the number of points twice (and one more if it carries on the outline
/// before it), then x, y and z of each point as steps from the one before. With `mirror`, half a turn is enough.
function unpack(drawing) {
  const bytes = atob(drawing.data), last = [0, 0, 0], angles = []; let at = 0;
  const number = () => { let n = 0, shift = 0, byte; do { byte = bytes.charCodeAt(at++); n |= (byte & 127) << shift; shift += 7; } while (byte > 127); return n; };
  const line = () => { const head = number(), points = new Float32Array((head >> 1) * 3); for (let i = 0; i < points.length; i++) { const n = number(); points[i] = last[i % 3] += n & 1 ? -(n + 1) / 2 : n / 2; } return { points, on: head & 1 }; };
  for (let n = drawing.mirror ? drawing.steps / 2 + 1 : drawing.steps; n--;) angles.push([0, 1].map(() => Array.from({ length: number() }, line)));
  drawing.angles = Array.from({ length: drawing.steps }, (_, n) => drawing.mirror && n > drawing.steps / 2 ? { parts: angles[drawing.steps - n], flip: -1 } : { parts: angles[n], flip: 1 });
  delete drawing.data;
}
/// A drawing with one set of lines for all angles. Everything shows through.
function measure(drawing) {
  let round = 1, low = 0, high = 0;
  for (const line of drawing.lines) for (let i = 0; i < line.length; i += 3) { round = Math.max(round, Math.hypot(line[i], line[i + 1])); low = Math.min(low, line[i + 2]); high = Math.max(high, line[i + 2]); }
  const parts = [drawing.lines.map((line) => ({ points: line.map((n) => n * 500 / round) })), []], pitch = 30, eye = 1600;
  Object.assign(drawing, { angles: [{ parts, flip: 1 }], pitch, eye, low: low * 500 / round - 20, box: [520, high * 500 / round + 240, 330] });
}

function table(g, width, height, now) {
  const { accent, bad } = stage.colours, { condition } = stage.me, hull = condition?.craft?.hull, ship = holograms.get(stage.id);
  if (!ship) return;
  if (!ship.angles) (ship.data ? unpack : measure)(ship);
  // x is right, y is the nose, z is up. At 0 degrees the nose points at you.
  const RAD = Math.PI / 180, turn = stage.still ? 38 : now / 80 % 360, sin = Math.sin(turn * RAD), cos = Math.cos(turn * RAD), up = Math.cos(ship.pitch * RAD), down = Math.sin(ship.pitch * RAD), { eye, low } = ship;
  const flat = (radius) => [radius * eye / Math.sqrt((eye - low * down) ** 2 - (radius * up) ** 2), (radius * down - low * up) * eye / (eye - radius * up - low * down), (radius * down + low * up) * eye / (eye + radius * up - low * down)];
  const SHIELD = 590, [wide, bottom, back] = flat(SHIELD), top = Math.max(ship.box[1], back), under = Math.max(ship.box[2], bottom);
  const k = Math.min((width - 10) / 2 / Math.max(wide, ship.box[0]), (height - 10) / (top + under)), x0 = width / 2, y0 = height / 2 + (top - under) / 2 * k;
  const spot = (x, y, z) => { const near = (x * sin + y * cos) * up + z * down, size = eye / (eye - near) * k; return [x0 + (y * sin - x * cos) * size, y0 - (z * up - (x * sin + y * cos) * down) * size, near]; };
  const arc = (radius, from, to) => { const steps = Math.max(2, Math.ceil((to - from) * 12)); g.beginPath(); for (let i = 0; i <= steps; i++) { const a = from + (to - from) * i / steps; g.lineTo(...spot(Math.sin(a) * radius, Math.cos(a) * radius, low).slice(0, 2)); } };

  // The table with its marks, and the shield around it.
  g.strokeStyle = g.fillStyle = accent; g.lineWidth = 1; arc(500, 0, 2 * Math.PI); g.globalAlpha = .05; g.fill(); g.globalAlpha = .3; g.stroke();
  g.globalAlpha = .35; g.beginPath();
  for (let i = 0; i < 24; i++) { const a = i * Math.PI / 12, from = i % 6 ? 482 : 450; g.moveTo(...spot(Math.sin(a) * 500, Math.cos(a) * 500, low).slice(0, 2)); g.lineTo(...spot(Math.sin(a) * from, Math.cos(a) * from, low).slice(0, 2)); }
  g.stroke();
  for (const { middle, half, value } of sidesOf(condition?.craft?.shields ?? [])) {
    g.lineWidth = 3; g.strokeStyle = accent; g.globalAlpha = .16; arc(SHIELD, middle - half, middle + half); g.stroke();
    if (value > 0) { g.strokeStyle = value < 35 ? bad : accent; arc(SHIELD, middle - half * value / 100, middle + half * value / 100); g.globalAlpha = .22; g.lineWidth = 7; g.stroke(); g.globalAlpha = 1; g.lineWidth = 2.5; g.stroke(); }
  }

  // The ship. Between two angles, one fades into the next. A new ship is built up from below.
  const built = stage.still ? 1 : Math.min(1, (now - stage.since) / 1500), edge = height * (1 - built), alarm = trouble(stage.me) && !stage.still ? .72 + .28 * Math.cos(now / 260) : 1, colour = hull < 35 ? bad : accent, thin = width < 200 ? .8 : 1.1;
  const { angles } = ship, step = turn / 360 * angles.length, first = Math.floor(step) % angles.length, part = step - Math.floor(step), blend = angles.length > 1 ? part * part * (3 - 2 * part) : 0, layers = [];
  for (const [{ parts, flip }, strength] of [[angles[first], 1 - blend], [angles[(first + 1) % angles.length], blend]]) {
    if (strength < .03) continue;
    const body = new Path2D(), lines = [0, 1].map(() => [0, 1, 2].map(() => new Path2D()));
    parts.forEach((part, inside) => { for (const { points, on } of part) {
      const path = []; let near = 0;
      for (let i = 0; i < points.length; i += 3) { const at = spot(points[i] * flip, points[i + 1], points[i + 2]); path.push(at); near += at[2] / points.length * 3; }
      const into = lines[inside][near > 130 ? 2 : near > -130 ? 1 : 0];
      path.forEach(([x, y], i) => { into[i ? 'lineTo' : 'moveTo'](x, y); if (!inside && !ship.lines) body[i || on ? 'lineTo' : 'moveTo'](x, y); });
    } });
    layers.push({ strength, body, lines });
  }
  g.save(); g.beginPath(); g.rect(0, edge, width, height); g.clip();
  g.globalCompositeOperation = 'destination-out'; for (const { strength, body } of layers) { g.globalAlpha = strength; g.fill(body, 'evenodd'); }
  g.globalCompositeOperation = 'source-over'; g.strokeStyle = g.fillStyle = colour;
  for (const { strength, body, lines: [outline, inner] } of layers) {
    g.globalAlpha = strength * .13; g.fill(body, 'evenodd');
    // What is near is bright, what is far is dim.
    for (let i = 0; i < 3; i++) {
      g.globalAlpha = strength * .12 * alarm; g.lineWidth = 4.5; g.stroke(outline[i]);
      g.globalAlpha = strength * [.6, .85, 1][i] * alarm; g.lineWidth = thin * 1.25; g.stroke(outline[i]);
      g.globalAlpha = strength * [.35, .55, .8][i] * alarm; g.lineWidth = thin * .85; g.stroke(inner[i]);
    }
  }
  g.restore();
  if (built < 1) { g.globalAlpha = .8 * (1 - built); g.fillStyle = accent; g.fillRect(x0 - 500 * k, edge, 1000 * k, 1.5); }
}

function heartbeat(g, width, height, now) {
  const hp = stage.me.condition?.hp ?? 100, down = stage.me.status === 'downed', dead = stage.me.status === 'dead' || hp <= 0 && !down, { accent, bad } = stage.colours, middle = height * .56, beat = width / (hp < 35 ? 3.6 : 2.4);
  const wave = (x) => { const t = (x % beat) / beat, bump = (at, wide, high) => high * Math.exp(-(((t - at) / wide) ** 2)); return dead ? 0 : (down ? .3 : 1) * (bump(.3, .035, .13) - bump(.41, .012, .16) + bump(.45, .014, 1) - bump(.49, .014, .3) + bump(.66, .05, .2)); };
  g.strokeStyle = accent; g.lineWidth = 1; g.globalAlpha = .1; g.beginPath();
  for (let x = .5; x < width; x += 14) { g.moveTo(x, 0); g.lineTo(x, height); } for (let y = .5; y < height; y += 14) { g.moveTo(0, y); g.lineTo(width, y); } g.stroke();
  // The light runs to the right, and what it leaves behind fades.
  const head = stage.still ? width : now / 1000 * width / 3.2 % width, STEPS = 24;
  g.strokeStyle = hp < 35 || down ? bad : accent;
  for (let step = 0; step < STEPS; step++) {
    const old = step / STEPS; g.globalAlpha = stage.still ? .9 : (1 - old) ** 1.4; g.lineWidth = 2;
    const right = head - old * width, left = right - width / STEPS; g.beginPath(); let pen = false, before = 0;
    for (let x = left; x <= right + .5; x += 1.5) { const at = (x + width) % width; if (at < before) pen = false; before = at; g[pen ? 'lineTo' : 'moveTo'](at, middle - wave(at) * height * .42); pen = true; }
    g.stroke();
  }
  if (!stage.still) { g.globalAlpha = 1; g.fillStyle = g.strokeStyle; g.beginPath(); g.arc(head, middle - wave(head) * height * .42, 3, 0, 7); g.fill(); }
}

let painted = 0;
requestAnimationFrame(function next(now) {
  requestAnimationFrame(next);
  if (now - painted < 60 || stage.still || !stage.me || document.hidden) return;
  painted = now;
  if ($('stage').offsetParent && $('stage').getBoundingClientRect().bottom > 0) paintStage(now);
});
