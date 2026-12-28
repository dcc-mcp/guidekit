// Native sink for the NDJSON emitted by "guidekit stream".
// Build and run on macOS. No web view, input hook or target application API.
import AppKit
import CoreGraphics
import Foundation

struct Sample: Decodable {
    let x, y: CGFloat
}

struct Clip: Decodable {
    let x, y, width, height: CGFloat
}

struct Surface: Decodable {
    let clip: Clip
}

struct Sweep: Decodable {
    let from, to: Sample
    let width: CGFloat
    let color: String
}

struct Delta: Decodable {
    let strokes: [Sweep]?
    let status: String
    let op, color: String?
    let seq: UInt64?
    let surface: Surface?
    let points: [Sample]?
    let width: CGFloat?
    let text: String?
    let font_size: CGFloat?
    let position: Sample?
    let cubics: [[Sample]]?
}

enum Failure: Error { case invalidDisplay, invalidDelta, allocation }

final class InkView: NSView {
    var bitmap: CGContext?
    override var isOpaque: Bool { false }

    override func draw(_ dirtyRect: NSRect) {
        guard let target = NSGraphicsContext.current?.cgContext else { return }
        target.clear(dirtyRect)
        if let image = bitmap?.makeImage() {
            target.draw(image, in: bounds)
        }
    }
}

@MainActor
final class Overlay {
    private var panel: NSPanel?
    private var view: InkView?
    private var checkpoint: CGImage?
    private var origin = CGPoint.zero
    private var ratio: CGFloat = 1
    private var last: UInt64 = 0
    private var active = false
    private var committed = 0

    private func open(_ clip: Clip) throws {
        guard panel == nil, let screen = NSScreen.screens.first else { throw Failure.invalidDisplay }
        let frame = screen.frame
        ratio = screen.backingScaleFactor
        // The stream's Y axis points down. AppKit and the bitmap use +Y up.
        let x0 = ceil(clip.x * ratio), y0 = ceil(clip.y * ratio)
        let x1 = floor((clip.x + clip.width) * ratio)
        let y1 = floor((clip.y + clip.height) * ratio)
        let w = x1-x0, h = y1-y0
        guard x0 >= 0, y0 >= 0, w >= 1, h >= 1, w*h <= 16777216,
              x1 <= frame.width*ratio, y1 <= frame.height*ratio else { throw Failure.invalidDisplay }
        origin = CGPoint(x: x0, y: y1)
        let rect = CGRect(x: frame.minX+x0/ratio, y: frame.maxY-y1/ratio, width: w/ratio, height: h/ratio)
        guard let bitmap = CGContext(data: nil, width: Int(w), height: Int(h), bitsPerComponent: 8,
            bytesPerRow: 0, space: CGColorSpaceCreateDeviceRGB(),
            bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else { throw Failure.allocation }
        bitmap.clear(CGRect(x: 0, y: 0, width: w, height: h))
        bitmap.setLineCap(.round)
        bitmap.setLineJoin(.round)
        let v = InkView(frame: NSRect(origin: .zero, size: rect.size))
        v.bitmap = bitmap
        let p = NSPanel(contentRect: rect, styleMask: [.borderless, .nonactivatingPanel],
                        backing: .buffered, defer: false)
        p.isReleasedWhenClosed = false
        p.isOpaque = false
        p.backgroundColor = .clear
        p.hasShadow = false
        p.hidesOnDeactivate = false
        p.ignoresMouseEvents = true
        p.level = .floating
        p.contentView = v
        view = v
        panel = p
    }

    private func pixel(_ p: Sample) -> CGPoint {
        CGPoint(x: p.x*ratio-origin.x, y: origin.y-p.y*ratio)
    }

    func apply(_ d: Delta) throws {
        guard d.status == "ok", let seq = d.seq, seq > last, let op = d.op,
              seq == last+1 || op == "clear" else { throw Failure.invalidDelta }
        if op == "open", let surface = d.surface {
            try open(surface.clip)
            last = seq
            return
        }
        guard let p = panel, let v = view, let g = v.bitmap else { throw Failure.invalidDelta }
        let all = CGRect(x: 0, y: 0, width: CGFloat(g.width), height: CGFloat(g.height))
        switch op {
        case "paint":
            guard !active, let marks = d.strokes, !marks.isEmpty else { throw Failure.invalidDelta }
            for mark in marks {
                guard let rgb = UInt32(mark.color.dropFirst(), radix: 16) else { throw Failure.invalidDelta }
                let tint = CGColor(red: CGFloat(rgb >> 16)/255, green: CGFloat((rgb >> 8)&255)/255,
                                   blue: CGFloat(rgb&255)/255, alpha: 1)
                let a = pixel(mark.from), b = pixel(mark.to), r = mark.width*ratio/2
                g.setStrokeColor(tint)
                g.setLineWidth(2*r)
                if a == b {
                    g.setFillColor(tint)
                    g.fillEllipse(in: CGRect(x: a.x-r,y: a.y-r,width: 2*r,height: 2*r))
                } else {
                    g.beginPath()
                    g.move(to: a)
                    g.addLine(to: b)
                    g.strokePath()
                }
            }
            guard let saved = g.makeImage() else { throw Failure.allocation }
            checkpoint = saved
            committed += marks.count
            if !p.isVisible { p.orderFrontRegardless() }
        case "write":
            guard !active, let hex = d.color, let rgb = UInt32(hex.dropFirst(), radix: 16),
                  let size = d.font_size, let text = d.text, let anchor = d.position else {
                throw Failure.invalidDelta
            }
            let names = text.unicodeScalars.contains { $0.value >= 0x2e80 }
                ? ["STXingkai", "STKaiti", "Kaiti SC"] : ["Noteworthy", "Bradley Hand"]
            let font = names.compactMap { NSFont(name: $0, size: size * ratio) }.first
                ?? NSFont.systemFont(ofSize: size * ratio)
            let color = NSColor(srgbRed: CGFloat(rgb >> 16)/255, green: CGFloat((rgb >> 8)&255)/255,
                                blue: CGFloat(rgb&255)/255, alpha: 1)
            let string = NSAttributedString(string: text, attributes: [.font: font, .foregroundColor: color])
            let point = pixel(anchor)
            NSGraphicsContext.saveGraphicsState()
            NSGraphicsContext.current = NSGraphicsContext(cgContext: g, flipped: false)
            string.draw(at: CGPoint(x: point.x, y: point.y-string.size().height))
            NSGraphicsContext.restoreGraphicsState()
            guard let saved = g.makeImage() else { throw Failure.allocation }
            checkpoint = saved
            committed += 1
            if !p.isVisible { p.orderFrontRegardless() }
        case "begin", "append":
            if op == "begin" {
                guard !active, let hex = d.color, let rgb = UInt32(hex.dropFirst(), radix: 16),
                      let width = d.width, let start = d.points?.first else { throw Failure.invalidDelta }
                let color = CGColor(red: CGFloat(rgb >> 16)/255, green: CGFloat((rgb >> 8)&255)/255,
                                    blue: CGFloat(rgb&255)/255, alpha: 1)
                g.setFillColor(color)
                g.setStrokeColor(color)
                g.setLineWidth(width*ratio)
                let q = pixel(start), r = width*ratio/2
                g.fillEllipse(in: CGRect(x: q.x-r, y: q.y-r, width: 2*r, height: 2*r))
                active = true
            }
            guard active, let curves = d.cubics else { throw Failure.invalidDelta }
            g.beginPath()
            for curve in curves {
                guard curve.count == 4 else { throw Failure.invalidDelta }
                g.move(to: pixel(curve[0]))
                g.addCurve(to: pixel(curve[3]), control1: pixel(curve[1]), control2: pixel(curve[2]))
            }
            g.strokePath()
            if !p.isVisible { p.orderFrontRegardless() }
        case "end":
            guard active, let image = g.makeImage() else { throw Failure.invalidDelta }
            checkpoint = image
            committed += 1
            active = false
        case "cancel":
            guard active else { throw Failure.invalidDelta }
            g.clear(all)
            if let saved = checkpoint { g.draw(saved, in: all) }
            if committed == 0 { p.orderOut(nil) }
            active = false
        case "clear":
            p.orderOut(nil)
            g.clear(all)
            checkpoint = nil
            committed = 0
            active = false
        default:
            throw Failure.invalidDelta
        }
        last = seq
        v.needsDisplay = true
    }

    func close() {
        panel?.orderOut(nil)
        panel?.close()
        panel = nil
        view = nil
        checkpoint = nil
    }
}

// Pipe the trusted Rust CLI's output here. The producer owns the pipe lifetime.
// Coalesce AppKit invalidations and keep input reading off the main thread.
let app = NSApplication.shared
app.setActivationPolicy(.accessory)
let ink = Overlay()
func finish(_ status: Int32) {
    DispatchQueue.main.async {
        ink.close()
        exit(status)
    }
}
let observer = NotificationCenter.default.addObserver(
    forName: NSApplication.didChangeScreenParametersNotification, object: nil, queue: .main
) { _ in finish(0) }
DispatchQueue.main.asyncAfter(deadline: .now()+600) { finish(0) }
DispatchQueue.global(qos: .userInteractive).async {
    let decoder = JSONDecoder()
    do {
        while let line = readLine() {
            let delta = try decoder.decode(Delta.self, from: Data(line.utf8))
            if delta.status == "error" {
                FileHandle.standardOutput.write(Data((line+"\n").utf8))
                continue
            }
            try DispatchQueue.main.sync { try ink.apply(delta) }
            let result = try JSONSerialization.data(withJSONObject: [
                "seq": delta.seq ?? 0, "status": "queued"
            ] as [String: Any])
            FileHandle.standardOutput.write(result + Data([10]))
        }
        finish(0)
    } catch {
        FileHandle.standardError.write(Data("Invalid GuideKit stream or unavailable display\n".utf8))
        finish(2)
    }
}
app.run()
