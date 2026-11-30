- **A lista de invisiveis cobre a categoria `Cf` inteira (#1909).**
  `garraia_common::invisivel::invisivel_ou_bidi`, que filtra o eco do git no
  `garraia-agents` (nome de revisao, stderr, `Branch:`) e o texto da placa
  serial no `garraia-hardware`, deixava passar os caracteres de formato mais
  raros: a anotacao interlinear `U+FFF9`-`U+FFFB` (o trecho entre o separador
  e o terminador pode nao ser desenhado), os controles obsoletos
  `U+206A`-`U+206F`, os de taquigrafia, notacao musical e hieroglifos, e as
  marcas arabes, siriaca e kaithi que se prendem ao texto seguinte. Agora
  todos viram `?` (ou espaco, na placa). Um teste compara a lista com a
  tabela Unicode do `regex` em todos os escalares, entao um `Cf` novo reprova
  o CI em vez de passar calado.
