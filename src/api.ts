import { invoke } from "@tauri-apps/api/core";

export type Theme = "system" | "light" | "dark";
export type Status = "installing" | "running";

export interface GameConfig {
  keys: Record<string, string>;
  language: string | null;
  mouse_sensitivity: number | null;
  fov: number | null;
  render_distance: number | null;
  max_fps: number | null;
  gui_scale: number | null;
  vsync: boolean | null;
  fullscreen: boolean | null;
  volumes: Record<string, number>;
  memory_mb: number | null;
  jvm_args: string[];
}

export type LoaderKind = "fabric" | "quilt" | "neoforge" | "forge";

export interface Loader {
  kind: LoaderKind;
  version: string;
}

export type ProjectType = "mod" | "modpack" | "resourcepack" | "shader";

export interface Hit {
  project_id: string;
  title: string;
  description: string;
  author: string;
  downloads: number;
  icon_url: string | null;
  color: number | null;
  featured_gallery: string | null;
  gallery: string[];
  display_categories: string[];
}

/** O que o Modrinth diz de um item instalado. */
export interface Details {
  id: string;
  title: string;
  description: string;
  icon_url: string | null;
}

export interface ContentItem {
  kind: ProjectType;
  title: string;
  path: string;
  sha1: string;
  project: string | null;
  version_number: string;
  dependency: boolean;
  from_pack: boolean;
  /** Fica guardado, mas o jogo não o carrega. */
  disabled?: boolean;
}

export interface InstanceContent {
  pack: { title: string; version_number: string } | null;
  items: ContentItem[];
  can_undo: boolean;
  /** Mods à espera de o jogo fechar; `remove` traz caminhos. */
  pending: { add: ContentItem[]; remove: string[]; switch: Record<string, boolean> };
  /** Caminho do shader em uso. */
  shader: string | null;
}

/** Resultado de uma mudança com o jogo aberto. */
export interface Outcome {
  /** Há mods que só entram quando o jogo abrir de novo. */
  queued: boolean;
  /** Tecla que faz o jogo trocar de shader agora. */
  reload_key: string | null;
  /** Projeto que falta para usar shaders. */
  missing: string | null;
}

export interface Instance {
  id: string;
  name: string;
  version: string;
  loader: Loader | null;
  memory_mb: number | null;
  jvm_args: string[];
  last_played: number | null;
  /** Segundos de jogo. */
  played: number;
  /** Muda a cada troca do print de fundo. */
  background: number | null;
  /** Paisagem escolhida; sem ela, vale a sorteada pelo ID. */
  biome: string | null;
  /** Último perfil de desempenho aplicado. */
  performance: Level | null;
  new: boolean;
}

export type Level = "quality" | "balanced" | "fast";

/** O que aconteceria com a instância em outra versão do Minecraft. */
export interface Migration {
  loader: Loader | null;
  loader_missing: boolean;
  /** Sem `to`, o modpack não existe para ela. */
  pack: { title: string; from: string; to: string | null } | null;
  /** Mods sem `to` entram desativados. */
  items: { title: string; kind: ProjectType; from: string; to: string | null }[];
}

export const migration = (id: string, minecraft: string) =>
  invoke<Migration>("migration", { id, minecraft });
/** Cria a cópia e devolve o ID dela. */
export const migrateInstance = (id: string, minecraft: string, biome: string) =>
  invoke<string>("migrate_instance", { id, minecraft, biome });

export interface PerformancePlan {
  /** Loader que será instalado junto. */
  loader: Loader | null;
  mods: { slug: string; title: string; state: "installed" | "install" | "unavailable" }[];
}

export interface ContentUpdate {
  /** Ausente no modpack. */
  sha1: string | null;
  title: string;
  from: string;
  /** Identificador da versão nova. */
  version: string;
  to: string;
  /** Minecraft que o modpack passa a usar. */
  minecraft: string | null;
  notes: { version: string; text: string }[];
}

/** Mundo aberto para LAN por um amigo. */
export interface FriendWorld {
  id: string;
  name: string;
  minecraft: string;
  loader: Loader | null;
  mods: number;
}

export interface Friend {
  id: string;
  /** Vazio enquanto a pessoa não responde ou não tem conta. */
  name: string;
  uuid: string | null;
  bond: "friend" | "sent" | "received";
  online: boolean;
  world: FriendWorld | null;
}

export interface DirectFile {
  name: string;
  sha1: string;
}

/** O modpack compartilhado de uma instância. */
export interface SharedPack {
  instance: string;
  /** Criado neste computador. */
  owner: boolean;
  invite: string;
  online: number;
  /** Última alteração, em segundos. */
  updated: number | null;
  /** Mods de fora do Modrinth que esperam aprovação. */
  waiting: DirectFile[];
  /** Aprovados, mas sem ninguém online para enviá-los. */
  missing: number;
  /** Arquivos que não podem ser compartilhados. */
  left_out: string[];
}

export interface FriendsView {
  enabled: boolean;
  /** Conecta pelo retransmissor, sem mostrar o IP aos amigos. */
  hide_ip: boolean;
  /** O código que se passa aos amigos. */
  code: string | null;
  friends: Friend[];
  /** Instância cujo mundo está aberto para os amigos. */
  hosting: string | null;
  packs: SharedPack[];
}

/** Com o que dá para entrar no mundo de um amigo. */
export interface FriendEntry {
  world: FriendWorld;
  /** A mais indicada primeiro. */
  choices: { id: string; same: boolean }[];
  /** Cópia já feita da instância dele, que seria atualizada. */
  copied: string | null;
  mods: number;
  /** Mods que viriam do computador do amigo, e não do Modrinth. */
  direct: string[];
}

/** Mundo (pasta), servidor (endereço) ou amigo onde entrar ao abrir o jogo. */
export interface Join {
  kind: "world" | "server" | "friend";
  target: string;
}

export interface Place {
  instance: string;
  join: Join;
  name: string;
  icon: string | null;
  last_played: number | null;
  /** O jogo abre já dentro dele, sem passar pelo menu. */
  direct: boolean;
}

export interface Players {
  online: number;
  max: number;
  icon: string | null;
}

export interface Shot {
  instance: string;
  file: string;
  taken: number;
}

/** Endereço que o Rust atende com a imagem do print. */
export function shotUrl(size: "thumb" | "full", { instance, file, taken }: Shot) {
  return `shot://localhost/${size}/${encodeURIComponent(instance)}/${encodeURIComponent(file)}?${taken}`;
}

/** Print que a pessoa pôs de fundo na instância. */
export function backgroundOf({ id, background }: Instance, small = false) {
  if (!background) return undefined;
  return `shot://localhost/background${small ? "-small" : ""}/${encodeURIComponent(id)}?${background}`;
}

export interface Skin {
  skin: string | null;
  cape: string | null;
  slim: boolean;
  /** A mesma de `Outfit`, quando a skin está guardada. */
  id: string | null;
}

export interface Cape {
  id: string;
  name: string;
  active: boolean;
  image: string;
}

/** Skin guardada no guarda-roupa. */
export interface Outfit {
  id: string;
  name: string;
  slim: boolean;
  image: string;
}

export interface Account {
  uuid: string;
  username: string;
}

export interface Bedrock {
  engine: "managed" | "umu" | "command";
  exe: string;
  proton: string;
  command: string;
  prefix: string;
}

export interface Imported {
  name: string;
  kind: "resource" | "behavior" | "skin" | "world";
}

export interface Snapshot {
  /** Última versão do launcher com as novidades vistas. */
  seen_version: string | null;
  tiling: boolean;
  total_memory_mb: number;
  can_login: boolean;
  can_play: boolean;
  accounts: { accounts: Account[]; active: string | null };
  config: GameConfig;
  sounds: boolean;
  /** Se mostra avisos por cima do jogo. */
  notices: boolean;
  /** `null` em builds sem o aplicativo do Discord. */
  discord: boolean | null;
  bedrock: Bedrock;
  bedrock_missing: string | null;
  protons: string[];
  instances: Instance[];
  status: Record<string, Status>;
  errors: Record<string, string>;
  problems: Record<string, Problem[]>;
  version: string;
  can_update: boolean;
  /** Se está no menu de aplicativos; nulo fora do AppImage. */
  in_menu: boolean | null;
  friends: FriendsView;
  /** Comando do painel sobre o jogo; `null` se o sistema não o permite. */
  overlay: string | null;
  update: Update;
}

export type Fix =
  | { kind: "install"; project: string; title: string }
  | { kind: "remove"; path: string; title: string }
  | { kind: "memory"; mb: number }
  | { kind: "resetargs" }
  | { kind: "disable"; paths: string[]; title: string }
  | { kind: "search" }
  | { kind: "undo" };

export interface Problem {
  text: string;
  fixes: Fix[];
}

/** Atualização do launcher. Em `ready`, basta reiniciar. */
export type Update =
  | { state: "none" }
  | { state: "downloading" | "ready"; version: string }
  | { state: "available"; version: string; page: string };

export interface Progress {
  id: string;
  stage: "java" | "game" | "loader" | "assets" | "content" | "search" | "engine" | "bedrock";
  done: number;
  total: number;
  bytes: number;
}

export interface GameVersion {
  id: string;
  type: string;
}

export const snapshot = () => invoke<Snapshot>("snapshot");
export const versions = () => invoke<{ versions: GameVersion[] }>("versions");
export const saveTheme = (theme: Theme) => invoke<void>("set_theme", { theme });
export const saveDiscord = (shown: boolean) => invoke<void>("set_discord", { shown });
export const saveNotices = (shown: boolean) => invoke<void>("set_notices", { shown });
export const saveSounds = (sounds: boolean) => invoke<void>("set_sounds", { sounds });
export const saveBedrock = (bedrock: Bedrock) => invoke<void>("set_bedrock", { bedrock });
export const playBedrock = () => invoke<void>("play_bedrock");
export const installBedrock = () => invoke<void>("install_bedrock");
export const pickBedrock = (folder: boolean) => invoke<string | null>("pick_bedrock", { folder });
export const importBedrock = () => invoke<Imported[]>("import_bedrock");
export const saveConfig = (config: GameConfig) => invoke<void>("set_config", { config });
export const loaderVersions = (kind: LoaderKind, minecraft: string) =>
  invoke<{ version: string; stable: boolean }[]>("loader_versions", { kind, minecraft });
export const createInstance = (
  name: string,
  version: string,
  loader: Loader | null,
  biome: string,
) => invoke<string>("create_instance", { name, version, loader, biome });
export const search = (
  query: string,
  kind: ProjectType,
  instance: string | null,
  category: string | null,
  offset: number,
) =>
  invoke<{ hits: Hit[]; total_hits: number }>("search", {
    query,
    kind,
    instance,
    category,
    offset,
  });
export const readContent = (id: string) => invoke<InstanceContent>("content", { id });
/** Detalhes por SHA-1. */
export const contentDetails = (id: string) =>
  invoke<Record<string, Details>>("content_details", { id });
export const addContent = (id: string, project: string) =>
  invoke<void>("add_content", { id, project });
export const removeContent = (id: string, path: string) =>
  invoke<void>("remove_content", { id, path });
export const setEnabled = (id: string, path: string, enabled: boolean) =>
  invoke<void>("set_enabled", { id, path, enabled });
export const addRunning = (id: string, project: string, title: string) =>
  invoke<Outcome>("add_running", { id, project, title });
export const switchRunning = (id: string, path: string, enabled: boolean) =>
  invoke<void>("switch_running", { id, path, enabled });
export const removeRunning = (id: string, path: string) =>
  invoke<void>("remove_running", { id, path });
export const useShader = (id: string, path: string) => invoke<Outcome>("use_shader", { id, path });
export const restartGame = (id: string) => invoke<void>("restart_game", { id });
export const contentUpdates = (id: string) => invoke<ContentUpdate[]>("content_updates", { id });
export const updateContent = (id: string, versions: string[]) =>
  invoke<number>("update_content", { id, versions });
export const performancePlan = (id: string) => invoke<PerformancePlan>("performance_plan", { id });
export const setPerformance = (id: string, level: Level) =>
  invoke<void>("set_performance", { id, level });
export const undoContent = (id: string) => invoke<void>("undo_content", { id });
/** O que foi para o arquivo; `null` se a pessoa cancelar. */
export const shareInstance = (id: string, configs: boolean) =>
  invoke<{ linked: number; copied: number } | null>("share_instance", { id, configs });
export interface SharedCode {
  code: string;
  pack: string | null;
  /** Itens no código, sem contar os do modpack. */
  items: number;
  /** Arquivos que não estão no Modrinth. */
  left_out: string[];
}
export interface CodeItem {
  kind: ProjectType;
  title: string;
  icon_url: string | null;
  version_number: string;
}
export interface CodePreview {
  name: string;
  minecraft: string;
  loader: LoaderKind | null;
  pack: CodeItem | null;
  items: CodeItem[];
  /** Itens que saíram do Modrinth. */
  missing: number;
  /** É um convite para um modpack compartilhado. */
  shared: boolean;
  direct: DirectFile[];
}
export const shareCode = (id: string) => invoke<SharedCode>("share_code", { id });
export const readCode = (code: string) => invoke<CodePreview>("read_code", { code });
/** `approved` são os SHA-1 dos mods de fora do Modrinth que a pessoa viu. */
export const importCode = (code: string, biome: string, approved: string[]) =>
  invoke<string>("import_code", { code, biome, approved });
/** O que uma versão do modpack compartilhado mudou. */
export interface PackChanges {
  when: number;
  summary: string;
  game: string | null;
  pack: string | null;
  added: string[];
  updated: string[];
  removed: string[];
  /** Itens da própria pessoa sem versão para o jogo novo. */
  disabled: string[];
}

export const packChanges = (id: string) => invoke<PackChanges[]>("pack_changes", { id });
export const seenNews = () => invoke<void>("seen_news");

/** O que um atalho abre; sem `join`, o menu principal do jogo. */
export interface ShortcutTarget {
  instance: string;
  join: Join | null;
  name: string | null;
}

export interface Shortcut {
  command: string | null;
  in_menu: boolean;
}

export const shortcut = (target: ShortcutTarget) => invoke<Shortcut>("shortcut", { target });
export const setShortcut = (target: ShortcutTarget, on: boolean) =>
  invoke<void>("set_shortcut", { target, on });
export const sharePack = (id: string) => invoke<void>("share_pack", { id });
export const leavePack = (id: string) => invoke<void>("leave_pack", { id });
export const approvePack = (id: string, hashes: string[]) =>
  invoke<void>("approve_pack", { id, hashes });
export const importInstance = () => invoke<string | null>("import_instance");
export const installPack = (project: string, title: string) =>
  invoke<string>("install_pack", { project, title });
export const updateInstance = (
  id: string,
  changes: { name: string; memoryMb: number | null; jvmArgs: string[] },
) => invoke<void>("update_instance", { id, ...changes });
export const duplicateInstance = (id: string) => invoke<string>("duplicate_instance", { id });
export const deleteInstance = (id: string) => invoke<void>("delete_instance", { id });
export const openInstanceFolder = (id: string) => invoke<void>("open_instance_folder", { id });
export const applyConfig = (id: string) => invoke<void>("apply_config", { id });
export const play = (id: string, join: Join | null = null) => invoke<void>("play", { id, join });
/** Sem instância, os recentes de todas. */
export const listPlaces = (id: string | null) => invoke<Place[]>("list_places", { id });
export const pingServer = (address: string) => invoke<Players>("ping_server", { address });
export const listOutfits = () => invoke<Outfit[]>("list_outfits");
/** Skins de arquivos; `null` se a pessoa cancelar. */
export const pickOutfits = () => invoke<string | null>("pick_outfits");
export const outfitOfPlayer = (name: string) => invoke<string>("outfit_of_player", { name });
export const keepCurrentSkin = ({ uuid, username }: Account) =>
  invoke<string>("keep_current_skin", { uuid, name: username });
export const setOutfitSlim = (id: string, slim: boolean) =>
  invoke<void>("set_outfit_slim", { id, slim });
export const removeOutfit = (id: string) => invoke<void>("remove_outfit", { id });
/** Capas que a conta em uso possui. */
export const listCapes = () => invoke<Cape[]>("list_capes");
export const wearCape = (cape: Cape | null) =>
  invoke<void>("wear_cape", { id: cape?.id ?? null, image: cape?.image ?? null });
export const wearOutfit = (id: string) => invoke<void>("wear_outfit", { id });
export const listShots = () => invoke<Shot[]>("list_shots");
export const deleteShot = ({ instance, file }: Shot) =>
  invoke<void>("delete_shot", { id: instance, file });
export const showShot = ({ instance, file }: Shot) =>
  invoke<void>("show_shot", { id: instance, file });
/** Sem arquivo, volta à paisagem. */
export const setBackground = (id: string, file: string) =>
  invoke<void>("set_background", { id, file, biome: null });
export const setBiome = (id: string, biome: string) =>
  invoke<void>("set_background", { id, file: null, biome });
export const closeOverlay = () => invoke<void>("close_overlay");
export const showLauncher = () => invoke<void>("show_launcher");
export const setFriends = (enabled: boolean) => invoke<void>("set_friends", { enabled });
/** Bytes de cada parte de uma instância. */
export interface SpaceParts {
  worlds: number;
  mods: number;
  packs: number;
  screenshots: number;
  other: number;
}

export interface SpaceUsage {
  instances: Record<string, SpaceParts>;
  /** Jogo, loaders e Java em uso. */
  game: number;
  /** O que a limpeza libera. */
  unused: { versions: number; java: number; mods: number };
}

export const spaceUsage = () => invoke<SpaceUsage>("space_usage");
/** Apaga o que nenhuma instância usa e mede de novo. */
export const cleanSpace = () => invoke<SpaceUsage>("clean_space");
export const setHideIp = (hide: boolean) => invoke<void>("set_hide_ip", { hide });
export const addFriend = (code: string) => invoke<void>("add_friend", { code });
export const acceptFriend = (id: string) => invoke<void>("accept_friend", { id });
export const removeFriend = (id: string) => invoke<void>("remove_friend", { id });
export const friendEntry = (id: string) => invoke<FriendEntry>("friend_entry", { id });
/** Copia os mods do amigo e devolve a instância. */
export const copyFriend = (id: string, copied: string | null, approved: string[]) =>
  invoke<string>("copy_friend", { id, copied, approved });
export const fixProblem = (id: string, fix: Fix) => invoke<void>("fix_problem", { id, fix });
export const stop = (id: string) => invoke<void>("stop", { id });
export const readLog = (id: string) => invoke<string[]>("log", { id });
export const login = () => invoke<{ code: string; url: string }>("login");
export const cancelLogin = () => invoke<void>("cancel_login");
export const setActiveAccount = (uuid: string) => invoke<void>("set_active_account", { uuid });
/** Skin guardada ou, com `refresh`, a atual. */
export const readSkin = (uuid: string, refresh: boolean) =>
  invoke<Skin | null>("read_skin", { uuid, refresh });
export const removeAccount = (uuid: string) => invoke<void>("remove_account", { uuid });
export const addToMenu = () => invoke<void>("add_to_menu");
export const checkUpdate = () => invoke<void>("check_update");
export const restart = () => invoke<void>("restart");
export const openRelease = () => invoke<void>("open_release");
export const uiReady = () => invoke<void>("ui_ready");
