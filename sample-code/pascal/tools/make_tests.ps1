# Build small hand-written p-code test programs as .code files in build\.
# Each one reuses simple.code's segment dictionary and procedure tail (JTAB
# and attributes) and replaces its p-code (at most 82 bytes, offsets 0..51).
#
#   powershell -File tools\make_tests.ps1
#   powershell -File tools\run.ps1 -Code build\t_int.code -Cycles 6000000
#
#   t_int.code  fwriteint edge cases. Expect 0, -1, 32767, -32768, "   15".
#   t_ind.code  IND/SIND with 1- and 2-byte (BIG) operands. Expect 7, 9, 9, 7.
$ErrorActionPreference = 'Stop'
$dir = Split-Path -Parent $PSScriptRoot
$base = [IO.File]::ReadAllBytes((Join-Path $dir '..\..\.kiro\specs\ucsd-pascal\simple.code'))
$out = Join-Path $dir 'build'
if (-not (Test-Path $out)) { New-Item -ItemType Directory $out | Out-Null }

function Write-Code([string]$name, [byte[]]$code) {
    if ($code.Count -gt 0x52) { throw "${name}: $($code.Count) bytes of p-code; at most 82 fit" }
    $b = [byte[]]$base.Clone()
    for ($i = 0; $i -lt $code.Count; $i++) { $b[0x200 + $i] = $code[$i] }
    [IO.File]::WriteAllBytes((Join-Path $out $name), $b)
    Write-Output "${name}: $($code.Count) bytes of p-code"
}

$WRITELN = @(0xB6, 0x01, 0x03, 0xCD, 0x00, 0x16)     # LOD 1,3; CXP 0,22 fwriteln
$RBP0 = @(0xC1, 0x00)

# t_int: LOD 1,3; LDCI v; SLDC w; CXP 0,13 fwriteint; writeln -- for each value
$c = @()
foreach ($p in @(@(0, 0), @(0xFFFF, 0), @(32767, 0), @(0x8000, 0), @(15, 5))) {
    $c += @(0xB6, 0x01, 0x03, 0xC7, ($p[0] -band 0xFF), (($p[0] -shr 8) -band 0xFF), $p[1], 0xCD, 0x00, 0x0D) + $WRITELN
}
Write-Code 't_int.code' ([byte[]]($c + $RBP0))

# t_ind: g3 := 7; g4 := 9; then print IND 0, IND 1, SIND 1, IND <BIG 0> of LAO 3
$c = @(0x07, 0xAB, 0x03, 0x09, 0xAB, 0x04)
foreach ($x in @(@(0xA3, 0x00), @(0xA3, 0x01), @(0xF9), @(0xA3, 0x80, 0x00))) {
    $c += @(0xB6, 0x01, 0x03, 0xA5, 0x03) + $x + @(0x00, 0xCD, 0x00, 0x0D) + $WRITELN
}
Write-Code 't_ind.code' ([byte[]]($c + $RBP0))
