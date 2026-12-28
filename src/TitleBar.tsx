import { getCurrentWindow } from "@tauri-apps/api/window";
import type { ReactNode } from "react";
import { closeIcon, logo, maximizeIcon, minimizeIcon } from "./icons";

function WindowButton(props: { label: string; onClick: () => void; children: ReactNode }) {
  return (
    <button
      type="button"
      aria-label={props.label}
      onClick={props.onClick}
      className="grid size-7 place-items-center rounded-md text-white/70 transition-colors hover:bg-white/15 hover:text-white"
    >
      {props.children}
    </button>
  );
}

export function TitleBar({ tiling }: { tiling: boolean }) {
  return (
    <header
      data-tauri-drag-region
      className="on-dark relative z-10 flex h-11 shrink-0 items-center justify-between pr-2.5 pl-6 text-white"
    >
      <span className="pointer-events-none flex items-center gap-3.5 display text-[13px]">
        {logo}
        Tri Launcher
      </span>
      <div className="flex gap-0.5">
        {!tiling && (
          <>
            <WindowButton label="Minimizar" onClick={() => void getCurrentWindow().minimize()}>
              {minimizeIcon}
            </WindowButton>
            <WindowButton
              label="Maximizar"
              onClick={() => void getCurrentWindow().toggleMaximize()}
            >
              {maximizeIcon}
            </WindowButton>
          </>
        )}
        <WindowButton label="Fechar" onClick={() => void getCurrentWindow().close()}>
          {closeIcon}
        </WindowButton>
      </div>
    </header>
  );
}
