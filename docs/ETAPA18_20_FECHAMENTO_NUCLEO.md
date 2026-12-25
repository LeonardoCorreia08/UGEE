# UGEE — Fechamento do núcleo Rust (etapas 18–20)

Este pacote consolida as três etapas finais do primeiro marco do núcleo.

## Etapa 18 — Perfis de emuladores

Crate `ugee-emulator`:
- catálogo JSON versionado (`schemaVersion: 1`);
- identificadores únicos de perfis;
- validação da associação entre plataforma, emulador e núcleo;
- restrições opcionais de plataformas e núcleos;
- template opcional por perfil que substitui o template da associação somente no plano de execução;
- a execução continua passando pelo runtime existente, sem shell.

## Etapa 19 — Perfis de controles

Crate `ugee-input`:
- catálogo JSON versionado;
- entradas físicas abstratas: botão, eixo e hat;
- controles lógicos comuns;
- zona morta configurável (0–50%);
- validação de controles lógicos e fontes físicas duplicadas;
- associação opcional por ID de plataforma.

Esta etapa modela e valida configurações. Não enumera joysticks, não lê eventos HID/SDL e não envia comandos ao sistema operacional.

## Etapa 20 — Integração e fechamento

- `ugee-core` resolve perfis de emuladores com as associações já importadas;
- `ugee-core` monta plano de execução com template de perfil, preservando o fluxo de runtime;
- `ugee-core` seleciona perfis de controle compatíveis com a plataforma;
- `ugee-inspect` valida os catálogos por CLI;
- testes de integração garantem que nenhum processo seja iniciado implicitamente.

## Arquivos de exemplo

- `crates/ugee-emulator/tests/fixtures/emulators.sample.json`
- `crates/ugee-input/tests/fixtures/controllers.sample.json`

Os nomes de executáveis, dispositivos e caminhos nos exemplos são ilustrativos. Ajuste-os à instalação real antes de preparar ou iniciar emuladores.

## Validação no Windows

Na raiz `D:\Github\UGEE`:

```powershell
cargo fmt --all
cargo test -p ugee-emulator
cargo test -p ugee-input
cargo test -p ugee-core
cargo test --workspace
cargo build --workspace
```

Validar os catálogos de exemplo:

```powershell
cargo run -p ugee-inspect -- emulators `
  ".\crates\ugee-emulator\tests\fixtures\emulators.sample.json"

cargo run -p ugee-inspect -- input-check `
  ".\crates\ugee-input\tests\fixtures\controllers.sample.json"
```

## Critério de conclusão do primeiro marco

O núcleo inicial cobre importação da configuração, biblioteca, resolução de mídia,
planejamento/runtime/sessões, estado persistente, consulta/indexação, varredura,
reconciliação, proposta/aplicação segura da gamelist, auditoria, perfis de emuladores
e perfis de controles.

A interface gráfica, descoberta real de dispositivos, integrações específicas com
APIs de cada emulador e o recompiler de ROMs permanecem fora deste marco.
