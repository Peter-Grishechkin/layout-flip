// Draws the app icon (AppIcon.icns) and the menu bar template (menubar.pdf): the F key of a Russian keyboard, F and А.
// Run from the assets folder: swift icon.swift
import AppKit
CTFontManagerRegisterFontsForURL(URL(fileURLWithPath: "Golos-Bold.ttf") as CFURL, .process, nil)
let font = { (s: CGFloat) in NSFont(name: "GolosText-Bold", size: s) ?? NSFont(name: "Golos Text Bold", size: s) ?? .boldSystemFont(ofSize: s) }
let rgb = { (h: Int) in NSColor(srgbRed: CGFloat(h >> 16 & 255) / 255, green: CGFloat(h >> 8 & 255) / 255, blue: CGFloat(h & 255) / 255, alpha: 1) }
func fill(_ r: NSRect, _ radius: CGFloat, _ c: NSColor) { c.setFill(); NSBezierPath(roundedRect: r, xRadius: radius, yRadius: radius).fill() }
func letter(_ s: String, _ size: CGFloat, _ c: NSColor, left: CGFloat? = nil, right: CGFloat? = nil, base: CGFloat) {
  let a = NSAttributedString(string: s, attributes: [.font: font(size), .foregroundColor: c]), l = CTLineCreateWithAttributedString(a), b = CTLineGetBoundsWithOptions(l, .useGlyphPathBounds)
  let g = NSGraphicsContext.current!.cgContext; g.textPosition = CGPoint(x: left.map { $0 - b.minX } ?? right! - b.maxX, y: base); CTLineDraw(l, g)
}
func icon() { // 1024 grid, y up
  fill(NSRect(x: 100, y: 100, width: 824, height: 824), 186, rgb(0xD8370F))
  fill(NSRect(x: 262, y: 222, width: 500, height: 520), 92, rgb(0x9E2408))
  fill(NSRect(x: 262, y: 262, width: 500, height: 520), 92, rgb(0xC9CBCF))
  fill(NSRect(x: 290, y: 330, width: 444, height: 436), 70, rgb(0xFFFFFF))
  letter("F", 236, rgb(0x16171A), left: 342, base: 550)
  letter("А", 236, rgb(0xD8370F), right: 688, base: 378)
}
let set = "AppIcon.iconset"; try? FileManager.default.createDirectory(atPath: set, withIntermediateDirectories: true)
for (n, px) in [("16x16", 16), ("16x16@2x", 32), ("32x32", 32), ("32x32@2x", 64), ("128x128", 128), ("128x128@2x", 256), ("256x256", 256), ("256x256@2x", 512), ("512x512", 512), ("512x512@2x", 1024)] {
  let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: px, pixelsHigh: px, bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
  NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep); NSGraphicsContext.current!.cgContext.scaleBy(x: CGFloat(px) / 1024, y: CGFloat(px) / 1024); icon()
  try! rep.representation(using: .png, properties: [:])!.write(to: URL(fileURLWithPath: "\(set)/icon_\(n).png"))
}
let t = Process(); t.launchPath = "/usr/bin/iconutil"; t.arguments = ["-c", "icns", set, "-o", "AppIcon.icns"]; t.launch(); t.waitUntilExit(); try? FileManager.default.removeItem(atPath: set)
var box = CGRect(x: 0, y: 0, width: 20, height: 18)
let pdf = CGContext(URL(fileURLWithPath: "menubar.pdf") as CFURL, mediaBox: &box, nil)!
pdf.beginPDFPage(nil); NSGraphicsContext.current = NSGraphicsContext(cgContext: pdf, flipped: false)
NSColor.black.setStroke(); let key = NSBezierPath(roundedRect: NSRect(x: 1.75, y: 1.75, width: 16.5, height: 14.5), xRadius: 3.6, yRadius: 3.6); key.lineWidth = 1.5; key.stroke()
letter("F", 8.4, .black, left: 4.9, base: 7.6); letter("А", 8.4, .black, right: 15.4, base: 4.4)
pdf.endPDFPage(); pdf.closePDF()
