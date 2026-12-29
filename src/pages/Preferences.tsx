import { useState } from "react";
import {
  addToMenu,
  type Snapshot,
  type Theme,
  checkUpdate,
  openRelease,
  restart,
  saveDiscord,
  saveNotices,
  saveSounds,
} from "../api";
import { Hero } from "../Hero";
import { Scene } from "../Scene";
import { sections } from "../scene";
import { Button, Choice } from "../ui";
import type { Run } from "../useLauncher";
import { playSound } from "../sounds";
import { Accounts } from "./Accounts";

const themes: { value: Theme; label: string; hint: string }[] = [
  { value: "system", label: "Sistema", hint: "Segue o tema do sistema" },
  { value: "light", label: "Claro", hint: "Fundo claro" },
  { value: "dark", label: "Escuro", hint: "Fundo escuro" },
];

const shortcuts: [keys: string[], label: string][] = [
  [["Ctrl", "1 a 7"], "Alternar entre seções"],
  [["Ctrl", "F"], "Buscar mods e modpacks"],
  [["Esc"], "Voltar à lista de instâncias"],
];

/** Linhas do atalho para a configuração do Hyprland, que tem dois formatos. */
function OverlayShortcut({ command }: { command: string }) {
  const [copied, setCopied] = useState<string | null>(null);
  const lines = {
    ".conf": `bind = SUPER, F1, exec, ${command}`,
    ".lua": `hl.bind("SUPER + F1", hl.dsp.exec_cmd("${command}"))`,
  };
  return (
    <section className="mb-9">
      <h2 className="mb-3 text-[17px]">Painel sobre o jogo</h2>
      <div className="rounded-xl border border-line bg-card p-4">
        <p className="mb-3 text-[13px] text-muted">
          Exibe os mods e os amigos sem sair do jogo. No Hyprland, adicione a linha do formato que
          você usa ao arquivo de atalhos.
        </p>
        <ul className="grid grid-cols-1 gap-2">
          {Object.entries(lines).map(([format, line]) => (
            <li key={format} className="flex items-center gap-3">
              <span className="w-10 shrink-0 text-[13px] font-bold">{format}</span>
              <code className="min-w-0 flex-1 truncate rounded-md bg-bg px-3 py-2 text-[13px] select-text">
                {line}
              </code>
              <Button
                aria-label={`Copiar atalho ${format}`}
                onClick={() =>
                  void navigator.clipboard.writeText(line).then(() => {
                    setCopied(format);
                    setTimeout(() => setCopied(null), 2000);
                  })
                }
              >
                {copied === format ? "Copiado" : "Copiar"}
              </Button>
            </li>
          ))}
        </ul>
      </div>
    </section>
  );
}

/** Miniatura da janela em um tema. */
function Preview({ theme }: { theme: Theme }) {
  const page = (color: string, card: string, className: string) => (
    <span className={`absolute inset-y-0 ${className}`} style={{ background: color }}>
      <span className="absolute inset-x-3 top-14 h-3 rounded-sm" style={{ background: card }} />
      <span className="absolute inset-x-3 top-19 h-3 rounded-sm" style={{ background: card }} />
    </span>
  );
  const light = (className: string) => page("#eceef1", "#ffffff", className);
  const dark = (className: string) => page("#0c0e12", "#262b34", className);
  return (
    <span aria-hidden="true" className="relative block h-28 overflow-hidden bg-[#07090c]">
      <span className="absolute inset-y-0 right-0 left-6 overflow-hidden">
        {theme === "light" && light("inset-x-0")}
        {theme === "dark" && dark("inset-x-0")}
        {theme === "system" && light("left-0 w-1/2")}
        {theme === "system" && dark("right-0 w-1/2")}
        <span className="absolute inset-x-0 top-0 h-11">
          <Scene biome={sections.preferences} seed="tema" tile={9} />
        </span>
      </span>
      <span className="absolute top-3 left-2 h-2 w-2 rounded-sm bg-accent" />
      <span className="absolute top-7 left-2 h-2 w-2 rounded-sm bg-white/30" />
      <span className="absolute top-11 left-2 h-2 w-2 rounded-sm bg-white/30" />
    </span>
  );
}

function Version({ data, run }: { data: Snapshot; run: Run }) {
  const { update } = data;
  const [checking, setChecking] = useState(false);
  const [checked, setChecked] = useState(false);
  const text = {
    none: !data.can_update
      ? "Atualização automática indisponível nesta compilação"
      : checked
        ? "Nenhuma atualização disponível"
        : "Atualizações automáticas ativadas",
    downloading: "version" in update ? `Baixando a versão ${update.version}` : "",
    ready: "version" in update ? `Versão ${update.version} instalada. Reinicie para concluir.` : "",
    available:
      "version" in update
        ? `Versão ${update.version} disponível. O launcher não tem permissão para atualizar a pasta de instalação.`
        : "",
  }[update.state];
  return (
    <section className="mb-9">
      <h2 className="mb-3 text-[17px]">Versão</h2>
      <div className="flex flex-wrap items-center justify-between gap-4 rounded-xl border border-line bg-card p-4">
        <div>
          <p className="display text-[22px]">{data.version}</p>
          <p role="status" className="text-[13px] text-muted">
            {text}
          </p>
        </div>
        {update.state === "ready" ? (
          <Button
            variant="primary"
            disabled={Object.keys(data.status).length > 0}
            onClick={() => void run(restart())}
          >
            Reiniciar agora
          </Button>
        ) : update.state === "available" ? (
          <Button variant="primary" onClick={() => void run(openRelease())}>
            Abrir página de download
          </Button>
        ) : (
          data.can_update && (
            <Button
              disabled={checking || update.state === "downloading"}
              onClick={async () => {
                setChecking(true);
                setChecked((await run(checkUpdate().then(() => true))) ?? false);
                setChecking(false);
              }}
            >
              {checking ? "Verificando…" : "Verificar atualizações"}
            </Button>
          )
        )}
      </div>
      {data.in_menu === false && (
        <div className="mt-3 flex flex-wrap items-center justify-between gap-4 rounded-xl border border-line bg-card p-4">
          <div>
            <p className="text-[14px] font-bold">Menu de aplicativos</p>
            <p className="text-[13px] text-muted">
              Guarde o AppImage em uma pasta definitiva antes de adicionar
            </p>
          </div>
          <Button onClick={() => void run(addToMenu())}>Adicionar</Button>
        </div>
      )}
    </section>
  );
}

function Switch(props: {
  label: string;
  hint: string;
  checked: boolean;
  onChange: (on: boolean) => void;
}) {
  return (
    <label className="flex items-center justify-between gap-4 p-4">
      <span>
        <span className="block text-[14px] font-bold">{props.label}</span>
        <span className="block text-[13px] text-muted">{props.hint}</span>
      </span>
      <input
        type="checkbox"
        role="switch"
        checked={props.checked}
        onChange={(e) => props.onChange(e.target.checked)}
        className="switch"
      />
    </label>
  );
}

export function Preferences(props: {
  data: Snapshot;
  run: Run;
  theme: Theme;
  onTheme: (theme: Theme) => void;
}) {
  return (
    <div className="pb-4">
      <Hero
        size="short"
        biome={sections.preferences}
        seed="ajustes"
        title="Preferências"
        detail="Contas, aparência e atualizações."
      />
      <div className="mx-auto max-w-5xl">
        <Accounts data={props.data} run={props.run} />
        <section className="mb-9">
          <h2 className="mb-3 text-[17px]">Tema</h2>
          <div role="radiogroup" aria-label="Tema" className="grid gap-4 sm:grid-cols-3">
            {themes.map(({ value, label, hint }) => (
              <Choice
                key={value}
                group="theme"
                label={label}
                hint={hint}
                checked={props.theme === value}
                onChange={() => props.onTheme(value)}
              >
                <Preview theme={value} />
              </Choice>
            ))}
          </div>
        </section>
        {props.data.overlay && <OverlayShortcut command={props.data.overlay} />}
        <Version data={props.data} run={props.run} />
        <div className="grid items-start gap-x-4 gap-y-9 md:grid-cols-2">
          <section>
            <h2 className="mb-3 text-[17px]">Geral</h2>
            <div className="divide-y divide-line rounded-xl border border-line bg-card">
              <Switch
                label="Notificações sonoras"
                hint="Conclusão de instalações e erros"
                checked={props.data.sounds}
                onChange={(on) => {
                  if (on) playSound("done");
                  void props.run(saveSounds(on));
                }}
              />
              {props.data.overlay && (
                <Switch
                  label="Avisos sobre o jogo"
                  hint="Amigos e downloads, no canto da tela"
                  checked={props.data.notices}
                  onChange={(on) => void props.run(saveNotices(on))}
                />
              )}
              {props.data.discord !== null && (
                <Switch
                  label="Atividade no Discord"
                  hint="Exibe no perfil a instância em execução"
                  checked={props.data.discord}
                  onChange={(on) => void props.run(saveDiscord(on))}
                />
              )}
            </div>
          </section>
          <section>
            <h2 className="mb-3 text-[17px]">Atalhos</h2>
            <ul className="grid gap-3 rounded-xl border border-line bg-card p-4">
              {shortcuts.map(([keys, label]) => (
                <li key={label} className="flex items-center justify-between gap-4 text-[13px]">
                  {label}
                  <span className="flex gap-1">
                    {keys.map((key) => (
                      <kbd
                        key={key}
                        className="rounded-md border border-b-3 border-line bg-bg px-2 py-0.5 font-sans text-xs font-semibold"
                      >
                        {key}
                      </kbd>
                    ))}
                  </span>
                </li>
              ))}
            </ul>
          </section>
        </div>
      </div>
    </div>
  );
}
