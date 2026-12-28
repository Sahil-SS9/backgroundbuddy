// What the screens show. The desktop app fills this in (app.tsx); the review page does it with
// a pretend Hermes (sim.ts).
import { useSyncExternalStore } from 'react';

export type Mode = 'talk' | 'dictate' | 'rewrite' | 'act' | 'ask';
export type Theme = 'dark' | 'light';
export type Page = 'home' | 'activity' | 'shortcuts' | 'sessions' | 'settings';

/**
 * idle      nothing is going on
 * arming    the key is down, but the microphone gives no sound yet: do not talk
 * listening the microphone is live
 * marking   listening, and a part of the screen is being marked
 * reading   speech is being turned into text
 * working   Hermes is on it
 * card      Hermes wants to change something and waits for a yes
 * done      it is where it belongs
 * trouble   it did not work, and what to do about it
 * answer    an answer to read
 */
export type Phase =
  'idle' | 'arming' | 'listening' | 'marking' | 'reading' | 'working' | 'card' | 'done' | 'trouble' | 'answer';

export interface Card {
  id: string;
  kind: 'note' | 'message' | 'event' | 'session' | 'other';
  /** What the yes does, as on the button: "Send message". */
  verb: string;
  question: string;
  app: string;
  /** The words that go out, if there are any. */
  body?: string | null;
  fields: [string, string][];
  also?: { app: string; text: string; before?: string };
  yes: string;
  no: string;
}

export interface Item {
  id: number;
  mode: Mode;
  /** Seconds since 1970. */
  when: number;
  target: string;
  heard: string;
  wrote: string;
  state: 'placed' | 'sent' | 'copied' | 'approved' | 'declined' | 'answered';
}

export interface Session {
  name: string;
  folder: string;
  status: 'busy' | 'waiting' | 'idle';
  line: string;
  since: string;
}

/** What has to be switched on for some shortcuts. */
export type Sense = 'sounds' | 'camera' | 'messages';
export interface Shortcut {
  /** The app's own name for what sets it off; it is only handed back. */
  id: unknown;
  when: string;
  does: string;
  sense: Sense | null;
}
export interface Shortcuts {
  paused: boolean;
  sounds: boolean;
  camera: boolean;
  messages: boolean;
  /** Which of his own sounds it has learned. */
  learned: { snap: boolean; clap: boolean };
  list: Shortcut[];
}

export type FixKind = 'here' | 'retry' | 'settings' | Sense;
export interface Trouble {
  title: string;
  text: string;
  action?: { label: string; run: FixKind } | null;
}

export interface Word {
  heard: string;
  write: string;
}

/** Today, counted by the app. */
export interface Tally {
  words: number;
  written: number;
  placed: number;
  asked: number;
  yes: number;
}

export interface State {
  phase: Phase;
  mode: Mode;
  /** The window the words are meant for. */
  target: string;
  /** It listens without a key being held, until he stops talking. */
  free: boolean;
  /** When the current phase began (performance.now). */
  since: number;
  /** Goes up with every phase, also from one card to the next. */
  turn: number;
  text: string;
  note: string;
  card: Card | null;
  answer: { question: string; text: string } | null;
  trouble: Trouble | null;
  /** Hermes is working on a request, whatever else is shown. */
  running: boolean;
  connected: boolean;
  items: Item[];
  tally: Tally;
  sessions: Session[];
  shortcuts: Shortcuts;
  theme: Theme;
  calm: boolean;
  /** The microphone stays open all the time. */
  ready: boolean;
  /** With the key only, by its name each time, or awake after its name. */
  listen: 'key' | 'phrase' | 'always';
  /** What it is called. */
  name: string;
  /** It listens without key and name right now. */
  awake: boolean;
  /** Does it talk back, and in which voice. */
  voice: { on: boolean; who: string };
  /** The voices to choose from, his own first. */
  voices: { id: string; name: string }[];
  /** What it is doing with the mouse and keyboard right now. */
  doing: string;
  page: Page;
  tidy: 'fast' | 'model';
  words: Word[];
  keys: Record<Mode, string>;
  mic: boolean;
  /** Why the last change in Settings was not taken. */
  problem: string;
  /** Something that is wrong for good. */
  notice: string;
  /** It starts together with Windows. */
  withWindows: boolean;
}

export const MODES: Record<Mode, { name: string; short: string; hint: string; busy: string }> = {
  talk: { name: 'Talk', short: 'Talk', hint: 'Say what you want. It works out what to do.', busy: 'Working out what you mean' },
  dictate: { name: 'Dictate', short: 'Dictate', hint: 'Talk, and it is written where your cursor is.', busy: 'Writing it down' },
  rewrite: { name: 'Rewrite', short: 'Rewrite', hint: 'Select text and say how it should change.', busy: 'Rewriting' },
  act: { name: 'Ask or act', short: 'Act', hint: 'Ask for something. Changes wait for your yes.', busy: 'Working on it' },
  ask: { name: 'Ask about the screen', short: 'Point', hint: 'Mark a part of the screen and ask about it.', busy: 'Looking at it' }
};
/** What it can do. With the one key it picks one of these by itself. */
export const MODE_LIST: Mode[] = ['dictate', 'rewrite', 'act', 'ask'];

const asked = new URLSearchParams(location.search).get('theme');

let state: State = {
  phase: 'idle',
  mode: 'talk',
  target: '',
  free: false,
  since: 0,
  turn: 0,
  text: '',
  note: '',
  card: null,
  answer: null,
  trouble: null,
  running: false,
  connected: false,
  items: [],
  tally: { words: 0, written: 0, placed: 0, asked: 0, yes: 0 },
  sessions: [],
  shortcuts: { paused: false, sounds: false, camera: false, messages: false, learned: { snap: false, clap: false }, list: [] },
  theme: asked === 'light' ? 'light' : 'dark',
  calm: false,
  ready: true,
  listen: 'key',
  name: 'Hey Buddy',
  awake: false,
  voice: { on: true, who: 'bf_emma' },
  voices: [{ id: 'bf_emma', name: 'Emma' }, { id: 'bf_alice', name: 'Alice' }, { id: 'bm_george', name: 'George' }],
  doing: '',
  page: 'home',
  tidy: 'fast',
  words: [],
  keys: { talk: 'Ctrl Win', dictate: '', rewrite: '', act: '', ask: '' },
  mic: false,
  problem: '',
  notice: '',
  withWindows: false
};

const watchers = new Set<() => void>();
export const get = () => state;
export function set(change: Partial<State> | ((s: State) => Partial<State>)) {
  const next = { ...(typeof change === 'function' ? change(state) : change) };
  const other = (next.phase && next.phase !== state.phase) || (next.turn !== undefined && next.turn !== state.turn);
  if (other) next.since = performance.now();
  state = { ...state, ...next };
  watchers.forEach(w => w());
}
const watch = (w: () => void) => {
  watchers.add(w);
  return () => void watchers.delete(w);
};
export const useApp = () => useSyncExternalStore(watch, get);

/** The mode, brightness and movement are set on the page itself, for the styles. */
export function dress() {
  const { theme, calm } = state;
  document.documentElement.dataset.theme = theme;
  document.documentElement.toggleAttribute('data-calm', calm || matchMedia('(prefers-reduced-motion: reduce)').matches);
}
watchers.add(dress);

const two = (n: number) => String(n).padStart(2, '0');
export const clockOf = (when: number) => {
  const d = new Date(when * 1000);
  return `${two(d.getHours())}:${two(d.getMinutes())}`;
};
export function dayOf(when: number) {
  const d = new Date(when * 1000);
  const start = new Date();
  start.setHours(0, 0, 0, 0);
  const days = Math.ceil((start.getTime() - d.getTime()) / 86_400_000);
  return days <= 0 ? 'Today' : days === 1 ? 'Yesterday' : d.toLocaleDateString('en-GB', { weekday: 'long', day: 'numeric', month: 'long' });
}

/** What a person asks for by pressing something. The app sends it on, the review page pretends. */
export interface Actions {
  answer(yes: boolean): void;
  dismiss(): void;
  stop(): void;
  fix(run: FixKind): void;
  copy(item: Item): void;
  theme(theme: Theme): void;
  calm(calm: boolean): void;
  ready(ready: boolean): void;
  listen(listen: 'key' | 'phrase' | 'always'): void;
  name(name: string): void;
  voice(on: boolean): void;
  who(who: string): void;
  tidy(tidy: State['tidy']): void;
  setWords(words: Word[]): void;
  key(mode: Mode, keys: string): void;
  /** New keys are being chosen: the old ones must do nothing meanwhile. */
  taking(on: boolean): void;
  mic(on: boolean): void;
  page(page: Page): void;
  session(name: string): void;
  forget(shortcut: Shortcut): void;
  tryOut(shortcut: Shortcut): void;
  sense(sense: Sense, on: boolean): void;
  pause(on: boolean): void;
  teach(kind: 'snap' | 'clap'): void;
  autostart?(on: boolean): void;
  start(name: string, folder: string, first: string): void;
  quit?(): void;
}
export let act = {} as Actions;
export const actBy = (how: Actions) => void (act = how);

/** A stray click on something that just popped up must not count as a yes. The app checks it, too. */
export const GUARD_MS = 450;
export const guarded = () => performance.now() - get().since < GUARD_MS;
