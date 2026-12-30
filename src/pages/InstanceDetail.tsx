import { listen } from "@tauri-apps/api/event";
import { useEffect, useRef, useState } from "react";
import {
  type Instance,
  type Progress,
  type Shot,
  type Snapshot,
  applyConfig,
  backgroundOf,
  deleteInstance,
  duplicateInstance,
  listShots,
  openInstanceFolder,
  readLog,
  setBackground,
  setBiome,
  shotUrl,
  updateInstance,
} from "../api";
import { Landscapes } from "../CreateInstance";
import { Performance, levels } from "../Performance";
import { PlaceList } from "../Places";
import { loaderNames } from "../names";
import { Migrate } from "../Migrate";
import { SharedPack } from "../SharedPack";
import { ShortcutDialog } from "../Shortcut";
import { ShareInstance } from "../ShareInstance";
import { Problems } from "../Problems";
import { levelGlyphs, loaderGlyphs } from "../glyphs";
import { biomeFor } from "../scene";
import { Button, Dialog, MemoryCard, PickCard, Tabs, TextField } from "../ui";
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
      aria-label="Log da última execução"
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
          placeholder="Recomendados para a versão"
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

/** Fundo da instância: uma paisagem ou uma captura dela. A prévia é o topo da página. */
function Background(props: { instance: Instance; busy: boolean; run: Run }) {
  const { instance, busy, run } = props;
  const [shots, setShots] = useState<Shot[]>([]);
  useEffect(() => {
    listShots().then(
      (all) => setShots(all.filter((shot) => shot.instance === instance.id).slice(0, 6)),
      () => {},
    );
  }, [instance.id]);
  const picture = (title: string, url: string, selected: boolean, onSelect: () => void) => (
    <PickCard
      key={url}
      title={title}
      selected={selected}
      disabled={busy}
      onSelect={onSelect}
      className="overflow-hidden px-0! pt-0!"
    >
      <img src={url} alt="" className="h-16 w-full object-cover" />
    </PickCard>
  );
  return (
    <section className="mb-8">
      <h2 className="mb-3 text-[17px]">Fundo</h2>
      <Landscapes
        seed={instance.id}
        selected={instance.background ? null : biomeFor(instance)}
        disabled={busy}
        onSelect={(biome) => void run(setBiome(instance.id, biome))}
      />
      {(instance.background || shots.length > 0) && (
        <div className="mt-3 grid grid-cols-[repeat(auto-fill,minmax(7.5rem,1fr))] gap-3">
          {instance.background &&
            picture("Fundo atual", backgroundOf(instance, true)!, true, () => {})}
          {shots.map((shot) =>
            picture(
              new Date(shot.taken * 1000).toLocaleDateString("pt-BR", { dateStyle: "medium" }),
              shotUrl("thumb", shot),
              false,
              () => void run(setBackground(shot.instance, shot.file)),
            ),
          )}
        </div>
      )}
    </section>
  );
}

const tabs = [
  { value: "content", label: "Conteúdo" },
  { value: "places", label: "Mundos" },
  { value: "settings", label: "Configurações" },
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
  const [confirming, setConfirming] = useState<"delete" | "config" | "share" | "shortcut" | null>(
    null,
  );
  const [tab, setTab] = useState<(typeof tabs)[number]["value"]>("content");
  const [copying, setCopying] = useState(false);
  const [tuning, setTuning] = useState(false);
  const [moving, setMoving] = useState(false);
  const busy = instance.id in data.status || copying;
  const error = data.errors[instance.id];

  return (
    <div className="pb-6">
      <InstanceHero instance={instance} data={data} progress={props.progress} run={run}>
        <Button variant="glass" className="h-12 px-5" onClick={() => props.onOpen(null)}>
          Voltar
        </Button>
        <div className="ml-auto">
          <Tabs label="Seções da instância" value={tab} tabs={tabs} onChange={setTab} />
        </div>
      </InstanceHero>
      <div className="mx-auto max-w-5xl">
        {data.problems[instance.id] ? (
          <section className="mb-8">
            <h2 className="mb-3 text-[17px]">Falha ao iniciar o jogo</h2>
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
        {tab === "content" && <SharedPack instance={instance} data={data} busy={busy} run={run} />}
        {tab === "content" && (
          <ContentList
            instance={instance}
            busy={busy}
            progress={props.progress}
            run={run}
            onExplore={props.onExplore}
          />
        )}
        {tab === "places" && <PlaceList id={instance.id} data={data} run={run} />}
        {tab === "settings" && (
          <>
            <Background instance={instance} busy={busy} run={run} />
            <section className="mb-4 flex flex-wrap items-center gap-4 rounded-xl border border-line bg-card p-4">
              <span className="text-accent">{levelGlyphs[instance.performance ?? "balanced"]}</span>
              <div className="min-w-0 flex-1">
                <h2 className="text-[15px]">Desempenho</h2>
                <p className="text-[13px] text-muted">
                  {instance.performance
                    ? `Perfil ${levels[instance.performance].label}`
                    : "Mods de otimização e ajustes de vídeo em um clique"}
                </p>
              </div>
              <Button disabled={busy} onClick={() => setTuning(true)}>
                {instance.performance ? "Alterar perfil" : "Escolher perfil"}
              </Button>
            </section>
            <section className="mb-4 flex flex-wrap items-center gap-4 rounded-xl border border-line bg-card p-4">
              <span className="text-accent">{loaderGlyphs[instance.loader?.kind ?? ""]}</span>
              <div className="min-w-0 flex-1">
                <h2 className="text-[15px]">Versão do jogo</h2>
                <p className="text-[13px] text-muted">
                  {`Minecraft ${instance.version}${instance.loader ? `, ${loaderNames[instance.loader.kind]} ${instance.loader.version}` : ""}`}
                </p>
              </div>
              <Button disabled={busy} onClick={() => setMoving(true)}>
                Trocar versão
              </Button>
            </section>
            <Settings
              key={`${instance.memory_mb} ${instance.jvm_args.join(" ")} ${instance.name}`}
              instance={instance}
              totalMemoryMb={data.total_memory_mb}
              busy={busy}
              run={run}
            />
            <div className="mt-8 flex border-t border-line pt-6 flex-wrap gap-2">
              <Button disabled={busy} onClick={() => setConfirming("share")}>
                Compartilhar
              </Button>
              <Button onClick={() => setConfirming("shortcut")}>Criar atalho</Button>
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
                Aplicar configuração universal
              </Button>
              <Button variant="danger" disabled={busy} onClick={() => setConfirming("delete")}>
                Excluir
              </Button>
            </div>
          </>
        )}
        {tab === "log" && <Log id={instance.id} />}
      </div>

      {moving && (
        <Migrate
          instance={instance}
          progress={props.progress}
          onClose={() => setMoving(false)}
          onCreated={props.onOpen}
        />
      )}
      {tuning && (
        <Performance
          instance={instance}
          config={data.config}
          progress={props.progress}
          onClose={() => setTuning(false)}
        />
      )}
      {confirming === "share" && (
        <ShareInstance instance={instance} data={data} onClose={() => setConfirming(null)} />
      )}
      {confirming === "shortcut" && (
        <ShortcutDialog
          target={{ instance: instance.id, join: null, name: null }}
          title={instance.name}
          biome={biomeFor(instance)}
          run={run}
          onClose={() => setConfirming(null)}
        />
      )}
      {confirming === "delete" && (
        <Dialog title={`Excluir “${instance.name}”?`} onClose={() => setConfirming(null)}>
          <p className="mb-5 text-sm text-muted">
            Todos os arquivos da instância, incluindo mundos, serão movidos para a lixeira.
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
        <Dialog title="Aplicar configuração universal?" onClose={() => setConfirming(null)}>
          <p className="mb-5 text-sm text-muted">
            As configurações desta instância serão substituídas. Um backup das opções do jogo será
            salvo em options.txt.bak.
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
