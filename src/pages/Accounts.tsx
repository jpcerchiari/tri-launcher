import { listen } from "@tauri-apps/api/event";
import { useEffect, useId, useState } from "react";
import { type Snapshot, cancelLogin, login, removeAccount, setActiveAccount } from "../api";
import { Face } from "../Player";
import { Button, Dialog } from "../ui";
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
            Digite este código em <span className="text-text select-text">{code.url}</span>:
          </p>
          <p className="my-4 text-center display text-3xl tracking-widest select-text">
            {code.code}
          </p>
          <p className="text-muted">Esta janela fecha sozinha quando o login terminar.</p>
        </div>
      ) : (
        <p className="text-sm text-muted">Pedindo um código à Microsoft…</p>
      )}
      <div className="mt-5 flex justify-end">
        <Button onClick={onClose}>{error ? "Fechar" : "Cancelar"}</Button>
      </div>
    </Dialog>
  );
}

function AccountList(props: { data: Snapshot; run: Run; onChoose?: () => void }) {
  const { data, run } = props;
  const [entering, setEntering] = useState(false);
  const [close] = useState(() => () => setEntering(false));
  const group = useId();
  const { accounts, active } = data.accounts;

  return (
    <>
      {accounts.map((account) => (
        <div key={account.uuid} className="flex items-center justify-between gap-3 px-4 py-3">
          <label className="flex min-w-0 items-center gap-2.5 text-[13px]">
            <input
              type="radio"
              name={group}
              className="accent-accent"
              checked={account.uuid === active}
              onChange={() => {
                void run(setActiveAccount(account.uuid));
                props.onChoose?.();
              }}
            />
            <span className="truncate">{account.username}</span>
          </label>
          <Button
            aria-label={`Sair de ${account.username}`}
            onClick={() => void run(removeAccount(account.uuid))}
          >
            Sair
          </Button>
        </div>
      ))}
      <div className="flex flex-wrap items-center justify-between gap-3 px-4 py-3">
        <p className="max-w-xs text-[13px] text-muted">
          {data.can_login
            ? accounts.length
              ? "A conta marcada é usada para jogar."
              : "Entre com a conta Microsoft que tem o Minecraft."
            : "O login depende de um registro na Microsoft que este build ainda não tem."}
        </p>
        <Button disabled={!data.can_login} onClick={() => setEntering(true)}>
          Adicionar conta
        </Button>
      </div>
      {entering && <LoginDialog onClose={close} />}
    </>
  );
}

export function Accounts({ data, run }: { data: Snapshot; run: Run }) {
  const [entering, setEntering] = useState(false);
  const [close] = useState(() => () => setEntering(false));
  const { accounts, active } = data.accounts;
  return (
    <section className="mb-9">
      <h2 className="mb-3 text-[17px]">Contas</h2>
      <div className="grid grid-cols-[repeat(auto-fill,minmax(16rem,1fr))] gap-4">
        {accounts.map(({ uuid, username }) => (
          <div
            key={uuid}
            className={`flex items-center gap-4 rounded-xl border-2 bg-card p-4 ${uuid === active ? "border-accent" : "border-line"}`}
          >
            <Face uuid={uuid} />
            <div className="min-w-0 flex-1">
              <p className="truncate text-[15px] font-bold">{username}</p>
              <div className="mt-2 flex gap-2">
                <Button
                  disabled={uuid === active}
                  aria-label={uuid === active ? `${username} em uso` : `Usar ${username}`}
                  onClick={() => void run(setActiveAccount(uuid))}
                  className="h-8"
                >
                  {uuid === active ? "Em uso" : "Usar"}
                </Button>
                <Button
                  aria-label={`Sair de ${username}`}
                  onClick={() => void run(removeAccount(uuid))}
                  className="h-8"
                >
                  Sair
                </Button>
              </div>
            </div>
          </div>
        ))}
        <button
          type="button"
          disabled={!data.can_login}
          onClick={() => setEntering(true)}
          className="flex min-h-24 items-center gap-4 rounded-xl border-2 border-dashed border-line p-4 text-left transition-colors enabled:hover:border-accent"
        >
          <span
            aria-hidden="true"
            className="display grid size-16 shrink-0 place-items-center rounded-lg bg-hover text-3xl text-muted"
          >
            ?
          </span>
          <span>
            <span className="block text-[15px] font-bold">Adicionar conta</span>
            <span className="block text-[13px] text-muted">
              {data.can_login
                ? "A conta Microsoft que tem o Minecraft"
                : "Este build ainda não tem o registro na Microsoft"}
            </span>
          </span>
        </button>
      </div>
      {entering && <LoginDialog onClose={close} />}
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
      <div className="divide-y divide-line rounded-lg border border-line bg-card">
        <AccountList data={data} run={props.run} onChoose={onClose} />
      </div>
      <div className="mt-5 flex justify-end">
        <Button onClick={onClose}>Fechar</Button>
      </div>
    </Dialog>
  );
}
