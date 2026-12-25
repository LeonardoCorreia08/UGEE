# Etapa 8 — coordenação da aplicação

## Objetivo

Integrar o domínio, os catálogos e os serviços de planejamento, preparação e
gerenciamento de processo por meio de uma API de aplicação única. A etapa não
cria interface gráfica e não altera os formatos importados do GPBOX.

## Novo crate

`ugee-orchestrator`

### API

- `LaunchCoordinator::new()`
- `plan_launch(platforms, games, platform_key, entry_index, selection)`
- `prepare_launch(plan, runtime_bindings)`
- `start_session(prepared_launch, execution_options)`
- `poll_session(session_id)`
- `poll_all_sessions()`
- `wait_for_session(session_id)`
- `terminate_session(session_id)`
- `forget_session(session_id)`
- `get_session(session_id)`
- `list_sessions()`
- `active_session_count()`
- `is_empty()`

## Regras importantes

1. A plataforma é selecionada por `stable_key`, não apenas por ID, pois o
   catálogo original possui IDs duplicados.
2. A entrada do jogo é selecionada pelo índice original de `GameCatalog::entries`.
   Isso preserva duplicatas e mantém pastas na sequência do XML.
3. O coordenador verifica se o identificador da plataforma no catálogo de jogos
   corresponde à plataforma selecionada.
4. O plano e a preparação são operações sem efeitos colaterais de processo.
5. Somente `start_session` inicia o executável, por chamada explícita.
6. O coordenador delega o ciclo de vida do processo ao `ugee-session`.

## Testes

Os testes cobrem:
- seleção por chave estável entre plataformas com o mesmo ID;
- rejeição de chave de plataforma inexistente;
- rejeição de gamelist de outra plataforma;
- rejeição de índice inválido;
- encaminhamento da validação de pastas ao planejador;
- resolução dos placeholders e preservação do argumento ROM com espaços;
- estado inicial sem sessões.

Os testes usam caminhos de teste. Não iniciam GPBOX nem dependem de emuladores
ou ROMs reais.

## Limites

A etapa não implementa:
- interface gráfica;
- descoberta automática de instalações;
- monitoramento de janelas ou árvore de processos;
- encerramento gracioso de processos descendentes;
- persistência de sessão após encerramento do aplicativo.
