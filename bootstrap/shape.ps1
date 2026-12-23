# Differential test, stage 1: the Karat-written item grammar against the Rust parser.
#
#   pwsh bootstrap/shape.ps1
#
# `karat shape <file>` prints the item census the Rust front end builds: one line per top-level
# item, `kind name line`, then `items <n>`. `bootstrap/lexer --shape <file>` builds the same
# census with the Karat-written front end, compiled by `karat build`.
#
# This is the second half of the self-hosting claim. `diff.ps1` says the two front ends agree on
# what a *token* is; this says they agree on what an *item* is — where each one starts, what it
# is called, and in what order they appear. Expectation first: the script asserts equality.
#
# What it deliberately does not cover: item *bodies*. Skipped declarations (enum, trait,
# extern, macro) are invisible to both sides, because the runtime front end does not lower them
# yet (`12 § 6`); they are counted here, and the count is printed, so the gap is visible rather
# than assumed away.

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$karat = Join-Path $root "tools\karat\target\release\karat.exe"
$crate = Join-Path $root "bootstrap\lexer"
$exe = Join-Path $crate "target\c\lexer.exe"

if (-not (Test-Path $karat)) { throw "build the tool first: cd tools/karat && cargo build --release -j4" }

& $karat check $crate --deny-warnings
if ($LASTEXITCODE -ne 0) { throw "bootstrap/lexer does not check clean" }
& $karat build $crate
if ($LASTEXITCODE -ne 0) { throw "karat build failed for bootstrap/lexer" }

$files = Get-ChildItem -Recurse -Filter *.krt -Path (Join-Path $root "examples"),
    (Join-Path $root "vendor"), (Join-Path $root "bootstrap") |
    Where-Object { $_.FullName -notmatch '\\target\\' } |
    Select-Object -ExpandProperty FullName | Sort-Object

$bad = 0
$items = 0
$skippedForms = 0
foreach ($f in $files) {
    $rust = & $karat shape $f
    if ($LASTEXITCODE -ne 0) { "skip  $f (the Rust front end rejects it: exact failure is the fixture's job)"; continue }
    $karatSide = & $exe --shape $f

    # The skipped declaration forms, counted from the source so the gap has a number.
    $text = Get-Content -Raw -LiteralPath $f
    $skippedForms += ([regex]::Matches($text, '(?m)^\s*(pub\s+)?(enum|trait|extern|macro_rules!)')).Count

    $items += [int](($rust | Where-Object { $_ -like 'items *' }) -replace 'items\s+', '')
    $a = $rust -join "`n"
    $b = $karatSide -join "`n"
    if ($a -ne $b) {
        $bad++
        "MISMATCH $f"
        $ra = $rust
        $rb = $karatSide
        for ($i = 0; $i -lt [Math]::Max($ra.Count, $rb.Count); $i++) {
            $x = if ($i -lt $ra.Count) { $ra[$i] } else { "<none>" }
            $y = if ($i -lt $rb.Count) { $rb[$i] } else { "<none>" }
            if ($x -ne $y) { "  line $i  rust : $x"; "  line $i  karat: $y"; break }
        }
    }
}

"{0} file(s), {1} item(s) found in the same order on both sides, {2} skipped declaration form(s) outside the census, {3} mismatch(es)" -f `
    $files.Count, $items, $skippedForms, $bad
if ($bad -ne 0) { exit 1 }
