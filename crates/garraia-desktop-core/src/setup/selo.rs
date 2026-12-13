//! Selo da instalacao e revisao da configuracao efetiva (#2092, S09).
//!
//! A prova de conversa ([`super::conversa`]) so vale para a instalacao e para a
//! configuracao que a produziram. Este modulo fornece os dois valores estaveis
//! que entram na evidencia:
//!
//! - **identidade da instalacao**: um identificador opaco, gerado uma vez e
//!   persistido em `setup-instalacao.json` ao lado das escolhas. Nao e
//!   segredo, nao e o nome do usuario e nao muda quando o programa atualiza —
//!   e o que distingue "esta instalacao" de uma copia restaurada em outro
//!   lugar.
//! - **revisao da configuracao**: SHA-256 das escolhas efetivas, em hex. Trocar
//!   modelo, canal, identidade ou diretorio muda a revisao, e a evidencia
//!   antiga deixa de descrever a configuracao atual.
//!
//! # Entropia vem de quem chama
//!
//! Como [`super::conversa`], o modulo e puro de politica: nao inventa o id —
//! recebe um candidato de quem tem fonte de entropia (a casca usa UUID v4) e
//! so aceita 32 hexadecimais minusculos. Documento ilegivel e **erro**, nunca
//! motivo para gerar identidade nova: sobrescrever apagaria o vinculo de todas
//! as evidencias anteriores sem ninguem notar.

use std::path::Path;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::escolhas::Escolhas;
use crate::instalacao::provedor_online::{Metodo as MetodoOficial, Provedor as Servico};

/// Nome do arquivo do selo no diretorio de configuracao do produto.
pub const ARQUIVO_SELO: &str = "setup-instalacao.json";

/// Versao do formato do selo.
pub const VERSAO_SELO: u32 = 1;

/// Quantidade de caracteres hexadecimais do identificador (128 bits).
pub const ID_HEX: usize = 32;

/// Identidade persistida da instalacao.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Selo {
    /// Versao do formato ([`VERSAO_SELO`]).
    pub versao: u32,
    /// Identificador opaco da instalacao.
    pub id: String,
}

/// Por que o selo nao pode ser lido, criado ou gravado.
#[derive(Debug, thiserror::Error)]
pub enum ErroSelo {
    /// O identificador candidato nao tem 32 hexadecimais minusculos.
    #[error("identidade da instalacao invalida: precisa de 32 hexadecimais minusculos")]
    IdInvalido,
    /// O documento e de outra versao do formato.
    #[error("selo da instalacao de versao {encontrada} (esperado {VERSAO_SELO})")]
    VersaoIncompativel {
        /// Versao encontrada no documento.
        encontrada: u32,
    },
    /// Falha de disco ao ler ou gravar.
    #[error("ler/gravar o selo da instalacao: {0}")]
    Disco(#[from] std::io::Error),
    /// Documento presente mas ilegivel.
    #[error("selo da instalacao ilegivel: {0}")]
    Json(#[from] serde_json::Error),
}

/// O identificador tem o formato aceito ([`ID_HEX`] hexadecimais minusculos)?
pub fn id_valido(id: &str) -> bool {
    id.len() == ID_HEX
        && id
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Le o selo de `config_dir`. `Ok(None)` quando ainda nao existe.
///
/// Documento presente com campo desconhecido, versao diferente ou JSON
/// invalido e erro — a casca mostra o problema em vez de recriar identidade.
pub fn ler(config_dir: &Path) -> Result<Option<Selo>, ErroSelo> {
    let bytes = match std::fs::read(config_dir.join(ARQUIVO_SELO)) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    let selo: Selo = serde_json::from_slice(&bytes)?;
    if selo.versao != VERSAO_SELO {
        return Err(ErroSelo::VersaoIncompativel {
            encontrada: selo.versao,
        });
    }
    if !id_valido(&selo.id) {
        return Err(ErroSelo::IdInvalido);
    }
    Ok(Some(selo))
}

/// Grava o selo de forma atomica (mesmo mecanismo das escolhas e do checkpoint).
pub fn gravar(config_dir: &Path, selo: &Selo) -> Result<(), ErroSelo> {
    if selo.versao != VERSAO_SELO {
        return Err(ErroSelo::VersaoIncompativel {
            encontrada: selo.versao,
        });
    }
    if !id_valido(&selo.id) {
        return Err(ErroSelo::IdInvalido);
    }
    let bytes = serde_json::to_vec_pretty(selo)?;
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    super::gravar_bytes_atomico(config_dir, ARQUIVO_SELO, &bytes, nanos)?;
    Ok(())
}

/// Devolve a identidade da instalacao, criando-a a partir de `candidato` na
/// primeira vez.
///
/// Instalacao existente **sempre** mantem a identidade gravada: o candidato so
/// vale quando ainda nao ha selo. Depois de gravar, o valor e relido do disco —
/// se outro processo criou o selo primeiro, a identidade que vale e a do disco.
pub fn identidade_com(config_dir: &Path, candidato: &str) -> Result<String, ErroSelo> {
    if let Some(selo) = ler(config_dir)? {
        return Ok(selo.id);
    }
    if !id_valido(candidato) {
        return Err(ErroSelo::IdInvalido);
    }
    gravar(
        config_dir,
        &Selo {
            versao: VERSAO_SELO,
            id: candidato.to_string(),
        },
    )?;
    match ler(config_dir)? {
        Some(selo) => Ok(selo.id),
        None => Err(ErroSelo::Disco(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "selo gravado nao foi encontrado na releitura",
        ))),
    }
}

/// Revisao da configuracao efetiva: SHA-256 das escolhas, em hex (32 chars).
///
/// Estavel para a mesma configuracao e diferente para qualquer campo que a
/// evidencia precisa amarrar (canal, backend/modelo, identidade, destino,
/// intencao, idioma, presenca de credencial). Trocar o idioma da interface
/// tambem muda a revisao: ele vira `agent.persona_lang`
/// ([`Escolhas::config_efetiva`]), a persona muda o prompt que respondeu, e
/// recusar cedo e mais honesto que aceitar uma prova coletada com outra
/// persona. (O idioma continua fora de [`Escolhas::divergencias`]: nao reabre
/// etapa nenhuma do Setup, so deixa de valer a prova antiga.)
///
/// # Derivada de campos explicitos, sem caminho de erro
///
/// Cada campo entra com etiqueta e prefixo de tamanho, entao dois documentos
/// diferentes nunca produzem os mesmos bytes. Os structs sao desestruturados
/// por inteiro: um campo novo em [`Escolhas`], [`Destino`] ou [`Identidade`]
/// nao compila ate alguem decidir se ele entra na revisao. Caminhos entram
/// pelos bytes do proprio `OsStr` — um destino fora de UTF-8 (valido no Unix)
/// nao pode fazer toda configuracao colapsar no hash do vazio, que era o que
/// a serializacao JSON com fallback para vazio fazia.
///
/// [`Destino`]: super::escolhas::Destino
/// [`Identidade`]: super::escolhas::Identidade
pub fn revisao_das_escolhas(escolhas: &Escolhas) -> String {
    use super::escolhas::{Backend, Canal, Destino, Identidade, Idioma};
    use crate::setup::Intencao;

    let Escolhas {
        versao,
        intencao,
        idioma,
        destino,
        backend,
        identidade,
        canal,
        credencial_provedor,
        credencial_canal,
    } = escolhas;
    let Destino {
        programa,
        dados,
        modelos,
    } = destino;
    let Identidade {
        nome,
        prompt,
        prompt_padrao,
    } = identidade;

    let mut h = Sha256::new();
    campo(&mut h, b"versao", &versao.to_be_bytes());
    let intencao: &[u8] = match intencao {
        Intencao::Instalar => b"instalar",
        Intencao::Atualizar => b"atualizar",
        Intencao::Reparar => b"reparar",
    };
    campo(&mut h, b"intencao", intencao);
    // `match` exaustivo, como Intencao/Canal: variante nova de `Idioma` nao
    // compila sem decidir a etiqueta, e duas variantes nunca colidem por
    // compartilhar o mesmo codigo BCP-47.
    let idioma: &[u8] = match idioma {
        Idioma::PtBr => b"pt-BR",
        Idioma::En => b"en",
        Idioma::Es => b"es",
        Idioma::Fr => b"fr",
    };
    campo(&mut h, b"idioma", idioma);
    campo(&mut h, b"programa", programa.as_os_str().as_encoded_bytes());
    campo(&mut h, b"dados", dados.as_os_str().as_encoded_bytes());
    campo(&mut h, b"modelos", modelos.as_os_str().as_encoded_bytes());
    let (tipo, modelo, servico, autenticacao): (&[u8], Option<&str>, &[u8], &[u8]) = match backend {
        Backend::GarraCloud => (b"garra_cloud", None, b"", b""),
        Backend::Online {
            provedor,
            autenticacao,
            modelo,
        } => {
            // Servico e metodo entram na revisao: trocar OpenAI por Claude,
            // ou chave por navegador, e outra configuracao e invalida a
            // evidencia que estava ligada a anterior (#2089/#2092).
            let servico: &[u8] = match provedor {
                Servico::ChatGpt => b"chatgpt",
                Servico::OpenAi => b"openai",
                Servico::Claude => b"claude",
                Servico::OpenRouter => b"openrouter",
            };
            let metodo: &[u8] = match autenticacao {
                MetodoOficial::NavegadorOficial => b"navegador_oficial",
                MetodoOficial::ChaveApi => b"chave_api",
            };
            (b"online", Some(modelo), servico, metodo)
        }
        Backend::Local { modelo } => (b"local", Some(modelo), b"", b""),
    };
    campo(&mut h, b"backend", tipo);
    opcional(&mut h, b"modelo", modelo);
    campo(&mut h, b"servico", servico);
    campo(&mut h, b"autenticacao", autenticacao);
    campo(&mut h, b"nome", nome.as_bytes());
    opcional(&mut h, b"prompt", prompt.as_deref());
    campo(&mut h, b"prompt_padrao", &[u8::from(*prompt_padrao)]);
    let canal: &[u8] = match canal {
        Canal::Nenhum => b"nenhum",
        Canal::Telegram => b"telegram",
        Canal::Whatsapp => b"whatsapp",
        Canal::Ambos => b"ambos",
    };
    campo(&mut h, b"canal", canal);
    campo(
        &mut h,
        b"credencial_provedor",
        &[u8::from(*credencial_provedor)],
    );
    campo(&mut h, b"credencial_canal", &[u8::from(*credencial_canal)]);

    let digest = h.finalize();
    let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    hex[..32].to_string()
}

/// Um campo da revisao: etiqueta e valor, ambos com prefixo de tamanho.
fn campo(h: &mut Sha256, etiqueta: &[u8], valor: &[u8]) {
    for parte in [etiqueta, valor] {
        h.update((parte.len() as u64).to_be_bytes());
        h.update(parte);
    }
}

/// Campo opcional: ausente e presente-vazio nunca se confundem.
fn opcional(h: &mut Sha256, etiqueta: &[u8], valor: Option<&str>) {
    match valor {
        None => campo(h, etiqueta, &[0]),
        Some(v) => {
            let mut bytes = Vec::with_capacity(v.len() + 1);
            bytes.push(1);
            bytes.extend_from_slice(v.as_bytes());
            campo(h, etiqueta, &bytes);
        }
    }
}
