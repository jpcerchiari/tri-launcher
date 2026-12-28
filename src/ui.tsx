import * as m from "motion/react-m";
import {
  type ButtonHTMLAttributes,
  type InputHTMLAttributes,
  type ReactNode,
  useEffect,
  useId,
  useRef,
} from "react";

const variants = {
  primary: "bg-accent text-on-accent hover:brightness-110",
  plain: "border border-line hover:bg-hover",
  danger: "border border-line text-danger hover:bg-hover",
};

export function Button({
  variant = "plain",
  className = "",
  ...props
}: ButtonHTMLAttributes<HTMLButtonElement> & { variant?: keyof typeof variants }) {
  return (
    <button
      type="button"
      className={`inline-flex h-8 shrink-0 items-center justify-center gap-2 rounded-md px-3 text-[13px] font-medium transition disabled:opacity-45 ${variants[variant]} ${className}`}
      {...props}
    />
  );
}

export const inputClass =
  "h-8 w-full rounded-md border border-line bg-bg px-2.5 text-[13px] select-text placeholder:text-muted";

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

export function Dialog(props: { title: string; onClose: () => void; children: ReactNode }) {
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
        className="rounded-xl border border-line bg-panel p-5"
        initial={{ opacity: 0, scale: 0.97 }}
        animate={{ opacity: 1, scale: 1 }}
        transition={{ type: "spring", stiffness: 520, damping: 36 }}
      >
        <h2 id={title} className="mb-4 font-semibold">
          {props.title}
        </h2>
        {props.children}
      </m.div>
    </dialog>
  );
}

export function Section({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className="mb-8">
      <h2 className="mb-2 text-[13px] font-semibold">{title}</h2>
      <div className="divide-y divide-line rounded-lg border border-line">{children}</div>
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
    <div className="flex min-h-11 flex-wrap items-center justify-between gap-x-4 gap-y-1 px-3 py-1.5">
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

export function SliderRow(props: {
  label: string;
  hint?: string;
  value: number | null;
  fallback: number;
  min: number;
  max: number;
  step: number;
  format: (value: number) => string;
  onChange: (value: number | null) => void;
}) {
  const id = useId();
  const value = props.value ?? props.fallback;
  return (
    <Row
      label={props.label}
      hint={props.hint}
      htmlFor={id}
      onReset={props.value === null ? undefined : () => props.onChange(null)}
    >
      <input
        id={id}
        type="range"
        min={props.min}
        max={props.max}
        step={props.step}
        value={value}
        aria-valuetext={props.format(value)}
        onChange={(e) => props.onChange(e.target.valueAsNumber)}
        className={`w-40 accent-accent ${props.value === null ? "opacity-50" : ""}`}
      />
      <output
        htmlFor={id}
        className={`w-20 text-right text-[13px] tabular-nums ${props.value === null ? "text-muted" : ""}`}
      >
        {props.format(value)}
      </output>
    </Row>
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
        className="h-8 rounded-md border border-line bg-bg px-2 text-[13px]"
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
