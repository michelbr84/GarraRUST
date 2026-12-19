//! Testes da fiacao em disco da migracao (#2087, S04-h): ler o `config.yml`
//! real, migrar o segredo para o cofre, gravar o texto migrado de forma atomica
//! e reler para confirmar.
//!
//! A casca (Tauri) nao tem teste de filesystem; por isso o contrato testado aqui
//! usa arquivos reais num diretorio temporario, e nao um mock de `std::fs`.
//!
//! Invariantes afirmados em toda falha: o arquivo em disco continua byte a byte
//! o original e o cofre nao recebeu escrita nenhuma.

use std::fs;
use std::path::{Path, PathBuf};

use crate::credenciais::{Alvo, Cofre, ErroCofre, EstadoCofre, Segredo};
use crate::credenciais_migracao::RelatoMigracao;
use crate::credenciais_migracao_arquivo::{
    ErroMigracaoArquivo, ResultadoArquivo, conferir, migrar_e_gravar,
};

const SEGREDO: &str = "fixture-openrouter-key";
const OUTRO: &str = "fixture-openai-key";

/// Cofre em memoria: valor unico, estado programavel e contagem de escritas.
struct CofreFalso {
    valor: Option<String>,
    estado: EstadoCofre,
    escritas: usize,
}

impl CofreFalso {
    fn novo() -> Self {
        Self {
            valor: None,
            estado: EstadoCofre::Disponivel,
            escritas: 0,
        }
    }
}

impl Cofre for CofreFalso {
    fn estado(&self) -> EstadoCofre {
        self.estado
    }

    fn ler(&self, _alvo: &Alvo) -> Result<Option<Segredo>, ErroCofre> {
        if self.estado != EstadoCofre::Disponivel {
            return Err(ErroCofre::Indisponivel {
                estado: self.estado,
            });
        }
        Ok(self.valor.clone().map(Segredo::novo))
    }

    fn gravar(&mut self, _alvo: &Alvo, segredo: Segredo) -> Result<(), ErroCofre> {
        if self.estado != EstadoCofre::Disponivel {
            return Err(ErroCofre::Indisponivel {
                estado: self.estado,
            });
        }
        self.escritas += 1;
        self.valor = Some(segredo.expor().to_string());
        Ok(())
    }

    fn apagar(&mut self, _alvo: &Alvo) -> Result<(), ErroCofre> {
        self.escritas += 1;
        self.valor = None;
        Ok(())
    }
}

/// Diretorio temporario proprio, removido no fim do teste.
struct TempDir(PathBuf);

impl TempDir {
    fn novo(rotulo: &str) -> Self {
        let mut caminho = std::env::temp_dir();
        let unico = format!(
            "garra-2087-{rotulo}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        );
        caminho.push(unico);
        fs::create_dir_all(&caminho).expect("cria diretorio temporario");
        Self(caminho)
    }

    fn config(&self, conteudo: &str) -> PathBuf {
        let caminho = self.0.join("config.yml");
        fs::write(&caminho, conteudo).expect("escreve config de fixture");
        caminho
    }

    fn caminho(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const CONFIG: &str = "\
# configuracao da instalacao antiga
agent:
  system_prompt: null
llm:
  openrouter:
    api_key: fixture-openrouter-key
    model: qwen
  openai:
    api_key: fixture-openai-key
channels:
  telegram:
    api_key: nao-e-esta-chave
";

#[test]
fn migra_grava_e_rele_o_arquivo_sem_o_segredo() {
    let dir = TempDir::novo("migra");
    let caminho = dir.config(CONFIG);
    let mut cofre = CofreFalso::novo();

    let resultado = migrar_e_gravar(&caminho, &mut cofre, "openrouter").expect("migra e grava");

    assert_eq!(
        resultado,
        ResultadoArquivo::Migrado(RelatoMigracao::Migrado)
    );
    assert_eq!(
        cofre.valor.as_deref(),
        Some(SEGREDO),
        "o cofre recebeu a chave do provedor pedido"
    );
    let em_disco = fs::read_to_string(&caminho).expect("rele o config");
    assert!(!em_disco.contains(SEGREDO), "o segredo saiu do arquivo");
    assert!(
        em_disco.contains(&format!("api_key: {OUTRO}")),
        "a chave do outro provedor continua no arquivo"
    );
    assert!(
        em_disco.contains("    model: qwen\n"),
        "o resto do bloco fica intacto"
    );
    let sobras: Vec<_> = fs::read_dir(dir.caminho())
        .expect("lista diretorio")
        .map(|e| e.expect("entrada").file_name())
        .collect();
    assert_eq!(sobras.len(), 1, "nenhum temporario sobrevive: {sobras:?}");
}

#[cfg(unix)]
#[test]
fn arquivo_reescrito_fica_com_permissao_restrita() {
    use std::os::unix::fs::PermissionsExt;

    let dir = TempDir::novo("perm");
    let caminho = dir.config(CONFIG);
    fs::set_permissions(&caminho, fs::Permissions::from_mode(0o644)).expect("fixture 0644");
    let mut cofre = CofreFalso::novo();

    migrar_e_gravar(&caminho, &mut cofre, "openrouter").expect("migra e grava");

    let modo = fs::metadata(&caminho)
        .expect("metadata")
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(modo, 0o600, "o config migrado nao herda o 0644 do legado");
}

#[test]
fn sem_legado_nao_grava_e_nao_mexe_no_arquivo() {
    let dir = TempDir::novo("sem-legado");
    let original = "llm:\n  openrouter:\n    model: qwen\n";
    let caminho = dir.config(original);
    #[cfg(unix)]
    let inode_antes = {
        use std::os::unix::fs::MetadataExt;
        fs::metadata(&caminho).expect("metadata").ino()
    };
    let mut cofre = CofreFalso::novo();

    let resultado = migrar_e_gravar(&caminho, &mut cofre, "openrouter").expect("nada a migrar");

    assert_eq!(resultado, ResultadoArquivo::SemLegado);
    assert_eq!(cofre.escritas, 0, "o cofre nao foi tocado");
    assert_eq!(
        fs::read(&caminho).expect("rele"),
        original.as_bytes(),
        "o arquivo continua byte a byte igual"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let inode_depois = fs::metadata(&caminho).expect("metadata").ino();
        assert_eq!(
            inode_depois, inode_antes,
            "sem legado o arquivo nem e trocado (rename muda o inode)"
        );
    }
}

#[test]
fn arquivo_ausente_nao_e_criado() {
    let dir = TempDir::novo("ausente");
    let caminho = dir.caminho().join("config.yml");
    let mut cofre = CofreFalso::novo();

    let resultado = migrar_e_gravar(&caminho, &mut cofre, "openrouter").expect("sem arquivo");

    assert_eq!(resultado, ResultadoArquivo::SemLegado);
    assert!(!caminho.exists(), "este caso nao cria config do nada");
    assert_eq!(cofre.escritas, 0);
}

#[test]
fn migracao_recusada_deixa_o_arquivo_e_o_cofre_intactos() {
    let dir = TempDir::novo("ambiguo");
    // Duas linhas `api_key` no mesmo bloco: `migrar_do_texto` recusa em vez de
    // adivinhar qual valor o runtime leu.
    let original = "llm:\n  openrouter:\n    api_key: a\n    api_key: b\n";
    let caminho = dir.config(original);
    let mut cofre = CofreFalso::novo();

    let erro = migrar_e_gravar(&caminho, &mut cofre, "openrouter").expect_err("recusa");

    assert!(
        matches!(erro, ErroMigracaoArquivo::Migracao(_)),
        "classificado como recusa da migracao: {erro:?}"
    );
    assert_eq!(cofre.escritas, 0, "nada foi gravado no cofre");
    assert_eq!(
        fs::read(&caminho).expect("rele"),
        original.as_bytes(),
        "o texto original continua intacto"
    );
}

#[test]
fn arquivo_fora_de_utf8_e_recusado_sem_tocar_no_cofre() {
    let dir = TempDir::novo("utf8");
    let caminho = dir.caminho().join("config.yml");
    let original = b"llm:\n  openrouter:\n    api_key: \xff\xfe\n";
    fs::write(&caminho, original).expect("fixture binaria");
    let mut cofre = CofreFalso::novo();

    let erro = migrar_e_gravar(&caminho, &mut cofre, "openrouter").expect_err("recusa utf8");

    assert!(
        matches!(erro, ErroMigracaoArquivo::Leitura { .. }),
        "classificado como problema de leitura: {erro:?}"
    );
    assert_eq!(cofre.escritas, 0);
    assert_eq!(fs::read(&caminho).expect("rele"), original);
}

#[test]
fn conferencia_recusa_arquivo_diferente_do_texto_migrado() {
    let dir = TempDir::novo("conferencia");
    let caminho = dir.config("llm:\n");

    let erro = conferir(&caminho, b"outro conteudo", b"llm:\n").expect_err("difere");

    assert!(
        matches!(erro, ErroMigracaoArquivo::Conferencia { .. }),
        "divergencia pos-gravacao e erro, nao sucesso: {erro:?}"
    );
    conferir(&caminho, b"llm:\n", b"llm:\n").expect("igual confere");
}

#[test]
fn crlf_do_legado_sobrevive_nas_outras_linhas() {
    let dir = TempDir::novo("crlf");
    let original =
        "llm:\r\n  openrouter:\r\n    api_key: fixture-openrouter-key\r\n    model: qwen\r\n";
    let caminho = dir.config(original);
    let mut cofre = CofreFalso::novo();

    migrar_e_gravar(&caminho, &mut cofre, "openrouter").expect("migra");

    let em_disco = fs::read(&caminho).expect("rele");
    assert_eq!(
        em_disco,
        b"llm:\r\n  openrouter:\r\n    model: qwen\r\n".to_vec(),
        "o texto migrado preserva os terminadores do resto do arquivo"
    );
}
