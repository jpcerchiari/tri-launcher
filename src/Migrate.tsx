import { useEffect, useState } from "react";
import {
  type Instance,
  type Migration,
  type Progress,
  type GameVersion,
  migrateInstance,
  migration,
  versions,
} from "./api";
import { Scene } from "./Scene";
import { biomeFor, biomes } from "./scene";
import { loaderNames } from "./names";
import { Button, Studio } from "./ui";
import { working } from "./Updates";

const FEW = 12;

/** Cria uma cópia da instância em outra versão do Minecraft. */
export function Migrate(props: {
  instance: Instance;
  progress?: Progress;
  onClose: () => void;
  onCreated: (id: string) => void;
}) {
  const { instance } = props;
  const biome = biomeFor(instance);
  const [all, setAll] = useState<GameVersion[] | null>(null);
  const [picked, setPicked] = useState<string | null>(null);
  const [limit, setLimit] = useState(FEW);
  const [plan, setPlan] = useState<Migration | null>(null);
  const [busy, setBusy] = useState(false);
  const [failure, setFailure] = useState<string | null>(null);

  useEffect(() => {
    versions().then(
      ({ versions }) => {
        const here = versions.findIndex(({ id }) => id === instance.version);
        // Da mais nova para a mais antiga: só as que vêm depois da atual.
        const newer = versions.slice(0, Math.max(here, 0));
        setAll(newer.filter(({ type }) => type === "release"));
      },
      (e) => setFailure(String(e)),
    );
  }, [instance.version]);
  const selected = picked ?? all?.[0]?.id;

  useEffect(() => {
    if (!selected) return;
    let open = true;
    setPlan(null);
    setFailure(null);
    // Percorrer as versões pelo teclado não deve consultar todas.
    const pause = setTimeout(() => {
      migration(instance.id, selected).then(
        (found) => open && setPlan(found),
        (e) => open && setFailure(String(e)),
      );
    }, 250);
    return () => {
      open = false;
      clearTimeout(pause);
    };
  }, [instance.id, selected]);

  const start = () => {
    setBusy(true);
    setFailure(null);
    migrateInstance(instance.id, selected!, biome).then(
      (id) => {
        props.onClose();
        props.onCreated(id);
      },
      (e) => {
        setFailure(String(e));
        setBusy(false);
      },
    );
  };

  const kind = instance.loader?.kind;
  const items = plan?.items ?? [];
  const left = items.filter(({ to, kind }) => !to && kind === "mod");
  const ready = items.filter((item) => !left.includes(item));
  const blocked = plan
    ? plan.loader_missing
      ? `O ${loaderNames[kind!]} ainda não está disponível para o Minecraft ${selected}.`
      : plan.pack && !plan.pack.to
        ? `O modpack ${plan.pack.title} ainda não tem uma versão para o Minecraft ${selected}.`
        : null
    : null;

  return (
    <Studio
      label="Trocar versão do Minecraft"
      accent={biomes[biome].accent}
      onClose={props.onClose}
      header={<h1 className="text-3xl">Trocar versão</h1>}
      side={
        <>
          <div className="relative flex min-h-56 w-full flex-1 flex-col justify-end overflow-hidden rounded-xl p-4">
            <Scene biome={biome} seed={instance.id} tile={20} />
            <div className="absolute inset-0 bg-linear-to-t from-[#0b0e13] to-transparent to-70%" />
            <p className="display relative line-clamp-2 text-2xl leading-tight break-words">
              {instance.name}
            </p>
            <p className="relative mt-1 text-[14px] font-semibold tabular-nums">
              {selected ? `${instance.version} → ${selected}` : instance.version}
            </p>
          </div>
          {(failure || blocked) && (
            <p role="alert" className="w-full text-[13px] text-danger">
              {failure ?? blocked}
            </p>
          )}
          <Button
            variant="primary"
            className="display h-12 w-full text-[15px] tabular-nums"
            disabled={busy || !plan || Boolean(blocked)}
            onClick={start}
          >
            {busy ? working(props.progress, "Criando…") : "Criar cópia"}
          </Button>
          <p className="text-center text-xs text-balance text-muted">
            A instância atual não muda. A cópia inclui os mundos e as configurações.
          </p>
        </>
      }
    >
      <div className="min-h-0 flex-1 md:-mr-3 md:overflow-y-auto md:pr-3">
        <section className="mb-7">
          <h2 className="mb-3 text-[17px]">Versão do Minecraft</h2>
          {all?.length === 0 && (
            <p className="text-[13px] text-muted">A instância já usa a versão mais recente.</p>
          )}
          <div className="grid grid-cols-[repeat(auto-fill,minmax(6.5rem,1fr))] gap-2">
            {(all ?? []).slice(0, limit).map(({ id }) => (
              <button
                key={id}
                type="button"
                aria-pressed={id === selected}
                disabled={busy}
                onClick={() => setPicked(id)}
                className="h-12 rounded-lg border-2 border-line bg-card px-1 text-[14px] font-bold tabular-nums transition-colors hover:border-muted aria-pressed:border-accent!"
              >
                {id}
              </button>
            ))}
          </div>
          {(all?.length ?? 0) > limit && (
            <Button className="mt-3" onClick={() => setLimit(Infinity)}>
              Mostrar todas
            </Button>
          )}
        </section>
        {selected && !plan && !failure && (
          <p role="status" className="text-[13px] text-muted">
            Verificando compatibilidade…
          </p>
        )}
        {plan?.pack?.to && (
          <Moves
            title="Modpack"
            items={[{ ...plan.pack, to: plan.pack.to }]}
            hint="Os mods do modpack mudam com ele."
          />
        )}
        {left.length > 0 && !blocked && (
          <Moves
            title="Sem versão compatível"
            items={left}
            hint="Entram desativados na cópia e podem ser atualizados depois."
            missing
          />
        )}
        {ready.length > 0 && !blocked && <Moves title="Compatíveis" items={ready} />}
        {plan && !blocked && !plan.pack && items.length === 0 && (
          <p className="text-[13px] text-muted">Nenhum mod instalado.</p>
        )}
      </div>
    </Studio>
  );
}

function Moves(props: {
  title: string;
  hint?: string;
  missing?: boolean;
  items: { title: string; from: string; to: string | null }[];
}) {
  return (
    <section className="mb-7">
      <h2 className="text-[17px]">
        {props.title}{" "}
        <span className="font-sans text-[15px] font-normal text-muted">{props.items.length}</span>
      </h2>
      {props.hint && <p className="mt-1 text-[13px] text-muted">{props.hint}</p>}
      <ul className="mt-3 grid gap-2.5 sm:grid-cols-2">
        {props.items.map(({ title, from, to }, index) => (
          <li
            key={index}
            className={`min-w-0 rounded-xl border bg-card p-3 ${props.missing ? "border-danger/60" : "border-line"}`}
          >
            <p className="truncate text-[14px] font-bold">{title}</p>
            <p className="truncate text-xs text-muted" title={to ? `${from} → ${to}` : from}>
              {to && to !== from ? `Muda para ${to}` : from || "Instalado manualmente"}
            </p>
          </li>
        ))}
      </ul>
    </section>
  );
}
