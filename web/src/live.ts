export type FileEntry = { path: string; rev: string; title: string; kind: string | null }
export type Changes = { seq: number; workspace: string; files: FileEntry[]; focus: { path: string; seq: number } | null }
export type FileBody = { path: string; rev: string; source: string }
export type Selection = { id: string; label: string; line: number } | null
export type SaveResult =
  | { kind: 'saved'; rev: string }
  | { kind: 'conflict'; rev: string; source: string }
  | { kind: 'invalid'; message: string; line?: number }
export type Link = { base: string; token: string }
type Storage = { getItem(key: string): string | null; setItem(key: string, value: string): void }
type Kind = 'denied' | 'offline' | 'missing' | 'format' | 'server'

export class LiveError extends Error {
  kind: Kind
  constructor(kind: Kind, message: string) {
    super(message)
    this.kind = kind
  }
}

const tokenPattern = /^[0-9a-fA-F]{64}$/
const revPattern = /^[0-9a-f]{16}$/
const limit = 1024 * 1024
const malformed = () => new LiveError('format', '응답 형식 오류 · 편집기와 mumu 버전 불일치 · mumu 업데이트 확인')

export function livePort(value: string | null): number | undefined {
  if (!value || !/^[1-9]\d{0,4}$/.test(value)) return undefined
  const port = Number(value)
  return port <= 65535 ? port : undefined
}

export function liveToken(port: number, hash: string, storage?: Storage): string {
  const key = 'mumu.live.' + port
  const fresh = hash.startsWith('#') ? hash.slice(1) : ''
  if (tokenPattern.test(fresh)) {
    try { storage?.setItem(key, fresh) } catch { /* Storage can be disabled. The token still works for this page. */ }
    return fresh
  }
  let kept: string | null = null
  try { kept = storage?.getItem(key) ?? null } catch { kept = null }
  return kept && tokenPattern.test(kept) ? kept : ''
}

export function addressWithoutToken(href: string) {
  const url = new URL(href)
  url.hash = ''
  return url.pathname + url.search
}

export function liveLink(port: number, token: string): Link {
  if (livePort(String(port)) !== port || !tokenPattern.test(token)) throw new LiveError('denied', '연결 안 함 · 포트 또는 접속 토큰 형식 오류 · 에이전트에서 open_canvas 다시 실행')
  return { base: 'http://127.0.0.1:' + port, token }
}

export function validPath(path: unknown): path is string {
  return typeof path === 'string' && path.length <= 4096 && /\.(flow|mmd|mermaid|puml|plantuml|pu)$/i.test(path) &&
    path.split('/').every(part => !!part && !part.startsWith('.') && !/[\\\u0000-\u001f\u007f]/.test(part))
}

const isObject = (value: unknown): value is Record<string, unknown> => typeof value === 'object' && value !== null && !Array.isArray(value)
const isSeq = (value: unknown): value is number => Number.isSafeInteger(value) && (value as number) >= 0
const isRev = (value: unknown): value is string => typeof value === 'string' && revPattern.test(value)
const text = (value: unknown) => typeof value === 'string' ? value.replace(/[\u0000-\u001f\u007f]+/g, ' ').trim().slice(0, 300) : ''

async function readJson(response: Response): Promise<unknown> {
  const reader = response.body?.getReader()
  if (!reader) throw malformed()
  const decoder = new TextDecoder()
  let size = 0, body = ''
  while (true) {
    const chunk = await reader.read()
    if (chunk.done) break
    size += chunk.value.byteLength
    if (size > limit) {
      void reader.cancel().catch(() => {})
      throw new LiveError('format', '응답 크기 초과 · 1 MiB 제한 · 파일 크기 확인')
    }
    body += decoder.decode(chunk.value, { stream: true })
  }
  try { return JSON.parse(body + decoder.decode()) } catch { throw malformed() }
}

async function send(link: Link, method: string, route: string, query: Record<string, string>, signal: AbortSignal, body?: unknown, wait = 15_000) {
  const url = new URL(route, link.base)
  for (const [key, value] of Object.entries(query)) url.searchParams.set(key, value)
  const headers = new Headers({ Accept: 'application/json', Authorization: 'Bearer ' + link.token })
  if (body !== undefined) headers.set('Content-Type', 'application/json')
  let response: Response
  try {
    response = await fetch(url.href, {
      method, headers, body: body === undefined ? undefined : JSON.stringify(body),
      signal: AbortSignal.any([signal, AbortSignal.timeout(wait)]),
      credentials: 'omit', redirect: 'error', cache: 'no-store', referrerPolicy: 'no-referrer',
    })
  } catch {
    signal.throwIfAborted()
    throw new LiveError('offline', '연결 끊김 · mumu mcp 응답 없음 · 에이전트 실행 상태 확인')
  }
  const { status } = response
  if (![200, 404, 409, 422].includes(status)) {
    void response.body?.cancel().catch(() => {})
    if (status === 204) return { status, data: undefined }
    if (status === 401) throw new LiveError('denied', '연결 거절 · 접속 토큰 만료 · 에이전트에서 open_canvas 다시 실행')
    if (status === 403) throw new LiveError('denied', '연결 거절 · 편집기 주소 불일치 · 에이전트에서 open_canvas 다시 실행')
    if (status === 413) throw new LiveError('server', '저장 안 함 · 256 KiB 초과 · 문서 크기 줄이기')
    throw new LiveError('server', '처리 안 됨 · mumu mcp 오류 ' + status + ' · 잠시 후 다시 시도')
  }
  return { status, data: await readJson(response) }
}

const missing = () => new LiveError('missing', '파일 없음 · 작업 폴더에서 삭제 또는 이동됨 · 다른 파일 선택')
function checkPath(path: string) {
  if (!validPath(path)) throw new LiveError('missing', '파일 경로 오류 · 작업 폴더 안의 다이어그램 파일만 가능 · 다른 파일 선택')
}

function parseChanges(data: unknown): Changes {
  if (!isObject(data) || !isSeq(data.seq) || typeof data.workspace !== 'string' || !Array.isArray(data.files)) throw malformed()
  const files = data.files.map(item => {
    if (!isObject(item) || !validPath(item.path) || !isRev(item.rev) || typeof item.title !== 'string' ||
      !(item.kind === null || typeof item.kind === 'string')) throw malformed()
    return { path: item.path, rev: item.rev, title: item.title, kind: item.kind }
  })
  const { focus } = data
  if (focus !== null && (!isObject(focus) || !validPath(focus.path) || !isSeq(focus.seq))) throw malformed()
  return { seq: data.seq, workspace: data.workspace, files, focus: focus && { path: focus.path as string, seq: focus.seq as number } }
}

export async function getChanges(link: Link, since: number | undefined, signal: AbortSignal): Promise<Changes | null> {
  const { status, data } = await send(link, 'GET', '/v1/changes', since === undefined ? {} : { since: String(since) }, signal, undefined, 40_000)
  if (status === 204) return null
  if (status !== 200) throw malformed()
  return parseChanges(data)
}

export async function getFile(link: Link, path: string, signal: AbortSignal): Promise<FileBody> {
  checkPath(path)
  const { status, data } = await send(link, 'GET', '/v1/file', { path }, signal)
  if (status === 404) throw missing()
  if (status !== 200 || !isObject(data) || data.path !== path || !isRev(data.rev) || typeof data.source !== 'string') throw malformed()
  return { path, rev: data.rev, source: data.source }
}

export async function putFile(link: Link, path: string, source: string, base: string, signal: AbortSignal): Promise<SaveResult> {
  checkPath(path)
  const { status, data } = await send(link, 'PUT', '/v1/file', { path }, signal, { source, base })
  if (status === 404) throw missing()
  if (!isObject(data)) throw malformed()
  if (status === 200 && isRev(data.rev)) return { kind: 'saved', rev: data.rev }
  if (status === 409 && isRev(data.rev) && typeof data.source === 'string') {
    // The file already holds this text, for example after a save whose reply was lost.
    return data.source === source ? { kind: 'saved', rev: data.rev } : { kind: 'conflict', rev: data.rev, source: data.source }
  }
  if (status === 422) {
    const line = Number.isSafeInteger(data.line) && (data.line as number) > 0 ? data.line as number : undefined
    return { kind: 'invalid', message: text(data.error) || '문법 오류', line }
  }
  throw malformed()
}

export async function postView(link: Link, path: string, selection: Selection, signal: AbortSignal) {
  checkPath(path)
  const { status } = await send(link, 'POST', '/v1/view', {}, signal, { path, selection })
  if (status !== 204) throw malformed()
}

// A page served from this computer reaches the bridge without the browser's local network prompt.
export function servedLocally(hostname: string) {
  return /^(localhost|127\.0\.0\.1|\[::1\])$|\.localhost$/.test(hostname)
}

export function retryDelay(failures: number) {
  return [1000, 2000, 5000][Math.min(Math.max(failures, 1), 3) - 1]
}

export function needsSave(state: { flow: string; synced?: string; ready: boolean; rejected?: string }): 'none' | 'wait' | 'save' {
  const { flow, synced, ready, rejected } = state
  if (synced === undefined || flow === synced || flow === rejected) return 'none'
  return ready ? 'save' : 'wait'
}

export function nextPath(changes: Changes, current: string | undefined, seen: number) {
  const { focus, files } = changes
  const known = (path?: string) => !!path && files.some(file => file.path === path)
  if (!current) return known(focus?.path) ? focus!.path : files[0]?.path
  if (focus && focus.seq > seen && focus.path !== current && known(focus.path)) return focus.path
  return current
}

export function changedNodes(before: { id: string; label: string }[], after: { id: string; label: string }[]) {
  const labels = new Map(before.map(node => [node.id, node.label]))
  return after.filter(node => labels.get(node.id) !== node.label).map(node => node.id)
}
