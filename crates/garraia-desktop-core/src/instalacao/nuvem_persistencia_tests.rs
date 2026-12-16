//! Sessão do Garra Cloud persistida em armazenamento protegido (#2090, S29).
//!
//! O que os testes travam:
//!
//! 1. reabrir o aplicativo devolve a conexão **provada** — conta, instância,
//!    modelos e contrato sobrevivem ao reinício;
//! 2. sessão vencida é `Expirada`, nunca `Ativa`: reinício não renova sozinho
//!    nem afirma conexão que o serviço já não reconhece;
//! 3. conteúdo corrompido é `Ilegivel`, não `SemSessao` — pareamento novo não
//!    pode ser oferecido como "primeira vez" quando havia um vínculo quebrado;
//! 4. o payload não tem onde guardar `state`, desafio ou token: o formato é
//!    fechado e uma versão que este cliente não entende é recusada.

use std::collections::BTreeMap;

use super::nuvem_persistencia::{
    Decisao, ErroSessao, EstadoSessao, Intencao, SessaoPersistida, apagar, decidir, gravar, ler,
};
use crate::credenciais::{Alvo, CampoCredencial, Cofre, ErroCofre, EstadoCofre, Segredo};

#[derive(Default)]
struct CofreEmMemoria {
    estado: Option<EstadoCofre>,
    valores: BTreeMap<String, String>,
}

impl CofreEmMemoria {
    fn disponivel() -> Self {
        Self {
            estado: None,
            valores: BTreeMap::new(),
        }
    }

    fn com(estado: EstadoCofre) -> Self {
        Self {
            estado: Some(estado),
            valores: BTreeMap::new(),
        }
    }

    fn bruto(&self) -> Option<&String> {
        self.valores
            .get(&Alvo::new("garra-cloud", CampoCredencial::NuvemSessao).chave())
    }

    fn semear(&mut self, texto: &str) {
        self.valores.insert(
            Alvo::new("garra-cloud", CampoCredencial::NuvemSessao).chave(),
            texto.to_owned(),
        );
    }
}

impl Cofre for CofreEmMemoria {
    fn estado(&self) -> EstadoCofre {
        self.estado.unwrap_or(EstadoCofre::Disponivel)
    }

    fn ler(&self, alvo: &Alvo) -> Result<Option<Segredo>, ErroCofre> {
        if self.estado() != EstadoCofre::Disponivel {
            return Err(ErroCofre::Indisponivel {
                estado: self.estado(),
            });
        }
        Ok(self.valores.get(&alvo.chave()).map(Segredo::novo))
    }

    fn gravar(&mut self, alvo: &Alvo, segredo: Segredo) -> Result<(), ErroCofre> {
        if self.estado() != EstadoCofre::Disponivel {
            return Err(ErroCofre::Indisponivel {
                estado: self.estado(),
            });
        }
        self.valores
            .insert(alvo.chave(), segredo.expor().to_owned());
        Ok(())
    }

    fn apagar(&mut self, alvo: &Alvo) -> Result<(), ErroCofre> {
        if self.estado() != EstadoCofre::Disponivel {
            return Err(ErroCofre::Indisponivel {
                estado: self.estado(),
            });
        }
        self.valores.remove(&alvo.chave());
        Ok(())
    }
}

fn sessao() -> SessaoPersistida {
    SessaoPersistida {
        contrato: 2,
        conta: "pessoa@example.test".to_owned(),
        instancia: "instancia-7".to_owned(),
        modelos: vec!["garra-rapido".to_owned(), "garra-forte".to_owned()],
        expira_em: 1_800,
    }
}

#[test]
fn sessao_ativa_sobrevive_ao_reinicio() {
    let mut cofre = CofreEmMemoria::disponivel();
    gravar(&mut cofre, &sessao()).expect("gravar");

    // Reinício: outro Cofre lendo o mesmo mapa não é diferente de reler.
    let estado = ler(&cofre, 1_700).expect("ler");
    assert_eq!(estado, EstadoSessao::Ativa(sessao()));
}

#[test]
fn sessao_expirada_nao_se_declara_conectada() {
    let mut cofre = CofreEmMemoria::disponivel();
    gravar(&mut cofre, &sessao()).expect("gravar");

    let estado = ler(&cofre, 1_800).expect("ler");
    assert_eq!(
        estado,
        EstadoSessao::Expirada(sessao()),
        "no instante do vencimento a sessao ja nao vale"
    );
}

#[test]
fn sem_sessao_e_apenas_cofre_vazio() {
    let cofre = CofreEmMemoria::disponivel();
    assert_eq!(ler(&cofre, 10).expect("ler"), EstadoSessao::SemSessao);
}

#[test]
fn conteudo_corrompido_nao_vira_primeiro_pareamento() {
    let mut cofre = CofreEmMemoria::disponivel();
    cofre.semear("{isto nao e json");

    match ler(&cofre, 10) {
        Err(ErroSessao::Ilegivel { .. }) => {}
        outro => panic!("corrompido tem de ser Ilegivel, veio {outro:?}"),
    }
}

#[test]
fn esquema_de_versao_desconhecida_e_recusado_nomeado() {
    let mut cofre = CofreEmMemoria::disponivel();
    cofre.semear(
        r#"{"v":2,"contrato":2,"conta":"a@b.test","instancia":"i","modelos":["m"],"expira_em":9}"#,
    );

    match ler(&cofre, 10) {
        Err(ErroSessao::VersaoDesconhecida { v: 2 }) => {}
        outro => panic!("versao futura tem de ser recusada, veio {outro:?}"),
    }
}

#[test]
fn payload_nao_carrega_state_desafio_nem_token() {
    let mut cofre = CofreEmMemoria::disponivel();
    gravar(&mut cofre, &sessao()).expect("gravar");

    let bruto: serde_json::Value =
        serde_json::from_str(cofre.bruto().expect("gravado")).expect("json");
    let mut chaves: Vec<&str> = bruto
        .as_object()
        .expect("objeto")
        .keys()
        .map(String::as_str)
        .collect();
    chaves.sort_unstable();
    assert_eq!(
        chaves,
        vec![
            "conta",
            "contrato",
            "expira_em",
            "instancia",
            "modelos",
            "v"
        ],
        "formato fechado: nada de state/desafio/token"
    );
}

#[test]
fn gravar_recusa_campos_vazios_sem_tocar_cofre() {
    let mut cofre = CofreEmMemoria::disponivel();
    let invalidas = [
        SessaoPersistida {
            contrato: 0,
            ..sessao()
        },
        SessaoPersistida {
            conta: "   ".to_owned(),
            ..sessao()
        },
        SessaoPersistida {
            instancia: String::new(),
            ..sessao()
        },
        SessaoPersistida {
            modelos: Vec::new(),
            ..sessao()
        },
        SessaoPersistida {
            expira_em: 0,
            ..sessao()
        },
    ];
    for caso in invalidas {
        assert!(
            matches!(gravar(&mut cofre, &caso), Err(ErroSessao::Recusada(_))),
            "sessao invalida tem de ser recusada: {caso:?}"
        );
        assert!(cofre.bruto().is_none(), "cofre intacto apos recusa");
    }
}

#[test]
fn cofre_bloqueado_nao_vira_sem_sessao() {
    let cofre = CofreEmMemoria::com(EstadoCofre::Bloqueado);
    match ler(&cofre, 10) {
        Err(ErroSessao::Cofre(ErroCofre::Indisponivel {
            estado: EstadoCofre::Bloqueado,
        })) => {}
        outro => panic!("cofre bloqueado tem de propagar, veio {outro:?}"),
    }
}

#[test]
fn desconectar_apaga_a_sessao_persistida() {
    let mut cofre = CofreEmMemoria::disponivel();
    gravar(&mut cofre, &sessao()).expect("gravar");

    assert!(apagar(&mut cofre).expect("apagar"));
    assert_eq!(ler(&cofre, 10).expect("ler"), EstadoSessao::SemSessao);
    assert!(
        !apagar(&mut cofre).expect("apagar de novo"),
        "nada a apagar"
    );
}

#[test]
fn debug_da_sessao_nao_imprime_a_conta() {
    let s = sessao();
    for texto in [
        format!("{s:?}"),
        format!("{:?}", EstadoSessao::Ativa(s.clone())),
        format!("{:?}", EstadoSessao::Expirada(s.clone())),
    ] {
        assert!(
            !texto.contains(&s.conta),
            "a conta (e-mail) apareceu no Debug: {texto}"
        );
        assert!(texto.contains(&s.instancia), "instancia segue visivel");
    }
}

#[test]
fn erro_de_conteudo_ilegivel_nao_cita_o_que_estava_no_cofre() {
    let mut cofre = CofreEmMemoria::disponivel();
    // Tipo errado em `modelos`: o desserializador citaria o valor ofensor.
    cofre.semear(
        r#"{"v":1,"contrato":2,"conta":"a@b.test","instancia":"i","modelos":"valor-do-cofre","expira_em":9}"#,
    );
    let erro = ler(&cofre, 10).expect_err("tipo errado e ilegivel");
    assert!(matches!(erro, ErroSessao::Ilegivel { .. }), "veio {erro:?}");
    for texto in [erro.to_string(), format!("{erro:?}")] {
        assert!(!texto.contains("valor-do-cofre"), "vazou conteudo: {texto}");
        assert!(!texto.contains("a@b.test"), "vazou a conta: {texto}");
    }
}

#[test]
fn campo_fora_do_formato_no_cofre_e_ilegivel() {
    let mut cofre = CofreEmMemoria::disponivel();
    cofre.semear(
        r#"{"v":1,"contrato":2,"conta":"a@b.test","instancia":"i","modelos":["m"],"expira_em":9,"token":"x"}"#,
    );
    match ler(&cofre, 1) {
        Err(ErroSessao::Ilegivel { .. }) => {}
        outro => panic!("campo extra tem de ser Ilegivel, veio {outro:?}"),
    }
}

// ---------------------------------------------------------------------------
// S07 (#2090): mesma conta em outra instância sem intenção explícita
// ---------------------------------------------------------------------------

#[test]
fn sem_sessao_guardada_conecta_sem_exigir_intencao() {
    assert_eq!(
        decidir(
            &EstadoSessao::SemSessao,
            "pessoa@example.test",
            "instancia-7",
            Intencao::Padrao,
        ),
        Ok(Decisao::Conectar)
    );
}

#[test]
fn mesma_conta_e_instancia_mantem_a_sessao() {
    for estado in [
        EstadoSessao::Ativa(sessao()),
        EstadoSessao::Expirada(sessao()),
    ] {
        assert_eq!(
            decidir(
                &estado,
                "pessoa@example.test",
                "instancia-7",
                Intencao::Padrao
            ),
            Ok(Decisao::MesmaInstancia),
            "estado {estado:?}"
        );
    }
}

#[test]
fn instancia_guardada_com_espaco_nas_bordas_e_a_mesma_instancia() {
    // `gravar` persiste a instancia verbatim; a comparacao normaliza os dois
    // lados, senao o mesmo login cairia na guarda de "outra instancia".
    let mut guardada = sessao();
    guardada.instancia = " instancia-7 ".to_owned();
    assert_eq!(
        decidir(
            &EstadoSessao::Ativa(guardada),
            "pessoa@example.test",
            "instancia-7",
            Intencao::Padrao
        ),
        Ok(Decisao::MesmaInstancia)
    );
}

#[test]
fn mesma_conta_outra_instancia_recusa_sem_intencao_explicita() {
    for estado in [
        EstadoSessao::Ativa(sessao()),
        EstadoSessao::Expirada(sessao()),
    ] {
        let erro = decidir(
            &estado,
            "pessoa@example.test",
            "instancia-9",
            Intencao::Padrao,
        )
        .expect_err("duas instancias da mesma conta exigem intencao");
        assert!(matches!(erro, ErroSessao::Recusada(_)), "veio {erro:?}");
    }
}

#[test]
fn mesma_conta_outra_instancia_com_intencao_explicita_troca() {
    assert_eq!(
        decidir(
            &EstadoSessao::Ativa(sessao()),
            "pessoa@example.test",
            "instancia-9",
            Intencao::OutraInstanciaConfirmada,
        ),
        Ok(Decisao::TrocarDeInstancia)
    );
}

#[test]
fn conta_com_caixa_ou_espaco_diferente_e_a_mesma_conta() {
    // O servico pode devolver o e-mail com outra caixa: nao e conta nova, e a
    // mesma conta noutra instancia — logo cai na mesma guarda. Com intencao
    // explicita ela **troca de instancia**; tratar como conta diferente
    // mandaria o usuario desconectar sem motivo.
    let erro = decidir(
        &EstadoSessao::Ativa(sessao()),
        "  PESSOA@Example.TEST ",
        "instancia-9",
        Intencao::Padrao,
    )
    .expect_err("caixa nao cria conta nova");
    assert!(matches!(erro, ErroSessao::Recusada(_)), "veio {erro:?}");
    assert_eq!(
        decidir(
            &EstadoSessao::Ativa(sessao()),
            "  PESSOA@Example.TEST ",
            "instancia-9",
            Intencao::OutraInstanciaConfirmada,
        ),
        Ok(Decisao::TrocarDeInstancia),
        "caixa/espaco nao pode virar 'conta diferente'"
    );
}

#[test]
fn conta_diferente_exige_desconectar_antes_de_conectar() {
    // Troca de conta e a S26 (desconectar); conectar por cima deixaria a
    // sessao anterior valida sem o usuario ter pedido.
    for intencao in [Intencao::Padrao, Intencao::OutraInstanciaConfirmada] {
        let erro = decidir(
            &EstadoSessao::Ativa(sessao()),
            "outra@example.test",
            "instancia-7",
            intencao,
        )
        .expect_err("conta diferente sem logout");
        assert!(matches!(erro, ErroSessao::Recusada(_)), "veio {erro:?}");
    }
}

#[test]
fn recusa_de_outra_instancia_nao_cita_a_conta() {
    let erro = decidir(
        &EstadoSessao::Ativa(sessao()),
        "pessoa@example.test",
        "instancia-9",
        Intencao::Padrao,
    )
    .expect_err("recusa");
    for texto in [erro.to_string(), format!("{erro:?}")] {
        assert!(
            !texto.contains("pessoa@example.test"),
            "a conta apareceu na recusa: {texto}"
        );
    }
}
