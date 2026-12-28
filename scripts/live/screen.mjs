// A screen for live.rs: apps.html in a real browser, with a real mouse and keyboard.
// One JSON order a line on stdin, one answer a line on stdout. Used by the test `a_real_screen`.
import { createRequire } from 'node:module';
import { createInterface } from 'node:readline';
const { chromium } = createRequire(process.env.BB_PLAYWRIGHT ?? (process.cwd() + '/'))('playwright-core');
const CHROME = process.env.CHROME || undefined;
const [W, H] = [1280, 860], blind = !!process.env.BB_BLIND;
const browser = await chromium.launch({ executablePath: CHROME }), page = await browser.newPage({ viewport: { width: W, height: H } });
await page.goto(new URL('./apps.html', import.meta.url).href);
const first = process.env.BB_START; if (first) { await page.evaluate(n => openApp(n), first); await page.waitForTimeout(400); }
const keys = { ctrl: 'Control', alt: 'Alt', shift: 'Shift', win: 'Meta', enter: 'Enter', escape: 'Escape', tab: 'Tab', up: 'ArrowUp', down: 'ArrowDown', left: 'ArrowLeft', right: 'ArrowRight', pageup: 'PageUp', pagedown: 'PageDown', home: 'Home', end: 'End', delete: 'Delete', backspace: 'Backspace' };
const does = {
  look: () => page.evaluate(b => look(b), blind).then(v => ({ ...v, place: [0, 0, W, H] })),
  picture: async () => ({ png: (await page.screenshot()).toString('base64'), width: W, height: H }),
  at: o => page.evaluate(([x, y]) => { const e = document.elementFromPoint(x, y)?.closest('button,a,input,textarea,[role=option],[role=treeitem]'); const r = e?.getBoundingClientRect(); return e ? look(false).things.find(t => t.place[0] === Math.round(r.left) && t.place[1] === Math.round(r.top)) || null : null; }, [o.x, o.y]),
  click: async o => { await page.mouse.move(o.x, o.y, { steps: 4 }); await page.mouse.click(o.x, o.y, { button: o.how === 'Right' ? 'right' : 'left', clickCount: o.how === 'Twice' ? 2 : 1 }); return true; },
  write: async o => { if (o.clear) await page.keyboard.press('Control+A'); await page.keyboard.insertText(o.text); return true; },
  keys: async o => { await page.keyboard.press(o.keys.split('+').map(k => keys[k] || k.toUpperCase()).join('+')).catch(() => {}); return true; },
  scroll: async o => { await page.mouse.wheel(0, o.down ? 500 : -500); return true; },
  open: async o => { const ok = await page.evaluate(n => openApp(n), o.name); await page.waitForTimeout(ok ? 330 : 0); return ok; },
  settle: async () => { let a = '', b = 'x'; for (let i = 0; i < 20 && a !== b; i++) { await page.waitForTimeout(60); b = a; a = await page.evaluate(() => document.body.innerHTML + document.title); } return true; },
  truth: () => page.evaluate(() => S)
};
for await (const line of createInterface({ input: process.stdin })) {
  const o = JSON.parse(line); let a; try { a = await does[o.do](o); } catch (e) { a = { error: String(e) }; }
  console.log(JSON.stringify(a ?? null));
}
await browser.close();
