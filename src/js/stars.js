/* StellarVisor · the sky: StellarHub's starfield (ui/js/shell.js drawStars), with parallax, twinkle, shooting stars and the
   warp streaks of a view change. Redrawn at 25 fps (8 fps when idle) unless something quick happens; a still canvas
   costs the compositor nothing. */
'use strict';
(() => {
const cv = R.$('#stars'), cx = cv.getContext('2d'); let SW = 0, SH_ = 0, DPR = 1;
const S = R.sky = { stars: true, twinkle: true, parallax: true, shooting: true, warp: true, starSpeed: 1, starBright: 1 };
let cleared = false;
const reducedQ = matchMedia('(prefers-reduced-motion: reduce)'); let reduced = reducedQ.matches;
reducedQ.addEventListener('change', () => { reduced = reducedQ.matches; starDirty = true; });
let stars = [];
const star = () => ({ x: Math.random(), y: Math.random(), z: .15 + Math.random() * .85, r: Math.random() * 1.1 + .25, p: Math.random() * 6.28, tw: .4 + Math.random() * 1.4 });
stars = Array.from({ length: 240 }, star);
const shooters = []; let nextShot = performance.now() + 4000;
const warp = R.warp = new R.Spring(0, 70, 13);
const mouse = { x: new R.Spring(0, 40, 12), y: new R.Spring(0, 40, 12) };
const starAlpha = new R.Spring(0, 40, 12); starAlpha.t = 1;
let starDirty = true, starAcc = 0, lastLook = '';
function sizeStars() { DPR = Math.min(1.5, devicePixelRatio || 1); SW = innerWidth; SH_ = innerHeight; cv.width = Math.round(SW * DPR); cv.height = Math.round(SH_ * DPR); starDirty = true; }
sizeStars(); addEventListener('resize', sizeStars);
addEventListener('pointermove', e => { if (!(innerWidth > 0 && innerHeight > 0)) return; mouse.x.t = (e.clientX / innerWidth - .5) * 2; mouse.y.t = (e.clientY / innerHeight - .5) * 2; }, { passive: true });
document.addEventListener('visibilitychange', () => { if (!document.hidden) { starDirty = true; starAcc = 1; } });

/* light mode: StellarHub's daylight sky, drawn on a change only (js: R.skyLook() after the mode or theme changes) */
/* The daylight sky (3.0.0): each light theme draws its own, and only when something changed (size, look, theme, the
   setting fading in or out, mouse depth crossing a whole pixel); otherwise this returns at once and the canvas stays as
   it is: nothing per frame. The panels float over it (their glass lets a little of it through).
   Star chart (Deep space by day): a plotting sheet, a blue-ink grid with a major line every five squares, a ruled border
     with ticks and hour marks, the ecliptic dashed in the accent, and the constellations in ink, each star a dot sized
     by its brightness with a ring of bare paper around it, as printed charts do.
   Dawn (Dusk by day): no grid; the last stars of the night, fading toward the horizon, and the morning star low down.
   Zenith (Eclipse by day): the rings and spokes of a sky dome around the window's centre, a ring of degree ticks, and
     crisp hairline constellations.
   The figures are real constellations, simplified: [x, y, magnitude] in units of the figure, the lines join stars. */
const FIGS = [
  /* Big Dipper: in the free middle of the header band, under the top bar */
  { x: .62, y: .07, min: 68, s: .82, dawn: 1, st: [[0, 0, 1.8], [.05, .55, 2.3], [.75, .75, 2.4], [.85, .35, 3.3], [1.45, .4, 1.8], [1.95, .35, 2.2], [2.5, .7, 1.9]], ln: [[0, 1], [1, 2], [2, 3], [3, 0], [3, 4], [4, 5], [5, 6]] },
  /* Orion: low on the left, beside the dock */
  { x: .07, b: .1, s: .5, st: [[0, 0, .5], [1.25, .15, 1.6], [.45, 1.05, 1.8], [.65, 1, 1.7], [.85, .93, 2.2], [.2, 1.9, 2.1], [1.35, 1.75, .2], [.68, -.45, 3.4]], ln: [[0, 7], [7, 1], [0, 2], [1, 4], [2, 3], [3, 4], [2, 5], [4, 6]] },
  /* Lyra: low, left of the dock */
  { x: .21, b: .092, s: .78, st: [[0, 0, 0], [.32, .3, 4.3], [.62, .38, 4.2], [.55, .98, 3.2], [.25, .9, 3.5]], ln: [[0, 1], [1, 2], [2, 3], [3, 4], [4, 1]] },
  /* Leo: low on the right, beside the dock */
  { x: .755, b: .085, s: .62, st: [[0, 1, 1.4], [.08, .62, 3.5], [.3, .36, 2], [.24, .1, 3.4], [.5, -.05, 3.9], [.66, .12, 3], [1.4, .42, 2.6], [1.45, .86, 3.3], [2.05, .72, 2.1]], ln: [[0, 1], [1, 2], [2, 3], [3, 4], [4, 5], [2, 6], [6, 8], [8, 7], [7, 0], [6, 7]] },
  /* under the glass: Cassiopeia, Cygnus, the Southern Cross */
  { x: .8, y: .3, s: 1, dawn: 1, st: [[0, .2, 2.3], [.5, .75, 2.2], [1, .35, 2.5], [1.45, .8, 2.7], [1.9, .1, 3.4]], ln: [[0, 1], [1, 2], [2, 3], [3, 4]] },
  { x: .26, y: .3, s: 1, dawn: 1, st: [[0, 0, 1.3], [.55, .55, 2.2], [1.45, 1.45, 3.1], [.05, 1, 2.5], [1.05, .05, 2.9]], ln: [[0, 1], [1, 2], [3, 1], [1, 4]] },
  { x: .56, y: .58, s: .9, st: [[0, 0, 1.6], [.1, 1.3, .8], [-.48, .62, 1.3], [.42, .45, 2.8], [.12, .8, 3.6]], ln: [[0, 1], [2, 3]] },
];
let field = null, dayKey = '', sky = null;
const readSky = () => { const cs = getComputedStyle(R.ROOT), g = k => cs.getPropertyValue(k).trim();
  sky = { theme: R.ROOT.dataset.theme || 'deep', ink: g('--sky-ink') || g('--ink') || '#1F2B4A', grid: g('--sky-grid') || 'rgba(52,90,150,.085)', grid2: g('--sky-grid2') || 'rgba(52,90,150,.17)', mark: g('--accent') || '#BE3F2F', font: g('--text') || 'sans-serif' }; };
function makeField() {
  let seed = 11; const rnd = () => (seed = (seed * 16807) % 2147483647) / 2147483647;
  field = Array.from({ length: 90 }, () => [rnd(), rnd(), 3.6 + rnd() * 2]);
}
const magR = m => Math.max(.55, 2.5 - m * .4);
function drawDaylight() {
  if (!field) makeField();
  if (!sky) readSky();
  const par = S.parallax && !reduced ? 1 : 0;
  const ox = Math.round(mouse.x.v * 4 * par), oy = Math.round(mouse.y.v * 3 * par), al = starAlpha.v;
  const key = `${SW}x${SH_}|${DPR}|${ox}|${oy}|${al.toFixed(2)}|${sky.theme}|${sky.ink}|${sky.grid}|${sky.mark}`;
  if (!starDirty && key === dayKey) return;
  starDirty = false; cleared = false; dayKey = key;
  cx.setTransform(DPR, 0, 0, DPR, 0, 0); cx.clearRect(0, 0, SW, SH_); cx.globalAlpha = 1; cx.setLineDash([]);
  const W = SW, H = SH_, hair = 1 / DPR, px = v => (Math.round(v * DPR) + .5) / DPR;  /* one device pixel, on the pixel */
  const u = Math.max(40, Math.min(80, Math.min(W, H) * .07)), theme = sky.theme;
  /* the sheet */
  if (theme === 'deep') {
    const cell = 24, major = cell * 5, x0 = (W / 2) % major, y0 = (H / 2) % major;
    const isMajor = (v, o) => Math.abs(Math.round((v - o) / cell) % 5) === 0;
    cx.lineWidth = hair;
    for (const [col, maj] of [[sky.grid, false], [sky.grid2, true]]) {
      cx.strokeStyle = col; cx.globalAlpha = al; cx.beginPath();
      for (let x = x0 % cell; x < W; x += cell) if (isMajor(x, x0) === maj) { cx.moveTo(px(x), 0); cx.lineTo(px(x), H); }
      for (let y = y0 % cell; y < H; y += cell) if (isMajor(y, y0) === maj) { cx.moveTo(0, px(y)); cx.lineTo(W, px(y)); }
      cx.stroke();
    }
    /* the ruled border: a double line, ticks on every square, longer ones on the majors, the hours along the foot */
    const i1 = 7, i2 = 10, box = i => [px(i), px(i), Math.round((W - 2 * i) * DPR) / DPR, Math.round((H - 2 * i) * DPR) / DPR];
    cx.strokeStyle = sky.ink; cx.globalAlpha = .26 * al; cx.strokeRect(...box(i1));
    cx.globalAlpha = .14 * al; cx.strokeRect(...box(i2));
    cx.globalAlpha = .22 * al; cx.beginPath();
    for (let x = x0 % cell; x < W; x += cell) { if (x < i2 + 2 || x > W - i2 - 2) continue; const l = isMajor(x, x0) ? 6 : 3; cx.moveTo(px(x), i2); cx.lineTo(px(x), i2 + l); cx.moveTo(px(x), H - i2); cx.lineTo(px(x), H - i2 - l); }
    for (let y = y0 % cell; y < H; y += cell) { if (y < i2 + 2 || y > H - i2 - 2) continue; const l = isMajor(y, y0) ? 6 : 3; cx.moveTo(i2, px(y)); cx.lineTo(i2 + l, px(y)); cx.moveTo(W - i2, px(y)); cx.lineTo(W - i2 - l, px(y)); }
    cx.stroke();
    /* right ascension grows to the east, which is to the left on a sky chart: 12h on the middle line */
    cx.fillStyle = sky.ink; cx.globalAlpha = .42 * al; cx.font = `500 9.5px ${sky.font}`; cx.textAlign = 'left'; cx.textBaseline = 'alphabetic';
    for (let x = x0; x < W - 60; x += major) if (x > 60) cx.fillText(`${((12 - Math.round((x - W / 2) / major)) % 24 + 24) % 24}h`, x + 3, H - i2 - 5);
    /* the ecliptic: high over the header's free middle, low beside the dock */
    cx.strokeStyle = sky.mark; cx.globalAlpha = .34 * al; cx.lineWidth = 1; cx.setLineDash([6, 5]);
    cx.beginPath(); for (let x = 0; x <= W + 8; x += 8) { const y = H * (.52 - .4 * Math.cos(2 * Math.PI * (x / W - .6))); x ? cx.lineTo(x, y) : cx.moveTo(x, y); } cx.stroke();
    cx.setLineDash([]);
  } else if (theme === 'eclipse') {
    /* the dome seen from below: the zenith in the middle, a ring every 15 degrees down to the horizon, a spoke every 30 */
    const c0 = W / 2, c1 = H * .5, R = Math.hypot(W / 2, H / 2) * 1.02, n = 6;
    cx.lineWidth = hair; cx.globalAlpha = al;
    cx.strokeStyle = sky.grid; cx.beginPath();
    for (let k = 1; k <= n; k++) { const r = R * k / n; cx.moveTo(c0 + r, c1); cx.arc(c0, c1, r, 0, 6.2832); }
    for (let a = 0; a < 12; a++) { const t = a * Math.PI / 6, r0 = R / n; cx.moveTo(c0 + Math.cos(t) * r0, c1 + Math.sin(t) * r0); cx.lineTo(c0 + Math.cos(t) * R, c1 + Math.sin(t) * R); }
    cx.stroke();
    /* degree ticks on the 30 degree ring, every 5 degrees of azimuth, longer every 30 */
    const rt = R * 4 / n; cx.strokeStyle = sky.grid2; cx.beginPath();
    for (let d = 0; d < 360; d += 5) { const t = d * Math.PI / 180, l = d % 30 ? 4 : 9; cx.moveTo(c0 + Math.cos(t) * rt, c1 + Math.sin(t) * rt); cx.lineTo(c0 + Math.cos(t) * (rt + l), c1 + Math.sin(t) * (rt + l)); }
    cx.stroke();
    /* the zenith itself: a small cross */
    cx.globalAlpha = .3 * al; cx.strokeStyle = sky.ink; cx.beginPath(); cx.moveTo(c0 - 5, c1); cx.lineTo(c0 + 5, c1); cx.moveTo(c0, c1 - 5); cx.lineTo(c0, c1 + 5); cx.stroke();
  }
  /* the stars: a field of faint ones, then the figures; Dawn keeps the bright ones high up, fading toward the horizon */
  const dawn = theme === 'dusk', fade = y => dawn ? Math.max(0, 1 - y / (H * .72)) ** 1.4 : 1;
  const lineA = theme === 'deep' ? .3 : dawn ? .2 : .26, dotA = theme === 'deep' ? .62 : dawn ? .5 : .66, ring = theme === 'deep' ? 2.2 : 1.4;
  cx.fillStyle = cx.strokeStyle = sky.ink; cx.lineCap = 'round'; cx.lineJoin = 'round';
  for (const [fx, fy, m] of field) {
    const x = fx * W - ox * .5, y = fy * H - oy * .5, a = fade(y) * al * (dawn ? .45 : .34);
    if (a < .01) continue;
    cx.globalAlpha = a; cx.beginPath(); cx.arc(x, y, magR(m), 0, 6.2832); cx.fill();
  }
  for (const f of FIGS) {
    if (dawn && !f.dawn) continue;
    const s = u * f.s, low = f.b != null, top = low ? H * (1 - f.b) : Math.max(f.min || 0, H * f.y), bx = W * f.x - ox, by = top - oy;
    const P = f.st.map(([x, y, m]) => [bx + x * s, by + y * s, m]);
    const k = fade(by + s);
    if (k < .02) continue;
    cx.lineWidth = theme === 'deep' ? .85 : .75; cx.globalAlpha = lineA * k * al;
    cx.beginPath(); for (const [i, j] of f.ln) { cx.moveTo(P[i][0], P[i][1]); cx.lineTo(P[j][0], P[j][1]); } cx.stroke();
    /* a ring of bare sky around each star, where the lines stop */
    cx.globalCompositeOperation = 'destination-out'; cx.globalAlpha = 1;
    for (const [x, y, m] of P) { cx.beginPath(); cx.arc(x, y, magR(m) + ring, 0, 6.2832); cx.fill(); }
    cx.globalCompositeOperation = 'source-over'; cx.globalAlpha = dotA * k * al;
    for (const [x, y, m] of P) { cx.beginPath(); cx.arc(x, y, magR(m), 0, 6.2832); cx.fill(); }
  }
  if (dawn) {
    /* the morning star, low in the east: a warm glow, a white core in a fine ring and four rays, the long ones upright */
    const x = W * .135 - ox, y = H - Math.min(96, H * .1) - oy, g = cx.createRadialGradient(x, y, 0, x, y, 30);
    g.addColorStop(0, 'rgba(255,246,236,1)'); g.addColorStop(.3, 'rgba(255,226,196,.55)'); g.addColorStop(1, 'rgba(255,226,196,0)');
    cx.globalAlpha = al; cx.fillStyle = g; cx.beginPath(); cx.arc(x, y, 30, 0, 6.2832); cx.fill();
    cx.strokeStyle = sky.ink; cx.globalAlpha = .34 * al; cx.lineWidth = .8;
    cx.beginPath(); cx.moveTo(x - 9, y); cx.lineTo(x + 9, y); cx.moveTo(x, y - 14); cx.lineTo(x, y + 14); cx.stroke();
    cx.fillStyle = '#FFFFFF'; cx.globalAlpha = al; cx.beginPath(); cx.arc(x, y, 3, 0, 6.2832); cx.fill();
    cx.globalAlpha = .55 * al; cx.lineWidth = .9; cx.beginPath(); cx.arc(x, y, 3, 0, 6.2832); cx.stroke();
  }
  cx.globalAlpha = 1;
}
R.skyLook = () => { sky = null; starDirty = true; dayKey = ''; };

R.tickers.add((dt, t) => {
  R.animating = false;
  if (!(innerWidth > 0 && innerHeight > 0)) { starDirty = true; return; }
  if (innerWidth !== SW || innerHeight !== SH_ || Math.min(1.5, devicePixelRatio || 1) !== DPR) sizeStars();  /* also a monitor with another scale */
  starAlpha.t = S.stars ? 1 : 0;
  mouse.x.step(dt); mouse.y.step(dt); warp.step(dt); starAlpha.step(dt);
  /* stars off: the sky fades out, is cleared once, and nothing is drawn until they come back */
  if (starAlpha.v < .01 && !S.stars) { if (!cleared) { cx.setTransform(DPR, 0, 0, DPR, 0, 0); cx.clearRect(0, 0, SW, SH_); cleared = true; } return; }
  cleared = false;
  if (R.ROOT.dataset.mode === 'light') { drawDaylight(); return; }
  dayKey = '';
  const moving = !reduced, par = S.parallax && moving ? 1 : 0;
  /* the warp streaks of a view change: never with reduced motion (the spring jumps, so they flashed at full length),
     at Minimum or with lighter effects (R.sky.warp, from Settings) */
  const w = moving && S.warp !== false ? warp.v : 0;
  const fast = Math.abs(w) > .02 || (par && (!mouse.x.idle || !mouse.y.idle)) || shooters.length > 0 || starAlpha.v < .99;
  starAcc += dt; if (t > nextShot && S.shooting && moving) starDirty = true;
  /* a setting changed (Settings > Background, Animation): drawn again even when the sky is otherwise still */
  const look = `${S.count}|${S.starBright}|${S.starSpeed}|${S.twinkle}|${S.parallax}`; if (look !== lastLook) { lastLook = look; starDirty = true; }
  /* no drift and no twinkle (Minimum, a drift speed of 0, reduced motion): the stars stand still, so the canvas is
     drawn only when something changes; redrawing it 25 times a second made the glass above it blur again for nothing */
  if (!starDirty && !fast && !(moving && (S.starSpeed > 0 || S.twinkle))) { starAcc = 0; return; }
  /* nothing touched for a while: the sky holds still (a shooting star still crosses it now and then); every redraw
     would also make the glass panels above it blur again, which is what costs when nothing happens */
  /* a shooting star about to start counts as moving too, so the loop does not sleep on its first streak */
  R.animating = fast || (t > nextShot && S.shooting && moving);
  if (!starDirty && !fast && R.isIdle()) return;
  if (!starDirty && starAcc < (fast ? 0 : .04)) return;
  const d = Math.min(starAcc, .25); starAcc = 0; starDirty = false;
  cx.setTransform(DPR, 0, 0, DPR, 0, 0); cx.clearRect(0, 0, SW, SH_);
  const drift = moving ? d * .004 * S.starSpeed : 0, bright = S.starBright;
  const cxs = SW / 2, cys = SH_ * .52;
  /* shooting stars */
  if (S.shooting && moving && t > nextShot) {
    nextShot = t + 7000 + Math.random() * 11000;
    const a = .35 + Math.random() * .35, sp = 900 + Math.random() * 500;
    shooters.push({ x: Math.random() * SW * .8 + SW * .1, y: Math.random() * SH_ * .35, vx: Math.cos(a) * sp * (Math.random() < .5 ? -1 : 1), vy: Math.sin(a) * sp, life: 0, max: .7 + Math.random() * .4 });
  }
  for (let i = shooters.length - 1; i >= 0; i--) {
    const sh = shooters[i]; sh.life += d; sh.x += sh.vx * d; sh.y += sh.vy * d;
    const k = sh.life / sh.max; if (k >= 1) { shooters.splice(i, 1); continue; }
    const fade = Math.sin(k * Math.PI), tail = .12;
    const g = cx.createLinearGradient(sh.x, sh.y, sh.x - sh.vx * tail, sh.y - sh.vy * tail);
    g.addColorStop(0, `rgba(230,242,255,${.9 * fade * starAlpha.v})`); g.addColorStop(1, 'rgba(230,242,255,0)');
    cx.globalAlpha = 1; cx.strokeStyle = g; cx.lineWidth = 1.4; cx.beginPath(); cx.moveTo(sh.x, sh.y); cx.lineTo(sh.x - sh.vx * tail, sh.y - sh.vy * tail); cx.stroke();
  }
  const warping = Math.abs(w) > .02, tw0 = t / 1000, twk = moving && S.twinkle;
  const bk = warping ? null : {};
  /* Settings > Background > Number of stars: the field grows or shrinks to it */
  { const want = Math.max(0, Math.min(900, Math.round(S.count ?? 240))); if (stars.length !== want) { if (stars.length < want) while (stars.length < want) stars.push(star()); else stars.length = want; starDirty = true; } }
  for (const s of stars) {
    s.x -= drift * s.z; if (!(s.x >= 0)) s.x = Number.isFinite(s.x) ? s.x + 1 : Math.random();
    const x = s.x * SW - mouse.x.v * 22 * s.z * par, y = s.y * SH_ - mouse.y.v * 16 * s.z * par;
    const tw = twk ? (.65 + .35 * Math.sin(tw0 * s.tw + s.p)) : .8;
    const al = Math.min(1, (.25 + .6 * s.z) * tw * starAlpha.v * bright);
    if (warping) {
      cx.globalAlpha = al;
      const dx = x - cxs, dy = y - cys, len = w * s.z * .22;
      cx.strokeStyle = s.z > .7 ? '#cfe6ff' : '#9fb6d8'; cx.lineWidth = s.r; cx.beginPath(); cx.moveTo(x, y); cx.lineTo(x + dx * len, y + dy * len); cx.stroke();
    } else {
      /* grouped by (colour, opacity level): the style is set ~30 times, not once per star */
      const key = (s.z > .75 ? 16 : 0) + Math.round(al * 15), r = s.r * s.z + .2;
      (bk[key] || (bk[key] = [])).push(x, y, r);
    }
  }
  if (bk) for (const k in bk) {
    cx.globalAlpha = (k & 15) / 15; cx.fillStyle = k >= 16 ? '#e6f2ff' : '#a9bddc'; const a = bk[k];
    for (let i = 0; i < a.length; i += 3) { const x = a[i], y = a[i + 1], r = a[i + 2];
      if (r < 1.05) cx.fillRect(x - r, y - r, r * 2, r * 2); else { cx.beginPath(); cx.arc(x, y, r, 0, 6.283); cx.fill(); } }
  }
  cx.globalAlpha = 1;
});
})();
