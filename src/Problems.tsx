import { useState } from "react";
import { type Fix, type Snapshot, fixProblem } from "./api";
import { Button, Dialog } from "./ui";
import type { Run } from "./useLauncher";

const memory = new Intl.NumberFormat("pt-BR", { maximumFractionDigits: 1 });

function fixLabel(fix: Fix) {
  switch (fix.kind) {
    case "install":
      return `Instalar ${fix.title}`;
    case "remove":
      return `Remover ${fix.title}`;
    case "memory":
      return `Aumentar a memória para ${memory.format(fix.mb / 1024)} GB`;
    case "resetargs":
      return "Restaurar argumentos do Java";
    case "disable":
      return `Desativar ${fix.title}`;
    case "search":
      return "Encontrar o mod com problema";
    case "undo":
      return "Desfazer a última alteração";
  }
}

/** O que derrubou o jogo, com um botão para cada correção possível. */
export function Problems(props: {
  data: Snapshot;
  id: string;
  run: Run;
  onLog?: () => void;
  onSearch?: () => void;
}) {
  const { data, id, run } = props;
  const problems = data.problems[id] ?? [];
  const busy = id in data.status;
  return (
    <>
      <ul className="grid gap-3">
        {problems.map(({ text, fixes }) => (
          <li key={text} className="rounded-lg border border-line bg-card p-4">
            <p className="text-[14px] leading-snug font-medium break-words">{text}</p>
            {fixes.some(({ kind }) => kind === "search") && (
              <p className="mt-2 text-[13px] leading-snug text-muted">
                O jogo abre e fecha sozinho algumas vezes, com menos mods a cada teste. A instância
                e os mundos não mudam.
              </p>
            )}
            {fixes.length > 0 && (
              <div className="mt-3 flex flex-wrap gap-2">
                {fixes.map((fix, order) => (
                  <Button
                    key={fixLabel(fix)}
                    variant={order === 0 ? "primary" : "plain"}
                    disabled={busy}
                    className="max-w-full"
                    onClick={() => {
                      void run(fixProblem(id, fix));
                      if (fix.kind === "search") props.onSearch?.();
                    }}
                  >
                    <span className="block truncate">{fixLabel(fix)}</span>
                  </Button>
                ))}
              </div>
            )}
          </li>
        ))}
      </ul>
      {props.onLog && (
        <button
          type="button"
          onClick={props.onLog}
          className="mt-3 rounded text-[13px] text-muted underline underline-offset-2 hover:text-text"
        >
          Ver log
        </button>
      )}
    </>
  );
}

/** Erro da última partida na página inicial, que abre as correções. */
export function CrashNotice(props: {
  data: Snapshot;
  id: string;
  run: Run;
  onOpen: (id: string) => void;
}) {
  const { data, id } = props;
  const [open, setOpen] = useState(false);
  const problems = data.problems[id] ?? [];
  const count = problems.length;
  const error = problems[0]?.text ?? data.errors[id];
  if (!error || (data.status[id] && !open)) return null;
  return (
    <div className="mt-3 flex max-w-xl flex-wrap items-center gap-3">
      <p role="alert" className="text-[14px] font-medium text-[#ff9aa0]">
        {error}
        {count > 1 &&
          ` Mais ${count - 1} ${count === 2 ? "problema encontrado" : "problemas encontrados"}.`}
      </p>
      {count > 0 && (
        <Button variant="glass" onClick={() => setOpen(true)}>
          Ver soluções
        </Button>
      )}
      {open && count > 0 && (
        <Dialog title="Falha ao iniciar o jogo" onClose={() => setOpen(false)}>
          <Problems
            data={data}
            id={id}
            run={props.run}
            onLog={() => props.onOpen(id)}
            // O andamento e o botão de cancelar ficam atrás do diálogo.
            onSearch={() => setOpen(false)}
          />
          <div className="mt-5 flex justify-end">
            <Button onClick={() => setOpen(false)}>Fechar</Button>
          </div>
        </Dialog>
      )}
    </div>
  );
}
