# Tests and builds everything for Windows. The result is in dist: the folder Verseband with the client,
# the same as a .zip, and the server. All but the folder are the files of a release. With -Quick it does not run the tests.
# -What Client or -What Server makes only the one. They have versions of their own.
param([switch]$Quick, [ValidateSet('All', 'Client', 'Server')][string]$What = 'All')
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
function Invoke-Tool { & $args[0] $args[1..($args.Length)]; if ($LASTEXITCODE) { throw "$($args -join ' ') failed" } }
function Get-Version($file) { (Select-String -Path $file -Pattern '^version = "(.+?)"').Matches[0].Groups[1].Value }
function Test-News($title) { Select-String -Path CHANGELOG.md -Pattern "^## $([regex]::Escape($title))\s*$" -Quiet }

$version, $server = 'Cargo.toml', 'server/Cargo.toml' | ForEach-Object { Get-Version $_ }
if ($What -ne 'Server' -and -not (Test-News $version)) { throw "CHANGELOG.md says nothing about $version" }
if ($What -ne 'Client' -and -not (Test-News "Server $server") -and -not (Test-News $server)) { throw "CHANGELOG.md says nothing about the server $server" }
Invoke-Tool python tools/licences.py --check

# The settings in .cargo count for the folder where cargo starts, so all packages get them.
if (-not $Quick) {
    Invoke-Tool cargo test --locked
    if ($What -ne 'Client') { Invoke-Tool cargo test --locked --manifest-path server/Cargo.toml }
}
if (Test-Path dist) { Remove-Item dist -Recurse -Force }
New-Item -ItemType Directory dist | Out-Null

if ($What -ne 'Server') {
    Invoke-Tool cargo build --release --locked --bins --example verseband-panel
    $folder = New-Item -ItemType Directory dist/Verseband
    Copy-Item target/release/verseband.exe, target/release/verseband-terminal.exe, target/release/examples/verseband-panel.exe $folder
    Copy-Item docs/MANUAL.md, CHANGELOG.md $folder
    # The client also updates from this .zip. The names in it are part of that, see CONTRIBUTING.md.
    Compress-Archive $folder dist/Verseband-windows.zip
    # The same with the names from before. 0.7.0 and older ask for these.
    $folder = New-Item -ItemType Directory dist/VerseSquawk
    Copy-Item dist/Verseband/*.md, dist/Verseband/verseband-panel.exe $folder
    Copy-Item dist/Verseband/verseband.exe $folder/versesquawk.exe
    Copy-Item dist/Verseband/verseband-terminal.exe $folder/versesquawk-terminal.exe
    Compress-Archive $folder dist/VerseSquawk-windows.zip
    Remove-Item $folder -Recurse
    Write-Host "Verseband $version is in dist."
}
if ($What -ne 'Client') {
    Invoke-Tool cargo build --release --locked --manifest-path server/Cargo.toml
    Copy-Item server/target/release/verseband-server.exe dist
    Copy-Item server/target/release/verseband-server.exe dist/versesquawk-server.exe # 0.7.0 asks for this one
    Write-Host "The server $server is in dist."
}
