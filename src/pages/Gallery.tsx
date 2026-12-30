import { useEffect, useRef, useState } from "react";
import {
  type Shot,
  type Snapshot,
  deleteShot,
  listShots,
  setBackground,
  shotUrl,
  showShot,
} from "../api";
import { Hero } from "../Hero";
import { sections } from "../scene";
import { Button } from "../ui";
import type { Run } from "../useLauncher";

const day = (seconds: number) =>
  new Date(seconds * 1000).toLocaleDateString("pt-BR", { dateStyle: "long" });
const month = (seconds: number) =>
  new Date(seconds * 1000).toLocaleDateString("pt-BR", { month: "long", year: "numeric" });
const keyOf = ({ instance, file }: Shot) => `${instance}/${file}`;

/** Um print na tela toda, com o que dá para fazer com ele. */
function Viewer(props: {
  shot: Shot;
  name: string;
  busy: boolean;
  run: Run;
  onMove: (step: number) => void;
  onDeleted: () => void;
  onClose: () => void;
}) {
  const { shot, name, run } = props;
  const ref = useRef<HTMLDialogElement>(null);
  const [done, setDone] = useState(false);
  const [confirming, setConfirming] = useState(false);
  const key = keyOf(shot);
  useEffect(() => ref.current?.showModal(), []);
  useEffect(() => {
    setDone(false);
    setConfirming(false);
  }, [key]);

  return (
    <dialog
      ref={ref}
      aria-label={`Captura de ${name}`}
      onClose={props.onClose}
      onKeyDown={({ key }) => {
        const step = { ArrowLeft: -1, ArrowRight: 1 }[key];
        if (step) props.onMove(step);
      }}
      className="on-dark size-full max-h-none max-w-none bg-[#07090c]/95 text-white backdrop:bg-transparent"
    >
      <div className="flex size-full flex-col gap-4 p-5">
        <img
          key={key}
          src={shotUrl("full", shot)}
          alt={`Captura de ${name},  ${day(shot.taken)}`}
          className="min-h-0 flex-1 rounded-lg object-contain"
        />
        <div className="flex flex-wrap items-center gap-2">
          <div className="mr-auto min-w-0">
            <p className="truncate text-[15px] font-semibold">{name}</p>
            <p className="text-[13px] text-white/65">{day(shot.taken)}</p>
          </div>
          {confirming ? (
            <>
              <p className="text-[13px]">Mandar para a lixeira?</p>
              <Button variant="glass" onClick={() => setConfirming(false)}>
                Cancelar
              </Button>
              <Button
                variant="glass"
                className="text-[#ff9aa0]"
                onClick={async () => {
                  const gone = await run(deleteShot(shot).then(() => true));
                  if (gone) props.onDeleted();
                }}
              >
                Excluir
              </Button>
            </>
          ) : (
            <>
              <Button
                variant="primary"
                disabled={props.busy || done}
                onClick={async () =>
                  setDone(
                    (await run(setBackground(shot.instance, shot.file).then(() => true))) ?? false,
                  )
                }
              >
                {done ? "Fundo definido" : "Definir como fundo"}
              </Button>
              <Button variant="glass" onClick={() => void run(showShot(shot))}>
                Abrir em outro aplicativo
              </Button>
              <Button variant="glass" onClick={() => setConfirming(true)}>
                Excluir
              </Button>
            </>
          )}
          <Button variant="glass" aria-label="Captura anterior" onClick={() => props.onMove(-1)}>
            ←
          </Button>
          <Button variant="glass" aria-label="Próxima captura" onClick={() => props.onMove(1)}>
            →
          </Button>
          <Button variant="glass" onClick={() => ref.current?.close()}>
            Fechar
          </Button>
        </div>
      </div>
    </dialog>
  );
}

export function Gallery({ data, run }: { data: Snapshot; run: Run }) {
  const [shots, setShots] = useState<Shot[] | null>(null);
  const [filter, setFilter] = useState("");
  const [open, setOpen] = useState<string | null>(null);
  const load = () => void run(listShots()).then((all) => setShots(all ?? []));
  useEffect(load, []);

  const names = new Map(data.instances.map(({ id, name }) => [id, name]));
  const nameOf = (shot: Shot) => names.get(shot.instance) ?? shot.instance;
  const owners = [...new Set(shots?.map(({ instance }) => instance))];
  const shown = shots?.filter(({ instance }) => !filter || instance === filter) ?? [];
  const index = shown.findIndex((shot) => keyOf(shot) === open);
  const months = new Map<string, Shot[]>();
  for (const shot of shown) {
    const title = month(shot.taken);
    months.set(title, [...(months.get(title) ?? []), shot]);
  }

  return (
    <div className="pb-6">
      <Hero
        size={shown[0] ? undefined : "short"}
        biome={sections.gallery}
        seed="prints"
        image={shown[0] && shotUrl("full", shown[0])}
        title="Capturas de tela"
        detail={
          shown[0]
            ? `Mais recente: ${nameOf(shown[0])}, ${day(shown[0].taken)}`
            : "Capturas de todas as instâncias."
        }
      >
        {owners.length > 1 && (
          <select
            aria-label="Instância"
            value={filter}
            onChange={(e) => setFilter(e.target.value)}
            className="h-11 max-w-72 rounded-lg border border-white/25 bg-[#07090c]/65 px-3 text-[14px] text-white"
          >
            <option value="">Todas as instâncias</option>
            {owners.map((id) => (
              <option key={id} value={id}>
                {names.get(id) ?? id}
              </option>
            ))}
          </select>
        )}
      </Hero>
      {shots?.length === 0 && (
        <p className="rounded-xl border border-line bg-card p-8 text-center text-[13px] text-muted">
          Nenhuma captura de tela. Pressione F2 durante o jogo para criar uma.
        </p>
      )}
      {[...months].map(([title, list]) => (
        <section key={title} className="mb-8">
          <h2 className="mb-3 text-[17px] first-letter:uppercase">{title}</h2>
          <ul className="grid grid-cols-[repeat(auto-fill,minmax(14rem,1fr))] gap-3">
            {list.map((shot) => (
              // O recuo abre espaço para o contorno do foco, que o `li` corta.
              <li
                key={keyOf(shot)}
                className="-m-1 p-1 [contain-intrinsic-size:auto_8rem] [content-visibility:auto]"
              >
                <button
                  type="button"
                  onClick={() => setOpen(keyOf(shot))}
                  className="group relative block aspect-video w-full overflow-hidden rounded-lg bg-hover text-left"
                >
                  <img
                    src={shotUrl("thumb", shot)}
                    alt={`Captura de ${nameOf(shot)}, ${day(shot.taken)}`}
                    loading="lazy"
                    className="size-full object-cover transition-transform duration-200 group-hover:scale-[1.04]"
                  />
                  <span className="absolute inset-x-0 bottom-0 truncate bg-linear-to-t from-black/75 to-transparent px-3 pt-6 pb-2 text-xs font-semibold text-white">
                    {nameOf(shot)}
                  </span>
                </button>
              </li>
            ))}
          </ul>
        </section>
      ))}
      {shown[index] && (
        <Viewer
          shot={shown[index]}
          name={nameOf(shown[index])}
          busy={shown[index].instance in data.status}
          run={run}
          onMove={(step) => {
            const next = shown[(index + step + shown.length) % shown.length];
            if (next) setOpen(keyOf(next));
          }}
          onDeleted={() => {
            const next = shown[index + 1] ?? shown[index - 1];
            setOpen(next ? keyOf(next) : null);
            load();
          }}
          onClose={() => setOpen(null)}
        />
      )}
    </div>
  );
}
