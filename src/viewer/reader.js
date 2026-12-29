const $ = id => document.getElementById(id)
const [diagram,warnings] = JSON.parse($('model').textContent)
const {nodes,edges,groups,kind,title} = diagram
const byId = new Map(nodes.map(n=>[n.id,n]))
const main = document.querySelector('main')
const svg = $('viewport').firstElementChild
const original = svg.cloneNode(true)
const box = svg.viewBox.baseVal
const glyphs = new Map([...svg.querySelectorAll('g[data-id]')].map(g=>[g.dataset.id,g]))
// The Rust scene emits one top-level unfilled path per edge in source order.
// Never attach identities to a different or incomplete set of paths.
// A 2.5D scene keeps the same children one level deeper, on its projected plane.
const routes = root => [...(root.querySelector(':scope > [data-flow-plane]') ?? root).querySelectorAll(':scope > path[fill="none"]')]
const paths = routes(svg)
if(paths.length !== edges.length) paths.length = 0
const narrow = matchMedia('(max-width:880px)')
const reduced = matchMedia('(prefers-reduced-motion:reduce)')
const label = id => byId.get(id)?.label || id
const rel = e => [label(e.from),label(e.to)].join(' → ') + (e.label ? ' · '+e.label : '')
const words = new Map(Object.entries({
  flow:'업무 흐름',mindmap:'마인드맵',architecture:'아키텍처',sequence:'시퀀스',swimlane:'스윔레인',
  network:'네트워크',class:'클래스',dataflow:'데이터 흐름',lifecycle:'상태 전이',tree:'트리',
  timeline:'타임라인',waterfall:'워터폴',start:'시작',task:'업무',end:'종료',decision:'조건',
  input:'입력',output:'출력',security:'보안',transform:'변환',emphasis:'강조',active:'진행',
  waiting:'대기',success:'성공',failure:'실패',retry:'재시도',timeout:'시간 초과',
  actor:'참여자',gateway:'게이트웨이',service:'서비스',database:'데이터베이스',client:'클라이언트',
  span:'구간',alert:'경보',recovery:'복구',action:'조치',change:'변경',contains:'포함',
  ok:'정상',error:'오류',observed:'관측',measured:'측정',illustrative:'예시',normal:'연결',sync:'동기',async:'비동기',message:'메시지',step:'단계',state:'상태',event:'이벤트'
}))
const nameOf = k => words.get(k) || k.toUpperCase()
const add = (parent,tag,text) => {
  const el = document.createElement(tag)
  el.textContent = text
  parent.append(el)
  return el
}
const button = (parent,text,action) => {
  const el = add(parent,'button',text)
  el.onclick = action
  return el
}
let noticeTimer
function notice(text) {
  $('notice').textContent = text
  $('notice').hidden = false
  clearTimeout(noticeTimer)
  noticeTimer = setTimeout(()=> $('notice').hidden = true,3200)
}
document.querySelector('h1').textContent = title
$('type').textContent = diagram.view?.family ?? nameOf(kind)
$('counts').textContent = diagram.view
  ? '문장 '+diagram.view.records.length+' · 필드 '+diagram.view.records.reduce((sum,r)=>sum+r.fields.length,0)
  : '항목 '+nodes.length+' · 연결 '+edges.length
if(warnings.length) {
  $('checks').hidden = false
  $('checks').firstElementChild.textContent = '검토 사항 '+warnings.length+'건 보기'
  for(const w of warnings) add($('checks').lastElementChild,'p',w.line+'행 · '+w.message)
}

// The minimap and exported highlights use the actual authored geometry.
const radar = $('radar')
radar.setAttribute('viewBox',svg.getAttribute('viewBox'))
function mapRect(x,y,w,h,fill) {
  const el = document.createElementNS(svg.namespaceURI,'rect')
  for(const [key,value] of Object.entries({x,y,width:w,height:h,fill})) el.setAttribute(key,value)
  radar.append(el)
  return el
}
function toScene(el,point) {
  for(;el!==svg;el=el.parentNode) point = point.matrixTransform(el.transform.baseVal.consolidate()?.matrix)
  return point
}
function bounds(g) {
  const b = g.getBBox()
  const corners = [[0,0],[1,0],[0,1],[1,1]].map(([u,v])=>toScene(g,new DOMPoint(b.x+u*b.width,b.y+v*b.height)))
  const xs = corners.map(p=>p.x), ys = corners.map(p=>p.y)
  const x = Math.min(...xs), y = Math.min(...ys)
  return {x,y,w:Math.max(...xs)-x,h:Math.max(...ys)-y}
}
const geometry = new Map()
for(const [id,g] of glyphs) {
  const b = bounds(g)
  geometry.set(id,b)
  mapRect(b.x,b.y,b.w,b.h,'var(--muted)')
}
const windowBox = mapRect(0,0,0,0,'#059a821e')
windowBox.setAttribute('stroke','var(--teal)')
windowBox.setAttribute('vector-effect','non-scaling-stroke')
let scale=1,left=0,top=0
function camera() {
  $('viewport').style.transform = 'translate('+left+'px,'+top+'px) scale('+scale+')'
  $('zoom').textContent = Math.round(scale*100)+'%'
  const depth=scale<1?'map':scale>=1.75?'full':'read'
  if(document.body.dataset.depth!==depth) document.body.dataset.depth=depth
  $('zoom').title = (scale<1?'전체':scale>=1.75?'상세':'기본')+' · 원래 크기'
  const width = main.clientWidth/scale, height = main.clientHeight/scale
  radar.style.display = width>=box.width && height>=box.height ? 'none' : ''
  for(const [k,v] of Object.entries({x:box.x-left/scale,y:box.y-top/scale,width,height})) windowBox.setAttribute(k,v)
}
function frame(id) {
  const b = geometry.get(id)
  const w = main.clientWidth, h = Math.max(60,main.clientHeight-($('stage').ariaPressed==='true'?118:62))
  scale = Math.min((w-12)/(b?b.w+50:box.width),(h-8)/(b?b.h+60:box.height),b?1.6:1.25)
  left = w/2 - scale*(b ? b.x+b.w/2-box.x : box.width/2)
  top = h/2 - scale*(b ? b.y+b.h/2-box.y : box.height/2)
  camera()
}
function zoom(to,x=main.clientWidth/2,y=main.clientHeight/2) {
  const next = Math.max(.001,Math.min(6,to))
  left = x-(x-left)*next/scale
  top = y-(y-top)*next/scale
  scale = next
  camera()
}
$('plus').onclick = ()=>zoom(scale*1.25)
$('minus').onclick = ()=>zoom(scale/1.25)
$('zoom').onclick = ()=>zoom(1)
$('fit').onclick = ()=>frame()
main.onwheel = e=>{
  e.preventDefault()
  zoom(scale*Math.exp(-Math.sign(e.deltaY)*.14),e.clientX-main.offsetLeft,e.clientY-main.offsetTop)
}
const fingers = new Map()
const distance = ()=> {
  const [a,b] = fingers.values()
  return Math.hypot(a.x-b.x,a.y-b.y)
}
let moved = false
main.onpointerdown = e=>{
  if(e.button!==0) return
  if(!fingers.size) moved=false
  fingers.set(e.pointerId,e)
  e.target.setPointerCapture(e.pointerId)
}
main.onpointermove = e=>{
  const old = fingers.get(e.pointerId)
  if(!old) return
  const dx=e.x-old.x, dy=e.y-old.y
  if(!moved && Math.hypot(dx,dy)<4) return
  moved=true
  const before = fingers.size===2 && distance()
  fingers.set(e.pointerId,e)
  if(before) {
    const [a,b] = fingers.values()
    zoom(scale*distance()/before,(a.x+b.x)/2-main.offsetLeft,(a.y+b.y)/2-main.offsetTop)
  } else { left+=dx; top+=dy; camera() }
}
main.onpointerup = main.onpointercancel = e=>fingers.delete(e.pointerId)
main.onclick = e=>{
  if(moved && e.detail) return
  const item = e.target.closest('[data-id],[data-index],[data-hit]')
  if(item?.dataset.id) go({node:item.dataset.id})
  else if(item) go({edge:item.dataset.index??item.dataset.hit})
  else go({})
}
function interactive(el,text) {
  el.setAttribute('role','button')
  el.setAttribute('tabindex','0')
  el.setAttribute('aria-label',text)
  el.onkeydown = e=>{
    if(e.key==='Enter'||e.key===' ') {
      e.preventDefault()
      el.dispatchEvent(new MouseEvent('click',{bubbles:true}))
    }
  }
}
for(const [id,g] of glyphs) interactive(g,label(id))
paths.forEach((path,i)=>{
  // A wide transparent hit area keeps thin connectors usable on touchscreens.
  const hit=document.createElementNS(svg.namespaceURI,'path')
  hit.dataset.hit=i
  hit.setAttribute('d',path.getAttribute('d'))
  hit.setAttribute('class','hit')
  path.before(hit)
  path.dataset.index = i
  interactive(path,rel(edges[i]))
})

function panel(open) {
  document.body.classList.toggle('closed',!open)
  $('menu').ariaExpanded=String(open)
}
$('menu').onclick = ()=> panel(document.body.classList.contains('closed'))
panel(!narrow.matches)
const typeCounts = new Map()
for(const [type,rows] of [['node',nodes],['edge',edges]]) {
  for(const row of rows) {
    const key=type+'-'+row.kind
    typeCounts.set(key,(typeCounts.get(key)||0)+1)
  }
}
for(const [key,count] of typeCounts) {
  const text=(key.startsWith('node-')?'항목':'연결')+' · '+nameOf(key.slice(5))+' ('+count+')'
  $('lens').add(new Option(text,key))
}
function nodeButton(parent,id) {
  const n=byId.get(id)
  const b=button(parent,'',()=>{go({node:id});frame(id);if(narrow.matches)panel(false)})
  b.dataset.kind=n.kind
  const info=add(b,'span',n.label)
  add(info,'small',[id,n.owner,...n.details].filter(Boolean).join(' · '))
  add(b,'small',nameOf(n.kind))
}
function edgeButton(parent,i) {
  const b=button(parent,rel(edges[i]),()=>go({edge:i}))
  b.dataset.kind='edge'
}
function find() {
  const q=$('search').value.toLowerCase().trim()
  const k=$('lens').value
  const match = (...fields)=>fields.join(' ').toLowerCase().includes(q)
  const hits = nodes.filter(n=>(!k||k==='node-'+n.kind) && match(n.label,n.id,n.owner,n.kind,...n.details))
  const links = edges.flatMap((e,i)=>(!k||k==='edge-'+e.kind) && match(rel(e),e.kind,e.from,e.to)?[i]:[])
  $('list').replaceChildren()
  $('result').textContent = q||k?'검색 결과 '+(hits.length+links.length)+'건':'항목 목록'
  $('reset').hidden = !q&&!k
  $('lensLink').hidden = !k||!!q
  for(const n of hits) nodeButton($('list'),n.id)
  if(links.length) add($('list'),'h2','연결 목록')
  for(const i of links) edgeButton($('list'),i)
  const ids=hits.map(n=>n.id)
  for(const i of links) ids.push(edges[i].from,edges[i].to)
  highlight(q||k?{ids:new Set(ids),links:new Set(links)}:null)
}
$('search').oninput = find
$('lens').onchange = ()=>go($('lens').value?{lens:$('lens').value}:{})
$('reset').onclick = ()=>{ $('search').value=''; go({}) }
$('back').onclick = ()=>go({})
$('lensLink').onclick=$('link').onclick=async ()=>{
  let url
  const template=document.documentElement.dataset.readingLinkTemplate
  try {
    if(template===undefined) {
      url=new URL(location.href)
      url.search=''
    } else if(template.split('{state}').length===2) {
      url=new URL(template.replace('{state}',encodeURIComponent(location.hash.slice(1))))
    }
    if(!url||!['http:','https:','file:'].includes(url.protocol)||url.username||url.password) throw new Error()
  } catch { return notice('이 환경에서는 링크를 복사할 수 없습니다.') }
  try { await navigator.clipboard.writeText(url.href); notice('현재 선택 링크를 복사했습니다.') }
  catch { prompt('현재 선택 링크',url.href) }
}

// Breadth-first traversal is over authored relationships only. In reach
// mode keep every traversed edge, including cross-edges and cycles.
function walk(start,reverse,target) {
  const ids=new Set([start]), links=new Set(), parent=new Map()
  for(const id of ids) {
    for(const [i,e] of edges.entries()) {
      const [a,b]=reverse?[e.to,e.from]:[e.from,e.to]
      if(a!==id) continue
      links.add(i)
      if(ids.has(b)) continue
      ids.add(b)
      parent.set(b,i)
      if(b===target) {
        const route=[], ordered=[b]
        for(let t=b;t!==start;) {
          const j=parent.get(t)
          route.unshift(j)
          t=edges[j].from
          ordered.unshift(t)
        }
        return {ids:new Set(ordered),links:new Set(route)}
      }
    }
  }
  return target?null:{ids,links}
}
let selection
function highlight(set,focus) {
  for(const [id,g] of glyphs) {
    g.classList.toggle('dim',!!set&&!set.ids.has(id))
    g.classList.toggle('hot',id===focus)
  }
  paths.forEach((p,i)=>{
    p.classList.toggle('dim',!!set&&!set.links.has(i))
    p.classList.toggle('hot',!!set&&set.links.has(i))
  })
}
function focus(n,state) {
  const {id}=n
  const facts=$('facts')
  const group=groups.find(g=>g.id===n.group)
  add(facts,'small',[nameOf(n.kind),id,group?.label].filter(Boolean).join(' · '))
  add(facts,'h3',n.label)
  add(facts,'p','문법 '+n.line+'행'+(n.source?' · 원문 '+n.source+'행':''))
  const prop=n.properties
  if(prop['flow.evidence']) {
    const time=kind==='waterfall' ? prop['flow.start']+' – '+prop['flow.end']+' '+prop['flow.unit'] : prop['flow.at']
    add(facts,'p',nameOf(prop['flow.evidence'])+' · '+time)
  }
  if(n.owner) add(facts,'p','담당 · '+n.owner)
  for(const detail of n.details) add(facts,'p',detail)
  for(const [k,v] of Object.entries(n.properties)) {
    if(!k.includes('.')) add(facts,'p',k+' · '+v)
  }
  if(!edges.length) { highlight({ids:new Set([id]),links:new Set()},id); return }
  const mode=state.get('reach'), target=state.get('to')
  if(mode==='up'||mode==='down'||(target!==id&&byId.has(target))) {
    const set=walk(id,mode==='up',target)
    add(facts,'h2',target?'경로 찾기':mode==='up'?'앞쪽 연결 범위':'뒤쪽 연결 범위')
    if(set?.links.size) {
      selection={...set,text:target?'경로 · '+n.label+' → '+label(target):(mode==='up'?'앞쪽 연결 · ':'뒤쪽 연결 · ')+n.label}
      add(facts,'p','항목 '+set.ids.size+'개 · 연결 '+set.links.size+'개')
      for(const i of set.links) edgeButton(facts,i)
    } else add(facts,'p',target?'선택한 방향으로 연결된 경로가 없습니다.':'이 방향의 연결이 없습니다.')
    highlight(selection||{ids:new Set([id]),links:new Set()},id)
    button(facts,'‹ 항목 상세',()=>go({node:id}))
    return
  }
  const ids=new Set([id]), links=new Set()
  add(facts,'h2','연결 범위')
  const row=add(facts,'div','')
  row.className='row'
  for(const [side,caption] of [['up','앞쪽 전체'],['down','뒤쪽 전체']]) {
    button(row,caption,()=>go({node:id,reach:side}))
  }
  const route=add(facts,'select','')
  route.setAttribute('aria-label','도착 항목 선택')
  route.add(new Option('경로 찾기 · 도착 항목 선택',''))
  for(const to of nodes) if(to.id!==id) route.add(new Option(to.label+' · '+to.id,to.id))
  route.onchange=()=>{ if(route.value) go({node:id,to:route.value}) }
  for(const side of ['to','from']) {
    const related=edges.flatMap((e,i)=>e[side]===id?[i]:[])
    if(!related.length) continue
    add(facts,'h2',side==='to'?'들어오는 연결':'나가는 연결')
    for(const i of related) {
      ids.add(edges[i].from).add(edges[i].to)
      links.add(i)
      edgeButton(facts,i)
    }
  }
  highlight({ids,links},id)
}
function refresh(scroll=true) {
  const state=new URLSearchParams(location.hash.slice(1))
  const n=byId.get(state.get('node'))
  const key=state.get('edge')
  const e=key!==null && /^\d+$/.test(key) && edges[key]
  const facts=$('facts')
  facts.replaceChildren()
  selection=null
  $('overview').hidden=!!(n||e)
  $('details').hidden=!(n||e)
  if(n) focus(n,state)
  else if(e) {
    add(facts,'small',nameOf(e.kind)+' · 문법 '+e.line+'행')
    add(facts,'h3',e.label||'연결 정보')
    for(const side of ['from','to']) {
      add(facts,'h2',side==='from'?'출발':'도착')
      nodeButton(facts,e[side])
    }
    highlight({ids:new Set([e.from,e.to]),links:new Set([Number(key)])})
  } else {
    $('lens').value=state.get('lens')||''
    find()
  }
  document.querySelector('[data-export=selection]').disabled=!selection
  if(scroll) $('panel').scrollTop=0
  const current=n?.label||(e&&rel(e))
  $('caption').textContent=current||''
  $('caption').hidden=!current||(!presenting&&!timer)
  if(!presenting&&!timer&&(n||e||state.has('lens'))) panel(true)
}
function go(params,automatic=false) {
  if(!automatic) stop()
  const hash=new URLSearchParams(params).toString()
  try { history.replaceState(null,'',hash?'#'+hash:location.href.split('#')[0]) }
  catch { location.hash=hash }
  refresh()
}
window.onhashchange=()=>{ stop(); refresh() }

function theme(dark) {
  document.documentElement.classList.toggle('dark',dark)
  $('theme').ariaPressed=String(dark)
  svg.classList.toggle('reverse',dark!==(diagram.theme==='dark'))
}
$('theme').onclick=()=>theme($('theme').ariaPressed!=='true')
theme(diagram.theme==='dark'||matchMedia('(prefers-color-scheme:dark)').matches)
$('guide').onclick=()=>$('help').showModal()

const steps=kind==='sequence'&&edges.length
  ? edges.map((_,edge)=>({edge}))
  : [...nodes].sort((a,b)=>(Number(a.properties['flow.start'])||0)-(Number(b.properties['flow.start'])||0)).map(n=>({node:n.id}))
let index=-1,timer=0,presenting=false
function step(i) {
  if(i>=steps.length||i<0) return
  index=i
  $('step').value=(i+1)+' / '+steps.length
  go(steps[i],true)
  if(steps[i].node && Math.min(main.clientWidth/box.width,main.clientHeight/box.height)<.65) frame(steps[i].node)
}
function stop() {
  clearInterval(timer)
  timer=0
  $('play').textContent='▶'
  $('play').ariaPressed='false'
  if(!presenting) $('caption').hidden=true
}
$('step').value='0 / '+steps.length
if(!steps.length) for(const id of ['prev','next','play','stage']) $(id).disabled=true
$('prev').onclick=()=>{ stop();step(index<1?0:index-1) }
$('next').onclick=()=>{ stop();step(index+1) }
$('play').onclick=()=>{
  if(timer) return stop()
  $('play').ariaPressed='true'
  $('play').textContent='Ⅱ'
  timer=setInterval(()=>index===steps.length-1 ? stop() : step(index+1),2400)
  step(index>=steps.length-1?0:index+1)
  panel(false)
}
$('stage').onclick=()=>{
  stop()
  presenting=!presenting
  $('stage').ariaPressed=String(presenting)
  $('stage').textContent=presenting?'발표 종료':'발표'
  panel(!presenting&&!narrow.matches)
  if(presenting) step(Math.max(index,0))
  else go({})
  frame()
}
function updateMotion() {
  svg.querySelectorAll('.pulse').forEach(el=>el.remove())
  $('motion').disabled=!paths.length||reduced.matches
  if($('motion').disabled||document.hidden||$('motion').ariaPressed!=='true') return
  paths.forEach((p,i)=>{
    const pulse=p.cloneNode(false)
    for(const attr of pulse.getAttributeNames()) if(attr!=='d') pulse.removeAttribute(attr)
    pulse.setAttribute('class','pulse')
    pulse.setAttribute('aria-hidden','true')
    pulse.setAttribute('pathLength','100')
    p.after(pulse)
    pulse.animate([{strokeDashoffset:'12'},{strokeDashoffset:'-100'}],
      {duration:1900,iterations:Infinity,delay:(i%8)*190})
  })
}
// Save only a UI preference. Sandboxed frames can reject storage access.
try { if(localStorage.getItem('flow.viewer.motion')==='on') $('motion').ariaPressed='true' } catch {}
$('motion').onclick=()=>{
  $('motion').ariaPressed=String($('motion').ariaPressed!=='true')
  try {
    if($('motion').ariaPressed==='true') localStorage.setItem('flow.viewer.motion','on')
    else localStorage.removeItem('flow.viewer.motion')
  } catch {}
  updateMotion()
}
reduced.onchange=updateMotion
document.onvisibilitychange=()=>{ if(document.hidden) stop(); updateMotion() }
document.addEventListener('click',e=>{if(!e.target.closest('#exports')) $('exports').open=false})
document.onkeydown=e=>{
  if(e.ctrlKey||e.metaKey||e.altKey||$('help').open) return
  if(e.key==='Escape') {
    if($('exports').open) $('exports').open=false
    else if(presenting) $('stage').click()
    else { $('search').value='';go({});panel(!narrow.matches) }
    return
  }
  if(e.target.matches('input,select')) return
  if(e.key==='/') {
    e.preventDefault()
    go({})
    panel(true)
    $('search').focus()
  }
  const id=new Map([['?','guide'],['arrowright','next'],['arrowleft','prev'],['+','plus'],['=','plus'],['-','minus'],['0','fit'],['p','stage']]).get(e.key.toLowerCase())
  if(id) { e.preventDefault(); $(id).click() }
}
narrow.onchange=()=>panel(!narrow.matches&&!presenting)
new ResizeObserver(()=>frame()).observe(main)
updateMotion()
refresh()
frame()
