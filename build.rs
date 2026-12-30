//! Guarda os arquivos da tela comprimidos dentro do executável e, no Windows, põe o ícone e os dados de versão.

use std::io::Write;
use std::path::{Path, PathBuf};

fn arquivos(pasta: &Path, base: &Path, saida: &mut Vec<(String, PathBuf)>) {
    let mut itens: Vec<PathBuf> = std::fs::read_dir(pasta).map(|l| l.flatten().map(|e| e.path()).collect()).unwrap_or_default();
    itens.sort();
    for c in itens {
        if c.is_dir() {
            arquivos(&c, base, saida);
        } else if let Ok(r) = c.strip_prefix(base) {
            saida.push((r.to_string_lossy().replace('\\', "/"), c.clone()));
        }
    }
}

/// Cada arquivo de web/ vira um bloco gzip. O programa entrega o bloco como está e o navegador embutido descomprime: o executável fica vários MB menor.
fn tela() {
    println!("cargo:rerun-if-changed=web");
    let raiz = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("web");
    let fora = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let mut lista = vec![];
    arquivos(&raiz, &raiz, &mut lista);
    let mut codigo = String::from("pub static WEB: &[(&str, &[u8], usize)] = &[\n");
    for (i, (nome, caminho)) in lista.iter().enumerate() {
        let dado = std::fs::read(caminho).unwrap();
        let mut z = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::best());
        z.write_all(&dado).unwrap();
        let destino = fora.join(format!("web-{i}.gz"));
        std::fs::write(&destino, z.finish().unwrap()).unwrap();
        codigo.push_str(&format!("    ({nome:?}, include_bytes!({:?}), {}),\n", destino.to_string_lossy(), dado.len()));
    }
    codigo.push_str("];\n");
    std::fs::write(fora.join("web.rs"), codigo).unwrap();
}

fn main() {
    tela();
    println!("cargo:rerun-if-changed=web/icone.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut r = winresource::WindowsResource::new();
        r.set_icon("web/icone.ico");
        r.set("ProductName", "BordAnalizer3D");
        r.set("FileDescription", "BordAnalizer3D");
        r.set("LegalCopyright", "GPL-3.0-or-later");
        if let Err(e) = r.compile() {
            println!("cargo:warning=o ícone não entrou no executável: {e}");
        }
    }
}
