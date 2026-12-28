// Builds self-contained pages: no server, no network, no separate files.
//   dist/app.html    the pages inside the desktop app (app/src/shell.rs carries them)
//   dist/index.html  the review page: the same screens on a pretend desktop
import { execFileSync } from 'node:child_process';
import { copyFileSync, existsSync, mkdirSync, readdirSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { build } from 'esbuild';

// the bundler does not look at types, so nothing is built while one is wrong
const bin = name => process.platform === 'win32' ? `node_modules/.bin/${name}.cmd` : `node_modules/.bin/${name}`;
execFileSync(bin('tsc'), ['--noEmit'], { stdio: 'inherit' });
execFileSync(bin('tailwindcss'), ['-i', 'src/tailwind.css', '-o', 'src/tw.css', '--minify'], { stdio: 'pipe' });
mkdirSync('dist', { recursive: true });
// nothing from outside may be loaded, and nothing can be sent anywhere
const POLICY = "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; font-src data:; img-src data: blob:; base-uri 'none'; form-action 'none'";
for (const [entry, name, title] of [['src/app.tsx', 'app', 'BackgroundBuddy'], ['src/main.tsx', 'index', 'BackgroundBuddy: try it']]) {
  const out = await build({
    entryPoints: [entry], bundle: true, minify: true, write: false, outdir: 'out', format: 'iife', target: 'es2022', jsx: 'automatic',
    loader: { '.woff2': 'dataurl' }, define: { 'process.env.NODE_ENV': '"production"' }, legalComments: 'none'
  });
  const file = end => out.outputFiles.find(f => f.path.endsWith(end)).text;
  const js = file('.js').replaceAll('</script', '<\\/script');
  writeFileSync(`dist/${name}.html`, `<!doctype html>
<html lang="en" data-theme="dark"><head><meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="${POLICY}"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>${title}</title><style>${file('.css')}</style></head><body><div id="root"></div><script>${js}</script></body></html>`);
  console.log(`dist/${name}.html`, Math.round(Buffer.byteLength(js) / 1024), 'KB of script');
}

// The hidden page that watches for sounds and gestures, with what it needs next to it. It is not
// inside the program, because it is large and most people never switch it on.
//   dist/senses/     a folder that has to lie next to the program
const out = 'dist/senses', pipe = 'node_modules/@mediapipe', models = 'models';
const SENSE_POLICY = "default-src 'none'; script-src 'self' 'unsafe-inline' 'wasm-unsafe-eval'; connect-src 'self'; media-src blob: mediastream:; base-uri 'none'; form-action 'none'";
const missing = ['yamnet.tflite', 'hand.task', 'face.task'].filter(m => !existsSync(`${models}/${m}`));
if (missing.length) throw new Error(`${missing.join(', ')} missing: run scripts/get-models.sh first`);
rmSync(out, { recursive: true, force: true });
mkdirSync(out, { recursive: true });
const sense = await build({ entryPoints: ['src/sense.ts'], bundle: true, minify: true, write: false, format: 'iife', target: 'es2022', legalComments: 'none', loader: { '.bin': 'binary' } });
writeFileSync(`${out}/index.html`, `<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="${SENSE_POLICY}"><title>BackgroundBuddy sense</title></head><body><script>${sense.outputFiles[0].text.replaceAll('</script', '<\\/script')}</script></body></html>`);
for (const [kind, name] of [['audio', 'audio_wasm_internal'], ['vision', 'vision_wasm_internal']]) for (const end of ['js', 'wasm']) copyFileSync(`${pipe}/tasks-${kind}/wasm/${name}.${end}`, `${out}/${name}.${end}`);
for (const m of ['yamnet.tflite', 'hand.task', 'face.task']) copyFileSync(`${models}/${m}`, `${out}/${m}`);
console.log(out, Math.round(readdirSync(out).reduce((n, f) => n + statSync(`${out}/${f}`).size, 0) / 1e6), 'MB');
