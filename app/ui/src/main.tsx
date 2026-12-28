// The review page: a pretend desktop with the real screens on it. Not part of the app.
import { AnimatePresence, MotionConfig, motion } from 'motion/react';
import { useEffect, useState } from 'react';
import { createRoot } from 'react-dom/client';
import './tw.css';
import './styles.css';
import './review.css';
import { HaloFloat, HaloShell } from './looks/halo';
import { Marking } from './marking';
import { MODES, MODE_LIST, Mode, act, dress, get, set, useApp } from './model';
import { Choice, Icon } from './parts';
import { SCENES, begin, play, press, release, setDesk, useDesk } from './sim';

/** What the page marks by itself when nobody drags. */
const example = (): [number, number, number, number] | null => {
  const chat = document.querySelector('.chat-ask')?.getBoundingClientRect();
  const sheet = document.querySelector('.marking')?.getBoundingClientRect();
  return chat && sheet ? [chat.left - sheet.left - 10, chat.top - sheet.top - 10, chat.width + 20, chat.height + 20] : null;
};

function Desktop() {
  const s = useApp();
  const d = useDesk();
  return (
    <div className="desktop">
      <div className="win notes" data-front={d.front === 'notes' || undefined}>
        <header><b>Reply to Anna</b><span>Notes</span></header>
        <div className="sheet">
          {d.doc.map((l, i) => <p key={i + l.text} data-fresh={l.fresh || undefined} data-selected={l.selected || undefined}><span>{l.text}</span></p>)}
          <i className="caret" />
        </div>
      </div>
      <div className="win chat" data-front={d.front === 'chat' || undefined}>
        <header><b>Kitchen fitter</b><span>Chat</span></header>
        <div className="talk-log">
          <p>Morning! The worktop arrived and it looks spot on.</p>
          <p className="chat-ask">Do you want the ceiling panel in the darker wood as well? It would add two days and £140. I need to order by Friday.</p>
          <div className="chat-box">Write a message</div>
        </div>
      </div>
      <AnimatePresence>
        {d.open ? (
          <motion.div key="app" className="win app" role="dialog" aria-label="BackgroundBuddy" initial={{ opacity: 0, scale: 0.94, y: 30 }} animate={{ opacity: 1, scale: 1, y: 0 }}
            exit={{ opacity: 0, scale: 0.9, y: 60 }} transition={s.calm ? { duration: 0 } : { type: 'spring', stiffness: 380, damping: 34 }}>
            <HaloShell onHide={() => setDesk({ open: false })} />
          </motion.div>
        ) : null}
      </AnimatePresence>
      <AnimatePresence>{s.phase === 'marking' ? <Marking key="marking" example={example} /> : null}</AnimatePresence>
      <HaloFloat />
      <button className="tray" onClick={() => setDesk({ open: !d.open })}><Icon name="mic" size={16} /> {d.open ? 'Hide' : 'Open'} BackgroundBuddy</button>
    </div>
  );
}

function Review() {
  const s = useApp();
  const [shown, setShown] = useState(true);
  return (
    <aside className="review" data-shown={shown || undefined}>
      <button className="review-toggle" aria-expanded={shown} onClick={() => setShown(!shown)}>{shown ? 'Hide this panel' : 'Try it'}</button>
      {shown ? (
        <div className="review-in">
          <h1>BackgroundBuddy</h1>
          <Choice label="Light or dark" value={s.theme} onChange={act.theme} options={[{ id: 'dark', name: 'Dark' }, { id: 'light', name: 'Light' }]} />
          <h2>Try these</h2>
          <div className="scenes">
            {SCENES.map(x => <button key={x.id} data-scene={x.id} onClick={() => play(x.id)}><b>{x.name}</b><span>{x.say}</span></button>)}
          </div>
          <h2>Or hold a key</h2>
          <p className="holds">{MODE_LIST.map((m, i) => <span key={m}><kbd>{'DRAS'[i]}</kbd>{MODES[m].short}</span>)}</p>
          <p className="small">Everything here is pretend. Nothing is recorded, sent or changed.</p>
        </div>
      ) : null}
    </aside>
  );
}

function Page() {
  const s = useApp();
  useEffect(() => {
    const keys: Record<string, Mode> = { d: 'dictate', r: 'rewrite', a: 'act', s: 'ask' };
    const typing = (e: KeyboardEvent) => e.target instanceof HTMLElement && e.target.closest('input, textarea');
    const down = (e: KeyboardEvent) => {
      if (e.key === 'Escape') return get().phase === 'card' ? act.answer(false) : act.dismiss();
      const mode = keys[e.key.toLowerCase()];
      if (mode && !e.repeat && !typing(e) && !e.ctrlKey && !e.metaKey) press(mode);
    };
    const up = (e: KeyboardEvent) => { if (keys[e.key.toLowerCase()] && !typing(e)) release(); };
    addEventListener('keydown', down);
    addEventListener('keyup', up);
    return () => {
      removeEventListener('keydown', down);
      removeEventListener('keyup', up);
    };
  }, []);
  return (
    <MotionConfig reducedMotion={s.calm ? 'always' : 'user'}>
      <Review />
      <Desktop />
    </MotionConfig>
  );
}

begin();
dress();
createRoot(document.getElementById('root')!).render(<Page />);
Object.assign(window, { bb: { get, set, play, press, release, setDesk, answer: (yes: boolean) => act.answer(yes), dismiss: () => act.dismiss() } });
