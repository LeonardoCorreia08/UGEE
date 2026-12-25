# UGEE Desktop — Etapas 21 a 23

Aplicativo desktop em Tauri 2, Vite e TypeScript. A interface é apenas a camada
de apresentação; importação, consulta, paginação e resolução de mídia continuam
delegadas ao núcleo Rust existente.

## Requisitos no Windows

- Rust com toolchain MSVC;
- Microsoft C++ Build Tools, carga de trabalho **Desenvolvimento para desktop com C++**;
- Microsoft Edge WebView2 Runtime;
- Node.js compatível com Vite 8 (20.19+ ou 22.12+);
- npm.

## Estrutura esperada da instalação

Coloque os arquivos de configuração e a biblioteca dentro da pasta raiz do UGEE:

```text
UGEE/
├── UGEE.bat
├── config/
│   ├── es_systems.cfg
│   └── es_settings.cfg
├── roms/
│   ├── playstation psx/
│   │   ├── gamelist.xml
│   │   └── media/
│   ├── nintendo nes/
│   │   └── gamelist.xml
│   └── ...
├── crates/
└── desktop/
```

O nome da pasta da plataforma deve identificar o sistema. O UGEE reconhece:
- o ID do sistema (ex.: `psx`);
- o último segmento do caminho ROM configurado em `es_systems.cfg`;
- pastas descritivas que contenham o ID como token (ex.: `playstation psx`);
- o nome completo da plataforma quando ele for igual ao nome da pasta.

O `gamelist.xml` precisa estar diretamente dentro da pasta da plataforma. As
pastas `media`, imagens e vídeos podem permanecer ao lado da gamelist, com os
caminhos relativos definidos no XML.

## Detecção automática

Ao iniciar, o UGEE procura a raiz da instalação nesta ordem:

1. Pasta salva nas Configurações do aplicativo;
2. Variável `UGEE_ROOT_DIR`, definida pelo `UGEE.bat`;
3. Pastas ancestrais do executável e do diretório de trabalho.

Na raiz detectada, procura automaticamente:
- `config/es_systems.cfg`;
- `config/es_settings.cfg`;
- `roms/`.

Quando os dois arquivos CFG são encontrados, o catálogo é carregado
automaticamente. Não é necessário selecioná-los a cada inicialização.

Se a instalação estiver em outro lugar, informe a pasta raiz em **Configurações
→ Pasta raiz do UGEE** e clique em **Salvar destino**. O caminho é persistido na
área de configuração do usuário do Windows, não no repositório nem nos arquivos
originais do EmulationStation.

A seleção manual dos dois CFG permanece disponível apenas como alternativa.

## Descoberta automática de gamelists

Após carregar `es_systems.cfg`, cada plataforma é associada automaticamente a
um arquivo:

```text
roms/<pasta-da-plataforma>/gamelist.xml
```

A correspondência usa, nesta ordem, o último segmento do caminho ROM configurado,
o ID do sistema, a chave estável, o nome completo e um token de ID no nome da
pasta. Isso permite, por exemplo, `roms/playstation psx/gamelist.xml` para a
plataforma `psx`, sem alterar `es_systems.cfg`.

Ao selecionar uma plataforma, a gamelist encontrada é aberta e consultada pelo
núcleo Rust. Se não houver correspondência, a seleção manual continua disponível.
O caminho manual substitui a descoberta apenas durante a sessão atual; a
estrutura `roms/` é sempre pesquisada novamente na próxima inicialização.

## Etapa 22 — biblioteca de jogos

- Lista de jogos à esquerda e detalhes à direita;
- Pesquisa textual e paginação executadas em Rust;
- Metadados lidos da gamelist;
- Resolução das referências de mídia por `ugee-media`;
- Prévia de imagens locais PNG, JPG/JPEG, WebP, GIF ou BMP, com limite de 12 MiB;
- Referências de vídeos são listadas, mas sua reprodução será implementada em etapa própria.

Arquivos de tema com raiz `<theme>` não são listas de jogos. O XML deve ter raiz
`<gameList>` e entradas `<game>` e, opcionalmente, `<folder>`.

## Rolagem da interface

A janela tem altura limitada ao viewport. O cabeçalho permanece fixo, a coluna
principal rola de forma independente e a lista lateral de plataformas possui
rolagem própria. A quantidade de plataformas não aumenta a altura da janela.

## Iniciar pela raiz

Dê dois cliques em `UGEE.bat`. O inicializador define `UGEE_ROOT_DIR`, verifica
Node.js/npm/Cargo e executa:

```powershell
cd desktop
npm.cmd run tauri dev -- --no-watch
```

O Vite ignora `desktop/src-tauri/**` para não observar os artefatos criados pelo
Cargo no Windows.

## Construir e testar

Na pasta `desktop`:

```powershell
npm.cmd install
npm.cmd run build
npm.cmd run tauri dev -- --no-watch
```

A compilação do frontend é validada por `npm.cmd run build`. A compilação Rust
completa deve ser confirmada no Windows com o toolchain MSVC e WebView2.

## Limites desta etapa

- Configurações e gamelists são lidas; os arquivos originais não são alterados;
- Nenhum caminho de ROM é inventado ou escrito no catálogo;
- Nenhuma ROM é modificada;
- Nenhum emulador é iniciado;
- Não há reprodução de vídeo nem empacotamento de produção nesta etapa.


## Etapa 24 — Preparação de execução

Ao selecionar um jogo, a interface apresenta os emuladores associados à plataforma que vieram do `es_systems.cfg`. Quando a associação define núcleos (cores), um deles precisa ser escolhido.

O botão **Preparar plano** chama o comando Tauri `build_launch_preview`. O backend recarrega a gamelist pelo núcleo `ugee-core` e chama `UgeeCore::plan_launch`, retornando os placeholders resolvidos, as pendências de runtime e os avisos.

**Esta etapa não inicia o emulador.** Nenhum processo é criado e o template não é executado como shell. A próxima etapa poderá preparar os argumentos e integrar o ciclo de sessão, mantendo a confirmação explícita antes de iniciar qualquer processo.


## Fechamento do Bloco 2 — Desktop e integração

O desktop integra agora preparação e execução explícita de emuladores, gerência de sessões, persistência de favoritos/recentes, perfis de controle, navegação por teclado/Gamepad API e prévias locais de imagem/vídeo.

Para executar em desenvolvimento: use `UGEE.bat` na raiz.  
Para gerar os instaladores Windows: use `UGEE_RELEASE.bat` na raiz.

Perfis de controle: copie `config/input_profiles.example.json` para `config/input_profiles.json` e ajuste o arquivo ao seu dispositivo. Não coloque ROMs, mídias raspadas ou CFGs locais no Git.

O bloco é considerado implementado no código, mas a validação final de execução e empacotamento deve ser feita no Windows de destino.
