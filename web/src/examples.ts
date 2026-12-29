import { formatOf } from './flow'
import settlement from '../../examples/advanced/settlement.flow?raw'
import capital from '../../examples/advanced/capital.flow?raw'
import review from '../../examples/advanced/review.flow?raw'
import procurement from '../../examples/advanced/procurement.flow?raw'
import approval from '../../examples/easy/approval.flow?raw'
import resubmit from '../../examples/easy/resubmit.flow?raw'
import rules from '../../examples/commerce/rules.flow?raw'
import localOrder from '../../examples/commerce/local-order.flow?raw'
import atlas from '../../examples/commerce/atlas.flow?raw'
import checkout from '../../examples/commerce/checkout.flow?raw'
import orders from '../../examples/commerce/orders.flow?raw'
import easyFirstFlow from '../../examples/easy/first.flow?raw'
import easyPurchaseFlow from '../../examples/easy/purchase.flow?raw'
import easyLoopFlow from '../../examples/easy/loop.flow?raw'
import easyTopicsFlow from '../../examples/easy/topics.flow?raw'
import easyMessagesFlow from '../../examples/easy/messages.flow?raw'
import easyArchitectureFlow from '../../examples/easy/architecture.flow?raw'
import easyDataflowFlow from '../../examples/easy/dataflow.flow?raw'
import easyLifecycleFlow from '../../examples/easy/lifecycle.flow?raw'
import easyTreeFlow from '../../examples/easy/tree.flow?raw'
import easyTimelineFlow from '../../examples/easy/timeline.flow?raw'
import easyWaterfallFlow from '../../examples/easy/waterfall.flow?raw'
import delivery from '../../examples/easy/delivery.flow?raw'
import purchaseFlow from '../../examples/purchase.flow?raw'
import systemFlow from '../../examples/system.flow?raw'
import sequenceFlow from '../../examples/sequence.flow?raw'
import presetsErdFlow from '../../examples/presets/erd.flow?raw'
import presetsClassFlow from '../../examples/presets/class.flow?raw'
import presetsC4Flow from '../../examples/presets/c4.flow?raw'
import presetsArchitectureFlow from '../../examples/presets/architecture.flow?raw'
import presetsMlFlow from '../../examples/presets/ml.flow?raw'
import presetsSysmlFlow from '../../examples/presets/sysml.flow?raw'
import presetsBpmnFlow from '../../examples/presets/bpmn.flow?raw'
import presetsNetworkFlow from '../../examples/presets/network.flow?raw'
import presetsSwimlaneFlow from '../../examples/presets/swimlane.flow?raw'
import advancedApprovalFlow from '../../examples/advanced/approval.flow?raw'
import compatOrderMmd from '../../examples/compat/order.mmd?raw'
import compatReviewMmd from '../../examples/compat/review.mmd?raw'
import compatOrderPuml from '../../examples/compat/order.puml?raw'
import compatReviewPuml from '../../examples/compat/review.puml?raw'
import galleryArchiveMmd from '../../examples/gallery/archive.mmd?raw'
import galleryVolumeMmd from '../../examples/gallery/volume.mmd?raw'
import galleryDeadlinesPuml from '../../examples/gallery/deadlines.puml?raw'
import galleryRequestPuml from '../../examples/gallery/request.puml?raw'

export const starters = [
  { name: '쉬운 문법 · 구매 승인', flow: easyFirstFlow },
  { name: '2.5D · 온라인 주문과 배송', flow: delivery },
  { name: '실무 · 데이터센터 증설 결재 14단계', flow: capital },
  { name: '실무 · 협력사 정산 16단계와 공통 반려처', flow: settlement },
  { name: '실무 · 지출 결재 4단계와 반려 경로', flow: review },
  { name: '실무 · 다단계 결재부터 정산까지', flow: procurement },
  { name: 'English · Purchase request', flow: approval },
  { name: 'English · Revise and resubmit', flow: resubmit },
  { name: '커머스 · 재고와 결제 분기', flow: rules },
  { name: '커머스 · 로컬 AI 주문 예제', flow: localOrder },
  { name: '커머스 · 주문 시스템 전체 구조', flow: atlas },
  { name: '커머스 · 결제 승인부터 출고까지', flow: checkout },
  { name: '커머스 · 주문 데이터 모델', flow: orders },
  { name: '쉬운 문법 · 보완 후 재요청', flow: easyPurchaseFlow },
  { name: '쉬운 문법 · 민원 보완 반복', flow: easyLoopFlow },
  { name: '쉬운 문법 · 정보시스템 기획', flow: easyTopicsFlow },
  { name: '쉬운 문법 · 견적 요청', flow: easyMessagesFlow },
  { name: '쉬운 문법 · 구매 서비스', flow: easyArchitectureFlow },
  { name: '쉬운 문법 · 업무 문서 처리', flow: easyDataflowFlow },
  { name: '쉬운 문법 · 결재 상태', flow: easyLifecycleFlow },
  { name: '쉬운 문법 · 기관 업무', flow: easyTreeFlow },
  { name: '쉬운 문법 · 결제 서비스 복구', flow: easyTimelineFlow },
  { name: '쉬운 문법 · 주문 처리 시간', flow: easyWaterfallFlow },
  { name: '구매 승인 프로세스', flow: purchaseFlow },
  { name: '정보시스템 구축', flow: systemFlow },
  { name: '구매 요청 처리', flow: sequenceFlow },
  { name: 'ERD · 구매 데이터', flow: presetsErdFlow },
  { name: 'UML · 클래스', flow: presetsClassFlow },
  { name: 'C4 · 시스템 구성', flow: presetsC4Flow },
  { name: '아키텍처 · 기관 문서 분석', flow: presetsArchitectureFlow },
  { name: 'ML · 학습 모델', flow: presetsMlFlow },
  { name: 'SysML · 요구사항', flow: presetsSysmlFlow },
  { name: 'BPMN · 지출 승인', flow: presetsBpmnFlow },
  { name: '네트워크 · 업무망', flow: presetsNetworkFlow },
  { name: '스윔레인 · 계약 검토', flow: presetsSwimlaneFlow },
  { name: '구매 승인 통제', flow: advancedApprovalFlow },
  { name: 'Mermaid · 구매 승인', flow: compatOrderMmd },
  { name: 'Mermaid · 결재 요청', flow: compatReviewMmd },
  { name: 'PlantUML · 구매 승인', flow: compatOrderPuml },
  { name: 'PlantUML · 결재 요청', flow: compatReviewPuml },
  { name: 'Mermaid · 민원 접수', flow: galleryArchiveMmd },
  { name: 'Mermaid · 월별 처리 현황', flow: galleryVolumeMmd },
  { name: 'PlantUML · 이관 일정', flow: galleryDeadlinesPuml },
  { name: 'PlantUML · 문서 구조', flow: galleryRequestPuml },
].map(item => ({ ...item, format: formatOf(item.flow) }))

export function initialFlow() {
  switch (new URLSearchParams(location.search).get('example')) {
    case 'delivery': return delivery
    case 'capital': return capital
    case 'settlement': return settlement
    case 'review': return review
    case 'procurement': return procurement
    case 'approval': return approval
    case 'resubmit': return resubmit
    case 'rules': return rules
    case 'local-order': return localOrder
    case 'atlas': return atlas
    case 'checkout': return checkout
    case 'orders': return orders
    case 'purchase': return easyPurchaseFlow
    case 'first': return easyFirstFlow
    default: return review
  }
}
