# Start the browser version of Marquee on Windows:
#   scripts\run.cmd           build what changed and open Marquee in the browser
#   scripts\run.cmd build     only build
# More arguments go to `marquee run web`, for example --no-open or --port 48000.
# The Linux and macOS script is run.sh.
param(
    [ValidateSet('web', 'build')][string]$Mode = 'web',
    [Parameter(ValueFromRemainingArguments)][string[]]$Rest = @()
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$app = Join-Path $root 'target\app'

function Assert-Tool([string]$Name, [string]$Hint) {
    if (-not (Get-Command $Name -ErrorAction SilentlyContinue)) { throw "$Name is missing. $Hint" }
}
function Invoke-Checked([string]$What, [scriptblock]$Command) {
    & $Command
    if ($LASTEXITCODE -ne 0) { throw "$What failed." }
}

# The pages, when their source is newer than the last build of them.
function Update-Pages {
    $ui = Join-Path $root 'apps\desktop'
    $built = Get-Item (Join-Path $ui 'dist\index.html') -ErrorAction SilentlyContinue
    $source = Get-ChildItem $ui -Exclude dist, node_modules, src-tauri | Get-ChildItem -Recurse -File
    $catalog = Get-ChildItem (Join-Path $root 'catalog') -Recurse -File
    $newest = ($source + $catalog | Measure-Object LastWriteTimeUtc -Maximum).Maximum
    if ($built -and $built.LastWriteTimeUtc -ge $newest) { return }
    Assert-Tool 'pnpm' 'Install Node.js 22 or newer, then run: corepack enable pnpm'
    Push-Location $ui
    try {
        Invoke-Checked 'Installing the page tools' { pnpm install --frozen-lockfile }
        Invoke-Checked 'Building the pages' { pnpm build }
    } finally { Pop-Location }
}

# Windows does not let a running program be replaced, and the manager keeps running in
# the background. So the programs run from copies: a running one is moved aside.
function Update-Programs {
    Assert-Tool 'cargo' 'Install Rust from https://rustup.rs'
    Push-Location $root
    try {
        Invoke-Checked 'Building Marquee' {
            cargo build --release --locked -p marquee-cli -p marquee-manager
        }
        $meta = cargo metadata --no-deps --format-version=1 | ConvertFrom-Json
    } finally { Pop-Location }
    New-Item -ItemType Directory -Force $app | Out-Null
    foreach ($name in 'marquee.exe', 'marquee-manager.exe') {
        $new = Join-Path $meta.target_directory "release\$name"
        $copy = Join-Path $app $name
        if (Test-Path $copy) {
            if ((Get-FileHash $new).Hash -eq (Get-FileHash $copy).Hash) { continue }
            Move-Item $copy "$copy.$([guid]::NewGuid().ToString('N')).old"
        }
        Copy-Item $new $copy
    }
    # One that still runs stays until the next start.
    Get-ChildItem $app -Filter '*.old' | Remove-Item -Force -ErrorAction SilentlyContinue
}

Update-Pages
Update-Programs
if ($Mode -eq 'web') {
    # The command's default folder of pages is relative to the repository.
    Push-Location $root
    try { & (Join-Path $app 'marquee.exe') run web @Rest } finally { Pop-Location }
    exit $LASTEXITCODE
}
