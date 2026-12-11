- **Aceite do teste de conversa do Setup só com evidência correlacionada (#2092).** O núcleo
  `garraia-desktop-core::setup::conversa` define o que conclui a etapa S09: identificador único
  do teste que precisa voltar ecoado na resposta (`garra-setup-` + hex), chat autorizado, e uma
  evidência amarrada a versão do programa, identidade da instalação, backend/modelo, canal e
  revisão da configuração efetiva. QR lido, `getMe` ok, canal "online" ou resposta sem o eco do
  id não concluem nada; resposta duplicada/tardia é recusada pelo registro de uso único e a
  evidência vence em 15 minutos. A prova de ordem do transporte (`instalacao::canais::Prova`) é
  combinada com o eco do id por `desfecho_de_prova`, e a evidência é serializável para
  diagnóstico sem guardar texto, token ou identificador pessoal.
