// Esquema elétrico ao lado da placa em 3D. Recebe o desenho pronto do Python; aqui só se desenha, move e descobre onde foi o clique.
// Todo texto do arquivo vai para o canvas, nunca como HTML.
const COR = {
  papel: '#f7f6f0', fio: '#008a00', fio_energia: '#840000', barramento: '#000084', corpo: '#840000', miolo: '#ffffc8', pino: '#840000', nome_pino: '#006464', num_pino: '#a90000', ref: '#005f5f', campo: '#840084',
  rotulo: '#111111', global: '#840000', hier: '#725600', porta: '#ffffa0', nc: '#000084', nota: '#0000c2', moldura: '#8f8a80', folha: '#840000', folha_miolo: '#fffbe6', folha_nome: '#006464', folha_arquivo: '#725600', folha_pino: '#006464', dnp: '#dc090d99',
};
const REALCE = '#ff8a00', FOLGA = 5;
const LETRA = 1.376;                     // corpo da fonte Inter para uma letra maiúscula de altura 1
const cor = (c) => COR[c] || c;

export class Esquema {
  constructor(tela, aoClicar, aoTrocar) {
    this.tela = tela; this.x = tela.getContext('2d', { willReadFrequently: true });       // desenho feito pelo processador: não disputa a GPU com o 3D nem chega pela metade na janela
    this.aoClicar = aoClicar; this.aoTrocar = aoTrocar; this.d = null; this.n = 0; this.sel = { pecas: new Set(), redes: new Set(), pino: null }; this.vistas = new Map(); this.imgs = new Map();
    this.regua = document.createElement('canvas').getContext('2d'); this.larguras = new Map(); let ini = null;
    tela.addEventListener('pointerdown', (e) => { ini = [e.clientX, e.clientY, this.v?.x, this.v?.y, e.button, false]; tela.setPointerCapture(e.pointerId); this.voo = null; });
    tela.addEventListener('pointermove', (e) => {
      if (!this.d) return; if (!ini) { this.passar(e); return; } const dx = e.clientX - ini[0], dy = e.clientY - ini[1]; if (!ini[5] && Math.hypot(dx, dy) < 5) return;
      ini[5] = true; tela.style.cursor = 'grabbing'; this.v.x = ini[2] - dx / this.v.k; this.v.y = ini[3] - dy / this.v.k; this.pedir();
    });
    const solta = (e, clica) => { if (ini && clica && !ini[5] && ini[4] === 0) this.clique(e); ini = null; tela.style.cursor = ''; };
    tela.addEventListener('pointerup', (e) => solta(e, true)); tela.addEventListener('pointercancel', (e) => solta(e, false));
    tela.addEventListener('pointerleave', () => { if (this.sob) { this.sob = null; this.pedir(); } });
    tela.addEventListener('wheel', (e) => { if (!this.d || e.ctrlKey) return; e.preventDefault(); this.voo = null; const p = this.local(e); this.zoom(Math.exp(-e.deltaY * (e.deltaMode ? 0.05 : 0.0016)), p); }, { passive: false });
    tela.addEventListener('keydown', (e) => {
      if (!this.d || e.ctrlKey || e.altKey) return; const q = 60 / this.v.k, m = { ArrowLeft: [-q, 0], ArrowRight: [q, 0], ArrowUp: [0, -q], ArrowDown: [0, q] }[e.key];
      if (m) { this.v.x += m[0]; this.v.y += m[1]; this.pedir(); } else if (e.key === '+' || e.key === '=') this.zoom(1.25); else if (e.key === '-') this.zoom(0.8); else if (e.key === 'Home') this.ajustar(); else return; e.preventDefault();
    });
    new ResizeObserver(() => this.medir()).observe(tela.parentElement);
  }
  get f() { return this.d?.folhas[this.n]; }
  usar(d, manter) {
    const nome = this.f?.nome, v = this.v; this.d = d; this.n = 0; this.sob = null; if (!manter) { this.vistas.clear(); this.sel = { pecas: new Set(), redes: new Set(), pino: null }; }
    if (!d) { this.v = null; this.pedir(); return; } for (const f of d.folhas) this.preparar(f);
    const k = manter ? d.folhas.findIndex((f) => f.nome === nome) : -1; if (k >= 0) { this.n = k; this.v = v; this.pedir(); } else this.trocar(0);
  }
  preparar(f) {
    // caixas dos textos, para o clique: dependem da largura da letra, que só a tela sabe
    for (const r of f.redes) r.cx = r.p.filter((q) => q[0] === 't' || q[0] === 'b').map((q) => this.caixaTexto(q));
    for (const p of f.pecas) p.cx = p.p.filter((q) => q[0] === 't' && (q[1] === 'ref' || q[1] === 'campo')).map((q) => this.caixaTexto(q));
    f.gPeca = Map.groupBy(f.pecas, (p) => p.r || p.s); f.gRede = Map.groupBy(f.redes, (r) => r.n); f.nRede = new Set(f.pecas.flatMap((p) => p.n.map((n) => n[3]))); for (const r of f.redes) f.nRede.add(r.n);
  }
  trocar(n) { if (this.v && this.f) this.vistas.set(this.n, this.v); this.n = n; this.voo = null; this.v = this.vistas.get(n) || null; if (!this.v) this.ajustar(); this.pedir(); this.aoTrocar?.(n); }
  medir() {
    const b = this.tela.parentElement.getBoundingClientRect(); if (b.width < 2 || b.height < 2) return; const antes = this.w; this.w = b.width; this.h = b.height; this.dpr = Math.min(devicePixelRatio, 2);
    this.tela.width = Math.round(b.width * this.dpr); this.tela.height = Math.round(b.height * this.dpr); if (this.d && (!this.v || !antes || this.inteira)) this.ajustar(); this.pintar();
  }
  ajustar() { if (!this.f || !this.w) return; const [a, b, c, d] = this.f.uso; this.v = { x: (a + c) / 2, y: (b + d) / 2, k: Math.min(this.w / (c - a), this.h / (d - b)) * 0.98 }; this.pedir(); this.inteira = true; }
  zoom(m, p = [this.w / 2, this.h / 2]) { const v = this.v, a = this.mm(p), [x0, , x1] = this.f.caixa; v.k = Math.min(90, Math.max(this.w / (x1 - x0) * 0.4, v.k * m)); const b = this.mm(p); v.x += a[0] - b[0]; v.y += a[1] - b[1]; this.pedir(); }
  local(e) { const b = this.tela.getBoundingClientRect(); return [e.clientX - b.left, e.clientY - b.top]; }
  mm([x, y]) { return [(x - this.w / 2) / this.v.k + this.v.x, (y - this.h / 2) / this.v.k + this.v.y]; }

  // ---------- texto ----------
  partes(t) { const l = []; let i = 0; for (const m of t.matchAll(/~\{([^}]*)\}/g)) { if (m.index > i) l.push([t.slice(i, m.index), 0]); l.push([m[1], 1]); i = m.index + m[0].length; } if (i < t.length) l.push([t.slice(i), 0]); return l; }
  largura(t, forte) { const k = (forte ? 'f' : '') + t; let w = this.larguras.get(k); if (w === undefined) { this.regua.font = `${forte ? 800 : 600} 100px Inter`; w = this.partes(t).reduce((a, [s]) => a + this.regua.measureText(s).width, 0) / 100 * LETRA; this.larguras.set(k, w); } return w; }
  caixaTexto(q) {
    if (q[0] === 'b') { const [, , x, y, s, tam, forma, t] = q, w = this.largura(t) * tam + tam * (forma[0] === 'g' ? 1.9 : 1.6), h = tam; return s === 0 ? [x, y - h, x + w, y + h] : s === 2 ? [x - w, y - h, x, y + h] : s === 1 ? [x - h, y - w, x + h, y] : [x - h, y, x + h, y + w]; }
    const [, , x, y, rot, tam, h, v, t, forte] = q, w = this.largura(t, forte) * tam, a = -(h + 1) / 2 * w, b = v === 1 ? -tam : v === 0 ? -tam / 2 : 0;
    return rot ? [x + b, y - a - w, x + b + tam, y - a] : [x + a, y + b, x + a + w, y + b + tam];
  }
  escrever(t, x, y, rot, tam, h, v, forte) {
    const c = this.x, px = tam * this.v.k * LETRA; if (px < 3.2) { if (px > 1.4) { const w = this.largura(t, forte) * tam * this.v.k, g = c.globalAlpha; c.globalAlpha = g * 0.3; c.save(); c.translate(x, y); if (rot) c.rotate(-Math.PI / 2); c.fillRect(-(h + 1) / 2 * w, -px * .5, w, px * .4); c.restore(); c.globalAlpha = g; } return; }
    const f = `${forte ? 800 : 600} ${px.toFixed(1)}px Inter`; if (this.fonte !== f) c.font = this.fonte = f;
    const alto = px / LETRA, y0 = v === 1 ? 0 : v === 0 ? alto / 2 : alto; c.save(); c.translate(x, y); if (rot) c.rotate(-Math.PI / 2);
    if (!t.includes('~{')) { c.textAlign = h < 0 ? 'left' : h ? 'right' : 'center'; c.fillText(t, 0, y0); c.restore(); return; }
    c.textAlign = 'left'; let a = -(h + 1) / 2 * this.largura(t, forte) * tam * this.v.k; for (const [s, barra] of this.partes(t)) { const w = c.measureText(s).width; c.fillText(s, a, y0); if (barra) c.fillRect(a, y0 - alto * 1.28, w, Math.max(1, alto * .1)); a += w; } c.restore();
  }

  // ---------- desenho ----------
  pedir() { this.inteira = false; if (!this.quadro) this.quadro = requestAnimationFrame((t) => { this.quadro = 0; this.andar(t); this.pintar(); }); }
  andar(t) { const v = this.voo; if (!v) return; v.t0 ??= t; const k = Math.min(1, (t - v.t0) / 260), s = k * k * (3 - 2 * k); for (const c of ['x', 'y']) this.v[c] = v.a[c] + (v.b[c] - v.a[c]) * s; this.v.k = v.a.k * (v.b.k / v.a.k) ** s; if (k < 1) { const i = this.inteira; this.pedir(); this.inteira = i; } else this.voo = null; }
  um(q, tinta) {
    const c = this.x, { x: vx, y: vy, k } = this.v, mx = this.w / 2 - vx * k, my = this.h / 2 - vy * k, X = (x) => x * k + mx, Y = (y) => y * k + my, C = tinta || cor(q[1]);
    if (q[0] === 'l') { const p = q[3]; c.beginPath(); c.moveTo(X(p[0]), Y(p[1])); for (let i = 2; i < p.length; i += 2) c.lineTo(X(p[i]), Y(p[i + 1])); if (q[4]) c.closePath(); if (q[5] && !tinta) { c.fillStyle = cor(q[5]); c.fill(); } c.strokeStyle = C; c.lineWidth = Math.max(q[1] === 'fio' ? 1.3 : 1, q[2] * k * 1.25); c.stroke(); }
    else if (q[0] === 'c') { c.beginPath(); c.arc(X(q[3]), Y(q[4]), Math.max(.8, q[5] * k), 0, 7); if (q[6]) { c.fillStyle = tinta || cor(q[6]); c.fill(); } if (q[2]) { c.strokeStyle = C; c.lineWidth = Math.max(1, q[2] * k * 1.25); c.stroke(); } }
    else if (q[0] === 't') { c.fillStyle = C; this.escrever(q[8], X(q[2]), Y(q[3]), q[4], q[5], q[6], q[7], q[9]); }
    else if (q[0] === 'b') this.bandeira(q, X(q[2]), Y(q[3]), C, tinta);
    else if (q[0] === 'i') { let im = this.imgs.get(q[5]); if (!im) { im = new Image(); im.onload = () => this.pedir(); im.src = q[5]; this.imgs.set(q[5], im); } if (im.complete && im.naturalWidth) c.drawImage(im, X(q[1]), Y(q[2]), q[3] * k, q[4] * k); }
  }
  bandeira(q, x, y, C) {
    const c = this.x, [, , , , sent, tam, forma, t] = q, k = this.v.k, T = tam * k, s = sent === 0 || sent === 1 ? 1 : -1, w = this.largura(t) * T, glob = forma[0] === 'g', tipo = forma.slice(2), ini = ['input', 'bidirectional', 'tri_state'].includes(tipo), fim = ['output', 'bidirectional', 'tri_state'].includes(tipo);
    const L = glob ? w + T * 1.9 : T * 1.15, h = glob ? T : T * .55, b = Math.min(h, L / 2), p = [[ini ? b : 0, -h], [fim ? L - b : L, -h], ...(fim ? [[L, 0]] : []), [fim ? L - b : L, h], [ini ? b : 0, h], ...(ini ? [[0, 0]] : [])];
    c.save(); c.translate(x, y); if (sent % 2) c.rotate(-Math.PI / 2); c.beginPath(); p.forEach(([a, d], i) => c[i ? 'lineTo' : 'moveTo'](a * s, d)); c.closePath(); c.strokeStyle = C; c.lineWidth = Math.max(1, .15 * k * 1.25); c.stroke(); c.restore();
    c.fillStyle = C; const d = s * (glob ? T * .95 : T * 1.45); this.escrever(t, x + (sent % 2 ? 0 : d), y - (sent % 2 ? d : 0), sent % 2, tam, -s, 0, 0);
  }
  pintar() {
    const c = this.x, f = this.f; c.setTransform(1, 0, 0, 1, 0, 0); this.fonte = ''; c.fillStyle = '#2a3136'; c.fillRect(0, 0, this.tela.width, this.tela.height); if (!f || !this.v || !this.w) return;
    c.setTransform(this.dpr, 0, 0, this.dpr, 0, 0); c.lineCap = c.lineJoin = 'round'; c.textBaseline = 'alphabetic'; const { x: vx, y: vy, k } = this.v, X = (x) => (x - vx) * k + this.w / 2, Y = (y) => (y - vy) * k + this.h / 2, [a, b, e, d] = f.caixa;
    c.fillStyle = COR.papel; c.fillRect(X(a), Y(b), (e - a) * k, (d - b) * k);
    const { pecas, redes } = this.sel, foco = pecas.size || redes.size, apaga = foco ? .42 : 1, m = 6, x0 = vx - this.w / 2 / k - m, x1 = vx + this.w / 2 / k + m, y0 = vy - this.h / 2 / k - m, y1 = vy + this.h / 2 / k + m, dentro = (p) => p.c[2] > x0 && p.c[0] < x1 && p.c[3] > y0 && p.c[1] < y1;
    c.globalAlpha = apaga; for (const q of f.livres) this.um(q);
    const on = [], fios = [];
    for (const p of f.pecas) { if (pecas.has(p.r || p.s)) { on.push(p); continue; } if (dentro(p)) for (const q of p.p) this.um(q); }
    for (const r of f.redes) if (r.n && redes.has(r.n)) fios.push(r); else for (const q of r.p) this.um(q);
    c.globalAlpha = 1;
    for (const p of on) { const g = 1; c.fillStyle = '#ff8a002e'; c.strokeStyle = REALCE; c.lineWidth = 2.5; c.beginPath(); c.roundRect(X(p.c[0] - g), Y(p.c[1] - g), (p.c[2] - p.c[0] + 2 * g) * k, (p.c[3] - p.c[1] + 2 * g) * k, 5); c.fill(); c.stroke(); for (const q of p.p) this.um(q); }
    const halo = (l) => { c.strokeStyle = '#ff8a0066'; c.lineWidth = Math.max(7, .9 * k); c.beginPath(); for (const q of l) { c.moveTo(X(q[0]), Y(q[1])); for (let i = 2; i < q.length; i += 2) c.lineTo(X(q[i]), Y(q[i + 1])); } c.stroke(); };
    if (redes.size) {
      const pinos = f.pecas.flatMap((p) => p.n.filter((n) => redes.has(n[3])).map((n) => [n[0], n[1], n[4], n[5]])), l = fios.flatMap((r) => r.p.filter((q) => q[0] === 'l').map((q) => q[3])); halo([...l, ...pinos]);
      for (const q of pinos) this.um(['l', 'pino', .2, q, 0, 0], '#c24a00'); for (const r of fios) for (const q of r.p) this.um(q, '#c24a00');
    }
    for (const q of this.pinosDe()) { this.um(['l', 'pino', .32, [q[0], q[1], q[4], q[5]], 0, 0], REALCE); c.strokeStyle = REALCE; c.lineWidth = 2.5; c.beginPath(); c.arc(X(q[0]), Y(q[1]), Math.max(6, 1.1 * k), 0, 7); c.stroke(); }
    const s = this.sob; if (s) { c.globalAlpha = .55; if (s.fios) halo(s.fios); else if (s.c) { c.strokeStyle = REALCE; c.lineWidth = 1.5; c.beginPath(); c.roundRect(X(s.c[0] - .8), Y(s.c[1] - .8), (s.c[2] - s.c[0] + 1.6) * k, (s.c[3] - s.c[1] + 1.6) * k, 5); c.stroke(); } c.globalAlpha = 1; }
  }

  // ---------- o que está embaixo do ponto ----------
  alvo(e) {
    const f = this.f; if (!f || !this.v) return null; const [x, y] = this.mm(this.local(e)), t = FOLGA / this.v.k, em = (c, g = 0) => x >= c[0] - g && x <= c[2] + g && y >= c[1] - g && y <= c[3] + g;
    const perto = (p, fecha) => { let m = 1e9; for (let i = 0; i + 3 < p.length; i += 2) m = Math.min(m, dist(x, y, p[i], p[i + 1], p[i + 2], p[i + 3])); return m; };
    let best = null; const poe = (d, v) => { if (d < t && (!best || d < best[0])) best = [d, v]; };
    for (const r of f.redes) { if (!r.n) continue; for (const q of r.p) poe(q[0] === 'l' ? perto(q[3]) : q[0] === 'c' ? Math.max(0, Math.hypot(x - q[3], y - q[4]) - q[5]) : 1e9, { rede: r.n, fios: r.p.filter((z) => z[0] === 'l').map((z) => z[3]) }); for (const c of r.cx) if (em(c)) poe(0, { rede: r.n, fios: r.p.filter((z) => z[0] === 'l').map((z) => z[3]) }); }
    if (!best) for (const p of f.pecas) if (em(p.c, t)) for (const n of p.n) if (n[3]) poe(dist(x, y, n[0], n[1], n[4], n[5]) * 1.6, { rede: n[3], fios: [[n[0], n[1], n[4], n[5]]] });
    if (best) return best[1];
    let m = null; for (const p of f.pecas) if (p.r && (em(p.c, t * .6) || p.cx.some((c) => em(c)))) { const a = (p.c[2] - p.c[0]) * (p.c[3] - p.c[1]); if (!m || a < m[0]) m = [a, { peca: p.r, c: p.c }]; } if (m) return m[1];
    for (const [i, a, b, c, d] of f.filhas) if (em([a, b, c, d])) return { folha: i, c: [a, b, c, d] };
    return null;
  }
  passar(e) { const a = this.alvo(e), k = (o) => o && (o.rede || o.peca || o.folha); this.tela.style.cursor = a ? 'pointer' : ''; if (k(a) !== k(this.sob)) { this.sob = a; this.inteira ? this.repintar() : this.pedir(); } }
  repintar() { const i = this.inteira; this.pedir(); this.inteira = i; }
  clique(e) { const a = this.alvo(e); this.tela.focus({ preventScroll: true }); if (a?.folha !== undefined) { this.sob = null; this.trocar(a.folha); return; } this.aoClicar(a || {}); }

  // ---------- seleção que vem da placa ou da lista ----------
  folhasDe({ pecas, redes } = this.sel) { return this.d ? this.d.folhas.map((f, i) => [...pecas].some((p) => f.gPeca.has(p)) || !pecas.size && [...redes].some((r) => f.nRede.has(r)) ? i : -1).filter((i) => i >= 0) : []; }
  // `pinoRef` = [referência, número] marca um pino do componente
  realcar({ pecas = [], redes = [], pinoRef = null } = {}, mover = true) {
    this.sel = { pecas: new Set(pecas), redes: new Set(redes), pino: pinoRef }; if (!this.d) return; if (!pecas.length && !redes.length) { this.repintar(); this.aoTrocar?.(this.n); return; }
    if (mover) { const com = pinoRef ? this.d.folhas.map((f, i) => (this.pinosDe(f).length ? i : -1)).filter((i) => i >= 0) : [], l = com.length ? com : this.folhasDe(); if (l.length && !l.includes(this.n)) this.trocar(l[0]); if (l.length) this.mostrar(); } this.repintar(); this.aoTrocar?.(this.n);
  }
  pinosDe(f = this.f) { const s = this.sel.pino; return s && f ? (f.gPeca.get(s[0]) || []).flatMap((p) => p.n.filter((n) => n[2].split(', ').includes(s[1]))) : []; }
  mostrar() {
    const f = this.f, { pecas, redes } = this.sel, meus = this.pinosDe(), cs = meus.length ? meus.map((n) => [Math.min(n[0], n[4]) - 12, Math.min(n[1], n[5]) - 9, Math.max(n[0], n[4]) + 12, Math.max(n[1], n[5]) + 9]) : [...pecas].flatMap((p) => (f.gPeca.get(p) || []).map((q) => q.c));
    if (!cs.length) for (const r of f.redes) if (redes.has(r.n)) { for (const q of r.p) if (q[0] === 'l') for (let i = 0; i < q[3].length; i += 2) cs.push([q[3][i], q[3][i + 1], q[3][i], q[3][i + 1]]); cs.push(...r.cx); }
    if (!cs.length || !this.w) return; if (!this.v) this.ajustar();
    const c = [Math.min(...cs.map((q) => q[0])), Math.min(...cs.map((q) => q[1])), Math.max(...cs.map((q) => q[2])), Math.max(...cs.map((q) => q[3]))], w = c[2] - c[0] + 8, h = c[3] - c[1] + 8;
    // só aproxima se a letra estiver pequena para ler e só afasta se não couber
    const cabe = Math.min(this.w / w, this.h / h) * .92, k = Math.min(cabe, Math.max(this.v.k, 7)), v = this.v, hw = this.w / 2 / k, hh = this.h / 2 / k, x = (c[0] + c[2]) / 2, y = (c[1] + c[3]) / 2;
    if (k === v.k && c[0] > v.x - hw && c[2] < v.x + hw && c[1] > v.y - hh && c[3] < v.y + hh) return;
    const b = { x, y, k }; if (matchMedia('(prefers-reduced-motion: reduce)').matches) { this.v = b; this.pedir(); return; } this.voo = { a: { ...v }, b }; this.v = { ...v }; this.pedir();
  }
}
function dist(x, y, a, b, c, d) { const u = c - a, v = d - b, q = u * u + v * v, t = q ? Math.max(0, Math.min(1, ((x - a) * u + (y - b) * v) / q)) : 0; return Math.hypot(x - a - t * u, y - b - t * v); }
