import { Download } from 'lucide-react'
import { download } from './flow'
import {issueDetail} from './issues'

export type Profile = 'standard' | 'showcase'
export type Audit = {
  profile: Profile; passed: boolean; errors: number; warnings: number; recommendations: number
  outputPorts?: { node: string; line: number; summary: string; ports: { name: string; targets: string[] }[] }[]
  diagnostics: { code?: string; severity: 'warning' | 'error' | 'recommendation'; line: number; message: string; fix: string }[]
  coverage: { sources: number; owners: number; nodes: number; components: number; verified?: number | null }
}

export function Quality({ audit, check, jump, title, busy }: {
  audit: Audit; check: (profile: Profile) => void; jump: (line: number) => void; title: string; busy: boolean
}) {
  const { nodes, sources, owners, components, verified } = audit.coverage
  return <>
    <div className="row">
      <label htmlFor="profile">검사 기준</label>
      <select id="profile" aria-label="검사 기준" value={audit.profile} disabled={busy} onChange={e=>check(e.target.value as Profile)}>
        <option value="standard">일반 · 오류 검사</option><option value="showcase">상세 · 경고 포함</option>
      </select>
    </div>
    <div className="audit-summary">
      <strong>{audit.passed ? '기준 통과' : '수정 필요'}</strong>
      <p>오류 {audit.errors} · 경고 {audit.warnings} · 권장 {audit.recommendations}</p>
      <small>노드 {nodes} · 연결된 묶음 {components} · 담당 지정 {owners} · 근거 지정 {sources}
        {verified != null ? ' · 원문 일치 ' + verified : ' · 원문 대조 생략'}</small>
    </div>
    {!!audit.outputPorts?.length && <details>
      <summary>분기별 연결 확인 · {audit.outputPorts.length}곳</summary>
      <div className="feature-items">{audit.outputPorts.map(({node, line, summary, ports}) =>
        <button key={node} onClick={() => jump(line)}>
          <small>{node} · {line}행 · {summary}</small>
          {ports.map(port => <b key={port.name}>{port.name} → {port.targets.join(', ') || '미연결'}</b>)}
        </button>)}</div>
    </details>}
    {!!audit.diagnostics.length && <div className="feature-items">{audit.diagnostics.map((d,i)=>
      <button key={i} onClick={() => jump(d.line || 1)}>
        <small className={d.severity === 'error' ? 'error' : ''}>
          {{ error: '오류', warning: '경고', recommendation: '권장' }[d.severity]} · {d.line || 1}행</small>
          <b>{issueDetail(d)}</b>
      </button>)}</div>}
    <button className="secondary" onClick={()=>download(title+' 품질 검사', 'json', JSON.stringify(audit, null, 2))}><Download />검사 결과 저장</button>
  </>
}
