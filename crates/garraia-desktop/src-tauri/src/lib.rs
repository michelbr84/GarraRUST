mod chat_bar;
mod commands;
mod gateway;
mod hotkey;
mod onboarding;
mod overlay;
mod setup;
mod tray;

use tauri::Manager;

#[tauri::command]
fn set_ignore_mouse(window: tauri::WebviewWindow, ignore: bool) {
    let _ = window.set_ignore_cursor_events(ignore);
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--autostart"]),
        ))
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            let visible = overlay::create_overlay(app.handle())?;

            // A chat bar lê/grava o estado gerenciado, então o manage() vem
            // antes da criação da janela.
            app.manage(chat_bar::ChatBarState::default());
            chat_bar::create_chat_bar(app.handle())?;

            let gw = gateway::launch(app.handle());

            // Store in managed state so the exit handler can reach it
            app.manage(gw.clone());

            tray::setup_tray(app.handle(), visible.clone(), gw)?;

            // Register global hotkeys (Alt+G overlay toggle, Ctrl+Space chat bar)
            hotkey::register_hotkeys(app.handle(), visible)?;

            // #1636: estado do Assistente de Primeiro Uso + abertura da janela
            // so no primeiro uso. O `manage` precede a abertura (os comandos
            // leem o estado gerenciado). A janela nasce DEPOIS do config copiado
            // abaixo, para a persona/modo terem um `config.yml` para escrever.
            app.manage(onboarding::OnboardingState::default());
            app.manage(setup::SetupState::default());

            // Copy default config if not present.
            //
            // #1240: o path vem do `ConfigLoader::default_config_dir()`, o
            // mesmo resolvedor que o sidecar `garraia start` usa — e o mesmo
            // que o comando `gateway_api_key` le. Antes daqui este bloco
            // reimplementava o path a mao (`app_config_dir().parent()/garraia`),
            // que casa com o do gateway nos tres SOs no caso default mas
            // ignora `GARRAIA_CONFIG_DIR` e o diretorio legado `~/.garraia`.
            // Com as duas pontas divergindo, o desktop leria a chave de um
            // arquivo e o gateway exigiria a do outro — de novo o 401 mudo.
            //
            // #1824: com um gateway de fora do app, a pasta e a DELE — copiar o
            // default ali (outro `default_provider`, `tool_confirmation_enabled:
            // false`) mudaria a outra instalacao no proximo restart dela.
            let gateway_de_fora =
                gateway::externo_efetivo(&garraia_config::ConfigLoader::default_config_dir())
                    .is_some();
            if let (false, Ok(resource_dir)) = (gateway_de_fora, app.path().resource_dir()) {
                let config_file =
                    garraia_config::ConfigLoader::default_config_dir().join("config.yml");
                if !config_file.exists() {
                    let src = resource_dir.join("config.default.yml");
                    if src.exists() {
                        if let Some(parent) = config_file.parent() {
                            std::fs::create_dir_all(parent).ok();
                        }
                        std::fs::copy(&src, &config_file).ok();
                    }
                }
            }

            // Com o config no lugar, abre o wizard se for a primeira vez.
            onboarding::abrir_se_primeiro_uso(app.handle());

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            set_ignore_mouse,
            commands::select_project_folder,
            commands::select_files,
            commands::notify_message,
            commands::hide_chat_bar,
            commands::set_chat_bar_expanded,
            commands::gateway_api_key,
            commands::check_for_updates,
            commands::install_update,
            onboarding::onboarding_estado,
            onboarding::onboarding_marcar_exibido,
            onboarding::onboarding_provedor_configurado,
            onboarding::onboarding_provedor_status,
            onboarding::onboarding_configurar_provedor,
            onboarding::onboarding_testar_provedor,
            onboarding::gateway_estado,
            onboarding::gateway_saude,
            onboarding::wa_iniciar_pareamento,
            onboarding::wa_cancelar_pareamento,
            onboarding::onboarding_validar_numero,
            onboarding::onboarding_aplicar_persona,
            onboarding::onboarding_aplicar_modo,
            onboarding::onboarding_fechar,
            onboarding::onboarding_reabrir,
            // #2084 (S01): escolhas e checkpoint do Garra Setup no MESMO
            // diretorio de config que o sidecar usa.
            setup::setup_escolhas_ler,
            setup::setup_escolhas_gravar,
            setup::setup_checkpoint_ler,
            setup::setup_checkpoint_gravar,
            setup::setup_atualizacao_preparar,
            // #2088 (S05): "Verificar meu computador" — sonda do host com
            // recomendacao de modelo local e motivo.
            setup::setup_verificar_computador,
            setup::setup_pacotes_preparo,
            setup::setup_plano_vista,
            // #2089 (S06): catalogo e prova real do provedor/modelo escolhido.
            setup::setup_provedor_opcoes,
            setup::setup_provedor_testar,
            setup::setup_nuvem_estado,
            // #2087 (S04): estado da credencial protegida — só leitura, sem segredo.
            setup::setup_credenciais_estado,
            setup::setup_credenciais_restaurar,
            setup::setup_credenciais_desbloquear,
            setup::setup_credenciais_desbloquear_so,
            setup::setup_credenciais_migrar_legado,
            // #2087 (S04-an): a chave que passou na prova do provedor fica no
            // cofre — sem isso o teste verde não deixava credencial nenhuma.
            setup::setup_provedor_credencial_gravar,
            // #2085 (S02): vista dos três diretórios (fixação por origem), só leitura.
            setup::setup_diretorios_vista,
            setup::setup_nuvem_iniciar,
            setup::setup_nuvem_retorno,
            setup::setup_nuvem_vincular,
            setup::setup_nuvem_confirmar,
            // #2090 (S105): conclusão do vínculo — prova a sessão e persiste no cofre.
            setup::setup_nuvem_concluir,
            // #2090 (S108): renovação do prazo, com o novo prazo regravado no cofre.
            setup::setup_nuvem_renovar,
            setup::setup_nuvem_cancelar,
            setup::setup_nuvem_desconectar,
            setup::setup_nuvem_login,
            // #2091 (S08): picker e resumo da etapa de canais, sem rede.
            setup::setup_canais_opcoes,
            setup::setup_canais_resumo,
            // #2085 (S02): download do artefato — o comando delega ao
            // transporte testado (`download_casca`) e emite `setup://download`.
            setup::setup_download_iniciar,
            setup::setup_download_cancelar,
            setup::setup_download_resolver,
            setup::setup_instalacao_preparar,
            // #2085 (S104): passo aprovado de elevação, só para ação `eleva: true`.
            setup::setup_instalacao_elevar,
            // #2085 (S100): executa a ação já preparada — sem elevação implícita.
            setup::setup_instalacao_executar,
            setup::setup_canais_verificar_telegram,
            // #2091 (S28): estado da associacao persistida ao abrir a etapa.
            setup::setup_canais_associacao_estado,
            // #2087 (S04-u): pareamento do Telegram com pulso proprio.
            setup::setup_canais_telegram_parear,
            setup::setup_canais_telegram_pulsar,
            // #2087 (S04-w): cancelamento da espera do pareamento na tela.
            setup::setup_canais_telegram_cancelar,
            // #2092 (S09): convite/validacao do teste de conversa real.
            setup::setup_conversa_convidar,
            setup::setup_conversa_validar,
            // #2091 (S89): pareamento do WhatsApp na tela do Setup.
            setup::setup_canais_whatsapp_iniciar,
            setup::setup_canais_whatsapp_cancelar,
            setup::setup_canais_whatsapp_estado,
        ])
        .build(tauri::generate_context!())
        .expect("error while running garraia-desktop")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                // Flush final do estado da chat bar (o debounce de Moved pode
                // não ter disparado ainda).
                chat_bar::save_state(app);
                let gw = app.state::<gateway::GatewayHandle>();
                gateway::kill(&gw);
            }
        });
}
