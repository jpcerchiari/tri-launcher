import { useEffect, useState } from "react";
import {
  type Friend,
  type FriendEntry,
  type FriendWorld,
  type Progress,
  type Snapshot,
  backgroundOf,
  copyFriend,
  friendEntry,
  play,
} from "./api";
import { describe, loaderNames } from "./names";
import { Picture } from "./Scene";
import { biomeFor } from "./scene";
import { Stage, useModel } from "./Player";
import { Button, Studio } from "./ui";
import { working } from "./Updates";
import type { Run } from "./useLauncher";

export const nameOf = ({ name, id }: Pick<Friend, "name" | "id">) =>
  name || `Jogador ${id.slice(0, 4)}`;

const count = (mods: number) => (mods === 1 ? "1 mod" : `${mods} mods`);

export function describeWorld({ minecraft, loader, mods }: FriendWorld) {
  const parts = [`Minecraft ${minecraft}`];
  if (loader) parts.push(loaderNames[loader.kind], count(mods));
  return parts.join(", ");
}

/** `copy` é a instância feita com os mods do amigo. */
const COPY = "copy";

/** Escolha da instância com que entrar no mundo do amigo. */
export function JoinFriend(props: {
  friend: Friend;
  world: FriendWorld;
  data: Snapshot;
  progress?: Progress;
  run: Run;
  onClose: () => void;
  /** O jogo começou a abrir. */
  onEnter?: () => void;
}) {
  const { friend, world, data } = props;
  const name = nameOf(friend);
  const model = useModel(friend.uuid);
  const [entry, setEntry] = useState<FriendEntry | null>(null);
  const [picked, setPicked] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [failure, setFailure] = useState<string | null>(null);

  const load = () =>
    friendEntry(friend.id).then(setEntry, (e) => {
      setFailure(String(e));
    });
  useEffect(() => {
    void load();
  }, [friend.id, world.id]);

  const choices = (entry?.choices ?? []).flatMap(({ id, same }) => {
    const instance = data.instances.find((one) => one.id === id);
    return instance ? [{ instance, same }] : [];
  });
  // Sem os mesmos mods, copiar os do amigo é o que funciona sempre.
  const best = choices[0]?.same || (!world.loader && choices[0]) ? choices[0]!.instance.id : COPY;
  const selected = picked ?? best;
  const direct = entry?.direct ?? [];
  const copying = selected === COPY;
  const target = copying ? entry?.copied : selected;
  const open = Boolean(target && data.status[target]);

  const enter = async () => {
    setBusy(true);
    setFailure(null);
    try {
      const id = copying ? await copyFriend(friend.id, entry!.copied, direct) : selected;
      await play(id, { kind: "friend", target: friend.id });
      props.onClose();
      props.onEnter?.();
    } catch (e) {
      setFailure(String(e));
      setBusy(false);
      // A lista de mods pode ter mudado.
      void load();
    }
  };

  const card =
    "flex w-full items-center gap-4 rounded-xl border-2 border-line bg-card p-3 text-left transition-colors enabled:hover:border-muted disabled:opacity-45 aria-pressed:border-accent!";
  return (
    <Studio
      label={`Entrar no mundo de ${name}`}
      onClose={props.onClose}
      header={
        <div className="min-w-0">
          <h1 className="truncate text-3xl">Mundo de {name}</h1>
          <p className="mt-1 text-[14px] text-muted">{describeWorld(world)}</p>
        </div>
      }
      side={
        <>
          <Stage
            model={model}
            label="Girar o personagem"
            className="h-64 w-full md:h-auto md:flex-1"
          />
          {failure && (
            <p role="alert" className="w-full text-[13px] text-danger">
              {failure}
            </p>
          )}
          <Button
            variant="primary"
            className="display h-12 w-full text-[15px] tabular-nums"
            disabled={busy || open || !entry || !data.can_play}
            onClick={() => void enter()}
          >
            {busy
              ? working(props.progress, "Preparando…")
              : copying && direct.length > 0
                ? "Aceitar mods e entrar"
                : "Entrar"}
          </Button>
          {open && !busy && (
            <p className="text-center text-[13px] text-muted">
              Feche o jogo para entrar com esta instância.
            </p>
          )}
          {!data.can_play && (
            <p className="text-center text-[13px] text-muted">Requer uma conta Microsoft.</p>
          )}
        </>
      }
    >
      <div className="min-h-0 flex-1 md:-mr-3 md:overflow-y-auto md:pr-3">
        <h2 className="mb-3 text-[17px]">Entrar com</h2>
        {!entry && !failure && <p className="text-[13px] text-muted">Comparando as instâncias…</p>}
        {entry && (
          <ul className="grid gap-3">
            {choices.map(({ instance, same }) => (
              <li key={instance.id}>
                <button
                  type="button"
                  aria-label={instance.name}
                  aria-pressed={selected === instance.id}
                  disabled={busy || Boolean(data.status[instance.id])}
                  onClick={() => setPicked(instance.id)}
                  className={card}
                >
                  <span className="relative h-16 w-28 shrink-0 overflow-hidden rounded-lg">
                    <Picture
                      biome={biomeFor(instance)}
                      seed={instance.id}
                      image={backgroundOf(instance, true)}
                      tile={8}
                    />
                  </span>
                  <span className="min-w-0 flex-1">
                    <span className="block truncate text-[15px] font-bold">{instance.name}</span>
                    <span className="block truncate text-[13px] text-muted">
                      {describe(instance)}
                    </span>
                  </span>
                  <span
                    className={`shrink-0 text-xs font-semibold ${same ? "text-accent" : "text-muted"}`}
                  >
                    {same ? (world.loader ? "Mesmos mods" : "Compatível") : "Mods diferentes"}
                  </span>
                </button>
              </li>
            ))}
            <li>
              <button
                type="button"
                aria-label={entry.copied ? "Atualizar cópia" : "Nova instância"}
                aria-pressed={copying}
                disabled={busy || Boolean(entry.copied && data.status[entry.copied])}
                onClick={() => setPicked(COPY)}
                className={card}
              >
                <span className="grid h-16 w-28 shrink-0 place-items-center rounded-lg bg-accent/20 text-accent">
                  <svg
                    viewBox="0 0 24 24"
                    aria-hidden="true"
                    className="size-7 fill-none stroke-current stroke-2 [stroke-linecap:round] [stroke-linejoin:round]"
                  >
                    <path d="M12 4v11M7.5 11 12 15.5 16.5 11M5 20h14" />
                  </svg>
                </span>
                <span className="min-w-0 flex-1">
                  <span className="block truncate text-[15px] font-bold">
                    {entry.copied
                      ? "Atualizar a cópia da instância"
                      : `Copiar ${world.name || "a instância"}`}
                  </span>
                  <span className="block text-[13px] text-muted">
                    {entry.mods > 0
                      ? `Instala ${count(entry.mods)} iguais aos de ${name}`
                      : `Cria uma instância com o Minecraft ${world.minecraft}`}
                  </span>
                </span>
              </button>
            </li>
          </ul>
        )}
        {copying && direct.length > 0 && (
          <section className="mt-5 rounded-xl border border-danger/60 p-4 text-[13px]">
            <h3 className="mb-1 text-[14px] font-bold">
              {direct.length === 1
                ? `1 mod virá do computador de ${name}`
                : `${direct.length} mods virão do computador de ${name}`}
            </h3>
            <p className="text-muted">
              {direct.length === 1 ? "Ele não está" : "Eles não estão"} no Modrinth. Um mod tem
              acesso aos arquivos do computador. Continue apenas se confiar em quem enviou.
            </p>
            <ul className="mt-3 max-h-40 overflow-y-auto font-semibold break-all">
              {direct.map((file) => (
                <li key={file}>{file}</li>
              ))}
            </ul>
          </section>
        )}
      </div>
    </Studio>
  );
}
