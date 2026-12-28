/** Paisagens de blocos em perspectiva isométrica, desenhadas uma vez no canvas. */

type Rgb = readonly [number, number, number];

interface Biome {
  /** Do alto do céu até o horizonte. */
  sky: [string, string, string];
  fog: string;
  light: string;
  top: string;
  side: string;
  rock: string;
  peak?: string;
  water: string;
  leaf: string;
  trunk: string;
  plant: "tree" | "pine" | "pillar";
  density: number;
  stars?: boolean;
  /** O líquido emite luz. */
  lava?: boolean;
  /** Cor da interface enquanto este bioma está em destaque. */
  accent: string;
  label: string;
}

export const biomes = {
  floresta: {
    sky: ["#0b2a4a", "#2f8ba0", "#ffcf85"],
    fog: "#6fa3a0",
    light: "#ffd08c",
    top: "#58ad3c",
    side: "#5c3f2c",
    rock: "#68707c",
    water: "#1f86a6",
    leaf: "#2a8a40",
    trunk: "#3d2a1e",
    plant: "tree",
    density: 0.5,
    accent: "#62e88c",
    label: "Floresta",
  },
  cerejeira: {
    sky: ["#1a1036", "#8a3d78", "#ffb391"],
    fog: "#a8608f",
    light: "#ffc6ad",
    top: "#5fa84d",
    side: "#543a34",
    rock: "#77697a",
    water: "#3a5f86",
    leaf: "#f0649f",
    trunk: "#34202a",
    plant: "tree",
    density: 0.45,
    accent: "#ff7fb0",
    label: "Cerejeira",
  },
  deserto: {
    sky: ["#260e2e", "#b03e2f", "#ffc56c"],
    fog: "#d8743c",
    light: "#ffd08a",
    top: "#e8a951",
    side: "#9c5c37",
    rock: "#8f4c35",
    water: "#2b7f86",
    leaf: "#4c7a3d",
    trunk: "#4c7a3d",
    plant: "pillar",
    density: 0.1,
    accent: "#ffb443",
    label: "Deserto",
  },
  nether: {
    sky: ["#0d0308", "#470b15", "#ff4a1f"],
    fog: "#74180f",
    light: "#ff7d3d",
    top: "#6b1c28",
    side: "#3a111b",
    rock: "#2c2026",
    water: "#ff6d1a",
    leaf: "#109487",
    trunk: "#5c2036",
    plant: "tree",
    density: 0.22,
    lava: true,
    accent: "#ff6a3d",
    label: "Nether",
  },
  neve: {
    sky: ["#040b1f", "#1a4a80", "#93e2ff"],
    fog: "#6ea5c8",
    light: "#d2f1ff",
    top: "#d3e5f2",
    side: "#6383a0",
    rock: "#56687c",
    peak: "#f3faff",
    water: "#1f6a94",
    leaf: "#1f5350",
    trunk: "#2c2623",
    plant: "pine",
    density: 0.42,
    stars: true,
    accent: "#74d3ff",
    label: "Neve",
  },
  end: {
    sky: ["#04020d", "#1e0e44", "#7d42e0"],
    fog: "#5a30b0",
    light: "#cdaaff",
    top: "#bdb27c",
    side: "#726948",
    rock: "#2a2140",
    water: "#12092e",
    leaf: "#9548dc",
    trunk: "#9548dc",
    plant: "pillar",
    density: 0.16,
    stars: true,
    accent: "#b58cff",
    label: "End",
  },
  pantano: {
    sky: ["#031317", "#0c4848", "#66e3ac"],
    fog: "#2d8270",
    light: "#a8ffd0",
    top: "#416f42",
    side: "#40362a",
    rock: "#4a5a58",
    water: "#125a5c",
    leaf: "#23614a",
    trunk: "#2b241d",
    plant: "tree",
    density: 0.6,
    stars: true,
    accent: "#3fe5c3",
    label: "Pântano",
  },
} satisfies Record<string, Biome>;

export type BiomeName = keyof typeof biomes;

/** Cenário das seções que não são de uma instância. */
export const sections = {
  mods: "pantano",
  gallery: "end",
  config: "deserto",
  bedrock: "cerejeira",
  preferences: "neve",
  friends: "nether",
} satisfies Record<string, BiomeName>;

export function hash(text: string) {
  let value = 2166136261;
  for (const char of text) value = Math.imul(value ^ char.codePointAt(0)!, 16777619);
  return value >>> 0;
}

/** Cada ID tem sempre o mesmo bioma. */
export function biomeOf(id: string): BiomeName {
  return biomeNames[hash(id) % biomeNames.length]!;
}

export const biomeNames = Object.keys(biomes) as BiomeName[];

/** O bioma escolhido para a instância ou, sem escolha, o do ID dela. */
export function biomeFor({ id, biome }: { id: string; biome: string | null }): BiomeName {
  return biomeNames.find((name) => name === biome) ?? biomeOf(id);
}

/** Número entre 0 e 1 que depende só da posição e da semente. */
export function random(x: number, y: number, seed: number) {
  let value = Math.imul(x + 9973, 374761393) ^ Math.imul(y + 7919, 668265263) ^ seed;
  value = Math.imul(value ^ (value >>> 13), 1274126177);
  return ((value ^ (value >>> 16)) >>> 0) / 4294967296;
}

const lerp = (a: number, b: number, t: number) => a + (b - a) * t;

export function noise(x: number, y: number, seed: number) {
  const [left, top] = [Math.floor(x), Math.floor(y)];
  const ease = (t: number) => t * t * (3 - 2 * t);
  const [u, v] = [ease(x - left), ease(y - top)];
  return lerp(
    lerp(random(left, top, seed), random(left + 1, top, seed), u),
    lerp(random(left, top + 1, seed), random(left + 1, top + 1, seed), u),
    v,
  );
}

const rgb = (hex: string): Rgb => [
  parseInt(hex.slice(1, 3), 16),
  parseInt(hex.slice(3, 5), 16),
  parseInt(hex.slice(5, 7), 16),
];
const mix = (a: Rgb, b: Rgb, t: number): Rgb => [
  lerp(a[0], b[0], t),
  lerp(a[1], b[1], t),
  lerp(a[2], b[2], t),
];
const dim = (a: Rgb, t: number): Rgb => [a[0] * t, a[1] * t, a[2] * t];
const css = (a: Rgb, alpha = 1) =>
  `rgb(${Math.min(255, a[0] | 0)} ${Math.min(255, a[1] | 0)} ${Math.min(255, a[2] | 0)} / ${alpha})`;

export function drawScene(
  context: OffscreenCanvasRenderingContext2D,
  width: number,
  height: number,
  { biome: name, seed, tile }: { biome: BiomeName; seed: number; tile: number },
) {
  const biome: Biome = biomes[name];
  const colors = {
    fog: rgb(biome.fog),
    light: rgb(biome.light),
    top: rgb(biome.top),
    side: rgb(biome.side),
    rock: rgb(biome.rock),
    peak: rgb(biome.peak ?? biome.rock),
    water: rgb(biome.water),
    leaf: rgb(biome.leaf),
    trunk: rgb(biome.trunk),
  };
  const half = tile / 2;
  const quarter = tile / 4;
  const unit = tile * 0.46;
  const horizon = height * 0.4;
  const sunX = width * 0.7;
  const sunY = horizon - height * 0.06;

  const glow = (x: number, y: number, radius: number, color: Rgb, alpha: number) => {
    const gradient = context.createRadialGradient(x, y, 0, x, y, radius);
    gradient.addColorStop(0, css(color, alpha));
    gradient.addColorStop(0.35, css(color, alpha * 0.4));
    gradient.addColorStop(1, css(color, 0));
    context.fillStyle = gradient;
    context.fillRect(x - radius, y - radius, radius * 2, radius * 2);
  };

  // Céu, estrelas e sol.
  const sky = context.createLinearGradient(0, 0, 0, horizon * 1.25);
  sky.addColorStop(0, biome.sky[0]);
  sky.addColorStop(0.55, biome.sky[1]);
  sky.addColorStop(1, biome.sky[2]);
  context.fillStyle = sky;
  context.fillRect(0, 0, width, height);
  if (biome.stars) {
    for (let i = 0; i < (width * horizon) / 1600; i++) {
      const y = random(i, 2, seed) * horizon * 0.8;
      context.fillStyle = css([255, 255, 255], (1 - y / horizon) * random(i, 4, seed));
      const size = random(i, 3, seed) > 0.92 ? 2 : 1;
      context.fillRect(random(i, 1, seed) * width, y, size, size);
    }
  }
  glow(sunX, sunY, height * 0.75, colors.light, 0.75);
  const disc = Math.max(6, height * 0.075);
  context.fillStyle = css(mix(colors.light, [255, 255, 255], 0.6));
  context.fillRect(sunX - disc / 2, sunY - disc / 2, disc, disc);

  const rows = Math.ceil((height - horizon) / quarter) + 16;
  const columns = Math.ceil(width / tile) + 3;
  const scale = 26;
  const levels: number[][] = [];
  for (let row = 0; row <= rows + 1; row++) {
    const line: number[] = [];
    const depth = Math.min(1, row / rows);
    for (let column = 0; column <= columns; column++) {
      const x = (column - 1) * tile + (row % 2) * half;
      const [u, v] = [(x / half + row) / 2, (row - x / half) / 2];
      const wide = noise(u / scale, v / scale, seed);
      const fine = noise(u / 7, v / 7, seed + 1);
      // Montanhas ao fundo e à direita; planície na frente, onde fica o texto.
      const lift = lerp(21, 7, Math.sqrt(depth)) * lerp(0.35, 1.2, x / width);
      line.push(Math.floor((wide * wide * 1.5 + fine * 0.28) * lift - 2));
    }
    levels.push(line);
  }

  const face = (color: Rgb, ax: number, ay: number, bx: number, by: number, tall: number) => {
    context.fillStyle = css(color);
    context.beginPath();
    context.moveTo(ax, ay);
    context.lineTo(bx, by);
    context.lineTo(bx, by + tall);
    context.lineTo(ax, ay + tall);
    context.fill();
  };
  const lid = (color: Rgb, x: number, y: number, size: number) => {
    // A sobra de meio pixel esconde as emendas do antisserrilhado.
    const [w, h] = [half * size + 0.5, quarter * size + 0.3];
    context.fillStyle = css(color);
    context.beginPath();
    context.moveTo(x, y - h);
    context.lineTo(x + w, y);
    context.lineTo(x, y + h);
    context.lineTo(x - w, y);
    context.fill();
  };
  const cube = (color: Rgb, x: number, y: number, size: number, tall: number, haze: number) => {
    const [w, h] = [half * size, quarter * size];
    face(mix(dim(color, 0.38), colors.fog, haze), x - w, y, x, y + h, tall);
    face(mix(mix(dim(color, 0.85), colors.light, 0.2), colors.fog, haze), x, y + h, x + w, y, tall);
    lid(mix(mix(color, colors.light, 0.16), colors.fog, haze), x, y, size);
  };

  const lights: [number, number, number][] = [];
  for (let row = 0; row <= rows; row++) {
    const depth = row / rows;
    const haze = (1 - depth) ** 2.4 * 0.85;
    for (let column = 0; column <= columns; column++) {
      const x = (column - 1) * tile + (row % 2) * half;
      const level = levels[row]![column]!;
      const ground = horizon + row * quarter;
      const luck = random(column, row, seed + 5);

      if (level <= 0) {
        const near = Math.max(0, 1 - Math.abs(x - sunX) / (width * 0.16));
        let color = mix(colors.water, colors.fog, haze * 0.8);
        if (biome.lava) color = mix(color, [255, 214, 110], luck > 0.75 ? 0.55 : luck * 0.25);
        else color = mix(color, colors.light, luck > 0.55 ? near * 0.75 : near * 0.2);
        lid(color, x, ground + unit * 0.35, 1);
        if (biome.lava && luck > 0.965) lights.push([x, ground, tile * 7]);
        continue;
      }

      const y = ground - level * unit;
      const isRock = level > 9 + luck * 2;
      const base = level > 13 ? colors.peak : isRock ? colors.rock : colors.top;
      const grain = 0.88 + random(column, row, seed + 9) * 0.24;
      const next = levels[row + 1];
      const shift = row % 2;
      const dropLeft = level - Math.max(0, next?.[column - 1 + shift] ?? level);
      const dropRight = level - Math.max(0, next?.[column + shift] ?? level);
      const wall = isRock ? colors.rock : colors.side;
      if (dropLeft > 0) {
        const tall = dropLeft * unit + unit * 0.5;
        face(mix(dim(wall, 0.4 * grain), colors.fog, haze), x - half, y, x, y + quarter, tall);
      }
      if (dropRight > 0) {
        const tall = dropRight * unit + unit * 0.5;
        const lit = mix(dim(wall, 0.95 * grain), colors.light, 0.24);
        face(mix(lit, colors.fog, haze), x, y + quarter, x + half, y, tall);
        // Faixa da cobertura escorrendo pelo lado iluminado.
        if (!isRock) {
          const edge = mix(dim(base, 0.9 * grain), colors.light, 0.22);
          face(mix(edge, colors.fog, haze), x, y + quarter, x + half, y, unit * 0.32);
        }
      }
      lid(mix(mix(dim(base, grain * 1.06), colors.light, 0.12), colors.fog, haze), x, y, 1);

      if (isRock) continue;
      const [u, v] = [(x / half + row) / 2, (row - x / half) / 2];
      const grove = noise(u / 9, v / 9, seed + 3);
      const planted = luck < biome.density * 0.2 * (grove > 0.45 ? 1.6 : 0.25);
      if (planted) {
        const size = 0.8 + random(row, column, seed) * 0.5;
        const tone = dim(colors.leaf, 0.8 + random(row, column, seed + 2) * 0.45);
        if (biome.plant === "pillar") {
          const tall = unit * (1.5 + size * 2.4);
          cube(tone, x, y - tall, 0.5, tall, haze);
          continue;
        }
        const trunk = unit * (biome.plant === "pine" ? 0.8 : 1.7) * size;
        cube(colors.trunk, x, y - trunk, 0.35, trunk, haze);
        const crown = biome.plant === "pine" ? [2, 1.55, 1.1, 0.6] : [2.1, 2.3, 1.4];
        let bottom = y - trunk;
        for (const [index, wide] of crown.entries()) {
          const tall = unit * 0.95 * size;
          bottom -= tall;
          cube(dim(tone, 0.86 + index * 0.11), x, bottom, wide * size, tall, haze);
        }
      } else if (luck > 0.997 && depth > 0.25 && !biome.lava) {
        // Lanternas espalhadas dão sinal de vida ao lugar.
        cube([255, 226, 150], x, y - unit * 0.6, 0.4, unit * 0.6, 0);
        lights.push([x, y - unit * 0.4, tile * 3]);
      }
    }
  }

  context.globalCompositeOperation = "lighter";
  const warm: Rgb = biome.lava ? [255, 96, 20] : [255, 170, 70];
  for (const [x, y, radius] of lights) glow(x, y, radius, warm, biome.lava ? 0.28 : 0.5);
  glow(sunX, sunY, height * 0.6, colors.light, 0.16);
  context.globalCompositeOperation = "source-over";
}
