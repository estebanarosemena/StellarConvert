/* StellarConvert · the shell and the converter. One frame on every screen, as StellarVisor's: the left panel (#side,
   with the three sections at its foot), the content on the right (#views). Views: Convert (the list of files and what
   they become), Formats (everything it reads and what each one can become), History (what was converted).
   In the app the files are real (R.native, js/native.js); in a plain browser the preview has sample files and its
   "conversions" only move the bars (it says so in the top bar). */
'use strict';
(() => {
const { $, $$, esc, ic, fic, anim, assemble, EASE, toast, t } = R;
const sound = (ev, o) => R.sound(ev, o);
const N = R.native, PREVIEW = R.preview;
const S = R.settings;
const norm = s => String(s).toLowerCase().normalize('NFD').replace(/[̀-ͯ]/g, '');

/* ---------- the catalog: every format, by id; the kinds, in the order they are shown ---------- */
(R.CATALOG || []).forEach(f => { f.name = t(f.name); });
const CAT = new Map((R.CATALOG || []).map(f => [f.id, f]));
const KINDS = [
  ['image', t('Pictures'), 'img'], ['pdf', 'PDF', 'pdf'], ['audio', t('Sound'), 'music'], ['video', t('Video'), 'video'],
  ['document', t('Documents'), 'doc'], ['data', t('Tables and data'), 'sheet'], ['archive', t('Archives'), 'zip'], ['subtitles', t('Subtitles'), 'subs'],
];
const KIND = Object.fromEntries(KINDS.map(([k, n, i]) => [k, { n, i }]));
const KIND_BLURB = {
  image: t('Photos, screenshots, logos and icons. iPhone photos too.'), pdf: t('Its pages as pictures or its text. Several PDFs into one.'),
  audio: t('Songs, recordings and podcasts, with FFmpeg.'), video: t('Films, clips and screen recordings. Or just their sound, or a GIF.'),
  document: t('Markdown, web pages, plain text and Word.'), data: t('CSV, Excel, JSON, YAML, TOML and XML, from one to another.'),
  archive: t('ZIP, 7-Zip and TAR. Or pack any files into one.'), subtitles: t('SRT, WebVTT, ASS, LRC and YouTube’s SBV.'),
};
const fmtName = id => (CAT.get(id) || {}).name || String(id).toUpperCase();
/* the label a target gets on its chip: its usual extension in capitals (JPG, MP3, TAR.GZ) */
const chipName = id => !id ? '?' : id === 'tgz' ? 'TAR.GZ' : id === 'jpg' ? 'JPG' : String(id).toUpperCase();
const kindOfTarget = id => { const f = CAT.get(id); if (f) return f.kind; return { aiff: 'audio', txt: 'document' }[id] || 'image'; };
const PACK = ['zip', '7z', 'tar', 'tgz'];

/* ---------- static icons ---------- */
$('#brandMk').innerHTML = R.mark('brandMk');
$('#addFilesBtn').innerHTML = `${ic('plus')}${t('Add files')}`;
$('#addFolderBtn').innerHTML = `${ic('folder')}${t('Add a folder')}`;
$('#clAdd').innerHTML = `${ic('plus')}${t('Add')}`;
$('#clMore').innerHTML = ic('dots');
$('#sideBtn').innerHTML = ic('panel');
$('#sideAdd').innerHTML = ic('plus');
$('#dropIc').innerHTML = ic('down');
$('#clAll').innerHTML = ic('check');
/* the welcome: drop anything, over two bands that keep passing (every format it reads; what it turns them into) */
function paintDrop() {
  const chip = e => `<span class="mq-c">${fic(R.fileIcon(`x.${e}`))}<i>${esc(e.toUpperCase())}</i></span>`;
  const pair = ([a, b]) => `<span class="mq-c pair">${fic(R.fileIcon(`x.${a}`))}<i>${esc(a.toUpperCase())}</i>${ic('arrow')}${fic(R.fileIcon(`x.${b}`))}<i>${esc(b.toUpperCase())}</i></span>`;
  const PAIRS = [['heic', 'jpg'], ['mp4', 'mp3'], ['pdf', 'png'], ['csv', 'xlsx'], ['docx', 'md'], ['wav', 'flac'], ['srt', 'vtt'], ['png', 'pdf'], ['mov', 'mp4'], ['json', 'yaml'], ['webp', 'jpg'],
    ['xlsx', 'csv'], ['mkv', 'mp4'], ['md', 'docx'], ['m4a', 'mp3'], ['zip', '7z'], ['html', 'docx'], ['gif', 'png'], ['ass', 'srt'], ['jpg', 'webp']];
  /* one of each kind in turn, so the band never shows thirteen pictures in a row */
  const mixed = () => { const by = {}; (R.CATALOG || []).forEach(f => (by[f.kind] = by[f.kind] || []).push(f)); const out = [], ks = Object.values(by);
    for (let i = 0; out.length < (R.CATALOG || []).length; i++) ks.forEach(k => { if (k[i]) out.push(k[i]); }); return out; };
  /* each band twice over, moved by half its width: it never ends */
  const band = (items, rev) => `<span class="mq-row${rev ? ' rev' : ''}"><span class="mq-track" style="--n:${items.length}">${items.join('')}${items.join('')}</span></span>`;
  $('#cvDrop').innerHTML = `<span class="cd-in"><span class="hd-ic">${ic('down')}</span><b>${t('Drop any file here')}</b><small>${t('or click to choose them. Each one keeps its name and gets its new format; the originals stay as they are.')}</small></span>`
    + `<span class="mq" aria-hidden="true">${band(mixed().map(f => chip(f.ext[0])), false)}${band(PAIRS.map(pair), true)}</span>`;
}
paintDrop();
const paintSound = () => { const b = $('#sndBtn'), tip = S.sounds ? t('Mute sounds') : t('Turn on sounds'); b.innerHTML = ic(S.sounds ? 'soundOn' : 'soundOff'); b.title = tip; b.setAttribute('aria-label', tip); };
paintSound();
if (PREVIEW) { const c = $('#pvChip'); c.hidden = false; c.textContent = t('Preview'); c.title = t('In the browser nothing is converted: the bars only show how it looks. The desktop app converts for real.'); }

/* ---------- segmented controls: the sliding indicator ---------- */
function placeInd(box, instant) {
  if (!box) return;
  const ind = $(':scope > .ind', box), on = $(':scope > button.on', box); if (!ind || !on || !on.offsetWidth) return;
  if (instant) ind.style.transition = 'none';
  ind.style.width = `${on.offsetWidth}px`;
  ind.style.transform = `translateX(${on.offsetLeft - 3}px)`;
  if (instant) { void ind.offsetWidth; ind.style.transition = ''; }
}
const layoutInds = instant => $$('.view.is-on .seg, #side .seg').forEach(b => placeInd(b, instant));
addEventListener('resize', () => { layoutInds(true); sideW(R.load('sc.sidew', SIDE_MAX)); });
const segHTML = (key, opts, v) => `<div class="seg" data-opt="${key}"><i class="ind"></i>${opts.map(([val, n]) => `<button data-v="${esc(val)}" class="${String(v) === String(val) ? 'on' : ''}" aria-pressed="${String(v) === String(val)}">${n}</button>`).join('')}</div>`;

const ERRS = {
  not_allowed: () => t('StellarConvert can only write where you chose, or next to the files you added.'),
  no_folder: () => t('The folder for the new files is not there any more.'),
  exists: () => t('A file with that name appeared while converting.'),
  too_big: () => t('The file is too large.'),
  unsupported: () => t('This conversion is not possible.'),
  no_ffmpeg: () => t('Sound and video need FFmpeg.'),
  cancelled: () => t('Stopped.'),
  no_heif: () => t('Windows has no decoder for iPhone photos. Install “HEIF Image Extensions” from the Microsoft Store.'),
  gone: () => t('The file is not there any more.'),
  web: () => t('This conversion is not possible.'),
};
/* "code: detail" from the engine: the code in words, the detail as it came (it names the file's own problem) */
const errText = e => {
  const s = String((e && e.message) || e || ''); const [code, ...rest] = s.split(': ');
  if (/^no_codec/.test(s)) return t('Windows could read the photo but not its picture. Install “HEVC Video Extensions” from the Microsoft Store.');
  if (ERRS[code]) return ERRS[code]() + (rest.length && code !== 'exists' ? ` (${rest.join(': ')})` : '');
  if (s === 'bad_input: there is no sound in this file') return t('This file has no sound to convert.');
  if (s === 'bad_input: there is no picture in this file') return t('This file has no picture to convert.');
  if (code === 'bad_input') return t("It isn't a valid file, or it's damaged.") + (rest.length ? ` (${rest.join(': ')})` : '');
  if (code === 'read') return t("Couldn't read the file.") + (rest.length ? ` (${rest.join(': ')})` : '');
  if (code === 'write') return t("Couldn't write the new file.") + (rest.length ? ` (${rest.join(': ')})` : '');
  if (code === 'ffmpeg') return t('FFmpeg could not convert it.') + (rest.length ? ` (${rest.join(': ')})` : '');
  return s || t('Something went wrong.');
};

/* ================= the list ================= */
const files = new Map();     /* id -> file */
let order = [];              /* ids, in the list's order */
let fid = 0;
const anchor = { i: -1 };
/* the target each kind of format had last: a new PNG becomes what the last PNG became */
const lastTarget = R.load('sc.targets', {});
const firstTarget = f => {
  const fm = CAT.get(f.format); if (!fm) return null;
  const want = lastTarget[fm.id];
  if (want && (fm.to.includes(want) || PACK.includes(want))) return want;
  const pref = { image: ['jpg', 'png'], pdf: ['png'], audio: ['mp3', 'm4a'], video: ['mp4', 'mp3'], document: ['md', 'html', 'txt'], data: ['xlsx', 'csv', 'json'], archive: ['zip', '7z'], subtitles: ['srt', 'vtt'] }[fm.kind] || [];
  return pref.find(p => p !== fm.id && fm.to.includes(p)) || fm.to.find(x => x !== fm.id) || fm.to[0];
};
const tgtsOf = f => { const fm = CAT.get(f.format); return fm ? fm.to : []; };
const sel = () => order.filter(id => files.get(id).sel);
/* the files the right panel speaks about: the selected ones, or every file when none is */
const scope = () => { const s = sel(); return (s.length ? s : order).map(id => files.get(id)); };
const idle = f => f.state === 'idle' || f.state === 'error' || f.state === 'cancelled' || f.state === 'done';
const busy = () => order.some(id => { const s = files.get(id).state; return s === 'queued' || s === 'running'; });

/* paths from a drop, the dialog, the system: the app lists them (a folder gives the files it holds) */
async function addPaths(paths, o = {}) {
  if (!paths || !paths.length) return;
  let items;
  try { items = await N.add(paths); } catch (e) { toast(t("Couldn't add them"), { sub: errText(e), sound: 'error' }); return; }
  addItems(items, o);
}
function addItems(items, o = {}) {
  const have = new Set(order.map(id => files.get(id).path));
  let added = 0, skipped = 0;
  for (const it of items) {
    if (have.has(it.path)) continue;
    have.add(it.path);
    if (!it.format) { skipped++; continue; }
    const id = `f${++fid}`;
    const f = { id, ...it, kind: CAT.get(it.format).kind, target: null, state: 'idle', progress: 0, output: null, outBytes: 0, error: null, note: null, sel: false, thumb: null };
    f.target = firstTarget(f);
    files.set(id, f); order.push(id); added++;
  }
  if (added) {
    sound(o.quiet ? 'click' : 'scan_start');
    if (view !== 'convert') go('convert');
    paintAll({ added: true });
    if (items.length > 4000) toast(t('Only the first 5 000 files were added'), { sound: 'warning' });
  }
  if (skipped && !added) toast(skipped === 1 ? t("StellarConvert doesn't convert that kind of file") : t("StellarConvert doesn't convert those kinds of file"), { sub: t('See every format it reads in Formats.'), sound: 'unavailable', action: t('Formats'), onAction: () => go('formats') });
  else if (skipped) toast(t('{n} files were left out: StellarConvert does not convert them', { n: skipped }), { sound: false });
}
async function pickFiles() {
  if (PREVIEW) { addItems(N.sample()); return; }
  const exts = [...new Set((R.CATALOG || []).flatMap(f => f.ext))];
  try { const ps = await N.pickFiles(t('Add files'), [[t('Everything StellarConvert converts'), exts], [t('All files'), ['*']]]); addPaths(ps); }
  catch (e) { toast(t("Couldn't open the dialog"), { sub: errText(e), sound: 'error' }); }
}
async function pickFolderToAdd() {
  if (PREVIEW) { addItems(N.sample()); return; }
  try { const p = await N.pickFolder(t('Add a folder'), 'add'); if (p) addPaths([p]); }
  catch (e) { toast(t("Couldn't open the dialog"), { sub: errText(e), sound: 'error' }); }
}
function removeFiles(ids) {
  /* a file taken out while it converts stops (its job, not the file, is what the engine knows) */
  const run = ids.map(id => files.get(id)).filter(f => f && (f.state === 'queued' || f.state === 'running'));
  if (run.length) cancelFiles(run, true);
  ids.forEach(id => { const f = files.get(id); if (f && f.thumb) URL.revokeObjectURL(f.thumb); files.delete(id); });
  order = order.filter(id => files.has(id));
  sound('delete'); paintAll();
}
const clearDone = () => removeFiles(order.filter(id => files.get(id).state === 'done'));

/* ---------- the target: the right panel's choice applies to the files it speaks about ---------- */
/* targets every file in scope can become (packing into an archive is open to any file) */
function commonTargets(list) {
  if (!list.length) return [];
  let set = null;
  for (const f of list) { const to = tgtsOf(f); set = set ? set.filter(x => to.includes(x)) : [...to]; }
  for (const p of PACK) if (!set.includes(p)) set.push(p);
  return set;
}
function setTarget(to, list = scope()) {
  let n = 0;
  for (const f of list) {
    if (!(tgtsOf(f).includes(to) || PACK.includes(to))) continue;
    if (f.state === 'queued' || f.state === 'running') continue;
    f.target = to; n++;
    if (f.state === 'done' || f.state === 'error' || f.state === 'cancelled') { f.state = 'idle'; f.error = null; f.progress = 0; }
    // packing is for this run: the next PNG still becomes what PNGs became
    if (tgtsOf(f).includes(to)) lastTarget[f.format] = to;
  }
  R.save('sc.targets', lastTarget);
  if (n) { sound('tab_switch'); paintRows(); paintTo(); }
}

/* ---------- options: per kind, kept between starts ---------- */
const OPTS = Object.assign({ maxSide: 0, rotate: 0, background: '#ffffff', mute: false, fps: 12, delimiter: ',', pretty: true, encoding: 'utf-8', lineEnds: 'lf', level: 6, page: 'fit', dpi: 150, shift: 0, combine: false },
  R.load('sc.opts', {}));
const saveOpts = () => R.save('sc.opts', OPTS);
/* what the engine gets for one job (lib.rs Options) */
function optsFor(f, to) {
  const o = { quality: Math.round(S.quality) };
  const tk = kindOfTarget(to);
  if (f.kind === 'image' || (f.kind === 'pdf' && tk === 'image')) {
    if (OPTS.maxSide > 0) { o.maxWidth = OPTS.maxSide; o.maxHeight = OPTS.maxSide; }
    if (OPTS.rotate) o.rotate = OPTS.rotate;
    if (/^#[0-9a-f]{6}$/i.test(OPTS.background)) o.background = OPTS.background;
    if (to === 'pdf') o.page = OPTS.page;
  }
  if (f.kind === 'audio' || f.kind === 'video') {
    if (S.audioBitrate !== 'auto') o.audioBitrate = +S.audioBitrate;
    o.preset = S.videoPreset;
    if (f.kind === 'video' && OPTS.mute && tk === 'video') o.mute = true;
    if (to === 'gif') o.fps = OPTS.fps;
  }
  if (tk === 'data' || to === 'csv' || to === 'tsv') { if (to === 'csv') o.delimiter = OPTS.delimiter; o.pretty = OPTS.pretty; }
  if (['document', 'subtitles', 'data'].includes(f.kind) && !['xlsx', 'docx'].includes(to)) { o.encoding = OPTS.encoding; o.lineEnds = OPTS.lineEnds; }
  if (f.kind === 'subtitles' && OPTS.shift) o.shift = +OPTS.shift;
  if (PACK.includes(to)) o.level = OPTS.level;
  return o;
}

/* ================= converting ================= */
let jid = 0;
const jobs = new Map();      /* job id -> { files: [file ids], to, web? } */
const outDir = () => (S.outWhere === 'folder' && S.outFolder ? S.outFolder : null);
const isWeb = (f, to) => f.kind === 'pdf' && to !== 'pdf' && !PACK.includes(to);
let runStats = null;         /* the run in progress: how many, done, failed, bytes, when it started */

async function convert(list = null) {
  if (S.outWhere === 'folder' && !S.outFolder) { const p = await pickOutFolder(); if (!p) return; }
  let pool = (list || scope()).filter(f => f.target && (f.state === 'idle' || f.state === 'error' || f.state === 'cancelled'));
  if (!pool.length) { sound('unavailable'); toast(order.length ? t('Everything here is converted. Choose another format to convert again.') : t('Add files first'), { sound: false }); return; }
  /* sound and video need FFmpeg: the others are converted, those wait for it (said, with the way to get it) */
  const needs = f => CAT.get(f.format).ffmpeg && !PACK.includes(f.target);
  if (!ff.path && pool.some(needs)) {
    const wait = pool.filter(needs); pool = pool.filter(f => !needs(f));
    ffNeeded(pool.length ? wait.length : 0);
    if (!pool.length) return;
  }
  /* "all in one": pictures into one PDF, PDFs merged, any files into one archive, each in the list's order */
  const groups = [];
  if (OPTS.combine && pool.length > 1) {
    const by = new Map();
    for (const f of pool) {
      const canOne = PACK.includes(f.target) || (f.target === 'pdf' && (f.kind === 'image' || f.kind === 'pdf'));
      if (!canOne) { groups.push([f]); continue; }
      const k = PACK.includes(f.target) ? `pack:${f.target}` : 'pdf';
      if (!by.has(k)) by.set(k, []); by.get(k).push(f);
    }
    // pictures and PDFs together are not one PDF: each on its own (an archive takes anything)
    for (const [k, g] of by) { if (k === 'pdf' && g.some(f => f.kind === 'image') && g.some(f => f.kind === 'pdf')) g.forEach(f => groups.push([f])); else groups.push(g); }
  } else pool.forEach(f => groups.push([f]));
  const specs = [], webs = [];
  for (const g of groups) {
    const id = `j${++jid}`, f = g[0], to = f.target;
    jobs.set(id, { files: g.map(x => x.id), to, at: Date.now() });
    g.forEach(x => { x.state = 'queued'; x.progress = 0; x.error = null; x.note = null; x.job = id; });
    const name = g.length > 1 ? (to === 'pdf' ? t('Combined') : f.from || t('Archive')) : null;
    if (isWeb(f, to)) webs.push({ id, f, to }); else specs.push({ id, inputs: g.map(x => x.path), to, opts: optsFor(f, to), outDir: outDir(), name });
  }
  runStats = runStats && busy() ? runStats : { total: 0, done: 0, failed: 0, stopped: 0, before: 0, after: 0, at: Date.now() };
  runStats.total += groups.length;
  paintRows(); paintTo(); paintFoot();
  sound('scan_start');
  if (specs.length) N.convert(specs).catch(e => { specs.forEach(s => onJob({ id: s.id, state: 'error', error: String(e) })); });
  webs.forEach(w => webQueue.push(w)); pumpWeb();
}
/* PDF pages are drawn in the interface (js/pdfweb.js), one PDF at a time */
const webQueue = []; let webBusy = false;
async function pumpWeb() {
  if (webBusy) return; const w = webQueue.shift(); if (!w) return;
  webBusy = true;
  const job = jobs.get(w.id);
  if (!job || job.cancel) { webBusy = false; pumpWeb(); return; }
  onJob({ id: w.id, state: 'running', progress: 0 });
  const start = performance.now();
  try {
    if (PREVIEW) {
      for (let p = 0; p <= 1; p += .1) { if (job.cancel) throw 'cancelled'; onJob({ id: w.id, state: 'running', progress: p }); await new Promise(r => setTimeout(r, 160)); }
      onJob({ id: w.id, state: 'done', progress: 1, output: `${w.f.dir}/${w.f.name.replace(/\.pdf$/i, '')} (${t('pages')})/${w.f.name.replace(/\.pdf$/i, '')} 001.${w.to}`, bytes: Math.round(w.f.size * 1.4), note: '12 pages', secs: 1.6 });
    } else {
      const r = await R.pdfweb.convert(w.f, w.to, { outDir: outDir(), quality: S.quality, dpi: OPTS.dpi, cancelled: () => !!job.cancel, progress: p => onJob({ id: w.id, state: 'running', progress: p }) });
      onJob({ id: w.id, state: 'done', progress: 1, output: r.output, folder: r.folder, bytes: r.bytes, note: r.note, secs: (performance.now() - start) / 1000 });
    }
  } catch (e) {
    onJob({ id: w.id, state: String(e) === 'cancelled' ? 'cancelled' : 'error', error: String((e && e.message) || e) });
  }
  webBusy = false; pumpWeb();
}
function cancelFiles(list, quiet) {
  const ids = [...new Set(list.map(f => f.job).filter(Boolean))];
  ids.forEach(id => { const j = jobs.get(id); if (j) j.cancel = true; });
  const engine = ids.filter(id => !webQueue.some(w => w.id === id));
  webQueue.filter(w => ids.includes(w.id)).forEach(w => { webQueue.splice(webQueue.indexOf(w), 1); onJob({ id: w.id, state: 'cancelled' }); });
  if (engine.length) N.cancel(engine).catch(() => {});
  if (!quiet) sound('undo');
}
const cancelAll = () => cancelFiles(order.map(id => files.get(id)).filter(f => f.state === 'queued' || f.state === 'running'));

/* every job's news: its files' rows follow it */
let paintT = 0;
function onJob(e) {
  const job = jobs.get(e.id); if (!job) return;
  const list = job.files.map(id => files.get(id)).filter(Boolean);
  if (e.state === 'running') {
    list.forEach(f => { f.state = 'running'; f.progress = e.progress || 0; });
    if (!paintT) paintT = requestAnimationFrame(() => { paintT = 0; paintProgress(); });
    return;
  }
  if (e.state === 'queued') { list.forEach(f => { f.state = 'queued'; }); return; }
  jobs.delete(e.id);
  const r = runStats || { total: 0, done: 0, failed: 0, stopped: 0, before: 0, after: 0, at: Date.now() };
  if (e.state === 'done') {
    const before = list.reduce((s, f) => s + (f.size || 0), 0);
    list.forEach(f => { f.state = 'done'; f.progress = 1; f.output = e.output; f.outFolder = e.folder || null; f.outBytes = e.bytes || 0; f.note = e.note || null; f.combined = list.length > 1 ? list.length : 0; });
    r.done++; r.before += before; r.after += e.bytes || 0;
    remember({ name: baseName(e.folder || e.output || ''), output: e.output, folder: e.folder || null, from: list.map(f => f.name), fromFmt: list.length ? list[0].format : null, to: job.to, before, after: e.bytes || 0, at: Date.now(), secs: e.secs || 0 });
    if (S.afterDone === 'reveal' && list.length && !busy()) N.reveal(e.folder || e.output).catch(() => {});
  } else if (e.state === 'cancelled') {
    list.forEach(f => { f.state = 'cancelled'; f.progress = 0; });
    r.done++; r.stopped = (r.stopped || 0) + 1;
  } else {
    list.forEach(f => { f.state = 'error'; f.progress = 0; f.error = e.error || 'error'; });
    r.done++; r.failed++;
    if (e.error === 'no_ffmpeg') ffNeeded();
  }
  runStats = r;
  /* many small files end many times a second: their rows, the foot and the panel are drawn once a frame */
  list.forEach(f => jobDirty.add(f));
  if (!busy()) { if (jobPaintT) cancelAnimationFrame(jobPaintT); jobPaintT = 0; jobDirty.clear(); finishRun(); } // finishRun draws everything
  else if (!jobPaintT) jobPaintT = requestAnimationFrame(flushJobs);
}
const jobDirty = new Set(); let jobPaintT = 0;
function flushJobs() {
  if (jobPaintT) { cancelAnimationFrame(jobPaintT); jobPaintT = 0; }
  const list = [...jobDirty].filter(f => files.has(f.id)); jobDirty.clear();
  if (list.length) paintRow(list);
  if (busy()) { paintFoot(); paintTo(); }
}
function finishRun() {
  const r = runStats; runStats = null;
  N.progressBar('none', 0);
  paintAll();
  if (!r || !r.total) return;
  const ok = r.done - r.failed - (r.stopped || 0);
  if (r.failed) toast(r.failed === 1 ? t('One file could not be converted') : t('{n} files could not be converted', { n: r.failed }), { sub: t('The list says why, on each one.'), sound: 'error' });
  else if (ok > 0) {
    const saved = r.before - r.after;
    toast(ok === 1 ? t('Converted') : t('{n} files converted', { n: ok }), { sub: saved > 1024 ? t('{saved} smaller than the originals', { saved: R.bytes(saved) }) : t('In {s} s', { s: R.num((Date.now() - r.at) / 1000, 1) }), sound: 'success', action: t('Show'), onAction: () => { const last = order.map(id => files.get(id)).filter(f => f.state === 'done').pop(); if (last) N.reveal(last.outFolder || last.output).catch(e => toast(t("Couldn't show it"), { sub: errText(e), sound: 'error' })); } });
  }
  if (S.clearDone) setTimeout(clearDone, 1200);
}
if (N.onJob) N.onJob(onJob);

/* ---------- history ---------- */
let histMem = null, histT = 0;
const hist = () => histMem || (histMem = R.load('sc.history', []));
/* written at most every half second while a run adds to it (and at once when the window closes) */
const saveHist = (now) => { clearTimeout(histT); histT = 0; if (now) R.save('sc.history', hist()); else histT = setTimeout(() => saveHist(true), 500); };
addEventListener('pagehide', () => { if (histT) saveHist(true); });
let histPaintT = 0;
function remember(h) {
  if (!S.keepHistory) return;
  const list = hist(); list.unshift(h); if (list.length > 500) list.length = 500; saveHist();
  if (view === 'history' && !histPaintT) histPaintT = setTimeout(() => { histPaintT = 0; paintHistory(); }, 250);
}

/* ================= painting the Convert view ================= */
const baseName = p => { const s = String(p).replace(/[\\/]+$/, ''); const i = Math.max(s.lastIndexOf('\\'), s.lastIndexOf('/')); return i < 0 ? s : s.slice(i + 1); };
const folderName = p => baseName(p) || p;
function paintAll(o = {}) {
  const empty = !order.length;
  const wasEmpty = $('#cvWork').hidden;
  $('#cvEmpty').hidden = !empty; $('#cvWork').hidden = empty;
  paintSide();
  if (empty) { if (!wasEmpty) assemble($('#cvEmpty'), 0, 50); return; }
  paintRows(); paintTo(); paintFoot();
  if (wasEmpty) assemble($('#cvWork'), 0, 60);
  else if (o.added) { const rows = $$('.fl-row', $('#clRows')); rows.slice(-Math.min(rows.length, 12)).forEach((el, i) => anim(el, [{ opacity: 0, transform: 'translate3d(0,8px,0)' }, { opacity: 1, transform: 'none' }], { d: 380, delay: i * 18, e: EASE.spring, clear: true })); }
  pumpThumbs();
}
const fileIc = f => f.thumb ? `<img class="fl-th" src="${f.thumb}" alt="" draggable="false">` : fic(R.fileIcon(f.name), 'fl-fi');
const pct = n => `${Math.round(n * 100)}%`;
/* how the new file's size compares: "68% smaller", "6% bigger", from twice the size "3.2× bigger" */
function sizeDelta(before, after) {
  if (!before || !after) return '';
  const d = after / before - 1;
  if (Math.abs(d) < .005) return t('same size');
  if (d < 0) return t('{p} smaller', { p: `${Math.round(-d * 100)}%` });
  return d >= 1 ? t('{x}× bigger', { x: R.num(d + 1, d + 1 < 10 ? 1 : 0) }) : t('{p} bigger', { p: `${Math.round(d * 100)}%` });
}
function statusHTML(f) {
  if (f.state === 'running' || f.state === 'queued') return `<span class="fl-st run"><span class="bar acc"><span style="--v:${f.progress}"></span></span><small>${f.state === 'queued' ? t('Waiting') : pct(f.progress)}</small></span>`;
  if (f.state === 'done') {
    const delta = f.combined && f.combined > 1 ? t('{n} files in one', { n: f.combined }) : sizeDelta(f.size, f.outBytes);
    return `<span class="fl-st ok"${f.note ? ` title="${esc(noteText(f.note))}"` : ''}>${ic('check')}<small>${f.combined > 1 ? esc(baseName(f.output || '')) : f.outBytes ? `${R.bytes(f.size)} → ${R.bytes(f.outBytes)}` : t('Done')}${delta ? ` · ${delta}` : ''}${f.note ? ` · ${esc(noteText(f.note))}` : ''}</small></span>`;
  }
  if (f.state === 'error') return `<span class="fl-st bad" title="${esc(errText(f.error))}">${ic('alert')}<small>${esc(errText(f.error))}</small></span>`;
  if (f.state === 'cancelled') return `<span class="fl-st"><small>${R.bytes(f.size)} · ${t('Stopped')}</small></span>`;
  return '';
}
/* the engine's notes are in English: the ones it says often are translated here */
/* the engine's notes are fixed English sentences, one per line: each is said in the interface's language */
const NOTES = {
  'Only the first frame was kept': () => t('Only the first frame was kept'),
  'No text in this PDF: its pages are pictures': () => t('No text in this PDF: its pages are pictures'),
  'TOML needs a table at the top: the data was put under “items”': () => t('TOML needs a table at the top: the data was put under “items”'),
  'The document was rewritten with simple formatting': () => t('The document was rewritten with simple formatting'),
  'Pictures in the document were left out': () => t('Pictures in the document were left out'),
};
const NOTE_RE = [
  [/^(\d+) pages$/, m => t('{n} pages', { n: m[1] })],
  [/^(\d+) sheets: only “(.+)” was converted$/, m => t('{n} sheets: only “{name}” was converted', { n: m[1], name: m[2] })],
  [/^Only the list “(.+)” was converted$/, m => t('Only the list “{name}” was converted', { name: m[1] })],
  [/^(\d+) cells held more than (\d+) characters, Excel's limit: they were cut$/, m => t('{n} cells held more than {max} characters, Excel’s limit: they were cut', { n: m[1], max: m[2] })],
  [/^(\d+) YAML documents became one list$/, m => t('{n} YAML documents became one list', { n: m[1] })],
  [/^(\d+) empty values \(null\) were left out: TOML can't hold them$/, m => t('{n} empty values were left out: TOML can’t hold them', { n: m[1] })],
  [/^1 subtitle ended before the start and was left out$/, () => t('One subtitle ended before the start and was left out')],
  [/^(\d+) subtitles ended before the start and were left out$/, m => t('{n} subtitles ended before the start and were left out', { n: m[1] })],
  [/^(\d+) entries with unsafe paths were skipped$/, m => t('{n} entries with unsafe paths were skipped', { n: m[1] })],
  [/^(\d+) links were not copied$/, m => t('{n} links were not copied', { n: m[1] })],
];
const noteOne = n => { if (NOTES[n]) return NOTES[n](); for (const [re, f] of NOTE_RE) { const m = re.exec(n); if (m) return f(m); } return n; };
const noteText = n => String(n).split('\n').filter(Boolean).map(noteOne).join(' · ');
function rowHTML(f, i) {
  const fm = CAT.get(f.format);
  const tg = f.target ? `<button class="fl-tg" data-tg="${f.id}" aria-label="${esc(t('Convert to {f}', { f: chipName(f.target) }))}" aria-haspopup="menu">${chipName(f.target)}${ic('chev')}</button>` : '';
  const acts = f.state === 'done'
    ? `<button class="fl-a" data-fa="open" aria-label="${esc(t('Open'))}" title="${esc(t('Open'))}">${ic('open')}</button><button class="fl-a" data-fa="reveal" aria-label="${esc(t('Show in folder'))}" title="${esc(t('Show in folder'))}">${ic('folder')}</button>`
    : f.state === 'running' || f.state === 'queued' ? `<button class="fl-a" data-fa="stop" aria-label="${esc(t('Stop'))}" title="${esc(t('Stop'))}">${ic('stop')}</button>` : '';
  return `<div class="fl-row s-${f.state}${f.sel ? ' sel' : ''}" data-id="${f.id}" data-i="${i}" id="row-${f.id}" role="option" aria-selected="${f.sel}">
    <button class="check${f.sel ? ' on' : ''}" data-fa="sel" role="checkbox" aria-checked="${f.sel}" aria-label="${esc(t('Select {name}', { name: f.name }))}" tabindex="-1">${ic('check')}</button>
    <span class="fl-ic">${fileIc(f)}</span>
    <span class="fl-t"><b title="${esc(f.path)}">${esc(f.name)}</b>${f.state === 'idle' ? `<small>${esc(f.from ? `${f.from} · ` : '')}${R.bytes(f.size)}${fm && fm.ffmpeg && f.dur ? ` · ${durText(f.dur)}` : ''}</small>` : statusHTML(f)}</span>
    <span class="fl-fmt"><span class="fl-from">${esc(chipName(f.format))}</span>${ic('arrow')}${tg}</span>
    <span class="fl-acts">${acts}<button class="fl-a" data-fa="remove" aria-label="${esc(t('Remove from the list'))}" title="${esc(t('Remove from the list'))}">${ic('x')}</button></span>
  </div>`;
}
const durText = s => { s = Math.round(s); const h = Math.floor(s / 3600), m = Math.floor(s % 3600 / 60), x = s % 60; return h ? `${h}:${String(m).padStart(2, '0')}:${String(x).padStart(2, '0')}` : `${m}:${String(x).padStart(2, '0')}`; };
const rows = $('#clRows');
function paintRows() {
  const st = rows.scrollTop;
  rows.innerHTML = order.map((id, i) => rowHTML(files.get(id), i)).join('');
  rows.scrollTop = st;
  const at = order[anchor.i]; if (at) { rows.setAttribute('aria-activedescendant', `row-${at}`); const el = $(`#row-${at}`, rows); if (el) el.classList.add('kb'); } else rows.removeAttribute('aria-activedescendant');
  paintHead();
}
/* only the selection changed: the rows stay, their marks follow (a thousand rows drawn again took most of a second) */
function paintSel() {
  for (const el of rows.children) {
    const f = files.get(el.dataset.id); if (!f) continue;
    const on = !!f.sel;
    if (el.classList.contains('sel') !== on) {
      el.classList.toggle('sel', on); el.setAttribute('aria-selected', on);
      const c = el.firstElementChild; c.classList.toggle('on', on); c.setAttribute('aria-checked', on);
    }
  }
  const kb = $('.fl-row.kb', rows); if (kb) kb.classList.remove('kb');
  const at = order[anchor.i]; if (at) { rows.setAttribute('aria-activedescendant', `row-${at}`); const el = $(`#row-${at}`, rows); if (el) el.classList.add('kb'); } else rows.removeAttribute('aria-activedescendant');
  paintHead();
}
function paintRow(list) {
  /* many at once (a run of small files): the list in one go is far quicker than row by row, and nobody follows forty animations */
  if (list.length > 40) { paintRows(); paintSide(); return; }
  for (const f of list) {
    const el = $(`.fl-row[data-id="${f.id}"]`, rows); if (!el) continue;
    const tmp = document.createElement('div'); tmp.innerHTML = rowHTML(f, +el.dataset.i); const nu = tmp.firstElementChild;
    el.replaceWith(nu);
    if (f.state === 'done') anim($('.fl-st', nu), [{ opacity: 0, transform: 'translate3d(-6px,0,0)' }, { opacity: 1, transform: 'none' }], { d: 420, e: EASE.spring, clear: true });
  }
  paintHead(); paintSide();
}
/* only the bars move while it runs (the rows are not drawn again) */
function paintProgress() {
  for (const id of order) {
    const f = files.get(id); if (f.state !== 'running') continue;
    const el = $(`.fl-row[data-id="${id}"]`, rows); if (!el) continue;
    if (!el.classList.contains('s-running')) { paintRow([f]); continue; }
    const b = $('.bar>span', el), s = $('.fl-st small', el);
    if (b) b.style.setProperty('--v', f.progress); if (s) s.textContent = pct(f.progress);
  }
  paintFoot();
}
function paintHead() {
  const n = order.length, s = sel().length, size = order.reduce((a, id) => a + (files.get(id).size || 0), 0);
  $('#clTitle').textContent = n === 1 ? t('1 file') : t('{n} files', { n: R.num(n) });
  $('#clSub').textContent = s ? t('{n} selected', { n: s }) : R.bytes(size);
  const all = $('#clAll'), on = n > 0 && s === n;
  all.classList.toggle('on', on); all.classList.toggle('some', s > 0 && !on); all.setAttribute('aria-checked', on ? 'true' : s ? 'mixed' : 'false');
}
function paintFoot() {
  const foot = $('#clFoot');
  const live = order.map(id => files.get(id)).filter(f => f.state === 'running' || f.state === 'queued');
  if (!live.length && !runStats) { foot.innerHTML = ''; foot.hidden = true; return; }
  foot.hidden = false;
  const r = runStats || { total: 0, done: 0 };
  /* the run's progress: finished jobs, plus the share of the ones running */
  const jobsLive = new Map(); live.forEach(f => { if (!jobsLive.has(f.job)) jobsLive.set(f.job, f.state === 'running' ? f.progress : 0); });
  const prog = r.total ? Math.min(1, (r.done + [...jobsLive.values()].reduce((a, v) => a + v, 0)) / r.total) : 0;
  foot.innerHTML = `<span class="cf-t"><b>${t('Converting {a} of {b}', { a: Math.min(r.total, r.done + 1), b: r.total })}</b><small>${pct(prog)}</small></span><span class="bar acc"><span style="--v:${prog}"></span></span><button class="btn ghost sm" data-act="stopAll">${ic('stop')}${t('Stop all')}</button>`;
  N.progressBar('normal', prog * 100);
}
/* thumbnails of pictures, a few at a time, for the rows on screen */
let thumbBusy = 0;
function pumpThumbs() {
  if (PREVIEW) return;
  for (const id of order) {
    if (thumbBusy >= 3) return;
    const f = files.get(id);
    if (f.kind !== 'image' || f.thumb !== null || f.format === 'svg') continue;
    f.thumb = '';
    thumbBusy++;
    N.thumb(f.path, 72).then(url => { f.thumb = url || ''; if (url) { const el = $(`.fl-row[data-id="${id}"] .fl-ic`, rows); if (el) el.innerHTML = fileIc(f); } }, () => {})
      .finally(() => { thumbBusy--; pumpThumbs(); });
  }
}

/* ---------- the right panel: what the files in scope become, how, and the button ---------- */
const TG_GROUP = [['image', t('Pictures')], ['document', t('Documents')], ['pdf', 'PDF'], ['audio', t('Sound')], ['video', t('Video')], ['data', t('Tables and data')], ['subtitles', t('Subtitles')]];
function paintTo() {
  const box = $('#cvTo'), list = scope(); if (!list.length) { box.innerHTML = ''; return; }
  const s = sel().length, targets = commonTargets(list);
  const cur = [...new Set(list.map(f => f.target))];
  const kinds = [...new Set(list.map(f => f.kind))];
  const groups = TG_GROUP.map(([k, n]) => [n, targets.filter(x => !PACK.includes(x) && (x === 'pdf' ? k === 'pdf' : kindOfTarget(x) === k))]).filter(([, l]) => l.length);
  groups.push([t('Pack into an archive'), PACK]);
  const chip = id => `<button class="tg${cur.length === 1 && cur[0] === id ? ' on' : cur.includes(id) ? ' part' : ''}" data-to="${id}" aria-pressed="${cur.includes(id)}" title="${esc(fmtName(id))}">${chipName(id)}</button>`;
  const one = cur.length === 1 ? cur[0] : null;
  const canCombine = list.length > 1 && one && (PACK.includes(one) || (one === 'pdf' && list.every(f => f.kind === 'image' || f.kind === 'pdf') && !(list.some(f => f.kind === 'image') && list.some(f => f.kind === 'pdf'))));
  const pdfMerge = one === 'pdf' && list.every(f => f.kind === 'pdf');
  const ready = list.filter(f => f.target && (f.state === 'idle' || f.state === 'error' || f.state === 'cancelled'));
  const outs = canCombine && OPTS.combine ? 1 : ready.length;
  const needFf = ready.some(f => CAT.get(f.format).ffmpeg && !PACK.includes(f.target)) && !ff.path;
  const running = busy();
  box.innerHTML = `<div class="ct-h"><h3>${t('Convert to')}</h3><span>${s ? (s === 1 ? t('The selected file') : t('The {n} selected files', { n: s })) : list.length === 1 ? t('This file') : t('All {n} files', { n: list.length })}</span></div>
    <div class="ct-scroll sf">
      ${groups.map(([n, l]) => `<div class="ct-g"><h5>${n}</h5><div class="tgs">${l.map(chip).join('')}</div></div>`).join('')}
      ${cur.length > 1 ? `<p class="ct-mix">${t('These files go to different formats. Choose one to give them all the same.')}</p>` : ''}
      ${canCombine ? `<div class="ct-o"><h5>${t('Result')}</h5>${segHTML('combine', [['false', pdfMerge ? t('Leave them apart') : t('One for each file')], ['true', PACK.includes(one) ? t('All in one archive') : t('All in one PDF')]], OPTS.combine)}</div>` : ''}
      ${optionsHTML(list, one, kinds)}
      <div class="ct-o"><h5>${t('New files go')}</h5>${segHTML('outWhere', [['beside', t('Next to the originals')], ['folder', t('In a folder')]], S.outWhere)}
        ${S.outWhere === 'folder' ? `<button class="ct-folder" data-act="outFolder">${ic('folder')}<span>${S.outFolder ? esc(folderName(S.outFolder)) : t('Choose a folder')}</span>${S.outFolder ? `<small>&lrm;${esc(S.outFolder)}&lrm;</small>` : ''}</button>` : ''}</div>
      ${needFf ? `<div class="ct-warn">${ic('alert')}<span><b>${t('Sound and video need FFmpeg')}</b><small>${ff.can_download ? t('A free program that StellarConvert can download for you (about 90 MB, once).') : t('Install it with your system’s package manager, then look for it again.')}</small></span><button class="btn sec sm" data-act="ffGet">${ff.can_download ? t('Download') : t('How')}</button></div>` : ''}
    </div>
    <div class="ct-go">${running ? `<button class="btn sec lg ct-stop" data-act="stopAll" title="${esc(t('Stop all'))}" aria-label="${esc(t('Stop all'))}">${ic('stop')}</button>` : ''}<button class="btn pri lg" data-act="convert"${ready.length ? '' : ' aria-disabled="true"'}>${ic('convert')}${!ready.length ? (list.every(f => f.state === 'done') ? t('Already converted') : t('Nothing to convert')) : outs === 1 ? (one ? t('Convert to {f}', { f: chipName(one) }) : t('Convert')) : t('Convert {n} files', { n: R.num(outs) })}<span class="kbd">Ctrl Enter</span></button></div>`;
  requestAnimationFrame(() => $$('.seg', box).forEach(b => placeInd(b, true)));
}
function optionsHTML(list, one, kinds) {
  const k = kinds.length === 1 ? kinds[0] : null, tk = one ? kindOfTarget(one) : null, out = [];
  if ((k === 'image' || (k === 'pdf' && tk === 'image')) && one && !PACK.includes(one)) {
    if (k === 'pdf') out.push(`<div class="ct-o"><h5>${t('Page resolution')}</h5>${segHTML('dpi', [['72', '72 dpi'], ['150', '150 dpi'], ['300', '300 dpi']], OPTS.dpi)}</div>`);
    else {
      out.push(`<div class="ct-o"><h5>${t('Size')}</h5>${segHTML('maxSide', [['0', t('Original')], ['3840', '4K'], ['1920', '1920'], ['1280', '1280'], ['640', '640']], OPTS.maxSide)}<small class="ct-n">${OPTS.maxSide ? t('The longer side, at most {n} px. Pictures are never made bigger.', { n: OPTS.maxSide }) : t('The same pixels as the original.')}</small></div>`);
      out.push(`<div class="ct-o"><h5>${t('Turn')}</h5>${segHTML('rotate', [['0', t('No')], ['90', '90°'], ['180', '180°'], ['270', '270°']], OPTS.rotate)}</div>`);
      if (one === 'pdf') out.push(`<div class="ct-o"><h5>${t('Page')}</h5>${segHTML('page', [['fit', t('The picture’s size')], ['a4', 'A4'], ['letter', t('Letter')]], OPTS.page)}</div>`);
      if (['jpg', 'bmp'].includes(one)) out.push(`<div class="ct-o ct-row"><h5>${t('Background for transparency')}</h5><input type="color" class="ct-color" data-opt-c="background" value="${esc(OPTS.background)}" aria-label="${esc(t('Background for transparency'))}"></div>`);
    }
    if (['jpg', 'webp'].includes(one)) out.push(`<p class="ct-n">${t('Quality {q} (Settings › Conversion).', { q: Math.round(S.quality) })}</p>`);
  }
  if (k === 'video' && tk === 'video') out.push(`<div class="ct-o ct-row"><h5>${t('Without sound')}</h5><button class="toggle${OPTS.mute ? ' on' : ''}" role="switch" aria-checked="${OPTS.mute}" data-opt-t="mute" aria-label="${esc(t('Without sound'))}"><i></i></button></div>`);
  if (k === 'video' && one === 'gif') out.push(`<div class="ct-o"><h5>${t('Frames per second')}</h5>${segHTML('fps', [['8', '8'], ['12', '12'], ['15', '15'], ['24', '24']], OPTS.fps)}<small class="ct-n">${t('GIFs get big fast: a short clip at 12 is usually enough.')}</small></div>`);
  if ((k === 'video' || k === 'audio') && tk && tk !== 'archive') out.push(`<p class="ct-n">${t('Quality: {p} video, {b} sound (Settings › Conversion).', { p: { small: t('smaller'), balanced: t('balanced'), quality: t('best quality') }[S.videoPreset], b: S.audioBitrate === 'auto' ? t('automatic') : `${S.audioBitrate} kbps` })}</p>`);
  if (one === 'csv') out.push(`<div class="ct-o"><h5>${t('Separator')}</h5>${segHTML('delimiter', [[',', t('Comma')], [';', t('Semicolon')], ['\t', t('Tab')], ['|', '|']], OPTS.delimiter)}<small class="ct-n">${t('Excel in many languages expects a semicolon.')}</small></div>`);
  if (['json', 'xml'].includes(one)) out.push(`<div class="ct-o ct-row"><h5>${t('Indented')}</h5><button class="toggle${OPTS.pretty ? ' on' : ''}" role="switch" aria-checked="${OPTS.pretty}" data-opt-t="pretty" aria-label="${esc(t('Indented'))}"><i></i></button></div>`);
  if (k && ['document', 'subtitles', 'data'].includes(k) && one && !['xlsx', 'docx', 'pdf'].includes(one) && !PACK.includes(one)) {
    out.push(`<div class="ct-o"><h5>${t('Text encoding')}</h5>${segHTML('encoding', [['utf-8', 'UTF-8'], ['utf-8-bom', t('UTF-8 with BOM')], ['windows-1252', 'Windows-1252']], OPTS.encoding)}</div>`);
    out.push(`<div class="ct-o"><h5>${t('Line ends')}</h5>${segHTML('lineEnds', [['lf', 'LF (macOS, Linux)'], ['crlf', 'CRLF (Windows)']], OPTS.lineEnds)}</div>`);
  }
  if (k === 'subtitles' && tk === 'subtitles') out.push(`<div class="ct-o ct-row"><h5>${t('Shift every line')}</h5><label class="ct-num"><input type="number" step="0.1" data-opt-n="shift" value="${+OPTS.shift || 0}" aria-label="${esc(t('Seconds'))}"><span>s</span></label></div>`);
  if (one && PACK.includes(one)) out.push(`<div class="ct-o"><h5>${t('Compression')}</h5>${segHTML('level', [['1', t('Fast')], ['6', t('Normal')], ['9', t('Smallest')]], OPTS.level)}</div>`);
  return out.join('');
}

/* ---------- the left panel ---------- */
function paintSide() {
  const by = {}; order.forEach(id => { const f = files.get(id); by[f.kind] = (by[f.kind] || 0) + 1; });
  const kinds = $('#kinds');
  if (!order.length) kinds.innerHTML = `<p class="sp-empty">${t('Nothing yet. Drop files on the window, or add them.')}</p>`;
  else kinds.innerHTML = `<button class="si" data-kind="*">${ic('layers2')}<span class="si-t"><b>${t('Everything')}</b></span><span class="cnt">${R.num(order.length)}</span></button>`
    + KINDS.filter(([k]) => by[k]).map(([k, n, i]) => `<button class="si" data-kind="${k}">${ic(i)}<span class="si-t"><b>${n}</b></span><span class="cnt">${R.num(by[k])}</span></button>`).join('');
  $('#outSide').innerHTML = `<button class="si" data-act="outSide">${ic(S.outWhere === 'folder' ? 'folder' : 'copy')}<span class="si-t"><b>${S.outWhere === 'folder' ? (S.outFolder ? esc(folderName(S.outFolder)) : t('Choose a folder')) : t('Next to the originals')}</b><small>${S.outWhere === 'folder' && S.outFolder ? esc(S.outFolder) : t('The originals stay as they are')}</small></span></button>`;
  const low = $('#sideLow');
  const h = hist();
  low.innerHTML = h.length ? `<h5><span>${t('Last converted')}</span><button class="sp-more" data-go-hist>${t('See all')}</button></h5><div class="sp-list">${h.slice(0, 4).map((x, i) => `<button class="si" data-hist="${i}">${fic(R.fileIcon(x.name || ''))}<span class="si-t"><b>${esc(x.name)}</b><small>${esc(R.ago(x.at))}</small></span></button>`).join('')}</div>` : '';
}
$('#kinds').addEventListener('click', e => {
  const b = e.target.closest('[data-kind]'); if (!b) return;
  const k = b.dataset.kind;
  order.forEach(id => { const f = files.get(id); f.sel = k !== '*' && f.kind === k; });
  sound('tab_switch'); paintRows(); paintTo();
  if (view !== 'convert') go('convert');
});
$('#sideLow').addEventListener('click', e => {
  if (e.target.closest('[data-go-hist]')) { go('history'); return; }
  const b = e.target.closest('[data-hist]'); if (!b) return;
  const h = hist()[+b.dataset.hist]; if (h) N.reveal(h.folder || h.output).catch(err => toast(t("Couldn't show it"), { sub: errText(err), sound: 'error' }));
});
$('#sideAdd').addEventListener('click', pickFiles);

/* ---------- the list: clicks, selection, the target menu ---------- */
function toggleSel(f, on = !f.sel) { f.sel = on; }
rows.addEventListener('click', e => {
  const row = e.target.closest('.fl-row'); if (!row) return;
  if (!e.target.closest('button')) rows.focus({ preventScroll: true });
  const f = files.get(row.dataset.id); if (!f) return;
  const a = e.target.closest('[data-fa]'), tg = e.target.closest('[data-tg]');
  if (tg) { targetMenu(tg, [f]); return; }
  if (a) {
    const k = a.dataset.fa;
    if (k === 'remove') { removeFiles([f.id]); return; }
    if (k === 'stop') { cancelFiles([f]); return; }
    if (k === 'open') { N.open(f.output).catch(err => toast(t("Couldn't open it"), { sub: errText(err), sound: 'error' })); return; }
    if (k === 'reveal') { N.reveal(f.outFolder || f.output).catch(err => toast(t("Couldn't show it"), { sub: errText(err), sound: 'error' })); return; }
    if (k === 'sel') { rows.focus({ preventScroll: true }); toggleSel(f); anchor.i = +row.dataset.i; paintSel(); paintTo(); return; }
  }
  /* a click picks one row; Ctrl adds or removes it; Shift takes the range from the last one clicked */
  const i = +row.dataset.i;
  if (e.shiftKey && anchor.i >= 0) { const [a1, b1] = [Math.min(anchor.i, i), Math.max(anchor.i, i)]; order.forEach((id, j) => { files.get(id).sel = j >= a1 && j <= b1; }); }
  else if (e.ctrlKey || e.metaKey) { toggleSel(f); anchor.i = i; }
  else { const only = f.sel && sel().length === 1; order.forEach(id => { files.get(id).sel = false; }); f.sel = !only; anchor.i = i; }
  paintSel(); paintTo();
});
rows.addEventListener('dblclick', e => { const row = e.target.closest('.fl-row'); const f = row && files.get(row.dataset.id); if (f && f.state === 'done') N.open(f.output).catch(() => {}); });
rows.addEventListener('contextmenu', e => {
  const row = e.target.closest('.fl-row'); if (!row) return; e.preventDefault();
  const f = files.get(row.dataset.id); if (!f.sel) { order.forEach(id => { files.get(id).sel = false; }); f.sel = true; paintRows(); paintTo(); }
  const list = scope();
  showMenu(e.clientX, e.clientY, [
    f.state === 'done' && ['open', t('Open the new file'), () => N.open(f.output).catch(err => toast(t("Couldn't open it"), { sub: errText(err), sound: 'error' }))],
    f.state === 'done' && ['folder', t('Show the new file in its folder'), () => N.reveal(f.outFolder || f.output).catch(() => {})],
    ['convert', list.length > 1 ? t('Convert these {n}', { n: list.length }) : t('Convert'), () => convert(list), 'Ctrl Enter'],
    ['folder', t('Show the original in its folder'), () => N.reveal(f.path).catch(err => toast(t("Couldn't show it"), { sub: errText(err), sound: 'error' }))],
    ['copy', t('Copy the path'), () => { if (navigator.clipboard) navigator.clipboard.writeText(f.path).catch(() => {}); sound('copy'); toast(t('Path copied'), { sub: f.path, sound: false }); }],
    'sep',
    ['trash', list.length > 1 ? t('Remove {n} from the list', { n: list.length }) : t('Remove from the list'), () => removeFiles(list.map(x => x.id)), t('The files themselves stay')],
  ].filter(Boolean));
});
$('#clAll').addEventListener('click', () => { const all = sel().length !== order.length; order.forEach(id => { files.get(id).sel = all; }); paintSel(); paintTo(); });
function targetMenu(btn, list) {
  const targets = commonTargets(list), r = btn.getBoundingClientRect();
  const cur = list.length === 1 || new Set(list.map(f => f.target)).size === 1 ? list[0].target : null;
  /* "JPG · JPEG", but "MP3" alone where the name is the same */
  const label = x => (norm(fmtName(x)) === norm(chipName(x)) ? chipName(x) : `${chipName(x)} · ${fmtName(x)}`);
  const item = (x, sub) => [x === cur ? 'check' : null, label(x), () => setTarget(x, list), sub, x === cur ? 'acc' : ''];
  showMenu(r.left, r.bottom + 4, [...targets.filter(x => !PACK.includes(x)).map(x => item(x)), 'sep', ...PACK.map(x => item(x, t('Pack into an archive')))], btn);
}
rows.addEventListener('keydown', e => {
  if (!order.length) return;
  const cur = Math.max(0, anchor.i);
  if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
    e.preventDefault(); const i = Math.max(0, Math.min(order.length - 1, cur + (e.key === 'ArrowDown' ? 1 : -1)));
    if (!e.shiftKey) order.forEach(id => { files.get(id).sel = false; });
    files.get(order[i]).sel = true; anchor.i = i; sound('focus_move'); paintRows(); paintTo();
    const el = $(`.fl-row[data-i="${i}"]`, rows); if (el) el.scrollIntoView({ block: 'nearest' });
  } else if (e.key === 'Delete') { e.preventDefault(); const s = sel(); if (s.length) removeFiles(s); }
  else if (e.key === ' ') { e.preventDefault(); const f = files.get(order[cur]); if (f) { toggleSel(f); paintSel(); paintTo(); } }
});

/* the right panel's controls */
$('#cvTo').addEventListener('click', e => {
  const tg = e.target.closest('[data-to]'); if (tg) { setTarget(tg.dataset.to); return; }
  const tog = e.target.closest('[data-opt-t]');
  if (tog) { const k = tog.dataset.optT; OPTS[k] = !OPTS[k]; saveOpts(); tog.classList.toggle('on', OPTS[k]); tog.setAttribute('aria-checked', OPTS[k]); sound(OPTS[k] ? 'toggle_on' : 'toggle_off'); return; }
  const b = e.target.closest('[data-opt] button'); if (!b || b.classList.contains('on')) return;
  const box = b.closest('[data-opt]'), k = box.dataset.opt, v = b.dataset.v;
  $$(':scope > button', box).forEach(x => { x.classList.toggle('on', x === b); x.setAttribute('aria-pressed', x === b); }); placeInd(box);
  sound('tab_switch');
  if (k === 'outWhere') { S.outWhere = v; R.saveSettings(); if (v === 'folder' && !S.outFolder) pickOutFolder(); else { paintSide(); setTimeout(paintTo, 180); } return; }
  if (k === 'combine') OPTS.combine = v === 'true';
  else if (['maxSide', 'rotate', 'fps', 'level', 'dpi'].includes(k)) OPTS[k] = +v;
  else OPTS[k] = v;
  saveOpts();
  if (k === 'combine' || k === 'maxSide') setTimeout(paintTo, 180);
});
$('#cvTo').addEventListener('input', e => {
  const c = e.target.closest('[data-opt-c]'); if (c) { OPTS[c.dataset.optC] = c.value; saveOpts(); return; }
  const n = e.target.closest('[data-opt-n]'); if (n) { const v = parseFloat(n.value); OPTS[n.dataset.optN] = isFinite(v) ? Math.max(-36000, Math.min(36000, v)) : 0; saveOpts(); }
});

/* the folder new files go to (Settings and the right panel) */
async function pickOutFolder() {
  let p = null;
  try { p = await N.pickFolder(t('Where the new files go'), 'out'); } catch (e) { toast(t("Couldn't open the dialog"), { sub: errText(e), sound: 'error' }); }
  if (p) { S.outFolder = p; S.outWhere = 'folder'; R.saveSettings(); sound('success'); }
  else if (!S.outFolder) { S.outWhere = 'beside'; R.saveSettings(); }
  paintSide(); if (order.length) paintTo();
  return p;
}
R.pickOutFolder = pickOutFolder;

/* ================= FFmpeg ================= */
let ff = { path: null, can_download: !PREVIEW && /Windows/.test(navigator.userAgent), busy: null, done: 0, total: 0 };
const ffDl = () => N.ffmpeg.download().then(() => { toast(t('FFmpeg is ready'), { sub: t('Sound and video can be converted now.'), sound: 'success' }); }, e => { if (String(e) !== 'cancelled') toast(t("Couldn't download FFmpeg"), { sub: errText(e), sound: 'error' }); });
function ffNeeded(waiting = 0) {
  if (ff.busy) { toast(t('FFmpeg is downloading'), { sub: t('Convert again once it is ready.'), sound: 'warning' }); return; }
  const title = waiting === 1 ? t('One file waits for FFmpeg') : waiting > 1 ? t('{n} files wait for FFmpeg', { n: waiting }) : t('Sound and video need FFmpeg');
  if (ff.can_download) toast(title, { sub: t('A free program StellarConvert can download for you (about 90 MB, once).'), sound: 'warning', action: t('Download'), onAction: ffDl });
  else toast(title, { sub: /Mac/.test(navigator.userAgent) ? t('Install it with Homebrew: brew install ffmpeg. Then look for it again in Settings.') : t('Install it with your package manager (for example: sudo apt install ffmpeg). Then look for it again in Settings.'), sound: 'warning', action: t('Settings'), onAction: () => R.openSettings('convert') });
}
function ffPaint(box) {
  box = box || $('#ffState'); if (!box) return;
  const src = { chosen: t('the one you chose'), downloaded: t('downloaded by StellarConvert'), beside: t('next to the program'), system: t('the system’s') }[ff.source] || '';
  let html;
  if (ff.busy) {
    const p = ff.total ? ff.done / ff.total : 0;
    html = `<div class="ff-row"><span class="su-spin"></span><span class="ff-t"><b>${{ find: t('Looking for the latest build…'), download: t('Downloading FFmpeg…'), check: t('Checking the download…'), unpack: t('Unpacking…') }[ff.busy] || t('Downloading FFmpeg…')}</b><small>${ff.total ? `${R.bytes(ff.done)} / ${R.bytes(ff.total)}` : ''}</small><span class="bar acc"><span style="--v:${p}"></span></span></span><button class="btn ghost sm" data-ff="cancel">${t('Cancel')}</button></div>`;
  } else if (ff.path) {
    html = `<div class="ff-row">${ic('check')}<span class="ff-t"><b>${esc((ff.version || 'FFmpeg').replace(/^ffmpeg version\s*/i, 'FFmpeg ').split(' Copyright')[0])}</b><small>${esc(src)}${src ? ' · ' : ''}${esc(ff.path)}</small></span></div>
      <div class="ff-acts"><button class="btn sec sm" data-ff="choose">${ic('folder')}${t('Use another')}</button><button class="btn ghost sm" data-ff="find">${ic('refresh')}${t('Look again')}</button>${ff.source === 'downloaded' || ff.source === 'chosen' ? `<button class="btn ghost sm" data-ff="remove">${ic('trash')}${ff.source === 'downloaded' ? t('Delete it') : t('Forget it')}</button>` : ''}</div>`;
  } else {
    html = `<div class="ff-row warn">${ic('alert')}<span class="ff-t"><b>${t('FFmpeg is not installed')}</b><small>${ff.can_download ? t('Sound and video are converted with FFmpeg, a free program. StellarConvert can download it from GitHub (about 90 MB) and check it.') : /Mac/.test(navigator.userAgent) ? t('Sound and video are converted with FFmpeg, a free program. Install it with Homebrew: brew install ffmpeg') : t('Sound and video are converted with FFmpeg, a free program. Install it with your package manager, for example: sudo apt install ffmpeg')}</small>${ff.error ? `<small class="ff-err">${esc(errText(ff.error))}</small>` : ''}</span></div>
      <div class="ff-acts">${ff.can_download ? `<button class="btn pri sm" data-ff="download">${ic('download')}${t('Download FFmpeg')}</button>` : ''}<button class="btn sec sm" data-ff="choose">${ic('folder')}${t('Choose ffmpeg')}</button><button class="btn ghost sm" data-ff="find">${ic('refresh')}${t('Look again')}</button></div>`;
  }
  box.innerHTML = html;
}
R.ffmpeg = { paint: ffPaint };
document.addEventListener('click', e => {
  const b = e.target.closest('[data-ff]'); if (!b) return;
  const a = b.dataset.ff;
  if (a === 'download') ffDl();
  else if (a === 'cancel') N.ffmpeg.cancel();
  else if (a === 'find') N.ffmpeg.status(true).then(s => { ffSet(s); toast(s.path ? t('FFmpeg found') : t('FFmpeg was not found'), { sound: s.path ? 'success' : 'warning' }); });
  else if (a === 'choose') N.ffmpeg.choose(t('Choose the ffmpeg program')).then(ffSet, e2 => toast(String(e2) === 'not_ffmpeg' ? t("That isn't FFmpeg") : t("Couldn't use it"), { sub: String(e2) === 'not_ffmpeg' ? '' : errText(e2), sound: 'error' }));
  else if (a === 'remove') N.ffmpeg.remove().then(s => { ffSet(s); sound('delete'); });
});
function ffSet(s) { ff = Object.assign(ff, s || {}); ffPaint(); if (order.length && !ff.busy) paintTo(); }
N.ffmpeg.on(ffSet);
N.ffmpeg.status().then(ffSet, () => {});

/* ================= Formats ================= */
let fmQ = '', fmKind = '*';
function paintFormats(animate) {
  const page = $('#fmPage');
  const kinds = KINDS.filter(([k]) => fmKind === '*' || fmKind === k);
  const nq = norm(fmQ.trim());
  const match = f => !nq || norm(`${f.name} ${f.ext.join(' ')} ${f.to.join(' ')}`).includes(nq);
  const body = kinds.map(([k, n, i]) => {
    const list = (R.CATALOG || []).filter(f => f.kind === k && match(f)); if (!list.length) return '';
    return `<section class="fm-k" data-asm><div class="fm-kh"><span class="kic">${ic(i)}</span><h2>${n}</h2><small>${list.length === 1 ? t('1 format') : t('{n} formats', { n: list.length })}</small></div>
      <div class="fm-rows">${list.map(f => `<div class="fm-row"><span class="fm-n">${fic(R.fileIcon(`x.${f.ext[0]}`))}<b>${esc(f.name)}</b><small>${f.ext.map(e => `.${e}`).join(' ')}</small></span>${ic('arrow')}<span class="fm-to">${f.to.map(x => `<span class="fm-c">${chipName(x)}</span>`).join('')}</span>${f.ffmpeg ? `<span class="chip">FFmpeg</span>` : f.system ? `<span class="chip" title="${esc(t('Decoded by the system: Windows with HEIF Image Extensions, or macOS'))}">${t('Windows, macOS')}</span>` : ''}</div>`).join('')}</div></section>`;
  }).join('');
  const total = (R.CATALOG || []).length;
  page.innerHTML = `<div class="pg-h" data-asm><div><h1>${t('Formats')}</h1><p class="sub">${t('{n} formats it reads, and what each one can become. Any file can also be packed into ZIP, 7z, TAR or TAR.GZ.', { n: total })}</p></div>
    <label class="field fm-q">${ic('search')}<input id="fmQ" placeholder="${esc(t('Search a format, like HEIC or mp4'))}" value="${esc(fmQ)}" spellcheck="false" autocomplete="off"></label></div>
    <div class="fm-kinds" data-asm>${segHTML('fmKind', [['*', t('All')], ...KINDS.map(([k, n]) => [k, n])], fmKind)}</div>
    ${body || `<div class="es es-sm"><b>${t('No format matches')}</b><p>${t('Try its extension, like “heic” or “mkv”.')}</p></div>`}`;
  requestAnimationFrame(() => placeInd($('.fm-kinds .seg', page), true));
  if (animate) assemble(page, 0, 40);
}
$('#fmPage').addEventListener('input', e => { if (e.target.id !== 'fmQ') return; fmQ = e.target.value; const pos = e.target.selectionStart; paintFormats(false); const q = $('#fmQ'); q.focus(); q.setSelectionRange(pos, pos); });
$('#fmPage').addEventListener('click', e => {
  const b = e.target.closest('[data-opt="fmKind"] button'); if (!b || b.classList.contains('on')) return;
  fmKind = b.dataset.v; sound('tab_switch'); paintFormats(false); assemble($('#fmPage'), 0, 30, '.fm-k');
});

/* ================= History ================= */
async function paintHistory(animate) {
  const page = $('#hsPage'), h = hist();
  const byDay = new Map();
  h.forEach((x, i) => { const d = new Date(x.at).toDateString(); if (!byDay.has(d)) byDay.set(d, []); byDay.get(d).push([x, i]); });
  const dayName = d => { const dt = new Date(d), now = new Date(); const diff = Math.round((new Date(now.toDateString()) - dt) / 864e5); return diff === 0 ? t('Today') : diff === 1 ? t('Yesterday') : dt.toLocaleDateString(R.i18n.locale, { weekday: 'long', day: 'numeric', month: 'long' }); };
  const saved = h.reduce((a, x) => a + Math.max(0, (x.before || 0) - (x.after || 0)), 0);
  page.innerHTML = `<div class="pg-h" data-asm><div><h1>${t('History')}</h1><p class="sub">${h.length ? t('{n} conversions on this computer · {s} saved', { n: R.num(h.length), s: R.bytes(saved) }) : t('What you convert shows here, so you can find it again.')}</p></div>
      ${h.length ? `<button class="btn ghost" data-act="clearHist">${ic('trash')}${t('Clear')}</button>` : ''}</div>
    ${!S.keepHistory ? `<p class="set-note" data-asm>${t('The history is off (Settings › Conversion).')}</p>` : ''}
    ${h.length ? [...byDay.entries()].map(([d, list]) => `<section class="hs-day" data-asm><h5>${esc(dayName(d))}</h5><div class="hs-rows">${list.map(([x, i]) => `<div class="hs-row" data-h="${i}">
        <span class="fl-ic">${fic(R.fileIcon(x.name || ''))}</span>
        <span class="fl-t"><b>${esc(x.name)}</b><small>${esc(x.from.length > 1 ? t('{n} files', { n: x.from.length }) : x.from[0])} · ${chipName(x.fromFmt)} → ${chipName(x.to)}</small></span>
        <span class="hs-sz">${R.bytes(x.after)}${x.before && x.after && x.from.length === 1 ? `<small class="${x.after > x.before ? 'up' : ''}">${esc(sizeDelta(x.before, x.after))}</small>` : ''}</span>
        <span class="hs-at">${new Date(x.at).toLocaleTimeString(R.i18n.locale, { hour: '2-digit', minute: '2-digit' })}</span>
        <span class="fl-acts"><button class="fl-a" data-ha="open" aria-label="${esc(t('Open'))}" title="${esc(t('Open'))}">${ic('open')}</button><button class="fl-a" data-ha="reveal" aria-label="${esc(t('Show in folder'))}" title="${esc(t('Show in folder'))}">${ic('folder')}</button></span>
      </div>`).join('')}</div></section>`).join('')
    : `<div class="es hs-es" data-asm><div class="es-art">${R.mark('hsMark')}</div><b>${t('Nothing converted yet')}</b><p>${t('Add files on Convert, choose a format and press Convert.')}</p><button class="btn pri" data-act="goConvert">${ic('convert')}${t('Go to Convert')}</button></div>`}`;
  if (animate) assemble(page, 0, 40);
  /* files moved or deleted since: dimmed */
  if (h.length && !PREVIEW) N.exist(h.map(x => x.output)).then(ok => ok.forEach((v, i) => { const el = $(`.hs-row[data-h="${i}"]`, page); if (el && !v) { el.classList.add('gone'); el.title = t('It is not there any more'); } }), () => {});
}
$('#hsPage').addEventListener('click', e => {
  const b = e.target.closest('[data-ha]'); if (!b) return;
  const x = hist()[+b.closest('[data-h]').dataset.h]; if (!x) return;
  if (b.dataset.ha === 'open') N.open(x.output).catch(err => toast(t("Couldn't open it"), { sub: errText(err), sound: 'error' }));
  else N.reveal(x.folder || x.output).catch(err => toast(t("Couldn't show it"), { sub: errText(err), sound: 'error' }));
});

/* ================= the empty Convert view: the kinds ================= */
function paintKinds() {
  $('#cvKinds').innerHTML = KINDS.map(([k, n, i]) => {
    const list = (R.CATALOG || []).filter(f => f.kind === k);
    const names = list.slice(0, 4).map(f => f.name.replace(/ \(.*\)$/, '')).join(', ');
    return `<button class="kind" data-fk="${k}"><span class="kic">${ic(i)}</span><span class="kt"><b>${n}</b><small>${esc(KIND_BLURB[k])}</small><em>${esc(names)}${list.length > 4 ? ` ${t('and {n} more', { n: list.length - 4 })}` : ''}</em></span></button>`;
  }).join('');
}
$('#cvKinds').addEventListener('click', e => { const b = e.target.closest('[data-fk]'); if (!b) return; fmKind = b.dataset.fk; fmQ = ''; go('formats'); });

/* ================= views ================= */
let view = 'convert';
const enter = { formats: () => paintFormats(false), history: () => paintHistory(false), convert: () => { if (order.length) paintTo(); } };
const VIEW_ORDER = ['convert', 'formats', 'history'];
function go(name, o = {}) {
  if (R.wake) R.wake();
  if (name === view) { enter[name] && enter[name](); return; }
  if (palOpen) closePal(true); closeCtx();
  const from = $(`#v-${view}`), to = $(`#v-${name}`), fromName = view;
  view = name; paintDock();
  to.getAnimations().forEach(a => a.cancel()); to.style.pointerEvents = '';
  if (name === 'formats') paintFormats(false); else if (name === 'history') paintHistory(false);
  if (o.instant) { from.classList.remove('is-on'); to.classList.add('is-on'); requestAnimationFrame(() => layoutInds(true)); return; }
  if (!o.silent) sound('navigate');
  to.classList.add('is-on'); from.style.pointerEvents = 'none';
  /* forward through the sections the stars rush past, back they ease off (StellarHub's warp) */
  const fwd = VIEW_ORDER.indexOf(name) > VIEW_ORDER.indexOf(fromName);
  if (R.warp) { R.warp.t = fwd ? .55 : -.5; setTimeout(() => { R.warp.t = 0; }, 200); }
  const out = anim(from, [{ opacity: 1, transform: 'scale(1)' }, { opacity: 0, transform: `scale(${fwd ? 1.12 : .94})` }], { d: 320, e: EASE.io });
  if (fwd) assemble(to, 120); else anim(to, [{ opacity: 0, transform: 'scale(1.08)' }, { opacity: 1, transform: 'scale(1)' }], { d: 480, delay: 40, e: EASE.glide, clear: true });
  const settle = () => { from.style.pointerEvents = ''; if (view !== fromName) { from.classList.remove('is-on'); from.getAnimations().forEach(a => a.cancel()); } };
  out.finished.then(settle, settle);
  requestAnimationFrame(() => layoutInds(true));
}
$('#brand').addEventListener('click', () => go('convert'));

/* ---------- the left panel: its width, Ctrl B ---------- */
const SIDE_MAX = 300, SIDE_MIN = 220;
/* a narrow window gives the list the room: the panel is at most 250 px there (its saved width comes back when it widens) */
const sideMax = () => (innerWidth < 1180 ? 250 : SIDE_MAX);
const sideW = w => { w = Math.round(Math.max(SIDE_MIN, Math.min(sideMax(), +w || SIDE_MAX))); document.documentElement.style.setProperty('--sidew', `${w}px`); return w; };
sideW(R.load('sc.sidew', SIDE_MAX));
let sideHidden = !!R.load('sc.sideOff', false);
const afterSide = () => { R.placeToasts(); layoutInds(true); };
function setSideHidden(off, quiet) {
  sideHidden = off; R.save('sc.sideOff', off);
  document.body.classList.toggle('side-off', off);
  const side = $('#side'), had = side.contains(document.activeElement);
  side.inert = off; if (off && had) $('#sideBtn').focus({ preventScroll: true });
  const b = $('#sideBtn'); b.title = off ? t('Show the panel (Ctrl B)') : t('Hide the panel (Ctrl B)'); b.setAttribute('aria-label', off ? t('Show the panel') : t('Hide the panel')); b.classList.toggle('on', off);
  if (!quiet) sound(off ? 'panel_close' : 'panel_open');
  setTimeout(afterSide, 380);
}
setSideHidden(sideHidden, true);
$('#sideBtn').addEventListener('click', () => setSideHidden(!sideHidden));
{
  const grip = $('#sideGrip');
  grip.addEventListener('pointerdown', e => {
    if (e.button !== 0) return; e.preventDefault(); grip.setPointerCapture(e.pointerId); document.body.classList.add('side-drag');
    const x0 = e.clientX, w0 = $('#side').offsetWidth;
    const move = ev => sideW(w0 + ev.clientX - x0);
    const up = () => { grip.removeEventListener('pointermove', move); grip.removeEventListener('pointerup', up); grip.removeEventListener('pointercancel', up); document.body.classList.remove('side-drag'); R.save('sc.sidew', $('#side').offsetWidth); afterSide(); };
    grip.addEventListener('pointermove', move); grip.addEventListener('pointerup', up); grip.addEventListener('pointercancel', up);
  });
  grip.addEventListener('dblclick', () => { sideW(SIDE_MAX); R.save('sc.sidew', SIDE_MAX); afterSide(); sound('tab_switch'); });
}

/* ---------- the three sections: at the foot of the panel, and in the top bar while it is hidden ---------- */
const dock = $('#dock'), topNav = $('#topNav');
const DOCK = [{ go: 'convert', ic: 'convert', t: t('Convert') }, { go: 'formats', ic: 'formats', t: t('Formats') }, { go: 'history', ic: 'history', t: t('History') }];
function buildDock() {
  const html = DOCK.map(it => `<button class="dk" data-go="${it.go}" aria-label="${esc(it.t)}" title="${esc(it.t)}">${ic(it.ic)}</button>`).join('');
  dock.innerHTML = html; topNav.innerHTML = html; paintDock(); R.placeToasts();
}
function paintDock() {
  $$('.dk', dock).concat($$('.dk', topNav)).forEach(b => { const on = b.dataset.go === view; b.classList.toggle('on', on); if (on) b.setAttribute('aria-current', 'page'); else b.removeAttribute('aria-current'); });
}
[dock, topNav].forEach(box => box.addEventListener('click', e => { const b = e.target.closest('.dk'); if (b) go(b.dataset.go); }));

/* ================= menus ================= */
const ctx = $('#ctx'); let ctxActs = [];
let keyAt = -1e9, ptrAt = -1e9;
addEventListener('keydown', () => { keyAt = performance.now(); }, true);
addEventListener('pointerdown', () => { ptrAt = performance.now(); }, true);
const byKey = () => keyAt > ptrAt && performance.now() - keyAt < 500;
let ctxFrom = null;
function showMenu(x, y, acts, opener) {
  ctxActs = acts; ctxFrom = opener || document.activeElement;
  ctx.innerHTML = ctxActs.map((a, i) => a === 'sep' ? '<div class="cx-sep" role="separator"></div>' : `<button class="cx-i ${a[4] || ''}" data-i="${i}" role="menuitem" tabindex="-1">${a[0] ? ic(a[0]) : '<svg class="i" viewBox="0 0 24 24" aria-hidden="true"></svg>'}<span>${esc(a[1])}${a[3] ? `<small>${esc(a[3])}</small>` : ''}</span></button>`).join('');
  ctx.tabIndex = -1; ctx.style.outline = 'none'; ctx.hidden = false;
  const w = ctx.offsetWidth, h = Math.min(ctx.offsetHeight, innerHeight - 16);
  ctx.style.maxHeight = `${innerHeight - 16}px`;
  ctx.style.left = `${Math.max(8, Math.min(x, innerWidth - w - 8))}px`; ctx.style.top = `${Math.max(8, Math.min(y, innerHeight - h - 8))}px`;
  sound('dropdown');
  anim(ctx, [{ opacity: 0, transform: 'scale(.94)' }, { opacity: 1, transform: 'none' }], { d: 260, e: EASE.spring, clear: true });
  const first = $('.cx-i', ctx); (byKey() && first ? first : ctx).focus({ preventScroll: true });
}
function closeCtx(restore) {
  if (ctx.hidden) return; const inside = ctx.contains(document.activeElement);
  ctx.hidden = true;
  if (restore && inside && ctxFrom && ctxFrom.isConnected) ctxFrom.focus({ preventScroll: true });
  ctxFrom = null;
}
ctx.addEventListener('click', e => { const b = e.target.closest('.cx-i'); if (!b) return; const a = ctxActs[+b.dataset.i]; closeCtx(true); a[2](); });
ctx.addEventListener('keydown', e => {
  const items = $$('.cx-i', ctx), i = items.indexOf(document.activeElement);
  let j = -1;
  if (e.key === 'ArrowDown') j = (i + 1) % items.length; else if (e.key === 'ArrowUp') j = i < 0 ? items.length - 1 : (i - 1 + items.length) % items.length;
  else if (e.key === 'Home') j = 0; else if (e.key === 'End') j = items.length - 1;
  else if (e.key === 'Tab') { e.preventDefault(); e.stopPropagation(); closeCtx(true); return; }
  else return;
  e.preventDefault(); e.stopPropagation();
  if (items[j]) { items[j].focus({ preventScroll: true }); sound('focus_move'); }
});
addEventListener('pointerdown', e => { if (!ctx.hidden && !e.target.closest('#ctx')) closeCtx(); }, true);
addEventListener('wheel', e => { if (!e.target.closest('#ctx')) closeCtx(); }, { passive: true });
addEventListener('blur', () => closeCtx());
addEventListener('resize', () => closeCtx());
addEventListener('contextmenu', e => { if (!PREVIEW && !e.target.closest('input, textarea')) e.preventDefault(); });
function listMenu(btn) {
  const r = btn.getBoundingClientRect(), done = order.filter(id => files.get(id).state === 'done').length;
  showMenu(r.right - 260, r.bottom + 4, [
    ['plus', t('Add files'), pickFiles, 'Ctrl O'], ['folder', t('Add a folder'), pickFolderToAdd, 'Ctrl Shift O'], 'sep',
    ['check', t('Select every file'), () => { order.forEach(id => { files.get(id).sel = true; }); paintRows(); paintTo(); }, 'Ctrl A'],
    done && ['check', t('Clear the converted ones'), clearDone, t('{n} files', { n: done })],
    ['trash', t('Clear the list'), () => removeFiles([...order]), t('The files themselves stay')],
  ].filter(Boolean), btn);
}

/* ================= the palette (Ctrl K) ================= */
let palOpen = false, palIdx = 0, palList = [];
const palO = $('#palO'), palQ = $('#palQ'), palRes = $('#palRes');
function palItems(q) {
  const nq = norm(q.trim()), G = t('Actions');
  const acts = [
    { g: G, t: t('Add files'), ic: 'plus', small: 'Ctrl O', run: pickFiles },
    { g: G, t: t('Add a folder'), ic: 'folder', small: 'Ctrl Shift O', run: pickFolderToAdd },
    order.length && { g: G, t: t('Convert'), ic: 'convert', small: 'Ctrl Enter', run: () => convert() },
    busy() && { g: G, t: t('Stop every conversion'), ic: 'stop', run: cancelAll },
    { g: G, t: t('Go to Convert'), ic: 'convert', small: 'Ctrl 1', run: () => go('convert') },
    { g: G, t: t('See every format'), ic: 'formats', small: 'Ctrl 2', run: () => go('formats') },
    { g: G, t: t('Open the history'), ic: 'history', small: 'Ctrl 3', run: () => go('history') },
    { g: G, t: t('Choose where new files go'), ic: 'folder', run: pickOutFolder },
    { g: G, t: t('Settings'), ic: 'gear', small: 'Ctrl ,', run: () => R.openSettings() },
    { g: G, t: t('FFmpeg (sound and video)'), ic: 'music', run: () => R.openSettings('convert') },
    { g: G, t: S.sounds ? t('Mute the sounds') : t('Turn on the sounds'), ic: S.sounds ? 'soundOff' : 'soundOn', run: toggleSound },
    order.length && { g: G, t: t('Clear the list'), ic: 'trash', run: () => removeFiles([...order]) },
  ].filter(Boolean);
  const list = scope();
  const tgs = order.length ? commonTargets(list).map(x => ({ g: t('Convert to'), t: t('Convert to {f}', { f: chipName(x) }), path: fmtName(x), ic: 'arrow', small: list.length === 1 ? list[0].name : t('{n} files', { n: list.length }), kw: `${x} ${fmtName(x)}`, run: () => { setTarget(x, list); go('convert'); } })) : [];
  const fmts = (R.CATALOG || []).map(f => ({ g: t('Formats'), t: f.name, path: f.ext.map(e => `.${e}`).join(' '), fi: R.fileIcon(`x.${f.ext[0]}`), small: t('{n} targets', { n: f.to.length }), kw: f.ext.join(' '), run: () => { fmKind = f.kind; fmQ = f.ext[0]; go('formats'); if (view === 'formats') paintFormats(false); } }));
  const inList = order.map(id => files.get(id)).map(f => ({ g: t('In the list'), t: f.name, path: f.dir, fi: R.fileIcon(f.name), small: `${chipName(f.format)} → ${chipName(f.target)}`, run: () => { order.forEach(i => { files.get(i).sel = i === f.id; }); go('convert'); paintRows(); paintTo(); const el = $(`.fl-row[data-id="${f.id}"]`, rows); if (el) el.scrollIntoView({ block: 'nearest' }); } }));
  const hs = hist().slice(0, 50).map(x => ({ g: t('History'), t: x.name, path: x.output, fi: R.fileIcon(x.name || ''), small: R.ago(x.at), run: () => N.reveal(x.folder || x.output).catch(e => toast(t("Couldn't show it"), { sub: errText(e), sound: 'error' })) }));
  if (!nq) return [...acts.slice(0, order.length ? 4 : 3), ...tgs.slice(0, 6), ...hs.slice(0, 3)];
  const found = [...tgs, ...acts, ...inList, ...fmts, ...hs].filter(i => norm(`${i.t} ${i.path || ''} ${i.kw || ''}`).includes(nq));
  return found.slice(0, 50);
}
function paintPal() {
  palList = palItems(palQ.value); palIdx = Math.min(palIdx, Math.max(0, palList.length - 1));
  let g = '', html = '<i class="hl"></i>';
  palList.forEach((it, i) => {
    if (it.g !== g) { g = it.g; html += `<div class="grp" role="presentation">${g}</div>`; }
    html += `<button class="it" id="pal-${i}" role="option" tabindex="-1" data-i="${i}"><span class="ic">${it.fi ? fic(it.fi) : ic(it.ic)}</span><span>${esc(it.t)}</span>${it.path ? `<span class="path">${esc(it.path)}</span>` : ''}${it.small ? `<small>${esc(it.small)}</small>` : ''}</button>`;
  });
  palRes.innerHTML = palList.length ? html : `<div class="empty"><b>${t('No results')}</b>${t('Try another word.')}</div>`;
  palHL(true);
}
function palHL(instant) {
  const its = $$('.it', palRes), hl = $('.hl', palRes);
  its.forEach((b, i) => { b.classList.toggle('on', i === palIdx); b.setAttribute('aria-selected', String(i === palIdx)); });
  if (its[palIdx]) palQ.setAttribute('aria-activedescendant', its[palIdx].id); else palQ.removeAttribute('aria-activedescendant');
  const on = its[palIdx]; if (!hl) return;
  if (!on) { hl.style.opacity = 0; return; }
  hl.style.opacity = 1; hl.style.transition = instant ? 'none' : `transform ${260 * R.motion()}ms var(--e-snap)`;
  hl.style.transform = `translateY(${on.offsetTop}px)`;
  const top = on.offsetTop, bot = top + on.offsetHeight;
  if (top < palRes.scrollTop + 30) palRes.scrollTop = top - 30; else if (bot > palRes.scrollTop + palRes.clientHeight) palRes.scrollTop = bot - palRes.clientHeight + 8;
}
let palFrom = null;
function openPal() {
  if (palOpen) return; closeCtx();
  if (R.settingsOpen && R.settingsOpen()) R.closeSettings();
  palFrom = document.activeElement;
  palOpen = true; palQ.value = ''; palIdx = 0; palO.classList.add('on'); paintPal(); sound('palette_open');
  anim($('.scrim', palO), [{ opacity: 0 }, { opacity: 1 }], { d: 220 });
  anim($('.pal', palO), [{ opacity: 0, transform: 'translate3d(0,-10px,0) scale(.98)' }, { opacity: 1, transform: 'none' }], { d: 460, e: EASE.spring });
  setTimeout(() => palQ.focus(), 10);
}
function closePal(quiet) {
  if (!palOpen) return; palOpen = false; if (!quiet) sound('panel_close');
  anim($('.scrim', palO), [{ opacity: 1 }, { opacity: 0 }], { d: 180 });
  anim($('.pal', palO), [{ opacity: 1, transform: 'none' }, { opacity: 0, transform: 'translate3d(0,-6px,0) scale(.985)' }], { d: 200, e: EASE.io })
    .finished.then(() => { if (!palOpen) palO.classList.remove('on'); }, () => {});
  const back = palFrom; palFrom = null;
  if (palO.contains(document.activeElement)) { if (back && back.isConnected && back !== document.body && !palO.contains(back)) back.focus({ preventScroll: true }); else palQ.blur(); }
}
function palRun(i) { const it = palList[i]; if (!it) return; closePal(true); it.run(); }
palQ.addEventListener('input', () => { palIdx = 0; paintPal(); });
palQ.addEventListener('keydown', e => {
  if (e.isComposing || e.keyCode === 229) return;
  if (e.key === 'ArrowDown' || e.key === 'ArrowUp') { e.preventDefault(); if (!palList.length) return; palIdx = (palIdx + (e.key === 'ArrowDown' ? 1 : -1) + palList.length) % palList.length; sound('focus_move'); palHL(); }
  else if (e.key === 'Enter') { e.preventDefault(); palRun(palIdx); }
  else if (e.key === 'Tab') { e.preventDefault(); if (!palList.length) return; palIdx = (palIdx + (e.shiftKey ? -1 : 1) + palList.length) % palList.length; sound('focus_move'); palHL(); }
  else if (e.key.length === 1 || e.key === 'Backspace') { if (!e.repeat) sound('key_type'); }
});
palRes.addEventListener('click', e => { const b = e.target.closest('.it'); if (b) palRun(+b.dataset.i); });
palRes.addEventListener('pointermove', e => { const b = e.target.closest('.it'); if (b && +b.dataset.i !== palIdx) { palIdx = +b.dataset.i; palHL(); } });
$('.scrim', palO).addEventListener('click', () => closePal());
$('#searchBtn').addEventListener('click', () => openPal());

/* ================= drag and drop ================= */
const dropO = $('#dropO'); let dragN = 0;
const dropShow = () => { if (!dropO.classList.contains('on')) { dropO.classList.add('on'); sound('dropdown'); } };
const dropHide = () => { dragN = 0; dropO.classList.remove('on'); };
if (!PREVIEW) N.onDrop(dropShow, dropHide, paths => { dropHide(); addPaths(paths); });
const hasFiles = e => e.dataTransfer && [...e.dataTransfer.types].includes('Files');
addEventListener('dragenter', e => { if (!hasFiles(e)) return; e.preventDefault(); if (dragN++ === 0) dropShow(); });
addEventListener('dragover', e => { if (hasFiles(e)) { e.preventDefault(); e.dataTransfer.dropEffect = 'copy'; } });
addEventListener('dragleave', e => { if (!hasFiles(e)) return; if (--dragN <= 0) dropHide(); });
/* in the preview a drop adds the sample files (a browser gives no paths) */
addEventListener('drop', e => { if (!hasFiles(e)) return; e.preventDefault(); dropHide(); if (PREVIEW) addItems(N.sample()); });

/* ================= the top bar, the window, keys ================= */
function toggleSound() {
  S.sounds = !S.sounds; R.saveSettings(); paintSound();
  if (S.sounds) sound('toggle_on');
  toast(S.sounds ? t('Sounds on') : t('Sounds muted'), { sound: false });
}
$('#sndBtn').addEventListener('click', toggleSound);
$('#gearBtn').addEventListener('click', () => R.openSettings());
R.onSetting = k => {
  if (k === 'sounds' || k === 'import' || k === 'reset') paintSound();
  if (k === 'workers' || k === 'import' || k === 'reset') applyWorkers();
  if (k === 'history') { clearTimeout(histT); histT = 0; histMem = null; }
  if (k === 'history') { if (view === 'history') paintHistory(); paintSide(); }
  if (k === 'reset') { sideW(SIDE_MAX); if (sideHidden) setSideHidden(false, true); }
  if (['outWhere', 'outFolder', 'quality', 'videoPreset', 'audioBitrate', 'import', 'reset'].includes(k)) { paintSide(); if (order.length) paintTo(); }
  if (['keepHistory'].includes(k) && view === 'history') paintHistory();
  if (['corners', 'density', 'reset', 'import', 'zoom', 'theme', 'mode'].includes(k)) requestAnimationFrame(() => layoutInds(true));
};
const applyWorkers = () => { const n = S.workers === 'auto' ? Math.max(2, Math.min(4, Math.floor((navigator.hardwareConcurrency || 4) / 2))) : +S.workers; N.workers(n).catch(() => {}); };
/* Settings asks before a change that reloads the window (the language), the updater before it closes the app */
R.unsaved = busy;
R.forgetUnsaved = cancelAll;
function askClose() {
  if (!busy()) return false;
  toast(t('Conversions are still running'), { sub: t('Closing stops them; nothing half-made is left behind.'), sound: 'warning', action: t('Close anyway'), onAction: () => { cancelAll(); setTimeout(() => N.win.close(), 150); runStats = null; order.forEach(id => { const f = files.get(id); if (f.state === 'running' || f.state === 'queued') f.state = 'cancelled'; }); } });
  return true;
}
$$('[data-win]').forEach(b => b.addEventListener('click', () => {
  if (PREVIEW) return toast(t('Window controls'), { sub: t("They work in the desktop app; in the browser they don't do anything.") });
  const w = b.dataset.win;
  if (w === 'min') N.win.min(); else if (w === 'max') N.win.max(); else if (!askClose()) N.win.close();
}));
if (!PREVIEW) { N.win.guard(askClose); N.win.maximized(m => document.body.classList.toggle('win-max', !!m)); }
addEventListener('beforeunload', e => { if (PREVIEW && busy()) { e.preventDefault(); e.returnValue = ''; } });
document.addEventListener('click', e => {
  const b = e.target.closest('[data-act]'); if (!b) return;
  if (b.getAttribute('aria-disabled') === 'true') return;
  const a = b.dataset.act;
  if (a === 'addFiles') pickFiles();
  else if (a === 'addFolder') pickFolderToAdd();
  else if (a === 'formats') { fmKind = '*'; go('formats'); }
  else if (a === 'convert') convert();
  else if (a === 'stopAll') cancelAll();
  else if (a === 'listMenu') listMenu(b);
  else if (a === 'outFolder') pickOutFolder();
  else if (a === 'outSide') { if (S.outWhere === 'folder') pickOutFolder(); else R.openSettings('convert'); }
  else if (a === 'ffGet') { if (ff.can_download) ffDl(); else R.openSettings('convert'); }
  else if (a === 'goConvert') go('convert');
  else if (a === 'clearHist') { const keep = hist(); histMem = []; saveHist(true); paintHistory(); paintSide(); toast(t('History cleared'), { sound: 'delete', action: t('Undo'), onAction: () => { histMem = keep; saveHist(true); paintHistory(); paintSide(); sound('undo'); } }); }
});
const typing = e => e.target.closest('input,textarea,[contenteditable]');
const otherModal = () => [...document.querySelectorAll('[aria-modal="true"]')].some(d => { const o = d.closest('.overlay'); return o ? o.classList.contains('on') && o.id !== 'palO' && o.id !== 'setO' : true; });
const settingsOn = () => !!(R.settingsOpen && R.settingsOpen());
addEventListener('keydown', e => {
  if (e.isComposing || e.keyCode === 229) return;
  if (otherModal()) return;
  const k = e.key.toLowerCase(), mod = e.ctrlKey || e.metaKey;
  if (mod && k === 'k') { e.preventDefault(); if (palOpen) closePal(); else openPal(); return; }
  if (mod && e.key === ',') { e.preventDefault(); closeCtx(); if (palOpen) closePal(true); R.openSettings(); return; }
  if (mod && k === 'b' && !e.shiftKey && !typing(e) && !settingsOn()) { e.preventDefault(); setSideHidden(!sideHidden); return; }
  if (e.key === 'Escape') {
    if (!ctx.hidden) return closeCtx(true);
    if (settingsOn()) return R.closeSettings();
    if (palOpen) return closePal();
    if (view === 'convert' && sel().length && !typing(e)) { order.forEach(id => { files.get(id).sel = false; }); paintRows(); paintTo(); return; }
  }
  if (palOpen || settingsOn()) return;
  if (mod && k === 'o') { e.preventDefault(); if (e.shiftKey) pickFolderToAdd(); else pickFiles(); return; }
  if (mod && e.key === 'Enter') { e.preventDefault(); if (view !== 'convert') go('convert'); convert(); return; }
  if (mod && ['1', '2', '3'].includes(e.key)) { e.preventDefault(); go(VIEW_ORDER[+e.key - 1]); return; }
  if (mod && k === 'a' && view === 'convert' && !typing(e) && order.length) { e.preventDefault(); order.forEach(id => { files.get(id).sel = true; }); paintRows(); paintTo(); return; }
  if (e.key === 'Delete' && view === 'convert' && !typing(e) && sel().length && !e.target.closest('#clRows')) { e.preventDefault(); removeFiles(sel()); return; }
  if (mod && !e.altKey && (k === 'p' || k === 's' || k === 'f' || k === 'r')) { e.preventDefault(); if (k === 'f') { if (view === 'formats') { const q = $('#fmQ'); if (q) { q.focus(); q.select(); } } else openPal(); } }
  if (e.key === 'F5') e.preventDefault();
});

/* ================= boot ================= */
async function boot() {
  if (!PREVIEW) { await N.win.restore(); N.win.show(); N.win.keep(); }
  const t0 = performance.now();
  buildDock(); paintKinds(); paintAll(); applyWorkers();
  /* started with files (right click > Convert with StellarConvert, or a drop on its icon) */
  let first = [];
  try { first = await N.pending(); } catch { first = []; }
  if (!first.length && R.update && await R.update.atStart()) return;
  if (first.length) await addPaths(first, { quiet: true });
  N.onPending(() => N.pending().then(p => addPaths(p)));
  if (PREVIEW && new URLSearchParams(location.search).has('sample')) addItems(N.sample(), { quiet: true });
  await Promise.race([document.fonts.ready, new Promise(r => setTimeout(r, 1500))]);
  setTimeout(() => {
    const bootEl = $('#boot'); bootEl.classList.add('out'); setTimeout(() => bootEl.remove(), 500);
    if (R.warp) { R.warp.t = .7; setTimeout(() => { R.warp.t = 0; }, 320); }
    assemble($('#v-convert'), 80, 70);
    anim($('#side'), [{ opacity: 0, transform: 'translate3d(-16px,0,0)' }, { opacity: 1, transform: 'none' }], { d: 640, delay: 40, e: EASE.spring, clear: true });
    layoutInds(true); R.placeToasts();
    let heard = null; try { heard = localStorage.getItem('sc.startSound'); } catch { heard = null; }
    if (heard !== R.VERSION && !first.length) { sound('app_start'); try { localStorage.setItem('sc.startSound', R.VERSION); } catch { /* next time */ } }
    if (R.update) R.update.boot();
    requestAnimationFrame(() => R.sound.preload(['click', 'hover', 'hover_soft', 'navigate', 'navigate_swoosh_1', 'tab_switch', 'panel_open', 'panel_close', 'toast', 'success', 'toggle_on', 'toggle_off', 'palette_open', 'key_type', 'focus_move', 'dropdown', 'scan_start', 'delete']));
  }, Math.max(0, 500 - (performance.now() - t0)));
}
boot();
})();
