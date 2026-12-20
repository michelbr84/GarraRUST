//! Testes da migracao de inicio: um `config.yml` legado pode ter mais de uma
//! chave de provedor, e todas tem de ir para o cofre antes de o arquivo ser
//! reescrito uma unica vez (#2087, S04-n).
//!
//! Invariante em toda falha: o arquivo em disco fica byte a byte o original.
//! Escrever metade das chaves e apagar as linhas de todas apagaria a unica
//! credencial valida de um provedor que falhou.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::credenciais::{Alvo, Cofre, ErroCofre, EstadoCofre, Segredo};
use crate::credenciais_migracao::provedores_do_bloco_llm;
use crate::credenciais_migracao_arquivo::ErroMigracaoArquivo;
use crate::credenciais_migracao_inicio::{ResultadoInicio, ResumoInicio, migrar_todos_no_inicio};

const CONFIG: &str = "\
# instalacao antiga
agent:
  system_prompt: null
llm:
  openrouter:
    api_key: chave-openrouter-legada
    model: qwen
  openai:
    api_key: chave-openai-legada
  anthropic:
    model: claude
channels:
  telegram:
    api_key: nao-e-chave-de-provedor
";

/// Cofre em memoria por conta, com estado programavel e contagem de escritas.
struct CofreFalso {
    valores: BTreeMap<String, String>,
    estado: EstadoCofre,
    bloqueadas: Vec<String>,
    escritas: usize,
}

impl CofreFalso {
    fn novo() -> Self {
        Self {
            valores: BTreeMap::new(),
            estado: EstadoCofre::Disponivel,
            bloqueadas: Vec::new(),
            escritas: 0,
        }
    }

    fn valor(&self, conta: &str) -> Option<&str> {
        self.valores.get(conta).map(String::as_str)
    }
}

impl Cofre for CofreFalso {
    fn estado(&self) -> EstadoCofre {
        self.estado
    }

    fn ler(&self, alvo: &Alvo) -> Result<Option<Segredo>, ErroCofre> {
        if self.estado != EstadoCofre::Disponivel {
            return Err(ErroCofre::Indisponivel {
                estado: self.estado,
            });
        }
        Ok(self.valores.get(alvo.conta()).cloned().map(Segredo::novo))
    }

    fn gravar(&mut self, alvo: &Alvo, segredo: Segredo) -> Result<(), ErroCofre> {
        if self.estado != EstadoCofre::Disponivel
            || self.bloqueadas.contains(&alvo.conta().to_owned())
        {
            return Err(ErroCofre::Indisponivel {
                estado: EstadoCofre::Bloqueado,
            });
        }
        self.escritas += 1;
        self.valores
            .insert(alvo.conta().to_string(), segredo.expor().to_string());
        Ok(())
    }

    fn apagar(&mut self, alvo: &Alvo) -> Result<(), ErroCofre> {
        self.escritas += 1;
        self.valores.remove(alvo.conta());
        Ok(())
    }
}

/// Diretorio unico por teste, apagado no fim.
struct TempDir(PathBuf);

impl TempDir {
    fn novo(nome: &str) -> Self {
        let base = std::env::temp_dir().join(format!(
            "garra-migracao-inicio-{}-{}",
            nome,
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).expect("cria o diretorio do teste");
        Self(base)
    }

    fn caminho(&self) -> PathBuf {
        self.0.join("config.yml")
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn escrever(dir: &TempDir, conteudo: &str) -> PathBuf {
    let caminho = dir.caminho();
    fs::write(&caminho, conteudo).expect("escreve o config de teste");
    caminho
}

fn ler(caminho: &Path) -> Vec<u8> {
    fs::read(caminho).expect("le de volta")
}

#[test]
fn enumera_so_os_provedores_do_bloco_llm_do_topo() {
    let config = "\
llm:
  openrouter:
    model: qwen
  openai:
    api_key: x
outros:
  llm:
    anthropic:
      api_key: alheia
";
    assert_eq!(
        provedores_do_bloco_llm(config),
        vec!["openrouter".to_string(), "openai".to_string()],
        "so o bloco llm: do topo, na ordem do arquivo"
    );
}

#[test]
fn enumera_provedor_com_valor_inline_no_mesmo_nivel() {
    let config = "llm:\n  openrouter: {}\n  openai:\n    api_key: x\n";
    assert_eq!(
        provedores_do_bloco_llm(config),
        vec!["openrouter".to_string(), "openai".to_string()]
    );
}

#[test]
fn migra_todas_as_chaves_e_grava_uma_vez_so() {
    let dir = TempDir::novo("todas");
    let caminho = escrever(&dir, CONFIG);
    let mut cofre = CofreFalso::novo();

    let resultado = migrar_todos_no_inicio(&caminho, &mut cofre, None).expect("migra");

    let ResultadoInicio::Migrado(resumo) = resultado else {
        panic!("havia duas chaves para migrar: {resultado:?}");
    };
    assert_eq!(
        resumo,
        ResumoInicio {
            gravados: vec!["openrouter".to_string(), "openai".to_string()],
            ja_presentes: vec![],
        }
    );
    assert_eq!(cofre.valor("openrouter"), Some("chave-openrouter-legada"));
    assert_eq!(cofre.valor("openai"), Some("chave-openai-legada"));
    assert_eq!(cofre.valor("anthropic"), None, "sem api_key, nada gravado");

    let texto = String::from_utf8(ler(&caminho)).expect("utf-8");
    assert!(!texto.contains("chave-openrouter-legada"), "{texto}");
    assert!(!texto.contains("chave-openai-legada"), "{texto}");
    assert!(
        texto.contains("    api_key: nao-e-chave-de-provedor"),
        "a chave de canal nao e credencial de provedor: {texto}"
    );
    assert!(texto.contains("  anthropic:\n    model: claude"), "{texto}");
}

#[test]
fn chave_ja_no_cofre_remove_a_linha_sem_reescrever() {
    let dir = TempDir::novo("ja-presente");
    let caminho = escrever(
        &dir,
        "llm:\n  openrouter:\n    api_key: chave-openrouter-legada\n    model: qwen\n",
    );
    let mut cofre = CofreFalso::novo();
    cofre.valores.insert(
        "openrouter".to_string(),
        "chave-openrouter-legada".to_string(),
    );

    let resultado = migrar_todos_no_inicio(&caminho, &mut cofre, None).expect("migra");

    let ResultadoInicio::Migrado(resumo) = resultado else {
        panic!("havia legado: {resultado:?}");
    };
    assert_eq!(resumo.gravados, Vec::<String>::new());
    assert_eq!(resumo.ja_presentes, vec!["openrouter".to_string()]);
    // A credencial viva nao e reescrita; a unica escrita desta chamada e a
    // copia de seguranca confirmada (#2087, S04-z).
    assert_eq!(
        cofre.valor("openrouter"),
        Some("chave-openrouter-legada"),
        "a credencial do cofre continua a mesma"
    );
    assert_eq!(
        cofre.valor("backup::openrouter"),
        Some("chave-openrouter-legada"),
        "a copia de seguranca passa a existir"
    );
    assert_eq!(cofre.escritas, 1, "so a copia foi escrita");
    assert!(
        !String::from_utf8(ler(&caminho))
            .expect("utf-8")
            .contains("chave-openrouter-legada")
    );
}

#[test]
fn segunda_chave_bloqueada_aborta_sem_tocar_no_arquivo() {
    let dir = TempDir::novo("bloqueada");
    let caminho = escrever(&dir, CONFIG);
    let mut cofre = CofreFalso::novo();
    // A primeira migra; a segunda recusa. O arquivo nao pode perder nenhuma
    // das duas linhas — senao a chave do openai sumiria do disco sem estar no
    // cofre.
    cofre.bloqueadas.push("openai".to_string());

    let erro = migrar_todos_no_inicio(&caminho, &mut cofre, None).unwrap_err();

    assert!(
        matches!(
            erro,
            ErroMigracaoArquivo::Migracao(_) | ErroMigracaoArquivo::Gravacao(_)
        ),
        "{erro:?}"
    );
    assert_eq!(
        ler(&caminho),
        CONFIG.as_bytes(),
        "arquivo intacto byte a byte"
    );
}

#[test]
fn cofre_bloqueado_no_inicio_nao_escreve_nada() {
    let dir = TempDir::novo("cofre-bloqueado");
    let caminho = escrever(&dir, CONFIG);
    let mut cofre = CofreFalso::novo();
    cofre.estado = EstadoCofre::Bloqueado;

    let erro = migrar_todos_no_inicio(&caminho, &mut cofre, None).unwrap_err();

    assert!(matches!(erro, ErroMigracaoArquivo::Migracao(_)), "{erro:?}");
    assert_eq!(ler(&caminho), CONFIG.as_bytes());
    assert_eq!(cofre.escritas, 0);
}

#[test]
fn sem_arquivo_ou_sem_chave_nada_e_escrito() {
    let dir = TempDir::novo("sem-legado");
    let mut cofre = CofreFalso::novo();
    assert_eq!(
        migrar_todos_no_inicio(&dir.caminho(), &mut cofre, None).expect("ausente nao e falha"),
        ResultadoInicio::SemLegado
    );

    let caminho = escrever(&dir, "llm:\n  openrouter:\n    model: qwen\n");
    assert_eq!(
        migrar_todos_no_inicio(&caminho, &mut cofre, None).expect("sem chave nao e falha"),
        ResultadoInicio::SemLegado
    );
    assert_eq!(ler(&caminho), b"llm:\n  openrouter:\n    model: qwen\n");
    assert_eq!(cofre.escritas, 0);
}

#[test]
fn chave_ambigua_aborta_antes_de_qualquer_escrita() {
    let dir = TempDir::novo("ambigua");
    let config =
        "llm:\n  openrouter:\n    api_key: um\n  openai:\n    api_key: dois\n    api_key: tres\n";
    let caminho = escrever(&dir, config);
    let mut cofre = CofreFalso::novo();

    let erro = migrar_todos_no_inicio(&caminho, &mut cofre, None).unwrap_err();

    assert!(matches!(erro, ErroMigracaoArquivo::Migracao(_)), "{erro:?}");
    assert_eq!(ler(&caminho), config.as_bytes());
}

#[test]
fn config_fora_de_utf8_nao_e_reescrito() {
    let dir = TempDir::novo("utf8");
    let caminho = dir.caminho();
    let bytes = b"llm:\n  openrouter:\n    api_key: \xff\xfe\n";
    fs::write(&caminho, bytes).expect("escreve");
    let mut cofre = CofreFalso::novo();

    let erro = migrar_todos_no_inicio(&caminho, &mut cofre, None).unwrap_err();

    assert!(
        matches!(erro, ErroMigracaoArquivo::Leitura { .. }),
        "{erro:?}"
    );
    assert_eq!(ler(&caminho), bytes.to_vec());
}

/// `config.yml` na pasta padrao pode ser de OUTRA instalacao: com um gateway
/// de fora de pe, o arquivo e DELE (#1824, `config_alheia`). Migrar as chaves
/// dele para o cofre deste app e apagar as linhas do disco quebraria a outra
/// instalacao — o criterio da #2087 diz "nunca migrar silenciosamente dados de
/// outra instalacao". A recusa nao le, nao grava e nao reescreve nada.
#[test]
fn config_de_outra_instalacao_nao_migra_nem_reescreve() {
    let dir = TempDir::novo("config-alheia");
    let caminho = escrever(&dir, CONFIG);
    let original = ler(&caminho);
    let mut cofre = CofreFalso::novo();

    let resultado = migrar_todos_no_inicio(&caminho, &mut cofre, Some("0.5.1"))
        .expect("recusa por config alheia nao e erro de arquivo");

    assert_eq!(
        resultado,
        ResultadoInicio::ConfigAlheia {
            versao: "0.5.1".to_string()
        },
        "o config.yml de um gateway de fora e DELE: nada migra"
    );
    assert_eq!(ler(&caminho), original, "arquivo byte a byte intacto");
    assert_eq!(cofre.escritas, 0, "nenhuma chave alheia entra no cofre");
}

/// (#2087, S04-z) A linha legada some do arquivo, mas a credencial migrada
/// passa a ter copia confirmada no mesmo cofre: sem ela, uma troca
/// interrompida depois do passo de inicio perderia a unica copia boa.
#[test]
fn cada_chave_migrada_deixa_copia_de_seguranca_confirmada() {
    let dir = TempDir::novo("backup-migrado");
    let caminho = escrever(&dir, CONFIG);
    let mut cofre = CofreFalso::novo();

    migrar_todos_no_inicio(&caminho, &mut cofre, None).expect("migra");

    assert_eq!(
        cofre.valor("backup::openrouter"),
        Some("chave-openrouter-legada"),
        "a copia mora no alvo derivado, no mesmo cofre"
    );
    assert_eq!(cofre.valor("backup::openai"), Some("chave-openai-legada"));
    assert_eq!(
        cofre.valor("backup::anthropic"),
        None,
        "sem chave legada, sem copia"
    );
}

/// Recusa da copia interrompe o passo **antes** de o arquivo ser reescrito: a
/// linha antiga continua sendo a unica fonte do segredo e nao pode sumir.
#[test]
fn recusa_da_copia_de_seguranca_deixa_o_arquivo_intacto() {
    let dir = TempDir::novo("backup-recusado");
    let caminho = escrever(&dir, CONFIG);
    let mut cofre = CofreFalso::novo();
    cofre.bloqueadas.push("backup::openai".to_string());

    let erro = migrar_todos_no_inicio(&caminho, &mut cofre, None).unwrap_err();

    assert!(
        matches!(erro, ErroMigracaoArquivo::Backup { .. }),
        "{erro:?}"
    );
    assert_eq!(ler(&caminho), CONFIG.as_bytes());
}

/// `config.yml` legado com a politica de permissoes do agente em vigor: o
/// Setup pode migrar credencial para o cofre, mas **nao** pode afrouxar (nem
/// trocar) o que o dono configurou para o agente (#2087, criterio de
/// permissoes). Tudo o que nao e a linha do `api_key` sobrevive byte a byte.
const POLITICA: &str = "\
# instalacao antiga
agent:
  approval: always
  bash_allowlist:
    - ls
  system_prompt: \"instrucao do dono\"
llm:
  openrouter:
    api_key: chave-openrouter-legada
    model: qwen
";

#[test]
fn migracao_preserva_byte_a_byte_a_politica_de_permissoes_do_agente() {
    let dir = TempDir::novo("politica");
    let caminho = escrever(&dir, POLITICA);
    let mut cofre = CofreFalso::novo();

    let resultado = migrar_todos_no_inicio(&caminho, &mut cofre, None).expect("migra");

    assert!(
        matches!(resultado, ResultadoInicio::Migrado(_)),
        "{resultado:?}"
    );
    let texto = String::from_utf8(ler(&caminho)).expect("utf-8");
    let esperado = POLITICA.replace("    api_key: chave-openrouter-legada\n", "");
    assert_eq!(texto, esperado, "so a linha do segredo sai do arquivo");
    assert!(
        texto.contains("  approval: always"),
        "a politica do dono continua 'always': {texto}"
    );
    assert!(
        !texto.contains("never-confirm") && !texto.contains("yolo"),
        "migrar credencial nao concede execucao irrestrita: {texto}"
    );
}
