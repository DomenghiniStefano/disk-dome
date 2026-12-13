# Adds the interface's new @tr strings to the Italian translation, keeping the ones already translated.
# Then translate the new entries (empty msgstr) by hand; crates/ui/tests/translations.rs checks the result.
# Usage, from the repo root:
#   ./scripts/translations.ps1
# Needs the extractor, the same version as Slint: cargo install slint-tr-extractor --version 1.19.1 --locked

$ErrorActionPreference = 'Stop'

$ui = Join-Path $PSScriptRoot '..\crates\ui'
$po = Join-Path $ui 'lang\it\LC_MESSAGES\diskdome-ui.po'

Push-Location $ui
try {
    # The app's sources and the design system's (`@dome-ui`), compiled into the app with its translation, and the
    # components' test windows, compiled with the same translation.
    $sources = Get-ChildItem -Path ui, ..\dome-ui\ui, ..\dome-ui-harness\ui -Recurse -Filter *.slint | ForEach-Object { Resolve-Path -Relative $_.FullName }
    & slint-tr-extractor --join-existing --default-domain diskdome-ui -o $po @sources
    if ($LASTEXITCODE -ne 0) { throw 'slint-tr-extractor failed' }
} finally {
    Pop-Location
}

# Source references (`#: file:line`) would change the file at every edit of a .slint: keep only the strings.
$lines = Get-Content -Path $po -Encoding UTF8 | Where-Object { -not $_.StartsWith('#: ') }

# Entries sorted by context (the component) then text, header first: the new strings of two components land in
# different places of the file, so merging their branches does not meet on one line. Ordinal, so every PC agrees.
$entries = ((($lines -join "`n").Trim("`n")) -split "\n{2,}")
$header = $entries[0]
$rest = [string[]]($entries | Select-Object -Skip 1)
$keys = [string[]]($rest | ForEach-Object { (($_ -split "`n") | Where-Object { -not $_.StartsWith('#') }) -join "`n" })
[Array]::Sort($keys, $rest, [StringComparer]::Ordinal)
$sorted = (@($header) + $rest) -join "`n`n"
[IO.File]::WriteAllText($po, ($sorted + "`n"), [Text.UTF8Encoding]::new($false))
Write-Host "Updated $po. Translate the entries with an empty msgstr." -ForegroundColor Green
