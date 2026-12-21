import { useEffect, useRef, useState } from 'react'
import { CircleCheck, ExternalLink, FolderOpen, LoaderCircle, LogIn, RefreshCw, Save } from 'lucide-react'
import { Problem, report } from './flow'
import { getLogin, getRepos, readFile, writeFile, type Repo } from './github'
import { install, login } from './login'
import './github.css'

export type GithubSession = {
  token: string; login: string; repos: Repo[]
  last?: { repo: string; branch: string; path: string; sha: string }
}
type Props = {
  session?: GithubSession; update: (session?: GithubSession)=>void
  flow: string; ext: string; title: string
  project: ()=>Promise<string>; open: (file: File, signal: AbortSignal)=>Promise<void>
  saved: (all: boolean)=>void
}
const privacy = (repo: Repo) => repo.visibility==='private'?'비공개':repo.visibility==='internal'?'조직 내부':'공개'

export default function GitHubPanel({session, update, flow, ext, title, project, open, saved}: Props) {
  const [name, select] = useState(session?.last?.repo ?? '')
  const [file, setFile] = useState(session?.last?.path ?? 'diagrams/' + (title.replace(/[^\p{L}\p{N}_-]+/gu, '-').slice(0,80) || 'diagram') + '.' + ext)
  const [task, setTask] = useState('')
  const [error, setError] = useState('')
  const [result, setResult] = useState('')
  const active = useRef<AbortController | null>(null)
  useEffect(() => () => active.current?.abort(), [])
  const repo = session?.repos.find(r=>r.fullName===name)
  const all = /\.flowproj$/i.test(file.trim())

  async function run(action: string, fn:(signal:AbortSignal)=>Promise<void>) {
    if (active.current) return
    const request = new AbortController()
    active.current=request
    setTask(action)
    setError('')
    setResult('')
    try { await fn(request.signal) }
    catch (e) { if (!request.signal.aborted) setError(report(e).message) }
    finally { active.current=null; setTask('') }
  }

  async function connect(signal: AbortSignal) {
    const token = session?.token ?? await login(signal)
    const account = await getLogin(token,signal)
    const repos = await getRepos(token,signal)
    signal.throwIfAborted()
    update({ ...session, token, login:account, repos })
    if (!repos.some(item=>item.fullName===name)) select('')
  }

  async function transfer(signal: AbortSignal, writing: boolean) {
    if (!session || !repo) return
    const {token,last} = session
    const path = file.trim()
    if (writing && !all && !path.toLowerCase().endsWith('.'+ext))
      throw new Problem('현재 페이지는 .'+ext+'로, 전체 프로젝트는 .flowproj로 저장하세요.')
    const remote = await readFile(token,repo,path,signal)
    signal.throwIfAborted()
    const target = {repo:name,branch:repo.branch,path}
    if (!writing) {
      if (!remote) throw new Problem('기본 브랜치에 해당 파일이 없습니다.')
      await open(remote.file, signal)
      update({...session,last:{...target,sha:remote.sha}})
      return
    }

    const same = last && last.repo===name && last.branch===repo.branch && last.path===path
    if (same && last.sha!==remote?.sha) throw new Problem('GitHub 파일이 변경됐습니다. 다른 이름으로 저장하거나 최신 파일을 다시 여세요.')
    if (remote && !same) throw new Problem('이미 있는 파일입니다. 다른 이름을 쓰거나 먼저 GitHub에서 열어 편집하세요.')
    const content = all ? await project() : flow
    signal.throwIfAborted()
    const note = all ? '원본과 근거 행이 포함된 전체 프로젝트' : '주석이 포함된 현재 페이지 원문'
    const question = [name+' · '+privacy(repo)+' · '+repo.branch, path, '', note+'을 GitHub에 '+(remote?'변경 커밋으로':'새 파일로')+' 저장할까요?']
    if (repo.visibility==='public') question.push('누구나 파일과 변경 이력을 볼 수 있습니다.')
    if (!window.confirm(question.join('\n'))) return
    const done = await writeFile(token,repo,path,content,remote?.sha,signal)
    signal.throwIfAborted()
    update({...session,last:{...target,sha:done.sha}})
    saved(all)
    setResult(done.url)
  }

  const pending = !!task
  return <section className="github-panel" aria-label="GitHub 파일">
    {!session ? <>
      <div className="gh-info"><img src={import.meta.env.BASE_URL + 'mumu-avatar.png'} width="52" height="52" alt="MUMU Diagram"/><p>작업 중인 문서는 브라우저에 남습니다. 저장할 때 선택한 파일만 GitHub로 직접 전송합니다.</p></div>
      <p>GitHub에 로그인한 뒤 MUMU Diagram 앱을 설치할 저장소를 선택하세요. 선택한 저장소의 파일 읽기와 쓰기 권한이 필요합니다.</p>
      <small>인증 코드는 로그인 함수에서 교환하고, 접근 토큰은 이 탭의 메모리에만 둡니다. 새로고침하면 다시 로그인해야 합니다.</small>
      {location.origin==='https://losnah-think.github.io'
        ? <button className="primary" disabled={pending} onClick={()=>void run('로그인 대기 중',connect)}><LogIn/>GitHub 로그인</button>
        : <a href="https://losnah-think.github.io/mumu/?edit" target="_blank" rel="noopener noreferrer">GitHub 로그인은 공식 편집기에서 이용하세요 ↗</a>}
    </> : <>
      <div className="row">
        <strong>@{session.login}</strong>
        <button className="link" disabled={pending} onClick={()=>{update();select('');setResult('');setError('')}}>연결 해제</button>
      </div>
      <div className="row">
        <a href={install} target="_blank" rel="noopener noreferrer">앱 설치 · 저장소 선택 <ExternalLink/></a>
        <button className="link" disabled={pending} onClick={()=>void run('저장소 확인 중',connect)}><RefreshCw/>저장소 새로고침</button>
      </div>
      {!session.repos.length ? <p className="gh-info">연결된 저장소가 없습니다. 앱 설치에서 Only select repositories를 선택하고 저장소를 지정한 뒤 목록을 새로고침하세요.</p> : <>
        <label>저장소
          <select disabled={pending} value={name} onChange={e=>{select(e.target.value); setResult('');setError('')}}>
            <option value="">저장소 선택</option>
            {session.repos.map(r=><option key={r.fullName} value={r.fullName}>{r.fullName} · {privacy(r)}</option>)}
          </select>
        </label>
        <label>파일 경로
          <input autoComplete="off" disabled={pending} spellCheck={false} value={file} onChange={e=>{setFile(e.target.value);setError('');setResult('')}}/>
        </label>
        <div className="gh-formats">{[ext,'flowproj'].map((suffix,i)=>
          <button key={suffix} className="link" disabled={pending} aria-pressed={file.endsWith('.'+suffix)}
            onClick={()=>{setFile(file.replace(/\.[^/.]*$/,'')+'.'+suffix);setError('');setResult('')}}>
            {i?'전체 프로젝트':'현재 페이지'} (.{suffix})
          </button>)}</div>
        <small>{all?'원본 파일, 전체 페이지와 근거 행 포함 · 최대 1 MiB':'현재 페이지 문법과 주석 포함 · 최대 256 KiB'}</small>
        {repo && <p className={repo.visibility==='public'?'gh-public':'gh-target'}>{privacy(repo)} 저장소 · {repo.branch} 브랜치{repo.visibility==='public' && ' · 누구나 변경 이력을 볼 수 있습니다.'}</p>}
        <div className="row">
          <button className="secondary" disabled={pending||!repo||!file.trim()} onClick={()=>void run('불러오는 중',s=>transfer(s,false))}><FolderOpen/>열기</button>
          <button className="primary" disabled={pending||!repo||!file.trim()} onClick={()=>void run('저장 확인 중',s=>transfer(s,true))}><Save/>GitHub에 저장</button>
        </div>
      </>}
    </>}
    {task && <div role="status" className="row"><span><LoaderCircle className="spinner"/> {task}</span>
      {task==='로그인 대기 중' && <button onClick={()=>active.current?.abort()}>로그인 취소</button>}</div>}
    {error && <p role="alert" className="error">{error}</p>}
    {result && <a href={result} target="_blank" rel="noopener noreferrer"><CircleCheck/>저장 완료 · GitHub에서 확인 <ExternalLink/></a>}
  </section>
}
