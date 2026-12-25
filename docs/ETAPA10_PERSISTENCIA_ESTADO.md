# Etapa 10 — `ugee-state`: persistência do estado da aplicação

## Objetivo

Persistir dados próprios do UGEE sem modificar os arquivos de configuração e
as bibliotecas originais do GPBOX.

## Dados persistidos

- Última plataforma selecionada.
- Jogos favoritos, identificados por chave estável da plataforma e caminho do jogo.
- Histórico recente, contador de inicializações e último horário informado.
- Preferências de ordenação, visualização e filtros por plataforma.
- Versão do esquema e revisão do estado.

Os horários de histórico são recebidos como Unix epoch em milissegundos; o módulo
não lê o relógio do sistema por conta própria.

## Segurança e integridade

- JSON versionado com `schemaVersion`.
- Gravação em arquivo temporário no mesmo diretório.
- `sync_all` antes da substituição.
- Rotação para `.bak` e tentativa de recuperação quando o arquivo principal
  não existe ou está inválido.
- Se a gravação falhar, a alteração não é publicada no estado em memória.
- Nenhum segredo ou credencial é armazenado pelo módulo.

## Integração com `ugee-core`

`UgeeCore::open` mantém o comportamento anterior sem persistência.
`UgeeCore::open_with_state(paths, state_file)` conecta o repositório local.
A interface acessa `state()` e `state_mut()` para favoritos, histórico e
preferências.

O arquivo de estado deve ficar no diretório de dados do próprio UGEE, não
dentro dos arquivos originais do GPBOX.

## Testes

O módulo inclui testes para criação lógica sem arquivo imediato, persistência
e reabertura, histórico, limite de recentes, favoritos, validação, esquema
incompatível, JSON corrompido, recuperação de backup e falha de gravação.
