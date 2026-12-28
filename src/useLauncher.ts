import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useRef, useState } from "react";
import { type Progress, type Snapshot, snapshot } from "./api";
import { playSound } from "./sounds";

/** Estado do launcher. O Rust é a fonte: a cada mudança, lemos tudo de novo. */
export function useLauncher() {
  const [data, setData] = useState<Snapshot | null>(null);
  const [progress, setProgress] = useState<Record<string, Progress>>({});
  const [error, setError] = useState<string | null>(null);

  const sounds = useRef(false);
  sounds.current = data?.sounds ?? false;
  const sound = useCallback((tune: Parameters<typeof playSound>[0]) => {
    if (sounds.current) playSound(tune);
  }, []);

  const reload = useCallback(() => {
    snapshot().then(setData, (e) => setError(String(e)));
  }, []);

  useEffect(() => {
    reload();
    const listeners = [
      listen("changed", reload),
      listen<Progress>("progress", ({ payload }) =>
        setProgress((all) => ({ ...all, [payload.id]: payload })),
      ),
      listen<{ id: string; error: string | null }>("game", ({ payload }) => {
        setProgress(({ [payload.id]: _, ...rest }) => rest);
        if (payload.error) sound("error");
      }),
    ];
    return () => {
      for (const listener of listeners) void listener.then((stop) => stop());
    };
  }, [reload, sound]);

  /** Executa uma ação e mostra a mensagem se ela falhar. */
  const run = useCallback(async <T,>(action: Promise<T>): Promise<T | undefined> => {
    try {
      const result = await action;
      setError(null);
      return result;
    } catch (e) {
      setError(String(e));
      sound("error");
      return undefined;
    }
  }, [sound]);

  return { data, progress, error, dismissError: () => setError(null), run, sound };
}

export type Run = ReturnType<typeof useLauncher>["run"];
