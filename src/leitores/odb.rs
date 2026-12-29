//! Lê ODB++ (.tgz, .tar, .zip ou pasta), exportado por Altium, Allegro, OrCAD, PADS, Xpedition e outros.
//!
//! É uma árvore de pastas com texto: matrix (camadas), steps/<placa>/layers/<camada>/features (desenho),
//! eda/data (redes) e comp_+_top / comp_+_bot (componentes). Tudo é lido na memória, sem extrair nada para o disco.

use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::Path;
use std::sync::OnceLock;

use regex::Regex;

use crate::erro::{Erro, Res};
use crate::geo::{self, arco, circulo, ret_redondo, Area, P};
use crate::idioma::numero;
use crate::modelo::{Camada, Furo, Malha, Pad, Peca, Placa, Trilha};
use crate::{erro, t};

const MAIOR: u64 = 1500 * 1024 * 1024;
const CORPO_VALOR: [&str; 6] = ["value", "val", "comp_value", "valor", "component_value", "comment"];
const CORPO_CODIGO: [&str; 9] = ["manufacturer part number", "manufacturer_part_number", "mfr_part_number", "mpn", "mfg_part_num", "manufacturer pn", "part_no", "part_number", "partnumber"];

macro_rules! re {
    ($nome:ident, $padrao:expr) => {
        fn $nome() -> &'static Regex {
            static R: OnceLock<Regex> = OnceLock::new();
            R.get_or_init(|| Regex::new($padrao).unwrap())
        }
    };
}
re!(quer, r"(?i)(^|/)(matrix/matrix|misc/info|steps/[^/]+/(stephdr|profile|attrlist|eda/data|layers/[^/]+/(features|components|attrlist|tools))|symbols/[^/]+/features)(\.z|\.gz)?$");
re!(re_tar, r"(?i)\.(tgz|tar\.gz|tar)$");
re!(re_bloco, r"(?ms)^\s*([\w-]+)\s*\{(.*?)\}");
re!(re_escala, r"(?mi)^\s*(?:UNITS\s*=|U)\s*(INCH|MM)\b");
re!(re_num, r"\d*\.?\d+");
re!(re_prefixo, r"^[a-z_]+");
re!(re_largura, r"^(?:r|s|rect|oval)([\d.]+)(?:x([\d.]+))?");
re!(re_pkg, r"(?m)^PKG (.+?) ([-\d.eE+]+) ([-\d.eE+]+) ([-\d.eE+]+) ([-\d.eE+]+) ([-\d.eE+]+)\s*(?:;.*)?$");
re!(re_prp, r"^PRP (.+?) '(.*)'");
re!(re_espessura, r"(?m)^THICKNESS\s*=\s*([\d.]+)");
re!(re_passivo, r"^(R|C|L|FB|D|LED)\d");
re!(re_rect, r"^rect([\d.]+)x([\d.]+)(?:x([rc])([\d.]+)(?:x(\d+))?)?$");

/// O que deu errado: uma mensagem pronta, ou um arquivo fora do formato.
enum Falha {
    Dita(Erro),
    Formato,
    Leitura,
}
impl From<Erro> for Falha {
    fn from(e: Erro) -> Self {
        Falha::Dita(e)
    }
}
impl From<std::io::Error> for Falha {
    fn from(_: std::io::Error) -> Self {
        Falha::Leitura
    }
}
impl From<zip::result::ZipError> for Falha {
    fn from(_: zip::result::ZipError) -> Self {
        Falha::Leitura
    }
}
type R<T> = Result<T, Falha>;

fn fl(s: &str) -> R<f64> {
    s.trim().parse().map_err(|_| Falha::Formato)
}
fn int(s: &str) -> R<i64> {
    s.trim().parse().map_err(|_| Falha::Formato)
}
fn g<'a>(p: &[&'a str], i: usize) -> R<&'a str> {
    p.get(i).copied().ok_or(Falha::Formato)
}
fn digitos(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit())
}

/// Formato .Z antigo do Unix (LZW), comum em ODB++.
fn descomprime_z(b: Vec<u8>) -> R<Vec<u8>> {
    if b.starts_with(&[0x1f, 0x8b]) {
        let mut s = vec![];
        flate2::read::MultiGzDecoder::new(&b[..]).take(MAIOR + 1).read_to_end(&mut s)?;
        if s.len() as u64 > MAIOR {
            return Err(erro!("Este ODB++ excede o tamanho suportado.").into());
        }
        return Ok(s);
    }
    if !b.starts_with(&[0x1f, 0x9d]) || b.len() < 3 {
        return Ok(b);
    }
    let (maxb, bloco) = ((b[2] & 0x1F) as u32, b[2] & 0x80 != 0);
    let (mut n, mut pos, mut base, tam) = (9u32, 0usize, 3usize, b.len());
    // a tabela guarda (código anterior, último byte); as cadeias são montadas de trás para frente
    let mut ant_de: Vec<u32> = vec![u32::MAX; 256 + usize::from(bloco)];
    let mut byte_de: Vec<u8> = (0..=255u8).collect();
    if bloco {
        byte_de.push(0);
    }
    let mut saida: Vec<u8> = vec![];
    let mut ant: Option<u32> = None;
    let mut primeiro_do_ant = 0u8;
    let mut pilha: Vec<u8> = vec![];
    loop {
        let i = base + (pos >> 3);
        if i * 8 + (pos & 7) + n as usize > tam * 8 {
            break;
        }
        let mut bruto = [0u8; 4];
        let fim = (i + 4).min(tam);
        bruto[..fim - i].copy_from_slice(&b[i..fim]);
        let c = (u32::from_le_bytes(bruto) >> (pos & 7)) & ((1 << n) - 1);
        pos += n as usize;
        let pular = |pos: &mut usize, base: &mut usize, n: u32| {
            let resto = *pos % (n as usize * 8);
            if resto != 0 {
                *pos += n as usize * 8 - resto;
            }
            *base += *pos >> 3;
            *pos = 0;
        };
        if bloco && c == 256 {
            // ao limpar a tabela, o leitor pula para o próximo grupo de 8 códigos
            pular(&mut pos, &mut base, n);
            n = 9;
            ant = None;
            ant_de.truncate(257);
            byte_de.truncate(257);
            continue;
        }
        let tamanho = ant_de.len() as u32;
        if ant.is_some() && c > tamanho || ant.is_none() && c >= tamanho {
            return Err(erro!("Há um arquivo compactado corrompido dentro do ODB++.").into());
        }
        // monta a cadeia do código
        pilha.clear();
        let mut k = c;
        if c == tamanho {
            pilha.push(primeiro_do_ant);
            k = ant.unwrap();
        }
        while k != u32::MAX {
            pilha.push(byte_de[k as usize]);
            k = ant_de[k as usize];
        }
        let primeiro = *pilha.last().unwrap();
        if let Some(a) = ant {
            if (ant_de.len() as u32) < 1 << maxb {
                ant_de.push(a);
                byte_de.push(primeiro);
            }
        }
        saida.extend(pilha.iter().rev());
        if saida.len() as u64 > MAIOR {
            return Err(erro!("Este ODB++ excede o tamanho suportado.").into());
        }
        ant = Some(c);
        primeiro_do_ant = primeiro;
        if ant_de.len() as u32 >= 1 << n && n < maxb {
            pular(&mut pos, &mut base, n);
            n += 1;
        }
    }
    Ok(saida)
}

/// Os arquivos que interessam, na ordem em que aparecem: (caminho em minúsculas, conteúdo).
struct Arquivos {
    lista: Vec<(String, Vec<u8>)>,
    soma: u64,
}

impl Arquivos {
    fn poe(&mut self, nome: &str, tam: u64, abre: &mut dyn FnMut() -> R<Vec<u8>>) -> R<()> {
        let mut n = nome.replace('\\', "/").to_lowercase();
        if quer().is_match(&n) {
            self.soma += tam;
            if self.soma > MAIOR {
                return Err(erro!("Este ODB++ excede o tamanho suportado.").into());
            }
            let mut d = abre()?;
            if n.ends_with(".z") || n.ends_with(".gz") {
                d = descomprime_z(d)?;
                n.truncate(n.rfind('.').unwrap());
            }
            match self.lista.iter().position(|x| x.0 == n) {
                Some(i) => self.lista[i].1 = d,
                None => self.lista.push((n, d)),
            }
        }
        Ok(())
    }

    fn do_tar(&mut self, fonte: impl Read) -> R<()> {
        let mut arq = tar::Archive::new(fonte);
        for m in arq.entries()? {
            let mut m = m?;
            if !m.header().entry_type().is_file() {
                continue;
            }
            let nome = String::from_utf8_lossy(&m.path_bytes()).into_owned();
            let tam = m.size();
            self.poe(&nome, tam, &mut || {
                let mut v = vec![];
                m.read_to_end(&mut v)?;
                Ok(v)
            })?;
        }
        Ok(())
    }
}

fn eh_zip(caminho: &str) -> bool {
    std::fs::File::open(caminho).ok().map_or(false, |a| zip::ZipArchive::new(a).is_ok())
}

/// Abre um .tar, compactado ou não.
fn fonte_tar(caminho: &str) -> std::io::Result<Box<dyn Read>> {
    let mut a = std::fs::File::open(caminho)?;
    let mut ini = [0u8; 2];
    let n = a.read(&mut ini)?;
    let a = std::fs::File::open(caminho)?;
    Ok(if n == 2 && ini == [0x1f, 0x8b] { Box::new(flate2::read::MultiGzDecoder::new(a)) } else { Box::new(a) })
}

fn eh_tar(caminho: &str) -> bool {
    let Ok(mut f) = fonte_tar(caminho) else { return false };
    let mut b = [0u8; 512];
    if f.read_exact(&mut b).is_err() {
        return false;
    }
    let dito = std::str::from_utf8(&b[148..156]).ok().and_then(|s| i64::from_str_radix(s.trim_matches([' ', '\0']), 8).ok());
    let soma: i64 = b.iter().enumerate().map(|(i, c)| if (148..156).contains(&i) { 32 } else { *c as i64 }).sum();
    dito == Some(soma)
}

fn arquivos(caminho: &str) -> R<Vec<(String, Vec<u8>)>> {
    let mut s = Arquivos { lista: vec![], soma: 0 };
    let p = Path::new(caminho);
    if p.is_dir() {
        let mut pilha = vec![p.to_path_buf()];
        while let Some(d) = pilha.pop() {
            for e in std::fs::read_dir(&d)? {
                let c = e?.path();
                if c.is_dir() {
                    pilha.push(c);
                } else {
                    let rel = c.strip_prefix(p).unwrap_or(&c).to_string_lossy().into_owned();
                    let tam = c.metadata().map(|m| m.len()).unwrap_or(0);
                    s.poe(&rel, tam, &mut || Ok(std::fs::read(&c)?))?;
                }
            }
        }
    } else if eh_zip(caminho) {
        let mut z = zip::ZipArchive::new(std::fs::File::open(caminho)?)?;
        let nomes: Vec<(String, u64, bool)> = (0..z.len()).map(|i| z.by_index(i).map(|e| (e.name().to_string(), e.size(), e.is_dir()))).collect::<Result<_, _>>()?;
        let dentro = nomes.iter().position(|x| re_tar().is_match(&x.0));
        if let (Some(i), false) = (dentro, nomes.iter().any(|x| quer().is_match(&x.0.replace('\\', "/")))) {
            if nomes[i].1 > MAIOR {
                return Err(erro!("Este ODB++ excede o tamanho suportado.").into());
            }
            let mut b = vec![];
            z.by_index(i)?.read_to_end(&mut b)?;
            if b.starts_with(&[0x1f, 0x8b]) {
                s.do_tar(flate2::read::MultiGzDecoder::new(&b[..]))?;
            } else {
                s.do_tar(&b[..])?;
            }
        }
        for (i, (nome, tam, pasta)) in nomes.iter().enumerate() {
            if !pasta {
                s.poe(nome, *tam, &mut || {
                    let mut v = vec![];
                    z.by_index(i)?.read_to_end(&mut v)?;
                    Ok(v)
                })?;
            }
        }
    } else {
        s.do_tar(fonte_tar(caminho)?)?;
    }
    Ok(s.lista)
}

/// Confere pelo conteúdo se um .zip, .tgz ou pasta é ODB++.
pub fn eh_odb(caminho: &str) -> bool {
    let p = Path::new(caminho);
    if p.is_dir() {
        let mut pastas = vec![p.to_path_buf()];
        if let Ok(d) = std::fs::read_dir(p) {
            pastas.extend(d.flatten().map(|e| e.path()).filter(|c| c.is_dir()));
        }
        return pastas.iter().any(|d| ["matrix", "matrix.Z", "matrix.gz"].iter().any(|n| d.join("matrix").join(n).is_file()));
    }
    if eh_zip(caminho) {
        static RX: OnceLock<Regex> = OnceLock::new();
        let r = RX.get_or_init(|| Regex::new(r"(?i)(^|/)matrix/matrix(\.z)?$|\.(tgz|tar\.gz|tar)$").unwrap());
        let Ok(a) = std::fs::File::open(caminho) else { return false };
        return zip::ZipArchive::new(a).map_or(false, |z| z.file_names().any(|n| r.is_match(&n.replace('\\', "/"))));
    }
    eh_tar(caminho)
}

pub fn ler_odb(caminho: &str) -> Res<Placa> {
    let limpo = caminho.trim_end_matches(['/', '\\']);
    let nome = Path::new(limpo).file_name().map(|x| x.to_string_lossy().into_owned()).unwrap_or_default();
    let tudo = std::panic::catch_unwind(|| -> R<Placa> {
        let arqs = arquivos(caminho)?;
        let mut chaves: Vec<&String> = arqs.iter().map(|x| &x.0).collect();
        chaves.sort_by_key(|k| k.len());
        let Some(raiz) = chaves.iter().find(|k| k.ends_with("matrix/matrix")).map(|k| k[..k.len() - "matrix/matrix".len()].to_string()) else {
            return Err(erro!("{0} não é um ODB++: falta a pasta matrix. Se for um pacote de Gerber, exporte em ODB++ ou IPC-2581, porque o Gerber não informa componentes nem redes.", nome).into());
        };
        let mut a = Textos::default();
        for (k, v) in arqs.iter().filter(|x| x.0.starts_with(&raiz)) {
            a.por(k[raiz.len()..].to_string(), String::from_utf8_lossy(v).into_owned());
        }
        Odb::novo(a, caminho).montar()
    });
    match tudo {
        Ok(Ok(p)) => Ok(p),
        Ok(Err(Falha::Dita(e))) => Err(e),
        Ok(Err(Falha::Leitura)) => Err(erro!("Não foi possível abrir {0} (arquivo corrompido ou incompleto).", nome)),
        Ok(Err(Falha::Formato)) | Err(_) => Err(erro!("{0} está incompleto ou em uma versão de ODB++ não suportada.", nome)),
    }
}

/// Os textos do ODB++, pelo caminho, na ordem do arquivo.
#[derive(Default)]
struct Textos {
    lista: Vec<(String, String)>,
    onde: HashMap<String, usize>,
}
impl Textos {
    fn por(&mut self, k: String, v: String) {
        match self.onde.get(&k) {
            Some(i) => self.lista[*i].1 = v,
            None => {
                self.onde.insert(k.clone(), self.lista.len());
                self.lista.push((k, v));
            }
        }
    }
    fn pega(&self, k: &str) -> Option<&str> {
        self.onde.get(k).map(|i| self.lista[*i].1.as_str())
    }
    fn tem(&self, k: &str) -> bool {
        self.onde.contains_key(k)
    }
}

type Dic = HashMap<String, String>;

/// Blocos NOME { CHAVE=valor }.
fn estrutura(t: &str) -> Vec<(String, Dic)> {
    re_bloco().captures_iter(t).map(|m| (m[1].to_string(), m[2].lines().filter_map(|l| l.split_once('=')).map(|(k, v)| (k.trim().to_uppercase(), v.trim().to_string())).collect())).collect()
}

fn attrs(t: &str) -> Dic {
    t.lines().filter_map(|l| l.split_once('=')).map(|(k, v)| (k.trim().to_lowercase(), v.trim().to_string())).collect()
}

/// mm por unidade de coordenada.
fn escala(t: &str, padrao: f64) -> f64 {
    let fim = t.char_indices().nth(4000).map_or(t.len(), |x| x.0);
    match re_escala().captures(&t[..fim]) {
        Some(m) => if m[1].eq_ignore_ascii_case("MM") { 1.0 } else { 25.4 },
        None => padrao,
    }
}

/// Coloca no lugar. No ODB++ o giro é no sentido horário e o espelho vem depois dele.
fn por(pts: &[P], x: f64, y: f64, ang: f64, esp: bool, f: f64) -> Vec<P> {
    let (s, c) = (-ang).to_radians().sin_cos();
    let m = if esp { -1.0 } else { 1.0 };
    pts.iter().map(|q| [x + m * f * (q[0] * c - q[1] * s), y + f * (q[0] * s + q[1] * c)]).collect()
}

fn poligonos(a: Area) -> impl Iterator<Item = (Vec<P>, Vec<Vec<P>>)> {
    a.into_iter().filter(|q| geo::area_do_poligono(q) > 1e-4).map(|q| {
        let mut aneis = q.into_iter();
        (aneis.next().unwrap_or_default(), aneis.collect())
    })
}

/// Uma linha de desenho.
struct Item {
    c: char,
    i: i64,
    pos: bool,
    /// linha ou arco: os pontos do caminho
    caminho: Vec<P>,
    /// pad ou superfície: os contornos
    formas: Vec<Vec<P>>,
    largura: f64,
    attr: Dic,
    furos: Vec<Vec<P>>,
    xy: P,
}

impl Item {
    fn eh_traco(&self) -> bool {
        self.c == 'L' || self.c == 'A'
    }
    fn vazio(&self) -> bool {
        if self.eh_traco() { self.caminho.is_empty() } else { self.formas.is_empty() }
    }
    /// A área que o item cobre.
    fn area(&self) -> Area {
        if self.eh_traco() {
            if self.caminho.len() < 2 { vec![] } else { geo::traco(&self.caminho, (self.largura / 2.0).max(0.01) * 2.0) }
        } else {
            geo::unir_areas(self.formas.iter().map(|q| geo::de_contorno(q, &[])).collect())
        }
    }
}

/// De quem é o pad, segundo o eda/data: (lado, nº do componente, nº do pino).
type Toe = (String, i64, i64);

struct Comp {
    pac: i64,
    x: f64,
    y: f64,
    rot: f64,
    esp: bool,
    ref_: String,
    parte: String,
    prp: Dic,
    /// (x, y, pino, rede)
    pinos: Vec<(f64, f64, String, String)>,
    extras: Dic,
}

struct Odb {
    a: Textos,
    caminho: String,
    avisos: Vec<String>,
    padrao: f64,
    usuario: HashMap<String, Vec<Vec<P>>>,
    base: String,
    at: HashMap<String, Dic>,
    nomes_rede: Vec<String>,
    pac: Vec<(String, [f64; 4])>,
}

impl Odb {
    fn novo(a: Textos, caminho: &str) -> Self {
        let padrao = escala(a.pega("misc/info").unwrap_or(""), 25.4);
        Odb { a, caminho: caminho.to_string(), avisos: vec![], padrao, usuario: HashMap::new(), base: String::new(), at: HashMap::new(), nomes_rede: vec![], pac: vec![] }
    }

    // ---------- símbolos ----------
    /// Contornos de um símbolo, centrado no zero, em mm. u = mm por milésimo (mil ou micrômetro).
    fn simbolo(&mut self, nome: &str, u: f64) -> R<Vec<Vec<P>>> {
        static FORMAS: OnceLock<Vec<Regex>> = OnceLock::new();
        let f = FORMAS.get_or_init(|| {
            [r"^r[\d.]+$", r"^s[\d.]+$", r"^oval[\d.]+x[\d.]+$", r"^di[\d.]+x[\d.]+$", r"^oct[\d.]+x[\d.]+x[\d.]+$", r"^el[\d.]+x[\d.]+$", r"^(donut_|thr|ths|tho|sr_|rc_)", r"^(hex_l|hex_s|tri|bfr|bfs|moire|hole)[\d.x_a-z]*$"].iter().map(|p| Regex::new(p).unwrap()).collect()
        });
        let n = nome.to_lowercase();
        let sem = re_prefixo().replace(&n, "");
        let num: Vec<f64> = re_num().find_iter(&sem).map(|x| fl(x.as_str()).map(|v| v * u)).collect::<R<_>>()?;
        let k = |i: usize| num.get(i).copied().ok_or(Falha::Formato);
        if f[0].is_match(&n) {
            return Ok(if k(0)? > 0.0 { vec![circulo(k(0)?, 20)] } else { vec![] });
        }
        if f[1].is_match(&n) {
            return Ok(vec![ret_redondo(k(0)?, k(0)?, 0.0, 4)]);
        }
        if let Some(m) = re_rect().captures(&n) {
            let (w, h) = (fl(&m[1])? * u, fl(&m[2])? * u);
            let r = if m.get(4).is_some() && m.get(5).is_none() { fl(&m[4])? * u } else { 0.0 };
            return Ok(vec![ret_redondo(w, h, r, 4)]);
        }
        if f[2].is_match(&n) {
            return Ok(vec![ret_redondo(k(0)?, k(1)?, k(0)?.min(k(1)?) / 2.0, 6)]);
        }
        if f[3].is_match(&n) {
            let (a, b) = (k(0)? / 2.0, k(1)? / 2.0);
            return Ok(vec![vec![[a, 0.0], [0.0, b], [-a, 0.0], [0.0, -b]]]);
        }
        if f[4].is_match(&n) {
            let (a, b, r) = (k(0)? / 2.0, k(1)? / 2.0, k(2)?);
            return Ok(vec![vec![[a - r, -b], [a, r - b], [a, b - r], [a - r, b], [r - a, b], [-a, b - r], [-a, r - b], [r - a, -b]]]);
        }
        if f[5].is_match(&n) {
            let (a, b) = (k(0)?, k(1)?);
            return Ok(vec![circulo(1.0, 24).into_iter().map(|q| [q[0] * a, q[1] * b]).collect()]);
        }
        if f[6].is_match(&n) && !num.is_empty() {
            let quad = n.starts_with("donut_s") || n.starts_with("donut_rc") || n.starts_with("rc_") || n.starts_with("ths");
            return Ok(vec![if quad { ret_redondo(num[0], num[0], 0.0, 4) } else { circulo(num[0], 24) }]);
        }
        if f[7].is_match(&n) && !num.is_empty() {
            return Ok(vec![circulo(num[0], 20)]);
        }
        if !self.usuario.contains_key(&n) {
            self.usuario.insert(n.clone(), vec![]); // evita volta infinita se um símbolo citar a si mesmo
            if let Some(t) = self.a.pega(&format!("symbols/{n}/features")).map(String::from) {
                let itens = self.desenho(&t)?.0;
                let mut partes: Vec<Area> = vec![];
                for q in itens.iter().filter(|q| q.pos) {
                    if q.c == 'P' || q.c == 'S' {
                        partes.extend(q.formas.iter().filter(|p| p.len() >= 3).map(|p| geo::de_contorno(p, &[])));
                    } else if q.eh_traco() && q.caminho.len() >= 2 {
                        partes.push(geo::traco(&q.caminho, (q.largura / 2.0).max(0.005) * 2.0));
                    }
                }
                let uniao = geo::unir_areas(partes);
                self.usuario.insert(n.clone(), uniao.into_iter().filter_map(|p| p.into_iter().next()).collect());
            }
        }
        Ok(self.usuario[&n].clone())
    }

    /// Um item por linha de desenho, e os nomes dos atributos, na ordem do arquivo.
    fn desenho(&mut self, t: &str) -> R<(Vec<Item>, Vec<(String, String)>)> {
        let k = escala(t, self.padrao);
        let su = if k == 25.4 { 0.0254 } else { 0.001 };
        let mut sims: HashMap<String, (String, f64)> = HashMap::new();
        let mut nomes: Vec<(String, String)> = vec![];
        let mut feitos: Vec<Item> = vec![];
        let mut i = 0i64;
        let mut linhas = t.lines();
        let sim = |sims: &HashMap<String, (String, f64)>, chave: &str| sims.get(chave).cloned().unwrap_or(("r0".into(), su));
        while let Some(l) = linhas.next() {
            let Some(c) = l.chars().next() else { continue };
            if c == '#' {
                continue;
            }
            if c == '$' {
                let p: Vec<&str> = l[1..].split_whitespace().collect();
                let u = match p.get(2).copied() { Some("I") => 0.0254, Some("M") => 0.001, _ => su };
                sims.insert(g(&p, 0)?.to_string(), (g(&p, 1)?.to_string(), u));
                continue;
            }
            if c == '@' {
                let p: Vec<&str> = l[1..].split_whitespace().collect();
                let (chave, v) = (g(&p, 0)?.to_string(), p.get(1).map(|x| x.to_lowercase()).unwrap_or_default());
                match nomes.iter().position(|x| x.0 == chave) {
                    Some(j) => nomes[j].1 = v,
                    None => nomes.push((chave, v)),
                }
                continue;
            }
            if !"LPASTB".contains(c) || l.len() < 2 || l.as_bytes()[1] != b' ' {
                continue;
            }
            let (corpo, at) = l.split_once(';').unwrap_or((l, ""));
            let p: Vec<&str> = corpo.split_whitespace().collect();
            let attr: Dic = at.split(';').next().unwrap_or("").split(',').filter(|x| !x.is_empty()).map(|x| x.split_once('=').map_or((x.to_string(), "1".to_string()), |(a, b)| (a.to_string(), b.to_string()))).collect();
            let mut item = Item { c, i, pos: true, caminho: vec![], formas: vec![], largura: 0.0, attr, furos: vec![], xy: [0.0, 0.0] };
            i += 1;
            let n = |j: usize| -> R<f64> { Ok(fl(g(&p, j)?)? * k) };
            match c {
                'L' => {
                    let (s, u) = sim(&sims, g(&p, 5)?);
                    item.pos = g(&p, 6)? == "P";
                    item.caminho = vec![[n(1)?, n(2)?], [n(3)?, n(4)?]];
                    item.largura = Self::largura(&s, u)?;
                }
                'A' => {
                    let (s, u) = sim(&sims, g(&p, 7)?);
                    item.pos = g(&p, 8)? == "P";
                    let (a, b) = ([n(1)?, n(2)?], [n(3)?, n(4)?]);
                    item.caminho = vec![a];
                    item.caminho.extend(arco(a[0], a[1], b[0], b[1], n(5)?, n(6)?, p.get(10).copied() == Some("Y")));
                    item.largura = Self::largura(&s, u)?;
                }
                'P' => {
                    let (x, y) = (n(1)?, n(2)?);
                    let (mut j, mut fator) = (3, 1.0);
                    let (s, u) = if g(&p, 3)? == "-1" {
                        j = 5;
                        fator = if p.len() > 8 { fl(g(&p, 5)?)? } else { 1.0 };
                        sim(&sims, g(&p, 4)?)
                    } else {
                        sim(&sims, g(&p, 3)?)
                    };
                    item.pos = g(&p, j + 1)? == "P";
                    let o = if p.len() > j + 3 { int(p[j + 3])? } else { 0 };
                    let (ang, esp) = if o < 8 { (o.rem_euclid(4) as f64 * 90.0, o >= 4) } else { (fl(g(&p, j + 4)?)?, o == 9) };
                    item.formas = self.simbolo(&s, u)?.iter().map(|q| por(q, x, y, ang, esp, fator)).collect();
                    item.xy = [x, y];
                    item.largura = Self::largura(&s, u)?;
                }
                'S' => {
                    item.pos = g(&p, 1)? == "P";
                    let (mut pts, mut buraco): (Vec<P>, bool) = (vec![], false);
                    for q in linhas.by_ref() {
                        let r: Vec<&str> = q.split_whitespace().collect();
                        let v = |j: usize| -> R<f64> { Ok(fl(g(&r, j)?)? * k) };
                        match r.first().copied() {
                            Some("OB") => {
                                pts = vec![[v(1)?, v(2)?]];
                                buraco = r.get(3).copied() == Some("H");
                            }
                            Some("OS") => pts.push([v(1)?, v(2)?]),
                            Some("OC") => {
                                let u = *pts.last().ok_or(Falha::Formato)?;
                                pts.extend(arco(u[0], u[1], v(1)?, v(2)?, v(3)?, v(4)?, g(&r, 5)? == "Y"));
                            }
                            Some("OE") => {
                                if pts.len() > 2 {
                                    if buraco { item.furos.push(pts.clone()) } else { item.formas.push(pts.clone()) }
                                }
                            }
                            Some("SE") => break,
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
            feitos.push(item);
        }
        Ok((feitos, nomes))
    }

    fn largura(s: &str, u: f64) -> R<f64> {
        let baixo = s.to_lowercase();
        match re_largura().captures(&baixo) {
            Some(m) => {
                let a = fl(&m[1])?;
                let b = match m.get(2) { Some(x) if !x.as_str().is_empty() => fl(x.as_str())?, _ => a };
                Ok(a.min(b) * u)
            }
            None => Ok(0.1),
        }
    }

    // ---------- montagem ----------
    fn montar(mut self) -> R<Placa> {
        let blocos = estrutura(self.a.pega("matrix/matrix").ok_or(Falha::Formato)?);
        let passos: Vec<String> = blocos.iter().filter(|b| b.0 == "STEP").map(|b| b.1.get("NAME").map(|n| n.to_lowercase()).unwrap_or_default()).collect();
        // painel repete a placa; quem tem componentes e redes é a placa
        let passo = passos.iter().find(|s| self.a.tem(&format!("steps/{s}/eda/data"))).or_else(|| passos.iter().find(|s| self.a.tem(&format!("steps/{s}/profile")))).cloned();
        let Some(passo) = passo else {
            return Err(erro!("Este ODB++ não contém a placa (pasta steps).").into());
        };
        let b = format!("steps/{passo}/");
        self.base = b.clone();
        let linha = |d: &Dic| -> R<i64> {
            match d.get("ROW").map(|s| s.as_str()) { None | Some("") => Ok(0), Some(s) => int(s) }
        };
        let mut mat: Vec<(i64, &Dic)> = vec![];
        for (tipo, d) in &blocos {
            if tipo == "LAYER" && d.get("CONTEXT").map_or(true, |c| c.eq_ignore_ascii_case("BOARD")) {
                mat.push((linha(d)?, d));
            }
        }
        mat.sort_by_key(|x| x.0);
        let tipo_de = |d: &Dic| d.get("TYPE").map(|s| s.to_uppercase()).unwrap_or_default();
        let eh_cobre = |d: &Dic| matches!(tipo_de(d).as_str(), "SIGNAL" | "POWER_GROUND" | "MIXED");
        let nome_de = |d: &Dic| d.get("NAME").cloned().ok_or(Falha::Formato);
        for (_, d) in &mat {
            let n = nome_de(d)?.to_lowercase();
            let at = attrs(self.a.pega(&format!("{b}layers/{n}/attrlist")).unwrap_or(""));
            self.at.insert(n, at);
        }
        let mut cobres = vec![];
        for (_, d) in mat.iter().filter(|x| eh_cobre(x.1)) {
            cobres.push(nome_de(d)?);
        }
        if cobres.is_empty() {
            return Err(erro!("Este ODB++ não tem camada de cobre.").into());
        }
        let primeira_de_cobre = mat.iter().filter(|x| eh_cobre(x.1)).map(|x| x.0).min().unwrap();
        let dados: Vec<(String, String, bool, bool, i64)> = mat.iter().map(|(l, d)| Ok((nome_de(d)?, tipo_de(d), eh_cobre(d), d.get("POLARITY").map_or(false, |p| p.eq_ignore_ascii_case("NEGATIVE")), *l))).collect::<R<_>>()?;
        let (camadas, esp) = self.empilhamento(&dados)?;
        let (redes, pino_de) = self.redes(&format!("{b}eda/data"))?;
        let (mut tri, mut pads, mut donos, mut malhas, mut furos, mut seri, mut tinta) = (vec![], vec![], vec![], vec![], vec![], vec![], vec![]);
        let (mut contorno, recortes) = self.perfil(&format!("{b}profile"))?;
        let vazio_r: HashMap<i64, String> = HashMap::new();
        let vazio_p: HashMap<i64, Toe> = HashMap::new();
        for (n, tipo, cobre, negativa, l) in &dados {
            let baixo = n.to_lowercase();
            let Some(t) = self.a.pega(&format!("{b}layers/{baixo}/features")).filter(|t| !t.is_empty()).map(String::from) else { continue };
            let rede = redes.get(&baixo).unwrap_or(&vazio_r);
            if *cobre {
                self.cobre(n, &t, rede, pino_de.get(&baixo).unwrap_or(&vazio_p), &mut tri, &mut pads, &mut donos, &mut malhas, *negativa, &contorno)?;
            } else if tipo == "DRILL" {
                self.furacao(n, &t, rede, &mut furos)?;
            } else if tipo == "SILK_SCREEN" {
                let lado = if *l < primeira_de_cobre { "topo" } else { "base" };
                for i in self.desenho(&t)?.0 {
                    if i.eh_traco() && i.pos {
                        seri.push((lado, i.largura.max(0.05), i.caminho));
                    } else if (i.c == 'P' || i.c == 'S') && i.pos {
                        tinta.extend(i.formas.into_iter().map(|q| (lado, q)));
                    }
                }
            }
        }
        let pecas = self.pecas(&cobres, &mut pads, &donos)?;
        if pads.is_empty() && tri.is_empty() {
            return Err(erro!("O ODB++ foi lido, mas não contém cobre. Confira a exportação.").into());
        }
        if pecas.is_empty() {
            self.avisos.push(t!("Este ODB++ não contém os componentes. Na exportação, inclua componentes e redes."));
        }
        if contorno.is_empty() {
            self.avisos.push(t!("O arquivo não informa o contorno da placa: foi adotado um retângulo em torno do cobre."));
            let xs = pads.iter().map(|p: &Pad| p.x).chain(tri.iter().map(|q: &Trilha| q.x1));
            let ys = pads.iter().map(|p| p.y).chain(tri.iter().map(|q| q.y1));
            let (x0, x1) = xs.fold((f64::MAX, f64::MIN), |a, v| (a.0.min(v), a.1.max(v)));
            let (y0, y1) = ys.fold((f64::MAX, f64::MIN), |a, v| (a.0.min(v), a.1.max(v)));
            let (x0, y0, x1, y1) = (x0 - 2.0, y0 - 2.0, x1 + 2.0, y1 + 2.0);
            contorno = vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
        }
        let info = attrs(self.a.pega("misc/info").unwrap_or(""));
        let nome = info.get("job_name").filter(|x| !x.is_empty()).cloned().unwrap_or(passo);
        Ok(Placa { nome, caminho: self.caminho, camadas, espessura: esp, contorno, trilhas: tri, pads, malhas, furos, pecas, serigrafia: seri, avisos: self.avisos, recortes, tinta, ..Default::default() })
    }

    /// Espessura em mm. A unidade varia de programa para programa: escolhe a que dá uma camada possível.
    fn medida(&self, n: &str, chave: &str) -> f64 {
        let baixo = n.to_lowercase();
        let v = match self.at.get(&baixo).and_then(|d| d.get(chave)) {
            None => 0.0,
            Some(s) => match s.trim().parse::<f64>() { Ok(v) => v, Err(_) => return 0.0 },
        };
        if !(v > 0.0) {
            return 0.0;
        }
        let mm = escala(self.a.pega(&format!("{}layers/{}/attrlist", self.base, baixo)).unwrap_or(""), self.padrao) == 1.0;
        if mm && v < 5.0 { v } else if mm { v / 1000.0 } else if v < 0.25 { v * 25.4 } else { v * 0.0254 }
    }

    fn numero_do_atributo(&self, n: &str, chave: &str) -> f64 {
        self.at.get(&n.to_lowercase()).and_then(|d| d.get(chave)).and_then(|s| s.trim().parse().ok()).unwrap_or(0.0)
    }

    /// dados: (nome, tipo, é cobre, negativa, linha) de cada camada da matriz.
    fn empilhamento(&mut self, dados: &[(String, String, bool, bool, i64)]) -> R<(Vec<Camada>, f64)> {
        let mut saida: Vec<Camada> = vec![];
        let mut falta = false;
        let mut entre: Vec<(f64, Option<f64>, String)> = vec![];
        let i0 = dados.iter().position(|d| d.2).unwrap();
        let i1 = dados.iter().rposition(|d| d.2).unwrap();
        for (n, tipo, cobre, _, _) in &dados[i0..=i1] {
            if *cobre {
                if let Some(anterior) = saida.last().map(|c| c.nome.clone()) {
                    let mut e: f64 = entre.iter().map(|x| x.0).sum();
                    // alguns programas põem a espessura do isolante na própria camada de cobre
                    if e == 0.0 {
                        e = self.medida(&anterior, ".layer_dielectric");
                    }
                    let er = entre.iter().find_map(|x| x.1);
                    falta |= e <= 0.0;
                    saida.push(Camada::isolante(format!("isolante {}", saida.len() / 2 + 1), e, Some(er.unwrap_or(4.5)), entre.first().map_or("FR4".to_string(), |x| x.2.clone())));
                    entre.clear();
                }
                let oz = self.numero_do_atributo(n, ".copper_weight");
                saida.push(Camada::cobre(n.clone(), if oz > 0.0 && oz < 12.0 { 0.035 * oz } else { 0.035 }));
            } else if tipo == "DIELECTRIC" {
                let er = self.numero_do_atributo(n, ".dielectric_constant");
                entre.push((self.medida(n, ".layer_dielectric"), if er > 1.0 { Some(er) } else { None }, n.clone()));
            }
        }
        if falta {
            let n_iso = saida.iter().filter(|c| c.tipo == "isolante").count();
            let mut total = 1.6;
            for (_, t) in self.a.lista.iter().filter(|x| x.0.ends_with("/tools")) {
                if let Some(m) = re_espessura().captures(t) {
                    let v = fl(&m[1])?;
                    if v > 0.0 {
                        total = if escala(t, self.padrao) == 25.4 { v * 0.0254 } else if v > 20.0 { v / 1000.0 } else { v };
                    }
                }
            }
            for c in saida.iter_mut().filter(|c| c.tipo == "isolante") {
                c.espessura = (total - 0.035 * (n_iso as f64 + 1.0)).max(0.1) / n_iso as f64;
            }
            self.avisos.push(t!("O arquivo não informa a espessura dos isolantes: {0} mm foram divididos igualmente, em FR4.", numero(total, 1)));
        }
        let esp = saida.iter().map(|c| c.espessura).sum();
        Ok((saida, esp))
    }

    /// {camada: {índice do desenho: rede}} e {camada: {índice: (lado, nº do componente, nº do pino)}}
    #[allow(clippy::type_complexity)]
    fn redes(&mut self, caminho: &str) -> R<(HashMap<String, HashMap<i64, String>>, HashMap<String, HashMap<i64, Toe>>)> {
        let (mut saida, mut pinos): (HashMap<String, HashMap<i64, String>>, HashMap<String, HashMap<i64, Toe>>) = (HashMap::new(), HashMap::new());
        let mut camadas: Vec<String> = vec![];
        let mut rede = String::new();
        let mut toe: Option<Toe> = None;
        let t = self.a.pega(caminho).unwrap_or("").to_string();
        for l in t.lines() {
            if l.starts_with("FID ") {
                let p: Vec<&str> = l.split_whitespace().collect();
                if p.len() > 3 && digitos(p[2]) {
                    if let Some(c) = p[2].parse::<usize>().ok().and_then(|k| camadas.get(k)) {
                        let i = int(p[3])?;
                        saida.entry(c.clone()).or_default().insert(i, rede.clone());
                        if let (Some(dono), "C") = (&toe, p[1]) {
                            pinos.entry(c.clone()).or_default().insert(i, dono.clone());
                        }
                    }
                }
            } else if l.starts_with("SNT ") {
                let p: Vec<&str> = l.split(';').next().unwrap_or("").split_whitespace().collect();
                toe = if g(&p, 1)? == "TOP" && p.len() > 4 { Some((p[2].to_string(), int(p[3])?, int(p[4])?)) } else { None };
            } else if let Some(resto) = l.strip_prefix("NET ") {
                rede = resto.split(';').next().unwrap_or("").trim().to_string();
                self.nomes_rede.push(rede.clone());
                if rede.eq_ignore_ascii_case("$NONE$") || rede.eq_ignore_ascii_case("NONE") {
                    rede.clear();
                }
                toe = None;
            } else if let Some(resto) = l.strip_prefix("LYR ") {
                camadas = resto.to_lowercase().split_whitespace().map(String::from).collect();
                self.nomes_rede.clear();
            } else if l.starts_with("PKG ") {
                break;
            }
        }
        // [(nome, [x0, y0, x1, y1])] na ordem do arquivo
        let k = escala(&t, self.padrao);
        for m in re_pkg().captures_iter(&t) {
            self.pac.push((m[1].trim().to_string(), [fl(&m[3])? * k, fl(&m[4])? * k, fl(&m[5])? * k, fl(&m[6])? * k]));
        }
        Ok((saida, pinos))
    }

    fn perfil(&mut self, caminho: &str) -> R<(Vec<P>, Vec<Vec<P>>)> {
        let Some(t) = self.a.pega(caminho).filter(|t| !t.is_empty()).map(String::from) else { return Ok((vec![], vec![])) };
        let itens = self.desenho(&t)?.0;
        let ilhas: Vec<&Vec<P>> = itens.iter().filter(|i| i.c == 'S').flat_map(|i| i.formas.iter()).collect();
        let furos: Vec<Vec<P>> = itens.iter().filter(|i| i.c == 'S').flat_map(|i| i.furos.iter().cloned()).collect();
        let maior = ilhas.iter().flat_map(|q| geo::de_contorno(q, &[])).max_by(|a, b| geo::area_do_poligono(a).partial_cmp(&geo::area_do_poligono(b)).unwrap());
        match maior {
            Some(a) => Ok((a.into_iter().next().unwrap_or_default(), furos)),
            None => Ok((vec![], vec![])),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn cobre(&mut self, n: &str, t: &str, rede: &HashMap<i64, String>, pino: &HashMap<i64, Toe>, tri: &mut Vec<Trilha>, pads: &mut Vec<Pad>, donos: &mut Vec<Option<Toe>>, malhas: &mut Vec<Malha>, negativa: bool, contorno: &[P]) -> R<()> {
        let itens = self.desenho(t)?.0;
        let malha = |r: &str, (pontos, recortes): (Vec<P>, Vec<Vec<P>>)| Malha { camada: n.to_string(), rede: r.to_string(), pontos, recortes };
        if negativa && !contorno.is_empty() {
            // plano em negativo: o desenho é o que foi tirado
            let placa = geo::de_contorno(contorno, &[]);
            let corta = geo::unir_areas(itens.iter().filter(|i| !i.vazio()).map(|i| i.area()).collect());
            let mut conta: HashMap<&str, usize> = HashMap::new();
            for v in rede.values() {
                *conta.entry(v).or_default() += 1;
            }
            let r = conta.into_iter().map(|(v, c)| (c, v)).max().map(|x| x.1.to_string()).unwrap_or_default();
            malhas.extend(poligonos(geo::diferenca(&placa, &corta)).map(|q| malha(&r, q)));
            return Ok(());
        }
        let mut novas: Vec<(String, Area)> = vec![];
        let mut corte: Vec<(usize, Area)> = vec![];
        for i in itens {
            let r = rede.get(&i.i).cloned().unwrap_or_default();
            if !i.pos {
                corte.push((novas.len(), if i.vazio() { vec![] } else { i.area() }));
            } else if i.eh_traco() {
                if i.largura > 0.0 {
                    tri.extend(i.caminho.windows(2).map(|ab| Trilha { camada: n.to_string(), rede: r.clone(), x1: ab[0][0], y1: ab[0][1], x2: ab[1][0], y2: ab[1][1], largura: i.largura }));
                }
            } else if i.c == 'P' {
                for q in i.formas {
                    pads.push(Pad { camada: n.to_string(), rede: r.clone(), x: i.xy[0], y: i.xy[1], contorno: q, peca: String::new(), pino: String::new() });
                    donos.push(pino.get(&i.i).cloned());
                }
            } else if i.c == 'S' {
                let buracos = geo::unir_areas(i.furos.iter().filter(|h| h.len() > 2).map(|h| geo::de_contorno(h, &[])).collect());
                for q in &i.formas {
                    let ilha = geo::de_contorno(q, &[]);
                    novas.push((r.clone(), if buracos.is_empty() { ilha } else { geo::diferenca(&ilha, &buracos) }));
                }
            }
        }
        let caixas: Vec<Option<[f64; 4]>> = corte.iter().map(|c| geo::limites(&c.1)).collect();
        for (k, (r, a)) in novas.into_iter().enumerate() {
            let Some(cx) = geo::limites(&a) else { continue };
            let tira: Vec<Area> = corte.iter().zip(&caixas).filter(|((j, _), c)| *j > k && c.map_or(false, |c| c[0] <= cx[2] && c[2] >= cx[0] && c[1] <= cx[3] && c[3] >= cx[1])).map(|((_, q), _)| q.clone()).collect();
            let a = if tira.is_empty() { a } else { geo::diferenca(&a, &geo::unir_areas(tira)) };
            malhas.extend(poligonos(a).map(|q| malha(&r, q)));
        }
        Ok(())
    }

    fn furacao(&mut self, n: &str, t: &str, rede: &HashMap<i64, String>, furos: &mut Vec<Furo>) -> R<()> {
        let (itens, nomes) = self.desenho(t)?;
        let qual = nomes.iter().find(|x| x.1 == ".drill").map(|x| x.0.clone());
        // a chave é a medida com uma casa decimal
        let chave = |v: f64| format!("{:.1}", v);
        let mut ferr: HashMap<String, String> = HashMap::new();
        for (_, d) in estrutura(self.a.pega(&format!("{}layers/{}/tools", self.base, n.to_lowercase())).unwrap_or("")) {
            for k in ["DRILL_SIZE", "FINISH_SIZE"] {
                if let Some(v) = d.get(k).filter(|v| !v.is_empty()) {
                    ferr.insert(chave(fl(v)?), d.get("TYPE").cloned().unwrap_or_default());
                }
            }
        }
        for i in itens {
            let r = rede.get(&i.i).cloned().unwrap_or_default();
            if i.eh_traco() && i.caminho.len() > 1 {
                let (a, b) = (i.caminho[0], i.caminho[i.caminho.len() - 1]);
                furos.push(Furo { x: (a[0] + b[0]) / 2.0, y: (a[1] + b[1]) / 2.0, diametro: i.largura, tipo: "RASGO".into(), rede: r.clone() });
            }
            if i.c != 'P' || i.largura <= 0.0 {
                continue;
            }
            let do_atributo = qual.as_ref().and_then(|q| i.attr.get(q)).and_then(|v| match v.as_str() { "0" => Some("PLATED"), "1" => Some("NONPLATED"), "2" => Some("VIA"), _ => None });
            let tipo = do_atributo.unwrap_or_else(|| match ferr.get(&chave(i.largura / 0.0254)).map(|s| s.to_uppercase()).as_deref() {
                Some("NON_PLATED") => "NONPLATED",
                Some("VIA") => "VIA",
                _ => if ferr.is_empty() { "VIA" } else { "PLATED" },
            });
            furos.push(Furo { x: i.xy[0], y: i.xy[1], diametro: i.largura, tipo: tipo.into(), rede: r });
        }
        Ok(())
    }

    fn pecas(&mut self, cobres: &[String], pads: &mut [Pad], donos: &[Option<Toe>]) -> R<Vec<Peca>> {
        let mut lista: [Vec<Comp>; 2] = [vec![], vec![]];
        for (lado, arq) in [(0, "comp_+_top"), (1, "comp_+_bot")] {
            let pasta = format!("{}layers/{}/", self.base, arq);
            let t = [format!("{pasta}components"), format!("{pasta}features")].iter().find_map(|c| self.a.pega(c).filter(|t| !t.is_empty())).unwrap_or("");
            let k = escala(t, self.padrao);
            for l in t.lines() {
                if l.starts_with("CMP ") {
                    let p: Vec<&str> = l.split(';').next().unwrap_or("").split_whitespace().collect();
                    lista[lado].push(Comp { pac: int(g(&p, 1)?)?, x: fl(g(&p, 2)?)? * k, y: fl(g(&p, 3)?)? * k, rot: fl(g(&p, 4)?)?, esp: g(&p, 5)? == "M", ref_: g(&p, 6)?.to_string(), parte: p[7..].join(" "), prp: Dic::new(), pinos: vec![], extras: Dic::new() });
                    continue;
                }
                let Some(at) = lista[lado].last_mut() else { continue };
                if l.starts_with("PRP ") {
                    if let Some(m) = re_prp().captures(l) {
                        at.prp.entry(m[1].trim().to_lowercase()).or_insert_with(|| m[2].trim().to_string());
                    }
                } else if l.starts_with("TOP ") {
                    let p: Vec<&str> = l.split(';').next().unwrap_or("").split_whitespace().collect();
                    let r = if digitos(g(&p, 6)?) { p[6].parse::<usize>().ok().and_then(|i| self.nomes_rede.get(i)).cloned().unwrap_or_default() } else { String::new() };
                    let pino = if p.len() > 8 { p[8].to_string() } else { (int(g(&p, 1)?)? + 1).to_string() };
                    let sem = r.eq_ignore_ascii_case("$NONE$") || r.eq_ignore_ascii_case("NONE");
                    at.pinos.push((fl(g(&p, 2)?)? * k, fl(g(&p, 3)?)? * k, pino, if sem { String::new() } else { r }));
                } else if l.starts_with("CPN ") || l.starts_with("DSC ") || l.starts_with("MPN ") {
                    at.extras.entry(l[..3].to_string()).or_insert_with(|| l[4..].trim().trim_matches('\'').to_string());
                }
            }
        }
        let mut saida: Vec<Peca> = vec![];
        let mut usados: HashSet<String> = HashSet::new();
        let mut dono: [Vec<String>; 2] = [vec![], vec![]];
        let tem_letra = |s: &str| s.chars().any(|c| c.is_ascii_alphabetic());
        for lado in 0..2 {
            for c in &lista[lado] {
                let (mut ref_, mut k) = (c.ref_.clone(), 2);
                while usados.contains(&ref_) {
                    ref_ = format!("{}#{}", c.ref_, k);
                    k += 1;
                }
                usados.insert(ref_.clone());
                dono[lado].push(ref_.clone());
                let (nome, cx) = usize::try_from(c.pac).ok().and_then(|i| self.pac.get(i)).map_or((String::new(), None), |x| (x.0.clone(), Some(x.1)));
                let q = &c.prp;
                let acha = |xs: &[&str]| xs.iter().find_map(|x| q.get(*x).filter(|v| !v.is_empty())).cloned().unwrap_or_default();
                let (valor, cod) = (acha(&CORPO_VALOR), acha(&CORPO_CODIGO));
                let ou = |l: &[&str]| l.iter().find(|x| !x.is_empty()).map(|x| x.to_string()).unwrap_or_default();
                let v = if re_passivo().is_match(&ref_) { ou(&[&valor, &cod]) } else { ou(&[if tem_letra(&cod) { &cod } else { "" }, &valor, &cod]) };
                let extra = |k: &str| c.extras.get(k).map(|s| s.as_str()).unwrap_or("");
                let v = ou(&[&v, extra("MPN"), &c.parte, &nome]);
                let mut vistos = HashSet::new();
                let desc: String = [q.get("description").map(|s| s.as_str()).unwrap_or(extra("DSC")), q.get("part_label").map(|s| s.as_str()).unwrap_or(""), if valor != v { &valor } else { "" }, if c.parte != v { &c.parte } else { "" }]
                    .into_iter().filter(|x| !x.is_empty() && vistos.insert(*x)).collect::<Vec<_>>().join(" · ").chars().take(200).collect();
                let corpo = cx.map(|b| por(&[[b[0], b[1]], [b[2], b[1]], [b[2], b[3]], [b[0], b[3]]], c.x, c.y, c.rot, c.esp, 1.0)).unwrap_or_default();
                let mut pinos: Vec<(String, String)> = vec![];
                for (_, _, p, r) in &c.pinos {
                    match pinos.iter_mut().find(|x| &x.0 == p) {
                        Some(x) => x.1 = r.clone(),
                        None => pinos.push((p.clone(), r.clone())),
                    }
                }
                saida.push(Peca { ref_, valor: v, encapsulamento: nome, descricao: desc, x: c.x, y: c.y, rotacao: (-c.rot).rem_euclid(360.0), lado: if lado == 1 { "base" } else { "topo" }, contorno: corpo, pinos, montada: true, ..Default::default() });
            }
        }
        // cada pad sabe o seu componente pelo eda/data; quem não sabe é achado pela posição do pino
        let cam = [&cobres[0], &cobres[cobres.len() - 1]];
        let lado_de = |l: &str| match l { "T" => Some(0), "B" => Some(1), _ => None };
        for (p, d) in pads.iter_mut().zip(donos) {
            let Some((l, i, j)) = d else { continue };
            let c = lado_de(l).and_then(|l| usize::try_from(*i).ok().and_then(|i| lista[l].get(i).map(|c| (c, &dono[l][i]))));
            let pino = c.and_then(|(c, _)| usize::try_from(*j).ok().and_then(|j| c.pinos.get(j)));
            p.peca = c.map(|x| x.1.clone()).unwrap_or_default();
            p.pino = pino.map(|x| x.2.clone()).unwrap_or_default();
            if let (Some(x), true) = (pino, p.rede.is_empty()) {
                p.rede = x.3.clone();
            }
        }
        let com: HashSet<(String, String)> = pads.iter().filter(|p| !p.peca.is_empty()).map(|p| (p.peca.clone(), p.pino.clone())).collect();
        for l in 0..2 {
            let alvo: Vec<usize> = (0..pads.len()).filter(|k| &pads[*k].camada == cam[l] && pads[*k].peca.is_empty() && pads[*k].contorno.len() > 2).collect();
            if alvo.is_empty() {
                continue;
            }
            let caixas: Vec<[f64; 4]> = alvo.iter().map(|k| geo::limites_de_pontos(pads[*k].contorno.iter()).unwrap()).collect();
            // grade para achar depressa os pads perto de um ponto
            let passo = 2.0;
            let mut grade: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
            for (n, c) in caixas.iter().enumerate() {
                for gx in (c[0] / passo).floor() as i64..=(c[2] / passo).floor() as i64 {
                    for gy in (c[1] / passo).floor() as i64..=(c[3] / passo).floor() as i64 {
                        grade.entry((gx, gy)).or_default().push(n);
                    }
                }
            }
            for (i, c) in lista[l].iter().enumerate() {
                for (x, y, pino, r) in &c.pinos {
                    if com.contains(&(dono[l][i].clone(), pino.clone())) {
                        continue;
                    }
                    let Some(perto) = grade.get(&((x / passo).floor() as i64, (y / passo).floor() as i64)) else { continue };
                    for n in perto {
                        let (cx, p) = (caixas[*n], &mut pads[alvo[*n]]);
                        if *x < cx[0] || *x > cx[2] || *y < cx[1] || *y > cx[3] || !p.peca.is_empty() || !(p.rede.is_empty() || r.is_empty() || &p.rede == r) || !geo::dentro_do_anel([*x, *y], &p.contorno) {
                            continue;
                        }
                        p.peca = dono[l][i].clone();
                        p.pino = pino.clone();
                        if p.rede.is_empty() {
                            p.rede = r.clone();
                        }
                        break;
                    }
                }
            }
        }
        Ok(saida)
    }
}
