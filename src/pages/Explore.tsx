import { type CSSProperties, type ReactNode, useEffect, useRef, useState } from "react";
import {
  type Hit,
  type Progress,
  type ProjectType,
  type Snapshot,
  addContent,
  installPack,
  search,
} from "../api";
import { Hero } from "../Hero";
import { Scene } from "../Scene";
import { categories, categoryLabels } from "../categories";
import { biomeOf, biomes, sections } from "../scene";
import { installedProjects } from "../installed";
import { Button, Tabs } from "../ui";
import type { Run } from "../useLauncher";

export const tabs: { value: ProjectType; label: string }[] = [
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

/** Só as versões reduzidas que o Modrinth gera; as originais pesariam na RAM. */
function coverOf({ featured_gallery, gallery }: Hit) {
  return [featured_gallery, ...gallery].find((url) => url?.endsWith("_350.webp"));
}

function Cover({ hit, className }: { hit: Hit; className: string }) {
  const url = coverOf(hit);
  return url ? (
    <img
      src={url}
      alt=""
      loading="lazy"
      decoding="async"
      className={`absolute object-cover ${className}`}
    />
  ) : (
    <div className={`absolute ${className}`}>
      <Scene biome={biomeOf(hit.project_id)} seed={hit.project_id} tile={14} />
    </div>
  );
}

function Icon({ hit, className }: { hit: Hit; className: string }) {
  return hit.icon_url ? (
    <img
      src={hit.icon_url}
      alt=""
      loading="lazy"
      decoding="async"
      className={`shrink-0 bg-hover object-cover ${className}`}
    />
  ) : (
    <span
      className={`display grid shrink-0 place-items-center bg-(--project) text-2xl text-ink ${className}`}
    >
      {hit.title.charAt(0)}
    </span>
  );
}

/** Primeiro resultado, em uma faixa inteira. */
function Featured({ hit, children }: { hit: Hit; children: ReactNode }) {
  return (
    <li
      style={{ "--project": projectColor(hit) } as CSSProperties}
      className="on-dark relative col-span-full flex min-h-60 items-end overflow-hidden rounded-xl border border-line bg-[#0c0e12] p-6 text-white transition-colors hover:border-(--project)"
    >
      <Cover hit={hit} className="top-0 right-0 h-full w-full sm:w-[62%]" />
      <div className="absolute inset-0 bg-linear-to-r from-[#0c0e12] via-[#0c0e12]/80 to-[#0c0e12]/10 sm:via-[#0c0e12] sm:via-38%" />
      <div className="absolute inset-0 bg-[radial-gradient(circle_at_0_100%,color-mix(in_srgb,var(--project)_40%,transparent),transparent_50%)]" />
      <div className="relative max-w-md">
        <Icon hit={hit} className="mb-3 size-14 rounded-lg" />
        <p className="display text-[28px] leading-tight text-balance">{hit.title}</p>
        <p className="mt-1.5 line-clamp-2 text-[14px] text-white/80">{hit.description}</p>
        <div className="mt-4 flex flex-wrap items-center gap-4">
          {children}
          <span className="text-[13px] text-white/75 tabular-nums">
            {compact.format(hit.downloads)} downloads
          </span>
        </div>
      </div>
    </li>
  );
}

export function Card({ hit, children }: { hit: Hit; children: ReactNode }) {
  const tags = categoryLabels(hit.display_categories).slice(0, 2);
  return (
    <li
      style={{ "--project": projectColor(hit) } as CSSProperties}
      className="relative flex h-76 flex-col overflow-hidden rounded-xl border border-line bg-card transition-[border-color,translate] duration-150 [contain-intrinsic-size:auto_19rem] [content-visibility:auto] hover:-translate-y-0.5 hover:border-(--project)"
    >
      <div className="relative h-32 shrink-0 overflow-hidden bg-(--project)">
        <Cover hit={hit} className="inset-0 size-full" />
      </div>
      <Icon hit={hit} className="relative -mt-8 ml-4 size-14 rounded-lg border-3 border-card" />
      <div className="min-h-0 flex-1 px-4 pt-2">
        <p className="truncate text-[15px] font-bold">{hit.title}</p>
        <p className="mt-0.5 line-clamp-2 text-[13px] leading-snug text-muted">{hit.description}</p>
      </div>
      <div className="flex items-center justify-between gap-3 px-4 pb-4">
        <div className="min-w-0 text-xs text-muted">
          <p className="truncate font-medium">{tags.join(", ") || hit.author}</p>
          <p className="truncate tabular-nums">{compact.format(hit.downloads)} downloads</p>
        </div>
        {children}
      </div>
    </li>
  );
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
  const [category, setCategory] = useState<string | null>(null);
  const [hits, setHits] = useState<Hit[] | null>(null);
  const [total, setTotal] = useState(0);
  const [failure, setFailure] = useState<string | null>(null);
  const [installing, setInstalling] = useState<string | null>(null);
  const [installed, setInstalled] = useState<ReadonlyMap<string, boolean>>(new Map());
  const request = useRef(0);

  const choices = data.instances.filter(({ loader }) => kind !== "mod" || loader);
  const target =
    kind === "modpack"
      ? null
      : (choices.find(({ id }) => id === props.targetId)?.id ?? choices[0]?.id ?? null);
  const needsInstance = kind !== "modpack" && !target;

  const load = (offset: number) => {
    const mine = ++request.current;
    setFailure(null);
    search(query, kind, target, category, offset).then(
      (page) => {
        // Uma busca mais nova pode ter terminado antes.
        if (mine !== request.current) return;
        setHits((old) => (offset && old ? [...old, ...page.hits] : page.hits));
        setTotal(page.total_hits);
      },
      (e) => mine === request.current && setFailure(String(e)),
    );
  };

  useEffect(() => {
    if (needsInstance) return;
    const timer = setTimeout(() => load(0), query ? 250 : 0);
    return () => clearTimeout(timer);
  }, [query, kind, target, category, needsInstance]);

  const loadInstalled = () => {
    setInstalled(new Map());
    if (!target) return;
    installedProjects(target).then(setInstalled, () => {});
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
    if (installing !== hit.project_id) {
      const queued = installed.get(hit.project_id);
      return queued === undefined ? "Instalar" : queued ? "Na fila" : "Instalado";
    }
    const progress = props.progress[target ?? hit.project_id];
    return progress && progress.done < progress.total
      ? `${progress.done} de ${progress.total}`
      : "Instalando…";
  };

  const change = (next: ProjectType) => {
    setHits(null);
    setCategory(null);
    setKind(next);
  };
  const button = (hit: Hit, big: boolean) => (
    <Button
      variant={big ? "primary" : "plain"}
      aria-label={`${status(hit)} ${hit.title}`}
      disabled={installing !== null || installed.has(hit.project_id)}
      onClick={() => void install(hit)}
      className={`tabular-nums ${big ? "h-11 px-7 text-[15px]" : ""}`}
    >
      {status(hit)}
    </Button>
  );
  const featured = !query && hits?.[0] && coverOf(hits[0]) ? hits[0] : null;

  return (
    <div className="pb-6">
      <Hero
        size="short"
        biome={sections.mods}
        seed="mods"
        title="Mods e modpacks"
        detail={
          target
            ? "Conteúdo do Modrinth compatível com a instância selecionada."
            : "Modpacks do Modrinth, instalados em uma nova instância."
        }
      >
        <Tabs label="Tipo de conteúdo" value={kind} tabs={tabs} onChange={change} />
        {!needsInstance && (
          <input
            type="search"
            autoFocus
            aria-label="Buscar no Modrinth"
            placeholder="Buscar no Modrinth"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            className="h-11 min-w-52 flex-1 rounded-lg border border-white/25 bg-[#07090c]/65 px-4 text-[14px] text-white placeholder:text-white/65"
          />
        )}
      </Hero>
      {needsInstance ? (
        <p className="py-12 text-center text-sm text-balance text-muted">
          {kind === "mod"
            ? "A instalação de mods requer uma instância com Fabric, Quilt, NeoForge ou Forge."
            : "Nenhuma instância disponível para instalar este conteúdo."}
        </p>
      ) : (
        <div className="mx-auto max-w-6xl">
          <div className="mb-5 flex flex-wrap items-center gap-2">
            {categories[kind].map(([id, label]) => (
              <button
                key={id}
                type="button"
                aria-pressed={category === id}
                onClick={() => {
                  setHits(null);
                  setCategory(category === id ? null : id);
                }}
                className="h-8 rounded-full border border-line bg-card px-3.5 text-[13px] font-medium transition-colors hover:border-muted aria-pressed:border-accent aria-pressed:bg-accent aria-pressed:text-on-accent"
              >
                {label}
              </button>
            ))}
            {target && (
              <label className="ml-auto flex items-center gap-2 text-[13px] text-muted">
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
            <div className="mb-4 flex items-center gap-4">
              <p role="alert" className="text-[13px] text-danger">
                A busca falhou: {failure}
              </p>
              <Button onClick={() => load(0)}>Tentar novamente</Button>
            </div>
          )}
          {hits?.length === 0 && (
            <p className="py-12 text-center text-sm text-muted">Nada encontrado.</p>
          )}
          <ul className="grid grid-cols-[repeat(auto-fill,minmax(15.5rem,1fr))] gap-4">
            {!hits &&
              !failure &&
              Array.from({ length: 6 }, (_, index) => (
                <li key={index} aria-hidden="true" className="h-76 rounded-xl bg-hover/50" />
              ))}
            {hits?.map((hit) =>
              hit === featured ? (
                <Featured key={hit.project_id} hit={hit}>
                  {button(hit, true)}
                </Featured>
              ) : (
                <Card key={hit.project_id} hit={hit}>
                  {button(hit, false)}
                </Card>
              ),
            )}
          </ul>
          {hits && hits.length < total && (
            <div className="mt-6 text-center">
              <Button onClick={() => load(hits.length)}>Carregar mais</Button>
            </div>
          )}
        </div>
      )}
    </div>
  );
}
