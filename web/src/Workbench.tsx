import {useEffect, useRef, useState} from 'react'
import {CheckCircle2, Download, Files, FilePlus2, TriangleAlert} from 'lucide-react'
import {acceptedFiles, download, downloadFile, exchange, formatOf, report} from './flow'
import type {Page, Preview} from './flow'
import {isArchify, isXml, reviewProject, updateOriginal} from './project'
import type {Original} from './project'
import {issueTitle} from './issues'

type Props = {
  pages: Page[]; index: number; files: Original[]
  current?: Preview; busy:boolean
  save: ()=>void; show:(i:number)=>void
  compare:(p: Page)=>void; convert:(all?:boolean)=>void; restore:(f:Original)=>void
  openViewer:()=>void
  append:(list:File[])=>void
}

function originalDownload(f: Original) {
  downloadFile(f.name,new Blob([f.text], {type:'application/octet-stream'}))
}

function Review(props: Props) {
  const [{pages, index, files}]=useState(props)
  const [data,set]=useState<Awaited<ReturnType<typeof reviewProject>>>()
  const [error,fail]=useState('')
  useEffect(()=>{
    let live=true
    reviewProject({files,pages,index}).then(v=>{if(live)set(v)}).catch(e=>{if(live)fail(report(e).message)})
    return ()=>{live=false}
  },[files,pages,index])
  if(error) return <p className="error" role="alert">{error}</p>
  if(!data) return <p role="status">페이지 구조·원문 근거 대조 중</p>
  const errors=data.pages.filter(p=>p.errors.length).length
  const warned=data.pages.filter(p=>!p.errors.length && p.warnings.length).length
  const recovered=data.pages.filter(p=>p.recovery==='partial').length
  const archived=data.pages.filter(p=>p.recovery==='source').length
  const altered=data.pages.filter(p=>p.changed).length
  return <>
    <div className="audit-summary">
      <div className="row"><strong>{errors ? '수정 필요' : warned || altered || data.missing.length ? '검토 필요' : '검사 범위 내 이상 없음'}</strong>
        <button className="link" onClick={()=>download('이관 검사','json',JSON.stringify(data,null,2))}><Download/>보고서 저장</button></div>
      <p>전체 {pages.length}쪽 · 오류 {errors}쪽 · 경고 {warned}쪽 · 변경 {altered}쪽</p>
      {recovered+archived>0 && <p>부분 복구 {recovered}쪽 · 원본만 보존 {archived}쪽</p>}
      <small>왕복 검사 범위 · Flow 문법 → draw.io 저장 → 문법 복원</small>
    </div>
    {data.missing.map((name,i)=><p key={i} className="error">편집 페이지 누락 · {name}</p>)}
    <div className="checks">
      {data.pages.map((r,i)=>{
        const f=pages[i].file, part=pages[i].part
        const baseline = f!==undefined && part!==undefined ? files[f].baseline[part] : undefined
        const m=r.matched
        return <details key={i} open={i===index}>
          <summary>{r.errors.length || r.warnings.length || r.changed ? <TriangleAlert/> : <CheckCircle2/>}
            <span>{i+1}. {r.name}</span><small>{r.errors.length?'오류':r.warnings.length?'확인 필요':r.changed?'변경':'확인'}</small></summary>
          {r.input && <p>원본 · {r.input}</p>}
          {r.restoredMatch!==undefined && <p>변환본 원문 복원 · {r.restoredMatch?'원본 일치':'원본과 차이'}</p>}
          {r.records!==undefined && <p>구조 문법 · 문장 {r.records}개 · 편집 필드 {r.fields}개</p>}
          <p>편집본 · 노드 {r.nodes??'미확인'} · 연결 {r.edges??'미확인'}{r.roundtrip && ' · 문법 왕복 일치'}</p>
          {r.originalUpdate && <p>원본 형식 유지 · 수정본 재검증 완료</p>}
          {m && <p>Archify 가져오기 대조 · 노드 {m.matchedNodes}/{m.nodes} · 연결 {m.matchedEdges}/{m.edges}</p>}
          {!!r.evidence && <p>원문 근거 일치 · {r.checked??'미확인'} / {r.evidence}</p>}
          {(r.errors.length>0 || r.warnings.length>0) && <table className="issue-list">
            <thead><tr><th>구분</th><th>이슈</th><th>대상·처리</th></tr></thead>
            <tbody>{[...r.errors,...r.warnings].map((s,j)=>{
              const [label,...context]=issueTitle(s).split(' · ')
              const error=j<r.errors.length
              return <tr key={j}><td className={error?'error':'notice'}>{error?'오류':'확인'}</td>
                <td>{label}</td><td>{context.join(' · ') || r.name}</td></tr>
            })}</tbody>
          </table>}
          {r.changed && <p>최초 가져오기 이후 변경</p>}
          {r.changes.map((s,j)=><p key={j}>{issueTitle(s)}</p>)}
          {r.sha256 && <details><summary>원본 SHA-256</summary><small>{r.sha256}</small></details>}
          {i!==index ? <button className="link" onClick={()=>props.show(i)}>이 페이지 편집</button> :
            baseline && baseline.flow && formatOf(baseline.flow)===formatOf(pages[i].flow) && <button className="link" onClick={()=>props.compare(baseline)}>가져온 버전과 비교</button>}
        </details>
      })}
    </div>
    {!!files.length && <div className="inputs">
      {files.map((file,i)=><div className="row" key={i}><span>{file.name}</span>
        <button className="link" onClick={()=>originalDownload(file)}>원본 저장</button>
        <button className="link" disabled={props.busy} onClick={()=>props.restore(file)}>원본 복원</button>
      </div>)}
    </div>}
  </>
}

function Compare(props:Props) {
  const [{files,pages,index}]=useState(props)
  const page=pages[index]
  const file=page.origin ? files[page.origin.file] : page.file===undefined ? undefined : files[page.file]
  const [output,set]=useState<string>()
  const [error,fail]=useState('')
  useEffect(()=>{
    if(!file || (!page.origin && !isXml(file.name) && !isArchify(file.name))) return set(page.flow)
    let live=true
    const task=page.origin ? exchange<{content:string}>('view-source',page.flow).then(r=>r.content)
      : updateOriginal(file,pages,page)
    task
      .then(text=>{if(live)set(text)})
      .catch(e=>{if(live)fail(report(e).message)})
    return ()=>{live=false}
  },[file,page,pages])
  const before=page.origin && file ? file.baseline[page.origin.part].flow : file?.text ?? page.lines?.join('\n') ?? ''
  const same=before===output
  return <>
    <strong>{file?.name ?? '분석한 원문 행'}</strong>
    {error ? <p role="alert" className="error">{issueTitle(error)}</p> :
      <small>{output===undefined ? '원본 대조 중' : same ? '원본 일치' :
        page.origin ? '복원 문법 변경 · 원본 유지' : file ? '원본 형식 저장 예정 · 압축 인코딩 변경 가능' : '인용 문구·근거 행 대조'}</small>}
    <div className="file-compare">
      <div><b>원본</b><pre tabIndex={0}>{before}</pre></div>
      <div><b>{error || !file ? '현재 문법' : page.origin ? '복원 문법' : '저장 예정'}</b><pre tabIndex={0}>{output??page.flow}</pre></div>
    </div>
    {file && <button className="secondary" onClick={()=>originalDownload(file)}>원본 저장</button>}
  </>
}

function Archify({pages,index,files}:Props) {
  const page=pages[index]
  const input=page.file===undefined?undefined:files[page.file]
  const original=input && !input.recovered && isArchify(input.name) ? input : undefined
  const [candidate,save]=useState('')
  const [note,error]=useState('')
  const [pending,wait]=useState(false)
  async function generate(rebuild:boolean) {
    wait(true);error('');save('')
    try {
      const content=original && !rebuild ? await updateOriginal(original,pages,page) :
        (await exchange<{content:string}>('archify-new',page.flow)).content
      save(content)
    } catch(e) {error(report(e).message)}
    finally {wait(false)}
  }
  const disabled=pending || formatOf(page.flow)!=='flow'
  return <>
    <p>JSON을 저장한 뒤 Archify에서 배치와 연결을 확인하세요.</p>
    <div className="actions">
      {original && <button disabled={disabled} className="primary" onClick={()=>void generate(false)}>원본에 문구 반영</button>}
      <button disabled={disabled} className="secondary" onClick={()=>void generate(true)}>새 초안 만들기</button>
    </div>
    {note && <p className="error" role="alert">{note}</p>}
    {candidate && <>
      <pre>{candidate}</pre>
      <button className="secondary" onClick={()=>download(page.name+' 초안','json',candidate)}><Download/>JSON 저장</button>
    </>}
  </>
}

export default function Workbench(props:Props) {
  const [tab,select]=useState('이관 검증')
  const upload=useRef<HTMLInputElement>(null)
  const page=props.pages[props.index]
  const f=page.file===undefined?undefined:props.files[page.file]
  const flow=formatOf(page.flow)==='flow'
  return <div className="workbench">
    <div className="bench-tabs">{['이관 검증',...(f || page.origin || page.lines?.length ? ['원본 대조'] : []),'Archify JSON'].map(t=>
      <button key={t} aria-pressed={tab===t} onClick={()=>select(t)}>{t}</button>)}
    </div>
    <div className="actions">
      <button className="primary" disabled={props.busy} onClick={props.save}><Files/>프로젝트 저장</button>
      <input type="file" hidden multiple ref={upload} accept={acceptedFiles+',.drawio,.drawio.svg,.svg,.xml,.json,.txt,.md,.flowproj'} onChange={event=>{
        const list=Array.from(event.currentTarget.files??[])
        event.currentTarget.value=''
        if(list.length)props.append(list)
      }}/>
      <button className="secondary" disabled={props.busy} onClick={()=>upload.current?.click()}><FilePlus2/>파일 추가</button>
      {flow ? <button className="secondary" disabled={!props.current||props.busy} onClick={props.openViewer}>탐색·발표</button> :
        <button className="secondary" disabled={props.busy} onClick={()=>props.convert()}>Flow로 변환</button>}
      {props.pages.filter(p=>formatOf(p.flow)!=='flow').length>1 &&
        <button className="secondary" disabled={props.busy} onClick={()=>props.convert(true)}>Flow 일괄 변환</button>}
    </div>
    <small>보관 항목 · 원본 파일, 편집본, 근거 행　공유 전 민감정보 확인</small>
    {tab==='이관 검증' && <Review {...props}/>}
    {tab==='원본 대조' && <Compare {...props}/>}
    {tab==='Archify JSON' && (props.current?.diagram?.view ? <p>구조 문법의 Archify 직접 변환 미지원 · Flow 파일 보존 필요</p> : <Archify {...props}/>)}
    {tab==='이관 검증' && f && !f.recovered && isXml(f.name) && <small>서식 보존 · 내보내기 → 원본 서식 유지</small>}
  </div>
}
