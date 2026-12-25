"""O smoke do `.rpm` tem de exercitar o UPGRADE de versao (#2094, S11).

O criterio da S11 pede instalacao, upgrade, recuperacao e remocao. O passo 1 do
`smoke-rpm-dnf.sh` instala num sistema limpo e remove; o passo 2 prova o conflito
com o pacote da CLI, nao a atualizacao do pacote grafico sobre uma versao
anterior. Sem um passo que instale uma versao anterior e atualize para o `.rpm`
sob teste, um upgrade que perde o sidecar, o launcher ou o dado do usuario so
aparece na maquina do usuario.

O teste e estatico: o `dnf`/`rpm` de outra distro nao esta disponivel na unidade.
"""

from __future__ import annotations

from pathlib import Path

SCRIPT = Path(__file__).resolve()
RAIZ = SCRIPT.parents[3]
SMOKE = RAIZ / "scripts" / "ci" / "smoke-rpm-dnf.sh"


def _texto() -> str:
    assert SMOKE.is_file(), f"script ausente: {SMOKE}"
    return SMOKE.read_text(encoding="utf-8")


def _linhas_executaveis() -> str:
    """Linhas do script que executam algo (comentarios nao contam)."""
    linhas = SMOKE.read_text(encoding="utf-8").splitlines()
    return "\n".join(l for l in linhas if l.strip() and not l.lstrip().startswith("#"))


def test_script_monta_uma_versao_anterior_a_partir_do_proprio_rpm() -> None:
    executaveis = _linhas_executaveis()
    assert "rpmrebuild -p -n" in executaveis, (
        "script precisa de um caminho para montar a versao anterior a partir do "
        "proprio .rpm (rpmrebuild); sem isso o upgrade nunca e exercitado"
    )
    assert "--change-spec-preamble" in executaveis, (
        "rpmrebuild sem troca de Version: a versao anterior seria identica"
    )
    assert "0.0.1" in executaveis, (
        "script sem versao anterior distinta: o upgrade nao e exercitado"
    )


def test_script_atualiza_da_versao_anterior_para_o_rpm_sob_teste() -> None:
    executaveis = _linhas_executaveis()
    corpo = executaveis.split("== 3.", 1)
    assert len(corpo) == 2, "script sem passo 3 (upgrade de versao sobre a instalacao anterior)"
    passo = corpo[1]
    assert "versao anterior" in passo and "instala" in passo, (
        "passo 3 precisa instalar a versao anterior antes de atualizar"
    )
    assert "upgrade" in passo.lower(), "passo 3 sem conferencia do upgrade"
    assert "confere_marcador" in passo, (
        "passo 3 precisa conferir o dado do usuario antes/depois do upgrade"
    )
