import { useEffect, useState } from "react";
import {
  type Friend,
  type Join,
  type Place,
  type Players,
  type Progress,
  type Snapshot,
  listPlaces,
  pingServer,
  play,
} from "./api";
import { JoinFriend, describeWorld, nameOf } from "./JoinFriend";
import { biomeFor } from "./scene";
import { ShortcutDialog } from "./Shortcut";
import { useSkin } from "./skins";
import { Button } from "./ui";
import type { Run } from "./useLauncher";

const number = new Intl.NumberFormat("pt-BR");
/** Intervalo para perguntar de novo quem está online. */
const REFRESH = 60_000;

const keyOf = (place: Place) => `${place.instance} ${place.join.kind} ${place.join.target}`;

/** Mundos e servidores de uma instância ou, sem ela, os recentes de todas. */
function usePlaces(id: string | null, data: Snapshot) {
  const [places, setPlaces] = useState<Place[] | null>(null);
  // Eles mudam quando um jogo fecha ou uma instância entra ou sai.
  const version = JSON.stringify([
    data.instances.map(({ id, played }) => [id, played]),
    Object.keys(data.status),
  ]);
  useEffect(() => {
    let open = true;
    listPlaces(id).then(
      (found) => open && setPlaces(found),
      () => open && setPlaces([]),
    );
    return () => {
      open = false;
    };
  }, [id, version]);
  return places;
}

/** `null` é um servidor que não respondeu; ausente, um que ainda vai responder. */
function usePlayers(places: Place[] | null) {
  const [players, setPlayers] = useState<Record<string, Players | null>>({});
  const addresses = (places ?? [])
    .filter(({ join }) => join.kind === "server")
    .map(({ join }) => join.target)
    .join("\n");
  useEffect(() => {
    if (!addresses) return;
    let open = true;
    const ask = () => {
      if (document.hidden) return;
      for (const address of addresses.split("\n")) {
        const set = (value: Players | null) =>
          open && setPlayers((all) => ({ ...all, [address]: value }));
        pingServer(address).then(set, () => set(null));
      }
    };
    ask();
    const timer = setInterval(ask, REFRESH);
    return () => {
      open = false;
      clearInterval(timer);
    };
  }, [addresses]);
  return players;
}

function online(players: Players | null | undefined) {
  if (players === undefined) return "Consultando…";
  return players ? `${number.format(players.online)} online` : "Offline";
}

function Icon({ kind, src }: { kind: Join["kind"]; src: string | null | undefined }) {
  if (src) {
    return (
      <img
        src={src}
        alt=""
        className="size-10 shrink-0 rounded-md object-cover [image-rendering:pixelated]"
      />
    );
  }
  return (
    <span className="grid size-10 shrink-0 place-items-center rounded-md bg-accent/20 text-accent">
      <svg
        viewBox="0 0 24 24"
        aria-hidden="true"
        className="size-5 fill-none stroke-current stroke-2 [stroke-linejoin:round]"
      >
        {kind === "server" ? (
          <path d="M4 5h16v5H4zM4 14h16v5H4zM8 7.5h.01M8 16.5h.01" strokeLinecap="round" />
        ) : (
          <path d="m12 3 8 4.5v9L12 21l-8-4.5v-9zM4 7.5l8 4.5 8-4.5M12 12v9" />
        )}
      </svg>
    </span>
  );
}

/** Se dá para entrar agora, e por que não daria. */
function blocked(data: Snapshot, place: Place) {
  if (!data.can_play) return "Requer uma conta Microsoft";
  if (data.status[place.instance]) return "Instância em uso";
  return undefined;
}

const cardClass =
  "flex w-full items-center gap-3 rounded-lg border bg-[#07090c]/60 p-2 text-left text-white transition enabled:hover:border-white/50 enabled:active:scale-[0.98]";

/** Rosto da skin, recortado da textura de 64 pixels. */
export function Face({ uuid }: { uuid: string | null }) {
  const skin = useSkin(uuid)?.skin;
  if (!skin) return <Icon kind="friend" src={null} />;
  return (
    <span
      aria-hidden="true"
      className="size-10 shrink-0 rounded-md [image-rendering:pixelated]"
      style={{ background: `url(${skin}) -40px -40px / 320px auto` }}
    />
  );
}

/** Mundo aberto por um amigo, em destaque na página inicial. */
function FriendCard(props: { friend: Friend; data: Snapshot; run: Run; progress?: Progress }) {
  const { friend } = props;
  const [open, setOpen] = useState(false);
  if (!friend.world) return null;
  return (
    <li className="min-w-0">
      <button type="button" onClick={() => setOpen(true)} className={`${cardClass} border-accent`}>
        <Face uuid={friend.uuid} />
        <span className="min-w-0">
          <span className="block truncate text-[13px] font-semibold">
            Mundo de {nameOf(friend)}
          </span>
          <span className="block truncate text-xs text-white/65">
            {describeWorld(friend.world).replace("Minecraft ", "")}
          </span>
        </span>
      </button>
      {open && (
        <JoinFriend
          friend={friend}
          world={friend.world}
          data={props.data}
          run={props.run}
          progress={props.progress}
          onClose={() => setOpen(false)}
        />
      )}
    </li>
  );
}

/** Fileira da página inicial, para voltar ao jogo com um clique. */
export function RecentPlaces(props: {
  data: Snapshot;
  run: Run;
  /** Da cópia de uma instância de amigo. */
  progress?: Progress;
  onSelect: (instance: string) => void;
}) {
  const { data, run } = props;
  const places = usePlaces(null, data);
  const players = usePlayers(places);
  const hosts = data.friends.friends.filter(({ world }) => world);
  if (!places?.length && !hosts.length) return null;
  return (
    <section className="mb-7">
      <h2 className="mb-2.5 text-[13px] text-white/75">Acesso rápido</h2>
      <ul className="grid gap-3 sm:grid-cols-2 lg:grid-cols-4">
        {hosts.map((friend) => (
          <FriendCard
            key={friend.id}
            friend={friend}
            data={data}
            run={run}
            progress={props.progress}
          />
        ))}
        {(places ?? []).slice(0, Math.max(0, 4 - hosts.length)).map((place) => {
          const { join, name } = place;
          const reason = blocked(data, place);
          const instance = data.instances.find(({ id }) => id === place.instance)?.name;
          const count = players[join.target];
          const isServer = join.kind === "server";
          return (
            <li key={keyOf(place)} className="min-w-0">
              <button
                type="button"
                disabled={Boolean(reason)}
                title={
                  reason ??
                  (place.direct
                    ? undefined
                    : "Esta versão do Minecraft não permite entrar diretamente. O jogo será aberto no menu principal.")
                }
                onClick={() => {
                  props.onSelect(place.instance);
                  void run(play(place.instance, join));
                }}
                className={`${cardClass} border-white/15`}
              >
                <Icon kind={join.kind} src={(isServer && count?.icon) || place.icon} />
                <span className="min-w-0">
                  <span className="block truncate text-[13px] font-semibold">{name}</span>
                  <span className="block truncate text-xs text-white/65 tabular-nums">
                    {isServer ? `${online(count)}, ${instance}` : instance}
                  </span>
                </span>
              </button>
            </li>
          );
        })}
      </ul>
    </section>
  );
}

/** Todos os mundos e servidores de uma instância. */
export function PlaceList({ id, data, run }: { id: string; data: Snapshot; run: Run }) {
  const places = usePlaces(id, data);
  const players = usePlayers(places);
  const [linking, setLinking] = useState<Place | null>(null);
  if (!places) return null;
  if (places.length === 0) {
    return (
      <p className="rounded-xl border border-line bg-card p-8 text-center text-[13px] text-muted">
        Nenhum mundo ou servidor salvo.
      </p>
    );
  }
  const groups = [
    { kind: "world", title: "Mundos" },
    { kind: "server", title: "Servidores" },
  ];
  const instance = data.instances.find((one) => one.id === id);
  const lists = groups.map(({ kind, title }) => {
    const shown = places.filter(({ join }) => join.kind === kind);
    if (shown.length === 0) return null;
    return (
      <section key={kind} className="mb-8">
        <h2 className="mb-3 text-[17px]">{title}</h2>
        <ul className="divide-y divide-line rounded-xl border border-line bg-card">
          {shown.map((place) => {
            const { join, name, last_played } = place;
            const count = players[join.target];
            const reason = blocked(data, place);
            const date =
              last_played &&
              new Date(last_played * 1000).toLocaleDateString("pt-BR", { dateStyle: "medium" });
            return (
              <li key={keyOf(place)} className="flex items-center gap-3 p-3">
                <Icon kind={join.kind} src={count?.icon || place.icon} />
                <div className="min-w-0 flex-1">
                  <p className="truncate text-[14px] font-semibold">{name}</p>
                  <p className="truncate text-xs text-muted tabular-nums">
                    {kind === "server"
                      ? `${count ? `${number.format(count.online)} de ${number.format(count.max)} online` : online(count)}, ${join.target}`
                      : date && `Último acesso em ${date}`}
                  </p>
                </div>
                <Button aria-label={`Atalho para ${name}`} onClick={() => setLinking(place)}>
                  Atalho
                </Button>
                <Button
                  aria-label={`Entrar em ${name}`}
                  disabled={Boolean(reason)}
                  title={reason}
                  onClick={() => void run(play(id, join))}
                >
                  {place.direct ? "Entrar" : "Abrir jogo"}
                </Button>
              </li>
            );
          })}
        </ul>
      </section>
    );
  });
  return (
    <>
      {lists}
      {linking && (
        <ShortcutDialog
          target={{ instance: id, join: linking.join, name: linking.name }}
          title={linking.name}
          biome={instance ? biomeFor(instance) : "floresta"}
          run={run}
          onClose={() => setLinking(null)}
        />
      )}
    </>
  );
}
