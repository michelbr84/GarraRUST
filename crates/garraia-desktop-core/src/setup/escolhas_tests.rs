//! Testes do contrato de escolhas do Setup (#2084, item 1 do aceite).
//!
//! Cobrem validacao de destino (caminhos absolutos, distintos e sem
//! aninhamento), idioma EN/PT/ES/FR, backend, identidade e canal, e a
//! invalidacao seletiva derivada de uma mudanca de escolha.

use super::*;
use crate::onboarding::{Modo, OnboardingPersistido, VERSAO_PERSISTIDA};
use crate::provedor::Provedor;
use crate::setup::{Etapa, Intencao, Setup};

/// Caminho absoluto valido no SO do teste: as regras de caminho sao do SO e
/// o CI roda tambem no Windows.
fn abs(caminho: &str) -> String {
    if cfg!(windows) {
        format!("C:\\{}", caminho.trim_start_matches('/').replace('/', "\\"))
    } else {
        caminho.to_string()
    }
}

fn destino_de(programa: &str, dados: &str, modelos: &str) -> Result<Destino, ErroEscolha> {
    Destino::novo(abs(programa), abs(dados), abs(modelos))
}

fn destino(programa: &str, dados: &str, modelos: &str) -> Destino {
    destino_de(programa, dados, modelos).expect("destino de teste valido")
}

fn base() -> Escolhas {
    Escolhas::nova(
        Intencao::Instalar,
        destino("/opt/garra", "/home/u/.garra", "/home/u/.garra/modelos"),
    )
}

#[test]
fn idioma_cobre_os_quatro_e_tem_codigo_bcp47() {
    // O contrato do Setup promete EN/PT/ES/FR (#2086); o codigo e o que vai
    // para `agent.system_prompt` e para a interface.
    assert_eq!(Idioma::PtBr.codigo(), "pt-BR");
    assert_eq!(Idioma::En.codigo(), "en");
    assert_eq!(Idioma::Es.codigo(), "es");
    assert_eq!(Idioma::Fr.codigo(), "fr");
    assert_eq!(Idioma::default(), Idioma::PtBr);
}

#[test]
fn destino_recusa_caminho_relativo() {
    let e = Destino::novo("opt/garra", abs("/d"), abs("/m")).unwrap_err();
    assert_eq!(
        e,
        ErroEscolha::CaminhoRelativo {
            campo: Campo::Programa
        }
    );
    let e = Destino::novo(abs("/opt/garra"), "dados", abs("/m")).unwrap_err();
    assert_eq!(
        e,
        ErroEscolha::CaminhoRelativo {
            campo: Campo::Dados
        }
    );
    let e = Destino::novo(abs("/opt/garra"), abs("/d"), "modelos").unwrap_err();
    assert_eq!(
        e,
        ErroEscolha::CaminhoRelativo {
            campo: Campo::Modelos
        }
    );
}

#[test]
fn destino_recusa_dois_campos_com_o_mesmo_caminho() {
    let e = destino_de("/opt/garra", "/opt/garra", "/m").unwrap_err();
    assert_eq!(
        e,
        ErroEscolha::CaminhosIguais {
            a: Campo::Programa,
            b: Campo::Dados
        }
    );
    // Normalizacao: `..` e `.` nao podem esconder a igualdade.
    let e = destino_de("/opt/garra", "/opt/x/../garra", "/m").unwrap_err();
    assert_eq!(
        e,
        ErroEscolha::CaminhosIguais {
            a: Campo::Programa,
            b: Campo::Dados
        }
    );
}

#[test]
fn destino_recusa_aninhamento_em_qualquer_direcao() {
    // Um campo dentro do outro faz o fallback de diretorio atingir outra area
    // (dados apagados junto com o programa, ou vice-versa). Recusa os dois
    // sentidos.
    let e = destino_de("/opt/garra", "/opt/garra/dados", "/m").unwrap_err();
    assert_eq!(
        e,
        ErroEscolha::CaminhoContido {
            interno: Campo::Dados,
            externo: Campo::Programa
        }
    );
    let e = destino_de("/opt/garra", "/opt", "/m").unwrap_err();
    assert_eq!(
        e,
        ErroEscolha::CaminhoContido {
            interno: Campo::Programa,
            externo: Campo::Dados
        }
    );
}

#[test]
fn destino_desserializado_com_ponto_duplo_ainda_e_pego_na_validacao() {
    // `validar()` roda sobre o que veio do disco, sem passar por `novo`:
    // a comparacao tem de normalizar para nao aceitar duas grafias do mesmo
    // diretorio.
    let documento = format!(
        r#"{{"programa":{:?},"dados":{:?},"modelos":{:?}}}"#,
        abs("/opt/garra"),
        abs("/opt/x/../garra"),
        abs("/m")
    );
    let cru: Destino = serde_json::from_str(&documento).unwrap();
    assert_eq!(
        cru.validar().unwrap_err(),
        ErroEscolha::CaminhosIguais {
            a: Campo::Programa,
            b: Campo::Dados
        }
    );
}

#[test]
fn destino_aceita_espacos_unicode_e_caixa() {
    let d = destino_de("/opt/Garrá IA", "/home/u/Dados Garra", "/home/u/模型os").unwrap();
    assert_eq!(d.programa.to_str(), Some(abs("/opt/Garrá IA").as_str()));
    // Prefixo textual nao e aninhamento: `/opt/garra2` nao esta dentro de
    // `/opt/garra`.
    destino_de("/opt/garra", "/opt/garra2", "/m").unwrap();
    // Modelos dentro de dados e o layout padrao, nao um conflito.
    destino_de("/opt/garra", "/home/u/.garra", "/home/u/.garra/modelos").unwrap();
}

#[test]
fn destino_aceita_raiz_normalizada_com_ponto() {
    // `.` no meio normaliza para o mesmo caminho, nao para "outro".
    let d = destino_de("/opt/./garra", "/d", "/m").unwrap();
    assert_eq!(d.programa.to_str(), Some(abs("/opt/garra").as_str()));
}

#[test]
fn identidade_usa_nome_padrao_e_recusa_vazio_ou_longo() {
    assert_eq!(Identidade::padrao().nome, "Garra");
    assert_eq!(Identidade::padrao().prompt, None);
    assert_eq!(
        Identidade::nova("   ", None).unwrap_err(),
        ErroEscolha::NomeVazio
    );
    let longo = "x".repeat(crate::onboarding::NOME_MAX_CHARS + 1);
    assert_eq!(
        Identidade::nova(&longo, None).unwrap_err(),
        ErroEscolha::NomeLongo
    );
    // Prompt em branco e o mesmo que nenhum; espacos em volta somem.
    let i = Identidade::nova("  Garra  ", Some("   ")).unwrap();
    assert_eq!(i.nome, "Garra");
    assert_eq!(i.prompt, None);
    let i = Identidade::nova("Garra", Some("  seja breve ")).unwrap();
    assert_eq!(i.prompt.as_deref(), Some("seja breve"));
}

#[test]
fn identidade_recusa_prompt_acima_do_teto() {
    let texto = "p".repeat(PROMPT_MAX_CHARS + 1);
    assert_eq!(
        Identidade::nova("Garra", Some(&texto)).unwrap_err(),
        ErroEscolha::PromptLongo
    );
}

#[test]
fn backend_mapeia_para_os_provedores_da_cli() {
    let online = Backend::online("anthropic/claude-sonnet-4").unwrap();
    assert_eq!(online.provedor(), Some(Provedor::Openrouter));
    let local = Backend::local("llama3.2").unwrap();
    assert_eq!(local.provedor(), Some(Provedor::Ollama));
    // Garra Cloud nao e um provedor local: nao ha chave a gravar pelo
    // `set-routing`, e o login Cloud e o fluxo dele.
    assert_eq!(Backend::GarraCloud.provedor(), None);
    assert_eq!(Backend::online("  ").unwrap_err(), ErroEscolha::ModeloVazio);
    assert_eq!(Backend::local("  ").unwrap_err(), ErroEscolha::ModeloVazio);
    let longo = "m".repeat(MODELO_MAX_CHARS + 1);
    assert_eq!(
        Backend::local(&longo).unwrap_err(),
        ErroEscolha::ModeloLongo
    );
}

#[test]
fn backend_online_api_mapeia_cada_servico_para_o_rotulo_do_set_routing() {
    use crate::instalacao::provedor_online::{Metodo as MetodoOficial, Provedor as Servico};

    let claude = Backend::online_api(
        Servico::Claude,
        MetodoOficial::ChaveApi,
        "claude-sonnet-4-5",
    )
    .expect("claude por chave e um metodo oficial");
    assert_eq!(claude.provedor(), Some(Provedor::Anthropic));
    assert_eq!(claude.provedor().map(Provedor::como_cli), Some("anthropic"));

    let openai = Backend::online_api(Servico::OpenAi, MetodoOficial::ChaveApi, "gpt-4.1-mini")
        .expect("openai por chave e um metodo oficial");
    assert_eq!(openai.provedor().map(Provedor::como_cli), Some("openai"));

    let por_chave = Backend::online_api(
        Servico::OpenRouter,
        MetodoOficial::ChaveApi,
        "z-ai/glm-5.3-flash",
    )
    .expect("openrouter por chave");
    assert_eq!(por_chave.provedor(), Some(Provedor::Openrouter));

    // ChatGPT e login no navegador: a rota e do login, nao do set-routing —
    // a mesma regra do Garra Cloud (`provedor == None`). O modelo escolhido
    // continua visivel para a tela e para o teste real.
    let chatgpt = Backend::online_api(Servico::ChatGpt, MetodoOficial::NavegadorOficial, "gpt-5.1")
        .expect("chatgpt usa o navegador oficial");
    assert_eq!(chatgpt.provedor(), None);
    assert_eq!(chatgpt.modelo(), Some("gpt-5.1"));

    // A escolha alimenta o mesmo `set-routing` que a CLI ja entende.
    let mut e = base();
    e.backend = claude;
    assert_eq!(e.config_efetiva().provedor, Some("anthropic"));
    assert_eq!(
        e.config_efetiva().modelo.as_deref(),
        Some("claude-sonnet-4-5")
    );

    // Modelo vazio continua recusado em qualquer servico.
    assert_eq!(
        Backend::online_api(Servico::OpenAi, MetodoOficial::ChaveApi, "  ").unwrap_err(),
        ErroEscolha::ModeloVazio
    );
}

#[test]
fn online_api_recusa_metodo_que_o_provedor_nao_oferece() {
    use crate::instalacao::provedor_online::{Metodo as MetodoOficial, Provedor as Servico};

    // Claude.ai segue sem integracao oficial: nem navegador nem cookie.
    assert_eq!(
        Backend::online_api(
            Servico::Claude,
            MetodoOficial::NavegadorOficial,
            "claude-sonnet-4-5"
        )
        .unwrap_err(),
        ErroEscolha::MetodoNaoSuportadoServico
    );
    // ChatGPT por chave de API nao e o fluxo publicado.
    assert_eq!(
        Backend::online_api(Servico::ChatGpt, MetodoOficial::ChaveApi, "gpt-5.1").unwrap_err(),
        ErroEscolha::MetodoNaoSuportadoServico
    );
}

#[test]
fn escolhas_v1_antigas_carregam_como_openrouter_por_chave() {
    use crate::instalacao::provedor_online::{Metodo as MetodoOficial, Provedor as Servico};

    // O formato gravado antes da #2089 nao tinha provedor/metodo; ler tem de
    // continuar valendo e apontar para o mesmo `llm.openrouter` de antes.
    let mut valor = serde_json::to_value(base()).unwrap();
    valor["backend"] = serde_json::json!({"tipo": "online", "modelo": "z-ai/glm-5.3-flash"});
    let e: Escolhas = serde_json::from_value(valor).unwrap();
    e.validar().unwrap();
    assert_eq!(e.backend.provedor(), Some(Provedor::Openrouter));

    // O que a casca grava hoje carrega servico e metodo e volta igual.
    let mut novo = base();
    novo.backend = Backend::online_api(
        Servico::Claude,
        MetodoOficial::ChaveApi,
        "claude-sonnet-4-5",
    )
    .unwrap();
    let texto = serde_json::to_string(&novo).unwrap();
    let volta: Escolhas = serde_json::from_str(&texto).unwrap();
    assert_eq!(volta.backend, novo.backend);
    assert_eq!(volta.backend.provedor(), Some(Provedor::Anthropic));
}

#[test]
fn arquivo_com_metodo_incompativel_e_recusado_na_leitura() {
    // Edicao manual/arquivo velho nao contorna a matriz de metodos: Claude por
    // navegador no disco e recusado, nao aceito "porque estava escrito".
    let mut valor = serde_json::to_value(base()).unwrap();
    valor["backend"] = serde_json::json!({
        "tipo": "online",
        "provedor": "claude",
        "autenticacao": "navegador_oficial",
        "modelo": "claude-sonnet-4-5"
    });
    let e: Escolhas = serde_json::from_value(valor).unwrap();
    assert_eq!(
        e.validar().unwrap_err(),
        ErroEscolha::MetodoNaoSuportadoServico
    );
}

#[test]
fn divergencias_tratam_login_e_metodo_como_troca_de_provedor() {
    use crate::instalacao::provedor_online::{Metodo as MetodoOficial, Provedor as Servico};

    // Cloud -> ChatGPT continua sendo troca de provedor mesmo quando nenhum
    // dos dois tem rotulo no `set-routing`: o login muda para outro servico.
    let cloud = base();
    let mut e = base();
    e.backend =
        Backend::online_api(Servico::ChatGpt, MetodoOficial::NavegadorOficial, "gpt-5.1").unwrap();
    assert_eq!(
        e.divergencias(&cloud),
        vec![Mudanca::Provedor, Mudanca::Modelo]
    );

    // Mesmo servico e modelo, autenticacao diferente: reabre o provedor.
    let chave = Backend::online_api(Servico::OpenRouter, MetodoOficial::ChaveApi, "z-ai/glm")
        .expect("openrouter por chave");
    let navegador = Backend::online_api(
        Servico::OpenRouter,
        MetodoOficial::NavegadorOficial,
        "z-ai/glm",
    )
    .expect("openrouter aceita navegador oficial");
    let mut antes = base();
    antes.backend = chave;
    let mut depois = antes.clone();
    depois.backend = navegador;
    assert_eq!(depois.divergencias(&antes), vec![Mudanca::Provedor]);

    // Servico diferente com o mesmo modelo: so provedor (nao invalida por
    // modelo, que nao mudou).
    depois.backend =
        Backend::online_api(Servico::OpenAi, MetodoOficial::ChaveApi, "z-ai/glm").unwrap();
    assert_eq!(depois.divergencias(&antes), vec![Mudanca::Provedor]);
}

#[test]
fn escolhas_novas_sao_validas_e_versionadas() {
    let e = base();
    assert_eq!(e.versao, VERSAO_ESCOLHAS);
    assert_eq!(e.idioma, Idioma::PtBr);
    assert_eq!(e.backend, Backend::GarraCloud);
    assert_eq!(e.canal, Canal::Nenhum);
    assert!(!e.credencial_provedor);
    assert!(!e.credencial_canal);
    e.validar().unwrap();
}

#[test]
fn divergencias_sao_seletivas_e_em_ordem_fixa() {
    let anterior = base();

    let mut e = anterior.clone();
    e.destino = destino(
        "/opt/garra-novo",
        "/home/u/.garra",
        "/home/u/.garra/modelos",
    );
    assert_eq!(e.divergencias(&anterior), vec![Mudanca::Diretorio]);

    // Idioma nao invalida evidencia nenhuma.
    let mut e = anterior.clone();
    e.idioma = Idioma::Fr;
    assert!(e.divergencias(&anterior).is_empty());

    // Trocar Cloud por Online muda provedor e modelo.
    let mut e = anterior.clone();
    e.backend = Backend::online("openai/gpt-4o").unwrap();
    assert_eq!(
        e.divergencias(&anterior),
        vec![Mudanca::Provedor, Mudanca::Modelo]
    );

    // Mesmo provedor, modelo novo: so modelo.
    let mut b = anterior.clone();
    b.backend = Backend::online("openai/gpt-4o").unwrap();
    let mut e = b.clone();
    e.backend = Backend::online("openai/gpt-4o-mini").unwrap();
    assert_eq!(e.divergencias(&b), vec![Mudanca::Modelo]);

    // Identidade: nome ou prompt.
    let mut e = anterior.clone();
    e.identidade = Identidade::nova("Nina", None).unwrap();
    assert_eq!(e.divergencias(&anterior), vec![Mudanca::Identidade]);
    let mut e = anterior.clone();
    e.identidade = Identidade::nova("Garra", Some("seja breve")).unwrap();
    assert_eq!(e.divergencias(&anterior), vec![Mudanca::Identidade]);

    // Canal e credencial do canal sao mudancas distintas.
    let mut e = anterior.clone();
    e.canal = Canal::Telegram;
    assert_eq!(e.divergencias(&anterior), vec![Mudanca::Canal]);
    let mut c = anterior.clone();
    c.canal = Canal::Telegram;
    let mut e = c.clone();
    e.credencial_canal = true;
    assert_eq!(e.divergencias(&c), vec![Mudanca::CredencialDoCanal]);

    // Credencial do provedor: presenca, nunca o valor (nao ha campo para ele).
    let mut e = anterior.clone();
    e.credencial_provedor = true;
    assert_eq!(
        e.divergencias(&anterior),
        vec![Mudanca::CredencialDoProvedor]
    );
}

#[test]
fn divergencias_de_mudanca_dupla_seguem_a_ordem_de_mudanca() {
    let anterior = base();
    let mut e = anterior.clone();
    e.destino = destino("/opt/outro", "/d2", "/m2");
    e.identidade = Identidade::nova("Nina", None).unwrap();
    e.canal = Canal::Ambos;
    assert_eq!(
        e.divergencias(&anterior),
        vec![Mudanca::Diretorio, Mudanca::Identidade, Mudanca::Canal]
    );
}

#[test]
fn aplicar_reabre_so_as_etapas_afetadas() {
    let anterior = base();
    let mut s = Setup::novo(Intencao::Instalar);
    for etapa in Etapa::TODAS {
        s.iniciar(etapa).unwrap();
        if etapa == Etapa::Preparacao {
            // Preparacao so se valida com o pre-voo coletado.
            let pre_voo =
                crate::instalacao::PreVoo::new(vec![crate::instalacao::verificar_espaco(10, 10)]);
            s.validar_preparacao(&pre_voo).unwrap();
        } else if etapa == Etapa::TesteConversa {
            // Teste de Conversa so se valida com a evidencia correlacionada.
            let (ev, ctx) = super::tests::conversa_ok();
            s.validar_teste_conversa(&ev, &ctx).unwrap();
        } else {
            s.validar(etapa).unwrap();
        }
    }
    let mut e = anterior.clone();
    e.identidade = Identidade::nova("Nina", None).unwrap();
    let reabertas = e.aplicar(&anterior, &mut s);
    assert_eq!(reabertas, vec![Etapa::Identidade, Etapa::TesteConversa]);
    assert_eq!(s.estado(Etapa::Idioma), crate::setup::EstadoEtapa::Validado);
    assert_eq!(
        s.estado(Etapa::Destino),
        crate::setup::EstadoEtapa::Validado
    );
}

#[test]
fn escolhas_serializam_com_versao_e_recusam_campo_desconhecido() {
    let e = base();
    let json = serde_json::to_string(&e).unwrap();
    assert!(json.contains("\"versao\":1"), "{json}");
    let volta: Escolhas = serde_json::from_str(&json).unwrap();
    assert_eq!(volta, e);

    let mut valor: serde_json::Value = serde_json::from_str(&json).unwrap();
    valor["campo_que_nao_existe"] = serde_json::json!(true);
    let erro = serde_json::from_value::<Escolhas>(valor).unwrap_err();
    assert!(erro.to_string().contains("unknown field"), "{erro}");
}

// --- Persistencia e migracao do onboarding legado (#2084, S01) ---

fn persistido(concluido: bool, modo: Option<Modo>) -> OnboardingPersistido {
    OnboardingPersistido {
        concluido,
        modo,
        versao: VERSAO_PERSISTIDA,
    }
}

#[test]
fn migracao_do_onboarding_preserva_so_o_que_o_arquivo_prova() {
    let destino = destino("/opt/garra", "/home/u/.garra", "/home/u/.garra/modelos");
    let e = Escolhas::do_onboarding(
        &persistido(true, Some(Modo::Dedicado)),
        Intencao::Atualizar,
        destino.clone(),
    );

    // O que o onboarding concluido prova: o canal WhatsApp e a sessao salva.
    assert_eq!(e.canal, Canal::Whatsapp);
    assert!(e.credencial_canal, "o pareamento concluido deixou sessao");
    assert!(
        !e.credencial_provedor,
        "onboarding nunca gravou chave de provedor"
    );

    // O que ele nao guarda continua no default, sem invencao.
    assert_eq!(e.intencao, Intencao::Atualizar);
    assert_eq!(e.destino, destino);
    assert_eq!(e.idioma, Idioma::PtBr);
    assert_eq!(e.backend, Backend::GarraCloud);
    assert_eq!(e.identidade, Identidade::padrao());
    assert_eq!(e.versao, VERSAO_ESCOLHAS);
}

#[test]
fn migracao_sem_pareamento_concluido_nao_inventa_canal() {
    let destino = destino("/opt/garra", "/home/u/.garra", "/home/u/.garra/modelos");
    for p in [
        // Escolheu modo, mas o QR nunca concluiu: nao ha sessao.
        persistido(false, Some(Modo::Proprio)),
        // Concluido sem modo registrado: nada a preservar.
        persistido(true, None),
    ] {
        let e = Escolhas::do_onboarding(&p, Intencao::Instalar, destino.clone());
        assert_eq!(e.canal, Canal::Nenhum, "{p:?}");
        assert!(!e.credencial_canal, "{p:?}");
    }
}

#[test]
fn gravar_e_ler_escolhas_faz_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(ler_escolhas(dir.path()).unwrap(), None, "primeira execucao");

    let e = base();
    gravar_escolhas(dir.path(), &e).unwrap();
    assert_eq!(ler_escolhas(dir.path()).unwrap(), Some(e));
    assert!(arquivo_escolhas(dir.path()).ends_with(ARQUIVO_ESCOLHAS));
}

#[test]
fn documento_invalido_nunca_chega_ao_disco_e_nao_apaga_o_anterior() {
    let dir = tempfile::tempdir().unwrap();
    let valido = base();
    gravar_escolhas(dir.path(), &valido).unwrap();

    // Destino com programa == dados: invalido por construcao (campos pub).
    let mut invalido = valido.clone();
    invalido.destino = Destino {
        programa: valido.destino.programa.clone(),
        dados: valido.destino.programa.clone(),
        modelos: valido.destino.modelos.clone(),
    };
    let erro = gravar_escolhas(dir.path(), &invalido).unwrap_err();
    assert!(
        matches!(
            erro,
            ErroEscolhasDisco::Invalido(ErroEscolha::CaminhosIguais {
                a: Campo::Programa,
                b: Campo::Dados
            })
        ),
        "{erro:?}"
    );

    // O documento anterior sobreviveu intacto.
    assert_eq!(ler_escolhas(dir.path()).unwrap(), Some(valido));
}

#[test]
fn leitura_recusa_versao_incompativel_campo_desconhecido_e_destino_invalido() {
    let dir = tempfile::tempdir().unwrap();

    let mut valor = serde_json::to_value(base()).unwrap();
    valor["versao"] = serde_json::json!(2);
    std::fs::write(arquivo_escolhas(dir.path()), valor.to_string()).unwrap();
    let erro = ler_escolhas(dir.path()).unwrap_err();
    assert!(
        matches!(
            erro,
            ErroEscolhasDisco::Invalido(ErroEscolha::VersaoIncompativel { encontrada: 2 })
        ),
        "{erro:?}"
    );

    let mut valor = serde_json::to_value(base()).unwrap();
    valor["extra"] = serde_json::json!(1);
    std::fs::write(arquivo_escolhas(dir.path()), valor.to_string()).unwrap();
    let erro = ler_escolhas(dir.path()).unwrap_err();
    assert!(matches!(erro, ErroEscolhasDisco::Formato(_)), "{erro:?}");

    // Documento sintaticamente valido mas com destino relativo: validar() roda
    // na leitura.
    let mut valor = serde_json::to_value(base()).unwrap();
    valor["destino"]["dados"] = serde_json::json!("dados/relativo");
    std::fs::write(arquivo_escolhas(dir.path()), valor.to_string()).unwrap();
    let erro = ler_escolhas(dir.path()).unwrap_err();
    assert!(
        matches!(
            erro,
            ErroEscolhasDisco::Invalido(ErroEscolha::CaminhoRelativo {
                campo: Campo::Dados
            })
        ),
        "{erro:?}"
    );
}

// ── Configuracao efetiva: a mesma decisao para CLI e Desktop (#2084) ────────

#[test]
fn config_efetiva_online_aponta_openrouter_com_modelo_idioma_e_prompt() {
    let mut e = base();
    e.backend = Backend::online("openai/gpt-4.1-mini").unwrap();
    e.idioma = Idioma::En;
    e.identidade = Identidade::nova("Nina", Some("seja breve")).unwrap();

    let efetiva = e.config_efetiva();
    assert_eq!(efetiva.provedor, Some("openrouter"));
    assert_eq!(efetiva.modelo.as_deref(), Some("openai/gpt-4.1-mini"));
    assert_eq!(efetiva.idioma, "en");
    assert_eq!(efetiva.prompt, PromptEfetivo::Definir("seja breve".into()));
}

#[test]
fn config_efetiva_local_aponta_ollama_e_garra_cloud_nao_escolhe_provedor() {
    let mut local = base();
    local.backend = Backend::local("qwen3:8b").unwrap();
    let efetiva = local.config_efetiva();
    assert_eq!(efetiva.provedor, Some("ollama"));
    assert_eq!(efetiva.modelo.as_deref(), Some("qwen3:8b"));

    // Garra Cloud: o login dele e o dono do roteamento; o Setup nao inventa
    // provedor nem modelo que a escolha nao tem.
    let cloud = base();
    let efetiva = cloud.config_efetiva();
    assert_eq!(efetiva.provedor, None);
    assert_eq!(efetiva.modelo, None);
    assert_eq!(efetiva.idioma, "pt-BR");
    assert_eq!(efetiva.prompt, PromptEfetivo::Preservar);
}

#[test]
fn config_efetiva_usa_os_mesmos_rotulos_do_set_routing_da_cli() {
    // A CLI grava a chave `llm.<provider>` e `agent.default_provider` com o
    // mesmo rotulo que `Provedor::como_cli`; um nome divergente aqui faria o
    // Desktop gravar uma config que a CLI nao le.
    let mut e = base();
    e.backend = Backend::online("m").unwrap();
    assert_eq!(
        e.config_efetiva().provedor,
        Some(Provedor::Openrouter.como_cli())
    );
    e.backend = Backend::local("m").unwrap();
    assert_eq!(
        e.config_efetiva().provedor,
        Some(Provedor::Ollama.como_cli())
    );
}

// ── Prompt: preservar, definir e restaurar o padrao (#2086, S03) ────────────

#[test]
fn prompt_vazio_preserva_e_nunca_restaura_o_padrao() {
    // Limpar o campo nao e a acao de restaurar: um upgrade com o campo vazio
    // nao pode apagar o prompt que o operador ja tinha.
    let i = Identidade::nova("Garra", Some("   ")).unwrap();
    assert!(!i.prompt_padrao);
    assert_eq!(i.prompt_efetivo(), PromptEfetivo::Preservar);
    assert_eq!(
        Identidade::padrao().prompt_efetivo(),
        PromptEfetivo::Preservar
    );
}

#[test]
fn restaurar_padrao_e_acao_separada_e_definir_depois_desfaz() {
    let definida = Identidade::nova("Nina", Some("seja breve")).unwrap();
    let restaurada = definida.clone().restaurar_prompt_padrao();
    assert_eq!(
        restaurada.nome, "Nina",
        "restaurar o prompt nao mexe no nome"
    );
    assert_eq!(restaurada.prompt, None);
    assert_eq!(restaurada.prompt_efetivo(), PromptEfetivo::RestaurarPadrao);
    restaurada.validar().unwrap();

    // Definir um prompt de novo cancela o pedido de restaurar.
    let redefinida = Identidade::nova(&restaurada.nome, Some("outro")).unwrap();
    assert!(!redefinida.prompt_padrao);
    assert_eq!(
        redefinida.prompt_efetivo(),
        PromptEfetivo::Definir("outro".into())
    );
}

#[test]
fn restaurar_padrao_com_prompt_definido_e_recusado_ao_validar() {
    let mut i = Identidade::nova("Garra", Some("seja breve")).unwrap();
    i.prompt_padrao = true;
    assert_eq!(i.validar().unwrap_err(), ErroEscolha::PromptContraditorio);

    let mut e = base();
    e.identidade = i;
    assert_eq!(e.validar().unwrap_err(), ErroEscolha::PromptContraditorio);
}

#[test]
fn restaurar_padrao_e_mudanca_de_identidade() {
    let anterior = base();
    let mut e = anterior.clone();
    e.identidade = Identidade::padrao().restaurar_prompt_padrao();
    assert_eq!(e.divergencias(&anterior), vec![Mudanca::Identidade]);
    assert_eq!(e.config_efetiva().prompt, PromptEfetivo::RestaurarPadrao);
}

#[test]
fn prompt_padrao_falso_nao_aparece_no_json_e_documento_antigo_continua_valido() {
    // Documento gravado antes do campo: sem `prompt_padrao`, le como `false`.
    let e = base();
    let json = serde_json::to_string(&e).unwrap();
    assert!(!json.contains("prompt_padrao"), "{json}");
    let lido: Escolhas = serde_json::from_str(&json).unwrap();
    assert_eq!(lido, e);

    // O pedido de restaurar sobrevive a ida e volta pelo disco.
    let dir = tempfile::tempdir().unwrap();
    let mut e = base();
    e.identidade = Identidade::padrao().restaurar_prompt_padrao();
    gravar_escolhas(dir.path(), &e).unwrap();
    let lido = ler_escolhas(dir.path()).unwrap().unwrap();
    assert_eq!(lido.config_efetiva().prompt, PromptEfetivo::RestaurarPadrao);
}

#[test]
fn documento_contraditorio_no_disco_e_recusado() {
    let dir = tempfile::tempdir().unwrap();
    let mut e = base();
    e.identidade.prompt = Some("seja breve".into());
    let mut v = serde_json::to_value(&e).unwrap();
    v["identidade"]["prompt_padrao"] = serde_json::Value::Bool(true);
    std::fs::write(
        arquivo_escolhas(dir.path()),
        serde_json::to_vec(&v).unwrap(),
    )
    .unwrap();
    let erro = ler_escolhas(dir.path()).unwrap_err();
    assert!(
        matches!(
            erro,
            ErroEscolhasDisco::Invalido(ErroEscolha::PromptContraditorio)
        ),
        "{erro:?}"
    );
}

#[test]
fn consumir_restauracao_nao_e_mudanca_de_identidade() {
    let mut pedido = base();
    pedido.identidade = Identidade::nova("Nina", None)
        .unwrap()
        .restaurar_prompt_padrao();
    let mut consumido = pedido.clone();
    assert!(consumido.consumir_restauracao_do_prompt());
    assert!(!consumido.consumir_restauracao_do_prompt(), "uma vez so");
    assert_eq!(consumido.config_efetiva().prompt, PromptEfetivo::Preservar);
    // Consumir o pedido nao reabre a etapa de identidade.
    assert!(consumido.divergencias(&pedido).is_empty());
}

/// Jornada inteira validada e aceite final gravado (para provar que uma
/// escolha nova derruba a evidencia que ela afeta).
fn setup_concluido() -> Setup {
    let mut s = Setup::novo(Intencao::Instalar);
    for etapa in Etapa::TODAS {
        s.iniciar(etapa).unwrap();
        if etapa == Etapa::Preparacao {
            let pre_voo =
                crate::instalacao::PreVoo::new(vec![crate::instalacao::verificar_espaco(10, 10)]);
            s.validar_preparacao(&pre_voo).unwrap();
        } else if etapa == Etapa::TesteConversa {
            let (ev, ctx) = super::tests::conversa_ok();
            s.validar_teste_conversa(&ev, &ctx).unwrap();
        } else {
            s.validar(etapa).unwrap();
        }
    }
    s.concluir().unwrap();
    s
}

fn escolhas_online(modelo: &str) -> Escolhas {
    let mut e = base();
    e.backend = Backend::online(modelo).unwrap();
    e
}

#[test]
fn gravar_escolhas_invalidando_troca_de_modelo_derruba_inteligencia_e_teste() {
    let dir = tempfile::tempdir().unwrap();
    let anterior = escolhas_online("modelo-a");
    gravar_escolhas(dir.path(), &anterior).unwrap();
    let s = setup_concluido();
    gravar_checkpoint(dir.path(), &s.checkpoint()).unwrap();

    let mut novas = anterior.clone();
    novas.backend = Backend::online("modelo-b").unwrap();
    let reabertas = gravar_escolhas_invalidando(dir.path(), &novas).unwrap();

    assert_eq!(reabertas, vec![Etapa::Inteligencia, Etapa::TesteConversa]);
    let lido = ler_checkpoint(dir.path()).unwrap().unwrap();
    assert_eq!(
        lido.etapas.get(&Etapa::Inteligencia),
        Some(&EstadoEtapa::NaoIniciado)
    );
    assert_eq!(
        lido.etapas.get(&Etapa::TesteConversa),
        Some(&EstadoEtapa::NaoIniciado)
    );
    assert_eq!(
        lido.etapas.get(&Etapa::Destino),
        Some(&EstadoEtapa::Validado)
    );
    assert!(!lido.concluido, "aceite final cai quando a evidencia cai");
    assert_eq!(ler_escolhas(dir.path()).unwrap(), Some(novas));
}

#[test]
fn gravar_escolhas_invalidando_idioma_nao_toca_no_checkpoint() {
    let dir = tempfile::tempdir().unwrap();
    let anterior = base();
    gravar_escolhas(dir.path(), &anterior).unwrap();
    let s = setup_concluido();
    gravar_checkpoint(dir.path(), &s.checkpoint()).unwrap();
    let antes = std::fs::read(arquivo_checkpoint(dir.path())).unwrap();

    let mut novas = anterior.clone();
    novas.idioma = Idioma::En;
    let reabertas = gravar_escolhas_invalidando(dir.path(), &novas).unwrap();

    assert!(reabertas.is_empty(), "{reabertas:?}");
    let depois = std::fs::read(arquivo_checkpoint(dir.path())).unwrap();
    assert_eq!(antes, depois, "trocar idioma nao pode mexer no checkpoint");
    assert_eq!(ler_escolhas(dir.path()).unwrap(), Some(novas));
}

#[test]
fn gravar_escolhas_invalidando_sem_checkpoint_so_grava_as_escolhas() {
    let dir = tempfile::tempdir().unwrap();
    let novas = base();
    let reabertas = gravar_escolhas_invalidando(dir.path(), &novas).unwrap();
    assert!(reabertas.is_empty(), "{reabertas:?}");
    assert!(ler_checkpoint(dir.path()).unwrap().is_none());
    assert_eq!(ler_escolhas(dir.path()).unwrap(), Some(novas));
}

#[test]
fn gravar_escolhas_invalidando_recusa_documento_invalido_sem_tocar_em_nada() {
    let dir = tempfile::tempdir().unwrap();
    let anterior = escolhas_online("modelo-a");
    gravar_escolhas(dir.path(), &anterior).unwrap();
    let s = setup_concluido();
    gravar_checkpoint(dir.path(), &s.checkpoint()).unwrap();
    let escolhas_antes = std::fs::read(arquivo_escolhas(dir.path())).unwrap();
    let checkpoint_antes = std::fs::read(arquivo_checkpoint(dir.path())).unwrap();

    let mut invalidas = anterior.clone();
    invalidas.backend = Backend::online("modelo-b").unwrap();
    invalidas.versao = 99;
    let erro = gravar_escolhas_invalidando(dir.path(), &invalidas).unwrap_err();
    assert!(
        matches!(
            erro,
            ErroEscolhasInvalidacao::Escolhas(ErroEscolhasDisco::Invalido(
                ErroEscolha::VersaoIncompativel { .. }
            ))
        ),
        "{erro:?}"
    );
    assert_eq!(
        std::fs::read(arquivo_escolhas(dir.path())).unwrap(),
        escolhas_antes
    );
    assert_eq!(
        std::fs::read(arquivo_checkpoint(dir.path())).unwrap(),
        checkpoint_antes
    );
}

#[test]
fn gravar_escolhas_invalidando_anterior_ilegivel_nao_preserva_evidencia() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(arquivo_escolhas(dir.path()), b"{ nao e json").unwrap();
    let s = setup_concluido();
    gravar_checkpoint(dir.path(), &s.checkpoint()).unwrap();

    let novas = base();
    let reabertas = gravar_escolhas_invalidando(dir.path(), &novas).unwrap();

    assert!(reabertas.contains(&Etapa::TesteConversa), "{reabertas:?}");
    let lido = ler_checkpoint(dir.path()).unwrap().unwrap();
    assert!(!lido.concluido);
    assert_ne!(
        lido.etapas.get(&Etapa::TesteConversa),
        Some(&EstadoEtapa::Validado)
    );
    assert_eq!(ler_escolhas(dir.path()).unwrap(), Some(novas));
}
