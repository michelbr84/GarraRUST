//! Testes da vista serializável do preparo de pacotes (#2094, S11).
//!
//! O que a tela consome é o que se testa aqui: estado estável, motivo estável e
//! — o ponto que motivou a vista — **nenhum comando de instalação quando a
//! leitura não foi medida**. Uma casca que trate `nao_medido` como `bloqueado`
//! manda instalar dependências que o sistema já tem.

use super::pacotes_linux::{Alvo, Gerenciador, Preparo};
use super::pacotes_sonda::{Leitura, MotivoNaoMedido};
use super::pacotes_vista::{alvo_de_codigo, alvo_do_asset, codigo_de_alvo, vista_do_preparo};

fn bloqueado() -> Preparo {
    Preparo::Bloqueado {
        faltando: vec!["libwebkit2gtk-4.1-0", "libgtk-3-0"],
        comando: "sudo apt-get install -y libwebkit2gtk-4.1-0 libgtk-3-0".to_string(),
        alternativa: None,
    }
}

#[test]
fn completo_sai_como_completo_e_sem_comando() {
    let leitura = Leitura::Medido(Preparo::Completo {
        opcionais_faltando: vec!["libayatana-appindicator3-1"],
    });
    let vista = vista_do_preparo(Alvo::Deb, &leitura);

    assert_eq!(vista.estado, "completo");
    assert!(vista.faltando.is_empty());
    assert_eq!(vista.opcionais_faltando, vec!["libayatana-appindicator3-1"]);
    assert_eq!(vista.comando, None);
    assert_eq!(vista.motivo, None);
}

#[test]
fn bloqueado_leva_a_lista_e_o_comando_do_core() {
    let vista = vista_do_preparo(Alvo::Deb, &Leitura::Medido(bloqueado()));

    assert_eq!(vista.estado, "bloqueado");
    assert_eq!(
        vista.faltando,
        vec!["libwebkit2gtk-4.1-0".to_string(), "libgtk-3-0".to_string()]
    );
    assert_eq!(
        vista.comando.as_deref(),
        Some("sudo apt-get install -y libwebkit2gtk-4.1-0 libgtk-3-0")
    );
    assert!(vista.opcionais_faltando.is_empty());
}

#[test]
fn leitura_nao_medida_nunca_vira_bloqueado_com_todas_as_dependencias() {
    // Um `dpkg-query` que respondeu em branco não prova ausência de pacote.
    // Se a vista preenchesse `faltando` com as obrigatórias, a tela mandaria
    // instalar o que o sistema já tem — o defeito que a sonda existe para evitar.
    for motivo in [
        MotivoNaoMedido::GerenciadorNaoIdentificado,
        MotivoNaoMedido::ListagemFalhou,
        MotivoNaoMedido::ListagemVazia,
    ] {
        let vista = vista_do_preparo(Alvo::Rpm, &Leitura::NaoMedido(motivo));

        assert_eq!(vista.estado, "nao_medido", "motivo {motivo:?}");
        assert!(
            vista.faltando.is_empty(),
            "motivo {motivo:?} nao pode afirmar pacote ausente"
        );
        assert!(vista.opcionais_faltando.is_empty(), "motivo {motivo:?}");
        assert!(
            vista.comando.is_none(),
            "motivo {motivo:?} nao pode exibir comando de instalacao"
        );
    }
}

#[test]
fn cada_motivo_de_nao_medido_tem_codigo_proprio_e_estavel() {
    let codigos: Vec<Option<String>> = [
        MotivoNaoMedido::GerenciadorNaoIdentificado,
        MotivoNaoMedido::ListagemFalhou,
        MotivoNaoMedido::ListagemVazia,
    ]
    .iter()
    .map(|m| vista_do_preparo(Alvo::Deb, &Leitura::NaoMedido(*m)).motivo)
    .collect();

    assert_eq!(
        codigos,
        vec![
            Some("gerenciador_nao_identificado".to_string()),
            Some("listagem_falhou".to_string()),
            Some("listagem_vazia".to_string()),
        ]
    );
}

#[test]
fn codigo_do_alvo_ida_e_volta_para_os_tres_formatos() {
    for alvo in Alvo::TODOS {
        let codigo = codigo_de_alvo(alvo);
        assert_eq!(alvo_de_codigo(codigo), Some(alvo), "codigo {codigo}");
    }
}

#[test]
fn alvo_desconhecido_nao_cai_no_default() {
    // Cair em `Deb` faria a tela medir outra coisa que o formato escolhido.
    for entrada in ["", "msi", "DEB ", "deb "] {
        assert_eq!(alvo_de_codigo(entrada), None, "entrada {entrada:?}");
    }
}

#[test]
fn vista_serializa_o_contrato_que_a_tela_le() {
    let vista = vista_do_preparo(
        Alvo::Deb,
        &Leitura::NaoMedido(MotivoNaoMedido::ListagemVazia),
    );
    let json = serde_json::to_value(&vista).expect("vista serializavel");

    assert_eq!(json["estado"], "nao_medido");
    assert_eq!(json["motivo"], "listagem_vazia");
    assert_eq!(json["alvo"], "deb");
    assert_eq!(json["faltando"].as_array().map(Vec::len), Some(0));
    assert!(json["comando"].is_null());
}

#[test]
fn gerenciador_desconhecido_nao_e_medido_mesmo_com_listagem() {
    // Fio de ponta: a sonda já recusa antes; a vista também não inventa comando
    // para um gerenciador que o core não anuncia.
    let leitura = super::pacotes_sonda::preparo_da_maquina(Alvo::Deb, &LeitorVazio);
    let vista = vista_do_preparo(Alvo::Deb, &leitura);
    assert_eq!(vista.estado, "nao_medido");
}

struct LeitorVazio;

impl super::pacotes_sonda::LeitorDePacotes for LeitorVazio {
    fn os_release(&self) -> Option<String> {
        None
    }

    fn listagem(&self, _gerenciador: &Gerenciador) -> Option<String> {
        Some("qualquer-coisa\n".to_string())
    }
}

#[test]
fn alvo_do_asset_traduz_o_formato_que_a_release_publica() {
    // O nome do asset da release é a única fonte do formato: a tela não pode
    // adivinhar `deb` num host rpm nem medir dependências do pacote errado.
    assert_eq!(alvo_do_asset("garraia_0.6.0_amd64.deb"), Some(Alvo::Deb));
    assert_eq!(
        alvo_do_asset("GARRAIA-0.6.0-1.x86_64.rpm"),
        Some(Alvo::Rpm)
    );
    assert_eq!(
        alvo_do_asset("garraia-0.6.0-x86_64.AppImage"),
        Some(Alvo::AppImage)
    );
}

#[test]
fn alvo_do_asset_de_formato_sem_preparo_e_none_em_vez_de_deb() {
    // DMG, MSI, NSIS e o binário por cópia não têm dependências medidas por
    // este preparo. Devolver `Deb` por omissão mandaria instalar pacote de
    // outra plataforma.
    assert_eq!(alvo_do_asset("garraia_0.6.0_x64-setup.exe"), None);
    assert_eq!(alvo_do_asset("garraia_0.6.0_x64.msi"), None);
    assert_eq!(alvo_do_asset("garraia_0.6.0_amd64.dmg"), None);
    assert_eq!(alvo_do_asset("garraia-linux-x86_64"), None);
    assert_eq!(alvo_do_asset(""), None);
}
