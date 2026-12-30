import { CameraIcon, ImageIcon, QrCodeIcon } from '@phosphor-icons/react'
import { Button } from '@seed-seeker/design/ui/button'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from '@seed-seeker/design/ui/dialog'
import jsQR from 'jsqr'
import { type ChangeEvent, useEffect, useRef, useState } from 'react'

export function decodeQrRgba(
  data: Uint8ClampedArray,
  width: number,
  height: number
): string | null {
  if (width <= 0 || height <= 0) return null
  return jsQR(data, width, height)?.data ?? null
}

async function decodeQrFile(file: File): Promise<string | null> {
  const bitmap = await createImageBitmap(file)
  try {
    const scale = Math.min(1, 1200 / Math.max(bitmap.width, bitmap.height, 1))
    const width = Math.max(1, Math.round(bitmap.width * scale))
    const height = Math.max(1, Math.round(bitmap.height * scale))
    const canvas = document.createElement('canvas')
    canvas.width = width
    canvas.height = height
    const ctx = canvas.getContext('2d', { willReadFrequently: true })
    if (!ctx) return null
    ctx.drawImage(bitmap, 0, 0, width, height)
    const image = ctx.getImageData(0, 0, width, height)
    return decodeQrRgba(image.data, image.width, image.height)
  } finally {
    bitmap.close()
  }
}

interface QrScannerDialogProps {
  open: boolean
  onOpenChange: (open: boolean) => void
  onScan: (value: string) => void
}

/** Scans a cluster join QR code using the camera or an uploaded image. */
export function QrScannerDialog({
  open,
  onOpenChange,
  onScan,
}: QrScannerDialogProps) {
  const videoRef = useRef<HTMLVideoElement>(null)
  const fileRef = useRef<HTMLInputElement>(null)
  const onScanRef = useRef(onScan)
  onScanRef.current = onScan
  const [error, setError] = useState<string>()
  const [cameraReady, setCameraReady] = useState(false)

  useEffect(() => {
    if (!open) return
    let cancelled = false
    let stream: MediaStream | undefined
    let frame = 0
    const canvas = document.createElement('canvas')
    const ctx = canvas.getContext('2d', { willReadFrequently: true })

    setError(undefined)
    setCameraReady(false)

    function tick() {
      if (cancelled) return
      const video = videoRef.current
      if (video && ctx && video.readyState >= 2 && video.videoWidth > 0) {
        const scale = Math.min(
          1,
          720 / Math.max(video.videoWidth, video.videoHeight)
        )
        const w = Math.max(1, Math.round(video.videoWidth * scale))
        const h = Math.max(1, Math.round(video.videoHeight * scale))
        if (canvas.width !== w || canvas.height !== h) {
          canvas.width = w
          canvas.height = h
        }
        ctx.drawImage(video, 0, 0, w, h)
        const img = ctx.getImageData(0, 0, w, h)
        const found = decodeQrRgba(img.data, w, h)
        if (found) {
          onScanRef.current(found)
          return
        }
      }
      frame = requestAnimationFrame(tick)
    }

    async function startCamera() {
      if (!navigator.mediaDevices?.getUserMedia) {
        setError(
          'Live camera scanning is unavailable here. Pick a QR code screenshot instead.'
        )
        return
      }
      try {
        stream = await navigator.mediaDevices.getUserMedia({
          video: { facingMode: { ideal: 'environment' } },
          audio: false,
        })
        if (cancelled) {
          for (const track of stream.getTracks()) track.stop()
          return
        }
        const video = videoRef.current
        if (!video) return
        video.srcObject = stream
        await video.play()
        setCameraReady(true)
        frame = requestAnimationFrame(tick)
      } catch {
        if (!cancelled)
          setError(
            'Camera access was blocked or unavailable. You can still scan a QR image below.'
          )
      }
    }

    void startCamera()
    return () => {
      cancelled = true
      if (frame) cancelAnimationFrame(frame)
      if (stream) for (const track of stream.getTracks()) track.stop()
    }
  }, [open])

  async function onPickImage(event: ChangeEvent<HTMLInputElement>) {
    const file = event.target.files?.[0]
    event.target.value = ''
    if (!file) return
    setError(undefined)
    try {
      const value = await decodeQrFile(file)
      if (!value) {
        setError('No QR code found in that image.')
        return
      }
      onScan(value)
    } catch {
      setError('Could not read that image.')
    }
  }

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="grid gap-4 p-4 sm:max-w-md sm:p-6">
        <DialogHeader>
          <DialogTitle className="flex items-center gap-2">
            <QrCodeIcon aria-hidden className="size-5 text-primary" />
            Scan join QR code
          </DialogTitle>
          <DialogDescription>
            Point your camera at a Seed Seeker pairing or community QR code, or
            pick a screenshot.
          </DialogDescription>
        </DialogHeader>

        <div className="stone relative aspect-square w-full overflow-hidden border bg-black">
          <video
            ref={videoRef}
            playsInline
            muted
            className="size-full object-cover"
          />
          {!cameraReady ? (
            <div className="absolute inset-0 grid place-items-center p-4 text-center text-xs text-muted-foreground">
              <div className="grid justify-items-center gap-2">
                <CameraIcon aria-hidden className="size-7 text-primary" />
                <span>{error ?? 'Starting camera…'}</span>
              </div>
            </div>
          ) : null}
        </div>

        {error && cameraReady ? (
          <p role="alert" className="text-xs text-warning">
            {error}
          </p>
        ) : null}

        <input
          ref={fileRef}
          type="file"
          accept="image/*"
          className="sr-only"
          onChange={(event) => void onPickImage(event)}
        />
        <Button
          type="button"
          variant="outline"
          onClick={() => fileRef.current?.click()}
        >
          <ImageIcon aria-hidden />
          Scan QR from image
        </Button>
      </DialogContent>
    </Dialog>
  )
}
