import {viewport,objectKey,loadMesh} from "./preview.js"
import {
  $,icon,escapeText,preview,itemName,heading,actions,hydrate,notify,assign,
  roomsPanel,roomPanel,objectPanel
} from "./ui.js"
import {drawStory,editStory} from "./story.js"

import {arrange,worldMap} from "./map.js"

let project, index, selected=null, tab="rooms", tool="select"
let drag=null, placing=null, changes=0, saved=0, saving=false
const room=()=>project.rooms[index]
const inventory=()=>room().objects
const pins=$("#pins")
const tray=$("#objects")
const inspector=$("#inspector")
const scene=viewport($("#scene"),projectPins)
const map=worldMap($("#map"),(i,open=false)=>{
  index=i
  roomsPanel(project,index,tab)
  properties()
  if(open)switchTab("rooms")
},dirty)
const types={drink:"EnergyDrink",lamp:{Flashlight:{on:false}}}

async function request(options) {
  const res=await fetch("/api/project",options)
  if (!res.ok) throw Error(await res.text())
  return res.json()
}

function dirty(){
  changes++
  $("#save").innerHTML=icon("save")+"Сохранить •"
  hydrate($("header"))
}

async function save() {
  if(saving||!project)return
  const revisionAtClick=changes
  saving=true
  $("#save").disabled=true
  try {
    project.revision=await request({
      method:"PUT",
      headers:{"Content-Type":"application/json","X-Fryit-Studio":"1"},
      body:JSON.stringify(project)
    })
    saved=revisionAtClick
    if(saved===changes) $("#save").innerHTML=icon("check")+"Сохранено"
    hydrate($("header"))
    notify("Проект сохранён. Изменения появятся при следующем запуске игры.")
  } catch(e){ notify(e.message) }
  finally {saving=false;$("#save").disabled=false}
}

function projectPins(screen,zoom) {
  $("#zoom").textContent=zoom+"%"
  const placed=[]
  for(const pin of pins.children){
    const [x,y]=screen(pin.point)
    const tag=pin.classList.contains("landmark")
    const width=pin.offsetWidth
    let top=y
    const left=tag?Math.max(width/2+6,Math.min(x,pins.clientWidth-width/2-6)):x
    if(tag){
      for(const rect of placed){
        if(Math.abs(rect.x-left)<(width+rect.width)/2+4 && top>rect.y-rect.height && top-pin.offsetHeight<rect.y){
          top=rect.y-rect.height-6
        }
      }
    }
    placed.push({x:left,y:top,width,height:pin.offsetHeight})
    pin.style.left=left+"px"
    pin.style.top=top+"px"
  }
}

function markers(){
  const r=room()
  pins.innerHTML=r.objects.map((obj,i)=>`
    <div tabindex="0" role="button" class="pin ${selected===i?"active":""}" data-index="${i}" aria-label="${itemName(obj.item)} №${i+1}">
      <div class="badge">${preview(objectKey(obj.item))}</div>
      ${actions(i)}
    </div>`).join("")
  for (const pin of pins.children) pin.point=r.objects[Number(pin.dataset.index)].position
  function landmark(point,iconName,label,css=""){
    const node=document.createElement("span")
    node.className="landmark "+css
    node.innerHTML=icon(iconName)+escapeText(label)
    node.point=point
    node.title="Перетащите на нужную поверхность"
    pins.append(node)
  }
  landmark(r.spawn,"flag","Спавн","spawn")
  pins.lastElementChild.dataset.marker="spawn"
  for(const door of r.doors){
    if(door.target!==null){
      landmark(door.feet,"door-open",project.rooms[door.target].name)
      pins.lastElementChild.dataset.marker="door"
    }
  }
  hydrate(pins)
  scene.draw()
}

function setTool(next) {
  tool=next
  scene.tool(next)
  pins.classList.toggle("placing-spawn",Boolean(placing?.spawn))
  $("[data-action=spawn]").classList.toggle("active",Boolean(placing?.spawn))
  document.querySelectorAll("[data-tool]").forEach(b=>b.classList.toggle("active",b.dataset.tool===tool))
  pins.style.visibility=next==="orbit"?"hidden":"visible"
  $("#scene canvas").style.cursor=placing?"crosshair":next==="move"?"move":"grab"
  $("#caption").innerHTML=placing?
    icon("crosshair")+(placing.spawn?"Спавн · выберите пол":"Укажите место")+" · Esc для отмены":
    `<strong>${escapeText(room().name)}</strong><span>·</span>Этаж ${room().floor}`
  hydrate($("#caption"))
}

function drawObjects() {
  const objects=inventory()
  tray.innerHTML=heading(`Объекты сцены <span class="ml-1 text-slate-400 font-normal">${objects.length}</span>`,
    '<button data-action="pick" class="text-accent text-[13px]">'+icon("circle-plus")+'Добавить объект</button>')+
    `<div class="mt-2 flex gap-3 overflow-x-auto py-1 px-px">
      ${objects.map((obj,i)=>`<div role="button" tabindex="0" class="item ${selected===i?"active":""}" data-index="${i}">
        ${preview(objectKey(obj.item))}
        <div><strong>${itemName(obj.item)}</strong><small>№ ${String(i+1).padStart(2,"0")}</small></div>
        ${actions(i)}
      </div>`).join("")}
      <button data-action="pick" class="border border-dashed flex-col text-slate-500 min-w-23 text-xs">${icon("plus")}Добавить</button>
    </div>`
  hydrate(tray)
}

function properties(){
  const obj=inventory()[selected]
  inspector.innerHTML=obj?objectPanel(index,obj,selected):roomPanel(project,index,tab)
  hydrate(inspector)
}

function selectObject(i) {
  selected=i
  properties()
  for (const el of document.querySelectorAll(".item,.pin")){
    el.classList.toggle("active",Number(el.dataset.index)===i)
  }
}

function refresh() {
  roomsPanel(project,index,tab)
  drawObjects()
  properties()
  if(tab==="map"){
    map.show(project,index).catch(e=>notify(e.message))
    return
  }
  markers()
  setTool(tool)
  scene.populate()
}

function cancelPlacement(){
  placing=null
  $("#picker").hidden=true
  setTool("select")
}

async function openRoom(i) {
  const next=project.rooms[i]
  await loadMesh(next.scene)
  index=i
  selected=null
  cancelPlacement()
  pins.replaceChildren()
  if(tab!=="map")await scene.show(next)
  refresh()
}

async function switchTab(next) {
  const prior=tab
  finishDrag(true)
  map.cancel()
  tab=next
  cancelPlacement()
  for(const btn of document.querySelectorAll("[data-tab]")) btn.classList.toggle("active",btn.dataset.tab===tab)
  $("#workspace").hidden=tab==="story"
  $("#story").hidden=tab!=="story"
  $("#map").hidden=tab!=="map"
  $("#viewport").hidden=tab==="map"
  tray.hidden=tab==="map"
  if(tab==="story")return drawStory($("#story"),project)
  if(tab==="map"){
    selected=null
    roomsPanel(project,index,tab)
    properties()
    return map.show(project,index,true)
  }
  if(prior==="map" || prior==="story")await openRoom(index)
  selectObject(tab==="objects"&&inventory().length?0:null)
}

function place(point){
  if (!point) return notify("Выберите пол или поверхность в комнате")
  if(placing.spawn){
    room().spawn=point
    selected=null
  }else if (placing.move!==undefined) {
    selected=placing.move
    inventory()[selected].position=point
  }else{
    selected=inventory().push({item:structuredClone(placing.item),position:point})-1
  }
  dirty()
  cancelPlacement()
  refresh()
}

function beginPlacement(settings){
  placing=settings
  $("#picker").hidden=true
  setTool("move")
}

function deleteObject(i){
  inventory().splice(i,1)
  selected=null
  cancelPlacement()
  dirty()
  refresh()
}

function pointerDown(e){
  if (e.button!==0||e.target.closest("button"))return
  const handle=e.target.closest("[data-marker]")
  if(handle&&!placing){
    e.preventDefault()
    selectObject(null)
    if(tool==="move"&&handle.dataset.marker==="spawn"){beginPlacement({spawn:true});return}
    drag={pin:handle,x:e.clientX,y:e.clientY,origin:[...handle.point],moved:false,valid:false}
    scene.enable(false)
    handle.setPointerCapture(e.pointerId)
    return
  }
  const pin=e.target.closest(".pin,.item")
  if(placing?.spawn&&pin)return notify("Выберите свободную поверхность для спавна")
  if(placing&&(pin||e.target.matches("canvas"))){
    e.preventDefault()
    e.stopPropagation()
    const position=pin?[...inventory()[Number(pin.dataset.index)].position]:scene.hit(e)
    if(pin && placing.item) {
      const offset=inventory().filter(o=>o.position[0]===position[0]&&o.position[2]===position[2]).length
      position[2]-=.45*offset
    }
    place(position)
  }else if(pin){
    e.preventDefault()
    const i=Number(pin.dataset.index)
    selectObject(i)
    if(tool==="move"){beginPlacement({move:i});return}
    drag={pin:pins.children[i],x:e.clientX,y:e.clientY,origin:[...inventory()[i].position],moved:false,valid:false}
    scene.enable(false)
    pin.setPointerCapture(e.pointerId)
  }else if(e.target.matches("canvas")){
    selectObject(null)
    $("#picker").hidden=true
  }
}

function finishDrag(cancel){
  if(!drag)return
  const {pin,origin,moved,valid}=drag
  drag=null
  scene.enable(true)
  document.body.classList.remove("dragging")
  if(moved){
    if(!valid||cancel)pin.point.splice(0,3,...origin)
    else dirty()
    refresh()
  }
}

document.addEventListener("pointerdown",pointerDown,true)
document.addEventListener("pointermove",e=>{
  if(!drag || (!drag.moved && Math.hypot(e.clientX-drag.x,e.clientY-drag.y)<4))return
  drag.moved=true
  document.body.classList.add("dragging")
  const point=scene.hit(e)
  drag.valid=Boolean(point)
  if(point){
    drag.pin.point.splice(0,3,...point)
    scene.populate()
    properties()
  }
})
document.addEventListener("pointerup",()=>finishDrag(false))
document.addEventListener("pointercancel",()=>finishDrag(true))
window.addEventListener("blur",()=>finishDrag(true))

function fullscreenIcon(expanded){
  const button=$("#fullscreen")
  button.innerHTML=icon(expanded?"minimize":"maximize")
  button.title=expanded?"Выйти из полноэкранного режима":"На весь экран · F11"
  button.setAttribute("aria-label",button.title)
  hydrate($("header"))
}

function fullscreen(){
  window.ipc.postMessage("fullscreen")
}

window.studioFullscreen=fullscreenIcon

const closeDialog=$("#close-studio")
window.studioCanClose=()=>{
  document.activeElement?.blur()
  if(saving){
    notify("Дождитесь сохранения проекта.")
    return false
  }
  if(changes===saved)return true
  if(!closeDialog.open)closeDialog.showModal()
  return false
}
$("#keep-editing").onclick=()=>closeDialog.close()
$("#discard").onclick=()=>window.ipc.postMessage("close")
$("#save-close").onclick=async()=>{
  closeDialog.close()
  await save()
  if(!saving&&changes===saved)window.ipc.postMessage("close")
}

async function command(action,i,j){
  switch(action){
    case "room":return openRoom(i)
    case "editRoom":return switchTab("rooms")
    case "spawn":
      if(tab==="map")await switchTab("rooms")
      selectObject(null)
      beginPlacement({spawn:true})
      return
    case "copyRoom":{
      const r=structuredClone(room())
      let n=1
      do {r.name=room().name+" ("+(n++)+")"}while(project.rooms.some(o=>o.name===r.name))
      r.map_position=null
      project.rooms.push(r)
      arrange(project.rooms)
      dirty()
      return openRoom(project.rooms.length-1)
    }
    case "pick":
      placing=null
      setTool("select")
      $("#picker").hidden=!$("#picker").hidden
      return
    case "add":
      beginPlacement({item:types[i]})
      return
    case "delete":return deleteObject(i)
    case "clear":cancelPlacement();selectObject(null);return
    case "move":selectObject(i);beginPlacement({move:i});return
    case "copy":selectObject(i);beginPlacement({item:inventory()[i].item});return
    case "top":return scene.frame(true)
    case "reset":return scene.frame(false)
    case "in":return scene.zoom(1.2)
    case "out":return scene.zoom(1/1.2)
    case "node":case "removeNode":case "cut":case "branch":
      editStory(project,action,i,j)
      dirty()
      drawStory($("#story"),project)
      if(action==="node")$("#story").lastElementChild.lastElementChild.scrollIntoView()
      return
  }
}

document.addEventListener("click",event=>{
  if(!event.target.closest("#picker,[data-action=pick]"))$("#picker").hidden=true
  const button=event.target.closest("button")
  if(!button||!project)return
  const {tab,tool,action,index,branch}=button.dataset
  if(tab)return switchTab(tab).catch(e=>notify(e.message))
  if(tool){
    cancelPlacement()
    if(tool==="move" && selected!==null) beginPlacement({move:selected})
    else setTool(tool)
    return
  }
  if(button.id==="fullscreen")return fullscreen()
  if(button.id==="save")return save()
  if(action)command(action,index==="lamp"||index==="drink"?index:Number(index),Number(branch)).catch(e=>notify(e.message))
})

document.addEventListener("change",async event=>{
  const input=event.target
  const {key,door,action}=input.dataset
  const obj=inventory()[selected]
  if(key){
    const value=input.type==="number"||input.tagName==="SELECT"&&!key.endsWith("action")?Number(input.value):input.value
    if(input.type==="number"&&(!input.value||!Number.isFinite(value)||key.endsWith("floor")&&!Number.isInteger(value))){
      notify("Проверьте число. Для этажа укажите целое значение.")
      refresh()
      return
    }
    if(key.endsWith(".scene")){
      const editing=index
      try{await loadMesh(value)}
      catch(e){notify(e.message);properties();return}
      if(index!==editing)return
    }
    assign(project,key,value)
  }else if(door!==undefined)room().doors[door].target=input.value===""?null:Number(input.value)
  else if(action==="start")project.start=index
  else if(action==="on")obj.item.Flashlight.on=input.checked
  else if(action==="kind")obj.item=structuredClone(input.value==="0"?types.drink:types.lamp)
  else if(action==="inventory")project.flashlight=[null,false,true][Number(input.value)]
  else return
  dirty()
  if(tab==="story"&&key?.endsWith(".text")){
    for(const menu of document.querySelectorAll('#story select[data-key="first"],#story select[data-key$=".next"]')){
      const i=Number(key.split(".")[1])
      menu.options[i].textContent=(i+1)+" · "+input.value.slice(0,40)
    }
  }else if(tab==="story")drawStory($("#story"),project)
  else if(tab==="map"){
    roomsPanel(project,index,tab)
    if(!key)properties()
    await map.show(project,index)
  }else{
    if(key?.endsWith(".scene")||key?.endsWith(".spawn.1"))await scene.show(room())
    if(key){
      roomsPanel(project,index,tab)
      markers()
      setTool(tool)
      scene.populate()
    }else refresh()
  }
})
document.addEventListener("keydown",event=>{
  if((event.metaKey||event.ctrlKey)&&event.code==="KeyW"){
    event.preventDefault()
    if(window.studioCanClose())window.ipc.postMessage("close")
    return
  }
  if(closeDialog.open)return
  if(event.key==="F11"){
    event.preventDefault()
    fullscreen()
  }
  if((event.metaKey||event.ctrlKey)&&event.code==="KeyS"){
    event.preventDefault()
    document.activeElement.blur()
    save()
  }
  if(event.key==="Escape"){
    finishDrag(true)
    cancelPlacement()
  }
  const card=event.target.closest(".item,.pin")
  if(card&&event.target===card&&event.key==="Enter")selectObject(Number(card.dataset.index))
})
async function start(){
  hydrate()
  project=await request()
  arrange(project.rooms)
  $("#picker").innerHTML=Object.entries(types).map(([key,item])=>
    `<button data-index="${key}" data-action="add">${preview(key)}${itemName(item)}</button>`).join("")
  hydrate($("#picker"))
  await openRoom(project.start)
  switchTab("rooms")
  window.ipc.postMessage("ready")
}
start().catch(e=>notify(e.message))
