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
- os nomes que um passo pode criar em `release/` sem `cp`: o `<base>.tar.gz`
  / `<base>.zip` do `pack`, o `--out release/latest.json` e o `SHA256SUMS`;
- os padroes da lista `files:` do passo `softprops/action-gh-release`.

O `cp` e lido como comando, nao por regex de linha unica (#2078): aspas
(`cp "…/bin" release/`), flags (`cp -f`) e destino renomeado
(`cp …/bin release/nome-publicado`) contam com o nome que realmente aparece
em `release/`. Passos cujo nome nao existe estaticamente (variavel, expansao
de array, glob) sao **opacos**: nao viram nome inventado nem verde falso —
`main` os lista como nao verificaveis.

Cada nome copiado tem de casar com algum padrao (`fnmatch`, o mesmo tipo de
glob que o softprops expande). No sentido inverso, uma entrada **literal** da
lista que nenhum passo escreve em `release/` e um nome que nunca vai subir:
`fail_on_unmatched_files` e `false`, entao o softprops a pula em silencio e a
release sai sem aquele asset — a mesma classe da v0.4.4. Esse caso tambem
falha aqui; o que continua aceito e a entrada que o workflow *sabe* produzir e
a build best-effort nao gerou. Globs da lista (`release/*.dmg`) nao sao
avaliados nesse sentido, porque o que eles casam depende da build.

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


def _bloco_do_upload(linhas: list[str]) -> list[int]:
    """Indices das linhas do bloco `files:` do `softprops/action-gh-release`."""
    try:
        inicio = next(
            i for i, l in enumerate(linhas) if re.match(r"\s*(-\s+)?uses:\s*softprops/action-gh-release", l)
        )
    except StopIteration:
        return []
    indices: list[int] = []
    dentro = False
    indent_bloco = None
    for i in range(inicio + 1, len(linhas)):
        linha = linhas[i]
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
        indices.append(i)
    return indices


def padroes_do_upload(texto: str) -> list[str]:
    """Padroes da lista `files:` do passo `softprops/action-gh-release`.

    Linhas de comentario do YAML (o bloco `files: |` e um bloco literal, entao
    `#` ali dentro nao e comentario do shell nem padrao de upload) ficam de
    fora: o softprops nao as le como glob, e o gate nao pode conta-las nem no
    sentido do `cp` nem no inverso.
    """
    linhas = texto.splitlines()
    return [
        linhas[i].strip()
        for i in _bloco_do_upload(linhas)
        if linhas[i].strip() and not linhas[i].lstrip().startswith("#")
    ]


# Nome em `release/` citado por um passo qualquer (destino do `cp`, caminho do
# `--out`, arquivo criado). Nao basta o padrao: a entrada literal da lista
# `files:` so vira asset se algum passo realmente escrever aquele nome.
_RELEASE_MENCAO = re.compile(r"release/([A-Za-z0-9._+-]+)")
# `pack <asset> <base> <inner> <tar|zip>`: o passo "Package archives" cria
# `<base>.tar.gz` ou `<base>.zip`, forma que nenhum `cp` declara.
_PACK = re.compile(r"^\s*pack\s+\S+\s+(\S+)\s+\S+\s+(tar|zip)\s*$")
# Arquivos criados sem o prefixo `release/` na linha (o `cd release` vem antes).
_GERADO_SEM_PREFIXO = {"> SHA256SUMS": "SHA256SUMS"}


def _job_do_upload(linhas: list[str]) -> tuple[int, int]:
    """Intervalo `[inicio, fim)` do job que contem o passo softprops.

    O `release/` de cada job e outro diretorio: o job de build encena no seu
    proprio para subir artefato, e o job `release` recopia de `artifacts/`.
    Quem alimenta a lista `files:` e o job do softprops, entao o sentido
    inverso so pode olhar as linhas dele. Quando a estrutura nao for
    reconhecivel, devolve o arquivo inteiro (o comportamento antigo, mais
    frouxo, em vez de um gate cego).
    """
    try:
        alvo = next(
            i for i, l in enumerate(linhas) if re.match(r"\s*(-\s+)?uses:\s*softprops/action-gh-release", l)
        )
    except StopIteration:
        return (0, len(linhas))
    inicio = 0
    for i in range(alvo, -1, -1):
        if re.match(r"^  [A-Za-z0-9_-]+:\s*$", linhas[i]):
            inicio = i
            break
    fim = len(linhas)
    for i in range(inicio + 1, len(linhas)):
        if re.match(r"^  [A-Za-z0-9_-]+:\s*$", linhas[i]):
            fim = i
            break
    return (inicio, fim)


def nomes_produzidos(texto: str) -> set[str]:
    """Nomes que o job da release pode criar dentro de `release/`.

    Le as mesmas linhas que `nomes_copiados`, mais o que nao aparece como
    `cp`: o `<base>.tar.gz`/`<base>.zip` do `pack`, o `--out release/latest.json`
    e o `SHA256SUMS` (criado depois de um `cd release`). Glob e expansao nao
    entram como nome — esses ja sao os passos opacos.
    """
    linhas = texto.splitlines()
    inicio, fim = _job_do_upload(linhas)
    bloco = set(_bloco_do_upload(linhas))
    nomes: set[str] = set()
    for i in range(inicio, fim):
        linha = linhas[i]
        if i in bloco or linha.lstrip().startswith("#"):
            continue
        for m in _RELEASE_MENCAO.finditer(linha):
            nome = m.group(1).rstrip(".")
            if nome and not any(c in nome for c in _NAO_LITERAL):
                nomes.add(nome)
        m = _PACK.match(linha)
        if m and not any(c in m.group(1) for c in _NAO_LITERAL):
            nomes.add(m.group(1) + (".tar.gz" if m.group(2) == "tar" else ".zip"))
        for fragmento, nome in _GERADO_SEM_PREFIXO.items():
            if fragmento in linha:
                nomes.add(nome)
    nomes.update(
        nomes_copiados("\n".join(l for i, l in enumerate(linhas) if inicio <= i < fim and i not in bloco))
    )
    return nomes


def literais_sem_produtor(texto: str) -> list[str]:
    """Entradas literais de `files:` que nenhum passo escreve em `release/`.

    `fail_on_unmatched_files` e `false`, entao uma entrada que nao casa com
    arquivo nenhum e **pulada em silencio**: um nome errado na lista (um
    digito trocado) publica a release sem aquele asset e nenhum log aponta
    isso — a mesma classe da v0.4.4. Os globs da lista (`release/*.dmg`) nao
    entram: o que eles casam depende da build, nao do workflow.
    """
    produzidos = nomes_produzidos(texto)
    faltando: set[str] = set()
    for padrao in padroes_do_upload(texto):
        nome = padrao.rstrip("/").rsplit("/", 1)[-1]
        if not nome or any(c in nome for c in "*?[]"):
            continue
        if nome not in produzidos:
            faltando.add(nome)
    return sorted(faltando)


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
    sem_produtor = literais_sem_produtor(texto)
    if sem_produtor:
        print(
            f"{caminho}: entradas literais da lista `files:` que nenhum passo desta "
            "workflow escreve em release/ (o softprops as pula em silencio):"
        )
        for nome in sem_produtor:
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
