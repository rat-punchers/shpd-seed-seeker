// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import android.graphics.Bitmap
import com.google.zxing.*
import com.google.zxing.common.GlobalHistogramBinarizer
import com.google.zxing.common.HybridBinarizer
import com.google.zxing.qrcode.QRCodeReader

private val QrDecodeHints = mapOf(DecodeHintType.TRY_HARDER to true)
internal const val MAX_QR_BITMAP_SIDE = 1600

internal fun computeInSampleSize(width: Int, height: Int, maxSide: Int = MAX_QR_BITMAP_SIDE): Int {
    if (width <= 0 || height <= 0 || maxSide <= 0) return 1
    var sample = 1
    val largest = maxOf(width, height)
    while (largest / sample > maxSide) sample *= 2
    return sample
}

internal fun decodeQrFromYuv(data: ByteArray, width: Int, height: Int): String? {
    if (width <= 0 || height <= 0 || data.size < width * height) return null
    return decodeLuminance(PlanarYUVLuminanceSource(data, width, height, 0, 0, width, height, false))
}

internal fun decodeQrFromRgb(pixels: IntArray, width: Int, height: Int): String? {
    if (width <= 0 || height <= 0 || pixels.size < width * height) return null
    return decodeLuminance(RGBLuminanceSource(width, height, pixels))
}

internal fun decodeQrFromBitmap(bitmap: Bitmap): String? {
    val maxSide = maxOf(bitmap.width, bitmap.height)
    val scaled = if (maxSide > MAX_QR_BITMAP_SIDE) {
        val ratio = MAX_QR_BITMAP_SIDE.toFloat() / maxSide
        Bitmap.createScaledBitmap(
            bitmap,
            (bitmap.width * ratio).toInt().coerceAtLeast(1),
            (bitmap.height * ratio).toInt().coerceAtLeast(1),
            true,
        )
    } else bitmap
    return try {
        IntArray(scaled.width * scaled.height)
            .also { scaled.getPixels(it, 0, scaled.width, 0, 0, scaled.width, scaled.height) }
            .let { decodeQrFromRgb(it, scaled.width, scaled.height) }
    } finally {
        if (scaled !== bitmap) scaled.recycle()
    }
}

private fun decodeLuminance(source: LuminanceSource): String? {
    val reader = QRCodeReader()
    for (binarizer in listOf(HybridBinarizer(source), GlobalHistogramBinarizer(source), HybridBinarizer(source.invert()))) {
        val text = runCatching { reader.decode(BinaryBitmap(binarizer), QrDecodeHints).text }.getOrNull()
        if (!text.isNullOrBlank()) return text
        reader.reset()
    }
    return null
}
