/* StellarConvert · translations (StellarHub's js/i18n.js, the same rules). Loaded BEFORE every other script, because
   some text is built as soon as a script loads. Strings are written in English in the code and wrapped:
   R.t('Open a file'), R.t('{n} files', { n }). Each language has one JSON file per area in i18n/<lang>/<area>.json,
   { "English text": "translation" }; the rules, the tone and the glossary are in i18n/README.md.

   Which language: the setting in Settings > Language ('auto' or nothing saved = the Windows display language), kept in
   localStorage so it is known synchronously at the next start. Changing it reloads the window. */
'use strict';
(() => {
const R = window.R = window.R || {};
const LANGS = [
  // code, name in its own language, name in English, locale for numbers, dates and sorting
  ['en', 'English', 'English', 'en-US'],
  ['es', 'Español', 'Spanish', 'es-ES'],
  ['pt', 'Português (Brasil)', 'Portuguese (Brazil)', 'pt-BR'],
  ['it', 'Italiano', 'Italian', 'it-IT'],
  ['fr', 'Français', 'French', 'fr-FR'],
  ['zh', '简体中文', 'Chinese (Simplified)', 'zh-CN'],
  ['ja', '日本語', 'Japanese', 'ja-JP'],
  ['ru', 'Русский', 'Russian', 'ru-RU'],
];
/* the dictionary files every language may have (a missing one stays in English) */
const AREAS = ['common', 'shell', 'convert', 'formats', 'settings'];
const CODES = LANGS.map(l => l[0]);

function systemLang() {
  for (const l of (navigator.languages && navigator.languages.length ? navigator.languages : [navigator.language || 'en'])) {
    const c = String(l).toLowerCase().split('-')[0];
    if (CODES.includes(c)) return c;
  }
  return 'en';
}
function stored() { try { return localStorage.getItem('sc.lang'); } catch { return null; } }
/* 'auto' (or nothing saved) follows Windows; anything else must be a known code */
function resolve(pref) { return pref && pref !== 'auto' && CODES.includes(pref) ? pref : systemLang(); }

const pref = stored() || 'auto';
const lang = resolve(pref);
const dict = Object.create(null);
/* one synchronous GET per area (a few small files, read before the first paint) */
function readJSON(url) {
  try {
    const x = new XMLHttpRequest();
    x.open('GET', url, false); // synchronous on purpose: see the note at the top
    x.overrideMimeType('application/json');
    x.send();
    if (x.status === 200 || (x.status === 0 && x.responseText)) return JSON.parse(x.responseText);
  } catch { /* a missing or broken file */ }
  return null;
}
if (lang !== 'en') for (const area of AREAS) { const part = readJSON(`i18n/${lang}/${area}.json`); if (part) Object.assign(dict, part); }

const fill = (s, vars) => vars ? s.replace(/\{(\w+)\}/g, (m, k) => (k in vars && vars[k] !== undefined && vars[k] !== null) ? vars[k] : m) : s;
/* t('Text') or t('{n} of {total}', { n, total }). Unknown text comes back in English, never empty. */
function t(s, vars) {
  if (s === undefined || s === null) return '';
  const k = String(s);
  /* "125 %": a number never ends a line apart from its % (a no-break space, written as an escape: the character
     itself was lost once and the rule did nothing) */
  return fill(dict[k] !== undefined && dict[k] !== '' ? dict[k] : k, vars).replace(/(\d) %/g, '$1\u00a0%');
}
/* the same English word can mean different things: tc('reader', 'Open') looks up "reader|Open" first, then "Open" */
function tc(ctx, s, vars) {
  const k = ctx + '|' + s;
  return dict[k] !== undefined && dict[k] !== '' ? fill(dict[k], vars).replace(/(\d) %/g, '$1\u00a0%') : t(s, vars);
}

/* static text in index.html: <b data-t>Settings</b> translates its text; data-t-attr="title aria-label placeholder"
   translates those attributes (their English value is the key) */
function translateStatic(root = document) {
  if (lang === 'en') return;
  root.querySelectorAll('[data-t]').forEach(el => {
    if (!el.children.length && el.textContent.trim()) el.textContent = t(el.textContent.trim());
  });
  root.querySelectorAll('[data-t-attr]').forEach(el => {
    for (const a of el.dataset.tAttr.split(/\s+/)) if (el.hasAttribute(a)) el.setAttribute(a, t(el.getAttribute(a)));
  });
}
if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', () => translateStatic(), { once: true });
else translateStatic();

const locale = (LANGS.find(l => l[0] === lang) || LANGS[0])[3];
document.documentElement.lang = lang;
R.t = t;
R.tc = tc;
R.i18n = {
  lang, pref, LANGS, CODES, AREAS, systemLang, resolve, locale,
  has: s => dict[s] !== undefined,
  translateStatic,
  /* remember the choice for the next start (synchronously readable) */
  remember(p) { try { localStorage.setItem('sc.lang', p || 'auto'); } catch {} },
};
/* numbers in the language's own way (1.234,5 in Spanish) */
/* (one formatter per number of decimals: making one each time cost more than the list it was for) */
const numFmt = new Map();
R.num = (n, d = 0) => {
  const k = `${locale}|${d}`;
  let f = numFmt.get(k); if (!f) numFmt.set(k, f = new Intl.NumberFormat(locale, { minimumFractionDigits: d, maximumFractionDigits: d }));
  return f.format(+n || 0);
};
})();
