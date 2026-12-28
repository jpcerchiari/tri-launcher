import type { BiomeName } from "./scene";

export interface SceneRequest {
  width: number;
  height: number;
  ratio: number;
  biome: BiomeName;
  seed: number;
  tile: number;
}

/**
 * O desenho cria muitos objetos temporários. Em um worker que é encerrado ao
 * ficar ocioso, essa memória volta logo para o sistema e a interface não trava.
 */
const IDLE_MS = 200;

type Waiting = { resolve: (bitmap: ImageBitmap) => void; reject: (reason: Error) => void };

let worker: Worker | null = null;
let idle = 0;
let last = 0;
const waiting = new Map<number, Waiting>();

function start() {
  const started = new Worker(new URL("./scene.worker.ts", import.meta.url), { type: "module" });
  started.onmessage = ({ data }: MessageEvent<{ id: number; bitmap: ImageBitmap }>) => {
    waiting.get(data.id)?.resolve(data.bitmap);
    waiting.delete(data.id);
    if (!waiting.size) idle = window.setTimeout(stop, IDLE_MS);
  };
  started.onerror = (event) => {
    for (const { reject } of waiting.values()) reject(new Error(event.message));
    waiting.clear();
    stop();
  };
  return started;
}

function stop() {
  worker?.terminate();
  worker = null;
}

export function paintScene(request: SceneRequest) {
  clearTimeout(idle);
  worker ??= start();
  const id = ++last;
  worker.postMessage({ id, ...request });
  return new Promise<ImageBitmap>((resolve, reject) => waiting.set(id, { resolve, reject }));
}
