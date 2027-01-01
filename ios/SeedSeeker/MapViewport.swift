// SPDX-License-Identifier: GPL-3.0-or-later
import ImageIO
import Observation
import SeedSeekerKit
import SwiftUI
import UIKit

/// UIKit owns pinch, double-tap and pan recognition. At fit zoom an inline map
/// allows the Scout to scroll; the expanded map uses horizontal swipes for floors.
@MainActor final class MapViewport: UIView, UIGestureRecognizerDelegate {
    private(set) var request: LevelMapRequest?
    var inspectedCell: Int?
    var itemOverlay: MapItemOverlayHost?
    private let ancestorScrollGestures = NSHashTable<UIPanGestureRecognizer>.weakObjects()
    var renderer: MapRenderer?
    private var clock = LevelMapClock(now: 0)
    var secrets = false
    var fadeSecrets = false
    private var animated = false
    var reduceMotion = false
    private var expanded = false
    private var navigate: (Int) -> Void = { _ in }
    private var displayLink: CADisplayLink?
    private var hadMultipleTouches = false
    private(set) var zoom: CGFloat = 1
    private(set) var pan = CGPoint.zero
    private lazy var linkTarget = MapFrameTarget(view: self)
    private lazy var panGesture = UIPanGestureRecognizer(target: self, action: #selector(drag(_:)))

    override init(frame: CGRect) {
        super.init(frame: frame)
        backgroundColor = .black
        isOpaque = true
        clipsToBounds = true
        contentMode = .redraw
        isAccessibilityElement = true
        accessibilityTraits = [.image, .adjustable]
        let pinch = UIPinchGestureRecognizer(target: self, action: #selector(pinch(_:)))
        pinch.delegate = self
        addGestureRecognizer(pinch)
        panGesture.delegate = self
        addGestureRecognizer(panGesture)
        let doubleTap = UITapGestureRecognizer(target: self, action: #selector(doubleTap(_:)))
        doubleTap.numberOfTapsRequired = 2
        doubleTap.delegate = self
        addGestureRecognizer(doubleTap)
        let tap = UITapGestureRecognizer(target: self, action: #selector(tap(_:)))
        tap.delegate = self
        tap.require(toFail: doubleTap)
        addGestureRecognizer(tap)
        let hover = UIHoverGestureRecognizer(target: self, action: #selector(hover(_:)))
        addGestureRecognizer(hover)
    }
    required init?(coder: NSCoder) { fatalError("init(coder:) has not been implemented") }

    func update(bundle: LevelMapBundle?, request: LevelMapRequest, secrets: Bool,
                fadeSecrets: Bool = false,
                animated: Bool, reduceMotion: Bool, expanded: Bool,
                label: String, navigate: @escaping (Int) -> Void) {
        let changed = self.request != request
        if changed || bundle == nil || self.secrets != secrets || self.fadeSecrets != fadeSecrets {
            dismissInspection(animated: false)
        }
        if self.request?.hasSameLocation(as: request) != true { zoom = 1; pan = .zero }
        self.request = request
        if let bundle {
            if renderer == nil || changed {
                renderer = MapRenderer(bundle)
                clock = LevelMapClock(now: ProcessInfo.processInfo.systemUptime * 1000)
            }
        } else { renderer = nil }
        self.secrets = secrets
        self.fadeSecrets = fadeSecrets
        self.animated = animated
        self.reduceMotion = reduceMotion
        self.expanded = expanded
        self.navigate = navigate
        accessibilityLabel = label
        var actions = expanded ? [
            UIAccessibilityCustomAction(name: "Previous floor", target: self, selector: #selector(previousFloor)),
            UIAccessibilityCustomAction(name: "Next floor", target: self, selector: #selector(nextFloor)),
        ] : []
        // VoiceOver can inspect the same visible items without locating a tiny
        // map sprite. The engine's item name is also the action's label.
        for tip in renderer?.map.itemTooltips ?? [] where secrets || fadeSecrets || !tip.hidden {
            actions.append(UIAccessibilityCustomAction(name: tip.items.map(\.name).joined(separator: ", ")) { [weak self] _ in
                guard let self, let anchor = self.accessibilityInspectionAnchor else { return false }
                self.presentInspection(tip, at: anchor)
                return self.inspectedCell == tip.cell
            })
        }
        accessibilityCustomActions = actions.isEmpty ? nil : actions
        updateAnimation()
        setNeedsDisplay()
    }

    override func didMoveToWindow() {
        super.didMoveToWindow()
        observeAncestorScrolling()
        if window == nil { dismissInspection(animated: false) }
        updateAnimation()
    }
    override func didMoveToSuperview() {
        super.didMoveToSuperview()
        observeAncestorScrolling()
    }

    private func observeAncestorScrolling() {
        for gesture in ancestorScrollGestures.allObjects {
            gesture.removeTarget(self, action: #selector(ancestorDidScroll(_:)))
        }
        ancestorScrollGestures.removeAllObjects()
        var ancestor = superview
        while let view = ancestor {
            if let scroll = view as? UIScrollView {
                scroll.panGestureRecognizer.addTarget(self, action: #selector(ancestorDidScroll(_:)))
                ancestorScrollGestures.add(scroll.panGestureRecognizer)
            }
            ancestor = view.superview
        }
    }

    @objc private func ancestorDidScroll(_ gesture: UIPanGestureRecognizer) {
        if gesture.state == .began || gesture.state == .changed { dismissInspection(animated: false) }
    }
    override func layoutSubviews() {
        super.layoutSubviews()
        if let itemOverlay, itemOverlay.frame != bounds {
            dismissInspection(animated: false)
            itemOverlay.frame = bounds
        }
        constrain()
        setNeedsDisplay()
    }

    @objc private func tap(_ gesture: UITapGestureRecognizer) {
        inspectItem(at: gesture.location(in: self), toggleSelection: true)
    }
    @objc private func hover(_ gesture: UIHoverGestureRecognizer) {
        switch gesture.state {
        case .began, .changed: inspectItem(at: gesture.location(in: self))
        case .ended, .cancelled: dismissInspection()
        default: break
        }
    }

    private func updateAnimation() {
        guard window != nil, animated, !reduceMotion, renderer != nil else { stopAnimation(); return }
        guard displayLink == nil else { return }
        let link = CADisplayLink(target: linkTarget, selector: #selector(MapFrameTarget.frame))
        link.preferredFrameRateRange = CAFrameRateRange(minimum: 15, maximum: 30, preferred: 30)
        link.add(to: .main, forMode: .common)
        displayLink = link
    }
    func stopAnimation() { displayLink?.invalidate(); displayLink = nil }
    fileprivate func animationFrame() {
        guard !isHidden, let window, !convert(bounds, to: window).intersection(window.bounds).isEmpty else { return }
        setNeedsDisplay()
    }
    var fitScale: CGFloat {
        guard let renderer else { return 1 }
        let fit = min(bounds.width / CGFloat(renderer.map.pixelWidth), bounds.height / CGFloat(renderer.map.pixelHeight))
        return max(0.01, fit >= 1 ? floor(fit) : fit)
    }
    func constrain() {
        guard let renderer else { return }
        let x = max(0, (CGFloat(renderer.map.pixelWidth) * fitScale * zoom - bounds.width) / 2)
        let y = max(0, (CGFloat(renderer.map.pixelHeight) * fitScale * zoom - bounds.height) / 2)
        pan.x = min(x, max(-x, pan.x))
        pan.y = min(y, max(-y, pan.y))
    }
    private func zoom(to value: CGFloat, at anchor: CGPoint = .zero) {
        dismissInspection(animated: false)
        let next = min(8, max(1, value)), ratio = next / zoom
        pan = CGPoint(x: anchor.x - (anchor.x - pan.x) * ratio,
                      y: anchor.y - (anchor.y - pan.y) * ratio)
        zoom = next
        constrain()
        setNeedsDisplay()
    }
    @objc private func pinch(_ gesture: UIPinchGestureRecognizer) {
        hadMultipleTouches = true
        let point = gesture.location(in: self)
        zoom(to: zoom * gesture.scale, at: CGPoint(x: point.x - bounds.midX, y: point.y - bounds.midY))
        gesture.scale = 1
    }
    @objc private func doubleTap(_ gesture: UITapGestureRecognizer) {
        let point = gesture.location(in: self)
        zoom(to: zoom > 1 ? 1 : 2.5, at: CGPoint(x: point.x - bounds.midX, y: point.y - bounds.midY))
    }
    @objc private func drag(_ gesture: UIPanGestureRecognizer) {
        dismissInspection(animated: false)
        if gesture.state == .began { hadMultipleTouches = gesture.numberOfTouches > 1 }
        if gesture.numberOfTouches > 1 { hadMultipleTouches = true }
        let translation = gesture.translation(in: self)
        if zoom > 1 {
            pan.x += translation.x
            pan.y += translation.y
            gesture.setTranslation(.zero, in: self)
            constrain()
            setNeedsDisplay()
        } else if gesture.state == .ended, expanded, !hadMultipleTouches,
                  abs(translation.x) > 60, abs(translation.x) > abs(translation.y) * 1.5 {
            navigate(translation.x < 0 ? 1 : -1)
        }
    }
    override func gestureRecognizerShouldBegin(_ gestureRecognizer: UIGestureRecognizer) -> Bool {
        guard gestureRecognizer === panGesture else { return true }
        if zoom > 1 { return true }
        let velocity = panGesture.velocity(in: self)
        return expanded && abs(velocity.x) > abs(velocity.y)
    }
    func gestureRecognizer(_ gestureRecognizer: UIGestureRecognizer,
                           shouldRecognizeSimultaneouslyWith otherGestureRecognizer: UIGestureRecognizer) -> Bool {
        gestureRecognizer.view === self && otherGestureRecognizer.view === self
    }
    func gestureRecognizer(_ gestureRecognizer: UIGestureRecognizer, shouldReceive touch: UITouch) -> Bool {
        // A tooltip may scroll independently; touching its content must not pan,
        // zoom, or dismiss the map underneath it.
        itemOverlay?.presentation.card?.frame.contains(touch.location(in: self)) != true
    }
    override func accessibilityPerformEscape() -> Bool {
        guard inspectedCell != nil else { return false }
        dismissInspection()
        UIAccessibility.post(notification: .layoutChanged, argument: self)
        return true
    }
    override func accessibilityIncrement() { zoom(to: zoom * 1.5) }
    override func accessibilityDecrement() { zoom(to: zoom / 1.5) }
    override func accessibilityScroll(_ direction: UIAccessibilityScrollDirection) -> Bool {
        guard expanded else { return false }
        dismissInspection(animated: false)
        switch direction {
        case .left: navigate(1)
        case .right: navigate(-1)
        default: return false
        }
        return true
    }
    @objc private func previousFloor() -> Bool { dismissInspection(animated: false); navigate(-1); return true }
    @objc private func nextFloor() -> Bool { dismissInspection(animated: false); navigate(1); return true }

    override func draw(_ rect: CGRect) {
        guard let context = UIGraphicsGetCurrentContext() else { return }
        context.setFillColor(UIColor.black.cgColor)
        context.fill(bounds)
        guard let renderer else { return }
        constrain()
        let scale = fitScale * zoom
        context.saveGState()
        context.translateBy(x: bounds.midX + pan.x - CGFloat(renderer.map.pixelWidth) * scale / 2,
                            y: bounds.midY + pan.y - CGFloat(renderer.map.pixelHeight) * scale / 2)
        context.scaleBy(x: scale, y: scale)
        context.interpolationQuality = .none
        context.setShouldAntialias(false)
        renderer.draw(in: context,
                      elapsed: clock.elapsed(at: ProcessInfo.processInfo.systemUptime * 1000, reducedMotion: reduceMotion),
                      secrets: secrets,
                      fadeSecrets: fadeSecrets,
                      reduceMotion: reduceMotion)
        context.restoreGState()
    }
}

@MainActor private final class MapFrameTarget: NSObject {
    weak var view: MapViewport?
    init(view: MapViewport) { self.view = view }
    @objc func frame() { view?.animationFrame() }
}
