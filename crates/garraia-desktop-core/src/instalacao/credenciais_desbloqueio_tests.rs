//! Fluxo de desbloqueio guiado do cofre (#2087, S04).
//!
//! A tela de credenciais mostra "desbloquear_grafico" quando o cofre esta
//! trancado. Este modulo fixa a composicao entre essa acao e o resultado: o
//! dialogo do SO so e pedido quando o cofre esta *bloqueado*, e o estado
//! "desbloqueado" so e declarado quando a releitura do cofre confirma que ele
//! esta utilizavel.

use std::cell::Cell;

use crate::credenciais::{Alvo, Cofre, ErroCofre, EstadoCofre, Segredo};
use crate::instalacao::credenciais_desbloqueio::{
    Desbloqueavel, ResultadoDesbloqueio, desbloquear_e_reavaliar,
};
use crate::instalacao::nuvem_persistencia;

/// Cofre cujo estado muda quando o dialogo de desbloqueio "tem sucesso".
struct CofreQueDestranca {
    estado: Cell<EstadoCofre>,
    /// Estado que o cofre assume depois de um desbloqueio bem-sucedido.
    estado_apos_desbloqueio: EstadoCofre,
    valor: Option<String>,
    /// Chave do alvo de backup, quando o cofre guarda uma copia confirmada.
    chave_backup: Option<String>,
    /// Valor da copia confirmada, lido so no alvo de backup.
    valor_backup: Option<String>,
}

impl Cofre for CofreQueDestranca {
    fn estado(&self) -> EstadoCofre {
        self.estado.get()
    }
    fn ler(&self, alvo: &Alvo) -> Result<Option<Segredo>, ErroCofre> {
        if self.chave_backup.as_deref() == Some(alvo.chave().as_str()) {
            return Ok(self.valor_backup.clone().map(Segredo::novo));
        }
        Ok(self.valor.clone().map(Segredo::novo))
    }
    fn gravar(&mut self, _alvo: &Alvo, _segredo: Segredo) -> Result<(), ErroCofre> {
        Err(ErroCofre::Recusado)
    }
    fn apagar(&mut self, _alvo: &Alvo) -> Result<(), ErroCofre> {
        Err(ErroCofre::Recusado)
    }
}

/// Pedido de desbloqueio falso: conta chamadas e aplica o efeito configurado.
struct PedidoFalso<'a> {
    chamadas: Cell<usize>,
    resultado: Result<(), ErroCofre>,
    /// Estado aplicado ao cofre quando o desbloqueio "termina bem".
    cofre: &'a CofreQueDestranca,
}

impl Desbloqueavel for PedidoFalso<'_> {
    fn desbloquear(&self) -> Result<(), ErroCofre> {
        self.chamadas.set(self.chamadas.get() + 1);
        if self.resultado.is_ok() {
            self.cofre.estado.set(self.cofre.estado_apos_desbloqueio);
        }
        self.resultado.clone()
    }
}

fn cofre(estado: EstadoCofre, apos: EstadoCofre) -> CofreQueDestranca {
    CofreQueDestranca {
        estado: Cell::new(estado),
        estado_apos_desbloqueio: apos,
        valor: None,
        chave_backup: None,
        valor_backup: None,
    }
}

const SESSAO_VALIDA: &str = r#"{"v":1,"contrato":3,"conta":"teste@exemplo.test","instancia":"inst-4f2a","modelos":["qwen"],"expira_em":1000}"#;

#[test]
fn cofre_bloqueado_pede_o_dialogo_uma_vez_e_relata_desbloqueio() {
    let c = cofre(EstadoCofre::Bloqueado, EstadoCofre::Disponivel);
    let p = PedidoFalso {
        chamadas: Cell::new(0),
        resultado: Ok(()),
        cofre: &c,
    };
    let r = desbloquear_e_reavaliar(&c, &p, &nuvem_persistencia::alvo(), 10);
    assert_eq!(p.chamadas.get(), 1, "cofre trancado exige o dialogo do SO");
    assert_eq!(r.resultado, ResultadoDesbloqueio::Desbloqueado);
    assert_eq!(r.vista.codigo, "credencial_nao_configurada");
    assert!(
        r.vista.coletar_valor,
        "cofre aberto aceita valor transitorio"
    );
}

#[test]
fn desbloqueio_recusado_mantem_a_vista_bloqueada() {
    let c = cofre(EstadoCofre::Bloqueado, EstadoCofre::Disponivel);
    let p = PedidoFalso {
        chamadas: Cell::new(0),
        resultado: Err(ErroCofre::Recusado),
        cofre: &c,
    };
    let r = desbloquear_e_reavaliar(&c, &p, &nuvem_persistencia::alvo(), 10);
    assert_eq!(r.resultado, ResultadoDesbloqueio::NaoConcluido);
    assert_eq!(r.vista.codigo, "cofre_bloqueado");
    assert_eq!(r.vista.acao_codigo, "desbloquear_grafico");
    assert!(!r.vista.coletar_valor);
}

#[test]
fn sucesso_aparente_sem_destrancar_nao_vira_desbloqueado() {
    // O dialogo disse OK mas a colecao continua trancada (caso real de prompt
    // cancelado pelo SO): a vista nao pode prometer acesso.
    let c = cofre(EstadoCofre::Bloqueado, EstadoCofre::Bloqueado);
    let p = PedidoFalso {
        chamadas: Cell::new(0),
        resultado: Ok(()),
        cofre: &c,
    };
    let r = desbloquear_e_reavaliar(&c, &p, &nuvem_persistencia::alvo(), 10);
    assert_eq!(r.resultado, ResultadoDesbloqueio::NaoConcluido);
    assert_eq!(r.vista.codigo, "cofre_bloqueado");
    assert!(!r.vista.coletar_valor);
}

#[test]
fn cofre_ausente_nao_abre_dialogo_e_oferece_alternativa() {
    let c = cofre(EstadoCofre::Ausente, EstadoCofre::Disponivel);
    let p = PedidoFalso {
        chamadas: Cell::new(0),
        resultado: Ok(()),
        cofre: &c,
    };
    let r = desbloquear_e_reavaliar(&c, &p, &nuvem_persistencia::alvo(), 10);
    assert_eq!(p.chamadas.get(), 0, "sem chaveiro nao ha dialogo a abrir");
    assert_eq!(r.resultado, ResultadoDesbloqueio::NaoSolicitado);
    assert_eq!(r.vista.acao_codigo, "oferecer_alternativa_criptografada");
}

#[test]
fn cofre_sem_permissao_nao_abre_dialogo_e_pede_acl() {
    let c = cofre(EstadoCofre::SemPermissao, EstadoCofre::Disponivel);
    let p = PedidoFalso {
        chamadas: Cell::new(0),
        resultado: Ok(()),
        cofre: &c,
    };
    let r = desbloquear_e_reavaliar(&c, &p, &nuvem_persistencia::alvo(), 10);
    assert_eq!(p.chamadas.get(), 0, "desbloqueio nao conserta ACL");
    assert_eq!(r.resultado, ResultadoDesbloqueio::NaoSolicitado);
    assert_eq!(r.vista.acao_codigo, "reconfigurar_permissoes");
}

#[test]
fn cofre_disponivel_nao_pede_dialogo_e_le_a_sessao() {
    let c = CofreQueDestranca {
        estado: Cell::new(EstadoCofre::Disponivel),
        estado_apos_desbloqueio: EstadoCofre::Bloqueado,
        valor: Some(SESSAO_VALIDA.to_string()),
        chave_backup: None,
        valor_backup: None,
    };
    let p = PedidoFalso {
        chamadas: Cell::new(0),
        resultado: Ok(()),
        cofre: &c,
    };
    let r = desbloquear_e_reavaliar(&c, &p, &nuvem_persistencia::alvo(), 999);
    assert_eq!(p.chamadas.get(), 0);
    assert_eq!(r.resultado, ResultadoDesbloqueio::NaoSolicitado);
    assert_eq!(r.vista.codigo, "credencial_configurada");
    assert!(!r.vista.coletar_valor);
}

#[test]
fn apos_desbloquear_a_sessao_vencida_continua_vencida() {
    let c = CofreQueDestranca {
        estado: Cell::new(EstadoCofre::Bloqueado),
        estado_apos_desbloqueio: EstadoCofre::Disponivel,
        valor: Some(SESSAO_VALIDA.to_string()),
        chave_backup: None,
        valor_backup: None,
    };
    let p = PedidoFalso {
        chamadas: Cell::new(0),
        resultado: Ok(()),
        cofre: &c,
    };
    let r = desbloquear_e_reavaliar(&c, &p, &nuvem_persistencia::alvo(), 1000);
    assert_eq!(r.resultado, ResultadoDesbloqueio::Desbloqueado);
    assert_eq!(r.vista.codigo, "credencial_expirada");
    assert_eq!(r.vista.acao_codigo, "reautenticar");
}

#[test]
fn apos_desbloquear_a_copia_confirmada_volta_como_restaurar() {
    // Criterio #2087 "backup e recuperacao": com a sessao ausente e uma copia
    // confirmada no MESMO cofre, o desbloqueio do chaveiro do SO nao pode
    // mandar o usuario digitar o segredo de novo. A vista pos-tentativa tem de
    // oferecer `restaurar_backup` — a mesma regra da consulta inicial.
    let alvo = nuvem_persistencia::alvo();
    let chave_backup = crate::credenciais_backup::alvo_backup(&alvo).chave();
    let mut c = cofre(EstadoCofre::Bloqueado, EstadoCofre::Disponivel);
    c.chave_backup = Some(chave_backup);
    c.valor_backup = Some(SESSAO_VALIDA.to_string());
    let p = PedidoFalso {
        chamadas: Cell::new(0),
        resultado: Ok(()),
        cofre: &c,
    };
    let r = desbloquear_e_reavaliar(&c, &p, &alvo, 10);
    assert_eq!(r.resultado, ResultadoDesbloqueio::Desbloqueado);
    assert_eq!(r.vista.codigo, "credencial_restauravel");
    assert_eq!(r.vista.acao_codigo, "restaurar_backup");
}
