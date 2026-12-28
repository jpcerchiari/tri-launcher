import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useState } from "react";
import { type Progress, type Snapshot, snapshot } from "./api";

/** Estado do launcher. O Rust é a fonte: a cada mudança, lemos tudo de novo. */
export function useLauncher() {
  const [data, setData] = useState<Snapshot | null>(null);
  const [progress, setProgress] = useState<Record<string, Progress>>({});
  const [error, setError] = useState<string | null>(null);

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
      listen<{ id: string }>("game", ({ payload }) =>
        setProgress(({ [payload.id]: _, ...rest }) => rest),
      ),
    ];
    return () => {
      for (const listener of listeners) void listener.then((stop) => stop());
    };
  }, [reload]);

  /** Executa uma ação e mostra a mensagem se ela falhar. */
  const run = useCallback(async <T,>(action: Promise<T>): Promise<T | undefined> => {
    try {
      const result = await action;
      setError(null);
      return result;
    } catch (e) {
      setError(String(e));
      return undefined;
    }
  }, []);

  return { data, progress, error, dismissError: () => setError(null), run };
}

export type Run = ReturnType<typeof useLauncher>["run"];
