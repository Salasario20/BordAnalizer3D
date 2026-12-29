//! A janela do programa: uma moldura nativa com a tela dentro (WebView2 no Windows, WebKit no Linux e no macOS).

use std::sync::Arc;

use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tao::window::{Icon, WindowBuilder};
use wry::{DragDropEvent, WebContext, WebViewBuilder};

use crate::ponte::{Nativo, Ponte, NOME};
use crate::registro;

enum Aviso {
    Zoom(f64),
}

struct DaJanela {
    fio: std::sync::Mutex<EventLoopProxy<Aviso>>,
}

impl Nativo for DaJanela {
    fn escolher(&self, titulo: &str, filtros: &[(String, Vec<String>)], pasta: Option<&str>) -> Option<String> {
        let mut d = rfd::FileDialog::new().set_title(titulo);
        for (nome, exts) in filtros {
            d = d.add_filter(nome, exts);
        }
        if let Some(p) = pasta {
            d = d.set_directory(p);
        }
        d.pick_file().map(|p| p.to_string_lossy().into_owned())
    }

    fn zoom(&self, fator: f64) {
        let _ = self.fio.lock().unwrap().send_event(Aviso::Zoom(fator));
    }
}

/// Abre a janela em `endereco` e só volta quando ela é fechada. Err quando a janela não pôde ser criada.
pub fn executar(ponte: Arc<Ponte>, endereco: &str) -> Result<(), String> {
    let laco = EventLoopBuilder::<Aviso>::with_user_event().build();
    let icone = Icon::from_rgba(include_bytes!("../dados/icone-64.rgba").to_vec(), 64, 64).ok();
    let janela = WindowBuilder::new().with_title(NOME).with_inner_size(LogicalSize::new(1500.0, 900.0)).with_min_inner_size(LogicalSize::new(980.0, 620.0)).with_window_icon(icone).build(&laco).map_err(|e| e.to_string())?;
    // os dados do navegador embutido ficam na pasta do usuário: a do programa pode não aceitar gravação
    let mut contexto = WebContext::new(Some(ponte.s.pasta.join("navegador")));
    let para_soltar = ponte.clone();
    let construtor = WebViewBuilder::with_web_context(&mut contexto)
        .with_url(endereco)
        .with_background_color((16, 18, 22, 255))
        .with_devtools(std::env::var_os("BORD_DEPURAR").is_some())
        .with_drag_drop_handler(move |e| {
            if let DragDropEvent::Drop { paths, .. } = e {
                if let Some(c) = paths.first() {
                    para_soltar.emitir("soltaram", serde_json::json!(c.to_string_lossy()));
                }
            }
            true
        });
    #[cfg(not(target_os = "linux"))]
    let vista = construtor.build(&janela);
    #[cfg(target_os = "linux")]
    let vista = {
        use tao::platform::unix::WindowExtUnix;
        use wry::WebViewBuilderExtUnix;
        construtor.build_gtk(janela.default_vbox().ok_or("sem área para a tela")?)
    };
    let vista = vista.map_err(|e| e.to_string())?;
    let escala = ponte.s.opcoes(None)["escala"].as_f64().unwrap_or(1.0);
    let _ = vista.zoom(escala);
    ponte.com_nativo(Arc::new(DaJanela { fio: std::sync::Mutex::new(laco.create_proxy()) }));
    registro::escrever("[janela] aberta");
    laco.run(move |evento, _, fluxo| {
        *fluxo = ControlFlow::Wait;
        let _ = &janela;
        match evento {
            Event::UserEvent(Aviso::Zoom(v)) => {
                let _ = vista.zoom(v);
            }
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => *fluxo = ControlFlow::Exit,
            _ => {}
        }
    })
}
