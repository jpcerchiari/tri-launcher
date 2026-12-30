import { type ReactNode, useState } from "react";
import {
  type Friend,
  type Progress,
  type Snapshot,
  acceptFriend,
  addFriend,
  removeFriend,
  setFriends,
  setHideIp,
} from "../api";
import { HeroText } from "../Hero";
import { JoinFriend, describeWorld, nameOf } from "../JoinFriend";
import { Portrait } from "../Player";
import { useSkin } from "../skins";
import { Button, Choice, Dialog } from "../ui";
import type { Run } from "../useLauncher";

export function statusOf({ bond, online, world }: Friend) {
  if (bond === "sent") return "Pedido enviado";
  if (world) return "Mundo aberto";
  return online ? "Online" : "Offline";
}

/** Os que têm mundo aberto primeiro, depois os online. */
export function byPresence(friends: Friend[]) {
  const rank = ({ bond, online, world }: Friend) =>
    world ? 0 : online ? 1 : bond === "friend" ? 2 : 3;
  return friends.toSorted((a, b) => rank(a) - rank(b) || nameOf(a).localeCompare(nameOf(b)));
}

/** Um personagem de pé na paisagem. */
function Figure(props: {
  name: string;
  uuid: string | null;
  status: string;
  tone: "world" | "online" | "away";
  selected?: boolean;
  onSelect?: () => void;
}) {
  const skin = useSkin(props.uuid);
  const dot = { world: "bg-accent", online: "bg-[#4ade80]", away: "bg-white/35" }[props.tone];
  const content: ReactNode = (
    <>
      <span
        className={`block transition-transform duration-150 group-enabled:group-hover:-translate-y-1 [&>canvas]:h-52 [&>canvas]:w-37 ${props.tone === "away" ? "opacity-45 grayscale" : ""}`}
      >
        <Portrait look={skin} />
      </span>
      <span className="mt-2 block w-full truncate rounded-t-lg border-b-3 border-transparent bg-[#07090c]/60 px-3 pt-2 text-[14px] font-bold group-aria-pressed:border-accent">
        {props.name}
        <span className="flex items-center justify-center gap-1.5 pb-2 text-xs font-medium text-white/75">
          <span aria-hidden="true" className={`size-2 rounded-full ${dot}`} />
          {props.status}
        </span>
      </span>
    </>
  );
  const shape = "group flex w-40 flex-col items-center text-center text-white";
  return props.onSelect ? (
    <button
      type="button"
      aria-label={`${props.name}, ${props.status}`}
      aria-pressed={props.selected}
      onClick={props.onSelect}
      className={shape}
    >
      {content}
    </button>
  ) : (
    <div className={shape}>{content}</div>
  );
}

export function Code({ code }: { code: string }) {
  const [copied, setCopied] = useState(false);
  const copy = () => {
    void navigator.clipboard.writeText(code).then(() => {
      setCopied(true);
      setTimeout(() => setCopied(false), 2000);
    });
  };
  return (
    <Button variant="glass" className="h-11" title={code} onClick={copy}>
      {copied ? "Código copiado" : "Copiar meu código"}
    </Button>
  );
}

function AddFriend({ run }: { run: Run }) {
  const [code, setCode] = useState("");
  const [busy, setBusy] = useState(false);
  return (
    <form
      className="flex min-w-60 flex-1 gap-2"
      onSubmit={(event) => {
        event.preventDefault();
        setBusy(true);
        void run(addFriend(code).then(() => setCode(""))).then(() => setBusy(false));
      }}
    >
      <input
        aria-label="Código do amigo"
        placeholder="Código do amigo"
        value={code}
        maxLength={80}
        spellCheck={false}
        onChange={(e) => setCode(e.target.value)}
        className="h-11 min-w-0 flex-1 rounded-md border border-white/25 bg-[#07090c]/65 px-4 text-[14px] placeholder:text-white/65"
      />
      <Button type="submit" variant="glass" className="h-11" disabled={busy || !code.trim()}>
        {busy ? "Enviando…" : "Adicionar"}
      </Button>
    </form>
  );
}

/** Conexão direta ou pelo retransmissor. */
function Connection({ data, run }: { data: Snapshot; run: Run }) {
  const { hide_ip } = data.friends;
  return (
    <div role="radiogroup" aria-label="Conexão" className="grid gap-3 text-text sm:grid-cols-2">
      <Choice
        group="connection"
        label="Direta"
        hint="Menor ping. Seus amigos podem ver seu endereço IP."
        checked={!hide_ip}
        onChange={() => void run(setHideIp(false))}
      />
      <Choice
        group="connection"
        label="IP oculto"
        hint="Seus amigos não veem seu endereço IP. O ping pode aumentar."
        checked={hide_ip}
        onChange={() => void run(setHideIp(true))}
      />
    </div>
  );
}

/** Amigos online e os mundos que eles abriram. */
export function Friends(props: { data: Snapshot; run: Run; progress?: Progress }) {
  const { data, run } = props;
  const { enabled, code, hosting } = data.friends;
  const [chosen, setChosen] = useState<string | null>(null);
  const [joining, setJoining] = useState(false);
  const [busy, setBusy] = useState(false);
  const [connection, setConnection] = useState(false);
  const playing = Object.values(data.status).includes("running");

  if (!enabled) {
    return (
      <div className="on-dark flex h-full flex-col justify-end pb-10">
        <HeroText
          title="Jogue com amigos"
          detail="Entre no mundo de um amigo com um clique, em qualquer versão do Minecraft, com os mesmos mods e sem configurar o roteador."
        />
        <div className="mt-6 max-w-2xl">
          <Connection data={data} run={run} />
        </div>
        <div className="mt-6">
          <Button
            variant="primary"
            className="display h-12 px-9 text-[17px]"
            disabled={busy}
            onClick={() => {
              setBusy(true);
              void run(setFriends(true)).then(() => setBusy(false));
            }}
          >
            {busy ? "Ativando…" : "Ativar"}
          </Button>
        </div>
        <p className="mt-5 max-w-2xl text-[13px] text-white/75">
          Seus amigos veem quando você está online e podem entrar nos mundos que você abrir para
          LAN. Servidores públicos do projeto iroh ajudam os computadores a se encontrar e, com o IP
          oculto, retransmitem o jogo sem ter acesso ao conteúdo.
        </p>
      </div>
    );
  }

  const friends = byPresence(data.friends.friends.filter(({ bond }) => bond !== "received"));
  const requests = data.friends.friends.filter(({ bond }) => bond === "received");
  const friend = friends.find(({ id }) => id === chosen) ?? friends[0];
  const account = data.accounts.accounts.find(({ uuid }) => uuid === data.accounts.active);
  const hosted = data.instances.find(({ id }) => id === hosting);

  return (
    <div className="on-dark -mx-8 flex h-full flex-col overflow-y-auto px-8 pt-2 text-white">
      <div className="mb-4 flex flex-wrap items-center gap-2">
        <h1 className="mr-4 text-3xl">Amigos</h1>
        <AddFriend run={run} />
        {code && <Code code={code} />}
      </div>
      {requests.length > 0 && (
        <ul aria-label="Pedidos de amizade" className="mb-2 grid gap-2 md:grid-cols-2">
          {requests.map((one) => (
            <li
              key={one.id}
              className="flex items-center gap-2 rounded-lg border border-accent bg-[#07090c]/75 p-2 pl-4"
            >
              <span className="min-w-0 flex-1 text-[13px]">
                <strong className="block truncate text-[14px]">{nameOf(one)}</strong>
                <span className="text-white/75">Pedido de amizade</span>
              </span>
              <Button
                variant="primary"
                aria-label={`Aceitar ${nameOf(one)}`}
                onClick={() => void run(acceptFriend(one.id))}
              >
                Aceitar
              </Button>
              <Button
                variant="glass"
                aria-label={`Recusar ${nameOf(one)}`}
                onClick={() => void run(removeFriend(one.id))}
              >
                Recusar
              </Button>
            </li>
          ))}
        </ul>
      )}
      <ul className="flex min-h-72 flex-1 items-end justify-center gap-2 overflow-x-auto [justify-content:safe_center]">
        <li className="shrink-0">
          <Figure
            name={account?.username ?? "Você"}
            uuid={account?.uuid ?? null}
            status={hosted ? "Mundo aberto" : "Você"}
            tone={hosted ? "world" : "online"}
          />
        </li>
        {friends.map((one) => (
          <li key={one.id} className="shrink-0">
            <Figure
              name={nameOf(one)}
              uuid={one.uuid}
              status={statusOf(one)}
              tone={one.world ? "world" : one.online ? "online" : "away"}
              selected={one.id === friend?.id}
              onSelect={() => setChosen(one.id)}
            />
          </li>
        ))}
      </ul>
      <div className="flex min-h-32 shrink-0 flex-wrap items-center gap-4 border-t border-white/15 py-5">
        <div className="min-w-0 flex-1">
          <h2 className="truncate text-2xl">
            {friend ? nameOf(friend) : "Nenhum amigo adicionado"}
          </h2>
          <p className="mt-1 truncate text-[14px] text-white/80">
            {!friend
              ? "Copie seu código e envie a um amigo, ou adicione o código dele."
              : friend.world
                ? `${friend.world.name}, ${describeWorld(friend.world)}`
                : friend.bond === "sent"
                  ? "O pedido será entregue quando os dois launchers estiverem abertos."
                  : friend.online
                    ? "Nenhum mundo aberto no momento."
                    : "Offline"}
          </p>
          <p className="mt-2 text-[13px] text-white/65">
            {hosted
              ? `Seus amigos podem entrar em ${hosted.name}.`
              : "Para receber amigos, abra seu mundo para LAN no menu de pausa do jogo."}
          </p>
        </div>
        {friend?.world && (
          <Button
            variant="primary"
            className="display h-12 px-9 text-[17px]"
            onClick={() => setJoining(true)}
          >
            Entrar
          </Button>
        )}
        {friend && (
          <Button
            variant="glass"
            className="h-12 px-5"
            onClick={() => void run(removeFriend(friend.id))}
          >
            {friend.bond === "sent" ? "Cancelar pedido" : "Remover"}
          </Button>
        )}
        <Button
          variant="glass"
          className="h-12 px-5"
          disabled={playing}
          title={playing ? "Feche o jogo para trocar a conexão" : undefined}
          onClick={() => setConnection(true)}
        >
          {data.friends.hide_ip ? "IP oculto" : "Conexão direta"}
        </Button>
        <Button
          variant="glass"
          className="h-12 px-5"
          title="Ficar invisível e desconectar dos amigos"
          onClick={() => void run(setFriends(false))}
        >
          Desativar
        </Button>
      </div>
      {connection && (
        <Dialog title="Conexão com os amigos" onClose={() => setConnection(false)}>
          <Connection data={data} run={run} />
          <p className="mt-4 text-[13px] text-muted">
            O IP de um amigo só fica oculto se ele também escolher essa opção.
          </p>
          <div className="mt-5 flex justify-end">
            <Button onClick={() => setConnection(false)}>Fechar</Button>
          </div>
        </Dialog>
      )}
      {joining && friend?.world && (
        <JoinFriend
          friend={friend}
          world={friend.world}
          data={data}
          run={run}
          progress={props.progress}
          onClose={() => setJoining(false)}
        />
      )}
    </div>
  );
}
