//! Executor transacional da troca de versão (#2085, S02).
//!
//! O plano ([`super::plano`]) diz o que vai acontecer; este módulo guarda a
//! **ordem** que a casca precisa respeitar e as decisões que não podem ser
//! tomadas no meio de uma falha:
//!
//! 1. Backup com manifesto verificável **antes** de tocar nos dados.
//! 2. Migração de configuração/banco **validada** antes da troca, quando os
//!    dados são de uma versão anterior.
//! 3. Troca e confirmação da versão **realmente executada** — gravar "0.6.0"
//!    sem reler o processo seria declarar sucesso pelo que se pretendia.
//! 4. Rollback que nunca restaura um binário antigo sobre dados que ele não
//!    sabe ler.
//!
//! # Somente estado
//!
//! Nada aqui copia arquivo, executa processo ou abre banco: a casca executa e
//! entrega o resultado. Isso deixa as regras testáveis em qualquer host,
//! inclusive no CI do Windows/macOS, onde o caminho real não pode rodar.

use thiserror::Error;

/// Índice do backup — o que foi copiado, quanto ocupa e o hash do índice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManifestoBackup {
    /// Quantidade de arquivos copiados.
    pub arquivos: usize,
    /// Bytes totais copiados.
    pub bytes: u64,
    /// sha256 do arquivo-índice gerado pelo backup.
    pub sha256_manifesto: String,
}

impl ManifestoBackup {
    /// O manifesto permite provar que o backup existe e não está truncado?
    pub fn verificavel(&self) -> bool {
        self.arquivos > 0 && !self.sha256_manifesto.trim().is_empty()
    }
}

/// O que a migração de dados (configuração, banco, bridge) devolveu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResultadoMigracao {
    /// Os dados atuais já são lidos pela versão nova.
    NaoNecessaria,
    /// Migração aplicada, com os esquemas antes/depois.
    Migrada {
        schema_anterior: u32,
        schema_atual: u32,
    },
    /// Migração tentada e recusada — a versão anterior continua no lugar.
    Falhou(String),
}

/// Estado da transação, sempre monotônico.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EstadoTransacao {
    Iniciada,
    BackupFeito,
    Trocada,
    Confirmada,
}

/// Por que um passo foi recusado.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ErroExecucao {
    /// O passo exige um estado anterior que não foi atingido.
    #[error("passo '{passo}' fora de ordem: exige {requisito}")]
    ForaDeOrdem {
        passo: &'static str,
        requisito: &'static str,
    },
    /// Backup vazio ou sem hash: não dá para restaurar o que não se provou.
    #[error("manifesto de backup vazio ou sem hash")]
    BackupInvalido,
    /// Os dados são de versão anterior e nenhuma migração validada foi feita.
    #[error("dados exigem migracao validada antes da troca")]
    MigracaoNaoValidada,
    /// A migração registrada falhou; trocar agora deixaria dados quebrados.
    #[error("migracao falhou: {0}")]
    MigracaoFalhou(String),
    /// A versão realmente executada difere da alvo.
    #[error("versao executada '{encontrada}' difere da alvo '{esperada}'")]
    VersaoDivergente {
        esperada: String,
        encontrada: String,
    },
}

/// O que fazer quando a operação falha depois do backup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecisaoRollback {
    /// Nada foi trocado nem copiado: não há o que restaurar.
    NadaARestaurar,
    /// Basta voltar o binário: os dados continuam no formato antigo.
    RestaurarBinarioAnterior,
    /// Restaurar o backup dos dados **antes** e só então o binário anterior.
    RestaurarDadosDepoisBinario,
    /// Os dados já foram migrados e a versão anterior não os lê: voltar o
    /// binário produziria uma instalação que abre e corrompe os dados.
    RecusadoDadosMigrados { motivo: String },
}

/// Transação de troca de versão.
#[derive(Debug, Clone)]
pub struct Transacao {
    versao_alvo: String,
    dados_exigem_migracao: bool,
    versao_anterior_le_dados_novos: bool,
    estado: EstadoTransacao,
    backup: Option<ManifestoBackup>,
    migracao: Option<ResultadoMigracao>,
}

impl Transacao {
    /// Abre a transação para `versao_alvo`.
    ///
    /// `dados_exigem_migracao` é verdadeiro quando os dados atuais são de uma
    /// versão anterior; `versao_anterior_le_dados_novos` diz se o binário
    /// antigo consegue abrir os dados depois da migração — é o que decide se
    /// o rollback é seguro.
    pub fn nova(
        versao_alvo: impl Into<String>,
        dados_exigem_migracao: bool,
        versao_anterior_le_dados_novos: bool,
    ) -> Self {
        Self {
            versao_alvo: versao_alvo.into(),
            dados_exigem_migracao,
            versao_anterior_le_dados_novos,
            estado: EstadoTransacao::Iniciada,
            backup: None,
            migracao: None,
        }
    }

    /// Estado atual.
    pub fn estado(&self) -> EstadoTransacao {
        self.estado
    }

    /// Versão alvo registrada na abertura da transação.
    ///
    /// É a fonte da conferência pós-restart ([`super::reinicio_esperado`]):
    /// a tela não deve usar a versão do formulário, que pode ter mudado.
    pub fn versao_alvo(&self) -> &str {
        &self.versao_alvo
    }

    /// O resultado de migração registrado, quando houver.
    ///
    /// O plano de rollback ([`super::rollback_plano`]) confere os esquemas
    /// medidos pela casca contra este registro: agir sobre números de outro
    /// instante é adivinhar.
    pub fn migracao(&self) -> Option<&ResultadoMigracao> {
        self.migracao.as_ref()
    }

    /// O backup registrado, quando houver.
    pub fn backup(&self) -> Option<&ManifestoBackup> {
        self.backup.as_ref()
    }

    /// A troca já foi executada (mesmo que ainda não confirmada)?
    pub fn foi_trocada(&self) -> bool {
        matches!(
            self.estado,
            EstadoTransacao::Trocada | EstadoTransacao::Confirmada
        )
    }

    /// Registra o backup feito pela casca.
    ///
    /// Repetir o mesmo manifesto é idempotente e não regride o estado: uma
    /// reentrega depois da troca não desfaz o que já foi feito.
    pub fn registrar_backup(&mut self, manifesto: ManifestoBackup) -> Result<(), ErroExecucao> {
        if !manifesto.verificavel() {
            return Err(ErroExecucao::BackupInvalido);
        }
        self.backup = Some(manifesto);
        if self.estado == EstadoTransacao::Iniciada {
            self.estado = EstadoTransacao::BackupFeito;
        }
        Ok(())
    }

    /// Registra o resultado da migração.
    ///
    /// Exige o backup antes: migrar sem ponto de retorno é o que transforma um
    /// erro de migração em perda de dados.
    pub fn registrar_migracao(&mut self, resultado: ResultadoMigracao) -> Result<(), ErroExecucao> {
        if self.backup.is_none() {
            return Err(ErroExecucao::ForaDeOrdem {
                passo: "migracao",
                requisito: "backup verificado",
            });
        }
        self.migracao = Some(resultado);
        Ok(())
    }

    /// Pode liberar a troca agora?
    ///
    /// Função de leitura: confere o mesmo que [`Self::trocar`] sem mudar o
    /// estado. Existe para a casca conferir **antes** de tocar no binário e não
    /// descobrir a recusa depois da substituição feita.
    pub fn pode_trocar(&self) -> Result<(), ErroExecucao> {
        if self.estado == EstadoTransacao::Iniciada {
            return Err(ErroExecucao::ForaDeOrdem {
                passo: "troca",
                requisito: "backup verificado",
            });
        }
        match &self.migracao {
            Some(ResultadoMigracao::Falhou(motivo)) => {
                return Err(ErroExecucao::MigracaoFalhou(motivo.clone()));
            }
            Some(ResultadoMigracao::Migrada { .. }) | Some(ResultadoMigracao::NaoNecessaria) => {}
            None if self.dados_exigem_migracao => {
                return Err(ErroExecucao::MigracaoNaoValidada);
            }
            None => {}
        }
        Ok(())
    }

    /// Libera a substituição do binário/aplicativo.
    ///
    /// Falha se os dados exigem migração e ela não foi validada, ou se a
    /// migração registrada falhou. A troca em si é feita pela casca.
    pub fn trocar(&mut self) -> Result<(), ErroExecucao> {
        self.pode_trocar()?;
        if self.estado == EstadoTransacao::BackupFeito {
            self.estado = EstadoTransacao::Trocada;
        }
        Ok(())
    }

    /// Confirma a versão **realmente executada** depois do restart.
    ///
    /// Só conclui quando a versão relida é a alvo; qualquer outra coisa é
    /// instalação não confirmada, não sucesso.
    pub fn confirmar(&mut self, versao_executada: &str) -> Result<(), ErroExecucao> {
        if self.estado == EstadoTransacao::Iniciada {
            return Err(ErroExecucao::ForaDeOrdem {
                passo: "confirmacao",
                requisito: "troca executada",
            });
        }
        if self.estado == EstadoTransacao::BackupFeito {
            return Err(ErroExecucao::ForaDeOrdem {
                passo: "confirmacao",
                requisito: "troca executada",
            });
        }
        if versao_executada != self.versao_alvo {
            return Err(ErroExecucao::VersaoDivergente {
                esperada: self.versao_alvo.clone(),
                encontrada: versao_executada.to_string(),
            });
        }
        self.estado = EstadoTransacao::Confirmada;
        Ok(())
    }

    /// Decide o rollback a partir do que já foi aplicado.
    ///
    /// A regra central: dados migrados que a versão anterior não lê bloqueiam
    /// a volta do binário, mesmo que o backup exista.
    pub fn decidir_rollback(&self) -> DecisaoRollback {
        if self.backup.is_none() {
            return DecisaoRollback::NadaARestaurar;
        }
        match &self.migracao {
            Some(ResultadoMigracao::Migrada { .. }) if !self.versao_anterior_le_dados_novos => {
                DecisaoRollback::RecusadoDadosMigrados {
                    motivo: "dados ja migrados; a versao anterior nao os le".into(),
                }
            }
            Some(ResultadoMigracao::Migrada { .. }) => DecisaoRollback::RestaurarDadosDepoisBinario,
            _ => DecisaoRollback::RestaurarBinarioAnterior,
        }
    }
}
