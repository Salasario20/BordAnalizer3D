//! Confere se o programa está inteiro: BordAnalizer3D --autoteste

use crate::ponte::Ponte;
use crate::sessao::Sessao;
use crate::{abrir, cena};

/// Placa mínima em polegadas, com dois componentes e duas redes.
const MINI: &str = r#"<?xml version="1.0"?><IPC-2581 revision="C" xmlns="http://webstds.ipc.org/2581">
<Content><DictionaryStandard units="INCH"><EntryStandard id="A"><RectCenter width="0.05" height="0.05"/></EntryStandard></DictionaryStandard></Content>
<Bom name="b"><BomItem OEMDesignNumberRef="x"><RefDes name="U1"/><Characteristics><Textual textualCharacteristicName="Value" textualCharacteristicValue="MISTERIO"/></Characteristics></BomItem></Bom>
<Ecad name="e"><CadHeader units="INCH"/><CadData><Layer name="F.Cu" layerFunction="CONDUCTOR" side="TOP"/>
<Step name="mini"><Profile><Polygon><PolyBegin x="0" y="0"/><PolyStepSegment x="1" y="0"/><PolyStepSegment x="1" y="1"/><PolyStepSegment x="0" y="1"/></Polygon></Profile>
<Component refDes="U1" packageRef="P_1" layerRef="F.Cu"><Location x="0.2" y="0.5"/></Component><Component refDes="J1" packageRef="Terminal_1" layerRef="F.Cu"><Location x="0.8" y="0.5"/></Component>
<LayerFeature layerRef="F.Cu"><Set net="SINAL"><Features><Line startX="0.2" startY="0.5" endX="0.8" endY="0.5"><LineDesc lineWidth="0.01"/></Line></Features>
<Pad><Location x="0.2" y="0.5"/><StandardPrimitiveRef id="A"/><PinRef componentRef="U1" pin="1"/></Pad><Pad><Location x="0.8" y="0.5"/><StandardPrimitiveRef id="A"/><PinRef componentRef="J1" pin="1"/></Pad></Set>
<Set net="+5V"><Features><Line startX="0.2" startY="0.6" endX="0.8" endY="0.6"><LineDesc lineWidth="0.01"/></Line></Features>
<Pad><Location x="0.2" y="0.6"/><StandardPrimitiveRef id="A"/><PinRef componentRef="U1" pin="2"/></Pad><Pad><Location x="0.8" y="0.6"/><StandardPrimitiveRef id="A"/><PinRef componentRef="J1" pin="2"/></Pad></Set></LayerFeature></Step></CadData></Ecad></IPC-2581>"#;

type Passo<'a> = (&'a str, Box<dyn Fn() -> Result<(), String> + 'a>);

fn conferir(certo: bool, o_que: &str) -> Result<(), String> {
    if certo { Ok(()) } else { Err(o_que.to_string()) }
}

pub fn rodar() -> i32 {
    let d = std::env::temp_dir().join(format!("bord-autoteste-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&d);
    let xml = d.join("mini.xml");
    let _ = std::fs::write(&xml, MINI);
    let s = Sessao::nova(Some(d.join("dados")));
    let texto = |e: crate::erro::Erro| e.0;
    let passos: Vec<Passo> = vec![
        ("ler a placa", Box::new(|| {
            s.abrir(&xml.to_string_lossy(), &|_| {}).map_err(texto)?;
            let r = s.resumo().map_err(texto)?;
            conferir((r["largura"].as_f64().unwrap_or(0.0) - 25.4).abs() < 0.01 && r["redes"] == serde_json::json!(["+5V", "SINAL"]), "medidas ou redes da placa")
        })),
        ("leitores de Altium, Eagle e ODB++", Box::new(|| {
            let falso = d.join("x.PcbDoc");
            let _ = std::fs::write(&falso, b"nada");
            conferir(abrir::abrir_placa(&falso.to_string_lossy(), &d.to_string_lossy(), &|_| {}).is_err(), "abriu um arquivo falso")
        })),
        ("montar o 3D", Box::new(|| {
            let a = s.aberta().ok_or("sem placa")?;
            let cena = cena::montar(&a.placa, &a.cobre);
            let c = cena.json();
            conferir(c["pecas"].as_array().map_or(0, |l| l.len()) == 2 && c["camadas"].as_array().map_or(0, |l| l.len()) == 1 && c["cobre"].as_array().map_or(false, |l| !l.is_empty()) && cena.binario().starts_with(b"BC3D"), "cena 3D")
        })),
        ("dados do componente e da rede", Box::new(|| {
            let p = s.peca("U1").map_err(texto)?;
            let redes: Vec<&str> = p["pinos"].as_array().into_iter().flatten().filter_map(|q| q["rede"].as_str()).collect();
            conferir(redes == ["SINAL", "+5V"], "pinos do U1")?;
            let r = s.rede("SINAL", None).map_err(texto)?;
            let refs: Vec<&str> = r["ligacoes"].as_array().into_iter().flatten().filter_map(|l| l["ref"].as_str()).collect();
            conferir((r["medidas"]["comprimento"].as_f64().unwrap_or(0.0) - 0.6 * 25.4).abs() < 0.01 && refs == ["J1", "U1"], "medidas da rede SINAL")
        })),
        ("arquivos da tela", Box::new(|| Ponte::tela_inteira().map_err(|a| format!("falta {a}")))),
        ("biblioteca de modelos 3D", Box::new(|| {
            let b = crate::modelos::biblioteca_padrao();
            conferir(crate::modelos::Biblioteca::abrir(&b).do_encapsulamento("R_0603_1608Metric").is_some(), &format!("{} não abriu", b.display()))
        })),
    ];
    let mut falhas = 0;
    for (nome, f) in &passos {
        match f() {
            Ok(()) => println!("[ok]    {nome}"),
            Err(e) => {
                falhas += 1;
                println!("[FALHA] {nome}: {e}");
            }
        }
    }
    drop(passos);
    drop(s);
    let _ = std::fs::remove_dir_all(&d);
    println!("{}", if falhas == 0 { "TUDO CERTO".to_string() } else { format!("{falhas} FALHA(S)") });
    i32::from(falhas > 0)
}
