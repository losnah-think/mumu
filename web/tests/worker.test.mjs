import { test } from 'node:test'
import assert from 'node:assert/strict'
import { registerHooks } from 'node:module'
import { preview, Problem } from '../src/flow.ts'

test('large Flow renders are cancellable and isolated from direct previews', async t => {
  const path = 'https://example.test/mumu/wasm/flow.js'
  const jobs = []
  globalThis.document = { baseURI: 'https://example.test/mumu/' }
  globalThis.Worker = class {
    constructor() { jobs.push(this) }
    postMessage(data) { this.request = data }
    terminate() { this.stopped = true }
  }
  // Keep fallback tests independent of generated WASM and the network.
  const hooks = registerHooks({
    resolve(specifier, context, next) {
      if (specifier !== path) return next(specifier, context)
      return { shortCircuit: true, url: 'data:text/javascript,export default function(){};export const preview=()=>JSON.stringify({svg:"direct"})' }
    },
  })
  t.after(() => { hooks.deregister(); delete globalThis.Worker; delete globalThis.document })

  const large = 'flow "review" {\n' + Array.from({ length: 48 }, (_, i) => '  task t' + i + ' "Check"').join('\n') + '\n}'
  const small = 'flow "draft" {\n  task a "Check"\n}'
  const controller = new AbortController()
  const first = preview(large, small, controller.signal)
  assert.deepEqual(jobs[0].request, { path, flow: large, previous: small })
  const lateMessage = jobs[0].onmessage
  controller.abort()
  assert.equal(jobs[0].stopped, true)
  await assert.rejects(first, { name: 'AbortError' })
  const next = preview(large)
  lateMessage({ data: '{"svg":"stale"}' })
  jobs[1].onmessage({ data: '{"svg":"current"}' })
  assert.equal((await next).svg, 'current')
  assert.equal(jobs[1].stopped, undefined)

  const invalid = preview(large)
  assert.equal(jobs.length, 2)
  const concurrent = preview(large)
  jobs[1].onmessage({ data: '{"error":"bad step","line":12}' })
  await assert.rejects(invalid, e => e instanceof Problem && e.line === 12)
  jobs[2].onmessage({ data: '{"svg":"independent"}' })
  assert.equal((await concurrent).svg, 'independent')
  assert.equal(jobs[2].stopped, true)
  const failure = preview(large)
  jobs[1].onerror(new Event('error'))
  assert.equal((await failure).svg, 'direct')
  assert.equal((await preview(small)).svg, 'direct')
  assert.equal((await preview(large.replace('flow', 'sequence'))).svg, 'direct')
  const load = async () => ({ preview: () => '{"svg":"custom"}' })
  assert.equal((await preview(large, undefined, undefined, load)).svg, 'custom')
  assert.equal(jobs.length, 3)
})
