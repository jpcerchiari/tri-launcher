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
import { Button, Dialog, Section, SliderRow, TextField } from "../ui";
import type { Run } from "../useLauncher";
import { memoryRow, splitArgs } from "./GameConfig";
import { ContentList } from "./ContentList";
import { PlayButton, StatusLine, describe } from "./Instances";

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

  if (lines.length === 0) return null;
  return (
    <section>
      <h2 className="mb-2 text-[13px] font-semibold">Log da última partida</h2>
      <pre
        ref={box}
        tabIndex={0}
        className="h-64 overflow-auto rounded-lg border border-line bg-bg p-3 font-mono text-xs select-text"
      >
        {lines.join("\n")}
      </pre>
    </section>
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
      onSubmit={(event) => {
        event.preventDefault();
        void props.run(updateInstance(instance.id, { name, memoryMb, jvmArgs: splitArgs(args) }));
      }}
    >
      <Section title="Ajustes desta instância">
        <div className="p-3">
          <TextField
            label="Nome"
            required
            maxLength={80}
            value={name}
            onChange={(e) => setName(e.target.value)}
          />
        </div>
        <SliderRow {...memoryRow(props.totalMemoryMb)} value={memoryMb} onChange={setMemoryMb} />
        <div className="p-3">
          <TextField
            label="Argumentos do Java"
            value={args}
            placeholder="Vazio usa os recomendados pela versão"
            onChange={(e) => setArgs(e.target.value)}
          />
        </div>
        <div className="flex justify-end p-3">
          <Button type="submit" disabled={props.busy || !changed || !name.trim()}>
            Salvar
          </Button>
        </div>
      </Section>
    </form>
  );
}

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
  const [copying, setCopying] = useState(false);
  const busy = instance.id in data.status || copying;
  const error = data.errors[instance.id];

  return (
    <div className="mx-auto max-w-xl pb-6">
      <button
        type="button"
        onClick={() => props.onOpen(null)}
        className="mb-3 rounded text-[13px] text-muted transition-colors hover:text-text"
      >
        ← Instâncias
      </button>
      <div className="mb-5 flex items-center justify-between gap-3">
        <div className="min-w-0">
          <h1 className="truncate text-lg font-semibold">{instance.name}</h1>
          <p className="text-[13px] text-muted tabular-nums">
            {data.status[instance.id] ? (
              <StatusLine data={data} id={instance.id} progress={props.progress} />
            ) : (
              `Minecraft ${describe(instance)}`
            )}
          </p>
        </div>
        <PlayButton data={data} id={instance.id} run={run} />
      </div>
      {error && !data.status[instance.id] && (
        <p role="alert" className="mb-5 rounded-lg border border-line p-3 text-[13px] text-danger">
          {error}
        </p>
      )}
      <div className="mb-8 flex flex-wrap gap-2">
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

      <ContentList instance={instance} busy={busy} run={run} onExplore={props.onExplore} />
      <Settings
        key={`${instance.memory_mb} ${instance.jvm_args.join(" ")} ${instance.name}`}
        instance={instance}
        totalMemoryMb={data.total_memory_mb}
        busy={busy}
        run={run}
      />
      <Log id={instance.id} />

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
