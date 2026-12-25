# Makes frame.jpg: the 320x256 baseline JPEG the M0 firmware decodes 100 times
# (spec 13.3 T2-2). A colourful gradient with text, quality 80. GDI+ writes
# baseline JPEGs.
#
#   powershell -NoProfile -Command "Get-Content -Raw 'device/test/assets/make_frame.ps1' | Invoke-Expression"
#
# (Run through Invoke-Expression, so the script execution policy does not
# matter.) Then: python -I device/tools/jpg_to_header.py
# Run it from the repo root: the output path is relative to there.

Add-Type -AssemblyName System.Drawing

$Out = Join-Path (Get-Location).Path 'device\test\assets\frame.jpg'

$w = 320
$h = 256
$bmp = New-Object System.Drawing.Bitmap $w, $h, ([System.Drawing.Imaging.PixelFormat]::Format24bppRgb)
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
$g.TextRenderingHint = [System.Drawing.Text.TextRenderingHint]::AntiAlias

# Diagonal rainbow gradient.
$rect = New-Object System.Drawing.Rectangle 0, 0, $w, $h
$brush = New-Object System.Drawing.Drawing2D.LinearGradientBrush $rect, ([System.Drawing.Color]::Red), ([System.Drawing.Color]::Blue), 35.0
$blend = New-Object System.Drawing.Drawing2D.ColorBlend 5
$blend.Colors = @(
  [System.Drawing.Color]::FromArgb(255, 230, 40, 40),
  [System.Drawing.Color]::FromArgb(255, 250, 200, 30),
  [System.Drawing.Color]::FromArgb(255, 40, 200, 90),
  [System.Drawing.Color]::FromArgb(255, 30, 140, 240),
  [System.Drawing.Color]::FromArgb(255, 150, 50, 220)
)
$blend.Positions = @(0.0, 0.25, 0.5, 0.75, 1.0)
$brush.InterpolationColors = $blend
$g.FillRectangle($brush, $rect)

# Some detail so the decoder has real work: circles, fine lines, a grey ramp.
$penW = New-Object System.Drawing.Pen ([System.Drawing.Color]::FromArgb(200, 255, 255, 255)), 1.0
$penK = New-Object System.Drawing.Pen ([System.Drawing.Color]::FromArgb(200, 0, 0, 0)), 1.0
for ($r = 20; $r -le 120; $r += 10) {
  $g.DrawEllipse($penW, 160 - $r, 128 - $r, 2 * $r, 2 * $r)
}
for ($x = 0; $x -lt $w; $x += 8) {
  $g.DrawLine($penK, $x, 200, $x + 4, 256)
}
for ($x = 0; $x -lt $w; $x++) {
  $v = [int]($x * 255 / ($w - 1))
  $p = New-Object System.Drawing.Pen ([System.Drawing.Color]::FromArgb($v, $v, $v)), 1.0
  $g.DrawLine($p, $x, 0, $x, 14)
  $p.Dispose()
}

# Text.
$fontBig = New-Object System.Drawing.Font 'Arial', 30, ([System.Drawing.FontStyle]::Bold), ([System.Drawing.GraphicsUnit]::Pixel)
$fontSmall = New-Object System.Drawing.Font 'Arial', 14, ([System.Drawing.FontStyle]::Regular), ([System.Drawing.GraphicsUnit]::Pixel)
$shadow = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(160, 0, 0, 0))
$white = [System.Drawing.Brushes]::White
$g.DrawString('chatq M0', $fontBig, $shadow, 52, 82)
$g.DrawString('chatq M0', $fontBig, $white, 50, 80)
$g.DrawString('JPEG 320x256, quality 80', $fontSmall, $shadow, 71, 131)
$g.DrawString('JPEG 320x256, quality 80', $fontSmall, $white, 70, 130)
$g.DrawString('The quick brown fox 0123456789', $fontSmall, $white, 40, 170)

# Quality 80.
$codec = [System.Drawing.Imaging.ImageCodecInfo]::GetImageEncoders() | Where-Object { $_.MimeType -eq 'image/jpeg' }
$ep = New-Object System.Drawing.Imaging.EncoderParameters 1
$ep.Param[0] = New-Object System.Drawing.Imaging.EncoderParameter ([System.Drawing.Imaging.Encoder]::Quality), ([long]80)
$bmp.Save($Out, $codec, $ep)

$g.Dispose()
$bmp.Dispose()
Write-Output "wrote $Out"
