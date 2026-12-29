//! O que os painéis mostram sobre o item clicado: componente, rede e as medidas do cobre. Só leitura da placa.

use std::collections::{BTreeSet, HashMap};

use serde_json::{json, Map, Value};

use crate::esquema::ordem;
use crate::geo;
use crate::idioma::{numero, traduzir};
use crate::modelo::{Placa, Trilha};
use crate::pecas::{eh_gnd, nome_do_tipo, sem_conexao, Catalogo};
use crate::t;

fn arred(v: f64, casas: i32) -> f64 {
    let k = 10f64.powi(casas);
    let r = (v * k).round() / k;
    if r == 0.0 { 0.0 } else { r }
}

pub fn mm(v: f64, casas: usize) -> String {
    t!("{0} mm", numero(v, casas))
}

/// O Y como o programa de origem mostra: no KiCad ele cresce para baixo.
pub fn y_do_arquivo(placa: &Placa, y: f64) -> f64 {
    arred(if placa.y_invertido { -y } else { y }, 4)
}

fn papel(rede: &str, cat: &Catalogo) -> String {
    if eh_gnd(rede) {
        "GND".into()
    } else if cat.alimentacao.contains_key(rede) {
        t!("Alimentação")
    } else {
        t!("Sinal")
    }
}

pub fn componente(placa: &Placa, cat: &Catalogo, ref_: &str, nomes_esquema: Option<&Map<String, Value>>) -> Option<Value> {
    let p = placa.peca(ref_)?;
    let nome_de = |n: &str| p.nomes_pinos.get(n).cloned().or_else(|| nomes_esquema.and_then(|m| m.get(n)).and_then(|v| v.as_str()).map(String::from)).unwrap_or_default();
    let mut onde: HashMap<&str, [f64; 2]> = HashMap::new();
    for q in placa.pads_de(ref_) {
        onde.entry(q.pino.as_str()).or_insert([arred(q.x, 3), arred(q.y, 3)]);
    }
    let mut ordenados: Vec<&(String, String)> = p.pinos.iter().collect();
    ordenados.sort_by_key(|x| ordem(&x.0));
    let pinos: Vec<Value> = ordenados.iter().map(|(n, r)| {
        let o = onde.get(n.as_str());
        json!({"n": n, "nome": nome_de(n), "rede": if sem_conexao(r) { "" } else { r.as_str() }, "x": o.map(|o| o[0]), "y": o.map(|o| o[1])})
    }).collect();
    let mut linhas: Vec<Value> = vec![json!([t!("Tipo"), traduzir(nome_do_tipo(cat.tipo.get(ref_).copied().unwrap_or("outro")), &[])])];
    if !p.encapsulamento.is_empty() {
        linhas.push(json!([t!("Encapsulamento"), p.encapsulamento]));
    }
    if !p.descricao.is_empty() && p.descricao != p.valor {
        linhas.push(json!([t!("Descrição"), p.descricao]));
    }
    linhas.push(json!([t!("Face"), if p.lado == "topo" { t!("De cima") } else { t!("De baixo") }]));
    linhas.push(json!([t!("Posição"), format!("X {} · Y {} mm", numero(p.x, 2), numero(y_do_arquivo(placa, p.y), 2))]));
    linhas.push(json!([t!("Rotação"), format!("{}°", numero(p.rotacao, 1))]));
    if !p.montada {
        linhas.push(json!([t!("Montagem"), t!("Não montar (DNP)")]));
    }
    let ligados = pinos.iter().filter(|q| q["rede"].as_str().map_or(false, |r| !r.is_empty())).count();
    Some(json!({"classe": "peca", "ref": ref_, "valor": p.valor, "lado": p.lado, "linhas": linhas, "pinos": pinos, "ligados": ligados}))
}

/// Distância do ponto ao eixo da trilha.
fn perto(x: f64, y: f64, t: &Trilha) -> f64 {
    let (dx, dy) = (t.x2 - t.x1, t.y2 - t.y1);
    let q = dx * dx + dy * dy;
    let k = if q != 0.0 { (((x - t.x1) * dx + (y - t.y1) * dy) / q).clamp(0.0, 1.0) } else { 0.0 };
    (x - t.x1 - k * dx).hypot(y - t.y1 - k * dy)
}

/// O que há da rede embaixo do clique: pino de componente, via, trilha ou plano.
fn ponto_clicado(placa: &Placa, rede: &str, x: f64, y: f64, camada: &str) -> Option<Value> {
    let mut pads: Vec<_> = placa.pads_da(rede).filter(|q| q.camada == camada && q.contorno.len() >= 3).collect();
    pads.sort_by(|a, b| (a.x - x).hypot(a.y - y).partial_cmp(&(b.x - x).hypot(b.y - y)).unwrap_or(std::cmp::Ordering::Equal));
    for q in pads.into_iter().take(4) {
        let area = geo::de_contorno(&q.contorno, &[]);
        if geo::distancia(&area, [x, y]) <= 0.04 {
            if !q.peca.is_empty() {
                return Some(json!({"tipo": "pino", "texto": t!("Pino {0} do {1}", q.pino, q.peca), "ref": q.peca, "pino": q.pino}));
            }
            let c = geo::limites(&area).unwrap_or([0.0; 4]);
            return Some(json!({"tipo": "via", "texto": t!("Via de {0}", mm(c[2] - c[0], 2))}));
        }
    }
    let mais_perto = placa.trilhas_de(rede).filter(|t| t.camada == camada).min_by(|a, b| perto(x, y, a).partial_cmp(&perto(x, y, b)).unwrap_or(std::cmp::Ordering::Equal));
    if let Some(t) = mais_perto {
        if perto(x, y, t) <= t.largura / 2.0 + 0.08 {
            return Some(json!({"tipo": "trilha", "texto": t!("Trilha de {0} de largura", mm(t.largura, 3)), "largura": arred(t.largura, 4)}));
        }
    }
    if placa.malhas_da(rede).any(|m| m.camada == camada) {
        return Some(json!({"tipo": "plano", "texto": t!("Plano de cobre")}));
    }
    None
}

/// Número como chave de conjunto ordenado.
fn milesimos(v: f64) -> i64 {
    (v * 1000.0).round() as i64
}

pub fn rede(placa: &Placa, cat: &Catalogo, nome: &str, clique: Option<(f64, f64, &str)>) -> Value {
    let cobres = placa.nomes_dos_cobres();
    let mut por: Vec<(&str, Vec<&str>)> = vec![];
    for p in &placa.pecas {
        let mut meus: Vec<&str> = p.pinos.iter().filter(|x| x.1 == nome).map(|x| x.0.as_str()).collect();
        if !meus.is_empty() {
            meus.sort_by_key(|n| ordem(n));
            por.push((&p.ref_, meus));
        }
    }
    por.sort_by_key(|x| ordem(x.0));
    let ligacoes: Vec<Value> = por.iter().map(|(r, pinos)| {
        let p = placa.peca(r).unwrap();
        json!({"ref": r, "valor": p.valor, "pinos": pinos.iter().map(|n| json!({"n": n, "nome": p.nomes_pinos.get(*n).map(|s| s.as_str()).unwrap_or("")})).collect::<Vec<_>>()})
    }).collect();
    let mut camadas: Vec<Value> = vec![];
    let (mut total, mut todas_larguras) = (0.0, BTreeSet::new());
    for c in &cobres {
        let t: Vec<&Trilha> = placa.trilhas_de(nome).filter(|q| &q.camada == c).collect();
        let m: Vec<_> = placa.malhas_da(nome).filter(|q| &q.camada == c).collect();
        if t.is_empty() && m.is_empty() {
            continue;
        }
        let larg: BTreeSet<i64> = t.iter().map(|q| milesimos(q.largura)).collect();
        let area: f64 = m.iter().map(|q| geo::area_de(&geo::de_contorno(&q.pontos, &q.recortes))).sum();
        let comprimento = arred(t.iter().map(|q| (q.x2 - q.x1).hypot(q.y2 - q.y1)).sum(), 2);
        total += comprimento;
        todas_larguras.extend(larg.iter().copied());
        camadas.push(json!({"camada": c, "trilhas": t.len(), "comprimento": comprimento, "larguras": larg.iter().map(|w| *w as f64 / 1000.0).collect::<Vec<_>>(), "plano": arred(area, 1)}));
    }
    let vias: BTreeSet<(i64, i64)> = placa.pads_da(nome).filter(|q| q.peca.is_empty()).map(|q| ((q.x * 100.0).round() as i64, (q.y * 100.0).round() as i64)).collect();
    let medidas = json!({"comprimento": arred(total, 2), "camadas": camadas, "vias": vias.len(), "larguras": todas_larguras.iter().map(|w| *w as f64 / 1000.0).collect::<Vec<_>>()});
    let clicado = clique.filter(|c| cobres.iter().any(|n| n == c.2)).and_then(|(x, y, camada)| {
        let mut c = ponto_clicado(placa, nome, x, y, camada)?;
        c["camada"] = json!(camada);
        Some(c)
    });
    let alim = cat.alimentacao.contains_key(nome);
    json!({
        "classe": "rede", "ref": nome, "papel": papel(nome, cat), "alimentacao": alim, "tensao": cat.alimentacao.get(nome).copied().flatten(), "ligacoes": ligacoes,
        "pinos": por.iter().map(|x| x.1.len()).sum::<usize>(), "medidas": medidas, "clicado": clicado,
    })
}
