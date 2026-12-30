import {
 createIcons, Layers, Box, GitFork, Maximize, Minimize, Save, MousePointer2,
 Move, Rotate3d, Plus, Scan, Minus, Flag, DoorOpen, Copy, Trash2, ArrowLeft,
 MapPin, Crosshair, SlidersHorizontal, ArrowRight, CornerDownRight,
 ChevronRight, Sun, Package, Check, X, Navigation, LocateFixed, CirclePlus,
 Map, CircleDot, Milestone
} from "lucide"
import {thumbnail,objectKey} from "./preview.js"

const icons={Layers,Box,GitFork,Maximize,Minimize,Save,MousePointer2,Move,Rotate3d,Plus,Scan,Minus,Flag,DoorOpen,Copy,Trash2,ArrowLeft,MapPin,Crosshair,SlidersHorizontal,ArrowRight,CornerDownRight,ChevronRight,Sun,Package,Check,X,Navigation,LocateFixed,CirclePlus,Map,CircleDot,Milestone}
export const $=selector=>document.querySelector(selector)
export const icon=name=>'<i data-lucide="'+name+'"></i>'
export const escapeText=value=>String(value).replaceAll('&','&amp;').replaceAll('<','&lt;').replaceAll('>','&gt;').replaceAll('"','&quot;')
export const names={drink:"Энергетик",lamp:"Фонарь",lit:"Фонарь"}
export const itemName=item=>names[objectKey(item)]
export const preview=(name,y=0)=>`<img alt="" data-mesh="${escapeText(name)}" data-floor="${y}" draggable="false">`
export const options=(list,current)=>list.map((name,i)=>`<option value="${i}" ${i===current?"selected":""}>${escapeText(name)}</option>`).join("")
export const field=(title,key,value,type="text")=>`<label>${title}<input type="${type}" data-key="${key}" value="${escapeText(value)}" step="any"></label>`
export const coords=(key,point)=>`<div class="grid grid-cols-3 gap-2">${point.map((v,i)=>field("XYZ"[i],key+"."+i,v,"number")).join("")}</div>`
export const select=(title,key,values,current)=>`<label>${title}<select data-key="${key}">${options(values,current)}</select></label>`
export const heading=(name,action)=>`<div class="flex items-center justify-between"><h2>${name}</h2>${action||""}</div>`
export function hydrate(root=document){
  createIcons({icons,root})
  for(const image of root.querySelectorAll("img[data-mesh]:not([src])")) {
    thumbnail(image.dataset.mesh,Number(image.dataset.floor)).then(url=>image.src=url).catch(err=>{
      image.alt="Ошибка сцены"
      image.title=err.message
    })
  }
}
let timer
export function notify(message){
  const element=$("#toast")
  element.hidden=false
  element.textContent=message
  clearTimeout(timer)
  timer=setTimeout(()=>element.hidden=true,4700)
}

export function assign(target,path,value){
  const keys=path.split(".")
  const last=keys.pop()
  const owner=keys.reduce((obj,k)=>obj[k],target)
  owner[last]=value
}

export function actions(i){
  return `<div class="actions">
    <button data-index="${i}" data-action="copy" title="Добавить копию" aria-label="Добавить копию">${icon("copy")}</button>
    <button data-index="${i}" data-action="move" title="Передвинуть" aria-label="Передвинуть">${icon("move")}</button>
    <button data-index="${i}" data-action="delete" title="Удалить" aria-label="Удалить" class="danger">${icon("trash-2")}</button>
  </div>`
}

export function roomsPanel(p,selected,tab) {
  const floors=[...new Set(p.rooms.map(room=>room.floor))].sort((a,b)=>b-a)
  const list=$("#locations")
  list.innerHTML=heading(`Локации <span class="text-slate-400 font-normal ml-1">${p.rooms.length}</span>`,
    '<button title="Создать локацию на основе выбранной" class="tint" data-action="copyRoom">'+icon("plus")+'</button>')+
    floors.map(floor=>`<div class="floor">${icon("layers")} Этаж ${floor}</div>`+
      p.rooms.map((r,i)=>r.floor===floor?`
        <button class="room ${i===selected?"active":""}" data-action="room" data-index="${i}">
          <div class="relative">${preview(r.scene,r.spawn[1])}
          ${i===p.start?`<span class="start">${icon("flag")} Старт</span>`:""}</div>
          <div class="flex justify-between gap-1 items-center px-1.5 pt-2 pb-1">
            <strong>${escapeText(r.name)}</strong>
            <span class="text-xs flex gap-1 text-slate-500 items-center">${icon("box")}${r.objects.length}</span>
          </div>
        </button>`:"").join("")).join("")
  if(tab==="objects") list.querySelector("h2").firstChild.textContent="Локации "
  hydrate(list)
}

export function roomPanel(p,index,tab) {
  const r=p.rooms[index]
  const key="rooms."+index+"."
  const labels=p.rooms.map(room=>room.name+" · эт. "+room.floor)
  return `<section>
    ${heading("Свойства локации",icon("sliders-horizontal"))}
    ${field("Название",key+"name",r.name)}
    <div class="grid gap-3 grid-cols-[1fr_76px]">
      ${field("Сцена",key+"scene",r.scene)}
      ${field("Этаж",key+"floor",r.floor,"number")}
    </div>
    <label class="flex items-center gap-2 text-sm text-ink">
      <input type="checkbox" data-action="start" ${p.start===index?"checked disabled":""}>Стартовая локация
    </label>
  </section>
  ${tab==="map"?`<section>
    <h3>${icon("map")}Центр на карте, м</h3>
    <div class="grid grid-cols-2 gap-2">
      ${field("X",key+"map_position.0",r.map_position[0],"number")}
      ${field("Z",key+"map_position.1",r.map_position[1],"number")}
    </div>
    <button class="primary" data-action="editRoom">${icon("box")}Открыть сцену</button>
    <small class="text-slate-500">Зелёный · спавн &nbsp; Оранжевый · предмет<br>Пунктир · переход между этажами</small>
  </section>`:""}
  <section>
    <h3>${icon("navigation")}Точка появления</h3>
    <button class="tint" data-action="spawn">${icon("map-pin")}Поставить спавн в сцене</button>
    ${coords(key+"spawn",r.spawn)}
    ${field("Поворот, °",key+"yaw",r.yaw,"number")}
  </section>
  <section>
    <h3>${icon("door-open")}Переходы</h3>
    ${r.doors.map((door,i)=>`<div class="grid gap-1">
      <label>${i===0?"Ближняя дверь":"Дальняя дверь"}
        <select data-door="${i}"><option value="">Нет двери</option>
          ${labels.map((n,j)=>j===index?"":`<option value="${j}" ${door.target===j?"selected":""}>${escapeText(n)}</option>`).join("")}
        </select>
      </label>
      <details class="text-xs text-slate-500"><summary class="cursor-pointer py-1">Координаты двери</summary>
      ${coords(key+"doors."+i+".feet",door.feet)}</details>
      ${door.target!==null&&!p.rooms[door.target].doors.some(d=>d.target===index)?'<small>В одну сторону</small>':""}
    </div>`).join("")}
  </section>`
}

export function objectPanel(index,obj,i){
  const key="rooms."+index+".objects."+i+"."
  return `<section>
    <button class="back" data-action="clear">${icon("arrow-left")} Локация</button>
    ${heading(itemName(obj.item),'<span class="text-slate-400 text-xs">№ '+(i+1)+'</span>')}
    ${preview(objectKey(obj.item))}
    <label>Модель<select data-action="kind">${options(["Энергетик","Фонарь"],obj.item==="EnergyDrink"?0:1)}</select></label>
    ${obj.item.Flashlight?`<label class="flex items-center"><input type="checkbox" data-action="on" ${obj.item.Flashlight.on?"checked":""}>Включён</label>`:""}
  </section>
  <section><h3>${icon("move")}Позиция, м</h3>${coords(key+"position",obj.position)}
  <button class="tint" data-action="move" data-index="${i}">${icon("move")}Переместить в сцене</button></section>
  <section>
    <button class="border" data-action="copy" data-index="${i}">${icon("copy")}Создать копию</button>
    <button class="danger" data-action="delete" data-index="${i}">${icon("trash-2")}Удалить объект</button>
  </section>`
}
