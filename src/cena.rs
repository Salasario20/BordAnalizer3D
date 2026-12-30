//! Transforma a placa em formas simples (JSON) para o 3D, com todas as camadas de cobre. As alturas dos componentes são aproximadas.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::OnceLock;

use rayon::prelude::*;
use regex::Regex;
use serde_json::{json, Value};

use crate::cobre::Chave;
use crate::geo::{self, Area, P};
use crate::modelo::{Pad, Peca, Placa};
use crate::pecas::Catalogo;

fn f(v: f64) -> f64 {
    let r = (v * 1000.0).round() / 1000.0;
    if r == 0.0 { 0.0 } else { r }
}

fn centesimos(x: f64, y: f64) -> (i64, i64) {
    ((x * 100.0).round() as i64, (y * 100.0).round() as i64)
}

/// A área como vai para a tela: contorno simplificado, sem lascas, em milésimos de milímetro.
fn polis(a: &Area, tol: f64) -> Area {
    geo::simplificar(a, tol).into_iter().filter(|p| geo::area_do_poligono(p) >= 1e-4).map(|p| p.into_iter().map(|r| r.into_iter().map(|q| [f(q[0]), f(q[1])]).collect()).collect()).collect()
}

fn json_de(a: &Area) -> Vec<Value> {
    a.iter().map(|p| json!(p.iter().map(|r| r.iter().flat_map(|q| [q[0], q[1]]).collect::<Vec<f64>>()).collect::<Vec<_>>())).collect()
}

/// A placa pronta para o 3D. `json` é a forma de conferência; `binario` é o que a tela recebe, já em triângulos.
pub struct Cena {
    centro: [f64; 2],
    tamanho: [f64; 2],
    espessura: f64,
    base: Area,
    /// (rede, ordem da camada, área), na ordem de camada e rede
    cobre: Vec<(String, usize, Area)>,
    pads: Vec<(&'static str, Area)>,
    tinta: Vec<(&'static str, Area)>,
    furos: Vec<Value>,
    /// (lado, largura, pontos x y em sequência)
    seri: Vec<(String, f64, Vec<f64>)>,
    pecas: Vec<Value>,
    camadas: Vec<Value>,
}

/// Triângulos de uma área: posições (x, y) e índices.
fn triangular(a: &Area, pos: &mut Vec<f32>, idx: &mut Vec<u32>) {
    let mut corte = earcut::Earcut::new();
    let (mut plano, mut furos, mut tri): (Vec<[f64; 2]>, Vec<u32>, Vec<u32>) = (vec![], vec![], vec![]);
    for p in a {
        plano.clear();
        furos.clear();
        for (i, r) in p.iter().enumerate() {
            if i > 0 {
                furos.push(plano.len() as u32);
            }
            plano.extend_from_slice(r);
        }
        tri.clear();
        corte.earcut(plano.iter().copied(), &furos, &mut tri);
        let v0 = (pos.len() / 3) as u32;
        for q in &plano {
            pos.extend_from_slice(&[q[0] as f32, q[1] as f32, 0.0]);
        }
        // todos os triângulos no sentido anti-horário: a face da frente é a de cima
        for t in tri.chunks_exact(3) {
            let (a, b, c) = (plano[t[0] as usize], plano[t[1] as usize], plano[t[2] as usize]);
            let anti = (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]) >= 0.0;
            idx.extend_from_slice(&if anti { [t[0] + v0, t[1] + v0, t[2] + v0] } else { [t[0] + v0, t[2] + v0, t[1] + v0] });
        }
    }
}

/// A folha isolante com 1 mm de altura: a face de cima, a de baixo e a parede em volta de cada anel. Devolve posições, normais, índices e quantos índices são das faces.
fn folha(base: &Area) -> (Vec<f32>, Vec<f32>, Vec<u32>, usize) {
    let (mut plano, mut tri) = (vec![], vec![]);
    triangular(base, &mut plano, &mut tri);
    let nv = plano.len() / 3;
    let (mut pos, mut nor, mut idx) = (Vec::with_capacity(nv * 6), Vec::with_capacity(nv * 6), Vec::with_capacity(tri.len() * 2));
    for (z, n) in [(1.0f32, 1.0f32), (0.0, -1.0)] {
        for v in plano.chunks_exact(3) {
            pos.extend_from_slice(&[v[0], v[1], z]);
            nor.extend_from_slice(&[0.0, 0.0, n]);
        }
    }
    idx.extend_from_slice(&tri);
    idx.extend(tri.chunks_exact(3).flat_map(|t| [t[0] + nv as u32, t[2] + nv as u32, t[1] + nv as u32]));
    let faces = idx.len();
    for p in base {
        for (k, anel) in p.iter().enumerate() {
            // o material fica sempre à esquerda de quem percorre o anel: por fora no sentido anti-horário, nos furos no horário
            let anti = geo::area_do_anel(anel) > 0.0;
            let ordem: Vec<&P> = if anti == (k == 0) { anel.iter().collect() } else { anel.iter().rev().collect() };
            for (i, &a) in ordem.iter().enumerate() {
                let b = ordem[(i + 1) % ordem.len()];
                let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                let c = dx.hypot(dy);
                if c == 0.0 {
                    continue;
                }
                let (nx, ny, v0) = ((dy / c) as f32, (-dx / c) as f32, (pos.len() / 3) as u32);
                for (q, z) in [(a, 0.0f32), (b, 0.0), (b, 1.0), (a, 1.0)] {
                    pos.extend_from_slice(&[q[0] as f32, q[1] as f32, z]);
                    nor.extend_from_slice(&[nx, ny, 0.0]);
                }
                idx.extend_from_slice(&[v0, v0 + 1, v0 + 2, v0, v0 + 2, v0 + 3]);
            }
        }
    }
    (pos, nor, idx, faces)
}

/// Junta os blocos de números num arquivo só: tamanho do índice, índice em JSON e os blocos, cada um alinhado em 4 bytes.
struct Pacote {
    dados: Vec<u8>,
}

impl Pacote {
    fn f32s(&mut self, v: &[f32]) -> Value {
        let ini = self.dados.len();
        for x in v {
            self.dados.extend_from_slice(&x.to_le_bytes());
        }
        json!([ini, v.len()])
    }
    fn u32s(&mut self, v: &[u32]) -> Value {
        let ini = self.dados.len();
        for x in v {
            self.dados.extend_from_slice(&x.to_le_bytes());
        }
        json!([ini, v.len()])
    }
    fn malha(&mut self, pos: &[f32], idx: &[u32]) -> Value {
        json!({"pos": self.f32s(pos), "idx": self.u32s(idx)})
    }
}

impl Cena {
    /// Maior diferença relativa entre a área dos triângulos e a área do contorno, entre as camadas de cobre, a base e as faces. Serve para conferir a triangulação.
    pub fn erro_da_malha(&self) -> f64 {
        let dos_triangulos = |a: &Area| {
            let (mut pos, mut idx) = (vec![], vec![]);
            triangular(a, &mut pos, &mut idx);
            idx.chunks(3).map(|t| {
                let p = |i: u32| (pos[i as usize * 3] as f64, pos[i as usize * 3 + 1] as f64);
                let (a, b, c) = (p(t[0]), p(t[1]), p(t[2]));
                ((b.0 - a.0) * (c.1 - a.1) - (c.0 - a.0) * (b.1 - a.1)).abs() / 2.0
            }).sum::<f64>()
        };
        self.cobre.par_iter().map(|c| &c.2).chain(self.pads.par_iter().map(|c| &c.1)).chain(self.tinta.par_iter().map(|c| &c.1)).chain(rayon::iter::once(&self.base)).map(|a| {
            let certo = geo::area_de(a);
            if certo < 1e-3 { 0.0 } else { (dos_triangulos(a) - certo).abs() / certo }
        }).reduce(|| 0.0, f64::max)
    }

    pub fn json(&self) -> Value {
        let faces = |l: &[(&'static str, Area)]| l.iter().map(|(face, a)| json!({"face": face, "polis": json_de(a)})).collect::<Vec<_>>();
        json!({
            "centro": self.centro, "tamanho": self.tamanho, "tinta": faces(&self.tinta),
            "espessura": self.espessura, "base": json_de(&self.base), "cobre": self.cobre.iter().map(|(rede, i, a)| json!({"rede": rede, "ordem": i, "polis": json_de(a)})).collect::<Vec<_>>(),
            "pads": faces(&self.pads), "furos": self.furos, "serigrafia": self.seri.iter().map(|(l, w, p)| json!([l, w, p])).collect::<Vec<_>>(), "pecas": self.pecas,
            "camadas": self.camadas,
        })
    }

    /// O arquivo que a tela recebe. A triangulação roda aqui, em paralelo, e a tela só entrega os blocos à placa de vídeo.
    pub fn binario(&self) -> Vec<u8> {
        let n = self.camadas.len();
        // cada camada de cobre numa malha só, com o trecho de cada rede
        let por_camada: Vec<(Vec<f32>, Vec<u32>, Vec<Value>)> = (0..n).into_par_iter().map(|i| {
            let redes: Vec<&(String, usize, Area)> = self.cobre.iter().filter(|c| c.1 == i).collect();
            let partes: Vec<(Vec<f32>, Vec<u32>)> = redes.par_iter().with_max_len(1).map(|c| {
                let (mut pos, mut idx) = (vec![], vec![]);
                triangular(&c.2, &mut pos, &mut idx);
                (pos, idx)
            }).collect();
            let (mut pos, mut idx, mut faixas) = (Vec::with_capacity(partes.iter().map(|p| p.0.len()).sum()), Vec::with_capacity(partes.iter().map(|p| p.1.len()).sum()), vec![]);
            for (c, (p, ix)) in redes.iter().zip(partes) {
                let v0 = (pos.len() / 3) as u32;
                if !ix.is_empty() {
                    faixas.push(json!([c.0, idx.len(), ix.len()]));
                }
                pos.extend_from_slice(&p);
                idx.extend(ix.iter().map(|k| k + v0));
            }
            (pos, idx, faixas)
        }).collect();
        let mut pacote = Pacote { dados: vec![] };
        let cobre: Vec<Value> = por_camada.iter().map(|(pos, idx, faixas)| {
            let mut m = pacote.malha(pos, idx);
            m["faixas"] = json!(faixas);
            m
        }).collect();
        let mut face = |l: &[(&'static str, Area)], seri: bool| -> Vec<Value> {
            ["topo", "base"].iter().map(|lado| {
                let (mut pos, mut idx) = (vec![], vec![]);
                for (_, a) in l.iter().filter(|x| x.0 == *lado) {
                    triangular(a, &mut pos, &mut idx);
                }
                if seri {
                    // cada trecho da serigrafia vira um retângulo com a largura do traço
                    for (_, w, p) in self.seri.iter().filter(|x| x.0 == *lado) {
                        for k in (0..p.len().saturating_sub(3)).step_by(2) {
                            let (x0, y0, x1, y1) = (p[k], p[k + 1], p[k + 2], p[k + 3]);
                            let c = (x1 - x0).hypot(y1 - y0);
                            if c == 0.0 {
                                continue;
                            }
                            let (ux, uy, b) = ((x1 - x0) / c * w / 2.0, (y1 - y0) / c * w / 2.0, (pos.len() / 3) as u32);
                            for (x, y) in [(x0 - ux - uy, y0 - uy + ux), (x0 - ux + uy, y0 - uy - ux), (x1 + ux + uy, y1 + uy - ux), (x1 + ux - uy, y1 + uy + ux)] {
                                pos.extend_from_slice(&[x as f32, y as f32, 0.0]);
                            }
                            idx.extend_from_slice(&[b, b + 1, b + 2, b, b + 2, b + 3]);
                        }
                    }
                }
                let mut m = pacote.malha(&pos, &idx);
                m["face"] = json!(lado);
                m
            }).collect()
        };
        let pads = face(&self.pads, false);
        let tinta = face(&self.tinta, true);
        let (pos, nor, idx, faces) = folha(&self.base);
        let mut base = pacote.malha(&pos, &idx);
        base["nor"] = pacote.f32s(&nor);
        base["faces"] = json!(faces);
        let indice = serde_json::to_vec(&json!({
            "centro": self.centro, "tamanho": self.tamanho, "espessura": self.espessura, "base": base, "cobre": cobre, "pads": pads, "tinta": tinta,
            "furos": self.furos, "pecas": self.pecas, "camadas": self.camadas,
        })).unwrap_or_default();
        let folga = (4 - indice.len() % 4) % 4;
        let mut saida = Vec::with_capacity(8 + indice.len() + folga + pacote.dados.len());
        saida.extend_from_slice(b"BC3D");
        saida.extend_from_slice(&((indice.len() + folga) as u32).to_le_bytes());
        saida.extend_from_slice(&indice);
        saida.extend(std::iter::repeat(b' ').take(folga));
        saida.extend_from_slice(&pacote.dados);
        saida
    }
}

fn chip(codigo: &str) -> Option<(f64, f64)> {
    Some(match codigo {
        "0201" => (0.6, 0.3),
        "0402" => (1.0, 0.5),
        "0603" => (1.6, 0.8),
        "0805" => (2.0, 1.25),
        "1206" => (3.2, 1.6),
        "1210" => (3.2, 2.5),
        "1812" => (4.5, 3.2),
        "2010" => (5.0, 2.5),
        "2512" => (6.3, 3.2),
        _ => return None,
    })
}

fn altura_chip(tipo: &str) -> Option<f64> {
    Some(match tipo { "resistor" => 0.55, "capacitor" => 1.2, "led" => 0.9, "fusivel" => 0.8, "indutor" => 1.1, "diodo" => 0.9, _ => return None })
}

/// Código de tamanho (0603, 0805...) solto no nome, sem dígito colado antes ou depois.
pub fn codigo_do_chip<'a>(e: &'a str, codigos: &[&str]) -> Option<&'a str> {
    let b = e.as_bytes();
    (0..b.len()).find_map(|i| {
        codigos.iter().find_map(|c| {
            let fim = i + c.len();
            (b[i..].starts_with(c.as_bytes()) && (i == 0 || !b[i - 1].is_ascii_digit()) && b.get(fim).map_or(true, |d| !d.is_ascii_digit())).then(|| &e[i..fim])
        })
    })
}

macro_rules! re {
    ($nome:ident, $padrao:expr) => {
        fn $nome() -> &'static Regex {
            static R: OnceLock<Regex> = OnceLock::new();
            R.get_or_init(|| Regex::new($padrao).unwrap())
        }
    };
}
re!(re_sot23, r"(?i)SOT-?23|TSOT|SC-?70|SOT-?363");
re!(re_sot223, r"(?i)SOT-?223");
re!(re_medida, r"(\d+(?:\.\d+)?)x(\d+(?:\.\d+)?)mm");
re!(re_ci, r"(?i)QFP|QFN|SO|DFN|BGA|MSOP|Crystal|LGA");
re!(re_baixo, r"FN|LGA");
re!(re_barra, r"(?i)PinHeader");
re!(re_usb, r"(?i)USB");
re!(re_borne, r"(?i)Phoenix|Terminal|Borne|MSTB|Screw|KF\d");
re!(re_cilindro, r"CP_Elec|CP_Radial|D(\d+\.?\d*)mm");

/// (forma, largura, profundidade, altura, centro local x, y). None quando não há corpo.
fn corpo(p: &Peca, tipo: &str, pads: &[&Pad]) -> Option<(&'static str, f64, f64, f64, f64, f64)> {
    let e = p.encapsulamento.as_str();
    let (s, c) = (-p.rotacao).to_radians().sin_cos();
    let local = |x: f64, y: f64| -> P {
        let (x, y) = (x - p.x, y - p.y);
        [x * c - y * s, x * s + y * c]
    };
    if tipo == "mecanica" || tipo == "teste" {
        return None;
    }
    let lp: Vec<P> = pads.iter().map(|q| local(q.x, q.y)).collect();
    let caixa = |pts: &[P]| geo::limites_de_pontos(pts.iter());
    let (cx, cy) = caixa(&lp).map_or((0.0, 0.0), |b| ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0));
    if let (Some(m), Some(alt)) = (codigo_do_chip(e, &["0201", "0402", "0603", "0805", "1206", "1210", "1812", "2010", "2512"]), altura_chip(tipo)) {
        let (w, d) = chip(m)?;
        return Some((if tipo == "led" { "led" } else { "chip" }, w, d, alt * if w < 1.7 { 0.6 } else { 1.0 }, cx, cy));
    }
    if re_sot23().is_match(e) {
        return Some(("ci", 1.6, 2.9, 1.15, cx, cy));
    }
    if re_sot223().is_match(e) {
        return Some(("ci", 3.5, 6.5, 1.6, cx, cy));
    }
    if let (Some(m), true) = (re_medida().captures(e), re_ci().is_match(e)) {
        let (w, d): (f64, f64) = (m[1].parse().unwrap_or(1.0), m[2].parse().unwrap_or(1.0));
        if tipo == "cristal" {
            return Some(("cristal", w, d, 1.1, cx, cy));
        }
        return Some(("ci", w, d, if re_baixo().is_match(e) { 0.9 } else { 1.4 }, cx, cy));
    }
    let [x0, y0, x1, y1] = if p.contorno.len() >= 3 {
        caixa(&p.contorno.iter().map(|q| local(q[0], q[1])).collect::<Vec<_>>())?
    } else {
        let b = caixa(&lp)?;
        [b[0] - 0.5, b[1] - 0.5, b[2] + 0.5, b[3] + 0.5]
    };
    let (w, d, ox, oy) = ((x1 - x0).max(0.4), (y1 - y0).max(0.4), (x0 + x1) / 2.0, (y0 + y1) / 2.0);
    if tipo == "conector" {
        return Some(if re_barra().is_match(e) {
            ("pinos", w, d, 2.54, ox, oy)
        } else if re_usb().is_match(e) {
            ("usb", w, d, 3.2, ox, oy)
        } else if re_borne().is_match(e) {
            ("borne", w, d, 8.6, ox, oy)
        } else {
            ("conector", w, d, 6.0, ox, oy)
        });
    }
    if tipo == "chave" {
        if e.contains("DIP") {
            return Some(("dip", w.min(6.8), if d > 2.0 { d } else { 3.4 }, 2.6, ox, oy));
        }
        let lado = w.min(d).min(6.2);
        return Some(("botao", lado, lado, 3.4, cx, cy));
    }
    if re_cilindro().is_match(e) {
        return Some(("cilindro", w.min(d), w.min(d), 6.0, ox, oy));
    }
    Some(("ci", w, d, if matches!(tipo, "cristal" | "transistor") { 1.2 } else { 1.6 }, ox, oy))
}

/// Distância de cada camada de cobre até a face de cima, em mm, pela pilha do arquivo. Sem pilha, divide por igual.
pub fn profundidades(placa: &Placa) -> Vec<f64> {
    let (n, e) = (placa.cobres().len(), placa.espessura);
    let (mut acima, mut soma) = (vec![], 0.0);
    for c in &placa.camadas {
        if c.tipo == "cobre" {
            acima.push(soma);
        }
        soma += c.espessura.max(0.0);
    }
    if n < 2 {
        return vec![0.0; n];
    }
    if acima.len() == n && acima[n - 1] > 0.0 && acima.windows(2).all(|ab| ab[1] - ab[0] > 1e-4) {
        return acima.iter().map(|a| f(a * e / acima[n - 1])).collect();
    }
    (0..n).map(|i| f(e * i as f64 / (n - 1) as f64)).collect()
}

pub fn montar(placa: &Placa, cobre: &BTreeMap<Chave, Area>) -> Cena {
    let cat = Catalogo::novo(placa);
    // só os furos que tocam a área entram no recorte dela: a maioria das redes não tem furo grande por perto
    let furos: Vec<(geo::Anel, [f64; 4])> = placa.furos.iter().filter(|x| x.diametro >= 0.8).map(|x| (geo::circulo_em([x.x, x.y], x.diametro, 32), [x.x - x.diametro / 2.0, x.y - x.diametro / 2.0, x.x + x.diametro / 2.0, x.y + x.diametro / 2.0])).collect();
    let menos_furos = |a: &Area| -> Area {
        if furos.is_empty() {
            return a.clone();
        }
        let Some(l) = geo::limites(a) else { return a.clone() };
        let perto: Vec<geo::Poligono> = furos.iter().filter(|(_, f)| f[0] <= l[2] && f[2] >= l[0] && f[1] <= l[3] && f[3] >= l[1]).map(|(c, _)| vec![c.clone()]).collect();
        geo::recortar(a, &geo::unir(perto))
    };
    let mut base = menos_furos(&geo::de_contorno(&placa.contorno, &[]));
    for r in &placa.recortes {
        base = geo::diferenca(&base, &geo::de_contorno(r, &[]));
    }
    let nomes = placa.nomes_dos_cobres();
    let n = nomes.len();
    let camadas_de_cobre: Vec<(String, usize, Area)> = cobre.iter().collect::<Vec<_>>().into_par_iter().with_max_len(1).filter_map(|((cam, rede), area)| {
        let i = nomes.iter().position(|x| x == cam)?;
        // as camadas de dentro aceitam um contorno mais simples
        let p = polis(&menos_furos(area), if i == 0 || i == n - 1 { 0.008 } else { 0.015 });
        (!p.is_empty()).then(|| (rede.clone(), i, p))
    }).collect();
    let vias: HashSet<(i64, i64)> = placa.furos.iter().filter(|x| x.diametro < 0.8).map(|x| centesimos(x.x, x.y)).collect();
    let mut pads: Vec<(&'static str, Area)> = vec![];
    for (face, cam) in [("topo", nomes.first()), ("base", nomes.last())] {
        let areas: Vec<geo::Poligono> = placa.pads.iter().filter(|p| Some(&p.camada) == cam && (!p.peca.is_empty() || !vias.contains(&centesimos(p.x, p.y))) && p.contorno.len() >= 3).flat_map(|p| geo::de_contorno(&p.contorno, &[])).collect();
        pads.push((face, polis(&menos_furos(&geo::unir(areas)), 0.008)));
    }
    let mut pecas: Vec<Value> = vec![];
    for p in &placa.pecas {
        let meus: Vec<&Pad> = placa.pads_de(&p.ref_).collect();
        let tipo = cat.tipo.get(&p.ref_).copied().unwrap_or("outro");
        let Some((forma, w, d, h, ox, oy)) = corpo(p, tipo, &meus) else { continue };
        let (s, c) = p.rotacao.to_radians().sin_cos();
        let mut vistos: Vec<((i64, i64), Value)> = vec![];
        for q in &meus {
            let chave = ((q.x * 1000.0).round() as i64, (q.y * 1000.0).round() as i64);
            let v = json!([f(q.x), f(q.y), q.pino]);
            match vistos.iter_mut().find(|x| x.0 == chave) {
                Some(x) => x.1 = v,
                None => vistos.push((chave, v)),
            }
        }
        pecas.push(json!({
            "ref": p.ref_, "liga": p.pinos.iter().any(|x| !x.1.is_empty()), "valor": p.valor, "tipo": tipo, "forma": forma, "w": f(w), "d": f(d), "h": f(h), "rot": p.rotacao, "lado": p.lado,
            "x": f(p.x + ox * c - oy * s), "y": f(p.y + ox * s + oy * c), "pads": vistos.into_iter().map(|x| x.1).collect::<Vec<_>>(),
        }));
    }
    // a rede de cada via, para acender junto com a rede escolhida
    let da_via: HashMap<(i64, i64), &str> = placa.pads.iter().filter(|q| q.peca.is_empty() && !q.rede.is_empty()).map(|q| (centesimos(q.x, q.y), q.rede.as_str())).collect();
    let furos: Vec<Value> = placa.furos.iter().filter(|x| x.diametro < 0.8 && x.tipo != "RASGO").map(|x| json!([f(x.x), f(x.y), f(x.diametro), if x.rede.is_empty() { da_via.get(&centesimos(x.x, x.y)).copied().unwrap_or("") } else { x.rede.as_str() }])).collect();
    let lim = geo::limites_de_pontos(placa.contorno.iter()).map(|b| [b[0] - 3.0, b[1] - 3.0, b[2] + 3.0, b[3] + 3.0]);
    // letreiro longe da placa é anotação do desenho: não aparece no 3D
    let dentro = |q: &P| lim.map_or(true, |l| l[0] <= q[0] && q[0] <= l[2] && l[1] <= q[1] && q[1] <= l[3]);
    let seri: Vec<(String, f64, Vec<f64>)> = placa.serigrafia.iter().filter(|(_, _, pts)| pts.len() >= 2 && pts.iter().any(dentro)).map(|(lado, larg, pts)| (lado.to_string(), f(*larg), pts.iter().flat_map(|q| [f(q[0]), f(q[1])]).collect::<Vec<f64>>())).collect();
    let b = geo::limites_de_pontos(placa.contorno.iter()).unwrap_or([0.0; 4]);
    let tinta: Vec<(&'static str, Area)> = ["topo", "base"].into_iter().map(|l| (l, placa.tinta.iter().filter(|x| x.0 == l).flat_map(|x| polis(&geo::de_contorno(&x.1, &[]), 0.01)).collect())).collect();
    Cena {
        centro: [f((b[0] + b[2]) / 2.0), f((b[1] + b[3]) / 2.0)], tamanho: [f(b[2] - b[0]), f(b[3] - b[1])], espessura: placa.espessura, base: polis(&base, 0.008), cobre: camadas_de_cobre, pads, tinta,
        furos, seri, pecas, camadas: nomes.iter().zip(profundidades(placa)).map(|(c, z)| json!({"nome": c, "prof": z})).collect(),
    }
}
