//! No Windows, põe o ícone e os dados de versão dentro do executável.

fn main() {
    println!("cargo:rerun-if-changed=web/icone.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut r = winresource::WindowsResource::new();
        r.set_icon("web/icone.ico");
        r.set("ProductName", "BordAnalizer3D");
        r.set("FileDescription", "BordAnalizer3D");
        r.set("LegalCopyright", "GPL-3.0-or-later");
        if let Err(e) = r.compile() {
            println!("cargo:warning=o ícone não entrou no executável: {e}");
        }
    }
}
