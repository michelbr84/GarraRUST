//! Contrato da gravacao da credencial coletada na tela (#2087, S04-am).
//!
//! A vista promete `coletar_valor` quando ha onde gravar, mas ate esta fatia
//! nenhum comando aceitava o valor digitado. Estas guardas fixam a porta:
//! valor transitorio validado em memoria (vazio/controle/longo recusam sem
//! tocar no cofre), copia de retorno garantida **antes** de substituir uma
//! credencial viva, e recusa quando a copia nao pode ser confirmada.

use std::collections::BTreeMap;

use crate::credenciais::{Alvo, CampoCredencial, Cofre, ErroCofre, EstadoCofre, Segredo};
use crate::credenciais_backup::alvo_backup;
use crate::instalacao::credenciais_gravacao::{
    FalhaGravacao, RelatoGravacao, TAMANHO_MAXIMO, gravar,
};

/// Cofre em memoria por alvo, com escritas contadas e alvos que recusam escrita.
struct CofreFalso {
    valores: BTreeMap<String, String>,
    estado: EstadoCofre,
    escritas: usize,
    recusa_escrita: Vec<String>,
}

impl CofreFalso {
    fn novo() -> Self {
        Self {
            valores: BTreeMap::new(),
            estado: EstadoCofre::Disponivel,
            escritas: 0,
            recusa_escrita: Vec::new(),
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

    fn recusando_escrita_em(mut self, alvo: &Alvo) -> Self {
        self.recusa_escrita.push(alvo.chave());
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
        Ok(self.valores.get(&alvo.chave()).map(Segredo::novo))
    }

    fn gravar(&mut self, alvo: &Alvo, valor: Segredo) -> Result<(), ErroCofre> {
        if self.recusa_escrita.contains(&alvo.chave()) {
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
    Alvo::new("openrouter", CampoCredencial::ProvedorApi)
}

#[test]
fn gravar_recusa_valor_vazio_sem_tocar_no_cofre() {
    let alvo = alvo();
    let mut cofre = CofreFalso::novo();
    let falha = gravar(&mut cofre, &alvo, "   \n\t ").unwrap_err();
    assert_eq!(falha, FalhaGravacao::Recusada("vazio"));
    assert_eq!(cofre.escritas, 0, "valor vazio nao pode virar escrita");
    assert_eq!(cofre.valor(&alvo), None);
}

#[test]
fn gravar_recusa_valor_com_quebra_de_linha() {
    let alvo = alvo();
    let mut cofre = CofreFalso::novo();
    let falha = gravar(&mut cofre, &alvo, "chave-com\nquebra").unwrap_err();
    assert_eq!(falha, FalhaGravacao::Recusada("formato"));
    assert_eq!(cofre.escritas, 0);
}

#[test]
fn gravar_recusa_valor_alem_do_teto_sem_tocar_no_cofre() {
    let alvo = alvo();
    let mut cofre = CofreFalso::novo();
    let longo = "a".repeat(TAMANHO_MAXIMO + 1);
    let falha = gravar(&mut cofre, &alvo, &longo).unwrap_err();
    assert_eq!(falha, FalhaGravacao::Recusada("longo"));
    assert_eq!(cofre.escritas, 0);
    assert_eq!(cofre.valor(&alvo), None);
}

#[test]
fn gravar_primeira_credencial_nao_cria_backup_vazio() {
    let alvo = alvo();
    let mut cofre = CofreFalso::novo();
    let relato = gravar(&mut cofre, &alvo, "chave-nova").unwrap();
    assert_eq!(relato, RelatoGravacao::Gravado);
    assert_eq!(cofre.valor(&alvo), Some("chave-nova"));
    assert_eq!(
        cofre.valor(&alvo_backup(&alvo)),
        None,
        "sem credencial anterior nao ha o que preservar"
    );
    assert_eq!(cofre.escritas, 1);
}

#[test]
fn gravar_substituicao_garante_copia_de_retorno_antes_de_trocar() {
    let alvo = alvo();
    let mut cofre = CofreFalso::com(&[(&alvo, "antiga")]);
    let relato = gravar(&mut cofre, &alvo, "nova").unwrap();
    assert_eq!(relato, RelatoGravacao::Substituido);
    assert_eq!(cofre.valor(&alvo), Some("nova"));
    assert_eq!(
        cofre.valor(&alvo_backup(&alvo)),
        Some("antiga"),
        "a credencial que sai tem de continuar recuperavel"
    );
}

#[test]
fn gravar_substituicao_preserva_backup_anterior_e_nao_recusa_a_troca() {
    let alvo = alvo();
    let mut cofre = CofreFalso::com(&[(&alvo, "viva"), (&alvo_backup(&alvo), "original")]);
    let relato = gravar(&mut cofre, &alvo, "rotacionada").unwrap();
    assert_eq!(relato, RelatoGravacao::Substituido);
    assert_eq!(cofre.valor(&alvo), Some("rotacionada"));
    assert_eq!(
        cofre.valor(&alvo_backup(&alvo)),
        Some("original"),
        "backup divergente e copia boa: preservar, nao sobrescrever nem bloquear"
    );
}

#[test]
fn gravar_igual_ao_presente_nao_reescreve() {
    let alvo = alvo();
    let mut cofre = CofreFalso::com(&[(&alvo, "mesma")]);
    let relato = gravar(&mut cofre, &alvo, "mesma").unwrap();
    assert_eq!(relato, RelatoGravacao::JaGravada);
    assert_eq!(cofre.escritas, 0, "mesmo valor nao e troca");
}

#[test]
fn gravar_com_backup_nao_confirmado_recusa_e_nao_toca_no_principal() {
    let alvo = alvo();
    let mut cofre = CofreFalso::com(&[(&alvo, "antiga")]).recusando_escrita_em(&alvo_backup(&alvo));
    let falha = gravar(&mut cofre, &alvo, "nova").unwrap_err();
    assert_eq!(
        falha,
        FalhaGravacao::Backup,
        "copia nao confirmada recusa a troca"
    );
    assert_eq!(cofre.valor(&alvo), Some("antiga"));
    assert_eq!(cofre.escritas, 0, "nada foi escrito, nem no principal");
}

#[test]
fn gravar_com_cofre_bloqueado_recusa_sem_escrita() {
    let alvo = alvo();
    let mut cofre = CofreFalso::com_estado(EstadoCofre::Bloqueado);
    let falha = gravar(&mut cofre, &alvo, "chave").unwrap_err();
    assert!(matches!(falha, FalhaGravacao::Cofre(_)));
    assert_eq!(cofre.escritas, 0);
}

#[test]
fn gravar_sobre_credencial_em_branco_troca_sem_exigir_copia() {
    // Um principal so com espacos nao e credencial: `criar_backup` recusa
    // guarda-lo (`ValorVazio`). Isso nao pode virar "copia nao confirmada" e
    // travar a tela para sempre — nao ha nada a recuperar, a troca segue.
    let alvo = alvo();
    let mut cofre = CofreFalso::com(&[(&alvo, "   ")]);
    let relato = gravar(&mut cofre, &alvo, "nova").unwrap();
    assert_eq!(relato, RelatoGravacao::Substituido);
    assert_eq!(cofre.valor(&alvo), Some("nova"));
    assert_eq!(
        cofre.valor(&alvo_backup(&alvo)),
        None,
        "valor em branco nao vira copia de retorno"
    );
}
