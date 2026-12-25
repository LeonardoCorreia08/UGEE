# Etapa 11 — `ugee-query`: consulta e navegação da biblioteca

## Objetivo

Fornecer um motor sem estado para pesquisa, filtros, ordenação e paginação
sobre `GameCatalog`, preservando a ordem original e entradas com caminhos
duplicados.

## Pesquisa e filtros

- Texto parcial sem distinção entre maiúsculas e minúsculas em nome, caminho,
  descrição, desenvolvedor, publicador e gênero.
- Filtros exatos por gênero, desenvolvedor e publicador.
- Favoritos e histórico recente consultando `ugee-state`.
- Inclusão opcional de ocultos, jogos infantis e pastas.
- Presença/ausência de imagem, vídeo, marquee e fanart.

## Ordenação

- Ordem original da gamelist.
- Nome, caminho, gênero, desenvolvedor, publicador, data de lançamento,
  avaliação, contagem de execução e última execução.
- Entradas sem valor ordenável permanecem no final.
- Empates preservam a ordem original.

## Paginação

- Páginas começam em 1.
- Tamanho padrão 50.
- Limite máximo 500.
- Retorna total filtrado, total de páginas e índice original de cada entrada.

## Integração

`UgeeCore::query_games` valida a chave estável da plataforma e delega ao
`GameQueryEngine`. Favoritos e recentes são consultados quando o núcleo foi
aberto com `UgeeCore::open_with_state`.

A consulta não altera catálogos nem o estado persistente.

Os gêneros são ordenados alfabeticamente, sem distinção de maiúsculas/minúsculas.
