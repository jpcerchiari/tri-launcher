import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useRef, useState } from "react";
import {
  type ContentItem,
  type Details,
  type Hit,
  type Instance,
  type InstanceContent,
  type Outcome,
  type Progress,
  type ProjectType,
  type Snapshot,
  addRunning,
  closeOverlay,
  contentDetails,
  readContent,
  removeRunning,
  switchRunning,
  restartGame,
  search,
  useShader as chooseShader,
} from "./api";
import { installedProjects } from "./installed";
import { keyLabel } from "./keys";
import { Locked, Power } from "./pages/ContentList";
import { Card, tabs } from "./pages/Explore";
import { Button, Tabs } from "./ui";
import { working } from "./Updates";
import type { Run } from "./useLauncher";

const shaderMods: Record<string, string> = { iris: "Iris", oculus: "Oculus" };

/** O que a pessoa precisa fazer para ver a mudança no jogo. */
function advice(kind: ProjectType, title: string, outcome: Outcome) {
  if (kind === "mod") return `${title} será aplicado quando o jogo reiniciar.`;
  if (kind === "resourcepack")
    return `${title} foi instalado. Ative-o em Opções, Pacotes de recursos.`;
  if (outcome.missing)
    return `${title} foi instalado, mas shaders exigem o mod ${shaderMods[outcome.missing]}.`;
  if (outcome.reload_key)
    return `${title} foi selecionado. Volte ao jogo e pressione ${keyLabel(outcome.reload_key)}.`;
  return `${title} será ativado quando o jogo reiniciar.`;
}

/** Conteúdo da instância aberta, que pode mudar sem fechar o jogo. */
export function OverlayContent(props: {
  view: "add" | "installed";
  instance: Instance;
  status: Snapshot["status"][string] | undefined;
  /** Há amigos que podem estar no mundo. */
  hosting: boolean;
  progress?: Progress;
  error: string | null;
  run: Run;
}) {
  const { instance, run } = props;
  const { id } = instance;
  const [content, setContent] = useState<InstanceContent | null>(null);
  const [details, setDetails] = useState<Record<string, Details>>({});
  const [projects, setProjects] = useState<ReadonlyMap<string, boolean>>(new Map());
  const [notice, setNotice] = useState<{ text: string; missing?: string | null } | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [restarting, setRestarting] = useState(false);

  const load = useCallback(() => {
    readContent(id).then(setContent, () => {});
  }, [id]);
  useEffect(() => {
    load();
    const changed = listen("changed", load);
    return () => void changed.then((stop) => stop());
  }, [load]);

  const hashes =
    content && [...content.items, ...content.pending.add].map(({ sha1 }) => sha1).join();
  useEffect(() => {
    if (!hashes) return;
    contentDetails(id).then(setDetails, () => {});
    installedProjects(id).then(setProjects, () => {});
  }, [id, hashes]);

  // O painel fica aberto até o jogo voltar, para mostrar o andamento.
  const left = useRef(false);
  useEffect(() => {
    if (!restarting) return;
    if (props.status !== "running") left.current = true;
    else if (left.current) void closeOverlay();
  }, [restarting, props.status]);

  const add = async (project: string, title: string, kind: ProjectType) => {
    setBusy(project);
    setNotice(null);
    const outcome = await run(addRunning(id, project, title));
    if (outcome) setNotice({ text: advice(kind, title, outcome), missing: outcome.missing });
    setBusy(null);
    load();
  };
  const act = async (path: string, action: Promise<unknown>) => {
    setBusy(path);
    setNotice(null);
    const done = await run(action.then(() => true));
    setBusy(null);
    load();
    return done;
  };

  const pending = content?.pending ?? { add: [], remove: [], switch: {} };
  const switched = Object.values(pending.switch);
  const waiting =
    pending.add.filter(({ dependency }) => !dependency).length +
    pending.remove.length +
    switched.length;
  const running = props.status === "running";

  if (restarting) {
    return (
      <div className="flex flex-1 flex-col justify-center px-6" role="status">
        <p className="display text-2xl">Reiniciando o jogo</p>
        <p className="mt-2 text-[14px] text-white/70">
          {running
            ? "Salvando o mundo…"
            : working(props.progress, "Aplicando os mods e abrindo o Minecraft…")}
        </p>
      </div>
    );
  }

  return (
    <>
      {(props.error || notice) && (
        <div
          role={props.error ? "alert" : "status"}
          className={`mx-5 mt-3 flex items-center justify-between gap-3 rounded-xl border bg-white/5 p-3 text-[14px] ${props.error ? "border-danger text-danger" : "border-accent"}`}
        >
          <p>{props.error ?? notice?.text}</p>
          {!props.error && notice?.missing && (
            <Button
              variant="primary"
              disabled={busy !== null}
              onClick={() => void add(notice.missing!, shaderMods[notice.missing!]!, "mod")}
            >
              Adicionar
            </Button>
          )}
        </div>
      )}
      {props.view === "add" ? (
        <Search
          instance={instance}
          projects={projects}
          busy={busy}
          disabled={!running}
          progress={props.progress}
          onAdd={add}
        />
      ) : (
        <Installed
          content={content}
          details={details}
          busy={busy !== null || !running}
          onSwitch={(path, on) => void act(path, switchRunning(id, path, on))}
          onRemove={(path) => void act(path, removeRunning(id, path))}
          onShader={async ({ path, sha1, title }) => {
            setBusy(path);
            const outcome = await run(chooseShader(id, path));
            const name = details[sha1]?.title ?? title;
            if (outcome)
              setNotice({ text: advice("shader", name, outcome), missing: outcome.missing });
            setBusy(null);
            load();
          }}
        />
      )}
      {waiting > 0 && (
        <footer className="shrink-0 border-t border-white/15 bg-white/5 p-5">
          <div className="flex items-center justify-between gap-4">
            <p className="display text-[17px]">
              {waiting === 1 ? "1 alteração pronta" : `${waiting} alterações prontas`}
            </p>
            <Button
              variant="primary"
              className="h-11 px-5"
              disabled={busy !== null || !running}
              onClick={async () => {
                left.current = false;
                setRestarting(true);
                const done = await run(restartGame(id).then(() => true));
                if (!done) setRestarting(false);
              }}
            >
              Reiniciar e aplicar
            </Button>
          </div>
          <p className="mt-2 text-[13px] text-white/70">
            O mundo é salvo antes de fechar. Sem reiniciar agora, as alterações entram quando você
            fechar o jogo.
            {props.hosting && " Os amigos no seu mundo serão desconectados."}
          </p>
          {(pending.remove.length > 0 || switched.includes(false)) && (
            <p className="mt-2 text-[13px] text-danger">
              Blocos e itens de um mod removido ou desativado desaparecem do mundo.
            </p>
          )}
        </footer>
      )}
    </>
  );
}

function Search(props: {
  instance: Instance;
  projects: ReadonlyMap<string, boolean>;
  busy: string | null;
  disabled: boolean;
  progress?: Progress;
  onAdd: (project: string, title: string, kind: ProjectType) => Promise<void>;
}) {
  const { id, loader } = props.instance;
  // Sem loader, só texturas funcionam.
  const kinds = tabs.filter(
    ({ value }) => value !== "modpack" && (loader || value === "resourcepack"),
  );
  const [kind, setKind] = useState<ProjectType>(kinds[0]!.value);
  const [query, setQuery] = useState("");
  const [hits, setHits] = useState<Hit[] | null>(null);
  const [total, setTotal] = useState(0);
  const [failure, setFailure] = useState<string | null>(null);
  const request = useRef(0);

  const load = (offset: number) => {
    const mine = ++request.current;
    search(query, kind, id, null, offset).then(
      (page) => {
        if (mine !== request.current) return;
        setHits((old) => (offset && old ? [...old, ...page.hits] : page.hits));
        setTotal(page.total_hits);
        setFailure(null);
      },
      (e) => mine === request.current && setFailure(String(e)),
    );
  };
  useEffect(() => {
    const timer = setTimeout(() => load(0), query ? 250 : 0);
    return () => clearTimeout(timer);
  }, [id, kind, query]);

  return (
    <>
      <div className="flex shrink-0 flex-wrap items-center gap-3 px-5 py-3">
        {kinds.length > 1 && (
          <Tabs
            label="Tipo de conteúdo"
            value={kind}
            tabs={kinds}
            onChange={(next) => {
              setHits(null);
              setKind(next);
            }}
          />
        )}
        <input
          type="search"
          autoFocus
          aria-label="Buscar no Modrinth"
          placeholder="Buscar no Modrinth"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          className="h-11 min-w-44 flex-1 rounded-lg border border-white/25 bg-[#07090c]/65 px-4 text-[14px] text-white placeholder:text-white/65"
        />
      </div>
      <div className="min-h-0 flex-1 overflow-y-auto px-5 pt-1 pb-5">
        {failure && (
          <p role="alert" className="mb-3 text-[13px] text-danger">
            A busca falhou: {failure}
          </p>
        )}
        {hits?.length === 0 && (
          <p className="py-10 text-center text-[14px] text-white/65">Nada encontrado.</p>
        )}
        <ul className="grid grid-cols-[repeat(auto-fill,minmax(15.5rem,1fr))] gap-3">
          {!hits &&
            !failure &&
            Array.from({ length: 4 }, (_, index) => (
              <li key={index} aria-hidden="true" className="h-76 rounded-xl bg-white/5" />
            ))}
          {hits?.map((hit) => {
            const has = props.projects.has(hit.project_id);
            const label = has
              ? props.projects.get(hit.project_id)
                ? "Na fila"
                : "Instalado"
              : props.busy === hit.project_id
                ? working(props.progress, "Baixando…")
                : "Instalar";
            return (
              <Card key={hit.project_id} hit={hit}>
                <Button
                  aria-label={`${label} ${hit.title}`}
                  disabled={has || props.busy !== null || props.disabled}
                  onClick={() => void props.onAdd(hit.project_id, hit.title, kind)}
                  className="tabular-nums"
                >
                  {label}
                </Button>
              </Card>
            );
          })}
        </ul>
        {hits && hits.length < total && (
          <div className="mt-4 text-center">
            <Button variant="glass" onClick={() => load(hits.length)}>
              Carregar mais
            </Button>
          </div>
        )}
      </div>
    </>
  );
}

function Installed(props: {
  content: InstanceContent | null;
  details: Record<string, Details>;
  busy: boolean;
  onSwitch: (path: string, on: boolean) => void;
  onRemove: (path: string) => void;
  onShader: (item: ContentItem) => void;
}) {
  const { content, details } = props;
  if (!content) return <div className="flex-1" />;
  const { pending } = content;
  const titleOf = (item: ContentItem) => details[item.sha1]?.title ?? item.title;
  // O que a pessoa adicionou vem antes do modpack.
  const rows = [
    ...pending.add.map((item) => ({ item, state: "added" as const })),
    ...content.items
      .toSorted(
        (a, b) => Number(a.from_pack) - Number(b.from_pack) || titleOf(a).localeCompare(titleOf(b)),
      )
      .map((item) => ({
        item,
        state: pending.remove.includes(item.path) ? ("removed" as const) : null,
      })),
  ];
  return (
    <ul className="min-h-0 flex-1 overflow-y-auto px-3 py-3">
      {rows.length === 0 && (
        <li className="px-3 py-3 text-[14px] text-white/65">Nenhum conteúdo instalado.</li>
      )}
      {rows.map(({ item, state }) => {
        const title = titleOf(item);
        const icon = details[item.sha1]?.icon_url;
        const on = pending.switch[item.path] ?? !item.disabled;
        const switching = !state && item.path in pending.switch;
        const inUse = item.kind === "shader" && content.shader === item.path;
        return (
          <li
            key={`${state} ${item.path}`}
            className="flex h-16 items-center gap-3 rounded-xl px-2.5 [contain-intrinsic-size:auto_4rem] [content-visibility:auto] hover:bg-white/5"
          >
            {icon ? (
              <img
                src={icon}
                alt=""
                loading="lazy"
                decoding="async"
                className={`size-11 shrink-0 rounded-lg bg-white/10 object-cover ${on ? "" : "opacity-45 grayscale"}`}
              />
            ) : (
              <span
                aria-hidden="true"
                className="display grid size-11 shrink-0 place-items-center rounded-lg bg-white/10 text-lg text-white/70"
              >
                {title.charAt(0).toUpperCase()}
              </span>
            )}
            <span className="min-w-0 flex-1">
              <span
                className={`block truncate text-[14px] font-bold ${state === "removed" ? "text-white/50 line-through" : on ? "" : "text-white/60"}`}
              >
                {title}
              </span>
              <span
                className={`block truncate text-xs ${state || switching || inUse ? "text-accent" : "text-white/60"}`}
              >
                {state === "added"
                  ? "Entra ao reiniciar"
                  : state === "removed"
                    ? "Sai ao reiniciar"
                    : switching
                      ? on
                        ? "Ativa ao reiniciar"
                        : "Desativa ao reiniciar"
                      : !on
                        ? "Desativado"
                        : inUse
                          ? "Shader em uso"
                          : item.version_number || (item.dependency ? "Dependência" : "")}
              </span>
            </span>
            {item.kind === "shader" && !inUse && (
              <Button
                variant="glass"
                aria-label={`Usar ${title}`}
                disabled={props.busy}
                onClick={() => props.onShader(item)}
              >
                Usar
              </Button>
            )}
            {item.kind === "mod" && !item.from_pack && !state && (
              <Power
                title={title}
                on={on}
                disabled={props.busy}
                onChange={(next) => props.onSwitch(item.path, next)}
              />
            )}
            {item.from_pack ? (
              <Locked />
            ) : (
              <button
                type="button"
                disabled={props.busy}
                aria-label={`${state ? "Cancelar" : "Remover"} ${title}`}
                onClick={() => props.onRemove(item.path)}
                className="shrink-0 rounded px-2 py-1 text-xs text-white/70 transition-colors hover:bg-white/10 hover:text-white disabled:opacity-45"
              >
                {state ? "Cancelar" : "Remover"}
              </button>
            )}
          </li>
        );
      })}
    </ul>
  );
}
