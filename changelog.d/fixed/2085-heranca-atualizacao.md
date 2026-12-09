- **Atualizar nao repetir o onboarding: o Setup herda o que a instalacao anterior prova (#2085).**
  `Setup::herdar_atualizacao` semeia a jornada de atualizacao a partir do
  `setup-escolhas.json` e do que existe no disco, para o assistente nao pedir de
  novo idioma, destino e nome. So herda essas tres etapas: preparacao continua
  exigindo o pre-voo do binario novo, inteligencia exige a requisicao de prova,
  o canal exige a conexao e o teste de conversa segue sendo o aceite. Instalacao
  nova, destino ausente, configuracao efetiva ausente, escolhas de outra intencao
  ou escolhas invalidas recusam a heranca sem mudar estado nenhum.
