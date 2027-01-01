// SPDX-License-Identifier: GPL-3.0-or-later
import AppKit
import ImageIO
import SeedSeekerKit
import SwiftUI

struct NativeLevelMap: NSViewRepresentable {
    let bundle: LevelMapBundle?
    let request: LevelMapRequest
    let secrets: Bool
    let time: Double
    let reduceMotion: Bool
    let label: String

    let controls: MapControls

    func makeNSView(context: Context) -> MapViewport {
        let view = MapViewport()
        controls.viewport = view
        return view
    }
    func updateNSView(_ view: MapViewport, context: Context) {
        view.update(bundle: bundle, request: request, time: time)
        view.secrets = secrets
        view.elapsed = view.clock.elapsed(at: time, reducedMotion: reduceMotion)
        view.setAccessibilityLabel(label)
        view.needsDisplay = true
    }
}

/// AppKit consumes wheel, magnification and dragging inside this viewport. It
/// keeps the surrounding Scout scroll position and supports keyboard controls
/// without drawing a focus border over the map.
@MainActor final class MapViewport: NSView {
    private(set) var request: LevelMapRequest?
    private var itemOverlay: MapItemOverlayHost?
    private(set) var inspectedCell: Int?
    private var tracking: NSTrackingArea?
    private var dragStart: CGPoint?
    private var didDrag = false
    private func hideItem(animated: Bool = false) {
        inspectedCell = nil
        if animated {
            itemOverlay?.presentation.show(nil, animated: true)
        } else {
            itemOverlay?.removeFromSuperview(); itemOverlay = nil
        }
    }
    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        if let tracking { removeTrackingArea(tracking) }
        let area = NSTrackingArea(rect: .zero, options: [.activeInKeyWindow, .inVisibleRect, .mouseMoved, .mouseEnteredAndExited], owner: self)
        addTrackingArea(area); tracking = area
    }
    func inspectItem(at point: CGPoint) {
        guard let renderer else { hideItem(); return }
        if let frame = itemOverlay?.presentation.card?.frame, frame.insetBy(dx: -18, dy: -18).contains(point) { return }
        constrain()
        let scale = fitScale * zoom
        let tip = renderer.map.itemAt(x: (point.x - bounds.midX - pan.x) / scale + CGFloat(renderer.map.pixelWidth) / 2,
                                      y: (point.y - bounds.midY - pan.y) / scale + CGFloat(renderer.map.pixelHeight) / 2, secrets: secrets)
        guard tip?.cell != inspectedCell else { return }
        guard let tip else { hideItem(animated: true); return }
        inspectedCell = tip.cell
        let width = max(1, min(330, bounds.width - 16))
        let content = NSHostingView(rootView: MapItemCard(tip: tip).frame(width: width))
        let height = content.fittingSize.height
        let visibleHeight = max(1, min(height, min(320, bounds.height - 16)))
        let x = max(8, min(point.x + 16, bounds.width - width - 8))
        let y = max(8, min(point.y + 16 + visibleHeight < bounds.height ? point.y + 16 : point.y - visibleHeight - 16, bounds.height - visibleHeight - 8))
        if itemOverlay == nil {
            let overlay = MapItemOverlayHost(frame: bounds)
            addSubview(overlay); itemOverlay = overlay
            // Establish the empty glass container before inserting its effect.
            overlay.layoutSubtreeIfNeeded()
        }
        itemOverlay?.presentation.show(.init(tip: tip, frame: NSRect(x: x, y: y, width: width, height: visibleHeight)), animated: true)
    }
    override func mouseMoved(with event: NSEvent) { inspectItem(at: convert(event.locationInWindow, from: nil)) }
    override func mouseExited(with event: NSEvent) { hideItem(animated: true) }
    override func setFrameSize(_ newSize: NSSize) { if frame.size != newSize { hideItem() }; super.setFrameSize(newSize) }
    override func viewDidMoveToWindow() { super.viewDidMoveToWindow(); if window == nil { hideItem() } }
    private var renderer: MapRenderer?
    var hasMap: Bool { renderer != nil }
    var secrets = false { didSet { if oldValue != secrets { hideItem() } } }
    var elapsed: Double = 0
    var clock = LevelMapClock(now: 0)
    private(set) var zoom: CGFloat = 1
    private(set) var pan = CGPoint.zero
    override var isFlipped: Bool { true }
    override var acceptsFirstResponder: Bool { true }

    override init(frame frameRect: NSRect) {
        super.init(frame: frameRect)
        focusRingType = .none
        setAccessibilityElement(true)
        setAccessibilityRole(.image)
        setAccessibilityHelp("Scroll or pinch to zoom. Drag or use arrow keys to pan. Press zero to fit the map. Press I to inspect items, Escape to dismiss.")
    }
    required init?(coder: NSCoder) { fatalError("init(coder:) has not been implemented") }

    func update(bundle: LevelMapBundle?, request: LevelMapRequest, time: Double) {
        let sceneChanged = self.request != request
        if sceneChanged || bundle == nil { hideItem() }
        if self.request?.hasSameLocation(as: request) != true {
            zoom = 1; pan = .zero
        }
        self.request = request
        if let bundle {
            if renderer == nil || sceneChanged {
                renderer = MapRenderer(bundle)
                clock = LevelMapClock(now: time)
            }
        } else {
            renderer = nil
        }
    }

    private var fitScale: CGFloat {
        guard let renderer else { return 1 }
        return max(0.01, min((bounds.width - 16) / CGFloat(renderer.map.pixelWidth),
                             (bounds.height - 16) / CGFloat(renderer.map.pixelHeight)))
    }
    private func constrain() {
        guard let renderer else { return }
        let x = max(0, (CGFloat(renderer.map.pixelWidth) * fitScale * zoom - bounds.width) / 2)
        let y = max(0, (CGFloat(renderer.map.pixelHeight) * fitScale * zoom - bounds.height) / 2)
        pan.x = min(x, max(-x, pan.x)); pan.y = min(y, max(-y, pan.y))
    }
    func zoom(to value: CGFloat, at anchor: CGPoint = .zero) {
        hideItem()
        let next = min(8, max(1, value)), ratio = next / zoom
        pan = CGPoint(x: anchor.x - (anchor.x - pan.x) * ratio,
                      y: anchor.y - (anchor.y - pan.y) * ratio)
        zoom = next; constrain(); needsDisplay = true
    }
    private func anchor(_ event: NSEvent) -> CGPoint {
        let point = convert(event.locationInWindow, from: nil)
        return CGPoint(x: point.x - bounds.midX, y: point.y - bounds.midY)
    }
    override func scrollWheel(with event: NSEvent) {
        zoom(to: zoom * exp(-event.scrollingDeltaY * (event.hasPreciseScrollingDeltas ? 0.008 : 0.08)), at: anchor(event))
    }
    override func magnify(with event: NSEvent) { zoom(to: zoom * (1 + event.magnification), at: anchor(event)) }
    override func mouseDown(with event: NSEvent) {
        hideItem(); window?.makeFirstResponder(self)
        dragStart = convert(event.locationInWindow, from: nil); didDrag = false
    }
    override func mouseUp(with event: NSEvent) {
        if !didDrag { inspectItem(at: convert(event.locationInWindow, from: nil)) }
        dragStart = nil
    }
    override func mouseDragged(with event: NSEvent) {
        if let dragStart {
            let point = convert(event.locationInWindow, from: nil)
            didDrag = didDrag || hypot(point.x - dragStart.x, point.y - dragStart.y) > 4
        }
        hideItem()
        pan.x += event.deltaX; pan.y += event.deltaY; constrain(); needsDisplay = true
    }
    override func keyDown(with event: NSEvent) {
        guard event.modifierFlags.intersection([.command, .control, .option]).isEmpty else {
            super.keyDown(with: event); return
        }
        if event.keyCode == 53 && inspectedCell != nil { hideItem(animated: true); return }
        if event.charactersIgnoringModifiers?.lowercased() == "i", let map = renderer?.map {
            let tips = (map.itemTooltips ?? []).filter { secrets || !$0.hidden }
            if !tips.isEmpty {
                let index = inspectedCell.flatMap { cell in tips.firstIndex { $0.cell == cell } }.map { ($0 + 1) % tips.count } ?? 0
                let tip = tips[index]
                zoom = 1; pan = .zero; hideItem(); needsDisplay = true
                let scale = fitScale
                inspectItem(at: CGPoint(x: bounds.midX + (CGFloat(tip.cell % map.width) + 0.5) * 16 * scale - CGFloat(map.pixelWidth) * scale / 2,
                                        y: bounds.midY + (CGFloat(tip.cell / map.width) + 0.5) * 16 * scale - CGFloat(map.pixelHeight) * scale / 2))
            }
            return
        }
        hideItem()
        switch event.charactersIgnoringModifiers {
        case "+", "=": zoom(to: zoom * 1.5)
        case "-": zoom(to: zoom / 1.5)
        case "0": zoom = 1; pan = .zero
        case String(UnicodeScalar(NSLeftArrowFunctionKey)!): pan.x += 24
        case String(UnicodeScalar(NSRightArrowFunctionKey)!): pan.x -= 24
        case String(UnicodeScalar(NSUpArrowFunctionKey)!): pan.y += 24
        case String(UnicodeScalar(NSDownArrowFunctionKey)!): pan.y -= 24
        default: super.keyDown(with: event); return
        }
        constrain(); needsDisplay = true
    }
    override func draw(_ dirtyRect: NSRect) {
        guard !visibleRect.isEmpty, let context = NSGraphicsContext.current?.cgContext else { return }
        context.setFillColor(NSColor.black.cgColor); context.fill(bounds)
        guard let renderer else { return }
        constrain()
        let scale = fitScale * zoom
        context.saveGState()
        context.translateBy(x: bounds.midX + pan.x - CGFloat(renderer.map.pixelWidth) * scale / 2,
                            y: bounds.midY + pan.y - CGFloat(renderer.map.pixelHeight) * scale / 2)
        context.scaleBy(x: scale, y: scale)
        context.interpolationQuality = .none
        renderer.draw(in: context, elapsed: elapsed, secrets: secrets)
        context.restoreGState()
    }
}

/// A weak link to this panel only. Native gesture state stays in the viewport.
@MainActor final class MapControls {
    weak var viewport: MapViewport?
    func zoom(by factor: CGFloat) {
        guard let viewport else { return }
        viewport.zoom(to: factor == 0 ? 1 : viewport.zoom * factor)
        viewport.window?.makeFirstResponder(viewport)
    }
}
