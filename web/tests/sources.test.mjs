import { test } from 'node:test'
import assert from 'node:assert/strict'
import { editorText, formatOf, kinds, preview, readFlow, restoreText, sourceExtension } from '../src/flow.ts'

test('distinguish 17 flow kinds and shared Mermaid words with comments or front matter', () => {
  for (const kind of Object.keys(kinds)) assert.equal(formatOf('# 문서\r\n// 주석\r\n'+kind+' "예시" {'), 'flow')
  for (const kind of ['flow', 'mindmap', 'architecture']) assert.equal(formatOf(kind+'"예시" {'), 'flow')
  for (const m of ['flowchart LR','mindmap\n  Root','architecture-beta','sequenceDiagram', '%% 주석\nclassDiagram', '---\ntitle: 예\n---\ngantt']) {
    assert.equal(formatOf(m), 'mermaid')
  }
  for (const p of ["\uFEFF' 메모\r\n@startuml","/' 여러\n행 '/\n@startgantt", '@startmindmap']) {
    assert.equal(formatOf(p), 'plantuml')
  }
})

test('foreign files preserve UTF-8 BOM, comments, line endings and filename aliases', async () => {
  for (const [kind, ext, text] of [
    ['mermaid','mmd','flowchart TD'], ['mermaid','mermaid','sequenceDiagram'],
    ['plantuml','puml','@startuml'], ['plantuml','plantuml','@startgantt'], ['plantuml','pu','@startmindmap'],
  ]) {
    const raw = '\uFEFF' + text + '\r\nA --> B\r\n'
    const filename = '구매.절차.'+ext
    const result = await readFlow(new File([raw], filename))
    assert.equal(result, raw)
    assert.equal(sourceExtension(formatOf(result), filename), ext)
    assert.equal(restoreText(result, editorText(result)), raw)
  }
  assert.equal(sourceExtension('mermaid','기존.puml'), 'mmd')
  assert.equal(sourceExtension('plantuml',''), 'puml')
  await assert.rejects(readFlow(new File([Uint8Array.of(0xff)], '잘못된.pu')))
  await assert.rejects(readFlow(new File([new Uint8Array(262145)], '큰.mmd')))
})

test('restore textarea edits without changing unrelated lines or BOM', () => {
  const raw = '\uFEFF%% 문서\r\nflowchart TD\nA ---> B\r\n'
  const text = editorText(raw)
  assert.equal(text, '%% 문서\nflowchart TD\nA ---> B\n')
  assert.equal(restoreText(raw, text.replace('B','C')), raw.replace('B', 'C'))
  assert.equal(restoreText(raw,text.replace('flowchart', '%% 메모\nflowchart')).endsWith('flowchart TD\nA ---> B\r\n'), true)
  assert.equal(restoreText('@startuml\r\n@enduml\r\n','@startuml\nA -> B\n@enduml\n'),'@startuml\r\nA -> B\r\n@enduml\r\n')
})

test('Mermaid and PlantUML previews pass the unmodified source to WebAssembly', async () => {
  for (const [source, format] of [['flowchart TD\r\nA --> B','mermaid'],['\uFEFF@startuml\nA -> B\n@enduml','plantuml']]) {
    const result = { format, diagram:null, svg:'<svg/>', edits:[] }
    const load = async () => ({
      render_source(flow, previous) {
        assert.equal(flow, source)
        assert.equal(previous, source)
        return JSON.stringify(result)
      }
    })
    assert.deepEqual(await preview(source, source, undefined, load), result)
    await assert.rejects(preview(source, source, AbortSignal.abort(), load), {name: 'AbortError'})
  }
  await assert.rejects(preview('flowchart TD', undefined, undefined, async () => ({render_source: () => '{}'})), /일치하지/)
  await assert.rejects(preview('flowchart TD', '@startuml'), /같은 문법/)
})

test('engine failures do not submit the document to a server', async t => {
  const fetch = t.mock.method(globalThis, 'fetch', () => assert.fail('unexpected network request'))
  const failure = new Error('missing WebAssembly')
  await assert.rejects(preview('flowchart LR', undefined, undefined, async () => { throw failure }), failure)
  assert.equal(fetch.mock.callCount(), 0)
})
