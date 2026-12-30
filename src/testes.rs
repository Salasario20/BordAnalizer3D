//! Testes do BordAnalizer3D: cargo test
//!
//! Os números esperados vêm do próprio arquivo da placa, lidos aqui por um caminho independente do leitor do programa.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard};

use regex::Regex;
use serde_json::{json, Value};

use crate::modelo::{Camada, Placa};
use crate::sessao::Sessao;
use crate::{cena, esquema, idioma};

/// O idioma vale para o programa inteiro: os testes correm um de cada vez, sempre começando em português.
static TRAVA: Mutex<()> = Mutex::new(());

fn em_portugues() -> MutexGuard<'static, ()> {
    let g = TRAVA.lock().unwrap_or_else(|e| e.into_inner());
    idioma::escolher("pt");
    g
}

fn arquivo(nome: &str) -> String {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("testes").join(nome).to_string_lossy().into_owned()
}

fn sniffer() -> String {
    arquivo("Sniffer-CAN.kicad_pcb")
}

fn quatro() -> String {
    arquivo("quatro_camadas.kicad_pcb")
}

/// Pasta temporária nova, só deste teste.
fn pasta() -> PathBuf {
    static N: AtomicU32 = AtomicU32::new(0);
    let p = std::env::temp_dir().join(format!("bord-teste-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

fn aberta(placa: &str) -> Sessao {
    let s = Sessao::nova(Some(pasta()));
    s.abrir(placa, &|_| {}).unwrap();
    s
}

fn perto(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol
}

fn n(v: &Value) -> f64 {
    v.as_f64().unwrap()
}

/// (x1, y1, x2, y2, largura, camada, rede) de cada trilha, tirados do texto com expressão regular.
fn segmentos_do_arquivo(caminho: &str) -> Vec<(f64, f64, f64, f64, f64, String, String)> {
    let t = std::fs::read_to_string(caminho).unwrap();
    let r = Regex::new(r#"\(segment\s+\(start ([-\d.]+) ([-\d.]+)\)\s+\(end ([-\d.]+) ([-\d.]+)\)\s+\(width ([\d.]+)\)\s+\(layer "([^"]+)"\)\s+\(net "([^"]*)"\)"#).unwrap();
    r.captures_iter(&t).map(|m| (m[1].parse().unwrap(), m[2].parse().unwrap(), m[3].parse().unwrap(), m[4].parse().unwrap(), m[5].parse().unwrap(), m[6].to_string(), m[7].to_string())).collect()
}

fn linhas(d: &Value) -> HashMap<String, String> {
    d["linhas"].as_array().unwrap().iter().map(|l| (l[0].as_str().unwrap().to_string(), l[1].as_str().unwrap().to_string())).collect()
}

fn montar(s: &Sessao) -> Value {
    let a = s.aberta().unwrap();
    cena::montar(&a.placa, &a.cobre).json()
}

// ---------- leitura e cena ----------
#[test]
fn abre_e_resume() {
    let _g = em_portugues();
    let r = aberta(&sniffer()).resumo().unwrap();
    assert_eq!(r["nome"], "Sniffer-CAN");
    assert_eq!(r["camadas"], json!(["F.Cu", "B.Cu"]));
    assert!(perto(n(&r["espessura"]), 1.6, 1e-6) && n(&r["largura"]) > 20.0 && n(&r["altura"]) > 20.0);
    assert!(r["pecas"].as_array().unwrap().contains(&json!(["U2", "TJA1051T-3"])));
    assert!(r["redes"].as_array().unwrap().contains(&json!("/CAN_TX")));
}

#[test]
fn cena_traz_todas_as_camadas() {
    let _g = em_portugues();
    let c = montar(&aberta(&quatro()));
    let nomes: Vec<&str> = c["camadas"].as_array().unwrap().iter().map(|k| k["nome"].as_str().unwrap()).collect();
    assert_eq!(nomes, ["F.Cu", "In1.Cu", "In2.Cu", "B.Cu"]);
    let cobre: BTreeSet<(u64, &str)> = c["cobre"].as_array().unwrap().iter().map(|k| (k["ordem"].as_u64().unwrap(), k["rede"].as_str().unwrap())).collect();
    let com_cobre: BTreeSet<u64> = cobre.iter().map(|k| k.0).collect();
    assert_eq!(com_cobre, BTreeSet::from([0, 1, 2, 3]), "as camadas de dentro têm de ir para a tela");
    assert!(cobre.contains(&(1, "GND")) && cobre.contains(&(2, "/SINAL")));
}

#[test]
fn profundidade_segue_a_pilha_do_arquivo() {
    let _g = em_portugues();
    let s = aberta(&quatro());
    let p = cena::profundidades(&s.aberta().unwrap().placa);
    assert!(p[0] == 0.0 && perto(p[3], 1.6, 1e-6));
    // núcleo de 1,06 mm entre as camadas de dentro e prepreg de 0,2 mm nas pontas: as de dentro ficam perto das faces
    assert!(p[1] < 0.3 && p[2] > 1.3 && p.windows(2).all(|ab| ab[0] <= ab[1]));
}

#[test]
fn profundidade_sem_pilha_divide_por_igual() {
    let falsa = Placa { espessura: 1.6, camadas: ["A", "B", "C"].iter().map(|n| Camada::cobre(*n, 0.0)).collect(), ..Default::default() };
    assert_eq!(cena::profundidades(&falsa), [0.0, 0.8, 1.6]);
}

#[test]
fn vias_levam_a_rede() {
    let _g = em_portugues();
    let c = montar(&aberta(&quatro()));
    let furos = c["furos"].as_array().unwrap();
    assert!(furos.len() == 2 && furos.iter().all(|f| f[3] == "/SINAL"));
}

#[test]
fn pecas_das_duas_faces() {
    let _g = em_portugues();
    let c = montar(&aberta(&quatro()));
    let lados: HashMap<&str, &str> = c["pecas"].as_array().unwrap().iter().map(|p| (p["ref"].as_str().unwrap(), p["lado"].as_str().unwrap())).collect();
    assert_eq!(lados, HashMap::from([("R1", "topo"), ("R2", "base")]));
}

// ---------- dados do componente ----------
#[test]
fn componente_lista_pinos_e_redes() {
    let _g = em_portugues();
    let s = aberta(&sniffer());
    s.esquema("").unwrap();
    let d = s.peca("U2").unwrap();
    let lista = d["pinos"].as_array().unwrap();
    let pinos: HashMap<&str, (&str, &str)> = lista.iter().map(|p| (p["n"].as_str().unwrap(), (p["nome"].as_str().unwrap(), p["rede"].as_str().unwrap()))).collect();
    assert!(d["valor"] == "TJA1051T-3" && pinos.len() == 8);
    assert!(pinos["1"] == ("TXD", "/CAN_TX") && pinos["4"] == ("RXD", "/CAN_RX") && pinos["2"] == ("GND", "GND"));
    assert!(lista.iter().all(|p| p["x"].is_number()));
    let ordem: Vec<&str> = lista.iter().map(|p| p["n"].as_str().unwrap()).collect();
    assert_eq!(ordem, ["1", "2", "3", "4", "5", "6", "7", "8"], "pinos em ordem numérica, não alfabética");
}

#[test]
fn posicao_igual_a_do_kicad() {
    let _g = em_portugues();
    let t = std::fs::read_to_string(sniffer()).unwrap();
    let r = Regex::new(r#"\(footprint "[^"]*"\s+\(layer "[^"]+"\)\s+\(uuid "[^"]+"\)\s+\(at ([-\d.]+) ([-\d.]+)[^)]*\)(?:\s+\((?:descr|tags) "[^"]*"\))*\s+\(property "Reference" "U2""#).unwrap();
    let m = r.captures(&t).expect("o teste não achou o U2 no arquivo");
    let pos = linhas(&aberta(&sniffer()).peca("U2").unwrap())["Posição"].clone();
    let p = Regex::new(r"X ([-\d,]+) · Y ([-\d,]+) mm").unwrap().captures(&pos).unwrap();
    let num = |s: &str| s.replace(',', ".").parse::<f64>().unwrap();
    assert!(perto(num(&p[1]), num(&m[1]), 0.006) && perto(num(&p[2]), num(&m[2]), 0.006), "{pos}");
}

#[test]
fn componente_que_nao_existe() {
    let _g = em_portugues();
    assert!(aberta(&sniffer()).peca("U999").is_err());
}

// ---------- dados da rede ----------
#[test]
fn medidas_da_rede_batem_com_o_arquivo() {
    let _g = em_portugues();
    let s = aberta(&sniffer());
    let todos = segmentos_do_arquivo(&sniffer());
    let comprimento = |l: &[&(f64, f64, f64, f64, f64, String, String)]| l.iter().map(|q| (q.2 - q.0).hypot(q.3 - q.1)).sum::<f64>();
    for rede in ["/CAN_TX", "+3.3V", "GND", "+5V"] {
        let meus: Vec<_> = todos.iter().filter(|q| q.6 == rede).collect();
        assert!(!meus.is_empty(), "o teste não achou trilhas de {rede} no arquivo");
        let d = s.rede(rede, None).unwrap();
        let m = &d["medidas"];
        assert!(perto(n(&m["comprimento"]), comprimento(&meus), 0.02), "{rede}");
        let larguras: BTreeSet<i64> = meus.iter().map(|q| (q.4 * 1000.0).round() as i64).collect();
        assert_eq!(m["larguras"].as_array().unwrap().iter().map(|v| (n(v) * 1000.0).round() as i64).collect::<Vec<_>>(), larguras.into_iter().collect::<Vec<_>>(), "{rede}");
        for k in m["camadas"].as_array().unwrap() {
            let da_camada: Vec<_> = meus.iter().copied().filter(|q| k["camada"] == q.5.as_str()).collect();
            assert_eq!(k["trilhas"].as_u64().unwrap() as usize, da_camada.len(), "{rede}");
            assert!(perto(n(&k["comprimento"]), comprimento(&da_camada), 0.02), "{rede}");
        }
    }
}

#[test]
fn rede_diz_para_onde_vai() {
    let _g = em_portugues();
    let d = aberta(&sniffer()).rede("/CAN_TX", None).unwrap();
    let l: Vec<(&str, Vec<&str>)> = d["ligacoes"].as_array().unwrap().iter().map(|l| (l["ref"].as_str().unwrap(), l["pinos"].as_array().unwrap().iter().map(|p| p["n"].as_str().unwrap()).collect())).collect();
    assert_eq!(l, [("U2", vec!["1"]), ("U5", vec!["48"])]);
    assert!(d["pinos"] == 2 && d["papel"] == "Sinal");
}

#[test]
fn papel_das_redes() {
    let _g = em_portugues();
    let s = aberta(&sniffer());
    assert_eq!(s.rede("GND", None).unwrap()["papel"], "GND");
    let a = s.rede("+3.3V", None).unwrap();
    assert!(a["papel"] == "Alimentação" && perto(n(&a["tensao"]), 3.3, 1e-9));
}

#[test]
fn rede_em_quatro_camadas() {
    let _g = em_portugues();
    let s = aberta(&quatro());
    let d = s.rede("/SINAL", None).unwrap();
    let m = &d["medidas"];
    let camadas: Vec<&str> = m["camadas"].as_array().unwrap().iter().map(|k| k["camada"].as_str().unwrap()).collect();
    assert!(camadas == ["F.Cu", "In2.Cu", "B.Cu"] && m["vias"] == 2);
    assert!(perto(n(&m["comprimento"]), 3.175 + 4.0 + 4.0 + 1.175f64.hypot(4.0), 0.02));
    let gnd = s.rede("GND", None).unwrap();
    let plano = &gnd["medidas"]["camadas"][0];
    assert!(plano["camada"] == "In1.Cu" && plano["trilhas"] == 0 && perto(n(&plano["plano"]), 28.0 * 18.0, 28.0 * 18.0 * 0.01));
}

#[test]
fn ponto_clicado() {
    let _g = em_portugues();
    let q = aberta(&quatro());
    let clique = |s: &Sessao, rede: &str, x: f64, y: f64, c: &str| s.rede(rede, Some((x, y, c))).unwrap()["clicado"].clone();
    let c = clique(&q, "/SINAL", 116.0, -114.0, "In2.Cu");
    assert!(c["tipo"] == "trilha" && perto(n(&c["largura"]), 0.2, 1e-6));
    assert_eq!(clique(&q, "/SINAL", 114.0, -110.0, "F.Cu")["tipo"], "via");
    assert_eq!(clique(&q, "GND", 105.0, -105.0, "In1.Cu")["tipo"], "plano");
    assert!(clique(&q, "/SINAL", 116.0, -114.0, "camada que não existe").is_null());
    let s = aberta(&sniffer());
    let a = s.aberta().unwrap();
    let p = a.placa.pads_de("U2").find(|p| p.pino == "3").unwrap();
    let c = clique(&s, "+5V", p.x, p.y, &p.camada);
    assert!(c["tipo"] == "pino" && c["ref"] == "U2" && c["pino"] == "3" && c["camada"] == "F.Cu");
}

#[test]
fn ordem_natural() {
    let ordenar = |mut v: Vec<&'static str>| {
        v.sort_by_key(|x| esquema::ordem(x));
        v
    };
    assert_eq!(ordenar(vec!["U10", "U2", "C1", "U1"]), ["C1", "U1", "U2", "U10"]);
    assert_eq!(ordenar(vec!["B1", "A10", "A2"]), ["A2", "A10", "B1"]);
}

// ---------- esquema ----------
#[test]
fn esquema_acha_o_arquivo_e_cruza() {
    let _g = em_portugues();
    let d = aberta(&sniffer()).esquema("").unwrap().expect("o esquema está ao lado da placa");
    assert!(d["arquivo"] == "Sniffer-CAN.kicad_sch" && d["comuns"].as_u64().unwrap() >= 40 && d["estranho"] == false);
    let u2 = d["folhas"].as_array().unwrap().iter().flat_map(|f| f["pecas"].as_array().unwrap()).find(|p| p["r"] == "U2").unwrap();
    let rede_do_1 = u2["n"].as_array().unwrap().iter().find(|x| x[2] == "1").unwrap()[3].as_str().unwrap();
    assert_eq!(rede_do_1, "/CAN_TX");
    assert!(d.get("nomes_pinos").is_none(), "os nomes dos pinos ficam na sessão, não vão para a tela");
}

#[test]
fn esquema_de_outro_projeto_e_recusado() {
    let _g = em_portugues();
    assert!(aberta(&quatro()).esquema(&arquivo("Sniffer-CAN.kicad_sch")).is_err());
}

#[test]
fn esquema_de_outro_projeto_na_mesma_pasta_nao_e_usado() {
    let _g = em_portugues();
    // ao lado desta placa só há o esquema do Sniffer-CAN: não é dela, então a placa abre sem esquema e sem mensagem de erro
    assert!(aberta(&quatro()).esquema("").unwrap().is_none());
}

// ---------- o que fica guardado ----------
#[test]
fn opcoes_de_fabrica_e_paineis() {
    let _g = em_portugues();
    let d = pasta();
    let s = Sessao::nova(Some(d.clone()));
    let op = s.opcoes(None);
    let fabrica = json!({"x": -1.0, "y": -1.0, "aberto": true, "recolhido": false});
    assert!(op["paineis"]["dados"] == fabrica && op["paineis"]["camadas"] == fabrica && op["esquema"] == true);
    assert!((0.2..=0.8).contains(&n(&op["divisoria"])));
    let novo = json!({"paineis": {"dados": {"x": 0.5, "y": 0.25, "aberto": false, "recolhido": true, "w": 400.0, "h": 300.0}, "inventado": {"x": 1}}});
    s.opcoes(novo.as_object());
    let p = Sessao::nova(Some(d)).opcoes(None)["paineis"].clone();
    assert_eq!(p["dados"], json!({"x": 0.5, "y": 0.25, "aberto": false, "recolhido": true, "w": 400.0, "h": 300.0}));
    assert_eq!(p.as_object().unwrap().len(), 2);
}

#[test]
fn opcoes_com_defeito_voltam_ao_padrao() {
    let _g = em_portugues();
    let d = pasta();
    std::fs::write(d.join("opcoes.json"), json!({"paineis": {"dados": {"x": "texto", "aberto": 3, "w": 99999}}, "escala": 40, "cor": 7, "idioma": "xx"}).to_string()).unwrap();
    let op = Sessao::nova(Some(d)).opcoes(None);
    assert_eq!(op["paineis"]["dados"], json!({"x": -1.0, "y": -1.0, "aberto": true, "recolhido": false}));
    assert!(n(&op["escala"]) == 2.0 && op["cor"] == "azul" && idioma::valido(op["idioma"].as_str().unwrap()).is_some());
}

#[test]
fn recentes() {
    let _g = em_portugues();
    let s = Sessao::nova(Some(pasta()));
    s.abrir(&quatro(), &|_| {}).unwrap();
    s.abrir(&sniffer(), &|_| {}).unwrap();
    let nomes: Vec<String> = s.recentes().iter().map(|c| esquema::nome_de(c)).collect();
    assert_eq!(nomes, ["Sniffer-CAN.kicad_pcb", "quatro_camadas.kicad_pcb"]);
}

#[test]
fn nada_e_gravado_ao_lado_da_placa() {
    let _g = em_portugues();
    let d = pasta();
    for a in ["Sniffer-CAN.kicad_pcb", "Sniffer-CAN.kicad_sch"] {
        std::fs::copy(arquivo(a), d.join(a)).unwrap();
    }
    let estado = |ignora: &str| -> BTreeSet<(String, u64, std::time::SystemTime)> {
        std::fs::read_dir(&d).unwrap().flatten().filter(|e| e.file_name() != ignora).map(|e| (e.file_name().to_string_lossy().into_owned(), e.metadata().unwrap().len(), e.metadata().unwrap().modified().unwrap())).collect()
    };
    let antes = estado("");
    let s = Sessao::nova(Some(d.join("dados-do-programa")));
    s.abrir(&d.join("Sniffer-CAN.kicad_pcb").to_string_lossy(), &|_| {}).unwrap();
    s.esquema("").unwrap();
    montar(&s);
    assert_eq!(estado("dados-do-programa"), antes, "o programa só lê: nenhum arquivo do projeto pode mudar ou aparecer");
}

// ---------- arquivos recusados ----------
#[test]
fn arquivo_falso_e_recusado() {
    let _g = em_portugues();
    let d = pasta();
    for (nome, conteudo) in [("x.kicad_pcb", &b"isto nao e uma placa"[..]), ("x.PcbDoc", b"nada"), ("x.brd", b"<html></html>"), ("x.xml", b"<a/>"), ("x.tgz", b"\x1f\x8bnada"), ("x.zip", b"PK\x03\x04nada"), ("x.kicad_sch", b"(kicad_sch")] {
        std::fs::write(d.join(nome), conteudo).unwrap();
        assert!(Sessao::nova(Some(d.join("d"))).abrir(&d.join(nome).to_string_lossy(), &|_| {}).is_err(), "{nome}");
    }
}

#[test]
fn arquivo_cortado_nao_derruba_o_programa() {
    let _g = em_portugues();
    let d = pasta();
    let inteiro = std::fs::read(sniffer()).unwrap();
    for corte in [10, 1000, inteiro.len() / 3, inteiro.len() / 2, inteiro.len() - 5] {
        let alvo = d.join("cortado.kicad_pcb");
        std::fs::write(&alvo, &inteiro[..corte]).unwrap();
        assert!(Sessao::nova(Some(d.join("d"))).abrir(&alvo.to_string_lossy(), &|_| {}).is_err(), "corte em {corte}");
    }
}

// ---------- idiomas ----------
#[test]
fn lacunas_iguais_na_traducao() {
    let r = Regex::new(r"\{\d\}").unwrap();
    let lacunas = |s: &str| {
        let mut v: Vec<String> = r.find_iter(s).map(|m| m.as_str().to_string()).collect();
        v.sort();
        v
    };
    for lingua in ["en", "de", "fr"] {
        let c = idioma::catalogo(lingua);
        assert!(c.len() > 200, "{lingua}");
        for (pt, outro) in c {
            assert_eq!(lacunas(pt), lacunas(outro), "{lingua}: {pt}");
        }
    }
}

#[test]
fn dados_nos_outros_idiomas() {
    let _g = em_portugues();
    let s = aberta(&sniffer());
    for (lingua, tipo, face, valor_tipo, valor_face, papel) in [("en", "Type", "Side", "CAN transceiver", "Top", "Supply"), ("de", "Typ", "Seite", "CAN-Transceiver", "Oben", "Versorgung"), ("fr", "Type", "Face", "Émetteur-récepteur CAN", "Dessus", "Alimentation")] {
        idioma::escolher(lingua);
        let l = linhas(&s.peca("U2").unwrap());
        assert_eq!((l[tipo].as_str(), l[face].as_str()), (valor_tipo, valor_face), "{lingua}");
        assert_eq!(s.rede("+3.3V", None).unwrap()["papel"], papel, "{lingua}");
        // mensagens de erro e avisos também saem no idioma
        let _ = s.peca("U999");
        let _ = s.resumo();
    }
    idioma::escolher("pt");
    assert!(idioma::faltando().is_empty(), "texto sem tradução em uso: {:?}", idioma::faltando());
}

// ---------- a conversa com a tela ----------
#[test]
fn a_tela_so_conversa_com_a_chave() {
    let _g = em_portugues();
    let p = crate::ponte::Ponte::nova(Sessao::nova(Some(pasta())), String::new(), "segredo".into());
    assert_eq!(p.responder("POST", "/api/pedir/inicio", None, b"").estado, 403);
    assert_eq!(p.responder("POST", "/api/pedir/inicio", Some("errada"), b"").estado, 403);
    assert_eq!(p.responder("GET", "/api/pedir/inicio", Some("segredo"), b"").estado, 403, "pedido só por POST");
    let r = p.responder("POST", "/api/pedir/inicio", Some("segredo"), b"");
    let v: Value = serde_json::from_slice(&r.corpo).unwrap();
    assert!(r.estado == 200 && v["ok"] == true && v["r"]["versao"] == env!("CARGO_PKG_VERSION"));
    // a página e os arquivos dela não precisam de chave; os dados da placa, sim
    let pagina = p.responder("GET", "/", None, b"");
    assert!(pagina.estado == 200 && String::from_utf8_lossy(&pagina.corpo).contains("content=\"segredo\""));
    assert_eq!(p.responder("GET", "/app.js", None, b"").estado, 200);
    assert_eq!(p.responder("GET", "/tmp/cena.bin", None, b"").estado, 403);
    assert_eq!(p.responder("GET", "/tmp/../opcoes.json", Some("segredo"), b"").estado, 403, "só os arquivos preparados para a tela");
    assert_eq!(p.responder("GET", "/step/0", Some("segredo"), b"").estado, 404);
}

#[test]
fn os_triangulos_cobrem_a_mesma_area_do_contorno() {
    let _g = em_portugues();
    for placa in [sniffer(), quatro()] {
        let s = Sessao::nova(Some(pasta()));
        let a = s.abrir(&placa, &|_| {}).unwrap();
        let erro = cena::montar(&a.placa, &a.cobre).erro_da_malha();
        assert!(erro < 1e-3, "{placa}: {erro}");
    }
}

#[test]
fn abrir_pela_tela_entrega_a_cena_e_o_esquema() {
    let _g = em_portugues();
    let p = crate::ponte::Ponte::nova(Sessao::nova(Some(pasta())), String::new(), "k".into());
    let d = p.pedir("abrir", &json!({"caminho": sniffer()})).unwrap();
    assert_eq!(d["resumo"]["nome"], "Sniffer-CAN");
    let cena = p.responder("GET", d["cena"].as_str().unwrap(), Some("k"), b"");
    // a cena é binária: marca, tamanho do índice, índice em JSON e os blocos de triângulos
    assert!(cena.estado == 200 && cena.corpo.starts_with(b"BC3D"));
    let n = u32::from_le_bytes(cena.corpo[4..8].try_into().unwrap()) as usize;
    let c: Value = serde_json::from_slice(&cena.corpo[8..8 + n]).unwrap();
    assert!(c["pecas"].as_array().unwrap().len() > 30 && c["cobre"].as_array().unwrap().len() == 2);
    let blocos = cena.corpo.len() - 8 - n;
    for m in c["cobre"].as_array().unwrap().iter().chain([&c["base"]]) {
        let (pos, idx) = (&m["pos"], &m["idx"]);
        assert!(idx[1].as_u64().unwrap() % 3 == 0 && idx[1].as_u64().unwrap() > 0 && pos[0].as_u64().unwrap() % 4 == 0);
        assert!((idx[0].as_u64().unwrap() + 4 * idx[1].as_u64().unwrap()) as usize <= blocos, "bloco dentro do arquivo");
    }
    assert!(c["cobre"][0]["faixas"].as_array().unwrap().iter().any(|f| f[0] == "GND"));
    // a tela busca cada bloco uma vez só
    assert_eq!(p.responder("GET", d["cena"].as_str().unwrap(), Some("k"), b"").estado, 404);
    let e = p.pedir("esquema", &json!({})).unwrap();
    let esq = p.responder("GET", e["url"].as_str().unwrap(), Some("k"), b"");
    assert!(esq.estado == 200 && serde_json::from_slice::<Value>(&esq.corpo).unwrap()["folhas"].as_array().unwrap().len() == 1);
    assert_eq!(p.pedir("peca", &json!({"ref": "U2"})).unwrap()["valor"], "TJA1051T-3");
    assert!(p.pedir("inventado", &json!({})).is_err());
    // sem janela não há como escolher arquivo: o pedido volta como cancelado
    assert_eq!(p.pedir("abrir", &json!({})).unwrap()["cancelado"], true);
}
