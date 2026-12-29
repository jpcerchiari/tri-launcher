# Tri Launcher

Launcher de Minecraft Java e Bedrock para Linux, feito com Tauri 2, Rust e React.
Em desenvolvimento: consulte [docs/plano.md](docs/plano.md).

## In English

Tri Launcher is a personal, non-commercial, open source Minecraft launcher for Linux, built with
Tauri 2, Rust and React. It is in development. It manages separate Java Edition instances and
installs mods and modpacks from Modrinth.

- **Sign-in:** players use the Microsoft account that owns the game, through the OAuth device code
  flow. The app never sees the password, and tokens are stored only in the system keyring.
- **Ownership:** release builds only start Java Edition with an account that has the game.
- **Game files:** downloaded from Mojang's official servers, never redistributed.
- **Privacy:** there is no backend server and no data collection. The optional Discord activity
  shows the running instance on the player's profile.
- **Friends:** optional and off by default. Friends join a world opened to LAN through an encrypted
  peer-to-peer connection ([iroh](https://github.com/n0-computer/iroh)), which reveals the player's
  IP address to them. Minecraft still checks each player's account.
- **Bedrock Edition:** installed and opened by a separate project,
  [BedrockOnLinux](https://github.com/Wyze3306/BedrockOnLinux).

Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.

## Instalar

Baixe o `.tar.gz` em [Releases](https://github.com/jpcerchiari/tri-launcher/releases). No Arch/Omarchy:

```sh
sudo pacman -S --needed webkit2gtk-4.1
tar -xzf tri-launcher-linux-x86_64.tar.gz && cd tri-launcher-linux-x86_64
install -Dm755 tri-launcher ~/.local/bin/tri-launcher
install -Dm644 tri-launcher.desktop -t ~/.local/share/applications
install -Dm644 icon.svg ~/.local/share/icons/hicolor/scalable/apps/tri-launcher.svg
```

O launcher verifica atualizações ao abrir e a cada 6 horas e as instala automaticamente. Para isso,
deve estar em uma pasta com permissão de escrita, como `~/.local/bin`; em `/usr/bin`, ele apenas
notifica.

## Painel sobre o jogo (experimental)

Instala conteúdo e mostra os amigos por cima do Minecraft, até em tela cheia. Funciona no Hyprland, no Sway e no KDE com
Wayland, e precisa da biblioteca `gtk-layer-shell`:

```sh
sudo pacman -S --needed gtk-layer-shell
```

Depois, reinicie o launcher e copie a linha do atalho em Preferências. O launcher precisa estar aberto,
mesmo que só na bandeja. O atalho abre e fecha o painel, e Esc também fecha.

O que acontece com o jogo aberto:

| Conteúdo | Como entra no jogo |
| --- | --- |
| Shaders | Na hora, com a tecla de recarregar do Iris (R por padrão) |
| Texturas | Na hora, depois de ativar em Opções, Pacotes de recursos |
| Mods | Em "Reiniciar e aplicar", que salva, reabre o jogo e volta ao mesmo mundo ou servidor |

Os mods que vieram em um modpack não podem ser removidos nem desativados, só os que você adicionou.

Desativar um mod o tira do jogo sem apagá-lo, o que ajuda a descobrir qual deles causa um problema. Com
o jogo aberto, vale depois de reiniciar; com ele fechado, na próxima abertura. Se o Minecraft não abrir
sem o mod, o launcher o ativa de novo.

### Avisos

Um cartão no canto da tela avisa quando um amigo abre um mundo, entra no seu ou envia um pedido, e quando
um download termina. Ele some sozinho e não recebe cliques nem teclas. Para desligar, use Preferências,
Avisos sobre o jogo.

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

São gerados apenas pelo GitHub Actions. Para publicar uma versão, altere o número no `Cargo.toml` e
execute o workflow Release com "publicar" marcado, ou envie a tag `vX.Y.Z`. Os launchers instalados
são atualizados automaticamente.

## Créditos

O Bedrock é instalado e aberto pelo [BedrockOnLinux](https://github.com/Wyze3306/BedrockOnLinux) (MIT), baixado do repositório dele quando você instala o jogo. É preciso ter comprado o Minecraft. Este projeto não é oficial nem associado à Mojang ou à Microsoft.

## Licença

[MIT](LICENSE).
