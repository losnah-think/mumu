import { test } from 'node:test'
import assert from 'node:assert/strict'
import { getLogin, getRepos, readFile, writeFile } from '../src/github.ts'
import { Problem } from '../src/flow.ts'

const token = 'mock-login'
const signal = new AbortController().signal
const repo = { fullName: 'example/team.docs', branch: 'docs/주문', visibility: 'private' }
const path = '설계/주문 흐름.flow'
const escaped = path.split('/').map(encodeURIComponent).join('/')
const route = '/repos/' + repo.fullName + '/contents/' + escaped
const blob = 'a'.repeat(40), commit = 'b'.repeat(40)
const source = '\uFEFFflow 결제:\r\n    시작 💬\n    end 종료'
const file = {
  path, type: 'file', encoding: 'base64', size: Buffer.byteLength(source), sha: blob,
  content: Buffer.from(source).toString('base64').replace(/.{20}/g, '$&\n'),
  download_url: 'https://untrusted.invalid',
}

function fake(t, handler) {
  const requests = []
  t.mock.method(globalThis, 'fetch', async (input, init) => {
    requests.push({ input, ...init })
    return handler(requests.length - 1)
  })
  return requests
}

test('login and both installation lists only use fixed GitHub API routes and ephemeral authorization', async t => {
  const candidate = { full_name: repo.fullName, default_branch: repo.branch, private: true }
  const data = [
    { login: 'example-user' },
    { total_count: 3, installations: [{ id: 21, permissions: {contents:'write'} }, { id: 22, permissions: {contents:'read'} }] },
    { total_count: 3, installations: [{ id: 23 }] },
    { total_count: 5, repositories: [candidate, { ...candidate, full_name:'example/archived', archived:true }] },
    { total_count: 5, repositories: [
      { ...candidate, full_name:'example/disabled', disabled:true },
      { ...candidate, full_name:'example/read', permissions:{ push:false } },
      { ...candidate, full_name:'example/external', visibility:'public', permissions:{ push:true } },
    ] },
    { total_count: 1, repositories: [candidate] },
  ]
  const calls = fake(t, i => Response.json(data[i], { headers: {link:'<https://untrusted.invalid>; rel="next"'} }))
  assert.equal(await getLogin(token, signal), 'example-user')
  assert.deepEqual(await getRepos(token, signal), [{...repo,fullName:'example/external', visibility:'public'},repo])
  assert.deepEqual(calls.map(c => c.input), [
    '/user', '/user/installations?per_page=100&page=1', '/user/installations?per_page=100&page=2',
    '/user/installations/21/repositories?per_page=100&page=1',
    '/user/installations/21/repositories?per_page=100&page=2',
    '/user/installations/23/repositories?per_page=100&page=1',
  ].map(url => 'https://api.github.com'+url))
  for (const call of calls) {
    assert.equal(call.headers.Authorization, 'Bearer ' + token)
    assert.equal(call.credentials, 'omit')
    assert.equal(call.redirect, 'error')
    assert.equal(call.cache, 'no-store')
    assert.equal(call.referrerPolicy, 'no-referrer')
    assert.equal(call.body, undefined)
  }
})

test('read preserves original filename, UTF-8 BOM and mixed line endings, only a 404 means absent', async t => {
  const calls = fake(t, i => i ? new Response(null,{status:404}) : Response.json(file))
  const saved = await readFile(token, repo, path, signal)
  assert.equal(saved.sha, blob)
  assert.equal(saved.file.name,'주문 흐름.flow')
  assert.deepEqual(Buffer.from(await saved.file.arrayBuffer()), Buffer.from(source))
  assert.equal(calls[0].input, 'https://api.github.com' + route + '?ref=' + encodeURIComponent(repo.branch))
  assert.equal(await readFile(token, repo, path, signal), null)
  assert.equal(calls.length, 2)
})

test('create is create-only, update requires blob SHA and returned URL ignores remote links', async t => {
  const calls = fake(t, () => Response.json({content:{path,sha:blob,html_url:'https://untrusted.invalid'},commit:{sha:commit}}))
  for (const previous of [undefined, commit]) {
    const result = await writeFile(token, repo, path, source, previous, signal)
    assert.deepEqual(result,{sha:blob,url:'https://github.com/' + repo.fullName + '/blob/' + commit + '/' + escaped})
    const req=calls.at(-1), body=JSON.parse(req.body)
    assert.equal(req.input,'https://api.github.com' + route)
    assert.equal(req.method,'PUT')
    assert.equal(body.branch,repo.branch)
    assert.equal(Object.hasOwn(body,'sha'),!!previous)
    assert.equal(body.sha,previous)
    assert.equal(Buffer.from(body.content,'base64').toString(),source)
    assert.ok(!req.body.includes(token))
  }
})

test('dangerous paths, invalid extensions, invalid SHA and oversized writes never reach GitHub', async t => {
  const calls=fake(t,()=>Response.json({}))
  for (const name of ['.github/workflows/foo.flow', 'a/../file.flow','a/./b.flow', '.flow','x/.config/y.pu',
    ' docs/a.puml', 'd//x.flow','x.flow/', '/x.flow','x:y.flow','x#y.flow','x?y.flow','x%2Fy.flow',
    'x\\y.flow','x\nfile.flow','x\u202efile.flow','x.flow.js','x.xml','x.drawio','x.svg','x.md']) {
    await assert.rejects(readFile(token,repo,name,signal),Problem)
    await assert.rejects(writeFile(token,repo,name,source,undefined,signal),Problem)
  }
  await assert.rejects(writeFile(token,repo,path,source,'',signal),Problem)
  await assert.rejects(writeFile(token,repo,path,'한'.repeat(90_000),undefined,signal), /256 KiB/)
  await assert.rejects(writeFile(token,repo,'diagram.flowproj','x'.repeat(1024*1024+1),undefined,signal), /1 MiB/)
  await assert.rejects(readFile(token,{...repo,fullName:'../elsewhere'},path,signal),Problem)
  assert.equal(calls.length,0)
})

test('all supported document types accept up to their exact byte limits', async t => {
  const calls=fake(t,i=>Response.json({content:{path:names[i],sha:blob},commit:{sha:commit}}))
  const names=['d.flow','d.MMD','d.mermaid','d.puml','d.pu','d.plantuml','d.flowproj']
  for (const name of names) {
    const size = name.endsWith('proj') ? 1024*1024 : 256*1024
    await writeFile(token,repo,name,'a'.repeat(size),undefined,signal)
    assert.equal(Buffer.from(JSON.parse(calls.at(-1).body).content,'base64').length,size)
  }
})

test('invalid encoding, corrupt bytes, size mismatch and nonfiles are never opened', async t => {
  const data=[{encoding:'none'},{type:'dir'},{path:'other.flow'},{size:256*1024+1},{size:2},{content:'@!'},{size:1,content:'/w=='}]
  fake(t,i=>Response.json({...file,...data[i]}))
  for(const _ of data) await assert.rejects(readFile(token,repo,path,signal),Problem)
})

test('conflicts and errors never disclose remote data or retry a write', async t => {
  const status=[409,422,401,403,404,429,500]
  const calls=fake(t,i=>{
    if (i===status.length) throw new TypeError(token)
    return new Response(token,{status:status[i]})
  })
  for(let i=0;i<=status.length;i++){
    await assert.rejects(writeFile(token,repo,path,source,blob,signal),error=>error instanceof Problem && !error.message.includes(token))
  }
  assert.equal(calls.length,status.length+1)
})
