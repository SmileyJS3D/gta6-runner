$ErrorActionPreference = 'Stop'

$vswhere = 'C:\Program Files (x86)\Microsoft Visual Studio\Installer\vswhere.exe'
if (-not (Test-Path -LiteralPath $vswhere)) {
    throw "Visual Studio locator not found: $vswhere"
}

$vsPath = & $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
if (-not $vsPath) {
    throw 'Visual Studio C++ Build Tools were not found.'
}

$projectRoot = Split-Path -Parent $PSScriptRoot
$source = Join-Path $projectRoot 'native\d3d12_timestamp_probe.cpp'
$outputDir = Join-Path $projectRoot 'target\native-probe'
$outputExe = Join-Path $outputDir 'd3d12_timestamp_probe.exe'
$objectFile = Join-Path $outputDir 'd3d12_timestamp_probe.obj'

New-Item -ItemType Directory -Force -Path $outputDir | Out-Null
$vcToolsRoot = Join-Path $vsPath 'VC\Tools\MSVC'
$toolsetVersionFile = Join-Path $vsPath 'VC\Auxiliary\Build\Microsoft.VCToolsVersion.default.txt'
if (Test-Path -LiteralPath $toolsetVersionFile) {
    $toolsetVersion = (Get-Content -LiteralPath $toolsetVersionFile -Raw).Trim()
} else {
    $toolsetVersion = Get-ChildItem -LiteralPath $vcToolsRoot -Directory |
        Sort-Object Name -Descending |
        Select-Object -First 1 -ExpandProperty Name
}
$toolsetRoot = Join-Path $vcToolsRoot $toolsetVersion
$compilerBin = Join-Path $toolsetRoot 'bin\Hostx64\x64'
$kitsRoot = 'C:\Program Files (x86)\Windows Kits\10'
$sdkVersion = Get-ChildItem -LiteralPath (Join-Path $kitsRoot 'Lib') -Directory |
    Sort-Object Name -Descending |
    Select-Object -First 1 -ExpandProperty Name
$sdkInclude = Join-Path $kitsRoot "Include\$sdkVersion"
$sdkLib = Join-Path $kitsRoot "Lib\$sdkVersion"

foreach ($requiredPath in @(
    (Join-Path $compilerBin 'cl.exe'),
    (Join-Path $sdkInclude 'um\d3d12.h'),
    (Join-Path $sdkLib 'um\x64\d3d12.lib'),
    (Join-Path $sdkLib 'um\x64\dxgi.lib')
)) {
    if (-not (Test-Path -LiteralPath $requiredPath)) {
        throw "Required MSVC/Windows SDK component not found: $requiredPath"
    }
}

$includePaths = @(
    (Join-Path $toolsetRoot 'include'),
    (Join-Path $sdkInclude 'ucrt'),
    (Join-Path $sdkInclude 'shared'),
    (Join-Path $sdkInclude 'um'),
    (Join-Path $sdkInclude 'winrt'),
    (Join-Path $sdkInclude 'cppwinrt')
) -join ';'
$libPaths = @(
    (Join-Path $toolsetRoot 'lib\x64'),
    (Join-Path $sdkLib 'ucrt\x64'),
    (Join-Path $sdkLib 'um\x64')
) -join ';'
$vsDevCmd = Join-Path $vsPath 'Common7\Tools\VsDevCmd.bat'
if (-not (Test-Path -LiteralPath $vsDevCmd)) {
    Write-Warning 'VsDevCmd.bat is absent; using explicit installed MSVC and Windows SDK paths.'
}

$buildCommand = 'set "PATH={0};%PATH%" && set "INCLUDE={1}" && set "LIB={2}" && cl /nologo /std:c++17 /EHsc /O2 /W4 /Fo"{3}" /Fe"{4}" "{5}" d3d12.lib dxgi.lib' -f $compilerBin, $includePaths, $libPaths, $objectFile, $outputExe, $source
& $env:ComSpec /c $buildCommand
if ($LASTEXITCODE -ne 0) {
    throw "D3D12 probe compilation failed with exit code $LASTEXITCODE"
}

Write-Output "Built $outputExe"
