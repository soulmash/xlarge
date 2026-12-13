# get.yerly.tech: fetch xlarge.exe, then place it.
# Every release is signed twice: Ed25519 (xlarge.exe.sig, Minisign) and
# ML-DSA-87 (xlarge.exe.mldsa, FIPS 204), and `xlarge update` takes a release
# only when both signatures hold (spec 234). This first install checks less:
# TLS to get.yerly.tech and the Ed25519 signature, which minisign has to
# accept before the binary is placed. No program a Windows machine has checks
# ML-DSA; docs/installer.md shows how to check xlarge.exe.mldsa by hand.
# The public key is xlarge.pub beside this script, or $env:XLARGE_PUB.
# This file does not carry a key: the release tooling has not written one yet.
# Authenticode is not applied until that certificate exists.
$ErrorActionPreference = 'Stop'

$pub = if ($env:XLARGE_PUB) { $env:XLARGE_PUB } else { 'xlarge.pub' }
$dest = if ($env:DEST) { $env:DEST } else { Join-Path $env:LOCALAPPDATA 'Yerly XL\xlarge.exe' }
$base = 'https://get.yerly.tech'

if (-not (Get-Command minisign -ErrorAction SilentlyContinue)) {
  throw 'minisign is required before the binary can be placed'
}
if (-not (Test-Path $pub)) {
  throw "the Minisign public key is not here ($pub); the binary was not placed"
}

$tmp = Join-Path ([System.IO.Path]::GetTempPath()) ("xlarge-" + [guid]::NewGuid().ToString())
Invoke-WebRequest -Uri "$base/xlarge.exe" -OutFile $tmp
Invoke-WebRequest -Uri "$base/xlarge.exe.sig" -OutFile "$tmp.sig"
& minisign -V -p $pub -m $tmp
# A native program's exit code does not stop the script, even with
# ErrorActionPreference 'Stop' (Windows PowerShell 5.1 and pwsh 7 alike).
if ($LASTEXITCODE -ne 0) {
  Remove-Item -Force -ErrorAction SilentlyContinue $tmp, "$tmp.sig"
  throw "minisign did not accept the signature (exit code $LASTEXITCODE); the binary was not placed"
}
New-Item -ItemType Directory -Force -Path (Split-Path $dest) | Out-Null
Copy-Item -Force $tmp $dest
Remove-Item -Force $tmp, "$tmp.sig"
Write-Host "xlarge is in $dest. This install checked the Ed25519 signature (xlarge.exe.sig) over TLS; the ML-DSA-87 signature (xlarge.exe.mldsa) was not checked here. Every xlarge update checks both."
