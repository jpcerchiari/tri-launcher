import { invoke } from "@tauri-apps/api/core";

export type Theme = "system" | "light" | "dark";

export interface Bootstrap {
  theme: Theme;
  tiling: boolean;
}

export const bootstrap = () => invoke<Bootstrap>("bootstrap");
export const saveTheme = (theme: Theme) => invoke<void>("set_theme", { theme });
export const uiReady = () => invoke<void>("ui_ready");
