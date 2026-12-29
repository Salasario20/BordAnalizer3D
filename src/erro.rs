//! Erro com a mensagem pronta para mostrar a quem usa o programa.

#[derive(Debug, Clone)]
pub struct Erro(pub String);

impl std::fmt::Display for Erro {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Erro {}

pub type Res<T> = Result<T, Erro>;

/// Atalho: `erro!("Texto com {0}", valor)` devolve `Err(Erro)` já no idioma atual.
#[macro_export]
macro_rules! erro {
    ($m:expr $(, $a:expr)* $(,)?) => { $crate::erro::Erro($crate::t!($m $(, $a)*)) };
}
