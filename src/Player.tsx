import { useReducedMotion } from "motion/react";
import { type PointerEvent, useEffect, useRef, useState } from "react";
import { type Skin, type Snapshot } from "./api";
import { Wardrobe } from "./Wardrobe";
import { AccountsDialog } from "./pages/Accounts";
import { playTime } from "./time";
import {
  type Model,
  type Pose,
  createModel,
  drawPlayer,
  headOffset,
  mysteryModel,
  plainModel,
} from "./player";
import { useSkin } from "./skins";
import { Button } from "./ui";
import type { Run } from "./useLauncher";

/** Altura do canvas em pixels da skin; o boneco tem 32. */
export const HEIGHT = 37;
const clamp = (value: number, limit: number) => Math.max(-limit, Math.min(limit, value));

async function load(url: string) {
  const image = new Image();
  image.src = url;
  await image.decode();
  return image;
}

export async function modelOf({ skin, cape, slim }: Omit<Skin, "id">) {
  const back = cape ? await load(cape) : null;
  return skin ? createModel(await load(skin), back, slim) : plainModel(back);
}

export function useModel(uuid: string | null) {
  const skin = useSkin(uuid);
  const [loaded, setLoaded] = useState<{ uuid: string | null; model: Model } | null>(null);
  useEffect(() => {
    if (typeof ResizeObserver === "undefined") return;
    if (!uuid) return setLoaded({ uuid, model: mysteryModel() });
    if (!skin) return;
    let open = true;
    modelOf(skin)
      .catch(() => plainModel())
      .then((model) => open && setLoaded({ uuid, model }));
    return () => {
      open = false;
    };
  }, [uuid, skin]);
  return loaded?.uuid === uuid ? loaded.model : null;
}

const FRONT = -0.42;
/** De costas, para mostrar a capa. */
export const BACK = Math.PI - 0.42;

/** Desenha o boneco; a cabeça segue o ponteiro e arrastar o gira. */
function usePlayer(model: Model | null, back: boolean) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const still = useReducedMotion();
  const pose = useRef<Pose>({ yaw: FRONT, pitch: 0.1, headYaw: 0, headPitch: 0 });
  const goal = useRef<Pose>({ ...pose.current });
  const pointer = useRef<{ x: number; y: number } | null>(null);
  /** De costas, a cabeça fica parada. */
  const away = useRef(back);
  const wake = useRef(() => {});

  useEffect(() => {
    const element = canvas.current;
    const context = model && element?.getContext("2d");
    if (!element || !context || !model) return;
    let frame = 0;
    const scale = () => element.clientHeight / HEIGHT;

    const aim = () => {
      const target = goal.current;
      if (away.current) {
        target.headYaw = 0;
        target.headPitch = 0;
      } else if (pointer.current) {
        const area = element.getBoundingClientRect();
        const head = headOffset(pose.current, scale());
        const dx = pointer.current.x - (area.left + area.width / 2 + head.x);
        const dy = pointer.current.y - (area.top + area.height / 2 + head.y);
        const turn = Math.atan(dx / 380) - target.yaw;
        target.headYaw = clamp(Math.atan2(Math.sin(turn), Math.cos(turn)), 1.15);
        target.headPitch = clamp(Math.atan(dy / 400), 0.7);
      }
    };
    const draw = () => {
      frame = 0;
      const { clientWidth: width, clientHeight: height } = element;
      if (!width || !height) return;
      aim();
      let moving = false;
      for (const key of ["yaw", "pitch", "headYaw", "headPitch"] as const) {
        const distance = goal.current[key] - pose.current[key];
        const settled = still || Math.abs(distance) < 0.002;
        pose.current[key] += settled ? distance : distance * (key.startsWith("head") ? 0.2 : 0.35);
        moving ||= !settled;
      }
      const ratio = Math.min(2, window.devicePixelRatio);
      const [w, h] = [Math.round(width * ratio), Math.round(height * ratio)];
      if (element.width !== w || element.height !== h) {
        element.width = w;
        element.height = h;
      }
      context.setTransform(ratio, 0, 0, ratio, 0, 0);
      drawPlayer(context, width, height, scale(), model, pose.current);
      // Só há quadros enquanto algo se move.
      if (moving) schedule();
    };
    const schedule = () => {
      frame ||= requestAnimationFrame(draw);
    };
    const follow = (event: globalThis.PointerEvent) => {
      pointer.current = { x: event.clientX, y: event.clientY };
      schedule();
    };
    const forget = () => {
      pointer.current = null;
      goal.current.headYaw = 0;
      goal.current.headPitch = 0;
      schedule();
    };
    wake.current = schedule;
    const observer = new ResizeObserver(schedule);
    observer.observe(element);
    window.addEventListener("pointermove", follow);
    document.documentElement.addEventListener("pointerleave", forget);
    return () => {
      cancelAnimationFrame(frame);
      observer.disconnect();
      window.removeEventListener("pointermove", follow);
      document.documentElement.removeEventListener("pointerleave", forget);
    };
  }, [model, still]);

  useEffect(() => {
    away.current = back;
    goal.current.yaw = back ? BACK : FRONT;
    wake.current();
  }, [back]);

  const rotate = (dx: number, dy: number) => {
    goal.current.yaw += dx * 0.011;
    goal.current.pitch = clamp(goal.current.pitch + dy * 0.008, 0.6);
    wake.current();
  };
  return { canvas, rotate };
}

export interface Look {
  skin: string | null;
  cape: string | null;
  slim: boolean;
}

/** Boneco com a aparência pedida; sem ela, o misterioso. */
export function useLook(look: Look | null) {
  const [model, setModel] = useState<Model | null>(null);
  const { skin = null, cape = null, slim = false } = look ?? {};
  const known = look !== null;
  useEffect(() => {
    if (typeof ResizeObserver === "undefined") return;
    let open = true;
    const next = known ? modelOf({ skin, cape, slim }) : Promise.resolve(mysteryModel());
    next.then(
      (value) => open && setModel(value),
      () => {},
    );
    return () => {
      open = false;
    };
  }, [known, skin, cape, slim]);
  return model;
}

/** Retrato parado, desenhado só quando muda. */
export function Portrait({ look, back }: { look: Look | null; back?: boolean }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const model = useLook(look);
  useEffect(() => {
    const context = canvas.current?.getContext("2d");
    if (!model || !context) return;
    const { width, height } = context.canvas;
    const pose = { yaw: back ? BACK : FRONT, pitch: 0.1, headYaw: 0, headPitch: 0 };
    drawPlayer(context, width, height, height / HEIGHT, model, pose);
  }, [model, back]);
  return <canvas ref={canvas} width={200} height={280} aria-hidden="true" className="h-35 w-25" />;
}

/** Boneco que gira ao arrastar. Um clique sem arrastar chama `onClick`. */
export function Stage(props: {
  model: Model | null;
  label: string;
  back?: boolean;
  className?: string;
  onClick?: () => void;
}) {
  const { canvas, rotate } = usePlayer(props.model, props.back ?? false);
  const drag = useRef<{ x: number; y: number; far: boolean } | null>(null);
  const dragged = useRef(false);

  const move = (event: PointerEvent) => {
    const last = drag.current;
    if (!last) return;
    const [dx, dy] = [event.clientX - last.x, event.clientY - last.y];
    // Um clique trêmulo ainda é um clique.
    if (!last.far && Math.hypot(dx, dy) < 5) return;
    drag.current = { x: event.clientX, y: event.clientY, far: true };
    dragged.current = true;
    rotate(dx, dy);
  };

  return (
    <button
      type="button"
      aria-label={props.label}
      className={`relative min-h-0 cursor-grab touch-none rounded-lg active:cursor-grabbing ${props.className}`}
      onPointerDown={(event) => {
        if (event.button !== 0) return;
        event.currentTarget.setPointerCapture(event.pointerId);
        drag.current = { x: event.clientX, y: event.clientY, far: false };
        dragged.current = false;
      }}
      onPointerMove={move}
      onPointerUp={() => {
        drag.current = null;
      }}
      onPointerCancel={() => {
        drag.current = null;
      }}
      onKeyDown={(event) => {
        const step = { ArrowLeft: -30, ArrowRight: 30 }[event.key];
        if (step) rotate(step, 0);
        dragged.current = false;
      }}
      onClick={() => {
        if (!dragged.current) props.onClick?.();
      }}
    >
      <canvas ref={canvas} aria-hidden="true" className="absolute inset-0 size-full" />
    </button>
  );
}

/** Boneco da conta ativa, com a entrada para login, contas e skins. */
export function Player({ data, run }: { data: Snapshot; run: Run }) {
  const { accounts, active } = data.accounts;
  const account = accounts.find(({ uuid }) => uuid === active);
  const model = useModel(account?.uuid ?? null);
  const total = data.instances.reduce((sum, { played }) => sum + played, 0);
  const [open, setOpen] = useState<"accounts" | "wardrobe" | null>(null);
  const close = () => setOpen(null);

  return (
    <div className="flex flex-col items-start md:items-center md:justify-end md:self-stretch">
      <Stage
        model={model}
        label={account ? `Alterar a skin de ${account.username}` : "Entrar com uma conta Microsoft"}
        className="hidden w-64 flex-1 md:block md:max-h-[32rem]"
        onClick={() => setOpen(account ? "wardrobe" : "accounts")}
      />
      <div className="flex max-w-64 gap-2">
        <Button variant="glass" className="min-w-0 shrink" onClick={() => setOpen("accounts")}>
          <span className="truncate">{account ? account.username : "Entrar"}</span>
        </Button>
        <Button variant="glass" onClick={() => setOpen("wardrobe")}>
          Skins
        </Button>
      </div>
      {data.instances.length > 1 && total >= 60 && (
        <p className="mt-2 text-xs font-medium text-white/80 tabular-nums">
          {playTime(total)} jogadas
        </p>
      )}
      {open === "accounts" && <AccountsDialog data={data} run={run} onClose={close} />}
      {open === "wardrobe" && <Wardrobe account={account} onClose={close} />}
    </div>
  );
}
