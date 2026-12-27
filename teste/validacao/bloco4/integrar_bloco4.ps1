$ErrorActionPreference = 'Stop'
$workspaceRoot = (Resolve-Path (Join-Path $PSScriptRoot '..\..\..')).Path
Push-Location $workspaceRoot
try {
    Write-Host '[UGEE][Bloco 4] Aplicando formatacao Rust...'
    cargo fmt --all
    if ($LASTEXITCODE -ne 0) { throw 'cargo fmt --all falhou.' }

    Write-Host '[UGEE][Bloco 4] Confirmando formatacao Rust...'
    cargo fmt --all -- --check
    if ($LASTEXITCODE -ne 0) { throw 'cargo fmt --all -- --check falhou.' }

    Write-Host '[UGEE][Bloco 4] Verificando workspace...'
    cargo check --workspace
    if ($LASTEXITCODE -ne 0) { throw 'cargo check --workspace falhou.' }

    Write-Host '[UGEE][Bloco 4] Executando testes unitarios e sinteticos...'
    cargo test --workspace
    if ($LASTEXITCODE -ne 0) { throw 'cargo test --workspace falhou.' }

    Write-Host '[UGEE][Bloco 4] Gerando bibliotecas C/C++...'
    cargo build -p ugee-ffi
    if ($LASTEXITCODE -ne 0) { throw 'cargo build -p ugee-ffi falhou.' }

    $include = Join-Path $workspaceRoot 'crates\ugee-ffi\include'
    $cTest = Join-Path $workspaceRoot 'teste\native\ffi\c_abi_smoke.c'
    $cppTest = Join-Path $workspaceRoot 'teste\native\ffi\cpp_raii_smoke.cpp'
    $cl = Get-Command cl.exe -ErrorAction SilentlyContinue
    $gcc = Get-Command gcc.exe -ErrorAction SilentlyContinue
    $gpp = Get-Command g++.exe -ErrorAction SilentlyContinue

    if ($cl) {
        Write-Host '[UGEE][Bloco 4] Compilando headers C com MSVC...'
        & $cl.Source /nologo /std:c17 /W4 /WX /I $include /c $cTest /Fo$((Join-Path $env:TEMP 'ugee_c_abi_smoke.obj'))
        if ($LASTEXITCODE -ne 0) { throw 'Compilacao do smoke test C falhou.' }
        Write-Host '[UGEE][Bloco 4] Compilando headers C++ com MSVC...'
        & $cl.Source /nologo /std:c++17 /EHsc /W4 /WX /I $include /c $cppTest /Fo$((Join-Path $env:TEMP 'ugee_cpp_raii_smoke.obj'))
        if ($LASTEXITCODE -ne 0) { throw 'Compilacao do smoke test C++ falhou.' }
    }
    elseif ($gcc -and $gpp) {
        Write-Host '[UGEE][Bloco 4] Compilando headers C/C++ com GCC...'
        & $gcc.Source -std=c11 -Wall -Wextra -Werror -I $include -fsyntax-only $cTest
        if ($LASTEXITCODE -ne 0) { throw 'Compilacao do smoke test C falhou.' }
        & $gpp.Source -std=c++17 -Wall -Wextra -Werror -I $include -fsyntax-only $cppTest
        if ($LASTEXITCODE -ne 0) { throw 'Compilacao do smoke test C++ falhou.' }
    }
    else {
        Write-Warning 'Nenhum compilador C/C++ (MSVC ou GCC/G++) encontrado; validacao de headers foi ignorada.'
    }

    $cmake = Get-Command cmake.exe -ErrorAction SilentlyContinue
    if ($cmake) {
        $staticLibrary = if ($env:OS -eq 'Windows_NT') {
            Join-Path $workspaceRoot 'target\debug\ugee_ffi.lib'
        } else {
            Join-Path $workspaceRoot 'target/debug/libugee_ffi.a'
        }
        if (Test-Path $staticLibrary) {
            $cmakeBuild = Join-Path $workspaceRoot 'target\ugee-ffi-cmake'
            Write-Host '[UGEE][Bloco 4] Configurando testes C/C++ com a biblioteca estatica...'
            & $cmake.Source -S (Join-Path $workspaceRoot 'crates\ugee-ffi') -B $cmakeBuild `
                -DUGEE_FFI_LIBRARY="$staticLibrary" -DUGEE_FFI_USE_STATIC_LIBRARY=ON
            if ($LASTEXITCODE -ne 0) { throw 'Configuracao CMake dos smoke tests falhou.' }
            & $cmake.Source --build $cmakeBuild --config Debug
            if ($LASTEXITCODE -ne 0) { throw 'Ligacao dos clientes C/C++ com ugee_ffi falhou.' }
            ctest --test-dir $cmakeBuild -C Debug --output-on-failure
            if ($LASTEXITCODE -ne 0) { throw 'Execucao dos smoke tests C/C++ falhou.' }
        } else {
            Write-Warning "Biblioteca estatica nao encontrada em $staticLibrary; testes de ligacao C/C++ foram ignorados."
        }
    }

    Write-Host '[UGEE][Bloco 4] Validacao concluida.'
}
finally {
    Pop-Location
}
