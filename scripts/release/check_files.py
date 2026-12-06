#!/usr/bin/env python3
"""Todo asset que o `release.yml` coloca em `release/` precisa estar no upload.

Na v0.4.4 o passo de staging copiou `garraia-linux-aarch64.AppImage` para
`release/` e o `SHA256SUMS` o listou, mas a lista `files:` do
`softprops/action-gh-release` nunca teve a linha dele. O glob `*.sha256`
subiu so o sidecar, e a release saiu com um `.sha256` apontando para um
arquivo que nao existia (o asset foi anexado a mao depois, com o mesmo hash).
`fail_on_unmatched_files` e `false` de proposito — builds best-effort faltam
sem derrubar a release —, entao o esquecimento inverso (listado e nao
produzido) e aceito, mas este (produzido e nao listado) nao aparece em lugar
nenhum. Este script pega esse caso no PR, antes do tag.

O que ele le do workflow, sem executar nada:

- nomes que o staging copia para `release/`: os itens de cada
  `for pkg in A B C; do` e todo `cp` nessa direcao, com nome literal;
- os padroes da lista `files:` do passo `softprops/action-gh-release`.

O `cp` e lido como comando, nao por regex de linha unica (#2078): aspas
(`cp "…/bin" release/`), flags (`cp -f`) e destino renomeado
(`cp …/bin release/nome-publicado`) contam com o nome que realmente aparece
em `release/`. Passos cujo nome nao existe estaticamente (variavel, expansao
de array, glob) sao **opacos**: nao viram nome inventado nem verde falso —
`main` os lista como nao verificaveis.

Cada nome copiado tem de casar com algum padrao (`fnmatch`, o mesmo tipo de
glob que o softprops expande). Sem dependencia fora da stdlib: roda em
qualquer runner sem `pip install`.

Uso: python3 scripts/release/check_files.py [.github/workflows/release.yml]
Saida 0 quando tudo casa; 1 listando o que ficou de fora.
"""

from __future__ import annotations

import fnmatch
import re
import shlex
import sys
from pathlib import Path

DEFAULT_WORKFLOW = Path(__file__).resolve().parents[2] / ".github" / "workflows" / "release.yml"

_FOR_PKG = re.compile(r"for\s+pkg\s+in\s+([^;]+);\s*do")
# Caracteres que tornam o nome nao literal: expansao de shell, glob ou aspas
# que o `shlex` nao conseguiu tirar (linha quebrada em varias, por exemplo).
_NAO_LITERAL = set("$*?[]{}~`\\\"'")
_DESTINO_RELEASE = ("release", "./release")


def _nome_literal(caminho: str) -> str | None:
    """Nome de arquivo publicado, ou `None` quando ele nao e estatico."""
    nome = caminho.rstrip("/").rsplit("/", 1)[-1]
    if not nome or any(c in nome for c in _NAO_LITERAL):
        return None
    return nome


def _tokens(linha: str) -> list[str] | None:
    """Tokens da linha de shell; `None` quando as aspas nao fecham."""
    try:
        return shlex.split(linha, comments=True)
    except ValueError:
        return None


def _argumentos_do_cp(linha: str) -> list[str] | None:
    """Argumentos de um `cp` da linha, sem flags; `None` se nao houver `cp`."""
    tokens = _tokens(linha)
    if not tokens or "cp" not in tokens:
        return None
    args = [a for a in tokens[tokens.index("cp") + 1 :] if not a.startswith("-")]
    if len(args) < 2:
        return None
    if args[-1].rstrip("/") not in _DESTINO_RELEASE and not args[-1].rstrip("/").startswith(
        ("release/", "./release/")
    ):
        return None
    return args


def _nomes_do_cp(linha: str) -> set[str]:
    """Nome(s) que este `cp` põe em `release/` (renomeio conta o destino)."""
    args = _argumentos_do_cp(linha)
    if args is None:
        return set()
    destino = args[-1].rstrip("/")
    if destino in _DESTINO_RELEASE:
        nomes = {_nome_literal(origem) for origem in args[:-1]}
    else:
        nomes = {_nome_literal(destino)}
    return {nome for nome in nomes if nome}


def nomes_copiados(texto: str) -> set[str]:
    """Nomes de asset que o staging poe em `release/`."""
    nomes: set[str] = set()
    for linha in texto.splitlines():
        m = _FOR_PKG.search(linha)
        if m:
            for token in m.group(1).split():
                nome = _nome_literal(token)
                if nome:
                    nomes.add(nome)
            continue
        nomes.update(_nomes_do_cp(linha))
    return nomes


def passos_opacos(texto: str) -> int:
    """`cp` para `release/` cujo nome nao existe estaticamente.

    Expansao de array (`cp "${bundles[@]}" release/`), variavel e glob nao
    permitem saber o que sera publicado antes de rodar o workflow. O gate nao
    pode afirmar nada sobre esses assets: conta-los e o que impede um passo
    desses de parecer coberto.
    """
    opacos = 0
    for linha in texto.splitlines():
        if _FOR_PKG.search(linha):
            continue
        args = _argumentos_do_cp(linha)
        if args is None:
            continue
        destino = args[-1].rstrip("/")
        if destino in _DESTINO_RELEASE:
            if any(_nome_literal(origem) is None for origem in args[:-1]):
                opacos += 1
        elif _nome_literal(destino) is None:
            opacos += 1
    return opacos


def padroes_do_upload(texto: str) -> list[str]:
    """Padroes da lista `files:` do passo `softprops/action-gh-release`."""
    linhas = texto.splitlines()
    try:
        inicio = next(
            i for i, l in enumerate(linhas) if re.match(r"\s*(-\s+)?uses:\s*softprops/action-gh-release", l)
        )
    except StopIteration:
        return []
    padroes: list[str] = []
    dentro = False
    indent_bloco = None
    for linha in linhas[inicio + 1 :]:
        if not dentro:
            if re.match(r"\s*files:\s*\|\s*$", linha):
                dentro = True
            elif re.match(r"\s*-\s+(name|uses):", linha):
                break
            continue
        if not linha.strip():
            continue
        indent = len(linha) - len(linha.lstrip())
        if indent_bloco is None:
            indent_bloco = indent
        if indent < indent_bloco:
            break
        padroes.append(linha.strip())
    return padroes


def fora_do_upload(texto: str) -> list[str]:
    """Nomes copiados para `release/` que nenhum padrao do upload cobre."""
    padroes = padroes_do_upload(texto)
    return sorted(
        nome
        for nome in nomes_copiados(texto)
        if not any(fnmatch.fnmatch(f"release/{nome}", p) for p in padroes)
    )


def main(argv: list[str]) -> int:
    caminho = Path(argv[1]) if len(argv) > 1 else DEFAULT_WORKFLOW
    texto = caminho.read_text(encoding="utf-8")
    if not padroes_do_upload(texto):
        print(f"{caminho}: passo softprops/action-gh-release com `files:` nao encontrado")
        return 1
    faltando = fora_do_upload(texto)
    if faltando:
        print(f"{caminho}: copiados para release/ mas fora da lista `files:` do upload:")
        for nome in faltando:
            print(f"  release/{nome}")
        return 1
    opacos = passos_opacos(texto)
    if opacos:
        print(
            f"{caminho}: aviso: {opacos} passo(s) de `cp` para release/ com nome nao "
            "estatico (variavel/array/glob); os assets desses passos nao sao "
            "verificados por este gate"
        )
    print(f"{caminho}: todo asset copiado para release/ esta na lista de upload")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
