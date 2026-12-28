import { AnimatePresence } from "motion/react";
import * as m from "motion/react-m";
import { useEffect, useRef } from "react";
import { paintScene } from "./paint";
import { type BiomeName, hash } from "./scene";

/** Paisagem decorativa que ocupa todo o elemento pai. */
export function Scene(props: { biome: BiomeName; seed: string; tile: number }) {
  const { biome, tile } = props;
  const seed = hash(props.seed);
  const ref = useRef<HTMLCanvasElement>(null);

  useEffect(() => {
    const canvas = ref.current;
    if (!canvas || typeof ResizeObserver === "undefined") return;
    let timer = 0;
    let latest = 0;
    const draw = async () => {
      const { clientWidth: width, clientHeight: height } = canvas;
      if (!width || !height) return;
      // Mais que isso não aparece e custaria RAM em telas de alta densidade.
      const ratio = Math.min(1.5, window.devicePixelRatio);
      const turn = ++latest;
      const bitmap = await paintScene({ width, height, ratio, biome, seed, tile });
      if (turn === latest) {
        canvas.width = bitmap.width;
        canvas.height = bitmap.height;
        canvas.getContext("2d")?.drawImage(bitmap, 0, 0);
      }
      bitmap.close();
    };
    let first = true;
    const observer = new ResizeObserver(() => {
      clearTimeout(timer);
      timer = window.setTimeout(() => void draw().catch(console.error), first ? 0 : 120);
      first = false;
    });
    observer.observe(canvas);
    return () => {
      latest = -1;
      clearTimeout(timer);
      observer.disconnect();
    };
  }, [biome, seed, tile]);

  return <canvas ref={ref} aria-hidden="true" className="absolute inset-0 size-full" />;
}

/** Paisagem, ou o print escolhido no lugar dela. */
export function Picture(props: Parameters<typeof Scene>[0] & { image?: string }) {
  const { image, ...scene } = props;
  if (!image) return <Scene {...scene} />;
  return <img src={image} alt="" className="absolute inset-0 size-full object-cover" />;
}

/** Fundo que dá lugar ao próximo com uma transição. */
export function Backdrop(props: Parameters<typeof Picture>[0]) {
  return (
    <AnimatePresence initial={false}>
      <m.div
        key={props.image ?? props.seed}
        className="absolute inset-0"
        initial={{ opacity: 0, scale: 1.04 }}
        animate={{ opacity: 1, scale: 1 }}
        exit={{ opacity: 0 }}
        transition={{ duration: 0.35, ease: "easeOut" }}
      >
        <Picture {...props} />
        {/* Um print claro esconderia os textos; as paisagens já são escuras. */}
        {props.image && (
          <div className="absolute inset-0 bg-linear-to-r from-[#07090c]/70 to-[#07090c]/40" />
        )}
      </m.div>
    </AnimatePresence>
  );
}
