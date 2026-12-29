//! Textos em português, inglês, alemão e francês.
//!
//! O texto em português, com lacunas {0}, {1}…, é a chave do catálogo (`idiomas/en.json`, `de.json`, `fr.json`).
//! Os catálogos ficam dentro do executável.

use std::collections::{BTreeSet, HashMap};
use std::sync::{Mutex, OnceLock, RwLock};

pub const IDIOMAS: [(&str, &str); 4] = [("pt", "Português"), ("en", "English"), ("de", "Deutsch"), ("fr", "Français")];

static ATUAL: RwLock<&'static str> = RwLock::new("pt");
static FALTANDO: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

fn catalogos() -> &'static HashMap<&'static str, HashMap<String, String>> {
    static C: OnceLock<HashMap<&'static str, HashMap<String, String>>> = OnceLock::new();
    C.get_or_init(|| {
        let ler = |t: &str| serde_json::from_str::<HashMap<String, String>>(t).unwrap_or_default();
        HashMap::from([
            ("pt", HashMap::new()),
            ("en", ler(include_str!("../idiomas/en.json"))),
            ("de", ler(include_str!("../idiomas/de.json"))),
            ("fr", ler(include_str!("../idiomas/fr.json"))),
        ])
    })
}

pub fn atual() -> &'static str {
    *ATUAL.read().unwrap()
}

pub fn valido(i: &str) -> Option<&'static str> {
    IDIOMAS.iter().map(|x| x.0).find(|x| *x == i)
}

pub fn escolher(i: &str) {
    *ATUAL.write().unwrap() = valido(i).unwrap_or("pt");
}

pub fn catalogo(i: &str) -> &'static HashMap<String, String> {
    &catalogos()[valido(i).unwrap_or("pt")]
}

/// Idioma do sistema, quando é um dos quatro; senão inglês.
pub fn do_sistema() -> &'static str {
    let nome = sistema().to_lowercase();
    valido(nome.get(..2).unwrap_or("")).unwrap_or("en")
}

#[cfg(windows)]
fn sistema() -> String {
    extern "system" {
        fn GetUserDefaultLocaleName(nome: *mut u16, tamanho: i32) -> i32;
    }
    let mut b = [0u16; 85];
    let n = unsafe { GetUserDefaultLocaleName(b.as_mut_ptr(), b.len() as i32) };
    if n > 1 { String::from_utf16_lossy(&b[..(n - 1) as usize]) } else { String::new() }
}

#[cfg(not(windows))]
fn sistema() -> String {
    ["LC_ALL", "LC_MESSAGES", "LANG"].iter().filter_map(|v| std::env::var(v).ok()).find(|v| !v.is_empty()).unwrap_or_default()
}

fn encher(modelo: &str, args: &[String]) -> String {
    if args.is_empty() {
        return modelo.to_string();
    }
    let mut s = String::with_capacity(modelo.len() + 16);
    let b = modelo.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'{' && i + 2 < b.len() && b[i + 1].is_ascii_digit() && b[i + 2] == b'}' {
            if let Some(a) = args.get((b[i + 1] - b'0') as usize) {
                s.push_str(a);
                i += 3;
                continue;
            }
        }
        let c = modelo[i..].chars().next().unwrap();
        s.push(c);
        i += c.len_utf8();
    }
    s
}

/// Só lacunas, unidades e siglas: igual em qualquer idioma.
pub fn sem_texto(t: &str) -> bool {
    static R: OnceLock<regex::Regex> = OnceLock::new();
    let r = R.get_or_init(|| regex::Regex::new(r"\{\d\}|\b(mm|mm²|nH|pF|mV|mA|mW|V|A|W|MHz|GHz|µm|C|K|Hz|FR4|GND|CI|USB|CAN|LED|OK|KiCad|Altium|PDF|m)\b").unwrap());
    !r.replace_all(t, "").chars().any(|c| c.is_alphabetic())
}

/// Texto no idioma atual. As lacunas recebem os argumentos já como texto.
pub fn traduzir(modelo: &str, args: &[String]) -> String {
    let i = atual();
    if i == "pt" || modelo.is_empty() {
        return encher(modelo, args);
    }
    match catalogo(i).get(modelo) {
        Some(m) => encher(m, args),
        None => {
            if !sem_texto(modelo) {
                FALTANDO.lock().unwrap().insert(modelo.to_string());
            }
            encher(modelo, args)
        }
    }
}

/// Textos sem tradução encontrados em uso; os testes exigem que fique vazio.
#[cfg(test)]
pub fn faltando() -> Vec<String> {
    FALTANDO.lock().unwrap().iter().cloned().collect()
}

/// `t!("Texto com {0}", valor)`: texto no idioma atual.
#[macro_export]
macro_rules! t {
    ($m:expr $(, $a:expr)* $(,)?) => { $crate::idioma::traduzir($m, &[$(($a).to_string()),*]) };
}

/// Número com vírgula ou ponto conforme o idioma, sem zeros à direita.
pub fn numero(v: f64, casas: usize) -> String {
    let mut s = format!("{v:.casas$}");
    if s.contains('.') {
        s = s.trim_end_matches('0').trim_end_matches('.').to_string();
    }
    if s == "-0" {
        s = "0".into();
    }
    if atual() == "en" { s } else { s.replace('.', ",") }
}
