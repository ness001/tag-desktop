param(
    [string]$OutputDir = (Join-Path (Split-Path -Parent $PSScriptRoot) "assets"),
    [ValidateSet("all", "en", "zh")]
    [string]$Language = "all"
)

Add-Type -AssemblyName System.Drawing

function New-RoundedRectPath([float]$x, [float]$y, [float]$w, [float]$h, [float]$r) {
    $path = New-Object System.Drawing.Drawing2D.GraphicsPath
    $d = $r * 2
    $path.AddArc($x, $y, $d, $d, 180, 90)
    $path.AddArc($x + $w - $d, $y, $d, $d, 270, 90)
    $path.AddArc($x + $w - $d, $y + $h - $d, $d, $d, 0, 90)
    $path.AddArc($x, $y + $h - $d, $d, $d, 90, 90)
    $path.CloseFigure()
    return $path
}

function Fill-RoundedRect($g, $brush, [float]$x, [float]$y, [float]$w, [float]$h, [float]$r) {
    $p = New-RoundedRectPath $x $y $w $h $r
    $g.FillPath($brush, $p)
    $p.Dispose()
}

function Draw-RoundedRect($g, $pen, [float]$x, [float]$y, [float]$w, [float]$h, [float]$r) {
    $p = New-RoundedRectPath $x $y $w $h $r
    $g.DrawPath($pen, $p)
    $p.Dispose()
}

function Draw-Badge($g, [float]$x, [float]$y, [float]$size, [System.Drawing.Color]$bg, [string]$label, [string]$fontName = "Segoe UI") {
    $r = $size * 0.22
    $b = New-Object System.Drawing.SolidBrush($bg)
    Fill-RoundedRect $g $b $x $y $size $size $r
    $b.Dispose()
    $borderPen = New-Object System.Drawing.Pen([System.Drawing.Color]::FromArgb(70, 255, 255, 255), 2)
    Draw-RoundedRect $g $borderPen $x $y $size $size $r
    $borderPen.Dispose()
    $fontSize = if ($label.Length -gt 1) { $size * 0.44 } else { $size * 0.56 }
    $font = New-Object System.Drawing.Font($fontName, $fontSize, [System.Drawing.FontStyle]::Bold, [System.Drawing.GraphicsUnit]::Pixel)
    $sf = New-Object System.Drawing.StringFormat
    $sf.Alignment = [System.Drawing.StringAlignment]::Center
    $sf.LineAlignment = [System.Drawing.StringAlignment]::Center
    $rect = [System.Drawing.RectangleF]::new($x, ($y + 1), $size, $size)
    $tb = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::White)
    $g.DrawString($label, $font, $tb, $rect, $sf)
    $tb.Dispose(); $font.Dispose(); $sf.Dispose()
}

function Render-Poster([hashtable]$copy, [string]$outputPath) {
    $W = 1600
    $H = 900
    $fontFamily = $copy.Font
    $bmp = New-Object System.Drawing.Bitmap($W, $H)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
    $g.TextRenderingHint = [System.Drawing.Text.TextRenderingHint]::ClearTypeGridFit
    $g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic

    # 1. Background gradient
    $bgRect = New-Object System.Drawing.Rectangle(0, 0, $W, $H)
    $bgBrush = New-Object System.Drawing.Drawing2D.LinearGradientBrush(
        $bgRect,
        [System.Drawing.Color]::FromArgb(255, 11, 16, 30),
        [System.Drawing.Color]::FromArgb(255, 20, 32, 62),
        35.0
    )
    $g.FillRectangle($bgBrush, $bgRect)
    $bgBrush.Dispose()

    # Ambient glow blobs
    $glowPath1 = New-Object System.Drawing.Drawing2D.GraphicsPath
    $glowPath1.AddEllipse(-150, -150, 750, 750)
    $glow1 = New-Object System.Drawing.Drawing2D.PathGradientBrush($glowPath1)
    $glow1.CenterColor = [System.Drawing.Color]::FromArgb(65, 37, 99, 235)
    $glow1.SurroundColors = @([System.Drawing.Color]::FromArgb(0, 37, 99, 235))
    $g.FillPath($glow1, $glowPath1)
    $glow1.Dispose(); $glowPath1.Dispose()

    $glowPath2 = New-Object System.Drawing.Drawing2D.GraphicsPath
    $glowPath2.AddEllipse(980, 260, 780, 780)
    $glow2 = New-Object System.Drawing.Drawing2D.PathGradientBrush($glowPath2)
    $glow2.CenterColor = [System.Drawing.Color]::FromArgb(55, 124, 58, 237)
    $glow2.SurroundColors = @([System.Drawing.Color]::FromArgb(0, 124, 58, 237))
    $g.FillPath($glow2, $glowPath2)
    $glow2.Dispose(); $glowPath2.Dispose()

    # 2. Left hero column
    Draw-Badge $g 88 92 64 ([System.Drawing.Color]::FromArgb(255, 37, 99, 235)) "T" "Segoe UI"

    $titleFont = New-Object System.Drawing.Font("Segoe UI", 54, [System.Drawing.FontStyle]::Bold, [System.Drawing.GraphicsUnit]::Pixel)
    $whiteBrush = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(255, 248, 250, 252))
    $g.DrawString("Tag Desktop", $titleFont, $whiteBrush, 172, 86)
    $titleFont.Dispose()

    $pillFont = New-Object System.Drawing.Font($fontFamily, 14, [System.Drawing.FontStyle]::Bold, [System.Drawing.GraphicsUnit]::Pixel)
    $pillWidth = [Math]::Ceiling($g.MeasureString($copy.Pill, $pillFont).Width) + 32
    $pillBrush = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(40, 56, 189, 248))
    $pillPen = New-Object System.Drawing.Pen([System.Drawing.Color]::FromArgb(110, 56, 189, 248), 1.5)
    Fill-RoundedRect $g $pillBrush 88 186 $pillWidth 34 17
    Draw-RoundedRect $g $pillPen 88 186 $pillWidth 34 17
    $pillTextBrush = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(255, 125, 211, 252))
    $g.DrawString($copy.Pill, $pillFont, $pillTextBrush, 104, 194)
    $pillBrush.Dispose(); $pillPen.Dispose(); $pillFont.Dispose(); $pillTextBrush.Dispose()

    $headlineFont = New-Object System.Drawing.Font($fontFamily, 36, [System.Drawing.FontStyle]::Bold, [System.Drawing.GraphicsUnit]::Pixel)
    $g.DrawString($copy.Headline, $headlineFont, $whiteBrush, 88, 244)
    $headlineFont.Dispose()

    $subFont = New-Object System.Drawing.Font($fontFamily, 21, [System.Drawing.FontStyle]::Regular, [System.Drawing.GraphicsUnit]::Pixel)
    $mutedBrush = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(255, 148, 163, 184))
    $g.DrawString($copy.Subtitle, $subFont, $mutedBrush, 88, 354)
    $subFont.Dispose()

    # Feature bullets
    $bulletFont = New-Object System.Drawing.Font($fontFamily, 19, [System.Drawing.FontStyle]::Regular, [System.Drawing.GraphicsUnit]::Pixel)
    $fy = 450
    foreach ($f in $copy.Features) {
        $dotBrush = New-Object System.Drawing.SolidBrush($f.Color)
        $g.FillEllipse($dotBrush, 92, $fy + 7, 12, 12)
        $dotBrush.Dispose()
        $g.DrawString($f.Text, $bulletFont, $whiteBrush, 118, $fy)
        $fy += 44
    }
    $bulletFont.Dispose()

    # Badge preview row on bottom left
    $badgeLabelFont = New-Object System.Drawing.Font($fontFamily, 14, [System.Drawing.FontStyle]::Bold, [System.Drawing.GraphicsUnit]::Pixel)
    $g.DrawString($copy.InitialModeLabel, $badgeLabelFont, $mutedBrush, 88, 668)
    $g.DrawString($copy.NumberModeLabel, $badgeLabelFont, $mutedBrush, 354, 668)
    $badgeLabelFont.Dispose()

    $capFont = New-Object System.Drawing.Font($fontFamily, 14, [System.Drawing.FontStyle]::Regular, [System.Drawing.GraphicsUnit]::Pixel)
    $bx = 88
    foreach ($s in $copy.InitialSamples) {
        Draw-Badge $g $bx 700 54 $s.Color $s.Text $fontFamily
        $sf = New-Object System.Drawing.StringFormat
        $sf.Alignment = [System.Drawing.StringAlignment]::Center
        $capRect = [System.Drawing.RectangleF]::new(($bx - 8), 762, 70, 24)
        $g.DrawString($s.Name, $capFont, $mutedBrush, $capRect, $sf)
        $sf.Dispose()
        $bx += 78
    }

    $divPen = New-Object System.Drawing.Pen([System.Drawing.Color]::FromArgb(70, 148, 163, 184), 1.5)
    $g.DrawLine($divPen, 334, 672, 334, 780)
    $divPen.Dispose()

    $bx = 354
    foreach ($s in $copy.NumberSamples) {
        Draw-Badge $g $bx 700 54 $s.Color $s.Text "Segoe UI"
        $sf = New-Object System.Drawing.StringFormat
        $sf.Alignment = [System.Drawing.StringAlignment]::Center
        $capRect = [System.Drawing.RectangleF]::new(($bx - 8), 762, 70, 24)
        $g.DrawString($s.Name, $capFont, $mutedBrush, $capRect, $sf)
        $sf.Dispose()
        $bx += 78
    }
    $capFont.Dispose()

    # 3. Right showcase column: Mock Windows 11 desktop preview frame
    $frameX = 680; $frameY = 76; $frameW = 840; $frameH = 748

    $shadowBrush = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(95, 0, 0, 0))
    Fill-RoundedRect $g $shadowBrush ($frameX + 10) ($frameY + 18) $frameW $frameH 22
    $shadowBrush.Dispose()

    $wallBrush = New-Object System.Drawing.Drawing2D.LinearGradientBrush(
        (New-Object System.Drawing.Rectangle($frameX, $frameY, $frameW, $frameH)),
        [System.Drawing.Color]::FromArgb(255, 24, 38, 74),
        [System.Drawing.Color]::FromArgb(255, 15, 23, 42),
        120.0
    )
    Fill-RoundedRect $g $wallBrush $frameX $frameY $frameW $frameH 20
    $wallBrush.Dispose()

    $framePen = New-Object System.Drawing.Pen([System.Drawing.Color]::FromArgb(90, 148, 163, 184), 2)
    Draw-RoundedRect $g $framePen $frameX $frameY $frameW $frameH 20
    $framePen.Dispose()

    # 3a. "Tag Desktop - Names & Colors" dialog mockup
    $dlgX = $frameX + 36; $dlgY = $frameY + 42; $dlgW = 470; $dlgH = 304
    $dlgShadow = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(100, 0, 0, 0))
    Fill-RoundedRect $g $dlgShadow ($dlgX + 6) ($dlgY + 10) $dlgW $dlgH 12
    $dlgShadow.Dispose()

    $dlgBg = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(255, 243, 244, 246))
    Fill-RoundedRect $g $dlgBg $dlgX $dlgY $dlgW $dlgH 10
    $dlgBg.Dispose()

    $titleBarBg = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(255, 255, 255, 255))
    Fill-RoundedRect $g $titleBarBg $dlgX $dlgY $dlgW 38 10
    $g.FillRectangle($titleBarBg, $dlgX, $dlgY + 20, $dlgW, 18)
    $titleBarBg.Dispose()

    Draw-Badge $g ($dlgX + 12) ($dlgY + 9) 20 ([System.Drawing.Color]::FromArgb(255, 37, 99, 235)) "T" "Segoe UI"

    $dlgTitleFont = New-Object System.Drawing.Font($fontFamily, 13, [System.Drawing.FontStyle]::Regular, [System.Drawing.GraphicsUnit]::Pixel)
    $darkText = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(255, 17, 24, 39))
    $g.DrawString($copy.DialogTitle, $dlgTitleFont, $darkText, $dlgX + 38, $dlgY + 10)
    $closeFont = New-Object System.Drawing.Font("Segoe UI", 16, [System.Drawing.FontStyle]::Regular, [System.Drawing.GraphicsUnit]::Pixel)
    $g.DrawString("x", $closeFont, $darkText, $dlgX + $dlgW - 26, $dlgY + 7)
    $closeFont.Dispose()

    $hdrFont = New-Object System.Drawing.Font($fontFamily, 12, [System.Drawing.FontStyle]::Bold, [System.Drawing.GraphicsUnit]::Pixel)
    $hdrBrush = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(255, 75, 85, 99))
    $g.DrawString($copy.ColDesktop, $hdrFont, $hdrBrush, $dlgX + 18, $dlgY + 50)
    $g.DrawString($copy.ColName, $hdrFont, $hdrBrush, $dlgX + 104, $dlgY + 50)
    $g.DrawString($copy.ColColor, $hdrFont, $hdrBrush, $dlgX + 278, $dlgY + 50)
    $hdrFont.Dispose(); $hdrBrush.Dispose()

    $ry = $dlgY + 78
    $inputBg = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::White)
    $inputPen = New-Object System.Drawing.Pen([System.Drawing.Color]::FromArgb(255, 203, 213, 225), 1)
    $btnBg = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(255, 229, 231, 235))
    $btnPen = New-Object System.Drawing.Pen([System.Drawing.Color]::FromArgb(255, 156, 163, 175), 1)

    foreach ($row in $copy.Rows) {
        $g.DrawString($row.Id, $dlgTitleFont, $darkText, $dlgX + 18, $ry + 4)
        $g.FillRectangle($inputBg, $dlgX + 104, $ry, 162, 26)
        $g.DrawRectangle($inputPen, $dlgX + 104, $ry, 162, 26)
        $g.DrawString($row.Name, $dlgTitleFont, $darkText, $dlgX + 111, $ry + 4)
        $sw = New-Object System.Drawing.SolidBrush($row.Col)
        $g.FillRectangle($sw, $dlgX + 276, $ry, 26, 26)
        $g.DrawRectangle($btnPen, $dlgX + 276, $ry, 26, 26)
        $sw.Dispose()
        $g.FillRectangle($inputBg, $dlgX + 308, $ry, 78, 26)
        $g.DrawRectangle($inputPen, $dlgX + 308, $ry, 78, 26)
        $g.DrawString($row.Hex, $dlgTitleFont, $darkText, $dlgX + 314, $ry + 4)
        Fill-RoundedRect $g $btnBg ($dlgX + 394) $ry 58 26 4
        Draw-RoundedRect $g $btnPen ($dlgX + 394) $ry 58 26 4
        $sfBtn = New-Object System.Drawing.StringFormat
        $sfBtn.Alignment = [System.Drawing.StringAlignment]::Center
        $sfBtn.LineAlignment = [System.Drawing.StringAlignment]::Center
        $g.DrawString($copy.BtnPick, $dlgTitleFont, $darkText, [System.Drawing.RectangleF]::new($dlgX + 394, $ry, 58, 26), $sfBtn)
        $sfBtn.Dispose()
        $ry += 38
    }

    $sfAction = New-Object System.Drawing.StringFormat
    $sfAction.Alignment = [System.Drawing.StringAlignment]::Center
    $sfAction.LineAlignment = [System.Drawing.StringAlignment]::Center
    $saveBg = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(255, 37, 99, 235))
    Fill-RoundedRect $g $saveBg ($dlgX + 286) ($dlgY + $dlgH - 44) 80 28 5
    $g.DrawString($copy.BtnSave, $dlgTitleFont, $whiteBrush, [System.Drawing.RectangleF]::new($dlgX + 286, $dlgY + $dlgH - 44, 80, 28), $sfAction)
    Fill-RoundedRect $g $btnBg ($dlgX + 374) ($dlgY + $dlgH - 44) 80 28 5
    Draw-RoundedRect $g $btnPen ($dlgX + 374) ($dlgY + $dlgH - 44) 80 28 5
    $g.DrawString($copy.BtnCancel, $dlgTitleFont, $darkText, [System.Drawing.RectangleF]::new($dlgX + 374, $dlgY + $dlgH - 44, 80, 28), $sfAction)
    $sfAction.Dispose()
    $saveBg.Dispose(); $inputBg.Dispose(); $inputPen.Dispose(); $btnBg.Dispose(); $btnPen.Dispose()

    $dlgPen = New-Object System.Drawing.Pen([System.Drawing.Color]::FromArgb(180, 148, 163, 184), 1)
    Draw-RoundedRect $g $dlgPen $dlgX $dlgY $dlgW $dlgH 10
    $dlgPen.Dispose(); $dlgTitleFont.Dispose(); $darkText.Dispose()

    # 3b. Tray Context Menu mockup
    $menuX = $frameX + 544; $menuY = $frameY + 216; $menuW = 264; $menuH = 382
    $menuShadow = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(110, 0, 0, 0))
    Fill-RoundedRect $g $menuShadow ($menuX + 6) ($menuY + 10) $menuW $menuH 12
    $menuShadow.Dispose()

    $menuBg = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(245, 32, 34, 42))
    Fill-RoundedRect $g $menuBg $menuX $menuY $menuW $menuH 10
    $menuBg.Dispose()
    $menuPen = New-Object System.Drawing.Pen([System.Drawing.Color]::FromArgb(255, 63, 68, 82), 1.2)
    Draw-RoundedRect $g $menuPen $menuX $menuY $menuW $menuH 10
    $menuPen.Dispose()

    $menuFont = New-Object System.Drawing.Font($fontFamily, 14, [System.Drawing.FontStyle]::Regular, [System.Drawing.GraphicsUnit]::Pixel)
    $my = $menuY + 10
    $sepPen = New-Object System.Drawing.Pen([System.Drawing.Color]::FromArgb(255, 63, 68, 82), 1)
    $hiliteBg = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(255, 48, 56, 74))
    $checkBrush = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(255, 96, 165, 250))

    foreach ($mi in $copy.MenuItems) {
        if ($mi.Type -eq "sep") {
            $g.DrawLine($sepPen, $menuX + 12, $my + 5, $menuX + $menuW - 12, $my + 5)
            $my += 11
            continue
        }
        if ($mi.Type -eq "radio" -and $mi.Active) {
            Fill-RoundedRect $g $hiliteBg ($menuX + 6) ($my - 1) ($menuW - 12) 26 5
            $g.FillEllipse($checkBrush, $menuX + 16, $my + 8, 7, 7)
        }
        if ($mi.Type -eq "check" -and $mi.Checked) {
            $g.DrawString([string][char]0x2713, $menuFont, $checkBrush, $menuX + 13, $my + 1)
        }
        $g.DrawString($mi.Text, $menuFont, $whiteBrush, $menuX + 34, $my + 2)
        if ($mi.Type -eq "sub") {
            $g.DrawString(">", $menuFont, $mutedBrush, $menuX + $menuW - 22, $my + 1)
        }
        $my += 27
    }
    $sepPen.Dispose(); $hiliteBg.Dispose(); $checkBrush.Dispose(); $menuFont.Dispose()

    # 3c. Corner Overlay Pill
    $ovX = $frameX + 36; $ovY = $frameY + 602; $ovW = 360; $ovH = 68
    $ovShadow = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(115, 0, 0, 0))
    Fill-RoundedRect $g $ovShadow ($ovX + 4) ($ovY + 8) $ovW $ovH 12
    $ovShadow.Dispose()

    $ovBg = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(245, 30, 30, 36))
    Fill-RoundedRect $g $ovBg $ovX $ovY $ovW $ovH 11
    $ovBg.Dispose()
    $ovPen = New-Object System.Drawing.Pen([System.Drawing.Color]::FromArgb(255, 60, 50, 50), 1.5)
    Draw-RoundedRect $g $ovPen $ovX $ovY $ovW $ovH 11
    $ovPen.Dispose()

    $ovDot = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(255, 37, 99, 235))
    $g.FillEllipse($ovDot, $ovX + 18, $ovY + 27, 14, 14)
    $ovDot.Dispose()

    $ovFont = New-Object System.Drawing.Font($fontFamily, 24, [System.Drawing.FontStyle]::Bold, [System.Drawing.GraphicsUnit]::Pixel)
    $g.DrawString($copy.OverlayName, $ovFont, $whiteBrush, $ovX + 46, $ovY + 17)
    $ovFont.Dispose()

    $tagFont = New-Object System.Drawing.Font($fontFamily, 12, [System.Drawing.FontStyle]::Bold, [System.Drawing.GraphicsUnit]::Pixel)
    $tagBrush = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(255, 147, 197, 253))
    $g.DrawString($copy.OverlayTag, $tagFont, $tagBrush, $ovX + 4, $ovY - 22)
    $tagFont.Dispose(); $tagBrush.Dispose()

    # 3d. Mock Windows 11 Taskbar
    $tbY = $frameY + $frameH - 54
    $tbBg = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(235, 18, 22, 34))
    $g.FillRectangle($tbBg, $frameX + 1, $tbY, $frameW - 2, 53)
    $tbBg.Dispose()
    $tbTopPen = New-Object System.Drawing.Pen([System.Drawing.Color]::FromArgb(90, 148, 163, 184), 1)
    $g.DrawLine($tbTopPen, $frameX + 1, $tbY, $frameX + $frameW - 1, $tbY)
    $tbTopPen.Dispose()

    $startBrush = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(255, 56, 189, 248))
    $sx = $frameX + 365; $sy = $tbY + 15
    $g.FillRectangle($startBrush, $sx, $sy, 10, 10)
    $g.FillRectangle($startBrush, $sx + 12, $sy, 10, 10)
    $g.FillRectangle($startBrush, $sx, $sy + 12, 10, 10)
    $g.FillRectangle($startBrush, $sx + 12, $sy + 12, 10, 10)
    $startBrush.Dispose()

    $appIconBrush = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(140, 148, 163, 184))
    Fill-RoundedRect $g $appIconBrush ($sx + 42) ($sy - 1) 24 24 5
    Fill-RoundedRect $g $appIconBrush ($sx + 78) ($sy - 1) 24 24 5
    $appIconBrush.Dispose()

    $trayBadgeX = $frameX + $frameW - 178
    $trayGlow = New-Object System.Drawing.Pen([System.Drawing.Color]::FromArgb(200, 96, 165, 250), 2)
    Draw-RoundedRect $g $trayGlow ($trayBadgeX - 5) ($tbY + 8) 36 36 8
    $trayGlow.Dispose()
    Draw-Badge $g $trayBadgeX ($tbY + 13) 26 ([System.Drawing.Color]::FromArgb(255, 37, 99, 235)) $copy.TrayBadgeText $fontFamily

    $clockFont = New-Object System.Drawing.Font("Segoe UI", 12, [System.Drawing.FontStyle]::Regular, [System.Drawing.GraphicsUnit]::Pixel)
    $g.DrawString("10:42 AM", $clockFont, $whiteBrush, $frameX + $frameW - 96, $tbY + 11)
    $g.DrawString("12/16/2026", $clockFont, $mutedBrush, $frameX + $frameW - 102, $tbY + 28)
    $clockFont.Dispose()

    $whiteBrush.Dispose()
    $mutedBrush.Dispose()
    $g.Dispose()

    $outDir = Split-Path -Parent $outputPath
    if ($outDir -and !(Test-Path $outDir)) {
        New-Item -ItemType Directory -Path $outDir | Out-Null
    }
    $bmp.Save($outputPath, [System.Drawing.Imaging.ImageFormat]::Png)
    $bmp.Dispose()
    Write-Output "Saved $outputPath"
}

$enCopy = @{
    Font = "Segoe UI"
    Pill = "NATIVE WINDOWS 10 / 11 TRAY APP"
    Headline = "Always know which`r`nvirtual desktop you're on."
    Subtitle = "Name and color-code Windows virtual desktops`r`nwith a crisp tray badge and corner overlay."
    Features = @(
        @{ Color = [System.Drawing.Color]::FromArgb(255, 37, 99, 235); Text = "Color-coded tray badge (number or initial)" },
        @{ Color = [System.Drawing.Color]::FromArgb(255, 5, 150, 105); Text = "Corner overlay on switch - or pinned on" },
        @{ Color = [System.Drawing.Color]::FromArgb(255, 217, 119, 6); Text = "Instant direct switching & batch rename dialog" },
        @{ Color = [System.Drawing.Color]::FromArgb(255, 124, 58, 237); Text = "~920 KB native Rust binary, instant startup" }
    )
    InitialModeLabel = "NAME INITIAL MODE"
    NumberModeLabel = "DESKTOP NUMBER MODE"
    InitialSamples = @(
        @{ Color = [System.Drawing.Color]::FromArgb(255, 37, 99, 235); Text = "W"; Name = "Work" },
        @{ Color = [System.Drawing.Color]::FromArgb(255, 5, 150, 105); Text = "C"; Name = "Code" },
        @{ Color = [System.Drawing.Color]::FromArgb(255, 217, 119, 6); Text = "D"; Name = "Docs" }
    )
    NumberSamples = @(
        @{ Color = [System.Drawing.Color]::FromArgb(255, 37, 99, 235); Text = "1"; Name = "Work" },
        @{ Color = [System.Drawing.Color]::FromArgb(255, 225, 29, 72); Text = "2"; Name = "Music" },
        @{ Color = [System.Drawing.Color]::FromArgb(255, 124, 58, 237); Text = "3"; Name = "Design" }
    )
    DialogTitle = "Tag Desktop - Names & Colors"
    ColDesktop = "Desktop"
    ColName = "Name"
    ColColor = "Color"
    BtnPick = "Pick..."
    BtnSave = "Save"
    BtnCancel = "Cancel"
    Rows = @(
        @{ Id = "Desktop 1"; Name = "Work"; Hex = "#2563EB"; Col = [System.Drawing.Color]::FromArgb(255, 37, 99, 235) },
        @{ Id = "Desktop 2"; Name = "Code"; Hex = "#059669"; Col = [System.Drawing.Color]::FromArgb(255, 5, 150, 105) },
        @{ Id = "Desktop 3"; Name = "Docs"; Hex = "#D97706"; Col = [System.Drawing.Color]::FromArgb(255, 217, 119, 6) },
        @{ Id = "Desktop 4"; Name = "Music"; Hex = "#E11D48"; Col = [System.Drawing.Color]::FromArgb(255, 225, 29, 72) }
    )
    MenuItems = @(
        @{ Type = "radio"; Active = $true;  Text = "Work" },
        @{ Type = "radio"; Active = $false; Text = "Code" },
        @{ Type = "radio"; Active = $false; Text = "Docs" },
        @{ Type = "radio"; Active = $false; Text = "Music" },
        @{ Type = "sep" },
        @{ Type = "item";  Text = "Edit Desktop Names & Colors..." },
        @{ Type = "check"; Checked = $true; Text = "Pin Overlay" },
        @{ Type = "sub";   Text = "Overlay Position" },
        @{ Type = "sub";   Text = "Badge Mode" },
        @{ Type = "sep" },
        @{ Type = "check"; Checked = $true; Text = "Start with Windows" },
        @{ Type = "item";  Text = "Open Config File" },
        @{ Type = "sep" },
        @{ Type = "item";  Text = "Exit" }
    )
    OverlayName = "Work"
    OverlayTag = "CORNER OVERLAY"
    TrayBadgeText = "W"
}

$zhCopy = @{
    Font = "Microsoft YaHei UI"
    Pill = "原生 WINDOWS 10 / 11 托盘应用"
    Headline = "一眼看清当前虚拟桌面"
    Subtitle = "为 Windows 虚拟桌面自定义名称与颜色，`r`n搭配清晰托盘徽章与角落悬浮提示。"
    Features = @(
        @{ Color = [System.Drawing.Color]::FromArgb(255, 37, 99, 235); Text = "彩色托盘徽章（支持桌面编号或首字符）" },
        @{ Color = [System.Drawing.Color]::FromArgb(255, 5, 150, 105); Text = "切换时角落悬浮提示，也支持常驻显示" },
        @{ Color = [System.Drawing.Color]::FromArgb(255, 217, 119, 6); Text = "一键直达切换桌面 & 批量编辑名称颜色" },
        @{ Color = [System.Drawing.Color]::FromArgb(255, 124, 58, 237); Text = "约 920 KB 原生 Rust 单文件，秒开低占用" }
    )
    InitialModeLabel = "名称首字符模式"
    NumberModeLabel = "桌面编号模式"
    InitialSamples = @(
        @{ Color = [System.Drawing.Color]::FromArgb(255, 37, 99, 235); Text = "工"; Name = "工作" },
        @{ Color = [System.Drawing.Color]::FromArgb(255, 5, 150, 105); Text = "码"; Name = "代码" },
        @{ Color = [System.Drawing.Color]::FromArgb(255, 217, 119, 6); Text = "文"; Name = "文档" }
    )
    NumberSamples = @(
        @{ Color = [System.Drawing.Color]::FromArgb(255, 37, 99, 235); Text = "1"; Name = "工作" },
        @{ Color = [System.Drawing.Color]::FromArgb(255, 225, 29, 72); Text = "2"; Name = "音乐" },
        @{ Color = [System.Drawing.Color]::FromArgb(255, 124, 58, 237); Text = "3"; Name = "设计" }
    )
    DialogTitle = "Tag Desktop - 名称与颜色"
    ColDesktop = "桌面"
    ColName = "名称"
    ColColor = "颜色"
    BtnPick = "选择..."
    BtnSave = "保存"
    BtnCancel = "取消"
    Rows = @(
        @{ Id = "桌面 1"; Name = "工作"; Hex = "#2563EB"; Col = [System.Drawing.Color]::FromArgb(255, 37, 99, 235) },
        @{ Id = "桌面 2"; Name = "代码"; Hex = "#059669"; Col = [System.Drawing.Color]::FromArgb(255, 5, 150, 105) },
        @{ Id = "桌面 3"; Name = "文档"; Hex = "#D97706"; Col = [System.Drawing.Color]::FromArgb(255, 217, 119, 6) },
        @{ Id = "桌面 4"; Name = "音乐"; Hex = "#E11D48"; Col = [System.Drawing.Color]::FromArgb(255, 225, 29, 72) }
    )
    MenuItems = @(
        @{ Type = "radio"; Active = $true;  Text = "工作" },
        @{ Type = "radio"; Active = $false; Text = "代码" },
        @{ Type = "radio"; Active = $false; Text = "文档" },
        @{ Type = "radio"; Active = $false; Text = "音乐" },
        @{ Type = "sep" },
        @{ Type = "item";  Text = "编辑桌面名称与颜色..." },
        @{ Type = "check"; Checked = $true; Text = "固定悬浮提示" },
        @{ Type = "sub";   Text = "悬浮提示位置" },
        @{ Type = "sub";   Text = "图标模式" },
        @{ Type = "sep" },
        @{ Type = "check"; Checked = $true; Text = "开机自启动" },
        @{ Type = "item";  Text = "打开配置文件" },
        @{ Type = "sep" },
        @{ Type = "item";  Text = "退出" }
    )
    OverlayName = "工作"
    OverlayTag = "角落悬浮提示"
    TrayBadgeText = "工"
}

if ($Language -eq "all" -or $Language -eq "en") {
    Render-Poster $enCopy (Join-Path $OutputDir "poster_en.png")
}
if ($Language -eq "all" -or $Language -eq "zh") {
    Render-Poster $zhCopy (Join-Path $OutputDir "poster_zh.png")
}
