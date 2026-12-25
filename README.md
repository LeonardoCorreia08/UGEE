# UGEE — núcleo Rust inicial

Esta entrega contém o núcleo de domínio, importadores de plataformas/configurações/gamelists e a ferramenta CLI de inspeção.

## Escopo

- `ugee-domain`: modelos centrais de domínio para plataformas, jogos, mídia e catálogos.
- `ugee-platforms`: leitura do `es_systems.cfg`.
- `ugee-config`: leitura do `es_settings.cfg`, com separação global/plataforma/jogo e descarte de valores de credenciais.
- `ugee-library`: leitura de `gamelist.xml`, incluindo jogos, pastas, metadados e referências de mídia.
- `ugee-media`: resolução de caminhos de mídias e inspeção da disponibilidade dos arquivos.
- `ugee-launch`: validação e planejamento de lançamentos.
- `ugee-runtime`: preparação separada de executável/argumentos e início explícito de processos sem shell.
- `ugee-session`: gerenciamento de sessões de processos, estados, espera, encerramento e remoção de sessões concluídas.
- `ugee-orchestrator`: coordenação do fluxo catálogo → plano → comando preparado → sessão de processo.
- `ugee-inspect`: ferramenta CLI para inspecionar dados e exportar JSON.
- `ugee-reconcile`: comparação entre gamelist e scanner, com identificação de correspondências, novos jogos, ausências e conflitos.
- `ugee-sync`: geração de uma proposta XML segura, preservando metadados e sem sobrescrever a gamelist original.

O Ghidra é uma ferramenta externa de engenharia reversa para investigar os executáveis GPBOX. Não faz parte do UGEE. O GPBOX e o EmulationStation são referências para estudar formatos, dados e interface; o UGEE terá implementação própria.

## Requisitos

- Rust e Cargo compatíveis com a edição 2024 (Rust 1.85 ou superior).
- O Rust 1.100.1 usado no ambiente do projeto atende a esse requisito.

## Formatar, testar e compilar

```powershell
cargo fmt --all
cargo test --workspace
cargo build --workspace
```

## Importar plataformas

```powershell
cargo run -p ugee-inspect -- platforms "D:\Github\UGEE\config\es_systems.cfg"
```

## Importar configurações

```powershell
cargo run -p ugee-inspect -- settings "D:\Github\UGEE\config\es_settings.cfg" --systems "D:\Github\UGEE\config\es_systems.cfg"
```

## Importar jogos de uma plataforma

```powershell
cargo run -p ugee-inspect -- games "D:\CAMINHO\saturn\gamelist.xml" --platform saturn --systems "D:\Github\UGEE\config\es_systems.cfg"
```

Exportar o catálogo de jogos:

```powershell
cargo run -p ugee-inspect -- games "D:\CAMINHO\saturn\gamelist.xml" --platform saturn --systems "D:\Github\UGEE\config\es_systems.cfg" --json ".\saturn.games.json"
```

O importador valida se o ID da plataforma existe no `es_systems.cfg`. IDs duplicados são preservados e geram um aviso.

## Segurança

Valores de configurações com nomes relacionados a senha, pass, token, segredo, API key, credencial e ScreenScraperUser são descartados pelo importador. O catálogo registra somente que havia uma configuração sensível, sem armazenar seu conteúdo.

Não versione o `es_settings.cfg` original nem os JSONs locais de inspeção.

## Estrutura

```text
UGEE/
├── Cargo.toml
├── crates/
│   ├── ugee-domain/
│   ├── ugee-platforms/
│   ├── ugee-config/
│   ├── ugee-library/
│   ├── ugee-media/
│   ├── ugee-launch/
│   ├── ugee-runtime/
│   ├── ugee-session/
│   ├── ugee-orchestrator/
│   ├── ugee-state/
│   ├── ugee-query/
│   ├── ugee-index/
│   ├── ugee-scan/
│   ├── ugee-reconcile/
│   ├── ugee-sync/
│   └── ugee-inspect/
└── docs/
```

## Verificar referências de mídia

O comando `media` resolve as referências relativas à pasta que contém o `gamelist.xml`. Pode-se sobrescrever essa base usando `--base`.

```powershell
cargo run -p ugee-inspect -- media "D:\ROMS\saturn\gamelist.xml" --platform saturn --systems "D:\Github\UGEE\config\es_systems.cfg"
```

Exportar o resultado:

```powershell
cargo run -p ugee-inspect -- media "D:\ROMS\saturn\gamelist.xml" --platform saturn --systems "D:\Github\UGEE\config\es_systems.cfg" --json ".\saturn.media.json"
```

O resolver reconhece caminhos relativos, absolutos do sistema, absolutos Windows/UNC e referências iniciadas por `~/` ou `~\\`. Classifica cada destino como arquivo, diretório, ausente, inacessível ou outro tipo.

## Limites desta etapa

O módulo `ugee-media` resolve referências e verifica a disponibilidade dos caminhos, mas não carrega bytes, decodifica imagens, gera thumbnails, reproduz vídeos, faz downloads ou executa emuladores. Ele não canonicaliza caminhos nem remove segmentos `..`.


## Etapa 5 — planejamento de execução (`ugee-launch`)

O módulo `ugee-launch` combina uma plataforma, uma entrada de jogo e uma
escolha explícita de emulador/núcleo em um `LaunchPlan` validável.

Responsabilidades desta etapa:
- validar se a entrada é um jogo, não uma pasta;
- validar se o emulador pertence à plataforma;
- exigir/validar núcleo quando o emulador declara núcleos;
- escolher o comando específico do emulador quando existir, ou usar o
  comando padrão da plataforma;
- identificar placeholders conhecidos (`%SYSTEM%`, `%EMULATOR%`, `%CORE%`,
  `%ROM%`, `%BASENAME%`) e deixar variáveis de runtime pendentes;
- alertar quando a extensão do jogo não está declarada pela plataforma.

Esta etapa **não executa comandos**, não inicia emuladores, não expande
variáveis de ambiente, não interpreta shell e não constrói argumentos
Windows. Essas responsabilidades ficam para uma etapa posterior, depois
da validação deste módulo.

Exemplo:

```powershell
cargo run -p ugee-inspect -- plan `
  "D:\Github\UGEE\config\es_systems.cfg" `
  "D:\ROMS\saturn\gamelist.xml" `
  --platform saturn `
  --rom ".\Panzer Dragoon Saga.cue" `
  --emulator libretro `
  --core mednafen_saturn `
  --json ".\panzer-dragoon-saga.plan.json"
```

Quando um ID de plataforma tiver mais de um registro, o comando exige
`--platform-key` com a chave estável exibida na mensagem de erro.


## Etapa 6 — runtime de lançamento (`ugee-runtime`)

O módulo `ugee-runtime` recebe um `LaunchPlan` e converte o template em
`program` e `args`, sem construir uma linha de shell. A separação ocorre antes
da substituição dos placeholders; assim, um caminho de ROM com espaços
permanece um único argumento.

Placeholders conhecidos são herdados do plano. Placeholders de runtime e
placeholders adicionais devem ser fornecidos explicitamente pela aplicação.
O módulo não expande automaticamente variáveis de ambiente. Valores inseridos
não são processados recursivamente.

### Preparar um plano existente

```powershell
cargo run -p ugee-inspect -- prepare ".\panzer.plan.json" --set "HOME=C:\GPBOX" --json ".\panzer.prepared.json"
```

Repita `--set` para cada placeholder pendente, por exemplo
`--set "CONTROLLERSCONFIG=C:\GPBOX\config\controllers.cfg"` quando o template
utilizar esse nome.

O comando `prepare` apenas gera uma representação JSON do executável e dos
argumentos. **Ele não inicia o emulador.**

### Iniciar processo pela API Rust

A aplicação que consome o núcleo pode chamar `LaunchRuntime::spawn` com o
`PreparedLaunch` e `ExecutionOptions`. Essa chamada inicia explicitamente o
executável indicado, usando `std::process::Command` com `args`; não invoca
`cmd.exe`, PowerShell ou `sh`. O chamador é responsável por decidir quando
autorizar a execução e por gerenciar o processo retornado (`Child`).

Não use `spawn` automaticamente ao abrir uma tela ou selecionar um jogo.
A execução deve ocorrer apenas após uma ação explícita do usuário.


## Etapa 7 — gerenciamento de sessões (`ugee-session`)

`ugee-session` mantém os handles dos processos iniciados explicitamente a partir de
um `PreparedLaunch`. O manager atribui IDs locais e permite:

- iniciar e registrar uma sessão;
- consultar uma sessão sem bloquear (`poll`);
- consultar todas as sessões (`poll_all`);
- aguardar o encerramento (`wait`);
- encerrar à força um processo ainda ativo (`terminate`);
- remover uma sessão já concluída (`forget`).

O estado observado é `running`, `exited` ou `terminated`. O snapshot serializável
contém plataforma, jogo, emulador, núcleo, PID, estado e tempo decorrido; o handle
nativo do processo permanece privado no núcleo.

`terminate` usa o encerramento de processo oferecido por `std::process::Child`,
não um sinal gracioso, e não garante encerrar processos descendentes iniciados
pelo emulador. A aplicação deve decidir explicitamente quando iniciar ou
encerrar uma sessão. A queda do `SessionManager` não encerra automaticamente
os processos.

### Validar o módulo

```powershell
cargo fmt --all
cargo test -p ugee-session
cargo test --workspace
cargo build --workspace
```

Os testes do módulo iniciam apenas o próprio executável de testes como processo
auxiliar. Eles não dependem do GPBOX, de emuladores ou de ROMs reais.


## Etapa 8 — coordenação da aplicação (`ugee-orchestrator`)

O `ugee-orchestrator` integra as etapas anteriores em uma API de aplicação,
sem substituir as responsabilidades dos módulos especializados.

Fluxo exposto por `LaunchCoordinator`:

1. `plan_launch`: seleciona uma plataforma pela chave estável e uma entrada da
   gamelist pelo índice original. Valida se a gamelist pertence à plataforma.
2. `prepare_launch`: delega ao `ugee-runtime` a resolução explícita dos
   placeholders e a separação entre executável e argumentos.
3. `start_session`: inicia o processo somente quando chamado explicitamente
   e registra a sessão por meio de `ugee-session`.
4. `poll_session`, `poll_all_sessions`, `wait_for_session`,
   `terminate_session` e `forget_session`: encaminham o gerenciamento do
   processo ao `SessionManager`.

A seleção da plataforma usa `Platform::stable_key`, não apenas o ID. Isso é
importante porque o catálogo GPBOX preserva registros com IDs repetidos.
A seleção do jogo usa o índice na lista completa de entradas, inclusive
pastas, para não colapsar jogos que compartilhem o mesmo caminho.

### Exemplo de integração em Rust

```rust
use ugee_domain::{GameCatalog, PlatformCatalog};
use ugee_launch::LaunchSelection;
use ugee_orchestrator::LaunchCoordinator;
use ugee_runtime::{ExecutionOptions, RuntimeBindings};

let mut coordinator = LaunchCoordinator::new();

let platform_key = platforms.platforms[0].stable_key();
let selection = LaunchSelection::new("libretro", Some("mednafen_saturn".into()));

let plan = coordinator.plan_launch(
    &platforms,
    &games,
    &platform_key,
    0,
    &selection,
)?;

let mut bindings = RuntimeBindings::new();
bindings.insert("HOME", r"D:\GPBOX");
bindings.insert("CONTROLLERSCONFIG", r"D:\GPBOX\config\controllers.cfg");

let prepared = coordinator.prepare_launch(&plan, &bindings)?;

// Esta chamada inicia o processo. Faça-a somente após ação explícita do usuário.
let session = coordinator.start_session(&prepared, &ExecutionOptions::default())?;
# Ok::<(), Box<dyn std::error::Error>>(())
```

`plan_launch` e `prepare_launch` não iniciam processos. `start_session` inicia
o executável preparado e mantém o respectivo handle no coordenador. Os estados
de sessão continuam sujeitos às regras e limitações documentadas em `ugee-session`.

### Validar o módulo

```powershell
cargo fmt --all
cargo test -p ugee-orchestrator
cargo test --workspace
cargo build --workspace
```

Os testes do coordenador usam catálogos em memória e caminhos fictícios.
Eles não iniciam GPBOX ou emuladores e não exigem ROMs reais.


## Etapa 9 — `ugee-core`

A fachada `ugee-core` oferece uma API de aplicação para a futura interface desktop.
Ela carrega os catálogos de plataformas e configurações, importa bibliotecas,
resolve referências de mídia e delega o fluxo de lançamento ao orquestrador.

A inicialização não inicia processos. O início do emulador exige uma chamada
explícita a `UgeeCore::start_session`.

Consulte `docs/ETAPA9_FACHADA_APLICACAO.md`.


## Etapa 10 — `ugee-state`

O módulo `ugee-state` persiste favoritos, histórico de jogos, última plataforma
e preferências por plataforma em um arquivo JSON versionado, separado das
configurações originais do GPBOX.

Use `UgeeCore::open_with_state` para conectar a persistência. A abertura não
cria nem altera o arquivo até ocorrer a primeira modificação. Consulte
`docs/ETAPA10_PERSISTENCIA_ESTADO.md`.


## Etapa 11 — `ugee-query`

O motor `ugee-query` oferece pesquisa textual, filtros, ordenação e paginação.
Ele preserva os índices originais da gamelist e pode cruzar favoritos e
histórico do `ugee-state`. A fachada `ugee-core` expõe `query_games`.

Consulte `docs/ETAPA11_CONSULTA_BIBLIOTECA.md`.


## Etapa 12 — `ugee-index`

O módulo `ugee-index` cria um índice invertido por trigrams para reduzir os
candidatos de pesquisas textuais. O índice é derivado em memória e validado
contra o catálogo antes do uso. A consulta indexada é integrada ao
`ugee-query` e ao `ugee-core`.

Consulte `docs/ETAPA12_INDICE_BIBLIOTECA.md`.


## Etapa 13 — `ugee-scan`

O módulo `ugee-scan` descobre ROMs no diretório selecionado de uma plataforma,
usando as extensões do catálogo. Gera um `GameCatalog` em memória, com
varredura recursiva opcional, ordem determinística e diagnóstico de leitura.

O scanner é somente leitura e não gera nem modifica `gamelist.xml`. O comando `ugee-inspect scan` permite testar a varredura e exportar o catálogo para JSON.
Consulte `docs/ETAPA13_VARREDURA_BIBLIOTECA.md`.


## Etapa 14 — `ugee-reconcile`

O módulo `ugee-reconcile` compara uma gamelist existente com o resultado do
scanner, identificando jogos correspondentes, novos, ausentes e conflitos de
caminhos duplicados. Gera somente um plano; não altera nem apaga arquivos.

Consulte `docs/ETAPA14_RECONCILIACAO_BIBLIOTECA.md`.


## Etapas 14 e 15 — reconciliar e propor atualização da gamelist

A reconciliação identifica correspondências, novos jogos, jogos ausentes e
conflitos, sem modificar arquivos. A etapa seguinte cria uma proposta XML
separada, preservando metadados existentes e mantendo jogos ausentes por
padrão.

```powershell
cargo run -p ugee-inspect -- reconcile ".\fixtures\saturn\gamelist.xml" ".\saturn.scan.json"
```

```powershell
cargo run -p ugee-inspect -- draft `
  ".\fixtures\saturn\gamelist.xml" `
  ".\saturn.scan.json" `
  --output ".\gamelist.proposta.xml"
```

O comando `draft` exige um destino inexistente e nunca sobrescreve o arquivo
original. Conflitos bloqueiam a geração. Consulte
`docs/ETAPA14_RECONCILIACAO_BIBLIOTECA.md` e
`docs/ETAPA15_PROPOSTA_GAMELIST.md` para regras e exemplos completos.


## Etapa 16 — `ugee-apply`

O módulo `ugee-apply` instala uma proposta de gamelist após validar que o XML
original ainda corresponde ao snapshot salvo no resumo JSON da proposta. Cria
um backup exclusivo, grava o XML em arquivo temporário e mantém um caminho de
rollback durante a substituição. A aplicação é explícita pelo comando
`ugee-inspect apply`; não há sobrescrita de backup existente.

Gere novamente o XML e o resumo JSON com `draft` antes de aplicar uma proposta
criada por uma etapa anterior. Consulte `docs/ETAPA16_APLICACAO_SEGURA.md`.


## Etapa 17 — `ugee-audit`

O módulo `ugee-audit` verifica a integridade referencial de uma gamelist:
caminhos de jogos, duplicatas e referências de mídia. Gera estatísticas e
ocorrências em JSON, sem alterar qualquer arquivo.

```powershell
cargo run -p ugee-inspect -- audit `
  ".\fixtures\saturn\gamelist.xml" `
  --platform saturn `
  --json ".\saturn.audit.json"
```

Consulte `docs/ETAPA17_AUDITORIA_INTEGRIDADE.md` para os controles, severidades
e opções da auditoria.


## Fechamento do núcleo — etapas 18 a 20

Veja `docs/ETAPA18_20_FECHAMENTO_NUCLEO.md` para os perfis de emuladores, perfis de controles, integração final e comandos de validação.


## UGEE Desktop — etapa 21

A aplicação desktop inicial está em `desktop/`. Ela utiliza Tauri 2, Vite e
TypeScript puro e abre o núcleo Rust existente por `ugee-core`.
Consulte `desktop/README.md` para requisitos e execução.


## Desktop UGEE — Etapas 21 e 22

A interface desktop fica em `desktop/` e consome o núcleo `ugee-core` por meio
de comandos Tauri. A etapa atual importa o catálogo de plataformas, seleciona
uma gamelist explicitamente para cada sistema, consulta jogos com paginação e
exibe metadados e disponibilidade de mídia.

No Windows, inicie com `UGEE.bat` na raiz do projeto. O detalhamento está em
[`desktop/README.md`](desktop/README.md) e [`docs/ETAPA22_BIBLIOTECA_JOGOS.md`](docs/ETAPA22_BIBLIOTECA_JOGOS.md).


## Aplicativo Desktop (Tauri)

O aplicativo desktop está em `desktop/`. O guia de instalação e execução está
em [`desktop/README.md`](desktop/README.md).

A partir da Etapa 23, `UGEE.bat` define a raiz do repositório e o desktop
localiza automaticamente `config/es_systems.cfg`, `config/es_settings.cfg` e
`roms/<pasta-da-plataforma>/gamelist.xml`. Para outra localização, configure a
pasta raiz em **Configurações** no aplicativo.

Consulte [`docs/ETAPA23_DETECCAO_AUTOMATICA.md`](docs/ETAPA23_DETECCAO_AUTOMATICA.md)
para os critérios de descoberta e os limites desta integração.
