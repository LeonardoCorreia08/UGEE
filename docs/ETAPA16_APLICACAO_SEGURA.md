# Etapa 16 — aplicação segura da proposta

O módulo `ugee-apply` instala uma proposta XML somente depois de validar três
fontes: o XML original atual, o snapshot semântico preservado no JSON da
proposta e o catálogo codificado no XML proposto.

## Proteções

- O JSON gerado pelo comando `draft` inclui o snapshot da gamelist original.
- Se a gamelist original tiver mudado desde a geração da proposta, a aplicação
  é bloqueada.
- O XML proposto precisa corresponder ao catálogo presente no JSON.
- O destino precisa ser um arquivo regular, não um link simbólico.
- O backup é criado com `create_new`; um backup existente nunca é sobrescrito.
- O XML novo é gravado e sincronizado em arquivo temporário no mesmo diretório.
- O original é movido para um arquivo temporário de rollback antes da instalação.
  Se a instalação falhar, o UGEE tenta restaurar o original.
- O backup preserva os bytes originais, inclusive formatação e espaços.
- O comando não inicia emuladores e não altera arquivos de ROM ou mídia.

A troca tem rollback, mas não é uma operação atômica garantida pelo sistema
operacional: durante a substituição pode existir um intervalo muito curto em
que o caminho original está temporariamente ausente. O backup e o arquivo de
rollback protegem contra falha da instalação. Alterações concorrentes
extremamente próximas da troca também dependem do comportamento do sistema de
arquivos; o UGEE faz uma segunda leitura imediatamente antes de iniciar a troca.

## Uso

Gere novamente a proposta com a versão atual, pois JSONs de etapas anteriores
não contêm o snapshot necessário:

```powershell
cargo run -p ugee-inspect -- draft `
  ".\fixtures\saturn\gamelist.xml" `
  ".\saturn.scan.json" `
  --output ".\gamelist.proposta.etapa16.xml" `
  --json ".\saturn.etapa16.draft.json"
```

A aplicação explícita é:

```powershell
cargo run -p ugee-inspect -- apply `
  ".\fixtures\saturn\gamelist.xml" `
  ".\gamelist.proposta.etapa16.xml" `
  ".\saturn.etapa16.draft.json"
```

O backup recebe um nome exclusivo ao lado do arquivo original. Para escolher
um caminho específico:

```powershell
cargo run -p ugee-inspect -- apply `
  ".\fixtures\saturn\gamelist.xml" `
  ".\gamelist.proposta.etapa16.xml" `
  ".\saturn.etapa16.draft.json" `
  --backup ".\gamelist.saturn.backup.xml"
```

A aplicação recusa o backup se esse caminho já existir.

## Testes

```powershell
cargo fmt --all
cargo test -p ugee-apply
cargo test -p ugee-sync
cargo test -p ugee-core
cargo test --workspace
cargo build --workspace
```
