//! O que a tela pede ao programa. Só há leitura da placa e do esquema: nenhum pedido altera os arquivos do projeto.
//!
//! A tela é uma página (HTML e three.js) e conversa por HTTP: pedidos em POST /api/pedir/<nome>, avisos em GET /api/eventos,
//! e os arquivos grandes (cena 3D, esquema, modelos) em GET /tmp/<nome>. Na janela do programa esses endereços são atendidos
//! direto, sem rede; no modo navegador, por um servidor que só escuta no próprio computador.

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, Weak};
use std::time::{Duration, Instant};

use base64::Engine;
use serde_json::{json, Map, Value};

use crate::erro::{Erro, Res};
use crate::modelos::{biblioteca_padrao, Modelos};
use crate::sessao::{Sessao, CORES, PAINEIS};
use crate::{abrir, cena, erro, esquema, idioma, registro, t};

pub const NOME: &str = "BordAnalizer3D";
pub const VERSAO: &str = env!("CARGO_PKG_VERSION");

// os arquivos da tela, em gzip: (nome, bloco comprimido, tamanho original). Gerado por build.rs.
include!(concat!(env!("OUT_DIR"), "/web.rs"));

fn da_tela(nome: &str) -> Option<&'static (&'static str, &'static [u8], usize)> {
    WEB.iter().find(|a| a.0 == nome)
}

fn descomprimir(bloco: &[u8], tamanho: usize) -> Vec<u8> {
    use std::io::Read;
    let mut saida = Vec::with_capacity(tamanho);
    let _ = flate2::read::GzDecoder::new(bloco).read_to_end(&mut saida);
    saida
}

/// O que só a janela do programa sabe fazer.
pub trait Nativo: Send + Sync {
    /// Janela de escolher arquivo. None quando a pessoa cancela.
    fn escolher(&self, titulo: &str, filtros: &[(String, Vec<String>)], pasta: Option<&str>) -> Option<String>;
    fn zoom(&self, fator: f64);
}

pub struct Resposta {
    pub estado: u16,
    pub tipo: &'static str,
    pub corpo: Vec<u8>,
    /// o corpo está em gzip e vai assim para o navegador
    pub gzip: bool,
}

impl Resposta {
    fn json(v: &Value) -> Self {
        Resposta { estado: 200, tipo: "application/json; charset=utf-8", corpo: serde_json::to_vec(v).unwrap_or_default(), gzip: false }
    }
    fn falta() -> Self {
        Resposta { estado: 404, tipo: "text/plain; charset=utf-8", corpo: b"nao encontrado".to_vec(), gzip: false }
    }
    fn recusa() -> Self {
        Resposta { estado: 403, tipo: "text/plain; charset=utf-8", corpo: b"recusado".to_vec(), gzip: false }
    }
}

fn tipo_do_arquivo(nome: &str) -> &'static str {
    match nome.rsplit('.').next().unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "wasm" => "application/wasm",
        "ttf" => "font/ttf",
        "ico" => "image/x-icon",
        "txt" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

#[derive(Default)]
struct Fila {
    n: u64,
    itens: VecDeque<(u64, &'static str, Value)>,
}

/// Marca de um arquivo no disco: (caminho, data, tamanho).
type Marca = (String, u128, u64);

fn marca(caminho: &str) -> Option<Marca> {
    let e = std::fs::metadata(caminho).ok()?;
    Some((caminho.to_string(), e.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_nanos(), e.len()))
}

#[derive(Default)]
struct Vigia {
    visto: Option<Marca>,
    novo: Option<Marca>,
    visto_e: Vec<Marca>,
    novo_e: Option<Vec<Marca>>,
}

pub struct Ponte {
    pub s: Sessao,
    pub chave: String,
    primeiro: Mutex<String>,
    pasta: PathBuf,
    fila: Mutex<Fila>,
    sinal: Condvar,
    modelos: Mutex<Option<Modelos>>,
    passos: Mutex<Vec<String>>,
    nativo: Mutex<Option<Arc<dyn Nativo>>>,
    contato: Mutex<Option<Instant>>,
    vez: AtomicU64,
    /// o que foi preparado para a tela e ela ainda não buscou
    prontos: Mutex<HashMap<String, Vec<u8>>>,
}

impl Ponte {
    pub fn nova(sessao: Sessao, abrir: String, chave: String) -> Arc<Self> {
        let pasta = sessao.tmp.join("tela");
        let _ = std::fs::create_dir_all(&pasta);
        let p = Arc::new(Ponte { s: sessao, chave, primeiro: Mutex::new(abrir), pasta, fila: Mutex::default(), sinal: Condvar::new(), modelos: Mutex::new(None), passos: Mutex::default(), nativo: Mutex::new(None), contato: Mutex::new(None), vez: AtomicU64::new(1), prontos: Mutex::default() });
        Self::vigiar(Arc::downgrade(&p));
        p
    }

    #[cfg_attr(not(feature = "janela"), allow(dead_code))]
    pub fn com_nativo(&self, n: Arc<dyn Nativo>) {
        *self.nativo.lock().unwrap() = Some(n);
    }

    fn nativo(&self) -> Option<Arc<dyn Nativo>> {
        self.nativo.lock().unwrap().clone()
    }

    /// Há quanto tempo a tela não fala com o programa. None enquanto ela ainda não falou.
    pub fn silencio(&self) -> Option<Duration> {
        self.contato.lock().unwrap().map(|t| t.elapsed())
    }

    // ---------- avisos para a tela ----------
    pub fn emitir(&self, tipo: &'static str, dado: Value) {
        let mut f = self.fila.lock().unwrap();
        f.n += 1;
        let n = f.n;
        f.itens.push_back((n, tipo, dado));
        while f.itens.len() > 200 {
            f.itens.pop_front();
        }
        self.sinal.notify_all();
    }

    fn eventos(&self, desde: u64, espera: Duration) -> Value {
        let f = self.fila.lock().unwrap();
        let (f, _) = self.sinal.wait_timeout_while(f, espera, |f| f.n <= desde).unwrap();
        json!({"n": f.n, "eventos": f.itens.iter().filter(|x| x.0 > desde).map(|x| json!({"tipo": x.1, "dado": x.2})).collect::<Vec<_>>()})
    }

    /// Olha de tempos em tempos se a placa ou o esquema foram salvos de novo no programa de origem.
    fn vigiar(fraca: Weak<Ponte>) {
        std::thread::spawn(move || {
            let mut v = Vigia::default();
            loop {
                std::thread::sleep(Duration::from_millis(1500));
                let Some(p) = fraca.upgrade() else { return };
                p.olhar(&mut v);
            }
        });
    }

    fn olhar(&self, v: &mut Vigia) {
        // esquema: todos os arquivos das folhas
        let marcas: Option<Vec<Marca>> = self.s.arquivos_do_esquema().iter().map(|a| marca(a)).collect();
        if let Some(m) = marcas {
            // None: um arquivo está no meio da gravação
            let mesmos = m.len() == v.visto_e.len() && m.iter().zip(&v.visto_e).all(|(a, b)| a.0 == b.0);
            if m.is_empty() || v.visto_e.is_empty() || !mesmos {
                v.visto_e = m;
                v.novo_e = None;
            } else if m == v.visto_e {
                v.novo_e = None;
            } else if v.novo_e.as_ref() == Some(&m) {
                v.visto_e = m;
                v.novo_e = None;
                self.emitir("esquema_mudou", Value::Null);
            } else {
                v.novo_e = Some(m);
            }
        }
        let m = self.s.aberta().and_then(|a| marca(&a.placa.caminho));
        match m {
            None => v.novo = None,
            Some(m) if Some(&m) == v.visto.as_ref() => v.novo = None,
            Some(m) if v.visto.as_ref().map_or(true, |x| x.0 != m.0) => v.visto = Some(m),
            // parou de mudar: o programa de origem terminou de salvar
            Some(m) if Some(&m) == v.novo.as_ref() => {
                let caminho = m.0.clone();
                v.visto = Some(m);
                v.novo = None;
                self.emitir("mudou", json!(caminho));
            }
            Some(m) => v.novo = Some(m),
        }
    }

    // ---------- endereços ----------
    /// Atende um endereço da tela. `chave` é o cabeçalho X-Bord do pedido.
    pub fn responder(&self, metodo: &str, endereco: &str, chave: Option<&str>, corpo: &[u8]) -> Resposta {
        let (caminho, consulta) = endereco.split_once('?').unwrap_or((endereco, ""));
        let caminho = caminho.trim_start_matches('/');
        let protegido = caminho.starts_with("api/") || caminho.starts_with("tmp/") || caminho.starts_with("step/");
        if protegido {
            if chave != Some(self.chave.as_str()) {
                return Resposta::recusa();
            }
            *self.contato.lock().unwrap() = Some(Instant::now());
        }
        if let Some(nome) = caminho.strip_prefix("api/pedir/") {
            if metodo != "POST" {
                return Resposta::recusa();
            }
            let args: Value = if corpo.is_empty() { json!({}) } else { serde_json::from_slice(corpo).unwrap_or(json!({})) };
            return Resposta::json(&match self.pedir(nome, &args) {
                Ok(r) => json!({"ok": true, "r": r}),
                Err(e) => json!({"ok": false, "erro": e.0}),
            });
        }
        if caminho == "api/eventos" {
            let n = consulta.split('&').find_map(|x| x.strip_prefix("n=")).and_then(|x| x.parse().ok()).unwrap_or(0);
            return Resposta::json(&self.eventos(n, Duration::from_secs(20)));
        }
        if let Some(nome) = caminho.strip_prefix("tmp/") {
            // só os arquivos que o programa preparou para a tela
            if nome.contains(['/', '\\']) || nome.contains("..") {
                return Resposta::recusa();
            }
            // a tela busca uma vez só: o bloco sai da memória ao ser entregue
            if let Some(b) = self.prontos.lock().unwrap().remove(nome) {
                return Resposta { estado: 200, tipo: tipo_do_arquivo(nome), corpo: b, gzip: false };
            }
            return match std::fs::read(self.pasta.join(nome)) {
                Ok(b) => Resposta { estado: 200, tipo: tipo_do_arquivo(nome), corpo: b, gzip: false },
                Err(_) => Resposta::falta(),
            };
        }
        if let Some(i) = caminho.strip_prefix("step/") {
            // modelos STEP que a própria placa pediu, pelo número
            let arq = i.parse::<usize>().ok().and_then(|i| self.passos.lock().unwrap().get(i).cloned());
            return match arq.and_then(|a| std::fs::read(a).ok()) {
                Some(b) => Resposta { estado: 200, tipo: "application/octet-stream", corpo: b, gzip: false },
                None => Resposta::falta(),
            };
        }
        let nome = if caminho.is_empty() { "index.html" } else { caminho };
        match da_tela(nome) {
            // a página leva a chave desta execução: é a única que o programa descomprime
            Some(f) if nome == "index.html" => Resposta { estado: 200, tipo: tipo_do_arquivo(nome), corpo: String::from_utf8_lossy(&descomprimir(f.1, f.2)).replace("__CHAVE__", &self.chave).into_bytes(), gzip: false },
            Some(f) => Resposta { estado: 200, tipo: tipo_do_arquivo(nome), corpo: f.1.to_vec(), gzip: true },
            None => Resposta::falta(),
        }
    }

    /// Os arquivos da tela estão dentro do executável?
    pub fn tela_inteira() -> Result<(), String> {
        for a in ["index.html", "app.js", "estilo.css", "fontes/Inter-500.ttf", "icone.ico", "occt-import-js.wasm"] {
            if da_tela(a).map_or(0, |f| descomprimir(f.1, f.2).len()) < 500 {
                return Err(a.to_string());
            }
        }
        Ok(())
    }

    /// Guarda na memória o que a tela vai buscar em seguida e devolve o endereço.
    fn para_tela(&self, nome: &str, dado: Vec<u8>) -> Res<String> {
        self.prontos.lock().unwrap().insert(nome.to_string(), dado);
        Ok(format!("/tmp/{nome}?v={}", self.vez.fetch_add(1, Ordering::Relaxed)))
    }

    // ---------- pedidos da tela ----------
    pub fn pedir(&self, metodo: &str, a: &Value) -> Res<Value> {
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.atender(metodo, a)));
        match r {
            Ok(r) => r,
            // a tela precisa saber que falhou, em vez de esperar para sempre
            Err(_) => Err(erro!("Ocorreu um erro interno. O arquivo da placa não foi alterado.")),
        }
    }

    fn recentes(&self) -> Value {
        json!(self.s.recentes().iter().map(|c| json!({"caminho": c, "nome": esquema::nome_de(c)})).collect::<Vec<_>>())
    }

    fn atender(&self, metodo: &str, a: &Value) -> Res<Value> {
        let texto = |k: &str| a[k].as_str().unwrap_or("");
        match metodo {
            "inicio" => {
                let op = self.s.opcoes(None);
                Ok(json!({"recentes": self.recentes(), "abrir": std::mem::take(&mut *self.primeiro.lock().unwrap()), "opcoes": op, "catalogo": idioma::catalogo(idioma::atual()), "versao": VERSAO}))
            }
            "recentes" => Ok(json!({"recentes": self.recentes()})),
            "idioma" => {
                idioma::escolher(texto("idioma_"));
                let op = self.s.opcoes(Some(&Map::from_iter([("idioma".to_string(), json!(idioma::atual()))])));
                Ok(json!({"opcoes": op, "catalogo": idioma::catalogo(idioma::atual())}))
            }
            "escala" => {
                let v = a["valor"].as_f64().unwrap_or(1.0).clamp(0.6, 2.0);
                if let Some(n) = self.nativo() {
                    n.zoom(v);
                }
                Ok(self.s.opcoes(Some(&Map::from_iter([("escala".to_string(), json!(v))]))))
            }
            "guardar" => {
                // como a pessoa deixou a tela, para a próxima abertura
                let mut m = Map::new();
                if let Some(v) = a["esquema"].as_bool() {
                    m.insert("esquema".into(), json!(v));
                }
                if let Some(v) = a["divisoria"].as_f64() {
                    m.insert("divisoria".into(), json!(v.clamp(0.2, 0.8)));
                }
                if let Some(c) = a["cor"].as_str().filter(|c| CORES.contains(c)) {
                    m.insert("cor".into(), json!(c));
                }
                if let Some(novos) = a["paineis"].as_object() {
                    let mut p = self.s.opcoes(None)["paineis"].as_object().cloned().unwrap_or_default();
                    for (k, v) in novos.iter().filter(|(k, v)| PAINEIS.contains(&k.as_str()) && v.is_object()) {
                        p.insert(k.clone(), v.clone());
                    }
                    m.insert("paineis".into(), Value::Object(p));
                }
                self.s.opcoes(Some(&m));
                Ok(json!({}))
            }
            "registrar" => {
                registro::escrever(&format!("[tela] {}", texto("texto").chars().take(300).collect::<String>()));
                Ok(json!({}))
            }
            "abrir" => {
                let mut caminho = texto("caminho").to_string();
                if caminho.is_empty() {
                    let filtros: Vec<(String, Vec<String>)> = abrir::FILTRO.iter().map(|(n, e)| (t!(n), e.iter().map(|x| x.to_string()).collect())).chain([(t!("Todos"), vec!["*".to_string()])]).collect();
                    match self.nativo().and_then(|n| n.escolher(&t!("Abrir placa"), &filtros, None)) {
                        Some(c) => caminho = c,
                        None => return Ok(json!({"cancelado": true})),
                    }
                }
                let t0 = Instant::now();
                let aberta = self.s.abrir(&caminho, &|t| self.emitir("andamento", json!(t)))?;
                let ler = t0.elapsed().as_millis() as u64;
                self.emitir("andamento", json!(t!("Preparando o 3D…")));
                // a cena vai num arquivo binário, já em triângulos, e não dentro da resposta
                let c = cena::montar(&aberta.placa, &aberta.cobre).binario();
                let cena = t0.elapsed().as_millis() as u64 - ler;
                Ok(json!({"resumo": self.s.resumo()?, "cena": self.para_tela("cena.bin", c)?, "ms": {"ler": ler, "cena": cena}}))
            }
            "esquema" => {
                // desenho do esquema, por arquivo como a cena; sem esquema ao lado da placa, `url` vem vazia
                let mut caminho = String::new();
                if a["escolher"].as_bool() == Some(true) {
                    let pasta = self.s.aberta().and_then(|x| std::path::Path::new(&x.placa.caminho).parent().map(|p| p.to_string_lossy().into_owned()));
                    let filtros = vec![(t!("Esquemas"), esquema::FILTRO.iter().map(|x| x.to_string()).collect()), (t!("Todos"), vec!["*".to_string()])];
                    match self.nativo().and_then(|n| n.escolher(&t!("Abrir esquema"), &filtros, pasta.as_deref())) {
                        Some(c) => caminho = c,
                        None => return Ok(json!({"cancelado": true})),
                    }
                }
                match self.s.esquema(&caminho)? {
                    Some(d) => Ok(json!({"url": self.para_tela("esquema.json", serde_json::to_vec(&d).unwrap_or_default())?})),
                    None => Ok(json!({"url": ""})),
                }
            }
            "pecas_3d" => {
                let aberta = self.s.aberta().ok_or_else(|| erro!("Nenhuma placa aberta."))?;
                let mut m = Modelos::novo(&self.s.pasta, &self.pasta, biblioteca_padrao(), None);
                let p = m.preparar(&aberta.placa).map_err(|e| Erro(abrir::motivo(&e)))?;
                let mut passos = self.passos.lock().unwrap();
                let converter: Vec<Value> = p.converter.iter().map(|(id, chave, arq)| {
                    passos.push(arq.clone());
                    json!({"id": id, "chave": chave, "url": format!("/step/{}", passos.len() - 1)})
                }).collect();
                *self.modelos.lock().unwrap() = Some(m);
                Ok(json!({"url": format!("/tmp/pecas3d.bin?v={}", self.vez.fetch_add(1, Ordering::Relaxed)), "prontos": p.prontos, "converter": converter, "usos": p.usos}))
            }
            "guardar_peca_3d" => {
                // sem espaço ou sem permissão: só converte de novo da próxima vez
                if let (Some(m), Ok(dado)) = (self.modelos.lock().unwrap().as_ref(), base64::engine::general_purpose::STANDARD.decode(texto("dado"))) {
                    let _ = m.guardar(texto("chave"), &dado);
                }
                Ok(json!({}))
            }
            "peca" => self.s.peca(texto("ref")),
            "rede" => {
                let clique = match (a["x"].as_f64(), a["y"].as_f64(), a["camada"].as_str()) {
                    (Some(x), Some(y), Some(c)) => Some((x, y, c)),
                    _ => None,
                };
                self.s.rede(texto("rede"), clique)
            }
            _ => Err(Erro("Pedido desconhecido.".into())),
        }
    }
}
