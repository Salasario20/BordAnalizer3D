//! Texto dos arquivos do KiCad: listas entre parênteses.

use crate::geo::P;

#[derive(Debug, Clone, PartialEq)]
pub enum No {
    T(String),
    L(Vec<No>),
}

pub static VAZIO: &[No] = &[];

impl No {
    pub fn texto(&self) -> Option<&str> {
        match self {
            No::T(s) => Some(s),
            No::L(_) => None,
        }
    }
    pub fn lista(&self) -> Option<&[No]> {
        match self {
            No::L(v) => Some(v),
            No::T(_) => None,
        }
    }
    /// A palavra que abre a lista.
    pub fn nome(&self) -> &str {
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
        self.s(i).parse().unwrap_or(0.0)
    }
    pub fn itens(&self) -> &[No] {
        self.lista().unwrap_or(VAZIO)
    }
    /// Os itens depois do nome.
    pub fn resto(&self) -> &[No] {
        let l = self.itens();
        if l.is_empty() { l } else { &l[1..] }
    }
    pub fn um(&self, nome: &str) -> Option<&No> {
        self.itens().iter().find(|x| x.lista().is_some() && x.nome() == nome)
    }
    pub fn todos<'a>(&'a self, nome: &'a str) -> impl Iterator<Item = &'a No> + 'a {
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
pub fn ler(t: &str) -> Result<No, i32> {
    let b = t.as_bytes();
    let mut pilha: Vec<Vec<No>> = vec![vec![]];
    let mut i = 0;
    let branco = |c: u8| matches!(c, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c);
    while i < b.len() {
        match b[i] {
            c if branco(c) => i += 1,
            b'(' => {
                pilha.push(vec![]);
                i += 1;
            }
            b')' => {
                if pilha.len() < 2 {
                    return Err(1);
                }
                let l = pilha.pop().unwrap();
                pilha.last_mut().unwrap().push(No::L(l));
                i += 1;
            }
            b'"' => {
                let mut s: Vec<u8> = vec![];
                i += 1;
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
                pilha.last_mut().unwrap().push(No::T(String::from_utf8_lossy(&s).into_owned()));
            }
            _ => {
                let ini = i;
                while i < b.len() && !branco(b[i]) && !matches!(b[i], b'(' | b')' | b'"') {
                    i += 1;
                }
                pilha.last_mut().unwrap().push(No::T(String::from_utf8_lossy(&b[ini..i]).into_owned()));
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
    }
}
