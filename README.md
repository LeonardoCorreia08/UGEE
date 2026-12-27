# UGEE — Universal Game Engine Environment

<p align="center">
  <img src="assets/brand/ugee-banner.png" alt="Arte de identidade visual do UGEE — Universal Game Engine Environment" width="100%" />
</p>

<p align="center">
  <strong>Um ambiente unificado para organizar, analisar, preparar e executar bibliotecas de jogos.</strong>
</p>

**UGEE (Universal Game Engine Environment)** é um projeto modular que reúne gerenciamento de bibliotecas de jogos, integração com plataformas e emuladores, análise de arquivos binários, infraestrutura de recompilação, processamento gráfico acelerado e recursos de inteligência artificial. O projeto combina um núcleo em Rust com uma aplicação desktop e componentes especializados em C/C++, Python/PyTorch e WGSL/wgpu.

> **Estado do projeto:** desenvolvimento ativo — versão de desenvolvimento `0.1.0`. Os módulos têm níveis diferentes de maturidade e integração. A presença de uma plataforma no catálogo não significa, por si só, que ela já possua emulador nativo ou recompilação completa.

---

## Identidade da marca

- **Nome completo:** UGEE — Universal Game Engine Environment.
- **Nome de uso:** UGEE.
- **Categoria:** ambiente modular para gerenciamento, análise e execução de bibliotecas de jogos.
- **Assinatura:** *Um ambiente. Diferentes plataformas. Uma biblioteca integrada.*
- **Símbolo visual:** um núcleo geométrico em camadas, representando a engine modular, o processamento e a integração entre diferentes sistemas e dispositivos.
- **Paleta visual de referência:** azul-noite `#071426`, ciano elétrico `#00D8F0`, violeta `#8B55E8` e prata `#C8D5E8`.

A identidade visual usa referências a circuitos, hardware, controles, cartuchos e mídia de jogos para comunicar a união entre tecnologias clássicas e ferramentas modernas.

## O que o UGEE faz

O objetivo do UGEE é oferecer uma base integrada para trabalhar com bibliotecas de jogos e seus componentes, em vez de tratar cada tarefa como uma ferramenta isolada.

### Biblioteca e plataformas

- Importa catálogos de sistemas e configurações compatíveis com estruturas usadas por ambientes de emulação.
- Organiza jogos por plataforma e trabalha com metadados, imagens, vídeos e outras referências de mídia.
- Oferece mecanismos de varredura de diretórios de ROMs, leitura de `gamelist.xml`, indexação e pesquisa.
- Mantém recursos de estado da aplicação, favoritos, histórico e perfis de controles e emuladores.
- Prepara planos de inicialização e coordena sessões de execução, sem iniciar processos durante operações que são apenas de planejamento.

### Inspeção e recompilação

- Identifica características de arquivos binários e contêineres compatíveis com os módulos de inspeção.
- Reúne infraestrutura para análise de arquitetura, instruções, regiões de memória, seções, símbolos e fluxo de controle.
- Trabalha com uma representação intermediária (IR), otimizações, geração de código, relocação, ligação e empacotamento.

A cobertura depende do formato, da arquitetura e do alvo. A infraestrutura de recompilação está em evolução e não deve ser interpretada como conversão universal de qualquer ROM ou executável.

### Gráficos e inteligência artificial

- Usa **wgpu/WGSL** para a camada de renderização multiplataforma.
- Detecta recursos de GPU em tempo de execução para os caminhos gráficos compatíveis.
- Integra **Python e PyTorch** para processamento de IA, com seleção de dispositivo e fallback para CPU quando necessário.
- Mantém a base para recursos de aprimoramento visual, reconstrução de texturas e processamento de imagens e frames.

A aceleração gráfica do wgpu e a disponibilidade de CUDA no PyTorch são verificações independentes: uma GPU identificada pelo renderer não significa automaticamente que ela esteja disponível para CUDA.

### Pacotes HD e integração nativa

- Gerencia pacotes gráficos no formato `.ugeehd`, com manifesto e verificação de integridade por SHA-256.
- Inclui uma camada de interoperabilidade C/C++ para integração com bibliotecas e componentes nativos.
- Possui aplicação desktop baseada em **Tauri 2**, com fluxo de empacotamento para Windows (MSI e NSIS).

## O que está sendo desenvolvido agora

O trabalho atual está concentrado em consolidar a experiência desktop e integrar os subsistemas já construídos:

1. **Biblioteca desktop:** aperfeiçoamento da descoberta automática das plataformas presentes na pasta `roms`, da ordenação, da apresentação de jogos e mídias e do fluxo de inicialização.
2. **Integração de emuladores:** padronização da localização dos runtimes, núcleos e configurações compartilhadas para que a execução das plataformas seja administrada pelo UGEE.
3. **Atari 2600:** integração inicial usando RetroArch e o núcleo Stella. Essa integração utiliza um núcleo externo; não representa ainda um emulador Atari 2600 nativo desenvolvido pelo UGEE.
4. **Estabilização do workspace:** centralização de fixtures, exemplos, testes e validadores em `teste/`, com atualização dos caminhos de referência e dos scripts de distribuição.
5. **Integração entre módulos:** continuidade do trabalho de conectar biblioteca, perfis, execução, análise binária, renderer, IA e pacotes HD em fluxos coerentes na aplicação.

Os marcos de desenvolvimento dos Blocos 1 a 8 foram concluídos e validados nas etapas correspondentes. Isso representa a conclusão desses blocos de trabalho, não o encerramento do produto: a integração de plataformas, o refinamento da experiência desktop e a expansão de compatibilidade continuam em desenvolvimento.

## O que poderá fazer no futuro

A arquitetura foi planejada para permitir a expansão gradual do ambiente. Entre as possibilidades de evolução estão:

- **Runtimes e emuladores nativos:** substituir dependências externas plataforma por plataforma, conforme viabilidade técnica e licenciamento.
- **Mais plataformas e formatos:** ampliar a descoberta, a análise, os perfis e os caminhos de execução para outros sistemas e formatos de jogos.
- **Recompilação mais abrangente:** aumentar a cobertura de arquiteturas e alvos, avançando da inspeção e análise para pipelines de recompilação mais completos.
- **Aprimoramento visual com IA:** expandir super-resolução, reconstrução de texturas, tratamento de frames e recursos gráficos por jogo.
- **Ecossistema de pacotes:** ampliar a criação, distribuição, validação e ativação de pacotes HD e outros conteúdos associados aos jogos.
- **Novos destinos de execução:** avaliar extensões para outras plataformas, incluindo Android, em um ciclo próprio de desenvolvimento. Android não faz parte do escopo concluído dos Blocos 1 a 8.

Esses itens representam possibilidades e objetivos de evolução, não funcionalidades que devam ser consideradas prontas na versão atual.

## Arquitetura e tecnologias

| Camada | Tecnologia | Responsabilidade |
|---|---|---|
| Núcleo e serviços | Rust 2024 | Domínio, biblioteca, plataformas, execução, análise e orquestração |
| Integração nativa | C / C++ | ABI e interoperabilidade com bibliotecas externas |
| Inteligência artificial | Python / PyTorch | Modelos e processamento de imagens e frames |
| Renderização | wgpu / WGSL | Recursos gráficos e pipelines GPU |
| Aplicação desktop | Tauri 2 / TypeScript | Interface e comunicação com o núcleo |
| Ferramentas de build | Cargo / CMake / MSVC | Compilação, integração nativa e distribuição |

O workspace Rust é modular e contém crates especializados, entre eles `ugee-domain`, `ugee-platforms`, `ugee-library`, `ugee-config`, `ugee-core`, `ugee-launch`, `ugee-runtime`, `ugee-orchestrator`, `ugee-binary`, `ugee-recompiler`, `ugee-renderer`, `ugee-ai` e `ugee-packages`.

## Organização do repositório

```text
UGEE/
├── .github/                 # Workflows de CI e distribuição
├── assets/brand/            # Imagens da identidade visual
├── config/                  # Configurações do projeto
├── crates/                  # Núcleo modular Rust
├── desktop/                 # Aplicação desktop Tauri
├── docs/                    # Documentação técnica e de produto
├── emuladores/              # Integrações e dados por plataforma
├── python/                  # Pacote de IA e runtime Python
├── RetroArch/               # Runtime compartilhado RetroArch
├── roms/                    # Bibliotecas de jogos por plataforma
├── scripts/                 # Instalação, atualização, release e utilitários
└── teste/                   # Testes, fixtures, validação e artefatos
```

Os scripts de instalação e manutenção do repositório ficam em `scripts/`. No pacote de distribuição gerado, os instaladores são copiados para a raiz do pacote para que possam operar sobre o diretório de release; essa organização do pacote não altera a estrutura-fonte do repositório.

## Validação do projeto

Na raiz do workspace, use os comandos abaixo para verificar o Rust:

```powershell
cargo fmt --all -- --check
cargo check --workspace --all-targets
cargo test --workspace
```

O backend Tauri é um projeto Cargo separado do workspace principal:

```powershell
cargo check --manifest-path desktop/src-tauri/Cargo.toml --all-targets
cargo test --manifest-path desktop/src-tauri/Cargo.toml
```

Para executar a validação integrada prevista pelo projeto:

```powershell
.\teste\validacao\blocos\validar_bloco8.ps1
```

Para incluir os testes gráficos de hardware:

```powershell
.\teste\validacao\blocos\validar_bloco8.ps1 -RunHardwareSmoke
```

## Gerar a distribuição Windows

Com as versões do workspace e do projeto Tauri alinhadas, gere o pacote com:

```powershell
.\scripts\Build-UGEE-Release.ps1 -Version 0.1.0 -BuildDesktop
```

O processo de release prepara o runtime, manifesto, checksums e, quando solicitado, os instaladores desktop MSI e NSIS. Os comandos de instalação e atualização abaixo devem ser executados **na raiz do pacote de release extraído**, pois os scripts são posicionados ali durante o empacotamento:

```powershell
.\Install-UGEE.ps1 -AiRuntime CPU
.\Install-UGEE-Desktop.ps1
```

Atualização e rollback do runtime:

```powershell
.\Update-UGEE.ps1 -SourcePath .\UGEE-0.1.1-X64.zip -ExpectedSha256 <SHA256_DO_ZIP> -UpdateDesktop
.\Update-UGEE.ps1 -Rollback -UpdateDesktop
```

## Escopo e compatibilidade

O UGEE é um ambiente em desenvolvimento para integrar biblioteca, ferramentas de análise, runtimes e recursos gráficos. O suporte efetivo de cada plataforma depende dos formatos reconhecidos, dos perfis disponíveis, dos núcleos ou emuladores configurados e do estágio de integração correspondente. O projeto não promete que todo jogo possa ser executado ou recompilado automaticamente.

---

**UGEE — Universal Game Engine Environment**  
*Organizar. Analisar. Integrar. Executar.*
