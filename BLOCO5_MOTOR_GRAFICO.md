# UGEE — Bloco 5: Motor gráfico WGSL + wgpu

**12 etapas globais: 58–69**  
**Crate:** `crates/ugee-renderer`  
**Tecnologia:** Rust + wgpu 31.0.1 + WGSL

## Objetivo

Disponibilizar um motor gráfico independente da camada de janelas, capaz de inicializar a GPU, receber frames RGBA8 dos backends, transferi-los para texturas, compô-los em targets ou superfícies de apresentação, aplicar filtros e efeitos e expor métricas do ciclo gráfico.

## Etapas entregues no código

| Etapa | Implementação | Arquivos principais |
|---:|---|---|
| 58 | Integração wgpu, seleção/diagnóstico de adaptadores, criação de Device e Queue | `config.rs`, `context.rs`, `capabilities.rs` |
| 59 | Núcleo de frames, validação RGBA8, relógio e estatísticas | `frame.rs` |
| 60 | Biblioteca de shaders WGSL embutidos | `shader.rs`, `shaders/compositor.wgsl` |
| 61 | Pipeline de composição, Bind Group Layout e Bind Groups | `pipeline.rs`, `compositor.rs` |
| 62 | Vértices, índices e quad de tela cheia com buffers GPU | `geometry.rs` |
| 63 | Texturas RGBA8, samplers Nearest/Linear e cache com limite | `texture.rs` |
| 64 | Render Targets offscreen, Depth/Stencil e MSAA 1x/4x com resolve | `render_target.rs`, `compositor.rs` |
| 65 | Configuração de Surface, resize, aquisição e apresentação de frames | `presentation.rs`, `context.rs` |
| 66 | Fit, Stretch, Integer Scaling e filtros nearest/linear | `scaling.rs`, `texture.rs` |
| 67 | Scanlines, vinheta CRT, bloom, gamma, saturação, brilho e dithering | `effects.rs`, `shaders/compositor.wgsl` |
| 68 | Reuso de pipeline/geometria/uniform buffer, atualização de textura sem recriação e cache | `compositor.rs`, `texture.rs`, `frame.rs` |
| 69 | Testes de lógica, verificação da fonte WGSL e exemplos de diagnóstico/renderização | `tests/`, `examples/` |

## Arquitetura

```text
ugee-core::graphics
        │
        ▼
   ugee-renderer
        │
        ├── GraphicsContext
        │     ├── Instance
        │     ├── Adapter / GPU capabilities
        │     ├── Device
        │     └── Queue
        │
        ├── FrameImage (RGBA8) / FrameScheduler
        ├── ShaderLibrary (WGSL)
        ├── GpuCompositor / RenderPipeline / BindGroup
        ├── QuadGeometry (vertex + index buffers)
        ├── GpuTexture / TextureCache
        ├── GpuRenderTarget (MSAA + Depth/Stencil)
        ├── ScaleMode + PostProcessSettings
        └── SurfacePresenter (janela fornecida pelo desktop)
```

O crate **não cria nem controla uma janela**. A aplicação desktop fornece o handle de janela a `GraphicsContext::initialize_with_surface`, que seleciona um adaptador compatível com a superfície antes de criar o Device/Queue; isso evita acoplar o núcleo a winit, Tauri ou outro toolkit específico. Para uma janela, use `SurfacePresenter::compositor_config()` ao criar `GpuCompositor`, garantindo formato de superfície, `sample_count = 1` e ausência de attachment Depth/Stencil no caminho de apresentação. A apresentação tenta recuperar automaticamente estados `Lost`/`Outdated` reconfigurando a superfície uma vez.

## Integração com frames dos emuladores

Os backends devem converter o framebuffer em pixels RGBA8 e criar um `FrameImage`:

```rust
let frame = FrameImage::from_rgba8(width, height, &rgba_bytes)?;
```

Para o desktop, crie a superfície antes de selecionar o adaptador para garantir compatibilidade entre GPU e janela:

```rust
let (graphics, surface) = pollster::block_on(
    GraphicsContext::initialize_with_surface(RendererConfig::default(), surface_target)
)?;
let presenter = SurfacePresenter::new(
    surface,
    graphics.adapter(),
    graphics.device(),
    SurfaceSettings { width, height, vsync: true },
)?;
let compositor = GpuCompositor::new(
    graphics.device(),
    presenter.compositor_config(),
)?;
```

`surface_target` representa o handle fornecido pelo toolkit da aplicação desktop. O crate não impõe `winit`, Tauri ou outra dependência de janela.

Para frames contínuos de mesma resolução, crie `GpuTexture` uma vez e use `update_from_frame(&queue, &frame)` em cada frame. Isso reutiliza textura, view e sampler. Para arte estática, capas e overlays, use `TextureCache`.

## Efeitos disponíveis

`PostProcessSettings` permite controlar `scanline_intensity`, `vignette_intensity`, `bloom_intensity`, `gamma`, `brightness`, `saturation`, `bloom_threshold` e `dithering_intensity`. Os parâmetros são sanitizados antes de serem enviados ao uniform buffer. O bloom implementado nesta etapa é um efeito leve de realce por amostragem da vizinhança; não é ainda um pipeline HDR multi-pass de qualidade cinematográfica.

## Configuração e comandos — PowerShell

Na raiz `D:\Github\UGEE`:

```powershell
cargo fmt --all
cargo check --workspace --all-targets
cargo test -p ugee-renderer
cargo test --workspace

# Ou use o script incluído no pacote:
.\validar_bloco5.ps1
```

Diagnóstico real das GPUs instaladas:

```powershell
cargo run -p ugee-renderer --example gpu_diagnostics
```

Smoke test que inicializa a GPU, constrói pipeline WGSL e renderiza um frame offscreen com MSAA 4x e Depth/Stencil:

```powershell
cargo run -p ugee-renderer --example render_smoke

# O script também pode executar os dois exemplos após os testes:
.\validar_bloco5.ps1 -TestarGPU
```

`Cargo.lock` será atualizado pelo Cargo ao resolver as novas dependências do workspace. Não use `--locked` na primeira compilação desta versão.

## Critérios de validação

- [x] Código e interfaces das 12 etapas adicionados ao workspace.
- [x] Integração da API gráfica na fachada `ugee-core::graphics` sem inicialização automática da GPU.
- [x] Testes offline para frames, parâmetros de efeitos, viewport e validação sintática/semântica WGSL com Naga.
- [x] Exemplos para diagnóstico de GPU e renderização offscreen.
- [ ] `cargo fmt`, `cargo check --workspace --all-targets` e `cargo test --workspace` executados no Windows do projeto.
- [ ] Diagnóstico confirma os adaptadores reais e cria `Device`/`Queue`.
- [ ] `render_smoke` executa com sucesso no driver utilizado.
- [ ] Aplicação desktop conectada ao `initialize_with_surface` e apresentação validada visualmente.

**Estado honesto:** implementação do Bloco 5 está incorporada ao código. A validação de compilação, driver e janela precisa ser executada no Windows do projeto, porque este ambiente de criação não dispõe de `rustc`/`cargo` nem das GPUs do computador.
