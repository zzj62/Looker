param([switch]$Initialize)
$ErrorActionPreference="Stop"
Set-Location "$PSScriptRoot/../.."
$dir=Join-Path $env:LOCALAPPDATA "LookerSigning"
$key=Join-Path $dir "release.dpapi"
$bin="$PWD/target/release/xtask.exe"
cargo build --locked --release -p xtask --target-dir target
if($LASTEXITCODE){throw "Cannot build signing tool"}
if($Initialize){
    if(Test-Path $key){throw "Signing key already exists"}
    New-Item -ItemType Directory -Force $dir|Out-Null
    $pair = & $bin looker-keygen
    if($LASTEXITCODE -or $pair.Count -ne 2){throw "Key generation failed"}
    $pair[1] | ConvertTo-SecureString -AsPlainText -Force | ConvertFrom-SecureString | Out-File -LiteralPath $key -NoClobber -Encoding ascii
    $pair[0] | Set-Content "$dir/release.pub" -Encoding ascii
    Write-Output $pair[0]
    return
}
$secret=Get-Content -LiteralPath $key | ConvertTo-SecureString
[Net.NetworkCredential]::new("",$secret).Password | & $bin looker-sign
if($LASTEXITCODE){throw "Signature verification failed"}
