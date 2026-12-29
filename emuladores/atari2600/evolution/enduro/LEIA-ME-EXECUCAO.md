# UGEE — Enduro Evolução IA (ponte de vídeo em tempo real)

## O que esta etapa entrega

Esta etapa adiciona uma ponte C++ no contrato Libretro entre RetroArch/Stella e a composição gráfica do UGEE. O RetroArch continua sendo o frontend; a ponte carrega o `stella_libretro.dll` original por dentro e recebe os frames pelo callback `retro_video_refresh_t`.

Em cada frame, a ponte:

1. recebe a imagem do Stella;
2. detecta o traçado da pista pelas bordas visuais;
3. compõe cenário e pista em 640×912;
4. substitui os veículos detectados por monopostos F1 vistos por trás;
5. mantém o carro HD na coordenada que o Stella mostra no frame atual, para não separar o desenho da hitbox original;
6. detecta os adversários, inclusive com fallback para variações de paleta, e desenha os rivais depois do jogador para não ocultá-los na aproximação;
7. anima as zebras laterais e as divisórias da pista;
8. seleciona a pose esquerda, reta ou direita a partir do movimento observado;
9. lê a pontuação do frame original e a coloca no HUD;
10. encaminha a imagem composta ao RetroArch.

O áudio e os callbacks de controle continuam encaminhados ao core Stella. A ROM e o `stella_libretro.dll` original não são modificados.

### Curva da pista e direção do controle são estados separados

- Se o frame do jogo indicar curva à esquerda, a pista é desenhada curvada à esquerda e o jogador usa a pose traseira 3/4 esquerda.
- Se indicar reta, a pista permanece reta e o carro usa a vista traseira centralizada.
- Se indicar curva à direita, a pista é desenhada curvada à direita e o jogador usa a pose traseira 3/4 direita.
- Em uma reta, esquerda/direita é enviado ao Stella; a posição visível do carro acompanha o deslocamento que o core realmente devolver no frame. O proxy não curva o asfalto nem move apenas a arte.

O HUD mostra a pontuação lida do frame. Não inventa velocidade, marcha ou estágio.

### Controles do teclado (capturados diretamente pelo proxy)

- `Z`: acelerar — é injetado como Fire / RetroPad B do Stella.
- `←`: mover exatamente uma faixa para a esquerda.
- `→`: mover exatamente uma faixa para a direita.
- Cada pressionamento gera uma troca de faixa; manter a mesma tecla pressionada não repete a manobra.
- A troca direta de `→` para `←` (ou de `←` para `→`) também é reconhecida, mesmo quando o frontend não reporta um frame neutro entre as duas direções.
- Cada toque muda o alvo entre três centros reais: esquerda (1/6 da pista), central (1/2) e direita (5/6). Uma direção de feedback é enviada ao Stella continuamente até o carro real entrar na zona central da faixa selecionada; depois o comando volta a neutro. Não há deslocamento visual independente da hitbox.
- Controle físico: D-pad esquerdo/direito ou eixo X do analógico esquerdo.

O proxy não depende de uma única forma de receber teclado. A cada `retro_input_poll` ele combina três fontes do frontend: eventos `KEYDOWN/KEYUP` do `RETRO_ENVIRONMENT_SET_KEYBOARD_CALLBACK`, leitura direta `RETRO_DEVICE_KEYBOARD` e D-pad `RETRO_DEVICE_JOYPAD` já mapeado pelo RetroArch. O analógico X também é consultado nesse mesmo ciclo. A borda de pressionamento cria um pedido explícito de mudança de faixa; manter a tecla pressionada não repete a manobra. A cada frame, o controlador calcula o centro da faixa-alvo usando os limites do asfalto medidos na mesma altura do carro no frame Stella. Se o carro real ainda estiver fora da zona de tolerância, o proxy injeta LEFT ou RIGHT no estado Libretro; ao chegar ao centro, retorna NEUTRAL. Isso funciona também quando o jogador solta a tecla antes de completar a manobra e evita o pulso curto de tempo fixo que podia terminar antes de o carro atravessar a pista.

A posição do sprite HD continua ancorada na coordenada detectada no frame atual do Stella (`player_authority=stella_source_x`); só a ROM desloca a hitbox real. O controlador não move a arte separadamente. O override privado da ROM mantém `input_player1_b = "z"`, `input_player1_left = "left"` e `input_player1_right = "right"`; o `retroarch.cfg` global não é alterado.

## Como abrir Enduro com Evolução IA

Feche o RetroArch caso esteja aberto. Extraia este ZIP na raiz `D:\Github\UGEE`, mantendo as pastas.

Abra o PowerShell em `D:\Github\UGEE` e execute **somente**:

```powershell
.\scripts\Start-Enduro-Evolucao.ps1
```

O script procura a ROM Enduro na pasta `roms\atari2600` e valida o SHA-256 conhecido:

`70EBDFB9F001A309E467C01FD07F1FAE2B61DA2FE3AE52DF850F7FA2C0094860`

Também pode indicar a ROM explicitamente:

```powershell
.\scripts\Start-Enduro-Evolucao.ps1 -RomPath '.\roms\atari2600\Enduro (1983) (Activision-Dactar) (PAL-M) [!].a26'
```

Para outra edição da ROM, informe também o SHA-256 esperado com `-ExpectedRomSha256`. O padrão protege contra abrir acidentalmente outro jogo/arquivo.

A cada inicialização, o script força a compilação **somente da DLL da ponte Libretro**, usando o Visual Studio Build Tools já instalado. Isso evita que uma DLL antiga seja reutilizada por diferença de data/hora do arquivo. Não executa `npm`, não compila Tauri, não pede `cargo build`, não substitui `RetroArch\cores\stella_libretro.dll` e não modifica `RetroArch\retroarch.cfg`.

Ao fechar o RetroArch, o log fica em:

`%LOCALAPPDATA%\UGEE\logs\ugee-stella-evolution.log`

Procure `Assets Enduro carregados` e `proxy dll=`. Se a sessão não abrir ou a tela continuar original, envie o erro do PowerShell e as últimas linhas desse log.

## Organização dos arquivos

Os arquivos específicos do jogo ficam agrupados em `emuladores\atari2600\evolution\enduro\`:

- `live\assets\`: cenário e sprites RGBA usados pelo callback.
- `live\testdata\`: captura F8 de teste do Enduro.
- `referencias\`: prévias e comparações visuais deste jogo.
- `documentacao\`: arquitetura e relatório de validação.
- `retroarch-evolution-<hash>.cfg`: override privado da ROM, gravado diretamente na pasta Enduro.

A ponte C++ da plataforma permanece em `emuladores\atari2600\live-proxy\`; os scripts ficam na pasta `scripts\` já existente. Os logs vão para `%LOCALAPPDATA%\UGEE\logs\`.

O pacote não cria `referencias`, `docs`, `graphics-profiles` ou `userdata` na raiz. O script de inicialização move os arquivos Enduro conhecidos das pastas `referencias` e `docs` da versão anterior para dentro do jogo; os arquivos antigos duplicados são substituídos pelos que acompanham este pacote. Pastas antigas só são removidas quando ficam vazias. Arquivos desconhecidos são preservados, e a pasta `userdata` existente nunca é tocada.

## Pré-visualizações incluídas

- `emuladores\atari2600\evolution\enduro\referencias\enduro-controles-teclado-real.gif`: teste visual produzido com KEYDOWN/KEYUP de seta esquerda, sem tecla e seta direita.
- `emuladores\atari2600\evolution\enduro\referencias\enduro-controles-teclado-real.png`: comparação dos três estados de entrada pelo teclado real do callback Libretro.
- `emuladores\atari2600\evolution\enduro\referencias\enduro-captura-real-pelo-callback.png`: captura F8 real do Enduro processada pelo callback C++ (estado de pista reta).
- `emuladores\atari2600\evolution\enduro\referencias\enduro-callback-tres-estados.gif`: demonstração de curva esquerda/reta/curva direita; os frames de curva são entradas de teste com bordas deslocadas.
- `emuladores\atari2600\evolution\enduro\referencias\enduro-controle-tres-estados-na-reta.gif`: demonstração de esquerda/centro/direita com a pista mantida reta.

As prévias foram geradas pelo callback C++ com um core Libretro de teste que reproduz a captura real do Enduro. Elas validam a composição e os estados visuais; não são uma gravação de uma partida no Stella de produção.

## Testes executados

A validação agora envia eventos de teclado reais ao callback registrado pelo proxy. Os testes cobrem três formas de entrada independentes: eventos KEYDOWN/KEYUP, polling de `RETRO_DEVICE_KEYBOARD` e setas mapeadas para `RETRO_DEVICE_JOYPAD`. Também verificam o percurso sequencial centro → esquerda → centro → direita.

Comandos executados em uma pasta de build limpa:

```powershell
python -m unittest -v .\teste\python\test_proxy_live.py
ctest --test-dir <pasta-build> --output-on-failure
```

Os testes desta revisão foram ajustados para garantir que um adversário próximo do jogador não seja descartado como se fosse parte do carro do jogador e que o desenho não se desloque sem movimento confirmado no frame Stella. A suíte integrada e a build nativa precisam ser executadas no ambiente UGEE, pois a captura Enduro, os assets de runtime e os arquivos CMake/host de teste não acompanham o ZIP de correção.

A validação cobre:

- callback oficial de teclado aceito pelo frontend Libretro;
- leitura direta de LEFT/RIGHT via `RETRO_DEVICE_KEYBOARD`;
- leitura de LEFT/RIGHT via RetroPad já mapeado pelo RetroArch;
- `←` e `→` enviados ao core e ausência de deslocamento visual artificial quando o frame Stella permanece parado;
- confirmação de que a posição visual do jogador continua ancorada no X detectado no frame Stella;
- `Z` retornando Fire/RetroPad B (acelerador do Enduro);
- contrato Libretro e saída XRGB8888 640×912 (pitch 2560);
- uma única mudança por pressionamento, com retorno à pose reta;
- geometria da pista e altura do carro preservadas.

A compilação C++ e a sessão interativa com Stella de produção ainda precisam ser executadas no Windows do usuário para validar esta revisão.

## O que ainda não foi verificado

Não foi possível executar PowerShell, Visual Studio Build Tools, RetroArch ou Stella de produção neste ambiente. Portanto, ainda não afirmo que a DLL MSVC foi compilada nem que a partida real no Windows já foi aberta com a ponte. O comando acima é a etapa de verificação real no seu PC. A integração final do seletor de quatro perfis dentro da interface Tauri será concluída depois que esta ponte for confirmada com Stella real.


## Sincronização de faixa e colisão visual — revisão anti-fantasma

O proxy envia os comandos de direção ao Stella, mas não desloca a arte HD por conta própria. O carro só muda de posição na tela quando a coordenada do carro no frame Stella muda (`player_authority=stella_source_x`). Isso mantém o desenho visual coerente com a hitbox real do jogo.

Para os adversários, a detecção de componentes genéricos saturados/metálicos roda antes da busca pelas quatro cores calibradas. Assim, quando ambas identificam o mesmo carro, a caixa maior da carroceria é preservada e a pequena mancha de cor não reduz o rival a um sprite minúsculo. A busca por cores calibradas usa tolerância RGB de ±16 por canal e funciona como fallback para sprites fragmentados.

O filtro de duplicidade do jogador foi restringido: um candidato só é tratado como o próprio jogador quando as caixas de origem são quase coincidentes (IoU ≥ 0,55 e centros próximos). A sobreposição parcial não elimina mais o adversário. Os rivais são desenhados depois do jogador para que não fiquem escondidos quando chegam à mesma região da tela.

### Escala HD dos adversários — revisão v5

A captura mais recente mostrou que os adversários eram identificados, mas permaneciam muito pequenos em relação ao carro HD do jogador. A causa era a escala antiga, que ampliava a caixa nativa do rival apenas pela proporção fixa do frame (160→640), enquanto o carro do jogador recebia uma ampliação adicional para a arte HD.

Agora cada rival usa a mesma ampliação efetiva calculada pela relação entre a largura nativa do jogador e a largura HD desenhada naquele frame. A dimensão resultante é limitada pela largura local de sua faixa (entre 56% e 84% da faixa), para manter os carros dentro do asfalto. A altura usa a proporção do próprio sprite HD do adversário, em vez da altura minúscula da caixa Atari. Como a largura da faixa aumenta em direção ao jogador, o tamanho visual também cresce com a profundidade; a posição X/Y continua ancorada no componente detectado pelo Stella.

Com `UGEE_ENDURO_DEBUG_COLLISION=1`, o log deve mostrar `rival_scan`, `generic_candidates`, registros `collision_visual_box rival=...`, `scale_mode=depth_to_player_perspective (v8)`, `lane_width`, `rival_sprite_aspect` e `draw_layer=after_player`. Se ocorrer uma colisão e `rival_scan` mostrar `rendered=0`, envie o log e uma captura do instante: isso indica que o frame recebido do Stella não entregou ao detector um componente que possa ser desenhado.

**Validação desta entrega:** o teste Python passou em `py_compile` e o JSON de validação foi validado. A build C++ e a suíte integrada não foram executadas porque o ZIP não contém os arquivos CMake/host, o header Libretro, a captura de teste e os assets de runtime. A confirmação final ainda precisa ser feita no Windows com RetroArch/Stella.


## Revisão v6 — detecção na zona de contato e expiração de falsos carros

A captura do usuário mostrou dois sintomas distintos: sprites adversários permaneciam parados na composição e havia colisão do Stella sem o adversário correspondente visível. A inspeção da v5 identificou que a procura por rivais terminava em 86% da altura do frame fonte, embora a região do jogador e do contato ficasse na parte inferior. Um rival que descesse além desse limite deixava de ser desenhado, apesar de a ROM continuar processando a colisão.

A busca por adversários e o perfil de limites da pista agora alcançam 91% da altura do frame. A detecção do jogador mantém sua janela própria para não confundir a carroceria azul com um rival. Componentes quase neutros precisam ter dimensões, densidade e proporção de veículo; isso rejeita linhas tracejadas e marcações verticais que antes podiam virar carros prata.

Foi adicionado rastreamento temporal de candidatos. O primeiro quadro ainda pode exibir o veículo, mas o componente precisa demonstrar deslocamento horizontal ou avanço vertical para continuar sendo considerado adversário. Candidatos imóveis são suprimidos após 24 quadros; tracks desaparecem depois de mais de 3 quadros sem observação. O sprite só é composto com a observação presente no frame atual — nenhum carro antigo é mantido por cache.

O log detalhado agora registra `rival_candidate_suppressed stationary` e `motion_tracks`. Foram acrescentados testes para a zona inferior de contato e para expiração de candidato parado. A colisão real continua pertencendo à ROM/ao Stella; esta revisão corrige a representação visual dos veículos detectáveis, não modifica a física do jogo.


## Revisão v8 — controle por feedback das três faixas e escala de profundidade

A revisão anterior reconhecia os três alvos no estado lógico, mas ainda dependia de um pulso de direção com duração fixa. O carro podia não atravessar o bastante para chegar à faixa esquerda, e o estado lógico podia divergir do X real do Stella.

Agora o alvo é tratado como uma posição física no asfalto: esquerda = 1/6, centro = 1/2 e direita = 5/6 da largura medida na altura do jogador. A cada frame, o controlador compara o X detectado do carro no Stella com o centro da faixa-alvo. Ele mantém LEFT ou RIGHT ativo enquanto o carro estiver fora da zona morta (5,5% da largura total da pista) e envia NEUTRAL assim que alcançar a faixa. O comando continua após soltar a tecla, mas um único pressionamento só avança uma faixa; para ir da esquerda à direita ou vice-versa, são necessários dois toques separados. A posição visual continua vindo do frame Stella, sem deslocamento artificial.

A escala dos adversários agora usa a distância entre o horizonte e a linha inferior real do jogador como referência. No horizonte, o veículo aparece com aproximadamente 4,5% do tamanho de referência; cresce com uma curva de profundidade de expoente 1,72 e chega a até 97% da largura do jogador na zona de contato, limitado a 94% da largura da faixa local. Isso remove o tamanho mínimo fixo que fazia os carros distantes parecerem grandes demais e reduzia o tempo de reação.

Para diagnosticar, `UGEE_ENDURO_DEBUG_COLLISION=1` agora inclui `lane_controller lane=... target_x=... drive=LEFT|RIGHT|NEUTRAL` e `collision_visual_box rival=... depth=... perspective_factor=...`. Se o alvo for alterado, mas o carro real não mudar de X, o log mostra se o proxy está enviando a direção esperada ou se o core não está aplicando a entrada.
