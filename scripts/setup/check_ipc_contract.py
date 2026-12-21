#!/usr/bin/env python3
"""Gate: todo `invoke('x')` da UI do desktop existe no `invoke_handler`.

Defeito que motivou (real, `5e12838c`): `ui/setup.js` chamava um comando
ausente do `invoke_handler` e a reprovacao so aparecia no compile do crate
`garraia-desktop` + `src-tauri` — que exige `webkit2gtk`/`libsoup` e por isso
nao roda nas maquinas de manutencao Linux sem essas libs. Este gate le os dois
lados como texto e reprova em segundos, em qualquer SO e sem toolchain.

Contrato de saida (o mesmo dos outros gates do repo):

  0  todo comando chamado pela UI esta registrado no handler
  1  divergencia: a UI chama comando que o handler nao registra (lista impressa
     com arquivo:linha), ou entrada do handler que o parser nao reconhece
  2  ambiente/coleta incompleta: raiz sem o crate do desktop, nenhum `.js` de
     UI, nenhuma entrada no `generate_handler!`, ou entrada ilegivel — nunca
     "verde por nao ter olhado nada"

Uso: `python3 scripts/setup/check_ipc_contract.py [--raiz DIR]`
"""

from __future__ import annotations

import argparse
import pathlib
import re
import sys

REL_LIB = "crates/garraia-desktop/src-tauri/src/lib.rs"
REL_UI = "crates/garraia-desktop/ui"

_PREFIXO_PLUGIN = "plugin:"
_RE_IDENT = re.compile(r"^[A-Za-z_][A-Za-z0-9_]*$")
_RE_INVOKE = re.compile(r"\binvoke\(\s*([\"'])([^\"'\\]+)\1")


def sem_comentarios_rust(texto: str) -> str:
    """Remove `//` e `/* */` preservando o numero de linhas (para o relatorio)."""
    saida = []
    i, n = 0, len(texto)
    while i < n:
        c = texto[i]
        if c == "/" and i + 1 < n and texto[i + 1] == "/":
            while i < n and texto[i] != "\n":
                i += 1
        elif c == "/" and i + 1 < n and texto[i + 1] == "*":
            i += 2
            while i + 1 < n and not (texto[i] == "*" and texto[i + 1] == "/"):
                if texto[i] == "\n":
                    saida.append("\n")
                i += 1
            i = min(i + 2, n)
        elif c in "\"'":
            fechamento = c
            saida.append(c)
            i += 1
            while i < n:
                if texto[i] == "\\":
                    saida.append(texto[i : i + 2])
                    i += 2
                    continue
                saida.append(texto[i])
                if texto[i] == fechamento:
                    i += 1
                    break
                i += 1
        else:
            saida.append(c)
            i += 1
    return "".join(saida)


def _bloco_generate_handler(texto: str) -> tuple[str, int] | None:
    """Devolve (conteudo do bloco, linha 1-based onde ele comeca)."""
    marca = "generate_handler!"
    pos = texto.find(marca)
    if pos < 0:
        return None
    abre = texto.find("[", pos + len(marca))
    if abre < 0:
        return None
    linha = texto.count("\n", 0, abre) + 1
    profundidade = 0
    for i in range(abre, len(texto)):
        c = texto[i]
        if c in "([{":
            profundidade += 1
        elif c in ")]}":
            profundidade -= 1
            if profundidade == 0:
                return texto[abre + 1 : i], linha
    return None


def _dividir_entradas(bloco: str) -> list[str]:
    entradas, atual, profundidade = [], [], 0
    for c in bloco:
        if c in "([{":
            profundidade += 1
        elif c in ")]}":
            profundidade -= 1
        if c == "," and profundidade == 0:
            entradas.append("".join(atual))
            atual = []
        else:
            atual.append(c)
    if "".join(atual).strip():
        entradas.append("".join(atual))
    return [e.strip() for e in entradas if e.strip()]


def comandos_do_handler(caminho: pathlib.Path) -> tuple[set[str], list[str]]:
    """Conjunto de nomes registrados e a lista de entradas que o parser nao entendeu."""
    texto = sem_comentarios_rust(caminho.read_text(encoding="utf-8"))
    bloco = _bloco_generate_handler(texto)
    if bloco is None:
        raise ValueError("generate_handler! nao encontrado")
    conteudo, _linha = bloco
    registrados: set[str] = set()
    ilegiveis: list[str] = []
    for entrada in _dividir_entradas(conteudo):
        bruto = entrada.strip()
        nome = bruto.split("::")[-1].strip()
        nome = nome.split("<")[0].strip()
        if re.fullmatch(r"[A-Za-z_][A-Za-z0-9_]*(::[A-Za-z_][A-Za-z0-9_]*)*", bruto) and _RE_IDENT.match(nome):
            registrados.add(nome)
        else:
            ilegiveis.append(bruto)
    return registrados, ilegiveis


def sem_comentarios_js(texto: str) -> str:
    """Remove comentarios `//` e `/* */` fora de string (preserva as linhas)."""
    saida: list[str] = []
    i, n = 0, len(texto)
    while i < n:
        c = texto[i]
        if c in "\"'`":
            fechamento = c
            saida.append(c)
            i += 1
            while i < n:
                if texto[i] == "\\":
                    saida.append(texto[i : i + 2])
                    i += 2
                    continue
                saida.append(texto[i])
                if texto[i] == fechamento:
                    i += 1
                    break
                i += 1
        elif c == "/" and i + 1 < n and texto[i + 1] == "/":
            while i < n and texto[i] != "\n":
                i += 1
        elif c == "/" and i + 1 < n and texto[i + 1] == "*":
            i += 2
            while i + 1 < n and not (texto[i] == "*" and texto[i + 1] == "/"):
                if texto[i] == "\n":
                    saida.append("\n")
                i += 1
            i = min(i + 2, n)
        else:
            saida.append(c)
            i += 1
    return "".join(saida)


def chamadas_da_ui(raiz: pathlib.Path) -> tuple[list[tuple[str, int, str]], int, list[str]]:
    """(chamadas literais, total de arquivos lidos, arquivos ilegiveis)."""
    pasta = raiz / REL_UI
    arquivos = sorted(p for p in pasta.glob("*.js") if p.is_file()) if pasta.is_dir() else []
    chamadas: list[tuple[str, int, str]] = []
    ilegiveis: list[str] = []
    for arquivo in arquivos:
        try:
            texto = arquivo.read_text(encoding="utf-8")
        except (OSError, UnicodeDecodeError):
            ilegiveis.append(arquivo.name)
            continue
        texto = sem_comentarios_js(texto)
        for numero, linha in enumerate(texto.splitlines(), start=1):
            for achado in _RE_INVOKE.finditer(linha):
                nome = achado.group(2).strip()
                if not nome or nome.startswith(_PREFIXO_PLUGIN):
                    continue
                chamadas.append((arquivo.name, numero, nome))
    return chamadas, len(arquivos), ilegiveis


def avaliar(raiz: pathlib.Path) -> tuple[int, list[str]]:
    lib = raiz / REL_LIB
    if not lib.is_file():
        return 2, [f"coleta incompleta: {REL_LIB} nao existe em {raiz}"]
    try:
        registrados, ilegiveis = comandos_do_handler(lib)
    except (OSError, ValueError) as erro:
        return 2, [f"coleta incompleta: {erro} em {REL_LIB}"]
    if ilegiveis:
        return 1, [f"entrada ilegivel no generate_handler!: {e}" for e in ilegiveis]

    chamadas, total_arquivos, js_ilegiveis = chamadas_da_ui(raiz)
    if js_ilegiveis:
        return 2, [f"coleta incompleta: nao consegui ler ui/{a}" for a in js_ilegiveis]
    if total_arquivos == 0:
        return 2, [f"coleta incompleta: nenhum .js em {REL_UI}"]
    if not registrados:
        return 2, ["coleta incompleta: nenhum comando no generate_handler!"]
    if not chamadas:
        return 2, [f"coleta incompleta: nenhum invoke('literal') em {REL_UI}"]

    nomes = {nome for _a, _l, nome in chamadas}
    ausentes = sorted(n for n in nomes if n not in registrados)

    relatorio = [
        f"comandos da UI conferidos: {len(nomes)}; registrados no handler: {len(registrados)}",
    ]
    nao_chamados = sorted(registrados - nomes)
    if nao_chamados:
        relatorio.append(
            f"aviso: {len(nao_chamados)} registrado(s) sem chamada literal na UI "
            f"(nao reprova): {', '.join(nao_chamados)}"
        )
    if ausentes:
        relatorio.append(
            f"FALHA: {len(ausentes)} comando(s) chamados pela UI e ausentes do invoke_handler:"
        )
        for nome in ausentes:
            locais = ", ".join(f"{a}:{l}" for a, l, n in chamadas if n == nome)
            relatorio.append(f"  - {nome} ({locais})")
        return 1, relatorio
    return 0, relatorio


def main(argv: list[str] | None = None) -> int:
    padrao = pathlib.Path(__file__).resolve().parents[2]
    ap = argparse.ArgumentParser(description="Contrato UI->invoke_handler do Garra Setup")
    ap.add_argument("--raiz", default=str(padrao), help="raiz do repositorio (default: derivada do script)")
    args = ap.parse_args(argv)
    codigo, linhas = avaliar(pathlib.Path(args.raiz))
    for linha in linhas:
        print(linha)
    return codigo


if __name__ == "__main__":
    sys.exit(main())
