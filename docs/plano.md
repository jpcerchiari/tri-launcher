# Plano

Uma etapa só conta como pronta quando o critério é verificado.

| # | Etapa | Pronto quando | Estado |
|---|---|---|---|
| 1 | Base: janela, temas, CI | abre em menos de 1 s; RAM perto de 200 MB com a webview | medido em ambiente virtual; falta medir em um PC com GPU |
| 2 | Contas Microsoft | entrar, trocar, renovar e sair funcionam | pronto contra servidor simulado; app aprovado pela Mojang em 29/12/2026; falta entrar pelo launcher com uma conta real |
| 3 | Java Edition: download, Java correto, abrir, logs | uma versão antiga e a atual abrem | pronto: 1.8.9 e 26.4.1 (Wayland) abertas em modo demo |
| 4 | Instâncias isoladas | duas versões coexistem sem misturar arquivos | pronto |
| 5 | Config universal | agachar é aplicado antes e depois da 1.13 | pronto: conferido no arquivo dos dois jogos |
| 6 | Fabric, Quilt, NeoForge e Forge | cada um abre com um mod de teste | pronto: Fabric e NeoForge 26.4.1, NeoForge 1.21.1, Quilt 1.21.1, Forge 1.8.9, 1.12.2 e 1.20.1 |
| 7 | Modrinth: mods, modpacks, resource packs, shaders | instalar, atualizar e desfazer um modpack funciona | pronto: Fabulously Optimized 14.1.1 para 15.0.0 e de volta |
| 8 | Bedrock para Windows via Proton | instala e abre com uma conta que tem o jogo | escrito e testado com um motor falso; falta testar o motor real, com conta e GPU |
| 9 | Acabamento: movimento, teclado, sons, bandeja | tudo navegável por teclado; RAM e abertura medidas de novo | pronto: ~206 MB ao abrir (com 6 instâncias), até ~250 MB navegando pelos mods, e ~0,75 s no ambiente de teste, sem GPU; falta medir em um PC real |
| 10 | CurseForge | um modpack com mod bloqueado orienta e conclui | falta a chave da API |
| 11 | Diagnóstico de falhas | erros reais de cada loader viram correções de um clique | pronto: falhas provocadas nos quatro loaders |
| 12 | Mundos, servidores e tempo de jogo na tela inicial | um clique entra no mundo ou no servidor | pronto; falta um servidor real com registro SRV |
| 13 | Exportar e importar instâncias (.mrpack) | a instância importada é igual à exportada | pronto: Fabulously Optimized |
| 14 | Capturas de tela e fundo da instância | galeria, visualização e fundo com capturas reais | pronto |
| 15 | Skins e capas | salvar, importar e aplicar na conta | pronto contra servidor simulado; falta testar com uma conta real |
| 16 | Atividade no Discord | aparece ao abrir o jogo e some ao fechar | pronto contra um Discord simulado; falta o registro do aplicativo |

Fora da primeira versão: importar de outros launchers e backup de mundos.

## Registro na Microsoft

O login precisa de um app registrado no Azure e liberado para a API do Minecraft
(https://aka.ms/AppRegInfo). O ID do app é público e entra no build pela variável
`TRI_CLIENT_ID` do repositório (Settings, Secrets and variables, Actions, Variables).

## Registro no Discord

A atividade usa um aplicativo criado em https://discord.com/developers/applications. O nome dele é
o que aparece no perfil. O Application ID é público e entra no build pela variável `TRI_DISCORD_ID`
do repositório. Sem ela, a opção não aparece. A atividade depende do aplicativo do Discord para
computador; a versão web não oferece o socket local.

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
- **Desfazer guarda as últimas 10 mudanças** de conteúdo por instância. Mundos nunca entram, e do `options.txt` só as linhas que um perfil de desempenho trocou.
- **Bandeja só durante o jogo.** Sem bandeja no sistema, a janela volta quando o jogo fecha ou quando o launcher é aberto de novo.
- **O motor padrão do Bedrock é o [BedrockOnLinux](https://github.com/Wyze3306/BedrockOnLinux) (MIT)**, que baixa o jogo da Microsoft com a conta do dono. O launcher o baixa na versão fixada em `bedrock_engine.rs`, confere o SHA-256 da lista do mesmo release e o usa pela linha de comando, em uma pasta própria. A lista vem do mesmo lugar que o arquivo, então pega download corrompido, não um release adulterado. O motor é trocável por umu ou outro launcher.
- **Paisagens e boneco são desenhados em canvas 2D**, sem WebGL nem arquivos da Mojang. O boneco só gera quadros enquanto algo se move.
- **Skin e capa vêm do perfil público** (`sessionserver.mojang.com`) e ficam guardadas em `skins/` para abrir na hora e sem internet.
- **O launcher se atualiza pelo release mais novo do GitHub.** Confere o SHA-256 que o GitHub informa, roda `--version` no executável novo para saber se ele abre neste sistema e só então troca o arquivo. Não há assinatura própria: quem controlar a conta do GitHub controla as atualizações. Só builds oficiais recebem o endereço (`TRI_UPDATES`), então um build local nunca é trocado.
- **Textos da interface são curtos e impessoais.** Dizem o que é ou o que aconteceu, sem conversar com a pessoa. Erros do Rust viram frases em `commands::text`.
- **A identidade de uma skin vem dos pixels**, porque o servidor recodifica o PNG enviado.
- **Telas de escolha têm a prévia de um lado e cartões do outro.** `Studio`, `PickCard` e `Segmented` (em `ui.tsx`) são as peças comuns.
- **A prévia das opções de vídeo é desenhada em um worker** (`view.ts`), em primeira pessoa, com um terreno próprio. Ela só redesenha quando uma opção muda.
- **Atualizações e perfis de desempenho ficam em teste até o jogo abrir.** O sinal é o som do jogo iniciar, a última parte antes do menu. Se ele fecha antes disso, a mudança é desfeita sozinha, exceto quando a causa é memória, driver, disco ou argumento do Java. Se fecha depois, desfazer é só uma opção.
- **Um modpack que troca o Minecraft nunca vem marcado para atualizar**, porque os mundos podem não abrir na versão anterior.
- **Os perfis de desempenho instalam os mesmos mods e só diferem no vídeo.** Sem loader, o Fabric entra junto. Um mod que faz o mesmo trabalho de outro já instalado é pulado (`performance.rs`).
- **Amigos se conectam direto, pelo [iroh](https://github.com/n0-computer/iroh), sem mod e sem servidor nosso.** O launcher lê no log a porta do mundo aberto para LAN e leva a conexão até o computador do amigo. A entrada pela internet do próprio Minecraft foi retirada antes da 26.2 final, então isto vale para todas as versões.
- **O código de amigo é uma chave pública**, guardada em `friends.json`. O nome e a skin são informados pelo outro lado, sem verificação; quem confirma a identidade é o código. O Minecraft ainda exige conta original para entrar no mundo.
- **O recurso começa desativado**, porque a conexão direta mostra o IP aos amigos. A opção "IP oculto" troca para uma conexão sem sockets próprios, só pelos retransmissores, com o mesmo código de amigo; cada lado oculta apenas o seu. O recurso também usa os servidores públicos do iroh. Esses servidores têm limite de velocidade e são indicados para testes. Com muitos usuários, será preciso ter um retransmissor próprio.
- **Mods de um amigo são identificados pelo hash.** O que está no Modrinth é baixado de lá; o resto só vem do computador dele depois que a pessoa vê a lista. Configurações não são copiadas, porque podem guardar senhas. Por isso, modpacks que dependem de scripts (KubeJS, CraftTweaker) devem ser instalados pelos dois.
- **O código de instância contém tudo e não usa servidor.** Ele começa com `tri1`, seguido de base64 com o jogo, o loader, o nome e o identificador de cada versão no Modrinth (6 bytes por item), ou só o modpack e o que foi posto além dele. O número do prefixo muda se o formato mudar. O sublinhado foi trocado por `+`, porque aplicativos de mensagem o tomam por formatação. Só há downloads do Modrinth, e quem importa vê a lista antes.
- **A distribuição é por AppImage, montado por `scripts/appimage.sh`.** Ele traz o WebKit, o GTK, a biblioteca do painel e os plugins de som; driver de vídeo, Wayland e fontes são os do sistema. Os empacotadores prontos forçam o X11, o que tiraria o painel. O próprio executável aponta as bibliotecas para a pasta do pacote, e `outside::command` limpa essas variáveis dos programas que ele abre. Custa cerca de 0,3 s na abertura. O `.tar.gz` continua no release só para quem usa a 0.8.0 ou anterior conseguir atualizar: dentro dele vai o AppImage.
- **O painel sobre o jogo é uma janela do launcher, não um mod.** Um atalho do compositor executa `tri-launcher --overlay`, e o launcher aberto mostra ou esconde o painel. Ele usa o protocolo layer-shell do Wayland, que existe no Hyprland, no Sway e no KDE, mas não no GNOME. A `libgtk-layer-shell` é carregada em tempo de execução: sem ela, o launcher funciona e o painel não aparece nas preferências. O painel é destruído ao fechar, para devolver a memória ao jogo.
- **Os avisos sobre o jogo são uma janela GTK, não uma webview.** Custam cerca de 1 MB, contra os quase 80 MB do painel. Usam o mesmo layer-shell, com a área de entrada vazia, para o mouse e o teclado continuarem no jogo. O GTK refaz essa área quando a janela muda de tamanho, então ela é esvaziada a cada mudança. Sem layer-shell, o aviso vai para as notificações do sistema.
- **Um mod desativado sai de `mods/` e fica no armazenamento.** O registro dele continua em `content.json`, com `disabled`. Por não estar na pasta, também não entra no arquivo compartilhado nem nos mods enviados aos amigos.
- **Com o jogo aberto, mods esperam em `pending.json`.** O download termina na hora, mas os arquivos só mudam depois que o jogo fecha, porque ele mantém os `.jar` abertos. Se o jogo não abrir com a mudança, ela é desfeita como qualquer outra. O shader é escolhido em `iris.properties`, que o Iris relê ao recarregar.
- **O jogo é encerrado com SIGTERM.** O Minecraft salva o mundo antes de sair; SIGKILL só depois de 45 segundos.
- **Mods não entram ao vivo.** Um mod próprio conseguiu acrescentar 17 de 23 mods populares sem fechar o jogo, mas pelo menos um deles não funcionou e não avisou. O tempo ficou perto do de reiniciar. O experimento está em `experiments/live-mods`.
- **O modpack compartilhado é uma lista assinada.** A chave do criador assina cada versão, e qualquer participante pode repassá-la, então ela chega mesmo com o criador offline, mas ninguém mais consegue alterá-la. A lista é um código de instância; os arquivos vêm do Modrinth, e só os de fora dele passam entre os participantes, depois da aprovação pelo SHA-1.
- **Os participantes não veem o IP uns dos outros.** O modpack usa uma segunda conexão do iroh, sem sockets próprios, que só fala pelos retransmissores públicos. Ela tem uma chave diferente da de amigos, para uma identidade não levar à outra. "Jogar com amigos" usa conexão direta por padrão, por causa da latência.
- **As novidades ficam em `NOVIDADES.md`.** O launcher as traz embutidas e mostra, uma vez, as de cada versão posterior à última aberta. O release do GitHub usa o mesmo texto. Uma versão nova precisa de uma seção no arquivo.
- **Atalhos são o próprio launcher com `--play`.** A entrada do menu guarda o destino em uma chave própria, para ser refeita quando o AppImage muda de lugar ou a instância muda de nome.
- **Na dúvida, a limpeza não apaga.** Uma instância ou versão em uso com arquivo ilegível cancela a limpeza, e pastas que são links ficam de fora, porque podem ser de outro launcher. Bibliotecas só saem se forem citadas por uma versão que também sai, já que os instaladores do Forge geram arquivos sem lista. Mods citados em qualquer estado, histórico ou modpack compartilhado ficam, assim como os baixados na última hora.
- **A busca do mod culpado não altera a instância.** Os testes rodam em `search/`, com os mods em hardlinks e o resto copiado, e a pasta some no fim. O teste passa quando o jogo chega ao menu e fica aberto por 8 segundos. Dependências são lidas dos arquivos, inclusive dos mods embutidos; as que só aparecem no log são aprendidas durante a busca.
- **Trocar de Minecraft cria uma cópia.** Tudo é baixado antes de a cópia existir, e o histórico dela começa vazio. As versões dos mods vêm de uma consulta só ao Modrinth; só as de teste são conferidas uma a uma, para preferir uma estável.
- **As pastas das instâncias não têm acentos.** O Java não as abre quando o sistema não usa UTF-8. Para as antigas, o jogo recebe `LC_ALL=C.UTF-8` nesse caso.
- **O workflow de release não pode mudar durante uma publicação.** O GitHub recusa o release se o commit tiver um workflow diferente do da main.
- **Itens de um modpack são fixos.** Eles só mudam com o próprio modpack, inclusive nas correções sugeridas depois de um erro.

## Teste sem conta

Um build de desenvolvimento com `TRI_DEMO=1` abre o jogo no modo demo oficial. Builds de release sempre exigem conta.
