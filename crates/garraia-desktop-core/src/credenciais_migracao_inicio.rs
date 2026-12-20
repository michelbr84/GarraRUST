//! Migracao das chaves de provedor no inicio do Setup (#2087, S04-n).
//!
//! `config.yml` de instalacao antiga pode ter mais de uma chave de provedor
//! (`llm.openrouter.api_key`, `llm.openai.api_key`). Migrar uma por chamada
//! reescreveria o arquivo varias vezes — e uma falha no meio deixaria chaves ja
//! removidas do disco sem estarem no cofre, ou o contrario.
//!
//! Este modulo faz o passo inteiro numa chamada:
//!
//! 1. enumera os provedores do bloco `llm:` ([`provedores_do_bloco_llm`]);
//! 2. migra cada `api_key` para o cofre com [`migrar_do_texto`], que so remove
//!    a linha depois de confirmar o valor no cofre;
//! 3. grava o texto final **uma vez**, atomicamente, e relê para conferir.
//!
//! Contrato:
//!
//! - arquivo ausente ou nenhuma chave legada: [`ResultadoInicio::SemLegado`],
//!   nada escrito;
//! - `config.yml` de OUTRA instalacao (gateway de fora rodando na mesma pasta,
//!   #1824): [`ResultadoInicio::ConfigAlheia`], sem ler chave, sem gravar no
//!   cofre e sem reescrever o arquivo — migrar o arquivo dele quebraria a
//!   instalacao dele (#2087, S04-ad);
//! - qualquer recusa (ambiguidade, formato, cofre bloqueado, gravacao) aborta
//!   sem tocar no arquivo: ele continua byte a byte o original;
//! - sucesso so depois da conferencia do arquivo relido.
//!
//! Nenhum erro carrega o segredo: os variantes so citam caminho e motivo.

use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use crate::credenciais::{Alvo, CampoCredencial, Cofre};
use crate::credenciais_backup::{RelatoBackup, criar_backup};
use crate::credenciais_migracao::RelatoMigracao;
use crate::credenciais_migracao::migrar_do_texto;
use crate::credenciais_migracao::provedores_do_bloco_llm;
use crate::credenciais_migracao_arquivo::{ErroMigracaoArquivo, conferir};
use crate::escrita_atomica::gravar_texto_atomico;

/// O que foi feito com cada provedor declarado no `config.yml`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ResumoInicio {
    /// Provedores cuja chave foi gravada no cofre nesta chamada.
    pub gravados: Vec<String>,
    /// Provedores cuja chave ja estava no cofre; so a linha saiu do arquivo.
    pub ja_presentes: Vec<String>,
}

/// Resultado do passo de inicio, sem carregar segredo nenhum.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResultadoInicio {
    /// Nao havia chave de provedor a migrar (ou o arquivo nao existe).
    SemLegado,
    /// As chaves estao no cofre e o `config.yml` foi reescrito e conferido.
    Migrado(ResumoInicio),
    /// O `config.yml` da pasta e de OUTRA instalacao (gateway de fora, #1824).
    /// Nada foi lido, gravado ou reescrito: o arquivo e do outro Garra.
    ConfigAlheia { versao: String },
}

/// Migra todas as chaves de provedor do `config.yml` legado numa so passada.
///
/// `externo` e a versao do gateway de OUTRA instalacao que ja roda nesta pasta
/// (`gateway::externo_efetivo` na casca; `config_alheia::externo_efetivo` no
/// core). Com ela presente, o arquivo e de outra instalacao e a passada
/// recusa antes de ler chave nenhuma.
pub fn migrar_todos_no_inicio(
    caminho: &Path,
    cofre: &mut dyn Cofre,
    externo: Option<&str>,
) -> Result<ResultadoInicio, ErroMigracaoArquivo> {
    if let Some(versao) = externo {
        return Ok(ResultadoInicio::ConfigAlheia {
            versao: versao.to_string(),
        });
    }
    let bytes = match fs::read(caminho) {
        Ok(bytes) => bytes,
        Err(erro) if erro.kind() == ErrorKind::NotFound => return Ok(ResultadoInicio::SemLegado),
        Err(erro) => {
            return Err(ErroMigracaoArquivo::Leitura {
                caminho: caminho.to_path_buf(),
                motivo: erro.to_string(),
            });
        }
    };
    let original = String::from_utf8(bytes).map_err(|erro| ErroMigracaoArquivo::Leitura {
        caminho: caminho.to_path_buf(),
        motivo: format!("conteudo fora de UTF-8: {erro}"),
    })?;

    // A lista sai do texto original: cada migracao reescreve o texto em
    // memoria, mas os provedores declarados nao mudam.
    let provedores = provedores_do_bloco_llm(&original);
    let mut texto = original.clone();
    let mut resumo = ResumoInicio::default();
    for provedor in provedores {
        let Some((relato, migrado)) = migrar_do_texto(cofre, &texto, &provedor)? else {
            continue;
        };
        texto = migrado;
        // A linha legada vai sair do disco no fim desta chamada: antes disso a
        // credencial precisa de copia confirmada no mesmo cofre, senao uma
        // troca interrompida depois do inicio perderia a unica copia boa
        // (#2087, S04-z).
        let alvo = Alvo::new(provedor.clone(), CampoCredencial::ProvedorApi);
        match criar_backup(cofre, &alvo) {
            Ok(RelatoBackup::Copiado | RelatoBackup::JaGuardado) => {}
            Ok(RelatoBackup::NadaAguardar) => {
                return Err(ErroMigracaoArquivo::Backup {
                    provedor,
                    motivo: "a credencial nao esta no cofre depois da migracao".to_string(),
                });
            }
            Err(falha) => {
                return Err(ErroMigracaoArquivo::Backup {
                    provedor,
                    motivo: falha.to_string(),
                });
            }
        }
        match relato {
            RelatoMigracao::Migrado => resumo.gravados.push(provedor),
            RelatoMigracao::JaPresente => resumo.ja_presentes.push(provedor),
        }
    }

    if resumo.gravados.is_empty() && resumo.ja_presentes.is_empty() {
        return Ok(ResultadoInicio::SemLegado);
    }

    // Uma unica troca no fim: as linhas so saem do disco depois de todas as
    // chaves estarem confirmadas no cofre.
    gravar_texto_atomico(caminho, original.as_bytes(), &texto)?;

    let relido = fs::read(caminho).map_err(|erro| ErroMigracaoArquivo::Leitura {
        caminho: caminho.to_path_buf(),
        motivo: erro.to_string(),
    })?;
    conferir(caminho, &relido, texto.as_bytes())?;
    Ok(ResultadoInicio::Migrado(resumo))
}
