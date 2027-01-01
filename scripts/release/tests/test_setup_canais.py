"""Testes do produtor de evidencia de canais do Setup (#2083/#2096).

O portao S13 so aceita `canais` com `execucao: real` e cobertura de
telegram/whatsapp/app. O produtor mede o registro duravel que o gateway grava
em `persist_turn` (`sessions.db`, coluna `metadata.channel_id` de cada
mensagem) e recusa quando nao ha uma troca de verdade. O que estes testes
fixam:

* par user -> assistant da mesma sessao, depois de `--desde`, com conteudo nao
  vazio, e o que conta como troca;
* `whatsapp_linked` cobre `whatsapp`; `desktop`/`web` cobrem `app`;
* mensagem de outro canal, par invertido, resposta vazia ou troca antiga nao
  viram sucesso — nada e gravado;
* `real` sem `--desde` e recusado antes de ler o banco (linha antiga nao prova
  a jornada do candidato);
* o detalhe do relatorio nao carrega id de sessao (jid de WhatsApp tem
  telefone) nem o conteudo das mensagens;
* banco ausente/ilegivel e ambiente incompleto (saida 2);
* `simulado` mede a mesma troca persistida mas nao exige `--desde`.
"""

from __future__ import annotations

import json
import re
import sqlite3
import sys
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

COMMIT = "18bd24a596c8e0ec42917afd8a6f523eff8085fa"
JID = "5511999990000@s.whatsapp.net"


def _sem_actions(monkeypatch) -> None:
    for chave in ("GITHUB_RUN_ID", "GITHUB_RUN_ATTEMPT", "GITHUB_SHA", "GITHUB_JOB",
                  "GITHUB_WORKFLOW_REF", "RUNNER_NAME", "RUNNER_OS", "RUNNER_ARCH",
                  "GITHUB_ACTIONS"):
        monkeypatch.delenv(chave, raising=False)


def _db(tmp_path: Path) -> Path:
    caminho = tmp_path / "sessions.db"
    con = sqlite3.connect(caminho)
    con.executescript(
        """
        CREATE TABLE sessions (id TEXT PRIMARY KEY, channel_id TEXT NOT NULL);
        CREATE TABLE messages (
            id TEXT PRIMARY KEY, session_id TEXT NOT NULL, direction TEXT NOT NULL,
            content TEXT NOT NULL, timestamp TEXT NOT NULL, metadata TEXT,
            source TEXT
        );
        """
    )
    con.commit()
    con.close()
    return caminho


def _sessao(db: Path, sid: str, canal: str) -> None:
    con = sqlite3.connect(db)
    con.execute(
        "INSERT OR REPLACE INTO sessions(id, channel_id) VALUES (?, ?)", (sid, canal)
    )
    con.commit()
    con.close()


def _msg(
    db: Path,
    *,
    mid: str,
    sid: str,
    direction: str,
    content: str,
    ts: str,
    canal: str | None = None,
    metadata: str | None = None,
) -> None:
    con = sqlite3.connect(db)
    meta = metadata if metadata is not None else json.dumps({"channel_id": canal})
    con.execute(
        "INSERT INTO messages(id, session_id, direction, content, timestamp, metadata)"
        " VALUES (?, ?, ?, ?, ?, ?)",
        (mid, sid, direction, content, ts, meta),
    )
    con.commit()
    con.close()


def _troca(db: Path, sid: str, canal: str, ts_user: str, ts_assistant: str,
           *, user="oi", assistant="ola") -> None:
    _sessao(db, sid, canal)
    _msg(db, mid=f"{sid}-u", sid=sid, direction="user", content=user, ts=ts_user,
         canal=canal)
    _msg(db, mid=f"{sid}-a", sid=sid, direction="assistant", content=assistant,
         ts=ts_assistant, canal=canal)


def _artefatos(tmp_path: Path) -> Path:
    d = tmp_path / "artefatos"
    d.mkdir(exist_ok=True)
    return d


def _rg(tmp_path: Path) -> Path:
    return tmp_path / "canais.json"


def _rodar(tmp_path, monkeypatch, *, canal="telegram", execucao="real",
           desde="2026-12-30T12:00:00Z", db=None, extra=None):
    # Import tardio: `test_setup_evidence.py` troca `sys.modules["setup_evidence"]`
    # na coleta; importar o produtor no topo fixaria a classe ErroEvidencia
    # antiga em `setup_evidence_report` e quebraria o teste de modalidades.
    import setup_canais as sc

    _sem_actions(monkeypatch)
    argv = [
        "--canal", canal,
        "--execucao", execucao,
        "--db", str(db if db is not None else _db(tmp_path)),
        "--artefatos", str(_artefatos(tmp_path)),
        "--commit", COMMIT,
        "--saida", str(_rg(tmp_path)),
        "--operador", "operador-teste",
        "--maquina", "maquina-teste",
    ]
    if desde is not None:
        argv += ["--desde", desde]
    for item in extra or []:
        argv += [str(item)]
    return sc.main(argv)


def test_telegram_real_grava_relatorio_com_cobertura(tmp_path, monkeypatch):
    db = _db(tmp_path)
    _troca(db, "tg-uuid", "telegram", "2026-12-30T12:01:00+00:00",
           "2026-12-30T12:01:05+00:00")
    rc = _rodar(tmp_path, monkeypatch, db=db)
    assert rc == 0
    rel = json.loads(_rg(tmp_path).read_text(encoding="utf-8"))
    ex = rel["execucoes"][0]
    assert rel["commit"] == COMMIT
    assert ex["tipo"] == "canais"
    assert ex["status"] == "success"
    assert ex["execucao"] == "real"
    assert ex["cobertura"] == ["telegram"]
    assert rel["proveniencia_execucao"]["origem"] == "manual"


def test_detalhe_nao_vaza_jid_nem_conteudo(tmp_path, monkeypatch):
    db = _db(tmp_path)
    _troca(db, f"whatsapp-linked-{JID}", "whatsapp_linked",
           "2026-12-30T12:02:00+00:00", "2026-12-30T12:02:09+00:00",
           user="segredo-do-usuario", assistant="segredo-da-resposta")
    rc = _rodar(tmp_path, monkeypatch, canal="whatsapp", db=db)
    assert rc == 0
    texto = _rg(tmp_path).read_text(encoding="utf-8")
    assert JID not in texto
    assert "whatsapp-linked-" not in texto
    assert "segredo-do-usuario" not in texto
    assert "segredo-da-resposta" not in texto


def test_whatsapp_linked_cobre_whatsapp(tmp_path, monkeypatch):
    db = _db(tmp_path)
    _troca(db, "wa-sessao", "whatsapp_linked",
           "2026-12-30T12:03:00+00:00", "2026-12-30T12:03:03+00:00")
    rc = _rodar(tmp_path, monkeypatch, canal="whatsapp", db=db)
    assert rc == 0
    ex = json.loads(_rg(tmp_path).read_text(encoding="utf-8"))["execucoes"][0]
    assert ex["cobertura"] == ["whatsapp"]


def test_app_aceita_desktop_e_web(tmp_path, monkeypatch):
    db = _db(tmp_path)
    _troca(db, "parrot-desktop", "desktop",
           "2026-12-30T12:04:00+00:00", "2026-12-30T12:04:02+00:00")
    assert _rodar(tmp_path, monkeypatch, canal="app", db=db) == 0
    _rg(tmp_path).unlink()
    _troca(db, "web-sessao", "web",
           "2026-12-30T12:05:00+00:00", "2026-12-30T12:05:02+00:00")
    assert _rodar(tmp_path, monkeypatch, canal="app", db=db) == 0


@pytest.mark.parametrize(
    "mutador",
    [
        # so a mensagem do usuario, sem resposta
        lambda db: (_sessao(db, "s1", "telegram"),
                    _msg(db, mid="u", sid="s1", direction="user", content="oi",
                         ts="2026-12-30T12:01:00+00:00", canal="telegram")),
        # resposta antes da pergunta nao e troca
        lambda db: _troca(db, "s1", "telegram", "2026-12-30T12:02:00+00:00",
                          "2026-12-30T12:01:00+00:00"),
        # resposta em branco nao prova que o modelo respondeu
        lambda db: _troca(db, "s1", "telegram", "2026-12-30T12:01:00+00:00",
                          "2026-12-30T12:02:00+00:00", assistant="   "),
        # troca antiga, anterior ao --desde
        lambda db: _troca(db, "s1", "telegram", "2026-12-29T12:01:00+00:00",
                          "2026-12-29T12:01:05+00:00"),
        # par em outro canal nao cobre telegram
        lambda db: _troca(db, "s1", "whatsapp_linked", "2026-12-30T12:01:00+00:00",
                          "2026-12-30T12:01:05+00:00"),
    ],
)
def test_sem_troca_valida_recusa_sem_gravar(tmp_path, monkeypatch, mutador):
    db = _db(tmp_path)
    mutador(db)
    assert _rodar(tmp_path, monkeypatch, db=db) == 1
    assert not _rg(tmp_path).exists()


def test_real_sem_desde_recusa_antes_de_ler_o_banco(tmp_path, monkeypatch):
    rc = _rodar(tmp_path, monkeypatch, desde=None, db=tmp_path / "nao-existe.db")
    assert rc == 1
    assert not _rg(tmp_path).exists()


def test_banco_ausente_e_ambiente_incompleto(tmp_path, monkeypatch):
    assert _rodar(tmp_path, monkeypatch, db=tmp_path / "sumiu.db") == 2
    assert not _rg(tmp_path).exists()


def test_metadata_ilegivel_nao_atribui_canal(tmp_path, monkeypatch):
    db = _db(tmp_path)
    _sessao(db, "s1", "telegram")
    _msg(db, mid="u", sid="s1", direction="user", content="oi",
         ts="2026-12-30T12:01:00+00:00", metadata="nao-e-json")
    _msg(db, mid="a", sid="s1", direction="assistant", content="ola",
         ts="2026-12-30T12:01:05+00:00", metadata="{}")
    assert _rodar(tmp_path, monkeypatch, db=db) == 1
    assert not _rg(tmp_path).exists()


def test_simulado_aceita_sem_desde(tmp_path, monkeypatch):
    db = _db(tmp_path)
    _troca(db, "s1", "telegram", "2026-12-01T12:01:00+00:00",
           "2026-12-01T12:01:05+00:00")
    rc = _rodar(tmp_path, monkeypatch, execucao="simulado", desde=None, db=db)
    assert rc == 0
    ex = json.loads(_rg(tmp_path).read_text(encoding="utf-8"))["execucoes"][0]
    assert ex["execucao"] == "simulado"
    assert ex["status"] == "success"


def test_saida_existente_sem_forcar_recusa(tmp_path, monkeypatch):
    db = _db(tmp_path)
    _troca(db, "s1", "telegram", "2026-12-30T12:01:00+00:00",
           "2026-12-30T12:01:05+00:00")
    assert _rodar(tmp_path, monkeypatch, db=db) == 0
    antes = _rg(tmp_path).read_text(encoding="utf-8")
    assert _rodar(tmp_path, monkeypatch, db=db) == 1
    assert _rg(tmp_path).read_text(encoding="utf-8") == antes


def test_canal_fora_da_promessa_recusa(tmp_path, monkeypatch):
    db = _db(tmp_path)
    _troca(db, "s1", "telegram", "2026-12-30T12:01:00+00:00",
           "2026-12-30T12:01:05+00:00")
    assert _rodar(tmp_path, monkeypatch, canal="discord", db=db) == 1
    assert not _rg(tmp_path).exists()


INTERROMPIDAS = (
    "[Voice response interrupted before a reply was delivered.]",
    "[Voice response interrupted before any of it was spoken. "
    "Generated but not heard:]\nola",
    "[Voice response interrupted by the user. Spoken aloud:]\no\n"
    "[Generated but not heard:]\nla",
)


@pytest.mark.parametrize("marcador", INTERROMPIDAS)
def test_resposta_de_voz_interrompida_nao_prova_o_canal_app(
    tmp_path, monkeypatch, marcador
):
    db = _db(tmp_path)
    _troca(db, "web-1", "web", "2026-12-30T12:01:00+00:00",
           "2026-12-30T12:01:05+00:00", assistant=marcador)
    assert _rodar(tmp_path, monkeypatch, canal="app", db=db) == 1
    assert not _rg(tmp_path).exists()


def test_troca_completa_depois_da_interrompida_usa_a_pergunta_nova(
    tmp_path, monkeypatch
):
    db = _db(tmp_path)
    _troca(db, "web-1", "web", "2026-12-30T12:01:00+00:00",
           "2026-12-30T12:01:05+00:00", assistant=INTERROMPIDAS[0])
    _msg(db, mid="u2", sid="web-1", direction="user", content="de novo",
         ts="2026-12-30T12:02:00+00:00", canal="web")
    _msg(db, mid="a2", sid="web-1", direction="assistant", content="ola",
         ts="2026-12-30T12:02:05+00:00", canal="web")
    assert _rodar(tmp_path, monkeypatch, canal="app", db=db) == 0
    texto = _rg(tmp_path).read_text(encoding="utf-8")
    assert "12:02:00" in texto and "12:01:00" not in texto


def test_marcador_de_interrupcao_e_o_que_o_gateway_grava():
    """Se `interrupted_voice_text` mudar de texto, a guarda acima fica cega."""
    import setup_canais as sc

    ws = (Path(__file__).resolve().parents[3]
          / "crates/garraia-gateway/src/ws.rs").read_text(encoding="utf-8")
    corpo = ws.split("fn interrupted_voice_text(", 1)[1].split("\n}\n", 1)[0]
    # Cada desfecho da funcao comeca um literal por este prefixo.
    abre = re.findall(r'"(\[Voice[^"]*)"', corpo)
    assert len(abre) == 5
    assert all(t.startswith(sc.PREFIXO_VOZ_INTERROMPIDA) for t in abre)


def test_empate_de_timestamp_vale_a_ordem_de_gravacao(tmp_path, monkeypatch):
    # O `id` real e' UUID: aqui o da resposta ordena antes do da pergunta.
    ts = "2026-12-30T12:05:00.123456789+00:00"
    db = _db(tmp_path)
    _sessao(db, "s1", "telegram")
    _msg(db, mid="zz", sid="s1", direction="user", content="oi", ts=ts,
         canal="telegram")
    _msg(db, mid="aa", sid="s1", direction="assistant", content="ola", ts=ts,
         canal="telegram")
    assert _rodar(tmp_path, monkeypatch, db=db) == 0

    invertido = tmp_path / "invertido"
    invertido.mkdir()
    db = _db(invertido)
    _sessao(db, "s1", "telegram")
    _msg(db, mid="zz", sid="s1", direction="assistant", content="ola", ts=ts,
         canal="telegram")
    _msg(db, mid="aa", sid="s1", direction="user", content="oi", ts=ts,
         canal="telegram")
    assert _rodar(invertido, monkeypatch, db=db) == 1
    assert not _rg(invertido).exists()
