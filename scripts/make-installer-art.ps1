# Makes the installer's two wizard pictures (Option D of the Visual Evolution
# directive, 2026-12-06): the side picture on the first and last pages, the
# Acervus ring in Midnight with ACERVUS FINANCE under it on a light neutral
# ground, and the corner square on the pages between, the ring alone on white.
# Each is made at 100%, 150% and 200% display scaling. The setup program's icon
# is the app's own (assets\icons\acervus.ico), so nothing here makes an icon.
#
# Microsoft Edge, which comes with Windows, draws each picture from the ring's
# own shapes, read from assets\logo.svg (a copy of the web's public/logo.svg),
# and the word in Manrope (the app's assets\fonts), so the art matches the web;
# System.Drawing then saves it as the 24-bit bitmap Inno Setup takes. Nothing
# is installed and nothing leaves the PC. Run it again after changing the mark
# or the colours:
#   powershell -ExecutionPolicy Bypass -File scripts\make-installer-art.ps1

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing
$root = Split-Path -Parent $PSScriptRoot
$dir = Join-Path $root "installer\branding"

# The light neutral side area (the installer's WizardImageBackColor matches it),
# Midnight's ink for the ring and the word, and the white of the pages between.
$ground = "#f4f6f9"
$ink = "#101d35"
$white = "#ffffff"
# The ring and its dot, taken from the logo without its tile and recoloured;
# the view box, on the logo's 512 grid, is cropped to the ring itself so its
# size is the ring's size.
$logo = [IO.File]::ReadAllText((Join-Path $root "assets\logo.svg"))
$shapes = ([regex]::Matches($logo, '<(path|circle)[^>]*/>') | ForEach-Object { $_.Value }) -join ''
if (-not $shapes.Contains('<path') -or -not $shapes.Contains('<circle')) { throw "assets\logo.svg has no ring or dot" }
$shapes = $shapes -replace '#FFFFFF', $ink
$ring = '<svg viewBox="91 106 328 328" width="{0}" height="{0}">' + $shapes + '</svg>'

$edge = @(
    "${env:ProgramFiles(x86)}\Microsoft\Edge\Application\msedge.exe",
    "$env:ProgramFiles\Microsoft\Edge\Application\msedge.exe",
    "$env:LOCALAPPDATA\Microsoft\Edge\Application\msedge.exe"
) | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $edge) { throw "Microsoft Edge not found" }

$font = [Convert]::ToBase64String([IO.File]::ReadAllBytes((Join-Path $root "assets\fonts\Manrope-latin.woff2")))
$work = Join-Path $env:TEMP ("acervus-installer-art-" + [guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Path $work | Out-Null

# One page the size of the picture, with the content centred on its ground.
# The word is set in capitals with open spacing, as on the web's splash.
function New-Page([int]$w, [int]$h, [string]$content, [string]$bg) {
    return @"
<!doctype html><meta charset="utf-8"><style>
@font-face { font-family: Manrope; src: url(data:font/woff2;base64,$font) format("woff2"); font-weight: 200 800; }
html, body { margin: 0; width: ${w}px; height: ${h}px; overflow: hidden; background: $bg; }
main { width: ${w}px; height: ${h}px; display: flex; flex-direction: column; align-items: center; justify-content: center; }
svg { display: block; }
b { font: 700 var(--size) / 1 Manrope, sans-serif; letter-spacing: 0.18em; text-transform: uppercase; white-space: nowrap; color: $ink; }
</style><main>$content</main>
"@
}

# Edge draws the page at exactly w x h pixels into a PNG. Its own profile folder
# keeps a running Edge out of it; the time budget lets the font load first, and
# plain (not LCD) text smoothing keeps coloured fringes off the word.
function Invoke-Edge([string]$html, [string]$png, [int]$w, [int]$h) {
    $page = Join-Path $work "page.html"
    [IO.File]::WriteAllText($page, $html, (New-Object System.Text.UTF8Encoding $false))
    if (Test-Path $png) { Remove-Item $png }
    $url = "file:///" + ($page -replace '\\', '/' -replace ' ', '%20')
    $edgeArgs = @(
        "--headless=new", "--disable-gpu", "--no-first-run", "--no-default-browser-check",
        "--disable-extensions", "--hide-scrollbars", "--force-device-scale-factor=1", "--disable-lcd-text",
        "--virtual-time-budget=3000", "--window-size=$w,$h",
        "--user-data-dir=`"$(Join-Path $work 'profile')`"", "--screenshot=`"$png`"", $url
    )
    $p = Start-Process -FilePath $edge -ArgumentList $edgeArgs -PassThru -WindowStyle Hidden
    if (-not $p.WaitForExit(60000)) { & taskkill /T /F /PID $p.Id | Out-Null; throw "Edge took too long" }
    if (-not (Test-Path $png)) { throw "Edge drew nothing for $png" }
}

# The PNG as the 24-bit bitmap Inno Setup takes, checked to be the right size.
function Save-Bitmap([string]$png, [string]$bmpPath, [int]$w, [int]$h) {
    $src = [System.Drawing.Image]::FromFile($png)
    try {
        if ($src.Width -ne $w -or $src.Height -ne $h) { throw "Edge drew $($src.Width) x $($src.Height), not $w x $h" }
        $bmp = New-Object System.Drawing.Bitmap $w, $h, ([System.Drawing.Imaging.PixelFormat]::Format24bppRgb)
        $g = [System.Drawing.Graphics]::FromImage($bmp)
        $g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::NearestNeighbor
        $g.DrawImage($src, (New-Object System.Drawing.Rectangle 0, 0, $w, $h))
        $g.Dispose()
        $bmp.Save($bmpPath, [System.Drawing.Imaging.ImageFormat]::Bmp)
        $bmp.Dispose()
    } finally { $src.Dispose() }
}

function New-Picture([string]$name, [int]$w, [int]$h, [string]$content, [string]$bg) {
    $png = Join-Path $work "$name.png"
    Invoke-Edge (New-Page $w $h $content $bg) $png $w $h
    Save-Bitmap $png (Join-Path $work "$name.bmp") $w $h
}

try {
    # Side picture (first and last pages): the ring, and the word under it,
    # a little above the middle.
    foreach ($size in @(@(164, 314), @(246, 471), @(328, 628))) {
        $w, $h = $size
        $side = [math]::Round($w * 0.40)
        $word = [math]::Round($w * 0.068)
        $gap = [math]::Round($w * 0.08)
        $lift = [math]::Round($h * 0.06)
        $content = "<div style=`"display:flex;flex-direction:column;align-items:center;gap:${gap}px;margin-bottom:${lift}px;--size:${word}px`">" +
            ($ring -f $side) + "<b>Acervus Finance</b></div>"
        New-Picture "wizard-$w" $w $h $content $ground
    }
    # Corner square (the pages between): the ring alone, on the pages' white.
    foreach ($s in 55, 83, 110) {
        New-Picture "wizard-small-$s" $s $s ($ring -f [math]::Round($s * 0.56)) $white
    }
    # Only once all six are made do they replace the old ones, so a failed run
    # never leaves old and new art mixed.
    Copy-Item (Join-Path $work "*.bmp") $dir -Force
} finally {
    Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
}
"made installer art in $dir"
