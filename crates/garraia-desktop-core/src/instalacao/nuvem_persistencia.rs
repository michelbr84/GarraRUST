//! Sessão do Garra Cloud em armazenamento protegido (#2090, S29).
//!
//! A conexão provada (conta, instância, modelos e contrato) precisa sobreviver
//! ao reinício do aplicativo — reabrir não é parear de novo — e precisa
//! **parar de valer** quando vence. Este módulo é a única porta para o cofre
//! ([`crate::credenciais::Cofre`], S04): a casca nunca monta o payload à mão.
//!
//! # O que entra e o que não entra
//!
//! O formato é **fechado** e tem só o que o serviço autorizou:
//! `v`, `contrato`, `conta`, `instancia`, `modelos`, `expira_em`. `state`,
//! desafio, URL de autorização e token de login ficam de fora por construção:
//! são material de um único pareamento, não de uma sessão.
//!
//! # Três estados que não se confundem
//!
//! - [`EstadoSessao::SemSessao`] — cofre vazio: primeira vez, ou depois de
//!   desconectar.
//! - [`EstadoSessao::Expirada`] — havia sessão e ela venceu: a tela pede novo
//!   login; não afirma conexão.
//! - [`ErroSessao::Ilegivel`]/[`ErroSessao::VersaoDesconhecida`] — havia
//!   conteúdo que este cliente não entende: não é "primeira vez" e não é
//!   conexão; é estado a resolver.
//!
//! Cofre bloqueado/ausente/sem permissão propaga o erro do cofre
//! ([`ErroSessao::Cofre`]); nunca cai para "sem sessão" nem para texto aberto.

use serde::{Deserialize, Serialize};

use crate::credenciais::{Alvo, CampoCredencial, Cofre, ErroCofre, EstadoCofre, Segredo};

/// Versão do formato que este cliente grava e entende.
pub const VERSAO: u32 = 1;

/// Identificador não sensível da instalação no cofre: uma sessão Cloud por
/// máquina. A conta autorizada vive **dentro** do payload, não na chave.
const CONTA_DO_COFRE: &str = "garra-cloud";

/// A sessão como ela é gravada e relida.
///
/// O `Debug` é manual e redige `conta` (e-mail do usuário): a mesma regra de
/// "sem dado pessoal em diagnóstico" que o cofre aplica a
/// [`crate::credenciais::Segredo`]. Vale por tabela para [`EstadoSessao`].
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SessaoPersistida {
    /// Contrato do serviço que autorizou. Um cliente que não fala este
    /// contrato não deve apresentar a sessão como utilizável.
    pub contrato: u32,
    /// Conta autorizada (e-mail/identificador do serviço).
    pub conta: String,
    /// Instância vinculada.
    pub instancia: String,
    /// Modelos permitidos nesta instância.
    pub modelos: Vec<String>,
    /// Instante (epoch) em que a autorização vence.
    pub expira_em: u64,
}

impl std::fmt::Debug for SessaoPersistida {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SessaoPersistida")
            .field("contrato", &self.contrato)
            .field("conta", &"<redigido>")
            .field("instancia", &self.instancia)
            .field("modelos", &self.modelos)
            .field("expira_em", &self.expira_em)
            .finish()
    }
}

/// O que existe no cofre agora.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EstadoSessao {
    /// Nada gravado: primeira conexão ou após desconectar.
    SemSessao,
    /// Sessão válida no instante consultado.
    Ativa(SessaoPersistida),
    /// Sessão vencida: exige novo login, não renovação silenciosa.
    Expirada(SessaoPersistida),
}

/// Intenção declarada pelo usuário ao conectar com sessão já guardada.
///
/// `Padrao` é o caminho de quem só quer continuar; `OutraInstanciaConfirmada`
/// existe porque a mesma conta em **duas** instâncias cria duas sessões e não
/// pode acontecer por acidente.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Intencao {
    /// Fluxo normal: a instância guardada é a esperada.
    Padrao,
    /// O usuário confirmou, na tela, conectar outra instância da mesma conta.
    OutraInstanciaConfirmada,
}

/// O que fazer com a sessão guardada quando uma conta nova é autorizada.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decisao {
    /// Não havia sessão: conectar e gravar.
    Conectar,
    /// Mesma conta e mesma instância: reutilizar (renovar quando vencida).
    MesmaInstancia,
    /// Mesma conta, outra instância, com intenção explícita: substituir.
    TrocarDeInstancia,
}

/// Conta como chave de comparação: o serviço pode devolver o e-mail com outra
/// caixa/espaço, e isso não é uma conta nova — logo não pode burlar a guarda
/// de "mesma conta em outra instância".
fn conta_normalizada(conta: &str) -> String {
    conta.trim().to_lowercase()
}

/// Motivo fixo da recusa por conta diferente (S26): compartilhado com a
/// tradução para a vista, para as duas nunca divergirem.
pub const MOTIVO_CONTA_DIFERENTE: &str = "conta diferente exige desconectar";

/// Motivo fixo da recusa por outra instância da mesma conta sem confirmação.
pub const MOTIVO_OUTRA_INSTANCIA: &str = "mesma conta em outra instancia sem intencao";

/// Decide se a autorização nova pode substituir a sessão guardada.
///
/// Regras (S07, #2090):
/// * sem sessão guardada, conecta;
/// * mesma conta + mesma instância, reutiliza (inclusive vencida — o login
///   novo renova);
/// * mesma conta + outra instância só com [`Intencao::OutraInstanciaConfirmada`];
/// * conta diferente exige desconectar antes (S26): conectar por cima
///   deixaria a sessão anterior valendo sem o usuário ter pedido.
///
/// O erro nunca cita a conta: as mensagens são categorias fixas.
pub fn decidir(
    estado: &EstadoSessao,
    conta: &str,
    instancia: &str,
    intencao: Intencao,
) -> Result<Decisao, ErroSessao> {
    let guardada = match estado {
        EstadoSessao::SemSessao => return Ok(Decisao::Conectar),
        EstadoSessao::Ativa(s) | EstadoSessao::Expirada(s) => s,
    };
    if conta_normalizada(&guardada.conta) != conta_normalizada(conta) {
        return Err(ErroSessao::Recusada(MOTIVO_CONTA_DIFERENTE));
    }
    // Normaliza os dois lados: `validar`/`gravar` aceitam e persistem o valor
    // verbatim, entao espaco nas bordas do lado guardado nao cria instancia nova.
    if guardada.instancia.trim() == instancia.trim() {
        return Ok(Decisao::MesmaInstancia);
    }
    match intencao {
        Intencao::OutraInstanciaConfirmada => Ok(Decisao::TrocarDeInstancia),
        Intencao::Padrao => Err(ErroSessao::Recusada(MOTIVO_OUTRA_INSTANCIA)),
    }
}

/// Falha de persistência/leitura da sessão.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ErroSessao {
    /// Payload recusado antes de tocar o cofre.
    #[error("sessao recusada: {0}")]
    Recusada(&'static str),
    /// O cofre recusou a operação (bloqueado, ausente, sem permissão, I/O).
    #[error("cofre: {0}")]
    Cofre(#[from] ErroCofre),
    /// O conteúdo gravado não é o formato deste cliente.
    ///
    /// `motivo` é uma categoria fixa, nunca a mensagem do desserializador:
    /// ela cita o valor ofensor, que é conteúdo do cofre.
    #[error("sessao persistida ilegivel: {motivo}")]
    Ilegivel { motivo: &'static str },
    /// Formato de outra versão: recusa nomeada, não interpretação parcial.
    #[error("esquema de sessao desconhecido: v{v}")]
    VersaoDesconhecida { v: u32 },
    /// A releitura não confirmou o que foi gravado.
    #[error("a releitura do cofre nao confirmou a sessao gravada")]
    NaoConfirmada,
}

/// Validação do payload. Roda em memória, antes do cofre.
fn validar(s: &SessaoPersistida) -> Result<(), ErroSessao> {
    if s.contrato == 0 {
        return Err(ErroSessao::Recusada("contrato zero"));
    }
    if s.conta.trim().is_empty() {
        return Err(ErroSessao::Recusada("conta vazia"));
    }
    if s.instancia.trim().is_empty() {
        return Err(ErroSessao::Recusada("instancia vazia"));
    }
    if s.modelos.is_empty() || s.modelos.iter().any(|m| m.trim().is_empty()) {
        return Err(ErroSessao::Recusada("modelos vazios"));
    }
    if s.expira_em == 0 {
        return Err(ErroSessao::Recusada("validade zero"));
    }
    Ok(())
}

/// Alvo fixo da sessão Cloud nesta instalação.
pub fn alvo() -> Alvo {
    Alvo::new(CONTA_DO_COFRE, CampoCredencial::NuvemSessao)
}

/// Grava a sessão protegida e **relê** para confirmar.
///
/// Recusa de validação acontece antes de qualquer escrita; releitura
/// divergente devolve [`ErroSessao::NaoConfirmada`] em vez de sucesso.
pub fn gravar(cofre: &mut dyn Cofre, sessao: &SessaoPersistida) -> Result<(), ErroSessao> {
    validar(sessao)?;

    // Envelope fechado: a versão viaja junto para que uma leitura futura não
    // interprete campos de outro esquema.
    let envelope = Envelope {
        v: VERSAO,
        contrato: sessao.contrato,
        conta: sessao.conta.clone(),
        instancia: sessao.instancia.clone(),
        modelos: sessao.modelos.clone(),
        expira_em: sessao.expira_em,
    };
    let texto = serde_json::to_string(&envelope).map_err(|e| ErroSessao::Ilegivel {
        motivo: categoria(&e),
    })?;

    if cofre.estado() != EstadoCofre::Disponivel {
        return Err(ErroSessao::Cofre(ErroCofre::Indisponivel {
            estado: cofre.estado(),
        }));
    }
    cofre.gravar(&alvo(), Segredo::novo(texto.clone()))?;

    let confirmado = matches!(cofre.ler(&alvo()), Ok(Some(relido)) if relido.expor() == texto);
    if !confirmado {
        return Err(ErroSessao::NaoConfirmada);
    }
    Ok(())
}

/// Lê o estado da sessão no instante `agora` (epoch).
///
/// Vencimento é inclusivo: `agora == expira_em` já é [`EstadoSessao::Expirada`].
pub fn ler(cofre: &dyn Cofre, agora: u64) -> Result<EstadoSessao, ErroSessao> {
    if cofre.estado() != EstadoCofre::Disponivel {
        return Err(ErroSessao::Cofre(ErroCofre::Indisponivel {
            estado: cofre.estado(),
        }));
    }
    let Some(segredo) = cofre.ler(&alvo())? else {
        return Ok(EstadoSessao::SemSessao);
    };

    let sessao = decodificar(segredo.expor())?;
    Ok(if agora >= sessao.expira_em {
        EstadoSessao::Expirada(sessao)
    } else {
        EstadoSessao::Ativa(sessao)
    })
}

/// Apaga a sessão (logout/troca de conta). `true` se havia algo a apagar.
pub fn apagar(cofre: &mut dyn Cofre) -> Result<bool, ErroSessao> {
    if cofre.estado() != EstadoCofre::Disponivel {
        return Err(ErroSessao::Cofre(ErroCofre::Indisponivel {
            estado: cofre.estado(),
        }));
    }
    let existia = cofre.ler(&alvo())?.is_some();
    if existia {
        cofre.apagar(&alvo())?;
    }
    Ok(existia)
}

/// Por que o JSON foi recusado, sem repetir nada do conteúdo.
fn categoria(erro: &serde_json::Error) -> &'static str {
    use serde_json::error::Category;
    match erro.classify() {
        Category::Syntax | Category::Eof => "json invalido",
        Category::Data => "campos fora do formato",
        Category::Io => "falha de leitura",
    }
}

/// Envelope serializado: `v` primeiro e nenhum campo fora do formato.
///
/// Sem `Debug`: carrega `conta`.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope {
    v: u32,
    contrato: u32,
    conta: String,
    instancia: String,
    modelos: Vec<String>,
    expira_em: u64,
}

fn decodificar(texto: &str) -> Result<SessaoPersistida, ErroSessao> {
    let envelope: Envelope = serde_json::from_str(texto).map_err(|e| ErroSessao::Ilegivel {
        motivo: categoria(&e),
    })?;
    if envelope.v != VERSAO {
        return Err(ErroSessao::VersaoDesconhecida { v: envelope.v });
    }
    let sessao = SessaoPersistida {
        contrato: envelope.contrato,
        conta: envelope.conta,
        instancia: envelope.instancia,
        modelos: envelope.modelos,
        expira_em: envelope.expira_em,
    };
    validar(&sessao)?;
    Ok(sessao)
}
