struct Instance {
    @builtin(position) position: vec4f,
    @location(0) @interpolate(flat) bounds: vec4f,
    @location(1) @interpolate(flat) shape: vec2f,
    @location(2) @interpolate(flat) color: vec4f,
}
@vertex fn vertex(@builtin(vertex_index) i:u32, @location(0) bounds:vec4f,
                  @location(1) params:vec4f, @location(2) color:vec4f) -> Instance {
    let dir=vec2f(vec2u(i&1u,i>>1u))*2.-1.;
    let pos=bounds.xy+dir*(bounds.zw+params.y+1.);
    let ndc=pos*params.zw-1.;
    return Instance(vec4f(ndc.x,-ndc.y,0.,1.),bounds,params.xy,color);
}
@fragment fn fragment(data:Instance) -> @location(0) vec4f {
    let q=abs(data.position.xy-data.bounds.xy)-data.bounds.zw+data.shape.x;
    let d=length(max(q,vec2f(0.)))+min(max(q.x,q.y),0.)-data.shape.x;
    var coverage=clamp(0.5+data.shape.y-d,0.,1.);
    if data.shape.y>0. { coverage-=clamp(0.5-data.shape.y-d,0.,1.); }
    return data.color*coverage;
}
