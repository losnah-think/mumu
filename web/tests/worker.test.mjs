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

test('first frames are opt-in, cancellable and never the validated result', async t => {
  let worker
  globalThis.document = { baseURI: 'https://example.test/mumu/' }
  globalThis.Worker = class {
    constructor() { worker = this }
    postMessage(data) { this.request = data }
    terminate() { this.stopped = true }
  }
  t.after(() => { delete globalThis.Worker; delete globalThis.document })

  const decisions = 'flow "review" {\n' + Array.from({ length: 41 }, (_, i) => '  decision g' + i + ' "Check"').join('\n') + '\n}'
  const few = decisions.replace('decision g0', 'task t0')
  const frames = []
  const receive = frame => frames.push(frame.svg)
  const draft = { data: { first: '{"svg":"draft","diagram":{"nodes":[],"edges":[]}}' } }
  const final = { data: '{"svg":"final"}' }
  for (const args of [[decisions], [few, undefined, undefined, undefined, receive], [decisions, few, undefined, undefined, receive]]) {
    const full = preview(...args)
    assert.equal(worker.request.first, undefined)
    worker.onmessage(draft)
    worker.onmessage(final)
    assert.equal((await full).svg, 'final')
  }
  assert.deepEqual(frames, [])
  const full = preview(decisions, undefined, undefined, undefined, receive)
  assert.equal(worker.request.first, true)
  worker.onmessage({ data: { first: 'invalid' } })
  worker.onmessage({ data: { first: '{"error":"preview failed"}' } })
  worker.onmessage(draft)
  assert.deepEqual(frames, ['draft'])
  worker.onmessage(final)
  assert.equal((await full).svg, 'final')

  const invalid = preview(decisions, undefined, undefined, undefined, receive)
  worker.onmessage(draft)
  worker.onmessage({ data: '{"error":"bad step","line":32}' })
  await assert.rejects(invalid, e => e instanceof Problem && e.line === 32)

  const cancel = new AbortController()
  const next = preview(decisions, undefined, cancel.signal, undefined, receive)
  const deliver = worker.onmessage
  deliver(draft)
  cancel.abort()
  deliver(draft)
  deliver(final)
  await assert.rejects(next, { name: 'AbortError' })
  assert.equal(worker.stopped, true)
  assert.deepEqual(frames, ['draft', 'draft', 'draft'])
})

test('worker emits an optional frame before the full render and tolerates first-pass errors', async t => {
  const messages = []
  globalThis.self = { postMessage: message => messages.push(message) }
  t.after(() => { delete globalThis.self })
  await import('../src/flow.worker.ts')
  const path = 'data:text/javascript,' + encodeURIComponent(`
    export default function () {}
    export function preview_fast(flow, previous) {
      if (flow === 'bad') throw new Error('optional preview failed')
      return flow + previous + '-draft'
    }
    export const preview = (flow, previous) => flow + previous + '-full'
  `)
  for (const [flow, first] of [['A', true], ['B', false], ['bad', true]]) {
    await self.onmessage({ data: { path, flow, previous: '', first } })
  }
  assert.deepEqual(messages, [{ first: 'A-draft' }, 'A-full', 'B-full', 'bad-full'])
})
