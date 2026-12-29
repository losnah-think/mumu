import { useMemo, useRef, useState } from 'react'
import type { KeyboardEvent, RefObject } from 'react'
import { kinds } from './flow'

type EditorProps = {
  input: RefObject<HTMLTextAreaElement | null>
  value: string
  language: string
  change: (flow: string) => void
  errorLine?: number
}

const keywords = new Set([...Object.keys(kinds), ...`
  evidence observed measured illustrative stage active waiting failure success neutral workflow unit change alert action recovery
  start task end decision actor object io subprocess document database process table entity
  interface abstract enum person system external container component client service queue
  gateway server cache storage function input output layer conv pooling attention transformer
  rnn lstm gru linear loss activation block part port requirement constraint value testcase
  user script manual send receive rule event timer message parallel inclusive complex data
  annotation router switch firewall loadbalancer nas pc laptop ap cloud
  theme dimension icon group lane in field property owner shape as direction when position source
  require after up down left right elif continue goto
  flowchart graph TD LR RL TB BT subgraph classDef style linkStyle sequenceDiagram participant
  alt else opt loop par and break rect note activate deactivate autonumber classDiagram
  erDiagram stateDiagram gantt gitGraph timeline title section dateFormat pie journey
  startuml enduml startmindmap endmindmap startgantt endgantt if then endif while endwhile stop
  package component rectangle usecase boundary partition skinparam
`.trim().split(/\s+/)])
const syntax = /("(?:\\.|[^"\\])*"|\b\w+\b|-{1,3}>>?|[{}:|=])/g

function highlight(source: string) {
  return source.split(syntax).map((chunk, index) => {
    if (index % 2 === 0 || (/^\w/.test(chunk) && !keywords.has(chunk))) return chunk
    const type = chunk.startsWith('"') ? 'string' : /^[-{}:|=]/.test(chunk) ? 'sign' : 'keyword'
    return <span key={index} className={type}>{chunk}</span>
  })
}

export function Editor({ input, value, language, change, errorLine }: EditorProps) {
  const background = useRef<HTMLPreElement>(null)
  const gutter = useRef<HTMLPreElement>(null)
  const [active, setActive] = useState(0)
  // Keep very large pastes editable without creating hundreds of thousands of spans.
  const lines = useMemo(() => {
    if (value.length > 65000) return null
    const split = value.split('\n')
    return split.length > 4000 ? null : split.map(highlight)
  }, [value])
  function indent(event: KeyboardEvent<HTMLTextAreaElement>) {
    if (language !== 'Flow' || event.nativeEvent.isComposing || event.altKey || event.ctrlKey || event.metaKey) return
    const field = event.currentTarget
    const { selectionStart: start, selectionEnd: end } = field
    if (start !== end || !['Enter', 'Backspace'].includes(event.key)) return
    const prefix = value.slice(0, start)
    const current = prefix.slice(prefix.lastIndexOf('\n') + 1)
    const head = value.split('\n').find(row => row.trim() && !/^\s*(?:#|\/\/)/.test(row))
    const code = (line: string) => line.replace(/"(?:\\.|[^"\\])*"|#.*|\/\/.*/g, part => part.startsWith('"') ? part : '').trimEnd()
    if (!head || !code(head).endsWith(':')) return
    const unit = value.match(/^( +)(?!\s|#|\/\/)\S/m)?.[1] ?? '    '
    const spaces = current.match(/^ */)![0]
    let insert = ''
    if (event.key === 'Enter') {
      const next = code(current).endsWith(':') ? spaces + unit : spaces
      if (!next) return
      insert = '\n' + next
    } else {
      if (current !== spaces || spaces.length < unit.length) return
      field.setSelectionRange(start - unit.length, start)
    }
    event.preventDefault()
    // Retain the browser's undo stack when it supports native text commands.
    if (!document.execCommand(insert ? 'insertText' : 'delete', false, insert)) {
      field.setRangeText(insert, field.selectionStart, field.selectionEnd, 'end')
      change(field.value)
    }
  }
  function track() {
    const field = input.current!
    setActive(field.value.slice(0, field.selectionStart).split('\n').length)
  }
  function sync() {
    if (!lines) return
    const field = input.current!
    background.current!.scrollTop = gutter.current!.scrollTop = field.scrollTop
    background.current!.scrollLeft = field.scrollLeft
  }
  return <div className={lines ? 'editor' : 'editor plain'}>
    <pre aria-hidden="true" ref={gutter} className="gutter">{lines?.map((_, index) =>
      <span key={index} className={errorLine === index + 1 ? 'error' : active === index + 1 ? 'active' : ''}>{index + 1}</span>)}
    </pre>
    <pre aria-hidden="true" ref={background} className="source">{lines?.map((line, index) =>
      <span key={index} className={errorLine === index + 1 ? 'error' : active === index + 1 ? 'active' : ''}>{line}</span>)}
    </pre>
    <textarea ref={input} spellCheck={false} autoCapitalize="off" autoComplete="off" autoCorrect="off"
      wrap="off" value={value} aria-label={language + ' 문법'} aria-invalid={!!errorLine}
      onKeyDown={indent} onChange={event => change(event.target.value)} onScroll={sync} onSelect={track} onFocus={track} onBlur={() => setActive(0)} />
  </div>
}
