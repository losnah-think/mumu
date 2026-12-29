import { useEffect, useMemo, useRef, useState } from 'react'
import {
  PanelsTopLeft, Files, Presentation, Plus, Copy, Trash2, BookOpen, Braces, Monitor, Check, ChevronDown, CircleAlert, CircleCheck, FileJson, Workflow,
  Download, FileCode2, FileImage, FolderOpen, GitCompareArrows,
  Layers, LoaderCircle, Save, TriangleAlert, X, Sparkles, GitBranch, BookOpenText,
} from 'lucide-react'
import {
  acceptedFiles, download, editOriginal, editorText, formatOf, formats, isExternal,
  exchange, downloadFile, savePng, kinds, largeFlow, preview, Problem, readFlow, report, restoreText, sourceExtension,
} from './flow'
import type { Page, ExportType, Format, Kind, Preview } from './flow'
import Board from './Board'
import LocalAI from './LocalAI'
import SyntaxGuide from './SyntaxGuide'
import GitHubPanel, { type GithubSession } from './GitHubPanel'
import Workbench from './Workbench'
import {issueTitle} from './issues'
import {encodeProject, isArchify, isXml, openFiles, pageInputs, updateOriginal, verifyDrawio} from './project'
import type {Original} from './project'
import { Quality } from './Tools'
import type { Audit, Profile } from './Tools'
import { SourceRange } from './SourceDiagram'
import { Editor } from './Editor'
import { initialFlow, starters } from './examples'
import { LiveEmpty, LiveStatus, useLive } from './Live.tsx'
import './style.css'

type Panel = 'workbench' | 'reader' | 'compare' | 'syntax' | 'help' | 'pages' | 'quality' | 'ai' | 'github' | null
type Version = { flow: string; name: string }
type Frame = { flow: string; data: Preview }

const guide = new URLSearchParams(location.search).get('guide')
const startGuide = guide === 'formula' || guide === 'js' ? guide : undefined

export default function App() {
  const [flow, setFlow] = useState(initialFlow)
  const latest = useRef(flow)
  const [book, setBook] = useState<{ pages: Page[]; index: number; changed: boolean }>()
  const [files, setFiles] = useState<Original[]>([])
  const [reader, setReader] = useState('')
  const [fileName, setFileName] = useState('')
  const [saved, setSaved] = useState(flow)
  const [source, setSource] = useState<string[]>([])
  const [previous, setPrevious] = useState<Version>()
  const [final, setFinal] = useState<Frame>()
  const [first, setFirst] = useState<Frame>()
  const [error, setError] = useState<Problem>()
  const [pending, setPending] = useState(true)
  const [message, notify] = useState('')
  const [expanded, expand] = useState(false)
  const [changes, showChanges] = useState(false)
  const [panel, openPanel] = useState<Panel>(startGuide ? 'syntax' : null)
  const [github, setGithub] = useState<GithubSession>()
  const [busy, setBusy] = useState(false)
  const [audit, showAudit] = useState<Audit>()
  const [epoch, reset] = useState(0)
  const input = useRef<HTMLTextAreaElement>(null)
  const upload = useRef<HTMLInputElement>(null)
  const modal = useRef<HTMLDialogElement>(null)
  const applied = useRef<Frame | null>(null)
  const format = useMemo(() => formatOf(flow), [flow])
  const ext = sourceExtension(format, fileName)
  const result = final?.flow === flow ? final.data : undefined
  const ready = !pending && !error && !!result
  const live = useLive({
    flow, ready, error: !!error, result, notify, confirm: confirmReplace,
    open: (value, name) => replace(value, [], name, false, true),
    update: (value, compare) => {
      setSaved(value)
      setPrevious(compare ? { flow: latest.current, name: '에이전트 변경 전' } : undefined)
      showChanges(compare)
      if (!compare) setFinal(undefined)
      edit(value)
    },
  })
  // A live file counts as saved once the workspace file holds it.
  const dirty = live.attached ? live.unsaved : saved !== flow || !!book?.changed
  // A provisional layout belongs only on the canvas. Exports and edits always use the validated result.
  const optimizing = pending && !previous && first?.flow === flow
  const drawing = optimizing ? first.data : final?.data
  const title = (result && (isExternal(result) ? result.title : result.diagram.title)) || fileName || '새 다이어그램'
  // Before the first workspace file opens, the starter example behind the empty state is not the user's document.
  const heading = live.blank ? live.workspace || '작업 폴더' : title
  const current = book?.index ?? 0
  const draft: Page = { ...book?.pages[current], name: book?.pages[current].name ?? title, flow, warnings: book?.pages[current].warnings ?? [], lines: source }
  const pages = book ? book.pages.map((p, i) => i === current ? draft : p) : [draft]
  const original = draft.file===undefined ? undefined : files[draft.file]
  const structured=result?.diagram?.view
  const archify = !!original && !original.recovered && isArchify(original.name)
  const drawio = !!original && !original.recovered && isXml(original.name)
  const flowPages = pages.every(p=>formatOf(p.flow)==='flow')
  const warnings = [...draft.warnings.map(message => ({ line: 0, message })), ...(result?.warnings ?? [])]
  const delta = result?.changes ?? []

  useEffect(() => {
    setFirst(undefined)
    // Label edits and unchanged comparison baselines already have a validated preview.
    const validated = applied.current
    applied.current = null
    if (validated?.flow === flow) {
      setFinal(validated)
      setError(undefined)
      setPending(false)
      return
    }
    const controller = new AbortController()
    const isCurrent = () => !controller.signal.aborted && latest.current === flow
    setPending(true)
    setError(undefined)
    const timer = setTimeout(async () => {
      try {
        const data = await preview(flow, previous?.flow, controller.signal, undefined, frame => {
          if (isCurrent()) setFirst({ flow, data: frame })
        })
        if (isCurrent()) {
          setFinal({ flow, data })
          setError(undefined)
        }
      } catch (e) {
        if (isCurrent()) setError(report(e))
      } finally {
        if (isCurrent()) {
          setFirst(undefined)
          setPending(false)
        }
      }
    }, format !== 'flow' ? 260 : largeFlow(flow) ? 20 : 160)
    return () => { clearTimeout(timer); controller.abort() }
  }, [flow, previous, epoch, format])

  useEffect(() => {
    if (!message) return
    const timer = setTimeout(() => notify(''), 6000)
    return () => clearTimeout(timer)
  }, [message])

  useEffect(() => {
    function prevent(event: BeforeUnloadEvent) { event.preventDefault() }
    if (dirty) window.addEventListener('beforeunload', prevent)
    return () => window.removeEventListener('beforeunload', prevent)
  }, [dirty])

  useEffect(() => {
    if (panel) modal.current?.showModal()
    else modal.current?.close()
  }, [panel])

  useEffect(() => {
    function outside(event: Event) {
      for (const el of document.querySelectorAll<HTMLDetailsElement>('details[open]')) {
        if (el.closest('.workbench, .syntax-guide')) continue
        if (el.closest('.inspect') && el.contains(event.target as Node)) continue
        if (!(event.target as Element).closest('summary') || !el.contains(event.target as Node)) el.open = false
      }
    }
    function escape(event: KeyboardEvent) {
      if (event.key === 'Escape') {
        document.querySelectorAll<HTMLDetailsElement>('details[open]').forEach(el => el.open = false)
        if (!modal.current?.open) expand(false)
      }
    }
    document.addEventListener('click', outside)
    document.addEventListener('keydown', escape)
    return () => {
      document.removeEventListener('click', outside)
      document.removeEventListener('keydown', escape)
    }
  }, [])

  function edit(value: string) {
    if (value !== flow) {
      setPending(true)
      latest.current = value
      setFlow(value)
    }
  }

  function changeSource(text: string) {
    const value = restoreText(flow, text)
    if (formatOf(value) !== format) {
      setFinal(undefined)
      if (previous) {
        setPrevious(undefined)
        showChanges(false)
        notify('문법이 변경되어 버전 비교를 종료했습니다.')
      }
    }
    edit(value)
  }

  function confirmReplace() {
    return !dirty || window.confirm(book ? '전체 페이지를 저장했는지 확인하세요. 지금 문서를 닫을까요?' : '저장하지 않은 변경 사항이 있습니다. 지금 작업을 닫을까요?')
  }

  function replace(value: string, lines: string[] = [], name = '', sameProject = false, fromLive = false) {
    if (!fromLive) live.pause()
    setGithub(g => g?.last && !(sameProject && /\.flowproj$/i.test(g.last.path)) ? {...g, last:undefined} : g)
    edit(value)
    setBook(undefined)
    setFiles([])
    setReader('')
    setFileName(name)
    setSaved(lines.length ? '' : value)
    setSource(lines)
    setPrevious(undefined)
    showChanges(false)
    setFinal(undefined)
    setError(undefined)
    reset(index => index + 1)
    expand(false)
    openPanel(null)
  }

  function jump(line: number) {
    expand(false)
    requestAnimationFrame(() => {
      const field = input.current!
      const lines = field.value.split('\n')
      const start = lines.slice(0, line - 1).reduce((offset, text) => offset + text.length + 1, 0)
      field.focus()
      field.setSelectionRange(start, start + (lines[line - 1]?.length ?? 0))
      field.scrollTop = Math.max(0, (line - 3) * parseFloat(getComputedStyle(field).lineHeight))
    })
  }

  async function run(action: () => Promise<void>) {
    setBusy(true)
    notify('')
    try { await action() }
    catch (e) { notify(issueTitle(report(e).message)) }
    finally { setBusy(false) }
  }

  function applyLabel(id: string, label: string) {
    if (pending || busy || (!ready && !error?.revision)) return
    void run(async () => {
      const next = await editOriginal(flow, id, label, previous?.flow)
      if (latest.current !== flow) throw new Problem("원문이 변경되어 적용을 취소했습니다.")
      if (next.flow !== flow) {
        applied.current = { flow: next.flow, data: next.preview }
        edit(next.flow)
      }
    })
  }

  async function compare(version?: Version) {
    if (version && formatOf(version.flow) !== format) throw new Problem('같은 문법의 파일을 비교해 주세요.')
    if (version && version.flow !== flow && format === 'flow') await preview(version.flow)
    if (ready && result && (!version || version.flow === flow)) {
      applied.current = { flow, data: { ...result, changes: [] } }
    }
    setPrevious(version)
    showChanges(!!version)
    openPanel(null)
    expand(false)
  }

  function activate(items: Page[], index: number, changed: boolean, originals=files) {
    const page = items[index]
    const file = page.file===undefined ? undefined : originals[page.file]
    replace(page.flow, page.lines, file?.name, changed || originals===files)
    setFiles(originals)
    setSaved(page.flow)
    setBook({ pages: items, index, changed })
    if (page.warnings.length) notify(issueTitle(page.warnings[0]))
    else if (originals !== files && file?.notice) notify(file.notice)
  }

  async function openDocuments(list: File[]) {
    const next = await openFiles(list)
    if (next.files.some(f=>f.recovered) && next.pages.every(p=>!p.flow.trim()) && !/\.flowproj$/i.test(list[0].name)) {
      await mergeDocuments(next,true)
      notify('도형 복구 불가 · 기존 작업 유지 · 페이지 관리에서 원본 확인')
      return
    }
    activate(next.pages, next.index, false, next.files)
    if (next.pages.length > 1) openPanel('pages')
    else if (/\.flowproj$/i.test(list[0].name)) notify('프로젝트 무결성 확인 · 원본·편집본 불러오기 완료')
  }

  function appendDocuments(list: File[]) {
    void run(async()=>{
      const next = await openFiles(list)
      await mergeDocuments(next,false)
      if (next.pages.length>1) openPanel('pages')
      notify(next.pages.length+'개 페이지 추가 완료')
    })
  }

  async function mergeDocuments(next:Awaited<ReturnType<typeof openFiles>>,keepCurrent:boolean) {
    const combined = {
      files:[...files,...next.files],
      pages:[...pages,...next.pages.map(p=>({...p,
        file:p.file===undefined ? undefined : p.file+files.length,
        origin:p.origin && {...p.origin,file:p.origin.file+files.length},
      }))],
      index:keepCurrent ? current : pages.length+next.index,
    }
    await encodeProject(combined)
    activate(combined.pages,combined.index,true,combined.files)
  }

  async function addDraft(value:string, name:string) {
    const next = [...pages, {name, flow:value, warnings:[]}]
    await encodeProject({files,pages:next,index:pages.length})
    if (latest.current!==flow || !modal.current?.open) throw new Problem('문서가 변경되어 추가를 취소했습니다.')
    activate(next,pages.length,true)
    notify('초안을 새 페이지에 추가했습니다. 조건과 종료 경로를 확인하세요.')
  }

  async function openGithubFile(file: File, signal:AbortSignal) {
    const next = await openFiles([file])
    signal.throwIfAborted()
    if (latest.current!==flow || !confirmReplace()) throw new Problem('기존 문서를 유지했습니다.')
    activate(next.pages,next.index,false,next.files)
  }

  function saveProject() {
    void run(async () => {
      const data=await encodeProject({files,pages,index:current})
      download(title, 'flowproj', data)
      notify('프로젝트 다운로드 요청 · 원본·근거 행 포함')
    })
  }

  function restoreOriginal(file: Original) {
    const id=files.indexOf(file)
    const items=pages.slice()
    let first=-1
    file.baseline.forEach((page,part)=>{
      if (items.some(p=>p.file===id && p.part===part)) return
      const later=items.findIndex(p=>p.file===id && (p.part??-1)>part)
      const at=later<0 ? items.length : later
      items.splice(at,0,{...page,file:id,part})
      if(first<0) first=at
    })
    if(first<0) {
      first=items.length
      items.push(...file.baseline.map(p=>({...p,name:p.name+' 복원본'})))
    }
    activate(items,first,true)
    notify('원본 페이지 복원 · 기존 작업 유지')
  }

  function convert(all=false) {
    void run(async()=>{
      const inputs=all ? pages.filter(p=>formatOf(p.flow)!=='flow') : [draft]
      const copies:Page[]=[]
      const failed=new Map<Page,string>()
      for (const page of inputs) {
        try {
          const next=await exchange<Page>('foreign-flow',page.flow)
          if(next.flow.startsWith('view ')){
            // Current validation already supplies the rendering and projection warnings.
            next.warnings=[]
            if (page.file!==undefined && page.part!==undefined) next.origin={file:page.file,part:page.part}
          }
          if(all) next.name=page.name+' · Flow'
          copies.push(next)
        } catch (e) {
          if(!all || !(e instanceof Problem)) throw e
          failed.set(page,'변환 제외 · 원문 유지 · '+issueTitle(e.message))
        }
        if(all && (copies.length+failed.size)%16===0) await new Promise(done=>setTimeout(done,0))
        if(latest.current!==flow) throw new Problem('변환 중 원문 변경 · 변환 취소')
      }
      const items=pages.map(p=>{
        const warning=failed.get(p)
        return warning ? {...p,warnings:[...new Set([...p.warnings,warning])]} : p
      }).concat(copies)
      const index=copies.length ? pages.length : current
      await encodeProject({files,pages:items,index})
      if(latest.current!==flow) throw new Problem('변환 중 원문 변경 · 변환 취소')
      activate(items,index,true)
      if(all) notify('Flow 변환 '+copies.length+'건 · 변환 제외 '+failed.size+'건 · 전체 원문 유지')
      else notify(copies[0].flow.startsWith('view ')?'구조 문법 변환 · 원문 복원 대조 완료':'원문 유지 · Flow 초안 생성 · 분기·연결 확인 필요')
    })
  }

  function readDiagram() {
    void run(async()=>{
      const {content}=await exchange<{content:string}>('html',flow)
      // Only the local Rust viewer generates this document. Never use uploaded HTML here.
      if (!content.includes('id="model"')) throw new Problem('탐색 화면을 준비할 수 없습니다.')
      setReader(content)
      openPanel('reader')
    })
  }

  function restoreSyntax() {
    if(!structured) return
    void run(async()=>{
      const {content}=await exchange<{content:string}>('view-source',flow)
      download(title,structured.language==='mermaid'?'mmd':'puml',content)
    })
  }

  function saveOriginal() {
    if (!original) return
    void run(async()=>{
      const content=await updateOriginal(original,pages,draft)
      downloadFile('수정본_'+original.name,new Blob([content],{type:'application/octet-stream'}))
      notify('원본 속성 보존 · 수정본 재검증 완료')
    })
  }

  function exportDiagram(format: ExportType) {
    void run(async () => {
      const data = format === 'book' ? JSON.stringify(pageInputs(pages)) : flow
      const { content } = await exchange<{ content: string }>(format, data)
      if (format === 'book' || format === 'drawio' || format === 'drawio.svg') {
        await verifyDrawio(content,format==='book'?pages:[{...draft,name:title}])
        const external=format==='book' ? files.some(f=>isXml(f.name)||isArchify(f.name)) : drawio || archify
        if (external && !window.confirm('Flow에서 다시 그린 파일입니다. 외부 서식이나 원본 속성이 달라질 수 있습니다. 원본과 함께 보관하려면 프로젝트로 저장하세요. 새 파일을 받을까요?')) return
      }
      if (format === 'book') {
        download(pages[0].name + ' 전체', 'drawio', content)
        notify('전체 페이지 재검증 완료 · 원본·근거 행 별도 보관')
      } else if (format === 'archify-new') {
        download(title + ' 후보', 'json', content)
        notify('Archify 초안 · 원본 속성 대조 필요')
      } else download(title, format === 'ir' ? 'ir.json' : format, content)
    })
  }

  function addPage(duplicate: boolean) {
    const name = duplicate ? draft.name.slice(0, 194) + ' 복사본' : '페이지 ' + (pages.length + 1)
    const next = duplicate ? { ...draft, name, file:undefined, part:undefined } : { name, flow: 'flow ' + name + ':\n    start 시작\n    end 완료\n', warnings: [] }
    activate([...pages, next], pages.length, true)
  }

  function auditDiagram(profile: Profile) {
    void run(async () => {
      const details = await exchange<Audit>(profile, JSON.stringify([flow, source]))
      if (latest.current !== flow) throw new Problem('검사 중 문법이 변경되었습니다.')
      showAudit(details)
      openPanel('quality')
    })
  }

  const incomplete = result && (isExternal(result) ? Boolean(result.unsupported?.length) : !!structured?.unsupported.length || !!structured?.recovery)
  const status = error ? (format === 'flow' ? '문법 오류' : '확인 필요') : busy ? '처리 중' : optimizing ? '배치 최적화 중' : pending ? '확인 중' : incomplete ? '부분 표시' : structured ? '구조 문법' : format === 'flow' ? '문법 정상' : 'Rust 렌더링'
  return <>
    <header>
      <a href="https://github.com/losnah-think/mumu" target="_blank" rel="noopener noreferrer" title="MUMU · GitHub">
        <img className="brand" src={import.meta.env.BASE_URL + 'mumu.svg'} width="124" height="30" alt="MUMU · GitHub" />
      </a>
      <div className="document"><span>/</span><h1 title={heading}>{heading}</h1>{dirty && <i title="저장되지 않은 변경 사항" />}</div>
      <LiveStatus live={live} error={!!error} />
      <nav aria-label="파일 도구">
        <input ref={upload} type="file" multiple hidden accept={acceptedFiles + ',.drawio,.drawio.svg,.svg,.xml,.json,.txt,.md,.flowproj'} onChange={event => {
          const list = Array.from(event.currentTarget.files??[])
          event.currentTarget.value = ''
          if (!list.length || !confirmReplace()) return
          void run(() => openDocuments(list))
        }} />
        <button title="파일 열기" aria-label="파일 열기" disabled={busy} onClick={() => upload.current?.click()}><FolderOpen /><span>열기</span></button>
        <button title="통합 작업" aria-label="통합 작업" className="bench-start" disabled={busy} onClick={()=>{notify('');openPanel('workbench')}}><PanelsTopLeft/><span>통합 작업</span></button>
        <button title="버전 비교" aria-label="버전 비교" disabled={busy} onClick={() => openPanel('compare')}><GitCompareArrows /><span>버전 비교</span></button>
        <button className="github-start" title="GitHub 열기 및 저장" aria-label="GitHub 열기 및 저장" disabled={busy}
          onClick={()=>{notify('');openPanel('github')}}><GitBranch/><span>{github?'@'+github.login:'GitHub'}</span></button>
        <details>
          <summary className="primary" aria-label="내보내기"><Download />내보내기<ChevronDown /></summary>
          <div className="menu right exports">
            <button disabled={busy} onClick={()=>{notify('');openPanel('github')}}><GitBranch/>GitHub에 저장</button>
            <button disabled={busy} onClick={saveProject}><Files/>프로젝트 (.flowproj)</button>
            {structured && <button disabled={busy || !ready} onClick={restoreSyntax}><FileCode2/>원문 복원 (.{structured.language==='mermaid'?'mmd':'puml'})</button>}
            {drawio && <button disabled={busy} onClick={saveOriginal}><Save/>원본 서식 유지</button>}
            {format!=='flow' && <button disabled={busy || !ready} onClick={()=>convert()}><Braces/>Flow로 변환</button>}
            {book && flowPages && <button disabled={busy} onClick={() => exportDiagram('book')}><Files />전체 페이지 (.drawio)</button>}
            {book && <small>현재 페이지 · {current + 1} / {pages.length}</small>}
            <button disabled={busy} onClick={() => {
              const base = fileName && fileName.toLowerCase().endsWith('.' + ext) ? fileName.slice(0, -ext.length - 1) : title
              download(base, ext, flow)
              if (!book) setSaved(flow)
            }}><FileCode2 />문법 파일 (.{ext})</button>
            <button disabled={!ready || busy} onClick={() => download(title, 'svg', result!.svg)}><FileImage />그림 파일 (.svg)</button>
            <button disabled={!ready || busy} onClick={() => void run(() => savePng(title, result!.svg))}><FileImage />그림 파일 (.png)</button>
            {format === 'flow' && <>
              {structured ? null : archify ? <button disabled={!ready || busy} onClick={saveOriginal}><FileJson />Archify 문구 반영 (.json)</button> :
                <button disabled={!ready || busy} onClick={() => exportDiagram('archify-new')}><FileJson />Archify 초안 (.json)</button>}
              <button disabled={!ready || busy} onClick={() => exportDiagram('html')}><Presentation />탐색형 뷰어 (.html)</button>
              <button disabled={!ready || busy} onClick={() => exportDiagram('drawio.svg')}><FileImage />편집용 SVG (.drawio.svg)</button>
              <button disabled={!ready || busy} onClick={() => exportDiagram('drawio')}><Workflow />draw.io (.drawio)</button>
              <button disabled={!ready || busy} onClick={() => exportDiagram('ir')}><FileJson />구조 데이터 (.ir.json)</button>
            </>}
          </div>
        </details>
      </nav>
    </header>
    {live.blank ? <LiveEmpty live={live} /> : <main className={expanded ? 'workspace expanded' : 'workspace'} inert={busy} aria-busy={busy}>
      <section className="sidebar" aria-label="편집 도구" hidden={expanded}>
        <div className="tabs">
          <strong className="editor-title"><Braces />문법 편집</strong>
          <button className="syntax-start" aria-haspopup="dialog" disabled={busy} onClick={()=>{notify('');openPanel('syntax')}}><BookOpenText/>문법 가이드</button>
          <button className="ai-start" disabled={busy} onClick={()=>{notify('');openPanel('ai')}}><Sparkles/>AI로 그리기</button>
          {(book || format === 'flow') && <button className="icon pages" aria-label="페이지 관리" title="페이지 관리" onClick={() => openPanel('pages')}>
            <Files />{book && <small>{current + 1}/{pages.length}</small>}
          </button>}
          <button title="사용 방법" aria-label="사용 방법" className="icon" onClick={() => openPanel('help')}><BookOpen /></button>
        </div>
        <div className="code">
          <div className="filebar row">
            <label className="language" title="문법별 기본 예제 열기">
              <select aria-label="문법별 기본 예제 열기" value={format} disabled={busy} onChange={event => {
                const next = starters.find(e => e.format === event.target.value)
                if (next && confirmReplace()) replace(next.flow)
              }}>
                {(Object.keys(formats) as Format[]).map(key =>
                  <option key={key} value={key} disabled={!starters.some(e => e.format === key)}>{formats[key]}</option>)}
              </select>
              <ChevronDown />
            </label>
            <details>
              <summary><Layers />예제 불러오기<ChevronDown /></summary>
              <div className="menu examples">
                {starters.map(item => <button key={item.name} disabled={busy} aria-label={item.name}
                  onClick={() => confirmReplace() && replace(item.flow)}>
                  <small aria-hidden="true">{item.format === 'flow' ? kinds[item.flow.trim().split(/\s+/, 1)[0] as Kind] : formats[item.format]}</small>
                  {item.name.split(' · ').at(-1)}{flow === item.flow && <Check />}</button>)}
              </div>
            </details>
            <span role="status" className={error ? 'error' : incomplete && !busy && !pending ? 'status partial' : 'status'}>
              {error ? <CircleAlert /> : pending || busy ? <LoaderCircle className="spinner" /> : incomplete ? <TriangleAlert /> : <CircleCheck />}{status}
            </span>
          </div>
          <Editor key={epoch} input={input} value={editorText(flow)} language={formats[format]} change={changeSource} errorLine={error?.line} />
          <div className="review">
            <div className="row">
              <div className="reviews">
                <button aria-pressed={!changes || !!error} onClick={() => showChanges(false)}>검토 결과 <b>{error ? 1 : warnings.length}</b></button>
                {previous && <button aria-pressed={changes && !error} onClick={() => showChanges(true)}>변경 사항 <b>{delta.length}</b></button>}
              </div>
              {!previous && format === 'flow' && <button className="link" disabled={!ready || busy}
                onClick={() => auditDiagram('standard')}>품질 검사</button>}
              {previous && <button className="icon" title="비교 종료" aria-label="비교 종료" onClick={() => void compare()}><X /></button>}
            </div>
            <div className="items" aria-live="polite">
              {error ? <>
                <button className="issue error" onClick={() => jump(error.line || 1)}>
                  <CircleAlert />{error.message}{!!error.line && <small>{error.line}행</small>}
                </button>
                {!error.line &&
                  <button className="link" onClick={() => reset(i => i + 1)}>미리보기 다시 시도</button>}
              </> : optimizing ? <p>연결선을 정리한 뒤 그림을 편집하거나 내보낼 수 있습니다.</p>
              : previous && changes ? <>
                <small>비교 기준 · {previous.name}</small>
                {delta.length ? delta.map((text, i) => <p className="comparison" key={i}>{text}</p>) : <p>변경 사항 없음</p>}
              </> : warnings.length ? warnings.map((warn, i) =>
                <button className="issue" key={i} onClick={() => warn.line ? jump(warn.line) : openPanel('pages')}><TriangleAlert />{issueTitle(warn.message,"code" in warn?String(warn.code):undefined)}{!!warn.line && <small>{warn.line}행</small>}</button>
              ) : result && <p>{isExternal(result) && result.partial
                ? '일부 구조·우측 편집 제한 · 원문 대조 필요'
                : '추가 검토 항목 없음'}</p>}
            </div>
          </div>
        </div>
      </section>
      {!pending && error?.revision && format !== 'flow' ? <section className="board repair-board">
        <aside className="inspect source-panel repair" aria-label="원문 오류 수정">
          <strong>원문 오류 수정</strong>
          <p className="error">{error.message}</p>
          <SourceRange key={error.revision} flow={flow} revision={error.revision}
            initial={error.line} apply={applyLabel} jump={jump} />
        </aside>
      </section> : drawing ? <Board key={epoch} flow={flow} lines={source} result={drawing} optimizing={optimizing} valid={ready} notify={notify} applyLabel={applyLabel}
        expanded={expanded} expand={() => expand(!expanded)} edit={edit} jump={jump}
        highlight={live.highlight} onSelect={live.active ? live.view : undefined} /> :
        <section className="board empty" role="status">{error ? '문법과 렌더링 환경을 확인해 주세요.' : formats[format] + ' 미리보기를 준비하고 있습니다.'}</section>}
    </main>}
    <footer>
      <span><Monitor /><span>브라우저에서 실행 중</span></span>
      <span>{format !== 'flow' ? formats[format] + ' · 원문 편집으로 문구 수정' : structured ? '필드 편집 · 연결 참조 동시 변경 · 자동 배치' : source.length ? '원문 ' + source.length + '행 · 노드를 선택해 근거 확인' : '노드 선택으로 이름 수정 · 끌어서 위치 조정'}</span>
    </footer>
    <dialog className={panel==='syntax' ? 'tools syntax-dialog' : panel==='reader' ? 'reader-frame' : panel==='workbench' ? 'tools unified' : panel === 'quality' || panel==='ai' || panel==='github' ? 'tools' : undefined} ref={modal} aria-labelledby="dialog-title" onCancel={() => openPanel(null)}>
      <div className="row"><h2 id="dialog-title">{panel==='syntax' ? '문법 가이드' : panel==='ai' ? 'AI로 그리기' : panel==='github' ? 'GitHub 열기 및 저장' : panel==='reader' ? '탐색·발표' : panel==='workbench' ? '통합 작업' : panel === 'quality' ? '품질 검사' : panel === 'pages' ? '페이지 관리' : panel === 'compare' ? '버전 비교' : '사용 방법'}</h2>
        <button className="icon" aria-label="닫기" onClick={() => openPanel(null)}><X /></button>
      </div>
      {panel==='syntax' && <SyntaxGuide startMode={startGuide} onAdd={addDraft}/>}
      {panel==='ai' && <LocalAI onAdd={addDraft}/>}
      {panel==='github' && <GitHubPanel session={github} update={setGithub} title={title} flow={flow} ext={ext}
        project={()=>encodeProject({files,pages,index:current})} open={openGithubFile}
        saved={all=>{
          if (all || !book) setSaved(flow)
          if (all && book) setBook({...book,changed:false})
        }}/>}
      {panel==='reader' && <iframe title="현재 그림 탐색" sandbox="allow-scripts allow-downloads" srcDoc={reader}/>}
      {panel==='workbench' && <Workbench files={files} pages={pages} index={current}
        busy={busy} current={ready?result:undefined} save={saveProject} restore={restoreOriginal} convert={convert} append={appendDocuments}
        show={i=>activate(pages,i,dirty)} openViewer={readDiagram}
        compare={p=>void run(()=>compare({flow:p.flow,name:'가져온 버전 · '+p.name}))} />}
      {panel === 'pages' && <>
        <p>프로젝트에는 전체 페이지와 원본, 근거 행이 저장됩니다. 문법 파일에는 현재 페이지만 저장됩니다.</p>
        <div className="page-list">
          {pages.map((p, i) => <div key={i} className="page-item">
            <div className="row">
              <button className="page-open" disabled={busy} aria-current={current === i ? 'page' : undefined}
                onClick={() => i === current ? openPanel(null) : activate(pages, i, dirty)}>
                <small>{i + 1}</small><span>{p.name}</span>{current === i && <Check />}</button>
              <button className="icon" disabled={busy || pages.length === 1} aria-label={p.name + ' 페이지 삭제'}
                onClick={() => {
                  if (!window.confirm('“' + p.name + '” 페이지를 삭제할까요? 이 작업은 되돌릴 수 없습니다.')) return
                  const kept = pages.filter((_, j) => j !== i)
                  activate(kept, i < current ? current - 1 : Math.min(current, kept.length - 1), true)
                }}><Trash2 /></button>
            </div>
            {p.warnings.map((w, j) => <p key={j}>{issueTitle(w)}</p>)}
          </div>)}
        </div>
        <form key={current} className="row rename" onSubmit={e => {
          e.preventDefault()
          const name = String(new FormData(e.currentTarget).get('name')).trim()
          if (!name || Array.from(name).length > 200) return notify('이름은 1~200자로 입력하세요.')
          setBook({ pages: pages.map((p, i) => i === current ? { ...p, name } : p), index: current, changed: true })
          notify('페이지 이름을 변경했습니다.')
        }}>
          <input required aria-label="현재 페이지 이름" name="name" defaultValue={draft.name} />
          <button disabled={busy} className="secondary">이름 변경</button>
        </form>
        <div className="row">
          <button disabled={busy} onClick={() => addPage(false)}><Plus />새 페이지</button>
          <button disabled={busy || !ready || format !== 'flow'} onClick={() => addPage(true)}><Copy />현재 페이지 복제</button>
        </div>
        <button className="primary" disabled={busy} onClick={saveProject}><Files/>프로젝트 저장</button>
        {flowPages && <button className="secondary" disabled={busy} onClick={() => exportDiagram('book')}><Download />전체 페이지 저장 (.drawio)</button>}
      </>}
      {panel === 'quality' && audit && <Quality title={title} busy={busy} audit={audit}
        check={auditDiagram} jump={line => { openPanel(null); jump(line) }} />}
      {panel === 'help' && <>
        <p><a href="https://github.com/losnah-think/mumu#codex" target="_blank" rel="noopener noreferrer">Codex · Claude Code 스킬</a> · <a href="https://github.com/losnah-think/mumu/blob/main/README.en.md" target="_blank" rel="noopener noreferrer">English guide</a></p>
        <p>파일 열기에서 n8n 워크플로 JSON, Archify 다이어그램 JSON, draw.io 파일(.drawio, .drawio.svg, .xml)을 불러올 수 있습니다. n8n은 단계 유형과 main 연결을 읽습니다. 분기별 목적지는 품질 검사에서 확인하세요. 교환 파일은 UTF-8로 최대 8 MiB입니다. 변환 후 원본과 대조하세요.</p>
        <p>Flow에서 페이지 관리로 추가·복제·이름 변경·삭제가 가능합니다. 내보내기의 탐색형 뷰어는 인터넷 없이 열립니다. 편집용 파일에는 문법과 주석, HTML에는 구조와 근거 정보가 포함되니 공유 전에 확인하세요.</p>
        <p>그림 오른쪽 위에서 2D와 2.5D를 바꿀 수 있습니다. 노드를 선택한 뒤 아이콘에서 입체 일러스트나 로고를 고르고 적용을 누르세요. 두 설정은 문법에 저장됩니다.</p>
        <p><b>Flow로 시작하기</b> · 첫 줄에 <code>flow 구매 승인:</code>을 쓰고 Enter를 누르세요. 한 줄에 업무를 하나씩 쓰면 순서대로 연결됩니다. 빈 줄에서 Backspace를 누르면 한 단계 내어씁니다.</p>
        <p><code>if 승인 여부:</code>와 <code>else:</code>로 분기하고 <code>while 보완 필요?:</code>로 반복하세요. 조건 아래 업무는 한 단계 더 들여씁니다. <code>end 완료</code>로 끝난 경로는 다음 단계와 연결되지 않습니다.</p>
        <p>문법을 수정하면 그림과 검토 결과가 함께 바뀝니다. 검토 항목을 누르면 해당 줄로 이동합니다.</p>
        <p>노드를 선택하면 원문을 대조하고 노드 이름과 연결명을 수정할 수 있습니다. 적용을 누르면 문법이 바뀝니다. 연속 연결은 문법에서 수정하세요.</p>
        <p>드래그하거나 탭으로 선택한 뒤 방향키로 10px씩 옮기세요. 자동 위치에서 좌우 80px, 상하 50px까지 이동합니다. 시퀀스는 가로로만 움직입니다. 그룹 경계와 노드 간 8px 간격을 지켜 주세요.</p>
        <p>UTF-8 문법 파일은 256 KiB까지 열 수 있습니다. Flow(.flow), Mermaid(.mmd, .mermaid), PlantUML(.puml, .plantuml, .pu) 원문을 직접 붙여 넣을 수도 있습니다.</p>
        <p>문법 선택 메뉴는 해당 언어의 기본 예제를 엽니다. 편집과 렌더링에는 브라우저의 WebAssembly 지원이 필요합니다. 그림의 문구를 누르거나 원문 편집에서 항목을 골라 바꾸세요. 자동 배치와 구조 변경은 각 문법을 따릅니다.</p>
      </>}
      {panel === 'compare' && <>
        <p>이전 버전을 지정하면 문법을 편집할 때마다 추가·삭제·변경된 항목을 표시합니다.</p>
        <button className="secondary" disabled={!ready || busy} onClick={() => void compare({ name: title, flow })}>현재 버전을 비교 기준으로 지정</button>
        <label>이전 버전 파일 열기<input type="file" accept={acceptedFiles} disabled={busy} onChange={event => {
          const file = event.currentTarget.files?.[0]
          event.currentTarget.value = ''
          if (file) void run(async () => compare({ name: file.name, flow: await readFlow(file) }))
        }} /></label>
        {previous && <button onClick={() => void compare()}>비교 종료</button>}
      </>}
      {panel && message && <p role="alert">{message}</p>}
    </dialog>
    {!panel && message && <div role="status" className="toast">{message}<button className="icon" aria-label="알림 닫기" onClick={() => notify('')}><X /></button></div>}
  </>
}
