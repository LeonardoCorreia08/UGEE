# Etapa 12 — `ugee-index`: índice de pesquisa da biblioteca

## Objetivo

Reduzir o conjunto de entradas examinadas em pesquisas textuais de bibliotecas
grandes sem alterar a semântica dos filtros do `ugee-query`.

## Implementação

- Índice invertido por trigrams de caracteres Unicode.
- Cada posting aponta para o índice original da entrada na gamelist.
- Pesquisa com três ou mais caracteres gera candidatos por interseção dos postings.
- Busca curta ou vazia usa varredura completa.
- O `ugee-query` ainda aplica a busca exata e todos os demais filtros aos candidatos.
- Entradas com caminhos duplicados continuam distintas.
- Índice não é persistido: é derivado da gamelist e reconstruído quando necessário.
- Fingerprint em memória valida plataforma, quantidade e campos indexados; catálogo
  alterado é rejeitado para evitar consulta com índice obsoleto.

## Uso

```rust
let index = GameLibraryIndex::build(&games);
let result = GameQueryEngine::query_indexed(
    &games,
    &index,
    &platform_key,
    &query,
    Some(app_state),
)?;
```

A fachada `ugee-core` expõe `query_games_indexed`.

## Limites

O índice acelera apenas o filtro textual. Filtros de metadados, mídia, favoritos,
histórico, ordenação e paginação continuam no motor `ugee-query`. Para pesquisas
com menos de três caracteres, o motor usa a varredura completa para preservar
resultados.

O fingerprint é uma verificação de consistência em memória, não uma assinatura
criptográfica nem um identificador persistente.
