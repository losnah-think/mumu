import {useRef} from 'react'
import {X} from 'lucide-react'
import type {StructuredView} from './flow'

type Props = {
  scene:StructuredView['scene']
  selected:string
  select:(key:string)=>void
  apply:(id:string,value:string)=>void
}
const types:Record<string,string>={rect:'사각형',text:'문구',circle:'원',ellipse:'타원',path:'경로',line:'직선',polygon:'다각형',polyline:'꺾은선'}
const clamp=(v:number,n:number)=>Math.round(Math.min(n,Math.max(-n,v)))
const hex=(v:string)=>/^#[0-9a-f]{6}$/i.test(v)

export function ShapeTargets({scene,selected,select,apply}:Props){
  const start=useRef<DOMPoint|null>(null)
  return <svg className="source-overlay object-targets" viewBox={scene.bounds.join(' ')}>
    {scene.shapes.map(s=>{
      const [x,y,w,h]=s.bounds
      const move=(dx:number,dy:number)=>{
        const a=clamp(s.dx+dx,80),b=clamp(s.dy+dy,50)
        if(a!==s.dx||b!==s.dy)apply(s.id,[s.line&&hex(s.color)?s.color:'auto',a,b].join(' '))
      }
      return <rect key={s.key} data-object={s.key} role="button" tabIndex={selected===s.key?0:-1}
        aria-label={(types[s.kind]||s.kind)+' '+s.key+' 선택'} aria-pressed={selected===s.key}
        x={x-Math.max(0,6-w)/2} y={y-Math.max(0,6-h)/2} width={Math.max(w,6)} height={Math.max(h,6)}
        onKeyDown={e=>{
          const d=e.shiftKey?10:1
          if(!e.key.startsWith('Arrow'))return
          e.preventDefault()
          move(e.key==='ArrowLeft'?-d:e.key==='ArrowRight'?d:0,e.key==='ArrowUp'?-d:e.key==='ArrowDown'?d:0)
        }}
        onPointerDown={e=>{
          if(e.button!==0||!e.isPrimary)return
          e.stopPropagation()
          e.currentTarget.setPointerCapture(e.pointerId)
          start.current=new DOMPoint(e.clientX,e.clientY)
        }}
        onPointerMove={e=>{
          if(!start.current || !e.currentTarget.hasPointerCapture(e.pointerId))return
          const m=e.currentTarget.ownerSVGElement?.getScreenCTM()
          if(!m)return
          const delta=new DOMPoint(e.clientX-start.current.x,e.clientY-start.current.y,0,0).matrixTransform(m.inverse())
          e.currentTarget.setAttribute('transform','translate('+(clamp(s.dx+delta.x,80)-s.dx)+' '+(clamp(s.dy+delta.y,50)-s.dy)+')')
        }}
        onPointerCancel={e=>{start.current=null;e.currentTarget.removeAttribute('transform')}}
        onPointerUp={e=>{
          if(!start.current||!e.currentTarget.hasPointerCapture(e.pointerId))return
          const m=e.currentTarget.ownerSVGElement?.getScreenCTM()
          const delta=new DOMPoint(e.clientX-start.current.x,e.clientY-start.current.y,0,0)
          start.current=null
          e.currentTarget.removeAttribute('transform')
          select(s.key)
          e.currentTarget.focus()
          if(m && Math.hypot(delta.x,delta.y)>=4){
            const pt=delta.matrixTransform(m.inverse())
            move(pt.x,pt.y)
          }
        }}/>
    })}
  </svg>
}

export function ShapePanel({scene,selected,select,apply}:Props) {
  const shape=scene.shapes.find(o=>o.key===selected)
  if(!shape)return null
  const initial=hex(shape.color)?shape.color.toLowerCase():'#213954'
  return <aside aria-label="개별 도형 편집" className="inspect source-panel">
    <div className="row"><strong>도형 편집</strong><button className="icon" aria-label="도형 편집 닫기" onClick={()=>select('')}><X/></button></div>
    <label>도형 선택
      <select value={selected} onChange={e=>select(e.target.value)}>
        {scene.shapes.map((o,i)=><option key={o.key} value={o.key}>{i+1} · {types[o.kind]||o.kind} {o.label.slice(0,48)}</option>)}
      </select>
    </label>
    <form key={shape.id} onSubmit={e=>{
      e.preventDefault()
      const data=new FormData(e.currentTarget)
      const color=String(data.get('color'))
      apply(shape.id,[color===initial&&!shape.line?'auto':color,data.get('x'),data.get('y')].join(' '))
    }}>
      <label>{shape.channel==='stroke'?'선 색상':shape.kind==='text'?'문구 색상':'채우기 색상'}
        <input type="color" name="color" defaultValue={initial}/>
      </label>
      <div className="row">
        <label>가로 이동<input type="number" name="x" defaultValue={shape.dx} min="-80" max="80" required/></label>
        <label>세로 이동<input type="number" name="y" defaultValue={shape.dy} min="-50" max="50" required/></label>
      </div>
      <small>가로 ±80 · 세로 ±50 · 캔버스 내부 이동</small>
      <div className="row">
        <button className="link" type="button" disabled={!shape.line} onClick={()=>apply(shape.id,'reset')}>도형 초기화</button>
        <button className="primary">적용</button>
      </div>
    </form>
    <small>도형별 조정 저장 · Flow 및 프로젝트<br/>원문 복원 시 조정값 제외</small>
  </aside>
}
