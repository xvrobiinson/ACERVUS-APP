# Makes the installer's two wizard pictures (item 7, owner picks 7a A and 7c A,
# 2026-12-06): the side picture on the first and last pages, the Acervus ring
# with the word "Acervus" under it on Midnight navy, and the corner square on
# the pages between, the ring alone on the same navy. Each is made at 100%,
# 150% and 200% display scaling. The setup program's icon is the app's own
# (assets\icons\acervus.ico), so nothing here makes an icon.
#
# Microsoft Edge, which comes with Windows, draws each picture from the ring's
# own shape (the web's public/logo.svg) and the word in Manrope (the app's
# assets\fonts), so the art matches the sign-in pages; System.Drawing then saves
# it as the 24-bit bitmap Inno Setup takes. Nothing is installed and nothing
# leaves the PC. Run it again after changing the mark or the navy:
#   powershell -ExecutionPolicy Bypass -File scripts\make-installer-art.ps1

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing
$root = Split-Path -Parent $PSScriptRoot
$dir = Join-Path $root "installer\branding"

# Midnight's brand tile and its ink (the web's --brand-tile and --brand-ink).
$navy = "#101d35"
$ink = "#f5f6f8"
# The ring and its dot on the logo's 512 grid; the view box is cropped to the
# ring itself so its size is the ring's size.
$ring = '<svg viewBox="91 106 328 328" width="{0}" height="{0}"><path d="M386.7 251.5 A133 133 0 1 1 300.5 145" fill="none" stroke="' + $ink + '" stroke-width="54" stroke-linecap="round"/><circle cx="357" cy="184" r="27" fill="' + $ink + '"/></svg>'

$edge = @(
    "${env:ProgramFiles(x86)}\Microsoft\Edge\Application\msedge.exe",
    "$env:ProgramFiles\Microsoft\Edge\Application\msedge.exe",
    "$env:LOCALAPPDATA\Microsoft\Edge\Application\msedge.exe"
) | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $edge) { throw "Microsoft Edge not found" }

$font = [Convert]::ToBase64String([IO.File]::ReadAllBytes((Join-Path $root "assets\fonts\Manrope-latin.woff2")))
$work = Join-Path $env:TEMP ("acervus-installer-art-" + [guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Path $work | Out-Null

# One page the size of the picture, with the content centred on the navy.
function New-Page([int]$w, [int]$h, [string]$content) {
    return @"
<!doctype html><meta charset="utf-8"><style>
@font-face { font-family: Manrope; src: url(data:font/woff2;base64,$font) format("woff2"); font-weight: 200 800; }
html, body { margin: 0; width: ${w}px; height: ${h}px; overflow: hidden; background: $navy; }
main { width: ${w}px; height: ${h}px; display: flex; flex-direction: column; align-items: center; justify-content: center; }
svg { display: block; }
b { font: 700 var(--size) / 1 Manrope, sans-serif; letter-spacing: -0.01em; color: $ink; }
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

function New-Picture([string]$name, [int]$w, [int]$h, [string]$content) {
    $png = Join-Path $work "$name.png"
    Invoke-Edge (New-Page $w $h $content) $png $w $h
    Save-Bitmap $png (Join-Path $work "$name.bmp") $w $h
}

try {
    # Side picture (first and last pages): the ring, and the word under it,
    # a little above the middle.
    foreach ($size in @(@(164, 314), @(246, 471), @(328, 628))) {
        $w, $h = $size
        $side = [math]::Round($w * 0.36)
        $word = [math]::Round($w * 0.11)
        $gap = [math]::Round($w * 0.08)
        $lift = [math]::Round($h * 0.06)
        $content = "<div style=`"display:flex;flex-direction:column;align-items:center;gap:${gap}px;margin-bottom:${lift}px;--size:${word}px`">" +
            ($ring -f $side) + "<b>Acervus</b></div>"
        New-Picture "wizard-$w" $w $h $content
    }
    # Corner square (the pages between): the ring alone.
    foreach ($s in 55, 83, 110) {
        New-Picture "wizard-small-$s" $s $s ($ring -f [math]::Round($s * 0.56))
    }
    # Only once all six are made do they replace the old ones, so a failed run
    # never leaves old and new art mixed.
    Copy-Item (Join-Path $work "*.bmp") $dir -Force
} finally {
    Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
}
"made installer art in $dir"
