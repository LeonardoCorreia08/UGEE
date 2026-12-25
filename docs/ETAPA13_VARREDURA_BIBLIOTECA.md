# Etapa 13 — `ugee-scan`: descoberta de jogos no sistema de arquivos

## Objetivo

Descobrir arquivos de ROM em uma pasta selecionada usando as extensões
declaradas no catálogo de plataformas e construir um `GameCatalog` em memória.

## Comportamento

- Filtra por `Platform.accepted_extensions`, sem diferenciar maiúsculas/minúsculas.
- Produz caminhos relativos à raiz selecionada, com separador `/`.
- Usa o nome do arquivo sem extensão como nome inicial do jogo.
- A recursão é opcional e desativada por padrão.
- Pode limitar profundidade de recursão.
- Arquivos e diretórios iniciados por ponto são ignorados por padrão.
- Links simbólicos são sempre ignorados para evitar ciclos e saídas da raiz.
- Ordena resultados deterministicamente, sem diferenciar maiúsculas/minúsculas.
- Problemas de leitura em subdiretórios são relatados em diagnósticos.
- Uma raiz inexistente ou que não seja diretório gera erro.

## Segurança

O scanner é somente leitura. Não cria, move, renomeia, apaga nem modifica ROMs,
não gera `gamelist.xml`, não calcula hashes e não inicia emuladores.

## Integração

`UgeeCore::scan_platform_library(platform_key, root, options)` seleciona a
plataforma pela chave estável e delega ao `ugee-scan`.

O catálogo produzido pode ser enviado ao `ugee-query`, `ugee-index`,
`ugee-media` e `ugee-launch`.

## Teste pela linha de comando

```powershell
cargo run -p ugee-inspect -- scan `
  "D:\Github\UGEE\config\es_systems.cfg" `
  --platform saturn `
  --root "D:\Github\UGEE\fixtures\saturn" `
  --json ".\saturn.scan.json"
```

Para incluir subdiretórios, acrescente `--recursive`. Para limitar a
profundidade, use `--max-depth 2`. O padrão não percorre subdiretórios nem
inclui entradas ocultas.

O JSON exportado contém o catálogo descoberto, estatísticas e diagnósticos.
