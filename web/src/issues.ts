// Keep the original diagnostic for export. Use the stable code for the editor.
const titles:Record<string,string>={
  group_id:'구역 ID 중복·누락',node_id:'노드 ID 중복·누락',invalid_node:'노드명·좌표 오류',
  unknown_group:'소속 구역 누락',unknown_endpoint:'연결 대상 누락',empty_diagram:'빈 다이어그램',
  source_mismatch:'원문 근거 불일치',source_out_of_range:'원문 행 범위 초과',missing_source:'근거 행 누락',
  missing_owner:'담당자 누락',missing_start:'시작 지점 누락',missing_end:'종료 지점 누락',
  duplicate_edge:'연결 중복',duplicate_label:'이름 중복',duplicate_field:'필드 중복',
  bypassed_prerequisite:'필수 절차 우회',unverified_prerequisite:'선행 절차 확인 불가',
  missing_lane:'담당 구역 누락',empty_group:'빈 구역',missing_fields:'필드 누락',
  isolated_data:'데이터 연결 누락',unused_actor:'메시지 없는 참여자',
  unknown_foreign_key:'외래 키 대상 누락',unnamed_relation:'관계명 누락',
  cycle:'순환 경로',no_exit:'탈출 경로 누락',dead_end:'후속 단계 누락',after_end:'종료 후 연결',
  branch:'분기 경로 확인',disconnected:'분리된 경로',unreachable:'도달 불가 단계',
  label_on_node:'문구·노드 겹침',label_overlap:'문구 겹침',node_overlap:'노드 겹침',
  outside_group:'구역 이탈',shared_corridor:'연결선 겹침',edge_crossing:'연결선 교차',edge_through_node:'연결선의 노드 통과',
  edge_through_label:'연결선의 문구 통과',return_overlap:'복귀 표시 겹침',
}
export type Diagnostic = {code?:string;message:string;line:number;node?:string;from?:string;to?:string;source?:number}
export function issueTitle(text:string,code?:string) {
  if(code && Object.hasOwn(titles,code)) {
    const names=Array.from(text.matchAll(/‘([^’]+)’/g),m=>m[1])
    if(code==='duplicate_edge') return titles[code]+' · '+text.split(' 연결이')[0]
    return [titles[code],names.join(' → ')].filter(Boolean).join(' · ')
  }
  if(text.startsWith('Archify에서 구조')) return '원본 전용 속성 · 좌표·테마·경계·카드·세부 관계·근거'
  if(text.startsWith('셀과 연결을')) return '자동 재배치 · 좌표·중첩·도형·서식·링크 대조 필요'
  if(text.startsWith('내장 Flow와')) return '내장 문법 불일치 · 현재 XML 우선'
  if(text.startsWith('빈 페이지')) return '빈 페이지'
  if(text.includes('원본 형식 반영 불가')) return '원본 형식 반영 불가 · 프로젝트 저장 필요'
  if(text.includes('원문의 분기')||text.includes('구조 분석이 제한')) return '부분 분석 · 분기·그룹·주석 확인'
  if(text.includes('참조한 원문 행이 없어')) return '원문 행 누락 · 근거 미검증'
  if(text.includes('기존 페이지의 문법이 비어')) return '기존 페이지 문법 누락'
  if(text.includes('원문 형식과')) return '원문 형식 불일치'
  if(text.includes('내보낸 페이지와')) return '내보내기 전후 페이지 불일치'
  if(text.includes('압축')) return text.endsWith('다.')?'압축 페이지 해제 실패':text
  if(text.includes('중복') && text.includes('ID')) return text.endsWith('다.')?'ID 중복':text
  if(text.includes('내장 Flow가')) return '내장 문법 포함 · 새 draw.io 저장 필요'
  if(text.includes('복잡한 HTML')) return '라벨 위치 불명확 · 원본 수정 차단'
  if(text.includes('원본 JSON에는')||text.includes('원본 draw.io에는')) return '구조·서식 변경 · 원본 수정 차단'
  if(text.includes('원본의 페이지 구성')) return '페이지 이름·구성 변경 · 원본 수정 차단'
  return text
}
export function issueDetail(d:Diagnostic) {
  if(!d.code) return (d.line?d.line+'행 · ':'')+issueTitle(d.message)
  const target=d.from && d.to ? d.from+' → '+d.to : d.node
  return [issueTitle(d.message,d.code), target, d.line?d.line+'행':'',d.source?'원문 '+d.source+'행':''].filter(Boolean).join(' · ')
}
