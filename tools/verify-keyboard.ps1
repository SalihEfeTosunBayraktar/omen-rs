# Elevated live check of the HP 4-zone keyboard colour table (command 0x20009):
# reads the original table, writes a test table with omen-rs's layout ([0] zones, RGB from byte 25),
# reads it back, renders the flyout lighting panel offscreen, then restores the original table.
# Usage (elevated): pwsh tools/verify-keyboard.ps1 -Exe target/release/omen-rs.exe -OutDir tools/out
param(
    [string]$Exe = "target/release/omen-rs.exe",
    [string]$OutDir = "tools/out"
)
$ErrorActionPreference = "Stop"
$Keyboard = [uint32]131081; $GetTable = [uint32]2; $SetTable = [uint32]3; $GetBacklight = [uint32]4
$RgbOffset = 25; $TableSize = 128
$log = Join-Path $OutDir "keyboard-verify.txt"
New-Item -ItemType Directory -Force $OutDir | Out-Null
function Write-Log([string]$line) { Add-Content -Path $log -Value $line; $line }

function Invoke-Bios([uint32]$type, [byte[]]$data, [string]$method) {
    $bios = Get-CimInstance -Namespace root\wmi -ClassName hpqBIntM
    $props = @{ Sign = [byte[]](83, 69, 67, 85); Command = $Keyboard; CommandType = $type; Size = [uint32]$data.Length; hpqBData = $data }
    $in = New-CimInstance -ClassName hpqBDataIn -Namespace root\wmi -ClientOnly -Property $props
    $r = Invoke-CimMethod -InputObject $bios -MethodName $method -Arguments @{ InData = [CimInstance]$in }
    [pscustomobject]@{ Rc = $r.OutData.rwReturnCode; Data = [byte[]]$r.OutData.Data }
}
function Format-Table([byte[]]$t) {
    $zones = $t[0]; $rgb = $t[$RgbOffset..($RgbOffset + 3 * [math]::Max($zones, 1) - 1)]
    "zones=$zones rgb[25..]=" + (($rgb | ForEach-Object { $_.ToString("X2") }) -join " ") + " head[0..8]=" + (($t[0..8] | ForEach-Object { $_.ToString("X2") }) -join " ")
}

Set-Content -Path $log -Value "omen-rs keyboard colour table check $(Get-Date -Format s)"
$bl = Invoke-Bios $GetBacklight ([byte[]](0, 0, 0, 0)) "hpqBIOSInt4"
Write-Log "backlight rc=$($bl.Rc) byte0=0x$($bl.Data[0].ToString('X2'))"
$orig = Invoke-Bios $GetTable ([byte[]](0, 0, 0, 0)) "hpqBIOSInt128"
Write-Log "original rc=$($orig.Rc) $(Format-Table $orig.Data)"
$zones = [int]$orig.Data[0]
$test = New-Object byte[] $TableSize
$test[0] = [byte]$zones
$palette = @(0x12, 0x34, 0xAB, 0xFE, 0x80, 0x01, 0x00, 0xC8, 0x64, 0x5A, 0x5A, 0x5A)
for ($i = 0; $i -lt 3 * $zones -and $i -lt $palette.Count; $i++) { $test[$RgbOffset + $i] = [byte]$palette[$i] }
try {
    $w = Invoke-Bios $SetTable $test "hpqBIOSInt0"
    Write-Log "write rc=$($w.Rc) $(Format-Table $test)"
    Start-Sleep -Milliseconds 300
    $back = Invoke-Bios $GetTable ([byte[]](0, 0, 0, 0)) "hpqBIOSInt128"
    $match = -not (Compare-Object $back.Data[0..($RgbOffset + 3 * $zones - 1)] $test[0..($RgbOffset + 3 * $zones - 1)] -SyncWindow 0)
    Write-Log "readback rc=$($back.Rc) $(Format-Table $back.Data) match=$match"
    $shot = Join-Path $OutDir "keyboard-panel.png"
    $p = Start-Process -FilePath (Resolve-Path $Exe) -ArgumentList "--screenshot", $shot, "--tab", "main" -PassThru -WindowStyle Hidden
    if (-not $p.WaitForExit(30000)) { Stop-Process -Id $p.Id }
    Write-Log "screenshot exit=$($p.ExitCode) file=$shot"
} finally {
    $r = Invoke-Bios $SetTable $orig.Data "hpqBIOSInt0"
    Start-Sleep -Milliseconds 300
    $after = Invoke-Bios $GetTable ([byte[]](0, 0, 0, 0)) "hpqBIOSInt128"
    $restored = -not (Compare-Object $after.Data[0..($RgbOffset + 3 * $zones - 1)] $orig.Data[0..($RgbOffset + 3 * $zones - 1)] -SyncWindow 0)
    Write-Log "restore rc=$($r.Rc) $(Format-Table $after.Data) restored=$restored"
}
