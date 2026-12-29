//! #1909: "nao apareceu na listagem" nao pode passar por "nao existe".

use super::filtro::PADRAO_COM_CAMINHO;
use super::varredura::NENHUM_CASOU;
use super::*;

fn raiz() -> (tempfile::TempDir, PathBuf) {
    let tmp = tempfile::tempdir().expect("tempdir");
    let root = std::fs::canonicalize(tmp.path()).expect("canonicalize");
    std::fs::create_dir_all(root.join("src/fundo")).expect("mkdir");
    std::fs::write(root.join("src/test_a.rs"), b"x").expect("write");
    std::fs::write(root.join("src/b.py"), b"x").expect("write");
    (tmp, root)
}

async fn listar(root: &Path, entrada: serde_json::Value) -> ToolOutput {
    ListDirTool::new(FileJail::sessions_only(), None)
        .execute(
            &crate::tools::repo_dir::contexto_de_teste(Some(&root.to_string_lossy())),
            entrada,
        )
        .await
        .expect("executa")
}

#[tokio::test]
async fn filtro_acha_o_arquivo_que_existe() {
    let (_t, root) = raiz();
    for padrao in ["*.rs", "**/*.rs", "test_*.rs", "test_?.rs", "TEST"] {
        let out = listar(&root, serde_json::json!({ "pattern": padrao })).await;
        assert!(!out.is_error, "{}", out.content);
        assert!(
            out.content.contains("test_a.rs"),
            "{padrao}: {}",
            out.content
        );
        assert!(!out.content.contains("b.py"), "{padrao}: {}", out.content);
        assert!(!out.content.contains(NENHUM_CASOU), "{}", out.content);
    }
}

#[tokio::test]
async fn filtro_com_caminho_e_recusado_em_vez_de_vazio() {
    let (_t, root) = raiz();
    let out = listar(&root, serde_json::json!({ "pattern": "src/*.rs" })).await;
    assert!(out.is_error, "{}", out.content);
    assert_eq!(out.content, PADRAO_COM_CAMINHO);
}

/// A recusa do jail vem antes da do filtro: e ela que vai para o log.
#[tokio::test]
async fn caminho_fora_do_jail_e_recusado_pelo_jail_mesmo_com_filtro_invalido() {
    let (_t, root) = raiz();
    let (_t2, fora) = raiz();
    let out = listar(
        &root,
        serde_json::json!({ "path": fora.to_string_lossy(), "pattern": "src/*.rs" }),
    )
    .await;
    assert!(
        out.content
            .starts_with(crate::tools::file_jail::DENIAL_MESSAGE),
        "{}",
        out.content
    );
}

#[tokio::test]
async fn filtro_sem_correspondencia_diz_que_nada_casou() {
    let (_t, root) = raiz();
    let out = listar(&root, serde_json::json!({ "pattern": "*.{rs,py}" })).await;
    assert!(!out.is_error, "{}", out.content);
    assert!(out.content.contains(NENHUM_CASOU), "{}", out.content);
}

/// Diretorio que a profundidade deixou fechado sai igual a diretorio vazio.
#[tokio::test]
async fn limite_de_profundidade_e_dito_so_quando_deixou_algo_fechado() {
    let (_t, root) = raiz();
    let raso = listar(&root, serde_json::json!({ "depth": 0 })).await;
    assert!(!raso.content.contains("test_a.rs"), "{}", raso.content);
    assert!(
        raso.content
            .contains("directories not opened: 1, depth limit 0"),
        "{}",
        raso.content
    );

    let fundo = listar(&root, serde_json::json!({ "depth": 5 })).await;
    assert!(fundo.content.contains("test_a.rs"), "{}", fundo.content);
    assert!(!fundo.content.contains("not opened"), "{}", fundo.content);
}

#[cfg(unix)]
#[tokio::test]
async fn subdiretorio_sem_permissao_nao_sai_como_vazio() {
    use std::os::unix::fs::PermissionsExt;

    let (_t, root) = raiz();
    let src = root.join("src");
    let modo = |m| std::fs::set_permissions(&src, std::fs::Permissions::from_mode(m));
    modo(0o000).expect("chmod");
    // Root le qualquer diretorio: ali nao ha recusa do SO para observar.
    let root_le_tudo = std::fs::read_dir(&src).is_ok();
    let out = listar(&root, serde_json::json!({})).await;
    modo(0o755).expect("chmod");
    if root_le_tudo {
        eprintln!("ignorado: este usuario le diretorio 000");
        return;
    }
    assert!(!out.is_error, "{}", out.content);
    assert!(
        out.content.contains("src/  (could not be read)"),
        "{}",
        out.content
    );
}
