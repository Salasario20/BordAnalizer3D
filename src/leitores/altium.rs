//! Lê placas do Altium Designer (.PcbDoc), e dos parentes CircuitStudio, CircuitMaker e SOLIDWORKS PCB, sem precisar deles.
//!
//! O arquivo é um "arquivo dentro do arquivo" (OLE): cada tipo de objeto tem a sua gaveta, com registros binários.
//! As medidas vêm em 1/10000 de mil. Só leitura.

use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::Path;
use std::sync::OnceLock;

use regex::Regex;
use sha2::{Digest, Sha256};

use crate::erro::{Erro, Res};
use crate::geo::{self, circulo, ret_redondo, Area, P};
use crate::leitores::kicad::escrever;
use crate::modelo::{Camada, Furo, Malha, Modelo3d, Pad, Peca, Placa, Trilha};
use crate::sexpr::No as Lista;
use crate::{erro, t};

/// mm por unidade do Altium
pub const U: f64 = 2.54e-6;
const NENHUM: usize = 0xFFFF;
const TOPO: i64 = 1;
const BASE: i64 = 32;
const PLANO1: i64 = 39;
const PLANO16: i64 = 54;
const MULTI: i64 = 74;

fn seri(c: i64) -> Option<&'static str> {
    match c { 33 => Some("topo"), 34 => Some("base"), _ => None }
}

fn plano(c: i64) -> bool {
    (PLANO1..=PLANO16).contains(&c)
}

pub type Props = HashMap<String, String>;

fn cp1252(b: &[u8]) -> String {
    encoding_rs::WINDOWS_1252.decode(b).0.into_owned()
}

/// |CHAVE=valor|CHAVE=valor| -> dicionário. Quando existe a versão em UTF-8 da chave, ela vale.
pub fn props(b: &[u8]) -> Props {
    let fim = b.iter().rposition(|c| !matches!(c, 0 | b'\r' | b'\n')).map_or(0, |i| i + 1);
    let mut d = Props::new();
    let apara = |s: String| s.trim_matches(['\r', '\n', '\0']).to_string();
    for x in b[..fim].split(|c| *c == b'|') {
        let Some(i) = x.iter().position(|c| *c == b'=') else { continue };
        let k: String = x[..i].iter().map(|c| *c as char).collect::<String>().trim().to_uppercase();
        let v = &x[i + 1..];
        if let Some(sem) = k.strip_prefix("%UTF8%") {
            d.insert(sem.to_string(), apara(String::from_utf8_lossy(v).into_owned()));
        } else {
            d.entry(k).or_insert_with(|| apara(cp1252(v)));
        }
    }
    d
}

/// "10mil", "0.5mm": milímetros. Sem unidade, vale mil.
pub fn mm(texto: Option<&String>, padrao: f64) -> f64 {
    static R: OnceLock<Regex> = OnceLock::new();
    let r = R.get_or_init(|| Regex::new(r"(?i)^\s*(-?[\d.]+(?:E[+-]?\d+)?)\s*(mil|mi|mm)?").unwrap());
    let Some(m) = texto.and_then(|x| r.captures(x)) else { return padrao };
    let k = if m.get(2).map_or(false, |u| u.as_str().eq_ignore_ascii_case("mm")) { 1.0 } else { 0.0254 };
    m[1].parse::<f64>().map(|v| v * k).unwrap_or(padrao)
}

pub fn f(texto: Option<&String>, padrao: f64) -> f64 {
    texto.and_then(|x| x.trim().parse().ok()).unwrap_or(padrao)
}

fn cortado() -> Erro {
    erro!("O arquivo do Altium está truncado.")
}

/// Anda pelos bytes de um registro.
pub struct Fita<'a> {
    pub b: &'a [u8],
    pub i: usize,
    pub fim: usize,
}

impl<'a> Fita<'a> {
    pub fn nova(b: &'a [u8]) -> Self {
        Fita { b, i: 0, fim: b.len() }
    }
    fn pega(&mut self, n: usize) -> Res<&'a [u8]> {
        if self.i + n > self.fim {
            return Err(cortado());
        }
        let v = &self.b[self.i..self.i + n];
        self.i += n;
        Ok(v)
    }
    pub fn u8(&mut self) -> Res<u8> {
        Ok(self.pega(1)?[0])
    }
    pub fn u16(&mut self) -> Res<u16> {
        Ok(u16::from_le_bytes(self.pega(2)?.try_into().unwrap()))
    }
    pub fn u32(&mut self) -> Res<u32> {
        Ok(u32::from_le_bytes(self.pega(4)?.try_into().unwrap()))
    }
    pub fn i32(&mut self) -> Res<i32> {
        Ok(i32::from_le_bytes(self.pega(4)?.try_into().unwrap()))
    }
    pub fn f64(&mut self) -> Res<f64> {
        Ok(f64::from_le_bytes(self.pega(8)?.try_into().unwrap()))
    }
    pub fn pula(&mut self, n: usize) {
        self.i += n;
    }
    pub fn resta(&self) -> usize {
        self.fim.saturating_sub(self.i)
    }
    /// Próximo pedaço, precedido do tamanho.
    pub fn bloco(&mut self) -> Res<Fita<'a>> {
        let n = (self.u32()? & 0xFF_FFFF) as usize;
        if self.i + n > self.fim {
            return Err(cortado());
        }
        let r = Fita { b: self.b, i: self.i, fim: self.i + n };
        self.i += n;
        Ok(r)
    }
    pub fn resto(&self) -> &'a [u8] {
        if self.i >= self.fim { &[] } else { &self.b[self.i..self.fim] }
    }
    fn i32s(&mut self, n: usize) -> Res<Vec<i64>> {
        (0..n).map(|_| self.i32().map(|v| v as i64)).collect()
    }
    fn u8s(&mut self, n: usize) -> Res<Vec<i64>> {
        Ok(self.pega(n)?.iter().map(|v| *v as i64).collect())
    }
}

/// Do ângulo a0 ao a1, em graus, no sentido anti-horário.
fn arco_pts(cx: f64, cy: f64, r: f64, a0: f64, a1: f64) -> Vec<P> {
    let mut v = (a1 - a0).rem_euclid(360.0);
    if v == 0.0 {
        v = 360.0;
    }
    let n = ((v / 8.0) as usize + 1).clamp(2, 96);
    (0..=n).map(|i| {
        let a = (a0 + v * i as f64 / n as f64).to_radians();
        [cx + r * a.cos(), cy + r * a.sin()]
    }).collect()
}

/// Um canto do contorno: (redondo, x, y, cx, cy, raio, a0, a1).
type Vertice = (bool, f64, f64, f64, f64, f64, f64, f64);

/// Contorno com cantos em arco.
fn vertices(vs: &[Vertice]) -> Vec<P> {
    let d = |a: P, b: P| (a[0] - b[0]).hypot(a[1] - b[1]);
    let mut pts: Vec<P> = vec![];
    for &(red, x, y, cx, cy, r, a0, a1) in vs {
        if red && r > 0.0 {
            let mut arco = arco_pts(cx, cy, r, a0, a1);
            // o arco pode estar guardado ao contrário do sentido do contorno
            let ref_ = pts.last().copied().unwrap_or([x, y]);
            if d(arco[arco.len() - 1], ref_) < d(arco[0], ref_) {
                arco.reverse();
            }
            pts.extend(arco);
        } else {
            pts.push([x, y]);
        }
    }
    if pts.len() > 1 && d(pts[0], pts[pts.len() - 1]) < 1e-6 {
        pts.pop();
    }
    pts
}

/// As gavetas do arquivo OLE, pelo nome em minúsculas.
pub struct Gavetas {
    arq: cfb::CompoundFile<std::fs::File>,
    nomes: HashMap<String, std::path::PathBuf>,
}

impl Gavetas {
    pub fn abrir(caminho: &str) -> Option<Self> {
        let arq = cfb::open(caminho).ok()?;
        let nomes = arq.walk().filter(|e| e.is_stream()).map(|e| (e.path().to_string_lossy().replace('\\', "/").trim_start_matches('/').to_lowercase(), e.path().to_path_buf())).collect();
        Some(Gavetas { arq, nomes })
    }
    pub fn tem(&self, nome: &str) -> bool {
        self.nomes.contains_key(&nome.to_lowercase())
    }
    pub fn ler(&mut self, nome: &str) -> Vec<u8> {
        let Some(p) = self.nomes.get(&nome.to_lowercase()).cloned() else { return vec![] };
        let mut v = vec![];
        if let Ok(mut s) = self.arq.open_stream(&p) {
            if s.read_to_end(&mut v).is_err() {
                v.clear();
            }
        }
        v
    }
    pub fn dados(&mut self, nome: &str) -> Vec<u8> {
        self.ler(&format!("{nome}/data"))
    }
    /// Lista de dicionários de uma gaveta de texto.
    pub fn lista(&mut self, nome: &str, pula: usize) -> Res<Vec<Props>> {
        let b = self.dados(nome);
        let mut fita = Fita::nova(&b);
        let mut saida = vec![];
        while fita.resta() >= 4 + pula {
            fita.pula(pula);
            saida.push(props(fita.bloco()?.resto()));
        }
        Ok(saida)
    }
}

pub fn eh_ole(caminho: &str) -> bool {
    let mut b = [0u8; 8];
    std::fs::File::open(caminho).and_then(|mut a| a.read_exact(&mut b)).is_ok() && b == [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]
}

pub fn ler_altium(caminho: &str, pasta: Option<&str>) -> Res<Placa> {
    let nome = Path::new(caminho).file_name().map(|x| x.to_string_lossy().into_owned()).unwrap_or_default();
    if !eh_ole(caminho) {
        let mut ini = vec![0u8; 200];
        let n = std::fs::File::open(caminho).and_then(|mut a| a.read(&mut ini)).map_err(|e| erro!("Não foi possível abrir {0} ({1}).", nome, crate::abrir::motivo(&e)))?;
        ini.truncate(n);
        let tem = |b: &[u8], x: &[u8]| b.windows(x.len()).any(|w| w == x);
        if tem(&ini, b"|RECORD=") || tem(&ini[..ini.len().min(40)], b"PCB") {
            return Err(erro!("{0} está no formato antigo de texto (ASCII). No Altium, use File > Save As e escolha PCB Binary Files.", nome));
        }
        return Err(erro!("{0} não é uma placa do Altium.", nome));
    }
    let gavetas = Gavetas::abrir(caminho).ok_or_else(|| erro!("Não foi possível abrir {0} ({1}).", nome, t!("arquivo corrompido")))?;
    let incompleto = || erro!("{0} está incompleto ou em uma versão do Altium não suportada. Exporte em IPC-2581 ou ODB++ e abra esse arquivo.", nome);
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| Altium::novo(gavetas, caminho, pasta).montar())) {
        Ok(r) => r,
        Err(_) => Err(incompleto()),
    }
}

/// O que atravessa a placa e abre buraco nos planos: (rede, x, y, raio, componente, pino).
type Anti = (String, f64, f64, f64, String, String);

struct Altium {
    o: Gavetas,
    caminho: String,
    pasta: Option<String>,
    avisos: Vec<String>,
    nomes: HashMap<i64, String>,
    ordem: Vec<i64>,
    camadas: Vec<Camada>,
    placa_esp: f64,
    redes: Vec<String>,
    chave: Vec<String>,
    com_desenho: HashMap<usize, Vec<P>>,
    ligados: Vec<(String, Vec<(String, String)>)>,
    trilhas: Vec<Trilha>,
    pads: Vec<Pad>,
    malhas: Vec<Malha>,
    furos: Vec<Furo>,
    seri: Vec<(&'static str, f64, Vec<P>)>,
    tinta: Vec<(&'static str, Vec<P>)>,
    recortes: Vec<Vec<P>>,
    riscos: HashMap<i64, Vec<geo::Poligono>>,
    anti: Vec<Anti>,
    no_plano: HashMap<i64, Vec<(String, Vec<P>)>>,
}

struct Regiao {
    cam: i64,
    /// -1 para recorte da placa
    tipo: i64,
    guarda: u8,
    rede: String,
    pol: usize,
    pts: Vec<P>,
    furos: Vec<Vec<P>>,
}

impl Altium {
    fn novo(o: Gavetas, caminho: &str, pasta: Option<&str>) -> Self {
        Altium {
            o, caminho: caminho.to_string(), pasta: pasta.map(String::from), avisos: vec![], nomes: HashMap::new(), ordem: vec![], camadas: vec![], placa_esp: 0.0, redes: vec![], chave: vec![],
            com_desenho: HashMap::new(), ligados: vec![], trilhas: vec![], pads: vec![], malhas: vec![], furos: vec![], seri: vec![], tinta: vec![], recortes: vec![], riscos: HashMap::new(), anti: vec![], no_plano: HashMap::new(),
        }
    }

    /// Registros binários: um byte com o tipo e um ou mais blocos. Devolve os limites de cada bloco dentro de `b`.
    fn registros<'b>(nome: &str, b: &'b [u8], tipo: u8, blocos: usize) -> Res<Vec<Vec<Fita<'b>>>> {
        let mut fita = Fita::nova(b);
        let mut saida = vec![];
        while fita.resta() >= 5 {
            if fita.u8()? != tipo {
                return Err(erro!("A seção {0} do arquivo do Altium não pôde ser interpretada.", nome));
            }
            saida.push((0..blocos).map(|_| fita.bloco()).collect::<Res<Vec<_>>>()?);
        }
        Ok(saida)
    }

    // ---------- camadas ----------
    /// Segue a corrente de camadas: topo -> ... -> base.
    fn empilhamento(&mut self, p: &Props) {
        let (mut seq, mut i) = (vec![], TOPO);
        while i != 0 && !seq.contains(&i) && seq.len() < 80 {
            seq.push(i);
            i = f(p.get(&format!("LAYER{i}NEXT")), 0.0) as i64;
        }
        if !seq.contains(&BASE) {
            seq = vec![TOPO, BASE];
        }
        let mut usados = HashSet::new();
        let ou = |v: f64, d: f64| if v == 0.0 { d } else { v };
        for (k, i) in seq.iter().enumerate() {
            let mut n = p.get(&format!("LAYER{i}NAME")).filter(|x| !x.is_empty()).cloned().unwrap_or_else(|| format!("Camada {i}"));
            while usados.contains(&n) {
                n += " (2)";
            }
            usados.insert(n.clone());
            self.nomes.insert(*i, n.clone());
            self.camadas.push(Camada::cobre(n, ou(mm(p.get(&format!("LAYER{i}COPTHICK")), 0.0356), 0.0356)));
            if k < seq.len() - 1 {
                let material = p.get(&format!("LAYER{i}DIELMATERIAL")).filter(|x| !x.is_empty()).cloned().unwrap_or_else(|| "FR-4".into());
                self.camadas.push(Camada::isolante(format!("isolante {}", k + 1), ou(mm(p.get(&format!("LAYER{i}DIELHEIGHT")), 0.2), 0.2), Some(ou(f(p.get(&format!("LAYER{i}DIELCONST")), 4.5), 4.5)), material));
            }
        }
        self.ordem = seq;
        self.placa_esp = self.camadas.iter().map(|c| c.espessura).sum();
    }

    /// Nomes das camadas de cobre de um objeto.
    fn cobres(&self, camada: i64) -> Vec<String> {
        if camada == MULTI {
            return self.ordem.iter().filter(|i| !plano(**i)).map(|i| self.nomes[i].clone()).collect();
        }
        self.nomes.get(&camada).cloned().into_iter().collect()
    }

    fn rede(&self, i: usize) -> String {
        self.redes.get(i).cloned().unwrap_or_default()
    }

    // ---------- montagem ----------
    fn montar(mut self) -> Res<Placa> {
        let mut p = Props::new();
        for b in self.o.lista("Board6", 0)? {
            for (k, v) in b {
                p.entry(k).or_insert(v);
            }
        }
        if p.is_empty() {
            return Err(erro!("Este arquivo do Altium não contém placa. Se for um esquema ou uma biblioteca, abra o .PcbDoc do projeto."));
        }
        self.empilhamento(&p);
        self.redes = self.o.lista("Nets6", 0)?.into_iter().map(|n| n.get("NAME").cloned().unwrap_or_default()).collect();
        let comps = self.o.lista("Components6", 0)?;
        let (refs, valores) = self.textos(&comps)?;
        self.chaves(&comps, &refs);
        let contorno = self.contorno(&p)?;
        self.ler_trilhas()?;
        self.ler_pads()?;
        self.ler_vias()?;
        self.ler_malhas()?;
        self.planos(&p, &contorno);
        let pecas = self.pecas(&comps, &valores)?;
        if self.trilhas.is_empty() && self.pads.is_empty() {
            return Err(erro!("Esta placa ainda não tem trilhas nem componentes."));
        }
        let nome = Path::new(&self.caminho).file_stem().map(|x| x.to_string_lossy().into_owned()).unwrap_or_default();
        Ok(Placa { nome, caminho: self.caminho, camadas: self.camadas, espessura: self.placa_esp, contorno, trilhas: self.trilhas, pads: self.pads, malhas: self.malhas, furos: self.furos, pecas, serigrafia: self.seri, avisos: self.avisos, recortes: self.recortes, tinta: self.tinta, ..Default::default() })
    }

    fn contorno(&self, p: &Props) -> Res<Vec<P>> {
        let mut vs: Vec<Vertice> = vec![];
        let mut i = 0;
        while p.contains_key(&format!("VX{i}")) && p.contains_key(&format!("VY{i}")) {
            let g = |k: &str| mm(p.get(&format!("{k}{i}")), 0.0);
            vs.push((f(p.get(&format!("KIND{i}")), 0.0) != 0.0, g("VX"), g("VY"), g("CX"), g("CY"), g("R"), f(p.get(&format!("SA{i}")), 0.0), f(p.get(&format!("EA{i}")), 0.0)));
            i += 1;
        }
        let pts = vertices(&vs);
        let maior = if pts.len() >= 3 { geo::de_contorno(&pts, &[]).into_iter().max_by(|a, b| geo::area_do_poligono(a).partial_cmp(&geo::area_do_poligono(b)).unwrap()) } else { None };
        match maior {
            Some(a) if geo::area_do_poligono(&a) >= 1.0 => Ok(a.into_iter().next().unwrap()),
            _ => Err(erro!("O arquivo do Altium não traz o contorno da placa.")),
        }
    }

    /// Letreiros da serigrafia, e o nome e o valor que cada componente mostra.
    fn textos(&mut self, comps: &[Props]) -> Res<(HashMap<usize, String>, HashMap<usize, String>)> {
        let mut largos: HashMap<u32, String> = HashMap::new();
        let bruto = self.o.dados("WideStrings6");
        let mut fita = Fita::nova(&bruto);
        while fita.resta() >= 8 {
            let (i, n) = (fita.u32()?, fita.u32()? as usize);
            if n > fita.resta() {
                break;
            }
            let u: Vec<u16> = fita.b[fita.i..fita.i + n].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
            largos.insert(i, String::from_utf16_lossy(&u).trim_end_matches('\0').to_string());
            fita.pula(n);
        }
        let (mut refs, mut vals) = (HashMap::new(), HashMap::new());
        let dados = self.o.dados("Texts6");
        for mut r in Self::registros("Texts6", &dados, 5, 2)? {
            let b = r.pop().unwrap();
            let mut a = r.pop().unwrap();
            let cam = a.u8()? as i64;
            a.pula(6);
            let c = a.u16()? as usize;
            a.pula(4);
            let (x, y, h) = (a.i32()? as f64, a.i32()? as f64, a.i32()? as f64);
            a.u16()?;
            let (giro, esp, larg) = (a.f64()?, a.u8()?, a.i32()? as f64);
            let (mut coment, mut desig, mut texto) = (false, false, None);
            if a.resta() >= 80 {
                coment = a.u8()? != 0;
                desig = a.u8()? != 0;
                a.pula(4 + 64 + 1 + 4);
                texto = largos.get(&a.u32()?).cloned();
            }
            let texto = texto.unwrap_or_else(|| {
                let r = b.resto();
                if r.is_empty() { String::new() } else { cp1252(&r[1..(1 + r[0] as usize).min(r.len())]) }
            });
            let texto = texto.replace("\r\n", "\n").trim().to_string();
            if c < comps.len() {
                if desig && !texto.is_empty() && !texto.starts_with('.') {
                    refs.insert(c, texto.clone());
                }
                if coment && !texto.is_empty() && !texto.starts_with(['.', '=', '*']) {
                    vals.insert(c, texto.clone());
                }
                if desig && comps[c].get("NAMEON").map(|s| s.as_str()) == Some("FALSE") || coment && comps[c].get("COMMENTON").map(|s| s.as_str()) != Some("TRUE") {
                    continue;
                }
            }
            let alt = h * U;
            if let Some(lado) = seri(cam) {
                if alt > 0.0 && alt < 30.0 && !texto.is_empty() && !texto.starts_with(['.', '\'']) && !texto.ends_with(['.', '\'']) && texto.chars().count() < 200 {
                    let txt = |s: &str| Lista::T(s.to_string().into());
                    let mut justifica = vec![txt("justify"), txt("left"), txt("bottom")];
                    if esp != 0 {
                        justifica.push(txt("mirror"));
                    }
                    let no = Lista::L(vec![txt("t"), Lista::L(vec![
                        txt("effects"),
                        Lista::L(vec![txt("font"), Lista::L(vec![txt("size"), txt(&alt.to_string()), txt(&(alt * 0.85).to_string())]), Lista::L(vec![txt("thickness"), txt(&(larg * U).max(0.08).to_string())])]),
                        Lista::L(justifica),
                    ])]);
                    let (tr, e) = escrever(&texto, x * U, y * U, giro, &no);
                    self.seri.extend(tr.into_iter().filter(|q| q.len() > 1).map(|q| (lado, e.max(0.08), q)));
                }
            }
        }
        Ok((refs, vals))
    }

    /// Nome único de cada componente. O texto da placa vale mais que o do esquema (a pessoa pode ter renumerado).
    fn chaves(&mut self, comps: &[Props], refs: &HashMap<usize, String>) {
        let mut usados = HashSet::new();
        for (i, c) in comps.iter().enumerate() {
            let r = refs.get(&i).cloned().or_else(|| c.get("SOURCEDESIGNATOR").filter(|x| !x.is_empty()).cloned()).unwrap_or_else(|| format!("PECA{}", i + 1));
            let (mut k, mut n) = (2, r.clone());
            while usados.contains(&n) {
                n = format!("{r}#{k}");
                k += 1;
            }
            usados.insert(n.clone());
            self.chave.push(n);
        }
    }

    fn poe(&mut self, cam: i64, rede: &str, comp: usize, pts: &[P], w: f64) {
        if let Some(lado) = seri(cam) {
            if pts.len() > 1 {
                self.seri.push((lado, w.max(0.05), pts.to_vec()));
            }
            if comp < self.chave.len() {
                self.com_desenho.entry(comp).or_default().extend_from_slice(pts);
            }
            return;
        }
        if plano(cam) || w <= 0.0 {
            return;
        }
        for c in self.cobres(cam) {
            self.trilhas.extend(pts.windows(2).map(|ab| Trilha { camada: c.clone(), rede: rede.to_string(), x1: ab[0][0], y1: ab[0][1], x2: ab[1][0], y2: ab[1][1], largura: w }));
        }
    }

    fn ler_trilhas(&mut self) -> Res<()> {
        // traços em camada de plano: ali eles são cortes, não cobre
        let dados = self.o.dados("Tracks6");
        for mut r in Self::registros("Tracks6", &dados, 4, 1)? {
            let fi = &mut r[0];
            let (cam, fl, guarda, rede, _pol, comp) = (fi.u8()? as i64, fi.u8()?, fi.u8()?, fi.u16()? as usize, fi.u16()?, fi.u16()? as usize);
            fi.pula(4);
            let (x1, y1, x2, y2, w) = (fi.i32()? as f64, fi.i32()? as f64, fi.i32()? as f64, fi.i32()? as f64, fi.i32()? as f64);
            let pts = [[x1 * U, y1 * U], [x2 * U, y2 * U]];
            if guarda == 2 || fl & 2 != 0 {
                continue;
            }
            if plano(cam) {
                self.riscos.entry(cam).or_default().push(vec![geo::capsula(pts[0], pts[1], (w * U / 2.0).max(0.01) * 2.0, 8)]);
            }
            let rede = self.rede(rede);
            self.poe(cam, &rede, comp, &pts, w * U);
        }
        let dados = self.o.dados("Arcs6");
        for mut r in Self::registros("Arcs6", &dados, 1, 1)? {
            let fi = &mut r[0];
            let (cam, fl, guarda, rede, _pol, comp) = (fi.u8()? as i64, fi.u8()?, fi.u8()?, fi.u16()? as usize, fi.u16()?, fi.u16()? as usize);
            fi.pula(4);
            let (cx, cy, raio) = (fi.i32()? as f64, fi.i32()? as f64, fi.i32()? as f64);
            let (a0, a1, w) = (fi.f64()?, fi.f64()?, fi.i32()? as f64);
            if guarda == 2 || fl & 2 != 0 || raio <= 0.0 {
                continue;
            }
            let pts = arco_pts(cx * U, cy * U, raio * U, a0, a1);
            if plano(cam) {
                self.riscos.entry(cam).or_default().extend(geo::traco(&pts, (w * U / 2.0).max(0.01) * 2.0));
            }
            let rede = self.rede(rede);
            self.poe(cam, &rede, comp, &pts, w * U);
        }
        let dados = self.o.dados("Fills6");
        for mut r in Self::registros("Fills6", &dados, 6, 1)? {
            let fi = &mut r[0];
            let (cam, _fl, guarda, rede) = (fi.u8()? as i64, fi.u8()?, fi.u8()?, fi.u16()? as usize);
            fi.pula(2);
            let _comp = fi.u16()?;
            fi.pula(4);
            let (x1, y1, x2, y2, giro) = (fi.i32()? as f64, fi.i32()? as f64, fi.i32()? as f64, fi.i32()? as f64, fi.f64()?);
            if guarda == 2 {
                continue;
            }
            let (cx, cy) = ((x1 + x2) / 2.0 * U, (y1 + y2) / 2.0 * U);
            let (s, c) = giro.to_radians().sin_cos();
            let (a, b) = ((x2 - x1) / 2.0 * U, (y2 - y1) / 2.0 * U);
            let pts: Vec<P> = [[-a, -b], [a, -b], [a, b], [-a, b]].iter().map(|q| [cx + q[0] * c - q[1] * s, cy + q[0] * s + q[1] * c]).collect();
            if let Some(lado) = seri(cam) {
                self.tinta.push((lado, pts.clone()));
            }
            if !plano(cam) {
                for n in self.cobres(cam) {
                    self.malhas.push(Malha { camada: n, rede: self.rede(rede), pontos: pts.clone(), recortes: vec![] });
                }
            }
        }
        Ok(())
    }

    fn ligar(&mut self, dono: &str, pino: &str, rede: &str) {
        let l = match self.ligados.iter().position(|x| x.0 == dono) {
            Some(i) => &mut self.ligados[i].1,
            None => {
                self.ligados.push((dono.to_string(), vec![]));
                &mut self.ligados.last_mut().unwrap().1
            }
        };
        if !l.iter().any(|x| x.0 == pino) {
            l.push((pino.to_string(), rede.to_string()));
        }
    }

    fn ler_pads(&mut self) -> Res<()> {
        let dados = self.o.dados("Pads6");
        for mut blocos in Self::registros("Pads6", &dados, 2, 6)? {
            let r = blocos[0].resto();
            let pino = if r.is_empty() { String::new() } else { cp1252(&r[1..(1 + r[0] as usize).min(r.len())]).trim().to_string() };
            let mut g = blocos.pop().unwrap();
            let fi = &mut blocos[4];
            let (cam, _, _, rede) = (fi.u8()? as i64, fi.u8()?, fi.u8()?, fi.u16()? as usize);
            fi.pula(2);
            let comp = fi.u16()? as usize;
            fi.pula(4);
            let v = fi.i32s(9)?;
            let (x, y, tx, ty, mx, my, bx, by, furo) = (v[0], v[1], v[2], v[3], v[4], v[5], v[6], v[7], v[8]);
            let (st, sm, sb) = (fi.u8()? as i64, fi.u8()? as i64, fi.u8()? as i64);
            let (giro, metal) = (fi.f64()?, fi.u8()? != 0);
            fi.pula(1);
            let modo = fi.u8()?;
            let (mut alt, mut canto, mut rasgo, mut dx, mut dy) = (vec![0i64; 32], vec![0i64; 32], 0i64, vec![0i64; 32], vec![0i64; 32]);
            let mut meio: Option<(Vec<i64>, Vec<i64>, Vec<i64>)> = None;
            let mut forma_furo = 0;
            if g.resta() >= 596 {
                let (ix, iy, ish) = (g.i32s(29)?, g.i32s(29)?, g.u8s(29)?);
                g.pula(1);
                forma_furo = g.u8()?;
                rasgo = g.i32()? as i64;
                let _rrot = g.f64()?;
                dx = g.i32s(32)?;
                dy = g.i32s(32)?;
                g.pula(1);
                alt = g.u8s(32)?;
                canto = g.u8s(32)?;
                meio = Some((ix, iy, ish));
            }
            let (px, py, n) = (x as f64 * U, y as f64 * U, self.rede(rede));
            let dono = if comp < self.chave.len() { self.chave[comp].clone() } else { String::new() };
            if !dono.is_empty() || comp < self.chave.len() {
                self.ligar(&dono, &pino, &n);
            }
            if furo > 0 {
                let tipo = if !metal { "NONPLATED" } else if forma_furo == 2 && rasgo as f64 > furo as f64 * 1.02 { "RASGO" } else { "PLATED" };
                self.furos.push(Furo { x: px, y: py, diametro: furo as f64 * U, tipo: tipo.into(), rede: n.clone() });
                self.anti.push((if metal { n.clone() } else { String::new() }, px, py, furo.max(rasgo) as f64 * U / 2.0, dono.clone(), pino.clone()));
            }
            if !metal && tx.max(ty) as f64 <= furo as f64 * 1.01 {
                continue; // furo de fixação, sem cobre
            }
            let lista: Vec<i64> = if cam == MULTI { self.ordem.iter().filter(|i| !plano(**i)).cloned().collect() } else if self.nomes.contains_key(&cam) { vec![cam] } else { vec![] };
            for c in lista {
                let mut k = if c == TOPO { 0 } else if c == BASE { 31 } else { (c - 1) as usize };
                let (mut w, mut h, mut s) = if c == TOPO || modo == 0 { (tx, ty, st) } else if c == BASE { (bx, by, sb) } else { (mx, my, sm) };
                if let (2, Some(m), false) = (modo, &meio, c == TOPO || c == BASE) {
                    let i = (c - 2) as usize;
                    if i < 29 {
                        (w, h, s) = (m.0[i], m.1[i], m.2[i]);
                    }
                }
                if modo == 0 {
                    k = 0;
                }
                let (w, h) = (w as f64 * U, h as f64 * U);
                if w <= 0.0 || h <= 0.0 {
                    continue;
                }
                let k = k.min(31);
                let pts: Vec<P> = if s == 1 && alt[k] == 9 {
                    ret_redondo(w, h, w.min(h) / 2.0 * canto[k] as f64 / 100.0, 4)
                } else if s == 1 {
                    if (w - h).abs() < 1e-4 { circulo(w, 20) } else { ret_redondo(w, h, w.min(h) / 2.0, 6) }
                } else if s == 3 {
                    let q = w.min(h) / 4.0;
                    let (a, b) = (w / 2.0, h / 2.0);
                    vec![[a - q, -b], [a, q - b], [a, b - q], [a - q, b], [q - a, b], [-a, b - q], [-a, q - b], [q - a, -b]]
                } else {
                    ret_redondo(w, h, 0.0, 4)
                };
                let (se, co) = giro.to_radians().sin_cos();
                let (ox, oy) = (dx[k] as f64 * U, dy[k] as f64 * U);
                self.pads.push(Pad { camada: self.nomes[&c].clone(), rede: n.clone(), x: px, y: py, contorno: pts.iter().map(|q| [px + (q[0] + ox) * co - (q[1] + oy) * se, py + (q[0] + ox) * se + (q[1] + oy) * co]).collect(), peca: dono.clone(), pino: pino.clone() });
            }
        }
        Ok(())
    }

    fn ler_vias(&mut self) -> Res<()> {
        let dados = self.o.dados("Vias6");
        for mut r in Self::registros("Vias6", &dados, 3, 1)? {
            let fi = &mut r[0];
            fi.pula(3);
            let n = self.rede(fi.u16()? as usize);
            fi.pula(8);
            let (x, y, d, furo) = (fi.i32()? as f64, fi.i32()? as f64, fi.i32()? as f64, fi.i32()? as f64);
            let (a, b) = (fi.u8()? as i64, fi.u8()? as i64);
            let (px, py) = (x * U, y * U);
            let (a, b) = (if self.ordem.contains(&a) { a } else { TOPO }, if self.ordem.contains(&b) { b } else { BASE });
            let pos = |c: i64| self.ordem.iter().position(|o| *o == c).unwrap_or(0);
            let (i, j) = (pos(a).min(pos(b)), pos(a).max(pos(b)));
            let forma: Vec<P> = circulo(d * U, 16).into_iter().map(|q| [px + q[0], py + q[1]]).collect();
            for c in self.ordem[i..=j].iter().filter(|c| !plano(**c)) {
                self.pads.push(Pad { camada: self.nomes[c].clone(), rede: n.clone(), x: px, y: py, contorno: forma.clone(), peca: String::new(), pino: String::new() });
            }
            self.furos.push(Furo { x: px, y: py, diametro: furo * U, tipo: "VIA".into(), rede: n.clone() });
            self.anti.push((n, px, py, furo * U / 2.0, String::new(), String::new()));
        }
        Ok(())
    }

    fn regiao(&self, fi: &mut Fita, estendida: bool) -> Res<Regiao> {
        let (cam, _, guarda, rede, pol, _comp) = (fi.u8()? as i64, fi.u8()?, fi.u8()?, fi.u16()? as usize, fi.u16()? as usize, fi.u16()?);
        fi.pula(5);
        let nf = fi.u16()?;
        fi.pula(2);
        let p = props(fi.bloco()?.resto());
        let n = fi.u32()? as usize + usize::from(estendida);
        if n * 16 > fi.resta() + 64 {
            return Err(cortado());
        }
        let pts = if estendida {
            let mut vs: Vec<Vertice> = Vec::with_capacity(n);
            for _ in 0..n {
                let red = fi.u8()? != 0;
                let (x, y, cx, cy, r) = (fi.i32()? as f64, fi.i32()? as f64, fi.i32()? as f64, fi.i32()? as f64, fi.i32()? as f64);
                vs.push((red, x * U, y * U, cx * U, cy * U, r * U, fi.f64()?, fi.f64()?));
            }
            vertices(&vs)
        } else {
            (0..n).map(|_| Ok([fi.f64()? * U, fi.f64()? * U])).collect::<Res<Vec<P>>>()?
        };
        let mut furos = vec![];
        for _ in 0..nf {
            let m = fi.u32()? as usize;
            if m * 16 > fi.resta() {
                return Err(cortado());
            }
            let q = (0..m).map(|_| Ok([fi.f64()? * U, fi.f64()? * U])).collect::<Res<Vec<P>>>()?;
            if q.len() >= 3 {
                furos.push(q);
            }
        }
        let tipo = if p.get("ISBOARDCUTOUT").map(|s| s.as_str()) == Some("TRUE") { -1 } else { f(p.get("KIND"), 0.0) as i64 };
        Ok(Regiao { cam, tipo, guarda, rede: self.rede(rede), pol, pts, furos })
    }

    /// O preenchimento dos planos de cobre está em Regions6; as áreas desenhadas à mão, em ShapeBasedRegions6.
    fn ler_malhas(&mut self) -> Res<()> {
        let donos: Vec<String> = self.o.lista("Polygons6", 0)?.iter().map(|q| self.rede(f(q.get("NET"), NENHUM as f64) as usize)).collect();
        let mut cheias = HashSet::new();
        let tem_forma = !self.o.dados("ShapeBasedRegions6").is_empty();
        for (nome, est) in [("Regions6", false), ("ShapeBasedRegions6", true)] {
            let dados = self.o.dados(nome);
            for mut r in Self::registros(nome, &dados, 11, 1)? {
                let Regiao { cam, tipo, guarda, mut rede, pol, pts, furos } = self.regiao(&mut r[0], est)?;
                if pts.len() < 3 || guarda == 2 {
                    continue;
                }
                if tipo == -1 {
                    if est || !tem_forma {
                        self.recortes.push(pts);
                    }
                    continue;
                }
                if tipo != 0 {
                    continue;
                }
                if pol != NENHUM {
                    if est {
                        continue;
                    }
                    if rede.is_empty() {
                        rede = donos.get(pol).cloned().unwrap_or_default();
                    }
                    cheias.insert(pol);
                } else if !est && tem_forma {
                    continue;
                }
                if let Some(lado) = seri(cam) {
                    self.tinta.push((lado, pts));
                } else if plano(cam) {
                    self.no_plano.entry(cam).or_default().push((rede, pts));
                } else if self.nomes.contains_key(&cam) || cam == MULTI {
                    for c in self.cobres(cam) {
                        self.malhas.push(Malha { camada: c, rede: rede.clone(), pontos: pts.clone(), recortes: furos.clone() });
                    }
                }
            }
        }
        if !donos.is_empty() && cheias.is_empty() {
            self.avisos.push(t!("Os planos de cobre não estão preenchidos. No Altium, use Tools > Polygon Pours > Repour All e salve, para que o cobre apareça completo."));
        }
        Ok(())
    }

    /// Plano interno do Altium é desenhado ao contrário: tudo é cobre, menos o que foi riscado e a folga dos furos.
    fn planos(&mut self, p: &Props, contorno: &[P]) {
        let base = geo::alargar(&geo::de_contorno(contorno, &[]), -0.5);
        for c in self.ordem.clone().into_iter().filter(|c| plano(*c)) {
            let nome = self.nomes[&c].clone();
            let dono = p.get(&format!("PLANE{}NETNAME", c - PLANO1 + 1)).cloned().unwrap_or_default();
            let mut partes: Vec<(String, Area)> = self.no_plano.get(&c).map(|l| l.iter().map(|(r, q)| (if r.is_empty() { dono.clone() } else { r.clone() }, geo::de_contorno(q, &[]))).collect()).unwrap_or_default();
            if partes.is_empty() {
                partes.push((dono.clone(), base.clone()));
            }
            let cortes = geo::unir(self.riscos.get(&c).cloned().unwrap_or_default());
            for (mut rede, area) in partes {
                if rede.starts_with('(') || area.is_empty() {
                    rede.clear();
                }
                let folgas = geo::unir(self.anti.iter().filter(|a| a.0 != rede || a.0.is_empty()).map(|a| vec![geo::circulo_em([a.1, a.2], 2.0 * (a.3 + 0.25), 12)]).collect());
                let mut a = geo::diferenca(&geo::intersecao(&area, &base), &folgas);
                if !cortes.is_empty() {
                    a = geo::diferenca(&a, &cortes);
                }
                // quem é da mesma rede encosta no plano: é por ali que a corrente troca de camada
                for (n, x, y, r, d, k) in self.anti.iter().filter(|q| !q.0.is_empty() && q.0 == rede && geo::contem(&area, [q.1, q.2])) {
                    self.pads.push(Pad { camada: nome.clone(), rede: n.clone(), x: *x, y: *y, contorno: circulo(2.0 * r + 0.2, 12).into_iter().map(|q| [x + q[0], y + q[1]]).collect(), peca: d.clone(), pino: k.clone() });
                }
                for q in a.into_iter().filter(|q| geo::area_do_poligono(q) > 0.05) {
                    let mut aneis = q.into_iter();
                    self.malhas.push(Malha { camada: nome.clone(), rede: rede.clone(), pontos: aneis.next().unwrap_or_default(), recortes: aneis.collect() });
                }
            }
            self.avisos.push(t!("A camada {0} é um plano interno: o cobre foi calculado com folga de 0,25 mm em torno dos furos.", nome));
        }
    }

    // ---------- componentes ----------
    /// {código do componente: {parâmetro: valor}}: fabricante, código do fabricante, valor...
    fn parametros(&mut self) -> Res<HashMap<String, HashMap<String, String>>> {
        let dados = self.o.dados("PrimitiveParameters");
        let mut fita = Fita::nova(&dados);
        let mut saida: HashMap<String, HashMap<String, String>> = HashMap::new();
        let mut atual: Option<String> = None;
        while fita.resta() >= 4 {
            let q = props(fita.bloco()?.resto());
            if let Some(id) = q.get("PRIMITIVEID") {
                saida.entry(id.clone()).or_default();
                atual = Some(id.clone());
            } else if let (Some(a), Some(nome)) = (&atual, q.get("NAME").filter(|x| !x.is_empty())) {
                saida.get_mut(a).unwrap().entry(nome.trim().to_lowercase()).or_insert_with(|| q.get("VALUE").map(|v| v.trim().to_string()).unwrap_or_default());
            }
        }
        Ok(saida)
    }

    /// {número do componente: [modelos 3D]}: os STEP guardados dentro do próprio arquivo, na convenção do KiCad.
    fn modelos(&mut self) -> HashMap<usize, Vec<(String, Props)>> {
        let mut saida: HashMap<usize, Vec<(String, Props)>> = HashMap::new();
        if self.pasta.is_none() {
            return saida;
        }
        let mut cat: HashMap<String, String> = HashMap::new();
        for (i, m) in self.o.lista("Models", 0).unwrap_or_default().iter().enumerate() {
            let s = format!("models/{i}");
            if let (true, Some(id)) = (self.o.tem(&s), m.get("ID").filter(|x| !x.is_empty())) {
                cat.insert(id.clone(), s);
            }
        }
        let mut pronto: HashMap<String, Option<String>> = HashMap::new();
        let dados = self.o.dados("ComponentBodies6");
        // sem os modelos 3D, a placa abre do mesmo jeito
        let Ok(registros) = Self::registros("ComponentBodies6", &dados, 12, 1) else { return saida };
        for mut r in registros {
            let fi = &mut r[0];
            fi.pula(7);
            let Ok(comp) = fi.u16() else { break };
            fi.pula(9);
            let Ok(bloco) = fi.bloco() else { break };
            let q = props(bloco.resto());
            let Some(ident) = q.get("MODELID").cloned() else { continue };
            if comp as usize >= self.chave.len() || q.get("MODEL.EMBED").map(|s| s.as_str()) != Some("TRUE") || !cat.contains_key(&ident) || f(q.get("MODEL.MODELTYPE"), 1.0) as i64 != 1 {
                continue;
            }
            if !pronto.contains_key(&ident) {
                let arq = self.extrair(&cat[&ident]);
                pronto.insert(ident.clone(), arq);
            }
            if let Some(arq) = &pronto[&ident] {
                saida.entry(comp as usize).or_default().push((arq.clone(), q));
            }
        }
        saida
    }

    fn extrair(&mut self, gaveta: &str) -> Option<String> {
        let bruto = self.o.ler(gaveta);
        let mut b = vec![];
        flate2::read::ZlibDecoder::new(&bruto[..]).read_to_end(&mut b).ok()?;
        if !b[..b.len().min(400)].windows(9).any(|w| w == b"ISO-10303") {
            return None;
        }
        let digest = Sha256::digest(&b);
        let hexa: String = digest.iter().map(|x| format!("{x:02x}")).collect();
        let arq = Path::new(self.pasta.as_ref()?).join(format!("altium-{}.step", &hexa[..24]));
        if !arq.exists() {
            let tmp = arq.with_extension("step.tmp");
            std::fs::write(&tmp, &b).ok()?;
            std::fs::rename(&tmp, &arq).ok()?;
        }
        // data fixa: o modelo convertido é reaproveitado da próxima vez
        if let Ok(a) = std::fs::File::options().write(true).open(&arq) {
            let _ = a.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(946684800));
        }
        Some(arq.to_string_lossy().into_owned())
    }

    /// Posição do modelo em relação ao componente, como o KiCad guarda.
    fn colocar(&self, q: &Props, x0: f64, y0: f64, giro_peca: f64, base: bool) -> ([f64; 3], [f64; 3], [f64; 3]) {
        let (ox, mut oy, mut oz) = (mm(q.get("MODEL.2D.X"), 0.0) - x0, mm(q.get("MODEL.2D.Y"), 0.0) - y0, mm(q.get("MODEL.3D.DZ"), 0.0));
        let (mut rx, ry, mut rz) = (f(q.get("MODEL.3D.ROTX"), 0.0), f(q.get("MODEL.3D.ROTY"), 0.0), f(q.get("MODEL.3D.ROTZ"), 0.0));
        let (mut corpo, mut giro) = (f(q.get("MODEL.2D.ROTATION"), 0.0), giro_peca);
        corpo = if base { corpo } else { -corpo };
        if base {
            oy = -oy;
            giro = -giro_peca;
        }
        if (f(q.get("BODYPROJECTION"), 0.0) as i64 == 1) != base {
            rx += 180.0;
            rz = -rz;
            oz = -self.placa_esp - oz;
        }
        let (s, c) = (-giro).to_radians().sin_cos();
        ([ox * c - oy * s, ox * s + oy * c, oz], [1.0, 1.0, 1.0], [-rx, -ry, -rz + corpo + giro])
    }

    fn pecas(&mut self, comps: &[Props], valores: &HashMap<usize, String>) -> Res<Vec<Peca>> {
        static PASSIVO: OnceLock<Regex> = OnceLock::new();
        let passivo = PASSIVO.get_or_init(|| Regex::new(r"^(R|C|L|FB|D|LED)\d").unwrap());
        let (par, modelos) = (self.parametros()?, self.modelos());
        let mut por: HashMap<&str, Vec<P>> = HashMap::new();
        for d in self.pads.iter().filter(|d| !d.peca.is_empty()) {
            por.entry(&d.peca).or_default().extend_from_slice(&d.contorno);
        }
        let vazio = HashMap::new();
        let mut saida: Vec<Peca> = vec![];
        for (i, c) in comps.iter().enumerate() {
            let ref_ = &self.chave[i];
            let g = |k: &str| c.get(k).map(|s| s.as_str()).unwrap_or("");
            let q = par.get(g("UNIQUEID")).unwrap_or(&vazio);
            let qg = |k: &str| q.get(k).map(|s| s.as_str()).unwrap_or("");
            let (x, y, giro) = (mm(c.get("X"), 0.0), mm(c.get("Y"), 0.0), f(c.get("ROTATION"), 0.0));
            let base = g("LAYER").to_uppercase().starts_with("BOTTOM");
            let codigo = ["manufacturer part number", "manufacturer pn", "manufacturer part", "mpn", "manufacturer part number 1", "partnumber", "part number"].iter().map(|k| qg(k)).find(|v| !v.is_empty()).unwrap_or("");
            let do_texto = valores.get(&i).map(|s| s.as_str()).unwrap_or("");
            let primeiro = |l: &[&str]| l.iter().find(|v| !v.is_empty()).map(|v| v.to_string()).unwrap_or_default();
            let valor = if passivo.is_match(ref_) { primeiro(&[qg("value"), do_texto, codigo]) } else { primeiro(&[codigo, do_texto, qg("value")]) };
            let valor = primeiro(&[&valor, do_texto, qg("comment"), g("SOURCELIBREFERENCE")]);
            let mut vistos = HashSet::new();
            let desc = [g("SOURCEDESCRIPTION"), qg("description"), qg("manufacturer"), if codigo != valor { codigo } else { "" }, if do_texto != valor { do_texto } else { "" }]
                .into_iter().filter(|x| !x.is_empty() && vistos.insert(*x)).collect::<Vec<_>>().join(" · ");
            let pts: &[P] = self.com_desenho.get(&i).filter(|v| !v.is_empty()).map(|v| v.as_slice()).or_else(|| por.get(ref_.as_str()).map(|v| v.as_slice())).unwrap_or(&[]);
            let corpo = geo::limites_de_pontos(pts.iter()).map(|[a, b, d, e]| vec![[a, b], [d, b], [d, e], [a, e]]).unwrap_or_default();
            let pinos = self.ligados.iter().find(|x| &x.0 == ref_).map(|x| x.1.clone());
            let meus = modelos.get(&i);
            if pinos.is_none() && meus.map_or(true, |m| m.is_empty()) {
                continue; // logotipo, marca: não é componente
            }
            let dnp = q.get("dnp").or(q.get("fitted")).map(|s| s.to_lowercase()).unwrap_or_default();
            let peca = Peca {
                ref_: ref_.clone(), valor, encapsulamento: g("PATTERN").to_string(), descricao: desc, x, y, rotacao: giro, lado: if base { "base" } else { "topo" }, contorno: corpo,
                pinos: pinos.unwrap_or_default(), montada: !matches!(dnp.as_str(), "dnp" | "true" | "yes" | "not fitted" | "1"),
                modelos: meus.into_iter().flatten().map(|(arq, w)| {
                    let (d, e, gi) = self.colocar(w, x, y, giro, base);
                    Modelo3d { arquivo: arq.clone(), deslocamento: d, escala: e, giro: gi }
                }).collect(),
                origem: format!("{}|{}", g("SOURCEUNIQUEID"), g("SOURCEHIERARCHICALPATH")), ..Default::default()
            };
            match saida.iter().position(|z| &z.ref_ == ref_) {
                Some(k) => saida[k] = peca,
                None => saida.push(peca),
            }
        }
        Ok(saida)
    }
}
