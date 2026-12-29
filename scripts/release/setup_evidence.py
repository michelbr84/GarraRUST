#!/usr/bin/env python3
"""Gera as evidencias do Setup a partir dos relatorios do proprio run (#2096, S13).

O passo *Generate Setup evidence manifest* do `release.yml` passava
`--evidencias "release-setup/evidencias-${VERSION}.json"`, mas nenhum script
produzia esse arquivo — e um arquivo versionado no commit do tag nao pode
carregar o SHA dele mesmo (autorreferencia): qualquer SHA anterior e recusado
por `setup_manifest._validar_evidencias` e a 0.6.0 aborta antes do portao.

Este script compoe o arquivo DENTRO do run. Cada job de teste publica um
relatorio JSON no formato::

    {"commit": "<sha40>", "plataforma": "windows" | "linux" | "macos" | null,
     "execucoes": [
        {"tipo": "instalacao-limpa", "status": "success",
         "artefatos": ["Garra_0.6.0_x64-setup.exe", "Garra_0.6.0_x64_en-US.msi"],
         "detalhe": "..."}
     ]}

Este coletor mede o sha256 dos pacotes no diretorio encenado e monta as
entradas que o manifesto rele e o portao avalia. Nada e inventado:
* `commit` de cada relatorio tem de ser o SHA pedido (evidencia de outro commit
  nao prova este candidato);
* `status` so passa com `success` — `skipped`, `failure` e ausencia reprovam;
* artefato citado que nao esta no staging reprova (o hash vem do arquivo, nunca
  do relatorio);
* tipo fora da matriz, duplicata de (tipo, plataforma), cobertura vazia em
  idiomas/modalidades/canais, `canais`/`modalidades` sem `execucao` (ou valor
  fora de real|simulado), plataforma exigida sem relatorio e diretorio de
  relatorios vazio (ou com JSON ilegivel) reprovam em vez de gerar conjunto
  parcial.

Uso::

    python3 scripts/release/setup_evidence.py \\
        --relatorios relatorios-do-setup/v0.6.0 --commit <sha40> \\
        --artefatos release-setup/artefatos \\
        --matriz release-setup/matriz-v0.6.0.json \\
        --saida release-setup/evidencias-0.6.0.json

Saida 0 com o arquivo escrito (JSON lista, o mesmo formato que
`setup_manifest.py --evidencias` le); 1 quando a entrada nao sustenta as
evidencias; 2 quando o ambiente de entrada nao pode ser lido (diretorio ou SHA).
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import sys
from pathlib import Path

MATRIZ_PADRAO = Path(__file__).resolve().parents[2] / "release-setup" / "matriz-v0.6.0.json"
COMMIT_RE = re.compile(r"^[0-9a-f]{40}$")
STATUS_EXECUTADO = {"success"}
# Tipos gerais que declaram promessa em `promessas-v<versao>.json`; sem
# `cobertura` eles nao provam nada e o portao reprova a promessa por cima.
TIPOS_COM_COBERTURA = ("idiomas", "modalidades", "canais", "retomada")

ORIGENS_PROVENIENCIA = ("actions", "manual")


def validar_proveniencia(prov: object, *, commit: str) -> str | None:
    """Motivo da reprovacao da proveniencia de execucao, ou None se vale.

    A proveniencia do ARTEFATO (ateste de build) nao responde *quem executou*
    o teste de aceite. Sem este bloco um relatorio e so JSON com `status:
    success`: nenhum run/job/operador real esta amarrado a ele.
    """
    if not isinstance(prov, dict):
        return "sem bloco 'proveniencia_execucao' do teste que gerou a evidencia"
    origem = prov.get("origem")
    if origem not in ORIGENS_PROVENIENCIA:
        return f"origem de execucao '{origem}' fora do contrato (use: {'|'.join(ORIGENS_PROVENIENCIA)})"
    if str(prov.get("commit", "")) != commit:
        return "proveniencia de execucao de outro commit; evidencia de outro SHA nao prova este candidato"
    if origem == "actions":
        run_id = str(prov.get("run_id", ""))
        if not run_id.isdigit():
            return "proveniencia actions com run_id invalido (esperado o id numerico do run)"
        tentativa = str(prov.get("run_attempt", ""))
        if not tentativa.isdigit() or int(tentativa) < 1:
            return "proveniencia actions com run_attempt invalido"
        for campo in ("job", "workflow_ref"):
            valor = prov.get(campo)
            if not isinstance(valor, str) or not valor.strip():
                return f"proveniencia actions sem '{campo}'"
        workflow = str(prov.get("workflow_ref"))
        if ".github/workflows/" not in workflow:
            return "workflow_ref nao aponta um workflow do repositorio"
        runner = prov.get("runner")
        if (
            not isinstance(runner, dict)
            or not str(runner.get("nome") or "").strip()
            or not str(runner.get("os") or "").strip()
        ):
            return "proveniencia actions sem runner (nome/os)"
    else:
        for campo in ("operador", "maquina"):
            valor = prov.get(campo)
            if not isinstance(valor, str) or not valor.strip():
                return f"proveniencia manual sem '{campo}'"
    return None

# `canais` promete comunicacao externa real (plano 0368 §9): o relatorio precisa
# declarar se a execucao foi `real` ou `simulado`, e o portao so aceita `real`
# como cobertura da promessa. `modalidades` declara a mesma natureza porque a
# promessa Cloud nao fecha com link ou mock (plano §4: "link ou mock nao fecha
# #2090"): ausencia nao pode ser presumida real.
TIPOS_COM_NATUREZA = ("canais", "modalidades")
NATUREZAS_EXECUCAO = ("real", "simulado")


class ErroEvidencia(Exception):
    """A entrada nao sustenta as evidencias; nada e usado rio abaixo."""


def _sha256(caminho: Path) -> str:
    h = hashlib.sha256()
    with caminho.open("rb") as fh:
        for bloco in iter(lambda: fh.read(1 << 20), b""):
            h.update(bloco)
    return h.hexdigest()


def _carregar_matriz(origem: Path | str | None) -> dict:
    caminho = Path(origem) if origem is not None else MATRIZ_PADRAO
    try:
        dados = json.loads(caminho.read_text(encoding="utf-8"))
    except OSError as exc:
        raise ErroEvidencia(f"matriz '{caminho.name}' ilegivel: {exc.strerror}") from None
    except UnicodeDecodeError:
        raise ErroEvidencia(f"matriz '{caminho.name}' nao e UTF-8") from None
    except json.JSONDecodeError as exc:
        raise ErroEvidencia(f"matriz '{caminho.name}' nao e JSON: {exc.msg}") from None
    evidencias = dados.get("evidencias") if isinstance(dados, dict) else None
    if (
        not isinstance(evidencias, dict)
        or not isinstance(evidencias.get("por_plataforma"), list)
        or not isinstance(evidencias.get("gerais"), list)
        or not isinstance(dados.get("formatos"), list)
    ):
        raise ErroEvidencia(f"matriz '{caminho.name}' sem lista de evidencias exigidas")
    return dados


def _plataformas(matriz: dict) -> list[str]:
    saida: list[str] = []
    for entrada in matriz.get("formatos") or []:
        plataforma = entrada.get("plataforma") if isinstance(entrada, dict) else None
        if isinstance(plataforma, str) and plataforma not in saida:
            saida.append(plataforma)
    if not saida:
        raise ErroEvidencia("matriz nao lista nenhuma plataforma com formato")
    return saida


def _listar_relatorios(relatorios: Path) -> list[Path]:
    if not relatorios.is_dir():
        raise ErroEvidencia(f"diretorio de relatorios '{relatorios.name}' nao existe")
    arquivos = sorted(p for p in relatorios.iterdir() if p.is_file() and p.suffix == ".json")
    if not arquivos:
        raise ErroEvidencia(
            "nenhum relatorio na pasta: evidencia vazia nao prova execucao"
        )
    return arquivos


def _ler_relatorio(caminho: Path) -> dict:
    try:
        dados = json.loads(caminho.read_text(encoding="utf-8"))
    except OSError as exc:
        raise ErroEvidencia(f"relatorio '{caminho.name}' ilegivel: {exc.strerror}") from None
    except UnicodeDecodeError:
        raise ErroEvidencia(f"relatorio '{caminho.name}' nao e UTF-8") from None
    except json.JSONDecodeError as exc:
        raise ErroEvidencia(f"relatorio '{caminho.name}' nao e JSON: {exc.msg}") from None
    if not isinstance(dados, dict):
        raise ErroEvidencia(f"relatorio '{caminho.name}' nao e um objeto JSON")
    return dados


def artefato_no_staging(nome: object, artefatos: Path) -> Path:
    """Caminho do artefato citado, ou `ErroEvidencia` se ele nao e do staging.

    Regra unica de quem cita (emissor) e de quem mede (gerador): o nome e dado,
    entao so vale o nome simples de um arquivo do proprio staging. Caminho
    absoluto, `..` ou subdiretorio fariam medir (e publicar o hash de) um
    arquivo de fora do diretorio.
    """
    if not isinstance(nome, str) or not nome:
        raise ErroEvidencia("nome de artefato invalido")
    if (
        nome in (".", "..")
        or "/" in nome
        or "\\" in nome
        or Path(nome).is_absolute()
        or Path(nome).name != nome
    ):
        raise ErroEvidencia(
            f"artefato '{nome}': so vale o nome simples de um arquivo do staging, "
            "sem diretorio"
        )
    caminho = Path(artefatos) / nome
    if not caminho.is_file() or caminho.is_symlink():
        raise ErroEvidencia(
            f"artefato '{nome}' nao esta no staging; "
            "evidencia de pacote inexistente nao vale"
        )
    return caminho


def _hash_de_artefato(nome: object, artefatos: Path, origem: str) -> str:
    try:
        caminho = artefato_no_staging(nome, artefatos)
    except ErroEvidencia as exc:
        raise ErroEvidencia(f"relatorio '{origem}': {exc}") from None
    return _sha256(caminho)


def coletar(
    relatorios: Path | str,
    *,
    commit: str,
    artefatos: Path | str,
    matriz: dict | str | None = None,
    promessas: dict | str | None = None,
) -> list[dict]:
    """Monta as entradas de evidencia; levanta `ErroEvidencia` ao reprovar."""
    commit = str(commit or "")
    if not COMMIT_RE.match(commit):
        raise ErroEvidencia(
            "commit informado nao e SHA inteiro de 40 hex minusculos; "
            "o portao exige o SHA que a tag aponta"
        )
    matriz_dados = matriz if isinstance(matriz, dict) else _carregar_matriz(matriz)
    plataformas = _plataformas(matriz_dados)
    por_plataforma = tuple(matriz_dados["evidencias"]["por_plataforma"])
    gerais = tuple(matriz_dados["evidencias"]["gerais"])

    artefatos = Path(artefatos)
    if not artefatos.is_dir():
        raise ErroEvidencia(f"diretorio de artefatos '{artefatos.name}' nao existe")
    relatorios = Path(relatorios)

    entradas: dict[tuple[str, str | None], dict] = {}
    for caminho in _listar_relatorios(relatorios):
        dados = _ler_relatorio(caminho)
        if str(dados.get("commit", "")) != commit:
            raise ErroEvidencia(
                f"relatorio '{caminho.name}': evidencia de outro commit; "
                "evidencia de outro SHA nao prova este candidato"
            )
        prov = dados.get("proveniencia_execucao")
        motivo_prov = validar_proveniencia(prov, commit=commit)
        if motivo_prov:
            raise ErroEvidencia(f"relatorio '{caminho.name}': {motivo_prov}")
        plataforma = dados.get("plataforma")
        if plataforma is not None and plataforma not in plataformas:
            raise ErroEvidencia(
                f"relatorio '{caminho.name}': plataforma '{plataforma}' nao esta na matriz"
            )
        permitidos = por_plataforma if plataforma else gerais
        execucoes = dados.get("execucoes")
        if not isinstance(execucoes, list) or not execucoes:
            raise ErroEvidencia(f"relatorio '{caminho.name}': sem execucoes registradas")
        for execucao in execucoes:
            if not isinstance(execucao, dict):
                raise ErroEvidencia(f"relatorio '{caminho.name}': execucao nao e objeto JSON")
            tipo = execucao.get("tipo")
            if tipo not in permitidos:
                raise ErroEvidencia(
                    f"relatorio '{caminho.name}': tipo '{tipo}' nao pertence a matriz "
                    f"para {'plataforma ' + plataforma if plataforma else 'evidencias gerais'}"
                )
            chave = (tipo, plataforma)
            anterior = entradas.get(chave)
            cobertura = execucao.get("cobertura")
            if cobertura is not None and not isinstance(cobertura, list):
                raise ErroEvidencia(f"relatorio '{caminho.name}': cobertura nao e lista")
            # Soma de fontes: em plataforma, cada fonte cita o pacote que
            # executou. Em evidencia geral nada cita pacote, entao duas fontes
            # so podem somar quando cobrem itens DIFERENTES da mesma promessa
            # (o produtor de `modalidades` roda local e online em invocacoes
            # separadas) e com a mesma natureza de execucao — somar `canais`
            # simulado com real cobriria com mock o que o portao so aceita de
            # verdade. Fonte repetida ou cobertura sobreposta segue ambigua.
            if anterior is not None:
                mesma_fonte = caminho.name in anterior.get("fontes", [anterior["fonte"]])
                sobrepostos = set(anterior.get("cobertura") or []) & set(cobertura or [])
                if mesma_fonte or (plataforma is None and sobrepostos):
                    raise ErroEvidencia(
                        f"evidencia '{tipo}' de '{plataforma or 'geral'}' veio duplicada; "
                        "duas fontes para o mesmo alvo nao tem precedencia definida"
                    )
            status = execucao.get("status")
            if not isinstance(status, str) or status not in STATUS_EXECUTADO:
                raise ErroEvidencia(
                    f"relatorio '{caminho.name}': status '{status}' nao prova execucao "
                    f"({tipo} em {plataforma or 'geral'})"
                )
            citados = execucao.get("artefatos", [])
            if not isinstance(citados, list):
                raise ErroEvidencia(f"relatorio '{caminho.name}': artefatos nao e lista")
            if plataforma and not citados:
                raise ErroEvidencia(
                    f"relatorio '{caminho.name}': {tipo} sem artefato testado; "
                    "evidencia por plataforma precisa citar o pacote"
                )
            hashes = sorted({_hash_de_artefato(n, artefatos, caminho.name) for n in citados})
            if tipo in TIPOS_COM_COBERTURA and not cobertura:
                raise ErroEvidencia(
                    f"relatorio '{caminho.name}': '{tipo}' sem cobertura; "
                    "promessa sem cobertura declarada nao e evidencia"
                )
            natureza = execucao.get("execucao")
            if natureza is not None and not isinstance(natureza, str):
                raise ErroEvidencia(
                    f"relatorio '{caminho.name}': execucao nao e texto "
                    f"(use: {'|'.join(NATUREZAS_EXECUCAO)})"
                )
            if tipo in TIPOS_COM_NATUREZA and natureza is None:
                raise ErroEvidencia(
                    f"relatorio '{caminho.name}': '{tipo}' sem campo 'execucao'; "
                    f"exige execucao declarada ({'|'.join(NATUREZAS_EXECUCAO)})"
                )
            if natureza is not None and natureza not in NATUREZAS_EXECUCAO:
                raise ErroEvidencia(
                    f"relatorio '{caminho.name}': execucao '{natureza}' fora do "
                    f"contrato (use: {'|'.join(NATUREZAS_EXECUCAO)})"
                )
            entrada = {
                "id": f"{tipo}-{plataforma}" if plataforma else tipo,
                "tipo": tipo,
                "plataforma": plataforma,
                "commit": commit,
                "status": status,
                "artefatos_sha256": hashes,
                "fonte": caminho.name,
                "proveniencia_execucao": dict(prov) if isinstance(prov, dict) else {},
            }
            if cobertura:
                entrada["cobertura"] = [str(item) for item in cobertura]
            if natureza:
                entrada["execucao"] = natureza
            if execucao.get("detalhe"):
                entrada["detalhe"] = str(execucao["detalhe"])
            if anterior is None:
                entradas[chave] = entrada
                continue
            # Cada job prova o formato que ele mesmo executa (o NSIS instala num
            # runner, o MSI em outro): a evidencia do alvo soma os pacotes de
            # fontes distintas do mesmo run. Duas fontes descrevendo o MESMO
            # pacote continuam reprovando — qual execucao prova o formato?
            if anterior["status"] != status:
                raise ErroEvidencia(
                    f"evidencia '{tipo}' de '{plataforma or 'geral'}' tem status "
                    f"divergente entre fontes ('{anterior['status']}' e '{status}')"
                )
            if anterior.get("execucao") != natureza:
                raise ErroEvidencia(
                    f"evidencia '{tipo}' de '{plataforma or 'geral'}' tem natureza de "
                    f"execucao divergente entre fontes ('{anterior.get('execucao')}' "
                    f"e '{natureza}')"
                )
            repetidos = set(anterior["artefatos_sha256"]) & set(hashes)
            if repetidos:
                raise ErroEvidencia(
                    f"evidencia '{tipo}' de '{plataforma or 'geral'}' cita o mesmo "
                    f"pacote em duas fontes ({len(repetidos)} sha256); ambiguidade "
                    "sobre qual execucao provou o formato"
                )
            anterior["artefatos_sha256"] = sorted(
                set(anterior["artefatos_sha256"]) | set(hashes)
            )
            anterior.setdefault("fontes", [anterior["fonte"]])
            anterior["fontes"].append(caminho.name)
            anterior.setdefault(
                "proveniencias_execucao", [anterior["proveniencia_execucao"]]
            )
            anterior["proveniencias_execucao"].append(
                dict(prov) if isinstance(prov, dict) else {}
            )
            detalhes = [d for d in (anterior.get("detalhe"), entrada.get("detalhe")) if d]
            if detalhes:
                anterior["detalhe"] = "; ".join(dict.fromkeys(detalhes))
            if cobertura:
                coberto = anterior.get("cobertura") or []
                anterior["cobertura"] = coberto
                coberto.extend(
                    item for item in entrada["cobertura"] if item not in coberto
                )

    exigidas: set[tuple[str, str | None]] = {
        (tipo, plataforma) for plataforma in plataformas for tipo in por_plataforma
    }
    exigidas.update((tipo, None) for tipo in gerais)
    faltando = exigidas - set(entradas)
    # A recusa acumula TODAS as lacunas medidas nesta passada: abortar na
    # primeira escondia que a cobertura dos relatorios existentes tambem estava
    # incompleta (ou vice-versa), e o leitor do run descobria uma por vez.
    lacunas: list[str] = []
    if faltando:
        alvos = ", ".join(f"{tipo} ({plataforma or 'geral'})" for tipo, plataforma in sorted(
            faltando, key=lambda par: (par[1] or "", par[0])))
        lacunas.append(f"evidencia ausente para: {alvos}")

    promessas_dados = None
    if promessas is not None:
        if isinstance(promessas, dict):
            promessas_dados = promessas
        else:
            try:
                promessas_dados = json.loads(Path(promessas).read_text(encoding="utf-8"))
            except OSError as exc:
                raise ErroEvidencia(f"promessas ilegiveis: {exc.strerror}") from None
            except json.JSONDecodeError as exc:
                raise ErroEvidencia(f"promessas nao sao JSON: {exc.msg}") from None
    if isinstance(promessas_dados, dict):
        # Uma recusa por promessa abortaria na primeira e esconderia as demais
        # lacunas do mesmo candidato: o leitor do run precisa do conjunto.
        descobertas: list[str] = []
        for tipo in TIPOS_COM_COBERTURA:
            prometido = promessas_dados.get(tipo)
            if not prometido:
                continue
            coberto = set()
            for (t, plataforma), entrada in entradas.items():
                if t == tipo and plataforma is None:
                    coberto.update(entrada.get("cobertura") or [])
            faltam = [str(item) for item in prometido if item not in coberto]
            if faltam:
                descobertas.append(f"'{tipo}' nao inclui: {', '.join(sorted(faltam))}")
        if descobertas:
            lacunas.append("cobertura prometida incompleta: " + "; ".join(descobertas))

    if lacunas:
        raise ErroEvidencia(" | ".join(lacunas))

    return [entradas[chave] for chave in sorted(entradas, key=lambda par: (par[1] or "", par[0]))]


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Gera evidencias do Setup a partir dos relatorios do run")
    parser.add_argument("--relatorios", required=True)
    parser.add_argument("--commit", required=True)
    parser.add_argument("--artefatos", required=True)
    parser.add_argument("--matriz", default=None)
    parser.add_argument("--promessas", default=None)
    parser.add_argument("--saida", required=True)
    args = parser.parse_args(argv)

    # Ambiente de entrada: SHA ou diretorios que nem existem nao sao "evidencia
    # invalida", sao falta de ambiente — exit 2 antes de qualquer medicao.
    if not COMMIT_RE.match(str(args.commit or "")):
        print("commit informado nao e SHA inteiro de 40 hex minusculos", file=sys.stderr)
        return 2
    for rotulo, caminho in (("relatorios", args.relatorios), ("artefatos", args.artefatos)):
        if not Path(caminho).is_dir():
            print(f"diretorio de {rotulo} '{caminho}' nao existe", file=sys.stderr)
            return 2

    try:
        evidencias = coletar(
            args.relatorios,
            commit=args.commit,
            artefatos=args.artefatos,
            matriz=args.matriz,
            promessas=args.promessas,
        )
    except ErroEvidencia as exc:
        print(f"evidencias RECUSADAS: {exc}", file=sys.stderr)
        return 1

    saida = Path(args.saida)
    tmp = saida.with_name(saida.name + ".tmp")
    saida.parent.mkdir(parents=True, exist_ok=True)
    try:
        tmp.write_text(json.dumps(evidencias, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
        os.replace(tmp, saida)
    except OSError as exc:
        tmp.unlink(missing_ok=True)
        print(f"nao foi possivel escrever '{saida.name}': {exc.strerror}", file=sys.stderr)
        return 2
    print(f"{len(evidencias)} evidencias escritas em {saida.name}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
