// A portable workspace, not an executable document. Reparse every imported
// source when opening. Never load a supplied preview, URL or command.
import { Problem, loadEngine, exchange, readFlow, preview, formatOf, isExternal, report as problem } from './flow.ts'
import type { Page } from './flow.ts'
import {issueDetail,issueTitle} from './issues.ts'
import type {Diagnostic} from './issues.ts'

export type InputFile = { name: string; text: string }
export type Original = InputFile & { baseline: Page[]; recovered?:boolean; notice?: string }
type Project = { files: Original[]; pages: Page[]; index: number }
const bytes = (s: string) => new TextEncoder().encode(s)
const maxFile = 8 * 1024 * 1024
const maxProject = 64 * 1024 * 1024
export const isXml = (name: string) => /\.(?:drawio(?:\.svg)?|xml)$/i.test(name)
export const isArchify = (name: string) => /\.json$/i.test(name)

export async function digest(text: string) {
  if (!crypto.subtle) throw new Problem('무결성 검사를 위해 로컬 주소 또는 HTTPS에서 여세요.')
  const sum = new Uint8Array(await crypto.subtle.digest('SHA-256', bytes(text)))
  return Array.from(sum, n=>n.toString(16).padStart(2,'0')).join('')
}

async function decode(file: File) {
  try { return new TextDecoder('utf-8',{fatal:true,ignoreBOM:true}).decode(await file.arrayBuffer()) }
  catch { throw new Problem('UTF-8 인코딩 오류') }
}

// Recognize direct and wrapped n8n exports before Archify recovery can
// retain the supplied JSON. A project stores only the local Flow projection.
function isN8n(text: string) {
  try {
    const parsed = JSON.parse(text)
    const candidates = Array.isArray(parsed) ? parsed : [parsed, parsed?.workflow]
    return candidates.some(data => {
      if (!Array.isArray(data?.nodes)) return false
      if (data.nodes.some((n: unknown) => typeof n === 'object' && n && 'type' in n &&
        typeof n.type === 'string' && /^(?:@n8n\/|n8n-nodes-)/.test(n.type))) return true
      return !data.diagram_type && data.connections && typeof data.connections === 'object' && !Array.isArray(data.connections)
    })
  } catch {
    // Broken exports must also stay out of Archify recovery and project storage.
    return text.includes('n8n-nodes-base.')
  }
}

async function original(input: InputFile, load = loadEngine): Promise<Original> {
  const {name,text} = input
  if (typeof name !== 'string' || !name || /[\\/\p{Cc}]/u.test(name) || typeof text !== 'string' || bytes(text).length > maxFile) {
    throw new Problem('자료의 이름이나 크기를 확인하세요. 교환 파일은 8 MiB 이하입니다.')
  }
  if(!/\.(flow|mmd|mermaid|plantuml|puml|pu|txt|md|drawio|xml|svg|json)$/i.test(name)) throw new Problem('지원 형식 외 파일')
  const title=name.replace(/\.[^.]+$/,'').trim() || name
  const declared=isXml(name)||/\.svg$/i.test(name) ? 'pages' : isArchify(name)?'archify':'text'
  const start=text.trimStart()
  if ((start.startsWith('{') || start.startsWith('[')) && isN8n(start)) {
    const { content } = await exchange<{ content: string }>('n8n', text, load)
    if (!content?.trim()) throw new Problem('n8n 단계를 읽을 수 없습니다.')
    return {
      name: 'n8n.flow', text: content, baseline: [{ name: 'n8n', flow: content, warnings: [] }],
      notice: 'n8n의 단계 유형과 main 연결을 가져왔습니다. 원본 JSON과 설정은 저장하지 않습니다.',
    }
  }
  const detected=/^<(?:\?xml|svg|mxfile|mxGraphModel|root|mxCell|object|UserObject|diagram)\b/i.test(start) ? 'pages' :
    start.startsWith('{') ? 'archify' :
    /^(?:@start\w+|flowchart|graph|sequenceDiagram|flow|mindmap|sequence|workflow)\b/.test(start) ? 'text' : declared
  const mismatch=declared!==detected
  let recovered=mismatch
  let baseline:Page[]
  if(detected==='text'){
    const body=await readFlow(new File([text],mismatch||/\.(txt|md)$/i.test(name)?'source.flow':name),true)
    const blocks=/\.(md|txt)$/i.test(name) ? [...body.matchAll(/^[ \t]*(\x60{3}|~~~)(?:mermaid|plantuml|flow|puml|mmd)[ \t]*\r?\n([\s\S]*?)^[ \t]*\1[ \t]*\r?$/gmi)] : []
    baseline=blocks.length ? blocks.map((b,i)=>({name:title+' '+(i+1),flow:b[2],warnings:['코드 블록 추출 · 본문 원본 보존']}))
      : [{name:title,flow:body,warnings:[]}]
    recovered ||= !!blocks.length
  } else {
    // A missing engine must not be mistaken for a damaged input file.
    await load()
    try { baseline=await exchange<Page[]>(detected,text, load) }
    catch {
      recovered=true
      try { baseline=await exchange<Page[]>(detected==='pages'?'drawio-recover':'archify-recover',text, load) }
      catch (error) {
        const reason=problem(error).message
        const cause=/중복/.test(reason)?'중복 식별자':/압축/.test(reason)?'압축 해제 실패':detected==='pages'?'XML 구조 오류':'JSON 구조 오류'
        baseline=[{name:title,flow:'',warnings:[cause+' · 도형 복구 불가']}]
      }
    }
  }
  if (!baseline.length) throw new Problem('가져올 페이지 없음')
  if(recovered) baseline=baseline.map(p=>({...p,warnings:[...new Set([
    ...(mismatch?['확장자 불일치 · 본문 형식 우선']:[]),
    p.flow?'부분 복구 · 원본 읽기 전용':'원본만 보존 · 편집용 문법 없음',
    ...p.warnings,
  ])]}))
  return {name,text,baseline,recovered}
}

export function pageInputs(pages: Page[]) {
  return pages.map(({name,flow})=>({name,flow}))
}

export async function encodeProject({files,pages,index}: Project) {
  if (!pages.length || !Number.isInteger(index) || !pages[index] || pages.some(p=>!p.name.trim()))
    throw new Problem('저장할 페이지와 이름을 확인하세요.')
  const data = {version:1,files:files.map(({name,text})=>({name,text})),pages,index}
  const manifest = JSON.stringify(data)
  const raw = JSON.stringify({data, sha256:await digest(manifest)})
  if (bytes(raw).length > maxProject) throw new Problem('프로젝트가 64 MiB를 넘었습니다. 자료를 나누어 보관하세요.')
  return raw
}

const strings = (items: unknown) => Array.isArray(items) && items.every(v=>typeof v==='string')
async function project(raw: string, load = loadEngine): Promise<Project> {
  let packet
  try { packet=JSON.parse(raw) } catch { throw new Problem('프로젝트 파일이 손상되었습니다.') }
  const d = packet?.data
  if (d?.version !== 1 || !Array.isArray(d.files) || !Array.isArray(d.pages) || !d.pages.length ||
      !Number.isInteger(d.index) || !d.pages[d.index]) throw new Problem('지원하지 않는 프로젝트 구조입니다.')
  if (await digest(JSON.stringify(d)) !== packet.sha256) throw new Problem('프로젝트 무결성 검사 실패 · 변경 또는 손상')
  const files: Original[] = []
  for (const f of d.files) {
    if (!f) throw new Problem('원본 자료를 확인하세요.')
    files.push(await original(f, load))
  }
  const attached = new Set<string>()
  const pages = d.pages.map((p: Page) => {
    const f = p?.file, part = p?.part
    if (!p || typeof p.name!=='string' || !p.name.trim() || typeof p.flow!=='string' || !strings(p.warnings)
      || (p.lines!==undefined && !strings(p.lines)) ||
      (f===undefined ? part!==undefined : !Number.isInteger(f) || part===undefined || !Number.isInteger(part) || !files[f]?.baseline[part]))
      throw new Problem('페이지의 원본 참조 또는 근거 행을 확인하세요.')
    const origin=p.origin
    if(origin!==undefined && (f!==undefined || !origin || !Number.isInteger(origin.file) || !Number.isInteger(origin.part)
      || !files[origin.file]?.baseline[origin.part])) throw new Problem('변환본의 원본 참조 오류')
    const baseline = f!==undefined && part!==undefined ? files[f].baseline[part] : undefined
    if (baseline) {
      const key = f+'-'+part
      if (attached.has(key)) throw new Problem('여러 편집 페이지에서 동일한 원본 페이지를 참조합니다.')
      attached.add(key)
    }
    return {name:p.name, flow:p.flow, file:f, part, ...(origin && {origin:{file:origin.file,part:origin.part}}), lines:p.lines,
      warnings:[...new Set([...(baseline?.warnings??[]),...p.warnings])]}
  })
  return {files,pages,index:d.index}
}

export async function openFiles(list: File[], load = loadEngine): Promise<Project> {
  if (!list.length || list.reduce((s,f)=>s+f.size,0)>maxProject) throw new Problem('가져올 파일은 합계 64 MiB 이하로 선택하세요.')
  if (list.some(f=>/\.flowproj$/i.test(f.name))) {
    if (list.length!==1) throw new Problem('프로젝트 파일은 한 번에 하나씩 여세요.')
    return project(await decode(list[0]), load)
  }
  const files: Original[] = [], pages: Page[] = [], excluded:string[]=[]
  for (const file of list) {
    try {
      if (file.size>maxFile) throw new Problem('파일 크기 초과 · 8 MiB')
      const f = await original({name:file.name,text:await decode(file)}, load)
      const index = files.push(f)-1
      f.baseline.forEach((p,part)=>pages.push({...p,file:index,part}))
    } catch (e) {
      if(!(e instanceof Problem)||list.length===1) throw e
      excluded.push('가져오기 제외 · '+file.name+' · '+e.message)
    }
  }
  // Never replace the current workspace with a set that cannot be backed up.
  if(!pages.length) throw new Problem(excluded.join('\n'))
  const index=Math.max(0,pages.findIndex(p=>p.flow.trim()))
  if(excluded.length) pages[index].warnings=[...pages[index].warnings,...excluded]
  const workspace = {files,pages,index}
  await encodeProject(workspace)
  return workspace
}

export async function updateOriginal(source: Original, pages: Page[], page: Page, load = loadEngine) {
  if(source.recovered) throw new Problem('복구본 · 원본 덮어쓰기 차단')
  const xml = isXml(source.name)
  const related = pages.filter(p=>p.file===page.file)
  if (related.length!==source.baseline.length || related.some((p,i)=>p.part!==i || p.name!==source.baseline[i].name)) {
    throw new Problem('원본의 페이지 구성이나 이름이 변경되었습니다. 프로젝트로 저장하세요.')
  }
  if (!xml && !isArchify(source.name)) throw new Problem('원본 형식을 확인하세요.')
  const data = JSON.stringify([source.text, xml ? pageInputs(related) : page.flow])
  const {content} = await exchange<{content:string}>(xml?'drawio-update':'archify-update',data, load)
  return content
}

// Validate the actual output, including comments, BOM and page order.
export async function verifyDrawio(xml: string, pages: Page[], load = loadEngine) {
  const restored = await exchange<Page[]>('pages',xml, load)
  if (pages.length!==restored.length || pages.some((p,i)=>p.flow!==restored[i].flow || p.name!==restored[i].name))
    throw new Problem('내보낸 페이지와 편집 내용이 다릅니다. 원본은 변경하지 않았습니다.')
}

type ArchifyAudit = {
  nodes: number; edges: number; matchedNodes: number; matchedEdges: number
  issues: string[]; preservedOnly: string[]
}
export type Review = {
  name: string; input?: string; sha256?: string; nodes?: number; edges?: number
  matched?: ArchifyAudit; recovery?: 'partial'|'source'; changes: string[]; warnings: string[]; errors: string[]
  restoredMatch?:boolean; restoredSha256?:string; sourceSha256?:string; records?:number; fields?:number; unsupported?:string[]; evidence?: number; checked?: number; roundtrip?: boolean; originalUpdate?: boolean; changed: boolean
}

export async function reviewProject({files,pages}: Project, load = loadEngine) {
  const hashes = new Map<Original,string>()
  const updates = new Map<Original,string>()
  const present = new Set<string>()
  const report: Review[] = []
  for (const p of pages) {
    const file = p.file===undefined ? undefined : files[p.file]
    const baseline = file && p.part!==undefined ? file.baseline[p.part] : undefined
    const item: Review = {name:p.name,input:file?.name,changes:[],warnings:[...p.warnings],errors:[],
      changed:!!baseline && (baseline.flow!==p.flow || baseline.name!==p.name)}
    report.push(item)
    try {
      if (file) {
        present.add(p.file+'-'+p.part)
        if(file.recovered) item.recovery=baseline?.flow.trim()?'partial':'source'
        if (!hashes.has(file)) hashes.set(file, await digest(file.text))
        item.sha256=hashes.get(file)
        if (isArchify(file.name) && !file.recovered) {
          const audit = await exchange<ArchifyAudit>('archify-audit',file.text, load)
          item.matched=audit
          item.errors.push(...audit.issues)
          item.warnings.push(...audit.preservedOnly.map(key=>'JSON 원본에서 확인 · '+key))
        }
        if (!file.recovered && item.changed && (isXml(file.name)||isArchify(file.name))) {
          if (!updates.has(file)) {
            try {
              await updateOriginal(file,pages,p, load)
              updates.set(file,'')
            } catch(e) { updates.set(file,problem(e).message) }
          }
          const reason=updates.get(file)
          item.originalUpdate=!reason
          if(reason) item.warnings.push('원본 형식 반영 불가 · '+reason)
        }
      }
      if (!p.flow.trim()) {
        if(item.recovery==='source') item.errors.push('도형 미복구 · 원본 보존')
        else if (baseline?.flow.trim()) item.errors.push('기존 페이지의 문법이 비어 있습니다.')
        else item.warnings.push('빈 페이지입니다.')
        continue
      }
      const previous = item.changed && baseline?.flow.trim() && formatOf(p.flow)===formatOf(baseline.flow) ? baseline.flow : undefined
      const data = await preview(p.flow,previous,undefined,load)
      item.nodes=data.diagram?.nodes.length
      item.edges=data.diagram?.edges.length
      item.changes=data.changes
      if (isExternal(data)) {
        if (data.partial) item.warnings.push('구조 분석이 제한적입니다. 원문에서 검토하세요.')
        item.warnings.push(...(data.unsupported??[]), ...data.warnings.map(w=>w.message))
      } else {
        const view=data.diagram.view
        if(view){
          item.records=view.records.length
          item.fields=view.records.reduce((sum,r)=>sum+r.fields.length,0)
          item.unsupported=view.unsupported
          if (p.origin) {
            const original=files[p.origin.file]
            const source=original.baseline[p.origin.part].flow
            const {content}=await exchange<{content:string}>('view-source',p.flow, load)
            item.input=original.name
            item.sourceSha256=await digest(source)
            item.restoredSha256=await digest(content)
            item.restoredMatch=source===content
            item.changed=!item.restoredMatch
            if(item.changed) item.warnings.push('복원 문법 변경 · 원본 대조 필요')
          }
        }
        const audit = await exchange<{
          diagnostics:(Diagnostic & {severity:string})[]
          coverage:{sources:number;verified?:number}
        }>('showcase',JSON.stringify([p.flow,p.lines??[]]), load)
        item.evidence=audit.coverage.sources
        item.checked=audit.coverage.verified
        if (item.evidence && !p.lines?.length) item.warnings.push('참조한 원문 행이 없어 근거를 대조하지 못했습니다.')
        for (const d of audit.diagnostics) {
          if (d.severity!=='recommendation') (d.severity==='error' ? item.errors : item.warnings).push(issueDetail(d))
        }
        const xml = await exchange<{content:string}>('book',JSON.stringify(pageInputs([p])), load)
        await verifyDrawio(xml.content,[p], load)
        item.roundtrip=true
      }
    } catch(e) { item.errors.push(problem(e).message) }
    item.warnings=[...new Set(item.warnings.map(s=>issueTitle(s)))]
  }
  const missing = files.flatMap((f,i)=>f.baseline.flatMap((p,j)=>
    present.has(i+'-'+j) ? [] : [f.name+' · '+p.name]))
  return {pages:report,missing}
}
