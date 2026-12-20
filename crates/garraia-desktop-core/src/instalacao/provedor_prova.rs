//! Execução da prova do modelo escolhido (#2089, S06).
//!
//! Encadeia os dois módulos anteriores sem reimplementar nenhuma regra: monta a
//! chamada em [`requisicao_de_teste`], entrega ao transporte (HTTP da casca) e
//! classifica a resposta pelo envelope do provedor efetivo. As decisões
//! continuam onde já estavam; aqui só vive a ordem e o que **não** pode ser
//! pulado.
//!
//! Regras travadas por teste:
//!
//! * recusa de contrato acontece antes de qualquer requisição (nada é gasto);
//! * falha de rede, credencial inválida, modelo sem acesso, cota, fallback
//!   oculto, resposta vazia ou truncada **não** marcam etapa nenhuma;
//! * só a resposta completa do modelo escolhido fecha credencial, acesso e
//!   inferência na [`Validacao`] — nunca um `200` de health nem o primeiro
//!   token;
//! * a chave viaja no cabeçalho, nunca no corpo.

use super::provedor_online::{Escolha, Etapa, FalhaProvedor, RespostaProvedor, Validacao};
use super::provedor_online::{Provedor, verificar_resposta};
use super::provedor_requisicao::{
    ErroRequisicao, Requisicao, requisicao_de_teste, verificar_resposta_anthropic,
};

/// Status e corpo crus devolvidos pelo transporte, já sem segredo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RespostaBruta {
    pub status: u16,
    pub corpo: String,
}

/// HTTP de verdade é da casca (Tauri/sidecar). O core só pede o envio, o que
/// deixa todos os caminhos testáveis sem rede e sem gastar chamada de provedor.
pub trait TransporteHttp {
    fn enviar(&self, requisicao: &Requisicao) -> Result<RespostaBruta, String>;
}

/// Por que a prova não validou.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ErroProva {
    /// Recusa de contrato — nenhuma requisição foi enviada.
    #[error(transparent)]
    Requisicao(#[from] ErroRequisicao),
    /// O transporte não completou (DNS, TLS, timeout, conexão recusada).
    #[error("falha de rede: {0}")]
    Rede(String),
    /// A resposta chegou e não prova o modelo escolhido.
    #[error(transparent)]
    Falha(#[from] FalhaProvedor),
    /// A resposta passou na verificação mas não fechou as três etapas do
    /// provedor/modelo escolhidos.
    #[error("resposta nao fechou credencial, acesso e inferencia do modelo escolhido")]
    EtapasIncompletas,
}

/// Tamanho minimo para a credencial ser redigida por comparacao exata.
///
/// Abaixo disso nao e credencial real (nada em nenhum provedor tem 1-3
/// caracteres) e a substituicao destruiria o texto: uma chave `a` trocaria
/// todo `a` da mensagem por `[REDACTED]`.
const MIN_CHAVE_REDIGIVEL: usize = 4;

/// Troca a credencial por `[REDACTED]` no texto que sai do core.
///
/// O `TransporteHttp` e da casca: o cliente HTTP monta o `String` de erro, e
/// um diagnostico de cliente pode ecoar a URL com a credencial. O padrao
/// canonico do repo (`garraia_security::redact_secrets`) reconhece formatos
/// conhecidos; credencial sem formato (`chv-...`, base64 de provedor novo)
/// escaparia dele. Aqui a comparacao e com o valor que o core tem em maos, o
/// que cobre qualquer formato, **e** com a forma percent-encoded do mesmo
/// valor — um cliente que monta a URL de diagnostico codifica espaco, `+`,
/// `/` e afins antes de ecoar o endereco. Variacao truncada pelo transporte
/// continua fora do alcance (nao ha como reconhecer um prefixo sem redigir
/// texto legitimo).
pub(crate) fn redigir_credencial(mensagem: &str, chave: &str) -> String {
    if chave.len() < MIN_CHAVE_REDIGIVEL {
        return mensagem.to_owned();
    }
    let mut texto = mensagem.replace(chave, REDIGIDO);
    if let Some(maiuscula) = percent_encoded(chave, HexCaixa::Maiuscula) {
        // Codificadores reais divergem na caixa do par hexadecimal (`%2B` x
        // `%2b`) sem mexer na caixa das letras da chave; a forma toda em
        // minusculas cobre o transporte que ainda normaliza a URL inteira.
        let hex_minusculo = percent_encoded(chave, HexCaixa::Minuscula);
        let tudo_minusculo = maiuscula.to_ascii_lowercase();
        texto = texto.replace(&maiuscula, REDIGIDO);
        if let Some(forma) = hex_minusculo {
            texto = texto.replace(&forma, REDIGIDO);
        }
        texto = texto.replace(&tudo_minusculo, REDIGIDO);
    }
    texto
}

/// Texto que substitui a credencial.
const REDIGIDO: &str = "[REDACTED]";

/// Caixa do par hexadecimal do escape `%XX`.
#[derive(Clone, Copy)]
enum HexCaixa {
    Maiuscula,
    Minuscula,
}

/// Forma percent-encoded da chave como componente de query (RFC 3986):
/// caracteres nao reservados ficam como estao, o resto vira `%XX` na caixa
/// pedida.
///
/// Devolve `None` quando a chave nao tem nenhum byte a escapar — codificar
/// daria o mesmo texto e a segunda passada nao teria o que redigir.
fn percent_encoded(chave: &str, caixa: HexCaixa) -> Option<String> {
    let mut codificada = String::with_capacity(chave.len());
    let mut mudou = false;
    for byte in chave.bytes() {
        let nao_reservado =
            byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~');
        if nao_reservado {
            codificada.push(byte as char);
        } else {
            mudou = true;
            match caixa {
                HexCaixa::Maiuscula => codificada.push_str(&format!("%{byte:02X}")),
                HexCaixa::Minuscula => codificada.push_str(&format!("%{byte:02x}")),
            }
        }
    }
    mudou.then_some(codificada)
}

/// Executa a prova completa do modelo escolhido e, **só no sucesso**, avança a
/// validação. Em qualquer falha a validação fica como estava: um passo que não
/// provou nada não pode ser confundido com um passo provado.
pub fn executar_prova<T: TransporteHttp>(
    escolha: &Escolha,
    chave: &str,
    transporte: &T,
    validacao: &mut Validacao,
) -> Result<RespostaProvedor, ErroProva> {
    let requisicao = requisicao_de_teste(escolha, chave)?;
    let bruta = transporte
        .enviar(&requisicao)
        .map_err(|erro| ErroProva::Rede(redigir_credencial(&erro, chave)))?;

    let resposta = match escolha.provedor {
        // O envelope da Anthropic não tem `choices`/`finish_reason`.
        Provedor::Claude => verificar_resposta_anthropic(
            escolha,
            escolha.modelo.as_str(),
            bruta.status,
            &bruta.corpo,
        )?,
        // ChatGPT nunca chega aqui: `requisicao_de_teste` recusa acima.
        Provedor::OpenAi | Provedor::OpenRouter => verificar_resposta(
            escolha,
            escolha.provedor,
            escolha.modelo.as_str(),
            bruta.status,
            &bruta.corpo,
        )?,
        Provedor::ChatGpt => {
            return Err(ErroProva::Requisicao(ErroRequisicao::ExigeLoginNoNavegador));
        }
    };

    // As três etapas na ordem que a issue exige; `Validacao` recusa qualquer
    // marcação fora do provedor/modelo escolhidos.
    // Marca numa cópia e só publica se as três fecharam: resposta aceita que
    // não conclui a validação é erro explícito, nunca sucesso silencioso.
    let mut proxima = validacao.clone();
    proxima.registrar_credencial(resposta.provedor);
    proxima.registrar_acesso(resposta.provedor, &resposta.modelo);
    proxima.registrar_inferencia(resposta.provedor, &resposta.modelo);
    if !proxima.pode_concluir() {
        return Err(ErroProva::EtapasIncompletas);
    }
    *validacao = proxima;

    Ok(resposta)
}

/// Relatório da prova para a interface (e para o checkpoint).
///
/// Separa **o que foi provado** do que apenas foi tentado: os três passos são
/// booleanos próprios, o conteúdo só existe quando a resposta completa do
/// modelo escolhido chegou e o motivo só existe quando não provou. Nunca
/// carrega a chave — o construtor não recebe nem guarda credencial.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct RelatorioProva {
    /// As três etapas fecharam para o provedor/modelo escolhidos.
    pub proved: bool,
    /// A credencial respondeu (autenticação).
    pub credencial: bool,
    /// O modelo escolhido está acessível à credencial.
    pub acesso: bool,
    /// A inferência terminou completa, sem stream interrompido nem fallback.
    pub inferencia: bool,
    /// Resposta completa do modelo escolhido; `None` quando não provou.
    pub conteudo: Option<String>,
    /// Por que não provou; `None` no sucesso.
    pub motivo: Option<String>,
}

/// Executa a prova e devolve o relatório que a casca entrega à interface.
///
/// Não decide nada por conta própria: o avanço das etapas continua em
/// [`executar_prova`]. Na falha, o relatório descreve a [`Validacao`] como ela
/// ficou — e ela não avança em caminho de erro por construção.
pub fn prova_e_relatorio<T: TransporteHttp>(
    escolha: &Escolha,
    chave: &str,
    transporte: &T,
) -> RelatorioProva {
    let mut validacao = Validacao::para(escolha.clone());
    let resultado = executar_prova(escolha, chave, transporte, &mut validacao);
    let etapa = validacao.etapa();

    RelatorioProva {
        proved: validacao.pode_concluir(),
        credencial: matches!(etapa, Etapa::Credencial | Etapa::Acesso | Etapa::Inferencia),
        acesso: matches!(etapa, Etapa::Acesso | Etapa::Inferencia),
        inferencia: matches!(etapa, Etapa::Inferencia),
        conteudo: resultado.as_ref().ok().map(|r| r.conteudo.clone()),
        motivo: resultado.as_ref().err().map(ToString::to_string),
    }
}
