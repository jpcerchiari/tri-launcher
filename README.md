# Tru Launcher

Launcher de Minecraft Java e Bedrock para Linux, feito com Tauri 2, Rust e React.
Em construção: veja [docs/plano.md](docs/plano.md).

## Desenvolvimento

No Arch/Omarchy:

```sh
sudo pacman -S --needed base-devel webkit2gtk-4.1 librsvg rust nodejs npm
npm ci
npm run tauri dev
```

| Comando | O que faz |
|---|---|
| `npm test` | testes da interface |
| `cargo test --workspace` | testes do Rust |
| `npm run tauri build -- --no-bundle` | build local em `target/release` |
| `scripts/measure.sh` | mede abertura e RAM do build local |

## Organização

- `crates/core`: lógica do launcher, sem interface
- `src-tauri`: janela e comandos que ligam a interface ao núcleo
- `src`: interface em React

## Builds oficiais

Saem só pelo GitHub Actions. Uma tag `vX.Y.Z`, igual à versão do `Cargo.toml`, publica um release.
