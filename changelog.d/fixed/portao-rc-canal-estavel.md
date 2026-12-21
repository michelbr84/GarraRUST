- **O portão do Setup confere o canal estável também num corte `rc`.** O gate só comparava o
  `latest.json` estável quando o canal era `stable`; publicando uma RC com o `latest.json` já
  contaminado por uma pré-release, o portão passava e o updater dos usuários estáveis passava a
  apontar para a RC. Agora o corte `rc` reprova com `CANAL_INCOMPATIVEL` quando o canal estável
  aponta para pré-release (e segue verde quando ele está intacto).
