//! Casca Tauri do **Garra Setup** (#2084, S01).
//!
//! Fina de propósito, como o `onboarding.rs` (ADR 0021): toda decisão — validação
//! das escolhas, estados, dependências, invalidacão e checkpoint — mora em
//! [`garraia_desktop_core::setup`], puro e testado no CI normal. Este módulo só
//! faz o que precisa de processo e disco:
//!
//! - resolve o **diretório de configuração do produto** com o mesmo
//!   [`ConfigLoader::default_config_dir`] que o sidecar `garraia start` usa
//!   (respeita `GARRAIA_CONFIG_DIR` e o diretório legado `~/.garraia` — #1240);
//! - lê/grava `setup-escolhas.json` e `setup-checkpoint.json` **atômicamente**
//!   pelas funções do core, sem reimplementar validação nem formato;
//! - não recebe segredo nenhum: por construção o checkpoint não carrega
//!   credencial, e as escolhas só apontam canal, nunca token.
//!
//! A webview conversa por IPC com comandos de aplicação (o ACL do Tauri não
//! exige permissão para eles; a janela precisa estar numa capability — ver
//! `capabilities/setup.json`).

use std::path::{Path, PathBuf};

use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_shell::ShellExt;

use garraia_config::ConfigLoader;
use garraia_desktop_core::cofre_servico;
use garraia_desktop_core::credenciais;
use garraia_desktop_core::credenciais_migracao_inicio::{ResultadoInicio, migrar_todos_no_inicio};
use garraia_desktop_core::credenciais_recuperacao;
use garraia_desktop_core::instalacao::Origem;
use garraia_desktop_core::instalacao::aplicacao::Acao;
use garraia_desktop_core::instalacao::artefato;
use garraia_desktop_core::instalacao::canais;
use garraia_desktop_core::instalacao::canais_associacao::Persistencia;
use garraia_desktop_core::instalacao::canais_associacao_sessao::{self, SessaoDePareamento};
use garraia_desktop_core::instalacao::canais_pareamento;
use garraia_desktop_core::instalacao::canais_vista::{self, Picker, ResumoDaEtapa};
use garraia_desktop_core::instalacao::canais_vista::{
    EstadoDaAssociacao, GuiaDaAssociacao, estado_da_associacao,
};
use garraia_desktop_core::instalacao::credenciais_desbloqueio;
use garraia_desktop_core::instalacao::credenciais_gravacao;
use garraia_desktop_core::instalacao::credenciais_provedor;
use garraia_desktop_core::instalacao::credenciais_vista;
use garraia_desktop_core::instalacao::destino;
use garraia_desktop_core::instalacao::diretorios_vista;
use garraia_desktop_core::instalacao::download;
use garraia_desktop_core::instalacao::download_casca::{
    self, ErroDownloadVista, ProgressoDownload, VistaDownload,
};
use garraia_desktop_core::instalacao::execucao_vista;
use garraia_desktop_core::instalacao::executor_sistema;
use garraia_desktop_core::instalacao::hardware::{
    self, CatalogoModelos, Diagnostico, SistemaObservado,
};
use garraia_desktop_core::instalacao::nuvem::{self, Autorizacao};
use garraia_desktop_core::instalacao::nuvem_persistencia;
use garraia_desktop_core::instalacao::nuvem_restauracao::RestauracaoDoBoot;
use garraia_desktop_core::instalacao::nuvem_sessao::Sessao;
use garraia_desktop_core::instalacao::nuvem_vista::Vista;
use garraia_desktop_core::instalacao::pacotes_sonda;
use garraia_desktop_core::instalacao::pacotes_vista;
use garraia_desktop_core::instalacao::passo_elevacao;
use garraia_desktop_core::instalacao::passo_execucao::{self, Executado};
use garraia_desktop_core::instalacao::passo_instalacao;
use garraia_desktop_core::instalacao::plano;
use garraia_desktop_core::instalacao::plano::Diretorios;
use garraia_desktop_core::instalacao::plano_vista;
use garraia_desktop_core::instalacao::preparo::RegistroPreparos;
use garraia_desktop_core::instalacao::provedor_online;
use garraia_desktop_core::instalacao::provedor_prova;
use garraia_desktop_core::instalacao::provedor_requisicao;
use garraia_desktop_core::instalacao::resolver::{
    self, DownloadDaTela, FonteRelease, PedidoOficial,
};
use garraia_desktop_core::instalacao::sonda;
use garraia_desktop_core::instalacao::sonda_host::{HostReal, LeitorHost, RaizesHost, sondar};
use garraia_desktop_core::instalacao::trava;
use garraia_desktop_core::instalacao::{nuvem_fluxo, nuvem_login};
use garraia_desktop_core::setup::{
    self, Canal, CheckpointSetup, Divergencia, Escolhas, EstadoEtapa, Etapa, Observacao, Setup,
    VinculoGravado,
};
use garraia_desktop_core::setup::{conversa, selo};
use uuid::Uuid;

/// Diretório de configuração/dados do produto, resolvido pelo mesmo loader do
/// gateway e da CLI. Nunca uma cópia local da regra: as duas pontas têm de
/// apontar para o mesmo arquivo, senão o Setup grava onde ninguém lê.
pub fn dir_do_produto() -> PathBuf {
    ConfigLoader::default_config_dir()
}

/// Lê as escolhas do Setup gravadas no diretório dado.
///
/// `Ok(None)` = documento ausente (Setup ainda não começou). Documento presente
/// e inválido é erro: retomar com "quase certo" é pior que não retomar.
pub fn escolhas_ler_em(dir: &Path) -> Result<Option<Escolhas>, String> {
    setup::ler_escolhas(dir).map_err(|e| format!("ler escolhas do Setup: {e}"))
}

/// Grava as escolhas do Setup de forma atômica, validando antes de tocar no
/// disco (o core recusa destino relativo, modelo vazio, etc.) e reabrindo no
/// checkpoint as etapas cuja evidência a mudança derruba (#2084). Devolve as
/// etapas reabertas, em ordem topológica; lista vazia = nada perdeu evidência
/// (trocar só o idioma, por exemplo).
pub fn escolhas_gravar_em(dir: &Path, escolhas: &Escolhas) -> Result<Vec<Etapa>, String> {
    setup::gravar_escolhas_invalidando(dir, escolhas)
        .map_err(|e| format!("gravar escolhas do Setup: {e}"))
}

/// Lê o checkpoint de execução (estados por etapa). Ausente = ainda não há.
pub fn checkpoint_ler_em(dir: &Path) -> Result<Option<CheckpointSetup>, String> {
    setup::ler_checkpoint(dir).map_err(|e| format!("ler checkpoint do Setup: {e}"))
}

/// Grava o checkpoint de execução de forma atômica.
pub fn checkpoint_gravar_em(dir: &Path, cp: &CheckpointSetup) -> Result<(), String> {
    setup::gravar_checkpoint(dir, cp).map_err(|e| format!("gravar checkpoint do Setup: {e}"))
}

/// Lê o vínculo autorizado do canal que o próprio Setup persistiu.
///
/// `Ok(None)` = nenhum canal pareado ainda. Presente e inválido é erro: um
/// documento adulterado não vira chat autorizado (#2092).
pub fn vinculo_ler_em(dir: &Path) -> Result<Option<setup::VinculoGravado>, String> {
    setup::ler_vinculo(dir).map_err(|e| format!("ler vinculo do Setup: {e}"))
}

/// Grava o vínculo autorizado de forma atômica, validando antes do disco.
pub fn vinculo_gravar_em(dir: &Path, vinculo: &setup::VinculoGravado) -> Result<(), String> {
    setup::gravar_vinculo(dir, vinculo).map_err(|e| format!("gravar vinculo do Setup: {e}"))
}

/// Lê a evidência do teste de conversa que o **canal** observou e gravou.
///
/// `Ok(None)` = o canal ainda não observou resposta para um teste. A casca não
/// aceita desfecho vindo da tela: a prova é lida do fato persistido, e a
/// webview não tem como forjar `Entregue` nem o eco do identificador (#2092).
pub fn evidencia_ler_em(dir: &Path) -> Result<Option<setup::EvidenciaGravada>, String> {
    setup::ler_evidencia(dir).map_err(|e| format!("ler evidencia do teste de conversa: {e}"))
}

// ── Janela ──────────────────────────────────────────────────────────────────

/// Rótulo da janela do Setup. Casa com `windows` em `capabilities/setup.json`
/// — sem isso a webview não tem o `core:default` e o IPC morre em silêncio.
pub const LABEL: &str = "setup";

/// Abre (ou traz para a frente) a janela do Garra Setup.
///
/// A janela nasce só sob demanda — nunca no boot. A tela inicial é a de
/// "Verificar meu computador" (#2088); o resto do fluxo entra nas fatias
/// seguintes, sem mudar este ponto de entrada.
pub fn abrir(app: &AppHandle) -> tauri::Result<()> {
    if let Some(win) = app.get_webview_window(LABEL) {
        let _ = win.show();
        let _ = win.set_focus();
        return Ok(());
    }
    WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("setup.html".into()))
        .title("Garra Setup")
        .inner_size(480.0, 760.0)
        .min_inner_size(420.0, 620.0)
        .resizable(true)
        .center()
        .focused(true)
        .build()?;
    Ok(())
}

// ── Comandos IPC ────────────────────────────────────────────────────────────

#[tauri::command]
pub fn setup_escolhas_ler() -> Result<Option<Escolhas>, String> {
    escolhas_ler_em(&dir_do_produto())
}

#[tauri::command]
pub fn setup_escolhas_gravar(escolhas: Escolhas) -> Result<Vec<Etapa>, String> {
    escolhas_gravar_em(&dir_do_produto(), &escolhas)
}

#[tauri::command]
pub fn setup_checkpoint_ler() -> Result<Option<CheckpointSetup>, String> {
    checkpoint_ler_em(&dir_do_produto())
}

/// Grava o checkpoint que a **tela** mandou.
///
/// O documento vem da webview e nao e confiavel: passa por
/// `setup::gravar_checkpoint_da_tela`, que recusa etapa promovida a `validado`
/// e aceite final que o disco nao tem. Validacao so entra pelos comandos que
/// conferem evidencia no Rust (#2092).
pub fn checkpoint_da_tela_gravar_em(dir: &Path, cp: &CheckpointSetup) -> Result<(), String> {
    setup::gravar_checkpoint_da_tela(dir, cp)
        .map_err(|e| format!("gravar checkpoint do Setup: {e}"))
}

#[tauri::command]
pub fn setup_checkpoint_gravar(checkpoint: CheckpointSetup) -> Result<(), String> {
    checkpoint_da_tela_gravar_em(&dir_do_produto(), &checkpoint)
}

/// Canais que a tela pode oferecer (#2091, S08).
///
/// Lista do contrato do core; a tela nunca inventa canal. O chat do app vem
/// marcado como inicial porque ele não depende de nada.
#[tauri::command]
pub fn setup_canais_opcoes() -> Picker {
    Picker::de(&canais::oferecer(&[]))
}

/// Resumo da etapa de canais para a seleção atual da tela.
///
/// Canal desconhecido é erro: a tela recusa, em vez de exibir estado de um
/// canal que não existe no contrato.
#[tauri::command]
pub fn setup_canais_resumo(escolhidos: Vec<String>) -> Result<ResumoDaEtapa, String> {
    canais_vista::resumo_da_selecao(&escolhidos)
        .ok_or_else(|| "a seleção inclui um canal que o Setup não oferece".to_string())
}

/// O que o preparo da atualizacao devolve para a interface (#2085, S02).
#[derive(Debug, serde::Serialize)]
pub struct PreparoAtualizacao {
    /// Etapas herdadas da instalacao anterior nesta chamada.
    pub herdadas: Vec<Etapa>,
    /// Diferencas entre o checkpoint anterior e o que existe agora.
    pub divergencias: Vec<Divergencia>,
    /// Checkpoint ja gravado, para a interface continuar dali.
    pub checkpoint: CheckpointSetup,
}

/// Fatos do disco e do processo que alimentam [`Observacao`].
///
/// So leitura: diretorio do programa, `config.yml` no diretorio de dados (o
/// mesmo que o sidecar le) e gateway de pe. A versao vem do `/health` quando
/// o gateway responde — sem resposta, fica `None`, e o core trata "versao
/// desconhecida" como divergencia, nunca como "igual".
pub fn observacao_do_disco(
    escolhas: &Escolhas,
    dir: &Path,
    versao_gateway: Option<String>,
    credencial: CredencialObservada,
) -> Observacao {
    Observacao {
        versao_programa: versao_gateway,
        destino_presente: escolhas.destino.programa.is_dir(),
        config_presente: escolhas.destino.dados.join("config.yml").is_file(),
        gateway_rodando: crate::gateway::algum_rodando(dir),
        credencial_provedor: credencial.estado,
        cofre_ilegivel: credencial.ilegivel,
        id_boot: setup::identidade_do_boot(),
        modo_inicio: setup::modo_de_inicio(),
    }
}

/// Resultado da leitura da credencial do provedor na casca (#2087, S04-p).
///
/// `estado` `None` quando nao ha o que observar (Cloud, modelo local, navegador
/// oficial) ou quando a leitura foi recusada; `ilegivel` separa os dois casos,
/// porque o core trata recusa como divergencia e ausencia como silencio.
#[derive(Debug, Default, Clone, Copy)]
pub struct CredencialObservada {
    /// Estado do cofre, sem o valor.
    pub estado: Option<credenciais::EstadoCredencial>,
    /// O cofre recusou a leitura (indisponivel, sem permissao).
    pub ilegivel: bool,
}

/// Estado da credencial do provedor escolhido, lido do cofre do alvo **sem o
/// valor** (#2087).
///
/// Quem decide se há credencial a conferir é o core
/// ([`setup::alvo_da_credencial_do_provedor`]): Cloud, local e navegador
/// oficial não têm chave nesse alvo e ficam sem observação.
fn credencial_do_provedor(escolhas: &Escolhas) -> CredencialObservada {
    let Some(alvo) = setup::alvo_da_credencial_do_provedor(&escolhas.backend) else {
        return CredencialObservada::default();
    };
    com_cofre_do_alvo(|alvo_cofre| {
        match credenciais::observar(alvo_cofre.cofre(), &alvo, false) {
            Ok(estado) => CredencialObservada {
                estado: Some(estado),
                ilegivel: false,
            },
            // Recusa do cofre nao e "nao observado": a tela precisa saber que
            // a credencial existe mas nao pode ser lida agora.
            Err(_) => CredencialObservada {
                estado: None,
                ilegivel: true,
            },
        }
    })
}

/// Prepara a jornada de atualizacao: le escolhas e checkpoint, herda o que a
/// instalacao anterior prova, reconcilia com o disco e grava o checkpoint
/// resultante. Recusa sem gravar nada quando o core recusa.
pub async fn preparar_atualizacao_em(dir: &Path) -> Result<PreparoAtualizacao, String> {
    let escolhas = escolhas_ler_em(dir)?
        .ok_or_else(|| "o Setup ainda nao tem escolhas gravadas".to_string())?;
    let checkpoint = checkpoint_ler_em(dir)?;
    let saude = crate::onboarding::gateway_saude().await;
    let obs = observacao_do_disco(
        &escolhas,
        dir,
        saude.versao,
        credencial_do_provedor(&escolhas),
    );
    let preparo = setup::preparar_atualizacao(&escolhas, checkpoint, &obs)
        .map_err(|e| format!("preparar a atualizacao: {e}"))?;
    let novo = preparo.setup.checkpoint();
    checkpoint_gravar_em(dir, &novo)?;
    Ok(PreparoAtualizacao {
        herdadas: preparo.herdadas,
        divergencias: preparo.divergencias,
        checkpoint: novo,
    })
}

#[tauri::command]
pub async fn setup_atualizacao_preparar() -> Result<PreparoAtualizacao, String> {
    preparar_atualizacao_em(&dir_do_produto()).await
}

// ── Provedores online (#2089, S06) ─────────────────────────────────────────

/// HTTP real da casca para a prova do modelo escolhido.
///
/// O core monta a requisição e classifica a resposta; aqui só há rede. A
/// chave viaja no cabeçalho que o core definiu — este transporte não a lê,
/// não a loga e não a devolve em mensagem de erro (o erro é fixo por classe,
/// como no Telegram).
struct ProvedorHttp;

impl provedor_prova::TransporteHttp for ProvedorHttp {
    fn enviar(
        &self,
        pedido: &provedor_requisicao::Requisicao,
    ) -> Result<provedor_prova::RespostaBruta, String> {
        let cliente = reqwest::blocking::Client::builder()
            .timeout(std::time::Duration::from_secs(45))
            .user_agent(concat!("garra-desktop/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|_| "nao foi possivel preparar a consulta ao provedor".to_owned())?;
        let mut envio = cliente.post(pedido.url).body(pedido.corpo.clone());
        // Só os cabeçalhos que o contrato do core monta; o transporte não
        // inventa nem repassa nada além deles.
        for nome in [
            "authorization",
            "x-api-key",
            "anthropic-version",
            "content-type",
        ] {
            if let Some(valor) = pedido.cabecalho(nome) {
                envio = envio.header(nome, valor);
            }
        }
        let resposta = envio.send().map_err(|e| {
            if e.is_timeout() {
                "o provedor nao respondeu a tempo".to_owned()
            } else if e.is_connect() {
                "nao foi possivel conectar ao provedor (rede/DNS/TLS)".to_owned()
            } else {
                "a requisicao ao provedor falhou antes da resposta".to_owned()
            }
        })?;
        let status = resposta.status().as_u16();
        let corpo = resposta
            .text()
            .map_err(|_| "a resposta do provedor veio ilegivel".to_owned())?;
        Ok(provedor_prova::RespostaBruta { status, corpo })
    }
}

/// Catálogo de provedores/métodos que a tela pode oferecer.
///
/// Vem do contrato do core; a tela nunca inventa serviço nem método.
#[tauri::command]
pub fn setup_provedor_opcoes() -> Vec<provedor_online::OpcaoProvedor> {
    provedor_online::catalogo()
}

/// Prova real do modelo escolhido (#2089, S06).
///
/// Recusa método por navegador nesta tela — o OAuth oficial ainda não está
/// implementado aqui, e fingir um teste que não aconteceu seria pior que
/// dizer que o caminho não está disponível. O relatório só marca as etapas
/// que a resposta completa do modelo escolhido fechou.
#[tauri::command]
pub async fn setup_provedor_testar(
    provedor: provedor_online::Provedor,
    autenticacao: provedor_online::Metodo,
    modelo: String,
    chave: String,
) -> Result<provedor_prova::RelatorioProva, String> {
    provedor_online::garantir_metodo(provedor, autenticacao).map_err(|e| e.to_string())?;
    if autenticacao != provedor_online::Metodo::ChaveApi {
        return Err(
            "este provedor usa login no navegador; o fluxo de navegador ainda nao esta nesta tela"
                .to_string(),
        );
    }
    let escolha = provedor_online::Escolha { provedor, modelo };
    let chave = garraia_desktop_core::provedor::Zeroizing::new(chave);
    tauri::async_runtime::spawn_blocking(move || {
        provedor_prova::prova_e_relatorio(&escolha, chave.as_str(), &ProvedorHttp)
    })
    .await
    .map_err(|e| format!("a prova do provedor terminou sem resultado: {e}"))
}

/// Sonda o host e avalia o hardware contra o catálogo embutido (#2088, S05).
///
/// Recebe o leitor para que o comando seja testável com um host falso; a
/// produção chama [`setup_verificar_computador`], que usa o host real.
pub fn verificar_computador_em(dir: &Path, leitor: &dyn LeitorHost) -> Diagnostico {
    let raizes = RaizesHost::do_sistema(dir.to_path_buf());
    // Mesmo prazo do handshake do Ollama no onboarding: um daemon mudo não
    // pode travar a tela de diagnóstico.
    let observado = sondar(leitor, &raizes, std::time::Duration::from_millis(1500));
    hardware::avaliar(&observado, &CatalogoModelos::embutido())
}

/// Diagnóstico sem nenhuma sonda concluída — só usado quando a sondagem
/// estoura o prazo. Tudo sai `Desconhecido`, nunca zero nem "sem GPU".
fn diagnostico_sem_sonda() -> Diagnostico {
    let observado = SistemaObservado {
        arch: hardware::arquitetura_do_alvo(std::env::consts::ARCH),
        cpu_logical: None,
        ram_bytes: None,
        gpu: hardware::GpuInformado::Desconhecido,
        disco_livre_bytes: None,
        runtime: hardware::RuntimeLocal::Desconhecido,
    };
    hardware::avaliar(&observado, &CatalogoModelos::embutido())
}

/// Comando da tela "Verificar meu computador": sonda e recomendação com
/// motivo. A leitura real (arquivos, `/sys`, `statvfs`, Ollama) fica fora do
/// thread da interface e tem prazo; sem resposta a tempo, a tela recebe o
/// diagnóstico desconhecido em vez de travar.
#[tauri::command]
pub async fn setup_verificar_computador() -> Result<Diagnostico, String> {
    let dir = dir_do_produto();
    let tarefa = tauri::async_runtime::spawn_blocking(move || {
        let leitor = HostReal::do_sistema(dir.clone());
        verificar_computador_em(&dir, &leitor)
    });
    match tokio::time::timeout(std::time::Duration::from_secs(6), tarefa).await {
        Ok(Ok(diagnostico)) => Ok(diagnostico),
        Ok(Err(e)) => Err(format!("sondar o host: {e}")),
        Err(_) => Ok(diagnostico_sem_sonda()),
    }
}

// ── Preparo de pacotes do sistema (#2094, S11) ──────────────────────────────
/// Comando da tela: mede as dependências nativas do formato escolhido.
///
/// O formato chega como código estável (`deb`/`rpm`/`appimage`); código
/// desconhecido é recusado **antes** de qualquer leitura, em vez de cair em
/// `Deb` e medir dependências de outro pacote. A leitura roda fora da thread da
/// interface e com prazo — um gerenciador travado segura o limite, não a janela.
/// Em sistema sem `/etc/os-release` (macOS/Windows) a resposta é `nao_medido`
/// com motivo, nunca "faltam pacotes".
#[tauri::command]
pub async fn setup_pacotes_preparo(alvo: String) -> Result<pacotes_vista::VistaDoPreparo, String> {
    let formato = pacotes_vista::alvo_de_codigo(&alvo)
        .ok_or_else(|| format!("formato de pacote desconhecido: {alvo}"))?;
    let tarefa = tauri::async_runtime::spawn_blocking(move || {
        pacotes_sonda::preparo_da_maquina(formato, &pacotes_sonda::LeitorReal)
    });
    // Prazo externo maior que o da listagem: o teto aqui cobre a espera de um
    // worker ocupado, e o resultado que não voltou é não-medido, não "vazio".
    match tokio::time::timeout(std::time::Duration::from_secs(16), tarefa).await {
        Ok(Ok(leitura)) => Ok(pacotes_vista::vista_do_preparo(formato, &leitura)),
        Ok(Err(e)) => Err(format!("ler os pacotes do sistema: {e}")),
        Err(_) => Ok(pacotes_vista::vista_do_preparo(
            formato,
            &pacotes_sonda::Leitura::NaoMedido(pacotes_sonda::MotivoNaoMedido::ListagemFalhou),
        )),
    }
}

// ── Vista do plano (#2085, S02) ─────────────────────────────────────────────

/// Vista pronta para a tela: o plano concreto mais a marca de estimativa.
///
/// `instalado_estimado` não entra no core porque é informação de exibição: o
/// manifesto publica só o tamanho comprimido, então a tela precisa dizer que o
/// custo instalado é estimativa em vez de mostrá-lo como medida.
#[derive(Debug, Clone, serde::Serialize)]
pub struct VistaDaTela {
    pub vista: garraia_desktop_core::instalacao::plano_vista::VistaDoPlano,
    pub instalado_estimado: bool,
    /// Formato de pacote que o asset resolvido declara (`deb`/`rpm`/`appimage`).
    ///
    /// `None` quando o asset é DMG, MSI, NSIS ou o binário por cópia: o preparo
    /// de dependências nativas não se aplica e a tela diz isso, em vez de
    /// herdar `deb` e mandar instalar pacote de outra plataforma. A tradução é
    /// do core ([`pacotes_vista::alvo_do_asset`]) para a tela não ter uma
    /// segunda tabela de extensões.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub formato_pacote: Option<String>,
}

/// Monta o plano concreto da instalação/atualização para a tela exibir antes
/// do download (#2085, S02).
///
/// Tudo sai do core: a origem instalada é a mesma classificação do pré-voo
/// (sonda que falha vira `None`, nunca "instalação direta" por omissão), a
/// nova vem do asset que o resolver devolveu, os diretórios são os escolhidos
/// e o pico inclui os dados em uso quando é atualização. Espaço livre que não
/// pôde ser medido é erro, não zero — "não medido" não pode virar "não cabe".
#[tauri::command]
pub fn setup_plano_vista() -> Result<VistaDaTela, String> {
    let pedido = com_pedido(|p| p.clone())
        .ok_or_else(|| "resolva o artefato oficial antes de conferir o plano".to_string())?;
    let dir = dir_do_produto();
    let escolhas = escolhas_ler_em(&dir)?.ok_or_else(|| {
        "as escolhas de destino ainda não foram gravadas; grave-as e tente de novo".to_string()
    })?;

    let plataforma = garraia_desktop_core::locate::Platform::current();
    let exe = std::env::current_exe().map_err(|e| format!("executavel atual: {e}"))?;
    let instalada = sonda::dicas_do_sistema(plataforma, &exe, "garraia")
        .ok()
        .map(|dicas| garraia_desktop_core::instalacao::classificar(plataforma, &exe, &dicas))
        .filter(|o| *o != Origem::Desconhecida);

    let nova = passo_instalacao::origem_do_asset(&pedido.asset)
        .map_err(|e| format!("asset oficial sem origem conhecida: {e}"))?;
    let custos = plano_vista::tamanhos_do_plano(nova, pedido.total);

    // Programa do sistema = escrita que exige elevação. `decidir` é a regra já
    // testada do `install.sh`; passamos `raiz = false` porque um Setup rodando
    // como root é raro e mostrar elevação a mais é conservador — o passo
    // aprovado nunca é escondido.
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let prefixo = std::env::var_os("PREFIX").map(PathBuf::from);
    let local_bin_no_path = home
        .as_ref()
        .and_then(|h| std::env::var_os("PATH").map(|p| (h.clone(), p)))
        .map(|(h, p)| std::env::split_paths(&p).any(|d| d == h.join(".local/bin")))
        .unwrap_or(false);
    let pedido_programa = nova
        .gerenciador()
        .is_none()
        .then(|| escolhas.destino.programa.clone());
    let destino = destino::decidir(
        nova,
        plataforma,
        pedido_programa.as_deref(),
        home.as_deref(),
        prefixo.as_deref(),
        local_bin_no_path,
        false,
    )
    .map_err(|e| format!("destino do programa: {e}"))?;
    let programa_do_sistema = match destino {
        destino::Destino::DoGerenciador(_) => true,
        destino::Destino::Direto { elevacao, .. } => elevacao,
    };

    let plano = plano::planejar(plano::EntradaPlano {
        instalada,
        nova,
        dirs: plano::Diretorios::de_escolhas(&escolhas.destino),
        programa_do_sistema,
        tamanhos: custos.tamanhos,
    })
    .map_err(|e| format!("plano da instalacao: {e}"))?;

    let leitor = HostReal::do_sistema(dir.clone());
    let disponivel = leitor
        .disco_livre_bytes(&escolhas.destino.programa)
        .ok_or_else(|| "nao foi possivel medir o espaco livre do destino".to_string())?;
    let dados = if instalada.is_some() {
        plano_vista::dados_em_uso(&escolhas.destino.dados)
    } else {
        0
    };

    Ok(VistaDaTela {
        vista: plano_vista::vista(&plano, disponivel, dados),
        instalado_estimado: custos.instalado_estimado,
        formato_pacote: pacotes_vista::alvo_do_asset(&pedido.asset)
            .map(|alvo| pacotes_vista::codigo_de_alvo(alvo).to_string()),
    })
}

// ── Download do artefato (#2085, S02) ───────────────────────────────────────

/// Cancelamento do download em curso. Um por processo: o Setup baixa um
/// artefato por vez e um botão "cancelar" ambíguo seria pior que nenhum.
static CANCELAR_DOWNLOAD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Raiz do programa nas escolhas gravadas no disco — a única origem dos
/// caminhos de download, preparo e cópia (revisão do #2191, achado 5). A tela
/// grava as escolhas pelo comando validado; ela não repassa caminho aqui.
fn programa_gravado() -> Result<Option<PathBuf>, String> {
    Ok(escolhas_ler_em(&dir_do_produto())?.map(|e| e.destino.programa))
}

/// Baixa (ou retoma) o artefato e reporta progresso para a janela.
///
/// Toda a matriz de falhas — espaço, permissão, Range, corpo curto, checksum,
/// cancelamento — está em `download_casca`, que roda nos gates normais. Este
/// comando é só o adaptador: confere o pedido da tela contra o pedido
/// resolvido, liga o progresso a um evento e devolve a vista.
#[tauri::command]
pub async fn setup_download_iniciar(
    app: tauri::AppHandle,
    url: String,
    parcial: String,
    destino: String,
    total: u64,
    sha256: Option<String>,
    espaco_livre: Option<u64>,
) -> Result<VistaDownload, ErroDownloadVista> {
    use std::sync::atomic::Ordering;
    use tauri::Emitter;

    CANCELAR_DOWNLOAD.store(false, Ordering::Relaxed);
    // Achado 5 da revisão do #2191: nada do que a tela manda vira pedido de
    // transporte. O pedido sai do que `setup_download_resolver` guardou e da
    // raiz gravada nas escolhas; os argumentos servem só de conferência.
    let oficial = com_pedido(|p| p.clone());
    let programa = programa_gravado().map_err(ErroDownloadVista::interna)?;
    let pedido = download_casca::pedido_da_tela(
        oficial.as_ref(),
        programa.as_deref(),
        &DownloadDaTela {
            url: &url,
            parcial: Path::new(&parcial),
            destino: Path::new(&destino),
            total,
            sha256: sha256.as_deref(),
        },
        espaco_livre,
    )?;

    tauri::async_runtime::spawn_blocking(move || -> Result<VistaDownload, ErroDownloadVista> {
        // Espelho do progresso para a tela derivar a vista de execução
        // (`execucao_vista`), a partir do parcial que já está em disco: o byte
        // de retomada é o mesmo que o transporte vai usar.
        let mut estado = download::Download::retomar(
            pedido.total,
            std::fs::metadata(&pedido.parcial)
                .map(|m| m.len())
                .unwrap_or(0),
        )
        .map_err(|e| ErroDownloadVista::interna(e.to_string()))?;
        let app_progresso = app.clone();
        let saida =
            download_casca::baixar_da_release(&pedido, &CANCELAR_DOWNLOAD, |baixados, total| {
                if baixados > estado.baixado() {
                    let delta = baixados - estado.baixado();
                    let _ = estado.receber(delta);
                }
                let _ =
                    app_progresso.emit("setup://download", ProgressoDownload { baixados, total });
                let _ = app_progresso.emit(
                    "setup://download-vista",
                    execucao_vista::vista(&estado, None),
                );
            });
        match &saida {
            Ok(_) => {
                let resto = estado.total().saturating_sub(estado.baixado());
                let _ = estado.receber(resto);
            }
            Err(e) if e.codigo == "cancelado" => estado.cancelar(),
            Err(_) => estado.falhar("transporte"),
        }
        // A vista final diz à tela o que restou: verificar (nunca "pronto"),
        // cancelado com parcial para retomar, ou falhou.
        let _ = app.emit(
            "setup://download-vista",
            execucao_vista::vista(&estado, None),
        );
        saida
    })
    .await
    .map_err(|e| ErroDownloadVista::interna(format!("download interrompido: {e}")))?
}

/// Pede o cancelamento. O parcial fica no disco e a próxima tentativa retoma.
#[tauri::command]
pub fn setup_download_cancelar() {
    CANCELAR_DOWNLOAD.store(true, std::sync::atomic::Ordering::Relaxed);
}

// ── Resolução do artefato oficial (#2085, S93) ──────────────────────────────

/// Transporte real do manifesto e do `.sha256` no GitHub. A escolha do asset,
/// a validação da URL e do digest continuam no core; aqui só há rede, e a
/// mensagem de erro nunca carrega o corpo da resposta.
struct GithubReleaseHttp;

impl GithubReleaseHttp {
    fn get(&self, url: &str) -> Result<String, String> {
        let cliente = reqwest::blocking::Client::builder()
            .timeout(std::time::Duration::from_secs(20))
            .user_agent(concat!("garra-desktop/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|_| "nao foi possivel preparar a consulta a release".to_owned())?;
        let resposta = cliente.get(url).send().map_err(|e| {
            if e.is_timeout() {
                "a release oficial nao respondeu a tempo".to_owned()
            } else if e.is_connect() {
                "nao foi possivel conectar ao GitHub (rede/DNS/TLS)".to_owned()
            } else {
                "a consulta a release falhou antes da resposta".to_owned()
            }
        })?;
        if !resposta.status().is_success() {
            return Err(format!(
                "a release oficial respondeu HTTP {}",
                resposta.status().as_u16()
            ));
        }
        resposta
            .text()
            .map_err(|_| "a resposta da release veio ilegivel".to_owned())
    }
}

impl FonteRelease for GithubReleaseHttp {
    fn manifesto(&self) -> Result<String, String> {
        // `releases/latest` é a estável publicada: o Setup nunca oferece RC.
        self.get(&format!(
            "https://api.github.com/repos/{}/releases/latest",
            artefato::REPOSITORIO
        ))
    }

    fn checksum(&self, url: &str) -> Result<String, String> {
        self.get(url)
    }
}

/// Pedido resolvido nesta sessão da janela (#2085, revisão do #2191, achados 1
/// e 2). Guardado no Rust para que o preparo da instalação se amarre ao asset e
/// à tag que o resolver entregou: a tela não escolhe de onde vem a assinatura
/// nem qual asset é preparado.
static PEDIDO_RESOLVIDO: std::sync::Mutex<Option<PedidoOficial>> = std::sync::Mutex::new(None);

/// Teto do corpo do `.sig` (revisão do #2191, achado 1): a assinatura Minisign
/// é um punhado de linhas; corpo maior não é assinatura e não é lido inteiro.
const TETO_ASSINATURA: u64 = 8192;

/// Envenenar o mutex não pode derrubar a tela: o pior caso é resolver de novo.
fn com_pedido<T>(f: impl FnOnce(&Option<PedidoOficial>) -> T) -> T {
    let guard = PEDIDO_RESOLVIDO.lock().unwrap_or_else(|e| e.into_inner());
    f(&guard)
}

fn definir_pedido(pedido: PedidoOficial) {
    let mut guard = PEDIDO_RESOLVIDO.lock().unwrap_or_else(|e| e.into_inner());
    *guard = Some(pedido);
}

/// Resolve o pedido do artefato oficial desta plataforma (#2085, S93).
///
/// Devolve asset, URL canônica, sha256 e total prontos para
/// `setup_download_iniciar`. Nada é baixado nem gravado aqui; a tela decide
/// onde salvar e chama o comando de download em seguida. O pedido fica
/// guardado no Rust: é ele que autoriza o preparo depois.
#[tauri::command]
pub async fn setup_download_resolver() -> Result<PedidoOficial, String> {
    let tarefa = tauri::async_runtime::spawn_blocking(|| {
        resolver::resolver_da_rede(
            &GithubReleaseHttp,
            std::env::consts::OS,
            std::env::consts::ARCH,
        )
    });
    let pedido = tarefa
        .await
        .map_err(|_| "a consulta a release foi interrompida".to_owned())?
        .map_err(|e| e.to_string())?;
    definir_pedido(pedido.clone());
    Ok(pedido)
}

/// Ação de instalação pronta para a tela (#2085, S98).
///
/// Só descreve o que a casca fará depois — este comando **não** executa nem
/// eleva nada. A execução ganha uma fatia própria (com o passo de elevação
/// isolado), para que nenhum caminho desta tela rode pacote sem passar por aqui.
#[derive(Debug, serde::Serialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum AcaoVista {
    Rodar {
        programa: String,
        argumentos: Vec<String>,
        eleva: bool,
    },
    Copiar {
        executavel: bool,
    },
    Montar {
        programa: String,
        argumentos: Vec<String>,
    },
}

impl AcaoVista {
    fn de(acao: &Acao) -> Self {
        match acao {
            Acao::Rodar {
                programa,
                argumentos,
                eleva,
            } => AcaoVista::Rodar {
                programa: programa.clone(),
                argumentos: argumentos.clone(),
                eleva: *eleva,
            },
            Acao::Copiar { executavel } => AcaoVista::Copiar {
                executavel: *executavel,
            },
            Acao::Montar {
                programa,
                argumentos,
            } => AcaoVista::Montar {
                programa: programa.clone(),
                argumentos: argumentos.clone(),
            },
        }
    }
}

/// Preparos de instalação pendentes, do lado do Rust (#2085, revisão do
/// #2191). A tela recebe só o identificador; a `Acao` nunca volta da webview.
static PREPAROS: std::sync::Mutex<Option<RegistroPreparos>> = std::sync::Mutex::new(None);

/// Envenenar o mutex não pode derrubar a tela: o pior caso é preparar de novo.
fn com_preparos<T>(f: impl FnOnce(&mut RegistroPreparos) -> T) -> T {
    let mut guard = PREPAROS.lock().unwrap_or_else(|e| e.into_inner());
    f(guard.get_or_insert_with(RegistroPreparos::default))
}

/// Ação preparada, pronta para a tela: o identificador que
/// `setup_instalacao_executar` aceita e a descrição do que ele fará.
#[derive(Debug, serde::Serialize)]
pub struct PreparoVista {
    pub preparo: String,
    #[serde(flatten)]
    pub acao: AcaoVista,
}

/// Trava do fluxo de instalação (#2085, S105). O core decide (arquivo
/// exclusivo, recuperação só de processo morto, falha fechada em ilegível);
/// aqui só se guarda a aquisição entre preparar → executar/elevar, para que
/// duas janelas do Setup ou o updater não instalem ao mesmo tempo no mesmo
/// diretório. Liberada no fim do passo ou, na morte do processo, pelo `Drop`
/// (e a próxima abertura recupera a órfã com o teste de vida real de PID).
static PORTAO_INSTALACAO: std::sync::Mutex<Option<trava::Trava>> = std::sync::Mutex::new(None);

fn abrir_portao_instalacao() -> Result<(), String> {
    let mut guard = PORTAO_INSTALACAO.lock().unwrap_or_else(|e| e.into_inner());
    if guard.is_some() {
        // Reentrar no mesmo processo é voltar uma etapa, não concorrência:
        // `Trava::adquirir` já é idempotente para o mesmo PID.
        return Ok(());
    }
    let dir = dir_do_produto();
    let aberta =
        trava::portao_de_instalacao(&dir, std::process::id(), agora_segundos(), trava::pid_vivo)
            .map_err(|e| match e {
                trava::ErroTrava::Ocupada(dono) => format!(
                    "outra instalacao do Garra esta em andamento (PID {})",
                    dono.pid
                ),
                outro => format!("nao foi possivel travar a instalacao: {outro}"),
            })?;
    *guard = Some(aberta);
    Ok(())
}

fn fechar_portao_instalacao() {
    let mut guard = PORTAO_INSTALACAO.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(aberta) = guard.take() {
        if let Err(e) = aberta.liberar() {
            eprintln!("[garra] liberar trava de instalacao falhou: {e}");
        }
    }
}

/// Prepara a instalação do artefato já baixado e assinado.
///
/// `assinatura` é o texto do `.sig` publicado; `None` (release sem `.sig`) é
/// recusa explícita. Formato fora da convenção também recusa, antes de olhar a
/// assinatura — assim a tela nunca exibe uma ação para um arquivo cujo
/// procedimento é desconhecido. O preparo aceito fica guardado no Rust.
pub fn preparar_instalacao(
    asset: &str,
    artefato: &Path,
    assinatura: Option<&str>,
) -> Result<PreparoVista, String> {
    abrir_portao_instalacao()?;
    let resultado = com_preparos(|registro| registro.preparar(asset, artefato, assinatura))
        .map(|(preparo, acao)| PreparoVista {
            preparo,
            acao: AcaoVista::de(&acao),
        })
        .map_err(|e| e.to_string());
    if resultado.is_err() {
        // Nada pendente: o portão não precisa ficar ocupado para uma recusa.
        fechar_portao_instalacao();
    }
    resultado
}

/// Comando da tela: busca o `.sig` quando o pedido traz a URL e devolve a ação
/// autenticada. A recusa por assinatura ausente é a resposta correta — nunca um
/// caminho alternativo.
///
/// O preparo é conferido contra o pedido que o resolver guardou (#2085, revisão
/// do #2191, achados 1 e 2): asset e URL do `.sig` têm de ser **os do pedido**,
/// senão a tela instalaria o asset de uma tag antiga com a assinatura dela. A
/// URL usada é a do pedido; o valor vindo da tela serve só de conferência.
/// A consulta ao `.sig` não segue redirect e tem teto de corpo — o `.sig` é
/// texto curto e um corpo grande não é assinatura.
#[tauri::command]
pub async fn setup_instalacao_preparar(
    asset: String,
    artefato: String,
    assinatura_url: Option<String>,
) -> Result<PreparoVista, String> {
    let pedido = com_pedido(|p| p.clone()).ok_or_else(|| {
        "resolva o download oficial de novo antes de preparar a instalacao".to_owned()
    })?;
    resolver::confere_pedido(&pedido, &asset, assinatura_url.as_deref())
        .map_err(|e| e.to_string())?;
    // Achado 5: o artefato preparado é o que o download publicou sob a raiz
    // gravada, não um caminho escolhido pela tela.
    let programa = programa_gravado()?
        .ok_or_else(|| "o destino da instalacao ainda nao foi escolhido no Setup".to_owned())?;
    let artefato = resolver::confere_artefato(&pedido, &programa, Path::new(&artefato))
        .map_err(|e| e.to_string())?;
    let assinatura = match pedido.assinatura_url.clone() {
        Some(url) => Some(
            tauri::async_runtime::spawn_blocking(move || {
                use std::io::Read;
                let cliente = reqwest::blocking::Client::builder()
                    .timeout(std::time::Duration::from_secs(20))
                    .redirect(reqwest::redirect::Policy::none())
                    .user_agent(concat!("garra-desktop/", env!("CARGO_PKG_VERSION")))
                    .build()
                    .map_err(|_| "nao foi possivel preparar a consulta a assinatura".to_owned())?;
                let resposta = cliente
                    .get(&url)
                    .send()
                    .map_err(|_| "a assinatura oficial nao respondeu".to_owned())?;
                if !resposta.status().is_success() {
                    return Err(format!(
                        "a assinatura oficial respondeu HTTP {}",
                        resposta.status().as_u16()
                    ));
                }
                if resposta
                    .content_length()
                    .is_some_and(|t| t > TETO_ASSINATURA)
                {
                    return Err("a assinatura oficial e maior que o esperado".to_owned());
                }
                let mut corpo = Vec::new();
                resposta
                    .take(TETO_ASSINATURA + 1)
                    .read_to_end(&mut corpo)
                    .map_err(|_| "a assinatura veio ilegivel".to_owned())?;
                if corpo.len() as u64 > TETO_ASSINATURA {
                    return Err("a assinatura oficial e maior que o esperado".to_owned());
                }
                String::from_utf8(corpo).map_err(|_| "a assinatura veio ilegivel".to_owned())
            })
            .await
            .map_err(|_| "a consulta a assinatura foi interrompida".to_owned())??,
        ),
        None => None,
    };
    preparar_instalacao(&asset, &artefato, assinatura.as_deref())
}

/// Comando da tela: executa a ação já preparada e autenticada (#2085, S100).
///
/// A tela entrega só o identificador devolvido por `setup_instalacao_preparar`
/// — nunca programa nem argumentos (revisão de segurança do #2191: a `Acao`
/// vinda da webview permitia `/bin/sh -c …`). O preparo é de uso único e a
/// assinatura é reverificada sobre os bytes em disco antes de executar.
///
/// A elevação **não** acontece aqui: `Rodar { eleva: true }` volta como erro
/// (`ElevacaoNecessaria`) e a tela conduz o passo aprovado. Quando a ação é
/// cópia, o destino é o do artefato sob a raiz gravada nas escolhas
/// (`passo_execucao::destino_conferido`); `destino`/`base` vindos da tela são
/// só conferência e divergência recusa (revisão do #2191, achado 5).
#[tauri::command]
pub fn setup_instalacao_executar(
    preparo: String,
    destino: Option<String>,
    base: Option<String>,
) -> Result<Executado, String> {
    let liberado =
        com_preparos(|registro| registro.liberar(&preparo)).map_err(|e| e.to_string())?;
    let origem = liberado.artefato.as_path();
    let acao = &liberado.acao;
    let saida = (|| -> Result<Executado, String> {
        // Achado 5: o destino da cópia sai da raiz gravada; `destino`/`base`
        // da tela só conferem.
        let programa = programa_gravado()?;
        let destino = passo_execucao::destino_conferido(
            acao,
            origem,
            programa.as_deref(),
            destino.as_deref().map(Path::new),
            base.as_deref().map(Path::new),
        )
        .map_err(|e| e.to_string())?;
        executor_sistema::executar_instalacao(origem, acao, destino.as_deref())
            .map_err(|e| e.to_string())
    })();
    // A copia encenada e descartavel: execucao concluida ou recusada, o
    // diretorio privado nao serve mais (o preparo e de uso unico).
    liberado.limpar();
    fechar_portao_instalacao();
    saida
}

// ── Passo aprovado de elevação (#2085, S104) ────────────────────────────────
/// Comando da tela: eleva a ação já preparada e autenticada, depois do gesto
/// do usuário.
///
/// Recebe só o identificador do preparo (uso único), nunca programa nem
/// argumentos. Ação sem `eleva: true` é recusada (`NaoPrecisaElevar`) antes de
/// pedir senha; o argv entregue ao mecanismo do sistema é o mesmo da ação
/// autenticada (`passo_elevacao::preparar`). Falha ou prompt cancelado voltam
/// como erro — nunca sucesso silencioso.
#[tauri::command]
pub fn setup_instalacao_elevar(preparo: String) -> Result<passo_elevacao::Elevacao, String> {
    let liberado =
        com_preparos(|registro| registro.liberar(&preparo)).map_err(|e| e.to_string())?;
    let acao = liberado.acao.clone();
    let saida = passo_elevacao::elevar_no_sistema(&acao).map_err(|e| e.to_string());
    liberado.limpar();
    fechar_portao_instalacao();
    saida
}

// ── Garra Cloud (#2090, S07) ────────────────────────────────────────────────
/// Uma sessão Cloud por processo: o fluxo é modal na janela do Setup, e duas
/// conexões concorrentes na mesma instalação não têm significado.
static SESSAO_NUVEM: std::sync::Mutex<Option<Sessao>> = std::sync::Mutex::new(None);

/// Restauração do cofre no boot: uma leitura por processo (#2087, S04).
///
/// Vive ao lado da sessão porque decide *quando* ler o cofre e adotar a
/// conexão gravada — depois disso, a sessão em memória manda.
static RESTAURACAO_BOOT: std::sync::Mutex<Option<RestauracaoDoBoot>> = std::sync::Mutex::new(None);

fn agora_segundos() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Envenenar o mutex não pode derrubar a tela: a sessão é estado de UI, e o
/// pior caso é recomeçar a conexão.
fn com_sessao<T>(f: impl FnOnce(&mut Sessao) -> T) -> T {
    let mut guard = SESSAO_NUVEM.lock().unwrap_or_else(|e| e.into_inner());
    f(guard.get_or_insert_with(Sessao::nova))
}

/// Estado atual da conexão Cloud, pronto para a tela.
///
/// A primeira consulta do processo também **restaura** a sessão gravada no
/// cofre (`nuvem_restauracao::RestauracaoDoBoot`): sem isso, reabrir o
/// aplicativo mostrava "desconectado" e oferecia parear de novo com a sessão
/// válida guardada (#2087). A decisão de quando ler e quando adotar é do core;
/// a casca só entrega o cofre do sistema e o instante. Erro do cofre (chaveiro
/// trancado/ausente) devolve `Desconectado` nesta vista — a tela de credenciais
/// mostra o desbloqueio — e a tentativa **não** fica marcada: consultar de novo
/// depois de desbloquear restaura sem reiniciar.
///
/// `Incompativel` chega aqui com código próprio e ação de atualizar — a tela
/// nunca deve desenhar isso como "conectado" nem como "indisponível".
#[tauri::command]
pub fn setup_nuvem_estado() -> Vista {
    let cofre = cofre_servico::cofre_do_sistema();
    let agora = agora_segundos();
    let mut guard = RESTAURACAO_BOOT.lock().unwrap_or_else(|e| e.into_inner());
    let boot = guard.get_or_insert_with(RestauracaoDoBoot::nova);
    com_sessao(|sessao| match boot.vista(sessao, cofre.as_ref(), agora) {
        Ok(vista) => vista,
        Err(_) => Vista::de(nuvem::Estado::Desconectado, None),
    })
}

/// Estado da credencial protegida do Setup (#2087, S04) — só leitura.
///
/// A casca entrega o cofre do sistema e o instante; quem escolhe estado, código
/// e ação é o core (`credenciais_vista::vista_da_sessao_recuperavel`). Nenhum
/// segredo atravessa a IPC: a vista não tem campo para o valor.
///
/// A variante que conhece o backup (S04-aa/S04-ab) é a mesma regra da tela e da
/// restauração: credencial ausente **com** cópia confirmada aparece como
/// `restaurar_backup`, nunca como "configure de novo" sem alternativa.
///
/// O modo de início (S04-ai) vem de `setup::modo_de_inicio`: com o processo
/// rodando como serviço do sistema e o chaveiro trancado, a vista encaminha para
/// a sessão do usuário em vez de oferecer um diálogo gráfico que não existe ali.
#[tauri::command]
pub fn setup_credenciais_estado() -> credenciais_vista::Vista {
    com_cofre_do_alvo(|alvo| {
        credenciais_vista::vista_da_sessao_recuperavel_com_modo(
            alvo.cofre(),
            alvo.origem() == cofre_servico::OrigemCofre::AlternativaPropria,
            &nuvem_persistencia::alvo(),
            setup::modo_de_inicio(),
            agora_segundos(),
        )
    })
}

/// Grava a chave de API que acabou de passar na prova do provedor (#2087,
/// S04-an).
///
/// A prova recebe a chave num `Zeroizing` e a descarta de propósito; sem esta
/// porta, teste verde e chave sumida — o app seguia sem credencial e o
/// reinício pedia a chave de novo. O alvo é o mesmo que a saúde lê
/// ([`setup::alvo_da_credencial_do_provedor`]), então gravar aqui é o que faz
/// a próxima verificação enxergar a credencial.
///
/// Nenhum segredo volta: a resposta é o relato e o estado relido sem valor.
#[tauri::command]
pub fn setup_provedor_credencial_gravar(
    provedor: provedor_online::Provedor,
    autenticacao: provedor_online::Metodo,
    chave: String,
) -> Result<CredencialDoProvedorGravada, String> {
    let valor = garraia_desktop_core::provedor::Zeroizing::new(chave);
    com_cofre_do_alvo(|alvo_cofre| {
        let relato = credenciais_provedor::gravar_chave_do_provedor(
            alvo_cofre.cofre_mut(),
            provedor,
            autenticacao,
            valor.as_str(),
        )
        .map_err(codigo_falha_gravacao_provedor)?;
        // Releitura só informativa: o relato já prova a escrita. Falha ao
        // observar não pode virar erro depois de gravado.
        let estado = credenciais_provedor::alvo_do_provedor(provedor, autenticacao)
            .and_then(|alvo| credenciais::observar(alvo_cofre.cofre(), &alvo, false).ok());
        Ok(CredencialDoProvedorGravada {
            relato: codigo_relato_gravacao(relato),
            estado,
        })
    })
}

/// Resposta da gravação da chave do provedor: relato estável + estado relido.
#[derive(Debug, Clone, Copy, serde::Serialize)]
pub struct CredencialDoProvedorGravada {
    /// `gravado` | `substituido` | `ja_gravada` — nunca o valor.
    pub relato: &'static str,
    /// Estado relido do cofre; `None` quando a leitura falhou (não é falha da
    /// escrita).
    pub estado: Option<credenciais::EstadoCredencial>,
}

fn codigo_relato_gravacao(relato: credenciais_gravacao::RelatoGravacao) -> &'static str {
    match relato {
        credenciais_gravacao::RelatoGravacao::Gravado => "gravado",
        credenciais_gravacao::RelatoGravacao::Substituido => "substituido",
        credenciais_gravacao::RelatoGravacao::JaGravada => "ja_gravada",
    }
}

/// Código estável da recusa, para a tela escolher o texto sem receber detalhe
/// técnico que não pode traduzir.
fn codigo_falha_gravacao_provedor(falha: credenciais_provedor::FalhaChaveProvedor) -> String {
    use credenciais_provedor::FalhaChaveProvedor as Falha;
    match falha {
        Falha::SemAlvo => "sem_alvo".to_owned(),
        Falha::Gravacao(credenciais_gravacao::FalhaGravacao::Recusada(motivo)) => {
            format!("valor_{motivo}")
        }
        Falha::Gravacao(credenciais_gravacao::FalhaGravacao::Cofre(_)) => {
            "cofre_indisponivel".to_owned()
        }
        Falha::Gravacao(credenciais_gravacao::FalhaGravacao::Backup) => {
            "copia_nao_confirmada".to_owned()
        }
        Falha::Gravacao(credenciais_gravacao::FalhaGravacao::Verificacao) => {
            "nao_confirmada".to_owned()
        }
        Falha::Gravacao(credenciais_gravacao::FalhaGravacao::EstadoIncerto) => {
            "estado_incerto".to_owned()
        }
    }
}

/// Promove a cópia confirmada da credencial Cloud ao alvo principal (#2087,
/// S04-ab).
///
/// O caminho único é `credenciais_recuperacao::recuperar`: ele recusa cofre
/// indisponível, nunca passa por cima de credencial viva e confirma por
/// releitura. A casca só entrega o cofre do alvo; o resultado volta como a
/// **vista repintada**, sem segredo e sem relato técnico para a tela.
#[tauri::command]
pub fn setup_credenciais_restaurar() -> Result<credenciais_vista::Vista, String> {
    com_cofre_do_alvo(|alvo| {
        let destino = nuvem_persistencia::alvo();
        credenciais_recuperacao::recuperar(alvo.cofre_mut(), &destino)
            .map_err(|e| e.to_string())?;
        Ok(credenciais_vista::vista_da_sessao_recuperavel_com_modo(
            alvo.cofre(),
            alvo.origem() == cofre_servico::OrigemCofre::AlternativaPropria,
            &destino,
            setup::modo_de_inicio(),
            agora_segundos(),
        ))
    })
}

/// Cofre do alvo, um por processo (#2087, S04-j).
///
/// A fábrica (`cofre_servico::cofre_do_alvo`) escolhe entre o chaveiro do SO e
/// a alternativa criptografada própria; sem chaveiro, o alvo nasce com o
/// `CofreArquivo` **bloqueado** — nunca texto aberto nem `.env`. Guardar o alvo
/// (e não o cofre solto) preserva a origem para a tela e mantém a alternativa
/// aberta entre comandos, sem reler a senha a cada consulta.
static COFRE_DO_ALVO: std::sync::Mutex<Option<cofre_servico::CofreDoAlvo>> =
    std::sync::Mutex::new(None);

/// Envenenar o mutex não pode derrubar a tela: o pior caso é reconstruir o
/// alvo (a alternativa voltaria bloqueada, nunca aberta por engano).
fn com_cofre_do_alvo<T>(f: impl FnOnce(&mut cofre_servico::CofreDoAlvo) -> T) -> T {
    let mut guard = COFRE_DO_ALVO.lock().unwrap_or_else(|e| e.into_inner());
    let alvo = guard.get_or_insert_with(|| {
        cofre_servico::cofre_do_alvo(dir_do_produto().join("cofre-de-credenciais.bin"))
    });
    f(alvo)
}

/// Executa o desbloqueio gráfico do chaveiro do SO (#2087, S04-y).
///
/// O cofre do alvo decide: no chaveiro do sistema pede o diálogo e relê o
/// estado vivo; na alternativa própria nada é pedido (o desbloqueio é por
/// senha) e a vista volta com `alternativa = true`. Nenhum segredo atravessa a
/// IPC — a resposta é `{resultado, vista}`, como no core.
#[tauri::command]
pub fn setup_credenciais_desbloquear_so() -> credenciais_desbloqueio::Resposta {
    com_cofre_do_alvo(|alvo| {
        let destino = nuvem_persistencia::alvo();
        alvo.desbloquear_grafico_com_modo(&destino, agora_segundos(), setup::modo_de_inicio())
    })
}

/// Abre a alternativa criptografada própria com a senha digitada na tela
/// (#2087, S04-j).
///
/// A senha é **transitória**: entra por argumento, não é gravada, não volta na
/// vista e é zerada da memória antes do retorno. Só a alternativa aceita senha;
/// no chaveiro do SO o core responde `nao_se_aplica` sem alterar estado. Senha
/// errada, arquivo ilegível ou diretório do cofre que não pode ser restrito ao
/// dono recusam com código estável, sem escrita e sem descartar um cofre já
/// aberto neste processo.
#[tauri::command]
pub fn setup_credenciais_desbloquear(senha: String) -> Result<credenciais_vista::Vista, String> {
    // `String` do IPC vira vetor zerável: `String::clear` não apaga os bytes,
    // e a senha não pode ficar na memória até o alocador reaproveitá-la.
    let mut bytes = senha.into_bytes();
    let saida = com_cofre_do_alvo(|alvo| {
        let senha = std::str::from_utf8(&bytes).map_err(|_| "senha_invalida".to_string())?;
        alvo.desbloquear_com_senha(senha).map_err(|falha| {
            match falha {
                cofre_servico::DesbloqueioDaAlternativa::NaoSeAplica => "nao_se_aplica",
                cofre_servico::DesbloqueioDaAlternativa::SenhaIncorreta => "senha_incorreta",
                cofre_servico::DesbloqueioDaAlternativa::ArquivoIlegivel => "arquivo_ilegivel",
                cofre_servico::DesbloqueioDaAlternativa::DiretorioInvalido => "diretorio_invalido",
            }
            .to_string()
        })?;
        Ok(credenciais_vista::vista_da_sessao_recuperavel(
            alvo.cofre(),
            alvo.origem() == cofre_servico::OrigemCofre::AlternativaPropria,
            &nuvem_persistencia::alvo(),
            agora_segundos(),
        ))
    });
    bytes.fill(0);
    saida
}

/// Vista da migracao das chaves de provedor do `config.yml` legado (#2087,
/// S04-n).
///
/// A tela so precisa saber o que aconteceu; nenhum nome de chave nem valor
/// atravessa a IPC — `gravados`/`ja_presentes` listam provedores, nao segredos.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(tag = "estado", rename_all = "snake_case")]
pub enum MigracaoLegado {
    /// Nao havia chave de provedor no arquivo (ou o arquivo nao existe).
    SemLegado,
    /// As chaves estao no cofre e o arquivo foi reescrito e conferido.
    Migrado {
        gravados: Vec<String>,
        ja_presentes: Vec<String>,
    },
    /// O `config.yml` da pasta e de OUTRA instalacao: nada foi migrado e o
    /// arquivo dele continua intacto (#2087, S04-ad).
    ConfigAlheia { versao: String },
}

impl MigracaoLegado {
    fn de(resultado: ResultadoInicio) -> Self {
        match resultado {
            ResultadoInicio::SemLegado => MigracaoLegado::SemLegado,
            ResultadoInicio::Migrado(resumo) => MigracaoLegado::Migrado {
                gravados: resumo.gravados,
                ja_presentes: resumo.ja_presentes,
            },
            ResultadoInicio::ConfigAlheia { versao } => MigracaoLegado::ConfigAlheia { versao },
        }
    }
}

/// Migra, no inicio do Setup, as chaves de provedor do `config.yml` legado para
/// o cofre do alvo (#2087, S04-n).
///
/// O arquivo lido e **o que o runtime le**: `dir_do_produto()` e o mesmo
/// `ConfigLoader::default_config_dir()` do sidecar `garra start` (respeita
/// `GARRAIA_CONFIG_DIR` e o legado `~/.garraia`). A tela nao manda caminho:
/// migrar de outro arquivo deixaria a chave no lugar onde o gateway nao le e o
/// usuario sem credencial.
///
/// Recusa nao toca no arquivo: cofre bloqueado, `api_key` ambigua ou formato
/// fora da convencao abortam com a mensagem do core, sem segredo nela. Migrar
/// de novo depois de desbloquear e seguro — a segunda passada ve as linhas ja
/// removidas e devolve `SemLegado`.
#[tauri::command]
pub fn setup_credenciais_migrar_legado() -> Result<MigracaoLegado, String> {
    let dir = dir_do_produto();
    let caminho = dir.join("config.yml");
    // O `config.yml` da pasta padrao pode ser de OUTRA instalacao: um gateway
    // de fora de pe (#1824) le e grava esse mesmo arquivo. Migrar as chaves
    // dele para o cofre deste app apagaria a credencial do outro Garra — a
    // passada recusa antes de tocar em qualquer coisa (#2087, S04-ad).
    let externo = crate::gateway::externo_efetivo(&dir);
    com_cofre_do_alvo(|alvo| {
        migrar_todos_no_inicio(&caminho, alvo.cofre_mut(), externo.as_deref())
            .map(MigracaoLegado::de)
            .map_err(|e| e.to_string())
    })
}

/// Vista dos três diretórios do Setup (#2085, S02) — só leitura.
///
/// A origem da instalação vem das mesmas observações do pré-voo
/// (`sonda::dicas_do_sistema` + `classificar`); sonda que falha vira
/// `Origem::Desconhecida`, nunca "instalação direta" sem prova — a vista
/// então não promete campo nenhum. O core decide fixação e validação; aqui só
/// se entrega o que ele devolve.
#[tauri::command]
pub fn setup_diretorios_vista() -> Result<diretorios_vista::Vista, String> {
    let dir = dir_do_produto();
    let escolhas = escolhas_ler_em(&dir)?;
    let plataforma = garraia_desktop_core::locate::Platform::current();
    let exe = std::env::current_exe().map_err(|e| format!("executavel atual: {e}"))?;
    let origem = match sonda::dicas_do_sistema(plataforma, &exe, "garraia") {
        Ok(dicas) => garraia_desktop_core::instalacao::classificar(plataforma, &exe, &dicas),
        Err(_) => garraia_desktop_core::instalacao::Origem::Desconhecida,
    };
    let dirs = escolhas
        .as_ref()
        .map(|e| Diretorios::de_escolhas(&e.destino));
    Ok(diretorios_vista::vista(origem, dirs.as_ref()))
}

#[tauri::command]
pub fn setup_nuvem_iniciar(base: String, state: String, desafio: String) -> Result<String, Vista> {
    let agora = agora_segundos();
    com_sessao(|sessao| sessao.iniciar(&base, &state, &desafio, agora))
}

#[tauri::command]
pub fn setup_nuvem_retorno(consulta: String) -> Result<Vista, Vista> {
    let agora = agora_segundos();
    com_sessao(|sessao| sessao.retorno(&consulta, agora))
}

#[tauri::command]
pub fn setup_nuvem_vincular(
    contrato: u32,
    conta: String,
    instancia: String,
    modelos: Vec<String>,
) -> Result<Vista, Vista> {
    let autorizacao = Autorizacao {
        contrato,
        conta,
        instancia,
        modelos,
    };
    com_sessao(|sessao| sessao.vincular(autorizacao))
}

/// Confirma a troca para outra instância da mesma conta usando a autorização
/// que a sessão guardou quando o vínculo foi recusado por
/// `outra_instancia_exige_confirmacao` (#2090). A tela não precisa reenviar
/// conta/instância/modelos: o gesto confirma exatamente o que foi recusado.
/// É o **único** caminho de confirmação exposto à tela (#2267): não existe
/// comando que aceite `OutraInstanciaConfirmada` sem recusa prévia, então a
/// confirmação nunca é só uma afirmação da webview.
#[tauri::command]
pub fn setup_nuvem_confirmar() -> Result<Vista, Vista> {
    com_sessao(|sessao| sessao.confirmar_pendente())
}

/// Conclui o vínculo Cloud: prova a sessão e grava no cofre (#2090, S105/S106).
///
/// A casca entrega só o cofre do alvo; a identidade a provar (instância e
/// modelo) sai da autorização que o serviço devolveu — não de parâmetros da
/// webview, que não tem esse dado e não pode escolher o que "prova" a sessão.
/// Quem decide que só sessão provada persiste é o core
/// (`Sessao::concluir_da_autorizacao`). Sem esta conclusão, a conta ficava
/// `AguardandoConta` para sempre e reabrir o aplicativo perdia o vínculo.
#[tauri::command]
pub fn setup_nuvem_concluir() -> Vista {
    com_cofre_do_alvo(|alvo| com_sessao(|sessao| sessao.concluir_da_autorizacao(alvo.cofre_mut())))
}

/// Renova a sessão Cloud e regrava o prazo no cofre (#2090, S108).
///
/// A tela mostra o prazo que a vista carrega e oferece o gesto; quem decide se
/// pode renovar é o core (`Sessao::renovar_no_cofre`): só sessão conectada e
/// persistível renova, e cofre indisponível recusa **antes** de estender
/// qualquer coisa. A recusa volta como código estável — a tela relê o estado
/// real em vez de anunciar uma sessão estendida que não foi gravada.
#[tauri::command]
pub fn setup_nuvem_renovar() -> Result<Vista, String> {
    com_cofre_do_alvo(|alvo| {
        com_sessao(
            |sessao| match sessao.renovar_no_cofre(agora_segundos(), alvo.cofre_mut()) {
                Ok(vista) => Ok(vista),
                Err(nuvem_persistencia::ErroSessao::Cofre(_)) => {
                    Err("cofre_indisponivel".to_string())
                }
                Err(_) => Err("sessao_nao_renovavel".to_string()),
            },
        )
    })
}

#[tauri::command]
pub fn setup_nuvem_cancelar() -> Vista {
    com_sessao(|sessao| sessao.cancelar())
}

/// Logout / troca de conta do Garra Cloud (#2090, #2087 S04-l).
///
/// Encerra a conexão e invalida um login pendente: o retorno do navegador que
/// chegar depois é descartado e a tela volta a "desconectado". Passa o cofre do
/// alvo para que a cópia **persistida** da sessão também saia — sem isso o app
/// restauraria a sessão no próximo boot (`nuvem_restauracao`), como se o
/// logout não tivesse acontecido. Só o alvo `nuvem_sessao` é apagado; chave de
/// provedor e tokens de canal ficam intactos.
///
/// A ordem dos locks é sempre cofre → sessão (aqui é o único comando que usa
/// os dois), então não há ciclo com os comandos que travam apenas um.
#[tauri::command]
pub fn setup_nuvem_desconectar() -> Vista {
    com_cofre_do_alvo(|alvo| com_sessao(|sessao| sessao.logout(alvo.cofre_mut())))
}

/// Prazo do retorno do navegador. Curto o bastante para o usuário ver a falha
/// e recomeçar; longo o bastante para senha, 2FA e troca de conta.
const PRAZO_LOGIN: std::time::Duration = std::time::Duration::from_secs(300);

/// Abre a URL no navegador do sistema, sem esperar o processo terminar.
///
/// Não usa o plugin de shell: a URL é do retorno local e não precisa de
/// permissão de execução na webview. Falha aqui vira `navegador_indisponivel`
/// no core, com ação de abrir o link à mão.
fn abrir_navegador(url: &str) -> std::io::Result<()> {
    #[cfg(target_os = "linux")]
    let mut comando = {
        let mut c = std::process::Command::new("xdg-open");
        c.arg(url);
        c
    };
    #[cfg(target_os = "macos")]
    let mut comando = {
        let mut c = std::process::Command::new("open");
        c.arg(url);
        c
    };
    // Sem `cmd /C start`: o `cmd` interpreta `&` como separador de comando,
    // e a URL de autorização sempre tem `&` na consulta — ela chegaria cortada
    // ao navegador, e o resto viraria comando. O `FileProtocolHandler` recebe
    // a URL como argumento, sem shell no caminho.
    #[cfg(target_os = "windows")]
    let mut comando = {
        let mut c = std::process::Command::new("rundll32");
        c.args(["url.dll,FileProtocolHandler", url]);
        c
    };
    // O abridor (`xdg-open`/`open`/`rundll32`) termina logo depois de
    // entregar a URL; sem `wait` ele ficaria zumbi a cada login no Linux/macOS.
    // Uma thread curta colhe o processo sem prender o retorno do comando.
    let mut filho = comando.spawn()?;
    std::thread::spawn(move || {
        let _ = filho.wait();
    });
    Ok(())
}

/// Login Cloud completo na casca: abre a porta de retorno, entrega a URL ao
/// navegador e espera o retorno **fora** do mutex da sessão, para o botão
/// "cancelar" continuar respondendo. O retorno aceito chega como
/// `AguardandoConta`; conectar exige a troca do código e a prova de sessão.
#[tauri::command]
pub async fn setup_nuvem_login(
    base: String,
    state: String,
    verifier: String,
) -> Result<Vista, Vista> {
    // O verifier é segredo do PKCE: zerado ao sair do comando (#2267).
    let verifier = garraia_desktop_core::provedor::Zeroizing::new(verifier);
    let fluxo = nuvem_fluxo::preparar(&base, &state, &verifier, agora_segundos())
        .map_err(|e| nuvem_login::vista_de_erro_fluxo(&e))?;
    // O `Fluxo` guarda a própria cópia zerada: esta não espera o navegador.
    drop(verifier);
    // Reserva antes de esperar: "cancelar" (ou outro login) durante a espera
    // invalida a reserva, e o retorno que chegar depois é descartado.
    // Toda saída sem retorno adotável devolve a reserva: sem isso a sessão
    // ficaria "aguardando navegador" para sempre depois de uma falha.
    let reserva = com_sessao(|sessao| sessao.reservar_login());
    let espera = tauri::async_runtime::spawn_blocking(move || {
        // Navegador que não abre não encerra o login: a tela lê o link por
        // `setup_nuvem_estado` enquanto a porta de retorno segue aberta.
        let ao_falhar = |vista| com_sessao(|sessao| sessao.oferecer_link(reserva, vista));
        nuvem_login::abrir_no_navegador(fluxo, abrir_navegador, ao_falhar, PRAZO_LOGIN)
    })
    .await;
    let conexao = match espera {
        Ok(Ok(conexao)) => conexao,
        Ok(Err(vista)) => {
            com_sessao(|sessao| sessao.liberar_reserva(reserva));
            return Err(vista);
        }
        Err(erro) => {
            eprintln!("[setup] login Cloud: a espera do navegador terminou sem resultado: {erro}");
            com_sessao(|sessao| sessao.liberar_reserva(reserva));
            return Err(Vista::de(nuvem::Estado::Desconectado, None));
        }
    };
    com_sessao(|sessao| sessao.adotar_reservado(reserva, conexao))
}

// ---------------------------------------------------------------------------
// Canais: validação real do token do bot do Telegram (#2091, S08)
// ---------------------------------------------------------------------------

/// Transporte real do `getMe`. A decisão do que a resposta prova continua no
/// core ([`canais::verificar_bot`]); aqui só há rede e a garantia de que a
/// mensagem de erro **não** carrega a URL — a URL do `getMe` contém o token.
struct TelegramHttp;

impl TelegramHttp {
    /// Mensagem fixa por classe de falha: nunca `Error::to_string()`, que
    /// inclui a URL com o token.
    fn sem_token(erro: &reqwest::Error) -> String {
        if erro.is_timeout() {
            "o Telegram nao respondeu a tempo".to_owned()
        } else if erro.is_connect() {
            "nao foi possivel conectar ao Telegram (rede/DNS/TLS)".to_owned()
        } else {
            "a consulta ao Telegram falhou antes da resposta".to_owned()
        }
    }
}

impl canais::TransporteTelegram for TelegramHttp {
    fn obter(&self, url: &str) -> Result<(u16, String), String> {
        let cliente = reqwest::blocking::Client::builder()
            .timeout(std::time::Duration::from_secs(15))
            .user_agent(concat!("garra-desktop/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|_| "nao foi possivel preparar a consulta ao Telegram".to_owned())?;
        let resposta = cliente
            .get(url)
            .send()
            .map_err(|e| TelegramHttp::sem_token(&e))?;
        let status = resposta.status().as_u16();
        let corpo = resposta
            .text()
            .map_err(|_| "a resposta do Telegram veio ilegivel".to_owned())?;
        Ok((status, corpo))
    }
}

/// O bot confirmado pelo `getMe`, como a tela precisa exibir.
#[derive(Debug, Clone, serde::Serialize)]
pub struct BotDoToken {
    pub id: i64,
    /// `username` sem `@`.
    pub usuario: String,
}

/// Valida o token digitado contra o `getMe` real (#2091, S08).
///
/// Só devolve o bot quando a resposta é do **mesmo** bot que o token declara
/// — proxy ou bot de terceiro não passam. Nenhum token é gravado aqui.
#[tauri::command]
pub async fn setup_canais_verificar_telegram(token: String) -> Result<BotDoToken, String> {
    let tarefa =
        tauri::async_runtime::spawn_blocking(move || canais::verificar_bot(&token, &TelegramHttp));
    let resultado = tarefa
        .await
        .map_err(|_| "a verificacao do token foi interrompida".to_owned())?;
    resultado
        .map(|bot| BotDoToken {
            id: bot.id,
            usuario: bot.usuario,
        })
        .map_err(|e| e.to_string())
}

/// Estado da associação do Telegram **já persistida** (#2091, S28).
///
/// A tela abre sabendo se já há dono — sem parear de novo e sem herdar acesso
/// de documento ilegível: `recomecar` (com motivo) manda refazer o pareamento.
/// Só leitura: não grava, não abre canal, não devolve o código (que nunca vai
/// ao disco).
#[tauri::command]
pub fn setup_canais_associacao_estado() -> EstadoDaAssociacao {
    associacao_estado_em(&dir_do_produto())
}

/// Versão testável sem subir o Tauri: recebe o diretório em vez de resolvê-lo.
pub fn associacao_estado_em(dir: &Path) -> EstadoDaAssociacao {
    estado_da_associacao(dir)
}

// ── Pareamento do Telegram na casca (#2087, S04-u) ─────────────────────────

/// Sessão de pareamento em andamento neste processo.
///
/// Token e código ficam **só aqui**, em memória: nenhum dos dois é gravado em
/// disco nem volta para a webview (a vista leva o link, que é para abrir, não
/// para logar). Reiniciar o Setup exige parear de novo — mesma regra do
/// registro de convites do teste de conversa.
static PAREAMENTO: std::sync::Mutex<Option<SessaoDePareamento>> = std::sync::Mutex::new(None);

fn com_pareamento<T>(f: impl FnOnce(&mut Option<SessaoDePareamento>) -> T) -> T {
    let mut guard = PAREAMENTO.lock().unwrap_or_else(|e| e.into_inner());
    f(&mut guard)
}

/// O que a tela recebe depois de um pulso: a vista do contrato mais os códigos
/// estáveis que decidem o aviso.
#[derive(Debug, serde::Serialize)]
pub struct PulsoDaPareamento {
    pub guia: GuiaDaAssociacao,
    /// `"nao_aplicavel" | "gravada" | "falhou"`.
    pub persistencia: &'static str,
    /// `"rede" | "status" | "formato" | "recusado"` quando o lote não veio.
    pub falha_de_leitura: Option<&'static str>,
    /// O código morreu (prazo/tentativas) ou já tem dono: a tela para o pulso.
    pub terminada: bool,
}

/// Valida o token pelo `getMe`, abre a espera por um código novo e devolve o
/// guia (link com o código, prazo e tentativas). Só o guia é entregue.
fn subir_pareamento(token: &str) -> Result<GuiaDaAssociacao, String> {
    let bot = canais::verificar_bot(token, &TelegramHttp).map_err(|e| e.to_string())?;
    // A entropia é da casca; o contrato valida formato e prazo.
    let codigo = Uuid::new_v4().simple().to_string();
    let agora = agora_segundos();
    let sessao = SessaoDePareamento::iniciar(token, bot, &codigo, agora)
        .map_err(|_| "nao foi possivel preparar o pareamento".to_owned())?;
    let guia = sessao.guia(agora);
    com_pareamento(|atual| *atual = Some(sessao));
    Ok(guia)
}

/// Uma passada de `getUpdates` na sessão corrente.
///
/// Sem sessão é erro de uso da tela, não rede. Código já morto não consulta o
/// Telegram: devolve a vista terminal para a tela parar o intervalo.
fn um_pulso() -> Result<PulsoDaPareamento, String> {
    let dir = dir_do_produto();
    com_pareamento(|atual| {
        let sessao = atual
            .as_mut()
            .ok_or_else(|| "nao ha pareamento do Telegram em andamento".to_owned())?;
        let agora = agora_segundos();
        if sessao.terminada(agora) {
            // Codigo morto nao precisa mais do token: libera nesta passada,
            // mesmo que nenhum pulso anterior tenha visto o fim.
            sessao.encerrar();
            return Ok(PulsoDaPareamento {
                guia: sessao.guia(agora),
                persistencia: canais_associacao_sessao::codigo_de_persistencia(
                    &Persistencia::NaoAplicavel,
                ),
                falha_de_leitura: None,
                terminada: true,
            });
        }
        let passo = sessao.pulsar(&TelegramHttp, &dir, agora);
        Ok(PulsoDaPareamento {
            guia: passo.guia,
            persistencia: canais_associacao_sessao::codigo_de_persistencia(&passo.persistencia),
            falha_de_leitura: passo.falha_de_leitura,
            terminada: sessao.terminada(agora),
        })
    })
}

#[tauri::command]
pub async fn setup_canais_telegram_parear(token: String) -> Result<GuiaDaAssociacao, String> {
    let tarefa = tauri::async_runtime::spawn_blocking(move || subir_pareamento(&token));
    tarefa
        .await
        .map_err(|_| "o pareamento do Telegram foi interrompido".to_owned())?
}

#[tauri::command]
pub async fn setup_canais_telegram_pulsar() -> Result<PulsoDaPareamento, String> {
    let tarefa = tauri::async_runtime::spawn_blocking(um_pulso);
    tarefa
        .await
        .map_err(|_| "a consulta do pareamento foi interrompida".to_owned())?
}

/// Cancela a espera a pedido da pessoa: encerra a sessao, libera o token do
/// bot e devolve a vista terminal (`motivo = "cancelado"`). Sem sessao e erro
/// de uso da tela, como o pulso.
fn cancelar_pareamento() -> Result<GuiaDaAssociacao, String> {
    com_pareamento(|atual| {
        let sessao = atual
            .as_mut()
            .ok_or_else(|| "nao ha pareamento do Telegram em andamento".to_owned())?;
        sessao.cancelar();
        Ok(sessao.guia(agora_segundos()))
    })
}

#[tauri::command]
pub async fn setup_canais_telegram_cancelar() -> Result<GuiaDaAssociacao, String> {
    let tarefa = tauri::async_runtime::spawn_blocking(cancelar_pareamento);
    tarefa
        .await
        .map_err(|_| "o cancelamento do pareamento foi interrompido".to_owned())?
}

// ── Teste de conversa (#2092, S09) ──────────────────────────────────────────

/// Convites emitidos neste processo, por id. A prova vale uma vez; guardar o
/// registro aqui (e nao no disco) significa que reiniciar o Setup exige um
/// teste novo — resposta antiga nao conclui nada.
static CONVITES: std::sync::Mutex<Option<conversa::RegistroConvites>> = std::sync::Mutex::new(None);

fn convites<T>(f: impl FnOnce(&mut conversa::RegistroConvites) -> T) -> T {
    let mut guard = CONVITES.lock().unwrap_or_else(|e| e.into_inner());
    f(guard.get_or_insert_with(conversa::RegistroConvites::novo))
}

/// Convite de teste pronto para a tela: o id vai na mensagem que a pessoa
/// envia ao Garra pelo canal escolhido.
#[derive(Debug, serde::Serialize)]
pub struct ConviteSetup {
    /// Identificador do teste (prefixo + 32 hex).
    pub id: String,
    /// Quando foi emitido (segundos desde a epoch).
    pub emitido_em: u64,
}

/// Emite um identificador de teste novo para o canal escolhido.
///
/// Recusa sem escolhas gravadas e sem canal externo: no chat do app a conversa
/// e validada pelo proprio fluxo, nao por mensagem externa.
pub fn conversa_iniciar_em(dir: &Path, agora: u64) -> Result<ConviteSetup, String> {
    let escolhas = escolhas_ler_em(dir)?
        .ok_or_else(|| "o Setup ainda nao tem escolhas gravadas".to_string())?;
    if escolhas.canal == garraia_desktop_core::setup::Canal::Nenhum {
        return Err("o Setup nao escolheu canal externo; use o chat do app".to_string());
    }
    // A entropia e da casca (uuid v4); o core so valida o formato.
    let id = format!("{}{}", conversa::PREFIXO_ID, Uuid::new_v4().simple());
    let convite = convites(|r| r.emitir(&id, agora))
        .map_err(|e| format!("emitir o identificador do teste: {e:?}"))?;
    Ok(ConviteSetup {
        id: convite.id,
        emitido_em: convite.emitido_em,
    })
}

#[tauri::command]
pub fn setup_conversa_convidar() -> Result<ConviteSetup, String> {
    conversa_iniciar_em(&dir_do_produto(), agora_segundos())
}

/// Resultado do teste de conversa: o checkpoint ja com a etapa validada (ou o
/// motivo tipado da recusa, sem gravar nada).
#[derive(Debug, serde::Serialize)]
pub struct ResultadoConversa {
    /// Checkpoint persistido apos o aceite.
    pub checkpoint: CheckpointSetup,
    /// Canal provado.
    pub canal: String,
}

/// Valida a evidência do teste de conversa e persiste o checkpoint.
///
/// Regras que a casca **nao** decide: o core confere canal, chat autorizado,
/// backend/modelo, versao, identidade da instalacao, revisao da configuracao,
/// validade e eco do identificador (`conversa::verificar`). O chat autorizado
/// **nao e parametro deste comando**: vem do vinculo que este mesmo modulo
/// persistiu depois do pareamento do WhatsApp ou do `/start` do dono (#2092,
/// item 1 da revisao da #2199) — no WhatsApp, com o numero informado ao
/// iniciar o pareamento (ver `persistir_vinculo_do_pareamento`). Sem vinculo
/// gravado o teste recusa. A evidencia tambem **nao vem
/// da tela**: o canal a grava ao observar a resposta, e aqui ela e lida do
/// disco — a webview nao tem como declarar `Entregue` (#2092). Sem evidencia
/// gravada o teste recusa por ausencia. Aqui so se monta o contexto com fatos
/// reais e se grava o checkpoint depois do aceite; recusa nao toca no disco. O
/// convite e consumido apenas no sucesso (uso unico).
pub fn conversa_validar_em(
    dir: &Path,
    versao_programa: &str,
    agora: u64,
) -> Result<ResultadoConversa, String> {
    let escolhas = escolhas_ler_em(dir)?
        .ok_or_else(|| "o Setup ainda nao tem escolhas gravadas".to_string())?;
    let vinculo = vinculo_ler_em(dir)?.ok_or_else(|| {
        "o Setup nao tem vinculo do canal gravado; refaca o pareamento antes do teste".to_string()
    })?;
    let evidencia = evidencia_ler_em(dir)?.ok_or_else(|| {
        "o canal ainda nao observou a resposta do teste; envie a mensagem com o identificador e aguarde a resposta".to_string()
    })?;
    let ev = evidencia.para_conversa();

    let instalacao = selo::identidade_com(dir, &Uuid::new_v4().simple().to_string())
        .map_err(|e| format!("identidade da instalacao: {e}"))?;
    let ctx = conversa::contexto_para_teste_do_vinculo_gravado(
        &escolhas,
        &vinculo,
        &instalacao,
        versao_programa,
        agora,
    )
    .map_err(|e| format!("contexto do teste de conversa: {e:?}"))?;

    let checkpoint = checkpoint_ler_em(dir)?;
    let mut setup = match checkpoint {
        Some(cp) => Setup::retomar(cp).map_err(|e| format!("retomar o checkpoint: {e}"))?,
        None => Setup::novo(escolhas.intencao),
    };
    if matches!(
        setup.estado(Etapa::TesteConversa),
        EstadoEtapa::NaoIniciado | EstadoEtapa::Falhou | EstadoEtapa::Cancelado
    ) {
        setup
            .iniciar(Etapa::TesteConversa)
            .map_err(|e| format!("iniciar o teste de conversa: {e}"))?;
    }
    setup
        .validar_teste_conversa(&ev, &ctx)
        .map_err(|e| format!("teste de conversa nao provado: {e}"))?;
    // Uso unico: so consome depois de a evidencia valer.
    convites(|r| r.consumir(&ev.id_teste, agora))
        .map_err(|e| format!("consumir o identificador do teste: {e:?}"))?;
    let novo = setup.checkpoint();
    checkpoint_gravar_em(dir, &novo)?;
    Ok(ResultadoConversa {
        checkpoint: novo,
        canal: format!("{:?}", ev.canal).to_lowercase(),
    })
}

/// Comando da tela: valida a evidência que o canal gravou, com a versão que o
/// gateway reporta.
///
/// Versao desconhecida recusa: sem ela a evidencia nao se amarra ao programa
/// que executou o teste, e "sem versao" nao pode passar por "mesma versao".
/// Nem o chat autorizado nem o desfecho sao parametros da tela: o chat sai do
/// vinculo persistido e a evidencia do arquivo que o canal gravou (#2092).
#[tauri::command]
pub async fn setup_conversa_validar() -> Result<ResultadoConversa, String> {
    let saude = crate::onboarding::gateway_saude().await;
    let versao = saude.versao.ok_or_else(|| {
        "o gateway nao respondeu com a versao; teste de conversa recusado".to_string()
    })?;
    let dir = dir_do_produto();
    conversa_validar_em(&dir, &versao, agora_segundos())
}

// ── WhatsApp na tela de canais (#2091, S89) ─────────────────────────────────

/// Persiste o chat autorizado depois do `done` do pareamento (#2092).
///
/// O `done` do sidecar e o fato que autoriza o chat do WhatsApp: quando ele
/// fecha, o vinculo vai para o disco, e o teste de conversa le de la — a tela
/// nao escolhe o chat **na hora do teste**. Limite conhecido: o numero gravado
/// e o que foi informado na tela ao iniciar o pareamento
/// (`setup_canais_whatsapp_iniciar`), e o `done` nao traz numero para
/// conferir; o vinculo nasce na tela e so fica fora do alcance dela depois de
/// persistido. Falha de escrita nao vira vinculo: o teste recusara por
/// ausencia em vez de aceitar um chat de fora.
fn persistir_vinculo_do_pareamento(v: &canais_pareamento::Vinculo) {
    use garraia_desktop_core::onboarding::FaseQr;

    if !matches!(v.fase(), FaseQr::Concluido) {
        return;
    }
    let Some(chat) = v.situacao().chat_vinculado() else {
        return;
    };
    match VinculoGravado::novo(Canal::Whatsapp, chat) {
        Ok(vinculo) => {
            if let Err(e) = vinculo_gravar_em(&dir_do_produto(), &vinculo) {
                eprintln!("Setup: {e}");
            }
        }
        Err(e) => eprintln!("Setup: vinculo recusado: {e}"),
    }
}

/// Evento com cada linha NDJSON crua do sidecar de pareamento.
const EVENTO_WA_NDJSON: &str = "setup://wa-ndjson";
/// Evento com o snapshot do vínculo (fase/códigos/QR) pronto para desenho.
const EVENTO_WA_ESTADO: &str = "setup://wa-estado";
/// Evento de fim do processo de pareamento (`code`).
const EVENTO_WA_FIM: &str = "setup://wa-fim";

/// Estado gerenciado do pareamento de canais no Setup.
///
/// O vínculo é do core (puro, testado no CI); aqui só ficam o processo vivo e
/// o snapshot compartilhado com as chamadas seguintes da mesma janela.
#[derive(Default)]
pub struct SetupState {
    pareamento: std::sync::Mutex<Option<tauri_plugin_shell::process::CommandChild>>,
    vinculo: std::sync::Mutex<Option<canais_pareamento::Vinculo>>,
    /// Numero do ultimo sidecar de pareamento lancado. Dois processos podem
    /// coexistir (o "Iniciar" de novo sobe o novo antes de o antigo sair); o
    /// vinculo so aceita linhas e fim da geracao corrente.
    geracao: std::sync::atomic::AtomicU64,
}

/// Só a janela do Setup pareia: no Tauri v2 todo comando do app vale para
/// toda janela local, e parear a partir de outra tela abriria uma ponte com
/// a sessão de outra conta (mesma revisão do #1821/#1824 no assistente).
fn so_da_janela_do_setup(window: &tauri::WebviewWindow) -> Result<(), String> {
    if window.label() == LABEL {
        Ok(())
    } else {
        Err("este comando só roda na tela do Garra Setup".to_string())
    }
}

/// Snapshot atual do vínculo, para a tela se redesenhar ao reabrir. `None`
/// quando nenhum pareamento foi iniciado neste processo.
#[tauri::command]
pub fn setup_canais_whatsapp_estado(app: AppHandle) -> Option<canais_pareamento::Vista> {
    let st = app.state::<SetupState>();
    let guard = st.vinculo.lock().unwrap_or_else(|e| e.into_inner());
    guard.as_ref().map(|v| v.vista())
}

/// Inicia (ou reinicia) o pareamento do WhatsApp na tela do Setup.
///
/// Lança o mesmo sidecar do assistente (`garra whatsapp link --machine`) e
/// mantém o processo e o vínculo no estado gerenciado. Cada linha é emitida
/// como `setup://wa-ndjson` (texto/log e matriz) e o snapshot como
/// `setup://wa-estado`; o fim chega em `setup://wa-fim`.
#[tauri::command]
pub async fn setup_canais_whatsapp_iniciar(
    app: AppHandle,
    window: tauri::WebviewWindow,
    numero: String,
    modo: String,
    confirmo_externo: Option<bool>,
) -> Result<canais_pareamento::Vista, String> {
    so_da_janela_do_setup(&window)?;
    // A tela pergunta a mesma decisão do assistente (próprio/dedicado). Um
    // valor desconhecido é erro da tela, não escolha silenciosa. O mapa mora
    // no core (`modo_de_codigo`), testado no CI contra `codigo_de_modo`.
    let modo = canais_pareamento::modo_de_codigo(&modo)
        .ok_or_else(|| format!("modo de WhatsApp desconhecido: {modo}"))?;
    // Valida o número ANTES de lançar processo: um erro de digitação não pode
    // abrir um pareamento órfão.
    let mut vinculo = canais_pareamento::Vinculo::novo(&numero, modo)
        .map_err(|e| format!("número inválido: {e}"))?;
    let liberado = crate::onboarding::guardar_config_alheia(
        confirmo_externo,
        garraia_desktop_core::config_alheia::Passo::Pareamento,
    )?;
    let (mut rx, child) = app
        .shell()
        .sidecar("garraia")
        .map_err(|e| format!("sidecar garraia ausente: {e}"))?
        .args(garraia_desktop_core::onboarding::args_pareamento(&liberado))
        .spawn()
        .map_err(|e| format!("falha ao iniciar o pareamento: {e}"))?;
    #[cfg(windows)]
    crate::gateway::contain_in_kill_on_close_job(&child);

    let pid = child.pid();
    let (vista, geracao) = {
        let st = app.state::<SetupState>();
        let mut proc = st.pareamento.lock().unwrap_or_else(|e| e.into_inner());
        // Contador proprio, e nao o pid: o sistema reaproveita pid. Sorteado
        // com o lock do processo na mao, que fica preso ate o vinculo ser
        // gravado: a ordem do contador e a ordem em que os processos viram o
        // corrente, mesmo com dois `iniciar` concorrentes.
        let geracao = st
            .geracao
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            + 1;
        vinculo.iniciar_geracao(geracao);
        if let Some(antigo) = proc.replace(child) {
            let _ = antigo.kill();
        }
        let mut vg = st.vinculo.lock().unwrap_or_else(|e| e.into_inner());
        // Reparear o MESMO número preserva o vínculo já concluído até um novo
        // `done` confirmar; trocar de número começa um vínculo novo.
        let vista = match vg.as_mut() {
            Some(atual) if atual.numero() == vinculo.numero() => {
                // Trocar de modo com o mesmo número não preserva o vínculo:
                // muda a política de acesso que o acompanha. `trocar_modo` é
                // quem decide.
                atual.trocar_modo(vinculo.modo());
                atual.iniciar_geracao(geracao);
                atual.vista()
            }
            _ => {
                let vista = vinculo.vista();
                *vg = Some(vinculo);
                vista
            }
        };
        (vista, geracao)
    };

    let app_ev = app.clone();
    tauri::async_runtime::spawn(async move {
        while let Some(event) = rx.recv().await {
            match event {
                tauri_plugin_shell::process::CommandEvent::Stdout(bytes) => {
                    let Ok(texto) = String::from_utf8(bytes) else {
                        continue;
                    };
                    for linha in texto.split('\n') {
                        let linha = linha.trim();
                        if linha.is_empty() {
                            continue;
                        }
                        let _ = app_ev.emit(EVENTO_WA_NDJSON, linha);
                        let Ok(evento) = serde_json::from_str::<
                            garraia_desktop_core::onboarding::EventoNdjson,
                        >(linha) else {
                            continue;
                        };
                        let st = app_ev.state::<SetupState>();
                        let snapshot = {
                            let mut vg = st.vinculo.lock().unwrap_or_else(|e| e.into_inner());
                            match vg.as_mut() {
                                Some(v) => match v.aplicar_da_geracao(geracao, &evento) {
                                    Ok(()) => {
                                        persistir_vinculo_do_pareamento(v);
                                        Some(v.vista())
                                    }
                                    // Evento atrasado, de processo antigo ou
                                    // de canal pulado: sem efeito.
                                    Err(_) => None,
                                },
                                None => None,
                            }
                        };
                        if let Some(vista) = snapshot {
                            let _ = app_ev.emit(EVENTO_WA_ESTADO, vista);
                        }
                    }
                }
                tauri_plugin_shell::process::CommandEvent::Terminated(payload) => {
                    let st = app_ev.state::<SetupState>();
                    {
                        let mut proc = st.pareamento.lock().unwrap_or_else(|e| e.into_inner());
                        if proc.as_ref().map(|c| c.pid()) == Some(pid) {
                            *proc = None;
                        }
                    }
                    // So o fim do processo CORRENTE interessa a tela: o de um
                    // processo substituido chegaria com o novo ainda vivo. E
                    // quem morre sem `done` nem `error` para o pareamento no
                    // vinculo — senao `setup_canais_whatsapp_estado` seguiria
                    // dizendo `ativo` para um processo que nao existe.
                    let (corrente, parou) = {
                        let mut vg = st.vinculo.lock().unwrap_or_else(|e| e.into_inner());
                        match vg.as_mut() {
                            Some(v) if v.da_geracao(geracao) => {
                                (true, v.encerrar(geracao).then(|| v.vista()))
                            }
                            _ => (false, None),
                        }
                    };
                    if let Some(vista) = parou {
                        let _ = app_ev.emit(EVENTO_WA_ESTADO, vista);
                    }
                    if corrente {
                        let _ = app_ev.emit(EVENTO_WA_FIM, payload.code);
                    }
                    break;
                }
                _ => {}
            }
        }
    });
    Ok(vista)
}

/// Cancela o pareamento em andamento matando o processo. O vínculo anterior
/// (se já havia um `done`) permanece; a matriz do QR sai da vista.
#[tauri::command]
pub fn setup_canais_whatsapp_cancelar(
    app: AppHandle,
    window: tauri::WebviewWindow,
) -> Result<Option<canais_pareamento::Vista>, String> {
    so_da_janela_do_setup(&window)?;
    let st = app.state::<SetupState>();
    {
        let mut proc = st.pareamento.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(child) = proc.take() {
            let _ = child.kill();
        }
    }
    let mut vg = st.vinculo.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(v) = vg.as_mut() {
        v.cancelar();
        return Ok(Some(v.vista()));
    }
    Ok(None)
}
