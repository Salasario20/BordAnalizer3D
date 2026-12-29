//! Esquema do Altium (.SchDoc e .PrjPcb), no mesmo desenho do KiCad. Só leitura.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::OnceLock;

use regex::Regex;
use serde_json::{json, Value};

use super::{bandeira, circulo, linha, nome_de, normal, orientar, paragrafo, sobre, texto, Esquema, Folha, No, Pino, Prim, FINA, MAX_FOLHAS};
use crate::erro::Res;
use crate::geo::P;
use crate::leitores::altium::{eh_ole, f as num, props, Fita, Gavetas, Props};
use crate::modelo::Placa;
use crate::erro;

/// a unidade do esquema é 10 mil
const K: f64 = 0.254;
const PAPEL: [(f64, f64); 18] = [(1150.0, 760.0), (1550.0, 1110.0), (2230.0, 1570.0), (3150.0, 2230.0), (4460.0, 3150.0), (950.0, 750.0), (1500.0, 950.0), (2000.0, 1500.0), (3200.0, 2000.0), (4200.0, 3200.0), (1100.0, 850.0), (1400.0, 850.0), (1700.0, 1100.0),
    (990.0, 790.0), (1540.0, 990.0), (2060.0, 1560.0), (3260.0, 2060.0), (4280.0, 3280.0)];
/// orientação 0 a 3, com Y para baixo
const DIR: [(f64, f64); 4] = [(1.0, 0.0), (0.0, -1.0), (-1.0, 0.0), (0.0, 1.0)];

/// (placas, esquemas) do .PrjPcb: as placas só com o nome, em minúsculas; os esquemas com o caminho.
pub fn do_projeto(prj: &str) -> (Vec<String>, Vec<String>) {
    static R: OnceLock<Regex> = OnceLock::new();
    let r = R.get_or_init(|| Regex::new(r"(?m)^DocumentPath=(.+?)\s*$").unwrap());
    let Ok(b) = std::fs::read(prj) else { return (vec![], vec![]) };
    let t = String::from_utf8_lossy(&b[..b.len().min(8_000_000)]).into_owned();
    let docs: Vec<String> = r.captures_iter(&t).map(|m| m[1].trim().replace('\\', std::path::MAIN_SEPARATOR_STR)).collect();
    let pasta = Path::new(prj).parent().unwrap_or(Path::new(""));
    let mut sch: Vec<String> = vec![];
    for d in docs.iter().filter(|d| d.to_lowercase().ends_with(".schdoc")) {
        let c = normal(&pasta.join(d));
        let s = c.to_string_lossy().into_owned();
        if c.is_file() && !sch.contains(&s) {
            sch.push(s);
        }
    }
    (docs.iter().filter(|d| d.to_lowercase().ends_with("pcbdoc")).map(|d| nome_de(d).to_lowercase()).collect(), sch)
}

fn inteiro(p: &Props, k: &str, padrao: f64) -> i64 {
    num(p.get(k), padrao) as i64
}

fn txt<'a>(p: &'a Props, k: &str) -> &'a str {
    p.get(k).map(|s| s.as_str()).unwrap_or("")
}

fn cor(p: &Props, k: &str, padrao: Value) -> Value {
    let v = inteiro(p, k, 0.0);
    if v != 0 { json!(format!("#{:02x}{:02x}{:02x}", v & 255, v >> 8 & 255, v >> 16 & 255)) } else { padrao }
}

/// R\E\S\E\T\ no Altium é o nome com barra em cima.
fn barra(t: &str) -> String {
    static R: OnceLock<Regex> = OnceLock::new();
    if !t.contains('\\') {
        return t.to_string();
    }
    let r = R.get_or_init(|| Regex::new(r"(?s:[^\\]\\)+").unwrap());
    r.replace_all(t, |m: &regex::Captures| format!("~{{{}}}", m[0].replace('\\', ""))).into_owned()
}

fn sem_barra(t: &str) -> String {
    t.replace('\\', "")
}

fn registros(caminho: &str) -> Res<Vec<Props>> {
    let nome = nome_de(caminho);
    if !eh_ole(caminho) {
        return Err(erro!("O esquema {0} está no formato antigo de texto (ASCII). No Altium, use File > Save As e escolha o formato binário.", nome));
    }
    let mut o = Gavetas::abrir(caminho).ok_or_else(|| erro!("Não foi possível abrir {0} ({1}).", nome, crate::t!("arquivo corrompido")))?;
    let b = o.ler("FileHeader");
    let mut fita = Fita::nova(&b);
    let mut r: Vec<Props> = vec![];
    while fita.resta() >= 4 {
        let n = fita.u32()?;
        let (tipo, n) = (n >> 24, (n & 0xFF_FFFF) as usize);
        if n > fita.resta() {
            return Err(erro!("O arquivo do Altium está truncado."));
        }
        r.push(if tipo == 0 { props(&b[fita.i..fita.i + n]) } else { Props::from([("RECORD".to_string(), format!("b{tipo}"))]) });
        fita.pula(n);
    }
    let arq = Path::new(&nome).file_stem().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
    for x in r.iter_mut() {
        x.insert("_arq".into(), arq.clone());
    }
    Ok(r.into_iter().skip(1).collect())
}

pub fn ler_altium(caminho: &str, placa: Option<&Placa>) -> Res<Esquema> {
    let arqs = if caminho.to_lowercase().ends_with(".prjpcb") {
        let a = do_projeto(caminho).1;
        if a.is_empty() {
            return Err(erro!("O projeto {0} não tem esquema, ou os arquivos dele não estão na pasta.", nome_de(caminho)));
        }
        a
    } else {
        vec![caminho.to_string()]
    };
    let mut e = Esquema::novo(std::iter::once(caminho.to_string()).chain(arqs.iter().filter(|a| a.as_str() != caminho).cloned()).collect());
    // um mesmo desenho pode valer para vários canais: cada caminho de folhas da placa vira uma folha
    let mut da_placa: HashMap<String, Vec<(String, String, String)>> = HashMap::new();
    for p in placa.map(|p| p.pecas.iter()).into_iter().flatten() {
        let (cod, onde) = p.origem.split_once('|').unwrap_or((&p.origem, ""));
        if !cod.is_empty() {
            let (pre, ult) = cod.rsplit_once('\\').unwrap_or(("", cod));
            da_placa.entry(ult.to_uppercase()).or_default().push((pre.to_string(), onde.to_string(), p.ref_.clone()));
        }
    }
    let mut lidos: Vec<(String, Vec<Props>)> = vec![];
    for a in &arqs {
        lidos.push((a.clone(), registros(a)?));
    }
    // a folha que chama as outras vem primeiro
    lidos.sort_by_key(|x| !x.1.iter().any(|r| txt(r, "RECORD") == "15"));
    for (a, regs) in &lidos {
        let mut ids: Vec<String> = regs.iter().filter(|r| txt(r, "RECORD") == "1").map(|r| txt(r, "UNIQUEID").to_uppercase()).collect::<HashSet<_>>().into_iter().filter(|i| da_placa.contains_key(i)).collect();
        ids.sort();
        let mut canais: Vec<((String, String), HashMap<String, String>)> = vec![];
        for i in &ids {
            for (pre, onde, ref_) in &da_placa[i] {
                let chave = (pre.clone(), onde.clone());
                let k = match canais.iter().position(|c| c.0 == chave) {
                    Some(k) => k,
                    None => {
                        canais.push((chave, HashMap::new()));
                        canais.len() - 1
                    }
                };
                canais[k].1.insert(i.clone(), ref_.clone());
            }
        }
        let base = Path::new(a).file_stem().map(|x| x.to_string_lossy().into_owned()).unwrap_or_default();
        if canais.len() > 1 {
            // sobra de componente trocado à mão não é canal
            let m = canais.iter().map(|c| c.1.len()).max().unwrap_or(0) as f64;
            canais.retain(|c| c.1.len() as f64 >= (m * 0.25).max(1.0));
        }
        let varios = canais.len() > 1;
        canais.sort_by(|x, y| x.0 .1.cmp(&y.0 .1));
        if canais.is_empty() {
            canais.push(((String::new(), String::new()), HashMap::new()));
        }
        for ((_, onde), refs) in &canais {
            if e.folhas.len() < MAX_FOLHAS {
                let nome = if !onde.is_empty() && varios { onde.replace('\\', " / ") } else { base.clone() };
                let i = e.folhas.len();
                let folha = FolhaAltium::nova(&mut e, regs, &nome, refs, i).montar();
                e.folhas.push(folha);
            }
        }
    }
    // clicar no bloco de uma folha abre o desenho dela
    let (mut nomes, mut vezes): (HashMap<String, usize>, HashMap<String, usize>) = (HashMap::new(), HashMap::new());
    for (i, f) in e.folhas.iter().enumerate() {
        nomes.entry(f.arquivo.clone()).or_insert(i);
        *vezes.entry(f.arquivo.clone()).or_default() += 1;
    }
    let Esquema { folhas, u, .. } = &mut e;
    for f in folhas.iter_mut() {
        for (no, arq, n) in &f.entradas {
            // com vários canais não dá para saber de qual é a entrada
            if vezes.get(arq) == Some(&1) {
                let porta = u.id(&No::Porta(nomes[arq], n.clone()));
                u.junta_ids(*no, porta);
            }
        }
        f.filhas = f.blocos.iter().filter_map(|(arq, c)| nomes.get(arq).map(|i| (*i, *c))).collect();
    }
    Ok(e)
}

/// O componente a que um registro pertence.
struct Dono<'a> {
    peca: usize,
    r: &'a Props,
    textos: Vec<Prim>,
}

struct FolhaAltium<'a> {
    e: &'a mut Esquema,
    regs: &'a [Props],
    refs: &'a HashMap<String, String>,
    i: usize,
    h: f64,
    fontes: HashMap<i64, (f64, bool)>,
    f: Folha,
    trechos: Vec<(P, P)>,
    /// parâmetros de cada dono, pelo índice (None: registro sem dono declarado)
    param: HashMap<Option<&'a str>, HashMap<String, &'a str>>,
}

impl<'a> FolhaAltium<'a> {
    fn nova(e: &'a mut Esquema, regs: &'a [Props], nome: &str, refs: &'a HashMap<String, String>, i: usize) -> Self {
        let vazio = Props::new();
        let s = regs.iter().find(|r| txt(r, "RECORD") == "31").unwrap_or(&vazio);
        let n = inteiro(s, "SHEETSTYLE", 0.0);
        let (mut w, mut h) = if txt(s, "USECUSTOMSHEET") == "T" { (num(s.get("CUSTOMX"), 1500.0), num(s.get("CUSTOMY"), 950.0)) } else { usize::try_from(n).ok().and_then(|n| PAPEL.get(n)).copied().unwrap_or(PAPEL[0]) };
        if txt(s, "WORKSPACEORIENTATION") == "1" {
            (w, h) = (h, w);
        }
        let fontes = (1..=inteiro(s, "FONTIDCOUNT", 0.0)).map(|k| (k, (num(s.get(&format!("SIZE{k}")), 10.0), txt(s, &format!("BOLD{k}")) == "T"))).collect();
        let mut f = Folha::nova(nome, Some([0.0, 0.0, w * K, h * K]));
        f.arquivo = regs.first().map(|r| txt(r, "_arq").to_string()).unwrap_or_default();
        FolhaAltium { e, regs, refs, i, h, fontes, f, trechos: vec![], param: HashMap::new() }
    }

    fn xy2(&self, r: &Props, a: &str, b: &str) -> P {
        let v = |k: &str| num(r.get(k), 0.0) + num(r.get(&format!("{k}_FRAC")), 0.0) / 100000.0;
        [v(a) * K, (self.h - v(b)) * K]
    }
    fn xy(&self, r: &Props) -> P {
        self.xy2(r, "LOCATION.X", "LOCATION.Y")
    }
    fn canto(&self, r: &Props) -> P {
        self.xy2(r, "CORNER.X", "CORNER.Y")
    }
    fn pontos(&self, r: &Props) -> Vec<P> {
        (1..=inteiro(r, "LOCATIONCOUNT", 0.0)).map(|k| self.xy2(r, &format!("X{k}"), &format!("Y{k}"))).collect()
    }
    fn letra(&self, r: &Props) -> (f64, i32) {
        let (t, b) = self.fontes.get(&inteiro(r, "FONTID", 1.0)).copied().unwrap_or((10.0, false));
        (t * K * 0.62, b as i32)
    }
    fn no(&self, p: P) -> No {
        No::Ponto(self.i, (p[0] * 100.0).round_ties_even() as i64, (p[1] * 100.0).round_ties_even() as i64)
    }
    fn id(&mut self, p: P) -> u32 {
        let n = self.no(p);
        self.e.u.id(&n)
    }
    /// Liga o ponto aos fios que passam por ele.
    fn junta(&mut self, p: P) {
        let no = self.no(p);
        for k in 0..self.trechos.len() {
            let (a, b) = self.trechos[k];
            if sobre(p[0], p[1], a, b) {
                let outro = self.no(a);
                self.e.u.junta(&no, &outro);
            }
        }
    }

    fn montar(mut self) -> Folha {
        let regs = self.regs;
        let [_, _, w, h] = self.f.caixa.unwrap();
        self.f.livres.push(linha("moldura", 0.15, &[[2.5, 2.5], [w - 2.5, 2.5], [w - 2.5, h - 2.5], [2.5, h - 2.5]], true, 0));
        for r in regs {
            if matches!(txt(r, "RECORD"), "41" | "34") && r.contains_key("NAME") {
                self.param.entry(r.get("OWNERINDEX").map(|s| s.as_str())).or_default().insert(txt(r, "NAME").to_lowercase(), txt(r, "TEXT"));
            }
        }
        // o nome que cada componente mostra: o primeiro registro 34 que é dele
        let mut nome_do_dono: HashMap<&str, &str> = HashMap::new();
        for r in regs.iter().filter(|r| txt(r, "RECORD") == "34") {
            if let Some(d) = r.get("OWNERINDEX") {
                nome_do_dono.entry(d.as_str()).or_insert(txt(r, "TEXT"));
            }
        }
        let componentes: Vec<(usize, &Props)> = regs.iter().enumerate().filter(|(_, r)| txt(r, "RECORD") == "1").collect();
        let desig = |k: usize| nome_do_dono.get(k.to_string().as_str()).copied().unwrap_or("");
        // as outras partes de um CI dividido têm código próprio: valem pelo nome
        let por_nome: HashMap<&str, &String> = componentes.iter().filter_map(|(k, r)| self.refs.get(&txt(r, "UNIQUEID").to_uppercase()).map(|x| (desig(*k), x))).collect();
        let mut donos: HashMap<String, Dono> = HashMap::new();
        for (k, r) in &componentes {
            let ref_ = [self.refs.get(&txt(r, "UNIQUEID").to_uppercase()).map(|s| s.as_str()), por_nome.get(desig(*k)).map(|s| s.as_str())].into_iter().flatten().find(|s| !s.is_empty()).unwrap_or(desig(*k)).to_string();
            let chave = k.to_string();
            let vazio = HashMap::new();
            let q = self.param.get(&Some(chave.as_str())).unwrap_or(&vazio);
            let val = q.get("comment").copied().unwrap_or("");
            let valor = if let Some(campo) = val.strip_prefix('=') { q.get(campo.to_lowercase().as_str()).copied().unwrap_or("") } else if !val.is_empty() { val } else { txt(r, "LIBREFERENCE") };
            let peca = self.f.peca(ref_, valor);
            donos.insert(chave, Dono { peca, r, textos: vec![] });
        }
        let fios: Vec<Vec<P>> = regs.iter().filter(|r| txt(r, "RECORD") == "27").map(|r| self.pontos(r)).collect();
        self.trechos = fios.iter().flat_map(|p| p.windows(2).map(|ab| (ab[0], ab[1]))).collect();
        for p in &fios {
            for q in p.iter().skip(1) {
                let (a, b) = (self.no(p[0]), self.no(*q));
                self.e.u.junta(&a, &b);
            }
        }
        for p in fios.iter().filter(|p| p.len() > 1) {
            self.junta(p[0]);
            self.junta(p[p.len() - 1]);
        }
        for (k, r) in regs.iter().enumerate() {
            self.um(r, k, &mut donos);
        }
        for d in donos.into_values() {
            let prims = &mut self.f.pecas[d.peca].prims;
            prims.sort_by_key(|z| if cheio_de(z) { 0 } else { 1 });
            prims.extend(d.textos);
        }
        self.f
    }

    fn um(&mut self, r: &'a Props, k: usize, donos: &mut HashMap<String, Dono<'a>>) {
        let t = txt(r, "RECORD");
        let chave_dono = r.get("OWNERINDEX").map(|s| s.as_str()).filter(|d| donos.contains_key(*d));
        if let Some(d) = chave_dono.map(|c| &donos[c]) {
            let parte = inteiro(r, "OWNERPARTID", -1.0);
            if (parte > 0 && parte != inteiro(d.r, "CURRENTPARTID", 1.0)) || inteiro(r, "OWNERPARTDISPLAYMODE", 0.0) != inteiro(d.r, "DISPLAYMODE", 0.0) {
                return;
            }
        }
        let tem_dono = chave_dono.is_some();
        let esp = [0.1, 0.254, 0.76, 1.27][inteiro(r, "LINEWIDTH", 0.0).clamp(0, 3) as usize];
        let mut c = cor(r, "COLOR", json!(if tem_dono { "corpo" } else { "nota" }));
        if tem_dono && c == "#800000" {
            c = json!("corpo");
        }
        let mut cheio = if txt(r, "ISSOLID") == "T" && txt(r, "TRANSPARENT") != "T" { cor(r, "AREACOLOR", json!(0)) } else { json!(0) };
        if cheio == "#ffffb0" {
            cheio = json!("miolo");
        }
        let tem_cheio = cheio != json!(0);
        // onde o desenho e as letras deste registro entram
        let mut sai: Vec<Prim> = vec![];
        let mut letras: Vec<Prim> = vec![];
        match t {
            "2" => {
                if let Some(d) = chave_dono {
                    let dono = donos.get_mut(d).unwrap();
                    self.pino(r, dono);
                }
            }
            "6" | "7" | "5" => {
                let mut p = self.pontos(r);
                if t == "5" && p.len() == 4 {
                    p = (0..17).map(|q| {
                        let u = q as f64 / 16.0;
                        let v = |i: usize| (1.0 - u).powi(3) * p[0][i] + 3.0 * u * (1.0 - u).powi(2) * p[1][i] + 3.0 * u * u * (1.0 - u) * p[2][i] + u.powi(3) * p[3][i];
                        [v(0), v(1)]
                    }).collect();
                }
                if p.len() > 1 {
                    sai.push(linha(c, esp, &p, t == "7", if t == "7" { cheio } else { json!(0) }));
                }
            }
            "13" => sai.push(linha(c, esp, &[self.xy(r), self.canto(r)], false, 0)),
            "10" | "14" | "28" | "209" => {
                let (a, b) = (self.xy(r), self.canto(r));
                if matches!(t, "10" | "14") || txt(r, "SHOWBORDER") == "T" || tem_cheio {
                    sai.push(linha(c, esp, &[a, [b[0], a[1]], b, [a[0], b[1]]], true, cheio));
                }
                if matches!(t, "28" | "209") && !txt(r, "TEXT").is_empty() {
                    let (tam, forte) = self.letra(r);
                    let (x0, y0) = (a[0].min(b[0]), a[1].min(b[1]));
                    let al = match txt(r, "ALIGNMENT") { "2" => 0, "3" => 1, _ => -1 };
                    let x = match al { -1 => x0 + 1.0, 0 => (a[0] + b[0]) / 2.0, _ => a[0].max(b[0]) - 1.0 };
                    letras.extend(paragrafo(cor(r, "TEXTCOLOR", json!("nota")), x, y0 + tam, 0, tam, al, -1, &txt(r, "TEXT").replace("~1", "\n"), forte));
                }
            }
            "8" | "11" | "12" => {
                let [x, y] = self.xy(r);
                let raio = |k: &str| (num(r.get(k), 0.0) + num(r.get(&format!("{k}_FRAC")), 0.0) / 100000.0) * K;
                let a = raio("RADIUS");
                let b = if r.contains_key("SECONDARYRADIUS") || r.contains_key("SECONDARYRADIUS_FRAC") { raio("SECONDARYRADIUS") } else { a };
                let (i, g) = if t == "8" { (0.0, 360.0) } else { (num(r.get("STARTANGLE"), 0.0), num(r.get("ENDANGLE"), 360.0)) };
                let mut v = (g - i).rem_euclid(360.0);
                if v == 0.0 {
                    v = 360.0;
                }
                let miolo = if t == "8" { cheio } else { json!(0) };
                if v == 360.0 && (a - b).abs() < 0.01 {
                    sai.push(circulo(c, esp, x, y, a, miolo));
                } else {
                    let n = ((v / 10.0) as usize).max(4);
                    let pts: Vec<P> = (0..=n).map(|q| {
                        let ang = (i + v * q as f64 / n as f64).to_radians();
                        [x + a * ang.cos(), y - b * ang.sin()]
                    }).collect();
                    sai.push(linha(c, esp, &pts, v == 360.0, miolo));
                }
            }
            "4" | "34" | "41" | "32" | "33" => {
                let dono = chave_dono.map(|d| &donos[d]);
                letras.extend(self.escrito(r, t, dono));
            }
            "27" => {
                let p = self.pontos(r);
                if p.len() > 1 {
                    let no = self.id(p[0]);
                    self.f.fio(Some(no), vec![linha(cor(r, "COLOR", json!("fio")), 0.2, &p, false, 0)]);
                }
            }
            "26" => {
                let p = self.pontos(r);
                if p.len() > 1 {
                    self.f.fio(None, vec![linha(cor(r, "COLOR", json!("barramento")), 0.5, &p, false, 0)]);
                }
            }
            "37" => {
                let (a, b) = (self.xy(r), self.canto(r));
                let (na, nb) = (self.no(a), self.no(b));
                self.e.u.junta(&na, &nb);
                self.junta(a);
                self.junta(b);
                let no = self.id(a);
                self.f.fio(Some(no), vec![linha(cor(r, "COLOR", json!("fio")), 0.2, &[a, b], false, 0)]);
            }
            "29" => {
                let p = self.xy(r);
                self.junta(p);
                let no = self.id(p);
                self.f.fio(Some(no), vec![circulo("fio", 0.0, p[0], p[1], 0.45, "fio")]);
            }
            "22" => {
                let [x, y] = self.xy(r);
                self.f.livres.push(linha("nc", 0.2, &[[x - 0.8, y - 0.8], [x + 0.8, y + 0.8]], false, 0));
                self.f.livres.push(linha("nc", 0.2, &[[x - 0.8, y + 0.8], [x + 0.8, y - 0.8]], false, 0));
            }
            "25" => {
                let p = self.xy(r);
                let n = txt(r, "TEXT");
                self.junta(p);
                self.batizar(p, Some(No::Local(self.i, sem_barra(n))), n, 2);
                let (tam, forte) = self.letra(r);
                let o = inteiro(r, "ORIENTATION", 0.0).rem_euclid(4);
                let no = self.id(p);
                self.f.fio(Some(no), vec![texto("rotulo", p[0], p[1], if o % 2 == 1 { 90 } else { 0 }, tam, if o >= 2 { 1 } else { -1 }, 1, &barra(n), forte)]);
            }
            "17" => self.energia(r),
            "18" => self.porta(r),
            "15" => {
                let [x, y] = self.xy(r);
                let (w, h) = (num(r.get("XSIZE"), 0.0) * K, num(r.get("YSIZE"), 0.0) * K);
                self.f.livres.push(linha(cor(r, "COLOR", json!("folha")), 0.2, &[[x, y], [x + w, y], [x + w, y + h], [x, y + h]], true, "folha_miolo"));
                let arq = self.arquivo_do_bloco(&k.to_string());
                if !arq.is_empty() {
                    self.f.blocos.push((arq, [x, y, x + w, y + h]));
                }
            }
            "16" => {
                let Some(q) = usize::try_from(inteiro(r, "OWNERINDEX", 0.0)).ok().and_then(|i| self.regs.get(i)) else { return };
                if txt(q, "RECORD") == "15" {
                    let [x, y] = self.xy(q);
                    let (w, h, d, lado) = (num(q.get("XSIZE"), 0.0) * K, num(q.get("YSIZE"), 0.0) * K, num(r.get("DISTANCEFROMTOP"), 0.0) * 10.0 * K, inteiro(r, "SIDE", 0.0));
                    let Some(p) = usize::try_from(lado).ok().and_then(|l| [[x, y + d], [x + w, y + d], [x + d, y], [x + d, y + h]].get(l).copied()) else { return };
                    self.junta(p);
                    self.batizar(p, None, txt(r, "NAME"), 1);
                    let arq = r.get("OWNERINDEX").map(|d| self.arquivo_do_bloco(d)).unwrap_or_default();
                    let no = self.id(p);
                    self.f.entradas.push((no, arq, sem_barra(txt(r, "NAME"))));
                    let tam = self.letra(r).0;
                    self.f.fio(Some(no), vec![bandeira("folha_pino", p[0], p[1], [0, 2, 3, 1][lado as usize], tam, "h:input", &barra(txt(r, "NAME")))]);
                }
            }
            _ => {}
        }
        match chave_dono {
            Some(d) => {
                let dono = donos.get_mut(d).unwrap();
                self.f.pecas[dono.peca].prims.extend(sai);
                dono.textos.extend(letras);
            }
            None => {
                self.f.livres.extend(sai);
                self.f.livres.extend(letras);
            }
        }
    }

    /// Nome do arquivo que um bloco de folha chama, sem extensão, em minúsculas.
    fn arquivo_do_bloco(&self, dono: &str) -> String {
        let arq = self.regs.iter().find(|q| txt(q, "RECORD") == "33" && q.get("OWNERINDEX").map(|s| s.as_str()) == Some(dono)).map_or("", |q| txt(q, "TEXT"));
        Path::new(&arq.replace('\\', "/")).file_stem().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default()
    }

    fn batizar(&mut self, p: P, grupo: Option<No>, n: &str, forca: i32) {
        let no = self.no(p);
        if let (Some(g), false) = (grupo, n.is_empty()) {
            self.e.u.junta(&no, &g);
        }
        self.e.rotulo(&no, &sem_barra(n), forca);
    }

    fn pino(&mut self, r: &Props, dono: &mut Dono) {
        let [x, y] = self.xy(r);
        let g = inteiro(r, "PINCONGLOMERATE", 0.0);
        let (dx, dy) = DIR[(g & 3) as usize];
        let c = (num(r.get("PINLENGTH"), 0.0) + num(r.get("PINLENGTH_FRAC"), 0.0) / 100000.0) * K;
        // a: ponta que recebe o fio; b: encosta no corpo
        let (a, b) = ([x + dx * c, y + dy * c], [x, y]);
        let n = txt(r, "DESIGNATOR");
        self.junta(a);
        let no = self.id(a);
        let peca = &mut self.f.pecas[dono.peca];
        peca.pinos.push(Pino { x: a[0], y: a[1], nums: vec![n.to_string()], no: Some(no), xc: b[0], yc: b[1] });
        let nome = txt(r, "NAME");
        if !nome.is_empty() && !n.is_empty() {
            peca.nomear(n, sem_barra(nome));
        }
        if g & 4 != 0 {
            return;
        }
        peca.prims.push(linha("pino", FINA, &[a, b], false, 0));
        if txt(r, "SYMBOL_OUTEREDGE") == "1" {
            peca.prims.push(circulo("corpo", FINA, x + dx * 0.6, y + dy * 0.6, 0.6, "papel"));
        }
        let (rot, h) = if dy != 0.0 { (90, if dy < 0.0 { 1 } else { -1 }) } else { (0, if dx > 0.0 { 1 } else { -1 }) };
        if g & 8 != 0 && !nome.is_empty() {
            dono.textos.push(texto("nome_pino", x - dx * 1.2, y - dy * 1.2, rot, 1.55, h, 0, &barra(nome), 0));
        }
        if g & 16 != 0 && !n.is_empty() {
            let (tx, ty) = if dy != 0.0 { (x + dx * c / 2.0 - 0.3, y + dy * c / 2.0) } else { (x + dx * c / 2.0, y - 0.3) };
            dono.textos.push(texto("num_pino", tx, ty, rot, 1.4, 0, 1, n, 0));
        }
    }

    fn escrito(&self, r: &Props, t: &str, dono: Option<&Dono>) -> Vec<Prim> {
        let mut s = txt(r, "TEXT").to_string();
        if txt(r, "ISHIDDEN") == "T" || s.is_empty() || s == "*" || (!r.contains_key("LOCATION.X") && t == "41") {
            return vec![];
        }
        if let Some(campo) = s.strip_prefix('=') {
            s = self.param.get(&r.get("OWNERINDEX").map(|x| x.as_str())).and_then(|q| q.get(campo.trim().to_lowercase().as_str())).copied().unwrap_or("").to_string();
            if s.is_empty() || s == "*" {
                return vec![];
            }
        }
        let c = if t == "34" { json!("ref") } else if matches!(t, "32" | "33") { json!("folha_nome") } else if dono.is_some() { json!("campo") } else { cor(r, "COLOR", json!("nota")) };
        if let (Some(d), "34") = (dono, t) {
            s = self.f.pecas[d.peca].ref_.clone();
            if inteiro(d.r, "PARTCOUNT", 2.0) > 2 {
                s.push(char::from_u32(64 + inteiro(d.r, "CURRENTPARTID", 1.0).max(1) as u32).unwrap_or('?'));
            }
        }
        let (tam, forte) = self.letra(r);
        let (o, j) = (inteiro(r, "ORIENTATION", 0.0).rem_euclid(4), inteiro(r, "JUSTIFICATION", 0.0).rem_euclid(9) as i32);
        let a = (90.0 * o as f64).to_radians();
        let (rot, h, v) = orientar(a.cos(), -a.sin(), -a.sin(), -a.cos(), j % 3 - 1, 1 - j / 3);
        let [x, y] = self.xy(r);
        paragrafo(c, x, y, rot, tam, h, v, &s.replace("~1", "\n"), forte)
    }

    fn energia(&mut self, r: &Props) {
        let o = self.xy(r);
        let [x, y] = o;
        let n = txt(r, "TEXT");
        self.junta(o);
        self.batizar(o, Some(No::Global(sem_barra(n))), n, 5);
        let (dx, dy) = DIR[inteiro(r, "ORIENTATION", 0.0).rem_euclid(4) as usize];
        let (st, d) = (inteiro(r, "STYLE", 0.0), 2.54);
        let p = |u: f64, v: f64| -> P { [x + dx * u - dy * v, y + dy * u + dx * v] };
        let cor_e = "fio_energia";
        let mut ps = vec![linha(cor_e, 0.2, &[o, p(d, 0.0)], false, 0)];
        match st {
            0 => {
                let c = p(1.9, 0.0);
                ps = vec![linha(cor_e, 0.2, &[o, p(1.3, 0.0)], false, 0), circulo(cor_e, 0.2, c[0], c[1], 0.6, 0)];
            }
            1 => ps.push(linha(cor_e, 0.2, &[p(d - 1.0, -0.8), p(d, 0.0), p(d - 1.0, 0.8)], false, 0)),
            3 => ps.push(linha(cor_e, 0.2, &(0..9).map(|q| p(d + 0.5 * (q as f64 * std::f64::consts::PI / 4.0).sin(), -1.2 + q as f64 * 0.3)).collect::<Vec<_>>(), false, 0)),
            4 | 6 => ps.extend((0..3).map(|q| {
                let q = q as f64;
                linha(cor_e, 0.2, &[p(d + q * 0.6, -1.5 + q * 0.5), p(d + q * 0.6, 1.5 - q * 0.5)], false, 0)
            })),
            5 => ps.push(linha(cor_e, 0.2, &[p(d, -1.5), p(d, 1.5), p(d + 1.6, 0.0)], true, 0)),
            _ => ps.push(linha(cor_e, 0.2, &[p(d, -1.3), p(d, 1.3)], false, 0)),
        }
        if r.get("SHOWNETNAME").map_or(true, |s| s != "F") && !n.is_empty() {
            let u = d + if matches!(st, 4 | 5 | 6) { 2.0 } else { 0.8 };
            let c = p(u, 0.0);
            let h = if dy != 0.0 { if dy > 0.0 { 1 } else { -1 } } else if dx > 0.0 { -1 } else { 1 };
            ps.push(texto("ref", c[0], c[1], if dy != 0.0 { 90 } else { 0 }, self.letra(r).0, h, 0, &barra(n), 0));
        }
        let no = self.id(o);
        self.f.fio(Some(no), ps);
    }

    fn porta(&mut self, r: &Props) {
        let o = self.xy(r);
        let [x, y] = o;
        let (n, w, h) = (txt(r, "NAME"), num(r.get("WIDTH"), 50.0) * K, num(r.get("HEIGHT"), 10.0) * K / 2.0);
        let em_pe = inteiro(r, "STYLE", 0.0) > 3;
        let p = if em_pe { [x, y - w] } else { [x + w, y] };
        self.junta(o);
        self.junta(p);
        let (a, b) = (self.no(o), self.no(p));
        self.e.u.junta(&a, &b);
        self.batizar(o, Some(No::Porta(self.i, sem_barra(n))), n, 3);
        let q = if em_pe { vec![[x - h, y], [x - h, y - w + h], [x, y - w], [x + h, y - w + h], [x + h, y]] } else { vec![[x, y - h], [x + w - h, y - h], [x + w, y], [x + w - h, y + h], [x, y + h]] };
        let c = [(x + p[0]) / 2.0, (y + p[1]) / 2.0];
        let no = self.id(o);
        let tam = self.letra(r).0;
        self.f.fio(Some(no), vec![linha("global", 0.15, &q, true, "porta"), texto("global", c[0], c[1], if em_pe { 90 } else { 0 }, tam, 0, 0, &barra(n), 0)]);
    }
}

/// Linha ou círculo com preenchimento: vai para o fundo do desenho.
pub fn cheio_de(z: &Prim) -> bool {
    let tipo = z[0].as_str().unwrap_or("");
    let ultimo = z.as_array().and_then(|v| v.last());
    matches!(tipo, "l" | "c") && ultimo.map_or(false, |u| match u {
        Value::String(s) => !s.is_empty(),
        Value::Number(n) => n.as_f64() != Some(0.0),
        _ => false,
    })
}
