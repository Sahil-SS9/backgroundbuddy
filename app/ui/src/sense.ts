// The hidden page that looks at sharp sounds and at the camera. shell.rs opens it only while he has
// switched one of them on, and closes it again. Pictures and sounds never leave it: all it says is
// how much a sound is like others, and which gesture it saw.
// Everything it needs comes from the folder `senses` next to the app;
// it can reach nothing else (see the policy in build.mjs).
import { AudioClassifier, FilesetResolver } from '@mediapipe/tasks-audio';
import { FaceLandmarker, FilesetResolver as Vision, HandLandmarker } from '@mediapipe/tasks-vision';
import { Hand, Hands, Head, angles } from './gestures';

const say = (what: Record<string, unknown>) => (window as unknown as { ipc?: { postMessage(t: string): void } }).ipc?.postMessage(JSON.stringify(what));
const trouble = (e: unknown) => say({ do: 'senseless', why: String(e).slice(0, 200) });

let ears: Promise<AudioClassifier> | null = null;
const listen = () => (ears ??= (async () => AudioClassifier.createFromOptions(await FilesetResolver.forAudioTasks('/senses'), {
  baseOptions: { modelAssetPath: '/senses/yamnet.tflite' }, maxResults: -1
}))());

const floats = (text: string) => {
  const raw = atob(text), bytes = new Uint8Array(raw.length);
  for (let i = 0; i < raw.length; i++) bytes[i] = raw.charCodeAt(i);
  return new Float32Array(bytes.buffer);
};

/** `text`: 0.975 s of sound at 16 kHz. Answers how much it is like each of the 521 kinds. */
async function sound(id: number, text: string) {
  const scores: number[] = new Array(521).fill(0);
  for (const c of (await listen()).classify(floats(text), 16000)[0]?.classifications[0]?.categories ?? []) scores[c.index] = Math.round(c.score * 1e4) / 1e4;
  say({ do: 'heard', id, scores });
  return scores;
}

// ---------------------------------------------------------------------- the camera

interface Wanted { swipes: boolean; waves: boolean; face: boolean }
/** Goes up when the camera starts or stops, so that an older one knows that it is over. */
let turn = 0;
let eyes: { hands?: HandLandmarker; face?: FaceLandmarker; with: string } | null = null;

/** The graphics card is quicker; where it cannot do it, the processor can. */
async function open(want: Wanted, delegate: 'GPU' | 'CPU') {
  const files = await Vision.forVisionTasks('/senses'), base = (modelAssetPath: string) => ({ baseOptions: { modelAssetPath, delegate }, runningMode: 'VIDEO' as const });
  return {
    hands: want.swipes || want.waves ? await HandLandmarker.createFromOptions(files, { ...base('/senses/hand.task'), numHands: 1 }) : undefined,
    face: want.face ? await FaceLandmarker.createFromOptions(files, { ...base('/senses/face.task'), outputFacialTransformationMatrixes: true }) : undefined,
    with: delegate === 'GPU' ? 'the graphics card' : 'the processor'
  };
}

/** Not every graphics card is quicker than the processor, and some are only pretended. */
async function quicker(want: Wanted) {
  const blank = new OffscreenCanvas(320, 240);
  blank.getContext('2d')?.fillRect(0, 0, 320, 240);
  const tried: { eyes: NonNullable<typeof eyes>; ms: number }[] = [];
  let why: unknown;
  for (const delegate of ['GPU', 'CPU'] as const) {
    try {
      const it = await open(want, delegate), look = (t: number) => { it.hands?.detectForVideo(blank, t); it.face?.detectForVideo(blank, t); };
      look(1); look(2); // the first ones take longer
      const began = performance.now();
      look(3); look(4); look(5);
      const ms = (performance.now() - began) / 3;
      tried.push({ eyes: it, ms });
      if (ms < 14) break; // quick enough
    } catch (e) { why = e; }
  }
  if (!tried.length) throw why;
  tried.sort((a, b) => a.ms - b.ms);
  for (const { eyes: slow } of tried.slice(1)) { slow.hands?.close(); slow.face?.close(); }
  return tried[0].eyes;
}

function closeEyes() { eyes?.hands?.close(); eyes?.face?.close(); eyes = null; }

declare class MediaStreamTrackProcessor { constructor(init: { track: MediaStreamTrack; maxBufferSize?: number }); readable: ReadableStream<VideoFrame> }

async function watch(want: Wanted) {
  const me = ++turn, asked = performance.now();
  let stream: MediaStream | null = null;
  try {
    // 4 by 3, as in the videos that the swipes were learned from
    stream = await navigator.mediaDevices.getUserMedia({ audio: false, video: { width: { ideal: 640 }, height: { ideal: 480 }, frameRate: { ideal: 30 } } });
    if (me !== turn) return;
    closeEyes();
    eyes = await quicker(want);
    if (me !== turn || !eyes) return;
    const track = stream.getVideoTracks()[0], hands = new Hands(want), head = new Head();
    // not a <video>: a page that nobody sees gets no pictures from one
    const reader = new MediaStreamTrackProcessor({ track, maxBufferSize: 1 }).readable.getReader();
    const small = new OffscreenCanvas(32, 24).getContext('2d', { willReadFrequently: true })!;
    say({ do: 'watching', ms: Math.round(performance.now() - asked), with: eyes.with });
    let old: Uint8ClampedArray | null = null, awake = 0, count = 0, spent = 0, first = 0, told = false;
    while (me === turn) {
      const { value: frame, done } = await reader.read();
      if (done || !frame) break;
      try {
        // MediaPipe's own clock must only ever go forward
        const t = Math.round(frame.timestamp / 1000) + 10;
        first ||= t;
        // nothing moves, nothing to do: a small grey picture is enough to know that
        small.drawImage(frame, 0, 0, 32, 24);
        const now = small.getImageData(0, 0, 32, 24).data;
        let changed = 0;
        if (old) for (let i = 1; i < now.length; i += 4) if (Math.abs(now[i] - old[i]) > 14) changed++;
        old = now;
        if (changed >= 6) awake = t + 1500;
        if (t > awake) { hands.see(t, null); continue; }
        const began = performance.now(), wide = frame.displayWidth / frame.displayHeight;
        let saw = null;
        if (eyes.hands) {
          const found = eyes.hands.detectForVideo(frame, t).landmarks[0];
          saw = hands.see(t, found ? (found.map(p => [p.x * wide, p.y]) as Hand) : null);
        }
        if (eyes.face) {
          const m = eyes.face.detectForVideo(frame, t).facialTransformationMatrixes[0]?.data;
          saw = head.see(t, m ? angles(m) : null) ?? saw;
        }
        spent += performance.now() - began; count++;
        if (saw) say({ do: 'gesture', kind: saw });
        if (!told && count === 90) { told = true; say({ do: 'seeing', with: eyes.with, ms: Math.round(spent / count), wide: frame.displayWidth, high: frame.displayHeight }); }
      } finally { frame.close(); }
    }
    if (me === turn) throw new Error('the camera has stopped');
  } catch (e) {
    if (me === turn) { turn++; say({ do: 'blind', why: `${(e as Error)?.name ?? ''} ${(e as Error)?.message ?? e}`.trim().slice(0, 200) }); }
  } finally {
    stream?.getTracks().forEach(t => t.stop());
    if (me === turn) closeEyes();
  }
}

Object.assign(window, {
  sense: {
    /** Looks for these from now on. Neither: the camera is let go, and its light goes out. */
    see: (swipes: boolean, waves: boolean, face: boolean) => { if (swipes || waves || face) void watch({ swipes, waves, face }); else { turn++; closeEyes(); } },
    /** Loads what is needed before the first sound comes. */
    hear: () => void listen().then(() => say({ do: 'hearing' }), trouble),
    sound: (id: number, text: string) => sound(id, text).catch(trouble)
  }
});
setTimeout(() => say({ do: 'ready', offset: 0 }));
