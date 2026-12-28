import { useEffect, useState } from "react";
import {
  type GameConfig,
  type Instance,
  type Level,
  type PerformancePlan,
  type Progress,
  performancePlan,
  setPerformance,
} from "./api";
import { levelGlyphs } from "./glyphs";
import { loaderNames } from "./pages/Instances";
import { Button, PickCard, Studio } from "./ui";
import { working } from "./Updates";
import { VideoPreview } from "./VideoPreview";

/** Os mesmos valores que o Rust grava (`performance.rs`). */
export const levels: Record<
  Level,
  { label: string; hint: string; chunks: number; values: [string, string][] }
> = {
  quality: {
    label: "Qualidade",
    hint: "Maior alcance visual",
    chunks: 16,
    values: [
      ["Distância de renderização", "16 chunks"],
      ["Distância de simulação", "12 chunks"],
      ["Partículas", "Todas"],
      ["Nuvens", "Detalhadas"],
      ["Sombras de criaturas", "Ativadas"],
    ],
  },
  balanced: {
    label: "Equilibrado",
    hint: "Recomendado",
    chunks: 12,
    values: [
      ["Distância de renderização", "12 chunks"],
      ["Distância de simulação", "8 chunks"],
      ["Partículas", "Reduzidas"],
      ["Nuvens", "Rápidas"],
      ["Sombras de criaturas", "Ativadas"],
    ],
  },
  fast: {
    label: "FPS máximo",
    hint: "Visual simplificado",
    chunks: 8,
    values: [
      ["Distância de renderização", "8 chunks"],
      ["Distância de simulação", "5 chunks"],
      ["Partículas", "Mínimas"],
      ["Nuvens", "Desativadas"],
      ["Limite de FPS", "Ilimitado"],
    ],
  },
};
const order = Object.keys(levels) as Level[];

const effects: Record<string, string> = {
  sodium: "Renderização mais rápida",
  embeddium: "Renderização mais rápida",
  lithium: "Lógica do jogo otimizada",
  "ferrite-core": "Menor uso de memória",
  entityculling: "Não desenha criaturas escondidas",
  immediatelyfast: "Interface e textos mais rápidos",
  modernfix: "Abertura mais rápida",
  "dynamic-fps": "Menos uso em segundo plano",
};
const states = {
  installed: "Instalado",
  install: "Será instalado",
  unavailable: "Indisponível",
};

export function Performance(props: {
  instance: Instance;
  config: GameConfig;
  progress?: Progress;
  onClose: () => void;
}) {
  const { instance, config } = props;
  const [level, setLevel] = useState<Level>(instance.performance ?? "balanced");
  const [plan, setPlan] = useState<PerformancePlan | null>(null);
  const [busy, setBusy] = useState(false);
  const [failure, setFailure] = useState<string | null>(null);
  useEffect(() => {
    performancePlan(instance.id).then(setPlan, (e) => setFailure(String(e)));
  }, [instance.id]);

  const apply = () => {
    setBusy(true);
    setFailure(null);
    setPerformance(instance.id, level).then(props.onClose, (e) => {
      setFailure(String(e));
      setBusy(false);
    });
  };

  return (
    <Studio
      label="Desempenho"
      onClose={props.onClose}
      header={<h1 className="text-3xl">Desempenho</h1>}
      side={
        <>
          <div className="w-full">
            <VideoPreview
              fov={config.fov ?? 70}
              chunks={levels[level].chunks}
              guiScale={config.gui_scale ?? 0}
              fullscreen
            />
          </div>
          <dl className="w-full flex-1 divide-y divide-line text-[13px]">
            {levels[level].values.map(([name, value]) => (
              <div key={name} className="flex justify-between gap-3 py-2.5">
                <dt className="text-muted">{name}</dt>
                <dd className="font-semibold">{value}</dd>
              </div>
            ))}
          </dl>
          {failure && (
            <p role="alert" className="w-full text-[13px] text-danger">
              {failure}
            </p>
          )}
          <Button
            variant="primary"
            className="display h-12 w-full text-[15px] tabular-nums"
            disabled={busy || !plan}
            onClick={apply}
          >
            {busy ? working(props.progress, "Aplicando…") : "Aplicar"}
          </Button>
          <p className="text-center text-xs text-balance text-muted">
            A alteração pode ser desfeita na aba Conteúdo.
          </p>
        </>
      }
    >
      <div className="min-h-0 flex-1 md:-mr-3 md:overflow-y-auto md:pr-3">
        <div className="mb-7 grid gap-3 sm:grid-cols-3">
          {order.map((one) => (
            <PickCard
              key={one}
              title={levels[one].label}
              hint={levels[one].hint}
              used={instance.performance === one}
              selected={level === one}
              disabled={busy}
              onSelect={() => setLevel(one)}
              className="py-5"
            >
              {levelGlyphs[one]}
            </PickCard>
          ))}
        </div>
        <h2 className="mb-1 text-[17px]">Mods de otimização</h2>
        <p className="mb-3 text-[13px] text-muted">
          {plan?.loader
            ? `Os mesmos em todos os perfis. O ${loaderNames[plan.loader.kind]} ${plan.loader.version} também será instalado.`
            : "Os mesmos em todos os perfis."}
        </p>
        {plan ? (
          <ul className="grid gap-2.5 sm:grid-cols-2">
            {plan.mods.map(({ slug, title, state }) => (
              <li
                key={slug}
                className={`flex items-center gap-3 rounded-xl border border-line bg-card p-3 ${state === "unavailable" ? "opacity-50" : ""}`}
              >
                <div className="min-w-0 flex-1">
                  <p className="truncate text-[14px] font-bold">{title}</p>
                  <p className="truncate text-xs text-muted">{effects[slug]}</p>
                </div>
                <span
                  className={`shrink-0 text-xs font-semibold ${state === "install" ? "text-accent" : "text-muted"}`}
                >
                  {states[state]}
                </span>
              </li>
            ))}
          </ul>
        ) : (
          !failure && <p className="text-[13px] text-muted">Verificando compatibilidade…</p>
        )}
      </div>
    </Studio>
  );
}
