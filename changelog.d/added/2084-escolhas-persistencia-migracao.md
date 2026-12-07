- **Escolhas do Garra Setup passam a persistir e migram do onboarding antigo (#2084).**
  `setup::gravar_escolhas`/`ler_escolhas` gravam o documento versionado com a
  mesma troca atomica do checkpoint e validam antes de tocar no disco, entao um
  documento invalido nunca chega ao arquivo nem apaga o anterior. E
  `Escolhas::do_onboarding` preserva o que o `onboarding.json` legado prova — o
  canal WhatsApp e a sessao salva, quando o pareamento concluiu — sem inventar
  idioma, destino, backend ou modelo que aquele arquivo nao guarda.
