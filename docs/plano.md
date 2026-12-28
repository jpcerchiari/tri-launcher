# Plano

Uma etapa só conta como pronta quando o critério é verificado.

| # | Etapa | Pronto quando | Estado |
|---|---|---|---|
| 1 | Base: janela, temas, CI | abre em menos de 1 s; RAM perto de 200 MB com a webview | medido em ambiente virtual; falta medir em um PC com GPU |
| 2 | Contas Microsoft | entrar, trocar, renovar e sair funcionam | pronto contra servidor simulado; falta o registro do app na Microsoft |
| 3 | Java Edition: download, Java correto, abrir, logs | uma versão antiga e a atual abrem | pronto: 1.8.9 e 26.4.1 (Wayland) abertas em modo demo |
| 4 | Instâncias isoladas | duas versões coexistem sem misturar arquivos | pronto |
| 5 | Config universal | agachar é aplicado antes e depois da 1.13 | pronto: conferido no arquivo dos dois jogos |
| 6 | Fabric, Quilt, NeoForge e Forge | cada um abre com um mod de teste | pronto: Fabric e NeoForge 26.4.1, Quilt 1.21.1, Forge 1.8.9 e 1.20.1 |
| 7 | Modrinth: mods, modpacks, resource packs, shaders | instalar, atualizar e desfazer um modpack funciona | pronto: Fabulously Optimized 14.1.1 para 15.0.0 e de volta |
| 8 | Bedrock para Windows via Proton | instala e abre com uma conta que tem o jogo | escrito e testado com um motor falso; falta testar o motor real, com conta e GPU |
| 9 | Acabamento: movimento, teclado, sons, bandeja | tudo navegável por teclado; RAM e abertura medidas de novo | pronto: ~206 MB ao abrir (com 6 instâncias), até ~250 MB navegando pelos mods, e ~0,75 s no ambiente de teste, sem GPU; falta medir em um PC real |
| 10 | CurseForge | um modpack com mod bloqueado orienta e conclui | falta a chave da API |

Fora da primeira versão: importar de outros launchers e backup de mundos.

## Registro na Microsoft

O login precisa de um app registrado no Azure e liberado para a API do Minecraft
(https://aka.ms/AppRegInfo). O ID do app é público e entra no build pela variável
`TRI_CLIENT_ID` do repositório (Settings, Secrets and variables, Actions, Variables).

## Decisões

- **Só Linux por enquanto.** Janela normal, sem paleta nem atalho global.
- **DMABUF do WebKitGTK desligado.** Em ambiente virtual sem GPU, a RAM caiu de ~350 MB para ~194 MB. Por isso, nada de `backdrop-filter`.
- **JIT do JavaScript desligado.** Poupa uns 20 MB e não muda a abertura nem a fluidez medidas.
- **Paisagens desenhadas em um worker** encerrado logo depois, para devolver a memória temporária do desenho.
- **Bedrock pela versão do Windows**, porque a licença "Java & Bedrock" para PC não vale para a versão Android.
- **Config universal só entra em instâncias novas.** Nas existentes, apenas pelo botão de aplicar, com backup.
- **Sem SQLite por enquanto.** Um `instance.json` por pasta basta e pode ser lido e copiado à mão.
- **A janela é destruída durante o jogo**, porque a webview é quase toda a RAM do launcher.
- **Excluir uma instância usa a lixeira do sistema**, porque a pasta guarda os mundos.
- **Arquivos de mods são hardlinks** para `store/`, então um mod em cinco instâncias ocupa espaço uma vez. Nada é apagado de `store/` ainda, porque o desfazer depende dele.
- **Desfazer guarda as últimas 10 mudanças** de conteúdo por instância. Mundos e `options.txt` nunca entram.
- **Bandeja só durante o jogo.** Sem bandeja no sistema, a janela volta quando o jogo fecha ou quando o launcher é aberto de novo.
- **O motor padrão do Bedrock é o [BedrockOnLinux](https://github.com/Wyze3306/BedrockOnLinux) (MIT)**, que baixa o jogo da Microsoft com a conta do dono. O launcher o baixa na versão fixada em `bedrock_engine.rs`, confere o SHA-256 da lista do mesmo release e o usa pela linha de comando, em uma pasta própria. A lista vem do mesmo lugar que o arquivo, então pega download corrompido, não um release adulterado. O motor é trocável por umu ou outro launcher.
- **Paisagens e boneco são desenhados em canvas 2D**, sem WebGL nem arquivos da Mojang. O boneco só gera quadros enquanto algo se move.
- **Skin e capa vêm do perfil público** (`sessionserver.mojang.com`) e ficam guardadas em `skins/` para abrir na hora e sem internet.
- **O launcher se atualiza pelo release mais novo do GitHub.** Confere o SHA-256 que o GitHub informa, roda `--version` no executável novo para saber se ele abre neste sistema e só então troca o arquivo. Não há assinatura própria: quem controlar a conta do GitHub controla as atualizações. Só builds oficiais recebem o endereço (`TRI_UPDATES`), então um build local nunca é trocado.

## Teste sem conta

Um build de desenvolvimento com `TRI_DEMO=1` abre o jogo no modo demo oficial. Builds de release sempre exigem conta.
