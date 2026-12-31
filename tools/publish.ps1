# Signs a draft release with your security key and publishes it. From then on, everybody is told about it.
#
#   powershell -ExecutionPolicy Bypass -File tools\publish.ps1 0.6.1
#   powershell -ExecutionPolicy Bypass -File tools\publish.ps1 0.6.1 -Server
#
# The first is a client's release, with the tag v0.6.1, the second one of the server, with server-v0.6.1.
# It needs GitHub's program `gh`, signed in. Before you sign, it checks that GitHub's own machines built every
# file with release.yml, from the very commit that the tag has on this computer. So a file that somebody else
# put into the draft is refused, also if SHA256SUMS fits it.
#
# With -Folder it only signs the SHA256SUMS in that folder and leaves GitHub alone. Nothing says then where the
# files come from, so use it only for what you built yourself. With -Key it uses another key, such as the spare one.
param(
    [Parameter(Mandatory)][ValidatePattern('^\d+\.\d+\.\d+$')][string]$Version,
    [string]$Key = "$HOME\.ssh\versesquawk-release",
    [string]$Folder,
    [switch]$Server
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
# The programs know these by heart. A client's release is GitHub's latest one, a server's never.
if ($Server) { $tag, $space, $latest, $what = "server-v$Version", "versesquawk-server-release-$Version", '--latest=false', 'Verseband server' }
else { $tag, $space, $latest, $what = "v$Version", "versesquawk-release-$Version", '--latest', 'Verseband' }
$repo = 'hiaws/VerseSquawk'
$keygen = "$env:SystemRoot\System32\OpenSSH\ssh-keygen.exe"
function Test-Done($what) { if ($LASTEXITCODE) { throw "$what failed" } }

if (-not (Test-Path $Key)) { throw "There is no key $Key" }
$known = @(Get-Content "$root\release-keys.pub" | Where-Object { $_ -match '^(sk-)?ssh-ed25519' })
$mine = (Get-Content "$Key.pub" -Raw).Split(' ')[1].Trim()
if (-not ($known | Where-Object { $_.Split(' ')[1] -eq $mine })) { throw "release-keys.pub does not have the key $Key. The programs would refuse the release." }

$temporary = -not $Folder
if ($temporary) {
    $here = git -C $root rev-parse "$tag^{commit}"; Test-Done "Finding the tag $tag on this computer"
    $lines = @(git -C $root ls-remote origin "refs/tags/$tag" "refs/tags/$tag^{}"); Test-Done "Asking GitHub for the tag $tag"
    # Of a tag with a message, the second line has the commit.
    $there = if ($lines) { $lines[-1].Split("`t")[0] }
    if ($here -ne $there) { throw "The tag $tag on GitHub is not the one on this computer: $there instead of $here. Do not sign this." }
    $state = gh release view $tag --repo $repo --json isDraft | ConvertFrom-Json; Test-Done "Finding the release $tag"
    if (-not $state.isDraft) { throw "$tag is already published." }
    $Folder = Join-Path ([IO.Path]::GetTempPath()) "verseband-$tag-$PID"
    New-Item -ItemType Directory $Folder | Out-Null
    Write-Host "Downloading the draft $tag, made from commit $($here.Substring(0, 12))."
    gh release download $tag --repo $repo --dir $Folder; Test-Done 'The download'
}
try {
    $Folder = (Resolve-Path $Folder).Path
    $sums = Join-Path $Folder 'SHA256SUMS'
    $listed = @{}
    foreach ($line in Get-Content $sums) {
        if ($line -cnotmatch '^[0-9a-f]{64} [ *][A-Za-z0-9][A-Za-z0-9._-]*$') { throw "SHA256SUMS has a line that does not belong there: $line" }
        $sum, $name = $line -split '\s+\*?', 2
        $listed[$name] = $true
        if ((Get-FileHash (Join-Path $Folder $name)).Hash -ne $sum) { throw "$name does not fit SHA256SUMS." }
    }
    foreach ($file in Get-ChildItem $Folder -File) {
        if (-not $listed[$file.Name] -and $file.Name -notlike 'SHA256SUMS*') { throw "$($file.Name) is not in SHA256SUMS." }
    }
    if (-not $listed.Count) { throw 'SHA256SUMS is empty.' }
    if ($temporary) {
        Write-Host 'Checking who built the files.'
        foreach ($name in $listed.Keys) {
            $file = Join-Path $Folder $name
            $names = gh attestation verify $file --repo $repo --signer-workflow "$repo/.github/workflows/release.yml" --signer-digest $here `
                --source-digest $here --source-ref "refs/tags/$tag" --deny-self-hosted-runners --format json --jq '.[].verificationResult.statement.subject[] | [.digest.sha256, .name] | @tsv'
            if ($LASTEXITCODE) { throw "Nothing proves that $name was built from commit $here by the Release workflow. Do not sign this." }
            # The same file under another name would be another program than the one that people ask for.
            $sum = (Get-FileHash $file).Hash.ToLower()
            if (@($names) -cnotcontains "$sum`t$name") { throw "$name was built under another name. Do not sign this." }
        }
        Write-Host "All of them were built from commit $here by GitHub."
    } else { Write-Host 'Nothing says where these files come from. Sign them only if you built them yourself.' }
    Write-Host "$what $Version, these files:"
    Get-Content $sums | Write-Host

    if (Test-Path "$sums.sig") { Remove-Item "$sums.sig" }
    Write-Host "`nTouch your security key when it blinks. That signs the release."
    & $keygen -Y sign -f $Key -n $space $sums; Test-Done 'The signature'
    if (-not (Test-Path "$sums.sig")) { throw 'There is no signature.' }

    # Checked with the keys that are in the programs, not with the one that signed.
    $allowed = [IO.Path]::GetTempFileName()
    try {
        [IO.File]::WriteAllLines($allowed, [string[]]($known | ForEach-Object { "versesquawk namespaces=`"$space`" $_" }))
        cmd /c "`"`"$keygen`" -Y verify -f `"$allowed`" -I versesquawk -n $space -s `"$sums.sig`" < `"$sums`"`""; Test-Done 'Checking the signature'
    } finally { Remove-Item $allowed }

    if ($temporary) {
        gh release upload $tag "$sums.sig" --repo $repo --clobber; Test-Done 'Uploading the signature'
        gh release edit $tag --repo $repo --draft=false $latest; Test-Done 'Publishing'
        Write-Host "$what $Version is published and signed."
    }
} finally {
    if ($temporary) { Remove-Item $Folder -Recurse -Force }
}
