import { getCurrentWindow } from "@tauri-apps/api/window";
import type { ReactNode } from "react";
import { type Snapshot, openRelease, restart } from "./api";
import { closeIcon, logo, maximizeIcon, minimizeIcon } from "./icons";
import type { Run } from "./useLauncher";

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

/** Aviso de versão nova; some quando não há o que fazer. */
function UpdateButton({ data, run }: { data: Snapshot; run: Run }) {
  const { update } = data;
  if (update.state !== "ready" && update.state !== "available") return null;
  const ready = update.state === "ready";
  const busy = ready && Object.keys(data.status).length > 0;
  return (
    <button
      type="button"
      disabled={busy}
      title={busy ? "Aguarde o término do jogo ou da instalação" : `Versão ${update.version}`}
      onClick={() => void run(ready ? restart() : openRelease())}
      className="mr-2 h-7 rounded-md bg-accent px-3 text-xs font-bold text-on-accent transition-opacity hover:opacity-90 disabled:opacity-50"
    >
      {ready ? "Reiniciar para atualizar" : `Baixar versão ${update.version}`}
    </button>
  );
}

export function TitleBar({ data, run }: { data: Snapshot | null; run: Run }) {
  const tiling = data?.tiling ?? true;
  return (
    <header
      data-tauri-drag-region
      className="on-dark relative z-10 flex h-11 shrink-0 items-center justify-between pr-2.5 pl-6 text-white"
    >
      <span className="pointer-events-none flex items-center gap-3.5 display text-[13px]">
        {logo}
        Tri Launcher
      </span>
      <div className="flex items-center gap-0.5">
        {data && <UpdateButton data={data} run={run} />}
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
