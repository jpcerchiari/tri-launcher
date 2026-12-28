/** Ações do jogo com a tecla padrão, comuns às versões antigas e novas. */
export const actions: { title: string; items: [id: string, label: string, key: string][] }[] = [
  {
    title: "Movimento",
    items: [
      ["key.forward", "Andar em frente", "key.keyboard.w"],
      ["key.back", "Andar para trás", "key.keyboard.s"],
      ["key.left", "Andar para a esquerda", "key.keyboard.a"],
      ["key.right", "Andar para a direita", "key.keyboard.d"],
      ["key.jump", "Pular", "key.keyboard.space"],
      ["key.sneak", "Agachar", "key.keyboard.left.shift"],
      ["key.sprint", "Correr", "key.keyboard.left.control"],
    ],
  },
  {
    title: "Ações do jogo",
    items: [
      ["key.attack", "Atacar/Destruir", "key.mouse.left"],
      ["key.use", "Usar item/Colocar bloco", "key.mouse.right"],
      ["key.pickItem", "Escolher bloco", "key.mouse.middle"],
      ["key.inventory", "Inventário", "key.keyboard.e"],
      ["key.drop", "Largar item", "key.keyboard.q"],
      ["key.swapOffhand", "Trocar para a outra mão", "key.keyboard.f"],
      ["key.chat", "Abrir chat", "key.keyboard.t"],
      ["key.command", "Digitar comando", "key.keyboard.slash"],
      ["key.playerlist", "Lista de jogadores", "key.keyboard.tab"],
      ["key.togglePerspective", "Mudar câmera", "key.keyboard.f5"],
      ["key.screenshot", "Capturar tela", "key.keyboard.f2"],
      ["key.fullscreen", "Tela cheia", "key.keyboard.f11"],
    ],
  },
  {
    title: "Barra rápida",
    items: Array.from({ length: 9 }, (_, i) => [
      `key.hotbar.${i + 1}`,
      `Espaço ${i + 1}`,
      `key.keyboard.${i + 1}`,
    ]),
  },
];

const byCode: Record<string, string> = {
  Space: "space",
  ShiftLeft: "left.shift",
  ShiftRight: "right.shift",
  ControlLeft: "left.control",
  ControlRight: "right.control",
  AltLeft: "left.alt",
  AltRight: "right.alt",
  MetaLeft: "left.win",
  MetaRight: "right.win",
  ContextMenu: "menu",
  Enter: "enter",
  Tab: "tab",
  Backspace: "backspace",
  CapsLock: "caps.lock",
  NumLock: "num.lock",
  ScrollLock: "scroll.lock",
  PrintScreen: "print.screen",
  Pause: "pause",
  Insert: "insert",
  Delete: "delete",
  Home: "home",
  End: "end",
  PageUp: "page.up",
  PageDown: "page.down",
  ArrowUp: "up",
  ArrowDown: "down",
  ArrowLeft: "left",
  ArrowRight: "right",
  Minus: "minus",
  Equal: "equal",
  BracketLeft: "left.bracket",
  BracketRight: "right.bracket",
  Backslash: "backslash",
  Semicolon: "semicolon",
  Quote: "apostrophe",
  Backquote: "grave.accent",
  Comma: "comma",
  Period: "period",
  Slash: "slash",
  NumpadAdd: "keypad.add",
  NumpadSubtract: "keypad.subtract",
  NumpadMultiply: "keypad.multiply",
  NumpadDivide: "keypad.divide",
  NumpadDecimal: "keypad.decimal",
  NumpadEnter: "keypad.enter",
  NumpadEqual: "keypad.equal",
};

/** Nome que o Minecraft dá à posição física da tecla. */
export function keyFromCode(code: string): string | null {
  const simple =
    byCode[code] ??
    /^Key([A-Z])$/.exec(code)?.[1]?.toLowerCase() ??
    /^Digit(\d)$/.exec(code)?.[1] ??
    /^(F\d{1,2})$/.exec(code)?.[1]?.toLowerCase();
  if (simple) return `key.keyboard.${simple}`;
  const numpad = /^Numpad(\d)$/.exec(code)?.[1];
  return numpad ? `key.keyboard.keypad.${numpad}` : null;
}

export function keyFromButton(button: number): string {
  return `key.mouse.${["left", "middle", "right"][button] ?? button + 1}`;
}

const labels: Record<string, string> = {
  unknown: "Nenhuma",
  space: "Espaço",
  "left.shift": "Shift esq.",
  "right.shift": "Shift dir.",
  "left.control": "Ctrl esq.",
  "right.control": "Ctrl dir.",
  "left.alt": "Alt esq.",
  "right.alt": "Alt dir.",
  "left.win": "Super esq.",
  "right.win": "Super dir.",
  "caps.lock": "Caps Lock",
  up: "Seta para cima",
  down: "Seta para baixo",
  left: "Seta para a esquerda",
  right: "Seta para a direita",
  minus: "-",
  equal: "=",
  "left.bracket": "[",
  "right.bracket": "]",
  backslash: "\\",
  semicolon: ";",
  apostrophe: "'",
  "grave.accent": "`",
  comma: ",",
  period: ".",
  slash: "/",
};

export function keyLabel(key: string): string {
  const mouse = /^key\.mouse\.(.+)$/.exec(key)?.[1];
  if (mouse) {
    const names: Record<string, string> = {
      left: "Botão esquerdo",
      right: "Botão direito",
      middle: "Botão do meio",
    };
    return names[mouse] ?? `Botão ${mouse}`;
  }
  const name = key.replace("key.keyboard.", "");
  if (labels[name]) return labels[name];
  const keypad = name.startsWith("keypad.");
  const text = name
    .replace("keypad.", "")
    .split(".")
    .map((word) => word.charAt(0).toUpperCase() + word.slice(1))
    .join(" ");
  return keypad ? `Num ${text}` : text;
}
