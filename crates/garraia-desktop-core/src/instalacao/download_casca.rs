//! O download como a casca precisa dele (#2085, S02).
//!
//! O transporte vive na crate `garraia-setup-transport` e já é testado sozinho,
//! contra um servidor HTTP local. Aqui fica a única camada que a casca acrescenta
//! — traduzir sucesso e falha do transporte para uma vista serializável, com
//! código estável, mensagem e ação — e é esta camada que o comando Tauri chama.
//!
//! A regra que os testes travam é a que o usuário sente: **"liberar espaço" não
//! é "tentar de novo"**. Um erro de espaço ou de permissão não melhora
//! repetindo a mesma chamada, e oferecer "tentar de novo" nesses casos só gasta
//! a paciência de quem está instalando.

use std::sync::atomic::AtomicBool;

pub use garraia_setup_transport::Pedido;
use garraia_setup_transport::{Baixado, ErroTransporte};
use serde::Serialize;

/// Ação oferecida na tela para recusas que o usuário resolve sozinho.
pub const ACAO_LIBERAR_ESPACO: &str = "liberar_espaco";
pub const ACAO_ESCOLHER_PASTA: &str = "escolher_outra_pasta";
pub const ACAO_TENTAR_DE_NOVO: &str = "tentar_de_novo";

/// Download concluído e verificado, no formato que a tela desenha.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VistaDownload {
    pub codigo: &'static str,
    pub bytes: u64,
    pub total: u64,
    /// Continuou de um parcial em vez de recomeçar.
    pub retomou: bool,
    /// Checksum conferido antes de renomear.
    pub verificado: bool,
}

/// Falha do download, com o que a tela mostra e o que ela oferece.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ErroDownloadVista {
    pub codigo: &'static str,
    pub mensagem: String,
    pub acao: Option<&'static str>,
    /// Bytes já no parcial: cancelar ou falhar não joga o trabalho fora.
    pub bytes: u64,
    pub total: u64,
}

/// Progresso enviado à janela enquanto o download corre.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ProgressoDownload {
    pub baixados: u64,
    pub total: u64,
}

impl ErroDownloadVista {
    /// Falha que não vem do transporte (ex.: a tarefa de download morreu no
    /// runtime). Tem o mesmo formato para a tela não precisar de outro caso.
    pub fn interna(mensagem: impl Into<String>) -> Self {
        Self {
            codigo: "download_interrompido",
            mensagem: mensagem.into(),
            acao: Some(ACAO_TENTAR_DE_NOVO),
            bytes: 0,
            total: 0,
        }
    }
}

impl From<Baixado> for VistaDownload {
    fn from(b: Baixado) -> Self {
        Self {
            codigo: "baixado",
            bytes: b.bytes,
            total: b.bytes,
            retomou: b.retomou,
            verificado: b.verificado,
        }
    }
}

impl ErroDownloadVista {
    /// Converte a falha do transporte, preservando o progresso que ficou no
    /// disco. `total` vem do pedido porque o erro não o carrega.
    pub fn de(erro: &ErroTransporte, total: u64) -> Self {
        let (codigo, acao) = match erro {
            ErroTransporte::TotalInvalido => ("total_invalido", None),
            ErroTransporte::UrlInvalida(_) => ("url_invalida", None),
            ErroTransporte::EsquemaInseguro(_) => ("esquema_inseguro", None),
            ErroTransporte::RedirectRecusado(_) => ("redirect_recusado", None),
            // O DNS entregou endereço que nunca é alvo legítimo (achado 3 do
            // #2191): repetir a mesma URL só repete a recusa.
            ErroTransporte::AlvoInterno(_) => ("alvo_interno", None),
            ErroTransporte::SemEspaco { .. } => ("sem_espaco", Some(ACAO_LIBERAR_ESPACO)),
            ErroTransporte::Permissao(_) => ("sem_permissao", Some(ACAO_ESCOLHER_PASTA)),
            ErroTransporte::ChecksumInvalido { .. } => {
                ("checksum_invalido", Some(ACAO_TENTAR_DE_NOVO))
            }
            ErroTransporte::FaixaInvalida { .. } => ("faixa_invalida", Some(ACAO_TENTAR_DE_NOVO)),
            ErroTransporte::Cancelado => ("cancelado", None),
            // Rede, HTTP de erro, corpo curto e excesso são transitórios do
            // ponto de vista de quem instala: o parcial sobrevive e retomar
            // costuma resolver.
            ErroTransporte::Rede(_)
            | ErroTransporte::HttpStatus(_)
            | ErroTransporte::Curto { .. }
            | ErroTransporte::Excedeu { .. }
            | ErroTransporte::Io(_) => ("transporte", Some(ACAO_TENTAR_DE_NOVO)),
        };
        Self {
            codigo,
            mensagem: erro.to_string(),
            acao,
            bytes: progresso_no_disco(erro),
            total,
        }
    }
}

/// Quanto já se sabe que chegou, por variante. Não se lê o disco aqui: o erro
/// já carrega o número quando ele existe.
fn progresso_no_disco(erro: &ErroTransporte) -> u64 {
    match erro {
        ErroTransporte::Curto { recebido, .. } | ErroTransporte::Excedeu { recebido, .. } => {
            *recebido
        }
        // O parcial não foi tocado: `esperado` é o byte em que a faixa deveria
        // ter começado, ou seja, o que já está no disco.
        ErroTransporte::FaixaInvalida { esperado, .. } => *esperado,
        _ => 0,
    }
}

/// Baixa, retoma ou recusa — e devolve a vista da tela.
///
/// `ao_progredir` recebe `(baixados, total)` a cada bloco; a casca repassa isso
/// como evento para a janela. O callback não é chamado depois de um erro.
pub fn baixar(
    pedido: &Pedido,
    cancelado: &AtomicBool,
    ao_progredir: impl FnMut(u64, u64),
) -> Result<VistaDownload, ErroDownloadVista> {
    garraia_setup_transport::baixar_observando(pedido, cancelado, ao_progredir).map_or_else(
        |erro| Err(ErroDownloadVista::de(&erro, pedido.total)),
        |baixado| Ok(baixado.into()),
    )
}

/// Mesmo download, para a URL que chega pela tela: só asset da release
/// oficial (revisão de segurança do #2191). A tela não escolhe de que host os
/// bytes vêm; URL fora da release é recusada antes do socket.
pub fn baixar_da_release(
    pedido: &Pedido,
    cancelado: &AtomicBool,
    ao_progredir: impl FnMut(u64, u64),
) -> Result<VistaDownload, ErroDownloadVista> {
    if !super::artefato::url_de_release_oficial(&pedido.url) {
        return Err(ErroDownloadVista::de(
            &ErroTransporte::UrlInvalida(format!(
                "{} nao e um asset da release oficial",
                pedido.url
            )),
            pedido.total,
        ));
    }
    baixar(pedido, cancelado, ao_progredir)
}
