#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
//! BordAnalizer3D: esquema e placa em 3D, lado a lado, com as camadas. Só leitura.

mod abrir;
mod autoteste;
mod cena;
mod cobre;
mod dados;
mod despejo;
mod esquema;
mod modelos;
mod sessao;
mod erro;
mod geo;
mod idioma;
#[cfg(feature = "janela")]
mod janela;
mod leitores;
mod modelo;
mod pecas;
mod ponte;
mod registro;
mod servidor;
mod sexpr;
#[cfg(test)]
mod testes;

/// Modos de conferência: imprimem em JSON o que a tela receberia, para comparar versões.
fn conferir(args: &[String]) -> Result<serde_json::Value, erro::Erro> {
    let s = sessao::Sessao::nova(Some(std::env::temp_dir().join(format!("bord-conf-{}", std::process::id()))));
    idioma::escolher("pt");
    let a = s.abrir(&args[2], &|_| {})?;
    let r = match args[1].as_str() {
        "--esquema" => s.esquema(args.get(3).map_or("", |x| x.as_str()))?.unwrap_or(serde_json::Value::Null),
        "--cena" => cena::montar(&a.placa, &a.cobre).json(),
        "--peca" => s.peca(&args[3])?,
        "--rede" => s.rede(&args[3], match (args.get(4), args.get(5), args.get(6)) { (Some(x), Some(y), Some(c)) => Some((x.parse().unwrap_or(0.0), y.parse().unwrap_or(0.0), c.as_str())), _ => None })?,
        "--resumo" => s.resumo()?,
        "--trilhas" => serde_json::json!(a.placa.trilhas.iter().map(|t| serde_json::json!([t.camada, t.rede, t.x1, t.y1, t.x2, t.y2])).collect::<Vec<_>>()),
        "--modelos" => {
            let mut m = modelos::Modelos::novo(&s.pasta, &s.tmp, modelos::biblioteca_padrao(), Some(vec![]));
            let p = m.preparar(&a.placa).map_err(|e| erro::Erro(e.to_string()))?;
            serde_json::json!({"prontos": p.prontos, "converter": p.converter.iter().map(|c| c.0).collect::<Vec<_>>(), "usos": p.usos})
        }
        _ => serde_json::Value::Null,
    };
    let _ = std::fs::remove_dir_all(&s.pasta);
    Ok(r)
}

/// Quanto tempo leva cada etapa de abrir a placa, e o pico de memória. Serve para medir otimizações.
fn tempos(arquivo: &str) {
    use std::time::Instant;
    let ms = |t: Instant| (t.elapsed().as_secs_f64() * 1000.0).round();
    let tmp = std::env::temp_dir().join(format!("bord-tempos-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&tmp);
    let t0 = Instant::now();
    let placa = match abrir::abrir_placa(arquivo, &tmp.to_string_lossy(), &|_| {}) {
        Ok(p) => p,
        Err(e) => return imprimir(&serde_json::json!({ "erro": e.0 }).to_string()),
    };
    let ler = ms(t0);
    let pico = || std::fs::read_to_string("/proc/self/status").ok().and_then(|s| s.lines().find_map(|l| l.strip_prefix("VmHWM:").and_then(|v| v.split_whitespace().next().and_then(|n| n.parse::<u64>().ok())))).map(|kb| kb / 1024);
    let pico_ler = pico();
    let t = Instant::now();
    let cobre = cobre::unir(&placa);
    let unir = ms(t);
    let pico_unir = pico();
    let t = Instant::now();
    let c = cena::montar(&placa, &cobre);
    let cena = ms(t);
    let t = Instant::now();
    let bytes = c.binario().len();
    let gravar = ms(t);
    let pico_fim = pico();
    imprimir(&serde_json::json!({"ler_ms": ler, "unir_cobre_ms": unir, "cena_ms": cena, "triangular_ms": gravar, "erro_da_malha": c.erro_da_malha(), "total_ms": ms(t0), "cena_bytes": bytes, "trilhas": placa.trilhas.len(), "pads": placa.pads.len(), "malhas": placa.malhas.len(), "pico_ler_MB": pico_ler, "pico_unir_MB": pico_unir, "pico_MB": pico_fim}).to_string());
    let _ = std::fs::remove_dir_all(&tmp);
}

/// Escreve na saída sem derrubar o programa quando quem lê fecha antes do fim (`| head`).
fn imprimir(texto: &str) {
    use std::io::Write;
    let mut s = std::io::stdout().lock();
    let _ = writeln!(s, "{texto}");
    let _ = s.flush();
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() > 2 && matches!(args[1].as_str(), "--esquema" | "--cena" | "--peca" | "--rede" | "--resumo" | "--modelos" | "--trilhas") {
        match conferir(&args) {
            Ok(v) => imprimir(&serde_json::to_string(&v).unwrap_or_default()),
            Err(e) => {
                imprimir(&serde_json::json!({ "erro": e.0 }).to_string());
                std::process::exit(2);
            }
        }
        return;
    }
    if args.len() > 2 && args[1] == "--tempos" {
        tempos(&args[2]);
        return;
    }
    if args.len() > 2 && args[1] == "--despejar" {
        match abrir::abrir_placa(&args[2], &std::env::temp_dir().to_string_lossy(), &|_| {}) {
            Ok(p) => imprimir(&serde_json::to_string(&despejo::resumo(&p, !args.contains(&"--sem-cobre".to_string()))).unwrap_or_default()),
            Err(e) => {
                imprimir(&serde_json::json!({ "erro": e.0 }).to_string());
                std::process::exit(2);
            }
        }
        return;
    }
    if args.iter().any(|a| a == "--versao" || a == "--version") {
        println!("{} {}", ponte::NOME, ponte::VERSAO);
        return;
    }
    if args.iter().any(|a| a == "--autoteste") {
        std::process::exit(autoteste::rodar());
    }
    std::process::exit(programa(&args));
}

fn valor<'a>(args: &'a [String], nome: &str) -> Option<&'a str> {
    args.iter().position(|a| a == nome).and_then(|i| args.get(i + 1)).map(|s| s.as_str())
}

/// Chave que a tela precisa mostrar em cada pedido: página de outro lugar não sabe qual é.
fn chave_nova() -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(format!("{:?}{}{:p}", std::time::SystemTime::now(), std::process::id(), &h as *const _).as_bytes());
    let mut aleatorio = [0u8; 32];
    if std::fs::File::open("/dev/urandom").and_then(|mut f| std::io::Read::read_exact(&mut f, &mut aleatorio)).is_ok() {
        h.update(aleatorio);
    }
    h.update(format!("{:?}", std::thread::current().id()).as_bytes());
    h.finalize().iter().take(16).map(|b| format!("{b:02x}")).collect()
}

fn aviso(texto: &str) {
    registro::escrever(texto);
    #[cfg(windows)]
    {
        extern "system" {
            fn MessageBoxW(janela: *mut std::ffi::c_void, texto: *const u16, titulo: *const u16, tipo: u32) -> i32;
        }
        let largo = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
        unsafe { MessageBoxW(std::ptr::null_mut(), largo(texto).as_ptr(), largo(ponte::NOME).as_ptr(), 0x10) };
    }
}

fn abrir_no_navegador(endereco: &str) -> bool {
    let mut c = if cfg!(windows) {
        let mut c = std::process::Command::new("rundll32");
        c.args(["url.dll,FileProtocolHandler", endereco]);
        c
    } else {
        let mut c = std::process::Command::new(if cfg!(target_os = "macos") { "open" } else { "xdg-open" });
        c.arg(endereco);
        c
    };
    c.spawn().is_ok()
}

/// A janela do programa, ou o modo navegador (`--servidor`).
fn programa(args: &[String]) -> i32 {
    let so_servidor = args.iter().any(|a| a == "--servidor");
    let pasta = valor(args, "--pasta").map(std::path::PathBuf::from);
    if !so_servidor {
        registro::abrir(&pasta.clone().unwrap_or_else(sessao::pasta_dados));
    }
    registro::escrever(&format!("{} {}", ponte::NOME, ponte::VERSAO));
    let com_valor = ["--pasta", "--porta", "--chave"];
    let alvo = args.iter().enumerate().skip(1).find(|(i, a)| !a.starts_with("--") && !com_valor.contains(&args[i - 1].as_str()) && std::path::Path::new(a).exists()).map(|(_, a)| std::path::absolute(a).map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|_| a.clone())).unwrap_or_default();
    let s = sessao::Sessao::nova(pasta);
    idioma::escolher(s.opcoes(None)["idioma"].as_str().unwrap_or("pt"));
    let p = ponte::Ponte::nova(s, alvo, valor(args, "--chave").map(String::from).unwrap_or_else(chave_nova));
    let porta = valor(args, "--porta").and_then(|x| x.parse().ok()).unwrap_or(0);
    let servidor = match servidor::Servidor::abrir(porta) {
        Ok(s) => s,
        Err(e) => {
            aviso(&format!("O programa não conseguiu abrir.\n\n{e}"));
            return 1;
        }
    };
    let endereco = servidor.endereco();
    {
        let p = p.clone();
        std::thread::spawn(move || servidor.atender(p));
    }
    if so_servidor {
        println!("{endereco}");
        loop {
            std::thread::sleep(std::time::Duration::from_secs(3600));
        }
    }
    #[cfg(feature = "janela")]
    let falha = match janela::executar(p.clone(), &endereco) {
        Ok(()) => return 0,
        Err(e) => e,
    };
    #[cfg(not(feature = "janela"))]
    let falha = String::from("sem janela nesta compilação");
    // sem o componente de janela (WebView2), a tela abre no navegador do computador
    registro::escrever(&format!("[janela] não abriu: {falha}; usando o navegador"));
    if !abrir_no_navegador(&endereco) {
        aviso(&format!("O programa não conseguiu abrir.\n\n{falha}"));
        return 1;
    }
    // termina quando a página é fechada: ela deixa de consultar o programa
    let inicio = std::time::Instant::now();
    loop {
        std::thread::sleep(std::time::Duration::from_secs(2));
        match p.silencio() {
            Some(d) if d.as_secs() > 45 => return 0,
            None if inicio.elapsed().as_secs() > 120 => return 1,
            _ => {}
        }
    }
}
