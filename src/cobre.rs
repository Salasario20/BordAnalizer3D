//! O cobre de cada rede em cada camada, já unido em áreas.

use std::collections::BTreeMap;

use rayon::prelude::*;

use crate::geo::{self, Area, Poligono};
use crate::modelo::Placa;

pub type Chave = (String, String);

/// {(camada, rede): área}. A união de cada par roda em paralelo; as redes maiores vão primeiro.
pub fn unir(placa: &Placa) -> BTreeMap<Chave, Area> {
    let mut partes: BTreeMap<Chave, Vec<Poligono>> = BTreeMap::new();
    for t in &placa.trilhas {
        partes.entry((t.camada.clone(), t.rede.clone())).or_default().push(vec![geo::capsula([t.x1, t.y1], [t.x2, t.y2], t.largura.max(0.02), 5)]);
    }
    for p in &placa.pads {
        let l = partes.entry((p.camada.clone(), p.rede.clone())).or_default();
        if p.contorno.len() >= 3 {
            l.extend(geo::de_contorno(&p.contorno, &[]));
        }
    }
    for m in &placa.malhas {
        partes.entry((m.camada.clone(), m.rede.clone())).or_default().extend(geo::de_contorno(&m.pontos, &m.recortes));
    }
    let mut lista: Vec<(Chave, Vec<Poligono>)> = partes.into_iter().collect();
    lista.sort_by_key(|(_, l)| std::cmp::Reverse(l.iter().map(|p| p.iter().map(|a| a.len()).sum::<usize>()).sum::<usize>()));
    lista.into_par_iter().map(|(k, l)| (k, geo::unir(l))).collect()
}
