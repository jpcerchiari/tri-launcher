import { LazyMotion, MotionConfig, domAnimation } from "motion/react";
import * as m from "motion/react-m";
import { type ReactNode, useEffect, useState } from "react";
import { type Theme, bootstrap, saveTheme } from "./api";
import { TitleBar } from "./TitleBar";
import { bedrockIcon, configIcon, instancesIcon, modsIcon, preferencesIcon } from "./icons";
import { Placeholder } from "./pages/Placeholder";
import { Preferences } from "./pages/Preferences";

const pages = [
  { id: "instances", label: "Instâncias", icon: instancesIcon },
  { id: "mods", label: "Mods e modpacks", icon: modsIcon },
  { id: "config", label: "Config universal", icon: configIcon },
  { id: "bedrock", label: "Bedrock", icon: bedrockIcon },
  { id: "preferences", label: "Preferências", icon: preferencesIcon },
] as const;

type PageId = (typeof pages)[number]["id"];

// O Rust define o atributo antes de a página carregar.
const initialTheme = () => (document.documentElement.dataset.theme as Theme) ?? "system";

export function App() {
  const [page, setPage] = useState<PageId>("instances");
  const [theme, setTheme] = useState<Theme>(initialTheme);
  const [themeError, setThemeError] = useState<string | null>(null);
  const [tiling, setTiling] = useState(true);

  useEffect(() => {
    bootstrap().then((data) => setTiling(data.tiling), console.error);
  }, []);

  const changeTheme = (next: Theme) => {
    document.documentElement.dataset.theme = next;
    setTheme(next);
    saveTheme(next).then(
      () => setThemeError(null),
      (error) => setThemeError(String(error)),
    );
  };

  const content: Record<PageId, ReactNode> = {
    instances: (
      <Placeholder
        title="Nenhuma instância"
        text="Aqui vão ficar suas instalações do Java Edition, cada uma com sua versão e seus mods. Ainda em construção."
      />
    ),
    mods: (
      <Placeholder
        title="Mods e modpacks"
        text="Aqui você vai buscar e instalar conteúdo do Modrinth. Ainda em construção."
      />
    ),
    config: (
      <Placeholder
        title="Config universal"
        text="Aqui você vai definir teclas, vídeo e áudio para todas as instâncias novas. Ainda em construção."
      />
    ),
    bedrock: (
      <Placeholder
        title="Bedrock"
        text="Aqui você vai instalar e abrir o Bedrock. Ainda em construção."
      />
    ),
    preferences: <Preferences theme={theme} error={themeError} onTheme={changeTheme} />,
  };

  return (
    <LazyMotion features={domAnimation} strict>
      <MotionConfig reducedMotion="user">
        <div className="flex h-full flex-col">
          <TitleBar tiling={tiling} />
          <div className="flex min-h-0 flex-1">
            <nav
              aria-label="Seções"
              className="flex w-13 shrink-0 flex-col gap-0.5 px-2 pt-1 pb-2 sm:w-52"
            >
              {pages.map(({ id, label, icon }) => (
                <button
                  key={id}
                  type="button"
                  title={label}
                  aria-label={label}
                  aria-current={page === id ? "page" : undefined}
                  onClick={() => setPage(id)}
                  className="flex h-8 items-center gap-2.5 rounded-md px-2.5 text-[13px] text-muted transition-colors last:mt-auto hover:bg-hover hover:text-text aria-[current]:bg-hover aria-[current]:text-text"
                >
                  {icon}
                  <span className="hidden truncate sm:inline">{label}</span>
                </button>
              ))}
            </nav>
            <main className="min-w-0 flex-1 overflow-y-auto rounded-tl-xl border-t border-l border-line bg-panel p-6">
              <m.div
                key={page}
                className="h-full"
                initial={{ opacity: 0, y: 6 }}
                animate={{ opacity: 1, y: 0 }}
                transition={{ type: "spring", stiffness: 520, damping: 40 }}
              >
                {content[page]}
              </m.div>
            </main>
          </div>
        </div>
      </MotionConfig>
    </LazyMotion>
  );
}
