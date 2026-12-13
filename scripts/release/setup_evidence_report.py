#!/usr/bin/env python3
"""Registra um relatorio de evidencia do Setup (#2096, S13).

`setup_evidence.py` compoe `evidencias-<versao>.json` a partir de relatorios
por plataforma, mas quem executa o teste de aceite nao tem como produzir esse
relatorio sem editar JSON a mao — e JSON escrito a mao nao mede hash, nao
valida o tipo contra a matriz e aceita citar artefato que nunca existiu.

Este emissor e o lado do testador:

    python3 scripts/release/setup_evidence_report.py \\
        --commit <sha40> --matriz release-setup/matriz-v0.6.0.json \\
        --artefatos release-setup/artefatos --saida evidencias-brutos/windows.json \\
        --tipo instalacao-limpa --plataforma windows --status success \\
        --artefato Garra_0.6.0_x64-setup.exe --detalhe "VM limpa Windows 11"

Regras (falham ANTES de gravar, para nao deixar relatorio parcial):
* `--commit` tem de ser o SHA inteiro de 40 hex minusculos;
* `--tipo` tem de pertencer a matriz — evidencias por plataforma exigem
  `--plataforma`, evidencias gerais nao a aceitam;
* `--plataforma` tem de listar formato na matriz;
* evidencia por plataforma exige ao menos um `--artefato` que exista no
  diretorio encenado (o hash e medido depois, do arquivo, nunca do relatorio);
* `idiomas`/`modalidades`/`canais` exigem `--cobertura` nao vazia;
* `--status` registra o resultado REAL (`success`, `failure`, `skipped`): o
  emissor grava a falha como falha e e o gerador/portao que reprova. Inventar
  sucesso aqui e a unica coisa que o script nao permite.

Saida 0 com o arquivo escrito; 1 quando a entrada nao sustenta a evidencia
(nada e gravado); 2 quando o ambiente de entrada nao pode ser lido.
"""

from __future__ import annotations

import argparse
import json
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from setup_evidence import (  # noqa: E402
    COMMIT_RE,
    TIPOS_COM_COBERTURA,
    ErroEvidencia,
    _carregar_matriz,
    _plataformas,
)

STATUS_REGISTRAVEIS = ("success", "failure", "skipped")


def _listar(valor: str | None) -> list[str]:
    itens: list[str] = []
    for bruto in (valor or "").split(","):
        item = bruto.strip()
        if item and item not in itens:
            itens.append(item)
    return itens


def montar_relatorio(
    *,
    commit: str,
    tipo: str,
    plataforma: str | None,
    status: str,
    artefatos: list[str],
    cobertura: list[str],
    detalhe: str | None,
    matriz: Path | str,
    diretorio_artefatos: Path | str,
) -> dict:
    """Valida a entrada e devolve o relatorio pronto para gravar."""
    commit = str(commit or "")
    if not COMMIT_RE.match(commit):
        raise ErroEvidencia(
            "commit informado nao e SHA inteiro de 40 hex minusculos; "
            "evidencia de sha curto nao amarra o candidato"
        )
    dados_matriz = _carregar_matriz(matriz)
    plataformas = _plataformas(dados_matriz)
    por_plataforma = tuple(dados_matriz["evidencias"]["por_plataforma"])
    gerais = tuple(dados_matriz["evidencias"]["gerais"])

    if plataforma:
        if plataforma not in plataformas:
            raise ErroEvidencia(f"plataforma '{plataforma}' nao esta na matriz")
        permitidos = por_plataforma
    else:
        permitidos = gerais
    if tipo not in permitidos:
        onde = f"plataforma '{plataforma}'" if plataforma else "evidencias gerais"
        raise ErroEvidencia(
            f"tipo '{tipo}' nao pertence a matriz para {onde}"
        )

    if status not in STATUS_REGISTRAVEIS:
        raise ErroEvidencia(
            f"status '{status}' nao e registravel (use: "
            f"{', '.join(STATUS_REGISTRAVEIS)})"
        )

    diretorio = Path(diretorio_artefatos)
    if not diretorio.is_dir():
        raise ErroEvidencia(f"diretorio de artefatos '{diretorio.name}' nao existe")

    if plataforma:
        if not artefatos:
            raise ErroEvidencia(
                f"{tipo} em '{plataforma}' sem artefato testado; "
                "evidencia por plataforma precisa citar o pacote"
            )
        for nome in artefatos:
            candidato = diretorio / nome
            if not candidato.is_file():
                raise ErroEvidencia(
                    f"artefato '{nome}' nao esta no diretorio encenado; "
                    "relatorio nao cita pacote que nao existe"
                )
    elif artefatos:
        raise ErroEvidencia(
            "evidencia geral nao cita artefato de plataforma; "
            "rode o teste por plataforma para amarrar o pacote"
        )

    if tipo in TIPOS_COM_COBERTURA and not cobertura:
        raise ErroEvidencia(
            f"'{tipo}' sem cobertura; promessa sem cobertura declarada nao e evidencia"
        )

    execucao: dict = {"tipo": tipo, "status": status, "artefatos": list(artefatos)}
    if cobertura:
        execucao["cobertura"] = list(cobertura)
    if detalhe:
        execucao["detalhe"] = detalhe
    return {"commit": commit, "plataforma": plataforma, "execucoes": [execucao]}


def gravar(relatorio: dict, saida: Path | str) -> Path:
    destino = Path(saida)
    destino.parent.mkdir(parents=True, exist_ok=True)
    temporario = destino.with_name(destino.name + ".tmp")
    temporario.write_text(
        json.dumps(relatorio, indent=2, ensure_ascii=False) + "\n", encoding="utf-8"
    )
    os.replace(temporario, destino)
    return destino


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        description="Registra um relatorio de evidencia do Setup a partir de um teste real"
    )
    parser.add_argument("--commit", required=True)
    parser.add_argument("--matriz", required=True)
    parser.add_argument("--artefatos", required=True)
    parser.add_argument("--saida", required=True)
    parser.add_argument("--tipo", required=True)
    parser.add_argument("--plataforma", default=None)
    parser.add_argument("--status", required=True)
    parser.add_argument("--artefato", action="append", default=[])
    parser.add_argument("--cobertura", default="")
    parser.add_argument("--detalhe", default="")
    args = parser.parse_args(argv)

    try:
        relatorio = montar_relatorio(
            commit=args.commit,
            tipo=args.tipo,
            plataforma=args.plataforma,
            status=args.status,
            artefatos=args.artefato,
            cobertura=_listar(args.cobertura),
            detalhe=args.detalhe or None,
            matriz=args.matriz,
            diretorio_artefatos=args.artefatos,
        )
    except ErroEvidencia as exc:
        print(f"erro: {exc}", file=sys.stderr)
        # Matriz/diretorio ilegiveis = ambiente incompleto (2); entrada que nao
        # sustenta evidencia = 1. O texto distingue os dois casos.
        ambiente = "matriz" in str(exc) and "ilegivel" in str(exc)
        return 2 if ambiente else 1

    destino = gravar(relatorio, args.saida)
    execucao = relatorio["execucoes"][0]
    print(
        f"ok: {destino} ({execucao['tipo']} em {relatorio['plataforma'] or 'geral'}: "
        f"{execucao['status']})"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
