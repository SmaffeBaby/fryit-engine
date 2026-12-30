struct Camera {
    view_proj: mat4x4<f32>,
    eye: vec3<f32>,
    fog: f32,
    forward: vec3<f32>,
    lamp: f32,
    snap: f32,
    time: f32,
    demo: f32,
}
@group(0) @binding(0) var<uniform> camera: Camera;

struct Vertex {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) albedo: vec3<f32>,
    @location(2) normal: vec3<f32>,
}

@vertex
fn vs(@location(0) position: vec3<f32>, @location(1) color: vec3<f32>,
      @location(2) normal: vec3<f32>) -> Vertex {
    var p = camera.view_proj * vec4(position, 1.);
    if p.w > 0.05 {
        let grid = vec2(160.,120.);
        let xy = round(p.xy / p.w * grid) / grid * p.w;
        p = vec4(mix(p.xy, xy, camera.snap), p.zw);
    }
    return Vertex(p,position,color,normal);
}

fn noise(p: vec3<f32>) -> f32 {
    let v = fract(p * vec3(0.1031,0.1030,0.0973));
    let q = v + dot(v, v.yzx + 33.33);
    return fract((q.x + q.y)*q.z);
}

@fragment
fn fs(v: Vertex) -> @location(0) vec4<f32> {
    let p = v.world;
    let delta = p - camera.eye;
    let d = length(delta);
    let beam = smoothstep(0.79, 0.995, dot(normalize(delta),camera.forward));
    let diffuse = max(dot(-normalize(delta),v.normal),0.);
    let torch = camera.lamp * beam * (0.4+diffuse) / (1. + 0.11*d*d);
    let light = vec3(0.,2.85,1. + 6.*round((p.z-1.)/6.)) - p;
    let flicker = select(1.,0.27,noise(vec3(floor(camera.time*12.)))>0.94);
    let strip = flicker * max(dot(normalize(light),v.normal),0.) / (1.+dot(light,light)*0.38);
    let red = vec3(0.,2.5,-17.4)-p;
    let stain = noise(floor(p*32.))*0.24 + noise(floor(p*4.))*0.14;
    var material = v.albedo * (1.-stain);
    if camera.demo > 0. && p.y < 0.001 && v.normal.y > 0.9 {
        let cell = fract(p.xz*1.6);
        if min(cell.x, cell.y)<0.04 { material *= 0.45; }
    }
    let corridor = vec3(0.62,0.85,0.72)*strip + vec3(3.2,0.09,0.02)/(1.+dot(red,red));
    let lighting = vec3(0.15,0.18,0.21) + vec3(1.25,1.12,0.86)*torch + camera.demo*corridor;
    let emission = select(vec3(0.),v.albedo,any(v.albedo>vec3(1.)));
    let color = mix(material*lighting + emission, vec3(0.034,0.046,0.055),1.-exp(-d*camera.fog));
    let grain = noise(vec3(v.clip.xy,0.)) - 0.5;
    return vec4(floor(color*31. + grain + 0.5)/31.,1.);
}
