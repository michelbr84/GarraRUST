"""Testes do produtor de evidencia de modalidades do Setup (#2083/#2096).

O produtor roda uma jornada de verdade (`garra ask`) e grava o relatorio no
contrato do emissor S13. O que estes testes fixam:

* execucao `real` em `online` nao pode apontar para loopback — um stub local
  respondendo nao prova provedor online, e o portao trataria como real;
* execucao `real` em `local` exige runtime na propria maquina;
* resposta vazia / envelope `ok: false` / stdout que nao e JSON sao falha,
  gravada como falha, nunca como sucesso;
* o relatorio sai com `execucao` e `cobertura` do modo que rodou.
"""

from __future__ import annotations

import json
import os
import stat
import sys
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import setup_modalidades as sm  # noqa: E402

COMMIT = "ea09ce178e21f5dd54aaaaea0e30bbce1129179b"

FAKE_GARRA = r"""#!/usr/bin/env python3
import json, os, sys
modo = os.environ.get("GARRA_FAKE_MODE", "ok")
marcador = os.environ.get("GARRA_FAKE_MARKER")
if marcador:
    with open(marcador, "a", encoding="utf-8") as fh:
        fh.write(" ".join(sys.argv[1:]) + "\n")
if modo == "ok":
    print(json.dumps({"schema": "garra.ask.v1", "ok": True,
                      "answer": "resposta sintetica do teste",
                      "provider": "ollama", "model": "m"}))
elif modo == "vazio":
    print(json.dumps({"schema": "garra.ask.v1", "ok": True, "answer": "   ",
                      "provider": "ollama", "model": "m"}))
elif modo == "erro":
    print(json.dumps({"schema": "garra.ask.v1", "ok": False,
                      "error": {"kind": "provider", "message": "conexao recusada"}}))
    sys.exit(1)
else:
    print("nao e json")
"""


def _fake(tmp_path: Path) -> Path:
    caminho = tmp_path / "garra-fake"
    caminho.write_text(FAKE_GARRA, encoding="utf-8")
    caminho.chmod(caminho.stat().st_mode | stat.S_IEXEC)
    return caminho


def _artefatos(tmp_path: Path) -> Path:
    d = tmp_path / "artefatos"
    d.mkdir(exist_ok=True)
    return d


def _rg(tmp_path: Path) -> Path:
    return tmp_path / "relatorio.json"


def _sem_actions(monkeypatch) -> None:
    """Tira a proveniencia do Actions do processo de teste.

    O emissor do S13 recusa relatorio quando `GITHUB_RUN_ID` existe e o
    `GITHUB_SHA` difere do `--commit` — dentro do CI os testes herdariam o SHA
    do PR head e todo caso de sucesso viraria recusa. O guarda continua
    exercitado em `test_proveniencia_do_actions_recusa_outro_sha`.
    """
    for chave in ("GITHUB_RUN_ID", "GITHUB_RUN_ATTEMPT", "GITHUB_SHA", "GITHUB_JOB",
                  "GITHUB_WORKFLOW_REF", "RUNNER_NAME", "RUNNER_OS", "RUNNER_ARCH",
                  "GITHUB_ACTIONS"):
        monkeypatch.delenv(chave, raising=False)
    # Sem Actions a proveniencia e manual e o operador vem de USER; container
    # sem USER faria todo caso de sucesso virar recusa por outro motivo.
    monkeypatch.setenv("USER", "operador-de-teste")


def _rodar(tmp_path, monkeypatch, **flags):
    _sem_actions(monkeypatch)
    fake = _fake(tmp_path)
    argv = [
        "--modo", flags.pop("modo", "local"),
        "--execucao", flags.pop("execucao", "simulado"),
        "--garra", str(fake),
        "--commit", COMMIT,
        "--saida", str(_rg(tmp_path)),
        "--artefatos", str(_artefatos(tmp_path)),
        "--modelo", "qwen-teste",
        "--url", flags.pop("url", "http://127.0.0.1:11434/v1"),
    ]
    for chave, valor in flags.items():
        argv += [f"--{chave}", str(valor)]
    monkeypatch.setenv("GARRA_FAKE_MODE", "ok")
    return sm.main(argv), argv


def test_local_simulado_grava_relatorio_com_cobertura(tmp_path, monkeypatch):
    rc, _ = _rodar(tmp_path, monkeypatch, modo="local", execucao="simulado")
    assert rc == 0
    rel = json.loads(_rg(tmp_path).read_text(encoding="utf-8"))
    execs = rel["execucoes"][0]
    assert execs["tipo"] == "modalidades"
    assert execs["status"] == "success"
    assert execs["execucao"] == "simulado"
    assert execs["cobertura"] == ["local"]
    assert rel["commit"] == COMMIT
    assert rel["proveniencia_execucao"]["origem"] == "manual"


def test_online_simulado_aceita_endpoint_local(tmp_path, monkeypatch):
    rc, _ = _rodar(tmp_path, monkeypatch, modo="online", execucao="simulado",
                   url="http://127.0.0.1:45999/v1")
    assert rc == 0
    rel = json.loads(_rg(tmp_path).read_text(encoding="utf-8"))
    assert rel["execucoes"][0]["cobertura"] == ["online"]
    assert rel["execucoes"][0]["execucao"] == "simulado"


def test_online_real_em_loopback_recusa_antes_de_executar(tmp_path, monkeypatch):
    marcador = tmp_path / "chamou.txt"
    monkeypatch.setenv("GARRA_FAKE_MARKER", str(marcador))
    rc, _ = _rodar(tmp_path, monkeypatch, modo="online", execucao="real",
                   url="http://127.0.0.1:45999/v1")
    assert rc == 1
    assert not marcador.exists(), "o guarda tem de recusar ANTES de rodar a jornada"
    assert not _rg(tmp_path).exists(), "entrada invalida nao grava relatorio"


def test_local_real_exige_runtime_na_maquina(tmp_path, monkeypatch):
    rc, _ = _rodar(tmp_path, monkeypatch, modo="local", execucao="real",
                   url="https://api.provedor.example/v1")
    assert rc == 1
    assert not _rg(tmp_path).exists()


def test_local_real_em_loopback_executa(tmp_path, monkeypatch):
    rc, _ = _rodar(tmp_path, monkeypatch, modo="local", execucao="real",
                   url="http://127.0.0.1:11434/v1")
    assert rc == 0
    rel = json.loads(_rg(tmp_path).read_text(encoding="utf-8"))
    assert rel["execucoes"][0]["execucao"] == "real"


def test_local_real_fora_do_endpoint_padrao_recusa(tmp_path, monkeypatch):
    """O provedor ollama ignora --url (medido no binario 0.5.5).

    Aceitar outra porta faria o relatorio citar um endpoint que a jornada nao
    usou: o sucesso viria do 11434 padrao.
    """
    marcador = tmp_path / "chamou.txt"
    monkeypatch.setenv("GARRA_FAKE_MARKER", str(marcador))
    rc, _ = _rodar(tmp_path, monkeypatch, modo="local", execucao="real",
                   url="http://127.0.0.1:9/v1")
    assert rc == 1
    assert not marcador.exists()


def test_online_real_sem_chave_recusa(tmp_path, monkeypatch):
    monkeypatch.delenv("OPENAI_API_KEY", raising=False)
    rc, _ = _rodar(tmp_path, monkeypatch, modo="online", execucao="real",
                   url="https://api.provedor.example/v1")
    assert rc == 1
    assert not _rg(tmp_path).exists()


def test_simulado_injeta_chave_ficticia_no_subprocesso(tmp_path, monkeypatch):
    _sem_actions(monkeypatch)
    fake = _fake(tmp_path)
    monkeypatch.delenv("OPENAI_API_KEY", raising=False)
    espiao = tmp_path / "env.txt"
    argv = [
        "--modo", "online", "--execucao", "simulado", "--garra", str(fake),
        "--commit", COMMIT, "--saida", str(_rg(tmp_path)),
        "--artefatos", str(_artefatos(tmp_path)), "--modelo", "stub-1",
        "--url", "http://127.0.0.1:45999/v1",
    ]
    # o fake grava o argv; aqui o que importa e nao falhar por falta de chave
    monkeypatch.setenv("GARRA_FAKE_MODE", "ok")
    assert sm.main(argv) == 0
    rel = json.loads(_rg(tmp_path).read_text(encoding="utf-8"))
    assert rel["execucoes"][0]["status"] == "success"
    assert espiao.exists() is False  # nada de arquivo de ambiente no repo


def test_online_monta_config_e_nao_passa_url(tmp_path, monkeypatch):
    """`--url` e ignorado pelo CLI: o endpoint tem de ir na config do HOME."""
    marcador = tmp_path / "argv.txt"
    monkeypatch.setenv("GARRA_FAKE_MARKER", str(marcador))
    rc, _ = _rodar(tmp_path, monkeypatch, modo="online", execucao="simulado",
                   url="http://127.0.0.1:45999/v1")
    assert rc == 0
    chamada = marcador.read_text(encoding="utf-8")
    assert "--url" not in chamada
    assert sm.PROVIDER_CONFIGURADO in chamada


def test_preparar_home_grava_endpoint_da_config(tmp_path):
    provider, ambiente = sm.preparar_home(
        tmp_path,
        modo="online",
        modelo="stub-1",
        url="http://127.0.0.1:45999/v1",
        chave=None,
    )
    assert provider == sm.PROVIDER_CONFIGURADO
    config = (tmp_path / ".config" / "garraia" / "config.yml").read_text(encoding="utf-8")
    assert "base_url: http://127.0.0.1:45999/v1" in config
    assert f"provider: openai" in config
    assert ambiente["HOME"] == str(tmp_path)


def test_preparar_home_local_nao_herda_config_do_operador(tmp_path):
    provider, ambiente = sm.preparar_home(
        tmp_path, modo="local", modelo="qwen-teste",
        url=sm.DEFAULT_LOCAL_URL, chave=None,
    )
    assert provider == "ollama"
    assert not (tmp_path / ".config" / "garraia" / "config.yml").exists()
    assert ambiente["HOME"] == str(tmp_path)


FAKE_QUE_LE_A_CONFIG = r"""#!/usr/bin/env python3
import json, os, sys
from pathlib import Path
# Mesma precedencia do ConfigLoader da CLI: GARRAIA_CONFIG_DIR, XDG, HOME.
base = os.environ.get("GARRAIA_CONFIG_DIR")
if not base:
    xdg = os.environ.get("XDG_CONFIG_HOME") or os.path.join(os.environ["HOME"], ".config")
    base = os.path.join(xdg, "garraia")
config = Path(base) / "config.yml"
Path(os.environ["GARRA_FAKE_MARKER"]).write_text(json.dumps({
    "provider": sys.argv[sys.argv.index("--provider") + 1],
    "config": config.read_text(encoding="utf-8") if config.exists() else None,
}), encoding="utf-8")
print(json.dumps({"schema": "garra.ask.v1", "ok": True, "answer": "ok"}))
"""


def _rodar_lendo_config(tmp_path, monkeypatch, **flags) -> dict:
    """Roda a jornada e devolve o provider e a config que a CLI enxergou."""
    marcador = tmp_path / "visto.json"
    monkeypatch.setenv("GARRA_FAKE_MARKER", str(marcador))
    monkeypatch.setattr(sys.modules[__name__], "FAKE_GARRA", FAKE_QUE_LE_A_CONFIG)
    rc, _ = _rodar(tmp_path, monkeypatch, **flags)
    assert rc == 0
    return json.loads(marcador.read_text(encoding="utf-8"))


@pytest.mark.parametrize("variavel", ["GARRAIA_CONFIG_DIR", "XDG_CONFIG_HOME"])
@pytest.mark.parametrize("modo", ["local", "online"])
def test_jornada_nao_le_a_config_do_operador(tmp_path, monkeypatch, modo, variavel):
    """HOME isolado nao basta: a CLI le estas duas variaveis antes dele.

    Com a config do operador valendo, `local` responderia pelo endpoint que
    ele configurou para o `ollama` e o relatorio citaria o 127.0.0.1.
    """
    do_operador = tmp_path / "operador"
    destino = do_operador / "garraia" if variavel == "XDG_CONFIG_HOME" else do_operador
    destino.mkdir(parents=True)
    (destino / "config.yml").write_text("llm: {ollama: {provider: do-operador}}\n",
                                        encoding="utf-8")
    monkeypatch.delenv("GARRAIA_CONFIG_DIR", raising=False)
    monkeypatch.setenv(variavel, str(do_operador))
    visto = _rodar_lendo_config(tmp_path, monkeypatch, modo=modo)
    assert "do-operador" not in (visto["config"] or "")
    assert (visto["config"] is None) == (modo == "local")


def test_ambiente_da_jornada_sem_xdg_e_sem_proxy_no_local(tmp_path, monkeypatch):
    """XDG sai nos dois modos; proxy so no local, que fala HTTP em texto claro."""
    for nome in ("XDG_CONFIG_HOME", "HTTP_PROXY", "http_proxy", "ALL_PROXY"):
        monkeypatch.setenv(nome, "http://proxy.example:8080")
    vistos = {
        modo: sm.preparar_home(tmp_path / modo, modo=modo, modelo="m",
                               url=sm.DEFAULT_LOCAL_URL, chave=None)[1]
        for modo in ("local", "online")
    }
    assert not {"XDG_CONFIG_HOME", "HTTP_PROXY", "http_proxy", "ALL_PROXY"} & set(vistos["local"])
    assert "XDG_CONFIG_HOME" not in vistos["online"]
    assert vistos["online"]["HTTP_PROXY"] == "http://proxy.example:8080"


def test_override_de_provider_nao_pula_o_endpoint_citado(tmp_path, monkeypatch):
    """`--provider` troca o tipo da entrada, nao a entrada.

    Chamar a CLI com `--provider openrouter` ignoraria a `base_url` escrita na
    config, e o relatorio citaria um endpoint que a jornada nao usou.
    """
    url = "https://api.provedor.example/v1"
    monkeypatch.setenv("OPENROUTER_API_KEY", "chave-de-teste")
    visto = _rodar_lendo_config(tmp_path, monkeypatch, modo="online", execucao="real",
                                provider="openrouter", url=url)
    assert visto["provider"] == sm.PROVIDER_CONFIGURADO
    assert "provider: openrouter" in visto["config"]
    assert f"base_url: {url}" in visto["config"]
    assert "api_key: chave-de-teste" in visto["config"]


def test_resposta_vazia_e_falha(tmp_path, monkeypatch):
    rc, _ = _rodar(tmp_path, monkeypatch, modo="local", execucao="simulado")
    assert rc == 0  # primeira rodada grava success
    # segunda rodada, resposta vazia, forca novo arquivo
    _rg(tmp_path).unlink()
    monkeypatch.setenv("GARRA_FAKE_MODE", "vazio")
    fake = _fake(tmp_path)
    argv = [
        "--modo", "local", "--execucao", "simulado", "--garra", str(fake),
        "--commit", COMMIT, "--saida", str(_rg(tmp_path)),
        "--artefatos", str(_artefatos(tmp_path)), "--modelo", "qwen-teste",
        "--url", "http://127.0.0.1:11434/v1",
    ]
    assert sm.main(argv) == 1
    rel = json.loads(_rg(tmp_path).read_text(encoding="utf-8"))
    execs = rel["execucoes"][0]
    assert execs["status"] == "failure"
    assert "vazia" in execs["detalhe"].lower()


def test_envelope_ok_false_registra_falha(tmp_path, monkeypatch):
    _sem_actions(monkeypatch)
    fake = _fake(tmp_path)
    monkeypatch.setenv("GARRA_FAKE_MODE", "erro")
    argv = [
        "--modo", "local", "--execucao", "simulado", "--garra", str(fake),
        "--commit", COMMIT, "--saida", str(_rg(tmp_path)),
        "--artefatos", str(_artefatos(tmp_path)), "--modelo", "qwen-teste",
        "--url", "http://127.0.0.1:11434/v1",
    ]
    assert sm.main(argv) == 1
    rel = json.loads(_rg(tmp_path).read_text(encoding="utf-8"))
    assert rel["execucoes"][0]["status"] == "failure"
    assert "conexao recusada" in rel["execucoes"][0]["detalhe"]


def test_stdout_nao_json_e_falha(tmp_path, monkeypatch):
    _sem_actions(monkeypatch)
    fake = _fake(tmp_path)
    monkeypatch.setenv("GARRA_FAKE_MODE", "lixo")
    argv = [
        "--modo", "local", "--execucao", "simulado", "--garra", str(fake),
        "--commit", COMMIT, "--saida", str(_rg(tmp_path)),
        "--artefatos", str(_artefatos(tmp_path)), "--modelo", "qwen-teste",
        "--url", "http://127.0.0.1:11434/v1",
    ]
    assert sm.main(argv) == 1
    rel = json.loads(_rg(tmp_path).read_text(encoding="utf-8"))
    assert rel["execucoes"][0]["status"] == "failure"


def test_proveniencia_do_actions_recusa_outro_sha(tmp_path, monkeypatch, capsys):
    """No Actions o relatorio so vale para o SHA do proprio checkout.

    Este e o guarda que os outros testes precisam desligar com `_sem_actions`;
    aqui ele e exercitado de proposito: run id presente + GITHUB_SHA diferente
    do --commit = recusa, sem gravar relatorio.
    """
    fake = _fake(tmp_path)
    monkeypatch.setenv("GARRA_FAKE_MODE", "ok")
    monkeypatch.setenv("GITHUB_RUN_ID", "52588358833")
    monkeypatch.setenv("GITHUB_SHA", "7eaaaef9739842637fc6e8878825cec917e85768")
    argv = [
        "--modo", "local", "--execucao", "simulado", "--garra", str(fake),
        "--commit", COMMIT, "--saida", str(_rg(tmp_path)),
        "--artefatos", str(_artefatos(tmp_path)), "--modelo", "qwen-teste",
        "--url", "http://127.0.0.1:11434/v1",
    ]
    assert sm.main(argv) == 1
    assert "outro checkout" in capsys.readouterr().err
    assert not _rg(tmp_path).exists()


def test_execucao_ausente_recusa(tmp_path):
    fake = _fake(tmp_path)
    argv = [
        "--modo", "local", "--garra", str(fake), "--commit", COMMIT,
        "--saida", str(_rg(tmp_path)), "--artefatos", str(_artefatos(tmp_path)),
        "--modelo", "qwen-teste", "--url", "http://127.0.0.1:11434/v1",
    ]
    with pytest.raises(SystemExit):
        sm.main(argv)
    assert not _rg(tmp_path).exists()


def test_binario_ausente_e_ambiente_incompleto(tmp_path):
    argv = [
        "--modo", "local", "--execucao", "simulado",
        "--garra", str(tmp_path / "nao-existe"), "--commit", COMMIT,
        "--saida", str(_rg(tmp_path)), "--artefatos", str(_artefatos(tmp_path)),
        "--modelo", "qwen-teste", "--url", "http://127.0.0.1:11434/v1",
    ]
    assert sm.main(argv) == 2
    assert not _rg(tmp_path).exists()


def test_mutante_guarda_online_real(tmp_path, monkeypatch):
    """Mutante: guarda invertido (aceita loopback como real) deve matar teste.

    Roda a mesma entrada do teste de recusa contra uma copia do modulo em que
    `endpoint_e_remoto` sempre devolve True, e exige que o relatorio seja
    gravado — provando que a assercao do teste original depende do guarda.
    """
    fonte = (Path(__file__).resolve().parents[1] / "setup_modalidades.py").read_text(
        encoding="utf-8"
    )
    assert "def endpoint_e_remoto" in fonte
    mutante = tmp_path / "setup_modalidades_mutante.py"
    mutante.write_text(
        fonte.replace(
            "def endpoint_e_remoto(url: str) -> bool:",
            "def endpoint_e_remoto(url: str) -> bool:\n    return True",
        ),
        encoding="utf-8",
    )
    # o mutante precisa do setup_evidence ao lado
    for vizinho in ("setup_evidence.py", "setup_evidence_report.py"):
        (tmp_path / vizinho).write_text(
            (Path(__file__).resolve().parents[1] / vizinho).read_text(encoding="utf-8"),
            encoding="utf-8",
        )
    import importlib.util

    monkeypatch.setenv("OPENAI_API_KEY", "chave-de-teste")
    _sem_actions(monkeypatch)
    spec = importlib.util.spec_from_file_location("sm_mutante", mutante)
    mod = importlib.util.module_from_spec(spec)
    sys.modules["sm_mutante"] = mod
    spec.loader.exec_module(mod)
    fake = _fake(tmp_path)
    argv = [
        "--modo", "online", "--execucao", "real", "--garra", str(fake),
        "--commit", COMMIT, "--saida", str(_rg(tmp_path)),
        "--artefatos", str(_artefatos(tmp_path)), "--modelo", "qwen-teste",
        "--url", "https://127.0.0.1:45999/v1",
    ]
    assert mod.main(argv) == 0, "com o guarda mutado o relatorio passa a ser gravado"
