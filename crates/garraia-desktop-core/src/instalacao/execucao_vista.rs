//! Vista da execução do download e da recuperação (#2085, S02).
//!
//! A tela precisa mostrar o progresso real, deixar cancelar sem perder o
//! parcial, retomar do byte que já está em disco e, quando uma troca já
//! aconteceu, exibir a recuperação decidida por [`super::recuperacao`] com os
//! passos na ordem segura.
//!
//! # O que esta vista deriva
//!
//! * A fase vem do [`Download`]: não existe "instalando" antes dos bytes
//!   chegarem, e "completo" aqui significa **só falta verificar** — baixar não
//!   prova integridade.
//! * Retomar só é oferecido quando há parcial de fato (`0 < baixado < total`);
//!   o byte de início é o mesmo que [`super::download::decidir`] devolveria ao
//!   transporte, então a tela e a casca não discordam.
//! * Reiniciar existe para falha/cancelamento, mas nunca durante download:
//!   apagar o parcial no meio jogaria fora o trabalho da retomada.
//! * A recuperação é **ausente** enquanto nenhuma troca aconteceu e, quando a
//!   decisão é recusa, a vista expõe o motivo em nome estável para a interface
//!   traduzir — sem inventar passos.
//!
//! # Somente leitura
//!
//! Nada aqui toca disco, rede ou processo: o estado entra como dado.

use serde::{Deserialize, Serialize};

use super::download::{self, Decisao, Download, EstadoDownload};
use super::recuperacao::{MotivoRecusa, PassoRollback, Rollback};

/// Fase exibida pela tela.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FaseExecucao {
    /// Recebendo bytes.
    Baixando,
    /// Cancelado pelo usuário; o parcial continua em disco.
    Cancelado,
    /// Falhou (rede, servidor); o parcial continua em disco.
    Falhou,
    /// Todos os bytes chegaram: falta verificar integridade.
    Verificando,
}

impl FaseExecucao {
    /// Identificador estável para a interface traduzir.
    pub fn nome(self) -> &'static str {
        match self {
            FaseExecucao::Baixando => "baixando",
            FaseExecucao::Cancelado => "cancelado",
            FaseExecucao::Falhou => "falhou",
            FaseExecucao::Verificando => "verificando",
        }
    }
}

/// Recuperação exibida quando uma troca já ocorreu.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecuperacaoDaVista {
    /// Há rollback honesto para executar.
    pub viavel: bool,
    /// Nome estável do motivo da recusa (`None` quando viável).
    pub motivo: Option<String>,
    /// Passos, na ordem de execução, em nome estável; vazio quando recusado.
    pub passos: Vec<String>,
}

/// Vista da execução pronta para a tela.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VistaDaExecucao {
    /// Fase atual.
    pub fase: FaseExecucao,
    /// Bytes já recebidos.
    pub baixado: u64,
    /// Total anunciado.
    pub total: u64,
    /// Bytes que ainda faltam.
    pub falta_bytes: u64,
    /// Percentual truncado para baixo, sempre em `0..=100`.
    pub percentual: u32,
    /// Cancelar é oferecido agora.
    pub pode_cancelar: bool,
    /// Retomar do parcial é oferecido agora.
    pub pode_retomar: bool,
    /// Recomeçar do zero é oferecido agora.
    pub pode_reiniciar: bool,
    /// Byte de onde a retomada começa, quando oferecida.
    pub retomada_de: Option<u64>,
    /// Os bytes chegaram e a integridade ainda não foi conferida.
    pub verificacao_pendente: bool,
    /// Recuperação da troca; `None` enquanto nenhuma troca aconteceu.
    pub recuperacao: Option<RecuperacaoDaVista>,
}

/// Nome estável do motivo da recusa.
fn nome_do_motivo(motivo: MotivoRecusa) -> &'static str {
    match motivo {
        MotivoRecusa::SemBinarioAnterior => "sem_binario_anterior",
        MotivoRecusa::DadosNovosSemBackup => "dados_novos_sem_backup",
        MotivoRecusa::EsquemaInesperado => "esquema_inesperado",
    }
}

/// Nome estável do passo do rollback.
fn nome_do_passo(passo: PassoRollback) -> &'static str {
    match passo {
        PassoRollback::PararVersaoAtual => "parar_versao_atual",
        PassoRollback::RestaurarDados => "restaurar_dados",
        PassoRollback::RestaurarBinario => "restaurar_binario",
        PassoRollback::ValidarVersao => "validar_versao",
    }
}

/// Monta a vista a partir do estado do download e, quando houver, da decisão
/// de rollback já tomada pela casca.
pub fn vista(download: &Download, rollback: Option<Rollback>) -> VistaDaExecucao {
    let baixado = download.baixado();
    let total = download.total();
    let estado = download.estado();

    let fase = match estado {
        EstadoDownload::Baixando => FaseExecucao::Baixando,
        EstadoDownload::Cancelado => FaseExecucao::Cancelado,
        EstadoDownload::Falhou => FaseExecucao::Falhou,
        EstadoDownload::Completo => FaseExecucao::Verificando,
    };

    let percentual = if total == 0 {
        0
    } else {
        let bruto = (u128::from(baixado) * 100) / u128::from(total);
        u32::try_from(bruto).unwrap_or(u32::MAX).min(100)
    };

    let pode_cancelar = estado == EstadoDownload::Baixando;
    let pode_reiniciar = matches!(estado, EstadoDownload::Cancelado | EstadoDownload::Falhou);
    let parcial = baixado > 0 && baixado < total;
    let pode_retomar = pode_reiniciar && parcial;

    // O byte de retomada é o da decisão do transporte, não uma conta local.
    let retomada_de = if pode_retomar {
        match download::decidir(baixado, total) {
            Ok(Decisao::Retomar { de }) => Some(de),
            _ => None,
        }
    } else {
        None
    };

    let recuperacao = rollback.map(|r| match r {
        Rollback::Recusado(motivo) => RecuperacaoDaVista {
            viavel: false,
            motivo: Some(nome_do_motivo(motivo).to_string()),
            passos: Vec::new(),
        },
        viavel => RecuperacaoDaVista {
            viavel: true,
            motivo: None,
            passos: viavel
                .passos()
                .into_iter()
                .map(|p| nome_do_passo(p).to_string())
                .collect(),
        },
    });

    VistaDaExecucao {
        fase,
        baixado,
        total,
        falta_bytes: total.saturating_sub(baixado),
        percentual,
        pode_cancelar,
        pode_retomar,
        pode_reiniciar,
        retomada_de,
        verificacao_pendente: estado == EstadoDownload::Completo,
        recuperacao,
    }
}
