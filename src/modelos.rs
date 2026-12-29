//! Modelos 3D de verdade: acha, para cada componente da placa, o modelo que ele usa no KiCad.
//!
//! De onde vem, nesta ordem:
//! 1. arquivo STEP da pasta do projeto ou do KiCad instalado (a tela converte uma vez e guarda pronto);
//! 2. biblioteca oficial do KiCad, que acompanha o programa (pecas3d.zip).
//! Se não achar, o componente continua com o desenho simples. Os arquivos são abertos só para leitura.

use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use regex::Regex;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::cena::codigo_do_chip;
use crate::modelo::{Modelo3d, Pad, Peca, Placa};

pub const FORMATO: &[u8; 4] = b"M3D1";
/// STEP maior que isso travaria a máquina da pessoa
const MAIOR: u64 = 80 * 1024 * 1024;

macro_rules! re {
    ($nome:ident, $padrao:expr) => {
        fn $nome() -> &'static Regex {
            static R: OnceLock<Regex> = OnceLock::new();
            R.get_or_init(|| Regex::new($padrao).unwrap())
        }
    };
}
re!(do_kicad, r"^\$[{(](?:KICAD(\d*)_3DMODEL_DIR|KISYS3DMOD|KICAD_USER_3DMODEL_DIR)[})][\\/](.+)$");
re!(re_versao, r"KiCad[\\/](\d+)\.(\d+)");
re!(re_ext, r"(?i)\.(step|stp|wrl|stpz)(\.gz)?$");
re!(re_eh_step, r"(?i)\.(step|stp|stpz|step\.gz)$");
re!(re_pad_mao, r"_Pad[\d.]+x[\d.]+mm|_HandSolder(ing)?\b");
re!(re_passivo, r"^(LED|FB|[RCLD])\d");
re!(re_ipc, r"(?i)^(?:RES|CAP|IND|LED|DIO)[A-Z]*?(\d{4})X");
re!(re_projeto, r"\$[{(]KIPRJMOD[})]");
re!(re_variavel, r"\$[{(](\w+)[})]");
re!(re_formas, r"([^\\/]+\.3dshapes[\\/][^\\/]+)$");

/// A biblioteca que acompanha o programa: fica ao lado do executável.
pub fn biblioteca_padrao() -> PathBuf {
    let ao_lado = std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.join("pecas3d.zip")));
    // variável vazia vale como variável ausente
    match (ao_lado, std::env::var_os("BORD_PECAS3D").filter(|v| !v.is_empty())) {
        (_, Some(v)) => PathBuf::from(v),
        (Some(p), None) => p,
        (None, None) => PathBuf::from("pecas3d.zip"),
    }
}

fn versao(pasta: &str) -> (u32, u32) {
    re_versao().captures(pasta).map_or((0, 0), |m| (m[1].parse().unwrap_or(0), m[2].parse().unwrap_or(0)))
}

/// Pastas 3dmodels dos KiCad instalados, da versão mais nova para a mais velha.
pub fn instalados() -> Vec<String> {
    let mut achadas: Vec<PathBuf> = vec![];
    if cfg!(windows) {
        let bases: HashSet<PathBuf> = [std::env::var_os("ProgramFiles").map(PathBuf::from), std::env::var_os("ProgramW6432").map(PathBuf::from), std::env::var_os("LOCALAPPDATA").map(|l| PathBuf::from(l).join("Programs"))].into_iter().flatten().collect();
        for base in bases {
            for v in std::fs::read_dir(base.join("KiCad")).into_iter().flatten().flatten() {
                achadas.push(v.path().join("share").join("kicad").join("3dmodels"));
            }
        }
    } else if cfg!(target_os = "macos") {
        achadas.push("/Applications/KiCad/KiCad.app/Contents/SharedSupport/3dmodels".into());
    } else {
        achadas.push("/usr/share/kicad/3dmodels".into());
    }
    let mut v: Vec<String> = achadas.into_iter().filter(|p| p.is_dir()).map(|p| p.to_string_lossy().into_owned()).collect();
    v.sort_by_key(|p| std::cmp::Reverse(versao(p)));
    v
}

/// Lê um arquivo de dentro do zip. A biblioteca é compactada em LZMA, que cabe em menos espaço.
fn do_zip(z: &mut zip::ZipArchive<std::fs::File>, nome: &str) -> Option<Vec<u8>> {
    let i = z.index_for_name(nome)?;
    let (metodo, tamanho) = {
        let e = z.by_index_raw(i).ok()?;
        (e.compression(), e.size())
    };
    let mut v = Vec::with_capacity(tamanho as usize);
    if matches!(metodo, zip::CompressionMethod::Stored | zip::CompressionMethod::Deflated) {
        z.by_index(i).ok()?.read_to_end(&mut v).ok()?;
        return Some(v);
    }
    // LZMA dentro de zip: 4 bytes de cabeçalho, 5 de propriedades e o fluxo, sem o campo de tamanho
    let mut bruto = vec![];
    z.by_index_raw(i).ok()?.read_to_end(&mut bruto).ok()?;
    let opcoes = lzma_rs::decompress::Options { unpacked_size: lzma_rs::decompress::UnpackedSize::UseProvided(Some(tamanho)), ..Default::default() };
    lzma_rs::lzma_decompress_with_options(&mut std::io::Cursor::new(bruto.get(4..)?), &mut v, &opcoes).ok()?;
    Some(v)
}

pub struct Biblioteca {
    zip: Option<zip::ZipArchive<std::fs::File>>,
    /// chave -> nome do arquivo dentro do zip
    indice: Vec<(String, String)>,
    onde: HashMap<String, usize>,
    por_nome: HashMap<String, String>,
}

impl Biblioteca {
    pub fn abrir(caminho: &Path) -> Self {
        let mut b = Biblioteca { zip: None, indice: vec![], onde: HashMap::new(), por_nome: HashMap::new() };
        let Some(mut z) = std::fs::File::open(caminho).ok().and_then(|a| zip::ZipArchive::new(a).ok()) else { return b };
        let Some(texto) = do_zip(&mut z, "indice.json") else { return b };
        let Ok(Value::Object(m)) = serde_json::from_slice::<Value>(&texto) else { return b };
        for (k, v) in m {
            if let Value::String(nome) = v {
                b.por_nome.insert(k.rsplit('/').next().unwrap_or(&k).to_string(), k.clone());
                b.onde.insert(k.clone(), b.indice.len());
                b.indice.push((k, nome));
            }
        }
        b.zip = Some(z);
        b
    }

    /// 'Resistor_SMD.3dshapes/R_0603_1608Metric.wrl' -> 'resistor_smd/r_0603_1608metric'
    pub fn chave(rel: &str) -> String {
        let limpo = rel.replace('\\', "/");
        let p: Vec<&str> = limpo.split('/').collect();
        let (ultimo, pastas) = p.split_last().unwrap();
        let mut partes: Vec<String> = pastas.iter().map(|x| x.strip_suffix(".3dshapes").unwrap_or(x).to_string()).collect();
        partes.push(re_ext().replace(ultimo, "").into_owned());
        partes.join("/").to_lowercase()
    }

    pub fn ler(&mut self, rel: &str) -> Option<Vec<u8>> {
        let nome = self.onde.get(&Self::chave(rel)).map(|i| self.indice[*i].1.clone())?;
        do_zip(self.zip.as_mut()?, &nome)
    }

    /// Footprint oficial sem modelo escolhido: a biblioteca usa o mesmo nome para o footprint e para o modelo.
    pub fn do_encapsulamento(&self, nome: &str) -> Option<&String> {
        let n = re_pad_mao().replace_all(nome, "").to_lowercase();
        self.por_nome.get(&nome.to_lowercase()).or_else(|| self.por_nome.get(&n))
    }

    /// Resistor, capacitor e LED de dois terminais vindos de outro programa: o tamanho está no nome e o giro sai dos pads.
    pub fn chip(&self, p: &Peca, pads: &[&Pad]) -> Option<(String, (f64, f64, f64))> {
        let r = re_passivo().captures(&p.ref_)?;
        let mut meio: Vec<(&str, (f64, f64))> = vec![];
        for q in pads {
            match meio.iter_mut().find(|x| x.0 == q.pino) {
                Some(x) => x.1 = (q.x, q.y),
                None => meio.push((&q.pino, (q.x, q.y))),
            }
        }
        if meio.len() != 2 || self.indice.is_empty() {
            return None;
        }
        let m = codigo_do_chip(&p.encapsulamento, &["01005", "0201", "0402", "0603", "0805", "1206", "1210", "1812", "2010", "2512"]);
        let tam = match re_ipc().captures(&p.encapsulamento) {
            Some(k) => Some(match &k[1] { "1005" => "0402", "1608" => "0603", "2012" | "2013" => "0805", "3216" => "1206", "3225" => "1210", "0603" => "0201", "5025" => "2010", "6332" | "6432" => "2512", "4532" => "1812", _ => return None }),
            None => m,
        }?;
        let led = format!("{} {} {} {}", p.ref_, p.valor, p.encapsulamento, p.descricao).to_lowercase().contains("led");
        let (pasta, letra) = match &r[1] { "R" => ("resistor_smd", "r"), "C" => ("capacitor_smd", "c"), "L" | "FB" => ("inductor_smd", "l"), "LED" => ("led_smd", "led"), _ => if led { ("led_smd", "led") } else { ("diode_smd", "d") } };
        let prefixo = format!("{pasta}/{letra}_{tam}_");
        let nome = self.indice.iter().map(|x| &x.0).find(|n| n.strip_prefix(&prefixo).and_then(|r| r.strip_suffix("metric")).map_or(false, |d| !d.is_empty() && d.bytes().all(|c| c.is_ascii_digit())))?;
        meio.sort_by(|a, b| a.0.cmp(b.0));
        let (a, b) = (meio[0].1, meio[1].1);
        Some((nome.clone(), ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0, (b.1 - a.1).atan2(b.0 - a.0).to_degrees())))
    }
}

/// O arquivo STEP ao lado do pedido: o KiCad antigo aponta para .wrl, mas quase sempre há um .step junto.
fn step(caminho: &str) -> Option<String> {
    let base = re_ext().replace(caminho, "").into_owned();
    std::iter::once(caminho.to_string()).chain([".step", ".stp", ".STEP", ".step.gz", ".stpz"].iter().map(|e| format!("{base}{e}"))).find(|c| re_eh_step().is_match(c) && std::fs::metadata(c).map_or(false, |m| m.is_file() && m.len() <= MAIOR))
}

/// Monta o pacote de modelos 3D de uma placa.
pub struct Modelos {
    guarda: PathBuf,
    pasta: PathBuf,
    biblioteca: PathBuf,
    kicads: Option<Vec<String>>,
    pedidos: HashSet<String>,
}

/// O que `preparar` devolve: o pacote pronto e os arquivos STEP que a tela ainda precisa converter.
pub struct Pacote {
    pub prontos: Vec<Value>,
    /// (número do modelo, chave para guardar, arquivo STEP)
    pub converter: Vec<(usize, String, String)>,
    pub usos: Vec<Value>,
}

impl Modelos {
    pub fn novo(guarda: &Path, pasta: &Path, biblioteca: PathBuf, kicads: Option<Vec<String>>) -> Self {
        Modelos { guarda: guarda.join("pecas3d"), pasta: pasta.to_path_buf(), biblioteca, kicads, pedidos: HashSet::new() }
    }

    /// (arquivo STEP ou None, nome na biblioteca ou None)
    fn achar(modelo: &str, projeto: &str, kicads: &[String]) -> (Option<String>, Option<String>) {
        if let Some(m) = do_kicad().captures(modelo) {
            let (rel, v) = (m[2].to_string(), m.get(1).map_or("", |x| x.as_str()).to_string());
            // primeiro a versão que a placa pede
            let mut ordem: Vec<&String> = kicads.iter().collect();
            ordem.sort_by_key(|p| versao(p).0.to_string() != v);
            let partes: Vec<&str> = rel.split(['\\', '/']).collect();
            let achado = ordem.iter().find_map(|p| step(&partes.iter().fold(PathBuf::from(p), |c, x| c.join(x)).to_string_lossy()));
            return (achado, Some(rel));
        }
        let c = re_projeto().replace_all(modelo, regex::NoExpand(projeto)).into_owned();
        let c = re_variavel().replace_all(&c, |x: &regex::Captures| std::env::var(&x[1]).unwrap_or_else(|_| x[0].to_string())).into_owned();
        if c.starts_with("\\\\") || c.starts_with("//") || c.contains("://") {
            return (None, None); // nada de rede: o caminho vem de dentro do arquivo
        }
        let rel = re_formas().captures(&c).map(|m| m[1].to_string());
        let inteiro = if Path::new(&c).is_absolute() { c } else { Path::new(projeto).join(&c).to_string_lossy().into_owned() };
        (step(&inteiro), rel)
    }

    fn guardado(&self, arquivo: &str) -> (String, Option<Vec<u8>>) {
        let e = std::fs::metadata(arquivo).ok();
        let tamanho = e.as_ref().map_or(0, |m| m.len());
        let nanos = e.and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos());
        let inteiro = std::path::absolute(arquivo).map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|_| arquivo.to_string());
        let normal = if cfg!(windows) { inteiro.replace('/', "\\").to_lowercase() } else { inteiro };
        let mut h = Sha256::new();
        h.update(b"M3D1|");
        h.update(format!("{normal}|{tamanho}|{nanos}").as_bytes());
        let ch: String = h.finalize().iter().take(16).map(|b| format!("{b:02x}")).collect();
        let dado = std::fs::read(self.guarda.join(format!("{ch}.bin"))).ok().filter(|b| b.starts_with(FORMATO));
        (ch, dado)
    }

    pub fn preparar(&mut self, placa: &Placa) -> std::io::Result<Pacote> {
        let projeto = std::path::absolute(&placa.caminho).ok().and_then(|p| p.parent().map(|x| x.to_string_lossy().into_owned())).unwrap_or_default();
        let kicads = self.kicads.clone().unwrap_or_else(instalados);
        let mut bib = Biblioteca::abrir(&self.biblioteca);
        let mut ids: HashMap<String, Option<usize>> = HashMap::new();
        let (mut prontos, mut converter, mut usos, mut pacote): (Vec<Value>, Vec<(usize, String, String)>, Vec<Value>, Vec<u8>) = (vec![], vec![], vec![], vec![]);
        let eh_kicad = placa.caminho.to_lowercase().ends_with(".kicad_pcb");
        let da_biblioteca = |achado: &str| vec![Modelo3d { arquivo: format!("${{KISYS3DMOD}}/{achado}"), deslocamento: [0.0; 3], escala: [1.0; 3], giro: [0.0; 3] }];
        for p in &placa.pecas {
            let mut meus: Vec<Value> = vec![];
            let mut modelos = p.modelos.clone();
            if modelos.is_empty() && !p.pinos.is_empty() && (p.lado == "topo" || eh_kicad) {
                if let Some(achado) = bib.do_encapsulamento(&p.encapsulamento) {
                    modelos = da_biblioteca(achado);
                }
            }
            let mut lugar = (p.x, p.y, p.rotacao);
            if modelos.is_empty() {
                if let Some((achado, onde)) = bib.chip(p, &placa.pads_de(&p.ref_).collect::<Vec<_>>()) {
                    modelos = da_biblioteca(&achado);
                    lugar = onde;
                }
            }
            for m in &modelos {
                if !ids.contains_key(&m.arquivo) {
                    let i = ids.len();
                    ids.insert(m.arquivo.clone(), Some(i));
                    let (arq, rel) = Self::achar(&m.arquivo, &projeto, &kicads);
                    let (ch, mut dado) = match &arq { Some(a) => self.guardado(a), None => (String::new(), None) };
                    if let (Some(a), None) = (&arq, &dado) {
                        converter.push((i, ch.clone(), self.aberto(a, &ch)?));
                        self.pedidos.insert(ch);
                    }
                    if let (None, Some(rel)) = (&dado, &rel) {
                        dado = bib.ler(rel);
                    }
                    match dado {
                        Some(d) => {
                            prontos.push(json!([i, pacote.len(), d.len()]));
                            pacote.extend(d);
                        }
                        None if arq.is_none() => {
                            ids.insert(m.arquivo.clone(), None);
                        }
                        None => {}
                    }
                }
                if let Some(id) = ids[&m.arquivo] {
                    meus.push(json!({"id": id, "d": m.deslocamento, "e": m.escala, "g": m.giro}));
                }
            }
            if !meus.is_empty() {
                usos.push(json!({"ref": p.ref_, "x": lugar.0, "y": lugar.1, "rot": lugar.2, "lado": p.lado, "modelos": meus}));
            }
        }
        let arquivo = self.pasta.join("pecas3d.bin");
        std::fs::write(&arquivo, if pacote.is_empty() { vec![0u8] } else { pacote })?;
        Ok(Pacote { prontos, converter, usos })
    }

    /// STEP compactado é aberto numa cópia na pasta temporária.
    fn aberto(&self, arq: &str, ch: &str) -> std::io::Result<String> {
        let baixo = arq.to_lowercase();
        if !baixo.ends_with(".gz") && !baixo.ends_with(".stpz") {
            return Ok(arq.to_string());
        }
        let novo = self.pasta.join(format!("{ch}.step"));
        let mut dado = vec![];
        flate2::read::MultiGzDecoder::new(std::fs::File::open(arq)?).take(MAIOR).read_to_end(&mut dado)?;
        std::fs::write(&novo, dado)?;
        Ok(novo.to_string_lossy().into_owned())
    }

    /// Guarda um modelo que a tela acabou de converter. Só aceita os que foram pedidos.
    pub fn guardar(&self, chave: &str, dado: &[u8]) -> std::io::Result<()> {
        if !self.pedidos.contains(chave) || !dado.starts_with(FORMATO) {
            return Ok(());
        }
        std::fs::create_dir_all(&self.guarda)?;
        let tmp = self.guarda.join(format!("{chave}.tmp"));
        std::fs::write(&tmp, dado)?;
        std::fs::rename(tmp, self.guarda.join(format!("{chave}.bin")))
    }
}
