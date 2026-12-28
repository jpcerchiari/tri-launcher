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

/** Opção em cartão, com uma ilustração opcional no topo. */
export function Choice(props: {
  group: string;
  label: string;
  hint?: string;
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
    </SettingCard>
  );
}
