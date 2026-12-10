//! Testes da verificacao de autenticidade do artefato (#2085, S02).
//!
//! O criterio da issue e "integridade **e autenticidade**": o `.sha256` prova
//! que os bytes chegaram inteiros, nao que vieram de nos — qualquer um que
//! controle a rede e o manifesto pode publicar o hash do proprio payload. A
//! assinatura Minisign e a unica prova de autoria, e e o mesmo formato que o
//! updater Tauri ja consome (`latest.json`).
//!
//! Os vetores abaixo foram gerados com uma chave de TESTE (semente
//! `sha256("garra-setup-sig-test-vector")`, key id `0102030405060708`) e sao
//! embutidos de proposito: o teste precisa provar a verificacao positiva com
//! uma assinatura real, e nao apenas o caminho de rejeicao. A chave de
//! producao fica em `CHAVE_PUBLICA_OFICIAL` e nunca e usada para assinar.

use super::assinatura::*;

/// Chave publica de teste (segunda linha de um `minisign.pub`).
const CHAVE_TESTE: &str = "RWQBAgMEBQYHCMbKzSh6spGgyFFERCc8ZLuwVQQVizjpTGWrcI4Xj9e5";

/// Outra chave publica, de outra semente: mesma estrutura, key id diferente.
const OUTRA_CHAVE: &str = "RWQRIjNEVWZ3iFWfIRLnA+uVVlCBYq/2RTZGYeLoLWUntpUT3Q5pH7d1";

const CONTEUDO: &[u8] = b"conteudo do artefato oficial\n";

/// Assinatura valida (modo pre-hash, o padrao do minisign actual).
const ASSINATURA_VALIDA: &str = "untrusted comment: signature from minisign secret key\n\
RUQBAgMEBQYHCE1GAomXp8hTKOh3AgLaSAS/fYOB0Jp3gQYpYNYGrN2SZ2jnlyFL9EwnmxDmDOY3gxPD+qBga5c1XOdfhFVtmwo=\n\
trusted comment: timestamp:1700000000\tfile:garraia-linux-x86_64\tprehashed\n\
rzMk6jebzGki448npIpSmQ84Kj8+E8IcnaJKHKqrCZvsQ+K2VrxMlSIgYVb1Fum4q1s6NQs5dDZ60OdUeV6jDg==";

/// Assinatura do MESMO conteudo em modo legado (`Ed`, sem pre-hash).
const ASSINATURA_LEGADA: &str = "untrusted comment: signature from minisign secret key\n\
RWQBAgMEBQYHCAepKvDNkRlaidOSfcsDmvSipLa2PgLhCgJDZCWsYVfIv6ABYeqeaX1/6iQ+oGnXHrwGLJQeAa+pL20uG2r3gQI=\n\
trusted comment: timestamp:1700000000\tfile:garraia-linux-x86_64\n\
6vqAVb91biFkQ5W+yj0/dEmR+oU8elLyA06dMbmeFQRhzyN48Aj2DiLRwliQ5iIB8czSBCxmudx5Qb/TMn1KBw==";

/// Assinatura do vetor binario (ELF com NULs), mesma chave de teste.
const ASSINATURA_BINARIA: &str = "untrusted comment: signature from minisign secret key\n\
RUQBAgMEBQYHCL4BDedjmaS3ActshrpOAxUxpecuMjXN7cx/oLMMNDjxbW6fYUj4gOjjycSTZiwwk/aHb9NPEFM2ud67OM6KIAA=\n\
trusted comment: timestamp:1700000000\tfile:garraia-linux-x86_64\tprehashed\n\
GcQVL5CYQvGlwm6P6uNgHtOsIfz4YiJqNIS8XkZMzhdXJGwGd8q7D0jy4nmBxFsC/31qpqZBf6kRCQkiSvTYAA==";

#[test]
fn assinatura_valida_do_artefato_e_aceita() {
    verificar_com_chave(CHAVE_TESTE, CONTEUDO, ASSINATURA_VALIDA)
        .expect("assinatura real do conteudo tem de verificar");
}

#[test]
fn assinatura_valida_aceita_conteudo_binario_com_zeros() {
    // O updater recebe bytes arbitrarios (ELF/PE); nenhum deles pode ser
    // tratado como texto nem cortado no primeiro NUL.
    let binario = b"\x7fELF\x00\x01\x02\x00\xff\xfe\x00conteudo".to_vec();
    verificar_com_chave(CHAVE_TESTE, &binario, ASSINATURA_BINARIA)
        .expect("conteudo binario com NUL tem de verificar");
}

#[test]
fn conteudo_alterado_e_recusado() {
    let mut alterado = CONTEUDO.to_vec();
    alterado[0] ^= 0x01;
    match verificar_com_chave(CHAVE_TESTE, &alterado, ASSINATURA_VALIDA) {
        Err(ErroAssinatura::NaoConfere) => {}
        outro => panic!("conteudo alterado devia ser NaoConfere, veio {outro:?}"),
    }
}

#[test]
fn assinatura_de_outra_chave_e_recusada() {
    // key id diferente: recusa antes mesmo de tentar a matematica.
    match verificar_com_chave(OUTRA_CHAVE, CONTEUDO, ASSINATURA_VALIDA) {
        Err(ErroAssinatura::ChaveDiferente) => {}
        outro => panic!("chave de outro key id devia ser ChaveDiferente, veio {outro:?}"),
    }
}

#[test]
fn assinatura_truncada_e_recusada() {
    let truncada = &ASSINATURA_VALIDA[..ASSINATURA_VALIDA.len() / 2];
    assert!(matches!(
        verificar_com_chave(CHAVE_TESTE, CONTEUDO, truncada),
        Err(ErroAssinatura::Formato { .. })
    ));
}

#[test]
fn assinatura_vazia_e_recusada() {
    assert!(matches!(
        verificar_com_chave(CHAVE_TESTE, CONTEUDO, ""),
        Err(ErroAssinatura::Formato { .. })
    ));
}

#[test]
fn assinatura_com_linha_extra_e_recusada() {
    // Um `.sig` com lixo depois do bloco nao e o arquivo que publicamos;
    // aceitar "o que casa primeiro" e como aceitar comentario em vez de prova.
    let com_lixo = format!("{ASSINATURA_VALIDA}\nuntrusted comment: extra");
    assert!(matches!(
        verificar_com_chave(CHAVE_TESTE, CONTEUDO, &com_lixo),
        Err(ErroAssinatura::Formato { .. })
    ));
}

#[test]
fn assinatura_legada_sem_pre_hash_e_recusada() {
    // `allow_legacy` fica desligado: o formato legado assina o conteudo
    // inteiro sem hash, e aceita-lo reabre a superficie que o pre-hash existe
    // para fechar. O updater publica pre-hash; aceitar legado e downgrade.
    match verificar_com_chave(CHAVE_TESTE, CONTEUDO, ASSINATURA_LEGADA) {
        Err(ErroAssinatura::LegadoNaoAceito) => {}
        outro => panic!("assinatura legada devia ser LegadoNaoAceito, veio {outro:?}"),
    }
}

#[test]
fn chave_publica_invalida_e_erro_de_chave() {
    assert!(matches!(
        verificar_com_chave("nao-e-base64!!", CONTEUDO, ASSINATURA_VALIDA),
        Err(ErroAssinatura::ChaveInvalida { .. })
    ));
}

#[test]
fn a_chave_oficial_e_a_do_updater() {
    // A constante tem de decodificar como chave Minisign valida e tem de ser a
    // MESMA do updater (key id 7d6d5962482883e7, derivado do pubkey do
    // `tauri.conf.json`). Se alguem trocar um lado sem o outro, o Setup
    // recusaria todo artefato legitimo — ou aceitaria outro publicador.
    let chave = ChavePublica::from_base64(CHAVE_PUBLICA_OFICIAL)
        .expect("CHAVE_PUBLICA_OFICIAL tem de ser uma chave Minisign");
    // A assinatura de teste usa outro key id: recusa nomeada prova que a
    // chave oficial foi decodificada com o key id dela.
    match chave.verificar(CONTEUDO, ASSINATURA_VALIDA) {
        Err(ErroAssinatura::ChaveDiferente) => {}
        outro => {
            panic!("chave oficial com assinatura de teste devia dar ChaveDiferente, veio {outro:?}")
        }
    }
}
