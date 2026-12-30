import { useEffect, useState } from "react";
import { type CodeItem, type CodePreview, type Progress, importCode, readCode } from "./api";
import { loaderNames } from "./names";
import { Scene } from "./Scene";
import { biomeOf, biomes } from "./scene";
import { DirectFiles } from "./SharedPack";
import { Button, Studio, inputClass } from "./ui";
import { working } from "./Updates";

const kinds = { mod: "Mod", modpack: "Modpack", resourcepack: "Resource pack", shader: "Shader" };

function Icon({ item, size }: { item: CodeItem; size: string }) {
  return item.icon_url ? (
    <img
      src={item.icon_url}
      alt=""
      loading="lazy"
      decoding="async"
      className={`${size} shrink-0 rounded-lg bg-hover object-cover`}
    />
  ) : (
    <span
      aria-hidden="true"
      className={`display grid ${size} shrink-0 place-items-center rounded-lg bg-hover text-xl text-muted`}
    >
      {item.title.charAt(0).toUpperCase()}
    </span>
  );
}

/** Mostra o que um código instala e cria a instância. */
export function ImportCode(props: {
  progress?: Progress;
  onClose: () => void;
  onCreated: (id: string) => void;
}) {
  const [code, setCode] = useState("");
  const [preview, setPreview] = useState<CodePreview | null>(null);
  const [failure, setFailure] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const typed = code.trim();
  useEffect(() => {
    setPreview(null);
    setFailure(null);
    if (!typed) return;
    let open = true;
    const timer = setTimeout(() => {
      readCode(typed).then(
        (found) => open && setPreview(found),
        (e) => open && setFailure(String(e)),
      );
    }, 250);
    return () => {
      open = false;
      clearTimeout(timer);
    };
  }, [typed]);

  const install = async () => {
    setBusy(true);
    setFailure(null);
    try {
      const id = await importCode(
        typed,
        biome,
        preview!.direct.map(({ sha1 }) => sha1),
      );
      props.onClose();
      props.onCreated(id);
    } catch (e) {
      setFailure(String(e));
      setBusy(false);
    }
  };

  const seed = preview?.name ?? "codigo";
  const biome = biomeOf(seed);
  const { pack, items = [], missing = 0, direct = [], shared } = preview ?? {};
  return (
    <Studio
      label="Importar código"
      accent={biomes[biome].accent}
      onClose={props.onClose}
      header={<h1 className="text-3xl">Importar código</h1>}
      side={
        <form
          className="flex w-full flex-1 flex-col gap-3"
          onSubmit={(event) => {
            event.preventDefault();
            void install();
          }}
        >
          <div className="relative flex min-h-56 flex-1 flex-col justify-end overflow-hidden rounded-xl p-4">
            <Scene biome={biome} seed={seed} tile={20} />
            <div className="absolute inset-0 bg-linear-to-t from-[#0b0e13] to-transparent to-60%" />
            <p className="display relative line-clamp-3 text-2xl leading-tight break-words">
              {preview?.name ?? "Nova instância"}
            </p>
            {preview && (
              <p className="relative mt-1 text-[13px] text-white/80">
                {`Minecraft ${preview.minecraft}${preview.loader ? `, ${loaderNames[preview.loader]}` : ""}`}
              </p>
            )}
          </div>
          <input
            aria-label="Código"
            autoFocus
            spellCheck={false}
            autoComplete="off"
            placeholder="Cole o código aqui"
            value={code}
            disabled={busy}
            onChange={(e) => setCode(e.target.value)}
            className={`${inputClass} h-11 text-[14px]`}
          />
          {failure && (
            <p role="alert" className="text-[13px] text-danger">
              {failure}
            </p>
          )}
          <Button
            variant="primary"
            type="submit"
            className="display h-12 text-[15px] tabular-nums"
            disabled={!preview || busy}
          >
            {busy
              ? working(props.progress, "Instalando…")
              : direct.length > 0
                ? "Aceitar mods e entrar"
                : shared
                  ? "Entrar"
                  : "Instalar"}
          </Button>
        </form>
      }
    >
      <div className="min-h-0 flex-1 md:-mr-3 md:overflow-y-auto md:pr-3">
        {!preview && (
          <p
            role="status"
            className="rounded-xl border border-line bg-card p-8 text-[13px] text-muted"
          >
            {typed && !failure
              ? "Lendo o código…"
              : "O conteúdo da instância aparece aqui antes da instalação."}
          </p>
        )}
        {shared && (
          <p className="mb-5 rounded-xl border border-accent/40 bg-accent/10 p-4 text-[13px]">
            <strong className="block text-[14px]">Modpack compartilhado</strong>
            As alterações de quem o criou serão instaladas automaticamente. Você ainda pode
            adicionar seus próprios mods. Os participantes não veem seu endereço IP.
          </p>
        )}
        {direct.length > 0 && (
          <section className="mb-6 rounded-xl border border-danger/60 p-4">
            <h2 className="mb-1 text-[15px]">
              {direct.length === 1
                ? "1 mod de fora do Modrinth"
                : `${direct.length} mods de fora do Modrinth`}
            </h2>
            <DirectFiles files={direct} />
          </section>
        )}
        {pack && (
          <section className="mb-7">
            <h2 className="mb-3 text-[17px]">Modpack</h2>
            <div className="flex items-center gap-4 rounded-xl border border-line bg-card p-4">
              <Icon item={pack} size="size-16" />
              <div className="min-w-0">
                <p className="display truncate text-xl">{pack.title}</p>
                <p className="truncate text-[13px] text-muted">Versão {pack.version_number}</p>
              </div>
            </div>
          </section>
        )}
        {missing > 0 && (
          <p className="mb-4 text-[13px] text-danger">
            {missing === 1
              ? "1 item não está mais disponível no Modrinth e não será instalado."
              : `${missing} itens não estão mais disponíveis no Modrinth e não serão instalados.`}
          </p>
        )}
        {items.length > 0 && (
          <section>
            <h2 className="mb-3 text-[17px]">
              {pack ? "Adicionados ao modpack" : "Conteúdo"}
              <span className="ml-2 font-medium text-muted">{items.length}</span>
            </h2>
            <ul className="grid grid-cols-[repeat(auto-fill,minmax(15rem,1fr))] gap-2.5">
              {items
                .toSorted((a, b) => a.title.localeCompare(b.title))
                .map((item, index) => (
                  <li
                    key={index}
                    className="flex h-17 items-center gap-3 rounded-xl border border-line bg-card px-3 [contain-intrinsic-size:auto_4.25rem] [content-visibility:auto]"
                  >
                    <Icon item={item} size="size-11" />
                    <div className="min-w-0">
                      <p className="truncate text-[14px] font-bold">{item.title}</p>
                      <p className="truncate text-xs text-muted">
                        {`${kinds[item.kind]}, ${item.version_number}`}
                      </p>
                    </div>
                  </li>
                ))}
            </ul>
          </section>
        )}
        {preview && !pack && items.length + missing + direct.length === 0 && (
          <p className="rounded-xl border border-line bg-card p-8 text-[13px] text-muted">
            Esta instância não tem mods, resource packs ou shaders.
          </p>
        )}
      </div>
    </Studio>
  );
}
