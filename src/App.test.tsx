import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeAll, beforeEach, expect, test, vi } from "vitest";
import { App } from "./App";
import * as api from "./api";
import { keyFromButton, keyFromCode, keyLabel } from "./keys";

vi.mock("./api");
vi.mock("@tauri-apps/api/event", () => ({ listen: async () => () => {} }));

const config: api.GameConfig = {
  keys: {},
  language: null,
  mouse_sensitivity: null,
  fov: null,
  render_distance: null,
  max_fps: null,
  gui_scale: null,
  vsync: null,
  fullscreen: null,
  volumes: {},
  memory_mb: null,
  jvm_args: [],
};
const instance: api.Instance = {
  id: "mundo",
  name: "Mundo",
  version: "1.8.9",
  memory_mb: null,
  jvm_args: [],
  last_played: null,
  new: true,
};
const snapshot: api.Snapshot = {
  tiling: false,
  total_memory_mb: 16000,
  can_login: false,
  can_play: false,
  accounts: { accounts: [], active: null },
  config,
  instances: [],
  status: {},
  errors: {},
};

beforeAll(() => {
  // O jsdom não implementa diálogos modais nem rolagem.
  HTMLDialogElement.prototype.showModal = function () {
    this.open = true;
  };
  Element.prototype.scrollTo = () => {};
});
beforeEach(() => {
  document.documentElement.dataset.theme = "dark";
  vi.mocked(api.snapshot).mockResolvedValue(snapshot);
  vi.mocked(api.saveTheme).mockResolvedValue();
  vi.mocked(api.saveConfig).mockResolvedValue();
  vi.mocked(api.deleteInstance).mockResolvedValue();
  vi.mocked(api.readLog).mockResolvedValue([]);
});
afterEach(() => {
  cleanup();
  vi.clearAllMocks();
});

const go = (name: string) => fireEvent.click(screen.getByRole("button", { name }));

test("troca e salva o tema, e avisa quando não consegue", async () => {
  render(<App />);
  go("Preferências");
  fireEvent.click(await screen.findByRole("radio", { name: "Claro" }));
  expect(document.documentElement.dataset.theme).toBe("light");
  expect(api.saveTheme).toHaveBeenCalledWith("light");
  vi.mocked(api.saveTheme).mockRejectedValue("disco cheio");
  fireEvent.click(screen.getByRole("radio", { name: "Escuro" }));
  expect((await screen.findByRole("alert")).textContent).toContain("disco cheio");
});

test("esconde minimizar e maximizar em compositores tiling", async () => {
  vi.mocked(api.snapshot).mockResolvedValue({ ...snapshot, tiling: true });
  render(<App />);
  await screen.findByText("Nenhuma instância");
  expect(screen.queryByRole("button", { name: "Minimizar" })).toBeNull();
  expect(screen.getByRole("button", { name: "Fechar" })).toBeTruthy();
});

test("define a tecla de agachar na config universal", async () => {
  render(<App />);
  go("Config universal");
  fireEvent.click(await screen.findByRole("button", { name: "Agachar: Shift esq." }));
  fireEvent.keyDown(window, { code: "KeyC" });
  expect(screen.getByRole("button", { name: "Agachar: C" })).toBeTruthy();
  await vi.waitFor(() =>
    expect(api.saveConfig).toHaveBeenCalledWith({
      ...config,
      keys: { "key.sneak": "key.keyboard.c" },
    }),
  );
});

test("Esc cancela a escolha da tecla", async () => {
  render(<App />);
  go("Config universal");
  fireEvent.click(await screen.findByRole("button", { name: "Agachar: Shift esq." }));
  fireEvent.keyDown(window, { code: "Escape" });
  expect(screen.getByRole("button", { name: "Agachar: Shift esq." })).toBeTruthy();
  expect(api.saveConfig).not.toHaveBeenCalled();
});

test("não perde a config ao trocar de página antes de salvar", async () => {
  render(<App />);
  go("Config universal");
  fireEvent.change(await screen.findByLabelText("Campo de visão"), { target: { value: "90" } });
  go("Instâncias");
  expect(api.saveConfig).toHaveBeenCalledWith({ ...config, fov: 90 });
});

test("só exclui a instância depois de confirmar", async () => {
  vi.mocked(api.snapshot).mockResolvedValue({ ...snapshot, instances: [instance] });
  render(<App />);
  fireEvent.click(await screen.findByRole("button", { name: /^Mundo/ }));
  go("Excluir");
  expect(api.deleteInstance).not.toHaveBeenCalled();
  const buttons = screen.getAllByRole("button", { name: "Excluir" });
  fireEvent.click(buttons[buttons.length - 1]!);
  expect(api.deleteInstance).toHaveBeenCalledWith("mundo");
});

test("não deixa jogar sem conta", async () => {
  vi.mocked(api.snapshot).mockResolvedValue({ ...snapshot, instances: [instance] });
  render(<App />);
  const button = await screen.findByRole<HTMLButtonElement>("button", { name: "Jogar" });
  expect(button.disabled).toBe(true);
});

test("traduz teclas e botões para os nomes do jogo", () => {
  expect(keyFromCode("ControlLeft")).toBe("key.keyboard.left.control");
  expect(keyFromCode("Digit1")).toBe("key.keyboard.1");
  expect(keyFromCode("Numpad1")).toBe("key.keyboard.keypad.1");
  expect(keyFromCode("F5")).toBe("key.keyboard.f5");
  expect(keyFromCode("BrowserBack")).toBeNull();
  expect(keyFromButton(1)).toBe("key.mouse.middle");
  expect(keyFromButton(3)).toBe("key.mouse.4");
  expect(keyLabel("key.keyboard.page.up")).toBe("Page Up");
});
