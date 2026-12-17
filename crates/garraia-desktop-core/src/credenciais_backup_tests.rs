//! Testes do backup e da restauracao de credenciais protegidas (#2087, S04-g).
//!
//! O backup mora no **mesmo cofre do SO**, num alvo derivado — nunca em texto
//! aberto, nunca em arquivo. Um cofre falso indexado por `Alvo` exercita as
//! guardas: copia confirmada por releitura, recusa de sobrescrever backup
//! existente diferente, e restauracao que nunca passa por cima de uma
//! credencial valida.

use std::collections::BTreeMap;

use crate::credenciais::{Alvo, CampoCredencial, Cofre, ErroCofre, EstadoCofre, Segredo};
use crate::credenciais_backup::{
    FalhaBackup, FalhaRestauracao, RelatoBackup, RelatoRestauracao, alvo_backup, criar_backup,
    restaurar,
};

/// Cofre em memoria por alvo, com escritas contadas e releitura programavel.
struct CofreFalso {
    valores: BTreeMap<String, String>,
    /// Valor visto pela releitura quando o cofre "nao confirma" a escrita.
    visto: Option<BTreeMap<String, String>>,
    estado: EstadoCofre,
    escritas: usize,
    confirma: bool,
}

impl CofreFalso {
    fn novo() -> Self {
        Self {
            valores: BTreeMap::new(),
            visto: None,
            estado: EstadoCofre::Disponivel,
            escritas: 0,
            confirma: true,
        }
    }

    fn com(par: &[(&Alvo, &str)]) -> Self {
        let mut cofre = Self::novo();
        for (alvo, valor) in par {
            cofre.valores.insert(alvo.chave(), (*valor).to_string());
        }
        cofre
    }

    fn com_estado(estado: EstadoCofre) -> Self {
        let mut cofre = Self::novo();
        cofre.estado = estado;
        cofre
    }

    /// Escritas passam, mas a releitura continua vendo o estado anterior.
    fn que_nao_confirma(mut self) -> Self {
        self.confirma = false;
        self.visto = Some(self.valores.clone());
        self
    }

    fn valor(&self, alvo: &Alvo) -> Option<&str> {
        self.valores.get(&alvo.chave()).map(String::as_str)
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
        let fonte = if self.confirma {
            &self.valores
        } else {
            self.visto.as_ref().expect("visto definido")
        };
        Ok(fonte.get(&alvo.chave()).map(Segredo::novo))
    }

    fn gravar(&mut self, alvo: &Alvo, segredo: Segredo) -> Result<(), ErroCofre> {
        if self.estado != EstadoCofre::Disponivel {
            return Err(ErroCofre::Indisponivel {
                estado: self.estado,
            });
        }
        self.escritas += 1;
        self.valores
            .insert(alvo.chave(), segredo.expor().to_string());
        Ok(())
    }

    fn apagar(&mut self, alvo: &Alvo) -> Result<(), ErroCofre> {
        if self.estado != EstadoCofre::Disponivel {
            return Err(ErroCofre::Indisponivel {
                estado: self.estado,
            });
        }
        self.escritas += 1;
        self.valores.remove(&alvo.chave());
        Ok(())
    }
}

fn alvo() -> Alvo {
    Alvo::new("instalacao-a", CampoCredencial::ProvedorApi)
}

#[test]
fn backup_copia_o_principal_para_o_alvo_de_backup() {
    let mut cofre = CofreFalso::com(&[(&alvo(), "sk-ant-1")]);

    let relato = criar_backup(&mut cofre, &alvo()).expect("backup deve passar");

    assert_eq!(relato, RelatoBackup::Copiado);
    assert_eq!(cofre.valor(&alvo_backup(&alvo())), Some("sk-ant-1"));
    // O principal continua no lugar: o backup nunca substitui a credencial viva.
    assert_eq!(cofre.valor(&alvo()), Some("sk-ant-1"));
}

#[test]
fn backup_recusa_cofre_bloqueado_sem_escrever() {
    let mut cofre = CofreFalso::com_estado(EstadoCofre::Bloqueado);

    let falha = criar_backup(&mut cofre, &alvo()).expect_err("bloqueado deve recusar");

    assert!(matches!(falha, FalhaBackup::Cofre(_)), "{falha}");
    assert_eq!(cofre.escritas, 0);
}

#[test]
fn backup_sem_principal_nao_escreve_nada() {
    let mut cofre = CofreFalso::novo();

    let relato = criar_backup(&mut cofre, &alvo()).expect("ausencia de principal nao e erro");

    assert_eq!(relato, RelatoBackup::NadaAguardar);
    assert_eq!(cofre.escritas, 0);
}

#[test]
fn backup_igual_nao_reescreve() {
    let mut cofre = CofreFalso::com(&[(&alvo(), "sk-ant-1"), (&alvo_backup(&alvo()), "sk-ant-1")]);

    let relato = criar_backup(&mut cofre, &alvo()).expect("backup ja presente");

    assert_eq!(relato, RelatoBackup::JaGuardado);
    assert_eq!(cofre.escritas, 0);
}

#[test]
fn backup_divergente_preserva_o_backup_existente() {
    let mut cofre = CofreFalso::com(&[
        (&alvo(), "sk-ant-nova"),
        (&alvo_backup(&alvo()), "sk-ant-antiga"),
    ]);

    let falha = criar_backup(&mut cofre, &alvo()).expect_err("divergente deve recusar");

    assert!(matches!(falha, FalhaBackup::Divergente), "{falha}");
    assert_eq!(cofre.valor(&alvo_backup(&alvo())), Some("sk-ant-antiga"));
    assert_eq!(cofre.escritas, 0);
}

#[test]
fn backup_nao_confirmado_reverte_e_apaga_o_backup_parcial() {
    let mut cofre = CofreFalso::com(&[(&alvo(), "sk-ant-1")]).que_nao_confirma();

    let falha = criar_backup(&mut cofre, &alvo()).expect_err("releitura deve divergir");

    assert!(matches!(falha, FalhaBackup::Verificacao), "{falha}");
    // A reversao usou `apagar`: o backup parcial nao sobrevive.
    assert_eq!(cofre.valor(&alvo_backup(&alvo())), None);
}

#[test]
fn restauracao_com_principal_presente_nao_toca_nada() {
    let mut cofre = CofreFalso::com(&[
        (&alvo(), "sk-ant-viva"),
        (&alvo_backup(&alvo()), "sk-ant-antiga"),
    ]);

    let relato = restaurar(&mut cofre, &alvo()).expect("principal presente e sucesso");

    assert_eq!(relato, RelatoRestauracao::JaPresente);
    assert_eq!(cofre.valor(&alvo()), Some("sk-ant-viva"));
    assert_eq!(cofre.valor(&alvo_backup(&alvo())), Some("sk-ant-antiga"));
    assert_eq!(cofre.escritas, 0);
}

#[test]
fn restauracao_sem_backup_e_sem_escrita() {
    let mut cofre = CofreFalso::novo();

    let relato = restaurar(&mut cofre, &alvo()).expect("sem backup nao e erro de cofre");

    assert_eq!(relato, RelatoRestauracao::SemBackup);
    assert_eq!(cofre.escritas, 0);
}

#[test]
fn restauracao_grava_o_principal_e_preserva_o_backup() {
    let mut cofre = CofreFalso::com(&[(&alvo_backup(&alvo()), "sk-ant-1")]);

    let relato = restaurar(&mut cofre, &alvo()).expect("restauracao simples");

    assert_eq!(relato, RelatoRestauracao::Restaurado);
    assert_eq!(cofre.valor(&alvo()), Some("sk-ant-1"));
    assert_eq!(cofre.valor(&alvo_backup(&alvo())), Some("sk-ant-1"));
}

#[test]
fn restauracao_nao_confirmada_devolve_o_principal_ao_estado_anterior() {
    let mut cofre = CofreFalso::com(&[(&alvo_backup(&alvo()), "sk-ant-1")]).que_nao_confirma();

    let falha = restaurar(&mut cofre, &alvo()).expect_err("releitura deve divergir");

    assert!(matches!(falha, FalhaRestauracao::Verificacao), "{falha}");
    // O principal ausente voltou a ausente; o backup segue intacto.
    assert_eq!(cofre.valor(&alvo()), None);
    assert_eq!(cofre.valor(&alvo_backup(&alvo())), Some("sk-ant-1"));
}

#[test]
fn restauracao_recusa_cofre_bloqueado_sem_escrever() {
    let mut cofre = CofreFalso::com_estado(EstadoCofre::Bloqueado);

    let falha = restaurar(&mut cofre, &alvo()).expect_err("bloqueado deve recusar");

    assert!(matches!(falha, FalhaRestauracao::Cofre(_)), "{falha}");
    assert_eq!(cofre.escritas, 0);
}

#[test]
fn restauracao_de_backup_vazio_e_recusada() {
    let mut cofre = CofreFalso::com(&[(&alvo_backup(&alvo()), "  ")]);

    let falha = restaurar(&mut cofre, &alvo()).expect_err("backup vazio deve recusar");

    assert!(matches!(falha, FalhaRestauracao::ValorVazio), "{falha}");
    assert_eq!(cofre.escritas, 0);
}

#[test]
fn backup_vazio_e_recusado() {
    let mut cofre = CofreFalso::com(&[(&alvo(), "   ")]);

    let falha = criar_backup(&mut cofre, &alvo()).expect_err("vazio deve recusar");

    assert!(matches!(falha, FalhaBackup::ValorVazio), "{falha}");
    assert_eq!(cofre.escritas, 0);
}
