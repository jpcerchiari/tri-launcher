import { type Snapshot, type Theme, saveSounds } from "../api";
import { Row, Section } from "../ui";
import type { Run } from "../useLauncher";
import { playSound } from "../sounds";
import { Accounts } from "./Accounts";

const themes: { value: Theme; label: string }[] = [
  { value: "system", label: "Sistema" },
  { value: "light", label: "Claro" },
  { value: "dark", label: "Escuro" },
];

const shortcuts = [
  ["Ctrl+1 a Ctrl+5", "Trocar de seção"],
  ["Ctrl+F", "Buscar mods e modpacks"],
  ["Esc", "Voltar à lista de instâncias"],
] as const;

export function Preferences(props: {
  data: Snapshot;
  run: Run;
  theme: Theme;
  onTheme: (theme: Theme) => void;
}) {
  return (
    <div className="mx-auto max-w-2xl">
      <h1 className="mb-6 text-4xl">Preferências</h1>
      <Accounts data={props.data} run={props.run} />
      <Section title="Aparência">
        <Row label="Tema">
          <div
            role="radiogroup"
            aria-label="Tema"
            className="flex gap-1 rounded-md border border-line bg-bg p-0.5"
          >
            {themes.map(({ value, label }) => (
              <label
                key={value}
                className="rounded-md px-3 py-1 text-[13px] font-semibold text-muted transition-colors hover:text-text has-checked:bg-accent has-checked:text-on-accent has-focus-visible:outline-2 has-focus-visible:outline-(--focus)"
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
        </Row>
        <Row label="Sons" htmlFor="sounds" hint="Ao terminar uma instalação ou quando algo falha">
          <input
            id="sounds"
            type="checkbox"
            checked={props.data.sounds}
            onChange={(e) => {
              if (e.target.checked) playSound("done");
              void props.run(saveSounds(e.target.checked));
            }}
            className="size-4 accent-accent"
          />
        </Row>
      </Section>
      <Section title="Atalhos">
        {shortcuts.map(([keys, label]) => (
          <Row key={keys} label={label}>
            <kbd className="text-xs text-muted">{keys}</kbd>
          </Row>
        ))}
      </Section>
    </div>
  );
}
