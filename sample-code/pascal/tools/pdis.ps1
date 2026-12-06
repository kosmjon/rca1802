# Minimal UCSD p-code II.1 disassembler for .code files, for checking which
# opcodes, CSP numbers and CXP 0,n calls a program needs.
#
#   powershell -File tools\pdis.ps1 path\to\file.code [-Summary]
#
# Operand formats follow the reference p-machine (ucsd-psystem-vm main.c):
#   UB = unsigned byte, SB = signed byte (jumps), B = BIG (1 byte 0..127 or
#   2 bytes high-first with bit 7 set), W = little-endian word.
# Addresses printed are offsets in the .code file.
param([Parameter(Mandatory)][string]$File, [switch]$Summary)
$ErrorActionPreference = 'Stop'
$b = [IO.File]::ReadAllBytes((Resolve-Path $File))
function W([int]$a) { $b[$a] + 256 * $b[$a + 1] }
function SB([int]$v) { if ($v -ge 128) { $v - 256 } else { $v } }
function SelfRel([int]$a) { $a - (W $a) }

$names = @(
    'ABI','ABR','ADI','ADR','LAND','DIF','DVI','DVR','CHK','FLO','FLT','INN','INT','LOR','MODI','MPI',
    'MPR','NGI','NGR','LNOT','SRS','SBI','SBR','SGS','SQI','SQR','STO','IXS','UNI','LDE','CSP','LDCN',
    'ADJ','FJP','INC','IND','IXA','LAO','LSA','LAE','MOV','LDO','SAS','SRO','XJP','RNP','CIP','EQU',
    'GEQ','GTR','LDA','LDC','LEQ','LES','LOD','NEQ','STR','UJP','LDP','STP','LDM','STM','LDB','STB',
    'IXP','RBP','CBP','EQUI','GEQI','GTRI','LLA','LDCI','LEQI','LESI','LDL','NEQI','STL','CXP','CLP','CGP',
    'LPA','STE','???','EFJ','NFJ','BPT','XIT','NOP')
$fmt = @{
    ADJ='U'; FJP='S'; UJP='S'; EFJ='S'; NFJ='S'; INC='B'; IND='B'; IXA='B'; LAO='B'; LDO='B'; SRO='B';
    LDL='B'; STL='B'; LLA='B'; MOV='B'; BPT='B'; LPA='LPA'; LSA='LSA'; LAE='UB'; LDE='UB'; STE='UB';
    LOD='UB'; LDA='UB'; STR='UB'; CXP='UU'; IXP='UU'; CSP='U'; RNP='U'; RBP='U'; CBP='U'; CGP='U';
    CLP='U'; CIP='U'; SAS='U'; LDM='U'; STM='U'; LDCI='W'; LDC='LDC'; XJP='XJP';
    EQU='CMP'; GEQ='CMP'; GTR='CMP'; LEQ='CMP'; LES='CMP'; NEQ='CMP'
}
$csp = @{0='IOCHECK';1='NEW';2='MOVELEFT';3='MOVERIGHT';4='EXIT';5='UNITREAD';6='UNITWRITE';
    7='IDSEARCH';8='TREESEARCH';9='TIME';10='FILLCHAR';11='SCAN';12='UNITSTATUS';21='LOADSEGMENT';
    22='UNLOADSEGMENT';23='TRUNC';24='ROUND';32='MARK';33='RELEASE';34='IORESULT';39='HALT';40='MEMAVAIL'}

$used = @{}; $cspUsed = @{}; $cxpUsed = @{}
function Big([ref]$p) {
    $v = $b[$p.Value]; $p.Value++
    if ($v -band 0x80) { $v = (($v -band 0x7F) * 256) + $b[$p.Value]; $p.Value++ }
    $v
}
for ($s = 0; $s -lt 16; $s++) {
    $blk = W (4 * $s); $len = W (4 * $s + 2)
    if ($len -eq 0) { continue }
    $name = [Text.Encoding]::ASCII.GetString($b, 0x40 + 8 * $s, 8).Trim()
    $seg = 512 * $blk; $end = $seg + $len
    $nproc = $b[$end - 1]
    if (-not $Summary) { Write-Output ('=== segment {0} {1}: {2:X4}-{3:X4}, segment number {4}, {5} procedures' -f $s, $name, $seg, ($end - 1), $b[$end - 2], $nproc) }
    for ($pr = 1; $pr -le $nproc; $pr++) {
        $jtab = SelfRel ($end - 2 - 2 * $pr)
        if ($b[$jtab] -eq 0) { if (-not $Summary) { Write-Output "--- proc $pr : native/assembly" }; continue }
        $enter = SelfRel ($jtab - 2); $exit = SelfRel ($jtab - 4)
        $stop = $jtab - 8
        if (-not $Summary) {
            Write-Output ('--- proc {0}: JTAB {1:X4} lex {2} enter {3:X4} exit {4:X4} param {5} data {6}' -f $pr, $jtab, (SB $b[$jtab + 1]), $enter, $exit, (W ($jtab - 6)), (W ($jtab - 8)))
        }
        $a = $enter
        while ($a -lt $stop) {
            $at = $a; $op = $b[$a]; $a++
            if ($op -lt 0x80) { $m = 'SLDC'; $arg = "$op" }
            elseif ($op -ge 0xF8) { $m = 'SIND'; $arg = '' + ($op - 0xF8) }
            elseif ($op -ge 0xE8) { $m = 'SLDO'; $arg = '' + ($op - 0xE8 + 1) }
            elseif ($op -ge 0xD8) { $m = 'SLDL'; $arg = '' + ($op - 0xD8 + 1) }
            else {
                $m = $names[$op - 0x80]; $arg = ''
                switch ($fmt[$m]) {
                    'U'  { $arg = '' + $b[$a]; $a++ }
                    'S'  { $n = SB $b[$a]; $a++
                           if ($n -ge 0) { $arg = '{0:X4}' -f ($a + $n) }
                           else { $e = $jtab + $n; if ($e -lt $stop) { $stop = $e }; $arg = '{0:X4} (JTAB{1})' -f (SelfRel $e), $n } }
                    'B'  { $p = $a; $v = Big ([ref]$p); $a = $p; $arg = "$v" }
                    'UB' { $u = $b[$a]; $a++; $p = $a; $v = Big ([ref]$p); $a = $p; $arg = "$u, $v" }
                    'UU' { $arg = '' + $b[$a] + ', ' + $b[$a + 1]; $a += 2 }
                    'W'  { $arg = '' + (W $a); $a += 2 }
                    'LSA' { $n = $b[$a]; $arg = '"' + [Text.Encoding]::ASCII.GetString($b, $a + 1, $n) + '"'; $a += 1 + $n }
                    'LPA' { $n = $b[$a]; $arg = "$n bytes"; $a += 1 + $n }
                    'CMP' { $t = $b[$a]; $a++; $arg = "type $t"; if ($t -eq 10 -or $t -eq 12) { $p = $a; $v = Big ([ref]$p); $a = $p; $arg += ", $v" } }
                    'LDC' { $n = $b[$a]; $a++; if ($a -band 1) { $a++ }; $arg = "$n words"; $a += 2 * $n }
                    'XJP' { if ($a -band 1) { $a++ }; $lo = W $a; $hi = W ($a + 2); $a += 6; $arg = "$lo..$hi"; $a += 2 * ($hi - $lo + 1) }
                }
            }
            $used[$m] = 1 + [int]$used[$m]
            if ($m -eq 'CSP') { $cspUsed[[int]$arg] = 1; $arg += " " + $csp[[int]$arg] }
            if ($m -eq 'CXP' -and $arg -like '0,*') { $cxpUsed[$arg] = 1 }
            if (-not $Summary) { Write-Output ('{0:X4}: {1,-5} {2}' -f $at, $m, $arg) }
        }
    }
}
Write-Output ('opcodes used: ' + (($used.Keys | Sort-Object) -join ' '))
Write-Output ('CSP used: ' + (($cspUsed.Keys | Sort-Object | ForEach-Object { "$_ $($csp[$_])" }) -join ', '))
Write-Output ('CXP 0,n used: ' + (($cxpUsed.Keys | Sort-Object) -join '; '))
