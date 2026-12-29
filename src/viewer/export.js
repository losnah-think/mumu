// Exports start from the untouched SVG captured before viewer interaction.
const serial = root => new XMLSerializer().serializeToString(root)
function save(blob,name) {
  const a=document.createElement('a')
  a.href=URL.createObjectURL(blob)
  a.download='mumu-'+name
  a.click()
  setTimeout(()=>URL.revokeObjectURL(a.href),30000)
}
function picture(set,dual) {
  const root=original.cloneNode(true)
  if(dual) {
    const style=document.createElementNS(svg.namespaceURI,'style')
    const inverse=diagram.theme==='dark'?'light':'dark'
    style.textContent='@media (prefers-color-scheme:'+inverse+'){ :root { filter:invert(1) hue-rotate(180deg) } }'
    root.append(style)
  }
  if(set) {
    for(const g of root.querySelectorAll('g[data-id]')) if(!set.ids.has(g.dataset.id)) g.setAttribute('opacity','.2')
    if(paths.length) routes(root).forEach((p,i)=>{
      if(set.links.has(i)) {
        p.setAttribute('stroke','#084CB5')
        p.setAttribute('stroke-width','3.8')
      } else p.setAttribute('opacity','.2')
    })
  }
  return new Blob([serial(root)],{type:'image/svg+xml'})
}
function canvasBlob(canvas,type) {
  return new Promise((resolve,reject)=>canvas.toBlob(blob=>{
    if(blob?.type===type) resolve(blob)
    else reject(new Error('이 브라우저에서 크기 또는 형식을 지원하지 않습니다.'))
  },type,.95))
}
const webm='video/webm'
const videoButton=document.querySelector('[data-export=webm]')
videoButton.disabled=!window.MediaRecorder?.isTypeSupported(webm)||!HTMLCanvasElement.prototype.captureStream
document.querySelector('[data-export=copy]').disabled=!window.ClipboardItem||!navigator.clipboard?.write
async function record(canvas,draw) {
  const stream=canvas.captureStream(24)
  try {
    const recorder=new MediaRecorder(stream,{mimeType:webm})
    const chunks=[]
    const done=new Promise((resolve,reject)=>{
      recorder.ondataavailable=e=>chunks.push(e.data)
      recorder.onstop=()=>resolve(new Blob(chunks,{type:webm}))
      recorder.onerror=e=>reject(e.error)
    })
    const total=paths.length||steps.length
    const duration=Math.min(30000,Math.max(total*1000,4000))
    const start=performance.now()
    let tick,interrupted=false
    try {
      recorder.start()
      tick=setInterval(()=>{
        const t=(performance.now()-start)/duration
        if(t>=1||document.hidden) {
          interrupted=document.hidden
          recorder.stop()
          clearInterval(tick)
        } else draw(t*total)
      },1000/24)
      const blob=await done
      if(!blob.size||interrupted) throw new Error('녹화를 완료할 수 없습니다. 창을 열어 두고 다시 시도하세요.')
      save(blob,'trace.webm')
    } finally { clearInterval(tick) }
  } finally { stream.getTracks().forEach(t=>t.stop()) }
}
function imageOf(blob) {
  const img=new Image()
  img.src=URL.createObjectURL(blob)
  return img.decode().then(()=>img).finally(()=>URL.revokeObjectURL(img.src))
}
async function send(format) {
  const set=format==='selection'?selection:null
  if(format==='selection'&&!set?.links.size) throw new Error('경로나 연결 범위를 선택하세요.')
  const asset=picture(set,format==='svg')
  if(format==='svg') return save(asset,'diagram.svg')
  const img=await imageOf(asset)
  const card=!!set||format==='card'||format==='webm'
  const canvas=document.createElement('canvas')
  const factor=Math.min(2,8192/Math.max(box.width,box.height),Math.sqrt(16e6/(box.width*box.height)))
  canvas.width=card?1200:Math.ceil(box.width*factor)
  canvas.height=card?630:Math.ceil(box.height*factor)
  const ctx=canvas.getContext('2d')
  const dark=diagram.theme==='dark'
  const ratio=card?Math.min(1110/box.width,478/box.height):factor
  const w=box.width*ratio,h=box.height*ratio,x=(canvas.width-w)/2,y=(canvas.height-h)/2+(card?54:0)
  function draw(position) {
    ctx.fillStyle=dark?'#0f1928':'white'
    ctx.fillRect(0,0,canvas.width,canvas.height)
    if(card) {
      ctx.fillStyle=dark?'#83E3E0':'#084CB5'
      ctx.font='600 19px system-ui'
      ctx.fillText('MUMU    /    '+nameOf(kind),38,41,1100)
      ctx.fillStyle=dark?'white':'#101D38'
      ctx.font='700 32px system-ui'
      ctx.fillText(set?.text||title,38,88,1100)
    }
    ctx.drawImage(img,x,y,w,h)
    if(position===undefined) return
    const i=Math.floor(position), p=paths[i]
    const b=geometry.get(steps[i]?.node)
    const point=p?toScene(p.parentNode,DOMPoint.fromPoint(p.getPointAtLength(p.getTotalLength()*(position-i)))):b&&{x:b.x,y:b.y}
    ctx.fillStyle=dark?'#83E3E0':'#084CB5'
    ctx.font='600 19px system-ui'
    const subject=p?rel(edges[i]):label(steps[i]?.node)
    ctx.fillText((i+1)+'    '+subject,38,128,1100)
    if(point) {
      ctx.fillStyle='#084CB5'
      ctx.strokeStyle='#3adcc5'
      ctx.lineWidth=5
      ctx.beginPath()
      ctx.arc(x+(point.x-box.x)*ratio,y+(point.y-box.y)*ratio,8,0,Math.PI*2)
      ctx.fill()
      ctx.stroke()
    }
  }
  draw()
  if(format==='webm') {
    notice('흐름 영상을 녹화합니다. 이 창을 열어 두세요.')
    return record(canvas,draw)
  }
  const extension=card||format==='copy'?'png':format
  const blob=await canvasBlob(canvas,'image/'+extension)
  if(format==='copy') {
    await navigator.clipboard.write([new ClipboardItem({'image/png':blob})])
    return notice('그림을 복사했습니다.')
  }
  save(blob,(card?format:'diagram')+'.'+extension)
}
for(const b of document.querySelectorAll('[data-export]')) b.onclick=async ()=>{
  $('exports').open=false
  b.disabled=true
  try { await send(b.dataset.export) }
  catch(error) { notice('저장 실패 · '+error.message) }
  finally { b.disabled=b.dataset.export==='selection'&&!selection }
}
