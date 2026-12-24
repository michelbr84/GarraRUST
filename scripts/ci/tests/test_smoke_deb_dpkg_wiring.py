"""Ligacao do `.deb` grafico ao `dpkg` real no CI (#2094, S11).

O job `smoke-linux` do `desktop.yml` so EXTRAI o `.deb` com `dpkg-deb -x`.
Isso prova o layout (sidecar, Node privado, avisos de terceiros), nao prova o
que o criterio de aceite pede: que o gerenciador da distro resolva o `Depends`,
que os arquivos passem a pertencer ao pacote, que o `.deb` grafico substitua o
`.deb` da CLI ja publicado sem deixar dois donos para `/usr/bin/garraia` e que a
remocao preserve o dado do usuario. O lado RPM ja tem essa prova (`smoke-rpm-dnf`
+ `scripts/ci/smoke-rpm-dnf.sh`, #2364); o lado Debian ficou so na extracao.

Estes testes leem o workflow e o script chamado por ele e reprovam quando:

- o job `smoke-deb-dpkg` desaparece de `desktop.yml` ou deixa de chamar o
  script versionado;
- o job deixa de baixar o `.deb` da CLI publicado e conferir o SHA-256 (sem
  isso, "troca de pacote" viraria instalacao limpa outra vez);
- o job deixa de rodar dentro de um conteiner Debian/Ubuntu descartavel;
- o script troca `dpkg`/`apt` por `dpkg-deb -x` (o defeito original);
- o script perde a conferencia de dono (`dpkg -S`), de integridade (`dpkg -V`)
  ou o gate que reprova quando o pacote da CLI continua instalado;
- o script para de conferir que o dado do usuario sobrevive a remocao.
"""

from __future__ import annotations

from pathlib import Path

SCRIPT = Path(__file__).resolve()
RAIZ = SCRIPT.parents[3]
WF = RAIZ / ".github" / "workflows" / "desktop.yml"
SCRIPT_CI = RAIZ / "scripts" / "ci" / "smoke-deb-dpkg.sh"

JOB = "smoke-deb-dpkg"


def _workflow() -> dict:
    import yaml

    return yaml.safe_load(WF.read_text(encoding="utf-8"))


def _job() -> dict:
    jobs = _workflow().get("jobs", {})
    assert JOB in jobs, f"job `{JOB}` ausente do desktop.yml: o .deb continua so extraido"
    return jobs[JOB]


def _texto_do_job(job: dict) -> str:
    partes = [str(job.get("name", ""))]
    for passo in job.get("steps", []) or []:
        partes.append(str(passo.get("name", "")))
        partes.append(str(passo.get("run", "")))
        partes.append(str(passo.get("with", "")))
        partes.append(str(passo.get("env", "")))
    return "\n".join(partes)


def test_job_depende_do_build_e_chama_o_script_versionado() -> None:
    job = _job()
    assert str(job.get("needs", "")) == "build-linux-bundles", (
        f"job sem os bundles da PR como dependencia: {job.get('needs')!r}"
    )
    assert "scripts/ci/smoke-deb-dpkg.sh" in _texto_do_job(job), (
        "o job nao chama o script versionado"
    )


def test_job_baixa_o_deb_da_cli_publicado_e_confere_o_sha() -> None:
    texto = _texto_do_job(_job())
    assert "garraia-linux-x86_64.deb" in texto, (
        "sem o .deb da CLI publicado nao ha o que substituir"
    )
    assert "sha256sum -c" in texto, "sem conferir o SHA-256 o insumo da troca nao e confiavel"
    assert "releases/download/v0.5.5" in texto, (
        "a troca tem de partir de uma release publicada e fixa, nao de 'latest'"
    )


def test_job_roda_num_conteiner_debian_ou_ubuntu_descartavel() -> None:
    texto = _texto_do_job(_job())
    assert "docker run --rm" in texto, "o dpkg real nao pode mexer no runner do CI"
    assert "ubuntu:" in texto or "debian:" in texto, (
        "o conteiner tem de ser uma distro com dpkg/apt"
    )


def _linhas_executaveis() -> list[str]:
    """Linhas do script que executam algo (comentarios nao contam)."""
    linhas = SCRIPT_CI.read_text(encoding="utf-8").splitlines()
    return [l for l in linhas if l.strip() and not l.lstrip().startswith("#")]


def test_script_instala_com_dpkg_ou_apt_e_nao_apenas_extrai() -> None:
    executaveis = "\n".join(_linhas_executaveis())
    assert "dpkg-deb -x" not in executaveis, (
        "extrair o payload e exatamente o defeito que esta prova fecha"
    )
    assert "dpkg -i" in executaveis or "apt-get install" in executaveis, (
        "script sem instalacao pelo gerenciador: Depends nao resolvido"
    )
    for ferramenta in ("dpkg -V", "dpkg -S"):
        assert ferramenta in executaveis, (
            f"script sem `{ferramenta}`: dono/integridade nao conferidos"
        )


def test_script_reprova_quando_o_pacote_da_cli_sobrevive() -> None:
    executaveis = "\n".join(_linhas_executaveis())
    # O helper `instalado` tem de ser chamado com o nome do pacote da CLI: um
    # `dpkg -s` que sempre sai 0 ("deinstall ok config-files") deixaria o
    # pacote removido pela metade passar por instalado.
    assert "instalado garraia" in executaveis, (
        "script nao confere se o pacote da CLI ficou instalado"
    )
    assert "install ok installed" in executaveis, (
        "script nao distingue instalado de restos de configuracao"
    )
    assert "dois donos" in executaveis or "continua instalado" in executaveis, (
        "script sem mensagem de falha para o caso de dois donos"
    )


def test_script_confere_que_o_dado_do_usuario_sobrevive() -> None:
    texto = SCRIPT_CI.read_text(encoding="utf-8")
    assert ".garraia" in texto, "script nao confere o dado do usuario em ~/.garraia"
    assert "sessao-vinculada" in texto, "script sem marcador positivo do dado preservado"


def test_script_exige_o_launcher_instalado_pelo_pacote() -> None:
    """Sem a entrada .desktop o app instalado nao aparece no menu de aplicativos.

    O `dpkg -V`/`dpkg -S` do binario nao cobrem a entrada do menu: um pacote que
    perde `/usr/share/applications/garraia-desktop.desktop`, ou cujo `Exec=`/
    `Icon=` aponta para algo que nao existe, instala e some do gerenciador.
    """
    executaveis = "\n".join(_linhas_executaveis())
    assert "/usr/share/applications/garraia-desktop.desktop" in executaveis, (
        "script nao confere a entrada .desktop que o gerenciador de aplicativos le"
    )
    for campo in ("Type=Application", "Exec=", "Icon="):
        assert campo in executaveis, f"script nao valida o campo {campo!r} do launcher"
    assert 'dpkg -S "$LAUNCHER"' in executaveis or "dpkg -S \"$LAUNCHER\"" in executaveis, (
        "a entrada .desktop tem de pertencer ao pacote garraia-desktop"
    )


def test_script_abre_o_app_pelo_exec_do_launcher_em_sessao_grafica() -> None:
    """A jornada real do gerenciador: clicar no icone = rodar o `Exec=` do .desktop.

    Extrair o .deb ou checar o arquivo nao prova que o app ABRE por ali: o
    comando do launcher precisa subir o app numa sessao grafica de verdade (Xvfb,
    usuario comum, sem root) e o sidecar responder `/api/health`.
    """
    executaveis = "\n".join(_linhas_executaveis())
    assert "Xvfb" in executaveis, "script nao abre uma sessao grafica real para o launcher"
    assert "/api/health" in executaveis, "script nao prova que o app do launcher subiu"
    assert "useradd" in executaveis, (
        "abrir como root nao e a jornada do usuario do desktop"
    )
    assert "sed -n 's/^Exec=//p'" in executaveis or "Exec=" in executaveis, (
        "script tem de ler o comando do proprio .desktop, nao chamar o binario direto"
    )


def test_script_prova_upgrade_de_versao_preservando_o_dado() -> None:
    """O criterio pede instalacao, UPGRADE, recuperacao e remocao.

    Instalar num sistema limpo e remover prova as pontas; a troca de pacote
    feita pelo `apt-get install ./pkg.deb` no passo 2 prova o conflito com a
    CLI, nao a atualizacao da versao anterior do pacote grafico. Sem esse
    passo, um upgrade que perde o sidecar, o launcher ou o dado so aparece
    na maquina do usuario.
    """
    executaveis = "\n".join(_linhas_executaveis())
    assert "dpkg-deb -R" in executaveis and "dpkg-deb -b" in executaveis, (
        "script precisa montar a versao anterior a partir do proprio .deb para ter o que atualizar"
    )
    assert "0.0.1-smoke" in executaveis, (
        "script sem versao anterior distinta: o upgrade nao e exercitado"
    )
    assert "upgrade" in executaveis.lower(), "script sem passo de upgrade"

