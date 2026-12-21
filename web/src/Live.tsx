import { useEffect, useReducer, useRef, useState } from 'react'
import { CircleAlert, CircleCheck, CirclePause, CloudOff, FolderOpen, LoaderCircle, RefreshCw } from 'lucide-react'
import { formatOf, isExternal } from './flow'
import type { Preview } from './flow'
import {
  LiveError, addressWithoutToken, changedNodes, getChanges, getFile, liveLink, livePort, liveToken,
  needsSave, nextPath, postView, putFile, retryDelay, servedLocally,
} from './live.ts'
import type { Changes, FileBody, FileEntry, Selection } from './live.ts'
import './live.css'

type Status = 'off' | 'badport' | 'notoken' | 'connecting' | 'online' | 'offline' | 'denied'
type Host = {
  flow: string
  ready: boolean
  error: boolean
  result?: Preview
  open: (source: string, name: string) => void
  update: (source: string, compare: boolean) => void
  notify: (message: string) => void
  confirm: () => boolean
}

const params = new URLSearchParams(location.search)
const requested = params.has('live')
const port = livePort(params.get('live'))
function storage() { try { return sessionStorage } catch { return undefined } }
const token = port ? liveToken(port, location.hash, storage()) : ''
if (requested && location.hash) history.replaceState(history.state, '', addressWithoutToken(location.href))
const link = port && token ? liveLink(port, token) : undefined
const initial: Status = !requested ? 'off' : !port ? 'badport' : !token ? 'notoken' : 'connecting'
const reasons: Partial<Record<Status, string>> = {
  badport: '연결 안 함 · 잘못된 포트 · 에이전트에서 open_canvas 다시 실행',
  notoken: '접속 토큰 없음 · 에이전트에서 open_canvas 다시 실행',
}

// Chrome holds the first request from a public page to this computer until its permission prompt is answered.
function useLocalAccess() {
  const [access, setAccess] = useState('')
  useEffect(() => {
    if (!requested || servedLocally(location.hostname) || !navigator.permissions) return
    let permission: PermissionStatus | undefined
    let gone = false
    const read = () => permission && setAccess(permission.state)
    void (async () => {
      // Newer Chrome names the loopback permission separately; other browsers reject both names.
      for (const name of ['loopback-network', 'local-network-access']) {
        try { permission = await navigator.permissions.query({ name: name as PermissionName }); break } catch { /* unknown name */ }
      }
      if (gone || !permission) return
      read()
      permission.addEventListener('change', read)
    })()
    return () => { gone = true; permission?.removeEventListener('change', read) }
  }, [])
  return access
}

const nodesOf = (result?: Preview) => result && !isExternal(result) && !result.diagram.view ? result.diagram.nodes : []
const nameOf = (path: string) => path.split('/').at(-1) ?? path

export function useLive(host: Host) {
  const app = useRef(host)
  app.current = host
  const [status, setStatus] = useState<Status>(initial)
  const [reason, setReason] = useState(reasons[initial] ?? '')
  const [workspace, setWorkspace] = useState('')
  const [files, setFiles] = useState<FileEntry[]>()
  const [path, setPath] = useState<string>()
  const [paused, setPaused] = useState(false)
  const [conflict, setConflict] = useState<FileBody>()
  const [saving, setSaving] = useState(false)
  const [rejected, setRejected] = useState<{ source: string; message: string }>()
  const [highlight, setHighlight] = useState<string[]>()
  const [, bump] = useReducer((n: number) => n + 1, 0)
  const access = useLocalAccess()
  const s = useRef({
    path: undefined as string | undefined, rev: '', synced: undefined as string | undefined, inflight: undefined as string | undefined,
    focus: -1, paused: false, gen: 0, view: '', before: undefined as { id: string; label: string }[] | undefined, expect: '',
    stop: new AbortController(), poll: new AbortController(), wake: () => {}, viewTimer: 0, flash: 0,
  }).current

  const attached = !!path && !paused
  const unsaved = attached && s.synced !== undefined && host.flow !== s.synced

  function sync(rev: string, source: string) {
    s.rev = rev
    s.synced = source
    bump()
  }

  function suspend(message: string) {
    s.paused = true
    s.gen++
    s.before = undefined
    setPaused(true)
    setConflict(undefined)
    setHighlight(undefined)
    if (message) app.current.notify(message)
  }

  function fail(error: unknown) {
    if (s.stop.signal.aborted) return
    if (!(error instanceof LiveError)) return app.current.notify('처리 안 됨 · 편집기 오류 · 새로고침 후 다시 시도')
    if (error.kind === 'denied') {
      setStatus('denied')
      setReason(error.message)
    } else if (error.kind === 'offline') {
      setStatus('offline')
      s.poll.abort()
    } else if (error.kind === 'missing') suspend('연결 일시 중지 · ' + error.message)
    else app.current.notify(error.message)
  }

  async function openFile(target: string) {
    const gen = ++s.gen
    const body = await getFile(link!, target, s.stop.signal)
    if (gen !== s.gen) return
    s.path = target
    s.paused = false
    s.before = undefined
    sync(body.rev, body.source)
    setPath(target)
    setPaused(false)
    setConflict(undefined)
    setRejected(undefined)
    setHighlight(undefined)
    app.current.open(body.source, nameOf(target))
    view(null)
  }

  function apply(body: FileBody) {
    const { flow, ready, result } = app.current
    const compare = ready && formatOf(body.source) === formatOf(flow)
    s.before = compare ? nodesOf(result) : undefined
    s.expect = body.source
    sync(body.rev, body.source)
    setConflict(undefined)
    app.current.update(body.source, compare)
  }

  async function refresh() {
    const at = s.path!, gen = s.gen
    const body = await getFile(link!, at, s.stop.signal)
    if (gen !== s.gen || s.path !== at || body.rev === s.rev) return
    const { flow } = app.current
    // The echo of our own save, or text the editor already holds, is not a remote change.
    if (body.source === s.inflight || body.source === flow) {
      setConflict(undefined)
      return sync(body.rev, body.source)
    }
    if (flow !== s.synced) return setConflict(body)
    apply(body)
  }

  async function receive(changes: Changes) {
    setWorkspace(changes.workspace)
    setFiles(changes.files)
    const target = nextPath(changes, s.path, s.focus)
    if (changes.focus) s.focus = Math.max(s.focus, changes.focus.seq)
    if (s.paused) return
    if (target && target !== s.path) {
      if (!s.path || app.current.flow === s.synced) return openFile(target)
      app.current.notify('파일 전환 안 함 · 저장하지 않은 편집 있음 · 에이전트가 ' + target + ' 표시 요청')
    }
    if (!s.path) return
    const entry = changes.files.find(file => file.path === s.path)
    if (!entry) return suspend('연결 일시 중지 · 작업 폴더에 ' + s.path + ' 없음 · 다른 파일 선택')
    if (entry.rev !== s.rev) await refresh()
  }

  useEffect(() => {
    if (!link) return
    const { signal } = s.stop
    void (async () => {
      let since: number | undefined, failures = 0
      while (!signal.aborted) {
        try {
          s.poll = new AbortController()
          const changes = await getChanges(link, since, AbortSignal.any([signal, s.poll.signal]))
          failures = 0
          setStatus('online')
          if (!changes) continue
          await receive(changes).catch(error => {
            if (error instanceof LiveError && (error.kind === 'offline' || error.kind === 'denied')) throw error
            fail(error)
          })
          since = changes.seq
        } catch (error) {
          if (signal.aborted) return
          if (error instanceof LiveError && error.kind === 'denied') return fail(error)
          failures++
          // Ask for the full state after a failure so the first reply does not wait for the next change.
          since = undefined
          setStatus('offline')
          await new Promise<void>(done => {
            const finish = () => {
              clearTimeout(timer)
              signal.removeEventListener('abort', finish)
              done()
            }
            const timer = setTimeout(finish, retryDelay(failures))
            s.wake = finish
            signal.addEventListener('abort', finish)
          })
          s.wake = () => {}
        }
      }
    })()
    return () => {
      s.stop.abort()
      clearTimeout(s.viewTimer)
    }
  }, [])

  const plan = attached && status === 'online' && !conflict && !saving
    ? needsSave({ flow: host.flow, synced: s.synced, ready: host.ready, rejected: rejected?.source }) : 'none'

  useEffect(() => {
    if (plan !== 'save') return
    const value = host.flow
    const timer = setTimeout(() => void save(value), 500)
    return () => clearTimeout(timer)
  }, [plan, host.flow])

  async function save(value: string) {
    if (app.current.flow !== value || s.paused || !s.path) return
    const at = s.path, gen = s.gen
    s.inflight = value
    setSaving(true)
    try {
      const result = await putFile(link!, at, value, s.rev, s.stop.signal)
      if (gen !== s.gen) return
      if (result.kind === 'saved') sync(result.rev, value)
      else if (result.kind === 'conflict') setConflict({ path: at, rev: result.rev, source: result.source })
      else {
        setRejected({ source: value, message: '저장 안 함 · ' + result.message + (result.line ? ' · ' + result.line + '행' : '') })
      }
    } catch (error) {
      if (gen !== s.gen) return
      if (error instanceof LiveError && error.kind === 'server') setRejected({ source: value, message: error.message })
      else fail(error)
    } finally {
      s.inflight = undefined
      setSaving(false)
    }
  }

  useEffect(() => {
    if (!s.before || !host.ready || host.flow !== s.expect) return
    const ids = changedNodes(s.before, nodesOf(host.result))
    s.before = undefined
    if (!ids.length) return
    setHighlight(ids)
    clearTimeout(s.flash)
    s.flash = window.setTimeout(() => setHighlight(undefined), 1600)
  }, [host.ready, host.flow, host.result])

  function view(selection: Selection) {
    if (!link) return
    clearTimeout(s.viewTimer)
    s.viewTimer = window.setTimeout(() => {
      if (!s.path || s.paused) return
      const key = JSON.stringify([s.path, selection])
      if (key === s.view) return
      s.view = key
      postView(link, s.path, selection, s.stop.signal).catch(() => { s.view = '' })
    }, 150)
  }

  function choose(target: string) {
    if (target === s.path && !s.paused) return
    if (!app.current.confirm()) return
    openFile(target).catch(fail)
  }

  function keepMine() {
    if (!conflict) return
    s.rev = conflict.rev
    setConflict(undefined)
    setRejected(undefined)
  }

  return {
    active: requested, status, reason, workspace, files, path, paused, conflict, saving, highlight, access,
    refused: rejected?.source === host.flow ? rejected.message : '',
    attached, unsaved, plan,
    blank: requested && !path && !paused,
    pause: () => { if (requested && !s.paused) suspend('') },
    view, choose, keepMine,
    takeLatest: () => conflict && apply(conflict),
    reopen: () => s.path && choose(s.path),
    reconnect: () => s.wake(),
  }
}

type Live = ReturnType<typeof useLive>

function saveLabel(live: Live, error: boolean) {
  if (!live.attached || live.status !== 'online') return ''
  if (live.conflict) return '저장 안 함 · 충돌'
  if (live.refused) return live.refused
  if (live.plan === 'wait' && error) return '저장 대기 · 문법 오류'
  return live.saving || live.unsaved ? '저장 중' : '저장됨'
}

export function LiveStatus({ live, error }: { live: Live; error: boolean }) {
  if (!live.active) return null
  const { status, paused, path, files } = live
  const saved = saveLabel(live, error)
  const icon = status === 'connecting' ? <LoaderCircle className="spinner" />
    : status === 'online' ? (paused ? <CirclePause /> : <CircleCheck />)
    : status === 'offline' ? <CloudOff /> : <CircleAlert />
  const label = status === 'connecting' ? (live.access === 'prompt' ? '브라우저 권한 허용 대기' : '연결 중')
    : status === 'online' ? '연결됨 · ' + live.workspace
    : status === 'offline' ? (live.access === 'denied' ? '연결 안 함 · 브라우저 권한 차단' : '연결 끊김') : live.reason
  return <div className={'live live-' + status}>
    <span role="status" className="live-state" title={label}>{icon}<span>{label}</span>{saved && <small>{saved}</small>}</span>
    {status === 'offline' && <button className="secondary" onClick={live.reconnect}><RefreshCw /><span>다시 연결</span></button>}
    {paused && path && <button className="secondary" onClick={live.reopen}><FolderOpen /><span>연결 일시 중지 · {nameOf(path)} 다시 열기</span></button>}
    {!!files?.length && <label className="live-file">
      <span>작업 폴더 파일</span>
      <select value={paused ? '' : path ?? ''} onChange={event => live.choose(event.target.value)}>
        {(paused || !path) && <option value="" disabled>파일 선택</option>}
        {files.map(file => <option key={file.path} value={file.path}>{file.path}</option>)}
      </select>
    </label>}
    {live.conflict && <div role="alert" className="live-conflict">
      <p>저장 안 함 · 에이전트가 같은 파일을 바꿈 · 내 편집 유지 또는 최신본 받기 선택</p>
      <div className="row">
        <button className="secondary" onClick={live.keepMine}>내 편집 유지</button>
        <button className="primary" onClick={live.takeLatest}>최신본 받기</button>
      </div>
    </div>}
  </div>
}

export function LiveEmpty({ live }: { live: Live }) {
  const { status, files } = live
  // Files without an open document means the first file is still loading.
  const waiting = status === 'connecting' || (status === 'online' && files?.length !== 0)
  return <main className="live-empty">
    <section role="status">
      {waiting && live.access === 'prompt' ? <>
        <CircleAlert />
        <h2>브라우저 권한 허용 대기</h2>
        <p>주소창 아래 권한 요청에서 허용 선택 · 이 컴퓨터에서 실행 중인 mumu mcp와 연결하는 요청</p>
      </> : waiting ? <>
        <LoaderCircle className="spinner" />
        <h2>작업 폴더 불러오는 중</h2>
      </> : status === 'offline' && live.access === 'denied' ? <>
        <CloudOff />
        <h2>연결 안 함 · 브라우저가 이 컴퓨터 연결을 차단</h2>
        <p>주소창 왼쪽 사이트 설정에서 로컬 네트워크 접근 허용 후 다시 연결</p>
        <button className="secondary" onClick={live.reconnect}><RefreshCw />다시 연결</button>
      </> : status === 'offline' ? <>
        <CloudOff />
        <h2>연결 끊김 · mumu mcp 응답 없음</h2>
        <p>에이전트 실행 상태 확인 · 자동 재시도 중</p>
        <button className="secondary" onClick={live.reconnect}><RefreshCw />다시 연결</button>
      </> : status === 'online' ? <>
        <FolderOpen />
        <h2>작업 폴더에 다이어그램 파일 없음</h2>
        <p>{live.workspace} 폴더에 .flow, .mmd, .puml 파일 없음 · 새 파일은 에이전트만 만듦</p>
        <p>다음 행동: 에이전트에 그리기 요청 · 예: 「결제 흐름을 구현하면서 MUMU에 그려 줘」</p>
      </> : <>
        <CircleAlert />
        <h2>{live.reason}</h2>
        <p>접속 토큰은 에이전트가 연 탭에만 보관 · 복사한 주소나 다른 탭으로는 연결 안 함</p>
      </>}
    </section>
  </main>
}
