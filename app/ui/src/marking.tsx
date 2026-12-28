// Marking a part of the screen: drag over it. The rest gets darker.
import { motion } from 'motion/react';
import { PointerEvent, useEffect, useRef, useState } from 'react';
import { useApp } from './model';

type Box = [x: number, y: number, width: number, height: number];

/** `onPart` gets the corners as shares of the sheet. `example` marks something by itself. */
export function Marking({ onPart, example }: { onPart?: (part: Box | null) => void; example?: () => Box | null }) {
  const s = useApp();
  const [box, setBox] = useState<Box | null>(null);
  const from = useRef<[number, number] | null>(null);
  const root = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!example) return;
    const id = setTimeout(() => {
      if (!from.current) setBox(example());
    }, 420);
    return () => clearTimeout(id);
  }, []);
  const at = (e: PointerEvent): [number, number] => {
    const r = root.current!.getBoundingClientRect();
    return [Math.min(Math.max(0, e.clientX - r.left), r.width), Math.min(Math.max(0, e.clientY - r.top), r.height)];
  };
  const mark = (e: PointerEvent) => {
    if (!from.current) return;
    const [x, y] = at(e);
    const [a, b] = from.current;
    setBox([Math.min(x, a), Math.min(y, b), Math.abs(x - a), Math.abs(y - b)]);
    const { width, height } = root.current!.getBoundingClientRect();
    onPart?.([a / width, b / height, x / width, y / height]);
  };
  const own = from.current !== null;
  return (
    <motion.div ref={root} className="marking" data-marked={box ? '' : undefined} initial={{ opacity: 0 }} animate={{ opacity: 1 }} exit={{ opacity: 0 }} transition={{ duration: 0.18 }}
      onPointerDown={e => {
        if (e.button !== 0) return;
        from.current = at(e);
        e.currentTarget.setPointerCapture(e.pointerId);
        mark(e);
      }}
      onPointerMove={e => { if (e.buttons) mark(e); }}
      onPointerUp={mark}>
      {box ? (
        <motion.div className="mark" initial={{ left: box[0], top: box[1], width: 0, height: 0 }} animate={{ left: box[0], top: box[1], width: box[2], height: box[3] }}
          transition={own || s.calm ? { duration: 0 } : { duration: 0.6, ease: [0.4, 0, 0.1, 1] }} />
      ) : null}
    </motion.div>
  );
}
