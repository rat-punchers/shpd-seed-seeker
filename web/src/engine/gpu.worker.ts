// Screens seeds on the GPU for the scan workers. The only module that loads
// `gpu-pkg`, so a browser downloads it only once this worker starts. Load with
// `new Worker(new URL('./gpu.worker.ts', import.meta.url), { type: 'module' })`.
import init, { GpuScreen } from './gpu-pkg/seedfinder_gpu.js'
import type { GpuWorkerRequest } from './gpu-protocol'
import { GpuScreenService } from './gpu-screen-service'

const service = new GpuScreenService(
  async () => {
    await init({
      module_or_path: new URL(
        './gpu-pkg/seedfinder_gpu_bg.wasm',
        import.meta.url
      ),
    })
    return GpuScreen.create()
  },
  (message) => self.postMessage(message)
)

self.addEventListener('message', (event: MessageEvent<GpuWorkerRequest>) =>
  service.receive(event.data)
)
