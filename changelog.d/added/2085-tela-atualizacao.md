- **A tela de atualizacao mostra o que foi aproveitado e o que mudou (#2085).**
  `setup.html`/`setup.js` ganham a secao "Atualizar o Garra", que chama
  `setup_atualizacao_preparar` e exibe as etapas herdadas da instalacao
  anterior, as divergencias (versao registrada x encontrada, destino ou
  configuracao ausentes, gateway ja rodando) e um resumo dizendo que a
  atualizacao nao vai pedir idioma, destino nem nome de novo. A tela nao
  decide nada: o core continua sendo a unica fonte da heranca e da
  reconciliacao. Segunda chamada e idempotente (nada herdado, nada mudou), e
  falha do comando vira mensagem acionavel com o botao liberado.
