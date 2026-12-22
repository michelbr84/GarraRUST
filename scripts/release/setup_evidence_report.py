#!/usr/bin/env python3
"""Registra um relatorio de evidencia do Setup (#2096, S13).

`setup_evidence.py` compoe `evidencias-<versao>.json` a partir de relatorios
por plataforma, mas quem executa o teste de aceite nao tem como produzir esse
relatorio sem editar JSON a mao — e JSON escrito a mao nao mede hash, nao
valida o tipo contra a matriz e aceita citar artefato que nunca existiu.

Este emissor e o lado do testador:

    python3 scripts/release/setup_evidence_report.py \\
        --commit <sha40> --matriz release-setup/matriz-v0.6.0.json \\
        --artefatos release-setup/artefatos --saida relatorios-do-setup/v0.6.0/windows.json \\
        --tipo instalacao-limpa --plataforma windows --status success \\
        --artefato Garra_0.6.0_x64-setup.exe --artefato Garra_0.6.0_x64_en-US.msi \\
        --detalhe "VM limpa Windows 11"

Regras (falham ANTES de gravar, para nao deixar relatorio parcial):
* `--commit` tem de ser o SHA inteiro de 40 hex minusculos;
* `--tipo` tem de pertencer a matriz — evidencias por plataforma exigem
  `--plataforma`, evidencias gerais nao a aceitam;
* `--plataforma` tem de listar formato na matriz;
* evidencia por plataforma exige ao menos um `--artefato`, pelo nome simples de
  um arquivo do diretorio encenado — a mesma regra do gerador, sem caminho,
  `..` nem symlink (o hash e medido depois, do arquivo, nunca do relatorio);
* `--saida` termina em `.json` (o gerador so le esse sufixo) e nao sobrescreve
  relatorio existente sem `--forcar`: uma falha ja gravada nao some calada;
* `idiomas`/`modalidades`/`canais`/`retomada` exigem `--cobertura` nao vazia;
  `canais` e `modalidades` exigem `--execucao real|simulado` (a ausencia nao
  vale como execucao real; `cloud` so fecha a promessa com execucao real):
* `--status` registra o resultado REAL (`success`, `failure`, `skipped`): o
  emissor grava a falha como falha e e o gerador/portao que reprova. Inventar
  sucesso aqui e a unica coisa que o script nao permite.

Saida 0 com o arquivo escrito; 1 quando a entrada nao sustenta a evidencia
(nada e gravado); 2 quando o ambiente de entrada (matriz ou diretorio de
artefatos) nao pode ser lido.
"""

from __future__ import annotations

import argparse
import json
import os
import socket
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from setup_evidence import (  # noqa: E402
    COMMIT_RE,
    NATUREZAS_EXECUCAO,
    TIPOS_COM_COBERTURA,
    TIPOS_COM_NATUREZA,
    ErroEvidencia,
    _carregar_matriz,
    _plataformas,
    artefato_no_staging,
    validar_proveniencia,
)

STATUS_REGISTRAVEIS = ("success", "failure", "skipped")


def montar_proveniencia(
    commit: str,
    *,
    operador: str | None = None,
    ambiente: dict[str, str] | None = None,
    maquina: str | None = None,
) -> dict:
    """Proveniencia de execucao do relatorio: run/job do Actions ou operador.

    Sem ela o relatorio e so JSON com `status: success`. No Actions o run vem
    do ambiente e o `GITHUB_SHA` tem de ser o commit testado — relatorio
    emitido de outro checkout nao prova este candidato.
    """
    env = os.environ if ambiente is None else ambiente
    if env.get("GITHUB_RUN_ID"):
        if str(env.get("GITHUB_SHA", "")) != commit:
            raise ErroEvidencia(
                "relatorio emitido no Actions de outro checkout: GITHUB_SHA "
                "difere do --commit; evidencia de outro SHA nao prova este candidato"
            )
        prov: dict = {
            "origem": "actions",
            "commit": commit,
            "run_id": str(env.get("GITHUB_RUN_ID", "")),
            "run_attempt": str(env.get("GITHUB_RUN_ATTEMPT", "")),
            "job": str(env.get("GITHUB_JOB", "")),
            "workflow_ref": str(env.get("GITHUB_WORKFLOW_REF", "")),
            "runner": {
                "nome": str(env.get("RUNNER_NAME", "")),
                "os": str(env.get("RUNNER_OS", "")),
                "arch": str(env.get("RUNNER_ARCH", "")),
            },
        }
    else:
        quem = (operador or env.get("USER") or env.get("USERNAME") or "").strip()
        prov = {
            "origem": "manual",
            "commit": commit,
            "operador": quem,
            "maquina": str(maquina if maquina is not None else socket.gethostname()),
        }
    motivo = validar_proveniencia(prov, commit=commit)
    if motivo:
        raise ErroEvidencia(motivo)
    return prov


class ErroAmbiente(ErroEvidencia):
    """Matriz ou diretorio de artefatos ilegivel: saida 2, nao 1."""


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
    execucao_natureza: str | None = None,
    operador: str | None = None,
    ambiente: dict[str, str] | None = None,
    maquina: str | None = None,
) -> dict:
    """Valida a entrada e devolve o relatorio pronto para gravar."""
    commit = str(commit or "")
    if not COMMIT_RE.match(commit):
        raise ErroEvidencia(
            "commit informado nao e SHA inteiro de 40 hex minusculos; "
            "evidencia de sha curto nao amarra o candidato"
        )
    try:
        dados_matriz = _carregar_matriz(matriz)
    except ErroEvidencia as exc:
        raise ErroAmbiente(str(exc)) from None
    # `--plataforma ""` e ausencia de plataforma; gravar "" faria o gerador
    # recusar o relatorio depois.
    plataforma = plataforma or None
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
        raise ErroAmbiente(f"diretorio de artefatos '{diretorio.name}' nao existe")

    if plataforma:
        if not artefatos:
            raise ErroEvidencia(
                f"{tipo} em '{plataforma}' sem artefato testado; "
                "evidencia por plataforma precisa citar o pacote"
            )
        for nome in artefatos:
            artefato_no_staging(nome, diretorio)
    elif artefatos:
        raise ErroEvidencia(
            "evidencia geral nao cita artefato de plataforma; "
            "rode o teste por plataforma para amarrar o pacote"
        )

    if tipo in TIPOS_COM_COBERTURA and not cobertura:
        raise ErroEvidencia(
            f"'{tipo}' sem cobertura; promessa sem cobertura declarada nao e evidencia"
        )

    natureza = (execucao_natureza or "").strip()
    if natureza and natureza not in NATUREZAS_EXECUCAO:
        raise ErroEvidencia(
            f"execucao '{natureza}' fora do contrato (use: "
            f"{'|'.join(NATUREZAS_EXECUCAO)})"
        )
    if tipo in TIPOS_COM_NATUREZA and not natureza:
        raise ErroEvidencia(
            f"'{tipo}' exige --execucao real|simulado; a ausencia nao vale como "
            "execucao real"
        )

    execucao: dict = {"tipo": tipo, "status": status, "artefatos": list(artefatos)}
    if cobertura:
        execucao["cobertura"] = list(cobertura)
    if natureza:
        execucao["execucao"] = natureza
    if detalhe:
        execucao["detalhe"] = detalhe
    prov = montar_proveniencia(
        commit, operador=operador, ambiente=ambiente, maquina=maquina
    )
    return {
        "commit": commit,
        "plataforma": plataforma,
        "proveniencia_execucao": prov,
        "execucoes": [execucao],
    }


def conferir_saida(saida: Path | str, *, forcar: bool = False) -> Path:
    destino = Path(saida)
    if destino.suffix != ".json":
        raise ErroEvidencia(
            f"saida '{destino.name}' nao termina em .json; o gerador so le "
            "relatorios .json e este sumiria sem aviso"
        )
    if destino.exists() and not forcar:
        raise ErroEvidencia(
            f"saida '{destino.name}' ja existe; use --forcar para substituir "
            "o relatorio gravado"
        )
    return destino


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
    parser.add_argument(
        "--operador",
        default=None,
        help="quem executou o teste manual (default: usuario do ambiente)",
    )
    parser.add_argument(
        "--execucao",
        default="",
        help="natureza da execucao (real|simulado); obrigatoria para canais e modalidades",
    )
    parser.add_argument(
        "--forcar",
        action="store_true",
        help="substitui um relatorio que ja existe em --saida",
    )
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
            execucao_natureza=args.execucao,
            operador=args.operador,
        )
        conferir_saida(args.saida, forcar=args.forcar)
    except ErroAmbiente as exc:
        # Matriz/diretorio ilegiveis = ambiente incompleto.
        print(f"erro: {exc}", file=sys.stderr)
        return 2
    except ErroEvidencia as exc:
        # Entrada que nao sustenta a evidencia.
        print(f"erro: {exc}", file=sys.stderr)
        return 1

    destino = gravar(relatorio, args.saida)
    execucao = relatorio["execucoes"][0]
    print(
        f"ok: {destino} ({execucao['tipo']} em {relatorio['plataforma'] or 'geral'}: "
        f"{execucao['status']})"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
