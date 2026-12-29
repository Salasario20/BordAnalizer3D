//! Esquema do Eagle 6 em diante e do Fusion (.sch), no mesmo desenho do KiCad. Só leitura.

use std::collections::HashMap;
use std::path::Path;
use std::sync::OnceLock;

use regex::Regex;
use roxmltree::{Document, Node};
use serde_json::json;

use super::altium::cheio_de;
use super::{bandeira, circulo, linha, nome_de, orientar, paragrafo, texto, Esquema, Folha, No, Pino, Prim, FINA, MAX_FOLHAS};
use crate::erro;
use crate::erro::Res;
use crate::geo::P;
use crate::leitores::eagle::{curva, rot};

type El<'a> = Node<'a, 'a>;

fn camada(c: i64, padrao: &'static str) -> &'static str {
    match c { 94 => "corpo", 95 | 96 => "ref", 91 => "fio", 92 => "barramento", 97 => "nota", 90 => "folha", _ => padrao }
}

fn g(e: El, k: &str, padrao: f64) -> f64 {
    match e.attribute(k) { Some(v) => v.trim().parse().unwrap_or(padrao), None => padrao }
}

fn at<'a>(e: El<'a>, k: &str) -> &'a str {
    e.attribute(k).unwrap_or("")
}

fn giro(e: El) -> (f64, bool) {
    rot(e.attribute("rot"))
}

fn filhos<'a>(e: El<'a>, tag: &'a str) -> impl Iterator<Item = El<'a>> {
    e.children().filter(move |c| c.is_element() && c.tag_name().name() == tag)
}

/// Os elementos no fim de um caminho "a/b/c".
fn achar<'a>(e: El<'a>, caminho: &str) -> Vec<El<'a>> {
    let mut atuais = vec![e];
    for parte in caminho.split('/') {
        atuais = atuais.iter().flat_map(|n| n.children().filter(|c| c.is_element() && (parte == "*" || c.tag_name().name() == parte))).collect();
    }
    atuais
}

/// No Eagle, !RESET é o nome com barra em cima; a barra termina no próximo ! ou no fim.
fn exclama(t: &str) -> String {
    static R: OnceLock<Regex> = OnceLock::new();
    if !t.contains('!') {
        return t.to_string();
    }
    R.get_or_init(|| Regex::new(r"!([^!]+)!?").unwrap()).replace_all(t, "~{${1}}").into_owned()
}

/// Leva o ponto do símbolo para a folha, e o giro que acompanha.
struct Lugar {
    x0: f64,
    y0: f64,
    k: f64,
    c: f64,
    s: f64,
}

impl Lugar {
    fn folha() -> Self {
        Lugar { x0: 0.0, y0: 0.0, k: 1.0, c: 1.0, s: 0.0 }
    }
    fn m(&self, x: f64, y: f64) -> P {
        [self.x0 + self.k * x * self.c - y * self.s, -(self.y0 + self.k * x * self.s + y * self.c)]
    }
    /// (M0, M1, M2, M3)
    fn matriz(&self) -> [f64; 4] {
        [self.k * self.c, -self.s, self.k * self.s, self.c]
    }
}

struct Lib<'a> {
    sim: HashMap<&'a str, El<'a>>,
    dev: HashMap<&'a str, El<'a>>,
}

struct EagleSch<'a> {
    e: Esquema,
    libs: Vec<Lib<'a>>,
    por_chave: HashMap<(&'a str, Option<&'a str>), usize>,
}

pub fn ler_eagle(caminho: &str) -> Res<Esquema> {
    let nome = nome_de(caminho);
    let b = std::fs::read(caminho).map_err(|e| erro!("Não foi possível abrir {0} ({1}).", nome, crate::abrir::motivo(&e)))?;
    if b[..b.len().min(20000)].windows(8).any(|w| w == b"<!ENTITY") {
        return Err(erro!("{0} tem um cabeçalho recusado por segurança. Salve novamente no Eagle.", nome));
    }
    let texto_xml = String::from_utf8_lossy(&b);
    let opcoes = roxmltree::ParsingOptions { allow_dtd: true, ..Default::default() };
    let doc = Document::parse_with_options(&texto_xml, opcoes).ok();
    let Some(r) = doc.as_ref().and_then(|d| achar(d.root_element(), "drawing/schematic").into_iter().next()) else {
        return Err(erro!("{0} não é um esquema do Eagle, ou está incompleto.", nome));
    };
    let mut s = EagleSch { e: Esquema::novo(vec![caminho.to_string()]), libs: vec![], por_chave: HashMap::new() };
    for l in achar(r, "libraries/library") {
        let i = s.libs.len();
        s.libs.push(Lib { sim: achar(l, "symbols/symbol").into_iter().map(|x| (at(x, "name"), x)).collect(), dev: achar(l, "devicesets/deviceset").into_iter().map(|x| (at(x, "name"), x)).collect() });
        s.por_chave.insert((at(l, "name"), Some(at(l, "urn"))), i);
        s.por_chave.entry((at(l, "name"), None)).or_insert(i);
    }
    let base = Path::new(&nome).file_stem().map(|x| x.to_string_lossy().into_owned()).unwrap_or_default();
    s.folhas(r, "", &base);
    // projeto em módulos: cada uso do módulo tem as folhas dele, com o prefixo no nome dos componentes
    let mut usos: Vec<(&str, &str)> = vec![];
    for i in r.descendants().filter(|n| n.is_element() && n.tag_name().name() == "moduleinst") {
        let par = (at(i, "name"), at(i, "module"));
        if !usos.contains(&par) {
            usos.push(par);
        }
    }
    let mods: HashMap<&str, El> = achar(r, "modules/module").into_iter().map(|m| (at(m, "name"), m)).collect();
    for (inst, m) in usos {
        if let (Some(modulo), true) = (mods.get(m), s.e.folhas.len() < MAX_FOLHAS) {
            s.folhas(*modulo, &format!("{inst}:"), inst);
        }
    }
    Ok(s.e)
}

type Pontas<'a> = HashMap<(&'a str, &'a str, &'a str), Vec<(usize, usize)>>;

impl<'a> EagleSch<'a> {
    fn folhas(&mut self, r: El<'a>, pre: &str, nome: &str) {
        let partes: HashMap<&str, El> = achar(r, "parts/part").into_iter().map(|p| (at(p, "name"), p)).collect();
        let fs = achar(r, "sheets/sheet");
        for (k, s) in fs.iter().enumerate() {
            if self.e.folhas.len() >= MAX_FOLHAS {
                return;
            }
            let mut f = Folha::nova(if fs.len() == 1 { nome.to_string() } else { format!("{nome} {}", k + 1) }, None);
            let sem_troca = HashMap::new();
            for d in achar(*s, "plain/*") {
                f.livres.extend(self.desenho(d, &Lugar::folha(), &sem_troca, "nota"));
            }
            let mut pontas: Pontas = HashMap::new();
            for i in achar(*s, "instances/instance") {
                self.instancia(&mut f, i, &partes, pre, &mut pontas);
            }
            for n in achar(*s, "nets/net") {
                let rede = format!("{pre}{}", at(n, "name"));
                let no = No::Rede(rede.clone());
                self.e.rotulo(&no, &rede, 3);
                let id = self.e.u.id(&no);
                for q in n.descendants().filter(|q| q.is_element()) {
                    match q.tag_name().name() {
                        "wire" => {
                            let pts: Vec<P> = curva([g(q, "x1", 0.0), g(q, "y1", 0.0)], [g(q, "x2", 0.0), g(q, "y2", 0.0)], g(q, "curve", 0.0)).into_iter().map(|p| [p[0], -p[1]]).collect();
                            f.fio(Some(id), vec![linha("fio", g(q, "width", FINA), &pts, false, 0)]);
                        }
                        "junction" => f.fio(Some(id), vec![circulo("fio", 0.0, g(q, "x", 0.0), -g(q, "y", 0.0), 0.45, "fio")]),
                        "label" => {
                            let (a, esp) = giro(q);
                            let an = a.to_radians();
                            let (c, st) = (if esp { -an.cos() } else { an.cos() }, an.sin());
                            let tam = g(q, "size", 1.778) * 0.72;
                            let quarto = (a / 90.0).round_ties_even() as i64;
                            if at(q, "xref") == "yes" {
                                f.fio(Some(id), vec![bandeira("global", g(q, "x", 0.0), -g(q, "y", 0.0), if esp { (2 - quarto).rem_euclid(4) } else { quarto.rem_euclid(4) }, tam, "g:bidirectional", &exclama(at(n, "name")))]);
                            } else {
                                let (rot, h, v) = orientar(c, -st, -st, -an.cos(), -1, 1);
                                f.fio(Some(id), vec![texto("rotulo", g(q, "x", 0.0), -g(q, "y", 0.0), rot, tam, h, v, &exclama(at(n, "name")), 0)]);
                            }
                        }
                        "pinref" => {
                            for (peca, pino) in pontas.get(&(at(q, "part"), at(q, "gate"), at(q, "pin"))).into_iter().flatten() {
                                f.pecas[*peca].pinos[*pino].no = Some(id);
                            }
                        }
                        _ => {}
                    }
                }
            }
            for b in achar(*s, "busses/bus") {
                for q in b.descendants().filter(|q| q.is_element() && q.tag_name().name() == "wire") {
                    f.fio(None, vec![linha("barramento", g(q, "width", 0.0).max(0.5), &[[g(q, "x1", 0.0), -g(q, "y1", 0.0)], [g(q, "x2", 0.0), -g(q, "y2", 0.0)]], false, 0)]);
                }
            }
            self.e.folhas.push(f);
        }
    }

    fn instancia(&mut self, f: &mut Folha, i: El<'a>, partes: &HashMap<&str, El<'a>>, pre: &str, pontas: &mut Pontas<'a>) {
        let Some(p) = partes.get(at(i, "part")).copied() else { return };
        let lib = self.por_chave.get(&(at(p, "library"), Some(at(p, "library_urn")))).or_else(|| self.por_chave.get(&(at(p, "library"), None))).map(|k| &self.libs[*k]);
        let Some(ds) = lib.and_then(|l| l.dev.get(at(p, "deviceset"))).copied() else { return };
        let gates = achar(ds, "gates/gate");
        let Some(sim) = gates.iter().find(|x| x.attribute("name") == i.attribute("gate")).and_then(|x| lib.and_then(|l| l.sim.get(at(*x, "symbol")))).copied() else { return };
        let dev = achar(ds, "devices/device").into_iter().find(|d| at(*d, "name") == at(p, "device"));
        let mut pads: HashMap<(&str, &str), Vec<String>> = HashMap::new();
        for c in dev.map(|d| achar(d, "connects/connect")).unwrap_or_default() {
            pads.insert((at(c, "gate"), at(c, "pin")), at(c, "pad").split_whitespace().map(String::from).collect());
        }
        let tem_corpo = dev.map_or(false, |d| !at(d, "package").is_empty());
        let valor = if !at(p, "value").is_empty() { at(p, "value").to_string() } else if at(ds, "uservalue") != "yes" { format!("{}{}", at(p, "deviceset"), at(p, "device")) } else { String::new() };
        let valor = valor.replace('*', at(p, "technology"));
        let k = f.peca(if tem_corpo { format!("{pre}{}", at(p, "name")) } else { String::new() }, valor.clone());
        let (a, esp) = giro(i);
        let (s, c) = a.to_radians().sin_cos();
        let lugar = Lugar { x0: g(i, "x", 0.0), y0: g(i, "y", 0.0), k: if esp { -1.0 } else { 1.0 }, c, s };
        let solto = at(i, "smashed") == "yes";
        let porta = at(i, "gate");
        let sufixo = if gates.len() > 1 && porta.chars().count() < 3 && !porta.contains('$') { porta } else { "" };
        let troca: HashMap<&str, String> = HashMap::from([(">NAME", format!("{pre}{}{sufixo}", at(p, "name"))), (">VALUE", valor), (">PART", at(p, "name").to_string()), (">GATE", porta.to_string())]);
        let mut letras: Vec<Prim> = vec![];
        for d in sim.children().filter(|d| d.is_element()) {
            match d.tag_name().name() {
                "pin" => {
                    let vazio = vec![];
                    self.pino(d, &lugar, &mut f.pecas[k], &mut letras, pads.get(&(porta, at(d, "name"))).unwrap_or(&vazio));
                    pontas.entry((at(i, "part"), porta, at(d, "name"))).or_default().push((k, f.pecas[k].pinos.len() - 1));
                }
                "text" => {
                    if !(solto && troca.contains_key(d.text().unwrap_or("").trim().to_uppercase().as_str())) {
                        letras.extend(self.desenho(d, &lugar, &troca, "corpo"));
                    }
                }
                _ => {
                    let novos = self.desenho(d, &lugar, &troca, "corpo");
                    f.pecas[k].prims.extend(novos);
                }
            }
        }
        if solto {
            for t in filhos(i, "attribute") {
                if let Some(v) = troca.get(format!(">{}", at(t, "name")).as_str()).filter(|_| at(t, "display") != "off") {
                    letras.extend(Self::escrito(t, v, &Lugar::folha(), "ref"));
                }
            }
        }
        let prims = &mut f.pecas[k].prims;
        prims.sort_by_key(|z| if cheio_de(z) { 0 } else { 1 });
        prims.extend(letras);
    }

    fn pino(&mut self, d: El, lugar: &Lugar, q: &mut super::PecaE, letras: &mut Vec<Prim>, pads: &[String]) {
        let ang = giro(d).0.to_radians();
        let (x, y) = (g(d, "x", 0.0), g(d, "y", 0.0));
        let c = match d.attribute("length") { Some("point") => 0.0, Some("short") => 2.54, Some("middle") => 5.08, _ => 7.62 };
        let (a, b) = (lugar.m(x, y), lugar.m(x + c * ang.cos(), y + c * ang.sin()));
        let nome = at(d, "name");
        q.pinos.push(Pino { x: a[0], y: a[1], nums: if pads.is_empty() { vec![nome.to_string()] } else { pads.to_vec() }, no: None, xc: b[0], yc: b[1] });
        for k in pads {
            q.nomear(k, nome.split('@').next().unwrap_or("").replace('!', ""));
        }
        let m = lugar.matriz();
        let (dx, dy) = (m[0] * ang.cos() + m[1] * ang.sin(), -(m[2] * ang.cos() + m[3] * ang.sin()));
        let fun = at(d, "function");
        let bola = if fun.contains("dot") && c != 0.0 { 0.7 } else { 0.0 };
        if c != 0.0 {
            q.prims.push(linha("pino", FINA, &[a, [b[0] - dx * 2.0 * bola, b[1] - dy * 2.0 * bola]], false, 0));
        }
        if bola != 0.0 {
            q.prims.push(circulo("corpo", FINA, b[0] - dx * bola, b[1] - dy * bola, bola, 0));
        }
        if fun.contains("clk") {
            q.prims.push(linha("corpo", FINA, &[[b[0] - dy * 0.9, b[1] + dx * 0.9], [b[0] + dx * 1.6, b[1] + dy * 1.6], [b[0] + dy * 0.9, b[1] - dx * 0.9]], false, 0));
        }
        let em_pe = dy.abs() > dx.abs();
        let (rot, h) = if em_pe { (90, if dy < 0.0 { -1 } else { 1 }) } else { (0, if dx > 0.0 { -1 } else { 1 }) };
        let v = d.attribute("visible").unwrap_or("both");
        if matches!(v, "both" | "pin") {
            letras.push(texto("nome_pino", b[0] + dx * 1.6, b[1] + dy * 1.6, rot, 1.3, h, 0, &exclama(nome.split('@').next().unwrap_or("")), 0));
        }
        if matches!(v, "both" | "pad") && !pads.is_empty() && c != 0.0 {
            let (mx, my) = ((a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0);
            letras.push(texto("num_pino", mx - if em_pe { 0.3 } else { 0.0 }, my - if em_pe { 0.0 } else { 0.3 }, rot, 1.15, 0, 1, &format!("{}{}", pads[0], if pads.len() > 1 { "…" } else { "" }), 0));
        }
    }

    fn escrito(d: El, t: &str, lugar: &Lugar, cor: &str) -> Vec<Prim> {
        let (a, esp) = giro(d);
        let an = a.to_radians();
        let k = if esp { -1.0 } else { 1.0 };
        let m = lugar.matriz();
        let vira = |x: f64, y: f64| (m[0] * x + m[1] * y, -(m[2] * x + m[3] * y));
        let al: Vec<&str> = d.attribute("align").filter(|s| !s.is_empty()).unwrap_or("bottom-left").split('-').collect();
        let v = match al[0] { "bottom" => 1, "top" => -1, _ => 0 };
        let h = if al.contains(&"left") { -1 } else if al.contains(&"right") { 1 } else { 0 };
        let (fx, fy) = vira(k * an.cos(), if esp { -an.sin() } else { k * an.sin() });
        let (ux, uy) = vira(-an.sin(), an.cos());
        let (rot, h, v) = orientar(fx, fy, ux, uy, h, v);
        let o = lugar.m(g(d, "x", 0.0), g(d, "y", 0.0));
        paragrafo(cor, o[0], o[1], rot, g(d, "size", 1.778) * 0.72, h, v, t, 0)
    }

    fn desenho(&self, d: El, lugar: &Lugar, troca: &HashMap<&str, String>, padrao: &'static str) -> Vec<Prim> {
        let cam = g(d, "layer", 94.0) as i64;
        if matches!(cam, 93 | 98 | 99) {
            return vec![];
        }
        let cor = camada(cam, padrao);
        let m = |p: P| lugar.m(p[0], p[1]);
        let ou_fina = |w: f64| if w == 0.0 { FINA } else { w };
        let quatro = || (g(d, "x1", 0.0), g(d, "y1", 0.0), g(d, "x2", 0.0), g(d, "y2", 0.0));
        match d.tag_name().name() {
            "wire" => {
                let (x1, y1, x2, y2) = quatro();
                let p: Vec<P> = curva([x1, y1], [x2, y2], g(d, "curve", 0.0)).into_iter().map(m).collect();
                vec![linha(cor, ou_fina(g(d, "width", FINA)), &p, false, 0)]
            }
            "circle" => {
                let w = g(d, "width", 0.0);
                let o = lugar.m(g(d, "x", 0.0), g(d, "y", 0.0));
                vec![circulo(cor, ou_fina(w), o[0], o[1], g(d, "radius", 0.0), if w != 0.0 { json!(0) } else { json!(cor) })]
            }
            "rectangle" => {
                let (x1, y1, x2, y2) = quatro();
                let (a, cx, cy) = (giro(d).0.to_radians(), (x1 + x2) / 2.0, (y1 + y2) / 2.0);
                let gira = |x: f64, y: f64| m([cx + (x - cx) * a.cos() - (y - cy) * a.sin(), cy + (x - cx) * a.sin() + (y - cy) * a.cos()]);
                vec![linha(cor, 0.01, &[gira(x1, y1), gira(x2, y1), gira(x2, y2), gira(x1, y2)], true, cor)]
            }
            "polygon" => {
                let v: Vec<P> = filhos(d, "vertex").map(|q| m([g(q, "x", 0.0), g(q, "y", 0.0)])).collect();
                if v.len() > 2 { vec![linha(cor, ou_fina(g(d, "width", FINA)), &v, true, cor)] } else { vec![] }
            }
            "text" => {
                let mut t = d.text().unwrap_or("").trim_matches('\n').to_string();
                if t.trim().starts_with('>') {
                    t = troca.get(t.trim().to_uppercase().as_str()).cloned().unwrap_or_default();
                }
                if t.trim().is_empty() { vec![] } else { Self::escrito(d, &t, lugar, cor) }
            }
            "frame" => {
                let (x1, y1, x2, y2) = quatro();
                [0.0, 3.81].iter().map(|e| linha(cor, 0.2, &[m([x1 + e, y1 + e]), m([x2 - e, y1 + e]), m([x2 - e, y2 - e]), m([x1 + e, y2 - e])], true, 0)).collect()
            }
            _ => vec![],
        }
    }
}
