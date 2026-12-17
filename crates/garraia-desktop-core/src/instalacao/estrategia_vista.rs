//! Vista da estrategia de atualizacao para a casca/UI (#2085, S02).
//!
//! O nucleo ja decide ([`crate::instalacao::estrategia`]) e ja compara formato
//! ([`crate::instalacao::troca_de_formato`]); o que faltava era o que a tela
//! desenha. Sem isso a interface mostra um botao "atualizar" sem dizer **quem
//! e o dono dos arquivos** nem se a operacao vai remover a instalacao anterior.
//!
//! # Regras que a vista carrega
//!
//! 1. **Quem possui os arquivos aparece no texto.** Instalacao nativa e
//!    atualizada pelo gerenciador (apt/rpm/MSI/NSIS); o updater do aplicativo
//!    nunca sobrescreve esses arquivos — e a vista expoe
//!    [`Vista::updater_pode_sobrescrever`] para a casca nao tentar.
//! 2. **Troca de formato e explicita.** Mudar de deb para AppImage, de Rpm para
//!    deb ou sair de uma origem desconhecida exige remover antes; a vista traz
//!    `troca_de_formato` e a acao correspondente, em vez de prometer um
//!    caminho que o executor nao tem.
//! 3. **Origem desconhecida nao vira promessa.** Sem saber o que esta
//!    instalado (ou o que se pretende instalar), a vista pede confirmacao da
//!    origem e nao anuncia sobrescrita segura.

use serde::Serialize;

use super::{
    Estrategia, Gerenciador, MudancaFormato, Origem, estrategia as decidir_estrategia,
    troca_de_formato,
};

/// Acao exibida quando a origem nao pode ser determinada.
pub const ACAO_INFORMAR_ORIGEM: &str = "informar_origem";
/// Acao exibida quando o gerenciador nativo e o dono dos arquivos.
pub const ACAO_ATUALIZAR_PELO_GERENCIADOR: &str = "atualizar_pelo_gerenciador";
/// Acao exibida quando o updater do aplicativo pode substituir os arquivos.
pub const ACAO_ATUALIZAR_PELO_UPDATER: &str = "atualizar_pelo_updater";
/// Acao exibida quando o proprio arquivo AppImage e substituido.
pub const ACAO_SUBSTITUIR_ARQUIVO: &str = "substituir_arquivo";
/// Acao exibida quando a instalacao anterior precisa sair antes da nova.
pub const ACAO_REMOVER_ANTERIOR: &str = "remover_anterior_e_instalar";

impl Gerenciador {
    /// Codigo estavel do gerenciador, em `snake_case`.
    pub fn codigo(self) -> &'static str {
        match self {
            Gerenciador::Apt => "apt",
            Gerenciador::Rpm => "rpm",
            Gerenciador::Msi => "msi",
            Gerenciador::Nsis => "nsis",
        }
    }

    /// Como a tela nomeia o dono dos arquivos.
    pub fn nome(self) -> &'static str {
        match self {
            Gerenciador::Apt => "apt",
            Gerenciador::Rpm => "rpm",
            Gerenciador::Msi => "instalador MSI",
            Gerenciador::Nsis => "instalador NSIS",
        }
    }
}

/// O que a tela desenha sobre a estrategia de atualizacao.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Vista {
    /// Codigo estavel em `snake_case`; a tela escolhe o texto por ele.
    pub codigo: &'static str,
    /// Origem encontrada na maquina (`None` = nada instalado).
    pub origem_atual: Option<Origem>,
    /// Origem que se pretende instalar.
    pub origem_nova: Origem,
    /// Gerenciador dono dos arquivos, quando existe um.
    pub gerenciador_codigo: Option<&'static str>,
    /// O updater do aplicativo pode substituir os arquivos desta instalacao?
    pub updater_pode_sobrescrever: bool,
    /// A operacao exige remover a instalacao anterior antes de instalar?
    pub troca_de_formato: bool,
    /// Acao que o usuario (ou a casca) precisa executar, quando existe uma.
    pub acao: Option<&'static str>,
    /// Texto de apoio da tela.
    pub mensagem: String,
}

/// Monta a vista a partir da origem instalada e da origem pretendida.
pub fn vista(instalada: Option<Origem>, nova: Origem) -> Vista {
    let est = decidir_estrategia(instalada);
    // Instalar algo de origem desconhecida tambem nao tem caminho seguro,
    // mesmo que a instalacao atual seja conhecida.
    let indefinida = est == Estrategia::Indefinida || nova == Origem::Desconhecida;
    let mudanca: MudancaFormato = troca_de_formato(instalada, nova);
    let troca = mudanca.exige_remocao_previa();
    // Com troca de formato a instalacao anterior sai: quem passa a possuir os
    // arquivos e a origem NOVA. Sem troca, vale a estrategia da instalacao
    // existente.
    let est = if troca && !indefinida {
        decidir_estrategia(Some(nova))
    } else {
        est
    };

    let (codigo, gerenciador_codigo, dono) = if indefinida {
        ("indefinida", None, None)
    } else {
        match est {
            Estrategia::GerenciadorNativo(g) => {
                ("gerenciador_nativo", Some(g.codigo()), Some(g.nome()))
            }
            Estrategia::UpdaterTauri => ("updater_tauri", None, None),
            Estrategia::AppImageManual => ("appimage_manual", None, None),
            Estrategia::NaoInstalado => ("instalacao_nova", None, None),
            Estrategia::Indefinida => ("indefinida", None, None),
        }
    };

    let acao = if indefinida {
        Some(ACAO_INFORMAR_ORIGEM)
    } else if troca {
        Some(ACAO_REMOVER_ANTERIOR)
    } else {
        match est {
            Estrategia::GerenciadorNativo(_) => Some(ACAO_ATUALIZAR_PELO_GERENCIADOR),
            Estrategia::UpdaterTauri => Some(ACAO_ATUALIZAR_PELO_UPDATER),
            Estrategia::AppImageManual => Some(ACAO_SUBSTITUIR_ARQUIVO),
            Estrategia::NaoInstalado | Estrategia::Indefinida => None,
        }
    };

    let mut mensagem = match codigo {
        "gerenciador_nativo" => format!(
            "Os arquivos desta instalacao pertencem ao {}, que e o dono da atualizacao; o updater do aplicativo nao os sobrescreve.",
            dono.unwrap_or("gerenciador do sistema")
        ),
        "updater_tauri" => "Esta instalacao nao e administrada por um gerenciador de pacotes, entao o updater do aplicativo pode substituir os arquivos.".to_string(),
        "appimage_manual" => "O AppImage e um arquivo unico: a atualizacao substitui esse arquivo, sem gerenciador de pacotes.".to_string(),
        "instalacao_nova" => "Nada foi encontrado instalado: esta operacao e uma instalacao nova, sem remocao previa.".to_string(),
        _ => "Nao foi possivel determinar quem possui os arquivos desta instalacao; nao ha atualizacao segura sem confirmar a origem.".to_string(),
    };
    if troca && !indefinida {
        mensagem.push_str(
            " O formato muda em relacao ao que esta instalado: a instalacao anterior sera removida antes de instalar a nova.",
        );
    }

    Vista {
        codigo,
        origem_atual: instalada,
        origem_nova: nova,
        gerenciador_codigo,
        updater_pode_sobrescrever: est.updater_tauri_pode_sobrescrever() && !indefinida,
        troca_de_formato: troca,
        acao,
        mensagem,
    }
}
