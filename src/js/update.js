/* StellarConvert · its own updates (StellarHub's js/selfupdate.js, the same rules). When the app opens (3.5 s after the
   start screen) and every 6 hours it asks GitHub for the latest release (src-tauri/src/update.rs does the network work,
   15 s at most; offline it says nothing unless you asked). What it does with a newer version depends on what changed:
   - a big version (X.0.0): a window shows both versions and what is new, with the update_available sound;
   - new features (x.Y.0): with "Install new features automatically" on, downloaded quietly in the background 10 minutes
     after the start and installed the next time StellarConvert opens (only where that needs no Windows prompt: installed
     for you); otherwise the window, as for a big version;
   - small fixes (x.y.Z): nothing interrupts you; they wait in Settings > Updates.
   "Check now" in Settings always shows the window when there is something newer. "Skip this version" keeps it from
   being offered again (it can still be installed from Settings). "Update now" downloads it, checks it, installs it
   silently and reopens StellarConvert; the next start says it was updated (update_installed). The portable program and
   Linux are offered the release's page instead. */
'use strict';
(() => {
const R = window.R;
const t = R.t;
const REL = 'https://github.com/estebanarosemena/StellarConvert/releases';
const T = window.__TAURI__;
const invoke = T && T.core ? T.core.invoke : null;
const S = () => R.settings || {};
const $ = (s, r) => (r || document).querySelector(s);
const $$ = (s, r) => Array.from((r || document).querySelectorAll(s));
const esc = s => R.esc(s);
const ic = n => R.ic(n);
const errText = e => String((e && e.message) || e || '');

/* ---------- the rules (pure; tools/test.mjs checks them) ---------- */
/* 'major' (X.0.0), 'minor' (x.Y.0) or 'patch' (x.y.Z): what changed between the installed version and the new one */
function kindOf(cur, next) {
  const p = v => String(v || '').replace(/^v/, '').split('.').map(n => parseInt(n, 10) || 0);
  const a = p(cur), b = p(next);
  return b[0] !== a[0] ? 'major' : b[1] !== a[1] ? 'minor' : 'patch';
}
/* the copies that can download in the background and install at the next start without a Windows prompt */
const QUIET = ['direct'];
/* what a check does with its answer: 'none' (nothing newer), 'ask' (the window), 'stage' (download quietly, install at the
   next start) or 'wait' (nothing now: Settings > Updates shows it) */
function decide(r, st, manual) {
  if (!r || !r.ok || !r.newer) return 'none';
  if (manual) return 'ask';
  const k = kindOf(r.current, r.latest);
  if (k === 'minor' && st.autoUpdateFeatures !== false && QUIET.includes(r.mode)) return st.skipVersion === r.latest ? 'wait' : 'stage';
  return k !== 'patch' && st.skipVersion !== r.latest ? 'ask' : 'wait';
}

/* ---------- release notes: the little Markdown GitHub releases use ---------- */
function inline(s) {
  return esc(s).replace(/\*\*(.+?)\*\*/g, '<b>$1</b>').replace(/`([^`]+)`/g, '<code>$1</code>')
    .replace(/\[([^\]]+)\]\((https?:[^)\s]+)\)/g, '$1');
}
function notesHTML(md) {
  const out = []; let list = false, skip = false;
  const close = () => { if (list) { out.push('</ul>'); list = false; } };
  for (const raw of String(md || '').replace(/\r/g, '').split('\n')) {
    const l = raw.trimEnd();
    const h = l.match(/^#{1,4}\s+(.*)$/);
    if (h) { close(); skip = /install/i.test(h[1]) && !/fix/i.test(h[1]); if (!skip) out.push(`<h4>${inline(h[1].replace(/^[^\p{L}\p{N}]+/u, ''))}</h4>`); continue; }
    if (skip) continue;
    const li = l.match(/^\s*[-*]\s+(.*)$/);
    if (li) { if (!list) { out.push('<ul>'); list = true; } out.push(`<li>${inline(li[1])}</li>`); continue; }
    if (/^\s+\S/.test(l) && list) { out[out.length - 1] = out[out.length - 1].replace(/<\/li>$/, ' ' + inline(l.trim()) + '</li>'); continue; }
    close();
    if (!l.trim() || l.startsWith('>')) continue;
    out.push(`<p>${inline(l)}</p>`);
  }
  close();
  return out.join('');
}

R.update = { kindOf, decide, notesHTML };
if (typeof document === 'undefined') return;  /* the unit tests load only the rules */

/* icons this file draws (24-unit, one line, as core.js's) */
const ICONS = {
  external: '<path d="M13.5 4.5h6v6M19.5 4.5 11 13M17 13.5v5a1.5 1.5 0 0 1-1.5 1.5h-10A1.5 1.5 0 0 1 4 18.5v-10A1.5 1.5 0 0 1 5.5 7h5"/>',
  layers: '<path d="m12 4 8.5 4.5L12 13 3.5 8.5z"/><path d="m3.5 12.5 8.5 4.5 8.5-4.5M3.5 16.5 12 21l8.5-4.5"/>',
  info: '<circle cx="12" cy="12" r="8.5"/><path d="M12 11v5.5M12 7.8h.01"/>',
  alert: '<path d="M12 4 21 19.5H3z"/><path d="M12 10v4.5M12 17h.01"/>',
  download: '<path d="M12 4v11m-4.5-4.5L12 15l4.5-4.5"/><path d="M4.5 19.5h15"/>',
};
for (const k in ICONS) if (!R.ICONS[k]) R.ICONS[k] = ICONS[k];

/* only the main window checks  */
const W = T && T.window && T.window.getCurrentWindow ? T.window.getCurrentWindow() : null;
const MAIN = !W || W.label === 'main';
const openUrl = u => { if (R.native) R.native.openUrl(u).catch(() => {}); else window.open(u, '_blank', 'noopener'); };
const wait = ms => new Promise(res => setTimeout(res, ms));
let box = null, running = false, timer = 0, info = null;

/* ---------- the window ---------- */
const orb = R.mark('suMark', 'su-logo', true);
const mb = n => n ? (n / 1048576 >= 10 ? Math.round(n / 1048576) : R.num(n / 1048576, 1)) + ' MB' : '';
const day = d => { const v = Date.parse(d); return isNaN(v) ? '' : new Date(v).toLocaleDateString(R.i18n.locale, { day: 'numeric', month: 'long', year: 'numeric' }); };

let back = null;
function open(inf) {
  if (!box) back = document.activeElement;
  info = inf; close(true);
  box = document.createElement('div'); box.className = 'su-ov';
  box.innerHTML = `<div class="su-box" role="dialog" aria-modal="true" aria-labelledby="suTitle">
    <div class="su-hd"><div class="su-orb">${orb}</div><div class="su-ht">
      <span class="su-kick">${t('New version available')}</span>
      <h3 id="suTitle">${t('StellarConvert {v} is here', { v: esc(inf.latest) })}</h3>
      <div class="su-vers"><span class="su-v old" title="${esc(t('Your version'))}">${esc(inf.current)}</span>${ic('chev')}<span class="su-v new" title="${esc(t('New version'))}">${esc(inf.latest)}</span>${inf.date ? `<em>${esc(day(inf.date))}</em>` : ''}</div></div>
      <button class="su-x" data-su="later" aria-label="${esc(R.tc('update', 'Later'))}">${ic('x')}</button></div>
    <div class="su-body"><div class="su-notes">${notesHTML(inf.notes) || `<p class="muted">${t('Bug fixes and improvements.')}</p>`}</div></div>
    <div class="su-foot">${footMain(inf)}</div></div>`;
  document.body.appendChild(box);
  R.anim(box, [{ opacity: 0 }, { opacity: 1 }], { d: 220 });
  R.anim($('.su-box', box), [{ opacity: 0, transform: 'translate3d(0,18px,0) scale(.96)' }, { opacity: 1, transform: 'none' }], { d: 520, e: R.EASE.spring });
  $$('.su-notes > *', box).slice(0, 10).forEach((el, i) => R.anim(el, [{ opacity: 0, transform: 'translate3d(0,6px,0)' }, { opacity: 1, transform: 'none' }], { d: 380, delay: 120 + i * 30, e: R.EASE.spring }));
  box.addEventListener('click', onClick);
  addEventListener('keydown', onKey, true);
  const go = $('[data-su="go"], [data-su="page"]', box); if (go) setTimeout(() => { if (go.isConnected) go.focus({ preventScroll: true }); }, 60);
}
/* why a release is only offered as its page */
const PAGE_WHY = {
  source: () => t('This copy runs from the source code, so it updates with git or a new download.'),
  portable: () => t("The portable program doesn't replace itself: download the new one from its page."),
  linux: () => t('On Linux, update with your package manager or download the new version from its page.'),
  unsigned: () => t("This update isn't signed by StellarConvert's author, so it isn't installed automatically."),
  noasset: () => t('This release has no automatic update for this copy; download it from its page.'),
};
function footMain(inf) {
  const page = inf.mode === 'page';
  const size = inf.size ? `${mb(inf.size)} · ` : '';
  return `<div class="su-meta">${ic('shield')}<span>${page ? size + (PAGE_WHY[inf.why] || PAGE_WHY.noasset)()
    : `${size}${t('Downloaded from GitHub and checked before installing.')}<br>${t('Your settings stay as they are. StellarConvert closes and opens again by itself.')}${inf.mode === 'uac' ? `<br>${t('Windows asks for permission, because StellarConvert is installed for all users.')}` : ''}`}</span></div>
    <div class="su-acts"><button class="btn ghost" data-su="skip">${t('Skip this version')}</button><button class="btn sec" data-su="later">${R.tc('update', 'Later')}</button>
    ${page ? `<button class="btn pri" data-su="page">${ic('external')}${t('Open the download page')}</button>` : `<button class="btn pri" data-su="go">${ic('download')}${t('Update now')}</button>`}</div>`;
}
function close(now) {
  removeEventListener('keydown', onKey, true);
  const b = box; box = null; if (!b) return;
  /* the focus goes back where it was before the window opened */
  if (!now && b.contains(document.activeElement)) { if (back && back.isConnected && back !== document.body) back.focus({ preventScroll: true }); else document.activeElement.blur(); }
  if (!now) back = null;
  if (now) { b.remove(); return; }
  const a = R.anim(b, [{ opacity: 1 }, { opacity: 0 }], { d: 180 });
  if (a) a.finished.then(() => b.remove(), () => b.remove()); else b.remove();
}
function onKey(e) {
  if (!box) return;
  if (e.key === 'Escape') { e.stopPropagation(); if (!running) close(); return; }
  /* a dialog: Tab goes round its own buttons, never to the page behind it */
  if (e.key === 'Tab' && !e.ctrlKey && !e.altKey) {
    const f = $$('button:not([disabled])', box).filter(el => el.offsetParent !== null); if (!f.length) return;
    const i = f.indexOf(document.activeElement);
    if (e.shiftKey && i <= 0) { e.preventDefault(); f[f.length - 1].focus(); }
    else if (!e.shiftKey && (i === -1 || i === f.length - 1)) { e.preventDefault(); f[0].focus(); }
    return;
  }
  /* nothing else reaches the page behind it: Ctrl K opened the palette under the window and took the keyboard there,
     Ctrl , or Ctrl N acted out of sight. Enter and Space still press its buttons (their own default); the webview's
     print, find and reload don't take over the keys the app has stopped handling. */
  e.stopPropagation();
  const mod = e.ctrlKey || e.metaKey;
  if (mod ? (e.key || '').toLowerCase() !== 'c' : e.key === 'F5' || (e.altKey && /^Arrow/.test(e.key))) e.preventDefault();
}
async function onClick(e) {
  const b = e.target.closest('[data-su]');
  if (!b) { if (e.target === box && !running) close(); return; }
  const a = b.dataset.su;
  if (a === 'later') { if (!running) close(); return; }
  if (a === 'skip') { R.settings.skipVersion = info.latest; R.saveSettings(); close(); R.toast(t('StellarConvert will not offer {v} again. You can still update from Settings.', { v: info.latest })); paintSettings(); return; }
  if (a === 'page') { openUrl((info && info.url) || REL); return; }
  if (a === 'go') { start(); return; }
  if (a === 'cancel') { if (invoke) invoke('update_cancel').catch(() => {}); return; }
  if (a === 'close') { running = false; close(); }
}

/* ---------- progress ---------- */
const STEPS = () => [['download', 'download', t('Download')], ['verify', 'shield', t('Check')], ['install', 'layers', t('Install')], ['reopen', 'refresh', t('Reopen')]];
function progressView() {
  $('.su-body', box).innerHTML = `<div class="su-prog">
    <div class="su-steps">${STEPS().map(([id, i, n]) => `<div class="su-step" data-st="${id}"><span>${ic(i)}</span><b>${n}</b></div>`).join('<i class="su-link"></i>')}</div>
    <div class="su-bar"><span id="suBar"></span></div><div class="su-now" id="suNow" role="status">${t('Getting ready…')}</div></div>`;
  $('.su-foot', box).innerHTML = `<div class="su-meta">${ic('info')}<span id="suHint">${t('When it is installed, StellarConvert closes and opens again by itself.')}</span></div><div class="su-acts"><button class="btn ghost" data-su="cancel">${t('Cancel')}</button></div>`;
  R.anim($('.su-prog', box), [{ opacity: 0, transform: 'translate3d(0,10px,0)' }, { opacity: 1, transform: 'none' }], { d: 420, e: R.EASE.spring });
  const c = $('[data-su="cancel"]', box); if (c) c.focus({ preventScroll: true });  /* the button that was pressed is gone: the focus stays in the window */
  closeX(false);  /* while it runs the window can't be closed (Cancel stops it): its × says so instead of doing nothing */
}
const closeX = on => { const x = box && $('.su-x', box); if (x) x.disabled = !on; };
function stepTo(id) {
  const k = STEPS().findIndex(s => s[0] === id);
  $$('.su-step', box).forEach((el, i) => { el.classList.toggle('done', i < k); el.classList.toggle('on', i === k); });
  $$('.su-link', box).forEach((el, i) => el.classList.toggle('done', i < k));
}
function bar(p, indet) { const s = box && $('#suBar', box); if (!s) return; s.parentElement.classList.toggle('indet', !!indet); if (!indet) s.style.transform = `scaleX(${Math.max(0, Math.min(1, p)).toFixed(3)})`; }
const say = text => { const n = box && $('#suNow', box); if (n) n.textContent = text; };
function failView(text) {
  running = false; if (!box) return;
  R.sound('error');
  $('.su-body', box).innerHTML = `<div class="su-fail">${ic('alert')}<div><b>${t('The update could not be installed')}</b><span>${esc(text)}</span></div></div>`;
  $('.su-foot', box).innerHTML = `<div class="su-meta"></div><div class="su-acts"><button class="btn sec" data-su="page">${ic('external')}${t('Open the download page')}</button><button class="btn pri" data-su="close">${t('Close')}</button></div>`;
  closeX(true);
  $('[data-su="close"]', box).focus({ preventScroll: true });
}
const WHY = {
  hash: () => t('The download did not match the fingerprint published with the release, so it was not installed. Try again later.'),
  signature: () => t("This update isn't signed by StellarConvert's author, so it wasn't installed."),
  mode: () => t("This copy can't install updates by itself: download the new version from its page."),
  noasset: () => t('This release has no automatic update for this copy; download it from its page.'),
  windows_open: () => t('Close the other StellarConvert windows first: updating closes them all.'),
};
const why = (w, e) => (WHY[w] || (() => e || t('Something went wrong.')))();

async function start() {
  if (running || !invoke) return;
  /* the update closes StellarConvert: conversions still running would stop half way */
  if (R.unsaved && R.unsaved()) { R.toast(t('Conversions are still running'), { sub: t('Wait for them to finish, or stop them: updating closes StellarConvert.'), sound: 'warning' }); return; }
  running = true;
  progressView(); stepTo('download'); bar(0, true);
  let r;
  try { r = await invoke('update_download', { stage: false }); } catch (e) { failView(errText(e)); return; }
  const at = (r && r.ts) || Date.now() / 1000;
  let last = Date.now(), lastSt = '', again = 0;
  const poll = async () => {
    if (!running || !box) return;
    let s = null; try { s = await invoke('update_state'); } catch { /* asked again */ }
    const fresh = s && s.ts && s.ts >= at - 1;
    if (fresh && s.st !== lastSt) { lastSt = s.st; last = Date.now(); }
    if (fresh) {
      if (s.st === 'checking') { bar(0, true); say(t('Getting ready…')); }
      else if (s.st === 'download') { stepTo('download'); bar(s.total ? s.got / s.total : 0, !s.total); last = Date.now();
        say(s.total ? t('Downloading, {got} of {total}', { got: mb(s.got) || '0 MB', total: mb(s.total) }) : t('Downloading…')); }
      else if (s.st === 'verify') { stepTo('verify'); bar(1); say(t('Checking the download…')); }
      else if (s.st === 'ready') { finish(s.ver); return; }
      else if (s.st === 'staged') {
        /* a background download ended just before the click: once more, it reuses the checked file and ends "ready" */
        if (again++) { finish(s.ver); return; }
        try { await invoke('update_download', { stage: false }); } catch (e) { failView(errText(e)); return; }
      }
      else if (s.st === 'uptodate') { running = false; close(); R.toast(t('You are on the latest version.')); return; }
      else if (s.st === 'cancelled') { running = false; close(); R.toast(t('Update cancelled.')); return; }
      else if (s.st === 'failed') { failView(why(s.why, s.error)); return; }
    }
    if (Date.now() - last > 90000) { failView(t('The updater stopped answering. Try again later.')); return; }
    setTimeout(poll, 400);
  };
  setTimeout(poll, 400);
}
async function finish(ver) {
  stepTo('install'); bar(1, true);
  say(t('Installing {v}. StellarConvert will open again in a moment…', { v: ver }));
  const c = $('[data-su="cancel"]', box); if (c) c.disabled = true;
  try { await invoke('update_install', { route: null }); } catch (e) { failView(why(errText(e), errText(e))); return; }
}

/* ---------- checking ---------- */
let last = null, asking = null;
const LAST = 'sc.updLast';
/* the automatic check and a click share the same request instead of asking GitHub twice */
function ask() {
  if (!asking) { asking = invoke('update_check').finally(() => { asking = null; paintSettings(); }); paintSettings(); }
  return asking;
}
const STAGE_AFTER = 10 * 60000;  /* ms after start before a quiet background download begins */
let staging = null, stagedVer = null, bootAt = Date.now(), stageT = 0, stageBusy = false;
async function stage(r) {
  if (staging || stageBusy || stagedVer === r.latest) return;
  stageBusy = true;
  try { await stageRun(r); } finally { stageBusy = false; }
}
async function stageRun(r) {
  let s = null; try { s = await invoke('update_state'); } catch { /* none yet */ }
  if (s && s.st === 'staged' && s.ver === r.latest) { stagedVer = r.latest; paintSettings(); return; }
  staging = r.latest; paintSettings();
  let p = null; try { p = await invoke('update_download', { stage: true }); } catch { p = null; }
  if (!p) { staging = null; paintSettings(); if (!box && S().skipVersion !== r.latest) { open(r); R.sound('update_available'); } return; }
  const at = p.ts || Date.now() / 1000, end = Date.now() + 30 * 60000;
  while (Date.now() < end) {
    await wait(3000);
    try { s = await invoke('update_state'); } catch { s = null; }
    if (!s || !s.ts || s.ts < at - 1) continue;
    if (s.st === 'staged') { stagedVer = s.ver || r.latest; break; }
    if (['failed', 'cancelled', 'uptodate', 'ready'].includes(s.st)) break;
  }
  staging = null; paintSettings();
}
async function check(manual) {
  if (!invoke) { if (manual) R.toast(t('This only works inside the app.')); return null; }
  let r;
  try { r = await ask(); } catch (e) { if (manual) R.toast(t("Couldn't reach GitHub. Check your connection and try again."), { sub: errText(e), sound: 'error' }); return null; }
  last = r; R.save(LAST, { at: Date.now(), ok: !!r.ok }); paintSettings();
  if (!r.ok) { if (manual) R.toast(t("Couldn't reach GitHub. Check your connection and try again."), { sound: 'error' }); return r; }
  if (!r.newer) { if (manual) R.toast(t('You are on the latest version.'), { sound: 'success' }); return r; }
  const d = decide(r, S(), manual);
  /* the quiet download waits until StellarConvert has been open a while (a program that downloads an installer seconds
     after it starts is what antivirus behaviour engines treat as a dropper); what you did meanwhile still counts */
  if (d === 'stage') {
    clearTimeout(stageT);
    stageT = setTimeout(() => { stageT = 0; const st = S(); if (running || st.autoUpdate === false || decide(r, st, false) !== 'stage') return; stage(r); },
      Math.max(0, STAGE_AFTER - (Date.now() - bootAt)));
  } else if (d === 'ask' && !box) { open(r); R.sound('update_available'); }
  return r;
}
async function afterUpdate() {
  let n; try { n = await invoke('update_after'); } catch { return; }
  if (!n) return;
  if (n.ok) R.toast(t('StellarConvert was updated to {v}', { v: n.to }), { sound: 'update_installed', ms: 10000, action: t("What's new"), onAction: () => openUrl(`${REL}/tag/v${n.to}`) });
  else R.toast(t("The update to {v} couldn't be installed. You are still on {now}.", { v: n.to, now: n.now }), { sound: 'error', ms: 10000 });
}
/* at the start, before the app is shown (app.js boot, with no file to open): a version downloaded in the background
   installs now; the start screen says so, and StellarConvert comes back updated. Never with "Install new features
   automatically" off or the version skipped; anything off and the app simply opens as usual. */
async function atStart() {
  if (!invoke || !MAIN) return false;
  let ver = null; try { ver = await invoke('update_staged'); } catch { return false; }
  const st = S();
  if (!ver || st.autoUpdateFeatures === false || st.skipVersion === ver) return false;
  const bt = $('#boot .bt'), line = document.createElement('small');
  line.className = 'bt-say'; line.textContent = t('Updating to {v}…', { v: ver }); if (bt) bt.appendChild(line);
  try { await invoke('update_install', { route: null }); } catch (e) { line.remove(); console.warn('the staged update was not installed:', e); return false; }
  return true;
}

/* ---------- Settings > Updates: what is waiting (a small fix doesn't open the window, so this is where it shows up) ---------- */
const COPY = { direct: () => t('installed for you'), uac: () => t('installed for all users'), portable: () => t('portable'), linux: () => 'Linux', source: () => t('development build') };
const copyNote = () => (last && COPY[last.copy] ? COPY[last.copy]() : '');
const lastNote = () => { const l = R.load(LAST, null); return l && l.at ? t('Last check: {when}', { when: R.ago(l.at) }) : t('Not checked yet'); };
let setEl = null;
function paintSettings(el) {
  if (el) setEl = el; const b = setEl; if (!b || !b.isConnected) return;
  if (el && !last && !asking && invoke) check(false);
  const lt = $('#updLast'); if (lt) lt.textContent = lastNote();
  const cp = $('#updCopy'); if (cp) cp.textContent = copyNote() ? ` · ${copyNote()}` : '';
  /* painted again while its button has the keyboard (Skip this version, a check that ends): the keyboard stays here
     instead of dropping onto the page */
  const had = b.contains(document.activeElement), r = last;
  b.innerHTML = stateHTML();
  const go = $('[data-su-open]', b); if (go) go.addEventListener('click', () => open(r));
  if (had && !b.contains(document.activeElement)) { const to = go || $('[data-set="checkupd"]'); if (to) to.focus({ preventScroll: true }); }
}
function stateHTML() {
  const r = last;
  if (asking && (!r || !r.ok || !r.newer)) return `<div class="su-ok su-ask" role="status"><span class="su-spin"></span><span>${t('Checking GitHub…')}</span></div>`;
  if (!invoke) return `<div class="su-ok">${ic('info')}<span>${t('This only works inside the app.')}</span></div>`;
  if (r && !r.ok) return `<div class="su-ok su-bad">${ic('alert')}<span>${t("Couldn't reach GitHub. Check your connection and try again.")}</span></div>`;
  if (!r || !r.newer) return r ? `<div class="su-ok">${ic('check')}<span>${t('You are on the latest version.')}</span></div>` : '';
  const k = kindOf(r.current, r.latest);
  if (k === 'minor' && (stagedVer === r.latest || staging === r.latest)) {
    const ready = stagedVer === r.latest;
    return `<div class="su-new ${k}">${ready ? ic('sparkle') : '<span class="su-spin"></span>'}<div><b>${ready ? t('StellarConvert {v} is ready', { v: esc(r.latest) }) : t('Downloading {v} in the background…', { v: esc(r.latest) })}</b><span>${ready ? t('It installs by itself the next time you open StellarConvert.') : t('New features and fixes. It installs the next time you open StellarConvert.')}</span></div><button class="btn ${ready ? 'pri' : 'sec'} sm" data-su-open>${ready ? t('Update now') : t('See and update')}</button></div>`;
  }
  return `<div class="su-new ${k}">${ic(k === 'patch' ? 'info' : 'sparkle')}<div><b>${k === 'patch' ? t('Minor update {v} available', { v: esc(r.latest) }) : t('New version {v} available', { v: esc(r.latest) })}</b><span>${k === 'patch' ? t('Small fixes. StellarConvert does not interrupt you for these.') : t('New features and fixes.')}</span></div><button class="btn pri sm" data-su-open>${t('See and update')}</button></div>`;
}
/* the release notes of this version, or of the new one when there is one */
function openNotes() { openUrl(last && last.newer && last.url ? last.url : `${REL}/tag/v${R.VERSION}`); }

/* app.js calls this once the start screen is gone */
function boot() {
  if (!invoke || !MAIN) return;
  bootAt = Date.now();
  setTimeout(afterUpdate, 900);
  const auto = () => { if (S().autoUpdate !== false) check(false); };
  setTimeout(auto, 3500);
  clearInterval(timer); timer = setInterval(auto, 6 * 3600 * 1000);
}
/* for screenshots in the preview: the next feature version after this one */
const demo = () => open({ current: R.VERSION, latest: R.VERSION.replace(/^(\d+)\.(\d+)\..*$/, (m, a, b) => `${a}.${+b + 1}.0`), date: new Date().toISOString(), size: 9123456, mode: 'direct',
  notes: '### New\n\n- **Updates by themselves**: StellarConvert checks GitHub when it opens.\n- Faster video conversions.\n\n### Fixes\n\n- Long file names are kept whole.' });
Object.assign(R.update, { check, open, boot, atStart, paintSettings, openNotes, copyNote, lastNote, demo,
  progressDemo: () => { demo(); running = true; progressView(); stepTo('download'); bar(.42); say(t('Downloading, {got} of {total}', { got: mb(3.8 * 1048576), total: mb(9123456) })); } });
})();
