//! Esquema do KiCad 6 em diante (.kicad_sch).

use std::collections::HashMap;
use std::path::Path;
use std::rc::Rc;

use base64::Engine;
use serde_json::{json, Value};

use super::{bandeira, circulo, linha, nome_de, normal, orientar, paragrafo, sobre, texto, Esquema, Folha, No, Prim, FINA, MAX_FOLHAS};
use crate::erro::{Erro, Res};
use crate::geo::{arco3, P};
use crate::sexpr;

/// Os esquemas são pequenos e ficam guardados entre as folhas: a árvore é dona do próprio texto.
type S = sexpr::No<'static>;
use crate::{erro, t};

fn papel(nome: &str) -> (f64, f64) {
    match nome {
        "A5" => (210.0, 148.0),
        "A4" => (297.0, 210.0),
        "A3" => (420.0, 297.0),
        "A2" => (594.0, 420.0),
        "A1" => (841.0, 594.0),
        "A0" => (1189.0, 841.0),
        "A" | "USLetter" => (279.4, 215.9),
        "B" | "USLedger" => (431.8, 279.4),
        "C" => (558.8, 431.8),
        "D" => (863.6, 558.8),
        "E" => (1117.6, 863.6),
        "USLegal" => (355.6, 215.9),
        _ => (297.0, 210.0),
    }
}

fn escape(nome: &str) -> Option<&'static str> {
    Some(match nome {
        "slash" => "/",
        "backslash" => "\\",
        "lt" => "<",
        "gt" => ">",
        "colon" => ":",
        "dblquote" => "\"",
        "space" | "return" | "tab" => " ",
        "lbrace" | "brace" => "{",
        "rbrace" => "}",
        _ => return None,
    })
}

/// Troca {slash}, {space}... pelo caractere.
pub fn limpo(t: &str) -> String {
    if !t.contains('{') {
        return t.to_string();
    }
    let mut saida = String::with_capacity(t.len());
    let mut resto = t;
    while let Some(i) = resto.find('{') {
        saida.push_str(&resto[..i]);
        let depois = &resto[i + 1..];
        let fim = depois.find(|c: char| !(c.is_alphanumeric() || c == '_')).unwrap_or(depois.len());
        match (depois[fim..].starts_with('}') && fim > 0).then(|| escape(&depois[..fim])).flatten() {
            Some(x) => {
                saida.push_str(x);
                resto = &depois[fim + 1..];
            }
            None => {
                saida.push('{');
                resto = depois;
            }
        }
    }
    saida.push_str(resto);
    saida
}

fn pt(no: &S, nome: &str) -> P {
    no.um(nome).map_or([0.0, 0.0], |x| [x.f(1), x.f(2)])
}

fn pts(no: &S) -> Vec<P> {
    no.um("pts").map(|p| p.resto().iter().filter(|x| x.nome() == "xy" && x.lista().is_some()).map(|x| [x.f(1), x.f(2)]).collect()).unwrap_or_default()
}

/// Cor própria do objeto; tudo zero é a cor do tema.
fn cor(no: Option<&S>, padrao: Value) -> Value {
    let Some(c) = no.and_then(|n| n.um("color")) else { return padrao };
    let num = |i: usize| c.itens().get(i).and_then(|x| x.texto()).and_then(|s| s.trim().parse::<f64>().ok());
    let (Some(r), Some(g), Some(b)) = (num(1), num(2), num(3)) else { return padrao };
    let (r, g, b) = (r as i64, g as i64, b as i64);
    let a = if c.tem(4) {
        match num(4) { Some(a) => a, None => return padrao }
    } else {
        1.0
    };
    if a <= 0.0 || (r == 0 && g == 0 && b == 0 && a == 0.0) {
        return padrao;
    }
    let mut s = format!("#{r:02x}{g:02x}{b:02x}");
    if a < 1.0 {
        s += &format!("{:02x}", (a * 255.0).round_ties_even() as i64);
    }
    json!(s)
}

fn cor_ou(no: Option<&S>, padrao: &str) -> Value {
    cor(no, json!(padrao))
}

fn traco(no: &S) -> (f64, Option<&S>) {
    let s = no.um("stroke");
    let w = s.map_or(0.0, |s| s.num("width", 0.0));
    (if w == 0.0 { FINA } else { w }, s)
}

fn cheio(no: &S, corpo: &str) -> Value {
    let f = no.um("fill");
    let tipo = f.and_then(|f| f.val("type")).unwrap_or("none");
    match tipo {
        "background" => json!("miolo"),
        "outline" => json!(corpo),
        _ if tipo == "color" || f.map_or(false, |f| f.um("color").is_some()) => cor(f, json!(0)),
        _ => json!(0),
    }
}

struct Letra {
    tam: f64,
    h: i32,
    v: i32,
    forte: i32,
    cor: Option<Value>,
    escondido: bool,
}

fn letra(no: Option<&S>) -> Letra {
    let e = no.and_then(|n| n.um("effects"));
    let f = e.and_then(|e| e.um("font"));
    let j = e.and_then(|e| e.um("justify"));
    let tem = |p: &str| j.map_or(false, |j| j.resto().iter().any(|x| x.texto() == Some(p)));
    let c = cor(f, Value::Null);
    Letra {
        tam: f.and_then(|f| f.um("size")).map_or(1.27, |s| s.f(1)),
        h: if tem("left") { -1 } else if tem("right") { 1 } else { 0 },
        v: if tem("bottom") { 1 } else if tem("top") { -1 } else { 0 },
        forte: f.map_or(false, |f| f.sim("bold")) as i32,
        cor: if c.is_null() { None } else { Some(c) },
        escondido: no.map_or(false, |n| n.sim("hide")) || e.map_or(false, |e| e.sim("hide")),
    }
}

/// Forma de um símbolo ou da folha. `m` leva o ponto do arquivo para a folha.
fn figura(g: &S, m: &dyn Fn(f64, f64) -> P, corpo: &str) -> Option<Prim> {
    let tipo = g.nome();
    if !matches!(tipo, "polyline" | "rectangle" | "circle" | "arc" | "bezier") {
        return None;
    }
    let (w, s) = traco(g);
    let (c, ch) = (cor_ou(s, corpo), cheio(g, corpo));
    let leva = |p: &[P]| p.iter().map(|q| m(q[0], q[1])).collect::<Vec<P>>();
    match tipo {
        "polyline" => {
            let p = pts(g);
            (p.len() > 1).then(|| linha(c, w, &leva(&p), p.len() > 2 && p[0] == p[p.len() - 1], ch))
        }
        "rectangle" => {
            let (a, b) = (pt(g, "start"), pt(g, "end"));
            Some(linha(c, w, &[m(a[0], a[1]), m(b[0], a[1]), m(b[0], b[1]), m(a[0], b[1])], true, ch))
        }
        "circle" => {
            let o = pt(g, "center");
            let o = m(o[0], o[1]);
            Some(circulo(c, w, o[0], o[1], g.num("radius", 0.0), ch))
        }
        "arc" => {
            let p = if g.um("mid").is_some() { arco3(pt(g, "start"), pt(g, "mid"), pt(g, "end")) } else { vec![pt(g, "start"), pt(g, "end")] };
            Some(linha(c, w, &leva(&p), false, ch))
        }
        _ => {
            let p = pts(g);
            if p.len() != 4 {
                return None;
            }
            let curva: Vec<P> = (0..17).map(|i| {
                let u = i as f64 / 16.0;
                let k = [(1.0 - u).powi(3), 3.0 * u * (1.0 - u).powi(2), 3.0 * u * u * (1.0 - u), u.powi(3)];
                let v = |e: usize| (0..4).map(|n| k[n] * p[n][e]).sum::<f64>();
                m(v(0), v(1))
            }).collect();
            Some(linha(c, w, &curva, false, ch))
        }
    }
}

/// Pinos empilhados do KiCad 9 em diante: [1-3,5] são os pinos 1, 2, 3 e 5.
fn faixas(nums: &[String]) -> Vec<String> {
    let mut saida = vec![];
    for n in nums {
        let limpo = n.trim();
        let faixa = limpo.split_once('-').and_then(|(a, b)| {
            let corte = a.find(|c: char| !c.is_ascii_alphabetic()).unwrap_or(a.len());
            let (pre, ini) = a.split_at(corte);
            let fim = b.strip_prefix(pre)?;
            let digitos = |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit());
            if !digitos(ini) || !digitos(fim) {
                return None;
            }
            let (i, f) = (ini.parse::<u64>().ok()?, fim.parse::<u64>().ok()?);
            (i < f).then(|| (pre, i, f))
        });
        match faixa {
            Some((pre, i, f)) => saida.extend((i..=f.min(i + 500)).map(|k| format!("{pre}{k}"))),
            None => saida.push(limpo.to_string()),
        }
    }
    saida
}

/// Largura, altura e pontos por polegada de uma imagem PNG ou JPEG.
fn medidas_da_imagem(b: &[u8]) -> Option<(&'static str, f64, f64, f64)> {
    if b.starts_with(b"\x89PNG\r\n\x1a\n") && b.len() > 24 {
        let u = |i: usize| b.get(i..i + 4).map(|x| u32::from_be_bytes(x.try_into().unwrap()));
        let (w, h) = (u(16)? as f64, u(20)? as f64);
        let (mut i, mut dpi) = (8usize, 300.0);
        while let (Some(n), Some(tipo)) = (u(i), b.get(i + 4..i + 8)) {
            if tipo == b"pHYs" && b.get(i + 16) == Some(&1) {
                dpi = u(i + 8)? as f64 * 0.0254;
            }
            if tipo == b"IDAT" || tipo == b"IEND" {
                break;
            }
            i += 12 + n as usize;
        }
        return Some(("png", w, h, dpi));
    }
    if b.starts_with(&[0xFF, 0xD8]) {
        let (mut i, mut dpi) = (2usize, 300.0);
        while i + 4 <= b.len() {
            if b[i] != 0xFF {
                i += 1;
                continue;
            }
            let m = b[i + 1];
            if m == 0xFF || (0xD0..=0xD9).contains(&m) || m == 0x01 {
                i += if m == 0xFF { 1 } else { 2 };
                continue;
            }
            let n = u16::from_be_bytes([b[i + 2], b[i + 3]]) as usize;
            let corpo = b.get(i + 4..i + 2 + n)?;
            if m == 0xE0 && corpo.starts_with(b"JFIF\0") && corpo.len() >= 12 {
                let d = u16::from_be_bytes([corpo[8], corpo[9]]) as f64;
                dpi = match corpo[7] { 1 => d, 2 => d * 2.54, _ => dpi };
            }
            if matches!(m, 0xC0..=0xCF) && !matches!(m, 0xC4 | 0xC8 | 0xCC) && corpo.len() >= 5 {
                let (h, w) = (u16::from_be_bytes([corpo[1], corpo[2]]) as f64, u16::from_be_bytes([corpo[3], corpo[4]]) as f64);
                return Some(("jpeg", w, h, dpi));
            }
            i += 2 + n;
        }
    }
    None
}

fn imagem(q: &S) -> Vec<Prim> {
    let d: String = q.um("data").map(|x| x.resto().iter().filter_map(|i| i.texto()).collect()).unwrap_or_default();
    let so_base64: Vec<u8> = d.bytes().filter(|c| c.is_ascii_alphanumeric() || matches!(c, b'+' | b'/')).collect();
    let Ok(b) = base64::engine::general_purpose::STANDARD_NO_PAD.decode(&so_base64) else { return vec![] };
    let Some((formato, lw, lh, ppi)) = medidas_da_imagem(&b) else { return vec![] };
    if lw * lh > 40_000_000.0 {
        return vec![];
    }
    let ppi = if ppi == 0.0 { 300.0 } else { ppi };
    let k = 25.4 / (if ppi > 20.0 && ppi < 5000.0 { ppi } else { 300.0 }) * q.num("scale", 1.0);
    let [x, y] = pt(q, "at");
    let (w, h) = (lw * k, lh * k);
    vec![json!(["i", super::r3(x - w / 2.0), super::r3(y - h / 2.0), super::r3(w), super::r3(h), format!("data:image/{formato};base64,{d}")])]
}

fn quadrante(ang: f64, n: i64) -> i64 {
    ((ang / 90.0).round_ties_even() as i64).rem_euclid(n)
}

type Fios = Vec<(P, P)>;

struct Kicad {
    pasta: String,
    lidos: HashMap<String, Rc<S>>,
    e: Esquema,
    refs6: HashMap<String, (String, i64)>,
}

pub fn ler(raiz: &str) -> Res<Esquema> {
    let pasta = Path::new(raiz).parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    let mut k = Kicad { pasta, lidos: HashMap::new(), e: Esquema::novo(vec![]), refs6: HashMap::new() };
    let r = k.ler(raiz)?;
    if let Some(si) = r.um("symbol_instances") {
        for p in si.todos("path") {
            k.refs6.insert(p.s(1).to_string(), (p.val("reference").unwrap_or("").to_string(), p.num("unit", 1.0) as i64));
        }
    }
    let nome = Path::new(raiz).file_stem().map(|x| x.to_string_lossy().into_owned()).unwrap_or_default();
    k.folha(raiz, &format!("/{}", r.val("uuid").unwrap_or("")), "", &nome, &[])?;
    Ok(k.e)
}

/// O que cada folha precisa para ligar as coisas.
struct Ctx<'a> {
    i: usize,
    fios: &'a Fios,
    buses: &'a [Vec<P>],
}

impl Ctx<'_> {
    fn p(&self, x: f64, y: f64) -> No {
        No::Ponto(self.i, (x * 1000.0).round_ties_even() as i64, (y * 1000.0).round_ties_even() as i64)
    }
    fn no_fio(&self, x: f64, y: f64) -> Vec<P> {
        self.fios.iter().filter(|(a, b)| sobre(x, y, *a, *b)).map(|(a, _)| *a).collect()
    }
    fn no_bus(&self, x: f64, y: f64) -> bool {
        self.buses.iter().any(|p| p.windows(2).any(|ab| sobre(x, y, ab[0], ab[1])))
    }
}

/// Como o símbolo foi posto na folha.
struct Lugar {
    x0: f64,
    y0: f64,
    a: f64,
    c: f64,
    s: f64,
    d: f64,
}

impl Lugar {
    /// só o giro
    fn vira(&self, x: f64, y: f64) -> (f64, f64) {
        (self.a * x + self.c * y, self.s * x + self.d * y)
    }
    /// ponto da biblioteca (Y para cima) na folha
    fn m(&self, x: f64, y: f64) -> P {
        [self.x0 + self.a * x - self.c * y, self.y0 + self.s * x - self.d * y]
    }
}

impl Kicad {
    fn ler(&mut self, caminho: &str) -> Res<Rc<S>> {
        if let Some(r) = self.lidos.get(caminho) {
            return Ok(r.clone());
        }
        let nome = nome_de(caminho);
        let b = std::fs::read(caminho).map_err(|e| erro!("Não foi possível abrir {0} ({1}).", nome, crate::abrir::motivo(&e)))?;
        let texto = String::from_utf8_lossy(&b);
        if texto.trim_start().starts_with("EESchema") {
            return Err(erro!("O esquema {0} é do KiCad 5 ou anterior. Abra no KiCad atual e salve novamente.", nome));
        }
        let r = sexpr::ler(&texto).map(sexpr::No::dono).map_err(|e| erro!("O esquema {0} está incompleto ({1}).", nome, if e == 1 { t!("parêntese sobrando") } else { t!("arquivo cortado no meio") }))?;
        if r.nome() != "kicad_sch" {
            return Err(erro!("{0} não é um esquema do KiCad.", nome));
        }
        let r = Rc::new(r);
        self.lidos.insert(caminho.to_string(), r.clone());
        self.e.arquivos.push(caminho.to_string());
        Ok(r)
    }

    /// Uma folha para cada vez que o arquivo é usado. `longo` é o caminho do KiCad 7 em diante, `curto` o do 6.
    fn folha(&mut self, caminho: &str, longo: &str, curto: &str, nome: &str, acima: &[String]) -> Res<()> {
        let r = self.ler(caminho)?;
        let i = self.e.folhas.len();
        let (mut w, mut h) = match r.um("paper") {
            Some(pap) if pap.s(1) == "User" && pap.tem(3) => (pap.f(2), pap.f(3)),
            Some(pap) => papel(pap.s(1)),
            None => papel("A4"),
        };
        if r.um("paper").map_or(false, |p| p.palavra("portrait")) {
            (w, h) = (h, w);
        }
        let mut f = Folha::nova(nome, Some([0.0, 0.0, w, h]));
        self.e.folhas.push(Folha::default()); // guarda o lugar: as folhas chamadas entram depois desta
        Self::moldura(&mut f, &r, w, h);
        let libs: HashMap<&str, &S> = r.um("lib_symbols").map(|l| l.todos("symbol").map(|s| (s.s(1), s)).collect()).unwrap_or_default();
        let (mut fios, mut buses): (Fios, Vec<Vec<P>>) = (vec![], vec![]);
        let ponto = |x: f64, y: f64| No::Ponto(i, (x * 1000.0).round_ties_even() as i64, (y * 1000.0).round_ties_even() as i64);
        for q in r.itens().iter().filter(|q| q.lista().is_some()) {
            match q.nome() {
                tipo @ ("wire" | "bus") => {
                    let p = pts(q);
                    if p.len() < 2 {
                        continue;
                    }
                    let (w, s) = traco(q);
                    if tipo == "bus" {
                        f.fio(None, vec![linha(cor_ou(s, "barramento"), w.max(0.3), &p, false, 0)]);
                        buses.push(p);
                        continue;
                    }
                    let (a, b) = (p[0], p[p.len() - 1]);
                    fios.push((a, b));
                    self.e.u.junta(&ponto(a[0], a[1]), &ponto(b[0], b[1]));
                    let no = self.e.u.id(&ponto(a[0], a[1]));
                    f.fio(Some(no), vec![linha(cor_ou(s, "fio"), w, &p, false, 0)]);
                }
                "bus_entry" => {
                    let (a, d) = (pt(q, "at"), pt(q, "size"));
                    let b = [a[0] + d[0], a[1] + d[1]];
                    self.e.u.junta(&ponto(a[0], a[1]), &ponto(b[0], b[1]));
                    let no = self.e.u.id(&ponto(a[0], a[1]));
                    f.fio(Some(no), vec![linha("fio", FINA, &[a, b], false, 0)]);
                }
                _ => {}
            }
        }
        let cx = Ctx { i, fios: &fios, buses: &buses };
        for q in r.todos("junction") {
            let [x, y] = pt(q, "at");
            for a in cx.no_fio(x, y) {
                self.e.u.junta(&cx.p(a[0], a[1]), &cx.p(x, y));
            }
            if !cx.no_bus(x, y) {
                let d = q.num("diameter", 0.0);
                let no = self.e.u.id(&cx.p(x, y));
                f.fio(Some(no), vec![circulo(cor_ou(Some(q), "fio"), 0.0, x, y, (if d == 0.0 { 0.9144 } else { d }) / 2.0, cor_ou(Some(q), "fio"))]);
            }
        }
        for q in r.todos("no_connect") {
            let [x, y] = pt(q, "at");
            f.livres.push(linha("nc", FINA, &[[x - 0.635, y - 0.635], [x + 0.635, y + 0.635]], false, 0));
            f.livres.push(linha("nc", FINA, &[[x - 0.635, y + 0.635], [x + 0.635, y - 0.635]], false, 0));
        }
        for tipo in ["label", "global_label", "hierarchical_label"] {
            for q in r.todos(tipo) {
                self.etiqueta(&mut f, q, tipo, &cx);
            }
        }
        for q in r.itens().iter().filter(|q| q.lista().is_some()) {
            match q.nome() {
                "text" | "text_box" => Self::nota(&mut f, q, nome),
                "image" => f.livres.extend(imagem(q)),
                "symbol" => self.simbolo(&mut f, q, &libs, &cx, longo, curto),
                _ => f.livres.extend(figura(q, &|x, y| [x, y], "nota")),
            }
        }
        let mut acima = acima.to_vec();
        acima.push(caminho.to_string());
        for q in r.todos("sheet") {
            self.filha(&mut f, q, &cx, caminho, longo, curto, nome, &acima)?;
        }
        self.e.folhas[i] = f;
        Ok(())
    }

    fn moldura(f: &mut Folha, r: &S, w: f64, h: f64) {
        let tb = r.um("title_block");
        let v = |k: &str| tb.and_then(|b| b.val(k)).unwrap_or("").to_string();
        f.livres.push(linha("moldura", 0.15, &[[10.0, 10.0], [w - 10.0, 10.0], [w - 10.0, h - 10.0], [10.0, h - 10.0]], true, 0));
        let (x, y) = (w - 118.0, h - 34.0);
        let rev = if v("rev").is_empty() { String::new() } else { format!("Rev {}", v("rev")) };
        let rodape = [f.nome.clone(), v("date"), rev].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
        let cs: Vec<(String, f64, i32)> = [(v("title"), 2.4, 1), (v("company"), 1.6, 0), (rodape, 1.6, 0)].into_iter().filter(|c| !c.0.is_empty()).collect();
        f.livres.push(linha("moldura", 0.15, &[[x, h - 10.0], [x, y], [w - 10.0, y]], false, 0));
        for (k, (s, tam, forte)) in cs.iter().enumerate() {
            f.livres.push(texto("moldura", x + 4.0, y + 7.0 + k as f64 * 6.0, 0, *tam, -1, 0, s, *forte));
        }
    }

    fn etiqueta(&mut self, f: &mut Folha, q: &S, tipo: &str, cx: &Ctx) {
        let at = q.um("at");
        let (x, y, ang) = (at.map_or(0.0, |a| a.f(1)), at.map_or(0.0, |a| a.f(2)), at.map_or(0.0, |a| a.f(3)));
        let nome = q.s(1);
        let l = letra(Some(q));
        let (n, no) = (limpo(nome), cx.p(x, y));
        let nos_fios = cx.no_fio(x, y);
        for a in &nos_fios {
            self.e.u.junta(&no, &cx.p(a[0], a[1]));
        }
        let barra = cx.no_bus(x, y) && nos_fios.is_empty();
        if !barra {
            let (grupo, forca) = match tipo {
                "label" => (No::Local(cx.i, n.clone()), 2),
                "global_label" => (No::Global(n.clone()), 4),
                _ => (No::Hier(cx.i, n.clone()), 3),
            };
            self.e.u.junta(&no, &grupo);
            if tipo != "label" {
                self.e.u.junta(&no, &No::Local(cx.i, n.clone())); // na mesma folha, a etiqueta local de mesmo nome é a mesma rede
            }
            self.e.rotulo(&no, &n, forca);
        }
        let pr = if tipo == "label" {
            let em_pe = quadrante(ang, 2) == 1;
            texto(l.cor.unwrap_or(json!("rotulo")), x - if em_pe { 0.35 } else { 0.0 }, y - if em_pe { 0.0 } else { 0.35 }, if em_pe { 90 } else { 0 }, l.tam, if l.h == 0 { -1 } else { l.h }, 1, nome, l.forte)
        } else {
            let global = tipo == "global_label";
            bandeira(l.cor.unwrap_or(json!(if global { "global" } else { "hier" })), x, y, quadrante(ang, 4), l.tam, &format!("{}{}", if global { "g:" } else { "h:" }, q.val("shape").unwrap_or("input")), nome)
        };
        let id = self.e.u.id(&no);
        f.fio(if barra { None } else { Some(id) }, vec![pr]);
    }

    fn nota(f: &mut Folha, q: &S, nome_folha: &str) {
        let at = q.um("at");
        let (mut x, mut y, mut ang) = (at.map_or(0.0, |a| a.f(1)), at.map_or(0.0, |a| a.f(2)), at.map_or(0.0, |a| a.f(3)));
        let l = letra(Some(q));
        if l.escondido {
            return;
        }
        let t = limpo(q.s(1)).replace("\\n", "\n").replace("${SHEETNAME}", nome_folha);
        if q.nome() == "text_box" {
            let s = pt(q, "size");
            let (w, st) = traco(q);
            f.livres.push(linha(cor_ou(st, "nota"), w, &[[x, y], [x + s[0], y], [x + s[0], y + s[1]], [x, y + s[1]]], true, cheio(q, "nota")));
            x = match l.h { -1 => x + 1.0, 0 => x + s[0] / 2.0, _ => x + s[0] - 1.0 };
            y = match l.v { -1 => y + 1.0, 0 => y + s[1] / 2.0, _ => y + s[1] - 1.0 };
            ang = 0.0;
        }
        let a = ang.to_radians();
        let (rot, h, v) = orientar(a.cos(), -a.sin(), -a.sin(), -a.cos(), l.h, l.v);
        f.livres.extend(paragrafo(l.cor.unwrap_or(json!("nota")), x, y, rot, l.tam, h, v, &t, l.forte));
    }

    #[allow(clippy::too_many_arguments)]
    fn simbolo(&mut self, f: &mut Folha, q: &S, libs: &HashMap<&str, &S>, cx: &Ctx, longo: &str, curto: &str) {
        let at = q.um("at");
        let (x0, y0, ang) = (at.map_or(0.0, |a| a.f(1)), at.map_or(0.0, |a| a.f(2)), at.map_or(0.0, |a| a.f(3)));
        // com Y para baixo
        let (mut a, mut c, mut s, mut d) = match quadrante(ang, 4) { 0 => (1.0, 0.0, 0.0, 1.0), 1 => (0.0, 1.0, -1.0, 0.0), 2 => (-1.0, 0.0, 0.0, -1.0), _ => (0.0, -1.0, 1.0, 0.0) };
        if let Some(esp) = q.um("mirror") {
            if esp.palavra("x") {
                (s, d) = (-s, -d);
            }
            if esp.palavra("y") {
                (a, c) = (-a, -c);
            }
        }
        let lugar = Lugar { x0, y0, a, c, s, d };
        let mut prop: Vec<(&str, &S)> = vec![];
        for p in q.todos("property").filter(|p| p.tem(2)) {
            match prop.iter_mut().find(|x| x.0 == p.s(1)) {
                Some(x) => x.1 = p,
                None => prop.push((p.s(1), p)),
            }
        }
        let da_prop = |k: &str| prop.iter().find(|x| x.0 == k).map_or("", |x| x.1.s(2)).to_string();
        let (mut ref_, mut uni, valor) = (da_prop("Reference"), q.num("unit", 1.0) as i64, da_prop("Value"));
        if let Some((r6, u6)) = self.refs6.get(&format!("{curto}/{}", q.val("uuid").unwrap_or(""))) {
            if !r6.is_empty() {
                ref_ = r6.clone();
            }
            uni = *u6;
        }
        for pr in q.um("instances").into_iter().flat_map(|i| i.todos("project")) {
            for c7 in pr.todos("path").filter(|c7| c7.s(1) == longo && c7.itens().get(1).map_or(false, |x| x.texto().is_some())) {
                ref_ = c7.val("reference").map(String::from).unwrap_or(ref_);
                uni = c7.num("unit", uni as f64) as i64;
            }
        }
        let lib = q.val("lib_name").and_then(|n| libs.get(n)).or_else(|| libs.get(q.val("lib_id").unwrap_or(""))).copied();
        let estilo = [q.num("body_style", 0.0), q.num("convert", 1.0), 1.0].into_iter().find(|v| *v != 0.0).unwrap_or(1.0) as i64;
        let forca = lib.and_then(|l| l.um("power"));
        let k = f.peca(if forca.is_some() || ref_.starts_with('#') { "" } else { ref_.as_str() }, valor.clone());
        f.pecas[k].fora_da_placa = q.val("on_board").unwrap_or("yes") == "no";
        let mut multi = 0;
        if let Some(lib) = lib {
            let (pn, pnum) = (lib.um("pin_names"), lib.um("pin_numbers"));
            let afasta = pn.map_or(0.508, |p| p.num("offset", 0.508));
            let (sem_nome, sem_num) = (pn.map_or(false, |p| p.sim("hide")), pnum.map_or(false, |p| p.sim("hide")));
            let alt: HashMap<&str, &str> = q.todos("pin").filter(|b| b.tem(1)).filter_map(|b| b.val("alternate").filter(|a| !a.is_empty()).map(|a| (b.s(1), a))).collect();
            let mut depois: Vec<Prim> = vec![];
            for sub in lib.todos("symbol") {
                // o nome termina em _unidade_estilo
                let partes: Vec<&str> = sub.s(1).trim_end_matches('\n').rsplitn(3, '_').collect();
                let so_digitos = |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit());
                let (n, e) = if partes.len() == 3 && so_digitos(partes[0]) && so_digitos(partes[1]) { (partes[1].parse::<i64>().unwrap_or(0), partes[0].parse::<i64>().unwrap_or(0)) } else { (0, 0) };
                multi = multi.max(n);
                if (n != 0 && n != uni) || (e != 0 && e != estilo) {
                    continue;
                }
                for g in sub.itens().iter().skip(2).filter(|g| g.lista().is_some()) {
                    match g.nome() {
                        "pin" => self.pino(g, &lugar, cx, &mut f.pecas[k], &mut depois, afasta, sem_nome, sem_num, &alt, forca, &valor),
                        "text" => {
                            let l = letra(Some(g));
                            if !l.escondido {
                                let ta = g.um("at");
                                let bruto = ta.map_or(0.0, |t| t.f(3));
                                let an = (bruto / if bruto.abs() > 360.0 { 10.0 } else { 1.0 }).to_radians();
                                let (fx, fy) = lugar.vira(an.cos(), -an.sin());
                                let (ux, uy) = lugar.vira(-an.sin(), -an.cos());
                                let r = orientar(fx, fy, ux, uy, l.h, l.v);
                                let o = lugar.m(ta.map_or(0.0, |t| t.f(1)), ta.map_or(0.0, |t| t.f(2)));
                                depois.extend(paragrafo(l.cor.unwrap_or(json!("corpo")), o[0], o[1], r.0, l.tam, r.1, r.2, &limpo(g.s(1)), l.forte));
                            }
                        }
                        _ => f.pecas[k].prims.extend(figura(g, &|x, y| lugar.m(x, y), "corpo")),
                    }
                }
            }
            // fundo primeiro: o preenchimento não pode cobrir os traços nem os nomes
            let dono = &mut f.pecas[k].prims;
            dono.sort_by_key(|z| if z.as_array().and_then(|v| v.last()).and_then(|v| v.as_str()) == Some("miolo") { 0 } else { 1 });
            dono.extend(depois);
        } else {
            f.pecas[k].prims.push(linha("corpo", FINA, &[[x0 - 2.5, y0 - 2.5], [x0 + 2.5, y0 - 2.5], [x0 + 2.5, y0 + 2.5], [x0 - 2.5, y0 + 2.5]], true, 0));
        }
        let sufixo = if multi > 1 { if (1..=26).contains(&uni) { ((64 + uni as u8) as char).to_string() } else { uni.to_string() } } else { String::new() };
        let dono = &mut f.pecas[k].prims;
        for (nome, b) in &prop {
            let l = letra(Some(b));
            let t = if *nome == "Reference" { format!("{ref_}{sufixo}") } else { b.s(2).to_string() };
            if l.escondido || t.is_empty() || t == "~" || (*nome == "Reference" && t.starts_with('#')) {
                continue;
            }
            let mut t = limpo(&t).replace("${REFERENCE}", &ref_).replace("${VALUE}", &valor);
            if b.val("show_name") == Some("yes") {
                t = format!("{nome}: {t}");
            }
            let ta = b.um("at");
            let an = ta.map_or(0.0, |t| t.f(3)).to_radians();
            let (fx, fy) = lugar.vira(an.cos(), -an.sin());
            let (ux, uy) = lugar.vira(-an.sin(), -an.cos());
            let r = orientar(fx, fy, ux, uy, l.h, l.v);
            let padrao = if matches!(*nome, "Reference" | "Value") { "ref" } else { "campo" };
            dono.push(texto(l.cor.unwrap_or(json!(padrao)), ta.map_or(0.0, |t| t.f(1)), ta.map_or(0.0, |t| t.f(2)), r.0, l.tam, r.1, r.2, &t, l.forte));
        }
        if q.val("dnp").unwrap_or("no") == "yes" {
            if let Some(c) = super::limites(&dono.iter().collect::<Vec<_>>(), false) {
                dono.push(linha("dnp", 0.3, &[[c[0], c[1]], [c[2], c[3]]], false, 0));
                dono.push(linha("dnp", 0.3, &[[c[0], c[3]], [c[2], c[1]]], false, 0));
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn pino(&mut self, g: &S, lugar: &Lugar, cx: &Ctx, p: &mut super::PecaE, depois: &mut Vec<Prim>, afasta: f64, sem_nome: bool, sem_num: bool, alt: &HashMap<&str, &str>, forca: Option<&S>, valor: &str) {
        let at = g.um("at");
        let (x, y, ang, comp) = (at.map_or(0.0, |a| a.f(1)), at.map_or(0.0, |a| a.f(2)), at.map_or(0.0, |a| a.f(3)).to_radians(), g.num("length", 2.54));
        let (nn, nu) = (g.um("name"), g.um("number"));
        let num = nu.map_or("", |n| n.s(1));
        let nome = alt.get(num).copied().unwrap_or(nn.map_or("~", |n| n.s(1)));
        let (a, b) = (lugar.m(x, y), lugar.m(x + comp * ang.cos(), y + comp * ang.sin()));
        let mut no = cx.p(a[0], a[1]);
        let esc = g.sim("hide");
        let nums: Vec<String> = if num.starts_with('[') { num.replace(['[', ']'], "").split(',').map(String::from).collect() } else { vec![num.to_string()] };
        let lista = faixas(&nums);
        let tem_nome_valido = !matches!(nome, "" | "~");
        if tem_nome_valido {
            let puro = limpo(nome).replace("~{", "").replace('}', "");
            for k in &lista {
                p.nomear(k, puro.clone());
            }
        }
        let tipo = g.s(1);
        if tipo == "no_connect" {
            if let No::Ponto(i, px, py) = no {
                no = No::Solto(i, px, py, nums[0].clone(), p.ref_.clone());
            }
        } else if let (Some(forca), "power_in") = (forca, tipo) {
            // o PWR_FLAG é de saída: não dá nome à rede
            let rede = limpo(valor);
            self.e.u.junta(&no, &No::Local(cx.i, rede.clone()));
            if !forca.resto().iter().any(|x| x.texto() == Some("local")) {
                self.e.u.junta(&no, &No::Global(rede.clone()));
            }
            self.e.rotulo(&no, &rede, 5);
        } else if esc && tipo == "power_in" && tem_nome_valido {
            self.e.u.junta(&no, &No::Global(limpo(nome)));
        }
        let id = self.e.u.id(&no);
        p.pinos.push(super::Pino { x: a[0], y: a[1], nums: lista, no: Some(id), xc: b[0], yc: b[1] });
        if esc {
            return;
        }
        let (dx, dy) = lugar.vira(ang.cos(), -ang.sin());
        let forma = g.s(2);
        let mut bola = 0.0;
        if forma.contains("inverted") {
            bola = 0.635;
            p.prims.push(circulo("corpo", FINA, b[0] - dx * bola, b[1] - dy * bola, bola, 0));
        }
        if forma.contains("clock") {
            p.prims.push(linha("corpo", FINA, &[[b[0] - dy * 0.8, b[1] + dx * 0.8], [b[0] + dx * 1.3, b[1] + dy * 1.3], [b[0] + dy * 0.8, b[1] - dx * 0.8]], false, 0));
        }
        if comp > 0.01 {
            p.prims.push(linha("pino", FINA, &[a, [b[0] - dx * 2.0 * bola, b[1] - dy * 2.0 * bola]], false, 0));
        }
        let em_pe = dy.abs() > dx.abs();
        let (rot, sinal) = if em_pe { (90, if dy < 0.0 { -1 } else { 1 }) } else { (0, if dx > 0.0 { -1 } else { 1 }) };
        let (mx, my) = ((a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0);
        let lado = |d: f64| if em_pe { (mx - d, my) } else { (mx, my - d) };
        let (tn, tu) = (letra(nn), letra(nu));
        let tem_nome = tem_nome_valido && !sem_nome && tn.tam > 0.05;
        if tem_nome && afasta > 0.0 {
            depois.push(texto("nome_pino", b[0] + dx * afasta, b[1] + dy * afasta, rot, tn.tam, sinal, 0, &limpo(nome), 0));
        } else if tem_nome {
            let o = lado(0.3);
            depois.push(texto("nome_pino", o.0, o.1, rot, tn.tam, 0, 1, &limpo(nome), 0));
        }
        if !sem_num && !num.is_empty() && num != "~" && tu.tam > 0.05 && comp > 0.3 {
            let por_baixo = tem_nome && afasta <= 0.0;
            let o = lado(if por_baixo { -0.3 } else { 0.3 });
            depois.push(texto("num_pino", o.0, o.1, rot, tu.tam, 0, if por_baixo { -1 } else { 1 }, num, 0));
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn filha(&mut self, f: &mut Folha, q: &S, cx: &Ctx, caminho: &str, longo: &str, curto: &str, nome: &str, acima: &[String]) -> Res<()> {
        let ([x, y], [w, h]) = (pt(q, "at"), pt(q, "size"));
        let mut prop: HashMap<String, &S> = HashMap::new();
        for p in q.todos("property") {
            prop.insert(p.s(1).replace(' ', "").to_lowercase(), p);
        }
        let n = prop.get("sheetname").map_or("?", |p| p.s(2));
        let arq = prop.get("sheetfile").map_or("", |p| p.s(2));
        let (esp, st) = traco(q);
        f.livres.push(linha(cor_ou(st, "folha"), esp.max(0.2), &[[x, y], [x + w, y], [x + w, y + h], [x, y + h]], true, cor_ou(q.um("fill"), "folha_miolo")));
        for k in ["sheetname", "sheetfile"] {
            let Some(b) = prop.get(k) else { continue };
            let l = letra(Some(b));
            if l.escondido {
                continue;
            }
            let ta = b.um("at");
            let padrao = if k == "sheetname" { "folha_nome" } else { "folha_arquivo" };
            f.livres.push(texto(l.cor.unwrap_or(json!(padrao)), ta.map_or(0.0, |t| t.f(1)), ta.map_or(0.0, |t| t.f(2)), if quadrante(ta.map_or(0.0, |t| t.f(3)), 2) == 1 { 90 } else { 0 }, l.tam, l.h, l.v, b.s(2), l.forte));
        }
        let relativo = arq.replace('\\', "/");
        let mut alvo = normal(&Path::new(caminho).parent().unwrap_or(Path::new("")).join(&relativo));
        if !alvo.is_file() {
            alvo = normal(&Path::new(&self.pasta).join(&relativo));
        }
        let alvo_t = alvo.to_string_lossy().into_owned();
        let uid = q.val("uuid").unwrap_or("");
        let mut k = None;
        if alvo.is_file() && !acima.contains(&alvo_t) && self.e.folhas.len() < MAX_FOLHAS {
            let n_antes = self.e.folhas.len();
            f.filhas.push((n_antes, [x, y, x + w, y + h]));
            k = Some(n_antes);
            if let Err(e) = self.folha(&alvo_t, &format!("{longo}/{uid}"), &format!("{curto}/{uid}"), &format!("{nome} / {n}"), acima) {
                // só segue em frente quando o arquivo da folha nem pôde ser lido
                if self.e.folhas.len() > n_antes {
                    return Err(e);
                }
                f.filhas.pop();
                k = None;
            }
        }
        for p in q.todos("pin") {
            let (a, at) = (pt(p, "at"), p.um("at"));
            let (no, t) = (cx.p(a[0], a[1]), limpo(p.s(1)));
            for b in cx.no_fio(a[0], a[1]) {
                self.e.u.junta(&no, &cx.p(b[0], b[1]));
            }
            if let Some(k) = k {
                self.e.u.junta(&no, &No::Hier(k, t.clone()));
            }
            self.e.rotulo(&no, &t, 1);
            let id = self.e.u.id(&no);
            let sentido = ((at.map_or(0.0, |t| t.f(3)) / 90.0).round_ties_even() as i64 + 2).rem_euclid(4);
            f.fio(Some(id), vec![bandeira("folha_pino", a[0], a[1], sentido, letra(Some(p)).tam, &format!("h:{}", p.s(2)), p.s(1))]);
        }
        Ok(())
    }
}

#[allow(dead_code)]
fn sem_uso() -> (Erro, String) {
    (Erro(String::new()), t!("arquivo corrompido"))
}
