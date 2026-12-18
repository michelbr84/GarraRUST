//! Restauração da sessão Cloud a partir do cofre ao abrir o aplicativo (#2090).
//!
//! O que os testes travam:
//!
//! 1. cofre vazio devolve `Desconectado` — primeira abertura não finge sessão;
//! 2. sessão persistida e dentro do prazo volta `Conectada` **e** a conexão
//!    restaurada autoriza exatamente o modelo e a instância gravados;
//! 3. sessão vencida não vira conexão: `Expirada`, sem autorização;
//! 4. contrato de outro cliente não vira conexão utilizável: `Incompativel`;
//! 5. conteúdo corrompido é erro (`Ilegivel`), não `Desconectado` — pareamento
//!    novo não pode ser oferecido como primeira vez;
//! 6. cofre indisponível propaga o erro do cofre, nunca cai para sem sessão.

use std::collections::BTreeMap;

use super::nuvem::CONTRATO;
use super::nuvem_persistencia::{self, ErroSessao, SessaoPersistida, gravar};
use super::nuvem_restauracao::restaurar;
use super::nuvem_vista::Vista;
use crate::credenciais::{Alvo, CampoCredencial, Cofre, ErroCofre, EstadoCofre, Segredo};

#[derive(Default)]
struct CofreEmMemoria {
    estado: Option<EstadoCofre>,
    valores: BTreeMap<String, String>,
    /// Quantas vezes `ler` foi chamado — prova que o boot nao re-le o cofre.
    leituras: std::cell::Cell<usize>,
}

impl CofreEmMemoria {
    fn disponivel() -> Self {
        Self {
            estado: None,
            valores: BTreeMap::new(),
            ..Self::default()
        }
    }

    fn com(estado: EstadoCofre) -> Self {
        Self {
            estado: Some(estado),
            ..Self::default()
        }
    }

    /// Entrega contagem de leituras do cofre a esta rodada.
    fn leituras(&self) -> usize {
        self.leituras.get()
    }

    /// Zera a contagem depois das escritas de preparo: o que se mede e a
    /// leitura do boot (gravar confirma por releitura e conta tambem).
    fn zerar_leituras(&self) {
        self.leituras.set(0);
    }

    /// Conta a tentativa antes de recusar: o boot tentou ler, mesmo bloqueado.
    fn bloqueado(&mut self, estado: EstadoCofre) {
        self.estado = Some(estado);
    }

    fn desbloquear(&mut self) {
        self.estado = None;
    }

    fn alvo() -> Alvo {
        Alvo::new("garra-cloud", CampoCredencial::NuvemSessao)
    }

    fn semear(&mut self, texto: &str) {
        self.valores.insert(Self::alvo().chave(), texto.to_owned());
    }
}

impl Cofre for CofreEmMemoria {
    fn estado(&self) -> EstadoCofre {
        self.estado.unwrap_or(EstadoCofre::Disponivel)
    }

    fn ler(&self, alvo: &Alvo) -> Result<Option<Segredo>, ErroCofre> {
        self.leituras.set(self.leituras.get() + 1);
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

fn sessao(expira_em: u64) -> SessaoPersistida {
    SessaoPersistida {
        contrato: CONTRATO,
        conta: "alice@example.com".to_owned(),
        instancia: "inst-1".to_owned(),
        modelos: vec!["m1".to_owned()],
        expira_em,
    }
}

const AGORA: u64 = 2_000_000_000;

#[test]
fn cofre_vazio_devolve_desconectado_sem_conexao() {
    let cofre = CofreEmMemoria::disponivel();
    let r = restaurar(&cofre, AGORA).expect("cofre vazio nao e erro");
    assert!(!r.conexao.is_some(), "sem sessao gravada nao ha conexao");
    assert_eq!(r.vista, Vista::de(super::nuvem::Estado::Desconectado, None));
}

#[test]
fn sessao_ativa_volta_conectada_e_autoriza_so_o_persistido() {
    let mut cofre = CofreEmMemoria::disponivel();
    gravar(&mut cofre, &sessao(AGORA + 100)).unwrap();

    let r = restaurar(&cofre, AGORA).expect("sessao ativa restaura");
    assert_eq!(r.vista.codigo, "conectada");
    let conexao = r.conexao.expect("sessao ativa devolve conexao");
    assert_eq!(conexao.estado(), super::nuvem::Estado::Conectada);
    assert_eq!(conexao.conta(), Some("alice@example.com"));
    assert_eq!(conexao.expira_em(), AGORA + 100);
    assert!(conexao.autoriza("m1", "inst-1"));
    assert!(!conexao.autoriza("m2", "inst-1"));
    assert!(!conexao.autoriza("m1", "inst-2"));
}

#[test]
fn sessao_vencida_nao_vira_conexao() {
    let mut cofre = CofreEmMemoria::disponivel();
    gravar(&mut cofre, &sessao(AGORA)).unwrap();

    let r = restaurar(&cofre, AGORA).expect("vencida ainda e leitura valida");
    assert!(r.conexao.is_none(), "vencida nao conecta");
    assert_eq!(r.vista.codigo, "expirado");
}

#[test]
fn contrato_de_outro_cliente_e_incompativel() {
    let mut cofre = CofreEmMemoria::disponivel();
    let mut s = sessao(AGORA + 100);
    s.contrato = CONTRATO + 1;
    gravar(&mut cofre, &s).unwrap();

    let r = restaurar(&cofre, AGORA).expect("contrato diferente e estado, nao erro");
    assert!(r.conexao.is_none(), "contrato desconhecido nao conecta");
    assert_eq!(r.vista.codigo, "contrato_incompativel");
    assert_eq!(r.vista.estado, super::nuvem::Estado::Incompativel);
}

#[test]
fn payload_corrompido_propaga_ilegivel() {
    let mut cofre = CofreEmMemoria::disponivel();
    cofre.semear("nao e json");

    match restaurar(&cofre, AGORA) {
        Err(ErroSessao::Ilegivel { .. }) => {}
        outro => panic!("corrompido tinha de ser Ilegivel, veio {outro:?}"),
    }
    // A sonda não apaga o que não entendeu.
    assert!(cofre.valores.contains_key(&CofreEmMemoria::alvo().chave()));
}

#[test]
fn cofre_indisponivel_propaga_erro() {
    let cofre = CofreEmMemoria::com(EstadoCofre::Bloqueado);
    match restaurar(&cofre, AGORA) {
        Err(ErroSessao::Cofre(_)) => {}
        outro => panic!("cofre bloqueado tinha de propagar erro, veio {outro:?}"),
    }
}

#[test]
fn restauracao_nao_altera_o_cofre() {
    let mut cofre = CofreEmMemoria::disponivel();
    gravar(&mut cofre, &sessao(AGORA + 100)).unwrap();
    let antes = nuvem_persistencia::ler(&cofre, AGORA).unwrap();
    let _ = restaurar(&cofre, AGORA).unwrap();
    let depois = nuvem_persistencia::ler(&cofre, AGORA).unwrap();
    assert_eq!(antes, depois, "restaurar e somente leitura");
}

// ── Restauração no boot da casca (#2087, S04): uma leitura por processo ─────

use super::nuvem::Autorizacao;
use super::nuvem::Conexao;
use super::nuvem_restauracao::RestauracaoDoBoot;
use super::nuvem_sessao::Sessao;

#[test]
fn boot_restaura_conectada_lendo_o_cofre_uma_vez_so() {
    let mut cofre = CofreEmMemoria::disponivel();
    gravar(&mut cofre, &sessao(AGORA + 100)).unwrap();
    cofre.zerar_leituras();
    let mut sessao = Sessao::nova();
    let mut boot = RestauracaoDoBoot::nova();

    let primeira = boot
        .vista(&mut sessao, &cofre, AGORA)
        .expect("ativo restaura");
    assert_eq!(primeira.codigo, "conectada");
    assert_eq!(cofre.leituras(), 1, "o boot le o cofre uma vez");
    assert!(sessao.tem_conexao(), "a sessao em memoria foi adotada");
    assert_eq!(sessao.vista().estado, super::nuvem::Estado::Conectada);

    // Cofre esvaziado depois do boot (outro processo/instalacao): a tela nao
    // pode voltar a "desconectado" sem gesto — a sessao viva continua.
    cofre.valores.clear();
    let segunda = boot
        .vista(&mut sessao, &cofre, AGORA + 200)
        .expect("sem erro");
    assert_eq!(segunda.codigo, "conectada");
    assert_eq!(cofre.leituras(), 1, "nao re-le o cofre a cada consulta");
}

#[test]
fn boot_sessao_vencida_nao_adota_e_mantem_expirada() {
    let mut cofre = CofreEmMemoria::disponivel();
    gravar(&mut cofre, &sessao(AGORA)).unwrap();
    cofre.zerar_leituras();
    let mut sessao = Sessao::nova();
    let mut boot = RestauracaoDoBoot::nova();

    let primeira = boot
        .vista(&mut sessao, &cofre, AGORA)
        .expect("vencida nao e erro");
    assert_eq!(primeira.codigo, "expirado");
    assert!(!sessao.tem_conexao(), "vencida nunca conecta");

    let segunda = boot
        .vista(&mut sessao, &cofre, AGORA + 1)
        .expect("sem erro");
    assert_eq!(
        segunda.codigo, "expirado",
        "a tela continua pedindo reautenticacao"
    );
    assert_eq!(cofre.leituras(), 1);
}

#[test]
fn boot_contrato_incompativel_nao_adota_e_se_repete() {
    let mut cofre = CofreEmMemoria::disponivel();
    let mut alheia = sessao(AGORA + 100);
    alheia.contrato = CONTRATO + 1;
    gravar(&mut cofre, &alheia).unwrap();
    let mut sessao = Sessao::nova();
    let mut boot = RestauracaoDoBoot::nova();

    let primeira = boot
        .vista(&mut sessao, &cofre, AGORA)
        .expect("incompativel nao e erro");
    assert_eq!(primeira.estado, super::nuvem::Estado::Incompativel);
    assert!(!sessao.tem_conexao());
    let segunda = boot.vista(&mut sessao, &cofre, AGORA).expect("sem erro");
    assert_eq!(segunda.estado, super::nuvem::Estado::Incompativel);
}

#[test]
fn boot_cofre_bloqueado_tenta_de_novo_quando_desbloqueia() {
    let mut cofre = CofreEmMemoria::disponivel();
    gravar(&mut cofre, &sessao(AGORA + 100)).unwrap();
    cofre.bloqueado(EstadoCofre::Bloqueado);
    let mut sessao = Sessao::nova();
    let mut boot = RestauracaoDoBoot::nova();

    match boot.vista(&mut sessao, &cofre, AGORA) {
        Err(ErroSessao::Cofre(_)) => {}
        outro => panic!("cofre bloqueado tinha de propagar erro, veio {outro:?}"),
    }
    assert!(!sessao.tem_conexao(), "tentativa falha nao adota nada");

    cofre.desbloquear();
    let depois = boot
        .vista(&mut sessao, &cofre, AGORA)
        .expect("desbloqueado restaura");
    assert_eq!(depois.codigo, "conectada");
    assert!(
        sessao.tem_conexao(),
        "retentar depois do desbloqueio adota a sessao"
    );
}

#[test]
fn boot_com_sessao_ja_adotada_nunca_toca_o_cofre() {
    let mut cofre = CofreEmMemoria::disponivel();
    gravar(&mut cofre, &sessao(AGORA + 100)).unwrap();
    let mut sessao = Sessao::nova();
    let outra = Autorizacao {
        contrato: CONTRATO,
        conta: "bob@example.com".to_owned(),
        instancia: "inst-9".to_owned(),
        modelos: vec!["m9".to_owned()],
    };
    sessao
        .adotar(Conexao::restaurada(outra, AGORA + 100))
        .expect("primeira adocao conecta");
    cofre.zerar_leituras();
    let mut boot = RestauracaoDoBoot::nova();

    let vista = boot.vista(&mut sessao, &cofre, AGORA).expect("sem erro");
    assert_eq!(vista.codigo, "conectada");
    assert_eq!(
        cofre.leituras(),
        0,
        "restauracao nunca sobrescreve sessao viva"
    );
    assert_eq!(sessao.vista().estado, super::nuvem::Estado::Conectada);
}

#[test]
fn boot_sem_sessao_diz_desconectado_e_nao_re_le() {
    let cofre = CofreEmMemoria::disponivel();
    let mut sessao = Sessao::nova();
    let mut boot = RestauracaoDoBoot::nova();

    let primeira = boot
        .vista(&mut sessao, &cofre, AGORA)
        .expect("vazio nao e erro");
    assert_eq!(primeira.codigo, "desconectado");
    let segunda = boot.vista(&mut sessao, &cofre, AGORA).expect("sem erro");
    assert_eq!(segunda.codigo, "desconectado");
    assert_eq!(cofre.leituras(), 1);
}

/// Desconectar depois do boot que restaurou: a tela mostra `Desconectado`.
/// A vista da restauração não pode sobreviver ao gesto e reaparecer como
/// "conectada" com a sessão já encerrada.
#[test]
fn boot_restaurado_e_desconectado_nao_volta_a_conectada() {
    let mut cofre = CofreEmMemoria::disponivel();
    gravar(&mut cofre, &sessao(AGORA + 100)).unwrap();
    let mut sessao = Sessao::nova();
    let mut boot = RestauracaoDoBoot::nova();

    let primeira = boot.vista(&mut sessao, &cofre, AGORA).expect("restaura");
    assert_eq!(primeira.codigo, "conectada");

    sessao.desconectar();
    let depois = boot
        .vista(&mut sessao, &cofre, AGORA + 1)
        .expect("sem erro");
    assert_eq!(depois.estado, super::nuvem::Estado::Desconectado);
    assert_eq!(depois, sessao.vista());
}

/// Vista guardada (`Expirada`) vale só enquanto a sessão não tem estado
/// próprio: um login cancelado depois dela mostra `Cancelada`.
#[test]
fn boot_expirado_cede_ao_estado_proprio_da_sessao() {
    let mut cofre = CofreEmMemoria::disponivel();
    gravar(&mut cofre, &sessao(AGORA)).unwrap();
    let mut sessao = Sessao::nova();
    let mut boot = RestauracaoDoBoot::nova();

    let primeira = boot
        .vista(&mut sessao, &cofre, AGORA + 10)
        .expect("vencida");
    assert_eq!(primeira.estado, super::nuvem::Estado::Expirada);

    sessao
        .iniciar(
            "https://garra.cloud",
            "st-sessao-1",
            "desafio-de-prova",
            AGORA + 10,
        )
        .expect("login comeca");
    sessao.cancelar();
    let depois = boot
        .vista(&mut sessao, &cofre, AGORA + 11)
        .expect("sem erro");
    assert_eq!(depois.estado, super::nuvem::Estado::Cancelada);
}
