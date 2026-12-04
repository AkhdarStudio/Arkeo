# Absolute baseline for one pinned build, not a comparison of a build against itself.
# Every sample starts a new process. Warm-ups are discarded; OS/file caches are NOT flushed.
[CmdletBinding()]
param(
    [Parameter(Mandatory)] [string] $Exe,
    [Parameter(Mandatory)] [ValidatePattern('^[0-9a-f]{40}$')] [string] $Revision,
    [ValidateRange(3, 10)] [int] $Runs = 5,
    [ValidateRange(1, 5)] [int] $ScrollRuns = 3
)
$ErrorActionPreference = 'Stop'
$invariant = [Globalization.CultureInfo]::InvariantCulture
$exePath = (Resolve-Path $Exe).Path
$out = Join-Path $PWD 'perf-baseline'
New-Item -ItemType Directory -Force $out | Out-Null
$tempRoot = Join-Path $env:RUNNER_TEMP ('arkeo-baseline-' + [guid]::NewGuid())
$folder = Join-Path $tempRoot '100k'
New-Item -ItemType Directory -Force $tempRoot | Out-Null
# The runner is disposable; nevertheless do not touch its existing application profile.
$env:APPDATA = Join-Path $tempRoot 'Roaming'
$env:LOCALAPPDATA = Join-Path $tempRoot 'Local'
New-Item -ItemType Directory -Force $env:APPDATA, $env:LOCALAPPDATA | Out-Null
$env:ARKEO_NO_FOLDER_HANDLER = '1'
$env:ARKEO_UNINSTALL_SANDBOX = '1'
$samples = [Collections.Generic.List[object]]::new()

function Number([string] $value) {
    [double]::Parse($value, $invariant)
}
function Percentile($values, [double] $fraction) {
    $sorted = @($values | Sort-Object)
    if ($sorted.Count -eq 0) { throw 'Cannot summarize zero measurements' }
    $sorted[[int][math]::Floor(($sorted.Count - 1) * $fraction)]
}
function Median($values) {
    $sorted = @($values | Sort-Object)
    if ($sorted.Count -eq 0) { throw 'Cannot summarize zero measurements' }
    $middle = [int][math]::Floor($sorted.Count / 2)
    if ($sorted.Count % 2) { return $sorted[$middle] }
    ($sorted[$middle - 1] + $sorted[$middle]) / 2
}
function Invoke-Sample([string] $language, [string] $mode, [string] $round) {
    $stem = Join-Path $out "$language-$mode-$round"
    $report = "$stem.txt"
    $frameLog = "$stem.frames.tsv"
    $env:ARKEO_LANG = $language
    if ($mode -eq 'scroll') { $env:ARKEO_FRAME_LOG = $frameLog }
    else { Remove-Item Env:ARKEO_FRAME_LOG -ErrorAction SilentlyContinue }
    $arguments = @(('"{0}"' -f $folder), '--bench', $mode, '--bench-out', ('"{0}"' -f $report), '--no-resident')
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $process = Start-Process -FilePath $exePath -ArgumentList $arguments -PassThru
    $peak = 0L
    $limit = if ($mode -eq 'list') { 300 } elseif ($mode -eq 'scroll') { 180 } else { 60 }
    try {
        while (-not $process.WaitForExit(20)) {
            try {
                $process.Refresh()
                $peak = [math]::Max($peak, $process.PeakWorkingSet64)
            } catch { } # A process can exit between polling and querying its working set.
            if ($clock.Elapsed.TotalSeconds -gt $limit) {
                $process.Kill()
                $process.WaitForExit()
                throw "$language/$mode/$round exceeded $limit seconds"
            }
        }
        $process.WaitForExit()
        if ($process.ExitCode -ne 0) { throw "$language/$mode/$round exited with $($process.ExitCode)" }
        $elapsed = $clock.Elapsed.TotalMilliseconds
    } finally {
        Remove-Item Env:ARKEO_FRAME_LOG -ErrorAction SilentlyContinue
        $process.Dispose()
    }
    if (-not (Test-Path $report)) { throw "No benchmark report for $language/$mode/$round" }
    $metrics = @{}
    foreach ($line in Get-Content $report) {
        if ($line -match '^([a-z_][a-z0-9_]*): (-?[0-9.]+)$') {
            $metrics[$Matches[1]] = Number $Matches[2]
        } elseif ($line -match '^(scroll_frames|rows_build_ms): n=([0-9]+) avg=([0-9.]+) p50=([0-9.]+) p95=([0-9.]+) p99=([0-9.]+) max=([0-9.]+)$') {
            $prefix = if ($Matches[1] -eq 'scroll_frames') { 'scroll_interval' } else { 'row_build' }
            $metrics["${prefix}_samples"] = Number $Matches[2]
            $metrics["${prefix}_p50_ms"] = Number $Matches[4]
            $metrics["${prefix}_p95_ms"] = Number $Matches[5]
            $metrics["${prefix}_p99_ms"] = Number $Matches[6]
            $metrics["${prefix}_max_ms"] = Number $Matches[7]
        }
    }
    $metrics['process_duration_ms'] = $elapsed
    if ($peak -gt 0) { $metrics['sampled_peak_working_set_mb'] = $peak / 1MB }
    if ($metrics.ContainsKey('peak_working_set_bytes') -and $metrics['peak_working_set_bytes'] -gt 0) {
        $metrics['reported_peak_working_set_mb'] = $metrics['peak_working_set_bytes'] / 1MB
    }
    if ($mode -eq 'list') {
        foreach ($key in 'items', 'list_enumerate_ms', 'list_sort_ms', 'list_total_ms') {
            if (-not $metrics.ContainsKey($key)) { throw "Missing $key in $report" }
        }
        if ($metrics['items'] -ne 100000) { throw "Fixture is not exactly 100,000 entries: $report" }
    } else {
        foreach ($key in 'entries', 'first_frame_ms', 'first_listing_ms') {
            if (-not $metrics.ContainsKey($key) -or $metrics[$key] -lt 0) { throw "Invalid/missing $key in $report" }
        }
        if ($metrics['entries'] -ne 100000) { throw "Window did not list 100,000 entries: $report" }
        if (-not $metrics.ContainsKey('sampled_peak_working_set_mb')) { throw "No window memory samples: $report" }
    }
    if ($mode -eq 'scroll') {
        if (-not $metrics.ContainsKey('scroll_interval_samples') -or $metrics['scroll_interval_samples'] -lt 2400) {
            throw "Scroll did not complete its expected frames: $report"
        }
        if (-not (Test-Path $frameLog)) { throw "No frame CPU log: $frameLog" }
        $cpu = @(Get-Content $frameLog | Select-Object -Skip 1 | ForEach-Object {
            $fields = $_ -split "`t"
            if ($fields.Count -eq 3) { Number $fields[2] }
        })
        $count = [int]$metrics['scroll_interval_samples']
        if ($cpu.Count -lt $count) { throw "Incomplete CPU frame log: $frameLog" }
        # Match the existing harness: use the tail to exclude initial loading frames.
        $scrollCpu = @($cpu | Select-Object -Last $count)
        $metrics['frame_cpu_p50_ms'] = Percentile $scrollCpu 0.5
        $metrics['frame_cpu_p90_ms'] = Percentile $scrollCpu 0.9
        $metrics['frame_cpu_p95_ms'] = Percentile $scrollCpu 0.95
    }
    Write-Host "$language/$mode/$round complete ($([math]::Round($elapsed)) ms wall-clock)"
    [pscustomobject]@{ language = $language; mode = $mode; round = $round; metrics = $metrics }
}

$cpuInfo = Get-CimInstance Win32_Processor | Select-Object -First 1
$os = Get-CimInstance Win32_OperatingSystem
$environment = [ordered]@{
    measured_commit = $Revision
    harness_commit = $env:GITHUB_SHA
    executable_sha256 = (Get-FileHash $exePath -Algorithm SHA256).Hash.ToLowerInvariant()
    os = $os.Caption
    os_build = $os.BuildNumber
    cpu = $cpuInfo.Name
    logical_cpus = [Environment]::ProcessorCount
    ram_gib = [math]::Round($os.TotalVisibleMemorySize / 1MB, 2)
    build = 'release; thin LTO; 16 codegen units; rust-lld; static CRT'
    fixture = '100000 entries; 10 percent folders; empty files; local runner disk'
    methodology = 'fresh process per sample; discard warm-ups; warm OS/file caches; no resident process; no application source changes'
    scope_limits = 'not idle RAM, GPU memory, file operations, OneDrive, real document previews, or a multi-tab workload'
}
$environment | ConvertTo-Json -Depth 5 | Set-Content (Join-Path $out 'environment.json')
$results = [ordered]@{ environment = $environment; samples = @(); summaries = @() }
function Save-Results {
    $results.samples = @($samples.ToArray())
    $results | ConvertTo-Json -Depth 10 | Set-Content (Join-Path $out 'results.json')
}
try {
    # Warm the synthetic fixture once, outside all measured samples.
    $null = Invoke-Sample 'en' 'list' 'fixture-warmup'
    foreach ($language in 'en', 'ar') {
        foreach ($mode in 'list', 'startup', 'scroll') {
            $null = Invoke-Sample $language $mode 'warmup'
            $rounds = if ($mode -eq 'scroll') { $ScrollRuns } else { $Runs }
            for ($round = 1; $round -le $rounds; $round++) {
                $samples.Add((Invoke-Sample $language $mode ([string]$round)))
                Save-Results
            }
        }
    }
    $lines = [Collections.Generic.List[string]]::new()
    $lines.Add('# Windows performance baseline')
    $lines.Add('')
    $lines.Add("Measured commit: $Revision")
    $lines.Add("Runner: $($environment.os), $($environment.cpu), $($environment.logical_cpus) logical CPUs, $($environment.ram_gib) GiB RAM.")
    $lines.Add('Release build; fresh processes with warm filesystem caches. This is not a cold-boot test or typical idle memory measurement.')
    $lines.Add('')
    $keys = @{
        list = @('list_enumerate_ms', 'list_sort_ms', 'list_total_ms', 'reported_peak_working_set_mb')
        startup = @('first_frame_ms', 'first_listing_ms', 'sampled_peak_working_set_mb')
        scroll = @('scroll_interval_p50_ms', 'scroll_interval_p95_ms', 'scroll_interval_p99_ms', 'frame_cpu_p50_ms', 'frame_cpu_p90_ms', 'sampled_peak_working_set_mb')
    }
    foreach ($language in 'en', 'ar') {
        foreach ($mode in 'list', 'startup', 'scroll') {
            $group = @($samples | Where-Object { $_.language -eq $language -and $_.mode -eq $mode })
            $summary = [ordered]@{ language = $language; mode = $mode; samples = $group.Count; medians = [ordered]@{} }
            $lines.Add("## $language / $mode ($($group.Count) samples)")
            $lines.Add('| Metric | Median | Min | Max |')
            $lines.Add('| --- | ---: | ---: | ---: |')
            foreach ($key in $keys[$mode]) {
                $values = @($group | ForEach-Object { if ($_.metrics.ContainsKey($key)) { $_.metrics[$key] } })
                if ($values.Count -eq 0) { $lines.Add("| $key | not measured | | |"); continue }
                $median = Median $values
                $summary.medians[$key] = [math]::Round($median, 3)
                $minmax = $values | Measure-Object -Minimum -Maximum
                $lines.Add(('| {0} | {1:N3} | {2:N3} | {3:N3} |' -f $key, $median, $minmax.Minimum, $minmax.Maximum))
            }
            $lines.Add('')
            $results.summaries += $summary
            # Keep metrics readable through the Checks API even when artifact downloads are blocked.
            $json = $summary | ConvertTo-Json -Depth 6 -Compress
            $escaped = $json.Replace('%', '%25').Replace("`r", '%0D').Replace("`n", '%0A')
            Write-Host "::notice title=Baseline $language ${mode}::$escaped"
        }
    }
    $lines.Add('CPU frame time is render-to-paint CPU work, not end-to-end latency or GPU frame time. Scroll-interval percentiles include display pacing.')
    $lines.Add('The two languages run sequentially, not as a randomized regression comparison. These numbers describe this hosted runner only.')
    $lines.Add('The fixture contains empty files: preview-heavy, multi-tab, OneDrive and copy/move workloads are not covered.')
    $lines | Set-Content (Join-Path $out 'summary.md')
    $lines | Write-Host
    if ($env:GITHUB_STEP_SUMMARY) { $lines | Add-Content $env:GITHUB_STEP_SUMMARY }
    Save-Results
} catch {
    Save-Results
    $message = $_.ToString().Replace('%', '%25').Replace("`r", '%0D').Replace("`n", '%0A')
    Write-Host "::error title=Baseline harness::$message"
    throw
}
