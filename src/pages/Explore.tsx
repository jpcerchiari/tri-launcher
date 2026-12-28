import { useEffect, useRef, useState } from "react";
import {
  type Hit,
  type Progress,
  type ProjectType,
  type Snapshot,
  addContent,
  installPack,
  readContent,
  search,
} from "../api";
import { Button, inputClass } from "../ui";
import type { Run } from "../useLauncher";

const tabs: { value: ProjectType; label: string }[] = [
  { value: "modpack", label: "Modpacks" },
  { value: "mod", label: "Mods" },
  { value: "resourcepack", label: "Resource packs" },
  { value: "shader", label: "Shaders" },
];

const compact = new Intl.NumberFormat("pt-BR", { notation: "compact" });

export function Explore(props: {
  data: Snapshot;
  progress: Record<string, Progress>;
  run: Run;
  sound: (tune: "done") => void;
  targetId: string | null;
  onTarget: (id: string | null) => void;
  onOpen: (id: string) => void;
}) {
  const { data, run } = props;
  const [kind, setKind] = useState<ProjectType>(props.targetId ? "mod" : "modpack");
  const [query, setQuery] = useState("");
  const [hits, setHits] = useState<Hit[] | null>(null);
  const [total, setTotal] = useState(0);
  const [failure, setFailure] = useState<string | null>(null);
  const [installing, setInstalling] = useState<string | null>(null);
  const [installed, setInstalled] = useState<ReadonlySet<string>>(new Set());
  const request = useRef(0);

  const choices = data.instances.filter(({ loader }) => kind !== "mod" || loader);
  const target =
    kind === "modpack"
      ? null
      : (choices.find(({ id }) => id === props.targetId)?.id ?? choices[0]?.id ?? null);
  const needsInstance = kind !== "modpack" && !target;

  const load = (offset: number) => {
    const mine = ++request.current;
    search(query, kind, target, offset).then(
      (page) => {
        // Uma busca mais nova pode ter terminado antes.
        if (mine !== request.current) return;
        setHits((old) => (offset && old ? [...old, ...page.hits] : page.hits));
        setTotal(page.total_hits);
        setFailure(null);
      },
      (e) => mine === request.current && setFailure(String(e)),
    );
  };

  useEffect(() => {
    if (needsInstance) return;
    const timer = setTimeout(() => load(0), query ? 250 : 0);
    return () => clearTimeout(timer);
  }, [query, kind, target, needsInstance]);

  const loadInstalled = () => {
    setInstalled(new Set());
    if (!target) return;
    readContent(target).then(
      ({ items }) => setInstalled(new Set(items.flatMap(({ project }) => project ?? []))),
      () => {},
    );
  };
  useEffect(loadInstalled, [target]);

  const install = async (hit: Hit) => {
    setInstalling(hit.project_id);
    if (target) {
      const done = await run(addContent(target, hit.project_id).then(() => true));
      if (done) props.sound("done");
      loadInstalled();
    } else {
      const id = await run(installPack(hit.project_id, hit.title));
      if (id) {
        props.sound("done");
        props.onOpen(id);
      }
    }
    setInstalling(null);
  };

  const status = (hit: Hit) => {
    if (installing !== hit.project_id) return installed.has(hit.project_id) ? "Instalado" : "Instalar";
    const progress = props.progress[target ?? hit.project_id];
    return progress && progress.done < progress.total
      ? `${progress.done} de ${progress.total}`
      : "Instalando…";
  };

  return (
    <div className="mx-auto max-w-3xl pb-6">
      <h1 className="mb-4 text-lg font-semibold">Mods e modpacks</h1>
      <div className="mb-3 flex flex-wrap gap-1" role="tablist" aria-label="Tipo de conteúdo"
        onKeyDown={(event) => {
          const step = { ArrowRight: 1, ArrowLeft: -1 }[event.key];
          if (!step) return;
          event.preventDefault();
          const index = tabs.findIndex(({ value }) => value === kind);
          const next = (index + step + tabs.length) % tabs.length;
          setHits(null);
          setKind(tabs[next]!.value);
          event.currentTarget.querySelectorAll<HTMLElement>("[role=tab]")[next]?.focus();
        }}
      >
        {tabs.map(({ value, label }) => (
          <button
            key={value}
            type="button"
            role="tab"
            tabIndex={kind === value ? 0 : -1}
            aria-selected={kind === value}
            onClick={() => {
              setHits(null);
              setKind(value);
            }}
            className="h-8 rounded-md px-3 text-[13px] text-muted transition-colors hover:text-text aria-selected:bg-hover aria-selected:text-text"
          >
            {label}
          </button>
        ))}
      </div>
      {needsInstance ? (
        <p className="py-12 text-center text-sm text-balance text-muted">
          {kind === "mod"
            ? "Crie uma instância com Fabric, Quilt, NeoForge ou Forge para instalar mods."
            : "Crie uma instância para instalar este tipo de conteúdo."}
        </p>
      ) : (
        <>
          <div className="mb-4 flex flex-wrap gap-2">
            <input
              type="search"
              autoFocus
              aria-label="Buscar no Modrinth"
              placeholder="Buscar no Modrinth"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              className={`${inputClass} min-w-48 flex-1`}
            />
            {target && (
              <label className="flex items-center gap-2 text-[13px] text-muted">
                Instalar em
                <select
                  value={target}
                  onChange={(e) => props.onTarget(e.target.value)}
                  className="h-8 max-w-48 rounded-md border border-line bg-bg px-2 text-text"
                >
                  {choices.map(({ id, name }) => (
                    <option key={id} value={id}>
                      {name}
                    </option>
                  ))}
                </select>
              </label>
            )}
          </div>
          {failure && (
            <p role="alert" className="mb-4 text-[13px] text-danger">
              A busca falhou: {failure}
            </p>
          )}
          {hits?.length === 0 && (
            <p className="py-12 text-center text-sm text-muted">Nada encontrado.</p>
          )}
          {!!hits?.length && (
            <ul className="divide-y divide-line rounded-lg border border-line">
              {hits.map((hit) => (
                <li
                  key={hit.project_id}
                  className="flex h-18 items-center gap-3 px-3 [contain-intrinsic-size:auto_4.5rem] [content-visibility:auto]"
                >
                  {hit.icon_url ? (
                    <img
                      src={hit.icon_url}
                      alt=""
                      loading="lazy"
                      decoding="async"
                      className="size-11 shrink-0 rounded-lg bg-hover object-cover"
                    />
                  ) : (
                    <div className="size-11 shrink-0 rounded-lg bg-hover" />
                  )}
                  <div className="min-w-0 flex-1">
                    <p className="truncate text-sm font-medium">{hit.title}</p>
                    <p className="truncate text-[13px] text-muted">{hit.description}</p>
                    <p className="truncate text-xs text-muted">
                      {hit.author}, {compact.format(hit.downloads)} downloads
                    </p>
                  </div>
                  <Button
                    aria-label={`${status(hit)} ${hit.title}`}
                    disabled={installing !== null || installed.has(hit.project_id)}
                    onClick={() => void install(hit)}
                    className="tabular-nums"
                  >
                    {status(hit)}
                  </Button>
                </li>
              ))}
            </ul>
          )}
          {hits && hits.length < total && (
            <div className="mt-4 text-center">
              <Button onClick={() => load(hits.length)}>Carregar mais</Button>
            </div>
          )}
        </>
      )}
    </div>
  );
}
