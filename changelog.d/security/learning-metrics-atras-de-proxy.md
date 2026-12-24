- **Proxy reverso ou tunel na mesma maquina nao passa mais por cliente local em
  `/api/learning/*` e `/metrics`.** Sem `gateway.api_key`, um pedido vindo da
  internet pelo cloudflared ou nginx local podia reverter ou apagar skills; sem
  `GARRAIA_METRICS_TOKEN` nem `GARRAIA_METRICS_ALLOW`, podia ler as metricas.
  Agora o pedido com cabecalho de proxy (`X-Forwarded-For`, `X-Real-IP`,
  `Forwarded`, `X-Forwarded-Host`, `X-Forwarded-Proto`, `CF-Connecting-IP` ou
  `Via`) recebe 503, como `/api/runs` ja fazia com os quatro primeiros.
  **Atencao na atualizacao:** quem usa essas rotas por um proxy precisa
  configurar a credencial correspondente.
