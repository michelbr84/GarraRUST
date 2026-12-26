//! Testes do adaptador de cofre sobre o protocolo Secret Service (#2087, S04).
//!
//! O transporte real (D-Bus) so entra no teste de integracao abaixo, que exige
//! um barramento de sessao com `org.freedesktop.secrets` e conta de teste
//! propria. A logica que decide estado, reaproveitamento de item e remocao e
//! exercitada aqui por um transporte falso, sem tocar no chaveiro do usuario.

use crate::cofre_servico::{
    APLICACAO, CofreSecretService, DesbloqueioDaAlternativa, EstadoColecao, Falha, ItemId,
    OrigemCofre, Transporte, atributos, cofre_do_alvo_com,
};
use crate::credenciais::{
    AcaoRecuperacao, Alvo, CampoCredencial, Cofre as _, ErroCofre, EstadoCofre, EstadoCredencial,
    Segredo,
};
use crate::instalacao::credenciais_desbloqueio::ResultadoDesbloqueio;

/// Item do chaveiro falso: id, atributos e valor.
type ItemFalso = (ItemId, Vec<(String, String)>, String);

#[derive(Default)]
struct Falso {
    itens: Vec<ItemFalso>,
    estado: EstadoColecao,
    falha_estado: Option<Falha>,
    falha_busca: Option<Falha>,
    falha_escrita: Option<Falha>,
    falha_desbloqueio: Option<Falha>,
    buscas: usize,
    criados: usize,
    apagados: usize,
    substituicoes: Vec<Option<ItemId>>,
    desbloqueios: usize,
}

impl Falso {
    fn com_estado(estado: EstadoColecao) -> Self {
        Self {
            estado,
            ..Self::default()
        }
    }
}

impl Transporte for Falso {
    fn estado_colecao(&mut self) -> Result<EstadoColecao, Falha> {
        if let Some(f) = self.falha_estado.clone() {
            return Err(f);
        }
        Ok(self.estado)
    }

    fn buscar(&mut self, attrs: &[(String, String)]) -> Result<Vec<ItemId>, Falha> {
        self.buscas += 1;
        if let Some(f) = self.falha_busca.clone() {
            return Err(f);
        }
        Ok(self
            .itens
            .iter()
            // Semantica do `SearchItems` real: o item casa quando carrega
            // TODO atributo da consulta (pode ter outros a mais).
            .filter(|(_, a, _)| {
                attrs
                    .iter()
                    .all(|(k, v)| a.iter().any(|(k2, v2)| k == k2 && v == v2))
            })
            .map(|(id, _, _)| id.clone())
            .collect())
    }

    fn obter(&mut self, item: &ItemId) -> Result<String, Falha> {
        self.itens
            .iter()
            .find(|(id, _, _)| id == item)
            .map(|(_, _, v)| v.clone())
            .ok_or(Falha::Ausente)
    }

    fn criar(
        &mut self,
        attrs: &[(String, String)],
        _rotulo: &str,
        valor: &str,
        substituir: Option<&ItemId>,
    ) -> Result<ItemId, Falha> {
        if let Some(f) = self.falha_escrita.clone() {
            return Err(f);
        }
        self.criados += 1;
        self.substituicoes.push(substituir.cloned());
        if let Some((_, _, v)) =
            substituir.and_then(|alvo| self.itens.iter_mut().find(|(id, _, _)| id == alvo))
        {
            *v = valor.to_string();
            return Ok(substituir.cloned().expect("alvo informado"));
        }
        let id = ItemId::from(format!("item-{}", self.itens.len()));
        self.itens
            .push((id.clone(), attrs.to_vec(), valor.to_string()));
        Ok(id)
    }

    fn apagar(&mut self, item: &ItemId) -> Result<(), Falha> {
        self.apagados += 1;
        let antes = self.itens.len();
        self.itens.retain(|(id, _, _)| id != item);
        if self.itens.len() == antes {
            return Err(Falha::Ausente);
        }
        Ok(())
    }

    fn desbloquear(&mut self) -> Result<(), Falha> {
        self.desbloqueios += 1;
        if let Some(falha) = self.falha_desbloqueio.clone() {
            return Err(falha);
        }
        self.estado = EstadoColecao::Aberta;
        Ok(())
    }
}

fn cofre(transporte: Falso) -> CofreSecretService<Falso> {
    CofreSecretService::novo(transporte)
}

fn alvo_api() -> Alvo {
    Alvo::new("conta-teste", CampoCredencial::ProvedorApi)
}

#[test]
fn estado_mapeia_colecao_trancada_para_bloqueado() {
    assert_eq!(
        cofre(Falso::com_estado(EstadoColecao::Trancada)).estado(),
        EstadoCofre::Bloqueado
    );
}

#[test]
fn estado_mapeia_colecao_aberta_para_disponivel() {
    assert_eq!(
        cofre(Falso::com_estado(EstadoColecao::Aberta)).estado(),
        EstadoCofre::Disponivel
    );
}

#[test]
fn estado_mapeia_ausencia_de_barramento_para_ausente() {
    assert_eq!(
        cofre(Falso::com_estado(EstadoColecao::Ausente)).estado(),
        EstadoCofre::Ausente
    );
}

#[test]
fn estado_mapeia_acesso_negado_para_sem_permissao() {
    let mut t = Falso::com_estado(EstadoColecao::Aberta);
    t.falha_estado = Some(Falha::SemPermissao);
    let mut c = cofre(t);
    assert_eq!(c.estado(), EstadoCofre::SemPermissao);
    let negado = ErroCofre::Indisponivel {
        estado: EstadoCofre::SemPermissao,
    };
    assert_eq!(c.ler(&alvo_api()).err(), Some(negado.clone()));
    assert_eq!(
        c.gravar(&alvo_api(), Segredo::novo("sk")).err(),
        Some(negado)
    );
    assert_eq!(c.transporte().criados, 0);
}

#[test]
fn falha_trancada_no_estado_e_bloqueado_em_todo_caminho() {
    let mut t = Falso::com_estado(EstadoColecao::Aberta);
    t.falha_estado = Some(Falha::Trancada);
    let c = cofre(t);
    assert_eq!(c.estado(), EstadoCofre::Bloqueado);
    assert_eq!(
        c.ler(&alvo_api()).err(),
        Some(ErroCofre::Indisponivel {
            estado: EstadoCofre::Bloqueado
        })
    );
}

#[test]
fn item_sem_valor_nao_aparece_como_credencial_configurada() {
    let mut t = Falso::com_estado(EstadoColecao::Aberta);
    t.itens.push((
        ItemId::from("orfao".to_string()),
        atributos(&alvo_api()),
        String::new(),
    ));
    let c = cofre(t);
    assert!(c.ler(&alvo_api()).unwrap().is_none());
}

#[test]
fn busca_ignora_item_que_nao_tem_todos_os_atributos_da_consulta() {
    let mut t = Falso::com_estado(EstadoColecao::Aberta);
    t.itens.push((
        ItemId::from("parcial".to_string()),
        vec![("application".to_string(), APLICACAO.to_string())],
        "de-outro-alvo".to_string(),
    ));
    let c = cofre(t);
    assert!(c.ler(&alvo_api()).unwrap().is_none());
}

#[test]
fn ler_sem_item_devolve_none_sem_erro() {
    let c = cofre(Falso::com_estado(EstadoColecao::Aberta));
    assert!(c.ler(&alvo_api()).unwrap().is_none());
}

#[test]
fn gravar_e_ler_devolvem_o_mesmo_valor() {
    let mut c = cofre(Falso::com_estado(EstadoColecao::Aberta));
    c.gravar(&alvo_api(), Segredo::novo("sk-teste-123"))
        .unwrap();
    let lido = c.ler(&alvo_api()).unwrap().unwrap();
    assert_eq!(lido.expor(), "sk-teste-123");
}

#[test]
fn gravar_troca_o_item_existente_sem_criar_duplicata() {
    let mut c = cofre(Falso::com_estado(EstadoColecao::Aberta));
    c.gravar(&alvo_api(), Segredo::novo("antigo")).unwrap();
    c.gravar(&alvo_api(), Segredo::novo("novo")).unwrap();
    assert_eq!(c.ler(&alvo_api()).unwrap().unwrap().expor(), "novo");
    assert_eq!(
        c.transporte().itens.len(),
        1,
        "nao pode sobrar credencial antiga"
    );
    assert_eq!(c.transporte().criados, 2);
}

#[test]
fn alvos_diferentes_nao_se_sobrescrevem() {
    let mut c = cofre(Falso::com_estado(EstadoColecao::Aberta));
    let bot = Alvo::new("bot-42", CampoCredencial::CanalBot);
    c.gravar(&alvo_api(), Segredo::novo("sk")).unwrap();
    c.gravar(&bot, Segredo::novo("token")).unwrap();
    assert_eq!(c.ler(&alvo_api()).unwrap().unwrap().expor(), "sk");
    assert_eq!(c.ler(&bot).unwrap().unwrap().expor(), "token");
}

#[test]
fn atributos_carregam_aplicacao_e_chave_sem_segredo() {
    let attrs = atributos(&alvo_api());
    let mapa: std::collections::BTreeMap<_, _> = attrs.into_iter().collect();
    assert_eq!(mapa.get("application").map(String::as_str), Some(APLICACAO));
    assert_eq!(
        mapa.get("chave").map(String::as_str),
        Some("provedor_api::conta-teste")
    );
    assert!(
        !mapa.values().any(|v| v.contains("sk-")),
        "atributo nao carrega credencial"
    );
}

#[test]
fn ler_com_cofre_trancado_e_recusado_sem_queda_para_texto() {
    let c = cofre(Falso::com_estado(EstadoColecao::Trancada));
    let erro = c.ler(&alvo_api()).unwrap_err();
    assert!(matches!(
        erro,
        ErroCofre::Indisponivel {
            estado: EstadoCofre::Bloqueado
        }
    ));
}

#[test]
fn gravar_com_cofre_trancado_nao_chama_o_backend() {
    let mut c = cofre(Falso::com_estado(EstadoColecao::Trancada));
    assert!(c.gravar(&alvo_api(), Segredo::novo("sk")).is_err());
    assert_eq!(c.transporte().criados, 0);
}

#[test]
fn falha_do_backend_na_leitura_vira_erro_recusado() {
    let mut t = Falso::com_estado(EstadoColecao::Aberta);
    t.falha_busca = Some(Falha::Recusado);
    let c = cofre(t);
    assert_eq!(c.ler(&alvo_api()).err(), Some(ErroCofre::Recusado));
}

#[test]
fn falha_na_releitura_e_recusada_para_nao_afirmar_valor_gravado() {
    let mut t = Falso::com_estado(EstadoColecao::Aberta);
    t.falha_escrita = Some(Falha::Recusado);
    let mut c = cofre(t);
    let erro = c.gravar(&alvo_api(), Segredo::novo("sk")).unwrap_err();
    assert_eq!(erro, ErroCofre::Recusado);
    assert!(
        c.ler(&alvo_api()).unwrap().is_none(),
        "nada pode ter entrado"
    );
}

#[test]
fn apagar_sem_item_e_idempotente() {
    let mut c = cofre(Falso::com_estado(EstadoColecao::Aberta));
    c.apagar(&alvo_api()).unwrap();
    assert_eq!(c.transporte().apagados, 0);
}

#[test]
fn apagar_remove_so_o_alvo() {
    let mut c = cofre(Falso::com_estado(EstadoColecao::Aberta));
    let bot = Alvo::new("bot-42", CampoCredencial::CanalBot);
    c.gravar(&alvo_api(), Segredo::novo("sk")).unwrap();
    c.gravar(&bot, Segredo::novo("token")).unwrap();
    c.apagar(&alvo_api()).unwrap();
    assert!(c.ler(&alvo_api()).unwrap().is_none());
    assert_eq!(c.ler(&bot).unwrap().unwrap().expor(), "token");
}

#[test]
fn observar_com_cofre_bloqueado_nao_le_o_valor() {
    let c = cofre(Falso::com_estado(EstadoColecao::Trancada));
    let estado = crate::credenciais::observar(&c, &alvo_api(), false).unwrap();
    assert_eq!(estado, EstadoCredencial::Bloqueado);
    assert_eq!(c.transporte().buscas, 0, "cofre trancado nao e consultado");
}

#[test]
fn desbloqueio_grafico_promove_o_cofre_para_disponivel() {
    let mut c = cofre(Falso::com_estado(EstadoColecao::Trancada));
    c.desbloquear().unwrap();
    assert_eq!(c.transporte().desbloqueios, 1);
    assert_eq!(c.estado(), EstadoCofre::Disponivel);
    c.gravar(&alvo_api(), Segredo::novo("sk")).unwrap();
}

#[test]
fn desbloqueio_que_falha_mantem_bloqueado() {
    let mut t = Falso::com_estado(EstadoColecao::Trancada);
    t.falha_desbloqueio = Some(Falha::Recusado);
    let c = cofre(t);
    assert_eq!(c.desbloquear(), Err(ErroCofre::Recusado));
    assert_eq!(c.estado(), EstadoCofre::Bloqueado);
}

/// Integracao real com o chaveiro do SO. Rodar apenas com
/// `GARRA_COFRE_INTEGRACAO=1` numa sessao em que o usuario aceite o uso do
/// proprio chaveiro; cria e apaga um item de conta de teste. `#[ignore]` para
/// o relatorio dizer "ignored" em vez de "ok" quando ele nao executa:
/// `GARRA_COFRE_INTEGRACAO=1 cargo test -p garraia-desktop-core -- --ignored integracao_chaveiro_real`.
#[test]
#[ignore = "usa o chaveiro real do usuario; rodar com GARRA_COFRE_INTEGRACAO=1 e --ignored"]
fn integracao_chaveiro_real_ida_e_volta() {
    assert_eq!(
        std::env::var("GARRA_COFRE_INTEGRACAO").as_deref(),
        Ok("1"),
        "defina GARRA_COFRE_INTEGRACAO=1 para usar o chaveiro real"
    );
    let conta = format!(
        "teste-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs()
    );
    let mut c = crate::cofre_servico::cofre_do_sistema();
    assert_eq!(
        c.estado(),
        EstadoCofre::Disponivel,
        "chaveiro precisa estar destrancado"
    );
    let alvo = Alvo::new(conta.clone(), CampoCredencial::ProvedorApi);
    c.gravar(&alvo, Segredo::novo("valor-teste")).unwrap();
    assert_eq!(c.ler(&alvo).unwrap().unwrap().expor(), "valor-teste");
    c.gravar(&alvo, Segredo::novo("valor-teste-2")).unwrap();
    assert_eq!(c.ler(&alvo).unwrap().unwrap().expor(), "valor-teste-2");
    c.apagar(&alvo).unwrap();
    assert!(
        c.ler(&alvo).unwrap().is_none(),
        "item de teste tem de sumir do chaveiro"
    );
}

/// Sem backend conectado a fabrica nao inventa cofre: responde `Ausente` e
/// toda operacao falha com `Indisponivel` — nunca cai para texto aberto.
#[test]
fn fabrica_sem_backend_devolve_indisponivel() {
    let mut c = crate::cofre_servico::cofre_com(|| None);
    assert_eq!(c.estado(), EstadoCofre::Ausente);
    let alvo = alvo_api();
    let indisponivel = |e: ErroCofre| {
        e == ErroCofre::Indisponivel {
            estado: EstadoCofre::Ausente,
        }
    };
    assert!(indisponivel(c.ler(&alvo).unwrap_err()));
    assert!(indisponivel(
        c.gravar(&alvo, Segredo::novo("sk")).unwrap_err()
    ));
    assert!(indisponivel(c.apagar(&alvo).unwrap_err()));
}

/// Com backend conectado a fabrica entrega o cofre de producao sobre aquele
/// transporte (aqui, o falso): grava, le e apaga pelo mesmo caminho do binario.
#[test]
fn fabrica_com_backend_entrega_cofre_sobre_o_transporte() {
    let mut c = crate::cofre_servico::cofre_com(|| {
        Some(Box::new(Falso::com_estado(EstadoColecao::Aberta)) as Box<dyn Transporte + Send>)
    });
    assert_eq!(c.estado(), EstadoCofre::Disponivel);
    let alvo = alvo_api();
    c.gravar(&alvo, Segredo::novo("valor")).unwrap();
    assert_eq!(c.ler(&alvo).unwrap().unwrap().expor(), "valor");
    c.apagar(&alvo).unwrap();
    assert!(c.ler(&alvo).unwrap().is_none());
}

/// Backend conectado mas colecao trancada: a fabrica propaga `Bloqueado`, que
/// e o estado que libera o desbloqueio grafico na UI — nao `Disponivel`.
#[test]
fn fabrica_com_backend_trancado_devolve_bloqueado() {
    let c = crate::cofre_servico::cofre_com(|| {
        Some(Box::new(Falso::com_estado(EstadoColecao::Trancada)) as Box<dyn Transporte + Send>)
    });
    assert_eq!(c.estado(), EstadoCofre::Bloqueado);
}

// ---------------------------------------------------------------------------
// Windows: codificacao do alvo e do blob do Credential Manager (#2087, S04).
// A parte pura roda aqui; a chamada Win32 (`CredReadW`/`CredWriteW`...) so
// compila no alvo Windows e e validada por `cargo check --target`.
// ---------------------------------------------------------------------------

use crate::cofre_servico::credenciais_windows::{
    BLOB_MAXIMO, atributos_do_nome, blob_de, itens_de, nome_alvo, valor_do_blob,
};

#[test]
fn busca_sem_item_no_credential_manager_nao_e_cofre_ausente() {
    // `CredEnumerateW` devolve `ERROR_NOT_FOUND` quando NENHUMA credencial casa
    // com o filtro -- o estado de toda instalacao nova. A busca tem de traduzir
    // isso para conjunto vazio: propagar `Ausente` fazia a primeira gravacao de
    // qualquer conta falhar como "cofre indisponivel" (reprovou em
    // `windows-latest`, 2026-12-21).
    let vazio = itens_de(
        Err(Falha::Ausente),
        &atr(&[("garra-campo", "provedor_api")]),
    )
    .expect("Ausente na busca = conjunto vazio, nao cofre ausente");
    assert!(vazio.is_empty());

    // Recusa de verdade continua recusa: nao se inventa vazio para mascarar.
    assert_eq!(
        itens_de(
            Err(Falha::Recusado),
            &atr(&[("garra-campo", "provedor_api")])
        )
        .unwrap_err(),
        Falha::Recusado
    );

    // Lista real passa pelo filtro: so o que casa os atributos vira item.
    let nomes = vec![
        nome_alvo(&atr(&[
            ("garra-campo", "provedor_api"),
            ("garra-conta", "teste"),
        ])),
        nome_alvo(&atr(&[("garra-campo", "bot"), ("garra-conta", "outro")])),
    ];
    let itens = itens_de(Ok(nomes), &atr(&[("garra-campo", "provedor_api")])).unwrap();
    assert_eq!(itens.len(), 1, "so a credencial do campo pedido");
}

fn atr(pares: &[(&str, &str)]) -> Vec<(String, String)> {
    pares
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

#[test]
fn nome_do_alvo_faz_ida_e_volta_e_ordena() {
    let pares = atr(&[
        ("campo", "provedor.api"),
        ("application", "garraia-setup"),
        ("conta", "openai"),
    ]);
    let nome = nome_alvo(&pares);
    assert_eq!(
        nome,
        "garraia-setup/application=garraia-setup;campo=provedor.api;conta=openai"
    );
    let devolta = atributos_do_nome(&nome).expect("nome canonico tem de voltar");
    assert_eq!(
        devolta,
        atr(&[
            ("application", "garraia-setup"),
            ("campo", "provedor.api"),
            ("conta", "openai"),
        ])
    );
}

#[test]
fn nome_do_alvo_escapa_separadores_e_unicode() {
    let pares = atr(&[
        ("conta", "usuário ç"),
        ("chave", "a/b;c=d%e"),
        ("application", "garraia-setup"),
    ]);
    let nome = nome_alvo(&pares);
    assert!(nome.starts_with("garraia-setup/"), "{nome}");
    assert_eq!(nome.matches('/').count(), 1, "{nome}");
    assert_eq!(nome.matches(';').count(), 2, "{nome}");
    assert_eq!(nome.matches('=').count(), 3, "{nome}");
    assert!(!nome.contains('á') && !nome.contains('ç'), "{nome}");
    assert_eq!(atributos_do_nome(&nome).expect("escapado volta"), {
        let mut esperado = pares;
        esperado.sort();
        esperado
    });
}

#[test]
fn nome_do_alvo_rejeita_nome_malformado() {
    for ruim in [
        "",
        "outra-app/application=x",
        "garraia-setup/",
        "garraia-setup/a",
        "garraia-setup/a=b;c",
        "garraia-setup/a=b;a=c",
        "garraia-setup/a=%zz",
        "garraia-setup/%61=b",
        "garraia-setup/:b=c",
    ] {
        assert!(
            atributos_do_nome(ruim).is_none(),
            "aceitou nome nao canonico: {ruim:?}"
        );
    }
}

#[test]
fn blob_ida_e_volta_em_utf16le_sem_bom() {
    let bytes = blob_de("olá").expect("cabe no limite");
    assert_eq!(bytes, vec![b'o', 0, b'l', 0, 0xE1, 0]);
    assert_eq!(valor_do_blob(&bytes).expect("utf-16le valido"), "olá");
}

#[test]
fn blob_rejeita_tamanho_impar_e_surrogate_orfao() {
    assert_eq!(valor_do_blob(&[0x41]).unwrap_err(), Falha::Recusado);
    assert_eq!(valor_do_blob(&[0x00, 0xD8]).unwrap_err(), Falha::Recusado);
    assert_eq!(valor_do_blob(&[0x00, 0xDC]).unwrap_err(), Falha::Recusado);
    assert_eq!(valor_do_blob(&[0x3D, 0xD8, 0x00, 0xDE]).unwrap(), "😀");
}

#[test]
fn blob_respeita_o_limite_do_credential_manager() {
    let exato = "a".repeat(BLOB_MAXIMO / 2);
    assert_eq!(blob_de(&exato).expect("limite incluido").len(), BLOB_MAXIMO);
    let excedente = "a".repeat(BLOB_MAXIMO / 2 + 1);
    assert_eq!(blob_de(&excedente).unwrap_err(), Falha::Recusado);
}

// ---------------------------------------------------------------------------
// macOS: atributos de servico/conta do Keychain (#2087, S04). A parte pura
// roda aqui; as chamadas `SecItem*` so compilam no alvo macOS e sao validadas
// por `cargo check --target x86_64-apple-darwin`.
// ---------------------------------------------------------------------------

use crate::cofre_servico::credenciais_macos::{
    PREDIO_SEGREDO_MAXIMO, conta_do_alvo, identidade, item_de, partes_do_item, servico_do_alvo,
    valor_de, valor_do_bytes,
};

fn alvo_de(campo: CampoCredencial, conta: &str) -> Alvo {
    Alvo::new(conta, campo)
}

#[test]
fn servico_e_conta_do_alvo_seguem_o_prefixo_e_o_atributo_logico() {
    let alvo = alvo_de(CampoCredencial::ProvedorApi, "openai");
    let atrs = atributos(&alvo);
    assert_eq!(
        servico_do_alvo(&atrs).expect("tem chave"),
        format!("garraia-setup/{}", "provedor_api%3A%3Aopenai")
    );
    assert_eq!(conta_do_alvo(&atrs).expect("tem conta"), "openai");
}

#[test]
fn identidade_escapa_separadores_e_unicode_sem_colidir() {
    let um = identidade(&atributos(&alvo_de(CampoCredencial::ProvedorApi, "a/b")));
    let dois = identidade(&atributos(&alvo_de(CampoCredencial::ProvedorApi, "a=?b")));
    assert_ne!(um, dois, "contas distintas nao podem virar o mesmo item");
    let (servico, conta) = um.expect("conta sem separador tem identidade");
    assert!(servico.starts_with("garraia-setup/"), "{servico}");
    assert_eq!(servico.matches('/').count(), 1, "{servico}");
    assert!(!conta.contains('/'), "{conta}");
    let unicode = identidade(&atributos(&alvo_de(
        CampoCredencial::ProvedorApi,
        "usuário ç",
    )));
    let (servico_u, conta_u) = unicode.expect("unicode");
    assert!(
        !servico_u.contains('á') && !conta_u.contains('ç'),
        "{servico_u} {conta_u}"
    );
}

#[test]
fn identidade_exige_chave_e_conta() {
    assert!(identidade(&[]).is_none());
    assert!(identidade(&atr(&[("application", "garraia-setup")])).is_none());
    assert!(identidade(&atr(&[("chave", "provedor.api::x")])).is_none());
    assert!(identidade(&atr(&[("conta", "x")])).is_none());
}

#[test]
fn item_de_volta_as_partes_e_rejeita_id_alheio() {
    let (servico, conta) =
        identidade(&atributos(&alvo_de(CampoCredencial::CanalBot, "bot:1"))).expect("identidade");
    let item = item_de(&servico, &conta);
    assert_eq!(
        partes_do_item(item.como_texto()),
        Some((servico.clone(), conta.clone()))
    );
    for ruim in [
        "",
        "outro-app/telegram.bot;x",
        "garraia-setup/x",
        "\u{1f}conta",
        "garraia-setup/%zz\u{1f}conta",
    ] {
        assert!(
            partes_do_item(ruim).is_none(),
            "aceitou id nao canonico: {ruim:?}"
        );
    }
}

#[test]
fn valor_do_segredo_e_utf8_e_respeita_o_teto() {
    assert_eq!(valor_de("olá").expect("cabe"), "olá".as_bytes());
    assert_eq!(
        valor_do_bytes("olá".as_bytes()).expect("utf8 valido"),
        "olá"
    );
    assert_eq!(valor_do_bytes(&[0xFF, 0xFE]).unwrap_err(), Falha::Recusado);
    let exato = "a".repeat(PREDIO_SEGREDO_MAXIMO);
    assert_eq!(
        valor_de(&exato).expect("limite incluido").len(),
        PREDIO_SEGREDO_MAXIMO
    );
    let excedente = "a".repeat(PREDIO_SEGREDO_MAXIMO + 1);
    assert_eq!(valor_de(&excedente).unwrap_err(), Falha::Recusado);
}

/// A fabrica do alvo entrega o chaveiro quando o SO responde, mesmo com o
/// caminho da alternativa disponivel: o servico do SO tem precedencia.
#[test]
fn fabrica_do_alvo_prefere_o_chaveiro_do_so() {
    let dir = tempfile::tempdir().unwrap();
    let mut alvo_cofre = cofre_do_alvo_com(
        || Some(Box::new(Falso::com_estado(EstadoColecao::Aberta)) as Box<dyn Transporte + Send>),
        dir.path().join("cofre.bin"),
    );

    assert_eq!(alvo_cofre.origem(), OrigemCofre::Servico);
    let alvo = alvo_api();
    alvo_cofre
        .cofre_mut()
        .gravar(&alvo, Segredo::novo("valor-servico"))
        .unwrap();
    assert_eq!(
        alvo_cofre.cofre().ler(&alvo).unwrap().unwrap().expor(),
        "valor-servico"
    );
    assert_eq!(
        alvo_cofre.desbloquear_com_senha("qualquer"),
        Err(DesbloqueioDaAlternativa::NaoSeAplica),
        "chaveiro do SO nao pede senha do cofre proprio"
    );
}

/// Sem backend de chaveiro o alvo NAO fica sem cofre e NAO cai para texto
/// aberto: entrega a alternativa criptografada bloqueada, que a tela
/// desbloqueia por senha. O segredo gravado nunca aparece em claro no disco.
#[test]
fn fabrica_do_alvo_sem_chaveiro_entrega_alternativa_bloqueada() {
    let dir = tempfile::tempdir().unwrap();
    let caminho = dir.path().join("cofre.bin");
    let mut alvo_cofre = cofre_do_alvo_com(|| None, caminho.clone());

    assert_eq!(alvo_cofre.origem(), OrigemCofre::AlternativaPropria);
    assert_eq!(alvo_cofre.cofre().estado(), EstadoCofre::Bloqueado);
    let alvo = alvo_api();
    assert_eq!(
        alvo_cofre.cofre().ler(&alvo).err(),
        Some(ErroCofre::Indisponivel {
            estado: EstadoCofre::Bloqueado
        }),
        "alternativa sem desbloqueio nao le"
    );
    assert!(
        !caminho.exists(),
        "nada e criado em disco antes do desbloqueio"
    );

    alvo_cofre
        .desbloquear_com_senha("senha-do-usuario-4d2a")
        .expect("primeiro desbloqueio cria o cofre proprio");
    assert_eq!(alvo_cofre.cofre().estado(), EstadoCofre::Disponivel);
    alvo_cofre
        .cofre_mut()
        .gravar(&alvo, Segredo::novo("sk-nao-pode-vazar"))
        .unwrap();
    assert_eq!(
        alvo_cofre.cofre().ler(&alvo).unwrap().unwrap().expor(),
        "sk-nao-pode-vazar"
    );

    let bruto = std::fs::read(&caminho).unwrap();
    let texto = String::from_utf8_lossy(&bruto);
    assert!(
        !texto.contains("sk-nao-pode-vazar"),
        "cofre proprio nao pode guardar o segredo em claro"
    );
    assert!(
        !texto.contains("senha-do-usuario-4d2a"),
        "cofre proprio nao pode guardar a senha em claro"
    );
}

/// Senha errada na alternativa nao troca a origem nem descarta o cofre ja
/// aberto no processo.
#[test]
fn senha_errada_na_alternativa_preserva_o_estado() {
    let dir = tempfile::tempdir().unwrap();
    let caminho = dir.path().join("cofre.bin");
    let mut primeiro = cofre_do_alvo_com(|| None, caminho.clone());
    primeiro.desbloquear_com_senha("senha-certa-77aa").unwrap();
    primeiro
        .cofre_mut()
        .gravar(&alvo_api(), Segredo::novo("valor-preservado"))
        .unwrap();
    drop(primeiro);

    let mut segundo = cofre_do_alvo_com(|| None, caminho.clone());
    assert_eq!(
        segundo.desbloquear_com_senha("senha-errada-77aa"),
        Err(DesbloqueioDaAlternativa::SenhaIncorreta)
    );
    assert_eq!(segundo.origem(), OrigemCofre::AlternativaPropria);
    assert_eq!(segundo.cofre().estado(), EstadoCofre::Bloqueado);

    segundo.desbloquear_com_senha("senha-certa-77aa").unwrap();
    assert_eq!(
        segundo.cofre().ler(&alvo_api()).unwrap().unwrap().expor(),
        "valor-preservado"
    );
}

/// O alvo do chaveiro do SO pede o desbloqueio gráfico e reavalia o estado
/// vivo: "Desbloqueado" só quando a releitura encontra o cofre disponível
/// (#2087, S04-y).
#[test]
fn alvo_do_servico_pede_o_dialogo_do_so_e_reavalia() {
    let alvo_cofre = cofre_do_alvo_com(
        || Some(Box::new(Falso::com_estado(EstadoColecao::Trancada)) as Box<dyn Transporte + Send>),
        "nao-usado.bin",
    );

    let resposta =
        alvo_cofre.desbloquear_grafico(&crate::instalacao::nuvem_persistencia::alvo(), 0);

    assert_eq!(
        resposta.resultado,
        ResultadoDesbloqueio::Desbloqueado,
        "estado vivo disponivel apos o pedido vira Desbloqueado"
    );
    assert!(!resposta.vista.alternativa);
    assert_eq!(resposta.vista.codigo, "credencial_nao_configurada");
}

/// Pedido aceito pelo SO que não destranca o cofre continua `NaoConcluido`:
/// a tela não pode prometer acesso.
#[test]
fn alvo_do_servico_que_nao_destranca_nao_promete_acesso() {
    let alvo_cofre = cofre_do_alvo_com(
        || {
            let mut falso = Falso::com_estado(EstadoColecao::Trancada);
            falso.falha_desbloqueio = Some(Falha::Recusado);
            Some(Box::new(falso) as Box<dyn Transporte + Send>)
        },
        "nao-usado.bin",
    );

    let resposta =
        alvo_cofre.desbloquear_grafico(&crate::instalacao::nuvem_persistencia::alvo(), 0);

    assert_eq!(resposta.resultado, ResultadoDesbloqueio::NaoConcluido);
    assert_eq!(resposta.vista.codigo, "cofre_bloqueado");
}

/// A alternativa criptografada própria não abre o diálogo do SO: o
/// desbloqueio dela é por senha, e pedir o diálogo seria um beco sem saída.
#[test]
fn alternativa_nao_pede_dialogo_do_so() {
    let dir = tempfile::tempdir().unwrap();
    let alvo_cofre = cofre_do_alvo_com(|| None, dir.path().join("cofre.bin"));

    let resposta =
        alvo_cofre.desbloquear_grafico(&crate::instalacao::nuvem_persistencia::alvo(), 0);

    assert_eq!(resposta.resultado, ResultadoDesbloqueio::NaoSolicitado);
    assert!(resposta.vista.alternativa, "tela pede senha, nao dialogo");
    assert_eq!(resposta.vista.codigo, "cofre_bloqueado");
}

/// O conector só prova que o **barramento** abriu — não que exista chaveiro na
/// sessão. Com a coleção `Ausente`, fixar o alvo no serviço deixa a promessa da
/// tela (`oferecer_alternativa_criptografada`) sem caminho: a alternativa nunca
/// seria escolhida e a senha sempre voltaria `nao_se_aplica`.
#[test]
fn fabrica_do_alvo_com_barramento_sem_chaveiro_entrega_alternativa() {
    let dir = tempfile::tempdir().unwrap();
    let caminho = dir.path().join("cofre.bin");
    let mut alvo_cofre = cofre_do_alvo_com(
        || Some(Box::new(Falso::com_estado(EstadoColecao::Ausente)) as Box<dyn Transporte + Send>),
        caminho.clone(),
    );

    assert_eq!(
        alvo_cofre.origem(),
        OrigemCofre::AlternativaPropria,
        "sem chaveiro na sessao o alvo e o cofre proprio"
    );
    assert_eq!(alvo_cofre.cofre().estado(), EstadoCofre::Bloqueado);
    assert!(!caminho.exists(), "nada e criado antes do desbloqueio");

    alvo_cofre
        .desbloquear_com_senha("senha-do-cofre-93bd")
        .expect("a senha abre o cofre proprio, nunca `nao_se_aplica`");
    alvo_cofre
        .cofre_mut()
        .gravar(&alvo_api(), Segredo::novo("valor-proprio"))
        .unwrap();
    assert_eq!(
        alvo_cofre
            .cofre()
            .ler(&alvo_api())
            .unwrap()
            .unwrap()
            .expor(),
        "valor-proprio"
    );

    let vista = alvo_cofre.desbloquear_grafico(&crate::instalacao::nuvem_persistencia::alvo(), 0);
    assert!(
        vista.vista.alternativa,
        "a tela pede senha do cofre proprio"
    );
}

/// Cofre trancado é do SO: o desbloqueio é o diálogo gráfico, e trocar pela
/// alternativa esconderia a credencial que já está no chaveiro.
#[test]
fn fabrica_do_alvo_nao_troca_chaveiro_trancado_pela_alternativa() {
    let dir = tempfile::tempdir().unwrap();
    let alvo_cofre = cofre_do_alvo_com(
        || Some(Box::new(Falso::com_estado(EstadoColecao::Trancada)) as Box<dyn Transporte + Send>),
        dir.path().join("cofre.bin"),
    );

    assert_eq!(alvo_cofre.origem(), OrigemCofre::Servico);
    assert_eq!(alvo_cofre.cofre().estado(), EstadoCofre::Bloqueado);
    assert_eq!(
        alvo_cofre
            .desbloquear_grafico(&crate::instalacao::nuvem_persistencia::alvo(), 0)
            .resultado,
        ResultadoDesbloqueio::Desbloqueado,
        "o caminho continua sendo o dialogo do SO, nao a senha do cofre proprio"
    );
}

/// Permissão negada também não vira alternativa: a recuperação é corrigir a
/// ACL do chaveiro, não gravar a credencial num segundo lugar.
#[test]
fn fabrica_do_alvo_nao_troca_chaveiro_sem_permissao_pela_alternativa() {
    let dir = tempfile::tempdir().unwrap();
    let alvo_cofre = cofre_do_alvo_com(
        || {
            let mut falso = Falso::com_estado(EstadoColecao::Ausente);
            falso.falha_estado = Some(Falha::SemPermissao);
            Some(Box::new(falso) as Box<dyn Transporte + Send>)
        },
        dir.path().join("cofre.bin"),
    );

    assert_eq!(alvo_cofre.origem(), OrigemCofre::Servico);
    assert_eq!(alvo_cofre.cofre().estado(), EstadoCofre::SemPermissao);
}

/// Processo rodando como serviço do sistema não tem sessão gráfica: pedir o
/// diálogo do chaveiro do SO ali não abre nada e ainda devolveria uma vista
/// oferecendo o mesmo diálogo (#2087, S04-ai estendida ao comando de ação).
#[test]
fn servico_do_sistema_nao_pede_dialogo_grafico() {
    let alvo_cofre = cofre_do_alvo_com(
        || Some(Box::new(Falso::com_estado(EstadoColecao::Trancada)) as Box<dyn Transporte + Send>),
        "nao-usado.bin",
    );

    let resposta = alvo_cofre.desbloquear_grafico_com_modo(
        &crate::instalacao::nuvem_persistencia::alvo(),
        0,
        Some(crate::setup::ModoInicio::ServicoSistema),
    );

    assert_eq!(
        resposta.resultado,
        ResultadoDesbloqueio::NaoSolicitado,
        "sem sessao de usuario o dialogo nao pode ser pedido"
    );
    assert_eq!(
        resposta.vista.acao,
        AcaoRecuperacao::AbrirSessaoDoUsuario,
        "a tela encaminha para a sessao do usuario"
    );
    assert_eq!(resposta.vista.codigo, "cofre_da_sessao_do_usuario");
}

/// O mesmo chaveiro trancado na sessão do usuário continua pedindo o diálogo:
/// a guarda é do modo de início, não do estado do cofre.
#[test]
fn sessao_do_usuario_continua_pedindo_dialogo_grafico() {
    let alvo_cofre = cofre_do_alvo_com(
        || Some(Box::new(Falso::com_estado(EstadoColecao::Trancada)) as Box<dyn Transporte + Send>),
        "nao-usado.bin",
    );

    let resposta = alvo_cofre.desbloquear_grafico_com_modo(
        &crate::instalacao::nuvem_persistencia::alvo(),
        0,
        Some(crate::setup::ModoInicio::SessaoUsuario),
    );

    assert_eq!(resposta.resultado, ResultadoDesbloqueio::Desbloqueado);
    assert_eq!(resposta.vista.codigo, "credencial_nao_configurada");
}

/// Windows: `ERROR_ACCESS_DENIED` (ACL da credencial do usuario) tem de ser
/// `SemPermissao`, nao `Ausente`. O Credential Manager nao tem colecao
/// trancavel, mas negar acesso e outro diagnostico: cai em `Recusado` ->
/// `EstadoCofre::Ausente` -> a tela oferecia o cofre alternativo em vez de
/// orientar a correcao de permissao (#2087).
#[test]
fn acesso_negado_no_credential_manager_e_sem_permissao() {
    use crate::cofre_servico::credenciais_windows::falha_de_codigo;
    assert_eq!(
        falha_de_codigo(5),
        Falha::SemPermissao,
        "ERROR_ACCESS_DENIED pede correcao de permissao/ACL"
    );
    assert_eq!(falha_de_codigo(1168), Falha::Ausente, "ERROR_NOT_FOUND");
    assert_eq!(
        falha_de_codigo(1312),
        Falha::SemPermissao,
        "ERROR_NO_SUCH_LOGON_SESSION: processo sem sessao de logon do usuario \
         nao pode falar com o Credential Manager — nao e cofre ausente"
    );
    assert_eq!(
        falha_de_codigo(87),
        Falha::Recusado,
        "ERROR_INVALID_PARAMETER segue recusa comum"
    );
}

/// macOS: `estado_colecao` tratava **qualquer** erro de `SecKeychain::default()`
/// como colecao ausente. Processo sem sessao de usuario (servico do sistema)
/// devolve `errSecNoDefaultKeychain`; isso e `SemPermissao` — orientar a abrir
/// a sessao do usuario —, nunca "sem cofre" (que oferece a alternativa
/// criptografica, criando credencial paralela). Mesma classe do 1312 no
/// Windows (#2399).
#[test]
fn sem_chaveiro_do_usuario_no_macos_e_sem_permissao() {
    use crate::cofre_servico::credenciais_macos::estado_de_codigo;

    assert_eq!(
        estado_de_codigo(-25307),
        Err(Falha::SemPermissao),
        "errSecNoDefaultKeychain: processo sem chaveiro do usuario"
    );
    assert_eq!(
        estado_de_codigo(-25291),
        Err(Falha::SemPermissao),
        "errSecNotAvailable: backend presente mas inacessivel neste contexto"
    );
    assert_eq!(
        estado_de_codigo(-25308),
        Err(Falha::SemPermissao),
        "errSecInteractionNotAllowed: exige a sessao/interacao do usuario"
    );
    assert_eq!(
        estado_de_codigo(-1),
        Ok(EstadoColecao::Ausente),
        "codigo desconhecido segue 'sem cofre', sem inventar permissao"
    );
}

/// macOS: a classificação de **operação** (`obter`/`criar`/`apagar`) tinha o
/// mesmo buraco do estado — `errSecNoDefaultKeychain`/`errSecNotAvailable`
/// caíam em `Recusado`, que o cofre entrega como erro genérico, enquanto o
/// estado já dizia `SemPermissao`. As duas leituras do mesmo código têm de
/// dizer a mesma classe, como no Windows (#2399).
#[test]
fn falha_de_codigo_do_macos_classifica_sem_sessao_como_sem_permissao() {
    use crate::cofre_servico::credenciais_macos::falha_de_codigo;

    assert_eq!(
        falha_de_codigo(-25307),
        Falha::SemPermissao,
        "errSecNoDefaultKeychain: processo sem o chaveiro do usuario"
    );
    assert_eq!(
        falha_de_codigo(-25291),
        Falha::SemPermissao,
        "errSecNotAvailable: backend inacessivel neste contexto"
    );
    assert_eq!(
        falha_de_codigo(-25300),
        Falha::Ausente,
        "errSecItemNotFound continua sendo o unico ausente honesto"
    );
    assert_eq!(
        falha_de_codigo(-25308),
        Falha::Trancada,
        "errSecInteractionNotAllowed segue pedindo o dialogo do SO"
    );
    assert_eq!(
        falha_de_codigo(-128),
        Falha::Trancada,
        "prompt cancelado pelo usuario volta a pedir o dialogo"
    );
    assert_eq!(
        falha_de_codigo(-1),
        Falha::Recusado,
        "codigo desconhecido segue recusa comum"
    );
}
