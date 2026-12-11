[CmdletBinding()]
param(
    [Parameter(Mandatory)]
    [string]$Path
)

$ErrorActionPreference = 'Stop'
$required = @{
    NODECLOAK_SIGNTOOL = 'signtool.exe'
    NODECLOAK_SIGNING_DLIB = 'Azure.CodeSigning.Dlib.dll'
    NODECLOAK_SIGNING_METADATA = 'Artifact Signing metadata JSON'
}
$configured = @{}
foreach ($key in $required.Keys) {
    $value = [Environment]::GetEnvironmentVariable($key)
    if (!$value -or !(Test-Path -LiteralPath $value -PathType Leaf)) {
        throw "Configure $key with the path to $($required[$key])."
    }
    $configured[$key] = (Get-Item -LiteralPath $value).FullName
}

$metadata = Get-Content -LiteralPath $configured.NODECLOAK_SIGNING_METADATA -Raw | ConvertFrom-Json
if (!$metadata.CodeSigningAccountName -or !$metadata.CertificateProfileName -or
    $metadata.Endpoint -notmatch '^https://[a-z0-9-]+\.codesigning\.azure\.net/?$') {
    throw 'Expected an Azure Artifact Signing account, certificate profile and regional endpoint.'
}

$file = Get-Item -LiteralPath $Path
if ($file.PSIsContainer) {
    throw "Expected a release file: $Path"
}
$signingArguments = @(
    'sign', '/fd', 'SHA256', '/tr', 'http://timestamp.acs.microsoft.com', '/td', 'SHA256',
    '/dlib', $configured.NODECLOAK_SIGNING_DLIB, '/dmdf', $configured.NODECLOAK_SIGNING_METADATA,
    $file.FullName
)
& $configured.NODECLOAK_SIGNTOOL @signingArguments
if ($LASTEXITCODE -ne 0) {
    throw "Signing failed for $($file.Name) with exit code $LASTEXITCODE."
}
& $configured.NODECLOAK_SIGNTOOL verify /pa /all /tw $file.FullName
if ($LASTEXITCODE -ne 0) {
    throw "SignTool verification failed for $($file.Name) with exit code $LASTEXITCODE."
}
& (Join-Path $PSScriptRoot 'verify-windows-authenticode.ps1') -Path $file.FullName | Format-List
