use std::collections::HashMap;
use std::path::{Path, PathBuf};

use garraia_common::{Error, Result};
use tracing::info;

use crate::model::{AppConfig, ChannelConfig, McpServerConfig};

pub struct ConfigLoader {
    config_dir: PathBuf,
}

impl ConfigLoader {
    pub fn new() -> Result<Self> {
        let config_dir = Self::default_config_dir();
        Ok(Self { config_dir })
    }

    pub fn default_config_dir() -> PathBuf {
        Self::config_dir_from_env(std::env::var("GARRAIA_CONFIG_DIR").ok())
    }

    /// Onde o provider `openai-codex` (Sign in with ChatGPT) guarda o host id
    /// e as credenciais 0600 de cada conta: `<config_dir>/credentials/openai-codex`.
    /// Uma fonte so para gateway, CLI e servidor MCP.
    pub fn openai_codex_credentials_dir() -> PathBuf {
        Self::default_config_dir()
            .join("credentials")
            .join("openai-codex")
    }

    /// Resolve o config_dir a partir do valor opcional da env, com a guarda
    /// de placeholder (#1620): `GARRAIA_CONFIG_DIR` vindo de um `.env` de
    /// exemplo (`/custom/config/path`) nao pode virar path real — o
    /// `create_dir_all` da arvore morre em `EACCES (os error 13)` opaco e
    /// NENHUM comando roda (o `garra config check` tambem quebra, entao a
    /// deteccao so existir la nao protege a ingestao). Placeholder ou valor
    /// vazio cai no config_dir padrao com `warn!`; valor nao-placeholder e
    /// respeitado (configuracao explicita do usuario).
    fn config_dir_from_env(env_dir: Option<String>) -> PathBuf {
        if let Some(env_dir) = env_dir.filter(|valor| !valor.trim().is_empty()) {
            let candidato = PathBuf::from(env_dir.as_str());
            if crate::check::config_dir_e_placeholder(&candidato) {
                tracing::warn!(
                    "GARRAIA_CONFIG_DIR={} parece placeholder de .env.example; usando o config_dir padrao (rode `garra config check`)",
                    env_dir
                );
            } else {
                return candidato;
            }
        }

        let home_config = dirs::home_dir().map(|h| h.join(".garraia"));
        let xdg_config = dirs::config_dir().map(|c| c.join("garraia"));

        match (xdg_config, home_config) {
            (Some(xdg), Some(home)) => {
                // If XDG exists, prefer it.
                if xdg.exists() {
                    xdg
                }
                // If Home exists (and XDG doesn't), use Home (migration/legacy case).
                else if home.exists() {
                    home
                }
                // If neither exists, prefer XDG for new installs.
                else {
                    xdg
                }
            }
            (Some(xdg), None) => xdg,
            (None, Some(home)) => home,
            (None, None) => PathBuf::from(".garraia"),
        }
    }

    pub fn with_dir(config_dir: impl Into<PathBuf>) -> Self {
        Self {
            config_dir: config_dir.into(),
        }
    }

    pub fn config_dir(&self) -> &Path {
        &self.config_dir
    }

    /// Le o arquivo de config (ou os defaults) **e** aplica a env por cima.
    ///
    /// ADR 0024 (#1329): `GARRAIA_EXECUTION_PROFILE` vence `execution.profile`
    /// e e resolvida aqui, uma vez, com a origem registrada. Valor invalido
    /// e erro de carga — o gateway nao sobe — em vez de cair em `standard`
    /// em silencio. E o unico lugar que aplica a env: `AppConfig::default()`
    /// nunca a le, para os fluxos de teste baseados em `Default` nao
    /// dependerem do ambiente.
    ///
    /// #1261: `GARRAIA_GATEWAY_API_KEY` tambem entra aqui, e so aqui, em
    /// `gateway.api_key_env` — um campo que o serde nunca le nem escreve,
    /// para que um `save()` depois do `load()` nao grave o segredo de env no
    /// `config.yml`.
    pub fn load(&self) -> Result<AppConfig> {
        let mut config = self.load_sem_env()?;
        config
            .execution
            .aplicar_env()
            .map_err(|e| Error::Config(e.to_string()))?;
        config.gateway.api_key_env = crate::auth::gateway_api_key_from_env();
        Ok(config)
    }

    /// [`Self::load`] sem aplicar `GARRAIA_EXECUTION_PROFILE`.
    ///
    /// Para o `garra config check`: um valor invalido na env tem de virar
    /// **Finding** de severidade `Error` no relatorio (com o sumario, as
    /// outras findings e o exit code 2), nao um exit 65 "arquivo nao parseia"
    /// — o arquivo parseia; o que esta errado e o ambiente. O check le a env
    /// por conta propria (`validate_execution`). Todo outro chamador quer
    /// `load`.
    pub fn load_sem_env(&self) -> Result<AppConfig> {
        self.warn_if_legacy_dir_shadowed();
        let yaml_path = self.config_dir.join("config.yml");
        let toml_path = self.config_dir.join("config.toml");

        if yaml_path.exists() {
            info!("loading config from {}", yaml_path.display());
            let contents = std::fs::read_to_string(&yaml_path)?;
            // Um `config.yml` sem conteudo desserializa **com sucesso** para
            // `AppConfig::default()`, e esse e o pior resultado possivel: e a
            // forma exata que uma escrita truncada deixa o arquivo, e o que
            // vinha depois era um `save()` gravando os defaults por cima da
            // config do usuario — e todo gate que morava nela (chaves, canais,
            // credenciais) sumindo em silencio. Arquivo sem conteudo nao e "sem
            // config": e config ilegivel.
            //
            // Dois criterios, porque nenhum cobre o outro. `trim().is_empty()`
            // pega o arquivo em branco, inclusive quando ele tem um TAB, que o
            // YAML nem consegue tokenizar. E `Value::Null` pega o arquivo que
            // sobrou so com comentarios: ele tem bytes, passa pelo `trim`, cai
            // no mesmo `AppConfig::default()` e faria a mesma perda silenciosa
            // de gate. Erro de parse com conteudo de verdade cai fora daqui de
            // proposito: a mensagem do `from_str` abaixo diz linha e coluna, e
            // esta nao diria.
            let sem_conteudo = contents.trim().is_empty()
                || serde_norway::from_str::<serde_norway::Value>(&contents)
                    .map(|v| v.is_null())
                    .unwrap_or(false);
            if sem_conteudo {
                return Err(Error::Config(format!(
                    "{} esta vazio (ou so tem comentarios) — isso costuma ser uma \
                     escrita interrompida, nao uma config valida. Restaure o \
                     arquivo, ou apague-o para que os defaults valham.",
                    yaml_path.display()
                )));
            }
            serde_norway::from_str(&contents)
                .map_err(|e| Error::Config(format!("failed to parse YAML config: {e}")))
        } else if toml_path.exists() {
            info!("loading config from {}", toml_path.display());
            let contents = std::fs::read_to_string(&toml_path)?;
            toml::from_str(&contents)
                .map_err(|e| Error::Config(format!("failed to parse TOML config: {e}")))
        } else {
            info!("no config file found, using defaults");
            Ok(AppConfig::default())
        }
    }

    /// [`Self::load_sem_env`] para o `garra config check`, que tolera **um**
    /// defeito a mais: `execution.profile` com valor fora de
    /// `standard` | `isolated-pod` no arquivo.
    ///
    /// ADR 0024: valor invalido no arquivo e erro de carga — `load` recusa e
    /// o gateway nao sobe — e o `config check` reporta `Error` em
    /// `execution.profile` (exit 2). So que o serde recusa o valor como erro
    /// de parse do arquivo inteiro, e ai o check nunca chegava ao relatorio:
    /// era exit 65 "o arquivo nao parseia; corrija a sintaxe", que manda o
    /// operador procurar um erro de YAML que nao existe. Aqui, quando o
    /// arquivo nao carrega, o valor de `execution.profile` e lido cru; se
    /// ele e a unica coisa errada, a config e carregada sem ele e marcada
    /// com o valor recusado (`ExecutionConfig::perfil_invalido_no_arquivo`),
    /// que `validate_execution` transforma no `Error`. Qualquer outro erro
    /// de parse continua sendo o erro original.
    ///
    /// Nunca e o caminho do boot: a marca so nasce aqui.
    pub fn load_para_o_check(&self) -> Result<AppConfig> {
        let erro = match self.load_sem_env() {
            Ok(config) => return Ok(config),
            Err(e) => e,
        };
        match self.recarregar_sem_o_perfil_invalido() {
            Some(config) => Ok(config),
            None => Err(erro),
        }
    }

    /// A metade crua de [`Self::load_para_o_check`]: `Some` so quando
    /// `execution.profile` e uma string que o arquivo nao aceita E o resto
    /// do arquivo carrega sem ela.
    fn recarregar_sem_o_perfil_invalido(&self) -> Option<AppConfig> {
        let yaml_path = self.config_dir.join("config.yml");
        let toml_path = self.config_dir.join("config.toml");

        let (mut config, valor) = if yaml_path.exists() {
            let contents = std::fs::read_to_string(&yaml_path).ok()?;
            let mut valor: serde_norway::Value = serde_norway::from_str(&contents).ok()?;
            let perfil = valor
                .get_mut("execution")?
                .as_mapping_mut()?
                .remove("profile")?;
            let cru = perfil.as_str()?.to_string();
            let config: AppConfig = serde_norway::from_value(valor).ok()?;
            (config, cru)
        } else if toml_path.exists() {
            let contents = std::fs::read_to_string(&toml_path).ok()?;
            let mut valor: toml::Value = toml::from_str(&contents).ok()?;
            let perfil = valor
                .get_mut("execution")?
                .as_table_mut()?
                .remove("profile")?;
            let cru = perfil.as_str()?.to_string();
            let config: AppConfig = valor.try_into().ok()?;
            (config, cru)
        } else {
            return None;
        };

        let err = crate::execution::perfil_do_arquivo_estrito(&valor).err()?;
        config.execution.marcar_perfil_invalido_no_arquivo(err);
        Some(config)
    }

    /// Warn when config files exist in the legacy `~/.garraia` dir while the
    /// active dir is another one (normally `~/.config/garraia`, which
    /// `ensure_dirs` creates on every run). Historic docs pointed users at
    /// `~/.garraia`, so files edited there were silently ignored.
    fn warn_if_legacy_dir_shadowed(&self) {
        let Some(legacy) = dirs::home_dir().map(|h| h.join(".garraia")) else {
            return;
        };
        if legacy == self.config_dir {
            return;
        }
        let shadowed: Vec<&str> = ["config.yml", "config.toml", "mcp.json"]
            .into_iter()
            .filter(|f| legacy.join(f).exists())
            .collect();
        if !shadowed.is_empty() {
            tracing::warn!(
                "ignoring {:?} in legacy dir {} — the active config dir is {} \
                 (move the files there, or set GARRAIA_CONFIG_DIR={})",
                shadowed,
                legacy.display(),
                self.config_dir.display(),
                legacy.display()
            );
        }
    }

    /// Load MCP server configs from `<config_dir>/mcp.json` (Claude Desktop compatible format).
    /// Returns an empty map if the file does not exist.
    pub fn load_mcp_json(&self) -> HashMap<String, McpServerConfig> {
        let mcp_path = self.config_dir.join("mcp.json");
        if !mcp_path.exists() {
            return HashMap::new();
        }

        let contents = match std::fs::read_to_string(&mcp_path) {
            Ok(c) => c,
            Err(e) => {
                tracing::warn!("failed to read mcp.json: {e}");
                return HashMap::new();
            }
        };

        // Per-entry deserialization: one malformed server (a wrong-typed
        // field, say) must not drop every other server in the file. Since
        // #1274 a URL-only entry is NOT malformed — it is an HTTP server and
        // is kept, with its `allowed_tools`.
        #[derive(serde::Deserialize)]
        struct McpJsonFile {
            #[serde(default, rename = "mcpServers")]
            mcp_servers: HashMap<String, serde_json::Value>,
        }

        let raw = match serde_json::from_str::<McpJsonFile>(&contents) {
            Ok(file) => file.mcp_servers,
            Err(e) => {
                tracing::warn!("failed to parse mcp.json: {e}");
                return HashMap::new();
            }
        };

        let total = raw.len();
        let mut servers = HashMap::new();
        for (name, value) in raw {
            match serde_json::from_value::<McpServerConfig>(value) {
                Ok(cfg) => {
                    // #1274: `command` is `#[serde(default)]` now, so the
                    // type no longer refuses a stdio entry without one — the
                    // refusal has to be explicit here, before the merge, or
                    // a defaulted `String` would flow on toward a spawn. An
                    // entry with a `url` is legitimate without a command
                    // (HTTP/SSE); this is the same rule `garra config check`
                    // reports as an error for the `mcp:` section.
                    if cfg.command.trim().is_empty() && cfg.url.is_none() {
                        tracing::warn!(
                            "mcp.json entry '{name}' has neither 'command' nor 'url', skipping"
                        );
                        continue;
                    }
                    servers.insert(name, cfg);
                }
                Err(e) => {
                    tracing::warn!("mcp.json entry '{name}' is invalid, skipping: {e}");
                }
            }
        }
        info!(
            "loaded {} of {} MCP server(s) from mcp.json",
            servers.len(),
            total
        );
        servers
    }

    /// Merge MCP configs from mcp.json and config.yml. Config.yml entries win on conflict.
    pub fn merged_mcp_config(&self, config: &AppConfig) -> HashMap<String, McpServerConfig> {
        let mut merged = self.load_mcp_json();
        // config.yml wins on conflicts
        for (name, server_config) in &config.mcp {
            merged.insert(name.clone(), server_config.clone());
        }
        merged
    }

    pub fn ensure_dirs(&self) -> Result<()> {
        let dirs = [
            self.config_dir.clone(),
            self.config_dir.join("sessions"),
            self.config_dir.join("credentials"),
            self.config_dir.join("plugins"),
            self.config_dir.join("skills"),
            self.config_dir.join("data"),
        ];

        for dir in &dirs {
            if !dir.exists() {
                std::fs::create_dir_all(dir)?;
            }
        }

        // #2087 (S04): `credentials/` guarda o cofre. O `0600` do arquivo
        // protege o ciphertext, mas o diretorio tambem precisa ser so do dono
        // — e uma instalacao antiga o criou com o umask (`0755`), entao ele e
        // apertado sempre, nao so na criacao. So a folha: os vizinhos seguem
        // com o modo que tinham.
        garraia_common::fs_perms::create_secret_dir(&self.config_dir.join("credentials"))?;

        Ok(())
    }

    /// Save the given AppConfig to config.yml in the config directory.
    ///
    /// The file is written with mode `0600` on Unix — `llm.*.api_key` and
    /// `gateway.api_key` live in here, so a umask-default `0644` would leave
    /// provider credentials world-readable.
    ///
    /// On Windows there is **no** equivalent hardening today: the file lands
    /// with whatever ACL the parent directory grants by default (typically
    /// readable by every process of the same user, and by administrators).
    /// That gap is tracked in #1253 — until a Windows ACL path exists, treat
    /// the on-disk `config.yml` as unprotected on Windows and prefer env-only
    /// secrets (`AuthConfig::from_env`) there.
    pub fn save(&self, config: &AppConfig) -> Result<()> {
        let yaml_path = self.config_dir.join("config.yml");

        let full = serde_norway::to_string(config)
            .map_err(|e| Error::Config(format!("failed to serialize config: {e}")))?;

        // #1825: edita so os campos que mudaram, preservando ordem, comentarios
        // e chaves desconhecidas. Qualquer duvida cai na regravacao inteira.
        let contents = self.patch_existing(config).unwrap_or(full);

        write_atomic_secret(&yaml_path, contents.as_bytes())?;

        info!("saved updated config to {}", yaml_path.display());
        Ok(())
    }

    fn patch_existing(&self, config: &AppConfig) -> Option<String> {
        let old_text = std::fs::read_to_string(self.config_dir.join("config.yml")).ok()?;
        let old_cfg: AppConfig = serde_norway::from_str(&old_text).ok()?;
        let old_canon = serde_norway::to_value(&old_cfg).ok()?;
        let new = serde_norway::to_value(config).ok()?;
        crate::preserve::patch(&old_text, &new, &old_canon)
    }

    /// Liga ou desliga `channels.<key>.enabled`, sem tocar em mais nada.
    ///
    /// Devolve `true` quando o arquivo mudou; `false` quando ja estava assim
    /// (ou quando a secao nao existe e o pedido era `false` — nao se cria uma
    /// secao so para escrever "desligado").
    ///
    /// # Por que isto mora aqui
    ///
    /// Dois processos precisam desta escrita e precisam dela **igual**: a CLI
    /// (`garra whatsapp link` liga, `logout` desliga) e o gateway (que desliga
    /// sozinho quando o servidor mata a sessao — senao todo boot seguinte paga
    /// timeout e retry por uma credencial que nao existe mais). Duas copias
    /// desta funcao divergiriam no dia em que uma delas ganhasse um campo, e o
    /// sintoma seria o pior possivel: a CLI dizendo "desligado" e o gateway
    /// subindo o canal assim mesmo.
    pub fn set_channel_enabled(&self, key: &str, enabled: bool) -> Result<bool> {
        // `save` escreve `<config_dir>/config.yml`; numa maquina que nunca
        // rodou `garra init` o diretorio ainda nao existe.
        self.ensure_dirs()?;
        let mut config = self.load()?;
        match config.channels.get_mut(key) {
            Some(existing) => {
                if existing.enabled == Some(enabled) {
                    return Ok(false);
                }
                existing.enabled = Some(enabled);
            }
            None => {
                if !enabled {
                    return Ok(false);
                }
                config.channels.insert(
                    key.to_string(),
                    ChannelConfig {
                        channel_type: key.to_string(),
                        enabled: Some(true),
                        settings: Default::default(),
                    },
                );
            }
        }
        self.save(&config)?;
        Ok(true)
    }

    /// Grava `agent.system_prompt`, sem tocar em mais nada.
    ///
    /// Mesmo padrao load-modify-save do [`set_channel_enabled`], e pela mesma
    /// razao: o Assistente de Primeiro Uso do desktop (#1636) precisa persistir
    /// a persona que o usuario escolheu, e fazer isso reescrevendo o `config.yml`
    /// a mao na casca (que esta fora dos gates de CI) duplicaria a serializacao
    /// e a protecao de modo `0600` que o [`save`](Self::save) ja centraliza aqui.
    /// A string da persona vem pronta de `garraia_desktop_core::montar_system_prompt`
    /// (puro, testado); este metodo so a coloca no lugar certo e grava.
    ///
    /// Devolve `true` quando o valor mudou; `false` quando ja era exatamente
    /// esse prompt (idempotente — o botao de settings pode reaplicar sem churn).
    pub fn set_agent_system_prompt(&self, prompt: &str) -> Result<bool> {
        self.ensure_dirs()?;
        let mut config = self.load()?;
        if config.agent.system_prompt.as_deref() == Some(prompt) {
            return Ok(false);
        }
        config.agent.system_prompt = Some(prompt.to_string());
        self.save(&config)?;
        Ok(true)
    }
}

/// Escreve `path` de forma atomica e ja apertada: tmp no **mesmo** diretorio,
/// nascido `0600`, `sync_all`, `rename`.
///
/// # Por que isto substituiu `fs::write` + `harden_secret_file`
///
/// `std::fs::write` e truncate-then-write: entre o truncate e o fim da escrita
/// o `config.yml` esta parcial no disco, e uma queda ali deixa o arquivo vazio
/// — que o `load` acima agora recusa em vez de tratar como "sem config". O
/// `chmod` vinha **depois** da escrita, entao havia ainda uma janela em que
/// `llm.*.api_key` e `gateway.api_key` estavam no disco com o modo do umask
/// (comumente `0644`).
///
/// A janela deixou de ser teorica nesta fatia: alem da CLI (`garra whatsapp
/// link` / `logout`), o gateway passou a chamar `set_channel_enabled` sozinho
/// quando o servidor invalida a sessao — dois processos, read-modify-write, sem
/// lock. O `rename` nao remove a corrida de leitura-modificacao-escrita (o
/// ultimo a escrever ainda vence), mas garante que nenhum leitor jamais veja um
/// arquivo pela metade, e que o arquivo nunca exista com modo frouxo.
///
/// # Por que o nome do temporario e aleatorio, e por que `create_new`
///
/// O nome era deterministico (`.config.yml.tmp`) e o arquivo era aberto com
/// `create(true).truncate(true)`, sem `O_EXCL`. Com **um** escritor isso e
/// inofensivo; com dois — e o paragrafo acima declara dois — os dois calculam
/// o mesmo caminho. A escrita do gateway abre o tmp e comeca a escrever; a da
/// CLI abre o MESMO tmp com `O_TRUNC` no meio; a primeira segue escrevendo do
/// offset antigo, e o que sobra e um arquivo com buraco de NULs e fragmentos
/// dos dois. Os dois `rename`: o `config.yml` resultante ou nao parseia (o
/// gateway nao sobe) ou parseia pela metade e **perde secoes** — exatamente a
/// perda silenciosa de gate que esta funcao existe para impedir.
///
/// E com nome previsivel o preexistente nao precisa ser um arquivo: um symlink
/// plantado no mesmo diretorio seria SEGUIDO por `create(true)`, e o alvo dele
/// e que receberia a config e o `chmod`. `create_new(true)` recusa abrir
/// qualquer coisa que ja exista — symlink inclusive — e o sufixo aleatorio faz
/// o caminho nao ser adivinhavel. As duas juntas, porque cada uma sozinha
/// ainda deixa metade do problema.
///
/// O padrao e o mesmo de `whatsapp_linked::session::write_atomic`, que guarda o
/// blob de sessao, ate no sufixo: sao dois call sites e um padrao, e a
/// alternativa era duas definicoes de "escrita segura" capazes de divergir.
/// Grava `bytes` em `path` pelo mesmo caminho endurecido do `save` da
/// config: temporario com nome aleatorio, `create_new` (nunca segue symlink
/// nem reaproveita arquivo plantado), `0600` desde o `open` e `rename`
/// atomico. Para qualquer arquivo FORA do `config.yml` que carregue o mesmo
/// conteudo sensivel — o backup do import da politica (#1435) copia a config
/// inteira, com todos os segredos, e um `std::fs::copy` nasceria com o modo do
/// umask e seguiria symlink no destino.
pub fn write_secret_file(path: &Path, bytes: &[u8]) -> Result<()> {
    write_atomic_secret(path, bytes)
}

fn write_atomic_secret(path: &Path, bytes: &[u8]) -> Result<()> {
    let nonce = u64::from_ne_bytes(garraia_security::random_bytes::<8>().map_err(|_| {
        Error::Config("RNG do sistema indisponivel para nomear o temporario da config".into())
    })?);
    write_atomic_secret_with_nonce(path, bytes, nonce)
}

/// O caminho do temporario que [`write_atomic_secret_with_nonce`] vai usar.
///
/// Funcao nomeada, e nao um `format!` no meio da escrita, porque e o que
/// permite ao teste plantar no caminho EXATO — e sem isso nao ha como pinar o
/// `create_new`. Plantar no nome deterministico de antes do nonce so pina o
/// nonce: trocar `create_new(true)` por `create(true).truncate(true)` deixa
/// esse teste verde, porque o caminho plantado ja nao e o caminho escrito.
/// Mesma licao, e mesma forma, do `session::tmp_path_for`.
fn tmp_path_for(path: &Path, nonce: u64) -> PathBuf {
    let dir = path.parent().unwrap_or(Path::new("."));
    dir.join(format!(
        ".{}.{nonce:016x}.tmp",
        path.file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "config".into())
    ))
}

/// [`write_atomic_secret`] com o nonce injetado. Ver [`tmp_path_for`].
fn write_atomic_secret_with_nonce(path: &Path, bytes: &[u8], nonce: u64) -> Result<()> {
    let dir = path
        .parent()
        .ok_or_else(|| Error::Config(format!("{} nao tem diretorio pai", path.display())))?;

    let tmp = tmp_path_for(path, nonce);

    // `escreve_tmp` ja limpa o que ele mesmo criou — e SO o que ele criou.
    // Se o `create_new` recusar um caminho ocupado, nada foi criado e nada ha
    // para apagar: apagar ali seria destruir o arquivo do outro escritor, que
    // e exatamente o que `create_new` existe para evitar, com outro nome.
    //
    // Daqui para baixo o `tmp` E nosso e ja tem a config inteira dentro —
    // 0600, entao nao e exposicao, mas e uma segunda copia que ninguem espera
    // e que o proximo `save` nao reaproveita, porque o nome muda. Por isso o
    // desfecho de erro o apaga, e nao so no braco do `rename`, que era o unico
    // coberto antes.
    escreve_tmp(&tmp, bytes)?;
    // `harden_secret_file` roda em TODA plataforma, e nao so fora de Unix como
    // o comentario anterior dizia. Em Unix o `mode(0o600)` do `open` ja
    // garante que o arquivo nunca existiu mais frouxo que isso — o `open(2)`
    // aplica `mode & ~umask`, e umask so tira bit. O que sobra para esta
    // chamada fazer la e o caso patologico do umask que tira tambem os bits do
    // dono: `0000` e restritivo demais, e o proprio processo nao reabriria o
    // arquivo.
    let terminado = harden_secret_file(&tmp).and_then(|()| {
        std::fs::rename(&tmp, path).map_err(|e| {
            Error::Config(format!(
                "failed to replace {} atomically: {e}",
                path.display()
            ))
        })
    });
    if let Err(e) = terminado {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }

    // Best-effort: sem isto o rename pode nao estar duravel depois de uma queda
    // de energia. Falha aqui nao invalida a escrita.
    if let Ok(d) = std::fs::File::open(dir) {
        let _ = d.sync_all();
    }
    Ok(())
}

/// O temporario do [`write_atomic_secret`]: criado do zero, 0600 desde o
/// `open`, escrito e sincronizado.
fn escreve_tmp(tmp: &Path, bytes: &[u8]) -> Result<()> {
    use std::io::Write;

    let mut opts = std::fs::OpenOptions::new();
    // `create_new`: se o caminho ja existe — arquivo ou symlink — isto falha
    // em vez de escrever por cima. Ver o docstring de [`write_atomic_secret`].
    opts.write(true).create_new(true);
    // Nasce 0600: apertar depois da escrita deixaria uma janela com o
    // segredo ja no disco sob o modo do umask.
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    // Um `?` aqui e o desfecho CERTO de `create_new` recusando um caminho
    // ocupado: nada foi criado, e portanto nada ha para limpar.
    let mut f = opts
        .open(tmp)
        .map_err(|e| Error::Config(format!("failed to open {} for write: {e}", tmp.display())))?;
    let escrito = f.write_all(bytes).and_then(|()| f.sync_all());
    drop(f);
    if let Err(e) = escrito {
        // Daqui em diante o arquivo E nosso, e ja tem parte da config dentro.
        let _ = std::fs::remove_file(tmp);
        return Err(Error::Config(format!(
            "failed to write {}: {e}",
            tmp.display()
        )));
    }
    Ok(())
}

/// Restrict `path` to owner-only read/write (`0600`) on Unix.
///
/// Call this after writing any file that can hold a credential — `config.yml`
/// carries `llm.*.api_key` since the onboarding wizard stopped defaulting to
/// the credential vault, and `std::fs::write` alone leaves the file at whatever
/// the process umask allows (commonly `0644`).
///
/// No-op on non-Unix targets — on Windows the file keeps whatever ACL the
/// parent directory grants by default, which is **not** an access
/// restriction: any process of the same user reads it. That gap is tracked
/// in #1253; until a Windows ACL path exists, Unix-only is the honest
/// description of what this function guarantees.
///
/// A politica em si mora em [`garraia_common::fs_perms`] desde o
/// `whatsapp_linked`: `garraia-channels` precisa das mesmas regras (0600 em
/// arquivo, 0700 em diretorio) e nao depende desta crate. Esta funcao continua
/// existindo porque dezenas de call sites ja a usam e porque ela mapeia o erro
/// para [`Error::Config`]; o que ela nao faz mais e ter uma segunda definicao
/// de "modo seguro" capaz de divergir da primeira.
pub fn harden_secret_file(path: &Path) -> Result<()> {
    garraia_common::fs_perms::harden_secret_file(path).map_err(|e| {
        Error::Config(format!(
            "failed to restrict permissions on {}: {e}",
            path.display()
        ))
    })
}

#[cfg(test)]
mod tests {
    use super::{ConfigLoader, tmp_path_for, write_atomic_secret_with_nonce};
    use std::fs;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock should be after unix epoch")
            .as_nanos();
        std::env::temp_dir().join(format!(
            "garraia-config-test-{}-{}-{}",
            label,
            std::process::id(),
            nanos
        ))
    }

    /// `config.yml` holds `llm.*.api_key` since the wizard stopped defaulting
    /// to the credential vault. A umask-default `0644` would make provider
    /// credentials world-readable, so `save` must clamp the mode to `0600`.
    #[cfg(unix)]
    #[test]
    fn save_writes_config_with_owner_only_permissions() {
        use std::os::unix::fs::PermissionsExt;

        let dir = temp_dir("save-perms");
        fs::create_dir_all(&dir).expect("failed to create temp dir");

        // Pre-create the file world-readable so we prove `save` tightens an
        // existing loose mode, not merely that a fresh file happens to be 0600.
        let path = dir.join("config.yml");
        fs::write(&path, "gateway:\n  host: \"127.0.0.1\"\n").expect("failed to seed config");
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644))
            .expect("failed to loosen permissions");

        let loader = ConfigLoader::with_dir(&dir);
        loader
            .save(&crate::model::AppConfig::default())
            .expect("save should succeed");

        let mode = fs::metadata(&path)
            .expect("config should exist after save")
            .permissions()
            .mode();
        assert_eq!(
            mode & 0o777,
            0o600,
            "config.yml must be owner-only; got {:o}",
            mode & 0o777
        );

        let _ = fs::remove_dir_all(dir);
    }

    /// ADR 0024 (#1329): `load` aplica `GARRAIA_EXECUTION_PROFILE` por cima
    /// do arquivo (env vence). `load_sem_env` ignora a env de proposito, para
    /// o `config check` poder reportar o mesmo valor como Finding.
    ///
    /// So valores VALIDOS entram na env aqui: `load()` e lido sem lock por
    /// outros testes deste binario, e um valor invalido em transito faria
    /// qualquer um deles falhar (review C7). O caminho invalido e provado
    /// puro em `execution::tests` e num subprocesso pelo smoke da CLI.
    #[test]
    fn load_aplica_a_env_do_perfil() {
        use crate::execution::{ExecutionProfile, PROFILE_ENV, ProfileSource};

        let dir = temp_dir("execution-env");
        fs::create_dir_all(&dir).expect("failed to create temp dir");
        fs::write(dir.join("config.yml"), "execution:\n  profile: standard\n")
            .expect("failed to write config");
        let loader = ConfigLoader::with_dir(&dir);

        let _guard = crate::ENV_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        struct Restaura(Option<std::ffi::OsString>);
        impl Drop for Restaura {
            fn drop(&mut self) {
                // SAFETY: ENV_TEST_LOCK held for the whole test.
                unsafe {
                    match self.0.take() {
                        Some(v) => std::env::set_var(PROFILE_ENV, v),
                        None => std::env::remove_var(PROFILE_ENV),
                    }
                }
            }
        }
        let _restaura = Restaura(std::env::var_os(PROFILE_ENV));

        // SAFETY: ENV_TEST_LOCK held.
        unsafe { std::env::set_var(PROFILE_ENV, "isolated-pod") };
        let com_env = loader.load();
        let sem_env = loader.load_sem_env();

        // SAFETY: ENV_TEST_LOCK held.
        unsafe { std::env::remove_var(PROFILE_ENV) };
        let sem_nada = loader.load();
        let _ = fs::remove_dir_all(dir);

        let com_env = com_env.expect("env valida carrega");
        assert_eq!(com_env.execution.perfil(), ExecutionProfile::IsolatedPod);
        assert_eq!(com_env.execution.origem(), ProfileSource::Env);
        // O arquivo continua dizendo `standard`: um `save` nao promove a env.
        assert_eq!(com_env.execution.profile, Some(ExecutionProfile::Standard));

        let sem_env = sem_env.expect("load_sem_env ignora a env");
        assert_eq!(sem_env.execution.perfil(), ExecutionProfile::Standard);
        assert_eq!(sem_env.execution.origem(), ProfileSource::File);

        let sem_nada = sem_nada.expect("sem env carrega");
        assert_eq!(sem_nada.execution.origem(), ProfileSource::File);
    }

    /// #1261: `GARRAIA_GATEWAY_API_KEY` vence o arquivo em `load()`, nunca
    /// entra em `load_sem_env()`, e — o ponto de seguranca — um `save()` do
    /// que `load()` devolveu NAO grava o segredo de env no `config.yml`.
    #[test]
    fn load_aplica_a_credencial_de_env_sem_nunca_salva_la() {
        use crate::auth::GATEWAY_API_KEY_ENV;

        let dir = temp_dir("gateway-key-env");
        fs::create_dir_all(&dir).expect("failed to create temp dir");
        fs::write(
            dir.join("config.yml"),
            "gateway:\n  api_key: \"chave-do-arquivo\"\n",
        )
        .expect("failed to write config");
        let loader = ConfigLoader::with_dir(&dir);

        let _guard = crate::ENV_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        struct Restaura(Option<std::ffi::OsString>);
        impl Drop for Restaura {
            fn drop(&mut self) {
                // SAFETY: ENV_TEST_LOCK held for the whole test.
                unsafe {
                    match self.0.take() {
                        Some(v) => std::env::set_var(GATEWAY_API_KEY_ENV, v),
                        None => std::env::remove_var(GATEWAY_API_KEY_ENV),
                    }
                }
            }
        }
        let _restaura = Restaura(std::env::var_os(GATEWAY_API_KEY_ENV));

        // SAFETY: ENV_TEST_LOCK held.
        unsafe { std::env::set_var(GATEWAY_API_KEY_ENV, "segredo-da-env-1261") };
        let com_env = loader.load().expect("carrega");
        let sem_env = loader.load_sem_env().expect("carrega");
        loader.save(&com_env).expect("salva");
        let gravado = fs::read_to_string(dir.join("config.yml")).expect("le");

        // SAFETY: ENV_TEST_LOCK held.
        unsafe { std::env::set_var(GATEWAY_API_KEY_ENV, "   ") };
        let em_branco = loader.load().expect("carrega");
        let _ = fs::remove_dir_all(dir);

        assert_eq!(
            com_env.gateway.api_key_normalizada(),
            Some("segredo-da-env-1261"),
            "a env vence o arquivo"
        );
        assert_eq!(
            sem_env.gateway.api_key_normalizada(),
            Some("chave-do-arquivo")
        );
        assert!(
            !gravado.contains("segredo-da-env-1261"),
            "o segredo de env nao pode chegar ao disco: {gravado}"
        );
        assert!(gravado.contains("chave-do-arquivo"));
        assert_eq!(
            em_branco.gateway.api_key_normalizada(),
            Some("chave-do-arquivo"),
            "env em branco nao e credencial e nao apaga a do arquivo"
        );
        assert!(!format!("{:?}", com_env.gateway).contains("segredo-da-env-1261"));
    }

    /// ADR 0024: valor invalido de `execution.profile` NO ARQUIVO e erro de
    /// carga (`load` e `load_sem_env` recusam; o gateway nao sobe), mas o
    /// `config check` precisa chegar ao relatorio para dizer `Error` em
    /// `execution.profile` (review C10). `load_para_o_check` carrega o resto
    /// e marca o valor recusado; qualquer OUTRO erro de parse continua sendo
    /// erro.
    #[test]
    fn load_para_o_check_tolera_so_o_perfil_invalido_no_arquivo() {
        use crate::execution::{ExecutionProfile, ProfileSource};

        for (arquivo, conteudo) in [
            (
                "config.yml",
                "gateway:\n  port: 4000\nexecution:\n  profile: isolated_pod\n  pod_root: /workspace\n",
            ),
            (
                "config.toml",
                "[gateway]\nport = 4000\n\n[execution]\nprofile = \"isolated_pod\"\npod_root = \"/workspace\"\n",
            ),
        ] {
            let dir = temp_dir("execution-invalid-file");
            fs::create_dir_all(&dir).expect("failed to create temp dir");
            fs::write(dir.join(arquivo), conteudo).expect("failed to write config");
            let loader = ConfigLoader::with_dir(&dir);

            assert!(
                loader.load_sem_env().is_err(),
                "{arquivo}: o arquivo e recusado"
            );

            let config = loader
                .load_para_o_check()
                .unwrap_or_else(|e| panic!("{arquivo}: o check carrega o resto: {e}"));
            assert_eq!(
                config.gateway.port, 4000,
                "{arquivo}: o resto do arquivo vale"
            );
            assert_eq!(
                config.execution.pod_root().map(|p| p.display().to_string()),
                Some("/workspace".to_string()),
                "{arquivo}"
            );
            let err = config
                .execution
                .perfil_invalido_no_arquivo()
                .unwrap_or_else(|| panic!("{arquivo}: o valor recusado fica marcado"));
            assert_eq!(err.valor(), "isolated_pod", "{arquivo}");
            // Sem o valor invalido a secao e o default — e o Error do check
            // e quem conta a historia, nao um `standard` em silencio no boot
            // (que nunca chega a este objeto).
            assert_eq!(config.execution.perfil(), ExecutionProfile::Standard);
            assert_eq!(config.execution.origem(), ProfileSource::Default);
            let _ = fs::remove_dir_all(dir);
        }

        // Valor valido no arquivo: `load_para_o_check` == `load_sem_env`.
        let dir = temp_dir("execution-valid-file");
        fs::create_dir_all(&dir).expect("failed to create temp dir");
        fs::write(
            dir.join("config.yml"),
            "execution:\n  profile: isolated-pod\n",
        )
        .expect("failed to write config");
        let loader = ConfigLoader::with_dir(&dir);
        let config = loader.load_para_o_check().expect("carrega");
        assert!(config.execution.perfil_invalido_no_arquivo().is_none());
        assert_eq!(config.execution.perfil(), ExecutionProfile::IsolatedPod);
        let _ = fs::remove_dir_all(dir);

        // Outro erro de parse (aqui: `gateway.port` nao numerico) junto com
        // o perfil invalido: o erro original e devolvido, nao mascarado.
        let dir = temp_dir("execution-other-error");
        fs::create_dir_all(&dir).expect("failed to create temp dir");
        fs::write(
            dir.join("config.yml"),
            "gateway:\n  port: nao-e-porta\nexecution:\n  profile: isolated_pod\n",
        )
        .expect("failed to write config");
        let loader = ConfigLoader::with_dir(&dir);
        assert!(loader.load_para_o_check().is_err());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn load_returns_default_when_no_config_exists() {
        let dir = temp_dir("default");
        fs::create_dir_all(&dir).expect("failed to create temp dir");

        let loader = ConfigLoader::with_dir(&dir);
        let config = loader.load().expect("load should succeed");

        assert_eq!(config.gateway.host, "127.0.0.1");
        assert_eq!(config.gateway.port, 3888);
        assert!(config.channels.is_empty());

        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn load_prefers_yaml_over_toml_when_both_exist() {
        let dir = temp_dir("yaml-precedence");
        fs::create_dir_all(&dir).expect("failed to create temp dir");

        fs::write(
            dir.join("config.yml"),
            "gateway:\n  host: \"0.0.0.0\"\n  port: 4001\n",
        )
        .expect("failed to write yaml config");
        fs::write(
            dir.join("config.toml"),
            "[gateway]\nhost = \"127.0.0.2\"\nport = 4999\n",
        )
        .expect("failed to write toml config");

        let loader = ConfigLoader::with_dir(&dir);
        let config = loader.load().expect("load should succeed");

        assert_eq!(config.gateway.host, "0.0.0.0");
        assert_eq!(config.gateway.port, 4001);

        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn load_reads_toml_when_yaml_missing() {
        let dir = temp_dir("toml");
        fs::create_dir_all(&dir).expect("failed to create temp dir");

        fs::write(
            dir.join("config.toml"),
            "[gateway]\nhost = \"127.0.0.2\"\nport = 4002\n",
        )
        .expect("failed to write toml config");

        let loader = ConfigLoader::with_dir(&dir);
        let config = loader.load().expect("load should succeed");

        assert_eq!(config.gateway.host, "127.0.0.2");
        assert_eq!(config.gateway.port, 4002);

        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn load_mcp_json_returns_empty_when_file_missing() {
        let dir = temp_dir("mcp-missing");
        fs::create_dir_all(&dir).expect("failed to create temp dir");

        let loader = ConfigLoader::with_dir(&dir);
        let mcp = loader.load_mcp_json();
        assert!(mcp.is_empty());

        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn merged_mcp_config_prefers_config_yml_on_conflict() {
        let dir = temp_dir("mcp-merge");
        fs::create_dir_all(&dir).expect("failed to create temp dir");

        // Write an mcp.json with one server
        let mcp_json = r#"{
            "mcpServers": {
                "server1": {
                    "command": "from-json",
                    "transport": "stdio"
                },
                "server2": {
                    "command": "only-in-json",
                    "transport": "stdio"
                }
            }
        }"#;
        fs::write(dir.join("mcp.json"), mcp_json).expect("failed to write mcp.json");

        let loader = ConfigLoader::with_dir(&dir);

        // Build an AppConfig with server1 overridden via config.yml mcp section
        let mut config = crate::model::AppConfig::default();
        config.mcp.insert(
            "server1".to_string(),
            crate::model::McpServerConfig {
                delegation_level: None,
                kind: None,
                write_tools: Vec::new(),
                trust_local_process: false,
                agent_id: None,
                command: "from-config-yml".to_string(),
                args: vec![],
                env: std::collections::HashMap::new(),
                transport: "stdio".to_string(),
                url: None,
                enabled: None,
                timeout: None,
                allowed_tools: vec![],
                memory_limit_mb: None,
                max_restarts: None,
                restart_delay_secs: None,
                inherit_env: false,
            },
        );

        let merged = loader.merged_mcp_config(&config);

        // server1 should come from config.yml (wins)
        assert_eq!(merged.get("server1").unwrap().command, "from-config-yml");
        // server2 should still come from mcp.json
        assert_eq!(merged.get("server2").unwrap().command, "only-in-json");

        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn load_mcp_json_skips_invalid_entries_and_keeps_valid_ones() {
        let dir = temp_dir("mcp-tolerant");
        fs::create_dir_all(&dir).expect("failed to create temp dir");

        // "broken" has a wrong-typed field. It must not drop "filesystem".
        // Since #1274 the URL-only entry ("http-only") is NOT invalid — it is
        // an HTTP server, is kept, and carries its `allowed_tools` into the
        // declared merge (see load_mcp_json_keeps_http_entry_without_command).
        let mcp_json = r#"{
            "mcpServers": {
                "filesystem": {
                    "command": "npx",
                    "args": ["-y", "@modelcontextprotocol/server-filesystem", "/root"]
                },
                "http-only": {
                    "url": "http://localhost:9999/mcp",
                    "transport": "http",
                    "allowed_tools": ["read_file"]
                },
                "broken": {
                    "command": "npx",
                    "timeout": "soon"
                }
            }
        }"#;
        fs::write(dir.join("mcp.json"), mcp_json).expect("failed to write mcp.json");

        let loader = ConfigLoader::with_dir(&dir);
        let mcp = loader.load_mcp_json();

        assert_eq!(mcp.len(), 2);
        assert_eq!(mcp.get("filesystem").unwrap().command, "npx");
        assert_eq!(
            mcp.get("http-only").unwrap().allowed_tools,
            vec!["read_file".to_string()]
        );
        assert!(!mcp.contains_key("broken"));

        let _ = fs::remove_dir_all(dir);
    }

    /// #1274 — the regression that is the reason for the issue. An HTTP entry
    /// of `mcp.json` has no `command`; the loader used to drop it, so the
    /// operator's `allowed_tools` never reached the declared merge the admin
    /// restart reads, and a routine restart click reconnected the server with
    /// every tool exposed. The entry must survive, allowlist intact.
    #[test]
    fn load_mcp_json_keeps_http_entry_without_command() {
        let dir = temp_dir("mcp-http-entry");
        fs::create_dir_all(&dir).expect("failed to create temp dir");

        // Exactly what an operator writes for a remote MCP server — the
        // shape from issue #1274.
        let mcp_json = r#"{
            "mcpServers": {
                "remote": {
                    "url": "https://example.tld/mcp",
                    "transport": "http",
                    "allowed_tools": ["read_file"]
                }
            }
        }"#;
        fs::write(dir.join("mcp.json"), mcp_json).expect("failed to write mcp.json");

        let loader = ConfigLoader::with_dir(&dir);
        let mcp = loader.load_mcp_json();

        let cfg = mcp.get("remote").expect(
            "the HTTP entry must survive the loader — without it the declared \
             merge is blind to the name and a restart reconnects the server \
             unrestricted (#1274)",
        );
        assert!(cfg.command.is_empty());
        assert_eq!(cfg.url.as_deref(), Some("https://example.tld/mcp"));
        assert_eq!(cfg.allowed_tools, vec!["read_file".to_string()]);

        let _ = fs::remove_dir_all(dir);
    }

    /// #1274 — the other side of the same default. A stdio entry without a
    /// `command` used to be refused by the type; the refusal must now be the
    /// explicit check at the merge boundary, not a lost guarantee. It must
    /// never flow on toward a spawn of an empty command.
    #[test]
    fn load_mcp_json_skips_stdio_entry_without_command() {
        let dir = temp_dir("mcp-stdio-no-command");
        fs::create_dir_all(&dir).expect("failed to create temp dir");

        let mcp_json = r#"{
            "mcpServers": {
                "half-declared": {
                    "args": ["-y", "@modelcontextprotocol/server-filesystem", "/root"],
                    "transport": "stdio",
                    "allowed_tools": ["read_file"]
                }
            }
        }"#;
        fs::write(dir.join("mcp.json"), mcp_json).expect("failed to write mcp.json");

        let loader = ConfigLoader::with_dir(&dir);
        assert!(
            loader.load_mcp_json().is_empty(),
            "a stdio entry without 'command' must be refused before the merge"
        );

        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn load_mcp_json_malformed_top_level_returns_empty_without_panic() {
        let dir = temp_dir("mcp-malformed");
        fs::create_dir_all(&dir).expect("failed to create temp dir");
        fs::write(dir.join("mcp.json"), "{ not json").expect("failed to write mcp.json");

        let loader = ConfigLoader::with_dir(&dir);
        assert!(loader.load_mcp_json().is_empty());

        let _ = fs::remove_dir_all(dir);
    }

    /// #1273: the gateway's registry writer spells the tuning fields in
    /// camelCase; the allowlist / inherit_env / enabled in snake_case. A
    /// file written through the admin API must keep its declared values at
    /// the next boot. `timeout` deliberately has NO camelCase alias — see
    /// the field docs in `model.rs`.
    #[test]
    fn load_mcp_json_reads_gateway_written_tuning_aliases() {
        let dir = temp_dir("mcp-aliases");
        fs::create_dir_all(&dir).expect("failed to create temp dir");

        let mcp_json = r#"{
            "mcpServers": {
                "admin-written": {
                    "command": "npx",
                    "transport": "stdio",
                    "timeoutSecs": 30,
                    "memoryLimitMb": 256,
                    "maxRestarts": 3,
                    "restartDelaySecs": 2,
                    "allowed_tools": ["read_file"],
                    "inherit_env": true,
                    "enabled": false
                }
            }
        }"#;
        fs::write(dir.join("mcp.json"), mcp_json).expect("failed to write mcp.json");

        let loader = ConfigLoader::with_dir(&dir);
        let mcp = loader.load_mcp_json();

        let cfg = mcp.get("admin-written").expect("entry parsed");
        assert_eq!(cfg.allowed_tools, vec!["read_file".to_string()]);
        assert!(cfg.inherit_env);
        assert_eq!(cfg.enabled, Some(false));
        assert_eq!(cfg.memory_limit_mb, Some(256));
        assert_eq!(cfg.max_restarts, Some(3));
        assert_eq!(cfg.restart_delay_secs, Some(2));
        // Sem alias de propósito: ler o `timeoutSecs: 30` do writer
        // sobrescreveria `timeouts.mcp.default_secs` em servidores em que o
        // operador nunca escolheu um timeout.
        assert_eq!(cfg.timeout, None);

        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn ensure_dirs_creates_expected_subdirectories() {
        let dir = temp_dir("ensure-dirs");
        let loader = ConfigLoader::with_dir(&dir);

        loader.ensure_dirs().expect("ensure_dirs should succeed");

        assert!(dir.exists());
        assert!(dir.join("sessions").exists());
        assert!(dir.join("credentials").exists());
        assert!(dir.join("plugins").exists());
        assert!(dir.join("skills").exists());
        assert!(dir.join("data").exists());

        let _ = fs::remove_dir_all(dir);
    }

    /// #2087 (S04): o cofre mora em `credentials/`; o diretorio nasce `0700`
    /// e, numa instalacao antiga criada com o umask (`0755`), volta a `0700`
    /// na proxima chamada. Os vizinhos (`sessions/`, `data/`...) nao mudam.
    #[cfg(unix)]
    #[test]
    fn ensure_dirs_deixa_credentials_privado_e_aperta_o_existente() {
        use std::os::unix::fs::PermissionsExt;
        let dir = temp_dir("ensure-dirs-credentials");
        let loader = ConfigLoader::with_dir(&dir);
        let modo =
            |p: &std::path::Path| fs::metadata(p).expect("meta").permissions().mode() & 0o777;

        loader.ensure_dirs().expect("ensure_dirs");
        assert_eq!(modo(&dir.join("credentials")), 0o700);

        fs::set_permissions(dir.join("credentials"), fs::Permissions::from_mode(0o755))
            .expect("afrouxa");
        fs::set_permissions(dir.join("data"), fs::Permissions::from_mode(0o755)).expect("data");
        loader.ensure_dirs().expect("ensure_dirs de novo");
        assert_eq!(modo(&dir.join("credentials")), 0o700);
        assert_eq!(modo(&dir.join("data")), 0o755, "so credentials/ e apertado");

        let _ = fs::remove_dir_all(dir);
    }

    /// #1636: o Assistente de Primeiro Uso grava a persona por aqui. So mexe em
    /// `agent.system_prompt`, e idempotente, e nasce ate numa maquina que nunca
    /// rodou `garra init` (sem `config.yml`).
    #[test]
    fn set_agent_system_prompt_grava_so_a_persona_e_e_idempotente() {
        let dir = temp_dir("set-persona");
        let loader = ConfigLoader::with_dir(&dir);

        // Primeira gravacao, sem config.yml previo: muda.
        assert!(
            loader
                .set_agent_system_prompt("Voce e a Garra, responda em pt-BR.")
                .expect("primeira gravacao"),
            "a primeira gravacao muda o valor"
        );
        let cfg = loader.load().expect("recarrega");
        assert_eq!(
            cfg.agent.system_prompt.as_deref(),
            Some("Voce e a Garra, responda em pt-BR.")
        );

        // Reaplicar o MESMO prompt e no-op (idempotente — settings pode insistir).
        assert!(
            !loader
                .set_agent_system_prompt("Voce e a Garra, responda em pt-BR.")
                .expect("reaplicacao"),
            "reaplicar o mesmo prompt nao reescreve"
        );

        // Trocar o prompt muda de novo.
        assert!(
            loader
                .set_agent_system_prompt("Voce e o Papagaio, responda em pt-BR.")
                .expect("troca"),
            "um prompt diferente muda o valor"
        );
        assert_eq!(
            loader
                .load()
                .expect("recarrega")
                .agent
                .system_prompt
                .as_deref(),
            Some("Voce e o Papagaio, responda em pt-BR.")
        );

        let _ = fs::remove_dir_all(dir);
    }

    /// A persona nao pode pisar em outras secoes do `config.yml`.
    #[test]
    fn set_agent_system_prompt_preserva_o_resto_da_config() {
        let dir = temp_dir("set-persona-preserva");
        fs::create_dir_all(&dir).expect("mkdir");
        fs::write(
            dir.join("config.yml"),
            "llm:\n  openrouter:\n    provider: openrouter\n    model: z-ai/glm-5.3-flash\nagent:\n  default_provider: openrouter\n",
        )
        .expect("seed");

        let loader = ConfigLoader::with_dir(&dir);
        loader
            .set_agent_system_prompt("persona nova")
            .expect("grava a persona");

        let cfg = loader.load().expect("recarrega");
        assert_eq!(cfg.agent.system_prompt.as_deref(), Some("persona nova"));
        assert_eq!(cfg.agent.default_provider.as_deref(), Some("openrouter"));
        assert!(cfg.llm.contains_key("openrouter"), "o llm sobrevive");

        let _ = fs::remove_dir_all(dir);
    }

    /// **A prova de que a escrita e por rename, e nao truncate-then-write.**
    ///
    /// `std::fs::write` reaproveita o arquivo existente: mesmo inode, conteudo
    /// substituido no lugar — e entre o truncate e o fim da escrita o
    /// `config.yml` esta parcial no disco. Um `rename` atomico **troca** o
    /// inode. E a unica diferenca observavel das duas implementacoes sem uma
    /// corrida, e ela morre no instante em que alguem voltar ao `fs::write`.
    #[cfg(unix)]
    #[test]
    fn save_substitui_o_arquivo_por_rename_em_vez_de_truncar() {
        use std::os::unix::fs::MetadataExt;

        let dir = temp_dir("save-atomica");
        fs::create_dir_all(&dir).expect("failed to create temp dir");
        let loader = ConfigLoader::with_dir(&dir);
        let config = loader.load().expect("defaults");

        loader.save(&config).expect("primeira escrita");
        let path = dir.join("config.yml");
        let antes = fs::metadata(&path).expect("metadata").ino();

        loader.save(&config).expect("segunda escrita");
        let depois = fs::metadata(&path).expect("metadata").ino();

        assert_ne!(
            antes, depois,
            "o destino tem de ser substituido por rename; mesmo inode significa \
             truncate-then-write, que deixa o arquivo parcial no disco durante a escrita"
        );
        assert!(
            fs::read_dir(&dir)
                .expect("lista")
                .filter_map(|e| e.ok())
                .all(|e| !e.file_name().to_string_lossy().ends_with(".tmp")),
            "nenhum tmp orfao pode sobrar — seria uma segunda copia da config inteira"
        );

        let _ = fs::remove_dir_all(dir);
    }

    /// **Config vazia nao e "sem config".**
    ///
    /// `serde_norway` desserializa uma string em branco para `AppConfig::default()`
    /// **com sucesso** — e essa era a forma exata que uma escrita interrompida
    /// deixava o arquivo. O gate de credencial do gateway desaparecia em
    /// silencio, e o `save()` seguinte gravava os defaults por cima do que
    /// restava da config do usuario.
    #[test]
    fn load_recusa_config_yml_em_branco() {
        let dir = temp_dir("load-vazia");
        fs::create_dir_all(&dir).expect("failed to create temp dir");
        let path = dir.join("config.yml");

        // A premissa que torna o bug possivel — se ela cair, este teste perde o
        // sentido e quem mexer precisa saber disso.
        assert!(
            serde_norway::from_str::<crate::model::AppConfig>("   \n").is_ok(),
            "premissa: YAML em branco desserializa com sucesso para os defaults"
        );

        // O ultimo caso e o que `trim().is_empty()` deixava passar: um arquivo
        // que sobrou so com comentarios tem bytes, cai no MESMO
        // `AppConfig::default()` e faz a MESMA perda silenciosa de gate. E
        // criterio de YAML, nao de espaco em branco, que fecha os dois.
        for conteudo in ["", "   ", "\n\n", "  \n\t\n", "# so um comentario\n"] {
            fs::write(&path, conteudo).expect("seed");
            let erro = ConfigLoader::with_dir(&dir)
                .load()
                .expect_err("config sem conteudo tem de ser recusada");
            assert!(
                format!("{erro}").contains("vazio"),
                "o erro tem de dizer o que fazer: {erro}"
            );
        }

        let _ = fs::remove_dir_all(dir);
    }

    /// **O temporario nao pode ter nome que outro escritor saiba adivinhar.**
    ///
    /// Esta fatia declara dois escritores do mesmo `config.yml` — a CLI
    /// (`garra whatsapp link`/`logout`) e o gateway (`desligar_na_config()` →
    /// `set_channel_enabled` → `save`). Com o nome deterministico
    /// (`.config.yml.tmp`) e `create(true).truncate(true)` os dois abriam o
    /// MESMO arquivo, e o resultado era um tmp com fragmentos dos dois — que
    /// os dois entao renomeavam por cima da config.
    ///
    /// O teste planta um arquivo exatamente no nome antigo e exige que ele
    /// sobreviva intacto: com a construcao anterior ele seria truncado no
    /// `open`, entao a mutacao "voltar ao nome fixo" sai vermelha aqui.
    #[test]
    fn o_temporario_nao_usa_o_nome_deterministico_de_antes() {
        let dir = temp_dir("save-tmp-unico");
        fs::create_dir_all(&dir).expect("failed to create temp dir");
        let loader = ConfigLoader::with_dir(&dir);
        let config = loader.load().expect("defaults");

        let antigo = dir.join(".config.yml.tmp");
        fs::write(&antigo, b"escrita de outro processo").expect("planta o tmp antigo");

        loader
            .save(&config)
            .expect("a escrita nao pode depender do tmp antigo");

        assert_eq!(
            fs::read(&antigo).expect("o tmp plantado tem de continuar la"),
            b"escrita de outro processo",
            "o nome do temporario nao pode ser adivinhavel: este arquivo e o que \
             o outro escritor estaria no meio de escrever"
        );
        assert!(
            dir.join("config.yml").is_file(),
            "e a config tem de ter sido gravada assim mesmo"
        );

        let _ = fs::remove_dir_all(dir);
    }

    /// **O `create_new` pinado no caminho EXATO.**
    ///
    /// Os dois testes acima plantam no nome deterministico de antes do nonce,
    /// entao o que eles pinam e o NONCE: trocar `create_new(true)` por
    /// `create(true).truncate(true)` os deixa verdes, porque o caminho
    /// plantado ja nao e o caminho escrito. Aqui o nonce e injetado, o
    /// temporario e plantado no caminho que a escrita vai de fato usar, e o
    /// que se exige e que a escrita **recuse** em vez de passar por cima.
    ///
    /// E a licao que a fatia C aprendeu em `session::tmp_path_for`, aplicada
    /// ao outro call site do mesmo padrao.
    #[test]
    fn o_create_new_recusa_um_temporario_que_ja_exista_no_caminho_exato() {
        let dir = temp_dir("save-create-new");
        fs::create_dir_all(&dir).expect("failed to create temp dir");
        let path = dir.join("config.yml");

        const NONCE: u64 = 0x0123_4567_89ab_cdef;
        let tmp = tmp_path_for(&path, NONCE);
        fs::write(&tmp, b"de outro escritor").expect("planta no caminho exato");

        let erro = write_atomic_secret_with_nonce(&path, b"gateway:\n", NONCE)
            .expect_err("o temporario ja existe: a escrita tem de recusar, nao truncar");
        assert!(
            format!("{erro}").contains("failed to open"),
            "o erro tem de vir do `open`, e nao de outro ponto: {erro}"
        );
        assert_eq!(
            fs::read(&tmp).expect("o plantado continua la"),
            b"de outro escritor",
            "`create(true).truncate(true)` teria apagado isto"
        );

        let _ = fs::remove_dir_all(dir);
    }

    /// **E nem symlink plantado no caminho do temporario e seguido.**
    ///
    /// Nome previsivel mais `create(true)` seguia um symlink: o alvo dele e que
    /// receberia a config inteira e o `chmod 0600`. `create_new` recusa abrir
    /// qualquer coisa que ja exista. Este teste cobre o caso que o anterior
    /// nao cobre — la o plantado e um arquivo comum, e truncar um arquivo
    /// comum estraga o do vizinho; aqui o plantado redireciona a escrita para
    /// fora do diretorio.
    #[cfg(unix)]
    #[test]
    fn o_temporario_nao_segue_symlink_plantado_no_nome_antigo() {
        let dir = temp_dir("save-tmp-symlink");
        fs::create_dir_all(&dir).expect("failed to create temp dir");
        let vitima = dir.join("vitima.txt");
        fs::write(&vitima, b"conteudo da vitima").expect("vitima");
        std::os::unix::fs::symlink(&vitima, dir.join(".config.yml.tmp")).expect("symlink");

        let loader = ConfigLoader::with_dir(&dir);
        let config = loader.load().expect("defaults");
        loader.save(&config).expect("salva");

        assert_eq!(
            fs::read(&vitima).expect("vitima"),
            b"conteudo da vitima",
            "a escrita nao pode ter atravessado o symlink"
        );

        let _ = fs::remove_dir_all(dir);
    }

    /// #1435: `write_secret_file` (o backup do import da politica) nasce
    /// 0600 e, com um symlink plantado no DESTINO, troca o link pelo arquivo
    /// em vez de escrever no alvo dele — o `rename` substitui a entrada do
    /// diretorio, nunca segue.
    #[cfg(unix)]
    #[test]
    fn write_secret_file_nasce_0600_e_nao_segue_symlink_no_destino() {
        use std::os::unix::fs::PermissionsExt;
        let dir = temp_dir("secret-file");
        fs::create_dir_all(&dir).expect("failed to create temp dir");
        let vitima = dir.join("vitima.txt");
        fs::write(&vitima, b"conteudo da vitima").expect("vitima");
        let destino = dir.join("config.yml.import-bak");
        std::os::unix::fs::symlink(&vitima, &destino).expect("symlink");

        super::write_secret_file(&destino, b"segredo").expect("grava");

        assert_eq!(fs::read(&vitima).expect("vitima"), b"conteudo da vitima");
        let meta = fs::symlink_metadata(&destino).expect("meta");
        assert!(meta.file_type().is_file(), "o link virou arquivo");
        assert_eq!(meta.permissions().mode() & 0o777, 0o600);
        assert_eq!(fs::read(&destino).expect("backup"), b"segredo");

        let _ = fs::remove_dir_all(dir);
    }

    /// E uma config de verdade continua carregando — a recusa acima nao pode
    /// ter virado "recusa tudo".
    #[test]
    fn load_aceita_config_yml_com_conteudo() {
        let dir = temp_dir("load-ok");
        fs::create_dir_all(&dir).expect("failed to create temp dir");
        fs::write(dir.join("config.yml"), "gateway:\n  host: \"127.0.0.1\"\n").expect("seed");
        assert!(ConfigLoader::with_dir(&dir).load().is_ok());
        let _ = fs::remove_dir_all(dir);
    }

    // #1620: guarda de placeholder na ingestao de GARRAIA_CONFIG_DIR.
    // Testes puros via config_dir_from_env (sem env global — edition 2024).

    #[test]
    fn env_com_placeholder_cai_no_config_dir_padrao() {
        for needle in crate::check::PLACEHOLDER_NEEDLES {
            let dir = ConfigLoader::config_dir_from_env(Some(needle.to_string()));
            let resolvido = dir.to_string_lossy();
            assert!(
                !resolvido.contains(needle),
                "placeholder {needle} nao pode sobreviver para o config_dir: {resolvido}"
            );
        }
    }

    #[test]
    fn env_com_valor_legitimo_e_respeitado() {
        let dir = ConfigLoader::config_dir_from_env(Some("/data/garra-real".to_owned()));
        assert_eq!(dir, std::path::PathBuf::from("/data/garra-real"));
    }

    #[test]
    fn env_ausente_vazia_ou_espacos_usa_o_default() {
        for valor in [None, Some(String::new()), Some("   ".to_owned())] {
            let dir = ConfigLoader::config_dir_from_env(valor);
            let resolvido = dir.to_string_lossy();
            for needle in crate::check::PLACEHOLDER_NEEDLES {
                assert!(
                    !resolvido.contains(needle),
                    "default nao pode conter placeholder {needle}: {resolvido}"
                );
            }
        }
    }
}
