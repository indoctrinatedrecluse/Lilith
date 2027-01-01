$ErrorActionPreference = "Stop"
Set-StrictMode -Version Latest

$runApp = $false
$skipTests = $false
foreach ($arg in $args) {
    switch -Regex ($arg) {
        '^(?i)-run$|^(?i)--run$' { $runApp = $true }
        '^(?i)--skip-tests$|^(?i)-skiptests$|^(?i)-skip-tests$' { $skipTests = $true }
        default { throw "Unknown argument '$arg'. Use -run and/or --skip-tests." }
    }
}

$repo = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
$buildDir = Join-Path $repo "build"
$bloodExe = if (Get-Command blood -ErrorAction SilentlyContinue) { (Get-Command blood).Source } else { "C:\blood\bin\blood.exe" }
$vExe = if (Get-Command v -ErrorAction SilentlyContinue) { (Get-Command v).Source } else { "C:\v\v.exe" }
$cargoExe = (Get-Command cargo -ErrorAction Stop).Source

foreach ($tool in @(@{Name="Blood";Path=$bloodExe}, @{Name="V";Path=$vExe}, @{Name="Cargo";Path=$cargoExe})) {
    if (-not (Test-Path -LiteralPath $tool.Path -PathType Leaf)) {
        throw "$($tool.Name) compiler was not found at '$($tool.Path)'. Add it to PATH or install it at the documented location."
    }
}

function Invoke-Checked {
    param([string]$Label, [scriptblock]$Command)
    Write-Host "`n== $Label ==" -ForegroundColor Cyan
    & $Command
    if ($LASTEXITCODE -ne 0) { throw "$Label failed with exit code $LASTEXITCODE." }
}

Push-Location $repo
try {
    New-Item -ItemType Directory -Force -Path $buildDir | Out-Null

    Invoke-Checked "Blood typecheck" { & $bloodExe check }
    Invoke-Checked "Blood lint" { & $bloodExe lint }
    Invoke-Checked "Build V filesystem engine" { & $vExe -prod -cc msvc -o (Join-Path $buildDir "lilith-fs-v.exe") (Join-Path $repo "engines\filesystem-v\main.v") }
    Invoke-Checked "Build Rust renderer" { & $cargoExe build --release --offline --manifest-path (Join-Path $repo "engines\renderer-wgpu\Cargo.toml") }
    Invoke-Checked "Build Rust download engine" { & $cargoExe build --release --offline --manifest-path (Join-Path $repo "engines\downloads-rust\Cargo.toml") }

    Copy-Item -LiteralPath (Join-Path $repo "engines\renderer-wgpu\target\release\lilith_r3d.dll") -Destination (Join-Path $buildDir "lilith_r3d.dll") -Force
    Copy-Item -LiteralPath (Join-Path $repo "engines\downloads-rust\target\release\lilith-dl-rs.exe") -Destination (Join-Path $buildDir "lilith-dl-rs.exe") -Force
    $avatarAssets = @(
        @{ Source = (Join-Path $repo "assets\DaemonGirl_BusinessSuit_Rigged.glb"); Name = "DaemonGirl_BusinessSuit_Rigged.glb" },
        @{ Source = (Join-Path $repo "assets\DaemonGirl_FacialExpressionMorphs.glb"); Name = "DaemonGirl_FacialExpressionMorphs.glb" }
    )
    if (Test-Path -LiteralPath $avatarAssets[0].Source -PathType Leaf) {
        $assetDir = Join-Path $buildDir "assets"
        New-Item -ItemType Directory -Force -Path $assetDir | Out-Null
        foreach ($asset in $avatarAssets) {
            if (Test-Path -LiteralPath $asset.Source -PathType Leaf) {
                Copy-Item -LiteralPath $asset.Source -Destination (Join-Path $assetDir $asset.Name) -Force
            }
        }
        $textureDir = Join-Path $repo "assets\textures"
        if (Test-Path -LiteralPath $textureDir -PathType Container) {
            Copy-Item -LiteralPath $textureDir -Destination (Join-Path $assetDir "textures") -Recurse -Force
        }
    }

    Invoke-Checked "Build Lilith app" { & $bloodExe build -o (Join-Path $buildDir "lilith.exe") }

    if (-not $skipTests) {
        Invoke-Checked "Blood tests" { & $bloodExe test --offline }
        Invoke-Checked "V filesystem tests" { & $vExe test (Join-Path $repo "engines\filesystem-v") }
        Invoke-Checked "Rust renderer tests" { & $cargoExe test --release --offline --manifest-path (Join-Path $repo "engines\renderer-wgpu\Cargo.toml") }
        Invoke-Checked "Rust download tests" { & $cargoExe test --release --offline --manifest-path (Join-Path $repo "engines\downloads-rust\Cargo.toml") }
        Write-Host "`n== Indexed search integration ==" -ForegroundColor Cyan
        & (Join-Path $PSScriptRoot "smoke.ps1")

        Invoke-Checked "App CLI smoke checks" {
            $version = & (Join-Path $buildDir "lilith.exe") --version
            if ($LASTEXITCODE -ne 0 -or $version -notmatch "Lilith 0\.1\.0") { throw "Version smoke check failed: $version" }
            $diagnostics = & (Join-Path $buildDir "lilith.exe") --diagnostics
            $diagnosticsText = $diagnostics -join "`n"
            if ($LASTEXITCODE -ne 0 -or $diagnosticsText -notmatch "3D renderer: available" -or $diagnosticsText -notmatch "V filesystem: available" -or $diagnosticsText -notmatch "Rust downloads: available") {
                throw "Diagnostics smoke check failed: $diagnostics"
            }
            & (Join-Path $buildDir "lilith.exe") --frames 8 --workspace rituals
            if ($LASTEXITCODE -ne 0) { throw "Windowed app smoke check failed with exit code $LASTEXITCODE." }
        }
    } else {
        Write-Host "Tests skipped by --skip-tests; all engines and the app were built." -ForegroundColor Yellow
    }

    if ($runApp) {
        Write-Host "`n== Run Lilith ==" -ForegroundColor Cyan
        & (Join-Path $buildDir "lilith.exe")
        if ($LASTEXITCODE -ne 0) { throw "Lilith exited with code $LASTEXITCODE." }
    }
} finally {
    Pop-Location
}
