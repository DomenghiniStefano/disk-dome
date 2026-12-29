# Writes crates/ui/third-party.txt, the third-party notice About shows (docs/screens.md § 6.19): a `@@ crate` line for
# every package of Cargo.lock in cargo-about's build graph (every platform, the workspace's features), a `@@ unused`
# line for each one outside it (an optional dependency nothing turns on: not built, not shown), then each licence text
# with the packages it covers. Where cargo-about found no licence file and gave the bare MIT template, the crate's own
# MIT file is used, or the template with the authors its manifest names. Run it whenever
# Cargo.lock changes (crates/ui/tests/third_party.rs fails until then), from the repo root:
#   ./scripts/third-party.ps1
# Needs cargo-about, a tool and not a dependency (MIT OR Apache-2.0):
#   cargo install cargo-about --version 0.9.3 --locked --features cli

# Not 'Stop': Windows PowerShell 5.1 turns a native program's stderr output (cargo's progress) into a terminating
# error. Native exit codes are checked by hand.
$ErrorActionPreference = 'Continue'
$repo = Split-Path -Parent $PSScriptRoot
$target = Join-Path $repo 'crates\ui\third-party.txt'
$texts = [IO.Path]::GetTempFileName()
$utf8 = [Text.UTF8Encoding]::new($false)
[Console]::OutputEncoding = $utf8

Push-Location $repo
try {
    $json = (cargo metadata --format-version 1 --all-features --locked) -join "`n"
    if ($LASTEXITCODE -ne 0) { throw 'cargo metadata failed' }
    cargo about generate --workspace --all-features --locked --fail -c scripts/third-party.toml --output-file $texts scripts/third-party.hbs
    if ($LASTEXITCODE -ne 0) { throw 'cargo about failed' }
} finally {
    Pop-Location
}

# Windows PowerShell's ConvertFrom-Json refuses a document this long.
if ($PSVersionTable.PSEdition -eq 'Desktop') {
    Add-Type -AssemblyName System.Web.Extensions
    $serializer = [System.Web.Script.Serialization.JavaScriptSerializer]::new()
    $serializer.MaxJsonLength = [int]::MaxValue
    $packages = $serializer.DeserializeObject($json)['packages']
} else {
    $packages = (ConvertFrom-Json $json -AsHashtable)['packages']
}
$manifests = @{}
foreach ($package in $packages) {
    if ($package['source']) { $manifests["$($package['name']) $($package['version'])"] = $package }
}

# What cargo-about writes where it found no licence file of the crate's.
$placeholder = '<year> <copyright holders>'

# The MIT notice of a package cargo-about gave the template for: its own file (some are named in lower case), else the
# template naming its authors.
function Get-MitText($package, $template) {
    $folder = Split-Path -Parent $package['manifest_path']
    foreach ($file in @(Get-ChildItem -LiteralPath $folder -File | Where-Object { $_.Name -match '^(licen[sc]e|copying)' } | Sort-Object Name)) {
        $text = [IO.File]::ReadAllText($file.FullName, $utf8).Replace("`r`n", "`n")
        if ($text -match 'Permission\s+is\s+hereby\s+granted') { return $text.Trim("`n") + "`n" }
    }
    $holders = @($package['authors'] | Where-Object { $_ } | ForEach-Object { ($_ -replace '\s*<[^>]*>', '').Trim() }) -join ', '
    if (-not $holders) { $holders = "the $($package['name']) authors" }
    return $template.Replace($placeholder, $holders)
}

$body = [IO.File]::ReadAllText($texts, $utf8).Replace("`r`n", "`n")
Remove-Item $texts
$used = [Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
$blocks = [Text.StringBuilder]::new()
# A text made here, and the packages it covers: packages with the same text share one block.
$made = [Collections.Generic.Dictionary[string, Collections.Generic.List[string]]]::new([StringComparer]::Ordinal)
foreach ($block in ($body -split '(?m)^(?=@@ licence )')) {
    if (-not $block.StartsWith('@@ licence ')) { continue }
    $lines = $block -split "`n"
    $covered = @($lines | Where-Object { $_.StartsWith('@@ used ') } | ForEach-Object { $_.Substring(8) })
    foreach ($key in $covered) { [void]$used.Add($key) }
    if (-not $block.Contains($placeholder)) {
        [void]$blocks.Append($block.TrimEnd("`n")).Append("`n")
        continue
    }
    $template = (@($lines | Where-Object { -not $_.StartsWith('@@ ') }) -join "`n").Trim("`n") + "`n"
    foreach ($key in $covered) {
        # The workspace's own crates are not in the list.
        if (-not $manifests.ContainsKey($key)) { continue }
        $text = Get-MitText $manifests[$key] $template
        if (-not $made.ContainsKey($text)) { $made[$text] = [Collections.Generic.List[string]]::new() }
        $made[$text].Add($key)
    }
}
$madeTexts = [string[]]@($made.Keys)
[Array]::Sort($madeTexts, [StringComparer]::Ordinal)
foreach ($text in $madeTexts) {
    [void]$blocks.Append("@@ licence MIT`n")
    foreach ($key in $made[$text]) { [void]$blocks.Append("@@ used $key`n") }
    [void]$blocks.Append($text)
}

$crates = [string[]]@($manifests.Keys | ForEach-Object {
    if ($used.Contains($_)) { "@@ crate $_ $($manifests[$_]['license'])" } else { "@@ unused $_" }
})
[Array]::Sort($crates, [StringComparer]::Ordinal)

$header = '# Generated by scripts/third-party.ps1: do not edit.'
[IO.File]::WriteAllText($target, "$header`n$($crates -join "`n")`n$($blocks.ToString())", $utf8)
$shown = @($crates | Where-Object { $_.StartsWith('@@ crate ') }).Count
Write-Host "Updated $target ($shown packages shown, $($crates.Count - $shown) not built)." -ForegroundColor Green
