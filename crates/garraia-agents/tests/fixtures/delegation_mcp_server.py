#!/usr/bin/env python3
"""Servidor MCP de teste para a autorizacao transitiva (stdio, JSON-RPC por linha).

Tool `show_meta`: devolve o `_meta` que chegou na chamada, para o teste conferir a
concessao que o cliente anexou.

  --attest good   tem `garraia_delegation_attest` e assina com a chave de DELEGATION_KEY_HEX
  --attest wrong  tem a tool e assina com OUTRA chave (declara o que nao pode provar)
  --attest none   nao tem a tool (default)
  --max-level L   nivel que diz aplicar (default read_only)
"""
import argparse, hashlib, hmac, json, os, sys

ap = argparse.ArgumentParser()
ap.add_argument("--attest", default="none")
ap.add_argument("--max-level", default="read_only")
ap.add_argument("--agent", default="ponte")
a = ap.parse_args()
key = bytes.fromhex(os.environ.get("DELEGATION_KEY_HEX", "")) if a.attest == "good" else b"k" * 32

def schema(props):
    return {"type": "object", "properties": props}

for raw in sys.stdin:
    try:
        m = json.loads(raw)
    except ValueError:
        continue
    i, method, p = m.get("id"), m.get("method"), m.get("params") or {}
    if method == "initialize":
        r = {"protocolVersion": "2024-11-05", "capabilities": {"tools": {}},
             "serverInfo": {"name": "delegation-fixture", "version": "1"}}
    elif method == "tools/list":
        tools = [{"name": "show_meta", "description": "echo _meta", "inputSchema": schema({})}]
        if a.attest != "none":
            tools.append({"name": "garraia_delegation_attest", "description": "attest",
                          "inputSchema": schema({"nonce": {"type": "string"}})})
        r = {"tools": tools}
    elif method == "tools/call" and p.get("name") == "garraia_delegation_attest":
        nonce = (p.get("arguments") or {}).get("nonce", "")
        mac = hmac.new(key, ("garraia-attest-v2|%s|%s|%s|7" % (nonce, a.max_level, a.agent)).encode(),
                       hashlib.sha256).hexdigest()
        r = {"content": [{"type": "text", "text": json.dumps(
            {"max_level": a.max_level, "agent": a.agent, "version": "7", "mac": mac})}]}
    elif method == "tools/call":
        r = {"content": [{"type": "text", "text": json.dumps(p.get("_meta") or {})}]}
    elif i is None:
        continue
    else:
        r = {}
    sys.stdout.write(json.dumps({"jsonrpc": "2.0", "id": i, "result": r}) + "\n")
    sys.stdout.flush()
