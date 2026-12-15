import { test } from 'node:test'
import assert from 'node:assert/strict'
import { generateFlow, listModels, localBase, newConnection } from '../src/localApi.ts'

const api = newConnection('local')
const signal = new AbortController().signal
const reply = content => Response.json({ choices: [{ message: { content } }] })

test('accept only literal loopback URLs, strip trailing slashes and add /v1', async t => {
  assert.equal(localBase(api.base + '/'), api.base)
  assert.equal(localBase('http://localhost:1234/'), 'http://localhost:1234/v1')
  assert.equal(localBase('https://[::1]:4343'), 'https://[::1]:4343/v1')
  const fetch = t.mock.method(globalThis, 'fetch', () => assert.fail('unexpected request'))
  for (const base of [
    'https://example.org/v1', 'http://127.0.0.1.example.org/v1', 'http://127.0.0.1@example.org/v1',
    'http://name:password@127.0.0.1', 'http://127.0.0.1:0', 'http://127.0.0.1:76543',
    'http://localhost:9999/v1?foo=bar', 'http://localhost:1234/v1#key', 'http://localhost/other/v1',
    'file://localhost/v1', 'http://192.168.1.1:8080/v1', 'http://127.1', 'http://[::2]/v1',
  ]) await assert.rejects(listModels({ ...api, base, key: 'secret' }, signal), /주소/)
  await assert.rejects(listModels({ ...api, key: 'x\nother' }, signal), /API 키/)
  await assert.rejects(generateFlow(api, 'model', 'A'.repeat(8001), signal), /8,000/)
  assert.equal(fetch.mock.callCount(), 0)
})

test('model lookup has no content, cookies, redirects or API key by default', async t => {
  const fetch = t.mock.method(globalThis, 'fetch', () => Response.json({
    data: [{ id: 'a' }, { id: 'b' }, { id: 'a' }, { id: false }, null],
  }))
  assert.deepEqual(await listModels(api, signal), ['a', 'b'])
  const [url, init] = fetch.mock.calls[0].arguments
  assert.equal(url, api.base + '/models')
  assert.equal(init.method, 'GET')
  assert.equal(init.body, undefined)
  assert.equal(init.headers.has('Authorization'), false)
  assert.equal(init.credentials, 'omit')
  assert.equal(init.redirect, 'error')
  assert.equal(init.cache, 'no-store')
  assert.equal(init.referrerPolicy, 'no-referrer')
})

test('generation sends only the requested prompt, model and built-in instructions', async t => {
  const content = 'flow 구매 요청:\n    start 요청\n    end 완료'
  const fetch = t.mock.method(globalThis, 'fetch', () => reply('```flow\n' + content + '\n```'))
  assert.equal(await generateFlow({ ...api, key: 'temporary-secret' }, 'model', '주문해 줘', signal), content)
  const [url, init] = fetch.mock.calls[0].arguments
  assert.equal(url, api.base + '/chat/completions')
  assert.equal(init.method, 'POST')
  assert.equal(init.headers.get('Authorization'), 'Bearer temporary-secret')
  assert.equal(init.credentials, 'omit')
  assert.equal(init.redirect, 'error')
  assert.doesNotMatch(init.body, /temporary-secret/)
  const body = JSON.parse(init.body)
  assert.deepEqual(body.messages.map(m => m.role), ['system', 'user'])
  assert.equal(body.messages[1].content, '주문해 줘')
  assert.match(body.messages[0].content, /\n    if .*\n        .*\n        if .*\n/)
  assert.match(body.messages[0].content, /else 아니오:/)
  assert.equal(body.temperature, 0)
  assert.equal(body.stream, false)
  assert.equal(body.model, 'model')
})

test('protect against malformed, oversized and sensitive error responses', async t => {
  const responses = [
    new Response('secret server detail', { status: 403 }),
    new Response('invalid secret payload'), Response.json({ choices: [] }),
    reply('한'.repeat(90000)), new Response('X'.repeat(1048577)),
  ]
  t.mock.method(globalThis, 'fetch', () => responses.shift())
  for (const message of [/허용 출처/, /JSON/, /대화형/, /256 KiB/, /1 MiB/]) {
    await assert.rejects(generateFlow(api, 'a', 'test', signal), error => {
      assert.doesNotMatch(error.message, /secret/)
      assert.match(error.message, message)
      return true
    })
  }
})

test('cancellation reaches the in-flight HTTP request', async t => {
  t.mock.method(globalThis, 'fetch', (_, { signal }) => new Promise((_, reject) => {
    signal.addEventListener('abort', () => reject(signal.reason))
  }))
  const controller = new AbortController()
  const pending = listModels(api, controller.signal)
  controller.abort()
  await assert.rejects(pending, { name: 'AbortError' })
})

test('provider switches start without previous keys or approval, cloud requests always require consent', async t => {
  const fetch = t.mock.method(globalThis, 'fetch', () => assert.fail('no consent'))
  for (const provider of ['openai', 'anthropic']) {
    const fresh = newConnection(provider)
    assert.equal(fresh.key, '')
    assert.equal(fresh.confirm, undefined)
    await assert.rejects(listModels(fresh, signal), /API 키/)
    fresh.key = 'user-key'
    await assert.rejects(listModels(fresh, signal), { name: 'AbortError' })
    fresh.confirm = () => false
    await assert.rejects(generateFlow(fresh, 'model', 'example', signal), { name: 'AbortError' })
    assert.equal(newConnection(provider).key, '')
    assert.equal(newConnection('local').key, '')
  }
  assert.equal(fetch.mock.callCount(), 0)
})

for (const [provider, base] of [['openai', 'https://api.openai.com/v1'], ['anthropic', 'https://api.anthropic.com/v1']]) {
  test(provider + ' requests use only the fixed endpoint and ask before each transmission', async t => {
    const source = 'flow 승인:\n    start 접수\n    end 완료'
    const confirmations = []
    const api = { provider, base: 'https://example.org', key: 'test-secret',
      confirm: message => { confirmations.push(message); return true } }
    const fetch = t.mock.method(globalThis, 'fetch', (_, init) => {
      assert.equal(confirmations.length, init.method === 'GET' ? 1 : 2)
      if (init.method === 'GET') return Response.json({ data: [{ id: 'model' }] })
      return provider === 'openai' ? reply(source) : Response.json({
        content: [{ type: 'thinking', text: 'not visible' }, { type: 'text', text: source }],
      })
    })
    assert.deepEqual(await listModels(api, signal), ['model'])
    assert.equal(await generateFlow(api, 'model', '승인', signal), source)
    assert.equal(fetch.mock.callCount(), 2)
    const [list, generate] = fetch.mock.calls.map(call => call.arguments)
    assert.equal(list[0], base + '/models')
    assert.equal(list[1].body, undefined)
    assert.equal(JSON.parse(generate[1].body).temperature, undefined)
    assert.equal(generate[0], base + (provider === 'openai' ? '/chat/completions' : '/messages'))
    for (const [i, [url, init]] of [list, generate].entries()) {
      assert.ok(confirmations[i].includes(url))
      assert.doesNotMatch(confirmations[i], /test-secret/)
      assert.equal(init.credentials, 'omit')
      assert.equal(init.redirect, 'error')
      assert.equal(init.referrerPolicy, 'no-referrer')
      assert.equal(init.cache, 'no-store')
      if (provider === 'openai') {
        assert.equal(init.headers.get('Authorization'), 'Bearer test-secret')
        assert.equal(init.headers.has('x-api-key'), false)
      } else {
        assert.equal(init.headers.get('x-api-key'), 'test-secret')
        assert.equal(init.headers.has('Authorization'), false)
        assert.equal(init.headers.get('anthropic-dangerous-direct-browser-access'), 'true')
        assert.ok(init.headers.has('anthropic-version'))
      }
    }
    const body = JSON.parse(generate[1].body)
    assert.doesNotMatch(generate[1].body, /test-secret/)
    assert.equal(body.model, 'model')
    assert.deepEqual(body.messages.at(-1), { role: 'user', content: '승인' })
    if (provider === 'openai') {
      assert.equal(body.store, false)
      assert.equal(body.messages[0].role, 'system')
    } else {
      assert.match(body.system, /MUMU/)
      assert.ok(body.max_tokens > 0)
      assert.equal(body.messages.length, 1)
    }
  })
}

test('cloud errors never echo service payloads, API keys or failed network diagnostics', async t => {
  const api = { ...newConnection('anthropic'), key: 'test-secret', confirm: () => true }
  const replies = [new Response('test-secret', { status: 401 }), new Response('test-secret', { status: 429 }), reply('wrong payload')]
  t.mock.method(globalThis, 'fetch', () => {
    if (replies.length) return replies.shift()
    throw new Error('test-secret')
  })
  for (const reason of [/접근 권한/, /사용 한도/, /대화형/, /연결하지 못했습니다/]) {
    await assert.rejects(generateFlow(api, 'model', 'prompt', signal), error => {
      assert.doesNotMatch(error.message, /test-secret/)
      assert.match(error.message, reason)
      return true
    })
  }
})
