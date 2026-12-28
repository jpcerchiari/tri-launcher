import { useState } from "react";
import {
  type ContentUpdate,
  type Details,
  type Instance,
  type Progress,
  backgroundOf,
  updateContent,
} from "./api";
import { plainText } from "./markdown";
import { Scene } from "./Scene";
import { biomeFor } from "./scene";
import { Button, Studio } from "./ui";

/** Texto do botão enquanto os arquivos chegam. */
export function working(progress: Progress | undefined, label: string) {
  return progress && progress.done < progress.total
    ? `${progress.done} de ${progress.total}`
    : label;
}

export function Updates(props: {
  instance: Instance;
  updates: ContentUpdate[];
  details: Record<string, Details>;
  progress?: Progress;
  onClose: () => void;
  onDone: (changed: number) => void;
}) {
  const { instance, updates, details } = props;
  // Trocar de Minecraft afeta os mundos: só entra se a pessoa marcar.
  const changesGame = ({ minecraft }: ContentUpdate) =>
    minecraft !== null && minecraft !== instance.version;
  const [chosen, setChosen] = useState(
    () => new Set(updates.filter((one) => !changesGame(one)).map(({ version }) => version)),
  );
  const [open, setOpen] = useState<string | null>(updates[0]?.version ?? null);
  const [busy, setBusy] = useState(false);
  const [failure, setFailure] = useState<string | null>(null);
  const background = backgroundOf(instance);
  const count = chosen.size;

  const apply = () => {
    setBusy(true);
    setFailure(null);
    updateContent(instance.id, [...chosen]).then(props.onDone, (e) => {
      setFailure(String(e));
      setBusy(false);
    });
  };

  return (
    <Studio
      label="Atualizações"
      onClose={props.onClose}
      header={<h1 className="text-3xl">Atualizações</h1>}
      side={
        <>
          <div className="relative flex min-h-56 w-full flex-1 flex-col justify-end overflow-hidden rounded-xl p-4">
            {background ? (
              <img src={background} alt="" className="absolute inset-0 size-full object-cover" />
            ) : (
              <Scene biome={biomeFor(instance)} seed={instance.id} tile={20} />
            )}
            <div className="absolute inset-0 bg-linear-to-t from-[#0b0e13] to-transparent to-70%" />
            <p className="display relative text-6xl tabular-nums">{count}</p>
            <p className="relative text-[13px] text-white/80">
              {`${count === 1 ? "atualização selecionada" : "atualizações selecionadas"} para ${instance.name}`}
            </p>
          </div>
          {failure && (
            <p role="alert" className="w-full text-[13px] text-danger">
              {failure}
            </p>
          )}
          <Button
            variant="primary"
            className="display h-12 w-full text-[15px] tabular-nums"
            disabled={busy || count === 0}
            onClick={apply}
          >
            {busy ? working(props.progress, "Atualizando…") : "Atualizar"}
          </Button>
          <p className="text-center text-xs text-balance text-muted">
            Se o jogo não abrir, as versões anteriores são restauradas automaticamente.
          </p>
        </>
      }
    >
      <ul className="grid min-h-0 flex-1 content-start gap-2.5 md:-mr-3 md:overflow-y-auto md:pr-3">
        {updates.map((update) => {
          const { version, sha1, minecraft } = update;
          const known = sha1 ? details[sha1] : undefined;
          const title = known?.title ?? update.title;
          const marked = chosen.has(version);
          return (
            <li
              key={version}
              className={`rounded-xl border-2 bg-card transition-colors ${marked ? "border-accent" : "border-line"}`}
            >
              <div className="flex items-center gap-3 p-3">
                <button
                  type="button"
                  aria-pressed={marked}
                  aria-label={`Atualizar ${title}`}
                  disabled={busy}
                  onClick={() => {
                    const next = new Set(chosen);
                    if (!next.delete(version)) next.add(version);
                    setChosen(next);
                  }}
                  className="flex min-w-0 flex-1 items-center gap-3 rounded-lg text-left"
                >
                  {known?.icon_url ? (
                    <img
                      src={known.icon_url}
                      alt=""
                      className="size-12 shrink-0 rounded-lg bg-hover object-cover"
                    />
                  ) : (
                    <span
                      aria-hidden="true"
                      className="display grid size-12 shrink-0 place-items-center rounded-lg bg-hover text-xl text-muted"
                    >
                      {title.charAt(0).toUpperCase()}
                    </span>
                  )}
                  <span className="min-w-0 flex-1">
                    <span className="block truncate text-[14px] font-bold">{title}</span>
                    <span className="flex min-w-0 items-center gap-2 text-xs text-muted">
                      <span className="truncate">{update.from}</span>
                      <svg
                        viewBox="0 0 16 16"
                        className="size-3.5 shrink-0"
                        fill="none"
                        stroke="currentColor"
                        strokeWidth="1.8"
                        strokeLinecap="round"
                        strokeLinejoin="round"
                        aria-label="para"
                        role="img"
                      >
                        <path d="M2.5 8h11M9.5 4l4 4-4 4" />
                      </svg>
                      <span className="truncate font-semibold text-text">{update.to}</span>
                    </span>
                  </span>
                </button>
                {update.notes.length > 0 && (
                  <Button
                    aria-expanded={open === version}
                    aria-label={`Novidades de ${title}`}
                    onClick={() => setOpen(open === version ? null : version)}
                  >
                    Novidades
                  </Button>
                )}
              </div>
              {changesGame(update) && (
                <p className="px-3 pb-3 text-[13px] text-pretty">
                  {`Altera o Minecraft de ${instance.version} para ${minecraft}. Mundos abertos na versão nova podem não funcionar na anterior.`}
                </p>
              )}
              {open === version && update.notes.length > 0 && (
                <div className="max-h-72 overflow-y-auto border-t border-line px-4 py-3">
                  {update.notes.map((note) => (
                    <section key={note.version} className="not-last:mb-4">
                      <h2 className="mb-1 text-[13px]">{note.version}</h2>
                      <p className="text-[13px] leading-relaxed break-words whitespace-pre-line text-muted">
                        {plainText(note.text)}
                      </p>
                    </section>
                  ))}
                </div>
              )}
            </li>
          );
        })}
      </ul>
    </Studio>
  );
}
