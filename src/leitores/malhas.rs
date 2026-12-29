//! Preenche plano de cobre quando o arquivo só traz o contorno dele (Eagle, Fusion), e descobre a rede de planos sem nome.

use std::collections::HashMap;

use crate::geo::{self, Area, Poligono, P};
use crate::modelo::{Furo, Malha, Pad, Placa, Trilha};
use crate::t;

/// Pedido de preenchimento: menor `ordem` ganha de quem vem depois.
pub struct Pedido {
    pub camada: String,
    pub rede: String,
    pub pontos: Vec<P>,
    pub folga: f64,
    pub ordem: i64,
    pub largura: f64,
}

struct Item {
    rede: String,
    area: Area,
    caixa: [f64; 4],
}

fn item(rede: &str, area: Area) -> Option<Item> {
    geo::limites(&area).map(|caixa| Item { rede: rede.to_string(), area, caixa })
}

fn caixas_se_tocam(a: &[f64; 4], b: &[f64; 4], folga: f64) -> bool {
    a[0] - folga <= b[2] && b[0] <= a[2] + folga && a[1] - folga <= b[3] && b[1] <= a[3] + folga
}

fn tocam(a: &Poligono, caixa: &[f64; 4], b: &Item) -> bool {
    if !caixas_se_tocam(caixa, &b.caixa, 0.0) {
        return false;
    }
    let um = vec![a.clone()];
    b.area.iter().any(|p| p.first().and_then(|x| x.first()).map_or(false, |q| geo::dentro_do_poligono(*q, a)))
        || a.first().and_then(|x| x.first()).map_or(false, |q| geo::contem(&b.area, *q))
        || !geo::intersecao(&um, &b.area).is_empty()
}

/// As ligações térmicas não são desenhadas: o pad da mesma rede encosta direto no plano.
#[allow(clippy::too_many_arguments)]
pub fn preencher(contorno: &[P], recortes: &[Vec<P>], trilhas: &[Trilha], pads: &[Pad], furos: &[Furo], malhas: &[Malha], mut pedidos: Vec<Pedido>, borda: f64) -> Vec<Malha> {
    let mut placa = geo::alargar(&geo::de_contorno(contorno, &[]), -borda);
    for r in recortes {
        placa = geo::diferenca(&placa, &geo::alargar(&geo::de_contorno(r, &[]), borda));
    }
    let mut por_camada: HashMap<&str, Vec<Item>> = HashMap::new();
    for x in trilhas {
        por_camada.entry(&x.camada).or_default().extend(item(&x.rede, vec![vec![geo::capsula([x.x1, x.y1], [x.x2, x.y2], (x.largura / 2.0).max(0.01) * 2.0, 3)]]));
    }
    for p in pads.iter().filter(|p| p.contorno.len() > 2) {
        por_camada.entry(&p.camada).or_default().extend(item(&p.rede, geo::de_contorno(&p.contorno, &[])));
    }
    for m in malhas {
        por_camada.entry(&m.camada).or_default().extend(item(&m.rede, geo::de_contorno(&m.pontos, &m.recortes)));
    }
    let soltos: Vec<Area> = furos.iter().filter(|f| f.tipo == "NONPLATED").map(|f| vec![vec![geo::circulo_em([f.x, f.y], f.diametro, 64)]]).collect();
    for l in por_camada.values_mut() {
        l.extend(soltos.iter().filter_map(|a| item("", a.clone())));
    }
    pedidos.sort_by_key(|q| q.ordem);
    let mut novas = vec![];
    let mut feitas: HashMap<String, Vec<Item>> = HashMap::new();
    for q in &pedidos {
        let mut a = geo::intersecao(&geo::alargar_reto(&geo::de_contorno(&q.pontos, &[]), q.largura / 2.0), &placa);
        let Some(caixa) = geo::limites(&a) else { continue };
        let vazio = vec![];
        let itens = por_camada.get(q.camada.as_str()).unwrap_or(&vazio);
        let perto: Vec<&Item> = itens.iter().filter(|i| caixas_se_tocam(&caixa, &i.caixa, q.folga)).collect();
        let mut corta: Vec<Poligono> = vec![];
        for i in perto.iter().filter(|i| i.rede != q.rede || i.rede.is_empty()) {
            corta.extend(geo::alargar(&i.area, q.folga));
        }
        for i in feitas.get(&q.camada).into_iter().flatten().filter(|i| i.rede != q.rede) {
            corta.extend(geo::alargar(&i.area, q.folga));
        }
        if !corta.is_empty() {
            a = geo::diferenca(&a, &geo::unir(corta));
        }
        let k = (q.largura / 2.0).max(0.05);
        a = geo::alargar(&geo::alargar(&a, -k), k); // tira filete mais fino que o traço do plano
        let meus: Vec<&Item> = perto.iter().filter(|i| i.rede == q.rede && !i.rede.is_empty()).cloned().collect();
        for pol in a {
            let Some(cx) = geo::limites(&vec![pol.clone()]) else { continue };
            if geo::area_do_poligono(&pol) < 0.05 || !meus.iter().any(|g| tocam(&pol, &cx, g)) {
                continue; // ilha solta: o programa de origem também descarta
            }
            let Some(pol) = geo::simplificar(&vec![pol], 0.01).into_iter().next() else { continue };
            let mut aneis = pol.clone().into_iter();
            novas.push(Malha { camada: q.camada.clone(), rede: q.rede.clone(), pontos: aneis.next().unwrap_or_default(), recortes: aneis.collect() });
            feitas.entry(q.camada.clone()).or_default().extend(item(&q.rede, vec![pol]));
        }
    }
    novas
}

/// Alguns programas exportam o plano interno sem dizer de que rede ele é. Quem conta é o furo: se ele encosta no cobre, é a mesma rede.
pub fn dar_rede(placa: &mut Placa) -> Vec<String> {
    let mut sem: Vec<(String, Vec<usize>)> = vec![];
    for (i, m) in placa.malhas.iter().enumerate() {
        if m.rede.is_empty() && !placa.negativas.contains(&m.camada) {
            match sem.iter_mut().find(|x| x.0 == m.camada) {
                Some(x) => x.1.push(i),
                None => sem.push((m.camada.clone(), vec![i])),
            }
        }
    }
    if sem.is_empty() {
        return vec![];
    }
    let chave = |x: f64, y: f64, r: &str| (x.to_bits(), y.to_bits(), r.to_string());
    let furos: Vec<(u64, u64, String)> = placa.furos.iter().filter(|f| !f.rede.is_empty() && f.tipo != "NONPLATED").map(|f| chave(f.x, f.y, &f.rede)).collect();
    // camada -> rede -> área somada, na ordem em que as redes aparecem
    let mut achadas: Vec<(String, Vec<(String, f64)>)> = vec![];
    for (camada, indices) in sem {
        let mut pontos: std::collections::HashSet<(u64, u64, String)> = furos.iter().cloned().collect();
        pontos.extend(placa.pads.iter().filter(|p| p.camada == camada && !p.rede.is_empty()).map(|p| chave(p.x, p.y, &p.rede)));
        if pontos.is_empty() {
            continue;
        }
        for i in indices {
            let area = geo::de_contorno(&placa.malhas[i].pontos, &placa.malhas[i].recortes);
            let Some(cx) = geo::limites(&area) else { continue };
            let mut votos: Vec<(&str, usize)> = vec![];
            let mut total = 0;
            for (x, y, r) in &pontos {
                let p = [f64::from_bits(*x), f64::from_bits(*y)];
                if p[0] < cx[0] || p[0] > cx[2] || p[1] < cx[1] || p[1] > cx[3] || !geo::contem(&area, p) {
                    continue;
                }
                total += 1;
                match votos.iter_mut().find(|v| v.0 == r) {
                    Some(v) => v.1 += 1,
                    None => votos.push((r, 1)),
                }
            }
            let Some((rede, n)) = votos.iter().max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(a.0))).map(|v| (v.0.to_string(), v.1)) else { continue };
            if n as f64 >= 0.8 * total as f64 {
                placa.malhas[i].rede = rede.clone();
                let l = match achadas.iter_mut().find(|x| x.0 == camada) {
                    Some(x) => &mut x.1,
                    None => {
                        achadas.push((camada.clone(), vec![]));
                        &mut achadas.last_mut().unwrap().1
                    }
                };
                match l.iter_mut().find(|x| x.0 == rede) {
                    Some(x) => x.1 += geo::area_de(&area),
                    None => l.push((rede, geo::area_de(&area))),
                }
            }
        }
    }
    placa.esquecer_indices();
    achadas.into_iter().filter(|(_, v)| v.iter().map(|x| x.1).sum::<f64>() > 100.0).map(|(c, mut v)| {
        v.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
        t!("O arquivo não informa a rede do cobre da camada {0}: a rede foi identificada pelos furos ligados a ela ({1}).", c, v.iter().take(3).map(|x| x.0.as_str()).collect::<Vec<_>>().join(", "))
    }).collect()
}
