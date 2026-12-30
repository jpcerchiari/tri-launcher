import { useState } from "react";
import {
  type Instance,
  type SharedPack as Pack,
  type Snapshot,
  approvePack,
  leavePack,
} from "./api";
import { shareGlyphs } from "./glyphs";
import { Button, Dialog } from "./ui";
import type { Run } from "./useLauncher";

export const packOf = (data: Snapshot, id: string) =>
  data.friends.packs.find(({ instance }) => instance === id);

export function CopyInvite({ invite, className }: { invite: string; className?: string }) {
  const [copied, setCopied] = useState(false);
  return (
    <Button
      variant="primary"
      className={className}
      onClick={() =>
        void navigator.clipboard.writeText(invite).then(() => {
          setCopied(true);
          setTimeout(() => setCopied(false), 2000);
        })
      }
    >
      {copied ? "Convite copiado" : "Copiar convite"}
    </Button>
  );
}

export function onlineLabel({ online }: Pack) {
  if (online === 0) return "Nenhum participante online";
  return online === 1 ? "1 participante online" : `${online} participantes online`;
}

/** Mods de fora do Modrinth, que só entram com a aprovação da pessoa. */
export function DirectFiles({ files }: { files: { name: string; sha1: string }[] }) {
  return (
    <div className="text-[13px]">
      <p className="text-muted">
        {files.length === 1 ? "Este mod não está" : "Estes mods não estão"} no Modrinth e{" "}
        {files.length === 1 ? "vem" : "vêm"} direto dos participantes. Um mod tem acesso aos
        arquivos do computador. Continue apenas se confiar em quem criou o modpack.
      </p>
      <ul className="mt-3 max-h-40 overflow-y-auto font-semibold break-all">
        {files.map(({ name, sha1 }) => (
          <li key={sha1}>{name}</li>
        ))}
      </ul>
    </div>
  );
}

/** Situação do modpack compartilhado, no topo do conteúdo da instância. */
export function SharedPack(props: { instance: Instance; data: Snapshot; busy: boolean; run: Run }) {
  const { instance, data, run } = props;
  const [asking, setAsking] = useState<"approve" | "leave" | null>(null);
  const pack = packOf(data, instance.id);
  if (!pack) return null;
  const { owner, waiting, missing, left_out: out, updated } = pack;
  const close = () => setAsking(null);

  const notes = [
    missing > 0 &&
      `${missing === 1 ? "1 mod aguarda" : `${missing} mods aguardam`} um participante online para o envio.`,
    owner &&
      out.length > 0 &&
      `Não ${out.length === 1 ? "pode ser compartilhado" : "podem ser compartilhados"}: ${out.join(", ")}.`,
  ].filter(Boolean);
  return (
    <section
      aria-label="Modpack compartilhado"
      className="mb-6 overflow-hidden rounded-xl border border-accent/40 bg-accent/10"
    >
      <div className="flex flex-wrap items-center gap-4 p-4">
        <span className="grid size-12 shrink-0 place-items-center rounded-lg bg-accent/20 text-accent">
          {shareGlyphs.group}
        </span>
        <div className="min-w-60 flex-1">
          <h2 className="text-[17px]">Modpack compartilhado</h2>
          <p className="mt-0.5 text-[13px] text-muted">
            {owner
              ? "Suas alterações são enviadas a todos os participantes"
              : "As alterações de quem criou o modpack são instaladas automaticamente"}
          </p>
          <p className="mt-1 text-xs font-semibold">
            {onlineLabel(pack)}
            {updated !== null && (
              <span className="font-normal text-muted">
                {`, última alteração em ${new Date(updated * 1000).toLocaleString("pt-BR", { dateStyle: "short", timeStyle: "short" })}`}
              </span>
            )}
          </p>
        </div>
        <div className="flex gap-2">
          <Button disabled={props.busy} onClick={() => setAsking("leave")}>
            {owner ? "Encerrar" : "Sair"}
          </Button>
          <CopyInvite invite={pack.invite} />
        </div>
      </div>
      {waiting.length > 0 && (
        <div className="flex flex-wrap items-center gap-3 border-t border-accent/30 px-4 py-3">
          <p className="min-w-60 flex-1 text-[13px] font-semibold">
            {waiting.length === 1
              ? "1 mod de fora do Modrinth aguarda sua aprovação"
              : `${waiting.length} mods de fora do Modrinth aguardam sua aprovação`}
          </p>
          <Button onClick={() => setAsking("approve")}>Revisar</Button>
        </div>
      )}
      {notes.map((note, index) => (
        <p key={index} className="border-t border-accent/30 px-4 py-3 text-[13px] break-words">
          {note}
        </p>
      ))}
      {asking === "approve" && (
        <Dialog title="Mods de fora do Modrinth" onClose={close}>
          <DirectFiles files={waiting} />
          <div className="mt-5 flex justify-end gap-2">
            <Button onClick={close}>Agora não</Button>
            <Button
              variant="primary"
              onClick={() => {
                const seen = waiting.map(({ sha1 }) => sha1);
                void run(approvePack(instance.id, seen));
                close();
              }}
            >
              Aceitar mods
            </Button>
          </div>
        </Dialog>
      )}
      {asking === "leave" && (
        <Dialog
          title={owner ? "Encerrar o modpack compartilhado?" : "Sair do modpack compartilhado?"}
          onClose={close}
        >
          <p className="mb-5 text-sm text-muted">
            {owner
              ? "Os participantes ficam com a versão atual e deixam de receber alterações. O convite para de funcionar."
              : "A instância continua com a versão atual, deixa de receber alterações e pode ser modificada por completo."}
          </p>
          <div className="flex justify-end gap-2">
            <Button onClick={close}>Cancelar</Button>
            <Button
              variant="danger"
              onClick={() => {
                void run(leavePack(instance.id));
                close();
              }}
            >
              {owner ? "Encerrar" : "Sair"}
            </Button>
          </div>
        </Dialog>
      )}
    </section>
  );
}
