// Formato leve das peças 3D, em milímetros. O mesmo código grava (ao converter STEP) e lê (na tela).
// "M3D1" · u16 grupos · f32×6 mínimo e tamanho · por grupo: rgb, bytes por índice, u32 vértices, u32 triângulos · depois posições u16, normais i8 e índices.
const srgb = (v) => Math.round(255 * Math.min(1, Math.max(0, v <= 0.0031308 ? 12.92 * v : 1.055 * v ** (1 / 2.4) - 0.055)));

export function paraBin(malhas) {
  const G = new Map(), mn = [Infinity, Infinity, Infinity], mx = [-Infinity, -Infinity, -Infinity];
  for (const m of malhas) {
    const P = m.attributes.position.array, N = m.attributes.normal?.array, I = m.index.array;
    for (let i = 0; i < P.length; i++) { const k = i % 3; if (P[i] < mn[k]) mn[k] = P[i]; if (P[i] > mx[k]) mx[k] = P[i]; }
    // cada face pode ter a sua cor; o que sobrar usa a cor da malha
    const nt = I.length / 3, cor = new Array(nt).fill(m.color || [0.4, 0.4, 0.4]);
    for (const f of m.brep_faces || []) if (f.color) for (let t = f.first; t <= f.last; t++) cor[t] = f.color;
    const mapa = new Map();
    for (let t = 0; t < nt; t++) {
      const c = cor[t].map(srgb), ch = c.join(); let g = G.get(ch); if (!g) G.set(ch, g = { c, p: [], n: [], i: [] });
      let v = mapa.get(ch); if (!v) mapa.set(ch, v = new Map());
      for (let k = 0; k < 3; k++) {
        const a = I[t * 3 + k]; let b = v.get(a);
        if (b === undefined) { b = g.p.length / 3; v.set(a, b); g.p.push(P[a * 3], P[a * 3 + 1], P[a * 3 + 2]); if (N) g.n.push(N[a * 3], N[a * 3 + 1], N[a * 3 + 2]); else g.n.push(0, 0, 1); }
        g.i.push(b);
      }
    }
  }
  if (!G.size) throw new Error('modelo vazio');
  const gs = [...G.values()], tam = mn.map((v, k) => Math.max(mx[k] - v, 1e-6)); let n = 4 + 2 + 24 + gs.length * 12;
  for (const g of gs) { g.b = g.p.length / 3 > 65535 ? 4 : 2; n += g.p.length * 2 + g.n.length + g.i.length * g.b; }
  const d = new DataView(new ArrayBuffer(n)); let o = 0; for (const c of 'M3D1') d.setUint8(o++, c.charCodeAt(0));
  d.setUint16(o, gs.length, true); o += 2; for (const v of [...mn, ...tam]) { d.setFloat32(o, v, true); o += 4; }
  for (const g of gs) { for (const c of g.c) d.setUint8(o++, c); d.setUint8(o++, g.b); d.setUint32(o, g.p.length / 3, true); d.setUint32(o + 4, g.i.length / 3, true); o += 8; }
  for (const g of gs) {
    for (let i = 0; i < g.p.length; i++) { d.setUint16(o, Math.round((g.p[i] - mn[i % 3]) / tam[i % 3] * 65535), true); o += 2; }
    for (const v of g.n) d.setInt8(o++, Math.max(-127, Math.min(127, Math.round(v * 127) || 0)));
    for (const v of g.i) { if (g.b === 4) d.setUint32(o, v, true); else d.setUint16(o, v, true); o += g.b; }
  }
  return new Uint8Array(d.buffer);
}

export function deBin(u8) {
  const b = u8.slice().buffer, d = new DataView(b); if (d.getUint32(0) !== 0x4d334431) throw new Error('peça 3D em formato desconhecido');
  const ng = d.getUint16(4, true), f = []; for (let i = 0; i < 6; i++) f.push(d.getFloat32(6 + i * 4, true));
  let o = 30; const gs = []; for (let i = 0; i < ng; i++, o += 12) gs.push({ cor: [d.getUint8(o), d.getUint8(o + 1), d.getUint8(o + 2)], b: d.getUint8(o + 3), nv: d.getUint32(o + 4, true), nt: d.getUint32(o + 8, true) });
  for (const g of gs) {
    const q = new Uint16Array(b.slice(o, o += g.nv * 6)); g.pos = new Float32Array(q.length); for (let i = 0; i < q.length; i++) g.pos[i] = f[i % 3] + q[i] / 65535 * f[3 + i % 3];
    g.nor = new Int8Array(b.slice(o, o += g.nv * 3)); const ib = b.slice(o, o += g.nt * 3 * g.b); g.idx = g.b === 4 ? new Uint32Array(ib) : new Uint16Array(ib);
  }
  return { min: f.slice(0, 3), tam: f.slice(3), grupos: gs };
}
