import { test } from 'node:test'
import assert from 'node:assert/strict'
import { autoLayout, formatOf, kinds, labelFields, moveNode, updateLabels, updateStyle } from '../src/flow.ts'

function literal(flow, kind, id, line, text) {
  const raw = flow.replace(/^\uFEFF/, '').split('\n')[line - 1]
  const start = raw.indexOf(text)
  assert.notEqual(start, -1)
  const quoted = text.startsWith('"')
  return { kind, id, line, start, end: start + text.length, quoted, label: quoted ? JSON.parse(text) : text }
}

test('all 17 Flow headers use indented blocks without confusing Mermaid shared names', () => {
  assert.equal(Object.keys(kinds).length, 17)
  for (const kind of Object.keys(kinds)) {
    assert.equal(formatOf('\uFEFF# 설명\r\n// 주석\r\n' + kind + ' 구매 승인: # 메모\r\n  검토'), 'flow')
    assert.equal(formatOf(kind + ' "제목: 예시":\n  검토'), 'flow')
  }
  assert.equal(formatOf('workflow 검토:\n    확인'), 'flow')
  assert.equal(formatOf('timeline\n  title Demo'), 'mermaid')
  assert.equal(formatOf('mindmap\n  root((Root))'), 'mermaid')
  assert.equal(formatOf('architecture-beta\n  service db(database)[Storage]'), 'mermaid')
  assert.equal(formatOf('mindmap # 읽기:'), 'mermaid')
})

test('update one decision and keep both implicit branches read-only despite a shared line number', () => {
  const flow = 'flow 구매 승인:\n  start 신청\n  확인 = if 승인 여부: # 승인 여부\n    발주\n  else:\n    end 반려\n  end 종료'
  const node = { id: '확인', label: '승인 여부', line: 3 }
  const edges = [
    { from: 'n1', to: '확인', line: 3, label: '' },
    { from: '확인', to: 'n3', line: 3, label: '예' },
    { from: '확인', to: 'n4', line: 3, label: '아니오' },
    { from: '확인', to: 'n5', line: 3, label: '' },
  ]
  const bindings = [literal(flow, 'node', '확인', 3, '승인 여부')]
  const fields = labelFields(flow, { bindings, diagram: { kind: 'flow', edges } }, node)
  assert.deepEqual(fields.map(f => [f.name, f.readOnly]), [['node:확인', false], ['edge:1', true], ['edge:2', true]])
  assert.equal(updateLabels(flow, [{ ...fields[0], label: '최종 승인' }], bindings), flow.replace('if 승인 여부:', 'if 최종 승인:'))
  assert.throws(() => updateLabels(flow, [{ ...fields[1], label: '보류' }], bindings))
  assert.throws(() => updateLabels(flow, [{ ...fields[0], label: '최종 승인' }]))
})

test('sequence uses the index in the full edge list and never edits implicit participants', () => {
  const flow = 'sequence 구매:\n  팀장 -> 구매팀: 승인\n  구매팀 -> 팀장: 승인 # 승인'
  const node = { id: '구매팀', label: '구매팀', line: 2 }
  const edges = [
    { from: '팀장', to: '구매팀', line: 2, label: '승인' },
    { from: '구매팀', to: '팀장', line: 3, label: '승인' },
  ]
  const bindings = [literal(flow, 'edge', '0', 2, '승인'), literal(flow, 'edge', '1', 3, '승인')]
  const fields = labelFields(flow, { bindings, diagram: { kind: 'sequence', edges } }, node)
  assert.deepEqual(fields.map(f => [f.name, f.readOnly]), [['node:구매팀', true], ['edge:1', false]])
  assert.equal(updateLabels(flow, [{ ...fields[1], label: '결재 완료' }], bindings), flow.replace('승인 # 승인', '결재 완료 # 승인'))
  assert.throws(() => updateLabels(flow, [{ ...fields[0], label: '신청팀' }], bindings))
})

test('multiple fields on one line keep precise UTF-16 offsets, escaping and mixed endings', () => {
  const flow = '\uFEFFflow 예시:\r\n  check = if "💬 구매" | 회신: // 회신\n    end 완료\n  end 반려\n'
  const node = { line: 2, id: 'check', label: '💬 구매' }
  const edge = { line: 2, from: 'check', to: 'n2', label: '회신' }
  const bindings = [literal(flow, 'node', 'check', 2, '"💬 구매"'), literal(flow, 'edge', '0', 2, '회신')]
  const edits = [{ target: node, label: '구매 요청자' }, { target: edge, edgeIndex: 0, label: '답변: "네" $&' }]
  const expected = '\uFEFFflow 예시:\r\n  check = if "구매 요청자" | "답변: \\"네\\" $&": // 회신\n    end 완료\n  end 반려\n'
  assert.equal(updateLabels(flow, edits, bindings), expected)
  assert.equal(updateLabels(flow, [...edits].reverse(), bindings), expected)
  assert.throws(() => updateLabels(flow, [edits[1], edits[1]], bindings))
  assert.throws(() => updateLabels(flow, edits, [...bindings, bindings[1]]))
  assert.throws(() => updateLabels(flow.replace('💬', '확인'), edits, bindings))
  assert.throws(() => updateLabels(flow, edits, [bindings[0], { ...bindings[1], start: bindings[1].start + 1 }]))
})

test('plain labels cannot accidentally become keywords, comments, arrows or block delimiters', () => {
  const flow = 'flow 신청:\n    n1 = 검토 # 검토'
  const target = { line: 2, id: 'n1', label: '검토' }
  const bindings = [literal(flow, 'node', 'n1', 2, '검토')]
  for (const label of ['if 승인:', 'end 종료', 'break', 'continue', 'goto root', 'style n2', '# 숨김', '주석 // 예시', 'a -> b', 'a = b', '  검토 ', '가 "나" 다']) {
    assert.equal(updateLabels(flow, [{ target, label }], bindings), 'flow 신청:\n    n1 = ' + JSON.stringify(label) + ' # 검토')
  }
  assert.equal(updateLabels(flow, [{ target, label: '신규 검토' }], bindings), flow.replace('검토', '신규 검토'))
})

test('position and palette append at the outer indent and restore original comments and endings', () => {
  const node = { id: 'n2', label: '결재', line: 5 }
  const palette = '#E4F3FF #185BA3 #10284D'
  for (const eol of ['\r\n', '\n']) {
    const base = ['\uFEFF# 업무', 'mindmap 제목:', '  # 메모', '  구매:', '    결재'].join(eol)
    const original = base + eol + '# 끝' + eol
    const moved = moveNode(original, node.id, 12, 34)
    assert.equal(moved, base + eol + '  position n2 12 34' + eol + '# 끝' + eol)
    assert.equal(moveNode(moved, node.id, 20, 40), moved.replace('12 34', '20 40'))
    assert.equal(autoLayout(moved, node.id), original)
    const styled = updateStyle(moved, node, palette)
    assert.equal(styled, moved.replace('# 끝', '  style n2 "#E4F3FF" "#185BA3" "#10284D"' + eol + '# 끝'))
    assert.equal(updateStyle(styled, { ...node, properties: { 'flow.style': palette } }, ''), moved)
    assert.equal(autoLayout(moveNode(base, node.id, 15, 35)), base)
  }
})

test('root and child mind map edits preserve the hierarchy and a BOM', () => {
  const flow = '\uFEFFmindmap 업무:\n  기획:\n    검토'
  const root = { line: 1, id: 'n0', label: '업무' }
  const child = { line: 2, id: 'n1', label: '기획' }
  const bindings = [literal(flow, 'node', 'n0', 1, '업무'), literal(flow, 'node', 'n1', 2, '기획')]
  const result = updateLabels(flow, [{ target: root, label: '사업 계획' }, { target: child, label: '검토: 사전' }], bindings)
  assert.equal(result, '\uFEFFmindmap 사업 계획:\n  "검토: 사전":\n    검토')
})

test('workflow aliases support visual moves and style insertions', () => {
  const source = 'workflow 승인:\n    start 시작\n    end 완료\n'
  const moved = moveNode(source, 'n1', 20, 40)
  assert.ok(moved.endsWith('    position n1 20 40\n'))
  const styled = updateStyle(moved, {id:'n1',label:'시작',line:2}, '#E4F3FF #185BA3 #10284D')
  assert.ok(styled.endsWith('    style n1 "#E4F3FF" "#185BA3" "#10284D"\n'))
})
