import { test } from 'node:test'
import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import { Problem, readFlow } from '../src/flow.ts'
import { encodeProject, openFiles, reviewProject, updateOriginal, verifyDrawio } from '../src/project.ts'

const sha = raw => createHash('sha256').update(raw).digest('hex')
const noEngine = async () => assert.fail('Unexpected engine call')
const withExchange = (exchange, renderers) => async () => ({
  exchange_source: (format, flow) => JSON.stringify(exchange(format, flow)),
  ...renderers,
})
const raw = '\uFEFF# 결재 기준\r\nflow 구매:\r\n    신청\n    검토\r\n'
const page = (name, flow = raw) => ({ name, flow, warnings: [] })
const packet = data => JSON.stringify({ data, sha256: sha(JSON.stringify(data)) })
const reopen = (text, load = noEngine) => openFiles([new File([text], '편집안.flowproj')], load)

test('projects preserve source bytes, edited pages and evidence separately from editor normalization', async () => {
  const inputs = [
    new File([raw], '부서.구매.flow'),
    new File(['\uFEFFflowchart TD\r\nA-->B\r\n'], '팀.mmd'),
    new File(['\uFEFF@startuml\r\nA -> B\r\n@enduml'], '팀.puml'),
  ]
  assert.equal(await readFlow(inputs[0]), raw.slice(1).replaceAll('\r\n', '\n'))
  const project = await openFiles(inputs, noEngine)
  for (const [i, file] of inputs.entries()) {
    assert.deepEqual(Buffer.from(project.pages[i].flow), Buffer.from(await file.arrayBuffer()))
    assert.equal(project.files[i].text, project.pages[i].flow)
    assert.equal(project.pages[i].file, i)
    assert.equal(project.pages[i].part, 0)
  }
  project.index = 2
  project.pages[0].flow = raw.replace('검토', '확인')
  project.pages[0].lines = ['신청', '', '근거 3행']
  const saved = await encodeProject(project)
  const { data, sha256 } = JSON.parse(saved)
  assert.equal(sha256, sha(JSON.stringify(data)))
  assert.deepEqual(data.files[0], { name: '부서.구매.flow', text: raw })
  const restored = await reopen(saved)
  assert.equal(restored.index, 2)
  assert.equal(restored.files[0].baseline[0].flow, raw)
  assert.equal(restored.pages[0].flow, project.pages[0].flow)
  assert.deepEqual(restored.pages[0].lines, project.pages[0].lines)
})

test('reject tampering before conversion and rebuild baselines from originals, never cached previews', async () => {
  const xml = '\uFEFF<mxfile/>\r\n'
  const data = { version: 1, index: 0, files: [{ name: '문서.drawio.svg', text: xml, baseline: [page('위조')] }],
    pages: [{ ...page('검토'), file: 0, part: 0, preview: '<script/>', warnings: ['기존', '편집'] }] }
  const saved = packet(data)
  for (const changed of [saved.replace('검토', '변조'), saved.replace('mxfile', 'other')]) {
    await assert.rejects(reopen(changed), /무결성/)
  }
  const restored = await reopen(saved, withExchange((format, flow) => {
    assert.equal(format, 'pages')
    assert.equal(flow, xml)
    return [{ ...page('원본'), warnings: ['원본 안내', '기존'] }]
  }))
  assert.equal(restored.files[0].baseline[0].name, '원본')
  assert.deepEqual(restored.pages[0].warnings, ['원본 안내', '기존', '편집'])
  assert.equal('preview' in restored.pages[0], false)
})

test('a valid digest does not authorize invalid references, evidence, file names or page indices', async () => {
  const p = { ...page('검토'), file: 0, part: 0 }
  const data = { version: 1, files: [{ name: '문서.flow', text: raw }], pages: [p], index: 0 }
  for (const bad of [{ file: 1 }, { file: null }, { file: undefined }, { part: undefined }, { part: -1 },
    { part: 1 }, { part: '0' }, { lines: [null] }, { warnings: [{}] }, { flow: 12 }, { name: ' ' }]) {
    await assert.rejects(reopen(packet({ ...data, pages: [{ ...p, ...bad }] })), Problem)
  }
  for (const bad of [{ pages: [] }, { index: 1 }, { version: 2 }, { files: [{ name: '../문서.flow', text: raw }] }]) {
    await assert.rejects(reopen(packet({ ...data, ...bad })), Problem)
  }
  await assert.rejects(openFiles([new File([Uint8Array.of(0xff)], '문서.flow')], noEngine), /UTF-8/)
  await assert.rejects(openFiles([new File([packet(data)], 'a.flowproj'), new File([raw], 'b.flow')], noEngine), /하나/)
})

test('original updates isolate each source and reject ambiguous, missing, reordered or renamed pages', async () => {
  const xml = '\uFEFF<mxfile/>\r\n', json = '\uFEFF{"diagram_type":"tree"}\r\n'
  const a = { name: 'a.drawio', text: xml, baseline: [page('첫째'), page('둘째')] }
  const b = { name: 'b.JSON', text: json, baseline: [page('첫째')] }
  const first = { ...a.baseline[0], file: 0, part: 0, lines: ['외부로 내보내지 않는 근거'] }
  const second = { ...a.baseline[1], file: 0, part: 1, flow: raw.replace('신청', '접수') }
  const other = { ...b.baseline[0], file: 1, part: 0, flow: raw.replace('검토', '승인') }
  const calls = []
  const load = withExchange((format, flow) => {
    calls.push([format, JSON.parse(flow)])
    return { content: '수정 결과' }
  })
  for (const [source, current] of [[a, second], [b, other]]) {
    assert.equal(await updateOriginal(source, [first, other, second], current, load), '수정 결과')
  }
  assert.deepEqual(calls, [
    ['drawio-update', [xml, [{ name: first.name, flow: first.flow }, { name: second.name, flow: second.flow }]]],
    ['archify-update', [json, other.flow]],
  ])
  for (const pages of [[first], [first, first], [second, first], [first, { ...second, name: '수정' }]]) {
    await assert.rejects(updateOriginal(a, pages, first, noEngine), /페이지/)
  }
  const conflict = new Problem('문구만 변경할 수 있습니다.')
  await assert.rejects(updateOriginal(b, [other], other, async () => { throw conflict }), conflict)
})

test('verify the actual exported XML and compare names, order, comments, BOM and line endings', async () => {
  const a = page('접수'), b = page('검토', raw.replace('구매', '발주'))
  const verify = restored => verifyDrawio('<actual/>', [a, b], withExchange((format, flow) => {
    assert.equal(format, 'pages')
    assert.equal(flow, '<actual/>')
    return restored
  }))
  await verify([a, b])
  for (const output of [[a], [a, b, b], [b, a], [page('다른 이름'), b],
    [page(a.name, raw.slice(1)), b], [page(a.name, raw.replaceAll('\r', '')), b],
    [page(a.name, raw.replace('# 결재 기준', '')), b]]) {
    await assert.rejects(verify(output), /내보낸 페이지/)
  }
})

test('review keeps failed exports distinct from missing pages and continues through evidence and source warnings', async () => {
  const source = { name: '기관.xml', text: '<document/>', baseline: [page('남음'), page('삭제됨'), page('내용 삭제')] }
  const arch = { name: '구조.json', text: '{"diagram_type":"tree"}', baseline: [page('조직도')] }
  const pages = [
    { ...source.baseline[0], file: 0, part: 0 },
    { ...source.baseline[2], flow: '', file: 0, part: 2 },
    { ...arch.baseline[0], file: 1, part: 0, flow: raw.replace('신청', '접수'), lines: ['접수'] },
    page('외부', 'flowchart TD\nA-->B'),
  ]
  const audit = { nodes: 2, edges: 1, matchedNodes: 2, matchedEdges: 0, issues: ['연결 불일치'], preservedOnly: ['좌표'] }
  const exchange = (format, flow) => {
    if (format === 'archify-audit' && flow === arch.text) return audit
    if (format === 'showcase') {
      const [text, lines] = JSON.parse(flow)
      assert.deepEqual(lines, text === raw ? [] : ['접수'])
      return { coverage: { sources: 1, verified: lines.length }, diagnostics: [{ severity: 'warning', line: 3, message: '담당자' }] }
    }
    if (format === 'book') return { content: JSON.parse(flow)[0].name }
    if (format === 'pages') return flow === '남음' ? [] : [pages[2]]
    assert.fail('Unexpected exchange ' + format)
  }
  const load = withExchange(exchange, {
    preview(flow, previous) {
      assert.equal(previous, flow === raw ? '' : raw)
      return JSON.stringify({ diagram: { nodes: [{}, {}], edges: [{}] }, changes: previous ? ['신청 → 접수'] : [] })
    },
    render_source(flow) {
      assert.equal(flow, pages[3].flow)
      return JSON.stringify({ format: 'mermaid', edits: [], diagram: null, changes: [], partial: true, warnings: [], unsupported: ['분기'] })
    },
  })
  const report = await reviewProject({ files: [source, arch], pages, index: 0 }, load)
  assert.deepEqual(report.missing, ['기관.xml · 삭제됨'])
  const [broken, blank, changed, external] = report.pages
  assert.match(broken.errors[0], /내보낸 페이지/)
  assert.ok(!broken.roundtrip)
  assert.match(broken.warnings.join(' '), /근거/)
  assert.match(blank.errors[0], /비어/)
  assert.equal(changed.sha256, sha(arch.text))
  assert.equal(changed.changed, true)
  assert.deepEqual(changed.changes, ['신청 → 접수'])
  assert.equal(changed.checked, 1)
  assert.deepEqual(changed.errors, audit.issues)
  assert.match(changed.warnings.join(' '), /좌표.*3행 · 담당자/)
  assert.equal(changed.roundtrip, true)
  assert.deepEqual(external.errors, [])
  assert.match(external.warnings.join(' '), /분기/)
  assert.ok(!external.roundtrip)
})

test('markdown blocks, malformed siblings and content-based XML recovery keep originals independent', async()=>{
  const md='# 시작\n~~~mermaid\nflowchart LR\nA-->B\n~~~\n\n\x60\x60\x60plantuml\n@startuml\nA -> B\n@enduml\n\x60\x60\x60'
  const p=await openFiles([new File([Uint8Array.of(0xff)],'불가.flow'),new File([md],'예시.md')], noEngine)
  assert.equal(p.pages.length,2)
  assert.ok(p.pages[0].warnings.some(w=>w.includes('불가.flow')))
  assert.match(p.pages[1].flow, /@startuml/)
  assert.equal(p.files[0].text,md)
  const again=await reopen(await encodeProject(p))
  assert.equal(again.files[0].text,md)
  const xml='<mxfile/>'
  const mock=withExchange(format=>{
    if(format==='pages')throw new Problem('손상')
    assert.equal(format,'drawio-recover')
    return [page('복구')]
  })
  const found=await openFiles([new File([xml],'잘못된.json')],mock)
  assert.equal(found.files[0].recovered,true)
  assert.ok(found.pages[0].warnings.some(w=>w.includes('확장자 불일치')))
  await assert.rejects(updateOriginal(found.files[0],found.pages,found.pages[0],noEngine),/복구본/)
})

test('converted pages retain a separate source link without claiming ownership of the original', async () => {
  const base = await openFiles([new File(['pie\n  "A": 7'], '운영.mmd')], noEngine)
  const converted = {...page('비용', 'view mermaid pie:\n    begin "pie"\n    slice "  \\"A\\": 7" eof\n'), origin:{file:0,part:0}}
  base.pages.push(converted)
  const saved = await reopen(await encodeProject(base))
  assert.deepEqual(saved.pages[1].origin, converted.origin)
  for(const p of [{...converted,file:0,part:0},{...converted,origin:null},{...converted,origin:{file:1,part:0}}]){
    await assert.rejects(reopen(await encodeProject({...base, pages:[p]})), /변환본의 원본 참조 오류/)
  }
})

test('n8n projects retain only the projected Flow and never fall back to Archify recovery', async () => {
  const workflow = {nodes:[{type:'n8n-nodes-base.code', name:'private', parameters:{code:'private'}}], connections:{}}
  const flow = 'flow "n8n" {\n    start n1 "01 code"\n}\n'
  for (const data of [workflow, {workflow}]) {
    const file = new File([JSON.stringify(data)], 'private.json')
    const project = await openFiles([file], withExchange((format, text) => {
      assert.equal(format, 'n8n')
      assert.deepEqual(JSON.parse(text), data)
      return {content:flow}
    }))
    const saved = await encodeProject(project)
    assert.equal(saved.includes('private'), false)
    assert.deepEqual(project.pages[0].warnings, [])
    assert.match(project.files[0].notice, /n8n/)
    assert.equal((await reopen(saved)).pages[0].flow, flow)
    await assert.rejects(openFiles([file], withExchange(format => {
      assert.equal(format, 'n8n')
      return {error:'unsupported'}
    })), /unsupported/)
  }
})

test('Archify candidates may also contain nodes and connections', async () => {
  const archify = {diagram_type:'architecture', components:[], nodes:[], connections:{}}
  const file = new File([JSON.stringify(archify)], 'model.json')
  const result = await openFiles([file], withExchange(format => {
    assert.equal(format, 'archify')
    return [page('model')]
  }))
  assert.equal(result.files[0].name, 'model.json')
  assert.equal(result.files[0].text, JSON.stringify(archify))
})
