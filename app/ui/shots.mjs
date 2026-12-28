// Pictures of every state, for looking at. node shots.mjs <outdir> [look,...] [dark,light] [name,...] [W] [H]
import { createRequire } from 'node:module';
import { mkdirSync } from 'node:fs';
const require = createRequire(process.env.PLAYWRIGHT || (process.cwd() + '/'));
const { chromium } = require(process.env.PW_NAME || 'playwright-core');
const [out, looks = 'halo,press,console', themes = 'dark', names = '', W = '1440', H = '900'] = process.argv.slice(2);
mkdirSync(out, { recursive: true });
const STATES = {
  home: async p => p.evaluate(() => bb.set({ open: true, page: 'home' })),
  activity: async p => { await p.evaluate(() => bb.set({ open: true, page: 'activity' })); await p.waitForTimeout(300); await p.locator('.row-main').first().click(); },
  sessions: async p => p.evaluate(() => bb.set({ open: true, page: 'sessions' })),
  settings: async p => p.evaluate(() => bb.set({ open: true, page: 'settings' })),
  listening: async p => { await p.evaluate(() => bb.press('dictate')); await p.waitForFunction(() => bb.get().phase === 'listening'); await p.waitForTimeout(500); },
  reading: async p => { await p.evaluate(() => { bb.play('rewrite'); }); await p.waitForFunction(() => bb.get().phase === 'working'); await p.waitForTimeout(500); },
  done: async p => { await p.evaluate(() => bb.play('correct')); await p.waitForFunction(() => bb.get().phase === 'done'); await p.waitForTimeout(600); },
  card: async p => { await p.evaluate(() => bb.play('message')); await p.waitForFunction(() => bb.get().phase === 'card'); await p.waitForTimeout(1100); },
  session: async p => { await p.evaluate(() => bb.play('session')); await p.waitForFunction(() => bb.get().phase === 'card'); await p.waitForTimeout(1100); },
  marking: async p => { await p.evaluate(() => bb.press('ask')); await p.waitForTimeout(2600); },
  answer: async p => { await p.evaluate(() => bb.play('ask')); await p.waitForFunction(() => bb.get().phase === 'answer'); await p.waitForTimeout(1800); },
  trouble: async p => { await p.evaluate(() => bb.play('switched')); await p.waitForFunction(() => bb.get().phase === 'trouble'); await p.waitForTimeout(900); }
};
const browser = await chromium.launch({ executablePath: process.env.CHROME || undefined, args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--hide-scrollbars'] });
let bad = 0;
for (const look of looks.split(',')) for (const theme of themes.split(',')) {
  const page = await browser.newPage({ viewport: { width: +W, height: +H } });
  page.on('pageerror', e => { bad++; console.log('ERROR', look, theme, String(e).slice(0, 200)); });
  page.on('console', m => { if (m.type() === 'error') { bad++; console.log('CONSOLE', look, theme, m.text().slice(0, 200)); } });
  for (const name of names ? names.split(',') : Object.keys(STATES)) {
    await page.goto(`file://${process.cwd()}/dist/index.html?look=${look}&theme=${theme}`);
    await page.waitForTimeout(500);
    try { await STATES[name](page); } catch (e) { bad++; console.log('FAILED', look, theme, name, String(e).slice(0, 160)); }
    await page.waitForTimeout(500);
    await page.screenshot({ path: `${out}/${look}-${theme}-${name}.png` });
  }
  await page.close();
}
await browser.close();
console.log(bad ? `${bad} problems` : 'no errors');
