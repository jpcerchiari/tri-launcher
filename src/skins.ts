import { useEffect, useState } from "react";
import { type Skin, readSkin } from "./api";

const REFRESH_MS = 5 * 60_000;
const none: Skin = { skin: null, cape: null, slim: false };
const recent = new Map<string, { skin: Skin; at: number }>();

/** Primeiro a skin guardada, depois a atual. `null` enquanto carrega. */
export function useSkin(uuid: string | null) {
  const [loaded, setLoaded] = useState<{ uuid: string; skin: Skin } | null>(null);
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
  }, [uuid]);
  return loaded?.uuid === uuid ? loaded.skin : null;
}
