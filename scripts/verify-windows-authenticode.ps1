[CmdletBinding()]
param(
    [Parameter(Mandatory)]
    [string[]]$Path,
    [ValidateNotNullOrEmpty()]
    [string]$ExpectedPublisher = 'NodeLoc LLC'
)

$ErrorActionPreference = 'Stop'
$retiredThumbprint = '9A6EE51A6A437603ACEE9ADC5F1A5F13329A7E59'

foreach ($entry in $Path) {
    $file = Get-Item -LiteralPath $entry
    if ($file.PSIsContainer) {
        throw "Expected a release file: $entry"
    }
    $signature = Get-AuthenticodeSignature -LiteralPath $file.FullName
    $certificate = $signature.SignerCertificate
    if ($certificate -and $certificate.Thumbprint -eq $retiredThumbprint) {
        throw "Retired Windows signing certificate found in $($file.Name)."
    }
    if ($signature.Status -ne 'Valid' -or !$certificate) {
        throw "Windows cannot validate the signature of $($file.Name): $($signature.StatusMessage)"
    }
    $publisher = $certificate.GetNameInfo([Security.Cryptography.X509Certificates.X509NameType]::SimpleName, $false)
    if ($publisher -ne $ExpectedPublisher) {
        throw "Unexpected publisher for $($file.Name): $publisher"
    }
    if (!$signature.TimeStamperCertificate) {
        throw "Trusted timestamp missing from $($file.Name)."
    }
    [pscustomobject]@{
        File = $file.FullName
        SHA256 = (Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
        Publisher = $publisher
        SignerThumbprint = $certificate.Thumbprint
        TimestampSigner = $signature.TimeStamperCertificate.Subject
        Status = 'Valid'
    }
}
