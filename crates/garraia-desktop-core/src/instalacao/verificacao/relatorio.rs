//! Pré-voo por componente e relatório exportável (#2092, S09).
//!
//! Separado de [`super`] para manter o contrato de prova legível; os tipos
//! são reexportados por ele, então os caminhos públicos não mudam.

use serde_json::json;

use super::{Aceite, Canal, ConfigCanal, EscolhaCanal, Limite, VERSAO_RELATORIO, Vinculo};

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
///
/// O estado do teste é **derivado da evidência**, nunca informado pela casca:
/// sem [`Aceite`] não há como exportar `aprovado_*`.
#[derive(Debug, Clone)]
pub struct Relatorio {
    pre_voo: PreVoo,
    canal: Canal,
    canal_config: ConfigCanal,
    teste: EstadoTeste,
    limite: Option<Limite>,
}

impl Relatorio {
    /// Monta o relatório a partir do pré-voo, do canal escolhido e, quando
    /// houve teste, do aceite junto com o vínculo atual da instalação.
    ///
    /// - sem teste: `NaoFeito`;
    /// - evidência que não descreve mais `atual`: `Expirado`;
    /// - aceite recusado ou de outro canal: `Falhou`;
    /// - aceite válido: `AprovadoTecnico`, ou `AprovadoPeloUsuario` com o
    ///   limite [`Limite::SemReciboDeVisualizacao`] quando não houve recibo.
    pub fn novo(
        pre_voo: PreVoo,
        escolha: EscolhaCanal,
        teste: Option<(&Aceite, &Vinculo)>,
    ) -> Self {
        let (teste, limite) = match teste {
            None => (EstadoTeste::NaoFeito, None),
            Some((aceite, atual)) => {
                if aceite.revalidar(atual).is_err() {
                    (EstadoTeste::Expirado, None)
                } else if aceite.canal() != escolha.canal || aceite.avaliar().is_err() {
                    (EstadoTeste::Falhou, None)
                } else {
                    match aceite.limite() {
                        Some(l) => (EstadoTeste::AprovadoPeloUsuario, Some(l)),
                        None => (EstadoTeste::AprovadoTecnico, None),
                    }
                }
            }
        };
        Self {
            pre_voo,
            canal: escolha.canal,
            canal_config: escolha.configuracao,
            teste,
            limite,
        }
    }

    /// Estado do teste derivado da evidência.
    pub fn teste(&self) -> EstadoTeste {
        self.teste
    }

    /// Limite declarado junto com a aprovação, se houver.
    pub fn limite(&self) -> Option<Limite> {
        self.limite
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
