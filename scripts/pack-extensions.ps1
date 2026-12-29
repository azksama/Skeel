#requires -Version 5.1
[CmdletBinding()]
param([string]$OutputDir)
$ErrorActionPreference='Stop'
Add-Type -AssemblyName System.IO.Compression
Add-Type -AssemblyName System.IO.Compression.FileSystem
$root=Split-Path -Parent $PSScriptRoot
if (-not $OutputDir) { $OutputDir=Join-Path $root 'dist-extensions' }
$OutputDir=[IO.Path]::GetFullPath($OutputDir)
$source=Join-Path $root 'extension'
$version=(Get-Content (Join-Path $root 'package.json') -Raw | ConvertFrom-Json).version
[void][IO.Directory]::CreateDirectory($OutputDir)
foreach($browser in 'Chrome','Firefox'){
    $out=Join-Path $OutputDir $browser
    [void][IO.Directory]::CreateDirectory($out)
    $manifest=Get-Content (Join-Path $source 'manifest.json') -Encoding UTF8 -Raw | ConvertFrom-Json
    if($manifest.version -ne ($version -split '-')[0]){throw 'Extension and app versions differ'}
    if ($browser -eq 'Firefox') {
        $manifest | Add-Member -NotePropertyName browser_specific_settings -NotePropertyValue @{
            gecko=@{id='skeel@azksama.github.io';strict_min_version='140.0';data_collection_permissions=@{required=@('none')}}
            gecko_android=@{strict_min_version='142.0'}
        }
    }
    $utf8=[Text.UTF8Encoding]::new($false)
    [IO.File]::WriteAllText((Join-Path $out 'manifest.json'),($manifest | ConvertTo-Json -Depth 10),$utf8)
    $package=Join-Path $OutputDir "Skeel-$browser.zip"
    $allowed=@('manifest.json','content.js','button.css','icon-32.png','icon-128.png')
    foreach ($name in $allowed[1..4]){Copy-Item -LiteralPath (Join-Path $source $name) -Destination $out -Force}
    $tempPath=Join-Path $OutputDir ("package-"+[guid]::NewGuid().ToString("N")+".zip")
    $zip=[IO.Compression.ZipFile]::Open($tempPath,[IO.Compression.ZipArchiveMode]::Create)
    try{
        foreach ($name in $allowed){
            [void][IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip,(Join-Path $out $name),$name)
        }
    }finally{$zip.Dispose()}
    [IO.File]::Copy($tempPath,$package,$true)
    Remove-Item -LiteralPath $tempPath
    Get-Item -LiteralPath $package | Select-Object Name,Length
}
