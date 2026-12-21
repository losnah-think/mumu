import { useEffect, useLayoutEffect, useRef, useState } from 'react'
import { isExternal, preview, report } from './flow'
import './landing.css'

const repo = 'https://github.com/losnah-think/mumu'
const docs = repo + '/blob/main/docs/'
const install = 'cargo install --locked --git https://github.com/losnah-think/mumu --bin mumu'
const agents = [
  { name: 'Claude Code', command: 'claude mcp add mumu -- mumu mcp' },
  { name: 'Codex', command: 'codex mcp add mumu -- mumu mcp' },
  { name: '설정 파일', command: '{ "mcpServers": { "mumu": { "command": "mumu", "args": ["mcp"] } } }' },
]

const inventory = `flow 주문 처리:
    접수 = start 주문 접수
    if 재고 충분? | 예:
        확보 = 재고 확보
        출고 = end 출고
    else 아니오:
        품절 = end 품절 안내`
const paid = `flow 주문 처리:
    접수 = start 주문 접수
    if 재고 충분? | 예:
        확보 = 재고 확보
        if 결제 승인? | 승인:
            생성 = 주문 생성
            출고 = end 출고
        else 거절:
            반환 = 재고 반환
            취소 = end 주문 취소
    else 아니오:
        품절 = end 품절 안내`
const stages = [
  { who: '에이전트', act: 'write_flow', note: '주문 접수와 출고 단계 구현', flow: 'flow 주문 처리:\n    접수 = start 주문 접수\n    출고 = end 출고' },
  { who: '에이전트', act: 'write_flow', note: '재고 확인 분기 추가', flow: inventory },
  { who: '에이전트', act: 'write_flow', note: '결제 승인과 거절 경로 추가', flow: paid },
  { who: '사람', act: '', note: '캔버스에서 ‘출고’를 ‘당일 출고’로 수정, 파일 7행 저장', flow: paid.replace('end 출고', 'end 당일 출고') },
]
const stagedFlows = stages.map(stage => stage.flow)

const exchange = `sequence 코드와 그림:
    에이전트 -> 파일: write_flow로 저장
    파일 -> 편집기: 바뀐 단계를 다시 그림
    사람 -> 편집기: 단계 이름 수정
    편집기 -> 파일: 문법 확인 후 저장
    파일 -> 에이전트: read_flow의 changes`
const exchangeFlows = [exchange]

const shipping = (target: string) => `flow "결제와 출고" {
    start 결제 "결제 승인"
    task 생성 "주문 생성"
    task 출고 "상품 출고"
    end 완료 "완료"

    결제 -> ${target}
    생성 -> 출고
    출고 -> 완료
    require 출고 after 생성
}`
const routes = [
  { name: '결제 → 주문 생성', flow: shipping('생성') },
  { name: '결제 → 바로 출고', flow: shipping('출고') },
]
const routeFlows = routes.map(route => route.flow)

const tools = [
  ['get_canvas', '읽기', '작업 폴더의 다이어그램 목록, 편집기 연결 여부, 사람이 보고 있는 파일과 선택한 단계'],
  ['read_flow', '읽기', '원문, 단계와 연결, 검토 경고, 마지막으로 읽은 뒤 바뀐 내용'],
  ['audit_flow', '읽기', '분기, 종료 경로, 배치를 점검한 품질 검사 결과'],
  ['write_flow', '쓰기', '문법을 검사한 뒤 파일을 저장하고 편집기에 표시'],
  ['open_canvas', '실행', '기본 브라우저에서 편집기 열기'],
]

type Frame = { svg: string; changes: string[]; warnings: { message: string; line: number }[]; labels: Map<string, string> }

// Every figure on this page is drawn by the bundled engine, not a stored image.
function useFrames(flows: string[], compare = false) {
  const [frames, setFrames] = useState<Frame[]>()
  const [problem, setProblem] = useState('')
  const [attempt, setAttempt] = useState(0)
  useEffect(() => {
    let active = true
    setProblem('')
    void (async () => {
      try {
        const drawn: Frame[] = []
        for (const [i, flow] of flows.entries()) {
          const data = await preview(flow, compare && i ? flows[i - 1] : undefined)
          if (isExternal(data)) throw new Error()
          drawn.push({ svg: data.svg, changes: data.changes, warnings: data.warnings, labels: new Map(data.diagram.nodes.map(n => [n.id, n.label])) })
        }
        if (active) setFrames(drawn)
      } catch (e) {
        if (active) setProblem(report(e).message)
      }
    })()
    return () => { active = false }
  }, [flows, compare, attempt])
  return { frames, problem, retry: () => setAttempt(n => n + 1) }
}

function Drawing({ frame, problem, retry, label, fresh, scrolls }: { frame?: Frame; problem: string; retry: () => void; label: string; fresh?: string[]; scrolls?: boolean }) {
  const box = useRef<HTMLDivElement>(null)
  useLayoutEffect(() => {
    for (const node of box.current?.querySelectorAll<SVGGElement>('g[data-id]') ?? []) {
      node.classList.toggle('fresh', !!fresh?.includes(node.dataset.id!))
    }
  }, [frame, fresh])
  if (problem) return <div className="drawing state" role="alert">
    <p>그림 표시 안 됨 · {problem}</p>
    <button className="quiet" onClick={retry}>다시 그리기</button>
  </div>
  if (!frame) return <div className="drawing state" role="status">엔진을 불러와 그리는 중</div>
  return <div className="drawing" ref={box} role="img" aria-label={label} tabIndex={scrolls ? 0 : undefined} dangerouslySetInnerHTML={{ __html: frame.svg }} />
}

function Source({ text, previous }: { text: string; previous?: string }) {
  const before = new Set(previous?.split('\n'))
  return <pre className="source" tabIndex={0} aria-label="Flow 원문"><code>
    {text.split('\n').map((line, i) => <span key={i} className={previous !== undefined && !before.has(line) ? 'added' : undefined}>
      <i aria-hidden="true">{i + 1}</i>{line + '\n'}
    </span>)}
  </code></pre>
}

function Copy({ text, label }: { text: string; label: string }) {
  const [state, setState] = useState<'' | 'done' | 'failed'>('')
  useEffect(() => {
    if (!state) return
    const timer = setTimeout(() => setState(''), 2400)
    return () => clearTimeout(timer)
  }, [state])
  return <div className="command">
    <code>{text}</code>
    <button className="quiet" aria-label={label + ' 복사'} onClick={() => {
      navigator.clipboard.writeText(text).then(() => setState('done'), () => setState('failed'))
    }}>복사</button>
    <span role="status" data-state={state}>{state === 'done' ? '복사됨' : state && '복사 안 됨 · 명령을 직접 선택해 복사'}</span>
  </div>
}

const still = () => matchMedia('(prefers-reduced-motion: reduce)').matches

function Demo() {
  const { frames, problem, retry } = useFrames(stagedFlows, true)
  const last = stages.length - 1
  const [index, setIndex] = useState(() => still() ? last : 0)
  const [playing, setPlaying] = useState(() => !still())
  const stage = stages[index]
  const frame = frames?.[index]
  const previous = frames?.[index - 1]
  const fresh = frame && previous ? [...frame.labels].filter(([id, label]) => previous.labels.get(id) !== label).map(([id]) => id) : undefined
  const changes = frame?.changes.filter(text => text.startsWith('노드')) ?? []

  useEffect(() => {
    if (!playing || !frames) return
    if (index === last) return setPlaying(false)
    const timer = setTimeout(() => setIndex(index + 1), 2800)
    return () => clearTimeout(timer)
  }, [playing, frames, index, last])

  return <figure className="window" aria-label="에이전트가 그리고 사람이 고치는 과정 시연">
    <div className="bar">
      <span className="file">docs/order.flow</span>
      <span>시연 재생</span>
    </div>
    <p className="activity" aria-live="polite"><b>{stage.who}</b>{stage.act && <code>{stage.act}</code>}{stage.note}</p>
    <div className="panes">
      <Drawing frame={frame} problem={problem} retry={retry} fresh={fresh} label={stage.note + ' 뒤의 주문 처리 흐름도'} />
      <div className="pane">
        <Source text={stage.flow} previous={stages[index - 1]?.flow} />
        <div className="changes">
          <strong>{index === last ? '에이전트가 read_flow로 읽는 변경' : '편집기에 표시되는 변경 사항'}</strong>
          {changes.length ? <ul>{changes.map(text => <li key={text}>{text}</li>)}</ul> : <p>{index ? '변경 없음' : '첫 저장 · 비교할 이전 내용 없음'}</p>}
        </div>
      </div>
    </div>
    <figcaption>
      <button className="quiet" onClick={() => {
        if (index === last && !playing) setIndex(0)
        setPlaying(!playing)
      }}>{playing ? '일시정지' : index === last ? '처음부터 재생' : '재생'}</button>
      <ol>
        {stages.map((item, i) => <li key={i}>
          <button aria-current={i === index ? 'step' : undefined} aria-label={i + 1 + '단계 · ' + item.note}
            onClick={() => { setPlaying(false); setIndex(i) }}>{i + 1}</button>
        </li>)}
      </ol>
      <span>원문과 그림은 이 페이지에 포함된 MUMU 엔진이 지금 그린 결과입니다.</span>
    </figcaption>
  </figure>
}

function Check() {
  const { frames, problem, retry } = useFrames(routeFlows)
  const [index, setIndex] = useState(0)
  const warnings = frames?.[index].warnings
  return <div className="check">
    <div className="toggle" role="group" aria-label="결제 승인 다음 단계">
      {routes.map((route, i) => <button key={route.name} aria-pressed={i === index} onClick={() => setIndex(i)}>{route.name}</button>)}
    </div>
    <Drawing frame={frames?.[index]} problem={problem} retry={retry} label={routes[index].name + ' 연결의 흐름도'} />
    <div className="pane">
      <Source text={routes[index].flow} previous={routes[1 - index].flow} />
      <div className="changes" aria-live="polite">
        <strong>검토 결과 {warnings ? warnings.length + '건' : ''}</strong>
        {!warnings ? <p>{problem ? '검토 결과 없음 · 엔진을 불러오지 못함' : '검토 중'}</p>
          : warnings.length ? <ul>{warnings.map(warning => <li key={warning.message}>{warning.line}행 · {warning.message}</li>)}</ul>
          : <p>검토 항목 없음 · 주문 생성을 거쳐야 출고에 도달</p>}
      </div>
    </div>
  </div>
}

function Exchange() {
  const { frames, problem, retry } = useFrames(exchangeFlows)
  return <figure className="exchange">
    <Drawing frame={frames?.[0]} problem={problem} retry={retry} scrolls label="에이전트, 파일, 편집기, 사람 사이에 변경이 오가는 순서" />
    <figcaption>이 그림도 MUMU 문법 여섯 줄로 그렸습니다.</figcaption>
  </figure>
}

export default function Landing() {
  const [menu, setMenu] = useState(false)
  const [agent, setAgent] = useState(0)
  const close = () => setMenu(false)
  return <>
    <header className="top">
      <a className="brand" href="./" aria-label="MUMU 처음 화면">
        <img src={import.meta.env.BASE_URL + 'mumu.svg'} width="107" height="26" alt="MUMU" />
      </a>
      <button className="quiet menu" aria-expanded={menu} aria-controls="sections" onClick={() => setMenu(!menu)}>메뉴</button>
      <nav id="sections" aria-label="페이지 구역" data-open={menu}>
        <a href="#connect" onClick={close}>연결</a>
        <a href="#loop" onClick={close}>양방향</a>
        <a href="#tools" onClick={close}>도구</a>
        <a href="#check" onClick={close}>검사</a>
        <a href={docs + 'mcp.md'}>문서</a>
      </nav>
      <a className="open" href="?edit">편집기 열기</a>
    </header>
    <main>
      <section className="hero">
        <h1>코드를 짜는 동안 <span>흐름이 그려지는 캔버스</span></h1>
        <p className="lead">코딩 에이전트가 MCP로 MUMU 캔버스를 읽고 씁니다. 에이전트가 고친 .flow 파일은 열어 둔 화면에 바로 다시 그려지고, 화면에서 고친 단계는 같은 파일에 저장됩니다.</p>
        <p className="actions">
          <a className="cta" href="#connect">에이전트에 연결</a>
          <a className="more" href="?edit">브라우저에서 편집기 열기 →</a>
        </p>
        <Demo />
      </section>

      <section id="connect" className="center">
        <h2>등록은 명령 한 줄 <span>원본은 프로젝트 폴더의 파일</span></h2>
        <p className="lead">mumu mcp를 에이전트에 등록하면 준비가 끝납니다. 문서는 MUMU 서버로 전송되지 않고, 편집기는 이 기기 안의 주소로만 연결됩니다.</p>
        <ol className="steps">
          <li>
            <h3>CLI 설치</h3>
            <Copy text={install} label="설치 명령" />
          </li>
          <li>
            <h3>에이전트 등록</h3>
            <div className="toggle" role="group" aria-label="에이전트 종류">
              {agents.map((item, i) => <button key={item.name} aria-pressed={i === agent} onClick={() => setAgent(i)}>{item.name}</button>)}
            </div>
            <Copy text={agents[agent].command} label={agents[agent].name + ' 등록 내용'} />
          </li>
          <li>
            <h3>에이전트에 요청</h3>
            <blockquote>결제 흐름을 구현하면서 MUMU에 그려 줘</blockquote>
            <p>에이전트가 open_canvas를 호출하면 기본 브라우저에 편집기가 열립니다.</p>
          </li>
        </ol>
        <p><a className="more" href={docs + 'mcp.md'}>연결 규격과 보안 규칙 문서</a></p>
      </section>

      <section id="loop" className="center">
        <h2>코드에서 그림으로, <span>그림에서 다시 코드로</span></h2>
        <p className="lead">에이전트와 사람이 같은 파일을 고칩니다. 어느 쪽에서 바꿔도 다른 쪽에 바로 전달됩니다.</p>
        <Exchange />
        <div className="cells">
          <div>
            <h3>에이전트가 그릴 때</h3>
            <p>코드에 단계를 넣을 때마다 에이전트가 write_flow로 파일을 저장합니다. 문법 오류가 있으면 저장하지 않고 오류 행을 돌려줍니다. 열어 둔 편집기는 새 단계를 강조하고 변경 사항을 목록으로 보여 줍니다.</p>
          </div>
          <div>
            <h3>사람이 고칠 때</h3>
            <p>캔버스에서 단계 이름이나 조건을 고치면 문법이 올바를 때 파일에 저장됩니다. 에이전트는 read_flow의 changes로 바뀐 내용을 읽어 코드에 반영합니다. 읽지 않은 변경이 있는 파일은 에이전트가 덮어쓸 수 없습니다.</p>
          </div>
        </div>
      </section>

      <section id="tools">
        <h2>에이전트가 캔버스에서 <span>보는 것과 하는 것</span></h2>
        <p className="lead">도구는 다섯 개입니다. 읽기 도구는 파일을 바꾸지 않습니다.</p>
        <dl className="tools">
          {tools.map(([name, kind, text]) => <div key={name}>
            <dt><code>{name}</code><span>{kind}</span></dt>
            <dd>{text}</dd>
          </div>)}
        </dl>
        <p className="aside">단계를 선택한 채로 요청하면 에이전트가 그 단계를 압니다. 예: 선택한 단계 앞에 재고 확인 추가</p>
      </section>

      <section id="check">
        <h2>그리기 전에 <span>빠진 경로부터 확인</span></h2>
        <p className="lead">브라우저, CLI, MCP가 같은 Rust 엔진으로 분기와 종료 경로를 검사합니다. 연결 한 줄을 바꾸면 검토 결과가 달라집니다.</p>
        <Check />
        <p><a className="more" href="?example=rules">주문 흐름 예제를 편집기에서 열기 →</a></p>
      </section>

      <section className="center closing">
        <h2>코드 곁에 흐름 한 장 <span>다음 구현부터 같이 그리기</span></h2>
        <p className="actions">
          <a className="cta" href="#connect">에이전트에 연결</a>
          <a className="more" href="?edit">브라우저에서 편집기 열기 →</a>
        </p>
      </section>
    </main>
    <footer className="bottom">
      <p><img src={import.meta.env.BASE_URL + 'mumu-icon.svg'} width="32" height="32" alt="" />업무 절차를 그리는 오픈소스 편집기</p>
      <nav aria-label="시작">
        <h2>시작</h2>
        <a href="?edit">편집기 열기</a>
        <a href="?example=procurement">구매 결재 예제</a>
        <a href="?example=rules">주문 흐름 예제</a>
        <a href="demo/">60초 영상</a>
      </nav>
      <nav aria-label="문서">
        <h2>문서</h2>
        <a href={docs + 'mcp.md'}>MCP 연결</a>
        <a href={docs + 'language.md'}>다이어그램 17종 문법</a>
        <a href={docs + 'quality.md'}>품질 검사 기준</a>
        <a href={repo + '/blob/main/README.en.md'}>English guide</a>
      </nav>
      <nav aria-label="저장소">
        <h2>저장소</h2>
        <a href={repo}>GitHub</a>
        <a href={repo + '/blob/main/skills/mumu/SKILL.md'}>에이전트 스킬</a>
        <a href={repo + '/blob/main/LICENSE'}>MIT 라이선스</a>
      </nav>
    </footer>
  </>
}
