import { type ReactNode, useEffect, useState } from "react";
import {
  type Account,
  type Cape,
  type Outfit,
  keepCurrentSkin,
  listCapes,
  listOutfits,
  outfitOfPlayer,
  pickOutfits,
  removeOutfit,
  setOutfitSlim,
  wearCape,
  wearOutfit,
} from "./api";
import { Portrait, Stage, useLook } from "./Player";
import { useSkin, wore } from "./skins";
import { Button, PickCard, Segmented, Studio, Tabs } from "./ui";

const tabs = [
  { value: "skins", label: "Skins" },
  { value: "capes", label: "Capas" },
] as const;

/** Corpo do boneco, com braços de 4 ou 3 pixels. */
function Figure({ arm }: { arm: number }) {
  const body = [
    [8, 0, 8, 8],
    [8, 8.8, 8, 11],
    [7.2 - arm, 8.8, arm, 11],
    [16.8, 8.8, arm, 11],
  ] as const;
  return (
    <svg viewBox="0 0 24 20" aria-hidden="true" className="h-8 fill-current">
      {body.map(([x, y, width, height]) => (
        <rect key={x + y} x={x} y={y} width={width} height={height} rx={0.6} />
      ))}
    </svg>
  );
}

const models = [
  { value: false, label: "Clássico", icon: <Figure arm={4} /> },
  { value: true, label: "Slim", icon: <Figure arm={3} /> },
];

function Empty({ children }: { children: ReactNode }) {
  return (
    <p className="rounded-xl border border-white/15 p-8 text-center text-[13px] text-white/65">
      {children}
    </p>
  );
}

const grid =
  "grid min-h-0 flex-1 auto-rows-max grid-cols-[repeat(auto-fill,minmax(8.5rem,1fr))] gap-3 md:overflow-y-auto";

/** Skins guardadas e capas da conta, para ver em 3D e aplicar. */
export function Wardrobe(props: { account: Account | undefined; onClose: () => void }) {
  const { account } = props;
  const uuid = account?.uuid ?? null;
  const [tab, setTab] = useState<(typeof tabs)[number]["value"]>("skins");
  const [outfits, setOutfits] = useState<Outfit[]>([]);
  const [chosen, setChosen] = useState<string | null>(null);
  const [capes, setCapes] = useState<Cape[] | null>(null);
  /** `undefined` é a capa em uso; `null`, nenhuma. */
  const [cape, setCape] = useState<Cape | null>();
  const [player, setPlayer] = useState("");
  const [busy, setBusy] = useState<string | null>(null);
  const [message, setMessage] = useState<{ text: string; bad: boolean } | null>(null);
  const current = useSkin(uuid);
  // A skin em uso só tem um cartão próprio enquanto não está guardada.
  const saved = outfits.some(({ id }) => id === current?.id);
  const selected = chosen ?? (saved ? current!.id : null);
  const outfit = outfits.find(({ id }) => id === selected);
  const wearing = outfit && outfit.id === current?.id && outfit.slim === current.slim;
  const wornCape = capes?.find(({ active }) => active) ?? null;
  const shownCape = cape === undefined ? wornCape : cape;

  const look = {
    skin: outfit?.image ?? current?.skin ?? null,
    slim: outfit?.slim ?? current?.slim ?? false,
    cape: capes ? (shownCape?.image ?? null) : (current?.cape ?? null),
  };
  const model = useLook(outfit || current ? look : null);

  const load = () => listOutfits().then(setOutfits);
  const fail = (e: unknown) => setMessage({ text: String(e), bad: true });
  useEffect(() => {
    load().catch(fail);
  }, []);
  // As capas dependem de um pedido autenticado, feito só quando a aba abre.
  const needed = tab === "capes" && uuid !== null && capes === null;
  useEffect(() => {
    if (!needed) return;
    let open = true;
    listCapes().then(
      (list) => open && setCapes(list),
      (e) => open && fail(e),
    );
    return () => {
      open = false;
    };
  }, [needed]);

  /** Uma ação por vez; a que devolve um ID escolhe a skin dele. */
  const act = async (name: string, action: () => Promise<string | null | void>, done?: string) => {
    setBusy(name);
    setMessage(null);
    try {
      const id = await action();
      await load();
      if (id) setChosen(id);
      if (done) setMessage({ text: done, bad: false });
    } catch (e) {
      fail(e);
    }
    setBusy(null);
  };

  const pick = (choose: () => void) => () => {
    choose();
    setMessage(null);
  };
  const applySkin = async () => {
    const { id, image, slim } = outfit!;
    await wearOutfit(id);
    wore(uuid!, { cape: current?.cape ?? null, skin: image, slim, id });
  };
  const applyCape = async () => {
    await wearCape(shownCape);
    setCapes((list) => list!.map((one) => ({ ...one, active: one.id === shownCape?.id })));
    setCape(undefined);
    if (current) wore(uuid!, { ...current, cape: shownCape?.image ?? null });
  };

  return (
    <Studio
      label="Aparência"
      onClose={props.onClose}
      header={
        <Tabs
          label="Aparência"
          value={tab}
          tabs={tabs}
          onChange={(next) => {
            setTab(next);
            setMessage(null);
          }}
        />
      }
      side={
        <>
          {" "}
          <Stage
            model={model}
            back={tab === "capes"}
            label="Girar o personagem"
            className="h-64 w-full md:h-auto md:flex-1"
          />
          {tab === "capes" ? (
            <>
              <p className="max-w-full truncate text-[17px] font-bold">
                {capes ? (shownCape?.name ?? "Sem capa") : account?.username}
              </p>
              {capes && (
                <Button
                  variant="primary"
                  className="display h-12 w-full text-[15px]"
                  disabled={busy !== null || shownCape?.id === wornCape?.id}
                  onClick={() =>
                    void act("cape", applyCape, shownCape ? "Capa aplicada." : "Capa removida.")
                  }
                >
                  {busy === "cape"
                    ? "Aplicando…"
                    : shownCape?.id === wornCape?.id
                      ? "Em uso"
                      : shownCape
                        ? "Aplicar capa"
                        : "Remover capa"}
                </Button>
              )}
            </>
          ) : (
            <>
              <p className="max-w-full truncate text-[17px] font-bold">
                {outfit?.name ?? account?.username ?? "Nenhuma skin selecionada"}
              </p>
              {outfit ? (
                <>
                  <Segmented
                    label="Modelo"
                    value={outfit.slim}
                    options={models}
                    disabled={busy !== null}
                    onChange={(slim) => void act("slim", () => setOutfitSlim(outfit.id, slim))}
                  />
                  <Button
                    variant="primary"
                    className="display h-12 w-full text-[15px]"
                    disabled={busy !== null || !account || Boolean(wearing)}
                    onClick={() =>
                      void act(
                        "wear",
                        applySkin,
                        "Skin aplicada. Em servidores, a mudança aparece na próxima conexão.",
                      )
                    }
                  >
                    {wearing ? "Em uso" : busy === "wear" ? "Aplicando…" : "Aplicar skin"}
                  </Button>
                  {!account && (
                    <p className="text-center text-[13px] text-white/65">
                      Entre com uma conta Microsoft para aplicar skins.
                    </p>
                  )}
                  <Button
                    variant="glass"
                    disabled={busy !== null}
                    onClick={() =>
                      void act("remove", async () => {
                        await removeOutfit(outfit.id);
                        setChosen(null);
                      })
                    }
                  >
                    Remover
                  </Button>
                </>
              ) : (
                account &&
                current?.skin &&
                !saved && (
                  <Button
                    variant="glass"
                    disabled={busy !== null}
                    onClick={() => void act("keep", () => keepCurrentSkin(account))}
                  >
                    Salvar skin atual
                  </Button>
                )
              )}
            </>
          )}
        </>
      }
    >
      {" "}
      {tab === "skins" && (
        <div className="mb-4 flex flex-wrap gap-2">
          <Button
            variant="glass"
            className="h-11"
            disabled={busy !== null}
            onClick={() => void act("pick", pickOutfits)}
          >
            Importar PNG
          </Button>
          <form
            className="flex min-w-60 flex-1 gap-2"
            onSubmit={(event) => {
              event.preventDefault();
              void act("player", async () => {
                const id = await outfitOfPlayer(player);
                setPlayer("");
                return id;
              });
            }}
          >
            <input
              aria-label="Nome do jogador"
              placeholder="Importar pelo nome do jogador"
              value={player}
              maxLength={16}
              spellCheck={false}
              onChange={(e) => setPlayer(e.target.value)}
              className="h-11 min-w-0 flex-1 rounded-md border border-white/25 bg-[#07090c]/65 px-4 text-[14px] placeholder:text-white/65"
            />
            <Button
              type="submit"
              variant="glass"
              className="h-11"
              disabled={busy !== null || !player.trim()}
            >
              {busy === "player" ? "Buscando…" : "Importar"}
            </Button>
          </form>
        </div>
      )}
      {message && (
        <p
          role={message.bad ? "alert" : "status"}
          className={`mb-4 text-[13px] font-medium ${message.bad ? "text-[#ff9aa0]" : "text-white/80"}`}
        >
          {message.text}
        </p>
      )}
      {tab === "capes" ? (
        !account ? (
          <Empty>Entre com uma conta Microsoft para gerenciar capas.</Empty>
        ) : capes === null ? (
          !message && <Empty>Carregando capas…</Empty>
        ) : capes.length === 0 ? (
          <Empty>Esta conta não possui capas.</Empty>
        ) : (
          <ul className={grid}>
            <li>
              <PickCard
                title="Sem capa"
                used={!wornCape}
                selected={!shownCape}
                onSelect={pick(() => setCape(null))}
              >
                <Portrait look={{ ...look, cape: null }} back />
              </PickCard>
            </li>
            {capes.map((one) => (
              <li key={one.id}>
                <PickCard
                  title={one.name}
                  used={one.active}
                  selected={shownCape?.id === one.id}
                  onSelect={pick(() => setCape(one))}
                >
                  <Portrait look={{ ...look, cape: one.image }} back />
                </PickCard>
              </li>
            ))}
          </ul>
        )
      ) : outfits.length === 0 && !account ? (
        <Empty>Nenhuma skin salva.</Empty>
      ) : (
        <ul className={grid}>
          {account && !saved && (
            <li>
              <PickCard
                title={account.username}
                used
                selected={!outfit}
                onSelect={pick(() => setChosen(null))}
              >
                <Portrait
                  look={{ skin: current?.skin ?? null, slim: current?.slim ?? false, cape: null }}
                />
              </PickCard>
            </li>
          )}
          {outfits.map(({ id, name, image, slim }) => (
            <li key={id}>
              <PickCard
                title={name}
                used={id === current?.id}
                selected={id === selected}
                onSelect={pick(() => setChosen(id))}
              >
                <Portrait look={{ skin: image, slim, cape: null }} />
              </PickCard>
            </li>
          ))}
        </ul>
      )}
    </Studio>
  );
}
