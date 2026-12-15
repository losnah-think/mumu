import { useLayoutEffect, useMemo, useRef, useState } from 'react'
import { X } from 'lucide-react'
import { editorText, formats } from './flow'
import type { ExternalPreview } from './flow'

const names: Record<string, string> = {
  name:'이름',key:'키',date:'날짜',duration:'기간',label:'표시 문구',text:'문구',color:'색상',
  source:'시작점',target:'끝점',participant:'참여자',property:'속성',command:'명령',value:'값',type:'유형',time:'시간',
  identifier: '식별자', branch: '브랜치', number: '숫자', boolean: '참·거짓',
  node: '노드 이름', edge: '연결명', message: '메시지', title: '제목', note: '주석',
  field: '항목', group: '그룹 이름', condition: '조건', literal: '표시 문구',
}

function normalized(label: string) {
  return label.replace(/\s+/g, ' ').trim()
}

// Never insert foreign SVG nodes, markup or styles into the app. Copy only
// finite coordinates and match unique labels. The list handles ambiguous text.
function hitAreas({ svg, edits }: ExternalPreview) {
  if (!edits.length || /<!DOCTYPE/i.test(svg)) return
  const root = new DOMParser().parseFromString(svg, 'image/svg+xml').documentElement
  const view = root.getAttribute('viewBox')?.trim().split(/[\s,]+/).map(Number)
  if (root.localName !== 'svg' || !view || view.length !== 4 || !view.every(Number.isFinite) || view[2] <= 0 || view[3] <= 0) return
  const byText = new Map<string, number>()
  edits.forEach(({ label }, index) => {
    const text = normalized(label)
    byText.set(text, byText.has(text) ? -1 : index)
  })
  const boxes = []
  for (const element of root.querySelectorAll('[data-flow-box]')) {
    const text = normalized(element.getAttribute('data-flow-label') ?? element.textContent ?? '')
    const index = byText.get(text) ?? byText.get(text.replace(/^\[(.+)\]$/, '$1'))
    if (index === undefined || index < 0) continue
    const bounds = element.getAttribute('data-flow-box')!.trim().split(/\s+/).map(Number)
    if (bounds.length !== 4 || !bounds.every(Number.isFinite)) continue
    const [x, y, width, height] = bounds
    if (width > 0 && height > 0) boxes.push({ index, x, y, width, height })
  }
  return { viewBox: view.join(' '), boxes }
}

export function SourceDiagram({ result, selected, valid, select }: {
  result: ExternalPreview
  selected: string
  valid: boolean
  select: (index: string) => void
}) {
  const image = useRef<HTMLImageElement>(null)
  const areas = useMemo(() => hitAreas(result), [result])
  useLayoutEffect(() => {
    const url = URL.createObjectURL(new Blob([result.svg], { type: 'image/svg+xml' }))
    image.current!.src = url
    return () => URL.revokeObjectURL(url)
  }, [result.svg])
  return <>
    <img className="source-image" draggable={false} ref={image} alt={formats[result.format] + ' · ' + result.title} />
    {valid && areas && <svg className="source-overlay" viewBox={areas.viewBox}>
      {areas.boxes.map(({ index, x, y, width, height }, i) => {
        const item = result.edits[index]
        return <rect key={i} data-label={index} role="button" tabIndex={0} aria-pressed={selected === String(index)}
          aria-label={item.label + ' · 원문 ' + item.line + '행 편집'}
          x={x - 2} y={y - 2} width={width + 4} height={height + 4} rx={2}
          onKeyDown={event => {
            if (event.key === 'Enter' || event.key === ' ') {
              event.preventDefault()
              select(String(index))
            }
          }} />
      })}
    </svg>}
  </>
}

type RangeProps = {
  flow: string
  revision: string
  initial?: number
  apply: (id: string, value: string) => void
  jump: (line: number) => void
}

export function SourceRange({ flow, revision, initial, apply, jump }: RangeProps) {
  const lines = editorText(flow).split('\n')
  if (lines.at(-1) === '' && lines.length > 1) lines.pop()
  const start = Math.min(lines.length, initial || 1)
  const [first, setFirst] = useState(start)
  const [last, setLast] = useState(initial ? start : lines.length)
  const [empty, setEmpty] = useState('')
  const before = lines.slice(first - 1, last).join('\n')
  function bound(n: number) {
    return Math.min(lines.length, Math.max(1, Math.trunc(n || 1)))
  }
  return <form className="source-range" onSubmit={e => {
    e.preventDefault()
    const value = String(new FormData(e.currentTarget).get('sourceText'))
    if (before !== value) apply(`range:${revision}:${first}:${last}`, value)
  }}>
    <div className="row">
      <label>시작 행<input type="number" min="1" max={lines.length} required value={empty === 'first' ? '' : first} onBlur={() => setEmpty('')}
        onChange={e => {
          if (!e.target.value) { setEmpty('first'); return }
          setEmpty('')
          const n = bound(e.target.valueAsNumber)
          setFirst(n); setLast(Math.max(last, n)) }} /></label>
      <label>끝 행<input type="number" min="1" max={lines.length} required value={empty === 'last' ? '' : last} onBlur={() => setEmpty('')}
        onChange={e => {
          if (!e.target.value) { setEmpty('last'); return }
          setEmpty('')
          const n = bound(e.target.valueAsNumber)
          setLast(n); setFirst(Math.min(first, n)) }} /></label>
      <button type="button" className="link" onClick={() => { setEmpty(''); setFirst(1); setLast(lines.length) }}>전체 선택</button>
    </div>
    <label>선택한 문법
      <textarea key={first + '-' + last} name="sourceText" spellCheck={false} wrap="off"
        rows={Math.min(13, Math.max(4, last-first+2))} defaultValue={before} />
    </label>
    <small>선택한 구간의 연결과 구조도 바뀔 수 있습니다. Rust로 렌더링에 성공하면 원문에 반영합니다.</small>
    <div className="row">
      <button type="button" className="link" onClick={() => jump(first)}>문법 {first}행으로 이동</button>
      <button className="primary">검증 후 적용</button>
    </div>
  </form>
}

export function SourcePanel({ result, flow, selected, select, apply, jump }: {
  result: ExternalPreview
  flow: string
  selected: string
  select: (index: string) => void
  apply: (id: string, label: string) => void
  jump: (line: number) => void
}) {
  const structured=result.engine==='view'
  const item = result.edits[Number(selected)]
  const [syntax, setSyntax] = useState(false)
  const row = item && editorText(flow).split('\n')[item.line - 1]
  function go(line: number) {
    select('')
    jump(line)
  }
  return <aside className="inspect source-panel" aria-label="원문 편집">
    <div className="row">
      <strong>{structured?'필드 편집':'원문 편집'}</strong>
      <button className="icon" onClick={() => select('')} aria-label="원문 편집 닫기"><X /></button>
    </div>
    {item && !structured && <div className="source-tabs">
      <button aria-pressed={!syntax} onClick={() => setSyntax(false)}>항목 편집</button>
      <button aria-pressed={syntax} onClick={() => setSyntax(true)}>구간 편집</button>
    </div>}
    {structured && !item ? <p>필드 재선택 필요</p> : !item || syntax ? <SourceRange key={result.revision + selected} revision={result.revision}
      initial={item?.line} flow={flow} apply={apply} jump={go} /> : <>
      <label>편집할 항목
        <select value={selected} onChange={e => select(e.target.value)}>
          {result.edits.map((edit, i) => <option key={edit.id} value={i}>
            {edit.line}행 · {names[edit.kind]??edit.kind} · {edit.label}
          </option>)}
        </select>
      </label>
      <form key={item.id} onSubmit={event => {
        event.preventDefault()
        const label = String(new FormData(event.currentTarget).get('label'))
        if (label !== item.label) apply(item.id, label)
      }}>
        <label>{names[item.kind]??item.kind} · {item.hint}
          {item.kind === 'boolean'
            ? <select name="label" defaultValue={item.label}><option>true</option><option>false</option></select>
            : <input aria-label={names[item.kind]??item.kind} name="label" defaultValue={item.label} required /> }
        </label>
        <div className="row">
          <button type="button" className="link" onClick={() => go(item.line)}>문법 {item.line}행으로 이동</button>
          <button className="primary">적용</button>
        </div>
      </form>
      <code>{row}</code>
    </>}
    {item && !syntax && result.partial && <small>목록에 없는 항목은 구간 편집에서 수정하세요.</small>}
    {!!result.blocks?.length && <details>
      <summary>문법 블록 {result.blocks.length}개</summary>
      {result.blocks.map((block, i) =>
        <button className="link" key={i} onClick={() => go(block.line)}>{block.line}행 · {block.kind} {block.label}</button>)}
    </details>}
  </aside>
}
