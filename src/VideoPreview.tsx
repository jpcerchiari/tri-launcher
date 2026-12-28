import { useEffect, useRef } from "react";
import type { ViewRequest } from "./view";

const [WIDTH, HEIGHT] = [480, 270];
/** A maior escala que cabe em uma tela de 1080 linhas. */
const AUTO_SCALE = 4;

/** O jogo como ele ficaria em uma tela de 1920 por 1080. */
export function VideoPreview(props: {
  fov: number;
  chunks: number;
  guiScale: number;
  fullscreen: boolean;
}) {
  const { fov, chunks } = props;
  const canvas = useRef<HTMLCanvasElement>(null);
  const ask = useRef<(request: ViewRequest) => void>(() => {});

  useEffect(() => {
    if (typeof Worker === "undefined") return;
    const worker = new Worker(new URL("./view.worker.ts", import.meta.url), { type: "module" });
    let busy = false;
    // Enquanto um quadro é desenhado, só o último pedido espera.
    let next: ViewRequest | null = null;
    const send = (request: ViewRequest) => {
      if (busy) next = request;
      else {
        busy = true;
        worker.postMessage(request);
      }
    };
    worker.onmessage = ({ data }: MessageEvent<ImageData>) => {
      busy = false;
      canvas.current?.getContext("2d")?.putImageData(data, 0, 0);
      if (next) send(next);
      next = null;
    };
    ask.current = send;
    return () => worker.terminate();
  }, []);

  useEffect(() => {
    ask.current({ width: WIDTH, height: HEIGHT, fov, chunks });
  }, [fov, chunks]);

  // A barra tem 182 por 22 pixels, vezes a escala.
  const unit = (100 * (props.guiScale || AUTO_SCALE)) / 1920;
  return (
    <div
      role="img"
      aria-label="Prévia das opções de vídeo"
      className="overflow-hidden rounded-xl border border-line bg-[#07090c]"
    >
      <div
        className={`grid transition-[grid-template-rows] duration-200 ${props.fullscreen ? "grid-rows-[0fr]" : "grid-rows-[1fr]"}`}
      >
        <div className="flex items-center justify-between overflow-hidden px-3 text-[11px] font-semibold text-white/75">
          <span className="py-1.5">Minecraft</span>
          <span className="flex gap-1.5">
            {[0, 1, 2].map((dot) => (
              <span key={dot} className="size-2 rounded-full bg-white/30" />
            ))}
          </span>
        </div>
      </div>
      <div className="relative aspect-video overflow-hidden">
        <canvas
          ref={canvas}
          width={WIDTH}
          height={HEIGHT}
          className="absolute inset-0 size-full [image-rendering:pixelated]"
        />
        <span
          className="absolute top-1/2 left-1/2 aspect-square -translate-1/2 bg-[linear-gradient(#fff,#fff)_center/100%_12%_no-repeat,linear-gradient(#fff,#fff)_center/12%_100%_no-repeat] opacity-80"
          style={{ width: `${9 * unit}%` }}
        />
        <Hotbar width={182 * unit} />
      </div>
    </div>
  );
}

const items = ["#8a6a45", "#7d828c", "#5fa84d", "#d9a441", "#a33b32", "", "#4b8fd0", "", "#e6e9ee"];

function Hotbar({ width }: { width: number }) {
  return (
    <svg
      viewBox="0 0 182 22"
      className="absolute bottom-0 left-1/2 -translate-x-1/2 transition-[width] duration-200"
      style={{ width: `${width}%` }}
    >
      <rect width="182" height="22" fill="#0b0d12" fillOpacity=".62" />
      {items.map((color, index) => (
        <g key={index} transform={`translate(${1 + index * 20} 1)`}>
          <rect
            x=".5"
            y=".5"
            width="19"
            height="19"
            fill="none"
            stroke="#fff"
            strokeOpacity=".22"
          />
          {color && (
            <g fill={color}>
              <path d="M10 3.5 16 6.8 10 10 4 6.8z" />
              <path d="M4 6.8 10 10v6.5L4 13.2z" filter="brightness(.6)" />
              <path d="M16 6.8 10 10v6.5l6-3.3z" filter="brightness(.8)" />
            </g>
          )}
        </g>
      ))}
      <rect x="0" y="0" width="22" height="22" fill="none" stroke="#fff" strokeWidth="2" />
    </svg>
  );
}
