import { useEffect, useRef, useState } from "react";
import {
  type Account,
  type Outfit,
  keepCurrentSkin,
  listOutfits,
  outfitOfPlayer,
  pickOutfits,
  removeOutfit,
  setOutfitSlim,
  wearOutfit,
} from "./api";
import { HEIGHT, Stage, modelOf, useModel } from "./Player";
import { type Model, drawPlayer } from "./player";
import { useSkin, wore } from "./skins";
import { Button } from "./ui";

/** Retrato parado de uma skin, desenhado uma vez. */
function Portrait({ image, slim }: { image: string | null; slim: boolean }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    let open = true;
    void modelOf({ skin: image, cape: null, slim }).then(
      (model) => {
        const element = canvas.current;
        const context = element?.getContext("2d");
        if (!open || !element || !context) return;
        const { width, height } = element;
        const pose = { yaw: -0.42, pitch: 0.1, headYaw: 0, headPitch: 0 };
        drawPlayer(context, width, height, height / HEIGHT, model, pose);
      },
      () => {},
    );
    return () => {
      open = false;
    };
  }, [image, slim]);
  return <canvas ref={canvas} width={200} height={280} aria-hidden="true" className="h-35 w-25" />;
}

function useOutfitModel(outfit: Outfit | undefined, cape: string | null) {
  const [model, setModel] = useState<Model | null>(null);
  const { image, slim } = outfit ?? {};
  useEffect(() => {
    if (!image) return;
    let open = true;
    void modelOf({ skin: image, cape, slim: slim ?? false }).then(
      (next) => open && setModel(next),
      () => {},
    );
    return () => {
      open = false;
    };
  }, [image, slim, cape]);
  return outfit ? model : null;
}

/** Skins guardadas, para ver em 3D e aplicar na conta. */
export function Wardrobe(props: { account: Account | undefined; onClose: () => void }) {
  const { account } = props;
  const ref = useRef<HTMLDialogElement>(null);
  const [outfits, setOutfits] = useState<Outfit[]>([]);
  const [chosen, setChosen] = useState<string | null>(null);
  const [player, setPlayer] = useState("");
  const [busy, setBusy] = useState<string | null>(null);
  const [message, setMessage] = useState<{ text: string; bad: boolean } | null>(null);
  const current = useSkin(account?.uuid ?? null);
  const currentModel = useModel(account?.uuid ?? null);
  // A skin em uso só tem um cartão próprio enquanto não está guardada.
  const saved = outfits.some(({ id }) => id === current?.id);
  const selected = chosen ?? (saved ? current!.id : null);
  const outfit = outfits.find(({ id }) => id === selected);
  const outfitModel = useOutfitModel(outfit, current?.cape ?? null);
  const wearing = outfit && outfit.id === current?.id && outfit.slim === current.slim;

  useEffect(() => ref.current?.showModal(), []);
  const load = () => listOutfits().then(setOutfits);
  useEffect(() => {
    load().catch((e) => setMessage({ text: String(e), bad: true }));
  }, []);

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
      setMessage({ text: String(e), bad: true });
    }
    setBusy(null);
  };

  const card = (id: string | null, title: string, image: string | null, slim: boolean) => (
    <li key={id ?? "atual"}>
      <button
        type="button"
        aria-label={title}
        aria-pressed={selected === id}
        onClick={() => {
          setChosen(id);
          setMessage(null);
        }}
        className="flex w-full flex-col items-center rounded-xl border-2 border-white/10 bg-white/5 px-2 pt-3 pb-2.5 transition-colors hover:border-white/40 aria-pressed:border-accent"
      >
        <Portrait image={image} slim={slim} />
        <span className="mt-2 w-full truncate text-center text-[13px] font-semibold">{title}</span>
        {id && id === current?.id && <span className="text-xs text-white/65">Em uso</span>}
      </button>
    </li>
  );

  return (
    <dialog
      ref={ref}
      aria-label="Skins"
      onClose={props.onClose}
      className="on-dark size-full max-h-none max-w-none bg-[#0b0e13] text-white backdrop:bg-transparent"
    >
      <div className="mx-auto flex size-full max-w-6xl flex-col gap-6 overflow-y-auto p-7 md:flex-row md:overflow-hidden">
        <div className="flex shrink-0 flex-col items-center gap-3 md:w-72">
          <Stage
            model={outfit ? outfitModel : currentModel}
            label="Girar a skin"
            className="h-64 w-full md:h-auto md:flex-1"
          />
          <p className="max-w-full truncate text-[17px] font-bold">
            {outfit?.name ?? account?.username ?? "Nenhuma skin selecionada"}
          </p>
          {outfit ? (
            <>
              <label className="flex items-center gap-2 text-[13px] text-white/80">
                <input
                  type="checkbox"
                  className="accent-accent"
                  checked={outfit.slim}
                  disabled={busy !== null}
                  onChange={(e) => {
                    const slim = e.target.checked;
                    void act("slim", () => setOutfitSlim(outfit.id, slim));
                  }}
                />
                Modelo slim (braços finos)
              </label>
              <Button
                variant="primary"
                className="display h-12 w-full text-[15px]"
                disabled={busy !== null || !account || Boolean(wearing)}
                onClick={() =>
                  void act(
                    "wear",
                    async () => {
                      await wearOutfit(outfit.id);
                      wore(account!.uuid, { skin: outfit.image, slim: outfit.slim, id: outfit.id });
                    },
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
        </div>
        <div className="flex min-h-0 min-w-0 flex-1 flex-col">
          <div className="mb-4 flex items-start justify-between gap-4">
            <h1 className="text-3xl">Skins</h1>
            <Button variant="glass" onClick={() => ref.current?.close()}>
              Fechar
            </Button>
          </div>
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
          {message && (
            <p
              role={message.bad ? "alert" : "status"}
              className={`mb-4 text-[13px] font-medium ${message.bad ? "text-[#ff9aa0]" : "text-white/80"}`}
            >
              {message.text}
            </p>
          )}
          {outfits.length === 0 && !account ? (
            <p className="rounded-xl border border-white/15 p-8 text-center text-[13px] text-white/65">
              Nenhuma skin salva.
            </p>
          ) : (
            <ul className="grid min-h-0 flex-1 auto-rows-max grid-cols-[repeat(auto-fill,minmax(8.5rem,1fr))] gap-3 md:overflow-y-auto">
              {account &&
                !saved &&
                card(null, "Em uso", current?.skin ?? null, current?.slim ?? false)}
              {outfits.map(({ id, name, image, slim }) => card(id, name, image, slim))}
            </ul>
          )}
        </div>
      </div>
    </dialog>
  );
}
