//! Testes do backup protegido antes da troca de versão (#2085, S02).
//!
//! O backup precisa ser um ponto de retorno **provado**: existe no disco, tem
//! manifesto com digest conferido e nenhum arquivo alterado desde a cópia.
//! Sem isso, `PedidoRollback.backup_dados_verificado` seria uma pasta que
//! alguém acredita que serve — por isso os testes leem os arquivos reais.

use super::backup::*;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

static SEQ: AtomicU32 = AtomicU32::new(0);

fn base_teste(nome: &str) -> PathBuf {
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "garra-backup-{}-{}-{}",
        std::process::id(),
        n,
        nome
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("base do teste");
    dir
}

fn origem_com_dados(base: &Path) -> PathBuf {
    let origem = base.join("origem");
    std::fs::create_dir_all(origem.join("sub")).expect("origem");
    std::fs::write(origem.join("config.yml"), b"nome: Garra\nidioma: pt\n").expect("config");
    std::fs::write(
        origem.join("sub").join("historico.db"),
        b"SQLite format 3\0dados",
    )
    .expect("db");
    origem
}

fn digest_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(bytes);
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

#[test]
fn cria_backup_protegido_com_manifesto_verificavel() {
    let base = base_teste("cria-verifica");
    let origem = origem_com_dados(&base);
    let destino = base.join("backup");

    let manifesto = criar(&origem, &destino).expect("backup");
    assert_eq!(manifesto.arquivos, 2);
    assert!(manifesto.bytes > 0);
    assert!(manifesto.verificavel());
    assert_eq!(manifesto.sha256_manifesto.len(), 64);

    // Conteúdo copiado é idêntico ao original, byte a byte.
    let copiado_cfg = std::fs::read(destino.join(PASTA_DADOS).join("config.yml")).expect("copia");
    let original_cfg = std::fs::read(origem.join("config.yml")).expect("origem");
    assert_eq!(copiado_cfg, original_cfg);

    // A verificação independente relê manifesto e arquivos do disco.
    let verificado = verificar(&destino).expect("verificacao");
    assert_eq!(verificado.arquivos, 2);
    assert_eq!(verificado.bytes, manifesto.bytes);
    assert_eq!(verificado.sha256_manifesto, manifesto.sha256_manifesto);
    assert_eq!(
        manifesto.sha256_manifesto,
        digest_sha256(&std::fs::read(destino.join(ARQUIVO_MANIFESTO)).expect("manifesto"))
    );

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn backup_nao_sobrescreve_ponto_de_retorno_existente() {
    let base = base_teste("destino-ocupado");
    let origem = origem_com_dados(&base);
    let destino = base.join("backup");
    criar(&origem, &destino).expect("primeiro backup");
    let antes = std::fs::read(destino.join(PASTA_DADOS).join("config.yml")).expect("copia");

    // Uma segunda chamada poderia apagar o ponto de retorno bom com dados já
    // pós-migração; recusa sem tocar no primeiro.
    match criar(&origem, &destino) {
        Err(ErroBackup::DestinoOcupado(_)) => {}
        outro => panic!("segundo backup deveria ser recusado, veio {outro:?}"),
    }
    assert_eq!(
        std::fs::read(destino.join(PASTA_DADOS).join("config.yml")).expect("copia intacta"),
        antes
    );
    verificar(&destino).expect("primeiro backup continua verificavel");

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn origem_vazia_nao_produz_backup_verificavel() {
    let base = base_teste("origem-vazia");
    let origem = base.join("origem");
    std::fs::create_dir_all(&origem).expect("origem");
    let destino = base.join("backup");

    match criar(&origem, &destino) {
        Err(ErroBackup::Vazio) => {}
        outro => panic!("origem vazia deveria recusar, veio {outro:?}"),
    }
    // Sem pasta meio-criada que pareça um backup válido.
    assert!(!destino.exists());

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn arquivo_alterado_depois_do_backup_invalida_a_verificacao() {
    let base = base_teste("alterado");
    let origem = origem_com_dados(&base);
    let destino = base.join("backup");
    criar(&origem, &destino).expect("backup");

    std::fs::write(
        destino.join(PASTA_DADOS).join("config.yml"),
        b"adulterado\n",
    )
    .expect("troca");

    match verificar(&destino) {
        Err(ErroBackup::ArquivoAlterado { caminho, .. }) => assert!(caminho.contains("config.yml")),
        outro => panic!("arquivo trocado deveria invalidar, veio {outro:?}"),
    }

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn arquivo_ausente_depois_do_backup_invalida_a_verificacao() {
    let base = base_teste("ausente");
    let origem = origem_com_dados(&base);
    let destino = base.join("backup");
    criar(&origem, &destino).expect("backup");

    std::fs::remove_file(destino.join(PASTA_DADOS).join("sub").join("historico.db"))
        .expect("apaga");

    match verificar(&destino) {
        Err(ErroBackup::ArquivoAusente { caminho }) => {
            assert!(caminho.contains("historico.db"))
        }
        outro => panic!("arquivo removido deveria invalidar, veio {outro:?}"),
    }

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn arquivo_extra_na_pasta_de_dados_invalida_a_verificacao() {
    let base = base_teste("extra");
    let origem = origem_com_dados(&base);
    let destino = base.join("backup");
    criar(&origem, &destino).expect("backup");

    std::fs::write(
        destino.join(PASTA_DADOS).join("intruso.txt"),
        b"fora do manifesto",
    )
    .expect("extra");

    match verificar(&destino) {
        Err(ErroBackup::ArquivoExtra { caminho }) => assert!(caminho.contains("intruso.txt")),
        outro => panic!("arquivo fora do manifesto deveria invalidar, veio {outro:?}"),
    }

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn manifesto_editado_e_pego_pelo_digesto_lateral() {
    let base = base_teste("manifesto-adulterado");
    let origem = origem_com_dados(&base);
    let destino = base.join("backup");
    criar(&origem, &destino).expect("backup");

    // A sabotagem coerente: troca o arquivo E reescreve no manifesto o hash
    // novo, sem tocar no digest lateral. Sem o digest lateral a verificação
    // aceitaria o par adulterado; com ele, recusa.
    let novo = b"config trocada com o mesmo tamanho!!!!\n";
    let caminho_dados = destino.join(PASTA_DADOS).join("config.yml");
    std::fs::write(&caminho_dados, novo).expect("troca arquivo");
    let caminho = destino.join(ARQUIVO_MANIFESTO);
    let mut manifesto: Manifesto =
        serde_json::from_slice(&std::fs::read(&caminho).expect("le manifesto")).expect("json");
    let entrada = manifesto
        .arquivos
        .iter_mut()
        .find(|a| a.caminho == "config.yml")
        .expect("entrada config.yml");
    entrada.bytes = novo.len() as u64;
    entrada.sha256 = digest_sha256(novo);
    manifesto.bytes_totais = manifesto.arquivos.iter().map(|a| a.bytes).sum();
    std::fs::write(&caminho, serde_json::to_vec(&manifesto).expect("json")).expect("reescreve");

    match verificar(&destino) {
        Err(ErroBackup::ManifestoAlterado) => {}
        outro => panic!("manifesto trocado deveria invalidar, veio {outro:?}"),
    }

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn verificacao_de_destino_sem_manifesto_falha_fechado() {
    let base = base_teste("sem-manifesto");
    let destino = base.join("vazio");
    std::fs::create_dir_all(&destino).expect("dir");

    match verificar(&destino) {
        Err(ErroBackup::Io { .. }) => {}
        outro => panic!("destino sem manifesto deveria falhar, veio {outro:?}"),
    }

    let _ = std::fs::remove_dir_all(&base);
}

#[cfg(unix)]
#[test]
fn link_simbolico_na_origem_nao_e_seguido() {
    use std::os::unix::fs::symlink;

    let base = base_teste("simbolico");
    let origem = origem_com_dados(&base);
    let segredo = base.join("fora-do-garra.txt");
    std::fs::write(&segredo, b"conteudo externo").expect("externo");
    symlink(&segredo, origem.join("atalho")).expect("symlink");
    let destino = base.join("backup");

    match criar(&origem, &destino) {
        Err(ErroBackup::Simbolico { caminho }) => assert!(caminho.contains("atalho")),
        outro => panic!("link simbolico deveria recusar, veio {outro:?}"),
    }
    assert!(!destino.exists());

    let _ = std::fs::remove_dir_all(&base);
}

#[cfg(unix)]
#[test]
fn backup_nasce_privado_para_o_dono() {
    use std::os::unix::fs::PermissionsExt;

    let base = base_teste("privado");
    let origem = origem_com_dados(&base);
    let destino = base.join("backup");
    criar(&origem, &destino).expect("backup");

    let modo = |p: &Path| std::fs::metadata(p).expect("meta").permissions().mode() & 0o777;
    assert_eq!(modo(&destino) & 0o077, 0, "backup deve ser 0700");
    assert_eq!(
        modo(&destino.join(PASTA_DADOS).join("config.yml")) & 0o077,
        0
    );
    assert_eq!(modo(&destino.join(ARQUIVO_MANIFESTO)) & 0o077, 0);
    assert_eq!(modo(&destino.join(ARQUIVO_DIGESTO)) & 0o077, 0);

    let _ = std::fs::remove_dir_all(&base);
}
