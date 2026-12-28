// Does it work, not just look right? node check.mjs
// Every rule here is measured in a real browser. Exit code 1 if one is broken.
// Part 1: the design on the review page. Part 2: the pages as the app opens them.
import { createRequire } from 'node:module';
const require = createRequire(process.env.BB_PLAYWRIGHT ?? (process.cwd() + '/'));
const { chromium } = require('playwright-core');
const CHROME = process.env.CHROME || undefined;
const page_ = (name, q) => `file://${process.cwd()}/dist/${name}.html?${q}`;
const soft = ['--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--hide-scrollbars'];
const browser = await chromium.launch({ executablePath: CHROME, args: soft });
let bad = 0, good = 0;
const say = (ok, what, more = '') => { ok ? good++ : (bad++, console.log('FAIL', what, more)); };
const phase = (p, want, ms = 15000) => p.waitForFunction(w => w.includes(bb.get().phase), [].concat(want), { timeout: ms });

/** Text that is cut off, runs out of its box, is too faint, or a control that is too small or covered. */
const faults = () => {
  const out = [];
  const seen = e => { const r = e.getBoundingClientRect(); return r.width > 1 && r.height > 1 && getComputedStyle(e).visibility !== 'hidden'; };
  const areas = [...document.querySelectorAll('.app, .h-island')].filter(seen);
  const rgb = c => { const x = document.createElement('canvas').getContext('2d', { willReadFrequently: true }); x.fillStyle = c; x.fillRect(0, 0, 1, 1); const d = x.getImageData(0, 0, 1, 1).data; return [d[0], d[1], d[2], d[3] / 255]; };
  const lum = c => { const [r, g, b] = c.map(v => { v /= 255; return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; }); return 0.2126 * r + 0.7152 * g + 0.0722 * b; };
  const over = (a, b) => [0, 1, 2].map(i => a[i] * a[3] + b[i] * (1 - a[3]));
  const ground = e => { const mark = e.closest('button')?.querySelector('.nav-mark, .choice-mark'); if (mark && !e.closest('.count')) { const c = rgb(getComputedStyle(mark).backgroundColor); if (c[3] > 0.99) return c.slice(0, 3); } const stack = []; for (let n = e; n; n = n.parentElement) { const s = getComputedStyle(n); const c = rgb(s.backgroundColor); if (c[3] > 0) stack.push(c); if (c[3] >= 0.99) break; if (s.backgroundImage !== 'none' && c[3] === 0) { const m = s.backgroundImage.match(/(rgba?\([^)]+\)|color\([^)]+\)|#[0-9a-f]+)/gi); if (m) stack.push([...rgb(m[0]).slice(0, 3), 1]); if (m) break; } } let c = [20, 22, 28]; for (const s of stack.reverse()) c = over(s, c); return c; };
  for (const area of areas) for (const e of area.querySelectorAll('*')) {
    if (!seen(e) || e.closest('[aria-hidden=true], canvas, svg')) continue;
    const s = getComputedStyle(e), r = e.getBoundingClientRect(), name = `${e.tagName.toLowerCase()}.${String(e.className).slice(0, 24)} "${e.textContent.trim().slice(0, 30)}"`;
    const own = [...e.childNodes].some(n => n.nodeType === 3 && n.textContent.trim());
    const box = e.closest('.scroll, .card-inside, .told')?.getBoundingClientRect();
    const away = box && (r.top + r.height / 2 > box.bottom || r.top + r.height / 2 < box.top);
    if (own) {
      if (parseFloat(s.fontSize) < 10.5) out.push(`tiny text ${s.fontSize}: ${name}`);
      if (e.scrollWidth > e.clientWidth + 2 && s.overflow !== 'visible' && s.textOverflow !== 'ellipsis' && s.display !== 'inline') out.push(`cut off: ${name}`);
      if (s.color !== 'rgba(0, 0, 0, 0)' && +s.opacity > 0.9 && !e.closest(':disabled')) {
        const g = ground(e), c = over(rgb(s.color), g), [hi, lo] = [lum(c), lum(g)].sort((a, b) => b - a), k = (hi + 0.05) / (lo + 0.05);
        if (k < 4.5) out.push(`contrast ${k.toFixed(1)}: ${name}`);
      }
    }
    if (e.matches('button, input, [role=slider], [role=radio]') && !e.disabled && !away) {
      if (r.height < 26 || r.width < 24) out.push(`small control ${Math.round(r.width)}x${Math.round(r.height)}: ${name}`);
      const x = r.left + r.width / 2, y = r.top + r.height / 2, hit = document.elementFromPoint(x, y);
      if (hit && !e.contains(hit) && !hit.contains(e)) out.push(`covered by ${hit.className}: ${name}`);
    }
  }
  for (const m of document.querySelectorAll('.shell main, .shell aside, .page, .h-card, .h-answer, .home-foot, .recent, .numbers')) if (seen(m) && m.scrollHeight > m.clientHeight + 2) out.push(`${m.className || m.tagName} overflows by ${m.scrollHeight - m.clientHeight}px`);
  const d = (document.querySelector('.desktop') ?? document.documentElement).getBoundingClientRect();
  for (const a of areas) { const r = a.getBoundingClientRect(); if (r.left < d.left - 1 || r.right > d.right + 1 || r.bottom > d.bottom + 1) out.push(`${a.className} leaves the screen`); }
  return [...new Set(out)];
};
const clean = async (p, where) => {
  const f = await p.evaluate(faults);
  say(!f.length, where, '\n   ' + f.slice(0, 8).join('\n   '));
};

// ------------------------------------------------------------------ 1. the design
for (const [w, h] of [[1440, 900], [1280, 800]]) for (const theme of ['dark', 'light']) {
  const p = await browser.newPage({ viewport: { width: w, height: h } });
  p.on('pageerror', e => say(false, `${theme} error`, String(e).slice(0, 160)));
  const where = `${theme} ${w}`;
  await p.goto(page_('index', `theme=${theme}`));
  for (const page of ['home', 'activity', 'shortcuts', 'sessions', 'settings']) {
    await p.evaluate(x => { bb.setDesk({ open: true }); bb.set({ page: x }); }, page);
    await p.waitForTimeout(700);
    await clean(p, `${where} ${page}`);
  }
  for (const [scene, want] of [['message', 'card'], ['session', 'card'], ['ask', 'answer'], ['muted', 'trouble'], ['switched', 'trouble']]) {
    await p.evaluate(x => bb.play(x), scene);
    await phase(p, want);
    await p.waitForTimeout(1500);
    await clean(p, `${where} ${scene}`);
  }
  await p.close();
}
{
  const p = await browser.newPage({ viewport: { width: 1440, height: 900 } });
  await p.goto(page_('index', ''));
  const card = async () => { await p.evaluate(() => bb.play('message')); await phase(p, 'card'); };
  const state = () => p.evaluate(() => ({ phase: bb.get().phase, last: bb.get().items[0].state, text: bb.get().text, n: bb.get().items.length }));
  const hold = p.locator('.h-island .h-hold');

  await card();
  const n = (await state()).n;
  await p.waitForTimeout(3000);
  say((await state()).phase === 'card' && (await state()).n === n, 'waiting does not approve');
  await hold.click();
  await p.waitForTimeout(700);
  say((await state()).phase === 'card', 'a plain click on the yes does not approve');
  await p.locator('.h-island').getByRole('button', { name: 'Cancel', exact: true }).click();
  await p.waitForTimeout(150);
  say((await state()).last === 'declined' && /^Nothing/.test((await state()).text), 'Cancel sends nothing and says so');
  await card();
  await p.waitForTimeout(1300);
  const b = await hold.boundingBox();
  await p.mouse.move(b.x + b.width / 2, b.y + 20); await p.mouse.down(); await p.waitForTimeout(900); await p.mouse.up();
  await phase(p, ['done', 'idle'], 8000).catch(() => {});
  say((await state()).last === 'approved', 'holding approves', JSON.stringify(await state()));
  await p.waitForTimeout(2300); await card(); await p.waitForTimeout(1300);
  const before = (await state()).n;
  await hold.focus(); await p.keyboard.down('Enter'); await p.waitForTimeout(900); await p.keyboard.up('Enter');
  await phase(p, ['done', 'idle'], 8000).catch(() => {});
  say((await state()).n === before + 1 && (await state()).last === 'approved', 'the keyboard can approve', JSON.stringify(await state()));
  await p.waitForTimeout(2300); await card(); await p.waitForTimeout(700); await p.keyboard.press('Escape'); await p.waitForTimeout(150);
  say((await state()).last === 'declined', 'Escape is a no');
  await p.waitForTimeout(2200); const m = (await state()).n;
  await p.locator('.desktop').click({ position: { x: 5, y: 400 } }); await p.keyboard.press('d'); await p.waitForTimeout(900);
  say((await state()).phase === 'idle' && (await state()).n === m, 'a slipped key does nothing');
  await p.keyboard.down('d'); await phase(p, 'listening'); await p.waitForTimeout(700); await p.keyboard.up('d'); await phase(p, 'done', 5000);
  say((await state()).n === m + 1, 'holding the key writes text');
  await p.close();
}

// ------------------------------------------------------------------ 2. the pages in the app
const LONG = 'Please move the whole order to the second week of January, tell the fitter that the darker wood is fine for the ceiling panel as well, and ask him to confirm the new price in writing before he starts. '.repeat(3);
const ITEM = (id, more) => ({ id, mode: 'dictate', when: Math.floor(Date.now() / 1000) - id * 60, target: 'Notepad', heard: 'Um, hello there.', wrote: 'Hello there.', state: 'placed', ...more });
const BASE = {
  phase: 'idle', turn: 1, mode: 'dictate', target: '', text: '', note: '', running: false, card: null, answer: null, trouble: null, connected: true, theme: 'dark', calm: false, ready: true, listen: 'always', name: 'Hey Buddy', awake: false, voice: { on: true, who: 'el:MyOwnVoice0000000001' }, voices: [{ id: 'el:MyOwnVoice0000000001', name: 'Ripley, calm and a little tired of all this' }, { id: 'el:MyOwnVoice0000000002', name: 'Vex' }, { id: 'bf_emma', name: 'Emma' }, { id: 'bf_alice', name: 'Alice' }, { id: 'bm_george', name: 'George' }], doing: '',
  keys: { talk: 'Ctrl Win', dictate: '', rewrite: '', act: 'F8', ask: '' }, free: false, items: [], tally: { words: 0, written: 0, placed: 0, asked: 0, yes: 0 },
  tidy: 'fast', words: [], mic: false, problem: '', notice: '', withWindows: false, sessions: [],
  shortcuts: { paused: false, sounds: false, camera: false, messages: false, learned: { snap: true, clap: false }, list: [] }
};
const CARD = { id: 'p1', kind: 'message', verb: 'Send email', question: 'Send email?', app: 'Hermes asks', body: LONG, fields: [['To', 'jordan.reed@a-rather-long-company-name.example.com'], ['Subject', 'New date for the kitchen'], ['Reply all', 'true'], ['Attachments', '["measurements-kitchen-final-version-3.pdf", "photos.zip"]']], yes: 'Approved', no: 'Nothing was changed' };
const USED = { items: [1, 2, 3, 4, 5].map(i => ITEM(i, i === 2 ? { wrote: LONG, state: 'sent', target: 'Google Chrome' } : {})), tally: { words: 1284, written: 41, placed: 39, asked: 12, yes: 10 } };

const inApp = async (surface, w, h, state, b = browser) => {
  const p = await b.newPage({ viewport: { width: w, height: h } });
  p.on('pageerror', e => say(false, `app ${surface} error`, String(e).slice(0, 160)));
  p.on('console', m => { if (m.type() === 'error') say(false, `app ${surface} console`, m.text().slice(0, 160)); });
  await p.addInitScript(() => { window.said = []; window.ipc = { postMessage: t => window.said.push(JSON.parse(t)) }; });
  await p.goto(page_('app', `surface=${surface}&theme=${state.theme ?? 'dark'}`));
  await p.evaluate(s => bb.show(s), { ...BASE, ...state });
  await p.waitForTimeout(500);
  return p;
};
const said = (p, what) => p.evaluate(w => window.said.filter(s => s.do === w), what);
const show = async (p, s, wait = 900) => { await p.evaluate(x => bb.show(x), s); await p.waitForTimeout(wait); };

// 1920x1080 at 150% leaves 1280x720: the window is made smaller there, and nothing may be lost
for (const [w, h] of [[1000, 700], [1000, 648]]) for (const theme of ['dark', 'light']) {
  const p = await inApp('main', w, h, { theme });
  const where = `app ${theme} ${w}x${h}`;
  await clean(p, `${where} first start`);
  await show(p, { ...USED, notice: 'A talk key cannot be used: Ctrl+Foo: unknown key' });
  await clean(p, `${where} home in use`);
  await show(p, { notice: '', running: true, phase: 'working', mode: 'act', turn: 2 });
  await clean(p, `${where} Hermes at work`);
  await show(p, { phase: 'card', card: CARD, turn: 3 });
  await clean(p, `${where} card on the home page`);
  await show(p, { phase: 'idle', card: null, running: false, turn: 4, connected: false });
  await clean(p, `${where} offline`);
  for (const page of ['activity', 'sessions', 'settings']) {
    for (const [kind, more] of [['empty', { items: [], sessions: [], words: [], problem: '' }], ['full', { ...USED, problem: 'F10 is already used for something else.', words: Array.from({ length: 9 }, (_, i) => ({ heard: `ken say ${i}`, write: `Kensei ${i}` })), sessions: [{ name: 'fix login', folder: 'C:\\code\\shop\\.backgroundbuddy\\fix-login', status: 'busy', line: '', since: '' }, { name: 'invoice export', folder: 'C:\\code\\billing', status: 'idle', line: '', since: '' }] }]]) {
      await p.evaluate(x => bb.open(x), page);
      await show(p, more, 700);
      await clean(p, `${where} ${page} ${kind}`);
    }
  }
  await p.close();
}
// the glass, on a normal and on a small screen
for (const [w, h] of [[1100, 680], [1024, 600]]) for (const theme of ['dark', 'light']) {
  const p = await inApp('glass', w, h, { theme });
  const where = `glass ${theme} ${w}x${h}`;
  say(await p.evaluate(() => getComputedStyle(document.body).backgroundColor === 'rgba(0, 0, 0, 0)' && getComputedStyle(document.documentElement).backgroundColor === 'rgba(0, 0, 0, 0)'), `${where}: the window behind the glass is see-through`);
  const S = [
    ['listening', { phase: 'listening', target: 'a very long name of…' }],
    ['listening for anything', { phase: 'listening', mode: 'talk' }],
    ['a saved shortcut', { phase: 'done', mode: 'act', text: 'Saved', note: 'When you click your fingers: minimise all windows, open Discord and scroll down' }],
    ['a list of them', { phase: 'answer', mode: 'act', answer: { question: 'Your shortcuts', text: 'When you clap: mute the sound (switched off)\nWhen you nod: scroll down' } }],
    ['listening without a key', { phase: 'listening', mode: 'talk', free: true }],
    ['awake and quiet', { phase: 'idle', awake: true }],
    ['waiting for him', { phase: 'working', mode: 'act', doing: 'Paused, the mouse is yours', awake: false }],
    ['working it out', { phase: 'reading', mode: 'talk', free: false }],
    ['taking over', { phase: 'working', mode: 'act', doing: 'Typing “the best lo-fi beats to relax and study to, for a w…”' }],
    ['card', { phase: 'card', mode: 'act', card: CARD }],
    ['small card', { phase: 'card', mode: 'act', card: { ...CARD, id: 'p2', body: null, fields: [], verb: 'Clean cache' } }],
    ['answer', { phase: 'answer', mode: 'ask', answer: { question: LONG.slice(0, 120), text: LONG.repeat(3) } }],
    ['trouble', { phase: 'trouble', trouble: { title: 'Not typed: you changed window', text: 'Your words are copied. Paste them with Ctrl+V, or put them where you are now.', action: { run: 'here', label: 'Put it here' } } }],
    ['done', { phase: 'done', text: 'Sent to Google Chrome', note: 'It does not tell me whether it arrived' }]
  ];
  let turn = 10;
  for (const [name, s] of S) { await show(p, { ...s, turn: turn++ }, 1500); await clean(p, `${where} ${name}`); }
  await p.close();
}
{ // what is pressed has to reach the app, and nothing else
  const p = await inApp('glass', 1100, 680, { phase: 'card', mode: 'act', card: CARD, turn: 2 });
  await p.waitForTimeout(700);
  const size = (await said(p, 'island')).at(-1), box = await p.locator('.h-island').boundingBox();
  say(Math.abs(size.width - box.width) < 4 && Math.abs(size.height - box.height) < 4 && Math.abs(size.top - box.y) < 2, 'the app knows where the glass is', JSON.stringify([size, box]));
  say(await p.evaluate(() => { const e = document.querySelector('.card-inside'); return e.scrollHeight > e.clientHeight && getComputedStyle(e).overflowY === 'auto'; }), 'a long card scrolls');
  const hold = p.locator('.h-hold'), b = await hold.boundingBox();
  await hold.click(); await p.waitForTimeout(500);
  say(!(await said(p, 'card')).length, 'app: a plain click sends no yes');
  await p.mouse.move(b.x + 90, b.y + 20); await p.mouse.down(); await p.waitForTimeout(900); await p.mouse.up();
  say(JSON.stringify(await said(p, 'card')) === '[{"do":"card","yes":true,"id":"p1"}]', 'app: holding sends one yes, for this card', JSON.stringify(await said(p, 'card')));
  // the next card starts anew, even if the mouse button is still where it was
  await show(p, { card: { ...CARD, id: 'p9' }, turn: 3 }, 60);
  await p.waitForTimeout(900);
  say((await said(p, 'card')).length === 1, 'app: the next card is not approved by the last yes');
  await p.getByRole('button', { name: 'Cancel', exact: true }).last().click();
  say(JSON.stringify((await said(p, 'card')).at(-1)) === '{"do":"card","yes":false,"id":"p9"}', 'app: Cancel says no to the card that is shown');
  await show(p, { phase: 'trouble', turn: 4, card: null, trouble: { title: 'No sound came in', text: 'x', action: { run: 'settings', label: 'Check microphone' } } });
  await p.getByRole('button', { name: 'Check microphone' }).click();
  say((await said(p, 'fix'))[0]?.run === 'settings', 'app: the way out of a trouble is sent');
  // the voice: the level comes from the app and dies down when it stops
  await show(p, { phase: 'listening', trouble: null, turn: 5 }, 300);
  const lv = () => p.evaluate(() => +getComputedStyle(document.querySelector('.h-bloom')).getPropertyValue('--lv'));
  const quiet = await lv();
  // drawing in software is slow, so the brightest moment within two seconds counts
  const loud = await p.evaluate(async () => { let most = 0; for (let i = 0; i < 60; i++) { bb.level(0.9); await new Promise(r => setTimeout(r, 33)); most = Math.max(most, +getComputedStyle(document.querySelector('.h-bloom')).getPropertyValue('--lv')); } return most; });
  await p.waitForTimeout(2500); const after = await lv();
  say(quiet < 0.05 && loud > 0.5 && after < 0.1, 'app: the light follows the real voice', JSON.stringify([quiet, loud, after]));
  await p.close();
}
{ // the main window
  const p = await inApp('main', 1000, 700, { ...USED, page: 'home' });
  say((await said(p, 'ready')).length === 1, 'app: the page says that it is there');
  await p.getByRole('button', { name: 'Settings', exact: true }).click(); await p.waitForTimeout(400);
  await p.getByRole('radio', { name: 'Light' }).click();
  say(JSON.stringify((await said(p, 'change')).at(-1)) === '{"do":"change","change":{"theme":"light"}}', 'app: brightness is sent');
  await p.getByRole('button', { name: 'Change the key for Ask or act' }).click();
  await p.keyboard.press('Control+Alt+g');
  say(JSON.stringify((await said(p, 'change')).at(-1)) === '{"do":"change","change":{"key":{"mode":"act","keys":"Ctrl Alt G"}}}', 'app: a new key is sent', JSON.stringify((await said(p, 'change')).at(-1)));
  say(JSON.stringify((await said(p, 'taking')).map(t => t.on)) === '[true,false]', 'app: the old keys rest while a new one is chosen');
  await p.getByRole('button', { name: 'Change the key for everything' }).click();
  await p.keyboard.down('Control'); await p.keyboard.down('Alt'); await p.keyboard.up('Alt'); await p.keyboard.up('Control');
  say(JSON.stringify((await said(p, 'change')).at(-1)) === '{"do":"change","change":{"key":{"mode":"talk","keys":"Ctrl Alt"}}}', 'app: two keys without a letter can be the key to talk', JSON.stringify((await said(p, 'change')).at(-1)));
  await p.getByRole('button', { name: 'No key for Ask or act' }).click();
  say(JSON.stringify((await said(p, 'change')).at(-1)) === '{"do":"change","change":{"key":{"mode":"act","keys":""}}}', 'app: a separate key can be taken away');
  await p.getByLabel('It hears').fill('sev ryan'); await p.getByLabel('It writes').fill('Severian'); await p.getByRole('button', { name: 'Add', exact: true }).click();
  say((await said(p, 'change')).at(-1).change.words[0].write === 'Severian', 'app: a word is sent');
  await p.getByRole('button', { name: 'Test it', exact: true }).click();
  await show(p, { mic: true }, 100);
  await p.getByRole('button', { name: 'Home', exact: true }).click();
  say(JSON.stringify((await said(p, 'mic')).map(m => m.on)) === '[true,false]', 'app: the microphone test ends when the page is left');
  await p.waitForTimeout(400);
  await p.getByRole('button', { name: 'Copy the text' }).nth(1).click();
  say((await said(p, 'copy'))[0]?.id === 2, 'app: the right text is copied');
  await p.locator('.hero').click({ position: { x: 400, y: 10 } });
  say((await said(p, 'drag')).length === 1, 'app: the window can be moved');
  await p.getByRole('button', { name: 'Close the window' }).click();
  say((await said(p, 'hide')).length === 1, 'app: the window can be closed');
  await show(p, { phase: 'card', card: CARD, running: true, turn: 7, mode: 'act' }, 700);
  await p.locator('.needs-card .h-hold').focus(); await p.keyboard.down('Enter'); await p.waitForTimeout(900); await p.keyboard.up('Enter');
  say((await said(p, 'card'))[0]?.yes === true, 'app: a card can be approved with the keyboard');
  await p.close();
}
{ // an entry of every kind can be shown: one without a picture of its own once emptied the page
  const p = await inApp('main', 1000, 700, { items: ['talk', 'dictate', 'rewrite', 'act', 'ask'].map((mode, i) => ITEM(i + 1, { mode })) });
  await p.evaluate(() => bb.open('activity')); await p.waitForTimeout(600);
  say(await p.locator('.row').count() === 5, 'app: an entry of every kind is shown', String(await p.locator('.row').count()));
  await p.close();
}
const CUTS = [
  { id: 'snap', when: 'You click your fingers', does: 'Minimise all windows, open Discord and scroll down', sense: 'sounds' },
  { id: { message_from: 'Anna' }, when: 'Anna writes', does: 'Tell you', sense: 'messages' },
  { id: { said: 'work mode' }, when: 'You say “work mode”', does: 'Open Slack, open Outlook, open Visual Studio Code, open a rather long name that somebody gave to an app and minimise the window in front', sense: null }
];
for (const theme of ['dark', 'light']) { // shortcuts: nothing is on by itself, and each button does its own thing
  const p = await inApp('main', 1000, 700, { theme, shortcuts: { ...BASE.shortcuts, list: CUTS } });
  await p.evaluate(() => bb.open('shortcuts')); await p.waitForTimeout(600);
  await clean(p, `app: shortcuts, ${theme}`);
  say(await p.locator('.switch[aria-checked=true]').count() === 0, 'app: nothing is watched for by itself');
  await p.getByRole('switch', { name: 'Finger clicks and claps' }).click();
  await p.getByRole('button', { name: 'Try it: Anna writes' }).click();
  await p.getByRole('button', { name: 'Remove: You say' }).click();
  await p.getByRole('button', { name: 'Learn my clap' }).click();
  await p.getByRole('button', { name: 'Pause them all' }).click();
  const did = JSON.stringify((await p.evaluate(() => said)).filter(x => ['sense', 'try', 'forget', 'teach', 'pause'].includes(x.do)));
  say(did === JSON.stringify([{ do: 'sense', sense: 'sounds', on: true }, { do: 'try', id: { message_from: 'Anna' } }, { do: 'forget', id: { said: 'work mode' } }, { do: 'teach', kind: 'clap' }, { do: 'pause', on: true }]), 'app: the buttons of the shortcuts', did);
  await p.close();
}
{ // marking a part of the screen
  const p = await inApp('mark', 1600, 900, { phase: 'marking', mode: 'ask', turn: 2 });
  await p.mouse.move(400, 225); await p.mouse.down(); await p.mouse.move(700, 400, { steps: 6 }); await p.mouse.move(1200, 675, { steps: 6 }); await p.mouse.up(); await p.waitForTimeout(120);
  const part = (await said(p, 'region')).at(-1)?.part.map(v => +v.toFixed(3));
  say(JSON.stringify(part) === '[0.25,0.25,0.75,0.75]', 'app: the marked part is sent as shares of the screen', JSON.stringify(part));
  await p.close();
}
await browser.close();

// a computer without 3D graphics must still show the voice, and must not break
const plain = await chromium.launch({ executablePath: CHROME, args: ['--disable-gpu', '--disable-3d-apis'] });
{
  const p = await inApp('glass', 1100, 680, { phase: 'listening', turn: 2 }, plain);
  say(await p.locator('.bars').first().isVisible().catch(() => false), 'the voice shows without 3D graphics');
  await show(p, { phase: 'card', card: CARD, turn: 3 });
  say(await p.getByRole('button', { name: 'Cancel', exact: true }).isVisible().catch(() => false), 'the card works without 3D graphics');
  await p.close();
}
await plain.close();
console.log(`${good} checks passed, ${bad} failed`);
process.exit(bad ? 1 : 0);
