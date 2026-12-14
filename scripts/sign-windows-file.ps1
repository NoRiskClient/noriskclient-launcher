param([Parameter(Mandatory)][string]$Path)

$ErrorActionPreference = 'Stop'

function Invoke-Signing([string]$File) {
  Invoke-ArtifactSigning `
    -Endpoint $env:AZURE_SIGNING_ENDPOINT `
    -CodeSigningAccountName $env:AZURE_SIGNING_ACCOUNT `
    -CertificateProfileName $env:AZURE_CERT_PROFILE `
    -Files $File `
    -FileDigest SHA256 `
    -TimestampRfc3161 'http://timestamp.acs.microsoft.com' `
    -TimestampDigest SHA256
}

$target = (Resolve-Path -LiteralPath $Path).ProviderPath
if ([IO.Path]::GetExtension($target) -in '.exe', '.dll') {
  Invoke-Signing $target
  exit 0
}

$executableCopy = Join-Path ([IO.Path]::GetTempPath()) "$([guid]::NewGuid()).exe"
try {
  Copy-Item -LiteralPath $target -Destination $executableCopy
  Invoke-Signing $executableCopy
  Copy-Item -LiteralPath $executableCopy -Destination $target -Force
} finally {
  Remove-Item -LiteralPath $executableCopy -ErrorAction SilentlyContinue
}
