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

use std::fmt;

use serde::Serialize;

/// Versão do contrato público cliente/Cloud que este cliente fala.
///
/// Entra na URL de autorização (`client_contract`) e é exigida no retorno da
/// autorização. Muda junto com o contrato, nunca por compatibilidade
/// presumida: um cliente antigo continua declarando a versão antiga e o
/// serviço decide.
pub const CONTRATO: u32 = 1;

/// Prazo da autorização de uso único, em segundos.
pub const VALIDADE_SEGUNDOS: u64 = 600;

/// Host canônico do Garra Cloud. A base da autorização só pode apontar para
/// este host ou para um subdomínio `*.garra.cloud` (comparação ASCII sem
/// distinção de caixa). A decisão de domínio vem do plano 0368 ("O botão abre
/// https://garra.cloud"): é a allowlist fechada que [`base_segura`] exige, para
/// um script na webview não conseguir levar o `state`/`challenge` e o
/// `redirect_uri` loopback para um host de terceiro.
pub const HOST_NUVEM: &str = "garra.cloud";

/// Falhas de contrato da conexão Cloud.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ErroNuvem {
    #[error("url do servico nao e https com host simples")]
    UrlInsegura,
    #[error("state ou desafio PKCE vazio")]
    MaterialVazio,
    #[error("state ou desafio PKCE com caractere fora do alfabeto de url")]
    MaterialInvalido,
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
    /// A autorização é de outra conta e a sessão vigente não foi encerrada
    /// (S26: trocar de conta é desconectar antes, nunca por cima).
    #[error("conta diferente exige desconectar")]
    ContaDiferente,
    /// Mesma conta, outra instância, sem o gesto explícito do usuário: a mesma
    /// conta em duas instâncias cria duas sessões e não pode acontecer por
    /// acidente.
    #[error("mesma conta em outra instancia sem confirmacao")]
    OutraInstanciaSemConfirmacao,
    #[error("contrato incompativel: cliente fala {cliente}, servico respondeu {servico}")]
    ContratoIncompativel { cliente: u32, servico: u32 },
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
    /// O serviço respondeu com outro contrato: atualizar o aplicativo resolve.
    Incompativel,
    /// Sem conexão (inicial ou após logout).
    Desconectado,
}

/// Conta, instância e modelos que o serviço autorizou, mais o contrato com que
/// o serviço respondeu. A versão vem do serviço: é ela que decide se este
/// cliente entende a resposta.
#[derive(Clone, PartialEq, Eq)]
pub struct Autorizacao {
    pub contrato: u32,
    pub conta: String,
    pub instancia: String,
    pub modelos: Vec<String>,
}

/// `conta` costuma ser e-mail: fica fora do `Debug`, que acaba em log.
impl fmt::Debug for Autorizacao {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Autorizacao")
            .field("conta", &"<redigido>")
            .field("instancia", &self.instancia)
            .field("modelos", &self.modelos)
            .finish()
    }
}

impl Autorizacao {
    fn autoriza(&self, modelo: &str, instancia: &str) -> bool {
        self.instancia == instancia && self.modelos.iter().any(|m| m == modelo)
    }
}

/// Máquina de estados da conexão com o Garra Cloud.
#[derive(Clone)]
pub struct Conexao {
    base: String,
    state: String,
    desafio: String,
    expira_em: u64,
    estado: Estado,
    consumido: bool,
    autorizacao: Option<Autorizacao>,
}

/// `state` e desafio correlacionam o pedido: ficam fora do `Debug`.
impl fmt::Debug for Conexao {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Conexao")
            .field("base", &self.base)
            .field("state", &"<redigido>")
            .field("desafio", &"<redigido>")
            .field("expira_em", &self.expira_em)
            .field("estado", &self.estado)
            .field("consumido", &self.consumido)
            .field("autorizacao", &self.autorizacao)
            .finish()
    }
}

/// Alfabeto "unreserved" da RFC 3986 — o mesmo do `code_challenge` (RFC 7636).
/// `state` e desafio entram na URL sem encoding e voltam comparados byte a
/// byte, então qualquer caractere fora daqui ou injeta parâmetro (`&`) ou
/// nunca mais casa na volta (`%26`).
fn material_de_url(valor: &str) -> bool {
    valor
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~'))
}

/// `https://host[:porta][/caminho]`, sem userinfo, consulta, fragmento, espaço
/// ou caractere de controle. `https://garra.cloud@evil.example` levaria o
/// navegador (e o `state`) para `evil.example`. Também recusa não-ASCII e os
/// metacaracteres de shell (`& | ^ < > " ' % \``): a URL termina entregue a
/// um processo do sistema para abrir o navegador, e nada legítimo numa base
/// de serviço precisa deles.
///
/// Por fim, o host tem de pertencer ao Garra Cloud ([`host_do_garra_cloud`]):
/// sem essa allowlist fechada, o destino da autorização era qualquer host
/// https, e um script na webview levava o `state`/`challenge` e o
/// `redirect_uri` loopback para um terceiro (#2267).
fn base_segura(base: &str) -> bool {
    let Some(resto) = base.strip_prefix("https://") else {
        return false;
    };
    if base.chars().any(|c| {
        c.is_whitespace()
            || c.is_control()
            || !c.is_ascii()
            || matches!(
                c,
                '?' | '#' | '\\' | '&' | '|' | '^' | '<' | '>' | '"' | '\'' | '`' | '%'
            )
    }) {
        return false;
    }
    let host = resto.split('/').next().unwrap_or("");
    if host.is_empty() || host.contains('@') {
        return false;
    }
    host_do_garra_cloud(host)
}

/// O host é do Garra Cloud: o apex [`HOST_NUVEM`] ou um subdomínio
/// `*.garra.cloud`, comparação ASCII sem distinção de caixa. O host já chega
/// sem userinfo e em ASCII ([`base_segura`] recusa os dois antes). Porta
/// explícita (`garra.cloud:443`), IP, host vazio, falso subdomínio
/// (`evilgarra.cloud`), sufixo enganoso (`garra.cloud.evil.example`) e rótulo
/// vazio ou malformado (`.garra.cloud`, `a..garra.cloud`) ficam de fora.
fn host_do_garra_cloud(host: &str) -> bool {
    let host = host.to_ascii_lowercase();
    if host == HOST_NUVEM {
        return true;
    }
    // Subdomínio: `<rótulo>(.<rótulo>)*.garra.cloud`, cada rótulo DNS válido
    // (não vazio, `[a-z0-9-]`, sem hífen nas pontas). Assim `.garra.cloud`,
    // `a..garra.cloud` e `-a.garra.cloud` ficam de fora.
    host.strip_suffix(HOST_NUVEM)
        .and_then(|prefixo| prefixo.strip_suffix('.'))
        .is_some_and(|rotulos| rotulos.split('.').all(rotulo_dns))
}

/// Rótulo DNS em minúsculas: 1..=63 de `[a-z0-9-]`, sem hífen no início/fim.
fn rotulo_dns(rotulo: &str) -> bool {
    (1..=63).contains(&rotulo.len())
        && !rotulo.starts_with('-')
        && !rotulo.ends_with('-')
        && rotulo
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// Aceita apenas `http://127.0.0.1:<porta>/callback`, porta não nula.
fn retorno_seguro(retorno: &str) -> bool {
    let Some(resto) = retorno.strip_prefix("http://127.0.0.1:") else {
        return false;
    };
    let Some((porta, caminho)) = resto.split_once('/') else {
        return false;
    };
    caminho == "callback" && porta.parse::<u16>().map(|p| p != 0).unwrap_or(false)
}

impl Conexao {
    /// Cria o pedido de conexão. `base` deve ser https com host simples;
    /// `state` e `desafio` vêm da casca (aleatoriedade é dela), não podem ser
    /// vazios e ficam no alfabeto que não precisa de encoding em URL.
    pub fn iniciar(base: &str, state: &str, desafio: &str, agora: u64) -> Result<Self, ErroNuvem> {
        if !base_segura(base) {
            return Err(ErroNuvem::UrlInsegura);
        }
        if state.is_empty() || desafio.is_empty() {
            return Err(ErroNuvem::MaterialVazio);
        }
        if !material_de_url(state) || !material_de_url(desafio) {
            return Err(ErroNuvem::MaterialInvalido);
        }
        Ok(Self {
            base: base.trim_end_matches('/').to_string(),
            state: state.to_string(),
            desafio: desafio.to_string(),
            expira_em: agora.saturating_add(VALIDADE_SEGUNDOS),
            estado: Estado::Iniciada,
            consumido: false,
            autorizacao: None,
        })
    }

    /// URL que a casca abre no navegador do sistema. Declara a versão do
    /// contrato para o serviço poder recusar um cliente antigo.
    pub fn url_autorizacao(&self) -> String {
        format!(
            "{}/auth/autorizar?response_type=code&state={}&code_challenge={}&code_challenge_method=S256&client_contract={}",
            self.base, self.state, self.desafio, CONTRATO
        )
    }

    /// URL de autorização com o destino loopback do retorno declarado.
    ///
    /// `None` quando `retorno` não é `http://127.0.0.1:<porta>/callback`:
    /// um retorno fora de loopback entregaria o código a terceiros, e um
    /// destino inventado pela casca não é aceito só porque veio dela.
    pub fn url_autorizacao_com_retorno(&self, retorno: &str) -> Option<String> {
        if !retorno_seguro(retorno) {
            return None;
        }
        let codificado = retorno.replace(':', "%3A").replace('/', "%2F");
        Some(format!(
            "{}&redirect_uri={codificado}",
            self.url_autorizacao()
        ))
    }

    pub fn estado(&self) -> Estado {
        self.estado
    }

    /// A conexão conectada autoriza este modelo nesta instância?
    ///
    /// Só uma conexão em [`Estado::Conectada`] autoriza; é a pergunta que a
    /// sessão restaurada do cofre precisa responder sem nova prova de rede.
    pub fn autoriza(&self, modelo: &str, instancia: &str) -> bool {
        self.estado == Estado::Conectada
            && self
                .autorizacao
                .as_ref()
                .map(|a| a.autoriza(modelo, instancia))
                .unwrap_or(false)
    }

    /// Reconstrói uma conexão já provada a partir da sessão persistida
    /// ([`super::nuvem_persistencia`]) — o reinício do aplicativo não refaz o
    /// pareamento. `state`, desafio e URL do pedido original ficam vazios:
    /// são material de um único login, não de uma sessão, e nenhuma etapa de
    /// login (`retorno`, `vincular`) aceita uma conexão já conectada.
    ///
    /// Só quem confere o contrato antes de chamar é
    /// [`super::nuvem_restauracao::restaurar`]; contrato diferente vira
    /// [`Estado::Incompativel`] lá, nunca uma conexão conectada.
    pub(crate) fn restaurada(autorizacao: Autorizacao, expira_em: u64) -> Self {
        Self {
            base: String::new(),
            state: String::new(),
            desafio: String::new(),
            expira_em,
            estado: Estado::Conectada,
            consumido: true,
            autorizacao: Some(autorizacao),
        }
    }

    pub fn expira_em(&self) -> u64 {
        self.expira_em
    }

    pub fn conta(&self) -> Option<&str> {
        self.autorizacao.as_ref().map(|a| a.conta.as_str())
    }

    /// Autorização vinculada, se alguma. A sessão usa para gravar no cofre
    /// somente o que o serviço autorizou.
    pub(crate) fn autorizacao(&self) -> Option<&Autorizacao> {
        self.autorizacao.as_ref()
    }

    /// Processa a query string devolvida pelo navegador.
    ///
    /// A ordem importa: replay é recusado antes de qualquer avanço, prazo
    /// antes de consumir, e a URL não pode carregar credencial permanente.
    ///
    /// Só um pedido em [`Estado::Iniciada`] aceita retorno. Cancelado,
    /// indisponível e desconectado não voltam a andar com um callback
    /// atrasado, e expiração é irreversível: o relógio recuando (NTP, volta
    /// de suspensão) não reabre a janela.
    pub fn retorno(&mut self, consulta: &str, agora: u64) -> Result<(), ErroNuvem> {
        if self.consumido {
            return Err(ErroNuvem::Replay);
        }
        match self.estado {
            Estado::Iniciada => {}
            Estado::Expirada => return Err(ErroNuvem::Expirado),
            _ => return Err(ErroNuvem::EtapaInvalida),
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
    ///
    /// Fora de [`Estado::AguardandoConta`] é no-op (callbacks atrasados não
    /// reabrem o fluxo). Contrato diferente do nosso não vincula: a conta
    /// fica fora, o estado vira [`Estado::Incompativel`] e o erro diz as duas
    /// versões — assumir compatibilidade é o que colocaria o usuário numa
    /// sessão que o cliente não entende.
    pub fn vincular(&mut self, autorizacao: Autorizacao) -> Result<(), ErroNuvem> {
        if self.estado != Estado::AguardandoConta {
            return Ok(());
        }
        if autorizacao.contrato != CONTRATO {
            self.estado = Estado::Incompativel;
            return Err(ErroNuvem::ContratoIncompativel {
                cliente: CONTRATO,
                servico: autorizacao.contrato,
            });
        }
        self.autorizacao = Some(autorizacao);
        Ok(())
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
        self.expira_em = agora.saturating_add(VALIDADE_SEGUNDOS);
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
