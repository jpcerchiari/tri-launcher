import { listen } from "@tauri-apps/api/event";
import { useEffect, useState } from "react";
import { type Snapshot, cancelLogin, login, removeAccount, setActiveAccount } from "../api";
import { Portrait } from "../Player";
import { useSkin } from "../skins";
import { Button, Dialog, PickCard } from "../ui";
import type { Run } from "../useLauncher";

function LoginDialog({ onClose }: { onClose: () => void }) {
  const [code, setCode] = useState<{ code: string; url: string } | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let open = true;
    const result = listen<string | null>("login", ({ payload }) =>
      payload ? setError(payload) : onClose(),
    );
    login().then(
      (value) => open && setCode(value),
      (e) => open && setError(String(e)),
    );
    return () => {
      open = false;
      void result.then((stop) => stop());
      void cancelLogin();
    };
  }, [onClose]);

  return (
    <Dialog title="Entrar com a Microsoft" onClose={onClose}>
      {error ? (
        <p role="alert" className="text-sm text-danger">
          {error}
        </p>
      ) : code ? (
        <div className="text-sm">
          <p className="text-muted">
            Acesse <span className="text-text select-text">{code.url}</span> e insira o código:
          </p>
          <p className="my-4 text-center display text-3xl tracking-widest select-text">
            {code.code}
          </p>
          <p className="text-muted">Aguardando a confirmação do login.</p>
        </div>
      ) : (
        <p className="text-sm text-muted">Gerando código de acesso…</p>
      )}
      <div className="mt-5 flex justify-end">
        <Button onClick={onClose}>{error ? "Fechar" : "Cancelar"}</Button>
      </div>
    </Dialog>
  );
}

function AccountPortrait({ uuid }: { uuid: string | null }) {
  const skin = useSkin(uuid);
  return <Portrait look={skin} />;
}

/** As contas em pé, lado a lado; um clique escolhe a que joga. */
function AccountCards(props: { data: Snapshot; run: Run; onChoose?: () => void }) {
  const { data, run } = props;
  const [entering, setEntering] = useState(false);
  const [close] = useState(() => () => setEntering(false));
  const { accounts, active } = data.accounts;
  return (
    <>
      <ul className="grid grid-cols-[repeat(auto-fill,minmax(9.5rem,1fr))] gap-4">
        {accounts.map(({ uuid, username }) => (
          <li key={uuid} className="flex flex-col gap-2">
            <PickCard
              title={username}
              used={uuid === active}
              selected={uuid === active}
              onSelect={() => {
                if (uuid !== active) void run(setActiveAccount(uuid));
                props.onChoose?.();
              }}
            >
              <AccountPortrait uuid={uuid} />
            </PickCard>
            <Button
              aria-label={`Sair de ${username}`}
              onClick={() => void run(removeAccount(uuid))}
              className="h-8"
            >
              Sair
            </Button>
          </li>
        ))}
        <li>
          <PickCard
            title="Adicionar conta"
            hint={data.can_login ? "Conta Microsoft" : "Indisponível nesta compilação"}
            selected={false}
            disabled={!data.can_login}
            onSelect={() => setEntering(true)}
            className="border-dashed"
          >
            <AccountPortrait uuid={null} />
          </PickCard>
        </li>
      </ul>
      {entering && <LoginDialog onClose={close} />}
    </>
  );
}

export function Accounts({ data, run }: { data: Snapshot; run: Run }) {
  return (
    <section className="mb-9">
      <h2 className="mb-3 text-[17px]">Contas</h2>
      <AccountCards data={data} run={run} />
    </section>
  );
}

/** Troca de conta ou, sem nenhuma, direto o login. */
export function AccountsDialog(props: { data: Snapshot; run: Run; onClose: () => void }) {
  const { data, onClose } = props;
  const [close] = useState(() => onClose);
  const [first] = useState(data.can_login && !data.accounts.accounts.length);
  if (first) return <LoginDialog onClose={close} />;
  return (
    <Dialog title="Contas" onClose={onClose}>
      <AccountCards data={data} run={props.run} onChoose={onClose} />
      <div className="mt-5 flex justify-end">
        <Button onClick={onClose}>Fechar</Button>
      </div>
    </Dialog>
  );
}
