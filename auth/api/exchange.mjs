// Stateless GitHub App code exchange. No cookies, user profiles or refresh tokens.
const client = 'Iv23lizVoPvf1XWIzLlD'
const origin = 'https://losnah-think.github.io'
const redirect = origin + '/mumu/oauth/'

export default async function exchange(req, res) {
  res.setHeader('Cache-Control', 'private, no-store')
  res.setHeader('Vary', 'Origin')
  const fail = status => res.status(status).json({ error: 'login_unavailable' })
  if (req.headers.origin !== origin) return fail(403)
  res.setHeader('Access-Control-Allow-Origin', origin)
  res.setHeader('Access-Control-Allow-Methods', 'POST, OPTIONS')
  res.setHeader('Access-Control-Allow-Headers', 'Content-Type')
  if (req.method === 'OPTIONS') return res.status(204).end()
  if (req.method !== 'POST') return fail(405)
  const secret = process.env.MUMU_GITHUB_CLIENT_SECRET
  if (!secret) return fail(503)
  if (!/^application\/json($|;)/i.test(req.headers['content-type'] || '')) return fail(415)
  if (Number(req.headers['content-length']) > 512) return fail(413)
  const { code, verifier } = req.body || {}
  if (typeof code !== 'string' || !/^[A-Za-z0-9_-]{8,128}$/.test(code)
    || typeof verifier !== 'string' || !/^[A-Za-z0-9_-]{43}$/.test(verifier)
    || Object.keys(req.body).length !== 2) return fail(400)
  try {
    const response = await fetch('https://github.com/login/oauth/access_token', {
      method: 'POST', redirect: 'error', signal: AbortSignal.timeout(10000),
      headers: { Accept: 'application/json' },
      body: new URLSearchParams({ client_id: client, client_secret: secret,
        code, code_verifier: verifier, redirect_uri: redirect }),
    })
    if (!response.ok) return fail(502)
    const result = await response.json()
    if (!result.access_token || result.error) return fail(401)
    return res.status(200).json({ token: result.access_token })
  } catch { return fail(502) }
}
