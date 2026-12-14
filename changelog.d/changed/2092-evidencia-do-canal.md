- **Evidência do teste de conversa lida do disco, nunca da tela (#2092).**
  `setup_conversa_validar` deixa de receber a evidência como argumento: a
  casca lê `setup-conversa-evidencia.json` (`setup::ler_evidencia`, versão 1,
  campo desconhecido recusado) — o documento que o **canal** grava ao observar
  a resposta — e só então monta o aceite. Antes, a webview podia enviar
  `Desfecho::Entregue` com qualquer eco de identificador e concluir uma
  conversa que nunca aconteceu; sem arquivo o teste recusa por ausência em vez
  de aceitar um desfecho informado de fora. O documento não tem onde guardar
  texto, token nem nome: só identificadores opacos e metadados, validados antes
  e depois de tocar o disco (só Telegram/WhatsApp, id no formato do teste,
  identificadores limpos e dentro do teto), e a gravação é atômica como a do
  checkpoint — recusa não toca no arquivo anterior. O produtor
  (`setup::evidencia::registrar_observacao`) recebe do canal o que ele viu de
  volta (canal, chat, eco do identificador, resposta vazia) e a prova de
  transporte, recusa resposta de outro chat/canal antes de escrever e grava o
  desfecho que `conversa::desfecho_de_prova` decide.
