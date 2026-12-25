# Etapa 14 — `ugee-reconcile`: plano de reconciliação

## Objetivo

Comparar uma gamelist existente com o catálogo produzido pelo `ugee-scan`,
identificando diferenças sem modificar os arquivos originais.

## Resultados

- `matched`: entradas únicas presentes nos dois catálogos.
- `added`: jogos do scanner que ainda não aparecem na gamelist.
- `missing`: jogos da gamelist que não apareceram na varredura.
- `conflicts`: caminhos duplicados ou ambíguos em um ou ambos os catálogos.

Pastas são ignoradas na comparação. Índices originais são preservados para que
uma etapa futura possa atualizar apenas os registros desejados sem perder
metadados, imagens, descrições ou favoritos.

## Normalização de caminhos

O padrão ignora diferenças entre maiúsculas/minúsculas, troca `\\` por `/` e
remove apenas prefixos `./`. Não resolve `..`, não canonicaliza e não acessa o
sistema de arquivos. `--case-sensitive` habilita comparação exata de caixa.

## Segurança

O módulo apenas gera um plano. Não escreve `gamelist.xml`, não remove jogos e
não mescla metadados automaticamente. Conflitos precisam ser resolvidos antes
de qualquer etapa de aplicação.

## Uso

Primeiro gere o resultado do scanner:

```powershell
cargo run -p ugee-inspect -- scan `
  "D:\\Github\\UGEE\\config\\es_systems.cfg" `
  --platform saturn `
  --root "D:\\Github\\UGEE\\fixtures\\saturn" `
  --json ".\\saturn.scan.json"
```

Depois compare com a gamelist existente:

```powershell
cargo run -p ugee-inspect -- reconcile `
  ".\\fixtures\\saturn\\gamelist.xml" `
  ".\\saturn.scan.json" `
  --json ".\\saturn.reconcile.json"
```

O JSON contém índices e caminhos para uma futura aplicação controlada do plano.
