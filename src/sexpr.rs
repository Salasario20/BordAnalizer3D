//! Texto dos arquivos do KiCad: listas entre parênteses.

use std::borrow::Cow;

use crate::geo::P;

/// Um item do arquivo. O texto aponta para dentro do arquivo lido, sem cópia: uma placa grande tem dezenas de milhões de itens.
#[derive(Debug, Clone, PartialEq)]
pub enum No<'a> {
    T(Cow<'a, str>),
    L(Vec<No<'a>>),
    /// `(xy x y)` já em números. Só o leitor da placa pede esta forma: os planos preenchidos têm milhões de pontos.
    XY(f64, f64),
}

impl<'a> No<'a> {
    /// Cópia que não depende mais do texto do arquivo.
    pub fn dono(self) -> No<'static> {
        match self {
            No::T(s) => No::T(Cow::Owned(s.into_owned())),
            No::XY(x, y) => No::XY(x, y),
            No::L(v) => No::L(v.into_iter().map(No::dono).collect()),
        }
    }

    pub fn texto(&self) -> Option<&str> {
        match self {
            No::T(s) => Some(s),
            _ => None,
        }
    }
    pub fn lista(&self) -> Option<&[No<'a>]> {
        match self {
            No::L(v) => Some(v),
            _ => None,
        }
    }
    /// A palavra que abre a lista.
    pub fn nome(&self) -> &str {
        if let No::XY(..) = self {
            return "xy";
        }
        self.lista().and_then(|l| l.first()).and_then(|x| x.texto()).unwrap_or("")
    }
    /// Texto do item `i` da lista ("" quando não há ou não é texto).
    pub fn s(&self, i: usize) -> &str {
        self.lista().and_then(|l| l.get(i)).and_then(|x| x.texto()).unwrap_or("")
    }
    pub fn tem(&self, i: usize) -> bool {
        self.lista().map_or(false, |l| l.len() > i)
    }
    pub fn f(&self, i: usize) -> f64 {
        if let No::XY(x, y) = self {
            return match i { 1 => *x, 2 => *y, _ => 0.0 };
        }
        self.s(i).parse().unwrap_or(0.0)
    }
    pub fn itens(&self) -> &[No<'a>] {
        self.lista().unwrap_or(&[])
    }
    /// Os itens depois do nome.
    pub fn resto(&self) -> &[No<'a>] {
        let l = self.itens();
        if l.is_empty() { l } else { &l[1..] }
    }
    pub fn um(&self, nome: &str) -> Option<&No<'a>> {
        self.itens().iter().find(|x| x.lista().is_some() && x.nome() == nome)
    }
    pub fn todos<'b>(&'b self, nome: &'b str) -> impl Iterator<Item = &'b No<'a>> + 'b {
        self.itens().iter().filter(move |x| x.lista().is_some() && x.nome() == nome)
    }
    /// Primeiro valor de `(nome valor ...)`, quando é texto.
    pub fn val(&self, nome: &str) -> Option<&str> {
        self.um(nome).and_then(|x| x.itens().get(1)).and_then(|x| x.texto())
    }
    pub fn num(&self, nome: &str, padrao: f64) -> f64 {
        self.val(nome).and_then(|v| v.parse().ok()).unwrap_or(padrao)
    }
    /// `(hide yes)`, `(hide)` ou a palavra solta `hide`.
    pub fn sim(&self, nome: &str) -> bool {
        match self.um(nome) {
            Some(x) => !x.tem(1) || x.s(1) != "no",
            None => self.resto().iter().any(|x| x.texto() == Some(nome)),
        }
    }
    /// `(nome x y)` com o Y invertido: no KiCad ele cresce para baixo.
    pub fn xy(&self, nome: &str) -> Option<P> {
        self.um(nome).map(|x| [x.f(1), -x.f(2)])
    }
    /// A palavra solta aparece entre os itens?
    pub fn palavra(&self, p: &str) -> bool {
        self.itens().iter().any(|x| x.texto() == Some(p))
    }
}

/// Lê o texto inteiro e devolve a primeira lista. Erro 1: parêntese sobrando; 2: arquivo cortado.
pub fn ler(t: &str) -> Result<No<'_>, i32> {
    ler_com(t, &[], false)
}

/// Leitura para a placa: descarta as listas que começam por uma das palavras de `fora` (identificadores que o leitor não usa) e guarda cada `(xy x y)` como dois números.
#[cfg(test)]
pub fn ler_sem<'a>(t: &'a str, fora: &[&str]) -> Result<No<'a>, i32> {
    ler_com(t, fora, true)
}

fn ler_com<'a>(t: &'a str, fora: &[&str], pontos: bool) -> Result<No<'a>, i32> {
    let b = t.as_bytes();
    let mut pilha: Vec<Vec<No<'a>>> = vec![Vec::new()];
    let mut i = 0;
    let branco = |c: u8| matches!(c, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c);
    while i < b.len() {
        match b[i] {
            c if branco(c) => i += 1,
            b'(' => {
                pilha.push(Vec::with_capacity(4));
                i += 1;
            }
            b')' => {
                if pilha.len() < 2 {
                    return Err(1);
                }
                let l = pilha.pop().unwrap();
                i += 1;
                if !fora.is_empty() {
                    if let Some(No::T(n)) = l.first() {
                        if fora.contains(&n.as_ref()) {
                            continue;
                        }
                    }
                }
                if pontos && l.len() == 3 {
                    if let [No::T(n), No::T(x), No::T(y)] = &l[..] {
                        if n == "xy" {
                            pilha.last_mut().unwrap().push(No::XY(x.parse().unwrap_or(0.0), y.parse().unwrap_or(0.0)));
                            continue;
                        }
                    }
                }
                pilha.last_mut().unwrap().push(No::L(l));
            }
            b'"' => {
                i += 1;
                let ini = i;
                // sem barra invertida o texto é usado direto do arquivo
                while i < b.len() && b[i] != b'"' && b[i] != b'\\' {
                    i += 1;
                }
                if *b.get(i).ok_or(2)? == b'"' {
                    pilha.last_mut().unwrap().push(No::T(Cow::Borrowed(&t[ini..i])));
                    i += 1;
                    continue;
                }
                let mut s: Vec<u8> = b[ini..i].to_vec();
                loop {
                    let c = *b.get(i).ok_or(2)?;
                    i += 1;
                    match c {
                        b'"' => break,
                        b'\\' => {
                            let d = *b.get(i).ok_or(2)?;
                            i += 1;
                            match d {
                                b'"' | b'\\' => s.push(d),
                                b'n' => s.push(b'\n'),
                                _ => {
                                    s.push(b'\\');
                                    s.push(d);
                                }
                            }
                        }
                        _ => s.push(c),
                    }
                }
                pilha.last_mut().unwrap().push(No::T(Cow::Owned(String::from_utf8_lossy(&s).into_owned())));
            }
            _ => {
                let ini = i;
                while i < b.len() && !branco(b[i]) && !matches!(b[i], b'(' | b')' | b'"') {
                    i += 1;
                }
                pilha.last_mut().unwrap().push(No::T(Cow::Borrowed(&t[ini..i])));
            }
        }
    }
    if pilha.len() != 1 {
        return Err(2);
    }
    pilha.pop().unwrap().into_iter().next().ok_or(2)
}

/// Onde termina a lista que começa em `i` (um parêntese aberto), respeitando os textos entre aspas.
fn fim_da_lista(b: &[u8], mut i: usize) -> Result<usize, i32> {
    let mut fundo = 0usize;
    while i < b.len() {
        match b[i] {
            b'(' => fundo += 1,
            b')' => {
                fundo -= 1;
                if fundo == 0 {
                    return Ok(i + 1);
                }
            }
            b'"' => {
                i += 1;
                loop {
                    match *b.get(i).ok_or(2)? {
                        b'"' => break,
                        b'\\' => i += 2,
                        _ => i += 1,
                    }
                }
            }
            _ => {}
        }
        i += 1;
    }
    Err(2)
}

/// O arquivo da placa dividido pelos itens do primeiro nível. Só os itens pequenos de `leves` ficam lidos; os de `pesados` (trilhas, planos, componentes) guardam o trecho do texto e são lidos na hora de usar, um de cada vez.
/// Assim a memória não cresce com o tamanho do arquivo, e os trechos podem ser lidos em paralelo.
pub struct Partes<'a> {
    pub raiz: No<'a>,
    trechos: Vec<(&'a str, &'a str)>,
    fora: Vec<&'static str>,
}

impl<'a> Partes<'a> {
    /// Os trechos dos itens cujo nome passa em `quer`, na ordem do arquivo.
    pub fn trechos<'b>(&'b self, quer: impl Fn(&str) -> bool + 'b) -> impl Iterator<Item = &'a str> + 'b {
        self.trechos.iter().filter(move |(n, _)| quer(n)).map(|(_, t)| *t)
    }
    /// Lê um trecho. Já foi conferido na divisão: os parênteses fecham.
    pub fn ler(&self, trecho: &'a str) -> No<'a> {
        ler_com(trecho, &self.fora, true).unwrap_or(No::L(vec![]))
    }
}

/// Divide o arquivo. Erros como em `ler`.
pub fn partes<'a>(t: &'a str, fora: &[&'static str], leve: impl Fn(&str) -> bool, pesado: impl Fn(&str) -> bool) -> Result<Partes<'a>, i32> {
    let b = t.as_bytes();
    let branco = |c: u8| matches!(c, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c);
    let mut i = 0;
    while i < b.len() && b[i] != b'(' {
        if b[i] == b')' {
            return Err(1);
        }
        if !branco(b[i]) {
            // texto solto antes da primeira lista: a leitura comum decide
            return ler_com(t, fora, true).map(|raiz| Partes { raiz, trechos: vec![], fora: fora.to_vec() });
        }
        i += 1;
    }
    if i >= b.len() {
        return Err(2);
    }
    i += 1;
    let (mut raiz, mut trechos) = (Vec::new(), Vec::new());
    loop {
        while i < b.len() && branco(b[i]) {
            i += 1;
        }
        match *b.get(i).ok_or(2)? {
            b')' => {
                i += 1;
                break;
            }
            b'(' => {
                let fim = fim_da_lista(b, i)?;
                let mut k = i + 1;
                while k < fim && branco(b[k]) {
                    k += 1;
                }
                let ini = k;
                while k < fim && !branco(b[k]) && !matches!(b[k], b'(' | b')' | b'"') {
                    k += 1;
                }
                let nome = &t[ini..k];
                if pesado(nome) {
                    trechos.push((nome, &t[i..fim]));
                } else if leve(nome) {
                    raiz.push(ler_com(&t[i..fim], fora, true)?);
                }
                i = fim;
            }
            _ => {
                // palavra ou texto solto no primeiro nível
                let ini = i;
                if b[i] == b'"' {
                    i += 1;
                    loop {
                        match *b.get(i).ok_or(2)? {
                            b'"' => break,
                            b'\\' => i += 2,
                            _ => i += 1,
                        }
                    }
                    i += 1;
                } else {
                    while i < b.len() && !branco(b[i]) && !matches!(b[i], b'(' | b')' | b'"') {
                        i += 1;
                    }
                }
                raiz.push(ler_com(&t[ini..i], fora, false)?);
            }
        }
    }
    // depois da primeira lista: parêntese sobrando ou lista cortada ainda são erro
    let mut fundo = 0i64;
    while i < b.len() {
        match b[i] {
            b'(' => fundo += 1,
            b')' => {
                fundo -= 1;
                if fundo < 0 {
                    return Err(1);
                }
            }
            b'"' => {
                i += 1;
                loop {
                    match *b.get(i).ok_or(2)? {
                        b'"' => break,
                        b'\\' => i += 2,
                        _ => i += 1,
                    }
                }
            }
            _ => {}
        }
        i += 1;
    }
    if fundo != 0 {
        return Err(2);
    }
    Ok(Partes { raiz: No::L(raiz), trechos, fora: fora.to_vec() })
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn listas_textos_e_erros() {
        let r = ler("(a (b 1.5 \"x y\") c)").unwrap();
        assert_eq!(r.nome(), "a");
        assert_eq!(r.um("b").unwrap().s(2), "x y");
        assert_eq!(r.num("b", 0.0), 1.5);
        assert!(r.palavra("c") && r.sim("c") && !r.sim("d"));
        assert_eq!(ler(r#"("a\"b\\c\n" "ç" ())"#).unwrap().s(0), "a\"b\\c\n");
        assert_eq!(ler("(\"1\\t2\")").unwrap().s(0), "1\\t2");
        assert_eq!(ler("(a))"), Err(1));
        assert_eq!(ler("(a (b)"), Err(2));
        assert_eq!(ler("(a \"b"), Err(2));
        assert_eq!(ler(""), Err(2));
        assert_eq!(ler("(at 1 2)").map(|n| n.itens().len()), Ok(3));
        let r = ler_sem("(a (uuid \"1\") (b (tstamp 2) 3) uuid)", &["uuid", "tstamp"]).unwrap();
        assert_eq!((r.itens().len(), r.um("b").unwrap().itens().len(), r.s(2)), (3, 2, "uuid"));
        let p = partes("(k v (a 1) (b (c \")\") 2) \"x y\" (d) (b 3))", &[], |n| n == "a", |n| n == "b").unwrap();
        assert_eq!((p.raiz.itens().len(), p.raiz.s(0), p.raiz.s(3), p.raiz.num("a", 0.0)), (4, "k", "x y", 1.0));
        let l: Vec<No> = p.trechos(|n| n == "b").map(|t| p.ler(t)).collect();
        assert_eq!((l.len(), l[0].um("c").unwrap().s(1), l[1].f(1)), (2, ")", 3.0));
        for (t, e) in [("(a))", 1), ("(a (b)", 2), ("(a \"b", 2), ("", 2), (")", 1), ("(a) (b", 2), ("(a (b \"c)", 2)] {
            assert_eq!(partes(t, &[], |_| true, |_| false).err(), Some(e), "{t}");
        }
        let r = ler_sem("(pts (xy 1.5 -2) (xy a 3) (xy 1 2 3))", &[]).unwrap();
        assert_eq!((r.itens()[1].nome(), r.itens()[1].f(1), r.itens()[1].f(2), r.itens()[2].f(1), r.itens()[3].itens().len()), ("xy", 1.5, -2.0, 0.0, 4));
    }
}
