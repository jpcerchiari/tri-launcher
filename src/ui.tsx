import * as m from "motion/react-m";
import {
  type CSSProperties,
  type ButtonHTMLAttributes,
  type InputHTMLAttributes,
  type ReactNode,
  useEffect,
  useId,
  useRef,
} from "react";
import { memoryGlyphs } from "./glyphs";
import { Scene } from "./Scene";
import type { BiomeName } from "./scene";

const variants = {
  primary: "bg-accent text-on-accent hover:brightness-110",
  plain: "border border-line bg-card hover:bg-hover",
  /** Sobre as paisagens. */
  glass: "border border-white/20 bg-[#07090c]/60 text-white hover:bg-white/15",
  danger: "border border-line bg-card text-danger hover:bg-hover",
};

export function Button({
  variant = "plain",
  className = "",
  ...props
}: ButtonHTMLAttributes<HTMLButtonElement> & { variant?: keyof typeof variants }) {
  return (
    <button
      type="button"
      className={`inline-flex h-9 shrink-0 items-center justify-center gap-2 rounded-md px-4 text-[13px] font-semibold transition active:scale-[0.98] disabled:opacity-45 ${variants[variant]} ${className}`}
      {...props}
    />
  );
}

export const inputClass =
  "h-9 w-full rounded-md border border-line bg-bg px-3 text-[13px] select-text placeholder:text-muted";

export function TextField({
  label,
  ...props
}: InputHTMLAttributes<HTMLInputElement> & { label: string }) {
  return (
    <label className="flex flex-col gap-1.5 text-[13px]">
      {label}
      <input className={inputClass} spellCheck={false} {...props} />
    </label>
  );
}

export function Dialog(props: {
  title: string;
  /** Cenário atrás do título. */
  biome?: BiomeName;
  onClose: () => void;
  children: ReactNode;
}) {
  const ref = useRef<HTMLDialogElement>(null);
  const title = useId();
  useEffect(() => ref.current?.showModal(), []);
  return (
    <dialog
      ref={ref}
      aria-labelledby={title}
      onClose={props.onClose}
      className="m-auto w-[min(26rem,calc(100vw-2rem))] bg-transparent text-text backdrop:bg-black/50"
    >
      <m.div
        className="overflow-hidden rounded-xl border border-line bg-panel p-6"
        initial={{ opacity: 0, scale: 0.97, y: 8 }}
        animate={{ opacity: 1, scale: 1, y: 0 }}
        transition={{ type: "spring", stiffness: 520, damping: 36 }}
      >
        {props.biome ? (
          <div className="relative -mx-6 -mt-6 mb-5 flex h-36 items-end overflow-hidden px-6 pb-4">
            <Scene biome={props.biome} seed={props.title} tile={16} />
            <div className="absolute inset-0 bg-linear-to-t from-[#0c0e12] to-transparent to-80%" />
            <h2 id={title} className="relative text-2xl text-white">
              {props.title}
            </h2>
          </div>
        ) : (
          <h2 id={title} className="mb-4 text-lg">
            {props.title}
          </h2>
        )}
        {props.children}
      </m.div>
    </dialog>
  );
}

/** Botão que fecha um diálogo de leitura. Recebe o foco no lugar da lista. */
export function DoneButton(props: ButtonHTMLAttributes<HTMLButtonElement>) {
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => box.current?.querySelector("button")?.focus(), []);
  return (
    <div ref={box}>
      <Button variant="primary" className="h-11 w-full text-[14px]" {...props} />
    </div>
  );
}

export function Section({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className="mb-8">
      <h2 className="mb-2.5 text-[15px]">{title}</h2>
      <div className="divide-y divide-line rounded-lg border border-line bg-card">{children}</div>
    </section>
  );
}

/** Linha de ajuste. Com `onReset`, o valor foi definido e pode voltar ao padrão. */
export function Row(props: {
  label: string;
  htmlFor?: string;
  hint?: string;
  onReset?: () => void;
  children: ReactNode;
}) {
  return (
    <div className="flex min-h-12 flex-wrap items-center justify-between gap-x-4 gap-y-1 px-4 py-1.5">
      <div className="min-w-0 text-[13px]">
        <label htmlFor={props.htmlFor}>{props.label}</label>
        {props.hint && <p className="text-xs text-muted">{props.hint}</p>}
      </div>
      <div className="flex items-center gap-2">
        {props.onReset && (
          <button
            type="button"
            onClick={props.onReset}
            aria-label={`${props.label}: voltar ao padrão`}
            className="rounded px-1.5 py-0.5 text-xs text-muted transition-colors hover:bg-hover hover:text-text"
          >
            Padrão
          </button>
        )}
        {props.children}
      </div>
    </div>
  );
}

export function SelectRow(props: {
  label: string;
  value: string;
  options: { value: string; label: string }[];
  onChange: (value: string) => void;
}) {
  const id = useId();
  return (
    <Row label={props.label} htmlFor={id}>
      <select
        id={id}
        value={props.value}
        onChange={(e) => props.onChange(e.target.value)}
        className="h-9 rounded-md border border-line bg-bg px-2 text-[13px]"
      >
        {props.options.map(({ value, label }) => (
          <option key={value} value={value}>
            {label}
          </option>
        ))}
      </select>
    </Row>
  );
}

/** Quanto da trilha de um controle deslizante fica preenchido. */
export function fill(value: number, min: number, max: number) {
  return { "--fill": `${((value - min) / (max - min)) * 100}%` } as CSSProperties;
}

export function Tabs<T extends string>(props: {
  label: string;
  value: T;
  tabs: readonly { value: T; label: string }[];
  onChange: (value: T) => void;
}) {
  return (
    <div
      role="tablist"
      aria-label={props.label}
      className="flex flex-wrap gap-1 rounded-lg bg-[#07090c]/65 p-1"
      onKeyDown={(event) => {
        const step = { ArrowRight: 1, ArrowLeft: -1 }[event.key];
        if (!step) return;
        event.preventDefault();
        const index = props.tabs.findIndex(({ value }) => value === props.value);
        const next = (index + step + props.tabs.length) % props.tabs.length;
        props.onChange(props.tabs[next]!.value);
        event.currentTarget.querySelectorAll<HTMLElement>("[role=tab]")[next]?.focus();
      }}
    >
      {props.tabs.map(({ value, label }) => (
        <button
          key={value}
          type="button"
          role="tab"
          tabIndex={props.value === value ? 0 : -1}
          aria-selected={props.value === value}
          onClick={() => props.onChange(value)}
          className="h-9 rounded-md px-4 text-[14px] font-semibold text-white/75 transition-colors hover:text-white aria-selected:bg-accent aria-selected:text-on-accent"
        >
          {label}
        </button>
      ))}
    </div>
  );
}

/** Tela cheia com a prévia de um lado e as escolhas do outro, sempre escura. */
export function Studio(props: {
  label: string;
  /** Cor do que está na prévia, quando não é a da página. */
  accent?: string;
  onClose: () => void;
  /** Topo da área de escolhas, ao lado do botão de fechar. */
  header: ReactNode;
  side: ReactNode;
  children: ReactNode;
}) {
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => ref.current?.showModal(), []);
  return (
    <dialog
      ref={ref}
      aria-label={props.label}
      style={props.accent ? ({ "--accent": props.accent } as CSSProperties) : undefined}
      onClose={props.onClose}
      className="on-dark dark-scope size-full max-h-none max-w-none bg-[#0b0e13] text-text backdrop:bg-transparent"
    >
      <div className="mx-auto flex size-full max-w-6xl flex-col gap-6 overflow-y-auto p-7 md:flex-row md:overflow-hidden">
        <div className="flex shrink-0 flex-col items-center gap-3 md:w-72">{props.side}</div>
        <div className="flex min-h-0 min-w-0 flex-1 flex-col">
          <div className="mb-4 flex items-start justify-between gap-4">
            {props.header}
            <Button variant="glass" onClick={() => ref.current?.close()}>
              Fechar
            </Button>
          </div>
          {props.children}
        </div>
      </div>
    </dialog>
  );
}

/** Cartão ilustrado que se escolhe com um clique. */
export function PickCard(props: {
  title: string;
  hint?: ReactNode;
  used?: boolean;
  selected: boolean;
  disabled?: boolean;
  onSelect: () => void;
  className?: string;
  children?: ReactNode;
}) {
  return (
    <button
      type="button"
      aria-label={props.title}
      aria-pressed={props.selected}
      disabled={props.disabled}
      onClick={props.onSelect}
      className={`relative flex w-full flex-col items-center rounded-xl border-2 border-line bg-card px-2 pt-3 pb-2.5 text-center transition-colors enabled:hover:border-muted disabled:opacity-45 aria-pressed:border-accent! ${props.className ?? ""}`}
    >
      {props.children}
      <span className="mt-2 w-full truncate text-[13px] font-semibold">{props.title}</span>
      {props.hint && <span className="w-full truncate text-xs text-muted">{props.hint}</span>}
      {props.used && (
        <span className="absolute top-2 right-2 rounded bg-accent px-1.5 py-0.5 text-[11px] font-bold text-on-accent">
          Em uso
        </span>
      )}
    </button>
  );
}

/** Escolha entre poucas opções, cada uma com o seu desenho. */
export function Segmented<T extends string | number | boolean>(props: {
  label: string;
  value: T | null;
  options: readonly { value: T; label: string; icon: ReactNode; disabled?: boolean }[];
  disabled?: boolean;
  onChange: (value: T) => void;
}) {
  const group = useId();
  return (
    <div
      role="radiogroup"
      aria-label={props.label}
      className="grid w-full auto-cols-fr grid-flow-col gap-1 rounded-lg bg-hover p-1"
    >
      {props.options.map(({ value, label, icon, disabled }) => (
        <label
          key={label}
          className="flex min-h-12 items-center justify-center gap-2 rounded-md px-1 text-[13px] whitespace-nowrap font-semibold text-muted transition-colors hover:text-text has-checked:bg-bg has-checked:text-text has-checked:shadow-sm has-disabled:opacity-45 has-focus-visible:outline-2 has-focus-visible:outline-(--focus)"
        >
          <input
            type="radio"
            name={group}
            className="sr-only"
            checked={props.value === value}
            disabled={props.disabled || disabled}
            onChange={() => props.onChange(value)}
          />
          {icon}
          {label}
        </label>
      ))}
    </div>
  );
}

/** Opção em cartão, com uma ilustração opcional no topo. */
export function Choice(props: {
  group: string;
  label: string;
  hint?: string;
  icon?: ReactNode;
  checked: boolean;
  onChange: () => void;
  children?: ReactNode;
}) {
  const id = useId();
  return (
    <label className="flex flex-col overflow-hidden rounded-xl border-2 border-line bg-card transition-colors hover:border-muted has-checked:border-accent has-focus-visible:outline-2 has-focus-visible:outline-offset-2 has-focus-visible:outline-(--focus)">
      {props.children}
      <span className="flex items-start gap-3 p-4">
        <input
          type="radio"
          name={props.group}
          aria-label={props.label}
          aria-describedby={props.hint && id}
          checked={props.checked}
          onChange={props.onChange}
          className="mt-0.5"
        />
        {props.icon}
        <span className="min-w-0">
          <span className="block text-[14px] font-bold">{props.label}</span>
          {props.hint && (
            <span id={id} className="mt-0.5 block text-[13px] leading-snug text-muted">
              {props.hint}
            </span>
          )}
        </span>
      </span>
    </label>
  );
}

/** Ajuste em cartão, com o valor em destaque. `null` é o padrão do jogo. */
export function SettingCard(props: {
  label: string;
  value: number | null;
  fallback: number;
  min: number;
  max: number;
  step: number;
  format: (value: number) => string;
  onChange: (value: number | null) => void;
  children?: ReactNode;
}) {
  const id = useId();
  const value = props.value ?? props.fallback;
  return (
    <div className="flex flex-col rounded-xl border border-line bg-card p-4">
      <div className="flex min-h-6 items-center justify-between gap-2 text-[13px] text-muted">
        <label htmlFor={id} className="font-semibold">
          {props.label}
        </label>
        {props.value !== null && (
          <button
            type="button"
            onClick={() => props.onChange(null)}
            aria-label={`${props.label}: voltar ao padrão`}
            className="rounded px-1.5 py-0.5 text-xs transition-colors hover:bg-hover hover:text-text"
          >
            Padrão
          </button>
        )}
      </div>
      <output
        htmlFor={id}
        className={`display mt-1 mb-3 text-[28px] leading-tight tabular-nums ${props.value === null ? "text-muted" : ""}`}
      >
        {props.format(value)}
      </output>
      {props.children}
      <input
        id={id}
        type="range"
        min={props.min}
        max={props.max}
        step={props.step}
        value={value}
        style={fill(value, props.min, props.max)}
        aria-valuetext={props.format(value)}
        onChange={(e) => props.onChange(e.target.valueAsNumber)}
        className="mt-auto w-full"
      />
    </div>
  );
}

const memoryPresets = [
  { mb: 2048, label: "Leve" },
  { mb: 4096, label: "Com mods" },
  { mb: 8192, label: "Modpack pesado" },
];

/** RAM do jogo, com um bloco por pedaço da memória do computador. */
export function MemoryCard(props: {
  totalMb: number;
  value: number | null;
  onChange: (value: number | null) => void;
}) {
  const max = Math.max(2048, Math.floor(props.totalMb / 512) * 512);
  const value = props.value ?? 2048;
  const size = Math.max(1024, Math.ceil(max / 32 / 1024) * 1024);
  return (
    <SettingCard
      label="RAM máxima"
      fallback={2048}
      min={1024}
      max={max}
      step={512}
      format={(mb) => `${(mb / 1024).toLocaleString("pt-BR")} GB`}
      value={props.value}
      onChange={props.onChange}
    >
      <span aria-hidden="true" className="mb-4 flex h-8 gap-1">
        {Array.from({ length: Math.ceil(max / size) }, (_, index) => (
          <span
            key={index}
            className={`flex-1 rounded-[3px] ${index * size < value ? "bg-accent" : "bg-hover"}`}
          />
        ))}
      </span>
      <div className="mb-4">
        <Segmented
          label="Perfil de memória"
          value={value}
          options={memoryPresets.map(({ mb, label }, index) => ({
            value: mb,
            label,
            icon: memoryGlyphs[index],
            disabled: mb > max,
          }))}
          onChange={props.onChange}
        />
      </div>
    </SettingCard>
  );
}
