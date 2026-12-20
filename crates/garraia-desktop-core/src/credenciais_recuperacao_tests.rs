//! Testes da recuperacao a partir do backup confirmado (#2087, S04-z).
//!
//! O backup mora no mesmo cofre (S04-g), mas nada o promovia de volta: uma
//! credencial perdida obrigava o usuario a digitar tudo de novo, mesmo com uma
//! copia confirmada ao lado. Estes testes fixam a decisao (a tela oferece
//! `restaurar_backup` quando ha copia e o principal sumiu) e a promocao real,
//! que nunca passa por cima de credencial viva.

use std::collections::BTreeMap;

use crate::credenciais::{
    AcaoRecuperacao, Alvo, CampoCredencial, Cofre, ErroCofre, EstadoCofre, EstadoCredencial,
    Segredo,
};
use crate::credenciais_recuperacao::{RelatoRecuperacao, acao_com_backup, recuperar};

struct CofreFalso {
    valores: BTreeMap<String, String>,
    estado: EstadoCofre,
    escritas: usize,
}

impl CofreFalso {
    fn novo() -> Self {
        Self {
            valores: BTreeMap::new(),
            estado: EstadoCofre::Disponivel,
            escritas: 0,
        }
    }
}

impl Cofre for CofreFalso {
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

    fn gravar(&mut self, alvo: &Alvo, valor: Segredo) -> Result<(), ErroCofre> {
        if self.estado != EstadoCofre::Disponivel {
            return Err(ErroCofre::Indisponivel {
                estado: self.estado,
            });
        }
        self.escritas += 1;
        self.valores.insert(alvo.chave(), valor.expor().to_string());
        Ok(())
    }

    fn apagar(&mut self, alvo: &Alvo) -> Result<(), ErroCofre> {
        self.valores.remove(&alvo.chave());
        Ok(())
    }
}

fn alvo() -> Alvo {
    Alvo::new("instalacao-teste", CampoCredencial::ProvedorApi)
}

fn alvo_do_backup() -> Alvo {
    crate::credenciais_backup::alvo_backup(&alvo())
}

#[test]
fn sem_credencial_e_com_backup_a_tela_oferece_restaurar() {
    let mut cofre = CofreFalso::novo();
    cofre
        .gravar(&alvo_do_backup(), Segredo::novo("sk-backup"))
        .unwrap();

    assert_eq!(
        acao_com_backup(&cofre, &alvo(), EstadoCredencial::NaoConfigurado),
        AcaoRecuperacao::RestaurarBackup
    );
}

#[test]
fn sem_credencial_e_sem_backup_a_tela_pede_configurar() {
    let cofre = CofreFalso::novo();

    assert_eq!(
        acao_com_backup(&cofre, &alvo(), EstadoCredencial::NaoConfigurado),
        AcaoRecuperacao::Configurar
    );
}

#[test]
fn credencial_configurada_nao_oferece_restaurar_mesmo_com_backup() {
    let mut cofre = CofreFalso::novo();
    cofre.gravar(&alvo(), Segredo::novo("sk-viva")).unwrap();
    cofre
        .gravar(&alvo_do_backup(), Segredo::novo("sk-backup"))
        .unwrap();

    assert_eq!(
        acao_com_backup(&cofre, &alvo(), EstadoCredencial::Configurado),
        AcaoRecuperacao::Nenhuma
    );
}

#[test]
fn cofre_bloqueado_pede_desbloqueio_e_nao_restaura() {
    let mut cofre = CofreFalso::novo();
    cofre
        .gravar(&alvo_do_backup(), Segredo::novo("sk-backup"))
        .unwrap();
    cofre.estado = EstadoCofre::Bloqueado;

    assert_eq!(
        acao_com_backup(&cofre, &alvo(), EstadoCredencial::Bloqueado),
        AcaoRecuperacao::DesbloquearGrafico
    );
    // A leitura do backup nao pode acontecer com o chaveiro trancado: a
    // decisao vem do estado do cofre, nao de um `ler` que falharia.
    assert!(recuperar(&mut cofre, &alvo()).is_err());
}

#[test]
fn recuperar_promove_o_backup_e_a_credencial_volta_a_servir() {
    let mut cofre = CofreFalso::novo();
    cofre
        .gravar(&alvo_do_backup(), Segredo::novo("sk-backup"))
        .unwrap();

    let relato = recuperar(&mut cofre, &alvo()).unwrap();
    assert_eq!(relato, RelatoRecuperacao::Restaurado);
    assert_eq!(
        cofre.ler(&alvo()).unwrap().map(|s| s.expor().to_string()),
        Some("sk-backup".to_string())
    );
    assert_eq!(
        acao_com_backup(&cofre, &alvo(), EstadoCredencial::Configurado),
        AcaoRecuperacao::Nenhuma
    );
}

#[test]
fn recuperar_nunca_passa_por_cima_de_credencial_viva() {
    let mut cofre = CofreFalso::novo();
    cofre.gravar(&alvo(), Segredo::novo("sk-viva")).unwrap();
    cofre
        .gravar(&alvo_do_backup(), Segredo::novo("sk-backup"))
        .unwrap();

    assert_eq!(
        recuperar(&mut cofre, &alvo()).unwrap(),
        RelatoRecuperacao::JaPresente
    );
    assert_eq!(
        cofre.ler(&alvo()).unwrap().map(|s| s.expor().to_string()),
        Some("sk-viva".to_string())
    );
    // `JaPresente` nao escreve: a credencial viva continua sendo a unica
    // copia alterada por ninguem.
    assert_eq!(cofre.escritas, 2);
}

#[test]
fn recuperar_sem_backup_nao_escreve_nada() {
    let mut cofre = CofreFalso::novo();

    assert_eq!(
        recuperar(&mut cofre, &alvo()).unwrap(),
        RelatoRecuperacao::SemBackup
    );
    assert_eq!(cofre.escritas, 0);
}
