import { useEffect, useState } from "react";
import { type Snapshot, type SpaceParts, type SpaceUsage, cleanSpace, spaceUsage } from "./api";
import { Scene } from "./Scene";
import { biomeFor, sections } from "./scene";
import { Button, Studio } from "./ui";

const number = new Intl.NumberFormat("pt-BR", { maximumFractionDigits: 1 });

export function bytes(size: number) {
  if (size >= 1e9) return `${number.format(size / 1e9)} GB`;
  if (size >= 1e6) return `${Math.round(size / 1e6)} MB`;
  return size > 0 ? "Menos de 1 MB" : "0 MB";
}

const parts: { key: keyof SpaceParts; label: string; color: string }[] = [
  { key: "worlds", label: "Mundos", color: "#4ade80" },
  { key: "mods", label: "Mods", color: "#60a5fa" },
  { key: "packs", label: "Recursos e shaders", color: "#c084fc" },
  { key: "screenshots", label: "Capturas", color: "#fbbf24" },
  { key: "other", label: "Outros", color: "#94a3b8" },
];
const game = { label: "Arquivos do jogo", color: "#f472b6" };

const sum = (one: SpaceParts) => parts.reduce((total, { key }) => total + one[key], 0);

function Bar({ pieces, total }: { pieces: { color: string; size: number }[]; total: number }) {
  return (
    <span aria-hidden="true" className="flex h-2.5 gap-0.5 overflow-hidden rounded-full bg-white/8">
      {pieces
        .filter(({ size }) => size > 0)
        .map(({ color, size }) => (
          <span
            key={color}
            className="h-full min-w-1"
            style={{ background: color, width: `${(size / total) * 100}%` }}
          />
        ))}
    </span>
  );
}

/** Espaço usado por instância e limpeza do que nenhuma usa. */
export function Storage(props: { data: Snapshot; onClose: () => void }) {
  const { data } = props;
  const [usage, setUsage] = useState<SpaceUsage | null>(null);
  const [freed, setFreed] = useState<number | null>(null);
  const [busy, setBusy] = useState(false);
  const [failure, setFailure] = useState<string | null>(null);

  useEffect(() => {
    spaceUsage().then(setUsage, (e) => setFailure(String(e)));
  }, []);

  const unused = usage ? usage.unused.versions + usage.unused.java + usage.unused.mods : 0;
  const clean = () => {
    setBusy(true);
    setFailure(null);
    cleanSpace()
      .then((after) => {
        setFreed(unused);
        setUsage(after);
      })
      .catch((e) => setFailure(String(e)))
      .finally(() => setBusy(false));
  };

  const all = Object.values(usage?.instances ?? {});
  const totals = parts.map(({ key, label, color }) => ({
    label,
    color,
    size: all.reduce((total, one) => total + one[key], 0),
  }));
  totals.push({ ...game, size: usage?.game ?? 0 });
  const total = totals.reduce((sum, { size }) => sum + size, 0) + unused;
  const list = data.instances
    .flatMap((instance) => {
      const one = usage?.instances[instance.id];
      return one ? [{ instance, one, size: sum(one) }] : [];
    })
    .sort((a, b) => b.size - a.size);
  const largest = Math.max(1, ...list.map(({ size }) => size));
  const playing = Object.keys(data.status).length > 0;

  return (
    <Studio
      label="Armazenamento"
      onClose={props.onClose}
      header={<h1 className="text-3xl">Armazenamento</h1>}
      side={
        <>
          <div className="relative flex min-h-44 w-full flex-1 flex-col justify-end overflow-hidden rounded-xl p-4">
            <Scene biome={sections.preferences} seed="armazenamento" tile={20} />
            <div className="absolute inset-0 bg-linear-to-t from-[#0b0e13] to-transparent to-70%" />
            <p className="display relative text-4xl tabular-nums">{usage ? bytes(total) : "…"}</p>
            <p className="relative text-[13px] text-white/75">em uso pelo launcher</p>
          </div>
          <div className="w-full">
            <Bar pieces={totals} total={Math.max(1, total)} />
            <dl className="mt-3 text-[13px]">
              {totals.map(({ label, color, size }) => (
                <div key={label} className="flex items-center gap-2 py-1">
                  <span
                    aria-hidden="true"
                    className="size-2.5 rounded-sm"
                    style={{ background: color }}
                  />
                  <dt className="flex-1 text-muted">{label}</dt>
                  <dd className="font-semibold tabular-nums">{usage ? bytes(size) : "…"}</dd>
                </div>
              ))}
            </dl>
          </div>
          {failure && (
            <p role="alert" className="w-full text-[13px] text-danger">
              {failure}
            </p>
          )}
          <Button
            variant="primary"
            className="display h-12 w-full text-[15px] tabular-nums"
            disabled={busy || playing || unused === 0}
            onClick={clean}
          >
            {busy ? "Limpando…" : unused > 0 ? `Liberar ${bytes(unused)}` : "Nada a limpar"}
          </Button>
          <p role="status" className="text-center text-xs text-balance text-muted">
            {freed !== null
              ? `${bytes(freed)} liberados.`
              : playing
                ? "Feche o jogo para limpar."
                : "Mundos, capturas e mods instalados não são apagados."}
          </p>
        </>
      }
    >
      <div className="min-h-0 flex-1 md:-mr-3 md:overflow-y-auto md:pr-3">
        {!usage && !failure && (
          <p role="status" className="text-[13px] text-muted">
            Calculando…
          </p>
        )}
        {usage && unused > 0 && (
          <section className="mb-7">
            <h2 className="text-[17px]">Sem uso</h2>
            <p className="mt-1 mb-3 text-[13px] text-muted">
              Nenhuma instância precisa destes arquivos. O launcher os baixa novamente se
              necessário.
            </p>
            <dl className="grid gap-2.5 sm:grid-cols-3">
              {[
                ["Versões do jogo", usage.unused.versions] as const,
                ["Java", usage.unused.java] as const,
                ["Mods e pacotes", usage.unused.mods] as const,
              ].map(([label, size]) => (
                <div key={label} className="rounded-xl border border-line bg-card p-4">
                  <dt className="text-[13px] text-muted">{label}</dt>
                  <dd className="display mt-1 text-[19px] tabular-nums">{bytes(size)}</dd>
                </div>
              ))}
            </dl>
          </section>
        )}
        {list.length > 0 && (
          <section className="mb-4">
            <h2 className="mb-3 text-[17px]">Instâncias</h2>
            <ul className="grid gap-2.5">
              {list.map(({ instance, one, size }) => (
                <li
                  key={instance.id}
                  className="flex items-center gap-4 rounded-xl border border-line bg-card p-3"
                >
                  <span className="relative h-14 w-24 shrink-0 overflow-hidden rounded-lg">
                    <Scene biome={biomeFor(instance)} seed={instance.id} tile={8} />
                  </span>
                  <div className="min-w-0 flex-1">
                    <p className="flex justify-between gap-3 text-[14px] font-bold">
                      <span className="truncate">{instance.name}</span>
                      <span className="shrink-0 tabular-nums">{bytes(size)}</span>
                    </p>
                    <p className="mt-0.5 mb-2 truncate text-xs text-muted">
                      {parts
                        .filter(({ key }) => one[key] >= 1e6)
                        .map(({ key, label }) => `${label}: ${bytes(one[key])}`)
                        .join(", ") || "Instância vazia"}
                    </p>
                    <Bar
                      pieces={parts.map(({ key, color }) => ({ color, size: one[key] }))}
                      total={largest}
                    />
                  </div>
                </li>
              ))}
            </ul>
          </section>
        )}
      </div>
    </Studio>
  );
}
