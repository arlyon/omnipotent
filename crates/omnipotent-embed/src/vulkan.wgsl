// EmbeddingGemma 2 text encoder. Matrices are row-major, channels contiguous.
struct Params { rows: u32, width: u32, cols: u32, mode: u32, scale: f32 }
var<push_constant> p: Params;
@group(0) @binding(0) var<storage,read> a: array<f32>;
@group(0) @binding(1) var<storage,read> b: array<f32>;
@group(0) @binding(2) var<storage,read_write> out: array<f32>;
@group(0) @binding(3) var<storage,read> ranges: array<vec2<u32>>;
@group(0) @binding(4) var<storage,read> v: array<f32>;

// 64 x 64 output tile, 16-wide reduction. Weights are [output, input].
var<workgroup> lhs: array<vec4<f32>, 256>;
var<workgroup> rhs: array<vec4<f32>, 256>;
@compute @workgroup_size(16,16)
fn linear(@builtin(workgroup_id) g: vec3<u32>, @builtin(local_invocation_id) l: vec3<u32>) {
    let row = g.y*64 + l.y*4;
    let col = g.x*64 + l.x*4;
    var sums: array<vec4<f32>,4>;
    for (var k = 0u; k < p.width; k += 16u) {
        let i = row*p.width+k+l.x;
        let j = (g.x*64+l.y*4)*p.width+k+l.x;
        // The input buffer is padded to whole tiles. All model widths divide by 64.
        lhs[l.x*16+l.y] = vec4(a[i], a[i+p.width], a[i+2*p.width], a[i+3*p.width]);
        rhs[l.x*16+l.y] = vec4(b[j], b[j+p.width], b[j+2*p.width], b[j+3*p.width]);
        workgroupBarrier();
        for (var t=0u; t<16u; t++) {
            let u = lhs[t*16+l.y]; let w = rhs[t*16+l.x];
            sums[0] += u.x*w; sums[1] += u.y*w; sums[2] += u.z*w; sums[3] += u.w*w;
        }
        workgroupBarrier();
    }
    for (var r=0u; r<4u; r++) {
        let i = (row+r)*p.cols+col;
        out[i]=sums[r].x; out[i+1]=sums[r].y; out[i+2]=sums[r].z; out[i+3]=sums[r].w;
    }
}

var<workgroup> reduce: array<f32,128>;
fn sum(lane:u32, x:f32) -> f32 {
    reduce[lane]=x; workgroupBarrier();
    for(var d=64u; d>0u; d/=2u) {
        if lane<d {reduce[lane]+=reduce[lane+d];}
        workgroupBarrier();
    }
    let result=reduce[0]; workgroupBarrier(); return result;
}
// mode 0: normalize, 1: add to residual and scale, 2: normalize projected PLE.
@compute @workgroup_size(128)
fn norm(@builtin(workgroup_id) g:vec3<u32>,@builtin(local_invocation_index) lane:u32) {
    let base=g.x*p.width;
    let factor=select(1.0,p.scale,p.mode==2u);
    var ss=0.0;
    for(var i=lane;i<p.width;i+=128u) { let x=a[base+i]*factor; ss+=x*x; }
    let inv=inverseSqrt(sum(lane,ss)/f32(p.width)+0.000001);
    for(var i=lane;i<p.width;i+=128u) {
        let x=a[base+i]*factor*inv*b[i];
        if p.mode==1u {out[base+i]=(out[base+i]+x)*p.scale;} else {out[base+i]=x;}
    }
}
@compute @workgroup_size(128)
fn rotate(@builtin(workgroup_id) g:vec3<u32>,@builtin(local_invocation_index) lane:u32) {
    let base=g.x*p.width;
    let token=g.x/p.cols;
    let position=token-ranges[token].x;
    for(var i=lane;i<p.width/2;i+=128u) {
        let pair=base+i+p.width/2;
        let x=out[base+i]; let y=out[pair];
        let c=b[position*p.width+i*2]; let s=b[position*p.width+i*2+1];
        out[base+i]=x*c-y*s; out[pair]=y*c+x*s;
    }
}
@compute @workgroup_size(128)
fn gate(@builtin(global_invocation_id) g:vec3<u32>) {
    let i=g.x;
    if i>=p.rows*p.width {return;}
    let x=a[i];
    let mul=b[(i/p.width)*p.cols+p.mode+i%p.width];
    out[i]=0.5*x*(1.0+tanh(0.79788456*(x+0.044715*x*x*x)))*mul;
}

var<workgroup> scores:array<f32,384>;
@compute @workgroup_size(128)
fn attention(@builtin(workgroup_id) g:vec3<u32>,@builtin(local_invocation_index) lane:u32) {
    // Each query head can only read its own packed sequence. Both windows exceed 384.
    let span=ranges[g.x/4]; let count=span.y-span.x;
    let q=g.x*p.width;
    let kv=span.x*512+((g.x%4)/(4/p.cols))*p.width;
    var best=-3.4e38;
    for(var j=lane;j<count;j+=128u) {
        var dot_product=0.0;
        for(var i=0u;i<p.width;i++) {dot_product+=a[q+i]*b[kv+j*512+i];}
        scores[j]=dot_product; best=max(best,dot_product);
    }
    reduce[lane]=best; workgroupBarrier();
    for(var d=64u;d>0u;d/=2u) {
        if lane<d {reduce[lane]=max(reduce[lane],reduce[lane+d]);}
        workgroupBarrier();
    }
    best=reduce[0]; workgroupBarrier();
    var total=0.0;
    for(var j=lane;j<count;j+=128u) {let x=exp(scores[j]-best);scores[j]=x;total+=x;}
    let inv=1.0/sum(lane,total);
    for(var i=lane;i<p.width;i+=128u) {
        var x=0.0;
        for(var j=0u;j<count;j++) {x+=scores[j]*v[kv+j*512+i];}
        out[q+i]=x*inv;
    }
}
