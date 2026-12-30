//! Lê o .kicad_pcb direto, sem precisar do KiCad. Só leitura. Serve para arquivos do KiCad 6 em diante.
//!
//! No KiCad o Y cresce para baixo; aqui ele é invertido na entrada, para ficar igual ao IPC-2581.

use std::collections::HashMap;
use std::path::Path;
use std::sync::OnceLock;

use rayon::prelude::*;

use unicode_normalization::char::is_combining_mark;
use unicode_normalization::UnicodeNormalization;

use crate::erro::Res;
use crate::geo::{self, arco3, circulo, girar, ret_redondo, P};
use crate::modelo::{Camada, Furo, Malha, Modelo3d, Pad, Peca, Placa, Trilha};
use crate::sexpr::{self, No};
use crate::{erro, t};

type Seri = Vec<(&'static str, f64, Vec<P>)>;
type Tinta = Vec<(&'static str, Vec<P>)>;

fn pontos(no: &No) -> Vec<P> {
    let mut saida = vec![];
    if let Some(p) = no.um("pts") {
        for x in p.resto() {
            match x.nome() {
                "xy" => saida.push([x.f(1), -x.f(2)]),
                "arc" => {
                    if let (Some(a), Some(m), Some(b)) = (x.xy("start"), x.xy("mid"), x.xy("end")) {
                        saida.extend(arco3(a, m, b));
                    }
                }
                _ => {}
            }
        }
    }
    saida
}

/// (pontos, fechado, largura, cheio) de uma linha, arco, círculo, retângulo, polígono ou curva.
pub fn traco(no: &No) -> (Vec<P>, bool, f64, bool) {
    let t = no.nome().split_once('_').map(|x| x.1).unwrap_or("");
    let w = match no.um("stroke") {
        Some(st) => st.num("width", 0.0),
        None => no.num("width", 0.0),
    };
    let f = no.um("fill");
    let cheio = f.map_or(false, |f| match f.itens().get(1).and_then(|x| x.texto()) {
        Some(v) => v == "yes" || v == "solid",
        None => f.val("type") == Some("solid"),
    });
    let z = [0.0, 0.0];
    match t {
        "line" => (vec![no.xy("start").unwrap_or(z), no.xy("end").unwrap_or(z)], false, w, false),
        "arc" => match (no.xy("start"), no.xy("mid"), no.xy("end")) {
            (Some(a), Some(m), Some(b)) => (arco3(a, m, b), false, w, false),
            _ => (vec![], false, w, false),
        },
        "circle" => {
            let (c, e) = (no.xy("center").unwrap_or(z), no.xy("end").unwrap_or(z));
            let r = (e[0] - c[0]).hypot(e[1] - c[1]);
            (circulo(2.0 * r, 40).into_iter().map(|p| [c[0] + p[0], c[1] + p[1]]).collect(), true, w, cheio)
        }
        "rect" => {
            let (a, b) = (no.xy("start").unwrap_or(z), no.xy("end").unwrap_or(z));
            let r = no.num("radius", 0.0);
            if r > 0.0 {
                let (cx, cy) = ((a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0);
                return (ret_redondo((b[0] - a[0]).abs(), (b[1] - a[1]).abs(), r, 12).into_iter().map(|p| [cx + p[0], cy + p[1]]).collect(), true, w, cheio);
            }
            (vec![a, [b[0], a[1]], b, [a[0], b[1]]], true, w, cheio)
        }
        "poly" => (pontos(no), true, w, cheio || f.is_none()),
        "curve" => {
            let p = pontos(no);
            if p.len() != 4 {
                return (p, false, w, false);
            }
            let curva = (0..17).map(|i| {
                let u = i as f64 / 16.0;
                let mut q = [0.0; 2];
                for k in 0..2 {
                    q[k] = (1.0 - u).powi(3) * p[0][k] + 3.0 * u * (1.0 - u).powi(2) * p[1][k] + 3.0 * u * u * (1.0 - u) * p[2][k] + u.powi(3) * p[3][k];
                }
                q
            }).collect();
            (curva, false, w, false)
        }
        _ => (vec![], false, w, false),
    }
}

type Letras = HashMap<char, (f64, Vec<Vec<P>>)>;

fn letras() -> &'static Letras {
    static L: OnceLock<Letras> = OnceLock::new();
    L.get_or_init(|| {
        let bruto: HashMap<String, (f64, Vec<Vec<P>>)> = serde_json::from_str(include_str!("../../dados/letras.json")).unwrap_or_default();
        bruto.into_iter().filter_map(|(k, v)| k.chars().next().map(|c| (c, v))).collect()
    })
}

/// Traços do texto da serigrafia. A letra é parecida com a do KiCad, não idêntica.
pub fn escrever(texto: &str, x: f64, y: f64, graus: f64, no: &No) -> (Vec<Vec<P>>, f64) {
    let vazio = No::L(vec![]);
    let ef = no.um("effects").unwrap_or(&vazio);
    let fo = ef.um("font").unwrap_or(&vazio);
    let (h, w) = fo.um("size").map(|t| (t.f(1), t.f(2))).unwrap_or((1.0, 1.0));
    if h < 0.1 {
        return (vec![], 0.0);
    }
    let esp = fo.num("thickness", 0.15);
    let ju = ef.um("justify").unwrap_or(&vazio);
    let espelho = if ju.palavra("mirror") { -1.0 } else { 1.0 };
    let (ky, kx) = (h / 21.0, w / 24.0);
    let texto: String = texto.nfd().filter(|c| !is_combining_mark(*c)).collect();
    let linhas: Vec<&str> = texto.split('\n').collect();
    let l = letras();
    let falta = l.get(&'?').cloned().unwrap_or((0.0, vec![]));
    let mut saida = vec![];
    for (n, li) in linhas.iter().enumerate() {
        let larg: f64 = li.chars().map(|c| l.get(&c).unwrap_or(&falta).0).sum::<f64>() * kx;
        let mut cx = if ju.palavra("left") { 0.0 } else if ju.palavra("right") { -larg } else { -larg / 2.0 };
        let total = (linhas.len() - 1) as f64 * h * 1.6;
        let base = if ju.palavra("top") { -h } else if ju.palavra("bottom") { total } else { total / 2.0 - h / 2.0 };
        let cy = base - n as f64 * h * 1.6;
        for c in li.chars() {
            let (av, tr) = l.get(&c).unwrap_or(&falta);
            for t in tr {
                saida.push(t.iter().map(|p| girar(espelho * (cx + p[0] * kx), cy + p[1] * ky, graus, x, y)).collect());
            }
            cx += av * kx;
        }
    }
    (saida, esp)
}

pub fn ler_kicad(caminho: &str) -> Res<Placa> {
    let nome = Path::new(caminho).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let bruto = std::fs::read(caminho).map_err(|e| erro!("Não foi possível abrir {0} ({1}).", nome, crate::abrir::motivo(&e)))?;
    let texto = String::from_utf8_lossy(&bruto);
    if !texto.trim_start().starts_with("(kicad_pcb") {
        return Err(erro!("{0} não é uma placa do KiCad 6 ou posterior. Abra no KiCad, salve novamente e abra o arquivo salvo.", nome));
    }
    let incompleto = || erro!("{0} está incompleto ou em um formato não suportado. Abra no KiCad, salve novamente e abra o arquivo salvo.", nome);
    // do primeiro nível ficam lidos só os itens pequenos; trilhas, planos e componentes são lidos na hora de usar, em paralelo
    let leve = |n: &str| matches!(n, "version" | "general" | "layers" | "setup" | "net");
    let partes = sexpr::partes(&texto, &["uuid", "tstamp"], leve, pesado).map_err(|_| incompleto())?;
    // um arquivo com defeito não pode derrubar o programa: qualquer pânico da leitura vira a mensagem de arquivo incompleto
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| Kicad::novo(partes, caminho).montar())) {
        Ok(r) => r,
        Err(_) => Err(incompleto()),
    }
}

fn pesado(n: &str) -> bool {
    matches!(n, "segment" | "arc" | "via" | "zone" | "footprint" | "module") || n.starts_with("gr_")
}

/// Até o KiCad 5 a pessoa podia rebatizar as camadas ("Dessus", "GND_2"): troca pelos nomes de fábrica. O número diz qual é qual.
fn nomes_padrao(r: &mut No) -> HashMap<String, String> {
    let mut troca: HashMap<String, String> = HashMap::new();
    if let No::L(itens) = r {
        for no in itens.iter_mut() {
            if no.nome() != "layers" {
                continue;
            }
            if let No::L(l) = no {
                for x in l.iter_mut().skip(1) {
                    let (num, nome, tipo) = (x.s(0).to_string(), x.s(1).to_string(), x.s(2).to_string());
                    if let Ok(k) = num.parse::<u32>() {
                        if k <= 31 && matches!(tipo.as_str(), "signal" | "power" | "mixed" | "jumper") && !nome.ends_with(".Cu") {
                            let novo = match k { 0 => "F.Cu".to_string(), 31 => "B.Cu".to_string(), _ => format!("In{k}.Cu") };
                            troca.insert(nome, novo.clone());
                            if let No::L(v) = x {
                                v[1] = No::T(novo.into());
                            }
                        }
                    }
                }
            }
            break;
        }
    }
    if !troca.is_empty() {
        trocar_camadas(r, &troca);
    }
    troca
}

fn trocar_camadas(no: &mut No, troca: &HashMap<String, String>) {
    {
        let eh = matches!(no.nome(), "layer" | "layers");
        if let No::L(v) = no {
            for (i, c) in v.iter_mut().enumerate() {
                match c {
                    No::T(s) if eh && i > 0 => {
                        if let Some(n) = troca.get(s.as_ref()) {
                            *s = n.clone().into();
                        }
                    }
                    No::L(_) => trocar_camadas(c, troca),
                    _ => {}
                }
            }
        }
    }
}

struct Kicad<'a> {
    r: No<'a>,
    partes: sexpr::Partes<'a>,
    troca: HashMap<String, String>,
    caminho: String,
    avisos: Vec<String>,
    redes: HashMap<String, String>,
}

struct Juntado {
    pads: Vec<Pad>,
    furos: Vec<Furo>,
    pecas: Vec<Peca>,
    /// referência → posição em `pecas`
    refs: HashMap<String, usize>,
    seri: Seri,
    tinta: Tinta,
    borda: Vec<Vec<P>>,
}

#[derive(Default)]
struct Feita {
    pads: Vec<Pad>,
    furos: Vec<Furo>,
    seri: Seri,
    tinta: Tinta,
    borda: Vec<Vec<P>>,
    peca: Option<Peca>,
    com_cobre: bool,
    escala: bool,
}

impl<'a> Kicad<'a> {
    fn novo(mut partes: sexpr::Partes<'a>, caminho: &str) -> Self {
        let mut r = std::mem::replace(&mut partes.raiz, No::L(vec![]));
        let troca = nomes_padrao(&mut r);
        let redes = r.todos("net").filter(|x| x.tem(2)).map(|x| (x.s(1).to_string(), x.s(2).to_string())).collect();
        Kicad { r, partes, troca, caminho: caminho.to_string(), avisos: vec![], redes }
    }

    /// Lê um item do primeiro nível, já com os nomes de camada de fábrica.
    fn item(&self, trecho: &'a str) -> No<'a> {
        let mut no = self.partes.ler(trecho);
        if !self.troca.is_empty() {
            trocar_camadas(&mut no, &self.troca);
        }
        no
    }

    /// Aplica `f` a cada item de nome `nome`, em paralelo, e devolve os resultados na ordem do arquivo.
    fn cada<R: Send>(&self, nome: &str, f: impl Fn(&No) -> R + Sync) -> Vec<R> {
        let trechos: Vec<&'a str> = self.partes.trechos(|n| n == nome).collect();
        // os planos têm tamanhos muito diferentes: uma tarefa por item; trilhas e vias são milhares de itens pequenos e vão aos lotes
        let lote = if nome == "zone" { 1 } else { 256 };
        trechos.par_chunks(lote).flat_map_iter(|l| l.iter().map(|t| f(&self.item(t))).collect::<Vec<_>>()).collect()
    }

    fn rede(&self, no: &No) -> String {
        let Some(x) = no.um("net") else { return String::new() };
        if !x.tem(1) {
            return String::new();
        }
        let n = if x.tem(2) {
            x.s(2).to_string()
        } else if !self.redes.is_empty() {
            self.redes.get(x.s(1)).cloned().unwrap_or_default()
        } else {
            x.s(1).to_string()
        };
        if n.contains('{') { n.replace("{slash}", "/") } else { n }
    }

    /// Camadas de cobre de um pad ou via.
    fn cobres_de(no: &No, nomes: &[String]) -> Vec<String> {
        let mut saida = vec![];
        if let Some(x) = no.um("layers") {
            for c in x.resto() {
                let Some(c) = c.texto() else { continue };
                if c == "*.Cu" {
                    return nomes.to_vec();
                }
                if c == "F&B.Cu" {
                    return vec![nomes[0].clone(), nomes[nomes.len() - 1].clone()];
                }
                if nomes.iter().any(|n| n == c) {
                    saida.push(c.to_string());
                }
            }
        }
        saida
    }

    fn montar(mut self) -> Res<Placa> {
        let r = std::mem::replace(&mut self.r, No::L(vec![]));
        let mut ordem: Vec<String> = r.um("layers").map(|l| l.resto().iter().filter(|x| x.s(1).ends_with(".Cu")).map(|x| x.s(1).to_string()).collect()).unwrap_or_default();
        // no KiCad 9 a de baixo vem com número 2; na lista ela tem de ser a última
        let (f, meio, b): (Vec<String>, Vec<String>, Vec<String>) = (
            ordem.iter().filter(|c| *c == "F.Cu").cloned().collect(),
            ordem.iter().filter(|c| *c != "F.Cu" && *c != "B.Cu").cloned().collect(),
            ordem.iter().filter(|c| *c == "B.Cu").cloned().collect(),
        );
        ordem = [f, meio, b].concat();
        if ordem.is_empty() {
            return Err(erro!("Esta placa não tem camada de cobre."));
        }
        let (camadas, esp) = self.empilhamento(&r, &ordem);
        let mut malhas = vec![];
        let mut j = Juntado { pads: vec![], furos: vec![], pecas: vec![], refs: HashMap::new(), seri: vec![], tinta: vec![], borda: vec![] };
        let z = [0.0, 0.0];

        let mut trilhas: Vec<Trilha> = self.cada("segment", |s| {
            let (a, b) = (s.xy("start").unwrap_or(z), s.xy("end").unwrap_or(z));
            Trilha { camada: s.val("layer").unwrap_or("").to_string(), rede: self.rede(s), x1: a[0], y1: a[1], x2: b[0], y2: b[1], largura: s.num("width", 0.0) }
        });
        let arcos = self.cada("arc", |s| {
            let (Some(a), Some(m), Some(b)) = (s.xy("start"), s.xy("mid"), s.xy("end")) else { return vec![] };
            let (p, w, c, n) = (arco3(a, m, b), s.num("width", 0.0), s.val("layer").unwrap_or("").to_string(), self.rede(s));
            p.windows(2).map(|q| Trilha { camada: c.clone(), rede: n.clone(), x1: q[0][0], y1: q[0][1], x2: q[1][0], y2: q[1][1], largura: w }).collect::<Vec<_>>()
        });
        trilhas.extend(arcos.into_iter().flatten());
        let vias = self.cada("via", |v| {
            let [x, y] = v.xy("at").unwrap_or(z);
            let pontas = Self::cobres_de(v, &ordem);
            let pos = |c: &String| ordem.iter().position(|o| o == c).unwrap_or(0);
            let (i, k) = if pontas.is_empty() { (0, ordem.len() - 1) } else { (pos(&pontas[0]), pos(&pontas[pontas.len() - 1])) };
            let forma: Vec<P> = circulo(v.num("size", 0.0), 16).into_iter().map(|p| [x + p[0], y + p[1]]).collect();
            let n = self.rede(v);
            let pads: Vec<Pad> = ordem[i.min(k)..=i.max(k)].iter().map(|c| Pad { camada: c.clone(), rede: n.clone(), x, y, contorno: forma.clone(), peca: String::new(), pino: String::new() }).collect();
            (pads, Furo { x, y, diametro: v.num("drill", 0.0), tipo: "VIA".into(), rede: n })
        });
        for (pads, furo) in vias {
            j.pads.extend(pads);
            j.furos.push(furo);
        }
        let versao = r.num("version", 0.0);
        let zonas = self.cada("zone", |zona| {
            let mut malhas = vec![];
            let mut n = self.rede(zona);
            if n.is_empty() {
                n = zona.val("net_name").unwrap_or("").to_string();
            }
            // formato antigo do plano: a borda é um traço com esta largura, centrado no contorno gravado (mesma regra do KiCad)
            let sem_fio = versao >= 20250210.0 || zona.um("filled_areas_thickness").map_or(false, |x| x.palavra("no"));
            let fio = if sem_fio { 0.0 } else { zona.num("min_thickness", 0.0) / 2.0 };
            for f in zona.todos("filled_polygon") {
                let p = pontos(f);
                if p.len() < 3 {
                    continue;
                }
                let c = f.val("layer").or(zona.val("layer")).unwrap_or("").to_string();
                if fio > 0.02 {
                    for q in geo::alargar(&geo::de_contorno(&p, &[]), fio) {
                        let mut aneis = q.into_iter();
                        if let Some(fora) = aneis.next() {
                            malhas.push(Malha { camada: c.clone(), rede: n.clone(), pontos: fora, recortes: aneis.collect() });
                        }
                    }
                } else {
                    malhas.push(Malha { camada: c, rede: n.clone(), pontos: p, recortes: vec![] });
                }
            }
            (malhas, zona.um("polygon").is_some() && zona.um("keepout").is_none() && zona.um("filled_polygon").is_none() && !self.rede(zona).is_empty())
        });
        let sem_preencher = zonas.iter().any(|z| z.1);
        malhas.extend(zonas.into_iter().flat_map(|z| z.0));
        if sem_preencher {
            self.avisos.push(t!("Há plano de cobre não preenchido. No KiCad, pressione B e salve, para que o cobre apareça completo."));
        }
        let nada = HashMap::new();
        let desenhos: Vec<&str> = self.partes.trechos(|n| n.starts_with("gr_")).collect();
        for g in desenhos {
            Self::desenho(&self.item(g), 0.0, 0.0, 0.0, &mut j.seri, &mut j.tinta, &mut j.borda, &nada, 0.0);
        }
        // os componentes são lidos em paralelo, aos lotes, e montados na ordem do arquivo
        let pecas: Vec<&str> = self.partes.trechos(|n| n == "footprint").chain(self.partes.trechos(|n| n == "module")).collect();
        for lote in pecas.chunks(512) {
            let feitas: Vec<Feita> = lote.par_iter().map(|t| self.peca(&self.item(t), &ordem)).collect();
            for f in feitas {
                self.juntar(f, &mut j);
            }
        }
        let (contorno, recortes) = contorno(&j.borda, &trilhas, &j.pads, &mut self.avisos);
        let nome = Path::new(&self.caminho).file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if trilhas.is_empty() && j.pads.is_empty() {
            return Err(erro!("Esta placa ainda não tem trilhas nem componentes."));
        }
        Ok(Placa {
            nome, caminho: self.caminho, camadas, espessura: esp, contorno, trilhas, pads: j.pads, malhas, furos: j.furos, pecas: j.pecas,
            serigrafia: j.seri, avisos: self.avisos, recortes, tinta: j.tinta, ..Default::default()
        })
    }

    fn empilhamento(&mut self, r: &No, ordem: &[String]) -> (Vec<Camada>, f64) {
        let mut total = r.um("general").map_or(1.6, |g| g.num("thickness", 1.6));
        if total == 0.0 {
            total = 1.6;
        }
        let mut camadas = vec![];
        if let Some(st) = r.um("setup").and_then(|s| s.um("stackup")) {
            for l in st.todos("layer") {
                let tipo = l.val("type").unwrap_or("").to_lowercase();
                let e: f64 = l.todos("thickness").map(|x| x.f(1)).sum();
                if tipo == "copper" {
                    camadas.push(Camada::cobre(l.s(1), if e == 0.0 { 0.035 } else { e }));
                } else if tipo == "core" || tipo == "prepreg" {
                    let er = l.num("epsilon_r", 0.0);
                    camadas.push(Camada::isolante(l.s(1), e, if er == 0.0 { None } else { Some(er) }, l.val("material").unwrap_or("")));
                }
            }
        }
        let cobres: Vec<&String> = camadas.iter().filter(|c| c.tipo == "cobre").map(|c| &c.nome).collect();
        if cobres.len() != ordem.len() || cobres.iter().zip(ordem).any(|(a, b)| *a != b) {
            self.avisos.push(t!("A placa não tem o empilhamento configurado: foram adotados cobre de 35 µm (1 oz) e FR4."));
            let cu = 0.035;
            let iso = (total - cu * ordem.len() as f64).max(0.1) / (ordem.len() as f64 - 1.0).max(1.0);
            camadas = vec![];
            for (k, c) in ordem.iter().enumerate() {
                if k > 0 {
                    camadas.push(Camada::isolante(format!("isolante {k}"), iso, Some(4.5), "FR4"));
                }
                camadas.push(Camada::cobre(c.clone(), cu));
            }
        }
        (camadas, total)
    }

    #[allow(clippy::too_many_arguments)]
    fn desenho(g: &No, x0: f64, y0: f64, rot: f64, seri: &mut Seri, tinta: &mut Tinta, borda: &mut Vec<Vec<P>>, troca: &HashMap<&str, String>, gira: f64) {
        let c = g.val("layer").unwrap_or("");
        if !matches!(c, "F.SilkS" | "B.SilkS" | "Edge.Cuts") {
            return;
        }
        let lado = if c == "B.SilkS" { "base" } else { "topo" };
        let tipo = g.nome();
        if matches!(tipo, "gr_text" | "fp_text" | "property") {
            if c == "Edge.Cuts" || g.sim("hide") || g.um("effects").map_or(false, |e| e.sim("hide")) {
                return;
            }
            let mut texto = (if tipo == "gr_text" { g.s(1) } else { g.s(2) }).to_string();
            for (a, b) in troca {
                texto = texto.replace(a, b);
            }
            let Some(at) = g.um("at") else { return };
            let [x, y] = girar(at.f(1), -at.f(2), rot, x0, y0);
            let giro_do_texto = if at.tem(3) && at.itens()[3].texto().is_some() && at.s(3) != "unlocked" { at.f(3) } else { 0.0 };
            let (tr, esp) = escrever(&texto, x, y, giro_do_texto + gira, g);
            seri.extend(tr.into_iter().filter(|p| p.len() > 1).map(|p| (lado, esp.max(0.08), p)));
            return;
        }
        if !matches!(tipo.split_once('_').map(|x| x.1).unwrap_or(""), "line" | "arc" | "circle" | "rect" | "poly" | "curve") {
            return;
        }
        let (pts, fecha, w, cheio) = traco(g);
        if pts.len() < 2 {
            return;
        }
        let mut pts: Vec<P> = pts.into_iter().map(|p| girar(p[0], p[1], rot, x0, y0)).collect();
        if fecha {
            pts.push(pts[0]);
        }
        if c == "Edge.Cuts" {
            borda.push(pts);
        } else if cheio && pts.len() > 3 {
            pts.pop();
            tinta.push((lado, pts));
        } else if w > 0.0 {
            seri.push((lado, w.max(0.05), pts));
        }
    }

    /// Tudo o que um componente põe na placa. Não depende dos outros componentes: roda em paralelo. O nome final (quando a referência se repete) é dado depois, em `juntar`.
    fn peca(&self, f: &No, ordem: &[String]) -> Feita {
        let mut j = Feita::default();
        let (mut x0, mut y0, mut rot, mut gira) = (0.0, 0.0, 0.0, 0.0);
        if let Some(tr) = f.um("transform") {
            // KiCad 11: posição e giro em bloco próprio, e o giro dos textos passou a ser relativo ao componente
            gira = tr.num("rotate", 0.0);
            if let Some(d) = tr.um("translate") {
                x0 = d.f(1);
                y0 = -d.f(2);
            }
            rot = gira;
            if let Some(es) = tr.um("scale") {
                if (es.f(1) - 1.0).abs() > 1e-6 || (es.f(2) - 1.0).abs() > 1e-6 {
                    j.escala = true;
                }
            }
        } else if let Some(at) = f.um("at") {
            x0 = at.f(1);
            y0 = -at.f(2);
            rot = if at.tem(3) { at.f(3) } else { 0.0 };
        }
        let mut prop: HashMap<String, String> = HashMap::new();
        for p in f.todos("property") {
            if p.tem(2) && p.itens()[2].texto().is_some() {
                prop.insert(p.s(1).to_string(), p.s(2).to_string());
            }
        }
        for tx in f.todos("fp_text") {
            if matches!(tx.s(1), "reference" | "value") {
                let mut k = tx.s(1).to_string();
                k[..1].make_ascii_uppercase();
                prop.entry(k).or_insert_with(|| tx.s(2).to_string());
            }
        }
        let ref_ = prop.get("Reference").cloned().unwrap_or_default();
        let valor = prop.get("Value").cloned().unwrap_or_default();
        let enc = f.s(1).split_once(':').map(|x| x.1).unwrap_or(f.s(1)).to_string();
        let troca: HashMap<&str, String> = HashMap::from([("${REFERENCE}", ref_.clone()), ("${VALUE}", valor.clone()), ("%R", ref_.clone()), ("%V", valor.clone())]);
        let lado = if f.val("layer") == Some("B.Cu") { "base" } else { "topo" };
        for g in f.itens() {
            if g.lista().is_some() && (g.nome().starts_with("fp_") || g.nome() == "property") {
                Self::desenho(g, x0, y0, rot, &mut j.seri, &mut j.tinta, &mut j.borda, &troca, gira);
            }
        }
        let meus: Vec<&No> = f.todos("pad").collect();
        let com_cobre = meus.iter().any(|p| !Self::cobres_de(p, ordem).is_empty() && p.s(2) != "np_thru_hole");
        let mut peca = Peca { ref_: ref_.clone(), valor, encapsulamento: enc, x: x0, y: y0, rotacao: rot, lado, montada: true, ..Default::default() };
        for p in &meus {
            let Some(pat) = p.um("at") else { continue };
            let [px, py] = girar(pat.f(1), -pat.f(2), rot, x0, y0);
            let prot = if pat.tem(3) { pat.f(3) } else { 0.0 };
            let dr = p.um("drill");
            if let Some(dr) = dr {
                let ds: Vec<f64> = dr.resto().iter().filter_map(|x| x.texto()).filter(|x| *x != "oval").filter_map(|x| x.parse().ok()).collect();
                if !ds.is_empty() {
                    let tipo = if p.s(2) == "np_thru_hole" {
                        "NONPLATED"
                    } else if dr.palavra("oval") && ds.len() > 1 && (ds[0] - ds[1]).abs() > 0.01 {
                        "RASGO"
                    } else {
                        "PLATED"
                    };
                    j.furos.push(Furo { x: px, y: py, diametro: ds.iter().cloned().fold(f64::INFINITY, f64::min), tipo: tipo.into(), rede: self.rede(p) });
                }
            }
            let cam = if p.s(2) == "np_thru_hole" { vec![] } else { Self::cobres_de(p, ordem) };
            if cam.is_empty() {
                continue;
            }
            let n = self.rede(p);
            let (ox, oy) = dr.and_then(|d| d.um("offset")).map(|d| (d.f(1), -d.f(2))).unwrap_or((0.0, 0.0));
            for forma in Self::formas(p) {
                let pts: Vec<P> = forma.iter().map(|q| girar(q[0] + ox, q[1] + oy, prot, px, py)).collect();
                for c in &cam {
                    j.pads.push(Pad { camada: c.clone(), rede: n.clone(), x: px, y: py, contorno: pts.clone(), peca: String::new(), pino: p.s(1).to_string() });
                }
            }
            let pino = p.s(1);
            if !pino.is_empty() {
                peca.ligar(pino, &n);
                let funcao = p.val("pinfunction").unwrap_or("");
                let nome = funcao.strip_suffix(&format!("_{pino}")).unwrap_or(funcao);
                if !nome.is_empty() && nome != pino && nome != "~" {
                    peca.nomes_pinos.insert(pino.to_string(), nome.to_string());
                }
            }
        }
        let mut fab: Vec<P> = vec![];
        for g in f.itens() {
            if g.lista().is_some() && matches!(g.nome(), "fp_line" | "fp_rect" | "fp_circle" | "fp_poly" | "fp_arc") && g.val("layer").unwrap_or("").ends_with(".Fab") {
                fab.extend(traco(g).0);
            }
        }
        if let Some([a, b, c, d]) = geo::limites_de_pontos(fab.iter()) {
            peca.contorno = [[a, b], [c, b], [c, d], [a, d]].iter().map(|p| girar(p[0], p[1], rot, x0, y0)).collect();
        }
        peca.descricao = prop.get("Description").cloned().unwrap_or_else(|| f.val("descr").unwrap_or("").to_string());
        peca.montada = !f.um("attr").map_or(false, |a| a.palavra("dnp"));
        peca.modelos = Self::modelos(f);
        j.com_cobre = com_cobre;
        j.peca = Some(peca);
        j
    }

    /// Põe o componente na placa, na ordem do arquivo. Referência repetida com cobre ganha um número: R1, R1#2...
    fn juntar(&mut self, mut f: Feita, j: &mut Juntado) {
        let Some(mut peca) = f.peca.take() else { return };
        let ref_ = std::mem::take(&mut peca.ref_);
        if f.escala {
            self.avisos.push(t!("Há componente com escala alterada na placa: as medidas dele aparecem no tamanho original."));
        }
        let mut chave = ref_.clone();
        if j.refs.contains_key(&ref_) && f.com_cobre {
            let mut k = 2;
            while j.refs.contains_key(&format!("{ref_}#{k}")) {
                k += 1;
            }
            chave = format!("{ref_}#{k}");
        }
        for p in &mut f.pads {
            p.peca = chave.clone();
        }
        j.pads.append(&mut f.pads);
        j.furos.append(&mut f.furos);
        j.seri.append(&mut f.seri);
        j.tinta.append(&mut f.tinta);
        j.borda.append(&mut f.borda);
        if !f.com_cobre && (j.refs.contains_key(&ref_) || ref_.is_empty()) {
            return;
        }
        peca.ref_ = chave.clone();
        // referência repetida sem cobre: fica o componente que chegou por último, como no mapa da versão anterior
        if let Some(&i) = j.refs.get(&chave) {
            j.pecas[i] = peca;
        } else {
            j.refs.insert(chave, j.pecas.len());
            j.pecas.push(peca);
        }
    }

    fn modelos(f: &No) -> Vec<Modelo3d> {
        let tres = |m: &No, nome: &str, padrao: f64| -> [f64; 3] {
            match m.um(nome).and_then(|x| x.um("xyz")) {
                Some(x) if x.tem(3) => [x.f(1), x.f(2), x.f(3)],
                _ => [padrao; 3],
            }
        };
        let mut saida = vec![];
        for m in f.todos("model") {
            if m.sim("hide") {
                continue;
            }
            // no KiCad 5 o deslocamento vinha em polegadas, com o nome "at"
            let d = if m.um("offset").is_some() || m.um("at").is_none() { tres(m, "offset", 0.0) } else { tres(m, "at", 0.0).map(|v| 25.4 * v) };
            saida.push(Modelo3d { arquivo: m.s(1).to_string(), deslocamento: d, escala: tres(m, "scale", 1.0), giro: tres(m, "rotate", 0.0) });
        }
        saida
    }

    /// Contornos do pad na posição zero, sem rotação.
    fn formas(p: &No) -> Vec<Vec<P>> {
        let t = p.s(3);
        let (w, h) = p.um("size").map(|s| (s.f(1), s.f(2))).unwrap_or((0.0, 0.0));
        match t {
            "circle" => vec![circulo(w, 20)],
            "oval" => vec![ret_redondo(w, h, w.min(h) / 2.0, 6)],
            "roundrect" => {
                let k = p.num("chamfer_ratio", 0.0) * w.min(h);
                if let (Some(ch), true) = (p.um("chamfer"), k > 0.0) {
                    let (a, b) = (w / 2.0, h / 2.0);
                    let mut pts = vec![];
                    for (nome, q, canto) in [
                        ("bottom_right", [[a - k, -b], [a, -b + k]], [a, -b]),
                        ("top_right", [[a, b - k], [a - k, b]], [a, b]),
                        ("top_left", [[-a + k, b], [-a, b - k]], [-a, b]),
                        ("bottom_left", [[-a, -b + k], [-a + k, -b]], [-a, -b]),
                    ] {
                        if ch.palavra(nome) { pts.extend(q) } else { pts.push(canto) }
                    }
                    return vec![pts];
                }
                vec![ret_redondo(w, h, p.num("roundrect_rratio", 0.25) * w.min(h), 4)]
            }
            "trapezoid" => {
                let (dh, dw) = p.um("rect_delta").map(|d| (d.f(1) / 2.0, d.f(2) / 2.0)).unwrap_or((0.0, 0.0));
                let (a, b) = (w / 2.0, h / 2.0);
                vec![vec![[-a - dw, -b - dh], [a + dw, -b + dh], [a - dw, b - dh], [-a + dw, b + dh]]]
            }
            "custom" => {
                let an = p.um("options").and_then(|o| o.val("anchor")).unwrap_or("circle");
                let mut saida = vec![if an == "rect" { ret_redondo(w, h, 0.0, 4) } else { circulo(w, 16) }];
                if let Some(pr) = p.um("primitives") {
                    for g in pr.resto() {
                        if g.lista().is_none() {
                            continue;
                        }
                        let (pts, _, lw, cheio) = traco(g);
                        if pts.len() >= 3 && (cheio || g.nome() == "gr_poly") {
                            saida.push(pts);
                        } else if pts.len() >= 2 && lw > 0.0 {
                            if let Some(fora) = geo::traco(&pts, lw).into_iter().next().and_then(|s| s.into_iter().next()) {
                                saida.push(fora);
                            }
                        }
                    }
                }
                saida
            }
            _ => vec![ret_redondo(w, h, 0.0, 4)],
        }
    }
}

/// Emenda as linhas de Edge.Cuts em laços. O maior é a placa; os de dentro são recortes.
pub fn contorno(borda: &[Vec<P>], trilhas: &[Trilha], pads: &[Pad], avisos: &mut Vec<String>) -> (Vec<P>, Vec<Vec<P>>) {
    let perto = |a: P, b: P| (a[0] - b[0]).hypot(a[1] - b[1]) < 0.03;
    let (mut lacos, mut abertas): (Vec<Vec<P>>, Vec<Vec<P>>) = (vec![], vec![]);
    for p in borda {
        if p.len() > 3 && perto(p[0], p[p.len() - 1]) { lacos.push(p.clone()) } else { abertas.push(p.clone()) }
    }
    while let Some(mut c) = abertas.pop() {
        let mut achou = true;
        while achou && !perto(c[0], c[c.len() - 1]) {
            achou = false;
            let fim = c[c.len() - 1];
            if let Some(i) = abertas.iter().position(|p| perto(p[0], fim) || perto(p[p.len() - 1], fim)) {
                let mut p = abertas.remove(i);
                if !perto(p[0], fim) {
                    p.reverse();
                }
                c.extend(p.into_iter().skip(1));
                achou = true;
            }
        }
        if c.len() > 3 && perto(c[0], c[c.len() - 1]) {
            lacos.push(c);
        }
    }
    // cada laço vira área; um laço que se cruza pode render mais de um polígono, e aí vale o maior pedaço
    let mut areas: Vec<geo::Poligono> = lacos.iter().filter_map(|l| {
        geo::de_contorno(l, &[]).into_iter().max_by(|a, b| geo::area_do_poligono(a).partial_cmp(&geo::area_do_poligono(b)).unwrap())
    }).filter(|a| geo::area_do_poligono(a) > 0.01).collect();
    areas.sort_by(|a, b| geo::area_do_poligono(b).partial_cmp(&geo::area_do_poligono(a)).unwrap());
    if !areas.is_empty() {
        let fora = areas.remove(0);
        let recortes = areas.into_iter().filter(|a| geo::ponto_dentro(a).map_or(false, |p| geo::dentro_do_poligono(p, &fora))).map(|a| a.into_iter().next().unwrap()).collect();
        return (fora.into_iter().next().unwrap(), recortes);
    }
    avisos.push(t!("O contorno da placa (Edge.Cuts) não é fechado: foi adotado um retângulo em torno do cobre."));
    let xs: Vec<f64> = trilhas.iter().map(|t| t.x1).chain(pads.iter().map(|p| p.x)).collect();
    let ys: Vec<f64> = trilhas.iter().map(|t| t.y1).chain(pads.iter().map(|p| p.y)).collect();
    if xs.is_empty() {
        return (vec![], vec![]);
    }
    let m = |v: &[f64], f: fn(f64, f64) -> f64, i: f64| v.iter().cloned().fold(i, f);
    let (a, b, c, d) = (m(&xs, f64::min, f64::INFINITY) - 2.0, m(&ys, f64::min, f64::INFINITY) - 2.0, m(&xs, f64::max, f64::NEG_INFINITY) + 2.0, m(&ys, f64::max, f64::NEG_INFINITY) + 2.0);
    (vec![[a, b], [c, b], [c, d], [a, d]], vec![])
}
