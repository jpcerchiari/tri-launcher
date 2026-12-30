import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeAll, beforeEach, expect, test, vi } from "vitest";
import { App } from "./App";
import * as api from "./api";
import { keyFromButton, keyFromCode, keyLabel } from "./keys";
import { Overlay } from "./Overlay";
import { playSound } from "./sounds";

vi.mock("./api");
vi.mock("./sounds");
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
  loader: { kind: "forge", version: "11" },
  memory_mb: null,
  jvm_args: [],
  last_played: null,
  played: 0,
  background: null,
  biome: null,
  performance: null,
  new: true,
};
const hit: api.Hit = {
  project_id: "p1",
  title: "Projeto",
  description: "Descrição",
  author: "Autor",
  downloads: 1500,
  icon_url: null,
  color: null,
  featured_gallery: null,
  gallery: [],
  display_categories: [],
};
const snapshot: api.Snapshot = {
  tiling: false,
  total_memory_mb: 16000,
  can_login: false,
  sounds: false,
  discord: true,
  notices: true,
  bedrock: { engine: "umu", exe: "", proton: "", command: "", prefix: "/p" },
  bedrock_missing: null,
  protons: [],
  can_play: false,
  accounts: { accounts: [], active: null },
  config,
  instances: [],
  status: {},
  errors: {},
  problems: {},
  version: "0.2.0",
  seen_version: "0.2.0",
  can_update: true,
  in_menu: null,
  friends: { enabled: false, hide_ip: false, code: null, friends: [], hosting: null, packs: [] },
  overlay: null,
  update: { state: "none" },
};

beforeAll(() => {
  // O jsdom não implementa diálogos modais nem rolagem.
  HTMLDialogElement.prototype.showModal = function () {
    this.open = true;
  };
  Element.prototype.scrollTo = () => {};
});
const empty: api.InstanceContent = {
  pack: null,
  items: [],
  can_undo: false,
  pending: { add: [], remove: [], switch: {} },
  shader: null,
};

beforeEach(() => {
  vi.mocked(api.contentUpdates).mockResolvedValue([]);
  vi.mocked(api.packChanges).mockResolvedValue([]);
  document.documentElement.dataset.theme = "dark";
  vi.mocked(api.snapshot).mockResolvedValue(snapshot);
  vi.mocked(api.saveTheme).mockResolvedValue();
  vi.mocked(api.listOutfits).mockResolvedValue([]);
  vi.mocked(api.listShots).mockResolvedValue([]);
  vi.mocked(api.listPlaces).mockResolvedValue([]);
  vi.mocked(api.pingServer).mockRejectedValue("fora");
  vi.mocked(api.saveConfig).mockResolvedValue();
  vi.mocked(api.deleteInstance).mockResolvedValue();
  vi.mocked(api.readLog).mockResolvedValue([]);
  vi.mocked(api.readContent).mockResolvedValue(empty);
  vi.mocked(api.search).mockResolvedValue({ hits: [hit], total_hits: 1 });
  vi.mocked(api.addContent).mockResolvedValue();
  vi.mocked(api.installPack).mockResolvedValue("mundo");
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
  go("Configuração universal");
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
  go("Configuração universal");
  fireEvent.click(await screen.findByRole("button", { name: "Agachar: Shift esq." }));
  fireEvent.keyDown(window, { code: "Escape" });
  expect(screen.getByRole("button", { name: "Agachar: Shift esq." })).toBeTruthy();
  expect(api.saveConfig).not.toHaveBeenCalled();
});

test("não perde a config ao trocar de página antes de salvar", async () => {
  render(<App />);
  go("Configuração universal");
  fireEvent.click(await screen.findByRole("tab", { name: "Vídeo" }));
  fireEvent.change(screen.getByLabelText("Campo de visão"), { target: { value: "90" } });
  go("Instâncias");
  expect(api.saveConfig).toHaveBeenCalledWith({ ...config, fov: 90 });
});

test("só exclui a instância depois de confirmar", async () => {
  vi.mocked(api.snapshot).mockResolvedValue({ ...snapshot, instances: [instance] });
  render(<App />);
  fireEvent.click(await screen.findByRole("button", { name: "Gerenciar" }));
  fireEvent.click(await screen.findByRole("tab", { name: "Configurações" }));
  go("Excluir");
  expect(api.deleteInstance).not.toHaveBeenCalled();
  const buttons = screen.getAllByRole("button", { name: "Excluir" });
  fireEvent.click(buttons[buttons.length - 1]!);
  expect(api.deleteInstance).toHaveBeenCalledWith("mundo");
});

test("escolher uma instância na estante a põe em destaque", async () => {
  const other = { ...instance, id: "outro", name: "Outro" };
  vi.mocked(api.snapshot).mockResolvedValue({ ...snapshot, instances: [instance, other] });
  render(<App />);
  expect((await screen.findByRole("heading")).textContent).toBe("Mundo");
  fireEvent.click(screen.getByRole("button", { name: /^Outro/ }));
  expect(screen.getByRole("heading").textContent).toBe("Outro");
});

test("o boneco da página inicial abre a troca de conta", async () => {
  const accounts = [
    { uuid: "a1", username: "Ana", xuid: "" },
    { uuid: "b2", username: "Bia", xuid: "" },
  ];
  vi.mocked(api.snapshot).mockResolvedValue({ ...snapshot, accounts: { accounts, active: "a1" } });
  vi.mocked(api.setActiveAccount).mockResolvedValue();
  render(<App />);
  fireEvent.click(await screen.findByRole("button", { name: "Ana" }));
  fireEvent.click(screen.getByRole("button", { name: "Bia" }));
  expect(api.setActiveAccount).toHaveBeenCalledWith("b2");
  expect(screen.queryByRole("dialog")).toBeNull();
});

test("sem conta, o boneco leva ao login", async () => {
  vi.mocked(api.snapshot).mockResolvedValue({ ...snapshot, can_login: true });
  vi.mocked(api.login).mockResolvedValue({ code: "ABCD", url: "https://microsoft.com/link" });
  render(<App />);
  fireEvent.click(await screen.findByRole("button", { name: "Entrar com uma conta Microsoft" }));
  expect(await screen.findByText("ABCD")).toBeTruthy();
});

test("não deixa jogar sem conta", async () => {
  vi.mocked(api.snapshot).mockResolvedValue({ ...snapshot, instances: [instance] });
  render(<App />);
  const button = await screen.findByRole<HTMLButtonElement>("button", { name: "Jogar" });
  expect(button.disabled).toBe(true);
});

test("instala um mod na instância escolhida", async () => {
  vi.mocked(api.snapshot).mockResolvedValue({ ...snapshot, instances: [instance] });
  render(<App />);
  fireEvent.click(await screen.findByRole("button", { name: "Gerenciar" }));
  fireEvent.click(await screen.findByRole("button", { name: "Adicionar" }));
  await vi.waitFor(() => expect(api.search).toHaveBeenCalledWith("", "mod", "mundo", null, 0));
  fireEvent.click(await screen.findByRole("button", { name: "Instalar Projeto" }));
  expect(api.addContent).toHaveBeenCalledWith("mundo", "p1");
});

test("filtra a busca por categoria", async () => {
  render(<App />);
  await screen.findByText("Nenhuma instância");
  go("Mods e modpacks");
  fireEvent.click(await screen.findByRole("button", { name: "Magia" }));
  await vi.waitFor(() =>
    expect(api.search).toHaveBeenLastCalledWith("", "modpack", null, "magic", 0),
  );
});

test("mostra o nome que o Modrinth dá aos mods de um modpack", async () => {
  const item = {
    kind: "mod" as const,
    title: "sodium-fabric-0.6",
    path: "mods/sodium-fabric-0.6.jar",
    sha1: "abc",
    project: null,
    version_number: "",
    dependency: false,
    from_pack: true,
  };
  vi.mocked(api.snapshot).mockResolvedValue({ ...snapshot, instances: [instance] });
  vi.mocked(api.readContent).mockResolvedValue({ ...empty, items: [item] });
  vi.mocked(api.contentDetails).mockResolvedValue({
    abc: { id: "p9", title: "Sodium", description: "", icon_url: null },
  });
  render(<App />);
  fireEvent.click(await screen.findByRole("button", { name: "Gerenciar" }));
  expect(await screen.findByText("Sodium")).toBeTruthy();
  // O que veio no modpack só sai com ele.
  expect(screen.getByText("Modpack")).toBeTruthy();
  expect(screen.queryByRole("button", { name: "Remover Sodium" })).toBeNull();
});

test("um modpack vira uma instância nova", async () => {
  render(<App />);
  await screen.findByText("Nenhuma instância");
  go("Mods e modpacks");
  await vi.waitFor(() => expect(api.search).toHaveBeenCalledWith("", "modpack", null, null, 0));
  fireEvent.click(await screen.findByRole("button", { name: "Instalar Projeto" }));
  expect(api.installPack).toHaveBeenCalledWith("p1", "Projeto");
});

test("navega pelo teclado e só toca sons quando ligados", async () => {
  vi.mocked(api.playBedrock).mockRejectedValue("falhou");
  vi.mocked(api.snapshot).mockResolvedValue({ ...snapshot, instances: [instance] });
  const { unmount } = render(<App />);
  fireEvent.click(await screen.findByRole("button", { name: "Gerenciar" }));
  await screen.findByRole("button", { name: "Adicionar" });
  fireEvent.keyDown(document.body, { key: "Escape" });
  expect(await screen.findByRole("button", { name: /^Mundo/ })).toBeTruthy();

  fireEvent.keyDown(document.body, { key: "5", ctrlKey: true });
  fireEvent.click(await screen.findByRole("button", { name: "Jogar" }));
  await screen.findByText("falhou");
  expect(playSound).not.toHaveBeenCalled();
  unmount();

  vi.mocked(api.snapshot).mockResolvedValue({ ...snapshot, sounds: true });
  render(<App />);
  await screen.findByText("Nenhuma instância");
  fireEvent.keyDown(document.body, { key: "5", ctrlKey: true });
  fireEvent.click(await screen.findByRole("button", { name: "Jogar" }));
  await vi.waitFor(() => expect(playSound).toHaveBeenCalledWith("error"));
});

test("instala o Bedrock quando falta", async () => {
  vi.mocked(api.installBedrock).mockResolvedValue();
  vi.mocked(api.snapshot).mockResolvedValue({
    ...snapshot,
    bedrock: { ...snapshot.bedrock, engine: "managed" },
    bedrock_missing: "Instale",
  });
  render(<App />);
  await screen.findByText("Nenhuma instância");
  go("Bedrock");
  fireEvent.click(await screen.findByRole("button", { name: "Instalar" }));
  expect(api.installBedrock).toHaveBeenCalled();
  expect(screen.queryByRole("button", { name: "Jogar" })).toBeNull();
});

test("importa pacotes de Bedrock", async () => {
  vi.mocked(api.importBedrock).mockResolvedValue([{ name: "Pacote X", kind: "world" }]);
  render(<App />);
  await screen.findByText("Nenhuma instância");
  go("Bedrock");
  fireEvent.click(await screen.findByRole("button", { name: "Importar arquivos" }));
  expect(await screen.findByText("Pacote X")).toBeTruthy();
});

test("oferece reiniciar quando a atualização está pronta e nada está aberto", async () => {
  const update = { state: "ready" as const, version: "0.3.0" };
  vi.mocked(api.restart).mockResolvedValue();
  vi.mocked(api.snapshot).mockResolvedValue({ ...snapshot, update });
  const { unmount } = render(<App />);
  fireEvent.click(await screen.findByRole("button", { name: "Reiniciar para atualizar" }));
  expect(api.restart).toHaveBeenCalled();
  unmount();

  const status = { mundo: "running" as const };
  vi.mocked(api.snapshot).mockResolvedValue({ ...snapshot, update, status });
  render(<App />);
  const button = await screen.findByRole<HTMLButtonElement>("button", {
    name: "Reiniciar para atualizar",
  });
  expect(button.disabled).toBe(true);
});

test("procura atualização pelos ajustes", async () => {
  vi.mocked(api.checkUpdate).mockResolvedValue();
  render(<App />);
  await screen.findByText("Nenhuma instância");
  go("Preferências");
  fireEvent.click(await screen.findByRole("button", { name: "Verificar atualizações" }));
  expect(await screen.findByText("Nenhuma atualização disponível")).toBeTruthy();
});

test("corrige pela inicial o que derrubou o jogo", async () => {
  const fix = { kind: "install" as const, project: "p1", title: "Fabric API" };
  vi.mocked(api.fixProblem).mockResolvedValue();
  vi.mocked(api.snapshot).mockResolvedValue({
    ...snapshot,
    instances: [instance],
    errors: { mundo: "Falta o Fabric API." },
    problems: { mundo: [{ text: "Falta o Fabric API.", fixes: [fix] }] },
  });
  render(<App />);
  fireEvent.click(await screen.findByRole("button", { name: "Ver soluções" }));
  fireEvent.click(screen.getByRole("button", { name: "Instalar Fabric API" }));
  expect(api.fixProblem).toHaveBeenCalledWith("mundo", fix);
});

test("mostra servidores com jogadores e entra direto pela instância certa", async () => {
  const join = { kind: "server" as const, target: "play.exemplo.com" };
  vi.mocked(api.play).mockResolvedValue();
  vi.mocked(api.snapshot).mockResolvedValue({
    ...snapshot,
    can_play: true,
    instances: [{ ...instance, played: 7300 }],
  });
  vi.mocked(api.listPlaces).mockResolvedValue([
    { instance: "mundo", join, name: "Exemplo", icon: null, last_played: null, direct: true },
  ]);
  vi.mocked(api.pingServer).mockResolvedValue({ online: 1234, max: 5000, icon: null });
  render(<App />);
  const card = await screen.findByRole("button", { name: /Exemplo/ });
  await vi.waitFor(() => expect(card.textContent).toContain("1.234 online"));
  expect(screen.getByText(/2 h de/)).toBeTruthy();
  fireEvent.click(card);
  expect(api.play).toHaveBeenCalledWith("mundo", join);
});

test("importa e compartilha uma instância", async () => {
  vi.mocked(api.versions).mockResolvedValue({ versions: [] });
  vi.mocked(api.importInstance).mockResolvedValue("mundo");
  vi.mocked(api.shareCode).mockRejectedValue("Falha de conexão.");
  vi.mocked(api.shareInstance).mockResolvedValue({ linked: 3, copied: 1 });
  render(<App />);
  fireEvent.click(await screen.findByRole("button", { name: "Nova instância" }));
  vi.mocked(api.snapshot).mockResolvedValue({ ...snapshot, instances: [instance] });
  fireEvent.click(screen.getByRole("button", { name: "Importar arquivo" }));
  await vi.waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  cleanup();
  render(<App />);
  fireEvent.click(await screen.findByRole("button", { name: "Gerenciar" }));
  fireEvent.click(await screen.findByRole("tab", { name: "Configurações" }));
  fireEvent.click(screen.getByRole("button", { name: "Compartilhar" }));
  fireEvent.click(await screen.findByRole("radio", { name: "Arquivo" }));
  fireEvent.click(screen.getByRole("checkbox"));
  fireEvent.click(screen.getByRole("button", { name: "Exportar arquivo" }));
  expect(await screen.findByText(/Um item não está/)).toBeTruthy();
  expect(api.shareInstance).toHaveBeenCalledWith("mundo", false);
});

test("compartilha e importa por código", async () => {
  const writeText = vi.fn().mockResolvedValue(undefined);
  Object.assign(navigator, { clipboard: { writeText } });
  vi.mocked(api.versions).mockResolvedValue({ versions: [] });
  vi.mocked(api.shareCode).mockResolvedValue({
    code: "tri1abc",
    pack: null,
    items: 2,
    left_out: ["meu.jar"],
  });
  vi.mocked(api.readCode).mockRejectedValueOnce("Código inválido.");
  vi.mocked(api.importCode).mockResolvedValue("mundo");
  vi.mocked(api.snapshot).mockResolvedValue({ ...snapshot, instances: [instance] });
  render(<App />);
  fireEvent.click(await screen.findByRole("button", { name: "Gerenciar" }));
  fireEvent.click(await screen.findByRole("tab", { name: "Configurações" }));
  fireEvent.click(screen.getByRole("button", { name: "Compartilhar" }));
  expect(await screen.findByText(/1 arquivo fora do Modrinth/)).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Copiar código" }));
  expect(await screen.findByText("Código copiado")).toBeTruthy();
  expect(writeText).toHaveBeenCalledWith("tri1abc");
  cleanup();

  render(<App />);
  fireEvent.click(await screen.findByRole("button", { name: "Nova instância" }));
  fireEvent.click(screen.getByRole("button", { name: "Usar código" }));
  const field = screen.getByLabelText("Código");
  const install = () => screen.getByRole<HTMLButtonElement>("button", { name: "Instalar" });
  fireEvent.change(field, { target: { value: "errado" } });
  expect(await screen.findByText("Código inválido.")).toBeTruthy();
  expect(install().disabled).toBe(true);
  vi.mocked(api.readCode).mockResolvedValue({
    name: "Do amigo",
    minecraft: "1.21.1",
    loader: "fabric",
    pack: null,
    items: [{ kind: "mod", title: "Sodium", icon_url: null, version_number: "1.0" }],
    missing: 1,
    shared: false,
    direct: [],
  });
  fireEvent.change(field, { target: { value: " tri1abc " } });
  expect(await screen.findByText("Sodium")).toBeTruthy();
  expect(screen.getByText(/1 item não está mais disponível/)).toBeTruthy();
  fireEvent.click(install());
  await vi.waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(api.importCode).toHaveBeenCalledWith("tri1abc", expect.any(String), []);
});

test("cria e acompanha um modpack compartilhado", async () => {
  const pack: api.SharedPack = {
    instance: "mundo",
    owner: true,
    invite: "tris1abc",
    online: 2,
    updated: 1_700_000_000,
    waiting: [],
    missing: 0,
    left_out: ["pack.zip"],
  };
  const file = { name: "secreto.jar", sha1: "f00" };
  const withPack = (packs: api.SharedPack[]) => ({
    ...snapshot,
    instances: [instance],
    friends: { ...snapshot.friends, packs },
  });
  vi.mocked(api.versions).mockResolvedValue({ versions: [] });
  vi.mocked(api.shareCode).mockRejectedValue("Falha de conexão.");
  vi.mocked(api.setFriends).mockResolvedValue();
  vi.mocked(api.sharePack).mockResolvedValue();
  vi.mocked(api.approvePack).mockResolvedValue();
  vi.mocked(api.importCode).mockResolvedValue("mundo");
  vi.mocked(api.snapshot).mockResolvedValue(withPack([]));
  render(<App />);
  fireEvent.click(await screen.findByRole("button", { name: "Gerenciar" }));
  fireEvent.click(await screen.findByRole("tab", { name: "Configurações" }));
  fireEvent.click(screen.getByRole("button", { name: "Compartilhar" }));
  fireEvent.click(await screen.findByRole("radio", { name: "Grupo" }));
  fireEvent.click(screen.getByRole("button", { name: "Começar a compartilhar" }));
  await vi.waitFor(() => expect(api.sharePack).toHaveBeenCalledWith("mundo"));
  cleanup();

  // Quem criou vê quem está online e o que não pôde ser enviado.
  vi.mocked(api.snapshot).mockResolvedValue(withPack([pack]));
  render(<App />);
  fireEvent.click(await screen.findByRole("button", { name: "Gerenciar" }));
  expect(await screen.findByText(/2 participantes online/)).toBeTruthy();
  expect(screen.getByText(/pack\.zip/)).toBeTruthy();
  cleanup();

  // Quem participa aprova os mods de fora do Modrinth.
  vi.mocked(api.snapshot).mockResolvedValue(
    withPack([{ ...pack, owner: false, left_out: [], waiting: [file] }]),
  );
  render(<App />);
  fireEvent.click(await screen.findByRole("button", { name: "Gerenciar" }));
  fireEvent.click(await screen.findByRole("button", { name: "Revisar" }));
  expect(screen.getByText("secreto.jar")).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Aceitar mods" }));
  expect(api.approvePack).toHaveBeenCalledWith("mundo", ["f00"]);
  cleanup();

  vi.mocked(api.snapshot).mockResolvedValue(withPack([]));
  vi.mocked(api.readCode).mockResolvedValue({
    name: "Vila",
    minecraft: "1.21.1",
    loader: "fabric",
    pack: null,
    items: [],
    missing: 0,
    shared: true,
    direct: [file],
  });
  render(<App />);
  fireEvent.click(await screen.findByRole("button", { name: "Nova instância" }));
  fireEvent.click(screen.getByRole("button", { name: "Usar código" }));
  fireEvent.change(screen.getByLabelText("Código"), { target: { value: "tris1abc" } });
  fireEvent.click(await screen.findByRole("button", { name: "Aceitar mods e entrar" }));
  await vi.waitFor(() =>
    expect(api.importCode).toHaveBeenCalledWith("tris1abc", expect.any(String), ["f00"]),
  );
});

test("mostra as novidades uma vez depois de atualizar", async () => {
  vi.mocked(api.seenNews).mockResolvedValue();
  vi.mocked(api.snapshot).mockResolvedValue({
    ...snapshot,
    version: "1.2.0",
    seen_version: "1.1.0",
  });
  render(<App />);
  const dialog = await screen.findByRole("dialog", { name: "Novidades da versão 1.2.0" });
  expect(within(dialog).getByText("Atalhos diretos")).toBeTruthy();
  expect(within(dialog).queryByText("Modpack compartilhado")).toBeNull();
  const done = within(dialog).getByRole("button", { name: "Continuar" });
  expect(document.activeElement).toBe(done);
  fireEvent.click(done);
  await vi.waitFor(() => expect(api.seenNews).toHaveBeenCalled());
  cleanup();
  vi.mocked(api.snapshot).mockResolvedValue({
    ...snapshot,
    version: "1.2.0",
    seen_version: "1.2.0",
  });
  render(<App />);
  await screen.findAllByRole("button", { name: "Nova instância" });
  expect(screen.queryByRole("dialog")).toBeNull();
});

test("cria atalhos e mostra o que o modpack compartilhado mudou", async () => {
  vi.mocked(api.shortcut).mockResolvedValue({ command: "tri --play mundo", in_menu: false });
  vi.mocked(api.setShortcut).mockResolvedValue();
  vi.mocked(api.packChanges).mockResolvedValue([
    {
      when: 1_700_000_000,
      summary: "1 mod adicionado",
      game: null,
      pack: null,
      added: ["Lithium 0.15"],
      updated: [],
      removed: [],
      disabled: [],
    },
  ]);
  vi.mocked(api.snapshot).mockResolvedValue({
    ...snapshot,
    instances: [instance],
    friends: {
      ...snapshot.friends,
      packs: [
        {
          instance: "mundo",
          owner: false,
          invite: "tris1abc",
          online: 0,
          updated: null,
          waiting: [],
          missing: 0,
          left_out: [],
        },
      ],
    },
  });
  render(<App />);
  fireEvent.click(await screen.findByRole("button", { name: "Gerenciar" }));
  fireEvent.click(await screen.findByRole("button", { name: "Ver alterações" }));
  expect(screen.getByText("Lithium 0.15")).toBeTruthy();
  const history = screen.getByRole("dialog", { name: "Alterações recebidas" });
  fireEvent.click(within(history).getByRole("button", { name: "Fechar" }));
  fireEvent.click(screen.getByRole("tab", { name: "Configurações" }));
  fireEvent.click(screen.getByRole("button", { name: "Criar atalho" }));
  expect(await screen.findByText("tri --play mundo")).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Adicionar ao menu" }));
  const target = { instance: "mundo", join: null, name: null };
  expect(api.setShortcut).toHaveBeenCalledWith(target, true);
  expect(await screen.findByRole("button", { name: "Remover do menu" })).toBeTruthy();
});

test("mostra o espaço usado e libera o que não tem uso", async () => {
  const instances = {
    mundo: { worlds: 3e9, mods: 5e8, packs: 0, screenshots: 0, other: 0 },
  };
  const unused = { versions: 1e9, java: 2e8, mods: 0 };
  vi.mocked(api.spaceUsage).mockResolvedValue({ instances, game: 1e9, unused });
  vi.mocked(api.cleanSpace).mockResolvedValue({
    instances,
    game: 1e9,
    unused: { versions: 0, java: 0, mods: 0 },
  });
  vi.mocked(api.snapshot).mockResolvedValue({ ...snapshot, instances: [instance] });
  render(<App />);
  fireEvent.click(await screen.findByRole("button", { name: "Preferências" }));
  fireEvent.click(await screen.findByRole("button", { name: "Ver uso" }));
  expect(await screen.findByText("5,7 GB")).toBeTruthy();
  expect(screen.getByText("Mundos: 3 GB, Mods: 500 MB")).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Liberar 1,2 GB" }));
  expect(await screen.findByText("1,2 GB liberados.")).toBeTruthy();
  const done = screen.getByRole("button", { name: "Nada a limpar" }) as HTMLButtonElement;
  expect(done.disabled).toBe(true);
});

test("oculta o IP na conexão com os amigos", async () => {
  vi.mocked(api.setHideIp).mockResolvedValue();
  const friends = { ...snapshot.friends, enabled: true, code: "tri-meu" };
  vi.mocked(api.snapshot).mockResolvedValue({ ...snapshot, friends });
  render(<App />);
  fireEvent.click(await screen.findByRole("button", { name: "Amigos" }));
  fireEvent.click(await screen.findByRole("button", { name: "Conexão direta" }));
  const hidden = screen.getByRole("radio", { name: "IP oculto" }) as HTMLInputElement;
  expect(hidden.checked).toBe(false);
  fireEvent.click(hidden);
  expect(api.setHideIp).toHaveBeenCalledWith(true);
});

test("procura o mod que impede o jogo de abrir", async () => {
  vi.mocked(api.fixProblem).mockResolvedValue();
  vi.mocked(api.snapshot).mockResolvedValue({
    ...snapshot,
    instances: [instance],
    problems: { mundo: [{ text: "O jogo fechou.", fixes: [{ kind: "search" }] }] },
  });
  render(<App />);
  fireEvent.click(await screen.findByRole("button", { name: "Ver soluções" }));
  fireEvent.click(screen.getByRole("button", { name: "Encontrar o mod com problema" }));
  expect(api.fixProblem).toHaveBeenCalledWith("mundo", { kind: "search" });
  expect(screen.queryByRole("dialog")).toBeNull();
});

test("leva a instância para outra versão do Minecraft", async () => {
  vi.mocked(api.versions).mockResolvedValue({
    versions: [
      { id: "1.12.2", type: "release" },
      { id: "17w31a", type: "snapshot" },
      { id: "1.9.4", type: "release" },
      { id: "1.8.9", type: "release" },
      { id: "1.7.10", type: "release" },
    ],
  });
  vi.mocked(api.migration).mockImplementation(async (_, minecraft) => ({
    loader: null,
    loader_missing: minecraft === "1.9.4",
    pack: null,
    items: [
      { title: "Lithium", kind: "mod", from: "1", to: "2" },
      { title: "Caseiro", kind: "mod", from: "", to: null },
    ],
  }));
  vi.mocked(api.migrateInstance).mockResolvedValue("mundo");
  vi.mocked(api.snapshot).mockResolvedValue({ ...snapshot, instances: [instance] });
  render(<App />);
  fireEvent.click(await screen.findByRole("button", { name: "Gerenciar" }));
  fireEvent.click(await screen.findByRole("tab", { name: "Configurações" }));
  fireEvent.click(screen.getByRole("button", { name: "Trocar versão" }));
  expect(await screen.findByText("Caseiro")).toBeTruthy();
  expect(screen.getByText("Sem versão compatível")).toBeTruthy();
  expect(screen.queryByRole("button", { name: "1.7.10" })).toBeNull();
  const create = () => screen.getByRole("button", { name: "Criar cópia" });
  fireEvent.click(screen.getByRole("button", { name: "1.9.4" }));
  expect((await screen.findByRole("alert")).textContent).toContain("Forge ainda não está");
  expect((create() as HTMLButtonElement).disabled).toBe(true);
  fireEvent.click(screen.getByRole("button", { name: "1.12.2" }));
  await screen.findByText("Caseiro");
  fireEvent.click(create());
  await vi.waitFor(() =>
    expect(api.migrateInstance).toHaveBeenCalledWith("mundo", "1.12.2", expect.any(String)),
  );
});

test("mostra os prints e usa um como fundo", async () => {
  const shots = ["a", "b"].map((name) => ({ instance: "mundo", file: `${name}.png`, taken: 1 }));
  vi.mocked(api.snapshot).mockResolvedValue({ ...snapshot, instances: [instance] });
  vi.mocked(api.listShots).mockResolvedValue(shots);
  vi.mocked(api.setBackground).mockResolvedValue();
  render(<App />);
  go("Capturas de tela");
  fireEvent.click((await screen.findAllByRole("button", { name: /Captura de Mundo/ }))[0]!);
  fireEvent.keyDown(screen.getByRole("dialog"), { key: "ArrowRight" });
  go("Definir como fundo");
  expect(api.setBackground).toHaveBeenCalledWith("mundo", "b.png");
  expect(await screen.findByRole("button", { name: "Fundo definido" })).toBeTruthy();
});

test("aplica uma skin guardada na conta", async () => {
  const account = { uuid: "u1", username: "Fulano" };
  const outfit = { id: "s1", name: "Terno", slim: true, image: "data:image/png;base64,AA" };
  vi.mocked(api.snapshot).mockResolvedValue({
    ...snapshot,
    accounts: { accounts: [account], active: "u1" },
  });
  vi.mocked(api.readSkin).mockResolvedValue({ skin: null, cape: null, slim: false, id: null });
  vi.mocked(api.listOutfits).mockResolvedValue([outfit]);
  vi.mocked(api.wearOutfit).mockRejectedValueOnce("sem internet").mockResolvedValue();
  render(<App />);
  fireEvent.click(await screen.findByRole("button", { name: "Skins" }));
  fireEvent.click(await screen.findByRole("button", { name: "Terno" }));
  go("Aplicar skin");
  expect((await screen.findByRole("alert")).textContent).toContain("sem internet");
  go("Aplicar skin");
  await vi.waitFor(() => expect(screen.getAllByRole("button", { name: "Em uso" })[0]).toBeTruthy());
  expect(await screen.findByText(/^Skin aplicada/)).toBeTruthy();
  expect(api.wearOutfit).toHaveBeenCalledWith("s1");
});

test("troca a capa e o modelo da skin", async () => {
  const cape = { id: "c1", name: "Migrator", active: true, image: "data:image/png;base64,AA" };
  vi.mocked(api.snapshot).mockResolvedValue({
    ...snapshot,
    accounts: { accounts: [{ uuid: "u2", username: "Fulana" }], active: "u2" },
  });
  vi.mocked(api.readSkin).mockResolvedValue({ skin: null, cape: null, slim: false, id: null });
  vi.mocked(api.listOutfits).mockResolvedValue([
    { id: "s1", name: "Terno", slim: true, image: "data:image/png;base64,AA" },
  ]);
  vi.mocked(api.listCapes).mockResolvedValue([cape]);
  vi.mocked(api.wearCape).mockResolvedValue();
  vi.mocked(api.setOutfitSlim).mockResolvedValue();
  render(<App />);
  fireEvent.click(await screen.findByRole("button", { name: "Skins" }));
  fireEvent.click(await screen.findByRole("button", { name: "Terno" }));
  expect(screen.getByRole<HTMLInputElement>("radio", { name: "Slim" }).checked).toBe(true);
  fireEvent.click(screen.getByRole("radio", { name: "Clássico" }));
  expect(api.setOutfitSlim).toHaveBeenCalledWith("s1", false);
  fireEvent.click(screen.getByRole("tab", { name: "Capas" }));
  fireEvent.click(await screen.findByRole("button", { name: "Sem capa" }));
  fireEvent.click(await screen.findByRole("button", { name: "Remover capa" }));
  expect(await screen.findByText("Capa removida.")).toBeTruthy();
  expect(api.wearCape).toHaveBeenCalledWith(null);
});

test("cria uma instância com loader e paisagem", async () => {
  vi.mocked(api.versions).mockResolvedValue({ versions: [{ id: "26.4.1", type: "release" }] });
  vi.mocked(api.loaderVersions).mockImplementation(async (kind) =>
    kind === "forge" ? [] : [{ version: "0.20.1", stable: true }],
  );
  vi.mocked(api.createInstance).mockResolvedValue("reino");
  render(<App />);
  fireEvent.click(await screen.findByRole("button", { name: "Nova instância" }));
  fireEvent.change(await screen.findByLabelText("Nome"), { target: { value: "Reino" } });
  expect(await screen.findByText("Indisponível")).toBeTruthy();
  expect(screen.getByRole<HTMLButtonElement>("button", { name: "Forge" }).disabled).toBe(true);
  go("Fabric");
  go("Neve");
  go("Criar");
  const loader = { kind: "fabric", version: "0.20.1" };
  await vi.waitFor(() =>
    expect(api.createInstance).toHaveBeenCalledWith("Reino", "26.4.1", loader, "neve"),
  );
});

test("atualiza só os mods marcados e avisa quando o Minecraft muda", async () => {
  const update = { sha1: "a", from: "1", notes: [], minecraft: null };
  vi.mocked(api.snapshot).mockResolvedValue({ ...snapshot, instances: [instance] });
  vi.mocked(api.readContent).mockResolvedValue({
    ...empty,
    items: [
      {
        kind: "mod",
        title: "Sodium",
        project: "p",
        path: "mods/a.jar",
        sha1: "a",
        version_number: "1",
        dependency: false,
        from_pack: false,
      },
    ],
  });
  vi.mocked(api.contentDetails).mockResolvedValue({});
  vi.mocked(api.contentUpdates).mockResolvedValue([
    { ...update, title: "Pacote", version: "p2", to: "2", sha1: null, minecraft: "26.4" },
    { ...update, title: "Sodium", version: "s2", to: "2" },
    { ...update, title: "Lithium", version: "l2", to: "2" },
  ]);
  vi.mocked(api.updateContent).mockResolvedValue(1);
  render(<App />);
  fireEvent.click(await screen.findByRole("button", { name: "Gerenciar" }));
  fireEvent.click(await screen.findByRole("button", { name: "3 atualizações" }));
  expect(screen.getByText(/Altera o Minecraft de 1.8.9 para 26.4/)).toBeTruthy();
  go("Atualizar Lithium");
  go("Atualizar");
  expect(await screen.findByText("1 item atualizado.")).toBeTruthy();
  expect(api.updateContent).toHaveBeenCalledWith("mundo", ["s2"]);
});

test("aplica um perfil de desempenho", async () => {
  vi.mocked(api.snapshot).mockResolvedValue({ ...snapshot, instances: [instance] });
  vi.mocked(api.listShots).mockResolvedValue([]);
  vi.mocked(api.performancePlan).mockResolvedValue({
    loader: null,
    mods: [{ slug: "sodium", title: "Sodium", state: "install" }],
  });
  vi.mocked(api.setPerformance).mockResolvedValue();
  render(<App />);
  fireEvent.click(await screen.findByRole("button", { name: "Gerenciar" }));
  fireEvent.click(await screen.findByRole("tab", { name: "Configurações" }));
  go("Escolher perfil");
  expect(await screen.findByText("Será instalado")).toBeTruthy();
  go("FPS máximo");
  go("Aplicar");
  await vi.waitFor(() => expect(api.setPerformance).toHaveBeenCalledWith("mundo", "fast"));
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

const world: api.FriendWorld = {
  id: "vila",
  name: "Vila",
  minecraft: "1.21.1",
  loader: { kind: "fabric", version: "0.20" },
  mods: 2,
};
const friend: api.Friend = {
  id: "abcdef",
  name: "Ana",
  uuid: null,
  bond: "friend",
  online: true,
  world,
};

test("aceita um pedido e adiciona um amigo pelo código", async () => {
  const received = { ...friend, id: "leo", name: "Leo", bond: "received" as const, world: null };
  vi.mocked(api.snapshot).mockResolvedValue({
    ...snapshot,
    friends: {
      enabled: true,
      hide_ip: false,
      code: "tri-meu",
      friends: [received],
      hosting: null,
      packs: [],
    },
  });
  vi.mocked(api.addFriend).mockResolvedValue();
  render(<App />);
  go("Amigos");
  fireEvent.click(await screen.findByRole("button", { name: "Aceitar Leo" }));
  expect(api.acceptFriend).toHaveBeenCalledWith("leo");
  fireEvent.change(screen.getByLabelText("Código do amigo"), { target: { value: "tri-ana" } });
  go("Adicionar");
  await vi.waitFor(() => expect(api.addFriend).toHaveBeenCalledWith("tri-ana"));
});

test("entra no mundo do amigo só depois de mostrar os mods que vêm dele", async () => {
  vi.mocked(api.snapshot).mockResolvedValue({
    ...snapshot,
    can_play: true,
    friends: {
      enabled: true,
      hide_ip: false,
      code: "tri-meu",
      friends: [friend],
      hosting: null,
      packs: [],
    },
  });
  vi.mocked(api.friendEntry).mockResolvedValue({
    world,
    choices: [],
    copied: null,
    mods: 2,
    direct: ["privado.jar"],
  });
  vi.mocked(api.copyFriend).mockResolvedValue("vila-2");
  vi.mocked(api.play).mockResolvedValue();
  render(<App />);
  go("Amigos");
  fireEvent.click(await screen.findByRole("button", { name: "Entrar" }));
  expect(await screen.findByText("privado.jar")).toBeTruthy();
  go("Aceitar mods e entrar");
  await vi.waitFor(() =>
    expect(api.play).toHaveBeenCalledWith("vila-2", { kind: "friend", target: "abcdef" }),
  );
  expect(api.copyFriend).toHaveBeenCalledWith("abcdef", null, ["privado.jar"]);
});

test("entra com a própria instância quando os mods são os mesmos", async () => {
  vi.mocked(api.snapshot).mockResolvedValue({
    ...snapshot,
    can_play: true,
    instances: [instance],
    friends: {
      enabled: true,
      hide_ip: false,
      code: "tri-meu",
      friends: [friend],
      hosting: null,
      packs: [],
    },
  });
  vi.mocked(api.friendEntry).mockResolvedValue({
    world,
    choices: [{ id: "mundo", same: true }],
    copied: null,
    mods: 2,
    direct: ["privado.jar"],
  });
  vi.mocked(api.play).mockResolvedValue();
  render(<App />);
  // O mundo do amigo também aparece na página inicial.
  fireEvent.click(await screen.findByRole("button", { name: /Mundo de Ana/ }));
  await screen.findByText("Mesmos mods");
  const dialog = within(screen.getByRole("dialog"));
  fireEvent.click(dialog.getByRole("button", { name: "Entrar" }));
  await vi.waitFor(() =>
    expect(api.play).toHaveBeenCalledWith("mundo", { kind: "friend", target: "abcdef" }),
  );
  expect(api.copyFriend).not.toHaveBeenCalled();
});

test("o painel sobre o jogo mostra os amigos e entra no mundo escolhido", async () => {
  const playing = { ...instance, id: "outra", name: "Outra" };
  vi.mocked(api.snapshot).mockResolvedValue({
    ...snapshot,
    can_play: true,
    instances: [instance, playing],
    status: { outra: "running" },
    friends: {
      enabled: true,
      hide_ip: false,
      code: "tri-meu",
      friends: [friend],
      hosting: "outra",
      packs: [],
    },
  });
  vi.mocked(api.closeOverlay).mockResolvedValue();
  vi.mocked(api.play).mockResolvedValue();
  vi.mocked(api.friendEntry).mockResolvedValue({
    world,
    choices: [
      { id: "outra", same: true },
      { id: "mundo", same: false },
    ],
    copied: null,
    mods: 2,
    direct: [],
  });
  render(<Overlay />);
  fireEvent.click(await screen.findByRole("tab", { name: "Amigos" }));
  expect(await screen.findByText("1 online")).toBeTruthy();
  expect(screen.getByText("Seus amigos podem entrar em Outra.")).toBeTruthy();
  go("Entrar no mundo de Ana");
  // Uma instância em execução não pode abrir de novo.
  expect(await screen.findByText(/Feche o jogo/)).toBeTruthy();
  const enter = screen.getByRole<HTMLButtonElement>("button", { name: "Entrar" });
  expect(enter.disabled).toBe(true);
  // Com a entrada aberta, Esc não fecha o painel.
  fireEvent.keyDown(window, { key: "Escape" });
  expect(api.closeOverlay).not.toHaveBeenCalled();
  go("Mundo");
  fireEvent.click(enter);
  await vi.waitFor(() => expect(api.closeOverlay).toHaveBeenCalledOnce());
  expect(api.play).toHaveBeenCalledWith("mundo", { kind: "friend", target: "abcdef" });
});

test("com o jogo aberto, mods esperam o reinício e os do modpack ficam", async () => {
  const item = {
    kind: "mod" as const,
    title: "Do modpack",
    path: "mods/pack.jar",
    sha1: "abc",
    project: null,
    version_number: "1",
    dependency: false,
    from_pack: true,
  };
  const mine = { ...item, title: "Meu", path: "mods/meu.jar", sha1: "def", from_pack: false };
  const running = { ...snapshot, instances: [instance], status: { mundo: "running" as const } };
  vi.mocked(api.snapshot).mockResolvedValue(running);
  vi.mocked(api.contentDetails).mockResolvedValue({});
  vi.mocked(api.readContent).mockResolvedValue({ ...empty, items: [item, mine] });
  vi.mocked(api.addRunning).mockResolvedValue({ queued: true, reload_key: null, missing: null });
  vi.mocked(api.removeRunning).mockResolvedValue();
  vi.mocked(api.restartGame).mockResolvedValue();
  render(<Overlay />);
  fireEvent.click(await screen.findByRole("button", { name: "Instalar Projeto" }));
  expect(await screen.findByText(/Projeto será aplicado quando o jogo reiniciar/)).toBeTruthy();
  expect(api.addRunning).toHaveBeenCalledWith("mundo", "p1", "Projeto");
  expect(screen.queryByRole("button", { name: "Reiniciar e aplicar" })).toBeNull();

  vi.mocked(api.readContent).mockResolvedValue({
    ...empty,
    items: [item, mine],
    pending: { add: [], remove: ["mods/meu.jar"], switch: {} },
  });
  fireEvent.click(screen.getByRole("tab", { name: "Instalados" }));
  expect(screen.queryByRole("button", { name: "Remover Do modpack" })).toBeNull();
  go("Remover Meu");
  expect(await screen.findByText("Sai ao reiniciar")).toBeTruthy();
  expect(api.removeRunning).toHaveBeenCalledWith("mundo", "mods/meu.jar");
  expect(screen.getByText(/desaparecem do mundo/)).toBeTruthy();
  go("Reiniciar e aplicar");
  expect(await screen.findByText("Reiniciando o jogo")).toBeTruthy();
  expect(api.restartGame).toHaveBeenCalledWith("mundo");
});

test("diz como ver o shader e oferece o mod que falta", async () => {
  vi.mocked(api.snapshot).mockResolvedValue({
    ...snapshot,
    instances: [instance],
    status: { mundo: "running" },
  });
  vi.mocked(api.contentDetails).mockResolvedValue({});
  vi.mocked(api.addRunning).mockResolvedValueOnce({
    queued: false,
    reload_key: "key.keyboard.r",
    missing: null,
  });
  render(<Overlay />);
  fireEvent.click(await screen.findByRole("tab", { name: "Shaders" }));
  fireEvent.click(await screen.findByRole("button", { name: "Instalar Projeto" }));
  expect(await screen.findByText(/Volte ao jogo e pressione R\./)).toBeTruthy();

  vi.mocked(api.addRunning).mockResolvedValue({ queued: false, reload_key: null, missing: "iris" });
  go("Instalar Projeto");
  expect(await screen.findByText(/exigem o mod Iris/)).toBeTruthy();
  go("Adicionar");
  await vi.waitFor(() => expect(api.addRunning).toHaveBeenLastCalledWith("mundo", "iris", "Iris"));
});

test("um mod na fila aparece na busca, e desativar espera o reinício", async () => {
  const mine = {
    kind: "mod" as const,
    title: "Meu",
    path: "mods/meu.jar",
    sha1: "def",
    project: "outro",
    version_number: "1",
    dependency: false,
    from_pack: false,
  };
  const pack = { ...mine, title: "Do modpack", path: "mods/pack.jar", sha1: "abc" };
  const queued = { ...mine, title: "Projeto", path: "mods/p1.jar", sha1: "ghi", project: "p1" };
  const items = [mine, { ...pack, from_pack: true }];
  vi.mocked(api.snapshot).mockResolvedValue({
    ...snapshot,
    instances: [instance],
    status: { mundo: "running" },
  });
  vi.mocked(api.contentDetails).mockResolvedValue({});
  vi.mocked(api.switchRunning).mockResolvedValue();
  vi.mocked(api.readContent).mockResolvedValue({
    ...empty,
    items,
    pending: { add: [queued], remove: [], switch: {} },
  });
  render(<Overlay />);
  const button = await screen.findByRole("button", { name: "Na fila Projeto" });
  expect(button).toHaveProperty("disabled", true);

  vi.mocked(api.readContent).mockResolvedValue({
    ...empty,
    items,
    pending: { add: [queued], remove: [], switch: { "mods/meu.jar": false } },
  });
  fireEvent.click(screen.getByRole("tab", { name: "Instalados" }));
  expect(screen.queryByRole("button", { name: "Desativar Do modpack" })).toBeNull();
  expect(screen.queryByRole("button", { name: "Desativar Projeto" })).toBeNull();
  go("Desativar Meu");
  expect(await screen.findByText("Desativa ao reiniciar")).toBeTruthy();
  expect(api.switchRunning).toHaveBeenCalledWith("mundo", "mods/meu.jar", false);
  expect(screen.getByText("2 alterações prontas")).toBeTruthy();
  expect(screen.getByRole("button", { name: "Ativar Meu" })).toBeTruthy();
});
