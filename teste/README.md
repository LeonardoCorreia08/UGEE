# Correção dos caminhos dos testes do ugee-core

Esta correção trata as falhas dos 11 testes inline de `crates/ugee-core/src/application.rs` depois que os fixtures foram centralizados em `teste/fixtures`.

## Aplicação

1. Extraia o ZIP diretamente na raiz `D:\Github\UGEE`.
2. No PowerShell, na raiz do projeto, execute:

```powershell
.\teste\Aplicar-Correcao-UgeeCore.ps1
```

O script atualiza os caminhos dos fixtures no módulo de testes do `ugee-core` e registra a mesma correção no `teste/Organizar-UGEE.ps1` para futuras execuções. Ele preserva o restante do arquivo e verifica se os três fixtures usados pelo núcleo estão presentes.

O script não executa build nem testes.

## Validação direcionada

Depois da correção, execute primeiro:

```powershell
cargo test -p ugee-core --lib
```

Se os 11 testes passarem, execute a suíte completa:

```powershell
cargo test --workspace
```
