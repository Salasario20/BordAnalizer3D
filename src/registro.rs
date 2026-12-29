//! Mensagens do programa. Com janela não há console: elas vão para um arquivo que pode ser enviado quando algo falhar.

use std::io::Write;
use std::path::Path;
use std::sync::Mutex;

static ARQUIVO: Mutex<Option<std::fs::File>> = Mutex::new(None);

/// Passa a escrever em `pasta/registro.txt`. O registro da abertura anterior fica guardado: a falha costuma estar nele.
pub fn abrir(pasta: &Path) {
    let _ = std::fs::create_dir_all(pasta);
    let (atual, antes) = (pasta.join("registro.txt"), pasta.join("registro-anterior.txt"));
    let _ = std::fs::rename(&atual, antes);
    if let Ok(f) = std::fs::File::create(&atual) {
        *ARQUIVO.lock().unwrap() = Some(f);
    }
    std::panic::set_hook(Box::new(|info| escrever(&format!("[falha interna] {info}"))));
}

pub fn escrever(texto: &str) {
    eprintln!("{texto}");
    if let Some(f) = ARQUIVO.lock().unwrap().as_mut() {
        let _ = writeln!(f, "{texto}");
        let _ = f.flush();
    }
}
