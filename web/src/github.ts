import { Problem } from './flow.ts'

export type Repo = { fullName: string; branch: string; visibility: string }

const bytes = (text: string) => new TextEncoder().encode(text)
const validSha = (value: unknown): value is string => typeof value === 'string' && /^[0-9a-f]{40}$/i.test(value)
const invalid = () => new Problem('GitHub 응답을 확인할 수 없습니다. 저장소에서 파일 상태를 확인하세요.')

async function request(token: string, signal: AbortSignal, route: string, body?: object, missingFile = false) {
  if (!/^[!-~]+$/.test(token)) throw new Problem('GitHub에 다시 로그인하세요.')
  const timeout = AbortSignal.timeout(45_000)
  try {
    const response = await fetch('https://api.github.com' + route, {
      method: body ? 'PUT' : 'GET',
      headers: {
        Authorization: 'Bearer ' + token, Accept: 'application/vnd.github+json',
        'X-GitHub-Api-Version': '2026-03-10',
        ...(body && { 'Content-Type': 'application/json' }),
      },
      body: body ? JSON.stringify(body) : undefined,
      signal: AbortSignal.any([signal, timeout]), redirect: 'error', cache: 'no-store',
      credentials: 'omit', referrerPolicy: 'no-referrer',
    })
    if (!response.ok) {
      void response.body?.cancel().catch(() => {})
      if (missingFile && response.status === 404) return null
      if (response.status === 401) throw new Problem('GitHub에 다시 로그인하세요.')
      if (response.status === 429 || response.headers.get('x-ratelimit-remaining') === '0')
        throw new Problem('GitHub 요청 한도를 초과했습니다. 잠시 후 다시 시도하세요.')
      if (response.status === 403 || response.status === 404)
        throw new Problem('GitHub 앱 설치 대상과 저장소 권한, 기본 브랜치를 확인하세요.')
      if (response.status === 409 || response.status === 422)
        throw new Problem('다른 버전이 있거나 브랜치가 보호되어 있습니다. GitHub에서 확인 후 새 파일명으로 저장하세요.')
      throw new Problem('GitHub 요청 실패 (' + response.status + ') · 저장소에서 파일 상태를 확인하세요.')
    }
    const data = await response.json()
    if (!data || typeof data !== 'object') throw invalid()
    return data
  } catch (error) {
    signal.throwIfAborted()
    if (error instanceof Problem) throw error
    throw new Problem('GitHub와 통신하지 못했습니다. 재시도 전 저장소에서 파일 상태를 확인하세요.')
  }
}

export async function getLogin(token: string, signal: AbortSignal): Promise<string> {
  const { login } = await request(token, signal, '/user')
  if (typeof login !== 'string' || !/^[\w-]+$/.test(login)) throw invalid()
  return login
}

// Advance page numbers on the original API route. Never follow a response URL with credentials.
async function list(token: string, signal: AbortSignal, route: string, key: 'installations' | 'repositories') {
  const items = []
  for (let page = 1; ; page++) {
    const data = await request(token, signal, route + '?per_page=100&page=' + page)
    if (!Array.isArray(data[key]) || !Number.isSafeInteger(data.total_count)) throw invalid()
    items.push(...data[key])
    if (!data[key].length || items.length >= data.total_count) return items
  }
}

function validRepo(fullName: string, branch: string) {
  return typeof fullName === 'string' && /^[\w-]+\/(?!\.{1,2}$)[\w.-]+$/.test(fullName)
    && typeof branch === 'string' && !!branch && !/[\s\p{Cc}\p{Cf}\p{Cs}]/u.test(branch)
}

export async function getRepos(token: string, signal: AbortSignal): Promise<Repo[]> {
  const installations = await list(token, signal, '/user/installations', 'installations')
  const result = new Map<string, Repo>()
  for (const app of installations) {
    if (!Number.isSafeInteger(app?.id) || app.id <= 0) throw invalid()
    if (app.suspended_at || (app.permissions?.contents && app.permissions.contents !== 'write')) continue
    const repos = await list(token, signal, '/user/installations/' + app.id + '/repositories', 'repositories')
    for (const repo of repos) {
      if (repo?.archived || repo?.disabled || repo?.permissions?.push === false) continue
      if (!validRepo(repo?.full_name, repo?.default_branch)) throw invalid()
      const visibility = ['public', 'private', 'internal'].includes(repo.visibility)
        ? repo.visibility : repo.private === true ? 'private' : 'public'
      result.set(repo.full_name, { fullName: repo.full_name, branch: repo.default_branch, visibility })
    }
  }
  return [...result.values()].sort((a, b) => a.fullName.localeCompare(b.fullName))
}

function target(repo: Repo, path: string) {
  if (!validRepo(repo.fullName, repo.branch)) throw invalid()
  const parts = path.split('/')
  if (parts.some(p => !p || p.startsWith('.') || p.endsWith('.') || p !== p.trim()
    || /[\\:*?"<>|#%\p{Cc}\p{Cf}\p{Cs}\p{Zl}\p{Zp}]/u.test(p) || bytes(p).length > 255))
    throw new Problem('경로에서 빈 이름, 숨김 폴더, 앞뒤 공백과 특수 문자를 제거하세요.')
  if (!/\.(flowproj|flow|mmd|mermaid|puml|pu|plantuml)$/i.test(path))
    throw new Problem('Flow, Mermaid, PlantUML 또는 .flowproj 확장자를 사용하세요.')
  const encoded = parts.map(encodeURIComponent).join('/')
  return {
    route: '/repos/' + repo.fullName + '/contents/' + encoded, encoded, name: parts.at(-1)!,
    limit: /\.flowproj$/i.test(path) ? 1024 * 1024 : 256 * 1024,
  }
}

const tooLarge = () => new Problem('GitHub에서는 문법 파일은 256 KiB, 프로젝트는 1 MiB까지 지원합니다.')

export async function readFile(token: string, repo: Repo, path: string, signal: AbortSignal): Promise<{ sha: string; file: File } | null> {
  const { route, name, limit } = target(repo, path)
  const data = await request(token, signal, route + '?ref=' + encodeURIComponent(repo.branch), undefined, true)
  if (!data) return null
  if (data.type !== 'file' || !validSha(data.sha) || data.path !== path || !Number.isSafeInteger(data.size)) throw invalid()
  if (data.size > limit) throw tooLarge()
  if (data.encoding !== 'base64' || typeof data.content !== 'string') throw invalid()
  const encoded = data.content.replace(/[\r\n]/g, '')
  if (encoded.length > Math.ceil(limit / 3) * 4) throw tooLarge()
  let binary: string
  try { binary = atob(encoded) } catch { throw invalid() }
  if (binary.length !== data.size) throw invalid()
  const raw = Uint8Array.from(binary, char => char.charCodeAt(0))
  try { new TextDecoder('utf-8', { fatal: true }).decode(raw) }
  catch { throw new Problem('UTF-8 형식으로 저장한 파일만 열 수 있습니다.') }
  return { sha: data.sha, file: new File([raw], name) }
}

export async function writeFile(token: string, repo: Repo, path: string, content: string, sha: string | undefined, signal: AbortSignal): Promise<{ sha: string; url: string }> {
  const { route, encoded, limit } = target(repo, path)
  if (sha !== undefined && !validSha(sha)) throw invalid()
  if (/\p{Cs}/u.test(content)) throw new Problem('문법에 잘못된 UTF-8 문자가 있습니다.')
  const raw = bytes(content)
  if (raw.length > limit) throw tooLarge()
  let binary = ''
  for (let i = 0; i < raw.length; i += 8192) binary += String.fromCharCode(...raw.subarray(i, i + 8192))
  // Without a prior blob SHA, GitHub rejects updates to existing files.
  const data = await request(token, signal, route, {
    message: sha ? 'Update MUMU diagram' : 'Create MUMU diagram',
    content: btoa(binary), branch: repo.branch, sha,
  })
  if (data.content?.path !== path || !validSha(data.content.sha) || !validSha(data.commit?.sha)) throw invalid()
  return { sha: data.content.sha, url: 'https://github.com/' + repo.fullName + '/blob/' + data.commit.sha + '/' + encoded }
}
