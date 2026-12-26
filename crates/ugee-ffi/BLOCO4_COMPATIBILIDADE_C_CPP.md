# UGEE — Bloco 4: Compatibilidade C/C++

**Etapas globais:** 48–57 (10 etapas)

O crate `ugee-ffi` isola a fronteira `unsafe` e publica uma ABI C versionada que pode ser consumida por C, C++, aplicações desktop, runtimes de terceiros e bibliotecas de hardware. O núcleo de domínio, análise e recompilação continua em Rust.

## Roteiro de implementação

| Etapa | Implementação | Estado no código |
|---:|---|---|
| 48 | ABI C versionada, estruturas `repr(C)`, códigos de status, capacidades e handles opacos | Implementado |
| 49 | Ponte C para inspeção binária e análise de arquivo/bytes | Implementado |
| 50 | Ponte C para recompilação, validação de saída e preparação do runtime de lançamento | Implementado |
| 51 | Wrappers C++17 com RAII para engine e programa nativo | Implementado |
| 52 | API de barramento/hardware via callbacks de leitura e escrita | Implementado |
| 53 | Carregamento e despacho do runtime nativo através da ABI C, com retorno explícito para fallback | Implementado |
| 54 | Contratos de memória, buffers de propriedade do chamador, erros e proteção contra panic | Implementado |
| 55 | Artefatos `rlib`, `cdylib` e `staticlib`, detecção de host e macros de exportação por plataforma | Implementado |
| 56 | Smoke tests C/C++ e testes sintéticos Rust para ABI, callbacks e limites | Implementado |
| 57 | Documentação, exemplo C, integração CMake e script de validação | Implementado |

## Artefatos

Depois de `cargo build -p ugee-ffi`:

- Windows: `ugee_ffi.dll` e biblioteca de ligação/importação produzidas pelo toolchain Rust;
- Linux: `libugee_ffi.so` e `libugee_ffi.a`;
- macOS: `libugee_ffi.dylib` e `libugee_ffi.a`.

A crate também pode ser dependência Rust normal (`rlib`). O header público está em `include/ugee/ugee.h`; o wrapper C++17 está em `include/ugee/ugee.hpp`.

## Contratos da ABI

- ABI atual: `1`; todas as estruturas públicas começam com `struct_size` e `abi_version` quando são passadas pelo chamador.
- Handles `UgeeEngine*` e `UgeeProgram*` são opacos, criados e liberados pela biblioteca. Não copie, serialize ou libere esses handles com `free/delete`.
- Strings de entrada são UTF-8 terminadas em NUL. Caminhos do Windows devem ser enviados em UTF-8. A convenção de chamada é a convenção C da plataforma (`__cdecl` no Windows).
- Saídas JSON são bytes UTF-8 em um buffer do chamador. Consulte o tamanho com `output=NULL`, `capacity=0`; `required` informa o tamanho em bytes. A saída não inclui NUL. O buffer de saída e `required` devem ser regiões válidas e não sobrepostas.
- Buffers de entrada devem permanecer válidos durante a chamada e não podem se sobrepor a regiões de saída graváveis.
- Buffers de entrada pertencem ao chamador, são emprestados apenas durante a chamada e nunca são modificados.
- A biblioteca nunca assume posse de `user_data`. O host deve mantê-lo vivo enquanto houver chamadas em andamento e até garantir que nenhum callback iniciado antes da desconexão continue usando o ponteiro.
- Callbacks podem ser chamados durante o despacho nativo e em chamadas simultâneas. O host deve protegê-los contra concorrência e nunca lançar exceções C++ através da fronteira C. Retorne status diferente de zero para sinalizar falha.
- Nenhum panic Rust é permitido atravessar a ABI; as funções exportadas convertem panic em `UGEE_STATUS_INTERNAL_PANIC`.
- Não destrua um handle enquanto outra thread estiver executando uma chamada com ele. Não destrua um `UgeeProgram` com despacho em andamento.

## Integração com runtime e hardware

O host pode instalar `UgeeHardwareCallbacks` para atender leituras e escritas de memória/MMIO. O runtime nativo carrega um pacote previamente validado e solicita despacho por PC. Quando não há bloco nativo, ou quando um bloco exige caminho de referência, `UgeeDispatchResult.status` retorna `UGEE_DISPATCH_FALLBACK_REQUIRED`; a aplicação host executa sua implementação de referência e continua a partir do PC retornado. O callback de barramento não substitui a lógica do dispositivo: ele conecta o runtime UGEE ao mapa de memória e aos dispositivos implementados pelo host.

`ugee_engine_prepare_launch` converte `LaunchPlan` + `RuntimeBindings` em `PreparedLaunch`. Por segurança, prepara argumentos separados e **não inicia** um processo.

## Compatibilidade por plataforma

| Plataforma host | Biblioteca C/C++ | Inspeção/análise/recompilação | Despacho nativo atual |
|---|---|---|---|
| Windows x86-64 | DLL/import library e static library | Sim | Sim (`WindowsX64`) |
| Linux x86-64 | SO e static library | Sim | Sim (`SystemV`) |
| macOS x86-64/ARM64 | dylib e static library, conforme toolchain | Sim | Ainda não habilitado pelo loader nativo |
| ARM64 / outras arquiteturas | biblioteca FFI conforme suporte Rust | Sim, APIs que não dependem de código x86-64 | Não há backend/loader nativo correspondente nesta versão |

A ABI C é independente da ABI de código convidado. `UgeeAbiInfo` informa o host atual e as capacidades. O dispatcher nativo atual está restrito a Windows x86-64 e Linux x86-64; a biblioteca C/C++ pode ser compilada em outros hosts para inspeção, análise e preparação de lançamentos.

## Construção e testes

Na raiz do repositório:

```powershell
powershell.exe -NoProfile -ExecutionPolicy Bypass -File ".\crates\ugee-ffi\integrar_bloco4.ps1"
```

O script formata, verifica e testa o workspace, constrói os formatos da biblioteca e compila os smoke tests C/C++ quando MSVC ou GCC/G++ estão disponíveis.

Para compilar apenas os headers com GCC/G++:

```sh
gcc -std=c11 -Wall -Wextra -Werror -I crates/ugee-ffi/include -fsyntax-only crates/ugee-ffi/tests/c_abi_smoke.c
g++ -std=c++17 -Wall -Wextra -Werror -I crates/ugee-ffi/include -fsyntax-only crates/ugee-ffi/tests/cpp_raii_smoke.cpp
```

O projeto CMake demonstra o vínculo dos dois smoke tests com a biblioteca já gerada; informe `UGEE_FFI_LIBRARY` com o caminho correto da DLL/SO/DYLIB ou biblioteca estática do host. Na ligação estática com MSVC, o CMake inclui explicitamente `Synchronization.lib`, que exporta `WaitOnAddress`, `WakeByAddressSingle` e `WakeByAddressAll` da `API-MS-Win-Core-Synch-l1-2-0.dll`, exigidas pelo runtime Rust usado nesta build. Essa dependência é necessária além das bibliotecas de sistema comuns e evita erros `LNK2019`/`LNK2001` nos clientes C/C++.

## Limites explícitos

Este bloco entrega a fronteira ABI, os adaptadores e o contrato de integração. Ele não importa automaticamente qualquer biblioteca de terceiros, não fornece implementações próprias de GPU/PPU/TIA/SPU e não substitui o backend de cada plataforma. Dispositivos concretos são conectados pelo host usando os callbacks publicados. A execução nativa continua sujeita às arquiteturas declaradas em `UgeeAbiInfo`.
