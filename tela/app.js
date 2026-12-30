// Tela do BordAnalizer3D. Todo texto vindo da placa ou do esquema entra por textContent, nunca como HTML.
import { Palco } from './palco.js';
import { Leitor } from './leitor.js';
import { Esquema } from './esquema.js';

const NOME = 'BordAnalizer3D';
const $ = (s) => document.querySelector(s);
const el = (tag, cls, txt, filhos = []) => { const e = document.createElement(tag); if (cls) e.className = cls; if (txt != null) e.textContent = txt; e.append(...filhos); return e; };
const n = (v, c = 1) => { const s = Number(v).toFixed(c).replace(/(\.\d*?)0+$/, '$1').replace(/\.$/, ''); return lingua === 'en' ? s : s.replace('.', ','); };
// textos: o português é a chave do catálogo; as lacunas da frase viram {0}, {1}…
let lingua = 'pt', catalogo = {};
const tr = (s, ...v) => { const m = typeof s === 'string' ? s : s.reduce((a, b, i) => `${a}{${i - 1}}${b}`); const x = catalogo[m] ?? m; return v.length ? x.replace(/\{(\d)\}/g, (_, i) => v[i]) : x; };

let palco = null, esq = null, R = null, opcoes = {}, vez = 0, versao = '', tempos = null;
// a conversa com o programa: pedidos por POST e avisos por uma consulta que fica aberta até haver novidade
const CHAVE = document.querySelector('meta[name=bord]')?.content || '', CABECALHO = { 'X-Bord': CHAVE };
const SEM_PROGRAMA = 'O programa não respondeu. Feche esta janela e abra o BordAnalizer3D novamente.';
async function pedir(metodo, args = {}) {
  let r; try { r = await (await fetch(`/api/pedir/${metodo}`, { method: 'POST', headers: CABECALHO, body: JSON.stringify(args) })).json(); } catch { throw new Error(tr(SEM_PROGRAMA)); }
  if (!r.ok) throw new Error(r.erro); return r.r;
}
async function ouvir(aoChegar) {
  let n = 0, falhas = 0;
  for (;;) {
    try { const r = await (await fetch(`/api/eventos?n=${n}`, { headers: CABECALHO, cache: 'no-store' })).json(); n = r.n; falhas = 0; for (const e of r.eventos) aoChegar(e.tipo, e.dado); }
    catch { if (++falhas > 20) return; await new Promise((ok) => setTimeout(ok, 1000)); }
  }
}
const guardar = (o) => pedir('guardar', o).catch(() => {});
let tRecado;
function recado(t) { const r = $('#recado'); r.textContent = t; r.hidden = false; clearTimeout(tRecado); tRecado = setTimeout(() => { r.hidden = true; }, 3500 + t.length * 45); }
let tOcup, iniOcup;
function ocupado(t) {
  $('#espera').hidden = !t; $('#espera-t').textContent = t || ''; clearInterval(tOcup); $('#espera-s').textContent = '';
  if (t) { iniOcup = Date.now(); tOcup = setInterval(() => { const s = Math.round((Date.now() - iniOcup) / 1000); if (s > 2) $('#espera-s').textContent = `${s} s`; }, 500); }
}
const quadro = () => new Promise((r) => requestAnimationFrame(() => setTimeout(r, 20)));
async function tentar(texto, f) { ocupado(texto); await quadro(); try { return await f(); } catch (e) { recado(e.message || String(e)); return null; } finally { ocupado(''); } }
function lerArquivo(url) { return new Promise((ok, no) => { const x = new XMLHttpRequest(), erro = () => no(new Error(tr('Não foi possível ler o arquivo preparado para a tela.'))); x.open('GET', url); x.setRequestHeader('X-Bord', CHAVE); x.responseType = 'arraybuffer'; x.onload = () => (x.response?.byteLength ? ok(x.response) : erro()); x.onerror = erro; x.send(); }); }
const lerJson = async (url) => JSON.parse(new TextDecoder().decode(await lerArquivo(url)));
// a cena chega num arquivo só: um índice em JSON e, depois dele, os blocos de números que vão direto para a placa de vídeo
const lerCena = async (url) => { const b = await lerArquivo(url), v = new DataView(b), n = v.getUint32(4, true); if (v.getUint32(0) !== 0x42433344) throw new Error(tr('Não foi possível ler o arquivo preparado para a tela.')); const c = JSON.parse(new TextDecoder().decode(new Uint8Array(b, 8, n))); c.buf = b; c.ini = 8 + n; return c; };
const b64 = (u8) => new Promise((ok, no) => { const r = new FileReader(); r.onload = () => ok(r.result.split(',', 2)[1]); r.onerror = no; r.readAsDataURL(new Blob([u8])); });

// ---------- abrir ----------
async function abrir(caminho, denovo) {
  const antes = denovo && R ? sel : null, manter = !!(denovo && R);
  const t0 = performance.now(), d = await tentar(manter ? tr('Arquivo alterado. Atualizando…') : tr('Lendo a placa…'), () => pedir('abrir', { caminho: caminho || '' }));
  if (!d || d.cancelado) return;
  const minha = ++vez; if (!$('#fundo').hidden) fechar();
  R = d.resumo; R.refs = new Set(R.pecas.map((p) => p[0])); R.nomes = new Set(R.redes);
  $('#inicio').hidden = true; $('#trabalho').hidden = false; $('#busca').hidden = $('#b-paineis').hidden = false; $('#b-texto').value = '';
  $('#nome-placa').textContent = R.nome; $('#nome-placa').title = R.caminho; document.title = `${R.nome} · ${NOME}`;
  await quadro();
  if (palco) {
    if (!manter) { palco.sep = 0; $('#c-sep').value = 0; $('#c-sep-v').textContent = '0 %'; }
    palco.medir(); const t1 = performance.now(); await tentar(tr('Montando a visualização 3D…'), async () => { const c = await lerCena(d.cena), t2 = performance.now(); palco.montar(c, manter); tempos = { programa: d.ms, baixar: Math.round(t2 - t1), montar: Math.round(performance.now() - t2), total: Math.round(performance.now() - t0) }; });
  }
  pintarCamadas(); arrumarPaineis(); hist.length = 0; sel = null; dadosDaPlaca(); destacar({});
  pecasReais(minha); await carregarEsquema(manter);
  if (minha !== vez) return;
  if (!manter) pedir('registrar', { texto: `placa aberta: ${R.pecas.length} componentes, ${palco ? palco.camadas.length : 0} camadas no 3D, esquema ${temEsquema ? 'carregado' : 'ausente'}; ${tempos ? `leitura ${tempos.programa.ler} ms, cena ${tempos.programa.cena} ms, tela ${tempos.baixar + tempos.montar} ms` : 'sem 3D'}` }).catch(() => {});
  if (manter) recado(tr('Placa atualizada.'));
  if (antes?.tipo === 'peca' && R.refs.has(antes.ref)) selPeca(antes.ref, 'recarga'); else if (antes?.tipo === 'rede' && R.nomes.has(antes.ref)) selRede(antes.ref, 'recarga');
}

// as peças de verdade entram sem travar a tela: primeiro as que já estão prontas, depois os STEP do projeto e do KiCad instalado
let leitor = null, semModelo = 0;
async function pecasReais(minha) {
  const E = $('#estado-3d'); E.textContent = ''; semModelo = 0; leitor?.fechar(); leitor = null; if (!palco) return; const conta = () => minha === vez;
  const m = await pedir('pecas_3d').catch(() => null); if (!m || !conta() || !m.usos.length) return;
  if (m.prontos.length) { const b = new Uint8Array(await lerArquivo(m.url)); if (!conta()) return; palco.usarPecas(m.usos, m.prontos.map(([id, i, t]) => [id, b.subarray(i, i + t)])); } else palco.usarPecas(m.usos, []);
  const L = leitor = new Leitor(lerArquivo); let k = 0;
  for (const c of m.converter) {
    E.textContent = tr`Convertendo os modelos 3D… ${++k} de ${m.converter.length}`;
    try { const b = await L.converter(c.url); if (!conta()) return; palco.usarPecas(m.usos, [[c.id, b]]); if (b.length < 6e6) pedir('guardar_peca_3d', { chave: c.chave, dado: await b64(b) }).catch(() => {}); }
    catch (e) { if (!conta()) return; console.warn('peça 3D', c.url, e.message); }
  }
  L.fechar(); semModelo = palco.semModelo(); avisoModelos();
}
function avisoModelos() { const s = semModelo; $('#estado-3d').textContent = s ? s === 1 ? tr('1 componente sem modelo 3D, com representação simplificada.') : tr`${s} componentes sem modelo 3D, com representação simplificada.` : ''; }

// ---------- seleção: o que se escolhe de um lado acende no outro ----------
// `origem` diz onde foi o clique ('placa', 'esquema', 'painel', 'busca', 'volta'): o lado clicado não se mexe, o outro vai até o item.
// Com 'recarga' (arquivo salvo de novo, idioma trocado) o item volta a ficar aceso e nada se mexe.
const hist = []; let sel = null, vezSel = 0;
const parado = (origem) => origem === 'recarga';
function destacar(o, origem) { palco?.realcar(o); esq?.realcar(o, origem !== 'esquema' && !parado(origem)); pintarFolhas(); }
function entrar(novo, origem) { if (origem !== 'volta' && !parado(origem) && sel && (sel.tipo !== novo.tipo || sel.ref !== novo.ref)) { hist.push(sel); if (hist.length > 40) hist.shift(); } sel = novo; }
function voltar() { const a = hist.pop(); if (!a) return; if (a.tipo === 'peca') selPeca(a.ref, 'volta'); else selRede(a.ref, 'volta'); }
function limpar() { ++vezSel; if (!R) return; hist.length = 0; sel = null; dadosDaPlaca(); destacar({}); }
async function selPeca(ref, origem = 'painel') {
  const eu = ++vezSel; let d; try { d = await pedir('peca', { ref }); } catch (e) { recado(e.message); return; } if (eu !== vezSel) return;
  entrar({ tipo: 'peca', ref }, origem); abrirPainel('dados'); dadosDaPeca(d); destacar({ pecas: [ref] }, origem);
  const q = palco?.pecas.get(ref)?.p; if (q && origem !== 'placa' && !parado(origem)) palco.focar(q.x, q.y, q.lado, Math.max(10, 1.5 * Math.max(q.w, q.d)));
}
async function selRede(rede, origem = 'painel', clique = null) {
  const eu = ++vezSel; let d; try { d = await pedir('rede', clique ? { rede, x: clique.x, y: clique.y, camada: clique.camada } : { rede }); } catch (e) { recado(e.message); return; } if (eu !== vezSel) return;
  entrar({ tipo: 'rede', ref: rede }, origem); abrirPainel('dados'); dadosDaRede(d); destacar({ redes: [rede] }, origem); if (origem !== 'placa' && !parado(origem)) palco?.mostrarRede(rede);
}
function selPino(d, p, linha) {
  for (const o of $('#d-corpo').querySelectorAll('tr.ativo')) o.classList.remove('ativo'); linha.classList.add('ativo');
  destacar({ pecas: [d.ref], pino: p.x == null ? null : [p.x, p.y, d.lado], pinoRef: [d.ref, p.n] }, 'painel'); if (p.x != null) palco?.focar(p.x, p.y, d.lado, 6);
}

// ---------- painel de dados ----------
const corpo = () => $('#d-corpo');
function topoDados(titulo, sub, etq, classe) {
  const v = el('button', 'volta', '←'); v.title = tr('Voltar ao item anterior'); v.setAttribute('aria-label', v.title); v.hidden = !hist.length; v.onclick = voltar;
  return el('div', 'd-topo', null, [v, el('div', 'd-nome', null, [el('h2', '', titulo), ...(sub ? [el('span', 'suave', sub)] : [])]), ...(etq ? [el('span', `etq ${classe || ''}`, etq)] : [])]);
}
const linhas = (l) => el('dl', 'linhas', null, l.flatMap(([a, b]) => [el('dt', '', a), el('dd', '', b)]));
const secao = (t, conta) => el('div', 'd-sec', t, conta == null ? [] : [el('b', '', String(conta))]);
function tabela(cab, rows) { return el('table', '', null, [el('thead', '', null, [el('tr', '', null, cab.map(([t, c]) => el('th', c || '', t)))]), el('tbody', '', null, rows)]); }
const corDe = (nome) => palco?.camadas.find((k) => k.nome === nome)?.cor;
function comCor(nome) { const c = corDe(nome), s = el('span', 'cor'); if (c) s.style.background = c; return el('b', '', null, c ? [s, nome] : [nome]); }
function dadosDaPlaca() {
  if (!R) return;
  corpo().replaceChildren(topoDados(R.nome, tr('Placa')), linhas([[tr('Tamanho'), `${n(R.largura, 2)} × ${n(R.altura, 2)} mm`], [tr('Espessura'), `${n(R.espessura, 2)} mm`],
    [tr('Camadas de cobre'), `${R.camadas.length}: ${R.camadas.join(', ')}`], [tr('Componentes'), String(R.pecas.length)], [tr('Redes'), String(R.redes.length)]]),
  el('p', 'dica', tr('Selecione um componente, um pino ou uma trilha no esquema ou na placa. Os dados do item aparecem neste painel.')),
  ...(R.avisos.length ? [secao(tr('Avisos da leitura')), el('ul', 'avisos', null, R.avisos.map((a) => el('li', '', a)))] : []));
  corpo().scrollTop = 0;
}
function dadosDaPeca(d) {
  const rows = d.pinos.map((p) => {
    const b = p.rede ? el('button', 'link', p.rede) : null, L = el('tr', 'pino', null, [el('td', '', p.n), el('td', p.nome ? '' : 'sem', p.nome || '–'), el('td', p.rede ? '' : 'sem', p.rede ? null : tr('Sem conexão'), b ? [b] : [])]);
    if (b) b.onclick = (e) => { e.stopPropagation(); selRede(p.rede); };
    L.tabIndex = 0; L.title = tr('Mostrar este pino no esquema e na placa'); L.onclick = () => selPino(d, p, L); L.onkeydown = (e) => { if (e.key === 'Enter') selPino(d, p, L); }; return L;
  });
  corpo().replaceChildren(topoDados(d.ref, d.valor, tr('Componente')), linhas(d.linhas),
    secao(tr('Pinos'), d.pinos.length), d.pinos.length ? tabela([[tr('Pino')], [tr('Nome')], [tr('Rede')]], rows) : el('p', 'dica', tr('O arquivo não informa pinos para este componente.')));
  corpo().scrollTop = 0;
}
function dadosDaRede(d) {
  const m = d.medidas, c = d.clicado, larg = (l) => (l.length ? l.map((x) => n(x, 3)).join(' · ') + ' mm' : '–'), classe = d.papel === 'GND' ? 'gnd' : d.alimentacao ? 'alim' : '';
  const blocos = [topoDados(d.ref, d.tensao != null ? `${n(d.tensao, 2)} V` : '', d.papel, classe)];
  if (c) {
    const b = c.ref ? el('button', 'link', c.texto) : null; if (b) b.onclick = () => selPeca(c.ref);
    blocos.push(el('div', 'clicado', null, [el('small', '', tr('Ponto selecionado na placa')), b || c.texto, ` · ${c.camada}`]));
  }
  blocos.push(linhas([[tr('Pinos ligados'), String(d.pinos)], [tr('Comprimento das trilhas'), `${n(m.comprimento, 2)} mm`], [tr('Larguras das trilhas'), larg(m.larguras)], [tr('Vias'), String(m.vias)]]));
  if (m.camadas.length) blocos.push(secao(tr('Cobre por camada'), m.camadas.length), el('div', 'cams', null, m.camadas.map((k) => el('div', '', null, [comCor(k.camada), linhas([
    ...(k.trilhas ? [[tr('Trilhas'), tr`${k.trilhas} · ${n(k.comprimento, 2)} mm`], [tr('Larguras'), larg(k.larguras)]] : []), ...(k.plano ? [[tr('Plano de cobre'), `${n(k.plano, 1)} mm²`]] : [])])]))));
  blocos.push(secao(tr('Para onde a rede vai'), d.ligacoes.length));
  blocos.push(d.ligacoes.length ? el('div', 'vai', null, d.ligacoes.map((l) => {
    const b = el('button', '', null, [el('b', '', l.ref), el('span', '', l.valor || ''), el('i', '', l.pinos.map((p) => (p.nome ? `${p.n} (${p.nome})` : p.n)).join(', '))]);
    b.title = tr('Abrir este componente'); b.onclick = () => selPeca(l.ref); return b;
  })) : el('p', 'dica', tr('Nenhum pino de componente está ligado a esta rede.')));
  corpo().replaceChildren(...blocos); corpo().scrollTop = 0;
}

// ---------- painel de camadas ----------
function pintarCamadas() {
  const L = $('#c-lista'); if (!palco?.camadas.length) { L.replaceChildren(); return; }
  L.replaceChildren(...palco.camadas.map((k, i) => {
    const c = el('input'), s = el('span', 'cor'), so = el('button', '', tr('Isolar')); c.type = 'checkbox'; c.checked = k.ver; s.style.background = k.cor;
    c.onchange = () => { palco.mostrarCamada(i, c.checked); pintarCamadas(); }; so.title = tr('Mostrar só esta camada. Um segundo clique mostra todas.'); so.onclick = () => { palco.soCamada(i); pintarCamadas(); };
    return el('div', k.ver ? 'cam' : 'cam fora', null, [el('label', '', null, [c, s, el('span', '', k.nome)]), so]);
  }));
  for (const k of ['pecas', 'nomes', 'serigrafia', 'mascara', 'substrato', 'cores']) $(`#v-${k}`).checked = palco.ver[k];
  $('#c-cor').value = palco.cor;
}
function ligarCamadas() {
  const S = $('#c-sep'); S.oninput = () => { $('#c-sep-v').textContent = `${S.value} %`; palco?.separar(S.value / 100); };
  $('#c-todas').onclick = () => { if (!palco) return; palco.camadas.forEach((k) => { k.ver = true; }); palco.arrumar(); pintarCamadas(); };
  for (const k of ['pecas', 'nomes', 'serigrafia', 'mascara', 'substrato', 'cores']) $(`#v-${k}`).onchange = (e) => palco?.opcao(k, e.target.checked);
  $('#c-cor').onchange = (e) => { palco?.pintar(e.target.value); opcoes.cor = e.target.value; guardar({ cor: e.target.value }); };
  for (const b of $('#vistas').children) b.onclick = () => palco?.vista(b.dataset.v);
}

// ---------- painéis flutuantes: arrastar, recolher, fechar e lembrar o lugar ----------
const NOMES = ['dados', 'camadas'], hud = (nome) => $(`#hud-${nome}`);
function lugar(nome) {
  const H = hud(nome), o = opcoes.paineis?.[nome], A = $('#trabalho').getBoundingClientRect(), P = $('#palco').getBoundingClientRect(); if (!o || H.hidden || A.width < 50) return;
  if (o.w) H.style.width = `${o.w}px`; H.style.height = o.h && !o.recolhido ? `${o.h}px` : '';
  const w = H.offsetWidth, h = H.offsetHeight, lx = Math.max(0, A.width - w), ly = Math.max(0, A.height - h);
  // sem lugar escolhido: os dados ficam no canto direito da placa e as camadas no canto esquerdo dela
  const x = o.x < 0 ? (nome === 'dados' ? A.width - w - 12 : P.left - A.left + 12) : o.x * lx, y = o.y < 0 ? 12 : o.y * ly;
  H.style.left = `${Math.min(lx, Math.max(0, x))}px`; H.style.top = `${Math.min(ly, Math.max(0, y))}px`;
}
// a placa fica centrada na faixa que os painéis deixam livre
function margens() {
  if (!palco || !R) return; const P = $('#palco').getBoundingClientRect(); let e = 0, d = 0;
  for (const nome of NOMES) { const H = hud(nome), b = H.getBoundingClientRect(); if (H.hidden || b.height < P.height * .3 || b.right <= P.left || b.left >= P.right) continue; if ((b.left + b.right) / 2 < (P.left + P.right) / 2) e = Math.max(e, b.right - P.left); else d = Math.max(d, P.right - b.left); }
  palco.margens(Math.round(Math.max(0, e)), Math.round(Math.max(0, d)));
}
function arrumarPaineis() { for (const nome of NOMES) { const H = hud(nome), o = opcoes.paineis[nome]; H.hidden = !o.aberto || !R; H.classList.toggle('recolhido', o.recolhido); $(`#b-${nome}`).setAttribute('aria-pressed', o.aberto); lugar(nome); } margens(); }
function lembrar(nome) { guardar({ paineis: { [nome]: opcoes.paineis[nome] } }); }
function abrirPainel(nome, liga = true) { const o = opcoes.paineis[nome]; if (o.aberto === liga && (!liga || !o.recolhido)) return; o.aberto = liga; if (liga) o.recolhido = false; arrumarPaineis(); lembrar(nome); }
function ligarPaineis() {
  for (const nome of NOMES) {
    const H = hud(nome), T = H.querySelector('.h-topo'); let ini = null;
    $(`#b-${nome}`).onclick = () => abrirPainel(nome, !opcoes.paineis[nome].aberto);
    H.querySelector('.h-fec').onclick = () => abrirPainel(nome, false);
    H.querySelector('.h-rec').onclick = () => { const o = opcoes.paineis[nome]; o.recolhido = !o.recolhido; arrumarPaineis(); lembrar(nome); };
    T.ondblclick = (e) => { if (!e.target.closest('button')) H.querySelector('.h-rec').click(); };
    T.onpointerdown = (e) => { if (e.button || e.target.closest('button')) return; ini = [e.clientX - H.offsetLeft, e.clientY - H.offsetTop]; try { T.setPointerCapture(e.pointerId); } catch { /* ponteiro que já foi solto */ } H.classList.add('pega'); e.preventDefault(); };
    T.onpointermove = (e) => {
      if (!ini) return; const A = $('#trabalho').getBoundingClientRect(), lx = Math.max(0, A.width - H.offsetWidth), ly = Math.max(0, A.height - H.offsetHeight), x = Math.min(lx, Math.max(0, e.clientX - ini[0])), y = Math.min(ly, Math.max(0, e.clientY - ini[1]));
      H.style.left = `${x}px`; H.style.top = `${y}px`; const o = opcoes.paineis[nome]; o.x = lx ? x / lx : 0; o.y = ly ? y / ly : 0;
    };
    T.onpointerup = T.onpointercancel = () => { if (!ini) return; ini = null; H.classList.remove('pega'); lembrar(nome); margens(); };
    // o canto de baixo muda o tamanho: o navegador grava a largura e a altura no próprio painel
    H.addEventListener('pointerup', () => { const o = opcoes.paineis[nome], w = parseFloat(H.style.width), h = parseFloat(H.style.height); if (o.recolhido || ini) return; if (w && w !== o.w || h && h !== o.h) { if (w) o.w = w; if (h) o.h = h; lembrar(nome); margens(); } });
  }
  new ResizeObserver(() => { for (const nome of NOMES) lugar(nome); margens(); }).observe($('#trabalho'));
}

// ---------- esquema ----------
let vezEsq = 0, temEsquema = false;
function verEsquema(liga, grava = true) {
  $('#trabalho').classList.toggle('sem-esquema', !liga); $('#b-sch').setAttribute('aria-pressed', liga); if (grava) { opcoes.querEsquema = liga; guardar({ esquema: liga }); }
  dividir(opcoes.divisoria, false); palco?.medir(); esq?.medir(); for (const nome of NOMES) lugar(nome); margens();
}
function dividir(v, grava = true) { v = opcoes.divisoria = Math.min(.8, Math.max(.2, v || .5)); const M = $('#trabalho'); M.style.setProperty('--div', `${v * 100}fr`); M.style.setProperty('--resto', `${(1 - v) * 100}fr`); if (grava) { guardar({ divisoria: v }); for (const nome of NOMES) lugar(nome); margens(); } }
async function carregarEsquema(manter, escolher = false) {
  const eu = ++vezEsq, minha = vez, A = $('#esq-aviso'); if (!manter && !escolher) { esq.usar(null); temEsquema = false; $('#esq-folha').hidden = true; $('#esq-nome').textContent = tr('Esquema'); }
  let d = null, erro = ''; try { const r = await pedir('esquema', { escolher }); if (r.cancelado) return; if (r.url) d = await lerJson(r.url); } catch (e) { erro = e.message; }
  if (eu !== vezEsq || minha !== vez) return; if (erro && (manter || escolher) && esq.d) { recado(erro); return; }
  temEsquema = !!d; esq.usar(d, manter); A.hidden = !!d; $('#esq-caber').hidden = !d;
  if (!d) {
    const b = el('button', 'botao principal', tr('Abrir esquema')); b.onclick = () => carregarEsquema(false, true); $('#esq-nome').textContent = tr('Esquema'); $('#esq-folha').hidden = true;
    A.replaceChildren(el('p', '', erro || tr('Não há arquivo de esquema com o mesmo nome ao lado da placa.')), b);
  } else { $('#esq-nome').textContent = d.arquivo; $('#esq-nome').title = d.arquivo; pintarFolhas(); if (palco?.ultimo && sel) esq.realcar(palco.ultimo, true); }
  // sem esquema, a placa fica com a janela inteira; o botão Esquema continua lá para escolher um arquivo
  if (escolher && d) verEsquema(true); else if (!manter && !escolher) { verEsquema(!!d && opcoes.querEsquema !== false, false); if (!d && !erro) recado(tr('Esquema não encontrado ao lado da placa. O botão Esquema permite escolher o arquivo.')); else if (erro) recado(erro); }
}
function pintarFolhas() {
  const S = $('#esq-folha'); if (!esq?.d) return; const l = esq.d.folhas, com = new Set(esq.sel.pecas.size || esq.sel.redes.size ? esq.folhasDe() : []); S.hidden = l.length < 2; if (S.hidden) return;
  S.replaceChildren(...l.map((f, i) => { const o = el('option', '', (com.has(i) ? '● ' : '') + f.nome); o.value = i; o.selected = i === esq.n; return o; })); S.title = com.size ? tr('O ponto marca as folhas que contêm a seleção.') : '';
}
function ligarEsquema() {
  esq = new Esquema($('#esq-tela'), (a) => (a.peca ? selPeca(a.peca, 'esquema') : a.rede ? selRede(a.rede, 'esquema') : limpar()), pintarFolhas);
  $('#esq-folha').onchange = (e) => esq.trocar(+e.target.value); $('#esq-caber').onclick = () => esq.ajustar(); $('#esq-abrir').onclick = () => carregarEsquema(false, true); $('#b-sch').onclick = () => verEsquema($('#trabalho').classList.contains('sem-esquema'));
  const D = $('#divisoria'), M = $('#trabalho'); let arrasta = false; D.onpointerdown = (e) => { arrasta = true; try { D.setPointerCapture(e.pointerId); } catch { /* ponteiro que já foi solto */ } e.preventDefault(); }; D.onpointerup = D.onpointercancel = () => { if (arrasta) { arrasta = false; dividir(opcoes.divisoria); } };
  D.onpointermove = (e) => { if (!arrasta) return; const b = M.getBoundingClientRect(); dividir((e.clientX - b.left) / b.width, false); }; D.ondblclick = () => dividir(.5);
  D.onkeydown = (e) => { const s = { ArrowLeft: -.05, ArrowRight: .05 }[e.key]; if (s) { e.preventDefault(); dividir(opcoes.divisoria + s); } };
}

// ---------- busca ----------
let achados = [], marcado = 0;
function buscar(t) {
  const A = $('#achados'), q = t.trim().toLowerCase(); achados = []; marcado = 0; if (!q || !R) { A.hidden = true; $('#b-texto').setAttribute('aria-expanded', 'false'); return; }
  const nota = (s) => { const i = s.toLowerCase().indexOf(q); return i < 0 ? -1 : i === 0 ? (s.length === q.length ? 0 : 1) : 2; }, l = [];
  for (const [ref, valor] of R.pecas) { const a = nota(ref), b = valor ? nota(valor) : -1; if (a >= 0 || b >= 0) l.push([a >= 0 ? a : 3, 'peca', ref, valor]); }
  for (const r of R.redes) { const a = nota(r.replace(/^\//, '')); if (a >= 0 || nota(r) >= 0) l.push([a >= 0 ? a : 2, 'rede', r, '']); }
  l.sort((a, b) => a[0] - b[0] || a[2].length - b[2].length || a[2].localeCompare(b[2], undefined, { numeric: true })); achados = l.slice(0, 14);
  A.replaceChildren(...(achados.length ? achados.map(([, tipo, nome, valor], i) => { const d = el('div', '', null, [el('b', '', nome), el('span', '', valor), el('i', '', tipo === 'peca' ? tr('Componente') : tr('Rede'))]); d.setAttribute('role', 'option'); d.setAttribute('aria-selected', i === 0); d.onpointerdown = (e) => { e.preventDefault(); escolher(i); }; return d; }) : [el('p', '', tr('Nenhum componente ou rede com esse texto.'))]));
  A.hidden = false; $('#b-texto').setAttribute('aria-expanded', 'true');
}
function escolher(i) { const a = achados[i]; if (!a) return; $('#achados').hidden = true; $('#b-texto').value = a[2]; $('#b-texto').blur(); if (a[1] === 'peca') selPeca(a[2], 'busca'); else selRede(a[2], 'busca'); }
function ligarBusca() {
  const I = $('#b-texto'); I.oninput = () => buscar(I.value); I.onfocus = () => { I.select(); buscar(I.value); }; I.onblur = () => { $('#achados').hidden = true; I.setAttribute('aria-expanded', 'false'); };
  I.onkeydown = (e) => {
    if (e.key === 'Enter') { e.preventDefault(); escolher(marcado); } else if (e.key === 'Escape') { e.stopPropagation(); I.value = ''; I.blur(); }
    else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') { e.preventDefault(); if (!achados.length) return; marcado = (marcado + (e.key === 'ArrowDown' ? 1 : achados.length - 1)) % achados.length; [...$('#achados').children].forEach((d, i) => { d.setAttribute('aria-selected', i === marcado); if (i === marcado) d.scrollIntoView({ block: 'nearest' }); }); }
  };
}

// ---------- idioma e configurações ----------
let fixos = null, focoAntes = null;
const IDIOMAS = [['pt', 'Português'], ['en', 'English'], ['de', 'Deutsch'], ['fr', 'Français']];
function textosFixos() {        // os textos do index.html, guardados em português
  const l = [], a = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  while (a.nextNode()) { const x = a.currentNode, s = x.data.trim(); if (s && !['SCRIPT', 'STYLE'].includes(x.parentNode.tagName)) { const [i, f] = x.data.split(s); l.push((c) => { x.data = i + (c[s] ?? s) + (f ?? ''); }); } }
  for (const e of document.querySelectorAll('[title],[placeholder],[aria-label]')) for (const k of ['title', 'placeholder', 'aria-label']) { const s = e.getAttribute(k); if (s) l.push((c) => e.setAttribute(k, c[s] ?? s)); }
  return l;
}
function ligarIdioma(l, cat) { fixos ??= textosFixos(); lingua = l; catalogo = cat; document.documentElement.lang = { pt: 'pt-BR', en: 'en', de: 'de', fr: 'fr' }[l]; for (const f of fixos) f(cat); avisoModelos(); }
async function mudarIdioma(l) {
  $('#recado').hidden = true; const d = await tentar(tr('Aplicando o idioma…'), () => pedir('idioma', { idioma_: l })); if (!d) return;
  opcoes.idioma = l; ligarIdioma(l, d.catalogo); if (!R) return;
  pintarCamadas(); if (!temEsquema) carregarEsquema(true); if (sel?.tipo === 'peca') selPeca(sel.ref, 'recarga'); else if (sel) selRede(sel.ref, 'recarga'); else dadosDaPlaca();
}
async function escala(v) { v = Math.round(Math.min(2, Math.max(.6, v)) * 20) / 20; opcoes.escala = v; await pedir('escala', { valor: v }).catch(() => {}); const o = $('#esc-valor'); if (o) { o.textContent = `${Math.round(v * 100)} %`; $('#esc-barra').value = v * 100; } palco?.medir(); esq?.medir(); for (const nome of NOMES) lugar(nome); }
function janela(titulo, texto) { focoAntes = document.activeElement; $('#achados').hidden = true; const j = $('#janela'); j.replaceChildren(Object.assign(el('h2', '', titulo), { id: 'jan-t' })); if (texto) j.append(el('p', '', texto)); $('#fundo').hidden = false; return j; }
function fechar() { $('#fundo').hidden = true; focoAntes?.focus?.(); }
function configurar() {
  const j = janela(tr('Configurações')), G = el('div', 'form'), campo = (id, nome, ops, v, f, nota) => { const s = el('select'); s.id = id; for (const [a, b] of ops) { const o = el('option', '', b); o.value = a; o.selected = a === v; s.append(o); } s.onchange = () => f(s.value); G.append(el('label', 'campo', null, [el('span', '', nome), s, ...(nota ? [el('small', '', nota)] : [])])); };
  const barra = el('input'); Object.assign(barra, { type: 'range', min: 60, max: 200, step: 5, value: opcoes.escala * 100, id: 'esc-barra' }); barra.setAttribute('aria-label', tr('Escala da interface')); barra.onchange = () => escala(barra.value / 100); barra.oninput = () => { $('#esc-valor').textContent = `${barra.value} %`; };
  const bt = (t, nome, f) => { const b = el('button', 'botao', t); b.type = 'button'; b.title = nome; b.setAttribute('aria-label', nome); b.onclick = f; return b; }, val = el('b', '', `${Math.round(opcoes.escala * 100)} %`); val.id = 'esc-valor';
  G.append(el('div', 'campo', null, [el('span', '', tr('Escala da interface')), el('div', 'escala', null, [bt('−', tr('Diminuir'), () => escala(opcoes.escala - .1)), barra, bt('+', tr('Aumentar'), () => escala(opcoes.escala + .1)), val, bt(tr('Tamanho normal'), tr('Tamanho normal'), () => escala(1))]), el('small', '', tr('Atalhos: Ctrl e +, Ctrl e -, Ctrl e 0.'))]));
  campo('cf-idioma', tr('Idioma'), IDIOMAS, lingua, (v) => { fechar(); mudarIdioma(v).then(configurar); });
  const lug = el('button', 'botao', tr('Devolver os painéis ao lugar de fábrica')); lug.type = 'button'; lug.onclick = () => { for (const nome of NOMES) { opcoes.paineis[nome] = { x: -1, y: -1, aberto: true, recolhido: false }; hud(nome).style.width = hud(nome).style.height = ''; lembrar(nome); } arrumarPaineis(); recado(tr('Painéis no lugar de fábrica.')); };
  G.append(el('div', 'campo', null, [el('span', '', tr('Painéis')), lug]), el('small', 'suave', tr`${NOME} ${versao}. Os arquivos da placa e do esquema são abertos só para leitura.`));
  const ok = el('button', 'botao principal', tr('Fechar')); ok.onclick = fechar; j.append(G, el('div', 'acoes', null, [ok])); ok.focus();
}

// ---------- ligar tudo ----------
function ligar() {
  try { palco = new Palco($('#tela'), (a) => (a.peca ? selPeca(a.peca, 'placa') : a.rede ? selRede(a.rede, 'placa', a) : limpar())); }
  catch { palco = null; $('#sem3d').hidden = false; $('#tela').hidden = true; $('#vistas').hidden = true; }
  ligarEsquema(); ligarCamadas(); ligarPaineis(); ligarBusca();
  $('#b-abrir').onclick = $('#b-abrir2').onclick = () => abrir(); $('#b-config').onclick = configurar;
  addEventListener('keydown', (e) => {
    if (e.ctrlKey && !e.altKey && e.key.toLowerCase() === 'f') { if (R) { e.preventDefault(); $('#b-texto').focus(); } return; }
    if (e.ctrlKey && !e.altKey && e.key.toLowerCase() === 'o') { e.preventDefault(); abrir(); return; }
    if (e.ctrlKey && !e.altKey) { const d = { '+': .1, '=': .1, '-': -.1, 0: 0 }[e.key]; if (d !== undefined) { e.preventDefault(); escala(d ? opcoes.escala + d : 1); } return; }
    if (e.key === 'Escape') { if (!$('#fundo').hidden) fechar(); else if (sel) limpar(); }
  });
  addEventListener('wheel', (e) => { if (e.ctrlKey) { e.preventDefault(); escala(opcoes.escala + (e.deltaY < 0 ? .1 : -.1)); } }, { passive: false, capture: true });
}
function desenharRecentes(l) { $('#recentes').hidden = !l.length; $('#lista-recentes').replaceChildren(...l.map((r) => { const b = el('button', 'botao', r.nome); b.title = r.caminho; b.onclick = () => abrir(r.caminho); return b; })); }
(async () => {
  ouvir((tipo, dado) => {
    if (tipo === 'soltaram') abrir(dado);
    else if (tipo === 'andamento') { if (!$('#espera').hidden) $('#espera-t').textContent = dado; }
    else if (tipo === 'mudou') { if ($('#espera').hidden && R) abrir(dado, true); }
    else if (tipo === 'esquema_mudou') { if (R && temEsquema) carregarEsquema(true).then(() => recado(tr('Esquema atualizado.'))); }
  });
  await Promise.all(['600 20px Inter', '800 44px Inter'].map((f) => document.fonts.load(f))).catch(() => {}); ligar();
  const i = await pedir('inicio'); opcoes = i.opcoes; opcoes.querEsquema = opcoes.esquema; versao = i.versao; ligarIdioma(opcoes.idioma, i.catalogo); if (palco) palco.cor = opcoes.cor;
  pedir('registrar', { texto: `GPU ${palco ? palco.gpu() : 'sem 3D'}; escala ${devicePixelRatio}` }).catch(() => {});
  desenharRecentes(i.recentes);
  // para os testes e para quem depura pela linha de comando
  window.bord = { abrir, selPeca, selRede, limpar, voltar, verEsquema, configurar, mudarIdioma, escala, abrirPainel, fechar, pedir, get esq() { return esq; }, get palco() { return palco; }, get R() { return R; }, get sel() { return sel; }, get opcoes() { return opcoes; }, get tempos() { return tempos; } };
  if (i.abrir) abrir(i.abrir);
})();
