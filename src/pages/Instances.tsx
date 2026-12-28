import { useReducedMotion } from "motion/react";
import { type ReactNode, useEffect, useRef, useState } from "react";
import {
  type GameVersion,
  type Instance,
  type LoaderKind,
  type Progress,
  type Snapshot,
  backgroundOf,
  createInstance,
  importInstance,
  loaderVersions,
  play,
  stop,
  versions,
} from "../api";
import { Hero, HeroText, ProgressBar } from "../Hero";
import { Player } from "../Player";
import { RecentPlaces } from "../Places";
import { CrashNotice } from "../Problems";
import { Picture } from "../Scene";
import { biomeOf } from "../scene";
import { playTime } from "../time";
import { Button, Dialog, TextField, inputClass } from "../ui";
import type { Run } from "../useLauncher";

const stages = {
  java: "Baixando o Java",
  game: "Baixando o jogo",
  loader: "Instalando o loader",
  assets: "Baixando os recursos",
  content: "Baixando conteúdo",
  engine: "Baixando o motor do Bedrock",
  bedrock: "Instalando o Bedrock",
};

export const loaderNames: Record<LoaderKind, string> = {
  fabric: "Fabric",
  quilt: "Quilt",
  neoforge: "NeoForge",
  forge: "Forge",
};

export function describe({ version, loader }: Instance) {
  return loader ? `${version}, ${loaderNames[loader.kind]} ${loader.version}` : version;
}

export function PlayButton(props: { data: Snapshot; id: string; run: Run; big?: boolean }) {
  const { data, id, run } = props;
  const className = props.big ? "h-12 px-12 text-[17px] display" : "";
  const status = data.status[id];
  if (status) {
    return (
      <Button
        variant={props.big ? "glass" : "plain"}
        className={className}
        onClick={() => void run(stop(id))}
      >
        {status === "running" ? "Fechar jogo" : "Cancelar"}
      </Button>
    );
  }
  return (
    <Button
      variant="primary"
      className={className}
      disabled={!data.can_play}
      title={data.can_play ? undefined : "Entre com sua conta Microsoft"}
      onClick={() => void run(play(id))}
    >
      Jogar
    </Button>
  );
}

export function StatusLine(props: { data: Snapshot; id: string; progress?: Progress }) {
  const status = props.data.status[props.id];
  if (status === "running") return <>Jogo aberto</>;
  if (status !== "installing") return null;
  const { progress } = props;
  if (progress?.stage === "loader") return <>{stages.loader}…</>;
  if (!progress || progress.done === progress.total) return <>Preparando…</>;
  return (
    <>
      {stages[progress.stage]}: {progress.done} de {progress.total}
    </>
  );
}

function InstanceDetails(props: { instance: Instance; data: Snapshot; progress?: Progress }) {
  const { instance, data } = props;
  if (data.status[instance.id]) {
    return <StatusLine data={data} id={instance.id} progress={props.progress} />;
  }
  return (
    <>
      {`Minecraft ${describe(instance)}, ${when(instance.last_played)}${played(instance)}`}
      {!data.can_play && (
        <span className="mt-1 block">Para jogar, entre com sua conta Microsoft.</span>
      )}
    </>
  );
}

function InstanceActions(props: {
  instance: Instance;
  data: Snapshot;
  progress?: Progress;
  run: Run;
  children?: ReactNode;
}) {
  const { instance, data, progress } = props;
  const downloading =
    data.status[instance.id] === "installing" && progress && progress.done < progress.total;
  return (
    <>
      <PlayButton big data={data} id={instance.id} run={props.run} />
      {props.children}
      {downloading && <ProgressBar value={progress.done / progress.total} />}
    </>
  );
}

/** Topo da página de uma instância, com a paisagem dela. */
export function InstanceHero(props: Parameters<typeof InstanceActions>[0]) {
  const { instance } = props;
  return (
    <Hero
      biome={biomeOf(instance.id)}
      seed={instance.id}
      image={backgroundOf(instance)}
      title={instance.name}
      detail={<InstanceDetails {...props} />}
    >
      <InstanceActions {...props} />
    </Hero>
  );
}

function played({ played }: Instance) {
  return played < 60 ? "" : `, ${playTime(played)} de jogo`;
}

function when(seconds: number | null) {
  if (!seconds) return "nunca jogada";
  const date = new Date(seconds * 1000);
  return `jogada em ${date.toLocaleDateString("pt-BR", { day: "numeric", month: "short" })}`;
}

function CreateDialog(props: {
  /** Progresso de uma importação. */
  progress?: Progress;
  onClose: () => void;
  onCreated: (id: string) => void;
}) {
  const { progress } = props;
  const [all, setAll] = useState<GameVersion[] | null>(null);
  const [failure, setFailure] = useState<string | null>(null);
  const [snapshots, setSnapshots] = useState(false);
  const [name, setName] = useState("");
  const [version, setVersion] = useState("");
  const [kind, setKind] = useState<LoaderKind | "">("");
  const [busy, setBusy] = useState<"create" | "import" | null>(null);

  useEffect(() => {
    versions().then(
      ({ versions }) => setAll(versions),
      (e) => setFailure(String(e)),
    );
  }, []);

  const shown = all?.filter(({ type }) => type === "release" || snapshots) ?? [];
  const selected = shown.some(({ id }) => id === version) ? version : (shown[0]?.id ?? "");

  const create = async () => {
    let loader = null;
    if (kind) {
      const found = await loaderVersions(kind, selected);
      const best = found.find(({ stable }) => stable) ?? found[0];
      if (!best) throw `o ${loaderNames[kind]} ainda não existe para o Minecraft ${selected}`;
      loader = { kind, version: best.version };
    }
    return createInstance(name.trim() || selected, selected, loader);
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

  return (
    <Dialog title="Nova instância" biome="floresta" onClose={props.onClose}>
      <form
        className="flex flex-col gap-4"
        onSubmit={(event) => {
          event.preventDefault();
          start("create");
        }}
      >
        <TextField
          label="Nome"
          autoFocus
          maxLength={80}
          value={name}
          placeholder={selected}
          onChange={(e) => setName(e.target.value)}
        />
        <label className="flex flex-col gap-1.5 text-[13px]">
          Versão do Minecraft
          <select
            className={inputClass}
            value={selected}
            disabled={!all}
            onChange={(e) => setVersion(e.target.value)}
          >
            {shown.map(({ id }) => (
              <option key={id}>{id}</option>
            ))}
          </select>
        </label>
        <label className="flex items-center gap-2 text-[13px]">
          <input
            type="checkbox"
            className="accent-accent"
            checked={snapshots}
            onChange={(e) => setSnapshots(e.target.checked)}
          />
          Mostrar snapshots e versões antigas
        </label>
        <fieldset className="text-[13px]">
          <legend className="mb-1.5">Mods</legend>
          <div className="flex flex-wrap gap-2">
            {[["", "Sem mods"], ...Object.entries(loaderNames)].map(([value, label]) => (
              <label
                key={value}
                className="rounded-md border border-line bg-card px-3 py-2 font-semibold transition-colors hover:border-muted has-checked:border-accent has-checked:bg-accent has-checked:text-on-accent has-focus-visible:outline-2 has-focus-visible:outline-offset-2 has-focus-visible:outline-(--focus)"
              >
                <input
                  type="radio"
                  name="loader"
                  checked={kind === value}
                  onChange={() => setKind(value as LoaderKind | "")}
                  className="sr-only"
                />
                {label}
              </label>
            ))}
          </div>
        </fieldset>
        {failure && (
          <p role="alert" className="text-[13px] text-danger">
            Não deu certo: {failure}
          </p>
        )}
        <div className="flex flex-wrap justify-end gap-2">
          <Button
            className="mr-auto tabular-nums"
            title="Abre um arquivo .mrpack, como o que um amigo compartilhou"
            disabled={busy !== null}
            onClick={() => start("import")}
          >
            {busy !== "import"
              ? "Importar arquivo"
              : progress && progress.done < progress.total
                ? `${progress.done} de ${progress.total}`
                : "Importando…"}
          </Button>
          <Button onClick={props.onClose}>Cancelar</Button>
          <Button variant="primary" type="submit" disabled={!selected || busy !== null}>
            {busy === "create" ? "Criando…" : "Criar"}
          </Button>
        </div>
      </form>
    </Dialog>
  );
}

export function Instances(props: {
  data: Snapshot;
  progress: Record<string, Progress>;
  run: Run;
  /** Instância em destaque, que dá a paisagem e a cor da janela. */
  selected: Instance | undefined;
  onSelect: (id: string) => void;
  onOpen: (id: string) => void;
  onExplore: () => void;
  /** Quanto da página já rolou, de 0 a 1. */
  onScroll: (amount: number) => void;
}) {
  const { data, run, selected } = props;
  const page = useRef<HTMLDivElement>(null);
  const still = useReducedMotion();
  const [creating, setCreating] = useState(false);
  const create = () => setCreating(true);
  const progress = selected && props.progress[selected.id];

  return (
    <>
      <div
        ref={page}
        className="on-dark -mx-8 flex h-full flex-col overflow-y-auto px-8"
        onScroll={({ currentTarget: { scrollTop, clientHeight } }) =>
          props.onScroll(Math.min(1, scrollTop / (clientHeight * 0.4)))
        }
      >
        {selected ? (
          <>
            {/* Deixa à vista uma fileira e o começo da próxima. */}
            <div className="flex min-h-[calc(100%-11rem)] shrink-0 flex-col">
              <div className="mt-auto flex flex-col gap-5 md:mt-0 md:min-h-64 md:flex-1 md:flex-row-reverse md:items-end md:justify-between">
                <Player data={data} run={run} />
                <div className="min-w-0">
                  <HeroText
                    title={selected.name}
                    detail={<InstanceDetails instance={selected} data={data} progress={progress} />}
                  />
                  <CrashNotice
                    key={selected.id}
                    data={data}
                    id={selected.id}
                    run={run}
                    onOpen={props.onOpen}
                  />
                </div>
              </div>
              <div className="mt-6 mb-7 flex flex-wrap items-center gap-3">
                <InstanceActions instance={selected} data={data} progress={progress} run={run}>
                  <Button
                    variant="glass"
                    className="h-12 px-5"
                    onClick={() => props.onOpen(selected.id)}
                  >
                    Mods e ajustes
                  </Button>
                </InstanceActions>
                <div className="flex gap-2 md:ml-auto">
                  <Button variant="glass" className="h-12 px-5" onClick={props.onExplore}>
                    Instalar modpack
                  </Button>
                  <Button variant="glass" className="h-12 px-5" onClick={create}>
                    Nova instância
                  </Button>
                </div>
              </div>
              <RecentPlaces data={data} run={run} onSelect={props.onSelect} />
            </div>
            <ul className="grid shrink-0 grid-cols-[repeat(auto-fill,minmax(10rem,1fr))] gap-x-3 gap-y-4 pt-1 pb-8">
              {byRecent(data.instances).map((instance) => (
                <li
                  key={instance.id}
                  className="[contain-intrinsic-size:auto_8.75rem] [content-visibility:auto]"
                >
                  <button
                    type="button"
                    aria-pressed={instance.id === selected.id}
                    onClick={() => {
                      props.onSelect(instance.id);
                      page.current?.scrollTo({ top: 0, behavior: still ? "instant" : "smooth" });
                    }}
                    className="group block w-full rounded-lg text-left text-white"
                  >
                    <span className="relative block h-24 overflow-hidden rounded-lg border-2 border-white/15 transition-colors group-hover:border-white/50 group-aria-pressed:border-accent">
                      <Picture
                        biome={biomeOf(instance.id)}
                        seed={instance.id}
                        image={backgroundOf(instance, true)}
                        tile={11}
                      />
                    </span>
                    <span className="mt-2 block truncate text-[13px] font-semibold text-white/75 transition-colors group-hover:text-white group-aria-pressed:text-white">
                      {instance.name}
                    </span>
                    <span className="block truncate text-xs text-white/65 tabular-nums">
                      {data.status[instance.id] ? (
                        <StatusLine
                          data={data}
                          id={instance.id}
                          progress={props.progress[instance.id]}
                        />
                      ) : (
                        describe(instance)
                      )}
                    </span>
                  </button>
                </li>
              ))}
            </ul>
          </>
        ) : (
          <div className="mt-auto flex flex-col gap-5 pb-10 md:mt-0 md:min-h-64 md:flex-1 md:flex-row-reverse md:items-end md:justify-between">
            <Player data={data} run={run} />
            <div className="min-w-0">
              <HeroText
                title="Nenhuma instância"
                detail="Crie a primeira ou comece por um modpack pronto. Cada uma tem sua versão, seus mundos e seus mods."
              />
              <div className="mt-7 flex flex-wrap gap-3">
                <Button
                  variant="primary"
                  className="display h-12 px-9 text-[17px]"
                  onClick={create}
                >
                  Nova instância
                </Button>
                <Button variant="glass" className="h-12 px-6" onClick={props.onExplore}>
                  Ver modpacks
                </Button>
              </div>
            </div>
          </div>
        )}
      </div>
      {creating && (
        <CreateDialog
          progress={props.progress["@import"]}
          onClose={() => setCreating(false)}
          onCreated={props.onSelect}
        />
      )}
    </>
  );
}

export function byRecent(instances: Instance[]) {
  return instances.toSorted((a, b) => (b.last_played ?? 0) - (a.last_played ?? 0));
}
