import { type CSSProperties, useEffect, useState } from "react";
import { acceptFriend, closeOverlay, removeFriend, showLauncher } from "./api";
import { Backdrop } from "./Scene";
import { biomes, sections } from "./scene";
import { JoinFriend, describeWorld, nameOf } from "./JoinFriend";
import { Face } from "./Places";
import { Code, byPresence, statusOf } from "./pages/Friends";
import { Button } from "./ui";
import { useLauncher } from "./useLauncher";

/** Painel de amigos por cima do jogo. Esc ou um clique fora fecham. */
export function Overlay() {
  const { data, progress, error, run } = useLauncher();
  const [joinId, setJoinId] = useState<string | null>(null);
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
  return (
    <div
      className="on-dark dark-scope flex h-full justify-end bg-linear-to-l from-black/70 to-black/25 text-white"
      style={{ "--accent": biomes[sections.friends].accent } as CSSProperties}
      onClick={(event) => {
        if (event.target === event.currentTarget) void closeOverlay();
      }}
    >
      <main
        aria-label="Amigos"
        className="flex h-full w-[min(27rem,100%)] flex-col border-l border-white/15 bg-[#0b0e13]"
      >
        <header className="relative flex h-44 shrink-0 flex-col justify-end overflow-hidden px-6 pb-4">
          <Backdrop biome={sections.friends} seed="amigos" tile={18} />
          <div className="absolute inset-0 bg-linear-to-t from-[#0b0e13] via-[#0b0e13]/40 to-transparent" />
          <h1 className="relative text-3xl">Amigos</h1>
          <p className="relative mt-1 text-[14px] text-white/80">
            {!enabled ? "Desativado" : online === 1 ? "1 online" : `${online} online`}
          </p>
        </header>
        <div className="min-h-0 flex-1 overflow-y-auto px-4 py-2">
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
