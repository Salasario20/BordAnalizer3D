//! Lê placas do Eagle 6 em diante e do Fusion Electronics (.brd em XML).

use std::collections::HashMap;
use std::path::Path;
use std::sync::OnceLock;

use regex::Regex;
use roxmltree::{Document, Node};

use crate::erro::Res;
use crate::geo::{circulo, ret_redondo, P};
use crate::leitores::kicad::{contorno, escrever};
use crate::leitores::malhas::{preencher, Pedido};
use crate::modelo::{Camada, Furo, Malha, Pad, Peca, Placa, Trilha};
use crate::sexpr::No as Lista;
use crate::{erro, t};

type No<'a> = Node<'a, 'a>;

fn troca_de_lado(c: i64) -> i64 {
    match c { 1 => 16, 16 => 1, 21 => 22, 22 => 21, 25 => 26, 26 => 25, 51 => 52, 52 => 51, _ => c }
}

fn seri(c: i64) -> Option<&'static str> {
    match c { 21 | 25 => Some("topo"), 22 | 26 => Some("base"), _ => None }
}

/// "0.5mm", "20mil": valor em milímetros.
pub fn mm(texto: Option<&str>, padrao: f64) -> f64 {
    static R: OnceLock<Regex> = OnceLock::new();
    let r = R.get_or_init(|| Regex::new(r"^\s*(-?[\d.]+)\s*(mil|mm|inch|mic|in)?").unwrap());
    let Some(m) = r.captures(texto.unwrap_or("")) else { return padrao };
    let k = match m.get(2).map(|x| x.as_str()) { Some("mil") => 0.0254, Some("inch") | Some("in") => 25.4, Some("mic") => 0.001, _ => 1.0 };
    m[1].parse::<f64>().map(|v| v * k).unwrap_or(padrao)
}

/// Um elemento do desenho: o do arquivo, ou um texto montado a partir de um atributo solto do componente.
pub enum El<'a> {
    Xml(No<'a>),
    Falso(HashMap<String, String>, String),
}

impl<'a> El<'a> {
    fn tag(&self) -> &str {
        match self { El::Xml(n) => n.tag_name().name(), El::Falso(..) => "text" }
    }
    fn at(&self, k: &str) -> Option<&str> {
        match self { El::Xml(n) => n.attribute(k), El::Falso(m, _) => m.get(k).map(|s| s.as_str()) }
    }
    fn texto(&self) -> &str {
        match self { El::Xml(n) => n.text().unwrap_or(""), El::Falso(_, t) => t }
    }
}

pub fn g(e: No, k: &str) -> f64 {
    gp(e, k, 0.0)
}

fn gp(e: No, k: &str, padrao: f64) -> f64 {
    e.attribute(k).and_then(|v| v.trim().parse().ok()).unwrap_or(padrao)
}

fn ge(e: &El, k: &str, padrao: f64) -> f64 {
    e.at(k).and_then(|v| v.trim().parse().ok()).unwrap_or(padrao)
}

/// Giro e espelhamento de "R90", "MR180", "SR0".
pub fn rot(texto: Option<&str>) -> (f64, bool) {
    static R: OnceLock<Regex> = OnceLock::new();
    let r = R.get_or_init(|| Regex::new(r"^(S?)(M?)(?:S?)R(-?[\d.]+)").unwrap());
    let t = texto.filter(|x| !x.is_empty()).unwrap_or("R0");
    r.captures(t).map(|m| (m[3].parse().unwrap_or(0.0), !m[2].is_empty())).unwrap_or((0.0, false))
}

/// Arco do Eagle: pontos das pontas e o ângulo do meio.
pub fn curva(a: P, b: P, graus: f64) -> Vec<P> {
    if graus.abs() < 0.1 || a == b {
        return vec![a, b];
    }
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let t = graus.to_radians();
    let h = 1.0 / (t / 2.0).tan() / 2.0;
    let (cx, cy) = ((a[0] + b[0]) / 2.0 - dy * h, (a[1] + b[1]) / 2.0 + dx * h);
    let (r, a0) = ((a[0] - cx).hypot(a[1] - cy), (a[1] - cy).atan2(a[0] - cx));
    let n = ((graus.abs() / 8.0) as usize + 1).max(2);
    let mut v = vec![a];
    v.extend((1..n).map(|i| [cx + r * (a0 + t * i as f64 / n as f64).cos(), cy + r * (a0 + t * i as f64 / n as f64).sin()]));
    v.push(b);
    v
}

fn filhos<'a>(e: No<'a>, tag: &'a str) -> impl Iterator<Item = No<'a>> {
    e.children().filter(move |c| c.is_element() && c.tag_name().name() == tag)
}

fn filho<'a>(e: No<'a>, tag: &str) -> Option<No<'a>> {
    e.children().find(|c| c.is_element() && c.tag_name().name() == tag)
}

/// Segue um caminho de elementos, como "drawing/board".
pub fn caminho<'a>(e: No<'a>, c: &str) -> Option<No<'a>> {
    c.split('/').try_fold(e, |no, parte| filho(no, parte))
}

/// Todos os elementos no fim de um caminho, como "signals/signal".
fn todos<'a>(e: No<'a>, c: &'a str) -> Vec<No<'a>> {
    match c.rsplit_once('/') {
        Some((antes, ultimo)) => caminho(e, antes).map(|p| filhos(p, ultimo).collect()).unwrap_or_default(),
        None => filhos(e, c).collect(),
    }
}

pub fn ler_eagle(arquivo: &str) -> Res<Placa> {
    let nome = Path::new(arquivo).file_name().map(|x| x.to_string_lossy().into_owned()).unwrap_or_default();
    let b = std::fs::read(arquivo).map_err(|e| erro!("Não foi possível abrir {0} ({1}).", nome, crate::abrir::motivo(&e)))?;
    let tem = |ate: usize, agulha: &[u8]| b[..b.len().min(ate)].windows(agulha.len()).any(|w| w == agulha);
    if !tem(4000, b"<eagle") {
        return Err(erro!("{0} não é uma placa do Eagle 6 ou posterior. Se for de uma versão anterior, abra no Eagle ou no Fusion e salve novamente.", nome));
    }
    if tem(20000, b"<!ENTITY") {
        return Err(erro!("{0} tem um cabeçalho recusado por segurança. Salve novamente no Eagle.", nome));
    }
    let incompleto = || erro!("{0} está incompleto ou em um formato não suportado.", nome);
    let texto = String::from_utf8_lossy(&b);
    let doc = Document::parse_with_options(&texto, roxmltree::ParsingOptions { allow_dtd: true, ..Default::default() }).map_err(|_| incompleto())?;
    let raiz = doc.root_element();
    let placa = caminho(raiz, "drawing/board").ok_or_else(|| erro!("{0} é um arquivo do Eagle, mas não é placa. Abra o .brd do projeto.", nome))?;
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| Eagle::novo(raiz, placa, arquivo).montar())) {
        Ok(r) => r,
        Err(_) => Err(incompleto()),
    }
}

struct Eagle<'a> {
    raiz: No<'a>,
    p: No<'a>,
    caminho: String,
    avisos: Vec<String>,
    regra: HashMap<&'a str, &'a str>,
    ordem: Vec<i64>,
    nomes: HashMap<i64, String>,
    trilhas: Vec<Trilha>,
    pads: Vec<Pad>,
    furos: Vec<Furo>,
    seri: Vec<(&'static str, f64, Vec<P>)>,
    tinta: Vec<(&'static str, Vec<P>)>,
    borda: Vec<Vec<P>>,
    malhas: Vec<Malha>,
    encher: Vec<Pedido>,
}

type Pos<'b> = &'b dyn Fn(f64, f64) -> P;

impl<'a> Eagle<'a> {
    fn novo(raiz: No<'a>, placa: No<'a>, arquivo: &str) -> Self {
        let regra = todos(placa, "designrules/param").into_iter().map(|q| (q.attribute("name").unwrap_or(""), q.attribute("value").unwrap_or(""))).collect();
        Eagle { raiz, p: placa, caminho: arquivo.to_string(), avisos: vec![], regra, ordem: vec![], nomes: HashMap::new(), trilhas: vec![], pads: vec![], furos: vec![], seri: vec![], tinta: vec![], borda: vec![], malhas: vec![], encher: vec![] }
    }

    fn r(&self, k: &str, padrao: f64) -> f64 {
        mm(self.regra.get(k).copied(), padrao)
    }

    /// Diâmetro automático: furo mais o anel das regras de projeto.
    fn anel(&self, furo: f64, tipo: &str, onde: &str) -> f64 {
        let a = furo * mm(self.regra.get(format!("rv{tipo}{onde}").as_str()).copied(), 0.25);
        furo + 2.0 * a.max(self.r(&format!("rlMin{tipo}{onde}"), 0.254)).min(self.r(&format!("rlMax{tipo}{onde}"), 0.508))
    }

    fn regra_num(&self, k: &str, padrao: f64) -> f64 {
        self.regra.get(k).map(|v| v.trim().parse().unwrap_or(padrao)).unwrap_or(padrao)
    }

    fn nome(&self, cam: i64) -> Option<&String> {
        self.nomes.get(&cam)
    }

    fn montar(mut self) -> Res<Placa> {
        static LIMPA: OnceLock<Regex> = OnceLock::new();
        static NUM: OnceLock<Regex> = OnceLock::new();
        let limpa = LIMPA.get_or_init(|| Regex::new(r"\[\d+:|:\d+\]|:\d+").unwrap());
        let num = NUM.get_or_init(|| Regex::new(r"\d+").unwrap());
        let setup = limpa.replace_all(self.regra.get("layerSetup").copied().unwrap_or("(1*16)"), "").into_owned();
        let mut ordem: Vec<i64> = num.find_iter(&setup).filter_map(|m| m.as_str().parse().ok()).filter(|n| (1..=16).contains(n)).chain([1, 16]).collect();
        ordem.sort();
        ordem.dedup();
        self.ordem = ordem;
        let rotulo: HashMap<i64, &str> = todos(self.raiz, "drawing/layers/layer").into_iter().filter_map(|l| Some((l.attribute("number")?.parse().ok()?, l.attribute("name").unwrap_or("")))).collect();
        self.nomes = self.ordem.iter().map(|n| (*n, rotulo.get(n).map(|s| s.to_string()).unwrap_or_else(|| format!("Camada {n}")))).collect();
        let cu: Vec<&str> = self.regra.get("mtCopper").copied().unwrap_or("").split_whitespace().collect();
        let iso: Vec<&str> = self.regra.get("mtIsolate").copied().unwrap_or("").split_whitespace().collect();
        let mut camadas = vec![];
        let n_cam = self.ordem.len();
        for (k, n) in self.ordem.iter().enumerate() {
            let i = *n as usize;
            camadas.push(Camada::cobre(self.nomes[n].clone(), if i <= cu.len() { mm(Some(cu[i - 1]), 0.035) } else { 0.035 }));
            if k < n_cam - 1 {
                camadas.push(Camada::isolante(format!("isolante {}", k + 1), if i <= iso.len() { mm(Some(iso[i - 1]), 0.2) } else { 1.5 / (n_cam as f64 - 1.0) }, Some(4.5), "FR4"));
            }
        }
        let esp: f64 = camadas.iter().map(|c| c.espessura).sum();
        if n_cam > 2 && !(0.3 < esp && esp < 6.0) {
            self.avisos.push(t!("O empilhamento do Eagle não parece configurado. Confira a espessura das camadas."));
        }
        let mut rede_de: HashMap<(&str, &str), &str> = HashMap::new();
        for s in todos(self.p, "signals/signal") {
            for c in filhos(s, "contactref") {
                rede_de.insert((c.attribute("element").unwrap_or(""), c.attribute("pad").unwrap_or("")), s.attribute("name").unwrap_or(""));
            }
        }
        // (biblioteca, encapsulamento, urn) -> pacote; quem repete a chave fica com o último, no lugar do primeiro
        let mut pacotes: Vec<((&str, &str, &str), No)> = vec![];
        for l in todos(self.p, "libraries/library") {
            for k in todos(l, "packages/package") {
                let chave = (l.attribute("name").unwrap_or(""), k.attribute("name").unwrap_or(""), l.attribute("urn").unwrap_or(""));
                match pacotes.iter_mut().find(|x| x.0 == chave) {
                    Some(x) => x.1 = k,
                    None => pacotes.push((chave, k)),
                }
            }
        }
        let mut pecas: Vec<Peca> = vec![];
        for e in todos(self.p, "elements/element") {
            let (lib, pac, urn) = (e.attribute("library").unwrap_or(""), e.attribute("package").unwrap_or(""), e.attribute("library_urn").unwrap_or(""));
            let k = pacotes.iter().find(|x| x.0 == (lib, pac, urn)).or_else(|| pacotes.iter().find(|x| x.0 .0 == lib && x.0 .1 == pac)).map(|x| x.1);
            if let Some(k) = k {
                self.peca(e, k, &rede_de, &mut pecas);
            }
        }
        if let Some(plain) = filho(self.p, "plain") {
            for gr in plain.children().filter(|c| c.is_element()) {
                self.desenho(&El::Xml(gr), &|x, y| [x, y], false, 0.0, &[]);
                if gr.tag_name().name() == "hole" {
                    self.furos.push(Furo { x: g(gr, "x"), y: g(gr, "y"), diametro: g(gr, "drill"), tipo: "NONPLATED".into(), rede: String::new() });
                }
            }
        }
        self.sinais();
        let (borda, recortes) = contorno(&self.borda, &self.trilhas, &self.pads, &mut self.avisos);
        for a in self.avisos.iter_mut() {
            *a = a.replace("(Edge.Cuts)", "(camada 20, Dimension)");
        }
        if self.trilhas.is_empty() && self.pads.is_empty() {
            return Err(erro!("Esta placa ainda não tem trilhas nem componentes."));
        }
        if !self.encher.is_empty() {
            let pedidos = std::mem::take(&mut self.encher);
            let novas = preencher(&borda, &recortes, &self.trilhas, &self.pads, &self.furos, &self.malhas, pedidos, self.r("mdCopperDimension", 0.25));
            self.malhas.extend(novas);
            self.avisos.push(t!("O Eagle não grava o preenchimento dos planos de cobre: o preenchimento foi calculado com as folgas da placa."));
        }
        let nome = Path::new(&self.caminho).file_stem().map(|x| x.to_string_lossy().into_owned()).unwrap_or_default();
        Ok(Placa { nome, caminho: self.caminho, camadas, espessura: esp, contorno: borda, trilhas: self.trilhas, pads: self.pads, malhas: self.malhas, furos: self.furos, pecas, serigrafia: self.seri, avisos: self.avisos, recortes, tinta: self.tinta, ..Default::default() })
    }

    /// Serigrafia e contorno da placa, tanto soltos quanto dentro de um componente.
    fn desenho(&mut self, gr: &El, pos: Pos, espelha: bool, giro: f64, troca: &[(&str, String)]) {
        let mut cam: i64 = gr.at("layer").and_then(|v| v.trim().parse().ok()).unwrap_or(0);
        if espelha {
            cam = troca_de_lado(cam);
        }
        if seri(cam).is_none() && cam != 20 {
            return;
        }
        let (mut pts, mut cheio, w): (Vec<P>, bool, f64) = (vec![], false, ge(gr, "width", 0.0));
        let n = |k: &str| ge(gr, k, 0.0);
        match gr.tag() {
            "wire" => pts = curva([n("x1"), n("y1")], [n("x2"), n("y2")], n("curve")),
            "circle" => {
                pts = circulo(2.0 * n("radius"), 40).into_iter().map(|p| [n("x") + p[0], n("y") + p[1]]).collect();
                pts.push(pts[0]);
            }
            "rectangle" => {
                let (a, b, c, d) = (n("x1"), n("y1"), n("x2"), n("y2"));
                let (s, co) = rot(gr.at("rot")).0.to_radians().sin_cos();
                let (mx, my) = ((a + c) / 2.0, (b + d) / 2.0);
                pts = [[a, b], [c, b], [c, d], [a, d]].iter().map(|q| [mx + (q[0] - mx) * co - (q[1] - my) * s, my + (q[0] - mx) * s + (q[1] - my) * co]).collect();
                cheio = true;
            }
            "polygon" => {
                if let El::Xml(no) = gr {
                    pts = poligono(*no);
                }
                cheio = true;
            }
            "text" if cam != 20 => {
                let mut texto = gr.texto().trim().to_string();
                for (a, b) in troca {
                    texto = texto.replace(a, b);
                }
                if !texto.is_empty() && !texto.starts_with('>') && texto.chars().count() < 200 {
                    let lado = seri(cam).unwrap();
                    let h = ge(gr, "size", 1.27);
                    let (r, m) = rot(gr.at("rot"));
                    let [x, y] = pos(n("x"), n("y"));
                    let al = gr.at("align").unwrap_or("bottom-left");
                    let txt = |s: String| Lista::T(s.into());
                    let mut justifica = vec![txt("justify".into())];
                    justifica.extend(["left", "right", "top", "bottom"].iter().filter(|k| al.contains(**k)).map(|k| txt(k.to_string())));
                    if lado == "base" {
                        justifica.push(txt("mirror".into()));
                    }
                    let no = Lista::L(vec![txt("t".into()), Lista::L(vec![
                        txt("effects".into()),
                        Lista::L(vec![txt("font".into()), Lista::L(vec![txt("size".into()), txt(h.to_string()), txt((h * 0.85).to_string())]), Lista::L(vec![txt("thickness".into()), txt((h * ge(gr, "ratio", 8.0) / 100.0).max(0.08).to_string())])]),
                        Lista::L(justifica),
                    ])]);
                    let ang = if m != espelha && espelha { 180.0 - r + giro } else { r + giro };
                    let (tr, e) = escrever(&texto, x, y, ang, &no);
                    self.seri.extend(tr.into_iter().filter(|q| q.len() > 1).map(|q| (lado, e, q)));
                }
                return;
            }
            _ => {}
        }
        if pts.len() < 2 {
            return;
        }
        let mut pts: Vec<P> = pts.into_iter().map(|q| pos(q[0], q[1])).collect();
        if cam == 20 {
            if cheio {
                pts.push(pts[0]);
            }
            self.borda.push(pts);
        } else if cheio {
            self.tinta.push((seri(cam).unwrap(), pts));
        } else {
            self.seri.push((seri(cam).unwrap(), w.max(0.05), pts));
        }
    }

    fn peca(&mut self, e: No<'a>, k: No<'a>, rede_de: &HashMap<(&str, &str), &str>, pecas: &mut Vec<Peca>) {
        let (ref_, x0, y0) = (e.attribute("name").unwrap_or(""), g(e, "x"), g(e, "y"));
        let (giro, esp) = rot(e.attribute("rot"));
        let (s, c) = giro.to_radians().sin_cos();
        let m = if esp { -1.0 } else { 1.0 };
        let pos = move |x: f64, y: f64| -> P { [x0 + m * x * c - y * s, y0 + m * x * s + y * c] };
        let valor_e = e.attribute("value").unwrap_or("");
        let at: HashMap<String, &str> = filhos(e, "attribute").filter(|a| a.attribute("value").map_or(false, |v| !v.is_empty())).map(|a| (a.attribute("name").unwrap_or("").to_uppercase(), a.attribute("value").unwrap())).collect();
        let troca = [(">NAME", ref_.to_string()), (">Name", ref_.to_string()), (">VALUE", valor_e.to_string()), (">Value", valor_e.to_string())];
        let solto = e.attribute("smashed") == Some("yes");
        let mut ligados: Vec<(String, String)> = vec![];
        let mut corpo: Vec<P> = vec![];
        for gr in k.children().filter(|c| c.is_element()) {
            let tag = gr.tag_name().name();
            match tag {
                "wire" | "circle" | "rectangle" | "polygon" | "text" => {
                    if tag == "text" && solto && gr.text().unwrap_or("").trim().starts_with('>') {
                        continue;
                    }
                    self.desenho(&El::Xml(gr), &pos, esp, giro, &troca);
                    let mut cam: i64 = gr.attribute("layer").and_then(|v| v.parse().ok()).unwrap_or(0);
                    if (cam == 21 || cam == 51) && tag == "wire" {
                        corpo.extend([[g(gr, "x1"), g(gr, "y1")], [g(gr, "x2"), g(gr, "y2")]]);
                    }
                    if esp {
                        cam = troca_de_lado(cam);
                    }
                    if let (Some(nome), "wire") = (self.nome(cam).cloned(), tag) {
                        let w = g(gr, "width");
                        if w > 0.0 {
                            let q: Vec<P> = curva([g(gr, "x1"), g(gr, "y1")], [g(gr, "x2"), g(gr, "y2")], g(gr, "curve")).into_iter().map(|z| pos(z[0], z[1])).collect();
                            self.trilhas.extend(q.windows(2).map(|ab| Trilha { camada: nome.clone(), rede: String::new(), x1: ab[0][0], y1: ab[0][1], x2: ab[1][0], y2: ab[1][1], largura: w }));
                        }
                    }
                }
                "hole" => {
                    let [x, y] = pos(g(gr, "x"), g(gr, "y"));
                    self.furos.push(Furo { x, y, diametro: g(gr, "drill"), tipo: "NONPLATED".into(), rede: String::new() });
                }
                "pad" | "smd" => {
                    let pino = gr.attribute("name").unwrap_or("");
                    let n = rede_de.get(&(ref_, pino)).copied().unwrap_or("");
                    let [px, py] = pos(g(gr, "x"), g(gr, "y"));
                    if !ligados.iter().any(|x| x.0 == pino) {
                        ligados.push((pino.to_string(), n.to_string()));
                    }
                    // componente espelhado gira ao contrário dentro dele
                    let r_pad = rot(gr.attribute("rot")).0;
                    let (se, co) = (giro + if esp { -r_pad } else { r_pad }).to_radians().sin_cos();
                    let mut formas: Vec<(i64, Vec<P>)> = vec![];
                    if tag == "smd" {
                        let (w, h) = (g(gr, "dx"), g(gr, "dy"));
                        let menor = w.min(h) / 2.0;
                        let das_regras = (mm(self.regra.get("srRoundness").copied(), 0.0) * menor).max(self.r("srMinRoundness", 0.0)).min(self.r("srMaxRoundness", 0.0)) / if menor == 0.0 { 1.0 } else { menor };
                        let red = (g(gr, "roundness") / 100.0).max(das_regras);
                        let cam: i64 = gr.attribute("layer").and_then(|v| v.parse().ok()).unwrap_or(1);
                        formas.push((if esp { troca_de_lado(cam) } else { cam }, ret_redondo(w, h, menor * red.min(1.0), 4)));
                    } else {
                        let furo = g(gr, "drill");
                        self.furos.push(Furo { x: px, y: py, diametro: furo, tipo: "PLATED".into(), rede: n.to_string() });
                        for cam in self.ordem.clone() {
                            let onde = if cam == 1 { "Top" } else if cam == 16 { "Bottom" } else { "Inner" };
                            let mut d = g(gr, "diameter");
                            let auto = self.anel(furo, "Pad", onde);
                            d = if d != 0.0 { d.max(auto) } else { auto };
                            let f = if cam == 1 || cam == 16 { gr.attribute("shape").unwrap_or("round") } else { "round" };
                            let al = 1.0 + self.regra_num("psElongationLong", 100.0) / 100.0;
                            let q: Vec<P> = match f {
                                "square" => ret_redondo(d, d, 0.0, 4),
                                "octagon" => {
                                    let z = d / 2.0 * (std::f64::consts::PI / 8.0).tan();
                                    vec![[z, -d / 2.0], [d / 2.0, -z], [d / 2.0, z], [z, d / 2.0], [-z, d / 2.0], [-d / 2.0, z], [-d / 2.0, -z], [-z, -d / 2.0]]
                                }
                                "long" | "offset" => {
                                    let q = ret_redondo(d * al, d, d / 2.0, 6);
                                    if f == "offset" { q.into_iter().map(|p| [p[0] + d * (al - 1.0) / 2.0, p[1]]).collect() } else { q }
                                }
                                _ => circulo(d, 20),
                            };
                            formas.push((cam, q));
                        }
                    }
                    for (cam, q) in formas {
                        if let Some(nome) = self.nome(cam) {
                            let mx = if tag == "pad" { m } else { 1.0 };
                            self.pads.push(Pad { camada: nome.clone(), rede: n.to_string(), x: px, y: py, contorno: q.iter().map(|p| [px + mx * p[0] * co - p[1] * se, py + mx * p[0] * se + p[1] * co]).collect(), peca: ref_.to_string(), pino: pino.to_string() });
                        }
                    }
                }
                _ => {}
            }
        }
        for a in filhos(e, "attribute") {
            let nome = a.attribute("name").unwrap_or("");
            if solto && a.attribute("display").unwrap_or("value") != "off" && a.attribute("layer").map_or(false, |l| !l.is_empty()) && (nome == "NAME" || nome == "VALUE") {
                let campos: HashMap<String, String> = a.attributes().filter(|q| matches!(q.name(), "x" | "y" | "size" | "layer" | "ratio" | "rot" | "align")).map(|q| (q.name().to_string(), q.value().to_string())).collect();
                let falso = El::Falso(campos, if nome == "NAME" { ref_.to_string() } else { valor_e.to_string() });
                self.desenho(&falso, &|x, y| [x, y], false, 0.0, &[]);
            }
        }
        if ligados.is_empty() {
            return;
        }
        static PASSIVO: OnceLock<Regex> = OnceLock::new();
        static MARCA: OnceLock<Regex> = OnceLock::new();
        let mpn = ["MPN", "MANUFACTURER_PART_NUMBER", "MF_PN", "PARTNO", "PART_NUMBER"].iter().find_map(|q| at.get(*q).copied()).unwrap_or("");
        let passivo = PASSIVO.get_or_init(|| Regex::new(r"^(R|C|L|FB|D|LED)\d").unwrap()).is_match(ref_);
        let bruto = desescapar(filho(k, "description").and_then(|d| d.text()).unwrap_or(""));
        let desc: String = MARCA.get_or_init(|| Regex::new(r"<[^>]+>").unwrap()).replace_all(&bruto, " ").split_whitespace().collect::<Vec<_>>().join(" ").chars().take(120).collect();
        if let Some([a, b, d, f]) = crate::geo::limites_de_pontos(corpo.iter()) {
            corpo = [[a, b], [d, b], [d, f], [a, f]].iter().map(|q| pos(q[0], q[1])).collect();
        }
        let ou = |a: &'a str, b: &'a str| if a.is_empty() { b } else { a };
        let valor = if passivo { ou(valor_e, mpn) } else { ou(mpn, valor_e) };
        let pacote = k.attribute("name").unwrap_or("");
        let extra = if valor != valor_e { valor_e } else if valor != mpn { mpn } else { "" };
        let descricao = [extra, at.get("DESCRIPTION").copied().unwrap_or(""), desc.as_str()].iter().filter(|q| !q.is_empty()).cloned().collect::<Vec<_>>().join(" · ");
        let peca = Peca {
            ref_: ref_.into(), valor: ou(valor, pacote).to_string(), encapsulamento: pacote.into(), descricao, x: x0, y: y0, rotacao: giro,
            lado: if esp { "base" } else { "topo" }, contorno: corpo, pinos: ligados, montada: e.attribute("populate").unwrap_or("yes") != "no", ..Default::default()
        };
        match pecas.iter().position(|q| q.ref_ == ref_) {
            Some(i) => pecas[i] = peca,
            None => pecas.push(peca),
        }
    }

    fn sinais(&mut self) {
        let folga = self.r("mdWireWire", 0.2).max(self.r("mdWirePad", 0.2));
        let sinais = todos(self.p, "signals/signal");
        for s in &sinais {
            let n = s.attribute("name").unwrap_or("");
            for w in filhos(*s, "wire") {
                let cam: i64 = w.attribute("layer").and_then(|v| v.parse().ok()).unwrap_or(0);
                if let (Some(nome), true) = (self.nome(cam).cloned(), g(w, "width") > 0.0) {
                    let q = curva([g(w, "x1"), g(w, "y1")], [g(w, "x2"), g(w, "y2")], g(w, "curve"));
                    self.trilhas.extend(q.windows(2).map(|ab| Trilha { camada: nome.clone(), rede: n.into(), x1: ab[0][0], y1: ab[0][1], x2: ab[1][0], y2: ab[1][1], largura: g(w, "width") }));
                }
            }
            for v in filhos(*s, "via") {
                let (x, y, furo) = (g(v, "x"), g(v, "y"), g(v, "drill"));
                let mut pontas = v.attribute("extent").unwrap_or("1-16").split('-').map(|q| q.trim().parse::<i64>().unwrap_or(16)).collect::<Vec<_>>();
                pontas.push(16);
                let (a, b) = (pontas[0], pontas[1]);
                for cam in self.ordem.clone() {
                    if a.min(b) <= cam && cam <= a.max(b) {
                        let d = g(v, "diameter").max(self.anel(furo, "Via", if cam == 1 || cam == 16 { "Outer" } else { "Inner" }));
                        self.pads.push(Pad { camada: self.nomes[&cam].clone(), rede: n.into(), x, y, contorno: circulo(d, 16).into_iter().map(|p| [x + p[0], y + p[1]]).collect(), peca: String::new(), pino: String::new() });
                    }
                }
                self.furos.push(Furo { x, y, diametro: furo, tipo: "VIA".into(), rede: n.into() });
            }
            for gr in filhos(*s, "polygon") {
                let cam: i64 = gr.attribute("layer").and_then(|v| v.parse().ok()).unwrap_or(0);
                let pts = poligono(gr);
                if let Some(nome) = self.nome(cam) {
                    if pts.len() >= 3 && gr.attribute("pour").unwrap_or("solid") != "cutout" {
                        self.encher.push(Pedido { camada: nome.clone(), rede: n.into(), pontos: pts, folga: g(gr, "isolate").max(folga), ordem: gp(gr, "rank", 1.0) as i64, largura: gp(gr, "width", 0.2) });
                    }
                }
            }
        }
        // área de recorte: vira obstáculo sem rede
        for s in &sinais {
            for gr in filhos(*s, "polygon") {
                let cam: i64 = gr.attribute("layer").and_then(|v| v.parse().ok()).unwrap_or(0);
                if gr.attribute("pour") == Some("cutout") && self.nomes.contains_key(&cam) {
                    let (nome, corte) = (self.nomes[&cam].clone(), poligono(gr));
                    for q in self.encher.iter_mut().filter(|q| q.camada == nome) {
                        q.pontos = menos(&q.pontos, &corte);
                    }
                }
            }
        }
    }
}

fn poligono(gr: No) -> Vec<P> {
    let v: Vec<No> = filhos(gr, "vertex").collect();
    let mut pts = vec![];
    for i in 0..v.len() {
        let (a, b) = (v[i], v[(i + 1) % v.len()]);
        let mut c = curva([g(a, "x"), g(a, "y")], [g(b, "x"), g(b, "y")], g(a, "curve"));
        c.pop();
        pts.extend(c);
    }
    pts
}

/// O contorno sem a área de recorte, quando o resultado continua sendo um contorno só, sem furo.
fn menos(pts: &[P], corte: &[P]) -> Vec<P> {
    use crate::geo;
    let a = geo::diferenca(&geo::de_contorno(pts, &[]), &geo::de_contorno(corte, &[]));
    match a.into_iter().max_by(|x, y| geo::area_do_poligono(x).partial_cmp(&geo::area_do_poligono(y)).unwrap()) {
        Some(p) if p.len() == 1 => p.into_iter().next().unwrap(),
        _ => pts.to_vec(),
    }
}

/// Troca as entidades de HTML mais comuns da descrição do encapsulamento.
pub fn desescapar(t: &str) -> String {
    static R: OnceLock<Regex> = OnceLock::new();
    let r = R.get_or_init(|| Regex::new(r"&(#x[0-9a-fA-F]+|#\d+|[a-zA-Z]+);").unwrap());
    r.replace_all(t, |c: &regex::Captures| {
        let e = &c[1];
        let letra = if let Some(h) = e.strip_prefix("#x") {
            u32::from_str_radix(h, 16).ok().and_then(char::from_u32)
        } else if let Some(d) = e.strip_prefix('#') {
            d.parse().ok().and_then(char::from_u32)
        } else {
            match e { "amp" => Some('&'), "lt" => Some('<'), "gt" => Some('>'), "quot" => Some('"'), "apos" => Some('\''), "nbsp" => Some('\u{a0}'), "deg" => Some('°'), "micro" => Some('µ'), "plusmn" => Some('±'), "Omega" => Some('Ω'), "times" => Some('×'), "ndash" => Some('–'), "mdash" => Some('—'), _ => None }
        };
        letra.map(|l| l.to_string()).unwrap_or_else(|| c[0].to_string())
    }).into_owned()
}
