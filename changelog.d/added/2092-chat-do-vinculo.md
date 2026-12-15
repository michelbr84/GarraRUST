- **Chat autorizado do teste de conversa vem do vínculo do canal (#2092).**
  Novo `setup::conversa::contexto_para_teste_do_vinculo` monta o contexto do teste
  a partir da `instalacao::canais::Situacao`, e `Situacao::chat_vinculado` expõe o
  chat que o pareamento registrou. Antes, o chat chegava pelo mesmo chamador que
  mandava a evidência (a webview), o que tornava `Recusa::ChatDiferente`
  inalcançável no caminho ligado — a revisão da #2199 chamou isso de circularidade.
  Agora: sem canal externo escolhido recusa `SemCanal`; vínculo de outro canal
  recusa `VinculoDeOutroCanal { esperado, recebido }`; canal escolhido sem vínculo
  recusa `SemVinculo`; `Canal::Ambos` conclui pelo canal que efetivamente pareou.
  Resposta que chega em outro chat cai em `ChatDiferente` com o chat do vínculo.
  A fiação da casca (persistir a `Situacao` do pareamento do WhatsApp/Telegram e
  usá-la em `setup_conversa_validar`) é a fatia seguinte; até lá o comando segue
  com o parâmetro atual.
