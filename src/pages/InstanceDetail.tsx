import { listen } from "@tauri-apps/api/event";
import { useEffect, useRef, useState } from "react";
import {
  type Instance,
  type Progress,
  type Snapshot,
  applyConfig,
  deleteInstance,
  duplicateInstance,
  openInstanceFolder,
  readLog,
  updateInstance,
} from "../api";
import { PlaceList } from "../Places";
import { Problems } from "../Problems";
import { Button, Dialog, MemoryCard, Tabs, TextField } from "../ui";
import type { Run } from "../useLauncher";
import { splitArgs } from "./GameConfig";
import { ContentList } from "./ContentList";
import { InstanceHero } from "./Instances";

function Log({ id }: { id: string }) {
  const [lines, setLines] = useState<string[]>([]);
  const box = useRef<HTMLPreElement>(null);

  useEffect(() => {
    const load = () => void readLog(id).then(setLines);
    load();
    const added = listen<{ id: string; lines: string[] }>("log", ({ payload }) => {
      if (payload.id === id) setLines((all) => [...all, ...payload.lines].slice(-1000));
    });
    // Uma nova partida começa com o log vazio.
    const changed = listen("changed", load);
    return () => {
      void added.then((stop) => stop());
      void changed.then((stop) => stop());
    };
  }, [id]);

  useEffect(() => {
    box.current?.scrollTo({ top: box.current.scrollHeight });
  }, [lines]);

  if (lines.length === 0)
    return (
      <p className="rounded-xl border border-line bg-card p-8 text-center text-[13px] text-muted">
        O log aparece aqui depois da primeira partida.
      </p>
    );
  return (
    <pre
      ref={box}
      tabIndex={0}
      aria-label="Log da última partida"
      className="h-96 overflow-auto rounded-xl border border-line bg-[#07090c] p-4 font-mono text-xs leading-relaxed text-white/85 select-text"
    >
      {lines.join("\n")}
    </pre>
  );
}

function Settings(props: { instance: Instance; totalMemoryMb: number; busy: boolean; run: Run }) {
  const { instance } = props;
  const [name, setName] = useState(instance.name);
  const [memoryMb, setMemoryMb] = useState(instance.memory_mb);
  const [args, setArgs] = useState(instance.jvm_args.join(" "));
  const changed =
    name !== instance.name ||
    memoryMb !== instance.memory_mb ||
    splitArgs(args).join(" ") !== instance.jvm_args.join(" ");

  return (
    <form
      className="grid gap-4"
      onSubmit={(event) => {
        event.preventDefault();
        void props.run(updateInstance(instance.id, { name, memoryMb, jvmArgs: splitArgs(args) }));
      }}
    >
      <MemoryCard totalMb={props.totalMemoryMb} value={memoryMb} onChange={setMemoryMb} />
      <div className="grid gap-4 rounded-xl border border-line bg-card p-4 md:grid-cols-2">
        <TextField
          label="Nome"
          required
          maxLength={80}
          value={name}
          onChange={(e) => setName(e.target.value)}
        />
        <TextField
          label="Argumentos do Java"
          value={args}
          placeholder="Vazio usa os recomendados pela versão"
          onChange={(e) => setArgs(e.target.value)}
        />
      </div>
      <Button
        type="submit"
        variant="primary"
        className="h-10 justify-self-end px-6"
        disabled={props.busy || !changed || !name.trim()}
      >
        Salvar
      </Button>
    </form>
  );
}

const tabs = [
  { value: "content", label: "Conteúdo" },
  { value: "places", label: "Mundos" },
  { value: "settings", label: "Ajustes" },
  { value: "log", label: "Log" },
] as const;

export function InstanceDetail(props: {
  instance: Instance;
  data: Snapshot;
  progress?: Progress;
  run: Run;
  onOpen: (id: string | null) => void;
  onExplore: () => void;
}) {
  const { instance, data, run } = props;
  const [confirming, setConfirming] = useState<"delete" | "config" | null>(null);
  const [tab, setTab] = useState<(typeof tabs)[number]["value"]>("content");
  const [copying, setCopying] = useState(false);
  const busy = instance.id in data.status || copying;
  const error = data.errors[instance.id];

  return (
    <div className="pb-6">
      <InstanceHero instance={instance} data={data} progress={props.progress} run={run}>
        <Button variant="glass" className="h-12 px-5" onClick={() => props.onOpen(null)}>
          Voltar
        </Button>
        <div className="ml-auto">
          <Tabs label="Partes da instância" value={tab} tabs={tabs} onChange={setTab} />
        </div>
      </InstanceHero>
      <div className="mx-auto max-w-5xl">
        {data.problems[instance.id] ? (
          <section className="mb-8">
            <h2 className="mb-3 text-[17px]">O jogo não abriu</h2>
            <Problems data={data} id={instance.id} run={run} onLog={() => setTab("log")} />
          </section>
        ) : (
          error &&
          !data.status[instance.id] && (
            <p
              role="alert"
              className="mb-5 rounded-lg border border-danger p-3 text-[13px] font-medium text-danger"
            >
              {error}
            </p>
          )
        )}
        {tab === "content" && (
          <ContentList instance={instance} busy={busy} run={run} onExplore={props.onExplore} />
        )}
        {tab === "places" && <PlaceList id={instance.id} data={data} run={run} />}
        {tab === "settings" && (
          <>
            <Settings
              key={`${instance.memory_mb} ${instance.jvm_args.join(" ")} ${instance.name}`}
              instance={instance}
              totalMemoryMb={data.total_memory_mb}
              busy={busy}
              run={run}
            />
            <div className="mt-8 flex border-t border-line pt-6 flex-wrap gap-2">
              <Button onClick={() => void run(openInstanceFolder(instance.id))}>Abrir pasta</Button>
              <Button
                disabled={busy}
                onClick={async () => {
                  setCopying(true);
                  const id = await run(duplicateInstance(instance.id));
                  setCopying(false);
                  if (id) props.onOpen(id);
                }}
              >
                {copying ? "Duplicando…" : "Duplicar"}
              </Button>
              <Button disabled={busy} onClick={() => setConfirming("config")}>
                Aplicar config universal
              </Button>
              <Button variant="danger" disabled={busy} onClick={() => setConfirming("delete")}>
                Excluir
              </Button>
            </div>
          </>
        )}
        {tab === "log" && <Log id={instance.id} />}
      </div>

      {confirming === "delete" && (
        <Dialog title={`Excluir “${instance.name}”?`} onClose={() => setConfirming(null)}>
          <p className="mb-5 text-sm text-muted">
            Os mundos e arquivos desta instância vão para a lixeira do sistema.
          </p>
          <div className="flex justify-end gap-2">
            <Button onClick={() => setConfirming(null)}>Cancelar</Button>
            <Button
              variant="danger"
              onClick={async () => {
                setConfirming(null);
                await run(deleteInstance(instance.id));
              }}
            >
              Excluir
            </Button>
          </div>
        </Dialog>
      )}
      {confirming === "config" && (
        <Dialog title="Aplicar config universal?" onClose={() => setConfirming(null)}>
          <p className="mb-5 text-sm text-muted">
            O que você definiu na config universal substitui os ajustes desta instância. As opções
            atuais do jogo ficam salvas em options.txt.bak.
          </p>
          <div className="flex justify-end gap-2">
            <Button onClick={() => setConfirming(null)}>Cancelar</Button>
            <Button
              variant="primary"
              onClick={() => {
                setConfirming(null);
                void run(applyConfig(instance.id));
              }}
            >
              Aplicar
            </Button>
          </div>
        </Dialog>
      )}
    </div>
  );
}
