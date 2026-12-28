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

export interface Instance {
  id: string;
  name: string;
  version: string;
  memory_mb: number | null;
  jvm_args: string[];
  last_played: number | null;
  new: boolean;
}

export interface Account {
  uuid: string;
  username: string;
}

export interface Snapshot {
  tiling: boolean;
  total_memory_mb: number;
  can_login: boolean;
  can_play: boolean;
  accounts: { accounts: Account[]; active: string | null };
  config: GameConfig;
  instances: Instance[];
  status: Record<string, Status>;
  errors: Record<string, string>;
}

export interface Progress {
  id: string;
  stage: "java" | "game" | "assets";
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
export const saveConfig = (config: GameConfig) => invoke<void>("set_config", { config });
export const createInstance = (name: string, version: string) =>
  invoke<string>("create_instance", { name, version });
export const updateInstance = (
  id: string,
  changes: { name: string; memoryMb: number | null; jvmArgs: string[] },
) => invoke<void>("update_instance", { id, ...changes });
export const duplicateInstance = (id: string) => invoke<string>("duplicate_instance", { id });
export const deleteInstance = (id: string) => invoke<void>("delete_instance", { id });
export const openInstanceFolder = (id: string) => invoke<void>("open_instance_folder", { id });
export const applyConfig = (id: string) => invoke<void>("apply_config", { id });
export const play = (id: string) => invoke<void>("play", { id });
export const stop = (id: string) => invoke<void>("stop", { id });
export const readLog = (id: string) => invoke<string[]>("log", { id });
export const login = () => invoke<{ code: string; url: string }>("login");
export const cancelLogin = () => invoke<void>("cancel_login");
export const setActiveAccount = (uuid: string) => invoke<void>("set_active_account", { uuid });
export const removeAccount = (uuid: string) => invoke<void>("remove_account", { uuid });
export const uiReady = () => invoke<void>("ui_ready");
