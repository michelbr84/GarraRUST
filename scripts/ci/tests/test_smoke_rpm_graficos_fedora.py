"""Nomes de pacote da jornada grafica do `.rpm` tem de existir no Fedora (#2094, S11).

A jornada grafica de `smoke-rpm-dnf.sh` instala o servidor X e o `dbus-launch`
com `dnf`. Fedora nao tem o pacote `xvfb` (esse nome e do Debian): o servidor X
virtual vem em `xorg-x11-server-Xvfb`. Um nome inexistente faz o `dnf install`
abortar a transacao inteira — nem `dbus-x11` nem `curl` chegam a ser instalados —
e o smoke morre antes de abrir o app, que e exatamente o que este passo prova.
Isto ja aconteceu: PR #2381, jobs `Smoke RPM (fedora 44/45)`, `No match for
argument: xvfb`.

O teste e estatico (o `dnf` de outra distro nao esta disponivel na unidade):
exige os nomes que existem no Fedora e reprova o nome do Debian.
"""

from __future__ import annotations

import re
from pathlib import Path

SCRIPT = Path(__file__).resolve()
RAIZ = SCRIPT.parents[3]
SMOKE = RAIZ / "scripts" / "ci" / "smoke-rpm-dnf.sh"

# Pacote do Fedora que entrega cada binario usado pela jornada.
BINARIOS = {
    "/usr/bin/Xvfb": "xorg-x11-server-Xvfb",
    "/usr/bin/dbus-launch": "dbus-x11",
}


def _texto() -> str:
    assert SMOKE.is_file(), f"script ausente: {SMOKE}"
    return SMOKE.read_text(encoding="utf-8")


def _linha_de_instalacao(texto: str) -> str:
    """O comando `dnf install` da jornada grafica (pode ocupar mais de uma linha)."""
    corpo = texto.split("abre_pelo_launcher", 1)[-1]
    assert "dnf install" in corpo, "a jornada grafica do .rpm deixou de instalar suas dependencias"
    comando = corpo.split("dnf install", 1)[1]
    comando = comando.split("||", 1)[0]
    return comando.replace("\\\n", " ")


def _pacotes(linha: str) -> list[str]:
    linha = re.split(r">\s*/dev/null|;", linha, maxsplit=1)[0]
    return [p for p in linha.split() if not p.startswith("-") and "=" not in p]


def test_jornada_grafica_instala_o_servidor_x_do_fedora() -> None:
    pacotes = _pacotes(_linha_de_instalacao(_texto()))
    assert "xvfb" not in pacotes, (
        "`xvfb` e nome de pacote do Debian/Ubuntu: no Fedora o `dnf install` aborta "
        "a transacao inteira e a jornada grafica nunca roda"
    )
    assert BINARIOS["/usr/bin/Xvfb"] in pacotes, (
        f"a jornada grafica precisa de {BINARIOS['/usr/bin/Xvfb']} (servidor X virtual)"
    )
    assert BINARIOS["/usr/bin/dbus-launch"] in pacotes, (
        f"a jornada grafica precisa de {BINARIOS['/usr/bin/dbus-launch']} (dbus-launch)"
    )
    assert "procps-ng" in pacotes, (
        "sem `procps-ng` o `pgrep` do container minimo do Fedora desaparece e a "
        "checagem de processo vivo reprova por ausencia do comando, nao do processo"
    )


def test_falha_da_instalacao_nomeia_o_que_faltou() -> None:
    texto = _texto()
    assert "nao foi possivel instalar" in texto, (
        "sem mensagem propria a falha do `dnf` nao diz qual dependencia faltou"
    )
    assert "xorg-x11-server-Xvfb" in texto.split("abre_pelo_launcher", 1)[-1], (
        "a mensagem de falha tem de citar o nome real do pacote do Fedora"
    )


def test_jornada_grafica_roda_como_usuario_comum() -> None:
    """O gerenciador abre o app como a pessoa, nunca como root."""
    texto = _texto()
    assert "su - tester -c" in texto, (
        "a jornada grafica tem de rodar como `tester`, nao no usuario do runner"
    )
    assert "sudo" not in texto.lower(), "o smoke do .rpm nao pode escalar privilegio"


def test_sessao_grafica_tem_bus_de_sessao_com_fallback() -> None:
    """Container do CI nasce sem `/etc/machine-id`: `dbus-launch` pode nao exportar."""
    preludio = _texto().split("PRELUDE")
    assert len(preludio) == 3, "o preludio da jornada grafica (heredoc PRELUDE) sumiu"
    corpo = preludio[1]
    assert "dbus-launch --sh-syntax" in corpo, "sem `dbus-launch` a jornada perde o bus"
    assert "dbus-daemon --session --fork --print-address" in corpo, (
        "sem o fallback do `dbus-daemon`, um container sem machine-id roda o app sem "
        "bus de sessao — ou falha — e o smoke acusa o pacote"
    )
    assert 'echo $! >/tmp/smoke-desk.pid' in corpo, (
        "sem o pid do app a jornada nao consegue provar que ele morre ao fechar"
    )

