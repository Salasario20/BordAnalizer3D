//! Resumo da placa lida, em JSON, para comparar leitores e conferir arquivos pela linha de comando.

use std::collections::BTreeMap;

use serde_json::{json, Value};

use crate::geo;
use crate::modelo::Placa;

fn r(v: f64, casas: i32) -> f64 {
    let k = 10f64.powi(casas);
    let x = (v * k).round() / k;
    if x == 0.0 { 0.0 } else { x }
}

pub fn resumo(p: &Placa, com_cobre: bool) -> Value {
    let mut por_rede: BTreeMap<&str, [f64; 3]> = BTreeMap::new();
    let mut por_camada: BTreeMap<&str, [f64; 4]> = BTreeMap::new();
    for t in &p.trilhas {
        let c = (t.x2 - t.x1).hypot(t.y2 - t.y1);
        let e = por_rede.entry(&t.rede).or_default();
        e[0] += 1.0;
        e[1] += c;
        let e = por_camada.entry(&t.camada).or_default();
        e[0] += c;
        e[1] += t.largura;
    }
    for d in &p.pads {
        por_rede.entry(&d.rede).or_default()[2] += 1.0;
        let e = por_camada.entry(&d.camada).or_default();
        e[2] += d.x + d.y;
        e[3] += geo::area_do_anel(&d.contorno).abs();
    }
    let mut malhas: BTreeMap<String, [f64; 2]> = BTreeMap::new();
    for m in &p.malhas {
        let e = malhas.entry(format!("{}|{}", m.camada, m.rede)).or_default();
        e[0] += 1.0;
        e[1] += geo::area_do_anel(&m.pontos).abs() - m.recortes.iter().map(|x| geo::area_do_anel(x).abs()).sum::<f64>();
    }
    let mut furos: BTreeMap<&str, [f64; 2]> = BTreeMap::new();
    for f in &p.furos {
        let e = furos.entry(&f.tipo).or_default();
        e[0] += 1.0;
        e[1] += f.diametro;
    }
    let pecas: BTreeMap<&str, Value> = p.pecas.iter().map(|q| {
        let pinos: BTreeMap<&str, &str> = q.pinos.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
        let nomes: BTreeMap<&str, &str> = q.nomes_pinos.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
        (q.ref_.as_str(), json!([q.valor, q.encapsulamento, q.descricao, r(q.x, 3), r(q.y, 3), r(q.rotacao, 2), q.lado, pinos, q.montada, q.modelos.len(), nomes, q.origem, r(geo::area_do_anel(&q.contorno).abs(), 2)]))
    }).collect();
    let seri: f64 = p.serigrafia.iter().map(|(_, _, pts)| pts.windows(2).map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1])).sum::<f64>()).sum();
    let mut negativas: Vec<&String> = p.negativas.iter().collect();
    negativas.sort();
    let mut v = json!({
        "nome": p.nome, "espessura": r(p.espessura, 4),
        "camadas": p.camadas.iter().map(|c| json!([c.nome, c.tipo, r(c.espessura, 4), c.er.map(|e| r(e, 3)), c.material])).collect::<Vec<_>>(),
        "contorno": [p.contorno.len(), r(geo::area_do_anel(&p.contorno).abs(), 1)],
        "recortes": [p.recortes.len(), r(p.recortes.iter().map(|x| geo::area_do_anel(x).abs()).sum(), 1)],
        "n": [p.trilhas.len(), p.pads.len(), p.malhas.len(), p.furos.len(), p.pecas.len(), p.serigrafia.len(), p.tinta.len()],
        "redes": p.redes(),
        "por_rede": por_rede.iter().map(|(k, v)| (k.to_string(), json!([v[0], r(v[1], 2), v[2]]))).collect::<BTreeMap<_, _>>(),
        "por_camada": por_camada.iter().map(|(k, v)| (k.to_string(), json!([r(v[0], 1), r(v[1], 1), r(v[2], 0), r(v[3], 1)]))).collect::<BTreeMap<_, _>>(),
        "malhas": malhas.iter().map(|(k, v)| (k.clone(), json!([v[0], r(v[1], 1)]))).collect::<BTreeMap<_, _>>(),
        "furos": furos.iter().map(|(k, v)| (k.to_string(), json!([v[0], r(v[1], 2)]))).collect::<BTreeMap<_, _>>(),
        "pecas": pecas,
        "serigrafia": r(seri, 0),
        "tinta": r(p.tinta.iter().map(|(_, pts)| geo::area_do_anel(pts).abs()).sum(), 1),
        "avisos": p.avisos, "negativas": negativas, "y_invertido": p.y_invertido,
    });
    if com_cobre {
        let c = crate::cobre::unir(p);
        v["cobre"] = json!(c.iter().map(|((cam, rede), a)| (format!("{cam}|{rede}"), json!([a.len(), r(geo::area_de(a), 1)]))).collect::<BTreeMap<_, _>>());
    }
    v
}
