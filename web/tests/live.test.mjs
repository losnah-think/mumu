import { test } from 'node:test'
import assert from 'node:assert/strict'
import {
  addressWithoutToken, changedNodes, getChanges, getFile, liveLink, livePort, liveToken,
  needsSave, nextPath, postView, putFile, retryDelay, servedLocally,
} from '../src/live.ts'

const token = 'ab'.repeat(32)
const link = liveLink(4310, token)
const signal = new AbortController().signal
const rev = '9f2c11aa03b4d7e1'
const other = '0123456789abcdef'
const changes = {
  seq: 7, workspace: 'shop',
  files: [{ path: 'docs/checkout.flow', rev, title: '결제', kind: 'flow' }, { path: 'a.mmd', rev: other, title: 'a.mmd', kind: null }],
  focus: { path: 'docs/checkout.flow', seq: 7 },
}

function memory(values = {}) {
  return { values, getItem: key => values[key] ?? null, setItem: (key, value) => { values[key] = value } }
}

test('accept only integer ports 1 to 65535', () => {
  assert.equal(livePort('4310'), 4310)
  assert.equal(livePort('65535'), 65535)
  for (const value of [null, '', '0', '65536', '080', '4310.5', '-1', ' 4310', '4310 ', '1e3', '0x10',
    'example.org', '127.0.0.1:4310', '4310@evil.example', '4310/evil']) assert.equal(livePort(value), undefined, value)
})

test('read the token from the hash, keep it per port and fall back to the tab storage', () => {
  const store = memory()
  assert.equal(liveToken(4310, '#' + token, store), token)
  assert.deepEqual(store.values, { 'mumu.live.4310': token })
  assert.equal(liveToken(4310, '', store), token)
  assert.equal(liveToken(4311, '', store), '')
  for (const hash of ['#' + token.slice(1), '#' + token + '0', '#' + 'g'.repeat(64), '#token=' + token, token]) {
    assert.equal(liveToken(9000, hash, memory()), '', hash)
  }
  const tampered = memory({ 'mumu.live.9000': 'not-a-token' })
  assert.equal(liveToken(9000, '', tampered), '')
  assert.equal(liveToken(9000, '#' + token, undefined), token)
  const blocked = { getItem: () => { throw new Error('blocked') }, setItem: () => { throw new Error('blocked') } }
  assert.equal(liveToken(9000, '#' + token, blocked), token)
  assert.equal(liveToken(9000, '', blocked), '')
})

test('remove the token from the address and keep the query', () => {
  const address = addressWithoutToken('https://losnah-think.github.io/mumu/?live=4310#' + token)
  assert.equal(address, '/mumu/?live=4310')
  assert.doesNotMatch(address, new RegExp(token))
  assert.equal(addressWithoutToken('http://127.0.0.1:4310/?live=4310'), '/?live=4310')
})

test('build the channel address only from a valid port and token', () => {
  assert.deepEqual(link, { base: 'http://127.0.0.1:4310', token })
  for (const [port, value] of [[0, token], [65536, token], [4310.5, token], [NaN, token], [4310, 'short'], [4310, token + '\n']]) {
    assert.throws(() => liveLink(port, value), /포트 또는 접속 토큰/)
  }
})

test('requests go to 127.0.0.1 with a bearer token, no cookies, redirects or cache', async t => {
  const fetch = t.mock.method(globalThis, 'fetch', (url, init) => {
    if (init.method === 'POST') return new Response(null, { status: 204 })
    if (url.includes('/v1/changes')) return Response.json(changes)
    if (init.method === 'PUT') return Response.json({ rev: other })
    return Response.json({ path: 'docs/checkout.flow', rev, source: 'flow 결제:\n' })
  })
  await getChanges(link, undefined, signal)
  await getChanges(link, 7, signal)
  await getFile(link, 'docs/checkout.flow', signal)
  await putFile(link, 'docs/checkout.flow', 'flow 결제:\n', rev, signal)
  await postView(link, 'docs/checkout.flow', { id: 'pay', label: '결제 승인', line: 6 }, signal)
  const calls = fetch.mock.calls.map(call => call.arguments)
  assert.deepEqual(calls.map(([url, init]) => init.method + ' ' + url), [
    'GET http://127.0.0.1:4310/v1/changes',
    'GET http://127.0.0.1:4310/v1/changes?since=7',
    'GET http://127.0.0.1:4310/v1/file?path=docs%2Fcheckout.flow',
    'PUT http://127.0.0.1:4310/v1/file?path=docs%2Fcheckout.flow',
    'POST http://127.0.0.1:4310/v1/view',
  ])
  for (const [url, init] of calls) {
    assert.ok(url.startsWith('http://127.0.0.1:4310/'))
    assert.doesNotMatch(url, new RegExp(token))
    assert.equal(init.headers.get('Authorization'), 'Bearer ' + token)
    assert.equal(init.credentials, 'omit')
    assert.equal(init.redirect, 'error')
    assert.equal(init.cache, 'no-store')
    assert.equal(init.referrerPolicy, 'no-referrer')
    if (init.body) assert.doesNotMatch(init.body, new RegExp(token))
  }
  assert.deepEqual(JSON.parse(calls[3][1].body), { source: 'flow 결제:\n', base: rev })
  assert.deepEqual(JSON.parse(calls[4][1].body), { path: 'docs/checkout.flow', selection: { id: 'pay', label: '결제 승인', line: 6 } })
  assert.equal(calls[4][1].headers.get('Content-Type'), 'application/json')
})

test('a path query cannot point the request at another host', async t => {
  const fetch = t.mock.method(globalThis, 'fetch', url => Response.json({ path: new URL(url).searchParams.get('path'), rev, source: '' }))
  for (const path of ['//evil.example/a.flow', 'http://evil.example/a.flow', '../a.flow', '.hidden/a.flow', 'a\\b.flow', 'a.txt']) {
    await assert.rejects(getFile(link, path, signal), { kind: 'missing' })
    await assert.rejects(putFile(link, path, '', rev, signal), { kind: 'missing' })
    await assert.rejects(postView(link, path, null, signal), { kind: 'missing' })
  }
  assert.equal(fetch.mock.callCount(), 0)
  await getFile(link, '@evil.example/a#b?c.flow', signal)
  const [url] = fetch.mock.calls[0].arguments
  assert.equal(new URL(url).origin, 'http://127.0.0.1:4310')
  assert.equal(new URL(url).pathname, '/v1/file')
})

test('204 means no change and changes are validated', async t => {
  const replies = [new Response(null, { status: 204 }), Response.json(changes), Response.json({ ...changes, focus: null })]
  t.mock.method(globalThis, 'fetch', () => replies.shift())
  assert.equal(await getChanges(link, 7, signal), null)
  assert.deepEqual(await getChanges(link, 6, signal), changes)
  assert.equal((await getChanges(link, 6, signal)).focus, null)
})

test('unexpected response shapes are errors', async t => {
  const broken = [
    { ...changes, seq: -1 }, { ...changes, seq: '7' }, { ...changes, files: {} },
    { ...changes, files: [{ ...changes.files[0], rev: 'XYZ' }] },
    { ...changes, files: [{ ...changes.files[0], path: '../secret.flow' }] },
    { ...changes, files: [{ ...changes.files[0], path: '.git/a.flow' }] },
    { ...changes, files: [{ ...changes.files[0], path: 'notes.txt' }] },
    { ...changes, files: [{ ...changes.files[0], kind: 3 }] },
    { ...changes, focus: { path: 'a.flow' } }, [], null,
  ]
  t.mock.method(globalThis, 'fetch', () => broken.length ? Response.json(broken.shift()) : new Response('not json'))
  for (let i = 0; i < 12; i++) await assert.rejects(getChanges(link, 0, signal), { kind: 'format' })
  t.mock.method(globalThis, 'fetch', () => Response.json({ path: 'other.flow', rev, source: '' }))
  await assert.rejects(getFile(link, 'docs/checkout.flow', signal), { kind: 'format' })
  t.mock.method(globalThis, 'fetch', () => Response.json({ path: 'a.flow', rev }))
  await assert.rejects(getFile(link, 'a.flow', signal), { kind: 'format' })
  t.mock.method(globalThis, 'fetch', () => Response.json({ rev: 'zz' }))
  await assert.rejects(putFile(link, 'a.flow', 'x', rev, signal), { kind: 'format' })
  t.mock.method(globalThis, 'fetch', () => new Response('{"seq":' + '1'.repeat(1024 * 1024) + '}'))
  await assert.rejects(getChanges(link, 0, signal), /1 MiB/)
})

test('401 and 403 stop with a token message, other failures are retryable', async t => {
  const replies = [
    new Response('{"error":"x"}', { status: 401 }), new Response('{"error":"x"}', { status: 403 }),
    new Response('{"error":"x"}', { status: 500 }),
  ]
  t.mock.method(globalThis, 'fetch', () => {
    if (replies.length) return replies.shift()
    throw new TypeError('Failed to fetch')
  })
  await assert.rejects(getChanges(link, 0, signal), { kind: 'denied', message: /토큰/ })
  await assert.rejects(getChanges(link, 0, signal), { kind: 'denied', message: /open_canvas/ })
  await assert.rejects(getChanges(link, 0, signal), { kind: 'server' })
  await assert.rejects(getChanges(link, 0, signal), { kind: 'offline' })
  t.mock.method(globalThis, 'fetch', () => Response.json({ error: 'x' }, { status: 404 }))
  await assert.rejects(getFile(link, 'a.flow', signal), { kind: 'missing' })
  await assert.rejects(putFile(link, 'a.flow', 'x', rev, signal), { kind: 'missing' })
})

test('save results: 200 saved, 409 conflict unless the file already holds my text, 422 invalid', async t => {
  const mine = 'flow 결제:\n    start 주문\n'
  const replies = [
    Response.json({ rev: other }),
    Response.json({ error: '충돌', rev: other, source: 'flow 결제:\n    start 접수\n' }, { status: 409 }),
    Response.json({ error: '충돌', rev: other, source: mine }, { status: 409 }),
    Response.json({ error: '3행 들여쓰기\u0000오류', line: 3 }, { status: 422 }),
    Response.json({ error: '경로 오류' }, { status: 422 }),
  ]
  t.mock.method(globalThis, 'fetch', () => replies.shift())
  assert.deepEqual(await putFile(link, 'a.flow', mine, rev, signal), { kind: 'saved', rev: other })
  assert.deepEqual(await putFile(link, 'a.flow', mine, rev, signal), { kind: 'conflict', rev: other, source: 'flow 결제:\n    start 접수\n' })
  assert.deepEqual(await putFile(link, 'a.flow', mine, rev, signal), { kind: 'saved', rev: other })
  assert.deepEqual(await putFile(link, 'a.flow', mine, rev, signal), { kind: 'invalid', message: '3행 들여쓰기 오류', line: 3 })
  assert.deepEqual(await putFile(link, 'a.flow', mine, rev, signal), { kind: 'invalid', message: '경로 오류', line: undefined })
})

test('save only my own valid edits and never echo the remote text', () => {
  const remote = 'flow 원격:\n'
  assert.equal(needsSave({ flow: remote, synced: remote, ready: true }), 'none')
  assert.equal(needsSave({ flow: remote, synced: undefined, ready: true }), 'none')
  assert.equal(needsSave({ flow: remote + 'x', synced: remote, ready: true }), 'save')
  assert.equal(needsSave({ flow: remote + 'x', synced: remote, ready: false }), 'wait')
  assert.equal(needsSave({ flow: remote + 'x', synced: remote, ready: true, rejected: remote + 'x' }), 'none')
})

test('retry after 1, 2 and then every 5 seconds', () => {
  assert.deepEqual([1, 2, 3, 4, 20].map(retryDelay), [1000, 2000, 5000, 5000, 5000])
})

test('show the focus first, follow new focus requests and keep the current file otherwise', () => {
  assert.equal(nextPath(changes, undefined, -1), 'docs/checkout.flow')
  assert.equal(nextPath({ ...changes, focus: null }, undefined, -1), 'docs/checkout.flow')
  assert.equal(nextPath({ ...changes, focus: { path: 'a.mmd', seq: 7 } }, undefined, -1), 'a.mmd')
  assert.equal(nextPath({ ...changes, focus: { path: 'gone.flow', seq: 7 } }, undefined, -1), 'docs/checkout.flow')
  assert.equal(nextPath({ ...changes, files: [], focus: null }, undefined, -1), undefined)
  assert.equal(nextPath({ ...changes, focus: { path: 'a.mmd', seq: 7 } }, 'docs/checkout.flow', 7), 'docs/checkout.flow')
  assert.equal(nextPath({ ...changes, focus: { path: 'a.mmd', seq: 8 } }, 'docs/checkout.flow', 7), 'a.mmd')
})

test('highlight added and renamed nodes only', () => {
  const before = [{ id: 'a', label: '주문' }, { id: 'b', label: '결제' }, { id: 'c', label: '삭제' }]
  const after = [{ id: 'a', label: '주문' }, { id: 'b', label: '결제 승인' }, { id: 'd', label: '배송' }]
  assert.deepEqual(changedNodes(before, after), ['b', 'd'])
})

test('only a page served from this computer skips the local network prompt', () => {
  for (const host of ['localhost', '127.0.0.1', '[::1]', 'app.localhost']) assert.equal(servedLocally(host), true, host)
  for (const host of ['losnah-think.github.io', 'localhost.example.com', '127.0.0.1.example.com', '']) assert.equal(servedLocally(host), false, host)
})
