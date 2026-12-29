# Tests and builds everything for Windows. The result is in dist: the folder VerseSquawk with the client,
# the same as a .zip, and the server. The last two are the files of a release. With -Quick it does not run the tests.
param([switch]$Quick)
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
function Invoke-Tool { & $args[0] $args[1..($args.Length)]; if ($LASTEXITCODE) { throw "$($args -join ' ') failed" } }

$version = (Select-String -Path Cargo.toml -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
if (-not (Select-String -Path board/Cargo.toml -SimpleMatch "version = `"$version`"" -Quiet)) { throw "board/Cargo.toml has another version than $version" }
if (-not (Select-String -Path CHANGELOG.md -SimpleMatch "## $version" -Quiet)) { throw "CHANGELOG.md says nothing about $version" }

if (-not $Quick) {
    Invoke-Tool cargo test --locked
    Invoke-Tool cargo test --locked --manifest-path board/Cargo.toml
}
Invoke-Tool cargo build --release --locked
# The settings in .cargo count for the folder where cargo starts, so the board gets them as well.
Invoke-Tool cargo build --release --locked --manifest-path board/Cargo.toml

if (Test-Path dist) { Remove-Item dist -Recurse -Force }
$folder = New-Item -ItemType Directory dist/VerseSquawk
Copy-Item target/release/versesquawk.exe, target/release/versesquawk-terminal.exe, board/target/release/versesquawk-board.exe $folder
Copy-Item docs/MANUAL.md, CHANGELOG.md, LICENSE, LICENSE-star-parable, src/window/oxanium-licence.txt $folder
Invoke-Tool python tools/licences.py "$folder/THIRD-PARTY-LICENCES.txt" Cargo.toml board/Cargo.toml

# The client also updates from this .zip. The names in it are part of that, see CONTRIBUTING.md.
Compress-Archive $folder dist/VerseSquawk-windows.zip
Copy-Item target/release/versesquawk-server.exe dist
Write-Host "VerseSquawk $version is in dist."
