// What a hand and a head are doing, from the points that MediaPipe finds in a picture. Nothing in
// here touches the camera or the page, so that it can be tried on recordings (gestures.test.mjs).
//
// Swipes: a small network that learned from other people's webcam videos (research/MOTION.md).
// Waves, nods and shakes of the head: something goes to and fro often enough in a short time.
import weights from './swipe.bin';

export type Gesture = 'swipe_up' | 'swipe_down' | 'swipe_left' | 'swipe_right' | 'wave' | 'nod' | 'shake_head';
/** 21 points of a hand: across (as wide as the picture is high = 1) and down (0 to 1). */
export type Hand = [number, number][];

const FPS = 30, STEP = 1000 / FPS;
const LENGTH = 24, POINTS = [0, 4, 5, 8, 9, 12, 16, 17, 20], WIDTH = (POINTS.length - 1) * 2 + 4, HIDDEN = 48, KINDS = 5;
const NAMES: (Gesture | null)[] = [null, 'swipe_up', 'swipe_down', 'swipe_left', 'swipe_right'];
/** Chosen on seven people who were in neither the learning nor the test. */
const SURE = 0.85, HOLD = 3, COOL = 30;

// ---------------------------------------------------------------------- the network

const all = new Float32Array(weights.buffer.slice(weights.byteOffset, weights.byteOffset + weights.byteLength));
let at = 0;
const take = (n: number) => all.subarray(at, (at += n));
const layer = (from: number, to: number, kernel: number, stride: number, pad: number) => ({ from, to, kernel, stride, pad, w: take(to * from * kernel), b: take(to) });
const C1 = layer(WIDTH, HIDDEN, 5, 1, 2), C2 = layer(HIDDEN, HIDDEN, 5, 2, 2), C3 = layer(HIDDEN, HIDDEN, 3, 2, 1);
const D1 = { w: take(48 * HIDDEN * 6), b: take(48) }, D2 = { w: take(KINDS * 48), b: take(KINDS) };
if (at !== all.length) throw new Error(`swipe.bin has ${all.length} numbers, not ${at}`);

/** `x`: channel after channel. */
function convolve(x: Float32Array, length: number, c: typeof C1): [Float32Array, number] {
  const out = Math.floor((length + 2 * c.pad - c.kernel) / c.stride) + 1, y = new Float32Array(c.to * out);
  for (let o = 0; o < c.to; o++) for (let t = 0; t < out; t++) {
    let sum = c.b[o];
    for (let k = 0; k < c.kernel; k++) {
      const from = t * c.stride - c.pad + k;
      if (from < 0 || from >= length) continue;
      for (let i = 0; i < c.from; i++) sum += c.w[(o * c.from + i) * c.kernel + k] * x[i * length + from];
    }
    y[o * out + t] = Math.max(0, sum);
  }
  return [y, out];
}

const dense = (x: Float32Array, d: typeof D1) => d.b.map((b, o) => { let s = b; for (let i = 0; i < x.length; i++) s += d.w[o * x.length + i] * x[i]; return s; });

/** How sure it is of: nothing, up, down, left, right. `hands`: the last 24 moments. */
export function judge(hands: (Hand | null)[]): number[] {
  const sizes = hands.flatMap(h => (h ? [(Math.hypot(h[0][0] - h[9][0], h[0][1] - h[9][1]) + Math.hypot(h[5][0] - h[17][0], h[5][1] - h[17][1])) / 1.6] : [])).sort((a, b) => a - b);
  const half = sizes.length >> 1, median = sizes.length % 2 ? sizes[half] : (sizes[half - 1] + sizes[half]) / 2;
  const size = median > 1e-3 ? median : 1, x = new Float32Array(WIDTH * LENGTH), clip = (v: number) => Math.min(8, Math.max(-8, v));
  const seen = hands.filter(h => h !== null), mid = [0, 1].map(k => seen.reduce((n, h) => n + h[0][k], 0) / (seen.length || 1));
  hands.forEach((h, t) => {
    if (h) {
      POINTS.slice(1).forEach((p, i) => { for (const k of [0, 1]) x[(i * 2 + k) * LENGTH + t] = clip((h[p][k] - h[0][k]) / size); });
      for (const k of [0, 1]) x[(WIDTH - 4 + k) * LENGTH + t] = clip((h[0][k] - mid[k]) / size);
    } else x[(WIDTH - 2) * LENGTH + t] = 1;
    x[(WIDTH - 1) * LENGTH + t] = Math.min(4, size * 4);
  });
  const [a, n] = convolve(x, LENGTH, C1), [b, m] = convolve(a, n, C2), [c] = convolve(b, m, C3);
  const y = [...dense(dense(c, D1).map(v => Math.max(0, v)), D2)], top = Math.max(...y), e = y.map(v => Math.exp(v - top)), sum = e.reduce((p, v) => p + v, 0);
  return e.map(v => v / sum);
}

// ---------------------------------------------------------------------- to and fro

/** How often a line of numbers turned round, counting only ways of at least `least`. */
export function swings(line: number[], least: number): number {
  let low = line[0], high = line[0], way = 0, count = 0;
  for (const v of line) {
    if (way >= 0) { if (v > high) { high = v; if (way === 0 && high - low >= least) { way = 1; count++; low = v; } } else if (way > 0 && high - v >= least) { way = -1; count++; low = v; } }
    if (way <= 0) { if (v < low) { low = v; if (way === 0 && high - low >= least) { way = -1; count++; high = v; } } else if (way < 0 && v - low >= least) { way = 1; count++; high = v; } }
  }
  return count;
}

const span = (line: number[]) => Math.max(...line) - Math.min(...line);

const apart = (h: Hand, a: number, b: number) => Math.hypot(h[a][0] - h[b][0], h[a][1] - h[b][1]);

/** A hand that waves: open, held up, and to and fro four times in 1.6 seconds without wandering off. */
const WAVE = { moments: 48, least: 0.35, times: 4, open: 0.9, flat: 0.6, still: 0.9 };

/** Watches one hand. */
export class Hands {
  private last: { t: number; hand: Hand | null } | null = null;
  private next = 0;
  private line: (Hand | null)[] = [];
  private run = 0;
  private kind = 0;
  private quiet = COOL + 1;
  /** A swipe to the side that may still turn out to be the start of a wave. */
  private held: { name: Gesture; left: number } | null = null;

  /** `waves`: he has a shortcut for waving. Only then sideways swipes wait a moment. */
  constructor(private readonly want: { swipes: boolean; waves: boolean } = { swipes: true, waves: false }) {}

  /** Pictures come when they come; the network wants thirty a second, so the ones between are filled in. */
  see(t: number, hand: Hand | null): Gesture | null {
    const before = this.last;
    this.last = { t, hand };
    if (!before || t - before.t > 400 || t <= before.t) {
      this.next = t; this.line = []; this.run = 0; this.held = null;
    }
    let found: Gesture | null = null;
    for (; this.next <= t; this.next += STEP) {
      const f = before && t > before.t ? (this.next - before.t) / (t - before.t) : 1;
      const one = before?.hand && hand ? hand.map((p, i) => [0, 1].map(k => before.hand![i][k] + (p[k] - before.hand![i][k]) * f) as [number, number]) : f < 0.5 && before ? before.hand : hand;
      found = this.moment(one) ?? found;
    }
    return found;
  }

  private moment(hand: Hand | null): Gesture | null {
    this.line.push(hand);
    if (this.line.length > WAVE.moments) this.line.shift();
    if (this.held && --this.held.left <= 0) {
      const { name } = this.held;
      this.held = null;
      return name;
    }
    this.quiet++;
    if (this.want.waves && (this.held || this.quiet > COOL) && this.quiet % 2 === 0 && this.waving()) {
      this.quiet = 0; this.run = 0; this.held = null;
      return 'wave';
    }
    if (this.quiet <= COOL || !this.want.swipes) return null;
    const lately = this.line.slice(-LENGTH);
    while (lately.length < LENGTH) lately.unshift(null);
    // nothing to judge without a hand, or while it rests
    if (lately.every(h => h === null) || this.resting(lately)) { this.run = 0; return null; }
    const p = judge(lately), kind = p.indexOf(Math.max(...p.slice(1)), 1);
    this.run = p[kind] > SURE ? (kind === this.kind || this.run === 0 ? this.run + 1 : 1) : 0;
    this.kind = kind;
    if (this.run < HOLD) return null;
    this.quiet = 0; this.run = 0;
    if (kind >= 3 && this.want.waves) { this.held = { name: NAMES[kind]!, left: 24 }; return null; }
    return NAMES[kind];
  }

  /** Saves work: no fingertip got anywhere in the last 0.8 seconds. */
  private resting(hands: (Hand | null)[]): boolean {
    const seen = hands.filter(h => h !== null);
    const size = apart(seen[0], 0, 9) || 1;
    return seen.length === hands.length && [0, 1].every(k => span(seen.map(h => h[12][k])) < size * 0.25);
  }

  private waving(): boolean {
    const seen = this.line.filter(h => h !== null);
    if (seen.length < WAVE.moments * 0.7) return false;
    const big = (h: Hand) => Math.max(apart(h, 0, 9), apart(h, 5, 17) * 1.2) || 1;
    const open = (h: Hand) => [[8, 6], [12, 10], [16, 14], [20, 18]].filter(([tip, joint]) => apart(h, tip, 0) > apart(h, joint, 0) * 1.08).length >= 3 && h[12][1] < h[0][1] - big(h) * 0.7;
    if (seen.filter(open).length < seen.length * WAVE.open) return false;
    const size = seen.map(big).sort((a, b) => a - b)[seen.length >> 1], tips = (k: number) => seen.map(h => (h[8][k] + h[12][k] + h[16][k] + h[20][k]) / 4 / size), x = tips(0);
    return swings(x, WAVE.least) >= WAVE.times && span(tips(1)) <= span(x) * WAVE.flat && span(seen.map(h => h[0][1] / size)) <= WAVE.still;
  }
}

/** Watches the head: up and down, or from side to side. Angles in degrees. */
export class Head {
  private line: { t: number; pitch: number; yaw: number }[] = [];
  private free = 0;

  see(t: number, face: { pitch: number; yaw: number } | null): Gesture | null {
    // a head that goes down is lost for a moment: that is no new beginning
    const last = this.line.at(-1);
    if (last && t - last.t > 800) this.line = [];
    if (!face) return null;
    this.line.push({ t, ...face });
    this.line = this.line.filter(p => t - p.t <= 2600 && p.t <= t);
    if (t < this.free || this.line.length < 6) return null;
    // one odd reading, as when a face is found again, is no movement
    const calm = (line: number[]) => line.map((v, i) => (i && i < line.length - 1 ? [line[i - 1], v, line[i + 1]].sort((a, b) => a - b)[1] : line[Math.min(Math.max(i, 1), line.length - 2)]));
    const pitch = calm(this.line.map(p => p.pitch)), yaw = calm(this.line.map(p => p.yaw));
    // only to the screen: whoever talks to somebody next to him also nods
    if (Math.abs([...yaw].sort((a, b) => a - b)[yaw.length >> 1]) > 25) return null;
    // yes, yes: a single nod happens all the time, also while reading
    const yes = swings(pitch, 5) >= 4 && span(pitch) > span(yaw) * 1.2, no = swings(yaw, 9) >= 3 && span(yaw) > span(pitch) * 1.5;
    if (!yes && !no) return null;
    this.free = t + 2000; this.line = [];
    return yes ? 'nod' : 'shake_head';
  }
}

/** The angles of a head, out of MediaPipe's 4 by 4 matrix (column after column). */
export const angles = (m: ArrayLike<number>) => ({ pitch: Math.atan2(m[6], m[10]) * 180 / Math.PI, yaw: Math.atan2(-m[2], Math.hypot(m[6], m[10])) * 180 / Math.PI });
