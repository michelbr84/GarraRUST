- **Atualizar nao repetir o onboarding: o Setup herda o que a instalacao anterior prova (#2085).**
  `Setup::herdar_atualizacao` semeia a jornada de atualizacao a partir do
  `setup-escolhas.json` e do que existe no disco, para o assistente nao pedir de
  novo idioma e destino. Herda so estas duas etapas: identidade depende da
  preparacao, que exige o pre-voo do binario novo (a interface ainda preenche
  nome e prompt com o que as escolhas guardam, mas a etapa valida depois);
  inteligencia exige a requisicao de prova, o canal exige a conexao e o teste de
  conversa segue sendo o aceite. Etapa com dependencia nao satisfeita nunca e
  declarada validada — o checkpoint que `retomar` reabriria nao pode nascer.
  Instalacao nova, destino ausente, configuracao efetiva ausente, escolhas de
  outra intencao ou escolhas invalidas recusam a heranca sem mudar estado nenhum.
