//! Leitor do IPC-2581 (KiCad, Altium, Allegro e outros). Abre o arquivo só para leitura.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::OnceLock;

use regex::Regex;
use roxmltree::{Document, Node};

use crate::erro::Res;
use crate::geo::{self, arco, circulo, ret_redondo, P};
use crate::modelo::{Camada, Furo, Malha, Pad, Peca, Placa, Trilha};
use crate::pecas::eh_gnd;
use crate::{erro, t};

pub const TAMANHO_MAX: u64 = 300 * 1024 * 1024;
pub const MENU: &str = "No KiCad: Arquivo > Saídas de fabricação > IPC-2581.";

type No<'a> = Node<'a, 'a>;

fn unidade(e: No) -> f64 {
    match e.attribute("units").unwrap_or("MILLIMETER") {
        "INCH" => 25.4,
        "MICRON" => 0.001,
        _ => 1.0,
    }
}

fn n(e: No, chave: &str) -> f64 {
    np(e, chave, 0.0)
}

fn np(e: No, chave: &str, padrao: f64) -> f64 {
    e.attribute(chave).and_then(|v| v.trim().parse::<f64>().ok()).filter(|v| v.is_finite()).unwrap_or(padrao)
}

fn eh(e: No, tag: &str) -> bool {
    e.is_element() && e.tag_name().name() == tag
}

fn filhos<'a>(e: No<'a>, tag: &'a str) -> impl Iterator<Item = No<'a>> {
    e.children().filter(move |c| eh(*c, tag))
}

fn filho<'a>(e: No<'a>, tag: &str) -> Option<No<'a>> {
    e.children().find(|c| eh(*c, tag))
}

fn todos<'a>(e: No<'a>, tag: &'a str) -> impl Iterator<Item = No<'a>> {
    e.descendants().filter(move |c| eh(*c, tag))
}

fn rede_de(s: No) -> String {
    s.attribute("net").unwrap_or("").replace("{slash}", "/")
}

pub fn ler(caminho: &str) -> Res<Placa> {
    let nome = Path::new(caminho).file_name().map(|x| x.to_string_lossy().into_owned()).unwrap_or_default();
    let meta = std::fs::metadata(caminho).ok().filter(|m| m.is_file()).ok_or_else(|| erro!("O arquivo {0} não foi encontrado.", nome))?;
    if meta.len() > TAMANHO_MAX {
        return Err(erro!("O arquivo {0} tem mais de 300 MB e excede o tamanho suportado.", nome));
    }
    let bruto = std::fs::read(caminho).map_err(|_| erro!("O arquivo {0} não foi encontrado.", nome))?;
    if nome.to_lowercase().ends_with(".kicad_pcb") || bruto.starts_with(b"(kicad_pcb ") {
        return Err(erro!("{0} é o projeto do KiCad. Exporte a placa em IPC-2581 e abra o .xml. {1}", nome, t!(MENU)));
    }
    if bruto.starts_with(b"PK") {
        return Err(erro!("{0} está compactado. Extraia o .xml e abra esse arquivo.", nome));
    }
    if bruto.windows(8).any(|w| w == b"<!ENTITY") {
        return Err(erro!("{0} tem definições de entidade XML, que um IPC-2581 não utiliza. O arquivo foi recusado por segurança.", nome));
    }
    let texto = String::from_utf8_lossy(&bruto);
    let doc = Document::parse_with_options(&texto, roxmltree::ParsingOptions { allow_dtd: true, ..Default::default() }).map_err(|_| {
        if !texto.trim_start().starts_with('<') {
            erro!("{0} não é um IPC-2581 (parece Gerber ou outro formato). {1}", nome, t!(MENU))
        } else {
            erro!("{0} está incompleto ou corrompido. Exporte novamente. {1}", nome, t!(MENU))
        }
    })?;
    let raiz = doc.root_element();
    if raiz.tag_name().name() != "IPC-2581" {
        return Err(erro!("{0} é um XML, mas não é IPC-2581. {1}", nome, t!(MENU)));
    }
    Leitor::novo(raiz, caminho).montar()
}

struct Leitor<'a> {
    raiz: No<'a>,
    caminho: String,
    avisos: Vec<String>,
    esc: f64,
    formas: HashMap<String, Vec<P>>,
    larguras: HashMap<String, f64>,
}

impl<'a> Leitor<'a> {
    fn novo(raiz: No<'a>, caminho: &str) -> Self {
        let esc = todos(raiz, "CadHeader").next().map(unidade).unwrap_or(1.0);
        Leitor { raiz, caminho: caminho.to_string(), avisos: vec![], esc, formas: HashMap::new(), larguras: HashMap::new() }
    }

    // ---------- formas ----------
    /// Contorno (lista de pontos) de uma primitiva padrão.
    fn forma(&self, e: No, k: f64) -> Option<Vec<P>> {
        let (w, h) = (n(e, "width") * k, n(e, "height") * k);
        let r = match e.tag_name().name() {
            "Circle" => circulo(n(e, "diameter") * k, 20),
            "RectRound" | "RectCham" => {
                let r = np(e, "radius", n(e, "chamfer")) * k;
                let cantos = ["upperRight", "upperLeft", "lowerRight", "lowerLeft"].iter().any(|c| e.attribute(*c) == Some("true"));
                ret_redondo(w, h, if cantos { r } else { 0.0 }, 4)
            }
            "RectCorner" => {
                let (a, b, c, d) = (n(e, "lowerLeftX") * k, n(e, "lowerLeftY") * k, n(e, "upperRightX") * k, n(e, "upperRightY") * k);
                vec![[a, b], [c, b], [c, d], [a, d]]
            }
            "RectCenter" => ret_redondo(w, h, 0.0, 4),
            "Oval" => ret_redondo(w, h, w.min(h) / 2.0, 8),
            "Contour" | "Outline" => return filho(e, "Polygon").map(|p| self.poli(p, k)),
            "UserSpecial" => return e.children().filter(|c| c.is_element()).find_map(|f| self.forma(f, k).filter(|r| !r.is_empty())),
            _ => return None,
        };
        Some(r)
    }

    fn poli(&self, p: No, k: f64) -> Vec<P> {
        let mut pts: Vec<P> = vec![];
        for s in p.children().filter(|c| c.is_element()) {
            match s.tag_name().name() {
                "PolyBegin" | "PolyStepSegment" => pts.push([n(s, "x") * k, n(s, "y") * k]),
                "PolyStepCurve" if !pts.is_empty() => {
                    let u = pts[pts.len() - 1];
                    pts.extend(arco(u[0], u[1], n(s, "x") * k, n(s, "y") * k, n(s, "centerX") * k, n(s, "centerY") * k, s.attribute("clockwise") == Some("true")));
                }
                _ => {}
            }
        }
        pts
    }

    /// Aplica Xform + Location do elemento aos pontos.
    fn colocar(&self, pts: &[P], e: No) -> (Vec<P>, f64, f64) {
        let (rot, espelho) = filho(e, "Xform").map(|xf| (n(xf, "rotation"), xf.attribute("mirror") == Some("true"))).unwrap_or((0.0, false));
        let (x, y) = filho(e, "Location").map(|l| (n(l, "x") * self.esc, n(l, "y") * self.esc)).unwrap_or((0.0, 0.0));
        let (s, c) = rot.to_radians().sin_cos();
        let m = if espelho { -1.0 } else { 1.0 };
        (pts.iter().map(|p| [x + m * p[0] * c - p[1] * s, y + m * p[0] * s + p[1] * c]).collect(), x, y)
    }

    // ---------- montagem ----------
    fn montar(mut self) -> Res<Placa> {
        let r = self.raiz;
        for dic in ["DictionaryStandard", "DictionaryUser"] {
            for d in todos(r, dic) {
                let k = unidade(d);
                for ent in d.children().filter(|c| c.is_element()) {
                    for f in ent.children().filter(|c| c.is_element()) {
                        if let Some(pts) = self.forma(f, k).filter(|p| !p.is_empty()) {
                            self.formas.insert(ent.attribute("id").unwrap_or("").to_string(), pts);
                            break;
                        }
                    }
                }
            }
        }
        for d in todos(r, "DictionaryLineDesc") {
            let k = unidade(d);
            for ent in d.children().filter(|c| c.is_element()) {
                if let Some(ld) = filho(ent, "LineDesc") {
                    self.larguras.insert(ent.attribute("id").unwrap_or("").to_string(), n(ld, "lineWidth") * k);
                }
            }
        }
        let passo = todos(r, "Step").next().ok_or_else(|| erro!("O IPC-2581 não contém a placa (falta a seção Step). {0}", t!(MENU)))?;

        let (mut camadas, esp) = self.empilhamento();
        // nome da camada -> função e lado, na ordem do arquivo
        let lista: Vec<(String, String, String)> = todos(r, "Layer").map(|c| (c.attribute("name").unwrap_or("").to_string(), c.attribute("layerFunction").unwrap_or("").to_string(), c.attribute("side").unwrap_or("").to_string())).collect();
        let funcoes: HashMap<&str, &str> = lista.iter().map(|x| (x.0.as_str(), x.1.as_str())).collect();
        let lados: HashMap<&str, &str> = lista.iter().map(|x| (x.0.as_str(), x.2.as_str())).collect();
        let mut cobres: HashSet<String> = camadas.iter().filter(|c| c.tipo == "cobre").map(|c| c.nome.clone()).collect();
        cobres.extend(lista.iter().filter(|x| matches!(funcoes[x.0.as_str()], "CONDUCTOR" | "SIGNAL" | "PLANE" | "MIXED")).map(|x| x.0.clone()));
        if !camadas.iter().any(|c| c.tipo == "cobre") {
            let mut vistos = HashSet::new();
            camadas = lista.iter().filter(|x| cobres.contains(&x.0) && vistos.insert(x.0.clone())).map(|x| Camada::cobre(x.0.clone(), 0.035)).collect();
            self.avisos.push(t!("O arquivo não informa o empilhamento: foi adotado cobre de 35 µm (1 oz)."));
        }

        let (mut trilhas, mut pads, mut malhas, mut furos, mut seri) = (vec![], vec![], vec![], vec![], vec![]);
        for lf in filhos(passo, "LayerFeature") {
            let nome = lf.attribute("layerRef").unwrap_or("");
            let funcao = funcoes.get(nome).copied().unwrap_or("");
            if cobres.contains(nome) {
                self.cobre(lf, nome, &mut trilhas, &mut pads, &mut malhas);
            } else if matches!(funcao, "DRILL" | "ROUT") {
                self.furos(lf, &mut furos);
            } else if matches!(funcao, "SILKSCREEN" | "LEGEND") {
                self.serigrafia(lf, if lados.get(nome) == Some(&"BOTTOM") { "base" } else { "topo" }, &mut seri);
            }
        }
        let pecas = self.pecas(passo, &pads, &lados);
        let contorno = self.contorno(passo, &trilhas, &pads);
        if pads.is_empty() && trilhas.is_empty() {
            return Err(erro!("O arquivo foi lido, mas não contém cobre. Pode conter só a lista de componentes ou o empilhamento. Exporte o IPC-2581 completo."));
        }
        let neg: Vec<String> = todos(r, "Layer").filter(|c| c.attribute("polarity") == Some("NEGATIVE")).map(|c| c.attribute("name").unwrap_or("").to_string()).filter(|x| cobres.contains(x)).collect();
        self.negativos(&neg, &contorno, &mut trilhas, &pads, &mut malhas);
        let nome = passo.attribute("name").filter(|x| !x.is_empty()).map(String::from).unwrap_or_else(|| Path::new(&self.caminho).file_stem().map(|x| x.to_string_lossy().into_owned()).unwrap_or_default());
        Ok(Placa { nome, caminho: self.caminho, camadas, espessura: esp, contorno, trilhas, pads, malhas, furos, pecas, serigrafia: seri, avisos: self.avisos, negativas: neg.into_iter().collect(), ..Default::default() })
    }

    /// Plano em negativo: o que está desenhado é o vazio. O cobre é a placa inteira menos isso.
    fn negativos(&mut self, camadas: &[String], contorno: &[P], trilhas: &mut Vec<Trilha>, pads: &[Pad], malhas: &mut Vec<Malha>) {
        static NOME_GND: OnceLock<Regex> = OnceLock::new();
        let nome_gnd = NOME_GND.get_or_init(|| Regex::new(r"(?i)GND|GROUND|VSS|TERRA").unwrap());
        for cam in camadas {
            if contorno.len() < 3 || trilhas.iter().any(|x| &x.camada == cam && !x.rede.is_empty()) {
                continue;
            }
            // a rede de GND com mais pads na camada; no empate, a que apareceu primeiro
            let mut conta: Vec<(&str, usize)> = vec![];
            for p in pads.iter().filter(|p| &p.camada == cam && eh_gnd(&p.rede)) {
                match conta.iter_mut().find(|c| c.0 == p.rede) {
                    Some(c) => c.1 += 1,
                    None => conta.push((&p.rede, 1)),
                }
            }
            let mut rede = String::new();
            if nome_gnd.is_match(cam) {
                let mut melhor = 0;
                for (r, k) in &conta {
                    if *k > melhor {
                        melhor = *k;
                        rede = r.to_string();
                    }
                }
            }
            let mut vazios: Vec<geo::Poligono> = vec![];
            for x in trilhas.iter().filter(|x| &x.camada == cam) {
                vazios.push(vec![geo::capsula([x.x1, x.y1], [x.x2, x.y2], x.largura.max(0.02), 3)]);
            }
            for m in malhas.iter().filter(|m| &m.camada == cam) {
                vazios.extend(geo::de_contorno(&m.pontos, &m.recortes));
            }
            for p in pads.iter().filter(|p| &p.camada == cam && p.contorno.len() > 2 && p.rede != rede) {
                vazios.extend(geo::alargar(&geo::de_contorno(&p.contorno, &[]), 0.1));
            }
            trilhas.retain(|x| &x.camada != cam);
            malhas.retain(|m| &m.camada != cam);
            let a = geo::alargar(&geo::de_contorno(contorno, &[]), -0.25);
            let cobre = if vazios.is_empty() { a } else { geo::diferenca(&a, &geo::unir(vazios)) };
            let mut ilhas: Vec<geo::Poligono> = cobre.into_iter().filter(|g| geo::area_do_poligono(g) > 0.2).collect();
            ilhas.sort_by(|a, b| geo::area_do_poligono(b).partial_cmp(&geo::area_do_poligono(a)).unwrap());
            for (i, g) in ilhas.into_iter().enumerate() {
                let mut aneis = g.into_iter();
                let fora = aneis.next().unwrap_or_default();
                malhas.push(Malha { camada: cam.clone(), rede: if i == 0 { rede.clone() } else { String::new() }, pontos: fora, recortes: aneis.collect() });
            }
            let fim = if rede.is_empty() { t!(", mas o arquivo não informa a rede da camada.") } else { t!(" e a rede {0} foi atribuída pelo nome da camada.", rede) };
            self.avisos.push(t!("A camada {0} é um plano desenhado em negativo: o cobre foi calculado", cam) + &fim);
        }
    }

    fn empilhamento(&self) -> (Vec<Camada>, f64) {
        let (r, k) = (self.raiz, self.esc);
        let specs: HashMap<&str, No> = todos(r, "Spec").map(|s| (s.attribute("name").unwrap_or(""), s)).collect();
        let func: HashMap<&str, &str> = todos(r, "Layer").map(|c| (c.attribute("name").unwrap_or(""), c.attribute("layerFunction").unwrap_or(""))).collect();
        let Some(st) = todos(r, "Stackup").next() else { return (vec![], 1.6) };
        let mut camadas: Vec<No> = todos(st, "StackupLayer").collect();
        camadas.sort_by(|a, b| n(*a, "sequence").partial_cmp(&n(*b, "sequence")).unwrap());
        let mut saida = vec![];
        for sl in camadas {
            let nome = sl.attribute("layerOrGroupRef").unwrap_or("");
            let f = func.get(nome).copied().unwrap_or("");
            let cobre = matches!(f, "CONDUCTOR" | "SIGNAL" | "PLANE" | "MIXED");
            if !cobre && !f.starts_with("DIEL") {
                continue;
            }
            let (mut er, mut mat) = (None, String::new());
            if let Some(sp) = filho(sl, "SpecRef").and_then(|x| specs.get(x.attribute("id").unwrap_or("")).copied()) {
                for d in todos(sp, "Dielectric") {
                    if d.attribute("type") == Some("DIELECTRIC_CONSTANT") {
                        if let Some(p) = filho(d, "Property") {
                            er = Some(n(p, "value")).filter(|v| *v != 0.0);
                        }
                    }
                }
                if let Some(g) = filho(sp, "General").and_then(|g| filho(g, "Property")) {
                    mat = g.attribute("text").unwrap_or("").to_string();
                }
            }
            let e = n(sl, "thickness") * k;
            saida.push(if cobre { Camada { nome: nome.into(), tipo: "cobre", espessura: e, er, material: mat } } else { Camada { nome: nome.into(), tipo: "isolante", espessura: e, er, material: mat } });
        }
        let total = n(st, "overallThickness") * k;
        (saida, if total == 0.0 { 1.6 } else { total })
    }

    fn largura(&self, e: No) -> f64 {
        if let Some(ld) = filho(e, "LineDesc") {
            return n(ld, "lineWidth") * self.esc;
        }
        filho(e, "LineDescRef").and_then(|r| self.larguras.get(r.attribute("id").unwrap_or("")).copied()).unwrap_or(0.0)
    }

    /// Segmentos (x1, y1, x2, y2, largura) de Line, Arc e Polyline.
    fn segmentos(&self, base: P, e: No) -> Vec<[f64; 5]> {
        let k = self.esc;
        let larg = self.largura(e);
        let pts: Vec<P> = match e.tag_name().name() {
            "Line" => vec![[n(e, "startX") * k, n(e, "startY") * k], [n(e, "endX") * k, n(e, "endY") * k]],
            "Arc" => {
                let a = [n(e, "startX") * k, n(e, "startY") * k];
                let mut v = vec![a];
                v.extend(arco(a[0], a[1], n(e, "endX") * k, n(e, "endY") * k, n(e, "centerX") * k, n(e, "centerY") * k, e.attribute("clockwise") == Some("true")));
                v
            }
            "Polyline" => self.poli(e, k),
            _ => return vec![],
        };
        pts.windows(2).map(|q| [q[0][0] + base[0], q[0][1] + base[1], q[1][0] + base[0], q[1][1] + base[1], larg]).collect()
    }

    fn base(&self, fe: No) -> P {
        filho(fe, "Location").map(|l| [n(l, "x") * self.esc, n(l, "y") * self.esc]).unwrap_or([0.0, 0.0])
    }

    fn cobre(&self, lf: No, camada: &str, trilhas: &mut Vec<Trilha>, pads: &mut Vec<Pad>, malhas: &mut Vec<Malha>) {
        for s in filhos(lf, "Set") {
            let rede = rede_de(s);
            for fe in filhos(s, "Features") {
                let base = self.base(fe);
                for e in fe.descendants().filter(|c| c.is_element()) {
                    match e.tag_name().name() {
                        "Line" | "Arc" | "Polyline" => {
                            for q in self.segmentos(base, e) {
                                trilhas.push(Trilha { camada: camada.into(), rede: rede.clone(), x1: q[0], y1: q[1], x2: q[2], y2: q[3], largura: q[4] });
                            }
                        }
                        "Contour" => {
                            let Some(p) = filho(e, "Polygon") else { continue };
                            let mover = |v: Vec<P>| -> Vec<P> { v.into_iter().map(|q| [q[0] + base[0], q[1] + base[1]]).collect() };
                            let pts = mover(self.poli(p, self.esc));
                            let rec = filhos(e, "Cutout").map(|c| mover(self.poli(c, self.esc))).collect();
                            if pts.len() >= 3 {
                                malhas.push(Malha { camada: camada.into(), rede: rede.clone(), pontos: pts, recortes: rec });
                            }
                        }
                        _ => {}
                    }
                }
            }
            for p in filhos(s, "Pad") {
                let Some(forma) = filho(p, "StandardPrimitiveRef").or_else(|| filho(p, "UserPrimitiveRef")).and_then(|r| self.formas.get(r.attribute("id").unwrap_or(""))) else { continue };
                let (pts, x, y) = self.colocar(forma, p);
                let pin = filho(p, "PinRef");
                pads.push(Pad {
                    camada: camada.into(), rede: rede.clone(), x, y, contorno: pts,
                    peca: pin.and_then(|q| q.attribute("componentRef")).unwrap_or("").to_string(),
                    pino: pin.and_then(|q| q.attribute("pin")).unwrap_or("").to_string(),
                });
            }
        }
    }

    fn furos(&self, lf: No, furos: &mut Vec<Furo>) {
        let k = self.esc;
        for s in filhos(lf, "Set") {
            for h in todos(s, "Hole") {
                furos.push(Furo { x: n(h, "x") * k, y: n(h, "y") * k, diametro: n(h, "diameter") * k, tipo: h.attribute("platingStatus").unwrap_or("VIA").to_string(), rede: rede_de(s) });
            }
            for h in todos(s, "SlotCavity") {
                if let Some(loc) = filho(h, "Location") {
                    let d = filho(h, "Oval").map(|ov| n(ov, "width").min(n(ov, "height")) * k).unwrap_or(0.6);
                    furos.push(Furo { x: n(loc, "x") * k, y: n(loc, "y") * k, diametro: d, tipo: "RASGO".into(), rede: rede_de(s) });
                }
            }
        }
    }

    fn serigrafia(&self, lf: No, lado: &'static str, saida: &mut Vec<(&'static str, f64, Vec<P>)>) {
        for s in filhos(lf, "Set") {
            for fe in filhos(s, "Features") {
                let base = self.base(fe);
                for e in fe.descendants().filter(|c| c.is_element() && matches!(c.tag_name().name(), "Line" | "Arc" | "Polyline")) {
                    let segs = self.segmentos(base, e);
                    if let Some(p) = segs.first() {
                        let mut pts = vec![[p[0], p[1]]];
                        pts.extend(segs.iter().map(|q| [q[2], q[3]]));
                        saida.push((lado, p[4].max(0.1), pts));
                    }
                }
            }
        }
    }

    fn pecas(&self, passo: No, pads: &[Pad], lados: &HashMap<&str, &str>) -> Vec<Peca> {
        static FIM: OnceLock<Regex> = OnceLock::new();
        let fim = FIM.get_or_init(|| Regex::new(r"_\d+$").unwrap());
        let (mut valores, mut descr): (HashMap<&str, &str>, HashMap<&str, &str>) = (HashMap::new(), HashMap::new());
        for it in todos(self.raiz, "BomItem") {
            let val = todos(it, "Textual").find(|x| x.attribute("textualCharacteristicName") == Some("Value")).and_then(|x| x.attribute("textualCharacteristicValue")).unwrap_or("");
            for rd in filhos(it, "RefDes") {
                valores.insert(rd.attribute("name").unwrap_or(""), val);
                descr.insert(rd.attribute("name").unwrap_or(""), it.attribute("description").unwrap_or(""));
            }
        }
        let mut corpos: HashMap<&str, Vec<P>> = HashMap::new();
        for pk in filhos(passo, "Package") {
            let mut pts = vec![];
            // o desenho de montagem é o corpo do componente; o Outline costuma ser a área de folga
            let montagem = filho(pk, "AssemblyDrawing").and_then(|a| filho(a, "Outline")).and_then(|o| filho(o, "Polygon"));
            let folga = filho(pk, "Outline").and_then(|o| filho(o, "Polygon"));
            for p in [montagem, folga].into_iter().flatten() {
                pts = self.poli(p, self.esc);
                if pts.len() >= 3 {
                    break;
                }
            }
            corpos.insert(pk.attribute("name").unwrap_or(""), pts);
        }
        let mut por_ref: HashMap<&str, Vec<(String, String)>> = HashMap::new();
        for p in pads.iter().filter(|p| !p.peca.is_empty()) {
            let l = por_ref.entry(&p.peca).or_default();
            if !l.iter().any(|x| x.0 == p.pino) {
                l.push((p.pino.clone(), p.rede.clone()));
            }
        }
        let mut saida: Vec<Peca> = vec![];
        for c in filhos(passo, "Component") {
            let ref_ = c.attribute("refDes").unwrap_or("");
            let pk = c.attribute("packageRef").unwrap_or("");
            let (corpo, x, y) = self.colocar(corpos.get(pk).map(|v| v.as_slice()).unwrap_or(&[]), c);
            let base = fim.replace(pk, "").into_owned();
            let part = c.attribute("part").unwrap_or("");
            let valor = match valores.get(ref_).filter(|v| !v.is_empty()) {
                Some(v) => v.to_string(),
                None => {
                    let marca = format!("{base}_");
                    if !base.is_empty() && part.contains(&marca) { part.split_once(&marca).unwrap().1.to_string() } else { part.to_string() }
                }
            };
            let peca = Peca {
                ref_: ref_.into(), valor, encapsulamento: base, descricao: descr.get(ref_).copied().unwrap_or("").to_string(), x, y,
                rotacao: filho(c, "Xform").map(|xf| n(xf, "rotation")).unwrap_or(0.0),
                lado: if lados.get(c.attribute("layerRef").unwrap_or("")) == Some(&"BOTTOM") { "base" } else { "topo" },
                contorno: corpo, pinos: por_ref.get(ref_).cloned().unwrap_or_default(), montada: true, ..Default::default()
            };
            match saida.iter().position(|q| q.ref_ == ref_) {
                Some(i) => saida[i] = peca,
                None => saida.push(peca),
            }
        }
        saida
    }

    fn contorno(&mut self, passo: No, trilhas: &[Trilha], pads: &[Pad]) -> Vec<P> {
        if let Some(p) = filho(passo, "Profile").and_then(|pf| filho(pf, "Polygon")) {
            let pts = self.poli(p, self.esc);
            if pts.len() >= 3 {
                return pts;
            }
        }
        let xs: Vec<f64> = trilhas.iter().flat_map(|x| [x.x1, x.x2]).chain(pads.iter().map(|p| p.x)).collect();
        let ys: Vec<f64> = trilhas.iter().flat_map(|x| [x.y1, x.y2]).chain(pads.iter().map(|p| p.y)).collect();
        if xs.is_empty() {
            return vec![];
        }
        self.avisos.push(t!("O arquivo não informa o contorno da placa: foi adotado um retângulo em torno do cobre."));
        let (a, c) = xs.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |m, v| (m.0.min(*v), m.1.max(*v)));
        let (b, d) = ys.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |m, v| (m.0.min(*v), m.1.max(*v)));
        vec![[a - 2.0, b - 2.0], [c + 2.0, b - 2.0], [c + 2.0, d + 2.0], [a - 2.0, d + 2.0]]
    }
}
