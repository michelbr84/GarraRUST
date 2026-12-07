//! Download retomável e cancelável do artefato oficial (#2085, S02).
//!
//! O transporte (HTTP `Range`, escrita do arquivo parcial) é da casca. Este
//! módulo decide **o que pedir** a partir do que já existe em disco e mantém o
//! estado que a interface mostra e o usuário pode cancelar/retomar.
//!
//! # Regras
//!
//! - Parcial menor que o total: retoma do byte existente (`Range`).
//! - Parcial igual ao total: não baixa de novo — só falta verificar.
//! - Parcial maior que o total: arquivo de outra release ou truncado; recomeça.
//! - Cancelar preserva o parcial; a próxima tentativa retoma dele.
//! - "Completo" significa **pronto para verificar**, nunca verificado: bytes
//!   baixados não provam integridade — quem prova é [`super::artefato`].

use thiserror::Error;

/// O que fazer com o que já está em disco.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decisao {
    /// Baixar do zero.
    Integral,
    /// Continuar a partir de `de` bytes.
    Retomar { de: u64 },
    /// O arquivo já tem o tamanho esperado; só verificar.
    Verificar,
}

/// Falhas do estado de download.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ErroDownload {
    /// Manifesto sem tamanho: não se planeja download às cegas.
    #[error("tamanho total do artefato desconhecido")]
    TotalInvalido,
    /// O servidor enviou mais bytes do que o total anunciado.
    #[error("chunk excede o total: {atual} > {total}")]
    ExcedeTotal { total: u64, atual: u64 },
    /// Chegou conteúdo depois do cancelamento.
    #[error("download cancelado")]
    Cancelado,
    /// Chegou conteúdo depois de completar.
    #[error("download ja completo")]
    JaCompleto,
}

/// Estado observável do download.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EstadoDownload {
    Baixando,
    Cancelado,
    Falhou,
    Completo,
}

/// Decide a requisição a partir do tamanho do parcial e do total anunciado.
pub fn decidir(parcial: u64, total: u64) -> Result<Decisao, ErroDownload> {
    if total == 0 {
        return Err(ErroDownload::TotalInvalido);
    }
    Ok(match parcial {
        p if p > total => Decisao::Integral,
        p if p == total => Decisao::Verificar,
        0 => Decisao::Integral,
        p => Decisao::Retomar { de: p },
    })
}

/// Progresso de um download com retomada e cancelamento.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Download {
    total: u64,
    baixado: u64,
    estado: EstadoDownload,
}

impl Download {
    /// Começa um download do zero.
    pub fn iniciar(total: u64) -> Result<Self, ErroDownload> {
        if total == 0 {
            return Err(ErroDownload::TotalInvalido);
        }
        Ok(Self {
            total,
            baixado: 0,
            estado: EstadoDownload::Baixando,
        })
    }

    /// Retoma a partir de `baixado` bytes já presentes em disco.
    pub fn retomar(total: u64, baixado: u64) -> Result<Self, ErroDownload> {
        if total == 0 {
            return Err(ErroDownload::TotalInvalido);
        }
        // Parcial maior que o total não pertence a este artefato: recomeça.
        let baixado = if baixado > total { 0 } else { baixado };
        Ok(Self {
            total,
            baixado,
            estado: EstadoDownload::Baixando,
        })
    }

    /// Consome um chunk recebido do transporte.
    ///
    /// Chunk que ultrapassa o total é recusado **sem** consumir bytes: o
    /// parcial em disco continua válido para a próxima tentativa.
    pub fn receber(&mut self, bytes: u64) -> Result<(), ErroDownload> {
        match self.estado {
            EstadoDownload::Cancelado => return Err(ErroDownload::Cancelado),
            EstadoDownload::Completo => return Err(ErroDownload::JaCompleto),
            EstadoDownload::Baixando | EstadoDownload::Falhou => {}
        }
        let atual = self.baixado.saturating_add(bytes);
        if atual > self.total {
            self.estado = EstadoDownload::Falhou;
            return Err(ErroDownload::ExcedeTotal {
                total: self.total,
                atual,
            });
        }
        self.baixado = atual;
        self.estado = if atual == self.total {
            EstadoDownload::Completo
        } else {
            EstadoDownload::Baixando
        };
        Ok(())
    }

    /// Cancela mantendo o parcial para retomada.
    pub fn cancelar(&mut self) {
        if self.estado != EstadoDownload::Completo {
            self.estado = EstadoDownload::Cancelado;
        }
    }

    /// Registra falha de rede mantendo o progresso.
    pub fn falhar(&mut self, _motivo: &str) {
        if self.estado != EstadoDownload::Completo {
            self.estado = EstadoDownload::Falhou;
        }
    }

    /// Zera o progresso e volta a baixar.
    pub fn reiniciar(&mut self) {
        self.baixado = 0;
        self.estado = EstadoDownload::Baixando;
    }

    /// Bytes já recebidos.
    pub fn baixado(&self) -> u64 {
        self.baixado
    }

    /// Total anunciado.
    pub fn total(&self) -> u64 {
        self.total
    }

    /// Estado atual.
    pub fn estado(&self) -> EstadoDownload {
        self.estado
    }

    /// Todos os bytes chegaram (ainda falta verificar integridade).
    pub fn completo(&self) -> bool {
        self.estado == EstadoDownload::Completo
    }

    /// Falta verificação de integridade antes de executar.
    pub fn requer_verificacao(&self) -> bool {
        self.completo()
    }
}
