import { useEffect, useState } from "react";
import {
  type GameVersion,
  type Instance,
  type LoaderKind,
  type Progress,
  type Snapshot,
  createInstance,
  loaderVersions,
  play,
  stop,
  versions,
} from "../api";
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

export function PlayButton({ data, id, run }: { data: Snapshot; id: string; run: Run }) {
  const status = data.status[id];
  if (status) {
    return (
      <Button onClick={() => void run(stop(id))}>
        {status === "running" ? "Fechar jogo" : "Cancelar"}
      </Button>
    );
  }
  return (
    <Button
      variant="primary"
      disabled={!data.can_play}
      title={data.can_play ? undefined : "Entre com sua conta Microsoft em Preferências"}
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

function when(seconds: number | null) {
  if (!seconds) return "nunca jogada";
  const date = new Date(seconds * 1000);
  return `jogada em ${date.toLocaleDateString("pt-BR", { day: "numeric", month: "short" })}`;
}

function CreateDialog(props: { onClose: () => void; onCreated: (id: string) => void }) {
  const [all, setAll] = useState<GameVersion[] | null>(null);
  const [failure, setFailure] = useState<string | null>(null);
  const [snapshots, setSnapshots] = useState(false);
  const [name, setName] = useState("");
  const [version, setVersion] = useState("");
  const [kind, setKind] = useState<LoaderKind | "">("");
  const [busy, setBusy] = useState(false);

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

  return (
    <Dialog title="Nova instância" onClose={props.onClose}>
      <form
        className="flex flex-col gap-4"
        onSubmit={(event) => {
          event.preventDefault();
          setBusy(true);
          setFailure(null);
          create().then(
            (id) => {
              props.onClose();
              props.onCreated(id);
            },
            (e) => {
              setFailure(String(e));
              setBusy(false);
            },
          );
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
        <label className="flex flex-col gap-1.5 text-[13px]">
          Mods
          <select
            className={inputClass}
            value={kind}
            onChange={(e) => setKind(e.target.value as LoaderKind | "")}
          >
            <option value="">Sem mods</option>
            {Object.entries(loaderNames).map(([value, label]) => (
              <option key={value} value={value}>
                {label}
              </option>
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
        {failure && (
          <p role="alert" className="text-[13px] text-danger">
            Não deu certo: {failure}
          </p>
        )}
        <div className="flex justify-end gap-2">
          <Button onClick={props.onClose}>Cancelar</Button>
          <Button variant="primary" type="submit" disabled={!selected || busy}>
            {busy ? "Criando…" : "Criar"}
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
  onOpen: (id: string) => void;
}) {
  const { data, run } = props;
  const [creating, setCreating] = useState(false);
  const createButton = (
    <Button
      variant={data.instances.length ? "plain" : "primary"}
      onClick={() => setCreating(true)}
    >
      Nova instância
    </Button>
  );

  return (
    <>
      {data.instances.length === 0 ? (
        <div className="grid h-full place-content-center justify-items-center gap-2 text-center">
          <h1 className="text-lg font-semibold">Nenhuma instância</h1>
          <p className="mb-3 max-w-sm text-sm text-balance text-muted">
            Cada instância é uma instalação separada do Java Edition, com sua versão, seus mundos
            e seus mods.
          </p>
          {createButton}
        </div>
      ) : (
        <div className="mx-auto max-w-3xl">
          <div className="mb-4 flex items-center justify-between gap-3">
            <h1 className="text-lg font-semibold">Instâncias</h1>
            {createButton}
          </div>
          <ul className="divide-y divide-line rounded-lg border border-line">
            {data.instances.map((instance) => (
              <li key={instance.id} className="flex items-center gap-3 pr-3">
                <button
                  type="button"
                  onClick={() => props.onOpen(instance.id)}
                  className="min-w-0 flex-1 rounded-lg px-4 py-3 text-left transition-colors hover:bg-hover"
                >
                  <span className="block truncate text-sm font-medium">{instance.name}</span>
                  <span className="block truncate text-[13px] text-muted tabular-nums">
                    {data.status[instance.id] ? (
                      <StatusLine
                        data={data}
                        id={instance.id}
                        progress={props.progress[instance.id]}
                      />
                    ) : data.errors[instance.id] ? (
                      <span className="text-danger">{data.errors[instance.id]}</span>
                    ) : (
                      `${describe(instance)}, ${when(instance.last_played)}`
                    )}
                  </span>
                </button>
                <PlayButton data={data} id={instance.id} run={run} />
              </li>
            ))}
          </ul>
        </div>
      )}
      {creating && (
        <CreateDialog onClose={() => setCreating(false)} onCreated={props.onOpen} />
      )}
    </>
  );
}
