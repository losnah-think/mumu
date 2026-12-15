import { Problem } from './flow.ts'

export const providers = {
  local: { name: '로컬', base: 'http://127.0.0.1:11434/v1' },
  openai: { name: 'OpenAI', base: 'https://api.openai.com/v1' },
  anthropic: { name: 'Claude', base: 'https://api.anthropic.com/v1' },
} as const
export type Provider = keyof typeof providers
type Connection = { provider: Provider; base: string; key: string; confirm?: (message: string) => boolean }

export function newConnection(provider: Provider): Connection {
  return { provider, base: providers[provider].base, key: '' }
}

export function localBase(input: string) {
  const value = input.trim()
  const invalid = new Problem('이 기기의 localhost, 127.0.0.1 또는 [::1] 주소와 포트, /v1 경로를 확인하세요.')
  if (!/^https?:\/\/(localhost|127\.0\.0\.1|\[::1\])(:\d{1,5})?(\/v1)?\/?$/.test(value)) throw invalid
  let url: URL
  try { url = new URL(value) } catch { throw invalid }
  if (url.port === '0') throw invalid
  return url.origin + '/v1'
}

// Local inference servers can return chunked data without a Content-Length.
async function readJson(response: Response) {
  const reader = response.body?.getReader()
  if (!reader) throw new Problem('응답이 비어 있습니다.')
  const decoder = new TextDecoder()
  let size = 0, text = ''
  while (true) {
    const chunk = await reader.read()
    if (chunk.done) break
    size += chunk.value.byteLength
    if (size > 1024 * 1024) {
      void reader.cancel().catch(() => {})
      throw new Problem('응답이 1 MiB를 초과했습니다. 요청 범위를 줄여 보세요.')
    }
    text += decoder.decode(chunk.value, { stream: true })
  }
  try { return JSON.parse(text + decoder.decode()) }
  catch { throw new Problem('API에서 올바른 JSON 응답을 받지 못했습니다.') }
}

const instructions = `Respond with one MUMU .flow flowchart, in the user's language. No prose or Markdown.
Use four spaces per indent and one action per line. Use if and else with short, distinct guard labels.
End each terminal path with end. Do not use Mermaid or invent extra requirements. Syntax example:
flow Purchase request:
    start Submit request
    Review budget
    if Approved? | Yes:
        Create order
        end Completed
    else No:
        Explain rejection
        end Rejected`

const koreanLocalInstructions = `다음 문장을 MUMU 흐름도 한 개로 변환한다. 한국어 요청의 제목과 단계는 한국어로 쓰고 영어 요청은 영어로 쓴다.
반드시 첫 줄은 "flow 제목:" 형식이다. 설명과 코드 펜스 없이 문법만 출력한다.
start와 end 뒤에는 반드시 단계명을 쓴다. end 뒤에 같은 깊이의 단계를 추가하지 않는다.
조건은 if 질문? | 예: 와 else 아니오: 형식이다. 질문에 해당되는 작업을 공백 4칸씩 더 들여쓴다.
입력 예시:
도서 대출 신청을 받는다. 회원이면 대출 가능 여부를 확인한다. 가능하면 대출하고 불가능하면 반납일을 안내하고 대기한다. 비회원이면 가입 안내 후 종료한다.
출력 예시:
flow 도서 대출:
    start 대출 신청
    if 회원인가? | 예:
        대출 가능 여부 확인
        if 대출 가능한가? | 예:
            대출 처리
            end 대출 완료
        else 아니오:
            반납일 안내
            end 대출 대기
    else 아니오:
        가입 안내
        end 신청 종료`

async function request(api: Connection, signal: AbortSignal, generation?: { model: string; prompt: string }) {
  const { provider } = api
  if (!Object.hasOwn(providers, provider)) throw new Problem('지원하지 않는 API입니다.')
  const remote = provider !== 'local'
  const claude = provider === 'anthropic'
  const { name, base } = providers[provider]
  const endpoint = (remote ? base : localBase(api.base)) + (generation ? (claude ? '/messages' : '/chat/completions') : '/models')
  const key = api.key.trim()
  if (key && !/^[!-~]{1,2048}$/.test(key)) throw new Problem('API 키에 공백이나 잘못된 문자가 있습니다.')
  if (remote) {
    if (!key) throw new Problem(name + ' API 키를 입력하세요.')
    const action = generation ? 'API 키와 모델 ID, 요청, 문법 안내를 전송해 초안을 생성할까요? API 요금이 발생할 수 있습니다.' : 'API 키를 전송해 모델 목록을 조회할까요?'
    if (api.confirm?.(name + ' · ' + endpoint + '\n\n' + action + '\n현재 문서는 보내지 않습니다.') !== true) {
      throw new DOMException('전송을 취소했습니다.', 'AbortError')
    }
  }
  const headers = new Headers({ Accept: 'application/json' })
  if (claude) {
    headers.set('x-api-key', key)
    headers.set('anthropic-version', '2023-06-01')
    headers.set('anthropic-dangerous-direct-browser-access', 'true')
  } else if (key) headers.set('Authorization', 'Bearer ' + key)
  let body: string | undefined
  if (generation) {
    headers.set('Content-Type', 'application/json')
    const user = { role: 'user', content: generation.prompt }
    body = JSON.stringify(claude ? {
      model: generation.model, max_tokens: 4096, system: instructions, messages: [user],
    } : {
      model: generation.model, stream: false, store: remote ? false : undefined,
      temperature: remote ? undefined : 0,
      messages: [{ role: 'system', content: !remote && /[가-힣]/.test(generation.prompt) ? koreanLocalInstructions : instructions }, user],
    })
  }
  const timeout = AbortSignal.timeout(generation ? 180_000 : 15_000)
  try {
    const response = await fetch(endpoint, {
      method: generation ? 'POST' : 'GET', headers, body,
      signal: AbortSignal.any([signal, timeout]), redirect: 'error',
      credentials: 'omit', cache: 'no-store', referrerPolicy: 'no-referrer',
    })
    if (!response.ok) {
      void response.body?.cancel().catch(() => {})
      if ([401, 403].includes(response.status)) throw new Problem(remote ? name + ' API 키와 접근 권한을 확인하세요.' : '로컬 API의 키와 허용 출처 설정을 확인하세요.')
      if (response.status === 429) throw new Problem(name + ' API의 사용 한도와 요청 빈도를 확인하세요.')
      throw new Problem(name + ' API 오류 (' + response.status + ') · 모델 ID와 대화 지원 여부를 확인하세요.')
    }
    return await readJson(response)
  } catch (error) {
    signal.throwIfAborted()
    if (timeout.aborted) throw new Problem('응답 시간이 초과됐습니다. 모델 실행 상태를 확인하세요.')
    if (error instanceof Problem) throw error
    if (remote) throw new Problem(name + ' API에 연결하지 못했습니다. 네트워크와 브라우저의 직접 연결 허용 여부를 확인하세요.')
    throw new Problem('연결할 수 없습니다. 서버 실행 상태, 브라우저의 로컬 네트워크 권한과 API의 CORS 허용 출처를 확인하세요.')
  }
}

function validId(id: unknown): id is string {
  return typeof id === 'string' && id.trim().length > 0 && id.length <= 256 && !/[\u0000-\u001f\u007f]/.test(id)
}

export async function listModels(api: Connection, signal: AbortSignal): Promise<string[]> {
  const result = await request(api, signal)
  if (!Array.isArray(result?.data)) throw new Problem('모델 목록을 읽을 수 없습니다. 모델 ID를 직접 입력해도 됩니다.')
  const ids = result.data.map((row: unknown) => (row as { id?: unknown })?.id).filter(validId)
  if (!ids.length) throw new Problem('사용 가능한 모델이 없습니다. 모델을 설치하거나 ID를 직접 입력하세요.')
  return [...new Set<string>(ids)]
}

export async function generateFlow(api: Connection, model: string, prompt: string, signal: AbortSignal) {
  if (!validId(model) || !prompt.trim() || prompt.length > 8000) throw new Problem('모델 ID와 요청 내용(최대 8,000자)을 확인하세요.')
  const result = await request(api, signal, { model: model.trim(), prompt: prompt.trim() })
  const text = api.provider === 'anthropic'
    ? (Array.isArray(result?.content) ? result.content
      .filter((part: { type?: unknown; text?: unknown }) => part?.type === 'text' && typeof part.text === 'string')
      .map((part: { text: string }) => part.text).join('\n') : undefined)
    : result?.choices?.[0]?.message?.content
  if (typeof text !== 'string' || !text.trim()) throw new Problem('생성한 문법을 읽지 못했습니다. 대화형 모델을 선택하세요.')
  const raw = text.trim()
  const source = raw.match(/^```(?:flow|plaintext|text)?[ \t]*\r?\n([\s\S]+?)\r?\n```$/i)?.[1] ?? raw
  if (new TextEncoder().encode(source).length > 256 * 1024) throw new Problem('생성된 문법이 256 KiB를 초과했습니다.')
  return source
}
