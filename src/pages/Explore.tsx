import { type CSSProperties, useEffect, useRef, useState } from "react";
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
import { biomeOf, biomes } from "../scene";
import { Button, inputClass } from "../ui";
import type { Run } from "../useLauncher";

const tabs: { value: ProjectType; label: string }[] = [
  { value: "modpack", label: "Modpacks" },
  { value: "mod", label: "Mods" },
  { value: "resourcepack", label: "Resource packs" },
  { value: "shader", label: "Shaders" },
];

const compact = new Intl.NumberFormat("pt-BR", { notation: "compact" });

/** Cor do projeto, avivada; as acinzentadas dão lugar à de um bioma. */
function projectColor({ color, project_id }: Hit) {
  const [r, g, b] = [16, 8, 0].map((shift) => (((color ?? 0) >> shift) & 255) / 255) as [
    number,
    number,
    number,
  ];
  const [max, min] = [Math.max(r, g, b), Math.min(r, g, b)];
  const range = max - min;
  if (range < 0.12) return biomes[biomeOf(project_id)].accent;
  const turn =
    max === r ? ((g - b) / range + 6) % 6 : max === g ? (b - r) / range + 2 : (r - g) / range + 4;
  return `hsl(${Math.round(turn * 60)} 80% 60%)`;
}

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
    if (installing !== hit.project_id)
      return installed.has(hit.project_id) ? "Instalado" : "Instalar";
    const progress = props.progress[target ?? hit.project_id];
    return progress && progress.done < progress.total
      ? `${progress.done} de ${progress.total}`
      : "Instalando…";
  };

  return (
    <div className="mx-auto max-w-5xl pb-6">
      <h1 className="mb-4 text-4xl">Mods e modpacks</h1>
      <div
        className="mb-4 flex flex-wrap gap-2"
        role="tablist"
        aria-label="Tipo de conteúdo"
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
            className="h-9 rounded-md px-4 text-[14px] font-semibold text-muted transition-colors hover:text-text aria-selected:bg-accent aria-selected:text-on-accent"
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
                  className="h-9 max-w-48 rounded-md border border-line bg-bg px-2 text-text"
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
            <ul className="grid grid-cols-[repeat(auto-fill,minmax(20rem,1fr))] gap-3">
              {hits.map((hit) => (
                <li
                  key={hit.project_id}
                  style={{ "--project": projectColor(hit) } as CSSProperties}
                  className="flex h-38 flex-col justify-between rounded-lg border border-line bg-card bg-[radial-gradient(circle_at_0_0,color-mix(in_srgb,var(--project)_38%,transparent),transparent_62%)] p-4 transition-colors [contain-intrinsic-size:auto_9.5rem] [content-visibility:auto] hover:border-(--project)"
                >
                  <div className="flex gap-3.5">
                    {hit.icon_url ? (
                      <img
                        src={hit.icon_url}
                        alt=""
                        loading="lazy"
                        decoding="async"
                        className="size-16 shrink-0 rounded-md bg-hover object-cover"
                      />
                    ) : (
                      <div className="display grid size-16 shrink-0 place-items-center rounded-md bg-(--project) text-2xl text-ink">
                        {hit.title.charAt(0)}
                      </div>
                    )}
                    <div className="min-w-0">
                      <p className="truncate text-[15px] font-bold">{hit.title}</p>
                      <p className="mt-0.5 line-clamp-2 text-[13px] leading-snug text-muted">
                        {hit.description}
                      </p>
                    </div>
                  </div>
                  <div className="flex items-center justify-between gap-3">
                    <p className="min-w-0 truncate text-xs text-muted tabular-nums">
                      {compact.format(hit.downloads)} downloads
                    </p>
                    <Button
                      aria-label={`${status(hit)} ${hit.title}`}
                      disabled={installing !== null || installed.has(hit.project_id)}
                      onClick={() => void install(hit)}
                      className="h-8 tabular-nums"
                    >
                      {status(hit)}
                    </Button>
                  </div>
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
