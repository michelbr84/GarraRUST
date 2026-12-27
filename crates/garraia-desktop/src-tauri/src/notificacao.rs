//! Notificacao do sistema, direto pelo `notify-rust`.
//!
//! Substitui o `tauri-plugin-notification`, que prende o `zbus` 5 no grafo
//! (RUSTSEC-2026-0724, sem correcao na linha 5). A identidade por plataforma e
//! a que o plugin montava, para o aviso continuar saindo como do Garra.

use notify_rust::Notification;

/// Monta a notificacao com a identidade do aplicativo em cada plataforma.
fn montar(identificador: &str, titulo: &str, corpo: &str, som: bool) -> Notification {
    let mut aviso = Notification::new();
    aviso.summary(titulo).body(corpo).auto_icon();
    if som {
        aviso.sound_name("default");
    }

    // Fora do instalado (`target/debug` e `target/release`) o AppUserModelID
    // nao esta registrado, e o Windows descartaria o aviso.
    #[cfg(windows)]
    if !rodando_do_target() {
        aviso.app_id(identificador);
    }
    #[cfg(target_os = "macos")]
    {
        // So a primeira chamada vale; as seguintes devolvem erro sem efeito.
        let _ = notify_rust::set_application(if tauri::is_dev() {
            "com.apple.Terminal"
        } else {
            identificador
        });
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    let _ = identificador;

    aviso
}

#[cfg(windows)]
fn rodando_do_target() -> bool {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(std::path::Path::to_path_buf))
        .is_some_and(|dir| dir.ends_with("target/debug") || dir.ends_with("target/release"))
}

/// Envia sem bloquear quem chama. Falha do servico de notificacao so vai para
/// o log: o aviso e acessorio, e a maquina pode nao ter um.
pub fn avisar(app: &tauri::AppHandle, titulo: &str, corpo: &str, som: bool) {
    let aviso = montar(&app.config().identifier, titulo, corpo, som);
    // `show()` faz E/S sincrona: fora das threads do runtime assincrono.
    tauri::async_runtime::spawn_blocking(move || {
        if let Err(e) = aviso.show() {
            eprintln!("[garra] notification error: {e}");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aviso_leva_titulo_corpo_e_som_so_quando_pedido() {
        let mudo = montar("org.garraia.desktop", "Titulo", "Corpo", false);
        assert_eq!(
            (mudo.summary.as_str(), mudo.body.as_str()),
            ("Titulo", "Corpo")
        );
        let com_som = montar("org.garraia.desktop", "Titulo", "Corpo", true);
        assert_ne!(format!("{mudo:?}"), format!("{com_som:?}"));
    }
}
