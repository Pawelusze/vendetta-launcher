import AppKit
import CoreGraphics
import Foundation
import ImageIO
import UniformTypeIdentifiers

let widthPt: CGFloat = 660
let heightPt: CGFloat = 400
let scale: CGFloat = 2
let widthPx = Int(widthPt * scale)
let heightPx = Int(heightPt * scale)

let colorSpace = CGColorSpace(name: CGColorSpace.sRGB)!
guard let ctx = CGContext(
  data: nil,
  width: widthPx,
  height: heightPx,
  bitsPerComponent: 8,
  bytesPerRow: 0,
  space: colorSpace,
  bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
) else {
  fatalError("Could not create graphics context")
}

// Flip coordinate system to top-left origin in logical points (660x400)
ctx.scaleBy(x: scale, y: scale)
ctx.translateBy(x: 0, y: heightPt)
ctx.scaleBy(x: 1, y: -1)
ctx.setAllowsAntialiasing(true)
ctx.setShouldAntialias(true)

func rgba(_ r: CGFloat, _ g: CGFloat, _ b: CGFloat, _ a: CGFloat) -> CGColor {
  CGColor(colorSpace: colorSpace, components: [r, g, b, a])!
}

// 1. Deep obsidian base background (#060608 -> #000000)
ctx.setFillColor(rgba(0.02, 0.02, 0.025, 1.0))
ctx.fill(CGRect(x: 0, y: 0, width: widthPt, height: heightPt))

// Subtle top-center ambient light (matches Setup.svelte)
if let glow = CGGradient(
  colorsSpace: colorSpace,
  colors: [rgba(1, 1, 1, 0.055), rgba(1, 1, 1, 0.015), rgba(1, 1, 1, 0.0)] as CFArray,
  locations: [0.0, 0.45, 1.0]
) {
  ctx.drawRadialGradient(
    glow,
    startCenter: CGPoint(x: widthPt / 2, y: -20),
    startRadius: 10,
    endCenter: CGPoint(x: widthPt / 2, y: 120),
    endRadius: 340,
    options: [.drawsAfterEndLocation]
  )
}

// 2. Subtle dot matrix in the center band (barely visible texture, fades smoothly)
let step: CGFloat = 20
for gx in stride(from: step, to: widthPt, by: step) {
  for gy in stride(from: step, to: heightPt, by: step) {
    let dx = (gx - widthPt / 2) / (widthPt * 0.46)
    let dy = (gy - heightPt * 0.48) / (heightPt * 0.42)
    let dist = sqrt(dx * dx + dy * dy)
    if dist < 1.0 {
      let alpha = pow(1.0 - dist, 1.8) * 0.075
      ctx.setFillColor(rgba(1, 1, 1, alpha))
      ctx.fillEllipse(in: CGRect(x: gx - 0.85, y: gy - 0.85, width: 1.7, height: 1.7))
    }
  }
}

// 3. Top brand header: the chrome V mark (scripts/logo/mark-1024.png) + "Vendetta" wordmark
func drawMark(origin: CGPoint, size: CGFloat) {
  let url = URL(fileURLWithPath: "scripts/logo/mark-1024.png")
  guard let source = CGImageSourceCreateWithURL(url as CFURL, nil),
        let image = CGImageSourceCreateImageAtIndex(source, 0, nil) else {
    fatalError("Could not load scripts/logo/mark-1024.png")
  }
  ctx.saveGState()
  ctx.translateBy(x: origin.x, y: origin.y + size)
  ctx.scaleBy(x: 1, y: -1)
  ctx.interpolationQuality = .high
  ctx.draw(image, in: CGRect(x: 0, y: 0, width: size, height: size))
  ctx.restoreGState()
}

// Draw text using NSAttributedString in flipped context
func drawText(_ string: String, font: NSFont, color: NSColor, kern: CGFloat, centerX: CGFloat, y: CGFloat) -> CGSize {
  let attrs: [NSAttributedString.Key: Any] = [
    .font: font,
    .foregroundColor: color,
    .kern: kern,
  ]
  let attributed = NSAttributedString(string: string, attributes: attrs)
  let size = attributed.size()
  NSGraphicsContext.saveGraphicsState()
  let nsCtx = NSGraphicsContext(cgContext: ctx, flipped: true)
  NSGraphicsContext.current = nsCtx
  attributed.draw(at: NSPoint(x: centerX - size.width / 2, y: y - size.height / 2))
  NSGraphicsContext.restoreGraphicsState()
  return size
}

let titleFont = NSFont.systemFont(ofSize: 17, weight: .semibold)
let titleAttr = NSAttributedString(
  string: "Vendetta",
  attributes: [.font: titleFont, .kern: -0.3]
)
let titleWidth = titleAttr.size().width
let iconSize: CGFloat = 34
let headerGap: CGFloat = 4
let totalHeaderWidth = iconSize + headerGap + titleWidth
let headerStartX = (widthPt - totalHeaderWidth) / 2
let headerY: CGFloat = 46

drawMark(origin: CGPoint(x: headerStartX, y: headerY - iconSize / 2), size: iconSize)
_ = drawText(
  "Vendetta",
  font: titleFont,
  color: NSColor(srgbRed: 0.96, green: 0.96, blue: 0.97, alpha: 0.95),
  kern: -0.3,
  centerX: headerStartX + iconSize + headerGap + titleWidth / 2,
  y: headerY
)

// 4. Subtle drop-target squircle behind Applications icon (480, 180)
let iconY: CGFloat = 180
let dropSize: CGFloat = 140
let dropRect = CGRect(x: 480 - dropSize / 2, y: iconY - dropSize / 2, width: dropSize, height: dropSize)
let dropPath = CGPath(roundedRect: dropRect, cornerWidth: 30, cornerHeight: 30, transform: nil)
ctx.saveGState()
ctx.addPath(dropPath)
ctx.setFillColor(rgba(1, 1, 1, 0.022))
ctx.fillPath()
ctx.addPath(dropPath)
ctx.setStrokeColor(rgba(1, 1, 1, 0.14))
ctx.setLineWidth(1.25)
ctx.setLineDash(phase: 0, lengths: [5, 5])
ctx.strokePath()
ctx.restoreGState()

// 5. Center pill arrow connector between the app (180, 195) and Applications (480, 195)
let midX: CGFloat = 330
let pillW: CGFloat = 54
let pillH: CGFloat = 34
let pillRect = CGRect(x: midX - pillW / 2, y: iconY - pillH / 2, width: pillW, height: pillH)
let pillPath = CGPath(roundedRect: pillRect, cornerWidth: pillH / 2, cornerHeight: pillH / 2, transform: nil)

// Flanking subtle guide lines
ctx.saveGState()
ctx.setStrokeColor(rgba(1, 1, 1, 0.12))
ctx.setLineWidth(1.0)
ctx.setLineDash(phase: 0, lengths: [3, 4])
ctx.move(to: CGPoint(x: 266, y: iconY))
ctx.addLine(to: CGPoint(x: midX - pillW / 2 - 8, y: iconY))
ctx.move(to: CGPoint(x: midX + pillW / 2 + 8, y: iconY))
ctx.addLine(to: CGPoint(x: 394, y: iconY))
ctx.strokePath()
ctx.restoreGState()

// Pill surface (--pill / --pill-edge)
ctx.saveGState()
ctx.addPath(pillPath)
ctx.setFillColor(rgba(1, 1, 1, 0.065))
ctx.fillPath()
ctx.addPath(pillPath)
ctx.setStrokeColor(rgba(1, 1, 1, 0.14))
ctx.setLineWidth(0.75)
ctx.strokePath()

// Crisp vector right arrow inside pill
ctx.setStrokeColor(rgba(0.96, 0.96, 0.97, 0.85))
ctx.setLineWidth(1.8)
ctx.setLineCap(.round)
ctx.setLineJoin(.round)
ctx.move(to: CGPoint(x: midX - 8, y: iconY))
ctx.addLine(to: CGPoint(x: midX + 8, y: iconY))
ctx.move(to: CGPoint(x: midX + 2.5, y: iconY - 5.5))
ctx.addLine(to: CGPoint(x: midX + 8.5, y: iconY))
ctx.addLine(to: CGPoint(x: midX + 2.5, y: iconY + 5.5))
ctx.strokePath()
ctx.restoreGState()

// Export as 144 DPI Retina PNG
guard let cgImage = ctx.makeImage() else {
  fatalError("Could not create CGImage")
}

let outputPath = CommandLine.arguments.count > 1
  ? CommandLine.arguments[1]
  : "src-tauri/icons/dmg-background.png"
let url = URL(fileURLWithPath: outputPath)
guard let dest = CGImageDestinationCreateWithURL(url as CFURL, UTType.png.identifier as CFString, 1, nil) else {
  fatalError("Could not create PNG destination")
}

let props: [CFString: Any] = [
  kCGImagePropertyDPIWidth: 144,
  kCGImagePropertyDPIHeight: 144,
]
CGImageDestinationAddImage(dest, cgImage, props as CFDictionary)
guard CGImageDestinationFinalize(dest) else {
  fatalError("Failed to write PNG")
}
print("Generated \(outputPath) (\(widthPx)x\(heightPx) @ 144 DPI)")
