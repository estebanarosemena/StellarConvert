/* StellarConvert · core: helpers, springs, animation, the frame loop, interface sounds and toasts.
   The motion, curves and sound rules are StellarHub's (ui/js/core.js), trimmed to what this app uses. */
'use strict';
(() => {
const R = window.R = window.R || {};
R.VERSION = '1.0.0';
R.$ = (s, r = document) => r.querySelector(s);
R.$$ = (s, r = document) => Array.from(r.querySelectorAll(s));
R.esc = s => String(s ?? '').replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
R.ROOT = document.documentElement;

/* ---------- settings (localStorage in the preview; a settings file through Rust in the app) ---------- */
const load = (k, d) => { try { const v = JSON.parse(localStorage.getItem(k)); return v ?? d; } catch { return d; } };
R.load = load;
R.save = (k, v) => { try { localStorage.setItem(k, JSON.stringify(v)); } catch {} };
R.settings = Object.assign({ sounds: true, volume: .7 }, load('sc.settings', {}));
R.saveSettings = () => R.save('sc.settings', R.settings);

/* reduced motion: the same transitions, near instant (followed live: Windows' setting can change while the app runs);
   js/settings.js replaces R.motion with one that also follows Settings > Animation */
const reducedQ = matchMedia('(prefers-reduced-motion: reduce)');
R.motion = () => reducedQ.matches ? .05 : 1;

/* ---------- icons: 24-unit drawings, one 1.4 px line (svg.i in stellar.css) ---------- */
const DOC = '<path d="M14 3.5H7.5a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2h9a2 2 0 0 0 2-2V8z"/><path d="M14 3.5V8h4.5"/>';
R.ICONS = {
  home: '<path d="M4 10.5 12 4l8 6.5V19a1.5 1.5 0 0 1-1.5 1.5H15v-6h-6v6H5.5A1.5 1.5 0 0 1 4 19z"/>',
  store: '<rect x="4" y="4" width="7" height="7" rx="2"/><rect x="13" y="4" width="7" height="7" rx="2"/><rect x="4" y="13" width="7" height="7" rx="2"/><path d="M16.5 13.5v6M13.5 16.5h6"/>',
  md: '<rect x="3" y="6" width="18" height="12" rx="2.5"/><path d="M6.5 15V9l2.5 3 2.5-3v6M16 9v5.5M13.8 12.6l2.2 2.2 2.2-2.2"/>',
  pdf: DOC + '<path d="M8.5 17.5c1.6-.8 3.6-3.6 3-5.2-.5-1.3-1.9.4-.6 2.3 1.2 1.7 3.4 2.4 4 1.6.5-.8-1.6-1.2-4.6.1"/>',
  doc: DOC + '<path d="M8.5 12h7M8.5 15h7M8.5 18h4"/>',
  img: '<rect x="3.5" y="4.5" width="17" height="15" rx="2.5"/><circle cx="9" cy="10" r="1.8"/><path d="m4 17.5 4.5-4.5 3.5 3.5 2.5-2.5 5.5 5"/>',
  sheet: '<rect x="3.5" y="4.5" width="17" height="15" rx="2.5"/><path d="M3.5 9.5h17M3.5 14.5h17M9.5 9.5v10"/>',
  json: '<path d="M9 4.5H8a2 2 0 0 0-2 2v3a2 2 0 0 1-2 2.5 2 2 0 0 1 2 2.5v3a2 2 0 0 0 2 2h1M15 4.5h1a2 2 0 0 1 2 2v3a2 2 0 0 0 2 2.5 2 2 0 0 0-2 2.5v3a2 2 0 0 1-2 2h-1"/>',
  code: '<path d="m8.5 8-4 4 4 4M15.5 8l4 4-4 4M13.5 5.5l-3 13"/>',
  zip: '<rect x="3.5" y="4" width="17" height="5" rx="1.5"/><path d="M5 9v9.5A1.5 1.5 0 0 0 6.5 20h11a1.5 1.5 0 0 0 1.5-1.5V9M10 13h4"/>',
  book: '<path d="M4.5 18.5v-13a2 2 0 0 1 2-2h13v15h-13a2 2 0 0 0 0 4h13"/><path d="M9 7.5h6"/>',
  mail: '<rect x="3.5" y="5.5" width="17" height="13" rx="2.5"/><path d="m4.5 7.5 7.5 6 7.5-6"/>',
  log: '<rect x="3.5" y="4.5" width="17" height="15" rx="2.5"/><path d="m7.5 10 2.5 2-2.5 2M12.5 15h4"/>',
  db: '<ellipse cx="12" cy="6.5" rx="7" ry="2.8"/><path d="M5 6.5v11c0 1.5 3.1 2.8 7 2.8s7-1.3 7-2.8v-11M5 12c0 1.5 3.1 2.8 7 2.8s7-1.3 7-2.8"/>',
  cube: '<path d="m12 3.5 7.5 4.2v8.6L12 20.5l-7.5-4.2V7.7z"/><path d="m4.5 7.7 7.5 4.3 7.5-4.3M12 12v8.5"/>',
  font: '<path d="M4.5 19 10 5h1l5.5 14M6.6 14h7.8"/><path d="M18.5 11v8M16.5 13h4"/>',
  subs: '<rect x="3.5" y="5" width="17" height="14" rx="2.5"/><path d="M7 12.5h4M13.5 12.5h3.5M7 15.5h6.5M16 15.5h1"/>',
  music: '<path d="M9 17.5V6.5l10-2.5v11.5"/><circle cx="6.5" cy="17.5" r="2.5"/><circle cx="16.5" cy="15.5" r="2.5"/>',
  video: '<rect x="3.5" y="5.5" width="17" height="13" rx="2.5"/><path d="M10.2 9.3v5.4l4.6-2.7z"/>',
  cal: '<rect x="3.5" y="5" width="17" height="15" rx="2.5"/><path d="M3.5 9.5h17M8 3.5v3M16 3.5v3M7.5 13h2M11 13h2M14.5 13h2M7.5 16.5h2M11 16.5h2"/>',
  contact: '<rect x="3.5" y="4.5" width="17" height="15" rx="2.5"/><circle cx="9.5" cy="10.3" r="2.3"/><path d="M5.8 16.5c.6-1.9 2-2.9 3.7-2.9s3.1 1 3.7 2.9M14.8 9.5h2.7M14.8 12.5h2.7"/>',
  user: '<circle cx="12" cy="8.5" r="3.5"/><path d="M5 19.5c.9-3.6 3.6-5.5 7-5.5s6.1 1.9 7 5.5"/>',
  users: '<circle cx="9" cy="9" r="3"/><path d="M3.5 19c.7-3.2 2.8-4.8 5.5-4.8s4.8 1.6 5.5 4.8M15 6.3a3 3 0 0 1 0 5.6M17 14.6c1.8.6 3 2.1 3.5 4.4"/>',
  phone: '<path d="M6.5 4h3l1.5 4-2 1.3a10 10 0 0 0 5.7 5.7L16 13l4 1.5v3a2 2 0 0 1-2.2 2A15.5 15.5 0 0 1 4.5 6.2 2 2 0 0 1 6.5 4z"/>',
  place: '<path d="M12 20.5s-6.5-5.6-6.5-10.5a6.5 6.5 0 0 1 13 0c0 4.9-6.5 10.5-6.5 10.5z"/><circle cx="12" cy="10" r="2.3"/>',
  cake: '<path d="M4.5 20h15M5.5 20v-6.5A1.5 1.5 0 0 1 7 12h10a1.5 1.5 0 0 1 1.5 1.5V20M5.5 15.5c1.2 1 2.4 1 3.2 0s2-1 3.3 0 2.1 1 3.3 0 2-1 3.2 0M12 12V9M12 6.8c-.9-.8-.9-1.9 0-3.3.9 1.4.9 2.5 0 3.3z"/>',
  link: '<path d="M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1 1M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1-1"/>',
  qr: '<rect x="4" y="4" width="6" height="6" rx="1"/><rect x="14" y="4" width="6" height="6" rx="1"/><rect x="4" y="14" width="6" height="6" rx="1"/><path d="M14 14h2.5v2.5H14zM17.5 17.5H20V20h-2.5zM14 20h1M20 14v1"/>',
  file: DOC,
  app: '<rect x="3.5" y="4.5" width="17" height="15" rx="2.5"/><path d="M3.5 8.5h17M6.5 6.5h.01M8.5 6.5h.01"/>',
  folder: '<path d="M3.5 7.5a2 2 0 0 1 2-2h4l2 2.2h7a2 2 0 0 1 2 2v8.8a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2z"/>',
  desk: '<rect x="3.5" y="4.5" width="17" height="11.5" rx="2"/><path d="M9 20h6M12 16v4"/>',
  down: '<path d="M12 4v11M7.5 10.5 12 15l4.5-4.5M5 19.5h14"/>',
  pics: '<rect x="3.5" y="4.5" width="17" height="15" rx="2.5"/><circle cx="9" cy="10" r="1.8"/><path d="m4 17.5 4.5-4.5 3.5 3.5 2.5-2.5 5.5 5"/>',
  docs: DOC,
  drive: '<rect x="3.5" y="13" width="17" height="6.5" rx="2"/><path d="M5 13 7.5 5.5h9L19 13M16.5 16.3h.01"/>',
  search: '<circle cx="11" cy="11" r="6.5"/><path d="m20 20-4.2-4.2"/>',
  back: '<path d="m14.5 6-6 6 6 6"/>', fwd: '<path d="m9.5 6 6 6-6 6"/>', up: '<path d="M12 19V5M6.5 10.5 12 5l5.5 5.5"/>',
  chev: '<path d="m9.5 6 6 6-6 6"/>',
  grid: '<rect x="4.5" y="4.5" width="6" height="6" rx="1.5"/><rect x="13.5" y="4.5" width="6" height="6" rx="1.5"/><rect x="4.5" y="13.5" width="6" height="6" rx="1.5"/><rect x="13.5" y="13.5" width="6" height="6" rx="1.5"/>',
  list: '<path d="M9 7h10.5M9 12h10.5M9 17h10.5M4.5 7h.01M4.5 12h.01M4.5 17h.01"/>',
  check: '<path d="m5 12.5 4.5 4.5L19 7.5"/>',
  plus: '<path d="M12 5v14M5 12h14"/>',
  x: '<path d="M7 7l10 10M17 7 7 17"/>',
  open: '<path d="M3.5 8a2 2 0 0 1 2-2h3.5l2 2h7a2 2 0 0 1 2 2v1"/><path d="M3.5 8v10a1.5 1.5 0 0 0 1.5 1.5h12.2a1.5 1.5 0 0 0 1.4-1l2-6A1.5 1.5 0 0 0 19.2 11H8.3a1.5 1.5 0 0 0-1.4 1L4.8 18.5"/>',
  soundOn: '<path d="M4.5 9.5h3l4.5-4v13l-4.5-4h-3z"/><path d="M15.5 9a4 4 0 0 1 0 6M18 6.5a7.5 7.5 0 0 1 0 11"/>',
  soundOff: '<path d="M4.5 9.5h3l4.5-4v13l-4.5-4h-3z"/><path d="m16 9.5 5 5M21 9.5l-5 5"/>',
  edit: '<path d="M14.5 5.5l4 4L9 19H5v-4z"/><path d="m12.5 7.5 4 4"/>',
  eye: '<path d="M2.5 12S6 5.5 12 5.5 21.5 12 21.5 12 18 18.5 12 18.5 2.5 12 2.5 12z"/><circle cx="12" cy="12" r="2.8"/>',
  share: '<path d="M12 15V4M7.5 8.5 12 4l4.5 4.5M5 14v4.5A1.5 1.5 0 0 0 6.5 20h11a1.5 1.5 0 0 0 1.5-1.5V14"/>',
  clock: '<circle cx="12" cy="12" r="8"/><path d="M12 7.5V12l3 2"/>',
  refresh: '<path d="M19.5 12a7.5 7.5 0 1 1-2.2-5.3M19.5 4.5v4h-4"/>',
  shield: '<path d="M12 3.5 19 6v5.5c0 4.3-3 7.6-7 9-4-1.4-7-4.7-7-9V6z"/><path d="m9 12 2 2 4-4"/>',
  toc: '<path d="M5 6.5h14M8 12h11M11 17.5h8"/>',
  trash: '<path d="M5 7h14M10 7V5h4v2M7 7l1 12.5h8L17 7"/>',
  bolt: '<path d="M13 3.5 6 13.5h5.5L11 20.5l7-10h-5.5z"/>',
  offline: '<path d="M12 20a8 8 0 1 0 0-16 8 8 0 0 0 0 16z"/><path d="M4.5 9.5h15M4.5 14.5h15M12 4c2 2.2 3 4.9 3 8s-1 5.8-3 8c-2-2.2-3-4.9-3-8s1-5.8 3-8z"/>',
  sparkle: '<path d="M12 4.5v15M4.5 12h15"/>',
  compass: '<circle cx="12" cy="12" r="8.5"/><path d="m15.5 8.5-2 5-5 2 2-5z"/>',
  expand: '<path d="M4.5 9V4.5H9M15 4.5h4.5V9M19.5 15v4.5H15M9 19.5H4.5V15"/>',
  collapse: '<path d="M9 4.5V9H4.5M19.5 9H15V4.5M15 19.5V15h4.5M4.5 15H9v4.5"/>',
  menu: '<path d="M4.5 7h15M4.5 12h15M4.5 17h9"/>',
  side: '<rect x="3.5" y="4.5" width="17" height="15" rx="2.5"/><path d="M15 4.5v15"/>',
  panel: '<rect x="3.5" y="4.5" width="17" height="15" rx="2.5"/><path d="M9.5 4.5v15"/>',
  pin: '<path d="M14.5 4.5 19.5 9.5l-3 1-3.5 3.5.5 4-1.5 1.5-3.5-3.5L5 19.5M8.5 12.5 5 9l1.5-1.5 4 .5L14 4.5z"/>',
  fold: '<path d="m8 4.5 4 4 4-4M8 19.5l4-4 4 4"/>',
  apps: '<path d="M12 3.5 20 8v8l-8 4.5L4 16V8z"/><path d="m4 8 8 4.5L20 8M12 12.5v8"/>',
  minus: '<path d="M5.5 12h13"/>',
  save: '<path d="M5.5 4.5h10l3.5 3.5v10.5a1.5 1.5 0 0 1-1.5 1.5h-12A1.5 1.5 0 0 1 4 18.5V6a1.5 1.5 0 0 1 1.5-1.5z"/><path d="M8 4.5v4h7v-4M8 20v-5.5h8V20"/>',
  pages: '<rect x="6" y="3.5" width="12" height="7.5" rx="1.3"/><rect x="6" y="13" width="12" height="7.5" rx="1.3"/>',
  scroll: '<rect x="6" y="3.5" width="12" height="17" rx="1.5"/><path d="M9 7.5h6M9 10.5h6M9 13.5h6M9 16.5h3.5"/>',
  convert: '<path d="M4.5 8.5h13M14 5l3.5 3.5L14 12M19.5 15.5h-13M10 12l-3.5 3.5L10 19"/>',
  formats: '<rect x="3.5" y="4" width="7" height="7" rx="2"/><rect x="13.5" y="4" width="7" height="7" rx="2"/><rect x="3.5" y="13" width="7" height="7" rx="2"/><path d="M14.5 16.5h5M17.5 14l2.5 2.5-2.5 2.5"/>',
  history: '<path d="M4.5 12a7.5 7.5 0 1 0 2.2-5.3M4.5 4.5v4h4"/><path d="M12 8v4.2l2.8 1.8"/>',
  stop: '<rect x="6.5" y="6.5" width="11" height="11" rx="2"/>',
  arrow: '<path d="M5 12h14M13.5 6.5 19 12l-5.5 5.5"/>',
  dots: '<path d="M6 12h.01M12 12h.01M18 12h.01"/>',
  alert: '<path d="M12 4 21 19.5H3z"/><path d="M12 10v4.2M12 17h.01"/>',
  download: '<path d="M12 4v11M7.5 10.5 12 15l4.5-4.5M5 19.5h14"/>',
  gear: '<circle cx="12" cy="12" r="3"/><path d="M12 3.5v2.2M12 18.3v2.2M3.5 12h2.2M18.3 12h2.2M6 6l1.6 1.6M16.4 16.4 18 18M6 18l1.6-1.6M16.4 7.6 18 6"/>',
  sliders: '<path d="M5 7h9M18 7h1M5 12h3M12 12h7M5 17h11M19 17h0"/><circle cx="16" cy="7" r="2"/><circle cx="10" cy="12" r="2"/><circle cx="17.5" cy="17" r="2"/>',
  layers2: '<path d="m12 4 8.5 4.5L12 13 3.5 8.5z"/><path d="m3.5 12.5 8.5 4.5 8.5-4.5"/>',
  copy: '<rect x="8.5" y="8.5" width="11" height="11" rx="2"/><path d="M15.5 8.5V6a1.5 1.5 0 0 0-1.5-1.5H6A1.5 1.5 0 0 0 4.5 6v8A1.5 1.5 0 0 0 6 15.5h2.5"/>',
};
/* file icons: Material Icon Theme (icons/map.js), looked up like VS Code does: the whole file name, then the longest
   extension ("x.tar.gz": "tar.gz", then "gz"); folders by name (also Spanish names), then the plain folder */
R.fileIcon = (name, dir) => {
  const FI = R.FILE_ICONS || { ext: {}, names: {}, folders: {} }, n = String(name).toLowerCase();
  if (dir) return FI.folders[n] || FI.folders[n.replace(/\s+\d+$/, '')] || 'folder';
  if (FI.names[n]) return FI.names[n];
  /* where the theme draws another kind (.ogg as a video: here it is sound) */
  const own = { ogg: 'audio', oga: 'audio', opus: 'audio', heic: 'image', heif: 'image', hif: 'image', ts: 'video', mts: 'video', m2ts: 'video' }[n.slice(n.lastIndexOf('.') + 1)];
  if (own && n.includes('.')) return own;
  const parts = n.split('.');
  for (let i = 1; i < parts.length; i++) { const e = parts.slice(i).join('.'); if (FI.ext[e]) return FI.ext[e]; }
  return (parts.length > 1 && FILE_MORE[parts[parts.length - 1]]) || 'file';
};
/* formats the icon theme has no icon for */
const FILE_MORE = { tga: 'image', qoi: 'image', pnm: 'image', ppm: 'image', pgm: 'image', pbm: 'image', hdr: 'image', pam: 'image', apng: 'image', jpe: 'image', dib: 'image', wave: 'audio', aifc: 'audio', eac3: 'audio', asf: 'video', '3gp': 'video', '3g2': 'video', text: 'document', tab: 'table', xlsb: 'table', sbv: 'subtitles', lrc: 'subtitles', ass: 'subtitles', ssa: 'subtitles' };
R.fic = (id, cls = '') => `<img class="fic ${cls}" src="icons/svg/${id}.svg" alt="" draggable="false" decoding="async">`;
R.ic = (name, cls = '') => `<svg class="i ${cls}" viewBox="0 0 24 24" aria-hidden="true">${R.ICONS[name] || R.ICONS.file}</svg>`;
/* StellarConvert's mark (src/img/logo.svg at 24 units): the ice ring around a coral planet with two arrows on it, in
   the raw accents --brand / --brand2. `id` keeps its gradient and mask apart from the other marks on the page; glint
   adds a light that runs along the front of the ring (.mk-glint, animated where it is used). */
const RING_B = 'M1.8 12.6A10.2 3 0 0 1 22.2 12.6', RING_F = 'M22.2 12.6A10.2 3 0 0 1 1.8 12.6';
const ARROWS = 'M9 10.2h5.6M13.2 8.8l1.4 1.4-1.4 1.4M15 13h-5.6M10.8 11.6 9.4 13l1.4 1.4';
R.markInner = (id, glint = false) => `<defs>`
  + `<linearGradient id="${id}S" x1="6.8" y1="7" x2="17.2" y2="18" gradientUnits="userSpaceOnUse"><stop stop-color="#fff" stop-opacity=".32"/><stop offset=".55" stop-color="#fff" stop-opacity="0"/><stop offset="1" stop-color="#3A0614" stop-opacity=".36"/></linearGradient>`
  + `<mask id="${id}G"><rect width="24" height="24" fill="#fff"/><path d="${RING_F}" transform="rotate(-20 12 12.6)" stroke="#000" stroke-width="2.6"/></mask></defs>`
  + `<path d="${RING_B}" transform="rotate(-20 12 12.6)" style="stroke:var(--brand2)" stroke-opacity=".55" stroke-width="1.6"/>`
  + `<g mask="url(#${id}G)"><circle cx="12" cy="12.4" r="5.6" style="fill:var(--brand)"/><circle cx="12" cy="12.4" r="5.6" fill="url(#${id}S)"/>`
  + `<path class="mk-arrows" d="${ARROWS}" style="stroke:color-mix(in oklab,var(--brand) 22%,#fff)" stroke-width="1.05" stroke-linecap="round" stroke-linejoin="round"/></g>`
  + `<path d="${RING_F}" transform="rotate(-20 12 12.6)" style="stroke:var(--brand2)" stroke-width="1.6"/>`
  + (glint ? `<path class="mk-glint" d="${RING_F}" transform="rotate(-20 12 12.6)" pathLength="100" stroke="#fff" stroke-opacity=".8" stroke-width="1.6" stroke-linecap="round" stroke-dasharray="9 120" stroke-dashoffset="9"/>` : '');
R.mark = (id, cls = '', glint = false) => `<svg viewBox="0 0 24 24" fill="none" aria-hidden="true"${cls ? ` class="${cls}"` : ''}>${R.markInner(id, glint)}</svg>`;

/* ---------- springs and curves (StellarHub's, damped so they settle without wobbling) ---------- */
class Spring {
  constructor(v = 0, k = 170, c = 24) { this.v = v; this.t = v; this.vel = 0; this.k = k; this.c = c; }
  set(v) { this.v = this.t = v; this.vel = 0; return this; }
  step(dt) {
    if (reducedQ.matches) { this.v = this.t; this.vel = 0; return this.v; }
    const n = Math.ceil(dt / 0.008), h = dt / n;
    for (let i = 0; i < n; i++) { const a = -this.k * (this.v - this.t) - this.c * this.vel; this.vel += a * h; this.v += this.vel * h; }
    return this.v;
  }
  get idle() { return Math.abs(this.v - this.t) < 1e-3 && Math.abs(this.vel) < 1e-3; }
}
R.Spring = Spring;
function springEase(k = 180, c = 19) {
  let x = 0, v = 0; const pts = []; const h = 1 / 60;
  for (let i = 0; i <= 60; i++) { pts.push(+x.toFixed(4)); for (let j = 0; j < 4; j++) { const a = -k * (x - 1) - c * v; v += a * h / 4; x += v * h / 4; } }
  pts[pts.length - 1] = 1; return `linear(${pts.join(',')})`;
}
R.EASE = { out: 'cubic-bezier(.16,1,.3,1)', io: 'cubic-bezier(.62,0,.18,1)', spring: springEase(180, 22.5), soft: springEase(120, 19),
  snappy: springEase(300, 30), glide: springEase(150, 22) };

/* WAAPI with the motion factor; interrupts what anim() started on the element before (interruptible motion).
   o.clear: the end state is the element's own style, so the animation is dropped when it ends (no layer kept). */
const live = new WeakMap();
R.anim = (el, kf, o = {}) => {
  if (!el) return null;
  let mine = live.get(el); if (!mine) live.set(el, mine = []);
  /* a new animation replaces the one still running: every animation states where it starts, so nothing is committed
     (committing the state mid-way left it as an inline style: an entrance cut short stayed invisible) */
  if (!o.keep) { for (const a of mine) { if (a.playState !== 'idle') a.cancel(); } mine.length = 0; }
  const a = el.animate(kf, { duration: Math.max(1, (o.d ?? 400) * R.motion()), delay: (o.delay || 0) * R.motion(), easing: o.e || R.EASE.out, fill: 'both' });
  mine.push(a);
  if (o.clear) a.finished.then(() => a.cancel(), () => {});
  return a;
};
/* the entrance of a view or a list: each [data-asm] rises into place, one after the other */
/* only the first pieces animate in (the rest are below the fold): a long document never starts thousands of animations */
R.assemble = (root, base = 0, step = 40, sel = '[data-asm]') => {
  R.$$(sel, root).slice(0, 40).forEach((el, i) => R.anim(el, [
    { opacity: 0, transform: 'translate3d(0,14px,0) scale(.97)' },
    { opacity: 1, transform: 'translate3d(0,0,0) scale(1)' }
  ], { d: 520, delay: base + Math.min(i, 14) * step, e: R.EASE.spring, clear: true }));
};

/* ---------- one frame loop for everything that moves every frame ---------- */
R.tickers = new Set();
let last = performance.now();
/* nothing touched for a while and nothing moving (R.animating, set by the sky while a shooting star crosses): the loop
   sleeps, waking four times a second, and at once on any input */
/* one loop only: a frame is asked for once at a time (queued), whatever wakes it */
let sleepT = 0, wasIdle = false, queued = false;
const schedule = () => { if (!queued) { queued = true; requestAnimationFrame(frame); } };
const frame = t => {
  queued = false; sleepT = 0;
  const dt = Math.min(.05, Math.max(0, (t - last) / 1000)); last = t;
  for (const f of R.tickers) { try { f(dt, t); } catch (e) { console.error(e); } }
  const idle = R.isIdle(); if (idle !== wasIdle) { wasIdle = idle; document.documentElement.classList.toggle('idle', idle); }
  if (idle && !R.animating) sleepT = setTimeout(() => { sleepT = 0; schedule(); }, 250);
  else schedule();
};
schedule();
/* nothing touched for a while: decoration rests; input, a resize, the window coming back or the app itself moving
   (R.wake, called when it navigates) wake it at once */
let lastInput = performance.now();
R.wake = () => {
  lastInput = performance.now();
  if (sleepT) { clearTimeout(sleepT); sleepT = 0; last = performance.now(); schedule(); }
};
['pointermove', 'pointerdown', 'keydown', 'wheel', 'touchstart', 'resize'].forEach(ev => addEventListener(ev, R.wake, { passive: true, capture: true }));
document.addEventListener('visibilitychange', () => { if (!document.hidden) R.wake(); });
R.isIdle = () => performance.now() - lastInput > 8000;

/* ---------- interface sounds (StellarHub's files and trims; one AudioContext, one sound per gesture) ---------- */
const SOUND_EV = {
  click: { g: .5, gap: 40, tier: 1 }, hover: { g: .165, gap: 70, tier: 0 }, hover_soft: { g: .21, gap: 90, tier: 0 },
  tab_switch: { g: .45, gap: 80, tier: 1 }, navigate: { g: .5, gap: 120, tier: 1, f: 'navigate_click' },
  dropdown: { g: .45, gap: 80, tier: 1 }, palette_open: { g: .45, gap: 150, tier: 1 }, focus_move: { g: .2, gap: 45, tier: 0 },
  panel_open: { g: .45, gap: 150, tier: 1 }, panel_close: { g: .4, gap: 150, tier: 1 },
  toggle_on: { g: .45, gap: 60, tier: 1 }, toggle_off: { g: .34, gap: 60, tier: 1 }, key_type: { g: .21, gap: 30, tier: 0 },
  toast: { g: .47, gap: 400, tier: 1 }, success: { g: .5, gap: 300, tier: 2 }, warning: { g: .5, gap: 300, tier: 2 },
  error: { g: .45, gap: 300, tier: 2 }, unavailable: { g: .45, gap: 400, tier: 2 },
  scan_start: { g: .5, gap: 500, tier: 1 }, progress_tick: { g: .25, gap: 220, tier: 0 },
  delete: { g: .5, gap: 200, tier: 1 }, undo: { g: .5, gap: 200, tier: 1 }, copy: { g: .45, gap: 200, tier: 1 },
  app_start: { g: .5, gap: 3000, tier: 3 }, app_exit: { g: .5, gap: 2000, tier: 3 }, update_installed: { g: .55, gap: 2000, tier: 3 },
  update_available: { g: .5, gap: 2000, tier: 2 },
  refresh: { g: .45, gap: 300, tier: 1 },
};
/* a view change is the trackpad click and, 20 ms later, one of seven swooshes in turn */
const SWOOSH = { n: -1, files: [['navigate_swoosh_1', .53], ['navigate_swoosh_2', .55], ['navigate_swoosh_3', .58],
  ['navigate_swoosh_4', .57], ['navigate_swoosh_5', .59], ['navigate_swoosh_6', .46], ['navigate_swoosh_7', .54]] };
const snd = { ctx: null, master: null, buf: new Map(), last: {}, hist: [], ownAt: -1e9 };
function sndCtx() {
  if (snd.ctx) return snd.ctx;
  const C = window.AudioContext || window.webkitAudioContext; if (!C) return null;
  try { snd.ctx = new C({ latencyHint: 'interactive' }); } catch { return null; }
  snd.master = snd.ctx.createGain(); snd.master.connect(snd.ctx.destination); sndVolume();
  return snd.ctx;
}
function sndVolume() { if (snd.master) { const v = Math.max(0, Math.min(1, +R.settings.volume || 0)); snd.master.gain.value = v * v * 1.6; } }
const FAILED = {}; /* a sound that could not load is not fetched again on every hover */
function sndLoad(file) {
  const have = snd.buf.get(file); if (have === FAILED) return null; if (have) return have;
  const ctx = sndCtx(); if (!ctx) return null;
  const p = fetch(`sounds/${file}.ogg`).then(r => { if (!r.ok) throw new Error(r.status); return r.arrayBuffer(); })
    .then(a => ctx.decodeAudioData(a)).then(b => { snd.buf.set(file, b); return b; }, () => { snd.buf.set(file, FAILED); return null; });
  snd.buf.set(file, p); return p;
}
/* in the app the sounds are played by StellarConvert itself (src-tauri/src/sound.rs), so Windows' volume mixer lists
   them under StellarConvert and not "Microsoft Edge WebView2"; the webview's own audio is the fallback (the preview, or a
   computer with no output device), and no AudioContext is made while the app plays them */
const nInvoke = window.__TAURI__ && window.__TAURI__.core ? window.__TAURI__.core.invoke : null;
let nativeSnd = !!nInvoke;
const masterGain = () => { const v = Math.max(0, Math.min(1, +R.settings.volume || 0)); return v * v * 1.6; };
function sndPlay(file, gain, delay = 0) {
  if (nativeSnd) { nInvoke('play_sound', { name: file, gain: gain * masterGain(), delay }).catch(e => { if (/no_output/.test(String(e))) nativeSnd = false; }); return; }
  const at = performance.now();
  const start = b => {
    const ctx = snd.ctx; if (!b || !ctx) return;
    /* the gesture that unlocks audio plays its own sound once the context is running */
    if (ctx.state === 'suspended') { ctx.resume().then(() => { if (performance.now() - at < 300) start(b); }, () => {}); return; }
    if (ctx.state !== 'running') return;
    const src = ctx.createBufferSource(), g = ctx.createGain(); src.buffer = b; g.gain.value = gain;
    src.connect(g); g.connect(snd.master); src.onended = () => { try { g.disconnect(); } catch {} };
    src.start(delay ? ctx.currentTime + delay : 0);
  };
  const b = snd.buf.get(file);
  if (b instanceof AudioBuffer) return start(b);
  const p = sndLoad(file); p && p.then(ab => { if (performance.now() - at < 300) start(ab); }); /* late is worse than never */
}
R.sound = (ev, o = {}) => {
  const d = SOUND_EV[ev]; if (!d || !R.settings.sounds || !(+R.settings.volume > 0)) return false;
  const now = performance.now();
  if (now - (snd.last[ev] ?? -1e9) < d.gap) return false;
  snd.hist = snd.hist.filter(h => now - h.at < 100);
  if (snd.hist.some(h => h.tier > d.tier)) return false;
  if (d.tier === 1 && snd.hist.some(h => h.tier === 1)) return false;
  if (!nativeSnd) { const ctx = sndCtx(); if (!ctx) return false; if (ctx.state === 'suspended') ctx.resume().catch(() => {}); }
  snd.last[ev] = now; snd.hist.push({ tier: d.tier, at: now });
  if (ev !== 'click' && d.tier >= 1) snd.ownAt = now;  /* this gesture has its own sound: no generic click on top */
  sndPlay(d.f || ev, d.g * (o.gain ?? 1));
  if (ev === 'navigate') { SWOOSH.n = (SWOOSH.n + 1) % SWOOSH.files.length; const [f, g] = SWOOSH.files[SWOOSH.n]; sndPlay(f, g, .02); }
  return true;
};
R.sound.preload = list => {
  const files = list.map(e => (SOUND_EV[e] && SOUND_EV[e].f) || e);
  if (nativeSnd) { nInvoke('preload_sounds', { names: files }).then(ok => { if (!ok) nativeSnd = false; }, () => { nativeSnd = false; }); return; }
  files.forEach(sndLoad);
};
R.sound.volume = sndVolume;

/* the wiring, StellarHub's rules (ui/js/sounds.js): PRIMARY elements play hover, every other clickable thing and the
   rows that light up play hover_soft (not right after a primary one, nor inside it); a click on anything that acts
   clicks unless its handler played something more specific; a segment already chosen says nothing; a disabled button
   pressed says it is unavailable. Hover sounds only for a real mouse movement: never while dragging, nor when the page
   scrolls under a still pointer */
const ROWS = '.fl-row, .hs-row, .fm-row, input[type=range], input[type=color]';
const HOVER = '.dk, .btn, .kind, .tg, .hm-drop, .lang, .swatch';
const SOFT = `button, a[href], [role=button], [role=tab], [role=option], [role=menuitem], [role=switch], [role=checkbox], .toggle, .check, summary, select, label[for], .toc a, #brand, .search, .tv th[data-col], .lnk, ${ROWS}`;
const CLICKABLE = 'button, a[href], [role=button], [role=tab], [role=option], [role=menuitem], [role=checkbox], summary, label[for], .fi, .toc a, .check';
const CHOICE = '.seg button, [role=tab]', TOGGLE = '.toggle, [role=switch]';
const pre = new WeakMap();
let deadAt = -1e9;
addEventListener('click', e => {
  const el = e.target.closest && e.target.closest(`${TOGGLE}, ${CHOICE}, ${CLICKABLE}`);
  pre.set(e, { el, wasOn: !!(el && el.matches(CHOICE) && el.classList.contains('on')), dis: !!(el && (el.disabled || el.getAttribute('aria-disabled') === 'true')) });
}, true);
addEventListener('click', e => {
  const p = pre.get(e); if (!p || !p.el || !e.isTrusted || p.dis || performance.now() - deadAt < 800) return;
  if (performance.now() - snd.ownAt < 40) return;  /* its handler played its own sound */
  if (p.el.matches(CHOICE)) { if (!p.wasOn) R.sound('tab_switch'); return; }
  if (p.el.matches(TOGGLE)) { R.sound(p.el.classList.contains('on') ? 'toggle_on' : 'toggle_off'); return; }
  if (e.detail > 0 || e.target.matches('button, a[href]')) R.sound('click');
});
/* a disabled button takes no click: the press itself, under the pointer, says it is not available */
addEventListener('pointerdown', e => {
  if (e.button !== 0 || !e.isTrusted) return;
  /* under the pointer and on top: a menu, a dialog's backdrop or a toast over it takes the press, not the button */
  const top = document.elementFromPoint(e.clientX, e.clientY);
  const hit = el => { const r = el.getBoundingClientRect(); return r.width && e.clientX >= r.left && e.clientX <= r.right && e.clientY >= r.top && e.clientY <= r.bottom && top && (top === el || el.contains(top)); };
  const b = R.$$('button[disabled], button[aria-disabled="true"], [role=button][aria-disabled="true"]').find(el => !el.closest('.view:not(.is-on), [hidden]') && hit(el));
  if (b) { deadAt = performance.now(); R.sound('unavailable'); }
}, { capture: true, passive: true });
const SOFT_GAP = 90;
let movedAt = -1e9, scrolledAt = -1e9, hoverAt = -1e9;
addEventListener('pointermove', e => { if (e.isTrusted && (e.movementX || e.movementY)) movedAt = performance.now(); }, { capture: true, passive: true });
addEventListener('scroll', () => { scrolledAt = performance.now(); }, { capture: true, passive: true });
addEventListener('wheel', () => { scrolledAt = performance.now(); }, { capture: true, passive: true });
document.addEventListener('pointerover', e => {
  if (e.pointerType !== 'mouse' || e.buttons || !e.isTrusted) return;
  const t = e.target; if (!t || !t.closest) return;
  const prim = t.closest(HOVER);
  const el = prim || t.closest(SOFT); if (!el || el.disabled || el.getAttribute('aria-disabled') === 'true') return;
  if (e.relatedTarget && el.contains(e.relatedTarget)) return;   /* moving inside it, not entering */
  const now = performance.now();
  if (now - movedAt > 60 || now - scrolledAt < 250) return;      /* the page moved under a still pointer */
  if (prim) { if (R.sound('hover')) hoverAt = now; return; }
  if (now - hoverAt < SOFT_GAP) return;                           /* a primary one just spoke */
  R.sound('hover_soft');
}, { passive: true });

/* ---------- toasts: dark glass, a small planet as the signifier; they sit beside the dock or above it ---------- */
R.toast = (msg, o = {}) => {
  const box = R.$('#toasts'); const el = document.createElement('div'); el.className = 'toast'; if (o.sticky) el.dataset.sticky = '1';
  /* read out by a screen reader: the corner is a polite live region, an error or a warning interrupts */
  if (!box.hasAttribute('aria-live')) { box.setAttribute('aria-live', 'polite'); box.setAttribute('aria-relevant', 'additions'); }
  if (o.sound === 'error' || o.sound === 'warning') el.setAttribute('role', 'alert');
  el.innerHTML = `<span><span class="tm">${R.esc(msg)}</span>${o.sub ? `<span class="tt">${R.esc(o.sub)}</span>` : ''}</span>`;
  el.title = o.sub ? `${msg}\n${o.sub}` : msg;
  let closed = false;
  const close = () => {
    if (closed) return; closed = true; el.dataset.closing = '1';
    R.anim(el, [{ opacity: 1, transform: 'none' }, { opacity: 0, transform: 'translate3d(0,8px,0) scale(.96)' }], { d: 240, e: R.EASE.io })
      .finished.then(() => el.remove(), () => el.remove());
  };
  if (o.action) {
    const b = document.createElement('button'); b.className = 'btn sm'; b.textContent = o.action;
    b.addEventListener('click', () => { close(); o.onAction && o.onAction(); }); el.appendChild(b);
  }
  box.appendChild(el);
  /* at most three on screen: the oldest that is not closing and not a long task's goes first */
  for (const live = () => [...box.children].filter(c => !c.dataset.closing); live().length > 3;) {
    const v = live().find(c => !c.dataset.sticky); if (!v) break; v.dataset.closing = '1'; v.remove();
  }
  R.anim(el, [{ opacity: 0, transform: 'translate3d(0,18px,0) scale(.94)' }, { opacity: 1, transform: 'none' }], { d: 560, e: R.EASE.spring, clear: true });
  if (o.sound !== false) R.sound(o.sound || 'toast');
  /* a sticky toast (a long task) stays until it is closed, and its second line can change */
  if (!o.sticky) setTimeout(close, o.ms || (o.action ? 6500 : 4200));
  return { close, sub: t => { const tt = el.querySelector('.tt'); if (tt) tt.textContent = t; } };
};
R.placeToasts = () => {
  const box = R.$('#toasts'), dock = R.$('#dock'); if (!box || !dock) return;
  /* the dock lives in the left panel: the toasts have the bottom right corner to themselves */
  if (dock.closest('#side')) { box.removeAttribute('data-at'); box.style.setProperty('--tw', `${Math.min(400, innerWidth - 80)}px`); box.style.setProperty('--tb', '22px'); return; }
  const lane = (innerWidth - dock.offsetWidth) / 2 - 36;
  if (lane >= 300) { box.removeAttribute('data-at'); box.style.setProperty('--tw', `${Math.min(400, lane)}px`); box.style.setProperty('--tb', '22px'); }
  else { box.dataset.at = 'above'; box.style.setProperty('--tw', 'min(440px,calc(100vw - 32px))'); box.style.setProperty('--tb', '104px'); }
};
addEventListener('resize', R.placeToasts);

/* ---------- small formatting helpers ---------- */
/* decimals in the language's own way (R.num: 1,5 MB in Spanish, 1.5 MB in English) */
/* a size that rounds up to the next unit is written in it ("1,0 MB", never "1024 KB") */
R.bytes = b => {
  b = +b || 0; if (b < 1024) return `${b} B`;
  const kb = Math.round(b / 1024); if (kb < 1024) return `${kb} KB`;
  return b / 1048576 < 1023.95 ? `${R.num(b / 1048576, 1)} MB` : `${R.num(b / 1073741824, 1)} GB`;
};
R.ago = ms => {
  if (!ms) return '';
  const s = (Date.now() - ms) / 1000;
  if (s < 60) return R.t('just now');
  /* (59 min 40 s is "59 min ago", not "60 min ago"; 23 h 50 min "23 h ago") */
  if (s < 3600) return R.t('{n} min ago', { n: Math.min(59, Math.round(s / 60)) });
  if (s < 86400) return R.t('{n} h ago', { n: Math.min(23, Math.round(s / 3600)) });
  const d = Math.round(s / 86400);
  if (d === 1) return R.t('yesterday');
  if (d < 7) return R.t('{n} days ago', { n: d });
  return new Date(ms).toLocaleDateString(R.i18n.locale, { day: 'numeric', month: 'short', year: d > 300 ? 'numeric' : undefined });
};
R.mb = v => v < .9995 ? `${Math.round(v * 1000)} KB` : `${R.num(v, 1)} MB`;  /* (.9996 is "1.0 MB", not "1000 KB") */
R.ext = name => { const m = /\.([^.]+)$/.exec(name || ''); return m ? m[1].toLowerCase() : ''; };
})();
