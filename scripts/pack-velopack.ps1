#requires -Version 5.1
[CmdletBinding()]
param(
    [switch]$SkipBuild,
    [switch]$SignFeed,
    [ValidatePattern('^\d+\.\d+\.\d+(-beta\.\d+)?$')]
    [string]$Version,
    [string]$OutputDir
)

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$root = Split-Path -Parent $PSScriptRoot
$declared = (Get-Content -LiteralPath (Join-Path $root 'package.json') -Raw | ConvertFrom-Json).version
if (-not $Version) { $Version = $declared }
if ($Version -ne $declared -or $Version -notmatch '^\d+\.\d+\.\d+(-beta\.\d+)?$' -or
    $Version -ne (Get-Content -LiteralPath (Join-Path $root 'src-tauri\tauri.conf.json') -Raw | ConvertFrom-Json).version) {
    throw 'Package, Tauri and release versions must match (X.Y.Z or X.Y.Z-beta.N).'
}
$channel = if ($Version.Contains('-beta.')) { 'win-beta' } else { 'win' }
if (-not $OutputDir) { $OutputDir = Join-Path $root "dist-velopack\$Version" }
$OutputDir = [IO.Path]::GetFullPath($OutputDir)
$stage = Join-Path $OutputDir 'stage'
$releases = Join-Path $OutputDir 'releases'
$exe = Join-Path $root 'src-tauri\target\release\skeel.exe'
$icon = Join-Path $root 'src-tauri\icons\icon.ico'
$splash = Join-Path $root 'design\skeel-splash.png'

function Get-SkeelRuntime([string]$Path) {
    # Sans --runtime, vpk suppose x86, y compris pour un binaire x64.
    $reader = [IO.BinaryReader]::new([IO.File]::OpenRead($Path))
    try {
        $reader.BaseStream.Position = 0x3c
        $reader.BaseStream.Position = $reader.ReadUInt32()
        if ($reader.ReadUInt32() -ne 0x4550) { throw "Executable Windows invalide : $Path" }
        switch ($reader.ReadUInt16()) {
            0x8664 { return 'win-x64' }
            0xAA64 { return 'win-arm64' }
            0x014c { return 'win-x86' }
            default { throw "Architecture Windows inconnue : $Path" }
        }
    } finally {
        $reader.Dispose()
    }
}

function Get-SkeelVpkDll {
    $tools = Join-Path $root '.tools'
    $folder = Join-Path $tools 'vpk'
    $dll = Join-Path $folder 'tools\net8.0\any\vpk.dll'
    if (Test-Path -LiteralPath $dll -PathType Leaf) { return $dll }

    $feed = 'https://api.nuget.org/v3-flatcontainer/vpk'
    $index = (Invoke-WebRequest -UseBasicParsing -Uri "$feed/index.json").Content | ConvertFrom-Json
    $stable = $index.versions | Where-Object { $_ -match '^\d+\.\d+\.\d+(\.\d+)?$' } |
        Sort-Object { [version]$_ } -Descending | Select-Object -First 1
    if (-not $stable) { throw 'NuGet ne propose aucune version stable de vpk.' }

    [void][IO.Directory]::CreateDirectory($tools)
    # Windows PowerShell 5.1 exige l'extension .zip pour Expand-Archive.
    $archive = Join-Path $tools ("vpk-{0}.zip" -f [Guid]::NewGuid().ToString('N'))
    Write-Host "Telechargement de vpk $stable depuis NuGet..."
    try {
        Invoke-WebRequest -UseBasicParsing -Uri "$feed/$stable/vpk.$stable.nupkg" -OutFile $archive
        Expand-Archive -LiteralPath $archive -DestinationPath $folder -Force
    } finally {
        if (Test-Path -LiteralPath $archive) { Remove-Item -LiteralPath $archive -Force }
    }
    if (-not (Test-Path -LiteralPath $dll -PathType Leaf)) {
        throw "vpk $stable est incompatible avec .NET 8. Installez la commande vpk dans le PATH."
    }
    return $dll
}

Push-Location -LiteralPath $root
try {
    if (-not $SkipBuild) {
        & npm.cmd run build
        if ($LASTEXITCODE -ne 0) { throw "Echec de npm run build ($LASTEXITCODE)." }
        # Le frontend vient d'etre compile. Eviter le second appel via beforeBuildCommand.
        & npx.cmd tauri build --no-bundle --config (Join-Path $root 'src-tauri\tauri.velopack.conf.json')
        if ($LASTEXITCODE -ne 0) { throw "Echec de la compilation Tauri ($LASTEXITCODE)." }
    }
    foreach ($asset in $exe, $icon, $splash) {
        if (-not (Test-Path -LiteralPath $asset -PathType Leaf)) { throw "Fichier absent : $asset" }
    }
    [void][IO.Directory]::CreateDirectory($stage)
    [void][IO.Directory]::CreateDirectory($releases)
    # Ne jamais embarquer de fichiers laisses dans le dossier par une autre tache.
    $extra = Get-ChildItem -LiteralPath $stage -Force | Where-Object { $_.Name -ne 'skeel.exe' }
    if ($extra) { throw "Le dossier $stage doit uniquement contenir skeel.exe." }
    Copy-Item -LiteralPath $exe -Destination (Join-Path $stage 'skeel.exe') -Force

    $runtime = Get-SkeelRuntime $exe
    $vpk = Get-Command vpk -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
    $packArgs = @(
        'pack', '--packId', 'Skeel', '--packVersion', $Version,
        '--packDir', $stage, '--mainExe', 'skeel.exe', '--runtime', $runtime,
        '--packTitle', 'Skeel', '--packAuthors', 'Skeel',
        '--icon', $icon, '--splashImage', $splash, '--splashProgressColor', '#34D399',
        '--channel', $channel, '--outputDir', $releases
    )
    if ($vpk) {
        & $vpk.Source @packArgs
    } else {
        $dotnet = Get-Command dotnet -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
        if (-not $dotnet) { throw 'Installez le runtime .NET 8 ou la commande vpk.' }
        $dll = Get-SkeelVpkDll
        & $dotnet.Source $dll @packArgs
    }
    if ($LASTEXITCODE -ne 0) { throw "Echec de vpk pack ($LASTEXITCODE)." }

    $feed = Join-Path $releases "releases.$channel.json"
    if ($SignFeed) {
        & (Join-Path $PSScriptRoot 'sign-update.ps1') -Feed $feed
        & (Join-Path $PSScriptRoot 'sign-update.ps1') -Feed $feed -VerifyOnly
    }
    $setup = Get-Item -LiteralPath (Join-Path $releases "Skeel-$channel-Setup.exe")
    if ($setup.Length -eq 0) { throw 'Installateur vide.' }
    Write-Host ("{0} ({1} octets, {2:N2} Mio)" -f $setup.FullName, $setup.Length, ($setup.Length / 1MB))
} finally {
    Pop-Location
}
