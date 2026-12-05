/* StellarConvert · a PDF's pages as pictures, or its text, drawn by pdf.js (vendor/pdfjs, loaded the first time it is
   needed) in the interface itself: the engine has no PDF renderer. R.pdfweb.convert(file, to, o) reads the file
   (read_bytes: only files that were added), draws each page and writes it as a new file (write_result): one PDF of one
   page becomes "name.png" beside it; more pages go into a new folder "name (pages)" as "name 001.png"... Its text
   becomes one "name.txt". Progress and cancelling as for the engine's jobs. */
'use strict';
(() => {
const V = p => new URL(`vendor/${p}`, location.href).href;
let libP = null;
const lib = () => libP || (libP = import(V('pdfjs/pdf.min.js')).then(m => { m.GlobalWorkerOptions.workerSrc = V('pdfjs/pdf.worker.min.js'); return m; }, e => { libP = null; throw e; }));
const MIME = { png: 'image/png', jpg: 'image/jpeg', webp: 'image/webp' };
/* the biggest page drawn: 8 000 px on its longer side, and 40 M pixels */
const MAX_SIDE = 8000, MAX_PX = 40e6;

const blobOf = (canvas, type, q) => new Promise((res, rej) => canvas.toBlob(b => b ? res(b) : rej(new Error('encode')), type, q));

async function convert(file, to, o = {}) {
  const N = R.native, cancelled = o.cancelled || (() => false), progress = o.progress || (() => {});
  const bytes = await N.bytes(file.path);
  if (cancelled()) throw 'cancelled';
  const pdfjs = await lib();
  let doc;
  try {
    doc = await pdfjs.getDocument({ data: bytes, cMapUrl: V('pdfjs/cmaps/'), cMapPacked: true, standardFontDataUrl: V('pdfjs/standard_fonts/'), wasmUrl: V('pdfjs/wasm/'), iccUrl: V('pdfjs/iccs/'), isEvalSupported: false }).promise;
  } catch (e) {
    throw /password/i.test(String(e && (e.name || e.message))) ? 'bad_input: password' : 'bad_input: not a PDF it can read';
  }
  const sep = N.sep, stem = file.name.replace(/\.pdf$/i, ''), dir = o.outDir || file.dir;
  const n = doc.numPages;
  try {
    if (to === 'txt') {
      let text = '';
      for (let i = 1; i <= n; i++) {
        if (cancelled()) throw 'cancelled';
        const page = await doc.getPage(i), tc = await page.getTextContent();
        let line = '';
        for (const it of tc.items) { line += it.str; if (it.hasEOL) { text += line.replace(/\s+$/, '') + '\n'; line = ''; } }
        if (line) text += line.replace(/\s+$/, '') + '\n';
        text += n > 1 && i < n ? '\n\f\n' : '';
        page.cleanup(); progress(i / n * .95);
      }
      const enc = new TextEncoder().encode(text.replace(/\n\f\n/g, '\n\n'));
      const out = await N.writeResult(`${dir}${sep}${o.name || stem}.txt`, enc);
      return { output: out, bytes: enc.length, note: text.trim() ? null : 'No text in this PDF: its pages are pictures' };
    }
    const type = MIME[to]; if (!type) throw 'unsupported';
    const dpi = Math.max(36, Math.min(600, o.dpi || 150)), q = Math.max(.1, Math.min(1, (o.quality || 88) / 100));
    const folder = n > 1 ? `${dir}${sep}${o.name || stem} (${R.t('pages')})` : dir;
    const width = String(n).length < 3 ? 3 : String(n).length;
    let total = 0, first = null;
    for (let i = 1; i <= n; i++) {
      if (cancelled()) throw 'cancelled';
      const page = await doc.getPage(i);
      let vp = page.getViewport({ scale: dpi / 72 });
      const shrink = Math.min(1, MAX_SIDE / Math.max(vp.width, vp.height), Math.sqrt(MAX_PX / (vp.width * vp.height)));
      if (shrink < 1) vp = page.getViewport({ scale: dpi / 72 * shrink });
      const c = document.createElement('canvas'); c.width = Math.max(1, Math.floor(vp.width)); c.height = Math.max(1, Math.floor(vp.height));
      const g = c.getContext('2d', { alpha: to === 'png' });
      /* JPEG has no transparency: pages are white, as on paper (PNG and WebP too, so they look the same) */
      g.fillStyle = '#fff'; g.fillRect(0, 0, c.width, c.height);
      await page.render({ canvasContext: g, viewport: vp, background: 'rgb(255,255,255)' }).promise;
      const blob = await blobOf(c, type, type === 'image/png' ? undefined : q);
      c.width = c.height = 0; page.cleanup();
      /* a webview that can't write WebP gives a PNG instead: said, not hidden */
      if (blob.type !== type) throw 'unsupported: this system cannot write ' + to.toUpperCase();
      const data = new Uint8Array(await blob.arrayBuffer());
      const name = n > 1 ? `${o.name || stem} ${String(i).padStart(width, '0')}.${to}` : `${o.name || stem}.${to}`;
      const out = await N.writeResult(`${folder}${sep}${name}`, data);
      if (!first) first = out;
      total += data.length;
      progress(i / n);
    }
    return { output: first, folder: n > 1 ? folder : null, bytes: total, note: n > 1 ? `${n} pages` : null };
  } finally {
    doc.destroy();
  }
}
R.pdfweb = { convert };
})();
