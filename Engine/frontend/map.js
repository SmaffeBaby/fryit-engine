import {plan} from "./preview.js"
import {$,escapeText,hydrate,icon,notify} from "./ui.js"

// Layout coordinates are metres from the centre of each scene's bounding box.
// Objects, gates and the player's spawn always remain local to the room.
export function arrange(rooms){
  const occupied=rooms.filter(r=>r.map_position).map(r=>r.map_position)
  const columns=Math.max(2,Math.ceil(Math.sqrt(rooms.length)))
  let slot=0
  for(const r of rooms){
    if(r.map_position)continue
    let x,z
    do{
      x=slot%columns*21
      z=Math.floor(slot/columns)*34
      if(slot%columns===0 && slot+1===rooms.length) x+=(columns-1)*10.5
      slot++
    }while(occupied.some(([a,b])=>Math.abs(x-a)<16&&Math.abs(z-b)<27))
    r.map_position=[x,z]
    occupied.push(r.map_position)
  }
}

export function worldMap(host,selectRoom,changed){
  host.innerHTML=`
    <div class="map-bar panel">
      <select aria-label="Этаж карты"></select>
      <button title="Показать всю карту" data-fit>${icon("scan")}Вся карта</button>
    </div>
    <svg id="plan" aria-label="Общая карта локаций">
      <defs>
        <marker id="direction" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="6" markerHeight="6" orient="auto-start-reverse"><path d="M0 0 10 5 0 10Z" fill="#6248db"/></marker>
      </defs>
      <g id="connections"></g>
      <g id="buildings"></g>
    </svg>
    <div class="map-hint">Перетащите локацию · Двойной щелчок открывает сцену</div>
    <div class="map-scale panel">
      <button data-scale="0.8" title="Отдалить">${icon("minus")}</button>
      <button data-fit id="map-zoom" title="Показать всю карту"></button>
      <button data-scale="1.25" title="Приблизить">${icon("plus")}</button>
    </div>`
  hydrate(host)
  const svg=$("#plan"), buildings=$("#buildings"), links=$("#connections")
  const floors=host.querySelector("select")
  let project,selected,plans=[],version=0,pan=[0,0],scale=1,zoom=1,drag=null
  const visible=i=>floors.value===""||project.rooms[i].floor===Number(floors.value)
  const coord=(room,point)=>{
    const data=plans[room]
    const [x,z]=project.rooms[room].map_position
    return [x+point[0]-data.x,z+point[2]-data.z]
  }
  function fit(){
    if(!plans.length||!svg.clientWidth)return
    let x0=Infinity,z0=Infinity,x1=-Infinity,z1=-Infinity
    project.rooms.forEach((room,i)=>{
      if(!visible(i))return
      const [x,z]=room.map_position
      const {width,depth}=plans[i]
      x0=Math.min(x0,x-width/2-3)
      z0=Math.min(z0,z-depth/2-4)
      x1=Math.max(x1,x+width/2+3)
      z1=Math.max(z1,z+depth/2+2)
    })
    scale=Math.min((svg.clientWidth-65)/(x1-x0),(svg.clientHeight-120)/(z1-z0))
    zoom=1
    pan=[(x0+x1)/2,(z0+z1)/2]
    paint()
  }
  function paint(){
    if(!plans.length)return
    const unit=scale*zoom
    const screen=([x,z])=>[(x-pan[0])*unit+svg.clientWidth/2,(z-pan[1])*unit+svg.clientHeight/2]
    $("#map-zoom").textContent=Math.round(zoom*100)+"%"
    const connections=[]
    project.rooms.forEach((r,i)=>{
      if(!visible(i))return
      const {width,depth}=plans[i]
      const [x,y]=screen(r.map_position)
      const group=buildings.querySelector('[data-room="'+i+'"]')
      group.setAttribute("transform",`translate(${x} ${y})`)
      group.classList.toggle("chosen",i===selected)
      const frame=group.querySelector(".floor-geometry")
      frame.setAttribute("transform",`scale(${unit})`)
      const label=group.querySelector(".map-title")
      label.setAttribute("transform",`translate(0 ${-depth*unit/2-20})`)
      for(const [side,door] of r.doors.entries()){
        const j=door.target
        if(j===null||!visible(j))continue
        const destination=project.rooms[j]
        const reverse=destination.doors.find(d=>d.target===i)
        if(reverse && i>j)continue
        const [ax,ay]=screen(coord(i,door.feet))
        const [bx,by]=screen(coord(j,reverse?.feet??destination.spawn))
        const across=r.floor!==destination.floor
        const bend=side===0?1:-1
        const reach=Math.max(22,Math.min(90,Math.abs(bx-ax)*.32))
        const end=reverse?destination.doors.indexOf(reverse)===0?1:-1:-bend
        connections.push(`<path class="route ${across?"stairs":""}" d="M${ax} ${ay} C${ax} ${ay+bend*reach},${bx} ${by+end*reach},${bx} ${by}" marker-end="url(#direction)" ${reverse?'marker-start="url(#direction)"':""}><title>${escapeText(r.name)} ${reverse?"↔":"→"} ${escapeText(destination.name)}</title></path>`)
      }
    })
    links.innerHTML=connections.join("")
  }
  function build(){
    buildings.innerHTML=project.rooms.map((r,i)=>{
      if(!visible(i))return ""
      const {width,depth,image,x,z}=plans[i]
      const marker=([px,,pz],color,radius)=>`<circle cx="${px-x}" cy="${pz-z}" r="${radius}" fill="${color}" stroke="white" stroke-width=".08"/>`
      const title=escapeText(r.name)+" · "+r.floor+" эт."
      const labelWidth=Math.max(96,Math.min(28,r.name.length)*7+66)
      return `<g data-room="${i}" role="button" aria-label="${escapeText(r.name)}">
        <g class="floor-geometry">
          <rect x="${-width/2}" y="${-depth/2}" width="${width}" height="${depth}" rx="0.12"/>
          <image href="${image}" x="${-width/2}" y="${-depth/2}" width="${width}" height="${depth}" preserveAspectRatio="none"/>
          ${r.objects.map(o=>marker(o.position,"#ff9b37",.18)).join("")}
          ${r.doors.filter(d=>d.target!==null).map(d=>marker(d.feet,"#6448eb",.29)).join("")}
          ${marker(r.spawn,"#10aa76",.32)}
        </g>
        <g class="map-title">
          <rect x="${-labelWidth/2}" y="-14" width="${labelWidth}" height="28" rx="8"/>
          <text y="4" text-anchor="middle">${project.start===i?"⚑ ":""}${title.length>33?title.slice(0,30)+"…":title}</text>
        </g>
      </g>`
    }).join("")
    paint()
  }

  async function show(data,index,reset=false){
    const token=++version
    const next=await Promise.all(data.rooms.map(plan))
    if(token!==version)return
    project=data
    plans=next
    selected=index
    const previous=floors.value
    const levels=[...new Set(data.rooms.map(r=>r.floor))].sort((a,b)=>b-a)
    floors.innerHTML='<option value="">Все этажи</option>'+levels.map(n=>`<option value="${n}">Этаж ${n}</option>`).join("")
    if(levels.includes(Number(previous))&&previous!=="")floors.value=previous
    if(!visible(index)){floors.value="";reset=true}
    build()
    if(reset)fit()
  }
  floors.onchange=()=>{build();fit()}
  new ResizeObserver(()=>{if(!host.hidden)fit()}).observe(host)
  function magnify(ratio){
    zoom=Math.max(.25,Math.min(8,zoom*ratio))
    paint()
  }
  host.querySelectorAll("[data-fit]").forEach(button=>button.onclick=fit)
  host.querySelectorAll("[data-scale]").forEach(button=>button.onclick=()=>magnify(Number(button.dataset.scale)))
  svg.addEventListener("wheel",e=>{e.preventDefault();magnify(Math.exp(-e.deltaY*.002))},{passive:false})
  svg.addEventListener("pointerdown",e=>{
    if(e.button!==0||!plans.length)return
    const group=e.target.closest("[data-room]")
    const id=group?Number(group.dataset.room):null
    if(id!==null){
      selected=id
      selectRoom(id)
      paint()
    }
    const position=id===null?pan:project.rooms[id].map_position
    drag={id,position,origin:[...position],x:e.clientX,y:e.clientY}
    svg.setPointerCapture(e.pointerId)
    svg.classList.add("moving")
  })
  svg.addEventListener("pointermove",e=>{
    if(!drag)return
    const sign=drag.id===null?-1:1
    for(const [i,n] of [e.clientX-drag.x,e.clientY-drag.y].entries()){
      drag.position[i]=Math.round((drag.origin[i]+n*sign/(scale*zoom))*10)/10
    }
    paint()
    if(drag.id!==null){
      drag.position.forEach((value,i)=>{
        const field=document.querySelector('[data-key="rooms.'+drag.id+'.map_position.'+i+'"]')
        if(field)field.value=value
      })
    }
  })
  function end(cancel){
    if(!drag)return
    const {id,position,origin}=drag
    drag=null
    svg.classList.remove("moving")
    if(cancel){position.splice(0,2,...origin);paint();if(id!==null)selectRoom(id)}
    else if(id!==null && position.some((v,i)=>v!==origin[i]))changed()
  }
  svg.addEventListener("pointerup",()=>end(false))
  svg.addEventListener("pointercancel",()=>end(true))
  window.addEventListener("blur",()=>end(true))
  svg.addEventListener("dblclick",e=>{
    const room=e.target.closest("[data-room]")
    if(room)selectRoom(Number(room.dataset.room),true)
  })
  return {show,fit,cancel:()=>end(true)}
}
