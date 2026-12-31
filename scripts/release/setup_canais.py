#!/usr/bin/env python3
"""Jornada de canal (Telegram/WhatsApp/chat do app) do Setup, medida de verdade.

O portao S13 cobra evidencia de `canais` com `execucao: real` e cobertura de
`telegram`, `whatsapp` e `app` (`release-setup/promessas-v0.6.0.json`,
`docs/setup-gate.md`), mas nao existia produtor: o relatorio saia de JSON
escrito a mao, que nao prova que uma mensagem entrou pelo canal e a resposta
voltou.

Este script mede o registro duravel que o gateway grava em `persist_turn`
(`sessions.db`, `metadata.channel_id` de cada mensagem) e so grava o relatorio
quando existe uma troca de verdade — mensagem `user` com conteudo e uma
mensagem `assistant` posterior, na mesma sessao, ambas atribuidas ao canal:

    python3 scripts/release/setup_canais.py \\
        --canal telegram --execucao real \\
        --db <config-do-candidato>/data/sessions.db \\
        --desde 2026-12-30T12:00:00Z \\
        --commit <sha40> --saida relatorios-do-setup/v0.6.0/canais-telegram.json

Fontes aceitas por canal da promessa (o `channel_id` gravado por cada ponto
de entrada do gateway, `crates/garraia-gateway/src/channels_view.rs`):

* `telegram` -> `telegram`;
* `whatsapp` -> `whatsapp` ou `whatsapp_linked` (o numero vinculado pelo QR);
* `app` (chat do app) -> `desktop` (overlay/Parrot) ou `web` (chat embutido).

Guardas de honestidade:

* `execucao real` exige `--desde`: troca antiga nao prova a jornada do
  candidato, e o produtor se recusa antes de ler o banco;
* metadado de mensagem ilegivel nao atribui canal (fail-closed), e o
  `sessions.channel_id` da sessao NAO e usado como fallback: ele guarda apenas
  o ultimo turno, entao misatribuiria turnos antigos;
* resposta de voz interrompida (o gateway grava um aviso no lugar dela) nao
  conta como resposta;
* o detalhe gravado nao carrega id de sessao (o `whatsapp-linked-<jid>` tem
  telefone) nem o conteudo das mensagens;
* sem par valido nada e gravado (saida 1); banco ausente/ilegivel e ambiente
  incompleto (saida 2).

Limites: `--db` tem de ser o banco da instancia do candidato. O banco nao guarda
a versao que respondeu, entao o script nao percebe um banco de outra instalacao
e o relatorio sairia com o `--commit` errado. E o gateway grava a troca ANTES
de enviar a resposta ao canal: o registro prova que a mensagem entrou e que o
agente respondeu, nao que a resposta chegou ao chat; quem opera o teste confere
a chegada na tela.

Saidas: 0 relatorio gravado com sucesso; 1 jornada falhou (troca ausente,
nada escrito) ou entrada nao sustenta a evidencia; 2 ambiente incompleto
(banco, matriz ou diretorio de artefatos ausente).
"""

from __future__ import annotations

import argparse
import datetime as _dt
import json
import re
import sqlite3
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from setup_evidence import ErroEvidencia  # noqa: E402
from setup_evidence_report import (  # noqa: E402
    ErroAmbiente,
    conferir_saida,
    gravar,
    montar_relatorio,
)

CANAIS = {
    "telegram": ("telegram",),
    "whatsapp": ("whatsapp", "whatsapp_linked"),
    "app": ("desktop", "web"),
}
NATUREZAS = ("real", "simulado")
# Conversa por voz interrompida: o gateway grava este aviso como `assistant`
# (`interrupted_voice_text`, `crates/garraia-gateway/src/ws.rs`). A resposta nao
# foi concluida, entao nao vale como troca.
PREFIXO_VOZ_INTERROMPIDA = "[Voice response interrupted"
_FRACAO_RE = re.compile(r"(\.\d+)")


def parse_timestamp(valor: object) -> _dt.datetime | None:
    """Le o timestamp ISO do SQLite (fracoes de nanossegundos inclusive)."""
    if not isinstance(valor, str) or not valor.strip():
        return None
    texto = valor.strip()
    if texto.endswith("Z"):
        texto = texto[:-1] + "+00:00"
    # `chrono` grava 9 casas de fracao; truncar para microssegundos basta para
    # ordenar e comparar, e o `fromisoformat` de versoes antigas recusa 9.
    texto = _FRACAO_RE.sub(lambda m: m.group(1)[:7], texto, count=1)
    try:
        quando = _dt.datetime.fromisoformat(texto)
    except ValueError:
        return None
    if quando.tzinfo is None:
        quando = quando.replace(tzinfo=_dt.timezone.utc)
    return quando


def canal_da_mensagem(metadata: object, source: object) -> str | None:
    """Canal que gravou a mensagem; metadado ilegivel nao atribui nada."""
    if metadata is None:
        marca = None
    else:
        try:
            dados = json.loads(metadata) if isinstance(metadata, str) else metadata
        except (ValueError, TypeError):
            return None
        if not isinstance(dados, dict):
            return None
        marca = dados.get("channel_id")
    if isinstance(marca, str) and marca.strip():
        return marca.strip()
    if isinstance(source, str) and source.strip():
        return source.strip()
    return None


def validar_entrada(*, canal: str, execucao: str, desde: str | None) -> _dt.datetime | None:
    """Recusa combinacoes que nao sustentam o que o relatorio vai declarar."""
    if canal not in CANAIS:
        raise ErroEvidencia(
            f"canal '{canal}' fora da promessa (use: {', '.join(CANAIS)})"
        )
    if execucao not in NATUREZAS:
        raise ErroEvidencia(
            f"execucao '{execucao}' fora do contrato (use: {'|'.join(NATUREZAS)}); "
            "a ausencia nao vale como execucao real"
        )
    if not desde:
        if execucao == "real":
            raise ErroEvidencia(
                "execucao real exige --desde: troca antiga nao prova a jornada "
                "do candidato"
            )
        return None
    quando = parse_timestamp(desde)
    if quando is None:
        raise ErroEvidencia(
            f"--desde '{desde}' nao e timestamp ISO8601 legivel"
        )
    return quando


def medir_troca(
    db: Path, *, canal: str, desde: _dt.datetime | None
) -> tuple[_dt.datetime, _dt.datetime]:
    """Procura uma troca user -> assistant do canal; devolve os instantes.

    Varre as mensagens do `sessions.db` em modo somente leitura. Ordena por
    timestamp em cada sessao, com a ordem de gravacao (`rowid`) no empate: o
    `id` e' UUID e nao diz quem veio antes. Ignora linha de outro canal ou com
    metadado ilegivel, e exige conteudo nao vazio nos dois lados. Nada de sessao ou
    conteudo sai daqui.
    """
    if not db.is_file():
        raise ErroAmbiente(f"banco '{db}' nao existe")
    fontes = CANAIS[canal]
    try:
        con = sqlite3.connect(f"file:{db}?mode=ro", uri=True)
    except sqlite3.Error as exc:
        raise ErroAmbiente(f"banco '{db}' ilegivel: {exc}") from None
    try:
        linhas = con.execute(
            "SELECT session_id, direction, content, timestamp, metadata, source "
            "FROM messages ORDER BY rowid"
        ).fetchall()
    except sqlite3.Error as exc:
        raise ErroAmbiente(f"nao consegui ler messages de '{db.name}': {exc}") from None
    finally:
        con.close()

    por_sessao: dict[str, list[tuple[_dt.datetime, str, str, str]]] = {}
    for session_id, direction, content, timestamp, metadata, source in linhas:
        if canal_da_mensagem(metadata, source) not in fontes:
            continue
        quando = parse_timestamp(timestamp)
        if quando is None:
            continue
        if desde is not None and quando < desde:
            continue
        por_sessao.setdefault(str(session_id), []).append(
            (quando, str(direction), str(content or ""), str(timestamp))
        )

    for mensagens in por_sessao.values():
        mensagens.sort(key=lambda m: m[0])
        pergunta: _dt.datetime | None = None
        for quando, direction, content, _ in mensagens:
            if direction == "user" and content.strip():
                if pergunta is None:
                    pergunta = quando
            elif direction == "assistant" and content.strip() and pergunta is not None:
                if content.lstrip().startswith(PREFIXO_VOZ_INTERROMPIDA):
                    pergunta = None
                    continue
                return pergunta, quando
    janela = f"depois de {desde.isoformat()}" if desde else "no banco"
    raise ErroEvidencia(
        f"nenhuma troca {canal} (user -> assistant) {janela}; "
        "mensagem isolada ou de outro canal nao prova o canal"
    )


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        description="Mede a jornada de um canal do Setup e grava a evidencia S13"
    )
    parser.add_argument("--canal", required=True, help="telegram|whatsapp|app")
    parser.add_argument(
        "--execucao",
        required=True,
        choices=NATUREZAS,
        help="natureza real|simulado da jornada",
    )
    parser.add_argument("--db", required=True, help="caminho do sessions.db do candidato")
    parser.add_argument(
        "--desde",
        default=None,
        help="inicio da janela do teste (ISO8601); obrigatorio em execucao real",
    )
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
    parser.add_argument("--operador", default=None)
    parser.add_argument("--maquina", default=None)
    parser.add_argument(
        "--forcar",
        action="store_true",
        help="substitui um relatorio que ja existe em --saida",
    )
    args = parser.parse_args(argv)

    if not Path(args.artefatos).is_dir():
        print(
            f"erro: diretorio de artefatos '{args.artefatos}' ausente",
            file=sys.stderr,
        )
        return 2

    try:
        desde = validar_entrada(
            canal=args.canal, execucao=args.execucao, desde=args.desde
        )
        conferir_saida(args.saida, forcar=args.forcar)
    except ErroEvidencia as exc:
        print(f"erro: {exc}", file=sys.stderr)
        return 1

    try:
        pergunta, resposta = medir_troca(
            Path(args.db), canal=args.canal, desde=desde
        )
    except ErroAmbiente as exc:
        print(f"erro: {exc}", file=sys.stderr)
        return 2
    except ErroEvidencia as exc:
        print(f"erro: {exc}", file=sys.stderr)
        return 1

    detalhe = (
        f"canal={args.canal} execucao={args.execucao}; troca persistida "
        f"user({pergunta.isoformat()}) -> assistant({resposta.isoformat()})"
    )
    try:
        relatorio = montar_relatorio(
            commit=args.commit,
            tipo="canais",
            plataforma=None,
            status="success",
            artefatos=[],
            cobertura=[args.canal],
            detalhe=detalhe,
            matriz=args.matriz,
            diretorio_artefatos=args.artefatos,
            execucao_natureza=args.execucao,
            operador=args.operador,
            maquina=args.maquina,
        )
    except ErroAmbiente as exc:
        print(f"erro: {exc}", file=sys.stderr)
        return 2
    except ErroEvidencia as exc:
        print(f"erro: {exc}", file=sys.stderr)
        return 1

    destino = gravar(relatorio, args.saida)
    print(f"ok: {destino} (canais/{args.canal}: success)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
