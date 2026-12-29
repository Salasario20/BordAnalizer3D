//! Porta de entrada: descobre o tipo do arquivo e chama o leitor certo.
//!
//! Lê direto: KiCad (.kicad_pcb), Altium (.PcbDoc), Eagle e Fusion (.brd), ODB++ e IPC-2581.
//! Se a pessoa tem o KiCad 10, ele converte o resto (Allegro, PADS, P-CAD, CADSTAR) numa cópia temporária.
//! Gerber não entra: não traz o nome dos componentes nem das redes.

use std::collections::HashSet;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use regex::Regex;

use crate::erro::{Erro, Res};
use crate::leitores::{altium, eagle, ipc2581, kicad, malhas, odb};
use crate::modelo::Placa;
use crate::{erro, t};

pub const ALTIUM: [&str; 4] = [".pcbdoc", ".cspcbdoc", ".cmpcbdoc", ".swpcbdoc"];
const ESQUEMA: [&str; 4] = [".kicad_sch", ".schdoc", ".prjpcb", ".sch"];
const GERBER: [&str; 12] = [".gbr", ".ger", ".gtl", ".gbl", ".gto", ".gbo", ".gts", ".gbs", ".drl", ".xln", ".gko", ".gm1"];
const OUTROS: [&str; 4] = [".asc", ".pcb", ".cpa", ".fab"];
/// Extensões que a janela de abrir mostra, por grupo.
pub const FILTRO: [(&str, &[&str]); 6] = [
    ("Placas", &["kicad_pcb", "PcbDoc", "CSPcbDoc", "CMPcbDoc", "SWPcbDoc", "brd", "tgz", "tar", "gz", "zip", "xml", "cvg", "asc", "pcb", "cpa", "PrjPcb", "kicad_pro"]),
    ("KiCad", &["kicad_pcb", "kicad_pro"]),
    ("Altium", &["PcbDoc", "PrjPcb", "CSPcbDoc", "CMPcbDoc", "SWPcbDoc"]),
    ("Eagle e Fusion", &["brd"]),
    ("ODB++", &["tgz", "tar", "gz", "zip"]),
    ("IPC-2581", &["xml", "cvg"]),
];

fn de_gerber() -> Erro {
    erro!("O Gerber contém só o desenho do cobre: não informa componentes nem redes, e sem isso não é possível ligar a placa ao esquema. Abra o arquivo da placa ou exporte em ODB++ ou IPC-2581.")
}

/// O motivo de uma falha do sistema ao abrir um arquivo, sem o código numérico.
pub fn motivo(e: &std::io::Error) -> String {
    let s = e.to_string();
    s.split(" (os error").next().unwrap_or(&s).to_string()
}

fn nome_de(caminho: &str) -> String {
    Path::new(caminho.trim_end_matches(['/', '\\'])).file_name().map(|x| x.to_string_lossy().into_owned()).unwrap_or_default()
}

/// A extensão em minúsculas, com o ponto.
pub fn extensao(caminho: &str) -> String {
    Path::new(caminho).extension().map(|e| format!(".{}", e.to_string_lossy().to_lowercase())).unwrap_or_default()
}

fn termina(nome: &str, exts: &[&str]) -> bool {
    let baixo = nome.to_lowercase();
    exts.iter().any(|e| baixo.ends_with(e))
}

fn comeco(caminho: &str, n: u64) -> Res<Vec<u8>> {
    let ler = || -> std::io::Result<Vec<u8>> {
        let mut v = vec![];
        std::fs::File::open(caminho)?.take(n).read_to_end(&mut v)?;
        Ok(v)
    };
    ler().map_err(|e| erro!("Não foi possível abrir {0} ({1}).", nome_de(caminho), motivo(&e)))
}

/// Pasta nova, de nome único, dentro de `pasta`.
pub fn pasta_nova(pasta: &str) -> Res<PathBuf> {
    static N: AtomicU64 = AtomicU64::new(0);
    for _ in 0..200 {
        let agora = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(0);
        let p = Path::new(pasta).join(format!("t{}-{}-{:x}", std::process::id(), N.fetch_add(1, Ordering::Relaxed), agora));
        match std::fs::create_dir_all(Path::new(pasta)).and_then(|_| std::fs::create_dir(&p)) {
            Ok(()) => return Ok(p),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(erro!("Não foi possível abrir {0} ({1}).", pasta, motivo(&e))),
        }
    }
    Err(erro!("Não foi possível abrir {0} ({1}).", pasta, "pasta temporária"))
}

fn com_extensao(pasta: &Path, fim: &str) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(pasta).map(|d| d.flatten().map(|e| e.path()).filter(|c| c.is_file() && termina(&c.to_string_lossy(), &[&fim.to_lowercase()])).collect()).unwrap_or_default();
    v.sort();
    v
}

/// Do arquivo de projeto ou do esquema para a placa ao lado.
fn do_projeto(caminho: &str) -> Res<String> {
    let c = Path::new(caminho);
    let pasta = c.parent().unwrap_or(Path::new("")).to_path_buf();
    let nome = nome_de(caminho);
    let base = c.file_stem().map(|x| x.to_string_lossy().into_owned()).unwrap_or_default();
    let ext = extensao(caminho);
    let mut achadas: Vec<PathBuf> = if ext == ".prjpcb" {
        static R: OnceLock<Regex> = OnceLock::new();
        let r = R.get_or_init(|| Regex::new(r"(?mi)^DocumentPath=(.+?\.PcbDoc)\s*$").unwrap());
        let t = String::from_utf8_lossy(&comeco(caminho, 4_000_000)?).into_owned();
        r.captures_iter(&t).map(|m| pasta.join(m[1].trim().replace('\\', std::path::MAIN_SEPARATOR_STR))).collect()
    } else {
        let fim = if ext.contains("kicad") { ".kicad_pcb" } else if ext == ".schdoc" { ".PcbDoc" } else { ".brd" };
        let direto = pasta.join(format!("{base}{fim}"));
        if direto.is_file() { vec![direto] } else { com_extensao(&pasta, fim) }
    };
    achadas.retain(|a| a.is_file());
    match achadas.len() {
        1 => Ok(achadas[0].to_string_lossy().into_owned()),
        0 => Err(erro!("{0} não é o arquivo da placa, e o arquivo da placa não foi encontrado na mesma pasta.", nome)),
        _ => Err(Erro(t!("Este projeto tem mais de uma placa. Abra diretamente: ") + &achadas.iter().take(6).map(|a| nome_de(&a.to_string_lossy())).collect::<Vec<_>>().join(", ") + ".")),
    }
}

/// O caminho de um item do zip em relação a uma pasta dele, sem sair dela. None quando sai.
fn relativo(nome: &str, raiz: &str) -> Option<PathBuf> {
    let partes = |s: &str| s.replace('\\', "/").split('/').filter(|p| !p.is_empty() && *p != ".").map(String::from).collect::<Vec<_>>();
    let (n, r) = (partes(nome), partes(raiz));
    if n.len() <= r.len() || n[..r.len()] != r[..] {
        return None;
    }
    let resto = &n[r.len()..];
    if resto.iter().any(|p| p == ".." || p.contains(':')) {
        return None;
    }
    Some(resto.iter().collect())
}

/// Um .zip do projeto: tira a placa e o esquema que a acompanha, numa pasta temporária.
fn do_zip(caminho: &str, pasta: &str) -> Res<String> {
    static LIMPA: OnceLock<Regex> = OnceLock::new();
    let limpa = LIMPA.get_or_init(|| Regex::new(r"[^\w .()+-]").unwrap());
    let ruim = |_| erro!("Não foi possível abrir {0} ({1}).", nome_de(caminho), t!("arquivo corrompido"));
    let pasta = pasta_nova(pasta)?;
    let mut z = zip::ZipArchive::new(std::fs::File::open(caminho).map_err(|e| erro!("Não foi possível abrir {0} ({1}).", nome_de(caminho), motivo(&e)))?).map_err(ruim)?;
    let mut nomes: Vec<(usize, String, u64)> = vec![];
    for i in 0..z.len() {
        let e = z.by_index(i).map_err(ruim)?;
        let n = e.name().to_string();
        if !e.is_dir() && !n.to_lowercase().contains("__macosx") && !n.contains("-backups/") && !nome_de(&n).starts_with("_autosave") {
            nomes.push((i, n, e.size()));
        }
    }
    let copiar = |z: &mut zip::ZipArchive<std::fs::File>, i: usize, onde: &Path| -> Res<()> {
        let falha = |e: std::io::Error| erro!("Não foi possível abrir {0} ({1}).", nome_de(caminho), motivo(&e));
        if let Some(p) = onde.parent() {
            std::fs::create_dir_all(p).map_err(falha)?;
        }
        let mut a = z.by_index(i).map_err(ruim)?;
        let mut b = std::fs::File::create(onde).map_err(falha)?;
        std::io::copy(&mut a, &mut b).map_err(falha)?;
        Ok(())
    };
    for exts in [&[".kicad_pcb"][..], &ALTIUM[..], &[".brd"][..], &[".xml", ".cvg"][..]] {
        let q: Vec<&(usize, String, u64)> = nomes.iter().filter(|x| termina(&x.1, exts)).collect();
        if q.is_empty() {
            continue;
        }
        if q.len() > 1 {
            return Err(Erro(t!("Este .zip tem mais de uma placa. Extraia e abra a placa desejada: ") + &q.iter().take(6).map(|x| nome_de(&x.1)).collect::<Vec<_>>().join(", ") + "."));
        }
        if q[0].2 > 800 * 1024 * 1024 {
            return Err(erro!("A placa dentro deste .zip excede o tamanho suportado."));
        }
        let alvo = pasta.join(limpa.replace_all(&nome_de(&q[0].1), "_").as_ref());
        copiar(&mut z, q[0].0, &alvo)?;
        // o esquema pode ter folhas em subpastas: mantém o lugar de cada uma em relação à placa
        let raiz = q[0].1.replace('\\', "/").rsplit_once('/').map(|x| x.0.to_string()).unwrap_or_default();
        let mut soma = 0u64;
        for (i, n, tam) in &nomes {
            if let (true, Some(rel)) = (termina(n, &ESQUEMA), relativo(n, &raiz)) {
                soma += tam;
                if soma > 300 * 1024 * 1024 {
                    break;
                }
                copiar(&mut z, *i, &pasta.join(rel))?;
            }
        }
        return Ok(alvo.to_string_lossy().into_owned());
    }
    if nomes.iter().any(|x| termina(&x.1, &GERBER)) {
        return Err(de_gerber());
    }
    Err(erro!("Nenhuma placa foi encontrada dentro deste .zip."))
}

// ---------- o que só o KiCad sabe converter ----------
fn comando(programa: &Path) -> Command {
    #[allow(unused_mut)]
    let mut c = Command::new(programa);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // sem abrir janela de console
    }
    c
}

fn kicad_cli() -> Option<PathBuf> {
    if cfg!(windows) {
        static NUM: OnceLock<Regex> = OnceLock::new();
        let num = NUM.get_or_init(|| Regex::new(r"\d+").unwrap());
        let bases: HashSet<PathBuf> = [std::env::var_os("ProgramFiles").map(PathBuf::from), std::env::var_os("ProgramW6432").map(PathBuf::from), std::env::var_os("LOCALAPPDATA").map(|l| PathBuf::from(l).join("Programs"))].into_iter().flatten().collect();
        let mut achados: Vec<(Vec<u64>, PathBuf)> = vec![];
        for base in bases {
            for versao in std::fs::read_dir(base.join("KiCad")).into_iter().flatten().flatten() {
                let cli = versao.path().join("bin").join("kicad-cli.exe");
                if cli.is_file() {
                    let v: Vec<u64> = num.find_iter(&versao.file_name().to_string_lossy()).filter_map(|x| x.as_str().parse().ok()).collect();
                    achados.push((if v.is_empty() { vec![0] } else { v }, cli));
                }
            }
        }
        return achados.into_iter().max_by(|a, b| a.0.cmp(&b.0)).map(|x| x.1);
    }
    let no_caminho = std::env::var_os("PATH").and_then(|p| std::env::split_paths(&p).map(|d| d.join("kicad-cli")).find(|c| c.is_file()));
    let do_mac = PathBuf::from("/Applications/KiCad/KiCad.app/Contents/MacOS/kicad-cli");
    no_caminho.or_else(|| do_mac.is_file().then_some(do_mac))
}

/// Roda e espera até o prazo. None quando não rodou ou passou do prazo.
fn rodar(mut c: Command, prazo: Duration) -> Option<std::process::ExitStatus> {
    let mut filho = c.stdin(Stdio::null()).spawn().ok()?;
    let inicio = Instant::now();
    loop {
        match filho.try_wait() {
            Ok(Some(s)) => return Some(s),
            Ok(None) if inicio.elapsed() < prazo => std::thread::sleep(Duration::from_millis(60)),
            _ => {
                let _ = filho.kill();
                let _ = filho.wait();
                return None;
            }
        }
    }
}

fn pelo_kicad(caminho: &str, pasta: &str, programa: &str, avisar: &dyn Fn(String)) -> Res<Placa> {
    let pede = t!("Para abrir placa do {0}, instale o KiCad 10, que é gratuito e faz a conversão, ou exporte em ODB++ ou IPC-2581 e abra esse arquivo.", programa);
    let Some(cli) = kicad_cli() else { return Err(Erro(pede)) };
    let d = pasta_nova(pasta)?;
    let apagar = |r| {
        let _ = std::fs::remove_dir_all(&d);
        r
    };
    let saida_de = d.join("versao.txt");
    let mut c = comando(&cli);
    c.arg("version").stderr(Stdio::null());
    if let Ok(f) = std::fs::File::create(&saida_de) {
        c.stdout(f);
    }
    let v = rodar(c, Duration::from_secs(60)).and_then(|_| std::fs::read_to_string(&saida_de).ok()).map(|s| s.trim().to_string()).unwrap_or_default();
    let maior: String = v.chars().take_while(|c| c.is_ascii_digit()).collect();
    if maior.parse::<u64>().map_or(false, |m| m < 10) {
        return apagar(Err(erro!("O KiCad instalado é o {0}, que não converte placa do {1}. Atualize para o KiCad 10, ou exporte em ODB++ ou IPC-2581 e abra esse arquivo.", v, programa)));
    }
    avisar(t!("Convertendo a placa do {0} com o KiCad…", programa));
    // trabalha numa cópia: o arquivo da pessoa nunca é tocado
    let copia = d.join(format!("placa{}", Path::new(caminho).extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default()));
    let sai = Path::new(pasta).join(format!("{}.kicad_pcb", Path::new(caminho).file_stem().map(|x| x.to_string_lossy().into_owned()).unwrap_or_default()));
    let registro = d.join("registro.txt");
    let feito = std::fs::copy(caminho, &copia).ok().and_then(|_| std::fs::File::create(&registro).ok()).and_then(|log| {
        let mut c = comando(&cli);
        c.args(["pcb", "import", "--format", "auto", "-o"]).arg(&sai).arg(&copia).current_dir(&d).stderr(log.try_clone().ok()?).stdout(log);
        rodar(c, Duration::from_secs(600))
    });
    let Some(estado) = feito else {
        return apagar(Err(erro!("O KiCad não converteu esta placa. {0}", pede)));
    };
    if sai.metadata().map_or(true, |m| !m.is_file() || m.len() < 100) {
        let texto: String = std::fs::read(&registro).map(|b| String::from_utf8_lossy(&b[..b.len().min(3000)]).into_owned()).unwrap_or_default();
        eprintln!("[kicad] código {:?}: {}", estado.code(), texto);
        return apagar(Err(erro!("O KiCad instalado não converteu esta placa. {0}", pede)));
    }
    let _ = std::fs::remove_dir_all(&d);
    let mut p = kicad::ler_kicad(&sai.to_string_lossy())?;
    p.caminho = caminho.to_string();
    p.y_invertido = true;
    p.avisos.insert(0, t!("Placa do {0} convertida pelo KiCad. Confira se os planos de cobre estão preenchidos.", programa));
    Ok(p)
}

/// Qualquer formato conhecido -> Placa. `pasta` é temporária.
pub fn abrir_placa(caminho: &str, pasta: &str, avisar: &dyn Fn(String)) -> Res<Placa> {
    // arquivo pela metade ou de versão desconhecida: cada formato quebra num lugar diferente
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| abrir(caminho, pasta, avisar))) {
        Ok(r) => r.map(limpar),
        Err(_) => Err(erro!("Não foi possível ler {0}. O arquivo pode estar incompleto ou ser de uma versão não suportada. Salve o arquivo novamente, ou exporte em ODB++ ou IPC-2581.", nome_de(caminho))),
    }
}

fn abrir(caminho: &str, pasta: &str, avisar: &dyn Fn(String)) -> Res<Placa> {
    let (nome, ext) = (nome_de(caminho), extensao(caminho));
    let c = Path::new(caminho);
    if c.is_dir() {
        if odb::eh_odb(caminho) {
            return odb::ler_odb(caminho).map(com_rede);
        }
        let achadas: Vec<PathBuf> = [".kicad_pcb", ".PcbDoc", ".brd"].iter().flat_map(|e| com_extensao(c, e)).filter(|a| !nome_de(&a.to_string_lossy()).starts_with("_autosave")).collect();
        if achadas.len() == 1 {
            return abrir(&achadas[0].to_string_lossy(), pasta, avisar);
        }
        return Err(erro!("A pasta {0} não é ODB++. Abra o arquivo da placa.", nome));
    }
    if [".kicad_pro", ".kicad_sch", ".prjpcb", ".schdoc", ".sch"].contains(&ext.as_str()) {
        return abrir(&do_projeto(caminho)?, pasta, avisar);
    }
    let ini = comeco(caminho, 6000)?;
    let sem_espaco = &ini[ini.iter().position(|b| !b.is_ascii_whitespace()).unwrap_or(ini.len())..];
    let tem = |x: &[u8]| ini.windows(x.len()).any(|w| w == x);
    if sem_espaco.starts_with(b"(kicad_pcb") || ext == ".kicad_pcb" {
        let mut p = kicad::ler_kicad(caminho)?;
        p.y_invertido = true; // a posição mostrada tem de ser a mesma que o KiCad mostra
        return Ok(p);
    }
    if ini.starts_with(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]) || ALTIUM.contains(&ext.as_str()) {
        return altium::ler_altium(caminho, Some(pasta));
    }
    if ini.starts_with(b"PK\x03\x04") {
        if odb::eh_odb(caminho) && !tem_placa(caminho) {
            return odb::ler_odb(caminho).map(com_rede);
        }
        let mut p = abrir(&do_zip(caminho, pasta)?, pasta, avisar)?;
        p.local = std::mem::replace(&mut p.caminho, caminho.to_string());
        return Ok(p);
    }
    if tem(b"<eagle") {
        return eagle::ler_eagle(caminho);
    }
    if ini.starts_with(&[0x1f, 0x8b]) || ini.get(257..262) == Some(b"ustar") || ext == ".tgz" || ext == ".tar" {
        if !odb::eh_odb(caminho) {
            return Err(erro!("{0} está corrompido ou não é ODB++.", nome));
        }
        return odb::ler_odb(caminho).map(com_rede);
    }
    if GERBER.contains(&ext.as_str()) || [&b"G04"[..], b"%FS", b"%MO", b"M48", b"%TF"].iter().any(|x| sem_espaco.starts_with(x)) {
        return Err(de_gerber());
    }
    if ext == ".brd" {
        if ini.starts_with(&[0x10, 0x00]) || ini.starts_with(&[0x10, 0x80]) {
            return Err(erro!("{0} é de uma versão do Eagle anterior à 6. Abra no Eagle ou no Fusion, salve novamente e abra o arquivo salvo.", nome));
        }
        if ini.starts_with(b"PCBNEW") {
            return Err(erro!("{0} é de uma versão antiga do KiCad. Abra no KiCad atual, salve como .kicad_pcb e abra o arquivo salvo.", nome));
        }
        return pelo_kicad(caminho, pasta, "Allegro", avisar);
    }
    if sem_espaco.starts_with(b"!PADS") || ext == ".asc" {
        return pelo_kicad(caminho, pasta, "PADS", avisar);
    }
    if OUTROS.contains(&ext.as_str()) {
        return pelo_kicad(caminho, pasta, match ext.as_str() { ".cpa" => "CADSTAR", ".pcb" => "P-CAD", _ => "Allegro" }, avisar);
    }
    ipc2581::ler(caminho).map(com_rede)
}

/// Plugue de cabo e anotação desenhados ao lado da placa não são componentes dela.
fn limpar(mut placa: Placa) -> Placa {
    if let Some([x0, y0, x1, y1]) = crate::geo::limites_de_pontos(placa.contorno.iter()) {
        let com_pad: HashSet<&str> = placa.pads.iter().filter(|p| !p.peca.is_empty()).map(|p| p.peca.as_str()).collect();
        let fora: HashSet<String> = placa.pecas.iter().filter(|p| !com_pad.contains(p.ref_.as_str()) && !(x0 - 2.0 <= p.x && p.x <= x1 + 2.0 && y0 - 2.0 <= p.y && p.y <= y1 + 2.0)).map(|p| p.ref_.clone()).collect();
        if !fora.is_empty() {
            placa.pecas.retain(|p| !fora.contains(&p.ref_));
            placa.esquecer_indices();
        }
    }
    placa
}

fn com_rede(mut placa: Placa) -> Placa {
    let avisos = malhas::dar_rede(&mut placa);
    placa.avisos.extend(avisos);
    placa
}

fn tem_placa(caminho: &str) -> bool {
    std::fs::File::open(caminho).ok().and_then(|a| zip::ZipArchive::new(a).ok()).map_or(false, |z| z.file_names().any(|n| termina(n, &[".kicad_pcb"]) || termina(n, &ALTIUM)))
}
