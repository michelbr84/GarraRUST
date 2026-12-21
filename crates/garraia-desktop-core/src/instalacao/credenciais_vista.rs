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

use crate::credenciais::{AcaoRecuperacao, Cofre, EstadoCofre, EstadoCredencial};
use crate::credenciais_recuperacao;
use crate::instalacao::nuvem_persistencia::{self as persistencia, ErroSessao, EstadoSessao};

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
    /// O cofre do alvo e a alternativa criptografada propria?
    ///
    /// Quando verdadeiro, o desbloqueio e **por senha** do usuario, e nao o
    /// dialogo grafico do chaveiro do SO. A tela usa isto para oferecer o campo
    /// de senha so onde ele abre alguma coisa — no chaveiro do sistema a senha
    /// do cofre proprio nao se aplica (`NaoSeAplica` no core).
    pub alternativa: bool,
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
            AcaoRecuperacao::AbrirSessaoDoUsuario => "abrir_sessao_do_usuario",
            AcaoRecuperacao::RestaurarBackup => "restaurar_backup",
        }
    }
}

/// Monta a vista da etapa de credenciais considerando **como o processo foi
/// iniciado** (#2087, S04-af).
///
/// Com o cofre trancado e o processo subido como servico do sistema nao ha
/// sessao grafica onde o dialogo do chaveiro apareca: a tela encaminha a
/// credencial para a sessao do usuario em vez de oferecer um botao que nunca
/// abre. Em qualquer outro caso — inclusive modo nao observado — a vista e
/// exatamente a de [`vista`], para nao inventar um modo que o SO nao afirmou.
pub fn vista_com_modo(
    estado_cofre: EstadoCofre,
    credencial: EstadoCredencial,
    modo_inicio: Option<crate::setup::ModoInicio>,
) -> Vista {
    if estado_cofre == EstadoCofre::Bloqueado
        && modo_inicio == Some(crate::setup::ModoInicio::ServicoSistema)
    {
        let acao = AcaoRecuperacao::AbrirSessaoDoUsuario;
        return Vista {
            estado: EstadoCredencial::Bloqueado,
            codigo: "cofre_da_sessao_do_usuario",
            mensagem: "O chaveiro desta credencial pertence à sessão do usuário. O Garra está rodando como serviço do sistema e não abre o diálogo do chaveiro: abra o Garra na sessão do usuário para desbloqueá-lo.".to_string(),
            acao,
            acao_codigo: acao.codigo(),
            coletar_valor: false,
            alternativa: false,
        };
    }
    vista(estado_cofre, credencial)
}

/// Monta a vista da etapa de credenciais.
///
/// O estado do cofre decide primeiro: sem cofre utilizavel nao ha leitura e a
/// credencial guardada nao pode ser apresentada como configurada.
pub fn vista(estado_cofre: EstadoCofre, credencial: EstadoCredencial) -> Vista {
    montar(estado_cofre, credencial, false)
}

/// Texto de apoio da tela, escolhido pela origem do cofre.
///
/// O chaveiro do sistema e o cofre criptografado proprio sao lugares
/// diferentes: com a alternativa ativa, dizer "chaveiro do sistema" manda o
/// usuario procurar o segredo num gerenciador do SO onde ele nao esta (#2087,
/// S04-ag). A acao, o estado e o codigo nao mudam por causa do texto.
fn texto(alternativa: bool, chaveiro: &'static str, propria: &'static str) -> String {
    if alternativa {
        propria.to_string()
    } else {
        chaveiro.to_string()
    }
}

fn montar(estado_cofre: EstadoCofre, credencial: EstadoCredencial, alternativa: bool) -> Vista {
    let (estado, codigo, mensagem, acao, coletar_valor) = match estado_cofre {
        EstadoCofre::Bloqueado => (
            EstadoCredencial::Bloqueado,
            "cofre_bloqueado",
            texto(
                alternativa,
                "O chaveiro do sistema está trancado. Desbloqueie para o Garra guardar e usar a credencial.",
                "O cofre criptografado do Garra está trancado. Informe a senha do cofre para desbloqueá-lo.",
            ),
            AcaoRecuperacao::DesbloquearGrafico,
            false,
        ),
        EstadoCofre::Ausente => (
            EstadoCredencial::Ausente,
            "cofre_ausente",
            texto(
                alternativa,
                "Este sistema não oferece um chaveiro de credenciais. O Garra usa um cofre criptografado próprio, com desbloqueio guiado — nunca texto aberto.",
                "Este sistema não oferece um chaveiro de credenciais. O Garra usa um cofre criptografado próprio, com desbloqueio guiado — nunca texto aberto.",
            ),
            AcaoRecuperacao::OferecerAlternativaCriptografada,
            false,
        ),
        EstadoCofre::SemPermissao => (
            EstadoCredencial::Bloqueado,
            "cofre_sem_permissao",
            texto(
                alternativa,
                "O Garra não tem permissão para o chaveiro deste usuário. Corrija as permissões para continuar.",
                "O Garra não tem permissão para o cofre criptografado deste usuário. Corrija as permissões para continuar.",
            ),
            AcaoRecuperacao::ReconfigurarPermissoes,
            false,
        ),
        EstadoCofre::Disponivel => match credencial {
            EstadoCredencial::Configurado => (
                EstadoCredencial::Configurado,
                "credencial_configurada",
                texto(
                    alternativa,
                    "Credencial guardada no chaveiro do sistema e pronta para uso.",
                    "Credencial guardada no cofre criptografado do Garra e pronta para uso.",
                ),
                AcaoRecuperacao::Nenhuma,
                false,
            ),
            EstadoCredencial::Expirado => (
                EstadoCredencial::Expirado,
                "credencial_expirada",
                texto(
                    alternativa,
                    "A credencial guardada venceu. Entre de novo para gerar outra.",
                    "A credencial guardada no cofre criptografado do Garra venceu. Entre de novo para gerar outra.",
                ),
                AcaoRecuperacao::Reautenticar,
                true,
            ),
            EstadoCredencial::NaoConfigurado => (
                EstadoCredencial::NaoConfigurado,
                "credencial_nao_configurada",
                texto(
                    alternativa,
                    "Ainda não há credencial guardada. Informe a credencial para o Garra guardá-la no chaveiro.",
                    "Ainda não há credencial guardada no cofre criptografado do Garra. Informe a credencial para guardá-la.",
                ),
                AcaoRecuperacao::Configurar,
                true,
            ),
            // Inconsistencia do chamador (cofre disponivel, credencial presa):
            // a tela trata como "nao configurada" e deixa a acao de configurar;
            // nao inventa estado "configurado" sem leitura confirmada.
            EstadoCredencial::Bloqueado => (
                EstadoCredencial::Bloqueado,
                "cofre_bloqueado",
                texto(
                    alternativa,
                    "O chaveiro do sistema está trancado. Desbloqueie para o Garra guardar e usar a credencial.",
                    "O cofre criptografado do Garra não está aberto nesta sessão. Informe a senha do cofre para desbloqueá-lo.",
                ),
                AcaoRecuperacao::DesbloquearGrafico,
                false,
            ),
            EstadoCredencial::Ausente => (
                EstadoCredencial::Ausente,
                "cofre_ausente",
                texto(
                    alternativa,
                    "Este sistema não oferece um chaveiro de credenciais nesta sessão. O Garra usa um cofre criptografado próprio, com desbloqueio guiado — nunca texto aberto.",
                    "Este sistema não oferece um chaveiro de credenciais nesta sessão. O Garra usa um cofre criptografado próprio, com desbloqueio guiado — nunca texto aberto.",
                ),
                AcaoRecuperacao::OferecerAlternativaCriptografada,
                false,
            ),
        },
    };

    Vista {
        estado,
        codigo,
        mensagem,
        acao,
        acao_codigo: acao.codigo(),
        coletar_valor,
        alternativa,
    }
}

/// Vista de uma credencial gravada que **esta versão** não consegue ler.
///
/// Não é "não configurada": há conteúdo no cofre, e apresentar como ausente
/// esconderia um dado a resolver. Pede novo login para gravar outro payload.
pub fn vista_ilegivel() -> Vista {
    let acao = AcaoRecuperacao::Reautenticar;
    Vista {
        estado: EstadoCredencial::NaoConfigurado,
        codigo: "credencial_ilegivel",
        mensagem: "Há uma credencial gravada que esta versão do Garra não consegue ler. \
Entre de novo para gravar uma credencial neste formato."
            .to_string(),
        acao,
        acao_codigo: acao.codigo(),
        coletar_valor: true,
        alternativa: false,
    }
}

/// Monta a vista da credencial da sessão Cloud a partir do **cofre real**.
///
/// Fronteira casca↔core da #2087: a casca não escolhe estado nem traduz erro,
/// só entrega o cofre do sistema e o instante consultado. O cofre decide
/// primeiro (trancado/ausente/sem permissão não leem nada); com o cofre
/// disponível, a leitura distingue sessão ausente, ativa e vencida, e conteúdo
/// ilegível vira [`vista_ilegivel`] — nunca "não configurada".
pub fn vista_da_sessao(cofre: &dyn Cofre, agora: u64) -> Vista {
    vista_da_sessao_com(cofre, false, agora)
}

/// Igual a [`vista_da_sessao`], marcando se o cofre do alvo e a alternativa
/// criptografada propria (#2087, S04-j).
///
/// `alternativa` nao muda o estado nem o codigo: e so a origem do cofre, que a
/// tela precisa para pedir a senha em vez do dialogo grafico do chaveiro. A
/// marca vale para qualquer estado — um cofre proprio ja aberto continua sendo
/// a alternativa, e a tela nao deve esconder de onde vem a credencial.
pub fn vista_da_sessao_com(cofre: &dyn Cofre, alternativa: bool, agora: u64) -> Vista {
    estado_da_sessao(cofre, alternativa, agora)
}

/// Estado/codigo/acao da sessao; `alternativa` escolhe so o texto da origem.
fn estado_da_sessao(cofre: &dyn Cofre, alternativa: bool, agora: u64) -> Vista {
    let estado_cofre = cofre.estado();
    if estado_cofre != EstadoCofre::Disponivel {
        return montar(estado_cofre, EstadoCredencial::Bloqueado, alternativa);
    }
    match persistencia::ler(cofre, agora) {
        Ok(EstadoSessao::SemSessao) => {
            montar(estado_cofre, EstadoCredencial::NaoConfigurado, alternativa)
        }
        Ok(EstadoSessao::Ativa(_)) => {
            montar(estado_cofre, EstadoCredencial::Configurado, alternativa)
        }
        Ok(EstadoSessao::Expirada(_)) => {
            montar(estado_cofre, EstadoCredencial::Expirado, alternativa)
        }
        // O cofre mudou de estado entre as duas leituras: vale o estado vivo.
        Err(ErroSessao::Cofre(_)) => {
            montar(cofre.estado(), EstadoCredencial::Bloqueado, alternativa)
        }
        Err(_) => {
            let mut v = vista_ilegivel();
            v.alternativa = alternativa;
            v
        }
    }
}

/// Vista da sessao que conhece a **copia confirmada** do alvo (#2087, S04-aa).
///
/// Igual a [`vista_da_sessao_com`], exceto quando a acao seria `configurar`
/// (sessao ausente com o cofre disponivel) **e** existe copia confirmada do
/// mesmo alvo: a tela passa a oferecer `restaurar_backup` antes de pedir o
/// segredo de novo. A regra da decisao continua sendo a de
/// [`crate::credenciais_recuperacao::acao_com_backup`] — aqui so se traduz o
/// resultado para a vista, sem reimplementar o criterio.
///
/// Cofre trancado/ausente/sem permissao nao le backup nenhum: sem leitura nao
/// ha prova de copia, e a acao segue sendo a de sempre (desbloquear, oferecer a
/// alternativa, corrigir permissoes).
pub fn vista_da_sessao_recuperavel(
    cofre: &dyn Cofre,
    alternativa: bool,
    alvo: &crate::credenciais::Alvo,
    agora: u64,
) -> Vista {
    let mut v = vista_da_sessao_com(cofre, alternativa, agora);
    if v.acao != AcaoRecuperacao::Configurar {
        return v;
    }
    if credenciais_recuperacao::acao_com_backup(cofre, alvo, EstadoCredencial::NaoConfigurado)
        != AcaoRecuperacao::RestaurarBackup
    {
        return v;
    }
    v.codigo = "credencial_restauravel";
    v.mensagem = "A credencial sumiu, mas há uma cópia confirmada no chaveiro. \
Restaure do backup em vez de digitar o segredo de novo."
        .to_string();
    v.acao = AcaoRecuperacao::RestaurarBackup;
    v.acao_codigo = v.acao.codigo();
    v
}

/// Igual a [`vista_da_sessao_recuperavel`], mas conhecendo **como o processo foi
/// iniciado** (#2087, S04-ai).
///
/// A casca é quem observa o modo (`setup::modo_de_inicio`) e o entrega aqui: sem
/// isso, `vista_com_modo` existia no core e nunca chegava à tela, e o cofre do
/// chaveiro trancado num serviço do sistema continuava oferecendo um diálogo
/// gráfico que não existe naquela sessão.
///
/// A troca vale só para o caminho gráfico do chaveiro do sistema: a alternativa
/// criptografada abre por senha (sem diálogo) e a cópia confirmada só é lida com
/// o cofre disponível — nenhum dos dois muda por causa do modo.
pub fn vista_da_sessao_recuperavel_com_modo(
    cofre: &dyn Cofre,
    alternativa: bool,
    alvo: &crate::credenciais::Alvo,
    modo_inicio: Option<crate::setup::ModoInicio>,
    agora: u64,
) -> Vista {
    let v = vista_da_sessao_recuperavel(cofre, alternativa, alvo, agora);
    if v.acao == AcaoRecuperacao::DesbloquearGrafico
        && !v.alternativa
        && modo_inicio == Some(crate::setup::ModoInicio::ServicoSistema)
    {
        return vista_com_modo(cofre.estado(), EstadoCredencial::Bloqueado, modo_inicio);
    }
    v
}
