import text from "../NOVIDADES.md?raw";
import { sections } from "./scene";
import { Dialog, DoneButton } from "./ui";

interface Release {
  version: string;
  items: { title: string; detail: string }[];
}

const releases: Release[] = text
  .split(/^## /m)
  .slice(1)
  .map((block) => ({
    version: block.split("\n", 1)[0].trim(),
    items: [...block.matchAll(/^- \*\*(.+?):\*\* (.+)$/gm)].map(([, title, detail]) => ({
      title,
      detail: detail[0].toUpperCase() + detail.slice(1),
    })),
  }));

const order = (a: string, b: string) => a.localeCompare(b, "en", { numeric: true });

/** Versões depois de `since` e até `until`, da mais nova para a mais antiga. */
export function newsSince(since: string | null, until: string) {
  if (!since) return [];
  return releases.filter(({ version }) => order(version, since) > 0 && order(version, until) <= 0);
}

/** O que mudou no launcher. Sem `since`, mostra todas as versões. */
export function News(props: { since?: string | null; until?: string; onClose: () => void }) {
  const shown = props.until ? newsSince(props.since ?? null, props.until) : releases;
  const single = shown.length === 1;
  return (
    <Dialog
      title={single ? `Novidades da versão ${shown[0].version}` : "Novidades"}
      biome={sections.preferences}
      onClose={props.onClose}
    >
      <div tabIndex={0} className="-mx-2 mb-5 grid max-h-[50vh] gap-6 overflow-y-auto px-2">
        {shown.map(({ version, items }) => (
          <section key={version}>
            {!single && <h3 className="mb-2 text-[15px]">Versão {version}</h3>}
            <ul className="grid gap-3">
              {items.map(({ title, detail }) => (
                <li key={title} className="border-l-2 border-accent pl-3 text-[13px]">
                  <strong className="block text-[14px]">{title}</strong>
                  <span className="text-muted">{detail}</span>
                </li>
              ))}
            </ul>
          </section>
        ))}
      </div>
      <DoneButton onClick={props.onClose}>{props.until ? "Continuar" : "Fechar"}</DoneButton>
    </Dialog>
  );
}
