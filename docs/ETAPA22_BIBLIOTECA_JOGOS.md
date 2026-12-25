# Etapa 22 — Biblioteca de jogos por plataforma

## Objetivo

Conectar o desktop ao importador de gamelists, ao mecanismo de consulta e ao
resolver de mídia que já existem no núcleo Rust. A tela apresenta jogos à
esquerda e metadados/mídia da entrada selecionada à direita, sem alterar
gamelists, ROMs ou a arquitetura tecnológica primordial.

## Fluxo

1. O usuário importa `es_systems.cfg` e `es_settings.cfg` na Etapa 21.
2. Seleciona uma plataforma por sua chave estável, preservando registros que
   compartilham o mesmo ID.
3. Escolhe explicitamente o `gamelist.xml` daquela plataforma.
4. O comando `load_platform_games` abre `UgeeCore`, importa a gamelist e usa
   `UgeeCore::query_games` para pesquisa textual e paginação (40 entradas por página).
5. A interface apresenta o resultado sem reinterpretar o XML.
6. Ao selecionar uma entrada, `load_game_details` relê o catálogo no núcleo,
   usa `resolve_media_catalog` e retorna os metadados e a disponibilidade das
   referências de mídia.
7. Quando existe uma imagem local compatível, o backend entrega uma prévia
   Data URL para o componente de imagem da interface.

## Comandos Tauri

### `load_platform_games`

Entradas:
- caminhos selecionados de `es_systems.cfg` e `es_settings.cfg`;
- `platform_key` estável;
- caminho explicitamente selecionado da gamelist;
- texto opcional de pesquisa;
- número da página.

Saída:
- ID da plataforma;
- caminho da gamelist;
- total de jogos no catálogo de origem;
- página, tamanho da página, quantidade filtrada, total de páginas;
- entradas com índice original, metadados resumidos, favorito e indicadores
  de referências de imagem/vídeo/marquee/fanart.

### `load_game_details`

Entradas:
- mesmos caminhos de configuração;
- chave estável da plataforma;
- caminho da gamelist;
- índice original da entrada.

Saída:
- metadados da entrada;
- referências de mídia com caminho original, caminho resolvido e disponibilidade;
- prévia de imagem local, quando encontrada e dentro dos limites aceitos.

O frontend não envia um caminho arbitrário de mídia ao backend. A mídia é
localizada novamente a partir da entrada selecionada na gamelist e resolvida
pelo módulo `ugee-media`.

## Resolução e limites de mídia

- Base dos caminhos relativos: pasta que contém o `gamelist.xml`.
- HOME: `USERPROFILE` no Windows, com fallback `HOME`.
- Prévia: PNG, JPG/JPEG, WebP, GIF ou BMP.
- Tamanho máximo por imagem carregada: 12 MiB.
- Vídeos e outros tipos são exibidos como referências e disponibilidade; não
  são reproduzidos nesta etapa.
- Não há download, acesso HTTP, geração de thumbnail ou gravação em gamelist.

## Interface

- A plataforma ativa fica marcada no trilho lateral existente.
- O seletor de gamelist só fica habilitado depois da importação do catálogo.
- O caminho escolhido é mantido por plataforma enquanto o aplicativo está aberto.
- A pesquisa textual, a paginação anterior/próxima e os filtros padrão são
  processados no núcleo Rust.
- A lista apresenta no máximo 40 entradas por página.
- A seleção de um jogo mostra arte disponível, descrição, gênero, lançamento,
  desenvolvedora, publicadora, jogadores, nota, execuções e estado de mídia.

## Cuidados com os arquivos XML

O importador `ugee-library` espera dados de jogos com raiz `<gameList>`.
XMLs de tema do EmulationStation têm estrutura distinta, em geral com raiz
`<theme>`, e não devem ser usados como `gamelist.xml`.

O arquivo `gamelist.zip` compartilhado anteriormente contém definições de tema
(como `Gamelist-basiclist.xml`), não uma gamelist de jogos. O seletor desta etapa
deve receber o XML de dados da biblioteca de uma plataforma.

## Rolagem e dimensionamento da janela

- A raiz do desktop ocupa `100dvh`, sem altura mínima que force a página a crescer.
- O cabeçalho permanece fora das áreas roláveis.
- A coluna principal esquerda possui rolagem vertical própria.
- O painel lateral de plataformas fica limitado à altura útil da janela.
- Somente a lista interna de plataformas rola; título, resumo e rodapé permanecem visíveis.
- A navegação **Plataformas** retorna o trilho interno ao início sem deslocar a página inteira.

## Preservação da arquitetura

- Rust continua sendo o motor central e executa importação, busca, paginação e
  resolução de mídia.
- TypeScript apresenta os dados e administra a interação.
- Tauri transporta comandos entre interface e núcleo.
- C/C++, Python + PyTorch e WGSL + wgpu mantêm suas responsabilidades definidas;
  esta etapa não altera essas fronteiras.

## Verificações realizadas nesta entrega

- IDs referenciados pelo TypeScript conferidos contra o HTML; nenhum ausente
  ou duplicado.
- TypeScript compilado com `tsc --noEmit`, usando declarações locais de teste
  para as duas APIs Tauri; essas declarações temporárias não fazem parte do pacote.
- TOML/JSON e estrutura do pacote conferidos estaticamente.
- A compilação Rust/Tauri não foi executada neste ambiente. Deve ser confirmada
  no Windows do projeto com `UGEE.bat` ou `npm.cmd run tauri dev -- --no-watch`.
