//! Fluxo do login Garra Cloud: junta o servidor de retorno em loopback, o
//! desafio PKCE e a máquina de estados do contrato numa única peça testável.
//!
//! A casca (Tauri) só faz o que exige sistema operacional: gerar
//! `state`/`verifier` com o RNG dela, abrir o navegador e emprestar o relógio.
//! Toda a ordem — porta antes da URL, retorno antes de consumir, erro em vez de
//! conexão parcial — mora aqui e roda nos gates normais.

use std::time::Duration;

use zeroize::Zeroizing;

use super::callback::{ErroCallback, ServidorCallback};
use super::nuvem::{Conexao, ErroNuvem};
use super::oauth::{ErroOauth, desafio_s256, validar_verifier};

/// Falhas ao preparar ou concluir o fluxo. Cada variante diz qual peça falhou,
/// para a tela escolher a mensagem sem inspecionar texto.
#[derive(Debug, thiserror::Error)]
pub enum ErroFluxo {
    #[error("verifier do PKCE recusado: {0}")]
    Verifier(#[source] ErroOauth),
    #[error("desafio PKCE nao pode ser derivado: {0}")]
    Desafio(#[source] ErroOauth),
    #[error("porta local de retorno indisponivel: {0}")]
    Porta(#[source] ErroCallback),
    #[error(transparent)]
    Contrato(#[from] ErroNuvem),
    #[error("o navegador nao voltou para o aplicativo: {0}")]
    SemRetorno(#[source] ErroCallback),
    #[error("o navegador do sistema nao pode ser aberto: {0}")]
    Navegador(#[source] std::io::Error),
}

/// Pedido de autorização pronto para ir ao navegador.
pub struct Fluxo {
    servidor: ServidorCallback,
    conexao: Conexao,
    url: String,
    /// Segredo do PKCE até a troca do código: zerado ao soltar o `Fluxo`,
    /// como a chave do provedor em `oauth`/`provedor_requisicao` (#2267).
    verifier: Zeroizing<String>,
}

impl std::fmt::Debug for Fluxo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // `state`, desafio e verifier correlacionam o pedido: fora do Debug.
        f.debug_struct("Fluxo")
            .field("porta", &self.porta())
            .field("estado", &self.conexao.estado())
            .finish()
    }
}

/// Abre a porta, valida o material do PKCE e monta a URL de autorização com o
/// retorno loopback da própria porta. A porta é aberta antes da URL para o
/// serviço nunca apontar para uma porta que ninguém escuta.
pub fn preparar(base: &str, state: &str, verifier: &str, agora: u64) -> Result<Fluxo, ErroFluxo> {
    validar_verifier(verifier).map_err(ErroFluxo::Verifier)?;
    let desafio = desafio_s256(verifier).map_err(ErroFluxo::Desafio)?;

    let servidor = ServidorCallback::abrir().map_err(ErroFluxo::Porta)?;
    let conexao = Conexao::iniciar(base, state, &desafio, agora)?;
    let url = conexao
        .url_autorizacao_com_retorno(&servidor.url_retorno())
        .ok_or(ErroNuvem::UrlInsegura)?;

    Ok(Fluxo {
        servidor,
        conexao,
        url,
        verifier: Zeroizing::new(verifier.to_owned()),
    })
}

impl Fluxo {
    /// Porta efêmera em loopback onde o navegador vai retornar.
    pub fn porta(&self) -> u16 {
        self.servidor.porta()
    }

    /// URL que a casca abre no navegador do sistema.
    pub fn url(&self) -> &str {
        &self.url
    }

    /// Verifier do PKCE: só a troca de código pela casca o consome.
    pub fn verifier(&self) -> &str {
        self.verifier.as_str()
    }

    /// URL de autorização apontando para outro retorno. `None` quando o
    /// destino não é loopback `http` — abrir navegador com retorno externo é
    /// como o código vaza para terceiros.
    pub fn url_com_retorno(&self, retorno: &str) -> Option<String> {
        self.conexao.url_autorizacao_com_retorno(retorno)
    }

    /// Espera o navegador com o prazo padrão e processa o retorno.
    pub fn aguardar_e_concluir(self, agora: u64) -> Result<Conexao, ErroFluxo> {
        let consulta = self.servidor.aguardar().map_err(ErroFluxo::SemRetorno)?;
        self.concluir(&consulta, agora)
    }

    /// Idem, com prazo explícito — a casca usa isto para responder ao botão
    /// "cancelar" sem esperar o prazo longo.
    pub fn aguardar_com_prazo(self, prazo: Duration) -> Result<Conexao, ErroFluxo> {
        let consulta = self
            .servidor
            .aguardar_ate(prazo)
            .map_err(ErroFluxo::SemRetorno)?;
        self.concluir(&consulta, agora_unix())
    }

    fn concluir(mut self, consulta: &str, agora: u64) -> Result<Conexao, ErroFluxo> {
        self.conexao.retorno(consulta, agora)?;
        Ok(self.conexao)
    }
}

fn agora_unix() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}
