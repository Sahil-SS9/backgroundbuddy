// How smooth is it on a real graphics card? Frames per state, and how much work the page does itself.
import { createRequire } from 'node:module';
const { chromium } = createRequire(process.env.BB_PLAYWRIGHT ?? (process.cwd() + '/'))('playwright-core');
const b = await chromium.launch({ executablePath: process.env.CHROME || undefined, args: ['--use-angle=' + (process.argv[2] || 'vulkan'), '--enable-features=Vulkan', '--ignore-gpu-blocklist', '--enable-gpu'] });
for (const look of ['halo', 'press', 'console']) {
  const p = await b.newPage({ viewport: { width: 1440, height: 900 } });
  await p.goto(`file://${process.cwd()}/dist/index.html?look=${look}`);
  if (look === 'halo') console.log(await p.evaluate(() => { const g = document.createElement('canvas').getContext('webgl2'); const e = g?.getExtension('WEBGL_debug_renderer_info'); return e ? g.getParameter(e.UNMASKED_RENDERER_WEBGL) : 'no webgl'; }));
  const cdp = await p.context().newCDPSession(p); await cdp.send('Performance.enable');
  const busy = async () => (await cdp.send('Performance.getMetrics')).metrics.find(m => m.name === 'TaskDuration').value;
  for (const [name, go] of [['home', () => bb.set({ open: true, page: 'home' })], ['listening', () => bb.press('dictate')], ['card', () => { bb.play('message'); }]]) {
    await p.evaluate(go); await p.waitForTimeout(name === 'card' ? 5500 : 1200);
    const t0 = await busy();
    const r = await p.evaluate(() => new Promise(done => { const t = []; let last = performance.now(); const start = last; const f = n => { t.push(n - last); last = n; n - start < 2500 ? requestAnimationFrame(f) : done(t.sort((a, b) => a - b)); }; requestAnimationFrame(f); }));
    console.log(look.padEnd(8), name.padEnd(10), `${(r.length / 2.5).toFixed(0)} frames/s, slowest 1% ${r[Math.floor(r.length * 0.99)].toFixed(0)} ms, page work ${(((await busy()) - t0) / 2.5 * 100).toFixed(0)}% of one core`);
    if (name === 'listening') await p.evaluate(() => bb.dismiss());
  }
  await p.close();
}
await b.close();
