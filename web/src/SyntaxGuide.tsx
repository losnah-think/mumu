import { useEffect, useMemo, useRef, useState } from 'react'
import { ChevronDown, Copy, Download, FolderOpen, Plus } from 'lucide-react'
import { compileFormula, downloadFile, formatOf, preview, Problem, report } from './flow'
import purchase from '../../examples/easy/purchase.flow?raw'
import branch from '../../examples/formulas/simple.mumu?raw'
import purchaseFormula from '../../examples/formulas/purchase.mumu?raw'
import javascript from '../../examples/formulas/javascript.mumu?raw'
import './syntaxGuide.css'

const samples = {
  plain: `흐름 구매 결재
시작 구매 신청
구매팀 검토
종료 발주 완료`,
  branch,
  flow: purchase,
  formula: purchaseFormula,
  js: javascript,
}
const modes = { plain: '한글로 쓰기', branch: '승인과 반려', flow: 'Flow 조건문', formula: '수식으로 만들기', js: 'JavaScript' }
const exampleJson = '{"금액":80000}'
const docs = 'https://github.com/losnah-think/mumu/blob/main/docs/'
type Mode = keyof typeof samples
type Props = { startMode?: 'js' | 'formula'; onAdd: (flow: string, name: string) => Promise<void> }
type Output = { flow: string; title: string; svg: string } | { error: string }

type Fields = Record<string, string | number | boolean>

function InputFields({ defaults, raw, change }: { defaults: Fields; raw: string; change: (text: string) => void }) {
  let values: Fields
  try { values = JSON.parse(raw) } catch { return null }
  if (!values || typeof values !== 'object' || Array.isArray(values)) return null
  if (Object.values(values).some(value => typeof value === 'object')) return null
  function update(name: string, value: string | boolean | number | undefined) {
    change(JSON.stringify({ ...values, [name]: value }))
  }
  return <div className="guide-fields">{Object.entries(defaults).map(([key, initial]) => {
    const current = Object.hasOwn(values, key) ? values[key] : undefined
    return <label key={key}>{key}
      {typeof initial === 'boolean' ?
        <select value={String(current ?? '')} onChange={e => update(key, e.target.value === '' ? undefined : e.target.value === 'true')}>
          <option value="">기본값 ({String(initial)})</option><option>true</option><option>false</option>
        </select> :
        <input type={typeof initial === 'number' ? 'number' : 'text'} step={typeof initial === 'number' ? 'any' : undefined}
          autoComplete="off" placeholder={String(initial)} value={String(current ?? '')} onChange={e => {
            const field = e.currentTarget
            update(key, field.value === '' ? undefined : typeof initial === 'number' ? field.valueAsNumber : field.value)
          }}/>}
    </label>
  })}</div>
}

function Reference({ mode }: { mode: Mode }) {
  return <details key={mode}>
    <summary>{mode === 'js' ? '객체 작성법과 예시' : mode === 'formula' ? '함수와 연산자 사용법' : '문법과 자주 나는 오류'}<ChevronDown /></summary>
    {mode === 'js' ? <ul>
      <li><code>title</code>은 제목이고 <code>steps</code>는 단계 목록입니다. <code>start</code>와 <code>task</code>는 다음 단계로 이어지고 <code>end</code>에서 끝납니다.</li>
      <li><code>decision</code>의 <code>branches</code>에 조건과 목적지 ID를 짝지어 쓰세요. <code>next: '검토'</code>는 ID가 ‘검토’인 단계로 돌아갑니다.</li>
      <li><code>inputs</code>는 바꿀 값, <code>vars</code>는 계산할 값입니다. <code>{'${요청자}'}</code>에 이름을 넣고, <code>{'=IF(금액>=1000000,"팀장","담당자")'}</code>로 문구를 정합니다.</li>
      <li>JSON도 열 수 있습니다. 문구와 목적지 ID는 따옴표로 감싸세요. JavaScript 함수나 스크립트는 실행하지 않습니다.</li>
    </ul> : mode === 'formula' ? <ul>
      <li><code>=흐름("구매 결재")</code>로 제목을 정하세요. <code>=시작("신청")</code>, <code>=단계("검토")</code>, <code>=종료("처리 완료")</code>는 순서대로 연결됩니다.</li>
      <li><code>=입력("금액",1200000)</code>은 기본값입니다. 금액 칸에 80000을 적거나 JSON에 <code>{exampleJson}</code>을 넣으면 금액만 8만 원으로 바뀝니다.</li>
      <li><code>=변수("합계",SUM(금액,세금))</code>은 미리 선언한 두 값을 더합니다. <code>MIN</code>과 <code>MAX</code>는 최솟값과 최댓값을 구합니다.</li>
      <li><code>IF(금액&gt;=1000000,"팀장 검토","담당자 검토")</code>는 조건에 따라 한 문구를 선택합니다. 조건은 <code>AND</code>, <code>OR</code>, <code>NOT</code>으로 조합합니다.</li>
      <li><code>=분기("승인 여부","승인","발주","반려","보완")</code>은 두 경로를 모두 그립니다. 조건 뒤에 목적지 ID를 쓰고 해당 ID의 단계나 종료점을 만드세요.</li>
      <li><code>=단계("보완","사유 확인","검토")</code>는 ID가 ‘보완’인 상자에 ‘사유 확인’을 표시하고 ‘검토’로 돌아갑니다.</li>
      <li><code>CONCAT(요청자," 구매 요청")</code>과 <code>요청자 &amp; " 구매 요청"</code>은 문구를 잇습니다. 계산에는 <code>+ - * /</code>, 비교에는 <code>{'= <> > >= < <='}</code>를 쓰세요.</li>
      <li>한 줄에 수식 하나를 쓰세요. 문구는 큰따옴표로 감싸고, 변수는 따옴표 없이 씁니다. 외부 입력의 키는 <code>입력</code>에서 정한 이름과 맞추세요.</li>
    </ul> : mode === 'flow' ? <ul>
      <li><code>flow 구매 승인:</code> 아래에서 <code>start</code>로 시작하고 <code>end</code>로 끝냅니다. 같은 깊이는 같은 수의 공백으로 맞추세요.</li>
      <li><code>if 승인 여부 | 승인:</code>은 마름모와 승인선을 만듭니다. <code>else 반려:</code>는 같은 깊이에 두고 각 경로의 업무는 네 칸 더 들여쓰세요.</li>
      <li><code>요청 = start 구매 요청</code>에서 정한 ID로 <code>goto 요청</code>이 돌아갑니다. <code>while 보완 필요?:</code> 아래에 들여쓴 일은 조건을 다시 확인할 때까지 반복합니다.</li>
    </ul> : <ul>
      <li><code>흐름 구매 결재</code>로 제목을 정하고 다음 줄에 <code>시작 구매 신청</code>을 적으세요.</li>
      <li><code>단계 구매팀 검토</code>에서 ‘단계’는 생략해도 됩니다. 마지막은 <code>종료 발주 완료</code>로 적으세요.</li>
      <li><code>검토 = 구매팀 검토</code>처럼 왼쪽에는 ID를, 오른쪽에는 표시할 업무명을 적으세요.</li>
      <li><code>승인 여부? 승인 → 발주 | 반려 → 보완</code>은 두 조건을 세로줄로 나눕니다. 화살표 뒤에 해당 단계의 ID를 쓰세요. <code>→</code> 대신 <code>-&gt;</code>도 쓸 수 있습니다.</li>
      <li><code>보완 = 사유 확인 → 검토</code>는 반려 사유를 확인하고 검토 단계로 돌아갑니다. <code>=</code> 양옆에 공백을 넣으세요.</li>
    </ul>}
  </details>
}

export default function SyntaxGuide({ startMode, onAdd }: Props) {
  const [mode, setMode] = useState<Mode>(startMode ?? 'plain')
  const [inputs, setInputs] = useState(samples)
  const [overrides, setOverrides] = useState({ formula: '{}', js: '{}' })
  const [fields, setFields] = useState<{ source: string; defaults: Fields }>()
  const file = useRef<HTMLInputElement>(null)
  const [picture, setPicture] = useState(true)
  const [adding, setAdding] = useState(false)
  const [notice, setNotice] = useState('')
  const source = inputs[mode]
  const formula = mode === 'formula' || mode === 'js'
  const variables = formula ? overrides[mode] : '{}'
  function setVariables(value: string) {
    setOverrides(previous => ({ ...previous, [mode]: value }))
    setNotice('')
  }
  const showPicture = mode === 'flow' || picture
  const request = useMemo(() => ({ mode, source, variables }), [mode, source, variables])
  const [result, setResult] = useState<{ request: typeof request; output: Output }>()
  // An older conversion must not be applicable while a later one is pending.
  const output = result?.request === request ? result.output : undefined
  const valid = output && 'flow' in output ? output : undefined

  useEffect(() => {
    const controller = new AbortController()
    const { signal } = controller
    const timer = setTimeout(async () => {
      try {
        const { mode, source, variables } = request
        const compiled = mode === 'flow' ? { flow: source, inputs: {} } : await compileFormula(source, variables)
        if (signal.aborted) return
        if ('error' in compiled) throw new Problem(compiled.error)
        if (formula) setFields({ source, defaults: compiled.inputs })
        if (formatOf(compiled.flow) !== 'flow') throw new Problem('첫 줄에 flow와 제목을 쓰고 콜론으로 끝내세요.')
        const diagram = await preview(compiled.flow, undefined, signal)
        if (signal.aborted) return
        if (!diagram.diagram) throw new Problem('Flow 문법을 확인하세요.')
        setResult({ request, output: { flow: compiled.flow, title: diagram.diagram.title, svg: diagram.svg } })
      } catch (e) {
        const error = report(e)
        if (!signal.aborted) setResult({ request, output: { error: (error.line ? error.line + '행 · ' : '') + error.message } })
      }
    }, 180)
    return () => { controller.abort(); clearTimeout(timer) }
  }, [request])

  async function copy(text: string, id: string) {
    try {
      await navigator.clipboard.writeText(text)
      setNotice('클립보드에 복사했습니다.')
    } catch {
      const field = document.getElementById(id) as HTMLTextAreaElement | null
      field?.focus()
      field?.select()
      setNotice('선택된 내용을 직접 복사해 주세요.')
    }
  }

  function saveTemplate() {
    // A custom template can interpolate private overrides into its title.
    const title = variables === '{}' || source === samples[mode] ? valid?.title : undefined
    const name = (title ?? 'MUMU').slice(0, 80) + '.mumu'
    downloadFile(name, new Blob([source], { type: 'text/plain;charset=utf-8' }))
    setNotice('원문을 .mumu 파일로 내려받습니다. 외부 입력은 포함하지 않습니다.')
  }

  async function openTemplate(selected: File) {
    if (selected.size > 256 * 1024) { setNotice('256 KiB 이하의 .mumu 파일을 선택하세요.'); return }
    try {
      const text = new TextDecoder('utf-8', { fatal: true }).decode(await selected.arrayBuffer())
      const first = text.split(/\r?\n/).map(line => line.trim()).find(line => line && !line.startsWith('//') && !line.startsWith('#'))
      const tab = first?.startsWith('{') || first?.startsWith('/*') ? 'js' : 'formula'
      if ((inputs[tab] !== samples[tab] || overrides[tab] !== '{}') && !window.confirm(modes[tab] + ' 탭의 원문을 파일 내용으로 바꾸고 외부 입력을 기본값으로 돌릴까요?')) return
      setInputs(previous => ({ ...previous, [tab]: text }))
      setMode(tab)
      setOverrides(previous => ({ ...previous, [tab]: '{}' }))
      setNotice('원문을 열었습니다. 외부 입력은 기본값입니다.')
    } catch { setNotice('UTF-8 형식의 .mumu 파일을 확인하세요.') }
  }

  async function add() {
    if (!valid || adding) return
    setAdding(true)
    try { await onAdd(valid.flow, valid.title) }
    catch (e) { setNotice(report(e).message) }
    finally { setAdding(false) }
  }

  return <div className="syntax-guide">
    <div className="guide-modes" role="group" aria-label="작성 방식">
      {(Object.keys(modes) as Mode[]).map(key => <button key={key} aria-pressed={key === mode} disabled={adding}
        onClick={() => { setMode(key); setPicture(true); setNotice('') }}>{modes[key]}</button>)}
    </div>
    <p>{mode === 'js' ? 'JavaScript 객체처럼 한 단계씩 적으세요. 금액을 8만 원으로 바꾸면 검토자가 달라집니다. 객체는 데이터로만 읽습니다.'
      : formula ? '금액이 100만 원 이상이면 팀장이 검토합니다. 외부 입력을 8만 원으로 바꿔 검토자가 달라지는지 확인하세요.'
      : mode === 'branch' ? '승인되면 발주하고, 반려되면 사유를 확인한 뒤 다시 검토합니다. 화살표 뒤에는 돌아갈 단계의 ID를 쓰세요.'
      : mode === 'flow' ? '승인은 발주로 이어지고 반려는 구매 요청으로 돌아갑니다. goto 요청을 goto 검토로 바꾸면 복귀 지점이 달라집니다.'
      : '한 줄에 한 단계씩 씁니다. 구매팀 검토 다음 줄에 예산 확인을 추가해 보세요.'}</p>
    <div className="guide-grid">
      <div>
        <div className="row">
          <label htmlFor="guide-input">{mode === 'js' ? 'JavaScript 원문' : formula ? '수식 원문' : mode === 'flow' ? 'Flow 문법' : '한글 원문'}</label>
          <div>
            <button className="link" disabled={!source} onClick={() => void copy(source, 'guide-input')}><Copy/>{mode === 'formula' ? '수식 복사' : '원문 복사'}</button>
            {mode !== 'flow' && <>
              <input ref={file} type="file" hidden accept=".mumu" onChange={e => {
                const selected = e.currentTarget.files?.[0]
                if (selected) void openTemplate(selected)
                e.currentTarget.value = ''
              }}/>
              <button className="link" disabled={adding} onClick={() => file.current?.click()}><FolderOpen/>열기</button>
            </>}
            {mode !== 'flow' && <button className="link" disabled={!source.trim()} onClick={saveTemplate}><Download/>.mumu 저장</button>}
          </div>
        </div>
        <textarea id="guide-input" spellCheck={false} autoCapitalize="off" autoComplete="off" autoCorrect="off" rows={mode === 'js' ? 12 : formula ? 9 : 8}
          value={source} disabled={adding} onChange={e => {setInputs({...inputs, [mode]: e.target.value}); setNotice('')}} />
        {formula && <>
          <div className="row">
            <strong>외부 입력 · 비우면 기본값</strong>
            {source === samples[mode] && (variables === '{}' || variables === exampleJson) && <button className="link" disabled={adding}
              onClick={() => setVariables(variables === '{}' ? exampleJson : '{}')}>{variables === '{}' ? '8만 원으로 시험' : '기본값으로 복원'}</button>}
          </div>
          {fields?.source === source && <InputFields defaults={fields.defaults} raw={variables} change={setVariables}/>}
          <details>
            <summary>JSON으로 입력<ChevronDown/></summary>
            <textarea id="guide-values" aria-label="외부 입력 (JSON)" spellCheck={false} autoComplete="off" autoCapitalize="off" autoCorrect="off" rows={2} disabled={adding}
              value={variables} onChange={e => setVariables(e.target.value)} />
          </details>
        </>}
      </div>
      <div>
        <div className="row">
          <strong>{showPicture ? '그림 미리보기' : '생성된 .flow'}</strong>
          {mode !== 'flow' && <div>
            {!picture && valid && <button className="link" onClick={() => void copy(valid.flow, 'guide-result')}><Copy/>.flow 복사</button>}
            <button className="link" onClick={() => setPicture(!picture)}>{picture ? '문법 보기' : '그림 보기'}</button>
          </div>}
        </div>
        {valid ? showPicture
          ? <img alt={valid.title + ' 다이어그램 미리보기'} src={'data:image/svg+xml;charset=utf-8,' + encodeURIComponent(valid.svg)} />
          : <textarea aria-label="생성된 .flow" id="guide-result" readOnly rows={formula ? 13 : 8} value={valid.flow} spellCheck={false}/>
          : <p role="status" className={output ? 'error' : ''}>{output && 'error' in output ? output.error : '문법 확인 중…'}</p>}
      </div>
    </div>
    <Reference mode={mode} />
    <div className="row guide-links">
      <a href={docs + 'easy-flow.md'} target="_blank" rel="noopener noreferrer">쉬운 문법</a>
      <a href={docs + 'formulas.md'} target="_blank" rel="noopener noreferrer">수식 설명서</a>
      <a href={docs + 'javascript.md'} target="_blank" rel="noopener noreferrer">JavaScript 작성법</a>
      <a href={docs + 'language.md'} target="_blank" rel="noopener noreferrer">전체 문법</a>
    </div>
    <div className="row guide-apply">
      <small role="status">{notice || '이 브라우저에서만 계산합니다. 새 페이지에는 .flow만 추가됩니다. 이 창을 닫으면 입력한 원문은 지워집니다.'}</small>
      <button className="primary" disabled={!valid || adding} onClick={() => void add()}><Plus/>새 페이지에 적용</button>
    </div>
  </div>
}
