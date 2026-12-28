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
import { Button, Row, Section, SelectRow, inputClass } from "../ui";
import type { Run } from "../useLauncher";

const ID = "@bedrock";
const big = "h-12 px-10 text-[17px] display";

const kinds: Record<Imported["kind"], string> = {
  resource: "pacote de recursos",
  behavior: "pacote de comportamento",
  skin: "pacote de skins",
  world: "mundo",
};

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
        biome="cerejeira"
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
      <div className="mx-auto max-w-3xl">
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

        <Section title="Pacotes e mundos">
          <Row label="Importar arquivos" hint=".mcpack, .mcaddon ou .mcworld">
            <Button
              disabled={!!status || (managed ? data.bedrock_missing !== null : !bedrock.prefix)}
              onClick={async () => setImported((await run(importBedrock())) ?? [])}
            >
              Escolher…
            </Button>
          </Row>
          {imported.map(({ name, kind }, index) => (
            <p key={index} role="status" className="px-3 py-2 text-[13px]">
              {name} <span className="text-muted">({kinds[kind]}) importado</span>
            </p>
          ))}
        </Section>

        <Section title="Como abrir">
          <SelectRow
            label="Motor"
            value={bedrock.engine}
            options={[
              { value: "managed", label: "Instalado pelo launcher" },
              { value: "umu", label: "umu com Proton" },
              { value: "command", label: "Outro launcher" },
            ]}
            onChange={(engine) => void change({ engine: engine as Bedrock["engine"] })}
          />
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
        </Section>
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
