# Mods ao vivo (experimento)

Mod próprio que acrescenta mods Fabric a um Minecraft 1.21.1 já aberto. **Não faz parte do launcher.**

O mundo é salvo e fechado, os mods entram, os recursos recarregam e o mundo reabre. Precisa do
JetBrains Runtime com `-XX:+AllowEnhancedClassRedefinition`, `-javaagent:tri-live.jar` e
`-Dtri.live.native=libheap.so`. Os `.jar` ficam em `tri-live/`, na pasta do jogo, e o arquivo
`tri-live/go` dispara a troca. O resultado sai em `tri-live/done`.

## Resultado

23 mods populares, um por vez, sobre a Fabric API, sem GPU:

| Resultado | Mods |
| --- | --- |
| Entrou, e o efeito foi visto na tela | AppleSkin, Xaero's Minimap |
| Entrou sem erro, mas o efeito não foi conferido | 3D Skin Layers, Continuity, Dynamic FPS, Entity Culling, Entity Texture Features, ImmediatelyFast, Jade, Mod Menu, Mouse Tweaks, Not Enough Animations, Simple Voice Chat, Waystones, Xaero's World Map, Zoomify |
| Entrou sem erro, mas não funciona | JEI |
| O mundo não reabriu | Farmer's Delight, FerriteCore, Lithium, ModernFix |
| O jogo fechou | Iris, Sodium |

Muitos mods se preparam enquanto o jogo abre. Quando esse momento já passou, alguns quebram e outros,
como o JEI, falham sem avisar. A troca levou cerca de 20 segundos, perto do tempo de reiniciar o jogo
no mesmo computador. Por isso, o launcher usa "Reiniciar e aplicar".
