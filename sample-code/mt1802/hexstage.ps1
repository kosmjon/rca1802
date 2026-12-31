# hexstage.ps1: merge segment images into a Monitor image, at their staging slots.
#
# A segment is assembled for the bank window (8000 up), but the boot PROM or the
# emulator loads one HEX file into common RAM. This moves each segment's data records
# from Base to its staging address and appends them to the main image; STAGELOAD
# (mtstage.m18) copies them into their banks at run time. Stage 2 replaces this with
# images on the CompactFlash card.
#
#   powershell -File hexstage.ps1 -Out out.hex -Main main.hex -Seg a.hex,b.hex -At 2000,3000
#
# -Seg and -At are comma-separated lists of the same length; -At is hex.
param(
    [Parameter(Mandatory)][string]$Out,
    [Parameter(Mandatory)][string]$Main,
    [Parameter(Mandatory)][string]$Seg,
    [Parameter(Mandatory)][string]$At,
    [string]$Base = '8000'
)
$ErrorActionPreference = 'Stop'

function Read-Data([string]$path) {
    # The data records (type 00) of an Intel HEX file: address and bytes.
    foreach ($line in Get-Content $path) {
        $l = $line.Trim()
        if (-not $l.StartsWith(':')) { continue }
        $n = [Convert]::ToInt32($l.Substring(1, 2), 16)
        $type = [Convert]::ToInt32($l.Substring(7, 2), 16)
        if ($type -ne 0) { continue }
        $addr = [Convert]::ToInt32($l.Substring(3, 4), 16)
        $bytes = for ($i = 0; $i -lt $n; $i++) { [Convert]::ToByte($l.Substring(9 + 2 * $i, 2), 16) }
        [pscustomobject]@{ Addr = $addr; Bytes = [byte[]]@($bytes) }
    }
}

function Format-Record([int]$addr, [byte[]]$bytes) {
    $sum = $bytes.Count + ($addr -shr 8) + ($addr -band 0xFF)
    foreach ($b in $bytes) { $sum += $b }
    $check = (0x100 - ($sum -band 0xFF)) -band 0xFF
    ':{0:X2}{1:X4}00{2}{3:X2}' -f $bytes.Count, $addr, (($bytes | ForEach-Object { '{0:X2}' -f $_ }) -join ''), $check
}

$segs = $Seg -split ','
$ats = $At -split ','
if ($segs.Count -ne $ats.Count) { throw "-Seg and -At must list the same number of items" }
$window = [Convert]::ToInt32($Base, 16)

$records = [System.Collections.Generic.List[string]]::new()
foreach ($r in Read-Data $Main) { $records.Add((Format-Record $r.Addr $r.Bytes)) }
for ($k = 0; $k -lt $segs.Count; $k++) {
    $stage = [Convert]::ToInt32($ats[$k], 16)
    foreach ($r in Read-Data $segs[$k]) {
        if ($r.Addr -lt $window) { throw "$($segs[$k]): data at $('{0:X4}' -f $r.Addr) is below the window ($Base)" }
        $records.Add((Format-Record ($r.Addr - $window + $stage) $r.Bytes))
    }
}
$records.Add(':00000001FF')
Set-Content -Path $Out -Value $records -Encoding ascii
Write-Host "${Out}: $($segs.Count) segment(s) staged"
