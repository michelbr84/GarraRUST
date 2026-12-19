//! Testes da gravacao atomica do `config.yml` migrado (#2087, S04-g).
//!
//! A migracao devolve o texto sem a linha do segredo; a casca precisa grava-lo
//! sem deixar o arquivo meio escrito se algo falhar no meio (queda de energia,
//! disco cheio, outro processo). O contrato testado aqui:
//!
//! - o destino muda de uma vez (rename no mesmo diretorio), com os bytes exatos;
//! - nenhum temporario fica para tras, nem no sucesso nem nas falhas;
//! - a gravacao recusa quando o arquivo em disco ja nao e o que foi lido
//!   (outro processo reescreveu o `config.yml` entre a leitura e a gravacao);
//! - arquivo novo nasce com permissao 0600 (contem config, nao segredo, mas o
//!   arquivo antigo era privado e a substituicao nao pode abrir isso);
//! - falha antes do rename deixa o destino **byte a byte** intacto.

use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::escrita_atomica::{FalhaGravacao, gravar_texto_atomico};

struct DirTemp(PathBuf);

impl Drop for DirTemp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn dir_temp(nome: &str) -> DirTemp {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!(
        "garra-escrita-{nome}-{}-{nanos}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).expect("criar diretorio temporario");
    DirTemp(dir)
}

fn arquivos(dir: &DirTemp) -> Vec<String> {
    let mut nomes: Vec<String> = fs::read_dir(&dir.0)
        .expect("listar diretorio")
        .map(|e| {
            e.expect("entrada")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    nomes.sort();
    nomes
}

const ORIGINAL: &str = "llm:\n  openai:\n    api_key: sk-legado\n    modelo: gpt-4o\n";

#[test]
fn substitui_o_conteudo_e_nao_deixa_temporario() {
    let dir = dir_temp("ok");
    let destino = dir.0.join("config.yml");
    fs::write(&destino, ORIGINAL).unwrap();
    let novo = "llm:\n  openai:\n    modelo: gpt-4o\n";

    gravar_texto_atomico(&destino, ORIGINAL.as_bytes(), novo).expect("gravar");

    assert_eq!(fs::read_to_string(&destino).unwrap(), novo);
    assert_eq!(arquivos(&dir), vec!["config.yml".to_string()]);
}

#[test]
fn preserva_os_bytes_exatos_inclusive_crlf_e_sem_newline_final() {
    let dir = dir_temp("bytes");
    let destino = dir.0.join("config.yml");
    fs::write(&destino, ORIGINAL).unwrap();
    let novo = "llm:\r\n  openai:\r\n    modelo: gpt-4o";

    gravar_texto_atomico(&destino, ORIGINAL.as_bytes(), novo).expect("gravar");

    assert_eq!(fs::read(&destino).unwrap(), novo.as_bytes());
}

#[test]
fn cria_quando_o_destino_ainda_nao_existe_e_o_original_e_vazio() {
    let dir = dir_temp("novo");
    let destino = dir.0.join("config.yml");

    gravar_texto_atomico(&destino, b"", "llm:\n").expect("gravar");

    assert_eq!(fs::read_to_string(&destino).unwrap(), "llm:\n");
    assert_eq!(arquivos(&dir), vec!["config.yml".to_string()]);
}

#[test]
fn recusa_quando_o_conteudo_em_disco_ja_nao_e_o_lido() {
    let dir = dir_temp("concorrente");
    let destino = dir.0.join("config.yml");
    let outra_escrita = "llm:\n  anthropic:\n    api_key: sk-nova\n";
    fs::write(&destino, outra_escrita).unwrap();
    let novo = "llm:\n  openai:\n    modelo: gpt-4o\n";

    let erro = gravar_texto_atomico(&destino, ORIGINAL.as_bytes(), novo)
        .expect_err("deveria recusar conteudo divergente");

    assert!(
        matches!(erro, FalhaGravacao::MudouDesdeALeitura { .. }),
        "erro inesperado: {erro:?}"
    );
    assert_eq!(fs::read_to_string(&destino).unwrap(), outra_escrita);
    assert_eq!(arquivos(&dir), vec!["config.yml".to_string()]);
}

#[test]
fn recusa_criar_quando_o_destino_apareceu_desde_a_leitura_vazia() {
    let dir = dir_temp("apareceu");
    let destino = dir.0.join("config.yml");
    fs::write(&destino, ORIGINAL).unwrap();

    let erro = gravar_texto_atomico(&destino, b"", "llm:\n").expect_err("deveria recusar");

    assert!(
        matches!(erro, FalhaGravacao::MudouDesdeALeitura { .. }),
        "erro inesperado: {erro:?}"
    );
    assert_eq!(fs::read_to_string(&destino).unwrap(), ORIGINAL);
    assert_eq!(arquivos(&dir), vec!["config.yml".to_string()]);
}

#[test]
fn falha_sem_tocar_no_destino_quando_a_pasta_nao_existe() {
    let dir = dir_temp("pai");
    let destino = dir.0.join("ausente").join("config.yml");
    // Original "conferido" vazio: o destino nao existe, mas o pai tambem nao.
    let erro = gravar_texto_atomico(&destino, b"", "llm:\n").expect_err("deveria falhar");

    assert!(
        matches!(erro, FalhaGravacao::Io { .. }),
        "erro inesperado: {erro:?}"
    );
    assert!(!dir.0.join("ausente").exists(), "nao pode criar a pasta");
    assert_eq!(arquivos(&dir), Vec::<String>::new());
}

#[cfg(unix)]
#[test]
fn arquivo_gravado_fica_com_permissao_0600() {
    use std::os::unix::fs::PermissionsExt;

    let dir = dir_temp("modo");
    let destino = dir.0.join("config.yml");
    // Um destino pre-existente deliberadamente aberto: a substituicao precisa
    // fechar para 0600, nao herdar o modo frouxo.
    fs::write(&destino, ORIGINAL).unwrap();
    fs::set_permissions(&destino, fs::Permissions::from_mode(0o644)).unwrap();

    gravar_texto_atomico(&destino, ORIGINAL.as_bytes(), "llm:\n").expect("gravar");

    let modo = fs::metadata(&destino).unwrap().permissions().mode() & 0o777;
    assert_eq!(modo, 0o600, "modo ficou {modo:o}");
}
