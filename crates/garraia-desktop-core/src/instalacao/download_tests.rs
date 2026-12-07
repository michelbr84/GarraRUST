//! Testes do download retomável/cancelável (#2085, S02).
//!
//! O transporte (HTTP Range) é da casca; aqui prova-se a decisão e a máquina de
//! estados: quando retomar, quando recomeçar, o que acontece ao cancelar e que
//! "baixado" nunca vira "verificado".

use super::download::*;

// ---------------------------------------------------------------------------
// Decisão de retomada (arquivo parcial em disco)
// ---------------------------------------------------------------------------

#[test]
fn sem_arquivo_parcial_baixa_integral() {
    assert_eq!(decidir(0, 100).expect("total valido"), Decisao::Integral);
}

#[test]
fn arquivo_parcial_retoma_do_tamanho_existente() {
    assert_eq!(
        decidir(40, 100).expect("total valido"),
        Decisao::Retomar { de: 40 }
    );
}

#[test]
fn arquivo_completo_so_precisa_verificar() {
    assert_eq!(decidir(100, 100).expect("total valido"), Decisao::Verificar);
}

#[test]
fn arquivo_maior_que_o_total_recomeca_do_zero() {
    // Parcial de outra release/arquivo truncado: confiar nele corromperia a
    // verificação, então o download recomeça em vez de retomar.
    assert_eq!(decidir(120, 100).expect("total valido"), Decisao::Integral);
}

#[test]
fn total_zero_e_recusado() {
    assert_eq!(decidir(0, 0), Err(ErroDownload::TotalInvalido));
}

// ---------------------------------------------------------------------------
// Máquina de estados
// ---------------------------------------------------------------------------

#[test]
fn download_soma_chunks_ate_o_total_e_fica_pronto_para_verificar() {
    let mut d = Download::iniciar(100).expect("total valido");
    d.receber(40).expect("chunk dentro do total");
    assert_eq!(d.baixado(), 40);
    assert!(!d.completo());

    d.receber(60).expect("chunk final");
    assert_eq!(d.baixado(), 100);
    assert!(d.completo());
    assert_eq!(d.estado(), EstadoDownload::Completo);
    // Completo é "pronto para verificar", nunca "verificado".
    assert!(d.requer_verificacao());
}

#[test]
fn chunk_alem_do_total_falha_sem_consumir_bytes() {
    let mut d = Download::iniciar(100).expect("total valido");
    d.receber(90).expect("primeiro chunk");

    assert_eq!(
        d.receber(20),
        Err(ErroDownload::ExcedeTotal {
            total: 100,
            atual: 110
        })
    );
    assert_eq!(
        d.baixado(),
        90,
        "bytes não são consumidos em chunk inválido"
    );
    assert_eq!(d.estado(), EstadoDownload::Falhou);
}

#[test]
fn cancelar_preserva_o_que_ja_foi_baixado_e_permite_retomar() {
    let mut d = Download::iniciar(100).expect("total valido");
    d.receber(30).expect("chunk");

    d.cancelar();
    assert_eq!(d.estado(), EstadoDownload::Cancelado);
    assert_eq!(d.baixado(), 30);

    // Retomar usa o parcial em disco (decisão) em vez de recomeçar.
    let retomar = decidir(d.baixado(), 100).expect("total valido");
    assert_eq!(retomar, Decisao::Retomar { de: 30 });

    let mut d = Download::retomar(100, 30).expect("retomada valida");
    d.receber(70).expect("restante");
    assert!(d.completo());
}

#[test]
fn receber_depois_de_cancelar_e_recusado() {
    // Cancelar sem o transporte parar não pode appendar bytes silenciosamente.
    let mut d = Download::iniciar(100).expect("total valido");
    d.receber(10).expect("chunk");
    d.cancelar();

    assert_eq!(d.receber(10), Err(ErroDownload::Cancelado));
    assert_eq!(d.baixado(), 10);
}

#[test]
fn retomar_com_parcial_maior_que_o_total_reinicia() {
    let d = Download::retomar(100, 150).expect("retomada valida");
    assert_eq!(d.baixado(), 0);
    assert_eq!(d.estado(), EstadoDownload::Baixando);
}

#[test]
fn reiniciar_zera_o_progresso() {
    let mut d = Download::retomar(100, 60).expect("retomada valida");
    d.reiniciar();
    assert_eq!(d.baixado(), 0);
    assert_eq!(d.estado(), EstadoDownload::Baixando);
}

#[test]
fn falha_de_rede_mantem_progresso_para_nova_tentativa() {
    let mut d = Download::iniciar(100).expect("total valido");
    d.receber(50).expect("chunk");
    d.falhar("conexao interrompida");
    assert_eq!(d.estado(), EstadoDownload::Falhou);
    assert_eq!(d.baixado(), 50, "tentativa seguinte retoma do parcial");

    let mut d = Download::retomar(100, d.baixado()).expect("retomada valida");
    d.receber(50).expect("restante");
    assert!(d.completo());
}

#[test]
fn receber_em_download_completo_e_recusado() {
    let mut d = Download::iniciar(10).expect("total valido");
    d.receber(10).expect("chunk final");
    assert_eq!(d.receber(1), Err(ErroDownload::JaCompleto));
}
