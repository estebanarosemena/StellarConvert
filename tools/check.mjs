// Interface checks, run by CI before every build and locally with `node tools/check.mjs`:
// - every script parses;
// - every file index.html, the CSS and the icon map point to exists;
// - the version is the same in tauri.conf.json, Cargo.toml and the interface (js/core.js R.VERSION);
// - no hex colours in convert.css (the design system's rule: tokens only);
// - every sound the code plays is a file in src/sounds;
// - every sentence is translated, in the interface (tools/i18n.mjs) and in the installer's eight languages;
// - the installer's right-click entry covers exactly the extensions of the catalog;
// - FORMATS.md is the one the catalog makes.
import { readFileSync, existsSync, readdirSync } from 'node:fs';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { execFileSync } from 'node:child_process';
import { keys, dict, LANGS } from './i18n.mjs';
import { catalog } from './formats.mjs';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const src = join(root, 'src');
const fails = [];
const fail = m => fails.push(m);
const read = p => readFileSync(join(root, p), 'utf8');

// scripts parse
for (const f of readdirSync(join(src, 'js')).filter(f => f.endsWith('.js'))) {
  try { execFileSync(process.execPath, ['--check', join(src, 'js', f)], { stdio: 'pipe' }); }
  catch (e) { fail(`js/${f} does not parse:\n${e.stderr}`); }
}

// files referenced by the page and the stylesheets
const html = read('src/index.html');
for (const [, ref] of html.matchAll(/(?:src|href)="([^"#:]+)"/g)) if (!existsSync(join(src, ref))) fail(`index.html points to a missing file: ${ref}`);
for (const css of ['css/stellar.css', 'css/convert.css', 'css/update.css']) {
  if (!existsSync(join(src, css))) { fail(`${css} is missing`); continue; }
  for (const [, ref] of read(`src/${css}`).matchAll(/url\(([^)'"]+)\)/g)) if (!ref.startsWith('data:') && !existsSync(join(src, 'css', ref))) fail(`${css} points to a missing file: ${ref}`);
}

// the icon map
const map = read('src/icons/map.js');
const ids = new Set([...map.matchAll(/:"([a-z0-9_-]+)"/g)].map(m => m[1]));
for (const id of ids) if (!existsSync(join(src, 'icons', 'svg', `${id}.svg`))) fail(`icons/map.js names a missing icon: ${id}.svg`);

// one version everywhere
const conf = JSON.parse(read('src-tauri/tauri.conf.json')).version;
const cargo = /^version = "([^"]+)"/m.exec(read('src-tauri/Cargo.toml'))[1];
const ui = /R\.VERSION = '([^']+)'/.exec(read('src/js/core.js'));
if (!ui) fail('js/core.js has no R.VERSION');
else if (new Set([conf, cargo, ui[1]]).size !== 1) fail(`versions differ: tauri.conf.json ${conf}, Cargo.toml ${cargo}, core.js ${ui[1]}`);

// tokens only in the app's stylesheet. One use of a hex is allowed: white or black as the second colour of a
// color-mix(), which only lightens or darkens a token (.tg.on: color-mix(in oklab, var(--accent) 88%, #fff))
{
  const mixes = /color-mix\((?:[^()]|\([^()]*\))*\)/g;
  const css = read('src/css/convert.css').replace(/\/\*[\s\S]*?\*\//g, '')
    .replace(mixes, m => m.replace(/,\s*#(?:fff|ffffff|000|000000)\b(?=\s*(?:\d+(?:\.\d+)?%)?\s*\)$)/i, ', white'));
  for (const rule of css.split('}')) {
    const hex = rule.match(/#[0-9a-fA-F]{3,8}\b/g);
    if (hex) fail(`convert.css uses a hex colour, not a token: ${hex[0]} in "${rule.trim().slice(0, 80)}"`);
  }
}

// sounds: every event of js/core.js (SOUND_EV, its own file or the one its f: names; the swooshes) is a file in
// src/sounds, and every R.sound('x') the code plays is an event
{
  const core = read('src/js/core.js');
  const files = new Set(readdirSync(join(src, 'sounds')).filter(f => f.endsWith('.ogg')).map(f => f.replace(/\.ogg$/, '')));
  const block = /const SOUND_EV = \{([\s\S]*?)\n\};/.exec(core);
  const events = new Set();
  if (!block) fail('js/core.js has no SOUND_EV');
  else for (const [, ev, body] of block[1].matchAll(/(\w+): \{([^}]*)\}/g)) {
    events.add(ev);
    const file = /\bf: '(\w+)'/.exec(body)?.[1] || ev;
    if (!files.has(file)) fail(`sound ${ev} has no file: sounds/${file}.ogg`);
  }
  for (const [, file] of (/const SWOOSH = [\s\S]*?\]\] \};/.exec(core)?.[0] || '').matchAll(/\['(\w+)', [\d.]+\]/g)) if (!files.has(file)) fail(`the swoosh ${file} has no file`);
  for (const f of readdirSync(join(src, 'js')).filter(f => f.endsWith('.js'))) {
    for (const [, ev] of read(`src/js/${f}`).matchAll(/\bR\.sound\('(\w+)'/g)) if (events.size && !events.has(ev)) fail(`js/${f} plays a sound core.js doesn't know: ${ev}`);
  }
}

// translations (src/i18n/README.md, tools/i18n.mjs): every sentence of the interface has its entry in every language,
// and a translation keeps the key's {placeholders} and HTML tags
{
  const all = [...new Set(Object.values(keys()).flat())];
  const marks = s => [...String(s).matchAll(/\{\w+\}|<\/?[a-z]+\b/gi)].map(x => x[0]).sort().join(' ');
  for (const lang of LANGS) {
    let d;
    try { d = dict(lang); } catch (e) { fail(`i18n/${lang}: a file is not valid JSON: ${e.message}`); continue; }
    let missing = 0;
    for (const k of all) {
      if (!(k in d) || d[k] === '') { missing++; continue; }
      if (marks(k.replace(/^[a-z]+\|/, '')) !== marks(d[k])) fail(`i18n/${lang}: "${k.slice(0, 50)}" changes its {placeholders} or tags`);
    }
    if (missing) fail(`i18n/${lang}: ${missing} of ${all.length} keys have no translation (node tools/i18n.mjs --missing)`);
  }
}

// the installer (packaging/StellarConvert.iss): its eight languages; every message it shows has its text in each of
// them, and every message its script asks for ({cm:X}, CustomMessage('X')) exists
const iss = read('packaging/StellarConvert.iss');
{
  const ISS_LANGS = ['english', 'spanish', 'portuguese', 'italian', 'french', 'chinesesimplified', 'japanese', 'russian'];
  const langs = [...iss.matchAll(/^Name: "(\w+)"; MessagesFile:/gm)].map(m => m[1]);
  if (langs.join() !== ISS_LANGS.join()) fail(`StellarConvert.iss: its languages are ${langs.join(', ')}, not ${ISS_LANGS.join(', ')}`);
  const msgs = lang => new Set([...iss.matchAll(new RegExp(`^${lang}\\.(\\w+)=`, 'gm'))].map(m => m[1]));
  const en = msgs('english');
  for (const lang of ISS_LANGS.slice(1)) {
    const have = msgs(lang), missing = [...en].filter(k => !have.has(k)), extra = [...have].filter(k => !en.has(k));
    if (missing.length) fail(`StellarConvert.iss: ${lang} has no text for ${missing.join(', ')}`);
    if (extra.length) fail(`StellarConvert.iss: ${lang} has messages English lacks: ${extra.join(', ')}`);
  }
  for (const [, k] of iss.matchAll(/(?:\{cm:|CustomMessage\(')(\w+)/g)) if (!en.has(k)) fail(`StellarConvert.iss asks for a message it doesn't define: ${k}`);
}

// the right-click entry is offered for every extension of the catalog, and only for those. Compound extensions (tar.gz)
// are left out on purpose: Windows only looks at the last one (see the .iss)
{
  const inIss = [...iss.matchAll(/^#expr Rest = "([^"]*)"/gm)].flatMap(m => m[1].split(/\s+/).filter(Boolean));
  const inCat = catalog().flatMap(f => f.ext).filter(e => !e.includes('.'));
  const dup = inIss.filter((e, i) => inIss.indexOf(e) !== i);
  if (dup.length) fail(`StellarConvert.iss lists an extension twice: ${dup.join(', ')}`);
  const lack = inCat.filter(e => !inIss.includes(e)), more = inIss.filter(e => !inCat.includes(e));
  if (lack.length) fail(`StellarConvert.iss: no right-click entry for ${lack.map(e => `.${e}`).join(' ')} (in src/js/catalog.js)`);
  if (more.length) fail(`StellarConvert.iss: a right-click entry for ${more.map(e => `.${e}`).join(' ')}, which the catalog doesn't read`);
}

/* FORMATS.md, the list of everything it converts, is generated from the catalog and must match it */
try { execFileSync(process.execPath, [join(root, 'tools', 'formats.mjs'), '--check'], { stdio: 'pipe' }); }
catch { fail('FORMATS.md is out of date: run node tools/formats.mjs'); }

if (fails.length) { console.error(fails.map(f => `✗ ${f}`).join('\n')); process.exit(1); }
console.log(`✓ interface checks passed (version ${conf})`);
