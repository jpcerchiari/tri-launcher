import { useEffect, useState } from "react";
import { type Shortcut, type ShortcutTarget, setShortcut, shortcut } from "./api";
import type { BiomeName } from "./scene";
import { Button, Dialog } from "./ui";
import type { Run } from "./useLauncher";

/** Linhas de um atalho para a configuração do Hyprland, que tem dois formatos. */
export function KeyLines({ command, keyName = "F1" }: { command: string; keyName?: string }) {
  const [copied, setCopied] = useState<string | null>(null);
  const lines = {
    ".conf": `bind = SUPER, ${keyName}, exec, ${command.replaceAll("#", "##")}`,
    ".lua": `hl.bind("SUPER + ${keyName}", hl.dsp.exec_cmd(${JSON.stringify(command)}))`,
  };
  return (
    <ul className="grid grid-cols-1 gap-2">
      {Object.entries(lines).map(([format, line]) => (
        <li key={format} className="flex items-center gap-3">
          <span className="w-10 shrink-0 text-[13px] font-bold">{format}</span>
          <code className="min-w-0 flex-1 truncate rounded-md bg-bg px-3 py-2 text-[13px] select-text">
            {line}
          </code>
          <Button
            aria-label={`Copiar atalho ${format}`}
            onClick={() =>
              void navigator.clipboard.writeText(line).then(() => {
                setCopied(format);
                setTimeout(() => setCopied(null), 2000);
              })
            }
          >
            {copied === format ? "Copiado" : "Copiar"}
          </Button>
        </li>
      ))}
    </ul>
  );
}

/** Atalho para abrir direto uma instância, um mundo ou um servidor. */
export function ShortcutDialog(props: {
  target: ShortcutTarget;
  title: string;
  biome: BiomeName;
  run: Run;
  onClose: () => void;
}) {
  const { target, run } = props;
  const [found, setFound] = useState<Shortcut | null>(null);
  const key = JSON.stringify(target);
  useEffect(() => {
    let open = true;
    void run(shortcut(JSON.parse(key) as ShortcutTarget)).then(
      (one) => open && one && setFound(one),
    );
    return () => {
      open = false;
    };
  }, [key, run]);

  const change = async (on: boolean) => {
    const done = await run(setShortcut(target, on).then(() => true));
    if (done) setFound((one) => one && { ...one, in_menu: on });
  };

  return (
    <Dialog title={`Atalho para ${props.title}`} biome={props.biome} onClose={props.onClose}>
      <p className="mb-5 text-[13px] text-muted">
        {target.join
          ? "Abre o jogo direto neste destino, nas versões do Minecraft que permitem isso."
          : "Abre o jogo sem passar pela tela inicial do launcher."}
      </p>
      {found && (
        <>
          <Button
            variant={found.in_menu ? undefined : "primary"}
            className="mb-6 h-11 w-full text-[14px]"
            onClick={() => void change(!found.in_menu)}
          >
            {found.in_menu ? "Remover do menu" : "Adicionar ao menu"}
          </Button>
          {found.command && (
            <>
              <h3 className="mb-1 text-[14px]">Tecla de atalho</h3>
              <p className="mb-3 text-[13px] text-muted">
                No Hyprland, adicione uma destas linhas e troque F2 pela tecla desejada. Em outros
                sistemas, use o comando.
              </p>
              <code className="mb-3 block rounded-md bg-bg px-3 py-2 text-[13px] break-all select-text">
                {found.command}
              </code>
              <KeyLines command={found.command} keyName="F2" />
            </>
          )}
        </>
      )}
      <Button className="mt-5 h-11 w-full" onClick={props.onClose}>
        Fechar
      </Button>
    </Dialog>
  );
}
