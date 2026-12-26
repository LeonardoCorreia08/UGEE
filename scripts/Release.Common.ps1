Set-StrictMode -Version Latest

function Get-UgeeSha256 {
    param([Parameter(Mandatory = $true)][string]$Path)
    return (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
}

function Resolve-UgeeSafePath {
    param(
        [Parameter(Mandatory = $true)][string]$Root,
        [Parameter(Mandatory = $true)][string]$RelativePath
    )

    if ([string]::IsNullOrWhiteSpace($RelativePath)) {
        throw 'Caminho vazio no manifesto de release.'
    }
    if ([IO.Path]::IsPathRooted($RelativePath) -or $RelativePath -match '^[A-Za-z]:') {
        throw "Caminho absoluto não permitido no pacote: $RelativePath"
    }

    $segments = $RelativePath -replace '\\', '/' -split '/'
    if ($segments -contains '..' -or $segments -contains '') {
        throw "Caminho relativo inseguro no pacote: $RelativePath"
    }

    $rootFull = [IO.Path]::GetFullPath($Root).TrimEnd([IO.Path]::DirectorySeparatorChar, [IO.Path]::AltDirectorySeparatorChar)
    $candidate = [IO.Path]::GetFullPath((Join-Path $rootFull ($RelativePath -replace '/', [IO.Path]::DirectorySeparatorChar)))
    $prefix = $rootFull + [IO.Path]::DirectorySeparatorChar
    if (-not $candidate.StartsWith($prefix, [StringComparison]::OrdinalIgnoreCase)) {
        throw "Caminho escapa da raiz do pacote: $RelativePath"
    }
    return $candidate
}

function Test-UgeeReleasePayload {
    param([Parameter(Mandatory = $true)][string]$Root)

    $rootFull = [IO.Path]::GetFullPath($Root)
    $manifestPath = Join-Path $rootFull 'release-manifest.json'
    if (-not (Test-Path -LiteralPath $manifestPath -PathType Leaf)) {
        throw "release-manifest.json não encontrado em $rootFull"
    }

    $manifest = Get-Content -LiteralPath $manifestPath -Raw -Encoding UTF8 | ConvertFrom-Json
    if ($manifest.product -ne 'UGEE' -or [int]$manifest.schemaVersion -ne 1) {
        throw 'Manifesto de distribuição UGEE inválido ou incompatível.'
    }
    if ($manifest.version -notmatch '^\d+\.\d+\.\d+([+-][0-9A-Za-z.-]+)?$') {
        throw "Versão inválida no manifesto: $($manifest.version)"
    }
    if (-not $manifest.files -or $manifest.files.Count -eq 0) {
        throw 'Manifesto não contém arquivos para validar.'
    }

    $seen = @{}
    foreach ($entry in $manifest.files) {
        $relative = [string]$entry.path
        $key = $relative.ToLowerInvariant()
        if ($seen.ContainsKey($key)) { throw "Arquivo duplicado no manifesto: $relative" }
        $seen[$key] = $true

        $filePath = Resolve-UgeeSafePath -Root $rootFull -RelativePath $relative
        if (-not (Test-Path -LiteralPath $filePath -PathType Leaf)) {
            throw "Arquivo da distribuição ausente: $relative"
        }
        $item = Get-Item -LiteralPath $filePath -Force
        $cursor = $filePath
        while ($cursor.StartsWith($rootFull, [StringComparison]::OrdinalIgnoreCase)) {
            $pathItem = Get-Item -LiteralPath $cursor -Force
            if (($pathItem.Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0) {
                throw "Link/reparse point não permitido no payload: $relative"
            }
            $parentCursor = Split-Path -Parent $cursor
            if ([string]::IsNullOrWhiteSpace($parentCursor) -or $parentCursor -eq $cursor) { break }
            $cursor = $parentCursor
        }
        if ([int64]$item.Length -ne [int64]$entry.length) {
            throw "Tamanho divergente para $relative. Esperado $($entry.length), encontrado $($item.Length)."
        }
        $actualHash = Get-UgeeSha256 -Path $filePath
        if ($actualHash -ne ([string]$entry.sha256).ToLowerInvariant()) {
            throw "SHA-256 divergente para $relative."
        }
    }
    return $manifest
}

function Expand-UgeeReleaseZip {
    param(
        [Parameter(Mandatory = $true)][string]$ZipPath,
        [Parameter(Mandatory = $true)][string]$Destination,
        [Parameter(Mandatory = $true)][string]$ExpectedSha256
    )

    $zipFull = [IO.Path]::GetFullPath($ZipPath)
    if (-not (Test-Path -LiteralPath $zipFull -PathType Leaf)) { throw "ZIP não encontrado: $zipFull" }
    $actualZipHash = Get-UgeeSha256 -Path $zipFull
    if ($actualZipHash -ne $ExpectedSha256.Trim().ToLowerInvariant()) {
        throw 'SHA-256 do ZIP não confere com o checksum fornecido.'
    }

    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $destinationFull = [IO.Path]::GetFullPath($Destination)
    New-Item -ItemType Directory -Path $destinationFull -Force | Out-Null
    $archive = [IO.Compression.ZipFile]::OpenRead($zipFull)
    try {
        foreach ($entry in $archive.Entries) {
            $entryPath = $entry.FullName.TrimEnd([char[]]@('/', [char]92))
            if ([string]::IsNullOrWhiteSpace($entryPath)) { continue }
            $null = Resolve-UgeeSafePath -Root $destinationFull -RelativePath $entryPath
        }
    }
    finally { $archive.Dispose() }
    Expand-Archive -LiteralPath $zipFull -DestinationPath $destinationFull -Force
}

function Copy-UgeeReleasePayload {
    param(
        [Parameter(Mandatory = $true)][string]$SourceRoot,
        [Parameter(Mandatory = $true)][string]$Destination
    )
    $manifest = Test-UgeeReleasePayload -Root $SourceRoot
    $destinationFull = [IO.Path]::GetFullPath($Destination)
    New-Item -ItemType Directory -Path $destinationFull -Force | Out-Null
    foreach ($entry in @($manifest.files)) {
        $sourceFile = Resolve-UgeeSafePath -Root $SourceRoot -RelativePath ([string]$entry.path)
        $targetFile = Resolve-UgeeSafePath -Root $destinationFull -RelativePath ([string]$entry.path)
        $targetDirectory = Split-Path -Parent $targetFile
        New-Item -ItemType Directory -Path $targetDirectory -Force | Out-Null
        Copy-Item -LiteralPath $sourceFile -Destination $targetFile -Force
    }
    foreach ($metadataFile in @('release-manifest.json', 'checksums.sha256')) {
        $sourceMetadata = Join-Path $SourceRoot $metadataFile
        if (Test-Path -LiteralPath $sourceMetadata -PathType Leaf) {
            Copy-Item -LiteralPath $sourceMetadata -Destination (Join-Path $destinationFull $metadataFile) -Force
        }
    }
    return $manifest
}
