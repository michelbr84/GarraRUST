- **Garra Setup: o login Cloud vira um fluxo testável, da porta local ao retorno
  (#2090).** `nuvem_fluxo::preparar` valida o verifier do PKCE, abre a porta
  efêmera em `127.0.0.1` **antes** de montar a URL, deriva o desafio S256 e
  devolve a URL de autorização já com `redirect_uri` apontando para a porta que
  está escutando. `url_autorizacao_com_retorno` recusa qualquer destino que não
  seja `http://127.0.0.1:<porta>/callback`, então a casca não consegue apontar o
  retorno para fora do loopback nem por engano.
- **Seis testes com sockets reais** cobrem: URL com retorno loopback e
  `S256`; navegador voltando e o contrato avançando para `AguardandoConta`;
  `state` divergente recusado sem avançar; verifier inválido recusado antes de
  abrir a porta; prazo encerrando com `SemRetorno`; e retorno externo recusado.
  Mutante sem a guarda de loopback é morto pelo teste correspondente.
