// The pages, and the pieces they are made of.
import { HugeiconsIcon } from '@hugeicons/react';
import {
  Alert02Icon, ArrowRight01Icon, BubbleChatQuestionIcon, Calendar03Icon, Camera01Icon, Cancel01Icon, Clock01Icon, ComputerTerminal01Icon,
  Copy01Icon, CursorRectangleSelection01Icon, EarIcon, FlashIcon, Home01Icon, MagicWand01Icon, Message01Icon, Mic01Icon, MinusSignIcon, PlusSignIcon,
  QuillWrite02Icon, Search01Icon, SentIcon, Settings01Icon, StickyNote02Icon, Tick02Icon
} from '@hugeicons/core-free-icons';
import { AnimatePresence, motion } from 'motion/react';
import { Fragment, ReactNode, useEffect, useState } from 'react';
import { Card, Item, MODES, MODE_LIST, Mode, Page, Sense, State, act, clockOf, dayOf, guarded, useApp } from './model';
import HoldButton from './vendor/react-bits/HoldButton';
import { useLevel } from './voice';

const ICONS = {
  talk: Mic01Icon, dictate: QuillWrite02Icon, rewrite: MagicWand01Icon, act: BubbleChatQuestionIcon, ask: CursorRectangleSelection01Icon,
  home: Home01Icon, activity: Clock01Icon, sessions: ComputerTerminal01Icon, settings: Settings01Icon,
  note: StickyNote02Icon, message: Message01Icon, event: Calendar03Icon, session: ComputerTerminal01Icon, other: SentIcon,
  tick: Tick02Icon, close: Cancel01Icon, copy: Copy01Icon, alert: Alert02Icon, mic: Mic01Icon, search: Search01Icon,
  plus: PlusSignIcon, minus: MinusSignIcon, right: ArrowRight01Icon,
  shortcuts: FlashIcon, sounds: EarIcon, camera: Camera01Icon, messages: Message01Icon
};
export type IconName = keyof typeof ICONS;
export const Icon = ({ name, size = 18, stroke = 1.8 }: { name: IconName; size?: number; stroke?: number }) => (
  <HugeiconsIcon icon={ICONS[name]} size={size} strokeWidth={stroke} aria-hidden="true" />
);

/** Some computers have no 3D graphics, or lose them. Then the voice is shown as plain bars. */
export const HAS_GL = (() => {
  try {
    return !!document.createElement('canvas').getContext('webgl2');
  } catch {
    return false;
  }
})();
export const Bars = ({ level, count = 18 }: { level: number; count?: number }) => (
  <span className="bars" aria-hidden="true">
    {Array.from({ length: count }, (_, i) => <i key={i} style={{ height: `${12 + 84 * level * (0.35 + 0.65 * Math.abs(Math.sin(i * 1.9 + level * 5)))}%` }} />)}
  </span>
);

export const Keys = ({ keys }: { keys: string }) => (
  <span className="keys" role="img" aria-label={keys.replace(/ /g, ' + ')}>
    {keys.split(' ').map(k => <kbd key={k}>{k}</kbd>)}
  </span>
);

/** A tick that is drawn, not just shown. */
export const DrawnTick = ({ size = 22 }: { size?: number }) => (
  <svg className="drawn-tick" width={size} height={size} viewBox="0 0 24 24" fill="none" aria-hidden="true">
    <motion.path d="M5 12.5 10 17.5 19.5 7" stroke="currentColor" strokeWidth="2.6" strokeLinecap="round" strokeLinejoin="round"
      initial={{ pathLength: 0 }} animate={{ pathLength: 1 }} transition={{ duration: 0.32, ease: [0.22, 1, 0.36, 1], delay: 0.08 }} />
  </svg>
);

/** One marker that glides between the choices. */
export function Choice<T extends string>({ value, options, onChange, label }: {
  value: T; options: { id: T; name: ReactNode }[]; onChange: (v: T) => void; label: string;
}) {
  return (
    <div className="choice" role="radiogroup" aria-label={label}>
      {options.map(o => (
        <button key={o.id} role="radio" aria-checked={o.id === value} onClick={() => onChange(o.id)}>
          {o.id === value ? <motion.span layoutId={'choice-' + label} className="choice-mark" transition={{ type: 'spring', stiffness: 520, damping: 40 }} /> : null}
          <span>{o.name}</span>
        </button>
      ))}
    </div>
  );
}

// ------------------------------------------------------------------ the approval card

export const CardInside = ({ card }: { card: Card }) => (
  <div className="card-inside" data-kind={card.kind} tabIndex={0} aria-label="What will happen">
    {card.fields.length ? (
      <div className="card-fields">
        {card.fields.map(([k, v], i) => (
          <div key={i}>
            {k ? <span>{k}</span> : null}
            <b>{v}</b>
          </div>
        ))}
      </div>
    ) : null}
    {card.body ? <p className="card-body">{card.body}</p> : null}
    {card.also ? (
      <div className="card-also">
        <Icon name="event" size={16} />
        <div>
          <span>Also changes your {card.also.app}</span>
          <b>{card.also.text}</b>
          {card.also.before ? <s>{card.also.before}</s> : null}
        </div>
      </div>
    ) : null}
    {!card.fields.length && !card.body ? <p className="note">Hermes gave no details.</p> : null}
  </div>
);

/** Hold it down: the ring closes while the light fills the button. */
const HoldRing = () => (
  <svg className="hold-ring" width="22" height="22" viewBox="0 0 24 24" fill="none" aria-hidden="true">
    <circle cx="12" cy="12" r="9" stroke="currentColor" strokeOpacity=".35" strokeWidth="3" />
    <circle cx="12" cy="12" r="9" stroke="currentColor" strokeWidth="3" strokeLinecap="round" pathLength="1" />
  </svg>
);

/** Cancel is one click. A yes is held, so that a stray click can never send anything. */
export const YesNo = ({ card }: { card: Card }) => (
  <footer className="yes-no">
    <button className="btn big" onClick={() => act.answer(false)}>Cancel</button>
    <HoldButton key={card.id} holdTime={620} releaseTime={180} resetAfter={1200} radius={16} size="lg" fillColor="var(--accent)" fillTextColor="var(--on-accent)"
      backgroundColor="color-mix(in srgb, var(--accent) 24%, var(--raise))" textColor="var(--ink)" icon={<HoldRing />} doneLabel={card.yes}
      onHold={() => { if (!guarded()) act.answer(true); }} className="h-hold">
      Hold to {card.verb.charAt(0).toLowerCase() + card.verb.slice(1)}
    </HoldButton>
  </footer>
);

// ------------------------------------------------------------------ home

const minutes = (s: number) => (s < 90 ? `${s} s` : `${Math.round(s / 60)} min`);

export function Numbers() {
  const { tally: n } = useApp();
  // typing at 40 words a minute against talking at 150
  const saved = Math.round(n.words * (60 / 40 - 60 / 150));
  const of = (some: number, all: number) => (all ? `${some}/${all}` : '0');
  const cards = [
    { big: String(n.words), name: 'words today', more: n.words ? `about ${minutes(saved)} of typing saved` : 'nothing said yet' },
    { big: of(n.placed, n.written), name: 'landed first time', more: n.placed === n.written ? 'nothing had to be pasted by hand' : `${n.written - n.placed} copied for you to paste` },
    { big: of(n.yes, n.asked), name: 'cards you approved', more: 'nothing went out without you' }
  ];
  return (
    <section className="numbers" aria-label="Today in numbers">
      {cards.map(c => (
        <button key={c.name} className="number" title={c.more} onClick={() => act.page('activity')}>
          <b><Rolling text={c.big} /></b>
          <span>{c.name}</span>
        </button>
      ))}
    </section>
  );
}

/** Digits roll to their new value, one after the other. */
export const Rolling = ({ text }: { text: string }) => (
  <span className="rolling" aria-label={text}>
    {text.split('').map((c, i) => (
      <span key={i} aria-hidden="true">
        <AnimatePresence initial={false} mode="popLayout">
          <motion.i key={c} initial={{ y: '70%', opacity: 0 }} animate={{ y: 0, opacity: 1 }} exit={{ y: '-70%', opacity: 0 }}
            transition={{ type: 'spring', stiffness: 420, damping: 34, delay: i * 0.04 }}>{c}</motion.i>
        </AnimatePresence>
      </span>
    ))}
  </span>
);

/** One key, and what can be said while it is held. */
const SAY: Record<Exclude<Mode, 'talk'>, string> = {
  dictate: '“Running ten minutes late, sorry.”',
  rewrite: '“Make this more polite.”',
  act: '“Open Spotify.”',
  ask: '“What does this error mean?”'
};
const DOES: Record<Exclude<Mode, 'talk'>, string> = {
  dictate: 'Writes it where your cursor is',
  rewrite: 'Changes the text you selected',
  act: 'Does it, or asks first',
  ask: 'Looks at your screen and answers'
};
export function TalkKeys() {
  const s = useApp();
  const live = s.phase === 'arming' || s.phase === 'listening' || s.phase === 'marking';
  return (
    <section className="talk" aria-label="One key for everything">
      <button className="talk-one" data-down={live ? '' : undefined} title="Change this key" onClick={() => act.page('settings')}>
        <Keys keys={s.keys.talk} />
        <span><strong>Hold it and talk</strong><span className="talk-hint">Or tap it once: it listens until you stop.</span></span>
      </button>
      <ul className="talk-say" aria-label="What you can say">
        {(MODE_LIST as Exclude<Mode, 'talk'>[]).map(m => (
          <li key={m} data-mode={m} data-down={!live && s.phase !== 'idle' && s.mode === m ? '' : undefined}>
            <span className="talk-icon"><Icon name={m} size={18} /></span>
            <span><strong>{SAY[m]}</strong><span className="talk-hint">{DOES[m]}</span></span>
          </li>
        ))}
      </ul>
    </section>
  );
}

/** What waits for the person, or is still going on. The keyboard can answer a card here. */
export function NeedsYou() {
  const s = useApp();
  const waiting = s.sessions.filter(x => x.status === 'waiting');
  if (!s.notice && !s.card && !s.running && !waiting.length) return null;
  return (
    <section className="needs" aria-label="Needs you">
      {s.notice ? (
        <div role="alert"><Icon name="alert" size={18} /><p>{s.notice}</p><button className="btn small now" onClick={() => act.page('settings')}>Change it</button></div>
      ) : null}
      {s.card ? (
        <div className="needs-card"><CardInside card={s.card} /><YesNo card={s.card} /></div>
      ) : s.running ? (
        <div className="calmly"><span className="lamp" data-on="" /><p>Hermes is working on your request.</p><button className="btn small" onClick={() => act.stop()}>Stop it</button></div>
      ) : null}
      {s.card ? null : waiting.map(w => (
        <div key={w.name}><span className="lamp" data-on="" /><p><b>{w.name}</b> is waiting for you: “{w.line}”</p><button className="btn small now" onClick={() => act.session(w.name)}>Open it</button></div>
      ))}
    </section>
  );
}

export const Recent = ({ count = 3 }: { count?: number }) => {
  const s = useApp();
  return (
    <section className="recent" aria-label="Recent">
      <header>
        <h2>Recent</h2>
        {s.items.length ? <button className="link" onClick={() => act.page('activity')}>See all <Icon name="right" size={14} /></button> : null}
      </header>
      {s.items.length ? (
        <div className="rows">{s.items.slice(0, count).map(i => <Row key={i.id} item={i} />)}</div>
      ) : (
        <div className="blank"><p>Click where you want to write, hold <Keys keys={s.keys.talk} /> and say something.</p></div>
      )}
    </section>
  );
};

// ------------------------------------------------------------------ activity

const STATE_WORDS: Record<Item['state'], string> = { placed: 'Written', sent: 'Sent', copied: 'Copied', approved: 'Approved', declined: 'Cancelled', answered: 'Answered' };

/** Which spoken words did not make it into the text? */
function removed(heard: string, wrote: string) {
  const plain = (w: string) => w.toLowerCase().replace(/[^\p{L}\p{N}]/gu, '');
  const a = heard.split(/\s+/);
  const b = wrote.split(/\s+/);
  const t = Array.from({ length: a.length + 1 }, () => new Array<number>(b.length + 1).fill(0));
  for (let i = a.length - 1; i >= 0; i--)
    for (let j = b.length - 1; j >= 0; j--)
      t[i][j] = plain(a[i]) === plain(b[j]) ? t[i + 1][j + 1] + 1 : Math.max(t[i + 1][j], t[i][j + 1]);
  const kept = new Set<number>();
  for (let i = 0, j = 0; i < a.length && j < b.length; ) {
    if (plain(a[i]) === plain(b[j])) kept.add(i++), j++;
    else if (t[i + 1][j] >= t[i][j + 1]) i++;
    else j++;
  }
  return a.map((w, i) => (kept.has(i) ? <span key={i}>{w} </span> : <del key={i}>{w} </del>));
}

export function Row({ item }: { item: Item }) {
  const [open, setOpen] = useState(false);
  const [copied, setCopied] = useState(false);
  const copy = () => {
    act.copy(item);
    setCopied(true);
    setTimeout(() => setCopied(false), 1400);
  };
  return (
    <motion.article layout="position" className="row" data-state={item.state} data-open={open || undefined}
      initial={{ opacity: 0, y: -8 }} animate={{ opacity: 1, y: 0 }}>
      <button className="row-main" aria-expanded={open} onClick={() => setOpen(!open)}>
        <span className="row-icon"><Icon name={item.mode} size={17} /></span>
        <span className="row-text">{item.wrote}</span>
        <span className="row-where">{STATE_WORDS[item.state]}{item.state === 'placed' ? ` in ${item.target}` : item.state === 'sent' ? ` to ${item.target}` : ''}</span>
        <time>{clockOf(item.when)}</time>
      </button>
      <button className="icon-btn" aria-label={copied ? 'Copied' : 'Copy the text'} onClick={copy}>
        {copied ? <DrawnTick size={17} /> : <Icon name="copy" size={16} />}
      </button>
      <AnimatePresence initial={false}>
        {open ? (
          <motion.div className="row-more" initial={{ height: 0, opacity: 0 }} animate={{ height: 'auto', opacity: 1 }} exit={{ height: 0, opacity: 0 }}
            transition={{ duration: 0.24, ease: [0.22, 1, 0.36, 1] }}>
            <div>
              <h3>You said</h3>
              <p>{item.mode === 'dictate' ? removed(item.heard, item.wrote) : item.heard}</p>
            </div>
            <div>
              <h3>{item.state === 'answered' ? 'It answered' : item.mode === 'act' ? 'The card' : 'It wrote'}</h3>
              <p>{item.wrote}</p>
            </div>
          </motion.div>
        ) : null}
      </AnimatePresence>
    </motion.article>
  );
}

export function Activity() {
  const s = useApp();
  const [mode, setMode] = useState<Mode | 'all'>('all');
  const [find, setFind] = useState('');
  const items = s.items.filter(i => (mode === 'all' || i.mode === mode) && (i.wrote + i.heard).toLowerCase().includes(find.toLowerCase()));
  const days = [...new Set(items.map(i => dayOf(i.when)))];
  return (
    <div className="page activity">
      <div className="toolbar">
        <Choice label="Show" value={mode} onChange={setMode}
          options={[{ id: 'all', name: 'All' }, ...MODE_LIST.map(m => ({ id: m, name: MODES[m].short }))]} />
        <label className="search">
          <Icon name="search" size={16} />
          <input value={find} onChange={e => setFind(e.target.value)} placeholder="Find something you said" aria-label="Find something you said" />
        </label>
      </div>
      <div className="scroll">
        {days.map(day => {
          const of = items.filter(i => dayOf(i.when) === day);
          return (
            <section key={day} className="day">
              <h2>{day} <span>{of.length}</span></h2>
              <div className="rows">{of.map(i => <Row key={i.id} item={i} />)}</div>
            </section>
          );
        })}
        {items.length ? <p className="note keep">This list is only in memory. It is gone when BackgroundBuddy is closed for good.</p> : !s.items.length ? (
          <div className="empty">
            <b>Nothing yet.</b>
            <p>What you say, and what became of it, shows up here. It is never written to disk.</p>
          </div>
        ) : (
          <div className="empty">
            <b>Nothing matches.</b>
            <p>Try another word, or show everything again.</p>
            <button className="btn" onClick={() => { setFind(''); setMode('all'); }}>Show everything</button>
          </div>
        )}
      </div>
    </div>
  );
}

// ------------------------------------------------------------------ coding sessions

export function Sessions() {
  const s = useApp();
  const [making, setMaking] = useState(false);
  const [name, setName] = useState('');
  const [folder, setFolder] = useState('');
  const [first, setFirst] = useState('');
  const words = { waiting: 'Waiting for you', busy: 'Open', idle: 'Closed' };
  const start = () => {
    act.start(name.trim(), folder.trim(), first.trim());
    setMaking(false);
    setName(''); setFolder(''); setFirst('');
  };
  return (
    <div className="page sessions">
      <div className="toolbar">
        <p className="lead">Coding agents in their own windows. Say <q>open the fix login session</q> to bring one to the front.</p>
        <button className="btn main" aria-expanded={making} onClick={() => setMaking(!making)}><Icon name={making ? 'close' : 'plus'} size={16} /> {making ? 'Close' : 'New session'}</button>
      </div>
      <div className="scroll">
        <AnimatePresence initial={false}>
          {making ? (
            <motion.form className="new-session" initial={{ height: 0, opacity: 0 }} animate={{ height: 'auto', opacity: 1 }} exit={{ height: 0, opacity: 0 }}
              transition={{ duration: 0.26, ease: [0.22, 1, 0.36, 1] }} onSubmit={e => { e.preventDefault(); if (name.trim() && folder.trim()) start(); }}>
              <div>
                <label>Name<input value={name} onChange={e => setName(e.target.value)} placeholder="fix login" autoFocus /></label>
                <label>Folder<input value={folder} onChange={e => setFolder(e.target.value)} placeholder="C:\\code\\shop" /></label>
                <label className="full">What should it do first?<textarea rows={2} value={first} onChange={e => setFirst(e.target.value)} placeholder="Find out why the login expires right away" /></label>
                <button className="btn main" disabled={!name.trim() || !folder.trim()}>Start session</button>
              </div>
            </motion.form>
          ) : null}
        </AnimatePresence>
        {s.sessions.length || making ? null : (
          <div className="empty">
            <b>No coding sessions yet.</b>
            <p>Each one gets its own window and its own copy of the code.</p>
            <button className="btn" onClick={() => setMaking(true)}>Start the first one</button>
          </div>
        )}
        <div className="session-grid">
          {s.sessions.map(x => (
            <motion.article layout key={x.name} className="session" data-status={x.status}>
              <header><span className="lamp" data-on={x.status !== 'idle' ? '' : undefined} /><em>{words[x.status]}</em>{x.since ? <time>{x.since}</time> : null}</header>
              <h2>{x.name}</h2>
              <code>{x.folder}</code>
              {x.line ? <p>{x.line}</p> : null}
              <button className="btn small" disabled={x.status === 'idle'} onClick={() => act.session(x.name)}>Bring to front</button>
            </motion.article>
          ))}
        </div>
      </div>
    </div>
  );
}

// ------------------------------------------------------------------ shortcuts

const SENSES: { id: Sense; name: string; note: string }[] = [
  { id: 'sounds', name: 'Finger clicks and claps', note: 'Keeps the microphone open' },
  { id: 'camera', name: 'Swipes, nods and waves', note: 'Keeps the camera and its light on' },
  { id: 'messages', name: 'Messages', note: 'Reads the notifications Windows shows' }
];

const Switch = ({ on, label, onChange }: { on: boolean; label: string; onChange: (on: boolean) => void }) => (
  <button className="switch" role="switch" aria-checked={on} aria-label={label} onClick={() => onChange(!on)}><i /></button>
);

export function Shortcuts() {
  const { shortcuts: c, keys } = useApp();
  return (
    <div className="page shortcuts">
      <div className="toolbar">
        <p className="lead">Hold <Keys keys={keys.talk} /> and say <q>When I click my fingers, open Discord.</q></p>
        {c.list.length ? <button className="btn" onClick={() => act.pause(!c.paused)}>{c.paused ? 'Switch them back on' : 'Pause them all'}</button> : null}
      </div>
      <div className="scroll">
        <section className="senses" aria-label="What I watch for" data-paused={c.paused || undefined}>
          {SENSES.map(x => (
            <div key={x.id} className="sense" data-on={c[x.id] || undefined}>
              <span className="talk-icon"><Icon name={x.id} size={18} /></span>
              <span><strong>{x.name}</strong><span className="talk-hint">{x.note}</span></span>
              <Switch on={c[x.id]} label={x.name} onChange={on => act.sense(x.id, on)} />
            </div>
          ))}
        </section>
        <div className="teach">
          <p className="note">Sound and pictures are only looked at on this computer, and never kept or sent. Messages go to your model only when you ask what you missed.</p>
          {(['snap', 'clap'] as const).map(kind => (
            <button key={kind} className="btn small" onClick={() => act.teach(kind)}>{c.learned[kind] ? <Icon name="tick" size={14} /> : null} {kind === 'snap' ? 'Learn my click' : 'Learn my clap'}</button>
          ))}
        </div>
        {c.list.length ? (
          <ul className="cuts" data-paused={c.paused || undefined}>
            <AnimatePresence initial={false}>
              {c.list.map(x => {
                const off = x.sense !== null && !c[x.sense];
                return (
                  <motion.li key={x.when} layout="position" className="cut" initial={{ opacity: 0, y: -8 }} animate={{ opacity: 1, y: 0 }} exit={{ opacity: 0, x: 24 }}>
                    <span className="row-icon"><Icon name={x.sense ?? 'mic'} size={18} /></span>
                    <span className="cut-text"><b>{x.when}</b><span>{x.does}</span></span>
                    {off ? <em>Switched off</em> : null}
                    <button className="btn small" aria-label={`Try it: ${x.when}`} onClick={() => act.tryOut(x)}>Try it</button>
                    <button className="icon-btn" aria-label={`Remove: ${x.when}`} onClick={() => act.forget(x)}><Icon name="close" size={15} /></button>
                  </motion.li>
                );
              })}
            </AnimatePresence>
          </ul>
        ) : (
          <div className="empty">
            <b>No shortcuts yet.</b>
            <p>Say what should happen and when. You can change or remove it the same way.</p>
          </div>
        )}
      </div>
    </div>
  );
}

// ------------------------------------------------------------------ settings

/** The key as it is printed on the keyboard, whatever Ctrl and Alt make of it. */
const keyName = (e: KeyboardEvent) => {
  const plain = e.code.match(/^(?:Key|Digit)(.)$/);
  return plain ? plain[1] : e.code.replace(/^Arrow/, '');
};

export function Settings() {
  const s = useApp();
  const [heard, setHeard] = useState('');
  const [write, setWrite] = useState('');
  const [taking, setTaking] = useState<Mode | null>(null);
  const [called, setCalled] = useState(s.name);
  useEffect(() => setCalled(s.name), [s.name]);
  const level = useLevel(s.mic);

  useEffect(() => {
    if (!taking) return;
    act.taking(true);
    // two keys like Ctrl and Win are a key to talk as well: they count when they are let go
    let most: string[] = [];
    const names = (e: KeyboardEvent) => [e.ctrlKey && 'Ctrl', e.altKey && 'Alt', e.shiftKey && 'Shift', e.metaKey && 'Win'].filter(Boolean) as string[];
    const up = (e: KeyboardEvent) => {
      e.preventDefault();
      if (most.length > 1) {
        act.key(taking, most.join(' '));
        setTaking(null);
      }
      most = [];
    };
    const take = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      if (e.key === 'Escape') return setTaking(null);
      if (['Control', 'Alt', 'AltGraph', 'Shift', 'Meta', 'OS'].includes(e.key)) {
        if (names(e).length > most.length) most = names(e);
        return;
      }
      act.key(taking, [...names(e), keyName(e)].join(' '));
      setTaking(null);
    };
    addEventListener('keydown', take, true);
    addEventListener('keyup', up, true);
    return () => {
      removeEventListener('keydown', take, true);
      removeEventListener('keyup', up, true);
      act.taking(false);
    };
  }, [taking]);

  return (
    <div className="page settings">
      <div className="scroll">
        {s.problem ? <p className="problem" role="alert"><Icon name="alert" size={17} /> {s.problem}</p> : null}
        <div className="settings-grid">
          <section className="set">
            <h2>Key to talk</h2>
            {(['talk', ...MODE_LIST] as Mode[]).map(m => (
              <Fragment key={m}>
                {m === MODE_LIST[0] ? <p className="note">Only if you want a separate key for one thing:</p> : null}
                <div className="line">
                  <span className="with-icon"><Icon name={m === 'talk' ? 'mic' : m} size={17} /> {m === 'talk' ? 'Everything' : MODES[m].name}</span>
                  <span className="key-set">
                    {m !== 'talk' && s.keys[m] && taking !== m ? <button className="icon-btn" aria-label={`No key for ${MODES[m].name}`} onClick={() => act.key(m, '')}><Icon name="close" size={14} /></button> : null}
                    <button className="key-btn" aria-label={`Change the key for ${m === 'talk' ? 'everything' : MODES[m].name}`} data-taking={taking === m || undefined} onClick={() => setTaking(taking === m ? null : m)}>
                      {taking === m ? <em>Press the new keys</em> : s.keys[m] ? <Keys keys={s.keys[m]} /> : <span className="none">None</span>}
                    </button>
                  </span>
                </div>
              </Fragment>
            ))}
            <p className="note">Click a key to change it. Escape keeps the old one.</p>
          </section>
          <section className="set">
            <h2>Dictation</h2>
            <div className="line">
              <span>Tidy up with</span>
              <Choice label="Tidy up with" value={s.tidy} onChange={act.tidy} options={[{ id: 'fast', name: 'Rules, instantly' }, { id: 'model', name: 'A model' }]} />
            </div>
            <p className="note">{s.tidy === 'fast' ? 'Works while no model is running, and never adds a word.' : 'Slower. If the model changes what you meant, your own words are used.'}</p>
            <h3>Your words</h3>
            {s.words.length ? (
              <ul className="words">
                <AnimatePresence initial={false}>
                  {s.words.map(w => (
                    <motion.li key={w.heard} layout initial={{ opacity: 0, scale: 0.9 }} animate={{ opacity: 1, scale: 1 }} exit={{ opacity: 0, scale: 0.9 }}>
                      <span>{w.heard}</span><Icon name="right" size={13} /><b>{w.write}</b>
                      <button aria-label={`Remove ${w.write}`} onClick={() => act.setWords(s.words.filter(y => y !== w))}><Icon name="close" size={13} /></button>
                    </motion.li>
                  ))}
                </AnimatePresence>
              </ul>
            ) : <p className="note">Names it gets wrong, for example “ken say” for Kensei.</p>}
            <form className="add-word" onSubmit={e => {
              e.preventDefault();
              if (!heard.trim() || !write.trim()) return;
              act.setWords([...s.words.filter(y => y.heard !== heard.trim()), { heard: heard.trim(), write: write.trim() }]);
              setHeard(''); setWrite('');
            }}>
              <input value={heard} onChange={e => setHeard(e.target.value)} placeholder="It hears" aria-label="It hears" />
              <input value={write} onChange={e => setWrite(e.target.value)} placeholder="It writes" aria-label="It writes" />
              <button className="btn small" disabled={!heard.trim() || !write.trim()}>Add</button>
            </form>
          </section>
          <section className="set">
            <h2>Microphone</h2>
            <div className="meter" role="meter" aria-label="Microphone level" aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(level * 100)}>
              {Array.from({ length: 28 }, (_, i) => <i key={i} data-on={level * 28 > i ? '' : undefined} data-hot={i > 23 ? '' : undefined} />)}
            </div>
            <div className="line">
              <span>{s.mic ? 'Say something' : 'Does it hear you?'}</span>
              <button className="btn small" onClick={() => act.mic(!s.mic)}>{s.mic ? 'Stop the test' : 'Test it'}</button>
            </div>
            <div className="line">
              <span>Always ready</span>
              <Switch on={s.ready} label="Microphone always ready" onChange={act.ready} />
            </div>
            <p className="note">Always ready means that your first word is never lost. Windows then shows its microphone sign all the time. What it hears while you are not talking to it is thrown away at once.</p>
          </section>
          <section className="set">
            <h2>When it listens</h2>
            <Choice label="When it listens" value={s.listen} onChange={act.listen} options={[{ id: 'key', name: 'Key only' }, { id: 'phrase', name: 'Its name' }, { id: 'always', name: 'Always on' }]} />
            <p className="note">{
              s.listen === 'key' ? 'Only while you hold the key to talk, or after you tapped it.'
                : s.listen === 'phrase' ? `Say “${s.name}” and what you want, every time. The key works as well.`
                  : `Say “${s.name}” once, then just talk. After five quiet minutes, or when you say “go to sleep”, it waits for its name again. The key works as well.`
            }</p>
            {s.listen === 'key' ? null : (
              <>
                <form className="add-word" onSubmit={e => { e.preventDefault(); act.name(called.trim()); }}>
                  <input value={called} onChange={e => setCalled(e.target.value)} aria-label="What you call it" maxLength={30} />
                  <button className="btn small" disabled={!called.trim() || called.trim() === s.name}>Change its name</button>
                </form>
                <p className="note">Until it hears its name, nothing leaves this computer. While it is awake, what is said goes to your own Hermes, and what was not meant for it is dropped.</p>
              </>
            )}
          </section>
          <section className="set">
            <h2>Its voice</h2>
            <div className="line">
              <span>Talks back to you</span>
              <Switch on={s.voice.on} label="Talks back to you" onChange={act.voice} />
            </div>
            <div className="line">
              <span>Voice</span>
              {s.voices.length > 3 ? (
                <select className="pick" aria-label="Voice" value={s.voice.who} onChange={e => act.who(e.target.value)}>
                  {[['el:', 'From ElevenLabs'], ['', 'On your own machine']].map(([kind, name]) => (
                    <optgroup key={name} label={name}>
                      {s.voices.filter(v => v.id.startsWith('el:') === !!kind).map(v => <option key={v.id} value={v.id}>{v.name}</option>)}
                    </optgroup>
                  ))}
                </select>
              ) : <Choice label="Voice" value={s.voice.who} onChange={act.who} options={s.voices} />}
            </div>
            <p className="note">{s.voice.who.startsWith('el:') ? 'What it says in this voice is sent to ElevenLabs. ' : 'Spoken on your own machine. '}It is quiet as soon as you press the key to talk.</p>
          </section>
          <section className="set">
            <h2>Appearance</h2>
            <div className="line">
              <span>Brightness</span>
              <Choice label="Brightness" value={s.theme} onChange={act.theme} options={[{ id: 'dark', name: 'Dark' }, { id: 'light', name: 'Light' }]} />
            </div>
            <div className="line">
              <span>Movement</span>
              <Choice label="Movement" value={s.calm ? 'calm' : 'full'} onChange={v => act.calm(v === 'calm')} options={[{ id: 'full', name: 'Full' }, { id: 'calm', name: 'Calm' }]} />
            </div>
            {act.autostart ? (
              <div className="line">
                <span>Start with Windows</span>
                <Switch on={s.withWindows} label="Start with Windows" onChange={on => act.autostart?.(on)} />
              </div>
            ) : null}
            {act.quit ? (
              <div className="line">
                <span>Closing the window keeps it running</span>
                <button className="btn small" onClick={() => act.quit?.()}>Quit</button>
              </div>
            ) : null}
          </section>
        </div>
      </div>
    </div>
  );
}

export const PAGES: { id: Page; name: string }[] = [
  { id: 'home', name: 'Home' }, { id: 'activity', name: 'Activity' }, { id: 'shortcuts', name: 'Shortcuts' }, { id: 'sessions', name: 'Sessions' }, { id: 'settings', name: 'Settings' }
];

export function PageOf({ page, home }: { page: Page; home: ReactNode }) {
  return page === 'home' ? <>{home}</> : page === 'activity' ? <Activity /> : page === 'shortcuts' ? <Shortcuts /> : page === 'sessions' ? <Sessions /> : <Settings />;
}

export function Nav() {
  const s = useApp();
  const waiting = s.sessions.filter(x => x.status === 'waiting').length;
  return (
    <nav className="nav" aria-label="Pages">
      {PAGES.map(p => (
        <button key={p.id} aria-current={s.page === p.id ? 'page' : undefined} onClick={() => act.page(p.id)}>
          {s.page === p.id ? <motion.span className="nav-mark" layoutId="nav" transition={{ type: 'spring', stiffness: 480, damping: 38 }} /> : null}
          <Icon name={p.id as IconName} size={18} />
          <span>{p.name}</span>
          {p.id === 'sessions' && waiting ? <i className="count">{waiting}</i> : null}
        </button>
      ))}
    </nav>
  );
}

export const statusLine = (s: State) => (!s.connected ? 'Hermes cannot be reached.' : s.awake ? 'I am listening. Just talk.' : s.listen === 'key' ? 'Ready. Hold a key and talk.' : `Ready. Say “${s.name}”.`);
