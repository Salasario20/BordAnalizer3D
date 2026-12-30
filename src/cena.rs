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

fn polis(a: &Area, tol: f64) -> Vec<Value> {
    geo::simplificar(a, tol).iter().filter(|p| geo::area_do_poligono(p) >= 1e-4).map(|p| json!(p.iter().map(|r| r.iter().flat_map(|q| [f(q[0]), f(q[1])]).collect::<Vec<f64>>()).collect::<Vec<_>>())).collect()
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

pub fn montar(placa: &Placa, cobre: &BTreeMap<Chave, Area>) -> Value {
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
    let camadas_de_cobre: Vec<Value> = cobre.par_iter().filter_map(|((cam, rede), area)| {
        let i = nomes.iter().position(|x| x == cam)?;
        // as camadas de dentro aceitam um contorno mais simples
        let p = polis(&menos_furos(area), if i == 0 || i == n - 1 { 0.008 } else { 0.015 });
        (!p.is_empty()).then(|| json!({"rede": rede, "ordem": i, "polis": p}))
    }).collect();
    let vias: HashSet<(i64, i64)> = placa.furos.iter().filter(|x| x.diametro < 0.8).map(|x| centesimos(x.x, x.y)).collect();
    let mut pads: Vec<Value> = vec![];
    for (face, cam) in [("topo", nomes.first()), ("base", nomes.last())] {
        let areas: Vec<geo::Poligono> = placa.pads.iter().filter(|p| Some(&p.camada) == cam && (!p.peca.is_empty() || !vias.contains(&centesimos(p.x, p.y))) && p.contorno.len() >= 3).flat_map(|p| geo::de_contorno(&p.contorno, &[])).collect();
        pads.push(json!({"face": face, "polis": polis(&menos_furos(&geo::unir(areas)), 0.008)}));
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
    let seri: Vec<Value> = placa.serigrafia.iter().filter(|(_, _, pts)| pts.len() >= 2 && pts.iter().any(dentro)).map(|(lado, larg, pts)| json!([lado, f(*larg), pts.iter().flat_map(|q| [f(q[0]), f(q[1])]).collect::<Vec<f64>>()])).collect();
    let b = geo::limites_de_pontos(placa.contorno.iter()).unwrap_or([0.0; 4]);
    let tinta: Vec<Value> = ["topo", "base"].iter().map(|l| json!({"face": l, "polis": placa.tinta.iter().filter(|x| x.0 == *l).flat_map(|x| polis(&geo::de_contorno(&x.1, &[]), 0.01)).collect::<Vec<_>>()})).collect();
    json!({
        "centro": [f((b[0] + b[2]) / 2.0), f((b[1] + b[3]) / 2.0)], "tamanho": [f(b[2] - b[0]), f(b[3] - b[1])], "tinta": tinta,
        "espessura": placa.espessura, "base": polis(&base, 0.008), "cobre": camadas_de_cobre, "pads": pads, "furos": furos, "serigrafia": seri, "pecas": pecas,
        "camadas": nomes.iter().zip(profundidades(placa)).map(|(c, z)| json!({"nome": c, "prof": z})).collect::<Vec<_>>(),
    })
}
