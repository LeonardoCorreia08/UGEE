# Sincronização visual e colisões — Enduro

## Autoridade da colisão

A ROM original e o core Stella continuam responsáveis por pontuação, movimento, colisões e progressão. A ponte Libretro não calcula colisões substitutas e não altera a ROM. Ela recebe o frame do core, localiza os veículos presentes e desenha os sprites F1 por cima.

## Causa do desalinhamento visual

A versão anterior aumentava a caixa de cada veículo em quatro pixels de origem antes de ampliá-la para 640×912. Na escala horizontal 4×, isso adicionava 16 pixels ao sprite remasterizado sem alterar a área de colisão usada pelo Stella. O resultado era um carro visualmente maior que o veículo que participava da colisão original.

Além disso, os carros eram posicionados em centros de faixa estimados e a detecção de curva podia incluir pixels de pneus próximos às bordas. Isso alterava a posição aparente sem alterar o estado do core.

## Correção aplicada

- A largura do sprite é agora a largura detectada no frame original multiplicada pela escala horizontal 4×, sem padding artificial.
- A altura do sprite é calculada pela projeção dos limites superior e inferior do veículo original, e não pela proporção fixa do PNG F1.
- A origem X/Y de cada adversário vem de seu componente no frame Stella. Todos os componentes detectados para as quatro cores suportadas são desenhados; não se usa centro de faixa inventado.
- A âncora do jogador é detectada no próprio frame do Stella; a última âncora válida é preservada se um único frame não permitir a detecção.
- A detecção da curva usa apenas a região livre da pista, excluindo a área em que os carros e pneus poderiam ser confundidos com bordas.

## Limites e interpretação

A ponte não lê registradores internos de colisão do TIA nem substitui o sistema de colisão do Stella. A correspondência validada é entre as caixas dos veículos detectadas na imagem de origem e as caixas dos sprites remasterizados. A decisão de uma colisão real permanece no Stella.

## Testes

Testes Python: 20 aprovados. Testes CTest: 8 aprovados. A suíte inclui movimentação dos veículos no frame de origem, projeção X/Y, exclusão dos veículos na medição da curva, largura/altura sem margem extra e sobreposição proporcional entre as caixas de origem e as caixas de saída. A compilação nativa foi executada em diretório CMake limpo com GCC.

A validação com MSVC e a confirmação visual durante uma partida com Stella real ainda dependem da execução do usuário no Windows.

## Prévia

`../referencias/enduro-colisao-alinhamento.png` compara um frame com caixas separadas e outro com o adversário deslocado no frame original para se aproximar do jogador. Os retângulos mostram as caixas usadas pelo compositor. São frames de teste sintetizados a partir da captura original, não uma colisão real gravada.
