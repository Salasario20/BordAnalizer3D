//! Estruturas da placa. Tudo em milímetros, com Y para cima (como no IPC-2581).

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::OnceLock;

use crate::geo::P;

#[derive(Debug, Clone)]
pub struct Camada {
    pub nome: String,
    /// "cobre" ou "isolante"
    pub tipo: &'static str,
    pub espessura: f64,
    pub er: Option<f64>,
    pub material: String,
}

impl Camada {
    pub fn cobre(nome: impl Into<String>, espessura: f64) -> Self {
        Camada { nome: nome.into(), tipo: "cobre", espessura, er: None, material: String::new() }
    }
    pub fn isolante(nome: impl Into<String>, espessura: f64, er: Option<f64>, material: impl Into<String>) -> Self {
        Camada { nome: nome.into(), tipo: "isolante", espessura, er, material: material.into() }
    }
}

#[derive(Debug, Clone)]
pub struct Trilha {
    pub camada: String,
    pub rede: String,
    pub x1: f64,
    pub y1: f64,
    pub x2: f64,
    pub y2: f64,
    pub largura: f64,
}

#[derive(Debug, Clone)]
pub struct Pad {
    pub camada: String,
    pub rede: String,
    pub x: f64,
    pub y: f64,
    /// pontos já girados e na posição final
    pub contorno: Vec<P>,
    /// vazio quando é uma via
    pub peca: String,
    pub pino: String,
}

#[derive(Debug, Clone)]
pub struct Malha {
    pub camada: String,
    pub rede: String,
    pub pontos: Vec<P>,
    pub recortes: Vec<Vec<P>>,
}

#[derive(Debug, Clone)]
pub struct Furo {
    pub x: f64,
    pub y: f64,
    pub diametro: f64,
    /// VIA, PLATED, NONPLATED ou RASGO
    pub tipo: String,
    pub rede: String,
}

/// Modelo 3D de um componente: arquivo, deslocamento, escala e giro, como no KiCad.
#[derive(Debug, Clone)]
pub struct Modelo3d {
    pub arquivo: String,
    pub deslocamento: [f64; 3],
    pub escala: [f64; 3],
    pub giro: [f64; 3],
}

#[derive(Debug, Clone, Default)]
pub struct Peca {
    pub ref_: String,
    pub valor: String,
    pub encapsulamento: String,
    pub descricao: String,
    pub x: f64,
    pub y: f64,
    pub rotacao: f64,
    /// "topo" ou "base"
    pub lado: &'static str,
    /// retângulo ou contorno do corpo, já na posição final
    pub contorno: Vec<P>,
    /// pino -> rede, na ordem em que os pinos aparecem no arquivo
    pub pinos: Vec<(String, String)>,
    /// falso quando está marcada como DNP (não montar)
    pub montada: bool,
    pub modelos: Vec<Modelo3d>,
    /// pino -> nome no símbolo (VDD, PA3...), quando o arquivo traz
    pub nomes_pinos: HashMap<String, String>,
    /// no Altium: caminho das folhas e código do componente no esquema
    pub origem: String,
}

impl Peca {
    pub fn rede_do_pino(&self, pino: &str) -> Option<&str> {
        self.pinos.iter().find(|(p, _)| p == pino).map(|(_, r)| r.as_str())
    }
    /// Guarda a rede do pino só na primeira vez em que ele aparece.
    pub fn ligar(&mut self, pino: &str, rede: &str) {
        if !self.pinos.iter().any(|(p, _)| p == pino) {
            self.pinos.push((pino.to_string(), rede.to_string()));
        }
    }
}

#[derive(Debug, Default)]
pub struct Indices {
    pub pads_por_peca: HashMap<String, Vec<usize>>,
    pub trilhas_por_rede: HashMap<String, Vec<usize>>,
    pub pads_por_rede: HashMap<String, Vec<usize>>,
    pub malhas_por_rede: HashMap<String, Vec<usize>>,
}

#[derive(Debug, Default)]
pub struct Placa {
    pub nome: String,
    pub caminho: String,
    pub camadas: Vec<Camada>,
    pub espessura: f64,
    pub contorno: Vec<P>,
    pub trilhas: Vec<Trilha>,
    pub pads: Vec<Pad>,
    pub malhas: Vec<Malha>,
    pub furos: Vec<Furo>,
    /// referência -> componente, na ordem do arquivo
    pub pecas: Vec<Peca>,
    /// (lado, largura, pontos)
    pub serigrafia: Vec<(&'static str, f64, Vec<P>)>,
    pub avisos: Vec<String>,
    /// buracos no meio da placa
    pub recortes: Vec<Vec<P>>,
    /// áreas cheias da serigrafia: (lado, pontos)
    pub tinta: Vec<(&'static str, Vec<P>)>,
    /// onde o arquivo da placa está, quando ela veio de dentro de um .zip
    pub local: String,
    /// camadas de cobre calculadas a partir do desenho do vazio
    pub negativas: HashSet<String>,
    /// no arquivo de origem o Y cresce para baixo (KiCad); aqui dentro ele é sempre para cima
    pub y_invertido: bool,
    pub indices: OnceLock<Indices>,
    pub por_ref: OnceLock<HashMap<String, usize>>,
}

impl Placa {
    pub fn cobres(&self) -> Vec<&Camada> {
        self.camadas.iter().filter(|c| c.tipo == "cobre").collect()
    }

    pub fn nomes_dos_cobres(&self) -> Vec<String> {
        self.camadas.iter().filter(|c| c.tipo == "cobre").map(|c| c.nome.clone()).collect()
    }

    /// Nomes das redes, em ordem, sem as vazias e sem as de pinos soltos.
    pub fn redes(&self) -> Vec<String> {
        let mut nomes: BTreeSet<&str> = BTreeSet::new();
        nomes.extend(self.trilhas.iter().map(|t| t.rede.as_str()));
        nomes.extend(self.pads.iter().map(|p| p.rede.as_str()));
        nomes.extend(self.malhas.iter().map(|m| m.rede.as_str()));
        nomes.into_iter().filter(|n| !n.is_empty() && !n.to_lowercase().starts_with("unconnected")).map(String::from).collect()
    }

    pub fn peca(&self, ref_: &str) -> Option<&Peca> {
        let m = self.por_ref.get_or_init(|| self.pecas.iter().enumerate().map(|(i, p)| (p.ref_.clone(), i)).collect());
        m.get(ref_).map(|&i| &self.pecas[i])
    }

    pub fn tem_peca(&self, ref_: &str) -> bool {
        self.peca(ref_).is_some()
    }

    /// Quem mexe nas listas depois de consultar tem de chamar isto.
    pub fn esquecer_indices(&mut self) {
        self.indices = OnceLock::new();
        self.por_ref = OnceLock::new();
    }

    // índices por rede e por componente: em placa grande, varrer a lista toda a cada pergunta fica lento
    fn ix(&self) -> &Indices {
        self.indices.get_or_init(|| {
            let mut ix = Indices::default();
            for (i, p) in self.pads.iter().enumerate() {
                if !p.peca.is_empty() {
                    ix.pads_por_peca.entry(p.peca.clone()).or_default().push(i);
                }
                ix.pads_por_rede.entry(p.rede.clone()).or_default().push(i);
            }
            for (i, t) in self.trilhas.iter().enumerate() {
                ix.trilhas_por_rede.entry(t.rede.clone()).or_default().push(i);
            }
            for (i, m) in self.malhas.iter().enumerate() {
                ix.malhas_por_rede.entry(m.rede.clone()).or_default().push(i);
            }
            ix
        })
    }

    pub fn trilhas_de(&self, rede: &str) -> impl Iterator<Item = &Trilha> {
        self.ix().trilhas_por_rede.get(rede).into_iter().flatten().map(|&i| &self.trilhas[i])
    }

    pub fn pads_da(&self, rede: &str) -> impl Iterator<Item = &Pad> {
        self.ix().pads_por_rede.get(rede).into_iter().flatten().map(|&i| &self.pads[i])
    }

    pub fn malhas_da(&self, rede: &str) -> impl Iterator<Item = &Malha> {
        self.ix().malhas_por_rede.get(rede).into_iter().flatten().map(|&i| &self.malhas[i])
    }

    pub fn pads_de(&self, ref_: &str) -> impl Iterator<Item = &Pad> {
        self.ix().pads_por_peca.get(ref_).into_iter().flatten().map(|&i| &self.pads[i])
    }
}

