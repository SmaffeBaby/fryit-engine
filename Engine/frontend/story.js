import {icon,select,field,hydrate,heading} from "./ui.js"

const conditions={Enter:"Войти",Drink:"Подобрать энергетик",Lamp:"Подобрать фонарь",Interact:"Выполнить действие [R]"}

export function drawStory(root,p) {
  const rooms=p.rooms.map(room=>room.name)
  const titles=p.story.map((node,i)=> (i+1)+" · "+node.text.slice(0,40))
  root.innerHTML=`
    <div class="mx-auto max-w-[960px]">
      ${heading("Сюжет Massacre",'<button class="primary" data-action="node">'+icon("plus")+'Добавить этап</button>')}
      <section class="story-card">
        <h3>${icon("flag")}Начало игры</h3>
        <div class="flex flex-wrap gap-5">
          ${select("Стартовая локация","start",rooms,p.start)}
          <label>Фонарь при старте
            <select data-action="inventory">
              ${[null,false,true].map((v,i)=>`<option value="${i}" ${p.flashlight===v?"selected":""}>${["Нет","Выключен","Включён"][i]}</option>`).join("")}
            </select>
          </label>
          ${titles.length?select("Первый этап","first",titles,p.first):"Свободное исследование"}
        </div>
      </section>
      ${p.story.map((n,i)=>{
        const id="story."+i
        const linked=p.story.some(node=>node.branches.some(b=>b.next===i))
        return `<section class="story-card">
          ${heading("Этап "+(i+1)+(p.first===i?" · Старт":""),
             `<button data-action="removeNode" data-index="${i}" class="danger" ${linked?'disabled title="Сначала переназначьте входящие ветки"':""}>${icon("trash-2")}Удалить</button>`)}
          ${field("Текст задачи",id+".text",n.text)}
          ${n.branches.map((b,j)=>{
            const key=id+".branches."+j
            return `<div class="flex gap-3 items-end flex-wrap bg-slate-50 p-3 rounded-xl">
              ${select("Локация",key+".room",rooms,b.room)}
              <label>Условие<select data-key="${key}.action">
                ${Object.entries(conditions).map(([v,t])=>`<option value="${v}" ${v===b.action?"selected":""}>${t}</option>`).join("")}
              </select></label>
              <span class="mb-3">${icon("arrow-right")}</span>
              ${select("Следующий этап",key+".next",titles,b.next)}
              <button data-index="${i}" data-branch="${j}" data-action="cut" title="Убрать ветку" class="danger">${icon("x")}</button>
            </div>`
          }).join("")}
          <div class="flex gap-4 items-center">
            <button data-action="branch" data-index="${i}" class="tint" ${titles.length<2?"disabled":""}>${icon("plus")}Ветка</button>
            <span class="text-slate-500 text-xs">${titles.length<2?"Для ветки добавьте второй этап":n.branches.length?"":"Финал"}</span>
          </div>
        </section>`
      }).join("")}
    </div>`
  for(const selector of root.querySelectorAll('select[data-key$=".next"]')) {
    selector.options[Number(selector.dataset.key.split(".")[1])].disabled=true
  }
  hydrate(root)
}

export function editStory(p,action,i,j) {
  switch(action){
    case "node":
      p.story.push({text:"Этап "+(p.story.length+1),branches:[]})
      break
    case "branch":
      p.story[i].branches.push({room:p.start,action:"Interact",next:(i+1)%p.story.length})
      break
    case "cut":
      p.story[i].branches.splice(j,1)
      break
    case "removeNode":
      p.story.splice(i,1)
      if(p.first===i)p.first=0
      else if(p.first>i)p.first--
      for (const n of p.story) for(const b of n.branches) if(b.next>i)b.next--
      break
  }
}
