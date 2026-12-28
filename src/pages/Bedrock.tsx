import { useState } from "react";
import {
  type Bedrock,
  type Imported,
  type Snapshot,
  importBedrock,
  pickBedrock,
  playBedrock,
  saveBedrock,
  stop,
} from "../api";
import { Button, Row, Section, SelectRow, inputClass } from "../ui";
import type { Run } from "../useLauncher";

const ID = "@bedrock";

const kinds: Record<Imported["kind"], string> = {
  resource: "pacote de recursos",
  behavior: "pacote de comportamento",
  skin: "pacote de skins",
  world: "mundo",
};

export function BedrockPage({ data, run }: { data: Snapshot; run: Run }) {
  const [imported, setImported] = useState<Imported[]>([]);
  const status = data.status[ID];
  const error = data.errors[ID];
  const { bedrock } = data;
  const change = (part: Partial<Bedrock>) => run(saveBedrock({ ...bedrock, ...part }));

  return (
    <div className="mx-auto max-w-xl pb-6">
      <div className="mb-1 flex items-center justify-between gap-4">
        <h1 className="text-lg font-semibold">Bedrock</h1>
        {status ? (
          <Button onClick={() => void run(stop(ID))}>Fechar</Button>
        ) : (
          <Button
            variant="primary"
            disabled={data.bedrock_missing !== null}
            onClick={() => void run(playBedrock())}
          >
            Jogar
          </Button>
        )}
      </div>
      <p className="mb-6 text-[13px] text-muted">
        {data.bedrock_missing ?? (bedrock.engine === "umu"
          ? "A versão do Windows, aberta com o Proton."
          : "Aberto pelo comando escolhido abaixo.")}
      </p>
      {error && (
        <p role="alert" className="mb-6 text-[13px] text-danger">
          {error}
        </p>
      )}

      <Section title="Pacotes e mundos">
        <Row label="Importar arquivos" hint=".mcpack, .mcaddon ou .mcworld">
          <Button
            disabled={!!status || !bedrock.prefix}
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
        <PathRow
          label="Prefixo"
          hint="Pasta do Wine, onde ficam mundos e pacotes"
          value={bedrock.prefix}
          onPick={() => run(pickBedrock(true))}
          onChange={(prefix) => void change({ prefix })}
        />
      </Section>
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
