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

# The extractor adds what the committed file does not keep: source references (`#: file:line`, they would change at
# every edit of a .slint) and the `//` comment above a string as a translator comment (`#.`; the lines of a long one
# come out as bare text). It also wraps long strings over several lines, which changes their sort key. Keep only the
# strings, one line per keyword; the file's own first comment (`# `) stays.
$lines = Get-Content -Path $po -Encoding UTF8 | Where-Object { -not ($_.StartsWith('#: ') -or $_.StartsWith('#. ')) }

# Entries sorted by context (the component) then text, header first: the new strings of two components land in
# different places of the file, so merging their branches does not meet on one line. Ordinal, so every PC agrees.
$entries = ((($lines -join "`n").Trim("`n")) -split "\n{2,}")
$header = $entries[0]
$keyword = '^(msgctxt|msgid|msgid_plural|msgstr(\[\d+\])?) '
$rest = [string[]]($entries | Select-Object -Skip 1 | ForEach-Object {
    $out = [Collections.Generic.List[string]]::new()
    foreach ($line in ($_ -split "`n")) {
        if ($line -match $keyword) { $out.Add($line) }
        elseif ($line.StartsWith('"') -and $out.Count -gt 0) {
            # A wrapped continuation: its text goes back onto the keyword line before it.
            $last = $out.Count - 1
            $out[$last] = $out[$last].Substring(0, $out[$last].Length - 1) + $line.Substring(1)
        }
        # Anything else is the rest of a multi-line translator comment.
    }
    $out -join "`n"
})
$keys = [string[]]($rest | ForEach-Object { (($_ -split "`n") | Where-Object { -not $_.StartsWith('#') }) -join "`n" })
[Array]::Sort($keys, $rest, [StringComparer]::Ordinal)
$sorted = (@($header) + $rest) -join "`n`n"
[IO.File]::WriteAllText($po, ($sorted + "`n"), [Text.UTF8Encoding]::new($false))
Write-Host "Updated $po. Translate the entries with an empty msgstr." -ForegroundColor Green
