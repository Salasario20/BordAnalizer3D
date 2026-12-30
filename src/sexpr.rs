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
        let r = ler_sem("(pts (xy 1.5 -2) (xy a 3) (xy 1 2 3))", &[]).unwrap();
        assert_eq!((r.itens()[1].nome(), r.itens()[1].f(1), r.itens()[1].f(2), r.itens()[2].f(1), r.itens()[3].itens().len()), ("xy", 1.5, -2.0, 0.0, 4));
    }
}
