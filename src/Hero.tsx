import type { ReactNode } from "react";
import { Backdrop } from "./Scene";
import type { BiomeName } from "./scene";

/** Paisagem no topo da página, que se desfaz no fundo dela. */
export function Hero(props: {
  biome: BiomeName;
  seed: string;
  title: string;
  detail: ReactNode;
  children: ReactNode;
}) {
  return (
    <section className="on-dark relative -mx-8 -mt-8 mb-8 flex min-h-84 flex-col justify-end overflow-hidden px-8 pb-7">
      <Backdrop biome={props.biome} seed={props.seed} tile={22} />
      <div className="absolute inset-0 bg-linear-to-t from-[#07090c]/95 via-[#07090c]/35 to-transparent" />
      <HeroText title={props.title} detail={props.detail} />
      <div className="relative mt-6 flex flex-wrap items-center gap-3">{props.children}</div>
    </section>
  );
}

export function HeroText({ title, detail }: { title: string; detail: ReactNode }) {
  return (
    <div className="relative max-w-2xl text-white">
      <h1 className="line-clamp-2 pb-1 text-3xl leading-[1.08] sm:text-5xl text-balance break-words">
        {title}
      </h1>
      <div className="mt-3 text-[15px] font-medium text-white/80 tabular-nums">{detail}</div>
    </div>
  );
}

export function ProgressBar({ value }: { value: number }) {
  return (
    <div
      role="progressbar"
      aria-valuenow={Math.round(value * 100)}
      aria-valuemin={0}
      aria-valuemax={100}
      className="h-1.5 w-72 max-w-full overflow-hidden rounded-full bg-white/20"
    >
      <div
        className="h-full origin-left bg-accent transition-transform duration-200"
        style={{ transform: `scaleX(${Math.min(1, value)})` }}
      />
    </div>
  );
}
