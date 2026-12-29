//! Lê o esquema elétrico e diz a que rede e a que componente da placa cada desenho pertence. Só leitura.
//!
//! Lê direto: KiCad 6 em diante (.kicad_sch), Altium (.SchDoc) e Eagle 6 em diante e Fusion (.sch).
//!
//! A ligação entre o esquema e a placa não depende do nome das redes, que cada programa forma de um jeito. As linhas que se
//! tocam viram um grupo; o grupo alcança pinos; e o pino está na placa, com a rede dele. A rede do grupo é a da maioria dos pinos.

pub mod altium;
pub mod eagle;
pub mod kicad;

use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};

use serde_json::{json, Map, Value};

use crate::erro::Res;
use crate::geo::P;
use crate::modelo::Placa;
use crate::{erro, t};

pub const FILTRO: [&str; 4] = ["kicad_sch", "SchDoc", "PrjPcb", "sch"];
pub const MAX_FOLHAS: usize = 200;
pub const FINA: f64 = 0.1524;

/// Um desenho da folha, já no formato que a tela recebe.
pub type Prim = Value;

// ---------- o desenho, igual para todos os programas ----------
/// Um ponto elétrico: um lugar da folha ou um nome que liga lugares.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum No {
    Ponto(usize, i64, i64),
    Local(usize, String),
    Global(String),
    Hier(usize, String),
    /// pino sem ligação interna: nunca se junta, nem com outro no mesmo lugar
    Solto(usize, i64, i64, String, String),
    Porta(usize, String),
    Rede(String),
}

/// Conjuntos que se juntam (união e busca).
#[derive(Default)]
pub struct Uniao {
    ids: HashMap<No, u32>,
    pai: Vec<u32>,
}

impl Uniao {
    pub fn id(&mut self, n: &No) -> u32 {
        if let Some(i) = self.ids.get(n) {
            return *i;
        }
        let i = self.pai.len() as u32;
        self.ids.insert(n.clone(), i);
        self.pai.push(i);
        i
    }
    pub fn raiz(&mut self, mut x: u32) -> u32 {
        while self.pai[x as usize] != x {
            let avo = self.pai[self.pai[x as usize] as usize];
            self.pai[x as usize] = avo;
            x = avo;
        }
        x
    }
    pub fn junta_ids(&mut self, a: u32, b: u32) {
        let (a, b) = (self.raiz(a), self.raiz(b));
        if a != b {
            self.pai[b as usize] = a;
        }
    }
    pub fn junta(&mut self, a: &No, b: &No) {
        let (a, b) = (self.id(a), self.id(b));
        self.junta_ids(a, b);
    }
}

pub fn r3(v: f64) -> Value {
    json!((v * 1000.0).round() / 1000.0)
}
fn r2(v: f64) -> Value {
    json!((v * 100.0).round() / 100.0)
}

pub fn linha(cor: impl Into<Value>, larg: f64, pts: &[P], fecha: bool, cheio: impl Into<Value>) -> Prim {
    let p: Vec<Value> = pts.iter().flat_map(|q| [r3(q[0]), r3(q[1])]).collect();
    json!(["l", cor.into(), r3(larg), p, fecha as i32, cheio.into()])
}

pub fn circulo(cor: impl Into<Value>, larg: f64, x: f64, y: f64, r: f64, cheio: impl Into<Value>) -> Prim {
    json!(["c", cor.into(), r3(larg), r3(x), r3(y), r3(r), cheio.into()])
}

/// h: -1 começa no ponto, 0 centro, 1 termina no ponto. v: 1 apoiado no ponto, 0 meio, -1 pendurado.
#[allow(clippy::too_many_arguments)]
pub fn texto(cor: impl Into<Value>, x: f64, y: f64, rot: i32, tam: f64, h: i32, v: i32, t: &str, forte: i32) -> Prim {
    json!(["t", cor.into(), r3(x), r3(y), rot, r3(tam), h, v, t, forte])
}

/// Etiqueta com contorno. `sentido`: 0 direita, 1 cima, 2 esquerda, 3 baixo.
pub fn bandeira(cor: impl Into<Value>, x: f64, y: f64, sentido: i64, tam: f64, forma: &str, t: &str) -> Prim {
    json!(["b", cor.into(), r3(x), r3(y), sentido, r3(tam), forma, t])
}

/// Texto girado ou espelhado junto com o símbolo continua legível: em pé ou deitado, nunca de cabeça para baixo.
/// (fx, fy) é o sentido da leitura e (cx, cy) o do alto da letra, depois do giro, com Y para baixo.
pub fn orientar(fx: f64, fy: f64, cx: f64, cy: f64, h: i32, v: i32) -> (i32, i32, i32) {
    if fx.abs() >= fy.abs() {
        (0, if fx >= 0.0 { h } else { -h }, if cy <= 0.0 { v } else { -v })
    } else {
        (90, if fy <= 0.0 { h } else { -h }, if cx <= 0.0 { v } else { -v })
    }
}

/// O ponto está em cima do trecho?
pub fn sobre(x: f64, y: f64, a: P, b: P) -> bool {
    if !(a[0].min(b[0]) - 0.005 <= x && x <= a[0].max(b[0]) + 0.005 && a[1].min(b[1]) - 0.005 <= y && y <= a[1].max(b[1]) + 0.005) {
        return false;
    }
    let d = (a[0] - b[0]).hypot(a[1] - b[1]);
    ((b[0] - a[0]) * (y - a[1]) - (b[1] - a[1]) * (x - a[0])).abs() <= 0.01 * if d == 0.0 { 1.0 } else { d }
}

#[allow(clippy::too_many_arguments)]
pub fn paragrafo(cor: impl Into<Value>, x: f64, y: f64, rot: i32, tam: f64, h: i32, v: i32, t: &str, forte: i32) -> Vec<Prim> {
    let cor = cor.into();
    let ls: Vec<&str> = t.split('\n').collect();
    let passo = tam * 1.62;
    let n = ls.len() as f64 - 1.0;
    let ini = match v { -1 => 0.0, 0 => -n / 2.0, _ => -n } * passo;
    ls.iter().enumerate().filter(|(_, l)| !l.trim().is_empty()).map(|(k, l)| {
        let d = ini + k as f64 * passo;
        texto(cor.clone(), x + if rot != 0 { d } else { 0.0 }, y + if rot != 0 { 0.0 } else { d }, rot, tam, h, v, l, forte)
    }).collect()
}

pub struct Pino {
    pub x: f64,
    pub y: f64,
    pub nums: Vec<String>,
    pub no: Option<u32>,
    pub xc: f64,
    pub yc: f64,
}

#[derive(Default)]
pub struct PecaE {
    pub ref_: String,
    pub valor: String,
    pub prims: Vec<Prim>,
    pub pinos: Vec<Pino>,
    /// pino -> nome no símbolo
    pub nomes: Vec<(String, String)>,
    pub fora_da_placa: bool,
}

impl PecaE {
    pub fn nomear(&mut self, pino: &str, nome: String) {
        match self.nomes.iter_mut().find(|x| x.0 == pino) {
            Some(x) => x.1 = nome,
            None => self.nomes.push((pino.to_string(), nome)),
        }
    }
}

#[derive(Default)]
pub struct Folha {
    pub nome: String,
    pub caixa: Option<[f64; 4]>,
    pub livres: Vec<Prim>,
    pub pecas: Vec<PecaE>,
    pub fios: Vec<(Option<u32>, Vec<Prim>)>,
    /// (número da folha, retângulo do bloco que a chama)
    pub filhas: Vec<(usize, [f64; 4])>,
    /// Altium: nome do arquivo, sem extensão, em minúsculas
    pub arquivo: String,
    /// Altium: (ponto, arquivo da folha chamada, nome da entrada)
    pub entradas: Vec<(u32, String, String)>,
    /// Altium: blocos de folha, pelo nome do arquivo
    pub blocos: Vec<(String, [f64; 4])>,
}

impl Folha {
    pub fn nova(nome: impl Into<String>, caixa: Option<[f64; 4]>) -> Self {
        Folha { nome: nome.into(), caixa, ..Default::default() }
    }
    /// Devolve o número do componente na folha.
    pub fn peca(&mut self, ref_: impl Into<String>, valor: impl Into<String>) -> usize {
        self.pecas.push(PecaE { ref_: ref_.into(), valor: valor.into(), ..Default::default() });
        self.pecas.len() - 1
    }
    pub fn fio(&mut self, no: Option<u32>, prims: Vec<Prim>) {
        self.fios.push((no, prims));
    }
}

pub fn limites(prims: &[&Prim], com_texto: bool) -> Option<[f64; 4]> {
    let (mut xs, mut ys): (Vec<f64>, Vec<f64>) = (vec![], vec![]);
    let n = |q: &Prim, i: usize| q[i].as_f64().unwrap_or(0.0);
    for q in prims {
        match q[0].as_str().unwrap_or("") {
            "l" => {
                for (k, v) in q[3].as_array().into_iter().flatten().enumerate() {
                    if k % 2 == 0 { xs.push(v.as_f64().unwrap_or(0.0)) } else { ys.push(v.as_f64().unwrap_or(0.0)) }
                }
            }
            "c" => {
                xs.extend([n(q, 3) - n(q, 5), n(q, 3) + n(q, 5)]);
                ys.extend([n(q, 4) - n(q, 5), n(q, 4) + n(q, 5)]);
            }
            "i" => {
                xs.extend([n(q, 1), n(q, 1) + n(q, 3)]);
                ys.extend([n(q, 2), n(q, 2) + n(q, 4)]);
            }
            _ if com_texto => {
                xs.push(n(q, 2));
                ys.push(n(q, 3));
            }
            _ => {}
        }
    }
    if xs.is_empty() || ys.is_empty() {
        return None;
    }
    let menor = |v: &[f64]| v.iter().cloned().fold(f64::MAX, f64::min);
    let maior = |v: &[f64]| v.iter().cloned().fold(f64::MIN, f64::max);
    Some([menor(&xs), menor(&ys), maior(&xs), maior(&ys)])
}

/// Contagem que lembra a ordem em que cada nome apareceu: no empate, vale o primeiro.
#[derive(Default)]
struct Votos(Vec<(String, usize)>);
impl Votos {
    fn soma(&mut self, n: &str) {
        match self.0.iter_mut().find(|x| x.0 == n) {
            Some(x) => x.1 += 1,
            None => self.0.push((n.to_string(), 1)),
        }
    }
    fn maior(&self) -> &str {
        let m = self.0.iter().map(|x| x.1).max().unwrap_or(0);
        self.0.iter().find(|x| x.1 == m).map(|x| x.0.as_str()).unwrap_or("")
    }
}

/// Ordem natural: R2 antes de R10.
pub fn ordem(t: &str) -> Vec<(u8, String)> {
    let mut saida: Vec<(u8, String)> = vec![];
    let mut atual = String::new();
    let mut num = false;
    let fecha = |saida: &mut Vec<(u8, String)>, atual: &mut String, num: bool| {
        if num {
            let limpo = atual.trim_start_matches('0');
            saida.push((1, format!("{:09}{}", limpo.len(), limpo)));
        } else {
            saida.push((0, atual.clone()));
        }
        atual.clear();
    };
    for c in t.chars() {
        if c.is_ascii_digit() != num {
            fecha(&mut saida, &mut atual, num);
            num = !num;
        }
        atual.push(c);
    }
    fecha(&mut saida, &mut atual, num);
    saida
}

/// Folhas prontas e a união dos pontos ligados. `montar` cruza com a placa.
#[derive(Default)]
pub struct Esquema {
    pub arquivos: Vec<String>,
    pub folhas: Vec<Folha>,
    pub u: Uniao,
    /// ponto -> (força, nome), na ordem em que apareceram
    nomes: Vec<(u32, i32, String)>,
    onde_nome: HashMap<u32, usize>,
}

impl Esquema {
    pub fn novo(arquivos: Vec<String>) -> Self {
        Esquema { arquivos, ..Default::default() }
    }

    /// Nome que aparece no esquema para esse ponto; o mais forte vale.
    pub fn rotulo(&mut self, no: &No, nome: &str, forca: i32) {
        if nome.is_empty() {
            return;
        }
        let id = self.u.id(no);
        match self.onde_nome.get(&id) {
            Some(i) => {
                if forca > self.nomes[*i].1 {
                    self.nomes[*i] = (id, forca, nome.to_string());
                }
            }
            None => {
                self.onde_nome.insert(id, self.nomes.len());
                self.nomes.push((id, forca, nome.to_string()));
            }
        }
    }

    pub fn montar(&mut self, placa: &Placa) -> Value {
        let da_placa = |ref_: &str, num: &str| -> Option<String> {
            let p = placa.peca(ref_)?;
            match p.rede_do_pino(num) {
                Some(r) => Some(r.to_string()),
                None => placa.pads_de(ref_).find(|q| q.pino == num).map(|q| q.rede.clone()),
            }
        };
        let u = &mut self.u;
        let mut votos: HashMap<u32, Votos> = HashMap::new();
        let mut pinos: Vec<(u32, &str, &str, String)> = vec![];
        for f in &self.folhas {
            for p in &f.pecas {
                for pino in &p.pinos {
                    let Some(no) = pino.no else { continue };
                    let r = u.raiz(no);
                    for n in &pino.nums {
                        if let Some(rede) = da_placa(&p.ref_, n).filter(|r| !r.is_empty() && !r.to_lowercase().starts_with("unconnected")) {
                            votos.entry(r).or_default().soma(&rede);
                            pinos.push((r, &p.ref_, n, rede));
                        }
                    }
                }
            }
        }
        let mut nomes: HashMap<u32, (i32, &str)> = HashMap::new();
        for (no, forca, nome) in &self.nomes {
            let r = u.raiz(*no);
            if nomes.get(&r).map_or(true, |x| *forca > x.0) {
                nomes.insert(r, (*forca, nome));
            }
        }
        let redes: HashSet<String> = placa.redes().into_iter().collect();
        // sem pino da placa (ponto de teste, etiqueta solta), vale o nome, se a placa tiver um igual
        let mut por_nome: HashMap<&str, Vec<&str>> = HashMap::new();
        for n in &redes {
            por_nome.entry(n.rsplit('/').next().unwrap_or(n)).or_default().push(n);
        }
        let rede_de = |u: &mut Uniao, no: u32| -> String {
            let r = u.raiz(no);
            if let Some(v) = votos.get(&r) {
                return v.maior().to_string();
            }
            let n = nomes.get(&r).map_or("", |x| x.1);
            if redes.contains(n) {
                return n.to_string();
            }
            match por_nome.get(n) {
                Some(c) if c.len() == 1 => c[0].to_string(),
                _ => String::new(),
            }
        };
        let mut trocados: Vec<(&str, &str, &str, &str)> = pinos.iter().filter(|x| votos[&x.0].maior() != x.3).map(|x| (x.1, x.2, x.3.as_str(), votos[&x.0].maior())).collect();
        trocados.sort();
        trocados.dedup();
        let mut folhas: Vec<Value> = vec![];
        for f in &self.folhas {
            let mut grupos: Vec<(Option<u32>, Vec<&Prim>)> = vec![];
            let mut onde: HashMap<Option<u32>, usize> = HashMap::new();
            for (no, prims) in &f.fios {
                let r = no.map(|n| u.raiz(n));
                let i = *onde.entry(r).or_insert_with(|| {
                    grupos.push((r, vec![]));
                    grupos.len() - 1
                });
                grupos[i].1.extend(prims.iter());
            }
            let mut pecas: Vec<Value> = vec![];
            for p in &f.pecas {
                let prims: Vec<&Prim> = p.prims.iter().collect();
                let c = limites(&prims, false).or_else(|| {
                    let pontos: Vec<Prim> = p.pinos.iter().map(|q| texto("", q.x, q.y, 0, 1.0, 0, 0, "", 0)).collect();
                    limites(&pontos.iter().chain(p.prims.iter()).collect::<Vec<_>>(), true)
                });
                if let Some(c) = c {
                    let n: Vec<Value> = p.pinos.iter().map(|q| json!([r3(q.x), r3(q.y), q.nums.join(", "), q.no.map(|no| rede_de(u, no)).unwrap_or_default(), r3(q.xc), r3(q.yc)])).collect();
                    pecas.push(json!({"r": if placa.tem_peca(&p.ref_) { p.ref_.as_str() } else { "" }, "s": p.ref_, "v": p.valor, "c": c.iter().map(|v| r3(*v)).collect::<Vec<_>>(), "p": p.prims, "n": n}));
                }
            }
            let tudo: Vec<&Prim> = f.livres.iter().chain(grupos.iter().flat_map(|g| g.1.iter().copied())).chain(f.pecas.iter().flat_map(|p| p.prims.iter())).collect();
            let d = limites(&tudo, true);
            let mut c = f.caixa.unwrap_or(match d { Some(d) => [d[0] - 8.0, d[1] - 8.0, d[2] + 8.0, d[3] + 8.0], None => [0.0, 0.0, 297.0, 210.0] });
            if let Some(d) = d {
                c = [c[0].min(d[0] - 2.0), c[1].min(d[1] - 2.0), c[2].max(d[2] + 2.0), c[3].max(d[3] + 2.0)];
            }
            // onde há desenho: a folha costuma ter muita área vazia
            let sem_moldura: Vec<&Prim> = tudo.iter().copied().filter(|q| q[1].as_str() != Some("moldura")).collect();
            let uso = limites(&sem_moldura, true).unwrap_or(c);
            let uso = [c[0].max(uso[0] - 6.0), c[1].max(uso[1] - 6.0), c[2].min(uso[2] + 6.0), c[3].min(uso[3] + 6.0)];
            let redes_da_folha: Vec<Value> = grupos.iter().map(|(r, g)| json!({"n": r.map(|r| rede_de(u, r)).unwrap_or_default(), "t": r.and_then(|r| nomes.get(&r)).map_or("", |x| x.1), "p": g})).collect();
            folhas.push(json!({
                "uso": uso.iter().map(|v| r2(*v)).collect::<Vec<_>>(), "nome": f.nome, "caixa": c.iter().map(|v| r2(*v)).collect::<Vec<_>>(), "livres": f.livres, "pecas": pecas,
                "filhas": f.filhas.iter().map(|(i, q)| json!([i, r2(q[0]), r2(q[1]), r2(q[2]), r2(q[3])])).collect::<Vec<_>>(), "redes": redes_da_folha,
            }));
        }
        let mut nomes_pinos: Map<String, Value> = Map::new();
        for p in self.folhas.iter().flat_map(|f| f.pecas.iter()).filter(|p| placa.tem_peca(&p.ref_) && !p.nomes.is_empty()) {
            let alvo = nomes_pinos.entry(p.ref_.clone()).or_insert_with(|| json!({})).as_object_mut().unwrap();
            for (k, v) in &p.nomes {
                alvo.insert(k.clone(), json!(v));
            }
        }
        let todas = || self.folhas.iter().flat_map(|f| f.pecas.iter());
        let com_pino: HashSet<&str> = todas().filter(|p| !p.pinos.is_empty() && !p.ref_.is_empty() && !p.fora_da_placa).map(|p| p.ref_.as_str()).collect();
        let no_esquema: HashSet<&str> = todas().map(|p| p.ref_.as_str()).collect();
        fn ordenar(mut v: Vec<&str>) -> Vec<&str> {
            v.sort_by_key(|x| ordem(x));
            v
        }
        let so_esquema = ordenar(com_pino.iter().copied().filter(|r| !placa.tem_peca(r)).collect());
        let so_placa = ordenar(placa.pecas.iter().filter(|p| !p.pinos.is_empty() && !p.ref_.contains('#') && !no_esquema.contains(p.ref_.as_str())).map(|p| p.ref_.as_str()).collect());
        let comuns = com_pino.iter().filter(|r| placa.tem_peca(r)).count();
        // de outro projeto: a maioria dos componentes não está na placa, ou os pinos levam a redes que não combinam
        let estranho = 2 * comuns < com_pino.len() || com_pino.is_empty() || trocados.len() as f64 > 0.3 * pinos.len().max(1) as f64;
        json!({
            "folhas": folhas, "arquivo": nome_de(self.arquivos.first().map_or("", |s| s.as_str())),
            "diferencas": {"so_esquema": so_esquema, "so_placa": so_placa, "pinos": trocados.iter().take(200).map(|x| json!({"ref": x.0, "pino": x.1, "placa": x.2, "esquema": x.3})).collect::<Vec<_>>()},
            "comuns": comuns, "nomes_pinos": nomes_pinos, "estranho": estranho,
        })
    }
}

pub fn nome_de(caminho: &str) -> String {
    Path::new(caminho).file_name().map(|x| x.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Caminho sem "." nem "..", sem consultar o disco.
pub fn normal(p: &Path) -> PathBuf {
    let mut saida = PathBuf::new();
    for c in p.components() {
        match c {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                if !saida.pop() {
                    saida.push("..");
                }
            }
            outro => saida.push(outro.as_os_str()),
        }
    }
    saida
}

/// Arquivos de uma pasta com a extensão dada (sem diferenciar maiúsculas), em ordem.
pub fn com_extensao(pasta: &Path, fim: &str) -> Vec<PathBuf> {
    let fim = fim.to_lowercase();
    let mut v: Vec<PathBuf> = std::fs::read_dir(if pasta.as_os_str().is_empty() { Path::new(".") } else { pasta }).map(|d| d.flatten().map(|e| e.path()).filter(|c| c.is_file() && c.to_string_lossy().to_lowercase().ends_with(&fim)).collect()).unwrap_or_default();
    v.sort();
    v
}

// ---------- qual arquivo ----------
/// Arquivo do esquema que acompanha a placa, ou None.
pub fn achar(placa: &str) -> Option<String> {
    let c = Path::new(placa);
    let pasta = c.parent().unwrap_or(Path::new(""));
    let nome = nome_de(placa);
    let base = c.file_stem().map(|x| x.to_string_lossy().into_owned()).unwrap_or_default();
    let ext = crate::abrir::extensao(placa);
    let texto = |p: PathBuf| p.to_string_lossy().into_owned();
    if ext == ".kicad_pcb" || ext == ".kicad_pro" {
        let a = pasta.join(format!("{base}.kicad_sch"));
        if a.is_file() {
            return Some(texto(a));
        }
        let todos: Vec<PathBuf> = com_extensao(pasta, ".kicad_sch").into_iter().filter(|q| !nome_de(&q.to_string_lossy()).starts_with("_autosave")).collect();
        if todos.len() == 1 {
            return todos.into_iter().next().map(texto);
        }
        let velho = pasta.join(format!("{base}.sch"));
        return velho.is_file().then(|| texto(velho));
    }
    if ext == ".brd" {
        let a = pasta.join(format!("{base}.sch"));
        return a.is_file().then(|| texto(a));
    }
    if ext.ends_with("pcbdoc") {
        for prj in com_extensao(pasta, ".prjpcb") {
            let (pcb, sch) = altium::do_projeto(&prj.to_string_lossy());
            if !sch.is_empty() && pcb.contains(&nome.to_lowercase()) {
                return Some(texto(prj));
            }
        }
        let todos = com_extensao(pasta, ".schdoc");
        return if todos.len() == 1 { todos.into_iter().next().map(texto) } else { None };
    }
    None
}

pub fn ler_esquema(caminho: &str, placa: Option<&Placa>) -> Res<Esquema> {
    let nome = nome_de(caminho);
    let ler = || -> Res<Esquema> {
        let ext = crate::abrir::extensao(caminho);
        if ext == ".kicad_sch" {
            let inteiro = std::path::absolute(caminho).map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|_| caminho.to_string());
            return kicad::ler(&inteiro);
        }
        if ext == ".prjpcb" || ext == ".schdoc" {
            return altium::ler_altium(caminho, placa);
        }
        let mut ini = vec![];
        std::fs::File::open(caminho).and_then(|a| a.take(4000).read_to_end(&mut ini)).map_err(|e| erro!("Não foi possível abrir {0} ({1}).", nome, crate::abrir::motivo(&e)))?;
        let sem_espaco = &ini[ini.iter().position(|b| !b.is_ascii_whitespace()).unwrap_or(ini.len())..];
        if sem_espaco.starts_with(b"EESchema") {
            return Err(erro!("O esquema {0} é do KiCad 5 ou anterior. Abra no KiCad atual e salve novamente.", nome));
        }
        if ini.windows(6).any(|w| w == b"<eagle") {
            return eagle::ler_eagle(caminho);
        }
        Err(erro!("{0} não é um esquema do KiCad, do Altium nem do Eagle.", nome))
    };
    // arquivo pela metade ou de versão desconhecida
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(ler)) {
        Ok(r) => r,
        Err(_) => Err(erro!("Não foi possível ler o esquema {0}. Ele pode estar incompleto ou ser de uma versão desconhecida.", nome)),
    }
}

#[allow(dead_code)]
fn sem_uso() -> String {
    t!("arquivo corrompido")
}
