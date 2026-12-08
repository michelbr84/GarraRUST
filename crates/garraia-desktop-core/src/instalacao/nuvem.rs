//! Contrato cliente/Cloud do Setup (#2090, S07).
//!
//! O navegador do sistema, o callback HTTP e o transporte são da casca. Este
//! módulo decide **quando a conexão com o Garra Cloud pode ser considerada
//! estabelecida**, e trava por teste as regras que a issue exige:
//!
//! * abrir a página ou concluir o login web não conecta — a sessão só vale com
//!   prova de resposta na conta, instância e modelo vinculados;
//! * o retorno carrega autorização de uso único com correlação (state) e
//!   desafio (PKCE); state divergente, replay ou credential na URL são recusa;
//! * estado errado, expirado, cancelado e serviço indisponível são distintos
//!   para o usuário, não um único "falhou";
//! * renovação mantém a conexão até novo prazo; logout limpa a vinculação e
//!   não deixa a sessão antiga autorizar nada.
//!
//! # Sem rede e sem segredo
//!
//! Nada aqui executa requisição, lê arquivo ou guarda credencial permanente.
//! Entrada é a URL de retorno (query string) e o resultado da prova de sessão
//! que a casca obteve. Assim o contrato é testável em qualquer host e o mesmo
//! código serve ao servidor de testes e ao serviço real.

use serde::Serialize;

/// Prazo da autorização de uso único, em segundos.
pub const VALIDADE_SEGUNDOS: u64 = 600;

/// Falhas de contrato da conexão Cloud.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ErroNuvem {
    #[error("url do servico nao usa https")]
    UrlInsegura,
    #[error("state ou desafio PKCE vazio")]
    MaterialVazio,
    #[error("state do retorno nao corresponde ao pedido")]
    StateDivergente,
    #[error("retorno sem codigo de autorizacao")]
    CodigoAusente,
    #[error("retorno traz credencial na url")]
    CredencialNaUrl,
    #[error("retorno traz parametro desconhecido")]
    ParametroDesconhecido,
    #[error("autorizacao expirada")]
    Expirado,
    #[error("retorno ja consumido (replay)")]
    Replay,
    #[error("conexao ainda nao aceita esta etapa")]
    EtapaInvalida,
}

/// Estados visíveis da conexão. Distintos de propósito: a interface precisa
/// dizer ao usuário qual aconteceu, e o teste fixa essa separação.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Estado {
    /// Pedido criado, aguardando retorno do navegador.
    Iniciada,
    /// Autorização recebida; falta vincular conta/instância e provar sessão.
    AguardandoConta,
    /// Sessão provada na conta, instância e modelo vinculados.
    Conectada,
    /// Autorização venceu sem conclusão.
    Expirada,
    /// O usuário cancelou o fluxo.
    Cancelada,
    /// O serviço respondeu indisponível.
    Indisponivel,
    /// Sem conexão (inicial ou após logout).
    Desconectado,
}

/// Conta, instância e modelos que o serviço autorizou.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Autorizacao {
    pub conta: String,
    pub instancia: String,
    pub modelos: Vec<String>,
}

impl Autorizacao {
    fn autoriza(&self, modelo: &str, instancia: &str) -> bool {
        self.instancia == instancia && self.modelos.iter().any(|m| m == modelo)
    }
}

/// Máquina de estados da conexão com o Garra Cloud.
#[derive(Debug, Clone)]
pub struct Conexao {
    base: String,
    state: String,
    desafio: String,
    expira_em: u64,
    estado: Estado,
    consumido: bool,
    autorizacao: Option<Autorizacao>,
}

impl Conexao {
    /// Cria o pedido de conexão. `base` deve ser https; `state` e `desafio`
    /// vêm da casca (aleatoriedade é dela) e não podem ser vazios.
    pub fn iniciar(base: &str, state: &str, desafio: &str, agora: u64) -> Result<Self, ErroNuvem> {
        if !base.starts_with("https://") {
            return Err(ErroNuvem::UrlInsegura);
        }
        if base.trim_start_matches("https://").trim().is_empty()
            || state.trim().is_empty()
            || desafio.trim().is_empty()
        {
            return Err(ErroNuvem::MaterialVazio);
        }
        Ok(Self {
            base: base.trim_end_matches('/').to_string(),
            state: state.to_string(),
            desafio: desafio.to_string(),
            expira_em: agora + VALIDADE_SEGUNDOS,
            estado: Estado::Iniciada,
            consumido: false,
            autorizacao: None,
        })
    }

    /// URL que a casca abre no navegador do sistema.
    pub fn url_autorizacao(&self) -> String {
        format!(
            "{}/auth/autorizar?response_type=code&state={}&code_challenge={}&code_challenge_method=S256",
            self.base, self.state, self.desafio
        )
    }

    pub fn estado(&self) -> Estado {
        self.estado
    }

    pub fn expira_em(&self) -> u64 {
        self.expira_em
    }

    pub fn conta(&self) -> Option<&str> {
        self.autorizacao.as_ref().map(|a| a.conta.as_str())
    }

    /// Processa a query string devolvida pelo navegador.
    ///
    /// A ordem importa: replay é recusado antes de qualquer avanço, prazo
    /// antes de consumir, e a URL não pode carregar credencial permanente.
    pub fn retorno(&mut self, consulta: &str, agora: u64) -> Result<(), ErroNuvem> {
        if self.consumido {
            return Err(ErroNuvem::Replay);
        }
        if agora > self.expira_em {
            self.estado = Estado::Expirada;
            return Err(ErroNuvem::Expirado);
        }

        let mut codigo = None;
        let mut state = None;
        for par in consulta.split('&').filter(|p| !p.is_empty()) {
            let (chave, valor) = par.split_once('=').unwrap_or((par, ""));
            match chave {
                "code" => codigo = Some(valor),
                "state" => state = Some(valor),
                "scope" | "iss" => {}
                "access_token" | "refresh_token" | "id_token" | "token" | "api_key" | "secret"
                | "password" => return Err(ErroNuvem::CredencialNaUrl),
                _ => return Err(ErroNuvem::ParametroDesconhecido),
            }
        }

        if state != Some(self.state.as_str()) {
            return Err(ErroNuvem::StateDivergente);
        }
        if codigo.map(str::is_empty).unwrap_or(true) {
            return Err(ErroNuvem::CodigoAusente);
        }

        self.consumido = true;
        self.estado = Estado::AguardandoConta;
        Ok(())
    }

    /// Vincula a conta/instância/modelos que o serviço autorizou. Não conecta.
    pub fn vincular(&mut self, autorizacao: Autorizacao) {
        if self.estado == Estado::AguardandoConta {
            self.autorizacao = Some(autorizacao);
        }
    }

    /// Registra a prova de sessão obtida pela casca. Só conecta quando a
    /// resposta veio do modelo e da instância vinculados.
    pub fn testar_sessao(&mut self, modelo: &str, instancia: &str) -> bool {
        let ok = self.estado == Estado::AguardandoConta
            && self
                .autorizacao
                .as_ref()
                .map(|a| a.autoriza(modelo, instancia))
                .unwrap_or(false);
        if ok {
            self.estado = Estado::Conectada;
        }
        ok
    }

    /// Renova o prazo mantendo a conexão enquanto ela vale.
    pub fn renovar(&mut self, agora: u64) -> Result<(), ErroNuvem> {
        if self.estado != Estado::Conectada {
            return Err(ErroNuvem::EtapaInvalida);
        }
        if agora > self.expira_em {
            self.estado = Estado::Expirada;
            return Err(ErroNuvem::Expirado);
        }
        self.expira_em = agora + VALIDADE_SEGUNDOS;
        Ok(())
    }

    /// Logout: some a conta e a sessão antiga deixa de autorizar.
    pub fn desconectar(&mut self) {
        self.autorizacao = None;
        self.estado = Estado::Desconectado;
    }

    pub fn cancelar(&mut self) {
        self.estado = Estado::Cancelada;
    }

    pub fn indisponivel(&mut self) {
        self.estado = Estado::Indisponivel;
    }
}
