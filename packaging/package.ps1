param(
    [string]$Version = "0.1.0",
    [string]$OutputRoot = ""
)

$ErrorActionPreference = "Stop"
$repo = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
$buildDir = Join-Path $repo "build"
if ([string]::IsNullOrWhiteSpace($OutputRoot)) {
    $OutputRoot = Join-Path $repo "dist"
} elseif (-not [System.IO.Path]::IsPathRooted($OutputRoot)) {
    $OutputRoot = Join-Path $repo $OutputRoot
}
$outDir = Join-Path $OutputRoot "Lilith-$Version"

$required = @(
    "lilith.exe",
    "lilith_r3d.dll",
    "lilith-fs-v.exe",
    "lilith-dl-rs.exe"
)
foreach ($name in $required) {
    $source = Join-Path $buildDir $name
    if (-not (Test-Path -LiteralPath $source -PathType Leaf)) {
        throw "Missing build artifact: $source. Build the renderer, V engine, Rust download engine, and Blood app first."
    }
}

New-Item -ItemType Directory -Force -Path $outDir | Out-Null
foreach ($name in $required) {
    Copy-Item -LiteralPath (Join-Path $buildDir $name) -Destination (Join-Path $outDir $name) -Force
}
Copy-Item -LiteralPath (Join-Path $PSScriptRoot "README.md") -Destination (Join-Path $outDir "README.txt") -Force
$avatarAssets = @(
    @{ Source = (Join-Path $repo "assets\DaemonGirl_BusinessSuit_Rigged.glb"); Name = "DaemonGirl_BusinessSuit_Rigged.glb" },
    @{ Source = (Join-Path $repo "assets\DaemonGirl_FacialExpressionMorphs.glb"); Name = "DaemonGirl_FacialExpressionMorphs.glb" }
)
if (Test-Path -LiteralPath $avatarAssets[0].Source -PathType Leaf) {
    $assetDir = Join-Path $outDir "assets"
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
Write-Output "Packaged Lilith $Version to $outDir"
