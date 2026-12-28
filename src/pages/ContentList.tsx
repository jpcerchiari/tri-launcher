import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useState } from "react";
import {
  type Instance,
  type InstanceContent,
  readContent,
  removeContent,
  undoContent,
  updateContent,
} from "../api";
import { Button } from "../ui";
import type { Run } from "../useLauncher";

const kinds = { mod: "Mod", modpack: "Modpack", resourcepack: "Resource pack", shader: "Shader" };

export function ContentList(props: {
  instance: Instance;
  busy: boolean;
  run: Run;
  onExplore: () => void;
}) {
  const { id } = props.instance;
  const { run } = props;
  const [content, setContent] = useState<InstanceContent | null>(null);
  const [message, setMessage] = useState<string | null>(null);

  const load = useCallback(() => {
    // A instância pode ter acabado de ser excluída.
    readContent(id).then(setContent, () => setContent(null));
  }, [id]);
  useEffect(() => {
    load();
    const changed = listen("changed", load);
    return () => void changed.then((stop) => stop());
  }, [load]);

  if (!content) return null;
  const { pack, items } = content;

  return (
    <section className="mb-8">
      <div className="mb-2 flex flex-wrap items-center justify-between gap-2">
        <h2 className="text-[15px]">
          {pack ? `${pack.title} ${pack.version_number}` : "Conteúdo"}
        </h2>
        <div className="flex flex-wrap gap-2">
          {content.can_undo && (
            <Button
              disabled={props.busy}
              onClick={async () => {
                setMessage(null);
                await run(undoContent(id));
                load();
              }}
            >
              Desfazer última mudança
            </Button>
          )}
          {items.length > 0 && (
            <Button
              disabled={props.busy}
              onClick={async () => {
                setMessage(null);
                const changed = await run(updateContent(id));
                if (changed === 0) setMessage("Tudo já está na versão mais nova.");
                if (changed)
                  setMessage(`${changed} ${changed === 1 ? "item mudou" : "itens mudaram"}.`);
                load();
              }}
            >
              Atualizar tudo
            </Button>
          )}
          <Button onClick={props.onExplore}>Adicionar</Button>
        </div>
      </div>
      {message && (
        <p role="status" className="mb-2 text-[13px] text-muted">
          {message}
        </p>
      )}
      {items.length === 0 ? (
        <p className="rounded-lg border border-line bg-card p-4 text-[13px] text-muted">
          {props.instance.loader
            ? "Nenhum mod, resource pack ou shader instalado."
            : "Nenhum resource pack ou shader instalado. Para usar mods, crie a instância com um loader."}
        </p>
      ) : (
        <ul className="max-h-96 divide-y divide-line overflow-y-auto rounded-lg border border-line bg-card">
          {items.map((item) => (
            <li
              key={item.path}
              // O navegador só monta as linhas visíveis; modpacks têm centenas.
              className="flex h-12 items-center justify-between gap-3 px-4 [contain-intrinsic-size:auto_3rem] [content-visibility:auto]"
            >
              <div className="min-w-0">
                <p className="truncate text-[13px] font-medium">{item.title}</p>
                <p className="truncate text-xs text-muted">
                  {[
                    kinds[item.kind],
                    item.version_number,
                    item.dependency && "dependência",
                    item.from_pack && "do modpack",
                  ]
                    .filter(Boolean)
                    .join(", ")}
                </p>
              </div>
              <button
                type="button"
                disabled={props.busy}
                aria-label={`Remover ${item.title}`}
                onClick={async () => {
                  setMessage(null);
                  await run(removeContent(id, item.path));
                  load();
                }}
                className="shrink-0 rounded px-2 py-1 text-xs text-muted transition-colors hover:bg-hover hover:text-text disabled:opacity-45"
              >
                Remover
              </button>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
