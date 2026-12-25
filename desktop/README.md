# UGEE Desktop — Etapas 21 e 22

Aplicação desktop em Tauri 2, Vite e TypeScript puro. A interface não substitui
o núcleo: os comandos Tauri abrem `UgeeCore` e delegam importação, consulta e
resolução de mídia aos crates Rust existentes.

## Requisitos no Windows

- Rust com toolchain MSVC;
- Microsoft C++ Build Tools, carga de trabalho **Desenvolvimento para desktop com C++**;
- Microsoft Edge WebView2 Runtime;
- Node.js compatível com Vite 8 (20.19+ ou 22.12+);
- npm.

O plugin oficial de diálogo do Tauri 2 requer Rust 1.94 ou superior.

## Iniciar pela raiz do UGEE

O arquivo `UGEE.bat` fica na raiz do repositório. Dê dois cliques nele para
iniciar o modo de desenvolvimento. Ele usa `npm.cmd`, evitando o bloqueio do
`npm.ps1` pela política de execução do PowerShell, e executa:

```powershell
cd D:\Github\UGEE\desktop
npm.cmd run tauri dev -- --no-watch
```

O `--no-watch` desativa o observador de arquivos do Tauri. O Vite ignora
`desktop/src-tauri/**` para não tentar observar os executáveis que o Cargo
gera em `target`.

## Comportamento de rolagem

A janela do desktop ocupa a altura disponível do aplicativo. O cabeçalho permanece
fixo; a coluna principal à esquerda rola de forma independente, enquanto o trilho
de plataformas permanece limitado à altura da janela e sua lista interna possui
rolagem própria. A página inteira não cresce com a quantidade de plataformas.

## Etapa 21 — catálogo de plataformas

1. Selecionar `es_systems.cfg` pelo diálogo nativo;
2. Selecionar `es_settings.cfg` pelo diálogo nativo;
3. Acionar **Carregar catálogo**;
4. O frontend chama `load_platform_catalog`;
5. O backend Rust abre `UgeeCore` e retorna o catálogo real;
6. A interface mostra as plataformas e permite selecioná-las.

## Etapa 22 — biblioteca de jogos

1. Selecione uma plataforma no painel lateral;
2. Acione **Selecionar gamelist.xml**;
3. Escolha o XML de dados correspondente àquela plataforma;
4. A lista de jogos aparece à esquerda;
5. Ao selecionar um jogo, os metadados e as referências de mídia são exibidos à direita;
6. A pesquisa textual e a paginação são executadas no núcleo Rust.

Cada plataforma mantém o caminho do próprio XML enquanto o aplicativo estiver
aberto. O caminho não é inferido a partir do template de ROMs e ainda não é
persistido entre execuções.

### Arquivo XML esperado

O importador de jogos espera um arquivo de dados com raiz XML `<gameList>` e
entradas `<game>` e, opcionalmente, `<folder>`. Arquivos de tema do
EmulationStation, normalmente com raiz `<theme>` e nomes como
`Gamelist-basiclist.xml`, **não** são bases de jogos e não devem ser selecionados.

### Mídia

O backend usa `ugee-media` para resolver as referências relativas à pasta que
contém o `gamelist.xml`, respeitando caminhos absolutos e `~/`. A prévia lê
apenas arquivos locais existentes com extensão PNG, JPG/JPEG, WebP, GIF ou BMP,
limitados a 12 MiB por imagem. As referências de vídeo e demais mídias são
listadas como estado de disponibilidade; a reprodução de vídeo ainda não faz
parte desta etapa.

## Construir

Na pasta `desktop`:

```powershell
npm.cmd install
npm.cmd run build
npm.cmd run tauri dev -- --no-watch
```

A validação do frontend é feita por:

```powershell
npm.cmd run build
```

A compilação completa do backend Tauri deve ser executada no Windows do projeto,
pois depende do toolchain MSVC, WebView2 e das bibliotecas do sistema.

## Limites desta etapa

- Nenhum caminho de ROM ou gamelist é presumido;
- Nenhum conteúdo de ROM é alterado;
- Gamelists são abertas somente para leitura;
- Nenhum emulador é iniciado;
- Não há reprodução de vídeo nem geração de thumbnails;
- A seleção de gamelists ainda é temporária, válida durante a execução atual;
- Empacotamento, instalador, assinatura e atualização serão tratados em etapa própria.
