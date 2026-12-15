- **Vínculo do canal persistido e chat autorizado fora da tela (#2092).** O
  Setup grava `setup-vinculo.json` quando o `done` do pareamento do WhatsApp
  fecha (e, quando a tela do Telegram for ligada, o `/start` do dono usa o mesmo
  arquivo), e `setup_conversa_validar` deixa de aceitar o chat como parâmetro: o
  contexto do teste de conversa passa a ser montado por
  `setup::conversa::contexto_para_teste_do_vinculo_gravado` a partir do
  `Setup::VinculoGravado` lido do disco (`Situacao::de_vinculo`). Sem vínculo
  gravado o teste recusa em vez de aceitar um chat informado de fora — fecha a
  circularidade do item 1 da revisão da #2199. O documento é validado antes e
  depois de tocar o disco (só Telegram/WhatsApp, chat identificador, versão 1) e
  a leitura recusa campo desconhecido, para um arquivo adulterado à mão não
  virar chat autorizado.
