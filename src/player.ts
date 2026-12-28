/**
 * Boneco do jogo em 3D. A projeção é ortográfica, então cada face vira um
 * paralelogramo e o canvas 2D basta, sem WebGL.
 */

type Vec = [number, number, number];
type Move = (point: Vec) => Vec;
type Image2D = HTMLImageElement | HTMLCanvasElement;

interface Box {
  uv: [number, number];
  /** Largura, altura e profundidade na textura. */
  size: Vec;
  /** Canto inferior, à esquerda de quem olha e atrás. */
  at: Vec;
  grow: number;
}

interface Part {
  boxes: Box[];
  pivot: Vec;
  /** Inclinação de descanso. */
  tilt: number;
}

export interface Model {
  skin: HTMLCanvasElement[];
  cape: HTMLCanvasElement[] | null;
  parts: Part[];
}

export interface Pose {
  yaw: number;
  pitch: number;
  headYaw: number;
  headPitch: number;
}

const SHADES = 12;

function canvas(width: number, height: number) {
  const element = document.createElement("canvas");
  element.width = width;
  element.height = height;
  return element;
}

/** Cópias da textura, da mais escura à mais clara, uma por nível de luz. */
function shades(image: Image2D) {
  return Array.from({ length: SHADES + 1 }, (_, level) => {
    const copy = canvas(image.width, image.height);
    const context = copy.getContext("2d")!;
    context.drawImage(image, 0, 0);
    context.globalCompositeOperation = "source-atop";
    context.fillStyle = `rgb(6 8 20 / ${(1 - level / SHADES) * 0.7})`;
    context.fillRect(0, 0, copy.width, copy.height);
    return copy;
  });
}

/** Rosto da skin em 8x8, com o chapéu. */
export function drawFace(context: CanvasRenderingContext2D, image: Image2D) {
  const skin = modernize(image);
  context.imageSmoothingEnabled = false;
  context.clearRect(0, 0, 8, 8);
  for (const x of [8, 40]) context.drawImage(skin, x, 8, 8, 8, 0, 0, 8, 8);
}

/** Skins antigas, de 64x32, não têm o lado esquerdo: ele é o direito espelhado. */
function modernize(image: Image2D) {
  if (image.height >= image.width) return image;
  const skin = canvas(64, 64);
  const context = skin.getContext("2d")!;
  context.imageSmoothingEnabled = false;
  context.drawImage(image, 0, 0, 64, 32);
  // O chapéu sem nenhuma transparência é só fundo, não um chapéu.
  const hat = context.getImageData(32, 0, 32, 16).data;
  if (hat.every((value, index) => index % 4 !== 3 || value === 255)) {
    context.clearRect(32, 0, 32, 16);
  }
  for (const [from, to] of [
    [0, 16],
    [40, 32],
  ] as const) {
    // Cada linha: origem, destino e largura de uma face no membro de 4x12x4.
    for (const [source, target, y, height] of [
      [4, 4, 0, 4],
      [8, 8, 0, 4],
      [0, 8, 4, 12],
      [4, 4, 4, 12],
      [8, 0, 4, 12],
      [12, 12, 4, 12],
    ] as const) {
      context.save();
      context.translate(to + target + 4, 48 + y);
      context.scale(-1, 1);
      context.drawImage(image, from + source, 16 + y, 4, height, 0, 0, 4, height);
      context.restore();
    }
  }
  return skin;
}

export function createModel(skin: Image2D, cape: Image2D | null, slim: boolean): Model {
  const arm = slim ? 3 : 4;
  const part = (
    size: Vec,
    at: Vec,
    pivot: Vec,
    tilt: number,
    inner: [number, number],
    outer: [number, number],
    grow = 0.25,
  ): Part => ({
    pivot,
    tilt,
    boxes: [
      { uv: inner, size, at, grow: 0 },
      { uv: outer, size, at, grow },
    ],
  });
  return {
    skin: shades(modernize(skin)),
    cape: cape && shades(cape),
    parts: [
      part([8, 8, 8], [-4, 24, -4], [0, 24, 0], 0, [0, 0], [32, 0], 0.5),
      part([8, 12, 4], [-4, 12, -2], [0, 24, 0], 0, [16, 16], [16, 32]),
      part([arm, 12, 4], [-4 - arm, 12, -2], [-5, 22, 0], 0.1, [40, 16], [40, 32]),
      part([arm, 12, 4], [4, 12, -2], [5, 22, 0], -0.1, [32, 48], [48, 48]),
      part([4, 12, 4], [-4, 0, -2], [-2, 12, 0], -0.06, [0, 16], [0, 32]),
      part([4, 12, 4], [0, 0, -2], [2, 12, 0], 0.06, [16, 48], [0, 48]),
    ],
  };
}

/** Gira em torno do eixo vertical e depois do horizontal, passando por `pivot`. */
function turn(yaw: number, pitch: number, [px, py, pz]: Vec): Move {
  const [cy, sy, cp, sp] = [Math.cos(yaw), Math.sin(yaw), Math.cos(pitch), Math.sin(pitch)];
  return ([x, y, z]) => {
    const [dx, dy, dz] = [x - px, y - py, z - pz];
    const side = dx * cy + dz * sy;
    const depth = dz * cy - dx * sy;
    return [side + px, dy * cp - depth * sp + py, dy * sp + depth * cp + pz];
  };
}

/** A cabeça olha para cima e para baixo no próprio eixo, já virada. */
function look(yaw: number, pitch: number, pivot: Vec): Move {
  const [first, second] = [turn(0, pitch, pivot), turn(yaw, 0, pivot)];
  return (point) => second(first(point));
}

const CENTER: Vec = [0, 16, 0];

/** Onde a cabeça aparece, em pixels do boneco a partir do centro. */
export function headOffset({ yaw, pitch }: Pose, scale: number) {
  const [x, y] = turn(yaw, pitch, CENTER)([0, 28, 0]);
  return { x: x * scale, y: (CENTER[1] - y) * scale };
}

export function drawPlayer(
  context: CanvasRenderingContext2D,
  width: number,
  height: number,
  scale: number,
  model: Model,
  pose: Pose,
) {
  const base = context.getTransform();
  const body = turn(pose.yaw, pose.pitch, CENTER);
  context.clearRect(0, 0, width, height);
  context.imageSmoothingEnabled = false;

  const box = (
    textures: HTMLCanvasElement[],
    { uv, size, at, grow }: Box,
    move: Move,
    side: 1 | -1,
  ) => {
    const [w, h, d] = size;
    const [u, v] = uv;
    const [x0, y0, z0] = [at[0] - grow, at[1] - grow, at[2] - grow];
    const [x1, y1, z1] = [at[0] + w + grow, at[1] + h + grow, at[2] + d + grow];
    // Textura (u, v, largura, altura) e os cantos: origem, fim de u e fim de v.
    // O último número é -1 na face de baixo, que o jogo guarda espelhada.
    const faces: [number, number, number, number, Vec, Vec, Vec, 1 | -1][] = [
      [u + d, v + d, w, h, [x0, y1, z1], [x1, y1, z1], [x0, y0, z1], 1],
      [u + 2 * d + w, v + d, w, h, [x1, y1, z0], [x0, y1, z0], [x1, y0, z0], 1],
      [u, v + d, d, h, [x0, y1, z0], [x0, y1, z1], [x0, y0, z0], 1],
      [u + d + w, v + d, d, h, [x1, y1, z1], [x1, y1, z0], [x1, y0, z1], 1],
      [u + d, v, w, d, [x0, y1, z0], [x1, y1, z0], [x0, y1, z1], 1],
      [u + d + w, v, w, d, [x0, y0, z0], [x1, y0, z0], [x0, y0, z1], -1],
    ];
    for (const [tu, tv, tw, th, from, right, down, flip] of faces) {
      const [o, a, b] = [move(from), move(right), move(down)];
      const [ax, ay, az] = [a[0] - o[0], a[1] - o[1], a[2] - o[2]];
      const [bx, by, bz] = [b[0] - o[0], b[1] - o[1], b[2] - o[2]];
      // Normal da face, para fora do bloco.
      const nz = (ay * bx - ax * by) * flip;
      if (nz * side <= 1e-3) continue;
      const nx = (az * by - ay * bz) * flip;
      const ny = (ax * bz - az * bx) * flip;
      const light = ((-0.35 * nx + 0.6 * ny + 0.72 * nz) * side) / Math.hypot(nx, ny, nz);
      const level = Math.round((0.42 + 0.58 * Math.max(0, light)) * SHADES);
      context.setTransform(base);
      context.transform(
        (ax * scale) / tw,
        (-ay * scale) / tw,
        (bx * scale) / th,
        (-by * scale) / th,
        width / 2 + o[0] * scale,
        height / 2 + (CENTER[1] - o[1]) * scale,
      );
      // A pequena sobra cobre as emendas entre as faces.
      const bleed = 0.35 / scale;
      context.drawImage(
        textures[Math.min(SHADES, level)]!,
        tu,
        tv,
        tw,
        th,
        -bleed,
        -bleed,
        tw + 2 * bleed,
        th + 2 * bleed,
      );
    }
  };

  const [head, ...others] = model.parts as [Part, ...Part[]];
  const layers = others
    .map((part) => {
      const rest = turn(0, part.tilt, part.pivot);
      const { at, size } = part.boxes[0]!;
      const center = body([at[0] + size[0] / 2, at[1] + size[1] / 2, 0]);
      return { part, depth: center[2], move: (point: Vec) => body(rest(point)) };
    })
    .sort((a, b) => a.depth - b.depth);
  const drawPart = ({ boxes: [inner, outer] }: Part, move: Move) => {
    box(model.skin, outer!, move, -1);
    box(model.skin, inner!, move, 1);
    box(model.skin, outer!, move, 1);
  };
  const drawHead = () => {
    const gaze = look(pose.headYaw, pose.headPitch, head.pivot);
    drawPart(head, (point) => body(gaze(point)));
  };
  const drawCape = () => {
    if (!model.cape) return;
    // Presa nos ombros, virada para trás e um pouco afastada das pernas.
    const swing = turn(0, 0.16, [0, 24, -2.3]);
    const move: Move = ([x, y, z]) => body(swing([-x, y, -2.3 - z]));
    box(model.cape, { uv: [0, 0], size: [10, 16, 1], at: [-5, 8, 0], grow: 0 }, move, 1);
  };

  const above = pose.pitch > 0;
  const facing = Math.cos(pose.yaw) > 0;
  if (!above) drawHead();
  if (facing) drawCape();
  for (const { part, move } of layers) drawPart(part, move);
  if (!facing) drawCape();
  if (above) drawHead();
  context.setTransform(base);
}

const MYSTERY = [
  "..####..",
  ".##..##.",
  ".....##.",
  "....##..",
  "...##...",
  "........",
  "...##...",
  "........",
];
const FACE = [
  "........",
  "........",
  "........",
  "........",
  ".WB..BW.",
  "........",
  "..MMMM..",
  "........",
];

function paint(
  colors: Record<"head" | "body" | "arms" | "legs", string>,
  face: string[],
  ink: Record<string, string>,
) {
  const skin = canvas(64, 64);
  const context = skin.getContext("2d")!;
  for (const [color, x, y, width, height] of [
    [colors.head, 0, 0, 32, 16],
    [colors.body, 16, 16, 24, 16],
    [colors.arms, 40, 16, 16, 16],
    [colors.arms, 32, 48, 16, 16],
    [colors.legs, 0, 16, 16, 16],
    [colors.legs, 16, 48, 16, 16],
  ] as const) {
    context.fillStyle = color;
    context.fillRect(x, y, width, height);
    for (let i = 0; i < width * height; i++) {
      // Granulado fixo, para não ficar liso.
      const grain = (Math.imul(i + x * 7 + y, 2654435761) >>> 24) / 255;
      context.fillStyle = `rgb(255 255 255 / ${grain * 0.07})`;
      context.fillRect(x + (i % width), y + Math.floor(i / width), 1, 1);
    }
  }
  face.forEach((line, y) =>
    [...line].forEach((key, x) => {
      if (!ink[key]) return;
      context.fillStyle = ink[key];
      context.fillRect(8 + x, 8 + y, 1, 1);
    }),
  );
  return skin;
}

/** Boneco de quando não há conta. */
export const mysteryModel = () =>
  createModel(
    paint({ head: "#76839a", body: "#59657a", arms: "#677389", legs: "#485266" }, MYSTERY, {
      "#": "#ffffff",
    }),
    null,
    false,
  );

/** Boneco de contas que ainda não escolheram uma skin. */
export const plainModel = (cape: Image2D | null = null) =>
  createModel(
    paint({ head: "#c98f6b", body: "#2f7d6d", arms: "#c98f6b", legs: "#3a4163" }, FACE, {
      W: "#ffffff",
      B: "#2b4a8a",
      M: "#8a5443",
    }),
    cape,
    false,
  );
