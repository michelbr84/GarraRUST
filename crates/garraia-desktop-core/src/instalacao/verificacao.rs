//! Prova de conversa ponta a ponta do Garra Setup (#2092, S09).
//!
//! O #2084 já recusa `concluido = true` antes da etapa [`crate::setup::Etapa::TesteConversa`]
//! validada. Este módulo define **o que torna essa etapa válida**, para que a
//! casca não a marque com um `ask`/`health`, com o QR lido ou com um mock:
//!
//! 1. **Pré-voo por componente.** Binário/versão, destino, configuração
//!    efetiva, cofre, processo, provedor/modelo e canal são verificados um a
//!    um, com motivo e ação corretiva; componente ausente ou em falha impede
//!    o teste.
//! 2. **Conversa correlacionada.** Uma mensagem com identificador único é
//!    recebida, processada no provedor/modelo escolhido e respondida no mesmo
//!    canal e no mesmo chat. Fora de ordem, correlação trocada, resposta
//!    duplicada, tardia ou de outro runtime é recusa.
//! 3. **Entrega honesta.** Recibo técnico ou confirmação explícita do usuário;
//!    sem confirmação de visualização o relatório registra o limite em vez de
//!    inventar um recibo.
//! 4. **Evidência amarrada.** Versão, identidade da instalação, revisão da
//!    configuração, modelo, conta, canal, chat e digest do prompt fazem parte
//!    da prova; mudar qualquer um invalida o teste afetado.
//! 5. **Conclusão tipada.** [`Aceite::avaliar`] devolve [`TesteConcluido`],
//!    que só existe depois da prova completa e da entrega aceita; o crash
//!    antes disso mantém a instalação incompleta.
//!
//! # Sem rede, relógio ou segredo
//!
//! A casca observa os eventos e informa os instantes; o módulo só decide. O
//! [`Relatorio::exportar`] emite códigos de estado, nunca token, chat, conta,
//! identificador de instalação ou conteúdo da mensagem.

use serde_json::json;

/// Versão do relatório exportável. Sobe quando o formato muda.
pub const VERSAO_RELATORIO: u32 = 1;

/// Prazo máximo entre o início do teste e o evento observado.
pub const PRAZO_SEGUNDOS: u64 = 180;

/// Canal em que a conversa acontece.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Canal {
    /// Chat do próprio aplicativo.
    App,
    /// Telegram.
    Telegram,
    /// WhatsApp.
    WhatsApp,
}

impl Canal {
    fn codigo(self) -> &'static str {
        match self {
            Canal::App => "app",
            Canal::Telegram => "telegram",
            Canal::WhatsApp => "whatsapp",
        }
    }
}

/// Identificador único da mensagem de teste (8–64 caracteres alfanuméricos,
/// `-` ou `_`). Não é segredo; é o que correlaciona o teste a uma conversa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IdentificadorTeste(String);

impl IdentificadorTeste {
    /// Valida e embrulha o identificador. Gerar o valor é da casca, que tem
    /// fonte de entropia; aqui só se recusa forma fraca.
    pub fn novo(valor: &str) -> Result<Self, ErroTeste> {
        let valido = (8..=64).contains(&valor.len())
            && valor
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
        if !valido {
            return Err(ErroTeste::IdentificadorInvalido);
        }
        Ok(Self(valor.to_string()))
    }

    /// Valor textual.
    pub fn como_str(&self) -> &str {
        &self.0
    }
}

/// Foto do que estava configurado quando a prova foi produzida.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Vinculo {
    /// Versão do binário/aplicativo.
    pub versao: String,
    /// Identidade da instalação (não o diretório pessoal).
    pub instalacao: String,
    /// Revisão da configuração efetiva; sobe a cada mudança persistida.
    pub revisao_config: u64,
    /// Provedor/modelo escolhido.
    pub modelo: String,
    /// Conta do provedor em uso.
    pub conta: String,
    /// Canal escolhido.
    pub canal: Canal,
    /// Chat/destino vinculado, na forma que o canal usa.
    pub chat: String,
    /// SHA-256 do prompt efetivo, em hexadecimal minúsculo. O prompt em texto
    /// nunca entra na evidência.
    pub prompt_digest: String,
}

impl Vinculo {
    /// Valida os campos. Aceita qualquer revisão de configuração, inclusive 0
    /// (instalação nova), mas recusa campo vazio e digest que não seja SHA-256.
    #[allow(clippy::too_many_arguments)]
    pub fn novo(
        versao: &str,
        instalacao: &str,
        revisao_config: u64,
        modelo: &str,
        conta: &str,
        canal: Canal,
        chat: &str,
        prompt_digest: &str,
    ) -> Result<Self, ErroTeste> {
        if [versao, instalacao, modelo, conta, chat]
            .iter()
            .any(|v| v.trim().is_empty())
        {
            return Err(ErroTeste::VinculoInvalido);
        }
        let digest_valido = prompt_digest.len() == 64
            && prompt_digest
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
        if !digest_valido {
            return Err(ErroTeste::PromptInvalido);
        }
        Ok(Self {
            versao: versao.to_string(),
            instalacao: instalacao.to_string(),
            revisao_config,
            modelo: modelo.to_string(),
            conta: conta.to_string(),
            canal,
            chat: chat.to_string(),
            prompt_digest: prompt_digest.to_string(),
        })
    }
}

/// Campo do vínculo que mudou depois da prova.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Campo {
    Versao,
    Instalacao,
    Configuracao,
    Modelo,
    Conta,
    Canal,
    Chat,
    Prompt,
}

/// Fase observada da conversa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fase {
    /// O canal entregou a mensagem ao Garra.
    Recebimento,
    /// O modelo escolhido processou a mensagem.
    Processamento,
    /// A resposta correlacionada saiu para o chat correto.
    Resposta,
}

/// Evento observado pela casca, com a foto do vínculo **naquele momento**.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Evento {
    pub fase: Fase,
    pub identificador: IdentificadorTeste,
    pub correlacao: String,
    pub observado: Vinculo,
    pub instante_ms: u64,
}

impl Evento {
    /// Monta o evento; a validação acontece em [`Prova::registrar`].
    pub fn novo(
        fase: Fase,
        identificador: IdentificadorTeste,
        correlacao: &str,
        observado: Vinculo,
        instante_ms: u64,
    ) -> Self {
        Self {
            fase,
            identificador,
            correlacao: correlacao.to_string(),
            observado,
            instante_ms,
        }
    }
}

/// Falhas do contrato de teste de conversa.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ErroTeste {
    #[error("identificador de teste invalido")]
    IdentificadorInvalido,
    #[error("identificador do evento nao corresponde ao teste")]
    IdentificadorDivergente,
    #[error("vinculo com campo vazio")]
    VinculoInvalido,
    #[error("digest do prompt nao e sha-256 hexadecimal")]
    PromptInvalido,
    #[error("correlacao vazia")]
    CorrelacaoVazia,
    #[error("correlacao do evento nao corresponde ao teste")]
    CorrelacaoDivergente,
    #[error("versao diferente do vinculo")]
    VersaoDivergente,
    #[error("instalacao/runtime diferente do vinculo")]
    InstalacaoDivergente,
    #[error("configuracao mudou durante o teste")]
    ConfiguracaoMudou,
    #[error("modelo diferente do escolhido")]
    ModeloDivergente,
    #[error("conta diferente da escolhida")]
    ContaDivergente,
    #[error("canal diferente do escolhido")]
    CanalDivergente,
    #[error("chat diferente do vinculado")]
    ChatDivergente,
    #[error("prompt diferente do testado")]
    PromptDivergente,
    #[error("fase fora de ordem")]
    ForaDeOrdem,
    #[error("evento repetido")]
    Duplicado,
    #[error("evento fora do prazo do teste")]
    Expirado,
    #[error("prova de conversa incompleta")]
    ProvaIncompleta,
    #[error("entrega sem prova")]
    SemProvaDeEntrega,
    #[error("recibo de entrega invalido")]
    ReciboInvalido,
    #[error("entrega falhou")]
    EntregaFalhou,
    #[error("evidencia expirada: {0:?} mudou")]
    EvidenciaExpirada(Campo),
    #[error("canal externo nao configurado")]
    CanalNaoConfigurado,
    #[error("teste de conversa ausente")]
    TesteAusente,
}

/// Prova em construção. Só fica completa com recebimento, processamento e
/// resposta, nessa ordem, na mesma correlação e no mesmo vínculo.
#[derive(Debug, Clone)]
pub struct Prova {
    identificador: IdentificadorTeste,
    vinculo: Vinculo,
    inicio_ms: u64,
    correlacao: Option<String>,
    fases: Vec<Fase>,
}

impl Prova {
    /// Inicia a prova no instante informado pela casca.
    pub fn nova(identificador: IdentificadorTeste, vinculo: Vinculo, inicio_ms: u64) -> Self {
        Self {
            identificador,
            vinculo,
            inicio_ms,
            correlacao: None,
            fases: Vec::new(),
        }
    }

    /// Registra uma fase observada. Recusa tudo o que não pertença a este
    /// teste: outro runtime, outra configuração, resposta duplicada ou tardia.
    pub fn registrar(&mut self, evento: Evento) -> Result<(), ErroTeste> {
        if evento.instante_ms < self.inicio_ms
            || evento.instante_ms.saturating_sub(self.inicio_ms) > PRAZO_SEGUNDOS * 1_000
        {
            return Err(ErroTeste::Expirado);
        }
        if evento.identificador != self.identificador {
            return Err(ErroTeste::IdentificadorDivergente);
        }
        if evento.correlacao.trim().is_empty() {
            return Err(ErroTeste::CorrelacaoVazia);
        }
        if let Some(c) = &self.correlacao
            && c != &evento.correlacao
        {
            return Err(ErroTeste::CorrelacaoDivergente);
        }
        if self.fases.len() == 3 {
            return Err(ErroTeste::Duplicado);
        }
        if let Some(campo) = diferenca(&self.vinculo, &evento.observado) {
            return Err(erro_de_campo(campo));
        }
        let esperada = match self.fases.len() {
            0 => Fase::Recebimento,
            1 => Fase::Processamento,
            _ => Fase::Resposta,
        };
        if evento.fase != esperada {
            if self.fases.last() == Some(&evento.fase) {
                return Err(ErroTeste::Duplicado);
            }
            return Err(ErroTeste::ForaDeOrdem);
        }
        if self.correlacao.is_none() {
            self.correlacao = Some(evento.correlacao);
        }
        self.fases.push(evento.fase);
        Ok(())
    }

    /// As três fases foram observadas na ordem?
    pub fn concluida(&self) -> bool {
        self.fases.len() == 3
    }

    /// Fases já observadas, na ordem.
    pub fn fases(&self) -> &[Fase] {
        &self.fases
    }

    /// Primeiro campo que difere da configuração atual, se houver.
    pub fn desatualizada(&self, atual: &Vinculo) -> Option<Campo> {
        diferenca(&self.vinculo, atual)
    }

    /// Vínculo usado na prova.
    pub fn vinculo(&self) -> &Vinculo {
        &self.vinculo
    }
}

fn diferenca(esperado: &Vinculo, atual: &Vinculo) -> Option<Campo> {
    if esperado.versao != atual.versao {
        Some(Campo::Versao)
    } else if esperado.instalacao != atual.instalacao {
        Some(Campo::Instalacao)
    } else if esperado.revisao_config != atual.revisao_config {
        Some(Campo::Configuracao)
    } else if esperado.modelo != atual.modelo {
        Some(Campo::Modelo)
    } else if esperado.conta != atual.conta {
        Some(Campo::Conta)
    } else if esperado.canal != atual.canal {
        Some(Campo::Canal)
    } else if esperado.chat != atual.chat {
        Some(Campo::Chat)
    } else if esperado.prompt_digest != atual.prompt_digest {
        Some(Campo::Prompt)
    } else {
        None
    }
}

fn erro_de_campo(campo: Campo) -> ErroTeste {
    match campo {
        Campo::Versao => ErroTeste::VersaoDivergente,
        Campo::Instalacao => ErroTeste::InstalacaoDivergente,
        Campo::Configuracao => ErroTeste::ConfiguracaoMudou,
        Campo::Modelo => ErroTeste::ModeloDivergente,
        Campo::Conta => ErroTeste::ContaDivergente,
        Campo::Canal => ErroTeste::CanalDivergente,
        Campo::Chat => ErroTeste::ChatDivergente,
        Campo::Prompt => ErroTeste::PromptDivergente,
    }
}

/// Prova de entrega da resposta no canal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entrega {
    /// O canal devolveu um recibo técnico (id de mensagem).
    Recibo(String),
    /// O usuário confirmou no app que viu a resposta.
    ConfirmadaPeloUsuario,
    /// O canal informou falha de entrega.
    Falhou,
    /// Nada foi observado.
    Ausente,
}

/// Limites que o relatório deve declarar em vez de esconder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Limite {
    /// Não há confirmação técnica de visualização; houve confirmação guiada.
    SemReciboDeVisualizacao,
}

/// Autorização tipada para marcar a etapa de teste como validada. Só
/// [`Aceite::avaliar`] constrói este valor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TesteConcluido(());

/// Prova completa + entrega aceita. A casca só grava a conclusão depois de
/// obter [`TesteConcluido`].
#[derive(Debug, Clone)]
pub struct Aceite {
    prova: Prova,
    entrega: Entrega,
}

impl Aceite {
    /// Monta o aceite; a avaliação acontece em [`Aceite::avaliar`].
    pub fn novo(prova: Prova, entrega: Entrega) -> Self {
        Self { prova, entrega }
    }

    /// Verifica prova completa e entrega honesta.
    pub fn avaliar(&self) -> Result<TesteConcluido, ErroTeste> {
        if !self.prova.concluida() {
            return Err(ErroTeste::ProvaIncompleta);
        }
        match &self.entrega {
            Entrega::Recibo(id) => {
                let ok = !id.is_empty()
                    && id.len() <= 128
                    && id.bytes().all(|b| {
                        b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b':')
                    });
                if !ok {
                    return Err(ErroTeste::ReciboInvalido);
                }
            }
            Entrega::ConfirmadaPeloUsuario => {}
            Entrega::Falhou => return Err(ErroTeste::EntregaFalhou),
            Entrega::Ausente => return Err(ErroTeste::SemProvaDeEntrega),
        }
        Ok(TesteConcluido(()))
    }

    /// Limite que acompanha o aceite, quando a entrega não tem recibo técnico.
    pub fn limite(&self) -> Option<Limite> {
        match self.entrega {
            Entrega::ConfirmadaPeloUsuario => Some(Limite::SemReciboDeVisualizacao),
            _ => None,
        }
    }

    /// O teste ainda descreve a configuração atual?
    pub fn revalidar(&self, atual: &Vinculo) -> Result<(), ErroTeste> {
        match self.prova.desatualizada(atual) {
            Some(campo) => Err(ErroTeste::EvidenciaExpirada(campo)),
            None => Ok(()),
        }
    }

    /// Canal provado por este aceite.
    pub fn canal(&self) -> Canal {
        self.prova.vinculo.canal
    }
}

/// Estado de configuração do canal escolhido.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigCanal {
    /// Canal configurado; exige prova de conversa.
    Configurado,
    /// Canal deliberadamente pulado.
    Pulado,
}

/// Canal escolhido no Setup.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EscolhaCanal {
    pub canal: Canal,
    pub configuracao: ConfigCanal,
}

/// Canal externo com configuração e conversa aprovadas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CanalAprovado {
    canal: Canal,
}

impl CanalAprovado {
    /// Canal aprovado.
    pub fn canal(self) -> Canal {
        self.canal
    }
}

/// Decide se o canal escolhido pode ser anunciado como pronto para conversar.
/// `Pulado` num canal externo é "não configurado", não sucesso nem falha.
pub fn avaliar_canal(
    escolha: &EscolhaCanal,
    aceite: Option<&Aceite>,
) -> Result<CanalAprovado, ErroTeste> {
    if escolha.configuracao == ConfigCanal::Pulado {
        return Err(ErroTeste::CanalNaoConfigurado);
    }
    let aceite = aceite.ok_or(ErroTeste::TesteAusente)?;
    if aceite.canal() != escolha.canal {
        return Err(ErroTeste::CanalDivergente);
    }
    aceite.avaliar()?;
    Ok(CanalAprovado {
        canal: escolha.canal,
    })
}

/// Componente verificado antes do teste de conversa.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Componente {
    Binario,
    Destino,
    Configuracao,
    Cofre,
    Processo,
    Provedor,
    Canal,
}

impl Componente {
    /// Todos os componentes obrigatórios.
    pub const TODOS: [Componente; 7] = [
        Componente::Binario,
        Componente::Destino,
        Componente::Configuracao,
        Componente::Cofre,
        Componente::Processo,
        Componente::Provedor,
        Componente::Canal,
    ];

    fn codigo(self) -> &'static str {
        match self {
            Componente::Binario => "binario",
            Componente::Destino => "destino",
            Componente::Configuracao => "configuracao",
            Componente::Cofre => "cofre",
            Componente::Processo => "processo",
            Componente::Provedor => "provedor",
            Componente::Canal => "canal",
        }
    }
}

/// Resultado da verificação de um componente.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EstadoComponente {
    Ok,
    Falha,
    NaoAplicavel,
}

impl EstadoComponente {
    fn codigo(self) -> &'static str {
        match self {
            EstadoComponente::Ok => "ok",
            EstadoComponente::Falha => "falha",
            EstadoComponente::NaoAplicavel => "nao_aplicavel",
        }
    }
}

/// Motivo declarado no relatório (código, não texto livre).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Motivo {
    Nenhum,
    VersaoDivergente,
    DestinoNaoAutorizado,
    ConfiguracaoIlegivel,
    CofreIndisponivel,
    ProcessoAusente,
    ProvedorNaoSelecionado,
    CanalNaoConfigurado,
    EvidenciaAusente,
    EvidenciaExpirada,
}

impl Motivo {
    fn codigo(self) -> &'static str {
        match self {
            Motivo::Nenhum => "nenhum",
            Motivo::VersaoDivergente => "versao_divergente",
            Motivo::DestinoNaoAutorizado => "destino_nao_autorizado",
            Motivo::ConfiguracaoIlegivel => "configuracao_ilegivel",
            Motivo::CofreIndisponivel => "cofre_indisponivel",
            Motivo::ProcessoAusente => "processo_ausente",
            Motivo::ProvedorNaoSelecionado => "provedor_nao_selecionado",
            Motivo::CanalNaoConfigurado => "canal_nao_configurado",
            Motivo::EvidenciaAusente => "evidencia_ausente",
            Motivo::EvidenciaExpirada => "evidencia_expirada",
        }
    }
}

/// Ação corretiva sugerida para o componente.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Acao {
    Nenhuma,
    Reinstalar,
    EscolherDestino,
    CorrigirConfiguracao,
    LiberarCofre,
    IniciarProcesso,
    EscolherModelo,
    ConfigurarCanal,
    RefazerTeste,
}

impl Acao {
    fn codigo(self) -> &'static str {
        match self {
            Acao::Nenhuma => "nenhuma",
            Acao::Reinstalar => "reinstalar",
            Acao::EscolherDestino => "escolher_destino",
            Acao::CorrigirConfiguracao => "corrigir_configuracao",
            Acao::LiberarCofre => "liberar_cofre",
            Acao::IniciarProcesso => "iniciar_processo",
            Acao::EscolherModelo => "escolher_modelo",
            Acao::ConfigurarCanal => "configurar_canal",
            Acao::RefazerTeste => "refazer_teste",
        }
    }
}

/// Uma linha do relatório por componente.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Verificacao {
    pub componente: Componente,
    pub estado: EstadoComponente,
    pub motivo: Motivo,
}

impl Verificacao {
    /// Ação corretiva derivada do motivo.
    pub fn acao(&self) -> Acao {
        match self.motivo {
            Motivo::Nenhum => Acao::Nenhuma,
            Motivo::VersaoDivergente => Acao::Reinstalar,
            Motivo::DestinoNaoAutorizado => Acao::EscolherDestino,
            Motivo::ConfiguracaoIlegivel => Acao::CorrigirConfiguracao,
            Motivo::CofreIndisponivel => Acao::LiberarCofre,
            Motivo::ProcessoAusente => Acao::IniciarProcesso,
            Motivo::ProvedorNaoSelecionado => Acao::EscolherModelo,
            Motivo::CanalNaoConfigurado => Acao::ConfigurarCanal,
            Motivo::EvidenciaAusente | Motivo::EvidenciaExpirada => Acao::RefazerTeste,
        }
    }
}

/// Pré-voo por componente. Componente ausente conta como bloqueio.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PreVoo {
    verificacoes: Vec<Verificacao>,
}

impl PreVoo {
    /// Pré-voo vazio: todos os componentes faltando.
    pub fn novo() -> Self {
        Self::default()
    }

    /// Registra ou substitui a verificação de um componente (idempotente por
    /// componente, para refazer uma etapa não duplicar linha).
    pub fn registrar(&mut self, componente: Componente, estado: EstadoComponente, motivo: Motivo) {
        self.verificacoes.retain(|v| v.componente != componente);
        self.verificacoes.push(Verificacao {
            componente,
            estado,
            motivo,
        });
    }

    /// Componentes ainda não verificados.
    pub fn faltando(&self) -> Vec<Componente> {
        Componente::TODOS
            .iter()
            .copied()
            .filter(|c| !self.verificacoes.iter().any(|v| v.componente == *c))
            .collect()
    }

    /// Componentes em falha.
    pub fn bloqueios(&self) -> Vec<&Verificacao> {
        self.verificacoes
            .iter()
            .filter(|v| v.estado == EstadoComponente::Falha)
            .collect()
    }

    /// Pode seguir para o teste de conversa?
    pub fn pode_prosseguir(&self) -> bool {
        self.faltando().is_empty() && self.bloqueios().is_empty()
    }

    /// Linhas registradas, na ordem de registro.
    pub fn verificacoes(&self) -> &[Verificacao] {
        &self.verificacoes
    }
}

/// Resultado do teste, do ponto de vista da interface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EstadoTeste {
    NaoFeito,
    AprovadoTecnico,
    AprovadoPeloUsuario,
    Falhou,
    Expirado,
}

impl EstadoTeste {
    fn codigo(self) -> &'static str {
        match self {
            EstadoTeste::NaoFeito => "nao_feito",
            EstadoTeste::AprovadoTecnico => "aprovado_tecnico",
            EstadoTeste::AprovadoPeloUsuario => "aprovado_pelo_usuario",
            EstadoTeste::Falhou => "falhou",
            EstadoTeste::Expirado => "expirado",
        }
    }
}

/// Relatório exportável. Não carrega identificador, chat, conta, token nem
/// conteúdo da mensagem.
#[derive(Debug, Clone)]
pub struct Relatorio {
    pre_voo: PreVoo,
    canal: Canal,
    canal_config: ConfigCanal,
    teste: EstadoTeste,
    limite: Option<Limite>,
}

impl Relatorio {
    /// Monta o relatório a partir do pré-voo e do resultado do teste.
    pub fn novo(
        pre_voo: PreVoo,
        canal: Canal,
        canal_config: ConfigCanal,
        teste: EstadoTeste,
        limite: Option<Limite>,
    ) -> Self {
        Self {
            pre_voo,
            canal,
            canal_config,
            teste,
            limite,
        }
    }

    /// JSON determinístico com códigos de estado e ação. Serve para suporte
    /// sem anexar conversa, token ou identificador pessoal.
    pub fn exportar(&self) -> String {
        let componentes: Vec<_> = self
            .pre_voo
            .verificacoes
            .iter()
            .map(|v| {
                json!({
                    "componente": v.componente.codigo(),
                    "estado": v.estado.codigo(),
                    "motivo": v.motivo.codigo(),
                    "acao": v.acao().codigo(),
                })
            })
            .collect();
        let doc = json!({
            "versao_relatorio": VERSAO_RELATORIO,
            "componentes": componentes,
            "faltando": self
                .pre_voo
                .faltando()
                .iter()
                .map(|c| c.codigo())
                .collect::<Vec<_>>(),
            "canal": self.canal.codigo(),
            "canal_config": match self.canal_config {
                ConfigCanal::Configurado => "configurado",
                ConfigCanal::Pulado => "pulado",
            },
            "teste": self.teste.codigo(),
            "limite": self.limite.map(|l| match l {
                Limite::SemReciboDeVisualizacao => "sem_recibo_de_visualizacao",
            }),
        });
        serde_json::to_string(&doc).unwrap_or_else(|_| "{}".to_string())
    }
}
