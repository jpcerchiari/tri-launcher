import { AnimatePresence } from "motion/react";
import * as m from "motion/react-m";
import { useEffect, useRef } from "react";
import { type BiomeName, drawScene, hash } from "./scene";

/** Paisagem decorativa que ocupa todo o elemento pai. */
export function Scene(props: { biome: BiomeName; seed: string; tile: number }) {
  const { biome, tile } = props;
  const seed = hash(props.seed);
  const ref = useRef<HTMLCanvasElement>(null);

  useEffect(() => {
    const canvas = ref.current;
    if (!canvas || typeof ResizeObserver === "undefined") return;
    let timer = 0;
    const draw = () => {
      const { clientWidth: width, clientHeight: height } = canvas;
      const context = canvas.getContext("2d");
      if (!context || !width || !height) return;
      // Mais que isso não aparece e custaria RAM em telas de alta densidade.
      const ratio = Math.min(1.5, window.devicePixelRatio);
      canvas.width = width * ratio;
      canvas.height = height * ratio;
      context.scale(ratio, ratio);
      drawScene(context, width, height, { biome, seed, tile });
    };
    let first = true;
    const observer = new ResizeObserver(() => {
      clearTimeout(timer);
      if (first) draw();
      else timer = window.setTimeout(draw, 120);
      first = false;
    });
    observer.observe(canvas);
    return () => {
      clearTimeout(timer);
      observer.disconnect();
    };
  }, [biome, seed, tile]);

  return <canvas ref={ref} aria-hidden="true" className="absolute inset-0 size-full" />;
}

/** Paisagem que dá lugar à próxima com uma transição. */
export function Backdrop(props: { biome: BiomeName; seed: string; tile: number }) {
  return (
    <AnimatePresence initial={false}>
      <m.div
        key={props.seed}
        className="absolute inset-0"
        initial={{ opacity: 0, scale: 1.04 }}
        animate={{ opacity: 1, scale: 1 }}
        exit={{ opacity: 0 }}
        transition={{ duration: 0.35, ease: "easeOut" }}
      >
        <Scene {...props} />
      </m.div>
    </AnimatePresence>
  );
}
