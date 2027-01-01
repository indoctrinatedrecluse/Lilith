$ErrorActionPreference = "Stop"
$repo = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
$buildDir = Join-Path $repo "build"
$vfs = Join-Path $buildDir "lilith-fs-v.exe"
$app = Join-Path $buildDir "lilith.exe"
$fixture = Join-Path $buildDir ("smoke-index-" + [guid]::NewGuid().ToString("N"))
$index = Join-Path $buildDir ("smoke-index-" + [guid]::NewGuid().ToString("N") + ".jsonl")
$archiveArtifacts = @()

try {
    $nested = Join-Path $fixture "nested"
    New-Item -ItemType Directory -Force -Path $nested | Out-Null
    $same = "duplicate payload " + ("x" * 2040)
    [System.IO.File]::WriteAllText((Join-Path $fixture "duplicate-a.txt"), $same)
    [System.IO.File]::WriteAllText((Join-Path $nested "duplicate-b.txt"), $same)
    [System.IO.File]::WriteAllText((Join-Path $nested "unique.txt"), ("unique payload " + ("y" * 2040)))

    $indexOutput = @(& $vfs --index $fixture $index)
    if ($LASTEXITCODE -ne 0) { throw "V filesystem indexing failed." }
    $indexed = $indexOutput | ForEach-Object { try { $_ | ConvertFrom-Json } catch { $null } } | Where-Object { $_.type -eq "indexed" } | Select-Object -Last 1
    if ($null -eq $indexed -or $indexed.count -ne 4) { throw "Index smoke check expected 4 entries; got '$($indexed.count)'." }

    $searchOutput = @(& $vfs --search $index "name:duplicate type:document ext:txt size>=2kb")
    if ($LASTEXITCODE -ne 0) { throw "V filesystem search failed." }
    $searchItems = @($searchOutput | ForEach-Object { try { $_ | ConvertFrom-Json } catch { $null } } | Where-Object { $_.type -eq "search_item" })
    if ($searchItems.Count -ne 2) { throw "Advanced search smoke check expected 2 matches; got $($searchItems.Count)." }

    $duplicateOutput = @(& $vfs --duplicates $index)
    if ($LASTEXITCODE -ne 0) { throw "V filesystem duplicate detection failed." }
    $groups = @($duplicateOutput | ForEach-Object { try { $_ | ConvertFrom-Json } catch { $null } } | Where-Object { $_.type -eq "duplicate_group" })
    if ($groups.Count -ne 1 -or $groups[0].items.Count -ne 2) { throw "Duplicate smoke check expected one two-file group." }

    $formats = @(
        @{ Ext = ".zip"; Args = @("-a", "-cf") },
        @{ Ext = ".tar"; Args = @("-cf") },
        @{ Ext = ".tar.gz"; Args = @("-czf") },
        @{ Ext = ".tar.bz2"; Args = @("-cjf") },
        @{ Ext = ".tar.xz"; Args = @("-cJf") },
        @{ Ext = ".tar.zst"; Args = @("--zstd", "-cf") }
    )
    foreach ($format in $formats) {
        $archive = Join-Path $buildDir ("smoke-archive-" + [guid]::NewGuid().ToString("N") + $format.Ext)
        $extract = Join-Path $buildDir ("smoke-extract-" + [guid]::NewGuid().ToString("N"))
        $archiveArtifacts += $archive
        $archiveArtifacts += $extract
        & tar.exe @($format.Args) $archive -C $fixture nested/unique.txt
        if ($LASTEXITCODE -ne 0) { throw "Could not create $($format.Ext) archive smoke fixture." }
        $archiveList = @(& $vfs --archive-list $archive)
        if ($LASTEXITCODE -ne 0 -or ($archiveList -join "`n") -notmatch "nested/unique.txt") { throw "$($format.Ext) archive listing smoke check failed." }
        & $vfs --archive-extract $archive $extract | Out-Null
        if ($LASTEXITCODE -ne 0 -or -not (Test-Path -LiteralPath (Join-Path $extract "nested\unique.txt"))) { throw "$($format.Ext) safe extraction smoke check failed." }
        if ($format.Ext -eq ".zip") { $appArchive = $archive }
    }

    $appExtract = Join-Path $buildDir ("smoke-app-extract-" + [guid]::NewGuid().ToString("N"))
    $archiveArtifacts += $appExtract
    & $app --workspace vault --path $fixture --fs-command archive_extract --fs-path $appArchive --fs-dst $appExtract --exit-on-fs --frames 400
    if ($LASTEXITCODE -ne 0 -or -not (Test-Path -LiteralPath (Join-Path $appExtract "nested\unique.txt"))) { throw "Blood app archive extraction integration smoke check failed." }

    & $app --workspace vault --path $fixture --fs-command search --fs-path $index --fs-dst "name:duplicate ext:txt" --exit-on-fs --frames 400
    if ($LASTEXITCODE -ne 0) { throw "Blood application search integration smoke check failed." }
    Write-Host "Index, search, exact duplicates, six archive formats, and app-driven archive extraction passed." -ForegroundColor Green
} finally {
    if (Test-Path -LiteralPath $fixture) { Remove-Item -LiteralPath $fixture -Recurse -Force }
    if (Test-Path -LiteralPath $index) { Remove-Item -LiteralPath $index -Force }
    foreach ($artifact in $archiveArtifacts) {
        if (Test-Path -LiteralPath $artifact -PathType Container) { Remove-Item -LiteralPath $artifact -Recurse -Force }
        elseif (Test-Path -LiteralPath $artifact) { Remove-Item -LiteralPath $artifact -Force }
    }
}
