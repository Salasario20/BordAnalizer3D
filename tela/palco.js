// Placa em 3D, camada por camada. Recebe a cena pronta do programa, já em triângulos; aqui só se desenha, separa as camadas e descobre onde foi o clique.
import * as T from 'three';
import { OrbitControls } from 'three/examples/jsm/controls/OrbitControls.js';
import { RoomEnvironment } from 'three/examples/jsm/environments/RoomEnvironment.js';
import { deBin } from './malha.js';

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

// Malha plana que o programa já mandou em triângulos. Posições e índices são vistas do próprio arquivo recebido, sem cópia.
function plana(c, d) {
  const g = new T.BufferGeometry(), nor = new Int8Array(d.pos[1]); for (let i = 2; i < nor.length; i += 3) nor[i] = 127;
  g.setAttribute('position', new T.BufferAttribute(new Float32Array(c.buf, c.ini + d.pos[0], d.pos[1]), 3)); g.setAttribute('normal', new T.BufferAttribute(nor, 3, true));
  g.setIndex(new T.BufferAttribute(new Uint32Array(c.buf, c.ini + d.idx[0], d.idx[1]), 1)); g.computeBoundingSphere(); g.computeBoundingBox(); return g;
}

// Todas as cópias de uma forma com o mesmo material saem numa chamada de desenho só, por mais componentes que a placa tenha.
// Cada lote tem dois desenhos: as cópias normais e as apagadas, que ficam assim enquanto outra coisa está selecionada.
class Lote {
  constructor(geo, mat, pai) { this.geo = geo; this.mat = mat; this.pai = pai; this.itens = []; this.A = this.B = null; }
  malha(k, n, fantasma) {
    let o = this[k];
    if (!o || o.instanceMatrix.count < n) {
      if (o) { this.pai.remove(o); o.dispose(); }
      o = this[k] = new T.InstancedMesh(this.geo, k === 'A' ? this.mat : fantasma, Math.max(4, Math.ceil(n * 1.4))); o.frustumCulled = false; o.userData.refs = []; this.pai.add(o);
    }
    return o;
  }
  // `vivo` diz se o item ainda vale; `acesas` é nulo (tudo normal) ou o conjunto das referências que continuam normais
  acertar(vivo, acesas, fantasma) {
    this.itens = this.itens.filter(vivo); const n = this.itens.length, A = this.malha('A', n, fantasma), B = acesas ? this.malha('B', n, fantasma) : this.B; let a = 0, b = 0;
    for (const it of this.itens) { if (!acesas || acesas.has(it.ref)) { A.setMatrixAt(a, it.m); A.userData.refs[a++] = it.ref; } else { B.setMatrixAt(b, it.m); B.userData.refs[b++] = it.ref; } }
    for (const [o, k] of [[A, a], [B, b]]) if (o) { o.count = k; o.visible = k > 0; o.instanceMatrix.needsUpdate = true; o.boundingSphere = o.boundingBox = null; }
  }
}

// Os nomes dos componentes de um lado da placa: uma imagem só com todos os textos e uma chamada de desenho. O tamanho na tela não muda com a distância.
const NOMES_V = `attribute vec3 centro; attribute vec4 uvr; attribute vec2 tam; varying vec2 vUv;
void main() { vec4 mv = modelViewMatrix * vec4(centro, 1.0); mv.xy += position.xy * tam * (-mv.z); vUv = mix(uvr.xy, uvr.zw, uv); gl_Position = projectionMatrix * mv; }`;
const NOMES_F = `uniform sampler2D mapa; varying vec2 vUv;
void main() { vec4 c = texture2D(mapa, vUv); if (c.a < 0.02) discard; gl_FragColor = c;
#include <colorspace_fragment>
}`;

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
    this.acertarLotes();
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
    this.grupo.traverse((o) => { o.geometry?.dispose(); if (o.isInstancedMesh) o.dispose(); for (const m of [o.material].flat()) { m?.map?.dispose(); m?.dispose(); } });
    for (const g of this.geos?.values() || []) for (const [, x] of [...g.malhas, ...(g.led || [])]) x.dispose();
    for (const f of Object.values(this.formas || {})) f.dispose(); this.lotes = new Map(); this.deLed = null;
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
    const fina = n > 1 ? Math.min(0.2, (c.camadas[n - 1].prof - c.camadas[n - 2].prof) / 3) : 0;
    // a folha isolante tem 1 mm de altura e é esticada em cada camada: a mesma malha serve para todas
    const gFolha = new T.BufferGeometry(), fb = c.base;
    gFolha.setAttribute('position', new T.BufferAttribute(new Float32Array(c.buf, c.ini + fb.pos[0], fb.pos[1]), 3)); gFolha.setAttribute('normal', new T.BufferAttribute(new Float32Array(c.buf, c.ini + fb.nor[0], fb.nor[1]), 3));
    gFolha.setIndex(new T.BufferAttribute(new Uint32Array(c.buf, c.ini + fb.idx[0], fb.idx[1]), 1)); gFolha.addGroup(0, fb.faces, 0); gFolha.addGroup(fb.faces, fb.idx[1] - fb.faces, 1); gFolha.computeBoundingSphere(); gFolha.computeBoundingBox();
    this.camadas = c.camadas.map((k, i) => {
      const G = new T.Group(), d = c.cobre[i], geo = plana(c, d), faixas = d.faixas.map(([rede, ini, n]) => ({ rede, ini, n })), idx = new Map(faixas.map((f) => [f.rede, f]));
      const mat = new T.MeshPhysicalMaterial({ color: trilha, roughness: 0.55, metalness: 0, clearcoat: 0.18, clearcoatRoughness: 0.4, side: T.DoubleSide, ...PUXA(1) });
      const cobre = new T.Mesh(geo, mat); cobre.position.z = i === n - 1 && n > 1 ? -0.02 : 0.02; cobre.userData.camada = i; G.add(cobre);
      // a folha isolante de cada camada: empilhadas, refazem a placa inteira
      const alt = Math.max(n === 1 ? e : i === n - 1 ? fina : c.camadas[i + 1].prof - k.prof - (i === n - 2 ? fina : 0), 0.01);
      const folha = new T.Mesh(gFolha, [this.mFr4, this.mLado]); folha.scale.z = alt;
      folha.position.z = i === n - 1 && n > 1 ? 0 : -alt; folha.userData.folha = i; G.add(folha); g.add(G);
      return { nome: k.nome, prof: k.prof, G, cobre, mat, folha, faixas, idx, ver: true, cor: corDaCamada(i, n) };
    });
    for (const k of c.pads) if (k.idx[1]) { const m = new T.Mesh(plana(c, k), this.mOuro); m.position.z = k.face === 'topo' ? 0.05 : -e - 0.05; (k.face === 'topo' ? this.fTopo : this.fBase).add(m); }
    if (c.furos.length) {
      const mat = new T.MeshBasicMaterial({ color: '#06090b', side: T.DoubleSide, ...PUXA(6) }), M = new T.Matrix4();
      for (const s of [0, 1]) { const f = new T.InstancedMesh(new T.CircleGeometry(0.5, 16), mat, c.furos.length); c.furos.forEach(([x, y, d], i) => { M.makeScale(d, d, 1); M.setPosition(x, y, s ? -e - 0.06 : 0.06); f.setMatrixAt(i, M); }); (s ? this.fBase : this.fTopo).add(f); }
    }
    // a serigrafia de cada face (traços e áreas cheias) chega numa malha só
    this.gTinta = [new T.Group(), new T.Group()]; this.fTopo.add(this.gTinta[0]); this.fBase.add(this.gTinta[1]);
    for (const k of c.tinta) if (k.idx[1]) { const m = new T.Mesh(plana(c, k), this.mTinta); m.position.z = k.face === 'topo' ? 0.07 : -e - 0.07; this.gTinta[k.face === 'topo' ? 0 : 1].add(m); }
    this.gPecas = [new T.Group(), new T.Group()]; this.gNomes = [new T.Group(), new T.Group()]; this.fTopo.add(this.gPecas[0], this.gNomes[0]); this.fBase.add(this.gPecas[1], this.gNomes[1]);
    this.gRealce = new T.Group(); g.add(this.gRealce);
    this.mats = {
      preto: new T.MeshStandardMaterial({ color: '#1d2023', roughness: 0.65 }), metal: new T.MeshStandardMaterial({ color: '#d5d9db', metalness: 0.9, roughness: 0.3 }),
      capa: new T.MeshStandardMaterial({ color: '#b08a5a', roughness: 0.6 }), res: new T.MeshStandardMaterial({ color: '#202326', roughness: 0.5 }),
      branco: new T.MeshStandardMaterial({ color: '#eceae2', roughness: 0.6 }), verde: new T.MeshStandardMaterial({ color: '#2f7d4a', roughness: 0.6 }),
      led: new T.MeshPhysicalMaterial({ color: '#f5ecc6', roughness: 0.25, transmission: 0, clearcoat: 1 }), azul: new T.MeshStandardMaterial({ color: '#2458a8', roughness: 0.5 }),
    };
    this.mFantasma = new T.MeshStandardMaterial({ color: '#9fb0ba', transparent: true, opacity: 0.13, depthWrite: false });
    // modelos 3D de verdade: a cor vem em cada vértice, e o material só diz se é plástico ou metal
    this.mPlastico = new T.MeshStandardMaterial({ vertexColors: true, roughness: 0.55, side: T.DoubleSide }); this.mMetal = new T.MeshStandardMaterial({ vertexColors: true, metalness: 0.85, roughness: 0.34, side: T.DoubleSide });
    this.formas = { caixa: new T.BoxGeometry(1, 1, 1), cil: new T.CylinderGeometry(0.5, 0.5, 1, 32).rotateX(Math.PI / 2), disco: new T.CircleGeometry(0.5, 20) };
    this.lotes = new Map(); this.vez = new Map(); this.acesas = null; this.sujo = true; this.rotulos = [];
    for (const p of c.pecas) this.peca(p);
    this.fazerNomes();
    this.arrumar(); if (!manter) this.vista('3d', true);
  }
  // ---------- camadas ----------
  // Põe cada camada na sua altura e decide a aparência: placa pronta, cobre nu ou uma cor por camada.
  arrumar() {
    if (!this.grupo) return; const n = this.camadas.length, [mask, trilha, tinta] = PLACA[this.cor], v = this.ver;
    this.mMask.color.set(mask); this.mTinta.color.set(tinta);
    this.camadas.forEach((k, i) => {
      const fora = i === 0 || i === n - 1, coberto = fora && v.mascara && !v.cores;
      k.G.position.z = this.zDe(i); k.G.visible = k.ver; k.folha.visible = v.substrato;
      // com a placa fechada, o cobre de dentro fica tapado pela folha de cima: não precisa ser desenhado
      k.cobre.visible = !(i > 0 && i < n - 1 && this.sep <= 0.02 && v.substrato && this.camadas[i - 1].ver);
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

  // ---------- peças ----------
  // Onde o componente fica na face dele: posição, giro e, na face de baixo, virado.
  lugar(x, y, graus, lado) {
    const a = graus * Math.PI / 180, M = new T.Matrix4();
    return lado === 'base' ? M.makeTranslation(x, y, -this.esp).multiply(new T.Matrix4().makeRotationX(Math.PI)).multiply(new T.Matrix4().makeRotationZ(-a)) : M.makeTranslation(x, y, 0).multiply(new T.Matrix4().makeRotationZ(a));
  }
  por(lado, geo, mat, ref, m) {
    const k = `${lado === 'base' ? 1 : 0}|${geo.uuid}|${mat.uuid}`; let l = this.lotes.get(k); if (!l) this.lotes.set(k, l = new Lote(geo, mat, this.gPecas[lado === 'base' ? 1 : 0]));
    l.itens.push({ ref, m, v: this.vez.get(ref) || 0 }); this.sujo = true;
  }
  // tira da placa tudo o que foi posto para esta referência
  tirar(ref) { this.vez.set(ref, (this.vez.get(ref) || 0) + 1); this.sujo = true; }
  acertarLotes() {
    if (!this.sujo || !this.grupo) return; this.sujo = false; const vivo = (it) => it.v === (this.vez.get(it.ref) || 0);
    for (const l of this.lotes.values()) l.acertar(vivo, this.acesas, this.mFantasma);
  }
  // Componente sem modelo 3D: caixas, cilindros e discos esticados, todos cópias de três formas.
  peca(p) {
    const M = this.mats, { w, d, h } = p, F = this.formas, L = this.lugar(p.x, p.y, p.rot, p.lado), S = new T.Vector3(), Q = new T.Quaternion(), P = new T.Vector3();
    const posto = (geo, m, x, y, z, a, b, c) => this.por(p.lado, geo, m, p.ref, new T.Matrix4().compose(P.set(x, y, z), Q, S.set(a, b, c)).premultiply(L));
    const caixa = (a, b, c, m, x = 0, y = 0, z = c / 2) => posto(F.caixa, m, x, y, z, a, b, c);
    const cil = (r, c, m, x = 0, y = 0, z = c / 2) => posto(F.cil, m, x, y, z, 2 * r, 2 * r, c);
    const ang = p.rot * Math.PI / 180, ca = Math.cos(-ang), sa = Math.sin(-ang);
    const loc = p.pads.map(([x, y]) => { const a = x - p.x, b = y - p.y; return [a * ca - b * sa, a * sa + b * ca]; });
    if (p.forma === 'chip' || p.forma === 'led') {
      const t = w * 0.17;
      for (const s of [-1, 1]) caixa(t, d, h, M.metal, s * (w - t) / 2);
      if (p.forma === 'led') { caixa(w - 2 * t, d * 0.98, h * 0.4, M.branco); caixa(w - 2.4 * t, d * 0.8, h * 0.6, this.corLed(p.valor), 0, 0, h * 0.7); }
      else caixa(w - 2 * t, d * 0.99, h * 0.98, p.tipo === 'resistor' ? M.res : p.tipo === 'fusivel' ? M.verde : p.tipo === 'indutor' ? M.preto : M.capa);
    } else if (p.forma === 'ci') {
      caixa(w, d, h, M.preto, 0, 0, h / 2 + 0.08);
      const passo = this.passoDe(loc);
      for (const [x, y] of loc) {
        const fx = Math.max(-w / 2, Math.min(w / 2, x)), fy = Math.max(-d / 2, Math.min(d / 2, y)), n = Math.hypot(x - fx, y - fy); if (n < 0.1) continue;
        const hor = Math.abs(x - fx) > Math.abs(y - fy), esp = Math.min(0.4, passo * 0.45), s = hor ? Math.sign(x - fx) : Math.sign(y - fy);
        caixa(hor ? n * 0.7 : esp, hor ? esp : n * 0.7, 0.14, M.metal, hor ? x + s * n * 0.1 : x, hor ? y : y + s * n * 0.1, 0.12);
        caixa(hor ? 0.14 : esp, hor ? esp : 0.14, h * 0.5, M.metal, hor ? fx + s * n * 0.55 : x, hor ? y : fy + s * n * 0.55, h * 0.3);
        caixa(hor ? n * 0.6 : esp, hor ? esp : n * 0.6, 0.12, M.metal, hor ? fx + s * n * 0.28 : x, hor ? y : fy + s * n * 0.28, h * 0.55);
      }
      const l1 = loc[p.pads.findIndex((q) => q[2] === '1')];
      if (l1) { const r = Math.min(w, d) * 0.06; posto(F.disco, this.mTintaFraca ??= new T.MeshBasicMaterial({ color: '#8b9399' }), Math.sign(l1[0]) * w * 0.36 || -w * .36, Math.sign(l1[1]) * d * 0.38 || d * .38, h + 0.09, 2 * r, 2 * r, 1); }
    } else if (p.forma === 'cristal') { caixa(w, d, h * 0.45, M.branco); caixa(w * 0.94, d * 0.92, h * 0.55, M.metal, 0, 0, h * 0.72); }
    else if (p.forma === 'usb') { caixa(w, d, h, M.metal); caixa(w * 0.88, 0.3, h * 0.6, M.preto, 0, -d / 2, h / 2); }
    else if (p.forma === 'pinos') { caixa(w, d, h, M.preto); for (const [x, y] of loc) caixa(0.64, 0.64, 11.5, M.metal, x, y, 2.9); }
    else if (p.forma === 'borne') { caixa(w, d, h, M.verde); for (const [x] of loc) { caixa(3.6, d * 0.35, h * 0.62, M.preto, x, -d / 2 + d * 0.16, h * 0.5); } for (const [x, y] of loc) caixa(1, 1, 4, M.metal, x, y, -1.8); }
    else if (p.forma === 'botao') { caixa(w, d, h * 0.6, M.metal); cil(w * 0.27, h * 0.45, M.preto, 0, 0, h * 0.8); }
    else if (p.forma === 'dip') { caixa(w, d, h, M.azul); caixa(w * 0.42, d * 0.4, 0.2, M.preto, 0, 0, h + 0.02); caixa(w * 0.18, d * 0.36, 0.7, M.branco, -w * 0.1, 0, h + 0.3); }
    else if (p.forma === 'cilindro') cil(w / 2, h, M.metal);
    else caixa(w, d, h, M.preto);
    this.pecas.set(p.ref, { p }); this.nome(p);
  }
  corLed(v) {
    const c = [[/AZUL|BLUE/i, '#4a86ff'], [/VERD|GREEN/i, '#3fd06a'], [/VERM|RED/i, '#ff4a3d'], [/AMAR|YELL/i, '#ffd02e'], [/LARA|ORAN/i, '#ff8a24'], [/BRAN|WHITE/i, '#ffffff']].find((x) => x[0].test(v));
    if (!c) return this.mats.led; return this.mats[c[1]] ??= new T.MeshPhysicalMaterial({ color: c[1], roughness: 0.25, clearcoat: 1, emissive: c[1], emissiveIntensity: 0.25 });
  }
  // ---------- peças de verdade ----------
  // Junta os grupos de cor de um modelo em poucas malhas: plástico e metal. Com `led`, as partes claras ficam à parte, porque num LED elas tomam a cor dele.
  malhasDe(q, led) {
    const por = new Map();
    for (const g of q.grupos) {
      const [r, gg, b] = g.cor, M = Math.max(r, gg, b), m = Math.min(r, gg, b), ouro = r > 195 && r - b > 55 && gg > b + 25 && r - gg < 60 && gg < 215, metal = ouro || (M <= 224 && m >= 150 && M - m <= 22);
      const k = led && m > 195 ? 'claro' : metal ? 'metal' : 'plastico'; if (!por.has(k)) por.set(k, []); por.get(k).push(g);
    }
    const cor = new T.Color();
    return [...por].map(([k, gs]) => {
      let nv = 0, ni = 0; for (const g of gs) { nv += g.pos.length / 3; ni += g.idx.length; }
      const pos = new Float32Array(nv * 3), nor = new Int8Array(nv * 3), cores = new Uint16Array(nv * 3), idx = nv > 65535 ? new Uint32Array(ni) : new Uint16Array(ni); let v = 0, o = 0;
      for (const g of gs) {
        pos.set(g.pos, v * 3); nor.set(g.nor, v * 3); cor.setRGB(g.cor[0] / 255, g.cor[1] / 255, g.cor[2] / 255, T.SRGBColorSpace);
        const c = [Math.round(cor.r * 65535), Math.round(cor.g * 65535), Math.round(cor.b * 65535)], n = g.pos.length / 3;
        for (let i = 0; i < n; i++) { cores[(v + i) * 3] = c[0]; cores[(v + i) * 3 + 1] = c[1]; cores[(v + i) * 3 + 2] = c[2]; }
        for (let i = 0; i < g.idx.length; i++) idx[o + i] = g.idx[i] + v; v += n; o += g.idx.length;
      }
      const geo = new T.BufferGeometry(); geo.setAttribute('position', new T.BufferAttribute(pos, 3)); geo.setAttribute('normal', new T.BufferAttribute(nor, 3, true)); geo.setAttribute('color', new T.BufferAttribute(cores, 3, true)); geo.setIndex(new T.BufferAttribute(idx, 1));
      geo.computeBoundingSphere(); geo.computeBoundingBox(); return [k, geo];
    });
  }
  usarPecas(usos, novos) {
    const mexeu = new Set(), G = Math.PI / 180;
    // que modelos aparecem em algum LED: só esses precisam das partes claras à parte
    this.deLed ??= new Set(usos.filter((u) => this.pecas.get(u.ref)?.p.tipo === 'led').flatMap((u) => u.modelos.map((m) => m.id)));
    for (const [id, b] of novos) {
      let q; try { q = deBin(b); } catch { continue; }
      this.geos.set(id, { min: q.min, tam: q.tam, malhas: this.malhasDe(q, false), led: this.deLed.has(id) ? this.malhasDe(q, true) : null }); mexeu.add(id);
    }
    for (const u of usos) {
      if (!u.modelos.some((m) => mexeu.has(m.id))) continue;
      const cx = new T.Box3(), velho = this.pecas.get(u.ref), eu = velho?.p, led = eu?.tipo === 'led' && this.corLed(eu.valor), L = this.lugar(u.x, u.y, u.rot, u.lado);   // no KiCad todo LED é branco
      this.tirar(u.ref);
      for (const m of u.modelos) {
        const g = this.geos.get(m.id); if (!g) continue;
        // mesma ordem do KiCad: escala, giro em X, Y e Z (no sentido contrário) e deslocamento
        const M = new T.Matrix4().makeTranslation(...m.d).multiply(new T.Matrix4().makeRotationZ(-m.g[2] * G)).multiply(new T.Matrix4().makeRotationY(-m.g[1] * G)).multiply(new T.Matrix4().makeRotationX(-m.g[0] * G)).multiply(new T.Matrix4().makeScale(...m.e));
        cx.union(new T.Box3(new T.Vector3(...g.min), new T.Vector3(...g.min).add(new T.Vector3(...g.tam))).applyMatrix4(M));
        const W = M.premultiply(L);
        for (const [k, geo] of (led && g.led) || g.malhas) this.por(u.lado, geo, k === 'claro' ? led : k === 'metal' ? this.mMetal : this.mPlastico, u.ref, W);
      }
      const a = u.rot * G, s = u.lado === 'base' ? -1 : 1, mx = (cx.min.x + cx.max.x) / 2, my = s * (cx.min.y + cx.max.y) / 2;
      const p = { ...(eu || { ref: u.ref, tipo: 'mecanica', lado: u.lado }), rot: u.rot, w: cx.max.x - cx.min.x, d: cx.max.y - cx.min.y, h: Math.max(cx.max.z, 0.2), x: u.x + mx * Math.cos(a) - my * Math.sin(a), y: u.y + mx * Math.sin(a) + my * Math.cos(a) };
      this.pecas.set(u.ref, { p, real: true }); this.moverNome(u.ref, p.x, p.y, s > 0 ? p.h + 0.4 : -this.esp - p.h - 0.4);
    }
    this.realcar(this.ultimo);
  }
  semModelo() { return [...this.pecas.values()].filter((x) => !x.real).length; }
  passoDe(l) { let m = 9; for (let i = 0; i < Math.min(l.length, 60); i++) for (let j = 0; j < i; j++) { const q = Math.hypot(l[i][0] - l[j][0], l[i][1] - l[j][1]); if (q > 0.05 && q < m) m = q; } return m; }
  nome(p) {
    // placa cheia: só o nome do que ajuda a se localizar
    if (['resistor', 'capacitor', 'led'].includes(p.tipo) || this.dados.pecas.length > 200 && !['micro', 'ci', 'can', 'conector', 'regulador', 'chaveado', 'cristal'].includes(p.tipo)) return;
    if (p.liga === false) return;
    this.rotulos.push({ ref: p.ref, lado: p.lado === 'base' ? 1 : 0, x: p.x, y: p.y, z: p.lado === 'topo' ? p.h + 0.4 : -this.esp - p.h - 0.4 });
  }
  // Desenha todos os nomes numa imagem e monta um desenho por face.
  fazerNomes() {
    const ALT = 64, FONTE = '800 44px Inter', LARG = 2048, tela = document.createElement('canvas'), x = tela.getContext('2d'); x.font = FONTE;
    let cx = 0, cy = 0; const postos = [];
    for (const r of this.rotulos) {
      const w = Math.ceil(x.measureText(r.ref).width + 30); if (cx + w > LARG) { cx = 0; cy += ALT; } if (cy + ALT > 4096) break;
      postos.push([r, cx, cy, w]); cx += w + 2;
    }
    this.nomes = new Map(); if (!postos.length) return;
    tela.width = LARG; tela.height = cy + ALT; x.font = FONTE; x.textAlign = 'center'; x.textBaseline = 'middle'; x.lineWidth = 11; x.lineJoin = 'round'; x.strokeStyle = '#0d1012'; x.fillStyle = '#ffffff';
    for (const [r, px, py, w] of postos) { x.strokeText(r.ref, px + w / 2, py + 34); x.fillText(r.ref, px + w / 2, py + 34); }
    const mapa = new T.CanvasTexture(tela); mapa.colorSpace = T.SRGBColorSpace;
    const mat = new T.ShaderMaterial({ uniforms: { mapa: { value: mapa } }, vertexShader: NOMES_V, fragmentShader: NOMES_F, transparent: true, depthTest: false, depthWrite: false }); mat.map = mapa;
    for (const lado of [0, 1]) {
      const meus = postos.filter((q) => q[0].lado === lado); if (!meus.length) continue;
      const g = new T.InstancedBufferGeometry().copy(new T.PlaneGeometry(1, 1)), n = meus.length, centro = new Float32Array(n * 3), uvr = new Float32Array(n * 4), tam = new Float32Array(n * 2), H = tela.height;
      meus.forEach(([r, px, py, w], i) => {
        centro.set([r.x, r.y, r.z], i * 3); uvr.set([px / LARG, 1 - (py + ALT) / H, (px + w) / LARG, 1 - py / H], i * 4); tam.set([0.021 * w / ALT, 0.021], i * 2); this.nomes.set(r.ref, [lado, i]);
      });
      g.instanceCount = n; g.setAttribute('centro', new T.InstancedBufferAttribute(centro, 3)); g.setAttribute('uvr', new T.InstancedBufferAttribute(uvr, 4)); g.setAttribute('tam', new T.InstancedBufferAttribute(tam, 2));
      const m = new T.Mesh(g, mat); m.frustumCulled = false; m.renderOrder = 5; this.gNomes[lado].add(m);
    }
  }
  moverNome(ref, x, y, z) { const q = this.nomes?.get(ref); if (!q) return; const a = this.gNomes[q[0]].children[0].geometry.attributes.centro; a.setXYZ(q[1], x, y, z); a.needsUpdate = true; }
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
    this.acertarLotes();
    const alvo = []; this.camadas.forEach((k, i) => { if (!k.ver) return; if (k.cobre.visible) alvo.push(k.cobre); if (this.ver.substrato) alvo.push(k.folha); });
    if (this.ver.pecas) for (const s of [0, 1]) if (this.gPecas[s].parent.visible) alvo.push(...this.gPecas[s].children.filter((o) => o.visible));
    // vale só o que está na frente: peça, cobre ou a folha isolante, que tapa o que há atrás dela
    const x = ray.intersectObjects(alvo, true)[0]; if (!x) return this.aoClicar({});
    if (x.object.userData.refs) return this.aoClicar({ peca: x.object.userData.refs[x.instanceId] });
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
    // o que não está selecionado fica apagado enquanto houver seleção
    this.acesas = foco ? new Set(pecas) : null; this.sujo = true;
    for (const ref of pecas) {
      const p = this.pecas.get(ref)?.p; if (!p) continue;
      const m = new T.LineSegments(new T.EdgesGeometry(new T.BoxGeometry(p.w + 0.5, p.d + 0.5, p.h + 0.3)), new T.LineBasicMaterial({ color: '#ffe14d', depthTest: false })); m.renderOrder = 7;
      m.position.set(p.x, p.y, p.lado === 'base' ? this.zBase() - p.h / 2 - 0.1 : p.h / 2 + 0.1); m.rotation.z = p.rot * Math.PI / 180; m.visible = this.ver.pecas && (p.lado === 'base' ? this.fBase : this.fTopo).visible; this.gRealce.add(m);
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
