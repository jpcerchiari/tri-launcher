import { LazyMotion, MotionConfig, domAnimation } from "motion/react";
import * as m from "motion/react-m";
import { type ReactNode, useEffect, useLayoutEffect, useRef, useState } from "react";
import { type Theme, backgroundOf, saveTheme, seenNews } from "./api";
import { Backdrop } from "./Scene";
import { biomeFor, biomes, sections } from "./scene";
import { TitleBar } from "./TitleBar";
import {
  bedrockIcon,
  configIcon,
  friendsIcon,
  galleryIcon,
  instancesIcon,
  modsIcon,
  preferencesIcon,
} from "./icons";
import { BedrockPage } from "./pages/Bedrock";
import { Explore } from "./pages/Explore";
import { Friends } from "./pages/Friends";
import { Gallery } from "./pages/Gallery";
import { GameConfigPage } from "./pages/GameConfig";
import { InstanceDetail } from "./pages/InstanceDetail";
import { Instances, byRecent } from "./pages/Instances";
import { Preferences } from "./pages/Preferences";
import { News, newsSince } from "./News";
import { Button } from "./ui";
import { useLauncher } from "./useLauncher";

const pages = [
  { id: "instances", label: "Instâncias", short: "Jogar", icon: instancesIcon },
  { id: "mods", label: "Mods e modpacks", short: "Mods", icon: modsIcon },
  { id: "gallery", label: "Capturas de tela", short: "Capturas", icon: galleryIcon },
  { id: "config", label: "Configuração universal", short: "Config.", icon: configIcon },
  { id: "bedrock", label: "Bedrock", short: "Bedrock", icon: bedrockIcon },
  { id: "friends", label: "Amigos", short: "Amigos", icon: friendsIcon },
  { id: "preferences", label: "Preferências", short: "Preferências", icon: preferencesIcon },
] as const;

type PageId = (typeof pages)[number]["id"];

// O Rust define o atributo antes de a página carregar.
const initialTheme = () => (document.documentElement.dataset.theme as Theme) ?? "system";

export function App() {
  const [page, setPage] = useState<PageId>("instances");
  const [theme, setTheme] = useState<Theme>(initialTheme);
  // Instância escolhida para receber mods; sem ela, a busca é de modpacks.
  const [targetId, setTargetId] = useState<string | null>(null);
  const main = useRef<HTMLElement>(null);
  const shade = useRef<HTMLDivElement>(null);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [openId, setOpenId] = useState<string | null>(null);
  const { data, progress, error, dismissError, run, sound } = useLauncher();
  const openInstance = data?.instances.find(({ id }) => id === openId);

  // Ctrl+1 a Ctrl+7 trocam de seção, Ctrl+F busca mods e Esc volta à lista.
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.defaultPrevented || document.querySelector("dialog[open]")) return;
      const target = event.ctrlKey
        ? event.key === "f"
          ? "mods"
          : pages[Number(event.key) - 1]?.id
        : undefined;
      if (target) {
        event.preventDefault();
        setPage(target);
        setOpenId(null);
        // O próximo Tab entra na página, não na moldura da janela.
        main.current?.focus();
        if (event.key === "f") document.querySelector<HTMLElement>("[type=search]")?.focus();
      } else if (event.key === "Escape" && !(event.target instanceof HTMLInputElement)) {
        setOpenId(null);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const selected =
    data?.instances.find(({ id }) => id === selectedId) ??
    // Um atalho abre o jogo antes de haver algo selecionado.
    data?.instances.find(({ id }) => data.status[id]) ??
    byRecent(data?.instances ?? [])[0];
  const home = page === "instances" && !openInstance;
  /** Páginas em que a paisagem ocupa a janela toda. */
  const scenic = home || page === "friends";
  const shown = openInstance ?? selected;
  const biome = page !== "instances" ? sections[page] : shown ? biomeFor(shown) : "floresta";
  useEffect(() => {
    document.documentElement.style.setProperty("--accent", biomes[biome].accent);
  }, [biome]);

  // Cada página abre no topo; a mesma área rola todas.
  useLayoutEffect(() => {
    if (main.current) main.current.scrollTop = 0;
    // O que tinha o foco pode ter saído com a página anterior.
    if (document.activeElement === document.body) main.current?.focus();
  }, [page, openInstance?.id]);

  const changeTheme = (next: Theme) => {
    document.documentElement.dataset.theme = next;
    setTheme(next);
    void run(saveTheme(next));
  };

  const content = (): ReactNode => {
    if (!data) return null;
    switch (page) {
      case "instances":
        return openInstance ? (
          <InstanceDetail
            instance={openInstance}
            data={data}
            progress={progress[openInstance.id]}
            run={run}
            onOpen={setOpenId}
            onExplore={() => {
              setTargetId(openInstance.id);
              setPage("mods");
              setOpenId(null);
            }}
          />
        ) : (
          <Instances
            data={data}
            progress={progress}
            run={run}
            selected={selected}
            onSelect={setSelectedId}
            onScroll={(amount) => {
              if (shade.current) shade.current.style.opacity = String(amount);
            }}
            onOpen={setOpenId}
            onExplore={() => {
              setTargetId(null);
              setPage("mods");
            }}
          />
        );
      case "mods":
        return (
          <Explore
            data={data}
            progress={progress}
            run={run}
            sound={sound}
            targetId={targetId}
            onTarget={setTargetId}
            onOpen={(id) => {
              setPage("instances");
              setOpenId(id);
            }}
          />
        );
      case "gallery":
        return <Gallery data={data} run={run} />;
      case "config":
        return (
          <GameConfigPage initial={data.config} totalMemoryMb={data.total_memory_mb} run={run} />
        );
      case "friends":
        return <Friends data={data} run={run} progress={progress["@friend"]} />;
      case "bedrock":
        return <BedrockPage data={data} progress={progress["@bedrock"]} run={run} />;
      case "preferences":
        return <Preferences data={data} run={run} theme={theme} onTheme={changeTheme} />;
    }
  };

  return (
    <LazyMotion features={domAnimation} strict>
      <MotionConfig reducedMotion="user">
        <div className="relative flex h-full flex-col">
          {scenic && data && (
            <div className="absolute inset-0 overflow-hidden">
              <Backdrop
                biome={biome}
                seed={home ? (selected?.id ?? "tri") : "amigos"}
                image={home && selected ? backgroundOf(selected) : undefined}
                tile={26}
              />
              <div className="absolute inset-0 bg-linear-to-t from-[#07090c] via-[#07090c]/35 via-40% to-transparent" />
              <div className="absolute inset-0 bg-linear-to-r from-[#07090c]/65 to-transparent to-55%" />
              {/* Escurece a paisagem conforme a lista sobe por cima dela. */}
              <div
                ref={shade}
                className="absolute inset-0 bg-[#07090c]/85"
                style={{ opacity: 0 }}
              />
            </div>
          )}
          {data &&
            Object.keys(data.status).length === 0 &&
            newsSince(data.seen_version, data.version).length > 0 && (
              <News
                since={data.seen_version}
                until={data.version}
                onClose={() => void run(seenNews())}
              />
            )}
          <TitleBar data={data} run={run} />
          <div className="relative flex min-h-0 flex-1">
            <nav
              aria-label="Seções"
              className="on-dark flex w-19 shrink-0 flex-col gap-1 overflow-y-auto px-2 [scrollbar-width:none] pt-2 pb-3"
            >
              {pages.map(({ id, label, short, icon }) => (
                <button
                  key={id}
                  type="button"
                  title={label}
                  aria-label={label}
                  aria-current={page === id ? "page" : undefined}
                  onClick={() => {
                    setPage(id);
                    setOpenId(null);
                  }}
                  className="relative flex h-14 shrink-0 flex-col items-center justify-center gap-1 rounded-lg text-[11px] font-medium text-white/65 transition-colors last:mt-auto hover:bg-white/10 hover:text-white aria-[current]:text-accent"
                >
                  {page === id && (
                    <m.span
                      layout={false}
                      className="absolute top-3 bottom-3 -left-2 w-[3px] rounded-r bg-accent"
                      initial={{ scaleY: 0 }}
                      animate={{ scaleY: 1 }}
                    />
                  )}
                  {icon}
                  {short}
                </button>
              ))}
            </nav>
            <main
              tabIndex={-1}
              ref={main}
              className={`relative min-w-0 flex-1 outline-none ${scenic ? "px-8" : "overflow-y-auto rounded-tl-xl bg-panel p-8"}`}
            >
              <m.div
                key={`${page} ${openInstance?.id ?? ""}`}
                className="h-full"
                initial={{ opacity: 0, y: 8 }}
                animate={{ opacity: 1, y: 0 }}
                transition={{ type: "spring", stiffness: 480, damping: 38 }}
              >
                {content()}
              </m.div>
              {error && (
                <div
                  role="alert"
                  className="fixed right-4 bottom-4 flex max-w-md items-center gap-3 rounded-lg border border-line bg-card p-3 text-[13px] text-text shadow-2xl"
                >
                  <span className="min-w-0 break-words">{error}</span>
                  <Button onClick={dismissError}>Fechar</Button>
                </div>
              )}
            </main>
          </div>
        </div>
      </MotionConfig>
    </LazyMotion>
  );
}
