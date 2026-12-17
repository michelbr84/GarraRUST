//! Testes da política de diretório do programa (#2085, S02).

use super::destino::{Destino, ErroDestino, decidir};
use crate::instalacao::{Gerenciador, Origem};
use crate::locate::Platform;
use std::path::{Path, PathBuf};

fn home() -> PathBuf {
    PathBuf::from("/home/u")
}

#[test]
fn pacote_nativo_nunca_oferece_escolha() {
    // Um `.deb` com diretório "alternativo" teria a escolha desfeita pelo
    // gerenciador no próximo upgrade; recusar é o que preserva a promessa.
    for (origem, gerenciador) in [
        (Origem::Deb, Gerenciador::Apt),
        (Origem::Rpm, Gerenciador::Rpm),
        (Origem::Msi, Gerenciador::Msi),
        (Origem::Nsis, Gerenciador::Nsis),
    ] {
        let r = decidir(
            origem,
            Platform::Linux,
            Some(Path::new("/home/u/bin/garraia")),
            Some(&home()),
            None,
            true,
            false,
        );
        assert_eq!(r, Err(ErroDestino::EscolhaFixada(gerenciador)));
        assert_eq!(
            decidir(
                origem,
                Platform::Linux,
                None,
                Some(&home()),
                None,
                true,
                false
            ),
            Ok(Destino::DoGerenciador(gerenciador))
        );
    }
}

#[test]
fn appimage_sem_local_bin_usa_usr_local_com_elevacao() {
    let r = decidir(
        Origem::AppImage,
        Platform::Linux,
        None,
        Some(&home()),
        None,
        false,
        false,
    );
    assert_eq!(
        r,
        Ok(Destino::Direto {
            caminho: PathBuf::from("/usr/local/bin"),
            elevacao: true,
        })
    );
}

#[test]
fn appimage_com_local_bin_no_path_instala_sem_elevacao() {
    let r = decidir(
        Origem::AppImage,
        Platform::Linux,
        None,
        Some(&home()),
        None,
        true,
        false,
    );
    assert_eq!(
        r,
        Ok(Destino::Direto {
            caminho: home().join(".local/bin"),
            elevacao: false,
        })
    );
}

#[test]
fn escolha_explicita_vale_para_instalacao_direta() {
    let pedido = Path::new("/home/u/opt/garraia");
    let r = decidir(
        Origem::InstalacaoDireta,
        Platform::Linux,
        Some(pedido),
        Some(&home()),
        None,
        false,
        false,
    );
    assert_eq!(
        r,
        Ok(Destino::Direto {
            caminho: pedido.to_path_buf(),
            elevacao: false,
        })
    );
    assert!(r.unwrap().escolhivel());
}

#[test]
fn caminho_do_sistema_e_recusado_mas_usr_local_e_aceito() {
    for sistema in ["/bin", "/sbin", "/usr/bin", "/usr/sbin", "/etc"] {
        let pedido = Path::new(sistema).join("garraia");
        let r = decidir(
            Origem::InstalacaoDireta,
            Platform::Linux,
            Some(&pedido),
            Some(&home()),
            None,
            true,
            false,
        );
        assert_eq!(
            r,
            Err(ErroDestino::Sistema(pedido.to_string_lossy().into_owned()))
        );
    }

    let pedido = Path::new("/usr/local/bin/garraia");
    assert_eq!(
        decidir(
            Origem::InstalacaoDireta,
            Platform::Linux,
            Some(pedido),
            Some(&home()),
            None,
            false,
            false,
        ),
        Ok(Destino::Direto {
            caminho: pedido.to_path_buf(),
            elevacao: true,
        })
    );
    assert_eq!(
        decidir(
            Origem::InstalacaoDireta,
            Platform::Linux,
            Some(pedido),
            Some(&home()),
            None,
            false,
            true,
        ),
        Ok(Destino::Direto {
            caminho: pedido.to_path_buf(),
            elevacao: false,
        })
    );
}

#[test]
fn caminho_relativo_ou_com_ponto_ponto_e_recusado() {
    assert_eq!(
        decidir(
            Origem::AppImage,
            Platform::Linux,
            Some(Path::new("bin/garraia")),
            Some(&home()),
            None,
            true,
            false,
        ),
        Err(ErroDestino::Relativo)
    );
    assert_eq!(
        decidir(
            Origem::AppImage,
            Platform::Linux,
            Some(Path::new("/home/u/../etc/garraia")),
            Some(&home()),
            None,
            true,
            false,
        ),
        Err(ErroDestino::NaoNormalizado)
    );
}

#[test]
fn windows_exige_unidade_e_recusa_ponto_ponto() {
    // `Path::is_absolute` responde pelo SO que compila, não pelo SO do
    // produto: num runner Windows o caminho Unix destes testes não é
    // absoluto. A política segue a plataforma declarada.
    let pedido = Path::new("C:\\Users\\u\\opt\\garraia");
    assert_eq!(
        decidir(
            Origem::InstalacaoDireta,
            Platform::Windows,
            Some(pedido),
            Some(&home()),
            None,
            false,
            false,
        ),
        Ok(Destino::Direto {
            caminho: pedido.to_path_buf(),
            elevacao: false,
        })
    );
    for sistema in ["/home/u/opt/garraia", "bin\\garraia"] {
        assert_eq!(
            decidir(
                Origem::InstalacaoDireta,
                Platform::Windows,
                Some(Path::new(sistema)),
                Some(&home()),
                None,
                false,
                false,
            ),
            Err(ErroDestino::Relativo)
        );
    }
    assert_eq!(
        decidir(
            Origem::InstalacaoDireta,
            Platform::Windows,
            Some(Path::new("C:\\Users\\u\\..\\Windows\\garraia")),
            Some(&home()),
            None,
            false,
            false,
        ),
        Err(ErroDestino::NaoNormalizado)
    );
}

#[test]
fn termux_usa_prefixo_e_dmg_usa_applications() {
    let prefixo = Path::new("/data/data/com.termux/files/usr");
    assert_eq!(
        decidir(
            Origem::AppImage,
            Platform::Other,
            None,
            None,
            Some(prefixo),
            false,
            false,
        ),
        Ok(Destino::Direto {
            caminho: prefixo.join("bin"),
            elevacao: false,
        })
    );

    assert_eq!(
        decidir(
            Origem::Dmg,
            Platform::MacOs,
            None,
            Some(&home()),
            None,
            false,
            false,
        ),
        Ok(Destino::Direto {
            caminho: home().join("Applications"),
            elevacao: false,
        })
    );
}

#[test]
fn origem_desconhecida_e_sem_home_recusam() {
    assert_eq!(
        decidir(
            Origem::Desconhecida,
            Platform::Linux,
            None,
            Some(&home()),
            None,
            true,
            false,
        ),
        Err(ErroDestino::OrigemDesconhecida)
    );
    assert_eq!(
        decidir(
            Origem::AppImage,
            Platform::Linux,
            None,
            None,
            None,
            true,
            false,
        ),
        Err(ErroDestino::SemHome)
    );
}
