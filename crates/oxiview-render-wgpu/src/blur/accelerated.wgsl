// The first two bindings after the parameters always address local linear-light tiles.
@group(0) @binding(0) var<storage,read> p: array<f32>;
@group(0) @binding(1) var src: texture_2d<f32>;
@group(0) @binding(2) var dst: texture_storage_2d<rgba16float,write>;
@group(0) @binding(3) var linear: sampler;
@group(0) @binding(4) var canvas: texture_2d<f32>;
@group(0) @binding(5) var mask: texture_2d<f32>;

fn tap(uv:vec2f) -> vec4f { return textureSampleLevel(src,linear,uv,0.); }

// A 2x2 box needs one bilinear fetch. Anchor blocks to the device grid.
@compute @workgroup_size(16,8)
fn reduce(@builtin(global_invocation_id) id:vec3u) {
    if any(id.xy >= textureDimensions(dst)) {return;}
    let delta=1./vec2f(textureDimensions(src));
    let stride=p[2];
    let origin=vec2f(p[0],p[1])+vec2f(id.xy)*stride;
    let count=max(1.,stride*0.5);
    let step=stride/count;
    var sum=vec4f(0.);
    for(var y=0u;y<u32(count);y++){
        for(var x=0u;x<u32(count);x++){
            sum+=tap((origin+(vec2f(f32(x),f32(y))+0.5)*step)*delta);
        }
    }
    textureStore(dst,id.xy,sum/(count*count));
}

// Weights and fractional offsets collapse adjacent taps into one fetch.
@compute @workgroup_size(16,8)
fn paired(@builtin(global_invocation_id) id:vec3u) {
    if any(id.xy >= textureDimensions(dst)) {return;}
    let delta=1./vec2f(textureDimensions(src));
    let uv=(vec2f(id.xy)+0.5)*delta;
    let axis=vec2f(p[0],p[1])*delta;
    var sum=tap(uv)*p[2];
    for(var i=3u;i<arrayLength(&p);i+=2u){
        let offset=p[i]*axis;
        sum+=(tap(uv+offset)+tap(uv-offset))*p[i+1u];
    }
    textureStore(dst,id.xy,sum);
}

fn corners(uv:vec2f,d:vec2f)->vec4f {
    let cross=vec2f(d.x,-d.y);
    return tap(uv+d)+tap(uv-d)+tap(uv+cross)+tap(uv-cross);
}
@compute @workgroup_size(16,8)
fn down(@builtin(global_invocation_id) id:vec3u) {
    if any(id.xy >= textureDimensions(dst)) {return;}
    let delta=1./vec2f(textureDimensions(src));
    let uv=(vec2f(id.xy)*2.+1.+vec2f(p[0],p[1]))*delta;
    textureStore(dst,id.xy,(tap(uv)*4.+corners(uv,delta*p[2]))*0.125);
}
@compute @workgroup_size(16,8)
fn up(@builtin(global_invocation_id) id:vec3u) {
    if any(id.xy >= textureDimensions(dst)) {return;}
    let delta=1./vec2f(textureDimensions(src));
    let uv=(vec2f(id.xy)+0.5)*0.5*delta;
    let d=delta*p[0];
    let a=vec2f(2.*d.x,0.);
    let b=vec2f(0.,2.*d.y);
    textureStore(dst,id.xy,(corners(uv,d)*2.+tap(uv+a)+tap(uv-a)+tap(uv+b)+tap(uv-b))/12.);
}

fn over(old:vec4f,ink:vec4f,coverage:f32)->vec4f {
    return mix(old,vec4f(ink.rgb,1.),ink.a*coverage);
}
// Composite at full resolution. Color and coverage remain independent of blur resolution.
@compute @workgroup_size(16,8)
fn resolve(@builtin(global_invocation_id) id:vec3u) {
    if any(id.xy >= textureDimensions(dst)) {return;}
    let pos=id.xy+vec2u(u32(p[0]),u32(p[1]));
    let pixel=vec2f(pos)+0.5;
    let old=textureLoad(canvas,pos,0);
    let uv=(pixel-vec2f(p[2],p[3]))/(p[4]*vec2f(textureDimensions(src)));
    let blurred=tap(uv);
    if p[5]<0. {
        textureStore(dst,id.xy,mix(old,blurred,textureLoad(mask,id.xy,0).a));
        return;
    }
    let half_size=vec2f(p[8],p[9]);
    let q=abs(pixel-vec2f(p[6],p[7]))-half_size+p[5];
    let dist=length(max(q,vec2f(0.)))+min(max(q.x,q.y),0.)-p[5];
    let inside=clamp(0.5-dist,0.,1.);
    let base=mix(old,blurred,inside);
    let tinted=over(base,vec4f(p[10],p[11],p[12],p[13]),inside);
    let line=clamp(0.5+p[14]-dist,0.,1.)-clamp(0.5-p[14]-dist,0.,1.);
    textureStore(dst,id.xy,over(tinted,vec4f(p[15],p[16],p[17],p[18]),line));
}
