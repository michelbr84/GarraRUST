- **Proxy reverso ou tunel na mesma maquina nao passa mais por cliente local em
  `/api/learning/*` e `/metrics`.** Sem `gateway.api_key`, um pedido vindo da
  internet pelo cloudflared ou nginx local podia reverter ou apagar skills, e sem
  `GARRAIA_METRICS_TOKEN` podia ler as metricas. Agora o pedido com
  `X-Forwarded-For`, `X-Real-IP`, `Forwarded` ou `X-Forwarded-Host` recebe 503,
  como `/api/runs` ja fazia. **Atencao na atualizacao:** quem usa essas rotas por
  um proxy precisa configurar a credencial correspondente.
