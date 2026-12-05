// The interface's sentences, by area (src/i18n/README.md): every literal key the code passes to t() / R.t() / R.tc(),
// every data-t text and data-t-attr attribute of index.html, and the catalog's format names.
//   node tools/i18n.mjs            prints { area: [keys] } as JSON
//   node tools/i18n.mjs --missing  prints, per language, the keys it lacks (as { lang: { area: [keys] } })
//   node tools/i18n.mjs --sync     drops keys the interface no longer uses and puts each key in its area's file
import { readFileSync, writeFileSync, existsSync, readdirSync, mkdirSync } from 'node:fs';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const src = join(root, 'src'), I18N = join(src, 'i18n');
export const LANGS = ['es', 'pt', 'it', 'fr', 'zh', 'ja', 'ru'];
/* which file's sentences go to which area */
const AREA_OF = { 'app.js': 'convert', 'settings.js': 'settings', 'update.js': 'settings', 'catalog.js': 'formats' };
const read = p => readFileSync(join(root, p), 'utf8');
const unesc = s => s.replace(/\\n/g, '\n').replace(/\\t/g, '\t').replace(/\\(['"`\\])/g, '$1');
const unhtml = s => s.replace(/&amp;/g, '&').replace(/&lt;/g, '<').replace(/&gt;/g, '>').replace(/&quot;/g, '"').replace(/&#39;/g, "'");

export function keys() {
  const by = { common: new Set(), shell: new Set(), convert: new Set(), formats: new Set(), settings: new Set() };
  const seen = new Set();
  const add = (area, k) => { if (!k || seen.has(k)) return; seen.add(k); by[area].add(k); };
  const keyRe = /\b(?:R\.)?t\(\s*(?:'((?:[^'\\]|\\.)*)'|"((?:[^"\\]|\\.)*)"|`((?:[^`\\$]|\\.)*)`)/g, ctxRe = /\bR\.tc\(\s*'([^']+)'\s*,\s*'((?:[^'\\]|\\.)*)'/g;
  /* the page first: what the window shows before any script */
  const html = read('src/index.html');
  for (const [, k] of html.matchAll(/<[a-z0-9]+\b[^>]*\sdata-t(?=[\s>])[^>]*>([^<]+)</gi)) add('shell', unhtml(k.trim()));
  for (const [tag] of html.matchAll(/<[a-z0-9]+\b[^>]*data-t-attr="[^"]+"[^>]*>/gi)) {
    const attrs = /data-t-attr="([^"]+)"/.exec(tag)[1].split(/\s+/);
    for (const a of attrs) { const m = new RegExp(`\\s${a}="([^"]*)"`).exec(tag); if (m) add('shell', unhtml(m[1])); }
  }
  for (const f of readdirSync(join(src, 'js')).filter(f => f.endsWith('.js') && f !== 'i18n.js')) {
    const area = AREA_OF[f] || 'common', code = read(`src/js/${f}`);
    for (const m of code.matchAll(keyRe)) add(area, unesc(m[1] ?? m[2] ?? m[3]));
    for (const m of code.matchAll(ctxRe)) add(area, `${m[1]}|${unesc(m[2])}`);
  }
  /* the catalog's names: those that are words, not just a format's own name */
  for (const [, n] of read('src/js/catalog.js').matchAll(/"name":"([^"]+)"/g)) if (/[a-z]{3}/.test(n) && !/^(WebP|Netpbm|Markdown|Opus|QuickTime|Matroska|WebM|WebVTT|SubRip|Word|Excel|YAML|TOML)$/.test(n)) add('formats', n);
  return Object.fromEntries(Object.entries(by).map(([a, s]) => [a, [...s]]));
}

export function dict(lang) {
  const d = {}; const dir = join(I18N, lang);
  if (existsSync(dir)) for (const f of readdirSync(dir)) if (f.endsWith('.json')) Object.assign(d, JSON.parse(readFileSync(join(dir, f), 'utf8')));
  return d;
}

if (import.meta.url === `file://${process.argv[1]}`) {
  const k = keys(), flag = process.argv[2];
  if (!flag) console.log(JSON.stringify(k, null, 1));
  else if (flag === '--missing') {
    const out = {};
    for (const lang of LANGS) { const d = dict(lang); const m = {}; for (const [a, l] of Object.entries(k)) { const x = l.filter(s => !(s in d) || d[s] === ''); if (x.length) m[a] = x; } if (Object.keys(m).length) out[lang] = m; }
    console.log(JSON.stringify(out, null, 1));
  } else if (flag === '--sync') {
    for (const lang of LANGS) {
      const d = dict(lang); mkdirSync(join(I18N, lang), { recursive: true });
      for (const f of readdirSync(join(I18N, lang))) if (f.endsWith('.json') && !(f.slice(0, -5) in k)) console.warn(`i18n/${lang}/${f} is not an area: left as it is`);
      for (const [a, l] of Object.entries(k)) {
        const o = {}; for (const s of l) if (s in d) o[s] = d[s];
        writeFileSync(join(I18N, lang, `${a}.json`), JSON.stringify(o, null, 1) + '\n');
      }
    }
  }
}
