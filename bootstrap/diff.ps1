# Differential test: the Karat-written lexer against the Rust front end.
#
#   pwsh bootstrap/diff.ps1
#
# Both sides must produce the same census line for every `.krt` file in the repository.
# The Rust side is `karat tokens`; the Karat side is `bootstrap/lexer` compiled by
# `karat build`. Exit 0 means the two front ends agree on every token they counted.
# Expectation first: this script asserts equality, it does not record it.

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
$tokens = 0
foreach ($f in $files) {
    $rust = (& $karat tokens $f) -replace 'tokens\s+', ''
    if ($LASTEXITCODE -ne 0) { "skip  $f (the Rust front end rejects it: exact failure is the fixture's job)"; continue }
    $karatLine = (& $exe $f | Select-Object -First 1) -replace 'tokens\s+', ''
    $tokens += [int](($karatLine -split '\s+')[0])
    if ($rust -ne $karatLine) {
        $bad++
        "MISMATCH $f"
        "  rust : $rust"
        "  karat: $karatLine"
    }
}

"{0} file(s), {1} token(s) counted the same way, {2} mismatch(es)" -f $files.Count, $tokens, $bad
if ($bad -ne 0) { exit 1 }
