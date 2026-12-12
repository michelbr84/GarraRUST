- **`latest.json` passa a carregar as notas da release na maint/v0.5 (#2075).**
  O `latest-json.py` aceita `--notes-file` e falha fechado (arquivo ausente ou vazio
  derruba o gerador em vez de publicar `"notes": ""`); o `release.yml` gera o
  `RELEASE_NOTES.md` antes do `latest.json` e passa o arquivo, e
  `scripts/release/tests/test_latest_json.py` cobre os dois caminhos. A v0.5.5 saiu
  com `notes` vazio porque a branch ainda tinha a ordem antiga.
