// Placa em 3D, camada por camada. Recebe a cena pronta do Python; aqui só se desenha, separa as camadas e descobre onde foi o clique.
import * as T from 'three';
import { OrbitControls } from 'three/examples/jsm/controls/OrbitControls.js';
import { RoomEnvironment } from 'three/examples/jsm/environments/RoomEnvironment.js';
import { Earcut } from 'three/src/extras/Earcut.js';
import { deBin } from './malha.js';
import { mergeGeometries } from 'three/examples/jsm/utils/BufferGeometryUtils.js';

const PLACA = {
  azul: ['#052a63', '#0d4488', '#f4f6f7'], verde: ['#06391f', '#0f5a33', '#f4f6f7'], preta: ['#16181a', '#2a2d30', '#f4f6f7'],
  vermelha: ['#7d1518', '#a3282b', '#f4f6f7'], branca: ['#dfe3e4', '#c6cccf', '#1a1d1f'],
};
// cor de cada camada de cobre, na ordem de cima para baixo; a última é sempre a da face de baixo
const DENTRO = ['#5fd35f', '#ffb43b', '#39d0d0', '#d36bff', '#ff7ab8', '#b0d24a', '#6f9bff', '#ff9a6b', '#8fe0c0', '#e6d24a'];
export const corDaCamada = (i, n) => (i === 0 ? '#ff5a4d' : i === n - 1 ? '#4a9bff' : DENTRO[(i - 1) % DENTRO.length]);
const COBRE = '#e2935a', FR4 = '#4a5530';

// empurra a camada para a frente na profundidade, para não cintilar com a de baixo
const PUXA = (n) => ({ polygonOffset: true, polygonOffsetFactor: -n, polygonOffsetUnits: -n * 4 });

function forma(p) {
  const ler = (r) => { const v = []; for (let i = 0; i < r.length; i += 2) v.push(new T.Vector2(r[i], r[i + 1])); return v; };
  const s = new T.Shape(ler(p[0]));
  for (let i = 1; i < p.length; i++) s.holes.push(new T.Path(ler(p[i])));
  return s;
}

// Todo o cobre de uma camada numa malha só: um desenho por camada, em vez de um por rede. `faixas` diz que trecho dos triângulos é de cada rede.
function malhaDaCamada(itens) {
  let nv = 0; const tris = [], faixas = [];
  for (const k of itens) for (const p of k.polis) { let m = 0; for (const r of p) m += r.length / 2; nv += m; }
  const pos = new Float32Array(nv * 3), nor = new Float32Array(nv * 3); let v = 0, ni = 0;
  for (const k of itens) {
    const ini = ni;
    for (const p of k.polis) {
      const plano = [], furos = []; let m = 0;
      for (const r of p) { if (m) furos.push(m); for (let i = 0; i < r.length; i++) plano.push(r[i]); m += r.length / 2; }
      const t = Earcut.triangulate(plano, furos, 2); for (let i = 0; i < t.length; i++) t[i] += v; tris.push(t); ni += t.length;
      for (let i = 0; i < m; i++) { pos[(v + i) * 3] = plano[i * 2]; pos[(v + i) * 3 + 1] = plano[i * 2 + 1]; nor[(v + i) * 3 + 2] = 1; } v += m;
    }
    if (ni > ini) faixas.push({ rede: k.rede, ini, n: ni - ini });
  }
  const idx = new Uint32Array(ni); let o = 0; for (const t of tris) { idx.set(t, o); o += t.length; }
  const g = new T.BufferGeometry(); g.setAttribute('position', new T.BufferAttribute(pos, 3)); g.setAttribute('normal', new T.BufferAttribute(nor, 3)); g.setIndex(new T.BufferAttribute(idx, 1));
  g.computeBoundingSphere(); g.computeBoundingBox(); return { g, faixas, por: new Map(faixas.map((f) => [f.rede, f])) };
}

export class Palco {
  constructor(tela, aoClicar) {
    this.tela = tela; this.aoClicar = aoClicar;
    this.r = new T.WebGLRenderer({ canvas: tela, antialias: true, alpha: true, preserveDrawingBuffer: false });
    this.r.toneMapping = T.ACESFilmicToneMapping; this.r.toneMappingExposure = 1.05;
    this.cena = new T.Scene();
    this.cena.environment = new T.PMREMGenerator(this.r).fromScene(new RoomEnvironment(), 0.04).texture;
    this.cena.environmentIntensity = 0.42;
    const sol = new T.DirectionalLight('#ffffff', 1.9); sol.position.set(40, -60, 120); this.cena.add(sol);
    const sol2 = new T.DirectionalLight('#ffffff', 1.0); sol2.position.set(-40, 50, -120); this.cena.add(sol2);
    this.cam = new T.PerspectiveCamera(35, 1, 0.5, 5000); this.cam.up.set(0, 0, 1);
    this.ctl = new OrbitControls(this.cam, tela);
    this.ctl.enableDamping = false; this.ctl.addEventListener('change', () => this.pedir());
    // em computador lento, a resolução baixa só enquanto a placa está em movimento
    this.fator = 1; this.ctl.addEventListener('start', () => { this.voo = null; this.mexe = true; this.t0 = 0; clearTimeout(this.volta); });
    this.ctl.addEventListener('end', () => { this.mexe = false; if (this.fator < 1) this.volta = setTimeout(() => { this.fator = 1; this.medir(); }, 180); });
    this.ver = { pecas: true, nomes: true, serigrafia: true, mascara: true, substrato: true, cores: false }; this.cor = 'azul'; this.sep = 0;
    this.grupo = null; this.camadas = []; this.ultimo = {}; this.mg = [0, 0]; this.util = 1;
    let ini = null;
    tela.addEventListener('pointerdown', (e) => { ini = [e.clientX, e.clientY, e.button]; });
    tela.addEventListener('pointerup', (e) => {
      if (ini && ini[2] === 0 && Math.hypot(e.clientX - ini[0], e.clientY - ini[1]) < 5) this.clique(e);
      ini = null;
    });
    new ResizeObserver(() => this.medir()).observe(tela.parentElement);
    this.medir();
  }

  medir() {
    const b = this.tela.parentElement.getBoundingClientRect();
    if (b.width < 2 || b.height < 2) return;
    this.r.setPixelRatio(Math.min(devicePixelRatio, 2) * this.fator); this.r.setSize(b.width, b.height, false);
    this.cam.aspect = b.width / b.height;
    // com painéis por cima, o centro da imagem vai para o meio da faixa que sobra livre
    const [me, md] = this.mg, livre = b.width - me - md;
    // o tamanho da imagem não encolhe até caber na faixa: basta o centro ficar à vista
    this.util = livre > 200 ? Math.max(0.62, livre / b.width) : 1;
    if (livre > 200 && (me || md)) this.cam.setViewOffset(b.width, b.height, (md - me) / 2, 0, b.width, b.height); else this.cam.clearViewOffset();
    this.cam.updateProjectionMatrix();
    // mudar o tamanho apaga a imagem: tem de redesenhar já, senão a tela pisca em preto a cada passo da divisória
    this.pintarQuadro(); this.pedir();
  }
  pedir() { if (!this.quadro) this.quadro = requestAnimationFrame((t) => { this.quadro = 0; this.ritmo(t); this.passo(t); this.pintarQuadro(); }); }
  ritmo(t) {
    if (!this.mexe) return; const d = t - (this.t0 || t); this.t0 = t; if (!d || d > 400) return;
    this.media = (this.media || d) * 0.8 + d * 0.2; this.quadros = (this.quadros || 0) + 1;
    if (this.quadros > 6 && this.media > 45 && this.fator > 0.5) { this.fator = Math.max(0.5, this.fator - 0.2); this.quadros = 0; this.medir(); }
  }
  // largura, em pixels, tapada por painéis à esquerda e à direita da placa
  margens(esq, dir) { if (esq === this.mg[0] && dir === this.mg[1]) return; this.mg = [esq, dir]; this.medir(); }
  gpu() { const g = this.r.getContext(), x = g.getExtension('WEBGL_debug_renderer_info'); return x ? g.getParameter(x.UNMASKED_RENDERER_WEBGL) : 'desconhecida'; }
  pintarQuadro() {
    const ini = performance.now();
    // o plano de corte acompanha a distância: evita cintilar de longe e cortar de perto
    this.cam.near = Math.max(0.1, this.cam.position.distanceTo(this.ctl.target) / 40); this.cam.updateProjectionMatrix();
    // com a placa fechada, a rede acesa fica forte na camada da face voltada para a câmera e fraca nas que estão atrás dela
    if (this.grupo && this.gRealce.children.length && this.sep <= 0.02) {
      const vis = this.camadas.map((k, i) => (k.ver ? i : -1)).filter((i) => i >= 0), frente = this.cam.position.z >= this.grupo.position.z - this.esp / 2 ? vis[0] : vis.at(-1);
      for (const o of this.gRealce.children) if (o.userData.camada !== undefined) o.material.opacity = o.userData.camada === frente ? 0.95 : 0.3;
    }
    this.r.render(this.cena, this.cam);
    // ler um pixel obriga a GPU a terminar o quadro antes de ele ir para a janela (imagem em pedaços no Windows)
    const g = this.r.getContext(); g.readPixels(0, 0, 1, 1, g.RGBA, g.UNSIGNED_BYTE, this.px ??= new Uint8Array(4));
    const ms = Math.min(40, performance.now() - ini);  // um tranco isolado não baixa a resolução
    this.custo = this.custo ? this.custo * 0.8 + ms * 0.2 : ms;
  }
  passo(t) {
    if (!this.voo) return;
    // a câmera contorna a placa pelo lado mais curto; em linha reta ela atravessaria a placa
    const v = this.voo; v.t0 ??= t; const k = Math.min(1, (t - v.t0) / v.ms), s = k * k * (3 - 2 * k), m = (i) => v.o0[i] + v.d[i] * s, c = Math.cos(m(1)) * m(0);
    this.ctl.target.lerpVectors(v.a0, v.a1, s);
    if (k >= 1) this.cam.position.copy(v.p1); else this.cam.position.set(c * Math.cos(m(2)), c * Math.sin(m(2)), Math.sin(m(1)) * m(0)).add(this.ctl.target);
    if (k >= 1) this.voo = null;
    this.ctl.update(); this.pedir();
  }
  irPara(pos, alvo, ja) {
    if (ja || matchMedia('(prefers-reduced-motion: reduce)').matches) { this.voo = null; this.cam.position.copy(pos); this.ctl.target.copy(alvo); this.ctl.update(); this.pedir(); return; }
    // distância, elevação e azimute da câmera em relação ao alvo
    const esf = (p, o) => { const q = p.clone().sub(o), r = q.length(); return [r, Math.asin(q.z / r), Math.atan2(q.y, q.x)]; };
    const o0 = esf(this.cam.position, this.ctl.target), o1 = esf(pos, alvo), d = o1.map((x, i) => x - o0[i]); d[2] = Math.atan2(Math.sin(d[2]), Math.cos(d[2]));
    this.voo = { p1: pos, a0: this.ctl.target.clone(), a1: alvo, o0, d, ms: 450 + 550 * Math.abs(d[2]) / Math.PI }; this.pedir();
  }

  // ---------- montagem ----------
  limpar() {
    if (!this.grupo) return;
    this.grupo.traverse((o) => { o.geometry?.dispose(); for (const m of [o.material].flat()) { m?.map?.dispose(); m?.dispose(); } });
    this.cena.remove(this.grupo); this.grupo = null; this.camadas = [];
  }
  // altura de cada camada: a profundidade real na placa, mais o afastamento pedido
  zDe(i) { return -this.camadas[i].prof - this.sep * i * this.vao; }
  // altura da face de baixo, onde ficam as peças e a serigrafia desse lado
  zBase() { const n = this.camadas.length; return n > 1 ? this.zDe(n - 1) : -this.esp; }
  montar(c, manter) {
    this.limpar(); this.dados = c; this.geos = new Map(); this.pecas = new Map(); this.ultimo = {};
    const g = this.grupo = new T.Group(); g.position.set(-c.centro[0], -c.centro[1], 0); this.cena.add(g);
    const e = this.esp = c.espessura, n = c.camadas.length, maior = Math.max(c.tamanho[0], c.tamanho[1]);
    this.vao = maior * Math.min(0.34, Math.max(0.07, 0.62 / Math.max(1, n - 1)));
    const [mask, trilha, tinta] = PLACA[this.cor];
    this.mMask = new T.MeshPhysicalMaterial({ color: mask, roughness: 0.6, clearcoat: 0.18, clearcoatRoughness: 0.4 });
    this.mFr4 = new T.MeshStandardMaterial({ color: FR4, roughness: 0.85 });
    this.mLado = new T.MeshStandardMaterial({ color: '#b9a66f', roughness: 0.9 });
    this.mTinta = new T.MeshStandardMaterial({ color: tinta, roughness: 0.9, side: T.DoubleSide, ...PUXA(5) });
    this.mOuro = new T.MeshStandardMaterial({ color: '#d9b45a', metalness: 0.9, roughness: 0.32, side: T.DoubleSide, ...PUXA(4) });
    // tudo o que fica sobre uma face anda junto com a camada de cobre daquela face
    this.fTopo = new T.Group(); this.fBase = new T.Group(); g.add(this.fTopo, this.fBase);
    const base = c.base.map(forma), fina = n > 1 ? Math.min(0.2, (c.camadas[n - 1].prof - c.camadas[n - 2].prof) / 3) : 0, por = Map.groupBy(c.cobre, (k) => k.ordem);
    this.camadas = c.camadas.map((k, i) => {
      const G = new T.Group(), { g: geo, faixas, por: idx } = malhaDaCamada(por.get(i) || []);
      const mat = new T.MeshPhysicalMaterial({ color: trilha, roughness: 0.55, metalness: 0, clearcoat: 0.18, clearcoatRoughness: 0.4, side: T.DoubleSide, ...PUXA(1) });
      const cobre = new T.Mesh(geo, mat); cobre.position.z = i === n - 1 && n > 1 ? -0.02 : 0.02; cobre.userData.camada = i; G.add(cobre);
      // a folha isolante de cada camada: empilhadas, refazem a placa inteira
      const alt = n === 1 ? e : i === n - 1 ? fina : c.camadas[i + 1].prof - k.prof - (i === n - 2 ? fina : 0);
      const folha = new T.Mesh(new T.ExtrudeGeometry(base, { depth: Math.max(alt, 0.01), bevelEnabled: false }), [this.mFr4, this.mLado]);
      folha.position.z = i === n - 1 && n > 1 ? 0 : -Math.max(alt, 0.01); folha.userData.folha = i; G.add(folha); g.add(G);
      return { nome: k.nome, prof: k.prof, G, cobre, mat, folha, faixas, idx, ver: true, cor: corDaCamada(i, n) };
    });
    for (const k of c.pads) { const m = new T.Mesh(new T.ShapeGeometry(k.polis.map(forma)), this.mOuro); m.position.z = k.face === 'topo' ? 0.05 : -e - 0.05; (k.face === 'topo' ? this.fTopo : this.fBase).add(m); }
    if (c.furos.length) {
      const mat = new T.MeshBasicMaterial({ color: '#06090b', side: T.DoubleSide, ...PUXA(6) }), M = new T.Matrix4();
      for (const s of [0, 1]) { const f = new T.InstancedMesh(new T.CircleGeometry(0.5, 16), mat, c.furos.length); c.furos.forEach(([x, y, d], i) => { M.makeScale(d, d, 1); M.setPosition(x, y, s ? -e - 0.06 : 0.06); f.setMatrixAt(i, M); }); (s ? this.fBase : this.fTopo).add(f); }
    }
    this.gTinta = [new T.Group(), new T.Group()]; this.fTopo.add(this.gTinta[0]); this.fBase.add(this.gTinta[1]);
    this.tintaDe(c);
    for (const k of c.tinta || []) if (k.polis.length) { const m = new T.Mesh(new T.ShapeGeometry(k.polis.map(forma)), this.mTinta); m.position.z = k.face === 'topo' ? 0.07 : -e - 0.07; this.gTinta[k.face === 'topo' ? 0 : 1].add(m); }
    this.gPecas = [new T.Group(), new T.Group()]; this.gNomes = [new T.Group(), new T.Group()]; this.fTopo.add(this.gPecas[0], this.gNomes[0]); this.fBase.add(this.gPecas[1], this.gNomes[1]);
    this.gRealce = new T.Group(); g.add(this.gRealce);
    this.mats = {
      preto: new T.MeshStandardMaterial({ color: '#1d2023', roughness: 0.65 }), metal: new T.MeshStandardMaterial({ color: '#d5d9db', metalness: 0.9, roughness: 0.3 }),
      capa: new T.MeshStandardMaterial({ color: '#b08a5a', roughness: 0.6 }), res: new T.MeshStandardMaterial({ color: '#202326', roughness: 0.5 }),
      branco: new T.MeshStandardMaterial({ color: '#eceae2', roughness: 0.6 }), verde: new T.MeshStandardMaterial({ color: '#2f7d4a', roughness: 0.6 }),
      led: new T.MeshPhysicalMaterial({ color: '#f5ecc6', roughness: 0.25, transmission: 0, clearcoat: 1 }), azul: new T.MeshStandardMaterial({ color: '#2458a8', roughness: 0.5 }),
    };
    for (const p of c.pecas) this.gPecas[p.lado === 'base' ? 1 : 0].add(this.peca(p));
    this.arrumar(); if (!manter) this.vista('3d', true);
  }
  tintaDe(c) {
    for (const lado of ['topo', 'base']) {
      const v = [], ix = [];
      for (const [l, w, p] of c.serigrafia) {
        if (l !== lado) continue;
        for (let i = 0; i + 3 < p.length; i += 2) {
          const [x0, y0, x1, y1] = [p[i], p[i + 1], p[i + 2], p[i + 3]], n = Math.hypot(x1 - x0, y1 - y0); if (!n) continue;
          const ux = (x1 - x0) / n * w / 2, uy = (y1 - y0) / n * w / 2, b = v.length / 3;
          v.push(x0 - ux - uy, y0 - uy + ux, 0, x0 - ux + uy, y0 - uy - ux, 0, x1 + ux + uy, y1 + uy - ux, 0, x1 + ux - uy, y1 + uy + ux, 0);
          ix.push(b, b + 1, b + 2, b, b + 2, b + 3);
        }
      }
      if (!v.length) continue;
      const q = new T.BufferGeometry(); q.setAttribute('position', new T.Float32BufferAttribute(v, 3)); q.setIndex(ix); q.computeVertexNormals();
      const m = new T.Mesh(q, this.mTinta); m.position.z = lado === 'topo' ? 0.07 : -this.esp - 0.07; this.gTinta[lado === 'topo' ? 0 : 1].add(m);
    }
  }

  // ---------- camadas ----------
  // Põe cada camada na sua altura e decide a aparência: placa pronta, cobre nu ou uma cor por camada.
  arrumar() {
    if (!this.grupo) return; const n = this.camadas.length, [mask, trilha, tinta] = PLACA[this.cor], v = this.ver;
    this.mMask.color.set(mask); this.mTinta.color.set(tinta);
    this.camadas.forEach((k, i) => {
      const fora = i === 0 || i === n - 1, coberto = fora && v.mascara && !v.cores;
      k.G.position.z = this.zDe(i); k.G.visible = k.ver; k.folha.visible = v.substrato;
      k.folha.material = [fora && v.mascara ? this.mMask : this.mFr4, this.mLado];
      k.mat.color.set(v.cores ? k.cor : coberto ? trilha : COBRE); k.mat.metalness = v.cores || coberto ? 0 : 0.5; k.mat.roughness = v.cores ? 0.7 : coberto ? 0.55 : 0.42; k.mat.clearcoat = coberto ? 0.18 : 0;
    });
    this.fTopo.position.z = 0; this.fBase.position.z = this.zBase() + this.esp;
    this.fTopo.visible = this.camadas[0]?.ver ?? true; this.fBase.visible = n > 1 ? this.camadas[n - 1].ver : this.fTopo.visible;
    for (const s of [0, 1]) { this.gPecas[s].visible = v.pecas; this.gNomes[s].visible = v.pecas && v.nomes; this.gTinta[s].visible = v.serigrafia; }
    // a pilha aberta fica centrada no ponto em torno do qual a câmera gira
    this.grupo.position.z = this.sep * Math.max(0, n - 1) * this.vao / 2;
    this.realcar(this.ultimo);
  }
  separar(k) { this.sep = Math.min(1, Math.max(0, k)); this.arrumar(); }
  mostrarCamada(i, liga) { const k = this.camadas[i]; if (!k) return; k.ver = liga; this.arrumar(); }
  soCamada(i) { const so = this.camadas.every((k, j) => k.ver === (j === i)); this.camadas.forEach((k, j) => { k.ver = so || j === i; }); this.arrumar(); }
  opcao(nome, liga) { this.ver[nome] = liga; this.arrumar(); }
  pintar(cor) { if (!PLACA[cor]) return; this.cor = cor; this.arrumar(); }

  peca(p) {
    const G = new T.Group(), M = this.mats, { w, d, h } = p;
    const caixa = (a, b, c, m, x = 0, y = 0, z = c / 2) => { const o = new T.Mesh(new T.BoxGeometry(a, b, c), m); o.position.set(x, y, z); G.add(o); return o; };
    const cil = (r, c, m, x = 0, y = 0, z = c / 2) => { const o = new T.Mesh(new T.CylinderGeometry(r, r, c, 32), m); o.rotation.x = Math.PI / 2; o.position.set(x, y, z); G.add(o); return o; };
    const ang = p.rot * Math.PI / 180, ca = Math.cos(-ang), sa = Math.sin(-ang);
    const loc = p.pads.map(([x, y]) => { const a = x - p.x, b = y - p.y; return [a * ca - b * sa, a * sa + b * ca]; });
    if (p.forma === 'chip' || p.forma === 'led') {
      const t = w * 0.17;
      for (const s of [-1, 1]) caixa(t, d, h, M.metal, s * (w - t) / 2);
      if (p.forma === 'led') { caixa(w - 2 * t, d * 0.98, h * 0.4, M.branco); caixa(w - 2.4 * t, d * 0.8, h * 0.6, this.corLed(p.valor), 0, 0, h * 0.7); }
      else caixa(w - 2 * t, d * 0.99, h * 0.98, p.tipo === 'resistor' ? M.res : p.tipo === 'fusivel' ? M.verde : p.tipo === 'indutor' ? M.preto : M.capa);
    } else if (p.forma === 'ci') {
      caixa(w, d, h, M.preto, 0, 0, h / 2 + 0.08);
      for (const [x, y] of loc) {
        const fx = Math.max(-w / 2, Math.min(w / 2, x)), fy = Math.max(-d / 2, Math.min(d / 2, y)), n = Math.hypot(x - fx, y - fy); if (n < 0.1) continue;
        const hor = Math.abs(x - fx) > Math.abs(y - fy), esp = Math.min(0.4, this.passoDe(loc) * 0.45), s = hor ? Math.sign(x - fx) : Math.sign(y - fy);
        const pe = caixa(hor ? n * 0.7 : esp, hor ? esp : n * 0.7, 0.14, M.metal, hor ? x + s * n * 0.1 : x, hor ? y : y + s * n * 0.1, 0.12);
        const br = caixa(hor ? 0.14 : esp, hor ? esp : 0.14, h * 0.5, M.metal, hor ? fx + s * n * 0.55 : x, hor ? y : fy + s * n * 0.55, h * 0.3); void pe; void br;
        caixa(hor ? n * 0.6 : esp, hor ? esp : n * 0.6, 0.12, M.metal, hor ? fx + s * n * 0.28 : x, hor ? y : fy + s * n * 0.28, h * 0.55);
      }
      const l1 = loc[p.pads.findIndex((q) => q[2] === '1')];
      if (l1) { const o = new T.Mesh(new T.CircleGeometry(Math.min(w, d) * 0.06, 20), this.mTintaFraca ??= new T.MeshBasicMaterial({ color: '#8b9399' })); o.position.set(Math.sign(l1[0]) * w * 0.36 || -w * .36, Math.sign(l1[1]) * d * 0.38 || d * .38, h + 0.09); G.add(o); }
    } else if (p.forma === 'cristal') { caixa(w, d, h * 0.45, M.branco); caixa(w * 0.94, d * 0.92, h * 0.55, M.metal, 0, 0, h * 0.72); }
    else if (p.forma === 'usb') { caixa(w, d, h, M.metal); caixa(w * 0.88, 0.3, h * 0.6, M.preto, 0, -d / 2, h / 2); }
    else if (p.forma === 'pinos') { caixa(w, d, h, M.preto); for (const [x, y] of loc) caixa(0.64, 0.64, 11.5, M.metal, x, y, 2.9); }
    else if (p.forma === 'borne') { caixa(w, d, h, M.verde); for (const [x] of loc) { caixa(3.6, d * 0.35, h * 0.62, M.preto, x, -d / 2 + d * 0.16, h * 0.5); } for (const [x, y] of loc) caixa(1, 1, 4, M.metal, x, y, -1.8); }
    else if (p.forma === 'botao') { caixa(w, d, h * 0.6, M.metal); cil(w * 0.27, h * 0.45, M.preto, 0, 0, h * 0.8); }
    else if (p.forma === 'dip') { caixa(w, d, h, M.azul); caixa(w * 0.42, d * 0.4, 0.2, M.preto, 0, 0, h + 0.02); caixa(w * 0.18, d * 0.36, 0.7, M.branco, -w * 0.1, 0, h + 0.3); }
    else if (p.forma === 'cilindro') cil(w / 2, h, M.metal);
    else caixa(w, d, h, M.preto);
    const env = new T.Group(); env.add(G); env.position.set(p.x, p.y, 0); G.rotation.z = ang;
    if (p.lado === 'base') { env.rotation.x = Math.PI; env.position.z = -this.esp; G.rotation.z = -ang; }
    this.juntar(G);
    env.userData.ref = p.ref; G.traverse((o) => { o.userData.ref = p.ref; }); this.pecas.set(p.ref, { env, p });
    this.nome(p); return env;
  }
  corLed(v) {
    const c = [[/AZUL|BLUE/i, '#4a86ff'], [/VERD|GREEN/i, '#3fd06a'], [/VERM|RED/i, '#ff4a3d'], [/AMAR|YELL/i, '#ffd02e'], [/LARA|ORAN/i, '#ff8a24'], [/BRAN|WHITE/i, '#ffffff']].find((x) => x[0].test(v));
    if (!c) return this.mats.led; return this.mats[c[1]] ??= new T.MeshPhysicalMaterial({ color: c[1], roughness: 0.25, clearcoat: 1, emissive: c[1], emissiveIntensity: 0.25 });
  }
  // ---------- peças de verdade ----------
  corReal([r, g, b]) {
    // metal cinza e dourado do KiCad viram metal de verdade; o resto é plástico
    const M = Math.max(r, g, b), m = Math.min(r, g, b), ouro = r > 195 && r - b > 55 && g > b + 25 && r - g < 60 && g < 215, metal = ouro || (M <= 224 && m >= 150 && M - m <= 22), k = `m${r},${g},${b}`;
    return this.mats[k] ??= new T.MeshStandardMaterial({ color: new T.Color().setRGB(r / 255, g / 255, b / 255, T.SRGBColorSpace), metalness: metal ? 0.85 : 0, roughness: metal ? 0.34 : 0.55, side: T.DoubleSide });
  }
  usarPecas(usos, novos) {
    const mexeu = new Set();
    for (const [id, b] of novos) {
      let q; try { q = deBin(b); } catch { continue; }
      this.geos.set(id, { min: q.min, tam: q.tam, malhas: q.grupos.map((g) => { const o = new T.BufferGeometry(); o.setAttribute('position', new T.BufferAttribute(g.pos, 3)); o.setAttribute('normal', new T.BufferAttribute(g.nor, 3, true)); o.setIndex(new T.BufferAttribute(g.idx, 1)); return [o, this.corReal(g.cor), g.cor]; }) }); mexeu.add(id);
    }
    const G = Math.PI / 180;
    for (const u of usos) {
      if (!u.modelos.some((m) => mexeu.has(m.id))) continue;
      const conj = new T.Group(), cx = new T.Box3(), eu = this.pecas.get(u.ref)?.p, led = eu?.tipo === 'led' && this.corLed(eu.valor);   // no KiCad todo LED é branco
      for (const m of u.modelos) {
        const g = this.geos.get(m.id); if (!g) continue;
        // mesma ordem do KiCad: escala, giro em X, Y e Z (no sentido contrário) e deslocamento
        const M = new T.Matrix4().makeTranslation(...m.d).multiply(new T.Matrix4().makeRotationZ(-m.g[2] * G)).multiply(new T.Matrix4().makeRotationY(-m.g[1] * G)).multiply(new T.Matrix4().makeRotationX(-m.g[0] * G)).multiply(new T.Matrix4().makeScale(...m.e));
        for (const [o, mat, cor] of g.malhas) { const x = new T.Mesh(o, led && Math.min(...cor) > 195 ? led : mat); x.matrixAutoUpdate = false; x.matrix.copy(M); x.userData.ref = u.ref; conj.add(x); }
        cx.union(new T.Box3(new T.Vector3(...g.min), new T.Vector3(...g.min).add(new T.Vector3(...g.tam))).applyMatrix4(M));
      }
      const env = new T.Group(); env.add(conj); env.position.set(u.x, u.y, u.lado === 'base' ? -this.esp : 0); conj.rotation.z = u.rot * G;
      if (u.lado === 'base') { env.rotation.x = Math.PI; conj.rotation.z = -u.rot * G; }
      env.userData.ref = u.ref;
      const velho = this.pecas.get(u.ref), a = u.rot * G, s = u.lado === 'base' ? -1 : 1, mx = (cx.min.x + cx.max.x) / 2, my = s * (cx.min.y + cx.max.y) / 2;
      const onde = this.gPecas[u.lado === 'base' ? 1 : 0]; if (velho) { velho.env.parent?.remove(velho.env); if (!velho.real) velho.env.traverse((o) => o.geometry?.dispose()); }
      const p = { ...(velho?.p || { ref: u.ref, tipo: 'mecanica', lado: u.lado }), rot: u.rot, w: cx.max.x - cx.min.x, d: cx.max.y - cx.min.y, h: Math.max(cx.max.z, 0.2), x: u.x + mx * Math.cos(a) - my * Math.sin(a), y: u.y + mx * Math.sin(a) + my * Math.cos(a) };
      onde.add(env); this.pecas.set(u.ref, { env, p, real: true });
      const nome = this.gNomes[u.lado === 'base' ? 1 : 0].children.find((n) => n.userData.ref === u.ref); if (nome) nome.position.set(p.x, p.y, s > 0 ? p.h + 0.4 : -this.esp - p.h - 0.4);
    }
    this.realcar(this.ultimo);
  }
  semModelo() { return [...this.pecas.values()].filter((x) => !x.real).length; }
  // junta as caixinhas do mesmo material: placa grande tem milhares de terminais
  juntar(G) {
    const por = new Map(); for (const o of [...G.children]) { o.updateMatrix(); const g = o.geometry.applyMatrix4(o.matrix); if (!por.has(o.material)) por.set(o.material, []); por.get(o.material).push(g); G.remove(o); }
    for (const [m, l] of por) { const g = l.length > 1 ? mergeGeometries(l) : l[0]; G.add(new T.Mesh(g, m)); if (l.length > 1) l.forEach((x) => x.dispose()); }
  }
  passoDe(l) { let m = 9; for (let i = 0; i < Math.min(l.length, 60); i++) for (let j = 0; j < i; j++) { const q = Math.hypot(l[i][0] - l[j][0], l[i][1] - l[j][1]); if (q > 0.05 && q < m) m = q; } return m; }
  texto(t, cor, fundo, larg) {
    const c = document.createElement('canvas'), x = c.getContext('2d'), f = '800 44px Inter'; x.font = f;
    const w = Math.max(larg || 0, x.measureText(t).width + 30); c.width = Math.ceil(w); c.height = 64; x.font = f; x.textAlign = 'center'; x.textBaseline = 'middle';
    if (fundo) { x.fillStyle = fundo; x.beginPath(); x.roundRect(2, 2, c.width - 4, 60, 30); x.fill(); x.lineWidth = 4; x.strokeStyle = '#111416'; x.stroke(); }
    else { x.lineWidth = 11; x.lineJoin = 'round'; x.strokeStyle = '#0d1012'; x.strokeText(t, c.width / 2, 34); }
    x.fillStyle = cor; x.fillText(t, c.width / 2, 34);
    const tx = new T.CanvasTexture(c); tx.colorSpace = T.SRGBColorSpace; return [tx, c.width / 64];
  }
  placaDe(t, cor, fundo, alt) {
    const [map, r] = this.texto(t, cor, fundo), s = new T.Sprite(new T.SpriteMaterial({ map, depthTest: false, sizeAttenuation: false, toneMapped: false }));
    s.scale.set(alt * r, alt, 1); return s;
  }
  nome(p) {
    // placa cheia: só o nome do que ajuda a se localizar
    if (['resistor', 'capacitor', 'led'].includes(p.tipo) || this.dados.pecas.length > 200 && !['micro', 'ci', 'can', 'conector', 'regulador', 'chaveado', 'cristal'].includes(p.tipo)) return;
    if (p.liga === false) return;
    const s = this.placaDe(p.ref, '#ffffff', null, 0.021); s.position.set(p.x, p.y, p.lado === 'topo' ? p.h + 0.4 : -this.esp - p.h - 0.4); s.renderOrder = 5; s.userData.lado = p.lado; s.userData.ref = p.ref; this.gNomes[p.lado === 'base' ? 1 : 0].add(s);
  }
  // ---------- câmera ----------
  alturaDa(lado) { return (lado === 'base' ? this.zBase() : 0) + (this.grupo?.position.z || 0); }
  vista(v, ja) {
    const [w, h] = this.dados.tamanho, asp = this.cam.aspect * this.util, tg = Math.tan(this.cam.fov * Math.PI / 360), alto = this.sep * Math.max(0, this.camadas.length - 1) * this.vao;
    const D = Math.max(h / 2 / tg, w / 2 / tg / asp, alto * 0.55 / tg) * (v === '3d' ? 1.3 : 1.15) + (v === '3d' ? 0 : alto / 2), o = new T.Vector3(0, 0, -this.esp / 2);
    this.irPara(v === 'cima' ? new T.Vector3(0, -0.01, D) : v === 'baixo' ? new T.Vector3(0, -0.01, -D) : new T.Vector3(-D * 0.28, -D * 0.72, D * 0.74), o, ja);
  }
  focar(x, y, lado, raio = 9, ja) {
    const c = this.dados.centro, a = new T.Vector3(x - c[0], y - c[1], this.alturaDa(lado)), s = lado === 'base' ? -1 : 1;
    const D = raio / Math.tan(this.cam.fov * Math.PI / 360) / Math.min(1, this.cam.aspect * this.util) * 1.25;
    this.irPara(a.clone().add(new T.Vector3(-D * 0.12, -D * 0.5, s * D * 0.86)), a, ja);
  }
  caixaDaRede(rede) {
    const b = new T.Box3(), v = new T.Vector3(); let melhor = [0, 0];
    this.camadas.forEach((k, i) => {
      const f = k.idx.get(rede); if (!f) return; const P = k.cobre.geometry.attributes.position.array, I = k.cobre.geometry.index.array;
      for (let j = f.ini; j < f.ini + f.n; j++) { v.set(P[I[j] * 3], P[I[j] * 3 + 1], 0); b.expandByPoint(v); } if (k.ver && f.n > melhor[0]) melhor = [f.n, i];
    });
    return b.isEmpty() ? null : { b, camada: melhor[1] };
  }
  // Leva a câmera até a rede só quando ela não está inteira na tela.
  mostrarRede(rede) {
    if (!this.grupo) return; const r = this.caixaDaRede(rede); if (!r) return; const { b } = r, t = new T.Vector3(), c = new T.Vector3(), q = new T.Vector3(), o = this.dados.centro; b.getSize(t); b.getCenter(c);
    const n = this.camadas.length, lado = n > 1 && r.camada === n - 1 ? 'base' : 'topo', z = this.alturaDa(lado); this.cam.updateMatrixWorld();
    const visto = (this.cam.position.z >= z ? 'topo' : 'base') === lado && [[b.min.x, b.min.y], [b.max.x, b.min.y], [b.min.x, b.max.y], [b.max.x, b.max.y]].every(([x, y]) => { q.set(x - o[0], y - o[1], z).project(this.cam); return Math.abs(q.x) < .97 * this.util && Math.abs(q.y) < .97; });
    // rede espalhada pela placa inteira (GND, alimentação): a câmera fica onde está
    const raio = Math.hypot(t.x, t.y) * .62; if (!visto && raio < 0.42 * Math.max(...this.dados.tamanho)) this.focar(c.x, c.y, lado, Math.max(7, raio));
  }

  // ---------- clique ----------
  clique(e) {
    if (!this.grupo) return;
    const b = this.tela.getBoundingClientRect(), v = new T.Vector2((e.clientX - b.left) / b.width * 2 - 1, 1 - (e.clientY - b.top) / b.height * 2), ray = new T.Raycaster(); ray.setFromCamera(v, this.cam);
    const alvo = []; this.camadas.forEach((k, i) => { if (!k.ver) return; alvo.push(k.cobre); if (this.ver.substrato) alvo.push(k.folha); });
    if (this.ver.pecas) for (const s of [0, 1]) if (this.gPecas[s].parent.visible) alvo.push(...this.gPecas[s].children);
    // vale só o que está na frente: peça, cobre ou a folha isolante, que tapa o que há atrás dela
    const x = ray.intersectObjects(alvo, true)[0]; if (!x) return this.aoClicar({});
    if (x.object.userData.ref) return this.aoClicar({ peca: x.object.userData.ref });
    const i = x.object.userData.camada; if (i === undefined) return this.aoClicar({});
    const k = this.camadas[i], j = x.faceIndex * 3, f = k.faixas; let a = 0, z = f.length - 1;
    while (a < z) { const m = (a + z + 1) >> 1; if (f[m].ini <= j) a = m; else z = m - 1; }
    const p = this.grupo.worldToLocal(x.point.clone());
    this.aoClicar(f[a]?.rede ? { rede: f[a].rede, camada: k.nome, x: +p.x.toFixed(3), y: +p.y.toFixed(3) } : {});
  }

  // ---------- realce ----------
  // `pino` = [x, y, lado] marca um ponto da placa com um anel.
  realcar({ redes = [], pecas = [], pino = null } = {}) {
    this.ultimo = { redes, pecas, pino }; if (!this.grupo) return;
    for (const o of [...this.gRealce.children]) { o.geometry.dispose(); o.material.dispose(); this.gRealce.remove(o); }
    const foco = redes.length || pecas.length, aberto = this.sep > 0.02, n = this.camadas.length;
    for (const { env, p } of this.pecas.values()) {
      const some = foco && !pecas.includes(p.ref);
      env.traverse((o) => { if (o.isMesh) { o.userData.orig ??= o.material; o.material = some ? (this.mFantasma ??= new T.MeshStandardMaterial({ color: '#9fb0ba', transparent: true, opacity: 0.13, depthWrite: false })) : o.userData.orig; } });
      if (pecas.includes(p.ref)) {
        const m = new T.LineSegments(new T.EdgesGeometry(new T.BoxGeometry(p.w + 0.5, p.d + 0.5, p.h + 0.3)), new T.LineBasicMaterial({ color: '#ffe14d', depthTest: false })); m.renderOrder = 7;
        m.position.set(p.x, p.y, p.lado === 'base' ? this.zBase() - p.h / 2 - 0.1 : p.h / 2 + 0.1); m.rotation.z = p.rot * Math.PI / 180; m.visible = this.ver.pecas && (p.lado === 'base' ? this.fBase : this.fTopo).visible; this.gRealce.add(m);
      }
    }
    // a rede acende em cada camada com a cor da camada; com a placa fechada, as de dentro aparecem através da placa
    this.camadas.forEach((k, i) => {
      if (!k.ver) return;
      for (const r of redes) {
        const f = k.idx.get(r); if (!f) continue; const P = k.cobre.geometry.attributes.position.array, I = k.cobre.geometry.index.array, v = new Float32Array(f.n * 3), geo = new T.BufferGeometry();
        for (let j = 0; j < f.n; j++) { const a = I[f.ini + j] * 3; v[j * 3] = P[a]; v[j * 3 + 1] = P[a + 1]; }
        geo.setAttribute('position', new T.BufferAttribute(v, 3));
        const o = new T.Mesh(geo, new T.MeshBasicMaterial({ color: k.cor, side: T.DoubleSide, toneMapped: false, transparent: true, opacity: 0.95, depthTest: aberto, depthWrite: false, ...PUXA(3) }));
        o.position.z = this.zDe(i) + k.cobre.position.z * 2; o.renderOrder = aberto ? 2 : 3 + n - i; o.userData.camada = i; this.gRealce.add(o);
      }
    });
    // as vias da rede, de cima a baixo: mostram por onde ela troca de camada
    const vias = redes.length && n > 1 ? this.dados.furos.filter((f) => redes.includes(f[3])) : [];
    if (vias.length) {
      const z0 = this.zDe(0), z1 = this.zDe(n - 1), alt = z0 - z1, M = new T.Matrix4(), R = new T.Matrix4().makeRotationX(Math.PI / 2);
      const m = new T.InstancedMesh(new T.CylinderGeometry(0.5, 0.5, 1, 14, 1, true), new T.MeshBasicMaterial({ color: '#fff3a8', toneMapped: false, transparent: true, opacity: aberto ? 0.9 : 0.55, depthTest: aberto, depthWrite: false, side: T.DoubleSide }), vias.length);
      vias.forEach(([x, y, d], i) => { M.makeScale(Math.max(d, 0.25), Math.max(d, 0.25), alt).multiply(R); M.setPosition(x, y, (z0 + z1) / 2); m.setMatrixAt(i, M); }); m.renderOrder = 4; this.gRealce.add(m);
    }
    if (pino) {
      const z = pino[2] === 'base' ? this.zBase() - 0.12 : 0.12, a = new T.Mesh(new T.RingGeometry(0.55, 0.85, 28), new T.MeshBasicMaterial({ color: '#ffffff', side: T.DoubleSide, toneMapped: false, depthTest: false, transparent: true }));
      a.position.set(pino[0], pino[1], z); a.renderOrder = 9; this.gRealce.add(a);
    }
    this.pedir();
  }
}
