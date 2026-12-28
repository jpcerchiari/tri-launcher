import { getCurrentWindow } from "@tauri-apps/api/window";
import type { ReactNode } from "react";
import { closeIcon, maximizeIcon, minimizeIcon } from "./icons";

function WindowButton(props: { label: string; onClick: () => void; children: ReactNode }) {
  return (
    <button
      type="button"
      aria-label={props.label}
      onClick={props.onClick}
      className="grid size-7 place-items-center rounded-md text-muted transition-colors hover:bg-hover hover:text-text"
    >
      {props.children}
    </button>
  );
}

export function TitleBar({ tiling }: { tiling: boolean }) {
  return (
    <header
      data-tauri-drag-region
      className="flex h-10 shrink-0 items-center justify-between pr-1.5 pl-4"
    >
      <span className="pointer-events-none text-[13px] font-semibold">Tru Launcher</span>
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
