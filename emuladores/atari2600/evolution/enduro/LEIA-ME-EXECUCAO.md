# UGEE — Enduro Evolução IA (ponte de vídeo em tempo real)

## O que esta etapa entrega

Esta etapa adiciona uma ponte C++ no contrato Libretro entre RetroArch/Stella e a composição gráfica do UGEE. O RetroArch continua sendo o frontend; a ponte carrega o `stella_libretro.dll` original por dentro e recebe os frames pelo callback `retro_video_refresh_t`.

Em cada frame, a ponte:

1. recebe a imagem do Stella;
2. detecta o traçado da pista pelas bordas visuais;
3. compõe cenário e pista em 640×912;
4. substitui os veículos detectados por monopostos F1 vistos por trás;
5. seleciona a pose esquerda, reta ou direita do jogador;
6. lê a pontuação do frame original e a coloca no HUD;
7. encaminha a imagem composta ao RetroArch.

O áudio e os callbacks de controle continuam encaminhados ao core Stella. A ROM e o `stella_libretro.dll` original não são modificados.

### Curva da pista e direção do controle são estados separados

- Se o frame do jogo indicar curva à esquerda, a pista é desenhada curvada à esquerda e o jogador usa a pose traseira 3/4 esquerda.
- Se indicar reta, a pista permanece reta e o carro usa a vista traseira centralizada.
- Se indicar curva à direita, a pista é desenhada curvada à direita e o jogador usa a pose traseira 3/4 direita.
- Em uma reta, pressionar esquerda/direita muda somente a pose e a posição do carro. Não curva o asfalto artificialmente.

O HUD mostra a pontuação lida do frame. Não inventa velocidade, marcha ou estágio.

### Controles do teclado (capturados diretamente pelo proxy)

- `Z`: acelerar — é injetado como Fire / RetroPad B do Stella.
- `←`: mover exatamente uma faixa para a esquerda.
- `→`: mover exatamente uma faixa para a direita.
- Solte a seta após cada troca antes de pressionar novamente. Segurar a seta não repete a manobra.
- Controle físico: D-pad esquerdo/direito ou eixo X do analógico esquerdo.

O proxy não depende de uma única forma de receber teclado. A cada `retro_input_poll` ele combina três fontes do frontend: eventos `KEYDOWN/KEYUP` do `RETRO_ENVIRONMENT_SET_KEYBOARD_CALLBACK`, leitura direta `RETRO_DEVICE_KEYBOARD` e D-pad `RETRO_DEVICE_JOYPAD` já mapeado pelo RetroArch. O analógico X também é consultado nesse mesmo ciclo. A borda de pressionamento cria um pedido explícito de mudança de faixa; manter a tecla pressionada não repete a manobra. Isso evita que o carro fique centralizado quando um driver do RetroArch não emite o callback de teclado, mas fornece estado via `input_state`.

Os pedidos são aplicados no compositor e ficam enfileirados se o monoposto ainda estiver concluindo uma manobra. Assim, cada novo toque completo pode levar o carro de centro → esquerda → centro → direita. O override privado da ROM mantém os vínculos `input_player1_b = "z"`, `input_player1_left = "left"` e `input_player1_right = "right"` como compatibilidade; o `retroarch.cfg` global não é alterado.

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

Resultado atual: **20 testes Python aprovados e 8 testes CTest aprovados**. O CTest cobre callback geral, callback de setas esquerda/direita, acelerador Z, polling direto do teclado para esquerda/direita e mapeamento teclado→RetroPad para esquerda/direita. O mock Stella consulta JOYPAD LEFT, RIGHT e B e registra o que recebeu.

A validação cobre:

- callback oficial de teclado aceito pelo frontend Libretro;
- leitura direta de LEFT/RIGHT via `RETRO_DEVICE_KEYBOARD`;
- leitura de LEFT/RIGHT via RetroPad já mapeado pelo RetroArch;
- `←` movendo o monoposto para uma faixa à esquerda e `→` para uma à direita, mesmo sem o core solicitar o D-pad por conta própria;
- percurso sequencial centro → esquerda → centro → direita, com uma faixa por toque;
- `Z` retornando Fire/RetroPad B (acelerador do Enduro);
- contrato Libretro e saída XRGB8888 640×912 (pitch 2560);
- uma única mudança por pressionamento, com retorno à pose reta;
- geometria da pista e altura do carro preservadas.

A compilação nativa CMake/g++ foi aprovada. A compilação MSVC e a sessão interativa com Stella de produção ainda precisam ser confirmadas no Windows do usuário.

## O que ainda não foi verificado

Não foi possível executar PowerShell, Visual Studio Build Tools, RetroArch ou Stella de produção neste ambiente. Portanto, ainda não afirmo que a DLL MSVC foi compilada nem que a partida real no Windows já foi aberta com a ponte. O comando acima é a etapa de verificação real no seu PC. A integração final do seletor de quatro perfis dentro da interface Tauri será concluída depois que esta ponte for confirmada com Stella real.


## Controle de três faixas — Evolução IA

A pista é dividida em três faixas utilizáveis: esquerda, central e direita. Cada pressionamento de esquerda/direita (setas ou direcional do controle) move o monoposto exatamente uma faixa, com interpolação suave ao longo de 10 frames. Segurar o comando não provoca saltos repetidos; para avançar outra faixa é necessário soltar e pressionar novamente. A posição final fica memorizada: esquerda, centro ou direita.

Durante a mudança, o proxy usa a pose traseira 3/4 correspondente ao sentido do movimento. Ao concluir, o carro volta automaticamente à pose traseira central (reto) e permanece na faixa escolhida. A geometria da pista continua sendo detectada do frame do jogo e não é alterada pelo comando de direção.

O sprite do jogador é desenhado com a base no último scanline da pista (`y=767` na saída 640×912); o HUD começa em `y=768`. Uma sombra discreta sob os pneus ajuda a integrar o carro ao asfalto, sem criar borda elevada ou sensação de flutuação.

A pista começa em `y=420`, exatamente na primeira linha de gramado do cenário `scene-base.png`; ela não invade o céu ou as montanhas. O terreno verde permanece horizontal e a pista se alarga em perspectiva no mesmo plano do chão, sem aparência de rampa ou subida para o céu.

Pré-visualizações geradas pelo callback C++ com core mock e captura real de referência ficam em `referencias/enduro-tres-faixas.png` e `referencias/enduro-troca-de-faixa.gif`. Essas imagens validam a composição e a sequência de entrada; a confirmação final ainda é a execução com Stella real no Windows.


## Correção do carro que permanecia no centro

A versão anterior dependia de o core interno consultar o D-pad para descobrir a direção visual; alguns caminhos de entrada do RetroArch não entregavam esse estado ao compositor. A versão atual lê o estado de entrada diretamente no ciclo `retro_input_poll` do frontend e cria um pedido de mudança de faixa independente das consultas de input feitas pelo Stella. A mudança só é iniciada no flanco (pressionou depois de estar solto), é aplicada ao estado X do monoposto e pode ser enfileirada até a manobra anterior terminar.

Prévia do percurso centro → esquerda → centro → direita: `referencias/enduro-movimento-faixas.gif` e `referencias/enduro-movimento-tres-faixas.png`. As prévias são produzidas com o host Libretro de teste e a captura real do Enduro; ainda não representam validação interativa no RetroArch/Stella de produção.


## Correção de sincronização visual das colisões

A colisão continua sob autoridade do jogo original executado pelo Stella. O compositor não cria hitboxes próprias nem muda a lógica da ROM. Ele detecta os limites dos veículos no frame de origem e posiciona os monopostos remasterizados usando a mesma caixa projetada.

A versão anterior acrescentava 4 pixels de origem à largura de cada carro antes da ampliação, o que criava até 16 pixels extras na saída 4× e fazia o jogador perceber impactos antes de os veículos parecerem se tocar. A margem artificial foi removida. A largura agora é a largura detectada no frame original × 4; a altura usa a projeção dos limites superior e inferior do mesmo frame. O desenho da arte F1 é ajustado à caixa projetada, em vez de aumentar a área visual além dela.

O detector de curva mede somente as linhas livres da pista e não usa os pneus/carrocerias como bordas. Todos os componentes de carros adversários detectados são desenhados na própria coordenada e profundidade do frame; eles não são deslocados para centros de faixa estimados. O jogador usa a âncora detectada do carro original.

As verificações cobrem: deslocamento horizontal do adversário (8 px de origem → 32 px na saída), deslocamento de profundidade, ausência de falsa curva provocada pelo movimento de um carro, caixas de jogador/adversário sem expansão artificial e correspondência de sobreposição entre as caixas de origem e as caixas remasterizadas.

Prévia: `referencias/enduro-colisao-alinhamento.png`. Os dois quadros usam frames de teste derivados da captura do Enduro; o segundo desloca o adversário no frame de origem para demonstrar a correspondência das caixas. Não representa uma colisão capturada em gameplay real.
