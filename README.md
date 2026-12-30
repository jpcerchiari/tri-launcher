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
  connection ([iroh](https://github.com/n0-computer/iroh)). By default it is direct and reveals the
  player's IP address to them; the hidden IP option uses iroh's public relays instead. Minecraft still checks each player's account.
- **Bedrock Edition:** installed and opened by a separate project,
  [BedrockOnLinux](https://github.com/Wyze3306/BedrockOnLinux).

Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.

## Instalar

1. Baixe o `.AppImage` em [Releases](https://github.com/jpcerchiari/tri-launcher/releases) e guarde em
   uma pasta definitiva, como `~/Applications`.
2. Permita a execução e abra:

   ```sh
   chmod +x tri-launcher-linux-x86_64.AppImage
   ./tri-launcher-linux-x86_64.AppImage
   ```

3. Em Preferências, use "Menu de aplicativos" para abri-lo pelo menu do sistema.

Não é preciso instalar bibliotecas. Se o sistema informar que falta o FUSE, instale o pacote `fuse3`.
Requer um sistema com glibc 2.39 ou mais novo, como Arch, Omarchy, Fedora 40 ou Ubuntu 24.04.

O launcher verifica atualizações ao abrir e a cada 6 horas e as instala automaticamente. Para isso,
deve estar em uma pasta com permissão de escrita; nas outras, ele apenas notifica.

## Compartilhar uma instância

Na instância, em Configurações, "Compartilhar" oferece três formas:

- **Código:** uma linha com a versão do jogo, o loader e a versão exata de cada mod, resource pack e
  shader do Modrinth. Não expira nem depende de um servidor do launcher. Para usar, selecione "Nova
  instância" e "Usar código".
- **Arquivo:** um `.mrpack`, que inclui também as configurações e o que não está no Modrinth.
- **Grupo:** um modpack compartilhado. Cada alteração de quem o criou é instalada automaticamente
  para os participantes, que entram com um convite em "Usar código" e ainda podem ter mods próprios.
  Com o jogo aberto, a alteração espera ele fechar.

O modpack compartilhado não tem servidor próprio: as alterações chegam enquanto o criador ou outro
participante atualizado está com o launcher aberto. A conexão é cifrada e passa por um
retransmissor público do [iroh](https://www.iroh.computer), então os participantes não veem o IP uns dos
outros. O retransmissor vê os IPs, mas não o conteúdo. Mods de fora do Modrinth só são instalados com a
aprovação de cada um. Configurações dos mods não são compartilhadas.

## Armazenamento

Em "Preferências", "Ver uso" mostra quanto cada instância ocupa e apaga versões do jogo, Java e mods
que nenhuma instância usa. Versões às quais uma instância ainda pode voltar são mantidas. Mundos,
capturas e mods instalados não são apagados.

## Encontrar o mod com problema

Quando o jogo não abre e o log não diz por quê, "Ver soluções" oferece "Encontrar o mod com
problema". O jogo abre e fecha sozinho, com menos mods a cada teste, até sobrar o culpado ou a dupla
que não funciona junta: cerca de 13 testes para 300 mods. Os testes usam uma cópia sem os mundos, e a
instância só muda se a correção for aceita.

## Trocar a versão do Minecraft

"Trocar versão", nas configurações da instância, cria uma cópia em um Minecraft mais novo. Antes, a
tela mostra quais mods têm versão compatível; os outros entram desativados. A instância original não
muda, porque um mundo aberto em uma versão mais nova não volta para a antiga.

## Atalhos diretos

"Criar atalho", nas configurações da instância, e "Atalho", em cada mundo ou servidor, abrem o jogo sem
passar pela tela inicial. O atalho pode ir para o menu de aplicativos ou para uma tecla:

```sh
tri-launcher --play vila
tri-launcher --play vila --world "Meu Mundo"
tri-launcher --play vila --server mc.exemplo.com
```

## Painel sobre o jogo (experimental)

Instala conteúdo e mostra os amigos por cima do Minecraft, até em tela cheia. Funciona no Hyprland, no Sway e no KDE com
Wayland.

Copie a linha do atalho em Preferências. O launcher precisa estar aberto,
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
| `scripts/appimage.sh arquivo.AppImage` | empacota o build local |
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
