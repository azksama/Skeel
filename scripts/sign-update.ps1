#requires -Version 5.1
# The private key never leaves the Windows user profile or travels on the command line.
[CmdletBinding(DefaultParameterSetName='Sign')]
param(
    [Parameter(Mandatory, ParameterSetName='Init')][switch]$Initialize,
    [Parameter(Mandatory, ParameterSetName='Sign')][string]$Feed,
    [Parameter(ParameterSetName='Sign')][switch]$VerifyOnly
)
$ErrorActionPreference='Stop'
Add-Type -AssemblyName System.Security
$root=Split-Path -Parent $PSScriptRoot
$pub=Join-Path $root 'src-tauri\data\update-key.hex'
$dir=Join-Path $env:LOCALAPPDATA 'SkeelRelease'
$private=Join-Path $dir 'update-ed25519.dpapi'
$node=Get-Command node -CommandType Application | Select-Object -First 1
$scope=[Security.Cryptography.DataProtectionScope]::CurrentUser
if ($Initialize) {
    if ((Test-Path -LiteralPath $pub) -or (Test-Path -LiteralPath $private)) { throw "Signing key already exists. Refusing to overwrite." }
    [void][IO.Directory]::CreateDirectory($dir)
    $keys=& $node.Source -e "const c=require('node:crypto'),k=c.generateKeyPairSync('ed25519');console.log(JSON.stringify({secret:k.privateKey.export({format:'der',type:'pkcs8'}).toString('base64'),pub:Buffer.from(k.publicKey.export({format:'jwk'}).x,'base64url').toString('hex')}))" | ConvertFrom-Json
    if ($LASTEXITCODE -ne 0 -or $keys.pub -notmatch '^[a-f0-9]{64}$') { throw 'Key generation failed' }
    $bytes=[Convert]::FromBase64String($keys.secret)
    try { [IO.File]::WriteAllBytes($private,[Security.Cryptography.ProtectedData]::Protect($bytes,$null,$scope)) }
    finally { [Array]::Clear($bytes,0,$bytes.Length);$keys.secret=$null }
    [IO.File]::WriteAllText($pub,$keys.pub+[char]10,[Text.Encoding]::ASCII)
    Write-Output 'Ed25519 public key recorded. Private key protected by Windows DPAPI for this user.'
    return
}
$source=(Get-Item -LiteralPath $Feed).FullName
if ([IO.Path]::GetFileName($source) -notin 'releases.win.json','releases.win-beta.json'){throw 'Unsupported feed.'}
if ($VerifyOnly) { $inputKey='verify' } else {
    $clear=[Security.Cryptography.ProtectedData]::Unprotect([IO.File]::ReadAllBytes($private),$null,$scope)
    try {$inputKey=[Convert]::ToBase64String($clear)}
    finally {[Array]::Clear($clear,0,$clear.Length)}
}
try {
    $inputKey | & $node.Source (Join-Path $PSScriptRoot 'sign-update.mjs') $source $pub
    if ($LASTEXITCODE -ne 0) {throw 'Update signature could not be verified.'}
} finally {$inputKey=$null}
