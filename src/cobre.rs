//! O cobre de cada rede em cada camada, já unido em áreas.

use std::collections::BTreeMap;

use rayon::prelude::*;

use crate::geo::{self, Area, Poligono};
use crate::modelo::{Malha, Pad, Placa, Trilha};

pub type Chave = (String, String);

/// {(camada, rede): área}. Cada par monta as suas formas e faz a união numa tarefa própria, em paralelo; os pares maiores vão primeiro.
pub fn unir(placa: &Placa) -> BTreeMap<Chave, Area> {
    #[derive(Default)]
    struct Grupo<'a> {
        trilhas: Vec<&'a Trilha>,
        pads: Vec<&'a Pad>,
        malhas: Vec<&'a Malha>,
    }
    let mut grupos: BTreeMap<(&str, &str), Grupo> = BTreeMap::new();
    for t in &placa.trilhas {
        grupos.entry((&t.camada, &t.rede)).or_default().trilhas.push(t);
    }
    for p in &placa.pads {
        grupos.entry((&p.camada, &p.rede)).or_default().pads.push(p);
    }
    for m in &placa.malhas {
        grupos.entry((&m.camada, &m.rede)).or_default().malhas.push(m);
    }
    let mut lista: Vec<((&str, &str), Grupo)> = grupos.into_iter().collect();
    let peso = |g: &Grupo| g.trilhas.len() * 12 + g.pads.iter().map(|p| p.contorno.len()).sum::<usize>() + g.malhas.iter().map(|m| m.pontos.len() + m.recortes.iter().map(|r| r.len()).sum::<usize>()).sum::<usize>();
    lista.sort_by_cached_key(|(_, g)| std::cmp::Reverse(peso(g)));
    // uma tarefa por par: como a lista vem do maior para o menor, dividir em metades deixaria todo o peso numa linha de execução só
    lista.into_par_iter().with_max_len(1).map(|((camada, rede), g)| {
        let mut partes: Vec<Poligono> = Vec::with_capacity(g.trilhas.len() + g.pads.len() + g.malhas.len());
        partes.extend(g.trilhas.iter().map(|t| vec![geo::capsula([t.x1, t.y1], [t.x2, t.y2], t.largura.max(0.02), 5)]));
        for p in g.pads.iter().filter(|p| p.contorno.len() >= 3) {
            partes.extend(geo::de_contorno(&p.contorno, &[]));
        }
        for m in &g.malhas {
            partes.extend(geo::de_contorno(&m.pontos, &m.recortes));
        }
        ((camada.to_string(), rede.to_string()), geo::unir(partes))
    }).collect()
}
