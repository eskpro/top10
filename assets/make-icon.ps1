# Draws assets\top10.ico and assets\icon.png. Run it again after changing the design,
# then rebuild top10.res (see top10.rc).
Add-Type -AssemblyName System.Drawing

function New-RoundRect([single]$x, [single]$y, [single]$w, [single]$h, [single]$r) {
    $p = New-Object Drawing.Drawing2D.GraphicsPath
    $d = [Math]::Min(2 * $r, [Math]::Min($w, $h))
    $p.AddArc($x, $y, $d, $d, 180, 90)
    $p.AddArc($x + $w - $d, $y, $d, $d, 270, 90)
    $p.AddArc($x + $w - $d, $y + $h - $d, $d, $d, 0, 90)
    $p.AddArc($x, $y + $h - $d, $d, $d, 90, 90)
    $p.CloseFigure()
    $p
}
function New-Color([string]$hex) { [Drawing.ColorTranslator]::FromHtml($hex) }

# A ranking: bars from the heaviest program to the lightest.
function New-Icon([int]$size) {
    $bmp = New-Object Drawing.Bitmap $size, $size
    $g = [Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = 'AntiAlias'
    $g.PixelOffsetMode = 'HighQuality'
    $u = $size / 256
    $small = $size -le 32

    $m = if ($small) { 0 } else { 8 * $u }
    $box = New-RoundRect $m $m ($size - 2 * $m) ($size - 2 * $m) (56 * $u)
    $back = New-Object Drawing.Drawing2D.LinearGradientBrush (New-Object Drawing.PointF 0, 0), (New-Object Drawing.PointF $size, $size), (New-Color '#33427A'), (New-Color '#10152E')
    $g.FillPath($back, $box)

    # Small sizes get fewer bars, placed on whole pixels so they stay sharp.
    if ($small) {
        $h = [Math]::Round($size * 0.17); $gap = [Math]::Max(1, [Math]::Round($size * 0.09))
        $lengths = 0.64, 0.46, 0.28
        $colors = @('#FFB52E', '#FF7A1A'), @('#FFDC6B', '#FFB52E'), @('#FFF1B8', '#FFDC6B')
    } else {
        $h = 28 * $u; $gap = 14 * $u
        $lengths = 0.58, 0.45, 0.32, 0.20
        $colors = @('#FFB52E', '#FF6A13'), @('#FFCB45', '#FF9A1F'), @('#FFE07A', '#FFC23A'), @('#FFF3C4', '#FFE07A')
    }
    $n = $lengths.Count
    $x = if ($small) { [Math]::Round($size * 0.18) } else { 54 * $u }
    $y = ($size - $n * $h - ($n - 1) * $gap) / 2
    if ($small) { $y = [Math]::Round($y) }
    for ($i = 0; $i -lt $n; $i++) {
        $w = $lengths[$i] * $size
        if ($small) { $w = [Math]::Round($w) }
        $r = if ($size -le 24) { 1 } else { $h / 2 }
        $bar = New-RoundRect $x $y $w $h $r
        $fill = New-Object Drawing.Drawing2D.LinearGradientBrush (New-Object Drawing.PointF ($x - 1), 0), (New-Object Drawing.PointF ($x + $w + 1), 0), (New-Color $colors[$i][0]), (New-Color $colors[$i][1])
        $g.FillPath($fill, $bar)
        $y += $h + $gap
    }
    $g.Dispose()
    $bmp
}

$images = foreach ($s in 16, 20, 24, 32, 40, 48, 64, 128, 256) {
    $b = New-Icon $s
    $ms = New-Object IO.MemoryStream
    $b.Save($ms, [Drawing.Imaging.ImageFormat]::Png)
    if ($s -eq 256) { [IO.File]::WriteAllBytes("$PSScriptRoot\icon.png", $ms.ToArray()) }
    [pscustomobject]@{ Size = $s; Data = $ms.ToArray() }
}
$out = New-Object IO.MemoryStream
$w = New-Object IO.BinaryWriter $out
$w.Write([uint16]0); $w.Write([uint16]1); $w.Write([uint16]$images.Count)
$offset = 6 + 16 * $images.Count
foreach ($i in $images) {
    $w.Write([byte]($i.Size % 256)); $w.Write([byte]($i.Size % 256)); $w.Write([uint16]0)
    $w.Write([uint16]1); $w.Write([uint16]32); $w.Write([uint32]$i.Data.Length); $w.Write([uint32]$offset)
    $offset += $i.Data.Length
}
foreach ($i in $images) { $w.Write([byte[]]$i.Data) }
[IO.File]::WriteAllBytes("$PSScriptRoot\top10.ico", $out.ToArray())
