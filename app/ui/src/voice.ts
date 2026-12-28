// How loud it is right now, 0 to 1. The app sends it from the real microphone; the review page
// pretends. Only the loudness ever gets here, never the sound.
import { useEffect, useRef, useState } from 'react';

const SYLLABLES = [0.0, 0.22, 0.4, 0.78, 0.98, 1.16, 1.7, 1.92, 2.1, 2.42, 2.9, 3.12, 3.4, 3.62];
const LOOP = 4.3;

/** Somebody talking, made up. */
export function pretend(t: number) {
  const u = t % LOOP;
  let level = 0.05;
  SYLLABLES.forEach((start, i) => {
    const x = (u - start) / (0.13 + (i % 3) * 0.05);
    if (x > 0 && x < 1) level = Math.max(level, Math.sin(Math.PI * x) * (0.55 + ((i * 37) % 45) / 100));
  });
  return level * (0.8 + 0.2 * Math.abs(Math.sin(t * 43)));
}

let source: (seconds: number) => number = pretend;
let told = 0;
let toldAt = 0;
/** From now on the level comes from the app. If it stops coming, it is quiet. */
export function listenToApp() {
  source = () => (performance.now() - toldAt < 250 ? told : 0);
}
export function setLevel(level: number) {
  told = level;
  toldAt = performance.now();
}

/** The level, smoothed: up fast, down slowly, as a needle would move. */
export function useLevel(active: boolean) {
  const [level, show] = useState(0);
  const now = useRef(0);
  useEffect(() => {
    let raf = 0;
    let last = performance.now();
    const start = last;
    const step = (t: number) => {
      const dt = Math.min(0.1, Math.max(0, (t - last) / 1000));
      last = t;
      const want = active ? source((t - start) / 1000) : 0;
      now.current += (want - now.current) * (1 - Math.exp(-dt / (want > now.current ? 0.035 : 0.17)));
      if (!active && now.current < 0.004) {
        now.current = 0;
        show(0);
        return;
      }
      show(now.current);
      raf = requestAnimationFrame(step);
    };
    raf = requestAnimationFrame(step);
    return () => cancelAnimationFrame(raf);
  }, [active]);
  return level;
}

/** Seconds since a moment, as 0:04. */
export function useClock(since: number, running: boolean) {
  const [now, setNow] = useState(since);
  useEffect(() => {
    if (!running) return;
    setNow(performance.now());
    const id = setInterval(() => setNow(performance.now()), 200);
    return () => clearInterval(id);
  }, [since, running]);
  const s = Math.max(0, Math.floor((now - since) / 1000));
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`;
}
