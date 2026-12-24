//! Texto e código estáveis da etapa Cloud para a casca e a interface (#2090).
//!
//! O core já distingue os estados (`Iniciada`, `AguardandoConta`, `Conectada`,
//! `Expirada`, `Cancelada`, `Indisponivel`, `Incompativel`, `Desconectado`).
//! Faltava o que a tela mostra: um código estável (para teste e telemetria sem
//! texto), uma mensagem própria por estado e, quando existe ação do usuário, o
//! nome dela.
//!
//! # Por que "incompatível" não é "indisponível"
//!
//! Indisponível é o serviço fora do ar: tentar de novo resolve. Incompatível é
//! contrato diferente: tentar de novo **não** resolve, o aplicativo é que está
//! velho. Se a tela tratar os dois como "falhou", o usuário fica tentando
//! conectar para sempre.

use std::fmt;

use serde::Serialize;

use super::nuvem::{CONTRATO, Conexao, ErroNuvem, Estado};

/// O que o serviço autorizou e a tela mostra **antes** do gesto de concluir
/// (#2090, S107).
///
/// Sem isto a etapa pedia para confirmar "a conta, a instância e o modelo", e o
/// usuário não via nenhum dos três: confirmar às cegas não é confirmação
/// compreensível. Os dados saem da autorização que o serviço devolveu — nunca
/// de um formulário da webview.
#[derive(Clone, PartialEq, Eq, Serialize)]
pub struct Confirmacao {
    pub conta: String,
    pub instancia: String,
    pub modelos: Vec<String>,
}

/// `conta` costuma ser e-mail: fica fora do `Debug`, que acaba em log. A tela
/// recebe o valor por `Serialize`, que é o caminho da IPC, não do log.
impl fmt::Debug for Confirmacao {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Confirmacao")
            .field("conta", &"<redigido>")
            .field("instancia", &self.instancia)
            .field("modelos", &self.modelos)
            .finish()
    }
}

/// O que a interface desenha para a etapa Cloud.
#[derive(Clone, PartialEq, Eq, Serialize)]
pub struct Vista {
    pub estado: Estado,
    /// Código estável em `snake_case`; a tela escolhe o texto por ele.
    pub codigo: &'static str,
    pub mensagem: String,
    /// Ação que o usuário precisa tomar, quando existe uma.
    pub acao: Option<&'static str>,
    /// Contrato que **este** aplicativo fala; a mensagem de incompatível cita
    /// também o que o serviço respondeu.
    pub contrato_cliente: u32,
    /// Conta, instância e modelos autorizados, quando há algo a confirmar
    /// (#2090, S107). Fora de `AguardandoConta` com autorização, é `None`.
    ///
    /// Em `Box` para a `Vista` continuar pequena: ela é o tipo do erro em
    /// `Result<Vista, Vista>` e um campo inline grande faz o clippy recusar
    /// todo retorno (`result_large_err`).
    pub confirmacao: Option<Box<Confirmacao>>,
    /// Instante (epoch em segundos) em que a sessão conectada vence (#2090,
    /// S108). Só sessão provada tem prazo: `None` em qualquer outro estado, e
    /// a tela não inventa validade que o core não deu. A renovação devolve a
    /// vista com o prazo novo — antes disso a tela não tinha como avisar que a
    /// conexão estava perto de vencer, só descobria quando já tinha expirado.
    pub expira_em: Option<u64>,
    /// Link de autorização para abrir à mão quando o navegador do sistema não
    /// abriu (`acao: abrir_link`). Só a falha do navegador preenche este campo;
    /// é a mesma URL que iria ao navegador (state + desafio PKCE, nunca o
    /// verifier), e nenhuma outra vista carrega link.
    pub url_abrir: Option<String>,
}

/// `url_abrir` carrega o `state` do pedido, que o `Debug` do `Fluxo` também
/// esconde: a tela recebe o valor por `Serialize`, o log não.
impl fmt::Debug for Vista {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Vista")
            .field("estado", &self.estado)
            .field("codigo", &self.codigo)
            .field("mensagem", &self.mensagem)
            .field("acao", &self.acao)
            .field("contrato_cliente", &self.contrato_cliente)
            .field("confirmacao", &self.confirmacao)
            .field("expira_em", &self.expira_em)
            .field("url_abrir", &self.url_abrir.as_ref().map(|_| "<redigido>"))
            .finish()
    }
}

/// Ação exibida quando o navegador do sistema não abriu: a tela mostra a URL
/// de autorização para o usuário abrir/copiar. Sem a URL na vista, a mensagem
/// que pede "abra o link" não tem como ser cumprida.
pub const ACAO_ABRIR_LINK: &str = "abrir_link";

/// Ação exibida quando o serviço fala outro contrato.
pub const ACAO_ATUALIZAR: &str = "atualizar_aplicativo";
/// Ação exibida quando o login é de outra conta com uma sessão ainda montada.
pub const ACAO_DESCONECTAR: &str = "desconectar";
/// Ação exibida quando é a mesma conta em outra instância.
pub const ACAO_CONFIRMAR_OUTRA_INSTANCIA: &str = "confirmar_outra_instancia";
/// Ação exibida quando o login já voltou e falta provar a sessão para concluir
/// o vínculo (#2090, S106). Sem esta ação a tela não tinha gesto nenhum em
/// `AguardandoConta` e o vínculo parava ali para sempre.
pub const ACAO_CONCLUIR_CONEXAO: &str = "concluir_conexao";
/// Ação exibida quando o logout encerrou a memória mas a cópia persistida
/// continua no cofre e o usuário precisa resolver o cofre (#2087, S04-l).
pub const ACAO_DESBLOQUEAR_COFRE: &str = "desbloquear_cofre";
/// Código do logout que **não** conseguiu apagar a cópia persistida.
///
/// Distinto de `desconectado` de propósito: a sessão morreu neste aplicativo,
/// mas reabrir o app ainda a restauraria do cofre. A tela não pode dizer que o
/// logout persistiu.
pub const CODIGO_LOGOUT_NAO_PERSISTIDO: &str = "logout_nao_persistido";
/// Código da conexão que concluiu mas **não** ficou no cofre (#2090, S105).
///
/// A conexão vale nesta sessão — o serviço provou a sessão — mas reabrir o
/// aplicativo não a encontra. Distinto de `conectada` porque a tela precisa
/// dizer que o reinício perde a conexão, e distinto de `desconectado` porque
/// a sessão está viva agora.
pub const CODIGO_CONECTADA_NAO_PERSISTIDA: &str = "conectada_nao_persistida";

impl Vista {
    /// Converte estado + erro opcional na vista da tela.
    pub fn de(estado: Estado, erro: Option<&ErroNuvem>) -> Self {
        let (codigo, mensagem, acao) = match erro {
            Some(ErroNuvem::ContratoIncompativel { cliente, servico }) => (
                "contrato_incompativel",
                format!(
                    "O Garra Cloud respondeu com o contrato {servico}, e este aplicativo fala o {cliente}. Atualize o aplicativo para conectar."
                ),
                Some(ACAO_ATUALIZAR),
            ),
            Some(ErroNuvem::UrlInsegura) => (
                "url_insegura",
                "O endereço do Garra Cloud precisa ser https.".to_string(),
                None,
            ),
            Some(ErroNuvem::MaterialVazio) | Some(ErroNuvem::MaterialInvalido) => (
                "pedido_invalido",
                "Este pedido de conexão não pôde ser montado. Comece a conexão de novo.".to_string(),
                Some("recomecar"),
            ),
            Some(ErroNuvem::StateDivergente) => (
                "state_divergente",
                "O retorno não corresponde a este pedido de conexão. Comece de novo pelo aplicativo.".to_string(),
                Some("recomecar"),
            ),
            Some(ErroNuvem::CodigoAusente) => (
                "codigo_ausente",
                "O retorno do login veio sem o código de autorização.".to_string(),
                Some("recomecar"),
            ),
            Some(ErroNuvem::CredencialNaUrl) => (
                "credencial_na_url",
                "O retorno trouxe uma credencial na URL; por segurança ela foi recusada. Comece de novo pelo aplicativo.".to_string(),
                Some("recomecar"),
            ),
            Some(ErroNuvem::ParametroDesconhecido) => (
                "parametro_desconhecido",
                "O retorno trouxe um parâmetro que este aplicativo não reconhece. Atualize o aplicativo.".to_string(),
                Some(ACAO_ATUALIZAR),
            ),
            Some(ErroNuvem::Expirado) => (
                "expirado",
                "O tempo para concluir a conexão acabou. Comece de novo.".to_string(),
                Some("recomecar"),
            ),
            Some(ErroNuvem::Replay) => (
                "replay",
                "Este retorno já foi usado. Comece uma conexão nova.".to_string(),
                Some("recomecar"),
            ),
            Some(ErroNuvem::EtapaInvalida) => (
                "etapa_invalida",
                "A conexão não está nesta etapa; nada foi alterado. Comece de novo.".to_string(),
                Some("recomecar"),
            ),
            Some(ErroNuvem::ContaDiferente) => (
                "conta_diferente_exige_desconectar",
                "Este login é de outra conta. Desconecte a conta atual antes de conectar esta."
                    .to_string(),
                Some(ACAO_DESCONECTAR),
            ),
            Some(ErroNuvem::OutraInstanciaSemConfirmacao) => (
                "outra_instancia_exige_confirmacao",
                "Esta conta já está conectada em outra instância. Confirme para trocar de instância."
                    .to_string(),
                Some(ACAO_CONFIRMAR_OUTRA_INSTANCIA),
            ),
            None => match estado {
                Estado::Iniciada => (
                    "aguardando_navegador",
                    "Aguardando você concluir o login no navegador.".to_string(),
                    None,
                ),
                Estado::AguardandoConta => (
                    "aguardando_conta",
                    "Login recebido. Falta confirmar a conta, a instância e o modelo autorizados.".to_string(),
                    Some(ACAO_CONCLUIR_CONEXAO),
                ),
                Estado::Conectada => (
                    "conectada",
                    "Conectado ao Garra Cloud na conta e na instância autorizadas.".to_string(),
                    None,
                ),
                Estado::Expirada => (
                    "expirado",
                    "O tempo para concluir a conexão acabou. Comece de novo.".to_string(),
                    Some("recomecar"),
                ),
                Estado::Cancelada => (
                    "cancelada",
                    "Conexão cancelada por você. Nada foi alterado.".to_string(),
                    Some("recomecar"),
                ),
                Estado::Indisponivel => (
                    "indisponivel",
                    "O Garra Cloud está indisponível agora. Tente de novo em alguns minutos.".to_string(),
                    Some("tentar_de_novo"),
                ),
                Estado::Incompativel => (
                    "contrato_incompativel",
                    format!(
                        "O Garra Cloud usa um contrato mais novo que este aplicativo (cliente {CONTRATO}). Atualize o aplicativo para conectar."
                    ),
                    Some(ACAO_ATUALIZAR),
                ),
                Estado::Desconectado => (
                    "desconectado",
                    "Sem conexão com o Garra Cloud.".to_string(),
                    Some("conectar"),
                ),
            },
        };
        Self {
            estado,
            codigo,
            mensagem,
            acao,
            contrato_cliente: CONTRATO,
            confirmacao: None,
            expira_em: None,
            url_abrir: None,
        }
    }

    /// Vista do estado atual da conexão, já com o que há a confirmar (#2090,
    /// S107) e, quando a sessão vale, até quando ela vale (#2090, S108).
    ///
    /// `AguardandoConta` com autorização vinculada é exatamente o momento em que
    /// o usuário precisa ver conta, instância e modelo antes de concluir. Em
    /// qualquer outro estado — ou sem autorização — a confirmação é `None`.
    pub fn de_conexao(conexao: &Conexao) -> Self {
        let mut vista = Self::de(conexao.estado(), None);
        vista.confirmacao = vista.confirmacao_da_conexao(conexao);
        if vista.estado == Estado::Conectada {
            vista.expira_em = Some(conexao.expira_em());
        }
        vista
    }

    /// Identidade autorizada a exibir, quando o estado pede confirmação.
    fn confirmacao_da_conexao(&self, conexao: &Conexao) -> Option<Box<Confirmacao>> {
        if self.estado != Estado::AguardandoConta {
            return None;
        }
        conexao.autorizacao().map(|autorizacao| {
            Box::new(Confirmacao {
                conta: autorizacao.conta.clone(),
                instancia: autorizacao.instancia.clone(),
                modelos: autorizacao.modelos.clone(),
            })
        })
    }

    /// `true` quando a tela deve mostrar o bloco de "conectado". Incompatível
    /// nunca é conectado, mesmo que o serviço tenha autorizado algo.
    pub fn conectada(&self) -> bool {
        self.estado == Estado::Conectada && self.codigo == "conectada"
    }

    /// Vista da conexão que concluiu mas não ficou no cofre (#2090, S105).
    ///
    /// O estado é [`Estado::Conectada`] — a sessão vale agora. O código diz o
    /// resto: reabrir o aplicativo não a encontra, e o usuário precisa liberar
    /// o cofre para que o vínculo sobreviva.
    pub fn conectada_nao_persistida(estado_cofre: &str) -> Self {
        Self {
            estado: Estado::Conectada,
            codigo: CODIGO_CONECTADA_NAO_PERSISTIDA,
            mensagem: format!(
                "O Garra Cloud está conectado neste aplicativo, mas a sessão não pôde ser guardada no cofre (cofre {estado_cofre}). Se o aplicativo for fechado agora, a conexão precisará ser refeita. Libere o cofre e conecte de novo para que o vínculo sobreviva ao reinício."
            ),
            acao: Some(ACAO_DESBLOQUEAR_COFRE),
            contrato_cliente: CONTRATO,
            confirmacao: None,
            expira_em: None,
            url_abrir: None,
        }
    }

    /// Vista do logout que encerrou a memória mas não apagou a cópia persistida
    /// (#2087, S04-l).
    ///
    /// O estado continua `Desconectado` — é o que o aplicativo É agora. O
    /// código e a ação é que dizem que a cópia no cofre segue lá e que reabrir
    /// o app a restauraria. Nunca cita segredo: só o estado do cofre.
    pub fn logout_nao_persistido(estado_cofre: &str) -> Self {
        Self {
            estado: Estado::Desconectado,
            codigo: CODIGO_LOGOUT_NAO_PERSISTIDO,
            mensagem: format!(
                "A sessão foi encerrada neste aplicativo, mas a cópia guardada no cofre não pôde ser apagada (cofre {estado_cofre}). Resolva o cofre e saia de novo para que o logout valha também depois de reabrir."
            ),
            acao: Some(ACAO_DESBLOQUEAR_COFRE),
            contrato_cliente: CONTRATO,
            confirmacao: None,
            expira_em: None,
            url_abrir: None,
        }
    }
}
