//! Testes do cofre de credenciais do Setup (#2087, S04).
//!
//! A regra central e a troca que nunca perde a credencial valida: um valor
//! novo so substitui o antigo depois de ser validado e relido do cofre. Os
//! testes usam um cofre em memoria com injecao de falha apenas para exercitar
//! o contrato; o adaptador real de cada SO e fatia separada.

use std::cell::Cell;
use std::collections::BTreeMap;

use crate::credenciais::*;
use crate::setup::ModoInicio;

struct Memoria {
    mapa: BTreeMap<String, String>,
    estado: EstadoCofre,
    falha_gravar: Option<ErroCofre>,
    corrompe_leitura: bool,
    corrompe_apos_gravar: bool,
    /// A primeira leitura depois de uma gravacao bem-sucedida falha (cofre
    /// que tranca sozinho entre a escrita e a releitura).
    tranca_leitura_apos_gravar: bool,
    leitura_trancada: Cell<bool>,
    /// Quantas mutacoes (gravar/apagar) ainda sao aceitas; `None` = sem teto.
    mutacoes_restantes: Option<u32>,
}

impl Memoria {
    fn novo() -> Self {
        Self {
            mapa: BTreeMap::new(),
            estado: EstadoCofre::Disponivel,
            falha_gravar: None,
            corrompe_leitura: false,
            corrompe_apos_gravar: false,
            tranca_leitura_apos_gravar: false,
            leitura_trancada: Cell::new(false),
            mutacoes_restantes: None,
        }
    }

    fn com(&mut self, alvo: &Alvo, valor: &str) -> &mut Self {
        self.mapa.insert(alvo.chave(), valor.to_string());
        self
    }
}

impl Cofre for Memoria {
    fn estado(&self) -> EstadoCofre {
        self.estado
    }

    fn ler(&self, alvo: &Alvo) -> Result<Option<Segredo>, ErroCofre> {
        if self.estado != EstadoCofre::Disponivel {
            return Err(self.erro_de_estado());
        }
        if self.leitura_trancada.replace(false) {
            return Err(ErroCofre::Indisponivel {
                estado: EstadoCofre::Bloqueado,
            });
        }
        match self.mapa.get(&alvo.chave()) {
            Some(v) if self.corrompe_leitura => Ok(Some(Segredo::novo(format!("{v}-lixo")))),
            Some(v) => Ok(Some(Segredo::novo(v.clone()))),
            None => Ok(None),
        }
    }

    fn gravar(&mut self, alvo: &Alvo, segredo: Segredo) -> Result<(), ErroCofre> {
        if let Some(e) = self.falha_gravar.clone() {
            return Err(e);
        }
        if self.estado != EstadoCofre::Disponivel {
            return Err(self.erro_de_estado());
        }
        self.consome_mutacao()?;
        self.mapa.insert(alvo.chave(), segredo.expor().to_string());
        if self.corrompe_apos_gravar {
            self.corrompe_leitura = true;
        }
        if std::mem::take(&mut self.tranca_leitura_apos_gravar) {
            // Uma vez so: a regravacao da reversao nao tranca de novo.
            self.leitura_trancada.set(true);
        }
        Ok(())
    }

    fn apagar(&mut self, alvo: &Alvo) -> Result<(), ErroCofre> {
        if self.estado != EstadoCofre::Disponivel {
            return Err(self.erro_de_estado());
        }
        self.consome_mutacao()?;
        self.mapa.remove(&alvo.chave());
        Ok(())
    }
}

impl Memoria {
    fn consome_mutacao(&mut self) -> Result<(), ErroCofre> {
        match self.mutacoes_restantes.as_mut() {
            Some(0) => Err(ErroCofre::Recusado),
            Some(n) => {
                *n -= 1;
                Ok(())
            }
            None => Ok(()),
        }
    }

    fn erro_de_estado(&self) -> ErroCofre {
        ErroCofre::Indisponivel {
            estado: self.estado,
        }
    }
}

fn alvo(conta: &str) -> Alvo {
    Alvo::new(conta, CampoCredencial::ProvedorApi)
}

#[test]
fn valor_invalido_nao_toca_o_cofre() {
    let mut cofre = Memoria::novo();
    cofre.com(&alvo("a"), "chave-antiga");

    let r = substituir(&mut cofre, &alvo("a"), "nova-invalida", |v| {
        if v.contains("invalida") {
            Err("formato recusado")
        } else {
            Ok(())
        }
    });

    assert!(matches!(r, Err(FalhaTroca::Recusada(_))));
    let atual = cofre.ler(&alvo("a")).unwrap().unwrap();
    assert_eq!(atual.expor(), "chave-antiga");
}

#[test]
fn valor_valido_substitui_apos_reler() {
    let mut cofre = Memoria::novo();
    cofre.com(&alvo("a"), "chave-antiga");
    let r = substituir(&mut cofre, &alvo("a"), "chave-nova", |_| Ok(())).unwrap();
    assert!(r.preservou_anterior);
    assert_eq!(
        cofre.ler(&alvo("a")).unwrap().unwrap().expor(),
        "chave-nova"
    );
}

#[test]
fn falha_ao_gravar_preserva_a_anterior() {
    let mut cofre = Memoria::novo();
    cofre.com(&alvo("a"), "chave-antiga");
    cofre.falha_gravar = Some(ErroCofre::Indisponivel {
        estado: EstadoCofre::Bloqueado,
    });

    let r = substituir(&mut cofre, &alvo("a"), "chave-nova", |_| Ok(()));
    assert!(matches!(r, Err(FalhaTroca::Cofre(_))));
    cofre.falha_gravar = None;
    assert_eq!(
        cofre.ler(&alvo("a")).unwrap().unwrap().expor(),
        "chave-antiga"
    );
}

#[test]
fn leitura_divergente_restaura_a_anterior() {
    let mut cofre = Memoria::novo();
    cofre.com(&alvo("a"), "chave-antiga");
    cofre.corrompe_apos_gravar = true;

    let r = substituir(&mut cofre, &alvo("a"), "chave-nova", |_| Ok(()));
    assert!(matches!(r, Err(FalhaTroca::Verificacao)));
    cofre.corrompe_leitura = false;
    // A troca foi revertida: a credencial antiga continua valida.
    assert_eq!(
        cofre.ler(&alvo("a")).unwrap().unwrap().expor(),
        "chave-antiga"
    );
}

#[test]
fn primeiro_provisionamento_falho_nao_deixa_resto() {
    let mut cofre = Memoria::novo();
    cofre.corrompe_apos_gravar = true;
    let r = substituir(&mut cofre, &alvo("nova"), "chave", |_| Ok(()));
    assert!(matches!(r, Err(FalhaTroca::Verificacao)));
    cofre.corrompe_leitura = false;
    assert!(cofre.ler(&alvo("nova")).unwrap().is_none());
}

#[test]
fn releitura_que_falha_restaura_a_anterior() {
    // O cofre aceitou a escrita e trancou antes da releitura: o valor novo
    // esta la sem confirmacao. Devolver "cofre indisponivel" e parar deixaria
    // a credencial antiga perdida com a UI dizendo que nada mudou.
    let mut cofre = Memoria::novo();
    cofre.com(&alvo("a"), "chave-antiga");
    cofre.tranca_leitura_apos_gravar = true;

    let r = substituir(&mut cofre, &alvo("a"), "chave-nova", |_| Ok(()));
    assert_eq!(r, Err(FalhaTroca::Verificacao));
    assert_eq!(
        cofre.ler(&alvo("a")).unwrap().unwrap().expor(),
        "chave-antiga"
    );
}

#[test]
fn releitura_que_falha_no_primeiro_provisionamento_nao_deixa_resto() {
    let mut cofre = Memoria::novo();
    cofre.tranca_leitura_apos_gravar = true;

    let r = substituir(&mut cofre, &alvo("nova"), "chave", |_| Ok(()));
    assert_eq!(r, Err(FalhaTroca::Verificacao));
    assert!(cofre.ler(&alvo("nova")).unwrap().is_none());
}

#[test]
fn reversao_que_falha_e_estado_incerto_e_nao_troca_revertida() {
    // A escrita passa, a releitura diverge e a regravacao da anterior e
    // recusada: o cofre ficou com um valor nao confirmado. Isso nao pode sair
    // como `Verificacao` ("troca revertida") nem como `Cofre` ("o anterior
    // continua valido").
    let mut cofre = Memoria::novo();
    cofre.com(&alvo("a"), "chave-antiga");
    cofre.corrompe_apos_gravar = true;
    cofre.mutacoes_restantes = Some(1);

    let r = substituir(&mut cofre, &alvo("a"), "chave-nova", |_| Ok(()));
    assert_eq!(r, Err(FalhaTroca::EstadoIncerto));
}

#[test]
fn remocao_do_parcial_que_falha_e_estado_incerto() {
    let mut cofre = Memoria::novo();
    cofre.corrompe_apos_gravar = true;
    cofre.mutacoes_restantes = Some(1);

    let r = substituir(&mut cofre, &alvo("nova"), "chave", |_| Ok(()));
    assert_eq!(r, Err(FalhaTroca::EstadoIncerto));
}

#[test]
fn releitura_e_reversao_falhando_juntas_sao_estado_incerto() {
    let mut cofre = Memoria::novo();
    cofre.com(&alvo("a"), "chave-antiga");
    cofre.tranca_leitura_apos_gravar = true;
    cofre.mutacoes_restantes = Some(1);

    let r = substituir(&mut cofre, &alvo("a"), "chave-nova", |_| Ok(()));
    assert_eq!(r, Err(FalhaTroca::EstadoIncerto));
    let texto = format!("{:?}", r.unwrap_err());
    assert!(!texto.contains("chave-"), "vazou: {texto}");
}

#[test]
fn erro_nunca_carrega_o_segredo() {
    let mut cofre = Memoria::novo();
    cofre.falha_gravar = Some(ErroCofre::Indisponivel {
        estado: EstadoCofre::SemPermissao,
    });
    let r = substituir(&mut cofre, &alvo("a"), "segredo-super-secreto", |_| Ok(())).unwrap_err();
    let texto = format!("{r} {r:?}");
    assert!(!texto.contains("segredo-super-secreto"), "vazou: {texto}");
}

#[test]
fn revogar_remove_so_o_alvo_escolhido() {
    let mut cofre = Memoria::novo();
    cofre.com(&alvo("conta-1"), "s1");
    cofre.com(&alvo("conta-2"), "s2");
    revogar(&mut cofre, &alvo("conta-1")).unwrap();
    assert!(cofre.ler(&alvo("conta-1")).unwrap().is_none());
    assert_eq!(cofre.ler(&alvo("conta-2")).unwrap().unwrap().expor(), "s2");
}

#[test]
fn cofre_bloqueado_nao_cai_para_texto_aberto() {
    let mut cofre = Memoria::novo();
    cofre.estado = EstadoCofre::Bloqueado;
    cofre.com(&alvo("a"), "guardada");
    let r = substituir(&mut cofre, &alvo("a"), "nova", |_| Ok(()));
    assert!(matches!(r, Err(FalhaTroca::Cofre(_))));
    assert_eq!(cofre.estado(), EstadoCofre::Bloqueado);
}

// ---- Fatia 2: estado visivel e acao de recuperacao (#2087) ----

#[test]
fn observar_reporta_estado_sem_expor_segredo() {
    let mut cofre = Memoria::novo();
    cofre.com(&alvo("a"), "chave-configurada");

    let estado = observar(&cofre, &alvo("a"), false).unwrap();
    assert_eq!(estado, EstadoCredencial::Configurado);
    let texto = format!("{estado} {estado:?}");
    assert!(!texto.contains("chave-configurada"), "vazou: {texto}");

    let vazio = observar(&cofre, &alvo("sem-conta"), false).unwrap();
    assert_eq!(vazio, EstadoCredencial::NaoConfigurado);
}

#[test]
fn credencial_expirada_aparece_como_expirada() {
    let mut cofre = Memoria::novo();
    cofre.com(&alvo("a"), "token-velho");
    let estado = observar(&cofre, &alvo("a"), true).unwrap();
    assert_eq!(estado, EstadoCredencial::Expirado);
    assert_eq!(
        acao_para(EstadoCofre::Disponivel, estado),
        AcaoRecuperacao::Reautenticar
    );
}

#[test]
fn cofre_bloqueado_pede_desbloqueio_grafico() {
    let mut cofre = Memoria::novo();
    cofre.estado = EstadoCofre::Bloqueado;
    cofre.com(&alvo("a"), "guardada");

    let estado = observar(&cofre, &alvo("a"), false).unwrap();
    assert_eq!(estado, EstadoCredencial::Bloqueado);
    assert_eq!(
        acao_para(EstadoCofre::Bloqueado, estado),
        AcaoRecuperacao::DesbloquearGrafico
    );
}

#[test]
fn cofre_ausente_oferece_alternativa_criptografada() {
    let mut cofre = Memoria::novo();
    cofre.estado = EstadoCofre::Ausente;

    let estado = observar(&cofre, &alvo("a"), false).unwrap();
    assert_eq!(estado, EstadoCredencial::Ausente);
    // Nunca "nenhuma acao" (isso seria cair para texto aberto em silencio).
    assert_eq!(
        acao_para(EstadoCofre::Ausente, estado),
        AcaoRecuperacao::OferecerAlternativaCriptografada
    );
}

#[test]
fn sem_permissao_pede_correcao_de_permissao() {
    let mut cofre = Memoria::novo();
    cofre.estado = EstadoCofre::SemPermissao;

    let r = observar(&cofre, &alvo("a"), false);
    assert!(matches!(
        r,
        Err(ErroCofre::Indisponivel {
            estado: EstadoCofre::SemPermissao
        })
    ));
    assert_eq!(
        acao_para(EstadoCofre::SemPermissao, EstadoCredencial::Bloqueado),
        AcaoRecuperacao::ReconfigurarPermissoes
    );
}

#[test]
fn cofre_disponivel_com_credencial_nao_pede_nada() {
    let mut cofre = Memoria::novo();
    cofre.com(&alvo("a"), "ok");
    let estado = observar(&cofre, &alvo("a"), false).unwrap();
    assert_eq!(
        acao_para(EstadoCofre::Disponivel, estado),
        AcaoRecuperacao::Nenhuma
    );
    assert_eq!(
        acao_para(EstadoCofre::Disponivel, EstadoCredencial::NaoConfigurado),
        AcaoRecuperacao::Configurar
    );
}

// --- Modo de inicio: servico do sistema x sessao do usuario (#2087, S04-af) ---

#[test]
fn servico_do_sistema_nao_pede_dialogo_grafico_no_cofre_trancado() {
    // Um servico do sistema nao tem a sessao grafica do usuario: o dialogo do
    // chaveiro nao abre. A acao encaminha o cofre da sessao do usuario em vez
    // de oferecer um botao que nunca funciona.
    for credencial in [
        EstadoCredencial::Bloqueado,
        EstadoCredencial::Configurado,
        EstadoCredencial::NaoConfigurado,
        EstadoCredencial::Expirado,
        EstadoCredencial::Ausente,
    ] {
        assert_eq!(
            acao_para_modo(
                EstadoCofre::Bloqueado,
                credencial,
                Some(ModoInicio::ServicoSistema),
            ),
            AcaoRecuperacao::AbrirSessaoDoUsuario,
            "credencial {credencial:?}"
        );
    }
}

#[test]
fn sessao_do_usuario_mantem_o_desbloqueio_grafico() {
    assert_eq!(
        acao_para_modo(
            EstadoCofre::Bloqueado,
            EstadoCredencial::Bloqueado,
            Some(ModoInicio::SessaoUsuario),
        ),
        AcaoRecuperacao::DesbloquearGrafico
    );
}

#[test]
fn modo_desconhecido_mantem_a_acao_do_contrato() {
    // Sem prova de servico do sistema nao se inventa um modo: a acao continua a
    // do contrato, e o desbloqueio que falhar continua falhando fechado (nunca
    // cai para texto aberto).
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
                acao_para_modo(estado, credencial, None),
                acao_para(estado, credencial),
                "estado {estado:?} credencial {credencial:?}"
            );
        }
    }
}

#[test]
fn modo_de_inicio_nao_muda_acao_com_o_cofre_utilizavel() {
    // O modo so decide o caminho do desbloqueio: cofre disponivel, ausente ou
    // sem permissao respondem o mesmo nos dois modos.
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
                    acao_para_modo(estado, credencial, Some(modo)),
                    acao_para(estado, credencial),
                    "estado {estado:?} credencial {credencial:?} modo {modo:?}"
                );
            }
        }
    }
}
