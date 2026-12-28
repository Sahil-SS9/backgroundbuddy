// Halo: light and glass. One object at the top of the screen that grows into whatever is needed.
// Voice: Strands (React Bits). Yes: HoldButton (React Bits), light fills it while you hold.
import { AnimatePresence, motion } from 'motion/react';
import { ReactNode, useLayoutEffect, useRef, useState } from 'react';
import { MODES, act, useApp } from '../model';
import { Bars, CardInside, DrawnTick, HAS_GL, Icon, Keys, Nav, NeedsYou, Numbers, PageOf, Recent, TalkKeys, YesNo, statusLine } from '../parts';
import Strands from '../vendor/react-bits/Strands';
import { useClock, useLevel } from '../voice';

const COLOURS = {
  dark: ['#ff8a5c', '#ffd0a1', '#8ec5ff'],
  light: ['#d9480f', '#f08c3a', '#1f6fd1']
};

/** Follows the size of what is inside with a spring, so the glass stretches instead of jumping. */
export function Morph({ children, className, calm, onSize }: { children: ReactNode; className: string; calm: boolean; onSize?: (width: number, height: number) => void }) {
  const inside = useRef<HTMLDivElement>(null);
  const [size, setSize] = useState<{ width: number; height: number } | null>(null);
  useLayoutEffect(() => {
    const el = inside.current;
    if (!el) return;
    const read = () => {
      setSize({ width: el.offsetWidth, height: el.offsetHeight });
      onSize?.(el.offsetWidth, el.offsetHeight);
    };
    read();
    const watch = new ResizeObserver(read);
    watch.observe(el);
    return () => watch.disconnect();
  }, []);
  return (
    <motion.div className={className} initial={false} animate={size ?? undefined}
      transition={calm ? { duration: 0 } : { type: 'spring', stiffness: 380, damping: 32, mass: 0.9 }}>
      <div ref={inside} className="morph-inside">{children}</div>
    </motion.div>
  );
}

/** The voice as a ribbon of light, wide enough to see it move. */
function Ribbon({ level, live, busy }: { level: number; live: boolean; busy: boolean }) {
  if (!HAS_GL) return <span className="h-ribbon"><Bars level={level} /></span>;
  return (
    <span className="h-ribbon" data-live={live || undefined}>
      <Strands colors={COLOURS.dark} count={4} glass={false} level={live ? Math.min(1, level * 1.3) : 0} energy={live ? 0.35 : busy ? 0.42 : 0.14}
        speed={busy ? 2.4 : 1.25} amplitude={1.5} thickness={1.25} glow={1.15} taper={1.1} interactive={false} clickPulse={false} intro={false} />
    </span>
  );
}

function Orb({ size, level, active, busy }: { size: number; level: number; active: boolean; busy: boolean }) {
  const { theme } = useApp();
  return (
    <span className="h-orb" style={{ width: size, height: size }}>
      <Strands colors={COLOURS[theme]} count={3} glass level={active ? Math.min(1, level * 1.15) : 0} energy={active ? 0.3 : busy ? 0.55 : 0.22}
        speed={busy ? 2.1 : 1} glow={1.1} lightMode={theme === 'light'} interactive={size > 100} clickPulse={size > 100} />
    </span>
  );
}

const inOut = {
  initial: { opacity: 0, filter: 'blur(8px)', scale: 0.97 },
  animate: { opacity: 1, filter: 'blur(0px)', scale: 1 },
  exit: { opacity: 0, filter: 'blur(6px)', scale: 0.98, transition: { duration: 0.12 } },
  transition: { duration: 0.26, ease: [0.22, 1, 0.36, 1] as const }
};

/** `onSize` is told how large the glass is going to be, for the clicks. */
export function HaloFloat({ onSize }: { onSize?: (width: number, height: number) => void }) {
  const s = useApp();
  const live = s.phase === 'listening' || s.phase === 'marking';
  const busy = s.phase === 'reading' || s.phase === 'working';
  const level = useLevel(live);
  const clock = useClock(s.since, live);
  const mode = MODES[s.mode];
  const capsule = s.phase === 'arming' || live || busy || s.phase === 'done';
  return (
    <>
      <div className="h-bloom" aria-hidden="true" data-on={live || undefined} style={{ '--lv': level.toFixed(3) } as React.CSSProperties} />
      <AnimatePresence>
        {s.phase === 'idle' && s.awake ? (
          <motion.div key="awake" className="h-place" initial={{ y: -30, opacity: 0 }} animate={{ y: 0, opacity: 1 }} exit={{ y: -30, opacity: 0 }} transition={{ duration: s.calm ? 0.1 : 0.25 }}>
            <Morph className="h-awake-size" calm onSize={onSize}><span className="h-awake" role="status"><i aria-hidden="true" />Listening</span></Morph>
          </motion.div>
        ) : null}
        {s.phase === 'idle' ? null : (
          <motion.div key="island" className="h-place" initial={{ y: -70, opacity: 0, scale: 0.7 }} animate={{ y: 0, opacity: 1, scale: 1 }}
            exit={{ y: -64, opacity: 0, scale: 0.8 }} transition={s.calm ? { duration: 0.12 } : { type: 'spring', stiffness: 420, damping: 30 }}>
            <Morph className="h-island" calm={s.calm} onSize={onSize}>
              <AnimatePresence mode="popLayout" initial={false}>
                {capsule ? (
                  <motion.div key="capsule" className="h-capsule" role="status" data-done={s.phase === 'done' || undefined} {...inOut}>
                    {s.phase === 'done' ? <span className="h-tick"><DrawnTick size={24} /></span> : <Ribbon level={level} live={live} busy={busy} />}
                    <div className="h-words">
                      <AnimatePresence mode="popLayout" initial={false}>
                        <motion.div key={s.phase === 'marking' ? 'listening' : s.phase} initial={{ y: 12, opacity: 0 }} animate={{ y: 0, opacity: 1 }} exit={{ y: -12, opacity: 0 }} transition={{ duration: 0.2 }}>
                          <b className={busy ? 'shimmer' : undefined}>
                            {s.phase === 'arming' ? 'Wait a moment' : live ? (s.phase === 'marking' ? 'Mark it and ask' : 'Listening') : s.phase === 'done' ? s.text : s.doing || `${mode.busy}…`}
                          </b>
                          <span>
                            {s.phase === 'arming' ? 'Opening the microphone' : live ? (s.phase === 'marking' ? 'Drag over what you mean, then let go' : s.mode === 'act' ? 'Hermes is on the line' : s.mode === 'rewrite' ? 'Say how it should change' : s.mode === 'talk' ? (s.free ? 'I stop when you stop. Escape takes it back' : 'Say what you want, then let go') : `Goes into ${s.target}`) : s.phase === 'done' ? s.note || mode.name : s.doing ? 'Talk to change it. Escape stops it' : s.mode === 'act' ? 'Hermes is looking things up' : s.mode === 'ask' ? 'Looking at your screen' : s.mode === 'talk' ? 'One moment' : `For ${s.target}`}
                          </span>
                        </motion.div>
                      </AnimatePresence>
                    </div>
                    {live ? <time className="h-clock">{clock}</time> : null}
                  </motion.div>
                ) : null}
                {s.phase === 'trouble' && s.trouble ? (
                  <motion.div key="trouble" className="h-trouble" role="alert" {...inOut}>
                    <span className="h-warn"><Icon name="alert" size={22} /></span>
                    <div><b>{s.trouble.title}</b><p>{s.trouble.text}</p>
                      <div className="h-actions">
                        {s.trouble.action ? <button className="btn main" onClick={() => act.fix(s.trouble!.action!.run)}>{s.trouble.action.label}</button> : null}
                        <button className="btn" onClick={() => act.dismiss()}>Close</button>
                      </div>
                    </div>
                  </motion.div>
                ) : null}
                {s.phase === 'card' && s.card ? (
                  <motion.div key={'card-' + s.card.id} className="h-card" role="dialog" aria-label={s.card.question} {...inOut}>
                    <header><span className="app-tile"><Icon name={s.card.kind} size={20} /></span><div><span>{s.card.app}</span><h2>{s.card.question}</h2></div></header>
                    <CardInside card={s.card} />
                    <YesNo card={s.card} />
                  </motion.div>
                ) : null}
                {s.phase === 'answer' && s.answer ? (
                  <motion.div key="answer" className="h-answer" role="dialog" aria-label="Answer" {...inOut}>
                    <header><span>“{s.answer.question}”</span><button className="icon-btn" aria-label="Close the answer" onClick={() => act.dismiss()}><Icon name="close" size={17} /></button></header>
                    <Told text={s.answer.text} calm={s.calm} />
                    <footer><span>{s.awake ? "Just talk to ask more" : <>Hold <Keys keys={s.keys.talk} /> to ask more</>}</span></footer>
                  </motion.div>
                ) : null}
              </AnimatePresence>
            </Morph>
          </motion.div>
        )}
      </AnimatePresence>
    </>
  );
}

/** An answer arrives word by word, out of a soft blur. */
export function Told({ text, calm }: { text: string; calm: boolean }) {
  return (
    <p className="told" aria-label={text}>
      {text.split('\n').map((line, n) => (
        <span key={n} className="told-line" aria-hidden="true">
          {line.split(' ').map((w, i) => (
            <motion.span key={i} initial={calm ? false : { opacity: 0, filter: 'blur(6px)', y: 4 }} animate={{ opacity: 1, filter: 'blur(0px)', y: 0 }}
              transition={{ duration: 0.3, delay: 0.1 + n * 0.08 + i * 0.022 }}>{w} </motion.span>
          ))}
        </span>
      ))}
    </p>
  );
}

export function HaloShell({ onHide, onMinimise }: { onHide: () => void; onMinimise?: () => void }) {
  const s = useApp();
  return (
    <div className="shell">
      <div className="h-aura" aria-hidden="true" />
      <aside>
        <Nav />
        <span className="connection" role="status"><span className="lamp" data-on={s.connected ? '' : undefined} />{s.connected ? 'Connected' : 'Offline'}</span>
      </aside>
      <main>
        <div className="window-buttons">
          {onMinimise ? <button aria-label="Minimise" onClick={onMinimise}><Icon name="minus" size={16} /></button> : null}
          <button aria-label="Close the window" onClick={onHide}><Icon name="close" size={16} /></button>
        </div>
        <PageOf page={s.page} home={
          <div className="page home">
            <section className="hero">
              <Orb size={148} level={0} active={false} busy={false} />
              <div><h1>{statusLine(s)}</h1><p>{s.connected ? 'It writes where your cursor is. Anything it wants to send or change waits for your yes.' : 'I keep trying. Your last recording is kept, so nothing has to be said twice.'}</p></div>
            </section>
            <NeedsYou />
            <TalkKeys />
            {s.card ? null : <div className="home-foot"><Numbers /><Recent count={3} /></div>}
          </div>
        } />
      </main>
    </div>
  );
}
