//! Leitura rápida dos arquivos do KiCad para o BordAnalizer3D, chamada pelo Python (bordanalizer/nucleo.py) por uma interface C simples.
//!
//! Regras da interface: quem chama é dono do texto e informa o tamanho; nada aqui guarda ponteiro de fora.
//! `arvore` devolve memória daqui, liberada por `texto_fim`. Nenhuma função altera arquivo algum.

mod arvore;

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::slice::from_raw_parts;

/// Um pânico do Rust não pode atravessar a interface C: vira o valor de erro.
fn protegido<T>(erro: T, f: impl FnOnce() -> T) -> T {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or(erro)
}

/// Lê o texto do KiCad (parênteses aninhados) e devolve o mesmo conteúdo em JSON. `erro`: 1, parêntese sobrando; 2, arquivo cortado.
/// # Safety
/// `t` tem `n` bytes; `tam` e `erro` apontam para um item cada.
#[no_mangle]
pub unsafe extern "C" fn arvore(t: *const u8, n: usize, tam: *mut usize, erro: *mut i32) -> *mut u8 {
    let t = from_raw_parts(t, n);
    match protegido(Err(2), || arvore::para_json(t)) {
        Ok(v) => {
            let b = v.into_boxed_slice();
            *tam = b.len();
            *erro = 0;
            Box::into_raw(b) as *mut u8
        }
        Err(e) => {
            *tam = 0;
            *erro = e;
            std::ptr::null_mut()
        }
    }
}

/// # Safety
/// `p` e `n` vieram de `arvore`.
#[no_mangle]
pub unsafe extern "C" fn texto_fim(p: *mut u8, n: usize) {
    if !p.is_null() {
        drop(Box::from_raw(std::ptr::slice_from_raw_parts_mut(p, n)));
    }
}
