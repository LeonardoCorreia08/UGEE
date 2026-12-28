# Arquitetura — Enduro Evolução IA em tempo real

## Caminho de vídeo

```text
UGEE / RetroArch
     |
     v
ugee_stella_evolution_libretro.dll
     |
     +---- carrega stella_libretro.dll (core original, mesma pasta)
     |
     +---- encaminha ambiente, áudio e entrada ao Stella
     |
     +<--- retro_video_refresh_t(frame 160×228)
     |
     +---- detecta bordas/curva e eixo de direção
     |
     +---- compõe pista, cenário, carros e HUD (640×912)
     |
     +---- retro_video_refresh_t(frame XRGB8888)
     v
RetroArch exibe o frame remasterizado
```

## Porque usar proxy Libretro

O caminho atual do UGEE inicia RetroArch/Stella num processo independente. Uma imagem estática sobre a janela não permitiria acompanhar movimento, colisões ou controles. A proxy fica no mesmo contrato Libretro do Stella: recebe cada frame no callback, desenha o novo quadro e encaminha a saída ao frontend sem capturar tela por F8 ou gravar vídeo.

## Estados da pista e do veículo

O compositor classifica a curva exclusivamente pelas bordas em escala de cinza da pista original. O eixo X do analógico ou as teclas esquerda/direita controlam separadamente a pose e a posição do jogador: em uma reta, virar à esquerda/direita não curva artificialmente o asfalto. Com o controle neutro, a detecção visual do traçado escolhe a pose traseira 3/4 correspondente à curva; na reta, usa a vista traseira centralizada.

A posição dos adversários é derivada das componentes de cor Atari detectadas no frame original; sua profundidade é convertida em escala e posição na pista remasterizada. O carro do jogador substitui o veículo original por uma pose independente de direção.

## Compatibilidade

- Core original Stella carregado dinamicamente, sem alteração no arquivo.
- Formatos de entrada aceitos: XRGB8888, RGB565 e 0RGB1555.
- Formato de saída: XRGB8888.
- Geometria publicada ao RetroArch: 640×912.
- Áudio e input callbacks são encaminhados ao core original.
- A ROM original é apenas lida.

## Limitações da primeira versão

- Runtime live preparado para Enduro (Atari 2600).
- A classificação da curva usa as bordas visuais do jogo; o controle horizontal altera a pose/posição do jogador sem mudar a geometria da pista. Não lê RAM interna do Stella nem altera física/colisões.
- A IA pode gerar novos assets para outros títulos pelo backend existente, mas o adaptador de gameplay em tempo real ainda precisa de um compositor específico para cada jogo.
- A prova automatizada usa um core Libretro mock, não um lançamento com Stella real.


## Movimento em três faixas

O proxy mantém `lane_target` e `lane_position` em `{-1, 0, +1}`. Uma borda de pressionamento do eixo horizontal altera o alvo em apenas uma unidade, limitado às três faixas. O movimento interpola com smoothstep por 10 callbacks de vídeo. A pose `player-left` ou `player-right` só é usada durante essa transição; após sua conclusão, o `player-straight` permanece ativo na faixa selecionada. O input precisa retornar ao neutro antes de outro movimento começar.

A pista recebe duas divisórias tracejadas em perspectiva. O cálculo dos centros das faixas usa o centro e a meia-largura do traçado calculado no mesmo scanline, mantendo o carro dentro da superfície mesmo quando a pista curva. O sprite do jogador termina no limite inferior do cenário (`bottom_y = SCENE_H`), com o HUD começando no scanline seguinte. Uma sombra curta de contato é composta antes do sprite.
