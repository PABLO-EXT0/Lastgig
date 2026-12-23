import { useEffect, useLayoutEffect, useRef, useState, type RefObject } from "react";

export function useSize(ref: RefObject<HTMLElement | null>): [number, number] {
  const [size, setSize] = useState<[number, number]>([0, 0]);
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const read = () => setSize((s) => (s[0] === el.offsetWidth && s[1] === el.offsetHeight ? s : [el.offsetWidth, el.offsetHeight]));
    read();
    const watch = new ResizeObserver(read);
    watch.observe(el);
    return () => watch.disconnect();
  }, [ref]);
  return size;
}

/** Calls `frame(seconds, step)` on every screen frame. With reduced motion, time stands still. */
export function useFrame(frame: (t: number, dt: number) => void) {
  const latest = useRef(frame);
  useLayoutEffect(() => {
    latest.current = frame;
  });
  useEffect(() => {
    const still = matchMedia("(prefers-reduced-motion: reduce)");
    let last = 0;
    let id = requestAnimationFrame(function loop(ms) {
      const dt = still.matches ? 0 : Math.min(0.1, (ms - last) / 1000) || 0;
      last = ms;
      latest.current(still.matches ? 0 : ms / 1000, dt);
      id = requestAnimationFrame(loop);
    });
    return () => cancelAnimationFrame(id);
  }, []);
}
