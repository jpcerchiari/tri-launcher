import { useReducedMotion } from "motion/react";
import { type PointerEvent, useEffect, useRef, useState } from "react";
import { type Skin, type Snapshot, readSkin } from "./api";
import { AccountsDialog } from "./pages/Accounts";
import {
  type Model,
  type Pose,
  createModel,
  drawPlayer,
  headOffset,
  mysteryModel,
  plainModel,
} from "./player";
import { Button } from "./ui";
import type { Run } from "./useLauncher";

/** Altura do canvas em pixels da skin; o boneco tem 32. */
const HEIGHT = 37;
const REFRESH_MS = 5 * 60_000;
const recent = new Map<string, { skin: Skin; at: number }>();
const clamp = (value: number, limit: number) => Math.max(-limit, Math.min(limit, value));

async function load(url: string) {
  const image = new Image();
  image.src = url;
  await image.decode();
  return image;
}

async function modelOf({ skin, cape, slim }: Skin) {
  if (!skin) return plainModel();
  return createModel(await load(skin), cape ? await load(cape) : null, slim);
}

/** Primeiro a skin guardada, depois a atual. */
function useModel(uuid: string | null) {
  const [loaded, setLoaded] = useState<{ uuid: string | null; model: Model } | null>(null);
  useEffect(() => {
    if (typeof ResizeObserver === "undefined") return;
    let open = true;
    const show = async (skin: Skin) => {
      const model = await modelOf(skin);
      if (open) setLoaded({ uuid, model });
    };
    const start = async () => {
      if (!uuid) return setLoaded({ uuid, model: mysteryModel() });
      const known = recent.get(uuid);
      const saved = known?.skin ?? (await readSkin(uuid, false).catch(() => null));
      if (saved) await show(saved).catch(() => {});
      if (known && Date.now() - known.at < REFRESH_MS) return;
      try {
        const skin = await readSkin(uuid, true);
        recent.set(uuid, {
          skin: skin ?? saved ?? { skin: null, cape: null, slim: false },
          at: Date.now(),
        });
        if (skin && JSON.stringify(skin) !== JSON.stringify(saved)) await show(skin);
      } catch {
        // Sem internet, fica a skin guardada.
        if (!saved && open) setLoaded({ uuid, model: plainModel() });
      }
    };
    void start();
    return () => {
      open = false;
    };
  }, [uuid]);
  return loaded?.uuid === uuid ? loaded.model : null;
}

/** Desenha o boneco; a cabeça segue o ponteiro e arrastar o gira. */
function usePlayer(model: Model | null) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const still = useReducedMotion();
  const pose = useRef<Pose>({ yaw: -0.42, pitch: 0.1, headYaw: 0, headPitch: 0 });
  const goal = useRef<Pose>({ ...pose.current });
  const pointer = useRef<{ x: number; y: number } | null>(null);
  const wake = useRef(() => {});

  useEffect(() => {
    const element = canvas.current;
    const context = model && element?.getContext("2d");
    if (!element || !context || !model) return;
    let frame = 0;
    const scale = () => element.clientHeight / HEIGHT;

    const aim = () => {
      const target = goal.current;
      if (pointer.current) {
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

  const rotate = (dx: number, dy: number) => {
    goal.current.yaw += dx * 0.011;
    goal.current.pitch = clamp(goal.current.pitch + dy * 0.008, 0.6);
    wake.current();
  };
  return { canvas, rotate };
}

/** Boneco da conta ativa, com a entrada para login e troca de conta. */
export function Player({ data, run }: { data: Snapshot; run: Run }) {
  const { accounts, active } = data.accounts;
  const account = accounts.find(({ uuid }) => uuid === active);
  const { canvas, rotate } = usePlayer(useModel(account?.uuid ?? null));
  const [choosing, setChoosing] = useState(false);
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
    <div className="flex flex-col items-start md:items-center md:justify-end md:self-stretch">
      <button
        type="button"
        aria-label={account ? `Skin de ${account.username}` : "Entrar com sua conta"}
        className="relative hidden min-h-0 w-64 flex-1 md:max-h-[32rem] cursor-grab touch-none rounded-lg active:cursor-grabbing md:block"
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
          if (!dragged.current) setChoosing(true);
        }}
      >
        <canvas ref={canvas} aria-hidden="true" className="absolute inset-0 size-full" />
      </button>
      <Button variant="glass" className="max-w-64" onClick={() => setChoosing(true)}>
        <span className="truncate">{account ? account.username : "Entrar"}</span>
        {account && <span className="font-medium text-white/65">Trocar</span>}
      </Button>
      {choosing && <AccountsDialog data={data} run={run} onClose={() => setChoosing(false)} />}
    </div>
  );
}
