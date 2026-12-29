# Sincronização visual e adversários visíveis — Enduro

## Objetivo desta revisão

Corrigir a situação em que o Stella registrava uma colisão, mas o adversário não aparecia claramente na composição HD. A revisão também elimina uma filtragem excessiva que podia remover um rival quando ele se aproximava do carro do jogador.

## Causa encontrada

O detector genérico comparava a caixa de cada candidato com a caixa do jogador e descartava o candidato quando apenas 20% da menor caixa se sobrepunha. Essa regra era ampla demais: um adversário que chegasse junto ao jogador podia ser classificado como parte do próprio carro e desaparecer exatamente no momento do contato.

Além disso, os rivais eram desenhados antes do jogador. Quando o adversário se aproximava e as duas imagens ocupavam a mesma região, o sprite HD do jogador podia encobrir o rival, dando a impressão de colisão com um carro invisível.

## Correções aplicadas

1. **Filtro do jogador mais restrito:** o proxy só descarta um candidato genérico classificado como prata como sendo o próprio jogador quando as caixas têm alta interseção sobre união (IoU ≥ 0,55) e centros praticamente coincidentes. Candidatos coloridos e candidatos das paletas calibradas nunca são eliminados por estarem próximos do jogador. A regra antiga de 20% de sobreposição foi removida.
2. **Rivais em primeiro plano no contato:** os sprites adversários agora são compostos depois do sprite do jogador. Quando as caixas se aproximam ou se sobrepõem, o adversário não fica escondido atrás do carro HD.
3. **Paleta tolerante:** a procura pelas cores calibradas aceita variação RGB de até 16 níveis por canal, reduzindo falhas por diferenças de paleta/formato do Stella.
4. **Caixa completa antes da cor isolada:** o detector genérico de componentes saturados/metálicos é executado primeiro para obter a maior caixa conectada do veículo. As quatro cores calibradas (amarelo, verde, vermelho e prata) só entram depois como fallback para sprites fragmentados. Isso impede que uma pequena mancha de cor reserve uma caixa minúscula e esconda a carroceria inteira.
5. **Limites da pista:** cada candidato precisa ter sobreposição espacial suficiente com o asfalto medido por scanline ou com a geometria de perspectiva de fallback. Componentes no gramado continuam sendo rejeitados.
6. **Jogador alinhado ao core:** a coordenada horizontal do carro HD vem da posição detectada no frame atual do Stella (`player_authority=stella_source_x`). O proxy não desloca apenas a arte para outra faixa enquanto a hitbox original permanece em outra posição.
7. **Diagnóstico:** com `UGEE_ENDURO_DEBUG_COLLISION=1`, o log registra `rival_scan`, `generic_candidates`, `collision_visual_box rival=...`, `detector=generic|palette`, `draw_layer=after_player`, caixas de origem/saída, limites do asfalto e eventuais candidatos ignorados como o mesmo componente do jogador.

## O que esta camada não faz

A colisão de gameplay continua sendo decidida pela ROM original executada pelo Stella. O proxy não lê um evento oficial de colisão do TIA nem substitui a física original. Ele detecta os veículos visíveis no frame Stella e os substitui por sprites HD. Portanto, esta revisão melhora a correspondência visual e evita ocultar adversários detectados, mas não pode garantir a identificação de um veículo que não esteja presente nos pixels recebidos do core.

A mira vermelha de contato e a permanência por 45 frames também não fazem parte desta revisão.

## Testes adicionados/ajustados

- Adversário deslocado para a região do jogador continua produzindo uma caixa visual registrada.
- O log confirma `draw_layer=after_player` para que o rival possa ser visto mesmo na região sobreposta.
- Com frame Stella estático, pressionar esquerda/direita não desloca apenas a arte HD para longe da hitbox original.
- Paleta adversária desconhecida percorre o detector genérico de fallback.
- Componentes artificiais fora do asfalto continuam rejeitados.

**Estado da validação:** a sintaxe Python foi verificada com `py_compile`. A compilação C++ e a suíte integrada não foram executadas neste pacote porque o ZIP recebido não inclui `libretro_min.h`, `CMakeLists.txt`, o host de teste, a captura `live/testdata/enduro-capture.png` e os assets `live/assets`. A confirmação final exige recompilar a DLL no Windows e observar uma partida real com Stella.


## Revisão v5 — escala dos adversários (histórico; substituída pela v8)

A captura do usuário mostrou adversários visíveis, porém pequenos demais em relação ao carro HD do jogador. O motivo era a utilização de `source_width * OUT_W / source_width_frame` para os rivais, enquanto o carro do jogador recebia uma ampliação HD adicional.

A composição agora calibra os rivais pela ampliação efetiva do carro do jogador no mesmo frame e limita a largura resultante à faixa local do asfalto (56% a 84%). A altura é derivada da proporção do sprite HD do rival. A coordenada e a profundidade continuam sendo projetadas a partir da caixa original detectada no Stella; a colisão da ROM não é alterada.

Os testes atualizados verificam a escala calibrada, a proporção do sprite e o aumento de tamanho quando o adversário se aproxima (sua faixa projetada fica mais larga).


## Revisão v6 — detecção na zona de contato e expiração de falsos carros

A captura do usuário mostrou dois sintomas distintos: sprites adversários permaneciam parados na composição e havia colisão do Stella sem o adversário correspondente visível. A inspeção da v5 identificou que a procura por rivais terminava em 86% da altura do frame fonte, embora a região do jogador e do contato ficasse na parte inferior. Um rival que descesse além desse limite deixava de ser desenhado, apesar de a ROM continuar processando a colisão.

A busca por adversários e o perfil de limites da pista agora alcançam 91% da altura do frame. A detecção do jogador mantém sua janela própria para não confundir a carroceria azul com um rival. Componentes quase neutros precisam ter dimensões, densidade e proporção de veículo; isso rejeita linhas tracejadas e marcações verticais que antes podiam virar carros prata.

Foi adicionado rastreamento temporal de candidatos. O primeiro quadro ainda pode exibir o veículo, mas o componente precisa demonstrar deslocamento horizontal ou avanço vertical para continuar sendo considerado adversário. Candidatos imóveis são suprimidos após 24 quadros; tracks desaparecem depois de mais de 3 quadros sem observação. O sprite só é composto com a observação presente no frame atual — nenhum carro antigo é mantido por cache.

O log detalhado agora registra `rival_candidate_suppressed stationary` e `motion_tracks`. Foram acrescentados testes para a zona inferior de contato e para expiração de candidato parado. A colisão real continua pertencendo à ROM/ao Stella; esta revisão corrige a representação visual dos veículos detectáveis, não modifica a física do jogo.


## Correção de navegação nas três faixas — v7

A borda de entrada agora considera qualquer mudança para uma direção não neutra, e não somente a transição neutro→direção. Isso evita perder o comando esquerdo quando o jogador troca diretamente de direita para esquerda entre duas consultas do frontend. Manter a mesma direção pressionada não gera comandos repetidos. A posição do carro continua vindo do frame do Stella; o proxy apenas encaminha o comando físico e não desloca o sprite independentemente.


## Revisão v8 — feedback de faixa e perspectiva dos adversários

O estado lógico de faixa da v7 não controlava por si só o deslocamento físico: ele apenas registrava o alvo e aplicava um pulso temporizado. A v8 substitui esse pulso por controle de feedback. A geometria local do asfalto é medida na altura do centro do jogador no frame Stella; os alvos são 1/6, 1/2 e 5/6 da largura da pista. A direção LEFT/RIGHT é entregue ao estado Libretro até o centro real do carro entrar numa zona morta de 5,5% da largura da pista. Quando chega, o controle retorna NEUTRAL. A arte HD continua sendo renderizada no X original do Stella, portanto não se desloca separada da hitbox.

A escala de cada rival é calculada em relação à profundidade do jogador: `depth = (rival_bottom - horizon) / (player_bottom - horizon)`, limitada a [0,1]. O fator é `0.045 + 0.925 * depth^1.72`; a largura é limitada pelo próprio tamanho HD do jogador e por 94% da faixa local. Assim o carro começa pequeno no horizonte e cresce progressivamente até quase o tamanho do jogador no contato.

Logs novos:
- `lane_controller lane=ESQUERDA|CENTRAL|DIREITA ... drive=LEFT|RIGHT|NEUTRAL`
- `collision_visual_box rival=... scale_mode=depth_to_player_perspective depth=... perspective_factor=...`

A validação nativa e a partida de produção ainda precisam ser feitas no Windows com o Stella real. A ROM permanece responsável pela colisão e pela coordenada real do carro.
