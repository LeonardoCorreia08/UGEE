# Etapa 21 — UGEE Desktop Foundation

## Objetivo

Criar a primeira aplicação desktop sem alterar as responsabilidades centrais
da arquitetura tecnológica definida para o UGEE.

## Tecnologias

- Rust: motor central, consumido pelo backend Tauri por meio de `ugee-core`.
- TypeScript: interface desktop.
- Tauri 2: janela, comandos Rust e diálogos nativos.
- Vite: servidor de desenvolvimento e empacotamento do frontend.

O frontend foi mantido Vanilla + TypeScript, conforme a recomendação inicial
da documentação do Tauri. Nenhum framework adicional foi introduzido.

## Integração implementada

O frontend permite selecionar `es_systems.cfg` e `es_settings.cfg` usando
o diálogo nativo. Em seguida, invoca o comando Tauri `load_platform_catalog`.
O comando abre `UgeeCore` com `CorePaths`, lê os arquivos por meio dos
importadores existentes e retorna um resumo serializável do catálogo.

A interface exibe:
- registros e IDs distintos de plataformas;
- emuladores e núcleos associados;
- IDs repetidos preservados pelo domínio;
- seleção de plataforma e dados básicos da configuração.

A interface não analisa novamente os arquivos de configuração e não contém
um catálogo de exemplo. O estado apresentado vem dos arquivos escolhidos.

## Preservação da arquitetura primordial

- O núcleo Rust continua independente e não foi substituído.
- C/C++ permanece reservado à compatibilidade com bibliotecas, runtimes e hardware.
- Python + PyTorch permanece reservado a IA, upscaling, reconstrução de texturas e treinamento.
- WGSL + wgpu permanece reservado à renderização, shaders e filtros.
- TypeScript + Tauri permanece responsável pela experiência desktop.

O backend Tauri está em um workspace Cargo próprio, excluído do workspace do
motor. Ele consome `ugee-core` como dependência local, sem misturar os ciclos
de compilação.

## Limites desta atividade

- Ainda não há carregamento de gamelists nem lista de jogos por plataforma.
- Nenhum emulador é iniciado.
- Não existe enumeração real de dispositivos de controle.
- Não existe pipeline gráfico wgpu nem processamento de IA nesta etapa.
- O empacotamento/instalador foi deixado desativado até a fase de distribuição.
- Não há dependência de fontes, scripts ou imagens remotas.

## Executar no Windows

Requisitos documentados pelo Tauri:
- Rust com MSVC;
- Microsoft C++ Build Tools com a carga de trabalho Desktop development with C++;
- Microsoft Edge WebView2 Runtime;
- Node.js compatível com Vite 8 (20.19+ ou 22.12+);
- npm.

O plugin oficial de diálogo requer Rust 1.94 ou superior.

Na raiz do projeto:

```powershell
cd D:\Github\UGEE\desktop
node -v
npm -v
npm install
npm run tauri dev
```

Verificação do frontend:

```powershell
npm run build
```

A validação completa de Tauri e do backend Rust deve ser executada no Windows
do projeto, pois depende das bibliotecas e toolchains do sistema.
