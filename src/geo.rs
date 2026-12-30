//! Geometria plana em milímetros: áreas com furos, união, diferença, alargamento e medidas.
//! As operações entre polígonos são feitas pela biblioteca i_overlay; aqui ficam a conversão e as medidas simples.

use i_overlay::core::fill_rule::FillRule;
use i_overlay::core::overlay_rule::OverlayRule;
use i_overlay::float::simplify::SimplifyShape;
use i_overlay::float::single::SingleFloatOverlay;
use i_overlay::mesh::float::outline::offset::OutlineOffset;
use i_overlay::mesh::float::stroke::offset::StrokeOffset;
use i_overlay::mesh::float::style::{LineCap, LineJoin, OutlineStyle, StrokeStyle};

pub type P = [f64; 2];
/// Um laço fechado, sem repetir o primeiro ponto no fim.
pub type Anel = Vec<P>;
/// Contorno de fora (anti-horário) e furos (horários).
pub type Poligono = Vec<Anel>;
/// Vários polígonos que não se sobrepõem.
pub type Area = Vec<Poligono>;

pub fn area_do_anel(a: &[P]) -> f64 {
    let n = a.len();
    if n < 3 {
        return 0.0;
    }
    let mut s = 0.0;
    for i in 0..n {
        let (p, q) = (a[i], a[(i + 1) % n]);
        s += p[0] * q[1] - q[0] * p[1];
    }
    s / 2.0
}

pub fn area_do_poligono(p: &Poligono) -> f64 {
    p.iter().enumerate().map(|(i, a)| if i == 0 { area_do_anel(a).abs() } else { -area_do_anel(a).abs() }).sum()
}

pub fn area_de(a: &Area) -> f64 {
    a.iter().map(area_do_poligono).sum()
}

pub fn limites_de_pontos<'a>(pts: impl IntoIterator<Item = &'a P>) -> Option<[f64; 4]> {
    let mut b: Option<[f64; 4]> = None;
    for p in pts {
        b = Some(match b {
            None => [p[0], p[1], p[0], p[1]],
            Some(q) => [q[0].min(p[0]), q[1].min(p[1]), q[2].max(p[0]), q[3].max(p[1])],
        });
    }
    b
}

pub fn limites(a: &Area) -> Option<[f64; 4]> {
    limites_de_pontos(a.iter().filter_map(|p| p.first()).flatten())
}

/// Tira pontos repetidos em sequência e o fecho repetido.
pub fn limpar(mut a: Anel) -> Anel {
    a.dedup_by(|x, y| (x[0] - y[0]).abs() < 1e-9 && (x[1] - y[1]).abs() < 1e-9);
    while a.len() > 1 && (a[0][0] - a[a.len() - 1][0]).abs() < 1e-9 && (a[0][1] - a[a.len() - 1][1]).abs() < 1e-9 {
        a.pop();
    }
    a
}

fn orientar(mut a: Anel, positivo: bool) -> Anel {
    if (area_do_anel(&a) > 0.0) != positivo {
        a.reverse();
    }
    a
}

/// Área de um contorno qualquer, com recortes: conserta laços que se cruzam e furos costurados por uma fenda.
pub fn de_contorno(pontos: &[P], recortes: &[Anel]) -> Area {
    let fora = limpar(pontos.to_vec());
    if fora.len() < 3 {
        return vec![];
    }
    let mut forma: Poligono = vec![orientar(fora, true)];
    for r in recortes {
        let r = limpar(r.clone());
        if r.len() >= 3 {
            forma.push(orientar(r, false));
        }
    }
    forma.simplify_shape(FillRule::NonZero)
}

/// Junta tudo em áreas que não se sobrepõem.
pub fn unir(partes: Vec<Poligono>) -> Area {
    if partes.is_empty() {
        return vec![];
    }
    let vazio: Vec<Poligono> = vec![];
    partes.overlay(&vazio, OverlayRule::Subject, FillRule::NonZero)
}

pub fn unir_areas(areas: Vec<Area>) -> Area {
    unir(areas.into_iter().flatten().collect())
}

pub fn diferenca(a: &Area, b: &Area) -> Area {
    if a.is_empty() || b.is_empty() {
        return a.clone();
    }
    a.overlay(b, OverlayRule::Difference, FillRule::NonZero)
}

/// Como `diferenca`, mas passa a área pelo mesmo acerto mesmo quando não há o que tirar.
pub fn recortar(a: &Area, b: &Area) -> Area {
    if a.is_empty() {
        return a.clone();
    }
    a.overlay(b, OverlayRule::Difference, FillRule::NonZero)
}

pub fn intersecao(a: &Area, b: &Area) -> Area {
    if a.is_empty() || b.is_empty() {
        return vec![];
    }
    a.overlay(b, OverlayRule::Intersect, FillRule::NonZero)
}

/// Alarga (d > 0) ou encolhe (d < 0) a área, com cantos redondos.
pub fn alargar(a: &Area, d: f64) -> Area {
    if a.is_empty() || d.abs() < 1e-9 {
        return a.clone();
    }
    let estilo = OutlineStyle::new(d).line_join(LineJoin::Round(0.35));
    a.outline(&estilo)
}

/// Alarga com cantos vivos, como o contorno de um plano desenhado com traço de ponta quadrada.
pub fn alargar_reto(a: &Area, d: f64) -> Area {
    if a.is_empty() || d.abs() < 1e-9 {
        return a.clone();
    }
    let estilo = OutlineStyle::new(d).line_join(LineJoin::Miter(0.1));
    a.outline(&estilo)
}

/// Polígono em torno de um caminho aberto, com pontas redondas.
pub fn traco(caminho: &[P], largura: f64) -> Area {
    let c = limpar_aberto(caminho);
    if c.len() < 2 {
        return c.first().map(|p| vec![vec![circulo_em(*p, largura, 12)]]).unwrap_or_default();
    }
    let estilo = StrokeStyle::new(largura).line_join(LineJoin::Round(0.4)).start_cap(LineCap::Round(0.4)).end_cap(LineCap::Round(0.4));
    c.stroke(estilo, false)
}

fn limpar_aberto(c: &[P]) -> Vec<P> {
    let mut v = c.to_vec();
    v.dedup_by(|x, y| (x[0] - y[0]).abs() < 1e-9 && (x[1] - y[1]).abs() < 1e-9);
    v
}

pub fn circulo_em(c: P, d: f64, n: usize) -> Anel {
    (0..n).map(|i| {
        let a = 2.0 * std::f64::consts::PI * i as f64 / n as f64;
        [c[0] + d / 2.0 * a.cos(), c[1] + d / 2.0 * a.sin()]
    }).collect()
}

/// Cápsula de um segmento de trilha: meia volta em cada ponta, com `q` pontos por quarto de volta.
pub fn capsula(a: P, b: P, largura: f64, q: usize) -> Anel {
    let r = largura / 2.0;
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let n = dx.hypot(dy);
    if n < 1e-9 {
        return circulo_em(a, largura, 4 * q);
    }
    let base = dy.atan2(dx);
    let mut pts = Vec::with_capacity(4 * q + 2);
    for i in 0..=2 * q {
        let t = base - std::f64::consts::FRAC_PI_2 + std::f64::consts::PI * i as f64 / (2 * q) as f64;
        pts.push([b[0] + r * t.cos(), b[1] + r * t.sin()]);
    }
    for i in 0..=2 * q {
        let t = base + std::f64::consts::FRAC_PI_2 + std::f64::consts::PI * i as f64 / (2 * q) as f64;
        pts.push([a[0] + r * t.cos(), a[1] + r * t.sin()]);
    }
    pts
}

/// Douglas-Peucker em laço fechado. Mantém pelo menos um triângulo.
pub fn simplificar_anel(a: &[P], tol: f64) -> Anel {
    let n = a.len();
    if n <= 4 || tol <= 0.0 {
        return a.to_vec();
    }
    // âncoras: o ponto mais à esquerda e o mais distante dele
    let i0 = (0..n).min_by(|&i, &j| a[i][0].partial_cmp(&a[j][0]).unwrap()).unwrap();
    let i1 = (0..n).max_by(|&i, &j| dist2(a[i], a[i0]).partial_cmp(&dist2(a[j], a[i0])).unwrap()).unwrap();
    let (lo, hi) = (i0.min(i1), i0.max(i1));
    let mut fica = vec![false; n];
    fica[lo] = true;
    fica[hi] = true;
    let ida: Vec<usize> = (lo..=hi).collect();
    let volta: Vec<usize> = (hi..n).chain(0..=lo).collect();
    for cadeia in [ida, volta] {
        let mut pilha = vec![(0usize, cadeia.len() - 1)];
        while let Some((s, e)) = pilha.pop() {
            if e <= s + 1 {
                continue;
            }
            let (pa, pb) = (a[cadeia[s]], a[cadeia[e]]);
            let (mut m, mut k) = (0.0, s);
            for i in s + 1..e {
                let d = dist_ponto_segmento(a[cadeia[i]], pa, pb);
                if d > m {
                    m = d;
                    k = i;
                }
            }
            if m > tol {
                fica[cadeia[k]] = true;
                pilha.push((s, k));
                pilha.push((k, e));
            }
        }
    }
    let r: Anel = (0..n).filter(|&i| fica[i]).map(|i| a[i]).collect();
    if r.len() >= 3 { r } else { a.to_vec() }
}

pub fn simplificar(a: &Area, tol: f64) -> Area {
    a.iter().filter_map(|p| {
        let mut q: Poligono = Vec::with_capacity(p.len());
        for (i, anel) in p.iter().enumerate() {
            let s = simplificar_anel(anel, tol);
            if s.len() >= 3 && area_do_anel(&s).abs() > 1e-9 {
                q.push(s);
            } else if i == 0 {
                return None;
            }
        }
        Some(q)
    }).collect()
}

fn dist2(a: P, b: P) -> f64 {
    (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)
}

pub fn dist_ponto_segmento(p: P, a: P, b: P) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let q = dx * dx + dy * dy;
    let k = if q > 0.0 { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / q).clamp(0.0, 1.0) } else { 0.0 };
    (p[0] - a[0] - k * dx).hypot(p[1] - a[1] - k * dy)
}

pub fn dentro_do_anel(p: P, a: &[P]) -> bool {
    let n = a.len();
    let mut d = false;
    let mut j = n.wrapping_sub(1);
    for i in 0..n {
        let (pi, pj) = (a[i], a[j]);
        if (pi[1] > p[1]) != (pj[1] > p[1]) && p[0] < (pj[0] - pi[0]) * (p[1] - pi[1]) / (pj[1] - pi[1]) + pi[0] {
            d = !d;
        }
        j = i;
    }
    d
}

pub fn dentro_do_poligono(p: P, pol: &Poligono) -> bool {
    !pol.is_empty() && dentro_do_anel(p, &pol[0]) && !pol[1..].iter().any(|f| dentro_do_anel(p, f))
}

pub fn contem(a: &Area, p: P) -> bool {
    a.iter().any(|pol| dentro_do_poligono(p, pol))
}

/// Distância do ponto à área: 0 dentro dela.
pub fn distancia(a: &Area, p: P) -> f64 {
    if contem(a, p) {
        return 0.0;
    }
    let mut m = f64::INFINITY;
    for pol in a {
        for anel in pol {
            let n = anel.len();
            for i in 0..n {
                m = m.min(dist_ponto_segmento(p, anel[i], anel[(i + 1) % n]));
            }
        }
    }
    m
}

/// Um ponto garantidamente dentro do polígono: no meio do maior trecho de uma linha horizontal que o corta.
pub fn ponto_dentro(pol: &Poligono) -> Option<P> {
    let b = limites_de_pontos(pol.first()?.iter())?;
    for f in [0.5, 0.37, 0.63, 0.21, 0.79, 0.11, 0.89] {
        let y = b[1] + (b[3] - b[1]) * f;
        let mut xs = vec![];
        for anel in pol {
            let n = anel.len();
            for i in 0..n {
                let (p, q) = (anel[i], anel[(i + 1) % n]);
                if (p[1] > y) != (q[1] > y) {
                    xs.push(p[0] + (y - p[1]) * (q[0] - p[0]) / (q[1] - p[1]));
                }
            }
        }
        xs.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let melhor = xs.chunks(2).filter(|c| c.len() == 2).max_by(|a, b| (a[1] - a[0]).partial_cmp(&(b[1] - b[0])).unwrap());
        if let Some(c) = melhor {
            if c[1] - c[0] > 1e-6 {
                return Some([(c[0] + c[1]) / 2.0, y]);
            }
        }
    }
    None
}

pub fn girar(x: f64, y: f64, graus: f64, ox: f64, oy: f64) -> P {
    let a = graus.to_radians();
    let (s, c) = a.sin_cos();
    [ox + x * c - y * s, oy + x * s + y * c]
}

pub fn circulo(d: f64, n: usize) -> Anel {
    circulo_em([0.0, 0.0], d, n)
}

pub fn ret_redondo(w: f64, h: f64, r: f64, n: usize) -> Anel {
    let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
    if r < 1e-4 {
        return vec![[-w / 2.0, -h / 2.0], [w / 2.0, -h / 2.0], [w / 2.0, h / 2.0], [-w / 2.0, h / 2.0]];
    }
    let mut pts = Vec::with_capacity(4 * (n + 1));
    for (cx, cy, a0) in [(w / 2.0 - r, h / 2.0 - r, 0.0f64), (r - w / 2.0, h / 2.0 - r, 90.0), (r - w / 2.0, r - h / 2.0, 180.0), (w / 2.0 - r, r - h / 2.0, 270.0)] {
        for i in 0..=n {
            let a = (a0 + 90.0 * i as f64 / n as f64).to_radians();
            pts.push([cx + r * a.cos(), cy + r * a.sin()]);
        }
    }
    pts
}

/// Pontos do arco, sem repetir o primeiro.
pub fn arco(x0: f64, y0: f64, x1: f64, y1: f64, cx: f64, cy: f64, horario: bool) -> Vec<P> {
    let r = (x0 - cx).hypot(y0 - cy);
    let a0 = (y0 - cy).atan2(x0 - cx);
    let mut a1 = (y1 - cy).atan2(x1 - cx);
    let dois_pi = 2.0 * std::f64::consts::PI;
    if horario && a1 >= a0 - 1e-9 {
        a1 -= dois_pi;
    }
    if !horario && a1 <= a0 + 1e-9 {
        a1 += dois_pi;
    }
    let n = (((a1 - a0).abs() / 8f64.to_radians()) as usize + 1).clamp(2, 72);
    let mut pts: Vec<P> = (1..n).map(|i| {
        let a = a0 + (a1 - a0) * i as f64 / n as f64;
        [cx + r * a.cos(), cy + r * a.sin()]
    }).collect();
    pts.push([x1, y1]);
    pts
}

/// Arco por três pontos, como lista de pontos (com o primeiro).
pub fn arco3(a: P, m: P, b: P) -> Vec<P> {
    let d = 2.0 * (a[0] * (m[1] - b[1]) + m[0] * (b[1] - a[1]) + b[0] * (a[1] - m[1]));
    if d.abs() < 1e-9 {
        return vec![a, b];
    }
    let q = [a[0] * a[0] + a[1] * a[1], m[0] * m[0] + m[1] * m[1], b[0] * b[0] + b[1] * b[1]];
    let cx = (q[0] * (m[1] - b[1]) + q[1] * (b[1] - a[1]) + q[2] * (a[1] - m[1])) / d;
    let cy = (q[0] * (b[0] - m[0]) + q[1] * (a[0] - b[0]) + q[2] * (m[0] - a[0])) / d;
    let horario = (m[0] - a[0]) * (b[1] - m[1]) - (m[1] - a[1]) * (b[0] - m[0]) < 0.0;
    let mut v = vec![a];
    v.extend(arco(a[0], a[1], b[0], b[1], cx, cy, horario));
    v
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn uniao_de_quadrados_sobrepostos() {
        let a = vec![vec![[0.0, 0.0], [2.0, 0.0], [2.0, 2.0], [0.0, 2.0]]];
        let b = vec![vec![[1.0, 1.0], [1.0, 3.0], [3.0, 3.0], [3.0, 1.0]]]; // horário de propósito
        let u = unir(vec![de_contorno(&a[0], &[]).remove(0), de_contorno(&b[0], &[]).remove(0)]);
        assert!((area_de(&u) - 7.0).abs() < 1e-6, "{}", area_de(&u));
    }

    #[test]
    fn diferenca_abre_furo() {
        let a = de_contorno(&[[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]], &[]);
        let f = de_contorno(&circulo_em([5.0, 5.0], 2.0, 32), &[]);
        let d = diferenca(&a, &f);
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].len(), 2);
        assert!((area_de(&d) - (100.0 - area_do_anel(&circulo_em([5.0, 5.0], 2.0, 32)))).abs() < 1e-4);
        assert!(!contem(&d, [5.0, 5.0]) && contem(&d, [1.0, 1.0]));
        assert!((distancia(&d, [5.0, 5.0]) - 1.0).abs() < 0.02);
    }

    #[test]
    fn capsula_tem_a_area_certa() {
        let c = capsula([0.0, 0.0], [10.0, 0.0], 1.0, 8);
        let esperado = 10.0 + std::f64::consts::PI * 0.25;
        assert!((area_do_anel(&c).abs() - esperado).abs() < 0.01);
    }

    #[test]
    fn alargar_e_encolher() {
        let a = de_contorno(&[[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]], &[]);
        let g = alargar(&a, 1.0);
        assert!((area_de(&g) - (100.0 + 40.0 + std::f64::consts::PI)).abs() < 0.1, "{}", area_de(&g));
        let m = alargar(&a, -1.0);
        assert!((area_de(&m) - 64.0).abs() < 0.05, "{}", area_de(&m));
    }

    #[test]
    fn arco_por_tres_pontos() {
        let p = arco3([1.0, 0.0], [0.0, 1.0], [-1.0, 0.0]);
        assert!(p.iter().all(|q| (q[0].hypot(q[1]) - 1.0).abs() < 1e-9) && p.len() > 10);
    }

    #[test]
    fn simplificar_mantem_os_cantos() {
        let mut a = vec![];
        for i in 0..=100 {
            a.push([i as f64 / 10.0, 0.0]);
        }
        a.push([10.0, 5.0]);
        a.push([0.0, 5.0]);
        let s = simplificar_anel(&a, 0.01);
        assert_eq!(s.len(), 4);
        assert!((area_do_anel(&s).abs() - 50.0).abs() < 1e-9);
    }
}
