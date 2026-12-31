# Bloco 9 — AGE (Autonomous Graphics Enhancement)

Implementação opt-in para frames de software fornecidos pelo host autorizado.
Não modifica ROM, áudio, controles nem estado do core. A API Rust usa
`FrameImage`, fila limitada (um frame pendente) e sequência; o host deve
descartar um resultado atrasado e manter o frame original.

## Seis subsistemas

| Subsistema | Implementação |
| --- | --- |
| Vision | Captura RGBA8/XRGB8888/RGB565/0RGB1555 com pitch, análise amostrada de paleta e frequência de bordas. |
| Instant | Nearest/bicubic, Scale2x adaptativo, preservação alfa e margens; escalas 2x/4x. |
| Neural | Inferência assíncrona opcional ESPCN local; seleção por estilo/escala, licença, versão e SHA-256; fallback CPU, recorrência exata de tiles. |
| Memory | LRU em bytes, namespace ROM/core/modelo/escala/tile, SQLite opcional com verificação de SHA-256, quota de payload. |
| Guardian | Validação de dimensões, alfa e distorção cromática após redução; rejeição e fallback; borda do tile preservada. |
| Governor | Orçamento temporal, cooldown, fila única, p95/p99 e contadores de cache/rejeição. |

Original e CRT Classic ignoram AGE; Aprimorado HD usa Instant; Evolution usa
Instant e, quando habilitado e disponível, Neural. Os perfis preexistentes
do renderer continuam independentes. A API não aplica shaders CRT.

## Uso e testes

Instale com `python -m pip install -e "./python[test]"` e, opcionalmente,
PyTorch CPU (`python -m pip install --index-url https://download.pytorch.org/whl/cpu "torch>=2.10"`).
Veja `teste/rust/examples/ugee-ai/age_smoke.rs` para abrir uma sessão com
`AgeSession::start`, decodificar um frame, chamar `try_submit`, fazer
`poll` e conferir sequência/perfil. Execute o encerramento fora do loop de render.
O protocolo JSONL também oferece age_open, age_frame, age_status e age_close.
Use SHA-256 real e core real no aplicativo; o exemplo usa dados sintéticos.
O parâmetro authorized_assets é uma declaração do chamador, não uma comprovação
de titularidade. Não são baixados checkpoints nem assets automaticamente.

```sh
PYTHONPATH=python python -m unittest discover -s teste/python -v
cargo fmt --all -- --check
cargo check --workspace --all-targets --locked
cargo test --workspace --locked
cargo run --locked -p ugee-ai --example age_smoke
cargo test --locked -p ugee-renderer --test live_sprite -- --ignored
PYTHONPATH=python python teste/python/benchmark_age.py
```

## Limites reais

Esta é a implementação operacional do núcleo AGE e da ponte de software.
O host ainda precisa conectar a API ao callback de vídeo real e ao renderer
em seu loop de execução. Não há hook automático do RetroArch externo, captura
de VRAM/hardware, reconhecimento semântico de sprites/HUD, rastreamento de
movimento, shader AGE WGSL, painel desktop AGE ou exportação automática
.ugeehd. A quota SQLite limita payloads, não tamanho físico do arquivo.
O orçamento é adaptativo, não uma garantia de deadline; o caminho Python
inclui transferências de frame. O benchmark sintético mede somente
`AgeEngine.process`, não latência ponta a ponta nem FPS de jogo. Checkpoints
não são distribuídos; os testes neurais usam dados e pesos sintéticos.
Validar com jogos e assets autorizados e hardware alvo antes de uso real.
