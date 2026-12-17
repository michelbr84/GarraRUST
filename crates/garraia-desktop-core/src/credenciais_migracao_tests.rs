//! Testes da migracao de credencial legada para o cofre (#2087, S04-f).
//!
//! O legado (texto aberto que a instalacao antiga deixou) nunca e apagado
//! aqui: o relato diz quando ele **pode** ser removido, e so depois de o valor
//! estar confirmado no cofre. Um cofre falso em memoria exercita as guardas.

use crate::credenciais::{Alvo, CampoCredencial, Cofre, ErroCofre, EstadoCofre, Segredo};
use crate::credenciais_migracao::{FalhaMigracao, Legado, RelatoMigracao, migrar};

/// Cofre em memoria com contagem de escritas e falhas programaveis.
struct CofreFalso {
    valor: Option<String>,
    /// Valor visto pela releitura quando o cofre "nao confirma" a escrita.
    valor_inicial: Option<String>,
    estado: EstadoCofre,
    escritas: usize,
    confirma: bool,
    recusa_apartir_da_escrita: Option<usize>,
}

impl CofreFalso {
    fn novo(valor: Option<&str>) -> Self {
        Self {
            valor: valor.map(str::to_string),
            valor_inicial: valor.map(str::to_string),
            estado: EstadoCofre::Disponivel,
            escritas: 0,
            confirma: true,
            recusa_apartir_da_escrita: None,
        }
    }

    fn com_estado(estado: EstadoCofre) -> Self {
        let mut cofre = Self::novo(None);
        cofre.estado = estado;
        cofre
    }

    fn que_nao_confirma(valor: Option<&str>) -> Self {
        let mut cofre = Self::novo(valor);
        cofre.confirma = false;
        cofre
    }
}

impl Cofre for CofreFalso {
    fn estado(&self) -> EstadoCofre {
        self.estado
    }

    fn ler(&self, _alvo: &Alvo) -> Result<Option<Segredo>, ErroCofre> {
        if self.estado != EstadoCofre::Disponivel {
            return Err(ErroCofre::Indisponivel {
                estado: self.estado,
            });
        }
        let valor = if self.confirma {
            self.valor.clone()
        } else {
            self.valor_inicial.clone()
        };
        Ok(valor.map(Segredo::novo))
    }

    fn gravar(&mut self, _alvo: &Alvo, segredo: Segredo) -> Result<(), ErroCofre> {
        if self.estado != EstadoCofre::Disponivel {
            return Err(ErroCofre::Indisponivel {
                estado: self.estado,
            });
        }
        if self
            .recusa_apartir_da_escrita
            .is_some_and(|limite| self.escritas >= limite)
        {
            return Err(ErroCofre::Recusado);
        }
        self.escritas += 1;
        self.valor = Some(segredo.expor().to_string());
        Ok(())
    }

    fn apagar(&mut self, _alvo: &Alvo) -> Result<(), ErroCofre> {
        if self
            .recusa_apartir_da_escrita
            .is_some_and(|limite| self.escritas >= limite)
        {
            return Err(ErroCofre::Recusado);
        }
        self.escritas += 1;
        self.valor = None;
        Ok(())
    }
}

fn alvo() -> Alvo {
    Alvo::new("michel", CampoCredencial::CanalBot)
}

#[test]
fn legado_de_outra_instalacao_e_recusado_sem_escrever() {
    let mut cofre = CofreFalso::novo(None);
    let legado = Legado::new("123:abc", "outra-instalacao");

    let resultado = migrar(&mut cofre, &alvo(), &legado);

    assert_eq!(
        resultado,
        Err(FalhaMigracao::OutraInstalacao {
            esperada: "michel".to_string(),
            legado: "outra-instalacao".to_string(),
        })
    );
    assert_eq!(cofre.escritas, 0, "recusa antes de tocar no cofre");
    assert_eq!(cofre.valor, None);
}

#[test]
fn valor_vazio_e_recusado_sem_escrever() {
    let mut cofre = CofreFalso::novo(None);
    let legado = Legado::new("   ", "michel");

    assert_eq!(
        migrar(&mut cofre, &alvo(), &legado),
        Err(FalhaMigracao::ValorVazio)
    );
    assert_eq!(cofre.escritas, 0);
}

#[test]
fn cofre_ausente_recusa_sem_escrever() {
    let mut cofre = CofreFalso::com_estado(EstadoCofre::Ausente);
    let legado = Legado::new("123:abc", "michel");

    assert_eq!(
        migrar(&mut cofre, &alvo(), &legado),
        Err(FalhaMigracao::Cofre(ErroCofre::Indisponivel {
            estado: EstadoCofre::Ausente,
        }))
    );
    assert_eq!(cofre.escritas, 0);
}

#[test]
fn cofre_bloqueado_recusa_sem_escrever() {
    let mut cofre = CofreFalso::com_estado(EstadoCofre::Bloqueado);
    let legado = Legado::new("123:abc", "michel");

    assert_eq!(
        migrar(&mut cofre, &alvo(), &legado),
        Err(FalhaMigracao::Cofre(ErroCofre::Indisponivel {
            estado: EstadoCofre::Bloqueado,
        }))
    );
    assert_eq!(cofre.escritas, 0);
}

#[test]
fn valor_igual_ao_do_cofre_nao_reescreve() {
    let mut cofre = CofreFalso::novo(Some("123:abc"));
    let legado = Legado::new("123:abc", "michel");

    let relato = migrar(&mut cofre, &alvo(), &legado).expect("cofre ja tem o valor");

    assert_eq!(relato, RelatoMigracao::JaPresente);
    assert!(relato.legado_pode_ser_removido());
    assert_eq!(
        cofre.escritas, 0,
        "reescrever o mesmo valor e desnecessario"
    );
}

#[test]
fn valor_divergente_e_recusado_sem_sobrescrever_o_existente() {
    let mut cofre = CofreFalso::novo(Some("token-valido"));
    let legado = Legado::new("token-antigo", "michel");

    assert_eq!(
        migrar(&mut cofre, &alvo(), &legado),
        Err(FalhaMigracao::Divergente)
    );
    assert_eq!(cofre.escritas, 0);
    assert_eq!(
        cofre.valor.as_deref(),
        Some("token-valido"),
        "a credencial valida continua no cofre"
    );
}

#[test]
fn valor_ausente_no_cofre_e_migrado_e_confirmado() {
    let mut cofre = CofreFalso::novo(None);
    let legado = Legado::new("123:abc", "michel");

    let relato = migrar(&mut cofre, &alvo(), &legado).expect("migra para cofre vazio");

    assert_eq!(relato, RelatoMigracao::Migrado);
    assert!(relato.legado_pode_ser_removido());
    assert_eq!(cofre.valor.as_deref(), Some("123:abc"));
}

#[test]
fn cofre_que_nao_confirma_a_escrita_devolve_falha_e_reverte() {
    let mut cofre = CofreFalso::que_nao_confirma(None);
    let legado = Legado::new("123:abc", "michel");

    assert_eq!(
        migrar(&mut cofre, &alvo(), &legado),
        Err(FalhaMigracao::NaoConfirmada)
    );
    assert_eq!(
        cofre.valor, None,
        "a reversao devolve o cofre ao estado anterior"
    );
}

#[test]
fn reversao_que_falha_declara_estado_incerto() {
    let mut cofre = CofreFalso::que_nao_confirma(None);
    // A primeira escrita (o valor novo) entra; a reversao (apagar) falha.
    cofre.recusa_apartir_da_escrita = Some(1);

    let legado = Legado::new("123:abc", "michel");

    assert_eq!(
        migrar(&mut cofre, &alvo(), &legado),
        Err(FalhaMigracao::EstadoIncerto)
    );
    assert_eq!(
        cofre.valor.as_deref(),
        Some("123:abc"),
        "o cofre pode conter valor nao confirmado; o relato nunca diz que nada mudou"
    );
}

#[test]
fn debug_do_legado_nunca_mostra_o_valor() {
    let legado = Legado::new("123:segredo-legado", "michel");
    let texto = format!("{legado:?}");
    assert!(!texto.contains("segredo-legado"), "{texto}");
    assert!(texto.contains("<redigido>"), "{texto}");
    assert!(texto.contains("michel"), "{texto}");
}
