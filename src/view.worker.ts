import { type ViewRequest, drawView } from "./view";

addEventListener("message", ({ data }: MessageEvent<ViewRequest>) => {
  const image = new ImageData(data.width, data.height);
  drawView(image.data, data);
  postMessage(image, { transfer: [image.data.buffer] });
});
