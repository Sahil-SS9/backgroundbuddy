// A pretend Hermes for the review page. It goes through the same states, in the same order and
// with about the same timing, as the real app did on 24 December. Nothing leaves this page.
import { useSyncExternalStore } from 'react';
import { Card, FixKind, Item, Mode, Tally, actBy, get, guarded, set } from './model';

// ------------------------------------------------------------------ the pretend desktop

export interface Desk {
  /** Is the main window open? */
  open: boolean;
  doc: { text: string; fresh: boolean; selected: boolean }[];
  front: 'notes' | 'chat';
}
const freshDoc = () => [
  { text: 'Hi Anna,', fresh: false, selected: false },
  { text: 'thanks for the photos. the kitchen looks great and i think we should go with the darker wood.', fresh: false, selected: false }
];
let desk: Desk = { open: true, doc: freshDoc(), front: 'notes' };
const watchers = new Set<() => void>();
export const setDesk = (change: Partial<Desk>) => {
  desk = { ...desk, ...change };
  watchers.forEach(w => w());
};
const watch = (w: () => void) => {
  watchers.add(w);
  return () => void watchers.delete(w);
};
export const useDesk = () => useSyncExternalStore(watch, () => desk);

const ago = (minutes: number) => Math.floor(Date.now() / 1000) - minutes * 60;
const count = (items: Item[]): Tally => {
  const written = items.filter(i => i.mode === 'dictate' || i.mode === 'rewrite');
  const asked = items.filter(i => i.state === 'approved' || i.state === 'declined');
  return {
    words: written.reduce((n, i) => n + i.wrote.split(/\s+/).length, 0),
    written: written.length,
    placed: written.filter(i => i.state !== 'copied').length,
    asked: asked.length,
    yes: asked.filter(i => i.state === 'approved').length
  };
};
const ITEMS: Item[] = [
  { id: 6, mode: 'dictate', when: ago(1), target: 'Notes', heard: "Let's meet on Tuesday, no, make that Thursday.", wrote: "Let's meet on Thursday.", state: 'placed' },
  { id: 5, mode: 'act', when: ago(9), target: 'Hermes', heard: 'Add a note saying hello from my laptop.', wrote: 'Add note: hello from my laptop', state: 'approved' },
  { id: 4, mode: 'rewrite', when: ago(12), target: 'Mail', heard: 'Make it more polite.', wrote: "I'm sorry, I can't make it tomorrow. My car has broken down.", state: 'placed' },
  { id: 3, mode: 'dictate', when: ago(18), target: 'Chat', heard: 'Um, so the parcel, uh, should be there on Friday.', wrote: 'So the parcel should be there on Friday.', state: 'copied' },
  { id: 2, mode: 'ask', when: ago(60 * 24), target: 'the screen', heard: 'What does this error mean?', wrote: 'The login has expired. Sign in again and reload the page.', state: 'answered' },
  { id: 1, mode: 'act', when: ago(60 * 24 + 5), target: 'Hermes', heard: 'Move the dentist to Friday.', wrote: 'Move "Dentist" to Friday 10:00', state: 'declined' }
];

export function begin() {
  set({
    connected: true, target: 'Notes', items: ITEMS, tally: count(ITEMS),
    words: [{ heard: 'cloud code', write: 'Claude Code' }, { heard: 'ken say', write: 'Kensei' }],
    keys: { talk: 'Ctrl Win', dictate: '', rewrite: '', act: '', ask: '' },
    sessions: [
      { name: 'fix login', folder: 'shop-web', status: 'waiting', line: 'May I run the database migration?', since: '4 min' },
      { name: 'paste password', folder: 'backgroundbuddy', status: 'busy', line: 'Running the tests, 61 of 87', since: '12 min' },
      { name: 'invoice export', folder: 'billing', status: 'idle', line: 'Finished. 3 files changed.', since: '1 h' }
    ]
  });
}

// ------------------------------------------------------------------ the pretend Hermes

let timers: number[] = [];
let pressedAt = 0;
let outcome: Scene = 'dictate';
const later = (ms: number, run: () => void) => timers.push(window.setTimeout(run, ms));
const stop = () => {
  timers.forEach(clearTimeout);
  timers = [];
};

export type Scene =
  'dictate' | 'correct' | 'rewrite' | 'note' | 'message' | 'session' | 'ask' | 'muted' | 'switched' | 'offline';

export const SCENES: { id: Scene; mode: Mode; name: string; say: string }[] = [
  { id: 'dictate', mode: 'dictate', name: 'Dictate', say: '“Um, could you send me the measurements?”' },
  { id: 'correct', mode: 'dictate', name: 'Correct yourself', say: '“Tuesday, no, make that Thursday.”' },
  { id: 'rewrite', mode: 'rewrite', name: 'Rewrite a selection', say: '“Tidy this up.”' },
  { id: 'message', mode: 'act', name: 'Approve a message', say: '“Tell Jordan I am running late.”' },
  { id: 'note', mode: 'act', name: 'Approve a note', say: '“Add a note: hello from my laptop.”' },
  { id: 'session', mode: 'act', name: 'Start a coding session', say: '“Start a session to fix the login.”' },
  { id: 'ask', mode: 'ask', name: 'Ask about the screen', say: '“What does this mean?”' },
  { id: 'muted', mode: 'dictate', name: 'Microphone is muted', say: 'What you see when no sound comes in' },
  { id: 'switched', mode: 'dictate', name: 'You changed window', say: 'Your words never land in the wrong place' },
  { id: 'offline', mode: 'act', name: 'Hermes is offline', say: 'What you see when it cannot be reached' }
];

const CARDS: Record<string, Card> = {
  note: {
    id: 'note', kind: 'note', verb: 'Add note', question: 'Add this note?', app: 'Notes',
    body: 'Hello from my laptop', fields: [['List', 'Inbox']], yes: 'Note added', no: 'Nothing was added'
  },
  message: {
    id: 'message', kind: 'message', verb: 'Send message', question: 'Send this to Jordan?', app: 'Messages',
    body: "Hi Jordan, I'm running about 15 minutes late. Could we start at 3:15 instead?",
    fields: [['To', 'Jordan Reed']],
    also: { app: 'Calendar', text: 'Call with Jordan, 3:15 to 3:45 pm', before: '3:00 to 3:30 pm' },
    yes: 'Sent to Jordan', no: 'Nothing was sent'
  },
  session: {
    id: 'session', kind: 'session', verb: 'Start session', question: 'Start this coding session?', app: 'Terminal',
    body: 'The login page shows “session expired” right after signing in. Find out why and fix it.',
    fields: [['Name', 'fix login'], ['Folder', 'shop-web'], ['Own copy', 'Yes, a separate worktree']],
    yes: 'Session started', no: 'Nothing was started'
  }
};

function remember(item: Omit<Item, 'id' | 'when'>) {
  set(s => {
    const items = [{ ...item, id: s.items.length + 1, when: ago(0) }, ...s.items];
    return { items, tally: count(items) };
  });
}
function done(text: string, ms = 1900, note = '') {
  set({ phase: 'done', text, note });
  later(ms, () => set({ phase: 'idle' }));
}

export function press(mode: Mode, scene?: Scene) {
  const s = get();
  if (s.phase === 'arming' || s.phase === 'listening' || s.phase === 'marking') return;
  stop();
  pressedAt = performance.now();
  outcome = scene ?? (mode === 'act' ? 'message' : mode === 'talk' ? 'dictate' : mode);
  setDesk({
    open: false, front: 'notes',
    doc: mode === 'rewrite' ? freshDoc().map((l, i) => ({ ...l, selected: i === 1 })) : desk.doc.map(l => ({ ...l, fresh: false }))
  });
  set({
    phase: 'arming', mode, card: null, answer: null, trouble: null, text: '', running: false, connected: true,
    target: mode === 'act' ? 'Hermes' : mode === 'ask' ? 'the screen' : 'Notes'
  });
  later(260, () => set({ phase: mode === 'ask' ? 'marking' : 'listening' }));
}

export function release() {
  const s = get();
  if (s.phase !== 'arming' && s.phase !== 'listening' && s.phase !== 'marking') return;
  stop();
  if (performance.now() - pressedAt < 350) {
    set({ phase: 'idle' }); // slipped: nothing was said
    return;
  }
  if (outcome === 'muted') {
    set({
      phase: 'trouble',
      trouble: { title: 'No sound came in', text: 'Your microphone looks muted or blocked.', action: { label: 'Check microphone', run: 'settings' } }
    });
    return;
  }
  set({ phase: 'reading' });
  if (outcome === 'switched') setDesk({ front: 'chat' });
  later(420, finish);
}

function finish() {
  const words = "Let's meet on Thursday at the new showroom.";
  switch (outcome) {
    case 'dictate':
    case 'correct': {
      const heard = outcome === 'correct' ? "Let's meet on Tuesday, no, make that Thursday at the new showroom." : 'Um, could you, uh, send me the measurements?';
      const wrote = outcome === 'correct' ? words : 'Could you send me the measurements?';
      setDesk({ doc: [...desk.doc, { text: wrote, fresh: true, selected: false }] });
      remember({ mode: 'dictate', target: 'Notes', heard, wrote, state: 'placed' });
      return done('Written in Notes');
    }
    case 'switched':
      remember({ mode: 'dictate', target: 'Notes', heard: 'My pin is private.', wrote: 'My pin is private.', state: 'copied' });
      return set({
        phase: 'trouble',
        trouble: { title: 'Not typed: you changed window', text: 'Your words are copied. Paste them with Ctrl+V, or put them where you are now.', action: { label: 'Put it here', run: 'here' } }
      });
    case 'rewrite': {
      const wrote = 'Thank you for the photos. The kitchen looks great, and I think we should go with the darker wood.';
      set({ phase: 'working' });
      return void later(1300, () => {
        setDesk({ doc: [freshDoc()[0], { text: wrote, fresh: true, selected: false }] });
        remember({ mode: 'rewrite', target: 'Notes', heard: 'Tidy this up.', wrote, state: 'placed' });
        done('Rewritten in Notes');
      });
    }
    case 'offline':
      return set({
        phase: 'trouble', connected: false,
        trouble: { title: 'Hermes cannot be reached', text: 'Your recording is kept until you talk again.', action: { label: 'Try again', run: 'retry' } }
      });
    case 'ask':
      set({ phase: 'working' });
      return void later(1300, () => {
        const answer = 'The fitter asks whether the ceiling panel should be in the darker wood too. That would take two more days and cost £140 more. He needs a yes or no by Friday.';
        remember({ mode: 'ask', target: 'the screen', heard: 'What does this mean?', wrote: answer, state: 'answered' });
        set({ phase: 'answer', answer: { question: 'What does this mean?', text: answer } });
      });
    default:
      set({ phase: 'working', running: true });
      later(1100, () => set({ phase: 'card', card: CARDS[outcome] }));
  }
}

export function answer(yes: boolean) {
  const card = get().card;
  if (get().phase !== 'card' || !card || (yes && guarded())) return;
  stop();
  remember({
    mode: 'act', target: card.app, heard: SCENES.find(x => x.id === card.id)?.say.replace(/[“”]/g, '') ?? '',
    wrote: `${card.verb}: ${card.body ?? ''}`, state: yes ? 'approved' : 'declined'
  });
  if (yes && card.id === 'session') {
    set(s => ({ sessions: [{ name: 'fix login 2', folder: 'shop-web', status: 'busy', line: 'Reading the login code', since: 'just now' }, ...s.sessions] }));
  }
  done(yes ? card.yes : card.no, 1700);
  set({ card: null, running: false });
}

export function dismiss() {
  stop();
  set({ phase: 'idle', card: null, answer: null, trouble: null, running: false, connected: true });
  setDesk({ front: 'notes' });
}

export function fix(run: FixKind) {
  if (run === 'settings') {
    dismiss();
    setDesk({ open: true });
    return set({ page: 'settings' });
  }
  if (run === 'here') {
    set({ trouble: null });
    return done('Written in Chat');
  }
  set({ phase: 'working', trouble: null });
  later(900, () => {
    set({ connected: true });
    done('Connected to Hermes');
  });
}

/** Plays a scene by itself: holds the key, talks for a moment and lets go. */
export function play(scene: Scene) {
  dismiss();
  const { mode } = SCENES.find(s => s.id === scene)!;
  press(mode, scene);
  later(scene === 'ask' ? 3000 : 2500, release);
}

actBy({
  answer, dismiss, fix, stop: dismiss,
  copy: item => void navigator.clipboard?.writeText(item.wrote).catch(() => {}),
  theme: theme => set({ theme }),
  calm: calm => set({ calm }),
  ready: ready => set({ ready }),
  listen: listen => set({ listen }),
  name: name => set({ name }),
  voice: on => set(s => ({ voice: { ...s.voice, on } })),
  who: who => set(s => ({ voice: { ...s.voice, who } })),
  tidy: tidy => set({ tidy }),
  setWords: words => set({ words }),
  key: (mode, keys) => set(s => ({ keys: { ...s.keys, [mode]: keys } })),
  taking: () => {},
  mic: mic => set({ mic }),
  page: page => set({ page }),
  session: name => set(s => ({ sessions: s.sessions.map(x => (x.name === name ? { ...x, status: 'busy', line: 'You have the window in front', since: 'just now' } : x)), page: 'sessions' })),
  start: (name, folder, first) => set(s => ({ sessions: [{ name, folder, status: 'busy', line: first || 'Starting', since: 'just now' }, ...s.sessions] })),
  forget: x => set(s => ({ shortcuts: { ...s.shortcuts, list: s.shortcuts.list.filter(y => y !== x) } })),
  tryOut: x => done(x.does, 1900),
  sense: (sense, on) => set(s => ({ shortcuts: { ...s.shortcuts, [sense]: on } })),
  teach: kind => set(s => ({ shortcuts: { ...s.shortcuts, learned: { ...s.shortcuts.learned, [kind]: true } } })),
  pause: paused => set(s => ({ shortcuts: { ...s.shortcuts, paused } })),
  quit: () => setDesk({ open: false })
});
