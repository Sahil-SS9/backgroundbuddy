// The page inside the desktop app. shell.rs opens it three times: as the main window, as the
// floating glass, and as the sheet for marking a part of the screen.
import { AnimatePresence, MotionConfig } from 'motion/react';
import { useEffect, useRef } from 'react';
import { createRoot } from 'react-dom/client';
import './tw.css';
import './styles.css';
import { HaloFloat, HaloShell } from './looks/halo';
import { Marking } from './marking';
import { Page, State, actBy, dress, get, set, useApp } from './model';
import { listenToApp, setLevel } from './voice';

declare global {
  interface Window {
    ipc?: { postMessage(text: string): void };
  }
}
type Say = { do: string; [more: string]: unknown };
const say = (what: Say) => window.ipc?.postMessage(JSON.stringify(what));
const change = (what: Record<string, unknown>) => say({ do: 'change', change: what });

actBy({
  answer: yes => {
    const { card } = get();
    if (card) say({ do: 'card', yes, id: card.id });
  },
  dismiss: () => say({ do: 'dismiss' }),
  stop: () => say({ do: 'stop' }),
  fix: run => say({ do: 'fix', run }),
  copy: item => say({ do: 'copy', id: item.id }),
  theme: theme => change({ theme }),
  calm: calm => change({ calm }),
  ready: ready => change({ ready }),
  listen: listen => change({ listen }),
  name: name => change({ name }),
  voice: voice => change({ voice }),
  who: who => change({ who }),
  tidy: tidy => change({ tidy }),
  setWords: words => change({ words }),
  key: (mode, keys) => change({ key: { mode, keys } }),
  taking: on => say({ do: 'taking', on }),
  mic: on => say({ do: 'mic', on }),
  page: page => {
    if (get().mic && page !== 'settings') say({ do: 'mic', on: false });
    if (page === 'sessions') say({ do: 'sessions' });
    set({ page });
  },
  session: name => say({ do: 'session', name }),
  forget: ({ id }) => say({ do: 'forget', id }),
  tryOut: ({ id }) => say({ do: 'try', id }),
  sense: (sense, on) => say({ do: 'sense', sense, on }),
  pause: on => say({ do: 'pause', on }),
  teach: kind => say({ do: 'teach', kind }),
  autostart: on => say({ do: 'autostart', on }),
  start: (name, folder, first) => say({ do: 'start', name, folder, first }),
  quit: () => say({ do: 'quit' })
});
listenToApp();

const surface = new URLSearchParams(location.search).get('surface') ?? 'main';

function Main() {
  return (
    <div className="app" onPointerDown={e => {
      // anywhere that is not something to use, the window can be taken and moved
      const on = e.target as HTMLElement;
      if (e.button === 0 && !on.closest('button, input, textarea, label, a, p, .row, .set, .session, .scroll')) say({ do: 'drag' });
    }}>
      <HaloShell onHide={() => say({ do: 'hide' })} onMinimise={() => say({ do: 'minimise' })} />
    </div>
  );
}

function Mark() {
  const on = useApp().phase === 'marking';
  const waiting = useRef(0);
  useEffect(() => () => cancelAnimationFrame(waiting.current), []);
  return (
    <AnimatePresence>
      {on ? (
        <Marking key="sheet" onPart={part => {
          // a mouse can move faster than anybody needs to know
          cancelAnimationFrame(waiting.current);
          waiting.current = requestAnimationFrame(() => say({ do: 'region', part }));
        }} />
      ) : null}
    </AnimatePresence>
  );
}

function App() {
  const s = useApp();
  return (
    <MotionConfig reducedMotion={s.calm ? 'always' : 'user'}>
      {surface === 'glass' ? <HaloFloat onSize={(width, height) => say({ do: 'island', top: 18, width, height })} /> : surface === 'mark' ? <Mark /> : <Main />}
    </MotionConfig>
  );
}

dress();
document.documentElement.dataset.surface = surface;
if (surface === 'glass') {
  // a click must not take the focus from the window he writes in; the app gives it back
  addEventListener('pointerdown', () => say({ do: 'press' }), true);
}
Object.assign(window, {
  bb: {
    show: (state: Partial<State>) => set(state),
    level: setLevel,
    open: (page: Page) => set({ page }),
    get
  }
});
createRoot(document.getElementById('root')!).render(<App />);
// not with requestAnimationFrame: a hidden window draws nothing, so that would only come with
// the first key press, and the glass would be late
setTimeout(() => say({ do: 'ready', offset: new Date().getTimezoneOffset() }));
