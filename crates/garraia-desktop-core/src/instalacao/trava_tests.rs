//! Testes da trava de instalação (#2085, S02).
//!
//! A trava impede que dois assistentes de instalação — duas janelas do
//! Desktop, o updater automático e o usuário — escrevam no mesmo diretório ao
//! mesmo tempo. Os testes usam diretórios temporários reais: a propriedade que
//! interessa é do sistema de arquivos, não de um mock.

use super::trava::*;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

static SEQ: AtomicU32 = AtomicU32::new(0);

/// Diretório temporário próprio do teste, fora da árvore do repositório.
fn dir_teste(nome: &str) -> PathBuf {
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let dir =
        std::env::temp_dir().join(format!("garra-trava-{}-{}-{}", std::process::id(), n, nome));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

#[test]
fn trava_impede_segunda_instalacao_concorrente() {
    let dir = dir_teste("concorrente");
    let primeira = Trava::adquirir(&dir, 100, 1_000).expect("primeira trava");
    assert_eq!(primeira.dono().pid, 100);

    match Trava::adquirir(&dir, 200, 1_001) {
        Err(ErroTrava::Ocupada(dono)) => assert_eq!(dono.pid, 100),
        outro => panic!("segunda trava deveria ser recusada, veio {outro:?}"),
    }

    drop(primeira);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn mesmo_processo_readquire_e_idempotente() {
    // O assistente pode reentrar na mesma etapa (voltar, repetir o passo).
    // Isso não é concorrência: o dono é o mesmo processo.
    let dir = dir_teste("idempotente");
    let primeira = Trava::adquirir(&dir, 100, 1_000).expect("primeira trava");
    let segunda = Trava::adquirir(&dir, 100, 1_050).expect("readquirir do mesmo dono");

    assert_eq!(segunda.dono(), primeira.dono());
    // O carimbo original é preservado: reentrar não reescreve o arquivo.
    assert_eq!(segunda.dono().desde, 1_000);

    drop((primeira, segunda));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn liberar_remove_o_arquivo_e_permite_nova_trava() {
    let dir = dir_teste("liberar");
    let trava = Trava::adquirir(&dir, 100, 1_000).expect("trava");
    assert!(ler(&dir).expect("leitura").is_some());

    trava.liberar().expect("liberar");
    assert!(ler(&dir).expect("leitura").is_none());

    let outra = Trava::adquirir(&dir, 200, 1_100).expect("nova trava depois de liberar");
    assert_eq!(outra.dono().pid, 200);

    drop(outra);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn liberar_nao_apaga_trava_de_outro_dono() {
    // Se a trava foi tomada por outro processo depois de uma recuperação, o
    // dono antigo não pode apagar o arquivo alheio ao sair.
    let dir = dir_teste("nao-apaga-alheia");
    let trava = Trava::adquirir(&dir, 100, 1_000).expect("trava");

    // Simula a troca de dono: outro processo recuperou a trava.
    std::fs::write(dir.join(ARQUIVO_TRAVA), r#"{"pid":200,"desde":1200}"#).expect("troca de dono");

    match trava.liberar() {
        Err(ErroTrava::NaoSouDono(dono)) => assert_eq!(dono.pid, 200),
        outro => panic!("liberar deveria recusar, veio {outro:?}"),
    }
    assert_eq!(ler(&dir).expect("leitura").map(|d| d.pid), Some(200));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn trava_de_processo_morto_e_recuperavel() {
    let dir = dir_teste("obsoleta");
    let anterior = Trava::adquirir(&dir, 100, 1_000).expect("trava");
    std::mem::forget(anterior); // simula processo que morreu sem liberar

    match recuperar_obsoleta(&dir, |_| false).expect("recuperar") {
        Recuperacao::Recuperada(dono) => assert_eq!(dono.pid, 100),
        outro => panic!("trava de processo morto deveria ser recuperada, veio {outro:?}"),
    }
    assert!(ler(&dir).expect("leitura").is_none());

    let nova = Trava::adquirir(&dir, 200, 1_200).expect("trava depois da recuperação");
    assert_eq!(nova.dono().pid, 200);

    drop(nova);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn trava_de_processo_vivo_nao_e_recuperavel() {
    let dir = dir_teste("viva");
    let viva = Trava::adquirir(&dir, 100, 1_000).expect("trava");
    std::mem::forget(viva);

    match recuperar_obsoleta(&dir, |pid| pid == 100).expect("recuperar") {
        Recuperacao::AindaViva(dono) => assert_eq!(dono.pid, 100),
        outro => panic!("trava viva não pode ser recuperada, veio {outro:?}"),
    }
    assert_eq!(ler(&dir).expect("leitura").map(|d| d.pid), Some(100));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn recuperar_sem_arquivo_nao_faz_nada() {
    let dir = dir_teste("sem-arquivo");
    assert_eq!(
        recuperar_obsoleta(&dir, |_| false).expect("recuperar"),
        Recuperacao::Ausente
    );
}

#[test]
fn arquivo_corrompido_falha_fechado() {
    // Fail-closed: conteúdo ilegível não autoriza assumir a instalação nem
    // apagar o arquivo. O usuário decide com o diagnóstico na tela.
    let dir = dir_teste("corrompida");
    std::fs::create_dir_all(&dir).expect("dir");
    std::fs::write(dir.join(ARQUIVO_TRAVA), b"nao e json").expect("escrever");

    assert!(matches!(ler(&dir), Err(ErroTrava::Corrompida)));
    assert!(matches!(
        Trava::adquirir(&dir, 100, 1_000),
        Err(ErroTrava::Corrompida)
    ));
    assert!(matches!(
        recuperar_obsoleta(&dir, |_| false),
        Err(ErroTrava::Corrompida)
    ));
    assert!(dir.join(ARQUIVO_TRAVA).exists());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn diretorio_inexistente_e_criado_ao_adquirir() {
    let dir = dir_teste("cria-dir").join("config");
    assert!(!dir.exists());

    let trava = Trava::adquirir(&dir, 100, 1_000).expect("trava cria o diretório");
    assert!(dir.is_dir());
    assert!(dir.join(ARQUIVO_TRAVA).is_file());

    drop(trava);
    let _ = std::fs::remove_dir_all(dir.parent().expect("pai"));
}

#[test]
fn pid_zero_e_recusado() {
    // PID 0 não é um processo de usuário; aceitar isso tornaria a trava de
    // outro dono "recuperável" para sempre.
    let dir = dir_teste("pid-zero");
    assert!(matches!(
        Trava::adquirir(&dir, 0, 1_000),
        Err(ErroTrava::PidInvalido)
    ));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn disputa_real_entre_threads_deixa_exatamente_um_vencedor() {
    let dir = dir_teste("threads");
    let barreira = std::sync::Arc::new(std::sync::Barrier::new(8));
    let mut handles = Vec::new();

    for i in 0..8u32 {
        let dir = dir.clone();
        let barreira = barreira.clone();
        handles.push(std::thread::spawn(move || {
            barreira.wait();
            Trava::adquirir(&dir, 1000 + i, 1_000 + u64::from(i))
        }));
    }

    let resultados: Vec<_> = handles
        .into_iter()
        .map(|h| h.join().expect("thread"))
        .collect();
    let vencedores = resultados.iter().filter(|r| r.is_ok()).count();
    let ocupadas = resultados
        .iter()
        .filter(|r| matches!(r, Err(ErroTrava::Ocupada(_))))
        .count();

    assert_eq!(vencedores, 1, "exatamente uma trava pode vencer");
    assert_eq!(ocupadas, 7, "as demais precisam ver a trava ocupada");

    for r in resultados.into_iter().flatten() {
        let _ = r.liberar();
    }
    let _ = std::fs::remove_dir_all(&dir);
}

// ── Portão do fluxo de instalação (#2085, S105) ─────────────────────────────
//
// A trava existia no core mas nenhum caminho real a adquiria: duas janelas do
// Setup ainda podiam preparar/executar a instalação ao mesmo tempo. O portão
// compõe recuperação de trava órfã e aquisição, e o teste de vida de PID que a
// casca injeta precisa dizer a verdade sobre o sistema operacional.

#[test]
fn portao_recupera_trava_de_processo_morto_e_adquire() {
    let dir = dir_teste("portao-morto");
    let _antiga = Trava::adquirir(&dir, 424242, 500).expect("trava antiga");
    std::mem::forget(_antiga); // o processo morreu sem liberar

    let nova = portao_de_instalacao(&dir, 777, 1_000, |_| false).expect("portao abre");
    assert_eq!(nova.dono().pid, 777);
    assert_eq!(
        ler(&dir).expect("leitura").map(|d| d.pid),
        Some(777),
        "o arquivo de trava passa a ser do novo dono"
    );

    nova.liberar().expect("liberar");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn portao_recusa_dono_vivo_e_preserva_o_arquivo() {
    let dir = dir_teste("portao-vivo");
    let antiga = Trava::adquirir(&dir, 424242, 500).expect("trava antiga");
    let caminho = dir.join(ARQUIVO_TRAVA);
    let antes = std::fs::read(&caminho).expect("bytes da trava");

    match portao_de_instalacao(&dir, 777, 1_000, |_| true) {
        Err(ErroTrava::Ocupada(dono)) => assert_eq!(dono.pid, 424242),
        outro => panic!("dono vivo deveria recusar, veio {outro:?}"),
    }
    assert_eq!(
        std::fs::read(&caminho).expect("bytes depois"),
        antes,
        "recusa nao pode apagar nem reescrever a trava de outro processo"
    );

    antiga.liberar().expect("liberar");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn portao_arquivo_corrompido_falha_fechado_sem_apagar() {
    let dir = dir_teste("portao-corrompido");
    std::fs::create_dir_all(&dir).expect("dir");
    let caminho = dir.join(ARQUIVO_TRAVA);
    std::fs::write(&caminho, b"{isto nao e um dono").expect("grava lixo");

    match portao_de_instalacao(&dir, 777, 1_000, |_| false) {
        Err(ErroTrava::Corrompida) => {}
        outro => panic!("arquivo ilegivel deveria falhar fechado, veio {outro:?}"),
    }
    assert!(
        caminho.exists(),
        "trava ilegivel nao e de ninguem: nao pode ser apagada por suposicao"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn pid_vivo_ve_o_processo_atual() {
    assert!(
        pid_vivo(std::process::id()),
        "o proprio processo tem de estar vivo"
    );
}

#[test]
fn pid_vivo_rejeita_zero() {
    assert!(!pid_vivo(0), "PID 0 nao identifica processo");
}

#[cfg(unix)]
#[test]
fn pid_vivo_rejeita_filho_ja_encerrado() {
    let mut filho = std::process::Command::new("true")
        .spawn()
        .expect("spawn true");
    let pid = filho.id();
    let _ = filho.wait();
    assert!(!pid_vivo(pid), "PID {pid} foi colhido e nao esta mais vivo");
}
