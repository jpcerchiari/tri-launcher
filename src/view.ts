/**
 * Visão em primeira pessoa de um terreno de blocos, para mostrar o efeito das
 * opções de vídeo. Cada coluna da imagem percorre o terreno a partir da câmera.
 */
import { noise, random } from "./scene";

export interface ViewRequest {
  width: number;
  height: number;
  /** Campo de visão vertical, em graus. */
  fov: number;
  /** Distância de renderização, em chunks. */
  chunks: number;
}

const SIZE = 640;
const HALF = SIZE / 2;
const SEED = 20;
const SEA = 2;
/** Blocos por chunk; menos que os 16 do jogo, para caber no terreno. */
const CHUNK = 9;

const [GRASS, SAND, WATER, LEAF, SNOW, STONE] = [1, 2, 3, 4, 5, 6];
const colors: Record<number, [number, number, number]> = {
  [GRASS]: [104, 176, 74],
  [SAND]: [222, 200, 140],
  [WATER]: [52, 118, 190],
  [LEAF]: [44, 112, 56],
  [SNOW]: [238, 246, 252],
  [STONE]: [126, 130, 138],
};
const DIRT: [number, number, number] = [122, 86, 58];
const HORIZON: [number, number, number] = [186, 216, 240];
const ZENITH: [number, number, number] = [78, 142, 222];

const heights = new Float32Array(SIZE * SIZE);
const kinds = new Uint8Array(SIZE * SIZE);

function ground(x: number, z: number) {
  const [dx, dz] = [x - HALF, z - HALF];
  const far = Math.min(1, Math.hypot(dx, dz) / 260);
  const plain = noise(x / 17, z / 17, SEED) * 8 + noise(x / 6, z / 6, SEED + 1) * 2 - 1;
  // As montanhas ficam longe: só aparecem com a distância maior.
  const peaks = noise(x / 48, z / 48, SEED + 2) ** 2 * 130 * far ** 1.4;
  return Math.max(SEA, Math.floor(plain + peaks));
}

/** Calcula o terreno aos poucos, conforme o olhar chega nele. */
function cell(x: number, z: number) {
  const index = z * SIZE + x;
  if (kinds[index]) return index;
  let top = ground(x, z);
  let kind =
    top <= SEA ? WATER : top <= SEA + 1 ? SAND : top > 58 ? SNOW : top > 38 ? STONE : GRASS;
  for (let tz = -1; tz <= 1; tz++) {
    for (let tx = -1; tx <= 1; tx++) {
      if (random(x + tx, z + tz, SEED + 7) < 0.988) continue;
      const base = ground(x + tx, z + tz);
      if (base <= SEA + 1 || base > 34 || Math.hypot(x - HALF, z - HALF) < 20) continue;
      top = Math.max(top, base + (tx || tz ? 4 : 6));
      kind = LEAF;
    }
  }
  heights[index] = top;
  kinds[index] = kind!;
  return index;
}

/** Um pixel inteiro de uma vez: a ordem dos bytes é a dos processadores x86 e ARM. */
const pack = (r: number, g: number, b: number) =>
  (0xff000000 | (Math.min(255, b) << 16) | (Math.min(255, g) << 8) | Math.min(255, r)) >>> 0;

export function drawView(pixels: Uint8ClampedArray, { width, height, fov, chunks }: ViewRequest) {
  const out = new Uint32Array(pixels.buffer);
  const focal = height / 2 / Math.tan((fov * Math.PI) / 360);
  const horizon = height * 0.46;
  const reach = chunks * CHUNK;
  const camera = ground(HALF, HALF) + 7.5;
  const [px, pz] = [HALF + 0.5, HALF + 0.5];

  const paint = (
    x: number,
    from: number,
    to: number,
    [r, g, b]: [number, number, number],
    light: number,
    fog: number,
  ) => {
    const color = pack(
      r * light + (HORIZON[0] - r * light) * fog,
      g * light + (HORIZON[1] - g * light) * fog,
      b * light + (HORIZON[2] - b * light) * fog,
    );
    for (let at = from * width + x, end = to * width + x; at < end; at += width) out[at] = color;
  };

  for (let y = 0; y < height; y++) {
    const t = Math.max(0, Math.min(1, (horizon - y) / (focal * 0.9)));
    const line = ZENITH.map((zenith, i) => HORIZON[i]! + (zenith - HORIZON[i]!) * t);
    out.fill(pack(line[0]!, line[1]!, line[2]!), y * width, (y + 1) * width);
  }
  // O sol, quadrado como no jogo.
  const sun = [width / 2 + focal * 0.42, horizon - focal * 0.34, focal * 0.055] as const;
  for (let x = Math.max(0, Math.round(sun[0] - sun[2])); x < Math.min(width, sun[0] + sun[2]); x++)
    paint(
      x,
      Math.max(0, Math.round(sun[1] - sun[2])),
      Math.max(0, Math.round(sun[1] + sun[2])),
      [255, 250, 214],
      1,
      0,
    );

  for (let column = 0; column < width; column++) {
    // Sem normalizar, a distância já sai medida na direção do olhar.
    const side = (column + 0.5 - width / 2) / focal;
    const [dx, dz] = [0.6 + side * 0.8, -0.8 + side * 0.6];
    let [x, z] = [Math.floor(px), Math.floor(pz)];
    const [stepX, stepZ] = [Math.sign(dx), Math.sign(dz)];
    const [deltaX, deltaZ] = [Math.abs(1 / dx), Math.abs(1 / dz)];
    let nextX = (stepX > 0 ? x + 1 - px : px - x) * deltaX;
    let nextZ = (stepZ > 0 ? z + 1 - pz : pz - z) * deltaZ;
    let bottom = height;
    let near = 0.05;
    let crossedX = false;
    while (near < reach && bottom > 0 && x >= 0 && z >= 0 && x < SIZE && z < SIZE) {
      const far = Math.min(nextX, nextZ);
      const index = cell(x, z);
      const top = heights[index]!;
      const kind = kinds[index]!;
      const fog = Math.min(1, Math.max(0, near / reach - 0.62) / 0.36) ** 1.5;
      // De longe, a variação entre blocos viraria chiado.
      const grain = 1 + (random(x, z, SEED + 3) - 0.5) * 0.2 * Math.min(1, 40 / near);
      const rowOf = (level: number, distance: number) =>
        Math.round(horizon - ((level - camera) * focal) / distance);

      // A face do lado, um bloco de cada vez.
      const light = (crossedX ? 0.62 : 0.8) * grain;
      let row = Math.max(0, rowOf(top, near));
      for (let level = 1; row < bottom; level++) {
        const last = focal / near < 1.5 || level > 40;
        const end = last ? bottom : Math.min(bottom, rowOf(top - level, near));
        const color =
          kind === GRASS && level > 1 ? (level > 4 ? colors[STONE]! : DIRT) : colors[kind]!;
        if (end > row) paint(column, row, end, color, light * (level % 2 ? 1 : 0.93), fog);
        row = Math.max(row, end);
        if (last) break;
      }
      bottom = Math.min(bottom, Math.max(0, rowOf(top, near)));
      if (top < camera) {
        const back = Math.max(0, rowOf(top, far));
        if (back < bottom) {
          paint(
            column,
            back,
            bottom,
            colors[kind]!,
            kind === WATER ? 0.96 + grain * 0.04 : grain,
            fog,
          );
          bottom = back;
        }
      }

      near = far;
      crossedX = nextX < nextZ;
      if (crossedX) {
        nextX += deltaX;
        x += stepX;
      } else {
        nextZ += deltaZ;
        z += stepZ;
      }
    }
  }
}
