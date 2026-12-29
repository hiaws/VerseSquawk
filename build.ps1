# Tests and builds everything for Windows. The result is in dist: the folder VerseSquawk with the client,
# the same as a .zip, and the server. The last two are the files of a release. With -Quick it does not run the tests.
# -What Client or -What Server makes only the one. They have versions of their own.
param([switch]$Quick, [ValidateSet('All', 'Client', 'Server')][string]$What = 'All')
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
function Invoke-Tool { & $args[0] $args[1..($args.Length)]; if ($LASTEXITCODE) { throw "$($args -join ' ') failed" } }
function Get-Version($file) { (Select-String -Path $file -Pattern '^version = "(.+?)"').Matches[0].Groups[1].Value }
function Test-News($title) { Select-String -Path CHANGELOG.md -Pattern "^## $([regex]::Escape($title))\s*$" -Quiet }

$version, $board, $server = 'Cargo.toml', 'board/Cargo.toml', 'server/Cargo.toml' | ForEach-Object { Get-Version $_ }
if ($version -ne $board) { throw "board/Cargo.toml has the version $board, not $version" }
if ($What -ne 'Server' -and -not (Test-News $version)) { throw "CHANGELOG.md says nothing about $version" }
if ($What -ne 'Client' -and -not (Test-News "Server $server") -and -not (Test-News $server)) { throw "CHANGELOG.md says nothing about the server $server" }
Invoke-Tool python tools/licences.py --check

# The settings in .cargo count for the folder where cargo starts, so all packages get them.
if (-not $Quick) {
    Invoke-Tool cargo test --locked
    if ($What -ne 'Server') { Invoke-Tool cargo test --locked --manifest-path board/Cargo.toml }
    if ($What -ne 'Client') { Invoke-Tool cargo test --locked --manifest-path server/Cargo.toml }
}
if (Test-Path dist) { Remove-Item dist -Recurse -Force }
New-Item -ItemType Directory dist | Out-Null

if ($What -ne 'Server') {
    Invoke-Tool cargo build --release --locked
    Invoke-Tool cargo build --release --locked --manifest-path board/Cargo.toml
    $folder = New-Item -ItemType Directory dist/VerseSquawk
    Copy-Item target/release/versesquawk.exe, target/release/versesquawk-terminal.exe, board/target/release/versesquawk-board.exe $folder
    Copy-Item docs/MANUAL.md, CHANGELOG.md $folder
    # The client also updates from this .zip. The names in it are part of that, see CONTRIBUTING.md.
    Compress-Archive $folder dist/VerseSquawk-windows.zip
    Write-Host "VerseSquawk $version is in dist."
}
if ($What -ne 'Client') {
    Invoke-Tool cargo build --release --locked --manifest-path server/Cargo.toml
    Copy-Item server/target/release/versesquawk-server.exe dist
    Write-Host "The server $server is in dist."
}
