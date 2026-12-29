#!/usr/bin/env python3
"""Jornada de modalidade (Local/Online) do Setup, medida de verdade (#2083).

O portao S13 cobra evidencia de `modalidades` com `execucao: real|simulado`
(`docs/setup-gate.md`), mas nao existia produtor: o relatorio saia de JSON
escrito a mao, que nao prova que um modelo respondeu.

Este script roda a jornada e grava o relatorio no contrato do emissor
(`setup_evidence_report.montar_relatorio`):

    python3 scripts/release/setup_modalidades.py \\
        --modo local --execucao real --garra ./garraia-linux-x86_64 \\
        --modelo qwen2.5vl:7b --url http://127.0.0.1:11434/v1 \\
        --commit <sha40> --saida relatorios-do-setup/v0.6.0/modalidades-local.json

A jornada e `garra ask <mensagem> --json` (envelope `garra.ask.v1`). Sucesso
exige: codigo de saida 0, `ok: true` e `answer` nao vazio. Qualquer outra coisa
vira relatorio com `status: failure` e codigo 1 — o script nao inventa sucesso.

Guardas de honestidade (a promessa `modalidades` e local + online):

* `online` com `execucao real` precisa de endpoint remoto **e** https: um stub
  em loopback respondendo nao prova provedor online, e o portao passaria a
  tratar ensaio como execucao real;
* `local` com `execucao real` exige runtime na propria maquina (loopback):
  modalidade local apontando para a nuvem nao e local.

Saidas: 0 relatorio gravado com sucesso; 1 jornada falhou (relatorio de falha
gravado) ou entrada nao sustenta a evidencia (nada gravado); 2 ambiente
incompleto (binario, matriz ou diretorio de artefatos ausente).
"""

from __future__ import annotations

import argparse
import ipaddress
import json
import os
import subprocess
import sys
import tempfile
import time
from pathlib import Path
from urllib.parse import urlsplit

sys.path.insert(0, str(Path(__file__).resolve().parent))

from setup_evidence import ErroEvidencia  # noqa: E402
from setup_evidence_report import (  # noqa: E402
    ErroAmbiente,
    conferir_saida,
    gravar,
    montar_relatorio,
)

MODOS = ("local", "online")
NATUREZAS = ("real", "simulado")
SCHEMA_ENVELOPE = "garra.ask.v1"
# O provedor `ollama` do CLI resolve o endpoint pelo padrao do runtime e ignora
# `--url` (medido em 2026-12-29 com o binario 0.5.5: `--url` para uma porta
# morta ainda respondia pelo 11434). Exigir o padrao evita relatorio que cita
# um endpoint que a jornada nao usou.
DEFAULT_LOCAL_URL = "http://127.0.0.1:11434/v1"
PROVIDER_CONFIGURADO = "setup-modalidade"
CHAVE_ENV = {
    "openai": "OPENAI_API_KEY",
    "openrouter": "OPENROUTER_API_KEY",
    "anthropic": "ANTHROPIC_API_KEY",
}
MENSAAGEM_PADRAO = "Responda em uma linha: qual e a capital do Brasil?"


def _host(url: str) -> str:
    return (urlsplit(url).hostname or "").strip()


def endpoint_e_remoto(url: str) -> bool:
    """True quando o endpoint nao esta na propria maquina.

    Loopback, enderecos privados e link-local contam como locais: um stub de
    teste serve ali, e chamar isso de provedor online seria evidencia falsa.
    """
    host = _host(url)
    if not host:
        return False
    if host in ("localhost", "localhost.localdomain"):
        return False
    try:
        ip = ipaddress.ip_address(host)
    except ValueError:
        return True
    return not (ip.is_loopback or ip.is_private or ip.is_link_local)


def validar_entrada(*, modo: str, execucao: str, url: str) -> None:
    """Recusa combinacoes que nao sustentam o que o relatorio vai declarar."""
    if modo not in MODOS:
        raise ErroEvidencia(
            f"modo '{modo}' fora da promessa (use: {', '.join(MODOS)})"
        )
    if execucao not in NATUREZAS:
        raise ErroEvidencia(
            f"execucao '{execucao}' fora do contrato (use: "
            f"{'|'.join(NATUREZAS)}); a ausencia nao vale como execucao real"
        )
    remoto = endpoint_e_remoto(url)
    if execucao != "real":
        return
    if modo == "online":
        if not remoto:
            raise ErroEvidencia(
                "modalidade online com execucao real precisa de endpoint "
                "remoto; loopback/privado e ensaio com stub — use "
                "--execucao simulado ou aponte o provedor real"
            )
        if urlsplit(url).scheme != "https":
            raise ErroEvidencia(
                "provedor online real exige https; endpoint em texto claro "
                "nao prova a jornada anunciada"
            )
    elif remoto:
        raise ErroEvidencia(
            "modalidade local com execucao real precisa de runtime na "
            "propria maquina; endpoint remoto nao e modo local"
        )
    if modo == "local" and url.rstrip("/") != DEFAULT_LOCAL_URL:
        raise ErroEvidencia(
            "o provedor ollama do CLI usa o endpoint padrao "
            f"{DEFAULT_LOCAL_URL} e ignora --url; aponte --url para o padrao "
            "ou registre a jornada como simulado"
        )


def executar_jornada(
    *,
    garra: str,
    provider: str,
    modelo: str,
    mensagem: str,
    timeout_secs: int,
    ambiente: dict[str, str] | None = None,
) -> dict:
    """Roda `garra ask` e devolve o resultado medido, sem julgar sucesso.

    O endpoint **nao** vai por `--url`: medido no binario 0.5.5, o CLI ignora
    essa flag nos provedores `ollama` e `openai` (apontando para porta morta a
    jornada respondia pelo 11434 padrao; com provider openai ia para
    api.openai.com). O endpoint real vem da entrada `llm:` em config.yml, que e
    o que este script escreve no HOME isolado da jornada.
    """
    argv = [
        garra,
        "ask",
        mensagem,
        "--json",
        "--provider",
        provider,
        "--model",
        modelo,
        "--timeout-secs",
        str(timeout_secs),
    ]
    inicio = time.monotonic()
    try:
        proc = subprocess.run(
            argv,
            capture_output=True,
            text=True,
            timeout=timeout_secs + 30,
            env={**(ambiente or os.environ), "NO_COLOR": "1"},
        )
        rc, saida, erro = proc.returncode, proc.stdout, proc.stderr
    except subprocess.TimeoutExpired:
        return {
            "segundos": time.monotonic() - inicio,
            "erro": f"jornada excedeu {timeout_secs + 30}s sem resposta",
            "envelope": None,
        }
    except OSError as exc:
        return {
            "segundos": time.monotonic() - inicio,
            "erro": f"nao consegui executar o binario: {exc}",
            "envelope": None,
        }
    segundos = time.monotonic() - inicio

    envelope = None
    for linha in reversed([l for l in saida.splitlines() if l.strip()]):
        try:
            candidato = json.loads(linha)
        except json.JSONDecodeError:
            continue
        if isinstance(candidato, dict):
            envelope = candidato
            break
    if envelope is None:
        detalhe = (erro or saida).strip().splitlines()
        motivo = detalhe[-1] if detalhe else "sem saida"
        return {
            "segundos": segundos,
            "erro": f"saida fora do envelope {SCHEMA_ENVELOPE} (rc={rc}): {motivo}",
            "envelope": None,
            "rc": rc,
        }
    # Um envelope presente e decidido pelo proprio diagnostico abaixo: o
    # `ok:false` do binario traz a mensagem real da falha, melhor que "rc=1".
    return {"segundos": segundos, "erro": None, "envelope": envelope, "rc": rc}


def ambiente_da_jornada(
    *, modo: str, execucao: str, provider: str, base: dict[str, str] | None = None
) -> dict[str, str]:
    """Ambiente do subprocesso, sem inventar credencial para execucao real.

    Ensaio `simulado` contra stub OpenAI-compativel nao valida chave, entao a
    ausencia de `OPENAI_API_KEY` nao pode bloquear o ensaio — mas execucao
    `real` com chave inventada e chamada que falha e vira evidencia falsa.
    """
    env = dict(base if base is not None else os.environ)
    chave = CHAVE_ENV.get(provider)
    if not chave:
        return env
    if env.get(chave):
        return env
    if execucao != "simulado":
        raise ErroEvidencia(
            f"execucao real com provider '{provider}' exige {chave} no ambiente; "
            "chave inventada nao sustenta a jornada"
        )
    env[chave] = "simulado-sem-chave"
    return env


def preparar_home(
    base_dir: Path,
    *,
    modo: str,
    modelo: str,
    url: str,
    chave: str | None,
    tipo: str = "openai",
) -> tuple[str, dict[str, str]]:
    """HOME isolado da jornada; devolve (provider, ambiente).

    `online` precisa de uma entrada `llm:` porque o CLI ignora `--url`; `local`
    usa o provedor `ollama` com o endpoint padrao e nao escreve configuracao.

    HOME vazio nao basta para nao herdar o config do operador: a CLI le
    `GARRAIA_CONFIG_DIR` (inclusive de um `.env` no diretorio atual) e o
    diretorio XDG antes dele. Fixar a variavel vence os tres.
    """
    home = Path(base_dir)
    config_dir = home / ".config" / "garraia"
    config_dir.mkdir(parents=True, exist_ok=True)
    ambiente = {
        **os.environ,
        "HOME": str(home),
        "GARRAIA_CONFIG_DIR": str(config_dir),
    }
    # A CLI descarta um GARRAIA_CONFIG_DIR com cara de placeholder (um TMPDIR
    # com "your-" basta) e ai voltaria ao XDG do operador.
    ambiente.pop("XDG_CONFIG_HOME", None)
    if modo == "local":
        # HTTP em texto claro: um proxy do ambiente responderia no lugar do
        # runtime local. Em `online` o TLS ja autentica o destino.
        for nome in ("http_proxy", "https_proxy", "all_proxy"):
            ambiente.pop(nome, None)
            ambiente.pop(nome.upper(), None)
        return "ollama", ambiente
    config = (
        "llm:\n"
        f"  {PROVIDER_CONFIGURADO}:\n"
        f"    provider: {tipo}\n"
        f"    base_url: {url}\n"
        f"    api_key: {chave or 'simulado-sem-chave'}\n"
        f"    model: {modelo}\n"
        "agent:\n"
        f"  default_provider: {PROVIDER_CONFIGURADO}\n"
    )
    (config_dir / "config.yml").write_text(config, encoding="utf-8")
    return PROVIDER_CONFIGURADO, ambiente


def _julgar(resultado: dict) -> str | None:
    """Devolve o motivo da falha, ou None quando a jornada respondeu de fato."""
    if resultado["erro"]:
        return resultado["erro"]
    env = resultado["envelope"] or {}
    if env.get("schema") != SCHEMA_ENVELOPE:
        return f"envelope com schema '{env.get('schema')}', esperado {SCHEMA_ENVELOPE}"
    if env.get("ok") is not True:
        erro = env.get("error") or {}
        mensagem = erro.get("message") if isinstance(erro, dict) else None
        return f"envelope ok:false: {mensagem or 'sem detalhe'}"
    if resultado.get("rc"):
        return f"envelope ok:true mas garra ask saiu com rc={resultado['rc']}"
    resposta = env.get("answer")
    if not isinstance(resposta, str) or not resposta.strip():
        return "resposta vazia do modelo: nao prova a jornada"
    return None


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        description="Roda a jornada Local/Online do Setup e grava a evidencia S13"
    )
    parser.add_argument("--modo", required=True, choices=MODOS)
    parser.add_argument(
        "--execucao",
        required=True,
        choices=NATUREZAS,
        help="natureza real|simulado da jornada executada agora",
    )
    parser.add_argument("--garra", required=True, help="binario do candidato")
    parser.add_argument("--commit", required=True, help="SHA inteiro de 40 hex")
    parser.add_argument("--saida", required=True, help="relatorio .json a gravar")
    parser.add_argument(
        "--artefatos",
        default="release-setup/artefatos",
        help="diretorio encenado (o emissor exige que exista)",
    )
    parser.add_argument(
        "--matriz",
        default="release-setup/matriz-v0.6.0.json",
        help="matriz do contrato",
    )
    parser.add_argument("--modelo", required=True)
    parser.add_argument("--url", required=True, help="endpoint do provedor")
    parser.add_argument(
        "--provider",
        default=None,
        help="tipo do provedor online, na entrada que leva --url (padrao: openai)",
    )
    parser.add_argument("--mensagem", default=MENSAAGEM_PADRAO)
    parser.add_argument("--timeout-secs", type=int, default=120)
    parser.add_argument("--operador", default=None)
    parser.add_argument(
        "--forcar",
        action="store_true",
        help="substitui um relatorio que ja existe em --saida",
    )
    args = parser.parse_args(argv)

    if args.timeout_secs < 1:
        print("erro: --timeout-secs precisa ser >= 1", file=sys.stderr)
        return 1
    binario = Path(args.garra)
    if not binario.is_file() or not os.access(binario, os.X_OK):
        print(f"erro: binario '{binario}' ausente ou sem permissao", file=sys.stderr)
        return 2
    if not Path(args.artefatos).is_dir():
        print(
            f"erro: diretorio de artefatos '{args.artefatos}' ausente", file=sys.stderr
        )
        return 2

    try:
        validar_entrada(modo=args.modo, execucao=args.execucao, url=args.url)
        conferir_saida(args.saida, forcar=args.forcar)
    except ErroEvidencia as exc:
        print(f"erro: {exc}", file=sys.stderr)
        return 1

    provider_bruto = args.provider or ("ollama" if args.modo == "local" else "openai")
    try:
        ambiente = ambiente_da_jornada(
            modo=args.modo, execucao=args.execucao, provider=provider_bruto
        )
    except ErroEvidencia as exc:
        print(f"erro: {exc}", file=sys.stderr)
        return 1
    with tempfile.TemporaryDirectory(prefix="garraia-modalidade-") as home:
        provider, ambiente = preparar_home(
            Path(home),
            modo=args.modo,
            modelo=args.modelo,
            url=args.url,
            chave=ambiente.get(CHAVE_ENV.get(provider_bruto, ""), None),
            tipo=provider_bruto,
        )
        resultado = executar_jornada(
            garra=str(binario),
            provider=provider,
            modelo=args.modelo,
            mensagem=args.mensagem,
            timeout_secs=args.timeout_secs,
            ambiente=ambiente,
        )
    motivo = _julgar(resultado)
    status = "success" if motivo is None else "failure"

    env = resultado["envelope"] or {}
    bruto = env.get("answer")
    resposta = bruto if isinstance(bruto, str) else ""
    endpoint = (
        DEFAULT_LOCAL_URL if args.modo == "local" else args.url
    )
    detalhe = (
        f"garra ask provider={provider} modelo={args.modelo} "
        f"endpoint={_host(endpoint)} em {resultado['segundos']:.1f}s; "
        f"resposta={len(resposta.strip())} chars"
    )
    if motivo:
        detalhe = f"{detalhe}; falha: {motivo}"

    try:
        relatorio = montar_relatorio(
            commit=args.commit,
            tipo="modalidades",
            plataforma=None,
            status=status,
            artefatos=[],
            cobertura=[args.modo],
            detalhe=detalhe,
            matriz=args.matriz,
            diretorio_artefatos=args.artefatos,
            execucao_natureza=args.execucao,
            operador=args.operador,
        )
    except ErroAmbiente as exc:
        print(f"erro: {exc}", file=sys.stderr)
        return 2
    except ErroEvidencia as exc:
        print(f"erro: {exc}", file=sys.stderr)
        return 1

    destino = gravar(relatorio, args.saida)
    print(f"ok: {destino} (modalidades/{args.modo}: {status})")
    return 0 if status == "success" else 1


if __name__ == "__main__":
    raise SystemExit(main())
