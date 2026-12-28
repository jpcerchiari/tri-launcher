import { type CSSProperties, useEffect, useState } from "react";
import { acceptFriend, closeOverlay, removeFriend, showLauncher } from "./api";
import { Backdrop } from "./Scene";
import { biomeFor, biomes, sections } from "./scene";
import { OverlayContent } from "./OverlayContent";
import { byRecent } from "./pages/Instances";
import { JoinFriend, describeWorld, nameOf } from "./JoinFriend";
import { Face } from "./Places";
import { Code, byPresence, statusOf } from "./pages/Friends";
import { Button, Tabs } from "./ui";
import { useLauncher } from "./useLauncher";

type Tab = "add" | "installed" | "friends";

const tabs: { value: Tab; label: string }[] = [
  { value: "add", label: "Adicionar" },
  { value: "installed", label: "Instalados" },
  { value: "friends", label: "Amigos" },
];

/** Painel por cima do jogo. Esc ou um clique fora fecham. */
export function Overlay() {
  const { data, progress, error, run } = useLauncher();
  const [joinId, setJoinId] = useState<string | null>(null);
  const [picked, setPicked] = useState<Tab>("add");
  useEffect(() => {
    const onKey = ({ key }: KeyboardEvent) => {
      // Com a entrada em um mundo aberta, Esc fecha só ela.
      if (key === "Escape" && !joinId) void closeOverlay();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [joinId]);
  if (!data) return null;

  const { enabled, code, hosting } = data.friends;
  const friends = byPresence(data.friends.friends.filter(({ bond }) => bond === "friend"));
  const requests = data.friends.friends.filter(({ bond }) => bond === "received");
  const joining = friends.find(({ id }) => id === joinId);
  const online = friends.filter((one) => one.online).length;
  const hosted = data.instances.find(({ id }) => id === hosting);
  const playing = Object.values(data.status).includes("running");
  // Ao reiniciar, o jogo passa um tempo sem estar em execução.
  const game = byRecent(data.instances).find(({ id }) => data.status[id]);
  const tab = game ? picked : "friends";
  const biome = tab === "friends" || !game ? sections.friends : biomeFor(game);
  const presence = !enabled ? "Desativado" : online === 1 ? "1 online" : `${online} online`;
  return (
    <div
      className="on-dark dark-scope flex h-full justify-end bg-linear-to-l from-black/70 to-black/25 text-white"
      style={
        {
          "--accent": biomes[biome].accent,
          "--panel": tab === "add" ? "42rem" : "28rem",
        } as CSSProperties
      }
      onClick={(event) => {
        if (event.target === event.currentTarget) void closeOverlay();
      }}
    >
      <main
        aria-label="Painel do Tri Launcher"
        className="flex h-full w-[min(var(--panel),100%)] flex-col border-l border-white/15 bg-[#0b0e13]"
      >
        <header className="relative flex h-44 shrink-0 flex-col justify-end overflow-hidden px-6 pb-4">
          <Backdrop
            biome={biome}
            seed={tab === "friends" ? "amigos" : (game?.id ?? "mods")}
            tile={18}
          />
          <div className="absolute inset-0 bg-linear-to-t from-[#0b0e13] via-[#0b0e13]/40 to-transparent" />
          <h1 className="relative truncate text-3xl">
            {tab === "friends" ? "Amigos" : game!.name}
          </h1>
          <div className="relative mt-3 flex items-center justify-between gap-4">
            {game ? (
              <Tabs label="Painel" value={tab} tabs={tabs} onChange={setPicked} />
            ) : (
              <p className="text-[14px] text-white/80">{presence}</p>
            )}
          </div>
        </header>
        {tab !== "friends" && game ? (
          <OverlayContent
            key={game.id}
            view={tab}
            instance={game}
            status={data.status[game.id]}
            hosting={hosting === game.id}
            progress={progress[game.id]}
            run={run}
            error={error}
          />
        ) : (
          <>
            <div className="min-h-0 flex-1 overflow-y-auto px-4 py-2">
              {game && <p className="mb-2 px-2 text-[13px] text-white/65">{presence}</p>}
              {error && (
                <p role="alert" className="mb-3 px-2 text-[13px] text-danger">
                  {error}
                </p>
              )}
              {requests.map((one) => (
                <div key={one.id} className="mb-2 rounded-xl border border-accent bg-white/5 p-3">
                  <p className="truncate text-[14px]">
                    <strong>{nameOf(one)}</strong> enviou um pedido de amizade
                  </p>
                  <div className="mt-2.5 grid grid-cols-2 gap-2">
                    <Button variant="primary" onClick={() => void run(acceptFriend(one.id))}>
                      Aceitar
                    </Button>
                    <Button variant="glass" onClick={() => void run(removeFriend(one.id))}>
                      Recusar
                    </Button>
                  </div>
                </div>
              ))}
              <ul>
                {friends.map((one) => (
                  <li
                    key={one.id}
                    className={`flex items-center gap-3 rounded-xl p-2.5 ${one.online ? "" : "opacity-50"}`}
                  >
                    <Face uuid={one.uuid} />
                    <span className="min-w-0 flex-1">
                      <span className="block truncate text-[15px] font-bold">{nameOf(one)}</span>
                      <span
                        className={`block truncate text-[13px] ${one.world ? "text-accent" : "text-white/65"}`}
                      >
                        {one.world ? describeWorld(one.world) : statusOf(one)}
                      </span>
                    </span>
                    {one.world && (
                      <Button
                        variant="primary"
                        aria-label={`Entrar no mundo de ${nameOf(one)}`}
                        onClick={() => setJoinId(one.id)}
                      >
                        Entrar
                      </Button>
                    )}
                  </li>
                ))}
              </ul>
              {friends.length === 0 && (
                <p className="px-2 py-3 text-[14px] text-white/65">
                  {enabled
                    ? "Nenhum amigo adicionado."
                    : "Ative os amigos no launcher para ver quem está online."}
                </p>
              )}
            </div>
            <footer className="shrink-0 border-t border-white/15 p-4">
              {enabled && playing && (
                <p className="mb-3 px-1 text-[13px] text-white/75">
                  {hosted
                    ? `Seus amigos podem entrar em ${hosted.name}.`
                    : "Para receber amigos, abra seu mundo para LAN no menu de pausa."}
                </p>
              )}
              <div className="flex gap-2 [&>button]:flex-1 [&>button]:px-2">
                {enabled && code && <Code code={code} />}
                {/* Uma janela nova ficaria atrás do jogo em tela cheia. */}
                {!playing && (
                  <Button variant="glass" className="h-11" onClick={() => void run(showLauncher())}>
                    Abrir launcher
                  </Button>
                )}
              </div>
            </footer>
          </>
        )}
      </main>
      {joining?.world && (
        <JoinFriend
          friend={joining}
          world={joining.world}
          data={data}
          progress={progress["@friend"]}
          run={run}
          onClose={() => setJoinId(null)}
          onEnter={() => void closeOverlay()}
        />
      )}
    </div>
  );
}
