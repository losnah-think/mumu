import test from 'node:test'
import assert from 'node:assert/strict'
import { authorizeUrl } from '../src/login.ts'
import exchange from '../../auth/api/exchange.mjs'

const origin = 'https://losnah-think.github.io'
const verifier = 'a'.repeat(43)
const payload = {code:'temporary-code',verifier}

function response(){
  const headers={}
  return {headers,setHeader(k,v){headers[k]=v},status(code){this.code=code;return this},
    end(){},json(value){this.body=value}}
}
async function send(method, body, from=origin){
  const res = response()
  await exchange({method,body,headers:{origin:from,'content-type':'application/json'}},res)
  return res
}
function configure(t){
  const key='MUMU_GITHUB_CLIENT_SECRET'
  const previous=process.env[key]
  process.env[key]='test-client-secret'
  t.after(()=>{if (previous===undefined)delete process.env[key];else process.env[key]=previous})
}
test('PKCE challenge and state travel only to GitHub. No verifier or file in the URL', async()=>{
  const url = new URL(await authorizeUrl('request-state',verifier))
  assert.equal(url.origin+url.pathname,'https://github.com/login/oauth/authorize')
  assert.equal(url.searchParams.get('redirect_uri'),origin+'/mumu/oauth/')
  assert.equal(url.searchParams.get('state'),'request-state')
  assert.equal(url.searchParams.get('code_challenge_method'),'S256')
  const expected=await crypto.subtle.digest('SHA-256',new TextEncoder().encode(verifier))
  assert.equal(url.searchParams.get('code_challenge'),Buffer.from(expected).toString('base64url'))
  assert.equal(url.href.includes(verifier),false)
})
test('code exchange rejects other origins, extra data and malformed credentials before calling GitHub', async t=>{
  configure(t)
  const fetch=t.mock.method(globalThis,'fetch',async()=>{throw Error()})
  const opt=await send('OPTIONS')
  assert.equal(opt.code,204)
  assert.equal(opt.headers['Access-Control-Allow-Origin'],origin)
  assert.equal((await send('POST',payload,'https://another.invalid')).code,403)
  assert.equal((await send('GET')).code,405)
  assert.equal((await send('POST',{...payload,document:'private'})).code,400)
  assert.equal((await send('POST',{...payload,verifier:'1234'})).code,400)
  assert.equal(fetch.mock.callCount(),0)
})
test('stateless exchange pins GitHub and returns only the user access token, with no caching', async t=>{
  configure(t)
  const url = new URL(await authorizeUrl('abc',verifier))
  const fetch=t.mock.method(globalThis,'fetch',async()=>Response.json({access_token:'ok',refresh_token:'unused',other:'unused'}))
  const result=await send('POST',payload)
  assert.equal(result.code,200)
  assert.deepEqual(result.body,{token:'ok'})
  assert.match(result.headers['Cache-Control'],/no-store/)
  const [to,opts]=fetch.mock.calls[0].arguments
  assert.equal(to,'https://github.com/login/oauth/access_token')
  assert.equal(opts.redirect,'error')
  assert.equal(opts.body.get('client_id'),url.searchParams.get('client_id'))
  assert.equal(opts.body.get('redirect_uri'),url.searchParams.get('redirect_uri'))
  assert.equal(opts.body.get('code_verifier'),verifier)
  fetch.mock.mockImplementation(async()=>Response.json({error:'invalid',error_description:'private'}))
  const denied=await send('POST',payload)
  assert.equal(denied.code,401)
  assert.deepEqual(denied.body,{error:'login_unavailable'})
})
