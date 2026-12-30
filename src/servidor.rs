//! Atende a tela por HTTP, só para o próprio computador. Usado nos testes sem monitor e quando a janela nativa não abre.

use std::io::Read;
use std::sync::Arc;

use crate::ponte::Ponte;

pub struct Servidor {
    pub porta: u16,
    http: Arc<tiny_http::Server>,
}

impl Servidor {
    /// Abre a porta (0 = qualquer uma livre) em 127.0.0.1.
    pub fn abrir(porta: u16) -> Result<Self, String> {
        let http = tiny_http::Server::http(("127.0.0.1", porta)).map_err(|e| e.to_string())?;
        let porta = http.server_addr().to_ip().map(|a| a.port()).unwrap_or(porta);
        Ok(Servidor { porta, http: Arc::new(http) })
    }

    pub fn endereco(&self) -> String {
        format!("http://127.0.0.1:{}/", self.porta)
    }

    /// Atende até o programa terminar. Cada pedido tem a sua linha de execução: o de avisos fica aberto esperando novidade.
    pub fn atender(&self, ponte: Arc<Ponte>) {
        let aceitos = [format!("127.0.0.1:{}", self.porta), format!("localhost:{}", self.porta)];
        for mut pedido in self.http.incoming_requests() {
            let (ponte, aceitos) = (ponte.clone(), aceitos.clone());
            std::thread::spawn(move || {
                let cab = |nome: &str| pedido.headers().iter().find(|h| h.field.as_str().as_str().eq_ignore_ascii_case(nome)).map(|h| h.value.as_str().to_string());
                // página de outro endereço não conversa com o programa
                let de_casa = cab("Host").map_or(false, |h| aceitos.contains(&h));
                let chave = cab("X-Bord");
                let metodo = pedido.method().as_str().to_uppercase();
                let endereco = pedido.url().to_string();
                let mut corpo = vec![];
                let _ = pedido.as_reader().take(64 * 1024 * 1024).read_to_end(&mut corpo);
                let r = if de_casa { ponte.responder(&metodo, &endereco, chave.as_deref(), &corpo) } else { crate::ponte::Resposta { estado: 403, tipo: "text/plain", corpo: b"recusado".to_vec(), gzip: false } };
                let gzip = r.gzip;
                let mut resposta = tiny_http::Response::from_data(r.corpo).with_status_code(r.estado);
                for (k, v) in [("Content-Type", r.tipo), ("Cache-Control", "no-store"), ("X-Content-Type-Options", "nosniff")] {
                    if let Ok(h) = tiny_http::Header::from_bytes(k.as_bytes(), v.as_bytes()) {
                        resposta.add_header(h);
                    }
                }
                if gzip {
                    if let Ok(h) = tiny_http::Header::from_bytes(&b"Content-Encoding"[..], &b"gzip"[..]) {
                        resposta.add_header(h);
                    }
                }
                let _ = pedido.respond(resposta);
            });
        }
    }
}
