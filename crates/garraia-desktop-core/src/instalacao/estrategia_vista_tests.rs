//! Contrato da estrategia de atualizacao exibida na tela (#2085, S02).
//!
//! A tela precisa dizer, em texto, **quem e o dono dos arquivos** e como esta
//! instalacao sera atualizada: pelo gerenciador nativo, pelo updater Tauri,
//! substituindo o proprio AppImage ou instalando do zero. Sem isso o usuario ve
//! um botao "atualizar" sem saber o que ele vai fazer — e o updater Tauri pode
//! tentar sobrescrever um pacote deb/rpm, que e exatamente o que o criterio da
//! issue proibe.

use crate::instalacao::Origem;
use crate::instalacao::estrategia_vista::{ACAO_INFORMAR_ORIGEM, vista};

#[test]
fn pacote_nativo_mantem_o_gerenciador_como_dono_e_o_updater_nao_sobrescreve() {
    let v = vista(Some(Origem::Deb), Origem::Deb);
    assert_eq!(v.codigo, "gerenciador_nativo");
    assert!(v.gerenciador_codigo == Some("apt"));
    assert!(!v.updater_pode_sobrescrever, "deb pertence ao apt");
    assert!(!v.troca_de_formato);
    assert!(
        v.mensagem.contains("apt"),
        "mensagem nomeia o dono: {}",
        v.mensagem
    );
    assert_eq!(v.acao, Some("atualizar_pelo_gerenciador"));
}

#[test]
fn rpm_tambem_fica_sob_o_gerenciador() {
    let v = vista(Some(Origem::Rpm), Origem::Rpm);
    assert_eq!(v.codigo, "gerenciador_nativo");
    assert_eq!(v.gerenciador_codigo, Some("rpm"));
    assert!(!v.updater_pode_sobrescrever);
}

#[test]
fn appimage_e_substituido_pelo_proprio_arquivo_sem_gerenciador() {
    let v = vista(Some(Origem::AppImage), Origem::AppImage);
    assert_eq!(v.codigo, "appimage_manual");
    assert_eq!(v.gerenciador_codigo, None);
    assert!(!v.updater_pode_sobrescrever);
    assert_eq!(v.acao, Some("substituir_arquivo"));
    assert!(!v.troca_de_formato);
}

#[test]
fn instalacao_direta_e_dmg_ficam_com_o_updater_tauri() {
    for origem in [Origem::InstalacaoDireta, Origem::Dmg] {
        let v = vista(Some(origem), origem);
        assert_eq!(v.codigo, "updater_tauri", "{origem:?}");
        assert!(v.updater_pode_sobrescrever, "{origem:?}");
        assert_eq!(v.acao, Some("atualizar_pelo_updater"));
        assert!(!v.troca_de_formato, "{origem:?}");
    }
}

#[test]
fn nada_instalado_e_instalacao_nova() {
    let v = vista(None, Origem::InstalacaoDireta);
    assert_eq!(v.codigo, "instalacao_nova");
    assert_eq!(v.origem_atual, None);
    assert!(!v.updater_pode_sobrescrever);
    assert!(!v.troca_de_formato, "nao ha o que remover");
    assert_eq!(v.acao, None);
}

#[test]
fn origem_instalada_desconhecida_nao_promete_sobrescrita_segura() {
    let v = vista(Some(Origem::Desconhecida), Origem::Deb);
    assert_eq!(v.codigo, "indefinida");
    assert!(!v.updater_pode_sobrescrever);
    assert!(
        v.troca_de_formato,
        "sem saber o que existe, remover antes e obrigatorio"
    );
    assert_eq!(v.acao, Some(ACAO_INFORMAR_ORIGEM));
}

#[test]
fn origem_nova_desconhecida_tambem_e_indefinida() {
    // O plano recusa essa combinacao; a tela nao pode prometer um caminho
    // seguro que o executor nao tem.
    let v = vista(Some(Origem::Deb), Origem::Desconhecida);
    assert_eq!(v.codigo, "indefinida");
    assert!(v.troca_de_formato);
    assert_eq!(v.acao, Some(ACAO_INFORMAR_ORIGEM));
}

#[test]
fn troca_de_formato_avisa_remocao_previa_antes_de_instalar() {
    let v = vista(Some(Origem::Deb), Origem::AppImage);
    assert!(v.troca_de_formato);
    assert_eq!(v.acao, Some("remover_anterior_e_instalar"));
    assert!(
        v.mensagem.contains("remov"),
        "a mensagem tem de avisar da remocao: {}",
        v.mensagem
    );
    // A decisao de estrategia continua sendo a da origem nova (AppImage), mas
    // o caminho passa pela remocao do pacote antigo.
    assert_eq!(v.codigo, "appimage_manual");
}

#[test]
fn troca_entre_pacotes_nativos_nao_dispensa_remocao() {
    let v = vista(Some(Origem::Deb), Origem::Rpm);
    assert!(v.troca_de_formato);
    assert_eq!(v.codigo, "gerenciador_nativo");
    assert!(!v.updater_pode_sobrescrever);
}
