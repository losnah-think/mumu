import { Problem } from './flow.ts'

// Public identifiers only. The private client secret is confined to the code-exchange function.
const client = 'Iv23lizVoPvf1XWIzLlD'
const exchange = 'https://asia-northeast3-excel-room.cloudfunctions.net/mumuGithubLogin'
const redirect = 'https://losnah-think.github.io/mumu/oauth/'
export const install = 'https://github.com/apps/mumu-diagram/installations/new'

function base64url(bytes: Uint8Array) {
  return btoa(String.fromCharCode(...bytes)).replaceAll('+', '-').replaceAll('/', '_').replace(/=+$/, '')
}

export async function authorizeUrl(state: string, verifier: string) {
  const digest = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(verifier))
  const params = new URLSearchParams({
    client_id: client, redirect_uri: redirect, state,
    code_challenge_method: 'S256', code_challenge: base64url(new Uint8Array(digest)),
  })
  return 'https://github.com/login/oauth/authorize?' + params
}

export async function login(signal: AbortSignal): Promise<string> {
  if (location.origin !== new URL(redirect).origin)
    throw new Problem('GitHub 로그인은 MUMU 공식 사이트에서 사용할 수 있습니다.')
  if (!window.BroadcastChannel) throw new Problem('최신 브라우저에서 다시 시도하세요.')
  const popup = window.open('about:blank', '_blank', 'popup,width=660,height=780')
  if (!popup) throw new Problem('팝업 차단을 해제한 뒤 다시 시도하세요.')
  popup.opener = null
  const state = Array.from(crypto.getRandomValues(new Uint8Array(24)), x => x.toString(16).padStart(2, '0')).join('')
  const verifier = base64url(crypto.getRandomValues(new Uint8Array(32)))
  // The random, one-use channel matches the returned state without a cookie or local storage.
  const channel = new BroadcastChannel('mumu-login-' + state)
  const stop = AbortSignal.any([signal, AbortSignal.timeout(300_000)])
  try {
    const url = await authorizeUrl(state, verifier)
    stop.throwIfAborted()
    const code = await new Promise<string>((resolve, reject) => {
      stop.addEventListener('abort', () => reject(new Problem('로그인 시간이 지났습니다. 다시 시작하세요.')), {once: true})
      channel.onmessage = event => {
        channel.postMessage('received')
        const value = event.data?.code
        if (typeof value === 'string' && /^[A-Za-z0-9_-]{8,128}$/.test(value)) resolve(value)
        else reject(new Problem('GitHub 로그인을 완료하지 않았습니다.'))
      }
      popup.location.replace(url)
    })
    const response = await fetch(exchange, {
      method: 'POST', headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ code, verifier }), redirect: 'error', credentials: 'omit',
      cache: 'no-store', referrerPolicy: 'no-referrer', signal: AbortSignal.any([stop, AbortSignal.timeout(20_000)]),
    })
    if (response.ok) {
      const {token} = await response.json()
      if (typeof token === 'string' && token) return token
    }
    throw new Problem('GitHub 인증을 완료하지 못했습니다. 로그인을 다시 시도하세요.')
  } finally {
    channel.close()
    popup.close()
  }
}
