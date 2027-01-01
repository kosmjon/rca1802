# hexstage.ps1: merge segment files into a Monitor image, at their staging slots.
#
# The boot PROM or the emulator loads one HEX file into common RAM. This appends each
# segment's .seg file (mtdisk link: a relocatable image and its fixups) to the main
# image as data records at its staging address; STAGELOAD (mtstage.m18) loads them into
# their banks at run time. The program disk (CF) replaces this.
#
#   powershell -File hexstage.ps1 -Out out.hex -Main main.hex -Seg a.seg,b.seg -At 6000,6800
#
# -Seg and -At are comma-separated lists of the same length; -At and -Slot are hex.
# Each file must fit in its slot (-Slot bytes, 800 by default).
param(
    [Parameter(Mandatory)][string]$Out,
    [Parameter(Mandatory)][string]$Main,
    [Parameter(Mandatory)][string]$Seg,
    [Parameter(Mandatory)][string]$At,
    [string]$Slot = '800'
)
$ErrorActionPreference = 'Stop'
function Format-Record([int]$addr, [byte[]]$bytes) {
    $sum = $bytes.Count + ($addr -shr 8) + ($addr -band 0xFF)
    foreach ($b in $bytes) { $sum += $b }
    $check = (0x100 - ($sum -band 0xFF)) -band 0xFF
    ':{0:X2}{1:X4}00{2}{3:X2}' -f $bytes.Count, $addr, (($bytes | ForEach-Object { '{0:X2}' -f $_ }) -join ''), $check
}
$segs = $Seg -split ','
$ats = $At -split ','
if ($segs.Count -ne $ats.Count) { throw "-Seg and -At must list the same number of items" }
$max = [Convert]::ToInt32($Slot, 16)
$records = [System.Collections.Generic.List[string]]::new()
foreach ($line in Get-Content $Main) {
    $l = $line.Trim()
    # Keep the data records; the end record goes after the segments.
    if ($l.StartsWith(':') -and $l.Substring(7, 2) -eq '00') { $records.Add($l) }
}
for ($k = 0; $k -lt $segs.Count; $k++) {
    $stage = [Convert]::ToInt32($ats[$k], 16)
    $data = [IO.File]::ReadAllBytes((Resolve-Path $segs[$k]))
    if ($data.Length -gt $max) { throw "$($segs[$k]): $($data.Length) bytes do not fit a $Slot-byte slot" }
    for ($i = 0; $i -lt $data.Length; $i += 16) {
        $n = [Math]::Min(16, $data.Length - $i)
        $records.Add((Format-Record ($stage + $i) ([byte[]]$data[$i..($i + $n - 1)])))
    }
}
$records.Add(':00000001FF')
Set-Content -Path $Out -Value $records -Encoding ascii
Write-Host "${Out}: $($segs.Count) segment(s) staged"
