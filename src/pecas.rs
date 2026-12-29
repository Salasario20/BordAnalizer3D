//! O que cada componente e cada rede é: tipo do componente, GND, alimentação ou sinal.

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use fancy_regex::Regex as RegexF;
use regex::Regex;

use crate::modelo::{Peca, Placa};

macro_rules! rx {
    ($nome:ident, $tipo:ty, $texto:expr) => {
        fn $nome() -> &'static $tipo {
            static R: OnceLock<$tipo> = OnceLock::new();
            R.get_or_init(|| <$tipo>::new($texto).unwrap())
        }
    };
}

rx!(gnd, Regex, r"(?i)^/?(A|D|P|S|C)?GND(A|D|PWR|REF)?\d*$|^/?V[SE][SE](A|D)?$|^/?EARTH$|^/?0V$");
rx!(tensao, RegexF, r"(?i)(?<![\w.])([+-]?)(\d{1,2})(?:[.,](\d{1,3})V?|V(\d{1,3})?)(?![A-Za-z0-9])");
// VDD_3V3, VCC_1V8_IO, P3V3, P3P3V: jeito comum em placa de empresa
rx!(tensao2, RegexF, r"(?i)(?:^|[_/.-])P?(\d{1,2})(?:V(\d{1,3})?|P(\d{1,3})V)(?![A-Za-z0-9])");
rx!(nao_alim, Regex, r"(?i)(?:^|[_/.-])(N?EN|ENABLE|SENSE|SNS|N?PG|PGOOD|PWRGD|OK|DET|MON|ADC|FB|CTRL|SW|LED|N?RST|FAULT|FLT|ON|OFF)\d*(?:$|[_/.-])");
// sinal com a tensão do nível lógico no nome (I2C_SCL_1V8, DATA_5V): não é alimentação
rx!(sinal, Regex, r"(?i)(?:^|[_/.-])(SCL|SDA|S?CLK|SCK|MOSI|MISO|TXD?|RXD?|CTS|RTS|DATA|DIN|DOUT|CS|INT|IRQ|MCLR|N?RESET|FEEDBACK|GPIO|IO)\d*(?:$|[_/.-])");
rx!(alim, Regex, r"(?i)^/?(\+|V(CC|DD|BUS|BAT|IN|SYS|OUT|REF|AA|IO|EE|PP|DDA|DDIO|CORE)\b|VCC|VDD|VBUS|VBAT|AVDD|DVDD|AVCC|DVCC|PWR)");
// nós internos dos conversores: têm tensão no nome, mas não alimentam nada
rx!(no_interno, Regex, r"(?i)[_/.-](SW|LX|FB|FEEDBACK|DET|MON|ADC|BS|BST|BOOT|SS|EN|PG|PGOOD|SENSE|SNS|COMP|ISET|ILIM|RT|TRK)\d*$");
rx!(vbus, RegexF, r"(?i)^VBUS(?!\d)");
rx!(conector_x, Regex, r"(?i)USB|JST|CONN|HEADER|TERMINAL|D-?SUB|RJ\d|MOLEX|SCREW|JACK|BATT");
rx!(ferrite, Regex, r"(?i)ferrite|bead|ohm|@|BLM");

fn tipos() -> &'static [(&'static str, Regex)] {
    static T: OnceLock<Vec<(&'static str, Regex)>> = OnceLock::new();
    T.get_or_init(|| {
        [
            ("esd", r"(?i)PESD|USBLC|SM[ABC]J\d|SM712|SM24CAN|TPD\dE|PRTR5|\bESD|NUP\d{4}|SP05|SRV05|CDSOT|\bTVS|P6KE|RCLAMP|ESDCAN|IP4220"),
            ("can", r"(?i)TJA1\d{3}|SN65HVD\d|MCP25[56]\d|TCAN\d|ISO105\d|SIT10\d\d|TLE\d{4}|MAX305\d|VP230"),
            ("regulador", r"(?i)TLV7\d|AMS1117|L[MD]1117|NCP1117|AZ1117|LM78|L78|78[LM]?\d\d|LM317|MIC5\d|AP2112|AP73|XC62|HT7[1358]|ME6211|LP5907|LP298|MCP170|TPS7|SPX3819|RT9\d|MCP182|TC1262|NCP71\d|NCP51\d\d\d|TPS7A|TLV7|LT176\d|LT308\d|LM29[34]\d|ADP1\d\d|NCP5\d\d"),
            ("chaveado", r"(?i)LM25\d\d|MPM?\d{4}|TPSM|LMZ|LTM\d|TPS5\d|TPS6\d|MT36\d\d|AP6\d{3}|XL\d{4}|MC34063|LMR\d|AOZ\d"),
            ("micro", r"(?i)STM32|STM8|ATMEGA|ATTINY|PIC\d|DSPIC|ESP32|ESP8266|RP20\d\d|CH32|CH55|GD32|NRF5|ATSAM|SAMD|LPC\d|MSP430|MKL\d|EFM"),
        ]
        .into_iter()
        .map(|(n, r)| (n, Regex::new(r).unwrap()))
        .collect()
    })
}

/// Nome de cada tipo, em português (a chave do catálogo de idiomas).
pub fn nome_do_tipo(t: &str) -> &'static str {
    match t {
        "esd" => "Proteção contra ESD",
        "can" => "Transceptor CAN",
        "regulador" => "Regulador de tensão",
        "chaveado" => "Conversor chaveado",
        "micro" => "Microcontrolador",
        "ci" => "Circuito integrado",
        "cristal" => "Cristal",
        "fusivel" => "Fusível",
        "conector" => "Conector",
        "resistor" => "Resistor",
        "capacitor" => "Capacitor",
        "indutor" => "Indutor ou ferrite",
        "led" => "LED",
        "diodo" => "Diodo",
        "transistor" => "Transistor",
        "chave" => "Chave ou botão",
        "teste" => "Ponto de teste",
        "mecanica" => "Peça mecânica",
        _ => "Componente",
    }
}


pub fn eh_gnd(rede: &str) -> bool {
    !rede.is_empty() && gnd().is_match(rede.trim())
}

pub fn sem_conexao(rede: &str) -> bool {
    rede.is_empty() || rede.to_lowercase().starts_with("unconnected")
}

/// +3.3V, 3V3, +5V, VBUS -> volts. None se o nome não disser.
pub fn tensao_do_nome(rede: &str) -> Option<f64> {
    if eh_gnd(rede) || rede.is_empty() {
        return None;
    }
    let n = rede.trim().trim_start_matches('/');
    let g = |c: &fancy_regex::Captures, i: usize| c.get(i).map(|m| m.as_str().to_string()).filter(|s| !s.is_empty());
    if let Ok(Some(m)) = tensao().captures(n) {
        if n.starts_with(['+', '-']) || !nao_alim().is_match(n) {
            let frac = g(&m, 3).or(g(&m, 4)).unwrap_or_else(|| "0".into());
            let v: f64 = format!("{}.{}", &m[2], frac).parse().unwrap_or(0.0);
            return Some(if &m[1] == "-" { -v } else { v });
        }
    }
    if !nao_alim().is_match(n) {
        if let Ok(Some(m)) = tensao2().captures(n) {
            let frac = g(&m, 2).or(g(&m, 3)).unwrap_or_else(|| "0".into());
            return format!("{}.{}", &m[1], frac).parse().ok();
        }
    }
    if vbus().is_match(n).unwrap_or(false) { Some(5.0) } else { None }
}

fn alimenta(rede: &str) -> bool {
    let fim = rede.rsplit('/').next().unwrap_or(rede); // "/VPP/MCLR" é o sinal MCLR da folha VPP
    alim().is_match(fim) || tensao_do_nome(rede).is_some() && !sinal().is_match(fim)
}

pub fn tipo(p: &Peca) -> &'static str {
    let ref_: String = p.ref_.chars().take_while(|c| c.is_ascii_alphabetic()).collect::<String>().to_uppercase();
    let texto = format!("{} {}", p.valor, p.encapsulamento);
    let baixo = texto.to_lowercase();
    let n = p.pinos.len();
    let energia = || p.pinos.iter().any(|(_, r)| eh_gnd(r) || alimenta(r));
    if ref_ == "TP" || p.encapsulamento.contains("TestPoint") {
        return "teste";
    }
    if matches!(ref_.as_str(), "NT" | "REF" | "H" | "MH" | "G" | "LOGO" | "FID" | "") || p.encapsulamento.contains("MountingHole") || p.encapsulamento.starts_with("LOGO") {
        return "mecanica";
    }
    match ref_.as_str() {
        "R" | "RN" | "RV" => return "resistor",
        "C" => return "capacitor",
        "L" | "FB" => return "indutor",
        "F" => return "fusivel",
        _ => {}
    }
    if ref_ == "X" && !baixo.contains("crystal") && (!(2..=4).contains(&n) || conector_x().is_match(&texto)) {
        return if n > 1 || energia() { "conector" } else { "teste" };
    }
    if matches!(ref_.as_str(), "Y" | "X" | "XTAL") || baixo.contains("crystal") {
        return "cristal";
    }
    if matches!(ref_.as_str(), "J" | "P" | "CN" | "CON" | "USB" | "XS" | "K") && n > 0 {
        // um contato só, com sinal: é ponto de teste com nome de conector
        return if n == 1 && !energia() { "teste" } else { "conector" };
    }
    if matches!(ref_.as_str(), "SW" | "S" | "BTN" | "JP") {
        return "chave";
    }
    for (nome, rx) in tipos() {
        if rx.is_match(&p.valor) {
            return nome;
        }
    }
    if matches!(ref_.as_str(), "D" | "LED") {
        return if texto.to_uppercase().contains("LED") { "led" } else { "diodo" };
    }
    if ref_ == "Q" {
        return "transistor";
    }
    if matches!(ref_.as_str(), "U" | "IC") { "ci" } else { "outro" }
}

/// Tipos dos componentes e papel das redes de uma placa.
pub struct Catalogo {
    pub tipo: HashMap<String, &'static str>,
    /// rede -> (referência, pino)
    pub na_rede: HashMap<String, Vec<(String, String)>>,
    /// rede de alimentação -> tensão sugerida pelo nome
    pub alimentacao: HashMap<String, Option<f64>>,
}

impl Catalogo {
    pub fn novo(placa: &Placa) -> Self {
        let tipo: HashMap<String, &'static str> = placa.pecas.iter().map(|p| (p.ref_.clone(), tipo(p))).collect();
        let mut na_rede: HashMap<String, Vec<(String, String)>> = HashMap::new();
        for p in &placa.pecas {
            if !p.montada {
                continue; // DNP: está no desenho, mas não vai para a placa
            }
            for (pino, rede) in &p.pinos {
                na_rede.entry(rede.clone()).or_default().push((p.ref_.clone(), pino.clone()));
            }
        }
        let mut alimentacao: HashMap<String, Option<f64>> = HashMap::new();
        for rede in placa.redes() {
            if !eh_gnd(&rede) && !no_interno().is_match(&rede) && alimenta(&rede) {
                alimentacao.insert(rede.clone(), tensao_do_nome(&rede));
            }
        }
        let mut c = Catalogo { tipo, na_rede, alimentacao };
        // do outro lado de um fusível ou ferrite, a alimentação continua sendo alimentação
        let mut mudou = true;
        while mudou {
            mudou = false;
            for p in &placa.pecas {
                let tp = c.tipo[&p.ref_];
                if tp != "fusivel" && tp != "indutor" {
                    continue;
                }
                let mut vistas = HashSet::new();
                let redes: Vec<&String> = p.pinos.iter().map(|x| &x.1).filter(|n| !eh_gnd(n) && !sem_conexao(n) && vistas.insert(n.as_str())).collect();
                if redes.len() != 2 {
                    continue;
                }
                for (a, b) in [(redes[0], redes[1]), (redes[1], redes[0])] {
                    // do outro lado do indutor de um conversor fica o nó que chaveia, que não é alimentação
                    let no_sw = tp == "indutor" && c.chaveia(placa, p, b);
                    if c.alimentacao.contains_key(a) && !c.alimentacao.contains_key(b) && !no_sw && !no_interno().is_match(b) {
                        let v = c.alimentacao[a];
                        c.alimentacao.insert(b.clone(), v);
                        mudou = true;
                    }
                }
            }
        }
        c
    }

    /// Nó de comutação: do outro lado do indutor há um conversor, ou um CI ou transistor sem capacitor para o GND.
    fn chaveia(&self, placa: &Placa, p: &Peca, no: &str) -> bool {
        let vazio = vec![];
        let la = self.na_rede.get(no).unwrap_or(&vazio);
        let tipos: HashSet<&str> = la.iter().map(|(q, _)| self.tipo[q]).collect();
        if tipos.contains("chaveado") {
            return true;
        }
        if !p.ref_.to_uppercase().starts_with('L') || ferrite().is_match(&format!("{} {}", p.valor, p.encapsulamento)) || !["ci", "transistor", "micro"].iter().any(|t| tipos.contains(t)) {
            return false;
        }
        !la.iter().any(|(q, _)| self.tipo[q] == "capacitor" && placa.peca(q).map_or(false, |x| x.pinos.iter().any(|(_, n)| eh_gnd(n))))
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn nomes_de_rede() {
        assert!(eh_gnd("GND") && eh_gnd("/AGND") && eh_gnd("VSS") && !eh_gnd("GNDX") && !eh_gnd(""));
        assert_eq!(tensao_do_nome("+3.3V"), Some(3.3));
        assert_eq!(tensao_do_nome("3V3"), Some(3.3));
        assert_eq!(tensao_do_nome("/5V"), Some(5.0));
        assert_eq!(tensao_do_nome("-12V"), Some(-12.0));
        assert_eq!(tensao_do_nome("VDD_1V8_IO"), Some(1.8));
        assert_eq!(tensao_do_nome("VBUS"), Some(5.0));
        assert_eq!(tensao_do_nome("/CAN_TX"), None);
        assert_eq!(tensao_do_nome("EN_3V3"), None);
        assert!(alimenta("+5V") && alimenta("VCC") && !alimenta("/I2C_SCL_1V8") && !alimenta("/CAN_RX"));
    }

    #[test]
    fn tipos_de_componente() {
        let p = |r: &str, v: &str, e: &str, n: usize| Peca { ref_: r.into(), valor: v.into(), encapsulamento: e.into(), pinos: (0..n).map(|i| (i.to_string(), "N".into())).collect(), ..Default::default() };
        assert_eq!(tipo(&p("R1", "10k", "R_0603", 2)), "resistor");
        assert_eq!(tipo(&p("U2", "TJA1051T-3", "SOIC-8", 8)), "can");
        assert_eq!(tipo(&p("U5", "STM32G0B1CBTx", "LQFP-48", 48)), "micro");
        assert_eq!(tipo(&p("U9", "74HC595", "SOIC-16", 16)), "ci");
        assert_eq!(tipo(&p("D1", "LED_Red", "LED_0603", 2)), "led");
        assert_eq!(tipo(&p("J1", "Conn", "PinHeader", 3)), "conector");
        assert_eq!(tipo(&p("TP3", "", "TestPoint", 1)), "teste");
        assert_eq!(tipo(&p("H1", "", "MountingHole", 0)), "mecanica");
        assert_eq!(tipo(&p("Y1", "8MHz", "Crystal", 4)), "cristal");
    }
}
