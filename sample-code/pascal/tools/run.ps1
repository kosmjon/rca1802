# Run the VM image with a .code file in the elf2-cli emulator, then decode the
# crash record OP_UNIMP leaves at HALT_INFO ($7F00).
#
#   powershell -File tools\run.ps1                      # simple.code
#   powershell -File tools\run.ps1 -Code path\to\x.code -Cycles 5000000
#   powershell -File tools\run.ps1 -Dump 7E00-7EFF      # extra memory dump
#
# Serial output from the program (the VID-1 terminal) is printed as it is.
param(
    [string]$Code = (Join-Path $PSScriptRoot '..\..\..\.kiro\specs\ucsd-pascal\simple.code'),
    [string]$Hex = (Join-Path $PSScriptRoot '..\build\ucsd_pcode_vm.hex'),
    [int]$Cycles = 3000000,
    [string]$Dump = '',
    [string]$Emu = (Join-Path $env:USERPROFILE 'git\rca1802\emulator\target\debug\elf2-cli.exe'),
    [string]$InputText = $null
)
$ErrorActionPreference = 'Stop'
# elf2-cli keeps only one --dump, so merge the requested range with HALT_INFO.
$lo = 0x7F00; $hi = 0x7F1F
if ($Dump) {
    $r = $Dump -split '-'
    $lo = [Math]::Min($lo, [Convert]::ToInt32($r[0], 16))
    $hi = [Math]::Max($hi, [Convert]::ToInt32($r[1], 16))
}
$emuArgs = @('--load', $Hex, '--load', "$Code@2000", '--fast', '--cycles', $Cycles,
             '--dump', ('{0:X4}-{1:X4}' -f $lo, $hi))
$ErrorActionPreference = 'Continue'   # the emulator reports on stderr
if ($InputText) {
    $out = $InputText | & $Emu @emuArgs 2>&1
} else {
    $out = & $Emu @emuArgs '--no-stdin' 2>&1
}
$text = ($out | ForEach-Object { "$_" }) -join "`n"
Write-Output $text

# Decode the crash record: 7F00: ipc.hi ipc.lo op next mp.hi mp.lo sp.hi sp.lo gp.hi gp.lo
if ($text -match '7F00: ((?:[0-9A-F]{2} ){15}[0-9A-F]{2})') {
    $b = $Matches[1] -split ' ' | ForEach-Object { [Convert]::ToInt32($_, 16) }
    if (($b[0..9] | Measure-Object -Sum).Sum -eq 0) {
        Write-Output '--- no crash record (OP_UNIMP was not reached)'
    } else {
        Write-Output ('--- OP_UNIMP: IPC={0:X2}{1:X2} opcode={2:X2} next={3:X2} MP={4:X2}{5:X2} SP={6:X2}{7:X2} GP={8:X2}{9:X2}' -f $b[0..9])
    }
}
