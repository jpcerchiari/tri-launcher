import { type ComponentProps, type ReactNode, useEffect, useRef, useState } from "react";
import { type GameConfig, saveConfig } from "../api";
import { actions, keyFromButton, keyFromCode, keyLabel } from "../keys";
import type { Run } from "../useLauncher";
import { Hero } from "../Hero";
import { VideoPreview } from "../VideoPreview";
import { fullscreenGlyph, tearGlyph, vsyncGlyph, windowGlyph } from "../glyphs";
import { Keyboard } from "../Keyboard";
import { sections } from "../scene";
import {
  MemoryCard,
  Row,
  Section,
  Segmented,
  SelectRow,
  SettingCard,
  Tabs,
  TextField,
  fill,
} from "../ui";

const languages = [
  { value: "", label: "Padrão do jogo" },
  { value: "pt_br", label: "Português (Brasil)" },
  { value: "pt_pt", label: "Português (Portugal)" },
  { value: "en_us", label: "English (US)" },
  { value: "es_es", label: "Español" },
  { value: "fr_fr", label: "Français" },
  { value: "de_de", label: "Deutsch" },
  { value: "it_it", label: "Italiano" },
  { value: "ja_jp", label: "日本語" },
];

const volumes = [
  ["master", "Volume geral"],
  ["music", "Música"],
  ["weather", "Clima"],
  ["block", "Blocos"],
  ["hostile", "Criaturas hostis"],
  ["neutral", "Criaturas amigáveis"],
  ["player", "Jogadores"],
  ["ambient", "Ambiente"],
] as const;

const hotbar = actions.find(({ title }) => title === "Barra rápida")!;

const tabs = [
  { value: "controls", label: "Controles" },
  { value: "video", label: "Vídeo" },
  { value: "audio", label: "Áudio" },
  { value: "java", label: "Java" },
] as const;

type Tab = (typeof tabs)[number]["value"];
type CardProps = ComponentProps<typeof SettingCard>;
type NumberField = "mouse_sensitivity" | "fov" | "render_distance" | "max_fps" | "gui_scale";

const percent = (value: number) => `${Math.round(value * 100)}%`;

export function splitArgs(text: string) {
  return text.split(/\s+/).filter(Boolean);
}

function KeyButton(props: {
  label: string;
  value: string;
  waiting: boolean;
  onWaiting: (waiting: boolean) => void;
  onChange: (key: string) => void;
}) {
  const { waiting, onWaiting: setWaiting, onChange } = props;

  useEffect(() => {
    if (!waiting) return;
    const pick = (event: Event, key: string | null) => {
      event.preventDefault();
      event.stopPropagation();
      if (key) onChange(key);
      setWaiting(false);
    };
    const onKey = (event: KeyboardEvent) =>
      pick(event, event.code === "Escape" ? null : keyFromCode(event.code));
    // O clique que escolhe a tecla não pode acionar o que estiver embaixo.
    const swallow = (event: Event) => {
      event.preventDefault();
      event.stopPropagation();
    };
    const onMouse = (event: MouseEvent) => {
      window.addEventListener("click", swallow, true);
      window.addEventListener("contextmenu", swallow, true);
      setTimeout(() => {
        window.removeEventListener("click", swallow, true);
        window.removeEventListener("contextmenu", swallow, true);
      }, 300);
      pick(event, keyFromButton(event.button));
    };
    const cancel = () => setWaiting(false);
    window.addEventListener("keydown", onKey, true);
    window.addEventListener("mousedown", onMouse, true);
    window.addEventListener("blur", cancel);
    return () => {
      window.removeEventListener("keydown", onKey, true);
      window.removeEventListener("mousedown", onMouse, true);
      window.removeEventListener("blur", cancel);
    };
  }, [waiting, setWaiting, onChange]);

  return (
    <button
      type="button"
      aria-label={`${props.label}: ${waiting ? "pressione uma tecla" : keyLabel(props.value)}`}
      onClick={() => setWaiting(true)}
      className={`h-8 w-full truncate rounded-md border border-line px-2 text-[13px] font-medium transition-colors ${waiting ? "bg-accent text-on-accent" : "bg-bg hover:bg-hover"}`}
    >
      {waiting ? "Pressione uma tecla" : keyLabel(props.value)}
    </button>
  );
}

export function GameConfigPage(props: { initial: GameConfig; totalMemoryMb: number; run: Run }) {
  const [config, setConfig] = useState(props.initial);
  const [tab, setTab] = useState<Tab>("controls");
  const [waitingId, setWaitingId] = useState<string | null>(null);
  const [highlighted, setHighlighted] = useState<string | null>(null);
  const pending = useRef<{ timer: number; config: GameConfig } | null>(null);
  const { run } = props;

  const flush = useRef(() => {
    if (!pending.current) return;
    clearTimeout(pending.current.timer);
    void run(saveConfig(pending.current.config));
    pending.current = null;
  });
  useEffect(() => flush.current, []);

  const change = (patch: Partial<GameConfig>) => {
    const next = { ...config, ...patch };
    setConfig(next);
    if (pending.current) clearTimeout(pending.current.timer);
    pending.current = { timer: window.setTimeout(flush.current, 200), config: next };
  };
  const setEntry = <T,>(map: Record<string, T>, key: string, value: T | null) => {
    const { [key]: _, ...rest } = map;
    return value === null ? rest : { ...rest, [key]: value };
  };

  const used = new Map<string, { id: string; label: string }[]>();
  for (const [id, label, standard] of actions.flatMap((group) => group.items)) {
    const key = config.keys[id] ?? standard;
    used.set(key, [...(used.get(key) ?? []), { id, label }]);
  }

  const card = (field: NumberField, setting: Omit<CardProps, "value" | "onChange">) => (
    <SettingCard
      {...setting}
      value={config[field]}
      onChange={(value) => change({ [field]: value })}
    />
  );
  const choice = (
    label: string,
    field: "vsync" | "fullscreen",
    fallback: boolean,
    options: { value: boolean; label: string; icon: ReactNode }[],
  ) => (
    <div className="rounded-xl border border-line bg-card p-4">
      <div className="mb-3 flex min-h-6 items-center justify-between gap-2 text-[13px] font-semibold text-muted">
        {label}
        {config[field] !== null && (
          <button
            type="button"
            onClick={() => change({ [field]: null })}
            aria-label={`${label}: voltar ao padrão`}
            className="rounded px-1.5 py-0.5 text-xs font-normal transition-colors hover:bg-hover hover:text-text"
          >
            Padrão
          </button>
        )}
      </div>
      <Segmented
        label={label}
        value={config[field] ?? fallback}
        options={options}
        onChange={(value) => change({ [field]: value })}
      />
    </div>
  );
  const waitingLabel =
    actions.flatMap(({ items }) => items).find(([id]) => id === waitingId)?.[1] ?? null;
  const keyButton = (id: string, label: string, key: string) => (
    <KeyButton
      label={label}
      value={key}
      waiting={waitingId === id}
      onWaiting={(waiting) => setWaitingId(waiting ? id : null)}
      onChange={(value) => change({ keys: setEntry(config.keys, id, value) })}
    />
  );
  const keys = (title: string) => (
    <Section title={title}>
      {actions
        .find((group) => group.title === title)!
        .items.map(([id, label, standard]) => {
          const custom = config.keys[id];
          const key = custom ?? standard;
          return (
            <div
              key={id}
              onPointerEnter={() => setHighlighted(key)}
              onPointerLeave={() => setHighlighted(null)}
            >
              <Row
                label={label}
                hint={
                  (used.get(key)?.length ?? 0) > 1
                    ? "Tecla atribuída a mais de uma ação"
                    : undefined
                }
                onReset={
                  custom === undefined
                    ? undefined
                    : () => change({ keys: setEntry(config.keys, id, null) })
                }
              >
                <span className="flex w-36">{keyButton(id, label, key)}</span>
              </Row>
            </div>
          );
        })}
    </Section>
  );

  return (
    <div className="pb-6">
      <Hero
        size="short"
        biome={sections.config}
        seed="config"
        title="Configuração universal"
        detail="Aplicada automaticamente às novas instâncias da Java Edition."
      >
        <Tabs label="Categoria" value={tab} tabs={tabs} onChange={setTab} />
      </Hero>
      <div className="mx-auto max-w-5xl">
        {tab === "controls" && (
          <>
            <Keyboard
              waiting={waitingLabel}
              used={used}
              highlighted={highlighted}
              onPick={setWaitingId}
            />
            <div className="grid items-start gap-x-5 md:grid-cols-2">
              <div>
                {keys("Movimento")}
                <div className="mb-8">
                  {card("mouse_sensitivity", {
                    label: "Sensibilidade do mouse",
                    fallback: 0.5,
                    min: 0,
                    max: 1,
                    step: 0.005,
                    format: (value) => `${Math.round(value * 200)}%`,
                  })}
                </div>
              </div>
              {keys("Ações do jogo")}
              <section className="md:col-span-2">
                <h2 className="mb-2.5 text-[15px]">Barra rápida</h2>
                <div className="grid grid-cols-3 gap-2 lg:grid-cols-9">
                  {hotbar.items.map(([id, label, standard]) => {
                    const custom = config.keys[id];
                    return (
                      <div
                        key={id}
                        className="flex flex-col items-center gap-2 rounded-lg border border-line bg-card px-2 py-3 text-xs text-muted"
                      >
                        {label}
                        {keyButton(id, label, custom ?? standard)}
                        {custom !== undefined && (
                          <button
                            type="button"
                            onClick={() => change({ keys: setEntry(config.keys, id, null) })}
                            aria-label={`${label}: voltar ao padrão`}
                            className="rounded px-1.5 py-0.5 transition-colors hover:bg-hover hover:text-text"
                          >
                            Padrão
                          </button>
                        )}
                      </div>
                    );
                  })}
                </div>
              </section>
            </div>
          </>
        )}
        {tab === "video" && (
          <div className="grid items-start gap-4 md:grid-cols-[minmax(0,1.35fr)_minmax(0,1fr)]">
            <div className="grid gap-4 md:sticky md:top-0">
              <VideoPreview
                fov={config.fov ?? 70}
                chunks={config.render_distance ?? 12}
                guiScale={config.gui_scale ?? 0}
                fullscreen={config.fullscreen ?? false}
              />
              <div className="grid gap-4 lg:grid-cols-2">
                {choice("Tela", "fullscreen", false, [
                  { value: false, label: "Janela", icon: windowGlyph },
                  { value: true, label: "Tela cheia", icon: fullscreenGlyph },
                ])}
                {choice("Sincronização vertical", "vsync", true, [
                  { value: true, label: "Ativada", icon: vsyncGlyph },
                  { value: false, label: "Desativada", icon: tearGlyph },
                ])}
              </div>
            </div>
            <div className="grid gap-4">
              {card("fov", {
                label: "Campo de visão",
                fallback: 70,
                min: 30,
                max: 110,
                step: 1,
                format: (value) => `${value}°`,
              })}
              {card("render_distance", {
                label: "Distância de renderização",
                fallback: 12,
                min: 2,
                max: 32,
                step: 1,
                format: (value) => `${value} chunks`,
              })}
              {card("gui_scale", {
                label: "Tamanho da interface",
                fallback: 0,
                min: 0,
                max: 4,
                step: 1,
                format: (value) => (value === 0 ? "Automático" : `${value}x`),
              })}
              {card("max_fps", {
                label: "Limite de FPS",
                fallback: 120,
                min: 10,
                max: 260,
                step: 10,
                format: (value) => (value === 260 ? "Ilimitado" : `${value} fps`),
              })}
              <div className="rounded-xl border border-line bg-card">
                <SelectRow
                  label="Idioma"
                  value={config.language ?? ""}
                  options={languages}
                  onChange={(value) => change({ language: value || null })}
                />
              </div>
            </div>
          </div>
        )}
        {tab === "audio" && (
          <div className="grid grid-cols-4 gap-y-8 rounded-xl border border-line bg-card px-3 py-6 md:grid-cols-8">
            {volumes.map(([id, label]) => {
              const custom = config.volumes[id];
              const value = custom ?? 1;
              return (
                <div key={id} className="flex flex-col items-center gap-3 px-1 text-center">
                  <output
                    htmlFor={id}
                    className={`display text-[17px] tabular-nums ${custom === undefined ? "text-muted" : ""}`}
                  >
                    {percent(value)}
                  </output>
                  <span className="relative h-44 w-8">
                    <input
                      id={id}
                      type="range"
                      min={0}
                      max={1}
                      step={0.01}
                      value={value}
                      style={fill(value, 0, 1)}
                      aria-orientation="vertical"
                      aria-valuetext={percent(value)}
                      onChange={(e) =>
                        change({ volumes: setEntry(config.volumes, id, e.target.valueAsNumber) })
                      }
                      className="fader"
                    />
                  </span>
                  <label htmlFor={id} className="min-h-8 text-xs leading-tight font-semibold">
                    {label}
                  </label>
                  <button
                    type="button"
                    disabled={custom === undefined}
                    onClick={() => change({ volumes: setEntry(config.volumes, id, null) })}
                    aria-label={`${label}: voltar ao padrão`}
                    className="rounded px-1.5 py-0.5 text-xs text-muted transition-colors hover:bg-hover hover:text-text disabled:invisible"
                  >
                    Padrão
                  </button>
                </div>
              );
            })}
          </div>
        )}
        {tab === "java" && (
          <div className="grid gap-4">
            <MemoryCard
              totalMb={props.totalMemoryMb}
              value={config.memory_mb}
              onChange={(memory_mb) => change({ memory_mb })}
            />
            <div className="rounded-xl border border-line bg-card p-4">
              <TextField
                label="Argumentos do Java"
                spellCheck={false}
                defaultValue={config.jvm_args.join(" ")}
                placeholder="Recomendados para a versão"
                onChange={(e) => change({ jvm_args: splitArgs(e.target.value) })}
              />
            </div>
          </div>
        )}
      </div>
    </div>
  );
}
