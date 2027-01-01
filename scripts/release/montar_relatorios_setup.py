#!/usr/bin/env python3
"""Monta o diretorio de relatorios do Setup que o corte 0.6.0 consome (#2096).

O `release.yml` le os relatorios vivos do ref `evidencias/setup`
(`relatorios-do-setup/v<versao>/*.json`) e o `setup_evidence.py` recusa o corte
quando falta a cobertura que `release-setup/matriz-v0.6.0.json` exige. Montar
esse diretorio era passo manual e um coletor descartavel exigia 11 chaves fixas:
faltavam `modalidades` e `canais`, entao o conjunto passava na conferencia local
e reprovava so no job `release` — com a tag ja empurrada.

Este script junta duas fontes num diretorio unico e amarra cada arquivo ao SHA:

- `--artefatos`: artifacts baixados do run do `desktop.yml` no SHA candidato
  (`gh run download <id> -D <dir>`), que trazem os relatorios por plataforma;
- `--manuais`: relatorios gerais regravados no SHA candidato pelo emissor
  (`setup_evidencia_executada.py` para `idiomas`/`retomada`, e o emissor de
  `modalidades`/`canais`), porque esses nao saem do CI.

Regras (fail-closed — nada e escrito quando algo reprova):

- a lista exigida e' `CHAVES_PLATAFORMA` (amarrada ao `desktop.yml` pelo teste)
  mais as evidencias gerais da matriz versionada; encurtar a matriz aqui ou
  la' nao pode reduzir a conferencia em silencio;
- todo relatorio tem de ser deste commit e ter todas as execucoes `success`;
- a cobertura cobrada e' a da promessa versionada
  (`release-setup/promessas-v0.6.0.json`, ou `--promessas`): item prometido
  fora da cobertura reprova (`PROMESSA_NAO_COBERTA`/`PROMESSA_SO_SIMULADA`);
  `canais` exige `execucao: real`, e `modalidades`/`canais` sem o campo
  `execucao` reprovam (`EVIDENCIA_NATUREZA_AUSENTE`) — a mesma regra do
  portao, para o conjunto nao reprovar so no job `release` com a tag gasta;
- duas copias do mesmo arquivo reprovam: nao ha como saber qual o portao le';
- evidencia com promessa pode vir num arquivo por item (`modalidades-local.json`
  e `modalidades-online.json`, como o `setup_modalidades.py` grava). A soma
  segue o `setup_evidence.py`: item repetido, natureza de execucao divergente
  ou duas execucoes no mesmo arquivo reprovam;
- o destino e' recriado do zero, entao nao pode se sobrepor as entradas nem
  ter arquivo que este script nao grava.

Uso:
    python3 scripts/release/montar_relatorios_setup.py \\
        --artefatos <dir-do-run> --manuais <dir-dos-gerais> \\
        --commit <sha40> --destino <dir> [--matriz release-setup/matriz-v0.6.0.json] \\
        [--promessas release-setup/promessas-v0.6.0.json]

Saida 0 = diretorio montado com a lista inteira; 1 = recusou (nada escrito);
2 = uso/ambiente invalido.
"""

from __future__ import annotations

import argparse
import json
import shutil
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from setup_gate import (  # noqa: E402
    EVIDENCIAS_COM_NATUREZA,
    EVIDENCIAS_COM_PROMESSA,
    EVIDENCIAS_SO_DE_EXECUCAO_REAL,
    ITENS_SO_DE_EXECUCAO_REAL,
    NATUREZA_REAL,
    NATUREZAS_EXECUCAO,
    carregar_promessas_contrato,
)

RAIZ_REPO = Path(__file__).resolve().parents[2]
MATRIZ_PADRAO = RAIZ_REPO / "release-setup" / "matriz-v0.6.0.json"
# A promessa versionada e' o que o portao le no corte. Sem cobrar a mesma
# cobertura aqui, um conjunto com `modalidades` so em `local` ou `canais` so
# simulado passava no montador e reprovava so no job release, com a tag gasta.
PROMESSAS_PADRAO = RAIZ_REPO / "release-setup" / "promessas-v0.6.0.json"

# Relatorios por plataforma: cada um e' gravado por um job do `desktop.yml`
# (`--saida relatorios-do-setup/v0.6.0/<chave>.json`). A tabela e' duplicada
# la' porque o workflow nao importa Python; o teste
# `test_montar_relatorios_setup.py` reprova quando os dois lados divergem.
CHAVES_PLATAFORMA = (
    "linux-atualizacao",
    "linux-instalacao-limpa",
    "windows-atualizacao",
    "windows-instalacao-limpa",
    "windows-msi",
    "macos-atualizacao",
    "macos-instalacao-limpa",
    "macos-intel-atualizacao",
    "macos-intel-instalacao-limpa",
)

# Prefixo do nome do relatorio -> plataforma da matriz. O macOS Intel tem
# relatorio proprio porque e' outra arquitetura, nao outra plataforma.
PREFIXO_PLATAFORMA = {
    "linux": "linux",
    "windows": "windows",
    "macos": "macos",
    "macos-intel": "macos",
}


def chaves_exigidas(matriz: object) -> list[str]:
    """Lista os relatorios que o corte consome, conferida contra a matriz.

    A matriz versionada e' quem declara o escopo prometido; sem ela a lista de
    relatorios seria um numero fixo no script, que encolhe o escopo sem
    decisao registrada. Levanta `ValueError` quando a matriz nao permite
    derivar a lista (ausente, de outro formato, sem gerais ou sem plataformas).
    """
    if not isinstance(matriz, dict):
        raise ValueError("matriz do Setup nao e' um objeto JSON")
    evidencias = matriz.get("evidencias")
    if not isinstance(evidencias, dict):
        raise ValueError("matriz sem bloco 'evidencias'")
    gerais = evidencias.get("gerais")
    por_plataforma = evidencias.get("por_plataforma")
    if not isinstance(gerais, list) or not gerais:
        raise ValueError("matriz sem evidencias gerais")
    if not isinstance(por_plataforma, list) or not por_plataforma:
        raise ValueError("matriz sem evidencias por plataforma")
    for lista, rotulo in ((gerais, "gerais"), (por_plataforma, "por_plataforma")):
        for item in lista:
            if not isinstance(item, str) or not item:
                raise ValueError(f"evidencia {rotulo} invalida: {item!r}")

    formatos = matriz.get("formatos")
    if not isinstance(formatos, list) or not formatos:
        raise ValueError("matriz sem lista de formatos")
    plataformas: set[str] = set()
    formatos_por_plataforma: dict[str, set[str]] = {}
    for entrada in formatos:
        if not isinstance(entrada, dict):
            raise ValueError(f"entrada de formato invalida: {entrada!r}")
        plataforma = entrada.get("plataforma")
        if not isinstance(plataforma, str) or not plataforma:
            raise ValueError(f"entrada sem plataforma: {entrada!r}")
        plataformas.add(plataforma)
        formatos_por_plataforma.setdefault(plataforma, set()).update(
            str(f) for f in entrada.get("formatos") or []
        )

    chaves: list[str] = []
    for chave in CHAVES_PLATAFORMA:
        # Prefixo mais longo primeiro: 'macos-intel' nao pode ser lido como
        # plataforma 'macos' com sufixo 'intel-...'.
        for prefixo in sorted(PREFIXO_PLATAFORMA, key=len, reverse=True):
            if chave.startswith(f"{prefixo}-"):
                sufixo = chave[len(prefixo) + 1:]
                plataforma = PREFIXO_PLATAFORMA[prefixo]
                break
        else:
            raise ValueError(f"relatorio '{chave}' sem plataforma conhecida")
        if plataforma not in plataformas:
            raise ValueError(
                f"relatorio '{chave}': plataforma '{plataforma}' nao esta na matriz"
            )
        if sufixo not in por_plataforma and sufixo not in formatos_por_plataforma.get(
            plataforma, set()
        ):
            raise ValueError(
                f"relatorio '{chave}': '{sufixo}' nao e' evidencia nem formato "
                f"prometido para '{plataforma}'"
            )
        chaves.append(chave)
    chaves.extend(gerais)
    return chaves


def _parece_relatorio(dados: object) -> bool:
    return (
        isinstance(dados, dict)
        and isinstance(dados.get("commit"), str)
        and isinstance(dados.get("execucoes"), list)
    )


def nomes_de_relatorio(exigidas: list[str], promessas: dict) -> dict[str, str]:
    """Nome de arquivo aceito (sem `.json`) -> chave da evidencia que ele prova.

    Alem de `<chave>`, evidencia com promessa aceita `<chave>-<item>`: o
    `setup_modalidades.py` roda um modo por invocacao e nenhum emissor grava os
    dois juntos. So item prometido vira nome aceito.
    """
    nomes = {chave: chave for chave in exigidas}
    for chave in EVIDENCIAS_COM_PROMESSA:
        if chave in nomes:
            nomes.update({f"{chave}-{item}": chave for item in promessas.get(chave) or []})
    return nomes


def _candidatos(raiz: Path, nomes: dict[str, str]) -> dict[str, list[tuple[Path, dict]]]:
    por_chave: dict[str, list[tuple[Path, dict]]] = {c: [] for c in nomes.values()}
    for caminho in sorted(raiz.rglob("*.json")):
        chave = nomes.get(caminho.stem)
        if chave is None:
            continue
        try:
            dados = json.loads(caminho.read_text(encoding="utf-8"))
        except (OSError, json.JSONDecodeError, UnicodeDecodeError):
            por_chave[chave].append((caminho, {"_ilegivel": True}))
            continue
        if not _parece_relatorio(dados):
            continue
        por_chave[chave].append((caminho, dados))
    return por_chave


def conferir_cobertura(chave: str, dados: dict, promessas: dict) -> list[str]:
    """Mesma regra de cobertura do portao, aplicada antes de montar o conjunto.

    O portao (`setup_gate.py`) reprova `PROMESSA_NAO_COBERTA` /
    `PROMESSA_SO_SIMULADA` / `EVIDENCIA_NATUREZA_AUSENTE` lendo a promessa
    versionada. Repetir aqui evita que o coletor aceite um diretorio completo
    que o job `release` recusaria depois da tag.
    """
    if chave not in EVIDENCIAS_COM_PROMESSA:
        return []
    prometido = {str(item) for item in (promessas.get(chave) or [])}
    if not prometido:
        return [
            f"PROMESSA_AUSENTE {chave}: promessa ausente ou vazia nao desliga a "
            "checagem de cobertura"
        ]
    problemas: list[str] = []
    coberto: set[str] = set()
    so_simulado: set[str] = set()
    for ex in dados.get("execucoes") or []:
        itens = {str(item) for item in (ex.get("cobertura") or [])}
        if chave in EVIDENCIAS_COM_NATUREZA:
            natureza = ex.get("execucao")
            if natureza is None:
                problemas.append(
                    f"EVIDENCIA_NATUREZA_AUSENTE {chave}: sem campo 'execucao' "
                    "('real' ou 'simulado'); ausencia nao vale como execucao real"
                )
            elif natureza not in NATUREZAS_EXECUCAO:
                problemas.append(
                    f"EVIDENCIA_NATUREZA_INVALIDA {chave}: execucao '{natureza}' "
                    f"fora do contrato ({'|'.join(NATUREZAS_EXECUCAO)})"
                )
            if natureza != NATUREZA_REAL:
                if chave in EVIDENCIAS_SO_DE_EXECUCAO_REAL:
                    so_simulado.update(itens)
                    continue
                bloqueados = {
                    item for item in itens
                    if (chave, item) in ITENS_SO_DE_EXECUCAO_REAL
                }
                so_simulado.update(bloqueados)
                itens -= bloqueados
        coberto.update(itens)
    faltando = prometido - coberto
    if faltando:
        reais = faltando - so_simulado
        if reais:
            problemas.append(
                f"PROMESSA_NAO_COBERTA {chave}: {', '.join(sorted(reais))}"
            )
        simulados = faltando & so_simulado
        if simulados:
            problemas.append(
                f"PROMESSA_SO_SIMULADA {chave}: {', '.join(sorted(simulados))}"
            )
    return problemas


def conferir_soma(chave: str, fontes: list[tuple[Path, dict]]) -> list[str]:
    """Recusa as somas de evidencia geral que o `setup_evidence.py` recusaria."""
    if chave not in EVIDENCIAS_COM_PROMESSA:
        return []
    problemas: list[str] = []
    coberto: set[str] = set()
    naturezas: set[str] = set()
    for origem, dados in fontes:
        execucoes = dados["execucoes"]
        if len(execucoes) > 1:
            problemas.append(
                f"EXECUCAO_REPETIDA {chave}: {len(execucoes)} execucoes num arquivo so "
                f"({origem}); use um arquivo por item"
            )
            continue
        itens = {str(item) for item in execucoes[0].get("cobertura") or []}
        if coberto & itens:
            problemas.append(
                f"COBERTURA_REPETIDA {chave}: {', '.join(sorted(coberto & itens))} "
                f"em mais de um relatorio ({origem})"
            )
        coberto |= itens
        naturezas.add(str(execucoes[0].get("execucao")))
    if len(naturezas) > 1:
        problemas.append(f"NATUREZA_DIVERGENTE {chave}: {', '.join(sorted(naturezas))}")
    return problemas


def montar(
    artefatos: Path,
    manuais: Path,
    commit: str,
    destino: Path,
    matriz: object,
    promessas: dict | None = None,
) -> tuple[dict[str, list[tuple[Path, str]]], list[str]]:
    """Escolhe os arquivos que provam cada chave exigida.

    Devolve `(aceitos, problemas)`: `aceitos` mapeia chave -> [(origem, fonte)]
    com fonte 'artefatos'|'manuais'. Com qualquer problema, `aceitos` volta
    vazio e nada e' escrito: diretorio parcial no ref e' pior que ausente,
    porque o corte o leria como conjunto completo.
    """
    promessas = promessas or {}
    exigidas = chaves_exigidas(matriz)
    nomes = nomes_de_relatorio(exigidas, promessas)
    problemas: list[str] = []
    por_chave = _candidatos(artefatos, nomes)
    for chave, lista in _candidatos(manuais, nomes).items():
        por_chave[chave].extend(lista)

    aceitos: dict[str, list[tuple[Path, str]]] = {}
    for chave in exigidas:
        lista = por_chave[chave]
        if not lista:
            problemas.append(f"AUSENTE {chave}")
            continue
        por_nome: dict[str, list[Path]] = {}
        for origem, _ in lista:
            por_nome.setdefault(origem.stem, []).append(origem)
        de_chave = [
            f"DUPLICADO {nome}: {', '.join(map(str, copias))} — escolha um relatorio"
            for nome, copias in por_nome.items()
            if len(copias) > 1
        ]
        if not de_chave:
            for origem, dados in lista:
                motivo = _conferir_relatorio(chave, origem, dados, commit)
                if motivo:
                    de_chave.append(motivo)
        if not de_chave:
            juntos = {"execucoes": [ex for _, dados in lista for ex in dados["execucoes"]]}
            de_chave = conferir_soma(chave, lista) + conferir_cobertura(
                chave, juntos, promessas
            )
        if de_chave:
            problemas.extend(de_chave)
            continue
        aceitos[chave] = [
            (origem, "artefatos" if artefatos in origem.parents else "manuais")
            for origem, _ in lista
        ]

    if problemas:
        return {}, problemas
    return aceitos, []


def _conferir_relatorio(chave: str, origem: Path, dados: dict, commit: str) -> str | None:
    """Motivo para recusar um arquivo isolado, ou `None`."""
    if dados.get("_ilegivel"):
        return f"ILEGIVEL {chave}: {origem}"
    if str(dados.get("commit")) != commit:
        return (
            f"OUTRO_COMMIT {chave}: {str(dados.get('commit'))[:12]} != {commit[:12]}"
            f" ({origem})"
        )
    status = [str(ex.get("status")) for ex in dados.get("execucoes") or []]
    if not status or any(v != "success" for v in status):
        return f"STATUS_NAO_SUCCESS {chave}: {status} ({origem})"
    return None


def conferir_destino(destino: Path, entradas: list[Path], exigidas: list[str]) -> str | None:
    """Motivo para nao recriar `destino`, ou `None` se for seguro.

    O destino e' apagado e refeito para nao sobrar relatorio velho. Por isso so
    serve um diretorio que nao toque as entradas e que, se ja existir, tenha
    apenas relatorios que este script grava.
    """
    real = destino.resolve()
    for entrada in entradas:
        outra = entrada.resolve()
        if real == outra or real in outra.parents or outra in real.parents:
            return f"--destino {destino} se sobrepoe a entrada {entrada}"
    if destino.is_symlink():
        return f"--destino {destino} e' link simbolico"
    if not destino.exists():
        return None
    if not destino.is_dir():
        return f"--destino {destino} existe e nao e' diretorio"
    conhecidos = {f"{chave}.json" for chave in exigidas}
    alheios = sorted(
        p.name for p in destino.iterdir() if p.name not in conhecidos or not p.is_file()
    )
    if alheios:
        return f"--destino {destino} tem conteudo que nao e' relatorio: {alheios[0]}"
    return None


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(
        description="Monta o diretorio de relatorios do Setup amarrado ao SHA"
    )
    ap.add_argument("--artefatos", required=True)
    ap.add_argument("--manuais", required=True)
    ap.add_argument("--commit", required=True)
    ap.add_argument("--destino", required=True)
    ap.add_argument("--matriz", default=str(MATRIZ_PADRAO))
    ap.add_argument(
        "--promessas",
        default=None,
        help="promessa versionada do contrato (default: release-setup/promessas-v0.6.0.json)",
    )
    args = ap.parse_args(argv)

    if len(args.commit) != 40 or any(c not in "0123456789abcdef" for c in args.commit):
        print(f"commit nao e' SHA inteiro de 40 hex: {args.commit!r}", file=sys.stderr)
        return 2
    for rotulo, valor in (("artefatos", args.artefatos), ("manuais", args.manuais)):
        if not Path(valor).is_dir():
            print(f"--{rotulo} nao e' diretorio: {valor}", file=sys.stderr)
            return 2
    try:
        matriz = json.loads(Path(args.matriz).read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError, UnicodeDecodeError) as exc:
        print(f"matriz ilegivel '{args.matriz}': {exc}", file=sys.stderr)
        return 2

    caminho_promessas = (
        str(PROMESSAS_PADRAO) if args.promessas is None else args.promessas
    )
    promessas, erro_promessas = carregar_promessas_contrato(caminho_promessas)
    if erro_promessas is not None or promessas is None:
        falhas = erro_promessas.falhas if erro_promessas is not None else []
        for f in falhas:
            print(f"promessas RECUSADAS: {f.codigo}: {f.detalhe}", file=sys.stderr)
        if not falhas:
            print("promessas RECUSADAS: contrato nao carregado", file=sys.stderr)
        return 2

    try:
        motivo = conferir_destino(
            Path(args.destino),
            [Path(args.artefatos), Path(args.manuais)],
            list(nomes_de_relatorio(chaves_exigidas(matriz), promessas)),
        )
        if motivo:
            print(f"{motivo}; nada foi escrito nem apagado", file=sys.stderr)
            return 2
        aceitos, problemas = montar(
            Path(args.artefatos), Path(args.manuais), args.commit,
            Path(args.destino), matriz, promessas=promessas,
        )
    except ValueError as exc:
        print(f"matriz RECUSADA: {exc}", file=sys.stderr)
        return 2

    exigidas = chaves_exigidas(matriz)
    print(f"commit={args.commit} exigidas={len(exigidas)} aceitas={len(aceitos)}")
    for problema in problemas:
        print(f"  {problema}")
    if problemas:
        print("RECUSADO: nada foi escrito")
        return 1

    destino = Path(args.destino)
    if destino.exists():
        shutil.rmtree(destino)
    destino.mkdir(parents=True)
    escolhidos = [par for chave in exigidas for par in aceitos[chave]]
    for origem, fonte in escolhidos:
        shutil.copyfile(origem, destino / origem.name)
        print(f"  {origem.stem} <- {fonte}: {origem}")
    copiados = sorted(p.name for p in destino.glob("*.json"))
    if len(copiados) != len(escolhidos):
        print(f"erro: destino tem {len(copiados)} arquivos, esperado {len(escolhidos)}")
        return 1
    print(f"montados={len(copiados)} em {destino}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
