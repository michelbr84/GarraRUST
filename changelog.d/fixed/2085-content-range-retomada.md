- **Retomada de download só continua na faixa pedida (#2085).** Resposta `206`
  de servidor/proxy que ignora o `Range` era escrita no offset do parcial,
  duplicando bytes; quando o manifesto não trazia checksum, o arquivo
  corrompido era renomeado como sucesso. O transporte agora exige
  `Content-Range` legível começando no byte pedido, recusa com
  `faixa_invalida` (ação: tentar de novo, parcial preservado) e a tela mostra
  quanto já estava baixado.
