import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useState } from "react";
import {
  type ContentItem,
  type ContentUpdate,
  type Details,
  type Instance,
  type InstanceContent,
  type Progress,
  contentDetails,
  contentUpdates,
  readContent,
  removeContent,
  setEnabled,
  undoContent,
} from "../api";
import { lockIcon, powerIcon } from "../icons";
import { Button, inputClass } from "../ui";
import { Updates } from "../Updates";
import type { Run } from "../useLauncher";

const kinds = { mod: "Mod", modpack: "Modpack", resourcepack: "Resource pack", shader: "Shader" };

/** Marca os itens que só saem com o modpack. */
export function Locked() {
  return (
    <span
      title="Os itens do modpack não podem ser removidos"
      className="flex shrink-0 items-center gap-1.5 px-2 text-xs text-muted"
    >
      {lockIcon}
      Modpack
    </span>
  );
}

/** Ativa ou desativa um mod; aceso quando o jogo o carrega. */
export function Power(props: {
  title: string;
  on: boolean;
  disabled: boolean;
  onChange: (on: boolean) => void;
}) {
  const label = `${props.on ? "Desativar" : "Ativar"} ${props.title}`;
  return (
    <button
      type="button"
      aria-label={label}
      title={props.on ? "Desativar" : "Ativar"}
      disabled={props.disabled}
      onClick={() => props.onChange(!props.on)}
      className={`grid size-9 shrink-0 place-items-center rounded-lg border transition-colors disabled:opacity-45 ${
        props.on
          ? "border-accent/50 bg-accent/15 text-accent hover:bg-accent/30"
          : "border-line text-muted hover:bg-hover hover:text-text"
      }`}
    >
      {powerIcon}
    </button>
  );
}

export function ContentList(props: {
  instance: Instance;
  busy: boolean;
  progress?: Progress;
  run: Run;
  onExplore: () => void;
}) {
  const { id } = props.instance;
  const { run } = props;
  const [content, setContent] = useState<InstanceContent | null>(null);
  const [details, setDetails] = useState<Record<string, Details>>({});
  const [filter, setFilter] = useState("");
  const [updates, setUpdates] = useState<ContentUpdate[] | null>(null);
  const [checking, setChecking] = useState(false);
  const [updating, setUpdating] = useState(false);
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

  const hashes = content?.items.map(({ sha1 }) => sha1).join();
  useEffect(() => {
    if (!hashes) return;
    let open = true;
    // Sem internet, ficam os nomes guardados.
    contentDetails(id).then(
      (found) => open && setDetails(found),
      () => {},
    );
    return () => {
      open = false;
    };
  }, [id, hashes]);

  const packVersion = content?.pack?.version_number;
  useEffect(() => {
    setUpdates(null);
    if (!hashes) return;
    let open = true;
    // Sem internet, o botão continua disponível para tentar de novo.
    contentUpdates(id).then(
      (found) => open && setUpdates(found),
      () => {},
    );
    return () => {
      open = false;
    };
  }, [id, hashes, packVersion]);

  const check = async () => {
    setMessage(null);
    if (updates?.length) return setUpdating(true);
    setChecking(true);
    const found = await run(contentUpdates(id));
    setChecking(false);
    if (!found) return;
    setUpdates(found);
    if (found.length) setUpdating(true);
    else setMessage("Todo o conteúdo está atualizado.");
  };

  if (!content) return null;
  const { pack, items } = content;
  const titleOf = (item: ContentItem) => details[item.sha1]?.title ?? item.title;
  const shown = items
    .filter((item) => titleOf(item).toLowerCase().includes(filter.trim().toLowerCase()))
    .sort((a, b) => titleOf(a).localeCompare(titleOf(b)));

  return (
    <section className="mb-8">
      <div className="mb-3 flex flex-wrap items-center justify-between gap-2">
        <h2 className="text-[17px]">
          {pack ? `${pack.title} ${pack.version_number}` : "Instalados"}
          {items.length > 0 && <span className="ml-2 font-medium text-muted">{items.length}</span>}
        </h2>
        <div className="flex flex-wrap gap-2">
          {items.length > 8 && (
            <span className="w-44">
              <input
                type="search"
                aria-label="Filtrar instalados"
                placeholder="Filtrar"
                value={filter}
                onChange={(e) => setFilter(e.target.value)}
                className={inputClass}
              />
            </span>
          )}
          {content.can_undo && (
            <Button
              disabled={props.busy}
              onClick={async () => {
                setMessage(null);
                await run(undoContent(id));
                load();
              }}
            >
              Desfazer última alteração
            </Button>
          )}
          {items.length > 0 && (
            <Button
              variant={updates?.length ? "primary" : "plain"}
              disabled={props.busy || checking}
              onClick={() => void check()}
            >
              {checking
                ? "Verificando…"
                : !updates?.length
                  ? "Verificar atualizações"
                  : updates.length === 1
                    ? "1 atualização"
                    : `${updates.length} atualizações`}
            </Button>
          )}
          <Button variant={updates?.length ? "plain" : "primary"} onClick={props.onExplore}>
            Adicionar
          </Button>
        </div>
      </div>
      {message && (
        <p role="status" className="mb-2 text-[13px] text-muted">
          {message}
        </p>
      )}
      {items.length === 0 ? (
        <p className="rounded-xl border border-line bg-card p-8 text-center text-[13px] text-balance text-muted">
          {props.instance.loader
            ? "Nenhum conteúdo instalado."
            : "Nenhum conteúdo instalado. Mods exigem uma instância com loader."}
        </p>
      ) : (
        <ul className="grid grid-cols-[repeat(auto-fill,minmax(19rem,1fr))] gap-2.5">
          {shown.map((item) => {
            const icon = details[item.sha1]?.icon_url;
            const title = titleOf(item);
            return (
              <li
                key={item.path}
                // O navegador só monta os cartões visíveis; modpacks têm centenas.
                className="flex h-19 items-center gap-3 rounded-xl border border-line bg-card px-3 [contain-intrinsic-size:auto_4.75rem] [content-visibility:auto]"
              >
                {icon ? (
                  <img
                    src={icon}
                    alt=""
                    loading="lazy"
                    decoding="async"
                    className={`size-12 shrink-0 rounded-lg bg-hover object-cover ${item.disabled ? "opacity-45 grayscale" : ""}`}
                  />
                ) : (
                  <span
                    aria-hidden="true"
                    className="display grid size-12 shrink-0 place-items-center rounded-lg bg-hover text-xl text-muted"
                  >
                    {title.charAt(0).toUpperCase()}
                  </span>
                )}
                <div className="min-w-0 flex-1">
                  <p
                    className={`truncate text-[14px] font-bold ${item.disabled ? "text-muted" : ""}`}
                  >
                    {title}
                  </p>
                  <p className="truncate text-xs text-muted">
                    {[
                      item.disabled ? "Desativado" : kinds[item.kind],
                      item.version_number,
                      item.dependency && "dependência",
                    ]
                      .filter(Boolean)
                      .join(", ")}
                  </p>
                </div>
                {item.kind === "mod" && !item.from_pack && (
                  <Power
                    title={title}
                    on={!item.disabled}
                    disabled={props.busy}
                    onChange={async (on) => {
                      setMessage(null);
                      await run(setEnabled(id, item.path, on));
                      load();
                    }}
                  />
                )}
                {item.from_pack ? (
                  <Locked />
                ) : (
                  <button
                    type="button"
                    disabled={props.busy}
                    aria-label={`Remover ${title}`}
                    onClick={async () => {
                      setMessage(null);
                      await run(removeContent(id, item.path));
                      load();
                    }}
                    className="shrink-0 rounded px-2 py-1 text-xs text-muted transition-colors hover:bg-hover hover:text-text disabled:opacity-45"
                  >
                    Remover
                  </button>
                )}
              </li>
            );
          })}
        </ul>
      )}
      {updating && updates && (
        <Updates
          instance={props.instance}
          updates={updates}
          details={details}
          progress={props.progress}
          onClose={() => setUpdating(false)}
          onDone={(changed) => {
            setUpdating(false);
            setMessage(`${changed} ${changed === 1 ? "item atualizado" : "itens atualizados"}.`);
            load();
          }}
        />
      )}
    </section>
  );
}
