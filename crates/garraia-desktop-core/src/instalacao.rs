//! Pré-voo de instalação e atualização do Garra Setup (#2085, S02).
//!
//! Este módulo responde às perguntas que a jornada de instalação precisa
//! fazer **antes** de tocar em qualquer arquivo:
//!
//! 1. O que já está instalado, e quem é o dono dos arquivos?
//! 2. Qual estratégia de atualização vale para essa origem?
//! 3. Trocar de formato (deb → AppImage, por exemplo) é seguro sem remover
//!    a instalação anterior?
//! 4. O sistema comporta a operação agora (espaço, arquitetura, processo em
//!    execução, portas)?
//!
//! # Por que aqui, e não na CLI ou na casca
//!
//! A decisão "quem pode sobrescrever este binário" é a que evita corromper
//! uma instalação administrada pelo gerenciador de pacotes. Ela precisa de
//! teste nos três sistemas operacionais, e o CI só roda os testes de crate
//! fora do Tauri — então a lógica mora no núcleo e a casca só a consulta.
//!
//! # Somente leitura
//!
//! Nada aqui executa processo, lê arquivo ou pergunta ao gerenciador de
//! pacotes. As observações do sistema entram como dados ([`Dicas`], listas de
//! portas, contagens de bytes); quem observa é a casca, que já tem permissão
//! para isso. Isso mantém a classificação testável em qualquer host e impede
//! que um diagnóstico execute um binário para descobrir quem ele é.

use crate::locate::Platform;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// De onde veio a instalação encontrada.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Origem {
    /// Pacote `.deb`, arquivos sob o dpkg.
    Deb,
    /// Pacote `.rpm`, arquivos sob o rpm.
    Rpm,
    /// AppImage: arquivo único, sem gerenciador.
    AppImage,
    /// Bundle `.app` instalado a partir do `.dmg`.
    Dmg,
    /// Instalador MSI do Windows (por máquina, registrado no sistema).
    Msi,
    /// Instalador NSIS do Windows (por usuário).
    Nsis,
    /// Binário colocado no lugar sem gerenciador (build local, `cp`).
    InstalacaoDireta,
    /// Evidência contraditória ou plataforma sem empacotamento conhecido.
    Desconhecida,
}

impl Origem {
    /// Descrição curta para a interface.
    pub fn describe(self) -> &'static str {
        match self {
            Origem::Deb => "pacote .deb",
            Origem::Rpm => "pacote .rpm",
            Origem::AppImage => "AppImage",
            Origem::Dmg => "aplicativo instalado pelo .dmg",
            Origem::Msi => "instalador MSI",
            Origem::Nsis => "instalador NSIS",
            Origem::InstalacaoDireta => "instalacao direta (sem gerenciador)",
            Origem::Desconhecida => "origem desconhecida",
        }
    }

    /// A origem é administrada por um gerenciador de pacotes?
    pub fn eh_nativa(self) -> bool {
        self.gerenciador().is_some()
    }

    /// O gerenciador que possui os arquivos, quando existe.
    pub fn gerenciador(self) -> Option<Gerenciador> {
        match self {
            Origem::Deb => Some(Gerenciador::Apt),
            Origem::Rpm => Some(Gerenciador::Rpm),
            Origem::Msi => Some(Gerenciador::Msi),
            Origem::Nsis => Some(Gerenciador::Nsis),
            Origem::AppImage | Origem::Dmg | Origem::InstalacaoDireta | Origem::Desconhecida => {
                None
            }
        }
    }
}

/// Gerenciador de pacotes que possui os arquivos da instalação.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Gerenciador {
    Apt,
    Rpm,
    Msi,
    Nsis,
}

/// Observações do sistema que a classificação precisa.
///
/// São **respostas**, não perguntas: quem preenche é a casca (que pode rodar
/// `dpkg -S`, consultar o registro do Windows ou ler `$APPIMAGE`). O padrão é
/// "nada observado", que classifica como instalação direta ou desconhecida —
/// nunca como nativa.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Dicas {
    /// O dpkg reivindica o caminho do executável.
    pub dpkg_dono: bool,
    /// O rpm reivindica o caminho do executável.
    pub rpm_dono: bool,
    /// O MSI está registrado no sistema para este produto.
    pub msi_registrado: bool,
    /// Caminho exportado em `$APPIMAGE` pelo runtime do AppImage.
    pub appimage_env: Option<std::path::PathBuf>,
    /// O executável está dentro de um `*.app` do macOS.
    pub dentro_de_app_macos: bool,
}

/// Classifica a origem a partir da plataforma, do caminho e das observações.
///
/// A ordem das evidências é deliberada: o que o gerenciador de pacotes diz
/// vence heurística de caminho, e duas reivindicações contraditórias viram
/// [`Origem::Desconhecida`] em vez de uma escolha arbitrária.
pub fn classificar(platform: Platform, caminho: &Path, dicas: &Dicas) -> Origem {
    // Duas reivindicações de pacote para o mesmo arquivo não podem ser
    // verdadeiras ao mesmo tempo; escolher uma seria inventar.
    if dicas.dpkg_dono && dicas.rpm_dono {
        return Origem::Desconhecida;
    }

    match platform {
        Platform::Linux => {
            // O runtime do AppImage exporta o caminho do próprio arquivo.
            if dicas.appimage_env.is_some() {
                return Origem::AppImage;
            }
            if dicas.dpkg_dono {
                return Origem::Deb;
            }
            if dicas.rpm_dono {
                return Origem::Rpm;
            }
            // Um executável em /usr/bin que nenhum gerenciador reivindica foi
            // copiado para lá à mão (build local, `install.sh`).
            let _ = caminho;
            Origem::InstalacaoDireta
        }
        Platform::MacOs => {
            if dicas.dentro_de_app_macos {
                Origem::Dmg
            } else {
                Origem::InstalacaoDireta
            }
        }
        Platform::Windows => {
            if dicas.msi_registrado {
                Origem::Msi
            } else {
                Origem::Nsis
            }
        }
        Platform::Other => Origem::Desconhecida,
    }
}

/// Como a instalação existente deve ser atualizada.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Estrategia {
    /// O gerenciador nativo é o dono: atualiza por ele, nunca pelo updater.
    GerenciadorNativo(Gerenciador),
    /// Instalação não administrada: o updater Tauri pode substituir.
    UpdaterTauri,
    /// AppImage: o próprio arquivo é substituído, sem gerenciador.
    AppImageManual,
    /// Nada instalado: é uma instalação nova.
    NaoInstalado,
    /// Origem desconhecida: não se promete sobrescrita segura.
    Indefinida,
}

impl Estrategia {
    /// O updater Tauri pode substituir os arquivos desta instalação?
    pub fn updater_tauri_pode_sobrescrever(self) -> bool {
        matches!(self, Estrategia::UpdaterTauri)
    }
}

/// Estratégia para a origem detectada (`None` = nada instalado).
pub fn estrategia(instalada: Option<Origem>) -> Estrategia {
    match instalada {
        None => Estrategia::NaoInstalado,
        Some(origem) => match origem.gerenciador() {
            Some(gerenciador) => Estrategia::GerenciadorNativo(gerenciador),
            None => match origem {
                Origem::AppImage => Estrategia::AppImageManual,
                Origem::Dmg | Origem::InstalacaoDireta => Estrategia::UpdaterTauri,
                Origem::Desconhecida => Estrategia::Indefinida,
                // Já coberto por `gerenciador()`; o braço existe para o
                // compilador exigir revisão se uma variante nova aparecer.
                Origem::Deb | Origem::Rpm | Origem::Msi | Origem::Nsis => Estrategia::Indefinida,
            },
        },
    }
}

/// Veredito sobre mudar de formato de instalação.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MudancaFormato {
    /// Remover a instalação anterior é pré-requisito.
    pub remocao_previa: bool,
}

impl MudancaFormato {
    /// A operação exige remover a instalação anterior antes de instalar.
    pub fn exige_remocao_previa(self) -> bool {
        self.remocao_previa
    }
}

/// Compara a origem instalada com a origem que se pretende instalar.
pub fn troca_de_formato(atual: Option<Origem>, nova: Origem) -> MudancaFormato {
    let remocao_previa = match atual {
        // Instalação nova: nada a remover.
        None => false,
        // Sem saber o que está instalado, não se promete caminho livre.
        Some(Origem::Desconhecida) => true,
        // Instalar algo de origem desconhecida por cima também não é seguro.
        Some(_) if nova == Origem::Desconhecida => true,
        Some(atual) => atual != nova,
    };
    MudancaFormato { remocao_previa }
}

/// Resultado da comparação de arquiteturas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Compatibilidade {
    /// Mesmo nome.
    Exata,
    /// Nomes diferentes para a mesma arquitetura (amd64/x86_64).
    Alias,
    /// Arquiteturas diferentes.
    Incompativel,
}

/// Compara a arquitetura do pacote com a do host.
pub fn arquitetura_compativel(alvo: &str, host: &str) -> Compatibilidade {
    let norm = |s: &str| s.trim().to_ascii_lowercase();
    let (alvo, host) = (norm(alvo), norm(host));
    if alvo == host {
        return Compatibilidade::Exata;
    }
    if grupo_arquitetura(&alvo) == Some(grupo_arquitetura(&host).unwrap_or("")) {
        return Compatibilidade::Alias;
    }
    Compatibilidade::Incompativel
}

/// Grupo de nomes que designam a mesma arquitetura de 64 bits.
///
/// Só 64 bits: `x86`/`i686` são alvos de 32 bits e não entram no grupo de
/// `x86_64` — tratá-los como alias é o erro que faz o instalador oferecer um
/// pacote que não executa.
fn grupo_arquitetura(arch: &str) -> Option<&'static str> {
    match arch {
        "x86_64" | "amd64" | "x64" => Some("x86_64"),
        "aarch64" | "arm64" => Some("aarch64"),
        _ => None,
    }
}

/// Peso de uma verificação de pré-voo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Classe {
    /// Impede a operação.
    Obrigatorio,
    /// Só informa; a operação pode seguir.
    Opcional,
}

/// Resultado de uma verificação.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Situacao {
    Ok,
    Alerta(String),
    Falha(String),
}

/// Uma verificação do pré-voo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verificacao {
    pub nome: &'static str,
    pub classe: Classe,
    pub situacao: Situacao,
}

impl Verificacao {
    /// Esta verificação impede a operação?
    pub fn bloqueia(&self) -> bool {
        self.classe == Classe::Obrigatorio && matches!(self.situacao, Situacao::Falha(_))
    }
}

/// Espaço em disco: o necessário cabe no disponível?
pub fn verificar_espaco(necessario: u64, disponivel: u64) -> Verificacao {
    // Limite inclusivo: disponível igual ao necessário cabe.
    let situacao = if disponivel >= necessario {
        Situacao::Ok
    } else {
        Situacao::Falha(format!(
            "espaco insuficiente: precisa de {necessario} bytes, ha {disponivel}"
        ))
    };
    Verificacao {
        nome: "espaco_em_disco",
        classe: Classe::Obrigatorio,
        situacao,
    }
}

/// Arquitetura do pacote contra a do host.
pub fn verificar_arquitetura(alvo: &str, host: &str) -> Verificacao {
    let situacao = match arquitetura_compativel(alvo, host) {
        Compatibilidade::Exata => Situacao::Ok,
        Compatibilidade::Alias => Situacao::Alerta(format!(
            "arquitetura '{alvo}' corresponde a '{host}' (nome alternativo)"
        )),
        Compatibilidade::Incompativel => {
            Situacao::Falha(format!("pacote '{alvo}' nao executa neste host '{host}'"))
        }
    };
    Verificacao {
        nome: "arquitetura",
        classe: Classe::Obrigatorio,
        situacao,
    }
}

/// Portas que a instalação usaria contra as que já estão ocupadas.
pub fn verificar_portas(portas: &[u16], ocupadas: &[u16]) -> Verificacao {
    let em_conflito: Vec<String> = portas
        .iter()
        .filter(|p| ocupadas.contains(p))
        .map(u16::to_string)
        .collect();
    let situacao = if em_conflito.is_empty() {
        Situacao::Ok
    } else {
        Situacao::Alerta(format!("porta(s) ja em uso: {}", em_conflito.join(", ")))
    };
    Verificacao {
        nome: "portas",
        classe: Classe::Opcional,
        situacao,
    }
}

/// O aplicativo está rodando e o binário não pode ser substituído?
pub fn verificar_processo(ativo: bool) -> Verificacao {
    let situacao = if ativo {
        Situacao::Falha("feche o Garra em execucao antes de substituir o binario".into())
    } else {
        Situacao::Ok
    };
    Verificacao {
        nome: "processo_em_execucao",
        classe: Classe::Obrigatorio,
        situacao,
    }
}

/// A instalação pode escrever no destino?
///
/// O plano pede elevação apenas no passo que instala; aqui só se diz se a
/// escrita já está disponível ou se vai precisar dela. Sem escrita e sem
/// elevação possível, a operação não tem caminho — é bloqueio. Com elevação
/// possível, é alerta: a operação segue e o pedido acontece no passo certo.
pub fn verificar_permissao(escrevivel: bool, elevacao_possivel: bool) -> Verificacao {
    let situacao = if escrevivel {
        Situacao::Ok
    } else if elevacao_possivel {
        Situacao::Alerta("destino exige elevacao no passo de instalacao".into())
    } else {
        Situacao::Falha("sem permissao de escrita no destino e sem elevacao disponivel".into())
    };
    Verificacao {
        nome: "permissao_de_escrita",
        classe: Classe::Obrigatorio,
        situacao,
    }
}

/// A origem oficial dos artefatos responde a partir deste host?
///
/// Opcional: um artefato já baixado ou servido pela rede local dispensa a
/// origem pública, e o download do plano reprova sozinho se faltar byte. Não
/// bloqueia, mas a tela precisa saber antes de prometer download direto.
pub fn verificar_rede(origem_alcancavel: bool) -> Verificacao {
    let situacao = if origem_alcancavel {
        Situacao::Ok
    } else {
        Situacao::Alerta("origem oficial inacessivel: download direto indisponivel".into())
    };
    Verificacao {
        nome: "rede",
        classe: Classe::Opcional,
        situacao,
    }
}

/// Fatos de uma observação do host, coletados antes de tocar em qualquer
/// arquivo.
///
/// São **respaldos de uma leitura**, não perguntas: quem preenche é a casca
/// (que pode rodar `statvfs`, consultar portas e processos). A rodada inteira
/// atravessa [`PreVoo::de_fatos`], que classifica obrigatório/opcional e
/// decide se a operação pode seguir.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fatos {
    /// Bytes que a operação precisa.
    pub necessario: u64,
    /// Bytes livres no destino.
    pub disponivel: u64,
    /// Arquitetura do artefato a instalar (ex.: `x86_64`).
    pub alvo: String,
    /// Arquitetura do host.
    pub host: String,
    /// Portas que a instalação usaria.
    pub portas: Vec<u16>,
    /// Portas já em uso no host.
    pub ocupadas: Vec<u16>,
    /// O Garra já está rodando e o binário não pode ser substituído?
    pub processo_ativo: bool,
    /// O destino já aceita escrita?
    pub escrevivel: bool,
    /// Há caminho de elevação no passo de instalação?
    pub elevacao_possivel: bool,
    /// A origem oficial responde a partir deste host?
    pub origem_alcancavel: bool,
}

/// Conjunto de verificações de uma rodada de pré-voo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreVoo {
    verificacoes: Vec<Verificacao>,
}

impl PreVoo {
    pub fn new(verificacoes: Vec<Verificacao>) -> Self {
        Self { verificacoes }
    }

    /// Monta a rodada completa a partir dos fatos de uma observação.
    ///
    /// A casca só observa (bytes, arquitetura, portas, se o processo responde,
    /// se o destino aceita escrita, se a origem responde); a classificação e a
    /// ordem ficam aqui, uma vez, para os três SO. Cada verificação entra
    /// sempre — uma rodada que omite um fato silencioso esconde do usuário o
    /// bloqueio que ele deveria ver antes de instalar.
    pub fn de_fatos(fatos: Fatos) -> Self {
        Self::new(vec![
            verificar_espaco(fatos.necessario, fatos.disponivel),
            verificar_arquitetura(&fatos.alvo, &fatos.host),
            verificar_portas(&fatos.portas, &fatos.ocupadas),
            verificar_processo(fatos.processo_ativo),
            verificar_permissao(fatos.escrevivel, fatos.elevacao_possivel),
            verificar_rede(fatos.origem_alcancavel),
        ])
    }

    /// Todas as verificações, na ordem em que foram coletadas.
    pub fn verificacoes(&self) -> &[Verificacao] {
        &self.verificacoes
    }

    /// Só as falhas obrigatórias.
    pub fn bloqueios(&self) -> Vec<&Verificacao> {
        self.verificacoes.iter().filter(|v| v.bloqueia()).collect()
    }

    /// A operação pode seguir?
    pub fn pode_prosseguir(&self) -> bool {
        self.bloqueios().is_empty()
    }
}

#[cfg(test)]
mod aplicacao_autenticada_tests;
#[cfg(test)]
mod aplicacao_tests;
#[cfg(test)]
mod artefato_tests;
#[cfg(test)]
mod assinatura_tests;
#[cfg(test)]
mod atalhos_tests;
#[cfg(test)]
mod atualizacao_backup_tests;
#[cfg(test)]
mod atualizacao_tests;
#[cfg(test)]
mod backup_tests;
#[cfg(test)]
mod callback_tests;
#[cfg(test)]
mod canais_associacao_sessao_tests;
#[cfg(test)]
mod canais_associacao_tests;
#[cfg(test)]
mod canais_prova_tests;
#[cfg(test)]
mod canais_pulso_tests;
#[cfg(test)]
mod canais_tests;
#[cfg(test)]
mod canais_updates_tests;
#[cfg(test)]
mod canais_vista_guia_tests;
#[cfg(test)]
mod catalogo_tests;
#[cfg(test)]
mod destino_tests;
#[cfg(test)]
mod download_casca_tests;
#[cfg(test)]
mod download_tests;
#[cfg(test)]
mod execucao_tests;
#[cfg(test)]
mod executor_sistema_tests;
#[cfg(test)]
mod hardware_sondagem_tests;
#[cfg(test)]
mod hardware_tests;
#[cfg(test)]
mod macos_dmg_tests;
#[cfg(test)]
mod modelo_local_tests;
#[cfg(test)]
mod nuvem_fluxo_tests;
#[cfg(test)]
mod nuvem_login_tests;
#[cfg(test)]
mod nuvem_persistencia_tests;
#[cfg(test)]
mod nuvem_tests;
#[cfg(test)]
mod nuvem_vista_tests;
#[cfg(test)]
mod oauth_tests;
#[cfg(test)]
mod ollama_tests;
#[cfg(test)]
mod pacotes_linux_listagem_tests;
#[cfg(test)]
mod pacotes_linux_tests;
#[cfg(test)]
mod pacotes_sonda_tests;
#[cfg(test)]
mod pacotes_vista_tests;
#[cfg(test)]
mod passo_elevacao_tests;
#[cfg(test)]
mod passo_execucao_tests;
#[cfg(test)]
mod passo_instalacao_tests;
#[cfg(test)]
mod plano_tests;
#[cfg(test)]
mod plano_vista_tests;
#[cfg(test)]
mod preparo_tests;
#[cfg(test)]
mod preservacao_tests;
#[cfg(test)]
mod provedor_online_tests;
#[cfg(test)]
mod provedor_prova_tests;
#[cfg(test)]
mod provedor_requisicao_tests;
#[cfg(test)]
mod recuperacao_tests;
#[cfg(test)]
mod resolver_tests;
#[cfg(test)]
mod restauracao_tests;
#[cfg(test)]
mod rollback_execucao_tests;
#[cfg(test)]
mod rollback_plano_tests;
#[cfg(test)]
mod rollback_servico_tests;
#[cfg(test)]
mod sonda_host_tests;
#[cfg(test)]
mod sonda_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod trava_tests;
#[cfg(test)]
mod troca_tests;
#[cfg(test)]
mod troca_transacao_tests;
#[cfg(test)]
mod verificacao_tests;
#[cfg(test)]
mod windows_tests;

pub mod aplicacao;
pub mod aplicacao_autenticada;
pub mod artefato;
pub mod assinatura;
pub mod atalhos;
pub mod atualizacao;
pub mod atualizacao_backup;
pub mod backup;
pub mod callback;
pub mod canais;
pub mod canais_associacao;
pub mod canais_associacao_sessao;
pub mod canais_pareamento;
#[cfg(test)]
mod canais_pareamento_tests;
pub mod canais_persistencia;
#[cfg(test)]
mod canais_persistencia_bot_tests;
#[cfg(test)]
mod canais_persistencia_tests;
pub mod canais_vista;
#[cfg(test)]
mod canais_vista_associacao_tests;
pub mod catalogo;
pub mod conferencia_execucao;
#[cfg(test)]
mod conferencia_execucao_tests;
pub mod conferencia_health;
#[cfg(test)]
mod conferencia_health_tests;
pub mod credenciais_desbloqueio;
#[cfg(test)]
mod credenciais_desbloqueio_tests;
pub mod credenciais_gravacao;
#[cfg(test)]
mod credenciais_gravacao_tests;
pub mod credenciais_provedor;
#[cfg(test)]
mod credenciais_provedor_tests;
pub mod credenciais_vista;
#[cfg(test)]
mod credenciais_vista_tests;
pub mod destino;
pub mod diretorios_vista;
#[cfg(test)]
mod diretorios_vista_tests;
pub mod download;
pub mod download_casca;
pub mod estrategia_vista;
#[cfg(test)]
mod estrategia_vista_tests;
pub mod execucao;
pub mod execucao_vista;
#[cfg(test)]
mod execucao_vista_tests;
pub mod executor_sistema;
pub mod hardware;
pub mod macos_dmg;
pub mod modelo_local;
pub mod nuvem;
pub mod nuvem_canais;
#[cfg(test)]
mod nuvem_canais_tests;
pub mod nuvem_fluxo;
pub mod nuvem_login;
pub mod nuvem_persistencia;
pub mod nuvem_restauracao;
#[cfg(test)]
mod nuvem_restauracao_tests;
pub mod nuvem_sessao;
#[cfg(test)]
mod nuvem_sessao_decide_tests;
#[cfg(test)]
mod nuvem_sessao_tests;
pub mod nuvem_vista;
pub mod oauth;
pub mod ollama;
pub mod pacotes_linux;
pub mod pacotes_sonda;
pub mod pacotes_vista;
pub mod passo_elevacao;
pub mod passo_execucao;
pub mod passo_instalacao;
pub mod plano;
pub mod plano_vista;
pub mod preparo;
pub mod preservacao;
pub mod provedor_online;
pub mod provedor_prova;
pub mod provedor_requisicao;
pub mod recuperacao;
pub mod reinicio;
pub mod reinicio_esperado;
#[cfg(test)]
mod reinicio_esperado_tests;
#[cfg(test)]
mod reinicio_tests;
pub mod reinicio_vista;
#[cfg(test)]
mod reinicio_vista_tests;
pub mod resolver;
pub mod restauracao;
pub mod rollback_execucao;
pub mod rollback_plano;
pub mod rollback_servico;
pub mod sonda;
pub mod sonda_host;
pub mod trava;
pub mod troca;
pub mod troca_transacao;
pub mod verificacao;
pub mod windows;
