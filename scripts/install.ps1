# Builds the VST3 bundles from THIS checkout (or with -main, from the latest origin/main) and
# installs them over the old ones.
# Usage (from anywhere, in PowerShell):  scripts\install.ps1 [-main] [plugin ...]
#   -main:   fetches origin/main and builds from a clean checkout of it
#   plugins: pitch_shifter drums amp bass pad bells   (none given = all six)
#
# It pins the build folder to the built checkout's own target\ (xtask bundles that checkout's own
# sources, even in a git worktree inside another checkout), refuses a bundle that does not
# carry its plugin's artwork (`cargo xtask check-art`: then it was built from other sources),
# then checks every installed file against the build byte for byte and says which commit it
# came from. Close the DAW first: a host holds the files it has loaded open, and Windows
# refuses to overwrite them.
param(
    [switch]$Main,
    [Parameter(ValueFromRemainingArguments = $true)][string[]]$Plugins
)
# Names may be given apart (amp drums) or as one list (amp,drums)
$tokens = @("$Plugins" -split '[,\s]+' | Where-Object { $_ })
$requestedPlugins = @()
foreach ($token in $tokens) {
    if ($token -ieq '-main') {
        $Main = $true
    } elseif ($token.StartsWith('-')) {
        throw "Unknown option '$token' (usage: scripts\install.ps1 [-main] [plugin ...])"
    } else {
        $requestedPlugins += $token
    }
}

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$dest = if ($env:HOJT_VST3_DIR) { $env:HOJT_VST3_DIR } else { 'C:\Program Files\Common Files\VST3' }

function Invoke-DelegatedInstall([string]$ScriptPath, [string[]]$PluginArgs) {
    $global:LASTEXITCODE = 0
    if ($PluginArgs.Count -gt 0) {
        & $ScriptPath @PluginArgs
    } else {
        & $ScriptPath
    }
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
}

$hosts = Get-Process -ErrorAction SilentlyContinue |
    Where-Object { $_.Name -match '^(reaper|bitwig|cubase|studioone|ableton|live|fl64|reason)' }
if ($hosts) {
    Write-Host "Close these first, they keep the plugins open: $(($hosts.Name | Sort-Object -Unique) -join ', ')" -ForegroundColor Yellow
    exit 1
}

$hadTargetDir = Test-Path Env:CARGO_TARGET_DIR
$savedTargetDir = $env:CARGO_TARGET_DIR
Push-Location $root
try {
    if ($Main) {
        $originRemote = if ($env:HOJT_ORIGIN_REMOTE) { $env:HOJT_ORIGIN_REMOTE } else { 'origin' }
        $originRef = "$originRemote/main"
        Write-Host "Fetching $originRef..."
        # Git and cargo write progress to stderr. Windows PowerShell turns that into errors, which
        # stop the script when its output is redirected, so they run under cmd with stderr merged.
        cmd /c "git fetch $originRemote main 2>&1"
        if ($LASTEXITCODE -ne 0) { throw "git fetch $originRemote main failed" }

        $originCommit = (git rev-parse --verify --quiet "$originRef^{commit}")
        if ($LASTEXITCODE -ne 0 -or -not $originCommit) { throw "Could not resolve $originRef" }
        $originCommit = $originCommit.Trim()

        $rawCommonDir = (git rev-parse --git-common-dir)
        if ($LASTEXITCODE -ne 0 -or -not $rawCommonDir) { throw 'Could not locate git common directory' }
        $commonDir = [System.IO.Path]::GetFullPath([System.IO.Path]::Combine($root, $rawCommonDir.Trim()))
        $sha = [System.Security.Cryptography.SHA256]::Create()
        $keyBytes = [System.Text.Encoding]::UTF8.GetBytes($commonDir.Replace('\', '/').TrimEnd('/').ToLowerInvariant())
        $hash = [System.BitConverter]::ToString($sha.ComputeHash($keyBytes)).Replace('-', '').Substring(0, 8).ToLowerInvariant()
        $worktreeBase = if ($env:HOJT_MAIN_WORKTREE_BASE) {
            $env:HOJT_MAIN_WORKTREE_BASE
        } elseif ($env:LOCALAPPDATA) {
            Join-Path $env:LOCALAPPDATA 'HojtAudio'
        } else {
            [System.IO.Path]::GetTempPath()
        }
        $mainWorktree = Join-Path $worktreeBase "origin-main-$hash"

        $fullRoot = [System.IO.Path]::GetFullPath($root).TrimEnd('\', '/')
        $fullMainWorktree = [System.IO.Path]::GetFullPath($mainWorktree).TrimEnd('\', '/')
        $headCommit = (git rev-parse HEAD).Trim()

        if ($fullRoot -ieq $fullMainWorktree) {
            cmd /c "git checkout --force --detach $originCommit 2>&1"
            if ($LASTEXITCODE -ne 0) { throw "Could not check out $originRef in $mainWorktree" }
            cmd /c "git clean -fd -e target 2>&1"
            if ($LASTEXITCODE -ne 0) { throw "Could not clean $mainWorktree" }
            if ($headCommit -ne $originCommit) {
                Invoke-DelegatedInstall (Join-Path $root 'scripts\install.ps1') $requestedPlugins
                return
            }
        } else {
            $dirty = git status --porcelain
            $branch = (git branch --show-current).Trim()
            $canFastForward = $false
            if ($branch -eq 'main' -and -not $dirty) {
                cmd /c "git merge-base --is-ancestor HEAD $originCommit >nul 2>&1"
                $canFastForward = ($LASTEXITCODE -eq 0)
            }

            if ($headCommit -eq $originCommit -and -not $dirty) {
                # This checkout is already cleanly at origin/main.
            } elseif ($canFastForward) {
                cmd /c "git merge --ff-only $originCommit 2>&1"
                if ($LASTEXITCODE -ne 0) { throw "Could not fast-forward main to $originRef" }
                Invoke-DelegatedInstall (Join-Path $root 'scripts\install.ps1') $requestedPlugins
                return
            } else {
                cmd /c "git worktree prune 2>&1"
                $validWorktree = $false
                if (Test-Path (Join-Path $mainWorktree '.git')) {
                    cmd /c "git -C `"$mainWorktree`" rev-parse --is-inside-work-tree >nul 2>&1"
                    $validWorktree = ($LASTEXITCODE -eq 0)
                }
                if ($validWorktree) {
                    cmd /c "git -C `"$mainWorktree`" checkout --force --detach $originCommit 2>&1"
                    if ($LASTEXITCODE -ne 0) { throw "Could not check out $originRef in $mainWorktree" }
                    cmd /c "git -C `"$mainWorktree`" clean -fd -e target 2>&1"
                    if ($LASTEXITCODE -ne 0) { throw "Could not clean $mainWorktree" }
                } else {
                    if (Test-Path $mainWorktree) {
                        Remove-Item -Recurse -Force $mainWorktree
                        cmd /c "git worktree prune 2>&1"
                    }
                    New-Item -ItemType Directory -Force -Path (Split-Path -Parent $mainWorktree) | Out-Null
                    cmd /c "git worktree add --force --detach `"$mainWorktree`" $originCommit 2>&1"
                    if ($LASTEXITCODE -ne 0) { throw "Could not create worktree for $originRef at $mainWorktree" }
                }
                Write-Host "Checkout is not a clean main; building $originRef from $mainWorktree"
                Invoke-DelegatedInstall (Join-Path $mainWorktree 'scripts\install.ps1') $requestedPlugins
                return
            }
        }
    }

    $Plugins = if ($requestedPlugins.Count -gt 0) {
        $requestedPlugins
    } else {
        @('pitch_shifter', 'drums', 'amp', 'bass', 'pad', 'bells')
    }

    $env:CARGO_TARGET_DIR = Join-Path $root 'target'
    $bundleNames = @{
        pitch_shifter = 'HojtPitchShifter'; drums = 'HojtDrumSynth'; amp = 'HojtGuitarAmp'
        bass = 'HojtBassSynth'; pad = 'HojtShimmerPad'; bells = 'HojtGlassBells'
    }
    foreach ($plugin in $Plugins) {
        if (-not $bundleNames[$plugin]) { throw "Unknown plugin '$plugin'" }
    }

    $commit = (git rev-parse --short HEAD).Trim()
    $dirty = if (git status --porcelain) { ' (with uncommitted changes)' } else { '' }
    Write-Host "Building $($Plugins -join ', ') from $commit$dirty into $env:CARGO_TARGET_DIR"

    # Cargo writes its progress to stderr. Windows PowerShell turns that into errors, which stop
    # the script when its output is redirected, so cargo runs under cmd with stderr merged
    foreach ($plugin in $Plugins) {
        $name = $bundleNames[$plugin]
        cmd /c "cargo xtask bundle $plugin --release 2>&1"
        if ($LASTEXITCODE -ne 0) { throw "Build of $plugin failed" }

        $built = Join-Path $env:CARGO_TARGET_DIR "bundled\$name.vst3"
        if (-not (Test-Path $built)) { throw "$built was not made: the bundler wrote somewhere else" }
        cmd /c "cargo xtask check-art $plugin 2>&1"
        if ($LASTEXITCODE -ne 0) { throw "$name was built without its artwork: nothing was installed" }
        if (-not (Test-Path $dest)) { New-Item -ItemType Directory -Force -Path $dest | Out-Null }
        Copy-Item -Recurse -Force $built $dest

        $file = "Contents\x86_64-win\$name.vst3"
        $same = (Get-FileHash (Join-Path $built $file)).Hash -eq (Get-FileHash (Join-Path $dest "$name.vst3\$file")).Hash
        if (-not $same) { throw "$name is installed but differs from the build" }
        Write-Host "$name installed ($commit)" -ForegroundColor Green
    }
    Write-Host 'Done. Rescan plugins in the host.'
} finally {
    Pop-Location
    if ($hadTargetDir) {
        $env:CARGO_TARGET_DIR = $savedTargetDir
    } else {
        Remove-Item Env:CARGO_TARGET_DIR -ErrorAction SilentlyContinue
    }
}
