// SPDX-License-Identifier: GPL-3.0-or-later
import ImageIO
import Observation
import SeedSeekerKit
import SwiftUI
import UIKit

extension MapViewport {
    func dismissInspection(animated: Bool = true) {
        inspectedCell = nil
        itemOverlay?.presentation.show(nil, animated: animated && !reduceMotion)
        // Keep the empty container mounted while the glass dematerializes.
        // Its hit test immediately resumes passing map gestures through.
        isAccessibilityElement = true
    }

    func inspectItem(at point: CGPoint, toggleSelection: Bool = false) {
        guard let renderer else { dismissInspection(); return }
        if !toggleSelection,
           let frame = itemOverlay?.presentation.card?.frame,
           frame.insetBy(dx: -12, dy: -12).contains(point) { return }
        constrain()
        let scale = fitScale * zoom
        let tip = renderer.map.itemAt(
            x: (point.x - bounds.midX - pan.x) / scale + CGFloat(renderer.map.pixelWidth) / 2,
            y: (point.y - bounds.midY - pan.y) / scale + CGFloat(renderer.map.pixelHeight) / 2,
            secrets: secrets || fadeSecrets)
        guard let tip else { dismissInspection(); return }
        if tip.cell == inspectedCell {
            if toggleSelection { dismissInspection() }
            return
        }
        presentInspection(tip, at: point)
    }

    func presentInspection(_ tip: LevelMapDocument.ItemTooltip, at point: CGPoint) {
        let visible = inspectionVisibleBounds(around: point)
        guard !visible.isNull, visible.width > 0, visible.height > 0 else { return }
        let margin = min(8, visible.width / 8, visible.height / 8)
        let available = visible.insetBy(dx: margin, dy: margin)
        let width = min(330, available.width)
        let measuring = UIHostingController(rootView: MapItemCard(tip: tip).frame(width: width))
        let measured = measuring.sizeThatFits(in: CGSize(width: width, height: .greatestFiniteMagnitude))
        let height = min(measured.height, available.height)
        let x = max(available.minX, min(point.x + 16, available.maxX - width))
        let below = point.y + 16
        let y = max(available.minY, min(below + height < available.maxY ? below : point.y - height - 16,
                                       available.maxY - height))
        if itemOverlay == nil {
            let overlay = MapItemOverlayHost(frame: bounds) { [weak self] in self?.dismissInspection() }
            addSubview(overlay)
            itemOverlay = overlay
            overlay.layoutIfNeeded()
        }
        inspectedCell = tip.cell
        isAccessibilityElement = false
        itemOverlay?.presentation.show(.init(tip: tip, frame: CGRect(x: x, y: y, width: width, height: height)),
                                       animated: !reduceMotion)
        if UIAccessibility.isVoiceOverRunning {
            UIAccessibility.post(notification: .layoutChanged, argument: itemOverlay)
        }
    }

    /// A map can be partly above the Scout's scroll viewport. Its own bounds
    /// still describe the full map, so using them would tuck the card's Close
    /// control behind the pinned floor heading or another clipping ancestor.
    private var clippedInspectionBounds: CGRect {
        var visible = bounds
        var ancestor = superview
        while let view = ancestor {
            if view.clipsToBounds {
                let area = (view as? UIScrollView).map { $0.bounds.inset(by: $0.adjustedContentInset) } ?? view.bounds
                visible = visible.intersection(convert(area, from: view))
            }
            ancestor = view.superview
        }
        if let window {
            visible = visible.intersection(convert(window.bounds.inset(by: window.safeAreaInsets), from: window))
        }
        return visible
    }

    private func inspectionPointIsUncovered(_ point: CGPoint) -> Bool {
        guard let window else { return true }
        guard let hit = window.hitTest(convert(point, to: window), with: nil) else { return false }
        return hit === self || hit.isDescendant(of: self)
    }

    /// VoiceOver chooses an item by name, so its placement anchor must come
    /// from the visible map rather than the possibly clipped map center.
    var accessibilityInspectionAnchor: CGPoint? {
        let visible = clippedInspectionBounds
        guard !visible.isNull, !visible.isEmpty else { return nil }
        let center = CGPoint(x: visible.midX, y: visible.midY)
        if inspectionPointIsUncovered(center) { return center }
        var y = visible.minY + 1
        while y < visible.maxY {
            let candidate = CGPoint(x: visible.midX, y: y)
            if inspectionPointIsUncovered(candidate) {
                let band = inspectionVisibleBounds(around: candidate)
                return CGPoint(x: band.midX, y: band.midY)
            }
            y += 4
        }
        return nil
    }

    func inspectionVisibleBounds(around point: CGPoint) -> CGRect {
        let visible = clippedInspectionBounds
        guard !visible.isNull, visible.contains(point) else { return .null }
        guard window != nil else { return visible }

        // Pinned SwiftUI section headers are siblings, not clipping ancestors.
        // Hit testing the column of the tapped sprite finds the unobscured band
        // without depending on SwiftUI's private hosting view hierarchy.
        func uncovered(_ y: CGFloat) -> Bool {
            inspectionPointIsUncovered(CGPoint(x: point.x, y: y))
        }
        guard uncovered(point.y) else { return .null }
        var top = point.y, bottom = point.y
        while top > visible.minY {
            let next = max(visible.minY, top - 4)
            guard uncovered(next) else { break }
            top = next
        }
        while bottom < visible.maxY {
            let next = min(visible.maxY - 0.5, bottom + 4)
            guard next > bottom, uncovered(next) else { break }
            bottom = next
        }
        return CGRect(x: visible.minX, y: top, width: visible.width, height: bottom - top)
    }
}
