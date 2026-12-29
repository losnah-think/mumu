export const kinds = {
  flow: '플로차트', mindmap: '마인드맵', sequence: '시퀀스', erd: 'ERD', class: '클래스', c4: 'C4', architecture: '아키텍처', ml: '머신러닝',
  sysml: 'SysML', bpmn: 'BPMN', network: '네트워크', swimlane: '스윔레인',
  dataflow: '데이터 흐름', lifecycle: '상태 전이', tree: '트리', timeline: '타임라인', waterfall: '워터폴',
}
export type Kind = keyof typeof kinds
export const formats = { flow: 'Flow', mermaid: 'Mermaid', plantuml: 'PlantUML' }
export type Format = keyof typeof formats
const extensions = { flow: 'flow', mmd: 'mermaid', mermaid: 'mermaid', puml: 'plantuml', plantuml: 'plantuml', pu: 'plantuml' } as const
type SourceExtension = keyof typeof extensions
export const acceptedFiles = Object.keys(extensions).map(ext => '.' + ext).join(',')

const content = (row: string) => !!row.trim() && !/^\s*(?:#|\/\/)/.test(row)

function indentHeader(first: string) {
  // A colon in a quoted title or a trailing comment is not a block delimiter.
  const header = first.replace(/"(?:\\.|[^"\\])*"|#.*|\/\/.*/g, token => token.startsWith('"') ? token : '').trim()
  const word = header.split(/[\s"]/, 1)[0]
  return header.endsWith(':') && (word === 'workflow' || Object.hasOwn(kinds, word))
}

export function formatOf(source: string): Format {
  // Keep the shared mindmap and architecture prefixes aligned with src/source.rs.
  const first = source.split(/\r?\n/).find(content)?.trimStart()
  if (!first) return 'flow'
  if (/^@start/.test(first) || (/^('|\/')/.test(first) && /^\s*@start/m.test(source))) return 'plantuml'
  if (indentHeader(first)) return 'flow'
  const word = first.split(/[\s"]/, 1)[0]
  if (!word || word === 'workflow' || word === 'view') return 'flow'
  if (!Object.hasOwn(kinds, word)) return 'mermaid'
  if (word === 'mindmap' || word === 'architecture' || word === 'timeline') return first.slice(word.length).trimStart().startsWith('"') ? 'flow' : 'mermaid'
  return 'flow'
}

export function sourceExtension(format: Format, filename: string): SourceExtension {
  const ext = filename.split('.').at(-1)?.toLowerCase() as SourceExtension
  return extensions[ext] === format ? ext : format === 'mermaid' ? 'mmd' : format === 'plantuml' ? 'puml' : 'flow'
}

// A textarea represents all line breaks as LF. Preserve the source's BOM and
// each original line ending outside the edited range, even for mixed files.
export function editorText(source: string) {
  return source.replace(/^\uFEFF/, '').replace(/\r\n?/g, '\n')
}

export function restoreText(source: string, value: string) {
  const bom = source.startsWith('\uFEFF') ? '\uFEFF' : ''
  if (!source.includes('\r')) return bom + value
  const breaks = source.match(/\r\n?|\n/g)!
  const before = editorText(source).split('\n')
  const after = value.split('\n')
  const delta = after.length - before.length
  let suffix = after.length
  while (suffix > Math.max(0, delta) && after[suffix - 1] === before[suffix - delta - 1]) suffix--
  let index = 0
  return bom + value.replace(/\n/g, () => {
    const original = index >= suffix ? index - delta : index
    index++
    return breaks[original] ?? breaks[0]
  })
}

export type NodeData = { id: string; label: string; line: number; kind?: string; source?: number; pos?: [number, number]; properties?: Record<string, string> }
export type EdgeData = { from: string; to: string; label: string; line: number }
export type StructuredView = {
  scene:{bounds:number[];shapes:{id:string;key:string;kind:string;label:string;bounds:number[];color:string;channel:string;dx:number;dy:number;line:number|null}[]}
  family:string; language:'mermaid'|'plantuml'; partial:boolean; unsupported:string[]; recovery?:string
  records:{role:string;line:number;fields:{id:string;kind:string;value:string;start:number;end:number}[]}[]
}
type Diagram = { view?:StructuredView; isometric?: boolean; title: string; kind: Kind; nodes: NodeData[]; edges: EdgeData[] }
type Rendering = {
  svg: string
  warnings: { code: string; message: string; line: number }[]
  changes: string[]
}
export type EditableLabel = { id: string; label: string; kind: string; hint: string; line: number }
export type ExternalPreview = Rendering & {
  format: 'mermaid' | 'plantuml'
  title: string
  diagramType: string
  diagram: Diagram | null
  partial: boolean
  unsupported?: string[]
  engine?: string
  revision: string
  fields?: EditableLabel[]
  edits: EditableLabel[]
  blocks?: { kind: string; label: string; line: number }[]
}
export type Binding = {
  kind: 'node' | 'edge'
  id: string
  line: number
  start: number
  end: number
  quoted: boolean
  insert?: string
  label: string
}
type FlowPreview = Rendering & { format?: 'flow'; diagram: Diagram; bindings?: Binding[] }
export type Preview = FlowPreview | ExternalPreview

export function isExternal(data: Preview): data is ExternalPreview {
  return data.format === 'mermaid' || data.format === 'plantuml'
}

export function checkExternal(format: Format, data: Preview) {
  if (!isExternal(data) || data.format !== format || !Array.isArray(data.edits)) {
    throw new Problem('원문 형식과 미리보기 결과가 일치하지 않습니다.')
  }
  return data.fields?.length ? { ...data, edits: [...data.edits, ...data.fields], fields: undefined } : data
}

export class Problem extends Error {
  line?: number
  revision?: string
  constructor(message: string, line?: number, revision?: string) {
    super(message)
    this.line = line
    this.revision = revision
  }
}

export function report(error: unknown) {
  return error instanceof Problem ? error : new Problem('브라우저에서 처리하지 못했습니다. 원문을 보관한 뒤 다시 시도해 주세요.')
}

type Wasm = {
  preview: (flow: string, previous: string) => string
  render_source: (flow: string, previous: string) => string
  exchange_source: (format: string, input: string) => string
  edit_source: (flow: string, id: string, label: string) => string
}
const enginePath = () => new URL('wasm/flow.js', document.baseURI).href
let wasm: Promise<Wasm> | undefined
export async function loadEngine(): Promise<Wasm> {
  if (!wasm) {
    wasm = import(/* @vite-ignore */ enginePath()).then(async engine => {
      await engine.default()
      return engine
    }).catch(() => {
      wasm = undefined
      throw new Problem('WebAssembly 엔진을 불러오지 못했습니다. 브라우저 설정과 wasm 파일 경로를 확인해 주세요.')
    })
  }
  return wasm
}

export type Page = { name: string; flow: string; warnings: string[]; lines?: string[]; file?: number; part?: number; origin?: {file:number; part:number} }
export type ExportType = 'drawio' | 'drawio.svg' | 'ir' | 'html' | 'book' | 'archify-new'
export async function exchange<T>(format: ExportType | 'icons' | 'n8n' | 'formula' | 'archify-update' | 'archify-audit' | 'archify-recover' | 'drawio-recover' | 'drawio-update' | 'foreign-flow' | 'view-source' | 'archify' | 'pages' | 'standard' | 'showcase', flow: string, load = loadEngine): Promise<T> {
  const engine = await load()
  const data = JSON.parse(engine.exchange_source(format, flow))
  if (data.error) throw new Problem(data.error)
  return data as T
}

type FormulaInputs = Record<string, string | number | boolean>
export async function compileFormula(source: string, variables: string): Promise<{ flow: string; inputs: FormulaInputs } | { error: string }> {
  try {
    const result = await exchange<{ content: string; inputs: FormulaInputs }>('formula', JSON.stringify([source, variables]))
    return { flow: result.content, inputs: result.inputs ?? {} }
  } catch (error) {
    return { error: error instanceof Error ? error.message : '수식을 확인해 주세요.' }
  }
}

export function largeFlow(flow: string) {
  const lines = flow.split('\n')
  if (lines.length <= 40 || !/^(?:flow|workflow)(?=[\s"])/.test(lines.find(content)?.trimStart() ?? '')) return false
  // Count statements in both block syntaxes, skipping explicit links.
  let count = 0
  return lines.some(line => content(line) && !/^\s*\S+\s*->/.test(line) && ++count > 40)
}

let idleWorker: Worker | undefined

type FirstFrame = (frame: FlowPreview) => void

function workerPreview(flow: string, previous: string, signal?: AbortSignal, onFirst?: FirstFrame) {
  let worker: Worker
  try {
    worker = idleWorker ?? new Worker(new URL('./flow.worker.ts', import.meta.url), { type: 'module' })
    idleWorker = undefined
  } catch {
    return undefined
  }
  return new Promise<string | undefined>(resolve => {
    let active = true
    const stop = () => finish()
    function finish(raw?: string) {
      if (!active) return
      active = false
      signal?.removeEventListener('abort', stop)
      worker.onmessage = worker.onmessageerror = worker.onerror = null
      // Keep one warm engine. Synchronous WASM can only be interrupted by terminating its worker.
      if (raw !== undefined && !idleWorker) idleWorker = worker
      else worker.terminate()
      resolve(raw)
    }
    worker.onmessage = ({ data }) => {
      if (!active) return
      if (typeof data?.first === 'string') {
        if (!onFirst) return
        let frame
        try { frame = JSON.parse(data.first) } catch { return }
        if (!frame?.error && typeof frame?.svg === 'string' && Array.isArray(frame.diagram?.nodes) && Array.isArray(frame.diagram.edges)) {
          onFirst(frame)
        }
        return
      }
      finish(typeof data === 'string' ? data : undefined)
    }
    worker.onmessageerror = stop
    worker.onerror = event => { event.preventDefault(); stop() }
    signal?.addEventListener('abort', stop, { once: true })
    try {
      worker.postMessage({ path: enginePath(), flow, previous, ...(onFirst && { first: true }) })
    } catch {
      stop()
    }
  })
}

export async function preview(flow: string, previous?: string, signal?: AbortSignal, load = loadEngine, onFirst?: FirstFrame): Promise<Preview> {
  const format = formatOf(flow)
  if (previous && formatOf(previous) !== format) throw new Problem('같은 문법의 파일을 비교해 주세요.')
  signal?.throwIfAborted()
  let raw: string | undefined
  if (format === 'flow' && load === loadEngine && typeof Worker !== 'undefined' && typeof document !== 'undefined' && largeFlow(flow)) {
    // Only large branching diagrams benefit from two routing passes. Comparisons need the final diff.
    const decisions = /^[ \t]*(?:[^\s=]+[ \t]*=[ \t]*)?(?:decision|if|elif|while)[ \t]+/gm
    const first = onFirst && !previous && (flow.match(decisions)?.length ?? 0) > 40 ? onFirst : undefined
    raw = await workerPreview(flow, previous ?? '', signal, first)
    signal?.throwIfAborted()
  }
  if (raw === undefined) {
    const engine = await load()
    signal?.throwIfAborted()
    const render = format === 'flow' ? engine.preview : engine.render_source
    raw = render(flow, previous ?? '')
  }
  const result = JSON.parse(raw)
  if (result.error) throw new Problem(result.error, result.line, result.revision)
  return format === 'flow' ? result : checkExternal(format, result)
}

export async function editOriginal(flow: string, id: string, label: string, previous?: string) {
  const engine = await loadEngine()
  const updated = JSON.parse(engine.edit_source(flow, id, label))
  if (updated.error) throw new Problem(updated.error)
  return { flow: updated.flow as string, preview: await preview(updated.flow, previous) }
}

const position = /^(\s*position\s+(\S+)\s+)[+-]?\d+\s+[+-]?\d+(?=\s|#|\/\/|$)/

function root(lines: string[]) {
  const i = lines.findIndex(content)
  if (i >= 0 && indentHeader(lines[i])) {
    const body = lines.find((row, index) => index > i && content(row))
    const indent = body?.match(/^[ \t]+/)?.[0] ?? '    '
    return { indent, end: lines.findLastIndex(content) + 1, includes: (line: string) => line.match(/^[ \t]*/)?.[0] === indent }
  }
  return { indent: '    ', end: lines.findLastIndex(line => line.trimStart().startsWith('}')), includes: () => true }
}

export function autoLayout(flow: string, id?: string) {
  const lines = editorText(flow).split('\n')
  const scope = root(lines)
  return restoreText(flow, lines.flatMap(line => {
    const match = position.exec(line)
    if (!match || !scope.includes(line) || (id !== undefined && match[2] !== id)) return [line]
    const comment = line.replace(position, '').trim()
    return comment ? [scope.indent + comment] : []
  }).join('\n'))
}

type LabelTarget = { target: NodeData | EdgeData; edgeIndex?: number }
type LabelEdit = LabelTarget & { label: string }
type LabelField = LabelTarget & { name: string; readOnly: boolean }
const bindingName = ({ target, edgeIndex }: LabelTarget) => 'from' in target ? 'edge:' + edgeIndex : 'node:' + target.id

function bindingMap(bindings: Binding[]) {
  const map = new Map<string, Binding | undefined>()
  for (const binding of bindings) {
    const key = binding.kind + ':' + binding.id
    // A duplicate association is ambiguous. Never pick one by array order.
    map.set(key, map.has(key) ? undefined : binding)
  }
  return map
}

export function labelFields(flow: string, result: FlowPreview, node: NodeData): LabelField[] {
  const mapped = !!result.bindings || indentHeader(flow.split('\n').find(content) ?? '')
  const bindings = bindingMap(result.bindings ?? [])
  const field = (entry: LabelTarget) => {
    const name = bindingName(entry)
    const binding = bindings.get(name)
    const readOnly = mapped && (!binding || binding.label !== entry.target.label || binding.line !== entry.target.line)
    return { ...entry, name, readOnly }
  }
  const fields = [field({ target: node })]
  const { edges, kind } = result.diagram
  if (kind === 'mindmap' || kind === 'tree') return fields
  const counts = new Map<number, number>()
  if (!mapped) for (const edge of edges) counts.set(edge.line, (counts.get(edge.line) ?? 0) + 1)
  edges.forEach((target, edgeIndex) => {
    if (target.from !== node.id) return
    const edge = field({ target, edgeIndex })
    // Show implicit conditions for context. Omit automatic unlabeled links.
    if (target.label || (mapped ? !edge.readOnly : counts.get(target.line) === 1)) fields.push(edge)
  })
  return fields
}

// Preserve plain prose, but quote text that might create a command or alter
// the block, comments, IDs, message separators or link syntax when reparsed.
const reserved = new Set(('start end task decision if else elif while break continue goto io subprocess document database process ' +
  'change alert action recovery default ok error cancelled incomplete stage evidence unit ' +
  'direction theme dimension position style owner field source property shape require lane group').split(' '))

function quotedLabel(label: string, quoted: boolean) {
  const plain = /^[\p{L}\p{N}]+(?: [\p{L}\p{N}]+)*$/u.test(label)
  return quoted || !plain || reserved.has(label.split(' ', 1)[0]) ? JSON.stringify(label) : label
}

export function updateLabels(flow: string, edits: LabelEdit[], bindings?: Binding[]) {
  const lines = editorText(flow).split('\n')
  const mapped = bindings || indentHeader(lines.find(content) ?? '') ? bindingMap(bindings ?? []) : undefined
  const replacements: { line: number; start: number; end: number; text: string }[] = []
  for (const entry of edits) {
    const { target, label } = entry
    if (label === target.label) continue
    const text='id' in target && target.label.includes('\n') ? label.replaceAll('\n','') : label
    if (!label.trim() || Array.from(label).length > 200 || /^(?:\n)|\n$/.test(label) || /[\p{Cc}\p{Cs}\ufffe\uffff]/u.test(text)) {
      throw new Problem('이름은 제어문자 없이 1~200자로 입력하세요.')
    }
    if (mapped) {
      const field = mapped.get(bindingName(entry))
      if (!field) throw new Problem('자동으로 만든 문구는 원문에서 수정해 주세요.')
      const { line, start, end, quoted } = field
      const row = lines[line - 1]
      if (field.label !== target.label || line !== target.line || typeof quoted !== 'boolean' ||
          ![line, start, end].every(Number.isInteger) || row == null ||
          start < 0 || end < start || end > row.length) throw new Problem('문법이 변경되었습니다. 다시 선택해 주세요.')
      if (field.insert) {
        const branch = field.kind === 'edge' && row[start] === ':' &&
          ((field.insert === ' | ' && field.label === '예') ||
           (field.insert === ' ' && field.label === '아니오' && row.slice(0, start).trim() === 'else'))
        const endpoint = field.kind === 'node' && field.insert === ' ' &&
          ['start', 'end'].includes(field.label) && row.slice(0, start).endsWith(field.label)
        if (start !== end || !(branch || endpoint)) throw new Problem('문법이 변경되었습니다. 다시 선택해 주세요.')
        replacements.push({ line, start, end, text: field.insert + quotedLabel(label, false) })
        continue
      }
      if (start === end) throw new Problem('원문에 편집할 문구가 없습니다.')
      const original = row.slice(start, end)
      let previous = original
      if (quoted) {
        try { previous = JSON.parse(original) } catch { throw new Problem('큰따옴표 안의 문구를 확인하세요.') }
      }
      if (previous !== field.label) throw new Problem('문법이 변경되었습니다. 다시 선택해 주세요.')
      replacements.push({ line, start, end, text: quotedLabel(label, quoted) })
      continue
    }
    const line = lines[target.line - 1]
    if ('from' in target && !target.label) {
      const edge = /^(\s*([^\s#"]+?)\s*->\s*([^\s#"]+))(?=\s|#|$)/
      const parts = line?.match(edge)
      if (!parts || parts[2] !== target.from || parts[3] !== target.to) throw new Problem('연결 문법을 다시 확인하세요.')
      const message=/^\s+""(?=\s|#|$)/.exec(line.slice(parts[0].length))
      lines[target.line - 1] = parts[0]+' '+JSON.stringify(label)+line.slice(parts[0].length+(message?.[0].length??0))
      continue
    }
    const quoted = /"(?:\\.|[^"\\])*"/
    const original = line?.match(quoted)?.[0]
    if (!original || JSON.parse(original) !== target.label) {
      throw new Problem('문법이 변경되었습니다. 다시 선택해 주세요.')
    }
    lines[target.line - 1] = line.replace(quoted, () => JSON.stringify(label))
  }
  // Offsets are UTF-16 indices into the original line, including quotation
  // marks. Replace from the right so edits sharing a line cannot shift spans.
  replacements.sort((a, b) => b.line - a.line || b.start - a.start)
  for (let i = 0; i < replacements.length; i++) {
    const { line, start, end, text } = replacements[i]
    const next = replacements[i - 1]
    if (next?.line === line && next.start < end) throw new Problem('수정할 문구의 범위가 겹칩니다.')
    const row = lines[line - 1]
    lines[line - 1] = row.slice(0, start) + text + row.slice(end)
  }
  return restoreText(flow, lines.join('\n'))
}

// The SVG carries geometry from the Rust layout, including group bounds.
export function constrain(node: DOMStringMap, others: DOMStringMap[], x: number, y: number, sequence: boolean) {
  const bx = Number(node.baseX), by = Number(node.baseY)
  const axis = (value: number, base: number, min: number, max: number) => {
    const steps = Math.round((value - base) / 10)
    return base + 10 * Math.max(Math.ceil((min - base) / 10), Math.min(steps, Math.floor((max - base) / 10)))
  }
  const nx = axis(x, bx, Math.max(-50000, bx - 80, Number(node.minX)), Math.min(50000, bx + 80, Number(node.maxX)))
  const ny = sequence ? by : axis(y, by, Math.max(-50000, by - 50, Number(node.minY)), Math.min(50000, by + 50, Number(node.maxY)))
  if (![nx, ny].every(Number.isFinite) || Math.abs(nx) > 50000 || Math.abs(ny) > 50000) {
    return { blocked: '이 노드는 이동할 수 없습니다.' }
  }
  if (others.some(n => n.id !== node.id
    && Math.abs(nx - Number(n.x)) < Number(node.rx) + Number(n.rx) + 8
    && Math.abs(ny - Number(n.y)) < Number(node.ry) + Number(n.ry) + 8)) {
    return { blocked: '노드 사이에 8px 이상 간격을 두세요.' }
  }
  const limited = Math.abs(x - nx) > 5 || Math.abs(y - ny) > 5
  return { x: nx, y: ny, reset: nx === bx && ny === by, limited }
}

export function updateStyle(flow: string, node: NodeData, palette: string) {
  const original = node.properties?.['flow.style'] ?? ''
  if (palette === original) return flow
  const colors = palette.split(' ')
  if (palette && (colors.length !== 3 || !colors.every(c => /^#[\da-f]{6}$/i.test(c)))) {
    throw new Problem('배경·테두리·글자색을 각각 #RRGGBB로 지정하세요.')
  }
  const lines = editorText(flow).split('\n')
  const { end, indent, includes } = root(lines)
  const index = lines.findIndex(line => includes(line) && /^\s*style\s+([^\s"]+)\s*"/.exec(line)?.[1] === node.id)
  if (end < 0 || !!original !== (index >= 0)) throw new Problem('문법이 변경되었습니다. 다시 선택해 주세요.')
  if (index < 0) {
    lines.splice(end, 0, indent + 'style ' + node.id + ' "' + colors.join('" "') + '"')
  } else {
    // Match exactly three string literals, leaving spacing and trailing comments intact.
    const match = /^(\s*)style\s+[^\s"]+\s*(?:"(?:\\.|[^"\\])*"\s*){3}/.exec(lines[index])
    if (!match) throw new Problem('색상 문법을 확인하세요.')
    const comment = lines[index].slice(match[0].length)
    if (!palette) lines.splice(index, 1, ...(comment ? [match[1] + comment] : []))
    else {
      let i = 0
      lines[index] = match[0].replace(/"(?:\\.|[^"\\])*"/g, token => {
        const color = colors[i++]
        return JSON.parse(token).toLowerCase() === color.toLowerCase() ? token : JSON.stringify(color)
      }) + comment
    }
  }
  return restoreText(flow, lines.join('\n'))
}

// Settings the canvas writes for the author. A trailing comment stays with its line.
function setDirective(flow: string, pattern: RegExp, id: string | undefined, text: string) {
  const lines = editorText(flow).split('\n')
  const { end, indent, includes } = root(lines)
  const index = lines.findIndex(line => {
    const match = includes(line) && pattern.exec(line)
    return match && match[1] === id
  })
  if (index >= 0) {
    const [match] = pattern.exec(lines[index])!
    const comment = lines[index].slice(match.length).trim()
    const row = [text, comment].filter(Boolean).join(' ')
    lines.splice(index, 1, ...(row ? [indent + row] : []))
  } else if (text) {
    if (end < 0) throw new Problem('문법이 변경되었습니다. 다시 선택해 주세요.')
    lines.splice(end, 0, indent + text)
  }
  return restoreText(flow, lines.join('\n'))
}

export function updateIcon(flow: string, node: NodeData, icon: string) {
  if (icon === (node.properties?.['flow.icon'] ?? '')) return flow
  return setDirective(flow, /^\s*icon\s+([^\s"]+)\s*"(?:\\.|[^"\\])*"/, node.id, icon && 'icon ' + node.id + ' ' + JSON.stringify(icon))
}

// Conditions and BPMN events keep their shape. Clock-based bars have no room for a picture.
const eventKinds = ['start', 'end', 'event', 'timer', 'message', 'gateway', 'parallel', 'inclusive', 'complex']
export function takesIcon(kind: Kind, node: NodeData) {
  return kind !== 'timeline' && kind !== 'waterfall' && node.kind !== 'decision' && !(kind === 'bpmn' && eventKinds.includes(node.kind ?? ''))
}

export function setDimension(flow: string, isometric: boolean) {
  return setDirective(flow, /^\s*dimension\s+2(?:\.5)?d(?=\s|#|\/\/|$)/, undefined, isometric ? 'dimension 2.5d' : '')
}

export type IconSet = { label: string; icons: { name: string; label: string; svg: string }[] }
let iconSets: Promise<IconSet[]> | undefined
export function loadIcons() {
  return iconSets ??= exchange<IconSet[]>('icons', '').catch(error => {
    iconSets = undefined
    throw error
  })
}

export function moveNode(flow: string, id: string, x: number, y: number) {
  const clamp = (value: number) => Math.max(-50000, Math.min(50000, Math.round(value)))
  const lines = editorText(flow).split('\n')
  const { end, indent, includes } = root(lines)
  const coordinates = clamp(x) + ' ' + clamp(y)
  const index = lines.findIndex(line => includes(line) && position.exec(line)?.[2] === id)
  if (index >= 0) lines[index] = lines[index].replace(position, (_, prefix) => prefix + coordinates)
  else {
    if (end < 0) return flow
    lines.splice(end, 0, indent + 'position ' + id + ' ' + coordinates)
  }
  return restoreText(flow, lines.join('\n'))
}

export async function readFlow(file: File, preserve = false) {
  const ext = file.name.toLowerCase().match(/\.([a-z]+)$/)?.[1]
  if (!ext || !Object.hasOwn(extensions, ext) || file.size > 256 * 1024) {
    throw new Problem('256 KiB 이하의 Flow, Mermaid 또는 PlantUML 파일을 선택하세요.')
  }
  try {
    const raw = new TextDecoder('utf-8', { fatal: true, ignoreBOM: true }).decode(await file.arrayBuffer())
    return preserve || ext !== 'flow' ? raw : editorText(raw)
  } catch {
    throw new Problem('파일을 읽을 수 없습니다. UTF-8 형식으로 저장해 주세요.')
  }
}

export function download(title: string, ext: 'svg' | SourceExtension | 'drawio' | 'ir.json' | 'html' | 'drawio.svg' | 'png' | 'json' | 'flowproj', content: string | Blob) {
  const name = (title.replace(/[\\/:*?"<>|]/g, '_').slice(0, 80) || 'diagram') + '.' + ext
  const types: Record<string, string> = { json: 'application/json', html: 'text/html', svg: 'image/svg+xml', 'drawio.svg': 'image/svg+xml', drawio: 'application/xml', 'ir.json': 'application/json' }
  downloadFile(name,content instanceof Blob ? content : new Blob([content], { type: (types[ext] ?? 'text/plain') + ';charset=utf-8' }))
}

export function downloadFile(name: string, content: Blob) {
  const link = document.createElement('a')
  link.download = name.replace(/[\\/:*?"<>|]/g, '_')
  link.href = URL.createObjectURL(content)
  link.click()
  window.setTimeout(() => URL.revokeObjectURL(link.href), 3000)
}

export async function savePng(title: string, svg: string) {
  const image = new Image()
  const url = URL.createObjectURL(new Blob([svg], { type: 'image/svg+xml' }))
  try {
    image.src = url
    await image.decode()
    const canvas = document.createElement('canvas')
    const { naturalWidth: w, naturalHeight: h } = image
    if (!w || !h) throw new Problem('그림 크기를 확인하세요.')
    const scale = Math.min(2, 8192 / Math.max(w, h), Math.sqrt(16_000_000 / (w * h)))
    canvas.width = Math.max(1, Math.round(w * scale))
    canvas.height = Math.max(1, Math.round(h * scale))
    canvas.getContext('2d')!.drawImage(image, 0, 0, canvas.width, canvas.height)
    const png = await new Promise<Blob | null>(resolve => canvas.toBlob(resolve))
    if (!png) throw new Problem('PNG를 저장할 수 없습니다.')
    download(title, 'png', png)
  } finally { URL.revokeObjectURL(url) }
}
