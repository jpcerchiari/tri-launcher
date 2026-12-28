import type { SceneRequest } from "./paint";
import { drawScene } from "./scene";

addEventListener("message", ({ data }: MessageEvent<SceneRequest & { id: number }>) => {
  const { id, width, height, ratio, ...scene } = data;
  const canvas = new OffscreenCanvas(width * ratio, height * ratio);
  const context = canvas.getContext("2d")!;
  context.scale(ratio, ratio);
  drawScene(context, width, height, scene);
  const bitmap = canvas.transferToImageBitmap();
  postMessage({ id, bitmap }, { transfer: [bitmap] });
});
