import { useState } from "react";
import { keyLabel } from "./keys";

type Key = [name: string, label: string, width?: number];

const letters = (text: string): Key[] => [...text].map((c) => [c.toLowerCase(), c]);
/** Teclado ANSI, em larguras de tecla. Nome vazio é um espaço. */
const rows: Key[][] = [
  [
    ["", "Esc"],
    ["", "", 0.4],
    ...Array.from({ length: 12 }, (_, i): Key => [`f${i + 1}`, `F${i + 1}`]),
    ["print.screen", "PrtSc", 1.6],
  ],
  [
    ["grave.accent", "`"],
    ...letters("1234567890"),
    ["minus", "-"],
    ["equal", "="],
    ["backspace", "⌫", 2],
  ],
  [
    ["tab", "Tab", 1.5],
    ...letters("QWERTYUIOP"),
    ["left.bracket", "["],
    ["right.bracket", "]"],
    ["backslash", "\\", 1.5],
  ],
  [
    ["caps.lock", "Caps", 1.75],
    ...letters("ASDFGHJKL"),
    ["semicolon", ";"],
    ["apostrophe", "'"],
    ["enter", "Enter", 2.25],
  ],
  [
    ["left.shift", "Shift", 2.25],
    ...letters("ZXCVBNM"),
    ["comma", ","],
    ["period", "."],
    ["slash", "/"],
    ["right.shift", "Shift", 2.75],
  ],
  [
    ["left.control", "Ctrl", 1.5],
    ["left.win", "Super", 1.25],
    ["left.alt", "Alt", 1.25],
    ["space", "", 6.5],
    ["right.alt", "Alt", 1.25],
    ["right.win", "Super", 1.25],
    ["right.control", "Ctrl", 2],
  ],
];

const mouse = [
  ["left", "M44 4H34C16 4 6 18 6 36v24h38z"],
  ["right", "M56 4h10c18 0 28 14 28 32v24H56z"],
  ["middle", "M46 18h8v26h-8z"],
] as const;

/**
 * Mapa das teclas em uso. É um atalho para o mouse: a lista de ações abaixo
 * dele faz o mesmo e é o que leitores de tela e o teclado usam.
 */
export function Keyboard(props: {
  /** Ações de cada tecla. */
  used: ReadonlyMap<string, { id: string; label: string }[]>;
  /** Tecla da ação sob o ponteiro na lista. */
  highlighted: string | null;
  /** Ação que espera uma tecla nova. */
  waiting: string | null;
  onPick: (action: string) => void;
}) {
  const { used } = props;
  const [hovered, setHovered] = useState<string | null>(null);
  const shown = hovered ?? props.highlighted;
  const actions = shown ? used.get(shown) : undefined;

  const tone = (key: string) => {
    const count = used.get(key)?.length ?? 0;
    if (key === shown && count) return "on";
    return count > 1 ? "clash" : count ? "used" : "free";
  };
  const caps = {
    on: "bg-accent text-on-accent",
    used: "bg-accent/25 text-text",
    clash: "bg-danger/30 text-text",
    free: "bg-hover/60 text-muted",
  };
  const shapes = {
    on: "fill-accent",
    used: "fill-accent/40",
    clash: "fill-danger/50",
    free: "fill-hover",
  };
  const handlers = (key: string) => ({
    onPointerEnter: () => setHovered(key),
    onPointerLeave: () => setHovered(null),
    onClick: () => {
      const first = used.get(key)?.[0];
      if (first) props.onPick(first.id);
    },
  });

  return (
    <div
      aria-hidden="true"
      className="mb-8 hidden rounded-xl border border-line bg-card p-5 md:block"
    >
      <div className="flex items-center gap-7">
        <div className="flex min-w-0 flex-1 flex-col gap-1.5">
          {rows.map((row, index) => (
            <div key={index} className="flex gap-1.5">
              {row.map(([name, label, width = 1], column) => {
                const key = `key.keyboard.${name}`;
                return (
                  <span
                    key={column}
                    style={{ flex: `${width} 1 0` }}
                    {...(name && handlers(key))}
                    className={`grid h-10 min-w-0 place-items-center rounded-md text-[12px] font-semibold transition-colors ${name ? caps[tone(key)] : label ? caps.free : ""}`}
                  >
                    {label}
                  </span>
                );
              })}
            </div>
          ))}
        </div>
        <svg viewBox="0 0 100 160" className="mx-auto h-52 shrink-0">
          <path d="M6 64h88v46a44 46 0 0 1-88 0z" className="fill-hover/60" />
          {mouse.map(([name, path]) => (
            <path
              key={name}
              d={path}
              className={`transition-colors ${shapes[tone(`key.mouse.${name}`)]}`}
              {...handlers(`key.mouse.${name}`)}
            />
          ))}
        </svg>
      </div>
      <p className="mt-4 h-5 truncate text-[13px] text-muted">
        {props.waiting ? (
          <b className="text-text">Aperte a tecla nova para “{props.waiting}”. Esc cancela.</b>
        ) : shown && actions ? (
          <>
            <b className="text-text">{keyLabel(shown)}</b>{" "}
            {actions.map(({ label }) => label).join(" e ")}
          </>
        ) : (
          "Passe o mouse em uma tecla para ver o que ela faz. Clique para trocar."
        )}
      </p>
    </div>
  );
}
