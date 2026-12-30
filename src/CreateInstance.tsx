import { useEffect, useRef, useState } from "react";
import {
  type GameVersion,
  type LoaderKind,
  type Progress,
  createInstance,
  importInstance,
  loaderVersions,
  versions,
} from "./api";
import { loaderGlyphs } from "./glyphs";
import { ImportCode } from "./ImportCode";
import { loaderNames } from "./names";
import { Scene } from "./Scene";
import { type BiomeName, biomeNames, biomeOf, biomes } from "./scene";
import { Button, PickCard, Studio, Tabs, inputClass } from "./ui";

const channels = [
  { value: "release", label: "Lançamentos" },
  { value: "snapshot", label: "Snapshots" },
  { value: "old", label: "Antigas" },
] as const;
type Channel = (typeof channels)[number]["value"];

const FEW = 12;
const STEP = 60;
const kinds = Object.keys(loaderNames) as LoaderKind[];

/** O mesmo ID que o launcher vai dar, para a prévia sortear a mesma paisagem. */
const slug = (name: string) =>
  name
    .toLowerCase()
    .normalize("NFD")
    .replace(/\p{M}/gu, "")
    .split(/[^a-z0-9]+/)
    .filter(Boolean)
    .join("-")
    .slice(0, 48) || "instancia";

/** Versão recomendada de cada loader; `null` quando não existe para o jogo. */
function useLoaders(version: string) {
  const [found, setFound] = useState<Record<string, string | null>>({});
  useEffect(() => {
    if (!version) return;
    // Espera a pessoa parar de trocar de versão.
    const timer = setTimeout(() => {
      for (const kind of kinds) {
        loaderVersions(kind, version).then(
          (list) => {
            const best = list.find(({ stable }) => stable) ?? list[0];
            setFound((all) => ({ ...all, [`${kind} ${version}`]: best?.version ?? null }));
          },
          // Sem resposta, a criação tenta de novo e explica o erro.
          () => {},
        );
      }
    }, 200);
    return () => clearTimeout(timer);
  }, [version]);
  return (kind: LoaderKind) => found[`${kind} ${version}`];
}

export function CreateInstance(props: {
  /** Progresso de uma importação. */
  progress?: Progress;
  onClose: () => void;
  onCreated: (id: string) => void;
}) {
  const { progress } = props;
  const [all, setAll] = useState<GameVersion[]>([]);
  const [failure, setFailure] = useState<string | null>(null);
  const [channel, setChannel] = useState<Channel>("release");
  const [limit, setLimit] = useState(FEW);
  // Redesenhar a cada tecla travaria a digitação: a prévia espera uma pausa.
  const field = useRef<HTMLInputElement>(null);
  const pause = useRef(0);
  const [name, setName] = useState("");
  const [version, setVersion] = useState<string | null>(null);
  const [kind, setKind] = useState<LoaderKind | "">("");
  const [chosenBiome, setBiome] = useState<BiomeName | null>(null);
  const [coding, setCoding] = useState(false);
  const [busy, setBusy] = useState<"create" | "import" | null>(null);

  useEffect(() => {
    versions().then(
      ({ versions }) => setAll(versions),
      (e) => setFailure(String(e)),
    );
  }, []);

  useEffect(() => () => clearTimeout(pause.current), []);

  const shown = all.filter(({ type }) => type.startsWith(channel));
  const latest = all.find(({ type }) => type === "release")?.id ?? "";
  const selected = version ?? latest;
  const title = name.trim() || selected || "Nova instância";
  const seed = slug(title);
  const biome = chosenBiome ?? biomeOf(seed);
  const loaderOf = useLoaders(selected);
  const unavailable = kind !== "" && loaderOf(kind) === null;

  const create = async () => {
    const typed = field.current?.value.trim() || selected;
    let loader = null;
    if (kind) {
      const found = await loaderVersions(kind, selected);
      const best = found.find(({ stable }) => stable) ?? found[0];
      if (!best) throw `O ${loaderNames[kind]} não está disponível para o Minecraft ${selected}.`;
      loader = { kind, version: best.version };
    }
    return createInstance(typed, selected, loader, chosenBiome ?? biomeOf(slug(typed)));
  };

  const start = (action: "create" | "import") => {
    setBusy(action);
    setFailure(null);
    (action === "create" ? create() : importInstance()).then(
      (id) => {
        setBusy(null);
        // Sem ID, a pessoa desistiu de escolher o arquivo.
        if (!id) return;
        props.onClose();
        props.onCreated(id);
      },
      (e) => {
        setFailure(String(e));
        setBusy(null);
      },
    );
  };

  if (coding) return <ImportCode {...props} />;
  return (
    <Studio
      label="Nova instância"
      accent={biomes[biome].accent}
      onClose={props.onClose}
      header={<h1 className="text-3xl">Nova instância</h1>}
      side={
        <form
          className="flex w-full flex-1 flex-col gap-3"
          onSubmit={(event) => {
            event.preventDefault();
            start("create");
          }}
        >
          <div className="relative flex min-h-56 flex-1 flex-col justify-end overflow-hidden rounded-xl p-4">
            <Scene biome={biome} seed={seed} tile={20} />
            <div className="absolute inset-0 bg-linear-to-t from-[#0b0e13] to-transparent to-60%" />
            <p className="display relative line-clamp-3 text-2xl leading-tight break-words">
              {title}
            </p>
            <p className="relative mt-1 text-[13px] text-white/80">
              {`Minecraft ${selected}${kind ? `, ${loaderNames[kind]}` : ""}`}
            </p>
          </div>
          <input
            ref={field}
            aria-label="Nome"
            autoFocus
            maxLength={80}
            spellCheck={false}
            placeholder="Nome da instância"
            onChange={() => {
              clearTimeout(pause.current);
              pause.current = window.setTimeout(() => setName(field.current?.value ?? ""), 250);
            }}
            className={`${inputClass} h-11 text-[14px]`}
          />
          {(failure || unavailable) && (
            <p role="alert" className="text-[13px] text-danger">
              {failure ??
                `O ${loaderNames[kind as LoaderKind]} não está disponível para o Minecraft ${selected}.`}
            </p>
          )}
          <Button
            variant="primary"
            type="submit"
            className="display h-12 text-[15px]"
            disabled={!selected || unavailable || busy !== null}
          >
            {busy === "create" ? "Criando…" : "Criar"}
          </Button>
          <div className="grid grid-cols-2 gap-2">
            <Button
              variant="glass"
              className="px-1"
              title="Importar uma instância com o código de um amigo"
              disabled={busy !== null}
              onClick={() => setCoding(true)}
            >
              Usar código
            </Button>
            <Button
              variant="glass"
              className="px-1 tabular-nums"
              title="Importar uma instância no formato .mrpack"
              disabled={busy !== null}
              onClick={() => start("import")}
            >
              {busy !== "import"
                ? "Importar arquivo"
                : progress && progress.done < progress.total
                  ? `${progress.done} de ${progress.total}`
                  : "Importando…"}
            </Button>
          </div>
        </form>
      }
    >
      <div className="min-h-0 flex-1 md:-mr-3 md:overflow-y-auto md:pr-3">
        <section className="mb-7">
          <div className="mb-3 flex flex-wrap items-center justify-between gap-3">
            <h2 className="text-[17px]">Versão do Minecraft</h2>
            <Tabs
              label="Tipo de versão"
              value={channel}
              tabs={channels}
              onChange={(next) => {
                setChannel(next);
                setLimit(FEW);
              }}
            />
          </div>
          <div className="grid grid-cols-[repeat(auto-fill,minmax(6.5rem,1fr))] gap-2">
            {shown.slice(0, limit).map(({ id }) => (
              <button
                key={id}
                type="button"
                aria-pressed={id === selected}
                onClick={() => setVersion(id)}
                className="flex h-14 flex-col items-center justify-center rounded-lg border-2 border-line bg-card px-1 transition-colors hover:border-muted aria-pressed:border-accent!"
              >
                <span className="max-w-full truncate text-[14px] font-bold tabular-nums">{id}</span>
                {id === latest && <span className="text-[11px] text-muted">Mais recente</span>}
              </button>
            ))}
          </div>
          {shown.length > limit && (
            <Button
              className="mt-3"
              onClick={() => setLimit((now) => (now === FEW ? STEP : now + STEP))}
            >
              Mostrar mais versões
            </Button>
          )}
        </section>
        <section className="mb-7">
          <h2 className="mb-3 text-[17px]">Mods</h2>
          <div className="grid grid-cols-[repeat(auto-fill,minmax(7.5rem,1fr))] gap-3">
            <PickCard
              title="Sem mods"
              hint="Original"
              selected={!kind}
              onSelect={() => setKind("")}
            >
              {loaderGlyphs[""]}
            </PickCard>
            {kinds.map((one) => {
              const best = loaderOf(one);
              return (
                <PickCard
                  key={one}
                  title={loaderNames[one]}
                  hint={best === null ? "Indisponível" : (best ?? "…")}
                  selected={kind === one}
                  disabled={best === null && kind !== one}
                  onSelect={() => setKind(one)}
                >
                  {loaderGlyphs[one]}
                </PickCard>
              );
            })}
          </div>
        </section>
        <section>
          <h2 className="mb-3 text-[17px]">Paisagem</h2>
          <Landscapes seed="nova" selected={biome} onSelect={setBiome} />
        </section>
      </div>
    </Studio>
  );
}

/** As paisagens que podem ficar no fundo de uma instância. */
export function Landscapes(props: {
  seed: string;
  selected: BiomeName | null;
  disabled?: boolean;
  onSelect: (biome: BiomeName) => void;
}) {
  return (
    <div className="grid grid-cols-[repeat(auto-fill,minmax(5.25rem,1fr))] gap-2">
      {biomeNames.map((name) => (
        <PickCard
          key={name}
          title={biomes[name].label}
          selected={props.selected === name}
          disabled={props.disabled}
          onSelect={() => props.onSelect(name)}
          className="overflow-hidden px-0! pt-0!"
        >
          <span className="relative block h-16 w-full">
            <Scene biome={name} seed={props.seed} tile={9} />
          </span>
        </PickCard>
      ))}
    </div>
  );
}
