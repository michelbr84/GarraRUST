//! Vista serializavel da etapa de credenciais para a casca/UI (#2087, S04).
//!
//! O contrato ([`crate::credenciais`]) ja distingue o estado do cofre, o estado
//! da credencial e a acao de recuperacao. Faltava o que a tela desenha: um
//! codigo estavel (para teste e telemetria sem texto), a mensagem propria e a
//! acao em `snake_case`.
//!
//! # Regras que a vista carrega
//!
//! 1. **Nenhum segredo.** A vista so tem codigo, mensagem, estado e acao; o
//!    valor guardado nunca volta para a interface, nem para a tela que acabou
//!    de grava-lo.
//! 2. **O cofre manda.** Com cofre trancado, ausente ou sem permissao, nada pode
//!    ser lido: a vista depende so do cofre, e nao do estado da credencial.
//!    Uma tela que mostrasse "configurado" com o chaveiro fechado prometeria um
//!    dado que o processo nao consegue ler.
//! 3. **Coleta transitoria so quando ha onde gravar.** `coletar_valor` e falso
//!    quando o cofre nao aceita escrita (bloqueado/ausente/sem permissao) e
//!    quando a credencial ja esta valida — coletar de novo seria pedir o
//!    segredo sem uso.

use serde::Serialize;

use crate::credenciais::{AcaoRecuperacao, EstadoCofre, EstadoCredencial};

/// O que a tela de credenciais desenha.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Vista {
    /// Estado da credencial, tal como a tela pode mostra-lo.
    pub estado: EstadoCredencial,
    /// Codigo estavel em `snake_case`; a tela escolhe o texto por ele.
    pub codigo: &'static str,
    /// Mensagem propria do estado (texto de apoio da tela).
    pub mensagem: String,
    /// Acao que o usuario precisa tomar, quando existe uma.
    pub acao: AcaoRecuperacao,
    /// Codigo estavel da acao, para a tela nomear o botao.
    pub acao_codigo: &'static str,
    /// A UI pode coletar um valor **transitorio** para gravar no cofre?
    ///
    /// Nunca significa "mostrar o valor guardado": a vista nao tem campo para
    /// isso. Verdadeiro so quando o cofre aceita escrita e a credencial ainda
    /// nao serve (ausente ou expirada).
    pub coletar_valor: bool,
}

impl AcaoRecuperacao {
    /// Codigo estavel da acao, em `snake_case`.
    pub fn codigo(&self) -> &'static str {
        match self {
            AcaoRecuperacao::Nenhuma => "nenhuma",
            AcaoRecuperacao::Configurar => "configurar",
            AcaoRecuperacao::DesbloquearGrafico => "desbloquear_grafico",
            AcaoRecuperacao::OferecerAlternativaCriptografada => {
                "oferecer_alternativa_criptografada"
            }
            AcaoRecuperacao::ReconfigurarPermissoes => "reconfigurar_permissoes",
            AcaoRecuperacao::Reautenticar => "reautenticar",
        }
    }
}

/// Monta a vista da etapa de credenciais.
///
/// O estado do cofre decide primeiro: sem cofre utilizavel nao ha leitura e a
/// credencial guardada nao pode ser apresentada como configurada.
pub fn vista(estado_cofre: EstadoCofre, credencial: EstadoCredencial) -> Vista {
    let (estado, codigo, mensagem, acao, coletar_valor) = match estado_cofre {
        EstadoCofre::Bloqueado => (
            EstadoCredencial::Bloqueado,
            "cofre_bloqueado",
            "O chaveiro do sistema está trancado. Desbloqueie para o Garra guardar e usar a credencial.",
            AcaoRecuperacao::DesbloquearGrafico,
            false,
        ),
        EstadoCofre::Ausente => (
            EstadoCredencial::Ausente,
            "cofre_ausente",
            "Este sistema não oferece um chaveiro de credenciais. O Garra usa um cofre criptografado próprio, com desbloqueio guiado — nunca texto aberto.",
            AcaoRecuperacao::OferecerAlternativaCriptografada,
            false,
        ),
        EstadoCofre::SemPermissao => (
            EstadoCredencial::Bloqueado,
            "cofre_sem_permissao",
            "O Garra não tem permissão para o chaveiro deste usuário. Corrija as permissões para continuar.",
            AcaoRecuperacao::ReconfigurarPermissoes,
            false,
        ),
        EstadoCofre::Disponivel => match credencial {
            EstadoCredencial::Configurado => (
                EstadoCredencial::Configurado,
                "credencial_configurada",
                "Credencial guardada no chaveiro do sistema e pronta para uso.",
                AcaoRecuperacao::Nenhuma,
                false,
            ),
            EstadoCredencial::Expirado => (
                EstadoCredencial::Expirado,
                "credencial_expirada",
                "A credencial guardada venceu. Entre de novo para gerar outra.",
                AcaoRecuperacao::Reautenticar,
                true,
            ),
            EstadoCredencial::NaoConfigurado => (
                EstadoCredencial::NaoConfigurado,
                "credencial_nao_configurada",
                "Ainda não há credencial guardada. Informe a credencial para o Garra guardá-la no chaveiro.",
                AcaoRecuperacao::Configurar,
                true,
            ),
            // Inconsistencia do chamador (cofre disponivel, credencial presa):
            // a tela trata como "nao configurada" e deixa a acao de configurar;
            // nao inventa estado "configurado" sem leitura confirmada.
            EstadoCredencial::Bloqueado => (
                EstadoCredencial::Bloqueado,
                "cofre_bloqueado",
                "O chaveiro do sistema está trancado. Desbloqueie para o Garra guardar e usar a credencial.",
                AcaoRecuperacao::DesbloquearGrafico,
                false,
            ),
            EstadoCredencial::Ausente => (
                EstadoCredencial::Ausente,
                "cofre_ausente",
                "Este sistema não oferece um chaveiro de credenciais nesta sessão. O Garra usa um cofre criptografado próprio, com desbloqueio guiado — nunca texto aberto.",
                AcaoRecuperacao::OferecerAlternativaCriptografada,
                false,
            ),
        },
    };

    Vista {
        estado,
        codigo,
        mensagem: mensagem.to_string(),
        acao,
        acao_codigo: acao.codigo(),
        coletar_valor,
    }
}
