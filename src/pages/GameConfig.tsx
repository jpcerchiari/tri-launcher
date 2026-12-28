import { useEffect, useRef, useState } from "react";
import { type GameConfig, saveConfig } from "../api";
import { actions, keyFromButton, keyFromCode, keyLabel } from "../keys";
import type { Run } from "../useLauncher";
import { Row, Section, SelectRow, SliderRow, inputClass } from "../ui";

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

const toggles = [
  { value: "", label: "Padrão do jogo" },
  { value: "true", label: "Ligado" },
  { value: "false", label: "Desligado" },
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

const percent = (value: number) => `${Math.round(value * 100)}%`;

export function memoryRow(totalMb: number) {
  return {
    label: "RAM máxima",
    fallback: 2048,
    min: 1024,
    max: Math.max(2048, Math.floor(totalMb / 512) * 512),
    step: 512,
    format: (mb: number) => `${(mb / 1024).toLocaleString("pt-BR")} GB`,
  };
}

export function splitArgs(text: string) {
  return text.split(/\s+/).filter(Boolean);
}

function KeyButton(props: { label: string; value: string; onChange: (key: string) => void }) {
  const [waiting, setWaiting] = useState(false);
  const { onChange } = props;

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
  }, [waiting, onChange]);

  return (
    <button
      type="button"
      aria-label={`${props.label}: ${waiting ? "aperte uma tecla" : keyLabel(props.value)}`}
      onClick={() => setWaiting(true)}
      className={`h-8 w-40 truncate rounded-md border border-line px-2 text-[13px] font-medium transition-colors ${waiting ? "bg-accent text-on-accent" : "bg-bg hover:bg-hover"}`}
    >
      {waiting ? "Aperte uma tecla…" : keyLabel(props.value)}
    </button>
  );
}

export function GameConfigPage(props: { initial: GameConfig; totalMemoryMb: number; run: Run }) {
  const [config, setConfig] = useState(props.initial);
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

  const used = new Map<string, number>();
  for (const [id, , standard] of actions.flatMap((group) => group.items)) {
    const key = config.keys[id] ?? standard;
    used.set(key, (used.get(key) ?? 0) + 1);
  }

  const toggle = (label: string, field: "vsync" | "fullscreen") => (
    <SelectRow
      label={label}
      value={config[field] === null ? "" : String(config[field])}
      options={toggles}
      onChange={(value) => change({ [field]: value === "" ? null : value === "true" })}
    />
  );

  return (
    <div className="mx-auto max-w-2xl pb-6">
      <h1 className="text-4xl">Config universal</h1>
      <p className="mt-2 mb-6 text-sm text-pretty text-muted">
        Vale para todas as instâncias novas do Java Edition. Nas que já existem, use “Aplicar config
        universal” dentro da instância.
      </p>

      {actions.map((group) => (
        <Section key={group.title} title={group.title}>
          {group.items.map(([id, label, standard]) => {
            const custom = config.keys[id];
            const key = custom ?? standard;
            return (
              <Row
                key={id}
                label={label}
                hint={(used.get(key) ?? 0) > 1 ? "Tecla usada em mais de uma ação" : undefined}
                onReset={
                  custom === undefined
                    ? undefined
                    : () => change({ keys: setEntry(config.keys, id, null) })
                }
              >
                <KeyButton
                  label={label}
                  value={key}
                  onChange={(value) => change({ keys: setEntry(config.keys, id, value) })}
                />
              </Row>
            );
          })}
        </Section>
      ))}

      <Section title="Vídeo e controles">
        <SliderRow
          label="Sensibilidade do mouse"
          value={config.mouse_sensitivity}
          fallback={0.5}
          min={0}
          max={1}
          step={0.005}
          format={(value) => `${Math.round(value * 200)}%`}
          onChange={(mouse_sensitivity) => change({ mouse_sensitivity })}
        />
        <SliderRow
          label="Campo de visão"
          value={config.fov}
          fallback={70}
          min={30}
          max={110}
          step={1}
          format={(value) => `${value}°`}
          onChange={(fov) => change({ fov })}
        />
        <SliderRow
          label="Distância de renderização"
          value={config.render_distance}
          fallback={12}
          min={2}
          max={32}
          step={1}
          format={(value) => `${value} chunks`}
          onChange={(render_distance) => change({ render_distance })}
        />
        <SliderRow
          label="Limite de FPS"
          value={config.max_fps}
          fallback={120}
          min={10}
          max={260}
          step={10}
          format={(value) => (value === 260 ? "Ilimitado" : `${value} fps`)}
          onChange={(max_fps) => change({ max_fps })}
        />
        <SliderRow
          label="Tamanho da interface"
          value={config.gui_scale}
          fallback={0}
          min={0}
          max={4}
          step={1}
          format={(value) => (value === 0 ? "Automático" : String(value))}
          onChange={(gui_scale) => change({ gui_scale })}
        />
        {toggle("Sincronização vertical", "vsync")}
        {toggle("Tela cheia", "fullscreen")}
        <SelectRow
          label="Idioma"
          value={config.language ?? ""}
          options={languages}
          onChange={(value) => change({ language: value || null })}
        />
      </Section>

      <Section title="Áudio">
        {volumes.map(([id, label]) => (
          <SliderRow
            key={id}
            label={label}
            value={config.volumes[id] ?? null}
            fallback={1}
            min={0}
            max={1}
            step={0.01}
            format={percent}
            onChange={(value) => change({ volumes: setEntry(config.volumes, id, value) })}
          />
        ))}
      </Section>

      <Section title="Java">
        <SliderRow
          {...memoryRow(props.totalMemoryMb)}
          value={config.memory_mb}
          onChange={(memory_mb) => change({ memory_mb })}
        />
        <div className="p-3">
          <label className="flex flex-col gap-1.5 text-[13px]">
            Argumentos do Java
            <input
              className={inputClass}
              spellCheck={false}
              defaultValue={config.jvm_args.join(" ")}
              placeholder="Vazio usa os recomendados pela versão"
              onChange={(e) => change({ jvm_args: splitArgs(e.target.value) })}
            />
          </label>
        </div>
      </Section>
    </div>
  );
}
