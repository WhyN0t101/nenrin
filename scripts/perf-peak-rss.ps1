# Runs the test executable and prints its peak working set (polled; the counter is a peak, so the last read is the max).
param([Parameter(Mandatory = $true)][string]$Exe)
$p = Start-Process -FilePath $Exe -ArgumentList '--ignored', '--nocapture', 'store_scale' -NoNewWindow -PassThru
$peak = 0
while (-not $p.HasExited) {
  $p.Refresh()
  if ($p.PeakWorkingSet64 -gt $peak) { $peak = $p.PeakWorkingSet64 }
  Start-Sleep -Milliseconds 200
}
$p.WaitForExit()
Write-Output ("PEAK RSS (MiB, peak working set): {0:N0}" -f ($peak / 1MB))
exit $p.ExitCode
