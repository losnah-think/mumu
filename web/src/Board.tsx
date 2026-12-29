import { useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react'
import type { FocusEvent, KeyboardEvent, PointerEvent } from 'react'
import {
  CircleAlert, Frame, Maximize2, Minimize2, Minus, MoveHorizontal, Plus, Route, Scan, SquarePen, X,
} from 'lucide-react'
import { autoLayout, constrain, formats, isExternal, kinds, labelFields, loadIcons, moveNode, report, setDimension, takesIcon, updateIcon, updateLabels, updateStyle } from './flow'
import type { IconSet, Preview } from './flow'
import {ShapeTargets, ShapePanel} from './ShapeEditor'
import { SourceDiagram, SourcePanel } from './SourceDiagram'
import type { Selection } from './live.ts'

type Props = {
  flow: string
  result: Preview
  lines: string[]
  valid: boolean
  optimizing: boolean
  expanded: boolean
  expand: () => void
  edit: (text: string) => void
  applyLabel: (id: string, label: string) => void
  jump: (line: number) => void
  notify: (message: string) => void
  highlight?: string[]
  onSelect?: (selection: Selection) => void
}

type Wire = { paths: SVGPathElement[]; nodes: SVGGElement[]; bridges: SVGGElement[]; label: string }

type Drag = {
  pointer: number
  sx: number
  sy: number
  element: SVGGElement | null
  label?: string
  wire?: Wire
  delta?: DOMPoint
}

const initial = { x: 0, y: 0, zoom: 1 }

function widthView(canvas: HTMLDivElement) {
  const box = canvas.querySelector('svg')!.viewBox.baseVal
  const { clientWidth: width, clientHeight: height } = canvas
  if (!width || !height || !box.width || !box.height) return initial
  const scale = width / box.width
  const fit = Math.min(scale, height / box.height)
  return { x: 0, y: (box.height * scale - height) / 2, zoom: scale / fit }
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

function NodeIcons({ icon }: { icon: string }) {
  const [sets, setSets] = useState<IconSet[]>([])
  const [failed, fail] = useState(false)
  const [chosen, choose] = useState(icon)
  useEffect(() => { loadIcons().then(setSets, () => fail(true)) }, [])
  useEffect(() => choose(icon), [icon])
  const current = sets.flatMap(set => set.icons).find(item => item.name === chosen)
  const option = ({ name, label, svg }: IconSet['icons'][number]) => <label key={name}>
    <input type="radio" name="icon-choice" checked={chosen === name} onChange={() => choose(name)} />
    <span aria-hidden="true" dangerouslySetInnerHTML={{ __html: svg }} />{label}
  </label>
  return <details className="node-icons">
    <summary>아이콘{chosen && ' · ' + (current?.label ?? chosen)}</summary>
    <input type="hidden" name="icon" value={chosen} />
    {sets.length ? <div className="icon-list" role="radiogroup" aria-label="노드 아이콘">
      {sets.map((set, i) => <div key={set.label} role="group" aria-label={set.label}>
        <b aria-hidden="true">{set.label}</b>
        <div className="icon-grid">
          {i === 0 && option({ name: '', label: '없음', svg: '' })}
          {set.icons.map(option)}
        </div>
      </div>)}
    </div> : <small role="status">{failed ? '아이콘을 불러오지 못했습니다. 노드를 다시 선택해 주세요.' : '아이콘을 불러오고 있습니다.'}</small>}
  </details>
}

export default function Board({ flow, result, lines, valid, optimizing, expanded, expand, edit, jump, notify, applyLabel, highlight, onSelect }: Props) {
  const { svg } = result
  const canvas = useRef<HTMLDivElement>(null)
  const keyboardNode = useRef<string | undefined>(undefined)
  const drag = useRef<Drag | null>(null)
  const [selected, select] = useState('')
  const [view, setView] = useState(initial)
  const fitted = useRef<typeof initial | undefined>(undefined)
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
  const routed = !overlay && svg.includes(' data-flow-route=')
  const wires = useRef(new Map<string, Wire>())
  const [pinned, pin] = useState<Wire>()
  const [hovered, hover] = useState<Wire>()
  const active = pinned ?? hovered
  const node = !external && !structured ? result.diagram.nodes.find(n => n.id === selected) : undefined
  const isometric = !overlay && !!result.diagram?.isometric
  const evidence = node?.source && lines[node.source - 1]
  const sequence = result.diagram?.kind === 'sequence'
  const timed = result.diagram?.kind === 'timeline' || result.diagram?.kind === 'waterfall'
  const limits = timed ? '시간 축에 맞춰 배치됩니다. 시각은 문법에서 수정하세요.' : sequence ? '좌우 80px 이내 · 가로 이동만 가능' : '좌우 80px, 상하 50px 이내 · 그룹 경계 유지'
  const flatOnly = external ? 'Flow로 변환한 뒤 2.5D로 볼 수 있습니다.' : structured || timed ? '이 도표는 2D로 표시합니다.' : undefined
  const controls = useMemo(() => valid && !external && node ? labelFields(flow, result, node) : [], [flow, result, node, external, valid])
  const [problem, setProblem] = useState('')
  const field = overlay && !picking ? overlay.edits.find(item => item.id === selected) : undefined
  const picked = node ?? field
  const selection: Selection = picked ? { id: picked.id, label: picked.label, line: picked.line } : null

  useEffect(() => {
    onSelect?.(selection)
  }, [selection?.id, selection?.label, selection?.line])

  useLayoutEffect(() => {
    if (!highlight?.length || overlay || optimizing) return
    const items = Array.from(canvas.current!.querySelectorAll<SVGGElement>('g[data-id]')).filter(item => highlight.includes(item.dataset.id!))
    for (const item of items) item.classList.add('live-changed')
    return () => items.forEach(item => item.classList.remove('live-changed'))
  }, [highlight])

  useLayoutEffect(() => {
    drag.current = null
    setProblem('')
    if (overlay || optimizing) return
    for (const item of canvas.current!.querySelectorAll<SVGGElement>('g[data-id]')) {
      item.tabIndex = 0
      item.setAttribute('role', 'button')
      item.setAttribute('aria-pressed', String(item.dataset.id === selected))
      if (keyboardNode.current && keyboardNode.current === item.dataset.id && document.activeElement === document.body) {
        item.focus({ preventScroll: true })
      }
    }
    keyboardNode.current = undefined
  }, [svg, selected, overlay, optimizing])

  function fitWidth() {
    fitted.current = widthView(canvas.current!)
    setView(fitted.current)
  }

  useLayoutEffect(() => {
    // The final routes can be wider than the first frame. A manual zoom or pan replaces the fitted view.
    if (routed && !isometric) {
      if (!fitted.current || view === fitted.current) fitWidth()
    } else if (fitted.current) {
      fitted.current = undefined
      setView(initial)
    }
  }, [routed, isometric, svg])

  useLayoutEffect(() => {
    pin(undefined)
    hover(undefined)
    if (!routed || optimizing) return
    const drawing = canvas.current!
    const nodes = new Map(Array.from(drawing.querySelectorAll<SVGGElement>('g[data-id]'), n => [n.dataset.id, n]))
    const paths = drawing.querySelectorAll<SVGPathElement>('path[data-flow-route]')
    const routes = new Map<string, Wire>()
    const hits = document.createElementNS('http://www.w3.org/2000/svg', 'g')
    hits.setAttribute('class', 'wire-hits')
    paths[0]?.before(hits)
    for (const path of paths) {
      const { flowRoute, flowChain, flowFrom, flowTo } = path.dataset
      const key = flowChain ? 'chain-' + flowChain : 'edge-' + flowRoute
      const wire: Wire = wires.current.get(key) ?? { paths: [], nodes: [], bridges: [], label: '' }
      wires.current.set(key, wire)
      routes.set(flowRoute!, wire)
      wire.paths.push(path)
      for (const id of [flowFrom, flowTo]) {
        const n = nodes.get(id)
        if (n && !wire.nodes.includes(n)) wire.nodes.push(n)
      }
      // Keep all original strokes above the wider pointer targets, including at crossings.
      const hit = document.createElementNS('http://www.w3.org/2000/svg', 'path')
      hit.setAttribute('d', path.getAttribute('d')!)
      hits.append(hit)
      hit.dataset.wire = path.dataset.wire = key
      const badge = path.nextElementSibling
      const label = badge?.nextElementSibling
      if (badge?.matches('rect') && label?.matches('g[data-flow-label]:not([data-id])')) {
        badge.setAttribute('data-wire', key)
        label.setAttribute('data-wire', key)
      }
    }
    for (const bridge of drawing.querySelectorAll<SVGGElement>('g[data-flow-bridge][data-over]')) {
      const wire = routes.get(bridge.dataset.over!)
      if (!wire) continue
      bridge.dataset.wire = wire.paths[0].dataset.wire
      wire.bridges.push(bridge)
    }
    for (const wire of wires.current.values()) {
      wire.label = wire.nodes.map(n => n.getAttribute('aria-label')).join(' → ')
      const first = wire.paths[0]
      first.tabIndex = 0
      first.setAttribute('role', 'button')
      first.setAttribute('aria-label', wire.label + ' 경로 강조')
      first.setAttribute('aria-pressed', 'false')
    }
    return () => {
      wires.current.clear()
      hits.remove()
    }
  }, [routed, svg, optimizing])

  useLayoutEffect(() => {
    if (!active) return
    const parts = [...active.paths, ...active.nodes, ...active.bridges]
    for (const item of parts) item.classList.add('wire-active')
    // Repaint the shared rail over coincident returns, but underneath joins and bridges.
    const tail = active.paths.at(-1)!
    const rail = document.createElementNS('http://www.w3.org/2000/svg', 'path')
    if (active.paths.length > 1 && !tail.nextElementSibling?.matches('rect[data-wire]')) {
      rail.setAttribute('d', tail.getAttribute('d')!)
      rail.setAttribute('class', 'wire-active wire-rail')
      canvas.current!.querySelector('[data-flow-join], [data-flow-bridge], g[data-id]')?.before(rail)
    }
    active.paths[0].setAttribute('aria-pressed', String(!!pinned))
    return () => {
      rail.remove()
      for (const item of parts) item.classList.remove('wire-active')
      active.paths[0].setAttribute('aria-pressed', 'false')
    }
  }, [active, pinned])

  useLayoutEffect(() => {
    if (!pinned) return
    const dismiss = (event: globalThis.KeyboardEvent) => {
      if (event.key === 'Escape') trace()
    }
    document.addEventListener('keydown', dismiss)
    return () => document.removeEventListener('keydown', dismiss)
  }, [pinned])

  function wireAt(target: EventTarget) {
    const key = (target as Element).closest<SVGElement>('[data-wire]')?.dataset.wire
    return key ? wires.current.get(key) : undefined
  }

  function trace(wire?: Wire) {
    hover(undefined)
    pin(wire)
    wire?.paths[0].focus({ preventScroll: true })
  }

  function reveal(event: FocusEvent<HTMLDivElement>) {
    if (!event.target.matches(':focus-visible')) return
    const wire = wireAt(event.target)
    hover(wire)
    const item = (wire?.nodes[0] ?? event.target).getBoundingClientRect()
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
    const ratio = routed ? zoom / view.zoom : 1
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
    const element = (event.target as Element).closest<SVGGElement>('g[data-id]')
    const label = (event.target as Element).closest<SVGRectElement>('rect[data-label]')?.dataset.label
    event.currentTarget.setPointerCapture(event.pointerId)
    const wire = routed ? wireAt(event.target) : undefined
    if (wire) event.preventDefault()
    drag.current = { pointer: event.pointerId, sx: event.clientX, sy: event.clientY, element, label, wire }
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
      // The parent is the projected plane in the 2.5D view, otherwise the drawing itself.
      const matrix = (d.element.parentNode as SVGGraphicsElement).getScreenCTM()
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
    } else if (!d.delta && event.type !== 'pointercancel') {
      if (routed) trace(d.wire)
      select(d.label ?? '')
    }
  }

  function keyboard(event: KeyboardEvent<HTMLDivElement>) {
    if (event.key === 'Escape') {
      hover(undefined)
      return select('')
    }
    const wire = routed && wireAt(event.target)
    if (wire && (event.key === 'Enter' || event.key === ' ')) {
      event.preventDefault()
      return trace(wire)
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
      <div className="metadata"><Route />{active
        ? <span className="wire-caption" title={active.label} role="status">{active.label}</span>
        : overlay
        ? <>{structured?'Flow':formats[overlay.format]}<span className="divider" /><span className="type-name">{overlay.diagramType}</span></>
        : <>{kinds[result.diagram!.kind]}<span className="divider" />노드 {result.diagram!.nodes.length}개</>}</div>
      <div className="zoom views" role="group" aria-label="보기 전환" title={flatOnly}>
        {[false, true].map(tilt => <button key={String(tilt)} disabled={!valid || tilt && !!flatOnly} aria-pressed={isometric === tilt}
          onClick={() => {
            if (isometric === tilt) return
            setView(initial)
            edit(setDimension(flow, tilt))
          }}>{tilt ? '2.5D' : '2D'}</button>)}
      </div>
      <button className="tool" title={full} aria-label={full} onClick={expand}>{expanded ? <Minimize2 /> : <Maximize2 />}</button>
    </div>
    <div className="viewport" onFocus={routed ? reveal : undefined}
      onPointerOver={routed ? event => {
        if (!drag.current && event.pointerType !== 'touch') hover(wireAt(event.target))
      } : undefined}
      onClick={routed ? event => {
        if (event.detail === 0) trace(wireAt(event.target))
      } : undefined}
      onPointerLeave={routed ? () => hover(undefined) : undefined}
      onBlur={routed ? () => hover(undefined) : undefined}
      onWheel={routed ? event => {
        if (event.ctrlKey || event.metaKey || drag.current) return
        const { deltaX, deltaY } = event
        setView(v => ({ ...v, x: v.x - deltaX, y: v.y - deltaY }))
      } : undefined}
      aria-label={routed ? '연결선을 선택해 경로를 강조하세요. 빈 곳을 누르거나 Esc를 누르면 해제됩니다.' :
        overlay ? '그림의 문구를 선택하거나 배경을 끌어 이동하세요.' : '배경을 끌면 화면이 이동합니다. 노드는 드래그하거나 방향키로 옮기세요.'}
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
        <button title="확대" aria-label="확대" disabled={view.zoom >= (routed ? 32 : 5)} onClick={() => zoomBy(.25)}><Plus /></button>
        <span className="divider" />
        {routed && <button title="너비에 맞추기" aria-label="너비에 맞추기" onClick={fitWidth}><MoveHorizontal /></button>}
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
          const styled = updateStyle(updateLabels(flow, edits, result.bindings), node, String(fields.get('palette') ?? ''))
          edit(takesIcon(result.diagram.kind, node) ? updateIcon(styled, node, String(fields.get('icon') ?? '')) : styled)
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
        {takesIcon(result.diagram.kind, node) && <NodeIcons icon={node.properties?.['flow.icon'] ?? ''} />}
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
    {!valid && <span className="stale">{optimizing ? <><Route />연결선 정리 중</> : <><CircleAlert />마지막 미리보기</>}</span>}
  </section>
}
