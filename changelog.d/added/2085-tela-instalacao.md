- **Tela de instalação do Setup instala só o artefato verificado (#2085).** Depois do download
  verificado, a janela oferece `setup_instalacao_preparar` (confere a assinatura publicada e mostra
  a ação autenticada) e só então `setup_instalacao_executar` — e apenas quando a ação não exige
  elevação; ação elevada fica explicitamente pendente do passo aprovado, sem botão que contorne o
  núcleo. A recusa de assinatura ausente vira erro acionável, nunca execução.
