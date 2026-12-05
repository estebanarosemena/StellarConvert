/* StellarConvert · Settings: StellarHub's sheet (stellar.css .sheet: a side panel with its sections on the left) and its
   sections (shell.js "settings"): Appearance, Language, Background, Animation, Sound, then what is StellarConvert's own
   (Conversion, General, Data, Shortcuts, Updates, About), the same as StellarVisor's. Saved in R.settings (local storage); applied at start and on every change. */
'use strict';
(() => {
const { $, $$, esc, ic, anim, assemble, EASE, toast, t } = R;
const S = R.settings;
const DEF = {
  mode: 'dark', theme: 'deep', accent: '#FF7A66', accent2: '#9ED6FF', zoom: 'auto', density: 'comfortable', corners: 'mid', panelAlpha: 1.75,
  stars: true, starCount: 240, starSpeed: 1, starBright: 1, twinkle: true, shooting: true, nebula: 1,
  intensity: 'max', animSpeed: 1, parallax: true, lite: false,
  sounds: true, volume: .7, soundUi: true, soundAlerts: true, soundTasks: true, soundSystem: true,
  keepWindow: true,
  workers: 'auto', outWhere: 'beside', outFolder: '', afterDone: 'nothing', quality: 88, videoPreset: 'balanced', audioBitrate: 'auto',
  keepHistory: true, clearDone: false,
  autoUpdate: true, autoUpdateFeatures: true, skipVersion: '',
};
/* a value saved by an older version, or damaged, falls back to its default instead of breaking the sheet */
const VALID = { mode: ['dark', 'light', 'system'], theme: ['deep', 'dusk', 'eclipse'], zoom: ['auto', '0.8', '0.9', '1', '1.1', '1.15', '1.25', '1.4'],
  corners: ['soft', 'mid', 'sharp'], density: ['comfortable', 'compact'], intensity: ['max', 'normal', 'min'],
  workers: ['auto', '1', '2', '3', '4', '6', '8'], outWhere: ['beside', 'folder'], afterDone: ['nothing', 'reveal'], videoPreset: ['small', 'balanced', 'quality'],
  audioBitrate: ['auto', '128', '192', '256', '320'] };
const RANGE = { panelAlpha: [1, 2], starCount: [0, 900], starSpeed: [0, 4], starBright: [.2, 2], nebula: [0, 2], animSpeed: [.5, 2], volume: [0, 1], quality: [10, 100] };
for (const k in DEF) {
  const v = S[k], d = DEF[k], rg = RANGE[k];
  const ok = typeof v === typeof d && (!rg || (v >= rg[0] && v <= rg[1])) && (!/^accent/.test(k) || /^#[0-9a-f]{6}$/i.test(v)) && (!VALID[k] || VALID[k].includes(v));
  if (!ok) S[k] = d;
}
/* the colour pairs are StellarHub's */
const ACCENTS = [['#FF7A66', '#9ED6FF', t('Coral and ice')], ['#9ED6FF', '#FF9E7A', t('Ice and coral')], ['#F4C26B', '#8FD3E8', t('Amber')], ['#7FE0B4', '#FFB08A', t('Mint')], ['#FF8FB1', '#A6E3FF', t('Pink')], ['#C9D4E8', '#FF7A66', t('Silver')]];
const ZOOMS = [['0.8', '80 %'], ['0.9', '90 %'], ['1', '100 %'], ['1.1', '110 %'], ['1.15', '115 %'], ['1.25', '125 %'], ['1.4', '140 %']];
/* Themes: each one has a dark and a light version with a name of its own (StellarHub's core.js themeName) */
const THEMES = { deep: [t('Deep space'), t('Star chart')], dusk: [t('Dusk'), t('Dawn')], eclipse: [t('Eclipse'), t('Zenith')] };

/* ---------- applying ---------- */
/* in light mode the accents are drawn deeper so text on them and in them keeps its contrast (StellarHub's SH.tone) */
const TONED = { '#FF7A66': '#BE3F2F', '#9ED6FF': '#0E71A7' };
const tone = hex => TONED[hex.toUpperCase()] || (() => { const n = parseInt(hex.slice(1), 16), k = .58; const c = [n >> 16, (n >> 8) & 255, n & 255].map(v => Math.round(v * k)); return `#${c.map(v => v.toString(16).padStart(2, '0')).join('')}`; })();
const sysLight = matchMedia('(prefers-color-scheme: light)');
const modeNow = () => S.mode === 'system' ? (sysLight.matches ? 'light' : 'dark') : S.mode;
sysLight.addEventListener('change', () => { if (S.mode === 'system') apply(); });
/* animation: StellarHub's intensity factors over the speed; lighter effects bring Maximum down to Normal */
const FACT = { max: 1, normal: .72, min: .3 }, ORBIT = { max: 1, normal: .55, min: 0 };
const reducedQ = matchMedia('(prefers-reduced-motion: reduce)');
const effInt = () => (S.lite && S.intensity === 'max' ? 'normal' : S.intensity);
/* the system's reduced motion wins over both: transitions near instant (R.motion for the script's, --f for the CSS's) */
R.motion = () => (reducedQ.matches ? .05 : FACT[effInt()] / (S.animSpeed || 1));
reducedQ.addEventListener('change', () => apply());
function apply() {
  const r = R.ROOT, light = modeNow() === 'light', int = effInt();
  const look = `${light}|${S.accent}|${S.theme}`;
  if (r.dataset.mode !== (light ? 'light' : 'dark')) r.dataset.mode = light ? 'light' : 'dark';
  r.dataset.theme = S.theme;
  if (apply.look !== look) { apply.look = look; if (R.skyLook) requestAnimationFrame(R.skyLook); }
  r.style.setProperty('--accent', light ? tone(S.accent) : S.accent); r.style.setProperty('--accent2', light ? tone(S.accent2) : S.accent2);
  r.style.setProperty('--brand', S.accent); r.style.setProperty('--brand2', S.accent2);
  r.style.setProperty('--f', String(R.motion()));
  r.style.setProperty('--pa', String(S.panelAlpha)); r.style.setProperty('--neb', String(S.nebula)); r.dataset.neb = S.nebula > 1 ? 'hi' : 'lo';
  /* with reduced motion what loops for ever (skeletons, spinners, the update window's glint) rests as at Minimum: a
     loop timed by --f would otherwise run several times faster */
  r.dataset.corners = S.corners; r.dataset.density = S.density; r.dataset.int = reducedQ.matches ? 'min' : int;
  if (S.lite) r.dataset.lite = '1'; else delete r.dataset.lite;
  /* the sky as StellarHub's: Normal slows the drift (what its hint promises), Minimum stops it ("the stars stand still"),
     lighter effects drop the twinkle and the mouse depth (a calmer starfield) */
  /* the warp streaks of a view change too, as StellarHub's camera: not at Minimum nor with lighter effects */
  if (R.sky) Object.assign(R.sky, { stars: S.stars, count: S.starCount, starSpeed: S.starSpeed * ORBIT[int], starBright: S.starBright,
    shooting: S.shooting && int !== 'min', twinkle: S.twinkle && int !== 'min' && !S.lite, parallax: S.parallax && int !== 'min' && !S.lite,
    warp: int !== 'min' && !S.lite });
  R.sound.volume();
  applyZoom();
}
/* sounds by group, as StellarHub's (SOUND_CAT): interface, notifications, tasks, system */
const SOUND_GROUP = {
  click: 'soundUi', hover: 'soundUi', hover_soft: 'soundUi', tab_switch: 'soundUi', navigate: 'soundUi', dropdown: 'soundUi', palette_open: 'soundUi', focus_move: 'soundUi',
  panel_open: 'soundUi', panel_close: 'soundUi', toggle_on: 'soundUi', toggle_off: 'soundUi', key_type: 'soundUi',
  toast: 'soundAlerts', success: 'soundAlerts', warning: 'soundAlerts', error: 'soundAlerts', unavailable: 'soundAlerts',
  scan_start: 'soundTasks', progress_tick: 'soundTasks', delete: 'soundTasks', undo: 'soundTasks', copy: 'soundTasks', refresh: 'soundTasks',
  app_start: 'soundSystem', app_exit: 'soundSystem', update_installed: 'soundSystem', update_available: 'soundSystem',
};
const rawSound = R.sound;  /* (Play a sample: heard whatever groups are off, it is there to try the volume) */
{
  const grouped = (ev, o) => { const g = SOUND_GROUP[ev]; if (g && S[g] === false) return false; return rawSound(ev, o); };
  Object.assign(grouped, rawSound); R.sound = grouped;
}
const sound = (ev, o) => R.sound(ev, o);

/* Interface size (StellarHub's zoom.js): Automatic picks the largest size that leaves the layouts their room; a size you
   pick is kept unless the window is too small for it. The webview's own zoom, so everything stays sharp. */
const STEPS = [1.4, 1.25, 1.15, 1.1, 1, .9, .8], AUTO = [1.25, 1.15, 1.1, 1, .9, .8];
const COMFORT = [1440, 820], FIT = [1100, 700], MIN = [1000, 640];
const fits = (w, h, z, [W, H]) => w / z >= W - .5 && h / z >= H - .5;
function autoZoom(w, h) {
  for (const z of AUTO) if (z > 1 && fits(w, h, z, COMFORT)) return z;
  if (fits(w, h, 1, FIT)) return 1;
  for (const z of AUTO) if (z < 1 && fits(w, h, z, FIT)) return z;
  return AUTO[AUTO.length - 1];
}
const cappedZoom = (want, w, h) => Math.min(want, STEPS.find(x => x <= want && fits(w, h, x, MIN)) || STEPS[STEPS.length - 1]);
let curZoom = 1;
const WV = window.__TAURI__ && window.__TAURI__.webview && window.__TAURI__.webview.getCurrentWebview ? window.__TAURI__.webview.getCurrentWebview() : null;
function wantedZoom() { const w = innerWidth * curZoom, h = innerHeight * curZoom; return S.zoom === 'auto' ? autoZoom(w, h) : cappedZoom(+S.zoom, w, h); }
function applyZoom() {
  if (!WV) return;
  const z = wantedZoom(); if (Math.abs(z - curZoom) < .001) return;
  curZoom = z; WV.setZoom(z).catch(() => {});
}
let zT = 0; addEventListener('resize', () => { clearTimeout(zT); zT = setTimeout(applyZoom, 200); });

R.applySettings = apply;
apply();
/* another window changed the settings: take its copy, so saving here never puts the old one back */
addEventListener('storage', e => {
  if (e.key !== 'sc.settings' || !e.newValue) return;
  try { Object.assign(R.settings, JSON.parse(e.newValue)); apply(); } catch { return; }
  if (open) repaint();  /* an open sheet shows the new values */
});
function set(k, v) { S[k] = v; R.saveSettings(); apply(); if (R.onSetting) R.onSetting(k, v); }

/* ---------- the sheet ---------- */
Object.assign(R.ICONS, {
  gear: '<circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.7 1.7 0 0 0 .3 1.8l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.7 1.7 0 0 0-1.8-.3 1.7 1.7 0 0 0-1 1.5V21a2 2 0 1 1-4 0v-.1a1.7 1.7 0 0 0-1.1-1.5 1.7 1.7 0 0 0-1.8.3l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.7 1.7 0 0 0 .3-1.8 1.7 1.7 0 0 0-1.5-1H3a2 2 0 1 1 0-4h.1a1.7 1.7 0 0 0 1.5-1.1 1.7 1.7 0 0 0-.3-1.8l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.7 1.7 0 0 0 1.8.3H9a1.7 1.7 0 0 0 1-1.5V3a2 2 0 1 1 4 0v.1a1.7 1.7 0 0 0 1 1.5 1.7 1.7 0 0 0 1.8-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.7 1.7 0 0 0-.3 1.8V9a1.7 1.7 0 0 0 1.5 1H21a2 2 0 1 1 0 4h-.1a1.7 1.7 0 0 0-1.5 1z"/>',
  sparkle: '<path d="M12 3.5 13.8 10.2 20.5 12 13.8 13.8 12 20.5 10.2 13.8 3.5 12 10.2 10.2z"/>',
  globe: '<circle cx="12" cy="12" r="8.5"/><path d="M3.5 12h17M12 3.5c2.5 2.5 3.5 5.5 3.5 8.5s-1 6-3.5 8.5c-2.5-2.5-3.5-5.5-3.5-8.5s1-6 3.5-8.5z"/>',
  palette: '<path d="M12 3.5a8.5 8.5 0 0 0 0 17c1.3 0 1.8-1 1.3-2-.6-1.2.2-2.5 1.6-2.5H17a3.5 3.5 0 0 0 3.5-3.5c0-5-3.8-9-8.5-9z"/><circle cx="7.5" cy="11" r="1"/><circle cx="10" cy="7.5" r="1"/><circle cx="14.5" cy="7.5" r="1"/>',
  play: '<path d="M7 5v14l12-7z"/>',
  speaker: '<path d="M4 9.5h3.5L12 5.5v13l-4.5-4H4z"/><path d="M15.5 9a4 4 0 0 1 0 6M18 6.5a7.5 7.5 0 0 1 0 11"/>',
  keyboard: '<rect x="2.5" y="6" width="19" height="12" rx="2.5"/><path d="M6.5 10h.01M10 10h.01M14 10h.01M17.5 10h.01M7 14h10"/>',
  download: '<path d="M12 4v11m-4.5-4.5L12 15l4.5-4.5"/><path d="M4.5 19.5h15"/>',
});
const SECTIONS = [['look', t('Appearance'), 'palette'], ['language', t('Language'), 'globe'], ['background', t('Background'), 'sparkle'], ['motion', t('Animation'), 'play'],
  ['sound', t('Sound'), 'speaker'], ['convert', t('Conversion'), 'convert'], ['general', t('General'), 'gear'], ['data', t('Data'), 'db'], ['keys', t('Shortcuts'), 'keyboard'], ['updates', t('Updates'), 'download'], ['about', t('About'), 'shield']];
const O = document.createElement('div');
O.className = 'overlay'; O.id = 'setO';
O.innerHTML = `<div class="scrim"></div><div class="sheet" role="dialog" aria-modal="true" aria-label="${esc(t('Settings'))}"><nav id="setNav"><h2>${esc(t('Settings'))}</h2><i class="ind"></i></nav><div class="body" id="setBody"></div><button class="iconbtn x" data-set="close" aria-label="${esc(t('Close'))}">${ic('x')}</button></div>`;
document.body.appendChild(O);
const sheet = $('.sheet', O), nav = $('#setNav'), body = $('#setBody');
nav.insertAdjacentHTML('beforeend', SECTIONS.map(([id, n, i]) => `<button data-sec="${id}">${ic(i)}<span>${n}</span></button>`).join('') + `<span class="ver">StellarConvert ${R.VERSION}</span>`);
let open = false, sec = 'look';

const tog = (k, on) => `<button class="toggle${on ? ' on' : ''}" role="switch" aria-checked="${!!on}" data-tog="${k}"><i></i></button>`;
const seg = (k, opts, v) => `<div class="seg" role="group" data-seg="${k}"><i class="ind"></i>${opts.map(([val, n]) => { const on = String(v) === String(val); return `<button data-v="${val}" class="${on ? 'on' : ''}" aria-pressed="${on}">${n}</button>`; }).join('')}</div>`;
/* a switch or a group of choices is named by its label (its title only, not the line under it), so a screen reader
   says "Twinkle, switch, on" and not just "switch, on" */
let uid = 0;
const named = (label, ctl) => { const id = `sl${++uid}`; return [`<i class="alt" id="${id}">${label}</i>`, ctl.replace(/^(\s*<(?:button|div) class="(?:toggle|seg)[^"]*")/, `$1 aria-labelledby="${id}"`)]; };
const row = (label, sub, ctl) => { const [l, c] = named(label, ctl); return `<div class="set inline"><div class="lbl"><div>${l}${sub ? `<span>${sub}</span>` : ''}</div></div>${c}</div>`; };
const block = (label, sub, ctl) => { const [l, c] = named(label, ctl); return `<div class="set"><div class="lbl"><div>${l}${sub ? `<span>${sub}</span>` : ''}</div></div>${c}</div>`; };
/* a slider: the value beside the label, live while it moves */
const pct = v => `${Math.round(v * 100)} %`;
const RNG_FMT = { quality: v => `${Math.round(v)}`, panelAlpha: v => pct(v - 1), starCount: v => (+v === 0 ? t('none') : R.num(v)), starSpeed: v => `${R.num(v, 1)}×`, starBright: pct, nebula: pct, animSpeed: v => `${R.num(v, 1)}×`, volume: pct };
const rng = (k, label, sub, step) => { const [min, max] = RANGE[k], v = S[k];
  return `<div class="set"><div class="lbl"><div>${label}${sub ? `<span>${sub}</span>` : ''}</div><b class="rv" data-rv="${k}">${RNG_FMT[k](v)}</b></div>
    <input type="range" class="rng" data-rng="${k}" min="${min}" max="${max}" step="${step}" value="${v}" aria-label="${esc(label)}" aria-valuetext="${esc(RNG_FMT[k](v))}" style="--p:${(v - min) / (max - min) * 100}%"></div>`; };
const INT_HINT = { max: t('Everything moves: the stars, the warp between screens and full transitions.'), normal: t('Shorter animations and slower stars.'), min: t('Brief transitions. The stars stand still.') };
/* language: flags drawn as small SVGs (no emoji, which Windows shows as letters), as in StellarHub */
const STAR = (cx, cy, r, rot = 0) => { let d = ''; for (let i = 0; i < 10; i++) { const a = rot - Math.PI / 2 + i * Math.PI / 5, rr = i % 2 ? r * .4 : r; d += (i ? 'L' : 'M') + (cx + rr * Math.cos(a)).toFixed(2) + ' ' + (cy + rr * Math.sin(a)).toFixed(2); } return d + 'Z'; };
const FLAGS = {
  en: () => { let s = ''; for (let i = 0; i < 7; i++) s += `<rect y="${(i * 20 / 7).toFixed(2)}" width="30" height="${(20 / 7).toFixed(2)}" fill="${i % 2 ? '#fff' : '#B22234'}"/>`;
    s += '<rect width="13" height="11.43" fill="#3C3B6E"/>'; for (let r = 0; r < 4; r++) for (let c = 0; c < 5; c++) s += `<circle cx="${1.6 + c * 2.45}" cy="${1.6 + r * 2.7}" r=".55" fill="#fff"/>`; return s; },
  es: () => '<rect width="30" height="20" fill="#AA151B"/><rect y="5" width="30" height="10" fill="#F1BF00"/>',
  pt: () => '<rect width="30" height="20" fill="#009C3B"/><path d="M3 10 15 2.6 27 10 15 17.4Z" fill="#FFDF00"/><circle cx="15" cy="10" r="4.6" fill="#002776"/><path d="M10.6 8.9c3-.9 6.2-.6 8.9.8" stroke="#fff" stroke-width=".9" fill="none"/>',
  it: () => '<rect width="10" height="20" fill="#009246"/><rect x="10" width="10" height="20" fill="#fff"/><rect x="20" width="10" height="20" fill="#CE2B37"/>',
  fr: () => '<rect width="10" height="20" fill="#0055A4"/><rect x="10" width="10" height="20" fill="#fff"/><rect x="20" width="10" height="20" fill="#EF4135"/>',
  zh: () => `<rect width="30" height="20" fill="#EE1C25"/><path d="${STAR(5.5, 5.5, 3.2)}" fill="#FFDE00"/>${[[11, 2.2, .6], [13, 4.4, 1.2], [13, 7.4, .2], [11, 9.4, .9]].map(([x, y, r]) => `<path d="${STAR(x, y, 1.05, r)}" fill="#FFDE00"/>`).join('')}`,
  ja: () => '<rect width="30" height="20" fill="#fff"/><circle cx="15" cy="10" r="6" fill="#BC002D"/>',
  ru: () => '<rect width="30" height="20" fill="#fff"/><rect y="6.67" width="30" height="6.67" fill="#0039A6"/><rect y="13.33" width="30" height="6.67" fill="#D52B1E"/>',
};
const flag = code => code === 'auto' ? `<span class="flag auto">${ic('globe')}</span>` : `<span class="flag"><svg viewBox="0 0 30 20" aria-hidden="true">${FLAGS[code]()}</svg></span>`;
function langPicker() {
  const L = R.i18n, cur = L.pref || 'auto';
  const sys = L.LANGS.find(l => l[0] === L.systemLang()) || L.LANGS[0];
  const tiles = [['auto', t('Automatic'), t('Same as the system: {lang}', { lang: sys[1] })], ...L.LANGS.map(([c, own, eng]) => [c, own, t(eng)])];
  return `<div class="langs">${tiles.map(([c, a, b]) => `<button class="lang${c === cur ? ' on' : ''}" data-lang="${c}" aria-pressed="${c === cur}">${flag(c)}<span><b>${esc(a)}</b><small>${esc(b)}</small></span>${ic('check')}</button>`).join('')}</div>`;
}
const zoomNote = () => (!R.preview ? t('Now: {pct}%', { pct: Math.round(curZoom * 100) }) : t('In the app; the preview keeps the browser size.'));
const KEYS = () => [['Ctrl K', t('Search formats, files and actions')], ['Ctrl O', t('Add files')], ['Ctrl Shift O', t('Add a folder')], ['Ctrl Enter', t('Convert')],
  ['Ctrl A', t('Select every file in the list')], ['Delete', t('Remove the selected files from the list')], ['Ctrl 1 / 2 / 3', t('Convert, Formats, History')],
  ['Ctrl B', t('Hide or show the left panel')], ['Ctrl ,', t('Settings')], ['Esc', t('Close a menu, the search or a dialog')]];
/* the About section's links (README.md, License and credits) */
const LINKS = { github: 'https://github.com/estebanarosemena/StellarConvert', ffmpeg: 'https://ffmpeg.org', builds: 'https://github.com/BtbN/FFmpeg-Builds', freesound: 'https://freesound.org/people/unfa/sounds/565131/', jcsounds: 'https://opengameart.org/content/jc-sounds-ui-utility-pack-vol-1' };
function page(id) {
  const custom = !ACCENTS.some(([a, b]) => S.accent === a && S.accent2 === b);
  const both = th => `<i class="thsw" data-th="${th}"></i><span class="dm-only">${THEMES[th][0]}</span><span class="lm-only">${THEMES[th][1]}</span>`;
  if (id === 'look') return `<div class="sec"><h3>${t('Appearance')}</h3><p>${t('How StellarConvert looks: the same colors and shapes as StellarHub.')}</p>
    ${block(t('Mode'), t('Match the system follows its light or dark setting, and changes with it.'), seg('mode', [['system', t('Match the system')], ['light', t('Light')], ['dark', t('Dark')]], S.mode))}
    ${block(t('Theme'), `<span class="dm-only">${t('Each theme has a light and a dark version. In light mode they are {a}, {b} and {c}.', { a: THEMES.deep[1], b: THEMES.dusk[1], c: THEMES.eclipse[1] })}</span><span class="lm-only">${t('Each theme has a light and a dark version. In dark mode they are {a}, {b} and {c}.', { a: THEMES.deep[0], b: THEMES.dusk[0], c: THEMES.eclipse[0] })}</span>`,
      seg('theme', [['deep', both('deep')], ['dusk', both('dusk')], ['eclipse', both('eclipse')]], S.theme))}
    ${block(t('Colors'), `<span class="lm-only">${t('In light mode, colors are drawn a little deeper so text stays easy to read.')}</span>`, `<div class="sw-row">${ACCENTS.map(([a, b, n]) => `<button class="swatch${S.accent === a && S.accent2 === b ? ' on' : ''}" aria-pressed="${S.accent === a && S.accent2 === b}" style="--s:${a};--s2:${b}" data-acc="${a}|${b}" aria-label="${esc(n)}" title="${esc(n)}"></button>`).join('')}
      <button class="swatch custom${custom ? ' on' : ''}" aria-pressed="${custom}" data-set="custom" style="--s:${S.accent};--s2:${S.accent2}" aria-label="${esc(t('Custom colors'))}" title="${esc(t('Custom colors'))}"><span>${ic('plus')}</span></button></div>
      <div class="cpick-row" id="cpickRow"${custom ? '' : ' hidden'}><span>${t('Primary')}</span><input type="color" data-color="accent" value="${S.accent}" aria-label="${esc(t('Primary color'))}"><span>${t('Secondary')}</span><input type="color" data-color="accent2" value="${S.accent2}" aria-label="${esc(t('Secondary color'))}"></div>`)}
    ${block(t('Interface size'), `${t('Automatic picks the one that best fits your screen.')}<span class="zn">${zoomNote()}</span>`, seg('zoom', [['auto', t('Automatic')], ...ZOOMS], S.zoom))}
    ${block(t('Density'), '', seg('density', [['comfortable', t('Comfortable')], ['compact', t('Compact')]], S.density))}
    ${block(t('Corners'), '', seg('corners', [['soft', t('Very round')], ['mid', t('Round')], ['sharp', t('Square')]], S.corners))}
    ${rng('panelAlpha', t('Solid panels'), t('Raise it so the stars show less behind the panels.'), .05)}</div>`;
  if (id === 'language') return `<div class="sec"><h3>${t('Language')}</h3><p>${t('The whole app. Changing it reloads the window.')}</p><div class="set">${langPicker()}</div></div>`;
  if (id === 'background') return `<div class="sec"><h3>${t('Background')}</h3><p>${t('The space behind everything.')}</p>
    <p class="set-note lm-only">${t('Light mode uses a calm daylight sky. The moving stars come back in dark mode.')}</p>
    ${row(`<i class="alt dm-only">${t('Stardust')}</i><i class="alt lm-only">${t('Constellations')}</i>`, `<span class="dm-only">${t('The animated background.')}</span><span class="lm-only">${t('Star figures and chart lines on the daylight sky.')}</span>`, tog('stars', S.stars))}
    <div class="dm-only">
    ${rng('starCount', t('Number of stars'), '', 10)}
    ${rng('starSpeed', t('Drift speed'), t('How fast they move.'), .1)}
    ${rng('starBright', t('Brightness'), '', .05)}
    ${row(t('Twinkle'), t('The stars twinkle softly.'), tog('twinkle', S.twinkle))}
    ${row(t('Shooting stars'), t('Every now and then one goes by.'), tog('shooting', S.shooting))}
    </div>
    ${rng('nebula', t('Nebula'), t('The colored glow in the corners.'), .05)}</div>`;
  if (id === 'motion') return `<div class="sec"><h3>${t('Animation')}</h3><p>${t('How much the interface moves.')}</p>
    ${block(t('Intensity'), '', `${seg('intensity', [['max', t('Maximum')], ['normal', t('Normal')], ['min', t('Minimum')]], S.intensity)}<div class="hint" id="intHint">${INT_HINT[S.intensity]}</div>`)}
    ${rng('animSpeed', t('Speed'), t('Lower means slower, more cinematic animations.'), .1)}
    ${row(t('Mouse depth'), t('The stars shift slightly as you move the mouse.'), tog('parallax', S.parallax))}
    ${row(t('Lighter effects'), t('Simpler effects and a calmer starfield, so it stays smooth and uses less of the graphics chip.'), tog('lite', S.lite))}</div>`;
  if (id === 'sound') return `<div class="sec"><h3>${t('Sound')}</h3><p>${t('Short, quiet sounds that confirm what you do.')}</p>
    ${row(t('Sounds'), t('Turn every sound on or off.'), tog('sounds', S.sounds))}
    ${rng('volume', t('Volume'), '', .05)}
    ${row(t('Interface'), t('Clicks, tabs, menus, panels and switches.'), tog('soundUi', S.soundUi))}
    ${row(t('Notifications'), t('Messages, warnings and errors.'), tog('soundAlerts', S.soundAlerts))}
    ${row(t('Tasks'), t('Saving, deleting, undoing and copying.'), tog('soundTasks', S.soundTasks))}
    ${row(t('System'), t('Opening StellarConvert, finished conversions and its updates.'), tog('soundSystem', S.soundSystem))}
    ${row(t('Play a sample'), t('Hear how loud they are.'), `<button class="btn sec" data-set="sample">${ic('speaker')}${t('Play a sample')}</button>`)}</div>`;
  if (id === 'convert') { const cores = navigator.hardwareConcurrency || 4, auto = Math.max(2, Math.min(4, Math.floor(cores / 2)));
    return `<div class="sec"><h3>${t('Conversion')}</h3><p>${t('Where the new files go and how they are made. The originals are never changed.')}</p>
    ${block(t('Where the new files go'), t('Next to each original, or all in one folder. A file that is already there is never replaced: the new one gets a number.'), seg('outWhere', [['beside', t('Next to the original')], ['folder', t('In a folder')]], S.outWhere))}
    <div class="set inline" id="outFolderRow"${S.outWhere === 'folder' ? '' : ' hidden'}><div class="lbl"><div>${t('Folder')}<span id="outFolderName">${S.outFolder ? esc(S.outFolder) : t('None chosen yet')}</span></div></div><button class="btn sec" data-set="outfolder">${ic('folder')}${t('Choose')}</button></div>
    ${block(t('Conversions at the same time'), t('Automatic uses half of your processor: {n} here. Sound and video always go one at a time, because FFmpeg already uses every core.', { n: auto }), seg('workers', [['auto', t('Automatic')], ['1', '1'], ['2', '2'], ['3', '3'], ['4', '4'], ['6', '6'], ['8', '8']], S.workers))}
    ${rng('quality', t('Quality of JPEG and WebP pictures'), t('Higher keeps more detail and makes bigger files. 88 is hard to tell from the original.'), 1)}
    ${block(t('Video'), t('Smaller files, or a picture closer to the original. Balanced suits almost everything.'), seg('videoPreset', [['small', t('Smaller')], ['balanced', t('Balanced')], ['quality', t('Best quality')]], S.videoPreset))}
    ${block(t('Sound bit rate'), t('For MP3, AAC, Ogg and Opus. Automatic follows the quality of each format.'), seg('audioBitrate', [['auto', t('Automatic')], ['128', '128 kbps'], ['192', '192 kbps'], ['256', '256 kbps'], ['320', '320 kbps']], S.audioBitrate))}
    ${block(t('When a conversion finishes'), '', seg('afterDone', [['nothing', t('Stay here')], ['reveal', t('Show the file in its folder')]], S.afterDone))}
    ${row(t('Clear finished files'), t('Files leave the list once they are converted.'), tog('clearDone', S.clearDone))}
    ${row(t('Keep a history'), t('The History page lists what you converted, so you can find it again. Only on this computer.'), tog('keepHistory', S.keepHistory))}
    <h4 class="set-h">FFmpeg</h4>
    <div class="ff-state" id="ffState"></div></div>`; }
  if (id === 'general') return `<div class="sec"><h3>${t('General')}</h3><p>${t('How the app behaves.')}</p>
    ${row(t('Remember the window'), t('The window opens the size and in the place you left it.'), tog('keepWindow', S.keepWindow))}
    <p class="set-note">${!R.preview && /Windows/.test(navigator.userAgent) ? t('Right click on files in Explorer and choose Convert with StellarConvert to bring them here. The installer adds it; the portable program does not.') : t('Files dropped on the window, or opened with StellarConvert, join the list.')}</p></div>`;
  if (id === 'data') return `<div class="sec"><h3>${t('Data')}</h3><p>${t('StellarConvert has no account and sends nothing: your files are converted on this computer. This is everything it keeps.')}</p>
    ${row(t('Export settings'), t('A .json file to take them to another computer.'), `<button class="btn sec" data-set="export">${ic('share')}${t('Export')}</button>`)}
    ${row(t('Import settings'), t('From a file you exported before.'), `<button class="btn sec" data-set="import">${ic('download')}${t('Import')}</button>`)}
    ${row(t('History'), t('The list of what you converted (names, folders and formats). The files themselves stay where they are.'), `<button class="btn sec" data-set="recent">${t('Clear')}</button>`)}
    ${row(t('Reset settings'), t('Puts the settings back the way they came. Your history is kept.'), `<button class="btn danger" data-set="reset">${t('Reset')}</button>`)}
    <p class="set-note">${t('StellarConvert only connects to GitHub: to check for its own updates and, if you ask for it, to download FFmpeg.')}</p></div>`;
  /* StellarHub's Settings > Updates (js/update.js fills what is waiting) */
  if (id === 'updates') { const U = R.update || {};
    return `<div class="sec"><h3>${t('Updates')}</h3><p>${t('StellarConvert updates itself from its GitHub repository.')}</p>
    ${row(t('Installed version'), `StellarConvert ${esc(R.VERSION)}<i class="alt" id="updCopy">${U.copyNote && U.copyNote() ? ` · ${esc(U.copyNote())}` : ''}</i><small class="su-last" id="updLast">${U.lastNote ? esc(U.lastNote()) : ''}</small>`, `<button class="btn sec" data-set="checkupd">${ic('refresh')}${t('Check now')}</button>`)}
    <div class="su-state" id="updState"></div>
    ${row(t('Check for updates automatically'), t('When the app opens and every few hours. Big versions (like 2.0.0) are announced with a window, and small fixes (like 1.2.3) wait here.'), tog('autoUpdate', S.autoUpdate))}
    ${row(t('Install new features automatically'), t('Versions with new features (like 1.2.0) download in the background and install the next time you open StellarConvert. Turn it off to choose each time.'), tog('autoUpdateFeatures', S.autoUpdateFeatures))}
    ${row(t('Release notes'), t('What changed in each version, on GitHub.'), `<button class="btn sec" data-set="relnotes">${ic('external')}${t('Open in GitHub')}</button>`)}</div>`; }
  if (id === 'keys') return `<div class="sec"><h3>${t('Shortcuts')}</h3><p>${t('To get around without the mouse.')}</p>
    <div class="keys">${KEYS().map(([k, n]) => `<div><kbd>${k}</kbd><span>${n}</span></div>`).join('')}</div></div>`;
  return `<div class="sec"><div class="about-h">${R.mark('aboutMark')}
    <div><h3>StellarConvert</h3><p>${t('Version {v}', { v: R.VERSION })} · ${!R.preview ? t('desktop app') : t('preview')}</p></div></div>
    <p>${t('A very light converter for your files, from the Stellar family: pictures, iPhone photos, PDF, sound, video, documents, tables, archives and subtitles, on your computer and offline.')}</p>
    ${row(t('Created by'), t('Esteban Arosemena and Claude'), '')}
    ${row(t('Source code'), `${t('Free software under the GNU GPLv3 license.')} github.com/estebanarosemena/StellarConvert`, `<button class="btn sec" data-url="${LINKS.github}">${ic('external')}${t('Open in GitHub')}</button>`)}
    ${row(t('Built with'), t('Rust and Tauri, with image-rs, resvg, libwebp, lopdf, pdf.js, calamine, rust_xlsxwriter and zip; file icons from Material Icon Theme (MIT); Unbounded and Onest fonts (OFL).'), '')}
    ${row('FFmpeg', t('Sound and video are converted by FFmpeg (LGPL/GPL), a separate program StellarConvert runs. It is not part of StellarConvert.'), `<button class="btn sec" data-url="${LINKS.ffmpeg}">${ic('external')}ffmpeg.org</button>`)}
    ${row(t('Sounds'), t('Orbital, an original set made for StellarHub (CC0). The soft hover sound is based on “UI hover” by unfa on Freesound (CC0).'), `<button class="btn sec" data-url="${LINKS.freesound}">${ic('external')}Freesound</button>`)}
    ${row(t('Notification sound'), t('The notification sound is “UI_Single_Set 2_01” from “UI Utility Pack Vol 1” by JC Sounds on OpenGameArt, licensed under CC BY 4.0; trimmed, faded and loudness-normalized.'), `<button class="btn sec" data-url="${LINKS.jcsounds}">${ic('external')}OpenGameArt</button>`)}</div>`;
}
function placeNav(instant) {
  const on = $(`button[data-sec="${sec}"]`, nav), ind = $('.ind', nav); if (!on || !ind) return;
  if (instant) ind.style.transition = 'none';
  ind.style.transform = `translateY(${on.offsetTop}px)`; ind.style.height = `${on.offsetHeight}px`;
  if (instant) { void ind.offsetWidth; ind.style.transition = ''; }
}
function placeSegs() {
  $$('.seg', body).forEach(s => { const ind = $('.ind', s), on = $('button.on', s); if (!ind || !on) return; ind.style.transition = 'none'; ind.style.width = `${on.offsetWidth}px`; ind.style.transform = `translateX(${on.offsetLeft - 3}px)`; void ind.offsetWidth; ind.style.transition = ''; });
}
function show(id, quiet) {
  sec = id;
  $$('button[data-sec]', nav).forEach(b => { const on = b.dataset.sec === id; b.classList.toggle('on', on); if (on) b.setAttribute('aria-current', 'page'); else b.removeAttribute('aria-current'); });
  body.innerHTML = page(id); placeNav(quiet); requestAnimationFrame(placeSegs);
  if (id === 'updates' && R.update && R.update.paintSettings) R.update.paintSettings($('#updState', body));
  if (id === 'convert' && R.ffmpeg) R.ffmpeg.paint($('#ffState', body));
  if (!quiet) { sound('tab_switch'); assemble(body, 0, 30, '.sec > *'); }
}
/* the section painted again in place (Import, Reset, new values from another window): the control that had the
   keyboard gets it back (or the section's button), instead of it dropping onto the page */
const ATTRS = ['data-set', 'data-tog', 'data-rng', 'data-acc', 'data-lang', 'data-color', 'data-url'];
function repaint() {
  const a = document.activeElement, had = body.contains(a);
  let sel = '';
  if (had) {
    const n = ATTRS.find(x => a.hasAttribute(x)), sg = a.closest('[data-seg]');
    sel = n ? `[${n}="${CSS.escape(a.getAttribute(n))}"]` : sg && a.dataset.v != null ? `[data-seg="${CSS.escape(sg.dataset.seg)}"] button[data-v="${CSS.escape(a.dataset.v)}"]` : '';
  }
  show(sec, true);
  if (!had) return;
  const el = (sel && $(sel, body)) || $(`button[data-sec="${sec}"]`, nav);
  if (el) el.focus({ preventScroll: true });
}
/* a dialog: the keyboard moves inside it while it is open (Tab and Shift Tab go round), and goes back where it was */
let back = null;
const focusables = () => $$('button:not([disabled]), input:not([disabled]), select, [tabindex]:not([tabindex="-1"])', sheet).filter(el => el.offsetParent !== null);
/* (also when the focus fell out of it, onto the page: a click on bare text, a section painted again) */
document.addEventListener('keydown', e => {
  if (!open || e.key !== 'Tab' || e.ctrlKey || e.altKey || document.querySelector('.su-ov')) return;
  const f = focusables(); if (!f.length) return;
  const i = f.indexOf(document.activeElement);
  if (e.shiftKey && i <= 0) { e.preventDefault(); f[f.length - 1].focus(); }
  else if (!e.shiftKey && (i === -1 || i === f.length - 1)) { e.preventDefault(); f[0].focus(); }
});
/* while the sheet is open the page behind it takes no keys: Ctrl N made a document and moved the keyboard into its
   hidden editor, Ctrl B, Backspace or an arrow changed the panel, the folder or the picture under the sheet. Escape
   (closes it), Tab (goes round it), Ctrl , and Ctrl K (the palette, which closes it) still go on; the webview's own
   print, find and reload don't take over the keys the app has stopped handling. */
addEventListener('keydown', e => {
  if (!open || document.querySelector('.su-ov') || e.key === 'Escape' || e.key === 'Tab') return;
  const mod = e.ctrlKey || e.metaKey, k = (e.key || '').toLowerCase();
  if (mod && (k === ',' || k === 'k')) return;
  e.stopPropagation();
  if (mod ? k !== 'c' : e.key === 'F5' || (e.altKey && /^Arrow/.test(e.key))) e.preventDefault();
}, true);
/* the title fits its column (stellar.css .sheet nav h2): measured on one line, made smaller only when it is wider */
function fitTitle() {
  const h = $('h2', nav); h.style.fontSize = '';
  const pad = parseFloat(getComputedStyle(h).paddingLeft) || 0, room = h.clientWidth - pad, need = h.scrollWidth - pad;
  if (need > room + .5) h.style.fontSize = `${(parseFloat(getComputedStyle(h).fontSize) * room / need).toFixed(2)}px`;
}
R.openSettings = (id = sec) => {
  if (open) { if (id !== sec) show(id); return; }  /* asked again for the section on screen: it stays as it is */
  open = true;
  back = document.activeElement;
  O.classList.add('on'); fitTitle(); show(id, true); sound('panel_open');
  anim($('.scrim', O), [{ opacity: 0 }, { opacity: 1 }], { d: 240 });
  anim(sheet, [{ opacity: 0, transform: 'translate3d(36px,0,0) scale(.985)' }, { opacity: 1, transform: 'none' }], { d: 560, e: EASE.spring });
  assemble(body, 100, 30, '.sec > *');
  requestAnimationFrame(() => placeNav(true));
  const on = $(`button[data-sec="${sec}"]`, nav); if (on) on.focus({ preventScroll: true });
};
function close() {
  if (!open) return; open = false; sound('panel_close');
  if (sheet.contains(document.activeElement)) document.activeElement.blur();
  if (back && back.isConnected && back !== document.body) back.focus({ preventScroll: true });
  back = null;
  anim($('.scrim', O), [{ opacity: 1 }, { opacity: 0 }], { d: 200 });
  anim(sheet, [{ opacity: 1, transform: 'none' }, { opacity: 0, transform: 'translate3d(28px,0,0) scale(.99)' }], { d: 240, e: EASE.io })
    .finished.then(() => { if (!open) O.classList.remove('on'); }, () => {});
}
R.closeSettings = close;
R.settingsOpen = () => open;
$('.scrim', O).addEventListener('click', close);
nav.addEventListener('click', e => { const b = e.target.closest('button[data-sec]'); if (b && b.dataset.sec !== sec) show(b.dataset.sec); });

/* the language: kept for the next start, then the window loads again in it (after asking, if a document has changes) */
function setLang(code) {
  const go = () => { R.i18n.remember(code); if (R.forgetUnsaved) R.forgetUnsaved(); location.reload(); };
  if (R.unsaved && R.unsaved()) { toast(t('Conversions are still running'), { sub: t('Changing the language reloads the window and stops them.'), sound: 'warning', action: t('Change anyway'), onAction: go }); return; }
  sound('toggle_on'); setTimeout(go, 160);
}
/* settings to a file and back: everything in R.settings, the language and the reader's choices */

async function exportSettings() {
  const data = JSON.stringify({ app: 'StellarConvert', version: R.VERSION, settings: S, language: R.i18n.pref }, null, 2);
  const name = 'StellarConvert-settings.json';
  if (R.preview) { const a = document.createElement('a'); a.href = URL.createObjectURL(new Blob([data], { type: 'application/json' })); a.download = name; a.click(); setTimeout(() => URL.revokeObjectURL(a.href), 2000); return; }
  try {
    const dir = await R.native.pickFolder(t('Export settings')); if (!dir) return;
    const path = await R.native.writeResult(`${dir}${R.native.sep}${name}`, new TextEncoder().encode(data)); toast(t('Settings exported'), { sub: path, sound: 'success' });
  } catch (e) { toast(t('Could not export'), { sub: String(e && e.message || e), sound: 'error' }); }
}
function importFrom(text) {
  let d; try { d = JSON.parse(text); } catch { d = null; }
  if (!d || typeof d.settings !== 'object' || !d.settings) { toast(t('That file has no StellarConvert settings'), { sound: 'error' }); return; }
  for (const k in DEF) if (k in d.settings) S[k] = d.settings[k];
  for (const k in DEF) { const v = S[k], rg = RANGE[k]; if (!(typeof v === typeof DEF[k] && (!rg || (v >= rg[0] && v <= rg[1])) && (!/^accent/.test(k) || /^#[0-9a-f]{6}$/i.test(v)) && (!VALID[k] || VALID[k].includes(v)))) S[k] = DEF[k]; }
  R.saveSettings();
  apply(); if (R.onSetting) R.onSetting('import'); repaint();
  /* another language reloads the window: a document with changes asks first, as Settings > Language does (it was
     reloaded without asking, and the changes were lost) */
  const langChanged = d.language && R.i18n.CODES.concat('auto').includes(d.language) && d.language !== R.i18n.pref;
  if (!langChanged) { toast(t('Settings imported'), { sound: 'success' }); return; }
  const go = () => { R.i18n.remember(d.language); if (R.forgetUnsaved) R.forgetUnsaved(); location.reload(); };
  if (R.unsaved && R.unsaved()) { toast(t('Conversions are still running'), { sub: t('Changing the language reloads the window and stops them.'), sound: 'warning', action: t('Change anyway'), onAction: go }); return; }
  toast(t('Settings imported'), { sub: t('The window reloads in the new language.'), sound: 'success' }); setTimeout(go, 900);
}
function importSettings() {
  if (R.preview) { const i = document.createElement('input'); i.type = 'file'; i.accept = '.json,application/json'; i.onchange = () => { const f = i.files[0]; if (f) f.text().then(importFrom); }; i.click(); return; }
  R.native.openFiles({ title: t('Import settings'), filters: [{ name: 'JSON', extensions: ['json'] }], multiple: false }).then(ps => { const path = ps && ps[0]; if (!path) return; return R.native.readText(path).then(importFrom); })
    .catch(e => toast(t('Could not import'), { sub: String(e && e.message || e), sound: 'error' }));
}

O.addEventListener('click', e => {
  const l = e.target.closest('[data-lang]'); if (l) { if (!l.classList.contains('on')) setLang(l.dataset.lang); return; }
  const tgt = e.target.closest('[data-tog],[data-seg] button,[data-acc],[data-set],[data-url]'); if (!tgt) return;
  const a = tgt.dataset.set;
  if (a === 'close') return close();
  if (tgt.dataset.tog) {
    const k = tgt.dataset.tog, on = !tgt.classList.contains('on');
    tgt.classList.toggle('on', on); tgt.setAttribute('aria-checked', on);
    set(k, on);
    sound(on ? 'toggle_on' : 'toggle_off');
    return;
  }
  if (tgt.dataset.acc) {
    const [c1, c2] = tgt.dataset.acc.split('|'); set('accent', c1); set('accent2', c2);
    $$('.swatch', O).forEach(s => { s.classList.toggle('on', s === tgt); s.setAttribute('aria-pressed', s === tgt); }); $('#cpickRow').hidden = true; sound('tab_switch'); return;
  }
  if (a === 'custom') { $$('.swatch', O).forEach(s => { s.classList.toggle('on', s === tgt); s.setAttribute('aria-pressed', s === tgt); }); $('#cpickRow').hidden = false; sound('tab_switch'); return; }
  if (a === 'sample') { rawSound('success', { gain: 1 }); return; }
  if (a === 'relnotes') { if (R.update) R.update.openNotes(); return; }
  if (tgt.dataset.url) { if (R.native) R.native.openUrl(tgt.dataset.url).catch(() => {}); else window.open(tgt.dataset.url, '_blank', 'noopener'); return; }
  if (a === 'checkupd') {
    /* busy while it asks: aria-disabled and not disabled, so the button keeps the keyboard (a disabled one drops it onto
       the page, and the update window it may open would then give it back to nothing) */
    if (!R.update || tgt.getAttribute('aria-disabled') === 'true') return;
    const html = tgt.innerHTML; tgt.setAttribute('aria-disabled', 'true'); tgt.classList.add('su-busy'); tgt.innerHTML = `<span class="su-spin"></span>${t('Checking GitHub…')}`;
    R.update.check(true).finally(() => { if (tgt.isConnected) { tgt.removeAttribute('aria-disabled'); tgt.classList.remove('su-busy'); tgt.innerHTML = html; } });
    return;
  }
  if (a === 'export') return exportSettings();
  if (a === 'import') return importSettings();
  if (a === 'recent') { R.save('sc.history', []); if (R.onSetting) R.onSetting('history'); toast(t('History cleared'), { sound: 'delete' }); return; }
  if (a === 'outfolder') { if (R.pickOutFolder) R.pickOutFolder().then(p => { const n = $('#outFolderName'); if (p && n) n.textContent = p; }); return; }
  if (a === 'reset') {
    Object.assign(S, DEF); R.saveSettings(); apply(); if (R.onSetting) R.onSetting('reset');
    ['sc.sidew', 'sc.sideOff', 'sc.targets'].forEach(k => { try { localStorage.removeItem(k); } catch {} });
    repaint(); toast(t('Settings reset'), { sound: 'undo' }); return;
  }
  const sg = tgt.closest('[data-seg]'); if (!sg || tgt.classList.contains('on')) return;
  const k = sg.dataset.seg, v = tgt.dataset.v;
  $$('button', sg).forEach(b => { b.classList.toggle('on', b === tgt); b.setAttribute('aria-pressed', b === tgt); });
  const ind = $('.ind', sg); ind.style.width = `${tgt.offsetWidth}px`; ind.style.transform = `translateX(${tgt.offsetLeft - 3}px)`;
  sound('tab_switch');
  set(k, v);
  if (k === 'outWhere') { const r = $('#outFolderRow'); if (r) r.hidden = v !== 'folder'; if (v === 'folder' && !S.outFolder && R.pickOutFolder) R.pickOutFolder().then(p => { const n = $('#outFolderName'); if (p && n) n.textContent = p; }); }
  if (k === 'intensity') { const h = $('#intHint'); if (h) { h.textContent = INT_HINT[v]; anim(h, [{ opacity: 0, transform: 'translate3d(0,4px,0)' }, { opacity: 1, transform: 'none' }], { d: 260, clear: true }); } }
  if (k === 'zoom') setTimeout(() => { const n = $('.zn', body); if (n) n.textContent = zoomNote(); }, 300);
  /* the mode, the theme, corners and density change the sizes the indicators were measured with */
  if (k === 'corners' || k === 'density' || k === 'mode' || k === 'theme' || k === 'zoom') requestAnimationFrame(() => { placeSegs(); placeNav(true); });
});
/* sliders: live while they move; the custom colours too */
O.addEventListener('input', e => {
  const c = e.target.closest('[data-color]');
  if (c) { set(c.dataset.color, c.value); const sw = $('.swatch.custom', O); if (sw) { sw.style.setProperty('--s', S.accent); sw.style.setProperty('--s2', S.accent2); } return; }
  const r = e.target.closest('[data-rng]'); if (!r) return;
  const k = r.dataset.rng, [min, max] = RANGE[k], v = +r.value;
  r.style.setProperty('--p', `${(v - min) / (max - min) * 100}%`);
  const out = $(`[data-rv="${k}"]`, O); if (out) out.textContent = RNG_FMT[k](v);
  r.setAttribute('aria-valuetext', RNG_FMT[k](v));
  set(k, v);
});
O.addEventListener('change', e => { if (e.target.closest('[data-rng]')) sound(e.target.dataset.rng === 'volume' ? 'success' : 'toggle_on'); });
})();
