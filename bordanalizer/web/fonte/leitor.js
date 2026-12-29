// Lê STEP por trás da tela, com o OpenCascade (occt-import-js). Um arquivo por vez, com limite de tempo.
import { paraBin } from './malha.js';
const DENTRO = `let O; onmessage = async (e) => { const m = e.data; try {
  if (m.wasm) { O = await occtimportjs({ wasmBinary: m.wasm }); postMessage({ pronto: 1 }); return; }
  const op = (d, a) => ({ linearUnit: 'millimeter', linearDeflectionType: 'absolute_value', linearDeflection: d, angularDeflection: a }), b = new Uint8Array(m.step);
  let r = O.ReadStepFile(b, op(0.06, 0.6)); if (r.success && r.meshes.reduce((a, q) => a + q.index.array.length / 3, 0) > 40000) r = O.ReadStepFile(b, op(0.2, 1.2));
  postMessage(r.success && r.meshes.length ? { malhas: r.meshes } : { erro: 'STEP sem peça' });
} catch (x) { postMessage({ erro: String(x && x.message || x) }); } };`;

export class Leitor {
  constructor(ler) { this.ler = ler; }
  async abrir() {
    const js = new Blob([await this.ler(new URL('occt-import-js.js', location.href).href), '\n', DENTRO], { type: 'text/javascript' }), u = URL.createObjectURL(js);
    this.w = new Worker(u); await this.troca({ wasm: await this.ler(new URL('occt-import-js.wasm', location.href).href) }, 60e3); URL.revokeObjectURL(u); this.n = 0;
  }
  troca(m, ms) {
    return new Promise((ok, no) => {
      const w = this.w, fim = (f, v) => { clearTimeout(t); w.onmessage = w.onerror = null; f(v); }, t = setTimeout(() => { this.fechar(); fim(no, new Error('demorou demais')); }, ms);
      w.onmessage = (e) => e.data.erro ? fim(no, new Error(e.data.erro)) : fim(ok, e.data); w.onerror = (e) => { this.fechar(); fim(no, new Error(e.message || 'o leitor parou')); };
      w.postMessage(m, m.wasm ? [m.wasm] : [m.step]);
    });
  }
  async converter(url) {
    if (this.w && this.n >= 60) this.fechar();      // a memória do leitor só cresce
    if (!this.w) await this.abrir();
    this.n++; return paraBin((await this.troca({ step: await this.ler(url) }, 120e3)).malhas);
  }
  fechar() { this.w?.terminate(); this.w = null; }
}
