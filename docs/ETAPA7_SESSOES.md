# Etapa 7 — sessões de execução

O crate `ugee-session` mantém o handle do processo criado a partir de um
`PreparedLaunch` e oferece operações para consultar e controlar seu ciclo de
vida.

## API principal

```rust
use ugee_runtime::{ExecutionOptions, PreparedLaunch};
use ugee_session::{ProcessState, SessionManager};

let prepared: PreparedLaunch = /* resultado de LaunchRuntime::prepare */;
let options = ExecutionOptions::default();

let mut sessions = SessionManager::new();
let session = sessions.start(&prepared, &options)?;

println!("Sessão {} — PID {}", session.id, session.process_id);

let current = sessions.poll(session.id)?;
match current.state {
    ProcessState::Running => println!("O processo continua ativo."),
    ProcessState::Exited { code } => println!("O processo terminou: {code:?}"),
    ProcessState::Terminated { code } => println!("O processo foi encerrado: {code:?}"),
}

// Para encerrar explicitamente:
let ended = sessions.terminate(session.id)?;

// Só sessões concluídas podem ser removidas:
sessions.forget(ended.id)?;
# Ok::<(), Box<dyn std::error::Error>>(())
```

## Operações

| Método | Comportamento |
|---|---|
| `start` | inicia o processo preparado e registra a sessão |
| `poll` | consulta um processo sem bloquear |
| `poll_all` | atualiza todas as sessões |
| `wait` | bloqueia até o processo terminar |
| `terminate` | encerra à força o processo e aguarda sua coleta |
| `get` | retorna o último snapshot observado |
| `list` | lista os últimos snapshots observados |
| `active_count` | conta sessões cujo último estado conhecido é `Running` |
| `forget` | remove uma sessão concluída |

## Limites conhecidos

- `terminate` é forçado; não é um pedido de encerramento gracioso.
- A operação não encerra automaticamente processos descendentes do emulador.
- `get` e `list` devolvem o último estado observado. Use `poll`/`poll_all`
  para atualizar.
- A queda de `SessionManager` não encerra automaticamente os processos.
- O identificador é local à instância do manager e não é persistente após
  reinício da aplicação.
- O módulo não oferece ainda persistência, IPC, gerenciamento de árvore de
  processos ou eventos assíncronos.

## Testes

Os testes iniciam o próprio binário de testes como processo auxiliar. Não
dependem de GPBOX, emulador, ROM, imagem ou vídeo reais.
