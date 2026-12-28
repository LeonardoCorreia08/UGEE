# ugee-renderer

Motor gráfico do UGEE, responsável pelo Bloco 5 (wgpu/WGSL).

## Recursos visuais

- Os quatro perfis gráficos oficiais são `Original`, `Aprimorado HD`, `CRT Clássico` e `Evolução` (`VisualProfile`).
- `GpuCompositor` aplica os efeitos de composição; o WGSL consome contraste, nitidez, máscara RGB e modulação espacial de fósforo, além dos efeitos anteriores.
- `SpriteAtlasManifest` valida o manifesto produzido pelo pipeline Python do Bloco 6: versão, caminhos relativos, limites, pivôs, IDs, metadados de animação e sobreposição de regiões.
- `GpuSpriteAtlas` recebe a imagem da atlas já decodificada em RGBA8 (`FrameImage`) e associa o manifesto validado.
- `GpuSpriteRenderer::render_sprite` desenha um sprite por ID; `render_animation_frame` resolve um frame zero-based de uma animação.
- `GpuSpriteRenderer::render_sprites` envia um lote de até 4096 sprites em uma render pass, uma textura/atlas e uma submissão à GPU, preservando a ordem das camadas. O chamador fornece destino, escala e temporização; a lógica específica do jogo continua fora do renderer.

O campo `texture` do manifesto é um `logical_id` do `PackageManager`, não um caminho físico direto após a instalação `.ugeehd` (o empacotador remapeia os caminhos internos). O desktop/runtime resolve o logical ID, decodifica o PNG e entrega a imagem como `FrameImage`. A ferramenta Python `sprite validate` verifica o hash do PNG antes do empacotamento; o PackageManager também verifica o hash do asset instalado. O renderer confere dimensões reais do `FrameImage` contra o manifesto.

## Testes

```powershell
cargo test -p ugee-renderer
```

Os testes de shader usam Naga para validar sintaxe e semântica WGSL. Os testes de atlas cobrem bounds, pivôs, UVs em centros de texel e sequenciamento de animações.
