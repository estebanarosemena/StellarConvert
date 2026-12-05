/* StellarConvert · the bridge to the app (src-tauri/src/main.rs, jobs.rs, ffmpeg.rs). In a plain browser (the preview,
   for screenshots and trying the interface) R.native is a stand-in with sample files whose "conversions" only move a
   progress bar: R.preview is true there and the interface says so. Nothing in the preview touches a disk. */
'use strict';
(() => {
const T = window.__TAURI__;
const t = R.t;
R.preview = !(T && T.core);

if (!R.preview) {
  const invoke = T.core.invoke;
  const listen = (ev, f) => T.event.listen(ev, e => f(e.payload));
  const W = T.window && T.window.getCurrentWindow ? T.window.getCurrentWindow() : null;
  const WV = T.webviewWindow && T.webviewWindow.getCurrentWebviewWindow ? T.webviewWindow.getCurrentWebviewWindow() : null;
  const isWin = /Windows/.test(navigator.userAgent);
  R.native = {
    sep: isWin ? '\\' : '/',
    formats: () => invoke('formats'),
    add: paths => invoke('add_paths', { paths }),
    pending: () => invoke('take_pending'),
    onPending: f => listen('pending', f),
    pickFiles: (title, filters) => invoke('pick_files', { title, multiple: true, filters: filters || null }),
    /* (Settings > Data > Import: one .json) */
    openFiles: o => invoke('pick_files', { title: o.title || '', multiple: !!o.multiple, filters: (o.filters || []).map(f => [f.name, f.extensions]) }),
    pickFolder: (title, purpose = 'out') => invoke('pick_folder', { title, purpose }),
    bytes: path => invoke('read_bytes', { path }).then(b => new Uint8Array(b)),
    readText: path => invoke('read_bytes', { path }).then(b => new TextDecoder().decode(new Uint8Array(b))),
    /* a result made here (a PDF's pages): the bytes as the raw body, the path as an ASCII header */
    writeResult: (path, bytes) => invoke('write_result', bytes, { headers: { 'x-path': encodeURIComponent(path) } }),
    thumb: (path, size) => invoke('thumb', { path, size }).then(b => { const a = new Uint8Array(b); return a.length ? URL.createObjectURL(new Blob([a], { type: 'image/jpeg' })) : null; }),
    reveal: path => invoke('reveal', { path }),
    open: path => invoke('open_result', { path }),
    exist: paths => invoke('results_exist', { paths }),
    convert: jobs => invoke('convert_start', { jobs }),
    cancel: ids => invoke('convert_cancel', { ids }),
    workers: n => invoke('convert_workers', { n: n ?? null }),
    onJob: f => listen('job', f),
    mediaInfo: path => invoke('media_info', { path }),
    ffmpeg: {
      status: refresh => invoke('ffmpeg_status', { refresh: !!refresh }),
      download: () => invoke('ffmpeg_download'),
      cancel: () => invoke('ffmpeg_cancel'),
      choose: title => invoke('ffmpeg_choose', { title }),
      remove: () => invoke('ffmpeg_remove'),
      on: f => listen('ffmpeg', f),
    },
    openUrl: url => invoke('plugin:opener|open_url', { url }),
    progressBar: (state, progress) => { if (W && W.setProgressBar) W.setProgressBar({ status: state, progress: Math.round(progress || 0) }).catch(() => {}); },
    win: {
      min: () => W && W.minimize(),
      max: () => W && W.toggleMaximize(),
      close: () => W && W.close(),
      show: () => W && W.show().then(() => W.setFocus()).catch(() => {}),
      /* the window opens the size and in the place you left it (on a screen that is still there) */
      restore: async () => {
        if (!W || (R.settings && R.settings.keepWindow === false)) return;
        let st = null; try { st = JSON.parse(localStorage.getItem('sc.win') || 'null'); } catch { st = null; }
        if (!st || !(st.w > 300) || !(st.h > 200)) return;
        const D = T.dpi || T.window || {};
        try { if (D.LogicalSize) await W.setSize(new D.LogicalSize(Math.round(st.w), Math.round(st.h))); } catch { /* the default size */ }
        try {
          if (D.PhysicalPosition && st.x != null && T.window.availableMonitors) {
            const mons = await T.window.availableMonitors();
            const on = mons.some(m => st.x + 80 > m.position.x && st.x < m.position.x + m.size.width - 80 && st.y + 20 > m.position.y && st.y < m.position.y + m.size.height - 60);
            if (on) await W.setPosition(new D.PhysicalPosition(Math.round(st.x), Math.round(st.y)));
          }
        } catch { /* centred */ }
        if (st.max) { try { await W.maximize(); } catch { /* not maximized */ } }
      },
      keep: () => {
        if (!W || !W.onResized) return;
        let tm = 0;
        const save = () => { clearTimeout(tm); tm = setTimeout(async () => {
          try {
            const [max, min] = await Promise.all([W.isMaximized(), W.isMinimized ? W.isMinimized() : false]); if (min) return;
            let st = {}; try { st = JSON.parse(localStorage.getItem('sc.win') || '{}') || {}; } catch { st = {}; }
            st.max = max;
            if (!max) { const [pos, size, f] = await Promise.all([W.outerPosition(), W.innerSize(), W.scaleFactor()]); Object.assign(st, { x: pos.x, y: pos.y, w: size.width / f, h: size.height / f }); }
            localStorage.setItem('sc.win', JSON.stringify(st));
          } catch { /* kept next time */ }
        }, 350); };
        W.onResized(save); W.onMoved(save);
      },
      /* conversions still running ask before the window closes */
      guard: ask => W && W.onCloseRequested && W.onCloseRequested(e => { e.preventDefault(); if (ask()) return; W.destroy().catch(() => {}); }),
      maximized: f => { if (W && W.onResized) { const chk = () => W.isMaximized().then(f, () => {}); W.onResized(chk); chk(); } },
    },
    onDrop: (enter, leave, drop) => {
      if (!WV || !WV.onDragDropEvent) return;
      WV.onDragDropEvent(e => { const p = e.payload || {}; if (p.type === 'enter' || p.type === 'over') enter(); else if (p.type === 'leave') leave(); else if (p.type === 'drop') drop(p.paths || []); });
    },
  };
  document.querySelectorAll('.top').forEach(el => el.setAttribute('data-tauri-drag-region', ''));
  return;
}

/* ---------------- the preview's stand-in ---------------- */
const HOME = '/home/you';
const SAMPLE = [
  ['Pictures/Trip', 'IMG_2041.HEIC', 3.1], ['Pictures/Trip', 'IMG_2042.HEIC', 2.8], ['Pictures/Trip', 'IMG_2047.HEIC', 3.4], ['Pictures', 'logo.svg', .02],
  ['Pictures', 'screenshot 2026-11-30.png', 1.6], ['Documents', 'Quarterly report.pdf', 4.2], ['Music', 'Field recording.wav', 48.5], ['Videos', 'Birthday.mov', 412],
  ['Documents', 'contacts.csv', .18], ['Documents', 'notes.md', .01], ['Downloads', 'backup.tar.gz', 96], ['Videos', 'Birthday.srt', .02],
];
let mockId = 0;
const files = new Map();
const jobListeners = [], ffListeners = [];
const fmtOf = name => {
  const n = name.toLowerCase(); if (n.endsWith('.tar.gz')) return 'tgz';
  const e = n.slice(n.lastIndexOf('.') + 1);
  const f = (R.CATALOG || []).find(x => x.ext.includes(e)); return f ? f.id : null;
};
const item = (dir, name, mb) => {
  const path = `${HOME}/${dir}/${name}`;
  const it = { path, name, dir: `${HOME}/${dir}`, size: Math.round(mb * 1048576), modified: Date.now() - Math.round(Math.random() * 9e8), format: fmtOf(name), from: null };
  files.set(path, it); return it;
};
SAMPLE.forEach(([d, n, mb]) => item(d, n, mb));
let ff = { path: null, source: null, version: null, can_download: true, busy: null, done: 0, total: 0, error: null };
const emitFf = () => ffListeners.forEach(f => f({ ...ff }));
const running = new Map();
R.native = {
  sep: '/',
  formats: () => Promise.resolve(R.CATALOG || []),
  add: paths => Promise.resolve(paths.map(p => files.get(p)).filter(Boolean)),
  /* the preview's own: the sample list */
  sample: () => [...files.values()].map(x => ({ ...x })),
  pending: () => Promise.resolve([]),
  onPending: () => {},
  pickFiles: () => Promise.resolve(SAMPLE.slice(0, 5).map(([d, n]) => `${HOME}/${d}/${n}`)),
  openFiles: () => Promise.resolve([]),
  pickFolder: () => Promise.resolve(`${HOME}/Converted`),
  bytes: () => Promise.reject(new Error('preview')),
  readText: () => Promise.reject(new Error('preview')),
  writeResult: path => Promise.resolve(path),
  thumb: () => Promise.resolve(null),
  reveal: () => { R.toast(t('In the app this shows the file in its folder.')); return Promise.resolve(); },
  open: () => { R.toast(t('In the app this opens the file.')); return Promise.resolve(); },
  exist: paths => Promise.resolve(paths.map(() => true)),
  workers: () => Promise.resolve(3),
  onJob: f => { jobListeners.push(f); return Promise.resolve(() => {}); },
  mediaInfo: () => Promise.resolve({ duration: 63.5, video: true, audio: true, width: 1920, height: 1080 }),
  /* each job moves its bar over a few seconds (longer for video); "Birthday.mov" waits for FFmpeg like the app */
  convert: jobs => {
    const emit = e => jobListeners.forEach(f => f(e));
    jobs.forEach((j, i) => {
      emit({ id: j.id, state: 'queued', progress: 0 });
      const src = files.get(j.inputs[0]) || { name: 'file', size: 1e6, format: null };
      const media = (R.CATALOG || []).find(f => f.id === src.format)?.ffmpeg;
      if (media && !ff.path) { setTimeout(() => emit({ id: j.id, state: 'error', error: 'no_ffmpeg' }), 300 + i * 80); return; }
      const dur = Math.min(9000, 900 + src.size / 1048576 * (media ? 22 : 160)), start = performance.now() + i * 260;
      const tick = () => {
        if (!running.has(j.id)) return;
        const p = Math.max(0, Math.min(1, (performance.now() - start) / dur));
        if (p >= 1) {
          running.delete(j.id);
          const stem = src.name.replace(/\.tar\.gz$/i, '').replace(/\.[^.]+$/, '');
          const ext = j.to === 'tgz' ? 'tar.gz' : j.to;
          const ratio = { jpg: .32, webp: .24, png: .9, mp3: .09, m4a: .08, mp4: .18, zip: .7, '7z': .55, pdf: .6 }[j.to] || .8;
          emit({ id: j.id, state: 'done', progress: 1, output: `${j.outDir || src.dir}/${j.name || stem}.${ext}`, bytes: Math.round((j.inputs.length > 1 ? src.size * j.inputs.length : src.size) * ratio), secs: dur / 1000 });
          return;
        }
        if (p > 0) emit({ id: j.id, state: 'running', progress: p });
        running.set(j.id, setTimeout(tick, 120));
      };
      running.set(j.id, setTimeout(tick, 200));
    });
    return Promise.resolve();
  },
  cancel: ids => { ids.forEach(id => { if (running.has(id)) { clearTimeout(running.get(id)); running.delete(id); } jobListeners.forEach(f => f({ id, state: 'cancelled' })); }); return Promise.resolve(); },
  ffmpeg: {
    status: () => Promise.resolve({ ...ff }),
    download: () => new Promise(res => {
      ff = { ...ff, busy: 'download', total: 84 * 1048576, done: 0 }; emitFf();
      const step = () => {
        ff.done = Math.min(ff.total, ff.done + 6 * 1048576); emitFf();
        if (ff.done < ff.total) setTimeout(step, 160);
        else { ff = { ...ff, busy: null, path: 'C:\\Users\\you\\AppData\\Local\\StellarConvert\\ffmpeg\\ffmpeg.exe', source: 'downloaded', version: 'ffmpeg version 7.1-full_build' }; emitFf(); res({ ...ff }); }
      };
      setTimeout(step, 300);
    }),
    cancel: () => Promise.resolve(),
    choose: () => Promise.resolve({ ...ff }),
    remove: () => { ff = { ...ff, path: null, source: null, version: null }; emitFf(); return Promise.resolve({ ...ff }); },
    on: f => { ffListeners.push(f); return Promise.resolve(() => {}); },
  },
  openUrl: url => { window.open(url, '_blank', 'noopener'); return Promise.resolve(); },
  progressBar: () => {},
  win: { min() {}, max() {}, close() {}, show() {}, restore: async () => {}, keep() {}, guard() {}, maximized() {} },
  onDrop: () => {},
};
})();
