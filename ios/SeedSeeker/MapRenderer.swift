// SPDX-License-Identifier: GPL-3.0-or-later
import ImageIO
import Observation
import SeedSeekerKit
import SwiftUI
import UIKit

/// The engine supplies draw order, source rectangles and all animation films.
/// Only cropped/tinted PNGs and unchanged scenery frames are cached here.
@MainActor final class MapRenderer {
    let map: LevelMapDocument
    private var textures: [String: CGImage] = [:]
    private var crops: [LevelMapDocument.Draw: CGImage] = [:]
    private var scenery: CGImage?
    private var sceneryContext: CGContext?
    private var cellSprites: [[(sprite: Int, additive: Bool)]] = []
    private var spriteCells: [Int: Set<Int>] = [:]
    private var glowingSprites: Set<Int> = []
    private var frameKey: [Int] = []
    private var showingSecrets: Bool?
    private var masks: [String: CGImage] = [:]
    private var concealedOverlay: CGImage?
    private var builtConcealedOverlay = false

    init(_ bundle: LevelMapBundle) {
        map = bundle.document
        glowingSprites = Set(map.scene.sprites.indices.filter { index in
            map.scene.sprites[index].frames.contains { $0.contains { $0.glow != nil } }
        })
        for (id, png) in bundle.assets {
            if let source = CGImageSourceCreateWithData(png as CFData, nil),
               let image = CGImageSourceCreateImageAtIndex(source, 0, nil) { textures[id] = image }
        }
    }

    private var rect: CGRect { CGRect(x: 0, y: 0, width: map.pixelWidth, height: map.pixelHeight) }
    private func bitmap() -> CGContext? {
        guard let context = CGContext(data: nil, width: map.pixelWidth, height: map.pixelHeight,
                                      bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpaceCreateDeviceRGB(),
                                      bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else { return nil }
        context.translateBy(x: 0, y: CGFloat(map.pixelHeight)); context.scaleBy(x: 1, y: -1)
        context.interpolationQuality = .none; context.setShouldAntialias(false)
        return context
    }

    /// CGImage is bottom-up when drawn in our top-left coordinate system.
    private func image(_ image: CGImage, in target: CGRect, context: CGContext) {
        context.saveGState()
        context.translateBy(x: target.minX, y: target.maxY); context.scaleBy(x: 1, y: -1)
        context.draw(image, in: CGRect(origin: .zero, size: target.size))
        context.restoreGState()
    }

    private func texture(_ draw: LevelMapDocument.Draw) -> CGImage? {
        if let cached = crops[draw] { return cached }
        guard let source = draw.source, let atlas = textures[draw.asset ?? ""],
              let cropped = atlas.cropping(to: CGRect(x: source[0], y: source[1], width: source[2], height: source[3])) else { return nil }
        guard let tint = draw.tint else { crops[draw] = cropped; return cropped }
        let width = cropped.width, height = cropped.height
        var pixels = [UInt8](repeating: 0, count: width * height * 4)
        let tinted: CGImage? = pixels.withUnsafeMutableBytes { buffer in
            guard let context = CGContext(data: buffer.baseAddress, width: width, height: height, bitsPerComponent: 8,
                                          bytesPerRow: width * 4, space: CGColorSpaceCreateDeviceRGB(),
                                          bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else { return nil }
            context.draw(cropped, in: CGRect(x: 0, y: 0, width: width, height: height))
            let bytes = buffer.bindMemory(to: UInt8.self)
            for pixel in 0..<(width * height) {
                for channel in 0..<3 { bytes[pixel * 4 + channel] = UInt8(Double(bytes[pixel * 4 + channel]) * tint[channel] / 255) }
            }
            return context.makeImage()
        }
        crops[draw] = tinted
        return tinted
    }

    private func command(_ draw: LevelMapDocument.Draw, in context: CGContext, elapsed: Double,
                         target: CGRect? = nil, alpha: Double = 1) {
        let d = draw.destination
        let destination = target ?? CGRect(x: d[0], y: d[1], width: d[2], height: d[3])
        context.saveGState()
        if draw.kind == "fill", let rgba = draw.rgba {
            context.setFillColor(CGColor(red: rgba[0] / 255, green: rgba[1] / 255, blue: rgba[2] / 255, alpha: rgba[3] / 255 * alpha))
            context.fill(destination)
        } else if let texture = texture(draw) {
            context.setAlpha((draw.opacity ?? 255) / 255 * alpha)
            if let glow = draw.glow, glow.strength(at: elapsed) > 0 {
                // Isolate the sprite so source-atop preserves its silhouette
                // instead of tinting the floor behind transparent pixels.
                context.beginTransparencyLayer(auxiliaryInfo: nil)
                image(texture, in: destination, context: context)
                context.setBlendMode(.sourceAtop)
                context.setFillColor(CGColor(red: glow.color[0] / 255, green: glow.color[1] / 255,
                                            blue: glow.color[2] / 255, alpha: glow.strength(at: elapsed)))
                context.fill(destination)
                context.endTransparencyLayer()
            } else { image(texture, in: destination, context: context) }
        }
        context.restoreGState()
    }

    private func layer(_ layer: LevelMapDocument.Layer, in context: CGContext, elapsed: Double) {
        context.saveGState(); context.setBlendMode(layer.blend == "add" ? .plusLighter : .normal)
        for (cell, sprite) in layer.cells.enumerated() {
            guard let sprite else { continue }
            context.saveGState()
            context.translateBy(x: CGFloat(cell % map.width * 16), y: CGFloat(cell / map.width * 16))
            let film = map.scene.sprites[sprite]
            for draw in film.frames[film.frameIndex(at: elapsed)] { command(draw, in: context, elapsed: elapsed) }
            context.restoreGState()
        }
        context.restoreGState()
    }

    func draw(in context: CGContext, elapsed: Double, secrets: Bool,
              fadeSecrets: Bool = false, reduceMotion: Bool = false) {
        let revealBase = secrets || fadeSecrets
        let layers = revealBase ? map.scene.layers : map.scene.concealedLayers
        let emitters = revealBase ? map.scene.emitters : map.scene.concealedEmitters
        let key = map.scene.sprites.map { $0.frameIndex(at: elapsed) }
        var dirty = Set<Int>()
        if showingSecrets != revealBase || sceneryContext == nil {
            sceneryContext = bitmap()
            cellSprites = Array(repeating: [], count: map.width * map.height)
            spriteCells.removeAll()
            for entry in layers {
                for (cell, sprite) in entry.cells.enumerated() {
                    guard let sprite else { continue }
                    cellSprites[cell].append((sprite, entry.blend == "add"))
                    spriteCells[sprite, default: []].insert(cell)
                }
            }
            dirty = Set(cellSprites.indices)
        } else {
            for index in key.indices where key[index] != frameKey[index] || glowingSprites.contains(index) {
                dirty.formUnion(spriteCells[index] ?? [])
            }
        }
        if !dirty.isEmpty, let target = sceneryContext {
            // Version 3 commands stay within a tile. Redrawing only affected
            // tiles preserves layer order while letting glows advance at the
            // display rate independently of water/actor animation frames.
            for cell in dirty {
                target.saveGState()
                target.translateBy(x: CGFloat(cell % map.width * 16), y: CGFloat(cell / map.width * 16))
                target.setBlendMode(.copy); target.setFillColor(UIColor.black.cgColor)
                target.fill(CGRect(x: 0, y: 0, width: 16, height: 16))
                for entry in cellSprites[cell] {
                    target.setBlendMode(entry.additive ? .plusLighter : .normal)
                    for draw in map.scene.sprites[entry.sprite].frames[key[entry.sprite]] {
                        command(draw, in: target, elapsed: elapsed)
                    }
                }
                target.restoreGState()
            }
            scenery = target.makeImage()
        }
        frameKey = key
        if showingSecrets != revealBase {
            masks.removeAll()
            for (name, names) in [("walls", ["raised", "walls", "room_walls", "boss_walls"]), ("darkness", ["darkness"])] {
                if let target = bitmap() {
                    for entry in layers where names.contains(entry.name) { layer(entry, in: target, elapsed: 0) }
                    masks[name] = target.makeImage()
                }
            }
            showingSecrets = revealBase
        }
        guard let scenery else { return }
        image(scenery, in: rect, context: context)
        if !emitters.isEmpty {
            // Start with scenery as the additive destination. Removing occlusion
            // silhouettes reveals the untouched scenery underneath this overlay.
            context.saveGState(); context.beginTransparencyLayer(auxiliaryInfo: nil)
            image(scenery, in: rect, context: context)
            let chasms = CGMutablePath()
            for emitter in emitters where emitter.clipToChasm == true {
                chasms.addRect(CGRect(x: emitter.cell % map.width * 16, y: emitter.cell / map.width * 16, width: 16, height: 16))
            }
            context.saveGState(); context.addPath(chasms); context.clip()
            for emitter in emitters where emitter.clipToChasm == true { particles(emitter, in: context, elapsed: elapsed) }
            context.restoreGState()
            for emitter in emitters where emitter.wallMask == true && emitter.clipToChasm != true { particles(emitter, in: context, elapsed: elapsed) }
            erase("walls", in: context)
            for emitter in emitters where emitter.wallMask != true && emitter.clipToChasm != true { particles(emitter, in: context, elapsed: elapsed) }
            erase("darkness", in: context)
            context.endTransparencyLayer(); context.restoreGState()
        }
        if fadeSecrets {
            if !builtConcealedOverlay {
                concealedOverlay = makeConcealedDiffOverlay()
                builtConcealedOverlay = true
            }
            if let overlay = concealedOverlay {
                // Match the web app's `secret-fade-pulse`: 2.4s ease-in-out 0 -> 1 -> 0
                // (or static 0.5 under Reduce Motion).
                let alpha = reduceMotion ? 0.5 : 0.5 * (1 - cos(2 * .pi * elapsed / 2400.0))
                if alpha > 0.001 {
                    context.saveGState()
                    context.setAlpha(alpha)
                    image(overlay, in: rect, context: context)
                    context.restoreGState()
                }
            }
        }
    }

    /// Renders only the cells where concealed layers differ from revealed layers
    /// so non-secret animated water and glows stay untouched while secrets fade.
    private func makeConcealedDiffOverlay() -> CGImage? {
        let cellCount = map.width * map.height
        var revealed = Array(repeating: [(Int, Bool)](), count: cellCount)
        var concealed = Array(repeating: [(Int, Bool)](), count: cellCount)
        for entry in map.scene.layers {
            let add = entry.blend == "add"
            for (cell, sprite) in entry.cells.enumerated() where sprite != nil {
                revealed[cell].append((sprite!, add))
            }
        }
        for entry in map.scene.concealedLayers {
            let add = entry.blend == "add"
            for (cell, sprite) in entry.cells.enumerated() where sprite != nil {
                concealed[cell].append((sprite!, add))
            }
        }
        var diffCells: [Int] = []
        for cell in 0..<cellCount {
            let a = revealed[cell], b = concealed[cell]
            if a.count != b.count || zip(a, b).contains(where: { $0.0 != $1.0 || $0.1 != $1.1 }) {
                diffCells.append(cell)
            }
        }
        guard !diffCells.isEmpty, let target = bitmap() else { return nil }
        for cell in diffCells {
            target.saveGState()
            target.translateBy(x: CGFloat(cell % map.width * 16), y: CGFloat(cell / map.width * 16))
            target.setBlendMode(.copy)
            target.setFillColor(UIColor.black.cgColor)
            target.fill(CGRect(x: 0, y: 0, width: 16, height: 16))
            for (sprite, additive) in concealed[cell] {
                target.setBlendMode(additive ? .plusLighter : .normal)
                for draw in map.scene.sprites[sprite].frames[0] {
                    command(draw, in: target, elapsed: 0)
                }
            }
            target.restoreGState()
        }
        return target.makeImage()
    }

    private func erase(_ name: String, in context: CGContext) {
        guard let mask = masks[name] else { return }
        context.saveGState(); context.setBlendMode(.destinationOut)
        image(mask, in: rect, context: context); context.restoreGState()
    }
    private func particles(_ emitter: LevelMapDocument.Emitter, in context: CGContext, elapsed: Double) {
        context.saveGState(); context.setBlendMode(emitter.blend == "add" ? .plusLighter : .normal)
        context.translateBy(x: CGFloat(emitter.cell % map.width * 16), y: CGFloat(emitter.cell / map.width * 16))
        for particle in emitter.particles {
            guard let state = emitter.state(of: particle, at: elapsed), state.scale > 0, state.scaleX > 0, state.scaleY > 0, state.alpha > 0 else { continue }
            context.saveGState(); context.translateBy(x: state.x, y: state.y)
            context.rotate(by: state.angle); context.scaleBy(x: state.scale * state.scaleX, y: state.scale * state.scaleY)
            let size = emitter.image.destination
            command(emitter.image, in: context, elapsed: elapsed,
                    target: CGRect(x: -size[2] / 2, y: -size[3] / 2, width: size[2], height: size[3]), alpha: state.alpha)
            context.restoreGState()
        }
        context.restoreGState()
    }
}
