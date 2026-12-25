/* ---------- studio 3D : le vrai modele de la voiture, ses livrees, ses pneus, sa posture ---------- */
const M4 = {
  mul(a, b) { const o = new Float32Array(16); for (let c = 0; c < 4; c++) for (let r = 0; r < 4; r++) o[c * 4 + r] = a[r] * b[c * 4] + a[4 + r] * b[c * 4 + 1] + a[8 + r] * b[c * 4 + 2] + a[12 + r] * b[c * 4 + 3]; return o; },
  id: () => new Float32Array([1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1]),
  tr: (x, y, z) => new Float32Array([1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, x, y, z, 1]),
  sc: (x, y, z) => new Float32Array([x, 0, 0, 0, 0, y, 0, 0, 0, 0, z, 0, 0, 0, 0, 1]),
  rx(a) { const c = Math.cos(a), s = Math.sin(a); return new Float32Array([1, 0, 0, 0, 0, c, s, 0, 0, -s, c, 0, 0, 0, 0, 1]); },
  ry(a) { const c = Math.cos(a), s = Math.sin(a); return new Float32Array([c, 0, -s, 0, 0, 1, 0, 0, s, 0, c, 0, 0, 0, 0, 1]); },
  rz(a) { const c = Math.cos(a), s = Math.sin(a); return new Float32Array([c, s, 0, 0, -s, c, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1]); },
  persp(f, a, n, z) { const t = 1 / Math.tan(f / 2); return new Float32Array([t / a, 0, 0, 0, 0, t, 0, 0, 0, 0, (z + n) / (n - z), -1, 0, 0, 2 * z * n / (n - z), 0]); },
  look(e, t) { const z = V3.norm(V3.sub(e, t)), x = V3.norm(V3.cross([0, 1, 0], z)), y = V3.cross(z, x); return new Float32Array([x[0], y[0], z[0], 0, x[1], y[1], z[1], 0, x[2], y[2], z[2], 0, -V3.dot(x, e), -V3.dot(y, e), -V3.dot(z, e), 1]); },
};
const V3 = { sub: (a, b) => [a[0] - b[0], a[1] - b[1], a[2] - b[2]], add: (a, b, k = 1) => [a[0] + b[0] * k, a[1] + b[1] * k, a[2] + b[2] * k], dot: (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2], cross: (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]], norm(a) { const l = Math.hypot(...a) || 1; return [a[0] / l, a[1] / l, a[2] / l]; } };
const hexRgb = c => [1, 3, 5].map(i => parseInt(c.slice(i, i + 2), 16) / 255);
const ease = x => x < 0 ? 0 : x > 1 ? 1 : x * x * (3 - 2 * x);

/* lecture d'une texture du jeu : DDS (compresse ou brut), PNG ou JPG */
function parseDds(buf) {
  const u = new DataView(buf); if (buf.byteLength < 128 || u.getUint32(0, true) !== 0x20534444) return null;
  const H = u.getUint32(12, true), W = u.getUint32(16, true), mips = Math.max(1, u.getUint32(28, true)), fl = u.getUint32(80, true), cc = u.getUint32(84, true), bits = u.getUint32(88, true), mask = [92, 96, 100, 104].map(o => u.getUint32(o, true));
  if (!W || !H || W > 16384 || H > 16384) return null;
  let off = 128, f = null;
  if (fl & 4) {
    const s = String.fromCharCode(cc & 255, cc >> 8 & 255, cc >> 16 & 255, cc >> 24 & 255);
    if (s === "DX10") { const d = u.getUint32(128, true); off = 148; f = { 71: "dxt1", 72: "dxt1", 74: "dxt3", 75: "dxt3", 77: "dxt5", 78: "dxt5", 80: "bc4", 83: "bc5", 98: "bc7", 99: "bc7" }[d]; if (d === 28 || d === 29 || d === 87) f = d === 87 ? "bgra" : "rgba"; }
    else f = { DXT1: "dxt1", DXT3: "dxt3", DXT2: "dxt3", DXT5: "dxt5", DXT4: "dxt5", ATI1: "bc4", BC4U: "bc4", ATI2: "bc5", BC5U: "bc5" }[s];
    if (!f) return null;
  }
  const lv = []; let w = W, h_ = H;
  for (let i = 0; i < mips; i++) {
    const raw = !f || f === "rgba" || f === "bgra", bpp = f ? 4 : bits / 8, size = raw ? w * h_ * bpp : Math.ceil(w / 4) * Math.ceil(h_ / 4) * (f === "dxt1" || f === "bc4" ? 8 : 16);
    if (off + size > buf.byteLength) break;
    lv.push({ w, h: h_, data: new Uint8Array(buf, off, size), bpp }); off += size; if (w === 1 && h_ === 1) break; w = Math.max(1, w >> 1); h_ = Math.max(1, h_ >> 1);
  }
  if (!lv.length) return null;
  if (!f || f === "rgba" || f === "bgra") {
    const l = lv[0], n = l.w * l.h, o = new Uint8Array(n * 4), mk = f === "rgba" ? [255, 0xff00, 0xff0000, 0xff000000] : f === "bgra" ? [0xff0000, 0xff00, 255, 0xff000000] : mask, lum = !f && (fl & 0x20000);
    const ch = mk.map(m => { m >>>= 0; if (!m) return null; let s = 0; while (!((m >>> s) & 1)) s++; const mx = m >>> s; return [s, mx]; });
    for (let i = 0; i < n; i++) { let v = 0; for (let b = 0; b < l.bpp; b++) v |= l.data[i * l.bpp + b] << (8 * b); v >>>= 0; for (let c = 0; c < 4; c++) o[i * 4 + c] = ch[c] ? ((v >>> ch[c][0]) & ch[c][1]) * 255 / ch[c][1] : c === 3 ? (fl & 2 ? v & 255 : 255) : lum && ch[0] ? o[i * 4] : 0; }
    return { W, H, f: "raw", lv: [{ w: l.w, h: l.h, data: o }] };
  }
  return { W, H, f, lv };
}

const VS = `#version 300 es
layout(location=0) in vec3 p; layout(location=1) in vec3 n; layout(location=2) in vec2 t;
uniform mat4 uM,uVP; uniform float uFlip,uY0; out vec3 wp,wn,cp; out vec2 uv;
void main(){ cp=p; vec4 w=uM*vec4(p,1.); if(uFlip>.5) w.y=2.*uY0-w.y; wp=w.xyz; wn=mat3(uM)*n; if(uFlip>.5) wn.y=-wn.y; uv=t; gl_Position=uVP*w; }`;
const FS = `#version 300 es
precision highp float; in vec3 wp,wn,cp; in vec2 uv; out vec4 o;
uniform sampler2D tD,tT,tM,tN; uniform vec4 uHas; uniform vec4 uK; uniform vec4 uF; uniform vec4 uTint; uniform vec4 uFin; uniform vec3 uEye,uLi,uGlow; uniform vec4 uClip; uniform float uFlip,uAT,uBl,uOn,uExp;
vec3 L(vec3 c){return pow(c,vec3(2.2));}
float tube(vec2 q,float x,float w,float s){ return smoothstep(w+s,w-s*.6,abs(q.x-x))*smoothstep(3.6+s,3.2-s,abs(q.y)); }
vec3 env(vec3 d,float r){
  vec3 c=mix(vec3(.012,.014,.018),vec3(.075,.085,.1),smoothstep(-.25,.9,d.y))*uOn;
  float s=.04+r*1.1;
  if(d.y>.02){ vec2 q=d.xz/d.y*1.7; float fade=smoothstep(.02,.22,d.y);
    c+=fade*(vec3(1.,.98,.95)*tube(q,0.,.34,s)*uLi.x*3.4+vec3(.9,.95,1.)*(tube(q,1.9,.22,s)*uLi.y+tube(q,-1.9,.22,s)*uLi.z)*2.6)/(1.+r*1.6); }
  c+=vec3(.55,.66,.85)*pow(max(0.,1.-abs(d.y-.09)*(5.5-r*3.)),2.)*(.24*uLi.y+.24*uLi.z)*(.35+.65*smoothstep(.1,.9,abs(d.x)));
  return c; }
void main(){
  if(uClip.w>.5&&(wp.z-uClip.x)*uClip.y<0.) discard;
  vec4 d=uHas.x>.5?texture(tD,uv):vec4(.32,.33,.35,0.); vec3 b=L(d.rgb);
  if(uAT>.5&&d.a<.45) discard;
  vec3 det=vec3(1.); if(uHas.y>.5) det=L(texture(tT,uv*uK.z).rgb); 
  bool paint=uTint.a>.5; if(paint){ det=uTint.rgb; if(uFin.z>0.){ vec2 q=floor(uv*uK.z*160.); float h=fract(sin(dot(q,vec2(12.9898,78.233)))*43758.5453); det*=1.+uFin.z*(h-.45)*smoothstep(9.,1.5,distance(uEye,wp)); } }
  if(uHas.y>.5||paint) b*=mix(det,vec3(1.),d.a);
  vec3 m=uHas.z>.5?texture(tM,uv).rgb:vec3(.5,.6,.5); vec3 N=normalize(wn),V=normalize(uEye-wp);
  if(uHas.w>.5){ vec3 q=texture(tN,uv).xyz*2.-1.; vec3 dx=dFdx(wp),dy=dFdy(wp); vec2 a=dFdx(uv),e=dFdy(uv); vec3 T=dx*e.y-dy*a.y,B=dy*a.x-dx*e.x; float l=max(dot(T,T),dot(B,B)); if(l>0.) N=normalize(N+(T*q.x-B*q.y)*inversesqrt(l)*.75); }
  if(dot(N,V)<0.) N=-N; float nv=max(dot(N,V),0.);
  vec3 key=normalize(vec3(.25,1.,.35)); float hemi=.5+.5*N.y;
  float amb=mix(.35,1.05,hemi), dir=max(dot(N,key),0.)*uLi.x*1.15+max(dot(N,normalize(vec3(1.,.45,.2))),0.)*uLi.y*.55+max(dot(N,normalize(vec3(-1.,.45,-.1))),0.)*uLi.z*.55;
  vec3 c=b*(uK.x*amb*1.5*uOn+uK.y*dir*1.9);
  float gl=clamp(m.g*uFin.x,0.,1.),rf=m.b*uFin.y, fr=min(uF.x+pow(1.-nv,max(uF.y,1.)),max(uF.z,.0)); vec3 R=reflect(-V,N); float ro=1.-gl;
  float sp=rf*fr; if(paint){ sp=max(sp,(.045+.75*pow(1.-nv,4.))*uFin.y*smoothstep(.02,.4,m.b+.2)*(1.-d.a*.2)); ro=mix(.55,.05,clamp(uFin.x,0.,1.)); }
  ro=clamp(ro+length(fwidth(N))*.9,0.,1.); vec3 e=env(R,ro); c+=e*sp+e*max(m.r*.03*uFin.y,0.);
  float al=1.; if(uBl>.5){ al=clamp(d.a+sp*.6,0.,1.); c=c*d.a+e*max(sp,.05); }
  float edge=uClip.w>.5?exp(-abs(wp.z-uClip.x)*uClip.z):0.; c+=uGlow*edge*2.4;
  if(uFlip>.5) c*=smoothstep(-1.1,.12,wp.y-uK.w)*.5;
  c*=uExp; c=(c*(2.51*c+.03))/(c*(2.43*c+.59)+.14); o=vec4(pow(clamp(c,0.,1.),vec3(1./2.2)),1.)*(uBl>.5?al:1.); if(uBl<.5) o.a=1.; }`;
const VS_F = `#version 300 es
layout(location=0) in vec2 p; uniform mat4 uVP; uniform float uY0; out vec3 w; void main(){ w=vec3(p.x*13.,uY0,p.y*13.); gl_Position=uVP*vec4(w,1.); }`;
const FS_F = `#version 300 es
precision highp float; in vec3 w; out vec4 o; uniform vec4 uBox; uniform vec3 uLi,uEye; uniform float uOn,uMove,uLift;
void main(){ float r=length(w.xz); vec2 q=abs(w.xz-uBox.xy)-uBox.zw+.22; float ds=length(max(q,0.))+min(max(q.x,q.y),0.); float sh=mix(1.,.16+.12*uLift,smoothstep(.34+uLift*.5,-.16,ds))*mix(1.,.72,smoothstep(1.5,0.,ds));
  float lit=(.05*uLi.x*exp(-r*r*.06)+.03*(uLi.y*exp(-pow(w.x-2.3,2.)*.5)+uLi.z*exp(-pow(w.x+2.3,2.)*.5))*exp(-r*r*.03)+.012*uOn);
  float ln=0.; if(uMove>.001){ float z=fract((w.z+uMove)*.25); ln=smoothstep(.03,.0,abs(abs(w.x)-1.75))*smoothstep(.5,.48,z)*.18; }
  vec3 c=vec3(.93,.97,1.)*lit*sh+vec3(.8,.88,1.)*ln*exp(-r*.25); float a=mix(.78,1.,smoothstep(1.5,7.,r)); c=c*.55; c=pow(c/(c+.6)*1.5,vec3(1./2.2)); c=mix(c,vec3(.034,.039,.047),smoothstep(3.2,10.5,r)); o=vec4(c*a,a); }`;
/* cuisson : la carrosserie est dessinee a plat dans sa texture, et chaque decalcomanie y est projetee depuis la 3D */
const VS_B = `#version 300 es
layout(location=0) in vec3 p; layout(location=1) in vec3 n; layout(location=2) in vec2 t; uniform vec2 uO; out vec3 wp,wn; void main(){ wp=p; wn=n; gl_Position=vec4((t+uO)*2.-1.,0.,1.); }`;
const FS_B = `#version 300 es
precision highp float; in vec3 wp,wn; out vec4 o; uniform sampler2D tI,tA; uniform vec3 uP,uN,uU,uV; uniform vec3 uS; uniform vec2 uR;
void main(){ vec3 r=wp-uP; vec2 q=vec2(dot(r,uU)/uS.x+.5,.5-dot(r,uV)/uS.y); if(abs(dot(r,uN))>uS.z||dot(normalize(wn),uN)<.2||q.x<0.||q.y<0.||q.x>1.||q.y>1.) discard;
  vec4 c=textureLod(tI,q,0.); if(c.a<.01) discard; vec3 s=texture(tA,gl_FragCoord.xy/uR).rgb; float ao=max(s.r,max(s.g,s.b)); o=vec4(c.rgb*mix(.55,1.,smoothstep(.1,.95,ao)),c.a); }`;
const VS_Q = `#version 300 es
layout(location=0) in vec2 p; out vec2 q; void main(){ q=p*.5+.5; gl_Position=vec4(p,0.,1.); }`;
const FS_Q = `#version 300 es
precision highp float; in vec2 q; out vec4 o; uniform sampler2D tI; uniform vec4 uMul; void main(){ o=textureLod(tI,q,0.)*uMul; }`;
/* reglages en cours : valeur et ecart avec l'origine */
function carFields() {
  const fields = (S.cur.groups || []).flatMap(g => g.fields), F = (k, ax) => fields.find(f => f.key.toUpperCase() === k && f.sec.toUpperCase().startsWith(ax)), val = f => f ? nm(getIni(f.file, f.sec, f.key) ?? f.base) : null, dv = f => f ? (val(f) ?? 0) - (nm(f.base) ?? 0) : 0;
  return { F, val, dv };
}
/* hauteur, carrossage, pincement et pneus de la voiture ouverte, appliques au modele */
function poseOf(e) {
  const { F, val, dv } = carFields(), cmp = S.cur.compounds || { list: [] }, cIdx = () => { const v = cmp.file ? nm(getIni(cmp.file, "COMPOUND_DEFAULT", "INDEX") ?? cmp.index) : null; return v ?? 0; }, c0 = cmp.list[nm(cmp.index) ?? 0] || cmp.list[0];
  const P = e.pose, c = cmp.list[cIdx()] || c0, rat = (f, ax, k) => { const f_ = F(f, ax), a = f_ && nm(f_.base) ? val(f_) / nm(f_.base) : 1; return a * (c && c0 && c0[k] && c[k] ? c[k] / c0[k] : 1); }, cl = (v, a, b) => Math.max(a, Math.min(b, v || 0));
    P.f = cl(dv(F("ROD_LENGTH", "FRONT")), -.12, .15); P.r = cl(dv(F("ROD_LENGTH", "REAR")), -.12, .15); P.cf = cl(dv(F("STATIC_CAMBER", "FRONT")), -12, 12); P.cr = cl(dv(F("STATIC_CAMBER", "REAR")), -12, 12); P.tf = cl(dv(F("TOE_OUT", "FRONT")) * 4, -.2, .2); P.tr = cl(dv(F("TOE_OUT", "REAR")) * 4, -.2, .2);
    P.kf = cl(rat("RADIUS", "FRONT", "fr"), .8, 1.3); P.kr = cl(rat("RADIUS", "REAR", "rr"), .8, 1.3); P.wf = cl(rat("WIDTH", "FRONT", "fw"), .6, 1.6); P.wr = cl(rat("WIDTH", "REAR", "rw"), .6, 1.6); const R = e.y0 !== undefined && e.m?.pivots.lf ? e.m.pivots.lf[1] - e.y0 : .32; P.f += R * (P.kf - 1); P.r += R * (P.kr - 1);
}

/* decors qui ont un sens : ils pointent vers l'avant des deux cotes */
const SYM = ["side", "diag", "fade", "sill", "check"], FREE = d => d.type !== "stripes" && d.type !== "sill";
/* styles tout prets : couleurs, jantes et decors, a modifier ensuite */
const STYLES = [
  { n: "Bandes blanches", c: "#1f3f73", r: "#c9ccd1", d: [["stripes", "#f1f2f4"]] },
  { n: "Noir et bronze", c: "#17191c", r: "#8d6b3c", f: "matte", d: [] },
  { n: "Rallye", c: "#e9eaec", r: "#e9eaec", d: [["diag", "#b3262b"], ["sill", "#1b1e22"]] },
  { n: "Damier", c: "#d8b13a", r: "#17191c", d: [["check", "#15171a"]] },
  { n: "Dégradé", c: "#c3c8ce", r: "#2c3036", f: "metal", d: [["fade", "#12315e"]] },
  { n: "Course", c: "#a81f26", r: "#d5d8dc", d: [["side", "#f1f2f4"], ["num", "#f1f2f4", { text: "7" }]] },
  { n: "Vert anglais", c: "#1d3b2c", r: "#b08d4a", f: "metal", d: [["stripes", "#d9c48a", { size: .42 }]] },
  { n: "Titane", c: "#565b61", r: "#17191c", f: "satin", d: [["sill", "#c9662a"], ["side", "#c9662a"]] },
];
class Studio3D {
  /* share : une deuxieme voiture dans la meme image (test 400 m) */
  constructor(cv, share) {
    const gl = this.gl = share ? share.gl : cv.getContext("webgl2", { antialias: true, alpha: false, powerPreference: "high-performance" }); this.cv = cv;
    if (!gl) throw new Error("La 3D n'est pas disponible sur ce PC (WebGL 2).");
    this.xt = { s3: gl.getExtension("WEBGL_compressed_texture_s3tc"), bp: gl.getExtension("EXT_texture_compression_bptc"), rg: gl.getExtension("EXT_texture_compression_rgtc"), an: gl.getExtension("EXT_texture_filter_anisotropic") };
    const prog = (v, f) => { const p = gl.createProgram(); for (const [t, s] of [[gl.VERTEX_SHADER, v], [gl.FRAGMENT_SHADER, f]]) { const x = gl.createShader(t); gl.shaderSource(x, s); gl.compileShader(x); if (!gl.getShaderParameter(x, gl.COMPILE_STATUS) && !gl.isContextLost()) throw new Error("3D : " + gl.getShaderInfoLog(x)); gl.attachShader(p, x); } gl.linkProgram(p); const u = {}; for (let i = 0; i < gl.getProgramParameter(p, gl.ACTIVE_UNIFORMS); i++) { const n = gl.getActiveUniform(p, i).name; u[n] = gl.getUniformLocation(p, n); } return { p, u }; };
    this.prog = prog; this.pg = share ? share.pg : { car: prog(VS, FS), floor: prog(VS_F, FS_F), bake: prog(VS_B, FS_B), quad: prog(VS_Q, FS_Q) };
    const qb = gl.createBuffer(); this.quad = gl.createVertexArray(); gl.bindVertexArray(this.quad); gl.bindBuffer(gl.ARRAY_BUFFER, qb); gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 1, -1, -1, 1, 1, 1]), gl.STATIC_DRAW); gl.enableVertexAttribArray(0); gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
    gl.bindVertexArray(null);
    this.tex = new Map(); this.white = this.mkTex(1, 1, new Uint8Array([255, 255, 255, 255]));
    this.cam = { a: .7, e: .12, d: 6.4, t: [0, .55, 0] }; this.goal = { a: .72, e: .16, d: 5.6, t: [0, .55, 0] };
    this.pose = { f: 0, r: 0, cf: 0, cr: 0, tf: 0, tr: 0, kf: 1, kr: 1, wf: 1, wr: 1 }; this.cur = { ...this.pose }; this.bounce = { y: 0, v: 0, w: 9, z: .3 };
    this.time = 0; this.spin = 0; this.roll = 0; this.li = [0, 0, 0]; this.set = this.newSet(""); this.prev = null; this.wave = 1; this.pit = null; this.dead = false;
  }
  newSet(skin) { return { skin, tint: {}, fin: { g: 1, r: 1, f: 0 }, baked: {}, files: new Set() }; }
  mkTex(w, h, data, rep = true) {
    const gl = this.gl, t = gl.createTexture(); gl.bindTexture(gl.TEXTURE_2D, t); gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, w, h, 0, gl.RGBA, gl.UNSIGNED_BYTE, data);
    this.params(rep, true); return t;
  }
  params(rep, gen) { const gl = this.gl; if (gen) gl.generateMipmap(gl.TEXTURE_2D); gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR); gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR); if (!rep) for (const k of [gl.TEXTURE_WRAP_S, gl.TEXTURE_WRAP_T]) gl.texParameteri(gl.TEXTURE_2D, k, gl.CLAMP_TO_EDGE); if (this.xt.an) gl.texParameterf(gl.TEXTURE_2D, this.xt.an.TEXTURE_MAX_ANISOTROPY_EXT, 8); }
  async load(id, onp) {
    this.id = id; this.base = `/studio/${TOKEN}/`; const r = await fetch(`/studio/${TOKEN}/model/${encodeURIComponent(id)}`);
    if (!r.ok) throw new Error(await r.text() || "Modèle 3D illisible."); const buf = await r.arrayBuffer(); if (this.dead) return;
    const n = new DataView(buf).getUint32(0, true), m = this.m = JSON.parse(new TextDecoder().decode(new Uint8Array(buf, 4, n))), gl = this.gl, v0 = 4 + n, i0 = v0 + m.vbytes; this.buf = buf; this.have = new Set(m.textures);
    const vb = gl.createBuffer(), ib = gl.createBuffer(); gl.bindVertexArray(null); gl.bindBuffer(gl.ARRAY_BUFFER, vb); gl.bufferData(gl.ARRAY_BUFFER, new Uint8Array(buf, v0, m.vbytes), gl.STATIC_DRAW); gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, ib); gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, new Uint8Array(buf, i0, m.ibytes), gl.STATIC_DRAW);
    const bb = [1e9, 1e9, 1e9, -1e9, -1e9, -1e9], wb = {};
    for (const g of m.groups) {
      g.vao = gl.createVertexArray(); gl.bindVertexArray(g.vao); gl.bindBuffer(gl.ARRAY_BUFFER, vb); gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, ib);
      gl.enableVertexAttribArray(0); gl.vertexAttribPointer(0, 3, gl.FLOAT, false, 24, g.vo); gl.enableVertexAttribArray(1); gl.vertexAttribPointer(1, 3, gl.BYTE, true, 24, g.vo + 12); gl.enableVertexAttribArray(2); gl.vertexAttribPointer(2, 2, gl.FLOAT, false, 24, g.vo + 16);
      g.dv = new DataView(buf, v0 + g.vo, g.vn * 24); g.ix = new Uint32Array(buf, i0 + g.io, g.in); const st = Math.max(1, Math.floor(g.vn / 4000)), w = g.part === "body" ? bb : wb[g.part] ||= [1e9, 1e9, 1e9, -1e9, -1e9, -1e9];
      for (let i = 0; i < g.vn; i += g.part === "body" ? st : 1) for (let c = 0; c < 3; c++) { const x = g.dv.getFloat32(i * 24 + c * 4, true); if (x < w[c]) w[c] = x; if (x > w[c + 3]) w[c + 3] = x; }
      const mt = m.mats[g.mat]; mt.tris = (mt.tris || 0) + g.in / 3; if (g.part !== "body") mt.wheel = (mt.wheel || 0) + g.in / 3;
    }
    gl.bindVertexArray(null); this.wb = wb; const ws = Object.values(wb); this.y0 = ws.length ? Math.min(...ws.map(w => w[1])) : bb[1];
    if (bb[3] - bb[0] > 40 || bb[5] - bb[2] > 40 || bb[5] - bb[2] < .5) throw new Error("protégé");
    // boite de la caisse sans les pieces perdues au loin
    this.bb = bb; for (const w of ws) for (let c = 0; c < 3; c++) { bb[c] = Math.min(bb[c], w[c]); bb[c + 3] = Math.max(bb[c + 3], w[c + 3]); }
    const len = bb[5] - bb[2]; this.center = [0, this.y0 + (bb[4] - this.y0) * .42, (bb[2] + bb[5]) / 2]; this.len = len; this.goal.t = this.center.slice(); this.goal.d = len * 1.28; this.cam = { a: 2.2, e: .04, d: len * .82, t: V3.add(this.center, [0, -.12, 0]) }; this.t0 = null;
    const names = []; for (const k of ["txDiffuse", "txDetail", "txMaps", "txNormal"]) for (const g of [...m.groups].sort((a, b) => b.in - a.in)) { const t = m.mats[g.mat].t[k]; if (t && !names.includes(t)) names.push(t); }
    this.all = names; this.onp = onp;
  }
  key(set, name) { return (set.files.has(name) ? set.skin : "") + "|" + name; }
  /* charge les textures d'une livree ; celles deja en memoire ne sont pas relues */
  async loadSet(set, onp) {
    const todo = this.all.filter(n => !this.tex.has(this.key(set, n)) && (set.files.has(n) || this.have.has(n))); let k = 0, i = 0;
    const one = async () => { while (i < todo.length && !this.dead) { const n = todo[i++], key = this.key(set, n); this.tex.set(key, null); try { this.tex.set(key, await this.fetchTex(set.files.has(n) ? set.skin : "-", n)); } catch (e) { } onp?.(++k / todo.length); } };
    await Promise.all([one(), one(), one(), one()]);
  }
  async fetchTex(skin, name) {
    const r = await fetch(`/studio/${TOKEN}/tex/${encodeURIComponent(this.id)}/${encodeURIComponent(skin)}/${encodeURIComponent(name)}`); if (!r.ok) return null; const buf = await r.arrayBuffer(); if (this.dead) return null;
    const gl = this.gl, d = parseDds(buf), t = gl.createTexture();
    if (d) {
      const F = { dxt1: this.xt.s3?.COMPRESSED_RGBA_S3TC_DXT1_EXT, dxt3: this.xt.s3?.COMPRESSED_RGBA_S3TC_DXT3_EXT, dxt5: this.xt.s3?.COMPRESSED_RGBA_S3TC_DXT5_EXT, bc7: this.xt.bp?.COMPRESSED_RGBA_BPTC_UNORM_EXT, bc4: this.xt.rg?.COMPRESSED_RED_RGTC1_EXT, bc5: this.xt.rg?.COMPRESSED_RED_GREEN_RGTC2_EXT }[d.f];
      gl.bindTexture(gl.TEXTURE_2D, t); t.w = d.W; t.h = d.H;
      if (d.f === "raw") { gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, d.W, d.H, 0, gl.RGBA, gl.UNSIGNED_BYTE, d.lv[0].data); this.params(true, true); }
      else { if (!F) return null; gl.getError(); d.lv.forEach((l, i) => gl.compressedTexImage2D(gl.TEXTURE_2D, i, F, l.w, l.h, 0, l.data)); if (gl.getError()) return null; gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAX_LEVEL, d.lv.length - 1); this.params(true, false); }
      return t;
    }
    const im = await createImageBitmap(new Blob([buf]), { premultiplyAlpha: "none", colorSpaceConversion: "none" }); if (this.dead) return null;
    gl.bindTexture(gl.TEXTURE_2D, t); gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, gl.RGBA, gl.UNSIGNED_BYTE, im); t.w = im.width; t.h = im.height; this.params(true, true); return t;
  }
  get(set, name) { return set.baked[name] || this.tex.get(this.key(set, name)) || null; }
  /* nouvelle apparence : elle balaie la voiture de l'avant vers l'arriere */
  swap(set, instant) { if (instant || calm()) { this.set = set; this.prev = null; this.wave = 1; return; } this.prev = this.set; this.set = set; this.wave = 0; }
  pitStop(mid) { if (calm()) { mid(); return; } this.pit = { t: 0, mid, done: false }; this.goal.a = 1.18; this.goal.e = .1; this.goal.d = this.len * .98; }
  partM(part) {
    const c = this.cur, p = this.m.pivots, r = this.pit ? this.pit.t : 0, up = this.pit ? .17 * (ease(r / .55) - ease((r - 2.75) / .35)) : 0;
    const zf = p.lf?.[2] ?? this.bb[5] - .8, zr = p.lr?.[2] ?? this.bb[2] + .8;
    if (part === "body") { const b = this.bounce.y, f = c.f + b, q = c.r + b * .8, a = Math.atan2(f - q, zf - zr); return M4.mul(M4.tr(0, (f + q) / 2 + up, (zf + zr) / 2), M4.mul(M4.rx(-a), M4.tr(0, 0, -(zf + zr) / 2))); }
    const v = p[part]; if (!v) return M4.id(); const F = part[1] === "f", s = Math.sign(v[0]) || 1, k = F ? c.kf : c.kr, w = F ? c.wf : c.wr, R = v[1] - this.y0;
    let out = 0, turn = 0; if (this.pit) { const o = ease((r - .7) / .6) * (r < 1.65 ? 1 : 1 - ease((r - 1.85) / .65)); out = o * 1.5; turn = o * 2.6; }
    const cam = (F ? c.cf : c.cr) * Math.PI / 180, toe = F ? c.tf : c.tr;
    // decalage de base : le modele porte deja le carrossage d'origine, seul l'ecart est applique
    return M4.mul(M4.tr(v[0] + s * out, v[1] + R * (k - 1) + (this.pit ? up * .7 : 0), v[2]), M4.mul(M4.rz(-s * cam), M4.mul(M4.ry(s * toe + s * turn * .22), M4.mul(M4.rx(this.spin / (R * k || .3)), M4.mul(M4.sc(w, k, k), M4.tr(-v[0], -v[1], -v[2]))))));
  }
  step(dt) {
    this.time += dt; this.t0 ??= this.time; const T = this.time - this.t0, k = 1 - Math.exp(-dt * (T < 3 ? 1.9 : 6)), c = this.cam, g = this.goal;
    // allumage des trois rampes, l'une apres l'autre
    const lamp = (t, p) => t < 0 ? 0 : t < .5 ? (Math.sin(t * 60 + p) > .1 ? .5 : .06) : ease((t - .5) / .5) * .5 + .5; this.li = calm() ? [1, 1, 1] : [lamp(T - .9, 0), lamp(T - .25, 1), lamp(T - .55, 2)];
    c.a += (g.a - c.a) * k; c.e += (g.e - c.e) * k; c.d += (g.d - c.d) * k; for (let i = 0; i < 3; i++) c.t[i] += (g.t[i] - c.t[i]) * k;
    if (this.auto && T > 3.4 && !this.pit) g.a += dt * .16;
    for (const q in this.pose) this.cur[q] += (this.pose[q] - this.cur[q]) * (1 - Math.exp(-dt * 7));
    // la caisse rebondit avec la vraie raideur et le vrai amortissement
    const b = this.bounce; for (let i = 0; i < 4; i++) { b.v += (-b.w * b.w * b.y - 2 * b.z * b.w * b.v) * dt / 4; b.y += b.v * dt / 4; } b.y = Math.max(-.12, Math.min(.12, b.y));
    this.roll += ((this.rolling ? 1 : 0) - this.roll) * (1 - Math.exp(-dt * 1.6)); this.spin += this.roll * 19 * dt; this.dist = (this.dist || 0) + this.roll * 19 * dt;
    if (this.wave < 1) { this.wave = Math.min(1, this.wave + dt / 1.15); if (this.wave >= 1) this.prev = null; }
    if (this.pit) { this.pit.t += dt; if (this.pit.t > 1.7 && !this.pit.done) { this.pit.done = true; this.pit.mid(); } if (this.pit.t > 3.15) { this.pit = null; this.bounce.v = -.75; } }
  }
  busy() { const T = this.time - (this.t0 ?? this.time), g = this.goal, c = this.cam; return T < 3.6 || this.auto || this.rolling || this.roll > .004 || this.pit || this.wave < 1 || Math.abs(g.a - c.a) + Math.abs(g.e - c.e) + Math.abs(g.d - c.d) > .002 || Math.abs(this.bounce.y) + Math.abs(this.bounce.v) > .0006 || Object.keys(this.pose).some(k => Math.abs(this.pose[k] - this.cur[k]) > .0004); }
  /* recule quand l'image est etroite : la voiture reste entiere */
  far() { return this.cam.d * Math.max(1, 1.62 / (this.asp || 1.6)); }
  eye() { const c = { ...this.cam, d: this.far() }; return [c.t[0] + Math.sin(c.a) * Math.cos(c.e) * c.d, Math.max(this.y0 + .12, c.t[1] + Math.sin(c.e) * c.d), c.t[2] + Math.cos(c.a) * Math.cos(c.e) * c.d]; }
  vp(w, h_) { this.asp = w / h_; this.VP = M4.mul(M4.persp(.62, w / h_, .08, 60), M4.look(this.eye(), this.cam.t)); return this.VP; }
  draw(w, h_) {
    const gl = this.gl; if (!this.m) return; gl.bindFramebuffer(gl.FRAMEBUFFER, null); gl.viewport(0, 0, w, h_); gl.clearColor(.034, .039, .047, 1); gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT); gl.enable(gl.DEPTH_TEST); gl.disable(gl.CULL_FACE); const VP = this.vp(w, h_), y0 = this.y0;
    this.mm = {}; for (const p of ["body", "lf", "rf", "lr", "rr"]) this.mm[p] = this.partM(p);
    this.scene(VP, true);
    // sol mouille : la voiture se reflete dessous, puis le sol passe par-dessus en transparence
    const f = this.pg.floor; gl.useProgram(f.p); gl.uniformMatrix4fv(f.u.uVP, false, VP); gl.uniform1f(f.u.uY0, y0); gl.uniform4f(f.u.uBox, (this.bb[0] + this.bb[3]) / 2, (this.bb[2] + this.bb[5]) / 2, (this.bb[3] - this.bb[0]) / 2 * .92, this.len / 2 * .96); gl.uniform3fv(f.u.uLi, this.li); gl.uniform3fv(f.u.uEye, this.eye()); gl.uniform1f(f.u.uOn, .3 + .7 * this.li[1]); gl.uniform1f(f.u.uMove, this.roll > .01 ? this.dist : 0); gl.uniform1f(f.u.uLift, this.pit ? ease(this.pit.t / .5) - ease((this.pit.t - 2.8) / .3) : 0); gl.enable(gl.BLEND); gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA); gl.depthMask(false); gl.clear(gl.DEPTH_BUFFER_BIT); gl.bindVertexArray(this.quad); gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4); gl.depthMask(true); gl.clear(gl.DEPTH_BUFFER_BIT); gl.disable(gl.BLEND);
    this.scene(VP, false);
    gl.bindVertexArray(null);
  }
  scene(VP, flip, eye = this.eye()) {
    const gl = this.gl, { p, u } = this.pg.car; gl.useProgram(p); gl.uniformMatrix4fv(u.uVP, false, VP); gl.uniform3fv(u.uEye, eye); gl.uniform3fv(u.uLi, this.li); gl.uniform1f(u.uOn, .25 + .75 * this.li[1]); gl.uniform1f(u.uFlip, flip ? 1 : 0); gl.uniform1f(u.uY0, this.y0); gl.uniform1f(u.uExp, 1.25);
    ["tD", "tT", "tM", "tN"].forEach((n, i) => gl.uniform1i(u[n], i)); gl.uniform3fv(u.uGlow, hexRgb(PREFS.accent || "#2dd4bf"));
    const z = this.bb[5] + .2 - (this.len + .4) * ease(this.wave), two = this.wave < 1 && this.prev, sets = two ? [[this.set, 1], [this.prev, -1]] : [[this.set, 0]];
    for (const pass of [0, 1]) {
      if (pass) { gl.enable(gl.BLEND); gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA); gl.depthMask(false); }
      for (const [set, side] of sets) { gl.uniform4f(u.uClip, z, side || 1, 14, two ? 1 : 0); for (const g of this.m.groups) this.group(g, set, pass, u); }
    }
    gl.depthMask(true); gl.disable(gl.BLEND);
  }
  group(g, set, pass, u) {
    const gl = this.gl, m = this.m.mats[g.mat], bl = m.blend === 1; if (bl !== !!pass) return; const P = m.p, t = m.t, up = (m.shader || "").toUpperCase(); if (up.includes("FAKECARSHADOWS")) return;
    const bind = (i, n) => { const x = n && this.get(set, n); gl.activeTexture(gl.TEXTURE0 + i); gl.bindTexture(gl.TEXTURE_2D, x || this.white); return x ? 1 : 0; };
    const det = P.useDetail > .5 && t.txDetail, tn = det && set.tint[t.txDetail], tm = !det && set.tint[t.txDiffuse], flat = !t.txNormal || /flat|^nm_|blank/i.test(t.txNormal) || t.txNormal === t.txDiffuse;
    gl.uniform4f(u.uHas, bind(0, t.txDiffuse), det ? bind(1, t.txDetail) : 0, up.includes("MULTIMAP") ? bind(2, t.txMaps) : 0, flat || !up.includes("NM") && !up.includes("MULTIMAP") ? 0 : bind(3, t.txNormal));
    gl.uniform4f(u.uK, P.ksAmbient ?? .4, P.ksDiffuse ?? .4, P.detailUVMultiplier ?? 1, this.y0); gl.uniform4f(u.uF, P.fresnelC ?? 0, P.fresnelEXP ?? 5, P.fresnelMaxLevel ?? 0, 0);
    const c = tn || tm; gl.uniform4f(u.uTint, ...(c ? c.map(x => Math.pow(x, 2.2)) : [0, 0, 0]), c ? 1 : 0); const body = this.paint && (t.txDetail === this.paint || (!det && t.txDiffuse === this.paint)); gl.uniform4f(u.uFin, body ? set.fin.g : 1, body ? set.fin.r : 1, body ? set.fin.f : 0, 0);
    gl.uniform1f(u.uAT, !bl && (m.atest || /_AT(_|$)/.test(up) || up === "KSPERPIXELAT") ? 1 : 0); gl.uniform1f(u.uBl, bl ? 1 : 0); gl.uniformMatrix4fv(u.uM, false, this.mm[g.part]); gl.bindVertexArray(g.vao); gl.drawElements(gl.TRIANGLES, g.in, gl.UNSIGNED_INT, g.io);
  }
  /* point de la carrosserie sous la souris : {p, n} en repere voiture */
  pick(x, y) {
    const w = this.cv.clientWidth, h_ = this.cv.clientHeight, e = this.eye(), c = this.cam, z = V3.norm(V3.sub(c.t, e)), r = V3.norm(V3.cross(z, [0, 1, 0])), u = V3.cross(r, z), t = Math.tan(.31), d = V3.norm(V3.add(V3.add(z, r, (x / w * 2 - 1) * t * w / h_), u, (1 - y / h_ * 2) * t)); let best = 1e9, hit = null;
    const o = [e[0], e[1] - (this.mm?.body[13] || 0), e[2]];
    for (const g of this.m.groups) {
      if (g.part !== "body" || !this.isPaint(this.m.mats[g.mat])) continue; const V = g.dv, I = g.ix;
      for (let i = 0; i < I.length; i += 3) {
        const a = I[i] * 24, b = I[i + 1] * 24, q = I[i + 2] * 24, ax = V.getFloat32(a, true), ay = V.getFloat32(a + 4, true), az = V.getFloat32(a + 8, true), e1x = V.getFloat32(b, true) - ax, e1y = V.getFloat32(b + 4, true) - ay, e1z = V.getFloat32(b + 8, true) - az, e2x = V.getFloat32(q, true) - ax, e2y = V.getFloat32(q + 4, true) - ay, e2z = V.getFloat32(q + 8, true) - az;
        const px = d[1] * e2z - d[2] * e2y, py = d[2] * e2x - d[0] * e2z, pz = d[0] * e2y - d[1] * e2x, det = e1x * px + e1y * py + e1z * pz; if (Math.abs(det) < 1e-12) continue; const iv = 1 / det, tx = o[0] - ax, ty = o[1] - ay, tz = o[2] - az, uu = (tx * px + ty * py + tz * pz) * iv; if (uu < 0 || uu > 1) continue;
        const qx = ty * e1z - tz * e1y, qy = tz * e1x - tx * e1z, qz = tx * e1y - ty * e1x, vv = (d[0] * qx + d[1] * qy + d[2] * qz) * iv; if (vv < 0 || uu + vv > 1) continue; const s = (e2x * qx + e2y * qy + e2z * qz) * iv; if (s > .01 && s < best) { best = s; const N = V3.norm([V.getInt8(a + 12), V.getInt8(a + 13), V.getInt8(a + 14)]); hit = { p: V3.add(o, d, s), n: V3.dot(N, d) > 0 ? N.map(k => -k) : N }; }
      }
    }
    return hit;
  }
  isPaint(m) { return m.p.useDetail > .5 && m.t.txDetail ? m.t.txDetail === this.paint : m.t.txDiffuse === this.paint; }
  paintMats() { return this.m.mats.filter(m => m.tris && this.isPaint(m) && m.t.txDiffuse && !/^int[_ -]|cockpit/i.test(m.name + "|" + m.t.txDiffuse)); }
  target(w, h_, src, mul = [1, 1, 1, 1]) {
    const gl = this.gl, t = this.mkTex(w, h_, null), fb = gl.createFramebuffer(); gl.bindFramebuffer(gl.FRAMEBUFFER, fb); gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, t, 0); gl.viewport(0, 0, w, h_); gl.disable(gl.DEPTH_TEST); gl.disable(gl.BLEND); t.w = w; t.h = h_; t.fb = fb;
    const q = this.pg.quad; gl.useProgram(q.p); gl.activeTexture(gl.TEXTURE0); gl.bindTexture(gl.TEXTURE_2D, src || this.white); gl.uniform1i(q.u.tI, 0); gl.uniform4f(q.u.uMul, ...(src ? mul : [1, 1, 1, 0])); gl.bindVertexArray(this.quad); gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4); return t;
  }
  drop(set) { const gl = this.gl; for (const t of Object.values(set.baked)) if (t && t !== this.prev?.baked) { gl.deleteFramebuffer(t.fb); gl.deleteTexture(t); } set.baked = {}; }
  /* decalcomanies : projetees dans la ou les textures de carrosserie. L'alpha a 1 cache la peinture dessous */
  bake(set, decals) {
    this.drop(set); if (!decals.length) return; const gl = this.gl, by = new Map(); for (const m of this.paintMats()) { if (!by.has(m.t.txDiffuse)) by.set(m.t.txDiffuse, []); by.get(m.t.txDiffuse).push(m); }
    const b = this.pg.bake;
    for (const [name, mats] of by) {
      const src = this.tex.get(this.key(set, name)); if (!src) continue; const w = Math.min(4096, Math.max(2048, src.w)), h_ = Math.min(4096, Math.max(2048, src.h)), t = this.target(w, h_, src), ao = this.tex.get("|" + name) || src, gs = this.m.groups.filter(g => mats.includes(this.m.mats[g.mat]) && g.part === "body");
      gl.useProgram(b.p); gl.uniform1i(b.u.tI, 0); gl.uniform1i(b.u.tA, 1); gl.uniform2f(b.u.uR, w, h_); gl.activeTexture(gl.TEXTURE1); gl.bindTexture(gl.TEXTURE_2D, ao); gl.enable(gl.BLEND); gl.blendFuncSeparate(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA, gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
      for (const g of gs) if (!g.uvr) { let a = 1e9, c = -1e9, d = 1e9, e = -1e9; for (let i = 0; i < g.vn; i++) { const x = g.dv.getFloat32(i * 24 + 16, true), y = g.dv.getFloat32(i * 24 + 20, true); if (x < a) a = x; if (x > c) c = x; if (y < d) d = y; if (y > e) e = y; } g.uvr = [a, c - 1e-4, d, e - 1e-4].map(Math.floor).map(v => Math.max(-6, Math.min(6, v))); }
      for (const dc of decals) {
        if (!dc.tex || !dc.p) continue; gl.activeTexture(gl.TEXTURE0); gl.bindTexture(gl.TEXTURE_2D, dc.tex);
        for (const side of dc.mirror ? [1, -1] : [1]) {
          const P = [dc.p[0] * side, dc.p[1], dc.p[2]], N = [dc.n[0] * side, dc.n[1], dc.n[2]], top = Math.abs(N[1]) > .72, ref = top ? [0, 0, 1] : [0, 1, 0]; let U = V3.norm(V3.cross(ref, N)), Vv = V3.cross(N, U); if (SYM.includes(dc.type) && N[0] < 0) U = U.map(k => -k); const an = (dc.rot || 0) * Math.PI / 180 * side, cs = Math.cos(an), sn = Math.sin(an); [U, Vv] = [V3.add(U.map(k => k * cs), Vv, sn), V3.add(Vv.map(k => k * cs), U, -sn)];
          gl.uniform3fv(b.u.uP, P); gl.uniform3fv(b.u.uN, N); gl.uniform3fv(b.u.uU, U); gl.uniform3fv(b.u.uV, Vv); gl.uniform3f(b.u.uS, dc.size, dc.size * dc.ratio, dc.depth || .3);
          for (const g of gs) { gl.bindVertexArray(g.vao); for (let i = g.uvr[0]; i <= g.uvr[1]; i++) for (let j = g.uvr[2]; j <= g.uvr[3]; j++) { gl.uniform2f(b.u.uO, -i, -j); gl.drawElements(gl.TRIANGLES, g.in, gl.UNSIGNED_INT, g.io); } }
        }
      }
      gl.disable(gl.BLEND); gl.bindTexture(gl.TEXTURE_2D, t); gl.generateMipmap(gl.TEXTURE_2D); set.baked[name] = t;
    }
    gl.bindVertexArray(null); gl.bindFramebuffer(gl.FRAMEBUFFER, null);
  }
  read(t) { const gl = this.gl, o = new Uint8Array(t.w * t.h * 4); gl.bindFramebuffer(gl.FRAMEBUFFER, t.fb); gl.readPixels(0, 0, t.w, t.h, gl.RGBA, gl.UNSIGNED_BYTE, o); gl.bindFramebuffer(gl.FRAMEBUFFER, null); return o; }
  shot(w, h_) {
    const cv = this.cv, keep = [cv.width, cv.height], cam = this.cam, li = this.li, pit = this.pit, wave = this.wave, cur = this.cur; cv.width = w; cv.height = h_; this.asp = w / h_; this.cam = { a: .66, e: .13, d: this.len * 1.2, t: V3.add(this.center, [0, -.02, 0]) }; this.li = [1, 1, 1]; this.pit = null; this.wave = 1; this.draw(w, h_);
    const c = document.createElement("canvas"); c.width = w; c.height = h_; c.getContext("2d").drawImage(cv, 0, 0); this.cam = cam; this.li = li; this.pit = pit; this.wave = wave; this.cur = cur; cv.width = keep[0]; cv.height = keep[1]; this.draw(cv.width, cv.height); return c;
  }
  free() { this.dead = true; this.buf = this.m = null; try { this.gl.getExtension("WEBGL_lose_context")?.loseContext(); } catch (e) { } }
}

/* ---------- onglet studio ---------- */
const PAINTS = ["#e9eaec", "#8b9096", "#2c3036", "#0c0d0f", "#7c1f24", "#b3262b", "#c9662a", "#d8b13a", "#2f5d46", "#4e7f8f", "#1f3f73", "#5b4a80"];
const FINISH = { gloss: ["Brillant", { g: 1, r: 1, f: 0 }], metal: ["Métallisé", { g: 1, r: 1.1, f: .75 }], satin: ["Satiné", { g: .5, r: .55, f: 0 }], matte: ["Mat", { g: .12, r: .16, f: 0 }] };
const skinImg = (id, skin, f) => `/studio/${TOKEN}/skin/${encodeURIComponent(id)}/${encodeURIComponent(skin)}/${f}`;
const carImg = c => PREFS.skin?.[c.id] ? skinImg(c.id, PREFS.skin[c.id], "preview.jpg") : `/img/${TOKEN}/preview/${encodeURIComponent(c.id)}`;
function closeStudio() { if (S.st) { S.st.free(); S.st = null; } }
/* onglet Reglages : la vraie voiture, avec ses parties a cliquer. La photo reste si le modele est protege */
function carView(box) {
  const d = S.cur; box.append(h("img", { src: carImg(d), alt: "", onerror: e => { const u = `/img/${TOKEN}/preview/${encodeURIComponent(d.id)}`; if (!e.target.src.endsWith(u)) e.target.src = u; else e.target.style.visibility = "hidden"; if (e.target.style.visibility && no3d(d)) box.remove(); } }));
  if (no3d(d) || S.slow3d) return;
  const go = () => { if (box.isConnected && S.cur === d && S.tab === "tune" && !no3d(d)) buildStudio(box, true); };
  // on laisse passer les voitures survolees vite : le modele ne se charge que si on reste dessus
  if (S.st && !S.st.dead && S.st.id === d.id) queueMicrotask(go); else setTimeout(go, 350);
}
const SPOT_VIEW = { all: [.72, .16, 1.28], engine: [.5, .34, 1.02], trans: [1.35, .1, 1.1], susp: [.95, .08, 1.0], tyres: [1.9, .06, 1.05], brakes: [1.2, .06, 1.0], mass: [1.25, .3, 1.25], aero: [2.5, .22, 1.15], steer: [.85, .3, 1.05] };
function buildStudio(pane, mini) {
  // meme voiture : la scene 3D est reprise telle quelle, sans tout recharger
  if (S.st && !S.st.dead && S.st.el && S.st.id === S.cur.id) { pane.append(S.st.el); if (!mini) pane.classList.add("nopad"); return S.st.sync(mini); }
  closeStudio(); const id = S.cur.id, cv = h("canvas", { class: "s3", "aria-label": "Voiture en 3D : glisse pour tourner, molette pour zoomer" }), bar_ = h("i"), info = h("div", { class: "s3i" }, h("span", null, "Ouverture du modèle…"), h("div", { class: "pb" }, bar_)), side = h("div", { class: "s3p" }), tools = h("div", { class: "s3t" }), tip = h("div", { class: "s3h" });
  const leave = () => { (S.no3d ||= {})[id] = true; setTimeout(() => { if (S.cur?.id === id && S.tab === "studio") renderMain(); else if (S.st?.mini) closeStudio(); }); };
  const spots = h("div", { class: "sps" }), push = h("button", { class: "chipb push", hidden: true, title: "La caisse s'enfonce puis remonte, selon tes ressorts et tes amortisseurs", onclick: () => bump(-1.15) }, "Appuyer sur la voiture"), stage = h("div", { class: "s3w" }, cv, tip, tools, info, spots, push); const root = h("div", { class: "std" + (mini ? " mini" : "") }, stage, side); pane.append(root); if (!mini) pane.classList.add("nopad");
  let e; try { e = S.st = new Studio3D(cv); } catch (x) { root.remove(); return leave(); }
  e.mini = !!mini;
  const D = { skins: [], shop: null, base: "", edit: null, name: "", col: {}, fin: "gloss", decals: [], sel: null, place: false, tab: "liv", ready: false };
  let frame = 0, last = 0, dirtyF = true; const wake = () => { dirtyF = true; };
  // PC sans carte graphique : si la voiture saccade, la photo la remplace et les reglages restent fluides
  const gaps = [], slow = () => { gaps.sort((a, b) => a - b); S.slow3d = gaps[7] > 140; if (S.slow3d) { root.parentElement?.classList.remove("on"); root.remove(); closeStudio(); } };
  const tick = now => {
    if (e.dead) return; if (!cv.isConnected) { if (frame++ > 5) { if (S.st === e) S.st = null; e.free(); return; } return requestAnimationFrame(tick); } frame = 0;
    const dt = Math.min(.05, last ? (now - last) / 1000 : 0), prev = last, dpr = Math.min(1.75, window.devicePixelRatio || 1), w = Math.round(cv.clientWidth * dpr), hh = Math.round(cv.clientHeight * dpr); last = now;
    // rien ne bouge : rien a redessiner
    if (!document.hidden && w && hh && e.m && (dirtyF || e.busy())) { if (cv.width !== w || cv.height !== hh) { cv.width = w; cv.height = hh; wake(); } e.step(dt); dirtyF = false; e.draw(w, hh); if (e.mini) { placeSpots(); if (e.shown && S.slow3d === undefined && (gaps.push(now - prev), gaps.length > 14)) slow(); } }
    requestAnimationFrame(tick);
  };
  requestAnimationFrame(tick);
  cv.addEventListener("webglcontextlost", ev => { ev.preventDefault(); if (!e.dead) { info.style.display = ""; info.replaceChildren(h("span", null, "La carte graphique a coupé la 3D."), h("button", { class: "btn", onclick: () => renderMain() }, "Relancer")); } });
  // souris
  let dr = null, moved = 0;
  // ---- parties a cliquer, accrochees au modele
  const spotEl = {};
  for (const [k, l] of ZONES.slice(1)) spots.append(spotEl[k] = h("button", { class: "sp", "data-z": k, onclick: () => pickZone(k) }, l));
  const anchor = k => {
    const B = e.bb, p = e.m.pivots, y0 = e.y0, H = B[4] - y0, sd = Math.sin(e.cam.a) >= 0 ? 1 : -1, w = (a, b, z) => p[sd > 0 ? a : b] || [sd * B[3] * .85, y0 + .32, z], f = w("lf", "rf", B[5] - .85), r = w("lr", "rr", B[2] + .8), x = Math.max(Math.abs(B[0]), Math.abs(B[3])) * sd * .92, rad = v => v[1] - y0;
    // les cotes gauche et droit du modele peuvent etre inverses : on garde la roue du cote visible
    const near = v => [Math.abs(v[0]) * sd, v[1], v[2]];
    return { engine: S.cur?.rear_engine ? [0, y0 + H * .8, r[2] + .25] : [0, y0 + H * .68, f[2] + .1], trans: [x, y0 + H * .2, (f[2] + r[2]) / 2], susp: near([f[0], y0 + rad(f) * 2.25, f[2]]), brakes: near(f), tyres: near([r[0], y0 + rad(r) * .55, r[2]]), mass: [0, B[4], (f[2] + r[2]) / 2 - .2], aero: [0, y0 + H * .8, B[2] + .12], steer: [sd * Math.abs(B[3]) * .4, y0 + H * .74, f[2] - (f[2] - r[2]) * .36] }[k];
  };
  const placeSpots = () => {
    if (!e.VP || !e.m) return; const W = cv.clientWidth, H_ = cv.clientHeight, M = e.VP, L = [];
    for (const k in spotEl) { if (spotEl[k].hidden) continue; const a = anchor(k), q = M[3] * a[0] + M[7] * a[1] + M[11] * a[2] + M[15], X = (M[0] * a[0] + M[4] * a[1] + M[8] * a[2] + M[12]) / q, Y = (M[1] * a[0] + M[5] * a[1] + M[9] * a[2] + M[13]) / q, el = spotEl[k], w = el.offsetWidth, hh = el.offsetHeight; L.push({ el, w, h: hh, x: (X * .5 + .5) * W - w / 2, y: (.5 - Y * .5) * H_ - hh / 2 }); }
    // deux etiquettes ne se couvrent jamais
    L.sort((a, b) => a.y - b.y); for (let n = 0; n < 4; n++) for (let i = 0; i < L.length; i++) for (let j = i + 1; j < L.length; j++) { const a = L[i], b = L[j], ox = Math.min(a.x + a.w, b.x + b.w) - Math.max(a.x, b.x) + 4, oy = Math.min(a.y + a.h, b.y + b.h) - Math.max(a.y, b.y) + 3; if (ox > 0 && oy > 0) { const up = a.y <= b.y ? 1 : -1; a.y -= up * oy / 2; b.y += up * oy / 2; } }
    for (const q of L) q.el.style.transform = `translate(${Math.round(Math.max(4, Math.min(W - q.w - 4, q.x)))}px,${Math.round(Math.max(4, Math.min(H_ - q.h - 4, q.y)))}px)`;
  };
  e.spots = m => { push.hidden = S.zone !== "susp" || !!S.tq.trim(); for (const k in spotEl) { spotEl[k].classList.toggle("on", S.zone === k && !S.tq.trim()); spotEl[k].classList.toggle("chg", !!m[k]); spotEl[k].hidden = !document.querySelector(`#zn [data-z="${k}"]`); } };
  e.look = z => { if (!e.m) return; let [a, el, k] = SPOT_VIEW[z] || SPOT_VIEW.all; if (z === "engine" && S.cur?.rear_engine) a = 2.55; e.auto = false; e.goal.a = a + Math.round((e.goal.a - a) / 6.28319) * 6.28319; e.goal.e = el; e.goal.d = e.len * k; wake(); };
  e.live = () => { pose(); if (S.zone === "susp") bump(-.3); wake(); };
  cv.addEventListener("pointerdown", ev => { dr = [ev.offsetX, ev.offsetY]; moved = 0; cv.setPointerCapture(ev.pointerId); if (D.sel && D.place) { const q = e.m && e.pick(ev.offsetX, ev.offsetY); if (q) { dr = "decal"; place(q); } } });
  cv.addEventListener("pointermove", ev => { if (!dr) return; if (dr === "decal") { const q = e.pick(ev.offsetX, ev.offsetY); if (q) place(q); return; } const dx = ev.offsetX - dr[0], dy = ev.offsetY - dr[1]; dr = [ev.offsetX, ev.offsetY]; moved += Math.abs(dx) + Math.abs(dy); e.auto = false; drawTools(); e.goal.a -= dx * .008; e.goal.e = Math.max(-.02, Math.min(1.35, e.goal.e + dy * .006)); wake(); });
  cv.addEventListener("pointerup", ev => {
    if (dr === "decal") apply(true); else if (dr && e.mini && moved < 6) { // un clic sur la voiture choisit la partie la plus proche
      let best = null, bd = 90; const b = cv.getBoundingClientRect(); for (const k in spotEl) { if (spotEl[k].hidden) continue; const r = spotEl[k].getBoundingClientRect(), q = Math.hypot(r.left + r.width / 2 - ev.clientX, r.top + r.height / 2 - ev.clientY) * cv.clientWidth / (b.width || 1); if (q < bd) { bd = q; best = k; } } if (best) pickZone(best);
    } dr = null;
  });
  cv.addEventListener("wheel", ev => { if (e.mini) return; ev.preventDefault(); e.goal.d = Math.max((e.len || 4) * .5, Math.min((e.len || 4) * 2.4, e.goal.d * Math.exp(ev.deltaY * .0011))); wake(); }, { passive: false });
  const views = [["Avant", .55, .1], ["Côté", 1.5708, .07], ["Arrière", 2.55, .12], ["Dessus", .0001, 1.3]];
  const drawTools = () => tools.replaceChildren(...views.map(([l, a, el]) => h("button", { class: "chipb", onclick: () => { e.auto = false; e.goal.a = a + Math.round((e.goal.a - a) / 6.28319) * 6.28319; e.goal.e = el; e.goal.d = e.len * (l === "Dessus" ? 1.5 : 1.28); drawTools(); wake(); } }, l)),
    h("button", { class: "chipb" + (e.auto ? " on" : ""), onclick: () => { e.auto = !e.auto; drawTools(); } }, "Tourner"), h("button", { class: "chipb" + (e.rolling ? " on" : ""), onclick: () => { e.rolling = !e.rolling; drawTools(); } }, "Rouler"));
  // ---- textures peintes : carrosserie, jantes, etriers
  const parts = [];
  const findParts = () => {
    const M = e.m.mats.filter(m => m.tris && m.p.useDetail > .5 && m.t.txDetail), low = s => String(s || "").toLowerCase(), by = {}; for (const m of M) { const k = by[m.t.txDetail] ||= { t: 0, w: 0, c: false }; k.t += m.tris; k.w += m.wheel || 0; if (/caliper|etrier|pinza|calip/i.test(m.name + m.t.txDetail)) k.c = true; }
    const shop = Object.values(D.shop || {}).flat().filter(x => x && typeof x === "object"), sp = shop.filter(x => /carpaint/i.test(x.type || "")).map(x => low(x.texture || x.detailsTexture)).find(n => by[n]);
    let p = sp || (by["metal_detail.dds"] ? "metal_detail.dds" : null) || Object.keys(by).filter(n => /paint|metal_detail|carpaint|body/i.test(n) && !/rim|caliper|int|wheel/i.test(n)).sort((a, b) => by[b].t - by[a].t)[0];
    if (!p) { // pas de calque peinture : la texture de carrosserie que les livrees du mod remplacent
      const over = {}; for (const s of D.skins) for (const f of s.files) over[f] = (over[f] || 0) + 1; const area = {}; for (const m of e.m.mats) if (m.tris && !m.wheel && m.blend !== 1 && over[m.t.txDiffuse]) area[m.t.txDiffuse] = (area[m.t.txDiffuse] || 0) + m.tris;
      p = Object.keys(area).filter(n => !/driver|crew|suit|glove|helmet|glass|plate|int_/i.test(n)).sort((a, b) => area[b] - area[a])[0] || null;
    }
    e.paint = p; if (p) parts.push(["Carrosserie", p]);
    const rim = Object.keys(by).filter(n => n !== p && !by[n].c && by[n].w > 400 && by[n].w > by[n].t * .5 && /rim|wheel|jante|cerch|metal_detail/i.test(n)).sort((a, b) => by[b].w - by[a].w)[0], cal = Object.keys(by).find(n => n !== p && n !== rim && by[n].c && /caliper|pinza|metal_detail/i.test(n));
    if (rim) parts.push(["Jantes", rim]); if (cal) parts.push(["Étriers", cal]);
    // mat et satine modifient la texture de brillance : seulement si elle n'est pas aussi la couleur
    D.gloss = p ? e.paintMats().filter(m => m.t.txMaps && m.t.txMaps !== m.t.txDiffuse && e.have.has(m.t.txMaps)) : []; const main = p && e.paintMats().sort((a, b) => b.tris - a.tris)[0]; D.canMat = !!main && D.gloss.includes(main);
  };
  const skinOf = k => D.skins.find(s => s.id === k);
  const mkSet = skin => { const s = e.newSet(skin); s.files = new Set(skinOf(skin)?.files || []); return s; };
  const paintSet = async () => { const s = mkSet(D.base); await e.loadSet(s); for (const [n, c] of Object.entries(D.col)) if (c) s.tint[n] = hexRgb(c); s.fin = { ...FINISH[D.fin][1] }; e.bake(s, D.decals); return s; };
  let busyA = false, again = null;
  const apply = async instant => { if (busyA) { again = [instant]; return; } busyA = true; try { const s = await paintSet(); if (e.dead) return; const old = e.set; e.swap(s, instant); if (instant && old !== s) e.drop(old); wake(); } finally { busyA = false; if (again) { const a = again; again = null; apply(a[0]); } } };
  const show = async s => { D.base = s.id; const set = mkSet(s.id); info.style.display = ""; info.classList.add("mini"); await e.loadSet(set, v => bar_.style.width = v * 100 + "%"); if (e.dead) return; info.style.display = "none"; e.swap(set); wake(); };
  const choose = async s => {
    D.col = {}; D.decals = []; D.fin = "gloss"; D.edit = null; D.name = ""; D.sel = null; PREFS.skin = { ...(PREFS.skin || {}), [id]: s.id }; savePrefs(); const im = $("#main .banner img"); if (im && s.preview) im.src = skinImg(id, s.id, "preview.jpg"); renderHomeImg(id);
    draw(); await show(s);
  };
  const editSkin = async s => { const r = s.recipe?.recipe || {}; D.base = skinOf(s.recipe?.base) ? s.recipe.base : ""; D.edit = s.id; D.name = s.name; D.col = { ...(r.col || {}) }; D.fin = FINISH[r.fin] ? r.fin : "gloss"; D.decals = []; for (const d of r.decals || []) { const x = { ...d }; await mkDecal(x); D.decals.push(x); } D.tab = "paint"; draw(); apply(); };
  // ---- decalcomanies
  const mkDecal = async d => {
    const c = document.createElement("canvas"), g = c.getContext("2d"), col = d.color || "#ffffff";
    if (d.type === "stripes") { c.width = 256; c.height = 1024; g.fillStyle = col; g.fillRect(34, 0, 78, 1024); g.fillRect(144, 0, 78, 1024); d.ratio = 4 * (d.long || 1); }
    else if (d.type === "side") { c.width = 1024; c.height = 128; g.fillStyle = col; g.beginPath(); g.moveTo(0, 86); g.lineTo(1024, 20); g.lineTo(1024, 62); g.lineTo(0, 108); g.fill(); g.globalAlpha = .75; g.beginPath(); g.moveTo(120, 118); g.lineTo(1024, 76); g.lineTo(1024, 88); g.lineTo(120, 126); g.fill(); d.ratio = .125; }
    else if (d.type === "diag") { c.width = 1024; c.height = 512; g.fillStyle = col; [[560, 250], [420, 70], [330, 40], [265, 20]].forEach(([x, w]) => { g.beginPath(); g.moveTo(x + 210, 0); g.lineTo(x + 210 + w, 0); g.lineTo(x - 90 + w, 512); g.lineTo(x - 90, 512); g.fill(); }); d.ratio = .5; }
    else if (d.type === "check") { c.width = 1024; c.height = 384; g.fillStyle = col; for (let i = 0; i < 16; i++) for (let j = 0; j < 6; j++) if ((i + j) % 2) { const k = Math.min(1, Math.max(0, (i - 1 + (j % 3) * .4) / 11)); if (k <= 0) continue; const w = 64 * Math.sqrt(k); g.fillRect(i * 64 + 32 - w / 2, j * 64 + 32 - w / 2, w + .5, w + .5); } d.ratio = .375; }
    else if (d.type === "fade") { c.width = 512; c.height = 128; const a = g.createLinearGradient(0, 0, 512, 0), k = hexRgb(col).map(x => Math.round(x * 255)).join(","); a.addColorStop(0, `rgba(${k},0)`); a.addColorStop(.45, `rgba(${k},.35)`); a.addColorStop(.85, `rgba(${k},1)`); g.fillStyle = a; g.fillRect(0, 0, 512, 128); d.ratio = .3; }
    else if (d.type === "sill") { c.width = 1024; c.height = 128; g.fillStyle = col; g.fillRect(0, 48, 1024, 80); g.fillRect(0, 14, 1024, 14); d.ratio = .058; }
    else if (d.type === "num") { c.width = c.height = 512; g.fillStyle = col; g.beginPath(); g.arc(256, 256, 246, 0, 6.3); g.fill(); g.fillStyle = lum(col) > .5 ? "#101215" : "#f4f5f7"; const t = String(d.text || "7").slice(0, 3); g.font = `800 ${t.length > 2 ? 230 : 320}px 'Segoe UI', Arial, sans-serif`; g.textAlign = "center"; g.textBaseline = "middle"; g.fillText(t, 256, 272); d.ratio = 1; }
    else if (d.type === "text") { const t = String(d.text || "Texte").slice(0, 40); g.font = "800 180px 'Segoe UI', Arial, sans-serif"; const w = Math.ceil(g.measureText(t).width) + 40; c.width = Math.min(2048, w); c.height = 240; g.font = "800 180px 'Segoe UI', Arial, sans-serif"; g.fillStyle = col; g.textBaseline = "middle"; g.textAlign = "center"; g.fillText(t, c.width / 2, 128, c.width - 20); d.ratio = c.height / c.width; }
    else if (d.type === "img" && /^data:image\//.test(d.img || "")) { const im = new Image(); im.src = d.img; await im.decode(); c.width = im.width; c.height = im.height; g.drawImage(im, 0, 0); d.ratio = c.height / c.width; }
    if (e.dead) return; if (d.tex) e.gl.deleteTexture(d.tex); const px = g.getImageData(0, 0, c.width, c.height); d.tex = e.mkTex(c.width, c.height, new Uint8Array(px.data.buffer), false);
  };
  const place = q => { const d = D.sel; if (!d) return; d.p = q.p; d.n = Math.abs(q.n[1]) > .8 ? [0, 1, 0] : V3.norm([q.n[0], q.n[1] * .4, q.n[2]]); if (d.type === "stripes") { d.p = [0, e.bb[4], e.center[2]]; d.n = [0, 1, 0]; } apply(true); };
  /* place de depart d'un decor sur cette voiture */
  const decal = (type, extra = {}, sd = 1) => {
    const B = e.bb, H = B[4] - e.y0, d = { type, color: "#f4f5f7", rot: 0, mirror: type !== "stripes" && type !== "text", ...extra };
    if (type === "stripes") { const size = extra.size || .62; return Object.assign(d, { p: [0, B[4], e.center[2]], n: [0, 1, 0], size, long: (e.len + .3) / (size * 4), depth: 1.6 }); }
    // sur le flanc, a la hauteur de la portiere ; le bas de caisse reste en bas
    const y = e.y0 + H * ({ sill: .25, check: .4, diag: .42, fade: .5 }[type] || .46), z = e.center[2] + ({ diag: -.12, check: -.1, fade: -.05 }[type] || 0) * e.len, w = { num: .5, side: e.len * .72, diag: e.len * .62, check: e.len * .62, fade: e.len * 1.02, sill: e.len * .98 }[type] || .9;
    return Object.assign(d, { p: [sd * (B[3] - .12), y, z], n: [sd, 0, 0], size: w, depth: { fade: .5, sill: .4 }[type] || .34 });
  };
  const addDecal = async (type, extra = {}) => {
    if (D.decals.length >= 24) return toast("24 éléments maximum sur une livrée.", true);
    const d = decal(type, extra, Math.cos(e.goal.a - 1.5708) >= 0 ? 1 : -1); await mkDecal(d); D.decals.push(d); D.sel = d; D.place = FREE(d); if (type !== "stripes") { e.goal.a = (d.p[0] > 0 ? 1.35 : -1.35) + Math.round((e.goal.a - (d.p[0] > 0 ? 1.35 : -1.35)) / 6.28319) * 6.28319; e.goal.e = .1; } draw(); apply(true);
  };
  // ---- styles tout prets
  const styleData = async t => { const col = { [e.paint]: t.c }, rim = parts.find(p => p[0] === "Jantes"); if (rim) col[rim[1]] = t.r; const L = t.d.map(([k, c, x]) => decal(k, { color: c, ...x })); for (const d of L) await mkDecal(d); return { col, fin: t.f && (t.f === "metal" || D.canMat) ? t.f : "gloss", decals: L }; };
  const useStyle = async t => { const x = await styleData(t); if (e.dead) return; Object.assign(D, x, { base: "", edit: null, name: t.n, sel: null, tab: "paint" }); draw(); apply(); };
  // vraie image de chaque style sur cette voiture, calculee une fois
  const styleShots = async () => {
    const C = (S.sty ||= {}), k = id; if (C[k] || !e.paint) return; const o = C[k] = [];
    for (const t of STYLES) {
      while (!e.dead && (e.mini || e.wave < 1 || e.pit || document.hidden || busyA)) await new Promise(r => setTimeout(r, 250)); if (e.dead || S.slow3d) { if (o.length < STYLES.length) delete C[k]; return; }
      const x = await styleData(t), s = mkSet(""); await e.loadSet(s); if (e.dead) return void delete C[k]; for (const [n, c] of Object.entries(x.col)) s.tint[n] = hexRgb(c); s.fin = { ...FINISH[x.fin][1] };
      const old = e.set, pv = e.prev; e.bake(s, x.decals); e.set = s; e.prev = null; const c = e.shot(400, 225); e.set = old; e.prev = pv; e.drop(s); for (const d of x.decals) e.gl.deleteTexture(d.tex); wake();
      o.push(c.toDataURL("image/jpeg", .86)); const im = side.querySelector(`[data-sty="${o.length - 1}"] img`); if (im) { im.src = o.at(-1); im.style.visibility = ""; } await new Promise(r => setTimeout(r, 60));
    }
  };
  const pickImg = () => { const i = h("input", { type: "file", accept: "image/png,image/jpeg,image/webp" }); i.onchange = async () => { const f = i.files[0]; if (!f) return; try { const im = await createImageBitmap(f), k = Math.min(1, 512 / Math.max(im.width, im.height)), c = document.createElement("canvas"); c.width = Math.max(1, Math.round(im.width * k)); c.height = Math.max(1, Math.round(im.height * k)); c.getContext("2d").drawImage(im, 0, 0, c.width, c.height); await addDecal("img", { img: c.toDataURL("image/png") }); } catch (x) { toast("Image illisible.", true); } }; i.click(); };
  const save = async (btn, name) => {
    if (!name.trim()) return toast("Donne un nom à ta livrée.", true); btn.disabled = true; btn.textContent = "Création…"; await new Promise(r => setTimeout(r, 40));
    try {
      const s = await paintSet(), files = [], px = [], add = (n, w, hh, d) => { files.push({ name: n, w, h: hh }); px.push(d); };
      e.swap(s, true);
      const det = new Set(e.m.mats.filter(m => m.p.useDetail > .5).map(m => m.t.txDetail));
      for (const [n, c] of Object.entries(D.col)) {
        if (!c) continue; const rgb = hexRgb(c).map(x => Math.round(x * 255));
        if (!det.has(n)) { const src = s.baked[n] || e.tex.get(e.key(s, n)); if (!src) continue; const t = e.target(src.w, src.h, src, [...hexRgb(c), 1]); add(n, t.w, t.h, e.read(t)); e.gl.deleteTexture(t); delete s.baked[n]; continue; }
        if (n === e.paint && D.fin === "metal") { const N = 256, o = new Uint8Array(N * N * 4); for (let i = 0; i < N * N; i++) { const k = 1 + .34 * (Math.random() - .42); for (let q = 0; q < 3; q++) o[i * 4 + q] = Math.max(0, Math.min(255, rgb[q] * k + 5 * Math.random())); o[i * 4 + 3] = 255; } add(n, N, N, o); }
        else { const o = new Uint8Array(64); for (let i = 0; i < 16; i++) o.set([...rgb, 255], i * 4); add(n, 4, 4, o); }
      }
      for (const [n, t] of Object.entries(s.baked)) add(n, t.w, t.h, e.read(t));
      if (D.canMat && (D.fin === "satin" || D.fin === "matte")) { const f = FINISH[D.fin][1]; for (const n of new Set(D.gloss.map(m => m.t.txMaps))) { const src = e.tex.get(e.key(s, n)); if (!src) continue; const t = e.target(src.w, src.h, src, [f.r, f.g, f.r, 1]); add(n, t.w, t.h, e.read(t)); e.gl.deleteTexture(t); } }
      if (!files.length) throw new Error("Change au moins une couleur ou ajoute un élément.");
      const sh = e.shot(1022, 575), ic = document.createElement("canvas"); ic.width = ic.height = 64; const g = ic.getContext("2d"), main = D.col[e.paint] || "#8b9096"; g.fillStyle = main; g.fillRect(0, 0, 64, 64); g.fillStyle = "rgba(255,255,255,.16)"; g.beginPath(); g.moveTo(0, 64); g.lineTo(64, 0); g.lineTo(0, 0); g.fill(); const st = D.decals.find(d => d.type === "stripes"); if (st) { g.fillStyle = st.color; g.fillRect(21, 0, 8, 64); g.fillRect(35, 0, 8, 64); }
      const b64 = (c, t, q) => c.toDataURL(t, q).split(",")[1], head = new TextEncoder().encode(JSON.stringify({ id, name, edit: D.edit, base: D.base || null, files, preview: b64(sh, "image/jpeg", .9), icon: b64(ic, "image/png"), recipe: { col: D.col, fin: D.fin, decals: D.decals.map(({ tex, ...d }) => d) } }));
      const r = await fetch("/api/livery_save", { method: "POST", headers: { "X-Token": TOKEN }, body: new Blob([new Uint32Array([head.length]), head, ...px]) }), j = await r.json().catch(() => ({})); if (!r.ok) throw new Error(j.error || "Création impossible.");
      D.skins = j.skins; for (const k of [...e.tex.keys()]) if (k.startsWith(j.id + "|")) e.tex.delete(k);
      D.edit = j.id; D.name = name; PREFS.skin = { ...(PREFS.skin || {}), [id]: j.id }; savePrefs(); const im = $("#main .banner img"); if (im) im.src = skinImg(id, j.id, "preview.jpg") + "?" + Date.now(); renderHomeImg(id); toast(`Livrée « ${name} » créée. Choisis-la dans Content Manager pour rouler avec.`); D.tab = "liv"; draw();
    } catch (x) { toast(x.message, true); } finally { btn.disabled = false; btn.textContent = "Enregistrer la livrée"; wake(); }
  };
  // ---- pose de la voiture, lue dans les reglages en cours
  const { F, val } = carFields(), pose = () => { poseOf(e); wake(); };
  const damp = () => { const k = val(F("SPRING_RATE", "FRONT")) || 60000, c = val(F("DAMP_BUMP", "FRONT")) || 3500, r = val(F("DAMP_REBOUND", "FRONT")) || c * 1.6, m = (nm(curOf("car.ini", "BASIC", "TOTALMASS")) || 1400) / 4; const w = Math.sqrt(k / m); return { w: Math.max(4, Math.min(28, w)), z: Math.max(.05, Math.min(1.4, (c + r) / 2 / (2 * Math.sqrt(k * m)))) }; };
  const bump = v => { Object.assign(e.bounce, damp()); e.bounce.v = v; wake(); };
  // ---- panneau
  const seg = (opts, cur, on) => h("div", { class: "seg" }, opts.map(([v, l]) => h("button", { class: cur === v ? "on" : "", onclick: () => on(v) }, l)));
  const draw = () => {
    if (e.dead || e.mini) return; tip.textContent = D.tab === "paint" && D.sel && D.place ? "Clique sur la carrosserie pour placer" : ""; cv.classList.toggle("aim", !!tip.textContent);
    const tabs = h("div", { class: "s3tabs" }, [["liv", "Livrées"], ["paint", "Peinture"]].map(([k, l]) => h("button", { class: D.tab === k ? "on" : "", "data-t": k, onclick: () => { D.tab = k; draw(); } }, l))), box = h("div", { class: "s3b" });
    if (D.tab === "liv") {
      const pick = PREFS.skin?.[id];
      box.append(h("button", { class: "btn primary", id: "newLiv", disabled: !e.paint, onclick: () => { D.edit = null; D.name = ""; D.tab = "paint"; draw(); } }, "Créer ma livrée"),
        ...(e.paint ? [h("div", { class: "s3r" }, h("b", null, "Styles tout prêts"), helpIcon("Des livrées déjà faites, montrées sur ta voiture.\nClique sur une pour la mettre, change ce que tu veux dans Peinture, puis enregistre-la.\nRien n'est écrit dans le jeu tant que tu n'enregistres pas.")), h("div", { class: "s3g" }, STYLES.map((t, i) => h("div", { class: "s3k sty", role: "button", tabindex: 0, "data-sty": i, onclick: () => useStyle(t), onkeydown: ev => { if (ev.key === "Enter") useStyle(t); } }, h("img", { alt: "", src: S.sty?.[id]?.[i] || "", style: "background:" + t.c + (S.sty?.[id]?.[i] ? "" : ";visibility:visible") }), h("span", null, t.n)))), h("div", { class: "s3r" }, h("b", null, "Livrées du mod"))] : []),
        D.skins.length ? h("div", { class: "s3g" }, D.skins.map(s => h("div", { class: "s3k" + (pick === s.id ? " on" : ""), role: "button", tabindex: 0, title: s.name, onclick: () => choose(s), onkeydown: ev => { if (ev.key === "Enter") choose(s); } }, s.preview ? h("img", { src: skinImg(id, s.id, "preview.jpg") + (s.mine ? "?" + (s.recipe?.recipe ? JSON.stringify(s.recipe.recipe.col || {}).length + (s.recipe.recipe.decals?.length || 0) : 0) : ""), loading: "lazy", alt: "" }) : h("div", { class: "noimg" }), h("span", null, s.name),
          s.mine ? h("div", { class: "s3a" }, h("button", { class: "chipb", onclick: ev => { ev.stopPropagation(); editSkin(s); } }, "Modifier"), h("button", { class: "chipb", onclick: async ev => { ev.stopPropagation(); if (!await confirmBox("Supprimer la livrée", `« ${s.name} » est supprimée du jeu. Les livrées du mod ne bougent pas.`, "Supprimer")) return; try { D.skins = (await api("livery_delete", { id, skin: s.id })).skins; if (PREFS.skin?.[id] === s.id) { const m = { ...PREFS.skin }; delete m[id]; PREFS.skin = m; savePrefs(); } if (D.edit === s.id) D.edit = null; draw(); toast("Livrée supprimée"); } catch (x) { toast(x.message, true); } } }, "Supprimer")) : null))) : h("p", { class: "note" }, "Ce mod n'a aucune livrée."), h("p", { class: "note" }, "Pour rouler avec une livrée, choisis-la dans Content Manager, sur la page de la voiture."));
    } else {
      if (!e.paint) box.append(h("p", { class: "note" }, D.ready ? "Peinture non modifiable sur ce mod." : "Lecture de la peinture…"));
      else {
        const ch = r => (n, v) => { D.col[n] = v; r(); };
        for (const [l, n] of parts) { const inp = h("input", { type: "color", value: D.col[n] || "#8b9096", title: "Autre couleur", onchange: ev => { D.col[n] = ev.target.value; draw(); apply(); } }); box.append(h("div", { class: "s3r" }, h("b", null, l), D.col[n] ? h("button", { class: "secr", onclick: () => { delete D.col[n]; draw(); apply(); } }, "↺ Origine") : null), h("div", { class: "s3c" }, PAINTS.map(c => h("button", { class: D.col[n] === c ? "on" : "", style: "background:" + c, "aria-label": "Couleur " + c, onclick: () => { D.col[n] = c; draw(); apply(); } })), inp)); }
        box.append(h("div", { class: "s3r" }, h("b", null, "Finition")), seg(Object.entries(FINISH).filter(([k]) => k === "gloss" || (k === "metal" ? parts[0] : D.canMat)).map(([k, v]) => [k, v[0]]), D.fin, v => { D.fin = v; if (v === "metal" && !D.col[e.paint]) D.col[e.paint] = "#8b9096"; draw(); apply(); }));
        box.append(h("div", { class: "s3r" }, h("b", null, "Décors")), h("div", { class: "btnrow" }, [["Bandes", () => addDecal("stripes")], ["Filet latéral", () => addDecal("side")], ["Diagonales", () => addDecal("diag")], ["Damier", () => addDecal("check")], ["Dégradé", () => addDecal("fade")], ["Bas de caisse", () => addDecal("sill")], ["Numéro", () => addDecal("num", { text: "7" })], ["Texte", () => addDecal("text", { text: "Réunion" })], ["Image…", pickImg]].map(([l, f]) => h("button", { class: "chipb", onclick: f }, "+ " + l))));
        const NM = { stripes: "Bandes", side: "Filet latéral", diag: "Diagonales", check: "Damier", fade: "Dégradé", sill: "Bas de caisse", num: "Numéro", text: "Texte", img: "Image" };
        box.append(h("div", { class: "s3d" }, D.decals.map(d => { const on = D.sel === d; let tm; const re = (q) => { clearTimeout(tm); tm = setTimeout(async () => { await mkDecal(d); apply(true); }, q || 60); };
          return h("div", { class: "s3e" + (on ? " on" : "") }, h("div", { class: "s3r" }, h("button", { class: "s3n", onclick: () => { D.sel = on ? null : d; D.place = FREE(d); draw(); } }, NM[d.type] + (d.text ? " « " + d.text + " »" : "")), h("button", { class: "secr", "aria-label": "Retirer", onclick: () => { D.decals = D.decals.filter(x => x !== d); if (on) D.sel = null; draw(); apply(true); } }, "Retirer")),
            on ? h("div", { class: "s3f" }, d.type === "num" || d.type === "text" ? h("label", null, "Texte", h("input", { type: "text", maxlength: d.type === "num" ? 3 : 40, value: d.text || "", oninput: ev => { d.text = ev.target.value; re(150); } })) : null, d.type !== "img" ? h("label", null, "Couleur", h("input", { type: "color", value: d.color, oninput: ev => { d.color = ev.target.value; re(80); } })) : null,
              h("label", null, "Taille", h("input", { type: "range", min: 0, max: 100, value: Math.round(Math.log(d.size / .08) / Math.log(60) * 100), oninput: ev => { d.size = .08 * 60 ** (ev.target.value / 100); if (d.type === "stripes") { d.long = (e.len + .3) / (d.size * 4); d.ratio = 4 * d.long; } apply(true); } })), d.type !== "stripes" ? h("label", null, "Rotation", h("input", { type: "range", min: -180, max: 180, step: 1, value: d.rot, oninput: ev => { d.rot = +ev.target.value; apply(true); } })) : null,
              d.type !== "stripes" ? h("label", { class: "ck" }, h("input", { type: "checkbox", checked: d.mirror, onchange: ev => { d.mirror = ev.target.checked; apply(true); } }), "Des deux côtés") : null) : null); })));
        const nameI = h("input", { type: "text", maxlength: 60, placeholder: "Nom de la livrée", value: D.name, oninput: ev => D.name = ev.target.value }), sb = h("button", { class: "btn primary", id: "livSave", onclick: () => save(sb, nameI.value) }, "Enregistrer la livrée");
        box.append(h("div", { class: "s3s" }, nameI, sb), h("p", { class: "note" }, "Tu crées une nouvelle livrée : celles du mod ne bougent pas. Tes potes la voient seulement s'ils ont le même dossier."));
      }
    }
    const top = side.querySelector(".s3b")?.scrollTop || 0, same = side.dataset.t === D.tab; side.dataset.t = D.tab; side.replaceChildren(tabs, box); if (same) box.scrollTop = top;
  };
  e.el = root; e.id = id; e.sync = m => {
    e.mini = !!m; root.classList.toggle("mini", e.mini); if (!e.m) return void (e.mini || draw()); pose(); if (e.mini) { e.rolling = e.auto = false; D.sel = null; ready(); e.look(S.zone); } else { e.goal.d = e.len * 1.28; e.goal.e = .16; bump(-.3); draw(); drawTools(); setTimeout(styleShots, 1500); } wake();
  };
  // la photo laisse la place au modele une fois ses matieres chargees
  const ready = () => { if (!e.mini) return; root.parentElement?.classList.add("on"); e.shown = true; drawZones(); placeSpots(); };
  window.__studio = { D, e, apply, choose, addDecal, draw, useStyle };
  draw(); drawTools();
  (async () => {
    try {
      const [st] = await Promise.all([api("studio", { id }), e.load(id)]); if (e.dead) return; D.skins = st.skins; D.shop = st.shop; findParts(); const want = skinOf(PREFS.skin?.[id]) || D.skins[0]; D.base = want?.id || ""; const s = mkSet(D.base); e.set = s; pose(); Object.assign(e.cur, e.pose); D.ready = true; draw(); if (!e.mini) setTimeout(styleShots, 2500); info.querySelector("span").textContent = "Peinture et matières…"; info.classList.add("mini"); wake(); await e.loadSet(s, v => { bar_.style.width = v * 100 + "%"; wake(); }); info.style.display = "none"; ready(); if (e.mini) e.look(S.zone); wake();
    } catch (x) { if (e.dead) return; if (!D.ready) return leave(); info.classList.remove("mini"); info.style.display = ""; info.replaceChildren(h("span", null, x.message)); try { D.skins = (await api("studio", { id })).skins; } catch (y) { } draw(); }
  })();
}
function renderHomeImg(id) { const im = document.querySelector(`.cc[data-id="${CSS.escape(id)}"] .im img`), c = S.cars.find(x => x.id === id); if (im && c) im.src = carImg(c); }
