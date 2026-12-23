"""Modo de execucao dos scripts de CI no indice do Git (classe do #2367).

O checkout do CI materializa o modo que esta no **indice**, nao o modo que o
sistema de arquivos do autor tinha no momento do commit. Um `100644` com
shebang `#!/usr/bin/env bash` passa despercebido em quem roda `bash script.sh`
localmente, mas quebra qualquer teste (ou job) que exija o bit de execucao — foi
exatamente assim que o `smoke-dmg-macos.sh` reprovou o `Quality Report` da
#2367, mesmo com o arquivo 755 no disco do autor.

Regra uniforme para `scripts/ci/*.sh`: shebang de shell + modo `100755` no
indice. Nao ha excecao porque todos sao pontos de entrada de workflow e um
deles ja e chamado direto (`scripts/ci/build-minio-image.sh` em `ci.yml`,
`scripts/ci/extract-rpm-payload.sh` em `desktop.yml`); os demais podem virar
chamada direta sem que ninguem perceba a inconsistencia.

Se o diretorio nao estiver num checkout Git (tarball, copia manual), o teste
falha com mensagem explicita em vez de passar vazio: medir zero script nao e
evidencia de modo correto.
"""

from __future__ import annotations

import subprocess
from pathlib import Path

RAIZ = Path(__file__).resolve().parents[3]
CI_DIR = RAIZ / "scripts" / "ci"
RELATIVO = "scripts/ci"
# Denomidador minimo: hoje ha 6 scripts. Se a coleta ficar abaixo disso, o
# caminho/glob esta errado e o teste deve reprovar em vez de "passar vazio".
MINIMO_DE_SCRIPTS = 5


def _modos_no_indice() -> dict[str, str]:
    """Modo do indice por caminho relativo, apenas para `scripts/ci/*.sh`."""
    proc = subprocess.run(
        ["git", "-C", str(RAIZ), "ls-files", "-s", "--", RELATIVO],
        capture_output=True,
        text=True,
    )
    assert proc.returncode == 0, (
        f"`git ls-files -s -- {RELATIVO}` falhou (rc={proc.returncode}); o teste "
        f"precisa de um checkout Git: {proc.stderr.strip()}"
    )
    modos: dict[str, str] = {}
    for linha in proc.stdout.splitlines():
        # Formato: "<modo> <sha> <estagio>\t<caminho>"
        meta, _, caminho = linha.partition("\t")
        campos = meta.split()
        assert len(campos) == 3, f"linha inesperada do ls-files: {linha!r}"
        if caminho.endswith(".sh"):
            modos[caminho] = campos[0]
    assert len(modos) >= MINIMO_DE_SCRIPTS, (
        f"coletados {len(modos)} scripts em {RELATIVO}; esperado >= {MINIMO_DE_SCRIPTS}. "
        "Caminho ou glob errado nao pode virar aprovacao vazia."
    )
    return modos


def test_todo_script_de_ci_e_executavel_no_indice() -> None:
    modos = _modos_no_indice()
    sem_exec = {caminho: modo for caminho, modo in modos.items() if modo != "100755"}
    assert not sem_exec, (
        "scripts de CI sem bit de execucao no indice (o checkout do CI vira 644): "
        f"{sem_exec}. Corrija com `git update-index --chmod=+x <caminho>`."
    )


def test_script_no_indice_existe_no_disco() -> None:
    """Protege contra entrada de indice fantasma (arquivo removido sem `git rm`)."""
    for caminho in _modos_no_indice():
        assert (RAIZ / caminho).is_file(), f"{caminho} esta no indice mas nao no disco"
