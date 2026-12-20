//! Sessão Cloud conectada ↔ cofre (#2090, S07/S29).
//!
//! O que os testes travam:
//!
//! 1. só sessão **provada** (estado `Conectada`) vira sessão persistida — pedido
//!    em andamento ou conta apenas autorizada não sobrescreve o cofre;
//! 2. o que foi gravado é exatamente o autorizado pelo serviço (contrato,
//!    conta, instância, modelos) com o prazo da conexão, e a releitura o
//!    devolve como `Ativa`;
//! 3. logout apaga a sessão do cofre, e um cofre indisponível não deixa a
//!    memória conectada nem finge que o logout persistiu.

use std::collections::BTreeMap;

use super::nuvem::{Autorizacao, CONTRATO, Conexao, Estado, VALIDADE_SEGUNDOS};
use super::nuvem_persistencia::{ErroSessao, EstadoSessao, SessaoPersistida, ler};
use super::nuvem_sessao::Sessao;
use crate::credenciais::{Alvo, CampoCredencial, Cofre, ErroCofre, EstadoCofre, Segredo};

const BASE: &str = "https://garra.cloud";
const STATE: &str = "st-sessao-1";
const DESAFIO: &str = "desafio-de-prova";
const AGORA: u64 = 1_800_000_000;
const MODELO: &str = "garra-cloud-mini";
const INSTANCIA: &str = "inst-01";
const CONTA: &str = "conta@teste.invalid";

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

/// Cofre disponível que recusa a escrita (backend recusou a operação):
/// uma renovação que não chegou ao cofre não pode ficar estendida na memória.
struct CofreRecusaEscrita {
    cofre: CofreEmMemoria,
}

impl Cofre for CofreRecusaEscrita {
    fn estado(&self) -> EstadoCofre {
        self.cofre.estado()
    }

    fn ler(&self, alvo: &Alvo) -> Result<Option<Segredo>, ErroCofre> {
        self.cofre.ler(alvo)
    }

    fn gravar(&mut self, _alvo: &Alvo, _segredo: Segredo) -> Result<(), ErroCofre> {
        Err(ErroCofre::Recusado)
    }

    fn apagar(&mut self, alvo: &Alvo) -> Result<(), ErroCofre> {
        self.cofre.apagar(alvo)
    }
}

fn autorizacao() -> Autorizacao {
    Autorizacao {
        contrato: CONTRATO,
        conta: CONTA.to_string(),
        instancia: INSTANCIA.to_string(),
        modelos: vec![MODELO.to_string()],
    }
}

/// Sessão que só falta a prova de sessão (conta vinculada, ainda não conectada).
fn aguardando_conta() -> Sessao {
    let mut s = Sessao::nova();
    s.iniciar(BASE, STATE, DESAFIO, AGORA).expect("pedido");
    s.retorno(&format!("code=abc&state={STATE}"), AGORA + 1)
        .expect("retorno");
    s.vincular(autorizacao()).expect("vincular");
    s
}

fn conectada() -> Sessao {
    let mut s = aguardando_conta();
    let vista = s.testar_sessao(MODELO, INSTANCIA);
    assert_eq!(vista.estado, Estado::Conectada, "pre-condicao do teste");
    s
}

fn sessao_esperada() -> SessaoPersistida {
    SessaoPersistida {
        contrato: CONTRATO,
        conta: CONTA.to_string(),
        instancia: INSTANCIA.to_string(),
        modelos: vec![MODELO.to_string()],
        expira_em: AGORA + VALIDADE_SEGUNDOS,
    }
}

#[test]
fn sessao_conectada_grava_no_cofre_e_reabre_ativa() {
    let mut cofre = CofreEmMemoria::disponivel();
    conectada().gravar_no_cofre(&mut cofre).expect("gravar");

    let estado = ler(&cofre, AGORA + 10).expect("ler");
    assert_eq!(estado, EstadoSessao::Ativa(sessao_esperada()));
}

#[test]
fn sessao_nao_provada_nao_grava_no_cofre() {
    let mut cofre = CofreEmMemoria::disponivel();

    let recusa = aguardando_conta()
        .gravar_no_cofre(&mut cofre)
        .expect_err("conta vinculada sem prova de sessao nao persiste");
    assert!(
        matches!(recusa, ErroSessao::Recusada(_)),
        "recusa nomeada, veio {recusa:?}"
    );
    assert_eq!(
        ler(&cofre, AGORA + 10).expect("ler"),
        EstadoSessao::SemSessao
    );

    let recusa = Sessao::nova()
        .gravar_no_cofre(&mut cofre)
        .expect_err("sem conexao nao persiste");
    assert!(matches!(recusa, ErroSessao::Recusada(_)));
    assert!(
        cofre.bruto().is_none(),
        "nada foi escrito no cofre por recusa"
    );
}

#[test]
fn logout_apaga_a_sessao_do_cofre() {
    let mut cofre = CofreEmMemoria::disponivel();
    let mut sessao = conectada();
    sessao.gravar_no_cofre(&mut cofre).expect("gravar");

    let vista = sessao
        .desconectar_apagando(&mut cofre)
        .expect("desconectar");
    assert_eq!(vista.estado, Estado::Desconectado);
    assert_eq!(
        ler(&cofre, AGORA + 10).expect("ler"),
        EstadoSessao::SemSessao,
        "logout nao deixa sessao no cofre"
    );
    assert!(cofre.bruto().is_none());

    // Repetir o logout é idempotente: não havia mais o que apagar.
    let vista = sessao
        .desconectar_apagando(&mut cofre)
        .expect("segundo logout");
    assert_eq!(vista.estado, Estado::Desconectado);
}

#[test]
fn renovar_sessao_estende_o_prazo_e_grava_no_cofre() {
    let mut cofre = CofreEmMemoria::disponivel();
    let mut sessao = conectada();
    sessao.gravar_no_cofre(&mut cofre).expect("gravar");

    let vista = sessao
        .renovar_no_cofre(AGORA + 500, &mut cofre)
        .expect("renovar conectada");
    assert_eq!(vista.estado, Estado::Conectada);

    let esperado = SessaoPersistida {
        expira_em: AGORA + 500 + VALIDADE_SEGUNDOS,
        ..sessao_esperada()
    };
    // O prazo novo vale para além do prazo antigo: a reabertura não expira
    // no horário em que a sessão antiga venceria.
    assert_eq!(
        ler(&cofre, AGORA + VALIDADE_SEGUNDOS + 100).expect("ler"),
        EstadoSessao::Ativa(esperado)
    );
}

#[test]
fn renovar_com_escrita_recusada_no_cofre_nao_estende_a_memoria() {
    let mut sessao = conectada();
    let mut cofre = CofreRecusaEscrita {
        cofre: CofreEmMemoria::disponivel(),
    };

    let erro = sessao
        .renovar_no_cofre(AGORA + 500, &mut cofre)
        .expect_err("cofre recusou a escrita da renovacao");
    assert!(matches!(erro, ErroSessao::Cofre(_)), "veio {erro:?}");
    assert_eq!(sessao.vista().estado, Estado::Conectada);
    assert!(cofre.cofre.bruto().is_none());

    // A memoria continua com o prazo original: além dele a sessão expira.
    let mut livre = CofreEmMemoria::disponivel();
    let erro = sessao
        .renovar_no_cofre(AGORA + VALIDADE_SEGUNDOS + 1, &mut livre)
        .expect_err("memoria nao pode ter sido estendida sem o cofre");
    assert!(matches!(erro, ErroSessao::Recusada(_)), "veio {erro:?}");
    assert_eq!(sessao.vista().estado, Estado::Expirada);
}

#[test]
fn renovar_expirada_recusa_e_nao_toca_no_cofre() {
    let mut cofre = CofreEmMemoria::disponivel();
    let mut sessao = conectada();
    sessao.gravar_no_cofre(&mut cofre).expect("gravar");
    let antes = cofre.bruto().cloned();

    let erro = sessao
        .renovar_no_cofre(AGORA + VALIDADE_SEGUNDOS + 1, &mut cofre)
        .expect_err("expirada nao renova");
    assert!(matches!(erro, ErroSessao::Recusada(_)), "veio {erro:?}");
    assert_eq!(sessao.vista().estado, Estado::Expirada);
    assert_eq!(
        cofre.bruto(),
        antes.as_ref(),
        "recusa nao pode sobrescrever a sessao persistida"
    );
    assert_eq!(
        ler(&cofre, AGORA + 10).expect("ler"),
        EstadoSessao::Ativa(sessao_esperada())
    );
}

#[test]
fn renovar_com_cofre_indisponivel_nao_estende_a_memoria() {
    let mut bloqueado = CofreEmMemoria::com(EstadoCofre::Bloqueado);
    let mut sessao = conectada();
    let erro = sessao
        .renovar_no_cofre(AGORA + 500, &mut bloqueado)
        .expect_err("cofre bloqueado nao persiste a renovacao");
    assert!(matches!(erro, ErroSessao::Cofre(_)), "veio {erro:?}");
    assert!(bloqueado.bruto().is_none());

    // O prazo em memória não pode ter sido estendido por uma renovação que
    // não chegou ao cofre: no instante além do prazo original a sessão já
    // não renova.
    let mut cofre = CofreEmMemoria::disponivel();
    let erro = sessao
        .renovar_no_cofre(AGORA + VALIDADE_SEGUNDOS + 1, &mut cofre)
        .expect_err("memoria nao foi estendida sem o cofre");
    assert!(matches!(erro, ErroSessao::Recusada(_)), "veio {erro:?}");
    assert_eq!(sessao.vista().estado, Estado::Expirada);
    assert_eq!(
        ler(&cofre, AGORA + 10).expect("ler"),
        EstadoSessao::SemSessao,
        "renovacao recusada nao grava nada"
    );
}

#[test]
fn sessao_nao_conectada_nao_renova() {
    let mut cofre = CofreEmMemoria::disponivel();
    let mut sessao = aguardando_conta();
    let erro = sessao
        .renovar_no_cofre(AGORA + 10, &mut cofre)
        .expect_err("conta apenas autorizada nao renova");
    assert!(matches!(erro, ErroSessao::Recusada(_)), "veio {erro:?}");
    assert!(cofre.bruto().is_none());

    let mut vazia = Sessao::nova();
    let erro = vazia
        .renovar_no_cofre(AGORA + 10, &mut cofre)
        .expect_err("sem conexao nao renova");
    assert!(matches!(erro, ErroSessao::Recusada(_)), "veio {erro:?}");
    assert!(cofre.bruto().is_none());
}

#[test]
fn cofre_indisponivel_propaga_e_logout_limpa_a_memoria() {
    let mut bloqueado = CofreEmMemoria::com(EstadoCofre::Bloqueado);
    conectada()
        .gravar_no_cofre(&mut bloqueado)
        .expect_err("cofre bloqueado nao grava");
    assert!(bloqueado.bruto().is_none());

    let mut sessao = conectada();
    let erro = sessao
        .desconectar_apagando(&mut bloqueado)
        .expect_err("cofre bloqueado nao confirma o logout");
    assert!(matches!(erro, ErroSessao::Cofre(_)), "veio {erro:?}");
    assert_eq!(
        sessao.vista().estado,
        Estado::Desconectado,
        "a memoria desconecta mesmo sem o cofre"
    );
    assert!(!sessao.vista().conectada());
}

// ── Guarda de conta/instancia na adocao (#2267) ──────────────────────────────

/// Conexão já `Conectada`, montada fora da sessão — como a conexão restaurada
/// do cofre ou uma montada pela API pública (`iniciar`→`retorno`→`vincular`→
/// `testar_sessao`). É exatamente a que `adotar` precisa guardar: adotá-la é
/// trocar a conta viva.
fn conectada_para(conta: &str, instancia: &str) -> Conexao {
    Conexao::restaurada(
        Autorizacao {
            contrato: CONTRATO,
            conta: conta.to_string(),
            instancia: instancia.to_string(),
            modelos: vec![MODELO.to_string()],
        },
        AGORA + VALIDADE_SEGUNDOS,
    )
}

#[test]
fn adotar_conexao_restaurada_com_sessao_vazia_conecta_e_fixa_a_guarda() {
    let mut sessao = Sessao::nova();
    let vista = sessao
        .adotar(conectada_para(CONTA, INSTANCIA))
        .expect("sessao vazia adota a conexao restaurada");
    assert_eq!(vista.estado, Estado::Conectada);
    assert!(
        vista.conectada(),
        "restauracao do cofre continua conectando"
    );
}

#[test]
fn adotar_mesma_conta_e_instancia_e_aceito() {
    let mut sessao = Sessao::nova();
    sessao
        .adotar(conectada_para(CONTA, INSTANCIA))
        .expect("primeira adocao fixa a guarda");
    sessao
        .adotar(conectada_para(CONTA, INSTANCIA))
        .expect("mesma conta e instancia reconecta");
    assert!(sessao.vista().conectada());
}

#[test]
fn adotar_outra_conta_por_cima_da_guarda_recusa_e_preserva_a_atual() {
    let mut sessao = Sessao::nova();
    sessao
        .adotar(conectada_para(CONTA, INSTANCIA))
        .expect("primeira adocao fixa a guarda");

    let recusa = sessao
        .adotar(conectada_para("outra@teste.invalid", INSTANCIA))
        .expect_err("conta diferente nao substitui em silencio");
    assert_ne!(recusa.estado, Estado::Desconectado);
    assert_eq!(
        recusa.codigo, "conta_diferente_exige_desconectar",
        "{recusa:?}"
    );
    assert_eq!(sessao.vista().estado, Estado::Conectada);

    // A conexão viva continua a da conta original: o cofre recebe exatamente ela.
    let mut cofre = CofreEmMemoria::disponivel();
    sessao
        .gravar_no_cofre(&mut cofre)
        .expect("a sessao viva continua conectada na conta original");
    assert_eq!(
        ler(&cofre, AGORA + 10).expect("ler"),
        EstadoSessao::Ativa(sessao_esperada()),
        "a adocao recusada nao pode ter trocado a conta viva"
    );
}

#[test]
fn adotar_outra_instancia_da_mesma_conta_sem_gesto_recusa() {
    let mut sessao = Sessao::nova();
    sessao
        .adotar(conectada_para(CONTA, INSTANCIA))
        .expect("primeira adocao fixa a guarda");
    let recusa = sessao
        .adotar(conectada_para(CONTA, "inst-99"))
        .expect_err("outra instancia sem confirmacao nao substitui");
    assert_ne!(recusa.estado, Estado::Desconectado);
    assert_eq!(
        recusa.codigo, "outra_instancia_exige_confirmacao",
        "{recusa:?}"
    );
    assert_eq!(sessao.vista().estado, Estado::Conectada);
}

#[test]
fn adotar_reservado_tambem_passa_pela_guarda() {
    let mut sessao = Sessao::nova();
    sessao
        .adotar(conectada_para(CONTA, INSTANCIA))
        .expect("primeira adocao fixa a guarda");
    let reserva = sessao.reservar_login();
    let recusa = sessao
        .adotar_reservado(reserva, conectada_para("outra@teste.invalid", INSTANCIA))
        .expect_err("adotar_reservado tambem recusa conta divergente");
    assert_ne!(recusa.estado, Estado::Desconectado);
    assert_eq!(
        recusa.codigo, "conta_diferente_exige_desconectar",
        "{recusa:?}"
    );
}

#[test]
fn desconectar_libera_a_guarda_para_outra_conta() {
    let mut sessao = Sessao::nova();
    sessao
        .adotar(conectada_para(CONTA, INSTANCIA))
        .expect("primeira adocao fixa a guarda");
    sessao.desconectar();
    // Logout é o gesto que troca de conta: depois dele outra conta conecta.
    sessao
        .adotar(conectada_para("outra@teste.invalid", "inst-99"))
        .expect("apos desconectar a guarda nao bloqueia a conta nova");
    assert!(sessao.vista().conectada());
}

// ── Logout revoga só a sessão da conta escolhida (#2087, S04-l) ─────────────

#[test]
fn logout_remove_so_a_sessao_da_conta_escolhida() {
    let mut cofre = CofreEmMemoria::disponivel();
    let mut sessao = conectada();
    sessao.gravar_no_cofre(&mut cofre).expect("gravar");
    let chave_api = Alvo::new("openrouter", CampoCredencial::ProvedorApi);
    let chave_bot = Alvo::new("telegram-bot", CampoCredencial::CanalBot);
    cofre
        .gravar(&chave_api, Segredo::novo("chave-de-teste"))
        .expect("chave do provedor");
    cofre
        .gravar(&chave_bot, Segredo::novo("bot-de-teste"))
        .expect("token do bot");

    let vista = sessao.logout(&mut cofre);
    assert_eq!(vista.estado, Estado::Desconectado);
    assert_eq!(vista.codigo, "desconectado", "logout persistido nao avisa");
    assert!(cofre.bruto().is_none(), "a sessao Cloud sai do cofre");
    assert_eq!(
        cofre
            .ler(&chave_api)
            .expect("ler api")
            .expect("a chave do provedor continua")
            .expor(),
        "chave-de-teste",
        "logout nao revoga a chave do provedor"
    );
    assert_eq!(
        cofre
            .ler(&chave_bot)
            .expect("ler bot")
            .expect("o token do bot continua")
            .expor(),
        "bot-de-teste",
        "logout nao revoga o token do bot"
    );
    assert_eq!(sessao.vista().estado, Estado::Desconectado);
}

#[test]
fn logout_com_cofre_bloqueado_limpa_memoria_e_avisa() {
    let mut cofre = CofreEmMemoria::disponivel();
    let mut sessao = conectada();
    sessao.gravar_no_cofre(&mut cofre).expect("gravar");
    // O cofre tranca entre a conexao e o logout: a copia persistida continua la.
    let mut bloqueado = CofreEmMemoria::com(EstadoCofre::Bloqueado);

    let vista = sessao.logout(&mut bloqueado);
    assert_eq!(
        vista.estado,
        Estado::Desconectado,
        "a memoria desconecta mesmo sem o cofre"
    );
    assert_eq!(
        vista.codigo, "logout_nao_persistido",
        "a tela nao pode dizer que o logout persistiu"
    );
    assert_eq!(vista.acao, Some("desbloquear_cofre"));
    assert!(!vista.mensagem.contains("chave-de-teste"));
    assert!(!sessao.vista().conectada());
}

/// Conclusão do vínculo em **um** gesto: prova a sessão e grava no cofre
/// (#2090, S105).
///
/// Antes desta função, a casca só tinha `vincular` (que nunca conecta) e
/// `gravar_no_cofre` (que não tinha chamador de produção): a conta ficava
/// `AguardandoConta` para sempre e nada era persistido, então reiniciar o app
/// perdia o vínculo mesmo com o serviço tendo autorizado.
#[test]
fn concluir_e_gravar_persiste_a_sessao_provada() {
    let mut cofre = CofreEmMemoria::disponivel();
    let mut sessao = aguardando_conta();

    let vista = sessao.concluir_e_gravar(MODELO, INSTANCIA, &mut cofre);

    assert!(vista.conectada(), "veio {vista:?}");
    assert_eq!(vista.codigo, "conectada", "persistiu: nada a avisar");
    assert_eq!(
        ler(&cofre, AGORA + 10).expect("ler"),
        EstadoSessao::Ativa(sessao_esperada()),
        "o cofre tem a sessao provada, pronta para o proximo boot"
    );
}

#[test]
fn concluir_com_modelo_ou_instancia_divergente_nao_conecta_nem_grava() {
    for (modelo, instancia) in [("outro-modelo", INSTANCIA), (MODELO, "outra-instancia")] {
        let mut cofre = CofreEmMemoria::disponivel();
        let mut sessao = aguardando_conta();

        let vista = sessao.concluir_e_gravar(modelo, instancia, &mut cofre);

        assert_eq!(
            vista.estado,
            Estado::AguardandoConta,
            "prova de outra instancia/modelo nao conclui o vinculo"
        );
        assert!(
            cofre.bruto().is_none(),
            "nada e gravado sem a prova do vinculo"
        );
    }
}

#[test]
fn concluir_com_cofre_indisponivel_mantem_conexao_e_avisa_que_nao_persistiu() {
    let mut cofre = CofreEmMemoria::com(EstadoCofre::Bloqueado);
    let mut sessao = aguardando_conta();

    let vista = sessao.concluir_e_gravar(MODELO, INSTANCIA, &mut cofre);

    // A prova veio do servico: negar a conexao por causa do cofre tiraria do
    // usuario uma sessao valida. O que nao pode e a tela dizer que sobrevive
    // ao reinicio.
    assert_eq!(vista.estado, Estado::Conectada);
    assert_eq!(
        sessao.vista().estado,
        Estado::Conectada,
        "a memoria segue conectada"
    );
    assert_eq!(
        vista.codigo, "conectada_nao_persistida",
        "a tela precisa saber que o reinicio perde a conexao"
    );
    assert_eq!(vista.acao, Some("desbloquear_cofre"));
    // Cofre bloqueado não é legível: a prova de que nada foi gravado é o
    // armazenamento cru do dublê estar vazio, não uma releitura (que falharia
    // por estado, não por conteúdo).
    assert!(
        cofre.bruto().is_none(),
        "cofre bloqueado nao recebeu a sessao"
    );
}

/// Conclusão a partir da autorização que o serviço devolveu (#2090, S106).
///
/// A casca não tem a identidade autorizada: ela chega no retorno do navegador,
/// não num formulário. Um comando que exige `modelo`/`instancia` digitados
/// pede à webview exatamente o dado que ela não possui — ou pior, deixa a
/// tela escolher o que "provar". Este gesto lê instância e modelos da própria
/// autorização vinculada: a prova só pode ser sobre o que o serviço autorizou.
#[test]
fn concluir_da_autorizacao_usa_o_que_o_servico_autorizou() {
    let mut cofre = CofreEmMemoria::disponivel();
    let mut sessao = aguardando_conta();

    let vista = sessao.concluir_da_autorizacao(&mut cofre);

    assert!(vista.conectada(), "veio {vista:?}");
    assert_eq!(vista.codigo, "conectada", "persistiu: nada a avisar");
    assert_eq!(
        ler(&cofre, AGORA + 10).expect("ler"),
        EstadoSessao::Ativa(sessao_esperada()),
        "o cofre tem exatamente a instancia/modelos autorizados"
    );
}

#[test]
fn concluir_da_autorizacao_sem_conexao_nao_conecta_nem_grava() {
    let mut cofre = CofreEmMemoria::disponivel();
    let mut sessao = Sessao::nova();

    let vista = sessao.concluir_da_autorizacao(&mut cofre);

    assert_eq!(vista.estado, Estado::Desconectado, "veio {vista:?}");
    assert!(
        cofre.bruto().is_none(),
        "sem autorizacao nao ha o que provar nem gravar"
    );
}

#[test]
fn logout_e_idempotente() {
    let mut cofre = CofreEmMemoria::disponivel();
    let mut sessao = conectada();
    sessao.gravar_no_cofre(&mut cofre).expect("gravar");

    assert_eq!(sessao.logout(&mut cofre).codigo, "desconectado");
    let segunda = sessao.logout(&mut cofre);
    assert_eq!(segunda.estado, Estado::Desconectado);
    assert_eq!(
        segunda.codigo, "desconectado",
        "sem sessao nao ha copia a avisar"
    );
}
