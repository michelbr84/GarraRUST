//! Vista dos diretórios do assistente (#2085, S02).
//!
//! A jornada pede que programa, dados/configuração e modelos apareçam e sejam
//! validados **separadamente**, e que a tela nunca prometa uma escolha que o
//! formato de instalação não permite. Esta vista é o contrato que a interface
//! consome: cada papel com o seu caminho, a sua fixação e a mensagem que
//! explica por que o campo existe (ou não existe).
//!
//! # Regra dos três papéis
//!
//! * **Programa** e **dados/configuração** de um pacote nativo (`deb`, `rpm`,
//!   MSI, NSIS) pertencem ao gerenciador: o upgrade do gerenciador reescreve
//!   esses arquivos, então oferecer outro caminho seria uma promessa quebrada
//!   no primeiro upgrade.
//! * **Modelos** são dados do usuário em todos os formatos — podem morar em
//!   outro disco e continuam escolhíveis mesmo na instalação nativa.
//! * **Origem desconhecida** não promete nenhum dos três: o plano já recusa a
//!   operação e a tela não pode sugerir campos que seriam descartados.
//!
//! # Somente leitura
//!
//! Nada aqui toca no disco: os diretórios entram como dados e a validação é a
//! mesma [`validar_diretorios`] que o plano usa antes do executor — se a vista
//! validasse por conta própria, a tela poderia aprovar um conjunto que o
//! executor recusa.

use crate::instalacao::plano::{Diretorios, ErroDiretorios, validar_diretorios};
use crate::instalacao::{Gerenciador, Origem};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Um dos três diretórios que o Setup administra.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Papel {
    /// Onde o binário/aplicativo é instalado.
    Programa,
    /// Configuração, credenciais, sessões e banco de dados.
    Dados,
    /// Pesos de modelos locais.
    Modelos,
}

impl Papel {
    /// Código estável para a tela e para as mensagens de erro.
    pub fn codigo(self) -> &'static str {
        match self {
            Papel::Programa => "programa",
            Papel::Dados => "dados",
            Papel::Modelos => "modelos",
        }
    }

    /// Nome em português para o texto da interface.
    pub fn nome(self) -> &'static str {
        match self {
            Papel::Programa => "diretorio do programa",
            Papel::Dados => "diretorio de dados e configuracao",
            Papel::Modelos => "diretorio dos modelos",
        }
    }
}

/// Quem decide o caminho deste papel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fixacao {
    /// Instalação não administrada: o usuário escolhe.
    Livre,
    /// Pacote nativo: o caminho é do gerenciador e não se oferece campo.
    Gerenciador(Gerenciador),
    /// Origem desconhecida: não se promete caminho nem escolha.
    Indefinida,
}

impl Fixacao {
    /// A tela pode oferecer um campo para este papel?
    pub fn escolhivel(self) -> bool {
        matches!(self, Fixacao::Livre)
    }

    /// Por que o papel está (ou não) aberto à escolha.
    pub fn mensagem(self) -> &'static str {
        match self {
            Fixacao::Livre => "diretorio escolhido por voce",
            Fixacao::Gerenciador(_) => {
                "arquivo do gerenciador nativo: o caminho e do pacote, nao uma escolha"
            }
            Fixacao::Indefinida => "origem desconhecida: nenhum diretorio sera prometido",
        }
    }
}

/// Um papel como a tela o apresenta.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PapelVista {
    /// Qual dos três diretórios.
    pub papel: Papel,
    /// Caminho atual, quando já informado.
    pub caminho: Option<PathBuf>,
    /// Quem decide este caminho.
    pub fixacao: Fixacao,
    /// Atalho de `fixacao.escolhivel()` para a interface.
    pub escolhivel: bool,
    /// Texto que explica a fixação.
    pub mensagem: &'static str,
}

/// O que a tela mostra sobre os três diretórios.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Vista {
    /// `ok`, `definir_diretorios`, `corrigir_diretorios` ou `informar_origem`.
    pub codigo: &'static str,
    /// Código do erro de validação, quando houver.
    pub motivo: Option<&'static str>,
    /// Texto do estado atual.
    pub mensagem: &'static str,
    /// Os três papéis, na ordem programa → dados → modelos.
    pub papeis: Vec<PapelVista>,
}

/// Fixação de cada papel para uma origem.
///
/// Função separada para que os testes ancorem a regra sem montar a vista
/// inteira — e para que a casca possa perguntar só "este campo é escolhível?"
/// sem carregar caminhos.
pub fn fixacao(origem: Origem) -> [Fixacao; 3] {
    match origem.gerenciador() {
        Some(gerenciador) => [
            Fixacao::Gerenciador(gerenciador),
            Fixacao::Gerenciador(gerenciador),
            Fixacao::Livre,
        ],
        None if origem == Origem::Desconhecida => [
            Fixacao::Indefinida,
            Fixacao::Indefinida,
            Fixacao::Indefinida,
        ],
        None => [Fixacao::Livre, Fixacao::Livre, Fixacao::Livre],
    }
}

/// Código estável de um erro de diretórios.
fn motivo(e: &ErroDiretorios) -> &'static str {
    match e {
        ErroDiretorios::Vazio(_) => "vazio",
        ErroDiretorios::Relativo(_) => "relativo",
        ErroDiretorios::NaoNormalizado(_) => "nao_normalizado",
        ErroDiretorios::Iguais { .. } => "iguais",
        ErroDiretorios::Sobreposto { .. } => "sobreposto",
    }
}

/// Monta a vista dos três diretórios para a origem observada.
///
/// `dirs` ausente significa que o usuário ainda não informou os caminhos: a
/// vista devolve `definir_diretorios` e mantém visível **quem** pode escolher
/// cada papel, para a tela mostrar os campos certos desde o começo.
pub fn vista(origem: Origem, dirs: Option<&Diretorios>) -> Vista {
    let fixacoes = fixacao(origem);
    let papeis_base = [Papel::Programa, Papel::Dados, Papel::Modelos];

    let caminhos: [Option<PathBuf>; 3] = match dirs {
        Some(d) => [
            Some(d.programa.clone()),
            Some(d.dados.clone()),
            Some(d.modelos.clone()),
        ],
        None => [None, None, None],
    };

    let papeis: Vec<PapelVista> = papeis_base
        .iter()
        .enumerate()
        .map(|(i, papel)| PapelVista {
            papel: *papel,
            caminho: caminhos[i].clone(),
            fixacao: fixacoes[i],
            escolhivel: fixacoes[i].escolhivel(),
            mensagem: fixacoes[i].mensagem(),
        })
        .collect();

    // Origem desconhecida não promete caminho nem escolha, mesmo que caminhos
    // tenham sido informados: o plano recusaria e a tela não deve sugerir.
    if origem == Origem::Desconhecida {
        return Vista {
            codigo: "informar_origem",
            motivo: None,
            mensagem: "informe de onde vem a instalacao antes de escolher diretorios",
            papeis,
        };
    }

    let Some(dirs) = dirs else {
        return Vista {
            codigo: "definir_diretorios",
            motivo: None,
            mensagem: "defina programa, dados e modelos em diretorios separados",
            papeis,
        };
    };

    match validar_diretorios(dirs) {
        Ok(()) => Vista {
            codigo: "ok",
            motivo: None,
            mensagem: "diretorios conferidos: programa, dados e modelos separados",
            papeis,
        },
        Err(e) => Vista {
            codigo: "corrigir_diretorios",
            motivo: Some(motivo(&e)),
            mensagem: "corrija os diretorios antes de continuar",
            papeis,
        },
    }
}
