import { test } from 'node:test'
import assert from 'node:assert/strict'
import { autoLayout, constrain, moveNode, readFlow, updateLabels, updateStyle, setDimension, updateIcon, takesIcon } from '../src/flow.ts'

test('move a node twice, keeping sibling names and the closing brace', () => {
  const input = 'flow "결재" {\n    task 검토 "검토"\n    task 검토2 "재검토"\n    position 검토2 10 20\n}\n'
  const moved = moveNode(moveNode(input, '검토', 0, 4), '검토', -12.8, 60000)
  assert.equal(moved, input.replace('}\n', '    position 검토 -13 50000\n}\n'))
})

test('position in mind map uses the outer scope', () => {
  const input = 'mindmap "시스템" {\n    "기획" {\n        "검토"\n    }\n}'
  assert.equal(moveNode(input, 'n2', 4, 5), input.slice(0, -1) + '    position n2 4 5\n}')
})

test('moving and resetting positions preserve comments and a node named position', () => {
  const input = 'flow "문서" {\n start position "시작"\n end 끝 "끝"\n position -> 끝\n position 끝 9 8 # 주석\n}'
  const moved = moveNode(input, '끝', 4, 7)
  assert.equal(moved, input.replace('9 8', '4 7'))
  assert.equal(autoLayout(moved), input.replace(' position 끝 9 8 ', '    '))
})

test('file input keeps Korean text and normalizes Windows lines', async () => {
  assert.equal(await readFlow(new File(['가\r\n나'], '과정.flow')), '가\n나')
  await assert.rejects(readFlow(new File(['abc'], '과정.txt')))
})

test('edit only JSON labels while preserving quotes, comments, source and group', () => {
  const flow = String.raw`swimlane "심사" {
    lane a "구매"
    decision d "확인 \"완료\"" in a  // "확인"
    d -> e when "예" as conditional # 보존
    end e "종료" in a
    source d 5
    position d 220 100
}`
  const updated = updateLabels(flow, [
    {target:{line:3,label:'확인 "완료"'},label:'재확인 "구매" $&'},
    {target:{line:4,label:'예'},label:'승인'},
  ])
  assert.equal(updated, flow.replace(JSON.stringify('확인 "완료"'), () => JSON.stringify('재확인 "구매" $&')).replace('"예"', '"승인"'))
  for (const label of ['   ', 'A\nB', 'A\0B', '가'.repeat(201)]) {
    assert.throws(() => updateLabels(flow, [{target:{line:5,label:'종료'},label}]))
  }
  assert.throws(() => updateLabels(flow, [{target:{line:5,label:'바뀐 이전 값'},label:'완료'}]))
})

test('edit quoted mind map root and child, label a single edge with relationship syntax', () => {
  const flow = 'mindmap "계획" {\n  "검토" { # 세부\n    "업무"\n  }\n}'
  assert.equal(updateLabels(flow, [
    {target:{line:1,label:'계획'},label:'사업 계획'},
    {target:{line:2,label:'검토'},label:'검증'},
  ]), flow.replace('계획','사업 계획').replace('검토','검증'))
  const edge = '  주문->사용자 as many_to_one // "설명"'
  assert.equal(updateLabels(edge,[{target:{from:'주문',to:'사용자',line:1,label:''},label:'주문자'}]),edge.replace(' as', ' "주문자" as'))
})

test('snap relative to the automatic center and clip at movement and group bounds', () => {
  const a = {id:'a',x:'103',y:'121',rx:'25',ry:'20',baseX:'103',baseY:'121',minX:'23',maxX:'183',minY:'71',maxY:'171'}
  const b = {...a,id:'b',x:'191'}
  assert.deepEqual(constrain(a,[a],800,-400,false),{x:183,y:71,reset:false,limited:true})
  assert.deepEqual(constrain({...a,maxX:'148'},[a],187,144,false),{x:143,y:141,reset:false,limited:true})
  assert.deepEqual(constrain(a,[a],120,140,true),{x:123,y:121,reset:false,limited:true})
  assert.equal(constrain(a,[a,b],143,121,false).blocked?.includes('8px'),true)
  assert.equal(constrain(a,[a,b],133,121,false).x,133)
  assert.equal(constrain(a,[a],105,124,false).reset,true)
  assert.equal(autoLayout('  position a 10 20\n  position b 30 50','a'),'  position b 30 50')
})

test('apply node colors together with label edits, retaining sibling IDs and comments', () => {
  const source = 'flow "결재" {\n  task a "검토" // 메모\n  task a2 "재검토"\n  style a2 "#ffffff" "#123456" "#111111"\n}\n'
  const node = { id: 'a', label: '검토', line: 2 }
  const palette = '#E4F3FF #185BA3 #10284D'
  const renamed = updateLabels(source, [{ target: node, label: '승인' }])
  assert.equal(updateStyle(renamed, node, ''), source.replace('"검토"', '"승인"'))
  const added = updateStyle(renamed, node, palette)
  assert.equal(added, renamed.replace('}\n', '    style a "#E4F3FF" "#185BA3" "#10284D"\n}\n'))
  const styled = { ...node, properties: { 'flow.style': palette } }
  assert.equal(updateStyle(added, styled, ''), renamed)
  const comment = ' // 색상 "#BBBBBB"'
  const custom = added.replace('"#E4F3FF" ', '"#e4f3ff"   ').replace('"#10284D"', '"#10284D"' + comment)
  const changed = updateStyle(custom, styled, palette.replace('#185BA3','#007766'))
  assert.equal(changed, custom.replace('#185BA3','#007766'))
  assert.equal(updateStyle(custom, styled, ''), renamed.replace('}\n','   ' + comment + '\n}\n'))
  for (const invalid of ['#abc #123456 #123456', '#FFFFFZ #123456 #123456', '#FFFFFF', palette + '" onclick="x']) {
    assert.throws(() => updateStyle(source, node, invalid))
  }
  assert.throws(() => updateStyle(source, styled, ''))
})

test('edit migrated multiline node and explicitly blank sequence message in place', () => {
  const source='sequence "결재" {\n actor a "업무\\n담당"\n actor b "팀장"\n a -> b "" as sync\n}'
  assert.equal(updateLabels(source,[
    {target:{id:'a',line:2,label:'업무\n담당'},label:'구매\n담당'},
    {target:{from:'a',to:'b',line:4,label:''},label:'요청'},
  ]),source.replace('업무','구매').replace('""','"요청"'))
})

test('switch the 2.5D view without touching other lines or comments', () => {
  for (const source of ['flow 구매:\n    start 신청\n    end 발주\n', 'flow "구매" {\r\n  start a "신청"\r\n}\r\n']) {
    const tilted = setDimension(source, true)
    assert.equal(tilted.match(/dimension 2\.5d/g).length, 1)
    assert.equal(setDimension(tilted, false), source)
  }
  const noted = 'flow 구매:\n    dimension 2d # 회의용\n    dimension 검토\n'
  assert.equal(setDimension(noted, true), 'flow 구매:\n    dimension 2.5d # 회의용\n    dimension 검토\n')
  assert.equal(setDimension(noted, false), 'flow 구매:\n    # 회의용\n    dimension 검토\n')
})

test('set, change and remove one node icon', () => {
  const source = 'flow 구매:\n    a = 신청\n    a2 = 검토\n    icon a2 "stamp"\n'
  const node = { id: 'a', label: '신청', line: 2, kind: 'task' }
  const added = updateIcon(source, node, 'person')
  assert.equal(added, source + '    icon a "person"\n')
  const drawn = { ...node, properties: { 'flow.icon': 'person' } }
  assert.equal(updateIcon(added, drawn, 'person'), added)
  assert.equal(updateIcon(added, drawn, 'team'), source + '    icon a "team"\n')
  assert.equal(updateIcon(added, drawn, ''), source)
  assert.equal(takesIcon('flow', node), true)
  assert.equal(takesIcon('flow', { ...node, kind: 'decision' }), false)
  assert.equal(takesIcon('bpmn', { ...node, kind: 'gateway' }), false)
  assert.equal(takesIcon('timeline', node), false)
})
