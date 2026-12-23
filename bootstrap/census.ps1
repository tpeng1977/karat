# Differential test, stage 2: the Karat-written statement grammar against the Rust AST.
#
#   pwsh bootstrap/census.ps1
#
# `karat census <file>` walks the Rust parser's AST and prints, per function,
#   fn <name> <line> <stmts> <lets> <ifs> <whiles> <fors> <loops> <matches> <returns> <blocks>
#      <assigns> <exprs>
# then `stmts <n>` for the file. `bootstrap/lexer --census <file>` builds those same numbers
# from a statement grammar written in Karat, compiled by `karat build`.
#
# Why counts and not an AST dump: the language has no `enum` and no arrays of structs in the
# `c` backend (`12 § 4`, `§ 6`), so a Karat front end cannot *hold* a tree. It can walk one.
# Two parsers that agree on the class-by-class statement census of every function in every
# file in the repository have walked the same tree — that is the claim, and this script is
# what checks it. Expectation first: it asserts equality, it does not record it.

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
$fns = 0
$stmts = 0
foreach ($f in $files) {
    $rust = & $karat census $f
    if ($LASTEXITCODE -ne 0) { "skip  $f (the Rust front end rejects it: exact failure is the fixture's job)"; continue }
    $karatSide = & $exe --census $f

    $fns += ($rust | Where-Object { $_ -like 'fn *' }).Count
    $stmts += [int]((($rust | Where-Object { $_ -like 'stmts *' }) -replace 'stmts\s+', ''))

    $a = $rust -join "`n"
    $b = $karatSide -join "`n"
    if ($a -ne $b) {
        $bad++
        "MISMATCH $f"
        for ($i = 0; $i -lt [Math]::Max($rust.Count, $karatSide.Count); $i++) {
            $x = if ($i -lt $rust.Count) { $rust[$i] } else { "<none>" }
            $y = if ($i -lt $karatSide.Count) { $karatSide[$i] } else { "<none>" }
            if ($x -ne $y) { "  line $i  rust : $x"; "  line $i  karat: $y"; break }
        }
    }
}

"{0} file(s), {1} function(s), {2} statement(s) counted the same way by two parsers, {3} mismatch(es)" -f `
    $files.Count, $fns, $stmts, $bad
if ($bad -ne 0) { exit 1 }
