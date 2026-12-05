// Unit tests for what the interface does without a browser, run by CI after the interface checks and locally with
// `node tools/test.mjs`: the catalog the whole app is built on (src/js/catalog.js, written from the engine's
// catalog.rs: every id once, every extension once, every target a format the engine knows or an archive to pack into,
// only sound and video through FFmpeg) and core.js's small formatting helpers (sizes, extensions, escaping). The
// conversions themselves are the engine's and are tested there (cargo test in src-tauri/engine). The modules are
// loaded as the page loads them, into a context with a `window` and as much of a document as core.js touches.
import { readFileSync, existsSync } from 'node:fs';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import vm from 'node:vm';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const noop = () => {};
/* a stand-in for any DOM object: every property and call gives another one (core.js only wires things up at load) */
const any = () => new Proxy(function () {}, { get: (t, k) => k === Symbol.toPrimitive ? () => '' : any(), apply: () => any(), construct: () => any() });
const ctx = {
  console, performance, document: any(), navigator: { userAgent: 'node', languages: ['en-US'] },
  localStorage: { getItem: () => null, setItem: noop }, matchMedia: () => ({ matches: false, addEventListener: noop }),
  addEventListener: noop, requestAnimationFrame: noop,
};
ctx.window = ctx;
vm.createContext(ctx);
let loadErr = '';
for (const f of ['icons/map.js', 'js/catalog.js', 'js/core.js']) {
  try { vm.runInContext(readFileSync(join(root, 'src', f), 'utf8'), ctx, { filename: f }); }
  catch (e) { loadErr += `${f} could not be loaded: ${e.message}\n`; }
}
const R = ctx.R || {};
/* js/i18n.js gives R.t and R.num in the page; here English, as the page shows it with no translation */
R.t = (s, v) => v ? String(s).replace(/\{(\w+)\}/g, (m, k) => (k in v ? v[k] : m)) : String(s);
R.num = (n, d = 0) => (+n || 0).toLocaleString('en-US', { minimumFractionDigits: d, maximumFractionDigits: d });

let passed = 0;
const fails = [];
const test = async (name, fn) => { try { await fn(); passed++; } catch (e) { fails.push(`${name}: ${e.message}`); } };
const ok = (cond, msg) => { if (!cond) throw new Error(msg); };
const dups = list => [...new Set(list.filter((x, i) => list.indexOf(x) !== i))];

await test('the modules load', () => ok(!loadErr, loadErr.trim()));

// ---------- the catalog ----------
const CAT = R.CATALOG || [];
const ids = new Set(CAT.map(f => f.id));
const KINDS = ['image', 'pdf', 'audio', 'video', 'document', 'data', 'archive', 'subtitles'];
/* what any file can be packed into (catalog.rs ARC_OUT, js/app.js PACK) */
const PACK = ['zip', '7z', 'tar', 'tgz'];

await test('catalog: there is one, and every format is complete', () => {
  ok(CAT.length > 0, 'R.CATALOG is empty');
  for (const f of CAT) {
    ok(/^[a-z0-9]+$/.test(f.id), `a format's id is not a plain lower-case word: ${JSON.stringify(f.id)}`);
    ok(typeof f.name === 'string' && f.name.trim(), `${f.id} has no name`);
    ok(KINDS.includes(f.kind), `${f.id} is of an unknown kind: ${f.kind}`);
    ok(Array.isArray(f.ext) && f.ext.length, `${f.id} has no extensions`);
    ok(Array.isArray(f.to) && f.to.length, `${f.id} becomes nothing`);
    for (const k of ['ffmpeg', 'web', 'system']) ok(typeof f[k] === 'boolean', `${f.id}.${k} is not true or false`);
  }
});
await test('catalog: every id once', () => {
  const d = dups(CAT.map(f => f.id));
  ok(!d.length, `ids listed twice: ${d.join(', ')}`);
});
await test('catalog: every extension once, lower case, without its dot', () => {
  const all = CAT.flatMap(f => f.ext);
  const d = dups(all);
  ok(!d.length, `extensions in two formats (a file would be read as either): ${d.join(', ')}`);
  for (const e of all) ok(/^[a-z0-9]+(\.[a-z0-9]+)?$/.test(e), `a bad extension: ${JSON.stringify(e)}`);
  /* a compound extension is only TAR.GZ's: format_of in catalog.rs knows that one by name */
  for (const e of all.filter(e => e.includes('.'))) ok(e === 'tar.gz', `a compound extension catalog.rs doesn't look for: ${e}`);
});
await test('catalog: every target is a format it knows, or an archive to pack into', () => {
  for (const f of CAT) {
    for (const to of f.to) ok(ids.has(to) || PACK.includes(to), `${f.id} becomes ${to}, which is no format`);
    const d = dups(f.to);
    ok(!d.length, `${f.id} lists a target twice: ${d.join(', ')}`);
  }
  for (const p of PACK) ok(ids.has(p), `the archive ${p} is a target but no format`);
});
await test('catalog: a format\'s id is one of its extensions (its usual one, as catalog.rs says)', () => {
  for (const f of CAT) ok(f.ext.includes(f.id), `${f.id} is none of its extensions (${f.ext.join(' ')})`);
});
await test('catalog: sound and video go through FFmpeg, nothing else does', () => {
  for (const f of CAT) ok(f.ffmpeg === (f.kind === 'audio' || f.kind === 'video'), `${f.id} (${f.kind}) ffmpeg is ${f.ffmpeg}`);
});
await test('catalog: a video can become sound, sound never becomes a video', () => {
  const kindOf = id => (CAT.find(f => f.id === id) || {}).kind;
  for (const f of CAT.filter(f => f.kind === 'audio')) for (const to of f.to) ok(kindOf(to) === 'audio', `${f.id} becomes ${to} (${kindOf(to)})`);
  ok(CAT.filter(f => f.kind === 'video').every(f => f.to.some(to => kindOf(to) === 'audio')), 'a video that cannot give its sound');
});
await test('catalog: every kind has formats, in the order the formats page lists them', () => {
  for (const k of KINDS) ok(CAT.some(f => f.kind === k), `no format of the kind ${k}`);
});

// ---------- core.js helpers ----------
await test('sizes: bytes, KB, then one decimal, never 1024 of a unit', () => {
  ok(R.bytes(0) === '0 B' && R.bytes(1023) === '1023 B', `${R.bytes(0)}, ${R.bytes(1023)}`);
  ok(R.bytes(1024) === '1 KB' && R.bytes(1536) === '2 KB', `${R.bytes(1024)}, ${R.bytes(1536)}`);
  ok(R.bytes(1048575) === '1.0 MB', `1048575 bytes: ${R.bytes(1048575)} (it rounds up to 1024 KB)`);
  ok(R.bytes(5 * 1048576) === '5.0 MB', R.bytes(5 * 1048576));
  ok(R.bytes(1023.97 * 1048576) === '1.0 GB', `just under 1 GB: ${R.bytes(1023.97 * 1048576)}`);
  ok(R.bytes('x') === '0 B', `not a number: ${R.bytes('x')}`);
  ok(R.mb(.5) === '500 KB' && R.mb(.9996) === '1.0 MB' && R.mb(12.34) === '12.3 MB', `${R.mb(.5)}, ${R.mb(.9996)}, ${R.mb(12.34)}`);
});
await test('extensions: the last one, lower case', () => {
  ok(R.ext('Photo.JPG') === 'jpg' && R.ext('a.tar.gz') === 'gz' && R.ext('README') === '' && R.ext('') === '' && R.ext(null) === '',
    `${R.ext('Photo.JPG')} ${R.ext('a.tar.gz')} ${R.ext('README')}`);
});
await test('escaping: nothing a file name holds becomes markup', () => {
  ok(R.esc(`<img src=x onerror="a('b')">&`) === '&lt;img src=x onerror=&quot;a(&#39;b&#39;)&quot;&gt;&amp;', R.esc(`<img src=x onerror="a('b')">&`));
  ok(R.esc(null) === '' && R.esc(0) === '0', 'null and 0');
});
await test('file icons: by the longest extension, folders as folders, and every icon is a file', () => {
  ok(R.fileIcon('backup.tar.gz') !== 'file', `.tar.gz: ${R.fileIcon('backup.tar.gz')}`);
  ok(R.fileIcon('song.ogg') === 'audio' && R.fileIcon('IMG_0001.HEIC') === 'image', `${R.fileIcon('song.ogg')} ${R.fileIcon('IMG_0001.HEIC')}`);
  ok(R.fileIcon('no-extension') === 'file', R.fileIcon('no-extension'));
  ok(/folder/.test(R.fileIcon('Something', true)), R.fileIcon('Something', true));
  for (const f of CAT) for (const e of f.ext) {
    const id = R.fileIcon(`x.${e}`);
    ok(existsSync(join(root, 'src/icons/svg', `${id}.svg`)), `.${e} gets the icon ${id}, which is not in src/icons/svg`);
    ok(id !== 'file', `.${e} (${f.name}) has only the generic icon`);
    if (['image', 'audio', 'video'].includes(f.kind) && !(f.kind === 'image' && ['svg', 'ico'].includes(id))) ok(id === f.kind, `.${e} is ${f.kind} but gets the icon ${id}`);
  }
});

if (fails.length) { console.error(`✗ ${fails.length} failed, ${passed} passed\n  ${fails.join('\n  ')}`); process.exit(1); }
console.log(`✓ ${passed} unit tests passed`);
