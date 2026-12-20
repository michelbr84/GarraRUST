//! Contrato da tela de credenciais (#2087, S04).
//!
//! A tela so pode receber codigo estavel, estado e acao — nunca o segredo.
//! Estes testes fixam a matriz estado do cofre x estado da credencial e a
//! regra que impede a UI de coletar valor sem necessidade.

use crate::credenciais::{AcaoRecuperacao, EstadoCofre, EstadoCredencial};
use crate::instalacao::credenciais_vista::{vista, vista_com_modo};
use crate::setup::ModoInicio;

#[test]
fn cofre_bloqueado_pede_desbloqueio_grafico_e_nao_coleta_valor() {
    let v = vista(EstadoCofre::Bloqueado, EstadoCredencial::Bloqueado);
    assert_eq!(v.codigo, "cofre_bloqueado");
    assert_eq!(v.acao, AcaoRecuperacao::DesbloquearGrafico);
    assert_eq!(v.acao_codigo, "desbloquear_grafico");
    assert!(!v.coletar_valor, "chaveiro trancado nao aceita valor novo");
    assert!(!v.mensagem.is_empty());
}

#[test]
fn cofre_ausente_oferece_alternativa_criptografada_e_nunca_texto_aberto() {
    let v = vista(EstadoCofre::Ausente, EstadoCredencial::Ausente);
    assert_eq!(v.codigo, "cofre_ausente");
    assert_eq!(v.acao, AcaoRecuperacao::OferecerAlternativaCriptografada);
    assert_eq!(v.acao_codigo, "oferecer_alternativa_criptografada");
    assert!(!v.coletar_valor);
}

#[test]
fn cofre_sem_permissao_pede_correcao_de_acl_sem_coletar_valor() {
    let v = vista(EstadoCofre::SemPermissao, EstadoCredencial::Ausente);
    assert_eq!(v.codigo, "cofre_sem_permissao");
    assert_eq!(v.acao, AcaoRecuperacao::ReconfigurarPermissoes);
    assert_eq!(v.acao_codigo, "reconfigurar_permissoes");
    assert!(!v.coletar_valor);
}

#[test]
fn cofre_disponivel_sem_credencial_pede_configuracao_e_aceita_valor_transitorio() {
    let v = vista(EstadoCofre::Disponivel, EstadoCredencial::NaoConfigurado);
    assert_eq!(v.codigo, "credencial_nao_configurada");
    assert_eq!(v.acao, AcaoRecuperacao::Configurar);
    assert_eq!(v.acao_codigo, "configurar");
    assert!(v.coletar_valor);
}

#[test]
fn credencial_configurada_nao_devolve_valor_para_a_ui() {
    let v = vista(EstadoCofre::Disponivel, EstadoCredencial::Configurado);
    assert_eq!(v.codigo, "credencial_configurada");
    assert_eq!(v.acao, AcaoRecuperacao::Nenhuma);
    assert_eq!(v.acao_codigo, "nenhuma");
    assert!(
        !v.coletar_valor,
        "segredo ja persistido nunca volta para a interface"
    );
}

#[test]
fn credencial_expirada_exige_reautenticacao() {
    let v = vista(EstadoCofre::Disponivel, EstadoCredencial::Expirado);
    assert_eq!(v.codigo, "credencial_expirada");
    assert_eq!(v.acao, AcaoRecuperacao::Reautenticar);
    assert_eq!(v.acao_codigo, "reautenticar");
    assert!(v.coletar_valor, "login novo coleta valor transitorio");
}

#[test]
fn estado_do_cofre_manda_sobre_credencial_inconsistente() {
    // Cofre trancado nao le: a credencial guardada nao pode ser mostrada como
    // configurada, e a tela precisa do desbloqueio antes de qualquer leitura.
    let v = vista(EstadoCofre::Bloqueado, EstadoCredencial::Configurado);
    assert_eq!(v.codigo, "cofre_bloqueado");
    assert!(!v.coletar_valor);

    // Sem backend, a credencial anterior nao existe para esta sessao.
    let v = vista(EstadoCofre::Ausente, EstadoCredencial::NaoConfigurado);
    assert_eq!(v.codigo, "cofre_ausente");
    assert_eq!(v.acao, AcaoRecuperacao::OferecerAlternativaCriptografada);
}

#[test]
fn codigos_de_tela_sao_unicos_para_toda_combinacao() {
    let mut codigos = std::collections::BTreeSet::new();
    for cofre in [
        EstadoCofre::Disponivel,
        EstadoCofre::Bloqueado,
        EstadoCofre::Ausente,
        EstadoCofre::SemPermissao,
    ] {
        for cred in [
            EstadoCredencial::Configurado,
            EstadoCredencial::Expirado,
            EstadoCredencial::Bloqueado,
            EstadoCredencial::Ausente,
            EstadoCredencial::NaoConfigurado,
        ] {
            let v = vista(cofre, cred);
            assert!(!v.codigo.is_empty());
            assert!(!v.acao_codigo.is_empty());
            // Cofre indisponivel (bloqueado/ausente/sem permissao) decide a
            // vista sozinho: o codigo tem de ser o mesmo para qualquer
            // credencial, porque nada pode ser lido.
            if cofre != EstadoCofre::Disponivel {
                for outro in [
                    EstadoCredencial::Configurado,
                    EstadoCredencial::Expirado,
                    EstadoCredencial::NaoConfigurado,
                ] {
                    assert_eq!(vista(cofre, outro).codigo, v.codigo);
                }
            }
            codigos.insert(v.codigo);
        }
    }
    assert_eq!(
        codigos.len(),
        6,
        "tres estados de cofre + tres credenciais com cofre disponivel = seis codigos de tela"
    );
}

#[test]
fn vista_serializada_nao_tem_campo_de_segredo() {
    let v = vista(EstadoCofre::Disponivel, EstadoCredencial::Configurado);
    let json = serde_json::to_value(&v).unwrap();
    let obj = json.as_object().unwrap();
    // Conjunto fechado: so metadados de tela. Um campo novo que carregue o
    // valor guardado quebra este teste antes de chegar a interface.
    let chaves: std::collections::BTreeSet<&str> = obj.keys().map(|k| k.as_str()).collect();
    assert_eq!(
        chaves,
        [
            "acao",
            "acao_codigo",
            "alternativa",
            "codigo",
            "coletar_valor",
            "estado",
            "mensagem"
        ]
        .into_iter()
        .collect()
    );
    assert_eq!(obj["coletar_valor"], serde_json::json!(false));
    assert_eq!(
        obj["alternativa"],
        serde_json::json!(false),
        "vista sem origem explicita nunca se declara cofre proprio"
    );
    assert!(obj["mensagem"].is_string());
    // O valor guardado nunca aparece: nenhum campo tem conteudo com cara de
    // segredo (string longa opaca) alem da mensagem de apoio.
    for (chave, valor) in obj {
        if chave == "mensagem" {
            continue;
        }
        if let Some(s) = valor.as_str() {
            assert!(
                s.len() <= 32,
                "campo {chave} carrega string longa demais para metadado de tela"
            );
        }
    }
}

use crate::credenciais::{Alvo, Cofre, ErroCofre, Segredo};
use crate::instalacao::credenciais_vista::{vista_da_sessao, vista_da_sessao_com};

/// Cofre mínimo: estado fixo e zero ou um valor gravado no alvo da sessão.
struct CofreFixo {
    estado: EstadoCofre,
    valor: Option<String>,
}

impl Cofre for CofreFixo {
    fn estado(&self) -> EstadoCofre {
        self.estado
    }
    fn ler(&self, _alvo: &Alvo) -> Result<Option<Segredo>, ErroCofre> {
        Ok(self.valor.clone().map(Segredo::novo))
    }
    fn gravar(&mut self, _alvo: &Alvo, _segredo: Segredo) -> Result<(), ErroCofre> {
        Err(ErroCofre::Recusado)
    }
    fn apagar(&mut self, _alvo: &Alvo) -> Result<(), ErroCofre> {
        Err(ErroCofre::Recusado)
    }
}

const SESSAO_VALIDA: &str = r#"{"v":1,"contrato":3,"conta":"teste@exemplo.test","instancia":"inst-4f2a","modelos":["qwen"],"expira_em":1000}"#;

#[test]
fn cofre_bloqueado_manda_na_vista_da_sessao() {
    let cofre = CofreFixo {
        estado: EstadoCofre::Bloqueado,
        valor: Some(SESSAO_VALIDA.to_string()),
    };
    let v = vista_da_sessao(&cofre, 10);
    assert_eq!(v.codigo, "cofre_bloqueado");
    assert!(!v.coletar_valor);
}

#[test]
fn sem_sessao_gravada_pede_configurar() {
    let cofre = CofreFixo {
        estado: EstadoCofre::Disponivel,
        valor: None,
    };
    let v = vista_da_sessao(&cofre, 10);
    assert_eq!(v.codigo, "credencial_nao_configurada");
    assert!(v.coletar_valor);
}

#[test]
fn sessao_ativa_e_vencida_nao_se_confundem() {
    let cofre = CofreFixo {
        estado: EstadoCofre::Disponivel,
        valor: Some(SESSAO_VALIDA.to_string()),
    };
    assert_eq!(
        vista_da_sessao(&cofre, 999).codigo,
        "credencial_configurada"
    );
    // Vencimento inclusivo: em `expira_em` já está vencida.
    assert_eq!(vista_da_sessao(&cofre, 1000).codigo, "credencial_expirada");
}

#[test]
fn conteudo_ilegivel_nunca_vira_nao_configurada() {
    let cofre = CofreFixo {
        estado: EstadoCofre::Disponivel,
        valor: Some("lixo".to_string()),
    };
    let v = vista_da_sessao(&cofre, 10);
    assert_eq!(v.codigo, "credencial_ilegivel");
    assert_eq!(v.acao_codigo, "reautenticar");
    assert!(
        v.coletar_valor,
        "cofre disponivel aceita gravar credencial nova"
    );
}

#[test]
fn alternativa_propria_e_marcada_para_a_tela_pedir_a_senha() {
    // Cofre proprio bloqueado (sem chaveiro no SO): a tela precisa saber que o
    // desbloqueio e por senha, e nao o dialogo grafico do chaveiro.
    let cofre = CofreFixo {
        estado: EstadoCofre::Bloqueado,
        valor: None,
    };
    let v = vista_da_sessao_com(&cofre, true, 10);
    assert_eq!(v.codigo, "cofre_bloqueado");
    assert!(
        v.alternativa,
        "alternativa propria bloqueada: a tela oferece a senha"
    );
    assert!(
        !v.coletar_valor,
        "cofre trancado nao aceita valor novo antes de abrir"
    );

    // O chaveiro do SO nao usa a senha do cofre proprio: marcar `alternativa`
    // ali ofereceria um campo que nao abre nada.
    let v = vista_da_sessao_com(&cofre, false, 10);
    assert!(
        !v.alternativa,
        "chaveiro do SO nao pede senha do cofre proprio"
    );
    assert_eq!(v.codigo, "cofre_bloqueado");
}

#[test]
fn alternativa_propria_nao_atribui_a_credencial_ao_chaveiro_do_sistema() {
    // Com o cofre proprio (alternativa) aberto, o texto nao pode dizer que a
    // credencial esta no chaveiro do sistema: quem le a tela procuraria o
    // segredo no gerenciador do SO, onde ele nao esta.
    let cofre = CofreFixo {
        estado: EstadoCofre::Disponivel,
        valor: Some(SESSAO_VALIDA.to_string()),
    };
    let v = vista_da_sessao_com(&cofre, true, 10);
    assert_eq!(v.codigo, "credencial_configurada");
    assert!(
        !v.mensagem.contains("chaveiro do sistema"),
        "cofre proprio nao pode se apresentar como chaveiro do SO: {}",
        v.mensagem
    );
    assert!(
        v.mensagem.contains("cofre criptografado"),
        "a tela precisa dizer onde a credencial mora: {}",
        v.mensagem
    );

    // O mesmo estado no chaveiro do SO mantem o texto atual.
    let v = vista_da_sessao_com(&cofre, false, 10);
    assert!(!v.alternativa);
    assert!(
        v.mensagem.contains("chaveiro do sistema"),
        "chaveiro do SO continua nomeado como tal: {}",
        v.mensagem
    );
}

#[test]
fn alternativa_propria_bloqueada_pede_a_senha_do_cofre_no_texto() {
    let cofre = CofreFixo {
        estado: EstadoCofre::Bloqueado,
        valor: None,
    };
    let v = vista_da_sessao_com(&cofre, true, 10);
    assert_eq!(v.codigo, "cofre_bloqueado");
    assert_eq!(v.acao, AcaoRecuperacao::DesbloquearGrafico);
    assert!(!v.mensagem.contains("chaveiro do sistema"));
    assert!(
        v.mensagem.contains("senha"),
        "desbloqueio guiado do cofre proprio e por senha: {}",
        v.mensagem
    );

    // Chaveiro do SO trancado continua pedindo o dialogo do sistema.
    let v = vista_da_sessao_com(&cofre, false, 10);
    assert_eq!(v.codigo, "cofre_bloqueado");
    assert!(v.mensagem.contains("chaveiro do sistema"));
    assert!(!v.mensagem.contains("senha do cofre"));
}

#[test]
fn alternativa_aberta_com_credencial_configurada_nao_volta_a_pedir_senha() {
    let cofre = CofreFixo {
        estado: EstadoCofre::Disponivel,
        valor: Some(SESSAO_VALIDA.to_string()),
    };
    let v = vista_da_sessao_com(&cofre, true, 10);
    assert!(v.alternativa);
    assert_eq!(v.codigo, "credencial_configurada");
    assert!(
        !v.coletar_valor,
        "cofre aberto e credencial valida: nada a coletar"
    );
}

#[test]
fn versao_desconhecida_tambem_e_ilegivel() {
    let cofre = CofreFixo {
        estado: EstadoCofre::Disponivel,
        valor: Some(r#"{"v":99,"contrato":3,"conta":"a@b.test","instancia":"i","modelos":["m"],"expira_em":5}"#.to_string()),
    };
    assert_eq!(vista_da_sessao(&cofre, 1).codigo, "credencial_ilegivel");
}

// --- Servico do sistema x sessao do usuario (#2087, S04-af) ---

#[test]
fn cofre_trancado_no_servico_do_sistema_nao_oferece_dialogo_grafico() {
    // O processo subiu como servico do sistema: nao ha sessao grafica para o
    // dialogo do chaveiro. A tela encaminha a credencial para a sessao do
    // usuario em vez de um botao que nao abre.
    let v = vista_com_modo(
        EstadoCofre::Bloqueado,
        EstadoCredencial::Bloqueado,
        Some(ModoInicio::ServicoSistema),
    );
    assert_eq!(v.codigo, "cofre_da_sessao_do_usuario");
    assert_eq!(v.acao, AcaoRecuperacao::AbrirSessaoDoUsuario);
    assert_eq!(v.acao_codigo, "abrir_sessao_do_usuario");
    assert!(!v.coletar_valor, "servico do sistema nao coleta valor");
    assert!(!v.mensagem.is_empty());
}

#[test]
fn cofre_trancado_na_sessao_do_usuario_continua_pedindo_desbloqueio() {
    let v = vista_com_modo(
        EstadoCofre::Bloqueado,
        EstadoCredencial::Bloqueado,
        Some(ModoInicio::SessaoUsuario),
    );
    assert_eq!(v.codigo, "cofre_bloqueado");
    assert_eq!(v.acao, AcaoRecuperacao::DesbloquearGrafico);
}

#[test]
fn sem_modo_observado_a_vista_e_a_do_contrato() {
    for estado in [
        EstadoCofre::Disponivel,
        EstadoCofre::Bloqueado,
        EstadoCofre::Ausente,
        EstadoCofre::SemPermissao,
    ] {
        for credencial in [
            EstadoCredencial::Configurado,
            EstadoCredencial::NaoConfigurado,
            EstadoCredencial::Expirado,
            EstadoCredencial::Bloqueado,
            EstadoCredencial::Ausente,
        ] {
            assert_eq!(
                vista_com_modo(estado, credencial, None),
                vista(estado, credencial),
                "estado {estado:?} credencial {credencial:?}"
            );
        }
    }
}

#[test]
fn modo_nao_muda_a_vista_com_o_cofre_utilizavel() {
    for estado in [
        EstadoCofre::Disponivel,
        EstadoCofre::Ausente,
        EstadoCofre::SemPermissao,
    ] {
        for credencial in [
            EstadoCredencial::Configurado,
            EstadoCredencial::NaoConfigurado,
            EstadoCredencial::Expirado,
        ] {
            for modo in [ModoInicio::ServicoSistema, ModoInicio::SessaoUsuario] {
                assert_eq!(
                    vista_com_modo(estado, credencial, Some(modo)).codigo,
                    vista(estado, credencial).codigo,
                    "estado {estado:?} credencial {credencial:?} modo {modo:?}"
                );
            }
        }
    }
}

// --- S04-aa: a vista da sessao conhece a copia confirmada -------------------

use crate::instalacao::credenciais_vista::vista_da_sessao_recuperavel;
use std::collections::BTreeMap;

/// Cofre por chave: distingue o alvo principal do alvo do backup, ao contrario
/// do `CofreFixo`, que devolve o mesmo valor para qualquer alvo.
struct CofrePorAlvo {
    estado: EstadoCofre,
    valores: BTreeMap<String, String>,
}

impl CofrePorAlvo {
    fn novo(estado: EstadoCofre) -> Self {
        Self {
            estado,
            valores: BTreeMap::new(),
        }
    }

    fn com_backup(mut self, alvo: &Alvo) -> Self {
        let chave = crate::credenciais_backup::alvo_backup(alvo).chave();
        self.valores.insert(chave, "sessao-de-backup".to_string());
        self
    }
}

impl Cofre for CofrePorAlvo {
    fn estado(&self) -> EstadoCofre {
        self.estado
    }
    fn ler(&self, alvo: &Alvo) -> Result<Option<Segredo>, ErroCofre> {
        if self.estado != EstadoCofre::Disponivel {
            return Err(ErroCofre::Indisponivel {
                estado: self.estado,
            });
        }
        Ok(self
            .valores
            .get(&alvo.chave())
            .map(|v| Segredo::novo(v.clone())))
    }
    fn gravar(&mut self, _alvo: &Alvo, _segredo: Segredo) -> Result<(), ErroCofre> {
        Err(ErroCofre::Recusado)
    }
    fn apagar(&mut self, _alvo: &Alvo) -> Result<(), ErroCofre> {
        Err(ErroCofre::Recusado)
    }
}

fn alvo_da_sessao() -> Alvo {
    crate::instalacao::nuvem_persistencia::alvo()
}

#[test]
fn sessao_ausente_com_copia_confirmada_oferece_restaurar_do_backup() {
    // O caso que a tela prometia errado: cofre aberto, principal sumido e uma
    // copia confirmada ao lado. Antes, a tela mandava digitar o segredo de novo.
    let cofre = CofrePorAlvo::novo(EstadoCofre::Disponivel).com_backup(&alvo_da_sessao());
    let v = vista_da_sessao_recuperavel(&cofre, false, &alvo_da_sessao(), 10);
    assert_eq!(v.codigo, "credencial_restauravel");
    assert_eq!(v.acao, AcaoRecuperacao::RestaurarBackup);
    assert_eq!(v.acao_codigo, "restaurar_backup");
    assert!(
        v.coletar_valor,
        "informar uma credencial nova continua valendo como alternativa a restauracao"
    );
    assert!(
        v.mensagem.to_lowercase().contains("cópia"),
        "a mensagem precisa dizer que ha copia confirmada: {}",
        v.mensagem
    );
}

#[test]
fn sessao_ausente_sem_copia_continua_pedindo_configuracao() {
    let cofre = CofrePorAlvo::novo(EstadoCofre::Disponivel);
    let v = vista_da_sessao_recuperavel(&cofre, false, &alvo_da_sessao(), 10);
    assert_eq!(v.codigo, "credencial_nao_configurada");
    assert_eq!(v.acao, AcaoRecuperacao::Configurar);
}

#[test]
fn sessao_viva_nao_e_substituida_pela_copia() {
    let mut cofre = CofrePorAlvo::novo(EstadoCofre::Disponivel).com_backup(&alvo_da_sessao());
    cofre
        .valores
        .insert(alvo_da_sessao().chave(), SESSAO_VALIDA.to_string());
    let v = vista_da_sessao_recuperavel(&cofre, false, &alvo_da_sessao(), 999);
    assert_eq!(v.codigo, "credencial_configurada");
    assert_eq!(v.acao, AcaoRecuperacao::Nenhuma);
}

#[test]
fn cofre_trancado_nao_oferece_restauracao_com_a_copia_ao_lado() {
    // Sem leitura nao ha prova de copia, e prometer restauracao seria oferecer
    // um clique que falharia: o desbloqueio vem primeiro.
    let cofre = CofrePorAlvo::novo(EstadoCofre::Bloqueado).com_backup(&alvo_da_sessao());
    let v = vista_da_sessao_recuperavel(&cofre, true, &alvo_da_sessao(), 10);
    assert_eq!(v.codigo, "cofre_bloqueado");
    assert_eq!(v.acao, AcaoRecuperacao::DesbloquearGrafico);
    assert!(!v.coletar_valor);
}

// --- S04-ai: a casca entrega o modo de inicio a vista recuperavel -----------

use crate::instalacao::credenciais_vista::vista_da_sessao_recuperavel_com_modo;

#[test]
fn servico_do_sistema_trancado_encaminha_a_sessao_do_usuario_na_vista_da_casca() {
    // Estado real que a casca atende: cofre do chaveiro trancado e processo
    // subido como servico do sistema. A vista recuperavel nao pode oferecer o
    // dialogo grafico que nao existe nessa sessao — e a copia de backup nao
    // muda nada, porque sem leitura nao ha restauracao.
    let cofre = CofrePorAlvo::novo(EstadoCofre::Bloqueado).com_backup(&alvo_da_sessao());
    let v = vista_da_sessao_recuperavel_com_modo(
        &cofre,
        false,
        &alvo_da_sessao(),
        Some(ModoInicio::ServicoSistema),
        10,
    );
    assert_eq!(v.codigo, "cofre_da_sessao_do_usuario");
    assert_eq!(v.acao, AcaoRecuperacao::AbrirSessaoDoUsuario);
    assert_eq!(v.acao_codigo, "abrir_sessao_do_usuario");
    assert!(!v.coletar_valor);
    assert!(!v.alternativa);
}

#[test]
fn sessao_do_usuario_trancada_continua_pedindo_o_dialogo_do_chaveiro() {
    let cofre = CofrePorAlvo::novo(EstadoCofre::Bloqueado);
    let v = vista_da_sessao_recuperavel_com_modo(
        &cofre,
        false,
        &alvo_da_sessao(),
        Some(ModoInicio::SessaoUsuario),
        10,
    );
    assert_eq!(v.codigo, "cofre_bloqueado");
    assert_eq!(v.acao, AcaoRecuperacao::DesbloquearGrafico);
}

#[test]
fn sem_modo_observado_a_vista_recuperavel_nao_inventa_o_servico() {
    let cofre = CofrePorAlvo::novo(EstadoCofre::Bloqueado);
    assert_eq!(
        vista_da_sessao_recuperavel_com_modo(&cofre, false, &alvo_da_sessao(), None, 10),
        vista_da_sessao_recuperavel(&cofre, false, &alvo_da_sessao(), 10)
    );
}

#[test]
fn alternativa_propria_trancada_nao_e_encaminhada_para_a_sessao_do_usuario() {
    // A alternativa abre por senha, sem dialogo grafico: o modo de inicio nao
    // muda o caminho de quem usa o cofre proprio.
    let cofre = CofrePorAlvo::novo(EstadoCofre::Bloqueado);
    let v = vista_da_sessao_recuperavel_com_modo(
        &cofre,
        true,
        &alvo_da_sessao(),
        Some(ModoInicio::ServicoSistema),
        10,
    );
    assert_eq!(v.codigo, "cofre_bloqueado");
    assert!(v.alternativa);
}

#[test]
fn servico_do_sistema_nao_muda_a_vista_com_o_cofre_utilizavel() {
    let cofre = CofrePorAlvo::novo(EstadoCofre::Disponivel).com_backup(&alvo_da_sessao());
    let com_modo = vista_da_sessao_recuperavel_com_modo(
        &cofre,
        false,
        &alvo_da_sessao(),
        Some(ModoInicio::ServicoSistema),
        10,
    );
    let sem_modo = vista_da_sessao_recuperavel(&cofre, false, &alvo_da_sessao(), 10);
    assert_eq!(com_modo, sem_modo);
    assert_eq!(com_modo.codigo, "credencial_restauravel");
}
