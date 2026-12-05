// Release signing for StellarConvert's updater (StellarHub's tools/release_sign.py, with Node's own Ed25519).
//
//   node tools/release-sign.mjs keygen [--out FILE]        create the release key (once), outside the repository
//   node tools/release-sign.mjs pubkey [--key FILE]        print the public key (hex) for TRUSTED_KEYS in src-tauri/src/update.rs
//   node tools/release-sign.mjs sign FILE... --version X   write FILE.sig next to each file (the release workflow does this)
//   node tools/release-sign.mjs verify FILE SIG --version X [--pubkey HEX]   check a download (anyone can run this)
//
// The secret key is a PKCS#8 PEM. The release workflow reads it from the STELLARCONVERT_RELEASE_KEY secret (the whole
// PEM text); on a PC it is read from --key FILE. It must never be inside the repository. What is signed is the
// manifest (update.rs manifest()): the file name, the version and the SHA-256 of the file, so a signature can't be
// moved to another file or another version.
import { createHash, createPrivateKey, createPublicKey, generateKeyPairSync, sign, verify } from 'node:crypto';
import { existsSync, mkdirSync, readFileSync, realpathSync, writeFileSync } from 'node:fs';
import { basename, dirname, join, resolve, sep } from 'node:path';
import { homedir } from 'node:os';
import { fileURLToPath, pathToFileURL } from 'node:url';

export const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const UPDATE_RS = join(ROOT, 'src-tauri', 'src', 'update.rs');

/* the exact text that is signed for a release file (the same as update.rs manifest()) */
export const manifest = (name, version, sha256hex) => Buffer.from(`StellarConvert release\nfile: ${name}\nversion: ${version}\nsha256: ${sha256hex.toLowerCase()}\n`, 'utf8');
export const sha256 = bytes => createHash('sha256').update(bytes).digest('hex');
/* the public keys the app accepts, read from update.rs */
export function trustedKeys() {
  const m = /TRUSTED_KEYS: &\[&str\] = &\[([\s\S]*?)\];/.exec(readFileSync(UPDATE_RS, 'utf8'));
  return m ? [...m[1].matchAll(/"([0-9a-f]{64})"/gi)].map(x => x[1].toLowerCase()) : [];
}
export const publicHex = key => Buffer.from(createPublicKey(key).export({ format: 'jwk' }).x, 'base64url').toString('hex');
const publicFromHex = hex => createPublicKey({ key: { kty: 'OKP', crv: 'Ed25519', x: Buffer.from(hex, 'hex').toString('base64url') }, format: 'jwk' });
export function signFile(privatePem, name, version, bytes) {
  return sign(null, manifest(name, version, sha256(bytes)), createPrivateKey(privatePem));
}
export function verifyFile(name, version, bytes, sig, keys) {
  if (!sig || sig.length !== 64) return false;
  const msg = manifest(name, version, sha256(bytes));
  return keys.some(k => { try { return /^[0-9a-f]{64}$/i.test(k) && verify(null, msg, publicFromHex(k), sig); } catch { return false; } });
}
export function keygen() {
  const { privateKey } = generateKeyPairSync('ed25519');
  return { pem: privateKey.export({ type: 'pkcs8', format: 'pem' }), pub: publicHex(privateKey) };
}
const inside = (p, root) => { const a = resolve(p).toLowerCase(), b = realpathSync(root).toLowerCase(); return a === b || a.startsWith(b + sep); };

function arg(argv, name) { const i = argv.indexOf(name); if (i < 0) return null; const v = argv[i + 1]; argv.splice(i, 2); return v; }
function loadKey(file) {
  const pem = file ? readFileSync(file, 'utf8') : process.env.STELLARCONVERT_RELEASE_KEY;
  if (!pem || !pem.includes('PRIVATE KEY')) throw new Error('No release key: set STELLARCONVERT_RELEASE_KEY (the PEM text) or pass --key FILE.');
  return pem;
}

export function main(argv) {
  argv = [...argv];
  const cmd = argv.shift();
  if (cmd === 'keygen') {
    const out = resolve(arg(argv, '--out') || join(homedir(), '.stellarvisor-release', 'release-key.pem') /* the Stellar family's key: StellarVisor's, made once */);
    if (inside(out, ROOT)) throw new Error('The key must never be inside the repository.');
    if (existsSync(out)) throw new Error(`A key already exists at ${out}. Not overwriting it.`);
    const { pem, pub } = keygen();
    mkdirSync(dirname(out), { recursive: true });
    writeFileSync(out, pem, { flag: 'wx', mode: 0o600 });
    console.log(`Release key created: ${out}`);
    console.log('1. In GitHub: Settings > Secrets and variables > Actions > New repository secret, name STELLARCONVERT_RELEASE_KEY, value: the whole text of that file.');
    console.log('2. Keep a copy offline (a USB drive in a drawer, a password manager) and delete it from this PC if you like. Never commit it.');
    console.log('3. Put this public key in TRUSTED_KEYS in src-tauri/src/update.rs:');
    console.log(pub);
    return 0;
  }
  if (cmd === 'pubkey') { console.log(publicHex(loadKey(arg(argv, '--key')))); return 0; }
  if (cmd === 'sign') {
    const version = arg(argv, '--version'), pem = loadKey(arg(argv, '--key'));
    if (!version || !argv.length) throw new Error('Usage: sign FILE... --version X');
    const pub = publicHex(pem), keys = trustedKeys();
    if (!keys.includes(pub)) console.warn(`WARNING: this key (${pub}) is not in TRUSTED_KEYS of update.rs: the app refuses these signatures.`);
    for (const f of argv) {
      const bytes = readFileSync(f), name = basename(f), sig = signFile(pem, name, version, bytes);
      if (!verifyFile(name, version, bytes, sig, [pub])) throw new Error('Internal check failed: the signature does not verify.');
      writeFileSync(`${f}.sig`, sig);
      console.log(`signed ${name} -> ${name}.sig`);
    }
    return 0;
  }
  if (cmd === 'verify') {
    const version = arg(argv, '--version'), pk = arg(argv, '--pubkey'), [file, sigFile] = argv;
    if (!version || !file || !sigFile) throw new Error('Usage: verify FILE SIG --version X [--pubkey HEX]');
    const keys = pk ? [pk] : trustedKeys();
    if (!keys.length) throw new Error('No public key to check against: TRUSTED_KEYS is empty. Use --pubkey HEX.');
    const name = basename(file);
    if (verifyFile(name, version, readFileSync(file), readFileSync(sigFile), keys)) { console.log(`OK: ${name} is version ${version}, signed by StellarConvert's author.`); return 0; }
    console.log(`NOT VALID: ${name} does not match its signature for version ${version} (or the signer is unknown). Do not run it.`);
    return 1;
  }
  console.log('Usage: node tools/release-sign.mjs keygen | pubkey | sign FILE... --version X | verify FILE SIG --version X');
  return 2;
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  try { process.exitCode = main(process.argv.slice(2)); } catch (e) { console.error(e.message); process.exitCode = 1; }
}
