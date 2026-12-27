//! Quantos testes a suite executou de verdade, lido da saida do runner (#1915).

use super::TestFramework;

mod npm;
use npm::ContagemDoNpm;

/// Totais das linhas `test result:` do harness padrao do cargo, somados entre
/// os binarios de teste.
///
/// #1915: `cargo test <filtro>` sai com 0 mesmo quando nada casa ou quando o
/// teste casado e `#[ignore]`. O codigo de saida sozinho nao distingue "teste
/// encontrado" de "teste executado".
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct ContagemDoCargo {
    passed: u64,
    failed: u64,
    ignored: u64,
    measured: u64,
    filtered_out: u64,
}

impl ContagemDoCargo {
    /// `None` sem nenhuma linha de resultado (`harness = false`, erro de
    /// compilacao): nao ha contagem a afirmar.
    fn da_saida(stdout: &str) -> Option<Self> {
        let mut total = None;
        for linha in stdout.lines() {
            let Some(resto) = linha.trim().strip_prefix("test result: ") else {
                continue;
            };
            let total = total.get_or_insert_with(Self::default);
            for parte in resto.split([';', '.']) {
                let Some((n, rotulo)) = parte.trim().split_once(' ') else {
                    continue;
                };
                let Ok(n) = n.parse::<u64>() else { continue };
                let campo = match rotulo {
                    "passed" => &mut total.passed,
                    "failed" => &mut total.failed,
                    "ignored" => &mut total.ignored,
                    "measured" => &mut total.measured,
                    "filtered out" => &mut total.filtered_out,
                    _ => continue,
                };
                *campo = campo.saturating_add(n);
            }
        }
        total
    }

    fn executados(&self) -> u64 {
        self.passed
            .saturating_add(self.failed)
            .saturating_add(self.measured)
    }

    /// O cargo anuncia cada alvo no stderr (`Running ...`, `Doc-tests ...`).
    /// Alvo sem `test result:` tem runner proprio (`harness = false`): ele
    /// pode ter rodado testes que a contagem nao ve.
    fn cobre_todos_os_alvos(stdout: &str, stderr: &str) -> bool {
        let com_prefixo = |texto: &str, prefixos: &[&str]| {
            texto
                .lines()
                .filter(|l| prefixos.iter().any(|p| l.trim().starts_with(p)))
                .count()
        };
        com_prefixo(stderr, &["Running ", "Doc-tests "]) <= com_prefixo(stdout, &["test result: "])
    }

    fn linha(&self) -> String {
        format!(
            "Tests executed: {} ({} passed, {} failed, {} measured); {} ignored, {} filtered out",
            self.executados(),
            self.passed,
            self.failed,
            self.measured,
            self.ignored,
            self.filtered_out
        )
    }
}

/// Contagem da ultima linha do `pytest`, ex.: `== 1 passed, 2 skipped in 0.02s ==`.
///
/// #1915: uma suite toda pulada sai com 0, igual a uma que passou. (Sem nenhum
/// teste coletado o `pytest` ja sai com 5.)
#[derive(Debug, Clone, PartialEq, Eq)]
struct ContagemDoPytest {
    executados: u64,
    /// Rotulo que esta contagem nao conhece (subtestes, plugins): pode ser
    /// teste que rodou, entao zero nao e afirmado.
    desconhecido: bool,
    /// As contagens como o `pytest` as escreveu.
    detalhe: String,
}

impl ContagemDoPytest {
    /// `None` sem a linha final (saida colorida, plugin que troca o relatorio).
    fn da_saida(stdout: &str) -> Option<Self> {
        stdout.lines().rev().find_map(Self::da_linha)
    }

    fn da_linha(linha: &str) -> Option<Self> {
        let (detalhe, duracao) = linha.trim().trim_matches('=').trim().rsplit_once(" in ")?;
        // `0.02s` ou, acima de um minuto, `75.10s (0:01:15)`.
        let segundos = duracao.split(' ').next()?.strip_suffix('s')?;
        segundos.parse::<f64>().ok()?;

        let mut contagem = Self {
            executados: 0,
            desconhecido: false,
            detalhe: detalhe.to_string(),
        };
        let mut achou = false;
        for parte in detalhe.split(", ") {
            let (n, rotulo) = parte.split_once(' ')?;
            let n = n.parse::<u64>().ok()?;
            match rotulo {
                "passed" | "failed" | "xfailed" | "xpassed" => {
                    contagem.executados = contagem.executados.saturating_add(n);
                    achou = true;
                }
                // `error` e falha na coleta ou no setup: o corpo nao rodou. O
                // codigo de saida ja e de erro.
                "skipped" | "deselected" | "error" | "errors" => achou = true,
                "warning" | "warnings" => {}
                _ => contagem.desconhecido = true,
            }
        }
        achou.then_some(contagem)
    }
}

/// Contagem da linha final do `flutter test`, ex.:
/// `00:00 +1 ~2 -1: Some tests failed.`
///
/// #1915: uma suite toda pulada sai com 0, igual a uma que passou. (Sem nenhum
/// teste declarado o `flutter` ja sai com 79.)
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct ContagemDoFlutter {
    passed: u64,
    skipped: u64,
    failed: u64,
    /// O proprio runner fechou com "All tests skipped.".
    tudo_pulado: bool,
}

impl ContagemDoFlutter {
    /// `None` sem a linha final (saida colorida, outro reporter).
    fn da_saida(stdout: &str) -> Option<Self> {
        stdout.lines().rev().find_map(Self::da_linha)
    }

    /// So a linha de fechamento conta: as de progresso tem o mesmo prefixo,
    /// com o nome do teste no lugar da mensagem, e o numero ainda sobe.
    fn da_linha(linha: &str) -> Option<Self> {
        let (prefixo, mensagem) = linha.trim().split_once(": ")?;
        let tudo_pulado = match mensagem {
            "All tests skipped." => true,
            "All tests passed!" | "Some tests failed." => false,
            _ => return None,
        };
        let mut partes = prefixo.split(' ');
        let (minutos, segundos) = partes.next()?.split_once(':')?;
        minutos.parse::<u64>().ok()?;
        segundos.parse::<u64>().ok()?;

        let mut contagem = Self {
            tudo_pulado,
            passed: partes.next()?.strip_prefix('+')?.parse().ok()?,
            ..Self::default()
        };
        for parte in partes {
            if let Some(n) = parte.strip_prefix('~') {
                contagem.skipped = n.parse().ok()?;
            } else {
                contagem.failed = parte.strip_prefix('-')?.parse().ok()?;
            }
        }
        Some(contagem)
    }

    fn executados(&self) -> u64 {
        self.passed.saturating_add(self.failed)
    }

    fn linha(&self) -> String {
        format!(
            "Tests executed: {} ({} passed, {} failed, {} skipped)",
            self.executados(),
            self.passed,
            self.failed,
            self.skipped
        )
    }
}

/// O que a saida da suite prova sobre testes executados (#1915).
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Execucao {
    /// A linha `Tests executed: ...`, quando o runner da a contagem.
    pub(super) linha: Option<String>,
    /// Ha contagem, e ela diz que nenhum teste rodou.
    pub(super) nenhum: bool,
}

impl Execucao {
    pub(super) fn da_saida(framework: TestFramework, stdout: &str, stderr: &str) -> Self {
        match framework {
            // `Unknown` tambem roda `cargo test`.
            TestFramework::Cargo | TestFramework::Unknown => ContagemDoCargo::da_saida(stdout)
                .map(|c| Self {
                    linha: Some(c.linha()),
                    nenhum: c.executados() == 0
                        && ContagemDoCargo::cobre_todos_os_alvos(stdout, stderr),
                })
                .unwrap_or_default(),
            TestFramework::Pytest => ContagemDoPytest::da_saida(stdout)
                .filter(|c| c.executados > 0 || !c.desconhecido)
                .map(|c| Self {
                    linha: Some(format!("Tests executed: {} ({})", c.executados, c.detalhe)),
                    nenhum: c.executados == 0,
                })
                .unwrap_or_default(),
            TestFramework::Flutter => ContagemDoFlutter::da_saida(stdout)
                .map(|c| Self {
                    linha: Some(c.linha()),
                    nenhum: c.tudo_pulado && c.executados() == 0,
                })
                .unwrap_or_default(),
            TestFramework::Npm => ContagemDoNpm::da_saida(stdout, stderr)
                .map(|c| Self {
                    linha: Some(format!("Tests executed: {} ({})", c.executados, c.detalhe)),
                    nenhum: c.executados == 0,
                })
                .unwrap_or_default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contagem_soma_os_binarios_e_ignora_o_resto() {
        let saida = "\
running 2 tests\n\
test result: ok. 2 passed; 0 failed; 1 ignored; 0 measured; 4 filtered out; finished in 0.10s\n\
o teste imprimiu test result: ok. 90 passed; 0 failed\n\
test result: FAILED. 3 passed; 1 failed; 0 ignored; 1 measured; 0 filtered out; finished in 2.00s\n";
        assert_eq!(
            ContagemDoCargo::da_saida(saida),
            Some(ContagemDoCargo {
                passed: 5,
                failed: 1,
                ignored: 1,
                measured: 1,
                filtered_out: 4,
            })
        );
        // Runner proprio (`harness = false`) nao imprime a linha: nao ha o que
        // afirmar, e zero seria invencao.
        assert_eq!(ContagemDoCargo::da_saida("tudo certo\n"), None);
    }

    /// Linhas finais reais do `pytest -v`.
    #[test]
    fn pytest_todo_pulado_nao_conta_como_executado() {
        let ler = |s: &str| Execucao::da_saida(TestFramework::Pytest, s, "");

        let pulada = ler("test_a.py::test_s SKIPPED [100%]\n\n===== 1 skipped in 0.01s =====\n");
        assert!(pulada.nenhum, "{pulada:?}");
        assert_eq!(
            pulada.linha.as_deref(),
            Some("Tests executed: 0 (1 skipped)")
        );
        assert!(ler("== 2 skipped, 3 deselected, 1 warning in 75.10s (0:01:15) ==").nenhum);

        let mista = ler("== 1 passed, 2 skipped, 1 xfailed in 0.03s ==\n");
        assert!(!mista.nenhum, "{mista:?}");
        assert_eq!(
            mista.linha.as_deref(),
            Some("Tests executed: 2 (1 passed, 2 skipped, 1 xfailed)")
        );
        // Erro de coleta: nenhum corpo de teste rodou.
        assert_eq!(
            ler("== 1 error in 0.05s ==").linha.as_deref(),
            Some("Tests executed: 0 (1 error)")
        );
        // Sem a moldura de `=` (`-q` no `addopts` do projeto).
        assert!(ler("1 skipped in 0.01s\n").nenhum);
    }

    /// Onde a contagem nao e certa, o codigo de saida continua mandando.
    #[test]
    fn pytest_nao_afirma_zero_sem_contagem_certa() {
        let ler = |s: &str| Execucao::da_saida(TestFramework::Pytest, s, "");
        // No primeiro, um subteste passou e o teste que o contem foi pulado.
        for sem_contagem in [
            "== 1 skipped, 1 subtests passed in 0.02s ==",
            "",
            "== 4 tests collected in 0.01s ==",
            "== no tests ran in 0.00s ==",
            "arquivo salvo in 3s",
            "\u{1b}[33m== 1 skipped in 0.01s ==\u{1b}[0m",
        ] {
            assert_eq!(ler(sem_contagem), Execucao::default(), "{sem_contagem:?}");
        }
        // A linha do pytest nao vale para outro runner.
        let npm = Execucao::da_saida(TestFramework::Npm, "== 1 skipped in 0.01s ==", "");
        assert_eq!(npm, Execucao::default());
    }

    /// Saidas reais do `flutter test` 3.50.4, com o caminho encurtado.
    #[test]
    fn flutter_todo_pulado_nao_conta_como_executado() {
        let ler = |s: &str| Execucao::da_saida(TestFramework::Flutter, s, "");

        let pulada = ler("00:00 +0: loading /p/a_test.dart\n00:00 +0: p\n\
             00:00 +0 ~1: q\n  Skip: motivo\n00:00 +0 ~2: All tests skipped.\n");
        assert!(pulada.nenhum, "{pulada:?}");
        assert_eq!(
            pulada.linha.as_deref(),
            Some("Tests executed: 0 (0 passed, 0 failed, 2 skipped)")
        );

        let mista = ler("00:00 +0: p\n00:00 +0 ~1: ok\n00:00 +1 ~1: All tests passed!\n");
        assert!(!mista.nenhum, "{mista:?}");
        assert_eq!(
            mista.linha.as_deref(),
            Some("Tests executed: 1 (1 passed, 0 failed, 1 skipped)")
        );

        // Depois da linha final o `flutter` ainda lista os testes que falharam.
        let falha = ler("00:00 +0 -1: p\n00:00 +0 ~1 -1: Some tests failed.\n\n\
             Failing tests:\n  /p/a_test.dart: f\n");
        assert!(!falha.nenhum, "{falha:?}");
        assert_eq!(
            falha.linha.as_deref(),
            Some("Tests executed: 1 (0 passed, 1 failed, 1 skipped)")
        );
    }

    #[test]
    fn flutter_nao_afirma_zero_sem_a_linha_final() {
        let ler = |s: &str| Execucao::da_saida(TestFramework::Flutter, s, "");
        for sem_contagem in [
            "",
            "00:00 +0 ~1: q\n",
            "All tests skipped.\n",
            "aviso: All tests skipped.\n",
            "No tests ran.\n",
            "00:00 \u{1b}[32m+0\u{1b}[0m \u{1b}[33m~1\u{1b}[0m: All tests skipped.\n",
        ] {
            assert_eq!(ler(sem_contagem), Execucao::default(), "{sem_contagem:?}");
        }
        // Teste com o nome da mensagem: vale a linha final, que vem depois.
        let nome = ler("00:00 +0: All tests skipped.\n00:00 +1: All tests passed!\n");
        assert!(!nome.nenhum, "{nome:?}");
    }
}
