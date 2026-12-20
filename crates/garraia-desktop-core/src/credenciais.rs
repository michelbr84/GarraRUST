//! Cofre de credenciais do **Garra Setup** (#2087, S04).
//!
//! Este modulo entrega o *contrato e o ciclo de vida* da credencial: onde ela
//! mora, como e trocada sem perder a anterior e o que nunca pode vazar. Os
//! adaptadores por SO (Windows/macOS/Linux) entram em fatia propria e apenas
//! implementam [`Cofre`]; nenhuma regra de seguranca fica dentro deles.
//!
//! Regras estruturais:
//!
//! 1. **Troca verificada.** Um valor novo so substitui o antigo depois de ser
//!    validado e relido do cofre. Falha em qualquer passo restaura o valor
//!    anterior (ou remove o parcial, no primeiro provisionamento); quando a
//!    propria restauracao falha, o erro diz que o estado e incerto em vez de
//!    afirmar que nada mudou.
//! 2. **Sem segredo em diagnostico.** Nem [`ErroCofre`] nem [`FalhaTroca`]
//!    carregam o valor; so campo, conta e estado. [`Segredo`] tem `Debug`
//!    redigido e nunca e serializavel.
//! 3. **Sem queda para texto aberto.** Cofre bloqueado/ausente/sem permissao
//!    devolve erro; o chamador mostra o fluxo grafico de desbloqueio.

use std::fmt;

use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

/// Campo logico da credencial. O valor nunca aparece fora do cofre.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CampoCredencial {
    /// Chave de API do provedor escolhido.
    ProvedorApi,
    /// Token de bot do canal (ex.: Telegram).
    CanalBot,
    /// Material de sessao de canal que exige reconexao (ex.: WhatsApp).
    CanalSessao,
    /// Sessao autorizada do Garra Cloud (conta, instancia, modelos, validade).
    /// Nao guarda `state`, desafio nem token de login: ver
    /// [`crate::instalacao::nuvem_persistencia`].
    NuvemSessao,
}

impl CampoCredencial {
    fn rotulo(self) -> &'static str {
        match self {
            CampoCredencial::ProvedorApi => "provedor_api",
            CampoCredencial::CanalBot => "canal_bot",
            CampoCredencial::CanalSessao => "canal_sessao",
            CampoCredencial::NuvemSessao => "nuvem_sessao",
        }
    }
}

impl fmt::Display for CampoCredencial {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.rotulo())
    }
}

/// Alvo de um segredo: conta/instalacao escolhida + campo. A chave textual
/// serve para o cofre indexar e para diagnostico — nao e segredo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Alvo {
    conta: String,
    campo: CampoCredencial,
}

impl Alvo {
    /// Cria o alvo. A conta e um identificador nao sensivel (nome da
    /// instalacao, e-mail ou id do bot), nunca a credencial.
    pub fn new(conta: impl Into<String>, campo: CampoCredencial) -> Self {
        Self {
            conta: conta.into(),
            campo,
        }
    }

    /// Chave estavel usada pelo adaptador do cofre.
    pub fn chave(&self) -> String {
        format!("{}::{}", self.campo.rotulo(), self.conta)
    }

    /// Conta/instalacao dona do segredo.
    pub fn conta(&self) -> &str {
        &self.conta
    }

    /// Campo logico do segredo (publico para derivar alvos, ex.: backup).
    pub fn campo(&self) -> CampoCredencial {
        self.campo
    }
}

impl fmt::Display for Alvo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} de {}", self.campo, self.conta)
    }
}

/// Segredo em memoria. `Debug` redigido, sem `Serialize`, zerado ao sair.
pub struct Segredo(Zeroizing<String>);

impl Segredo {
    /// Embrulha um valor recem-coletado da UI transitoria ou do cofre.
    pub fn novo(valor: impl Into<String>) -> Self {
        Self(Zeroizing::new(valor.into()))
    }

    /// Empresta o valor para uso imediato (ex.: montar o request). O chamador
    /// nao deve copiar para outro lugar.
    pub fn expor(&self) -> &str {
        self.0.as_str()
    }
}

impl fmt::Debug for Segredo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Segredo(<redigido>)")
    }
}

/// Estado do cofre no SO/contexto atual. `Disponivel` e o unico que permite
/// leitura e escrita; os demais exigem fluxo grafico de desbloqueio.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EstadoCofre {
    /// Cofre acessivel neste contexto.
    Disponivel,
    /// Cofre existe mas esta bloqueado (ex.: chaveiro fechado).
    Bloqueado,
    /// Nenhum backend de cofre no sistema.
    Ausente,
    /// O processo nao tem permissao para o cofre do usuario.
    SemPermissao,
}

impl fmt::Display for EstadoCofre {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            EstadoCofre::Disponivel => "disponivel",
            EstadoCofre::Bloqueado => "bloqueado",
            EstadoCofre::Ausente => "ausente",
            EstadoCofre::SemPermissao => "sem permissao",
        })
    }
}

/// Falha de acesso ao cofre. Nunca carrega o segredo.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ErroCofre {
    /// Cofre indisponivel no estado indicado.
    #[error("cofre de credenciais indisponivel ({estado})")]
    Indisponivel {
        /// Estado observado.
        estado: EstadoCofre,
    },
    /// O backend recusou a operacao (I/O, serializacao, cota).
    #[error("o cofre recusou a operacao")]
    Recusado,
    /// Este cofre nao tem dialogo de desbloqueio do SO (#2087, S04-y).
    ///
    /// Apenas o chaveiro do sistema oferece o pedido grafico; a alternativa
    /// criptografada propria desbloqueia por senha e o cofre indisponivel nao
    /// tem o que desbloquear. Nada foi alterado quando este erro aparece.
    #[error("este cofre nao tem desbloqueio grafico")]
    SemDesbloqueioGrafico,
}

/// Armazenamento protegido de credenciais. Implementado por um adaptador por
/// SO; os testes usam uma implementacao em memoria.
pub trait Cofre {
    /// Estado atual do cofre.
    fn estado(&self) -> EstadoCofre;
    /// Le o segredo do alvo, se existir.
    fn ler(&self, alvo: &Alvo) -> Result<Option<Segredo>, ErroCofre>;
    /// Grava (ou substitui) o segredo do alvo.
    fn gravar(&mut self, alvo: &Alvo, segredo: Segredo) -> Result<(), ErroCofre>;
    /// Remove o segredo do alvo.
    fn apagar(&mut self, alvo: &Alvo) -> Result<(), ErroCofre>;
    /// Pede ao sistema operacional o desbloqueio da colecao padrao (#2087,
    /// S04-y) — o dialogo grafico do chaveiro.
    ///
    /// Efeito do SO, nao operacao de dado: pode nao existir (alternativa
    /// propria, cofre indisponivel) e pode nao surtir efeito mesmo respondendo
    /// ok. O chamador precisa **reler** [`Cofre::estado`] para dizer
    /// "desbloqueado". Nada e gravado por aqui.
    fn desbloquear_grafico(&self) -> Result<(), ErroCofre> {
        Err(ErroCofre::SemDesbloqueioGrafico)
    }
}

/// Resultado de uma troca bem-sucedida.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RelatoTroca {
    /// Havia credencial anterior preservada ate a verificacao.
    pub preservou_anterior: bool,
}

/// Falha de troca, ja classificada para a UI decidir o fluxo.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum FalhaTroca {
    /// O valor novo foi recusado pela validacao antes de tocar o cofre.
    #[error("credencial recusada: {0}")]
    Recusada(String),
    /// O cofre recusou a leitura inicial ou a escrita, **antes** de qualquer
    /// valor novo entrar; o valor anterior continua valido.
    #[error("cofre: {0}")]
    Cofre(#[from] ErroCofre),
    /// A releitura nao confirmou o valor gravado (divergiu ou falhou); a troca
    /// foi revertida e o cofre voltou ao estado anterior.
    #[error("a releitura do cofre nao confirmou a credencial; troca revertida")]
    Verificacao,
    /// O valor novo foi gravado, nao foi confirmado **e a reversao tambem
    /// falhou**: o cofre pode conter uma credencial nao verificada e a
    /// anterior pode ter sido perdida. A UI nao pode dizer "nada mudou" —
    /// precisa pedir a credencial de novo depois de destravar o cofre.
    #[error("credencial nao confirmada e a reversao falhou; informe a credencial novamente")]
    EstadoIncerto,
}

/// Substitui a credencial de `alvo` por `novo`, sem perder a anterior.
///
/// 1. `validar` roda primeiro, em memoria; recusa nao toca o cofre.
/// 2. Le a credencial anterior (se houver).
/// 3. Grava a nova e **rele**: releitura divergente *ou que falha* reverte
///    para a anterior ([`FalhaTroca::Verificacao`]).
/// 4. Se a propria reversao falhar, o resultado e
///    [`FalhaTroca::EstadoIncerto`] — nunca um erro que afirme que o valor
///    anterior continua la.
pub fn substituir(
    cofre: &mut dyn Cofre,
    alvo: &Alvo,
    novo: &str,
    validar: impl FnOnce(&str) -> Result<(), &str>,
) -> Result<RelatoTroca, FalhaTroca> {
    if let Err(motivo) = validar(novo) {
        return Err(FalhaTroca::Recusada(motivo.to_string()));
    }

    let anterior = cofre.ler(alvo)?;
    cofre.gravar(alvo, Segredo::novo(novo))?;

    // Daqui em diante o valor novo ja esta no cofre: nenhuma falha pode sair
    // por `?` como `FalhaTroca::Cofre`, que promete o anterior intacto. Uma
    // releitura que falha (cofre que tranca entre escrita e leitura) conta
    // como nao confirmada, igual a uma releitura divergente.
    let confere = matches!(cofre.ler(alvo), Ok(Some(relido)) if relido.expor() == novo);
    if !confere {
        // Reverte para o estado anterior: nunca deixa o cofre com um valor
        // que nao foi confirmado. Se a reversao falhar, diz isso.
        let revertido = match anterior {
            Some(antigo) => cofre.gravar(alvo, antigo),
            None => cofre.apagar(alvo),
        };
        return Err(match revertido {
            Ok(()) => FalhaTroca::Verificacao,
            Err(_) => FalhaTroca::EstadoIncerto,
        });
    }

    Ok(RelatoTroca {
        preservou_anterior: anterior.is_some(),
    })
}

/// Remove a credencial de um alvo, sem tocar em outros alvos.
pub fn revogar(cofre: &mut dyn Cofre, alvo: &Alvo) -> Result<(), ErroCofre> {
    match cofre.ler(alvo)? {
        Some(_) => cofre.apagar(alvo),
        None => Ok(()),
    }
}

// ---------------------------------------------------------------------------
// Estado visivel e recuperacao (#2087)
// ---------------------------------------------------------------------------

/// Estado da credencial como a UI pode mostra-lo. Nunca carrega o valor: a
/// interface so precisa saber se ha credencial e se ela esta utilizavel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EstadoCredencial {
    /// Credencial presente e utilizavel neste contexto.
    Configurado,
    /// Credencial presente, mas o token venceu e exige novo login.
    Expirado,
    /// Existe cofre, mas ele esta trancado: precisa do desbloqueio do SO.
    Bloqueado,
    /// O SO/contexto nao oferece cofre algum.
    Ausente,
    /// Cofre acessivel e sem credencial para o alvo.
    NaoConfigurado,
}

impl fmt::Display for EstadoCredencial {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            EstadoCredencial::Configurado => "configurado",
            EstadoCredencial::Expirado => "expirado",
            EstadoCredencial::Bloqueado => "bloqueado",
            EstadoCredencial::Ausente => "ausente",
            EstadoCredencial::NaoConfigurado => "nao configurado",
        })
    }
}

/// Proxima acao que a UI deve oferecer. Nao existe variante que grave em texto
/// aberto: a queda silenciosa para arquivo/.env e impossivel por construcao.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AcaoRecuperacao {
    /// Nada a fazer: credencial valida.
    Nenhuma,
    /// Coletar credencial pela UI transitoria e gravar no cofre.
    Configurar,
    /// Abrir o dialogo grafico de desbloqueio do chaveiro do SO.
    DesbloquearGrafico,
    /// Oferecer o cofre criptografado alternativo (sem texto aberto).
    OferecerAlternativaCriptografada,
    /// Orientar a correcao de permissao/ACL do cofre do usuario.
    ReconfigurarPermissoes,
    /// Refazer o login do provedor/canal (token vencido).
    Reautenticar,
    /// Abrir o Garra na sessao do usuario para desbloquear o chaveiro (#2087
    /// S04-af).
    ///
    /// O cofre da credencial pertence a sessao do usuario. Quando este processo
    /// subiu como servico do sistema nao existe sessao grafica onde o dialogo
    /// do chaveiro apareca: oferecer `desbloquear grafico` seria um botao que
    /// nunca abre. A tela encaminha a credencial para a sessao do usuario em
    /// vez de recadastrar a chave.
    AbrirSessaoDoUsuario,
    /// Promover ao principal a copia confirmada que ja esta no cofre (#2087
    /// S04-z). So aparece com credencial ausente e backup nao vazio; nunca
    /// substitui credencial viva.
    RestaurarBackup,
}

impl fmt::Display for AcaoRecuperacao {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            AcaoRecuperacao::Nenhuma => "nenhuma",
            AcaoRecuperacao::Configurar => "configurar",
            AcaoRecuperacao::DesbloquearGrafico => "desbloquear (grafico)",
            AcaoRecuperacao::OferecerAlternativaCriptografada => "alternativa criptografada",
            AcaoRecuperacao::ReconfigurarPermissoes => "corrigir permissoes",
            AcaoRecuperacao::Reautenticar => "reautenticar",
            AcaoRecuperacao::AbrirSessaoDoUsuario => "abrir a sessao do usuario",
            AcaoRecuperacao::RestaurarBackup => "restaurar backup",
        })
    }
}

/// Observa o estado da credencial **sem devolver o segredo**.
///
/// `expirado` vem da validade do token (metadado do provedor/canal), nao do
/// valor guardado. Cofre sem permissao e erro, porque exige acao do usuario
/// fora do app.
pub fn observar(
    cofre: &dyn Cofre,
    alvo: &Alvo,
    expirado: bool,
) -> Result<EstadoCredencial, ErroCofre> {
    match cofre.estado() {
        EstadoCofre::Bloqueado => Ok(EstadoCredencial::Bloqueado),
        EstadoCofre::Ausente => Ok(EstadoCredencial::Ausente),
        EstadoCofre::SemPermissao => Err(ErroCofre::Indisponivel {
            estado: EstadoCofre::SemPermissao,
        }),
        EstadoCofre::Disponivel => match cofre.ler(alvo)? {
            None => Ok(EstadoCredencial::NaoConfigurado),
            Some(_) if expirado => Ok(EstadoCredencial::Expirado),
            Some(_) => Ok(EstadoCredencial::Configurado),
        },
    }
}

/// Decide o que a UI mostra a partir do estado do cofre e da credencial.
pub fn acao_para(estado_cofre: EstadoCofre, credencial: EstadoCredencial) -> AcaoRecuperacao {
    match estado_cofre {
        EstadoCofre::Bloqueado => AcaoRecuperacao::DesbloquearGrafico,
        EstadoCofre::Ausente => AcaoRecuperacao::OferecerAlternativaCriptografada,
        EstadoCofre::SemPermissao => AcaoRecuperacao::ReconfigurarPermissoes,
        EstadoCofre::Disponivel => match credencial {
            EstadoCredencial::Configurado => AcaoRecuperacao::Nenhuma,
            EstadoCredencial::Expirado => AcaoRecuperacao::Reautenticar,
            EstadoCredencial::NaoConfigurado
            | EstadoCredencial::Bloqueado
            | EstadoCredencial::Ausente => AcaoRecuperacao::Configurar,
        },
    }
}

/// Decide a acao como [`acao_para`], mas levando em conta **quem subiu este
/// processo** (#2087, S04-af).
///
/// A distincao so importa no cofre trancado: na sessao do usuario o dialogo do
/// chaveiro abre ([`AcaoRecuperacao::DesbloquearGrafico`]); num servico do
/// sistema nao ha sessao grafica para ele, e a acao passa a ser
/// [`AcaoRecuperacao::AbrirSessaoDoUsuario`]. Nos demais estados do cofre o
/// modo nao muda nada — disponivel, ausente e sem permissao respondem o mesmo,
/// e `None` (modo nao observado) mantem exatamente a acao do contrato: sem
/// prova de servico do sistema nao se inventa um.
pub fn acao_para_modo(
    estado_cofre: EstadoCofre,
    credencial: EstadoCredencial,
    modo_inicio: Option<crate::setup::ModoInicio>,
) -> AcaoRecuperacao {
    if estado_cofre == EstadoCofre::Bloqueado
        && modo_inicio == Some(crate::setup::ModoInicio::ServicoSistema)
    {
        return AcaoRecuperacao::AbrirSessaoDoUsuario;
    }
    acao_para(estado_cofre, credencial)
}
