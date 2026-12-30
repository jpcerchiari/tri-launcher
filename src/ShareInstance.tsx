import { useEffect, useState } from "react";
import {
  type Instance,
  type SharedCode,
  type Snapshot,
  shareCode,
  shareInstance,
  sharePack,
} from "./api";
import { CopyInvite, onlineLabel, packOf } from "./SharedPack";
import { shareGlyphs } from "./glyphs";
import { biomeFor } from "./scene";
import { Button, Dialog, Segmented } from "./ui";

/** Um código de uma linha, para o que está no Modrinth. */
function CodePanel({ instance }: { instance: Instance }) {
  const [shared, setShared] = useState<SharedCode | null>(null);
  const [failure, setFailure] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);
  useEffect(() => {
    shareCode(instance.id).then(setShared, (e) => setFailure(String(e)));
  }, [instance.id]);

  const copy = () => {
    void navigator.clipboard.writeText(shared!.code).then(() => {
      setCopied(true);
      setTimeout(() => setCopied(false), 2000);
    });
  };
  const count = shared && (shared.items === 1 ? "1 item" : `${shared.items} itens`);
  const out = shared?.left_out ?? [];
  return (
    <>
      <div className="mb-4 grid gap-3 rounded-xl border border-line bg-bg p-4">
        <code
          className={`truncate text-[13px] select-text ${shared ? "text-accent" : "text-muted"}`}
        >
          {shared?.code ?? (failure ? "Código indisponível" : "Gerando código…")}
        </code>
        <p className="text-xs text-muted">
          {!shared
            ? "Requer conexão com a internet"
            : shared.pack
              ? `${shared.pack}${shared.items ? ` e mais ${count}` : ""}, ${shared.code.length} caracteres`
              : `${count}, ${shared.code.length} caracteres`}
        </p>
      </div>
      {failure && (
        <p role="alert" className="mb-4 text-[13px] text-danger">
          {failure}
        </p>
      )}
      <p className="mb-4 text-[13px] text-muted">
        Instala a mesma versão do jogo e de cada mod, resource pack e shader do Modrinth. Para
        incluir configurações, use o arquivo.
      </p>
      {out.length > 0 && (
        <details className="mb-4 text-[13px]">
          <summary className="cursor-pointer font-semibold">
            {out.length === 1
              ? "1 arquivo fora do Modrinth não está no código"
              : `${out.length} arquivos fora do Modrinth não estão no código`}
          </summary>
          <ul className="mt-2 max-h-28 overflow-y-auto text-xs break-all text-muted">
            {out.map((file, index) => (
              <li key={index}>{file}</li>
            ))}
          </ul>
        </details>
      )}
      <Button
        variant="primary"
        className="h-11 w-full text-[14px]"
        disabled={!shared}
        onClick={copy}
      >
        {copied ? "Código copiado" : "Copiar código"}
      </Button>
    </>
  );
}

/** Um `.mrpack`, que leva também as configurações e o que não está no Modrinth. */
function FilePanel({ instance }: { instance: Instance }) {
  const [configs, setConfigs] = useState(true);
  const [busy, setBusy] = useState(false);
  const [failure, setFailure] = useState<string | null>(null);
  const [done, setDone] = useState<Awaited<ReturnType<typeof shareInstance>>>(null);

  const share = async () => {
    setBusy(true);
    setFailure(null);
    try {
      setDone(await shareInstance(instance.id, configs));
    } catch (e) {
      setFailure(String(e));
    }
    setBusy(false);
  };

  return (
    <>
      <p className="mb-4 text-[13px] text-muted">
        Inclui a versão do jogo, mods, resource packs e shaders, em um .mrpack compatível com outros
        launchers. Mundos, servidores e capturas de tela não são incluídos.
      </p>
      <label className="mb-5 flex items-start gap-2 text-[13px]">
        <input
          type="checkbox"
          className="mt-0.5 accent-accent"
          checked={configs}
          onChange={(e) => setConfigs(e.target.checked)}
        />
        <span>
          Incluir configurações do jogo e dos mods
          <span className="block text-xs text-muted">
            Podem conter dados sensíveis, como senhas salvas por mods.
          </span>
        </span>
      </label>
      {done && (
        <p role="status" className="mb-4 text-[13px]">
          Arquivo exportado.
          {done.copied > 0 &&
            ` ${done.copied === 1 ? "Um item não está" : `${done.copied} itens não estão`} no Modrinth e ${done.copied === 1 ? "foi incluído" : "foram incluídos"} no arquivo.`}
        </p>
      )}
      {failure && (
        <p role="alert" className="mb-4 text-[13px] text-danger">
          {failure}
        </p>
      )}
      <Button
        variant="primary"
        className="h-11 w-full text-[14px]"
        disabled={busy}
        onClick={() => void share()}
      >
        {busy ? "Exportando…" : "Exportar arquivo"}
      </Button>
    </>
  );
}

/** Um modpack que acompanha as alterações desta instância. */
function GroupPanel({ instance, data }: { instance: Instance; data: Snapshot }) {
  const [busy, setBusy] = useState(false);
  const [failure, setFailure] = useState<string | null>(null);
  const pack = packOf(data, instance.id);

  const start = async () => {
    setBusy(true);
    setFailure(null);
    try {
      await sharePack(instance.id);
    } catch (e) {
      setFailure(String(e));
    }
    setBusy(false);
  };

  if (pack) {
    return (
      <>
        <div className="mb-4 grid gap-3 rounded-xl border border-line bg-bg p-4">
          <code className="truncate text-[13px] text-accent select-text">{pack.invite}</code>
          <p className="text-xs text-muted">{onlineLabel(pack)}</p>
        </div>
        <p className="mb-4 text-[13px] text-muted">
          Quem recebe o convite o usa em Nova instância, Usar código. É preciso que você ou outro
          participante esteja com o launcher aberto.
        </p>
        <CopyInvite invite={pack.invite} className="h-11 w-full text-[14px]" />
      </>
    );
  }
  return (
    <>
      <p className="mb-3 text-[13px]">
        Cada alteração feita nesta instância é instalada automaticamente para os participantes. Só
        você altera o modpack.
      </p>
      <p className="mb-4 text-[13px] text-muted">
        As alterações chegam enquanto você ou outro participante atualizado está com o launcher
        aberto. A conexão é cifrada e não revela seu endereço IP aos participantes.
      </p>
      {failure && (
        <p role="alert" className="mb-4 text-[13px] text-danger">
          {failure}
        </p>
      )}
      <Button
        variant="primary"
        className="h-11 w-full text-[14px]"
        disabled={busy}
        onClick={() => void start()}
      >
        {busy ? "Preparando…" : "Começar a compartilhar"}
      </Button>
    </>
  );
}

export function ShareInstance(props: { instance: Instance; data: Snapshot; onClose: () => void }) {
  const { instance } = props;
  const [way, setWay] = useState<"code" | "file" | "group">("code");
  return (
    <Dialog
      title={`Compartilhar ${instance.name}`}
      biome={biomeFor(instance)}
      onClose={props.onClose}
    >
      <div className="mb-4">
        <Segmented
          label="Forma de compartilhar"
          value={way}
          options={[
            { value: "code", label: "Código", icon: shareGlyphs.code },
            { value: "file", label: "Arquivo", icon: shareGlyphs.file },
            { value: "group", label: "Grupo", icon: shareGlyphs.group },
          ]}
          onChange={setWay}
        />
      </div>
      {way === "code" && <CodePanel instance={instance} />}
      {way === "file" && <FilePanel instance={instance} />}
      {way === "group" && <GroupPanel instance={instance} data={props.data} />}
      <Button className="mt-2 h-11 w-full" onClick={props.onClose}>
        Fechar
      </Button>
    </Dialog>
  );
}
