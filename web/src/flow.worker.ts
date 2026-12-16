let render: ((flow: string, previous: string) => string) | undefined

self.onmessage = async ({ data }: MessageEvent<{ path: string; flow: string; previous: string }>) => {
  try {
    if (!render) {
      const engine = await import(/* @vite-ignore */ data.path)
      await engine.default()
      render = (flow, previous) => engine.preview(flow, previous)
    }
    self.postMessage(render(data.flow, data.previous))
  } catch {
    // The editor can still use its main-thread engine if worker loading is restricted.
    self.postMessage(null)
  }
}
