type Render = (flow: string, previous: string) => string
let render: Render | undefined
let fast: Render | undefined

self.onmessage = async ({ data }: MessageEvent<{ path: string; flow: string; previous: string; first?: boolean }>) => {
  try {
    if (!render) {
      const engine = await import(/* @vite-ignore */ data.path)
      await engine.default()
      render = engine.preview as Render
      fast = engine.preview_fast
    }
    if (data.first && fast) {
      try { self.postMessage({ first: fast(data.flow, data.previous) }) }
      catch { /* An optional frame must never replace the full render or its errors. */ }
    }
    self.postMessage(render(data.flow, data.previous))
  } catch {
    // The editor can still use its main-thread engine if worker loading is restricted.
    self.postMessage(null)
  }
}
