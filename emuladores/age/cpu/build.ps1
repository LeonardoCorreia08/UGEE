# Run from an x64 Visual Studio Developer PowerShell or with MinGW-w64 in PATH.
$ErrorActionPreference = 'Stop'
Push-Location $PSScriptRoot
try {
    if (Get-Command x86_64-w64-mingw32-gcc -ErrorAction SilentlyContinue) {
        & x86_64-w64-mingw32-gcc -O2 -Wall -Wextra -Werror -shared -static-libgcc -o ugee_age_cpu.dll age_cpu.c
    } elseif (Get-Command cl.exe -ErrorAction SilentlyContinue) {
        & cl.exe /nologo /O2 /LD age_cpu.c /link /MACHINE:X64 /OUT:ugee_age_cpu.dll
    } else {
        throw 'Instale MinGW-w64 x64 ou use o Developer PowerShell x64 do Visual Studio.'
    }
    if ($LASTEXITCODE -ne 0) { throw "Falha na compilação: $LASTEXITCODE" }
} finally {
    Pop-Location
}
