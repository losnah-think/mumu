import { useEffect, useRef, useState } from 'react'
import { ArrowLeft, CircleCheck, LoaderCircle, Monitor, Plus, Sparkles, TriangleAlert } from 'lucide-react'
import { formatOf, preview, report } from './flow'
import { generateFlow, listModels, newConnection, providers, type Provider } from './localApi'
import './localAI.css'

const presets = [
  { name: 'MUMU', base: 'http://127.0.0.1:11435/v1' },
  { name: 'Ollama', base: providers.local.base },
  { name: 'LM Studio', base: 'http://127.0.0.1:1234/v1' },
]
const sample = '구매 신청이 들어오면 재고를 확인한다. 수량이 충분하면 재고를 확보하고 카드 결제를 진행한다. 승인되면 주문을 생성하고 출고한다. 결제 실패 시 확보한 재고를 돌려놓고 주문을 취소한다. 재고가 부족한 경우 품절을 안내하고 종료한다.'

type Draft = { name: string; warnings: string[] }
type Props = { onAdd: (flow: string, name: string) => Promise<void> }

export default function LocalAI({ onAdd }: Props) {
  const [connection, setConnection] = useState(() => newConnection('local'))
  const { provider, base, key } = connection
  const local = provider === 'local'
  const service = providers[provider]
  const [ids, setIds] = useState<string[]>([])
  const [model, setModel] = useState('')
  const [prompt, setPrompt] = useState('')
  const [task, setTask] = useState<'models' | 'generate' | 'add'>()
  const [error, setError] = useState('')
  const [source, setSource] = useState<string>()
  const [draft, setDraft] = useState<Draft>()
  const controller = useRef<AbortController | null>(null)

  useEffect(() => () => controller.current?.abort(), [])
  useEffect(() => {
    if (source === undefined) return
    const check = new AbortController()
    const timer = setTimeout(async () => {
      if (formatOf(source) !== 'flow') return setError('설명과 코드 블록을 지우고 .flow 문법만 남겨 주세요.')
      try {
        const result = await preview(source, undefined, check.signal)
        if (check.signal.aborted || !result.diagram) return
        setDraft({ name: result.diagram.title, warnings: result.warnings.map(w => w.message) })
      } catch (e) {
        const problem = report(e)
        if (!check.signal.aborted) setError((problem.line ? problem.line + '행 · ' : '') + problem.message)
      }
    }, 180)
    return () => { check.abort(); clearTimeout(timer) }
  }, [source])

  function changeProvider(next: Provider, url?: string) {
    if (provider === next && (url === undefined || url === base)) return
    const fresh = newConnection(next)
    if (url !== undefined && next === 'local') fresh.base = url
    setConnection(fresh)
    if (provider !== next) setPrompt('')
    setIds([])
    setModel('')
    setError('')
  }

  async function run(action: 'models' | 'generate' | 'add') {
    if (controller.current) return
    const current = new AbortController()
    controller.current = current
    const { signal } = current
    const api = { ...connection, confirm: (message: string) => window.confirm(message) }
    setError('')
    setTask(action)
    try {
      if (action === 'models') {
        const models = await listModels(api, signal)
        signal.throwIfAborted()
        setIds(models)
        setModel(models.includes(model) ? model : models[0])
      } else if (action === 'generate') {
        const flow = await generateFlow(api, model, prompt, signal)
        signal.throwIfAborted()
        setSource(flow)
      } else if (source && draft) {
        await onAdd(source, draft.name)
      }
    } catch (e) {
      if (!signal.aborted && !(e instanceof DOMException && e.name === 'AbortError')) setError(report(e).message)
    } finally {
      controller.current = null
      setTask(undefined)
    }
  }

  const busy = !!task
  const canConnect = !busy && (local ? !!base.trim() : !!key.trim() && window.isSecureContext)
  return <section className="local-ai" aria-label="AI 모델 연결">
    {source === undefined ? <>
      <div className="bench-tabs" role="group" aria-label="API 선택">
        {(Object.keys(providers) as Provider[]).map(id => <button key={id} disabled={busy}
          aria-pressed={provider === id} onClick={() => changeProvider(id)}>{providers[id].name}</button>)}
      </div>
      {local ? <>
      <div className="local-note"><Monitor aria-hidden="true"/><p>이 기기의 OpenAI 호환 API에 직접 연결합니다. 현재 문서는 보내지 않으며 창을 닫으면 입력값을 지웁니다.</p></div>
      <div>
        <div className="row">
          <label htmlFor="local-base">API 주소</label>
          <div>{presets.map(p => <button key={p.name} disabled={busy} className="link"
            aria-pressed={base === p.base} onClick={() => changeProvider('local', p.base)}>{p.name}</button>)}</div>
        </div>
        <input id="local-base" type="url" autoComplete="off" spellCheck={false} value={base}
          disabled={busy} onChange={e => changeProvider('local', e.target.value)} />
      </div>
      </> : <div className="local-note external"><TriangleAlert aria-hidden="true"/><div>
        <strong>{service.name} · {service.base}</strong>
        <p>모델 조회 시 API 키를, 생성 시 키와 모델 ID, 요청 및 문법 안내를 직접 보냅니다. 현재 문서는 전송하지 않습니다. 처리·보관은 제공사 정책에 따르며 API 요금이 발생할 수 있습니다.</p>
        <p>브라우저 확장 프로그램 등에 키가 노출될 수 있습니다. 사용 한도를 설정한 별도 키를 쓰세요. API를 바꾸거나 창을 닫으면 입력값을 지웁니다.</p>
        {!window.isSecureContext && <p className="error">외부 API는 HTTPS 또는 localhost 환경에서만 사용할 수 있습니다.</p>}
      </div></div>}
      <div className="local-fields">
        <label>모델 ID<input autoComplete="off" list="local-models" spellCheck={false} maxLength={256} disabled={busy}
          value={model} placeholder="직접 입력하거나 모델 조회" onChange={e => setModel(e.target.value)} /></label>
        <datalist id="local-models">{ids.map(id => <option key={id} value={id} />)}</datalist>
        <label>API 키 {local && <small>(선택)</small>}<input type="password" autoComplete="off" maxLength={2048}
          disabled={busy || (!local && !window.isSecureContext)} value={key} onChange={e => setConnection({ ...connection, key: e.target.value })}
          placeholder={local ? '인증이 필요한 경우' : service.name + ' API 키'} /></label>
      </div>
      <div className="row local-model-row">
        <button className="secondary" disabled={!canConnect} onClick={() => void run('models')}>
          {task === 'models' && <LoaderCircle className="spinner" />}모델 조회
        </button>
        <small role="status">{ids.length ? '모델 ' + ids.length + '개 · ID 입력란에서 선택하세요.' : local ? 'CORS 허용 출처 · ' + location.origin : '대화형 모델 ID를 선택하세요.'}</small>
      </div>
      <div>
        <div className="row">
          <label htmlFor="local-prompt">어떤 흐름을 그릴까요?</label>
          <button className="link" disabled={busy} onClick={() => setPrompt(sample)}>주문 예제</button>
        </div>
        <textarea id="local-prompt" spellCheck={false} rows={4} value={prompt} disabled={busy} autoComplete="off" maxLength={8000}
          placeholder="업무 단계와 조건별 결과를 입력하세요." onChange={e => setPrompt(e.target.value)} />
      </div>
      {local && <small>초안 생성 시 요청과 문법 안내를 보냅니다. 로컬 모델의 기록 및 외부 전송 설정은 직접 확인하세요.</small>}
      <div className="row local-actions">
        {busy && <button onClick={() => controller.current?.abort()}>요청 취소</button>}
        <button className="primary" disabled={!canConnect || !model.trim() || !prompt.trim()} onClick={() => void run('generate')}>
          {task === 'generate' ? <><LoaderCircle className="spinner" />생성 중</> : <><Sparkles />초안 생성</>}
        </button>
      </div>
    </> : <>
      <label>생성된 Flow 문법
        <textarea className="local-source" rows={13} value={source} disabled={busy} spellCheck={false} autoComplete="off"
          onChange={e => { setSource(e.target.value); setDraft(undefined); setError('') }} />
      </label>
      <div role="status">
        {draft ? <>
          <span className="local-valid"><CircleCheck />문법 정상 · 검토 항목 {draft.warnings.length}개</span>
          {draft.warnings.map((message, i) => <p key={i}>{message}</p>)}
        </> : !error && '문법 확인 중'}
      </div>
      <small>추가하기 전에 조건과 종료 경로를 확인하세요. 기존 페이지는 그대로 유지됩니다.</small>
      <div className="row local-actions">
        <button disabled={busy} onClick={() => { setSource(undefined); setDraft(undefined); setError('') }}><ArrowLeft/>요청 편집</button>
        <button className="primary" disabled={busy || !draft} onClick={() => void run('add')}><Plus/>새 페이지로 추가</button>
      </div>
    </>}
    {error && <p className="error" role="alert">{error}</p>}
  </section>
}
