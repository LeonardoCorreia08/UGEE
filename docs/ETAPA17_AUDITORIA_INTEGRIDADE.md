# Etapa 17 — auditoria de integridade da biblioteca

O módulo `ugee-audit` verifica caminhos de jogos e referências de mídia de uma
`GameCatalog`, sem alterar o XML, os arquivos de jogos ou as mídias.

## O que verifica

- Arquivos de jogos existentes, ausentes ou inacessíveis.
- Caminhos de jogos que apontam para diretórios ou outros tipos de objeto.
- Caminhos de jogos vazios ou não resolvidos.
- Caminhos de jogos duplicados após normalização lexical de separadores,
  prefixo `./` e capitalização.
- Referências de imagem, vídeo, marquee, fanart, thumbnail e campos adicionais.
- Mídias ausentes, inacessíveis, apontando para diretórios ou tipos inesperados.
- Referências de mídia inválidas, inclusive caminhos `~/` sem HOME resolvível.

A auditoria não abre o conteúdo de ROMs e mídias: consulta apenas metadados do
sistema de arquivos. Não calcula hashes, não faz download, não tenta corrigir
caminhos e não apaga entradas. A normalização para duplicatas não resolve
`..`, não canonicaliza caminhos e não modifica os valores originais.

## Uso

O diretório-base padrão é a pasta que contém a gamelist. Pode ser substituído
com `--base`:

```powershell
cargo run -p ugee-inspect -- audit `
  ".\fixtures\saturn\gamelist.xml" `
  --platform saturn `
  --json ".\saturn.audit.json"
```

Para apontar a auditoria para outro diretório:

```powershell
cargo run -p ugee-inspect -- audit `
  ".\fixtures\saturn\gamelist.xml" `
  --platform saturn `
  --base "D:\Jogos\Saturn" `
  --json ".\saturn.audit.json"
```

É possível desativar uma das verificações:

```powershell
# Verifica jogos, mas ignora referências de mídia.
cargo run -p ugee-inspect -- audit ".\gamelist.xml" --platform saturn --skip-media

# Verifica mídias, mas ignora caminhos dos jogos.
cargo run -p ugee-inspect -- audit ".\gamelist.xml" --platform saturn --skip-game-paths
```

O relatório JSON contém estatísticas e ocorrências com índice da entrada,
caminho original, caminho resolvido, tipo de referência, severidade e mensagem.

## Severidades

- `error`: caminho de jogo ausente, inacessível ou inválido.
- `warning`: mídia ausente/inacessível, duplicata, diretório ou tipo inesperado.

Ocorrências não bloqueiam a auditoria. O comando termina com sucesso depois
de gerar o relatório; decisões de correção devem ser explícitas em etapas
posteriores.

## Testes

```powershell
cargo fmt --all
cargo test -p ugee-audit
cargo test -p ugee-core
cargo test --workspace
cargo build --workspace
```

Os testes usam diretórios temporários e arquivos fictícios. Não exigem ROMs
reais, não iniciam emuladores e não alteram a biblioteca do usuário.
