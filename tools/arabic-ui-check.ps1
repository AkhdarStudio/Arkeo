# Runs on a Windows desktop runner, not a browser simulation. Keep the last diagnostic lines
# in check annotations too, so compilation failures can be read without downloading artifacts.
param([ValidateSet('build', 'test', 'lint')] [string] $Stage = 'test')
$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Force 'arabic-checks' | Out-Null
function CargoCheck([string] $Name, [string[]] $CargoArgs) {
  $log = Join-Path 'arabic-checks' "$Name.log"
  # Successful commands such as cargo fmt can emit no output at all.
  New-Item -ItemType File -Force $log | Out-Null
  # Native stderr contains normal compiler progress as well as diagnostics.
  $ErrorActionPreference = 'Continue'
  & cargo @CargoArgs 2>&1 | Tee-Object -FilePath $log | ForEach-Object { Write-Host $_ }
  $code = $LASTEXITCODE
  $ErrorActionPreference = 'Stop'
  if ($code -ne 0) {
    $tail = (Get-Content $log -Tail 100) -join "`n"
    # GitHub truncates a single annotation at 4096 characters: keep the failure at the end,
    # not the compiler progress and passing test names before it. The artifact keeps the full log.
    if ($tail.Length -gt 3500) { $tail = $tail.Substring($tail.Length - 3500) }
    $escaped = $tail.Replace('%', '%25').Replace("`r", '%0D').Replace("`n", '%0A')
    Write-Host "::error title=$Name::$escaped"
    throw "$Name failed with exit code $code"
  }
  $summary = (Get-Content $log -Tail 24) -join "`n"
  $summary = $summary.Replace('%', '%25').Replace("`r", '%0D').Replace("`n", '%0A')
  Write-Host "::notice title=$Name::$summary"
}
if ($Stage -eq 'build') {
  CargoCheck 'build' @('build', '--locked', '-p', 'arkeo-app')
} elseif ($Stage -eq 'lint') {
  CargoCheck 'format' @('fmt', '--all', '--check')
  CargoCheck 'clippy' @('clippy', '--locked', '--workspace', '--all-targets', '--', '-D', 'warnings')
} else {
  CargoCheck 'arabic-app' @('test', '--locked', '-p', 'arkeo-app', 'arabic', '--', '--test-threads=1')
  CargoCheck 'arabic-theme' @('test', '--locked', '-p', 'arkeo-ui', 'arabic', '--', '--test-threads=1')
  CargoCheck 'arabic-input' @('test', '--locked', '-p', 'arkeo-ui', 'rtl_tests', '--', '--test-threads=1')
  CargoCheck 'system-locale' @('test', '--locked', '-p', 'arkeo-platform', 'locale_tests', '--', '--test-threads=1')
  CargoCheck 'first-launch' @('test', '--locked', '-p', 'arkeo-app', 'first_launch_uses_system', '--', '--test-threads=1')
}
