import type { Theme } from "../api";

const themes: { value: Theme; label: string }[] = [
  { value: "system", label: "Sistema" },
  { value: "light", label: "Claro" },
  { value: "dark", label: "Escuro" },
];

export function Preferences(props: {
  theme: Theme;
  error: string | null;
  onTheme: (theme: Theme) => void;
}) {
  return (
    <div className="mx-auto max-w-xl">
      <h1 className="mb-6 text-lg font-semibold">Preferências</h1>
      <div role="radiogroup" aria-labelledby="theme-label" className="flex flex-wrap items-center justify-between gap-3">
        <span id="theme-label" className="text-sm">Tema</span>
        <div className="flex rounded-lg border border-line p-0.5">
          {themes.map(({ value, label }) => (
            <label
              key={value}
              className="rounded-md px-3 py-1 text-[13px] text-muted transition-colors hover:text-text has-checked:bg-hover has-checked:text-text has-focus-visible:outline-2 has-focus-visible:outline-accent"
            >
              <input
                type="radio"
                name="theme"
                value={value}
                checked={props.theme === value}
                onChange={() => props.onTheme(value)}
                className="sr-only"
              />
              {label}
            </label>
          ))}
        </div>
      </div>
      {props.error && (
        <p role="alert" className="mt-3 text-sm">
          O tema mudou só até fechar o launcher: {props.error}
        </p>
      )}
    </div>
  );
}
