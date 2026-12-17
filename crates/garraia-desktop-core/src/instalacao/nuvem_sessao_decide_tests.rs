//! #2090 (S07/S26): a sessão em memória não deixa uma segunda conta — nem a
//! mesma conta em outra instância — substituir a conexão sem gesto explícito.
//!
//! A decisão é a mesma de [`super::nuvem_persistencia::decidir`]; aqui se prova
//! que ela vale também para a sessão que a tela desenha: recusa não vincula
//! nada, não perde a conexão anterior e não cria caminho de "conectado".

use super::nuvem::{Autorizacao, Estado};
use super::nuvem_persistencia::Intencao;
use super::nuvem_sessao::Sessao;

const BASE: &str = "https://garra.cloud";
const STATE: &str = "st-abc123";
const DESAFIO: &str = "challenge-de-prova";
const AGORA: u64 = 1_800_000_000;
const MODELO: &str = "garra-cloud-mini";

fn autorizacao(conta: &str, instancia: &str) -> Autorizacao {
    Autorizacao {
        contrato: super::nuvem::CONTRATO,
        conta: conta.to_string(),
        instancia: instancia.to_string(),
        modelos: vec![MODELO.to_string()],
    }
}

/// Sessão com um login aceito, esperando o vínculo da conta.
fn aguardando_conta() -> Sessao {
    let mut s = Sessao::nova();
    s.iniciar(BASE, STATE, DESAFIO, AGORA)
        .expect("inicio valido");
    s.retorno(&format!("code=uma-vez&state={STATE}"), AGORA + 5)
        .expect("retorno aceito");
    s
}

/// Sessão conectada na conta/instância dadas.
fn conectada(conta: &str, instancia: &str) -> Sessao {
    let mut s = aguardando_conta();
    s.vincular(autorizacao(conta, instancia))
        .expect("vinculo aceito");
    assert!(s.testar_sessao(MODELO, instancia).conectada());
    s
}

/// Novo login na mesma sessão: volta a `AguardandoConta`.
fn novo_login(s: &mut Sessao) {
    s.iniciar(BASE, STATE, DESAFIO, AGORA + 100)
        .expect("inicio valido");
    s.retorno(&format!("code=outra-vez&state={STATE}"), AGORA + 101)
        .expect("retorno aceito");
}

#[test]
fn outra_conta_nao_substitui_a_conectada_sem_desconectar() {
    let mut s = conectada("ana@teste.invalid", "inst-01");
    novo_login(&mut s);

    let erro = s
        .vincular(autorizacao("bia@teste.invalid", "inst-01"))
        .expect_err("outra conta exige desconectar");

    assert_eq!(erro.codigo, "conta_diferente_exige_desconectar", "{erro:?}");
    assert_eq!(erro.estado, Estado::AguardandoConta);
    assert!(!erro.conectada());
    // Nada foi vinculado: a prova de sessão continua não conectando.
    assert!(!s.testar_sessao(MODELO, "inst-01").conectada());
    assert_eq!(s.vista().codigo, "aguardando_conta");
}

#[test]
fn depois_de_desconectar_outra_conta_conecta() {
    let mut s = conectada("ana@teste.invalid", "inst-01");
    s.desconectar();
    novo_login(&mut s);

    let vista = s
        .vincular(autorizacao("bia@teste.invalid", "inst-01"))
        .expect("sem sessao anterior, conecta");
    assert_eq!(vista.codigo, "aguardando_conta");
    assert!(s.testar_sessao(MODELO, "inst-01").conectada());
}

#[test]
fn mesma_conta_em_outra_instancia_exige_confirmacao() {
    let mut s = conectada("ana@teste.invalid", "inst-01");
    novo_login(&mut s);

    let erro = s
        .vincular(autorizacao("ana@teste.invalid", "inst-02"))
        .expect_err("outra instancia exige confirmacao");

    assert_eq!(erro.codigo, "outra_instancia_exige_confirmacao", "{erro:?}");
    assert_eq!(erro.acao, Some("confirmar_outra_instancia"));
    assert!(!erro.conectada());
    // A recusa não consome o vínculo: com a confirmação, a mesma autorização entra.
    let vista = s
        .vincular_com(
            autorizacao("ana@teste.invalid", "inst-02"),
            Intencao::OutraInstanciaConfirmada,
        )
        .expect("confirmada");
    assert_eq!(vista.codigo, "aguardando_conta");
    assert!(s.testar_sessao(MODELO, "inst-02").conectada());
}

#[test]
fn mesma_conta_e_mesma_instancia_reutiliza_com_caixa_e_espaco_diferentes() {
    let mut s = conectada("Ana@Teste.Invalid", "inst-01");
    novo_login(&mut s);

    let vista = s
        .vincular(autorizacao("  ana@teste.invalid ", "inst-01"))
        .expect("mesma conta e mesma instancia");
    assert_eq!(vista.codigo, "aguardando_conta");
    assert!(s.testar_sessao(MODELO, "inst-01").conectada());
}

#[test]
fn recusa_nao_cita_a_conta_na_mensagem() {
    let mut s = conectada("ana@teste.invalid", "inst-01");
    novo_login(&mut s);

    let erro = s
        .vincular(autorizacao("segredo@teste.invalid", "inst-01"))
        .expect_err("outra conta recusada");
    assert!(
        !erro.mensagem.contains("segredo@teste.invalid") && !erro.mensagem.contains("ana@"),
        "mensagem vazou conta: {}",
        erro.mensagem
    );
}

#[test]
fn confirmar_pendente_aplica_a_autorizacao_recusada_e_limpa_o_pendente() {
    let mut s = conectada("ana@teste.invalid", "inst-01");
    novo_login(&mut s);

    let erro = s
        .vincular(autorizacao("ana@teste.invalid", "inst-02"))
        .expect_err("outra instancia exige confirmacao");
    assert_eq!(erro.codigo, "outra_instancia_exige_confirmacao", "{erro:?}");

    let vista = s
        .confirmar_pendente()
        .expect("confirmacao usa a autorizacao guardada");
    assert_eq!(vista.codigo, "aguardando_conta", "{vista:?}");
    assert!(s.testar_sessao(MODELO, "inst-02").conectada());

    // Confirmar de novo sem nova recusa não repete a ação.
    let erro = s.confirmar_pendente().expect_err("pendente foi consumido");
    assert_eq!(erro.codigo, "conectada", "{erro:?}");
    assert!(s.testar_sessao(MODELO, "inst-02").conectada());
}

#[test]
fn conta_diferente_nao_fica_pendente_para_confirmar() {
    let mut s = conectada("ana@teste.invalid", "inst-01");
    novo_login(&mut s);

    let erro = s
        .vincular(autorizacao("bia@teste.invalid", "inst-01"))
        .expect_err("outra conta exige desconectar");
    assert_eq!(erro.codigo, "conta_diferente_exige_desconectar", "{erro:?}");

    let erro = s
        .confirmar_pendente()
        .expect_err("conta diferente nunca vira confirmacao pendente");
    assert_eq!(erro.codigo, "aguardando_conta", "{erro:?}");
    assert!(!s.testar_sessao(MODELO, "inst-01").conectada());
    assert!(!s.testar_sessao(MODELO, "inst-02").conectada());
}

#[test]
fn cancelar_apaga_a_confirmacao_pendente() {
    let mut s = conectada("ana@teste.invalid", "inst-01");
    novo_login(&mut s);
    s.vincular(autorizacao("ana@teste.invalid", "inst-02"))
        .expect_err("outra instancia exige confirmacao");

    s.cancelar();

    let erro = s
        .confirmar_pendente()
        .expect_err("login cancelado nao aceita confirmacao antiga");
    assert_eq!(erro.codigo, "cancelada", "{erro:?}");
    assert!(!s.testar_sessao(MODELO, "inst-02").conectada());
}

#[test]
fn desconectar_apaga_a_confirmacao_pendente() {
    let mut s = conectada("ana@teste.invalid", "inst-01");
    novo_login(&mut s);
    s.vincular(autorizacao("ana@teste.invalid", "inst-02"))
        .expect_err("outra instancia exige confirmacao");

    s.desconectar();

    let erro = s
        .confirmar_pendente()
        .expect_err("desconectado nao aceita confirmacao antiga");
    assert_eq!(erro.codigo, "desconectado", "{erro:?}");
    assert!(!s.testar_sessao(MODELO, "inst-02").conectada());
}

#[test]
fn vincular_fora_de_aguardando_conta_nao_reescreve_a_guarda() {
    // Uma autorização que a conexão ignora (no-op fora de `AguardandoConta`,
    // aqui com contrato estranho) não pode virar a conta/instância guardada:
    // senão o login seguinte da outra conta passaria como "mesma conta".
    let mut s = conectada("ana@teste.invalid", "inst-01");
    let mut estranha = autorizacao("bia@teste.invalid", "inst-02");
    estranha.contrato = super::nuvem::CONTRATO + 998;
    let _ = s.vincular(estranha);
    let _ = s.vincular_com(
        autorizacao("bia@teste.invalid", "inst-02"),
        Intencao::OutraInstanciaConfirmada,
    );

    novo_login(&mut s);
    let erro = s
        .vincular(autorizacao("bia@teste.invalid", "inst-02"))
        .expect_err("a guarda continua sendo a da ana");
    assert_eq!(erro.codigo, "conta_diferente_exige_desconectar", "{erro:?}");
    assert_eq!(erro.acao, Some("desconectar"));
    assert!(!s.testar_sessao(MODELO, "inst-02").conectada());
}

#[test]
fn confirmar_instancia_com_conexao_ja_conectada_nao_move_a_guarda() {
    // Confirmação fora de `AguardandoConta` não vincula nada; a guarda segue
    // na instância realmente conectada.
    let mut s = conectada("ana@teste.invalid", "inst-01");
    let _ = s.vincular_com(
        autorizacao("ana@teste.invalid", "inst-02"),
        Intencao::OutraInstanciaConfirmada,
    );

    novo_login(&mut s);
    let erro = s
        .vincular(autorizacao("ana@teste.invalid", "inst-02"))
        .expect_err("inst-02 nunca foi vinculada");
    assert_eq!(erro.codigo, "outra_instancia_exige_confirmacao", "{erro:?}");
}
