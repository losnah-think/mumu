import { useLayoutEffect, useMemo, useRef, useState } from 'react'
import type { FocusEvent, KeyboardEvent, PointerEvent } from 'react'
import {
  CircleAlert, Frame, Maximize2, Minimize2, Minus, MoveHorizontal, Plus, Route, Scan, SquarePen, Undo2, X,
} from 'lucide-react'
import { autoLayout, constrain, formats, isExternal, kinds, labelFields, moveNode, report, updateLabels, updateStyle } from './flow'
import type { Preview } from './flow'
import {ShapeTargets, ShapePanel} from './ShapeEditor'
import { SourceDiagram, SourcePanel } from './SourceDiagram'

type Props = {
  flow: string
  result: Preview
  lines: string[]
  valid: boolean
  expanded: boolean
  expand: () => void
  edit: (text: string) => void
  applyLabel: (id: string, label: string) => void
  jump: (line: number) => void
  notify: (message: string) => void
}

type Drag = {
  pointer: number
  sx: number
  sy: number
  element: SVGGElement | null
  label?: string
  delta?: DOMPoint
}

const initial = { x: 0, y: 0, zoom: 1 }

function returnView(canvas: HTMLDivElement, target?: SVGGElement) {
  const box = canvas.querySelector('svg')!.viewBox.baseVal
  const { clientWidth: width, clientHeight: height } = canvas
  if (!width || !height || !box.width || !box.height) return initial
  // The stage scales about its center after SVG has fit the viewBox into the canvas.
  const fit = Math.min(width / box.width, height / box.height)
  if (!target) {
    const scale = width / box.width
    return { x: 0, y: (box.height * scale - height) / 2, zoom: scale / fit }
  }
  const scale = Math.min(1.25, width / (2 * Number(target.dataset.rx) + 48))
  return {
    x: (box.x + box.width / 2 - Number(target.dataset.x)) * scale,
    y: (box.y + box.height / 2 - Number(target.dataset.y)) * scale,
    zoom: scale / fit,
  }
}

function NodeColors({ palette, getGroup }: { palette: string; getGroup: () => Element | undefined }) {
  const [custom, setCustom] = useState(palette)
  const [defaults, setDefaults] = useState(['#E4F3FF', '#185BA3', '#10284D'])
  const colors = custom ? custom.split(' ') : defaults
  // Read the theme before the first paint. The asynchronous toggle event
  // can otherwise race the first color edit with placeholder values.
  useLayoutEffect(() => {
    if (palette) return
    const group = getGroup()
    const shape = group?.querySelector('[fill][stroke]')
    const values = [shape?.getAttribute('fill'), shape?.getAttribute('stroke'), group?.querySelector('text')?.getAttribute('fill')]
    setDefaults(prev => prev.map((value, i) => /^#[\da-f]{6}$/i.test(values[i] ?? '') ? values[i]! : value))
  }, [palette])
  return <details className="node-colors">
    <summary>색상</summary>
    <input type="hidden" name="palette" value={custom} />
    <div className="row">
      {['배경', '테두리', '글자색'].map((name, i) => <label key={name}>{name}
        <input type="color" value={colors[i]} onChange={event => {
          const next = [...colors]
          next[i] = event.target.value.toUpperCase()
          setCustom(next.join(' '))
        }} />
      </label>)}
      <button type="button" className="link" disabled={!custom} onClick={() => setCustom('')}>기본 색상</button>
    </div>
    {palette && !custom && <small>적용하면 기본 색상으로 돌아갑니다.</small>}
  </details>
}

export default function Board({ flow, result, lines, valid, expanded, expand, edit, jump, notify, applyLabel }: Props) {
  const { svg } = result
  const canvas = useRef<HTMLDivElement>(null)
  const keyboardNode = useRef<string | undefined>(undefined)
  const drag = useRef<Drag | null>(null)
  const [selected, select] = useState('')
  const [view, setView] = useState(initial)
  const external = isExternal(result)
  const structured = result.diagram?.view
  const picking=!!structured && selected.startsWith('shape:')
  const objectEditor=structured && picking && valid ? {
    scene:structured.scene,selected:selected.slice(6),
    select:(key:string)=>select(key?'shape:'+key:''),apply:applyLabel,
  } : undefined
  const overlay = useMemo(()=>{
    if (isExternal(result)) return result
    if (!structured) return null
    return {...result,format:structured.language,engine:'view',diagramType:structured.family,
      title:result.diagram.title,revision:'',partial:false,
      edits:structured.records.flatMap(r=>r.fields.map(f=>({
        id:f.id,label:f.value,kind:f.kind,line:r.line,hint:r.role
      })))}
  },[result,structured])
  const numbered = !overlay && svg.includes(' data-flow-return=')
  const [previous, setPrevious] = useState<{ view: typeof initial; pill: SVGElement; target: SVGGElement }>()
  const node = !external && !structured ? result.diagram.nodes.find(n => n.id === selected) : undefined
  const evidence = node?.source && lines[node.source - 1]
  const sequence = result.diagram?.kind === 'sequence'
  const timed = result.diagram?.kind === 'timeline' || result.diagram?.kind === 'waterfall'
  const limits = timed ? '시간 축에 맞춰 배치됩니다. 시각은 문법에서 수정하세요.' : sequence ? '좌우 80px 이내 · 가로 이동만 가능' : '좌우 80px, 상하 50px 이내 · 그룹 경계 유지'
  const controls = useMemo(() => !external && node ? labelFields(flow, result, node) : [], [flow, result, node, external])
  const [problem, setProblem] = useState('')

  useLayoutEffect(() => {
    drag.current = null
    setProblem('')
    if (overlay) return
    for (const item of canvas.current!.querySelectorAll<SVGGElement>('g[data-id]')) {
      item.tabIndex = 0
      item.setAttribute('role', 'button')
      item.setAttribute('aria-pressed', String(item.dataset.id === selected))
      if (keyboardNode.current && keyboardNode.current === item.dataset.id && document.activeElement === document.body) {
        item.focus({ preventScroll: true })
      }
    }
    keyboardNode.current = undefined
  }, [svg, selected, overlay])

  useLayoutEffect(() => {
    setView(numbered ? returnView(canvas.current!) : initial)
  }, [numbered])

  useLayoutEffect(() => {
    setPrevious(undefined)
    if (!numbered) return
    for (const pill of canvas.current!.querySelectorAll<SVGElement>('[data-flow-return]')) {
      pill.tabIndex = 0
      pill.setAttribute('role', 'button')
      const label = pill.querySelector('title')?.textContent ?? pill.dataset.flowReturn
      pill.setAttribute('aria-label', label + ' 단계로 이동')
    }
  }, [numbered, svg])

  useLayoutEffect(() => {
    if (!previous) return
    const { target } = previous
    target.classList.add('return-target')
    target.focus({ preventScroll: true })
    setView(returnView(canvas.current!, target))
    return () => target.classList.remove('return-target')
  }, [previous])

  function follow(pill: SVGElement) {
    const target = canvas.current!.querySelector<SVGGElement>('g[data-id="' + CSS.escape(pill.dataset.flowReturn!) + '"]')
    if (!target) return
    select('')
    setPrevious({ view, pill, target })
  }

  function reveal(event: FocusEvent<HTMLDivElement>) {
    if (!event.target.matches(':focus-visible')) return
    const item = event.target.getBoundingClientRect()
    const frame = event.currentTarget.getBoundingClientRect()
    const margin = canvas.current!.parentElement!.offsetTop + 12
    if (item.left >= frame.left && item.right <= frame.right && item.top >= frame.top + margin && item.bottom <= frame.bottom - margin) return
    setView(v => ({
      ...v,
      x: v.x + (frame.left + frame.right - item.left - item.right) / 2,
      y: v.y + (frame.top + frame.bottom - item.top - item.bottom) / 2,
    }))
  }

  function zoomBy(step: number) {
    const zoom = Math.max(.5, view.zoom + step)
    const ratio = numbered ? zoom / view.zoom : 1
    setView({ x: view.x * ratio, y: view.y * ratio, zoom })
  }

  function place(group: SVGGElement, x: number, y: number, apply: boolean) {
    if (timed) {
      if (apply) notify(limits)
      return
    }
    const items = Array.from(canvas.current!.querySelectorAll<SVGGElement>('g[data-id]'), el => el.dataset)
    const target = constrain(group.dataset, items, x, y, sequence)
    const { id } = group.dataset
    if (!apply) {
      const { x, y } = target.blocked ? group.dataset : target
      group.setAttribute('transform', 'translate(' + x + ' ' + y + ')')
      return
    }
    if ('blocked' in target) return notify(target.blocked!)
    if (target.limited) notify(limits)
    else if (target.reset) notify('자동 배치 위치로 돌아왔습니다.')
    edit(target.reset ? autoLayout(flow, id!) : moveNode(flow, id!, target.x, target.y))
  }

  function start(event: PointerEvent<HTMLDivElement>) {
    if (!valid || event.button !== 0 || !event.isPrimary) return
    if (numbered && (event.target as Element).closest('[data-flow-return]')) return
    const element = (event.target as Element).closest<SVGGElement>('g[data-id]')
    const label = (event.target as Element).closest<SVGRectElement>('rect[data-label]')?.dataset.label
    event.currentTarget.setPointerCapture(event.pointerId)
    drag.current = { pointer: event.pointerId, sx: event.clientX, sy: event.clientY, element, label }
  }

  function move(event: PointerEvent<HTMLDivElement>) {
    const d = drag.current
    if (!d || d.pointer !== event.pointerId) return
    const dx = event.clientX - d.sx
    const dy = event.clientY - d.sy
    if (!d.delta && Math.hypot(dx, dy) < 4) return
    d.delta = new DOMPoint(dx, dy, 0, 0)
    if (!d.element) {
      setView({ ...view, x: view.x + dx, y: view.y + dy })
      d.sx = event.clientX
      d.sy = event.clientY
    } else {
      const matrix = d.element.ownerSVGElement!.getScreenCTM()
      if (!matrix) return
      const offset = d.delta.matrixTransform(matrix.inverse())
      d.delta = new DOMPoint(Number(d.element.dataset.x) + offset.x, Number(d.element.dataset.y) + offset.y)
      place(d.element, d.delta.x, d.delta.y, false)
    }
  }

  function stop(event: PointerEvent<HTMLDivElement>) {
    const d = drag.current
    if (!d || d.pointer !== event.pointerId) return
    drag.current = null
    if (d.element) {
      const { id, x, y } = d.element.dataset
      d.element.setAttribute('transform', 'translate(' + x + ' ' + y + ')')
      if (event.type === 'pointercancel' || !valid) return
      if (d.delta) place(d.element, d.delta.x, d.delta.y, true)
      else select(id!)
    } else if (!d.delta && event.type !== 'pointercancel') select(d.label ?? '')
  }

  function keyboard(event: KeyboardEvent<HTMLDivElement>) {
    if (event.key === 'Escape') return select('')
    const pill = numbered && (event.target as Element).closest<SVGElement>('[data-flow-return]')
    if (pill && (event.key === 'Enter' || event.key === ' ')) {
      event.preventDefault()
      return follow(pill)
    }
    const group = (event.target as Element).closest<SVGGElement>('g[data-id]')
    if (!group || !valid) return
    const { id, x, y } = group.dataset
    if (event.key === 'Enter' || event.key === ' ') {
      event.preventDefault()
      select(id!)
    } else if (event.key.startsWith('Arrow')) {
      event.preventDefault()
      keyboardNode.current = id
      const dx = Number(event.key === 'ArrowRight') - Number(event.key === 'ArrowLeft')
      const dy = Number(event.key === 'ArrowDown') - Number(event.key === 'ArrowUp')
      place(group, Number(x) + dx * 10, Number(y) + dy * 10, true)
    }
  }

  const drawing = useMemo(() => overlay ? null :
    <div className="drawing" ref={canvas} dangerouslySetInnerHTML={{ __html: svg }} />, [svg, overlay])
  const full = expanded ? '편집기 표시' : '그림만 보기'
  return <section className="board" aria-label="다이어그램" data-selected={overlay ? selected || undefined : node?.id}>
    <div className="canvas-title">
      <div className="metadata"><Route />{overlay
        ? <>{structured?'Flow':formats[overlay.format]}<span className="divider" /><span className="type-name">{overlay.diagramType}</span></>
        : <>{kinds[result.diagram!.kind]}<span className="divider" />노드 {result.diagram!.nodes.length}개</>}</div>
      {previous && <button className="tool auto return-back" onClick={() => {
        previous.pill.focus({ preventScroll: true })
        setView(previous.view)
        setPrevious(undefined)
      }}><Undo2 />이전 위치</button>}
      <button className="tool" title={full} aria-label={full} onClick={expand}>{expanded ? <Minimize2 /> : <Maximize2 />}</button>
    </div>
    <div className="viewport" onFocus={numbered ? reveal : undefined}
      onClick={numbered ? event => {
        const pill = (event.target as Element).closest<SVGElement>('[data-flow-return]')
        if (!pill) return
        event.preventDefault()
        follow(pill)
      } : undefined}
      aria-label={overlay ? '그림의 문구를 선택하거나 배경을 끌어 이동하세요.' : '배경을 끌면 화면이 이동합니다. 노드는 드래그하거나 방향키로 옮기세요.'}
      onPointerDown={start} onPointerMove={move} onPointerUp={stop} onPointerCancel={stop} onKeyDown={keyboard}>
      <div className="stage" style={{ transform: 'translate(' + view.x + 'px,' + view.y + 'px) scale(' + view.zoom + ')' }}>
        {overlay ? <SourceDiagram result={overlay} selected={selected} valid={valid&&!picking} select={select} /> : drawing}
        {objectEditor && <ShapeTargets {...objectEditor}/>}
      </div>
    </div>
    <div className="canvas-tools">
      {structured && structured.scene.shapes.length>0 && <button className="tool auto" disabled={!valid} aria-pressed={picking}
        onClick={()=>select(picking?'':'shape:'+(structured.scene.shapes.find(o=>o.kind==='text')??structured.scene.shapes[0]).key)}><Frame/>도형 편집</button>}
      {overlay ? <button className="tool auto" disabled={!valid || !!structured && !overlay.edits.length} aria-pressed={!picking && !!selected}
        onClick={() => select(selected && !picking ? '' : '0')}><SquarePen />{structured?'필드 편집':'원문 편집'}</button>
        : result.diagram!.nodes.some(n => n.pos) && <button className="tool auto" title="수동 위치를 모두 지우고 자동 배치" disabled={!valid}
        onClick={() => { edit(autoLayout(flow)); setView(initial) }}>
        <Frame />자동 배치
      </button>}
      <div className="zoom">
        <button title="축소" aria-label="축소" disabled={view.zoom <= .5} onClick={() => zoomBy(-.25)}><Minus /></button>
        <button title="기본 크기" onClick={() => setView(initial)}>{Math.round(view.zoom * 100)}%</button>
        <button title="확대" aria-label="확대" disabled={view.zoom >= (numbered ? 32 : 5)} onClick={() => zoomBy(.25)}><Plus /></button>
        <span className="divider" />
        {numbered && <button title="너비에 맞추기" aria-label="너비에 맞추기" onClick={() => setView(returnView(canvas.current!))}><MoveHorizontal /></button>}
        <button title="화면에 맞추기" aria-label="화면에 맞추기" onClick={() => setView(initial)}><Scan /></button>
      </div>
    </div>
    {objectEditor && <ShapePanel {...objectEditor}/>}
    {overlay && selected && valid && !picking && <SourcePanel result={overlay} flow={flow} selected={selected}
      select={select} apply={applyLabel} jump={jump} />}
    {!external && node && valid && <aside className="inspect" key={node.id} aria-label="노드 편집">
      <div className="row">
        <strong>노드 편집</strong>
        <button className="icon" onClick={() => select('')} aria-label="노드 정보 닫기"><X /></button>
      </div>
      <form onSubmit={event => {
        event.preventDefault()
        const fields = new FormData(event.currentTarget)
        try {
          const edits = controls.filter(control => !control.readOnly).map(({ target, edgeIndex, name }) =>
            ({ target, edgeIndex, label: String(fields.get(name) ?? '') }))
          edit(updateStyle(updateLabels(flow, edits, result.bindings), node, String(fields.get('palette') ?? '')))
          setProblem('')
        } catch (e) { setProblem(report(e).message) }
      }}>
        {controls.map(({ name, target, readOnly }) => <label key={name}>
          {'to' in target
            ? <>{sequence ? '메시지' : '조건·연결명'} → {result.diagram.nodes.find(item => item.id === target.to)?.label}</>
            : '노드 이름'}
          {readOnly && ' · 읽기 전용'}
          {target.label.includes('\n')
            ? <textarea name={name} defaultValue={target.label} readOnly={readOnly} required={!readOnly}/>
            : <input name={name} defaultValue={target.label} readOnly={readOnly}
                required={!readOnly && !!target.label} placeholder={readOnly ? undefined : '연결명 추가'} />}
        </label>)}
        <NodeColors palette={node.properties?.['flow.style'] ?? ''}
          getGroup={() => Array.from(canvas.current!.querySelectorAll<SVGGElement>('g[data-id]')).find(el => el.dataset.id === node.id)} />
        {problem && <p role="alert" className="error">{problem}</p>}
        <div className="row">
          <button type="button" className="link" onClick={() => { select(''); jump(node.line) }}>문법 {node.line}행으로 이동</button>
          <button className="primary">적용</button>
        </div>
      </form>
      {evidence ? <>
        {!evidence.includes(node.label) && <p className="error">원문과 다름 · 노드명과 근거 행을 대조하세요.</p>}
        <p><b>원문 {node.source}행</b> {evidence}</p>
      </> : <p>{node.source
        ? (lines.length ? '원문에 ' + node.source + '행이 없습니다.' : '저장된 근거 ' + node.source + '행 · 원문 별도 대조')
        : '이 노드에 연결된 원문이 없습니다.'}</p>}
      <small>자동 위치 기준 10px씩 이동 · {limits}</small>
      {node.pos && <button className="link" onClick={() => edit(autoLayout(flow, node.id))}>이 노드 위치 복원</button>}
    </aside>}
    {!valid && <span className="stale"><CircleAlert />마지막 미리보기</span>}
  </section>
}
