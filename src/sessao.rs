//! A placa aberta, o esquema e o que os painéis pedem. Não depende da janela. Nada aqui grava no projeto.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde_json::{json, Map, Value};

use crate::cobre::{self, Chave};
use crate::erro::Res;
use crate::esquema::{self, ordem};
use crate::geo::{self, Area};
use crate::modelo::Placa;
use crate::pecas::Catalogo;
use crate::{abrir, dados, erro, idioma, t};

/// Cada painel flutuante: posição em fração do espaço livre da área de trabalho (-1 = lugar de fábrica), aberto ou fechado, inteiro ou recolhido.
pub const PAINEIS: [&str; 2] = ["dados", "camadas"];
pub const CORES: [&str; 5] = ["azul", "verde", "preta", "vermelha", "branca"];

pub fn pasta_dados() -> PathBuf {
    let casa = || std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from).unwrap_or_default();
    let base = if cfg!(windows) { std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(casa) } else { std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).unwrap_or_else(|| casa().join(".config")) };
    base.join("BordAnalizer3D")
}

/// A placa lida, com o cobre unido e o catálogo.
pub struct Aberta {
    pub placa: Placa,
    pub cobre: BTreeMap<Chave, Area>,
    pub cat: Catalogo,
}

#[derive(Default)]
struct Estado {
    aberta: Option<Arc<Aberta>>,
    arqs_esquema: Vec<String>,
    nomes_esquema: Map<String, Value>,
}

pub struct Sessao {
    pub pasta: PathBuf,
    pub tmp: PathBuf,
    estado: Mutex<Estado>,
}

impl Drop for Sessao {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.tmp);
    }
}

fn inteiro(caminho: &str) -> String {
    std::path::absolute(caminho).map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|_| caminho.to_string())
}

fn base_do_nome(caminho: &str) -> String {
    Path::new(caminho).file_stem().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default()
}

fn ler_json(arquivo: &Path) -> Option<Value> {
    serde_json::from_slice(&std::fs::read(arquivo).ok()?).ok()
}

fn gravar(arquivo: &Path, obj: &Value) -> std::io::Result<()> {
    if let Some(p) = arquivo.parent() {
        std::fs::create_dir_all(p)?;
    }
    let tmp = arquivo.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(obj).unwrap_or_default())?;
    std::fs::rename(tmp, arquivo)
}

impl Sessao {
    pub fn nova(pasta: Option<PathBuf>) -> Self {
        let tmp = abrir::pasta_nova(&std::env::temp_dir().join("bordanalizer").to_string_lossy()).unwrap_or_else(|_| std::env::temp_dir());
        Sessao { pasta: pasta.unwrap_or_else(pasta_dados), tmp, estado: Mutex::new(Estado::default()) }
    }

    pub fn aberta(&self) -> Option<Arc<Aberta>> {
        self.estado.lock().unwrap().aberta.clone()
    }

    fn com_placa(&self) -> Res<Arc<Aberta>> {
        self.aberta().ok_or_else(|| erro!("Nenhuma placa aberta."))
    }

    pub fn arquivos_do_esquema(&self) -> Vec<String> {
        self.estado.lock().unwrap().arqs_esquema.clone()
    }

    // ---------- placa ----------
    pub fn abrir(&self, caminho: &str, avisar: &dyn Fn(String)) -> Res<Arc<Aberta>> {
        let caminho = inteiro(caminho);
        avisar(t!("Lendo o arquivo…"));
        let placa = abrir::abrir_placa(&caminho, &self.tmp.to_string_lossy(), avisar)?;
        avisar(t!("Juntando o cobre de {0} redes…", placa.redes().len()));
        let cobre = cobre::unir(&placa);
        let cat = Catalogo::novo(&placa);
        let aberta = Arc::new(Aberta { placa, cobre, cat });
        *self.estado.lock().unwrap() = Estado { aberta: Some(aberta.clone()), ..Default::default() };
        self.recente(&caminho);
        Ok(aberta)
    }

    pub fn resumo(&self) -> Res<Value> {
        let a = self.com_placa()?;
        let p = &a.placa;
        let b = geo::limites_de_pontos(p.contorno.iter()).unwrap_or([0.0; 4]);
        let mut pecas: Vec<(&str, &str)> = p.pecas.iter().filter(|q| !q.pinos.is_empty() || !q.valor.is_empty()).map(|q| (q.ref_.as_str(), q.valor.as_str())).collect();
        pecas.sort_by_key(|k| ordem(k.0));
        let arred = |v: f64, k: f64| (v * k).round() / k;
        Ok(json!({
            "nome": p.nome, "caminho": p.caminho, "largura": arred(b[2] - b[0], 100.0), "altura": arred(b[3] - b[1], 100.0), "espessura": arred(p.espessura, 1000.0),
            "camadas": p.nomes_dos_cobres(), "pecas": pecas, "redes": p.redes(), "avisos": p.avisos,
        }))
    }

    pub fn peca(&self, ref_: &str) -> Res<Value> {
        let a = self.com_placa()?;
        let e = self.estado.lock().unwrap();
        dados::componente(&a.placa, &a.cat, ref_, e.nomes_esquema.get(ref_).and_then(|v| v.as_object())).ok_or_else(|| erro!("O componente {0} não está nesta placa.", ref_))
    }

    pub fn rede(&self, rede: &str, clique: Option<(f64, f64, &str)>) -> Res<Value> {
        let a = self.com_placa()?;
        let mut d = dados::rede(&a.placa, &a.cat, rede, clique);
        // o nome do pino pode estar só no esquema
        let e = self.estado.lock().unwrap();
        for l in d["ligacoes"].as_array_mut().into_iter().flatten() {
            let Some(extra) = l["ref"].as_str().and_then(|r| e.nomes_esquema.get(r)).cloned() else { continue };
            for q in l["pinos"].as_array_mut().into_iter().flatten() {
                if q["nome"].as_str().map_or(true, |n| n.is_empty()) {
                    q["nome"] = q["n"].as_str().and_then(|n| extra.get(n)).cloned().unwrap_or(json!(""));
                }
            }
        }
        Ok(d)
    }

    // ---------- esquema ----------
    fn guardados(&self) -> Map<String, Value> {
        match ler_json(&self.pasta.join("esquemas.json")) {
            Some(Value::Object(m)) => m,
            _ => Map::new(),
        }
    }

    /// Esquema da placa aberta, já cruzado com ela. None quando não há arquivo. O caminho escolhido à mão fica guardado.
    pub fn esquema(&self, caminho: &str) -> Res<Option<Value>> {
        let a = self.com_placa()?;
        let placa = &a.placa;
        let guardado = self.guardados().get(&placa.caminho).and_then(|v| v.as_str()).unwrap_or("").to_string();
        let da_placa = if placa.local.is_empty() { &placa.caminho } else { &placa.local };
        let arq = if !caminho.is_empty() {
            Some(caminho.to_string())
        } else if !guardado.is_empty() && Path::new(&guardado).is_file() {
            Some(guardado.clone())
        } else {
            esquema::achar(da_placa)
        };
        let Some(arq) = arq else {
            self.estado.lock().unwrap().arqs_esquema.clear();
            return Ok(None);
        };
        let mut e = esquema::ler_esquema(&arq, Some(placa))?;
        let mut d = e.montar(placa);
        if d["estranho"] == true && (!caminho.is_empty() || guardado.is_empty()) {
            // esquema de outro projeto que estava na mesma pasta
            if caminho.is_empty() && base_do_nome(&arq) != base_do_nome(da_placa) {
                self.estado.lock().unwrap().arqs_esquema.clear();
                return Ok(None);
            }
            return Err(erro!("O esquema {0} não corresponde a esta placa.", esquema::nome_de(&arq)));
        }
        let mut estado = self.estado.lock().unwrap();
        if !estado.aberta.as_ref().map_or(false, |x| Arc::ptr_eq(x, &a)) {
            return Err(erro!("A placa foi trocada durante a leitura do esquema."));
        }
        estado.arqs_esquema = e.arquivos.clone();
        estado.nomes_esquema = match d.as_object_mut().and_then(|o| o.remove("nomes_pinos")) {
            Some(Value::Object(m)) => m,
            _ => Map::new(),
        };
        drop(estado);
        if !caminho.is_empty() {
            let mut g = self.guardados();
            g.shift_remove(&placa.caminho);
            g.insert(placa.caminho.clone(), json!(inteiro(caminho)));
            let pular = g.len().saturating_sub(200);
            let _ = gravar(&self.pasta.join("esquemas.json"), &Value::Object(g.into_iter().skip(pular).collect()));
        }
        Ok(Some(d))
    }

    // ---------- o que fica guardado ----------
    /// O que vale para todas as placas: idioma, escala e como a pessoa deixou a tela.
    pub fn opcoes(&self, mudar: Option<&Map<String, Value>>) -> Value {
        let arq = self.pasta.join("opcoes.json");
        let mut op = json!({"idioma": "", "escala": 1.0, "esquema": true, "divisoria": 0.45, "cor": "azul", "paineis": {}});
        let mesmo_tipo = |a: &Value, b: &Value| a.is_number() && b.is_number() || std::mem::discriminant(a) == std::mem::discriminant(b) && !a.is_number();
        let aplicar = |op: &mut Value, novo: &Map<String, Value>| {
            for (k, v) in novo {
                if op.get(k).map_or(false, |atual| mesmo_tipo(atual, v)) {
                    op[k] = v.clone();
                }
            }
        };
        if let Some(Value::Object(lido)) = ler_json(&arq) {
            aplicar(&mut op, &lido);
        }
        op["escala"] = json!(op["escala"].as_f64().unwrap_or(1.0).clamp(0.6, 2.0));
        if idioma::valido(op["idioma"].as_str().unwrap_or("")).is_none() {
            op["idioma"] = json!(idioma::do_sistema());
        }
        if let Some(m) = mudar.filter(|m| !m.is_empty()) {
            aplicar(&mut op, m);
            let _ = gravar(&arq, &op);
        }
        // painel que nunca foi mexido, ou guardado com defeito, fica no lugar de fábrica
        let mut limpo = Map::new();
        for nome in PAINEIS {
            let g = &op["paineis"][nome];
            let mut p = Map::new();
            for k in ["x", "y"] {
                p.insert(k.into(), json!(g[k].as_f64().unwrap_or(-1.0)));
            }
            p.insert("aberto".into(), json!(g["aberto"].as_bool().unwrap_or(true)));
            p.insert("recolhido".into(), json!(g["recolhido"].as_bool().unwrap_or(false)));
            for k in ["w", "h"] {
                if let Some(v) = g[k].as_f64().filter(|v| (120.0..=4000.0).contains(v)) {
                    p.insert(k.into(), json!(v));
                }
            }
            limpo.insert(nome.into(), Value::Object(p));
        }
        op["paineis"] = Value::Object(limpo);
        op
    }

    pub fn recentes(&self) -> Vec<String> {
        match ler_json(&self.pasta.join("recentes.json")) {
            Some(Value::Array(l)) => l.iter().filter_map(|c| c.as_str()).filter(|c| Path::new(c).exists()).take(6).map(String::from).collect(),
            _ => vec![],
        }
    }

    fn recente(&self, caminho: &str) {
        let lista: Vec<String> = std::iter::once(caminho.to_string()).chain(self.recentes().into_iter().filter(|c| c != caminho).take(5)).collect();
        let _ = gravar(&self.pasta.join("recentes.json"), &json!(lista));
    }
}
