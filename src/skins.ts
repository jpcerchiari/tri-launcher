import { useEffect, useState } from "react";
import { type Skin, readSkin } from "./api";

const REFRESH_MS = 5 * 60_000;
const none: Skin = { skin: null, cape: null, slim: false, id: null };
const recent = new Map<string, { skin: Skin; at: number }>();

/** Mostra na hora uma skin recém-aplicada em toda a interface. */
export function wore(uuid: string, change: Pick<Skin, "skin" | "slim" | "id">) {
  const cape = recent.get(uuid)?.skin.cape ?? null;
  recent.set(uuid, { skin: { cape, ...change }, at: Date.now() });
  window.dispatchEvent(new Event("skin"));
}

/** Primeiro a skin guardada, depois a atual. `null` enquanto carrega. */
export function useSkin(uuid: string | null) {
  const [loaded, setLoaded] = useState<{ uuid: string; skin: Skin } | null>(null);
  const [turn, setTurn] = useState(0);
  useEffect(() => {
    const again = () => setTurn((value) => value + 1);
    window.addEventListener("skin", again);
    return () => window.removeEventListener("skin", again);
  }, []);
  useEffect(() => {
    if (!uuid) return;
    let open = true;
    const show = (skin: Skin) => {
      if (open) setLoaded({ uuid, skin });
    };
    const start = async () => {
      const known = recent.get(uuid);
      let saved = known?.skin ?? null;
      try {
        saved ??= await readSkin(uuid, false);
      } catch {
        // Sem a cópia guardada, resta a busca abaixo.
      }
      if (saved) show(saved);
      if (known && Date.now() - known.at < REFRESH_MS) return;
      try {
        const skin = (await readSkin(uuid, true)) ?? none;
        recent.set(uuid, { skin, at: Date.now() });
        if (JSON.stringify(skin) !== JSON.stringify(saved)) show(skin);
      } catch {
        // Sem internet, fica a skin guardada.
        if (!saved) show(none);
      }
    };
    void start();
    return () => {
      open = false;
    };
  }, [uuid, turn]);
  return loaded?.uuid === uuid ? loaded.skin : null;
}
