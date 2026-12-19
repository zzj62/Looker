param([string]$Compiler="ISCC.exe")
$ErrorActionPreference="Stop"
Set-Location "$PSScriptRoot/../.."
$env:CARGO_PROFILE_RELEASE_LTO="off"
$env:CARGO_PROFILE_RELEASE_CODEGEN_UNITS="16"
$env:ARKE_COMMIT="local"
$env:ARKE_RELEASES_REPO="zzj62/Looker"
cargo build --locked --release
if ($LASTEXITCODE) {throw "Looker build failed"}
cargo build --locked --release --manifest-path tools/finder/setup-profile/Cargo.toml --target-dir target/finder-profile
if ($LASTEXITCODE) {throw "Profile helper build failed"}
$build=if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { "target" }
$stage="$PWD/target/looker-package"
New-Item -ItemType Directory -Force $stage,"$PWD/dist" | Out-Null
Copy-Item "$build/release/arke.exe" "$stage/looker.exe"
Copy-Item "$build/release/arke-indexd.exe" $stage
foreach ($file in 'LICENSE','NOTICE','THIRD_PARTY_LICENSES.md','THIRD_PARTY_NOTICES.md','README.md'){
    Copy-Item -LiteralPath $file -Destination $stage
}
& $Compiler /Q "/O$PWD/dist" installer/finder.iss
if ($LASTEXITCODE) {throw "Installer build failed"}
$exe="Looker-0.14.2-x64-Setup.exe"
$hash=(Get-FileHash "dist/$exe").Hash
"$hash  $exe"|Set-Content dist/SHA256SUMS.txt -Encoding ascii
Copy-Item dist/SHA256SUMS.txt "dist/$exe.sha256"
Copy-Item docs/release.md dist/Looker-0.14.2-notes.md
Write-Output $hash
