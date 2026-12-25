/* ---------- test 400 m en 3D : les vraies voitures cote a cote sur une piste, filmees comme une vraie course ---------- */
const VS_SKY = `#version 300 es
layout(location=0) in vec2 p; out vec2 q; void main(){ q=p; gl_Position=vec4(p,.9999,1.); }`;
const FS_SKY = `#version 300 es
precision highp float; in vec2 q; out vec4 o; uniform vec4 uV; // lacet, tangage, champ, format
float n(float x){ float i=floor(x),f=fract(x); f=f*f*(3.-2.*f); return mix(fract(sin(i*91.7)*4375.5),fract(sin((i+1.)*91.7)*4375.5),f); }
void main(){ float el=uV.y+atan(q.y*tan(uV.z*.5)), az=uV.x+atan(q.x*tan(uV.z*.5)*uV.w);
  vec3 c=mix(vec3(.115,.135,.165),vec3(.016,.022,.036),smoothstep(0.,.55,el)); c+=vec3(.20,.105,.055)*exp(-max(el,0.)*11.)*(.35+.65*pow(.5+.5*cos(az),2.));
  float r=.022+.035*n(az*5.)+.018*n(az*17.)+.006*n(az*60.); c=mix(c,vec3(.024,.030,.038),smoothstep(r+.0025,r-.0025,el)); o=vec4(c,1.); }`;
const VS_RD = `#version 300 es
layout(location=0) in vec2 p; uniform mat4 uVP; uniform float uZ; out vec3 w; void main(){ w=vec3(p.x*160.,0.,uZ+p.y*320.); gl_Position=uVP*vec4(w,1.); }`;
const FS_RD = `#version 300 es
precision highp float; in vec3 w; out vec4 o; uniform vec3 uEye; uniform vec4 uA,uB; uniform float uD,uOn;
float h(vec2 p){ p=fract(p*vec2(.1031,.1030)); p+=dot(p,p.yx+33.33); return fract((p.x+p.y)*p.x*7.13); }
float n(vec2 p){ vec2 i=floor(p),f=fract(p); f=f*f*(3.-2.*f); return mix(mix(h(i),h(i+vec2(1,0)),f.x),mix(h(i+vec2(0,1)),h(i+vec2(1,1)),f.x),f.y); }
float band(float x,float c,float hw){ float a=fwidth(x)*.8+1e-4; return smoothstep(hw+a,hw-a,abs(x-c)); }
float box(vec4 b,float g){ vec2 q=abs(w.xz-b.xy)-b.zw+g; return length(max(q,0.))+min(max(q.x,q.y),0.); }
void main(){ float ax=abs(w.x), fz=fwidth(w.z), d=length(w-uEye);
  float grain=mix(n(w.xz*vec2(38.,38.)),.5,smoothstep(.006,.05,fz)), blot=mix(n(w.xz*vec2(.9,.12)),.5,smoothstep(1.,6.,fz));
  vec3 c=vec3(.060,.063,.069)*(.72+.34*grain+.22*blot);
  float rub=exp(-pow((ax-2.1-.72)*2.6,2.))+exp(-pow((ax-2.1+.72)*2.6,2.)); c*=1.-.42*rub*(.35+.65*exp(-max(w.z,0.)*.012))*step(-6.,w.z);
  float ln=band(ax,5.2,.07); ln+=band(w.x,0.,.05)*mix(step(.5,fract(w.z/6.)),.5,smoothstep(.6,3.,fz)); ln+=band(w.z,0.,.14)*step(ax,5.2);
  float hm=abs(fract(w.z/100.+.5)-.5)*100.; ln+=.55*smoothstep(.12+fz,.12-fz,hm)*step(ax,5.2)*step(20.,w.z);
  float fin=step(uD,w.z)*step(w.z,uD+1.6)*step(ax,5.2); float ck=mod(floor(w.x/.4)+floor((w.z-uD)/.4),2.);
  c=mix(c,vec3(.55),clamp(ln,0.,1.)*.8); c=mix(c,mix(vec3(.03),vec3(.62),ck),fin*.92);
  c=mix(c,vec3(.030,.040,.030)*(.7+.6*n(w.xz*1.7)),smoothstep(7.,7.3,ax));
  // lampadaires, phares, ombre des voitures
  float lz=abs(fract(w.z/40.+.5)-.5)*40.; float L=.42+1.5*exp(-(lz*lz)*.012-pow(max(ax-3.5,0.),2.)*.02);
  for(int i=0;i<2;i++){ vec4 b=i==0?uA:uB; if(b.z<.1) continue; float f=w.z-b.y-b.w; L+=uOn*1.5*smoothstep(0.,2.5,f)*exp(-f*.10)*exp(-pow((w.x-b.x)/(1.+f*.16),2.));
    float r=b.y-b.w-w.z; c+=vec3(.16,.012,.01)*smoothstep(-.2,.6,r)*exp(-r*.9)*exp(-pow((w.x-b.x)*.9,2.))*.5*uOn;
    L*=mix(1.,.2,smoothstep(.32,-.14,box(b,.2)))*mix(1.,.7,smoothstep(1.3,0.,box(b,0.))); }
  c*=L; c=pow(c/(c+.55)*1.25,vec3(1./2.2)); float fg=1.-exp(-d*.0062); c=mix(c,vec3(.112,.118,.132),fg);
  float a=mix(.86,1.,smoothstep(4.,26.,d)); o=vec4(c*a,a); }`;
const VS_BX = `#version 300 es
layout(location=0) in vec3 p; layout(location=1) in vec3 n; layout(location=2) in vec2 t; uniform mat4 uVP; uniform vec3 uP,uS; out vec3 w,N; out vec2 uv; void main(){ w=uP+p*uS; N=n; uv=t; gl_Position=uVP*vec4(w,1.); }`;
const FS_BX = `#version 300 es
precision highp float; in vec3 w,N; in vec2 uv; out vec4 o; uniform vec3 uEye; uniform vec4 uC; uniform sampler2D tI; uniform float uTx;
void main(){ vec3 b=uC.rgb; if(uTx>.5&&abs(N.z)>.5) b=pow(texture(tI,vec2(N.z>0.?uv.x:1.-uv.x,1.-uv.y)).rgb,vec3(2.2));
  float lz=abs(fract(w.z/40.+.5)-.5)*40.; vec3 c=b*mix(.35+.45*N.y*.5+.25*abs(N.x)+1.1*exp(-lz*lz*.012)*(.6+.4*N.y),1.,uC.a)*(1.+uC.a*2.2);
  c=pow(c/(c+.55)*1.3,vec3(1./2.2)); o=vec4(mix(c,vec3(.112,.118,.132),(1.-exp(-length(w-uEye)*.0062))*(1.-uC.a*.6)),1.); }`;
const VS_PF = `#version 300 es
layout(location=0) in vec4 p; layout(location=1) in float a; uniform mat4 uVP; uniform float uPx; out float al; void main(){ gl_Position=uVP*vec4(p.xyz,1.); gl_PointSize=clamp(uPx*p.w/gl_Position.w,1.,420.); al=a; }`;
const FS_PF = `#version 300 es
precision mediump float; in float al; out vec4 o; void main(){ float d=length(gl_PointCoord-.5); float k=smoothstep(.5,.0,d); k*=k*al; o=vec4(vec3(.56,.58,.62)*k,k); }`;

/* voiture simple, pour les modeles proteges : formes nettes et generiques, aucune marque */
function simpleCar(e, rgb) {
  const gl = e.gl, M = {}, add = (mat, part) => M[mat + part] ||= { mat, part, v: [], i: [] }, vert = (g, p, n) => (g.v.push([p, n]), g.v.length - 1);
  // surface tendue entre des sections ovales
  const loft = (g, st, n, from = 0, to = 6.28319, seg = 40) => {
    const lerp = (z, k) => { let i = 0; while (i < st.length - 2 && z > st[i + 1][0]) i++; const a = st[i], b = st[i + 1], t = Math.max(0, Math.min(1, (z - a[0]) / (b[0] - a[0]))), u = t * t * (3 - 2 * t); return a[k] + (b[k] - a[k]) * (.45 * t + .55 * u); };
    const Z0 = st[0][0], Z1 = st.at(-1)[0], K = 44, pt = (z, a) => { const w = lerp(z, 1), lo = lerp(z, 2), hi = lerp(z, 3), c = Math.cos(a), s = Math.sin(a); return [Math.sign(c) * Math.abs(c) ** (2 / n) * w, (lo + hi) / 2 + Math.sign(s) * Math.abs(s) ** (2 / n) * (hi - lo) / 2, z]; }, b0 = g.v.length;
    for (let i = 0; i <= K; i++) for (let j = 0; j <= seg; j++) { const z = Z0 + (Z1 - Z0) * i / K, a = from + (to - from) * j / seg, d = .012, p = pt(z, a), du = V3.sub(pt(z, a + d), pt(z, a - d)), dz = V3.sub(pt(Math.min(Z1, z + .03), a), pt(Math.max(Z0, z - .03), a)); let q = V3.cross(du, dz); q = V3.dot(q, q) > 1e-14 ? V3.norm(q) : [0, 0, Math.sign(z)]; const out = [p[0], p[1] - (lerp(z, 2) + lerp(z, 3)) / 2, 0]; if (V3.dot(q, out) < 0) q = q.map(x => -x); vert(g, p, q); }
    for (let i = 0; i < K; i++) for (let j = 0; j < seg; j++) { const a = b0 + i * (seg + 1) + j, b = a + seg + 1; g.i.push(a, b, a + 1, a + 1, b, b + 1); }
    for (const [z, row, s] of [[Z0, 0, -1], [Z1, K, 1]]) { const c = vert(g, [0, (lerp(z, 2) + lerp(z, 3)) / 2, z], [0, 0, s]), k0 = g.v.length; for (let j = 0; j <= seg; j++) vert(g, g.v[b0 + row * (seg + 1) + j][0], [0, 0, s]); for (let j = 0; j < seg; j++) g.i.push(c, k0 + j, k0 + j + 1); }
  };
  const disc = (g, c, r, x, a0, a1, s, r0 = 0) => { const k = 28, b = g.v.length; for (let i = 0; i <= k; i++) { const a = a0 + (a1 - a0) * i / k; vert(g, [x, c[1] + Math.sin(a) * r0, c[2] + Math.cos(a) * r0], [s, 0, 0]); vert(g, [x, c[1] + Math.sin(a) * r, c[2] + Math.cos(a) * r], [s, 0, 0]); } for (let i = 0; i < k; i++) g.i.push(b + i * 2, b + i * 2 + 1, b + i * 2 + 2, b + i * 2 + 2, b + i * 2 + 1, b + i * 2 + 3); };
  loft(add("paint", "body"), [[-2.12, .66, .44, .84], [-2.03, .82, .31, .97], [-1.6, .885, .23, 1.0], [-.7, .9, .2, .97], [.4, .9, .2, .93], [1.15, .89, .21, .87], [1.75, .85, .23, .76], [2.05, .74, .27, .66], [2.14, .58, .34, .58]], 5);
  loft(add("glass", "body"), [[-1.78, .60, .84, .95], [-1.3, .70, .82, 1.30], [-.55, .735, .82, 1.43], [.05, .72, .82, 1.41], [.62, .70, .80, 1.12], [1.02, .66, .78, .90]], 3.1);
  loft(add("paint", "body"), [[-1.32, .56, 1.0, 1.312], [-.55, .66, 1.0, 1.443], [.02, .64, 1.0, 1.424]], 3.1, .62, 2.52, 24);
  loft(add("lampf", "body"), [[1.86, .80, .60, .655], [2.02, .765, .58, .63]], 6); loft(add("lampr", "body"), [[-2.08, .765, .80, .85], [-1.95, .852, .80, .86]], 6);
  loft(add("black", "body"), [[-2.145, .62, .29, .44], [-1.9, .78, .25, .44]], 5); loft(add("black", "body"), [[1.9, .72, .27, .50], [2.155, .56, .31, .49]], 5);
  const piv = { lf: [.8, .325, 1.32], rf: [-.8, .325, 1.32], lr: [.8, .325, -1.3], rr: [-.8, .325, -1.3] };
  for (const [k, c] of Object.entries(piv)) {
    const s = Math.sign(c[0]); disc(add("black", "body"), c, .385, s * .903, 0, 6.2832, s);
    const T = add("black", k), k0 = T.v.length, R = c[1], W = .14; for (let i = 0; i <= 36; i++) { const a = i / 36 * 6.28319, n = [0, Math.sin(a), Math.cos(a)]; for (const x of [-W, W]) vert(T, [c[0] + x, c[1] + n[1] * R, c[2] + n[2] * R], n); } for (let i = 0; i < 36; i++) { const a = k0 + i * 2; T.i.push(a, a + 1, a + 2, a + 2, a + 1, a + 3); }
    disc(T, c, R, c[0] + s * W, 0, 6.2832, s, .19); disc(add("dark", k), c, .235, c[0] + s * (W - .02), 0, 6.2832, s);
    for (let i = 0; i < 5; i++) disc(add("rim", k), c, .232, c[0] + s * (W - .008), i * 1.25664, i * 1.25664 + .42, s, .03); disc(add("rim", k), c, .24, c[0] + s * (W - .006), 0, 6.2832, s, .215);
  }
  const mats = { paint: [rgb, .06, 4.5, .55], glass: [[14, 17, 21], .1, 4, .8], black: [[16, 17, 19], .01, 5, .08], dark: [[34, 36, 40], .02, 5, .1], rim: [[150, 154, 160], .12, 4, .5], lampf: [[255, 252, 244], 0, 5, 0, 5], lampr: [[230, 24, 20], 0, 5, 0, 3.2] }, names = Object.keys(mats);
  const m = e.m = { mats: names.map(n => ({ name: n, shader: "ksPerPixel", blend: 0, t: { txDiffuse: "_" + n }, p: { ksAmbient: mats[n][4] || .45, ksDiffuse: mats[n][4] ? 0 : .42, fresnelC: mats[n][1], fresnelEXP: mats[n][2], fresnelMaxLevel: mats[n][3] } })), groups: [], pivots: piv, textures: names.map(n => "_" + n) };
  for (const n of names) e.tex.set("|_" + n, e.mkTex(1, 1, new Uint8Array([...mats[n][0], 255])));
  for (const g of Object.values(M)) {
    const vb = new ArrayBuffer(g.v.length * 24), dv = new DataView(vb); g.v.forEach(([p, n], i) => { p.forEach((x, k) => dv.setFloat32(i * 24 + k * 4, x, true)); n.forEach((x, k) => dv.setInt8(i * 24 + 12 + k, Math.round(Math.max(-1, Math.min(1, x)) * 127))); });
    const vao = gl.createVertexArray(); gl.bindVertexArray(vao); gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer()); gl.bufferData(gl.ARRAY_BUFFER, vb, gl.STATIC_DRAW); gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, gl.createBuffer()); gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, new Uint32Array(g.i), gl.STATIC_DRAW);
    gl.enableVertexAttribArray(0); gl.vertexAttribPointer(0, 3, gl.FLOAT, false, 24, 0); gl.enableVertexAttribArray(1); gl.vertexAttribPointer(1, 3, gl.BYTE, true, 24, 12); gl.enableVertexAttribArray(2); gl.vertexAttribPointer(2, 2, gl.FLOAT, false, 24, 16);
    m.groups.push({ vao, mat: names.indexOf(g.mat), part: g.part, in: g.i.length, io: 0 });
  }
  gl.bindVertexArray(null); e.bb = [-.9, 0, -2.13, .9, 1.44, 2.14]; e.y0 = 0; e.len = 4.27; e.center = [0, .6, 0]; e.simple = true;
}

class RaceView {
  constructor(cv) {
    this.cv = cv; const h0 = this.host = new Studio3D(cv), gl = this.gl = h0.gl, P = h0.prog.bind(h0); this.pg = { sky: P(VS_SKY, FS_SKY), road: P(VS_RD, FS_RD), box: P(VS_BX, FS_BX), puff: P(VS_PF, FS_PF) };
    // un cube, pour tous les objets de la piste
    const v = [], ix = []; for (const [n, u, w] of [[[1, 0, 0], [0, 0, -1], [0, 1, 0]], [[-1, 0, 0], [0, 0, 1], [0, 1, 0]], [[0, 1, 0], [1, 0, 0], [0, 0, -1]], [[0, -1, 0], [1, 0, 0], [0, 0, 1]], [[0, 0, 1], [1, 0, 0], [0, 1, 0]], [[0, 0, -1], [-1, 0, 0], [0, 1, 0]]]) { const b = v.length / 8; for (const [a, c] of [[-1, -1], [1, -1], [1, 1], [-1, 1]]) { const p = n.map((x, i) => (x + u[i] * a + w[i] * c) / 2); v.push(...p, ...n, p[0] + .5, p[1] + .5); } ix.push(b, b + 1, b + 2, b, b + 2, b + 3); }
    this.cube = gl.createVertexArray(); gl.bindVertexArray(this.cube); gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer()); gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(v), gl.STATIC_DRAW); gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, gl.createBuffer()); gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, new Uint16Array(ix), gl.STATIC_DRAW); for (const [i, n, o] of [[0, 3, 0], [1, 3, 12], [2, 2, 24]]) { gl.enableVertexAttribArray(i); gl.vertexAttribPointer(i, n, gl.FLOAT, false, 32, o); }
    this.pv = gl.createVertexArray(); this.pb = gl.createBuffer(); gl.bindVertexArray(this.pv); gl.bindBuffer(gl.ARRAY_BUFFER, this.pb); gl.bufferData(gl.ARRAY_BUFFER, 240 * 20, gl.DYNAMIC_DRAW); gl.enableVertexAttribArray(0); gl.vertexAttribPointer(0, 4, gl.FLOAT, false, 20, 0); gl.enableVertexAttribArray(1); gl.vertexAttribPointer(1, 1, gl.FLOAT, false, 20, 16); gl.bindVertexArray(null);
    this.signs = new Map(); this.cars = []; this.puffs = []; this.dead = false; this.D = 400;
  }
  sign(txt, fg = "#f2f5f7", bg = "#12806f") {
    let t = this.signs.get(txt); if (t) return t; const c = document.createElement("canvas"), g = c.getContext("2d"); c.width = txt.length > 5 ? 1024 : 256; c.height = txt.length > 5 ? 128 : 192; g.fillStyle = bg; g.fillRect(0, 0, c.width, c.height); g.strokeStyle = fg; g.lineWidth = 8; g.strokeRect(10, 10, c.width - 20, c.height - 20); g.fillStyle = fg; g.textAlign = "center"; g.textBaseline = "middle"; g.font = `800 ${txt.length > 5 ? 84 : 104}px 'Segoe UI', Arial, sans-serif`; g.fillText(txt, c.width / 2, c.height / 2 + 6);
    t = this.host.mkTex(c.width, c.height, new Uint8Array(g.getImageData(0, 0, c.width, c.height).data.buffer), false); this.signs.set(txt, t); return t;
  }
  /* list : [{ id, x, skin, pose, twin }] ; un modele protege ou illisible devient une voiture simple */
  async load(list, onp) {
    let k = 0;
    for (const L of list) {
      if (this.dead) return; let e;
      if (L.twin && this.cars[0]) { const a = this.cars[0].e; e = Object.create(a); Object.assign(e, { pose: { ...a.pose }, cur: { ...a.cur }, bounce: { y: 0, v: 0, w: 9, z: .3 }, spin: 0 }); }
      else {
        e = k ? new Studio3D(this.cv, this.host) : this.host;
        try {
          if (L.simple) throw 0; const [st] = await Promise.all([api("studio", { id: L.id }), e.load(L.id)]); if (this.dead) return;
          const want = st.skins.find(s => s.id === L.skin) || st.skins[0], s = e.newSet(want?.id || ""); s.files = new Set(want?.files || []); await e.loadSet(s, v => onp?.((k + v) / list.length)); if (this.dead) return; e.set = s;
        } catch (x) { if (this.dead) return; e.tex = new Map(); e.set = e.newSet(""); simpleCar(e, k ? [196, 62, 48] : [38, 150, 136]); }
      }
      e.wave = 1; e.prev = null; e.pit = null; e.li = [1, 1, 1]; Object.assign(e.pose, L.pose || {}); this.cars.push({ e, x: L.x, sq: 0, sh: 0 }); onp?.(++k / list.length);
    }
  }
  /* S : [{ x, v, a, g }] en metres, m/s, g ; t : temps de course ; ph : 'pre' | 'run' | 'end' */
  camera(S, t, ph, T) {
    const a = S[0], b = S[1] || S[0], lead = Math.max(a.x, b.x), mid = a.x + Math.max(-7, Math.min(7, (b.x - a.x) / 2)), sh = (f, k) => Math.sin(t * f + k) * Math.min(1, a.v / 60) * .02, C = (e, l, f) => ({ eye: [e[0] + sh(31, 0), Math.max(.22, e[1] + sh(37, 1)), e[2]], at: l, f });
    const one = !S[1], cx = one ? this.cars[0].x : 0, L = this.cars[0].e.len;
    if (ph === "pre") { const k = ease((t + 3) / 3); return C([cx + 3.9 - 1.6 * k, .75 + .1 * k, 5.6 - 1.2 * k], [cx - .2, .62, -L * .55], .72); }
    if (ph === "end") { const k = t * .16; return C([cx + Math.sin(.55 + k * .5) * 8.6, 1.5, this.end + 1 + Math.cos(.55 + k * .5) * 8.6], [cx, .6, this.end - L * .5], .72); }
    if (t < 1.9) return C([cx + (one ? 1.7 : 0), .95 + t * .12, mid - L - 4.6 - t * .5], [cx, .7, mid + 5], .78);
    const u = (t - 1.9) / Math.max(1, T - 1.9 - 1.6);
    if (lead > this.D - Math.max(14, S[0].v * .75)) return C([4.75, .95, this.D + 6.5], [cx * .5, .6, Math.min(lead, this.D + 3) - 2.2], .62 + .1 * ease((lead - this.D + 30) / 30));
    if (u < .30) return C([6.1, 1.0, mid + 5.6 - u * 22], [cx - .6, .6, mid - L * .5], .78);
    if (u < .56) return C([cx - 1.2 + (u - .3) * 9, .72, lead + 7.4 - (u - .3) * 6], [cx, .66, mid - 2.5], .66);
    if (u < .8) return C([cx, 4.1 - (u - .56) * 5, Math.max(lead - 24, Math.min(a.x, b.x)) - L - 7.5], [cx, .5, lead + 6], .86);
    return C([-4.9, .7, mid - L * .5 - 3.2 + (u - .8) * 22], [cx + .4, .66, mid - L * .45 + 1.2], .72);
  }
  puff(x, y, z, vz, k) { if (this.puffs.length < 230) this.puffs.push({ x, y, z, vx: (Math.random() - .5) * .9, vy: .35 + Math.random() * .5, vz, t: 0, l: 1.1 + Math.random() * .9, k }); }
  step(dt, S, t, ph) {
    S.forEach((s, i) => {
      const c = this.cars[i], e = c.e; if (!c) return; if (ph === "run" && s.g !== c.g && c.g) c.sh = .22; c.g = s.g; c.sh = Math.max(0, c.sh - dt);
      // l'arriere s'ecrase a l'acceleration, la voiture pique un peu a chaque passage de vitesse
      const want = ph === "run" ? Math.max(-.3, Math.min(1.2, s.a)) * (c.sh > 0 ? .1 : 1) : 0; c.sq += (want - c.sq) * (1 - Math.exp(-dt * 9)); c.s = s;
      const j = ph === "run" ? Math.sin(t * 43 + i * 2) * Math.min(1, s.v / 50) * .0022 : Math.sin(performance.now() / 45 + i) * .0007; Object.assign(e.cur, e.pose); e.cur.f += c.sq * .030 + j; e.cur.r -= c.sq * .026 - j; e.spin = s.x + (ph === "run" && t < 1.5 ? (1.5 - t) * t * 7 * (c.pw || 0) : 0);
      if (ph === "run" && t < 1.7 && (c.pw || 0) > .25 && Math.random() < dt * 70 * c.pw) { const p = e.m.pivots, ks = c.drive === "FWD" ? ["lf", "rf"] : c.drive === "AWD" ? ["lf", "rf", "lr", "rr"] : ["lr", "rr"], q = p[ks[Math.floor(Math.random() * ks.length)]]; if (q) this.puff(c.x + q[0], .12, s.x - e.bb[5] + q[2] - .2, -1.4 - Math.random() * 1.6, .5 * c.pw); }
    });
    for (const p of this.puffs) { p.t += dt; p.x += p.vx * dt; p.y += p.vy * dt; p.z += p.vz * dt; p.vz *= 1 - dt * 1.4; } this.puffs = this.puffs.filter(p => p.t < p.l);
  }
  draw(w, hh, S, t, ph, T, tree) {
    const gl = this.gl; if (!this.cars.length) return; const C = this.camera(S, t, ph, T), f = C.f * Math.max(1, Math.min(1.45, 1.9 / (w / hh))), VP = this.VP = M4.mul(M4.persp(f, w / hh, .12, 700), M4.look(C.eye, C.at)), d = V3.norm(V3.sub(C.at, C.eye)); this.eye = C.eye; this.f = f;
    gl.bindFramebuffer(gl.FRAMEBUFFER, null); gl.viewport(0, 0, w, hh); gl.clearColor(.03, .035, .045, 1); gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT); gl.enable(gl.DEPTH_TEST); gl.disable(gl.CULL_FACE); gl.disable(gl.BLEND);
    const sk = this.pg.sky; gl.useProgram(sk.p); gl.uniform4f(sk.u.uV, Math.atan2(-d[0], d[2]) , Math.asin(d[1]), f, w / hh); gl.depthMask(false); gl.bindVertexArray(this.host.quad); gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4); gl.depthMask(true);
    const each = flip => S.forEach((s, i) => { const c = this.cars[i], e = c.e, o = [c.x, -e.y0, s.x - e.bb[5]], p = 1 + .28 * Math.cos(s.x / 40 * 6.28319); e.li = [p, .55 + .3 * p, .55 + .3 * p]; e.mm = {}; for (const q of ["body", "lf", "rf", "lr", "rr"]) e.mm[q] = e.partM(q); e.scene(M4.mul(VP, M4.tr(...o)), flip, V3.sub(C.eye, o)); });
    each(true); gl.clear(gl.DEPTH_BUFFER_BIT);
    const r = this.pg.road, bx = i => { const c = this.cars[i], s = S[i]; if (!s) return [0, 0, 0, 0]; const b = c.e.bb; return [c.x, s.x - b[5] + (b[2] + b[5]) / 2, (b[3] - b[0]) / 2 * .92, (b[5] - b[2]) / 2 * .97]; };
    gl.useProgram(r.p); gl.uniformMatrix4fv(r.u.uVP, false, VP); gl.uniform1f(r.u.uZ, Math.round(C.eye[2] / 20) * 20); gl.uniform3fv(r.u.uEye, C.eye); gl.uniform1f(r.u.uD, this.D); gl.uniform1f(r.u.uOn, 1); gl.uniform4f(r.u.uA, ...bx(0)); gl.uniform4f(r.u.uB, ...bx(1)); gl.enable(gl.BLEND); gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA); gl.bindVertexArray(this.host.quad); gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4); gl.disable(gl.BLEND); gl.clear(gl.DEPTH_BUFFER_BIT);
    this.props(VP, C.eye, tree); each(false);
    if (this.puffs.length) { const o = new Float32Array(this.puffs.length * 5); [...this.puffs].sort((a, b) => Math.abs(b.z - C.eye[2]) - Math.abs(a.z - C.eye[2])).forEach((p, i) => { const k = p.t / p.l; o.set([p.x, p.y, p.z, .5 + k * 2.1, p.k * Math.min(1, k * 6) * (1 - k) ** 1.4], i * 5); }); const u = this.pg.puff; gl.useProgram(u.p); gl.uniformMatrix4fv(u.u.uVP, false, VP); gl.uniform1f(u.u.uPx, hh / (2 * Math.tan(f / 2))); gl.bindVertexArray(this.pv); gl.bindBuffer(gl.ARRAY_BUFFER, this.pb); gl.bufferSubData(gl.ARRAY_BUFFER, 0, o); gl.enable(gl.BLEND); gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA); gl.depthMask(false); gl.drawArrays(gl.POINTS, 0, this.puffs.length); gl.depthMask(true); gl.disable(gl.BLEND); }
    gl.bindVertexArray(null);
  }
  props(VP, eye, tree) {
    const gl = this.gl, { p, u } = this.pg.box; gl.useProgram(p); gl.uniformMatrix4fv(u.uVP, false, VP); gl.uniform3fv(u.uEye, eye); gl.uniform1i(u.tI, 0); gl.activeTexture(gl.TEXTURE0); gl.bindVertexArray(this.cube);
    const B = (x, y, z, sx, sy, sz, c, e = 0, tx) => { gl.uniform3f(u.uP, x, y, z); gl.uniform3f(u.uS, sx, sy, sz); gl.uniform4f(u.uC, ...c, e); gl.uniform1f(u.uTx, tx ? 1 : 0); if (tx) gl.bindTexture(gl.TEXTURE_2D, tx); gl.drawElements(gl.TRIANGLES, 36, gl.UNSIGNED_SHORT, 0); }, g = [.15, .16, .175], z0 = Math.floor((eye[2] - 90) / 8) * 8;
    for (let z = z0; z < z0 + 360; z += 8) for (const s of [-1, 1]) { B(s * 6.7, .42, z + 4, .34, .84, 7.86, g); if (((z / 8) % 2 + 2) % 2) B(s * 6.52, .56, z + 4, .03, .2, 7.86, [.05, .42, .37], .12); }
    for (let z = Math.ceil(z0 / 40) * 40; z < z0 + 420; z += 40) for (const s of [-1, 1]) { B(s * 7.6, 3.6, z, .13, 7.2, .13, [.16, .17, .19]); B(s * 6.6, 7.15, z, 2.1, .08, .12, [.16, .17, .19]); B(s * 5.75, 7.08, z, .7, .06, .26, [1, .93, .8], 1); }
    for (let z = 100; z < this.D; z += 100) if (Math.abs(z - eye[2]) < 330) for (const s of [-1, 1]) { B(s * 7.35, 1.5, z, .08, 2, .08, [.2, .2, .22]); B(s * 7.35, 2.6, z, 1.25, .92, .06, [.1, .5, .45], .25, this.sign(String(z))); }
    if (Math.abs(this.D - eye[2]) < 380) { for (const s of [-1, 1]) B(s * 6.15, 2.7, this.D, .3, 5.4, .3, [.22, .23, .25]); B(0, 5.35, this.D, 12.6, 1.1, .3, [.1, .5, .45], .35, this.sign("ARRIVÉE  ·  " + this.D + " M")); }
    if (eye[2] < 140) { B(0, .8, 9, .12, 1.6, .12, [.18, .19, .21]); B(0, 1.95, 9, .44, 1.45, .14, [.05, .055, .06]); [0, 1, 2, 3].forEach(i => { const on = tree === 9 ? i === 3 : i < tree, c = i === 3 ? [.1, 1, .35] : [1, .62, .08]; for (const s of [-1, 1]) B(s * .11, 2.48 - i * .34, 8.91, .15, .2, .05, on ? c : c.map(x => x * .1), on ? 1 : 0); }); }
  }
  /* position a l'ecran du toit d'une voiture */
  tag(i, s, W, H) { const e = this.cars[i].e, M = this.VP, a = [this.cars[i].x, e.bb[4] - e.y0 + .34, s.x - e.len * .5], q = M[3] * a[0] + M[7] * a[1] + M[11] * a[2] + M[15]; if (q < .5) return null; return [((M[0] * a[0] + M[4] * a[1] + M[8] * a[2] + M[12]) / q * .5 + .5) * W, (.5 - (M[1] * a[0] + M[5] * a[1] + M[9] * a[2] + M[13]) / q * .5) * H]; }
  free() { this.dead = true; for (const c of this.cars) c.e.dead = true; this.host.free(); }
}

function buildRun(pane) {
  S.run ||= { opp: "", dist: 400 };
  const D = S.run, id = S.cur.id, others = S.cars.filter(c => c.status !== "illisible" && c.id !== id); if (D.opp && !others.some(c => c.id === D.opp)) D.opp = "";
  const sel = h("select", { "aria-label": "Contre", onchange: e => { D.opp = e.target.value; load(); } }, h("option", { value: "", selected: !D.opp }, "Cette voiture d'origine"), h("optgroup", { label: "Tes autres voitures" }, others.map(c => h("option", { value: c.id, selected: D.opp === c.id }, c.name + (c.status === "modifiee" ? " (tes réglages)" : "")))));
  const dist = h("div", { class: "seg" }, [[400, "400 m"], [1000, "1 000 m"]].map(([v, l]) => h("button", { class: D.dist === v ? "on" : "", onclick: e => { D.dist = v; dist.querySelectorAll("button").forEach(b => b.classList.toggle("on", b === e.currentTarget)); stop(); if (V) { V.D = v; V.dirty = 5; } mode = "pre"; clock = -2.6; lanes(); } }, l)));
  const go = h("button", { class: "btn primary", id: "runGo", onclick: () => running ? end() : start() }, "Lancer"), road = h("div", { class: "rn" }), res = h("div"), diff = h("div");
  let cv = h("canvas", { "aria-label": "La course en 3D" });
  const tags = h("div", { class: "rtags" }), hud = h("div", { class: "rhud" }), bar_ = h("i"), wait = h("div", { class: "s3i" }, h("span", null, "Arrivée des voitures…"), h("div", { class: "pb" }, bar_)), view = h("div", { class: "rview", style: "display:none" }, cv, tags, hud, wait);
  let A = null, B = null, running = false, loop = false, L = [], seq = 0, V = null, mode = "pre", clock = -2.6, last = 0, seen = false;
  const mod = nEdits(), opp = () => S.cars.find(c => c.id === D.opp), solo = () => !D.opp && !mod;
  const at = (r, t) => { if (t <= 0) return { x: 0, v: 0, g: 1, a: 0 }; const n = r.trace.length - 1, i = t / r.dt, k = Math.min(n, Math.floor(i)), a = r.trace[k], b = r.trace[Math.min(k + 1, n)], f = Math.min(1, i - k), z = r.trace[Math.max(0, k - 2)], v = a[1] + (b[1] - a[1]) * f; return { x: a[0] + (b[0] - a[0]) * f + Math.max(0, i - n) * r.dt * v / 3.6, v, g: a[2], a: k > 1 ? (b[1] - z[1]) / 3.6 / ((Math.min(k + 1, n) - Math.max(0, k - 2)) * r.dt || 1) / 9.81 : 1 }; };
  const timeTo = (r, d) => { for (let i = 1; i < r.trace.length; i++) if (r.trace[i][0] >= d) { const a = r.trace[i - 1][0], b = r.trace[i][0]; return (i - 1 + (d - a) / (b - a || 1)) * r.dt; } return null; };
  const s2 = v => v.toFixed(2).replace(".", ",") + " s";
  const lanes = () => {
    if (!A || !B) return road.replaceChildren();
    const mk = (r, car, name) => { const fill = h("i"), big = h("b", null, "0"), sm = h("span", null, "km/h"), el = h("div", { class: "rl" }, h("img", { src: carImg(car), alt: "", onerror: e => e.target.style.visibility = "hidden" }), h("div", { class: "rt2" }, h("div", { class: "rh" }, h("span", null, name), h("div", { class: "rv" }, big, sm)), h("div", { class: "rbar" }, fill))); return { r, el, fill, big, sm, T: r["t" + D.dist] ?? timeTo(r, D.dist), name }; };
    L = [mk(A, S.cur, mod ? S.cur.name + " · tes réglages" : S.cur.name)]; if (!solo()) L.push(mk(B, opp() || S.cur, opp()?.name || S.cur.name + " · origine"));
    road.replaceChildren(...L.map(l => l.el), h("div", { class: "rk" }, [0, .25, .5, .75, 1].map(k => h("span", null, fmt(D.dist * k) + " m"))));
    const short = D.opp ? [mod ? "Tes réglages" : "Ta voiture", opp()?.name.split(" ").slice(0, 3).join(" ")] : mod ? ["Tes réglages", "Origine"] : [""];
    tags.replaceChildren(...L.map((l, i) => l.tag = h("div", { class: "rtag" + (i ? " b" : "") }, short[i])));
  };
  const show = t => { for (const l of L) { const c = at(l.r, t), done = l.T !== null && t >= l.T; l.fill.style.width = Math.min(100, c.x / D.dist * 100) + "%"; l.el.classList.toggle("ok", done && L.length > 1 && L.every(o => o === l || o.T === null || l.T < o.T - .005)); l.big.textContent = done ? s2(l.T) : fmt(c.v); l.sm.textContent = done ? `à ${fmt(at(l.r, l.T).v)} km/h` : `km/h · ${c.g || 1}e`; } };
  const fin = () => Math.max(...L.map(l => l.T ?? l.r.trace.length * l.r.dt)), first = () => Math.min(...L.map(l => l.T ?? 1e9));
  const stop = () => { running = false; go.textContent = "Lancer"; };
  const end = () => { stop(); show(fin() + 1); go.textContent = "Relancer"; if (V) { mode = "end"; clock = 0; V.puffs = []; } };
  const start = () => { stop(); if (!L.length) return; if (calm()) return end(); running = true; go.textContent = "Passer"; show(0); mode = "pre"; clock = V?.ready ? -2.6 : 0; if (V) V.puffs = []; last = 0; if (V?.ready) view.scrollIntoView({ block: "nearest", behavior: "smooth" }); spin(); };
  /* une image : etat des voitures au temps t, puis la camera qui convient */
  const frame = dt => {
    const w0 = view.clientWidth, h0 = view.clientHeight, dpr = Math.min(1.75, window.devicePixelRatio || 1), w = Math.round(w0 * dpr), hh = Math.round(h0 * dpr); if (!w || !hh) return; if (cv.width !== w || cv.height !== hh) { cv.width = w; cv.height = hh; }
    // a la fin : l'arret sur image au moment ou la premiere passe la ligne, avec le vrai ecart
    const ph = mode === "end" ? "end" : clock < 0 ? "pre" : "run", tt = ph === "end" ? Math.min(first(), fin()) : Math.max(0, clock); V.end = ph === "end" ? D.dist : 0;
    const Sx = L.map(l => { const s = at(l.r, tt); return { ...s, v: ph === "end" ? 0 : s.v / 3.6 }; }), tree = clock >= 0 ? 9 : clock > -.5 ? 3 : clock > -1 ? 2 : clock > -1.5 ? 1 : 0;
    V.step(dt, Sx, clock, ph); V.draw(w, hh, Sx, ph === "end" ? clock : ph === "pre" ? Math.max(-3, clock) : clock, ph, fin(), mode === "pre" && !running ? 0 : tree);
    L.forEach((l, i) => { const p = V.tag(i, Sx[i], w0, h0); l.tag.style.display = p && l.tag.textContent && p[0] > -40 && p[0] < w0 + 40 && p[1] > 0 && p[1] < h0 ? "" : "none"; if (p) l.tag.style.transform = `translate(-50%,-100%) translate(${p[0].toFixed(1)}px,${p[1].toFixed(1)}px)`; });
    const gap = L.length > 1 ? Sx[0].x - Sx[1].x : 0; hud.replaceChildren(...(ph === "end" ? [h("b", null, L.length < 2 ? s2(L[0].T ?? 0) : Math.abs(gap) < .05 ? "Égalité" : `${gap > 0 ? L[0].tag.textContent : L[1].tag.textContent} devant de ${Math.abs(gap).toFixed(Math.abs(gap) < 10 ? 1 : 0).replace(".", ",")} m`)] : ph === "run" ? [h("b", null, s2(clock)), h("span", null, fmt(Math.min(D.dist, Sx[0].x)) + " m"), h("span", null, fmt(Sx[0].v * 3.6) + " km/h")] : []));
  };
  const gaps = [];
  // une seule boucle ; elle rend la carte graphique des qu'on quitte l'onglet, meme pendant le chargement
  const spin = () => { if (!loop) { loop = true; requestAnimationFrame(tick); } };
  const tick = now => {
    if (!pane.isConnected) { if (seen || V?.dead) { loop = false; seq++; V?.free(); if (S.rv === V) S.rv = null; V = null; return; } return requestAnimationFrame(tick); } seen = true;
    const dt = Math.min(.15, last ? (now - last) / 1000 : 0), raw = last ? now - last : 0, on = V?.ready; last = now;
    if (running) { clock += running && !on ? raw / 1000 : dt; show(Math.max(0, clock)); if (clock >= fin() + (on ? .9 : 0)) end(); } else if (on && mode === "end") clock += dt;
    if (on && (V.w0 !== view.clientWidth || V.h0 !== view.clientHeight)) { V.w0 = view.clientWidth; V.h0 = view.clientHeight; V.dirty = 4; }
    if (on && !document.hidden && (running || mode === "end" || V.dirty > 0)) { V.dirty = (V.dirty || 0) - 1; frame(dt); if (!S.rvKeep && gaps.push(raw) === 14) { gaps.sort((a, b) => a - b); if (gaps[7] > 140) { S.slow3d = true; V.free(); V = S.rv = null; view.style.display = "none"; if (running) clock = 0; } } }
    if (running || V) requestAnimationFrame(tick); else loop = false;
  };
  const load3d = async k => {
    V?.free(); V = S.rv = null; if (S.slow3d || !L.length) return; view.style.display = ""; wait.style.display = ""; bar_.style.width = "0"; hud.replaceChildren();
    const c2 = h("canvas", { "aria-label": "La course en 3D" }); cv.replaceWith(c2); cv = c2;
    try {
      const v = new RaceView(c2); V = S.rv = v; v.D = D.dist; spin();
      c2.addEventListener("webglcontextlost", ev => { ev.preventDefault(); if (v.dead) return; v.dead = true; if (V === v) { V = S.rv = null; view.style.display = "none"; if (running && clock < 0) clock = 0; } }); const solo_ = L.length < 2, o = opp();
      const list = [{ id, x: solo_ ? 0 : 2.1, skin: PREFS.skin?.[id], simple: no3d(S.cur) }]; if (!solo_) list.push(o ? { id: o.id, x: -2.1, skin: PREFS.skin?.[o.id] } : { id, x: -2.1, twin: true });
      await v.load(list, p => bar_.style.width = p * 100 + "%"); if (v.dead || k !== seq) return;
      const mine = v.cars[0].e; if (!mine.simple) poseOf(mine); if (v.cars[1] && !o) Object.assign(v.cars[1].e.pose, { f: 0, r: 0, cf: 0, cr: 0, tf: 0, tr: 0, kf: 1, kr: 1, wf: 1, wr: 1 });
      // la fumee au depart suit le rapport poids / puissance
      L.forEach((l, i) => { const r = l.r, t100 = r.t100 || 9; v.cars[i].pw = Math.max(0, Math.min(1, (7.5 - t100) / 4)); v.cars[i].drive = i === 0 ? driveNow() : o ? "RWD" : String(S.cur.traction || "RWD").trim().toUpperCase().replace(/^AWD.*/, "AWD"); });
      v.ready = true; v.dirty = 40; wait.style.display = "none"; last = 0; spin();
    } catch (x) { if (k === seq && V) { V.free(); V = S.rv = null; } if (k === seq) view.style.display = "none"; }
  };
  const table = () => {
    if (!A || !B) return res.replaceChildren(h("div", { class: "empty" }, "Estimation impossible : il manque la courbe moteur ou la boîte de cette voiture."));
    const one = solo(), row = (l, k, u, low) => { const a = A[k], b = B[k]; if (!a && !b) return null; const s = v => v ? u === "s" ? s2(v) : fmt(v) + " " + u : "jamais", d = a && b ? a - b : 0, eq = Math.abs(d) < (u === "s" ? .01 : .5); return h("tr", null, h("td", null, l), h("td", { class: "a" }, s(a)), one ? null : h("td", { class: "b" }, s(b)), one ? null : h("td", { class: "dl" + (eq || !d ? "" : (low ? d < 0 : d > 0) ? " good" : " bad") }, eq || !d ? "=" : (d > 0 ? "+" : "−") + (u === "s" ? s2(Math.abs(d)) : fmt(Math.abs(d)) + " " + u))); };
    res.replaceChildren(h("div", { class: "card" }, h("h3", null, "Les temps", helpIcon("Calculés avec les fichiers de la voiture : puissance, poids, boîte et pneus.\nRoute sèche, pneus chauds, départ parfait.\nConseil : sers-t'en pour comparer. En jeu, la piste et le départ changent un peu les temps.")), h("div", { class: "body" }, h("table", { class: "dt" }, h("thead", null, h("tr", null, h("th", null, ""), h("th", { style: "text-align:right" }, mod ? "Tes réglages" : "Cette voiture"), one ? null : h("th", { style: "text-align:right" }, opp()?.name || "Origine"), one ? null : h("th", { style: "text-align:right" }, "Écart"))),
      h("tbody", null, row("0 à 100 km/h", "t100", "s", true), row("0 à 200 km/h", "t200", "s", true), row("400 m", "t400", "s", true), row("1 000 m", "t1000", "s", true), row("Vitesse max", "vmax", "km/h", false))))));
  };
  const load = async () => {
    const k = ++seq; stop(); mode = "pre"; clock = -2.6; go.disabled = true; A = B = null;
    try {
      const o = D.opp, me = await api("perf", { id, edits: S.edits }), r = o ? (await api("perf", { id: o })).cur : me.base, ch = mod ? await api("diff", { id, edits: S.edits }) : null; if (k !== seq || S.cur?.id !== id) return;
      A = me.cur; B = r;
      diff.replaceChildren(ch?.changes.length ? h("div", { class: "card" }, h("h3", null, "Ce que tu as changé"), h("div", { class: "body" }, changesTable(ch.changes))) : h("p", { class: "sub", style: "margin:0" }, "Aucun réglage changé. Change la puissance, le poids ou les pneus, puis reviens voir la différence."));
    } catch (e) { if (k !== seq) return; toast(e.message, true); }
    go.disabled = !(A && B); lanes(); table(); load3d(k);
  };
  const run = { frame, set: (m, c) => { mode = m; clock = c; }, get V() { return V; }, get T() { return fin(); } }; window.__run = run;
  pane.append(h("div", { class: "run" }, h("div", { class: "rs" }, h("span", { class: "note" }, "Contre"), sel, dist, go), view, road, res, diff));
  load();
}
