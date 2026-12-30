import * as T from "three"
import {OrbitControls} from "three/addons/controls/OrbitControls.js"

const models = new Map()

export function objectKey(item) {
  return item === "EnergyDrink" ? "drink" : item.Flashlight.on ? "lit" : "lamp"
}

export function loadMesh(name) {
  if (!models.has(name)) {
    const request = fetch("/api/mesh/"+encodeURIComponent(name)).then(async response => {
      if (!response.ok) throw Error(await response.text())
      const vertices = new Float32Array(await response.arrayBuffer())
      const data = new T.InterleavedBuffer(vertices,12)
      const geometry = new T.BufferGeometry()
      for (const [attr,offset] of [["position",0],["color",3],["normal",6]]) {
        geometry.setAttribute(attr,new T.InterleavedBufferAttribute(data,3,offset))
      }
      geometry.computeBoundingBox()
      return geometry
    })
    models.set(name,request)
    request.catch(()=>models.delete(name))
  }
  return models.get(name)
}

function createRenderer() {
  const renderer = new T.WebGLRenderer({antialias:true,alpha:true,preserveDrawingBuffer:true})
  renderer.localClippingEnabled=true
  renderer.shadowMap.enabled=true
  renderer.shadowMap.type=T.PCFSoftShadowMap
  return renderer
}

const thumbs = createRenderer()
const thumbnails = new Map()

function lighting(scene, center, span) {
  const sun=new T.DirectionalLight(0xfff3dc,2.4)
  sun.position.copy(center).add(new T.Vector3(6,15,4))
  sun.target.position.copy(center)
  sun.castShadow=true
  sun.shadow.mapSize.set(1536,1536)
  const r=span*0.65
  Object.assign(sun.shadow.camera,{left:-r,right:r,top:r,bottom:-r,near:0.1,far:span+35})
  sun.shadow.camera.updateProjectionMatrix()
  sun.shadow.normalBias=0.012
  sun.shadow.bias=-0.00015
  scene.add(sun,sun.target,new T.HemisphereLight(0xe4eeff,0xd4cdd5,1.55))
  return sun
}

function material(ceiling) {
  const mat=new T.MeshStandardMaterial({vertexColors:true,side:T.DoubleSide,roughness:0.86})
  if (ceiling!==undefined) {
    mat.clippingPlanes=[new T.Plane(new T.Vector3(0,-1,0),ceiling)]
    mat.clipShadows=true
    mat.color.setScalar(.7)
  }
  return mat
}

function layout(geometry, floor) {
  const bounds=geometry.boundingBox
  const size=bounds.getSize(new T.Vector3())
  const center=bounds.getCenter(new T.Vector3())
  const span=Math.max(size.x,size.z)
  const height=Math.min(2.5,Math.max(1.1,size.y*.69))
  // Moving the spawn onto a platform must not uncover the ceiling.
  floor=Math.min(floor,bounds.max.y-height-.35)
  center.y=floor+.7
  return {center,span,size,cut:floor+height}
}

function fit(camera, center, size, aspect, padding) {
  camera.lookAt(center)
  camera.updateMatrixWorld()
  const projected=new T.Box3().setFromCenterAndSize(center,size).applyMatrix4(camera.matrixWorldInverse)
  const extent=projected.getSize(new T.Vector3())
  const height=Math.max(extent.y,extent.x/aspect)*padding
  camera.left=-height*aspect/2
  camera.right=height*aspect/2
  camera.top=height/2
  camera.bottom=-height/2
  camera.updateProjectionMatrix()
}

export async function thumbnail(name, floor) {
  const key=name+":"+floor
  if (thumbnails.has(key)) return thumbnails.get(key)
  const geometry=await loadMesh(name)
  const item=["lamp","lit","drink"].includes(name)
  const {center,span,size,cut}=layout(geometry,floor)
  if (item) geometry.boundingBox.getCenter(center)
  const scene=new T.Scene()
  const model=new T.Mesh(geometry,material(item?undefined:cut))
  scene.add(model)
  const sun=lighting(scene,center,span)
  const camera=new T.OrthographicCamera(-1,1,1,-1,.001,500)
  const direction=item?new T.Vector3(1,.55,2):new T.Vector3(1,.95,.46)
  camera.position.copy(center).addScaledVector(direction,span*2)
  const aspect=item?1:2.1
  if (!item) size.y=1.9
  fit(camera,center,size,aspect,item?1.12:1.04)
  if (item) camera.rotation.z=name=="drink"?-.24:.42
  thumbs.setSize(300*aspect,300,false)
  thumbs.render(scene,camera)
  const url=thumbs.domElement.toDataURL()
  thumbnails.set(key,url)
  model.material.dispose()
  sun.dispose()
  return url
}

// A room plan and its markers use the same local X/Z frame, with north along -Z.
const plans = new Map()
export async function plan(room) {
  const key=room.scene+":"+room.spawn[1]
  if(plans.has(key))return plans.get(key)
  const geometry=await loadMesh(room.scene)
  const {center,size,span,cut}=layout(geometry,room.spawn[1])
  const world=new T.Scene()
  const mesh=new T.Mesh(geometry,material(cut))
  world.add(mesh)
  const sun=lighting(world,center,span)
  const camera=new T.OrthographicCamera(-size.x/2,size.x/2,size.z/2,-size.z/2,.01,span+50)
  camera.up.set(0,0,-1)
  camera.position.copy(center).y+=span+10
  camera.lookAt(center)
  const ratio=720/span
  thumbs.setSize(Math.ceil(size.x*ratio),Math.ceil(size.z*ratio),false)
  thumbs.render(world,camera)
  const data={image:thumbs.domElement.toDataURL(),width:size.x,depth:size.z,x:center.x,z:center.z}
  mesh.material.dispose()
  sun.dispose()
  plans.set(key,data)
  return data
}

export function viewport(host,projectMarkers) {
  const renderer=createRenderer()
  const canvas=renderer.domElement
  renderer.setPixelRatio(Math.min(2,window.devicePixelRatio))
  host.append(canvas)
  const camera=new T.OrthographicCamera(-1,1,1,-1,.05,800)
  const controls=new OrbitControls(camera,canvas)
  controls.enablePan=true
  controls.minZoom=.42
  controls.maxZoom=9
  controls.maxPolarAngle=Math.PI/2-.06
  controls.zoomToCursor=true
  const ray=new T.Raycaster()
  const scene=new T.Scene()
  const contents=new T.Group()
  const gate=new T.BoxGeometry(1.7,2.2,.15)
  const metal=new T.MeshStandardMaterial({color:0x537a83})
  const supplies=material()
  let environment,room,light,geometryInfo
  let w=1,h=1

  function screen(position) {
    const v=new T.Vector3(...position).project(camera)
    return [(v.x+1)*w/2,(1-v.y)*h/2]
  }
  function draw() {
    if(!environment||!w||!h) return
    renderer.render(scene,camera)
    projectMarkers(screen,Math.round(camera.zoom*100))
  }
  let topView=false
  function frame(top=false) {
    topView=top
    if(!environment||!w||!h) return
    const {center,span,size}=geometryInfo
    const dir=top?new T.Vector3(1,10000,0):new T.Vector3(1,1.13,.54)
    controls.target.copy(center)
    camera.position.copy(center).addScaledVector(dir.normalize(),span*2)
    camera.zoom=1
    fit(camera,center,size,w/h,1.18)
    controls.update()
    draw()
  }
  new ResizeObserver(()=>{
    w=host.clientWidth
    h=host.clientHeight
    if(!w||!h)return
    renderer.setSize(w,h,false)
    frame(topView)
  }).observe(host)
  controls.addEventListener("change",draw)
  function populate() {
    contents.clear()
    room.doors.forEach(d=>{
      if(d.target===null)return
      const mesh=new T.Mesh(gate,metal)
      mesh.position.fromArray(d.feet).y+=1.1
      mesh.castShadow=true
      contents.add(mesh)
    })
    room.objects.forEach(o=>{
      const mesh=new T.Mesh(modelsReady.get(objectKey(o.item)),supplies)
      mesh.position.fromArray(o.position)
      mesh.castShadow=true
      contents.add(mesh)
    })
    draw()
  }
  const modelsReady=new Map()
  async function show(next) {
    room=next
    const geometry=await loadMesh(room.scene)
    for(const key of ["drink","lamp","lit"]) modelsReady.set(key,await loadMesh(key))
    if(room!==next)return
    if(environment) {
      environment.material.dispose()
      light.dispose()
      scene.clear()
    }
    geometryInfo=layout(geometry,room.spawn[1])
    const {center,cut,span}=geometryInfo
    environment=new T.Mesh(geometry,material(cut))
    environment.castShadow=true
    environment.receiveShadow=true
    scene.add(environment,contents)
    light=lighting(scene,center,span)
    populate()
    frame()
  }
  function hit(event) {
    const rect=canvas.getBoundingClientRect()
    ray.setFromCamera({x:2*(event.clientX-rect.left)/w-1,y:1-2*(event.clientY-rect.top)/h},camera)
    const result=ray.intersectObject(environment).find(hit=>hit.point.y<geometryInfo.cut && hit.face.normal.y>.65)
    if(!result)return null
    return result.point.toArray().map(v=>Math.round(v*100)/100)
  }
  return {show,draw,populate,frame,hit,
    enable:enabled=>{controls.enabled=enabled},
    tool(mode){
      controls.mouseButtons.LEFT=mode==="move"?T.MOUSE.PAN:T.MOUSE.ROTATE
    },
    zoom(factor){
      camera.zoom=T.MathUtils.clamp(camera.zoom*factor,controls.minZoom,controls.maxZoom)
      camera.updateProjectionMatrix()
      draw()
    }
  }
}
