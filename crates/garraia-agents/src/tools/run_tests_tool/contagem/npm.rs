//! Contagem do `npm test` (#1915).
//!
//! `jest`, `vitest`, `mocha` e `node --test` saem com 0 quando tudo esta em
//! `skip` ou quando o filtro nao casa com nada, igual a uma suite que passou.
//!
//! O `npm test` roda o script que o projeto quiser, entao a contagem so e
//! afirmada quando ela descreve a execucao inteira: um script com um unico
//! comando, que e um desses runners, e um unico resumo dele na saida. Em
//! qualquer outro caso vale o codigo de saida.

/// Quantos testes rodaram, e as contagens que provam isso.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ContagemDoNpm {
    pub(super) executados: u64,
    pub(super) detalhe: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Runner {
    Jest,
    Vitest,
    Mocha,
    Node,
}

impl ContagemDoNpm {
    pub(super) fn da_saida(stdout: &str, stderr: &str) -> Option<Self> {
        let stdout = sem_cor(stdout);
        match runner_do_script(&stdout)? {
            Runner::Jest => jest(&stdout, &sem_cor(stderr)),
            Runner::Vitest => vitest(&stdout),
            Runner::Mocha => mocha(&stdout),
            Runner::Node => node(&stdout),
        }
    }
}

/// Tira as sequencias de cor (`ESC [ ... m`). O `vitest` colore mesmo sem
/// terminal, a menos que ache uma variavel de ambiente de agente que o
/// `run_tests` nao repassa.
fn sem_cor(texto: &str) -> String {
    let mut limpo = String::with_capacity(texto.len());
    let mut resto = texto;
    while let Some((antes, depois)) = resto.split_once("\u{1b}[") {
        limpo.push_str(antes);
        let parametros = depois.trim_start_matches(|c: char| c.is_ascii_digit() || c == ';');
        match parametros.strip_prefix('m') {
            Some(apos) => resto = apos,
            None => {
                limpo.push_str("\u{1b}[");
                resto = depois;
            }
        }
    }
    limpo.push_str(resto);
    limpo
}

/// O runner do script, lido do cabecalho que o `npm` imprime:
///
/// ```text
/// > pacote@1.0.0 test
/// > jest src
/// ```
///
/// `None` com `pretest`, `posttest`, varios pacotes ou script de varias linhas:
/// cada um acrescenta linhas `> `, e outro comando pode ter rodado testes.
fn runner_do_script(stdout: &str) -> Option<Runner> {
    let mut cabecalho = stdout.lines().filter(|l| l.starts_with("> "));
    let evento = cabecalho.next()?;
    let comando = cabecalho.next()?.strip_prefix("> ")?;
    if cabecalho.next().is_some() || evento.split_whitespace().last() != Some("test") {
        return None;
    }
    // Encadeamento, substituicao ou redirecionamento: nao e um comando so.
    if comando.contains(['&', '|', ';', '$', '`', '(', ')', '<', '>']) {
        return None;
    }

    // `CI=1 cross-env NODE_ENV=test npx jest`: pula o que so prepara o ambiente.
    let mut partes = comando
        .split_whitespace()
        .skip_while(|p| p.contains('=') || matches!(*p, "cross-env" | "npx"));
    let mut programa = nome_do_programa(partes.next()?);
    if programa == "node" {
        // `node --test`, ou `node --opcao node_modules/jest/bin/jest.js`.
        let alvo = partes.find(|p| *p == "--test" || !p.starts_with('-'))?;
        if alvo == "--test" {
            return Some(Runner::Node);
        }
        programa = nome_do_programa(alvo);
    }
    match programa {
        "jest" => Some(Runner::Jest),
        "vitest" => Some(Runner::Vitest),
        "mocha" => Some(Runner::Mocha),
        _ => None,
    }
}

/// `./node_modules/.bin/jest` e `node_modules/jest/bin/jest.js` sao `jest`.
fn nome_do_programa(caminho: &str) -> &str {
    let nome = caminho.rsplit('/').next().unwrap_or(caminho);
    nome.strip_suffix(".mjs")
        .or_else(|| nome.strip_suffix(".js"))
        .unwrap_or(nome)
}

/// O unico item, ou `None` se ha zero ou mais de um: um teste pode imprimir uma
/// linha igual a do resumo.
fn unico<T>(mut itens: impl Iterator<Item = T>) -> Option<T> {
    let item = itens.next()?;
    itens.next().is_none().then_some(item)
}

fn sem_arquivo_de_teste(texto: &str, linha: &str) -> Option<ContagemDoNpm> {
    texto.lines().any(|l| l == linha).then(|| ContagemDoNpm {
        executados: 0,
        detalhe: "no test files found".to_string(),
    })
}

/// Soma os itens `N rotulo`. `None` com rotulo desconhecido: pode ser teste que
/// rodou.
fn somar<'a>(itens: impl Iterator<Item = &'a str>) -> Option<u64> {
    let mut executados = 0u64;
    for item in itens {
        let (n, rotulo) = item.trim().split_once(' ')?;
        let n = n.parse::<u64>().ok()?;
        match rotulo {
            "passed" | "failed" => executados = executados.saturating_add(n),
            "skipped" | "todo" | "total" => {}
            _ => return None,
        }
    }
    Some(executados)
}

/// `Tests:       1 skipped, 1 todo, 1 passed, 3 total`, no stderr.
fn jest(stdout: &str, stderr: &str) -> Option<ContagemDoNpm> {
    let mut resumos = stdout
        .lines()
        .chain(stderr.lines())
        .filter_map(|l| l.strip_prefix("Tests:"))
        .peekable();
    if resumos.peek().is_none() {
        return sem_arquivo_de_teste(stdout, "No tests found, exiting with code 0");
    }
    let detalhe = unico(resumos)?.trim();
    Some(ContagemDoNpm {
        executados: somar(detalhe.split(','))?,
        detalhe: detalhe.to_string(),
    })
}

/// `      Tests  1 passed | 1 skipped | 1 todo (3)`.
fn vitest(stdout: &str) -> Option<ContagemDoNpm> {
    let mut resumos = stdout
        .lines()
        .filter_map(|l| l.trim_start().strip_prefix("Tests  "))
        .peekable();
    if resumos.peek().is_none() {
        return sem_arquivo_de_teste(stdout, "No test files found, exiting with code 0");
    }
    let (itens, total) = unico(resumos)?.trim().rsplit_once(" (")?;
    total.strip_suffix(')')?.parse::<u64>().ok()?;
    Some(ContagemDoNpm {
        executados: somar(itens.split('|'))?,
        detalhe: itens.replace(" | ", ", "),
    })
}

/// `  0 passing (1ms)`, seguida de `  2 pending` e `  1 failing` quando ha.
fn mocha(stdout: &str) -> Option<ContagemDoNpm> {
    let passou = |l: &str| -> Option<u64> {
        let (n, duracao) = l.trim_start().split_once(" passing (")?;
        duracao.strip_suffix(')')?;
        n.parse().ok()
    };
    let (indice, passing) = unico(
        stdout
            .lines()
            .enumerate()
            .filter_map(|(i, l)| passou(l).map(|n| (i, n))),
    )?;
    let mut executados = passing;
    let mut detalhe = format!("{passing} passing");
    for linha in stdout.lines().skip(indice + 1) {
        let Some((n, rotulo)) = linha.trim().split_once(' ') else {
            break;
        };
        let Ok(n) = n.parse::<u64>() else { break };
        match rotulo {
            "failing" => executados = executados.saturating_add(n),
            "pending" => {}
            _ => return None,
        }
        detalhe.push_str(&format!(", {n} {rotulo}"));
    }
    Some(ContagemDoNpm {
        executados,
        detalhe,
    })
}

/// `# pass 0` (TAP) ou `ℹ pass 0` (spec), uma linha por contagem.
///
/// So o zero e afirmado. O `node --test` conta como `pass` o ARQUIVO em que
/// nenhum teste casou com o filtro, e o corpo de um teste `todo` roda.
fn node(stdout: &str) -> Option<ContagemDoNpm> {
    let ler = |rotulo: &str| {
        unico(stdout.lines().filter_map(|l| {
            let (nome, n) = l
                .strip_prefix("# ")
                .or_else(|| l.strip_prefix("ℹ "))?
                .split_once(' ')?;
            (nome == rotulo).then(|| n.parse::<u64>().ok()).flatten()
        }))
    };
    for rotulo in ["pass", "fail", "cancelled", "todo"] {
        if ler(rotulo)? != 0 {
            return None;
        }
    }
    Some(ContagemDoNpm {
        executados: 0,
        detalhe: format!("{} skipped", ler("skipped")?),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A saida do `npm test` com o script e o que o runner imprimiu.
    fn npm(script: &str, saida: &str) -> String {
        format!("\n> js@1.0.0 test\n> {script}\n\n{saida}")
    }

    fn ler(script: &str, stdout: &str, stderr: &str) -> Option<(u64, String)> {
        ContagemDoNpm::da_saida(&npm(script, stdout), stderr).map(|c| (c.executados, c.detalhe))
    }

    fn contagem(executados: u64, detalhe: &str) -> Option<(u64, String)> {
        Some((executados, detalhe.to_string()))
    }

    // As saidas abaixo sao reais: jest 30, vitest 5.1.2, mocha 12 e node 22.24,
    // rodados pelo npm 10.9.

    #[test]
    fn jest_le_o_resumo_do_stderr() {
        let pulada = "Test Suites: 1 skipped, 0 of 1 total\nTests:       2 skipped, 2 total\n\
                      Snapshots:   0 total\n";
        assert_eq!(ler("jest", "", pulada), contagem(0, "2 skipped, 2 total"));
        let mista = "Tests:       1 skipped, 1 todo, 1 passed, 3 total\n";
        assert_eq!(
            ler("jest", "", mista),
            contagem(1, "1 skipped, 1 todo, 1 passed, 3 total")
        );
        let falha = "Tests:       1 failed, 1 skipped, 2 total\n";
        assert_eq!(
            ler("jest", "", falha),
            contagem(1, "1 failed, 1 skipped, 2 total")
        );
        assert_eq!(
            ler("jest", "No tests found, exiting with code 0\n", ""),
            contagem(0, "no test files found")
        );
    }

    #[test]
    fn vitest_le_a_linha_de_testes_e_nao_a_de_arquivos() {
        let pulada = " Test Files  1 skipped (1)\n      Tests  2 skipped (2)\n";
        assert_eq!(ler("vitest run", pulada, ""), contagem(0, "2 skipped"));
        // Como chega ao `run_tests`: o `vitest` colore mesmo sem terminal.
        let colorida = "\u{1b}[2m Test Files \u{1b}[22m \u{1b}[33m1 skipped\u{1b}[39m\u{1b}[90m (1)\u{1b}[39m\n\
                        \u{1b}[2m      Tests \u{1b}[22m \u{1b}[33m2 skipped\u{1b}[39m\u{1b}[90m (2)\u{1b}[39m\n";
        assert_eq!(ler("vitest run", colorida, ""), contagem(0, "2 skipped"));
        let mista = " Test Files  1 passed (1)\n      Tests  1 passed | 1 skipped | 1 todo (3)\n";
        assert_eq!(
            ler("vitest run", mista, ""),
            contagem(1, "1 passed, 1 skipped, 1 todo")
        );
        assert_eq!(
            ler(
                "vitest run",
                "\nNo test files found, exiting with code 0\n",
                ""
            ),
            contagem(0, "no test files found")
        );
    }

    #[test]
    fn mocha_soma_passing_e_failing() {
        let pulada = "  - a\n  - b\n\n  0 passing (1ms)\n  2 pending\n\n";
        assert_eq!(
            ler("mocha", pulada, ""),
            contagem(0, "0 passing, 2 pending")
        );
        // Filtro que nao casa com nada.
        let vazia = "\n  0 passing (0ms)\n\n";
        assert_eq!(ler("mocha -g zzz", vazia, ""), contagem(0, "0 passing"));
        let falha = "  0 passing (1ms)\n  1 pending\n  1 failing\n\n  1) a:\n     Error: x\n";
        assert_eq!(
            ler("mocha", falha, ""),
            contagem(1, "0 passing, 1 pending, 1 failing")
        );
    }

    #[test]
    fn node_so_afirma_o_zero() {
        let resumo = |marca: &str, pass: u8, todo: u8| {
            format!(
                "{marca} tests 2\n{marca} suites 0\n{marca} pass {pass}\n{marca} fail 0\n\
                 {marca} cancelled 0\n{marca} skipped 2\n{marca} todo {todo}\n\
                 {marca} duration_ms 41.8\n"
            )
        };
        for marca in ["#", "ℹ"] {
            assert_eq!(
                ler("node --test", &resumo(marca, 0, 0), ""),
                contagem(0, "2 skipped")
            );
        }
        // O arquivo sem teste que case com o filtro sai como `pass 1`.
        assert_eq!(ler("node --test", &resumo("#", 1, 0), ""), None);
        // O corpo de um `todo` roda.
        assert_eq!(ler("node --test", &resumo("#", 0, 1), ""), None);
    }

    /// O script pode chegar ao runner por caminhos que nao mudam o que roda.
    #[test]
    fn reconhece_o_runner_do_script() {
        for (script, runner) in [
            ("jest --coverage src/a", Runner::Jest),
            ("cross-env NODE_ENV=test jest", Runner::Jest),
            ("CI=1 npx vitest run", Runner::Vitest),
            ("./node_modules/.bin/mocha", Runner::Mocha),
            (
                "node --experimental-vm-modules node_modules/jest/bin/jest.js",
                Runner::Jest,
            ),
            ("node --test --test-reporter=spec", Runner::Node),
        ] {
            assert_eq!(runner_do_script(&npm(script, "")), Some(runner), "{script}");
        }
        // `package.json` sem nome nem versao.
        assert_eq!(
            runner_do_script("\n> test\n> mocha\n\n"),
            Some(Runner::Mocha)
        );
    }

    /// Outro comando pode ter rodado testes que o resumo nao conta: sem
    /// afirmacao, o codigo de saida continua mandando.
    #[test]
    fn nao_afirma_nada_quando_o_resumo_pode_nao_ser_a_execucao_inteira() {
        let pulada = "  0 passing (1ms)\n  2 pending\n";
        for script in [
            "node checa.js && mocha",
            "mocha; node checa.js",
            "mocha | tee log",
            "node checa.js",
            "npm run unit",
            "bash -c mocha",
            "nyc mocha",
        ] {
            assert_eq!(ler(script, pulada, ""), None, "{script}");
        }
        let com = |antes: &str, depois: &str| {
            let saida = format!("{antes}{}{depois}", npm("mocha", pulada));
            ContagemDoNpm::da_saida(&saida, "")
        };
        assert!(com("", "").is_some());
        assert_eq!(com("\n> js@1.0.0 pretest\n> node a.js\n", ""), None);
        assert_eq!(com("", "\n> js@1.0.0 posttest\n> node a.js\n"), None);
        // `npm --silent`: sem cabecalho nao se sabe o que rodou.
        assert_eq!(ContagemDoNpm::da_saida(pulada, ""), None);
    }

    #[test]
    fn sem_cor_tira_so_a_cor() {
        assert_eq!(
            sem_cor("a\u{1b}[1;32mb\u{1b}[mc\u{1b}[2Kd\u{1b}["),
            "abc\u{1b}[2Kd\u{1b}["
        );
    }

    /// Um teste que imprime a linha do resumo nao decide o resultado.
    #[test]
    fn resumo_repetido_ou_ilegivel_nao_vira_contagem() {
        let pulada = "Tests:       2 skipped, 2 total\n";
        assert_eq!(
            ler("jest", pulada, "Tests:       1 passed, 1 total\n"),
            None
        );
        assert_eq!(ler("jest", "", "Tests:       1 estranho, 1 total\n"), None);
        assert_eq!(ler("jest", "", ""), None);
        let dobrada = "  0 passing (1ms)\n\n  3 passing (2ms)\n";
        assert_eq!(ler("mocha", dobrada, ""), None);
    }
}
