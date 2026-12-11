//! Sessão Cloud do Setup: uma conexão por vez, com vista pronta para a tela.
//!
//! A casca guarda esta sessão (um `Mutex`) e repassa os comandos IPC. Aqui não
//! há rede, disco nem segredo permanente: só a máquina de estados de
//! [`super::nuvem::Conexao`] e a tradução para [`super::nuvem_vista::Vista`].
//! Assim a regra que o usuário vê — inclusive "incompatível não é conectado" —
//! roda nos gates normais, onde a casca Tauri não é compilada.

use super::nuvem::{Autorizacao, Conexao, ErroNuvem, Estado};
use super::nuvem_vista::Vista;

/// Uma conexão Cloud por vez.
#[derive(Default)]
pub struct Sessao {
    atual: Option<Conexao>,
    /// Sobe a cada "cancelar" e a cada login reservado. Um login que esperou o
    /// navegador fora da trava só é adotado se nada disso aconteceu no meio.
    geracao: u64,
}

/// Reserva de um login cuja espera acontece fora da trava da sessão.
///
/// Obtida por [`Sessao::reservar_login`] **antes** de esperar o navegador e
/// devolvida em [`Sessao::adotar_reservado`]. Cancelar ou reservar outro login
/// no meio invalida a reserva: o retorno que chegar depois é descartado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReservaLogin(u64);

impl Sessao {
    pub fn nova() -> Self {
        Self::default()
    }

    /// Cria o pedido. `state` e `desafio` vêm da casca (a aleatoriedade é
    /// dela); a URL devolvida é a que o navegador do sistema abre.
    pub fn iniciar(
        &mut self,
        base: &str,
        state: &str,
        desafio: &str,
        agora: u64,
    ) -> Result<String, Vista> {
        match Conexao::iniciar(base, state, desafio, agora) {
            Ok(conexao) => {
                let url = conexao.url_autorizacao();
                self.atual = Some(conexao);
                Ok(url)
            }
            Err(e) => Err(self.erro_de(&e)),
        }
    }

    /// URL do pedido em andamento, se houver.
    pub fn url(&self) -> Option<String> {
        self.atual.as_ref().map(Conexao::url_autorizacao)
    }

    /// Adota uma conexão já concluída na etapa de retorno (o fluxo loopback
    /// termina fora desta sessão). Substitui a anterior — uma conexão por vez
    /// — e devolve a vista do estado que a conexão trouxe, nunca "conectada"
    /// só por ter sido adotada.
    pub fn adotar(&mut self, conexao: Conexao) -> Vista {
        let vista = Vista::de(conexao.estado(), None);
        self.atual = Some(conexao);
        vista
    }

    /// Reserva um login que vai esperar o navegador fora da trava.
    ///
    /// Invalida qualquer reserva anterior: só o pedido mais recente pode ser
    /// adotado.
    pub fn reservar_login(&mut self) -> ReservaLogin {
        self.geracao = self.geracao.wrapping_add(1);
        ReservaLogin(self.geracao)
    }

    /// Adota o retorno de um login reservado, se a reserva ainda vale.
    ///
    /// Cancelado (ou substituído por outro login) durante a espera, o retorno
    /// é descartado e a tela recebe o estado atual — o "cancelar" do usuário
    /// nunca é desfeito por um navegador que respondeu depois.
    pub fn adotar_reservado(
        &mut self,
        reserva: ReservaLogin,
        conexao: Conexao,
    ) -> Result<Vista, Vista> {
        if reserva != ReservaLogin(self.geracao) {
            return Err(self.vista());
        }
        Ok(self.adotar(conexao))
    }

    /// Processa o retorno do navegador.
    pub fn retorno(&mut self, consulta: &str, agora: u64) -> Result<Vista, Vista> {
        let Some(conexao) = self.atual.as_mut() else {
            return Err(Vista::de(Estado::Desconectado, None));
        };
        match conexao.retorno(consulta, agora) {
            Ok(()) => Ok(Vista::de(conexao.estado(), None)),
            Err(e) => Err(self.erro_de(&e)),
        }
    }

    /// Vincula a conta/instância/modelos autorizados pelo serviço.
    ///
    /// Contrato diferente não vincula: a sessão fica `Incompativel` e a vista
    /// manda atualizar o aplicativo — nunca "conectado".
    pub fn vincular(&mut self, autorizacao: Autorizacao) -> Result<Vista, Vista> {
        let Some(conexao) = self.atual.as_mut() else {
            return Err(Vista::de(Estado::Desconectado, None));
        };
        match conexao.vincular(autorizacao) {
            Ok(()) => Ok(Vista::de(conexao.estado(), None)),
            Err(e) => Err(self.erro_de(&e)),
        }
    }

    /// Prova de sessão obtida pela casca. Só conecta com modelo e instância
    /// vinculados; sem isso continua em `AguardandoConta`.
    pub fn testar_sessao(&mut self, modelo: &str, instancia: &str) -> Vista {
        let Some(conexao) = self.atual.as_mut() else {
            return Vista::de(Estado::Desconectado, None);
        };
        conexao.testar_sessao(modelo, instancia);
        Vista::de(conexao.estado(), None)
    }

    pub fn cancelar(&mut self) -> Vista {
        self.geracao = self.geracao.wrapping_add(1);
        match self.atual.as_mut() {
            Some(conexao) => {
                conexao.cancelar();
                Vista::de(conexao.estado(), None)
            }
            None => Vista::de(Estado::Desconectado, None),
        }
    }

    /// Estado atual para a tela abrir já sabendo onde parou.
    pub fn vista(&self) -> Vista {
        match self.atual.as_ref() {
            Some(conexao) => Vista::de(conexao.estado(), None),
            None => Vista::de(Estado::Desconectado, None),
        }
    }

    /// Erro sempre acompanhado do estado **depois** da recusa: é o estado que
    /// a tela desenha, não um "falhou" genérico.
    fn erro_de(&self, erro: &ErroNuvem) -> Vista {
        let estado = match erro {
            ErroNuvem::ContratoIncompativel { .. } => Estado::Incompativel,
            _ => self
                .atual
                .as_ref()
                .map(Conexao::estado)
                .unwrap_or(Estado::Desconectado),
        };
        Vista::de(estado, Some(erro))
    }
}
