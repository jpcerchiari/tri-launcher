import { listen } from "@tauri-apps/api/event";
import { useEffect, useId, useState } from "react";
import { type Snapshot, cancelLogin, login, removeAccount, setActiveAccount } from "../api";
import { Button, Dialog, Section } from "../ui";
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

export function Accounts(props: { data: Snapshot; run: Run }) {
  return (
    <Section title="Contas">
      <AccountList {...props} />
    </Section>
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
