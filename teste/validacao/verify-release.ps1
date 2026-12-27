param(
    [Parameter(Mandatory = $true)][string]$ZipPath,
    [Parameter(Mandatory = $true)][string]$ExpectedSha256,
    [switch]$RequireAuthenticode
)

$ErrorActionPreference = 'Stop'
$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$helper = Join-Path $repoRoot 'scripts\Release.Common.ps1'
. $helper
$temp = Join-Path ([IO.Path]::GetTempPath()) ('ugee-release-verify-' + [Guid]::NewGuid().ToString('N'))
try {
    Expand-UgeeReleaseZip -ZipPath $ZipPath -Destination $temp -ExpectedSha256 $ExpectedSha256
    $manifest = Test-UgeeReleasePayload -Root $temp
    if ($RequireAuthenticode) {
        $signedDirectories = @((Join-Path $temp 'bin'))
        if ($manifest.containsDesktopApp -eq $true) { $signedDirectories += (Join-Path $temp 'desktop-bundles') }
        $binaries = @($signedDirectories | Where-Object { Test-Path -LiteralPath $_ -PathType Container } | ForEach-Object {
            Get-ChildItem -LiteralPath $_ -File -Recurse -ErrorAction SilentlyContinue | Where-Object { $_.Extension -in @('.exe', '.dll', '.msi') }
        })
        if (-not $binaries -or $binaries.Count -eq 0) { throw 'Nenhum executável/biblioteca/instalador para verificar assinatura.' }
        foreach ($binary in $binaries) {
            $signature = Get-AuthenticodeSignature -LiteralPath $binary.FullName
            if ($signature.Status -ne 'Valid') { throw "Assinatura Authenticode não válida: $($binary.Name) ($($signature.Status))." }
        }
    }
    Write-Host "Release UGEE $($manifest.version) íntegro e validado." -ForegroundColor Green
    Write-Host "Arquivos verificados: $(@($manifest.files).Count)"
}
finally {
    if (Test-Path -LiteralPath $temp) { Remove-Item -LiteralPath $temp -Recurse -Force -ErrorAction SilentlyContinue }
}
