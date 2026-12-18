//! Vista do plano de instalação (#2085, S02).
//!
//! A jornada exige que o assistente exiba o **plano concreto** das mudanças e o
//! espaço/download necessários **antes** de baixar qualquer coisa. Esta vista é
//! o contrato que a tela consome: ela deriva tudo do [`Plano`] já validado —
//! nunca de uma segunda conta feita na interface — e carrega o veredito de
//! espaço do próprio plano, para que a tela e o executor não discordem.
//!
//! # O que a vista prova
//!
//! * Cada passo aparece com a etapa, o custo de download, o custo de disco e as
//!   marcas de elevação e destrutividade, na ordem de execução.
//! * O pico de disco é o do plano: numa atualização ele inclui a cópia de
//!   backup dos dados, que coexiste com o original durante a troca. Recalcular
//!   sem o backup aprovaria uma atualização que estoura o disco no meio.
//! * Quando não cabe, a vista diz **quanto falta** em vez de só recusar.
//!
//! # Somente leitura
//!
//! Nada aqui toca disco, rede ou processo: o espaço disponível entra como dado.

use super::plano::{Etapa, Plano, Tamanhos};
use crate::instalacao::Origem;
use serde::{Deserialize, Serialize};

/// Um passo do plano como a tela o exibe.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PassoVisivel {
    /// Identificador estável da etapa (o mesmo nome em todos os idiomas; o
    /// texto traduzido é responsabilidade da interface).
    pub etapa: String,
    /// Este passo pede privilégio elevado.
    pub elevacao: bool,
    /// Este passo remove algo existente e exige confirmação explícita.
    pub destrutivo: bool,
    /// Bytes baixados neste passo.
    pub download_bytes: u64,
    /// Bytes gravados em disco neste passo.
    pub disco_bytes: u64,
}

/// Plano concreto pronto para a tela exibir, com o veredito de espaço.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VistaDoPlano {
    /// Passos na ordem de execução.
    pub passos: Vec<PassoVisivel>,
    /// Total a baixar.
    pub download_total: u64,
    /// Total gravado em disco durante a operação.
    pub disco_total: u64,
    /// Pico de espaço necessário, incluindo o backup numa atualização.
    pub espaco_necessario: u64,
    /// Espaço livre informado pelo host no momento da vista.
    pub espaco_disponivel: u64,
    /// A operação cabe no espaço livre informado.
    pub cabe: bool,
    /// Quanto falta quando não cabe (zero quando cabe).
    pub falta_bytes: u64,
    /// Algum passo exige elevação.
    pub requer_elevacao: bool,
    /// Algum passo remove conteúdo existente.
    pub tem_passo_destrutivo: bool,
}

/// Nome estável da etapa para a interface traduzir.
fn nome_da_etapa(etapa: Etapa) -> &'static str {
    match etapa {
        Etapa::RemoverAnterior => "remover_anterior",
        Etapa::Baixar => "baixar",
        Etapa::VerificarArtefato => "verificar_artefato",
        Etapa::InstalarPacoteNativo => "instalar_pacote_nativo",
        Etapa::SubstituirBinario => "substituir_binario",
        Etapa::CriarAtalho => "criar_atalho",
    }
}

/// Fator conservador para pacotes nativos (`.deb`, `.rpm`, MSI, NSIS).
///
/// O manifesto da release publica só o tamanho **comprimido** do asset; o
/// espaço ocupado depois de instalado não está lá. Para não aprovar uma
/// operação que estoura o disco no meio, a estimativa é para cima: um pacote
/// descomprime para algo entre duas e três vezes o arquivo.
pub const FATOR_PACOTE: u64 = 3;

/// Fator para o `.dmg`: o bundle `.app` descompactado é maior que a imagem.
pub const FATOR_DMG: u64 = 2;

/// Custos de download e disco derivados do arquivo publicado, com a marca de
/// estimativa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TamanhosDoPlano {
    /// Tamanhos prontos para [`super::plano::EntradaPlano`].
    pub tamanhos: Tamanhos,
    /// O custo instalado foi **estimado**: o manifesto só traz o comprimido.
    /// A tela precisa dizer isso, em vez de exibir a estimativa como medida.
    pub instalado_estimado: bool,
}

/// Deriva os tamanhos do plano a partir do arquivo a baixar (#2085, S02).
///
/// AppImage e binário copiado são o próprio arquivo — o custo é medido, não
/// estimado. Pacotes e `.dmg` são comprimidos: o custo instalado é estimado
/// para cima, com saturação em vez de overflow. Origem desconhecida não tem
/// plano (`planejar` recusa), então o número devolvido nunca é exibido sem
/// essa recusa antes.
pub fn tamanhos_do_plano(nova: Origem, download: u64) -> TamanhosDoPlano {
    let (fator, instalado_estimado) = match nova {
        Origem::Deb | Origem::Rpm | Origem::Msi | Origem::Nsis => (FATOR_PACOTE, true),
        Origem::Dmg => (FATOR_DMG, true),
        Origem::AppImage | Origem::InstalacaoDireta => (1, false),
        Origem::Desconhecida => (1, true),
    };
    TamanhosDoPlano {
        tamanhos: Tamanhos {
            download,
            instalado: download.saturating_mul(fator),
        },
        instalado_estimado,
    }
}

/// Tamanho dos dados do usuário que um backup precisa copiar antes da troca.
///
/// Numa atualização, o pico de disco soma os dados em uso porque a cópia de
/// backup coexiste com o original durante a troca. Medir **de menos** aqui
/// aprovaria uma atualização que estoura o disco no meio; por isso só entram
/// arquivos regulares: symlink não é copiado pelo backup e contá-lo inflaria o
/// pico com bytes que nunca serão gravados. Raiz ausente ou ilegível devolve
/// zero — numa instalação limpa não há dados a preservar —, e a soma satura em
/// vez de estourar.
pub fn dados_em_uso(raiz: &std::path::Path) -> u64 {
    fn somar(dir: &std::path::Path, total: &mut u64) {
        let Ok(entradas) = std::fs::read_dir(dir) else {
            return;
        };
        for entrada in entradas.flatten() {
            let Ok(tipo) = entrada.file_type() else {
                continue;
            };
            let caminho = entrada.path();
            if tipo.is_dir() {
                somar(&caminho, total);
            } else if tipo.is_file() {
                // Metadado do symlink, nunca do alvo: `file_type` já separa
                // link de arquivo regular, então este ramo é só regular.
                if let Ok(meta) = entrada.metadata() {
                    *total = total.saturating_add(meta.len());
                }
            }
        }
    }

    let mut total = 0u64;
    somar(raiz, &mut total);
    total
}

/// Monta a vista do plano para o espaço livre e os dados em uso informados.
///
/// `dados_em_uso` é o tamanho dos dados/configuração do usuário que uma
/// atualização copia para o backup protegido antes da troca; numa instalação
/// limpa ele não entra no pico.
pub fn vista(plano: &Plano, disponivel: u64, dados_em_uso: u64) -> VistaDoPlano {
    let necessario = plano.espaco_necessario(dados_em_uso);
    let cabe = disponivel >= necessario;
    let passos = plano
        .passos()
        .iter()
        .map(|p| PassoVisivel {
            etapa: nome_da_etapa(p.etapa).to_string(),
            elevacao: p.elevacao,
            destrutivo: p.destrutivo,
            download_bytes: p.download_bytes,
            disco_bytes: p.disco_bytes,
        })
        .collect();

    VistaDoPlano {
        passos,
        download_total: plano.download_total(),
        disco_total: plano.disco_total(),
        espaco_necessario: necessario,
        espaco_disponivel: disponivel,
        cabe,
        falta_bytes: necessario.saturating_sub(disponivel),
        requer_elevacao: plano.requer_elevacao(),
        tem_passo_destrutivo: plano.tem_passo_destrutivo(),
    }
}
