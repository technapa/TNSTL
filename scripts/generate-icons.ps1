$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing

$iconsDir = "C:\Antigravity\TNSTL\src-tauri\icons"
New-Item -ItemType Directory -Path $iconsDir -Force | Out-Null

function New-TnstlBitmap([int]$size) {
    $bmp = New-Object System.Drawing.Bitmap($size, $size, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::HighQuality
    $g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
    $g.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
    $g.Clear([System.Drawing.Color]::Transparent)

    $s = [float]$size / 256.0

    # Helper for rounded rectangle GraphicsPath
    function New-RoundRect([float]$x, [float]$y, [float]$w, [float]$h, [float]$r) {
        $gp = New-Object System.Drawing.Drawing2D.GraphicsPath
        $d = $r * 2.0
        $gp.AddArc($x, $y, $d, $d, 180, 90)
        $gp.AddArc($x + $w - $d, $y, $d, $d, 270, 90)
        $gp.AddArc($x + $w - $d, $y + $h - $d, $d, $d, 0, 90)
        $gp.AddArc($x, $y + $h - $d, $d, $d, 90, 90)
        $gp.CloseFigure()
        return $gp
    }

    # 1. Back Folder Tab (Eagle/Library bidirectional folder cue in TNBuilder Accent Blue #0f62fe)
    $tabPath = New-RoundRect (24*$s) (16*$s) (102*$s) (46*$s) (14*$s)
    $tabBrush = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(255, 15, 98, 254))
    $g.FillPath($tabBrush, $tabPath)

    # 2. Main Dark Slate Badge (#1c2430 -> #151b24)
    $bgPath = New-RoundRect (16*$s) (32*$s) (224*$s) (208*$s) (38*$s)
    $bgBrush = New-Object System.Drawing.Drawing2D.LinearGradientBrush(
        (New-Object System.Drawing.PointF(0, (32*$s))),
        (New-Object System.Drawing.PointF(0, (240*$s))),
        [System.Drawing.Color]::FromArgb(255, 33, 41, 54),
        [System.Drawing.Color]::FromArgb(255, 21, 26, 34)
    )
    $g.FillPath($bgBrush, $bgPath)

    $borderPen = New-Object System.Drawing.Pen([System.Drawing.Color]::FromArgb(255, 62, 74, 92), [Math]::Max(1.0, 3.5*$s))
    $g.DrawPath($borderPen, $bgPath)

    # Top blue accent stripe inside folder header
    $stripePen = New-Object System.Drawing.Pen([System.Drawing.Color]::FromArgb(220, 59, 130, 246), [Math]::Max(1.0, 4.0*$s))
    $stripePen.StartCap = [System.Drawing.Drawing2D.LineCap]::Round
    $stripePen.EndCap = [System.Drawing.Drawing2D.LineCap]::Round
    $g.DrawLine($stripePen, (48*$s), (46*$s), (208*$s), (46*$s))

    # 3. TechNapa Orange 12-tooth Gear (#ea670c) centered at (128, 138)
    $cx = 128.0 * $s
    $cy = 138.0 * $s
    $rOuter = 84.0 * $s
    $rInner = 69.0 * $s
    [double]$teeth = 12.0
    $gearPts = New-Object System.Collections.Generic.List[System.Drawing.PointF]
    for ([int]$i = 0; $i -lt 12; $i++) {
        [double]$baseDeg = ([double]$i * 30.0) - 90.0
        [double[]]$angles = @(($baseDeg - 9.5), ($baseDeg - 6.0), ($baseDeg + 6.0), ($baseDeg + 9.5))
        [double[]]$radii  = @([double]$rInner,  [double]$rOuter,  [double]$rOuter,  [double]$rInner)
        for ([int]$k = 0; $k -lt 4; $k++) {
            [double]$rad = $angles[$k] * [Math]::PI / 180.0
            [float]$px = $cx + ([Math]::Cos($rad) * $radii[$k])
            [float]$py = $cy + ([Math]::Sin($rad) * $radii[$k])
            $gearPts.Add((New-Object System.Drawing.PointF($px, $py)))
        }
    }
    $gearBrush = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(255, 234, 103, 12))
    $gearPen = New-Object System.Drawing.Pen([System.Drawing.Color]::FromArgb(255, 18, 22, 29), [Math]::Max(1.0, 4.0*$s))
    $gearPen.LineJoin = [System.Drawing.Drawing2D.LineJoin]::Round
    $g.FillPolygon($gearBrush, $gearPts.ToArray())
    $g.DrawPolygon($gearPen, $gearPts.ToArray())

    # 4. Inner Dark Hub Circle with crisp white ring
    $rHub = 56.0 * $s
    $hubBrush = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(255, 26, 32, 42))
    $hubPen = New-Object System.Drawing.Pen([System.Drawing.Color]::FromArgb(255, 255, 255, 255), [Math]::Max(1.0, 4.5*$s))
    $g.FillEllipse($hubBrush, ($cx - $rHub), ($cy - $rHub), ($rHub * 2), ($rHub * 2))
    $g.DrawEllipse($hubPen, ($cx - $rHub), ($cy - $rHub), ($rHub * 2), ($rHub * 2))

    # 5. Isometric 3D STL Mesh Cube inside hub
    $rc = 40.0 * $s
    $dx = $rc * 0.8660254
    $dy = $rc * 0.5
    $pTop    = New-Object System.Drawing.PointF($cx, ($cy - $rc))
    $pRight  = New-Object System.Drawing.PointF(($cx + $dx), ($cy - $dy))
    $pBRight = New-Object System.Drawing.PointF(($cx + $dx), ($cy + $dy))
    $pBottom = New-Object System.Drawing.PointF($cx, ($cy + $rc))
    $pBLeft  = New-Object System.Drawing.PointF(($cx - $dx), ($cy + $dy))
    $pLeft   = New-Object System.Drawing.PointF(($cx - $dx), ($cy - $dy))
    $pCenter = New-Object System.Drawing.PointF($cx, $cy)

    $topFaceBrush   = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(255, 255, 138, 56))
    $leftFaceBrush  = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(255, 234, 103, 12))
    $rightFaceBrush = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(255, 190, 76, 0))

    $g.FillPolygon($topFaceBrush,   @($pTop, $pRight, $pCenter, $pLeft))
    $g.FillPolygon($leftFaceBrush,  @($pLeft, $pCenter, $pBottom, $pBLeft))
    $g.FillPolygon($rightFaceBrush, @($pCenter, $pRight, $pBRight, $pBottom))

    # Subtle STL triangulation diagonals on faces
    if ($size -ge 32) {
        $triPen = New-Object System.Drawing.Pen([System.Drawing.Color]::FromArgb(145, 255, 255, 255), [Math]::Max(1.0, 2.0*$s))
        $g.DrawLine($triPen, $pTop, $pCenter)
        $g.DrawLine($triPen, $pLeft, $pBottom)
        $g.DrawLine($triPen, $pCenter, $pBRight)
        $triPen.Dispose()
    }

    # Main white isometric cube edges
    $edgePen = New-Object System.Drawing.Pen([System.Drawing.Color]::FromArgb(255, 255, 255, 255), [Math]::Max(1.0, 3.8*$s))
    $edgePen.LineJoin = [System.Drawing.Drawing2D.LineJoin]::Round
    $edgePen.StartCap = [System.Drawing.Drawing2D.LineCap]::Round
    $edgePen.EndCap   = [System.Drawing.Drawing2D.LineCap]::Round
    $g.DrawPolygon($edgePen, @($pTop, $pRight, $pBRight, $pBottom, $pBLeft, $pLeft))
    $g.DrawLine($edgePen, $pLeft, $pCenter)
    $g.DrawLine($edgePen, $pRight, $pCenter)
    $g.DrawLine($edgePen, $pBottom, $pCenter)

    $g.Dispose()
    return $bmp
}

# Save required PNG icons
$pngMap = @{
    "32x32.png"      = 32
    "128x128.png"    = 128
    "128x128@2x.png" = 256
    "icon.png"       = 512
}
foreach ($kv in $pngMap.GetEnumerator()) {
    $bmp = New-TnstlBitmap $kv.Value
    $bmp.Save((Join-Path $iconsDir $kv.Key), [System.Drawing.Imaging.ImageFormat]::Png)
    $bmp.Dispose()
}

# Build multi-resolution Windows .ico (16, 32, 48, 64, 128, 256 PNG-encoded frames)
$icoSizes = @(16, 32, 48, 64, 128, 256)
$frames = New-Object System.Collections.Generic.List[byte[]]
foreach ($sz in $icoSizes) {
    $bmp = New-TnstlBitmap $sz
    $ms = New-Object System.IO.MemoryStream
    $bmp.Save($ms, [System.Drawing.Imaging.ImageFormat]::Png)
    $frames.Add($ms.ToArray())
    $ms.Dispose()
    $bmp.Dispose()
}

$icoPath = Join-Path $iconsDir "icon.ico"
$fs = [System.IO.File]::Open($icoPath, [System.IO.FileMode]::Create, [System.IO.FileAccess]::Write)
$bw = New-Object System.IO.BinaryWriter($fs)
$bw.Write([uint16]0) # Reserved
$bw.Write([uint16]1) # Type 1 = ICO
$bw.Write([uint16]$icoSizes.Count)

$offset = 6 + (16 * $icoSizes.Count)
for ($i = 0; $i -lt $icoSizes.Count; $i++) {
    $sz = $icoSizes[$i]
    $bytes = $frames[$i]
    $wByte = if ($sz -ge 256) { [byte]0 } else { [byte]$sz }
    $bw.Write($wByte)
    $bw.Write($wByte)
    $bw.Write([byte]0)
    $bw.Write([byte]0)
    $bw.Write([uint16]1)
    $bw.Write([uint16]32)
    $bw.Write([uint32]$bytes.Length)
    $bw.Write([uint32]$offset)
    $offset += $bytes.Length
}
for ($i = 0; $i -lt $frames.Count; $i++) {
    $bw.Write($frames[$i])
}
$bw.Flush()
$bw.Dispose()
$fs.Dispose()
Write-Output "Generated TNSTL icons successfully in $iconsDir"
