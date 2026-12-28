import { listen } from "@tauri-apps/api/event";
import { useEffect, useState } from "react";
import {
  type Bedrock,
  type Imported,
  type Progress,
  type Snapshot,
  importBedrock,
  installBedrock,
  pickBedrock,
  playBedrock,
  saveBedrock,
  stop,
} from "../api";
import { Hero } from "../Hero";
import { sections } from "../scene";
import { Button, Choice, Row, SelectRow, inputClass } from "../ui";
import type { Run } from "../useLauncher";

const ID = "@bedrock";
const big = "h-12 px-10 text-[17px] display";

const kinds: Record<Imported["kind"], string> = {
  resource: "pacote de recursos",
  behavior: "pacote de comportamento",
  skin: "pacote de skins",
  world: "mundo",
};

const files = [
  { extension: ".mcpack", text: "Texturas, comportamento ou skins" },
  { extension: ".mcaddon", text: "Vários pacotes juntos" },
  { extension: ".mcworld", text: "Mundos" },
];

const engines: { value: Bedrock["engine"]; label: string; hint: string }[] = [
  { value: "managed", label: "Pelo launcher", hint: "Baixa e abre tudo sozinho" },
  { value: "umu", label: "umu com Proton", hint: "Para um jogo que já está no computador" },
  { value: "command", label: "Outro launcher", hint: "Roda um comando seu" },
];

const size = new Intl.NumberFormat("pt-BR", { maximumFractionDigits: 1 });

export function BedrockPage({
  data,
  progress,
  run,
}: {
  data: Snapshot;
  progress: Progress | undefined;
  run: Run;
}) {
  const [imported, setImported] = useState<Imported[]>([]);
  const status = data.status[ID];
  const error = data.errors[ID];
  const { bedrock } = data;
  const managed = bedrock.engine === "managed";
  const [line, setLine] = useState("");
  useEffect(() => {
    const log = listen<{ id: string; lines: string[] }>("log", ({ payload }) => {
      const last = payload.lines.at(-1);
      // O motor começa cada linha com o nível dela.
      if (payload.id === ID && last) setLine(last.replace(/^(info|ok|warn|error)\s+/, ""));
    });
    return () => void log.then((stop) => stop());
  }, []);
  const change = (part: Partial<Bedrock>) => run(saveBedrock({ ...bedrock, ...part }));

  return (
    <div className="pb-6">
      <Hero
        size="tall"
        biome={sections.bedrock}
        seed="bedrock"
        title="Bedrock"
        detail={
          status === "running"
            ? "Jogo aberto"
            : status === "installing"
              ? `${progress?.stage === "engine" ? "Baixando o motor" : "Instalando o Bedrock"}${progress ? `, ${size.format(progress.bytes / 1e9)} GB` : ""}`
              : (data.bedrock_missing ??
                (bedrock.engine === "umu"
                  ? "A versão do Windows, aberta com o Proton."
                  : managed
                    ? "A versão do Windows, aberta com o BedrockOnLinux."
                    : "Aberto pelo comando escolhido abaixo."))
        }
      >
        {status ? (
          <Button variant="glass" className={big} onClick={() => void run(stop(ID))}>
            {status === "running" ? "Fechar" : "Cancelar"}
          </Button>
        ) : managed && data.bedrock_missing ? (
          <Button
            variant="primary"
            className={big}
            onClick={() => {
              setLine("");
              void run(installBedrock());
            }}
          >
            Instalar
          </Button>
        ) : (
          <Button
            variant="primary"
            className={big}
            disabled={data.bedrock_missing !== null}
            onClick={() => void run(playBedrock())}
          >
            Jogar
          </Button>
        )}
      </Hero>
      <div className="mx-auto max-w-5xl">
        {status === "installing" && (
          <p
            role="status"
            className="mb-6 truncate rounded-lg border border-line bg-card px-4 py-3 text-[13px]"
          >
            {line || "Entre com a conta que comprou o jogo quando a página da Microsoft abrir."}
          </p>
        )}
        {error && (
          <p role="alert" className="mb-6 text-[13px] text-danger">
            {error}
          </p>
        )}

        <section className="mb-9">
          <h2 className="mb-3 text-[17px]">Pacotes e mundos</h2>
          <div className="flex flex-wrap items-center gap-x-8 gap-y-5 rounded-xl border border-line bg-card p-5">
            <ul className="grid min-w-64 flex-1 gap-x-6 gap-y-3 sm:grid-cols-2">
              {files.map(({ extension, text }) => (
                <li key={extension} className="flex items-center gap-3 text-[13px]">
                  <code className="w-24 shrink-0 rounded-md bg-hover px-2 py-1.5 text-center font-mono text-xs font-semibold">
                    {extension}
                  </code>
                  {text}
                </li>
              ))}
            </ul>
            <Button
              className="h-11 px-6"
              disabled={!!status || (managed ? data.bedrock_missing !== null : !bedrock.prefix)}
              onClick={async () => setImported((await run(importBedrock())) ?? [])}
            >
              Importar arquivos…
            </Button>
          </div>
          {imported.map(({ name, kind }, index) => (
            <p key={index} role="status" className="mt-2 px-1 text-[13px]">
              <b>{name}</b> <span className="text-muted">({kinds[kind]}) importado</span>
            </p>
          ))}
        </section>

        <h2 className="mb-3 text-[17px]">Como abrir</h2>
        <div role="radiogroup" aria-label="Como abrir" className="mb-4 grid gap-4 sm:grid-cols-3">
          {engines.map(({ value, label, hint }) => (
            <Choice
              key={value}
              group="engine"
              label={label}
              hint={hint}
              checked={bedrock.engine === value}
              onChange={() => void change({ engine: value })}
            />
          ))}
        </div>
        <div className="divide-y divide-line rounded-xl border border-line bg-card">
          {bedrock.engine === "umu" ? (
            <>
              <PathRow
                label="Executável"
                hint="Minecraft.Windows.exe"
                value={bedrock.exe}
                onPick={() => run(pickBedrock(false))}
                onChange={(exe) => void change({ exe })}
              />
              <SelectRow
                label="Proton"
                value={bedrock.proton}
                options={[
                  { value: "", label: "Escolha do umu" },
                  ...data.protons.map((path) => ({
                    value: path,
                    label: path.slice(path.lastIndexOf("/") + 1),
                  })),
                ]}
                onChange={(proton) => void change({ proton })}
              />
            </>
          ) : managed ? (
            <Row label="Versão do jogo" hint="Baixa a mais nova da Microsoft">
              <Button
                disabled={!!status || data.bedrock_missing !== null}
                onClick={() => void run(installBedrock())}
              >
                Atualizar
              </Button>
            </Row>
          ) : (
            <Row label="Comando" htmlFor="bedrock-command">
              <input
                id="bedrock-command"
                key={bedrock.command}
                defaultValue={bedrock.command}
                onBlur={(e) => void change({ command: e.target.value })}
                className={`${inputClass} w-64`}
                spellCheck={false}
              />
            </Row>
          )}
          {!managed && (
            <PathRow
              label="Prefixo"
              hint="Pasta do Wine, onde ficam mundos e pacotes"
              value={bedrock.prefix}
              onPick={() => run(pickBedrock(true))}
              onChange={(prefix) => void change({ prefix })}
            />
          )}
        </div>
      </div>
    </div>
  );
}

function PathRow(props: {
  label: string;
  hint: string;
  value: string;
  onPick: () => Promise<string | null | undefined>;
  onChange: (path: string) => void;
}) {
  return (
    <Row label={props.label} hint={props.value || props.hint}>
      <Button
        aria-label={`Escolher ${props.label.toLowerCase()}`}
        onClick={async () => {
          const path = await props.onPick();
          if (path) props.onChange(path);
        }}
      >
        Escolher…
      </Button>
    </Row>
  );
}
